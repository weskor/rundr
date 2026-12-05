//! The popover in OpenCode's LIST look (the model dialog's `search-list`): a 12 pt surface on `layer1` with the floating elevation, a 6 pt inset round rows of
//! 32, placed under its anchor 4 pt away and closed by a press outside it. Built from `opencode-ui`'s own pieces (`popover::surface`, `place`, `scrim`), as
//! every menu and picker of OpenCode is, so none of the Changes view's popovers draws a surface of its own.

use opencode_ui::palette::Pal;
use opencode_ui::popover::{self, LIST};
use opencode_ui::popup::{Align, PopupHost, Side};
use rune::{El, Tx};

/// `content` as a popover under the element keyed `anchor`, edges together on the side `align` says; `close` runs on a press outside it. The surface is keyed
/// `{key}-surface` and its scrim `{key}-scrim`; `content` keeps whatever key its builder gave it.
#[allow(clippy::too_many_arguments)]
pub fn under<H: PopupHost + 'static>(s: &H, p: &Pal, key: &str, anchor: &str, align: Align, label: &str, content: El, close: fn(&mut H), modal: bool, layer: &mut Vec<El>) {
    // The scrim is not a control a person finds: nothing in the tree names it (the surface holds the label and Escape closes).
    layer.push(popover::scrim(s.knobs(), format!("{key}-scrim"), move |s: &mut H, _tx: &mut Tx| close(s)).a11y_hidden());
    let surface = popover::surface::<H>(p, LIST, format!("{key}-surface"), label).child(content);
    // A popover that has no key of the view's behind it takes Escape and a press outside as a modal does (the focus trap is Rune's).
    let surface = if modal { surface.modal(true, close) } else { surface };
    layer.push(popover::place(s.knobs(), surface, anchor, Side::Bottom, align, 4.0));
}
