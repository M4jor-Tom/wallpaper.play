# src/reactive

Guidance for any coding agent working in this directory. `CLAUDE.md` is a
symlink to this file; the root `AGENTS.md` covers the whole renderer.

**Reactive SVGs** use `--reactive` or the Noctalia picker suffixes `.reactive.svg` and `.reactive.json` (see `docs/reactive-svg.md`). `src/reactive.rs` validates a startup snapshot. `src/reactive/live.rs` loads SVG bytes without a file origin or scripting, and shares one WebKit user stylesheet across displays. `src/reactive/css.rs` accepts only numbers and exact hex colors from `wallpaper-bind`, sampled once per second. `--svg` and `WALLPAPER_PLAY_SVG` remain plain image mode even on annotated files.

Before merging a change here or to `src/reactive.rs`, follow the review in
`.harnesses/agents/reactive-reviewer.md`.
