//! What's over the window: the keys help, the machines the core knows, adding one, the walkthrough instructions and the send review (the dialogs in OpenCode's
//! presets, `change::dialog`, whichever Changes view is chosen), the confirm and rename dialogs and the peek over the tab.

use super::palette;
use rundr_settings::keys::Section;
use crate::machine_add::target::State;
use crate::overlay::machine::Kind;
use crate::state::{Overlay, Rundr};
use rundr_ui::dialog::{self, Spec, cancel, primary};
use crate::views::dialogs::window;
use rundr_ui::dialog::focusable;
use rundr_ui::buttons::{ghost_button, text_button};
use rundr_ui::theme;
use opencode_ui::dialog::DialogSize;
use opencode_ui::palette::{Pal, kit};
use opencode_ui::popover;
use opencode_ui::style::{UI, UI_MED};
use rune::{Cx, El, Key, KeyEvent, TextStyle, Tx, col, el, row, text};
use rundr_ui::card;
use rundr_ui::tokens::{border::Borders as _, radius, space};
use rune_kit::{Button, ButtonVariant, IconButton, IconButtonVariant, Kit, TextInput};
use rune_theme_opencode::icons as ic;
use serde_json::{Value, json};

pub fn build(s: &Rundr, cx: &mut Cx<Rundr>, k: &Kit, layer: &mut Vec<El>) {
    // The controls the overlays would give the keyboard back to that this build finds are not in the window (`overlay::machine`, `Back::Root`). The last build before a
    // turn is the one it hears of: a read of a layout that has not settled yet says "none" once and the view runs again.
    let missing = s.overlays.openers().into_iter().filter(|key| rune::memo::layout(key).is_none()).map(str::to_owned).collect();
    s.overlay_openers_missing(missing);
    // Drawn before any turn read what held the keyboard when they opened (an overlay a worker's answer opened): it is not known any more.
    if s.overlays.unseen() {
        s.overlay_drawn.set(true);
    }
    for o in s.overlays.iter() {
        match o {
            Overlay::Palette => palette::build(s, k, layer),
            Overlay::Help => layer.extend(crate::views::dialogs::help(s, rundr_feature_review::pal(s))),
            Overlay::Machines => layer.extend(machines(s, theme::pal(k.dark))),
            Overlay::AddMachine => layer.extend(add_machine(s, theme::pal(k.dark))),
            Overlay::Confirm { title, detail, action, command, args } => layer.extend(crate::views::dialogs::confirm(s, theme::pal(k.dark), title, detail, action, command, args)),
            Overlay::Prompt { title, hint, command, args } => layer.extend(crate::views::dialogs::prompt(s, theme::pal(k.dark), title, hint, command, args)),
            Overlay::Instructions { repo_key, name } => layer.extend(rundr_feature_walkthrough::instructions::dialog(s, rundr_feature_review::pal(s), repo_key, name)),
            Overlay::SendReview => layer.extend(rundr_feature_review::sendview::dialog(s, rundr_feature_review::pal(s))),
            Overlay::PasteGuard => layer.extend(rundr_feature_terminal_safety::paste_dialog(s, theme::pal(k.dark))),
            Overlay::LinkConfirm => layer.extend(rundr_feature_terminal_safety::link_dialog(s, theme::pal(k.dark))),
            Overlay::NewWorktree => layer.extend(rundr_feature_worktree::view::view(s, rundr_feature_review::pal(s))),
            Overlay::TellNotes(p) => layer.extend(rundr_feature_review::tell::dialog(s, rundr_feature_review::pal(s), p)),
            Overlay::FindFiles => rundr_feature_find_files::view::dialog(s, k, layer),
            Overlay::SendRefused => layer.extend(super::send_refused::dialog(s, theme::pal(k.dark))),
            Overlay::HeldEdit => layer.extend(super::held_edit::dialog(s, theme::pal(k.dark))),
            Overlay::Queue => layer.extend(super::queue::dialog(s, theme::pal(k.dark))),
            Overlay::WhyTerminal => layer.extend(super::why_terminal::dialog(s, theme::pal(k.dark))),
            Overlay::Peek { address } => layer.extend(peek(s, cx, k, address)),
        }
    }
}

// ---- keys ----------------------------------------------------------------------

/// One heading of the keys help and the keys under it: each row has its element key, its keys as the keymap labels them, and what they do.
pub struct HelpGroup {
    pub key: String,
    pub title: String,
    pub rows: Vec<(String, String, String)>,
}

