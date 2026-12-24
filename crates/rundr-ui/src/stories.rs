//! The playground's stories of this crate's pieces (`rundr --story NAME`, `docs/design-system.md`, "Verification"): an agent's state, a failed and a waiting state, a page's frame, a command
//! block, the words of a time, the dialog's buttons, the small pressables with their hit areas, and the small status marks. They are drawn by the real pieces with the real tokens;
//! the window lists them after its own (`app/src/stories`, `ORDER`).

use crate::agent_mark::{AgentState, MarkSize, agent_mark};
use crate::line_sign::{Auto, Sign};
use crate::rows::{Mark, Row, Standing};
use crate::story::{Ctx, Registry, Story, states};
use crate::tokens::{self, On, border::Borders as _, radius, space, ty};
use crate::{buttons, card, command, page, problem, when, widgets};
use opencode_ui::odometer::odometer;
use opencode_ui::style::UI;
use opencode_ui::widgets::status_dot;
use rune::{Color, El, col, el, row, text};
use rune_theme_opencode::icons as ic;

/// Lists the stories of this crate.
pub fn register<H: 'static>(r: &mut Registry<H>) {
    for story in [
        Story::new("status-dots", "Status", "widgets::status_dot: failed, connected, needs sign-in, done and the rest", status_dots::<H>),
        Story::new("spinner", "Status", "The one busy form, at the sizes the window draws it", spinner::<H>),
        Story::new("odometer", "Status", "The odometer: digits that roll (a change\u{2019}s added and removed lines, a count)", odometer_story::<H>),
        Story::new("avatars", "Status", "A space\u{2019}s avatar: the theme\u{2019}s tiles with a letter", avatars::<H>),
        Story::new("empty-state", "Status", "An empty state: a title, a line, one action", empty::<H>),
        Story::new("failed-state", "Status", "The earlier failed state of the empty card: why, in words, and a way to try again (see problem-failed)", failed::<H>),
        Story::new("agent-states", "Pieces", "agent_mark: working, idle, done, needs you, failed, at 7, 14 and 24 pt, live and still", agent_states::<H>),
        Story::new("line-signs", "Pieces", "rows::Row::under: a request\u{2019}s line and an automation\u{2019}s, in each state", line_signs::<H>),
        Story::new("problem-failed", "Pieces", "problem::Failed: at 200×260 (a terminal pane), 300×400 and 1,000×700: a terminal, a boot, no agent, git busy", problem_failed::<H>),
        Story::new("problem-waiting", "Pieces", "problem::Waiting: a terminal still starting, a walkthrough being written", problem_waiting::<H>),
        Story::new("page-header", "Pieces", "page::Header and split: the two pages\u{2019} real shapes under one header", page_header::<H>),
        Story::new("command-block", "Pieces", "command_block: one line, several lines, a 200-character line at 300 pt, and after the copy", command_blocks::<H>),
        Story::new("time-words", "Pieces", "when: ago, until, left and duration at their edges, in tabular figures, with the full date as the tooltip", time_words::<H>),
        Story::new("dialog-buttons", "Pieces", "A dialog\u{2019}s footer: the neutral primary, and a destructive confirm with Cancel first", dialog_buttons::<H>),
        Story::new("hit-boxes", "Pieces", "widgets::hit_box: the small pressables drawn as they are, with the 24 pt a person can hit", hit_boxes::<H>),
    ] {
        r.story(story);
    }
    crate::control_stories::register(r);
}

fn status_dots<H>(ctx: &Ctx<H>, _layer: &mut Vec<El>) -> El {
    let p = ctx.p;
    let dot = |status: &str| row().gap(8.0).center_y().child(status_dot(p, status)).child(text(status.to_owned()).font(UI).color(p.muted));
    states(ctx, "story-status-dots", ["failed", "connected", "needs_auth", "done", "pending"].into_iter().map(|st| (st, dot(st))).collect())
}

fn spinner<H>(ctx: &Ctx<H>, _layer: &mut Vec<El>) -> El {
    states(ctx, "story-spinner", [12.0, 14.0, 16.0, 24.0, 32.0].into_iter().map(|size| (if size == 14.0 { "14, a row" } else { "" }, widgets::spinner(ctx.k, size))).collect())
}

