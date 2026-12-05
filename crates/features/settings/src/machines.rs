//! Settings › Machines: this computer and every machine the core knows, with whether it is connected, and the way to add one (the Add machine dialog).

use rundr_settings::rows::{ROW_MIN, words};
use super::{Entry, Section, always};
use crate::*;
use rundr_core::machine_state::Reach;
use rundr_ui::agent_mark::{AgentState, MarkSize, agent_mark};
use rundr_ui::tokens::{Ground, Hue, On, Surface};
use rune::{El, Tx, row, text};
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

/// One machine of the list: its name (None: this computer), the core's word for its state, the words under its name, how it is reached, and what the core said when it could not be.
pub struct Machine {
    pub name: Option<String>,
    pub state: String,
    pub detail: String,
    pub reach: Reach,
    pub error: Option<String>,
}

/// A machine's state at the end of its row, in Settings and in the Machines dialog (each in its own small size): one word (`Reach`), the Idle ring beside it unless it is connected, the sign-in failure in the danger ink and
/// with the failed mark; the core's own word, and its error where it gave one, are the tooltip.
pub fn state_cell(k: &Kit, key: &str, m: &Machine, font: rune::TextStyle) -> El {
    let c = rundr_ui::tokens::colors(k.dark);
    let ink = if m.reach.needs_you() { c.words_on(Hue::Danger, Surface::Layer1, Ground::Base) } else { c.dim(On::LAYER1) };
    let mark = match m.reach {
        Reach::Connected => None,
        Reach::SignInFailed => Some(AgentState::Failed),
        _ => Some(AgentState::Idle),
    };
    let core = m.state.replace('_', " ");
    let why = m.error.as_ref().map_or(format!("The core says: {core}"), |e| format!("The core says: {core}. {e}"));
    row().key(key.to_owned()).gap(6.0).center_y().children(mark.map(|state| agent_mark(k, &format!("{key}-mark"), state, MarkSize::Dot))).child(text(m.reach.word()).font(font).color(ink)).help(why)
}

fn list<H: PageView>(s: &H, k: &Kit, _layer: &mut Vec<El>) -> Vec<El> {
    s.machines()
        .into_iter()
        .enumerate()
        .map(|(i, m)| {
            let title = m.name.clone().unwrap_or_else(|| "This computer".into());
            // The state is one word with its dot at the row's end, as in the Machines dialog; the words under the name say what is true besides.
            row()
                .key(format!("machine-row-{i}"))
                .w_full()
                .min_h(ROW_MIN)
                .px(16.0)
                .py(10.0)
                .gap(12.0)
                .center_y()
                .child(words(k, format!("machine-row-{i}-words"), &title, &m.detail).grow(1.0))
                .child(state_cell(k, &format!("machine-row-{i}-state"), &m, k.ty.small))
        })
        .collect()
}

fn add<H: PageView>(_s: &H, k: &Kit, _layer: &mut Vec<El>) -> Vec<El> {
    let button = Button::new("Add machine\u{2026}").variant(ButtonVariant::Neutral).on_press_tx(|s: &mut H, tx: &mut Tx| s.run("machine.add", Value::Null, tx)).build(k).key("machines-add");
    vec![rundr_settings::rows::line(k, "machines-add-row", "Add a machine", "Reach a VPS, a Mac mini or a box at home over ssh; its agents keep running", button)]
}
