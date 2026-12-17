//! Unit tests for the hand-rolled CLI parsing (pure logic — no env, no FS).

use super::{Command, parse};

#[test]
fn parses_bare_command() {
    let a = parse(&["agfix".into(), "detect".into()]).unwrap();
    assert!(matches!(a.command, Command::Detect));
    assert_eq!(a.file, None);
    assert!(!a.force_kill);
    assert!(!a.geo);
    assert_eq!(a.text, None);
}

#[test]
fn parses_all_commands() {
    for (name, expect) in [
        ("detect", "Detect"),
        ("patch", "Patch"),
        ("unpatch", "Unpatch"),
        ("status", "Status"),
        ("diagnose", "Diagnose"),
        ("endpoint", "Endpoint { set: false }"),
        ("rules", "Rules"),
        ("wrapper-install", "WrapperInstall"),
        ("wrapper-uninstall", "WrapperUninstall"),
        ("clean", "Clean { dry_run: false }"),
    ] {
        let a = parse(&["agfix".into(), name.into()]).unwrap();
        let got = format!("{:?}", a.command);
        assert_eq!(got, expect, "command {name}");
    }
}

#[test]
fn parses_flags() {
    let a = parse(&[
        "agfix".into(),
        "patch".into(),
        "--file".into(),
        r"C:\x\agy.exe".into(),
        "--force-kill".into(),
    ])
    .unwrap();
    assert_eq!(a.file, Some(std::path::PathBuf::from(r"C:\x\agy.exe")));
    assert!(a.force_kill);

    let a = parse(&["agfix".into(), "diagnose".into(), "--geo".into()]).unwrap();
    assert!(a.geo);

    let a = parse(&["agfix".into(), "diagnose".into(), "--text".into(), "out.txt".into()]).unwrap();
    assert_eq!(a.text, Some(std::path::PathBuf::from("out.txt")));
}

#[test]
fn set_flag_only_valid_with_endpoint() {
    let err = parse(&["agfix".into(), "patch".into(), "--set".into()]).unwrap_err();
    assert!(err.contains("--set"), "{err}");
    let a = parse(&["agfix".into(), "endpoint".into(), "--set".into()]).unwrap();
    assert_eq!(a.command, Command::Endpoint { set: true });
}

#[test]
fn unknown_command_errors_listing_commands() {
    let err = parse(&["agfix".into(), "bogus".into()]).unwrap_err();
    for cmd in [
        "detect",
        "patch",
        "unpatch",
        "status",
        "diagnose",
        "endpoint",
        "rules",
        "wrapper-install",
        "wrapper-uninstall",
        "clean",
    ] {
        assert!(err.contains(cmd), "error must list {cmd}: {err}");
    }
}

#[test]
fn missing_command_errors() {
    assert!(parse(&["agfix".into()]).is_err());
}

#[test]
fn unknown_flag_errors() {
    assert!(parse(&["agfix".into(), "patch".into(), "--nope".into()]).is_err());
}
