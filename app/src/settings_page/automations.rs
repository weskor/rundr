//! Settings › Automations: the master switch ("Run automations", on by default), what an automation may do and what it is told (the comment-author allowlist, "Allow shell actions in
//! automations", "Let agents activate their own automations"), what a new one starts with (the default mode), whether a missed timer is caught up at the start, how long the history is, and the
//! limits a script runs under (read-only). These are the engine's own settings (`automations/settings.json`, `rundr_automations::model::Settings`), not `settings.json`'s, so the rows name no
//! field of the app's settings, except "Keep automations running when rundr is closed" (`keep_automations`: it is the window's own); every one is applied at once.

use rundr_settings::rows::{CONTROL_W, line, note, stacked};
use rundr_feature_settings::{Entry, Section, always};
use crate::state::Rundr;
use rundr_automations::model::{Mode, Settings as Auto};
use rundr_automations::script::LIMITS;
use rune::{El, Tx, col, row, text};
use rune_kit::{Button, ButtonVariant, ControlSize, IconButton, IconButtonVariant, Kit, SegmentedControl, Switch, TextInput};
use rune_theme_opencode::icons as ic;

pub const ENTRIES: &[Entry<Rundr>] = &[
    Entry {
        key: "automations-run",
        section: Section::Automations,
        group: "Automations",
        title: "Run automations",
        detail: "The master switch: off, nothing fires, no timer is caught up and nothing is sent",
        fields: &[],
        find: "automation master switch pause all stop",
        shown: always,
        build: run,
    },
    Entry {
        key: "automations-catch-up",
        section: Section::Automations,
        group: "Automations",
        title: "Catch up missed timers on start",
        detail: "A timer that came due while rundr was closed runs once at the start, if its automation allows it; off: it is skipped",
        fields: &[],
        find: "automation timer missed catch up start",
        shown: always,
        build: catch_up,
    },
    Entry {
        key: "automations-keep",
        section: Section::Automations,
        group: "Automations",
        title: "Keep automations running when rundr is closed",
        detail: "The automation engine runs in herdr-core, apart from the window: your automations keep watching your agents and sending to them after you quit. Off: quitting stops it, and opening rundr starts it again",
        fields: &["keep_automations"],
        find: "automation engine background keep running quit close window service",
        shown: always,
        build: keep,
    },
    Entry {
        key: "automations-mode",
        section: Section::Automations,
        group: "Automations",
        title: "Default mode",
        detail: "What a new automation starts with. Hold for me: its message is held in rundr until you send it. Send (herdr delivers it when the agent is idle) is always your explicit choice in its editor",
        fields: &[],
        find: "automation mode enter wait hold send",
        shown: always,
        build: default_mode,
    },
    Entry {
        key: "automations-held",
        section: Section::Automations,
        group: "Automations",
        title: "Held messages expire after",
        detail: "A message an automation holds for you (Hold for me) that is still unsent after this long is dropped, and the history says it expired",
        fields: &[],
        find: "automation held message expire hold wait time hours",
        shown: always,
        build: held,
    },
    Entry {
        key: "automations-history",
        section: Section::Automations,
        group: "Automations",
        title: "History size",
        detail: "How many runs each workspace's history keeps",
        fields: &[],
        find: "automation history runs keep",
        shown: always,
        build: history,
    },
    Entry {
        key: "automations-fresh-tabs",
        section: Section::Automations,
        group: "Automations",
        title: "Agent tabs per workspace",
        detail: "How many tabs that automations started for a fresh agent may be open at once in one workspace. Past it a run is skipped, with that reason",
        fields: &[],
        find: "automation fresh agent tab subagent limit cap open",
        shown: always,
        build: fresh_tabs,
    },
    Entry {
        key: "automations-allowlist",
        section: Section::Automations,
        group: "What automations may do",
        title: "Comment authors",
        detail: "Logins whose comment text an agent is sent. Nobody else's is: for them it is only \u{201c}comment from <login> on <file>:<line>\u{201d}",
        fields: &[],
        find: "automation comment author allowlist login trust",
        shown: always,
        build: allowlist,
    },
    Entry {
        key: "automations-shell",
        section: Section::Automations,
        group: "What automations may do",
        title: "Allow shell actions in automations",
        detail: "A fixed command in the workspace folder, approved by you for that exact text. Off: shell automations do not run",
        fields: &[],
        find: "automation shell command allow run",
        shown: always,
        build: shell,
    },
    Entry {
        key: "automations-agents",
        section: Section::Automations,
        group: "What automations may do",
        title: "Let agents activate their own automations",
        detail: "An agent may create an automation and turn it on, for messages and scripts only: never a shell command, never one that sends without you. Off: what an agent creates waits paused for you",
        fields: &[],
        find: "automation agent activate create own",
        shown: always,
        build: agents,
    },
    Entry {
        key: "automations-limits",
        section: Section::Automations,
        group: "Script limits",
        title: "What a script may use",
        detail: "Fixed: a script is a decision, not a program",
        fields: &[],
        find: "automation script limits time memory",
        shown: always,
        build: limits,
    },
];

