//! What the page says about the request beside its text: what needs the person (first), the request's facts, the people reviewing it, where the person's own review stands, the change by
//! kind and what was sent to agents. In the wide layout they are the right rail; in the narrow one the same pieces are laid in the column.

use crate::checks::visible;
use crate::keys::{press, show_unseen};
use crate::needs::{self, Need};
use crate::parts::{MONO, Part, dot, pressable, section, shell};
use crate::state::Item;
use crate::view::state_word;
use crate::OverviewHost;
use opencode_ui::palette::Pal;
use opencode_ui::style::{UI, UI_MED};
use rundr_ui::tokens::ty::{self, COUNT, SECTION};
use rundr_change::Change;
use rundr_explain::forge::{self, CheckStatus, RequestDetails, RequestInfo, RequestState, ReviewState};
use rundr_ui::progress_row::{self, Progress};
use rundr_ui::tokens::border::Borders as _;
use rundr_ui::tokens::space::{H_LIST, H_SMALL};
use rune::{Color, El, Tx, col, el, icon, row, text};
use rune_theme_opencode::icons as ic;

// ---- what needs the person -------------------------------------------------------------------------------------------------------------------

/// What waits for the person, as the page lists it: the checks that failed (the ones the checks' list starts with), the threads that wait for an answer, what is left of their own
/// review, and the agents that answered or need them. Nothing that is not true.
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
    let t = v.total();
    if let Some(words) = needs::review_words(t.lines_seen, t.lines_total, t.files_viewed, t.files_total) {
        out.push(Need::Review(words));
    }
    let now = rundr_core::model::now_ms() as i64;
    let ago = |now: i64, then: i64| rundr_change::safe::ago(now.max(0) as u64, then / 1000);
    for r in v.sends.records.iter().rev().filter(|r| r.unseen_answer()).take(3) {
        let line = v.sends.line(r, now, &ago);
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
        return row().key("overview-needs").w_full().h(H_LIST).gap(8.0).center_y().child(icon(&ic::CHECK, 16.0).color(p.success).key("mark")).child(text("Nothing needs you").font(UI).color(p.muted).single_line().key("words"));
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
            Part::<H>::Row(match need {
                Need::Failing { at, name, stage } => {
                    let r = line(&format!("check-{n}"), glyph(&ic::XMARK_SMALL, p.danger), format!("{name} failed"), stage).label(format!("{name}, failed"));
                    pressable(p, r, "Open this check").on_press_tx(move |s: &mut H, tx: &mut Tx| press(s, &space, Item::Check(at), tx))
                }
                Need::Threads(count) => {
                    let r = line("threads", glyph(&ic::SPEECH_BUBBLE, p.warning), needs::thread_words(count), None);
                    pressable(p, r, "Show the first one in Review").on_press_tx(move |s: &mut H, tx: &mut Tx| press(s, &space, Item::Thread(0), tx))
                }
                Need::Review(words) => {
                    let r = wrapped(p, "review", glyph(&ic::EYE, p.icon_muted), words);
                    pressable(p, r, "Show Review at the first lines you have not seen").on_press_tx(move |s: &mut H, tx: &mut Tx| show_unseen(s, tx))
                }
                Need::Agent { record, words, needs_you, changes } => {
                    let r = line(&format!("agent-{n}"), glyph(&ic::COMMENT, if needs_you { p.warning } else { p.accent }), words, None);
                    let (command, help) = if changes && !needs_you { ("sends.show_changes", "Show what changed since your note") } else { ("sends.show_terminal", "Show the agent's terminal") };
                    pressable(p, r, help).on_press_tx(move |s: &mut H, tx: &mut Tx| s.run(command, serde_json::json!({ "record": record }), tx))
                }
            })
        })
        .collect();
    section::<H>(p, "overview-needs", "overview-needs-head", "Needs you", None, None, rows)
}

/// A row of the block whose words wrap (the review's: it is the longest line).
fn wrapped(p: &Pal, key: &str, mark: El, words: String) -> El {
    shell(p, format!("needs-{key}"), false, H_LIST, 12.0).items_start().py(6.0).child(mark.mt(2.0)).child(text(words).font(ty::BODY).color(p.text).wrap().key("words").grow(1.0).min_w(0.0))
}

