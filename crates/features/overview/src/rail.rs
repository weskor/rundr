//! What the page says about the request beside its text: what needs the person (first), the request's facts, the people reviewing it, where the person's own review stands, the change by
//! kind and what was sent to agents. In the wide layout they are the right rail; in the narrow one the same pieces are laid in the column.

use crate::checks::visible;
use crate::keys::press;
use crate::needs::{self, Need};
use crate::parts::{MONO, Part, dot, pressable, section, shell};
use crate::state::Item;
use crate::view::state_word;
use crate::OverviewHost;
use opencode_ui::palette::Pal;
use opencode_ui::style::{UI, UI_MED};
use rundr_ui::tokens::ty::{COUNT, SECTION};
use rundr_change::Change;
use rundr_explain::forge::{self, CheckStatus, RequestDetails, RequestInfo, RequestState, ReviewState};
use rundr_ui::progress_row::{self, Progress};
use rundr_ui::tokens::border::Borders as _;
use rundr_ui::tokens::space::{H_LIST, H_SMALL};
use rune::{Color, El, Tx, col, el, icon, row, text};
use rune_theme_opencode::icons as ic;

// ---- what needs the person -------------------------------------------------------------------------------------------------------------------

/// What waits for the person, as the page lists it: the checks that failed (the ones the checks' list starts with), the threads that wait for an answer (the person's own review is the
/// "Your review" card's, said once), and the agents that answered or need them. Nothing that is not true.
pub fn needs<H: OverviewHost>(v: &Change<H::Views>, details: Option<&RequestDetails>, all_checks: bool) -> Vec<Need> {
    let mut out = Vec::new();
    if let Some(d) = details {
        for (at, i) in visible(d, all_checks).into_iter().enumerate() {
            let c = &d.checks[i];
            if c.status == CheckStatus::Failing {
                out.push(Need::Failing { at, name: c.name.clone(), stage: c.group.clone() });
            }
        }
    }
    let waiting = v.all_ref().discuss.unresolved();
    if waiting > 0 {
        out.push(Need::Threads(waiting));
    }
    let now = rundr_core::model::now_ms() as i64;
    for r in v.sends.records.iter().rev().filter(|r| r.unseen_answer()).take(3) {
        let line = v.sends.line(r, now);
        let what = match r.kind {
            rundr_automations::sendrec::Kind::Ask => "question",
            rundr_automations::sendrec::Kind::Notes => "note",
        };
        let needs_you = matches!(r.state, rundr_automations::sendrec::State::NeedsYou { .. });
        let words = if needs_you { format!("{} needs you in its terminal", r.agent) } else { format!("{} answered your {what}", r.agent) };
        out.push(Need::Agent { record: r.id.clone(), words, needs_you, changes: line.acts.iter().any(|a| matches!(a, rundr_change::sends::Act::ShowChanges)) });
    }
    out
}

