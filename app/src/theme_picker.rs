//! The colour theme picker: `opencode-ui`'s searchable drawn menu over OpenCode's 47 themes, a swatch (the theme's accent) and a check on the current one,
//! the list scrolled to it. Moving through it, by the keys or the pointer, shows each theme on the whole window as it is lit (`theme::preview_color_theme`: the
//! window, its menus and its terminals take the colours at once); Escape, or a press outside, puts the saved theme back; Enter or a press on a row saves it
//! (`settings.json`'s `color_theme`). The palette's "Theme…" opens it; the Settings page has its own cards for the themes (`settings_page::themes`).

use rundr_ui::theme;
use opencode_ui::popup::{self, Item, Menu, PopupHost};
use rune::{PopupAnchor, Tx};

/// The themes whose name or id holds every word of `query`, in any case, in the list's order.
fn matching(query: &str) -> Vec<&'static theme::Swatch> {
    let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
    theme::swatches()
        .iter()
        .filter(|t| {
            let (name, id) = (t.name.to_lowercase(), t.id.to_lowercase());
            words.iter().all(|w| name.contains(w) || id.contains(w))
        })
        .collect()
}

/// The rows the picker shows for `query`, the saved theme checked and lit as it opens.
pub fn menu(query: &str, saved: &str) -> Menu {
    let mut menu = Menu::new("Theme").min_width(260.0).selected(saved.to_owned());
    for t in matching(query) {
        menu = menu.item(Item::new(t.id.clone(), t.name.clone()).swatch(t.light, t.dark).checked(t.id == saved));
    }
    menu
}

/// Opens the picker at `anchor` on `host`: the highlight previews, a pick calls `choose` with the id of the theme (and the preview ends), anything else
/// that closes it leaves the saved theme as it was.
pub fn open<S: PopupHost + 'static>(host: &mut S, anchor: impl Into<PopupAnchor>, tx: &mut Tx, choose: fn(&mut S, &str)) {
    let saved = theme::saved_color_theme();
    // A new query lights its first match (the menu does that itself), and that theme is the one on show; no query, the saved theme's. The menu asks for its
    // rows at every key and every pointer move, so only a query that is not the last one's moves the preview (or the lit row's would be lost at once).
    let last = std::cell::RefCell::new(String::new());
    let rows = move |_: &S, query: &str| {
        let menu = menu(query, &saved);
        if *last.borrow() != query {
            *last.borrow_mut() = query.to_owned();
            match matching(query).first() {
                Some(t) if !query.trim().is_empty() => theme::preview_color_theme(Some(&t.id)),
                _ => theme::preview_color_theme(None),
            }
        }
        menu
    };
    popup::open_searchable(host, "Search themes", rows, anchor, tx, move |s: &mut S, picked: Option<&str>, _tx: &mut Tx| {
        theme::preview_color_theme(None);
        if let Some(id) = picked {
            choose(s, id);
        }
    });
    // The row lit, by the keys or the pointer, is on show: the window behind takes its colours as it is lit.
    popup::set_highlight(host, move |_: &mut S, id: &str| {
        theme::preview_color_theme(Some(id));
    });
}

impl crate::state::Rundr {
    /// Opens the picker beside the sidebar's edge, at the top of the window (the palette's "Theme…" and `app.color_theme` with no name).
    pub fn open_theme_picker(&mut self, tx: &mut Tx) {
        self.oc.clock = tx.clock();
        let at = (self.sidebar_width() + 24.0, 64.0);
        open(self, at, tx, |s, id| s.choose_color_theme(id));
    }

    /// Makes `id` the colour theme: every window and terminal takes it, and it is saved.
    pub fn choose_color_theme(&mut self, id: &str) {
        self.save_color_theme(id);
        theme::set_color_theme(&self.settings.color_theme);
    }

    /// Writes `id` as the colour theme into `settings.json`, where the next start reads it and the Settings page shows it.
    pub fn save_color_theme(&mut self, id: &str) {
        self.settings.color_theme = theme::known(id).to_owned();
        self.write_settings();
    }
}

