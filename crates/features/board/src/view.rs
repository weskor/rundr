//! The page's frame: the header, what the engine is (the first fact: the board lives in it), the files that did not read, and the body: the list with the detail of the selected task at its end
//! (or in its place when the page is narrow), or the one thing the page has to say plainly (no board yet, an empty board).

use opencode_ui::palette::Pal;
use opencode_ui::widgets::button;
use rundr_automations::engine::live::EngineState;
use rundr_ui::page::{self, Side, Tone};
use rundr_ui::tokens::{On, space, ty};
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
    page = page.children(engine_banner(s, k));
    let files = client.board();
    page = page.children(unread_banner(k, files));
    if let Some(error) = files.error() {
        page = page.child(banner(k, "board-error", Tone::Failed, "The board's files do not read", &plain(error), Vec::new()));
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
fn engine_banner<H: BoardHost>(s: &H, k: &Kit) -> Option<El> {
    let client = s.engine()?;
    let now = s.now_ms();
    let start = |label: &str| button(label.to_owned(), ButtonVariant::Contrast).control_size(ControlSize::Regular).on_press_tx(|s: &mut H, tx: &mut Tx| s.run("automations.start_engine", serde_json::Value::Null, tx)).build(k).key("board-engine-start");
    let listed = client.board().snapshot.as_ref().filter(|b| !b.tasks.is_empty());
    let older = listed.map_or(String::new(), |_| " What is listed is what it last wrote.".to_owned());
    // Nothing looks after a lease while the engine is not running: the list is the board as of the instant the snapshot was written, and the rows say what a claim was, not what is left of it.
    let rest = listed.map_or(String::new(), |b| format!(" The board is as of {}: what it last wrote, so a claim is shown as it was.", when::ago(b.at, now)));
    match client.engine() {
        EngineState::NotRunning(why) => {
            Some(banner(k, "board-engine", Tone::Waits, "The automation engine is not running", &format!("{} Nothing runs until it is started.{rest}", why.person(now)), vec![start("Start the engine")]))
        }
        EngineState::Running { older: true, version, .. } => Some(banner(k, "board-engine", Tone::Waits, "The automation engine is an older version", &format!("It is {}. Restart it to run this version.{older}", version.words()), vec![start("Restart the engine")])),
        EngineState::Running { .. } => None,
    }
}

/// Tasks and places this window could not read, said under the header: how many and why (a newer rundr wrote them), the rest listed as they are.
fn unread_banner(k: &Kit, files: &rundr_automations::boardfiles::BoardFiles) -> Option<El> {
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
    Some(banner(k, "board-unread", Tone::Waits, &title, &body, Vec::new()))
}

/// The page's banner ([`page::banner`]): the one piece Automations draws its own with.
fn banner(k: &Kit, key: &'static str, tone: Tone, title: &str, body: &str, actions: Vec<El>) -> El {
    page::banner_row(page::banner(k, key, tone, title, body, actions))
}

fn state(p: &Pal, key: &'static str, title: &str, detail: &str) -> El {
    rundr_ui::empty::state(p, key, title, detail, false, None)
}

/// An empty board: what the board is in one sentence, and the command that starts it, to copy.
fn empty<H: BoardHost>(k: &Kit) -> El {
    let create = command::command_block::<H>(k, "board-create", CREATE, On::Card);
    col().key("board-none").w_full().grow(1.0).min_h(0.0).items_center().child(rundr_ui::empty::column(k, &rune_theme_opencode::icons::CHECKLIST, "The board is empty", "A board is a queue of tasks for agents. Start it with this command.", vec![create]))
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
