# Draw a reactive wallpaper

**Choose the SVG, not the JSON.** [Aurora](../tests/aurora.reactive.svg) declares two signals: a color called `accent` and a number called `intensity`. Its optional [mapping file](../tests/aurora.reactive.json) turns battery charge into a red-to-green glow and RAM usage into brightness. Open the SVG alone in a browser to see the turquoise fallback.

```sh
wallpaper-play --reactive tests/aurora.reactive.svg       # battery and RAM
wallpaper-play --reactive tests/aurora-user.reactive.svg  # external publishers only
wallpaper-play --svg tests/aurora.reactive.svg            # plain image, ignore metadata and mappings
```

In Noctalia's **Wallpaper file** picker, `WALLPAPER_PLAY_INPUT` and Home Manager, select `name.reactive.svg` for reactive playback. Other `.svg` files are plain images. Pin the **directory** in Nix to retain siblings: `programs.wallpaper-play.svg = "${./art}/name.reactive.svg";`. Explicit CLI flags take precedence over the picker, then the legacy `WALLPAPER_PLAY_SVG` fallback, which always means plain playback.

For `name.reactive.svg`, the player looks only for `name.reactive.json` beside it. A missing file means no mappings; a present but invalid, unsafe or unreadable file stops startup. Explicit `--reactive name.svg` reads the declared signals but never looks for `name.json`. Old XML bindings and selectable JSON profiles are not supported.

Restart after editing the SVG, schema or mappings (`systemctl --user restart wallpaper-play.service` for Noctalia). The player validates a snapshot before starting GTK. Readings, events and publications update once a second without restarting animations.

## Declare final values in the SVG

Add one `signals` block to top-level SVG `metadata`. Use the variables in your drawing with CSS fallbacks. For example:

```xml
<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 2 1" preserveAspectRatio="xMidYMid slice">
  <metadata>
    <signals xmlns="urn:wallpaper-play:signals:3">
      <schema>{
        "$schema": "https://json-schema.org/draft/2020-12/schema",
        "$id": "urn:wallpaper:glow:signals:1",
        "$defs": {
          "accent": {"x-kind":"data", "type":"string", "format":"color"},
          "intensity": {"x-kind":"data", "type":"number", "minimum":0, "maximum":1, "default":0.5}
        }
      }</schema>
    </signals>
  </metadata>
  <rect width="2" height="1" style="fill:var(--accent,#5eead4);opacity:var(--intensity,0.5)"/>
</svg>
```

Use either one inline `schema` child or a `schema` attribute naming a sibling file, as in [Aurora for external publishers](../tests/aurora-user.reactive.svg): `<signals xmlns="urn:wallpaper-play:signals:3" schema="aurora.signals.schema.json"/>`. The filename must end in `.signals.schema.json` with no directory prefix. References must be local `#/$defs/<name>` pointers, acyclic and at most 32 hops deep.

Each entry in the nonempty `$defs` declares `x-kind` (`data` or `event`) and a scalar type. Names match `[a-z][a-z0-9_]{0,63}` and directly supply `--<name>` on the SVG root. A child declaration with the same name shadows the inherited value.

- Numbers and integers keep their values. Specify both `minimum` and `maximum` or neither. Bounds validate, never rescale. Supply CSS units where needed, e.g. `calc(var(--angle, 0) * 1deg)`.
- Colors are strings with `format: "color"`: exactly `#rrggbb` or `#rrggbbaa`, including defaults and publications.
- Booleans become 0 or 1. String enums become their index divided by the last index (0 for a single choice). A `null` event becomes 1. Only data can have a `default`, which must satisfy its schema.

Use trusted, self-contained UTF-8 files. Reactive playback requires Linux `openat2` (5.6+) and regular files without symlinks, including parent directories. The SVG limit is 16 MiB, 250,000 XML nodes and 256 nesting levels; each schema or mapping is limited to 1 MiB. Scripts, media and external resources are disabled. Self-contained `data:` images and fonts and internal references such as `url(#glow)` work. DTDs and stylesheet processing instructions are rejected. The player does not sanitize files for use elsewhere.

## Map local readings without changing the drawing

Save the SVG above as `glow.reactive.svg` and the following as `glow.reactive.json`. These mappings also work with the checked-in Aurora SVG. At 25% CPU the player supplies `--intensity:0.25`. Change `cpu` to `ram` and restart to use memory instead.

```json
{
  "version": 1,
  "mappings": {
    "accent": {
      "source": "battery",
      "map": {"kind": "color_ramp", "stops": [
        {"at": 0, "value": "#ff0000"}, {"at": 0.75, "value": "#00ff00"}
      ]},
      "overrides": {"PLUGGED": "#6699ff", "NO_BATTERY": "#5eead4"}
    },
    "intensity": {"source": "cpu", "map": {"kind": "range", "out": [0, 1]}}
  }
}
```

Use only `version: 1` and `mappings`. Keys are declared signal names, not CSS names. Unknown fields, duplicate keys and incompatible targets fail startup. Every endpoint, stop and state value must satisfy the target schema, even on inactive branches.

A data signal takes one `source`:

