//! The scenes of the panel (`agent-…`): the window of one space with two terminals (`t1`, `t2`) at the instant the fixtures are drawn at, an engine of the scene's own that is told what the
//! terminals show ([`rundr_automations::client::Client::pretend_show`]; `agent-live` shows it to the engine for real), and the region beside the terminals with the Agent panel in front. Nothing is said aloud in a
//! scene, and nothing reaches a real engine.

use rundr_kernel::host::SceneHost;
use rundr_kernel::registry::Area;
use rundr_show::{Entry, Snapshot};
use rundr_ui::story::Registry;
use rune::Tx;

use crate::fixtures::{self, entry, snapshot};
use crate::{AgentPanelHost, tick};

/// How the window is arranged around what the terminals show.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Arrange {
    /// The Agent panel alone in the region beside the terminals.
    Alone,
    /// The same, in a region as narrow as the window lets it be.
    Narrow,
    /// The Files pane in front and the Agent panel not in the region: its tab is offered, with its dot.
    Unread,
    /// The same as [`Arrange::Alone`], with the content real: what the terminals show was shown to the scene's own engine, which numbers it and takes the answer
    /// ([`rundr_automations::client::Client::show_in_process`]), where the other scenes only say what is shown.
    Live,
    /// What the terminals showed is gone and the keyboard is in the panel: the region keeps the tab and says that nothing is shown now.
    Empty,
}

/// What a scene arranges of the window beyond the host: the terminals, the engine's snapshot as if the engine had written it, and the region.
pub trait AgentPanelScenes: AgentPanelHost + SceneHost {
    fn scene_agent(&mut self, snapshot: Snapshot, arrange: Arrange);
}

fn put<H: AgentPanelScenes>(s: &mut H, panels: Vec<Entry>, arrange: Arrange) {
    s.scene_agent(snapshot(panels), arrange);
    tick(s, &mut Tx::default());
}

pub fn register<H: AgentPanelScenes>(r: &mut Registry<H>) {
    r.scene("agent-report", report::<H>);
    r.scene("agent-diagram", diagram::<H>);
    r.scene("agent-form", form::<H>);
    r.scene("agent-live", live::<H>);
    r.scene("agent-multiple", multiple::<H>);
    r.scene("agent-buttons", buttons::<H>);
    r.scene("agent-answered", answered::<H>);
    r.scene("agent-ended", ended::<H>);
    r.scene("agent-refused", refused::<H>);
    r.scene("agent-two", two::<H>);
    r.scene("agent-long", long::<H>);
    r.scene("agent-narrow", narrow::<H>);
    r.scene("agent-unread", unread::<H>);
    r.scene("agent-unshowable", unshowable::<H>);
    r.scene("agent-nothing", nothing::<H>);
    r.area(Area { name: "agent-panel", about: "the Agent panel: what an agent shows, and the questions it asks", paths: &["crates/features/agent-panel/", "app/src/hosts/agent_panel.rs", "app/src/scenes/agent_panel.rs"], scenes: &["agent-*"], stories: &[] });
}

/// A report that only reads: Markdown with a heading, a table and a task list.
pub fn report<H: AgentPanelScenes>(s: &mut H) {
    put(s, vec![entry("t1", 1, 4 * fixtures::MIN, fixtures::report())], Arrange::Alone);
}

/// A report with a flowchart drawn in it, and a second diagram that does not read: shown as code under the line that says so.
pub fn diagram<H: AgentPanelScenes>(s: &mut H) {
    put(s, vec![entry("t1", 14, 3 * fixtures::MIN, fixtures::diagram())], Arrange::Alone);
}

/// A form that asks: Markdown, a Pick with details (the second option is picked), an Input with some text typed in it, a primary and a default Button.
pub fn form<H: AgentPanelScenes>(s: &mut H) {
    put(s, vec![entry("t1", 2, 2 * fixtures::MIN, fixtures::form())], Arrange::Alone);
    s.agent_mut().pretend("t1", 2, |f| {
        f.pick("which", "term", false);
        f.typed("note").text = "the flaky ones".to_owned();
    });
}

