//! What's over the window: the keys help, the machines the core knows, confirm and rename
//! dialogs and the peek over the tab. Dialogs are the kit's.

use super::{keycaps, palette};
use crate::keys::Section;
use crate::machine_add::Progress;
use crate::state::{Overlay, Rundr};
use crate::{commands, theme};
use rune::{Cx, El, Key, KeyEvent, ScrollSpec, Tx, col, el, row, text};
use rune_kit::{Button, ButtonVariant, ControlSize, Dialog, IconButton, IconButtonVariant, Keybind, Kit, TextInput};
use crate::change::layout;
use rune_theme_opencode::icons as ic;
use serde_json::{Value, json};

pub fn build(s: &Rundr, cx: &mut Cx<Rundr>, k: &Kit, layer: &mut Vec<El>) {
    for o in &s.overlays {
        match o {
            Overlay::Palette => palette::build(s, cx, k, layer),
            Overlay::Help => help(s, k, layer),
            Overlay::Machines => machines(s, k, layer),
            Overlay::AddMachine => add_machine(s, k, layer),
            Overlay::Confirm { title, detail, action, command, args } => confirm(k, title, detail, action, command, args, layer),
            Overlay::Prompt { title, hint, command, args } => prompt(s, k, title, hint, command, args, layer),
            Overlay::Instructions { repo_key, name } => crate::change::instructions::dialog(s, k, repo_key, name, layer),
            Overlay::SendReview => crate::change::sendview::build(s, k, cx.layout_size("window").map_or(700.0, |size| size[1]), layer),
            Overlay::Peek { address } => layer.extend(peek(s, cx, k, address)),
        }
    }
}

/// A kit dialog titled `title` over the window; Escape, the close button and a press outside close it.
pub(super) fn dialog(key: &str, title: &str, width: f32) -> Dialog {
    Dialog::new(key, title).width(width).open(true).on_close(|s: &mut Rundr| s.close_overlay())
}

// ---- keys ----------------------------------------------------------------------

/// One line of the keys help: the keys as caps, and what they do.
fn help_row(k: &Kit, key: String, keys: &str, about: String) -> El {
    let c = &k.c;
    row()
        .key(key)
        .w_full()
        .h(26.0)
        .gap(8.0)
        .center_y()
        .child(row().w(150.0).child(Keybind::new(&keycaps(keys)).build(k)))
        .child(text(about).font(k.ty.ui).color(c.text_muted).truncate().grow(1.0))
}

fn help_heading(k: &Kit, key: String, title: &str) -> El {
    el().key(key).pt(10.0).pb(2.0).child(text(title.to_owned()).font(k.ty.small_medium).color(k.c.text_faint))
}

