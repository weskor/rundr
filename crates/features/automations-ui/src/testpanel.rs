//! The Test panel: pick a sample event (one per kind, and "Last real event" from the history), see what the script returned, what herdr will be asked to send (the untrusted block visibly set
//! apart), where it would go and whether it would be sent or held for the person. **Nothing is ever sent from here**: the run is `rundr_automations::preview::test`, which reads no forge, sends nothing, starts
//! nothing, notifies nobody and saves nothing; the reads a script or a template makes (the log tail, the thread) are sample text.

use opencode_ui::popup::{Align, Item, Menu, MenuButton as _};
use rundr_automations::preview::Verdict;
use rune::{El, Tx, col, el, icon, row, text};
use rune_kit::{Button, ButtonVariant, ControlSize, Kit};
use rune_theme_opencode::icons as ic;

use super::draft::{Draft, Family};
use super::parts::Reach as _;
use rundr_settings::rows::{card, note, stacked};
use crate::*;

/// The panel as a card of rows.
pub fn panel<H: AutosView>(s: &H, k: &Kit, d: &Draft) -> El {
    let mut rows: Vec<El> = Vec::new();
    let samples = autos_test_samples(s);
    let mut controls = row().w_full().gap(8.0).center_y().flex_wrap();
    if d.family == Family::Event && !samples.is_empty() {
        let at = s.autos().test.sample.min(samples.len() - 1);
        let label = samples[at].0.clone();
        let open = s.menu_open_at("test-sample");
        let pick = row()
            .key("test-sample")
            .role("button")
            .reach()
            .label("Sample event")
            .h(28.0)
            .px(10.0)
            .gap(6.0)
            .center_y().radius(rundr_ui::tokens::radius::CONTROL)
            .fill(k.c.layer_02)
            .hover(k.c.layer_03)
            .expanded(open)
            .child(text(label).font(k.ty.ui).color(k.c.text_base).truncate_fade().max_w(320.0))
            .child(icon(&ic::CHEVRON_DOWN, 14.0).color(k.c.icon_muted))
            .menu_button("test-sample", move |s: &mut H, tx: &mut Tx| {
                let list = autos_test_samples(s);
                let mut menu = Menu::new("Sample event").align(Align::Start).min_width(280.0);
                for (i, (label, _)) in list.iter().enumerate() {
                    menu = menu.item(Item::new(format!("s{i}"), label.clone()).checked(i == s.autos().test.sample));
                }
                s.show_menu(menu, "test-sample", tx, Box::new(move |s: &mut dyn AutosHost, picked: Option<&str>, tx: &mut Tx| {
                    if let Some(i) = picked.and_then(|p| p.strip_prefix('s')).and_then(|n| n.parse::<usize>().ok()) {
                        s.autos_mut().test.sample = i;
                        autos_test(s, tx);
                    }
                }));
            });
        controls = controls.child(pick);
    } else if d.family == Family::Manual {
        controls = controls.child(text("Nothing starts it by itself, and a question it asks (ui.pick, ui.input) is not asked in a test.").font(k.ty.text_xsmall).color(k.c.text_faint));
    } else if d.family != Family::Event {
        controls = controls.child(text("A timer has no event: the text is sent as written.").font(k.ty.text_xsmall).color(k.c.text_faint));
    }
    let run = Button::new("Test").variant(ButtonVariant::Neutral).control_size(ControlSize::Regular).disabled(d.request().is_err()).on_press(|s: &mut H, tx: &mut Tx| autos_test(s, tx)).build(k).key("test-run");
    controls = controls.child(el().grow(1.0)).child(run);
    rows.push(stacked(k, "test-controls", "Try it on a sample", "Runs what a real run would, over an example event; nothing is sent or saved", controls));
    match &s.autos().test.result {
        Some(result) => rows.push(col().w_full().px(16.0).py(12.0).child(outcome(k, result, true))),
        None => rows.push(note("test-none", text("Press Test to see what it would do.").font(k.ty.ui).color(k.c.text_muted))),
    }
    rows.push(note("test-untrusted", text(crate::words::UNTRUSTED).font(k.ty.text_xsmall).color(rundr_ui::tokens::colors(k.dark).dim(rundr_ui::tokens::On::LAYER1)).wrap().grow(1.0).shrink().min_w(0.0).key("test-untrusted-words")));
    card(k, "editor-test", rows)
}

