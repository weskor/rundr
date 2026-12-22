//! Stories of the Automations page's own components: an automation's row in every state, the status dot and its words, the trigger builder in its families, and the Test panel.

use crate::AutosView;
use crate::draft::{Draft, Family};
use crate::model::{Dot, Held, Row, Waiting};
use rundr_automations::engine::HeldPhase;
use crate::parts::{dot, dot_words};
use crate::{autos_now, editor, list, testpanel, words};
use rundr_ui::story::{Ctx, Story, states};
use opencode_ui::style::UI;
use rundr_automations::gate::{Cause, Why};
use rundr_automations::model::{Action, Definition, Mode, Ms, Scope, Source, Status, Times, Trigger};
use rune::{El, col, row, text};

/// The stories of the page's own components, listed in the window's tables.
pub fn stories<H: AutosView>() -> [Story<H>; 5] {
    [
        Story::new("automation-row", "Automations", "A row of the list: active, paused by you, waiting for review, paused after a failure, done, held for the person, waiting to be sent, not available on a machine", automation_row::<H>),
        Story::new("automation-status-dots", "Automations", "The status dot of an automation and the words it has in the tooltip: every state", status_dots::<H>),
        Story::new("trigger-builder", "Automations", "The editor's trigger: an event with its checkboxes and numbers, a cron line with its next three runs", trigger_builder::<H>),
        Story::new("ask-prompt", "Automations", "A question a script asks, in the palette: a list to choose from, one of several with ticks, and a line to type", ask_prompt::<H>),
        Story::new("test-panel", "Automations", "The Test panel: what herdr will be asked to send, the untrusted block set apart, and where it goes", test_panel::<H>).from("automations-editor-test"),
    ]
}


/// A row as the list holds it, with the words its state has.
#[allow(clippy::too_many_arguments)]
fn stub(name: &str, dot: Dot, status: &str, reason: Option<&str>, trigger: &str, delivery: &str, last: Option<Ms>, next: Option<Ms>) -> Row {
    let def = Definition {
        id: format!("story-{name}"),
        name: name.to_owned(),
        trigger: Trigger::Event { server: "forge".to_owned(), event: "checks.failed".to_owned(), args: None },
        action: Action::Prompt { prompt: "Fix the failing job.".to_owned(), to: None },
        expires: None,
        expires_at: None,
        scope: Scope::All,
        directory: None,
        session_id: None,
        tz: "UTC".to_owned(),
        mode: Mode::Hold,
        catch_up: true,
        max_runs: None,
        wait_turn: false,
        tell_parent: false,
        status: Status::Active,
        source: Source::User,
        approval: None,
        shell_approved: None,
        time: Times { created: 0, updated: 0 },
    };
    Row {
        id: def.id.clone(),
        name: name.to_owned(),
        def,
        dot,
        status: status.to_owned(),
        reason: reason.map(str::to_owned),
        trigger: trigger.to_owned(),
        scope: "all spaces".to_owned(),
        summary: format!("{}, {} in each space", words::capital(trigger), if delivery.ends_with(words::HOLD) { "holds a message for you" } else { "sends to the agent" }),
        delivery: delivery.to_owned(),
        last,
        next,
        runs: u64::from(last.is_some()),
        last_output: None,
        last_waits: false,
        last_outcome: None,
        unavailable: None,
        waiting: None,
        asking: None,
        held: None,
        listens: rundr_automations::listening::Listens::Yes,
        off: false,
        customised: false,
        workspaces: Vec::new(),
        example: false,
    }
}