/// The keys help: "Everywhere" first (the window's chords, then the change view's keys that mean the same in every mode: one list), then what is
/// only a terminal's, then the keys that are one mode's own (Review's, the Walkthrough's, the Overview's), from the table the view's dispatch is
/// built on (`change::grammar`).
fn help(s: &Rundr, k: &Kit, layer: &mut Vec<El>) {
    let c = &k.c;
    let mut rows: Vec<El> = Vec::new();
    let mut listing = s.keymap.listing();
    listing.sort_by(|a, b| (a.0, a.2.as_str()).cmp(&(b.0, b.2.as_str())));
    let about_of = |action: &str| {
        if let Some(text) = action.strip_prefix("send:") { format!("types {text:?}") } else { action.split_once(':').map_or(action, |(n, _)| n).to_owned().pipe_about(action) }
    };
    let groups = crate::change::grammar::groups(&crate::change::grammar::rows_for(&s.keymap, s.changes_next()));
    rows.push(help_heading(k, "help-h-everywhere".into(), "Everywhere"));
    for (i, (_, label, action)) in listing.iter().enumerate().filter(|(_, (section, ..))| *section == Section::Global) {
        rows.push(help_row(k, format!("help-{i}"), label, about_of(action)));
    }
    for (n, (keys, about)) in groups.everywhere.iter().enumerate() {
        rows.push(help_row(k, format!("help-key-{n}"), keys, (*about).to_owned()));
    }
    if listing.iter().any(|(section, ..)| *section == Section::Terminal) {
        rows.push(help_heading(k, "help-h-terminal".into(), "In a terminal"));
    }
    for (i, (_, label, action)) in listing.iter().enumerate().filter(|(_, (section, ..))| *section == Section::Terminal) {
        rows.push(help_row(k, format!("help-{i}"), label, about_of(action)));
    }
    let mut n = groups.everywhere.len();
    for (mode, list) in &groups.modes {
        if list.is_empty() {
            continue;
        }
        rows.push(help_heading(k, format!("help-h-{}", mode.to_lowercase()), &format!("In {}", if *mode == "Walkthrough" { "the Walkthrough" } else if *mode == "Overview" { "the Overview" } else { mode })));
        for (keys, about) in list {
            rows.push(help_row(k, format!("help-key-{n}"), keys, (*about).to_owned()));
            n += 1;
        }
    }
    let list = crate::change::fence::body(s, "help-list", rows).h(420.0).px(16.0);
    let mut notes = col().key("help-notes").w_full().px(16.0).py(12.0).gap(6.0);
    if !s.keys_problems.is_empty() {
        notes = notes.child(text(format!("keys.json: {}", s.keys_problems.join("; "))).font(k.ty.small).color(c.danger.fg).wrap());
    }
    notes = notes.child(text("Override them in keys.json in rundr\u{2019}s folder (herdr-app\u{2019}s format).").font(k.ty.small).color(c.text_faint));
    // Not a key, so not in the lists above: the one thing of the change view that asks a model and can replace a file.
    notes = notes.child(text("Making a walkthrough has no key: use Generate walkthrough in the change view or in the palette.").font(k.ty.small).color(c.text_faint).key("help-generate").wrap());
    dialog("help", "Keys", 560.0).fit().child(crate::change::fence::fenced([], list, Some(notes))).build(k, layer);
}

trait AboutExt {
    fn pipe_about(self, action: &str) -> String;
}

impl AboutExt for String {
    /// The command's name with what its shorthand says: `pane.split` right.
    fn pipe_about(self, action: &str) -> String {
        match commands::parse_action(action) {
            Ok((c, args)) => {
                let arg = args.as_object().and_then(|o| o.values().next()).map(|v| v.to_string().trim_matches('"').to_owned());
                match arg {
                    Some(a) => format!("{} {a}", c.name),
                    None => c.name.to_owned(),
                }
            }
            Err(_) => self,
        }
    }
}

// ---- machines --------------------------------------------------------------------