fn odometer_story<H>(ctx: &Ctx<H>, _layer: &mut Vec<El>) -> El {
    let p = ctx.p;
    let font = ty::UI_SMALL;
    let counter = |key: &'static str, value: f64, color: Color| odometer(key, format!("{}", value as u64), value, font, color);
    states(
        ctx,
        "story-odometer",
        vec![
            ("added", counter("story-odo-add", 68.0, p.diff_add)),
            ("removed", counter("story-odo-del", 6.0, p.diff_del)),
            ("steps", counter("story-odo-steps", 12.0, p.text)),
            ("a time", row().gap(2.0).child(counter("story-odo-min", 4.0, p.muted)).child(text("m").font(font).color(p.muted))),
        ],
    )
}

fn avatars<H>(ctx: &Ctx<H>, _layer: &mut Vec<El>) -> El {
    let p = ctx.p;
    let tile = |i: usize, letter: &str| {
        let (bg, fg) = p.avatars[i % p.avatars.len()];
        // 18 pt, radius 5, the first letter in 10.5 pt at weight 700, in a 16 pt slot (1 pt overhangs each side).
        el().size(18.0, 18.0).radius(radius::CONTROL).fill(bg).center().child(text(letter.to_owned()).font(ty::COUNT).color(fg))
    };
    states(ctx, "story-avatars", ["R", "H", "C", "O", "T", "W"].into_iter().enumerate().map(|(i, l)| ("", tile(i, l))).collect())
}

fn empty<H>(ctx: &Ctx<H>, _layer: &mut Vec<El>) -> El {
    let p = ctx.p;
    col().key("story-empty").w(420.0).h(220.0).child(crate::empty::state(p, "story-empty-state", "Nothing to read here", "This branch has no commits that its base does not have.", false, Some(buttons::ghost_button(p, "story-empty-action", "Show uncommitted changes"))))
}

fn failed<H>(ctx: &Ctx<H>, _layer: &mut Vec<El>) -> El {
    let p = ctx.p;
    col().key("story-failed").w(420.0).h(220.0).child(crate::empty::state(p, "story-failed-state", "Couldn\u{2019}t read the change", "git: fatal: not a git repository", false, Some(buttons::text_button(p, "story-failed-action", "Try again", true))))
}

// ---- the pieces ---------------------------------------------------------------------------------------------------------------------------------------

/// A card as the window draws one, at the size a pane or a page has in the story.
fn pane<H>(ctx: &Ctx<H>, key: &str, w: f32, h: f32, content: El) -> El {
    card::raised(ctx.p).key(key.to_owned()).w(w).h(h).child(card::clipped(col()).child(content))
}

/// Every state at the three sizes, in cells exactly the mark's box (so any overflow shows), live and still (a saved window), then each on a card and as a row says it. Every mark is keyed by where it
/// stands, as a caller keys one among siblings.
fn agent_states<H>(ctx: &Ctx<H>, _layer: &mut Vec<El>) -> El {
    let (k, c) = (ctx.k, tokens::colors(ctx.dark));
    let cell = |state: AgentState, size: MarkSize| row().key(format!("cell-{state:?}-{size:?}")).size(size.boxed(), size.boxed()).edge(c.border_strong).child(agent_mark(k, &format!("cell-{state:?}-{size:?}-mark"), state, size));
    let head = |words: &str, w: f32| text(words.to_owned()).font(ty::UI_SMALL).color(c.faint).w(w);
    let mut table = col().key("story-agent-states").gap(space::S4).child(
        row().gap(space::S6).child(head("", 80.0)).child(head("7", 24.0)).child(head("14", 24.0)).child(head("24", 32.0)).child(head("still", 90.0)).child(head("on a card", 56.0)).child(head("as a row says it", 220.0)),
    );
    let on_row = c.dim(On::HOVER);
    for state in AgentState::ALL {
        crate::stale::set(true);
        let still = row().gap(space::S4).center_y().child(agent_mark(k, &format!("still-{state:?}-dot"), state, MarkSize::Dot)).child(agent_mark(k, &format!("still-{state:?}-glyph"), state, MarkSize::Glyph)).child(agent_mark(k, &format!("still-{state:?}-badge"), state, MarkSize::Badge));
        crate::stale::set(false);
        let line = row()
            .gap(space::S6)
            .center_y()
            .child(text(state.words().to_owned()).font(ty::UI).color(c.text).w(80.0))
            .child(cell(state, MarkSize::Dot))
            .child(cell(state, MarkSize::Glyph))
            .child(cell(state, MarkSize::Badge))
            .child(still.w(90.0))
            .child(row().w(56.0).h(28.0).gap(space::S4).center_y().px(space::S4).radius(radius::CARD_INNER).fill(c.layer1).child(agent_mark(k, &format!("card-{state:?}-dot"), state, MarkSize::Dot)).child(agent_mark(k, &format!("card-{state:?}-glyph"), state, MarkSize::Glyph)))
            .child(row().w(220.0).h(28.0).gap(space::S4).center_y().px(space::S4).radius(radius::CONTROL).hover(c.hover).child(text(format!("Fix the build \u{b7} {}", state.words().to_lowercase())).font(ty::UI).color(on_row).truncate_fade().grow(1.0).min_w(0.0)).child(row().size(space::H_SLOT, space::H_SLOT).center().child(agent_mark(k, &format!("row-{state:?}"), state, MarkSize::Glyph))));
        table = table.child(line);
    }
    table
}

