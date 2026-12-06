//! The one checkbox the window draws on a dialog or a card (`docs/design-system.md`, "Rules"): a 16 pt box with a ring of its own (`border_strong`: the kit's unchecked box has an edge that
//! does not show on a dialog's fill) that is filled with the text ink and carries a check in the ground's ink once it is on, and its words, one control in a 24 pt row (more where the words wrap).
//! It is a Tab stop and Space presses it (a form is completed with the keyboard); so is the pointer's press, which takes the keyboard to it, except for a checkbox beside a list with keys of its own
//! (`keeps_keys`: "Always use this agent" under the agents' list leaves Up, Down and Enter with the list). The caller gives it its press (`.on_press`, `.on_press_tx`), as the kit's `Checkbox` has `on_toggle`.

use crate::tokens::border::Borders as _;
use crate::tokens::{radius, space, ty};
use opencode_ui::palette::Pal;
use rune::{Color, El, el, icon, row, text};
use rune_theme_opencode::icons as ic;

/// The checkbox keyed `key`, with `label` after the box, ticked when `on`. `keeps_keys`: pressing it leaves the keyboard where it was (in the list beside it, whose Enter picks the highlighted row); it is a Tab stop
/// either way.
pub fn checkbox(p: &Pal, key: &str, label: &str, on: bool, keeps_keys: bool) -> El {
    let tick = el()
        .key("box")
        .size(space::ICON, space::ICON)
        .radius(radius::SMALL)
        .center()
        .ring(p.q.border_strong)
        .fill(if on { p.text } else { Color::TRANSPARENT })
        .a11y_hidden()
        .children(on.then(|| icon(&ic::CHECK, 14.0).color(p.bg_base)));
    // The ring is the inset one: a checkbox sits in rows and scrollers that clip a ring drawn outside it to two lines.
    use opencode_ui::focus::FocusExt as _;
    row().key(key.to_owned()).min_h(space::HIT).gap(space::S4).center_y().radius(radius::SMALL).role("checkbox").checked(on).label(label.to_owned()).hover(p.hover).child(tick).child(text(label.to_owned()).font(ty::UI).color(p.text).wrap().shrink().min_w(0.0).a11y_hidden()).focusable(true).preserve_focus_on_press(keeps_keys).focus_inset(p)
}
