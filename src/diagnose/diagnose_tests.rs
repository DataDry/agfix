//! Unit tests for the diagnose classifier (Task 8).

use super::classify;

#[test]
fn classifies_client_eligibility_gate() {
    // The user's exact web-login message:
    let t = "Error: Your current account is not eligible for Antigravity, because it is not currently available in your location.";
    assert_eq!(classify(t), "eligibility-gate");

    let t2 = "Signed in as someone@gmail.com\nYour plans\nUser is ineligible";
    assert_eq!(classify(t2), "eligibility-gate");
}

#[test]
fn classifies_server_400_location() {
    let t = "FAILED_PRECONDITION (code 400): User location is not supported for the API use";
    assert_eq!(classify(t), "server-400-location");
}

#[test]
fn classifies_account_3501() {
    assert_eq!(classify("error code #3501 — valid license required"), "account-3501");
    assert_eq!(classify("you need a valid license for this feature"), "account-3501");
}

#[test]
fn classifies_verification() {
    assert_eq!(classify("Verification Required — verify your account to continue"), "account-verification");
}

#[test]
fn classifies_quota() {
    assert_eq!(classify("Quota exceeded for metric generativelanguage.googleapis.com/generate_requests"), "quota");
    assert_eq!(classify("Rate limit exceeded on projects/x"), "quota");
}

#[test]
fn unknown_for_unrelated() {
    assert_eq!(classify("connection reset by peer"), "unknown");
    assert_eq!(classify(""), "unknown");
}
