//! What's over the window: the keys help, the machines the core knows, confirm and rename
//! dialogs, the peek over the tab, and toasts.

use super::{keycaps, palette};
use crate::keys::Section;
use crate::state::{Overlay, Rundr};
use crate::{commands, theme};
use rune::{Cx, El, Key, KeyEvent, ScrollSpec, Tx, col, el, row, text};
use rune_kit::{Button, ButtonVariant, IconButton, IconButtonVariant, Keybind, Kit, TextInput};
use rune_theme_opencode::icons as ic;
use serde_json::{Value, json};

pub fn build(s: &Rundr, cx: &mut Cx<Rundr>, k: &Kit, layer: &mut Vec<El>) {
    for o in &s.overlays {
        match o {
            Overlay::Palette => palette::build(s, cx, k, layer),
            Overlay::Help => layer.push(help(s, k)),
            Overlay::Machines => layer.push(machines(s, k)),
            Overlay::Confirm { title, detail, command, args } => layer.push(confirm(k, title, detail, command, args)),
            Overlay::Prompt { title, hint, command, args } => layer.push(prompt(s, k, title, hint, command, args)),
            Overlay::Peek { address } => layer.push(peek(s, cx, k, address)),
        }
    }
    if let Some(toasts) = toasts(s, k) {
        layer.push(toasts);
    }
}

/// A scrim over the window with `card` centred; a press outside closes the overlay.
fn dialog(k: &Kit, key: &str, card: El) -> El {
    col()
        .key(format!("{key}-scrim"))
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .center()
        .fill(k.c.scrim)
        .on_press(|s: &mut Rundr| s.close_overlay())
        .child(card)
}

fn card(k: &Kit, key: &str, title: &str, width: f32) -> El {
    col()
        .key(key.to_owned())
        .w(width)
        .padding(20.0)
        .gap(12.0)
        .radius(k.radius.lg)
        .fill(k.c.surface_raised)
        .border(1.0, k.c.border_base)
        .role("dialog")
        .label(title.to_owned())
        .modal(true, |s: &mut Rundr| s.close_overlay())
        .child(text(title.to_owned()).font(k.ty.body_medium).color(k.c.text_base))
}

// ---- keys ----------------------------------------------------------------------

fn help(s: &Rundr, k: &Kit) -> El {
    let c = &k.c;
    let mut rows: Vec<El> = Vec::new();
    let mut last: Option<Section> = None;
    let mut listing = s.keymap.listing();
    listing.sort_by(|a, b| (a.0, a.2.as_str()).cmp(&(b.0, b.2.as_str())));
    for (i, (section, label, action)) in listing.into_iter().enumerate() {
        if last != Some(section) {
            last = Some(section);
            let title = if section == Section::Global { "Everywhere" } else { "In a terminal" };
            rows.push(el().key(format!("help-h-{i}")).pt(10.0).pb(2.0).child(text(title).font(k.ty.small_medium).color(c.text_faint)));
        }
        let about = if let Some(text) = action.strip_prefix("send:") {
            format!("types {text:?}")
        } else {
            action.split_once(':').map_or(action.as_str(), |(n, _)| n).to_owned().pipe_about(&action)
        };
        rows.push(
            row()
                .key(format!("help-{i}"))
                .w_full()
                .h(26.0)
                .gap(8.0)
                .center_y()
                .child(row().w(150.0).child(Keybind::new(&keycaps(&label)).build(k)))
                .child(text(about).font(k.ty.ui).color(c.text_muted).truncate().grow(1.0)),
        );
    }
    let list = col().key("help-list").w_full().h(420.0).min_h(0.0).scroll(ScrollSpec { stick_bottom: false }).children(rows);
    let mut body = card(k, "help", "Keys", 560.0).child(list);
    if !s.keys_problems.is_empty() {
        body = body.child(text(format!("keys.json: {}", s.keys_problems.join("; "))).font(k.ty.small).color(theme::status(k.dark).blocked).wrap());
    }
    body = body.child(text("Override them in keys.json in rundr's folder (herdr-app's format).").font(k.ty.small).color(c.text_faint));
    dialog(k, "help", body)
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

fn machines(s: &Rundr, k: &Kit) -> El {
    let c = &k.c;
    let st = theme::status(k.dark);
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
                .child(el().size(8.0, 8.0).radius(4.0).fill(if connected { theme::color(0x3fae6a) } else { c.text_faint }))
                .child(
                    col()
                        .grow(1.0)
                        .min_w(0.0)
                        .gap(2.0)
                        .child(text(name.clone().unwrap_or_else(|| "This computer".into())).font(k.ty.ui_medium).color(c.text_base))
                        .child(text(detail).font(k.ty.small).color(c.text_muted).wrap()),
                )
                .child(text(state.replace('_', " ")).font(k.ty.small).color(if connected { c.text_muted } else { st.blocked })),
        );
    }
    let body = card(k, "machines", "Machines", 520.0)
        .child(col().key("machines-list").w_full().children(rows))
        .child(text("Add a machine from a terminal: hc machine add <name> <ssh target>. rundr shows the ones the core knows.").font(k.ty.small).color(c.text_faint).wrap())
        .child(row().justify_end().child(Button::new("Close").variant(ButtonVariant::Neutral).on_press(|s: &mut Rundr| s.close_overlay()).build(k).key("machines-close")));
    dialog(k, "machines", body)
}

