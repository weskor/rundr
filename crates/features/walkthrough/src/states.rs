//! What Walkthrough shows when there is nothing to read yet, in the Changes view's language: no walkthrough, one being written, one that could not be made,
//! one that is only a summary. Each is a short title, a muted sentence, and the one thing to do next; at most one button is filled. Nothing here starts a
//! run by itself: "Generate walkthrough" is `change.generate` (which asks before it replaces anything), and no key starts it.
//!
//! The generator reports its phases, not its steps (the model answers all of them at once), so what "arrives" while one is written is the phases: a list
//! of 28 pt rows in the step list's place, the header's tab says `Writing… 2/5`, the ring spins in the header, and Cancel is a faint text button.

use crate::prelude::*;
use rundr_ui::tokens::ty;
use rundr_change::generate::machine::{Event, State};
use rundr_change::generate::{phase_label, product_words};
use rundr_explain::generator::llm::Reason;
use rundr_ui::tokens::border::line_end;
use rundr_change::plan::Card;
use super::{instructions};
use rundr_ui::buttons::leaves_keys;
use rundr_ui::layout::bar::{BAR_H, BAR_PAD, ROW_H};
use rundr_ui::buttons::{text_button};
use crate::stepsview::LIST_W;
use opencode_ui::palette::{Pal, kit};
use opencode_ui::style::{INSTANT, UI, UI_MED, UI_SMALL};
use rune::{El, Tx, col, el, icon, row, text};
use rundr_explain::generator::Phase;
use rundr_explain::model::WalkthroughKind;
use rune_theme_opencode::icons as ic;
use rundr_change::generate::asked;
use rundr_ui::layout::{self, control, space};
use rune_kit::Kit;
use rundr_explain::generator::llm::ModelCliError;

/// The phases a run has, in the order it goes through them: what "2/5" counts.
const PHASES: [Phase; 5] = [Phase::Resolve, Phase::Diff, Phase::Call, Phase::Validate, Phase::Write];

/// How far a run is, as the phases it has said of those every run goes through, and how many there are.
/// The Settings page's section that holds the Walkthrough's model (the page itself is the window's).
pub const MODEL_SECTION: &str = "walkthrough-model";

pub fn written<V: WalkViews>(v: &Change<V>) -> Option<(usize, usize)> {
    let seen = v.lesson.generation.seen()?;
    let said = PHASES.iter().filter(|p| seen.iter().any(|s| s.phase == **p)).count();
    Some((said.max(1), PHASES.len()))
}

/// The Walkthrough tab's name and count: while a run is going on, `Writing… 2 of 5` (phases of the run, not steps); else `Walkthrough` and `2/4 done`, the steps done.
pub fn tab<V: WalkViews>(v: Option<&Change<V>>) -> (&'static str, Option<String>) {
    if let Some((now, total)) = v.and_then(written) {
        return ("Writing\u{2026}", Some(format!("{now} of {total}")));
    }
    let count = v.filter(|v| !v.steps().is_empty()).map(|v| {
        let (done, total) = v.steps_done();
        format!("{done}/{total} done")
    });
    ("Walkthrough", count)
}

/// "Cancel": a ghost text button. It ends the run; the keys stay with the view.
pub fn cancel<H: WalkHost>(p: &Pal) -> El {
    let b = ghost(p, CANCEL, "Cancel").on_press_tx(|s: &mut H, tx: &mut Tx| {
        s.change_generate_cancel();
        tx.blur();
    });
    rundr_ui::widgets::tip(leaves_keys(b), "Stop writing the walkthrough")
}

/// "Cancel" as a 24 pt text button, for a row that has the room of a row.
pub fn cancel_small<H: WalkHost>(p: &Pal) -> El {
    leaves_keys(
        row()
            .key(CANCEL)
            .h(24.0)
            .px(8.0)
            .radius(rundr_ui::tokens::radius::SMALL)
            .center()
            .hover(p.hover)
            .hover_motion(INSTANT, INSTANT)
            .role("button")
            .label("Cancel")
            .help("Stop writing the walkthrough")
            .child(text("Cancel").font(UI_MED).color(p.text)),
    )
    .on_press_tx(|s: &mut H, tx: &mut Tx| {
        s.change_generate_cancel();
        tx.blur();
    })
}