/// The block at the top of the rail (or under the head): a card of one row for each thing that waits, or one quiet line that nothing does.
pub fn needs_block<H: OverviewHost>(p: &'static Pal, space: &str, list: Vec<Need>) -> El {
    if list.is_empty() {
        return row().key("overview-needs").w_full().h(H_LIST).gap(8.0).center_y().child(icon(&ic::CHECK, 16.0).color(p.icon_muted).key("mark")).child(text("Nothing needs you").font(UI).color(p.muted).single_line().key("words"));
    }
    let rows = list
        .into_iter()
        .enumerate()
        .map(|(n, need)| {
            let space = space.to_owned();
            let line = |key: &str, mark: El, words: String, stage: Option<String>| {
                let mut body = row().key("words").grow(1.0).min_w(0.0).gap(6.0).center_y().child(text(words).font(UI_MED).color(p.text).truncate_fade().key("title").shrink().min_w(0.0));
                if let Some(stage) = stage {
                    body = body.child(text(stage).font(UI).color(p.muted).truncate().key("stage").shrink().min_w(0.0));
                }
                shell(p, format!("needs-{key}"), false, H_LIST, 12.0).child(mark).child(body)
            };
            let glyph = |g: &'static rune::Icon, color: Color| el().key("mark").size(16.0, 16.0).center().child(icon(g, 16.0).color(color));
            match need {
                Need::Failing { at, name, stage } => {
                    let r = line(&format!("check-{n}"), glyph(&ic::XMARK_SMALL, p.danger), format!("{name} failed"), stage).label(format!("{name}, failed"));
                    pressable(p, r, "Open this check").on_press(move |s: &mut H, tx: &mut Tx| press(s, &space, Item::Check(at), tx))
                }
                Need::Threads(count) => {
                    let r = line("threads", glyph(&ic::SPEECH_BUBBLE, p.warning), needs::thread_words(count), None).label(needs::thread_words(count));
                    pressable(p, r, "Show the first one in Review").on_press(move |s: &mut H, tx: &mut Tx| press(s, &space, Item::Thread(0), tx))
                }
                Need::Agent { record, words, needs_you, changes } => {
                    // One mark per state wherever a send appears: the send line's (a triangle for needs you, the accent check for answered).
                    let state = if needs_you { rundr_ui::agent_mark::AgentState::NeedsYou } else { rundr_ui::agent_mark::AgentState::Done };
                    let lead = el().key("mark").size(16.0, 16.0).center().child(rundr_ui::agent_mark::agent_mark(rundr_ui::theme::kit(p.dark), &format!("needs-agent-{n}-lead"), state, rundr_ui::agent_mark::MarkSize::Glyph));
                    let r = line(&format!("agent-{n}"), lead, words.clone(), None).label(words);
                    let (command, help) = if changes && !needs_you { ("sends.show_changes", "Show what changed since your note") } else { ("sends.show_terminal", "Show the agent's terminal") };
                    pressable(p, r, help).on_press(move |s: &mut H, tx: &mut Tx| s.run(command, serde_json::json!({ "record": record }), tx))
                }
            }
        })
        .collect();
    // The rows that press are one roving group: one Tab stop, ↑ and ↓ between them.
    section::<H>(p, "overview-needs", "overview-needs-head", "Needs you", None, None, vec![Part::Group(rows)])
}

/// How far the number link's box hangs left of the words it stands with (its padding), so that its figures line up with them. The line it is in (and what holds that line) reaches that far too, with that much padding.
pub(crate) const OPEN_HANG: f32 = 4.0;

// ---- the request ------------------------------------------------------------------------------------------------------------------------------

/// The request's facts: the number (a link where the address may be opened) and a row of each other fact (`key`, its label, its words, its ink). In the rail they are the rows of the "Request"
/// section; the narrow column lays them in one wrapped line.
pub struct Facts {
    pub number: Option<El>,
    pub parts: Vec<(&'static str, &'static str, String, Color)>,
}

