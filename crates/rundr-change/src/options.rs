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

/// What the menu and the layout switch say of Split when the diff has no room for it: the reason alone, with the width it needs.
pub fn split_cramped() -> String {
    format!("Needs a wider panel ({} pt)", 2.0 * crate::layout::MIN_HALF)
}