/// A switch row of the engine's settings: its press changes one and applies it.
fn switch(s: &Rundr, k: &Kit, key: &'static str, title: &str, detail: &str, on: fn(&Auto) -> bool, flip: fn(&mut Auto)) -> Vec<El> {
    let control = Switch::new(on(&rundr_feature_automations_ui::autos_settings(s))).label(title.to_owned()).hide_label().disabled(rundr_feature_automations_ui::autos_settings_busy(s)).on_toggle(move |s: &mut Rundr| rundr_feature_automations_ui::autos_set_settings(s, flip)).build(k);
    vec![line(k, key, title, detail, control)]
}

fn run(s: &Rundr, k: &Kit, _layer: &mut Vec<El>) -> Vec<El> {
    // What the engine would not take of the settings, here where they are changed (with "Try again").
    let mut rows = rundr_feature_automations_ui::failed::of_keys(s, rundr_ui::theme::pal(s.dark()), k, &[rundr_feature_automations_ui::calls::keys::settings()]);
    rows.extend(switch(s, k, "automations-run", "Run automations", "The master switch: off, nothing fires, no timer is caught up and nothing is sent", |a| a.run, |a| a.run = !a.run));
    rows
}

fn catch_up(s: &Rundr, k: &Kit, _layer: &mut Vec<El>) -> Vec<El> {
    switch(s, k, "automations-catch-up", "Catch up missed timers on start", "A timer that came due while rundr was closed runs once at the start, if its automation allows it; off: it is skipped", |a| a.catch_up, |a| a.catch_up = !a.catch_up)
}

fn keep(s: &Rundr, k: &Kit, _layer: &mut Vec<El>) -> Vec<El> {
    let control = Switch::new(s.settings.keep_automations)
        .label("Keep automations running when rundr is closed".to_owned())
        .hide_label()
        .on_toggle(|s: &mut Rundr| {
            s.settings.keep_automations = !s.settings.keep_automations;
            s.write_settings();
        })
        .build(k);
    vec![line(k, "automations-keep", "Keep automations running when rundr is closed", "The automation engine runs in herdr-core, apart from the window: your automations keep watching your agents and sending to them after you quit. Off: quitting stops it, and opening rundr starts it again", control)]
}

fn shell(s: &Rundr, k: &Kit, _layer: &mut Vec<El>) -> Vec<El> {
    switch(s, k, "automations-shell", "Allow shell actions in automations", "A fixed command in the workspace folder, approved by you for that exact text. Off: shell automations do not run", |a| a.allow_shell, |a| a.allow_shell = !a.allow_shell)
}

fn agents(s: &Rundr, k: &Kit, _layer: &mut Vec<El>) -> Vec<El> {
    switch(s, k, "automations-agents", "Let agents activate their own automations", "An agent may create an automation and turn it on, for messages and scripts only: never a shell command, never one that sends without you. Off: what an agent creates waits paused for you", |a| a.agents_activate, |a| a.agents_activate = !a.agents_activate)
}