pub fn facts<H: OverviewHost>(s: &H, v: &Change<H::Views>, p: &Pal, space: &str, found: Option<&RequestInfo>, details: Option<&RequestDetails>) -> Facts {
    let now_ms = rundr_core::model::now_ms();
    let all = v.all_ref();
    let danger = rundr_ui::tokens::colors(p.dark).words_on(rundr_ui::tokens::Hue::Danger, rundr_ui::tokens::Surface::Layer1, rundr_ui::tokens::Ground::Base);
    let source = details.map(|d| d.source_branch.as_str()).filter(|b| !b.is_empty()).or_else(|| all.subject.change.as_ref().and_then(|c| c.branch.as_deref()));
    let against = all.subject.change.as_ref().and_then(|ch| ch.against.as_deref());
    let mut parts: Vec<(&'static str, &'static str, String, Color)> = Vec::new();
    let Some(info) = found else {
        // No request: the branch and what it is compared with, quietly.
        // The section is headed "Branch": its rows are the branch's name and what the change is compared with.
        if let Some(branch) = source {
            parts.push(("target", "Name", branch.to_owned(), p.muted));
        }
        if let Some(against) = against {
            parts.push(("target-differs", "Compared with", against.to_owned(), p.muted));
        }
        return Facts { number: None, parts };
    };
    let reference = forge::reference(info);
    let openable = info.openable_url().is_some() || details.is_some_and(|d| d.openable_url().is_some());
    let number = text(reference.clone()).font(UI_MED).color(p.muted).single_line().a11y_hidden();
    let number = if openable {
        let space = space.to_owned();
        let link = rundr_ui::widgets::hit_box(row().h(20.0).px(OPEN_HANG).center().child(number), None, 20.0, p.hover, p.pressed, rundr_ui::tokens::radius::SMALL).key("overview-open").ml(-OPEN_HANG).role("link").label(format!("Open {reference} in the browser")).on_press(move |s: &mut H, tx: &mut Tx| s.run("request.open", serde_json::json!({ "space": space }), tx));
        rundr_settings::keys::tip_keys(s.keymap(), rundr_ui::buttons::leaves_keys(link), "Open request in browser", Some("change.walk:open"))
    } else {
        row().key("overview-open").h(20.0).center().child(number)
    };
    let target = details.map_or(info.target_branch.as_str(), |d| d.target_branch.as_str());
    match (source, target.is_empty()) {
        (Some(b), false) => parts.push(("target", "Branch", format!("{b} \u{2192} {target}"), p.muted)),
        (Some(b), true) => parts.push(("target", "Branch", b.to_owned(), p.muted)),
        (None, false) => parts.push(("target", "Merges into", target.to_owned(), p.muted)),
        _ => {}
    }
    if let Some(against) = against {
        parts.push(("target-differs", "Compared with", against.to_owned(), p.muted));
    }
    if let Some(d) = details {
        let when = match (d.updated_at, d.created_at) {
            (Some(t), _) => Some(format!("updated {}", rundr_ui::when::ago(t * 1000, now_ms as i64))),
            (None, Some(t)) => Some(format!("opened {}", rundr_ui::when::ago(t * 1000, now_ms as i64))),
            _ => None,
        };
        match (d.author.is_empty(), when) {
            (false, Some(when)) => parts.push(("who", "Author", format!("{} \u{b7} {when}", d.author), p.muted)),
            (false, None) => parts.push(("who", "Author", d.author.clone(), p.muted)),
            (true, Some(when)) => parts.push(("who", "Request", when, p.muted)),
            (true, None) => {}
        }
        match d.state {
            RequestState::Merged => parts.push(("state", "State", "Merged".to_owned(), p.muted)),
            RequestState::Closed => parts.push(("state", "State", "Closed".to_owned(), p.muted)),
            RequestState::Open => {}
        }
        if d.draft {
            parts.push(("draft", "State", "Draft".to_owned(), p.muted));
        }
        if d.conflicts {
            parts.push(("conflicts", "Merge", "Has conflicts".to_owned(), danger));
        }
    } else {
        // Not read yet: what the sidebar knows of it.
        parts.push(("state", "State", rundr_change::since::capitalised(&state_word(info, details)), p.muted));
    }
    if let Some((what, age)) = s.request(space).event {
        let now = rundr_core::model::now_ms() as i64;
        let when = rundr_ui::when::ago(now - age.as_millis() as i64, now);
        parts.push(("event", "Last event", format!("{what} {when}"), p.muted));
    }
    Facts { number: Some(number), parts }
}

/// The facts as one wrapped line of the narrow column: the number, then each fact after a dot.
pub fn facts_line(p: &Pal, f: Facts) -> El {
    let mut first = f.number.is_none();
    let mut line = row().key("overview-state").ml(-OPEN_HANG).pl(OPEN_HANG).gap(6.0).center_y().flex_wrap().gaps(2.0, 6.0).children(f.number);
    for (key, label, words, ink) in f.parts {
        if !first {
            line = line.child(dot(p));
        }
        first = false;
        line = line.child(text(if key == "target-differs" { format!("{label} {words}") } else { words }).font(UI).color(ink).single_line().key(key));
    }
    line
}

