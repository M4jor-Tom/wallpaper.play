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
| ID | `theta/wl-svg-bg` |
| Entries | Service: `takeover` |

## Requirements

- **`wl-svg-bg`** on `PATH` — the renderer itself, a separate program that this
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

1. Install `wl-svg-bg` and enable this plugin.
2. In **Wallpaper file**, pick an animated `.svg` (try `examples/aurora.svg`) or the Patch Bay project saved by Wallpaper Studio: `~/.config/wallpaper.studio.ui/active.json`. Upgrade the renderer, plugin, and Home Manager unit together for project support.
3. The wallpaper starts immediately. noctalia stops drawing its own on every
   connected output, and monitors plugged in later are picked up automatically.

**Hand-made reactive artwork:** choose `name.reactive.svg` for the artist's mappings or `name.reactive.json` for a profile that overrides them. The compound suffix opts into local system readings. Other `.svg` files remain ordinary images, and other `.json` files are Studio projects. The player never searches for a profile next to an SVG. See the [authoring guide](https://github.com/M4jor-Tom/wallpaper.play/blob/master/docs/reactive-svg.md).

Readings stay live after the editor closes. To pick up edits saved to the same path, run `systemctl --user restart wl-svg-bg.service`.

**To turn it off, clear the Wallpaper file field.** That is the off-switch: it
stops the renderer and gives the outputs back to noctalia. Disabling the plugin
also stops the renderer, but the outputs stay released until noctalia restarts,
because the host discards side effects issued during teardown — so clearing the
field is the clean path.

## Settings

| Setting | Type | Default | Description |
| --- | --- | --- | --- |
| `svg` | `file` | *(empty)* | Wallpaper file: a plain SVG, reactive SVG or profile, or saved Patch Bay JSON project. Existing SVG selections are preserved. Empty means the plugin claims nothing and starts nothing, which is also how you switch it off. |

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
a selection cannot start, the plugin reports the failure and leaves Noctalia drawing. Both launch paths wait for renderer readiness before claiming outputs. If a manual `systemctl restart` fails outside the plugin, see `journalctl --user -u wl-svg-bg.service` and clear the picker to restore the native wallpaper.

**Processes spawned.** `systemctl --user start|restart|stop wl-svg-bg.service`,
and — only when no `wl-svg-bg.service` has been declared, which is every install
that does not use the project's home-manager module — `systemd-run --user` to
create a transient unit of the same name. The plugin never writes a unit file
and never runs `daemon-reload`.

**Files written.** One: `~/.local/state/wl-svg-bg/env`, holding
`WL_SVG_BG_INPUT="<the path you picked>"`. The renderer reads the wallpaper path from
there rather than from a command line, so paths containing spaces survive. The
plugin compares this file's contents before writing, and only restarts the
renderer when the path actually changed — which is what keeps a plain
`systemctl --user restart noctalia` from reloading your wallpaper.

**Network.** The player needs no network service. Plain SVGs use a local
`file://` image. Reactive artwork loads from memory with scripts and external
resources disabled. Use artwork from a source you trust.