fn default_mode(s: &Rundr, k: &Kit, _layer: &mut Vec<El>) -> Vec<El> {
    let now = rundr_feature_automations_ui::autos_settings(s).default_mode;
    let control = SegmentedControl::new(&[rundr_feature_automations_ui::words::HOLD, rundr_feature_automations_ui::words::SEND], Some(if now == Mode::Hold { 0 } else { 1 }))
        .label("Default mode".to_owned())
        .fit()
        .on_pick(|s: &mut Rundr, i: usize, _tx: &mut Tx| rundr_feature_automations_ui::autos_set_settings(s, move |a| a.default_mode = if i == 0 { Mode::Hold } else { Mode::Send }))
        .build(k);
    vec![line(k, "automations-mode", "Default mode", "What a new automation starts with. Send (herdr delivers it when the agent is idle) is always your explicit choice in its editor", control)]
}

/// The history sizes offered.
const SIZES: [usize; 4] = [50, 200, 500, 1000];

fn history(s: &Rundr, k: &Kit, _layer: &mut Vec<El>) -> Vec<El> {
    let now = rundr_feature_automations_ui::autos_settings(s).history;
    let labels: Vec<String> = SIZES.iter().map(usize::to_string).collect();
    let refs: Vec<&str> = labels.iter().map(String::as_str).collect();
    let control = SegmentedControl::new(&refs, SIZES.iter().position(|n| *n == now))
        .label("History size".to_owned())
        .fit()
        .on_pick(|s: &mut Rundr, i: usize, _tx: &mut Tx| rundr_feature_automations_ui::autos_set_settings(s, move |a| a.history = SIZES[i.min(SIZES.len() - 1)]))
        .build(k);
    vec![line(k, "automations-history", "History size", "How many runs each workspace's history keeps", control)]
}

/// How long a held message waits for the person, in hours.
const HELD_HOURS: [u64; 5] = [1, 4, 24, 72, 168];

fn held(s: &Rundr, k: &Kit, _layer: &mut Vec<El>) -> Vec<El> {
    let now = rundr_feature_automations_ui::autos_settings(s).held_hours;
    let labels: Vec<String> = HELD_HOURS.iter().map(|h| if *h < 24 { format!("{h} h") } else { format!("{} d", h / 24) }).collect();
    let refs: Vec<&str> = labels.iter().map(String::as_str).collect();
    let control = SegmentedControl::new(&refs, HELD_HOURS.iter().position(|n| *n == now))
        .label("Held messages expire after".to_owned())
        .fit()
        .on_pick(|s: &mut Rundr, i: usize, _tx: &mut Tx| rundr_feature_automations_ui::autos_set_settings(s, move |a| a.held_hours = HELD_HOURS[i.min(HELD_HOURS.len() - 1)]))
        .build(k);
    vec![line(k, "automations-held", "Held messages expire after", "A message an automation holds for you (Hold for me) that is still unsent after this long is dropped, and the history says it expired", control)]
}

/// How many tabs for a fresh agent a workspace may have open at once.
const FRESH_TABS: [usize; 5] = [1, 2, 3, 5, 8];

fn fresh_tabs(s: &Rundr, k: &Kit, _layer: &mut Vec<El>) -> Vec<El> {
    let now = rundr_feature_automations_ui::autos_settings(s).fresh_tabs_max;
    let labels: Vec<String> = FRESH_TABS.iter().map(usize::to_string).collect();
    let refs: Vec<&str> = labels.iter().map(String::as_str).collect();
    let control = SegmentedControl::new(&refs, FRESH_TABS.iter().position(|n| *n == now))
        .label("Agent tabs per workspace".to_owned())
        .fit()
        .on_pick(|s: &mut Rundr, i: usize, _tx: &mut Tx| rundr_feature_automations_ui::autos_set_settings(s, move |a| a.fresh_tabs_max = FRESH_TABS[i.min(FRESH_TABS.len() - 1)]))
        .build(k);
    vec![line(k, "automations-fresh-tabs", "Agent tabs per workspace", "How many tabs that automations started for a fresh agent may be open at once in one workspace. Past it a run is skipped, with that reason", control)]
}

