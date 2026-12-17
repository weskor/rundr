//! The UI foundation: what every feature of rundr draws with and none of them owns (layer `ui` of `docs/architecture.md`, under `crates/features/*` and `app/`).
//!
//! - [`theme`]: the colour themes' tokens (`pal`, `kit`, the accent, the status colours, the space tiles) for the theme in force on the thread.
//! - [`tokens`]: every value a design chose, named as OpenCode names it: colours, borders, elevation, radii, spacing, type and motion; no view writes one of its own.
//! - [`fonts`]: which cut of a bundled font a weight asks for (OpenMono's Regular below 600, Bold from 600).
//! - [`view_bar`]: the mode switch of the Changes view's one bar, in its three forms.
//! - [`card`]: the raised card on the deep ground every surface of the window is, and the header rule under its bar.
//! - [`scrolls`]: the scroller (gutter, pill, cue) every scrolling surface is built with.
//! - [`progress_row`]: the one row a fraction is shown with.
//! - [`widgets`]: keycaps, elevation, the modal, centring, tooltips and the busy ring.
//! - [`motion`]: the window's motion policy: instant unless a place is listed (`animated`, `animate`, a `Reason`), keys instant, Reduce motion resolved once.
//! - [`buttons`]: the 28 pt text, ghost and icon buttons of the bars and dialogs.
//! - [`dialog`]: the dialog presets (`Spec`, `layer`, `cancel`, `primary`) and the keys of a dialog's body, generic over the window's state ([`dialog::DialogHost`]).
//! - [`fuzzy`]: the match every list filtered by typing ranks with.
//! - [`roving`]: the group that is one Tab stop with arrows inside (a list, a row of controls, tabs, a grid); [`region`]: the element of a region of the window (`focus.next_region`).
//! - [`rows`]: the one 28 pt row of every sidebar list (a lead, a name that fades, one trailing mark) and its section heads.
//! - [`tab_preview`] and [`preview`]: the machine that decides when a tab's hover card shows, and the card.
//! - [`agent_mark`]: an agent's state, one mark for every surface (`agent_mark`, `AgentState`, `MarkSize`).
//! - [`problem`]: a thing that could not happen (`Failed`) and a thing that is still happening (`Waiting`), placed where the empty card is.
//! - [`page`]: a page's header (`Header`) and its list beside its detail (`split`); [`command`]: a command to run, with its copy button; [`when`]: the one way a time is written.
//! - [`stories`]: the playground's stories of the pieces above and of the small status marks.
//! - [`empty`]: the composed card of an empty window or tab, its launcher rows, and the empty pane's note.
//! - [`skeleton`]: the placeholder rows of a list that is loading.
//! - [`kitdiff`]: what every view drawn by the kit's diff view shares: the switch (`RUNDR_DIFF=kit`), the look, the syntax colour from a worker and the marks on a line.
//! - [`window`]: what a feature asks the window to start or keep (`Commands`, `Effects`).
//! - [`post`]: the way back to the window's thread from a thread of a feature's own (`Post`, `Then`, `Work`).
//! - [`story`]: what a feature needs to list one of the playground's stories (`Story`, `Ctx`) and the `Registry` that carries them.
//! - [`pane`]: a pane card's chrome: the 24 pt header (title, mark, hover-revealed actions) and the seam between two cards (a resize cursor and, while it is dragged, a line).
//!
//! Nothing here reads the window's state, the settings or the terminal; a feature crate depends on this one and on no other feature.

#![forbid(unsafe_code)]

pub mod agent_mark;
pub mod buttons;
pub mod caveat;
pub mod command;
pub mod control_stories;
pub mod card;
pub mod checkbox;
pub mod switch;
pub mod dialog;
pub mod empty;
pub mod fonts;
#[cfg(feature = "dev")]
pub mod frame_times;
pub mod fuzzy;
pub mod icons;
pub mod kitdiff;
pub mod layout;
pub mod list;
pub mod loading;
pub mod menu;
pub mod mermaid;
pub mod mermaid_view;
pub mod motion;
#[cfg(test)]
mod mermaid_tests;
pub mod page;
pub mod pane;
pub mod pane_lit;
pub mod post;
pub mod preview;
pub mod problem;
pub mod progress_row;
pub mod palette_about;
pub mod palette_list;
pub mod quick_open;
pub mod region;
pub mod richview;
pub mod ring;
pub mod roving;
pub mod rows;
pub mod scrolls;
pub mod send_line;
pub mod skeleton;
pub mod stale;
pub mod stories;
pub mod story;
pub mod tab_preview;
pub mod tab_width;
pub mod theme;
pub mod theme_menu;
pub mod tokens;
pub mod view_bar;
pub mod when;
pub mod widgets;
pub mod window;

#[cfg(test)]
mod loading_tests;
#[cfg(test)]
mod tab_preview_tests;
