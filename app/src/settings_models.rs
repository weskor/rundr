//! The Settings window's "Walkthrough model" section: which provider and model write walkthroughs, chosen from what omp and claude really offer
//! (`rundr_explain::generator::catalogue`, read off the UI thread whenever the window opens) instead of typed from memory.
//!
//! - **Provider** (a kit `Combobox`): "Auto", every provider omp lists (one with no OAuth login that is not a custom provider is shown disabled, "not
//!   logged in", and cannot be chosen: the generator never uses an API key; a custom provider, one your own omp configuration defines, is "custom
//!   provider from your omp configuration" and can be chosen), and "Claude Code".
//! - **Model**: for an omp provider a searchable kit `Combobox` of its chat models, "Provider default" first (your own omp default when it is on that
//!   provider, else the first model omp lists for it: `catalogue::provider_default`; choosing it writes that model, so what runs is never a moving
//!   target the file does not name); for Claude Code a text field for an optional alias.
//! - **What is written** stays the two keys that were already there: `explain_cli: "omp"` and `explain_model: "<provider>/<name>"`, or `"claude"` and
//!   the alias, or `"auto"` and nothing (`Settings::pick_*`). A stored model that omp no longer lists is shown as unavailable, with why, and is kept
//!   until the person chooses another: it is never replaced by anything the window thinks better.
//! - **While it is read** a spinner row says so; where omp cannot be used (not on PATH, no login file) an error row has the reason, whole, and a
//!   "Retry" button; Auto and Claude Code stay choosable.
//! - **Environment for custom providers** (`explain_env`, a text field of names separated by commas, shown unless Claude Code is the pick): extra
//!   environment variables passed to omp when the model is a custom provider's, for a credential helper that needs one.

use crate::settings::{ModelPick, Settings};
use crate::settings_window::SettingsUi;
use rune::{El, Tx, col, row, text};
use rune_kit::{Button, ButtonVariant, Combobox, ComboboxOption, ControlSize, Kit, Spinner, TextInput};
use rundr_explain::generator::catalogue::{Catalogue, CatalogueOptions, OmpCatalogue, ProviderEntry, ProviderKind, catalogue};
use rundr_explain::generator::llm::{Cancel, ModelCliError, Reason};
use rundr_explain::model::Cli;
use std::path::Path;

/// The key of the section's heading, which "Choose model…" scrolls to.
pub const SECTION: &str = "walkthrough-model";

const AUTO: &str = "auto";
const CLAUDE: &str = "claude-code";
const OMP_DEFAULT: &str = "omp-default";
const PROVIDER_DEFAULT: &str = "provider-default";

/// How wide the choosers are: the same as the text fields of the window.
const CONTROL_W: f32 = 240.0;

/// What the window knows of what the two CLIs offer.
pub enum Offer {
    /// Nothing asked (a window made with no way to ask).
    NotAsked,
    /// A worker is reading it.
    Loading,
    Ready(Box<Catalogue>),
    /// Not even a catalogue came back (the read was cancelled).
    Failed(ModelCliError),
}

/// Reads what omp and claude offer: blocking, so a worker thread calls it.
pub fn read_offer(env: &[(String, String)], tmp: &Path) -> Offer {
    match catalogue(&CatalogueOptions { env, tmp, home: &rundr_explain::paths::data_home(), cancel: &Cancel::new() }) {
        Ok(found) => Offer::Ready(Box::new(found)),
        Err(error) => Offer::Failed(error),
    }
}

fn provider_key(provider: &str) -> String {
    format!("p:{provider}")
}

/// Why `claude` could not be used, in two or three words, for the chooser's detail.
fn claude_detail(error: &ModelCliError) -> &'static str {
    match error.reason {
        Reason::NotFound => "not on PATH",
        Reason::NotSubscription => "not signed in with a subscription",
        Reason::NoToolsFlag => "too old",
        _ => "cannot be used",
    }
}

impl SettingsUi {
    /// Asks again what omp and claude offer, off the UI thread: the rows show a spinner until the answer lands. An answer for an older ask is dropped.
    pub fn begin_offer(&mut self) {
        self.offer_id += 1;
        let id = self.offer_id;
        self.offer = Offer::Loading;
        let Some(handle) = self.me.clone() else { return };
        let (env, tmp) = crate::change::plan::model_env(crate::change::generate::env_from_process().as_deref());
        let _ = std::thread::Builder::new().name("rundr-models".to_owned()).spawn(move || {
            let offer = read_offer(&env, &tmp);
            handle.update(move |s: &mut SettingsUi, _tx: &mut Tx| s.offer_found(id, offer));
        });
    }