/// One fact as a row of the "Request" section: its label (muted) and its words.
fn fact_row(p: &Pal, key: &'static str, label: &'static str, value: El) -> El {
    shell(p, format!("overview-fact-{key}"), false, H_LIST, 12.0).child(text(label).font(UI).color(p.muted).single_line().w(96.0).key("label")).child(value)
}

/// The facts as the rail's "Request" section, in the settings pattern: the number, then a row of each fact. The branch and what the view compares with are said here and nowhere else.
pub fn facts_block<H: OverviewHost>(p: &'static Pal, f: Facts) -> Option<El> {
    let mut rows: Vec<Part<H>> = Vec::new();
    let has_number = f.number.is_some();
    if let Some(number) = f.number {
        rows.push(Part::Row(fact_row(p, "number", "Number", number)));
    }
    for (key, label, words, ink) in f.parts {
        rows.push(Part::Row(fact_row(p, key, label, text(words).font(UI).color(ink).truncate_fade().key(key).grow(1.0).min_w(0.0))));
    }
    // With no request the section is the branch's: the number is what makes it a request's.
    let head = if has_number { "Request" } else { "Branch" };
    (!rows.is_empty()).then(|| section::<H>(p, "overview-state", "overview-state-head", head, None, None, rows))
}

// ---- who ------------------------------------------------------------------------------------------------------------------------------------

/// Where a reviewer's review stands, in a word: the rail says it after the name, the narrow header has it as the mark's tooltip.
fn reviewer_word(state: ReviewState) -> &'static str {
    match state {
        ReviewState::Approved => "approved",
        ReviewState::ChangesRequested => "changes requested",
        ReviewState::Commented => "commented",
        ReviewState::Pending => "waiting",
    }
}

/// A reviewer: the first letter of the login in a 16 pt tile of one of the theme's avatar colours (always the same one for a login, its letter reading 4.5:1 on it), the name beside it
/// and, after it, where the review stands: in the rail, a word (`UI_SMALL`, `muted`: "approved", "changes requested", "commented", "waiting"); in the header row of a narrow view, a mark
/// (a check, an undo arrow, a bubble; none for waiting) with the word as its tooltip. Never a cross, which is a remove button.
pub fn reviewer(p: &Pal, n: usize, login: &str, state: ReviewState, words: bool) -> El {
    let (bg, fg) = rundr_ui::theme::person_tile(login, p.dark);
    let letter = login.chars().next().map_or("?".to_owned(), |c| c.to_uppercase().to_string());
    let avatar = el().key("avatar").size(16.0, 16.0).radius(rundr_ui::tokens::radius::SMALL).fill(bg).center().child(text(letter).font(COUNT).color(fg).single_line().a11y_hidden());
    let name = text(login.to_owned()).font(UI).color(p.text).truncate_fade().key("name").shrink().min_w(0.0);
    let said = reviewer_word(state);
    let chip = row().key(format!("reviewer-{n}")).h(H_SMALL).gap(6.0).center_y().px(6.0).radius(rundr_ui::tokens::radius::SMALL).edge(p.border).label(format!("{login}, {said}")).help(format!("{login}: {said}")).child(avatar).child(name);
    if words {
        return chip.child(text(said).font(opencode_ui::style::UI_SMALL).color(p.muted).single_line().key("state"));
    }
    let mark = match state {
        ReviewState::Approved => Some(icon(&ic::CHECK_SMALL, 14.0).color(p.icon_muted)),
        ReviewState::ChangesRequested => Some(icon(&ic::OUTLINE_UNDO, 12.0).color(p.icon_muted)),
        ReviewState::Commented => Some(icon(&ic::COMMENT, 12.0).color(p.icon_muted)),
        ReviewState::Pending => None,
    };
    chip.children(mark.map(|mark| el().key("state-mark").size(14.0, 14.0).center().child(mark)))
}

/// The request's labels as badges (the kit's badge on the window's kit, so its label is a type role).
pub fn labels(p: &Pal, d: &RequestDetails) -> El {
    let mut labels = row().key("overview-labels").w_full().flex_wrap().gaps(6.0, 6.0);
    for (n, label) in d.labels.iter().enumerate() {
        labels = labels.child(row().key(format!("label-{n}")).child(rune_kit::Badge::new(label.clone()).build(rundr_ui::theme::kit(p.dark)).border_layout()));
    }
    labels
}

