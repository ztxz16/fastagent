#!/usr/bin/env bash
# Assemble a new runtime exclusively from compiled binaries and versioned assets.
set -euo pipefail
umask 077
cd "$(dirname "$0")/.."
[[ "$(uname -sm)" == "Linux x86_64" ]] || { echo "Linux x86_64 required" >&2; exit 1; }
out=release-out
mkdir -p "$out"
target=$(realpath -m "${CARGO_TARGET_DIR:-target}")
for manifest in Cargo.toml studio/Cargo.toml; do
    cargo build --manifest-path "$manifest" --locked --release --bins --target-dir "$target"
done
bin="$target/release"
v=$("$bin/fastagent" --version)
v=${v#fastagent }
[[ "$v" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ && $("$bin/fastagent-eval" --version) == "fastagent-eval $v" && $("$bin/fastagent-studio" --version) == "Fast Agent Studio $v" ]] || {
    echo "Inconsistent Fast Agent versions" >&2
    exit 1
}
name="fastagent-$v-linux-x86_64"
tmp=$(mktemp -d "$out/.package.XXXXXXXX")
trap 'rm -rf -- "$tmp"' EXIT
dir="$tmp/$name"
mkdir -p "$dir"/{bin,studio,docs}
install -m 700 "$bin/fastagent" "$bin/fastagent-eval" "$dir/bin/"
install -m 700 "$bin/fastagent-studio" "$dir/bin/studio"
install -m 700 studio/box.sh "$dir/bin/studio-box.sh"
install -m 700 studio/agent "$dir/fastagent"
install -m 700 studio/install-browser.sh "$dir/studio/"
install -m 600 LICENSE README.md CHANGELOG.md "$dir/"
install -m 600 studio/README.md studio/defaults.example.json "$dir/studio/"
install -m 600 docs/USAGE.md "$dir/docs/"
(
    cd "$dir"
    find . -type f ! -name SHA256SUMS -print0 | LC_ALL=C sort -z | xargs -0 sha256sum > SHA256SUMS
    sha256sum -c SHA256SUMS
    ./fastagent --version
)
tar --sort=name --mtime=@0 --owner=0 --group=0 --numeric-owner -C "$tmp" -czf "$tmp/$name.tar.gz" "$name"
mv -fT "$tmp/$name.tar.gz" "$out/$name.tar.gz"
(cd "$out" && sha256sum "$name.tar.gz" > "$name.tar.gz.sha256")
printf 'Built %s/%s.tar.gz\n' "$out" "$name"
