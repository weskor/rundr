//! What a command to the engine looks like while it waits and after it failed ([`crate::calls`]): the control that sent it is disabled and, once the loading delay has passed, shows the one busy glyph;
//! a refusal, or no answer in two seconds, is an inline error on the row it was for (or on the page, for a command that is not one row's) with "Try again" and "Dismiss".

use rune::El;
use rune_kit::{Button, ButtonVariant, ControlSize, Kit};

use super::calls::keys;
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
        "save" => "Couldn't save the automation".to_owned(),
        "save-override" | "override" => of("Couldn't change this space\u{2019}s version of"),
        "approve" => of("Saved, but the command was not approved:"),
        "pause" => of("Couldn't pause"),
        "resume" => of("Couldn't resume"),
        "delete" => of("Couldn't delete"),
        "duplicate" => of("Couldn't duplicate"),
        "run" => of("Couldn't run"),
        "skip" => of("Couldn't skip the message of"),
        "deliver" => "Couldn't ask for the message now".to_owned(),
        "forget" => "Couldn't forget the space\u{2019}s automations".to_owned(),
        "settings" => "Couldn't change the settings of automations".to_owned(),
        "defaults" => "Couldn't add the shipped automations".to_owned(),
        "migrate" => "Couldn't carry over \u{201c}Tell the agent\u{201d}".to_owned(),
        _ => "The automation engine did not take it".to_owned(),
    }
}

/// One failure as the page's banner: what it was, why, and "Try again" (the same command again) and "Dismiss".
fn one<H: AutosView>(s: &H, k: &Kit, key: &str, why: &str) -> El {
    let (again, dismiss) = (key.to_owned(), key.to_owned());
    let try_again = Button::new("Try again").variant(ButtonVariant::Neutral).control_size(ControlSize::Regular).on_press(move |s: &mut H| autos_retry(s, &again)).build(k).key(format!("autos-call-again-{key}"));
    let close = Button::new("Dismiss").variant(ButtonVariant::Neutral).control_size(ControlSize::Regular).on_press(move |s: &mut H| autos_dismiss(s, &dismiss)).build(k).key(format!("autos-call-dismiss-{key}"));
    rundr_ui::page::banner(k, "autos-call-failed", rundr_ui::page::Tone::Failed, &what(s, key), why, vec![try_again, close])
}

/// The failures of the commands that are one automation's (`automation` = its id): shown in its inspector, under its header.
pub fn of_row<H: AutosView>(s: &H, k: &Kit, automation: &str) -> Vec<El> {
    s.autos().calls.failures().filter(|(key, _)| keys::automation_of(key) == Some(automation)).map(|(key, why)| one(s, k, key, why)).collect()
}

/// The failures of the commands whose keys are `wanted`, as banners: where another page shows what it asked (the Settings page's rows).
pub fn of_keys<H: AutosView>(s: &H, k: &Kit, wanted: &[String]) -> Vec<El> {
    s.autos().calls.failures().filter(|(key, _)| wanted.iter().any(|w| w == key)).map(|(key, why)| one(s, k, key, why)).collect()
}

/// The failures that are not one automation's, and that the page is where they belong (the form's save, the settings, the shipped automations, a workspace): shown under the engine's line.
pub fn of_page<H: AutosView>(s: &H, k: &Kit) -> Vec<El> {
    s.autos().calls.failures().filter(|(key, _)| keys::automation_of(key).is_none() && keys::is_page(key)).map(|(key, why)| rundr_ui::page::banner_row(one(s, k, key, why))).collect()
}
