//! The editor, in the inspector's place (a page section in OpenCode's pattern, laid out as Settings is: a title 13/530 over a `layer1` card of rows): General (name, where it applies), When (the
//! four families of trigger with their fields), What to send (an instruction with its fields, simple conditions that write the script, or the script itself with live validation, or a shell
//! command), Where it goes and how, Limits, and a Test panel that never sends. Saving validates everything; an invalid automation cannot be saved, so it cannot be active.

use rundr_ui::tokens::border::Borders as _;
use opencode_ui::popup::{Align, Item, Menu, MenuButton as _};
use rundr_automations::model::{Mode, Scope};
use rune::{Cx, El, Tx, col, el, row, text};
use rune_kit::{Button, ButtonVariant, Checkbox, ControlSize, Kit, SegmentedControl, TextArea, TextInput};

use super::draft::{self, Draft, Family, Field, Kind, Review, Where};
use super::mode;
use super::parts::Reach as _;
use super::{Page, testpanel};
use rundr_settings::rows::{card, heading, line, stacked};
use crate::*;

/// The least the page's column is wide, and the most (Settings': 720).
const COLUMN_W: f32 = 720.0;

/// A text of the form as the field handlers reach it: the draft's, or a stray one when the form was closed under a handler that was already queued.
fn edit<H: AutosHost>(s: &mut H, pick: fn(&mut Draft) -> &mut rune::TextEdit) -> &mut rune::TextEdit {
    let Page { draft, stray, .. } = s.autos_mut();
    match draft.as_deref_mut() {
        Some(d) => pick(d),
        None => stray,
    }
}

/// A single-line field of the draft: its text, kept in the draft, and the form checked again after each edit.
fn input<H: AutosView>(k: &Kit, key: &'static str, label: &str, placeholder: &str, text: &rune::TextEdit, pick: fn(&mut Draft) -> &mut rune::TextEdit, bad: bool) -> El {
    TextInput::new(text)
        .placeholder(placeholder.to_owned())
        .label(label.to_owned())
        .spellcheck(false)
        .width(None)
        .invalid(bad)
        .on_edit(move |s: &mut H| edit(s, pick))
        .on_change(|s: &mut H, _tx: &mut Tx| autos_changed(s))
        .build(k)
        .key(key)
}

fn d<H: AutosView>(s: &H) -> &Draft {
    // The form is drawn only while there is a draft.
    s.autos().draft.as_deref().expect("the editor is drawn with a draft")
}

fn problems<H: AutosView>(s: &H, k: &Kit, field: Field, key: &'static str) -> Option<El> {
    let found: Vec<&draft::Problem> = s.autos().checked.problems.iter().filter(|p| p.field == field).collect();
    if found.is_empty() {
        return None;
    }
    let ink = rundr_ui::tokens::colors(k.dark).danger_text;
    Some(col().key(key).w_full().gap(2.0).children(found.into_iter().map(|p| text(p.text.clone()).font(k.ty.text_xsmall).color(ink).wrap().selectable(true))))
}

fn bad<H: AutosView>(s: &H, field: Field) -> bool {
    s.autos().checked.problems.iter().any(|p| p.field == field)
}

/// A row with its control under its words, and what is wrong with it under that.
fn stacked_row<H: AutosView>(s: &H, k: &Kit, key: &'static str, title: &str, detail: &str, field: Field, control: El) -> El {
    let mut c = col().w_full().gap(6.0).child(control);
    if let Some(p) = problems(s, k, field, "problem") {
        c = c.child(p);
    }
    stacked(k, key, title, detail, c)
}

fn segments<H: AutosView>(k: &Kit, key: &'static str, label: &str, items: &[&str], selected: impl Into<Option<usize>>, pick: impl Fn(&mut H, usize, &mut Tx) + Clone + 'static) -> El {
    SegmentedControl::new(items, selected.into()).label(label.to_owned()).fit().on_pick(move |s: &mut H, i: usize, tx: &mut Tx| {
        pick(s, i, tx);
        autos_changed(s);
    }).build(&rundr_settings::rows::pick_kit(k)).key(key)
}

fn tick<H: AutosView>(k: &Kit, key: String, label: &str, on: bool, flip: impl Fn(&mut H) + 'static) -> El {
    Checkbox::new(on).label(label.to_owned()).on_toggle(move |s: &mut H| {
        flip(s);
        autos_changed(s);
    }).build(&rundr_settings::rows::pick_kit(k)).key(key)
}