| Source | Reading | Input |
|---|---|---|
| `battery` | charge | percent |
| `battery_health` | full charge against design charge | percent |
| `power` | watts drawn from the battery, 0 while it is not discharging | bounded |
| `cpu` | processor use | percent |
| `cpu_peak` | use of the busiest core | percent |
| `ram` | memory in use | percent |
| `swap` | swap in use; no reading without swap | percent |
| `gpu` | graphics processor use | percent |
| `pressure` | highest 10-second stall share among CPU, memory and I/O | percent |
| `disk_io` | share of the last second the busiest disk spent on I/O | percent |
| `forks` | processes created per second | bounded |
| `temperature` | °C | bounded |
| `fan` | fastest fan, RPM | bounded |
| `uptime` | hours since boot | bounded |
| `upload`, `download` | Mbit/s | bounded |
| `wifi` | link quality | percent |
| `brightness` | backlight level | percent |
| `displays` | number of connected outputs | bounded |
| `sound`, `mic` | 100 while a playback or capture stream is running, else 0 | percent |
| `typing` | keys per second on a built-in (PS/2) keyboard; no reading for USB keyboards | bounded |
| `daylight` | solar elevation from −6° (0) through the horizon (50) to +6° (100) | percent |
| `sun_arc` | 0 at sunrise, 50 at solar noon, 100 at sunset, held at the ends overnight; no reading where the sun does not rise | percent |
| `moon` | position in the lunar cycle: 0 new, 50 full, 100 new again; mean phase, within about 14 hours of the true one | percent |
| `season` | position in the year: 0 at the local winter solstice, 25 spring equinox, 50 summer solstice, 75 autumn equinox | percent |

- The player reads only the sources and events the mapping file names, once a second; an unused source costs nothing.
- Percent sources use 0–100. Bounded ones need increasing input `bounds` such as `[35, 85]` alongside `source`. Inputs are clamped to those bounds.
- `range` maps to numeric `out: [min, max]`, which may be reversed. `threshold` takes the last numeric stop reached, including equality, and must start at zero. `color_ramp` interpolates two or more hex colors. Stop positions `at` are strictly increasing **fractions from 0 to 1**: `0.75` means 75% of the input range, not a raw temperature or rate.
- Only `battery` supports `overrides`. A matching `ON_BATTERY`, `PLUGGED` or `NO_BATTERY` value takes precedence over charge.
- On laptops whose driver asks the firmware (Dell), each `fan` read takes about 10 ms, once a second while it is mapped.
- `sound` and `mic` stay at 100 for about five seconds after the stream ends, because the sound server keeps the device open that long.
- `daylight` and `sun_arc` are geometric, not measured brightness; they need coordinates, as does `season` for its hemisphere. `moon` needs only the clock. Configure coordinates locally in `wallpaper/location.json` under `$XDG_CONFIG_HOME` (default `~/.config`); the file must be regular, not a symlink, and at most 4096 bytes. Without valid coordinates `daylight`, `sun_arc` and `season` are unavailable.

### React to a system event

An entry with the single field `event` binds an `x-kind: event` signal to an instant instead of a reading. `plug` is the charger being connected, `unplug` its removal:

```json
{
  "version": 1,
  "mappings": {
    "charger_in": {"event": "plug"},
    "charger_out": {"event": "unplug"}
  }
}
```

The event carries no payload, so the target must accept `null`, e.g. `"charger_in": {"x-kind":"event", "type":"null"}`. The player supplies `--charger_in:1` for one tick after the charger is connected, then removes it for at least one tick. Several signals can bind the same event. A `source` cannot target an event signal, nor an `event` a data signal. Nothing is queued: a change made while the player is stopped is missed.

### One producer per signal

Each signal has one producer until restart. A mapped name ignores publications even if the reading is missing or the event never happens; the player opens no queue for a bound event. An unavailable or invalid result uses the schema default, otherwise the player removes the property so CSS can fall back. Zero is a reading. Remove a mapping to publish that signal externally; remove the file or use `"mappings": {}` to disable system sampling entirely.

## Publish data and events

The [external example](../tests/aurora-user.reactive.svg) uses [this schema](../tests/aurora.signals.schema.json) with `$id` `urn:wallpaper:aurora:signals:1`. Its left half shows `build_progress` (default 0); its right half flashes on `notification`. The artwork version in `$id` is independent of the XML namespace and mapping versions.

The player owns the private runtime namespace at `$XDG_RUNTIME_DIR/wallpaper/<id>/v<version>/`, derived from the schema `$id`, not from the SVG filename. Aurora therefore uses `$XDG_RUNTIME_DIR/wallpaper/aurora/v1/`. Do not put runtime files beside the artwork. The version is part of the protocol path; a breaking contract uses a new version rather than silently changing v1. The runtime root must be private (0700). Publishers may create directories first; all must be user-owned, without symlinks or group/other write access. Runtime files are local; do not put secrets in them.

After starting the player, publish a JSON value (up to 64 KiB) by writing a temporary sibling and atomically renaming it into place. This stdlib-only example matches the fixture's `build_progress` definition:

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

A malformed update leaves the last valid value in place. Remove a data file to return to its schema default or CSS fallback. Publish an event by atomically creating one uniquely named JSON file in `events/<name>/`; the fixture's notification is a `null` payload:

```python
for _ in range(3):
    publish(root / 'events/notification' / f'{uuid.uuid4()}.json', None)
```

One player consumes a runtime namespace. That player consumes the queue of every unmapped event, even those not referenced by the drawing; multiple players must not consume the same namespace. A valid event supplies a property for one tick followed by a gap tick with no property; its payload must match the schema. Malformed event files are discarded. A queued event survives player restart, so an event not removed before shutdown or a crash can be replayed. The player polls once a second, so delivery is not immediate, and the filesystem protocol makes no ordering guarantee between distinct event files. Do not rely on event ordering or use events for durable history.
