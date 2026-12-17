//! agy-wrapper: the PATH shim installed as `agy.exe` by `agfix wrapper-install`.
//!
//! On every launch it checks whether the real `%LOCALAPPDATA%\agy\bin\agy.exe`
//! still matches the journal's last patched sha; an auto-update that replaced
//! it silently restored the region gate, so a mismatch is re-patched in-process
//! before the real binary is exec'd. All wrapper diagnostics go to stderr —
//! stdout belongs to the real agy.
//!
//! Error policy (design doc, agy-wrapper-design.md): patch failure is
//! fail-closed (never exec a stock binary the user expects to be patched);
//! wrapper-internal failures that still leave a runnable target are fail-open
//! with a stderr warning.

use agfix::{digests, journal, paths, wrapper};
use std::process::{ExitCode, Stdio};

fn main() -> ExitCode {
    let real = match paths::agy_real_exe() {
        Some(p) if p.is_file() => p,
        Some(p) => {
            eprintln!("agfix wrapper: real agy.exe not found at {}", p.display());
            return ExitCode::FAILURE;
        }
        None => {
            eprintln!("agfix wrapper: real agy.exe not found (%LOCALAPPDATA%\\agy\\bin\\agy.exe)");
            return ExitCode::FAILURE;
        }
    };

    // Fail-open: without a hash we cannot compare against the journal, but a
    // runnable target is still better than bricking the CLI on our own bug.
    let sha = match digests::file_sha256(&real) {
        Ok(s) => Some(s),
        Err(e) => {
            eprintln!("agfix wrapper: cannot hash target, running without re-patch check: {e}");
            None
        }
    };

    let entry = journal::latest_for(&real.display().to_string());
    let action = match &sha {
        Some(s) => wrapper::classify(s, entry.as_ref()),
        None => wrapper::Action::Skip,
    };

    if action == wrapper::Action::Patch {
        match agfix::apply::run_patch(&real, false) {
            Ok(msg) => eprintln!("agfix wrapper: re-patched: {msg}"),
            Err(e) => {
                // A concurrent wrapper may have patched the binary between our
                // journal read and our lock acquisition (review I-1). Re-verify
                // before failing closed: if the journal now matches the
                // on-disk sha, a peer already healed it — proceed to exec.
                let healed = match digests::file_sha256(&real) {
                    Ok(sha) => {
                        let entry = journal::latest_for(&real.display().to_string());
                        wrapper::peer_healed(&sha, entry.as_ref())
                    }
                    Err(_) => false,
                };
                if healed {
                    eprintln!("agfix wrapper: a concurrent process already re-patched it ({e})");
                } else {
                    eprintln!("agfix wrapper: patch failed, refusing to run stock binary: {e}");
                    return ExitCode::FAILURE;
                }
            }
        }
    }

    match std::process::Command::new(&real)
        .args(std::env::args_os().skip(1))
        .stdin(Stdio::inherit())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit())
        .status()
    {
        // ExitCode::from takes a u8: child codes outside 0-255 cannot be
        // represented and truncate (agy exits 0-2 in practice; review M-2).
        Ok(st) => st.code().map_or(ExitCode::FAILURE, |c| ExitCode::from(c as u8)),
        Err(e) => {
            eprintln!("agfix wrapper: failed to exec {}: {e}", real.display());
            ExitCode::FAILURE
        }
    }
}
