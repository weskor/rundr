//! The inspector: the title with its status and its actions (turn it on or pause it, try it, edit it); the banner of what waits for you or stopped by itself; one sentence of what it does; what happened, once
//! something did; its message and how it is delivered; and the rest (its event or schedule, the spaces, who made it) folded under Details.

use opencode_ui::palette::Pal;
use opencode_ui::popup::{Align, Menu, MenuButton as _};
use opencode_ui::widgets::{BODY, BODY_MED, button};
use rundr_automations::model::{Action, Mode, Outcome, Source, Status, Target, Trigger};
use rune::{Direction, El, Tx, col, el, icon, row, text};
use rune_theme_opencode::icons as ic;
use rune_kit::{ButtonVariant, ControlSize, Kit};
use rundr_ui::page::{Tone, banner};
use rundr_ui::when;
use rundr_ui::tokens::border::Borders as _;

use super::mode;
use super::model::{Dot, Row};
use super::parts::{self, CODE, META, META_MED, Reach as _, TITLE, chip, code_card, field, row_dot, more_button, section, warn};
use super::{history, model, words};
use crate::*;

/// The inspector of `r`. `workspace_view`: the page is one workspace's own view.
pub fn inspector<H: AutosView>(s: &H, p: &Pal, r: &Row, workspace_view: bool) -> El {
    let now = autos_now(s);
    let mut article = col().key("auto-detail").role("article").w_full().gap(28.0).child(header(s, p, r));
    for failure in failed::of_row(s, rundr_ui::theme::kit(s.dark()), &r.id) {
        article = article.child(failure);
    }
    if let Some(b) = notice::<H>(p, rundr_ui::theme::kit(s.dark()), r) {
        article = article.child(b);
    }
    article = article.child(summary_block(p, r, now));
    // What came of it comes before how it is set up: that is what a person opens an automation for.
    article = article.children(happened_section(s, p, r, now));
    article = article.child(message_section(s, p, r));
    if let Action::Code { args: Some(args), .. } = &r.def.action {
        let pretty = serde_json::to_string_pretty(args).unwrap_or_else(|_| args.to_string());
        article = article.child(section("auto-section-args", p, "Arguments", Some(text("Passed to the script as input.args").font(BODY).color(p.muted).wrap()), code_card(s, p, &format!("{}/args", r.id), &pretty, CODE)));
    }
    article.child(details_section(s, p, r, workspace_view, now))
}

/// The words of the button that turns `r` on: one that never ran by the person's own choice is turned on, one that did is resumed.
pub fn turn_on(r: &Row) -> &'static str {
    if r.example || r.dot == Dot::Waiting { "Turn on" } else { "Resume" }
}

/// "Details", folded: the event or schedule it waits for, the spaces it works in, who made it and its limits.
fn details_section<H: AutosView>(s: &H, p: &Pal, r: &Row, workspace_view: bool, now: i64) -> El {
    let slot = format!("{}/details", r.id);
    let open = s.autos().open_folds.contains(&slot);
    let toggle = row()
        .key("auto-details")
        .role("button")
        .reach()
        .label("Details")
        .expanded(open)
        .self_start()
        .h(rundr_ui::tokens::space::H_CONTROL)
        .px(6.0)
        .gap(6.0)
        .center_y().radius(rundr_ui::tokens::radius::CONTROL)
        .hover(p.hover)
        .on_press(move |s: &mut H, tx: &mut Tx| {
            tx.instant();
            if !s.autos_mut().open_folds.remove(&slot) {
                s.autos_mut().open_folds.insert(slot.clone());
            }
        })
        .child(text("Details").font(BODY_MED).color(p.muted))
        .child(icon(&ic::CHEVRON_DOWN, 14.0).color(p.icon_muted).rotate(if open { 0.0 } else { -std::f32::consts::FRAC_PI_2 }).rotate_motion(rune::Anim::INSTANT));
    let mut out = col().key("auto-section-details").w_full().gap(16.0).child(rundr_ui::tokens::border::rule_h(p.border)).child(toggle);
    if open {
        out = out.child(footer(p, r, now));
        if r.is_global() && !workspace_view && !r.workspaces.is_empty() {
            out = out.child(workspaces_section(s, p, r, now));
        }
    }
    out
}

