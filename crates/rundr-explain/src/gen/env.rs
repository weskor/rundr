//! The environment the model CLI runs in. An allowlist first (only what a subscription login needs to start: where
//! the binary and its config live, locale, proxy and CA settings), then a denylist over what is left, so a key can
//! never arrive under a name the allowlist lets through. Port of `tools/explain-mr/src/core/gen/env.ts`.

/// Names that pass as they are.
const ALLOW_EXACT: [&str; 17] = [
    "PATH",
    "HOME",
    "USER",
    "LOGNAME",
    "SHELL",
    "LANG",
    "TERM",
    "TMPDIR",
    "CLAUDE_CONFIG_DIR",
    "HTTP_PROXY",
    "HTTPS_PROXY",
    "NO_PROXY",
    "http_proxy",
    "https_proxy",
    "no_proxy",
    "SSL_CERT_FILE",
    "NODE_EXTRA_CA_CERTS",
];

const ALLOW_PREFIX: [&str; 2] = ["LC_", "XDG_"];

/// Fragments (matched on the upper-cased name) that mark a credential whatever the prefix: a superset of the
/// architecture's `API_KEY|AUTH_TOKEN|ACCESS_TOKEN|SECRET`, so a `GITHUB_TOKEN` of any tool goes too.
const DENY_FRAGMENTS: [&str; 6] = ["API_KEY", "APIKEY", "TOKEN", "SECRET", "PASSWORD", "CREDENTIAL"];

/// Provider namespaces: nothing under these reaches the child, key or not.
const DENY_PREFIX: [&str; 8] =
    ["ANTHROPIC_", "OPENAI_", "GEMINI_", "GOOGLE_", "OPENROUTER_", "AWS_", "AZURE_", "CLAUDE_CODE_USE_"];

fn allowed(name: &str) -> bool {
    ALLOW_EXACT.contains(&name) || ALLOW_PREFIX.iter().any(|prefix| name.starts_with(prefix))
}

fn denied(name: &str) -> bool {
    let upper = name.to_uppercase();
    DENY_FRAGMENTS.iter().any(|fragment| upper.contains(fragment))
        || DENY_PREFIX.iter().any(|prefix| upper.starts_with(prefix))
}

/// Pure: the child environment for the model CLI, built from the parent's. Order is the parent's.
pub fn child_env(parent: &[(String, String)]) -> Vec<(String, String)> {
    parent.iter().filter(|(name, _)| allowed(name) && !denied(name)).cloned().collect()
}
