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
        // Remaining commands land in later tasks.
        _ => Err(format!("not implemented yet: {:?}", args.command)),
    }
}

fn resolve_target(args: &Args) -> Result<std::path::PathBuf, String> {
    if let Some(f) = &args.file {
        return Ok(f.clone());
    }
    agfix::paths::agy_exe().ok_or_else(|| "agy.exe not found on PATH or in %LOCALAPPDATA%\\agy\\bin — use --file".to_string())
}
