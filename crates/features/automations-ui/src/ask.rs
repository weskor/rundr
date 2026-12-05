//! A question a script of an automation asks (`ui.pick`, `ui.input`), shown in the window's palette: the engine holds it while its run waits, every window shows it, the first answer wins. A pick is a list to
//! filter with Enter to choose (Tab ticks one of several); an input is the field. Enter answers; Escape only hides it in this window (the question stays), and "Cancel run" answers `null` for everyone (the
//! script gets `null`). A question never takes the keyboard by itself ([`sync`] says when the window opens the palette over this state) and the window closes it with the internal command `automation.ask_done`.

use opencode_ui::palette::Pal;
use opencode_ui::popover::{self, LIST, Opt};
use opencode_ui::style::UI;
use rundr_automations::asking::{Form, Item, Waiting};
use rundr_automations::engine::Command;
use rundr_automations::model::Ms;
use rundr_ui::quick_open::{EDGE, LIST_MAX, SEARCH_ROW, WIDTH, place};
use rune::{Color, El, Key, KeyEvent, TextEdit, Tx, row, text};
use serde_json::{Value, json};

use crate::{AutosHost, AutosView, Page, autos_send};

/// The question the palette shows: what the engine holds, the choices ticked so far (a pick of several) and the row the keys are on.
pub struct Ask {
    pub waiting: Waiting,
    pub ticked: Vec<String>,
    pub active: usize,
}

/// The choices that match what is typed (every one when nothing is).
pub fn shown(ask: &Ask, typed: &str) -> Vec<Item> {
    let Form::Pick { items, .. } = &ask.waiting.prompt.form else { return Vec::new() };
    let query = typed.trim().to_lowercase();
    items.iter().filter(|i| query.is_empty() || i.title.to_lowercase().contains(&query) || i.subtitle.as_deref().is_some_and(|s| s.to_lowercase().contains(&query))).cloned().collect()
}

fn row_key(n: usize) -> String {
    format!("palette-row-{n}")
}

/// How long after a person started a run in this window its question may open by itself: they are waiting for it. Later, or over another overlay, or in any other window, it is only told of.
pub const WAITED_FOR: Ms = 10_000;

/// What [`sync`] found for the window to do.
#[derive(Debug, PartialEq)]
pub enum Arrived {
    /// The question the person waits for is shown now: the window opens the palette over it.
    Open,
    /// A question waits that did not open: the window says so in a quiet notice with an Answer button (nothing takes the keyboard).
    Notice(String),
    /// The question that was shown is gone (answered in another window, timed out, its run ended, or the palette was closed by something else): the window closes the palette.
    Gone,
}

fn show(page: &mut Page, w: Waiting) {
    let start = if let Form::Input { value } = &w.prompt.form { value.clone() } else { String::new() };
    page.noticed.insert(w.id.clone());
    page.ask_edit = TextEdit::new(&start);
    page.ask_edit.focused = true;
    page.ask = Some(Ask { waiting: w, ticked: Vec::new(), active: 0 });
}

/// **A question never takes the keyboard by itself.** What the engine says waits, as the window sees it: a question is shown at once only in the window where the person started its run a few
/// seconds ago ([`WAITED_FOR`]) and nothing else is open; every other time it is told of once ([`Arrived::Notice`]) and opens when the person asks ([`open`]). One that was answered or cancelled here
/// is not shown again while the engine still lists it. One that is gone is dropped. `overlays`: whether any overlay is open, and whether the palette is.
pub(crate) fn sync_with(page: &mut Page, waiting: &[Waiting], now: Ms, (overlay, palette): (bool, bool)) -> Option<Arrived> {
    let listed = |id: &str| waiting.iter().any(|w| w.id == id);
    page.answered.retain(|id| listed(id));
    page.noticed.retain(|id| listed(id));
    if let Some(shown) = page.ask.as_ref().map(|a| a.waiting.id.clone()) {
        if listed(&shown) && palette {
            return None;
        }
        page.ask = None;
        page.noticed.remove(&shown);
        return Some(Arrived::Gone);
    }
    let w = waiting.iter().find(|w| !page.answered.contains(&w.id) && !page.noticed.contains(&w.id))?.clone();
    let here = page.started.as_ref().is_some_and(|(id, at)| *id == w.automation && now.saturating_sub(*at) <= WAITED_FOR);
    if here && !overlay {
        page.started = None;
        show(page, w);
        return Some(Arrived::Open);
    }
    page.noticed.insert(w.id.clone());
    let name = if w.name.is_empty() { &w.automation } else { &w.name };
    Some(Arrived::Notice(format!("{name} asks: {}", w.prompt.title)))
}

pub fn sync(s: &mut dyn AutosHost, overlays: (bool, bool)) -> Option<Arrived> {
    let waiting = s.engine().map(|c| c.asking()).unwrap_or_default();
    let now = s.now_ms();
    sync_with(s.autos_mut(), &waiting, now, overlays)
}