fn line_signs<H: 'static>(ctx: &Ctx<H>, _layer: &mut Vec<El>) -> El {
    let (k, c) = (ctx.k, tokens::colors(ctx.dark));
    let request = |standing, draft, checking| Sign::Request { standing, draft, checking };
    let lines = [
        ("holiday-banner", "!565 draft", None, request(Standing::Open, true, false)),
        ("search-by-tag", "!566 in review", None, request(Standing::Open, false, false)),
        ("order-events", "!567 checks running", None, request(Standing::Open, false, true)),
        ("refund-tables", "!568 approved", None, request(Standing::Done, false, false)),
        ("retry-the-deploy", "!569 checks failing", None, request(Standing::Blocked, false, false)),
        ("rotate-the-keys", "Pipeline failed \u{2192} fix it", Some("2 h ago"), Sign::Automation(Auto::Ran)),
        ("cache-the-totals", "Pipeline failed \u{2192} fix it", Some("working"), Sign::Automation(Auto::Working)),
        ("a-longer-branch-name", "Reviewer commented \u{2192} look at the thread", Some("failed"), Sign::Automation(Auto::Failed)),
    ];
    let branch = || rune::icon(&ic::BRANCH, ic::BRANCH.view).color(c.icon_muted);
    let rows = lines.into_iter().enumerate().map(|(i, (name, words, tail, sign))| {
        let r = Row::new(format!("story-line-{i}"), name).lead(branch()).depth(1).quiet(true).selected(i == 5).under(words, sign, format!("{name}: {words}"), words, |_: &mut H, _: &mut rune::Tx| {});
        // An agent at work turns at the row's end, and the line's sign holds still.
        let r = if sign == Sign::Automation(Auto::Working) { r.mark(Mark::State(AgentState::Working)) } else { r };
        match tail {
            Some(tail) => r.under_tail(tail),
            None => r,
        }
        .build(k)
        .label(name)
    });
    col().key("story-line-signs").w(space::W_SIDEBAR).px(space::S4).py(space::S4).fill(c.deep).children(rows)
}

