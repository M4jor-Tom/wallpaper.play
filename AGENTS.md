# wallpaper.play

Guidance for any coding agent working in this repository. `CLAUDE.md` is a
symlink to this file.

`wallpaper-play` renders an SVG — **including its live CSS animation** — on the Wayland background layer, via a WebKitGTK WebView placed on a `wlr-layer-shell` surface. WebKit is used because it is the only renderer that runs an SVG's CSS animation live; a normal wallpaper tool would rasterize one frozen frame.

`git add` a new file before any `nix` command needs it. A flake's source is the git tree, so an untracked `src/foo.rs` does not exist to `nix build` or `nix develop`.

The renderer must run **inside a running wlr-layer-shell Wayland session** (niri, sway, Hyprland, …); the build, `nix flake check`, the pre-commit hook and every test run anywhere. `cargo test` covers monitor planning, plain pages, CLI preflight (including `tests/input.rs`), reactive parsing, CSS, mappings and signal storage. `tests/wayland.sh` drives the real WebKit layer surfaces, including hotplug, web process termination and input isolation. When checking manually, confirm stderr shows **no** `layer surface` / `not a layer` warnings and the SVG fills the background rather than opening as a window. To see pixels without touching the live desktop, run it in a throwaway compositor: `WLR_BACKENDS=headless WLR_RENDERER=pixman sway -c /dev/null` under a private `XDG_RUNTIME_DIR` (a short path — a socket path caps at 108 bytes), then `grim`. Two captures a second apart must differ, or the animation is not running.

## Quality gates

On every push, `.github/workflows/verify.yml` installs Nix and runs `make verify` in the dev shell; `.githooks/pre-commit` runs `make check`. Keep slow checks out of Git's push path so the SSH connection doesn't time out. **Add checks to the Makefile, not the workflow.** The hooks enter the dev shell themselves unless they already run in it, so they work from any shell; a new tool goes into `devShells.default` in the same change that calls it.

Every tracked file type has a gate — the table is in `docs/superpowers/specs/2026-12-06-rust-rewrite-design.md` — and a new file type needs one added. Rust lint policy is declarative: levels in `Cargo.toml`'s `[lints]`, thresholds in `clippy.toml` (cognitive complexity 10, 40 lines per function, 4 arguments, nesting 3), and `make check`'s `-D warnings` is what turns them into errors. `unsafe` is forbidden, which is also why no test sets an environment variable — that is `unsafe` since edition 2024 — and the `WALLPAPER_PLAY_SVG` fallback is tested by setting the environment on a child process instead.

## Architecture

The Rust crate in `src/` is the renderer and the only part that draws; `flake.nix` packages it alongside the noctalia plugin (`packages.noctalia-plugin`) and the two home-manager modules described in `noctalia-plugin/AGENTS.md`. `input.rs` parses and preflights the CLI input; `main.rs` starts the `gtk::Application`; `plan.rs` diffs the monitors that exist against the surfaces held; `page.rs` builds the HTML wrapper; `surface.rs` is the GTK shell that applies the plan on every hotplug. For each connected monitor it creates a `gtk::ApplicationWindow`, places it on the **BACKGROUND** layer via `gtk4-layer-shell` (all four edges anchored, `exclusive_zone = -1`, keyboard `NONE`), and fills it with a `webkit6::WebView`. The SVG is loaded through a tiny full-viewport HTML wrapper (`object-fit: cover`) so any resolution/aspect fills without letterboxing; the selected file is validated before GTK starts, and its path is percent-encoded into the wrapper's `file://` URI.

**Reactive playback.** `reactive.rs` snapshots the SVG, signal schema and optional sibling mappings before GTK starts. `reactive/live.rs` supplies one shared stylesheet to all views, without a file origin. Mapped data uses local readings and mapped events the library's instants; unmapped signals come from `$XDG_RUNTIME_DIR/wallpaper/`. See `docs/reactive-svg.md` for the file protocol.

**Input selection.** Explicit flags win over the Noctalia picker's `WALLPAPER_PLAY_INPUT`, then the legacy `WALLPAPER_PLAY_SVG` fallback. The picker and Home Manager pins select `.reactive.svg` for reactive playback, ordinary `.svg` for plain images. Only `name.reactive.svg` discovers `name.reactive.json`; never select JSON. Restart after editing artwork, schema or mappings; signal changes do not need a restart.

