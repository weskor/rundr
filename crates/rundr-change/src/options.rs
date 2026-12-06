use rundr_settings::seq::Act;
use rundr_settings::ChangeLayout;

/// One of the options.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Opt {
    Whitespace,
    Wrap,
    Layout,
    /// Hide test files (`settings.json`'s `change_hide_tests`): see `kinds`.
    HideTests,
    /// Show the request's discussion under the lines it is on (`settings.json`'s `change_discussion`): see `discuss`.
    Discussion,
}

impl Opt {
    /// What a `change.option` command names.
    pub fn parse(name: &str) -> Option<Opt> {
        match name {
            "whitespace" => Some(Opt::Whitespace),
            "wrap" => Some(Opt::Wrap),
            "layout" => Some(Opt::Layout),
            "tests" => Some(Opt::HideTests),
            "discussion" => Some(Opt::Discussion),
            _ => None,
        }
    }

    /// The option a key of the sequencer is for.
    pub fn of(act: Act) -> Option<Opt> {
        match act {
            Act::ToggleWhitespace => Some(Opt::Whitespace),
            Act::ToggleWrap => Some(Opt::Wrap),
            Act::ToggleLayout => Some(Opt::Layout),
            Act::ToggleTests => Some(Opt::HideTests),
            Act::ToggleDiscussion => Some(Opt::Discussion),
            _ => None,
        }
    }
}

/// `on`, `off` or `toggle` (the default) against what the setting is now.
pub fn flag(value: Option<&str>, now: bool) -> Result<bool, String> {
    match value {
        None | Some("toggle") => Ok(!now),
        Some("on") => Ok(true),
        Some("off") => Ok(false),
        Some(other) => Err(format!("change.option: no such value {other:?}: on, off or toggle")),
    }
}

pub fn other_layout(now: ChangeLayout) -> ChangeLayout {
    match now {
        ChangeLayout::Unified => ChangeLayout::Split,
        ChangeLayout::Split => ChangeLayout::Unified,
    }
}

/// What the menu and the layout switch say of Split when the diff has no room for it: the reason alone, with what is measured against what it needs (the diff column, which is the panel less the
/// tree, against two halves; 0, not yet laid out, is not said).
pub fn split_cramped(measured: f32) -> String {
    let need = 2.0 * crate::layout::MIN_HALF;
    if measured > 0.0 { format!("Needs {need:.0} pt for the two sides; the diff has {measured:.0}") } else { format!("Needs {need:.0} pt for the two sides") }
}
