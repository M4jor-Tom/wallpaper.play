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
invalid_v2 = root+'/invalid-v2.reactive.svg'
with open(bad, 'w') as f: f.write('<svg xmlns="http://www.w3.org/2000/svg"/>')
with open(invalid_v2, 'w') as f:
    f.write(open('tests/aurora-user.reactive.svg').read().replace('user.build_progress', 'user.unknown'))
with open(root+'/aurora.signals.schema.json', 'w') as f: f.write(open('tests/aurora.signals.schema.json').read())
for addr, path, valid in [(root+'/notify', sys.argv[1], True),
                          (root+'/artist', 'tests/aurora.reactive.svg', True),
                          (root+'/custom', 'tests/cpu.reactive.json', True),
                          (root+'/rejected', bad, False),
                          ('@picker-'+os.path.basename(root), 'noctalia-plugin/wl-svg-bg/examples/aurora.svg', True),
                          (root+'/invalid', 'tests/unsupported.json', False),
                          (root+'/invalid-v2', invalid_v2, False)]:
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
# Verify file-signal delivery on two real layer-shell outputs after the prior player exits.
python3 - <<'PY'
import json, os, subprocess, time, uuid
from pathlib import Path
root = Path(os.environ['XDG_RUNTIME_DIR']) / 'wallpaper/aurora/v1'
exe = Path('target/debug/wl-svg-bg').resolve()
fixture = Path('tests/aurora-user.reactive.svg').resolve()
previous = Path(os.environ['WALLPAPER_PREVIOUS_PLAYER']).resolve() if os.environ.get('WALLPAPER_PREVIOUS_PLAYER') else None

def outputs():
    return [o['name'] for o in json.loads(subprocess.check_output(['swaymsg','-t','get_outputs','-r'])) if o['active']]
def publish(path, value):
    tmp = path.with_name('.' + uuid.uuid4().hex + '.tmp')
    tmp.write_text(json.dumps(value, allow_nan=False), encoding='utf-8')
    tmp.replace(path)
def pixels(name):
    ppm = subprocess.check_output(['grim','-o',name,'-t','ppm','-'])
    header, body = ppm.split(b'255\n',1)
    width, height = map(int, header.splitlines()[1].split())
    def at(fraction):
        x, y = int(width*fraction), height//2
        return tuple(body[3*(y*width+x):3*(y*width+x)+3])
    return at(.25), at(.75)
def wait_for(predicate, seconds=15):
    end = time.monotonic()+seconds
    while time.monotonic() < end:
        if predicate(): return
        time.sleep(.1)
    raise AssertionError(('timed out waiting for dual-output signal transition', json.loads(subprocess.check_output(['swaymsg','-t','get_outputs','-r'])), {n: pixels(n) for n in outputs()}, list(root.rglob('*')), player.poll(), (Path(os.environ['XDG_RUNTIME_DIR'])/'player-signals.log').read_text()))

if previous:
    with subprocess.Popen([str(previous),'--reactive',str(fixture)], stdout=subprocess.DEVNULL, stderr=subprocess.PIPE, text=True) as old:
        try:
            message = old.communicate(timeout=10)[1]
        except subprocess.TimeoutExpired as error:
            old.terminate()
            try:
                old.communicate(timeout=5)
            except subprocess.TimeoutExpired:
                old.kill()
                old.communicate()
            raise AssertionError('previous player did not exit within 10 seconds') from error
        assert old.returncode == 2 and 'unsupported bindings version' in message, (old.returncode,message)

player_log = (Path(os.environ['XDG_RUNTIME_DIR'])/'player-signals.log').open('w')
player = subprocess.Popen([str(exe),'--reactive',str(fixture)], stdout=subprocess.DEVNULL, stderr=player_log, text=True)
try:
    wait_for(lambda: (root/'data').is_dir() and (root/'events/notification').is_dir())
    wait_for(lambda: all(pixels(n)[1] < (20,20,20) for n in outputs()))
    assert player.poll() is None
    progress = root / 'data/build_progress.json'
    publish(progress, 0.75)
    wait_for(lambda: all(all(abs(c-191) < 30 for c in pixels(n)[0]) for n in outputs()))
    progress.unlink()
    wait_for(lambda: all(max(pixels(n)[0]) < 20 for n in outputs()))
    subprocess.run(['swaymsg','create_output','signal-probe'],check=True,capture_output=True)
    wait_for(lambda: len(outputs()) == 2)
    names = outputs()
    wait_for(lambda: all(max(pixels(n)[0]) < 20 and max(pixels(n)[1]) < 20 for n in names))
    publish(progress, 0.75)
    wait_for(lambda: all(all(abs(c-191) < 30 for c in pixels(n)[0]) for n in names))
    publish(progress, 'oops')
    time.sleep(2.2)
    assert all(all(abs(c-191) < 30 for c in pixels(n)[0]) for n in names)
    progress.unlink()
    wait_for(lambda: all(max(pixels(n)[0]) < 20 for n in names))

    queue = root/'events/notification'
    for _ in range(3): publish(queue/f'{uuid.uuid4()}.json', None)
    expected = [False, True, False, True, False, True, False]
    histories = {name: [] for name in names}
    deadline = time.monotonic()+15
    while time.monotonic() < deadline and not all(len(v) == len(expected) for v in histories.values()):
        for name in names:
            bright = min(pixels(name)[1]) > 220
            history = histories[name]
            if not history or history[-1] != bright:
                history.append(bright)
        time.sleep(.1)
    assert all(v == expected for v in histories.values()), histories
finally:
    player.terminate()
    try: player.wait(timeout=5)
    except subprocess.TimeoutExpired: player.kill(); player.wait()
    player_log.close()
assert list(queue.iterdir()) == [], list(queue.iterdir())

player_log = (Path(os.environ['XDG_RUNTIME_DIR'])/'player-restart.log').open('w')
player = subprocess.Popen([str(exe),'--reactive',str(fixture)], stdout=subprocess.DEVNULL, stderr=player_log, text=True)
try:
    publish(progress, .75)
    wait_for(lambda: all(all(abs(c-191) < 30 for c in pixels(n)[0]) for n in names))
    progress.unlink()
    wait_for(lambda: all(max(pixels(n)[1]) < 20 for n in names))
    end = time.monotonic()+2.2
    while time.monotonic() < end:
        assert player.poll() is None
        for name in names:
            sample = pixels(name)
            assert max(sample[1]) < 20, (name, sample)
        time.sleep(.1)
    assert list(queue.iterdir()) == [], list(queue.iterdir())
finally:
    player.terminate()
    try: player.wait(timeout=5)
    except subprocess.TimeoutExpired: player.kill(); player.wait()
    player_log.close()
print('PASS: v2 negative control (when supplied), two-output delivery, malformed retention, deletion, event transitions and no replay')
PY