To verify live playback, run `bash tests/wayland.sh` in the player dev shell with `sway`, `swaymsg`, `grim`, `python3`, and `dbus-run-session` on PATH. The test uses local SVG fixtures and a private session to check animation continuity, hotplug, reactive pixels, resource isolation and restart semantics without modifying the desktop. Use `LONG_RUN=1` to cross the 83-second drift cycle.

**The load-order gotcha (handled by the linker — know it before touching dependencies).** `gtk4-layer-shell` must be loaded *before* `libwayland-client`, or it can't interpose the Wayland connection and GTK silently falls back to a **normal toplevel window** instead of a background surface. **If the wallpaper ever opens as a floating window, this is the first suspect** — run the binary and look for `Failed to initialize layer surface … linked after libwayland`. **One** mechanism, and it is link order. The binary names `libgtk4-layer-shell` as a direct `DT_NEEDED`, because the `gtk4-layer-shell` crate links it, while `libwayland-client` is reached only through `libgtk-4`. The loader resolves symbols breadth-first, every direct dependency before any transitive one, so the shim wins. No line of source arranges this, which is exactly why it has a tripwire: `flake.nix`'s `postInstall` prints the load order (`LD_TRACE_LOADED_OBJECTS=1`, what `ldd` does) and fails the build unless the shim precedes libwayland. Measured on the built binary: position 14 against 75.

What would break it is a dependency that makes `libwayland-client` a *direct* `DT_NEEDED` ahead of the shim, which any crate that links libwayland itself could do. The tripwire catches that at build time; the fix is a `build.rs` emitting `cargo:rustc-link-lib=gtk4-layer-shell`, which puts the shim first on the link line. There is deliberately **no `LD_PRELOAD` wrapper and no `dlopen`**. The Python renderer this replaced needed `ctypes.CDLL(…, RTLD_GLOBAL)` above its `gi` import, plus a Nix substitution of the soname, because PyGObject loads libwayland first. A linked binary has no such problem to solve. **Do not re-add either.**

**Packaging.** `rustPlatform.buildRustPackage` with `cargoLock.lockFile`; `pkg-config` finds `gtk4`, `webkitgtk_6_0` and `gtk4-layer-shell`, and `wrapGAppsHook4` still wraps the binary for GIO modules and schemas. `src` is a `fileset` of `Cargo.toml`, `Cargo.lock`, `src/` and `tests/` only, so editing a doc or the plugin does not rebuild the renderer; the version is read from `Cargo.toml`. There is no crane, so dependencies recompile whenever the crate's sources change. Linux-only (`systems = x86_64/aarch64-linux`). WebKit needs `allow_file_access_from_file_urls(true)` for the `file:`-based wrapper to load the `file://` SVG. `Cargo.toml` enables gtk4's `v4_10` feature for webkit6's sake, not ours: webkit6 0.6 names `gtk::Accessible` without enabling the feature that defines it, and does not compile otherwise.

## Shared mechanisms

- Read the nested `AGENTS.md` first: `src/reactive/` (also for
  `src/reactive.rs`), `noctalia-plugin/` (also for both home-manager modules).
- `.harnesses/` holds the hooks and the reviewer any harness can use;
  `.claude/` and `.pi/` wire them into Claude Code and pi.
- `.harnesses/hooks/format.sh <file>` formats a Rust file the way `make check`
  expects. Call it after an edit when your harness has no hook for that.
- Every tool comes from the flake's dev shell: run the commands below as
  `nix develop --command make verify`, one test as
  `nix develop --command cargo test <name>`, and the renderer as
  `nix run . -- --svg wall.svg` or `--reactive tests/aurora.reactive.svg`.

<!-- bootstrap:begin (managed block: rerun /bootstrap to update) -->
## Commands

```bash
make verify        # the gate: format check, lint, types, tests, mutation on the diff, build
make check         # format check, lint, types (fast)
make test
make mutate        # mutation testing on the diff against master; fails under 80 %
make mutate-full   # mutation testing on the whole code base (CI)
make fmt
```

`make verify` is the command the Definition of Done and CI run. Mutation reports land in `reports/mutation/`;
surviving mutants are printed as `survivor file:line`.
<!-- bootstrap:end -->
