//! The Settings window: a window of its own, with its own state, editing `settings.json`.
//! Every change is written at once and the main window reloads it live (it also watches
//! the file, so editing by hand works the same way).

use crate::settings::{self, ChangeStyle, DEFAULT_FONT, ExplainCli, MAX_FONT, MAX_ZOOM, MIN_FONT, MIN_ZOOM, Settings, TextSmoothing, Theme};
use crate::state::Rundr;
use rune::{AppHandle, Cx, El, KeyEvent, ScrollSpec, TextEdit, Tx, WindowHandle, col, el, row, text};
use rune_kit::{ControlSize, IconButton, IconButtonVariant, Kit, SegmentedControl, Switch, TextInput};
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
    pub fn open(&self) {
        self.handle.update(|s: &mut SettingsUi, _| s.load());
        self.window.open();
    }
}

pub struct SettingsUi {
    pub settings: Settings,
    /// What's wrong with the file on disk, if a hand edit broke it.
    pub error: Option<String>,
    pub font: TextEdit,
    /// The model for the walkthrough CLI (`explain_model`).
    pub model: TextEdit,
}

pub fn init() -> SettingsUi {
    let mut s = SettingsUi { settings: Settings::default(), error: None, font: TextEdit::new(""), model: TextEdit::new("") };
    s.load();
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
                if s.explain_model != self.settings.explain_model || self.model.text.is_empty() {
                    self.model = TextEdit::new(s.explain_model.clone());
                }
                self.settings = s;
            }
            Err(e) => self.error = Some(e),
        }
    }

    /// Writes the change, unless the file on disk is broken (then it is left for its owner).
    fn apply(&mut self) {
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
        .child(
            col()
                .gap(2.0)
                .child(text(label.to_owned()).font(k.ty.ui).color(k.c.text_base))
                .child(text(detail.to_owned()).font(k.ty.small).color(k.c.text_muted)),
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
                .child(text("How the Change view marks them; changed words stay marked").font(k.ty.small).color(c.text_muted).wrap()),
        )
        .child(
            SegmentedControl::new(&styles, ChangeStyle::ALL.iter().position(|m| *m == st.change_style))
                .label("Change style")
                .on_pick(|s: &mut SettingsUi, i: usize, _tx: &mut Tx| {
                    s.settings.change_style = ChangeStyle::ALL[i.min(2)];
                    s.apply();
                })
                .build(k),
        );
    let clis = ExplainCli::ALL.map(ExplainCli::label);
    let explain_cli = row()
        .key("explain-cli")
        .w_full()
        .py(6.0)
        .gap(16.0)
        .center_y()
        .justify_between()
        .child(
            col()
                .key("explain-cli-words")
                .gap(2.0)
                .min_w(0.0)
                .shrink()
                .child(text("Model CLI").font(k.ty.ui).color(c.text_base))
                .child(text("Who writes walkthroughs. Auto prefers omp, and uses Claude when omp cannot be used. Both run with no tools and a subscription login").font(k.ty.small).color(c.text_muted).wrap()),
        )
        .child(
            SegmentedControl::new(&clis, ExplainCli::ALL.iter().position(|m| *m == st.explain_cli))
                .label("Model CLI")
                .on_pick(|s: &mut SettingsUi, i: usize, _tx: &mut Tx| {
                    s.settings.explain_cli = ExplainCli::ALL[i.min(2)];
                    s.apply();
                })
                .build(k),
        );
    let explain_model = row()
        .key("explain-model")
        .w_full()
        .py(6.0)
        .gap(16.0)
        .center_y()
        .justify_between()
        .child(
            col()
                .key("explain-model-words")
                .gap(2.0)
                .min_w(0.0)
                .shrink()
                .child(text("Model").font(k.ty.ui).color(c.text_base))
                .child(text("provider/name, for example anthropic/claude-sonnet-5-5. Empty is your own default in omp. A name with no / is a Claude name").font(k.ty.small).color(c.text_muted).wrap()),
        )
        .child(
            TextInput::new(&s.model)
                .placeholder("Your omp default")
                .label("Model for walkthroughs")
                .width(Some(240.0))
                .on_edit(|s: &mut SettingsUi| &mut s.model)
                .on_key(|_: &mut SettingsUi, _: &KeyEvent, _: &mut Tx| false)
                .on_change(|s: &mut SettingsUi, _tx: &mut Tx| {
                    s.settings.explain_model = s.model.text.trim().to_owned();
                    s.apply();
                })
                .build(k)
                .key("explain-model-input"),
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
        .child(section(k, "Change view"))
        .child(change_style)
        .child(section(k, "Walkthroughs"))
        .child(explain_cli)
        .child(explain_model)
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
    col().key("settings").w_full().h_full().fill(c.bg_base).hover_motion_within(rune::Anim::INSTANT, rune::Anim::INSTANT).child(el().w_full().h(12.0).window_drag()).child(col().key("settings-scroll").w_full().grow(1.0).min_h(0.0).scroll(ScrollSpec { stick_bottom: false }).child(body))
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
    fn the_model_cli_is_a_segmented_control_of_three_and_a_model_field_that_fit_their_rows_and_show_the_current_settings() {
        let (rt, _home) = window_sized("explain-fits", (560.0, 1100.0));
        for row in ["explain-cli", "explain-model"] {
            let r = rect_in(&rt, row, row);
            let words = rect_in(&rt, row, &format!("{row}-words"));
            let control = if row == "explain-cli" {
                rt.elements().iter().find(|e| e.role == "radiogroup" && e.path.contains("/explain-cli/")).expect("the segmented control").rect
            } else {
                rect_in(&rt, row, "explain-model-input")
            };
            assert!(control[0] + control[2] <= r[0] + r[2] + 0.5, "{row}: the control ends inside its row: {control:?} in {r:?}");
            assert!(words[0] + words[2] <= control[0], "{row}: and the words before it never run under it: {words:?} {control:?}");
        }
        let labels: Vec<String> = rt.elements().iter().filter(|e| e.role == "text" && e.path.contains("/explain-cli/") && e.path.contains("/segment")).filter_map(|e| e.text.clone()).collect();
        assert_eq!(labels, ["Auto", "omp", "Claude"]);
        // The indicator is under the first segment, the default.
        let (indicator, first) = (rect_in(&rt, "explain-cli", "indicator"), rect_in(&rt, "explain-cli", "segment0"));
        assert!(indicator.iter().zip(first).all(|(a, b)| (a - b).abs() < 0.5 || a.is_nan()), "{indicator:?} {first:?}");
    }

    #[test]
    fn pressing_a_cli_segment_and_typing_a_model_write_both_to_settings_json_where_the_generator_reads_them() {
        let (mut rt, home) = window_sized("explain-press", (560.0, 1100.0));
        assert_eq!((rt.state.settings.explain_cli, rt.state.settings.explain_model.as_str()), (ExplainCli::Auto, ""));
        for (key, want, written) in [("segment2", ExplainCli::Claude, "claude"), ("segment1", ExplainCli::Omp, "omp"), ("segment0", ExplainCli::Auto, "auto")] {
            let r = rect_in(&rt, "explain-cli", key);
            press(&mut rt, r);
            assert_eq!(rt.state.settings.explain_cli, want);
            let text = std::fs::read_to_string(home.join("settings.json")).unwrap();
            assert!(text.contains(&format!(r#""explain_cli": "{written}""#)), "{text}");
            assert_eq!(settings::Settings::parse(&text).unwrap().explain_cli, want, "what the main window reads back");
        }
        // Focus the field, type (as a paste does), and the trimmed text is saved.
        let field = rect_in(&rt, "explain-model", "explain-model-input");
        press(&mut rt, field);
        rt.paste(" anthropic/claude-sonnet-5-5 ");
        for _ in 0..3 {
            rt.frame(1.0 / 60.0);
        }
        assert_eq!(rt.state.settings.explain_model, "anthropic/claude-sonnet-5-5");
        let text = std::fs::read_to_string(home.join("settings.json")).unwrap();
        assert_eq!(settings::Settings::parse(&text).unwrap().explain_model, "anthropic/claude-sonnet-5-5", "{text}");
        assert_eq!(settings::Settings::parse(&text).unwrap().explain_cli, ExplainCli::Auto, "the other setting is kept");
    }
}
