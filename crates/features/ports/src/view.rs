//! The chip in a pane's header and its two menus: what a press does (open the port, or pick one of several) and what a right press offers (open, copy the address).

use crate::{Port, PortsHost};
use opencode_ui::popup::{Item, Menu};
use rundr_ui::tokens::{radius, space, ty};
use rune::{El, Tx, row, text};
use rune_kit::Kit;
use rune_theme_opencode::icons as ic;

/// The chip of the pane `pane` that shows the terminal at `address`: its first port and "+n" for the rest. None while the terminal listens on nothing shown.
pub fn chip<H: PortsHost>(s: &H, k: &Kit, pane: &str, address: &str) -> Option<El> {
    let ports = s.ports().shown(address);
    let first = ports.first()?;
    let c = &k.c;
    let words = match ports.len() {
        1 => first.address(),
        n => format!("{} +{}", first.address(), n - 1),
    };
    let tip = if ports.len() == 1 { format!("{} ({}): open in the browser", first.address(), first.process) } else { ports.iter().map(|p| format!("{} ({})", p.address(), p.process)).collect::<Vec<_>>().join("\n") };
    let (press_pane, press_address, context_pane, context_address) = (pane.to_owned(), address.to_owned(), pane.to_owned(), address.to_owned());
    let chip = row()
        .key(anchor(pane))
        .role("button")
        .focusable(true)
        .preserve_focus_on_press(false)
        .label(format!("Ports: {words}"))
        .px(space::S3)
        .h(space::ICON)
        .radius(radius::CONTROL)
        .center()
        .hover(c.hover)
        .child(text(words).font(ty::UI).color(c.text_muted).single_line())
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
