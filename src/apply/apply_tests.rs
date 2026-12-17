//! Unit tests for the apply IO layer (review findings I-4, I-7 support).

use super::{absolute_target, lock_hint, parse_tasklist_pids};

#[test]
fn absolute_target_joins_and_passes_through() {
    // Review C-1: a relative --file target must be made absolute before it
    // reaches the journal; absolute paths pass through untouched.
    assert_eq!(
        absolute_target(std::path::Path::new("agy.exe"), std::path::Path::new(r"C:\work")),
        std::path::Path::new(r"C:\work\agy.exe")
    );
    assert_eq!(
        absolute_target(std::path::Path::new(r"D:\bin\agy.exe"), std::path::Path::new(r"C:\work")),
        std::path::Path::new(r"D:\bin\agy.exe")
    );
}

#[test]
fn lock_hint_decorates_running_exe_and_sharing_errors() {
    // 5 = ERROR_ACCESS_DENIED (running image), 32 = sharing violation,
    // 33 = lock violation. All must carry the "close agy" guidance.
    for code in [5i32, 32, 33] {
        let e = std::io::Error::from_raw_os_error(code);
        let msg = lock_hint(e).to_string();
        assert!(msg.contains("close agy"), "code {code}: {msg}");
    }
}

#[test]
fn lock_hint_leaves_other_errors_untouched() {
    let e = std::io::Error::from_raw_os_error(2); // not found
    let msg = lock_hint(e).to_string();
    assert!(!msg.contains("close agy"), "{msg}");
}

#[test]
fn parses_tasklist_csv_pids() {
    let csv = "\"agy.exe\",\"1234\",\"Console\",\"1\",\"50,000 K\"\r\n\"agy.exe\",\"5678\",\"Console\",\"1\",\"60,000 K\"\r\n";
    assert_eq!(
        parse_tasklist_pids(csv),
        vec!["1234".to_string(), "5678".to_string()]
    );

    // No-match output (Info line) and garbage must yield nothing.
    let none = "INFO: No tasks are running which match the specified criteria.\r\n";
    assert!(parse_tasklist_pids(none).is_empty());
    assert!(parse_tasklist_pids("").is_empty());
}