/// A ghost text button of 28.
fn ghost(p: &Pal, key: &'static str, label: &str) -> El {
    rundr_ui::buttons::ghost_button(p, key, label)
}

fn review<H: WalkHost>(p: &Pal) -> El {
    ghost(p, "walk-read-diff", "Read the diff").on_press_tx(|s: &mut H, tx: &mut Tx| s.run("change.mode", serde_json::json!({ "mode": "review" }), tx))
}

/// A state in the page: a block `w` wide, centred, sitting high, as OpenCode's empties do.
fn centred(key: &'static str, w: f32, content: Vec<El>) -> El {
    col().key(key).w_full().grow(1.0).min_h(0.0).items_center().justify_center().pb(160.0).child(col().key(format!("{key}-card")).w(w).gap(4.0).children(content))
}

fn title(p: &Pal, words: &str) -> El {
    text(words.to_owned()).font(UI_MED).color(p.text).key("state-title")
}

fn detail(p: &Pal, words: &str) -> El {
    text(words.to_owned()).font(ty::BODY).color(p.muted).wrap().w_full().key("state-detail")
}

fn actions(items: Vec<El>) -> El {
    col().key("state-actions").w_full().pt(12.0).child(row().gap(8.0).children(items))
}

/// "Uses omp · anthropic/claude-sonnet-5-5" (or why nothing can be used), found before a run.
fn plan<H: WalkHost>(s: &H, p: &Pal) -> Option<El> {
    plan_line(s, kit(p))
}

/// The instructions that apply to this repository, and the way to change them: nothing when none apply.
fn instructions_line<H: WalkHost>(s: &H, v: &CV<H>, p: &Pal, space: &str) -> Option<El> {
    let repo = &v.all_ref().subject.change.as_ref()?.repo_key;
    let applying = s.walk().instructions.applying(repo)?.as_ref()?;
    let words = rundr_change::instructions::applies_words(Some(applying));
    let space = space.to_owned();
    Some(
        row()
            .key("walk-instructions-line")
            .w_full()
            .gap(6.0)
            .center_y()
            .child(icon(&ic::FILE_DOCUMENT, 14.0).color(p.icon_faint).key("instructions-mark"))
            .child(text(words).font(UI).color(p.muted).truncate().min_w(0.0).shrink().key("instructions-words"))
            .child(
                leaves_keys(
                    row()
                        .key("walk-instructions")
                        .h(24.0)
                        .px(6.0).radius(rundr_ui::tokens::radius::SMALL)
                        .center()
                        .hover(p.hover)
                        .hover_motion(INSTANT, INSTANT)
                        .role("button")
                        .label(instructions::BUTTON_LABEL)
                        .help(instructions::BUTTON_LABEL)
                        .child(text("Edit\u{2026}").font(UI_MED).color(p.text)),
                )
                .on_press_tx(move |s: &mut H, tx: &mut Tx| {
                    let _ = s.open_instructions(Some(space.clone()), tx);
                    tx.blur();
                }),
            ),
    )
}

/// No walkthrough yet: what it is and how it is made, which model will make it, and the one filled button.
pub fn none<H: WalkHost>(s: &H, v: &CV<H>, p: &Pal, space: &str) -> El {
    // Where no model can be used, the state is that failure: its cause, the one filled button that fixes it, and the way back to the diff.
    if let Card::Failed(error) = s.walk().plan.card() {
        return plan_failed(s, p, error);
    }
    let mut c = vec![
        title(p, "No walkthrough yet"),
        detail(p, "A walkthrough cuts the change into steps, each with a narration, a diagram that builds up and the code it is about. It takes a model, so it is made on request."),
    ];
    if let Some(line) = plan(s, p) {
        c.push(el().h(8.0).a11y_hidden());
        c.push(line);
    }
    if let Some(line) = instructions_line(s, v, p, space) {
        c.push(el().h(8.0).a11y_hidden());
        c.push(line);
    }
    c.push(actions(vec![text_button(p, GENERATE, "Generate walkthrough", true).on_press_tx(|s: &mut H, tx: &mut Tx| s.run("change.generate", serde_json::Value::Null, tx)), review::<H>(p)]));
    centred("walk-none", 282.0, c)
}

