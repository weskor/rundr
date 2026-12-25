//! What the Spaces list draws for a folder and for a fold. The rows are the list's own (`rundr_ui::rows`); the presses, drags and menus on them are the window's.

use rune::{El, Tx, icon, row, text};
use rune_kit::Kit;
use rune_theme_opencode::icons as ic;
use rundr_ui::agent_mark::AgentState;
use rundr_shell::spaces::Tail;
use rundr_ui::rows::{Head, Mark, Row};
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

/// The fold of a checkout's worktrees on its row: a chevron in the avatar's place under the pointer, and, folded, how many are folded away right after the name, with a chevron, as a folder's head says it. Neither is a Tab stop:
/// → and ← on the row do the same.
pub fn fold<S: 'static>(k: &Kit, r: Row, space_id: &str, name: &str, hidden: usize, folded: bool, press: impl Fn(&mut S, &mut Tx) + Clone + 'static) -> Row {
    let label = match (folded, hidden) {
        (true, 1) => format!("Show 1 worktree of {name}"),
        (true, n) if n > 1 => format!("Show {n} worktrees of {name}"),
        (true, _) => format!("Show worktrees of {name}"),
        (false, _) => format!("Fold worktrees of {name}"),
    };
    let chevron = rundr_ui::widgets::slot_button(k, if folded { &ic::CHEVRON_RIGHT } else { &ic::CHEVRON_DOWN }).key(format!("space-fold-{space_id}")).focusable(false).preserve_focus_on_press(true).label(label.clone()).on_press(press.clone());
    let r = r.lead_action(rundr_ui::widgets::tip(chevron, &label));
    if hidden == 0 {
        return r;
    }
    let c = tokens::colors(k.dark);
    let words = text(hidden.to_string()).font(ty::COUNT).color(c.muted_on(Surface::Pressed, Ground::Deep)).single_line();
    let chevron = icon(&ic::CHEVRON_RIGHT, space::ICON_ROW).color(c.icon_faint);
    let count = row().key(format!("space-folded-{space_id}")).h(space::HIT).min_w(space::HIT).gap(space::S1).center_y().focusable(false).preserve_focus_on_press(true).label(label.clone()).child(words).child(chevron).on_press(press);
    r.after(rundr_ui::widgets::tip(count, &label))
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

/// What a row says at its end when no agent of the space has anything more urgent: the commits it is ahead of or behind its upstream, as one count.
pub fn counts(tail: &Tail) -> Mark {
    match (tail.ahead, tail.behind) {
        (0, 0) => Mark::None,
        (a, 0) => Mark::Count(format!("\u{2191}{a}")),
        (0, b) => Mark::Count(format!("\u{2193}{b}")),
        (a, b) => Mark::Count(format!("\u{2191}{a}\u{2193}{b}")),
    }
}

/// The worktree icon in front of a worktree's row: herdr-app's `branch.svg` (13 points, its dim text colour), here 14 points
/// (whole points in the row's 16 point slot) in the colour of an icon at rest, active on the shown row.
pub fn branch_mark(k: &Kit, selected: bool) -> El {
    let c = tokens::colors(k.dark);
    rune::icon(&ic::BRANCH, ic::BRANCH.view).key("branch").color(if selected { c.icon } else { c.icon_muted })
}
