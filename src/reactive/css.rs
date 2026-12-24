use wallpaper_bind::{Cable, Mapping};

pub(super) fn validate(cable: &Cable) -> Result<(), String> {
    cable.validate()?;
    validate_map(
        &cable.map,
        &cable.overrides.values().cloned().collect::<Vec<_>>(),
    )
}

pub(super) fn validate_map(map: &Mapping, overrides: &[serde_json::Value]) -> Result<(), String> {
    let exact = |s: &str| s == s.trim();
    let valid = match map {
        Mapping::ColorRamp { stops } => {
            stops.iter().all(|s| exact(&s.value))
                && overrides.iter().all(|v| v.as_str().is_some_and(exact))
        }
        Mapping::Threshold { stops } => stops.iter().all(|s| s.value.is_number()),
        Mapping::Range { .. } => true,
    };
    if !valid {
        return Err("expected a CSS number or exact hex color".into());
    }
    Ok(())
}

/* Tests adapted from wallpaper.studio.ui/src/bindings.rs.
MIT License

Copyright (c) 2026 theta

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
*/
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use wallpaper_bind::{BatteryState, Output, Samples, Source};

    fn ramp(first: &str) -> Cable {
        serde_json::from_value(
            json!({"source":"battery","map":{"kind":"color_ramp","stops":[
                {"at":0,"value":first},{"at":1,"value":"#00ff00"}
            ]}}),
        )
        .unwrap()
    }

    #[test]
    fn css_uses_the_same_ramps_without_a_scene() {
        let cable = ramp("#ff0000");
        let mut sample = Samples::default();
        assert_eq!(cable.resolve(&sample).unwrap(), None);
        sample.battery_charge = Some(50.);
        assert!(
            matches!(cable.resolve(&sample).unwrap(), Some(Output::Color(c)) if c.as_str() == "#808000")
        );
        sample.battery_state = Some(BatteryState::NoBattery);
        assert_eq!(cable.resolve(&sample).unwrap(), None);
    }

    #[test]
    fn css_colors_are_strict_even_on_unused_branches() {
        assert!(validate(&ramp(" #ff0000")).is_err());
        let mut cable = ramp("#ff0000");
        cable
            .overrides
            .insert(BatteryState::Plugged, json!("#123456 "));
        assert!(validate(&cable).is_err());
    }

    #[test]
    fn css_numbers_are_continuous_or_stepped_and_never_arbitrary_text() {
        let sample = Samples {
            cpu: Some(50.),
            ..Samples::default()
        };
        let numeric: Cable =
            serde_json::from_value(json!({"source":"cpu","map":{"kind":"range","out":[1,0]}}))
                .unwrap();
        assert!(
            matches!(numeric.resolve(&sample).unwrap(), Some(Output::Number(n)) if n.to_string() == "0.5")
        );
        let mut steps: Cable =
            serde_json::from_value(json!({"source":"cpu","map":{"kind":"threshold","stops":[
                {"at":0,"value":0},{"at":0.5,"value":1}
            ]}}))
            .unwrap();
        assert!(
            matches!(steps.resolve(&sample).unwrap(), Some(Output::Number(n)) if n.to_string() == "1")
        );
        steps.source = Source::Battery;
        steps
            .overrides
            .insert(BatteryState::Plugged, json!("0;color:red"));
        assert!(validate(&steps).is_err());
        let bad = serde_json::from_value(
            json!({"source":"cpu","map":{"kind":"threshold","stops":[{"at":0,"value":true}]}}),
        )
        .unwrap();
        assert!(validate(&bad).is_err());
    }
}