/// The editor in the page's body.
pub fn form<H: AutosView>(s: &H, _cx: &mut Cx<H>, k: &Kit, narrow: bool) -> El {
    let draft = d(s);
    let customising = s.autos().customising.clone();
    let mut blocks: Vec<El> = Vec::new();
    let title = match (&customising, &draft.id) {
        (Some(ws), _) => format!("Customise for {}", autos_workspaces(s).into_iter().find(|(k, _)| k == ws).map_or_else(|| "this workspace".to_owned(), |(_, n)| n)),
        (None, Some(_)) => "Edit automation".to_owned(),
        (None, None) => "New automation".to_owned(),
    };
    let about = if customising.is_some() { "This workspace's own version of a global automation; the global one stays" } else { "When something happens, have an agent react. Nothing is sent while you edit." };
    blocks.push(col().key("editor-head").w_full().gap(4.0).child(text(title).font(k.ty.body_medium).color(k.c.text_base).key("editor-title")).child(text(about).font(k.ty.ui).color(k.c.text_muted).wrap()));
    if customising.is_none() {
        blocks.push(heading(k, "editor-h-general", "General"));
        blocks.push(card(k, "editor-general", general(s, k, draft)));
        blocks.push(heading(k, "editor-h-when", "When"));
        blocks.push(card(k, "editor-when", when(s, k, draft)));
        blocks.push(heading(k, "editor-h-send", "What"));
        blocks.push(card(k, "editor-send", send(s, k, draft)));
    } else {
        blocks.push(heading(k, "editor-h-send", "What, here"));
        blocks.push(card(k, "editor-send", send(s, k, draft)));
    }
    if draft.kind != Kind::Shell {
        blocks.push(heading(k, "editor-h-goes", "Where"));
        blocks.push(card(k, "editor-goes", goes(s, k, draft)));
        if draft.to != Where::Notify {
            blocks.push(heading(k, "editor-h-deliver", "How it is delivered"));
            blocks.push(card(k, "editor-deliver", delivered(s, k, draft)));
        }
    }
    if customising.is_none() {
        blocks.push(heading(k, "editor-h-limits", "Limits"));
        blocks.push(card(k, "editor-limits", limits(s, k, draft)));
    }
    blocks.push(heading(k, "editor-h-test", "Test"));
    blocks.push(testpanel::panel(s, k, draft));
    let column = col().key("editor-column").w_full().max_w(COLUMN_W).px(if narrow { 12.0 } else { 24.0 }).pt(24.0).pb(24.0).gap(24.0).children(blocks);
    let scroll = rundr_ui::scrolls::area(rundr_ui::theme::pal(k.dark), "editor-scroll", rundr_ui::scrolls::Cue::Body, col().grow(1.0).w_full().min_h(0.0), row().w_full().justify_center().child(column));
    col().key("editor").w_full().grow(1.0).min_h(0.0).child(scroll).child(footer(s, k))
}

/// The footer: what is wrong, in one line, and Cancel and Save.
fn footer<H: AutosView>(s: &H, k: &Kit) -> El {
    let valid = s.autos().checked.valid;
    let dirty = autos_dirty(s);
    // Only the one unmade choice is not an error: it is asked for, quietly.
    let only_choice = s.autos().checked.problems.iter().all(|p| p.field == Field::Mode);
    let says = if valid { if dirty { "Not saved yet" } else { "Nothing changed" } } else if only_choice { "Pick how it is delivered to save" } else { "Fix what is marked above to save" };
    let ink = if valid || only_choice { rundr_ui::tokens::colors(k.dark).dim(rundr_ui::tokens::On::Card) } else { rundr_ui::tokens::colors(k.dark).danger_text };
    let cancel = Button::new("Cancel").variant(ButtonVariant::Neutral).control_size(ControlSize::Regular).on_press_tx(|s: &mut H, tx: &mut Tx| {
        let dirty = autos_dirty(s);
        autos_event(s, mode::Event::Close { dirty }, tx);
    }).build(k).key("editor-cancel");
    let saving = crate::failed::busy(s, &crate::calls::keys::save());
    let save = Button::new(if saving { "Saving\u{2026}" } else { "Save automation" }).variant(ButtonVariant::Contrast).control_size(ControlSize::Regular).disabled(!valid || saving).on_press_tx(|s: &mut H, tx: &mut Tx| autos_save(s, tx)).build(k).key("editor-save");
    row().key("editor-footer").w_full().px(24.0).py(12.0).gap(8.0).center_y().rule_top(k.c.border_muted).child(text(says).font(k.ty.small).color(ink).key("editor-says")).child(el().grow(1.0)).children(crate::failed::glyph(k, "save", saving)).child(cancel).child(save)
}

// ---- General --------------------------------------------------------------------------------------------------------------------------------

