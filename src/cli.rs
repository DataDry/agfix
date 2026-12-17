//! Hand-rolled argument parsing (no clap; dependency whitelist).

#[cfg(test)]
mod cli_tests;

use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    Detect,
    Patch,
    Unpatch,
    Status,
    Diagnose,
    Endpoint { set: bool },
    Rules,
    WrapperInstall,
    WrapperUninstall,
    Clean { dry_run: bool },
}

#[derive(Debug, Clone)]
pub struct Args {
    pub command: Command,
    pub file: Option<PathBuf>,
    pub force_kill: bool,
    pub geo: bool,
    pub text: Option<PathBuf>,
}

pub fn parse(argv: &[String]) -> Result<Args, String> {
    let _name = argv.first().map(|s| s.as_str()).unwrap_or("agfix");
    let rest = argv.get(1..).unwrap_or_default();

    let mut command: Option<Command> = None;
    let mut file: Option<PathBuf> = None;
    let mut force_kill = false;
    let mut geo = false;
    let mut text: Option<PathBuf> = None;
    let mut set = false;
    let mut dry_run = false;

    let mut i = 0;
    while i < rest.len() {
        let arg = rest[i].as_str();
        match arg {
            "detect" if command.is_none() => command = Some(Command::Detect),
            "patch" if command.is_none() => command = Some(Command::Patch),
            "unpatch" if command.is_none() => command = Some(Command::Unpatch),
            "status" if command.is_none() => command = Some(Command::Status),
            "diagnose" if command.is_none() => command = Some(Command::Diagnose),
            "endpoint" if command.is_none() => command = Some(Command::Endpoint { set: false }),
            "rules" if command.is_none() => command = Some(Command::Rules),
            "wrapper-install" if command.is_none() => command = Some(Command::WrapperInstall),
            "wrapper-uninstall" if command.is_none() => command = Some(Command::WrapperUninstall),
            "clean" if command.is_none() => command = Some(Command::Clean { dry_run: false }),
            "--file" => {
                let v = rest.get(i + 1).ok_or_else(|| "--file requires a value".to_string())?;
                file = Some(PathBuf::from(v));
                i += 1;
            }
            "--force-kill" => force_kill = true,
            "--geo" => geo = true,
            "--text" => {
                let v = rest.get(i + 1).ok_or_else(|| "--text requires a value".to_string())?;
                text = Some(PathBuf::from(v));
                i += 1;
            }
            "--set" => set = true,
            "--dry-run" => dry_run = true,
            "--help" | "-h" => return Err(help_text()),
            _ => return Err(format!("unknown argument: {arg}\n\n{}", help_text())),
        }
        i += 1;
    }

    let mut command = command.ok_or_else(|| format!("missing command\n\n{}", help_text()))?;
    // --set is only meaningful for endpoint
    if !matches!(command, Command::Endpoint { .. }) && set {
        return Err("--set is only valid with `endpoint`".to_string());
    }
    if matches!(command, Command::Endpoint { .. }) {
        command = Command::Endpoint { set };
    }
    // --dry-run is only meaningful for clean
    if dry_run && !matches!(command, Command::Clean { .. }) {
        return Err("--dry-run is only valid with `clean`".to_string());
    }
    if matches!(command, Command::Clean { .. }) {
        command = Command::Clean { dry_run };
    }

    Ok(Args { command, file, force_kill, geo, text })
}

fn help_text() -> String {
    "agfix — Antigravity CLI region-gate patcher\n\n\
         Usage: agfix <command> [options]\n\nCommands:\n  \
         detect     Locate agy.exe and report version/patch state\n  \
         patch      Apply same-length rename patch (backup taken)\n  \
         unpatch    Restore original binary from backup\n  \
         status     Full state report\n  \
         diagnose   Network probes + classify pasted agy output\n  \
         endpoint   Set/unset CLOUD_CODE_URL env var (--set to set)\n  \
         rules      Print routing-rule snippets for v2rayN/xray/sing-box\n  \
         wrapper-install  Install agy.exe shim + agfix.exe into PATH (self-heals after updates)\n  \
         wrapper-uninstall Remove them and their user-PATH entry\n  \
         clean      Prune stale backups (auto-pruned after patch/unpatch); --dry-run previews\n\n\
         Options:\n  \
         --file PATH    Target binary (default: located agy.exe)\n  \
         --force-kill   Stop running agy processes before patching\n  \
         --geo          diagnose: also look up exit country\n  \
         --text PATH    diagnose: read pasted agy output from file\n  \
         --set          endpoint: set CLOUD_CODE_URL\n  \
         --dry-run      clean: show what would be removed, delete nothing"
        .to_string()
}
