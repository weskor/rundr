//! The page's questions, in OpenCode's dialog presets (`change::dialog`): "Delete automation" (OpenCode's words), discarding a changed form, "Run now" (the sample event and the workspace,
//! and the plain statement that this really types), a run's whole last output, and forgetting a workspace's overrides and state. A confirmation opens on its Cancel, so Enter keeps things as they are.

use opencode_ui::dialog::DialogSize;
use opencode_ui::palette::Pal;
use opencode_ui::style::UI;
use rune::{El, Tx, col, icon, row, text};
use rune_theme_opencode::icons as ic;

use super::mode::{self, State};
use super::parts::{CODE, Reach as _, code_card};
use rundr_ui::dialog::{self, Spec, cancel, primary};
use rundr_ui::dialog::focusable;
use crate::*;

/// Whatever dialog the page's machine is asking, as the layer's elements.
pub fn all<H: AutosView>(s: &H, p: &'static Pal, win: [f32; 2]) -> Vec<El> {
    match &s.autos().mode {
        State::Discarding { .. } => discard(s, p, win),
        State::Deleting { id } => delete(s, p, win, id),
        State::Running { id, sample, workspace } => run(s, p, win, id, *sample, workspace.as_deref()),
        State::Output { id } => output(s, p, win, id),
        State::Forgetting { workspace } => forget(s, p, win, workspace),
        State::Resuming { id } => resume(s, p, win, id),
        State::Closed | State::Browsing | State::Editing { .. } => Vec::new(),
    }
}

/// "Resume" of an automation that sends: the one line that says the agent then acts without the person, and a button that names it.
fn resume<H: AutosView>(s: &H, p: &'static Pal, win: [f32; 2], id: &str) -> Vec<El> {
    let name = autos_engine(s).and_then(|e| e.definitions().iter().find(|d| d.id == id).map(|d| d.name.clone())).unwrap_or_default();
    let spec = Spec::new("automations-resume", format!("Resume \u{201c}{name}\u{201d}?"), DialogSize::Normal, dismiss::<H>)
        .body(plain(p, "resume-detail", "This automation sends its message: herdr delivers it when the agent is idle, and the agent then acts on it without you. Resume it only if you want that."))
        .own_keys()
        .button(focusable(p, cancel_tx::<H>(p, "resume-cancel", "Cancel")).autofocus())
        .button(focusable(p, primary(p, "resume-ok", "Resume and let it send", |s: &mut H, tx: &mut Tx| autos_event(s, mode::Event::ConfirmResume, tx))));
    dialog::layer(s, p, win, spec)
}

/// A press outside, the cross or Escape: nothing is done, and the keyboard is given back to what asked (the close hook has no `Tx`: the poll hands the focus over, `Rundr::autos_refocus`).
fn dismiss<H: AutosHost>(s: &mut H) {
    for effect in mode::step(&mut s.autos_mut().mode, mode::Event::Dismiss) {
        if let mode::Effect::Focus(key) = effect {
            s.autos_mut().refocus = Some(key);
        }
    }
}

/// The question's own Cancel: the same, with the keyboard given back at once.
fn cancel_tx<H: AutosView>(p: &Pal, key: &'static str, label: &str) -> El {
    rundr_ui::buttons::ghost_button(p, key, label).on_press_tx(|s: &mut H, tx: &mut Tx| autos_event(s, mode::Event::Dismiss, tx))
}

fn plain(p: &Pal, key: &'static str, words: &str) -> El {
    text(words.to_owned()).font(UI.lh(20.0)).color(p.muted).wrap().w_full().key(key)
}

fn discard<H: AutosView>(s: &H, p: &'static Pal, win: [f32; 2]) -> Vec<El> {
    let spec = Spec::new("automations-discard", "Discard changes?", DialogSize::Normal, |s: &mut H| {
        let _ = mode::step(&mut s.autos_mut().mode, mode::Event::Keep);
    })
    .body(plain(p, "discard-detail", "You changed this automation and did not save it."))
    .own_keys()
    .button(focusable(p, cancel(p, "discard-keep", "Keep editing", |s: &mut H| {
        let _ = mode::step(&mut s.autos_mut().mode, mode::Event::Keep);
    })).autofocus())
    .button(focusable(p, primary(p, "discard-ok", "Discard changes", |s: &mut H, tx: &mut Tx| autos_event(s, mode::Event::Discard, tx))));
    dialog::layer(s, p, win, spec)
}