    pub(crate) fn offer_found(&mut self, id: u64, offer: Offer) {
        if id == self.offer_id {
            self.offer = offer;
        }
    }

    fn omp(&self) -> Option<&OmpCatalogue> {
        match &self.offer {
            Offer::Ready(found) => found.omp.as_ref().ok(),
            _ => None,
        }
    }

    /// The options of the provider chooser, and which one is the current choice.
    pub fn provider_options(&self) -> (Vec<ComboboxOption>, String) {
        let mut options = vec![{
            let mut auto = ComboboxOption::new(AUTO, "Auto");
            auto.detail = "your omp default if usable, else the first provider you are logged in to, else Claude Code".to_owned();
            auto
        }];
        let omp = self.omp();
        for provider in omp.iter().flat_map(|omp| &omp.providers) {
            let mut option = ComboboxOption::new(provider_key(&provider.id), provider.id.clone());
            match (&provider.problem, provider.kind) {
                (_, ProviderKind::Custom) => option.detail = "custom provider from your omp configuration".to_owned(),
                (Some(_), _) => {
                    option.disabled = true;
                    option.detail = "login could not be checked".to_owned();
                }
                (None, ProviderKind::NotLoggedIn) => {
                    option.disabled = true;
                    option.detail = "not logged in".to_owned();
                }
                (None, ProviderKind::Oauth) => {}
            }
            options.push(option);
        }
        let mut claude = ComboboxOption::new(CLAUDE, "Claude Code");
        if let Offer::Ready(found) = &self.offer
            && let Err(error) = &found.claude.ready
        {
            claude.detail = claude_detail(error).to_owned();
        }
        options.push(claude);
        let current = match self.settings.model_pick() {
            ModelPick::Auto => AUTO.to_owned(),
            ModelPick::Claude => CLAUDE.to_owned(),
            ModelPick::Omp(None) => {
                let mut own = ComboboxOption::new(OMP_DEFAULT, "omp, your default model");
                own.disabled = true;
                own.detail = "set by hand in settings.json".to_owned();
                options.insert(1, own);
                OMP_DEFAULT.to_owned()
            }
            ModelPick::Omp(Some(provider)) => {
                // A provider that is saved and not listed (omp's list not read, a provider that went away) stays what it was.
                if !options.iter().any(|o| o.id == provider_key(&provider)) {
                    let mut gone = ComboboxOption::new(provider_key(&provider), provider.clone());
                    gone.disabled = true;
                    gone.detail = if omp.is_some() { "unavailable: omp does not list it".to_owned() } else { "unavailable: omp's list is not read".to_owned() };
                    options.insert(1, gone);
                }
                provider_key(&provider)
            }
        };
        (options, current)
    }

    /// The options of the model chooser for omp `provider`, and the one that is the current choice (the saved model, listed or not).
    pub fn model_options(&self, provider: &str) -> (Vec<ComboboxOption>, Option<String>) {
        let saved = self.settings.explain_model.clone();
        let entry: Option<&ProviderEntry> = self.omp().and_then(|omp| omp.provider(provider));
        let mut options = Vec::new();
        if let (Some(omp), Some(entry)) = (self.omp(), entry) {
            if let Some(default) = omp.provider_default(provider) {
                let mut option = ComboboxOption::new(PROVIDER_DEFAULT, "Provider default");
                option.detail = default.name.clone();
                options.push(option);
            }
            for model in &entry.models {
                let mut option = ComboboxOption::new(model.id.clone(), model.name.clone());
                option.detail = model.id.clone();
                options.push(option);
            }
        }
        if !saved.is_empty() && !options.iter().any(|o| o.id == saved) {
            let mut gone = ComboboxOption::new(saved.clone(), format!("{saved} (unavailable)"));
            gone.disabled = true;
            gone.detail = if self.omp().is_some() { "omp does not list it".to_owned() } else { "omp's list is not read".to_owned() };
            options.insert(0, gone);
        }
        (options, Some(saved).filter(|m| !m.is_empty()))
    }

