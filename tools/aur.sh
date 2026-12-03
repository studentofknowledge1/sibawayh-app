#!/usr/bin/env bash
# Updates the AUR package to the app's version, once its release is published: copies packaging/aur/PKGBUILD into a
# clone of the AUR repo with the release .deb's sha256 (from the release's SHA256SUMS), writes .SRCINFO and commits.
# Pushing is left to you. Needs makepkg and curl.
#   git clone ssh://aur@aur.archlinux.org/sibawayh-bin.git ../sibawayh-bin   # once
#   tools/aur.sh ../sibawayh-bin && git -C ../sibawayh-bin push
set -euo pipefail
[ $# -eq 1 ] || { echo "usage: tools/aur.sh <clone of the AUR repo>" >&2; exit 2; }
repo=$(realpath "$1")
cd "$(dirname "$0")/.."
version=$(sed -n 's/^  "version": "\(.*\)",$/\1/p' src-tauri/tauri.conf.json)
grep -qx "_ver=$version .*" packaging/aur/PKGBUILD || {
  echo "packaging/aur/PKGBUILD: _ver is not the app's version ($version)" >&2
  exit 1
}
deb="Sibawayh_${version}_amd64.deb"
sums=$(curl -fsSL "https://github.com/studentofknowledge1/sibawayh-app/releases/download/v$version/SHA256SUMS")
sum=$(awk -v f="$deb" '$2 == f { print $1 }' <<<"$sums")
[ -n "$sum" ] || { echo "no sha256 for $deb in the v$version release" >&2; exit 1; }

sed "s/^sha256sums=('SKIP')$/sha256sums=('$sum')/" packaging/aur/PKGBUILD >"$repo/PKGBUILD"
grep -q "^sha256sums=('$sum')$" "$repo/PKGBUILD"
(cd "$repo" && makepkg --printsrcinfo >.SRCINFO)
git -C "$repo" add PKGBUILD .SRCINFO
git -C "$repo" diff --cached --quiet || git -C "$repo" -c user.name=studentofknowledge1 \
  -c user.email=iresearch@tutanota.com commit -q -m "Sibawayh $version"
git -C "$repo" --no-pager log -1 --format='%h %s'