fn problem_failed<H: 'static>(ctx: &Ctx<H>, _layer: &mut Vec<El>) -> El {
    let k = ctx.k;
    let terminal = problem::Failed::<H>::new("story-problem-terminal", "Couldn\u{2019}t start the terminal", "The terminal could not start a shell. Try again, or close the pane.")
        .detail("spawn /bin/zsh: no such file or directory (os error 2)")
        .fix("story-problem-retry", "Try again", |_, _| {})
        .quiet("story-problem-close", "Close pane", |_, _| {})
        .build(k);
    let boot = problem::Failed::<H>::new("story-problem-boot", "Couldn\u{2019}t reach the terminal service", "It did not answer within 10 seconds. Run this to see why, then try again.")
        .command("hc server status")
        .detail("connecting to herdr-core: the socket is not there")
        .fix("story-problem-boot-retry", "Try again", |_, _| {})
        .quiet("story-problem-boot-close", "Quit", |_, _| {})
        .build(k);
    let model = problem::Failed::<H>::new("story-problem-model", "No agent to write the walkthrough", "rundr needs Claude Code or omp, signed in, to write one. Choose an agent to use.")
        .details_behind("omp: not signed in\nclaude: not found on this computer (looked in PATH and ~/.local/bin)", true, |b| b.on_press(|_: &mut H| {}))
        .fix("story-problem-model-choose", "Choose agent\u{2026}", |_, _| {})
        .quiet("story-problem-model-close", "Close walkthrough", |_, _| {})
        .build(k);
    let git = problem::Failed::<H>::new("story-problem-git", "Git is busy", "It is repacking this repository. Try again in a moment.")
        .detail("fatal: bad object 7f3c2a1 (the repository is being repacked)")
        .fix("story-problem-git-retry", "Try again", |_, _| {})
        .build(k);
    // Inside a dialog: on `layer1`, so its sentence, its detail and its command block are drawn for that surface.
    let dialog = problem::Failed::<H>::new("story-problem-dialog", "Couldn\u{2019}t reach the terminal service", "Run this to see why, then try again.")
        .on(On::LAYER1)
        .command("hc server status")
        .detail("connecting to herdr-core: the socket is not there")
        .fix("story-problem-dialog-retry", "Try again", |_, _| {})
        .quiet("story-problem-dialog-close", "Quit", |_, _| {})
        .build(k);
    let on_dialog = card::raised(ctx.p).key("story-card-dialog").w(420.0).h(420.0).child(card::clipped(col().w_full().h_full().fill(tokens::colors(ctx.dark).layer1)).child(dialog));
    col()
        .key("story-problem-failed")
        .gap(20.0)
        .child(row().gap(20.0).items_start().flex_wrap().child(pane(ctx, "story-card-terminal", 200.0, 380.0, terminal)).child(pane(ctx, "story-card-boot", 300.0, 400.0, boot)).child(pane(ctx, "story-card-git", 300.0, 400.0, git)).child(on_dialog))
        .child(pane(ctx, "story-card-model", 1000.0, 700.0, model))
}

fn problem_waiting<H: 'static>(ctx: &Ctx<H>, _layer: &mut Vec<El>) -> El {
    let k = ctx.k;
    let starting = |key: &str, cancel: &'static str| problem::Waiting::<H>::new(key, "Still starting\u{2026}").meanwhile("What you type now is kept until it is ready.").quiet(cancel, "Cancel", |_, _| {}).build(k);
    let walk = problem::Waiting::<H>::new("story-wait-walk", "Writing the walkthrough\u{2026}").meanwhile("You can keep reading the changes; the steps appear here when they are done.").build(k);
    row().key("story-problem-waiting").gap(20.0).items_start().child(pane(ctx, "story-card-starting", 200.0, 260.0, starting("story-wait-terminal", "story-wait-cancel"))).child(pane(ctx, "story-card-starting-wide", 600.0, 330.0, starting("story-wait-wide", "story-wait-cancel-wide"))).child(pane(ctx, "story-card-walking", 600.0, 330.0, walk))
}

/// A search that edits nothing: the story's own field (a leaked edit is the story's, a headless run is short).
fn story_edit<H>(_: &mut H) -> &mut rune::TextEdit {
    Box::leak(Box::new(rune::TextEdit::default()))
}