fn automation_row<H: AutosView>(ctx: &Ctx<H>, _layer: &mut Vec<El>) -> El {
    let (s, p) = (ctx.s, ctx.p);
    let now = autos_now(s);
    let rows = vec![
        ("active, fired 4 minutes ago", stub("Pipeline failed \u{2192} fix it", Dot::Active, "Active", None, "when a pipeline fails", "existing agent \u{b7} Hold for me", Some(now - 4 * 60_000), None)),
        ("a timer: next due", stub("Weekday standup summary", Dot::Active, "Active", None, "weekdays at 09:00", "notification only", Some(now - 3_600_000), Some(now + 23 * 3_600_000))),
        ("paused by you", stub("Idle agent \u{2192} nudge it", Dot::Paused, "Paused", None, "when the agent is idle for 20 minutes", "existing agent \u{b7} Hold for me", None, None)),
        ("waiting for review", stub("Conflicts \u{2192} rebase on target", Dot::Waiting, "Waiting for your review", Some("changed outside rundr: review and resume"), "when it conflicts with its target", "existing agent \u{b7} Send", None, None)),
        ("paused after a failure", stub("Summarise the failing log", Dot::Failed, "Paused after a failure", Some("paused after 3 failed runs in a row"), "when a pipeline fails", "existing agent \u{b7} Hold for me", Some(now - 20 * 60_000), None)),
        ("done", stub("Remind me about the release", Dot::Done, "Completed", None, "once, tomorrow at 09:00", "notification only", Some(now - 86_400_000), None)),
        (
            "waiting to be sent to a space",
            Row { waiting: Some(Waiting { key: "local:/work/herdr-core".to_owned(), workspace: "herdr-core".to_owned(), why: Why::new(Cause::Gap, "a message was sent less than a minute ago") }), ..stub("Reviewer commented \u{2192} address it", Dot::Active, "Active", None, "when someone else comments", "existing agent \u{b7} Hold for me", Some(now - 2 * 60_000), None) },
        ),
        (
            "held for the person: Send, Edit, Discard",
            Row {
                held: Some(Held { workspace: "local:/work/herdr-core".to_owned(), workspace_name: "herdr-core".to_owned(), terminal: "t1".to_owned(), count: 2, text: "Job [test] failed in [unit]. Look at the log and fix it.".to_owned(), phase: HeldPhase::Waiting, failure: None, stamp: String::new() }),
                ..stub("Pipeline failed \u{2192} fix it", Dot::Active, "Active", None, "when a pipeline fails", "existing agent \u{b7} Hold for me", Some(now - 5 * 60_000), None)
            },
        ),
        (
            "held, and sending it failed",
            Row {
                held: Some(Held { workspace: "local:/work/herdr-core".to_owned(), workspace_name: "herdr-core".to_owned(), terminal: "t1".to_owned(), count: 1, text: "Look at the conflicts.".to_owned(), phase: HeldPhase::Failed, failure: Some("Claude Code is asking a question: answer it in the terminal first".to_owned()), stamp: String::new() }),
                ..stub("Conflicts \u{2192} rebase on target", Dot::Active, "Active", None, "when it conflicts with its target", "existing agent \u{b7} Hold for me", Some(now - 9 * 60_000), None)
            },
        ),
        ("a script is asking you something", Row { asking: Some("Which range?".to_owned()), ..stub("Summarise since yesterday", Dot::Active, "Active", None, "Run from the palette", "existing agent \u{b7} Send", Some(now - 2 * 60_000), None) }),
        (
            "not available on a machine",
            Row { unavailable: Some("not available on vps: rundr reads requests on this computer only".to_owned()), ..stub("Pipeline failed \u{2192} fix it", Dot::Active, "Active", None, "when a pipeline fails", "existing agent \u{b7} Hold for me", None, None) },
        ),
    ];
    states(ctx, "story-automation-row", rows.into_iter().enumerate().map(|(i, (label, r))| (label, col().key(format!("story-row-{i}")).w(340.0).child(list::list_row(s, p, &r, i == 0, false, now)))).collect())
}