// ---- the request ------------------------------------------------------------------------------------------------------------------------------

/// The muted line of facts: the number (a link where the address may be opened), the branch and where it merges, who and when; then what the watcher last heard of the request,
/// and anything that is wrong with it (conflicts, a request that was merged or closed). As parts: each is a line of the rail and a piece of the narrow column's one wrapped line.
pub struct Facts {
    pub number: Option<El>,
    pub parts: Vec<(&'static str, String, Color)>,
}

pub fn facts<H: OverviewHost>(s: &H, v: &Change<H::Views>, p: &Pal, space: &str, found: Option<&RequestInfo>, details: Option<&RequestDetails>) -> Facts {
    let now_ms = rundr_core::model::now_ms();
    let all = v.all_ref();
    let source = details.map(|d| d.source_branch.as_str()).filter(|b| !b.is_empty()).or_else(|| all.subject.change.as_ref().and_then(|c| c.branch.as_deref()));
    let against = all.subject.change.as_ref().and_then(|ch| ch.against.as_deref());
    let mut parts: Vec<(&'static str, String, Color)> = Vec::new();
    let Some(info) = found else {
        // No request: the branch and what it is compared with, quietly.
        if let Some(branch) = source {
            parts.push(("target", against.map_or_else(|| branch.to_owned(), |a| format!("{branch} \u{2192} {a}")), p.muted));
        }
        return Facts { number: None, parts };
    };
    let reference = forge::reference(info);
    let openable = info.openable_url().is_some() || details.is_some_and(|d| d.openable_url().is_some());
    let number = text(reference.clone()).font(UI_MED).color(p.muted).single_line().a11y_hidden();
    let number = if openable {
        let space = space.to_owned();
        let link = row().key("overview-open").h(20.0).px(4.0).ml(-4.0).center().radius(rundr_ui::tokens::radius::SMALL).hover(p.hover).role("link").label(format!("Open {reference} in the browser")).child(number).on_press_tx(move |s: &mut H, tx: &mut Tx| s.run("request.open", serde_json::json!({ "space": space }), tx));
        rundr_settings::keys::tip_keys(s.keymap(), rundr_ui::buttons::leaves_keys(link), "Open request in browser", Some("change.walk:open"))
    } else {
        row().key("overview-open").h(20.0).center().child(number)
    };
    let target = details.map_or(info.target_branch.as_str(), |d| d.target_branch.as_str());
    match (source, target.is_empty()) {
        (Some(b), false) => parts.push(("target", format!("{b} \u{2192} {target}"), p.muted)),
        (Some(b), true) => parts.push(("target", b.to_owned(), p.muted)),
        (None, false) => parts.push(("target", format!("merges into {target}"), p.muted)),
        _ => {}
    }
    if !target.is_empty() && rundr_change::request::targets_elsewhere(against, target) {
        parts.push(("target-differs", format!("this view compares with {}", against.unwrap_or_default()), p.muted));
    }
    if let Some(d) = details {
        let mut who = Vec::new();
        if !d.author.is_empty() {
            who.push(d.author.clone());
        }
        match (d.updated_at, d.created_at) {
            (Some(t), _) => who.push(format!("updated {}", rundr_change::safe::ago(now_ms, t))),
            (None, Some(t)) => who.push(format!("opened {}", rundr_change::safe::ago(now_ms, t))),
            _ => {}
        }
        if !who.is_empty() {
            parts.push(("who", who.join(" \u{b7} "), p.muted));
        }
        match d.state {
            RequestState::Merged => parts.push(("state", "merged".to_owned(), p.muted)),
            RequestState::Closed => parts.push(("state", "closed".to_owned(), p.muted)),
            RequestState::Open => {}
        }
        if d.draft {
            parts.push(("draft", "draft".to_owned(), p.muted));
        }
        if d.conflicts {
            parts.push(("conflicts", "conflicts".to_owned(), p.danger));
        }
    } else {
        // Not read yet: what the sidebar knows of it.
        parts.push(("state", state_word(info, details), p.muted));
    }
    if let Some((what, age)) = s.request(space).event {
        let when = if age.as_secs() < 5 { "just now".to_owned() } else { format!("{} ago", rundr_core::model::duration(age.as_millis() as u64)) };
        parts.push(("event", format!("{what} {when}"), p.muted));
    }
    Facts { number: Some(number), parts }
}

/// The facts as one wrapped line of the narrow column: the number, then each fact after a dot.
pub fn facts_line(p: &Pal, f: Facts) -> El {
    let mut first = f.number.is_none();
    let mut line = row().key("overview-state").w_full().gap(6.0).center_y().flex_wrap().gaps(2.0, 6.0).children(f.number);
    for (key, words, ink) in f.parts {
        if !first {
            line = line.child(dot(p));
        }
        first = false;
        line = line.child(text(words).font(UI).color(ink).single_line().key(key));
    }
    line
}

/// The facts as the rail's block: the number, then a line of each.
pub fn facts_block(f: Facts) -> El {
    let mut c = col().key("overview-state").w_full().gap(4.0).children(f.number.map(El::self_start));
    for (key, words, ink) in f.parts {
        c = c.child(text(words).font(ty::BODY).color(ink).wrap().key(key));
    }
    c
}

// ---- who ------------------------------------------------------------------------------------------------------------------------------------

/// A reviewer: the first letter of the login in a 16 pt tile of one of the palette's avatar colours (always the same one for a login), the name beside it and, as a mark, where the review stands (the words are the tooltip).
pub fn reviewer(p: &Pal, n: usize, login: &str, state: ReviewState) -> El {
    let (bg, fg) = p.avatars[login.bytes().fold(0usize, |a, b| a.wrapping_mul(31).wrapping_add(b as usize)) % p.avatars.len()];
    let letter = login.chars().next().map_or("?".to_owned(), |c| c.to_uppercase().to_string());
    let mark = match state {
        ReviewState::Approved => icon(&ic::CHECK_SMALL, 14.0).color(p.success),
        ReviewState::ChangesRequested => icon(&ic::XMARK_SMALL, 14.0).color(p.danger),
        ReviewState::Commented => icon(&ic::COMMENT, 12.0).color(p.icon_muted),
        ReviewState::Pending => icon(&ic::CIRCLE_XMARK, 12.0).color(p.icon_faint),
    };
    let avatar = el().key("avatar").size(16.0, 16.0).radius(rundr_ui::tokens::radius::SMALL).fill(bg).center().child(text(letter).font(COUNT).color(fg).single_line().a11y_hidden());
    let name = text(login.to_owned()).font(UI).color(p.text).truncate_fade().key("name").shrink().min_w(0.0);
    row().key(format!("reviewer-{n}")).h(H_SMALL).gap(6.0).center_y().px(6.0).radius(rundr_ui::tokens::radius::SMALL).edge(p.border).label(format!("{login}, {}", state.word())).help(format!("{login}: {}", state.word())).child(avatar).child(name).child(el().key("state-mark").size(14.0, 14.0).center().child(mark))
}

/// The request's labels as badges.
pub fn labels(p: &Pal, d: &RequestDetails) -> El {
    let mut labels = row().key("overview-labels").w_full().flex_wrap().gaps(6.0, 6.0);
    for (n, label) in d.labels.iter().enumerate() {
        labels = labels.child(row().key(format!("label-{n}")).child(opencode_ui::widgets::badge(p, label.clone())));
    }
    labels
}

/// The reviewers as chips of a wrapped line: the avatar, the name and the state's mark; the state in words is the tooltip.
pub fn people(p: &Pal, d: &RequestDetails) -> El {
    let mut people = row().key("overview-reviewers").w_full().flex_wrap().gaps(6.0, 6.0).center_y();
    for (n, r) in d.reviewers.iter().enumerate() {
        people = people.child(reviewer(p, n, &r.login, r.state));
    }
    people
}

/// A small heading over a block of the rail.
fn label(p: &Pal, words: &'static str) -> El {
    text(words).font(SECTION).color(p.muted).single_line()
}

/// The request's block of the rail: its facts, its reviewers and its labels.
pub fn request_block(p: &Pal, f: Facts, details: Option<&RequestDetails>) -> El {
    let mut c = col().key("overview-request").w_full().gap(12.0).child(facts_block(f));
    if let Some(d) = details {
        if !d.reviewers.is_empty() {
            c = c.child(col().key("overview-people").w_full().gap(4.0).child(label(p, "Reviewers")).child(people(p, d)));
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
    let row = |key: &str, label: &str, n: u32, of: u32| Part::<H>::Row(progress_row::build(p, Progress::new(key, label, format!("{n} of {of}"), share(n, of)).value_key("figure", None)).px(12.0).py(8.0));
    let rows = vec![row("overview-review-files", "Files viewed", t.files_viewed, t.files_total), row("overview-review-lines", "Changed lines seen", t.lines_seen, t.lines_total)];
    Some(section::<H>(p, "overview-review", "overview-review-head", "Your review", None, None, rows))
}

/// By kind: the files, the lines and the lines seen of each kind of file, and the total (the closing summary's table, moved here).
pub fn kinds<H: OverviewHost>(p: &'static Pal, v: &Change<H::Views>, px: f32) -> Option<El> {
    let b = v.all_ref().breakdown();
    if b.rows.is_empty() {
        return None;
    }
    let note = if b.total.files == 1 { "1 file".to_owned() } else { format!("{} files", b.total.files) };
    let line = |key: String, label: String, t: &rundr_explain::kinds::KindTally| {
        let seen = rundr_change::kinds::seen_text(t.seen, t.total);
        let share = if t.total == 0 { 0.0 } else { t.seen as f32 / t.total as f32 };
        let figures = vec![
            text(format!("{} {}", t.files, if t.files == 1 { "file" } else { "files" })).font(UI).color(p.muted).single_line().key("files"),
            text(format!("+{}", t.additions)).font(MONO).color(p.diff.add_text).single_line().key("adds"),
            text(format!("\u{2212}{}", t.deletions)).font(MONO).color(p.diff.del_text).single_line().key("dels"),
        ];
        let progress = Progress::new(key, label, format!("{seen} seen"), share).extra(figures).value_key("seen", None);
        progress_row::build(p, progress).min_h(H_LIST).px(px).py(8.0)
    };
    let mut rows: Vec<Part<H>> = b.rows.iter().map(|(kind, t)| Part::Row(line(format!("overview-kinds-grid-{}", kind.word()), kind.label().to_owned(), t))).collect();
    rows.push(Part::Row(line("overview-kinds-grid-total".to_owned(), "Total".to_owned(), &b.total)));
    Some(section::<H>(p, "overview-kinds", "overview-kinds-head", "By kind", Some((note, p.muted)), None, rows))
}

/// "Sent to agents": the notes and questions this space sent that are still going, need the person or were answered and not looked at yet, each with what became of it and the same two actions the notes
/// carry (the Review source "Since your note" and the agent's terminal). None while there is nothing to say: the section is not an empty card.
pub fn sent<H: OverviewHost>(p: &'static Pal, v: &Change<H::Views>, px: f32) -> Option<El> {
    let k = rundr_ui::theme::kit(p.dark);
    let now = rundr_core::model::now_ms() as i64;
    let ago = |now: i64, then: i64| rundr_change::safe::ago(now.max(0) as u64, then / 1000);
    let open: Vec<&rundr_automations::sendrec::Record> = v.sends.records.iter().rev().filter(|r| r.state.is_open() || r.unseen_answer()).take(5).collect();
    if open.is_empty() {
        return None;
    }
    let rows = open
        .iter()
        .map(|r| {
            let l = v.sends.line(r, now, &ago);
            let what = r.places.first().map_or_else(|| "your message".to_owned(), rundr_automations::sendrec::Place::words);
            let what = if r.places.len() > 1 { format!("{what} and {} more", r.places.len() - 1) } else { what };
            let acts: Vec<El> = l
                .acts
                .iter()
                .map(|a| {
                    let (id, key) = (r.id.clone(), format!("sent-{}-{:?}", r.id, a).to_lowercase());
                    match a {
                        rundr_change::sends::Act::ShowChanges => rundr_ui::send_line::act(k, &key, "Show changes").on_press_tx(move |s: &mut H, tx: &mut Tx| s.run("sends.show_changes", serde_json::json!({ "record": id }), tx)),
                        rundr_change::sends::Act::ShowTerminal => rundr_ui::send_line::act(k, &key, "Show").on_press_tx(move |s: &mut H, tx: &mut Tx| s.run("sends.show_terminal", serde_json::json!({ "record": id }), tx)),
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