/// The two pages' real shapes under the header they both take: Automations (the list beside its detail, a status that is not fine) and Settings (its nav column, its search in the header).
fn page_header<H: 'static>(ctx: &Ctx<H>, _layer: &mut Vec<El>) -> El {
    let (k, c) = (ctx.k, tokens::colors(ctx.dark));
    let query = rune::TextEdit::default();
    let back = |key: &'static str| page::back(k, key).on_press(|_: &mut H| {});
    let to_list = |key: &'static str| page::back_to(k, key, "Back to the list").on_press(|_: &mut H| {});
    let search = |key: &'static str, label: &'static str| page::Search::new(key, label, &query, story_edit::<H>);
    let primary = |key: &'static str, label: &str| page::primary(label).on_press(|_: &mut H| {}).build(k).key(key);
    let line = |key: String, name: &str, on: bool| row().key(key).w_full().h(space::H_LIST).px(space::S4).center_y().radius(radius::CONTROL).fill(if on { c.pressed } else { Color::TRANSPARENT }).child(text(name.to_owned()).font(ty::UI).color(c.text).single_line());
    let rows = |key: &str, names: &[&str]| col().w_full().gap(space::S1).children(names.iter().enumerate().map(|(i, n)| line(format!("{key}-row-{i}"), n, i == 0)));
    let detail = |key: &str, title: &str, words: &str| col().key(key.to_owned()).w_full().gap(space::S4).child(text(title.to_owned()).font(ty::TITLE).color(c.text)).child(text(words.to_owned()).font(ty::BODY).color(c.muted).wrap());
    let (w, h) = (1000.0, 360.0);
    let autos = page::Header::<H>::new("story-autos", "Automations")
        .back(back("story-autos-back"))
        .search(search("story-autos-search", "Search automations"))
        .status(page::Status::new(page::StatusKind::NeedsYou, "Engine stopped").help("Nothing sends until the engine runs."))
        .primary(primary("story-autos-new", "New automation"))
        .build(k);
    let autos_body = page::split(k, "story-autos-split", page::Side::ListFirst, true, rows("story-autos", &["Tell the agent when checks fail", "Ask for a review", "Nudge a stale request"]), detail("story-autos-detail", "Tell the agent when checks fail", "Sends the failing check to the agent in the space when a pipeline fails."), to_list("story-autos-to-list"));
    let settings = page::Header::<H>::new("story-settings", "Settings").back(back("story-settings-back")).search(search("story-settings-search", "Search settings")).build(k);
    let settings_body = page::split(k, "story-settings-split", page::Side::NavFirst(200.0), true, rows("story-settings", &["Appearance", "Terminal", "Keyboard shortcuts", "Notifications"]), detail("story-settings-detail", "Appearance", "Theme, zoom and type."), to_list("story-settings-to-list"));
    let one = |i: usize, head: El, body: El| pane(ctx, &format!("story-page-{i}"), w, h, col().w_full().h_full().child(head).child(body));
    // The split measures its own width: 640 is one column, and with the detail open the way back to the list is over it.
    let narrow = page::split(k, "story-narrow-split", page::Side::ListFirst, true, rows("story-narrow", &["Tell the agent when checks fail", "Ask for a review"]), detail("story-narrow-detail", "Tell the agent when checks fail", "Under 720 pt one column shows: the detail, with the way back."), to_list("story-narrow-to-list"));
    col().key("story-page-header").gap(20.0).child(one(0, autos, autos_body)).child(one(1, settings, settings_body)).child(pane(ctx, "story-page-narrow", 640.0, 220.0, narrow))
}

fn command_blocks<H: 'static>(ctx: &Ctx<H>, _layer: &mut Vec<El>) -> El {
    let k = ctx.k;
    let block = |key: &'static str, body: &str, w: f32| col().w(w).child(command::command_block::<H>(k, key, body, On::Card));
    // On a dialog's `layer1` the block is `layer2`: its fill would be its surface's and only its ring would be left.
    let in_dialog = col().key("story-command-dialog-card").w(560.0).padding(space::S5).radius(radius::CONTROL).fill(tokens::colors(ctx.dark).layer1).child(command::command_block::<H>(k, "story-command-dialog", "hc server status", On::LAYER1));
    command::show_copied("story-command-copied");
    let long = "rundr automation create review \"Check the migration of the activity rows against the pinned revision and report every file that still names the old module\" --every 1h --workspace rundr --paused";
    states(
        ctx,
        "story-command-block",
        vec![
            ("one line", block("story-command-one", "rundr automation resume 14", 560.0)),
            ("several lines", block("story-command-many", "rundr automation create review \"Check the migration\"\nrundr automation resume 15\nrundr automations list\n", 560.0)),
            ("200 characters at 300 pt", block("story-command-long", long, 300.0)),
            ("just copied", block("story-command-copied", "rundr automation resume 14", 560.0)),
            ("in a dialog", in_dialog),
        ],
    )
}

fn time_words<H>(ctx: &Ctx<H>, _layer: &mut Vec<El>) -> El {
    let c = tokens::colors(ctx.dark);
    let now: i64 = 1_800_000_000_000;
    let (s, m, h, d) = (1_000_i64, 60_000_i64, 3_600_000_i64, 86_400_000_i64);
    let cell = |label: &str, el: El| row().gap(space::S6).center_y().child(text(label.to_owned()).font(ty::UI_SMALL).color(c.faint).w(180.0)).child(el);
    let ago = |by: i64| when::stamp(ty::UI_TNUM, c.text, now - by, now);
    let plain = |words: String| text(words).font(ty::UI_TNUM).color(c.text);
    let rows = vec![
        cell("seconds ago", ago(20 * s)),
        cell("26 minutes ago", ago(26 * m)),
        cell("an hour and a half ago", ago(90 * m)),
        cell("three days ago", ago(3 * d)),
        cell("eleven months ago", ago(350 * d)),
        cell("a clock a minute ahead", ago(-m)),
        cell("in 23 hours", plain(when::until(now + 23 * h + 10 * m, now)).help(when::full(now + 23 * h))),
        cell("already past, as until", plain(when::until(now - m, now))),
        cell("a future time, with its stamp", when::stamp_until(ty::UI_TNUM, c.text, now + 23 * h + 10 * m, now)),
        cell("12 minutes left", plain(when::left(12 * m + 40 * s))),
        cell("an hour and 59 minutes left", plain(when::left(h + 59 * m + 59 * s))),
        cell("under a minute left (plain)", plain(when::left(40 * s))),
        cell("standing alone", plain(when::capitalised(&when::ago(now, now)))),
        cell("a run that took", plain(when::duration((2 * h + 5 * m) as u64))),
        cell("a very short one", plain(when::duration(400))),
        cell("just under two minutes", plain(when::duration((m + 59 * s) as u64))),
        cell("a longer one", plain(when::duration((2 * d + 3 * h) as u64))),
    ];
    col().key("story-time-words").gap(space::S3).children(rows)
}

