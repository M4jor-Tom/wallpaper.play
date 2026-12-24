use super::*;

#[test]
fn checks_byte_limits_before_parsing() {
    let dir = tempdir().unwrap();
    for (ext, limit) in [("svg", 16), ("json", 1)] {
        let path = dir.path().join(format!("large.{ext}"));
        fs::File::create(&path)
            .unwrap()
            .set_len((limit << 20) + 1)
            .unwrap();
        assert!(load(&path).err().unwrap().to_string().contains("MiB"));
    }
}