/// No model can be used before a run: who was tried and why, in a sentence, "Choose model…" as the one filled button and "Read the diff" beside it, the library's whole words behind "Show details".
fn plan_failed<H: WalkHost>(s: &H, p: &Pal, error: &ModelCliError) -> El {
    let whole = error.explain();
    let toggle = |b: El| b.on_press_tx(|s: &mut H, _tx: &mut Tx| s.walk_mut().details = !s.walk_mut().details);
    let read = |s: &mut H, tx: &mut Tx| s.run("change.mode", serde_json::json!({ "mode": "review" }), tx);
    rundr_ui::problem::Failed::<H>::new("walk-failed", "No model can be used right now", &told(&whole))
        .details_behind(&product_words(&whole), s.walk().details, toggle)
        .fix(CHOOSE_MODEL, "Choose model\u{2026}", |s: &mut H, tx: &mut Tx| s.run("app.settings", serde_json::json!({ "section": MODEL_SECTION }), tx))
        .quiet("walk-read-diff", "Read the diff", read)
        .build(kit(p))
}

/// A run's phases as rows of the step list's shape: a check for what is done, the busy mark for what is going on, a dot for what is to come.
pub fn phases<V: WalkViews>(k: &Kit, v: &Change<V>, p: &Pal) -> El {
    let Some(seen) = v.lesson.generation.seen() else { return col().key("phases") };
    let mut list = col().key("generate-phases").w_full().px(8.0).role("list").label("Progress");
    let last = seen.len();
    let mut labels: Vec<(String, u8)> = seen.iter().enumerate().map(|(i, s)| (phase_label(s), if i + 1 == last { 1 } else { 0 })).collect();
    if labels.is_empty() {
        labels.push(("Resolve the change".to_owned(), 1));
    }
    // What is still to come of the phases every run goes through.
    for (phase, label) in [(Phase::Validate, "Check the answer"), (Phase::Write, "Write the walkthrough")] {
        if !seen.iter().any(|s| s.phase == phase) {
            labels.push((label.to_owned(), 2));
        }
    }
    for (i, (label, mark)) in labels.into_iter().enumerate() {
        let lead = match mark {
            0 => icon(&ic::CHECK, 14.0).key("done").color(p.icon_faint).a11y_hidden(),
            1 => rundr_ui::widgets::spinner(k, 14.0),
            _ => el().key("later").size(4.0, 4.0).radius(rundr_ui::tokens::radius::round(4.0)).fill(p.border).a11y_hidden(),
        };
        list = list.child(
            row()
                .key(format!("generate-phase-{i}"))
                .w_full()
                .h(ROW_H)
                .px(8.0)
                .gap(6.0)
                .center_y()
                .label(format!("{label}, {}", ["done", "now", "next"][mark as usize]))
                .child(el().key("lead").w(16.0).center().child(lead))
                .child(text(label).font(if mark == 1 { UI_MED } else { UI }).color(if mark == 1 { p.text } else { p.muted }).truncate_fade().min_w(0.0).shrink().key("label")),
        );
    }
    list
}