/// "Answer": the oldest question that waits and was not answered here is shown (the window opens the palette over it). False when none waits.
pub fn open(s: &mut dyn AutosHost) -> bool {
    let waiting = s.engine().map(|c| c.asking()).unwrap_or_default();
    open_waiting(s.autos_mut(), &waiting)
}

pub(crate) fn open_waiting(page: &mut Page, waiting: &[Waiting]) -> bool {
    if page.ask.is_some() {
        return true;
    }
    let Some(w) = waiting.iter().find(|w| !page.answered.contains(&w.id)) else { return false };
    show(page, w.clone());
    true
}

/// The question is answered (`None`: cancelled): the engine is told once (the request id is the question's, so a second Enter is the same answer, not another), the question is not shown again
/// while the engine still lists it, and the window closes the palette.
fn send<H: AutosView>(s: &mut H, value: Option<Value>, tx: &mut Tx) {
    let Some(ask) = s.autos_mut().ask.take() else { return };
    s.autos_mut().answered.insert(ask.waiting.id.clone());
    autos_send(s, format!("answer:{}", ask.waiting.id), Command::Answer { prompt: ask.waiting.id.clone(), value });
    s.run("automation.ask_done", Value::Null, tx);
}

/// Escape, or a press outside: the question is hidden **in this window only**. Nothing is sent, the run keeps waiting, and the window tells of the question again.
fn hide(s: &mut dyn AutosHost, tx: &mut Tx) {
    let Some(ask) = s.autos_mut().ask.take() else { return };
    let page = s.autos_mut();
    page.noticed.remove(&ask.waiting.id);
    page.started = None;
    s.run("automation.ask_done", Value::Null, tx);
}

/// A key typed in the question's field. Whether it was taken.
pub fn key<H: AutosView>(s: &mut H, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if s.autos().ask_edit.is_composing() {
        return false;
    }
    let Some(ask) = s.autos().ask.as_ref() else { return false };
    if ev.key == Key::Escape {
        hide(s, tx);
        return true;
    }
    let Form::Pick { many, .. } = &ask.waiting.prompt.form else {
        if ev.key == Key::Enter {
            if !tx.key_repeat() {
                let typed = s.autos().ask_edit.text.clone();
                send(s, Some(json!(typed)), tx);
            }
            return true;
        }
        return false;
    };
    let many = *many;
    let list = shown(ask, &s.autos().ask_edit.text);
    let active = ask.active.min(list.len().saturating_sub(1));
    let control = ev.mods.ctrl && !ev.mods.shift;
    let step: isize = match &ev.key {
        Key::Down if !ev.mods.cmd && !ev.mods.ctrl => 1,
        Key::Up if !ev.mods.cmd && !ev.mods.ctrl => -1,
        Key::Text(c) if control && c == "n" => 1,
        Key::Text(c) if control && c == "p" => -1,
        Key::Command('n') if control => 1,
        Key::Command('p') if control => -1,
        Key::Enter => {
            if !tx.key_repeat() {
                let chosen = match many {
                    true if !ask.ticked.is_empty() => Some(json!(ask.ticked)),
                    true => list.get(active).map(|i| json!([i.id])),
                    false => list.get(active).map(|i| json!(i.id)),
                };
                if let Some(chosen) = chosen {
                    send(s, Some(chosen), tx);
                }
            }
            return true;
        }
        Key::Tab if many && !ev.mods.shift => {
            if let (Some(item), Some(ask)) = (list.get(active), s.autos_mut().ask.as_mut()) {
                tick(ask, &item.id);
            }
            return true;
        }
        _ => return false,
    };
    if list.is_empty() {
        return true;
    }
    let to = (active as isize + step).rem_euclid(list.len() as isize) as usize;
    if let Some(ask) = s.autos_mut().ask.as_mut() {
        ask.active = to;
    }
    tx.scroll_into_view(row_key(to));
    true
}

fn tick(ask: &mut Ask, id: &str) {
    match ask.ticked.iter().position(|t| t == id) {
        Some(at) => drop(ask.ticked.remove(at)),
        None => ask.ticked.push(id.to_owned()),
    }
}

/// One choice: its title, its subtitle after it (muted), a tick at the end when it is one of several ticked.
fn choice<H: AutosView>(p: &'static Pal, item: &Item, n: usize, lit: bool, ticked: bool) -> El {
    let mut opt = Opt::new(row_key(n), item.title.clone()).role("option").active(lit);
    if let Some(sub) = &item.subtitle {
        opt = opt.after(text(sub.clone()).key("about").font(UI).color(p.muted).shrink().min_w(0.0).max_w(280.0).truncate());
    }
    if ticked {
        opt = opt.trailing(text("\u{2713}").key("ticked").font(UI).color(p.muted));
    }
    let id = item.id.clone();
    popover::option_tx::<H>(p, LIST, opt, move |s: &mut H, _tx: &mut Tx| {
        if let Some(ask) = s.autos_mut().ask.as_mut() {
            ask.active = n;
        }
    }, move |s: &mut H, tx: &mut Tx| {
        let many = matches!(s.autos().ask.as_ref().map(|a| &a.waiting.prompt.form), Some(Form::Pick { many: true, .. }));
        match (many, s.autos_mut().ask.as_mut()) {
            (true, Some(ask)) => tick(ask, &id),
            (false, _) => send(s, Some(json!(id)), tx),
            _ => {}
        }
    })
    .fill(if lit { p.row_active } else { Color::TRANSPARENT })
}