fn general<H: AutosView>(s: &H, k: &Kit, d: &Draft) -> Vec<El> {
    let mut rows = vec![stacked_row(s, k, "editor-name", "Name", "A short label shown in lists", Field::Name, input::<H>(k, "editor-name-input", "Name", "Pipeline failed \u{2192} fix it", &d.name, |d| &mut d.name, bad(s, Field::Name)))];
    let scope = if d.scope == Scope::All { 0 } else { 1 };
    let picker = if d.scope == Scope::Workspace { Some(workspace_picker(s, k, d)) } else { None };
    let mut control = row().gap(12.0).center_y().child(segments(k, "editor-scope", "Applies to", &["All workspaces", "One workspace"], scope, |s: &mut H, i, _tx| {
        let directory = s.autos().workspace.as_ref().and_then(|key| autos_engine(s).and_then(|e| e.workspaces().into_iter().find(|w| &w.key == key).map(|w| w.directory)));
        if let Some(d) = s.autos_mut().draft.as_deref_mut() {
            d.scope = if i == 0 { Scope::All } else { Scope::Workspace };
            if d.scope == Scope::Workspace && d.directory.is_none() {
                d.directory = directory;
            }
        }
    }));
    if let Some(p) = picker {
        control = control.child(p);
    }
    rows.push(stacked_row(s, k, "editor-scope-row", "Applies to", "Each workspace keeps its own state and history; one can switch it off", Field::Scope, control));
    rows
}

/// The workspace a one-workspace automation belongs to: a button that opens the list of the workspaces.
fn workspace_picker<H: AutosView>(s: &H, k: &Kit, d: &Draft) -> El {
    let name = d.directory.as_ref().map_or_else(|| "Pick a workspace".to_owned(), |dir| autos_engine(s).and_then(|e| e.workspaces().into_iter().find(|w| &w.directory == dir).map(|w| w.name)).unwrap_or_else(|| super::model::folder_name(dir)));
    let open = s.menu_open_at("editor-workspace");
    let button = row().key("editor-workspace").role("button").reach().label("Workspace").h(28.0).px(10.0).gap(6.0).center_y().radius(rundr_ui::tokens::radius::CONTROL).fill(k.c.layer_02).hover(k.c.layer_03).expanded(open).child(text(name).font(k.ty.ui).color(k.c.text_base)).child(rune::icon(&rune_theme_opencode::icons::CHEVRON_DOWN, 14.0).color(k.c.icon_muted));
    button.menu_button("editor-workspace", |s: &mut H, tx: &mut Tx| {
        let mut menu = Menu::new("Workspace").align(Align::Start).min_width(240.0);
        let list = autos_engine(s).map(|e| e.workspaces()).unwrap_or_default();
        for (i, w) in list.iter().enumerate() {
            menu = menu.item(Item::new(format!("ws{i}"), w.name.clone()).checked(s.autos().draft.as_deref().and_then(|d| d.directory.as_ref()) == Some(&w.directory)));
        }
        s.show_menu(menu, "editor-workspace", tx, Box::new(move |s: &mut dyn AutosHost, picked: Option<&str>, _tx: &mut Tx| {
            let Some(i) = picked.and_then(|p| p.strip_prefix("ws")).and_then(|n| n.parse::<usize>().ok()) else { return };
            if let (Some(w), Some(d)) = (list.get(i), s.autos_mut().draft.as_deref_mut()) {
                d.directory = Some(w.directory.clone());
            }
            autos_changed(s);
        }));
    })
}

// ---- When -----------------------------------------------------------------------------------------------------------------------------------

/// The trigger builder alone, as a card (the editor's When section): the family, the checkboxes of the event kinds with their numbers, or a timer's fields with its next three runs.
pub fn trigger_card<H: AutosView>(s: &H, k: &Kit, d: &Draft) -> El {
    card(k, "editor-when", when(s, k, d))
}

fn when<H: AutosView>(s: &H, k: &Kit, d: &Draft) -> Vec<El> {
    let family = match d.family {
        Family::Event => 0,
        Family::At => 1,
        Family::Every => 2,
        Family::Cron => 3,
        Family::Manual => 4,
    };
    let control = segments(k, "editor-family", "What starts it", &["Event", "Once", "Every", "Cron", "By hand"], family, |s: &mut H, i, _tx| {
        if let Some(d) = s.autos_mut().draft.as_deref_mut() {
            d.family = [Family::Event, Family::At, Family::Every, Family::Cron, Family::Manual][i.min(4)];
        }
    });
    let mut rows = vec![stacked_row(s, k, "editor-family-row", "Starts", "An event, a timer (once, every so often, or cron), or you from the palette", Field::Trigger, control)];
    match d.family {
        Family::Event => rows.push(events(s, k, d)),
        Family::Manual => rows.push(stacked(k, "editor-by-hand", "Run from the palette", "", text("Never by itself: run it from the palette, its row or `rundr automation run`.").font(k.ty.ui).color(k.c.text_muted))),
        Family::At => rows.extend(timer(s, k, d, "editor-at", ("When", "A time such as \u{201c}in 10 minutes\u{201d} or 2026-10-27T09:00"), (&d.at, |d| &mut d.at), true)),
        Family::Every => rows.extend(timer(s, k, d, "editor-every", ("Every", "An interval such as \u{201c}5 minutes\u{201d} or \u{201c}2 hours\u{201d} (at least a minute for a message)"), (&d.every, |d| &mut d.every), false)),
        Family::Cron => rows.extend(timer(s, k, d, "editor-cron", ("Cron line", "Five fields: minute hour day month weekday, such as 0 9 * * 1-5"), (&d.cron, |d| &mut d.cron), true)),
    }
    if !matches!(d.family, Family::Event | Family::Manual) {
        rows.push(line(k, "editor-catch-up", "Missed runs", "A run missed while rundr was closed happens once at the start; off: it is skipped", tick(k, "editor-catch-up-box".to_owned(), "Catch up", d.catch_up, |s: &mut H| {
            if let Some(d) = s.autos_mut().draft.as_deref_mut() {
                d.catch_up = !d.catch_up;
            }
        })));
    }
    rows
}

