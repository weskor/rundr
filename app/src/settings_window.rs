//! The Settings window: a window of its own, with its own state, editing `settings.json`.
//! Every change is written at once and the main window reloads it live (it also watches
//! the file, so editing by hand works the same way).

use crate::settings::{self, DEFAULT_FONT, DEFAULT_POLL, MAX_FONT, MAX_POLL, MAX_ZOOM, MIN_FONT, MIN_POLL, MIN_ZOOM, Settings, TextSmoothing, Theme};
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
    /// Whether merging by leads is confirmed for every project (`merge-grants.json`). The file may ask for it without this
    /// window; the switch shows what is confirmed, and turning it on here is what confirms it.
    confirmed_merge: bool,
}

pub fn init() -> SettingsUi {
    let mut s = SettingsUi { settings: Settings::default(), error: None, font: TextEdit::new(""), confirmed_merge: false };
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
                self.settings = s;
                // `lead.merge_when_ready: true` written by hand (or by a lead) is a request, not a grant: shown off until turned on here.
                self.confirmed_merge = rundr_lead::grants::load(&settings::home_dir()).global;
                self.settings.lead.merge_when_ready &= self.confirmed_merge;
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
        // The switch was pressed here: that is the confirmation, made before the file says so.
        let confirmed = self.settings.lead.merge_when_ready != self.confirmed_merge;
        if confirmed {
            if let Err(e) = rundr_lead::grants::set_global(&settings::home_dir(), self.settings.lead.merge_when_ready) {
                self.settings.lead.merge_when_ready = self.confirmed_merge;
                self.error = Some(e);
                return;
            }
            self.confirmed_merge = self.settings.lead.merge_when_ready;
        }
        if !settings::write_atomic(&settings::file("settings.json"), &self.settings.text()) {
            self.error = Some("cannot write settings.json".into());
            return;
        }
        if let Some(main) = MAIN.get() {
            main.update(move |s: &mut Rundr, _tx: &mut Tx| {
                s.reload_settings();
                if confirmed {
                    s.accept_grants();
                }
            });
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
    let agents = ["Claude Code", "omp"];
    let lead_agent = row()
        .key("lead-agent")
        .w_full()
        .py(6.0)
        .center_y()
        .justify_between()
        .child(text("Lead agent").font(k.ty.ui).color(c.text_base))
        .child(
            SegmentedControl::new(&agents, Some(if st.lead.agent == rundr_lead::Agent::Claude { 0 } else { 1 }))
                .label("Lead agent")
                .on_pick(|s: &mut SettingsUi, i: usize, _tx: &mut Tx| {
                    s.settings.lead.agent = if i == 0 { rundr_lead::Agent::Claude } else { rundr_lead::Agent::Omp };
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
            |s, d, reset| s.zoom = if reset { 1.0 } else { settings::next_zoom(s.zoom, d as i32).clamp(MIN_ZOOM, MAX_ZOOM) },
            || 1.0,
        ))
        .child(section(k, "Terminal"))
        .child(font)
        .child(stepper(
            k,
            "font-size",
            "Font size",
            format!("{:.0}", st.font_size),
            |s, d, reset| s.font_size = if reset { d } else { (s.font_size + d).clamp(MIN_FONT, MAX_FONT) },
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
            |s, d, reset| s.terminal_opacity = if reset { 1.0 } else { (s.terminal_opacity + d * 0.05).clamp(0.0, 1.0) },
            || 1.0,
        ))
        .child(stepper(
            k,
            "contrast",
            "Minimum contrast",
            if st.minimum_contrast <= 1.0 { "off".to_owned() } else { format!("{:.1}", st.minimum_contrast) },
            |s, d, reset| s.minimum_contrast = if reset { 1.0 } else { (s.minimum_contrast + d * 0.5).clamp(1.0, 21.0) },
            || 1.0,
        ))
        .child(smoothing)
        .child(section(k, "Alerts"))
        .child(toggle(k, "sounds", "Sounds", "A sound when an agent needs you or finishes unseen", st.sounds, |s| s.sounds = !s.sounds))
        .child(toggle(k, "notifications", "Notifications", "A system notification for the same", st.notifications, |s| s.notifications = !s.notifications))
        .child(section(k, "Lead"))
        .child(text("These apply to every project. A project can override the agent, merging and the base branch: right-click its header in the sidebar, then Project settings.").key("lead-override").font(k.ty.small).color(c.text_muted).wrap())
        .child(lead_agent)
        .child(toggle(
            k,
            "merge-when-ready",
            "Lead may merge",
            "Lets the lead merge a ready request itself",
            st.lead.merge_when_ready,
            |s| s.lead.merge_when_ready = !s.lead.merge_when_ready,
        ))
        .child(stepper(
            k,
            "poll-seconds",
            "Check reviews every",
            format!("{} s", st.lead.poll_seconds),
            |s, d, reset| s.lead.poll_seconds = if reset { DEFAULT_POLL } else { (s.lead.poll_seconds as i64 + d as i64 * 15).clamp(MIN_POLL as i64, MAX_POLL as i64) as u64 },
            || DEFAULT_POLL as f32,
        ));
    body = body.child(
        text(format!("Saved in {}", settings::file("settings.json").display())).font(k.ty.small).color(c.text_faint).wrap().pt(12.0),
    );
    if let Some(e) = &s.error {
        body = body.child(text(format!("settings.json has a problem and isn't changed from here: {e}")).key("settings-error").font(k.ty.small).color(crate::theme::status(dark).blocked).wrap());
    }
    crate::views::tooltips(cx, k);
    col().key("settings").w_full().h_full().fill(c.bg_base).hover_motion_within(rune::Anim::INSTANT, rune::Anim::INSTANT).child(el().w_full().h(12.0).window_drag()).child(col().key("settings-scroll").w_full().grow(1.0).min_h(0.0).scroll(ScrollSpec { stick_bottom: false }).child(body))
}
