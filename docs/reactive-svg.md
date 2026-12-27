# Draw a reactive wallpaper

Start with [Aurora](../tests/aurora.reactive.svg). Open it in a browser to see the turquoise fallback, or play it with battery charge mapped from red to green:

```sh
wallpaper-play --reactive tests/aurora.reactive.svg
wallpaper-play --reactive tests/cpu.reactive.json  # use CPU instead, keep RAM
wallpaper-play --svg tests/aurora.reactive.svg     # no system readings
```

In Noctalia's **Wallpaper file** picker, choose `name.reactive.svg` or `name.reactive.json` to opt in. Other `.svg` files are images. The picker rejects other `.json` files. The CLI's `--reactive` accepts any `.svg` or `.json` filename. No adjacent profile is loaded automatically. Restart the player after edits (`systemctl --user restart wallpaper-play.service` for Noctalia). Readings update once a second without restarting the wallpaper.

## Add bindings to your SVG

Add one `bindings` block inside a top-level SVG `metadata` element. Some drawing tools flatten the SVG on export; add the metadata and CSS **after** export unless your editor preserves them.

```xml
<metadata>
  <bindings xmlns="urn:wallpaper-play:bindings:1">
    <color name="--accent" source="battery">
      <stop at="0" value="#ff0000"/>
      <stop at="100" value="#00ff00"/>
      <override state="PLUGGED" value="#6699ff"/>
    </color>
    <range name="--heat" source="temperature" low="35" high="85" min="0" max="1"/>
    <threshold name="--busy" source="cpu">
      <stop at="0" value="0"/>
      <stop at="75" value="1"/>
    </threshold>
    <threshold name="--day" source="daylight">
      <stop at="0" value="0"/><stop at="50" value="1"/>
    </threshold>
    <color name="--sky" source="daylight">
      <stop at="0" value="#081027"/>
      <stop at="100" value="#66bbff"/>
    </color>
  </bindings>
</metadata>
```

Use the variables in your artwork. The player supplies values on the SVG root; a child declaration with the same name shadows the inherited value. Names are unique, case-sensitive and match `--[A-Za-z_][A-Za-z0-9_-]*`.

```xml
<circle cx="100" cy="100" r="80" style="fill:var(--accent, #5eead4); opacity:calc(0.4 + 0.6 * var(--heat, 0.5))"/>
<text x="100" y="100" style="opacity:var(--busy, 0)">Busy</text>
<text x="100" y="140" style="opacity:var(--day, 0)">Daylight</text>
<rect width="100%" height="100%" style="fill:var(--sky, #081027)"/>
```

- `battery`, `cpu`, `ram`, `gpu` and `daylight` use 0–100 percent. For `temperature` (°C), `upload` and `download` (Mbit/s), set increasing `low` and `high` bounds. Inputs are clamped to those bounds. Daylight is geometric solar elevation mapped from −6° (0%) through the horizon (50%) to +6° (100%), not measured brightness. Configure local coordinates in `wallpaper/location.json` under `$XDG_CONFIG_HOME` (default `~/.config`); the file must be a regular, non-symlink file no larger than 4096 bytes. Invalid files are ignored, so without valid coordinates daylight is unavailable and CSS fallbacks apply. The player keeps the setting local and never writes it to the SVG.
- `range` maps to unitless `min` and `max`, which may be reversed. Supply units in CSS, e.g. `calc(var(--heat, 0) * 1turn)`.
- XML `at` is a percentage of the input range, **not** a raw temperature or rate. Stops must increase from left to right within 0–100. `color` interpolates two or more `#rrggbb` or `#rrggbbaa` stops. `threshold` starts at zero and takes the last numeric stop reached, including equality. JSON profile stops use fractions from 0 to 1 instead, so XML `50` becomes JSON `0.5`; the daylight threshold above switches at 50% (the horizon).
- Battery-only `override` values take precedence for `ON_BATTERY`, `PLUGGED` or `NO_BATTERY`. Without a matching override, a missing reading removes the property and restores the CSS fallback. Zero is a reading.