// ---- confirm and prompt ------------------------------------------------------------

fn confirm(k: &Kit, title: &str, detail: &str, command: &str, args: &Value) -> El {
    let (command, args) = (command.to_owned(), args.clone());
    let body = card(k, "confirm", title, 400.0)
        .child(text(detail.to_owned()).font(k.ty.ui).color(k.c.text_muted).wrap())
        .child(
            row()
                .gap(8.0)
                .justify_end()
                .child(Button::new("Cancel").variant(ButtonVariant::Ghost).on_press(|s: &mut Rundr| s.close_overlay()).build(k).key("confirm-cancel"))
                .child(
                    Button::new("Close it")
                        .variant(ButtonVariant::Contrast)
                        .on_press_tx(move |s: &mut Rundr, tx: &mut Tx| {
                            s.close_overlay();
                            s.run(&command, args.clone(), tx);
                        })
                        .build(k)
                        .key("confirm-ok"),
                ),
        );
    dialog(k, "confirm", body)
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

fn prompt(s: &Rundr, k: &Kit, title: &str, hint: &str, command: &str, args: &Value) -> El {
    let (command, args) = (command.to_owned(), args.clone());
    let input = TextInput::new(&s.prompt)
        .placeholder(hint.to_owned())
        .label(title.to_owned())
        .on_edit(|s: &mut Rundr| &mut s.prompt)
        .on_key(|s: &mut Rundr, ev: &KeyEvent, _tx: &mut Tx| s.prompt_key(ev))
        .on_submit(move |s: &mut Rundr, tx: &mut Tx| s.commit_prompt(&command, &args, tx))
        .build(k)
        .key("prompt-input");
    dialog(k, "prompt", card(k, "prompt", title, 380.0).child(input).child(text(hint.to_owned()).font(k.ty.small).color(k.c.text_faint)))
}

// ---- peek ------------------------------------------------------------------------

/// A terminal without a pane, over the tab: who it is and how it's doing, go to its pane (or
/// keep it as a tab of the shown space), close.
fn peek(s: &Rundr, cx: &mut Cx<Rundr>, k: &Kit, address: &str) -> El {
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
            .on_press_tx(move |s: &mut Rundr, tx: &mut Tx| {
                s.close_overlay();
                s.run(if home { "pane.focus" } else { "terminal.keep" }, json!({ "terminal": addr }), tx);
            })
            .build(k)
            .key("peek-keep")
    };
    let close = IconButton::new(&ic::XMARK_SMALL).variant(IconButtonVariant::GhostMuted).label("Close peek").on_press(|s: &mut Rundr| s.close_overlay()).build(k).key("peek-close");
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
        .w((size[0] * 0.8).max(480.0))
        .h((size[1] * 0.8).max(320.0))
        .radius(k.radius.lg)
        .clip_rounded(k.radius.lg)
        .fill(c.bg_base)
        .border(1.0, c.border_base)
        .role("dialog")
        .label("Peek")
        .modal(true, |s: &mut Rundr| s.close_overlay())
        .child(bar)
        .child(body);
    dialog(k, "peek", card)
}

// ---- toasts ------------------------------------------------------------------------

fn toasts(s: &Rundr, k: &Kit) -> Option<El> {
    if s.toasts.is_empty() {
        return None;
    }
    let c = &k.c;
    let st = theme::status(k.dark);
    let rows = s.toasts.iter().map(|t| {
        let id = t.id;
        let agent = t.agent.clone();
        let mut r = col()
            .key(format!("toast-{id}"))
            .w(340.0)
            .padding(12.0)
            .gap(2.0)
            .radius(k.radius.md)
            .fill(c.surface_raised)
            .border(1.0, if t.error { st.blocked.alpha(0.6) } else { c.border_base })
            .role("status")
            .label(t.title.clone())
            .child(text(t.title.clone()).font(k.ty.ui_medium).color(c.text_base).wrap());
        if !t.body.is_empty() {
            r = r.child(text(t.body.clone()).font(k.ty.small).color(c.text_muted).wrap());
        }
        r.on_press_tx(move |s: &mut Rundr, tx: &mut Tx| {
            s.toasts.retain(|t| t.id != id);
            if let Some(a) = &agent {
                s.run("agent.focus", json!({ "terminal": a }), tx);
            }
        })
    });
    Some(col().key("toasts").pin(None, Some(52.0), Some(16.0), None).gap(8.0).children(rows))
}
