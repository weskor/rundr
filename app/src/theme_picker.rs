//! The colour theme picker: `opencode-ui`'s searchable drawn menu over OpenCode's 47 themes, a swatch (the theme's accent) and a check on the current one,
//! the list scrolled to it. Moving through it, by the keys or the pointer, shows each theme on the whole window as it is lit (`theme::preview_color_theme`: the
//! window, its menus and its terminals take the colours at once); Escape, or a press outside, puts the saved theme back; Enter or a press on a row saves it
//! (`settings.json`'s `color_theme`). The palette's "Theme…" opens it; the Settings page has its own cards for the themes (`settings_page::themes`).

use crate::theme;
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_has_all_forty_seven_themes_and_a_query_narrows_it_by_every_word_of_a_name_or_an_id() {
        let names = |q: &str| matching(q).iter().map(|t| t.name.clone()).collect::<Vec<_>>();
        assert_eq!(matching("").len(), 47, "OpenCode's themes");
        assert_eq!(matching("")[0].id, opencode_ui::themes::DEFAULT, "the default first");
        assert_eq!(names("nord"), ["Nord"]);
        assert!(names("catppuccin").len() >= 3 && names("catppuccin").iter().any(|n| n == "Catppuccin Frappe"));
        assert_eq!(names("cat frappe"), ["Catppuccin Frappe"], "every word has to be in the name");
        assert!(names("DRAC").iter().any(|n| n == "Dracula"), "case does not matter");
        assert!(names("zzzzqq").is_empty(), "nothing matches nonsense");
        assert_eq!(menu("nord", "oc-2").label(), "Theme");
    }

    #[test]
    fn every_theme_has_its_own_swatch_so_the_list_can_be_told_apart() {
        // A swatch that was the same for every theme would say nothing: the accents differ across the list.
        let accents: std::collections::HashSet<String> = theme::swatches().iter().map(|t| t.dark[0].hex()).collect();
        assert!(accents.len() > 20, "{} distinct dark accents in {} themes", accents.len(), theme::swatches().len());
    }

    #[test]
    fn a_chosen_theme_is_written_to_settings_json_where_the_next_start_reads_it_and_an_unknown_one_is_the_default() {
        let home = crate::tmp::Tmp::new("theme-picker-save");
        crate::settings::TEST_HOME.with(|h| *h.borrow_mut() = Some(home.to_path_buf()));
        let app = rune::App::new(rune::AppSpec::new("test", (1.0, 1.0), || unreachable!("tests never open a window"), |_: &crate::state::Rundr, _: &mut rune::Cx<crate::state::Rundr>| rune::el()));
        let mut s = crate::state::Rundr::new(crate::state::Host { handle: app.handle() });
        s.save_color_theme("nord");
        let text = std::fs::read_to_string(home.join("settings.json")).unwrap();
        assert!(text.contains(r#""color_theme": "nord""#), "{text}");
        assert_eq!(crate::settings::Settings::parse(&text).unwrap().color_theme, "nord", "what the next start reads");
        s.save_color_theme("not-a-theme");
        let text = std::fs::read_to_string(home.join("settings.json")).unwrap();
        assert_eq!(crate::settings::Settings::parse(&text).unwrap().color_theme, opencode_ui::themes::DEFAULT);
        // A file from before the setting existed has the default.
        assert_eq!(crate::settings::Settings::parse("{}").unwrap().color_theme, opencode_ui::themes::DEFAULT);
    }
}