/// What the keys help lists: "Everywhere" first (the window's chords, then the change view's keys that mean the same in every mode: one list), then what is
/// only a terminal's, then the keys that are one mode's own (Review's, the Walkthrough's, the Overview's), from the table the view's dispatch is
/// built on (`rundr_settings::grammar`) and the keymap as it really is.
pub fn help_groups(s: &Rundr) -> Vec<HelpGroup> {
    let mut listing = s.keymap.listing();
    listing.sort_by(|a, b| (a.0, a.2.as_str()).cmp(&(b.0, b.2.as_str())));
    // The frame rewind is the developer's: it is in a person's list only once they turned it on.
    listing.retain(|(_, _, action)| action != "app.rewind" || s.settings.dev_rewind);
    // The help says what a key does in the shortcut editor's words (`keyedit::title_of`: the palette's "Next agent", "Go to tab 3", "Paste an image"), never a command's name.
    let about_of = |action: &str| rundr_settings::keyedit::title_of(action);
    let groups = rundr_settings::grammar::groups(&rundr_settings::grammar::rows(&s.keymap));
    let mut out = Vec::new();
    let mut everywhere: Vec<(String, String, String)> = listing.iter().enumerate().filter(|(_, (section, ..))| *section == Section::Global).map(|(i, (_, label, action))| (format!("help-{i}"), label.clone(), about_of(action))).collect();
    everywhere.extend(groups.everywhere.iter().enumerate().map(|(n, (keys, about))| (format!("help-key-{n}"), keys.clone(), (*about).to_owned())));
    out.push(HelpGroup { key: "help-h-everywhere".into(), title: "Everywhere".into(), rows: everywhere });
    let terminal: Vec<(String, String, String)> = listing.iter().enumerate().filter(|(_, (section, ..))| *section == Section::Terminal).map(|(i, (_, label, action))| (format!("help-{i}"), label.clone(), about_of(action))).collect();
    if listing.iter().any(|(section, ..)| *section == Section::Terminal) {
        out.push(HelpGroup { key: "help-h-terminal".into(), title: "In a terminal".into(), rows: terminal });
    }
    let mut n = groups.everywhere.len();
    for (mode, list) in &groups.modes {
        if list.is_empty() {
            continue;
        }
        let title = format!("In {}", if *mode == "Walkthrough" { "the Walkthrough" } else if *mode == "Overview" { "the Overview" } else { mode });
        let rows = list
            .iter()
            .map(|(keys, about)| {
                n += 1;
                (format!("help-key-{}", n - 1), keys.clone(), (*about).to_owned())
            })
            .collect();
        out.push(HelpGroup { key: format!("help-h-{}", mode.to_lowercase()), title, rows });
    }
    // The Files pane's own: the keys it answers to that are not already listed as meaning the same everywhere, in the Changes view's words.
    let files: Vec<(String, String)> = rundr_settings::grammar::files_rows(&s.keymap)
        .into_iter()
        .filter(|r| !groups.everywhere.iter().any(|(keys, about)| *keys == r.keys && *about == r.about))
        .map(|r| (r.keys, r.about.to_owned()))
        .collect();
    if !files.is_empty() {
        let rows = files
            .into_iter()
            .map(|(keys, about)| {
                n += 1;
                (format!("help-key-{}", n - 1), keys, about)
            })
            .collect();
        out.push(HelpGroup { key: "help-h-files".into(), title: "In the Files pane".into(), rows });
    }
    out
}

// ---- machines --------------------------------------------------------------------

/// 12 on 16, the dialogs' small words (`ty::UI_SMALL`).
const SMALL: TextStyle = rundr_ui::tokens::ty::UI_SMALL;

