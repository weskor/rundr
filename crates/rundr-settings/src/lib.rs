//! `$RUNDR_HOME/settings.json` (default `~/.config/rundr`): how rundr looks. Written by
//! the Settings page, edited by hand, reloaded live (see `Rundr::reload_settings`).
//! Per-window view state (focus, zoom, sidebar) lives apart, in `view.json` and `ui.json`.
//!
//! Layer `settings` of `docs/architecture.md`: every feature reads its own settings through [`SettingsHost`] (a feature's host trait extends it), the window owns the
//! one [`Settings`] and the files, and nothing here knows either.

#![forbid(unsafe_code)]

pub mod grammar;
pub mod alerts;
pub mod code_font;
pub mod open_mono;
pub mod keyedit;
pub mod keyfile;
#[cfg(test)]
mod keyfile_tests;
pub mod keys;
pub mod keysave;
pub mod recorder;
pub mod rendering;
pub mod rows;
pub mod scheme;
pub mod seq;
pub mod space_colors;
pub mod teach;

use rundr_explain::generator::env::{is_env_name, is_reserved};
use rundr_kernel::host::ShellHost;
pub use rundr_skills::launch::Mode as AgentSkills;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const MIN_FONT: f32 = 8.0;
pub const MAX_FONT: f32 = 36.0;
/// The most of the person's own kind rules (`change_kinds`) that are kept.
pub const MAX_KIND_RULES: usize = 64;
pub const DEFAULT_FONT: f32 = 13.0;
/// How big the whole window is drawn, 1 = as designed (herdr-app's range).
pub const MIN_ZOOM: f32 = 0.5;
pub const MAX_ZOOM: f32 = 3.0;

/// The zoom `steps` tenths from `zoom` (0 resets to 1), within the range.
pub fn next_zoom(zoom: f32, steps: i32) -> f32 {
    if steps == 0 {
        return 1.0;
    }
    (((zoom * 10.0).round() + steps as f32) / 10.0).clamp(MIN_ZOOM, MAX_ZOOM)
}

/// What a feature may count on of the window's settings: read them, change them and say so. A feature's host trait extends this, never the window's state.
pub trait SettingsHost: ShellHost {
    /// The settings in force.
    fn settings(&self) -> &Settings;
    /// The settings, to change one; [`SettingsHost::settings_changed`] must follow.
    fn settings_mut(&mut self) -> &mut Settings;
    /// What follows a change made through [`SettingsHost::settings_mut`]: put in range, written, applied to the window.
    fn settings_changed(&mut self);
    /// The keymap in force: what a key is bound to (`keys::Keymap::find`, `label_for`).
    fn keymap(&self) -> &keys::Keymap;
}

// A test's own folder for the files rundr writes (per thread, so tests don't meet).
thread_local! {
    static TEST_HOME: std::cell::RefCell<Option<PathBuf>> = const { std::cell::RefCell::new(None) };
}

/// Makes `home` rundr's own folder on this thread (a test's: it never meets another's, nor a person's).
pub fn set_test_home(home: PathBuf) {
    TEST_HOME.with(|h| *h.borrow_mut() = Some(home));
}

static FIXTURE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// A scene is a fixture: it never writes a person's files. The window says so once, at start.
pub fn set_fixture(on: bool) {
    FIXTURE.store(on, std::sync::atomic::Ordering::Relaxed);
}

/// Whether this run is a fixture (a scene): it writes no file of a person's.
pub fn is_fixture() -> bool {
    FIXTURE.load(std::sync::atomic::Ordering::Relaxed)
}

/// The value of `open_in` that follows the editor the system has (the open-in feature's `Auto`).
pub const OPEN_IN_AUTO: &str = "auto";

/// rundr's own folder: `$RUNDR_HOME`, else `~/.config/rundr`.
pub fn home_dir() -> PathBuf {
    if let Some(home) = TEST_HOME.with(|h| h.borrow().clone()) {
        return home;
    }
    match std::env::var_os("RUNDR_HOME").filter(|h| !h.is_empty()) {
        Some(h) => PathBuf::from(h),
        None => rundr_core::core_bin::home().join(".config").join("rundr"),
    }
}

pub fn file(name: &str) -> PathBuf {
    home_dir().join(name)
}

/// What a scene prints for rundr's own folder: where it is for a person who has not moved it.
const SHOWN_HOME: &str = "~/.config/rundr";

/// A path as the window prints it. In a scene (a fixture) or a test, rundr's folder is a temporary one made for that render, and its name is random: printed, it would make two renders
/// of one scene differ, so a path in it is shown under [`SHOWN_HOME`], the real path unchanged. Everywhere else the path is shown as it is.
pub fn shown(path: &Path) -> String {
    if FIXTURE.load(std::sync::atomic::Ordering::Relaxed) || TEST_HOME.with(|h| h.borrow().is_some()) {
        let home = home_dir();
        // A link's target is resolved, so the folder may be named by its resolved path too.
        let resolved = home.canonicalize().unwrap_or_else(|_| home.clone());
        if let Ok(rest) = path.strip_prefix(&home).or_else(|_| path.strip_prefix(&resolved)) {
            return Path::new(SHOWN_HOME).join(rest).display().to_string();
        }
    }
    path.display().to_string()
}

