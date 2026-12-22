//! What the Spaces list draws for a folder and for a fold. The rows are the list's own (`rundr_ui::rows`); the presses, drags and menus on them are the window's.

use rune::{El, Tx, row, text};
use rune_kit::Kit;
use rune_theme_opencode::icons as ic;
use rundr_ui::agent_mark::AgentState;
use rundr_ui::rows::{Head, Row};
use rundr_ui::tokens::{self, Ground, Surface, space, ty};

/// A folder's head: its name and how many spaces are in it ("empty" for none), and, folded, the most urgent state under it (`word`, `space_folders::urgent`).
pub fn folder_head(k: &Kit, id: &str, name: &str, count: usize, folded: bool, word: &str) -> El {
    let head = Head::new(format!("folder-{id}"), name).sub().folded(folded).pressable().inset(space::S4).lead(&ic::FOLDER);
    let head = if count == 0 { head.note("empty") } else { head.count(count) };
    let head = match AgentState::from_word(word) {
        Some(state) if folded => head.state(state),
        _ => head,
    };
    head.build(k).label(format!("Folder {name}")).expanded(!folded)
}

/// The fold of a checkout's worktrees on its row: a chevron in the avatar's place under the pointer, and, folded, how many are folded away at the row's end, always there. Neither is a Tab stop:
/// → and ← on the row do the same.
pub fn fold<S: 'static>(k: &Kit, r: Row, space_id: &str, name: &str, hidden: usize, folded: bool, press: impl Fn(&mut S, &mut Tx) + Clone + 'static) -> Row {
    let label = format!("{} worktrees of {name}", if folded { "Show" } else { "Fold" });
    let chevron = rundr_ui::widgets::slot_button(k, if folded { &ic::CHEVRON_RIGHT } else { &ic::CHEVRON_DOWN }).key(format!("space-fold-{space_id}")).focusable(false).preserve_focus_on_press(true).label(label.clone()).on_press(press.clone());
    let r = r.lead_action(rundr_ui::widgets::tip(chevron, &label));
    if hidden == 0 {
        return r;
    }
    let ink = tokens::colors(k.dark).muted_on(Surface::Pressed, Ground::Deep);
    let count = row().key(format!("space-folded-{space_id}")).h(space::HIT).min_w(space::HIT).center().focusable(false).preserve_focus_on_press(true).label(label.clone()).child(text(format!("+{hidden}")).font(ty::COUNT).color(ink).single_line()).on_press(press);
    r.chevron(rundr_ui::widgets::tip(count, &label), true)
}

/// The tooltip's line for a row a fold hides that has something to say.
pub fn hidden_line(name: &str, word: &str) -> Option<String> {
    let words = match word {
        "blocked" => "needs you",
        "failed" => "has a problem",
        "done" | "working" => word,
        _ => return None,
    };
    Some(format!("{name}: {words}"))
}
