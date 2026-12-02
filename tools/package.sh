#!/usr/bin/env bash
# Builds the Linux packages, each with the packed dbs of target/packed (tools/pack.sh packs
# them first when data/ has changed): the .deb, the .rpm and the AppImage with Tauri, then the Arch package with
# makepkg from that .deb (packaging/aur/PKGBUILD). The AppImage's build fetches linuxdeploy from GitHub.
# Needs makepkg (pacman) for the Arch package. Prints each package and its size.
set -euo pipefail
cd "$(dirname "$0")/.."
version=$(sed -n 's/^  "version": "\(.*\)",$/\1/p' src-tauri/tauri.conf.json)
grep -qx "_ver=$version .*" packaging/aur/PKGBUILD || {
  echo "packaging/aur/PKGBUILD: _ver is not the app's version ($version)" >&2
  exit 1
}

CARGO_BUILD_JOBS=6 npx tauri build --config src-tauri/tauri.bundle.json --bundles deb,rpm,appimage

bundle=target/release/bundle
aur=target/aur
rm -rf "$aur"
mkdir -p "$aur"
cp packaging/aur/PKGBUILD "$bundle/deb/Sibawayh_${version}_amd64.deb" "$aur/"
(cd "$aur" && makepkg --force --nodeps)

ls -l "$bundle/deb/Sibawayh_${version}_amd64.deb" "$bundle/rpm/Sibawayh-${version}-1.x86_64.rpm" \
  "$bundle/appimage/Sibawayh_${version}_amd64.AppImage" "$aur/sibawayh-bin-${version//-/}-1-x86_64.pkg.tar.zst"
