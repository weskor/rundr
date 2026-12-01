//! The Settings window: a window of its own, with its own state, editing `settings.json`.
//! Every change is written at once and the main window reloads it live (it also watches
//! the file, so editing by hand works the same way).

use crate::settings::{self, ChangeStyle, DEFAULT_FONT, MAX_FONT, MAX_ZOOM, MIN_FONT, MIN_ZOOM, Settings, TextSmoothing, Theme};
use crate::settings_models::Offer;
use crate::state::Rundr;
use rune::{AppHandle, Cx, El, KeyEvent, ScrollSpec, TextEdit, Tx, WindowHandle, col, el, row, text};
use rune_kit::{ComboboxState, ControlSize, IconButton, IconButtonVariant, Kit, SegmentedControl, Switch, TextInput};
use rune_theme_opencode::icons as ic;
use std::sync::OnceLock;

/// The main window, for nudging it after a change.
pub static MAIN: OnceLock<AppHandle<Rundr>> = OnceLock::new();

/// What the main window keeps of this window: to open it, and to show it the current settings.
pub struct Link {
    pub handle: AppHandle<SettingsUi>,
    pub window: WindowHandle,
}

impl Link {
    /// Shows the window, with what omp and claude offer read again, scrolled to `section` (a key of the window: `settings_models::SECTION`).
    pub fn open_at(&self, section: Option<&str>) {
        let section = section.map(str::to_owned);
        self.handle.update(move |s: &mut SettingsUi, tx: &mut Tx| {
            s.load();
            s.voices = crate::speech::voices();
            s.voice_language = crate::speech::narration_language(&crate::speech::system_language());
            s.begin_offer();
            if let Some(section) = section {
                tx.scroll_center(section);
            }
        });
        self.window.open();
    }
}

pub struct SettingsUi {
    pub settings: Settings,
    /// What's wrong with the file on disk, if a hand edit broke it.
    pub error: Option<String>,
    pub font: TextEdit,
    /// Claude Code's model alias (`explain_model` while Claude Code is what makes walkthroughs).
    pub alias: TextEdit,
    /// The names of `explain_env`, as typed: separated by commas.
    pub env_input: TextEdit,
    /// The text of `explain_instructions`, as typed (`settings_instructions`).
    pub instructions: TextEdit,
    /// What omp and claude offer, read off the UI thread each time the window opens (`settings_models`).
    pub offer: Offer,
    pub(crate) offer_id: u64,
    /// This window's own handle, for the worker that reads the offer to answer on.
    pub me: Option<AppHandle<SettingsUi>>,
    pub provider_box: ComboboxState,
    pub model_box: ComboboxState,
    /// The voices installed on this computer, read each time the window opens (`settings_voice`).
    pub voices: Vec<crate::speech::Voice>,
    /// The language the narration is spoken in, read with the voices (`speech::narration_language`).
    pub voice_language: String,
    pub voice_box: ComboboxState,
}

pub fn init() -> SettingsUi {
    let mut s = SettingsUi {
        settings: Settings::default(),
        error: None,
        font: TextEdit::new(""),
        alias: TextEdit::new(""),
        env_input: TextEdit::new(""),
        instructions: TextEdit::new(""),
        offer: Offer::NotAsked,
        offer_id: 0,
        me: None,
        provider_box: ComboboxState::default(),
        model_box: ComboboxState::default(),
        voices: Vec::new(),
        voice_language: String::new(),
        voice_box: ComboboxState::default(),
    };
    s.load();
    s.voices = crate::speech::voices();
    s.voice_language = crate::speech::narration_language(&crate::speech::system_language());
    s
}

impl SettingsUi {
    pub fn load(&mut self) {
        match Settings::load(&settings::file("settings.json")) {
            Ok(s) => {
                self.error = None;
                if s.font != self.settings.font || self.font.text.is_empty() {
                    self.font = TextEdit::new(s.font.clone());
                }
                if s.explain_model != self.settings.explain_model || self.alias.text.is_empty() {
                    self.alias = TextEdit::new(s.claude_alias().to_owned());
                }
                if s.explain_env != self.settings.explain_env || self.env_input.text.is_empty() {
                    self.env_input = TextEdit::new(settings::env_names_text(&s.explain_env));
                }
                if s.explain_instructions != self.settings.explain_instructions || self.instructions.text.is_empty() {
                    self.instructions = TextEdit::new(s.explain_instructions.clone());
                }
                self.settings = s;
            }
            Err(e) => self.error = Some(e),
        }
    }

    /// Writes the change, unless the file on disk is broken (then it is left for its owner).
    pub(crate) fn apply(&mut self) {
        self.settings = self.settings.clone().clamped();
        if self.error.is_some() {
            return;
        }
        if !settings::write_atomic(&settings::file("settings.json"), &self.settings.text()) {
            self.error = Some("cannot write settings.json".into());
            return;
        }
        if let Some(main) = MAIN.get() {
            main.update(move |s: &mut Rundr, _tx: &mut Tx| s.reload_settings());
        }
    }
}

fn stepper(k: &Kit, key: &'static str, label: &str, value: String, set: fn(&mut Settings, f32, bool), reset: fn() -> f32) -> El {
    let c = &k.c;
    let button = |icon: &'static rune::Icon, name: String, up: bool| {
        let button = IconButton::new(icon)
            .control_size(ControlSize::Regular)
            .variant(IconButtonVariant::GhostMuted)
            .label(name.clone())
            .on_press(move |s: &mut SettingsUi| {
                set(&mut s.settings, if up { 1.0 } else { -1.0 }, false);
                s.apply();
            })
            .build(k)
            .key(format!("{key}-{}", if up { "up" } else { "down" }));
        crate::views::tip(button, &name)
    };
    row()
        .key(key)
        .w_full()
        .py(6.0)
        .center_y()
        .justify_between()
        .child(text(label.to_owned()).font(k.ty.ui).color(c.text_base))
        .child(
            row()
                .gap(4.0)
                .center_y()
                .child(button(&ic::MINUS, format!("Decrease {label}"), false))
                .child(text(value).key(format!("{key}-value")).font(k.ty.ui).color(c.text_muted).w(48.0))
                .child(button(&ic::PLUS, format!("Increase {label}"), true))
                .child(
                    rune_kit::Button::new("Reset")
                        .variant(rune_kit::ButtonVariant::Ghost)
                        .on_press(move |s: &mut SettingsUi| {
                            set(&mut s.settings, reset(), true);
                            s.apply();
                        })
                        .build(k)
                        .key(format!("{key}-reset")),
                ),
        )
}