/// The list column while a walkthrough with no steps is being written: its head ("Progress", how far) and the phases. Cancel is in the page's block, beside "Read the diff".
pub fn phases_column<H: WalkHost>(s: &H, v: &CV<H>, p: &Pal) -> El {
    let _ = s;
    let (now, total) = written(v).unwrap_or((1, PHASES.len()));
    let head = row()
        .key("steps-head")
        .w_full()
        .h(BAR_H)
        .px(BAR_PAD)
        .gap(6.0)
        .center_y()
        .child(text("Progress").font(UI_MED).color(p.text).single_line().key("steps-title"))
        .child(text(format!("{now} of {total}")).font(ty::SMALL).color(p.muted).single_line().key("steps-progress").help("Phases of the run"));
    line_end(col().key("step-list").w(LIST_W).h_full().fill(p.bg_base), p.border).child(head).child(phases(kit(p), v, p))
}

/// The page while a run goes on over a change that has no steps yet: what is happening, and Cancel beside "Read the diff". The busy mark is the current phase's, in the list.
pub fn generating<H: WalkHost>(s: &H, v: &CV<H>, p: &Pal) -> El {
    let c = vec![
        title(p, "Writing the walkthrough\u{2026}"),
        detail(p, &format!("{} is writing it for this change. Its answer is checked against the diff before anything is saved, and the steps appear here when it is.", who(s, v))),
        actions(vec![cancel::<H>(p), review::<H>(p)]),
    ];
    centred("walk-generating", 282.0, c)
}

/// What a failed run said, as a person reads it: who was tried and why for each program, then what to do. The library's lines (`explain`) name the programs as the shell does.
fn told(whole: &str) -> String {
    let mut parts = whole.split("\n\n");
    let head = parts.next().unwrap_or_default();
    let fix = parts.next().unwrap_or_default().trim();
    let lines: Vec<&str> = head.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    // One line per program tried follows "Neither … can be used."; with one program tried the single line says it.
    let causes = if lines.len() > 1 { lines[1..].join(" \u{b7} ") } else { lines.first().copied().unwrap_or_default().to_owned() };
    let causes = causes.trim_end_matches('.');
    product_words(&if fix.is_empty() { format!("{causes}.") } else { format!("{causes}. {fix}") })
}

/// A run that could not use its model, or whose answer failed its checks twice, over a change with no steps: the cause and the fix in a sentence, the one filled button that does the fix, and the raw words behind Details.
pub fn failed<H: WalkHost>(s: &H, v: &CV<H>, p: &Pal) -> El {
    let k = kit(p);
    let open = s.walk().details;
    let toggle = |b: El| b.on_press_tx(|s: &mut H, _tx: &mut Tx| s.walk_mut().details = !s.walk_mut().details);
    let again = |s: &mut H, tx: &mut Tx| s.run("change.generate", serde_json::Value::Null, tx);
    let choose = |s: &mut H, tx: &mut Tx| s.run("app.settings", serde_json::json!({ "section": MODEL_SECTION }), tx);
    let problem = match &v.lesson.generation.state {
        State::Failed(error) => {
            let whole = error.explain();
            let failed = rundr_ui::problem::Failed::<H>::new("walk-failed", "The walkthrough could not be made", &told(&whole)).details_behind(&product_words(&whole), open, toggle);
            // Trying again helps only where the program did run: for a missing or signed-out one, the fix is another model.
            if matches!(error.reason, Reason::Timeout | Reason::Exit | Reason::Envelope | Reason::Empty | Reason::TooLarge | Reason::Spawn) {
                failed.fix(TRY_AGAIN, "Try again", again).quiet(CHOOSE_MODEL, "Choose model\u{2026}", choose)
            } else {
                failed.fix(CHOOSE_MODEL, "Choose model\u{2026}", choose).quiet(TRY_AGAIN, "Try again", again)
            }
        }
        State::Summary { reasons } | State::Kept { reasons } => rundr_ui::problem::Failed::<H>::new("walk-failed", "The model\u{2019}s answer failed its checks", "It failed them twice, so nothing was written. Try again, or choose another model.")
            .details_behind(&reasons.join("\n"), open, toggle)
            .fix(TRY_AGAIN, "Try again", again)
            .quiet(CHOOSE_MODEL, "Choose model\u{2026}", choose),
        _ => rundr_ui::problem::Failed::<H>::new("walk-failed", "The walkthrough could not be made", "Try again, or choose another model.").fix(TRY_AGAIN, "Try again", again).quiet(CHOOSE_MODEL, "Choose model\u{2026}", choose),
    };
    problem.build(k)
}

