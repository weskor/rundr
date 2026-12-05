//! Settings › Machines: this computer and every machine the core knows, with whether it is connected, and the way to add one (the Add machine dialog).

use rundr_settings::rows::{ROW_MIN, words};
use super::{Entry, Section, always};
use crate::*;
use rune::{El, Tx, el, row, text};
use rune_kit::{Button, ButtonVariant, Kit};
use serde_json::Value;

pub fn entries<H: PageView>() -> Vec<Entry<H>> {
    vec![
    Entry {
        key: "machine-row-0",
        section: Section::Machines,
        group: "Your machines",
        title: "Machines",
        detail: "This computer and the machines you reach over ssh, and whether each is connected",
        fields: &[],
        find: "ssh remote host computer connected",
        shown: always,
        build: list::<H>,
    },
    Entry {
        key: "machines-add-row",
        section: Section::Machines,
        group: "Your machines",
        title: "Add a machine",
        detail: "Reach a VPS, a Mac mini or a box at home over ssh; its agents keep running",
        fields: &[],
        find: "ssh remote host add vps",
        shown: always,
        build: add::<H>,
    },
    ]
}

/// One machine of the list: its name (None: this computer), the core's word for its state, the words under its name, and whether it is connected.
pub struct Machine {
    pub name: Option<String>,
    pub state: String,
    pub detail: String,
    pub connected: bool,
}

fn list<H: PageView>(s: &H, k: &Kit, _layer: &mut Vec<El>) -> Vec<El> {
    let c = &k.c;
    let hues = rundr_ui::tokens::colors(k.dark);
    s.machines()
        .into_iter()
        .enumerate()
        .map(|(i, m)| {
            let title = m.name.clone().unwrap_or_else(|| "This computer".into());
            // The state is one word with its dot at the row's end, as in the Machines dialog; the words under the name say what is true besides.
            let state = rundr_core::machine_state::Reach::of(&m.state).word();
            let ink = hues.dim(rundr_ui::tokens::On::LAYER1);
            row()
                .key(format!("machine-row-{i}"))
                .w_full()
                .min_h(ROW_MIN)
                .px(16.0)
                .py(10.0)
                .gap(12.0)
                .center_y()
                .child(words(k, format!("machine-row-{i}-words"), &title, &m.detail).grow(1.0))
                .child(row().key(format!("machine-row-{i}-state")).gap(6.0).center_y().child(if m.connected { el().size(8.0, 8.0).radius(rundr_ui::tokens::radius::round(8.0)).fill(c.success.fg).a11y_hidden() } else { rundr_ui::agent_mark::agent_mark(k, &format!("machine-row-{i}-mark"), rundr_ui::agent_mark::AgentState::Idle, rundr_ui::agent_mark::MarkSize::Dot) }).child(text(state).font(k.ty.small).color(ink)))
        })
        .collect()
}

fn add<H: PageView>(_s: &H, k: &Kit, _layer: &mut Vec<El>) -> Vec<El> {
    let button = Button::new("Add machine\u{2026}").variant(ButtonVariant::Neutral).on_press_tx(|s: &mut H, tx: &mut Tx| s.run("machine.add", Value::Null, tx)).build(k).key("machines-add");
    vec![rundr_settings::rows::line(k, "machines-add-row", "Add a machine", "Reach a VPS, a Mac mini or a box at home over ssh; its agents keep running", button)]
}
