# noctalia-plugin

Guidance for any coding agent working in this directory. `CLAUDE.md` is a
symlink to this file, which also covers
`home-module.nix` and `noctalia-module.nix`; the root `AGENTS.md` covers the
renderer.

**The noctalia plugin.** `noctalia-plugin/wallpaper-play/` is a Luau `[[service]]` plugin (`plugin_api = 17`) that calls `noctalia.setWallpaperEnabled(connector, false)` so noctalia tears down its own Background surface on the outputs this renderer owns, and drives the `wallpaper-play.service` user unit that `homeModules.default` declares. The renderer itself stays noctalia-agnostic — the crate never learns noctalia exists, and `--svg` keeps working standalone.

That directory is also the **submission unit** for `noctalia-dev/community-plugins` (the official repo does not accept third-party plugins), so it must stay self-contained: `plugin.toml`, `service.luau`, `README.md`, `thumbnail.webp` (960×540), `translations/en.json`, `examples/aurora.svg`. Never commit `catalog.toml` — the store generates it.

`--no-link` on the plugin build matters: without it, `nix build .#noctalia-plugin` repoints `./result` at the plugin directory, which has no `bin/`, and `./result/bin/wallpaper-play` then fails with a confusing "No such file".

**When no unit is declared**, which is every install that is not home-manager's, `service.luau` falls back to `systemd-run --user --collect --unit=wallpaper-play -p Restart=on-failure -p EnvironmentFile=…`. It does **not** write a unit file or run `daemon-reload` — a plugin installing units behind the user's back is what gets a store PR rejected. The selected path rides in `EnvironmentFile`, never on the command line. Both units use `Type=notify`: the Rust player validates the selection and initializes GTK before sending `READY=1`; only then may the plugin claim outputs. `noctalia.commandExists("wallpaper-play")` gates the fallback so a missing renderer notifies and returns the outputs instead of leaving a black screen. Tests 14–16 cover all three paths.

**Two home-manager modules, deliberately.** `homeModules.default` declares only the unit. `homeModules.noctalia` imports it and adds the plugin registration. They are split because one module cannot conditionally shape `programs.noctalia.*` from a boolean living at `programs.wallpaper-play.*`: `optionalAttrs` must force the condition to know whether the `programs` key exists, but that condition is part of the value being computed — infinite recursion for any value — while `mkIf` registers a definition against `programs.noctalia` even when false, erroring for anyone without noctalia. **Do not re-merge them.**

**Five traps worth not rediscovering.**
1. noctalia's externally-managed set is runtime-only and clears on restart, so the service re-claims from its script body rather than from `onEnable` (which fires only on explicit enable).
2. Side effects issued from `onExit` are silently discarded by the host, so `setWallpaperEnabled` cannot release outputs there — clearing the plugin's `svg` setting is the supported off-switch.
3. The plugin-source config key is **`plugins.source`, singular** (`config_validate.cpp:739`). `sources` is the C++ struct field name, not the TOML key; writing it validates with only a warning and is then ignored, so nothing loads and nothing starts.
4. Declaring any source drops noctalia's built-in `official`/`community` defaults, so `noctalia-module.nix` re-asserts them.
5. **The SVG is runtime state, not declarative state.** `programs.wallpaper-play.svg` defaults to null and is expected to stay that way whenever the plugin is in play: `plugin.toml` declares `svg` with `default = ""`, `service.luau` takes its "no SVG selected" branch on that value — notify, claim nothing, start nothing — and the user picks a file from the plugin's settings page, at which point `onConfigChanged` starts the renderer. An empty first boot is the designed state, **not** a bug to fix by re-adding a seed. `noctalia-module.nix` still seeds `plugin_settings."theta/wallpaper-play".svg`, but only `mkIf (cfg.enable && cfg.svg != null)`, i.e. only for someone who deliberately pinned one in Nix. Seeding it unconditionally is what the old design did, and it broke the trap 2 off-switch: clearing the field stopped the wallpaper, then the next rebuild re-asserted the seed and turned it back on. A standalone unit requires `cfg.svg` and never reads the picker file. Only SVGs are selectable. Both modules use `WALLPAPER_PLAY_INPUT` for `.reactive.svg` pins and the legacy `WALLPAPER_PLAY_SVG` for plain images. Pin the directory (`"${./art}/scene.reactive.svg"`) to keep siblings in the store. Only the player reads mappings and schemas. The plugin writes `WALLPAPER_PLAY_INPUT` to `~/.local/state/wallpaper-play/env`; it overrides the same variable through systemd, or takes priority over the legacy variable in the player. Clearing the picker empties the file and stops the unit, even after a plugin reload.

`service.luau` compares the previous file with the new selection: `restart` on a changed pick, `start` for an unchanged one. That keeps a plain `systemctl --user restart noctalia` from resetting the animation. Do not invalidate an in-flight start until a replacement has been successfully written.

See the spec for the source references.