/// A walkthrough the generator could only summarise: the summary, how many checks failed (the ids of them behind "Show details"), and "Try again" (which asks first).
pub fn summary<H: WalkHost>(s: &H, v: &CV<H>, p: &Pal) -> El {
    let Some(w) = v.lesson.walkthrough.as_ref().filter(|w| w.kind != WalkthroughKind::Walkthrough || w.steps.is_empty()) else { return col() };
    let mut c = vec![title(p, &w.title), detail(p, &w.summary)];
    let reasons: &[String] = w.meta.fallback_reasons.as_deref().unwrap_or(&[]);
    if !reasons.is_empty() {
        let open = s.walk().details;
        let n = reasons.len();
        c.push(el().h(8.0).a11y_hidden());
        c.push(text(format!("{n} {} failed, so there are no steps to show.", if n == 1 { "check" } else { "checks" })).font(UI_SMALL).color(p.muted).wrap().w_full().key("reasons-title"));
        c.push(
            leaves_keys(
                row()
                    .key("walk-reasons-toggle")
                    .h(24.0)
                    .px(6.0)
                    .gap(2.0)
                    .radius(rundr_ui::tokens::radius::SMALL)
                    .center_y()
                    .self_start()
                    .hover(p.hover)
                    .hover_motion(INSTANT, INSTANT)
                    .role("button")
                    .expanded(open)
                    .label("Show details")
                    .child(text(if open { "Hide details" } else { "Show details" }).font(UI_MED).color(p.muted).single_line())
                    .child(icon(if open { &ic::CHEVRON_DOWN } else { &ic::CHEVRON_RIGHT }, 16.0).color(p.icon_muted)),
            )
            .on_press_tx(|s: &mut H, _tx: &mut Tx| s.walk_mut().details = !s.walk_mut().details),
        );
        if open {
            for (i, r) in reasons.iter().enumerate() {
                c.push(text(r.clone()).font(ty::MONO).color(p.muted).wrap_anywhere().selectable(true).w_full().key(format!("reason-{i}")));
            }
        }
    }
    if let Some(line) = plan(s, p) {
        c.push(el().h(8.0).a11y_hidden());
        c.push(line);
    }
    let mut buttons = vec![text_button(p, GENERATE, "Try again", true).on_press_tx(|s: &mut H, tx: &mut Tx| s.run("change.generate", serde_json::Value::Null, tx))];
    buttons.push(review::<H>(p));
    c.push(actions(buttons));
    centred("walk-summary", 360.0, c)
}

/// What a regeneration that failed left, over a walkthrough that was kept: one 32 pt row in the step list, with Dismiss.
pub fn kept_row<H: WalkHost>(v: &CV<H>, p: &Pal) -> Option<El> {
    if v.steps().is_empty() {
        return None;
    }
    let words = match &v.lesson.generation.state {
        State::Summary { .. } | State::Kept { .. } => "The new answer failed its checks, so this one was kept",
        State::Failed(_) => "It could not be written again, so this one was kept",
        _ => return None,
    };
    // Why the answer failed its checks, for whoever wants to know: the reasons, a line each, in the row's tooltip.
    let why = match &v.lesson.generation.state {
        State::Kept { reasons } if !reasons.is_empty() => format!("{words}:\n{}", reasons.join("\n")),
        _ => words.to_owned(),
    };
    let dismiss = leaves_keys(
        row()
            .key("walk-kept-dismiss")
            .h(24.0)
            .px(8.0).radius(rundr_ui::tokens::radius::SMALL)
            .center()
            .hover(p.hover)
            .hover_motion(INSTANT, INSTANT)
            .role("button")
            .label("Dismiss")
            .child(text("Dismiss").font(UI_MED).color(p.text)),
    )
    .on_press_tx(|s: &mut H, tx: &mut Tx| {
        if let Some(v) = s.change_front().map(str::to_owned).and_then(|id| s.view_mut(&id)) {
            v.lesson.generation.send(Event::Dismiss);
        }
        tx.blur();
    });
    Some(
        row()
            .key("walk-kept")
            .w_full()
            .h(32.0)
            .px(8.0)
            .gap(6.0)
            .center_y()
            .role("status")
            .label(words)
            .help(why)
            .child(icon(&ic::WARNING, 13.0).key("kept-mark").color(p.warning))
            .child(text(words).font(UI).color(p.muted).truncate().min_w(0.0).shrink().key("kept-words"))
            .child(dismiss),
    )
}