fn header<H: AutosView>(s: &H, p: &Pal, r: &Row) -> El {
    let status_ink = match r.dot {
        Dot::Active => p.text,
        Dot::Failed => parts::danger(p),
        _ => p.muted,
    };
    let status = row().gap(6.0).center_y().child(row_dot(p, r.dot, &r.listens)).child(text(r.status.clone()).font(BODY).color(status_ink));
    let mut sub = row().key("auto-detail-status").w_full().mt(4.0).flex_wrap().gap(8.0).center_y().child(status);
    if let Some(at) = r.last {
        sub = sub.child(text("\u{b7}").font(BODY).color(p.faint)).child(text(format!("fired {}", when::ago(at, autos_now(s)))).font(BODY).color(p.muted));
    }
    let id = r.id.clone();
    let mut actions = row().key("auto-detail-actions").gap(8.0).center_y();
    if !r.finished() {
        let paused = r.paused();
        // While the command waits the button says what is being done and is disabled; the busy glyph comes after the loading delay.
        let waiting = [(true, "Pausing\u{2026}"), (false, "Resuming\u{2026}")].into_iter().find(|(pausing, _)| s.autos().calls.pending_with(&format!("{}:{id}:", if *pausing { "pause" } else { "resume" })));
        let label = match waiting {
            Some((_, doing)) => doing,
            None if paused => turn_on(r),
            None => "Pause",
        };
        let id = id.clone();
        actions = actions.children(failed::glyph(rundr_ui::theme::kit(s.dark()), &format!("pause:{id}"), waiting.is_some()));
        // An active one is paused by its switch in the list and from the menu; the button is for turning it on again (the banner of one that failed or waits for a review has its own), and says what is being done.
        actions = actions.children(((paused && !matches!(r.dot, Dot::Failed | Dot::Waiting)) || waiting.is_some()).then(|| {
            button(label, ButtonVariant::Neutral)
                .control_size(ControlSize::Regular)
                .disabled(waiting.is_some())
                .on_press(move |s: &mut H, tx: &mut Tx| if paused { autos_resume_ask(s, &id, tx) } else { autos_pause(s, &id) })
                .build(rundr_ui::theme::kit(s.dark()))
                .key("auto-pause-resume")
        }));
    }
    if trial::offered(r) {
        let id = id.clone();
        actions = actions.child(button("Try it", ButtonVariant::Neutral).control_size(ControlSize::Regular).on_press(move |s: &mut H, tx: &mut Tx| autos_event(s, mode::Event::AskTry { id: id.clone() }, tx)).build(rundr_ui::theme::kit(s.dark())).key("auto-try"));
    }
    let edit_id = id.clone();
    actions = actions.child(button("Edit", ButtonVariant::Neutral).control_size(ControlSize::Regular).on_press(move |s: &mut H, tx: &mut Tx| autos_event(s, mode::Event::Edit { id: edit_id.clone() }, tx)).build(rundr_ui::theme::kit(s.dark())).key("auto-edit"));
    let anchor = "auto-detail-more".to_owned();
    let open = s.menu_open_at(&anchor);
    let menu_row = r.clone();
    let more = more_button(p, &anchor, open).menu_button(anchor.clone(), move |s: &mut H, tx: &mut Tx| {
        let menu: Menu = super::list::menu_of(&menu_row, true).align(Align::End);
        let row = menu_row.clone();
        s.show_menu(menu, "auto-detail-more", tx, Box::new(move |s: &mut dyn AutosHost, picked: Option<&str>, tx: &mut Tx| {
            if let Some(picked) = picked {
                super::list::act(s, &row, picked, tx);
            }
        }));
    });
    // One stop of Tab, the arrows inside.
    let actions = rundr_ui::roving::toolbar(actions.child(more), "Actions");
    col().key("auto-detail-head").w_full().gap(24.0).child(row().w_full().gap(24.0).items_start().child(col().grow(1.0).shrink().min_w(0.0).child(text(r.name.clone()).key("auto-detail-name").font(TITLE).color(p.text).truncate_fade().dir(Direction::Auto)).child(sub)).child(actions)).child(rundr_ui::tokens::border::rule_h(p.border))
}

