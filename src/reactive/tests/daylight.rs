use super::*;

#[test]
fn daylight_threshold_switches_at_fifty_percent_and_missing_removes_it() {
    let bindings = parse(
        r#"<threshold name="--day" source="daylight">
            <stop at="0" value="0"/><stop at="50" value="1"/>
        </threshold>"#,
    );
    for (daylight, want) in [(Some(49.9), "--day:0.0 "), (Some(50.), "--day:1.0 ")] {
        let samples = Samples {
            daylight,
            ..Samples::default()
        };
        assert!(
            stylesheet(&bindings, &BTreeMap::new(), &samples)
                .unwrap()
                .contains(want)
        );
    }
    assert!(
        stylesheet(&bindings, &BTreeMap::new(), &Samples::default())
            .unwrap()
            .is_empty()
    );
}