fn machines(s: &Rundr, k: &Kit, layer: &mut Vec<El>) {
    let c = &k.c;
    let mut rows: Vec<El> = Vec::new();
    let mut names: Vec<Option<String>> = vec![None];
    names.extend(s.documents.keys().filter(|m| !m.is_empty()).map(|m| Some(m.clone())));
    for m in s.machines.iter().filter_map(|m| m["name"].as_str()) {
        if !names.iter().any(|n| n.as_deref() == Some(m)) {
            names.push(Some(m.to_owned()));
        }
    }
    for (i, name) in names.iter().enumerate() {
        let key = name.clone().unwrap_or_default();
        let slot = s.documents.get(&key);
        let state = name.as_ref().and_then(|n| s.machines.iter().find(|m| m["name"] == n.as_str()).and_then(|m| m["state"].as_str())).unwrap_or("connected");
        let connected = state == "connected";
        let layout = slot.map(|sl| sl.layout()).unwrap_or("unavailable");
        let spaces = s.model.spaces.iter().filter(|sp| sp.machine == *name).count();
        let detail = match slot.and_then(|sl| sl.error.clone()) {
            Some(e) if !connected || layout != "ready" => e,
            _ => format!("layout {layout} \u{b7} {spaces} space{}", if spaces == 1 { "" } else { "s" }),
        };
        rows.push(
            row()
                .key(format!("machine-row-{i}"))
                .w_full()
                .py(8.0)
                .gap(10.0)
                .center_y()
                .child(el().size(8.0, 8.0).radius(4.0).fill(if connected { c.success.fg } else { c.text_faint }))
                .child(
                    col()
                        .grow(1.0)
                        .min_w(0.0)
                        .gap(2.0)
                        .child(text(name.clone().unwrap_or_else(|| "This computer".into())).font(k.ty.ui_medium).color(c.text_base))
                        .child(text(detail).font(k.ty.small).color(c.text_muted).wrap()),
                )
                .child(text(state.replace('_', " ")).font(k.ty.small).color(if connected { c.text_muted } else { c.danger.fg })),
        );
    }
    let body = col()
        .key("machines-body")
        .w_full()
        .px(16.0)
        .pb(16.0)
        .gap(12.0)
        .child(col().key("machines-list").w_full().children(rows))
        .child(row().justify_end().child(Button::new("Add machine").variant(ButtonVariant::Neutral).on_press_tx(|s: &mut Rundr, tx: &mut Tx| s.run("machine.add", Value::Null, tx)).build(k).key("machines-add")));
    dialog("machines", "Machines", 520.0).fit().child(body).build(k, layer);
}

// ---- add a machine -----------------------------------------------------------------

/// The right end of a host's row: where adding it stands.
fn add_state(s: &Rundr, k: &Kit, target: &str) -> El {
    let c = &k.c;
    let st = theme::status(k.dark);
    let key = |what: &str| format!("add-{what}-{target}");
    if crate::machine_add::is_added(&s.machines, target) {
        return row().key(key("done")).gap(5.0).center_y().child(rune::icon(&ic::CHECK, 13.0).color(c.success.fg)).child(text("Added").font(k.ty.small).color(c.success.fg));
    }
    match s.machine_add.progress.get(target) {
        Some(Progress::Adding) => row().key(key("adding")).gap(6.0).center_y().child(rune_kit::Spinner::new().size(12.0).color(st.working).build(k)).child(text("Connecting").font(k.ty.small).color(c.text_muted)),
        Some(Progress::Terminal(address)) => {
            let address = address.clone();
            row().key(key("terminal")).gap(8.0).center_y().child(text("Waiting in its terminal").font(k.ty.small).color(st.blocked)).child(
                Button::new("Open")
                    .variant(ButtonVariant::Ghost)
                    .control_size(ControlSize::Small)
                    .on_press_tx(move |s: &mut Rundr, tx: &mut Tx|  s.run("terminal.peek", json!({ "terminal": address }), tx))
                    .build(k)
                    .key(key("open")),
            )
        }
        _ => {
            let target = target.to_owned();
            Button::new("Add").variant(ButtonVariant::Neutral).control_size(ControlSize::Small).on_press(move |s: &mut Rundr| s.add_machine(&target)).build(k).key(key("press"))
        }
    }
}

