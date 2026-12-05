//! The page's frame: the header, what the engine is (the first fact: the board lives in it), the files that did not read, and the body: the list with the detail of the selected task at its end
//! (or in its place when the page is narrow), or the one thing the page has to say plainly (no board yet, an empty board).

use opencode_ui::palette::Pal;
use opencode_ui::widgets::{BODY, BODY_MED, button};
use rundr_automations::engine::live::EngineState;
use rundr_ui::agent_mark::{AgentState, MarkSize, agent_mark};
use rundr_ui::page::{self, Side};
use rundr_ui::tokens::{self, On, radius, space, ty};
use rundr_ui::{card, command, when};
use rune::{Cx, El, Tx, col, el, row, text};
use rune_kit::{ButtonVariant, ControlSize, Kit};

use rundr_board::plain::plain;
use crate::{BoardHost, close_board, detail, list, selection, tasks};

/// The inspector's width: the detail of the selected task, at the list's end.
const INSPECTOR_W: f32 = 376.0;

/// The command line that makes the first task.
pub const CREATE: &str = "rundr board tasks create <channel> \"<text>\"";

/// The page, in place of the panes.
pub fn build<H: BoardHost>(s: &H, _cx: &mut Cx<H>, k: &Kit, _layer: &mut Vec<El>) -> El {
    let p = rundr_ui::theme::pal(k.dark);
    let mut page = card::clipped(col().key("board-page").fill(p.bg_base)).child(header(s, k));
    // The page opens only where the window has the engine's client ([`crate::open_board`]), so this is the header of a window that has none, which is never in front.
    let Some(client) = s.engine() else { return frame(page, p) };
    page = page.children(engine_banner(s, p, k));
    let files = client.board();
    page = page.children(unread_banner(p, k, files));
    if let Some(error) = files.error() {
        page = page.child(banner(p, k, "board-error", true, "The board's files do not read", &plain(error), None));
    }
    page = page.children(files.snapshot.as_ref().filter(|b| b.omitted > 0).map(|b| row().key("board-omitted").w_full().px(space::S6).py(space::S3).child(text(rundr_board::cli::omitted_words(b.omitted)).font(ty::UI_SMALL).color(p.muted).single_line())));
    let body = match &files.snapshot {
        None => state(p, "board-none", "No board yet", "The engine has not written the board's snapshot. Nothing is listed until it does."),
        Some(snapshot) if snapshot.tasks.is_empty() => empty::<H>(k),
        Some(_) => split(s, p, k),
    };
    frame(page.child(body), p)
}

fn frame(page: El, p: &Pal) -> El {
    card::area("main", p).child(card::raised(p).w_full().grow(1.0).min_h(0.0).child(page))
}

fn header<H: BoardHost>(s: &H, k: &Kit) -> El {
    page::Header::<H>::new("board", "Board").back(page::back(k, "board-back").on_press(|s: &mut H| close_board(s))).count(tasks(s).len(), "task", "tasks").build(k)
}

/// The engine is the first fact: the board lives in it. Not running, or an older build, is said above the list with the button that starts it; running and current says nothing.
fn engine_banner<H: BoardHost>(s: &H, p: &Pal, k: &Kit) -> Option<El> {
    let client = s.engine()?;
    let now = s.now_ms();
    let start = |label: &str| button(label.to_owned(), ButtonVariant::Contrast).control_size(ControlSize::Regular).on_press_tx(|s: &mut H, tx: &mut Tx| s.run("automations.start_engine", serde_json::Value::Null, tx)).build(k).key("board-engine-start");
    let listed = client.board().snapshot.as_ref().filter(|b| !b.tasks.is_empty());
    let older = listed.map_or(String::new(), |_| " What is listed is what it last wrote.".to_owned());
    // Nothing looks after a lease while the engine is not running: the list is the board as of the instant the snapshot was written, and the rows say what a claim was, not what is left of it.
    let rest = listed.map_or(String::new(), |b| format!(" The board is as of {}: what it last wrote, so a claim is shown as it was.", when::ago(b.at, now)));
    match client.engine() {
        EngineState::NotRunning(why) => {
            let why = why.words_with(&|at| when::ago(at, now));
            let mut said = why.chars();
            let why: String = said.next().map_or_else(String::new, |c| c.to_uppercase().chain(said).collect());
            Some(banner(p, k, "board-engine", true, "The automation engine is not running", &format!("{why}. The board lives in the engine: no task is claimed, extended or ended until it is started.{rest}"), Some(start("Start the engine"))))
        }
        EngineState::Running { older: true, version, .. } => Some(banner(p, k, "board-engine", true, "The automation engine is an older version", &format!("It is {}. Restart it to run this version.{older}", version.words()), Some(start("Restart the engine")))),
        EngineState::Running { .. } => None,
    }
}