/// The banner for what waits for you, stopped by itself, or cannot work here.
fn notice<H: AutosView>(p: &Pal, k: &Kit, r: &Row) -> Option<El> {
    let id = r.id.clone();
    let resume = move |label: &'static str, key: &'static str| {
        let id = id.clone();
        row()
            .key(key)
            .role("button")
            .reach()
            .label(label)
            .h(rundr_ui::tokens::space::H_CONTROL)
            .px(10.0).radius(rundr_ui::tokens::radius::CONTROL)
            .center()
            .fill(p.layer2)
            .hover(p.layer3)
            .on_press(move |s: &mut H, tx: &mut Tx| autos_resume_ask(s, &id, tx))
            .child(text(label).font(META_MED).color(p.text))
    };
    let output = {
        let id = r.id.clone();
        row().key("auto-show-output").role("button").reach().label("Show last output").h(rundr_ui::tokens::space::H_CONTROL).px(10.0).radius(rundr_ui::tokens::radius::CONTROL).center().hover(p.hover).on_press(move |s: &mut H, tx: &mut Tx| autos_event(s, mode::Event::ShowOutput { id: id.clone() }, tx)).child(text("Show last output").font(META_MED).color(p.muted))
    };
    let fix = {
        let r = r.clone();
        row()
            .key("auto-fix")
            .role("button")
            .reach()
            .label("Fix with agent")
            .help("Asks the space\u{2019}s agent to read what failed and make a corrected copy, which arrives paused")
            .h(rundr_ui::tokens::space::H_CONTROL)
            .px(10.0).radius(rundr_ui::tokens::radius::CONTROL)
            .center()
            .fill(p.layer2)
            .hover(p.layer3)
            .on_press(move |s: &mut H, tx: &mut Tx| describe::fix_with_agent(s, &r, tx))
            .child(text("Fix with agent").font(META_MED).color(p.text))
    };
    match r.dot {
        Dot::Waiting => Some(banner(
            k,
            "auto-banner-review",
            Tone::Waits,
            "Waiting for your review",
            &format!("{}. It is paused: nothing it says reaches an agent until you read what it will do below and turn it on.", r.reason.clone().unwrap_or_default().trim_end_matches('.')),
            vec![resume(turn_on(r), "auto-resume-review")],
        )),
        Dot::Failed => Some(banner(k, "auto-banner-failed", Tone::Failed, &r.status, r.reason.as_deref().unwrap_or(""), vec![fix, resume("Resume", "auto-resume-failed"), output])),
        _ => r.unavailable.as_ref().map(|why| banner(k, "auto-banner-unavailable", Tone::Note, "Not available here", why, Vec::new())),
    }
}

/// What the automation does, in one sentence, and under it a timer's next run or why it is not listening.
fn summary_block(p: &Pal, r: &Row, now: i64) -> El {
    let mut lines = col().key("auto-summary-block").w_full().gap(4.0).child(text(format!("{}.", r.summary.trim_end_matches('.'))).key("auto-detail-summary").font(BODY).color(p.text).wrap().dir(Direction::Auto));
    if let Some(at) = r.next.filter(|_| r.dot == Dot::Active && r.listens.is_yes()) {
        lines = lines.child(text(format!("Next run {} \u{b7} {}", when::until(at, now), words::clock(at, &r.def.tz))).font(META).color(p.muted));
    }
    // Listening is what "Active" means, so it is said only when it is not so ([`rundr_automations::listening`]): an engine that is down, older, handing over or without its source says why.
    if let Some(why) = r.listens.words() {
        lines = lines.child(row().key("auto-listening").gap(6.0).center_y().child(el().size(6.0, 6.0).radius(rundr_ui::tokens::radius::round(6.0)).ring(p.warning).a11y_hidden()).child(text(why).font(META).color(warn(p)).wrap()));
    }
    lines
}