fn ask_prompt<H: AutosView>(ctx: &Ctx<H>, _layer: &mut Vec<El>) -> El {
    use crate::ask::{Ask, content};
    use rundr_automations::asking::{Form, Item, Prompt, Waiting};
    let p = ctx.p;
    let item = |id: &str, title: &str, subtitle: Option<&str>| Item { id: id.to_owned(), title: title.to_owned(), subtitle: subtitle.map(str::to_owned) };
    let ask = |title: &str, placeholder: &str, form: Form, ticked: &[&str]| Ask {
        waiting: Waiting { id: "q1".to_owned(), workspace: "local:/work/rundr".to_owned(), automation: "aut_story".to_owned(), name: "Summarise since yesterday".to_owned(), since: 0, deadline: 600_000, prompt: Prompt { title: title.to_owned(), placeholder: placeholder.to_owned(), form, wait: 600_000 } },
        ticked: ticked.iter().map(|t| (*t).to_owned()).collect(),
        active: 1,
    };
    let items = vec![item("yesterday", "Since yesterday", None), item("week", "In the last week", Some("seven days")), item("branch", "On this branch", Some("since it left its target"))];
    let card = |key: &'static str, a: Ask, typed: &str| {
        let edit = rune::TextEdit::new(typed);
        col().key(key).w(560.0).child(opencode_ui::popover::surface::<H>(p, opencode_ui::popover::LIST, key, "Question from an automation").w(560.0).shrink().clip_rounded(opencode_ui::popover::LIST.radius()).child(content::<H>(p, &a, &edit, 400.0)))
    };
    states(
        ctx,
        "story-ask-prompt",
        vec![
            ("ui.pick: one of a list", card("story-ask-pick", ask("Summarise what changed", "Since when?", Form::Pick { items: items.clone(), many: false }, &[]), "")),
            ("ui.pick, several: Tab ticks", card("story-ask-many", ask("Which files?", "Tab ticks, Enter confirms", Form::Pick { items: items.clone(), many: true }, &["yesterday", "branch"]), "")),
            ("ui.input", card("story-ask-input", ask("Send to the agent", "What should it do?", Form::Input { value: String::new() }, &[]), "Add a test for the parser")),
        ],
    )
}

fn status_dots<H: AutosView>(ctx: &Ctx<H>, _layer: &mut Vec<El>) -> El {
    let p = ctx.p;
    let one = |d: Dot| row().gap(8.0).center_y().child(row().size(16.0, 16.0).center().child(dot(p, d))).child(text(dot_words(d).to_owned()).font(UI).color(p.muted));
    states(ctx, "story-automation-status-dots", [Dot::Active, Dot::Paused, Dot::Waiting, Dot::Failed, Dot::Done, Dot::Expired, Dot::Off].into_iter().map(|d| ("", one(d))).collect())
}

fn trigger_builder<H: AutosView>(ctx: &Ctx<H>, _layer: &mut Vec<El>) -> El {
    let (s, k) = (ctx.s, ctx.k);
    let mut event = Draft::new(None, Mode::Hold, "UTC");
    event.kinds.clear();
    event.tick("forge.checks.failed");
    event.tick("forge.conflicts");
    let mut idle = Draft::new(None, Mode::Hold, "UTC");
    idle.kinds.clear();
    idle.tick("agent.idle");
    idle.idle_minutes = rune::TextEdit::new("20");
    let mut cron = Draft::new(None, Mode::Hold, "Europe/Berlin");
    cron.family = Family::Cron;
    cron.cron = rune::TextEdit::new("0 9 * * 1-5");
    let card = |key: &'static str, d: &Draft| col().key(key).w(620.0).child(editor::trigger_card(s, k, d));
    states(ctx, "story-trigger-builder", vec![("an event, two kinds ticked", card("story-trigger-event", &event)), ("the agent idle for N minutes", card("story-trigger-idle", &idle)), ("a cron line", card("story-trigger-cron", &cron))])
}

fn test_panel<H: AutosView>(ctx: &Ctx<H>, _layer: &mut Vec<El>) -> El {
    let d = ctx.s.autos().draft.as_deref().cloned().unwrap_or_else(|| Draft::new(None, Mode::Hold, "UTC"));
    states(ctx, "story-test-panel", vec![("a sample event, then Test", col().key("story-test-card").w(620.0).child(testpanel::panel(ctx.s, ctx.k, &d)))])
}
