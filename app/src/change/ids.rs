//! The keys of the Changes view's elements that code outside the drawing names: what a list scrolls to, what the keyboard goes to and what a script finds a
//! thing by.

use super::rows::Row;

/// The key of a step's row in the steps list: what it scrolls to, and what a script finds it by.
pub fn step_key(n: usize) -> String {
    format!("step-{n}")
}

/// The key of a row's element: what the list scrolls to, and what a script finds a row by.
pub fn row_key(row: Row) -> String {
    match row {
        Row::File(f) => format!("f{f}"),
        Row::Note(f) => format!("f{f}.note"),
        Row::Bar { f, gap } => format!("f{f}.g{gap}"),
        Row::Ctx { f, old, .. } => format!("f{f}.c{old}"),
        Row::Ws { f, h } => format!("f{f}.h{h}.ws"),
        Row::Line { f, h, i } => format!("f{f}.h{h}.l{i}"),
        Row::Saved { f, h, n } => format!("f{f}.h{h}.n{n}"),
        Row::Thread { f, h, t } => format!("f{f}.h{h}.t{t}"),
        Row::Compose { f, h } => format!("f{f}.h{h}.compose"),
        Row::Code { no } => format!("code{no}"),
    }
}

/// The key of the composer's text field: what focus goes to when `c` opens it.
pub const COMPOSE_INPUT: &str = "change-note-input";
/// The key of the repository search's text field.
pub const GREP_INPUT: &str = "change-grep-input";

/// The key of a result row of the repository search (an index into its grouped rows).
pub fn grep_row_key(n: usize) -> String {
    format!("grep-row-{n}")
}

/// The key of a thread's row in the Overview's list (by its place in the order the page lists them).
pub fn thread_key(n: usize) -> String {
    format!("overview-thread-{n}")
}
