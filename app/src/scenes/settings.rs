//! Scenes of the Settings page: one per section, over a space with two terminals (the page covers them; the sidebar is its rail).

use super::two_panes;
use rundr_feature_settings::Section;
use crate::state::Rundr;

/// Settings open at `section`.
fn at(s: &mut Rundr, section: Section) {
    two_panes(s);
    s.page.open = true;
    s.page.section = section;
}

pub fn appearance(s: &mut Rundr) {
    at(s, Section::Appearance);
}

pub fn terminal(s: &mut Rundr) {
    at(s, Section::Terminal);
}

/// Terminal › Agents, found by its search: one skills folder written for two agents, one not yet written.
pub fn agents(s: &mut Rundr) {
    at(s, Section::Terminal);
    s.page.search = rune::TextEdit::new("skills");
    s.settings.agent_skills = rundr_settings::AgentSkills::Installed;
    s.toolbox.skills.standing = Some(rundr_skills::wire::example());
}

pub fn changes(s: &mut Rundr) {
    at(s, Section::Changes);
}

pub fn requests(s: &mut Rundr) {
    at(s, Section::Requests);
}

/// The Walkthrough section with what omp and claude offer as a fixed list (no CLI is asked) and instructions typed in.
pub fn walkthrough(s: &mut Rundr) {
    at(s, Section::Walkthrough);
    s.page.app.offer = crate::settings_page::models::fixture();
    s.settings.pick_omp("anthropic/claude-sonnet-5-5");
    s.settings.explain_instructions = "Start with the behaviour changes, and keep each narration short.".into();
    s.page.sync_edits(&s.settings.clone());
    s.page.app.sync_edits(&s.settings.clone());
}

pub fn notifications(s: &mut Rundr) {
    at(s, Section::Notifications);
}

/// Settings › Updates, as it stands in `state`.
pub fn updates(s: &mut Rundr, state: &str) {
    at(s, Section::Updates);
    rundr_feature_updates::scenes::settings(s, state);
}

pub fn shortcuts(s: &mut Rundr) {
    at(s, Section::Shortcuts);
}

/// "Reset all" was pressed: the page asks before every key goes back to its shipped one.
pub fn shortcuts_reset(s: &mut Rundr) {
    at(s, Section::Shortcuts);
    s.page.shortcuts.recorder = rundr_settings::recorder::State::Asking;
}

pub fn machines(s: &mut Rundr) {
    at(s, Section::Machines);
}
