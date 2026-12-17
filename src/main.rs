use agfix::{Args, Command, parse};
use std::process::ExitCode;

fn main() -> ExitCode {
    let argv: Vec<String> = std::env::args().collect();
    let args = match parse(&argv) {
        Ok(a) => a,
        Err(msg) => {
            eprintln!("{msg}");
            return ExitCode::from(2);
        }
    };
    match dispatch(&args) {
        Ok(msg) => {
            println!("{msg}");
            ExitCode::SUCCESS
        }
        Err(msg) => {
            eprintln!("error: {msg}");
            ExitCode::FAILURE
        }
    }
}

fn dispatch(args: &Args) -> Result<String, String> {
    match args.command {
        Command::Patch => {
            let target = resolve_target(args)?;
            agfix::apply::run_patch(&target, args.force_kill)
        }
        Command::Status => {
            let target = resolve_target(args)?;
            Ok(agfix::status::run(&target))
        }
        Command::Unpatch => {
            let target = resolve_target(args)?;
            agfix::restore::run_unpatch(&target)
        }
        Command::Diagnose => Ok(agfix::diagnose::run(args.geo, args.text.as_deref())),
        Command::Endpoint { set } => {
            if set {
                agfix::endpoint::set(None)
            } else {
                agfix::endpoint::unset()
            }
        }
        Command::Rules => {
            let mut out = String::new();
            out.push_str("=== xray (config.json routing.rules) ===\n");
            out.push_str(&agfix::rules::emit_xray());
            out.push_str("\n=== sing-box (configPre.json route.rules) ===\n");
            out.push_str(&agfix::rules::emit_singbox());
            out.push_str("\n=== v2rayN custom rules text ===\n");
            out.push_str(&agfix::rules::emit_v2rayn_text());
            Ok(out)
        }
        Command::WrapperInstall => agfix::wrapper_install::run_install(),
        Command::WrapperUninstall => agfix::wrapper_install::run_uninstall(),
        Command::Clean { dry_run } => agfix::clean::run(dry_run),
        Command::Detect => {
            let target = match &args.file {
                Some(f) => f.clone(),
                None => agfix::paths::agy_exe().ok_or_else(|| "agy.exe not found on PATH or in %LOCALAPPDATA%\\agy\\bin — use --file".to_string())?,
            };
            let mut out = format!("agy.exe: {}\n", target.display());
            if let Some(v) = std::fs::read(&target).ok().and_then(|d| agfix::digests::go_version(&d)) {
                out.push_str(&format!("go: {v}\n"));
            }
            out.push_str(&agfix::status::run(&target));
            Ok(out)
        }
    }
}

fn resolve_target(args: &Args) -> Result<std::path::PathBuf, String> {
    if let Some(f) = &args.file {
        return Ok(f.clone());
    }
    agfix::paths::agy_exe().ok_or_else(|| "agy.exe not found on PATH or in %LOCALAPPDATA%\\agy\\bin — use --file".to_string())
}