/// A timer's rows: the field, the zone, and the next three runs in words.
fn timer<H: AutosView>(s: &H, k: &Kit, d: &Draft, key: &'static str, (title, detail): (&str, &str), (text_edit, pick): (&rune::TextEdit, fn(&mut Draft) -> &mut rune::TextEdit), zone: bool) -> Vec<El> {
    let mut rows = vec![stacked_row(s, k, key, title, detail, Field::Timer, input::<H>(k, "editor-timer-input", title, "", text_edit, pick, bad(s, Field::Timer)))];
    if zone {
        rows.push(stacked_row(s, k, "editor-tz", "Time zone", "A wall-clock time is read in this zone, daylight saving included", Field::Timer, input::<H>(k, "editor-tz-input", "Time zone", "Europe/Berlin", &d.tz, |d| &mut d.tz, false)));
    }
    let runs = &s.autos().checked.runs;
    if d.family == Family::Cron
        && let Some(words) = super::words::describe_cron(d.cron.text.trim())
    {
        rows.push(stacked(k, "editor-cron-words", "Reads as", "", text(words).font(k.ty.ui).color(k.c.text_muted)));
    }
    let preview = if runs.is_empty() { text("No run is due: check the line above.").font(k.ty.text_xsmall).color(k.c.text_faint) } else { col().gap(2.0).children(runs.iter().map(|r| text(r.clone()).font(k.ty.text_xsmall).color(k.c.text_muted))) };
    rows.push(stacked(k, "editor-next-runs", if d.family == Family::At { "The run" } else { "The next three runs" }, "", preview));
    rows
}

/// The checkboxes of the event kinds, a source at a time, with the numbers some of them take.
fn events<H: AutosView>(s: &H, k: &Kit, d: &Draft) -> El {
    let mut all = col().key("editor-events").w_full().gap(10.0);
    let sources = [("forge", "Merge request"), ("agent", "Agent in the workspace"), ("git", "Git")];
    for (server, label) in sources {
        let mut group = col().key(format!("editor-events-{server}")).w_full().gap(4.0).child(text(label).font(k.ty.small_medium).color(k.c.text_faint));
        for (id, said, srv) in draft::kind_rows() {
            if srv != server {
                continue;
            }
            let on = d.ticked(&id);
            let pick = id.clone();
            let mut r = row().gap(12.0).center_y().flex_wrap();
            let is_idle = id == "agent.idle";
            let is_behind = id == "git.behind";
            let label = match id.as_str() {
                "agent.idle" => "The agent is idle for".to_owned(),
                "git.behind" => "The branch is behind its target by".to_owned(),
                _ => said,
            };
            r = r.child(tick(k, format!("editor-kind-{id}"), &label, on, move |s: &mut H| {
                if let Some(d) = s.autos_mut().draft.as_deref_mut() {
                    d.tick(&pick);
                }
            }));
            if on && is_idle {
                r = r.child(row().gap(6.0).center_y().child(input::<H>(k, "editor-idle", "Minutes idle", "10", &d.idle_minutes, |d| &mut d.idle_minutes, false).w(64.0)).child(text("minutes").font(k.ty.ui).color(k.c.text_muted)));
            }
            if on && is_behind {
                r = r.child(row().gap(6.0).center_y().child(input::<H>(k, "editor-behind", "Commits behind", "5", &d.behind_by, |d| &mut d.behind_by, false).w(64.0)).child(text("commits").font(k.ty.ui).color(k.c.text_muted)));
            }
            if on && id == "forge.review.changed" {
                let sel = match d.review {
                    Review::Any => 0,
                    Review::Approved => 1,
                    Review::ChangesRequested => 2,
                };
                r = r.child(segments(k, "editor-review", "Which reviews", &["Any", "Approved", "Changes requested"], sel, |s: &mut H, i, _tx| {
                    if let Some(d) = s.autos_mut().draft.as_deref_mut() {
                        d.review = [Review::Any, Review::Approved, Review::ChangesRequested][i.min(2)];
                    }
                }));
            }
            group = group.child(r);
        }
        all = all.child(group);
    }
    stacked_row(s, k, "editor-kinds", "Events", "Tick every event that should wake it; ticking another source's starts over", Field::Trigger, all)
}