/// What went wrong with a target, under its row, and the note a Mac that was added gets.
fn add_notes(s: &Rundr, k: &Kit, target: &str) -> Vec<El> {
    let (c, st) = (&k.c, theme::status(k.dark));
    let mut out = Vec::new();
    if let Some(Progress::Failed(why)) = s.machine_add.progress.get(target) {
        out.push(col().key(format!("add-why-{target}")).w_full().px(35.0).pb(6.0).child(text(why.clone()).font(k.ty.small).color(st.blocked).wrap()));
    }
    if let Some(mac) = s.machine_add.macs.get(target) {
        let opened = s.machine_add.opened.contains(target);
        let go = {
            let target = target.to_owned();
            {
                let key = format!("add-mac-open-{target}");
                Button::new(format!("Open the setting on {}", mac.name)).variant(ButtonVariant::Neutral).on_press(move |s: &mut Rundr| s.open_mac_setting(&target)).build(k).key(key)
            }
        };
        let card = col()
            .key(format!("add-mac-{target}"))
            .w_full()
            .padding(12.0)
            .gap(8.0)
            .radius(k.radius.lg)
            .fill(st.blocked.alpha(0.08))
            .border(1.0, st.blocked.alpha(0.25))
            .child(text(format!("{} is a Mac: allow its folders once", mac.name)).font(k.ty.ui_medium).color(c.text_base))
            .child(
                text("macOS asks on the Mac\u{2019}s own screen before an agent reads Desktop, Documents or Downloads, and waits until someone answers. Give herdr-core Full Disk Access there and it never asks again: in the list, press + and pick this file:")
                    .font(k.ty.small)
                    .color(c.text_muted)
                    .wrap(),
            )
            .child(row().w_full().px(8.0).py(4.0).radius(k.radius.md).fill(c.bg_deep).border(1.0, c.border_weak).child(text(mac.core.clone()).font(k.ty.small).color(c.text_base).wrap()))
            .child(row().gap(8.0).center_y().child(go).children(opened.then(|| text("It\u{2019}s open on the Mac\u{2019}s screen.").font(k.ty.small).color(c.text_faint))));
        out.push(col().key(format!("add-mac-slot-{target}")).w_full().px(10.0).pb(8.0).child(card));
    }
    out
}

