use wallpaper_bind::{Cable, Mapping, Output, Samples};

pub(super) fn validate(cable: &Cable) -> Result<(), String> {
    cable.validate()?;
    let exact = |s: &str| s == s.trim();
    let valid = match &cable.map {
        Mapping::ColorRamp { stops } => {
            stops.iter().all(|s| exact(&s.value))
                && cable
                    .overrides
                    .values()
                    .all(|v| v.as_str().is_some_and(exact))
        }
        Mapping::Threshold { stops } => stops.iter().all(|s| s.value.is_number()),
        Mapping::Range { .. } => true,
    };
    if !valid {
        return Err("expected a CSS number or exact hex color".into());
    }
    Ok(())
}

pub(super) fn value(cable: &Cable, samples: &Samples) -> Result<Option<String>, String> {
    match cable.resolve(samples)? {
        None => Ok(None),
        Some(Output::Number(n)) => Ok(Some(n.to_string())),
        Some(Output::Color(v)) => Ok(Some(v.as_str().to_ascii_lowercase())),
        Some(Output::Flag(_) | Output::Choice(_)) => Err("expected a CSS number or color".into()),
    }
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
    use wallpaper_bind::{BatteryState, Source};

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
        assert_eq!(value(&cable, &sample).unwrap(), None);
        sample.battery_charge = Some(50.);
        assert_eq!(value(&cable, &sample).unwrap().as_deref(), Some("#808000"));
        sample.battery_state = Some(BatteryState::NoBattery);
        assert_eq!(value(&cable, &sample).unwrap(), None);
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
        let numeric =
            serde_json::from_value(json!({"source":"cpu","map":{"kind":"range","out":[1,0]}}))
                .unwrap();
        assert_eq!(value(&numeric, &sample).unwrap().as_deref(), Some("0.5"));
        let mut steps =
            serde_json::from_value(json!({"source":"cpu","map":{"kind":"threshold","stops":[
                {"at":0,"value":0},{"at":0.5,"value":1}
            ]}}))
            .unwrap();
        assert_eq!(value(&steps, &sample).unwrap().as_deref(), Some("1"));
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