    /// What is wrong with what is saved, when something is: the saved provider or model is not offered now. It is kept; this says why.
    pub fn unavailable(&self) -> Option<String> {
        let ModelPick::Omp(Some(provider)) = self.settings.model_pick() else { return None };
        let saved = &self.settings.explain_model;
        let kept = " It is kept as it is until you choose another.";
        let Offer::Ready(found) = &self.offer else { return None };
        let Ok(omp) = &found.omp else { return Some(format!("The saved model {saved} cannot be checked while omp cannot be used.{kept}")) };
        match omp.provider(&provider) {
            None => Some(format!("The saved model {saved} is unavailable: omp does not list the provider {provider}.{kept}")),
            Some(entry) if !entry.kind.usable() => Some(format!("The saved model {saved} is unavailable: there is no OAuth login for {provider} (run `omp login {provider}`).{kept}")),
            Some(entry) if !entry.models.iter().any(|m| m.id == *saved) => Some(format!("The saved model {saved} is unavailable: omp does not list it for {provider}.{kept}")),
            Some(_) => None,
        }
    }

    /// A choice in the provider chooser: written at once, as every setting is. Auto and Claude Code are always there; an omp provider takes its default
    /// model (the one it already has when the person picks the provider that is already chosen); a disabled one never gets here.
    pub fn choose_provider(&mut self, id: &str) {
        match id {
            AUTO => self.settings.pick_auto(),
            CLAUDE => {
                let alias = self.alias.text.trim().to_owned();
                self.settings.pick_claude(if alias.contains('/') { "" } else { &alias });
            }
            other => {
                let Some(provider) = other.strip_prefix("p:") else { return };
                if self.settings.model_pick() == ModelPick::Omp(Some(provider.to_owned())) {
                    return;
                }
                let Some(model) = self.omp().and_then(|omp| omp.provider_default(provider)).map(|m| m.id.clone()) else { return };
                self.settings.pick_omp(&model);
            }
        }
        self.apply();
    }

    /// A choice in the model chooser: "Provider default" is resolved to the model it is now, and that model is what is saved.
    pub fn choose_model(&mut self, id: &str) {
        let ModelPick::Omp(Some(provider)) = self.settings.model_pick() else { return };
        let model = if id == PROVIDER_DEFAULT { self.omp().and_then(|omp| omp.provider_default(&provider)).map(|m| m.id.clone()) } else { Some(id.to_owned()) };
        if let Some(model) = model {
            self.settings.pick_omp(&model);
            self.apply();
        }
    }

