#!/usr/bin/env bash
# The smoke test of the app's own window (e2e/window/smoke.test.ts), on demand: not in ci.sh, as it builds the
# release app. It builds a Linux package (README), unpacks it in a folder of its own
# (target/window/root) and runs the app from there on a fresh data folder (the first run), with the network
# blocked and watched: a network namespace whose only route (and resolver) leads to a dummy interface, and
# tcpdump on every interface; a packet other than loopback fails the run.
# The export's save dialog is the system's (GTK), outside the page: xdotool types the path into it.
# Needs tauri-driver (cargo install tauri-driver), WebKitWebDriver (webkitgtk), tcpdump, xdotool, unshare, an X11
# display (the window opens on it).
# Usage: tools/window-test.sh [--no-build] [deb|rpm|appimage|arch]
#   the package to test, the .deb by default; it builds the .deb alone, the others with tools/package.sh, unless
#   --no-build: test the one already built
set -euo pipefail
cd "$(dirname "$0")/.."
run=$PWD/target/window

# inside the network namespace (unshare -rn, below): the blocked network, its monitor, the driver, the spec
offline() {
  ip link set lo up
  ip link add d0 type dummy
  ip addr add 10.9.0.1/24 dev d0
  ip -6 addr add fd00:9::1/64 dev d0 nodad
  ip link set d0 up
  ip route add default dev d0
  ip -6 route add default dev d0
  # a resolver on d0, so a DNS query is seen even where the system's is on loopback (systemd-resolved's 127.0.0.53)
  echo "nameserver 10.9.0.53" >"$run/resolv.conf"
  mount --bind "$run/resolv.conf" /etc/resolv.conf
  # every packet but loopback's and the kernel's own neighbour discovery on d0
  tcpdump -i any -n -U -w "$run/net.pcap" 'not (host 127.0.0.1 or host ::1 or icmp6)' 2>"$run/tcpdump.log" &
  local monitor=$!
  "$(command -v tauri-driver || echo ~/.cargo/bin/tauri-driver)" --native-driver /usr/bin/WebKitWebDriver >"$run/driver.log" 2>&1 &
  local driver=$!
  until (: </dev/tcp/127.0.0.1/4444) 2>/dev/null; do sleep 0.2; done
  (
    # the dialog selects the proposed name without its extension: the whole field is cleared first
    xdotool search --sync --name '^Save File$' windowactivate --sync
    xdotool key ctrl+a BackSpace
    xdotool type --delay 20 "$EXPORT"
    xdotool key Return
  ) >"$run/dialog.log" 2>&1 &
  local dialog=$! status=0
  node --test --test-reporter=spec e2e/window/smoke.test.ts || status=$?
  kill "$driver" "$dialog" 2>/dev/null || true
  kill -INT "$monitor"
  wait "$monitor" || true
  local packets
  packets=$(tcpdump -r "$run/net.pcap" -n 2>/dev/null | tee "$run/net.log" | wc -l)
  echo "network: $packets packets other than loopback (target/window/net.log)"
  [[ $packets == 0 ]] || status=1
  return "$status"
}

if [[ ${SIBAWAYH_OFFLINE:-} == 1 ]]; then
  offline
  exit
fi

build=1
if [[ ${1:-} == --no-build ]]; then
  build=0
  shift
fi
kind=${1:-deb}
version=$(sed -n 's/^  "version": "\(.*\)",$/\1/p' src-tauri/tauri.conf.json)
bundle=$PWD/target/release/bundle
case $kind in
  deb) package=$bundle/deb/Sibawayh_${version}_amd64.deb ;;
  rpm) package=$bundle/rpm/Sibawayh-${version}-1.x86_64.rpm ;;
  appimage) package=$bundle/appimage/Sibawayh_${version}_amd64.AppImage ;;
  arch) package=$PWD/target/aur/sibawayh-bin-${version//-/}-1-x86_64.pkg.tar.zst ;;
  *)
    echo "usage: tools/window-test.sh [--no-build] [deb|rpm|appimage|arch]" >&2
    exit 2
    ;;
esac
if [[ $build == 1 && $kind == deb ]]; then
  CARGO_BUILD_JOBS=6 npx tauri build --config src-tauri/tauri.bundle.json
elif [[ $build == 1 ]]; then
  tools/package.sh
fi
rm -rf "$run"
mkdir -p "$run/root" "$run/home"
APP=$run/root/usr/bin/sibawayh-app
case $kind in
  deb) bsdtar -xOf "$package" data.tar.gz | tar -xz -C "$run/root" ;;
  rpm | arch) bsdtar -xf "$package" -C "$run/root" ;;
  appimage)
    # its own tree, with the GTK and WebKit it carries; AppRun is what the AppImage runs
    (cd "$run/root" && "$package" --appimage-extract >/dev/null)
    APP=$run/root/squashfs-root/AppRun
    ;;
esac
echo "testing $package ($(du -h "$package" | cut -f1))"
export APP EXPORT=$run/export.json
export XDG_DATA_HOME=$run/home/data XDG_CONFIG_HOME=$run/home/config XDG_CACHE_HOME=$run/home/cache
SIBAWAYH_OFFLINE=1 exec unshare -rnm "$0"
