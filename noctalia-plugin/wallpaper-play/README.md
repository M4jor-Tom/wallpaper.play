# Animated SVG Wallpaper

Renders a CSS-animated SVG as your wallpaper, **with the animation actually
running**. Ordinary wallpaper tools rasterize an SVG to a single frozen frame;
this one hands the file to a WebKit view on a `wlr-layer-shell` background
surface, so `@keyframes` play live behind your desktop.

While it is active the plugin asks noctalia to release its own Background
surface on the affected outputs, so the two never draw over each other.

## Plugin

| Field | Value |
| --- | --- |
| ID | `theta/wallpaper-play` |
| Entries | Service: `takeover` |

## Requirements

- **`wallpaper-play`** on `PATH` — the renderer itself, a separate program that this
  plugin only drives. It is a small Rust program from
  [M4jor-Tom/wallpaper.play](https://github.com/M4jor-Tom/wallpaper.play) that links
  GTK 4, WebKitGTK 6.0 and gtk4-layer-shell. On Arch those are
  `gtk4 webkitgtk-6.0 gtk4-layer-shell`, and
  `cargo install --locked --git https://github.com/M4jor-Tom/wallpaper.play` builds
  it; a Nix flake and a home-manager module are in the repo.
- **`systemd`** — supplies `systemctl` and `systemd-run`, which start and stop
  the renderer's user unit.
- A compositor with **`wlr-layer-shell`**: niri, sway, Hyprland, labwc, and the
  rest of the wlroots family. This does not work on GNOME or KDE, which do not
  implement that protocol.

## Usage

1. Install `wallpaper-play` and enable this plugin.
2. In **Wallpaper file**, pick a static or animated `.svg` (try `examples/aurora.svg`).
3. The wallpaper starts immediately. noctalia stops drawing its own on every
   connected output, and monitors plugged in later are picked up automatically.

**Reactive artwork:** choose `name.reactive.svg`. Keep its optional `name.reactive.json` mappings and any signal schema beside the SVG. The player reads them automatically; never pick JSON. Without mappings, signals come from external publishers. Other `.svg` files remain ordinary images. See the [authoring guide](https://github.com/M4jor-Tom/wallpaper.play/blob/master/docs/reactive-svg.md).

To pick up edits to the artwork, schema or mappings, run `systemctl --user restart wallpaper-play.service`.

**To turn it off, clear the Wallpaper file field.** That is the off-switch: it
stops the renderer and gives the outputs back to noctalia. Disabling the plugin
also stops the renderer, but the outputs stay released until noctalia restarts,
because the host discards side effects issued during teardown — so clearing the
field is the clean path.

## Settings

| Setting | Type | Default | Description |
| --- | --- | --- | --- |
| `svg` | `file` | *(empty)* | Wallpaper file: a plain `.svg` or a `.reactive.svg`. Empty means the plugin claims nothing and starts nothing, which is also how you switch it off. |

## Notes

**Cost.** This runs a WebKit view per monitor, continuously, for as long as the
wallpaper is up. That is more expensive than a static wallpaper and it does not
pause when the screen is locked, occluded, or on battery — the compositor gives
a background surface no visibility signal to react to. Budget for it on a
laptop, and prefer SVGs that animate slowly and over large soft shapes:
`examples/aurora.svg` is built that way on purpose. A file full of fast
per-element transforms will cost far more.

**If the renderer dies**, its unit is restarted automatically
(`Restart=on-failure`). While it is down the outputs stay released, so the
screen shows the bare compositor background rather than your old wallpaper. If
a selection cannot start, the plugin reports the failure and leaves Noctalia drawing. Both launch paths wait for renderer readiness before claiming outputs. If a manual `systemctl restart` fails outside the plugin, see `journalctl --user -u wallpaper-play.service` and clear the picker to restore the native wallpaper.

**Processes spawned.** `systemctl --user start|restart|stop wallpaper-play.service`,
and — only when no `wallpaper-play.service` has been declared, which is every install
that does not use the project's home-manager module — `systemd-run --user` to
create a transient unit of the same name. The plugin never writes a unit file
and never runs `daemon-reload`.

**Files written.** One: `~/.local/state/wallpaper-play/env`, holding
`WALLPAPER_PLAY_INPUT="<the path you picked>"`. Clearing the picker empties this file. The renderer reads the wallpaper path from
there rather than from a command line, so paths containing spaces survive. The
plugin compares this file's contents before writing, and only restarts the
renderer when the path actually changed — which is what keeps a plain
`systemctl --user restart noctalia` from reloading your wallpaper.

**Network.** The player needs no network service. Plain SVGs use a local
`file://` image. Reactive artwork loads from memory with scripts and external
resources disabled. Use artwork from a source you trust.