/// The allowlist: its logins as chips that can be removed, and a field to add one.
fn allowlist(s: &Rundr, k: &Kit, _layer: &mut Vec<El>) -> Vec<El> {
    let list = rundr_feature_automations_ui::autos_settings(s).allowlist;
    let mut chips = row().key("allowlist-chips").w_full().gap(6.0).flex_wrap();
    for (i, login) in list.iter().enumerate() {
        let remove = IconButton::new(&ic::CLOSE)
            .control_size(ControlSize::Small)
            .variant(IconButtonVariant::GhostMuted)
            .label(format!("Remove {login}"))
            .on_press(move |s: &mut Rundr| rundr_feature_automations_ui::autos_set_settings(s, move |a| {
                if i < a.allowlist.len() {
                    a.allowlist.remove(i);
                }
            }))
            .build(k)
            .key(format!("allowlist-remove-{i}"));
        chips = chips.child(row().key(format!("allowlist-{i}")).h(24.0).pl(8.0).gap(2.0).center_y().radius(rundr_ui::tokens::radius::CONTROL).fill(k.c.layer_02).child(text(login.clone()).font(k.ty.ui).color(k.c.text_base)).child(rundr_ui::widgets::tip(remove, &format!("Remove {login}"))));
    }
    let add = |s: &mut Rundr| {
        let login = s.autos.login.text.trim().trim_start_matches('@').to_owned();
        if login.is_empty() || login.contains(char::is_whitespace) {
            return;
        }
        s.autos.login = rune::TextEdit::new("");
        rundr_feature_automations_ui::autos_set_settings(s, move |a| {
            if !a.allowlist.iter().any(|l| l.eq_ignore_ascii_case(&login)) {
                a.allowlist.push(login);
            }
        });
    };
    let field = TextInput::new(&s.autos.login)
        .placeholder("alice".to_owned())
        .label("Add a login".to_owned())
        .spellcheck(false)
        .width(Some(CONTROL_W))
        .on_edit(|s: &mut Rundr| &mut s.autos.login)
        .on_submit(move |s: &mut Rundr, _tx: &mut Tx| add(s))
        .build(k)
        .key("allowlist-input");
    let button = Button::new("Add").variant(ButtonVariant::Neutral).control_size(ControlSize::Regular).on_press(add).build(k).key("allowlist-add");
    let mut c = col().w_full().gap(8.0);
    if list.is_empty() {
        c = c.child(text("No one: comment text is not sent to an agent.").font(k.ty.text_xsmall).color(k.c.text_faint).key("allowlist-none"));
    } else {
        c = c.child(chips);
    }
    vec![stacked(k, "automations-allowlist", "Comment authors", "Logins whose comment text an agent is sent. Nobody else's is: for them it is only \u{201c}comment from <login> on <file>:<line>\u{201d}", c.child(row().gap(8.0).center_y().child(field).child(button)))]
}

/// The limits, as words: read-only.
fn limits(_s: &Rundr, k: &Kit, _layer: &mut Vec<El>) -> Vec<El> {
    let mib = |n: usize| format!("{} MiB", n >> 20);
    let kib = |n: usize| format!("{} KiB", n >> 10);
    let rows = [
        ("automations-limits", "Time", format!("{} seconds", LIMITS.wall.as_secs())),
        ("limit-polls", "Steps", format!("{} interpreter polls", LIMITS.polls)),
        ("limit-memory", "Memory", mib(LIMITS.memory)),
        ("limit-stack", "Stack", kib(LIMITS.stack)),
        ("limit-output", "Output", format!("{} of text out of a script", kib(LIMITS.output))),
        ("limit-tools", "Reads", format!("{} tool calls", LIMITS.tool_calls)),
        ("limit-files", "Files, network, processes", "none: a script can only read what its tools give it".to_owned()),
    ];
    rows.into_iter().map(|(key, title, value)| line(k, key, title, "", text(value).font(k.ty.ui).color(k.c.text_muted).key(format!("{key}-value")))).chain(std::iter::once(note("limits-note", text("Past a limit the run fails; three failed runs in a row pause the automation.").font(k.ty.text_xsmall).color(k.c.text_faint)))).collect()
}