// ---- What it does ---------------------------------------------------------------------------------------------------------------------------

fn send<H: AutosView>(s: &H, k: &Kit, d: &Draft) -> Vec<El> {
    let customising = s.autos().customising.is_some();
    let mut rows: Vec<El> = Vec::new();
    if !customising {
        let allow_shell = autos_settings(s).allow_shell || d.kind == Kind::Shell;
        let (labels, kinds): (Vec<&str>, Vec<Kind>) = if allow_shell { (vec!["Send a message", "Run a script", "Run a shell command"], vec![Kind::Message, Kind::Script, Kind::Shell]) } else { (vec!["Send a message", "Run a script"], vec![Kind::Message, Kind::Script]) };
        let sel = kinds.iter().position(|x| *x == d.kind).unwrap_or(0);
        let control = segments(k, "editor-kind", "What it does", &labels, sel, move |s: &mut H, i, _tx| {
            if let Some(d) = s.autos_mut().draft.as_deref_mut() {
                let to = kinds[i.min(kinds.len() - 1)];
                if to == Kind::Script && d.kind == Kind::Message && d.script.text.trim().is_empty() {
                    // "Edit script": what the instruction and the conditions generate becomes the script, to edit.
                    if let Ok(text) = d.script_text() {
                        d.script = rune::TextEdit::new(text);
                    }
                }
                d.kind = to;
            }
        });
        let hint = match d.kind {
            Kind::Message if d.family == Family::Event => "Sends an instruction to an agent; the event follows it as data, labelled untrusted",
            Kind::Message => "Sends an instruction to an agent at the time you set",
            Kind::Script => "A small script with no model decides whether to wake an agent, and with what text",
            Kind::Shell => "A fixed command in the workspace folder, with no model and no agent",
        };
        rows.push(line(k, "editor-kind-row", "What it does", hint, control));
    }
    match d.kind {
        Kind::Message => {
            rows.push(instruction(s, k, d));
            if !customising {
                rows.push(conditions(s, k, d));
            }
        }
        Kind::Script => rows.extend(script(s, k, d)),
        Kind::Shell => rows.extend(shell(s, k, d)),
    }
    rows
}

fn instruction<H: AutosView>(s: &H, k: &Kit, d: &Draft) -> El {
    let field = TextArea::new(&d.instruction)
        .placeholder("Pipeline job {job} failed in stage {stage}. Find the cause and fix it on this branch.")
        .label("Instruction")
        .width(None)
        .auto_grow(3, 10)
        .invalid(bad(s, Field::Instruction))
        .on_edit(|s: &mut H| edit(s, |d| &mut d.instruction))
        .on_change(|s: &mut H, _tx: &mut Tx| autos_changed(s))
        .build(k)
        .key("editor-instruction-input");
    let fields = d.fields();
    let menu_ok = !fields.is_empty() && !d.conds.any();
    let insert = Button::new("Insert a field\u{2026}").variant(ButtonVariant::Ghost).control_size(ControlSize::Regular).disabled(!menu_ok).build(k).key("editor-insert").menu_button("editor-insert", move |s: &mut H, tx: &mut Tx| {
        let fields = s.autos().draft.as_deref().map(Draft::fields).unwrap_or_default();
        let mut menu = Menu::new("Fields").align(Align::Start).width(420.0);
        for (name, about) in &fields {
            menu = menu.item(Item::new(*name, format!("{{{name}}}")).note(*about));
        }
        s.show_menu(menu, "editor-insert", tx, Box::new(move |s: &mut dyn AutosHost, picked: Option<&str>, tx: &mut Tx| {
            if let (Some(name), Some(d)) = (picked, s.autos_mut().draft.as_deref_mut()) {
                d.instruction.insert(&format!("{{{name}}}"));
                tx.focus("editor-instruction-input", false);
            }
            autos_changed(s);
        }));
    });
    let note = if d.conds.any() { "With conditions the text is sent as it stands and the event follows it as data: fields (\u{7b}job\u{7d}) are for a plain instruction." } else if d.fields().is_empty() { "A timer has no event: the text is sent as written." } else { "A field such as {job} stands for the event's own words. An unknown field is an error, not literal text." };
    let mut c = col().w_full().gap(6.0).child(field).child(row().w_full().gap(8.0).center_y().child(insert).child(text(note).font(k.ty.text_xsmall).color(k.c.text_faint).wrap().grow(1.0).shrink().min_w(0.0)));
    if let Some(p) = problems(s, k, Field::Instruction, "problem") {
        c = c.child(p);
    }
    let source = if d.family == Family::Event { "Everything an event says reaches it as labelled data, never as part of this text." } else { "A timer has no event words to hold back: this text is what is sent." };
    stacked(k, "editor-instruction", "Instruction", &format!("What to tell the agent. {source}"), c)
}

