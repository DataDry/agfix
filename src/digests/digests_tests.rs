use super::{bytes_sha256, file_sha256, go_version};

#[test]
fn sha_of_known_bytes() {
    // sha256("abc")
    assert_eq!(
        bytes_sha256(b"abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
}

#[test]
fn file_sha_matches_bytes() {
    let dir = std::env::temp_dir().join("agfix-test-digests-file");
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join("f.bin");
    std::fs::write(&p, b"abc").unwrap();
    assert_eq!(file_sha256(&p).unwrap(), bytes_sha256(b"abc"));
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn extracts_go_version() {
    let data = b"\x00\x00Go buildinfo\x00garbagego1.24.3\x00more";
    assert_eq!(go_version(data), Some("go1.24.3".to_string()));
}

#[test]
fn go_version_none_without_marker() {
    assert_eq!(go_version(b"no marker here go1.24.3"), None);
}