/// A file of rundr's own as `T`: `None` when it is missing, or when it does not read: that one is set aside as
/// `<name>.broken` first, so the defaults that replace it on the next save do not destroy what was in it.
pub fn load_json<T: serde::de::DeserializeOwned>(name: &str) -> Option<T> {
    let text = std::fs::read_to_string(file(name)).ok()?;
    match serde_json::from_str(&text) {
        Ok(v) => Some(v),
        Err(_) => {
            let _ = std::fs::rename(file(name), file(&format!("{name}.broken")));
            None
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    Dark,
    Light,
    #[default]
    System,
}

impl Theme {
    pub fn parse(s: &str) -> Option<Theme> {
        match s {
            "dark" => Some(Theme::Dark),
            "light" => Some(Theme::Light),
            "system" => Some(Theme::System),
            _ => None,
        }
    }

    /// Whether to draw dark, given what the system says.
    pub fn dark(self, system_dark: bool) -> bool {
        match self {
            Theme::Dark => true,
            Theme::Light => false,
            Theme::System => system_dark,
        }
    }
}

/// Whether the terminals' text gets macOS font smoothing's stem thickening (`rundr_term::Smoothing`): `auto` does what the window's own text does, which is what Appearance ›
/// Text rendering says (`rendering`): thickened where that mode dilates (the Mac's classic smoothing, "Retina-like", "Windfoil, macOS weight"), plain where it does not (the
/// default on every platform, a Mac's included: OpenCode draws its text there without font smoothing); `on` and `off` force it either way, for the terminals alone.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TextSmoothing {
    #[default]
    Auto,
    On,
    Off,
}

impl TextSmoothing {
    pub const ALL: [TextSmoothing; 3] = [TextSmoothing::Auto, TextSmoothing::On, TextSmoothing::Off];

    pub fn parse(s: &str) -> Option<TextSmoothing> {
        match s {
            "auto" => Some(TextSmoothing::Auto),
            "on" => Some(TextSmoothing::On),
            "off" => Some(TextSmoothing::Off),
            _ => None,
        }
    }
}

/// Settings › Appearance › Reduce motion (OpenCode's `ReduceMotion`): `system` follows the system's own preference (the XDG portal on Linux, the accessibility setting on macOS), `on` and `off` decide
/// for this window whatever the system says. With it on every animation the window keeps lands at once (`rundr_ui::motion`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ReduceMotion {
    #[default]
    System,
    On,
    Off,
}

impl ReduceMotion {
    pub const ALL: [ReduceMotion; 3] = [ReduceMotion::System, ReduceMotion::On, ReduceMotion::Off];

    pub fn parse(s: &str) -> Option<ReduceMotion> {
        match s {
            "system" => Some(ReduceMotion::System),
            "on" => Some(ReduceMotion::On),
            "off" => Some(ReduceMotion::Off),
            _ => None,
        }
    }

    /// Whether this window reduces motion, given what the system says: the one answer every animation asks (`views::view` hands it to rune, the walkthrough player reads it).
    pub fn resolve(self, system: bool) -> bool {
        match self {
            ReduceMotion::System => system,
            ReduceMotion::On => true,
            ReduceMotion::Off => false,
        }
    }
}

/// How tall a terminal's rows are (`settings.json`'s `terminal_line_height`), as a multiple of the font's ascent + descent: `comfortable` is 1.15 (herdr-app's, what rundr has always drawn), `compact` 1.05 and `tight` 1.0, which is
/// OpenCode's (its cell is the font's ascent + descent).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LineHeight { #[default] Comfortable, Compact, Tight }

impl LineHeight {
    pub const ALL: [LineHeight; 3] = [LineHeight::Comfortable, LineHeight::Compact, LineHeight::Tight];
    pub fn factor(self) -> f32 { match self { LineHeight::Comfortable => 1.15, LineHeight::Compact => 1.05, LineHeight::Tight => 1.0 } }
}

/// How long a closed pane, tab or space can be brought back (`settings.json`'s `terminal_keep_closed`, Settings › Terminal): its terminals keep running for that long (`rundr_core::closed`) and then end;
/// `off` ends them at once, as closing always did.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum KeepClosed {
    #[serde(rename = "off")]
    Off,
    #[default]
    #[serde(rename = "10s")]
    Seconds10,
    #[serde(rename = "30s")]
    Seconds30,
    #[serde(rename = "1m")]
    Minute,
}

impl KeepClosed {
    pub const ALL: [KeepClosed; 4] = [KeepClosed::Off, KeepClosed::Seconds10, KeepClosed::Seconds30, KeepClosed::Minute];

    /// The window in seconds (0: none).
    pub fn secs(self) -> u32 {
        match self {
            KeepClosed::Off => 0,
            KeepClosed::Seconds10 => 10,
            KeepClosed::Seconds30 => 30,
            KeepClosed::Minute => 60,
        }
    }
}

/// How the Change view lays out a changed line (`settings.json`'s `change_layout`): one column with the removed line above the added one
/// (`unified`), or the old text on the left and the new on the right (`split`). Split needs room (two halves of at least
/// `change::layout::MIN_HALF` points); where the diff column is narrower the view draws unified and keeps this choice.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ChangeLayout {
    #[default]
    Unified,
    Split,
}

impl ChangeLayout {
    pub const ALL: [ChangeLayout; 2] = [ChangeLayout::Unified, ChangeLayout::Split];

    pub fn label(self) -> &'static str {
        match self {
            ChangeLayout::Unified => "Unified",
            ChangeLayout::Split => "Split",
        }
    }
}

/// Which colours code and diffs are drawn in (`settings.json`'s `code_colors`): `pierre` (the default: Pierre's own, the ground, the syntax, the changed rows and
/// the line numbers of diffs.com) or `theme` (the colour theme's own, OpenCode's).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CodeColors {
    #[default]
    Pierre,
    Theme,
}

impl CodeColors {
    pub const ALL: [CodeColors; 2] = [CodeColors::Pierre, CodeColors::Theme];

    pub fn label(self) -> &'static str {
        match self {
            CodeColors::Pierre => "Pierre",
            CodeColors::Theme => "From the theme",
        }
    }
}

/// How Walkthrough mode lays a step out (`settings.json`'s `walk_layout`): `read` (default) is a reading page per step, scrolling vertically,
/// `play` is the player (diagram stage, caption band, transport, code panel).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WalkLayout {
    #[default]
    Read,
    Play,
}

impl WalkLayout {
    pub const ALL: [WalkLayout; 2] = [WalkLayout::Read, WalkLayout::Play];

    pub fn label(self) -> &'static str {
        match self {
            WalkLayout::Read => "Read",
            WalkLayout::Play => "Play",
        }
    }

    pub fn other(self) -> WalkLayout {
        match self {
            WalkLayout::Read => WalkLayout::Play,
            WalkLayout::Play => WalkLayout::Read,
        }
    }
}

/// Which model CLI makes walkthroughs (`settings.json`'s `explain_cli`): `auto` is `omp` when it is on PATH and passes its checks (tools off,
/// a subscription login, a model), else `claude`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ExplainCli {
    #[default]
    Auto,
    Claude,
    Omp,
}