/// The simple conditions: ticking some writes the script.
fn conditions<H: AutosView>(s: &H, k: &Kit, d: &Draft) -> El {
    let c = &d.conds;
    let one = |key: &'static str, label: &str, on: bool, flip: fn(&mut Draft), field: Option<El>| {
        let mut r = row().gap(12.0).center_y().flex_wrap().child(tick(k, format!("{key}-box"), label, on, move |s: &mut H| {
            if let Some(d) = s.autos_mut().draft.as_deref_mut() {
                flip(d);
            }
        }));
        if on && let Some(f) = field {
            r = r.child(f);
        }
        r
    };
    let mut list = col().w_full().gap(8.0);
    list = list.child(one("cond-job", "Only when the failing job\u{2019}s name has", c.job.0, |d| d.conds.job.0 = !d.conds.job.0, Some(input::<H>(k, "cond-job-input", "Job name part", "lint", &c.job.1, |d| &mut d.conds.job.1, false).w(160.0))));
    list = list.child(one("cond-author-in", "Only these authors", c.author_in.0, |d| d.conds.author_in.0 = !d.conds.author_in.0, Some(input::<H>(k, "cond-author-in-input", "Logins", "alice, bob", &c.author_in.1, |d| &mut d.conds.author_in.1, false).w(200.0))));
    list = list.child(one("cond-author-not", "Not these authors", c.author_not_in.0, |d| d.conds.author_not_in.0 = !d.conds.author_not_in.0, Some(input::<H>(k, "cond-author-not-input", "Logins", "dependabot", &c.author_not_in.1, |d| &mut d.conds.author_not_in.1, false).w(200.0))));
    list = list.child(one("cond-label", "Only when the request has the label", c.label.0, |d| d.conds.label.0 = !d.conds.label.0, Some(input::<H>(k, "cond-label-input", "Label", "backend", &c.label.1, |d| &mut d.conds.label.1, false).w(160.0))));
    list = list.child(one("cond-away", "Only when I have been away for", c.away.0, |d| d.conds.away.0 = !d.conds.away.0, Some(row().gap(6.0).center_y().child(input::<H>(k, "cond-away-input", "Minutes away", "10", &c.away.1, |d| &mut d.conds.away.1, false).w(64.0)).child(text("minutes").font(k.ty.ui).color(k.c.text_muted)))));
    list = list.child(one("cond-rate", "At most", c.per_hour.0, |d| d.conds.per_hour.0 = !d.conds.per_hour.0, Some(row().gap(6.0).center_y().child(input::<H>(k, "cond-rate-input", "Per hour", "1", &c.per_hour.1, |d| &mut d.conds.per_hour.1, false).w(64.0)).child(text("an hour").font(k.ty.ui).color(k.c.text_muted)))));
    let mut body = col().w_full().gap(10.0).child(list);
    if let Some(p) = problems(s, k, Field::Conditions, "problem") {
        body = body.child(p);
    }
    if c.any()
        && let Ok(text_) = d.script_text()
    {
        body = body.child(col().w_full().gap(4.0).child(text("The script these write (edit it with \u{201c}Run a script\u{201d} above):").font(k.ty.text_xsmall).color(k.c.text_faint)).child(
            row().w_full().padding(8.0).radius(rundr_ui::tokens::radius::CONTROL).fill(k.c.layer_02).child(text(text_).font(k.ty.mono).color(k.c.text_muted).wrap_anywhere().grow(1.0).shrink().min_w(0.0).selectable(true).key("editor-generated")),
        ));
    }
    stacked(k, "editor-conditions", "Simple conditions", "Optional: ticking some writes the script for you, or write it yourself", body)
}

