//! What a command to the engine looks like while it waits and after it failed ([`crate::calls`]): the control that sent it is disabled and, once the loading delay has passed, shows the one busy glyph;
//! a refusal, or no answer in two seconds, is an inline error on the row it was for (or on the page, for a command that is not one row's) with "Try again" and "Dismiss".

use opencode_ui::palette::Pal;
use rune::{El, row};
use rune_kit::{Button, ButtonVariant, ControlSize, Kit};

use super::calls::keys;
use super::parts::{Tone, banner};
use crate::*;

/// Whether the command of `key` waits for the engine's answer.
pub fn busy(s: &dyn AutosHost, key: &str) -> bool {
    s.autos().calls.is_pending(key)
}

/// A control's busy glyph, beside it, once the work has lasted the loading delay (`rundr_ui::loading`); nothing before, so a quick answer shows nothing but the control's own pressed state.
pub fn glyph(k: &Kit, key: &str, working: bool) -> Option<El> {
    rundr_ui::loading::gate(&format!("autos-call-{key}"), working).then(|| rundr_ui::widgets::spinner(k, 14.0))
}

/// What the command of `key` was, for the title of its failure.
fn what(s: &dyn AutosHost, key: &str) -> String {
    let (kind, _) = key.split_once(':').unwrap_or((key, ""));
    let name = keys::automation_of(key).and_then(|id| s.engine().and_then(|e| e.definition_of(id)).map(|d| d.name.clone()));
    let of = |verb: &str| match &name {
        Some(name) => format!("{verb} \u{201c}{name}\u{201d}"),
        None => verb.to_owned(),
    };
    match kind {
        "save" => "Could not save the automation".to_owned(),
        "save-override" | "override" => of("Could not change this workspace\u{2019}s version of"),
        "approve" => of("Saved, but the command was not approved:"),
        "pause" => of("Could not pause"),
        "resume" => of("Could not resume"),
        "delete" => of("Could not delete"),
        "duplicate" => of("Could not duplicate"),
        "run" => of("Could not run"),
        "skip" => of("Could not skip the message of"),
        "deliver" => "Could not ask for the message now".to_owned(),
        "forget" => "Could not forget the workspace\u{2019}s automations".to_owned(),
        "settings" => "Could not change the settings of automations".to_owned(),
        "defaults" => "Could not add the shipped automations".to_owned(),
        "migrate" => "Could not carry over \u{201c}Tell the agent\u{201d}".to_owned(),
        _ => "The automation engine did not take it".to_owned(),
    }
}

/// One failure as the page's banner: what it was, why, and "Try again" (the same command again) and "Dismiss".
fn one<H: AutosView>(s: &H, p: &Pal, k: &Kit, key: &str, why: &str) -> El {
    let (again, dismiss) = (key.to_owned(), key.to_owned());
    let try_again = Button::new("Try again").variant(ButtonVariant::Neutral).control_size(ControlSize::Regular).on_press(move |s: &mut H| autos_retry(s, &again)).build(k).key(format!("autos-call-again-{key}"));
    let close = Button::new("Dismiss").variant(ButtonVariant::Neutral).control_size(ControlSize::Regular).on_press(move |s: &mut H| autos_dismiss(s, &dismiss)).build(k).key(format!("autos-call-dismiss-{key}"));
    banner(p, "autos-call-failed", Tone::Danger, &what(s, key), why, vec![try_again, close])
}

/// The failures of the commands that are one automation's (`automation` = its id): shown in its inspector, under its header.
pub fn of_row<H: AutosView>(s: &H, p: &Pal, k: &Kit, automation: &str) -> Vec<El> {
    s.autos().calls.failures().filter(|(key, _)| keys::automation_of(key) == Some(automation)).map(|(key, why)| one(s, p, k, key, why)).collect()
}

/// The failures of the commands whose keys are `wanted`, as banners: where another page shows what it asked (the Settings page's rows).
pub fn of_keys<H: AutosView>(s: &H, p: &Pal, k: &Kit, wanted: &[String]) -> Vec<El> {
    s.autos().calls.failures().filter(|(key, _)| wanted.iter().any(|w| w == key)).map(|(key, why)| one(s, p, k, key, why)).collect()
}

/// The failures that are not one automation's, and that the page is where they belong (the form's save, the settings, the shipped automations, a workspace): shown under the engine's line.
pub fn of_page<H: AutosView>(s: &H, p: &Pal, k: &Kit) -> Vec<El> {
    s.autos().calls.failures().filter(|(key, _)| keys::automation_of(key).is_none() && keys::is_page(key)).map(|(key, why)| row().w_full().px(16.0).py(6.0).child(one(s, p, k, key, why))).collect()
}