fn add_machine(s: &Rundr, k: &Kit, layer: &mut Vec<El>) {
    let c = &k.c;
    let hosts: Vec<El> = match &s.machine_add.hosts {
        None => vec![text("Reading ~/.ssh/config\u{2026}").key("add-reading").font(k.ty.small).color(c.text_faint)],
        Some(list) => list
            .iter()
            .flat_map(|h| {
                let line = row()
                    .key(format!("add-row-{}", h.alias))
                    .w_full()
                    .h(40.0)
                    .px(10.0)
                    .gap(10.0)
                    .center_y()
                    .radius(k.radius.lg)
                    .hover(c.hover)
                    .child(rune::icon(&ic::SERVER, 15.0).color(c.icon_muted))
                    .child(text(h.alias.clone()).font(k.ty.ui).color(c.text_base))
                    .child(text(h.sub()).font(k.ty.small).color(c.text_faint).truncate().grow(1.0).shrink())
                    .child(add_state(s, k, &h.alias));
                std::iter::once(line).chain(add_notes(s, k, &h.alias))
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
        .build(k)
        .key("add-input");
    let go = Button::new("Add")
        .variant(ButtonVariant::Submit)
        .disabled(typed.is_empty() || matches!(s.machine_add.progress.get(&typed), Some(Progress::Adding)))
        .on_press(|s: &mut Rundr| {
            let target = s.machine_add.input.text.to_owned();
            s.add_machine(&target);
        })
        .build(k)
        .key("add-typed");
    let heading = |key: &str, label: &str|  row().key(key.to_owned()).w_full().pt(14.0).pb(6.0).child(text(label.to_owned()).font(k.ty.small_medium).color(c.text_faint));
    let body = col()
        .key("add-machine-body")
        .w_full()
        .px(16.0)
        .pb(16.0)
        .child(text("A VPS, a Mac mini, a box at home: rundr reaches it over ssh, and agents there keep running while your laptop sleeps.").font(k.ty.small).color(c.text_muted).wrap())
        .child(heading("add-h-config", if s.machine_add.hosts.as_ref().is_some_and(Vec::is_empty) { "Your ssh config lists no hosts" } else { "From your ssh config" }))
        .child(col().key("add-hosts").w_full().max_h(280.0).min_h(0.0).scroll(ScrollSpec { stick_bottom: false }).children(hosts))
        .child(heading("add-h-typed", "Or type how ssh reaches it"))
        .child(row().key("add-typed-row").w_full().gap(8.0).center_y().child(input.grow(1.0)).child(go))
        .children(match s.machine_add.progress.get(&typed) {
            Some(Progress::Failed(why)) if !typed.is_empty() => Some(row().key("add-typed-why").w_full().pt(6.0).child(text(why.clone()).font(k.ty.small).color(theme::status(k.dark).blocked).wrap())),
            Some(Progress::Adding | Progress::Terminal(_)) if !typed.is_empty() => Some(row().key("add-typed-state").w_full().pt(8.0).justify_end().child(add_state(s, k, &typed))),
            _ => None,
        })
        // A Mac added by a typed target is in no row above: its note is here, whatever is typed now.
        .children(s.machine_add.macs.keys().filter(|t| !listed.contains(t.as_str())).flat_map(|t| add_notes(s, k, t)));
    dialog("add-machine", "Add a machine", 520.0).fit().child(body).build(k, layer);
}

// ---- confirm and prompt ------------------------------------------------------------

fn confirm(k: &Kit, title: &str, detail: &str, action: &str, command: &str, args: &Value, layer: &mut Vec<El>) {
    let (command, args) = (command.to_owned(), args.clone());
    let body = col()
        .key("confirm-body")
        .w_full()
        .px(layout::dialog::PAD)
        .pb(layout::dialog::PAD)
        .gap(layout::dialog::PAD)
        .child(text(detail.to_owned()).font(k.ty.ui).color(k.c.text_muted).wrap())
        .child(
            row()
                .gap(layout::space::SM)
                .justify_end()
                // The dialog opens on Cancel, not on its close button (the first control in it) and never on the Danger button: Enter keeps things.
                .child(Button::new("Cancel").variant(ButtonVariant::Neutral).on_press(|s: &mut Rundr| s.close_overlay()).build(k).key("confirm-cancel").autofocus())
                .child(
                    Button::new(action.to_owned())
                        .variant(ButtonVariant::Danger)
                        .on_press_tx(move |s: &mut Rundr, tx: &mut Tx| {
                            s.close_overlay();
                            s.run(&command, args.clone(), tx);
                        })
                        .build(k)
                        .key("confirm-ok"),
                ),
        );
    dialog("confirm", title, layout::dialog::S).fit().child(body).build(k, layer);
}

impl Rundr {
    fn commit_prompt(&mut self, command: &str, args: &Value, tx: &mut Tx) {
        let mut args = args.clone();
        args["name"] = json!(self.prompt.text.trim());
        self.close_overlay();
        self.run(command, args, tx);
    }

    fn prompt_key(&mut self, ev: &KeyEvent) -> bool {
        if ev.key == Key::Escape {
            self.close_overlay();
            return true;
        }
        false
    }
}

fn prompt(s: &Rundr, k: &Kit, title: &str, hint: &str, command: &str, args: &Value, layer: &mut Vec<El>) {
    let (command, args) = (command.to_owned(), args.clone());
    let input = TextInput::new(&s.prompt)
        .placeholder(hint.to_owned())
        .label(title.to_owned())
        .on_edit(|s: &mut Rundr| &mut s.prompt)
        .on_key(|s: &mut Rundr, ev: &KeyEvent, _tx: &mut Tx| s.prompt_key(ev))
        .on_submit(move |s: &mut Rundr, tx: &mut Tx| s.commit_prompt(&command, &args, tx))
        .build(k)
        .key("prompt-input");
    let body = col().key("prompt-body").w_full().px(16.0).pb(16.0).gap(8.0).child(input).child(text(hint.to_owned()).font(k.ty.small).color(k.c.text_faint));
    dialog("prompt", title, 380.0).fit().child(body).build(k, layer);
}

// ---- peek ------------------------------------------------------------------------

/// A terminal without a pane, over the tab: who it is and how it's doing, go to its pane (or
/// keep it as a tab of the shown space), close.
fn peek(s: &Rundr, cx: &mut Cx<Rundr>, k: &Kit, address: &str) -> [El; 2] {
    let c = &k.c;
    let st = theme::status(k.dark);
    let rec = s.live.get(address);
    let prog = rec.map(|r| &r["program"]);
    let name = rec
        .and_then(|r| r["name"].as_str().filter(|n| !n.is_empty()))
        .or_else(|| prog.and_then(|p| p["name"].as_str()))
        .unwrap_or(address)
        .to_owned();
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
    let parent = rec.and_then(|r| r["parent"].as_str()).filter(|p| !p.is_empty()).and_then(|p| s.live.get(p).map(|r| r["name"].as_str().filter(|n| !n.is_empty()).unwrap_or(p).to_owned()));
    let home = s.model.pane_of(address).is_some();
    let addr = address.to_owned();
    let go = {
        let addr = addr.clone();
        Button::new(if home { "\u{2197} go to" } else { "\u{2197} keep as tab" })
            .variant(ButtonVariant::Neutral)
            // A second press while the tab is being made would ask for a second one.
            .disabled(!home && s.keeping.contains_key(address))
            .on_press_tx(move |s: &mut Rundr, tx: &mut Tx| {
                // Going to its pane closes the peek with the move; keeping it as a tab closes the
                // peek when the tab arrives (`apply_terminal_change`), so the card flies into it.
                if home {
                    s.close_overlay();
                }
                s.run(if home { "pane.focus" } else { "terminal.keep" }, json!({ "terminal": addr }), tx);
            })
            .build(k)
            .key("peek-keep")
    };
    let close = IconButton::new(&ic::XMARK_SMALL).variant(IconButtonVariant::GhostMuted).label("Close peek").on_press(|s: &mut Rundr| s.close_overlay()).build(k).key("peek-close");
    let close = super::tip(close, "Close peek");
    let mut bar = row()
        .key("peek-bar")
        .w_full()
        .h(40.0)
        .px(12.0)
        .gap(8.0)
        .center_y()
        .fill(c.surface_base)
        .border_sides([0.0, 0.0, 0.0, 1.0], c.border_weak)
        .child(match prog.and_then(|p| p["icon"].as_str()) {
            Some(icon) => super::program_icon(s, k, icon, prog.is_none_or(|p| p["tint"] != false), 16.0, c.text_base),
            None => el().size(16.0, 16.0),
        })
        .child(text(name).key("peek-name").font(k.ty.ui_medium).color(c.text_base).truncate());
    if let Some(w) = word {
        bar = bar.child(text(words(w).to_owned()).key("peek-state").font(k.ty.small).color(st.of(w)));
    }
    if let Some(p) = parent {
        bar = bar.child(text(format!("from {p}")).font(k.ty.small).color(c.text_faint).truncate());
    }
    let bar = bar.child(el().grow(1.0)).child(go).child(close);
    let key = super::super::terms::peek_key(address);
    let body = col().key("peek-body").w_full().grow(1.0).min_h(0.0).child(s.terminal_element(&key, cx, None).unwrap_or_else(|| text("Attaching\u{2026}").color(c.text_muted)));
    let size = cx.layout_size("window").unwrap_or([1000.0, 700.0]);
    let card = col()
        .key("peek")
        .w(super::centred(size[0], (size[0] * 0.8).max(480.0)))
        .h(super::centred(size[1], (size[1] * 0.8).max(320.0)))
        .radius(k.radius.lg)
        .clip_rounded(k.radius.lg)
        .fill(c.layer_01)
        // From its pane in the tab (which leaves a hole), or into the tab it is kept as.
        .matched(s.keeping.get(address).map_or_else(|| super::main_area::flight_id(address), |tab| format!("tab-{tab}")))
        .motion(k.motion.overlay)
        .role("dialog")
        .label("Peek")
        .modal(true, |s: &mut Rundr| s.close_overlay())
        .child(bar)
        .child(body);
    super::modal(k, "peek", None, super::elevate(k, card, &k.elevation.overlay))
}

