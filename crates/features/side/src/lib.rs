#![forbid(unsafe_code)]
//! The side region: the Changes view and the Files pane open beside the terminals, as OpenCode's side region opens beside its chat (`features/panels`). A space has one region, with at most one tab of each panel, and it belongs to the space and not to a terminal tab.
//!
//! - [`machine`]: the region as one explicit state machine: closed, open (the keyboard in the terminals or in the panel), maximised (by the person or because the window is too narrow).
//! - [`resize`]: the gesture on the divider between the terminals and the panel (a machine of its own).
//! - [`width`]: how the main area is split: the terminals keep a width, the panel takes the rest; the floors and what the panel wants.
//! - [`hold`]: the resizes of the terminals while the divider is dragged, held to a few a second so the core is not flooded.
//! - [`persist`]: what `ui.json` keeps for a space, and the migration of the Changes and Files *tabs* an older `ui.json` kept.
//! - [`view`]: the region's strip, its card and the divider, over the content the window gives it; the window (`app/src/side`) is the driver, which owns the state and the hooks of each panel.

pub mod hold;
pub mod machine;
pub mod persist;
pub mod resize;
pub mod view;
pub mod width;

pub use machine::{By, Effect, Event, Focus, Owner, State, Tabs, step};
pub use persist::SideUi;

use rune::Tx;

/// What the region's own controls ask of the window: each is a verb the window turns into events of its machine (it knows whether the terminals still fit beside the panel).
pub trait SideHost: 'static {
    /// A panel is asked for (the strip's `+`).
    fn side_show(&mut self, panel: rundr_ui::window::Panel, tx: &mut Tx);
    /// A tab of the strip was pressed.
    fn side_select(&mut self, panel: rundr_ui::window::Panel, tx: &mut Tx);
    /// The cross of a tab.
    fn side_close_tab(&mut self, panel: rundr_ui::window::Panel, tx: &mut Tx);
    /// The close button at the strip's end: the whole region.
    fn side_close(&mut self, tx: &mut Tx);
    /// The maximise button, or a double press on the strip's empty part: maximised or restored, as it is now.
    fn side_maximise(&mut self, tx: &mut Tx);
    /// A press anywhere in the card: the keyboard is the panel's.
    fn side_pressed(&mut self, tx: &mut Tx);
    /// The divider's gesture.
    fn side_drag(&mut self, event: resize::Event, tx: &mut Tx);
    /// The card was laid out `width` points wide.
    fn side_laid(&mut self, width: f32);
}
