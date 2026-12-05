//! The page's frame: the header, what the engine is (the first fact: the board lives in it), the files that did not read, and the body: the list with the detail of the selected task beside it or
//! under it, or the one thing the page has to say plainly (no board yet, an empty board).

use opencode_ui::palette::Pal;
use opencode_ui::widgets::{BODY, BODY_MED, button};
use rundr_automations::engine::live::EngineState;
use rundr_ui::card;
use rundr_ui::tokens::{border::rule_h, border::rule_v, radius, space, ty};
use rune::{Cx, El, Tx, col, el, icon, row, text};
use rune_kit::{ButtonVariant, ControlSize, Kit};
use rune_theme_opencode::icons as ic;

use crate::layout::{self, Detail};
use rundr_board::plain::plain;
use crate::{BoardHost, close_board, detail, list, selection, tasks, words};

/// The command line that makes the first task.
pub const CREATE: &str = "rundr board tasks create <channel> \"<text>\"";

/// The page, in place of the panes.
pub fn build<H: BoardHost>(s: &H, cx: &mut Cx<H>, k: &Kit, _layer: &mut Vec<El>) -> El {
    let p = rundr_ui::theme::pal(k.dark);
    let window = cx.layout_size("kit-root").map_or(1280.0, |size| size[0]);
    let mut page = card::clipped(col().key("board-page").fill(p.bg_base)).child(header(s, p));
    // The page opens only where the window has the engine's client ([`crate::open_board`]), so this is the header of a window that has none, which is never in front.
    let Some(client) = s.engine() else { return frame(page, p) };
    page = page.children(engine_banner(s, p, k));
    let files = client.board();
    page = page.children(unread_banner(p, files));
    if let Some(error) = files.error() {
        page = page.child(banner(p, "board-error", true, "The board's files do not read", &plain(error), None));
    }
    page = page.children(files.snapshot.as_ref().filter(|b| b.omitted > 0).map(|b| row().key("board-omitted").w_full().px(space::S6).py(space::S3).child(text(rundr_board::cli::omitted_words(b.omitted)).font(ty::UI_SMALL).color(p.muted).single_line())));
    let body = match &files.snapshot {
        None => state(p, "board-none", "No board yet", "The engine has not written the board's snapshot. Nothing is listed until it does."),
        Some(snapshot) if snapshot.tasks.is_empty() => empty(p),
        Some(_) => split(s, p, k, window),
    };
    frame(page.child(body), p)
}

fn frame(page: El, p: &Pal) -> El {
    card::area("main", p).child(card::raised(p).w_full().grow(1.0).min_h(0.0).child(page))
}

fn header<H: BoardHost>(s: &H, p: &Pal) -> El {
    let back = row()
        .key("board-back")
        .role("button")
        .focusable(true)
        .preserve_focus_on_press(false)
        .label("Back to app")
        .help("Back to app")
        .size(28.0, 28.0)
        .center()
        .radius(radius::CONTROL)
        .hover(p.hover)
        .press(p.pressed)
        .on_press(|s: &mut H| close_board(s))
        .child(icon(&ic::ARROW_LEFT, 16.0).color(p.icon_muted));
    let back = rundr_ui::widgets::help_keys(back, ["Esc"]);
    let count = tasks(s).len();
    let mut bar = row().key("board-header").w_full().h(space::H_BAR).px(space::S5).gap(space::S4).center_y().window_drag().child(back).child(text("Board").key("board-title").font(opencode_ui::widgets::LABEL).color(p.text)).child(el().grow(1.0));
    if count > 0 {
        bar = bar.child(text(if count == 1 { "1 task".to_owned() } else { format!("{count} tasks") }).key("board-count").font(ty::UI_SMALL_TNUM).color(p.muted).single_line());
    }
    col().w_full().child(bar).child(rule_h(p.border).key("board-rule"))
}

