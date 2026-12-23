# Draw a reactive wallpaper

Start with [Aurora](../tests/aurora.reactive.svg). Open it in a browser to see the turquoise fallback, or play it with battery charge mapped from red to green:

```sh
wl-svg-bg --reactive tests/aurora.reactive.svg
wl-svg-bg --reactive tests/cpu.reactive.json  # use CPU instead, keep RAM
wl-svg-bg --svg tests/aurora.reactive.svg     # no system readings
```

In Noctalia's **Wallpaper file** picker, choose `name.reactive.svg` or `name.reactive.json` to opt in. Other `.svg` files are images and other `.json` files are Studio projects. The CLI's `--reactive` accepts any `.svg` or `.json` filename. No adjacent profile is loaded automatically. Restart the player after edits (`systemctl --user restart wl-svg-bg.service` for Noctalia). Readings update once a second without restarting the wallpaper.

## Add bindings to your SVG

Add one `bindings` block inside a top-level SVG `metadata` element. Some drawing tools flatten the SVG on export; add the metadata and CSS **after** export unless your editor preserves them.

```xml
<metadata>
  <bindings xmlns="urn:wl-svg-bg:bindings:1">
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

- `battery`, `cpu`, `ram`, `gpu` and `daylight` use 0–100 percent. For `temperature` (°C), `upload` and `download` (Mbit/s), set increasing `low` and `high` bounds. Inputs are clamped to those bounds. Daylight is geometric solar elevation mapped from −6° (0%) through the horizon (50%) to +6° (100%), not measured brightness. Configure local coordinates in `wallpaper/location.json` under `$XDG_CONFIG_HOME` (default `~/.config`); without valid coordinates, daylight is unavailable and CSS fallbacks apply. The setting is local and is never embedded in the SVG or a Studio project.
- `range` maps to unitless `min` and `max`, which may be reversed. Supply units in CSS, e.g. `calc(var(--heat, 0) * 1turn)`.
- XML `at` is a percentage of the input range, **not** a raw temperature or rate. Stops must increase from left to right within 0–100. `color` interpolates two or more `#rrggbb` or `#rrggbbaa` stops. `threshold` starts at zero and takes the last numeric stop reached, including equality. JSON profile stops use fractions from 0 to 1 instead, so XML `50` becomes JSON `0.5`; the daylight threshold above switches at 50% (the horizon).
- Battery-only `override` values take precedence for `ON_BATTERY`, `PLUGGED` or `NO_BATTERY`. Without a matching override, a missing reading removes the property and restores the CSS fallback. Zero is a reading.

Use a `viewBox` with `preserveAspectRatio="xMidYMid slice"` for full coverage. Changing a color does not restart an unrelated animation; changing its timing in your CSS can. Use trusted, self-contained UTF-8 SVGs up to 16 MiB, 250,000 XML nodes and 256 levels of nesting. Scripts, media and external resources are disabled. DTDs and stylesheet processing instructions are rejected. Internal references such as `url(#glow)` work. The player does not sanitize files for use elsewhere.

## Override a binding without editing the drawing

Copy [the CPU profile](../tests/cpu.reactive.json) next to the SVG. Keep `version: 1`; `svg` is a relative path to a local SVG under the profile directory. Absolute paths, URLs, `..` and symlinks escaping that directory are rejected. Profiles require Linux `openat2` (5.6+). The UTF-8 JSON limit is 1 MiB.

Each entry in `overrides` replaces a whole binding by name and must retain its output type (number or color). An empty object keeps all defaults. Use `source` and `map`, optional `bounds: [low, high]` for input units, and optional battery `overrides` keyed by state. Map kinds are `range` with `out: [min, max]`, or `color_ramp` and `threshold` with `stops`. JSON `at` is a **fraction from 0 to 1**, so XML `75` becomes JSON `0.75`.

If CPU becomes unavailable with the example profile, the accent returns to turquoise, not the battery color. Select the SVG alone to restore the artist's mappings. Neither file is modified.