/// The form, shown to the scene's own engine as an agent in `t1` would show it, with nothing picked or typed: pressing it answers the engine, which the panel then reads.
pub fn live<H: AgentPanelScenes>(s: &mut H) {
    put(s, vec![entry("t1", 0, 2 * fixtures::MIN, fixtures::form())], Arrange::Live);
}

/// A Pick with `multiple` and no Button: the Send button, with two options ticked.
pub fn multiple<H: AgentPanelScenes>(s: &mut H) {
    put(s, vec![entry("t1", 3, fixtures::MIN, fixtures::multiple())], Arrange::Alone);
    s.agent_mut().pretend("t1", 3, |f| {
        f.pick("which", "core", true);
        f.pick("which", "app", true);
    });
}

/// Four Buttons in a Stack (they sit in one row, wrapping), a danger one first, over a field of several lines.
pub fn buttons<H: AgentPanelScenes>(s: &mut H) {
    put(s, vec![entry("t1", 4, 6 * fixtures::MIN, fixtures::buttons())], Arrange::Alone);
}

/// The form after the primary button was pressed: the controls are done, one line says what was sent.
pub fn answered<H: AgentPanelScenes>(s: &mut H) {
    let mut e = entry("t1", 5, 9 * fixtures::MIN, fixtures::form());
    e.answer = Some(fixtures::pressed());
    put(s, vec![e], Arrange::Alone);
}

/// The terminal ended while its form was up, with the choice half made: what it showed stays to be read, its controls done.
pub fn ended<H: AgentPanelScenes>(s: &mut H) {
    let mut e = entry("t1", 6, 25 * fixtures::MIN, fixtures::form());
    e.ended = true;
    put(s, vec![e], Arrange::Alone);
}

/// The engine did not take the answer (what it answered was replaced meanwhile): its words under the controls, which are live again.
pub fn refused<H: AgentPanelScenes>(s: &mut H) {
    put(s, vec![entry("t1", 7, 3 * fixtures::MIN, fixtures::form())], Arrange::Alone);
    s.agent_mut().pretend("t1", 7, |f| {
        f.pick("which", "app", false);
        f.state = crate::machine::State::Refused("what this answers has been replaced by something newer".to_owned());
    });
}

/// Two terminals of the space show something: the switch in the head; the one that changed last is in view.
pub fn two<H: AgentPanelScenes>(s: &mut H) {
    put(s, vec![entry("t1", 8, 12 * fixtures::MIN, fixtures::report()), entry("t2", 9, 2 * fixtures::MIN, fixtures::form())], Arrange::Alone);
}

/// A report long enough to scroll.
pub fn long<H: AgentPanelScenes>(s: &mut H) {
    put(s, vec![entry("t1", 10, 30 * fixtures::MIN, fixtures::long())], Arrange::Alone);
}

/// The region as narrow as the window lets it be.
pub fn narrow<H: AgentPanelScenes>(s: &mut H) {
    put(s, vec![entry("t1", 11, 2 * fixtures::MIN, fixtures::form())], Arrange::Narrow);
}

/// The Files pane is in front; the Agent tab is offered, with its dot, because something was shown that nobody looked at.
pub fn unread<H: AgentPanelScenes>(s: &mut H) {
    put(s, vec![entry("t1", 12, fixtures::MIN, fixtures::form())], Arrange::Unread);
}

/// An entry that does not pass the check (a file written by hand): one line, nothing of it drawn.
pub fn unshowable<H: AgentPanelScenes>(s: &mut H) {
    let bad = serde_json::json!({ "root": "x", "elements": { "x": { "type": "Script", "props": { "src": "alert(1)" } } } });
    put(s, vec![entry("t1", 13, fixtures::MIN, bad)], Arrange::Alone);
}

/// Everything that was shown went while the keyboard is in the panel: the tab stays, the panel says so.
pub fn nothing<H: AgentPanelScenes>(s: &mut H) {
    put(s, Vec::new(), Arrange::Empty);
}
