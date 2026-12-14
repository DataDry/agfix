//! CLOUD_CODE_URL environment variable management (user env, via reg).

pub const DEFAULT_VALUE: &str = "https://daily-cloudcode-pa.googleapis.com";

/// Set or unset the user-level CLOUD_CODE_URL env var.
/// set=true → setx-style write to HKCU\Environment; set=false → delete.
pub fn set(value: Option<&str>) -> Result<String, String> {
    let v = value.unwrap_or(DEFAULT_VALUE);
    let status = std::process::Command::new("reg")
        .args(["add", r"HKCU\Environment", "/v", "CLOUD_CODE_URL", "/t", "REG_SZ", "/d", v, "/f"])
        .status()
        .map_err(|e| format!("reg add failed: {e}"))?;
    if !status.success() {
        return Err("reg add returned non-zero — run terminal as user (no admin needed for HKCU)".to_string());
    }
    Ok(format!(
        "CLOUD_CODE_URL = {v} (user env). Restart the terminal for it to take effect."
    ))
}

pub fn unset() -> Result<String, String> {
    let status = std::process::Command::new("reg")
        .args(["delete", r"HKCU\Environment", "/v", "CLOUD_CODE_URL", "/f"])
        .status()
        .map_err(|e| format!("reg delete failed: {e}"))?;
    if !status.success() {
        // Variable probably absent — not an error worth failing on.
        return Ok("CLOUD_CODE_URL was not set (or already removed).".to_string());
    }
    Ok("CLOUD_CODE_URL removed from user env. Restart the terminal.".to_string())
}
