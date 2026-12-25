//! Keeping the engine running when the window closes: the setting ("Keep automations running when rundr is closed", on by default), the one-time notice that says so
//! ([`rundr_feature_automations_ui::notice`], OpenCode's background notice), and what quitting does with the engine when the setting is off (the window that started it stops it).

use rundr_automations::engine::live::EngineState;
use rundr_feature_automations_ui::notice::{self, Effect, Event, Facts};
use serde_json::json;

use crate::state::{Overlay, Rundr};

impl Rundr {
    /// What the notice weighs: the setting, whether an engine runs, whether any automation is active.
    fn keep_facts(&self) -> Facts {
        let Some(a) = self.automations.as_ref() else { return Facts { keep: self.settings.keep_automations, engine: false, active: false } };
        Facts { keep: self.settings.keep_automations, engine: matches!(a.client.engine(), EngineState::Running { .. }), active: a.any_active() }
    }

    fn keep_effects(&mut self, effects: Vec<Effect>) -> bool {
        let mut quit = true;
        for effect in effects {
            match effect {
                Effect::Show { holds_quit } => {
                    self.keep_show(holds_quit);
                    quit &= !holds_quit;
                }
                Effect::Persist => self.save_ui(),
                Effect::Quit => {}
            }
        }
        quit
    }

    pub(crate) fn keep_show(&mut self, holds_quit: bool) {
        let setting = "Settings \u{203a} Automations \u{203a} Keep automations running when rundr is closed";
        let (title, detail, action, command, args) = if holds_quit {
            (
                "Automations keep running when rundr is closed".to_owned(),
                format!("The automation engine runs in the terminal service, apart from this window, so your automations keep watching your agents and sending to them after you quit. Turn it off in {setting}: quitting then stops it."),
                "Quit",
                "app.quit",
                json!({ "notice": "answered" }),
            )
        } else {
            (
                "Automations kept running while rundr was closed".to_owned(),
                format!("The automation engine runs in the terminal service, apart from this window, so your automations keep watching your agents and sending to them while rundr is closed. Turn it off in {setting}: quitting then stops it."),
                "Open settings",
                "app.settings",
                json!({ "section": "automations" }),
            )
        };
        self.open_overlay(Overlay::Confirm { title, detail, action: action.into(), command: command.into(), args });
    }

    /// The Quit command: whether the quit goes on now. With the notice due it is held, and its dialog's "Quit" asks again (`answered`).
    pub fn keep_quit(&mut self, answered: bool) -> bool {
        let event = if answered { Event::Answered } else { Event::Quit(self.keep_facts()) };
        let effects = notice::step(&mut self.ui.keep_notice, event);
        self.keep_effects(effects)
    }

    /// The window opened with an engine running: a notice owed by a close that could not hold it is shown now.
    pub fn keep_launch(&mut self) {
        let facts = self.keep_facts();
        let effects = notice::step(&mut self.ui.keep_notice, Event::Launch(facts));
        self.keep_effects(effects);
    }

    /// The window is going (any way): a close the notice could not hold owes it to the next launch, and with the setting off the engine this window started stops with it: the notice to the engine is the
    /// goodbye's (`rundr_shell::goodbye`), sent after the window has closed and waited for at most its cap; the engine has the stop in hand once it is sent, and ends on its own time.
    pub fn keep_closing(&mut self, bye: &mut rundr_shell::goodbye::Goodbye) {
        let facts = self.keep_facts();
        let effects = notice::step(&mut self.ui.keep_notice, Event::Closed(facts));
        self.keep_effects(effects);
        if !facts.keep && facts.engine && !crate::scenes::requested() {
            let home = rundr_settings::home_dir();
            bye.add("engine", move || {
                let _ = rundr_service::ensure::stop(&home, false, rundr_shell::goodbye::CAP);
            });
        }
    }
}