/// The engine is the first fact: the board lives in it. Not running, or an older build, is said above the list with the button that starts it; running and current says nothing.
fn engine_banner<H: BoardHost>(s: &H, p: &Pal, k: &Kit) -> Option<El> {
    let client = s.engine()?;
    let now = s.now_ms();
    let start = |label: &str| button(label.to_owned(), ButtonVariant::Contrast).control_size(ControlSize::Small).on_press_tx(|s: &mut H, tx: &mut Tx| s.run("automations.start_engine", serde_json::Value::Null, tx)).build(k).key("board-engine-start");
    let listed = client.board().snapshot.as_ref().filter(|b| !b.tasks.is_empty());
    let older = listed.map_or(String::new(), |_| " What is listed is what it last wrote.".to_owned());
    // Nothing looks after a lease while the engine is not running: the list is the board as of the instant the snapshot was written, and the rows say what a claim was, not what is left of it.
    let rest = listed.map_or(String::new(), |b| format!(" The board is as of {}: what it last wrote, so a claim is shown as it was.", words::ago(b.at, now)));
    match client.engine() {
        EngineState::NotRunning(why) => {
            let why = why.words_with(&|at| words::ago(at, now));
            let mut said = why.chars();
            let why: String = said.next().map_or_else(String::new, |c| c.to_uppercase().chain(said).collect());
            Some(banner(p, "board-engine", true, "The automation engine is not running", &format!("{why}. The board lives in the engine: no task is claimed, extended or ended until it is started.{rest}"), Some(start("Start the engine"))))
        }
        EngineState::Running { older: true, version, .. } => Some(banner(p, "board-engine", true, "The automation engine is an older version", &format!("It is {}. Restart it to run this version.{older}", version.words()), Some(start("Restart the engine")))),
        EngineState::Running { .. } => None,
    }
}

/// Tasks and places this window could not read, said under the header: how many and why (a newer rundr wrote them), the rest listed as they are.
fn unread_banner(p: &Pal, files: &rundr_automations::boardfiles::BoardFiles) -> Option<El> {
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
    Some(banner(p, "board-unread", true, &title, &body, None))
}

fn banner(p: &Pal, key: &'static str, warning: bool, title: &str, body: &str, action: Option<El>) -> El {
    let ink = if warning { p.cancelled } else { p.danger };
    let words = col()
        .grow(1.0)
        .shrink()
        .min_w(0.0)
        .gap(space::S2)
        .child(row().w_full().gap(space::S4).center_y().child(el().size(6.0, 6.0).radius(radius::round(6.0)).fill(if warning { p.warning } else { p.danger }).a11y_hidden()).child(text(title.to_owned()).font(BODY_MED).color(ink).grow(1.0).shrink().min_w(0.0).wrap()))
        .child(text(body.to_owned()).font(BODY).color(p.muted).wrap().selectable(true));
    let card = row().key(key).role("alert").w_full().px(space::S6).py(space::S5).gap(space::S6).items_start().radius(radius::CARD_INNER).fill(p.layer1).box_shadow(rundr_ui::tokens::elevation::ring_in(p.border_muted)).child(words).children(action);
    row().w_full().px(space::S6).py(space::S5).child(card)
}

fn state(p: &Pal, key: &'static str, title: &str, detail: &str) -> El {
    rundr_ui::empty::state(p, key, title, detail, false, None)
}

/// An empty board, in two lines: what the board is, and the command that starts it.
fn empty(p: &Pal) -> El {
    let card = col()
        .key("board-empty-card")
        .w(420.0)
        .gap(space::S2)
        .child(text("The board is empty").font(opencode_ui::style::UI_MED).color(p.text).key("state-title"))
        .child(text("A board is a queue of tasks you hand to agents: each one claims a task, works it and reports back. Start it with:").font(opencode_ui::style::UI.lh(20.0)).color(p.muted).wrap().key("state-detail"))
        .child(text(CREATE).key("board-create").font(ty::CODE).color(p.text).wrap().selectable(true));
    col().key("board-empty").w_full().grow(1.0).min_h(0.0).items_center().justify_center().pb(160.0).child(card)
}

/// The list, and the detail of the selected task: at its right while the window is wide, under it when it is not.
fn split<H: BoardHost>(s: &H, p: &'static Pal, k: &Kit, window: f32) -> El {
    let selected = selection(s);
    let list = list::pane(s, p, selected);
    let detail_of = selected.map(|i| detail::pane(s, p, k, &tasks(s)[i]));
    match layout::detail_for(window) {
        Detail::Beside => {
            let mut body = row().key("board-body").w_full().grow(1.0).min_h(0.0).child(col().grow(1.0).shrink().min_w(0.0).h_full().child(list));
            if let Some(detail) = detail_of {
                body = body.child(rule_v(p.border).key("board-split")).child(rundr_ui::scrolls::area(p, "board-detail-scroll", rundr_ui::scrolls::Cue::Body, col().w(layout::DETAIL_W).h_full().min_h(0.0), detail));
            }
            body
        }
        Detail::Under => {
            let mut body = col().key("board-body").w_full().grow(1.0).min_h(0.0).child(col().w_full().grow(1.0).shrink().min_h(0.0).child(list));
            if let Some(detail) = detail_of {
                body = body.child(rule_h(p.border).key("board-split")).child(rundr_ui::scrolls::area(p, "board-detail-scroll", rundr_ui::scrolls::Cue::Body, col().w_full().h(260.0).min_h(0.0), detail));
            }
            body
        }
    }
}
