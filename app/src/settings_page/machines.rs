//! Settings › Machines: this computer and every machine the core knows, with whether it is connected, and the way to add one (the Add machine dialog).

use super::rows::{ROW_MIN, words};
use super::{Entry, Section, always};
use crate::state::Rundr;
use rune::{El, Tx, el, row, text};
use rune_kit::{Button, ButtonVariant, Kit};
use serde_json::Value;

pub const ENTRIES: &[Entry] = &[
    Entry {
        key: "machine-row-0",
        section: Section::Machines,
        group: "Your machines",
        title: "Machines",
        detail: "This computer and the machines you reach over ssh, and whether each is connected",
        fields: &[],
        find: "ssh remote host computer connected",
        shown: always,
        build: list,
    },
    Entry {
        key: "machines-add-row",
        section: Section::Machines,
        group: "Your machines",
        title: "Add a machine",
        detail: "A VPS, a Mac mini, a box at home: rundr reaches it over ssh, and agents there keep running while your laptop sleeps",
        fields: &[],
        find: "ssh remote host add vps",
        shown: always,
        build: add,
    },
];

/// One machine of the list: its name (None: this computer), the core's word for its state, the words under its name, and whether it is connected.
pub struct Machine {
    pub name: Option<String>,
    pub state: String,
    pub detail: String,
    pub connected: bool,
}

/// This computer first, then the machines of the layout documents, then the ones core lists that have none.
pub fn machines(s: &Rundr) -> Vec<Machine> {
    let mut names: Vec<Option<String>> = vec![None];
    names.extend(s.documents.keys().filter(|m| !m.is_empty()).map(|m| Some(m.clone())));
    for m in s.machines.iter().filter_map(|m| m["name"].as_str()) {
        if !names.iter().any(|n| n.as_deref() == Some(m)) {
            names.push(Some(m.to_owned()));
        }
    }
    names
        .into_iter()
        .map(|name| {
            let key = name.clone().unwrap_or_default();
            let slot = s.documents.get(&key);
            let state = name.as_ref().and_then(|n| s.machines.iter().find(|m| m["name"] == n.as_str()).and_then(|m| m["state"].as_str())).unwrap_or("connected").to_owned();
            let connected = state == "connected";
            let layout = slot.map(|sl| sl.layout()).unwrap_or("unavailable");
            let spaces = s.model.spaces.iter().filter(|sp| sp.machine == name).count();
            let detail = match slot.and_then(|sl| sl.error.clone()) {
                Some(e) if !connected || layout != "ready" => e,
                _ => format!("layout {layout} \u{b7} {spaces} space{}", if spaces == 1 { "" } else { "s" }),
            };
            Machine { name, state, detail, connected }
        })
        .collect()
}

fn list(s: &Rundr, k: &Kit, _layer: &mut Vec<El>) -> Vec<El> {
    let c = &k.c;
    machines(s)
        .into_iter()
        .enumerate()
        .map(|(i, m)| {
            let title = m.name.clone().unwrap_or_else(|| "This computer".into());
            row()
                .key(format!("machine-row-{i}"))
                .w_full()
                .min_h(ROW_MIN)
                .px(16.0)
                .py(10.0)
                .gap(12.0)
                .center_y()
                .child(el().size(8.0, 8.0).radius(crate::tokens::radius::round(8.0)).fill(if m.connected { c.success.fg } else { c.text_faint }))
                .child(words(k, format!("machine-row-{i}-words"), &title, &m.detail).grow(1.0))
                .child(text(m.state.replace('_', " ")).font(k.ty.small).color(if m.connected { c.text_muted } else { c.danger.fg }))
        })
        .collect()
}

fn add(_s: &Rundr, k: &Kit, _layer: &mut Vec<El>) -> Vec<El> {
    let button = Button::new("Add machine\u{2026}").variant(ButtonVariant::Neutral).on_press_tx(|s: &mut Rundr, tx: &mut Tx| s.run("machine.add", Value::Null, tx)).build(k).key("machines-add");
    vec![super::rows::line(k, "machines-add-row", "Add a machine", "A VPS, a Mac mini, a box at home: rundr reaches it over ssh, and agents there keep running while your laptop sleeps", button)]
}
