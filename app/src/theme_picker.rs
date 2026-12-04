//! The window's side of the colour theme picker (`rundr_ui::theme_menu`): the palette's "Theme…" opens it beside the sidebar's edge, and a pick is saved to `settings.json`'s `color_theme`.

use rune::Tx;
use rundr_ui::theme;

impl crate::state::Rundr {
    /// Opens the picker beside the sidebar's edge, at the top of the window (the palette's "Theme…" and `app.color_theme` with no name).
    pub fn open_theme_picker(&mut self, tx: &mut Tx) {
        self.oc.clock = tx.clock();
        let at = (self.sidebar_width() + 24.0, 64.0);
        rundr_ui::theme_menu::open(self, at, tx, |s, id| s.choose_color_theme(id));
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

