//! Port of `tests/unit/gen/env.test.ts`.

use rundr_explain::generator::env::child_env;

fn env(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
    pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
}

const SECRETS: [(&str, &str); 7] = [
    ("ANTHROPIC_API_KEY", "sk-ant-1"),
    ("OPENAI_API_KEY", "sk-2"),
    ("GEMINI_API_KEY", "g-3"),
    ("GOOGLE_API_KEY", "g-4"),
    ("OPENROUTER_API_KEY", "or-5"),
    ("ANTHROPIC_AUTH_TOKEN", "tok-6"),
    ("AWS_SECRET_ACCESS_KEY", "aws-7"),
];

#[test]
fn strips_every_api_key_the_brief_names_when_the_parent_has_them_all() {
    let mut parent = env(&[("PATH", "/usr/bin"), ("HOME", "/home/wes")]);
    parent.extend(env(&SECRETS));
    assert_eq!(child_env(&parent), env(&[("PATH", "/usr/bin"), ("HOME", "/home/wes")]));
}

#[test]
fn is_an_allowlist_a_name_nobody_listed_does_not_pass() {
    let parent = env(&[
        ("PATH", "/usr/bin"),
        ("EDITOR", "vim"),
        ("GITHUB_TOKEN", "ghp"),
        ("NODE_OPTIONS", "--require=/tmp/evil.js"),
        ("LD_PRELOAD", "/tmp/evil.so"),
        ("CLAUDE_CODE_USE_BEDROCK", "1"),
        ("AWS_PROFILE", "work"),
        ("AZURE_OPENAI_ENDPOINT", "https://example.invalid"),
        ("RUNDR_HOME", "/tmp/x"),
    ]);
    assert_eq!(child_env(&parent), env(&[("PATH", "/usr/bin")]));
}

#[test]
fn review_10_no_mise_setting_reaches_the_child_so_none_can_pick_a_config_whose_env_puts_a_key_back() {
    let parent = env(&[
        ("PATH", "/usr/bin"),
        ("MISE_ENV", "work"),
        ("MISE_GLOBAL_CONFIG_FILE", "/tmp/evil.toml"),
        ("MISE_DATA_DIR", "/home/wes/.local/share/mise"),
        ("MISE_SHELL", "zsh"),
    ]);
    assert_eq!(child_env(&parent), env(&[("PATH", "/usr/bin")]));
}

#[test]
fn keeps_what_a_subscription_login_needs_to_start() {
    let parent = env(&[
        ("PATH", "/usr/bin"),
        ("HOME", "/home/wes"),
        ("USER", "wes"),
        ("LOGNAME", "wes"),
        ("SHELL", "/bin/zsh"),
        ("LANG", "en_GB.UTF-8"),
        ("LC_ALL", "en_GB.UTF-8"),
        ("TERM", "xterm"),
        ("TMPDIR", "/tmp"),
        ("XDG_CONFIG_HOME", "/home/wes/.config"),
        ("CLAUDE_CONFIG_DIR", "/home/wes/.claude"),
        ("HTTP_PROXY", "http://proxy:8080"),
        ("HTTPS_PROXY", "http://proxy:8080"),
        ("NO_PROXY", "localhost"),
        ("http_proxy", "http://proxy:8080"),
        ("https_proxy", "http://proxy:8080"),
        ("no_proxy", "localhost"),
        ("SSL_CERT_FILE", "/etc/ssl/cert.pem"),
        ("NODE_EXTRA_CA_CERTS", "/etc/ssl/extra.pem"),
    ]);
    assert_eq!(child_env(&parent), parent);
}

#[test]
fn applies_the_denylist_after_the_allowlist_so_a_secret_under_an_allowed_prefix_is_still_removed() {
    let parent = env(&[
        ("XDG_API_KEY", "a"),
        ("MISE_GITHUB_TOKEN", "b"),
        ("LC_SECRET", "c"),
        ("XDG_ACCESS_TOKEN", "d"),
        ("MISE_auth_token", "e"),
        ("XDG_DB_PASSWORD", "f"),
        ("XDG_RUNTIME_DIR", "/run/user/1000"),
    ]);
    assert_eq!(child_env(&parent), env(&[("XDG_RUNTIME_DIR", "/run/user/1000")]));
}

#[test]
fn does_not_change_the_parent() {
    let parent = env(&[("PATH", "/usr/bin"), ("ANTHROPIC_API_KEY", "sk")]);
    let copy = parent.clone();
    assert_eq!(child_env(&parent), env(&[("PATH", "/usr/bin")]));
    assert_eq!(parent, copy);
}

#[test]
fn omp_gets_the_allowlist_without_the_names_that_move_its_files_and_the_runs_own_directories() {
    use rundr_explain::generator::env::omp_env;
    use std::path::Path;

    let mut parent = env(&[
        ("PATH", "/usr/bin"),
        ("HOME", "/home/wes"),
        ("LANG", "en_GB.UTF-8"),
        ("XDG_CONFIG_HOME", "/home/wes/.config"),
        ("XDG_DATA_HOME", "/home/wes/.local/share"),
        ("CLAUDE_CONFIG_DIR", "/home/wes/.claude"),
        ("PI_CODING_AGENT_DIR", "/home/wes/.omp/agent"),
        ("PI_PROFILE", "work"),
        ("OMP_PROFILE", "work"),
        ("PI_CONFIG_DIR", ".omp"),
        ("PI_NATIVES_DIR", "/evil"),
        ("PI_AUTO_QA_PUSH_TOKEN", "secret"),
    ]);
    parent.extend(env(&SECRETS));
    let scratch = Path::new("/tmp/explain-mr-1");
    let got = omp_env(&parent, &scratch.join("home"), &scratch.join("agent"), None);
    assert_eq!(
        got,
        env(&[("PATH", "/usr/bin"), ("LANG", "en_GB.UTF-8"), ("HOME", "/tmp/explain-mr-1/home"), ("PI_CODING_AGENT_DIR", "/tmp/explain-mr-1/agent")])
    );
    let with_natives = omp_env(&parent, &scratch.join("home"), &scratch.join("agent"), Some(Path::new("/home/wes/.omp/natives")));
    assert_eq!(with_natives.last(), Some(&("PI_NATIVES_DIR".to_string(), "/home/wes/.omp/natives".to_string())), "the generator's own, never the parent's /evil");
    assert_eq!(with_natives.iter().filter(|(k, _)| k == "PI_NATIVES_DIR").count(), 1);
}
