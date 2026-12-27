use super::*;
use crate::reactive::contract::Contract;
use std::{fs, os::unix::fs::PermissionsExt};

fn contract(event_type: &str) -> Contract {
    let text = format!(
        r#"{{"$schema":"https://json-schema.org/draft/2020-12/schema","$id":"urn:wallpaper:test:signals:1","$defs":{{"notification":{{"x-kind":"event","type":"{event_type}"}},"retained":{{"x-kind":"data","type":"number","minimum":0,"maximum":1,"default":0}},"plain":{{"x-kind":"data","type":"number","minimum":0,"maximum":1}}}}}}"#
    );
    Contract::parse(&text).unwrap()
}

fn input(event_type: &str) -> (tempfile::TempDir, Inputs) {
    let root = tempfile::tempdir().unwrap();
    fs::set_permissions(root.path(), fs::Permissions::from_mode(0o700)).unwrap();
    let inputs = Inputs::open(root.path(), contract(event_type)).unwrap();
    (root, inputs)
}

#[test]
fn event_gap_and_restart_retained_value() {
    let (root, mut inputs) = input("null");
    let dir = root.path().join("wallpaper/test/v1/events/notification");
    for id in [
        "11111111-1111-1111-1111-111111111111",
        "22222222-2222-2222-2222-222222222222",
        "33333333-3333-3333-3333-333333333333",
    ] {
        fs::write(dir.join(format!("{id}.json")), "null").unwrap();
    }
    let mut trace = Vec::new();
    for _ in 0..6 {
        let values = inputs.sample();
        trace.push(values.get("notification").copied());
        inputs.ack();
    }
    assert_eq!(trace, [Some(1.), None, Some(1.), None, Some(1.), None]);
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 0);
    let mut reopened = Inputs::open(root.path(), contract("null")).unwrap();
    assert_eq!(reopened.sample().get("notification"), None);

    let data = root.path().join("wallpaper/test/v1/data/retained.json");
    let mut inputs = Inputs::open(root.path(), contract("null")).unwrap();
    assert_eq!(inputs.sample().get("retained"), Some(&0.));
    fs::write(&data, "\"bad first write\"").unwrap();
    assert_eq!(inputs.sample().get("retained"), Some(&0.));
    fs::write(&data, "0.75").unwrap();
    assert_eq!(inputs.sample().get("retained"), Some(&0.75));
    fs::write(&data, "\"oops\"").unwrap();
    assert_eq!(inputs.sample().get("retained"), Some(&0.75));
    fs::remove_file(&data).unwrap();
    assert_eq!(inputs.sample().get("retained"), Some(&0.));
    assert_eq!(inputs.sample().get("plain"), None);
}

#[test]
fn unused_data_is_not_sampled_but_bound_signals_recover_after_an_error() {
    let (root, mut inputs) = input("null");
    inputs.retain(&BTreeSet::from(["plain".into()]));
    let data = root.path().join("wallpaper/test/v1/data/plain.json");
    fs::write(&data, "false").unwrap();
    assert!(inputs.sample().is_empty());
    assert!(inputs.invalid_data.contains("plain"));
    fs::write(&data, "0.5").unwrap();
    assert_eq!(inputs.sample(), BTreeMap::from([("plain".into(), 0.5)]));
    assert!(inputs.invalid_data.is_empty());
}

#[test]
fn unacknowledged_events_survive_restart_and_data_keys_sample_together() {
    let (root, mut inputs) = input("null");
    let event = root
        .path()
        .join("wallpaper/test/v1/events/notification/11111111-1111-1111-1111-111111111111.json");
    fs::write(&event, "null").unwrap();
    assert_eq!(inputs.sample().get("notification"), Some(&1.));
    drop(inputs);
    let mut reopened = Inputs::open(root.path(), contract("null")).unwrap();
    assert_eq!(reopened.sample().get("notification"), Some(&1.));
    reopened.ack();
    let data = root.path().join("wallpaper/test/v1/data");
    fs::write(data.join("retained.json"), "0.25").unwrap();
    fs::write(data.join("plain.json"), "0.5").unwrap();
    let values = reopened.sample();
    assert_eq!(values.get("retained"), Some(&0.25));
    assert_eq!(values.get("plain"), Some(&0.5));
}

#[test]
fn vanished_pending_event_clears_and_later_queue_item_delivers() {
    let (root, mut inputs) = input("null");
    let dir = root.path().join("wallpaper/test/v1/events/notification");
    let vanished = dir.join("11111111-1111-1111-1111-111111111111.json");
    let next = dir.join("22222222-2222-2222-2222-222222222222.json");
    fs::write(&vanished, "null").unwrap();
    assert_eq!(inputs.sample().get("notification"), Some(&1.));
    fs::write(&next, "null").unwrap();
    fs::remove_file(&vanished).unwrap();
    inputs.ack();
    assert_eq!(inputs.sample().get("notification"), None);
    inputs.ack();
    assert_eq!(inputs.sample().get("notification"), Some(&1.));
}

#[test]
fn malformed_only_event_is_removed_without_emitting() {
    let (root, mut inputs) = input("null");
    let file = root
        .path()
        .join("wallpaper/test/v1/events/notification/11111111-1111-1111-1111-111111111111.json");
    fs::write(&file, "\"bad\"").unwrap();
    assert_eq!(inputs.sample().get("notification"), None);
    assert!(!file.exists());
}

#[test]
fn failed_event_removal_retries_without_reemitting() {
    let (root, mut inputs) = input("null");
    let dir = root.path().join("wallpaper/test/v1/events/notification");
    let file = dir.join("11111111-1111-1111-1111-111111111111.json");
    let moved = dir.join("held.json");
    fs::write(&file, "null").unwrap();
    assert_eq!(inputs.sample().get("notification"), Some(&1.));
    fs::rename(&file, &moved).unwrap();
    fs::create_dir(&file).unwrap();
    inputs.ack();
    assert_eq!(inputs.sample().get("notification"), None);
    fs::remove_dir(&file).unwrap();
    fs::rename(&moved, &file).unwrap();
    inputs.ack();
    assert!(!file.exists());
}

#[test]
fn event_false_and_malformed_payloads_are_distinct() {
    let (root, mut inputs) = input("boolean");
    let dir = root.path().join("wallpaper/test/v1/events/notification");
    fs::write(
        dir.join("11111111-1111-1111-1111-111111111111.json"),
        "false",
    )
    .unwrap();
    assert_eq!(inputs.sample().get("notification"), Some(&0.));
    inputs.ack();
    let bad = dir.join("22222222-2222-2222-2222-222222222222.json");
    fs::write(&bad, "\"bad\"").unwrap();
    assert_eq!(inputs.sample().get("notification"), None);
    inputs.ack();
    assert_eq!(inputs.sample().get("notification"), None);
    assert!(!bad.exists());
}