fn dialog_buttons<H: 'static>(ctx: &Ctx<H>, _layer: &mut Vec<El>) -> El {
    let p = ctx.p;
    let footer = |key: &'static str, title: &str, body: &str, buttons: Vec<El>| {
        col().key(key).w(480.0).radius(radius::CONTROL).fill(p.layer1).padding(16.0).gap(12.0).child(text(title.to_owned()).font(ty::TITLE).color(p.text)).child(text(body.to_owned()).font(ty::UI).color(tokens::colors(p.dark).dim(On::LAYER1)).wrap()).child(row().gap(8.0).justify_end().child(el().grow(1.0)).children(buttons))
    };
    let cancel = |key: &'static str| crate::dialog::cancel::<H>(p, key, "Cancel", |_| {});
    let neutral = crate::dialog::primary::<H>(p, "story-dialog-ok", "Send to Claude Code", |_, _| {});
    // What `Spec::destroys` builds: Cancel (the first focus) and the danger button.
    let destroy = buttons::danger_button(p, "story-dialog-danger", "Close space").on_press(|_: &mut H| {});
    let regenerate = buttons::danger_button(p, "story-dialog-regenerate", "Regenerate").on_press(|_: &mut H| {});
    col()
        .key("story-dialog-buttons")
        .gap(20.0)
        .child(footer("story-dialog-a", "Send the notes?", "Five notes go to the agent as one message.", vec![cancel("story-dialog-a-cancel"), neutral]))
        .child(footer("story-dialog-b", "Close space?", "Ends the 3 terminals in this space. You can undo for 10 s.", vec![cancel("story-dialog-b-cancel"), destroy]))
        .child(footer("story-dialog-c", "Regenerate walkthrough?", "The current walkthrough is replaced only if the new one passes its checks.", vec![cancel("story-dialog-c-cancel"), regenerate]))
}

/// Each small pressable as it is drawn, and under it the 24 pt a person can hit (a dotted square of the story's own: not part of the piece).
fn hit_boxes<H: 'static>(ctx: &Ctx<H>, _layer: &mut Vec<El>) -> El {
    let (k, c) = (ctx.k, tokens::colors(ctx.dark));
    let area = |inner: El| row().size(space::HIT + 12.0, space::HIT + 12.0).center().child(el().size(space::HIT, space::HIT).edge(c.border_strong).center().child(inner));
    let toggle = widgets::hit_box(rune::icon(&ic::CHEVRON_RIGHT, 14.0).color(c.icon_faint), Some(16.0), 16.0, c.hover, c.pressed, radius::SMALL).key("story-toggle").role("button").label("Show activity");
    let held = row().h(space::HIT).edge(c.border_strong).center_y().child(crate::pane::held_action(k, "story", "Show"));
    let close = el().key("story-dialog-close").size(20.0, 20.0).radius(radius::SMALL).center().child(rune::icon(&ic::XMARK_SMALL, 16.0).color(c.icon_muted));
    states(
        ctx,
        "story-hit-boxes",
        vec![
            ("slot button 20", area(widgets::slot_button(k, &ic::PLUS).key("story-slot").label("New space").help("New space"))),
            ("disclosure toggle 16", area(toggle)),
            ("strip button 20 high", row().size(space::HIT + 12.0 + 40.0, space::HIT + 12.0).center().child(held)),
            ("a close, 20 (drawn only)", area(close)),
        ],
    )
}