/// The message: what the automation sends (its prompt, with the data references as chips; its script; its command), where it goes and how it is delivered.
fn message_section<H: AutosView>(s: &H, p: &Pal, r: &Row) -> El {
    let to: Option<Target> = r.def.action.to().cloned();
    let how = words::mode(&r.def.action, to.as_ref(), r.def.mode).map(|name| (name, words::how(r.def.mode)));
    let title = match &r.def.action {
        Action::Prompt { .. } => "Message",
        Action::Code { .. } => "Script",
        Action::Shell { .. } => "Command",
    };
    let mut words_col = col().w_full().gap(2.0).child(text(words::does(&r.def.action, to.as_ref())).font(BODY).color(p.muted).wrap());
    if r.customised {
        words_col = words_col.child(text("This space has its own version: the global automation stays as it is.").font(META).color(p.muted).wrap().key("auto-customised"));
    }
    if let Some((name, says)) = how {
        // A message that is held is a name, its meaning in the tooltip. One that goes without the person is a caveat: said in full, led by the info mark.
        let line = |words: String| text(words).key("auto-delivery").font(META).color(p.muted);
        words_col = words_col.child(if r.def.mode == Mode::Send {
            row().w_full().gap(6.0).items_start().child(el().pt(1.0).child(icon(&ic::INFO, 14.0).color(p.icon_muted).a11y_hidden())).child(line(format!("{name}: {says}")).wrap().grow(1.0).shrink().min_w(0.0))
        } else {
            row().child(line(name.to_owned()).help(words::capital(says)))
        });
    }
    let slot = format!("{}/action", r.id);
    let mut content = col().w_full().gap(10.0);
    content = content.child(match &r.def.action {
        Action::Prompt { prompt, .. } => parts::message_card(s, p, &slot, prompt),
        Action::Code { code, .. } => code_card(s, p, &slot, code, CODE),
        Action::Shell { command } => code_card(s, p, &slot, command, CODE),
    });
    if let Action::Shell { command } = &r.def.action {
        let approved = r.def.shell_approved.as_deref() == Some(command.as_str());
        let allowed = autos_settings(s).allow_shell;
        let line = match (allowed, approved) {
            (false, _) => "Shell actions are off: turn on \u{201c}Allow shell actions in automations\u{201d} in Settings.",
            (true, false) => "This exact command is not approved yet: open Edit and approve it.",
            (true, true) => "Approved by you, exactly as shown. It runs in the space's folder with no input, for at most 60 seconds.",
        };
        content = content.child(text(line).font(META).color(if allowed && approved { p.muted } else { warn(p) }).wrap());
    }
    section("auto-section-action", p, title, Some(words_col), content)
}

/// What happened: the last output (when it was), then the history, newest first. Nothing before the first run: the header's status already says it is off or waiting.
fn happened_section<H: AutosView>(s: &H, p: &Pal, r: &Row, now: i64) -> Option<El> {
    let lines = match autos_engine(s) {
        Some(engine) => model::history(engine, &autos_workspaces(s), Some(&r.id)),
        None => Default::default(),
    };
    if lines.is_empty() && r.last_output.is_none() {
        return None;
    }
    let mut content = col().w_full().gap(16.0);
    if let Some(out) = r.last_output.as_deref().map(str::trim_end).filter(|o| !o.is_empty()).filter(|_| r.dot != Dot::Failed && r.dot != Dot::Waiting) {
        // One short line is a status ("Held for you", "Sent"): said as a line with its time, not a block to copy. What a script returned or printed is the block.
        let status = out.lines().count() == 1 && out.chars().count() <= 80;
        // "Waiting: …" is the engine's note that a message waits for the agent: said quietly, led by the mark of something that waits for the person.
        let waits = status && r.last_waits;
        let mut line = row().key("auto-last-run").w_full().flex_wrap().gap(8.0).center_y();
        if waits {
            line = line.child(rundr_ui::agent_mark::agent_mark(rundr_ui::theme::kit(s.dark()), "auto-last-waiting", rundr_ui::agent_mark::AgentState::NeedsYou, rundr_ui::agent_mark::MarkSize::Glyph));
        }
        line = line.child(if waits { text(out).font(META).color(p.muted) } else { text(if status { out } else { "Last run" }).font(META_MED).color(if status { p.text } else { p.muted }) });
        if let Some(at) = r.last {
            line = line.child(text(when::ago(at, now)).font(META).color(p.muted).help(when::full(at))).child(text("\u{b7}").font(META).color(p.faint)).child(text(words::clock(at, &r.def.tz)).font(META).color(p.muted).help(r.def.tz.clone()).help_above());
        }
        let mut block = col().key("auto-section-output").w_full().gap(6.0).child(line);
        if !status {
            block = block.child(code_card(s, p, &format!("{}/last", r.id), out, CODE));
        }
        content = content.child(block);
    }
    content = content.child(history::list(s, p, "auto-history", &lines, history::Of::Automation, s.autos().history_shown));
    Some(section("auto-section-history", p, "What happened", None, content))
}

