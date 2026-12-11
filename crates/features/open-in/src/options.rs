//! The options of the "Open in" chooser of Settings › Terminal.

use crate::{AUTO, CUSTOM, Found, How, app};
use rune_kit::ComboboxOption;

/// The options of the chooser: Auto (with what it would pick), every editor that is installed, your own command; and the id of the current choice. An editor that
/// is chosen and not installed (any more) is listed as such, and kept.
pub fn options(saved: &str, found: &[Found]) -> (Vec<ComboboxOption>, String) {
    let first = found.iter().find_map(|f| app(f.id));
    let mut auto = ComboboxOption::new(AUTO, "Auto");
    auto.detail = first.map_or("no editor was found".to_owned(), |a| format!("{}, the first one found", a.label));
    let mut options = vec![auto];
    for f in found {
        if let Some(app) = app(f.id) {
            let mut o = ComboboxOption::new(app.id, app.label);
            o.detail = match &f.how {
                How::Program(path) => path.to_string_lossy().into_owned(),
                How::Bundle(_) => "app".to_owned(),
            };
            options.push(o);
        }
    }
    options.push(ComboboxOption::new(CUSTOM, "Custom command"));
    if saved != AUTO && saved != CUSTOM && !found.iter().any(|f| f.id == saved) {
        let label = app(saved).map_or(saved, |a| a.label);
        let mut gone = ComboboxOption::new(saved, format!("{label} (not installed)"));
        gone.disabled = true;
        options.push(gone);
    }
    (options, saved.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_editor_that_is_chosen_and_not_installed_any_more_stays_in_the_chooser_and_says_so() {
        let (options, current) = options("sublime-text", &crate::fixed(["zed"]));
        let gone = options.last().unwrap();
        assert_eq!((gone.label.as_str(), gone.disabled, gone.id.as_str(), current.as_str()), ("Sublime Text (not installed)", true, "sublime-text", "sublime-text"));
        assert!(super::options("custom", &[]).0.iter().all(|o| !o.disabled), "your own command is never listed as gone");
    }
}
