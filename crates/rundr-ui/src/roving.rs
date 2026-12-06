//! The roving group: a list, a row of controls, a set of tabs or a grid that is **one Tab stop** (`docs/design-system.md`, "Keyboard: regions, Tab and roving groups").
//!
//! A caller builds its members as it always did (each focusable, the selected one `focus_selected(true)`) and wraps them: `roving::list(col().children(rows), "Spaces")`. Tab then enters the group once, on the
//! selected member, else the one the keyboard was last on; the arrows move inside it (↑ and ↓ in a list, all four in a row, tabs or grid), Home and End go to its ends, a list stops at its ends and the others wrap;
//! Space and Enter act on the member as they do on any control, and Tab leaves the group. The rest is Rune's (`El::focus_group`): the group's role is what decides which arrows move it.
//! A control nested inside a member is not a member of the group.
//!
//! The wrapper takes the element it is given, so it adds nothing to the layout. It gives the group its role and its name (a screen reader says "Spaces, list"): the name is the group's label.
//! A group never draws a ring of its own: its members draw theirs (`focus_inset` on a row, the control's own on a button).

use rune::El;

/// A group whose role is already right (the kit's tab strip, a header the pane draws): only the arrows and the one Tab stop are added.
pub fn around(e: El) -> El {
    e.focus_group()
}

/// A list of rows (the sidebar's spaces and agents and its footer, a page's list, a checks list, a tree's rows): ↑ and ↓, stopping at the ends.
pub fn list(e: El, label: &str) -> El {
    e.role("list").label(label.to_owned()).focus_group()
}

/// A row of controls (a titlebar's buttons, a pane header's actions, a bar of tools, a segmented control): ← and → (and ↑ ↓), round the ends.
pub fn toolbar(e: El, label: &str) -> El {
    e.role("toolbar").label(label.to_owned()).focus_group()
}

/// Tabs (the titlebar's tabs, a panel's strip, Files' tabs): ← and →, the selected tab is the stop.
pub fn tabs(e: El, label: &str) -> El {
    e.role("tablist").label(label.to_owned()).focus_group()
}

/// A grid of cards (the themes): the arrows move through it in reading order.
pub fn grid(e: El, label: &str) -> El {
    e.role("grid").label(label.to_owned()).focus_group()
}