/// The question as the palette's content: its title over the field, and for a pick the choices under it. `room`: how tall the list may be.
pub fn content<H: AutosView>(p: &'static Pal, ask: &Ask, edit: &TextEdit, room: f32) -> El {
    let prompt = &ask.waiting.prompt;
    let hint = if prompt.placeholder.is_empty() { prompt.title.clone() } else { prompt.placeholder.clone() };
    let field = popover::search_field(p, "palette-input", edit, &hint)
        .label("Question from an automation")
        .on_edit(|s: &mut H| &mut s.autos_mut().ask_edit)
        .on_input_change(|s: &mut H, _tx: &mut Tx| {
            if let Some(ask) = s.autos_mut().ask.as_mut() {
                ask.active = 0;
            }
        })
        .on_input_key(|s: &mut H, ev: &KeyEvent, tx: &mut Tx| key(s, ev, tx));
    let title = popover::group_header(p, LIST, "palette-ask-title", &prompt.title, LIST.head - LIST.inset);
    let content = rune::col().key("palette-content").w_full().shrink().min_h(0.0).child(title).child(popover::search_row(p, "palette-search", field, Vec::new()));
    let Form::Pick { many, .. } = &prompt.form else { return content.child(foot::<H>(p)) };
    let items = shown(ask, &edit.text);
    let active = ask.active.min(items.len().saturating_sub(1));
    let list = if items.is_empty() {
        rune::col().key("palette-rows").w_full().padding(LIST.inset).child(row().key("palette-empty").h(LIST.row_h).px(LIST.pad_l).center_y().child(text("Nothing matches.").font(UI).color(p.muted).key("empty-text")))
    } else {
        let rows: Vec<El> = items.iter().enumerate().map(|(n, i)| choice::<H>(p, i, n, n == active, *many && ask.ticked.contains(&i.id))).collect();
        rune::col().key("palette-rows").w_full().padding(LIST.inset).gap(LIST.row_gap).children(rows)
    };
    let height = items.len().max(1) as f32 * (LIST.row_h + LIST.row_gap) + 2.0 * LIST.inset;
    content
        .child(rundr_ui::scrolls::bar(
            p,
            opencode_ui::scroller::scroller("palette-list").hidden(rune::col().w_full().h(height.min(room.clamp(LIST.row_h, LIST_MAX))).shrink().min_h(0.0).scroll_fade(rune::ScrollFade::strength(8.0)), list),
        ))
        .child(foot::<H>(p))
}

/// Under the question: "Cancel run" is the one way to answer `null` (Escape only hides the question here).
fn foot<H: AutosView>(p: &'static Pal) -> El {
    let cancel = rundr_ui::buttons::ghost_button(p, "ask-cancel-run", "Cancel run").on_press_tx(|s: &mut H, tx: &mut Tx| send(s, None, tx));
    row().key("palette-ask-foot").w_full().px(LIST.pad_l).py(LIST.inset).justify_end().child(cancel)
}

/// The palette over the window as the question: a sheet from the bottom edge in a narrow window, else the card under the top edge. A press outside hides it here.
pub fn build<H: AutosView>(s: &H, dark: bool, layer: &mut Vec<El>) {
    let Some(ask) = s.autos().ask.as_ref() else { return };
    let p: &'static Pal = rundr_ui::theme::pal(dark);
    let size = rune::memo::layout_size("window").unwrap_or([1280.0, 800.0]);
    let zoom = s.settings().zoom.max(0.5);
    let win = [size[0] / zoom, size[1] / zoom];
    let (top, max_h) = place(win);
    let narrow = s.is_narrow();
    let room = if narrow { (win[1] * 0.75).min(win[1] - 16.0) - 40.0 - SEARCH_ROW } else { max_h - SEARCH_ROW };
    let content = content::<H>(p, ask, &s.autos().ask_edit, room);
    let cancel = |s: &mut H, tx: &mut Tx| hide(s, tx);
    if narrow {
        layer.extend(opencode_ui::sheet::sheet::<H>(p, "palette-sheet", false, 0.0, win[1], content, cancel));
        return;
    }
    let surface = popover::surface::<H>(p, LIST, "palette", "Question from an automation")
        .w((win[0] - 2.0 * EDGE).clamp(0.0, WIDTH))
        .max_h(max_h)
        .shrink()
        .clip_rounded(LIST.radius())
        .modal(true, |s: &mut H| hide(s, &mut Tx::default()))
        .child(content);
    layer.extend(opencode_ui::widgets::modal("palette", p, surface, Some(top)));
}
