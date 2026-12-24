//! The sign before a row's second line ([`crate::rows::Row::under`]): what the line is about, told by its shape, and how it stands, told by its ink.
//!
//! | Sign | Shape | Moves |
//! |---|---|---|
//! | a draft | a dashed ring | no |
//! | a request in review | a ring with a full centre | no |
//! | a request whose checks run | a ring, half full | the half breathes |
//! | an approved one | a disc with a check | no |
//! | one that needs work | a disc with a cross | no |
//! | what an automation did | a bolt | no |
//! | an automation whose agent works | a bolt in the stronger ink | it breathes |
//!
//! All are 12 pt in the lead's 16. None turns, and none moves while the row's own mark does: turning is an agent's ([`crate::agent_mark`]).

use crate::rows::Standing;
use crate::tokens::{self, space};
use rune::{El, Icon, el, icon};
use rune_kit::Kit;

/// What an automation's line says of its last run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Auto {
    Ran,
    Failed,
    /// Its message is in, and the agent it went to works.
    Working,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sign {
    Request { standing: Standing, draft: bool, checking: bool },
    Automation(Auto),
}

/// A lightning bolt.
pub static BOLT: Icon = Icon { name: "rundr-bolt", view: 16.0, body: r#"<path d="M9 2.5L4 9H7.5L7 13.5L12 7H8.5Z" fill="currentColor" stroke="currentColor" stroke-width="0.75" stroke-linejoin="round"/>"# };
/// Eight dashes round a ring.
static DRAFT: Icon = Icon { name: "rundr-sign-draft", view: 16.0, body: r#"<path d="M6.79 2.76A5.375 5.375 0 0 1 9.21 2.76M10.84 3.44A5.375 5.375 0 0 1 12.56 5.16M13.24 6.79A5.375 5.375 0 0 1 13.24 9.21M12.56 10.84A5.375 5.375 0 0 1 10.84 12.56M9.21 13.24A5.375 5.375 0 0 1 6.79 13.24M5.16 12.56A5.375 5.375 0 0 1 3.44 10.84M2.76 9.21A5.375 5.375 0 0 1 2.76 6.79M3.44 5.16A5.375 5.375 0 0 1 5.16 3.44" stroke="currentColor" stroke-width="1.25" fill="none"/>"# };
/// A ring with a full centre: it is out, and waits.
static OPEN: Icon = Icon { name: "rundr-sign-open", view: 16.0, body: r#"<circle cx="8" cy="8" r="5.375" stroke="currentColor" stroke-width="1.25" fill="none"/><circle cx="8" cy="8" r="2" fill="currentColor"/>"# };
/// The ring of a sign that fills.
static RING: Icon = Icon { name: "rundr-sign-ring", view: 16.0, body: r#"<circle cx="8" cy="8" r="5.375" stroke="currentColor" stroke-width="1.25" fill="none"/>"# };
/// Half of what is in that ring.
static HALF: Icon = Icon { name: "rundr-sign-half", view: 16.0, body: r#"<path d="M8 4.5A3.5 3.5 0 0 1 8 11.5Z" fill="currentColor"/>"# };
/// A disc with a check cut out of it.
static DONE: Icon = Icon { name: "rundr-sign-done", view: 16.0, body: r#"<path fill-rule="evenodd" d="M14 8A6 6 0 1 1 2 8A6 6 0 1 1 14 8ZM4.76 8.52L7.23 10.99L11.26 6.48L10.14 5.48L7.17 8.81L5.82 7.46Z" fill="currentColor"/>"# };
/// A disc with a cross cut out of it.
static BLOCKED: Icon = Icon { name: "rundr-sign-blocked", view: 16.0, body: r#"<path fill-rule="evenodd" d="M14 8A6 6 0 1 1 2 8A6 6 0 1 1 14 8ZM9.52 5.42L10.58 6.48L9.06 8.00L10.58 9.52L9.52 10.58L8.00 9.06L6.48 10.58L5.42 9.52L6.94 8.00L5.42 6.48L6.48 5.42L8.00 6.94Z" fill="currentColor"/>"# };

impl Sign {
    /// The key's suffix: one sign gives way to another when it changes.
    const fn word(self) -> &'static str {
        match self {
            Sign::Request { draft: true, .. } => "draft",
            Sign::Request { checking: true, .. } => "checking",
            Sign::Request { standing: Standing::Blocked, .. } => "blocked",
            Sign::Request { standing: Standing::Done, .. } => "done",
            Sign::Request { standing: Standing::Open, .. } => "open",
            Sign::Automation(Auto::Ran) => "ran",
            Sign::Automation(Auto::Failed) => "auto-failed",
            Sign::Automation(Auto::Working) => "auto-working",
        }
    }

    /// The sign, in a box as wide as a row's lead. `still`: the row's end already turns (an agent works), and a row has one thing that moves.
    pub(crate) fn draw(self, k: &Kit, still: bool) -> El {
        let c = tokens::colors(k.dark);
        let sign = |glyph: &'static Icon, ink| icon(glyph, space::ICON).color(ink);
        let alive = |e: El| if still || crate::stale::is() { e } else { crate::motion::breathing(e) };
        let shape = match self {
            Sign::Request { standing, draft: true, .. } => sign(&DRAFT, standing.ink(c)),
            Sign::Request { checking: true, .. } => el().size(space::ICON, space::ICON).child(sign(&RING, c.icon_muted).absolute(0.0, 0.0)).child(alive(sign(&HALF, c.icon_muted).absolute(0.0, 0.0))),
            Sign::Request { standing: Standing::Open, .. } => sign(&OPEN, c.icon_muted),
            Sign::Request { standing: Standing::Done, .. } => sign(&DONE, c.success),
            Sign::Request { standing: Standing::Blocked, .. } => sign(&BLOCKED, c.danger),
            Sign::Automation(Auto::Ran) => sign(&BOLT, c.icon_muted),
            Sign::Automation(Auto::Failed) => sign(&BOLT, c.danger),
            Sign::Automation(Auto::Working) => alive(sign(&BOLT, c.icon)),
        };
        el().key(format!("sign-{}", self.word())).size(space::ICON, space::ICON).center().a11y_hidden().child(shape)
    }
}
