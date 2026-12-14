use agfix::cli::{self, Command};

#[test]
fn parses_bare_command() {
    let a = cli::parse(&["agfix".into(), "detect".into()]).unwrap();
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
    ] {
        let a = cli::parse(&["agfix".into(), name.into()]).unwrap();
        let got = format!("{:?}", a.command);
        assert_eq!(got, expect, "command {name}");
    }
}

#[test]
fn parses_flags() {
    let a = cli::parse(&[
        "agfix".into(),
        "patch".into(),
        "--file".into(),
        r"C:\x\agy.exe".into(),
        "--force-kill".into(),
    ])
    .unwrap();
    assert_eq!(a.file, Some(std::path::PathBuf::from(r"C:\x\agy.exe")));
    assert!(a.force_kill);

    let a = cli::parse(&["agfix".into(), "diagnose".into(), "--geo".into()]).unwrap();
    assert!(a.geo);

    let a = cli::parse(&["agfix".into(), "diagnose".into(), "--text".into(), "out.txt".into()]).unwrap();
    assert_eq!(a.text, Some(std::path::PathBuf::from("out.txt")));
}

#[test]
fn unknown_command_errors_listing_commands() {
    let err = cli::parse(&["agfix".into(), "bogus".into()]).unwrap_err();
    for cmd in ["detect", "patch", "unpatch", "status", "diagnose", "endpoint", "rules"] {
        assert!(err.contains(cmd), "error must list {cmd}: {err}");
    }
}

#[test]
fn missing_command_errors() {
    assert!(cli::parse(&["agfix".into()]).is_err());
}

#[test]
fn unknown_flag_errors() {
    assert!(cli::parse(&["agfix".into(), "patch".into(), "--nope".into()]).is_err());
}
