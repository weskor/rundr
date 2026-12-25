//! A region of the window as an element (`docs/design-system.md`, "Keyboard: regions, Tab and roving groups"): the sidebar, the titlebar, the pane headers of the shown tab, the side region and a page.
//! The window names a region by wrapping what is in it, `region::wrap("sidebar", Fill::Height, sidebar)`; the wrapper is keyed `region-<word>` (`region::key`), takes no room of its own (it is as big as what it
//! wraps, in the direction `Fill` says) and is what `focus.next_region` asks to focus ("the first stop in it") and what the window asks "has the keyboard somewhere in it". The words are
//! `rundr_shell::regions::Region::word`, which is also what a pose names (`Step::Region`).

use rune::{El, col};

/// How the wrapper stands in its parent: what the wrapped element does there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fill {
    /// As tall as the parent (the sidebar in the body's row).
    Height,
    /// As wide as the parent (the titlebar and a pane header, in a column).
    Width,
    /// The parent's whole room (a page, the side region), and it may shrink to nothing.
    Grow,
}

/// The key of the wrapper of `region` (`sidebar`, `titlebar`, `headers`, `side`, `page`).
pub fn key(region: &str) -> String {
    format!("region-{region}")
}

/// The landmark a region is, for a screen reader and for Rune: its role and its name. The pane headers are none (each is the toolbar of its pane, inside the terminals' `main`). Rune's own F6
/// cycles landmarks; the window keeps that key for its one way across (`focus.next_region`, which also works from inside a terminal, where a plain F6 is the program's), so the roles change no key.
fn landmark(region: &str) -> Option<(&'static str, &'static str)> {
    match region {
        "sidebar" => Some(("navigation", "Sidebar")),
        "titlebar" => Some(("banner", "Title bar")),
        "side" => Some(("complementary", "Side panel")),
        "page" => Some(("main", "Page")),
        _ => None,
    }
}

/// `inner` in the element of the region named by `region`.
pub fn wrap(region: &str, fill: Fill, inner: El) -> El {
    let e = col().key(key(region)).min_w(0.0).min_h(0.0);
    let e = match landmark(region) {
        Some((role, name)) => e.role(role).label(name),
        None => e,
    };
    match fill {
        Fill::Height => e.h_full(),
        Fill::Width => e.w_full(),
        Fill::Grow => e.w_full().grow(1.0),
    }
    .child(inner)
}

/// The terminals' area as the window's `main` landmark (a page is `main` in its place while one is open). It is no region of the keyboard's: the terminals are where the keyboard lives. While the
/// side panel is maximised there is no `main`: the panel stays `complementary`, as it is beside the terminals.
pub fn terminals(area: El) -> El {
    area.role("main").label("Terminals")
}