Use a `viewBox` with `preserveAspectRatio="xMidYMid slice"` for full coverage. Changing a color does not restart an unrelated animation; changing its timing in your CSS can. Use trusted, self-contained UTF-8 SVGs up to 16 MiB, 250,000 XML nodes and 256 levels of nesting. Reactive playback requires Linux `openat2` (5.6+). Scripts, media and external resources are disabled. Self-contained `data:` images and fonts are allowed. DTDs and stylesheet processing instructions are rejected. Internal references such as `url(#glow)` work. The player does not sanitize files for use elsewhere.

## Override a binding without editing the drawing

Copy [the CPU profile](../tests/cpu.reactive.json) next to the SVG. Keep `version: 1`; `svg` is a relative path to a local SVG under the profile directory. Absolute paths, URLs and `..` are rejected. A profile may use a relative v1 SVG symlink confined to the SVG's directory. A directly selected v1 SVG may also be an absolute or out-of-directory symlink, for example to the Nix store. The UTF-8 JSON limit is 1 MiB.

Each entry in `overrides` replaces a whole binding by name and must retain its output type (number or color). An empty object keeps all defaults. Use `source` and `map`, optional `bounds: [low, high]` for input units, and optional battery `overrides` keyed by state. Map kinds are `range` with `out: [min, max]`, or `color_ramp` and `threshold` with `stops`. JSON `at` is a **fraction from 0 to 1**, so XML `75` becomes JSON `0.75`.

If CPU becomes unavailable with the example profile, the accent returns to turquoise, not the battery color. Select the SVG alone to restore the artist's mappings. Neither file is modified.

## Publish user signals

The [Aurora signal SVG](../tests/aurora-user.reactive.svg) declares user-controlled signals in the [schema fixture](../tests/aurora.signals.schema.json). A binding uses `source="user.<name>"`; `<name>` must match a key under the schema's `#/$defs/<name>` JSON Pointer. Use `<bindings xmlns="urn:wallpaper-play:bindings:2">`. Either embed the schema in one `<schema>` child or name a single `*.signals.schema.json` file with the `schema` attribute. The sidecar lives beside the SVG (not the profile), without a path prefix. Neither the v2 SVG itself nor the sidecar may be a symlink. Both schema forms are limited to 1 MiB. References must point to local `#/$defs/<name>` entries and be acyclic, at most 32 hops. The schema `$id` is `urn:wallpaper:<id>:signals:<version>`: Aurora's `aurora` id and version `1` define the runtime path below. Each definition needs `x-kind: "data"` or `"event"`. Definitions specify their JSON type, numeric bounds when applicable, and an optional data default. Defaults are used when data has not been published; malformed data updates leave the last valid value in place.

The player owns the private runtime namespace at `$XDG_RUNTIME_DIR/wallpaper/<id>/v<version>/`, derived from the schema `$id`, not from the SVG filename. Aurora therefore uses `$XDG_RUNTIME_DIR/wallpaper/aurora/v1/`. Do not put runtime files beside the artwork. The version is part of the protocol path; a breaking contract uses a new version rather than silently changing v1. The runtime root must be private (0700). Publishers may create directories first; all must be user-owned, without symlinks or group/other write access. Runtime files are local; do not put secrets in them.

Publish data by writing a temporary sibling and atomically renaming it into place. This stdlib-only example matches the fixture's `build_progress` definition:

```python
import json, os, uuid
from pathlib import Path
root = Path(os.environ['XDG_RUNTIME_DIR']) / 'wallpaper/aurora/v1'
def publish(path, value):
    tmp = path.with_name('.' + uuid.uuid4().hex + '.tmp')
    tmp.write_text(json.dumps(value, allow_nan=False), encoding='utf-8')
    tmp.replace(path)

progress = root / 'data/build_progress.json'
publish(progress, 0.75)
```

Remove a data file to return to its schema default or CSS fallback. Publish an event by atomically creating one uniquely named JSON file in `events/<name>/`; the fixture's notification is a `null` payload:

```python
for _ in range(3):
    publish(root / 'events/notification' / f'{uuid.uuid4()}.json', None)
```

One player consumes a runtime namespace. That player consumes all declared event queues, even those with no current binding; multiple players must not consume the same namespace. A valid event produces one pulse followed by a gap tick; its payload must match the schema. Malformed event files are discarded. A queued event survives player restart, so an event not removed before shutdown or a crash can be replayed. The player polls once a second, so delivery is not immediate, and the filesystem protocol makes no ordering guarantee between distinct event files. Do not rely on event ordering or use events for durable history.
