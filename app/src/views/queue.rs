//! The person's queue for one agent as a small dialog (`crate::automations::queue`): the messages in the order they go, each with where it came from, when it expires, and Edit, Send now and Remove. The
//! list has the keyboard: Up and Down move, Alt+Up and Alt+Down move the message, Enter or `e` edits, `s` sends it now, Delete removes it, Escape closes.

use opencode_ui::dialog::DialogSize;
use rundr_ui::tokens::ty;
use opencode_ui::palette::{Pal, kit};
use opencode_ui::style::UI;
use rune::{El, Key, KeyEvent, Tx, col, row, text};
use rundr_ui::dialog::{self, Spec};
use rundr_ui::send_line;

use crate::automations::QueueAct;
use crate::state::Rundr;
use crate::views::dialogs::window;

/// "expires in 23 h", "expires in 40 min".
fn expires(at: i64, now: i64) -> String {
    let left = (at - now).max(0) / 60_000;
    if left >= 90 { format!("expires in {} h", (left + 30) / 60) } else { format!("expires in {} min", left.max(1)) }
}

/// The dialog, or nothing when none is open.
pub fn dialog(s: &Rundr, p: &'static Pal) -> Vec<El> {
    let Some(q) = &s.delivery.queue else { return Vec::new() };
    let k = kit(p);
    let items = s.queue_items();
    let now = rundr_service::system_now();
    let rows: Vec<El> = items
        .iter()
        .enumerate()
        .map(|(n, item)| {
            let here = n == q.active;
            // A message starts with the space's name in brackets, as the agent will read it: the row is the message alone, and the space is in the line under it.
            let line = item.text.lines().next().unwrap_or_default();
            let (space, first) = match line.strip_prefix('[').and_then(|rest| rest.split_once("] ")) {
                Some((space, rest)) => (Some(space), rest.to_owned()),
                None => (None, line.to_owned()),
            };
            let place = if n == 0 { "next".to_owned() } else { rundr_change::sends::ordinal(n + 1) };
            let from = item.from_words();
            // The line under the message says where it stands and where it came from; when it expires is in the row's tooltip with the whole message, which the list cuts.
            let facts = [Some(place), space.map(str::to_owned), Some(from)].into_iter().flatten().collect::<Vec<_>>().join(" \u{b7} ");
            let whole = format!("{}\n{facts} \u{b7} {}", item.text.trim(), expires(item.expires, now));
            let act = |key: String, label: &str| send_line::act(k, &key, label);
            let buttons = row()
                .gap(4.0)
                .center_y()
                .child(act(format!("queue-edit-{n}"), "Edit").on_press_tx(move |s: &mut Rundr, tx: &mut Tx| s.queue_edit(n, tx)))
                .child(act(format!("queue-now-{n}"), "Send now").on_press_tx(move |s: &mut Rundr, tx: &mut Tx| s.queue_do(n, QueueAct::SendNow, tx)))
                .child(act(format!("queue-remove-{n}"), "Remove").on_press_tx(move |s: &mut Rundr, tx: &mut Tx| s.queue_do(n, QueueAct::Remove, tx)));
            row()
                .key(format!("queue-row-{n}"))
                .w_full()
                .px(8.0)
                .py(6.0)
                .gap(8.0)
                .center_y()
                .radius(rundr_ui::tokens::radius::CONTROL)
                .fill(if here { p.row_active } else { rune::Color::TRANSPARENT })
                .hover(p.row_active)
                .role("listitem")
                .label(format!("{first}, {facts}"))
                .help(whole)
                .child(col().grow(1.0).shrink().min_w(0.0).gap(2.0).child(text(first).font(UI).color(p.text).single_line().truncate_fade().key(format!("queue-text-{n}"))).child(text(facts).font(ty::UI_SMALL).color(p.muted).single_line().truncate_fade().key(format!("queue-facts-{n}"))))
                .child(buttons)
                .on_press(move |s: &mut Rundr| s.queue_select(n))
        })
        .collect();
    let list = if rows.is_empty() {
        col().key("queue-list").w_full().child(text("Nothing is queued.".to_owned()).font(UI).color(p.muted).key("queue-none"))
    } else {
        col().key("queue-list").w_full().gap(2.0).role("list").focusable(true).autofocus().on_key(|s: &mut Rundr, ev: &KeyEvent, tx: &mut Tx| queue_key(s, ev, tx)).children(rows)
    };
    let hint = format!("Sent one at a time, in this order, each when {} is idle. Nothing is sent until then.", q.agent);
    let keys = rundr_ui::widgets::key_line(p, "queue-keys", &[("Alt+Up", "move up"), ("Alt+Down", "down"), ("Enter", "edit"), ("S", "send"), ("Delete", "remove")], rundr_ui::tokens::On::LAYER1);
    let title = format!("Queued for {}", q.agent);
    let spec = Spec::new("queue", title, DialogSize::Normal, |s: &mut Rundr| s.queue_close())
        .own_keys()
        .body(col().key("queue-body").w_full().gap(8.0).child(list).child(text(hint).font(ty::NOTE).color(p.faint).wrap().w_full().key("queue-hint")).child(keys));
    dialog::layer(s, p, window(s), spec)
}

/// The list's keys: whether the key was its own.
fn queue_key(s: &mut Rundr, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let Some(active) = s.delivery.queue.as_ref().map(|q| q.active) else { return false };
    let plain = !ev.mods.cmd && !ev.mods.ctrl && !ev.mods.logo && !ev.mods.shift;
    match ev.key {
        Key::Up if plain && ev.mods.alt => s.queue_do(active, QueueAct::Up, tx),
        Key::Down if plain && ev.mods.alt => s.queue_do(active, QueueAct::Down, tx),
        Key::Up if plain => s.queue_select(active.saturating_sub(1)),
        Key::Down if plain => s.queue_select(active + 1),
        Key::Enter if plain && !ev.mods.alt => s.queue_edit(active, tx),
        Key::Text(ref t) if plain && !ev.mods.alt && t.eq_ignore_ascii_case("e") => s.queue_edit(active, tx),
        Key::Text(ref t) if plain && !ev.mods.alt && t.eq_ignore_ascii_case("s") => s.queue_do(active, QueueAct::SendNow, tx),
        Key::Delete | Key::Backspace if plain && !ev.mods.alt => s.queue_do(active, QueueAct::Remove, tx),
        _ => return false,
    }
    true
}