impl ExplainCli {
    /// The generator's own word for it.
    pub fn choice(self) -> rundr_explain::generator::CliChoice {
        use rundr_explain::generator::CliChoice;
        match self {
            ExplainCli::Auto => CliChoice::Auto,
            ExplainCli::Claude => CliChoice::Claude,
            ExplainCli::Omp => CliChoice::Omp,
        }
    }
}

/// What the Settings page's "Walkthrough model" chooser shows for the stored pair `explain_cli` and `explain_model` (the keys are kept as they were,
/// so an existing file reads the same): Auto, Claude Code (the model is its alias, empty for its own default), or omp.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ModelPick {
    Auto,
    Claude,
    /// omp with the model's provider; `None` is the user's own default model in omp (an `omp` file with no model, which the window never writes).
    Omp(Option<String>),
}

impl Settings {
    pub fn model_pick(&self) -> ModelPick {
        match self.explain_cli {
            ExplainCli::Auto => ModelPick::Auto,
            ExplainCli::Claude => ModelPick::Claude,
            ExplainCli::Omp => ModelPick::Omp(self.explain_model.split_once('/').map(|(provider, _)| provider.to_owned())),
        }
    }

    /// Auto: `auto` and no model.
    pub fn pick_auto(&mut self) {
        self.explain_cli = ExplainCli::Auto;
        self.explain_model.clear();
    }

    /// Claude Code with `alias` (empty: its own default). A model that is omp's (`provider/name`) is not a Claude alias, so it does not stay.
    pub fn pick_claude(&mut self, alias: &str) {
        self.explain_cli = ExplainCli::Claude;
        self.explain_model = alias.trim().chars().take(100).collect();
    }

    /// omp with `selector` (`provider/name`).
    pub fn pick_omp(&mut self, selector: &str) {
        self.explain_cli = ExplainCli::Omp;
        self.explain_model = selector.trim().chars().take(100).collect();
    }

    /// The Claude alias that is stored: the model when Claude Code is the pick (and it is not omp-shaped), else none.
    pub fn claude_alias(&self) -> &str {
        if self.explain_cli == ExplainCli::Claude && !self.explain_model.contains('/') { &self.explain_model } else { "" }
    }
}

/// What one kind of alert does (`Settings::alert_kinds`): whether it posts a system notification, and whether it plays its sound (only the kinds that have one).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AlertChoice {
    pub notify: bool,
    pub sound: bool,
}

impl Default for AlertChoice {
    fn default() -> Self {
        AlertChoice { notify: true, sound: true }
    }
}

impl Settings {
    /// Whether the terminals' text is drawn with stem thickening: `on` and `off` decide; `auto` follows the window's own text (what Appearance › Text rendering comes to on this machine,
    /// `rendering::thickens`), so a Mac, whose default draws without font smoothing, has plain terminal text beside plain labels.
    pub fn terminal_thickened(&self) -> bool {
        match self.terminal_smoothing {
            TextSmoothing::On => true,
            TextSmoothing::Off => false,
            TextSmoothing::Auto => {
                let facts = rendering::Facts::here();
                rendering::thickens(rendering::resolve(self.text_renderer, facts).mode(facts.system))
            }
        }
    }

