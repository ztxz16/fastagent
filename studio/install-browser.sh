#!/usr/bin/env bash
# Run in the directory containing bin/studio. Optionally provide two local archives.
set -euo pipefail
umask 077
[[ "$(uname -m)" == x86_64 && "$(uname -s)" == Linux ]] || exit 1
mkdir -p bin
[[ ! -e bin/bwrap && ! -L bin/bwrap && ! -e bin/chromium && ! -L bin/chromium ]] || {
  echo 'Existing browser components found. Use a fresh install directory.' >&2; exit 1; }
stage=$(mktemp -d "$PWD/bin/.browser.XXXXXXXX")
if [[ $# == 2 ]]; then
  cp -- "$1" "$stage/chrome.zip"
  cp -- "$2" "$stage/vendor.tgz"
elif [[ $# == 0 ]]; then
  curl -fSsL --proto '=https' --proto-redir '=https' --max-time 240 'https://storage.googleapis.com/chrome-for-testing-public/159.0.8154.112/linux64/chrome-headless-shell-linux64.zip' -o "$stage/chrome.zip"
  curl -fSsL --proto '=https' --proto-redir '=https' --max-time 240 'https://registry.npmjs.org/@openai/codex/-/codex-0.177.4-linux-x64.tgz' -o "$stage/vendor.tgz"
else
  echo 'Usage: install-browser.sh [chrome-headless-shell-linux64.zip codex-linux-x64.tgz]' >&2; exit 2
fi
(
  cd "$stage"
  sha256sum -c <<'HASHES'
698e182d4e1144476a76e1453057a7cd8b4a5532270ff8813942df620b02a802  chrome.zip
59e1a39c26fefa79dc757aaaa0bdcb5416d68b0cb27f0f810b63f653c3709182  vendor.tgz
HASHES
  unzip -q chrome.zip
  tar -xOzf vendor.tgz package/vendor/x86_64-unknown-linux-musl/codex-resources/bwrap > bwrap
  sha256sum -c <<'HASHES'
512b7d47b27de10e13e86525a03d43c1a85422021b013bb15dc6384ae51f6425  bwrap
a8b58fe0879807d121e7e969032a896f890492a4a2ca125918cee67bff6665f9  chrome-headless-shell-linux64/chrome-headless-shell
HASHES
  chmod 700 bwrap chrome-headless-shell-linux64/chrome-headless-shell
  ./bwrap --version
  ./chrome-headless-shell-linux64/chrome-headless-shell --version
  rm -- chrome.zip vendor.tgz
)
mv -Tn -- "$stage/chrome-headless-shell-linux64" bin/chromium
mv -Tn -- "$stage/bwrap" bin/bwrap
rmdir -- "$stage"
