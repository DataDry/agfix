//! Routing-rule snippets for v2rayN/xray/sing-box (static domain list).

/// Full AI/antigravity domain list (from research notes, vezlin1 broad list).
pub const DOMAINS: &[&str] = &[
    "antigravity-pa.googleapis.com",
    "antigravity.googleapis.com",
    "antigravity.google",
    "antigravity-unleash.goog",
    "cloudcode-pa.googleapis.com",
    "daily-cloudcode-pa.googleapis.com",
    "daily-cloudcode-pa.sandbox.googleapis.com",
    "cloudaicompanion.googleapis.com",
    "cloudaicompanion.sandbox.googleapis.com",
    "optimizationguide-pa.googleapis.com",
    "developerprofiles-pa.googleapis.com",
    "aicode.googleapis.com",
    "aida.googleapis.com",
    "geller-pa.googleapis.com",
    "proactivebackend-pa.googleapis.com",
    "robinfrontend-pa.googleapis.com",
    "generativelanguage.googleapis.com",
    "gemini.google.com",
    "gemini.google",
    "gemini.gstatic.com",
    "bard.google.com",
    "generativeai.google",
    "aistudio.google.com",
    "ai.studio",
    "ai.google.dev",
    "makersuite.google.com",
    "alkalicore-pa.clients6.google.com",
    "alkalimakersuite-pa.clients6.google.com",
    "webchannel-alkalimakersuite-pa.clients6.google.com",
    "alkalimakersuite-pa.googleapis.com",
    "alkalimakersuiteapplets.pa.googleapis.com",
    "notebooklm-pa.googleapis.com",
    "notebooklm.googleapis.com",
    "notebooklm.google",
    "notebooklm.google.com",
    "jules.google",
    "jules.google.com",
    "aisandbox-pa.googleapis.com",
    "deepmind.com",
    "deepmind.google",
];

/// xray routing.rules fragment: each domain → outboundTag "proxy".
pub fn emit_xray() -> String {
    let mut s = String::from(
        "// agfix: xray routing.rules fragment — merge into your config.json \"routing\" -> \"rules\"\n\
         // (first matching rule wins; keep your geo rules above or below as needed)\n\
         {\n  \"routingRules\": [\n",
    );
    for (i, d) in DOMAINS.iter().enumerate() {
        s.push_str(&format!("    {{ \"type\": \"field\", \"domain\": \"{d}\", \"outboundTag\": \"proxy\" }}{}\n", if i + 1 < DOMAINS.len() { "," } else { "" }));
    }
    s.push_str("  ]\n}\n");
    s
}

/// sing-box route.rules fragment: domain_suffix per domain.
pub fn emit_singbox() -> String {
    let mut s = String::from(
        "// agfix: sing-box route.rules fragment — merge into configPre.json \"route\" -> \"rules\"\n\
         {\n  \"rules\": [\n",
    );
    for (i, d) in DOMAINS.iter().enumerate() {
        s.push_str(&format!(
            "    {{ \"rule_set\": [], \"domain_suffix\": [\"{d}\"], \"outbound\": \"proxy\" }}{}\n",
            if i + 1 < DOMAINS.len() { "," } else { "" }
        ));
    }
    s.push_str("  ]\n}\n");
    s
}

/// v2rayN custom routing rules text (domain keyword list, one per line).
pub fn emit_v2rayn_text() -> String {
    let mut s = String::from(
        "# agfix: v2rayN custom routing rules — paste into v2rayN → Settings → Router → Custom Rules\n\
         # (domain keyword; each line becomes a rule pointing at your proxy group)\n",
    );
    for d in DOMAINS {
        s.push_str(&format!("domain:{d},proxy\n"));
    }
    s
}
