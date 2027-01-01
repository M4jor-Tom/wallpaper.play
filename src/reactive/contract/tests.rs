#[test]
fn payload_contract() {
    let text = include_str!("../../../tests/aurora.signals.schema.json");
    let c = super::Contract::parse(text).unwrap();
    let p = &c.signals["build_progress"];
    assert_eq!(p.decode("0.75").unwrap().as_str(), "0.75");
    let error = p.decode("\"private-payload\"").unwrap_err();
    assert!(error.contains("build_progress") && !error.contains("private-payload"));
    for bad in ["1.5", "\"0.75\"", "true", "null", "0 1"] {
        assert!(p.decode(bad).is_err());
    }
    assert_eq!(
        c.signals["notification"].decode("null").unwrap().as_str(),
        "1"
    );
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
    assert_eq!(c.signals["count"].decode("2").unwrap().as_str(), "2");
    assert!(c.signals["count"].decode("2.5").is_err());
    assert_eq!(c.signals["choice"].decode("\"a\"").unwrap().as_str(), "0");
    assert_eq!(c.signals["choice"].decode("\"b\"").unwrap().as_str(), "0.5");
    assert_eq!(c.signals["choice"].decode("\"c\"").unwrap().as_str(), "1");
    assert_eq!(
        c.signals["single"].decode("\"only\"").unwrap().as_str(),
        "0"
    );
    assert_eq!(c.signals["flag"].decode("false").unwrap().as_str(), "0");
    assert_eq!(c.signals["local"].decode("3").unwrap().as_str(), "3");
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
    assert_eq!(c.signals["pulse"].decode("false").unwrap().as_str(), "0");
    assert_eq!(c.signals["pulse"].decode("true").unwrap().as_str(), "1");
}

#[test]
fn numeric_and_enum_events_preserve_units_and_encode_choices() {
    let c = super::Contract::parse(&contract(
        r#""count":{"x-kind":"event","type":"number","minimum":0,"maximum":10},"choice":{"x-kind":"event","type":"string","enum":["start","finish"]}"#,
    )).unwrap();
    assert_eq!(c.signals["count"].decode("7.5").unwrap().as_str(), "7.5");
    assert_eq!(
        c.signals["choice"].decode("\"finish\"").unwrap().as_str(),
        "1"
    );
    assert!(c.signals["count"].decode("11").is_err());
    let default = contract(r#""pulse":{"x-kind":"event","type":"boolean","default":true}"#);
    assert!(super::Contract::parse(&default).is_err());
}

#[test]
fn rejects_bad_contract_shapes_and_recursive_duplicates() {
    assert!(super::Contract::parse(&contract(r#""x":{"type":"null"}"#)).is_err());
    assert!(super::Contract::parse(&contract(r#""x":{"x-kind":"data","type":"null"}"#)).is_err());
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
    for fields in [
        r#""minimum":0"#,
        r#""maximum":2"#,
        r#""minimum":2,"maximum":2"#,
        r#""minimum":3,"maximum":2"#,
        r#""minimum":0,"maximum":1e999"#,
    ] {
        let def = format!(r#""x":{{"x-kind":"data","type":"number",{fields}}}"#);
        assert!(super::Contract::parse(&contract(&def)).is_err(), "{def}");
    }
    let def = contract(r#""x":{"x-kind":"data","type":"number"}"#);
    let c = super::Contract::parse(&def).unwrap();
    assert_eq!(
        c.signals["x"].decode("9007199254740993").unwrap().as_str(),
        "9007199254740993"
    );
}

#[test]
fn only_signal_names_can_become_property_names() {
    let boolean = |key: &str| contract(&format!(r#""{key}":{{"x-kind":"data","type":"boolean"}}"#));
    assert!(super::Contract::parse(&boolean(&"a".repeat(64))).is_ok());
    for key in [
        "",
        "_x",
        "Upper",
        "x-y",
        "--x",
        "0",
        "x;fill:red",
        &"a".repeat(65),
    ] {
        assert!(super::Contract::parse(&boolean(key)).is_err(), "{key}");
    }
}

#[test]
fn final_colors() {
    let text = contract(
        r##""ink":{"x-kind":"data","type":"string","format":"color","default":"#112233"}"##,
    );
    let c = super::Contract::parse(&text).unwrap();
    let ink = &c.signals["ink"];
    assert_eq!(ink.default.as_ref().unwrap().as_str(), "#112233");
    assert_eq!(
        ink.decode(r##""#00FF0080""##).unwrap().as_str(),
        "#00ff0080"
    );
    for value in [
        " #abcdef",
        "#abcdef\n",
        "#abc",
        "#112233;fill:red",
        "#12345g",
    ] {
        assert!(ink.decode(&serde_json::json!(value).to_string()).is_err());
    }
    assert!(super::Contract::parse(&text.replace("#112233", "#fff")).is_err());
    assert!(super::Contract::parse(&text.replace("color", "text")).is_err());
}