/// A walkthrough written with instructions of the person's own: a quiet 28 pt row in the step list with the way to change them.
pub fn written_with<H: WalkHost>(s: &H, v: &CV<H>, p: &Pal) -> Option<El> {
    let scope = v.lesson.walkthrough.as_ref()?.meta.instructions.as_ref()?.scope;
    let word = rundr_change::instructions::scope_word(scope);
    let words = "Custom instructions".to_owned();
    let said = format!("Written with your {word} instructions");
    let space = s.change_front().unwrap_or_default().to_owned();
    let edit = leaves_keys(
        row()
            .key("walk-instructions")
            .h(24.0)
            .px(6.0).radius(rundr_ui::tokens::radius::SMALL)
            .center()
            .hover(p.hover)
            .hover_motion(INSTANT, INSTANT)
            .role("button")
            .label(instructions::BUTTON_LABEL)
            .help(instructions::BUTTON_LABEL)
            .child(text("Edit\u{2026}").font(UI_MED).color(p.muted)),
    )
    .on_press_tx(move |s: &mut H, tx: &mut Tx| {
        let _ = s.open_instructions(Some(space.clone()), tx);
        tx.blur();
    });
    Some(
        row()
            .key("walk-written-with")
            .w_full()
            .h(ROW_H)
            .px(8.0)
            .gap(6.0)
            .center_y()
            .role("status")
            .label(format!("Custom instructions: {word}"))
            .help(said)
            .child(icon(&ic::FILE_DOCUMENT, 14.0).key("instructions-mark").color(p.icon_faint))
            .child(text(words).font(UI).color(p.muted).truncate().min_w(0.0).shrink().key("instructions-words"))
            .child(edit),
    )
}

/// While a commit or the uncommitted changes are the source: the walkthrough explains all changes, so a state says so, with the way back (the one filled
/// button) and, for a commit, the steps that are about its files as rows that go to them.
pub fn source<H: WalkHost>(v: &CV<H>, p: &Pal) -> El {
    let paths: std::collections::HashSet<&str> = v.subject.index.iter().flat_map(|i| i.files.iter().map(|f| f.path.as_str())).collect();
    let steps: Vec<(usize, &str)> = v.all_ref().steps().iter().enumerate().filter(|(_, st)| st.paths().iter().any(|f| paths.contains(f))).map(|(n, st)| (n, st.title.as_str())).collect();
    let worktree = v.is_local_tree();
    let (what, why) = if worktree {
        ("Walkthroughs cover committed changes", "They are written for the commits of the change. What is on disk and not committed yet is read in Review.")
    } else {
        ("The walkthrough covers all changes", "It explains the whole change, so it is read in All changes. This commit is one part of it.")
    };
    let mut c = vec![title(p, what), detail(p, why)];
    c.push(actions(vec![text_button(p, "commit-card-all", "Go to All changes", true).on_press_tx(|s: &mut H, tx: &mut Tx| s.run("change.commit", serde_json::json!({ "to": "all" }), tx))]));
    if !steps.is_empty() && !worktree {
        c.push(el().h(12.0).a11y_hidden());
        c.push(text("Steps in this commit\u{2019}s files").font(UI_SMALL).color(p.muted).key("heading"));
        for (n, name) in steps {
            c.push(
                leaves_keys(
                    row()
                        .key(format!("commit-step-{n}"))
                        .w_full()
                        .h(ROW_H)
                        .px(8.0)
                        .center_y().radius(rundr_ui::tokens::radius::CONTROL)
                        .hover(p.hover)
                        .hover_motion(INSTANT, INSTANT)
                        .role("button")
                        .label(format!("{}. {name}", n + 1))
                        .child(text(format!("{}. {name}", n + 1)).font(UI).color(p.muted).truncate_fade().min_w(0.0).shrink()),
                )
                .on_press_tx(move |s: &mut H, tx: &mut Tx| {
                    s.change_commit_step(n, tx);
                    tx.blur();
                }),
            );
        }
    }
    centred(if worktree { "worktree-walkthrough" } else { "commit-walkthrough" }, 320.0, c)
}

