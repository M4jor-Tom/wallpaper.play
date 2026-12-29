use super::*;

#[test]
fn checks_svg_byte_limit_before_parsing() {
    let dir = runtime();
    let path = dir.path().join("large.svg");
    fs::File::create(&path)
        .unwrap()
        .set_len((16 << 20) + 1)
        .unwrap();
    assert!(
        load_at(&path, Some(dir.path()))
            .err()
            .unwrap()
            .to_string()
            .contains("16 MiB")
    );
}
