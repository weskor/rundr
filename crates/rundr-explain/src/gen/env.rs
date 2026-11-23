//! The environment the model CLI runs in. An allowlist first (only what a subscription login needs to start: where
//! the binary and its config live, locale, proxy and CA settings), then a denylist over what is left, so a key can
//! never arrive under a name the allowlist lets through. Port of `tools/explain-mr/src/core/gen/env.ts`.

use std::path::Path;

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

/// Variables that [`child_env`] lets through but omp never gets: `XDG_*` can move the directories it reads its login and settings from,
/// `CLAUDE_CONFIG_DIR` belongs to another CLI, and `HOME` is replaced by the run's own (omp reads `~/.env` and `~/.omp/.env` for
/// variables the environment lacks, which is a way for an API key to arrive that the allowlist never saw).
fn omp_denied(name: &str) -> bool {
    name == "HOME" || name == "CLAUDE_CONFIG_DIR" || name.starts_with("XDG_")
}

/// Pure: the environment for omp. [`child_env`] of the parent without [`omp_denied`] names, then what the generator itself decides, never
/// read from the parent: `HOME` and `PI_CODING_AGENT_DIR` inside the run's scratch directory, and `PI_NATIVES_DIR` (omp's compiled add-on;
/// without it every run would unpack about 140 MB into the scratch directory) when there is a trusted one. No `PI_PROFILE`, `OMP_PROFILE` or
/// `PI_CONFIG_DIR`: the allowlist has none of them, so omp always runs as the default profile whose agent directory is the scratch one.
pub fn omp_env(parent: &[(String, String)], home: &Path, agent_dir: &Path, natives: Option<&Path>) -> Vec<(String, String)> {
    let mut env: Vec<(String, String)> = child_env(parent).into_iter().filter(|(name, _)| !omp_denied(name)).collect();
    env.push(("HOME".to_string(), home.display().to_string()));
    env.push(("PI_CODING_AGENT_DIR".to_string(), agent_dir.display().to_string()));
    if let Some(natives) = natives {
        env.push(("PI_NATIVES_DIR".to_string(), natives.display().to_string()));
    }
    env
}

/// Pure: the environment of `omp config get`, the one call that runs against the user's real agent directory (it reads their default model
/// and nothing is sent anywhere): [`child_env`] of the parent without the names that could point omp somewhere else (`XDG_*`) or are another
/// CLI's (`CLAUDE_CONFIG_DIR`), and `PI_CODING_AGENT_DIR` set to `agent_dir`, the directory the login was found in. `HOME` stays the user's.
pub fn omp_config_env(parent: &[(String, String)], agent_dir: &Path) -> Vec<(String, String)> {
    let mut env: Vec<(String, String)> =
        child_env(parent).into_iter().filter(|(name, _)| name != "CLAUDE_CONFIG_DIR" && !name.starts_with("XDG_")).collect();
    env.push(("PI_CODING_AGENT_DIR".to_string(), agent_dir.display().to_string()));
    env
}
