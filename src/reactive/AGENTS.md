# src/reactive

Guidance for any coding agent working in this directory. `CLAUDE.md` is a
symlink to this file; the root `AGENTS.md` covers the whole renderer.

**Reactive SVGs** use `--reactive` or the Noctalia picker suffix `.reactive.svg` (see `docs/reactive-svg.md`). `src/reactive.rs` validates a startup snapshot of one `urn:wallpaper-play:signals:3` block and its inline or sibling schema. Only `name.reactive.svg` discovers an optional `name.reactive.json`. `mappings.rs` binds data to a cable or an event to a `wallpaper_bind::Event`, and removes every mapped signal from the external contract before opening the publication store. Poll once per second; create a system sampler only for nonempty mappings, restricted to the mapped sources and events. `live.rs` loads SVG bytes without a file origin or scripting, and shares one WebKit user stylesheet across displays. `css.rs` emits only validated numbers and hex colors as `--<signal>`. `--svg` and `WALLPAPER_PLAY_SVG` remain plain image mode even on annotated files.

Before merging a change here or to `src/reactive.rs`, follow the review in
`.harnesses/agents/reactive-reviewer.md`.
