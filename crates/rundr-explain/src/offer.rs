//! What the Settings page knows of what the two model CLIs offer (omp's providers and models, whether claude can be used), read off the UI thread whenever the page opens, and the words it says about it.
//! Pure: nothing here draws or touches the window.

use crate::generator::catalogue::{Catalogue, CatalogueOptions, OmpCatalogue, ProviderEntry, ProviderKind, catalogue};
use crate::generator::llm::{Cancel, ModelCliError, Reason};
use crate::model::Cli;
use std::path::Path;

/// What the page knows of what the two CLIs offer.
pub enum Offer {
    /// Nothing asked (a scene or a test: no process is started).
    NotAsked,
    /// A worker is reading it.
    Loading,
    Ready(Box<Catalogue>),
    /// Not even a catalogue came back (the read was cancelled).
    Failed(ModelCliError),
}

/// Reads what omp and claude offer: blocking, so a worker thread calls it.
pub fn read_offer(env: &[(String, String)], tmp: &Path) -> Offer {
    match catalogue(&CatalogueOptions { env, tmp, home: &crate::paths::data_home(), cancel: &Cancel::new() }) {
        Ok(found) => Offer::Ready(Box::new(found)),
        Err(error) => Offer::Failed(error),
    }
}

pub fn provider_key(provider: &str) -> String {
    format!("p:{provider}")
}

/// Why `claude` could not be used, in two or three words, for the chooser's detail.
pub fn claude_detail(error: &ModelCliError) -> &'static str {
    match error.reason {
        Reason::NotFound => "not on PATH",
        Reason::NotSubscription => "not signed in with a subscription",
        Reason::NoToolsFlag => "too old",
        _ => "cannot be used",
    }
}

/// What Auto would use right now, from what was read: the run's own order (`Catalogue::omp`'s `auto_model`, then claude).
pub fn auto_now(found: &Catalogue) -> String {
    match &found.omp {
        Ok(omp) => match omp.auto_model() {
            Some(model) => format!("Right now Auto would use omp \u{b7} {}", model.id),
            None if found.claude.ready.is_ok() => "Right now Auto would use Claude Code".to_owned(),
            None => "Right now Auto has nothing it can use".to_owned(),
        },
        Err(error) if error.cli == Cli::Omp && found.claude.ready.is_ok() => "Right now Auto would use Claude Code".to_owned(),
        Err(_) => "Right now Auto has nothing it can use".to_owned(),
    }
}

/// What a scene and the tests show of the model rows without asking any CLI: omp with anthropic (logged in, two models; the user's own default is the second),
/// xai-oauth (no login) and openai (logged in, two models), in that order, and Claude Code usable.
pub fn fixture() -> Offer {
    use crate::generator::catalogue::{ClaudeState, DefaultModel, Model};
    let entry = |id: &str, kind: ProviderKind, models: &[(&str, &str)]| ProviderEntry {
        id: id.to_owned(),
        kind,
        problem: None,
        tools_off: None,
        models: models.iter().map(|(name, shown)| Model { id: format!("{id}/{name}"), name: (*shown).to_owned(), default: false }).collect(),
    };
    let providers = vec![
        entry("anthropic", ProviderKind::Oauth, &[("claude-opus-5-5", "Claude Opus 5.5"), ("claude-sonnet-5-5", "Claude Sonnet 5.5")]),
        entry("xai-oauth", ProviderKind::NotLoggedIn, &[("grok-4.7", "Grok 4.7")]),
        entry("openai", ProviderKind::Oauth, &[("gpt-5.5", "GPT 5.5"), ("gpt-5.5-mini", "GPT 5.5 mini")]),
    ];
    let omp = OmpCatalogue {
        version: Some("omp/19.1.0".into()),
        agent_dir: "/home/x/.omp/agent".into(),
        profile: None,
        default: Some(DefaultModel { model: "anthropic/claude-sonnet-5-5".into(), thinking: None }),
        default_problem: None,
        custom_problem: None,
        providers,
    };
    Offer::Ready(Box::new(Catalogue { omp: Ok(omp), claude: ClaudeState { on_path: true, ready: Ok(()) } }))
}
