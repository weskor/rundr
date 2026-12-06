//! The chip in a pane's header and its two menus: what a press does (open the port, or pick one of several) and what a right press offers (open, copy the address).

use crate::{Port, PortsHost};
use opencode_ui::popup::{Item, Menu};
use rundr_ui::tokens::{self, border::Borders as _, radius, space, ty};
use rune::{El, Tx, row, text};
use rune_kit::Kit;
use rune_theme_opencode::icons as ic;

/// How the chip is drawn in a header with `room` for it: whole ("localhost:5173 +2"), short (":5173 +2") or not at all. `room` of None: the header is not laid out yet, whole.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Form {
    Full,
    Short,
    Hidden,
}

/// The form for `room`, from the width the chip takes whole (`full`) and short (`short`): the title keeps its room first, so the chip shortens, then goes.
pub(crate) fn form(room: Option<f32>, full: f32, short: f32) -> Form {
    match room {
        None => Form::Full,
        Some(room) if full <= room => Form::Full,
        Some(room) if short <= room => Form::Short,
        Some(_) => Form::Hidden,
    }
}

/// What the chip says of `ports` (never empty) in each form: the first port and "+n" for the rest, with its host or without.
fn words(ports: &[Port]) -> (String, String) {
    let rest = |first: String| if ports.len() == 1 { first } else { format!("{first} +{}", ports.len() - 1) };
    (rest(ports[0].address()), rest(format!(":{}", ports[0].port)))
}

fn measure(words: &str) -> f32 {
    rune::text::measure(words, &[], ty::COUNT, None).0 + 2.0 * space::S3
}

/// The chip of the pane `pane` that shows the terminal at `address`, in a header with `room` for it ([`rundr_ui::pane::chip_room`]; None: not laid out yet): its first port and "+n" for the rest, shortened to ":port" where the whole does not fit. None while the terminal listens on nothing shown, or where not even the short one fits.
pub fn chip<H: PortsHost>(s: &H, k: &Kit, pane: &str, address: &str, room: Option<f32>) -> Option<El> {
    let ports = s.ports().shown(address);
    let first = ports.first()?;
    let c = &k.c;
    let edge = tokens::colors(k.dark).border;
    let (full, short) = words(ports);
    let words = match form(room, measure(&full), measure(&short)) {
        Form::Full => full,
        Form::Short => short,
        Form::Hidden => return None,
    };
    // The chip is the pointer's way (not a Tab stop of the header); the keyboard's is the palette's entry, which the tooltip names.
    let others = "The palette has it too: Open the port of this terminal\u{2026}";
    let tip = if ports.len() == 1 { format!("{} ({}): open in the browser\n{others}", first.address(), first.process) } else { format!("{}\n{others}", ports.iter().map(|p| format!("{} ({})", p.address(), p.process)).collect::<Vec<_>>().join("\n")) };
    let (press_pane, press_address, context_pane, context_address) = (pane.to_owned(), address.to_owned(), pane.to_owned(), address.to_owned());
    // 16 pt drawn, 24 to hit (`widgets::hit_box`).
    let drawn = row().px(space::S3).h(space::ICON).radius(radius::MARK).edge(edge).center().child(text(words.clone()).font(ty::COUNT).color(c.text_muted).single_line());
    let chip = rundr_ui::widgets::hit_box(drawn, None, space::ICON, c.hover, c.pressed, radius::MARK)
        .key(anchor(pane))
        .role("button")
        .label(format!("Ports: {words}"))
        .on_press_tx(move |s: &mut H, tx: &mut Tx| press(s, &press_pane, &press_address, tx))
        .on_secondary_press(move |s: &mut H, _at, tx: &mut Tx| context(s, &context_pane, &context_address, tx));
    Some(rundr_ui::widgets::tip(chip, &tip))
}

/// The key of the pane's chip, where its menu opens.
fn anchor(pane: &str) -> String {
    format!("ports-{pane}")
}

/// A press: the only port opens in the browser, several are a menu under the chip ("5173 · vite").
pub(crate) fn press<H: PortsHost>(s: &mut H, pane: &str, address: &str, tx: &mut Tx) {
    let ports = s.ports().shown(address).to_vec();
    match ports.as_slice() {
        [] => {}
        [only] => s.open_url(&only.url()),
        _ => {
            let mut menu = Menu::new("Ports").min_width(260.0);
            for p in &ports {
                menu = menu.item(Item::new(p.port.to_string(), format!("{} \u{b7} {}", if p.host == rundr_core::ports::LOCALHOST { p.port.to_string() } else { p.address() }, p.process)));
            }
            let address = address.to_owned();
            s.show_menu(menu, &anchor(pane), tx, move |s: &mut H, picked: Option<&str>, _tx: &mut Tx| {
                if let Some(p) = picked.and_then(|id| shown(s, &address, id)) {
                    s.open_url(&p.url());
                }
            });
        }
    }
}

/// The port of `address` that a menu row named `id` (its number), if it is still there.
fn shown<H: PortsHost>(s: &H, address: &str, id: &str) -> Option<Port> {
    s.ports().shown(address).iter().find(|p| p.port.to_string() == id).cloned()
}

/// A right press: a menu under the chip, to open each port and copy each address.
pub(crate) fn context<H: PortsHost>(s: &mut H, pane: &str, address: &str, tx: &mut Tx) {
    let ports = s.ports().shown(address).to_vec();
    if ports.is_empty() {
        return;
    }
    let mut menu = Menu::new("Port").min_width(260.0);
    for p in &ports {
        menu = menu.item(Item::new(format!("open:{}", p.port), format!("Open {}", p.address())).icon(&ic::OUTLINE_ARROW_UP_RIGHT));
    }
    menu = menu.separator();
    for p in &ports {
        menu = menu.item(Item::new(format!("copy:{}", p.port), format!("Copy address {}", p.address())).icon(&ic::COPY));
    }
    let address = address.to_owned();
    s.show_menu(menu, &anchor(pane), tx, move |s: &mut H, picked: Option<&str>, tx: &mut Tx| {
        let Some((what, id)) = picked.and_then(|p| p.split_once(':')) else { return };
        let Some(p) = shown(s, &address, id) else { return };
        match what {
            "open" => s.open_url(&p.url()),
            _ => tx.copy(p.address()),
        }
    });
}