/// A global automation's workspaces: where it works, where it is off, where it has its own version.
fn workspaces_section<H: AutosView>(s: &H, p: &Pal, r: &Row, now: i64) -> El {
    let mut list = col().key("auto-workspaces").w_full().gap(2.0);
    for w in &r.workspaces {
        let state = if w.off {
            "Off".to_owned()
        } else if let Some(why) = &w.unavailable {
            words::capital(why)
        } else if w.status == Status::Paused {
            w.reason.clone().map_or_else(|| "Paused".to_owned(), |r| format!("Paused: {r}"))
        } else if w.status == Status::Done {
            "Completed".to_owned()
        } else {
            "Active".to_owned()
        };
        let last = w.last.map_or_else(|| "never fired".to_owned(), |t| format!("fired {}", when::ago(t, now)));
        let key = w.key.clone();
        let mut line = row()
            .key(format!("auto-ws-{}", w.key))
            .role("button")
            .reach()
            .label(format!("Automations for {}", w.name))
            .w_full()
            .px(6.0)
            .py(5.0)
            .gap(10.0)
            .center_y().radius(rundr_ui::tokens::radius::CONTROL)
            .hover(p.hover)
            .on_press(move |s: &mut H| open_autos(s, Some(key.clone())))
            .child(text(w.name.clone()).font(BODY_MED).color(p.text).w(140.0).truncate_fade())
            .child(text(format!("{state} \u{b7} {last} \u{b7} {}", words::runs(w.runs))).font(META).color(if w.status == Status::Paused && w.reason.is_some() { parts::danger(p) } else { p.muted }).grow(1.0).shrink().min_w(0.0).truncate_fade());
        if w.customised {
            line = line.child(chip(p, "its own version"));
        }
        list = list.child(line);
    }
    let off = r.workspaces.iter().filter(|w| w.off).count();
    let words = if off == 0 { "Each space keeps its own state, count and history. Open one to switch it off there or to give it its own instruction." } else { "Switched off in some spaces: open one to switch it back on." };
    let _ = s;
    section("auto-section-workspaces", p, "Spaces", Some(text(words).font(BODY).color(p.muted).wrap()), list)
}

/// Who made it, in words.
pub fn made_by(source: &Source) -> String {
    match source {
        Source::User => "you".to_owned(),
        Source::Default { .. } => "rundr (shipped with it)".to_owned(),
        Source::Migrated => "rundr, from the old Tell the agent switch".to_owned(),
        Source::Agent { terminal, name } if !name.is_empty() => format!("{name} in terminal {terminal}"),
        Source::Agent { terminal, .. } => format!("an agent in terminal {terminal}"),
    }
}

fn footer(p: &Pal, r: &Row, now: i64) -> El {
    let mut rows = col().key("auto-detail-meta").w_full().gap(6.0);
    let value = |t: String| text(t).font(META).color(p.muted).wrap();
    let (label, starts) = match &r.def.trigger {
        Trigger::Event { server, event, .. } => ("Event", rundr_automations::events::kinds(event).iter().map(|k| format!("{server} {k}")).collect::<Vec<_>>().join(", ")),
        Trigger::Cron { cron, .. } => ("Schedule", format!("{cron} \u{b7} {}", r.def.tz)),
        _ => ("Time zone", r.def.tz.clone()),
    };
    rows = rows.child(field(p, "auto-meta-trigger", label, value(starts)));
    // What the forge says is data to the agent, never an instruction: the two disclaimers are in the tooltip and in the editor's Test panel.
    if matches!(r.def.trigger, Trigger::Event { .. }) && !matches!(r.def.action, Action::Shell { .. }) && !matches!(r.def.action.to(), Some(Target::Notify { .. })) {
        rows = rows.child(field(p, "auto-meta-data", "Event data", row().child(value("passed as untrusted".to_owned()).key("auto-untrusted-note").help(words::UNTRUSTED))));
    }
    rows = rows.child(field(p, "auto-meta-runs", "Last run", match r.last {
        Some(at) => value(format!("{} \u{b7} {}", when::ago(at, now), words::runs(r.runs))),
        None => value(format!("Not yet \u{b7} {}", words::runs(r.runs))),
    }));
    rows = rows.child(field(p, "auto-meta-scope", "Runs in", value(match &r.def.directory {
        Some(d) => d.clone(),
        None => "every space".to_owned(),
    })));
    rows = rows.child(field(p, "auto-meta-creator", "Created by", text(made_by(&r.def.source)).font(META_MED).color(p.text).wrap()));
    if let Some(at) = r.def.expires_at.filter(|_| !r.finished()) {
        rows = rows.child(field(p, "auto-meta-expires", "Expires", value(words::clock(at, &r.def.tz))));
    }
    if let Some(n) = r.def.max_runs {
        rows = rows.child(field(p, "auto-meta-max", "Stops after", value(words::runs(u64::from(n)))));
    }
    if r.last_outcome == Some(Outcome::Failed) && r.dot == Dot::Active {
        rows = rows.child(field(p, "auto-meta-failed", "Last run", value("failed: see the history".to_owned())));
    }
    rows
}