    /// The rows of the section: provider, model (where there is one to choose), what is being read or why omp cannot be used, and what is wrong
    /// with what is saved. Every control ends inside its row and the words end before it (`app/src/settings_window.rs` tests measure it).
    pub fn model_rows(&self, k: &Kit, dark: bool, layer: &mut Vec<El>) -> Vec<El> {
        let c = &k.c;
        let st: &Settings = &self.settings;
        let pick = st.model_pick();
        let mut rows = Vec::new();

        let (options, current) = self.provider_options();
        let mut about = match &pick {
            ModelPick::Auto => "Your omp default model when its provider is usable (an OAuth login, or a custom provider of your omp configuration), else the first provider you are logged in to, else Claude Code. Every run has no tools and never an API key".to_owned(),
            ModelPick::Claude => "Claude Code runs it, with no tools and your Claude subscription".to_owned(),
            ModelPick::Omp(_) => "omp runs it, with no tools: with a subscription login, or with the credential you configured for a custom provider of your omp configuration. A provider you are not logged in to cannot be chosen (omp login <provider>)".to_owned(),
        };
        let mut words = col().key("explain-provider-words").gap(2.0).min_w(0.0).shrink().child(text("Provider").font(k.ty.ui).color(c.text_base));
        if pick == ModelPick::Auto
            && let Offer::Ready(found) = &self.offer
        {
            about.push_str(". ");
            about.push_str(&auto_now(found));
        }
        words = words.child(text(about).font(k.ty.small).color(c.text_muted).wrap().key("explain-provider-about"));
        let chooser = Combobox::new("explain-provider-box", &self.provider_box, &options, |s: &mut SettingsUi| &mut s.provider_box)
            .label("Walkthrough provider")
            .current(Some(&current))
            .search_placeholder("Search providers")
            .width(CONTROL_W)
            .on_choose(|s: &mut SettingsUi, id: &str, _tx: &mut Tx| s.choose_provider(id))
            .build(k, layer);
        // The chooser's own element is the popover's anchor (`explain-provider-box-trigger`): it keeps its key, and the row's key is on a wrapper.
        rows.push(row_of("explain-provider", words, row().key("explain-provider-chooser").child(chooser)));

        match &pick {
            ModelPick::Omp(Some(provider)) => {
                let (options, current) = self.model_options(provider);
                let words = col()
                    .key("explain-model-words")
                    .gap(2.0)
                    .min_w(0.0)
                    .shrink()
                    .child(text("Model").font(k.ty.ui).color(c.text_base))
                    .child(
                        text(format!("What omp lists for {provider}. Provider default is your omp default when it is on {provider}, else the first model omp lists for it"))
                            .font(k.ty.small)
                            .color(c.text_muted)
                            .wrap()
                            .key("explain-model-about"),
                    );
                let chooser = Combobox::new("explain-model-box", &self.model_box, &options, |s: &mut SettingsUi| &mut s.model_box)
                    .label("Walkthrough model")
                    .current(current.as_deref())
                    .search_placeholder("Search models")
                    .empty_message("No model matches")
                    .width(CONTROL_W)
                    .on_choose(|s: &mut SettingsUi, id: &str, _tx: &mut Tx| s.choose_model(id))
                    .build(k, layer);
                rows.push(row_of("explain-model", words, row().key("explain-model-chooser").child(chooser)));
            }
            ModelPick::Omp(None) => {
                let words = col()
                    .key("explain-model-words")
                    .gap(2.0)
                    .min_w(0.0)
                    .shrink()
                    .child(text("Model").font(k.ty.ui).color(c.text_base))
                    .child(text("This file names no model, so omp runs your own default. Choose a provider above to name one").font(k.ty.small).color(c.text_muted).wrap());
                rows.push(row_of("explain-model", words, text("Your omp default").font(k.ty.ui).color(c.text_muted).w(CONTROL_W).key("explain-model-input")));
            }
            ModelPick::Claude => {
                let words = col()
                    .key("explain-model-words")
                    .gap(2.0)
                    .min_w(0.0)
                    .shrink()
                    .child(text("Model").font(k.ty.ui).color(c.text_base))
                    .child(text("A Claude model name such as sonnet or opus. Empty is Claude Code's own default").font(k.ty.small).color(c.text_muted).wrap());
                let field = TextInput::new(&self.alias)
                    .placeholder("Claude's own default")
                    .label("Claude Code model")
                    .width(Some(CONTROL_W))
                    .on_edit(|s: &mut SettingsUi| &mut s.alias)
                    .on_key(|_: &mut SettingsUi, _: &rune::KeyEvent, _: &mut Tx| false)
                    .on_change(|s: &mut SettingsUi, _tx: &mut Tx| {
                        let alias = s.alias.text.trim().to_owned();
                        s.settings.pick_claude(&alias);
                        s.apply();
                    })
                    .build(k)
                    .key("explain-model-input");
                rows.push(row_of("explain-model", words, field));
            }
            ModelPick::Auto => {}
        }

        if pick != ModelPick::Claude {
            let words = col()
                .key("explain-env-words")
                .gap(2.0)
                .min_w(0.0)
                .shrink()
                .child(text("Environment for custom providers").font(k.ty.ui).color(c.text_base))
                .child(
                    text(
                        "Extra environment variables passed to omp for custom providers, by name, separated by commas. A credential helper may need one; AZURE_CONFIG_DIR, AWS_PROFILE, KUBECONFIG, SSH_AUTH_SOCK and a few more are passed when set",
                    )
                    .font(k.ty.small)
                    .color(c.text_muted)
                    .wrap()
                    .key("explain-env-about"),
                );
            let field = TextInput::new(&self.env_input)
                .placeholder("NAME, NAME")
                .label("Environment variables for custom providers")
                .width(Some(CONTROL_W))
                .on_edit(|s: &mut SettingsUi| &mut s.env_input)
                .on_key(|_: &mut SettingsUi, _: &rune::KeyEvent, _: &mut Tx| false)
                .on_change(|s: &mut SettingsUi, _tx: &mut Tx| {
                    s.settings.explain_env = crate::settings::env_names_from_text(&s.env_input.text);
                    s.apply();
                })
                .build(k)
                .key("explain-env-input");
            rows.push(row_of("explain-env", words, field));
        }

        match &self.offer {
            Offer::Loading => rows.push(
                row()
                    .key("explain-status")
                    .w_full()
                    .h(28.0)
                    .gap(8.0)
                    .center_y()
                    .label("Reading omp's providers and logins")
                    .child(Spinner::new().size(14.0).color(c.icon_accent).build(k))
                    .child(text("Reading omp\u{2019}s providers and logins\u{2026}").font(k.ty.small).color(c.text_muted).single_line()),
            ),
            Offer::Ready(found) => {
                if let Err(error) = &found.omp {
                    rows.push(self.error_row(k, error));
                }
            }
            Offer::Failed(error) => rows.push(self.error_row(k, error)),
            Offer::NotAsked => {}
        }
        if let Some(why) = self.unavailable() {
            rows.push(col().key("explain-unavailable").w_full().py(6.0).child(text(why).font(k.ty.small).color(crate::theme::status(dark).blocked).wrap()));
        }
        rows
    }