/// The machines the core knows: this computer first, each with whether it is connected, and "Add machine" (the dialog that follows).
fn machines(s: &Rundr, p: &'static Pal) -> Vec<El> {
    let mut list = col().key("machines-list").w_full();
    for (i, m) in s.machine_list().into_iter().enumerate() {
        if i > 0 {
            list = list.child(popover::divider(p, &format!("machine-rule-{i}")));
        }
        list = list.child(
            row()
                .key(format!("machine-row-{i}"))
                .w_full()
                .py(10.0)
                .gap(10.0)
                .center_y()
                .child(
                    col()
                        .grow(1.0)
                        .min_w(0.0)
                        .gap(2.0)
                        .child(text(m.name.clone().unwrap_or_else(|| "This computer".into())).font(UI_MED).color(p.text).truncate_fade())
                        .child(text(m.detail.clone()).font(SMALL).color(rundr_ui::tokens::colors(p.dark).dim(rundr_ui::tokens::On::LAYER1)).wrap()),
                )
                // The state is one word with its dot, at the row's end; what is true of the machine besides is the second line.
                .child({
                    let state = m.state.replace('_', " ");
                    let state = state.chars().next().map(|c| c.to_uppercase().collect::<String>() + &state[c.len_utf8()..]).unwrap_or_default();
                    let c = rundr_ui::tokens::colors(p.dark);
                    let ink = if m.connected { c.dim(rundr_ui::tokens::On::LAYER1) } else { c.words_on(rundr_ui::tokens::Hue::Danger, rundr_ui::tokens::Surface::Layer1, rundr_ui::tokens::Ground::Base) };
                    row().key(format!("machine-state-{i}")).gap(6.0).center_y().child(el().size(8.0, 8.0).radius(rundr_ui::tokens::radius::round(8.0)).fill(if m.connected { p.success } else { p.faint }).a11y_hidden()).child(text(state).font(SMALL).color(ink))
                }),
        );
    }
    let spec = Spec::new("machines", "Machines", DialogSize::Normal, |s: &mut Rundr| s.cancel_overlay(Kind::Machines))
        .own_keys()
        .body(col().key("machines-body").w_full().child(list))
        .button(focusable(p, cancel(p, "machines-close", "Close", |s: &mut Rundr| s.cancel_overlay(Kind::Machines))))
        .button(focusable(p, primary(p, "machines-add", "Add machine", |s: &mut Rundr, tx: &mut Tx| s.run("machine.add", Value::Null, tx))));
    dialog::layer(s, p, window(s), spec)
}

// ---- add a machine -----------------------------------------------------------------

/// The right end of a host's row: where adding it stands.
fn add_state(s: &Rundr, p: &'static Pal, target: &str) -> El {
    let c = rundr_ui::tokens::colors(p.dark);
    let key = |what: &str| format!("add-{what}-{target}");
    // "Connecting" stays out its hold when the host is added a moment after it showed (`rundr_ui::loading`).
    let working = matches!(s.machine_add.targets.get(target), Some(State::Adding | State::Listing | State::Asking));
    let held = rundr_ui::loading::held(&key("adding"), working);
    if working || held {
        return rundr_ui::motion::loading(row().key(key("adding")).gap(6.0).center_y().child(rundr_ui::widgets::spinner(kit(p), 14.0)).child(text("Connecting").font(SMALL).color(p.muted)));
    }
    if crate::machine_add::is_added(&s.machines, target) {
        return row().key(key("done")).gap(5.0).center_y().child(rune::icon(&ic::CHECK, 14.0).color(p.success)).child(text("Added").font(SMALL).color(c.words_on(rundr_ui::tokens::Hue::Success, rundr_ui::tokens::Surface::Layer1, rundr_ui::tokens::Ground::Base)));
    }
    match s.machine_add.targets.get(target) {
        Some(State::Terminal { address }) => {
            let address = address.clone();
            row().key(key("terminal")).gap(8.0).center_y().child(text("Waiting in its terminal").font(SMALL).color(c.warning_text)).child(
                ghost_button(p, "add-open", "Open").key(key("open")).on_press_tx(move |s: &mut Rundr, tx: &mut Tx| s.run("terminal.peek", json!({ "terminal": address }), tx)),
            )
        }
        _ => {
            let target = target.to_owned();
            text_button(p, "add-press", "Add", false).key(key("press")).on_press(move |s: &mut Rundr| s.add_machine(&target))
        }
    }
}