fn delete<H: AutosView>(s: &H, p: &'static Pal, win: [f32; 2], id: &str) -> Vec<El> {
    let name = autos_engine(s).and_then(|e| e.definitions().iter().find(|d| d.id == id).map(|d| d.name.clone())).unwrap_or_default();
    let spec = Spec::new("automations-delete", "Delete automation", DialogSize::Normal, dismiss::<H>)
        .body(plain(p, "delete-detail", &format!("Delete \u{201c}{name}\u{201d}? It will not fire again. Its history in every workspace goes with it.")))
        .own_keys()
        .button(focusable(p, cancel_tx::<H>(p, "delete-cancel", "Cancel")).autofocus())
        .button(focusable(p, primary(p, "delete-ok", "Delete", |s: &mut H, tx: &mut Tx| autos_event(s, mode::Event::ConfirmDelete, tx))));
    dialog::layer(s, p, win, spec)
}

fn forget<H: AutosView>(s: &H, p: &'static Pal, win: [f32; 2], workspace: &str) -> Vec<El> {
    let (own, overrides) = autos_engine(s).map_or((0, 0), |e| e.forgettable(workspace));
    let name = autos_workspaces(s).into_iter().find(|(k, _)| k == workspace).map_or_else(|| "this workspace".to_owned(), |(_, n)| n);
    let plural = |n: usize, one: &str, many: &str| format!("{n} {}", if n == 1 { one } else { many });
    let words = format!(
        "Delete everything rundr keeps of the automations of {name}: {}, {}, what each remembers and its history. The global automations stay.",
        plural(own, "automation that belongs only to it", "automations that belong only to it"),
        plural(overrides, "override of a global one", "overrides of global ones")
    );
    let spec = Spec::new("automations-forget", "Forget this workspace\u{2019}s automations", DialogSize::Normal, dismiss::<H>)
        .body(plain(p, "forget-detail", &words))
        .own_keys()
        .button(focusable(p, cancel_tx::<H>(p, "forget-cancel", "Cancel")).autofocus())
        .button(focusable(p, primary(p, "forget-ok", "Delete its automation data", |s: &mut H, tx: &mut Tx| autos_event(s, mode::Event::ConfirmForget, tx))));
    dialog::layer(s, p, win, spec)
}

fn output<H: AutosView>(s: &H, p: &'static Pal, win: [f32; 2], id: &str) -> Vec<El> {
    let text_ = autos_selected_row(s).filter(|r| r.id == id).or_else(|| autos_groups(s).iter().flat_map(|g| g.rows.iter()).find(|r| r.id == id).cloned()).and_then(|r| r.last_output).unwrap_or_else(|| "Nothing yet: it has not run.".to_owned());
    let spec = Spec::new("automations-output", "Last output", DialogSize::Large, dismiss::<H>)
        .body(col().key("output-body").w_full().child(code_card(s, p, &format!("{id}/dialog-output"), &text_, CODE)))
        .own_keys()
        .button(focusable(p, cancel_tx::<H>(p, "output-close", "Close")).autofocus());
    dialog::layer(s, p, win, spec)
}

/// "Run now": the sample event it is run on (grouped by the source that raises it, under a search field in the list look, in a list that scrolls by itself so the dialog stays the Large preset),
/// the workspace it is run in, and the plain statement that this is real.
fn run<H: AutosView>(s: &H, p: &'static Pal, win: [f32; 2], id: &str, sample: usize, workspace: Option<&str>) -> Vec<El> {
    let row_ = autos_groups(s).iter().flat_map(|g| g.rows.iter()).find(|r| r.id == id).cloned();
    let mut body = col().key("run-body").w_full().gap(12.0);
    let delivery = row_.as_ref().map(|r| r.delivery.clone()).unwrap_or_default();
    body = body.child(plain(p, "run-detail", &format!("This is a real run, not a test: it does what the automation does ({delivery}), under the same rules (one message a minute, never while you type in that terminal). It counts as a run and is written to the history.")));
    if !s.autos().run_samples.is_empty() {
        body = body.child(samples(s, p, sample));
    }
    let workspaces = autos_workspaces(s);
    if workspaces.len() > 1 && row_.as_ref().is_some_and(|r| r.is_global()) {
        let mut list = col().key("run-workspaces").w_full().gap(2.0).child(text("In this workspace").font(rune::TextStyle::new(11.0, 530.0).lh(14.0)).color(p.faint));
        for (key, name) in workspaces {
            let on = workspace == Some(key.as_str());
            let k2 = key.clone();
            list = list.child(choice(p, format!("run-ws-{key}"), &name, on, move |s: &mut H, tx: &mut Tx| autos_event(s, mode::Event::PickWorkspace(k2.clone()), tx)));
        }
        body = body.child(list);
    }
    let spec = Spec::new("automations-run", "Run now", DialogSize::Large, dismiss::<H>)
        .body(body)
        .own_keys()
        .button(focusable(p, cancel_tx::<H>(p, "run-cancel", "Cancel")).autofocus())
        .button(focusable(p, primary(p, "run-ok", "Run it now", |s: &mut H, tx: &mut Tx| autos_event(s, mode::Event::ConfirmRun, tx))));
    dialog::layer(s, p, win, spec)
}

