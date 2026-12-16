#!/usr/bin/env bash
# Run in the player's dev shell with sway, swaymsg, grim, python3 and a built sibling editor.
set -euo pipefail
if [[ ${1-} != --inside ]]; then
  export PATCH_BAY_TEST_DIR
  PATCH_BAY_TEST_DIR=$(mktemp -d /tmp/patch-bay.XXXXXX)
  # shellcheck disable=SC2329 # Invoked by the EXIT trap in this branch.
  clean_root() {
    # Private bus activation may mount GVfs or the document portal until D-Bus exits.
    for _ in {1..100}; do
      if ! mountpoint -q "$PATCH_BAY_TEST_DIR/run/doc" && ! mountpoint -q "$PATCH_BAY_TEST_DIR/run/gvfs"; then
        rm -rf --one-file-system -- "$PATCH_BAY_TEST_DIR"; return
      fi
      sleep .1
    done
    echo "Private mount still active; leaving $PATCH_BAY_TEST_DIR" >&2
  }
  trap clean_root EXIT
  probe=$(cargo test --locked --bin wl-svg-bg --no-run --message-format=json | jq -r 'select(.profile.test and .executable) | .executable')
  cargo build --locked
  export HOME="$PATCH_BAY_TEST_DIR/home" XDG_CONFIG_HOME="$PATCH_BAY_TEST_DIR/config" XDG_RUNTIME_DIR="$PATCH_BAY_TEST_DIR/run" XDG_CACHE_HOME="$PATCH_BAY_TEST_DIR/cache" XDG_DATA_HOME="$PATCH_BAY_TEST_DIR/data" XDG_STATE_HOME="$PATCH_BAY_TEST_DIR/state"
  unset WAYLAND_DISPLAY WAYLAND_SOCKET DISPLAY SWAYSOCK I3SOCK NIRI_SOCKET WL_SVG_BG_SVG WL_SVG_BG_INPUT NOTIFY_SOCKET DBUS_SESSION_BUS_ADDRESS
  unset http_proxy https_proxy all_proxy HTTP_PROXY HTTPS_PROXY ALL_PROXY
  mkdir -m 700 "$XDG_RUNTIME_DIR" "$HOME"
  dbus-run-session -- bash "$0" --inside "$probe"
  exit
fi
root=${PATCH_BAY_TEST_DIR:?}
[[ $XDG_RUNTIME_DIR == "$root/run" && -z ${SWAYSOCK-} && -z ${WAYLAND_DISPLAY-} ]]
export WLR_BACKENDS=headless WLR_RENDERER=pixman WLR_HEADLESS_OUTPUTS=1 GDK_BACKEND=wayland GSK_RENDERER=cairo GTK_A11Y=none GIO_USE_VFS=local LIBGL_ALWAYS_SOFTWARE=1 WEBKIT_DISABLE_DMABUF_RENDERER=1
sway -c /dev/null >"$root/sway.log" 2>&1 & compositor=$!
cleanup() { if [[ -n ${player-} ]]; then kill "$player" 2>/dev/null || :; fi; kill "$compositor" 2>/dev/null || :; }
trap cleanup EXIT
for _ in {1..100}; do
  for sock in "$XDG_RUNTIME_DIR"/sway-ipc.*.sock; do [[ -S $sock ]] && export SWAYSOCK="$sock"; done
  for sock in "$XDG_RUNTIME_DIR"/wayland-*; do [[ -S $sock ]] && export WAYLAND_DISPLAY="${sock##*/}"; done
  [[ -n ${SWAYSOCK-} && -n ${WAYLAND_DISPLAY-} ]] && break
  sleep .1
done
: "${SWAYSOCK:?headless compositor did not start}" "${WAYLAND_DISPLAY:?no private display}"
python3 - <<'PY'
import json, os, re, subprocess
from urllib.parse import urlencode
from urllib.request import urlopen, Request
exe = os.getenv('PATCH_BAY_EDITOR', '../wallpaper.studio.ui/target/debug/wallpaper-studio-ui')
with subprocess.Popen([exe,'--port','0'],stderr=subprocess.PIPE,text=True) as editor:
    try:
        url = editor.stderr.readline().strip().removeprefix('wallpaper-studio-ui: ')
        token = re.search(rb'name="token" value="([^"]+)"', urlopen(url).read())[1].decode()
        spin = 'icon.punk.rider.spin_rpm'
        cables = {spin:{'source':'cpu','map':{'kind':'range','out':[6,12]}}}
        data = urlencode({'icon':'punk',spin:'9','res-custom':'640x360','token':token,'cables':json.dumps(cables)}).encode()
        urlopen(Request(url+'save',data,{'Origin':url.rstrip('/')})).read()
    finally:
        editor.terminate()