/// A block of the result: a small label over a surface.
fn block(k: &Kit, key: &'static str, label: &str, body: El) -> El {
    col().key(key).w_full().gap(4.0).child(text(label.to_owned()).font(k.ty.small_medium).color(k.c.text_faint)).child(body)
}

fn surface(k: &Kit, key: &'static str, words: &str, ink: rune::Color) -> El {
    col().key(key).w_full().padding(8.0).radius(rundr_ui::tokens::radius::CONTROL).fill(k.c.layer_02).child(text(words.to_owned()).font(k.ty.mono).color(ink).wrap_anywhere().selectable(true).w_full())
}

/// What a test found: the text, where it would go and how, or why nothing would. The Test panel's and "Try it"'s.
/// `typed`: also the whole of it as the one text that is typed.
pub(crate) fn outcome(k: &Kit, r: &rundr_automations::preview::Preview, typed_too: bool) -> El {
    let mut c = col().key("test-result").w_full().gap(12.0);
    match &r.verdict {
        Verdict::Sends { instruction, block: data, typed, to, enter, notice } => {
            let how = if *notice { "A notification is shown and a history entry is written: no agent hears it." } else if *enter { "Send: herdr delivers it when the agent is idle, and the agent acts on it without you." } else { "Hold for me: rundr keeps it until you send, edit or discard it. Nothing is sent before." };
            c = c.child(block(k, "test-where", "Where it would go, and how", col().w_full().gap(2.0).child(text(to.clone()).font(k.ty.ui).color(k.c.text_base).wrap()).child(text(how).font(k.ty.text_xsmall).color(k.c.text_muted).wrap())));
            c = c.child(block(k, "test-instruction", if *notice { "It would show this notification" } else { "The instruction" }, surface(k, "test-instruction-text", instruction, k.c.text_base)));
            if let Some(data) = data {
                // The block that follows the instruction, visibly apart: its own surface with a rule on its left and its label as its first line.
                let (label, body) = data.split_once('\n').map_or((data.as_str(), ""), |(a, b)| (a, b));
                c = c.child(block(
                    k,
                    "test-block",
                    "The event as data, labelled untrusted",
                    row().key("test-block-box").w_full().radius(rundr_ui::tokens::radius::CONTROL).fill(k.c.layer_02).box_shadow(rundr_ui::tokens::elevation::ring_in(k.c.border_muted)).child(el().w(3.0).h_full().fill(rundr_ui::tokens::colors(k.dark).warning).a11y_hidden()).child(
                        col().grow(1.0).shrink().min_w(0.0).padding(8.0).gap(4.0).child(text(label.to_owned()).font(k.ty.mono).color(k.c.text_base).wrap()).child(text(body.trim().to_owned()).font(k.ty.mono).color(k.c.text_muted).wrap_anywhere().selectable(true)),
                    ),
                ));
            }
            if typed_too && !*notice {
                c = c.child(block(k, "test-typed", "What herdr will be asked to send", surface(k, "test-typed-text", typed, k.c.text_base)));
            }
        }
        Verdict::Nothing => c = c.child(text("The script sent nothing for this event: it would be ignored.").font(k.ty.ui).color(k.c.text_base).wrap().key("test-nothing")),
        Verdict::Skipped(why) => c = c.child(text(format!("It would not be sent: {why}")).font(k.ty.ui).color(rundr_ui::tokens::colors(k.dark).warning_text).wrap().key("test-skipped")),
        Verdict::Failed(why) => {
            c = c.child(block(k, "test-failed", "The script failed: a real run would pause the automation after three of these, and never wake an agent", surface(k, "test-failed-text", why, rundr_ui::tokens::colors(k.dark).danger_text)));
        }
        Verdict::Shell(command) => c = c.child(block(k, "test-shell", "It would run this command in the space's folder (a test never runs it)", surface(k, "test-shell-text", command, k.c.text_base))),
    }
    if let Some(state) = &r.state {
        c = c.child(block(k, "test-state", if r.done { "The state it would keep, and it would be done" } else { "The state it would keep" }, surface(k, "test-state-text", &serde_json::to_string_pretty(state).unwrap_or_default(), k.c.text_muted)));
    } else if r.done {
        c = c.child(text("It would be done after this run.").font(k.ty.text_xsmall).color(k.c.text_muted));
    }
    if let Some(logs) = &r.logs {
        c = c.child(block(k, "test-logs", "What it printed", surface(k, "test-logs-text", logs, k.c.text_muted)));
    }
    c.child(text("Nothing was sent.").font(k.ty.small).color(k.c.text_faint).key("test-nothing-sent"))
}