/// The words of the source an event comes from, for a group's heading.
fn server_words(server: &str) -> String {
    match server {
        "forge" => "Merge request".to_owned(),
        "agent" => "Agent".to_owned(),
        "git" => "Git".to_owned(),
        other => other.to_owned(),
    }
}

/// The samples a run can be made on: a search field, then the events whose words contain what it holds, a group for each source, in a list of its own that scrolls.
fn samples<H: AutosView>(s: &H, p: &'static Pal, picked: usize) -> El {
    use rune::{Key, KeyEvent, TextEdit};
    let label_font = rune::TextStyle::new(11.0, 530.0).lh(14.0);
    let query = s.autos().run_query.text.trim().to_lowercase();
    let mut groups: Vec<(String, Vec<usize>)> = Vec::new();
    for (i, (label, event)) in s.autos().run_samples.iter().enumerate() {
        if !query.is_empty() && !format!("{label} {} {}", event.server, event.event).to_lowercase().contains(&query) {
            continue;
        }
        match groups.iter_mut().find(|(g, _)| *g == event.server) {
            Some((_, rows)) => rows.push(i),
            None => groups.push((event.server.clone(), vec![i])),
        }
    }
    let mut list = col().key("run-samples").w_full().gap(2.0);
    for (server, rows) in &groups {
        list = list.child(text(server_words(server)).key(format!("run-group-{server}")).font(label_font).color(p.faint).px(8.0).pt(6.0).pb(2.0));
        for i in rows {
            let i = *i;
            list = list.child(choice(p, format!("run-sample-{i}"), &s.autos().run_samples[i].0, i == picked, move |s: &mut H, tx: &mut Tx| autos_event(s, mode::Event::PickSample(i), tx)));
        }
    }
    if groups.is_empty() {
        list = list.child(text("No sample matches").key("run-samples-empty").font(UI).color(p.muted).px(8.0).py(8.0));
    }
    let clear = |s: &mut H, _tx: &mut Tx| s.autos_mut().run_query = TextEdit::new("");
    let field = opencode_ui::panel_chrome::filter_field(
        p,
        "run-search",
        &s.autos().run_query,
        "run-search-field",
        "Search sample events",
        |s: &mut H| &mut s.autos_mut().run_query,
        |_s: &mut H, _tx: &mut Tx| {},
        clear,
        false,
        |s: &mut H, ev: &KeyEvent, _tx: &mut Tx| {
            if ev.key == Key::Escape && !s.autos().run_query.text.is_empty() {
                s.autos_mut().run_query = TextEdit::new("");
                return true;
            }
            false
        },
    );
    let viewport = col().w_full().max_h(240.0).min_h(0.0);
    col()
        .key("run-sample-box")
        .w_full()
        .gap(6.0)
        .child(text("On this sample event").font(label_font).color(p.faint))
        .child(field)
        .child(rundr_ui::scrolls::area(p, "run-sample-scroll", rundr_ui::scrolls::Cue::List, viewport, list))
}

/// A 28 pt choice row with a check at its end where it is the one chosen.
fn choice<H: AutosView>(p: &Pal, key: String, label: &str, on: bool, press: impl Fn(&mut H, &mut Tx) + 'static) -> El {
    let mut r = row().key(key).role("radio").reach().label(label.to_owned()).focus_selected(on).w_full().h(28.0).px(8.0).gap(8.0).center_y().radius(rundr_ui::tokens::radius::CONTROL).hover(p.hover).fill(if on { p.layer2 } else { rune::Color::TRANSPARENT }).on_press_tx(press).child(text(label.to_owned()).font(UI).color(p.text).grow(1.0).shrink().min_w(0.0).truncate_fade());
    if on {
        r = r.child(icon(&ic::CHECK, 16.0).color(p.icon));
    }
    r
}