fn section(k: &Kit, title: &str) -> El {
    text(title.to_owned()).font(k.ty.small_medium).color(k.c.text_faint).pt(10.0)
}

fn toggle(k: &Kit, key: &'static str, label: &str, detail: &str, on: bool, flip: fn(&mut Settings)) -> El {
    row()
        .key(key)
        .w_full()
        .py(8.0)
        .center_y()
        .justify_between()
        .gap(16.0)
        .child(
            col()
                .gap(2.0)
                .min_w(0.0)
                .shrink()
                .child(text(label.to_owned()).font(k.ty.ui).color(k.c.text_base))
                .child(text(detail.to_owned()).font(k.ty.small).color(k.c.text_muted).wrap()),
        )
        .child(
            Switch::new(on)
                .label(label.to_owned())
                .hide_label()
                .on_toggle(move |s: &mut SettingsUi| {
                    flip(&mut s.settings);
                    s.apply();
                })
                .build(k),
        )
}

pub fn view(s: &SettingsUi, cx: &mut Cx<SettingsUi>) -> El {
    let dark = s.settings.theme.dark(cx.system_dark());
    let k = rune_theme_opencode::kit(dark);
    let c = &k.c;
    let st = &s.settings;
    let themes = ["System", "Light", "Dark"];
    let selected = match st.theme {
        Theme::System => 0,
        Theme::Light => 1,
        Theme::Dark => 2,
    };
    let appearance = row()
        .key("theme")
        .w_full()
        .py(6.0)
        .center_y()
        .justify_between()
        .child(text("Theme").font(k.ty.ui).color(c.text_base))
        .child(
            SegmentedControl::new(&themes, Some(selected))
                .label("Theme")
                .on_pick(|s: &mut SettingsUi, i: usize, _tx: &mut Tx| {
                    s.settings.theme = [Theme::System, Theme::Light, Theme::Dark][i.min(2)];
                    s.apply();
                })
                .build(k),
        );
    let styles = ChangeStyle::ALL.map(ChangeStyle::label);
    let change_style = row()
        .key("change-style")
        .w_full()
        .py(6.0)
        .gap(16.0)
        .center_y()
        .justify_between()
        .child(
            col()
                .key("change-style-words")
                .gap(2.0)
                .min_w(0.0)
                .shrink()
                .child(text("Added and removed lines").font(k.ty.ui).color(c.text_base))
                .child(text("How Changes marks them; changed words stay marked").font(k.ty.small).color(c.text_muted).wrap()),
        )
        .child(
            SegmentedControl::new(&styles, ChangeStyle::ALL.iter().position(|m| *m == st.change_style))
                .label("Diff style")
                .on_pick(|s: &mut SettingsUi, i: usize, _tx: &mut Tx| {
                    s.settings.change_style = ChangeStyle::ALL[i.min(2)];
                    s.apply();
                })
                .build(k),
        );
    // Which Changes view the app draws: Classic as it has been, or the Next preview. Newly opened Changes tabs draw as it says and the ones open follow it at
    // once (the main window reloads the file); `RUNDR_CHANGES_UI` in the environment of a launch wins over it, and the row says so.
    let uis = ["Classic", "Next (preview)"];
    let pinned = std::env::var("RUNDR_CHANGES_UI").ok().and_then(|v| settings::ChangesUi::parse(&v));
    let ui_words = match pinned {
        Some(_) => "Set by RUNDR_CHANGES_UI for this launch, which wins over this".to_owned(),
        None => "Next is OpenCode's design for Review: its header, tree and diff".to_owned(),
    };
    let changes_ui = row()
        .key("changes-ui")
        .w_full()
        .py(6.0)
        .gap(16.0)
        .center_y()
        .justify_between()
        .child(
            col()
                .key("changes-ui-words")
                .gap(2.0)
                .min_w(0.0)
                .shrink()
                .child(text("Changes view").font(k.ty.ui).color(c.text_base))
                .child(text(ui_words).font(k.ty.small).color(c.text_muted).wrap().key("changes-ui-detail")),
        )
        .child(
            SegmentedControl::new(&uis, Some(if st.changes_ui == settings::ChangesUi::Next { 1 } else { 0 }))
                .label("Changes view")
                .on_pick(|s: &mut SettingsUi, i: usize, _tx: &mut Tx| {
                    s.settings.changes_ui = if i == 1 { settings::ChangesUi::Next } else { settings::ChangesUi::Classic };
                    s.apply();
                })
                .build(k),
        );
    let smoothings = ["Auto", "On", "Off"];
    let smoothing = row()
        .key("smoothing")
        .w_full()
        .py(6.0)
        .center_y()
        .justify_between()
        .child(text("Text smoothing").font(k.ty.ui).color(c.text_base))
        .child(
            SegmentedControl::new(&smoothings, TextSmoothing::ALL.iter().position(|m| *m == st.terminal_smoothing))
                .label("Terminal text smoothing")
                .on_pick(|s: &mut SettingsUi, i: usize, _tx: &mut Tx| {
                    s.settings.terminal_smoothing = TextSmoothing::ALL[i.min(2)];
                    s.apply();
                })
                .build(k),
        );
    let font = row()
        .key("font")
        .w_full()
        .py(6.0)
        .center_y()
        .justify_between()
        .child(text("Font").font(k.ty.ui).color(c.text_base))
        .child(
            TextInput::new(&s.font)
                .placeholder("system monospace")
                .label("Terminal font family")
                .width(Some(240.0))
                .on_edit(|s: &mut SettingsUi| &mut s.font)
                .on_key(|_: &mut SettingsUi, _: &KeyEvent, _: &mut Tx| false)
                .on_change(|s: &mut SettingsUi, _tx: &mut Tx| {
                    s.settings.font = s.font.text.trim().to_owned();
                    s.apply();
                })
                .build(k)
                .key("font-input"),
        );
    let mut layer: Vec<El> = Vec::new();
    let mut body = col()
        .key("settings-body")
        .w_full()
        .padding(24.0)
        .gap(2.0)
        .child(text("Settings").font(k.ty.body_medium).color(c.text_base))
        .child(section(k, "Look"))
        .child(appearance)
        .child(stepper(
            k,
            "zoom",
            "Zoom",
            format!("{:.0}%", st.zoom * 100.0),
            |s, d, reset| { s.zoom = if reset { 1.0 } else { settings::next_zoom(s.zoom, d as i32).clamp(MIN_ZOOM, MAX_ZOOM)
                } },
            || 1.0,
        ))
        .child(section(k, "Terminal"))
        .child(font)
        .child(stepper(
            k,
            "font-size",
            "Font size",
            format!("{:.0}", st.font_size),
            |s, d, reset| { s.font_size = if reset { d } else { (s.font_size + d).clamp(MIN_FONT, MAX_FONT)
                } },
            || DEFAULT_FONT,
        ))
        .child(stepper(
            k,
            "padding-x",
            "Padding left and right",
            format!("{:.0}", st.terminal_padding[0]),
            |s, d, reset| s.terminal_padding[0] = if reset { Settings::default().terminal_padding[0] } else { (s.terminal_padding[0] + d * 2.0).clamp(0.0, 64.0) },
            || 0.0,
        ))
        .child(stepper(
            k,
            "padding-y",
            "Padding top and bottom",
            format!("{:.0}", st.terminal_padding[1]),
            |s, d, reset| s.terminal_padding[1] = if reset { Settings::default().terminal_padding[1] } else { (s.terminal_padding[1] + d * 2.0).clamp(0.0, 64.0) },
            || 0.0,
        ))
        .child(stepper(
            k,
            "opacity",
            "Background opacity",
            format!("{:.0}%", st.terminal_opacity * 100.0),
            |s, d, reset| { s.terminal_opacity = if reset { 1.0 } else { (s.terminal_opacity + d * 0.05).clamp(0.0, 1.0)
                } },
            || 1.0,
        ))
        .child(stepper(
            k,
            "contrast",
            "Minimum contrast",
            if st.minimum_contrast <= 1.0 { "off".to_owned() } else { format!("{:.1}", st.minimum_contrast) },
            |s, d, reset| { s.minimum_contrast = if reset { 1.0 } else { (s.minimum_contrast + d * 0.5).clamp(1.0, 21.0)
                } },
            || 1.0,
        ))
        .child(smoothing)
        .child(section(k, "Changes"))
        .child(changes_ui)
        .child(change_style)
        .child(section(k, "Requests (GitLab merge requests, GitHub pull requests)"))
        .child(toggle(k, "watch-requests", "Watch requests", "Show a space's open request under it", st.watch_requests, |s| s.watch_requests = !s.watch_requests))
        .child(toggle(
            k,
            "allow-posting",
            "Allow sending reviews to GitLab",
            "With this on, \"Send review\" posts your notes as comments on the request under your account. Nothing is ever sent without the preview and its confirm button, and rundr never approves, merges, replies or resolves.",
            st.allow_posting,
            |s| s.allow_posting = !s.allow_posting,
        ))
        .child(section(k, "Walkthrough model").key(crate::settings_models::SECTION))
        .children(s.model_rows(k, dark, &mut layer))
        .child(section(k, "Walkthrough instructions").key(crate::settings_instructions::SECTION))
        .children(s.instruction_rows(k))
        .children(crate::speech::supported().then(|| section(k, "Narration")))
        .children(crate::speech::supported().then(|| toggle(k, "speak-narration", "Speak narration", "Read a walkthrough's narration aloud with the system voice, the lit word following it; the mute button in the player does the same", st.speak_narration, |s| s.speak_narration = !s.speak_narration)))
        .children(s.voice_rows(k, &mut layer))
        .child(section(k, "Alerts"))
        .child(toggle(k, "sounds", "Sounds", "A sound when an agent needs you or finishes unseen", st.sounds, |s| s.sounds = !s.sounds))
        .child(toggle(k, "notifications", "Notifications", "A system notification for the same", st.notifications, |s| s.notifications = !s.notifications,));
    body = body.child(
        text(format!("Saved in {}", settings::file("settings.json").display())).font(k.ty.small).color(c.text_faint).wrap().pt(12.0),
    );
    if let Some(e) = &s.error {
        body = body.child(text(format!("settings.json has a problem and isn't changed from here: {e}")).key("settings-error").font(k.ty.small).color(crate::theme::status(dark).blocked).wrap());
    }
    crate::views::tooltips(cx, k);
    let base = col().key("settings").w_full().h_full().fill(c.bg_base).hover_motion_within(rune::Anim::INSTANT, rune::Anim::INSTANT).child(el().w_full().h(12.0).window_drag()).child(col().key("settings-scroll").w_full().grow(1.0).min_h(0.0).scroll(ScrollSpec { stick_bottom: false }).child(body));
    rune_kit::root(base, layer)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::{Env, Runtime};

    /// The Settings window drawn in process, over a folder of its own for settings.json.
    fn window(name: &str) -> (Runtime<SettingsUi>, crate::tmp::Tmp) {
        window_sized(name, (560.0, 760.0))
    }

    fn window_sized(name: &str, size: (f32, f32)) -> (Runtime<SettingsUi>, crate::tmp::Tmp) {
        let home = crate::tmp::Tmp::new(&format!("settings-{name}"));
        settings::TEST_HOME.with(|h| *h.borrow_mut() = Some(home.to_path_buf()));
        let text = rune::text::TextSystem::new(rune_theme_opencode::FONTS, rune_theme_opencode::FAMILIES);
        let mut rt = Runtime::with_text(init(), view, size, Env::new(true, 1.0), text);
        for _ in 0..4 {
            rt.frame(1.0 / 60.0);
        }
        (rt, home)
    }

    /// The first element with `key` inside the change style's row (the other controls have segments of the same names).
    fn rect_of(rt: &Runtime<SettingsUi>, key: &str) -> [f32; 4] {
        let inside = |path: &str| key == "change-style" || key == "change-style-words" || path.contains("/change-style/");
        rt.elements().iter().find(|e| e.key.as_deref() == Some(key) && inside(&e.path)).unwrap_or_else(|| panic!("no element {key:?}")).rect
    }

    #[test]
    fn the_change_style_is_a_segmented_control_of_three_that_fits_its_row_and_shows_the_current_style() {
        let (rt, _home) = window("fits");
        let row = rect_of(&rt, "change-style");
        let group = rt.elements().iter().find(|e| e.role == "radiogroup" && e.path.contains("/change-style/")).expect("the segmented control").rect;
        assert!(group[0] + group[2] <= row[0] + row[2] + 0.5, "the control ends inside its row: {group:?} in {row:?}");
        let words = rect_of(&rt, "change-style-words");
        assert!(words[0] + words[2] <= group[0], "and the words before it never run under it: {words:?} {group:?}");
        let labels: Vec<String> = rt.elements().iter().filter(|e| e.role == "text" && e.path.contains("/change-style/") && e.path.contains("/segment")).filter_map(|e| e.text.clone()).collect();
        assert_eq!(labels, ["Fill", "Bars", "Classic"]);
        // The indicator is under the first segment, which is the default style.
        let (indicator, first) = (rect_of(&rt, "indicator"), rect_of(&rt, "segment0"));
        assert!(indicator.iter().zip(first).all(|(a, b)| (a - b).abs() < 0.5 || a.is_nan()), "{indicator:?} {first:?}");
    }

    #[test]
    fn pressing_a_segment_sets_the_change_style_and_writes_it_to_settings_json_where_the_rows_read_it() {
        let (mut rt, home) = window("press");
        assert_eq!(rt.state.settings.change_style, ChangeStyle::Fill);
        for (key, want, written) in [("segment1", ChangeStyle::Bars, "bars"), ("segment2", ChangeStyle::Classic, "classic"), ("segment0", ChangeStyle::Fill, "fill")] {
            let r = rect_of(&rt, key);
            let (x, y) = (r[0] + r[2] / 2.0, r[1] + r[3] / 2.0);
            rt.pointer_move(x, y);
            rt.pointer_down(x, y);
            rt.pointer_up(x, y);
            for _ in 0..3 {
                rt.frame(1.0 / 60.0);
            }
            assert_eq!(rt.state.settings.change_style, want);
            let text = std::fs::read_to_string(home.join("settings.json")).unwrap();
            assert!(text.contains(&format!(r#""change_style": "{written}""#)), "{text}");
            assert_eq!(settings::Settings::parse(&text).unwrap().change_style, want, "what the main window reads back");
        }
    }

    /// The first element with `key` inside the row called `row`.
    fn rect_in(rt: &Runtime<SettingsUi>, row: &str, key: &str) -> [f32; 4] {
        let inside = |path: &str| key == row || path.contains(&format!("/{row}/"));
        rt.elements().iter().find(|e| e.key.as_deref() == Some(key) && inside(&e.path)).unwrap_or_else(|| panic!("no element {key:?} in {row:?}")).rect
    }

    fn press(rt: &mut Runtime<SettingsUi>, r: [f32; 4]) {
        let (x, y) = (r[0] + r[2] / 2.0, r[1] + r[3] / 2.0);
        rt.pointer_move(x, y);
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        for _ in 0..3 {
            rt.frame(1.0 / 60.0);
        }
    }

    #[test]
    fn the_changes_view_is_a_chooser_of_classic_and_next_that_fits_its_row_and_sets_changes_ui_and_writes_it_where_the_main_window_reads_it() {
        let (mut rt, home) = window("changes-ui");
        assert_eq!(rt.state.settings.changes_ui, settings::ChangesUi::Classic, "classic unless it is chosen");
        let row = rect_in(&rt, "changes-ui", "changes-ui");
        let group = rt.elements().iter().find(|e| e.role == "radiogroup" && e.path.contains("/changes-ui/")).expect("the chooser").rect;
        assert!(group[0] + group[2] <= row[0] + row[2] + 0.5, "the control ends inside its row: {group:?} in {row:?}");
        let words = rect_in(&rt, "changes-ui", "changes-ui-words");
        assert!(words[0] + words[2] <= group[0], "and the words before it never run under it: {words:?} {group:?}");
        let labels: Vec<String> = rt.elements().iter().filter(|e| e.role == "text" && e.path.contains("/changes-ui/") && e.path.contains("/segment")).filter_map(|e| e.text.clone()).collect();
        assert_eq!(labels, ["Classic", "Next (preview)"]);
        let title: Vec<String> = rt.elements().iter().filter(|e| e.role == "text" && e.path.contains("/changes-ui-words/")).filter_map(|e| e.text.clone()).collect();
        assert_eq!(title[0], "Changes view");
        for (key, want, written) in [("segment1", settings::ChangesUi::Next, "next"), ("segment0", settings::ChangesUi::Classic, "classic")] {
            let r = rect_in(&rt, "changes-ui", key);
            press(&mut rt, r);
            assert_eq!(rt.state.settings.changes_ui, want);
            let text = std::fs::read_to_string(home.join("settings.json")).unwrap();
            assert!(text.contains(&format!(r#""changes_ui": "{written}""#)), "{text}");
            assert_eq!(settings::Settings::parse(&text).unwrap().changes_ui, want, "what the main window reads back");
        }
    }

    use crate::settings_models::Offer;
    use rundr_explain::generator::catalogue::{Catalogue, ClaudeState, DefaultModel, Model, OmpCatalogue, ProviderEntry, ProviderKind};
    use rundr_explain::generator::llm::{ModelCliError, Reason};
    use rundr_explain::model::Cli;

    fn entry(id: &str, kind: ProviderKind, models: &[(&str, &str)]) -> ProviderEntry {
        ProviderEntry {
            id: id.to_owned(),
            kind,
            problem: None,
            tools_off: None,
            models: models.iter().map(|(name, shown)| Model { id: format!("{id}/{name}"), name: (*shown).to_owned(), default: false }).collect(),
        }
    }

    /// What omp offers in these tests: anthropic (logged in, two models, and the user's own default is the second), xai-oauth (not logged in) and
    /// openai (logged in, two models), in that order; and claude as given.
    fn offered(claude: Result<(), ModelCliError>) -> Offer {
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
        Offer::Ready(Box::new(Catalogue { omp: Ok(omp), claude: ClaudeState { on_path: claude.is_ok(), ready: claude } }))
    }

    fn omp_missing() -> Offer {
        let error = ModelCliError::of(Cli::Omp, Reason::NotFound, "`omp` is not on PATH (its 3 folders were searched)");
        Offer::Ready(Box::new(Catalogue { omp: Err(error), claude: ClaudeState { on_path: true, ready: Ok(()) } }))
    }

    /// A window whose settings are `settings` and whose offer is `offer`, drawn at `size`.
    fn window_with(name: &str, size: (f32, f32), settings: Settings, offer: Offer) -> (Runtime<SettingsUi>, crate::tmp::Tmp) {
        let (mut rt, home) = window_sized(name, size);
        std::fs::write(home.join("settings.json"), settings.text()).unwrap();
        rt.update(|s, _| {
            s.alias = TextEdit::new(settings.claude_alias().to_owned());
            s.env_input = TextEdit::new(settings::env_names_text(&settings.explain_env));
            s.settings = settings;
            s.offer = offer;
        });
        frames(&mut rt, 4);
        (rt, home)
    }

    fn omp_pick(model: &str) -> Settings {
        Settings { explain_cli: settings::ExplainCli::Omp, explain_model: model.to_owned(), ..Default::default() }
    }

    fn rect_by_key(rt: &Runtime<SettingsUi>, key: &str) -> [f32; 4] {
        rt.elements().iter().find(|e| e.key.as_deref() == Some(key)).unwrap_or_else(|| panic!("no element {key:?}")).rect
    }

    fn frames(rt: &mut Runtime<SettingsUi>, n: usize) {
        for _ in 0..n {
            rt.frame(1.0 / 60.0);
        }
    }

    #[test]
    fn every_row_of_the_walkthrough_model_section_fits_at_the_narrowest_window_for_every_pick_and_state() {
        let claude = Settings { explain_cli: settings::ExplainCli::Claude, explain_model: "sonnet".into(), ..Default::default() };
        let by_hand = Settings { explain_cli: settings::ExplainCli::Omp, ..Default::default() };
        for size in [(520.0, 1700.0), (560.0, 1700.0), (900.0, 1700.0)] {
            for (what, settings, control) in [
                ("auto", Settings::default(), None),
                ("omp", omp_pick("anthropic/claude-sonnet-5-5"), Some("explain-model-chooser")),
                ("a stored model that is gone", omp_pick("anthropic/a-model-with-a-rather-long-name-that-omp-no-longer-lists"), Some("explain-model-chooser")),
                ("claude", claude.clone(), Some("explain-model-input")),
                ("omp by hand", by_hand.clone(), Some("explain-model-input")),
            ] {
                let (rt, _home) = window_with("fits-rows", size, settings, offered(Ok(())));
                let mut rows = vec![("explain-provider", "explain-provider-words", "explain-provider-chooser")];
                rows.extend(control.map(|c| ("explain-model", "explain-model-words", c)));
                if what != "claude" {
                    rows.push(("explain-env", "explain-env-words", "explain-env-input"));
                }
                for (row, words, control) in rows {
                    let (r, w, c) = (rect_in(&rt, row, row), rect_in(&rt, row, words), rect_in(&rt, row, control));
                    assert!(c[0] + c[2] <= r[0] + r[2] + 0.5, "{what} at {size:?}, {row}: the control ends inside its row: {c:?} in {r:?}");
                    assert!(w[0] + w[2] <= c[0], "{what} at {size:?}, {row}: the words end before the control: {w:?} {c:?}");
                    assert!(r[0] + r[2] <= size.0, "{what} at {size:?}, {row}: the row is inside the window: {r:?}");
                }
            }
            // The rows under them: reading, and omp that cannot be used (the reason is the whole of its text).
            for (what, offer, row) in [("reading", Offer::Loading, "explain-status"), ("omp missing", omp_missing(), "explain-error")] {
                let (rt, _home) = window_with("fits-state", size, Settings::default(), offer);
                let r = rect_by_key(&rt, row);
                assert!(r[0] + r[2] <= size.0 && r[2] > 100.0, "{what} at {size:?}: {r:?}");
                for e in rt.elements().iter().filter(|e| e.path.contains(&format!("/{row}/")) && e.text.is_some()) {
                    assert!(e.rect[0] + e.rect[2] <= r[0] + r[2] + 0.5, "{what} at {size:?}: {:?} ends inside the row {r:?}", e.text);
                }
            }
        }
    }

    /// The rows of an open chooser whose list rows are keyed `<prefix><id>`: the ids, top to bottom, and the row's rect.
    fn options_of(rt: &Runtime<SettingsUi>, prefix: &str) -> Vec<(String, [f32; 4])> {
        let mut found: Vec<(String, [f32; 4])> =
            rt.elements().iter().filter_map(|e| e.key.as_deref().and_then(|k| k.strip_prefix(prefix)).map(|id| (id.to_owned(), e.rect))).collect();
        found.sort_by(|a, b| a.1[1].total_cmp(&b.1[1]));
        found.dedup_by(|a, b| a.0 == b.0);
        found
    }

    fn texts_in(rt: &Runtime<SettingsUi>, key: &str) -> Vec<String> {
        rt.elements().iter().filter(|e| e.path.contains(&format!("/{key}/")) && e.text.is_some()).filter_map(|e| e.text.clone()).collect()
    }

    fn written(home: &crate::tmp::Tmp) -> Settings {
        Settings::parse(&std::fs::read_to_string(home.join("settings.json")).unwrap()).unwrap()
    }

    /// Presses the element with `key`.
    fn tap(rt: &mut Runtime<SettingsUi>, key: &str) {
        let at = rect_by_key(rt, key);
        press(rt, at);
    }

    /// Presses the `n`th row, top to bottom, of the open chooser whose rows are keyed `prefix` and an id.
    fn tap_option(rt: &mut Runtime<SettingsUi>, prefix: &str, n: usize) {
        let at = options_of(rt, prefix)[n].1;
        press(rt, at);
    }

    #[test]
    fn the_provider_chooser_lists_auto_every_omp_provider_and_claude_code_and_never_lets_a_provider_without_a_login_be_chosen() {
        let (mut rt, home) = window_with("providers", (560.0, 1500.0), Settings::default(), offered(Ok(())));
        let before = std::fs::read_to_string(home.join("settings.json")).unwrap();
        tap(&mut rt, "explain-provider-box-value-trigger");
        let listed = options_of(&rt, "explain-provider-box-option-");
        assert_eq!(listed.iter().map(|(id, _)| id.as_str()).collect::<Vec<_>>(), ["auto", "p:anthropic", "p:xai-oauth", "p:openai", "claude-code"]);
        let said = texts_in(&rt, "explain-provider-box-option-p:xai-oauth");
        assert!(said.iter().any(|t| t == "xai-oauth") && said.iter().any(|t| t == "not logged in"), "{said:?}");
        assert!(!texts_in(&rt, "explain-provider-box-option-p:anthropic").iter().any(|t| t == "not logged in"));
        // It cannot be chosen: pressing it changes nothing and writes nothing.
        let xai = listed[2].1;
        press(&mut rt, xai);
        assert_eq!(rt.state.settings, Settings::default());
        assert_eq!(std::fs::read_to_string(home.join("settings.json")).unwrap(), before, "nothing was written");
        // A provider that has a login: omp, and the model is the user's own default when it is on that provider, else the provider's first.
        if options_of(&rt, "explain-provider-box-option-").is_empty() {
            tap(&mut rt, "explain-provider-box-value-trigger");
        }
        let anthropic = options_of(&rt, "explain-provider-box-option-")[1].1;
        press(&mut rt, anthropic);
        assert_eq!((rt.state.settings.explain_cli, rt.state.settings.explain_model.as_str()), (settings::ExplainCli::Omp, "anthropic/claude-sonnet-5-5"));
        let file = std::fs::read_to_string(home.join("settings.json")).unwrap();
        assert!(file.contains(r#""explain_cli": "omp""#) && file.contains(r#""explain_model": "anthropic/claude-sonnet-5-5""#), "{file}");
        assert_eq!(written(&home), rt.state.settings, "what the main window reads back");
        assert!(texts_in(&rt, "explain-provider").iter().any(|t| t == "anthropic"), "the chooser shows the provider");
        tap(&mut rt, "explain-provider-box-value-trigger");
        let openai = options_of(&rt, "explain-provider-box-option-")[3].1;
        press(&mut rt, openai);
        assert_eq!(rt.state.settings.explain_model, "openai/gpt-5.5", "the first model omp lists for it");
        // Claude Code: the cli changes, the alias is empty, and the field for it is there.
        tap(&mut rt, "explain-provider-box-value-trigger");
        let claude = options_of(&rt, "explain-provider-box-option-")[4].1;
        press(&mut rt, claude);
        assert_eq!((rt.state.settings.explain_cli, rt.state.settings.explain_model.as_str()), (settings::ExplainCli::Claude, ""));
        let field = rect_in(&rt, "explain-model", "explain-model-input");
        press(&mut rt, field);
        rt.paste(" sonnet ");
        frames(&mut rt, 3);
        assert_eq!((rt.state.settings.explain_cli, rt.state.settings.explain_model.as_str()), (settings::ExplainCli::Claude, "sonnet"));
        assert_eq!(written(&home), rt.state.settings);
        // Auto again: the two keys are `auto` and nothing.
        tap(&mut rt, "explain-provider-box-value-trigger");
        let auto = options_of(&rt, "explain-provider-box-option-")[0].1;
        press(&mut rt, auto);
        let file = std::fs::read_to_string(home.join("settings.json")).unwrap();
        assert!(file.contains(r#""explain_cli": "auto""#) && file.contains(r#""explain_model": """#), "{file}");
    }

    #[test]
    fn the_model_chooser_searches_the_providers_models_resolves_provider_default_and_writes_the_model() {
        let (mut rt, home) = window_with("models", (560.0, 1500.0), omp_pick("anthropic/claude-opus-5-5"), offered(Ok(())));
        tap(&mut rt, "explain-model-box-value-trigger");
        let listed = options_of(&rt, "explain-model-box-option-");
        assert_eq!(listed.iter().map(|(id, _)| id.as_str()).collect::<Vec<_>>(), ["provider-default", "anthropic/claude-opus-5-5", "anthropic/claude-sonnet-5-5"], "provider default first, then omp's own list");
        let default = texts_in(&rt, "explain-model-box-option-provider-default");
        assert!(default.iter().any(|t| t == "Provider default") && default.iter().any(|t| t == "Claude Sonnet 5.5"), "it says what it is now: {default:?}");
        // Typing narrows the list (the search field has the keys when it opens).
        rt.paste("sonn");
        frames(&mut rt, 3);
        assert_eq!(
            options_of(&rt, "explain-model-box-option-").iter().map(|(id, _)| id.as_str()).collect::<Vec<_>>(),
            ["provider-default", "anthropic/claude-sonnet-5-5"],
            "the search matches the name and the id, and Provider default carries the name of the model it is now"
        );
        tap_option(&mut rt, "explain-model-box-option-", 1);
        assert_eq!(rt.state.settings.explain_model, "anthropic/claude-sonnet-5-5");
        assert_eq!(written(&home).explain_model, "anthropic/claude-sonnet-5-5");
        // Provider default writes the model it is now (the user's default is on this provider), not a word the file would have to resolve later.
        let (mut rt, home) = window_with("models-default", (560.0, 1500.0), omp_pick("anthropic/claude-opus-5-5"), offered(Ok(())));
        tap(&mut rt, "explain-model-box-value-trigger");
        tap_option(&mut rt, "explain-model-box-option-", 0);
        assert_eq!(rt.state.settings.explain_model, "anthropic/claude-sonnet-5-5");
        assert_eq!(written(&home), rt.state.settings);
        // On a provider the default is not on, it is the first model omp lists.
        let (mut rt, _home) = window_with("models-first", (560.0, 1500.0), omp_pick("openai/gpt-5.5-mini"), offered(Ok(())));
        tap(&mut rt, "explain-model-box-value-trigger");
        let default = texts_in(&rt, "explain-model-box-option-provider-default");
        assert!(default.iter().any(|t| t == "GPT 5.5"), "{default:?}");
        tap_option(&mut rt, "explain-model-box-option-", 0);
        assert_eq!(rt.state.settings.explain_model, "openai/gpt-5.5");
    }

    /// What omp offers when it also lists a custom provider (`fakecorp`, defined in the user's own models.yml; no OAuth login) beside `anthropic` and a
    /// built-in provider with no login.
    fn offered_with_a_custom_provider() -> Offer {
        let Offer::Ready(mut found) = offered(Ok(())) else { unreachable!() };
        let omp = found.omp.as_mut().expect("omp");
        omp.providers.insert(1, entry("fakecorp", ProviderKind::Custom, &[("claude-fake-9", "Fake 9"), ("claude-fake-10", "Fake 10")]));
        Offer::Ready(found)
    }

    #[test]
    fn a_custom_provider_is_listed_as_one_from_your_omp_configuration_can_be_chosen_and_is_never_called_unavailable() {
        let (mut rt, home) = window_with("custom-provider", (560.0, 1500.0), Settings::default(), offered_with_a_custom_provider());
        tap(&mut rt, "explain-provider-box-value-trigger");
        let listed = options_of(&rt, "explain-provider-box-option-");
        assert_eq!(listed.iter().map(|(id, _)| id.as_str()).collect::<Vec<_>>(), ["auto", "p:anthropic", "p:fakecorp", "p:xai-oauth", "p:openai", "claude-code"]);
        let said = texts_in(&rt, "explain-provider-box-option-p:fakecorp");
        assert!(said.iter().any(|t| t == "custom provider from your omp configuration"), "{said:?}");
        assert!(!said.iter().any(|t| t == "not logged in"), "{said:?}");
        // Chosen, it is omp's provider, with its first model (the user's default is not on it).
        press(&mut rt, listed[2].1);
        assert_eq!((rt.state.settings.explain_cli, rt.state.settings.explain_model.as_str()), (settings::ExplainCli::Omp, "fakecorp/claude-fake-9"));
        assert_eq!(written(&home), rt.state.settings);
        assert!(texts_in(&rt, "explain-unavailable").is_empty(), "a custom provider's saved model is not unavailable: {:?}", texts_in(&rt, "explain-unavailable"));
        // The built-in provider with no login is still the one that cannot be chosen.
        tap(&mut rt, "explain-provider-box-value-trigger");
        let before = std::fs::read_to_string(home.join("settings.json")).unwrap();
        let blocked = options_of(&rt, "explain-provider-box-option-")[3].1;
        press(&mut rt, blocked);
        assert_eq!(std::fs::read_to_string(home.join("settings.json")).unwrap(), before);
    }

    #[test]
    fn the_environment_row_writes_exact_names_to_explain_env_and_is_not_there_for_claude_code() {
        let (mut rt, home) = window_with("explain-env", (560.0, 1500.0), Settings::default(), offered(Ok(())));
        assert!(texts_in(&rt, "explain-env").iter().any(|t| t == "Environment for custom providers"), "{:?}", texts_in(&rt, "explain-env"));
        assert_eq!(written(&home).explain_env, Vec::<String>::new());
        let field = rect_in(&rt, "explain-env", "explain-env-input");
        press(&mut rt, field);
        rt.paste("MY_VAR, AZURE_CONFIG_DIR HOME not-a-name MY_VAR PI_X");
        frames(&mut rt, 3);
        let want = vec!["MY_VAR".to_owned(), "AZURE_CONFIG_DIR".to_owned()];
        assert_eq!(rt.state.settings.explain_env, want, "exact names only, once each, none of HOME or omp's own");
        assert_eq!(written(&home).explain_env, want);
        let file = std::fs::read_to_string(home.join("settings.json")).unwrap();
        assert!(file.contains("\"explain_env\": [") && file.contains("\"MY_VAR\""), "{file}");
        // An old settings.json (no key) reads as no names; a hand edit is cleaned the same way.
        assert!(Settings::parse(r#"{"explain_cli": "auto"}"#).unwrap().explain_env.is_empty());
        assert_eq!(Settings::parse(r#"{"explain_env": [" A ", "A", "B-C", "OMP_PROFILE", "D_1"]}"#).unwrap().explain_env, ["A", "D_1"]);
        // Claude Code runs no custom provider: the row is not there.
        let claude = Settings { explain_cli: settings::ExplainCli::Claude, explain_model: "sonnet".into(), ..Default::default() };
        let (mut rt, _home) = window_with("explain-env-claude", (560.0, 1500.0), claude, offered(Ok(())));
        frames(&mut rt, 90);
        let leftover: Vec<String> = rt.elements().iter().filter(|e| e.key.as_deref().is_some_and(|k| k.contains("explain-env"))).map(|e| format!("{:?} {}", e.key, e.path)).collect();
        assert!(leftover.is_empty(), "{leftover:?}");
    }

    #[test]
    fn a_saved_model_that_omp_no_longer_offers_is_shown_as_unavailable_with_why_and_is_never_replaced() {
        let cases = [
            ("a model that is gone", "anthropic/claude-gone", "anthropic/claude-gone (unavailable)", "omp does not list it for anthropic"),
            ("a provider without a login", "xai-oauth/grok-4.7", "Grok 4.7", "no OAuth login for xai-oauth (run `omp login xai-oauth`)"),
            ("a provider that went away", "ghost/x-1", "ghost/x-1 (unavailable)", "omp does not list the provider ghost"),
        ];
        for (what, saved, shown, why) in cases {
            let (mut rt, home) = window_with("unavailable", (560.0, 1500.0), omp_pick(saved), offered(Ok(())));
            let before = std::fs::read_to_string(home.join("settings.json")).unwrap();
            let warning = texts_in(&rt, "explain-unavailable").join(" ");
            assert!(warning.contains(&format!("The saved model {saved} is unavailable")) && warning.contains(why) && warning.contains("kept as it is until you choose another"), "{what}: {warning}");
            assert!(texts_in(&rt, "explain-model").iter().any(|t| t == shown), "{what}: the chooser shows {shown:?}: {:?}", texts_in(&rt, "explain-model"));
            // Reading it again (the window opened again) changes nothing it holds.
            rt.update(|s, _| s.offer = offered(Ok(())));
            frames(&mut rt, 4);
            assert_eq!(rt.state.settings.explain_model, saved, "{what}: never silently replaced");
            assert_eq!(std::fs::read_to_string(home.join("settings.json")).unwrap(), before, "{what}: nothing was written");
        }
        // Where omp cannot be used at all the saved model cannot be checked, and stays.
        let (rt, _home) = window_with("unavailable-omp", (560.0, 1500.0), omp_pick("anthropic/claude-sonnet-5-5"), omp_missing());
        let warning = texts_in(&rt, "explain-unavailable").join(" ");
        assert!(warning.contains("cannot be checked") && warning.contains("kept as it is"), "{warning}");
        assert_eq!(rt.state.settings.explain_model, "anthropic/claude-sonnet-5-5");
    }

    #[test]
    fn a_spinner_row_says_the_list_is_being_read_and_an_error_row_has_the_reason_in_full_and_a_retry_that_reads_again() {
        let (rt, _home) = window_with("reading", (560.0, 1500.0), Settings::default(), Offer::Loading);
        assert!(texts_in(&rt, "explain-status").iter().any(|t| t.contains("Reading omp\u{2019}s providers and logins")));
        assert!(rt.elements().iter().any(|e| e.path.contains("/explain-status/") && e.role == "progressbar"), "a spinner");
        let (mut rt, _home) = window_with("missing", (560.0, 1500.0), Settings::default(), omp_missing());
        let error = ModelCliError::of(Cli::Omp, Reason::NotFound, "`omp` is not on PATH (its 3 folders were searched)");
        let shown = texts_in(&rt, "explain-error");
        assert!(shown.iter().any(|t| t == &error.explain()), "the reason, whole: {shown:?}");
        assert!(rt.elements().iter().any(|e| e.key.as_deref() == Some("explain-error-text") && e.role == "text"));
        // Auto and Claude Code stay choosable while omp is out.
        tap(&mut rt, "explain-provider-box-value-trigger");
        assert_eq!(options_of(&rt, "explain-provider-box-option-").iter().map(|(id, _)| id.as_str()).collect::<Vec<_>>(), ["auto", "claude-code"]);
        tap_option(&mut rt, "explain-provider-box-option-", 1);
        assert_eq!(rt.state.settings.explain_cli, settings::ExplainCli::Claude);
        // Retry reads again: the rows go back to the spinner until the answer lands.
        let before = rt.state.offer_id;
        tap(&mut rt, "explain-retry");
        assert!(matches!(rt.state.offer, Offer::Loading) && rt.state.offer_id == before + 1);
        assert!(rt.elements().iter().any(|e| e.key.as_deref() == Some("explain-status")));
        // An answer for an older read is dropped; the one waited for is taken.
        rt.update(|s, _| s.offer_found(before, offered(Ok(()))));
        assert!(matches!(rt.state.offer, Offer::Loading));
        rt.update(|s, _| s.offer_found(before + 1, offered(Ok(()))));
        assert!(matches!(rt.state.offer, Offer::Ready(_)));
    }

    #[test]
    fn claude_code_says_why_it_cannot_be_used_in_the_chooser_and_a_hand_edited_omp_file_with_no_model_is_kept() {
        let signed_out = ModelCliError::of(Cli::Claude, Reason::NotSubscription, "claude is not logged in");
        let (mut rt, _home) = window_with("claude-detail", (560.0, 1500.0), Settings::default(), offered(Err(signed_out)));
        tap(&mut rt, "explain-provider-box-value-trigger");
        assert!(texts_in(&rt, "explain-provider-box-option-claude-code").iter().any(|t| t == "not signed in with a subscription"));
        let (mut rt, home) = window_with("by-hand", (560.0, 1500.0), Settings { explain_cli: settings::ExplainCli::Omp, ..Default::default() }, offered(Ok(())));
        assert!(texts_in(&rt, "explain-provider").iter().any(|t| t == "omp, your default model"), "{:?}", texts_in(&rt, "explain-provider"));
        assert!(texts_in(&rt, "explain-model").iter().any(|t| t == "Your omp default"));
        frames(&mut rt, 3);
        assert_eq!(written(&home).explain_model, "", "it is shown, not rewritten");
    }

    #[test]
    fn asking_for_the_walkthrough_model_section_scrolls_the_window_to_it() {
        let (mut rt, _home) = window_with("scroll", (560.0, 420.0), Settings::default(), offered(Ok(())));
        let top = |rt: &Runtime<SettingsUi>| rect_by_key(rt, crate::settings_models::SECTION)[1];
        assert!(top(&rt) > 420.0, "below the fold at first: {}", top(&rt));
        // What `Link::open_at` asks of the window.
        rt.update(|_, tx| tx.scroll_center(crate::settings_models::SECTION));
        frames(&mut rt, 120);
        assert!((40.0..380.0).contains(&top(&rt)), "the section is in view, with room under it: {}", top(&rt));
    }

    #[test]
    fn the_watch_switch_is_on_by_default_fits_its_row_and_pressing_it_writes_settings_json_and_back_again() {
        let (mut rt, home) = window_sized("watch", (560.0, 1100.0));
        assert!(rt.state.settings.watch_requests);
        let row = rect_in(&rt, "watch-requests", "watch-requests");
        let switch = rt.elements().iter().find(|e| e.role == "switch" && e.path.contains("/watch-requests/")).expect("the switch").clone();
        assert!(switch.rect[0] + switch.rect[2] <= row[0] + row[2] + 0.5, "the switch ends inside its row: {:?} in {row:?}", switch.rect);
        let words: Vec<String> = rt.elements().iter().filter(|e| e.role == "text" && e.path.contains("/watch-requests/")).filter_map(|e| e.text.clone()).collect();
        assert_eq!(words[0], "Watch requests");
        let widest = rt.elements().iter().filter(|e| e.role == "text" && e.path.contains("/watch-requests/")).map(|e| e.rect[0] + e.rect[2]).fold(0.0, f32::max);
        assert!(widest <= switch.rect[0], "the words end before the switch: {widest} {:?}", switch.rect);
        for want in [false, true] {
            let switch = rt.elements().iter().find(|e| e.role == "switch" && e.path.contains("/watch-requests/")).expect("the switch").rect;
            press(&mut rt, switch);
            assert_eq!(rt.state.settings.watch_requests, want);
            let text = std::fs::read_to_string(home.join("settings.json")).unwrap();
            assert_eq!(settings::Settings::parse(&text).unwrap().watch_requests, want, "what the main window reads back: {text}");
            assert!(text.contains(&format!(r#""watch_requests": {want}"#)), "{text}");
        }
    }
}