/// What went wrong with a target, under its row, and the note a Mac that was added gets.
fn add_notes(s: &Rundr, p: &'static Pal, target: &str) -> Vec<El> {
    let c = rundr_ui::tokens::colors(p.dark);
    let mut out = Vec::new();
    if let Some(State::Failed { why }) = s.machine_add.targets.get(target) {
        out.push(col().key(format!("add-why-{target}")).w_full().px(34.0).pb(6.0).child(text(why.clone()).font(SMALL).color(c.danger_text).wrap()));
    }
    if let Some(mac) = s.machine_add.mac(target) {
        let opened = mac.setting_open;
        let go = {
            let target = target.to_owned();
            text_button(p, "add-mac-open", &format!("Open the setting on {}", mac.name), false).key(format!("add-mac-open-{target}")).on_press(move |s: &mut Rundr| s.open_mac_setting(&target))
        };
        let card = col()
            .key(format!("add-mac-{target}"))
            .w_full()
            .padding(12.0)
            .gap(8.0).radius(rundr_ui::tokens::radius::CONTROL)
            .fill(c.danger.alpha(0.08))
            .child(text(format!("{} is a Mac: allow its folders once", mac.name)).font(UI_MED).color(p.text))
            .child(
                text("macOS asks on the Mac\u{2019}s own screen before an agent reads Desktop, Documents or Downloads, and waits until someone answers. Give herdr-core Full Disk Access there and it never asks again: in the list, press + and pick this file:")
                    .font(SMALL)
                    .color(p.muted)
                    .wrap(),
            )
            .child(row().w_full().px(8.0).py(4.0).radius(rundr_ui::tokens::radius::SMALL).fill(p.layer2).child(text(mac.core).font(SMALL).color(p.text).wrap()))
            .child(row().gap(8.0).center_y().child(go).children(opened.then(|| text("It\u{2019}s open on the Mac\u{2019}s screen.").font(SMALL).color(p.faint))));
        out.push(col().key(format!("add-mac-slot-{target}")).w_full().pb(8.0).child(card));
    }
    out
}

/// A group's title in the body of a dialog: OpenCode's list header (12 faint), `top` below what is above it.
fn heading(p: &Pal, key: &str, label: &str, top: f32) -> El {
    row().key(key.to_owned()).w_full().pt(top).pb(6.0).child(text(label.to_owned()).font(popover::HEADER).color(p.faint))
}

fn add_machine(s: &Rundr, p: &'static Pal) -> Vec<El> {
    let reading = rundr_ui::loading::held("add-reading", s.machine_add.hosts.is_none());
    let hosts: Vec<El> = match &s.machine_add.hosts {
        None => vec![rundr_ui::skeleton::list(p, "add-reading", 3, space::H_LIST, space::S4, true)],
        Some(_) if reading => vec![rundr_ui::skeleton::list(p, "add-reading", 3, space::H_LIST, space::S4, true)],
        Some(list) => list
            .iter()
            .flat_map(|h| {
                let line = row()
                    .key(format!("add-row-{}", h.alias))
                    .w_full()
                    .h(space::H_LIST)
                    .px(8.0)
                    .gap(space::S4)
                    .center_y().radius(rundr_ui::tokens::radius::CONTROL)
                    .hover(p.hover)
                    .child(rune::icon(&ic::SERVER, 16.0).color(p.icon_muted))
                    .child(text(h.alias.clone()).font(UI_MED).color(p.text))
                    .child(text(h.sub()).font(UI).color(p.faint).truncate_fade().grow(1.0).shrink())
                    .child(add_state(s, p, &h.alias));
                std::iter::once(line).chain(add_notes(s, p, &h.alias))
            })
            .collect(),
    };
    let typed = s.machine_add.input.text.trim().to_owned();
    let listed: std::collections::HashSet<&str> = s.machine_add.hosts.iter().flatten().map(|h| h.alias.as_str()).collect();
    let input = TextInput::new(&s.machine_add.input)
        .placeholder("user@host")
        .label("How ssh reaches the machine")
        .on_edit(|s: &mut Rundr| &mut s.machine_add.input)
        .on_key(|s: &mut Rundr, ev: &KeyEvent, _tx: &mut Tx| s.prompt_key(ev))
        .on_submit(|s: &mut Rundr, _tx: &mut Tx| {
            let target = s.machine_add.input.text.to_owned();
            s.add_machine(&target);
        })
        .build(kit(p))
        .key("add-input");
    let off = typed.is_empty() || s.machine_add.targets.get(&typed).is_some_and(State::busy);
    // "Add machine" is the dialog's one filled button, in its footer; it reads as off until something is typed.
    let go = if off {
        dialog::primary_off(p, "add-typed", "Add machine")
    } else {
        primary(p, "add-typed", "Add machine", |s: &mut Rundr, _tx: &mut Tx| {
            let target = s.machine_add.input.text.to_owned();
            s.add_machine(&target);
        })
    };
    let body = col()
        .key("add-machine-body")
        .w_full()
        .child(text("A VPS, a Mac mini, a box at home: rundr reaches it over ssh, and agents there keep running while your laptop sleeps.").font(SMALL).color(p.muted).wrap())
        .child(heading(p, "add-h-config", if s.machine_add.hosts.as_ref().is_some_and(Vec::is_empty) { "Your ssh config lists no hosts" } else { "From your ssh config" }, 12.0))
        .child(rundr_ui::scrolls::area(p, "add-hosts", rundr_ui::scrolls::Cue::List, col().w_full().max_h(280.0).min_h(0.0), col().w_full().children(hosts)))
        .child(heading(p, "add-h-typed", "Or type how ssh reaches it", 12.0))
        .child(row().key("add-typed-row").w_full().child(input.grow(1.0)))
        .children(match s.machine_add.targets.get(&typed) {
            Some(State::Failed { why }) if !typed.is_empty() => Some(row().key("add-typed-why").w_full().pt(6.0).child(text(why.clone()).font(SMALL).color(rundr_ui::tokens::colors(p.dark).danger_text).wrap())),
            Some(State::Adding | State::Terminal { .. } | State::Listing) if !typed.is_empty() => Some(row().key("add-typed-state").w_full().pt(8.0).justify_end().child(add_state(s, p, &typed))),
            _ => None,
        })
        // A Mac added by a typed target is in no row above: its note is here, whatever is typed now.
        .children(s.machine_add.macs().filter(|t| !listed.contains(t)).flat_map(|t| add_notes(s, p, t)));
    let spec = Spec::new("add-machine", "Add a machine", DialogSize::Normal, |s: &mut Rundr| s.cancel_overlay(Kind::AddMachine)).own_keys().body(body).button(focusable(p, cancel(p, "add-machine-close", "Close", |s: &mut Rundr| s.cancel_overlay(Kind::AddMachine)))).button(focusable(p, go));
    dialog::layer(s, p, window(s), spec)
}

