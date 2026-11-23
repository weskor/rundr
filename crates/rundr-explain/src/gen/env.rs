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

/// Variables a credential helper of a custom provider commonly needs and that are not secrets themselves: where `az`, `aws`, `gcloud` and `kubectl`
/// keep their configuration and which account, tenant, project, region or agent they use. They are passed to a custom-provider run when the parent has
/// them (and only then): the `AWS_`, `AZURE_` and `GOOGLE_` namespaces are otherwise denied, and these names are exempt from that by being listed here.
pub const HELPER_VARS: [&str; 12] = [
    "AZURE_CONFIG_DIR",
    "AZURE_TENANT_ID",
    "AZURE_CLIENT_ID",
    "AZURE_SUBSCRIPTION_ID",
    "AWS_PROFILE",
    "AWS_REGION",
    "AWS_CONFIG_FILE",
    "AWS_SHARED_CREDENTIALS_FILE",
    "CLOUDSDK_CONFIG",
    "GOOGLE_CLOUD_PROJECT",
    "KUBECONFIG",
    "SSH_AUTH_SOCK",
];

/// An exact environment variable name: letters, digits and `_`, not starting with a digit, at most 100 characters.
pub fn is_env_name(name: &str) -> bool {
    let mut chars = name.chars();
    chars.next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && name.len() <= 100
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// Whether `name` is one the generator decides itself, so no `explain_env` entry can set it: `HOME` (a custom-provider run gets the user's own), and
/// omp's `PI_*` and `OMP_*` names (the agent directory, the profile, the config root, the broker: what keeps the run isolated).
pub fn is_reserved(name: &str) -> bool {
    name == "HOME" || name.starts_with("PI_") || name.starts_with("OMP_")
}

/// Pure: the environment for omp when the model is a custom provider's (defined in the user's own `models.yml`), whose credential may come from a
/// helper command that runs in omp's environment. Like [`omp_env`], except that `HOME` is the parent's own (helpers such as `az account
/// get-access-token` read `~/.azure`) and that the names of [`HELPER_VARS`] and of `extra` (the `explain_env` setting: exact names, each passed
/// when the parent has it, whatever it is called: the user named it) are passed too. Never read from the parent: `PI_CODING_AGENT_DIR` (the
/// scratch agent directory), `PI_CONFIG_DIR` (omp's config root, moved to `config_dir` so its logs and state land in the scratch directory and not
/// in the real `~/.omp`; omp joins it to `HOME`, so it is relative) and `PI_NATIVES_DIR`.
pub fn omp_custom_env(parent: &[(String, String)], agent_dir: &Path, config_dir: &str, natives: &Path, extra: &[String]) -> Vec<(String, String)> {
    let mut env: Vec<(String, String)> = child_env(parent).into_iter().filter(|(name, _)| name == "HOME" || !omp_denied(name)).collect();
    let wanted = |name: &str| HELPER_VARS.contains(&name) || extra.iter().any(|e| e == name);
    for (name, value) in parent {
        if wanted(name) && !is_reserved(name) && is_env_name(name) && !env.iter().any(|(have, _)| have == name) {
            env.push((name.clone(), value.clone()));
        }
    }
    env.push(("PI_CODING_AGENT_DIR".to_string(), agent_dir.display().to_string()));
    env.push(("PI_CONFIG_DIR".to_string(), config_dir.to_string()));
    env.push(("PI_NATIVES_DIR".to_string(), natives.display().to_string()));
    env
}
