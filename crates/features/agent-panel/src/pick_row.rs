//! One option of a Pick, drawn one way for a radio mark and for a check mark (`multiple`): the label as body text, the detail muted under it, the mark on the label's line. The whole row is the one
//! pressable thing: it takes the pointer's press and the keyboard, has the hover, and wears the focus ring round itself (not round the mark: the kit's radio and checkbox draw the ring on their mark).

use opencode_ui::focus::FocusExt as _;
use opencode_ui::palette::Pal;
use rundr_ui::tokens::border::Borders as _;
use rundr_ui::tokens::{self, radius, space, ty};
use rune::{El, col, el, icon, row, text};
use rune_theme_opencode::icons as ic;

/// The radio's dot.
const DOT: f32 = 6.0;

/// What a row needs besides how it is pressed.
pub struct Row<'a> {
    pub key: String,
    pub label: &'a str,
    pub detail: Option<&'a str>,
    pub on: bool,
    /// A check mark: the Pick takes several values.
    pub multiple: bool,
    /// The form takes presses; a form that was answered or ended shows its picks and takes none.
    pub live: bool,
}

/// The mark: a 16 pt circle with a dot, or a box with a check, filled with the text ink while on and ringed in `border_strong` while off, as the dialogs' checkbox is.
fn mark(p: &Pal, dark: bool, on: bool, multiple: bool, live: bool) -> El {
    let c = tokens::colors(dark);
    let ink = if live { p.text } else { c.faint };
    let shape = el().key("mark").size(space::ICON, space::ICON).center().ring(c.border_strong).fill(if on { ink } else { rune::Color::TRANSPARENT }).a11y_hidden();
    let shape = if multiple { shape.radius(radius::SMALL) } else { shape.radius(radius::round(space::ICON)) };
    let inside = match (on, multiple) {
        (false, _) => None,
        (true, true) => Some(icon(&ic::CHECK, 14.0).color(p.bg_base)),
        (true, false) => Some(el().size(DOT, DOT).radius(radius::round(DOT)).fill(p.bg_base)),
    };
    // The slot is one line of the label tall, so the mark sits on the label's line however many lines the detail has.
    el().key("slot").size(space::ICON, space::H_SLOT).center_y().a11y_hidden().child(shape.children(inside))
}

/// The row, with its press and its place in a roving list: the caller wraps the rows in `rundr_ui::roving::list`.
pub fn pick_row<H: 'static>(p: &Pal, dark: bool, o: Row<'_>, on_press: impl Fn(&mut H) + 'static) -> El {
    let c = tokens::colors(dark);
    let said = match o.detail {
        Some(d) => format!("{}, {d}", o.label),
        None => o.label.to_owned(),
    };
    let mut words = col().key("words").shrink().min_w(0.0).grow(1.0).a11y_hidden().child(text(o.label.to_owned()).font(ty::UI).color(if o.live { c.text } else { c.muted }).wrap());
    if let Some(d) = o.detail {
        words = words.child(text(d.to_owned()).font(ty::UI_SMALL).color(if o.live { c.muted } else { c.faint }).wrap());
    }
    let r = row()
        .key(o.key)
        .w_full()
        .min_h(space::H_CONTROL)
        .px(space::S3)
        .py(space::S2)
        .gap(space::S4)
        .items_start()
        .radius(radius::CONTROL)
        .role(if o.multiple { "checkbox" } else { "radio" })
        .checked(o.on)
        .label(said)
        .child(mark(p, dark, o.on, o.multiple, o.live))
        .child(words);
    if !o.live {
        return r.disabled(true);
    }
    r.hover(c.hover).focusable(true).focus_selected(o.on && !o.multiple).focus_inset(p).on_press(move |h: &mut H, _tx: &mut rune::Tx| on_press(h))
}