/// The key a script presses the button by (the states' and the header's, only one of which is drawn at once).
pub const GENERATE: &str = "change-generate";

pub const CANCEL: &str = "change-generate-cancel";

/// The key a script presses "Choose model…" by, and "Try again".
pub const CHOOSE_MODEL: &str = "change-choose-model";

pub const TRY_AGAIN: &str = "change-try-again";

/// Who the run asks, for the card's sentence: the agent and model the model call named (`Claude Code`, `omp (anthropic/claude-sonnet-5-5)`), or what the
/// plan says will be used (`Auto: omp · anthropic/claude-sonnet-5-5`) before the call, or "The model" where neither is known.
pub fn who<H: WalkHost>(s: &H, v: &CV<H>) -> String {
    let call = v.lesson.generation.seen().and_then(|seen| seen.iter().rev().find(|p| p.phase == Phase::Call));
    product_words(&call.map(|p| asked(p).to_owned()).or_else(|| s.walk().plan.ready().map(|plan| plan.label())).unwrap_or_else(|| "The model".to_owned()))
}

/// What will be used, before a run: `Uses omp · anthropic/claude-sonnet-5-5`, found off the UI thread ([`crate::plan`]). While it is being found a
/// spinner says so; where nothing can be used the reason is the card's, in full, as a failed run's is. Nothing before the first look (a scene).
pub fn plan_line<H: WalkHost>(s: &H, k: &Kit) -> Option<El> {
    let c = &k.c;
    let card = s.walk().plan.card();
    let loading = matches!(card, Card::Loading);
    // The plan that was found a moment after "Checking which model…" showed waits out its hold (`rundr_ui::loading`).
    let held = rundr_ui::loading::held("walk-plan-loading", loading);
    if loading || held {
        return Some(rundr_ui::motion::loading(
            row()
                .key("walk-plan")
                .h(control::REGULAR)
                .gap(space::SM)
                .items_center()
                .label("Checking which model will be used")
                .child(rundr_ui::widgets::spinner(k, layout::icon::SMALL))
                .child(text("Checking which model will be used\u{2026}").font(k.ty.ui).color(c.text_faint).single_line()),
        ));
    }
    match card {
        Card::Idle | Card::Loading => None,
        Card::Ready(plan) => {
            let label = product_words(&plan.label());
            let change = rundr_ui::buttons::ghost_button(rundr_ui::theme::pal(k.dark), "walk-plan-change", "Change\u{2026}").on_press_tx(|s: &mut H, tx: &mut Tx| s.run("app.settings", serde_json::json!({ "section": MODEL_SECTION }), tx));
            Some(
                col()
                    .key("walk-plan")
                    .gap(rundr_ui::tokens::space::S1)
                    .label(format!("Uses {label}"))
                    .child(
                        row()
                            .gap(space::SM)
                            .items_center()
                            .child(text("Uses").font(k.ty.ui).color(c.text_muted).single_line())
                            .child(text(label).font(ty::BODY_MED).color(c.text_base).key("walk-plan-label").wrap().selectable(true)),
                    )
                    .child(row().key("walk-plan-change-row").child(leaves_keys(change))),
            )
        }
        // A failure is the whole state (`none` shows it as one), not a line.
        Card::Failed(_) => None,
    }
}
