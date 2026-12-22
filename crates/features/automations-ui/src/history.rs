//! A history list: one line per thing an automation did, newest first: when, what happened in words, what the script returned (what was sent, to whom, or why nothing was), the exact text
//! sent, or the failure. The same list is an automation's own (the inspector) and a workspace's (its view's History tab).

use opencode_ui::palette::Pal;
use opencode_ui::widgets::{BODY, BODY_MED};
use rundr_automations::model::Outcome;
use rune::{Direction, El, Tx, col, icon, row, text};
use rundr_ui::tokens::border::Borders as _;
use rune_theme_opencode::icons as ic;

use super::model::Line;
use super::parts::{CODE, META, Reach as _, code_card, dot};
use rundr_ui::when;
use crate::*;

/// How an outcome reads beside its time: every run says how it ended (fired, late, skipped, failed, …), the failures in the danger ink.
fn note(outcome: Outcome) -> Option<&'static str> {
    match outcome {
        Outcome::Fired => Some("fired"),
        Outcome::Late => Some("late"),
        Outcome::Skipped => Some("skipped"),
        Outcome::Disabled => Some("not run"),
        Outcome::Failed => Some("failed"),
        Outcome::Expired => Some("expired"),
    }
}

/// What each line of a history names, by whose history it is.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Of {
    /// One automation's: the space it ran in.
    Automation,
    /// One space's: the automation.
    Space,
    /// Every space's: both.
    All,
}

/// The history as a column.
pub fn list<H: AutosView>(s: &H, p: &Pal, key: &'static str, lines: &[Line], of: Of, limit: usize) -> El {
    let now = autos_now(s);
    let mut out = col().key(key).w_full().gap(2.0);
    if lines.is_empty() {
        return out.child(text(if of == Of::Automation { "Nothing yet: it has not run." } else { "Nothing has run yet." }).font(BODY).color(p.faint).key(format!("{key}-none")));
    }
    for (i, line) in lines.iter().take(limit).enumerate() {
        out = out.child(entry(s, p, key, i, line, of, now));
    }
    if lines.len() > limit {
        let more = lines.len() - limit;
        out = out.child(
            row()
                .key(format!("{key}-more"))
                .role("button")
                .reach()
                .label("Show more")
                .h(rundr_ui::tokens::space::H_CONTROL)
                .px(6.0).radius(rundr_ui::tokens::radius::SMALL)
                .center_y()
                .hover(p.hover)
                .on_press(move |s: &mut H, tx: &mut Tx| {
                    tx.instant();
                    s.autos_mut().history_shown += 20;
                })
                .child(text(format!("Show {} more", more.min(20))).font(BODY_MED).color(p.muted)),
        );
    }
    out
}

fn entry<H: AutosView>(s: &H, p: &Pal, key: &str, i: usize, line: &Line, of: Of, now: i64) -> El {
    let slot = format!("{key}/{i}/{}", line.at);
    let open = s.autos().open_folds.contains(&slot);
    let failed = line.outcome == Outcome::Failed;
    // What happened comes first, in the text ink with its dot; when and where are muted; how the run started is faint.
    let mut head = row().w_full().gap(8.0).center_y().flex_wrap();
    if let Some(n) = note(line.outcome) {
        head = head.child(row().gap(4.0).center_y().child(dot(p, if failed { super::model::Dot::Failed } else if line.outcome == Outcome::Fired { super::model::Dot::Active } else { super::model::Dot::Paused })).child(text(n).font(super::parts::META_MED).color(if failed { parts::danger(p) } else { p.text })));
    }
    head = head.child(text(when::ago(line.at, now)).font(META).color(p.muted).help(when::full(line.at)));
    if of != Of::Automation {
        head = head.child(text(line.name.clone()).font(META).color(p.text).truncate_fade().max_w(220.0));
    }
    if of != Of::Space && !line.workspace.is_empty() {
        head = head.child(text(line.workspace.clone()).font(META).color(p.muted).truncate_fade().max_w(160.0));
    }
    if line.replayed {
        head = head.child(row().key(format!("{key}-{i}-replayed")).h(18.0).px(6.0).radius(rundr_ui::tokens::radius::SMALL).center().edge(p.border).help("It happened while this automation was not listening (paused, or rundr was closed) and was still true when it listened again").child(text("replayed").font(META).color(p.muted)));
    }
    if line.uncertain {
        head = head.child(row().key(format!("{key}-{i}-uncertain")).gap(4.0).center_y().help("The call to the terminal did not come back, so it is not known whether the text went in. It was not sent again").child(dot(p, super::model::Dot::Waiting)).child(text("may have been sent").font(META).color(p.muted)));
    }
    if line.warned {
        head = head.child(row().key(format!("{key}-{i}-warned")).gap(4.0).center_y().help("The agent was no longer at rest when the text went in (the core cannot send only to an agent that is done). It was not sent again").child(dot(p, super::model::Dot::Waiting)).child(text("sent into a changed state").font(META).color(p.muted)));
    }
    head = head.child(text(line.event.clone()).font(META).color(p.faint).truncate_fade().dir(Direction::Auto));
    // The tab a message went to is named by what its agent is doing (its title): the address is a machine id, and with two agents in a space the line says which one got the message.
    let to = match &line.to {
        Some(address) => format!("{} \u{b7} in {}", line.output, s.terminal_label(address, 40).map_or_else(|| "the agent's tab".to_owned(), |label| format!("\u{201c}{label}\u{201d}"))),
        None => line.output.clone(),
    };
    let mut body = col().grow(1.0).shrink().min_w(0.0).gap(2.0).child(head).child(text(to.lines().next().unwrap_or("").to_owned()).font(BODY).color(if failed { parts::danger(p) } else { p.muted }).w_full().wrap());
    if open {
        if let Some(sent) = &line.sent {
            body = body.child(col().w_full().pt(4.0).child(text("Sent exactly").font(META).color(p.faint)).child(code_card(s, p, &format!("{slot}/sent"), sent, CODE)));
        }
        if to.lines().count() > 1 {
            body = body.child(col().w_full().pt(4.0).child(code_card(s, p, &format!("{slot}/output"), &to, CODE)));
        }
        if let Some(exit) = line.exit {
            body = body.child(text(format!("Exit code {exit}")).font(META).color(p.faint));
        }
    }
    let expandable = line.sent.is_some() || to.lines().count() > 1 || line.exit.is_some();
    let mut e = row().key(format!("{key}-{i}")).w_full().px(6.0).py(6.0).radius(rundr_ui::tokens::radius::CONTROL).items_start().child(body);
    if expandable {
        e = e.role("button").reach().label("Show what was sent").expanded(open).hover(p.hover).on_press(move |s: &mut H, tx: &mut Tx| {
            tx.instant();
            if !s.autos_mut().open_folds.remove(&slot) {
                s.autos_mut().open_folds.insert(slot.clone());
            }
        });
    }
    if expandable {
        e = e.child(icon(&ic::CHEVRON_DOWN, 16.0).color(p.icon_muted).rotate(if open { std::f32::consts::PI } else { 0.0 }));
    }
    e
}
