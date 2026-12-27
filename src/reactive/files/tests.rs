use std::{
    fs,
    os::unix::fs::{PermissionsExt, symlink},
    path::Path,
};

use super::{Store, sibling};
use crate::reactive::contract::Contract;

fn contract() -> Contract {
    Contract::parse(include_str!("../../../tests/aurora.signals.schema.json")).unwrap()
}

fn store() -> (tempfile::TempDir, Store) {
    let tmp = tempfile::tempdir().unwrap();
    fs::set_permissions(tmp.path(), fs::Permissions::from_mode(0o700)).unwrap();
    let store = Store::open(tmp.path(), &contract()).unwrap();
    (tmp, store)
}

#[test]
fn publisher_directories_may_be_readable_only_below_a_private_runtime() {
    let root = tempfile::tempdir().unwrap();
    let data = root.path().join("wallpaper/aurora/v1/data");
    fs::create_dir_all(&data).unwrap();
    let mode =
        |path: &Path, bits| fs::set_permissions(path, fs::Permissions::from_mode(bits)).unwrap();
    mode(root.path(), 0o700);
    for ancestor in data.ancestors().take_while(|p| *p != root.path()) {
        mode(ancestor, 0o755);
    }
    fs::write(data.join("build_progress.json"), "0.5").unwrap();
    let s = Store::open(root.path(), &contract()).unwrap();
    assert_eq!(s.data("build_progress").unwrap().as_deref(), Some("0.5"));
    for bits in [0o720, 0o702] {
        mode(&data, bits);
        assert!(Store::open(root.path(), &contract()).is_err());
    }
    mode(&data, 0o700);
    mode(root.path(), 0o755);
    assert!(Store::open(root.path(), &contract()).is_err());
}

#[test]
fn confined_store() {
    let (tmp, s) = store();
    let root = tmp.path().join("wallpaper/aurora/v1");
    let path = root.join("data/build_progress.json");
    assert_eq!(s.data("build_progress").unwrap(), None);
    symlink("/dev/null", &path).unwrap();
    assert!(s.data("build_progress").is_err());
    assert!(root.join("events/notification").is_dir());
}

#[test]
fn sibling_names_and_parent_links_are_confined() {
    let (tmp, _) = store();
    let base = tmp.path().join("private");
    fs::create_dir(&base).unwrap();
    fs::set_permissions(&base, fs::Permissions::from_mode(0o700)).unwrap();
    let schema = base.join("aurora.signals.schema.json");
    fs::write(&schema, "{}").unwrap();
    let dir = fs::File::open(&base).unwrap();
    assert_eq!(sibling(&dir, "aurora.signals.schema.json").unwrap(), "{}");
    for name in [
        "../aurora.signals.schema.json",
        "/tmp/a.signals.schema.json",
        "file:///x.signals.schema.json",
        "bad.json",
    ] {
        assert!(sibling(&dir, name).is_err(), "{name}");
    }
    fs::create_dir(base.join("directory.signals.schema.json")).unwrap();
    assert!(sibling(&dir, "directory.signals.schema.json").is_err());
    rustix::fs::mkfifoat(
        &dir,
        "pipe.signals.schema.json",
        rustix::fs::Mode::from_raw_mode(0o600),
    )
    .unwrap();
    assert!(sibling(&dir, "pipe.signals.schema.json").is_err());
    fs::write(&schema, vec![b'x'; 1 << 20 | 1]).unwrap();
    assert!(sibling(&dir, "aurora.signals.schema.json").is_err());
    let outside = tmp.path().join("outside");
    fs::create_dir(&outside).unwrap();
    symlink(&outside, base.join("linked")).unwrap();
    assert!(Store::open(&base.join("linked"), &contract()).is_err());
    assert!(Store::open(&tmp.path().join("../escape"), &contract()).is_err());
    assert!(Store::open(Path::new("relative"), &contract()).is_err());
}

#[test]
fn values_are_bounded_and_only_regular_files_are_opened() {
    let (tmp, s) = store();
    let data = tmp.path().join("wallpaper/aurora/v1/data");
    fs::create_dir(data.join("build_progress.json")).unwrap();
    assert!(s.data("build_progress").is_err());
    fs::remove_dir(data.join("build_progress.json")).unwrap();
    rustix::fs::mkfifoat(
        fs::File::open(&data).unwrap(),
        "build_progress.json",
        rustix::fs::Mode::from_raw_mode(0o600),
    )
    .unwrap();
    assert!(s.data("build_progress").is_err());
    fs::remove_file(data.join("build_progress.json")).unwrap();
    fs::write(data.join("build_progress.json"), vec![b'x'; 64 * 1024 + 1]).unwrap();
    assert!(s.data("build_progress").is_err());
}

#[test]
fn malformed_event_files_are_discarded_without_following_special_files() {
    let (tmp, s) = store();
    let events = tmp.path().join("wallpaper/aurora/v1/events/notification");
    let malformed = events.join("not-a-uuid.json");
    let temporary = events.join("12345678-1234-1234-1234-123456789abc.json.tmp");
    let sentinel = tmp.path().join("sentinel");
    fs::write(&sentinel, "unchanged").unwrap();
    let link = events.join("12345678-1234-1234-1234-123456789abd.json");
    symlink(&sentinel, &link).unwrap();
    let invalid_utf8 = events.join("22345678-1234-1234-1234-123456789abc.json");
    let oversized = events.join("32345678-1234-1234-1234-123456789abc.json");
    let directory = events.join("42345678-1234-1234-1234-123456789abc.json");
    let fifo = events.join("52345678-1234-1234-1234-123456789abc.json");
    fs::write(&malformed, "false").unwrap();
    fs::write(&temporary, "false").unwrap();
    fs::write(&invalid_utf8, [0xff]).unwrap();
    fs::write(&oversized, vec![b'x'; 64 * 1024 + 1]).unwrap();
    fs::create_dir(&directory).unwrap();
    rustix::fs::mkfifoat(
        fs::File::open(&events).unwrap(),
        fifo.file_name().unwrap(),
        rustix::fs::Mode::from_raw_mode(0o600),
    )
    .unwrap();
    assert_eq!(s.event("notification").unwrap(), None);
    assert!(malformed.exists() && temporary.exists());
    assert!(!invalid_utf8.exists() && !oversized.exists());
    assert!(directory.is_dir() && fifo.exists() && link.exists());
    assert!(s.remove("notification", "not-a-uuid.json").is_err());
    assert!(
        s.remove("notification", link.file_name().unwrap().to_str().unwrap())
            .is_err()
    );
    assert!(
        s.remove("notification", fifo.file_name().unwrap().to_str().unwrap())
            .is_err()
    );
    assert_eq!(fs::read_to_string(sentinel).unwrap(), "unchanged");
}

#[test]
fn events_return_atomic_renames_and_remove_consumed_events() {
    let (tmp, s) = store();
    let events = tmp.path().join("wallpaper/aurora/v1/events/notification");
    let malformed = events.join("not-a-uuid.json");
    let pending = events.join("12345678-1234-1234-1234-123456789abc.json.tmp");
    let committed = events.join("12345678-1234-1234-1234-123456789abc.json");
    fs::write(&malformed, "false").unwrap();
    fs::write(&pending, "true").unwrap();
    fs::rename(&pending, &committed).unwrap();
    let (basename, text) = s.event("notification").unwrap().unwrap();
    assert_eq!(basename, "12345678-1234-1234-1234-123456789abc.json");
    assert_eq!(text, "true");
    s.remove("notification", &basename).unwrap();
    assert!(!committed.exists());
    assert!(malformed.exists());
}