    /// What the alert kind `kind` (`alerts::Kind::id`) does: both, unless the settings say otherwise.
    pub fn alert_choice(&self, kind: &str) -> AlertChoice {
        self.alert_kinds.get(kind).copied().unwrap_or_default()
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// The terminals' font family; empty: the system monospace.
    pub font: String,
    /// Points at zoom 1.
    pub font_size: f32,
    /// How big the whole window is drawn, terminals included (1 = as designed). The zoom keys
    /// change it.
    pub zoom: f32,
    pub theme: Theme,
    /// The colour theme, one of OpenCode's by id (`oc-2`, `dracula`, `nord`, …; `theme::known`): every colour of the window and the terminal's ground
    /// come from it, in the appearance `theme` says (each theme has a light and a dark half). An unknown id is the default.
    pub color_theme: String,
    /// An accent the person chose over the theme's own: `#rrggbb`, or empty (the theme's). Appearance › Accent.
    pub accent: String,
    /// Space between a terminal's edge and its text, points: `[x, y]`.
    pub terminal_padding: [f32; 2],
    /// 0..1: below 1, what's behind a terminal shows through its background.
    pub terminal_opacity: f32,
    /// The WCAG contrast ratio text keeps against its background (1: leave colours alone).
    pub minimum_contrast: f32,
    /// Stem thickening of the terminals' text: `auto`, `on` or `off`.
    pub terminal_smoothing: TextSmoothing,
    /// The imported colour scheme the terminals draw in (`terminal-colors/<name>.json` in rundr's folder), or empty: the colours of the app's theme. Settings › Terminal › Colours.
    pub terminal_colors: String,
    /// Reduce motion: `system` (default), `on` or `off`. Appearance › Reduce motion.
    pub reduce_motion: ReduceMotion,
    /// How tall the terminals' rows are: `comfortable`, `compact` or `tight`.
    pub terminal_line_height: LineHeight,
    /// Ask before text that would run commands is pasted into a terminal (several lines, or control characters, into a program that did not ask for
    /// bracketed paste): the question shows the text. "Don't ask again" in it turns this off.
    pub terminal_paste_warning: bool,
    /// How long a closed pane, tab or space can be brought back, its programs running meanwhile: `off`, `10s` (default), `30s` or `1m`. Settings › Terminal.
    pub terminal_keep_closed: KeepClosed,
    /// What rundr does about its skills (`rundr skill`, docs/skills.md): `off`, `started` (default: an agent rundr starts is told in one sentence) or `installed` (also written into the skills folder of each agent on this machine). Settings › Terminal › Agents.
    pub agent_skills: AgentSkills,
    /// The colours of code and diffs: Pierre's (default) or the colour theme's own. Appearance › Code colours.
    pub code_colors: CodeColors,
    /// The font of the code and every other monospace text of the windows, by name (`code_font`): `OpenMono` (the default, with its icons), `IBM Plex Mono`,
    /// `System monospace`, or an installed family typed by name. A file from before the list says `""`, which is the default.
    pub code_font: String,
    /// How the windows' own text is rasterised (`rendering`): OpenCode's Text rendering. The default draws without font smoothing on a Mac, as OpenCode does.
    pub text_renderer: rendering::TextRenderer,
    /// File-type badges in colour (Material Icon Theme's artwork) in lists, headers and the file palette; off, they are the grey glyphs the trees have. Trees are
    /// grey either way (OpenCode's rule).
    pub coloured_file_icons: bool,
    /// A sound when an agent needs you or finishes unseen.
    pub sounds: bool,
    /// A system notification for the same.
    pub notifications: bool,
    /// What each kind of alert does (`alerts::Kind::id`: `needs_you`, `finished`, `checks_failed`, …): a system notification, and a sound where the kind
    /// has one. A kind with no entry does both. `sounds` and `notifications` above are the switches over all of them.
    pub alert_kinds: std::collections::BTreeMap<String, AlertChoice>,
    /// The Change view hides changes that are only whitespace (`space w`, the Diff options menu): a display filter over the same diff, so
    /// hunk ids, notes and stored coverage do not change. Those lines are outside the coverage totals while it is on.
    pub change_hide_whitespace: bool,
    /// The Change view does not list the files of kind `tests` (in the diff or the file tree; `space h`, the Diff options menu): a display filter
    /// like the one above, so they stay in every total, and a bar at the end of the diff says how many are hidden. A jump to one shows it for that visit.
    pub change_hide_tests: bool,
    /// The person's own rules for what kind a file is (`source`, `tests`, `generated`, `docs`, `config`): `{ "glob": "legacy/", "kind": "docs" }`, the
    /// first that matches a path wins and they come before the built-in rules (see `rundr_explain::kinds`).
    pub change_kinds: Vec<rundr_explain::kinds::KindRule>,
    /// The Change view wraps long lines inside the text column instead of scrolling them sideways (`space l`, the Diff options menu); on by default, as OpenCode's
    /// review does. A settings file from before the one Changes view wrote this as `change_next_wrap`, which is read here (`change_wrap`, the setting of the view
    /// that is gone, is ignored).
    #[serde(alias = "change_next_wrap")]
    pub change_wrap_lines: bool,
    /// The Change view shows the request's existing discussion (its review threads) under the lines they are on, read-only (`space d`, the Diff options
    /// menu). On by default; it does something only for a space that has a request.
    pub change_discussion: bool,
    /// The Change view's layout for a changed line: `unified` (default) or `split`, the old text left and the new right (`space v`, the Diff
    /// options menu). Split falls back to unified where the diff column is narrower than two halves; the choice stays.
    pub change_layout: ChangeLayout,
    /// How Walkthrough mode lays a step out: `read` (default), a page per step, or `play`, the player (`v` in Walkthrough mode, the Read | Play
    /// control in the step strip).
    pub walk_layout: WalkLayout,
    /// The Read layout's "Map" section (the walkthrough's diagram) is open (`space m`); open by default where the page has room (a narrow panel folds it until it is opened there).
    pub walk_map: bool,
    /// The model CLI that makes walkthroughs: `auto` (omp when it passes its checks, else claude), `omp` or `claude`.
    pub explain_cli: ExplainCli,
    /// The model for `--model`: omp's is `provider/name` (for example `anthropic/claude-sonnet-5-5`), claude's a name without a `/`. With
    /// `auto`, a name with a `/` goes to omp only and one without to claude only (the run says so when the CLI that ran did not get it).
    /// Empty: omp's own default model (`omp config get`), and claude's.
    pub explain_model: String,
    /// Extra environment variables passed to omp for custom providers (providers defined in your own omp configuration): exact names, default none. A
    /// credential helper of a custom provider may need one; the usual ones (`AZURE_CONFIG_DIR`, `AWS_PROFILE`, `KUBECONFIG`, `SSH_AUTH_SOCK` and a few
    /// more) are passed when set without being listed. Only a name written here can pass a variable that looks like a secret.
    pub explain_env: Vec<String>,
    /// The person's own instructions for every walkthrough (emphasis and ordering only, never the layout or which files are covered): at most
    /// `rundr_explain::instructions::MAX_CHARS` characters, kept sanitised. A repository's own instructions (`explain/instructions/<repoKey>.md` in
    /// rundr's own folder) are used instead where it has any. Empty: none.
    pub explain_instructions: String,
    /// What "Open in" opens a folder or a file with (`open_in::preferred`): `auto` (the first editor found: VS Code, Cursor, Zed, Sublime Text), an editor's id
    /// (`vscode`, `cursor`, `zed`, `sublime-text`, …) or `custom` (the command below). One that is not installed (any more) is `auto`.
    pub open_in: String,
    /// The person's own command for "Open in": words split at blanks (a quote groups) before `{path}` and `{line}` are put in, never run by a shell. It needs `{path}`.
    pub open_in_custom: String,
    /// Look for the open pull or merge request of each space's branch in the background (`gh`, `glab`) and show it under the space.
    pub watch_requests: bool,
    /// Keep the automation engine running when rundr's window is closed (`rundr automation serve`, a terminal in herdr-core): the agents keep working without the window, and what
    /// watches them and sends to them should too. On by default. Off: quitting the window stops the engine, and launching it starts the engine again.
    pub keep_automations: bool,
    /// Speak a walkthrough's narration with the system's speech (macOS), the lit word following the voice. Off, or where there is no
    /// speech engine, the narration plays in silence at its own pace. The mute button and `m` in the player flip it.
    pub speak_narration: bool,
    /// The system voice that speaks it, by its identifier (`com.apple.voice.compact.en-US.Samantha`); empty: the system's default voice for the
    /// narration's language. A voice that is not installed (any more) is the default one too.
    pub narration_voice: String,
    /// The Changes view keeps a snapshot of the working tree when an agent of the space stops and when the Changes panel is closed or hidden (a copy of the
    /// changed files under rundr's own folder, never inside the repository), which "Since the agent last stopped" and "Since my last look" read against
    /// (`change::since`). On by default; off, no copy is made and the two sources say nothing is recorded.
    pub change_snapshots: bool,
    /// The walkthrough prompt offers the model one generated `ui` block (a card, list, stats or table) per step for a summary or a risk list, which is checked
    /// and dropped when it is not valid (`rundr_explain::generator`). Off by default; a walkthrough without blocks reads as before.
    pub walk_rich_blocks: bool,
    /// The Files pane's tree lists the files git ignores (dimmed). Off by default; the file jump and the filter find them either way once it is on.
    pub files_show_ignored: bool,
    /// The Files pane's tree lists files and folders whose names start with a dot (`.git` is never listed). Off by default.
    pub files_show_hidden: bool,
    /// The Files pane wraps long lines of the code it shows (`space l`, "Wrap lines in file"). Off by default: they scroll sideways.
    pub files_wrap: bool,
    /// A press of a file in the Files tree opens it in the preview tab, which the next such press replaces until the person keeps it (a double press, or
    /// doing something to it). Off: every file opens in a tab of its own. On by default, as OpenCode's.
    pub files_preview: bool,
    /// Developer: record the last minute of the window's frames (the rect and opacity of each keyed element, never pixels) so `app.rewind` can freeze it and step back
    /// over what moved (`toolbox::rewind`). Off by default: nothing is recorded, nothing is allocated.
    pub dev_rewind: bool,
    /// Show a tip card now and then (`toolbox::tips`: at most one a day, the first after an hour of use). "Don't show tips" on the card turns it off.
    pub tips: bool,
    /// Look for a newer rundr now and then and fetch it (Settings › Updates). Nothing is put in place without the person.
    pub check_updates: bool,
    /// Dictation into the focused terminal or text field through the Hex app, which must be installed and running (`toolbox::dictation`). Off by default.
    pub dictation: bool,
    /// The longest a dictation may record, in seconds: a recording that has been on this long ends by itself, with a toast (`toolbox::dictation`). 30 to 600; 2 minutes by default.
    pub dictation_max_secs: u32,
}

/// How long a dictation may record, in seconds: the default, and the range a person (or a hand edit) can put it in.
pub const DICTATION_MAX_DEFAULT: u32 = 120;
pub const DICTATION_MAX_MIN: u32 = 30;
pub const DICTATION_MAX_MAX: u32 = 600;

impl Default for Settings {
    fn default() -> Self {
        Settings {
            font: String::new(),
            font_size: DEFAULT_FONT,
            zoom: 1.0,
            theme: Theme::System,
            color_theme: opencode_ui::themes::DEFAULT.to_owned(),
            accent: String::new(),
            terminal_padding: [12.0, 8.0],
            terminal_opacity: 1.0,
            minimum_contrast: 1.0,
            terminal_smoothing: TextSmoothing::Auto,
            terminal_colors: String::new(),
            reduce_motion: ReduceMotion::System,
            terminal_line_height: LineHeight::Comfortable,
            terminal_paste_warning: true,
            terminal_keep_closed: KeepClosed::default(),
            agent_skills: AgentSkills::default(),
            code_font: code_font::OPEN_MONO.to_owned(),
            code_colors: CodeColors::Pierre,
            text_renderer: rendering::TextRenderer::Default,
            coloured_file_icons: true,
            change_hide_whitespace: false,
            change_hide_tests: false,
            change_kinds: Vec::new(),
            change_wrap_lines: true,
            change_discussion: true,
            change_layout: ChangeLayout::Unified,
            walk_layout: WalkLayout::Read,
            walk_map: true,
            explain_cli: ExplainCli::Auto,
            explain_model: String::new(),
            explain_env: Vec::new(),
            explain_instructions: String::new(),
            open_in: OPEN_IN_AUTO.to_owned(),
            open_in_custom: String::new(),
            watch_requests: true,
            keep_automations: true,
            speak_narration: true,
            narration_voice: String::new(),
            change_snapshots: true,
            walk_rich_blocks: false,
            files_show_ignored: false,
            files_show_hidden: false,
            files_wrap: false,
            files_preview: true,
            dev_rewind: false,
            tips: true,
            check_updates: true,
            dictation: false,
            dictation_max_secs: DICTATION_MAX_DEFAULT,
            sounds: true,
            notifications: true,
            alert_kinds: Default::default(),
        }
    }
}

/// The exact variable names among `names`, trimmed and without repeats, in order: a name has letters, digits and `_`, and is not `HOME` or one of omp's
/// own (`PI_*`, `OMP_*`), which the generator decides itself. At most 64.
pub fn clean_env_names<'a>(names: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for name in names.into_iter().map(str::trim) {
        if is_env_name(name) && !is_reserved(name) && !out.iter().any(|have| have == name) && out.len() < 64 {
            out.push(name.to_owned());
        }
    }
    out
}

