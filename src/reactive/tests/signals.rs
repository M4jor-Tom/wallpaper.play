use super::*;
use std::os::{fd::AsRawFd, unix::fs::symlink};

#[test]
fn reactive_selection_rejects_direct_and_magic_symlinks() {
    let root = runtime();
    let svg = root.path().join("original.svg");
    fs::write(&svg, EXAMPLE).unwrap();
    let fd = File::open(&svg).unwrap();
    let link = root.path().join("link.svg");
    for target in [
        "original.svg",
        svg.to_str().unwrap(),
        &format!("/proc/self/fd/{}", fd.as_raw_fd()),
    ] {
        symlink(target, &link).unwrap();
        assert!(load_at(&link, Some(root.path())).is_err());
        fs::remove_file(&link).unwrap();
    }
    let dir = root.path().join("linked");
    symlink(root.path(), &dir).unwrap();
    assert!(load_at(&dir.join("original.svg"), Some(root.path())).is_err());
}

#[test]
fn all_declared_signals_publish_even_without_variable_references() {
    let root = runtime();
    let svg = root.path().join("external.svg");
    let text = EXAMPLE.replace("var(--intensity, 0.5)", "0.5").replace(
        "\"minimum\":0, \"maximum\":1",
        "\"minimum\":10, \"maximum\":20",
    );
    fs::write(&svg, text).unwrap();
    let mut inputs = load_at(&svg, Some(root.path())).unwrap().inputs.unwrap();
    let path = root.path().join("wallpaper/aurora/v1/data/intensity.json");
    fs::write(path, "15").unwrap();
    assert_eq!(
        css::stylesheet(&inputs.sample()),
        ":root{--intensity:15 !important;}"
    );
}
