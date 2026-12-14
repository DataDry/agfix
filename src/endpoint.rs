//! CLOUD_CODE_URL environment variable management (user env).

pub const DEFAULT_VALUE: &str = "https://daily-cloudcode-pa.googleapis.com";

/// Set the user-level CLOUD_CODE_URL env var via setx.
/// setx (unlike `reg add`) broadcasts WM_SETTINGCHANGE, so newly opened
/// terminals pick the variable up without a logoff (review I-9).
pub fn set(value: Option<&str>) -> Result<String, String> {
    let v = value.unwrap_or(DEFAULT_VALUE);
    let out = std::process::Command::new("setx")
        .args(["CLOUD_CODE_URL", v])
        .output()
        .map_err(|e| format!("setx failed: {e}"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(format!("setx returned non-zero: {err}"));
    }
    Ok(format!(
        "CLOUD_CODE_URL = {v} (user env; broadcast to new processes). Restart already-open terminals."
    ))
}

pub fn unset() -> Result<String, String> {
    let out = std::process::Command::new("reg")
        .args(["delete", r"HKCU\Environment", "/v", "CLOUD_CODE_URL", "/f"])
        .output()
        .map_err(|e| format!("reg delete failed: {e}"))?;
    match out.status.code() {
        // 0 = deleted; 1/2 = value not found — both are fine outcomes.
        // Any other code is a real failure and must not claim success (M-2).
        Some(0) => Ok("CLOUD_CODE_URL removed from user env. Restart the terminal.".to_string()),
        Some(1) | Some(2) => Ok("CLOUD_CODE_URL was not set (or already removed).".to_string()),
        Some(code) => {
            let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
            Err(format!("reg delete failed (exit {code}): {err}"))
        }
        None => Err("reg delete was terminated abnormally".to_string()),
    }
}