/// What the Settings page's field holds for `explain_env`: the names, separated by commas.
pub fn env_names_text(names: &[String]) -> String {
    names.join(", ")
}

/// The names a person typed in that field: separated by commas or spaces; anything that is not an exact name is left out.
pub fn env_names_from_text(text: &str) -> Vec<String> {
    clean_env_names(text.split([',', ' ', '\t', ';']).filter(|part| !part.is_empty()))
}

impl Settings {
    /// Values a hand edit can get wrong, put back in range.
    pub fn clamped(mut self) -> Self {
        self.font_size = if self.font_size.is_finite() { self.font_size.clamp(MIN_FONT, MAX_FONT) } else { DEFAULT_FONT };
        self.zoom = if self.zoom.is_finite() { self.zoom.clamp(MIN_ZOOM, MAX_ZOOM) } else { 1.0 };
        self.terminal_padding = self.terminal_padding.map(|p| { if p.is_finite() { p.clamp(0.0, 64.0) } else { 0.0
            } });
        self.terminal_opacity = if self.terminal_opacity.is_finite() { self.terminal_opacity.clamp(0.0, 1.0) } else { 1.0 };
        self.minimum_contrast = if self.minimum_contrast.is_finite() { self.minimum_contrast.clamp(1.0, 21.0) } else { 1.0 };
        self.color_theme = rundr_ui::theme::known(&self.color_theme).to_owned();
        self.accent = rundr_ui::theme::accent_normalized(&self.accent);
        self.code_font = code_font::normalized(&self.code_font);
        self.explain_model = self.explain_model.trim().chars().take(100).collect();
        self.narration_voice = self.narration_voice.trim().chars().take(200).collect();
        self.explain_env = clean_env_names(self.explain_env.iter().map(String::as_str));
        // The person's own kind rules: a rule with no glob names nothing, and a hand edit that lists hundreds is cut at what a person writes.
        self.change_kinds.retain(|rule| !rule.glob.trim().is_empty());
        self.change_kinds.truncate(MAX_KIND_RULES);
        self.explain_instructions = rundr_explain::instructions::sanitize(&self.explain_instructions);
        self.open_in = self.open_in.trim().to_lowercase().chars().take(40).collect();
        if self.open_in.is_empty() {
            self.open_in = OPEN_IN_AUTO.to_owned();
        }
        self.open_in_custom = self.open_in_custom.trim().chars().take(500).collect();
        self.dictation_max_secs = self.dictation_max_secs.clamp(DICTATION_MAX_MIN, DICTATION_MAX_MAX);
        self
    }