/// The reviewers as chips of a wrapped line: the avatar, the name and the state, in a word (`words`) or in a mark with the word as its tooltip.
pub fn people(p: &Pal, d: &RequestDetails, words: bool) -> El {
    let mut people = row().key("overview-reviewers").w_full().flex_wrap().gaps(6.0, 6.0).center_y();
    for (n, r) in d.reviewers.iter().enumerate() {
        people = people.child(reviewer(p, n, &r.login, r.state, words));
    }
    people
}

/// A small heading over a block of the rail.
fn label(p: &Pal, words: &'static str) -> El {
    text(words).font(SECTION).color(p.muted).single_line()
}

/// The request's block of the rail: its facts, its reviewers and its labels.
pub fn request_block<H: OverviewHost>(p: &'static Pal, f: Facts, details: Option<&RequestDetails>) -> El {
    let mut c = col().key("overview-request").w_full().gap(12.0).children(facts_block::<H>(p, f));
    if let Some(d) = details {
        if !d.reviewers.is_empty() {
            c = c.child(col().key("overview-people").w_full().gap(4.0).child(label(p, "Reviewers")).child(people(p, d, true)));
        }
        if !d.labels.is_empty() {
            c = c.child(col().key("overview-tags").w_full().gap(4.0).child(label(p, "Labels")).child(labels(p, d)));
        }
    }
    c
}

// ---- the person's own review, the change by kind, what was sent ----------------------------------------------------------------------------

/// Where the person's own review stands, as two bars: the files viewed and the changed lines seen. None while there is nothing to read.
pub fn progress<H: OverviewHost>(p: &'static Pal, v: &Change<H::Views>) -> Option<El> {
    let t = v.total();
    if t.lines_total == 0 && t.files_total == 0 {
        return None;
    }
    let share = |n: u32, of: u32| if of == 0 { 0.0 } else { (n as f32 / of as f32).clamp(0.0, 1.0) };
    let row = |key: &str, label: &str, n: u32, of: u32, detail: Option<String>| Part::<H>::Row(progress_row::build(p, Progress::new(key, label, format!("{n} of {of}"), share(n, of)).detail(detail).value_key("figure", None)).px(12.0).py(8.0));
    let count = v.file_count();
    let rows = vec![row("overview-review-files", "Files viewed", count.viewed, count.counted, count.not_counted_words()), row("overview-review-lines", "Changed lines seen", t.lines_seen, t.lines_total, None)];
    Some(section::<H>(p, "overview-review", "overview-review-head", "Your review", None, None, rows))
}

/// `+N` and `\u{2212}M` in the diff's words, a side that is 0 left out (zero is not a change): the figures of a kind, a commit, the uncommitted changes.
pub fn counts(p: &Pal, added: impl Into<u64>, removed: impl Into<u64>) -> Vec<El> {
    let (added, removed) = (added.into(), removed.into());
    let mut out = Vec::new();
    if added > 0 {
        out.push(text(format!("+{added}")).font(MONO).color(p.diff.add_text).single_line().key("adds"));
    }
    if removed > 0 {
        out.push(text(format!("\u{2212}{removed}")).font(MONO).color(p.diff.del_text).single_line().key("dels"));
    }
    out
}