/// Tasks and places this window could not read, said under the header: how many and why (a newer rundr wrote them), the rest listed as they are.
fn unread_banner(p: &Pal, k: &Kit, files: &rundr_automations::boardfiles::BoardFiles) -> Option<El> {
    let (tasks, places) = (files.snapshot_trouble.unread, files.places_trouble.unread);
    if tasks == 0 && places == 0 {
        return None;
    }
    let count = |n: usize, what: &str| if n == 1 { format!("1 {what}") } else { format!("{n} {what}s") };
    let title = match (tasks, places) {
        (t, 0) => format!("{} could not be read", count(t, "task")),
        (0, pl) => format!("{} could not be read", count(pl, "place")),
        (t, pl) => format!("{} and {} could not be read", count(t, "task"), count(pl, "place")),
    };
    let why = files.snapshot_trouble.why.as_deref().or(files.places_trouble.why.as_deref()).unwrap_or_default();
    let body = format!("Written by a newer rundr, so this window does not know them: {}. Everything else is listed.", plain(why));
    Some(banner(p, k, "board-unread", true, &title, &body, None))
}

/// A banner: the state's mark (a warning is "needs you", a danger is "failed"), its title in the words form of that hue, its sentence, and the button that mends it.
fn banner(p: &Pal, k: &Kit, key: &'static str, warning: bool, title: &str, body: &str, action: Option<El>) -> El {
    let c = tokens::colors(k.dark);
    let ink = c.words_on(if warning { tokens::Hue::Warning } else { tokens::Hue::Danger }, tokens::Surface::Layer1, tokens::Ground::Base);
    let mark = agent_mark(k, &format!("{key}-mark"), if warning { AgentState::NeedsYou } else { AgentState::Failed }, MarkSize::Glyph);
    let words = col()
        .grow(1.0)
        .shrink()
        .min_w(0.0)
        .gap(space::S2)
        .child(row().w_full().gap(space::S4).center_y().child(mark).child(text(title.to_owned()).font(BODY_MED).color(ink).grow(1.0).shrink().min_w(0.0).wrap()))
        .child(text(body.to_owned()).font(BODY).color(c.dim(On::LAYER1)).wrap().selectable(true));
    let card = row().key(key).role("alert").w_full().px(space::S6).py(space::S5).gap(space::S6).items_start().radius(radius::CARD_INNER).fill(p.layer1).box_shadow(rundr_ui::tokens::elevation::ring_in(p.border_muted)).child(words).children(action);
    row().w_full().px(space::S6).py(space::S5).child(card)
}

fn state(p: &Pal, key: &'static str, title: &str, detail: &str) -> El {
    rundr_ui::empty::state(p, key, title, detail, false, None)
}

/// An empty board: what the board is in one sentence, and the command that starts it, to copy.
fn empty<H: BoardHost>(k: &Kit) -> El {
    let create = command::command_block::<H>(k, "board-create", CREATE, On::Card);
    col().key("board-none").w_full().grow(1.0).min_h(0.0).items_center().child(rundr_ui::empty::column(k, "The board is empty", "A board is a queue of tasks for agents. Start it with this command.", vec![create]))
}

/// The list, and the detail of the selected task: the page's one split ([`page::split`]), the detail at the list's end while the page is wide and in place of it, with the way back, when it is not.
fn split<H: BoardHost>(s: &H, p: &'static Pal, k: &Kit) -> El {
    let selected = selection(s);
    let list = list::pane(s, p, selected);
    let detail = selected.map_or_else(|| el().key("board-nothing"), |i| detail::pane(s, k, &tasks(s)[i]));
    let to_list = page::back_to(k, "board-to-list", "Back to the list").on_press(|s: &mut H| {
        if let Some(page) = s.board_mut() {
            crate::mode::step(&mut page.mode, crate::mode::Event::Back);
        }
    });
    page::split(k, "board-body", Side::InspectorEnd(INSPECTOR_W), s.board().shows_detail() && selected.is_some(), list, detail, to_list)
}