PY
project="$XDG_CONFIG_HOME/wallpaper.studio.ui/active.json"
[[ -s $project ]]
"$2" --ignored --exact playback::wayland::changes_speed_and_hotplugs --nocapture
"$2" --ignored --exact reactive::live::wayland::changes_css_without_reloading --nocapture
python3 - "$2" <<'PY'
import http.server, os, subprocess, sys, threading
from pathlib import Path
root = Path(os.environ['PATCH_BAY_TEST_DIR'])
def pixel(label, x):
    with (root/label).open('rb') as ppm:
        assert ppm.readline().strip() == b'P6'
        width, height = map(int, ppm.readline().split())
        assert ppm.readline().strip() == b'255'
        ppm.seek(3 * ((height//2)*width + int(width*x)), 1)
        return tuple(ppm.read(3))

for label, expected in [('empty',(255,0,0)), ('full',(0,255,0)), ('steady',(0,255,0)), ('fallback',(94,234,212))]:
    actual = pixel(label, .45)
    assert max(abs(a-b) for a,b in zip(actual,expected)) < 30, (label, actual)

hits = set()
class Recorder(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        hits.add(self.path)
        self.send_response(200)
        self.send_header('Content-Type', 'text/css' if self.path.endswith('.css') else 'image/svg+xml')
        self.end_headers()
        if not self.path.endswith('.css'): self.wfile.write(b'<svg xmlns="http://www.w3.org/2000/svg"/>')
with http.server.HTTPServer(('127.0.0.1',0),Recorder) as server:
    threading.Thread(target=server.serve_forever,daemon=True).start()
    subprocess.run([sys.argv[1],'--ignored','--exact','reactive::live::wayland::isolation::blocks_external_content'],
                   env={**os.environ,'TEST_HTTP_PORT':str(server.server_port)},check=True,timeout=35)
    server.shutdown()
assert hits == {'/control/image.svg','/control/import.css','/control/navigate'}, hits
for label, level in [('control',255),('restricted',0)]:
    markers = [pixel(label,x) for x in (1/6,1/2,5/6)]
    assert markers == [(level,)*3]*3, (label, markers)
print('PASS: reactive pixels, hotplug, clocks and script, event, file, network and navigation controls')
PY
# A private datagram receiver plays systemd's side of Type=notify. No user bus.
python3 - "$project" <<'PY'
import os, socket, subprocess, sys
root = os.environ['PATCH_BAY_TEST_DIR']
bad = root+'/bad.reactive.svg'
with open(bad, 'w') as f: f.write('<svg xmlns="http://www.w3.org/2000/svg"/>')
for addr, path, valid in [(root+'/notify', sys.argv[1], True),
                          (root+'/artist', 'tests/aurora.reactive.svg', True),
                          (root+'/custom', 'tests/cpu.reactive.json', True),
                          (root+'/rejected', bad, False),
                          ('@picker-'+os.path.basename(root), 'noctalia-plugin/wl-svg-bg/examples/aurora.svg', True),
                          (root+'/invalid', 'tests/unsupported.json', False)]:
    with socket.socket(socket.AF_UNIX, socket.SOCK_DGRAM) as receiver:
        receiver.bind('\0'+addr[1:] if addr.startswith('@') else addr)
        receiver.settimeout(8)
        with subprocess.Popen(['target/debug/wl-svg-bg'], env={**os.environ,'NOTIFY_SOCKET':addr,'WL_SVG_BG_INPUT':path}) as child:
            try:
                if valid:
                    assert receiver.recv(128) == b'READY=1' and child.poll() is None
                else:
                    assert child.wait(timeout=8) == 2
                    receiver.setblocking(False)
                    try: receiver.recv(128)
                    except BlockingIOError: pass
                    else: raise AssertionError('invalid project claimed readiness')
            finally:
                if child.poll() is None: child.terminate()
PY
grim "$root/empty.png"
WL_SVG_BG_INPUT="$project" target/debug/wl-svg-bg >"$root/player.log" 2>&1 & player=$!
painted=false
for _ in {1..60}; do
  sleep .2; kill -0 "$player"; grim "$root/live.png"
  if ! cmp -s "$root/live.png" "$root/empty.png"; then painted=true; break; fi
done
[[ $painted == true ]]
# Simulate a later Save. It must not be read at a subsequent sensor tick.
printf '{"version":2,"size":[640,360],"cables":{},"design":{}}' > "$root/replacement"
mv "$root/replacement" "$project"; sleep 2; kill -0 "$player"
! grep -q 'unsupported project version' "$root/player.log" || exit 1
kill "$player"; wait "$player" || :; unset player
if WL_SVG_BG_INPUT="$project" target/debug/wl-svg-bg 2>"$root/restart.log"; then exit 1; fi
grep -q 'unsupported project version' "$root/restart.log"
echo 'PASS: editor exit, phase continuity, hotplug, standalone player, restart boundary'
