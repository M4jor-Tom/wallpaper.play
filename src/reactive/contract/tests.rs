fn near(actual: f64, expected: f64) {
    assert!((actual - expected).abs() < f64::EPSILON);
}

#[test]
fn payload_contract() {
    let text = include_str!("../../../tests/aurora.signals.schema.json");
    let c = super::Contract::parse(text).unwrap();
    let p = &c.signals["build_progress"];
    near(p.decode("0.75").unwrap(), 0.75);
    let error = p.decode("\"private-payload\"").unwrap_err();
    assert!(error.contains("build_progress") && !error.contains("private-payload"));
    for bad in ["1.5", "\"0.75\"", "true", "null", "0 1"] {
        assert!(p.decode(bad).is_err());
    }
    near(c.signals["notification"].decode("null").unwrap(), 1.);
    assert!(super::Contract::parse(&text.replace("\"default\": 0", "\"default\": 2")).is_err());
}

fn contract(def: &str) -> String {
    format!(
        r#"{{"$schema":"https://json-schema.org/draft/2020-12/schema","$id":"urn:wallpaper:test:signals:1","$defs":{{{def}}}}}"#
    )
}

#[test]
fn scalar_contracts_and_offline_references() {
    let c = super::Contract::parse(&contract(
        r##"
      "count":{"x-kind":"data","type":"integer","minimum":2,"maximum":4},
      "choice":{"x-kind":"data","type":"string","enum":["a","b","c"]},
      "single":{"x-kind":"data","type":"string","enum":["only"]},
      "flag":{"x-kind":"data","type":"boolean"},
      "local":{"x-kind":"data","$ref":"#/$defs/count","type":"integer","minimum":2,"maximum":4}
    "##,
    ))
    .unwrap();
    near(c.signals["count"].decode("2").unwrap(), 2.);
    assert!(c.signals["count"].decode("2.5").is_err());
    near(c.signals["choice"].decode("\"a\"").unwrap(), 0.);
    near(c.signals["choice"].decode("\"b\"").unwrap(), 0.5);
    near(c.signals["choice"].decode("\"c\"").unwrap(), 1.);
    near(c.signals["single"].decode("\"only\"").unwrap(), 0.);
    near(c.signals["flag"].decode("false").unwrap(), 0.);
    near(c.signals["local"].decode("3").unwrap(), 3.);
    assert!(super::Contract::parse(&contract(r#""x":{"x-kind":"data","type":"number","minimum":0,"maximum":1,"properties":{"x":{"$ref":"file:///tmp/schema"}}}"#)).is_err());
    assert!(super::Contract::parse(&contract(r#""x":{"x-kind":"data","type":"number","minimum":0,"maximum":1,"$dynamicRef":"https://example.test/schema"}"#)).is_err());
    assert!(super::Contract::parse(&contract(r#""x":{"x-kind":"data","type":"number","minimum":0,"maximum":1,"$defs":{"nested":{"$id":"file:///x"}}}"#)).is_err());
}

#[test]
fn signal_references_must_be_acyclic() {
    for defs in [
        r##""a":{"x-kind":"data","type":"boolean","$ref":"#/$defs/a"}"##,
        r##""a":{"x-kind":"data","type":"boolean","$ref":"#/$defs/b"},"b":{"x-kind":"data","type":"boolean","allOf":[{"$ref":"#/$defs/a"}]}"##,
    ] {
        assert!(super::Contract::parse(&contract(defs)).is_err());
    }
}

#[test]
fn references_must_name_a_signal_and_fit_the_hop_limit() {
    let mut schema = serde_json::json!({"$defs":{"s0":{"type":"boolean"}}});
    schema["$ref"] = "#/$defs/missing".into();
    assert!(super::schema::check_refs(&schema).is_err());
    schema["$ref"] = "#/$defs/s0".into();
    for i in 1..=33 {
        schema["$defs"][format!("s{i}")] = serde_json::json!({"$ref":format!("#/$defs/s{}", i-1)});
        assert_eq!(super::schema::check_refs(&schema).is_ok(), i <= 32);
    }
}

#[test]
fn boolean_events_are_present_and_map_false_to_zero() {
    let c = super::Contract::parse(&contract(r#""pulse":{"x-kind":"event","type":"boolean"}"#))
        .unwrap();
    near(c.signals["pulse"].decode("false").unwrap(), 0.);
    near(c.signals["pulse"].decode("true").unwrap(), 1.);
}

#[test]
fn numeric_and_enum_events_normalize_payloads_and_require_valid_bounds() {
    let c = super::Contract::parse(&contract(
        r#""count":{"x-kind":"event","type":"number","minimum":0,"maximum":10},"choice":{"x-kind":"event","type":"string","enum":["start","finish"]}"#,
    )).unwrap();
    near(c.signals["count"].decode("7.5").unwrap(), 7.5);
    near(c.signals["count"].bounds(None).unwrap()[1], 10.);
    near(c.signals["choice"].decode("\"finish\"").unwrap(), 1.);
    assert!(c.signals["count"].bounds(Some([2., 2.])).is_err());
    assert!(
        c.signals["count"]
            .bounds(Some([0., f64::INFINITY]))
            .is_err()
    );
}

#[test]
fn rejects_bad_contract_shapes_and_recursive_duplicates() {
    assert!(super::Contract::parse(&contract(r#""x":{"type":"null"}"#)).is_err());
    assert!(
        super::Contract::parse(&contract(
            r#""x":{"x-kind":"other","type":"number","minimum":0,"maximum":1}"#
        ))
        .is_err()
    );
    assert!(
        super::Contract::parse(&contract(
            r#""../x":{"x-kind":"data","type":"number","minimum":0,"maximum":1}"#
        ))
        .is_err()
    );
    let bad_version = contract(r#""x":{"x-kind":"data","type":"number","minimum":0,"maximum":1}"#)
        .replace("signals:1", "signals:01");
    assert!(super::Contract::parse(&bad_version).is_err());
    let duplicate = contract(
        r#""x":{"x-kind":"data","type":"object","properties":{"a":{"type":"string","type":"number"}}}"#,
    );
    assert!(matches!(super::Contract::parse(&duplicate), Err(e) if e.contains("duplicate key")));
}

#[test]
fn bounds_require_finite_increasing_pairs() {
    let c = super::Contract::parse(&contract(
        r#""x":{"x-kind":"data","type":"number","minimum":0,"maximum":2}"#,
    ))
    .unwrap();
    let bounds = c.signals["x"].bounds(None).unwrap();
    near(bounds[0], 0.);
    near(bounds[1], 2.);
    assert!(c.signals["x"].bounds(Some([2., 2.])).is_err());
    assert!(c.signals["x"].bounds(Some([0., f64::INFINITY])).is_err());
}
