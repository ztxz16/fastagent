#!/bin/bash
set -euo pipefail
# The caller starts this script inside new mount, user, PID, IPC, and network namespaces.
root=$1
repo=$2
limit=$3
cmd=$4
case "${5:?missing workspace mode}" in
    read) access=ro; export GIT_OPTIONAL_LOCKS=0 ;;
    review|auto) access=rw ;;
    *) exit 125 ;;
esac
# Only enable loopback in the private network namespace of this tool call.
if command -v ip >/dev/null; then
    ip link set lo up
elif command -v ifconfig >/dev/null; then
    ifconfig lo up
else
    # Minimal GPU images may omit both networking packages. Only bring up
    # lo in the already isolated namespace. Ignore site and workspace modules.
    /usr/bin/python3 -I -S - <<'PY'
import fcntl, socket, struct
with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as s:
    flags = bytearray(40)
    flags[:2] = b'lo'
    fcntl.ioctl(s, 0x8913, flags)  # SIOCGIFFLAGS
    struct.pack_into('H', flags, 16, struct.unpack_from('H', flags, 16)[0] | 1)
    fcntl.ioctl(s, 0x8914, flags)  # SIOCSIFFLAGS, IFF_UP
PY
fi
mount --make-rprivate /
mount -t tmpfs -o nosuid,nodev,size=384m tmpfs "$root"
mkdir -p "$root"/{usr,dev,etc,tmp,home,workspace}
for p in /usr/bin /usr/lib /usr/lib64 /usr/libexec/gcc /usr/include /usr/share/git-core /usr/share/perl /usr/share/perl5 /usr/share/zoneinfo /etc/alternatives; do
    if [[ -d $p ]]; then
        mkdir -p "$root$p"
        mount -o rbind,ro=recursive,nosuid=recursive,nodev=recursive "$p" "$root$p"
    fi
done
# Refuse a mount implementation that silently ignored recursive protection.
findmnt -rn -R "$root/usr/bin" -o VFS-OPTIONS | awk -F, '$1 != "ro" {bad=1} END{exit bad || NR==0}'
findmnt -rn -R "$root/usr/lib" -o VFS-OPTIONS | awk -F, '$1 != "ro" {bad=1} END{exit bad || NR==0}'
for p in bin lib lib64; do ln -s "usr/$p" "$root/$p"; done
for d in null zero urandom random; do
    touch "$root/dev/$d"
    mount --bind "/dev/$d" "$root/dev/$d"
done
echo 'root:x:0:0:workspace:/home:/bin/bash' > "$root/etc/passwd"
echo 'root:x:0:' > "$root/etc/group"
printf '127.0.0.1 localhost\n::1 localhost\n' > "$root/etc/hosts"
mount --bind "$repo" "$root/workspace"
mount -o "remount,bind,nosuid,nodev,$access" "$root/workspace"
if [[ $access == rw && -n ${6:-} ]]; then
    # Only the private, controller-created directory survives between commands.
    mount --bind "$6" "$root/tmp"
    mount -o remount,bind,nosuid,nodev,rw "$root/tmp"
fi
if [[ $access == ro ]]; then
    findmnt -rn -M "$root/workspace" -o VFS-OPTIONS | grep -q '^ro,'
    # Git's checkpoint index can refresh loose objects even for an unchanged tree.
    mkdir "$root/tmp/objects"
    export GIT_OBJECT_DIRECTORY=/tmp/objects GIT_ALTERNATE_OBJECT_DIRECTORIES=/workspace/.git/objects
fi
ulimit -c 0
ulimit -n 1024
ulimit -f 262144
ulimit -v 4194304
export HOME=/home LANG=C.UTF-8 LC_ALL=C.UTF-8 PATH=/usr/bin:/bin PYTHONDONTWRITEBYTECODE=1
exec /usr/sbin/chroot "$root" /usr/bin/setpriv --no-new-privs --bounding-set=-all --inh-caps=-all --ambient-caps=-all \
  /usr/bin/timeout -k 2 "$limit" /bin/sh -c 'cd /workspace || exit 125; exec /bin/sh -c "$1"' _ "$cmd"