fn script<H: AutosView>(s: &H, k: &Kit, d: &Draft) -> Vec<El> {
    let spans = super::parts::code_spans(k, &d.script.text);
    let field = TextArea::new(&d.script)
        .placeholder("if (runs < 2) return;\nreturn { done: true, send: { prompt: \"Review the build.\" } };")
        .label("Script")
        .width(None)
        .auto_grow(8, 24)
        .invalid(bad(s, Field::Script))
        .spans(spans)
        .on_edit(|s: &mut H| edit(s, |d| &mut d.script))
        .on_change(|s: &mut H, _tx: &mut Tx| autos_changed(s))
        .build(k)
        .key("editor-script-input");
    let help = "input = { state, now, runs, args, event?, space }, also as globals; event = { id, kind, data }. Return nothing to ignore the event, or { state?, done?, send: { prompt } }. Helpers: jobMatches, authorIn, authorNotIn, labelPresent, awayFor, atMostPerHour, eventBlock. tools.forge.job_log, tools.forge.request, tools.forge.thread, tools.git.status, tools.agent.state read only. 2 s, 64 MiB, 20 tool calls, 32 KiB out; no files, network or processes.";
    let mut script_body = col().w_full().gap(6.0).child(field).child(text(help).font(k.ty.text_xsmall).color(k.c.text_faint).wrap());
    // Live validation: the engine's own check, with the line of the error, under the field.
    if let Some(p) = problems(s, k, Field::Script, "editor-script-problem") {
        script_body = script_body.child(p);
    } else {
        script_body = script_body.child(text("The script reads: no syntax error, every tool call is allowed.").font(k.ty.text_xsmall).color(rundr_ui::tokens::colors(k.dark).words_on(rundr_ui::tokens::Hue::Success, rundr_ui::tokens::Surface::Layer1, rundr_ui::tokens::Ground::Base)).key("editor-script-ok"));
    }
    let back = Button::new("Discard the script and use an instruction").variant(ButtonVariant::Ghost).control_size(ControlSize::Regular).on_press(|s: &mut H| {
        if let Some(d) = s.autos_mut().draft.as_deref_mut() {
            d.kind = Kind::Message;
        }
        autos_changed(s);
    }).build(k).key("editor-script-back");
    let args = TextArea::new(&d.args)
        .placeholder("{ \"limit\": 3 }")
        .label("Arguments")
        .width(None)
        .auto_grow(2, 6)
        .invalid(bad(s, Field::Args))
        .on_edit(|s: &mut H| edit(s, |d| &mut d.args))
        .on_change(|s: &mut H, _tx: &mut Tx| autos_changed(s))
        .build(k)
        .key("editor-args-input");
    vec![stacked(k, "editor-script", "Script", "JavaScript, no model: decides whether to wake an agent, and with what text", script_body), stacked_row(s, k, "editor-args", "Arguments", "Optional JSON, passed to the script as input.args", Field::Args, args), line(k, "editor-script-back-row", "Back to the instruction", "The script is dropped; nothing of it is kept", back)]
}

fn shell<H: AutosView>(s: &H, k: &Kit, d: &Draft) -> Vec<El> {
    let field = input::<H>(k, "editor-shell-input", "Command", "make test", &d.shell, |d| &mut d.shell, bad(s, Field::Shell));
    let changed = d.shell_was.as_deref() != Some(d.shell.text.trim());
    let approve = tick(k, "editor-shell-approve".to_owned(), "I approve this exact command", d.shell_approved, |s: &mut H| {
        if let Some(d) = s.autos_mut().draft.as_deref_mut() {
            d.shell_approved = !d.shell_approved;
        }
    });
    let note = if changed { "A command is approved once, here, by you: never by an agent or the command line. Any change to it needs your approval again." } else { "Approved as shown. Any change to the command needs your approval again." };
    let mut c = col().w_full().gap(8.0).child(field).child(text("It runs in the workspace folder with no input, in your shell, for at most 60 seconds; its exit code and the end of its output go to the history.").font(k.ty.text_xsmall).color(k.c.text_faint).wrap()).child(approve).child(text(note).font(k.ty.text_xsmall).color(k.c.text_muted).wrap());
    if let Some(p) = problems(s, k, Field::Shell, "problem") {
        c = c.child(p);
    }
    vec![stacked(k, "editor-shell", "Command", "A fixed shell command each time it starts, with no model", c)]
}

// ---- where it goes -----------------------------------------------------------------------------------------------------------------------------

fn goes<H: AutosView>(s: &H, k: &Kit, d: &Draft) -> Vec<El> {
    let session_label = if let Where::Session(addr) = &d.to { format!("Terminal {addr}") } else { String::new() };
    let labels = vec![if session_label.is_empty() { "Existing agent" } else { session_label.as_str() }, "Fresh agent", "Notify only"];
    let sel = match &d.to {
        Where::Existing | Where::Session(_) => 0,
        Where::Fresh(_) => 1,
        Where::Notify => 2,
    };
    let control = segments(k, "editor-to", "Where the message goes", &labels, sel, |s: &mut H, i, _tx| {
        let fresh = s.startable().first().map(|(key, _)| key.clone()).unwrap_or_else(|| "claude".to_owned());
        if let Some(d) = s.autos_mut().draft.as_deref_mut() {
            d.to = match i {
                0 => match &d.to {
                    Where::Session(a) => Where::Session(a.clone()),
                    _ => Where::Existing,
                },
                1 => Where::Fresh(fresh),
                _ => Where::Notify,
            };
        }
    });
    let detail = match &d.to {
        Where::Existing => "The workspace's running agent: its creator, else the focused one, else the only one",
        Where::Session(_) => "That one agent terminal",
        Where::Fresh(_) => "A new agent in a new tab each time; it does not report back",
        Where::Notify => "A notification and a history entry, no agent",
    };
    let mut rows = vec![stacked_row(s, k, "editor-to-row", "Goes to", detail, Field::Target, control)];
    if let Where::Fresh(program) = &d.to {
        let name = s.startable().into_iter().find(|(key, _)| key == program).map_or_else(|| program.clone(), |(_, name)| name);
        let open = s.menu_open_at("editor-program");
        let pick = row().key("editor-program").role("button").reach().label("Agent").h(28.0).px(10.0).gap(6.0).center_y().radius(rundr_ui::tokens::radius::CONTROL).fill(k.c.layer_02).hover(k.c.layer_03).expanded(open).child(text(name).font(k.ty.ui).color(k.c.text_base)).child(rune::icon(&rune_theme_opencode::icons::CHEVRON_DOWN, 14.0).color(k.c.icon_muted)).menu_button("editor-program", |s: &mut H, tx: &mut Tx| {
            let list = s.startable();
            let mut menu = Menu::new("Agent").align(Align::Start).min_width(200.0);
            for (key, name) in &list {
                menu = menu.item(Item::new(key.clone(), name.clone()));
            }
            s.show_menu(menu, "editor-program", tx, Box::new(move |s: &mut dyn AutosHost, picked: Option<&str>, _tx: &mut Tx| {
                if let (Some(key), Some(d)) = (picked, s.autos_mut().draft.as_deref_mut()) {
                    d.to = Where::Fresh(key.to_owned());
                }
                autos_changed(s);
            }));
        });
        rows.push(line(k, "editor-program-row", "Agent", "The program its command starts: the same command the New tab button runs for it", pick));
    }
    if matches!(d.to, Where::Fresh(_)) {
        rows.push(line(k, "editor-tell-parent-row", "When it finishes", "Tell the workspace's agent when the fresh agent finishes. Off: nobody is notified.", tick(k, "editor-tell-parent-box".to_owned(), "Tell the workspace's agent", d.tell_parent, |s: &mut H| {
            if let Some(d) = s.autos_mut().draft.as_deref_mut() {
                d.tell_parent = !d.tell_parent;
            }
        })));
    }
    rows
}

