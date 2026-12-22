//! "Try it": what an automation would do on a sample of its own event, from its page and while it is paused. The run is the Test panel's (`rundr_automations::preview::test`): nothing is read from a forge, sent,
//! started, notified or saved. The dialog offers what comes after it: turn the automation on, or run it for real.

use opencode_ui::dialog::DialogSize;
use opencode_ui::palette::Pal;
use rundr_automations::events;
use rundr_automations::model::{Action, Event as Sample, Trigger};
use rundr_automations::preview::{self, Test as Trial};
use rundr_automations::script::Space;
use rundr_ui::dialog::{self, Spec, focusable, primary};
use rundr_ui::tokens::ty;
use rune::{El, Tx, col, text};

use super::mode::{self, Event};
use super::model::Row;
use crate::*;

/// The samples of the events `trigger` waits for, in its order; none for a timer.
fn samples_of(trigger: &Trigger, now: Ms) -> Vec<(String, Sample)> {
    let Trigger::Event { server, event, .. } = trigger else { return Vec::new() };
    let kinds = events::kinds(event);
    draft::samples(Some(trigger), now).into_iter().enumerate().filter(|(n, (_, e))| *n == 0 || (&e.server == server && kinds.iter().any(|k| *k == "*" || *k == e.event))).map(|(_, s)| s).collect()
}

/// Whether there is something to try: a script run by hand may ask a question, which a test does not.
pub fn offered(r: &Row) -> bool {
    r.def.trigger != Trigger::Manual
}

/// Works out what the automation would do on sample `n` and keeps it for the dialog.
pub(crate) fn work_out(s: &mut dyn AutosHost, id: &str, n: usize) {
    let Some(r) = autos_groups(s).iter().flat_map(|g| g.rows.iter()).find(|r| r.id == id).cloned() else { return };
    let now = autos_now(s);
    let samples = samples_of(&r.def.trigger, now);
    let event = samples.get(n).map(|(_, e)| e.clone());
    let to = match &r.def.action {
        Action::Prompt { to, .. } | Action::Code { to, .. } => to.clone(),
        Action::Shell { .. } => None,
    };
    let (name, repo, branch) = autos_front_words(s);
    let result = preview::test(Trial { name: &r.name, action: &r.def.action, mode: r.def.mode, to: to.as_ref(), creator: r.def.session_id.as_deref(), event, state: None, runs: 0, space: Space { name, repo, branch, away_minutes: None }, now });
    s.autos_mut().run_samples = samples;
    s.autos_mut().test = Test { sample: n, last_real: None, result: Some(result), stamp: String::new() };
}

pub(crate) fn dialog<H: AutosView>(s: &H, p: &'static Pal, win: [f32; 2], id: &str, picked: usize) -> Vec<El> {
    let Some(r) = autos_groups(s).iter().flat_map(|g| g.rows.iter()).find(|r| r.id == id).cloned() else { return Vec::new() };
    let k = rundr_ui::theme::kit(p.dark);
    let samples = &s.autos().run_samples;
    let on = samples.get(picked).map_or_else(|| "A timer has no event: this is what each run does.".to_owned(), |(label, _)| format!("On an example event: {}.", label.to_lowercase()));
    let mut body = col().key("try-body").w_full().gap(12.0).child(text(format!("{on} Nothing is sent.")).key("try-detail").font(ty::BODY).color(p.muted).wrap().w_full());
    if samples.len() > 1 {
        let mut list = col().key("try-samples").w_full().gap(2.0);
        for (n, (label, _)) in samples.iter().enumerate() {
            list = list.child(dialogs::choice(p, format!("try-sample-{n}"), label, n == picked, move |s: &mut H, tx: &mut Tx| autos_event(s, Event::PickSample(n), tx)));
        }
        body = body.child(list);
    }
    if let Some(result) = &s.autos().test.result {
        body = body.child(testpanel::outcome(k, result, false));
    }
    let close = rundr_ui::buttons::ghost_button(p, "try-close", "Close").on_press(|s: &mut H, tx: &mut Tx| autos_event(s, Event::Dismiss, tx));
    let mut spec = Spec::new("automations-try", format!("Try \u{201c}{}\u{201d}", r.name), DialogSize::Large, |s: &mut H| {
        if let Some(mode::Effect::Focus(key)) = mode::step(&mut s.autos_mut().mode, Event::Dismiss).pop() {
            s.autos_mut().refocus = Some(key);
        }
    })
    .body(body)
    .own_keys()
    .button(focusable(p, close).autofocus());
    if !r.finished() {
        let (id, paused) = (r.id.clone(), r.paused());
        let label = if paused { detail::turn_on(&r) } else { "Run it now\u{2026}" };
        spec = spec.button(focusable(p, primary(p, "try-next", label, move |s: &mut H, tx: &mut Tx| {
            autos_event(s, Event::Dismiss, tx);
            if paused { autos_resume_ask(s, &id, tx) } else { autos_ask_run(s, &id, tx) }
        })));
    }
    dialog::layer(s, p, win, spec)
}
