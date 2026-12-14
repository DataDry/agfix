//! Snapshot tests for rules output (Task 10).

#[test]
fn xray_rules_contain_domains_and_outbound_tag() {
    let out = agfix::rules::emit_xray();
    assert!(out.contains("cloudcode-pa.googleapis.com"), "xray missing cloudcode domain");
    assert!(out.contains("outboundTag"), "xray missing outboundTag");
    assert!(out.contains("proxy"), "xray missing proxy tag");
}

#[test]
fn singbox_rules_contain_domain_entries() {
    let out = agfix::rules::emit_singbox();
    assert!(out.contains("cloudcode-pa.googleapis.com"), "singbox missing cloudcode domain");
    assert!(out.contains("domain_suffix") || out.contains("domain_keyword") || out.contains("rule_set"), "singbox missing rule kind");
}

#[test]
fn v2rayn_text_lists_domains() {
    let out = agfix::rules::emit_v2rayn_text();
    assert!(out.contains("cloudcode-pa.googleapis.com"), "v2rayn text missing cloudcode domain");
    assert!(out.contains("daily-cloudcode-pa.googleapis.com"), "v2rayn text missing daily endpoint");
}

#[test]
fn domain_list_covers_key_endpoints() {
    let d = agfix::rules::DOMAINS;
    for need in [
        "cloudcode-pa.googleapis.com",
        "daily-cloudcode-pa.googleapis.com",
        "generativelanguage.googleapis.com",
        "antigravity.google",
        "aicode.googleapis.com",
    ] {
        assert!(d.contains(&need), "DOMAINS missing {need}");
    }
}