/// By kind: the files, the lines and the lines seen of each kind of file, and the total (the closing summary's table, moved here).
pub fn kinds<H: OverviewHost>(p: &'static Pal, v: &Change<H::Views>, px: f32) -> Option<El> {
    let b = v.all_ref().breakdown();
    if b.rows.is_empty() {
        return None;
    }
    // The head says the files that count, the one count of files; the total of the rows is the tree's, and the lines seen are Your review's.
    let counted = v.file_count();
    let note = match counted.not_counted.len() {
        0 => format!("{} {}", counted.counted, if counted.counted == 1 { "file" } else { "files" }),
        n => format!("{} {} counted \u{b7} {n} not", counted.counted, if counted.counted == 1 { "file" } else { "files" }),
    };
    let line = |key: String, label: String, t: &rundr_explain::kinds::KindTally| {
        let seen = if t.total == 0 { "not counted".to_owned() } else { format!("{} seen", rundr_change::kinds::seen_text(t.seen, t.total)) };
        let share = if t.total == 0 { 0.0 } else { t.seen as f32 / t.total as f32 };
        let figures = std::iter::once(text(format!("{} {}", t.files, if t.files == 1 { "file" } else { "files" })).font(UI).color(p.muted).single_line().key("files")).chain(counts(p, t.additions, t.deletions)).collect();
        let progress = Progress::new(key, label, seen, share).extra(figures).value_key("seen", None);
        progress_row::build(p, progress).min_h(H_LIST).px(px).py(8.0)
    };
    let rows: Vec<Part<H>> = b.rows.iter().map(|(kind, t)| Part::Row(line(format!("overview-kinds-grid-{}", kind.word()), kind.label().to_owned(), t))).collect();
    Some(section::<H>(p, "overview-kinds", "overview-kinds-head", "By kind", Some((note, p.muted)), None, rows))
}

/// "Sent to agents": the notes and questions this space sent that are still going, need the person or were answered and not looked at yet, each with what became of it and the same two actions the notes
/// carry (the Review source "Since your note" and the agent's terminal). None while there is nothing to say: the section is not an empty card.
pub fn sent<H: OverviewHost>(p: &'static Pal, v: &Change<H::Views>, px: f32) -> Option<El> {
    let k = rundr_ui::theme::kit(p.dark);
    let now = rundr_core::model::now_ms() as i64;
    let open: Vec<&rundr_automations::sendrec::Record> = v.sends.records.iter().rev().filter(|r| r.state.is_open() || r.unseen_answer()).take(5).collect();
    if open.is_empty() {
        return None;
    }
    let rows = open
        .iter()
        .map(|r| {
            let l = v.sends.line(r, now);
            let what = r.places.first().map_or_else(|| "your message".to_owned(), rundr_automations::sendrec::Place::words);
            let what = if r.places.len() > 1 { format!("{what} and {} more", r.places.len() - 1) } else { what };
            let acts: Vec<El> = l
                .acts
                .iter()
                .map(|a| {
                    let (id, key) = (r.id.clone(), format!("sent-{}-{:?}", r.id, a).to_lowercase());
                    match a {
                        rundr_change::sends::Act::ShowChanges => rundr_ui::send_line::act(k, &key, "Show changes").on_press(move |s: &mut H, tx: &mut Tx| s.run("sends.show_changes", serde_json::json!({ "record": id }), tx)),
                        rundr_change::sends::Act::ShowTerminal => rundr_ui::send_line::act(k, &key, "Open terminal").on_press(move |s: &mut H, tx: &mut Tx| s.run("sends.show_terminal", serde_json::json!({ "record": id }), tx)),
                    }
                })
                .collect();
            let tone = match l.tone {
                rundr_change::sends::Tone::Waiting => rundr_ui::send_line::Tone::Waiting,
                rundr_change::sends::Tone::Busy => rundr_ui::send_line::Tone::Busy,
                rundr_change::sends::Tone::Done => rundr_ui::send_line::Tone::Done,
                rundr_change::sends::Tone::Needs => rundr_ui::send_line::Tone::Needs,
                rundr_change::sends::Tone::Muted => rundr_ui::send_line::Tone::Muted,
            };
            Part::Row(col().key(format!("sent-row-{}", r.id)).w_full().px(px).py(8.0).gap(2.0).child(text(what).font(MONO).color(p.muted).truncate_head().w_full().key("sent-place")).child(rundr_ui::send_line::line(k, &format!("sent-line-{}", r.id), tone, &l.text, l.why.as_deref(), acts, false)))
        })
        .collect();
    Some(section::<H>(p, "overview-sent", "overview-sent-head", "Sent to agents", Some((open.len().to_string(), p.muted)), None, rows))
}
