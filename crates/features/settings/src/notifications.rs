//! Settings › Notifications: the two switches over every alert (a sound, a system notification), and under them each kind rundr tells you about with its own
//! switches and a Test button: an agent needs you or finished, and the events of a space's request (checks failed or passed, a comment, a review,
//! conflicts, merged or closed). A kind that has a sound (the two an agent makes) has a switch for it; the requests' kinds are silent. Test sends what the
//! kind sends through the same `alerts::play` and `alerts::notify` as the real alert, so `RUNDR_NO_SOUND` and `RUNDR_NO_NOTIFY` silence it as they do that.

use rundr_settings::rows::{line};
use super::rows::{switch};
use super::{Entry, Section, always};
use rundr_settings::alerts::Kind;
use crate::*;
use rune::{El, row, text};
use rune_kit::{Button, ButtonVariant, ControlSize, Kit, Switch};

pub fn entries<H: PageView>() -> Vec<Entry<H>> {
    vec![
    Entry {
        key: "sounds",
        section: Section::Notifications,
        group: "Alerts",
        title: "Sounds",
        detail: "A sound when an agent needs you or finishes unseen",
        fields: &["sounds"],
        find: "sound audio mute",
        shown: always,
        build: sounds::<H>,
    },
    Entry {
        key: "notifications",
        section: Section::Notifications,
        group: "Alerts",
        title: "Notifications",
        detail: "A system notification for the same, and for what happens to a space's request",
        fields: &["notifications"],
        find: "alert banner system",
        shown: always,
        build: notifications::<H>,
    },
    Entry {
        key: "alert-needs_you",
        section: Section::Notifications,
        group: "What to tell you about",
        title: "Each kind",
        detail: "A notification and a sound for each: agent needs you, agent finished, checks failed or passed, new comment, review, conflicts, merged or closed",
        fields: &["alert_kinds"],
        find: "agent needs input done finished checks failed passed review requested comment conflicts merged closed test notification sound",
        shown: always,
        build: kinds::<H>,
    },
    ]
}

fn sounds<H: PageView>(s: &H, k: &Kit, _layer: &mut Vec<El>) -> Vec<El> {
    vec![switch::<H>(k, "sounds", "Sounds", "A sound when an agent needs you or finishes unseen", s.settings().sounds, |st| st.sounds = !st.sounds)]
}

fn notifications<H: PageView>(s: &H, k: &Kit, _layer: &mut Vec<El>) -> Vec<El> {
    vec![switch::<H>(k, "notifications", "Notifications", "A system notification for the same, and for what happens to a space's request", s.settings().notifications, |st| st.notifications = !st.notifications)]
}

/// A small switch with its word before it.
fn labelled<H: PageView>(k: &Kit, key: String, word: &'static str, on: bool, flip: impl Fn(&mut H) + 'static) -> El {
    let switch = Switch::new(on).label(word).hide_label().on_toggle(flip).build(k).key(key.clone());
    row().key(format!("{key}-group")).gap(8.0).center_y().child(text(word).font(k.ty.small).color(k.c.text_muted)).child(switch)
}

fn kinds<H: PageView>(s: &H, k: &Kit, _layer: &mut Vec<El>) -> Vec<El> {
    Kind::ALL
        .iter()
        .map(|&kind| {
            let id = kind.id();
            let choice = s.settings().alert_choice(id);
            let key: &'static str = match kind {
                Kind::NeedsYou => "alert-needs_you",
                Kind::Finished => "alert-finished",
                Kind::ChecksFailed => "alert-checks_failed",
                Kind::ChecksPassed => "alert-checks_passed",
                Kind::Comment => "alert-comment",
                Kind::Review => "alert-review",
                Kind::Conflicts => "alert-conflicts",
                Kind::Ended => "alert-ended",
                Kind::AutomationTyped => "alert-automation_typed",
                Kind::AutomationNotice => "alert-automation_notice",
                Kind::AutomationPaused => "alert-automation_paused",
            };
            let notify = labelled(k, format!("{key}-notify"), "Notification", choice.notify, move |s: &mut H| {
                let entry = s.settings_mut().alert_kinds.entry(id.to_owned()).or_default();
                entry.notify = !entry.notify;
                s.settings_changed();
            });
            let mut control = row().key(format!("{key}-controls")).gap(14.0).center_y().child(notify);
            if kind.sound().is_some() {
                control = control.child(labelled(k, format!("{key}-sound"), "Sound", choice.sound, move |s: &mut H| {
                    let entry = s.settings_mut().alert_kinds.entry(id.to_owned()).or_default();
                    entry.sound = !entry.sound;
                    s.settings_changed();
                }));
            }
            let test = Button::new("Test")
                .variant(ButtonVariant::Neutral)
                .control_size(ControlSize::Small)
                .on_press(move |s: &mut H| s.alert_test(kind))
                .build(k)
                .key(format!("{key}-test"));
            line(k, key, kind.title(), kind.detail(), control.child(rundr_ui::widgets::tip(test, "Send this notification now, even if it is off")))
        })
        .collect()
}