// ---- confirm and prompt ------------------------------------------------------------
//
// Drawn by `views::dialogs` (OpenCode's `DialogSize::Normal` preset), whichever Changes view is chosen; what they do is here.

impl Rundr {
    pub(crate) fn commit_prompt(&mut self, command: &str, args: &Value, tx: &mut Tx) {
        let mut args = args.clone();
        args[if command == "terminal.colors-import" { "path" } else { "name" }] = json!(self.prompt.text.trim());
        self.finish_overlay(Kind::Prompt);
        self.run(command, args, tx);
    }

    /// Escape in the field of a dialog (the rename prompt, the typed machine): the dialog that has the field closes, whichever it is.
    pub(crate) fn prompt_key(&mut self, ev: &KeyEvent) -> bool {
        if ev.key == Key::Escape {
            self.close_overlay();
            return true;
        }
        false
    }
}

// ---- peek ------------------------------------------------------------------------

/// A terminal without a pane, over the tab: who it is and how it's doing, go to its pane (or
/// keep it as a tab of the shown space), close.
fn peek(s: &Rundr, cx: &mut Cx<Rundr>, k: &Kit, address: &str) -> [El; 2] {
    let c = &k.c;
    let rec = s.live.get(address);
    let prog = rec.map(|r| &r["program"]);
    // Named by what it is doing: its own name, else its terminal's title (when it tells something), else its program (`titles::agent_label`).
    let title = rec.and_then(|r| r["title"].as_str()).map(crate::titles::shown_title).unwrap_or_default();
    let doing = crate::titles::agent_label("", "", prog.and_then(|p| p["name"].as_str()), prog.and_then(|p| p["key"].as_str()), title);
    let name = rec.and_then(|r| r["name"].as_str().filter(|n| !n.is_empty())).or(Some(doing.as_str()).filter(|d| !d.is_empty())).unwrap_or(address).to_owned();
    let word = s.model.status(address).or_else(|| rec.and_then(|r| r["status"].as_str()).filter(|w| !w.is_empty()).map(|w| if w == "error" { "blocked" } else if w == "done" { "idle" } else { w }).map(|w| match w {
        "working" => "working",
        "blocked" => "blocked",
        _ => "idle",
    }));
    let words = |w: &str| match w {
        "working" => "working",
        "blocked" => "needs you",
        "done" => "finished",
        _ => "idle",
    };
    // Who it belongs to, as a person knows it: the tab its parent is in, else the parent's own name or program, never an id.
    let parent = rec.and_then(|r| r["parent"].as_str()).filter(|p| !p.is_empty()).and_then(|p| {
        let in_tab = s.model.pane_of(p).and_then(|pane| s.model.space_of(&pane).zip(s.model.tab_of(&pane))).map(|(sp, t)| format!("tab {}", rundr_core::model::Model::tab_name(sp, t)));
        in_tab.or_else(|| s.live.get(p).and_then(|r| r["name"].as_str().or_else(|| r["program"]["name"].as_str()).filter(|n| !n.is_empty()).map(str::to_owned)))
    });
    let home = s.model.pane_of(address).is_some();
    let addr = address.to_owned();
    let go = {
        let addr = addr.clone();
        Button::new(if home { "Go to pane" } else { "Keep as tab" })
            .variant(ButtonVariant::Neutral)
            // A second press while the tab is being made would ask for a second one.
            .disabled(!home && s.keeping.contains_key(address))
            .on_press_tx(move |s: &mut Rundr, tx: &mut Tx| {
                // Going to its pane closes the peek with the move; keeping it as a tab closes the
                // peek when the tab arrives (`apply_terminal_change`), so the card flies into it.
                if home {
                    s.finish_overlay(Kind::Peek);
                }
                s.run(if home { "pane.focus" } else { "terminal.keep" }, json!({ "terminal": addr }), tx);
            })
            .build(k)
            .key("peek-keep")
    };
    let close = IconButton::new(&ic::XMARK_SMALL).variant(IconButtonVariant::GhostMuted).label("Close peek").on_press(|s: &mut Rundr| s.cancel_overlay(Kind::Peek)).build(k).key("peek-close");
    let close = rundr_ui::widgets::tip(close, "Close peek");
    // The card's own fill with a hairline under it, no band of another grey (`SPEC.md` 2.10).
    let mut bar = row()
        .key("peek-bar")
        .w_full()
        .h(space::H_SEARCH)
        .px(space::S5)
        .gap(space::S4)
        .center_y()
        .rule_bottom(c.border_base)
        .child(match prog.and_then(|p| p["icon"].as_str()) {
            Some(icon) => super::program_icon(s, k, icon, prog.is_none_or(|p| p["tint"] != false), 16.0, c.text_base),
            None => el().size(16.0, 16.0),
        })
        .child(text(name).key("peek-name").font(k.ty.ui_medium).color(c.text_base).truncate_fade());
    // The state is its mark (`agent_mark`) and a word in the faint ink, never coloured text (`SPEC.md` 2.10).
    if let Some(w) = word {
        bar = bar.child(row().key("peek-state").gap(space::S3).center_y().child(rundr_ui::agent_mark::agent_mark(k, "peek-state", rundr_ui::agent_mark::AgentState::from_word(w).unwrap_or(rundr_ui::agent_mark::AgentState::Idle), rundr_ui::agent_mark::MarkSize::Dot).a11y_hidden()).child(text(words(w).to_owned()).font(rundr_ui::tokens::ty::UI).color(c.text_faint)));
    }
    if let Some(p) = parent {
        bar = bar.child(text(format!("from {p}")).font(rundr_ui::tokens::ty::UI).color(c.text_faint).truncate_fade());
    }
    let bar = bar.child(el().grow(1.0)).child(go).child(close);
    let key = super::super::terms::peek_key(address);
    let body = col().key("peek-body").w_full().grow(1.0).min_h(0.0).child(s.terminal_element(&key, cx, None).unwrap_or_else(|| text("Attaching\u{2026}").color(c.text_muted)));
    let size = cx.layout_size("window").unwrap_or([1000.0, 700.0]);
    // The peek window is an overlay on the ground; the terminal it holds is a raised card inside it, as a pane is. The window flies (`matched`, not cropped), so the card's own clip is safe in it.
    // The window itself is not clipped: a clip would cut the overlay's own shadow, and the card inside is 8 pt in from the corners.
    let inner = card::raised(theme::pal(k.dark)).key("peek-card").w_full().grow(1.0).min_h(0.0).child(card::clipped(col()).child(bar).child(body));
    let card = col()
        .key("peek")
        .w(rundr_ui::widgets::centred(size[0], (size[0] * 0.8).max(480.0)))
        .h(rundr_ui::widgets::centred(size[1], (size[1] * 0.8).max(320.0)))
        .padding(space::INSET)
        .radius(radius::CARD)
        .fill(c.bg_deep)
        .role("dialog")
        .label("Peek")
        .modal(true, |s: &mut Rundr| s.cancel_overlay(Kind::Peek))
        .child(inner);
    rundr_ui::widgets::modal(k, "peek", None, rundr_ui::widgets::elevate(k, card, &k.elevation.overlay))
}