    pub fn parse(text: &str) -> Result<Settings, String> {
        serde_json::from_str::<Settings>(text).map(Settings::clamped).map_err(|e| e.to_string())
    }

    /// Reads the file; a missing one is the defaults, a broken one says what's wrong.
    pub fn load(path: &Path) -> Result<Settings, String> {
        match std::fs::read_to_string(path) {
            Ok(text) => Settings::parse(&text),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Settings::default()),
            Err(e) => Err(e.to_string()),
        }
    }

    pub fn text(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default() + "\n"
    }
}

/// Writes through a temporary file and a rename, so a reader never sees half a file.
pub fn write_atomic(path: &Path, text: &str) -> bool {
    // A scene is a fixture: it never writes a person's files.
    if FIXTURE.load(std::sync::atomic::Ordering::Relaxed) {
        return true;
    }
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, text).is_ok() && std::fs::rename(&tmp, path).is_ok()
}

pub fn mtime(path: &Path) -> Option<std::time::SystemTime> {
    std::fs::metadata(path).ok()?.modified().ok()
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_file_that_does_not_read_is_set_aside_not_overwritten() {
        let dir = rundr_testkit::tmp::Tmp::new("broken");
        super::set_test_home(dir.to_path_buf());
        std::fs::write(dir.join("agents.json"), "{ not json").unwrap();
        assert!(super::load_json::<serde_json::Value>("agents.json").is_none());
        assert_eq!(std::fs::read_to_string(dir.join("agents.json.broken")).unwrap(), "{ not json", "kept for the person to look at");
        assert!(!dir.join("agents.json").exists());
    }

    use super::*;

    /// Reduce motion: the setting and the system's preference make the one answer. System follows it, On and Off do not.
    #[test]
    fn reduce_motion_resolves_from_the_setting_and_the_system() {
        for (setting, system, want) in [
            (ReduceMotion::System, false, false),
            (ReduceMotion::System, true, true),
            (ReduceMotion::On, false, true),
            (ReduceMotion::On, true, true),
            (ReduceMotion::Off, false, false),
            (ReduceMotion::Off, true, false),
        ] {
            assert_eq!(setting.resolve(system), want, "{setting:?} with the system {system}");
        }
        assert_eq!(Settings::default().reduce_motion, ReduceMotion::System);
        for (text, want) in [("system", ReduceMotion::System), ("on", ReduceMotion::On), ("off", ReduceMotion::Off)] {
            assert_eq!(Settings::parse(&format!(r#"{{"reduce_motion": "{text}"}}"#)).unwrap().reduce_motion, want);
        }
    }

    #[test]
    fn missing_fields_take_defaults_and_wild_values_are_clamped() {
        let s = Settings::parse(r#"{"font_size": 400, "terminal_opacity": 3, "terminal_padding": [-4, 900], "minimum_contrast": 0}"#).unwrap();
        assert_eq!(s.font_size, MAX_FONT);
        assert_eq!(Settings::parse(r#"{"zoom": 9}"#).unwrap().zoom, MAX_ZOOM);
        assert_eq!(Settings::parse(r#"{"zoom": 0}"#).unwrap().zoom, MIN_ZOOM);
        assert_eq!(s.terminal_opacity, 1.0);
        assert_eq!(s.terminal_padding, [0.0, 64.0]);
        assert_eq!(s.minimum_contrast, 1.0);
        assert_eq!(s.theme, Theme::System);
        assert!(s.sounds && s.notifications);
        assert_eq!(Settings::parse("{}").unwrap(), Settings::default());
    }

    /// Pierre's colours are the default, for a file with no `code_colors` too; `"theme"` is the theme's own.
    #[test]
    fn code_colors_default_to_pierre_and_read_theme() {
        assert_eq!(Settings::default().code_colors, CodeColors::Pierre);
        assert_eq!(Settings::parse("{}").unwrap().code_colors, CodeColors::Pierre);
        assert_eq!(Settings::parse(r#"{"font_size": 15}"#).unwrap().code_colors, CodeColors::Pierre);
        assert_eq!(Settings::parse(r#"{"code_colors": "theme"}"#).unwrap().code_colors, CodeColors::Theme);
        assert_eq!(Settings::parse(r#"{"code_colors": "pierre"}"#).unwrap().code_colors, CodeColors::Pierre);
    }

    #[test]
    fn a_settings_file_from_before_terminal_colours_follows_the_app_theme() {
        let s = Settings::parse(r#"{"font_size": 15}"#).unwrap();
        assert_eq!(s.terminal_colors, "", "absent is the colours of the app's theme");
        assert_eq!(Settings::parse(r#"{"terminal_colors": "Solarized Dark"}"#).unwrap().terminal_colors, "Solarized Dark");
    }

    #[test]
    fn a_settings_file_from_before_the_lead_was_removed_still_loads() {
        let s = Settings::parse(r#"{"font_size": 15, "lead": {"agent": "omp", "merge_when_ready": true, "poll_seconds": 30}}"#).unwrap();
        assert_eq!(s.font_size, 15.0);
        assert_eq!(Settings { font_size: 15.0, ..Default::default() }, s);
        assert!(!s.text().contains("lead"), "the key is not written back");
    }

    #[test]
    fn the_smoothing_setting_reads_auto_on_and_off_and_nothing_else() {
        assert_eq!(Settings::default().terminal_smoothing, TextSmoothing::Auto);
        for (text, want) in [("auto", TextSmoothing::Auto), ("on", TextSmoothing::On), ("off", TextSmoothing::Off)] {
            assert_eq!(Settings::parse(&format!(r#"{{"terminal_smoothing": "{text}"}}"#)).unwrap().terminal_smoothing, want);
            assert_eq!(TextSmoothing::parse(text), Some(want));
        }
        assert!(Settings::parse(r#"{"terminal_smoothing": "heavy"}"#).is_err());
        assert_eq!(TextSmoothing::parse("heavy"), None);
        let s = Settings { terminal_smoothing: TextSmoothing::Off, ..Default::default() };
        assert!(s.text().contains(r#""terminal_smoothing": "off""#), "written where a person looks for it");
        assert_eq!(Settings::parse(&s.text()).unwrap(), s);
    }

    #[test]
    fn the_diff_options_are_written_where_a_person_looks_for_them_and_wrapping_is_on_unless_a_file_says_off() {
        let d = Settings::default();
        assert!(!d.change_hide_whitespace && d.change_wrap_lines);
        let on = Settings::parse(r#"{"change_hide_whitespace": true, "change_wrap_lines": false}"#).unwrap();
        assert!(on.change_hide_whitespace && !on.change_wrap_lines);
        for (hide, wrap) in [(true, false), (false, true)] {
            let s = Settings { change_hide_whitespace: hide, change_wrap_lines: wrap, ..Default::default() };
            let text = s.text();
            assert!(text.contains(&format!(r#""change_hide_whitespace": {hide}"#)) && text.contains(&format!(r#""change_wrap_lines": {wrap}"#)), "{text}");
            assert_eq!(Settings::parse(&text).unwrap(), s);
        }
        assert!(Settings::parse(r#"{"change_wrap_lines": "yes"}"#).is_err());
    }

    /// The migration note: a settings file written while there were two Changes views still loads. `changes_ui`, `change_style` and the old view's `change_wrap` are
    /// ignored (whatever they hold, even a value that no longer exists); `change_next_wrap`, the one view's switch, is read as `change_wrap_lines`.
    #[test]
    fn a_settings_file_from_the_two_view_days_loads_and_keeps_the_wrapping_it_chose() {
        let old = r#"{ "changes_ui": "next", "change_style": "classic", "change_wrap": true, "change_next_wrap": false, "change_hide_tests": true }"#;
        let s = Settings::parse(old).expect("an old file loads");
        assert!(!s.change_wrap_lines, "the one view's wrap switch kept its value");
        assert!(s.change_hide_tests, "the other options are as they were");
        let classic_only = Settings::parse(r#"{ "changes_ui": "classic", "change_style": "stripes", "change_wrap": true }"#).unwrap();
        assert!(classic_only.change_wrap_lines, "the removed settings change nothing, whatever they hold");
        let written = s.text();
        assert!(!written.contains("changes_ui") && !written.contains("change_style") && !written.contains("change_next_wrap"), "{written}");
        assert_eq!(Settings::parse(&written).unwrap(), s);
    }

    #[test]
    fn the_change_layout_is_unified_unless_a_file_says_split_and_is_written_where_a_person_looks_for_it() {
        assert_eq!(Settings::default().change_layout, ChangeLayout::Unified);
        assert_eq!(Settings::parse("{}").unwrap().change_layout, ChangeLayout::Unified, "a file from before the setting existed");
        for (layout, word) in [(ChangeLayout::Unified, "unified"), (ChangeLayout::Split, "split")] {
            assert_eq!(Settings::parse(&format!(r#"{{"change_layout": "{word}"}}"#)).unwrap().change_layout, layout);
            let s = Settings { change_layout: layout, ..Default::default() };
            assert!(s.text().contains(&format!(r#""change_layout": "{word}""#)), "{}", s.text());
            assert_eq!(Settings::parse(&s.text()).unwrap(), s);
        }
        assert!(Settings::parse(r#"{"change_layout": "columns"}"#).is_err());
        assert_eq!(ChangeLayout::ALL.map(ChangeLayout::label), ["Unified", "Split"]);
    }

    #[test]
    fn the_walkthrough_cli_is_auto_unless_a_file_says_claude_or_omp_and_the_model_is_empty_and_both_round_trip() {
        let d = Settings::default();
        assert_eq!((d.explain_cli, d.explain_model.as_str()), (ExplainCli::Auto, ""));
        let old = Settings::parse(r#"{"font_size": 15}"#).unwrap();
        assert_eq!((old.explain_cli, old.explain_model.as_str()), (ExplainCli::Auto, ""), "a file from before the settings existed");
        for (text, want) in [("auto", ExplainCli::Auto), ("claude", ExplainCli::Claude), ("omp", ExplainCli::Omp)] {
            let s = Settings::parse(&format!(r#"{{"explain_cli": "{text}", "explain_model": "  anthropic/claude-sonnet-5-5 "}}"#)).unwrap();
            assert_eq!((s.explain_cli, s.explain_model.as_str()), (want, "anthropic/claude-sonnet-5-5"), "a hand edit is trimmed");
            let s = Settings { explain_cli: want, explain_model: "anthropic/claude-sonnet-5-5".into(), ..Default::default() };
            assert!(s.text().contains(&format!(r#""explain_cli": "{text}""#)) && s.text().contains(r#""explain_model": "anthropic/claude-sonnet-5-5""#), "written where a person looks for it");
            assert_eq!(Settings::parse(&s.text()).unwrap(), s);
        }
        assert!(Settings::parse(r#"{"explain_cli": "gemini"}"#).is_err());
        assert_eq!(Settings::parse(&format!(r#"{{"explain_model": "{}"}}"#, "m".repeat(300))).unwrap().explain_model.len(), 100);
        use rundr_explain::generator::CliChoice;
        assert_eq!([ExplainCli::Auto, ExplainCli::Omp, ExplainCli::Claude].map(ExplainCli::choice), [CliChoice::Auto, CliChoice::Omp, CliChoice::Claude]);
    }

    #[test]
    fn the_model_chooser_writes_the_two_keys_that_were_already_there_and_reads_every_old_file_back_as_a_pick() {
        let mut s = Settings::default();
        s.pick_omp(" anthropic/claude-sonnet-5-5 ");
        assert_eq!((s.explain_cli, s.explain_model.as_str(), s.model_pick()), (ExplainCli::Omp, "anthropic/claude-sonnet-5-5", ModelPick::Omp(Some("anthropic".into()))));
        let text = s.text();
        assert!(text.contains(r#""explain_cli": "omp""#) && text.contains(r#""explain_model": "anthropic/claude-sonnet-5-5""#), "{text}");
        assert_eq!(Settings::parse(&text).unwrap(), s);
        s.pick_claude(" sonnet ");
        assert_eq!((s.explain_cli, s.explain_model.as_str(), s.model_pick(), s.claude_alias()), (ExplainCli::Claude, "sonnet", ModelPick::Claude, "sonnet"));
        assert_eq!(Settings::parse(&s.text()).unwrap(), s);
        s.pick_claude("");
        assert!(s.text().contains(r#""explain_cli": "claude""#) && s.text().contains(r#""explain_model": """#));
        s.pick_omp("openrouter/anthropic/claude-x");
        assert_eq!(s.model_pick(), ModelPick::Omp(Some("openrouter".into())), "a gateway's model has its provider first");
        assert_eq!(s.claude_alias(), "", "an omp model is no Claude alias");
        s.pick_auto();
        assert!(s.text().contains(r#""explain_cli": "auto""#) && s.text().contains(r#""explain_model": """#), "{}", s.text());
        assert_eq!(s.model_pick(), ModelPick::Auto);
        // Files from before the chooser mean the same as they did.
        for (file, want) in [
            (r#"{"explain_cli": "omp", "explain_model": "openrouter/anthropic/claude-x"}"#, ModelPick::Omp(Some("openrouter".into()))),
            (r#"{"explain_cli": "omp"}"#, ModelPick::Omp(None)),
            (r#"{"explain_cli": "claude", "explain_model": "opus"}"#, ModelPick::Claude),
            (r#"{"explain_cli": "auto", "explain_model": "anthropic/claude-x"}"#, ModelPick::Auto),
            (r#"{"font_size": 15}"#, ModelPick::Auto),
        ] {
            assert_eq!(Settings::parse(file).unwrap().model_pick(), want, "{file}");
        }
    }

    #[test]
    fn merge_requests_are_watched_unless_a_file_says_false_and_it_round_trips() {
        assert!(Settings::default().watch_requests);
        assert!(Settings::parse(r#"{"font_size": 15}"#).unwrap().watch_requests, "a file from before the setting existed");
        let off = Settings::parse(r#"{"watch_requests": false}"#).unwrap();
        assert!(!off.watch_requests);
        assert!(off.text().contains(r#""watch_requests": false"#), "written where a person looks for it");
        assert_eq!(Settings::parse(&off.text()).unwrap(), off);
        assert!(Settings::parse(r#"{"watch_requests": "no"}"#).is_err());
    }

    #[test]
    fn a_file_that_still_has_the_key_of_the_removed_send_review_setting_loads_and_drops_it() {
        let old = Settings::parse(r#"{"font_size": 15, "allow_posting": true}"#).unwrap();
        assert_eq!(old.font_size, 15.0);
        assert!(!old.text().contains("allow_posting"), "not written back");
    }

    #[test]
    fn the_automation_engine_is_kept_running_when_the_window_closes_unless_a_file_says_false() {
        assert!(Settings::default().keep_automations);
        assert!(Settings::parse(r#"{"font_size": 15}"#).unwrap().keep_automations, "a file from before the setting existed");
        let off = Settings::parse(r#"{"keep_automations": false}"#).unwrap();
        assert!(!off.keep_automations);
        assert_eq!(Settings::parse(&off.text()).unwrap(), off);
    }

    #[test]
    fn narration_is_spoken_in_the_default_voice_unless_a_file_says_otherwise_and_both_keys_round_trip() {
        let d = Settings::default();
        assert!(d.speak_narration && d.narration_voice.is_empty());
        let old = Settings::parse(r#"{"font_size": 15}"#).unwrap();
        assert!(old.speak_narration && old.narration_voice.is_empty(), "a file from before the settings existed");
        let s = Settings::parse(r#"{"speak_narration": false, "narration_voice": "  com.apple.voice.compact.en-US.Samantha "}"#).unwrap();
        assert!(!s.speak_narration);
        assert_eq!(s.narration_voice, "com.apple.voice.compact.en-US.Samantha", "a hand edit is trimmed");
        assert!(s.text().contains(r#""speak_narration": false"#) && s.text().contains(r#""narration_voice": "com.apple.voice.compact.en-US.Samantha""#), "written where a person looks for it");
        assert_eq!(Settings::parse(&s.text()).unwrap(), s);
        assert!(Settings::parse(r#"{"speak_narration": "no"}"#).is_err());
    }

    #[test]
    fn a_broken_file_says_why_and_a_missing_one_is_the_defaults() {
        assert!(Settings::parse(r#"{"theme": "purple"}"#).is_err());
        assert!(Settings::parse("{").is_err());
        assert_eq!(Settings::load(Path::new("/nonexistent/rundr/settings.json")).unwrap(), Settings::default());
    }

    #[test]
    fn settings_round_trip_through_their_text_and_the_file() {
        let tmp = rundr_testkit::tmp::Tmp::new("settings");
        let path = tmp.join("rundr").join("settings.json");
        let s = Settings { font: "Menlo".into(), font_size: 15.0, theme: Theme::Dark, terminal_opacity: 0.9, ..Default::default() };
        assert!(write_atomic(&path, &s.text()));
        assert_eq!(Settings::load(&path).unwrap(), s);
    }

}