    /// omp cannot be used: why, whole and selectable, and "Retry".
    fn error_row(&self, k: &Kit, error: &ModelCliError) -> El {
        let c = &k.c;
        let retry = Button::new("Retry").variant(ButtonVariant::Neutral).control_size(ControlSize::Small).on_press(|s: &mut SettingsUi| s.begin_offer()).build(k).key("explain-retry");
        col()
            .key("explain-error")
            .w_full()
            .py(6.0)
            .gap(8.0)
            .child(text("omp cannot be used right now").font(k.ty.small_medium).color(c.text_base))
            .child(text(error.explain()).font(k.ty.small).color(c.text_muted).wrap().selectable(true).key("explain-error-text"))
            .child(row().key("explain-error-actions").child(retry))
    }
}

/// What Auto would use right now, from what was read: the run's own order (`Catalogue::omp`'s `auto_model`, then claude).
fn auto_now(found: &Catalogue) -> String {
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

/// One row of the section's own shape: words on the left (`min_w(0)`, shrinking), the control at the right edge.
fn row_of(key: &'static str, words: El, control: El) -> El {
    row().key(key).w_full().py(6.0).gap(16.0).center_y().justify_between().child(words).child(control)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::change::entry_tests::fake_claude::Fake;

    fn omp_of(offer: &Offer) -> &OmpCatalogue {
        let Offer::Ready(found) = offer else { panic!("the offer was read") };
        found.omp.as_ref().expect("omp can be used")
    }

    #[test]
    fn the_offer_is_read_from_the_two_clis_without_asking_a_model_and_logins_are_counted_never_named() {
        let root = crate::tmp::Tmp::new("offer");
        let fake = Fake::new(&root, true).with_omp();
        let offer = read_offer(&fake.env(), &fake.tmp());
        let omp = omp_of(&offer);
        assert_eq!(omp.providers.iter().map(|p| (p.id.as_str(), p.kind, p.models.len())).collect::<Vec<_>>(), [("anthropic", ProviderKind::Oauth, 2), ("xai-oauth", ProviderKind::Oauth, 1)]);
        assert_eq!(omp.default.as_ref().map(|d| d.model.as_str()), Some("anthropic/claude-fake-1"));
        assert!(omp.model("anthropic/claude-fake-1").is_some_and(|m| m.default));
        let Offer::Ready(found) = &offer else { unreachable!() };
        assert!(found.claude.on_path && found.claude.ready.is_ok());
        assert_eq!((fake.omp_calls(), fake.calls()), (0, 0), "no model was asked, by either CLI");
        assert!(!format!("{:?}", found).contains("someone@example.com"), "an account's identity is nowhere in what was read");
        assert!(fake.left_in_tmp().is_empty(), "{:?}", fake.left_in_tmp());
        // Nobody logged in: every provider is there, and none can be chosen.
        fake.omp_accounts("none");
        let offer = read_offer(&fake.env(), &fake.tmp());
        assert!(omp_of(&offer).providers.iter().all(|p| p.kind == ProviderKind::NotLoggedIn));
        // No omp at all: the reason is what the window shows, and claude is still read.
        let bare = crate::tmp::Tmp::new("offer-bare");
        let none = Fake::new(&bare, true);
        let Offer::Ready(found) = read_offer(&none.env(), &none.tmp()) else { panic!("read") };
        assert!(found.omp.as_ref().is_err_and(|e| e.reason == Reason::NotFound) && found.claude.ready.is_ok());
    }
}