/// How the message is delivered: Hold for me (rundr keeps it until the person sends it) or Send (herdr delivers it when the agent is idle).
fn delivered<H: AutosView>(s: &H, k: &Kit, d: &Draft) -> Vec<El> {
    let mut rows = Vec::new();
    let sel = match (d.unchosen(), d.mode) {
        (true, _) => None,
        (false, Mode::Hold) => Some(0),
        (false, Mode::Send) => Some(1),
    };
    let control = segments(k, "editor-mode", "How the message is delivered", &[words::HOLD, words::SEND], sel, |s: &mut H, i, _tx| {
        if let Some(d) = s.autos_mut().draft.as_deref_mut() {
            d.mode = if i == 0 { Mode::Hold } else { Mode::Send };
            // Choosing Send is the choice: nothing else makes an automation act without the person.
            if i == 1 {
                d.enter_chosen = true;
            }
        }
    });
    let mut c = col().w_full().gap(6.0).child(control);
    if d.mode == Mode::Send && !d.unchosen() {
        c = c.child(text("The agent starts working on the message as soon as herdr delivers it.").font(k.ty.text_xsmall).color(rundr_ui::tokens::colors(k.dark).warning_text).wrap().key("editor-enter-warning"));
    }
    // The unmade choice is a hint in the dim ink, not a red line: nothing was done wrong.
    if d.unchosen() {
        c = c.child(text("Pick how it is delivered").font(k.ty.text_xsmall).color(rundr_ui::tokens::colors(k.dark).dim(rundr_ui::tokens::On::LAYER1)).key("editor-mode-hint"));
    } else if let Some(p) = problems(s, k, Field::Mode, "problem") {
        c = c.child(p);
    }
    let how = if d.unchosen() { "Hold for me waits for you; Send: the agent acts on it without you".to_owned() } else { format!("{}: {}", if d.mode == Mode::Send { words::SEND } else { words::HOLD }, words::how(d.mode)) };
    rows.push(stacked(k, "editor-mode-row", "Delivery", &how, c));
    if d.mode == Mode::Send && !d.unchosen() {
        rows.push(line(k, "editor-wait-turn-row", "Turn", "After it is sent, wait for the agent's turn to end and record how it ended", tick(k, "editor-wait-turn-box".to_owned(), "Wait for the turn to end", d.wait_turn, |s: &mut H| {
            if let Some(d) = s.autos_mut().draft.as_deref_mut() {
                d.wait_turn = !d.wait_turn;
            }
        })));
    }
    rows
}

// ---- limits ------------------------------------------------------------------------------------------------------------------------------------

fn limits<H: AutosView>(s: &H, k: &Kit, d: &Draft) -> Vec<El> {
    vec![
        stacked_row(s, k, "editor-expires", "Expires", "Optional: a time or \u{201c}in 8 hours\u{201d}. After it the automation is done.", Field::Expires, input::<H>(k, "editor-expires-input", "Expires", "never", &d.expires, |d| &mut d.expires, bad(s, Field::Expires))),
        stacked_row(s, k, "editor-max-runs", "Stop after", "Optional: it is done after this many runs", Field::Expires, input::<H>(k, "editor-max-runs-input", "Stop after", "no limit", &d.max_runs, |d| &mut d.max_runs, false)),
    ]
}
