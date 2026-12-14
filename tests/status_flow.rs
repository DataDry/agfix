//! Integration tests for journal + status (Task 6).

use std::io::Write;
use std::sync::Mutex;

static ENV_LOCK: Mutex<()> = Mutex::new(());

fn setup_home(name: &str) -> std::path::PathBuf {
    let home = std::env::temp_dir().join(format!("agfix-jt-{name}"));
    let _ = std::fs::remove_dir_all(&home);
    std::fs::create_dir_all(&home).unwrap();
    unsafe { std::env::set_var("AGFIX_HOME", &home) };
    home
}

fn fixture_bytes() -> Vec<u8> {
    let mut v = vec![0xABu8; 4096];
    v.extend_from_slice(b"\x00ineligible\x00payload");
    v.extend_from_slice(b"\x00ineligible_tiers\x00more");
    v
}

#[test]
fn journal_roundtrip_and_corrupt_line_ignored() {
    let _g = ENV_LOCK.lock().unwrap();
    let home = setup_home("jr");
    let e1 = agfix::journal::Entry {
        ts: "unix:1".into(),
        action: "patch".into(),
        file: r"C:\x\agy.exe".into(),
        sha_before: "aa".into(),
        sha_after: "bb".into(),
        renamed_to: Some("word1".into()),
    };
    agfix::journal::append(&e1).unwrap();
    // corrupt line
    std::fs::OpenOptions::new()
        .append(true)
        .open(agfix::paths::journal_path())
        .unwrap()
        .write_all(b"not json\n")
        .unwrap();
    let e2 = agfix::journal::Entry {
        ts: "unix:2".into(),
        action: "unpatch".into(),
        file: r"C:\x\agy.exe".into(),
        sha_before: "bb".into(),
        sha_after: "aa".into(),
        renamed_to: None,
    };
    agfix::journal::append(&e2).unwrap();
    // legacy entry (pre-`renamed_to` format, as written by older agfix
    // builds) must still parse — the field is optional via serde default.
    std::fs::OpenOptions::new()
        .append(true)
        .open(agfix::paths::journal_path())
        .unwrap()
        .write_all(br#"{"ts":"unix:1.5","action":"patch","file":"C:\\x\\other.exe","sha_before":"cc","sha_after":"dd"}"#)
        .unwrap();

    let all = agfix::journal::read_all();
    assert_eq!(all.len(), 3, "corrupt line must be skipped, legacy line kept");
    assert_eq!(all[0].action, "patch");
    assert_eq!(all[0].renamed_to.as_deref(), Some("word1"), "field must round-trip");
    assert_eq!(all[1].action, "unpatch");
    assert_eq!(all[2].action, "patch");
    assert_eq!(all[2].renamed_to, None, "legacy entry must default to None");
    let latest = agfix::journal::latest_for(r"C:\x\agy.exe").unwrap();
    assert_eq!(latest.action, "unpatch");

    unsafe { std::env::remove_var("AGFIX_HOME") };
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn status_reports_patched_and_repatch_hint() {
    let _g = ENV_LOCK.lock().unwrap();
    let home = setup_home("st");
    let target = home.join("agy.exe");
    std::fs::write(&target, fixture_bytes()).unwrap();

    // simulate patched state directly: write patched bytes + journal entry
    // carrying the word (status must find the word via the journal)
    let mut data = fixture_bytes();
    agfix::patch::replace_all_same_len(&mut data, b"ineligible", b"ineligable");
    agfix::patch::replace_all_same_len(&mut data, b"ineligible_tiers", b"ineligable_tiers");
    std::fs::write(&target, &data).unwrap();
    let patched_sha = agfix::digests::bytes_sha256(&data);
    agfix::journal::append(&agfix::journal::Entry {
        ts: "unix:9".into(),
        action: "patch".into(),
        file: target.display().to_string(),
        sha_before: "original".into(),
        sha_after: patched_sha.clone(),
        renamed_to: Some("ineligable".into()),
    })
    .unwrap();

    let report = agfix::status::run(&target);
    assert!(report.contains("Patched"), "report: {report}");

    // external change → re-patch hint
    let mut mutated = data.clone();
    mutated.push(0xFF);
    std::fs::write(&target, &mutated).unwrap();
    let report2 = agfix::status::run(&target);
    assert!(report2.to_lowercase().contains("re-patch") || report2.to_lowercase().contains("updated"), "report2: {report2}");

    unsafe { std::env::remove_var("AGFIX_HOME") };
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn status_on_stock_fixture() {
    let _g = ENV_LOCK.lock().unwrap();
    let home = setup_home("st2");
    let target = home.join("agy.exe");
    std::fs::write(&target, fixture_bytes()).unwrap();
    let report = agfix::status::run(&target);
    assert!(report.contains("Stock"), "report: {report}");
    unsafe { std::env::remove_var("AGFIX_HOME") };
    let _ = std::fs::remove_dir_all(&home);
}
