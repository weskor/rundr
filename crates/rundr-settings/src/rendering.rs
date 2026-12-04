//! Text rendering, as OpenCode (Rune) has it (`apps/desktop/src/shell/appearance/text_rendering.rs`, `features/settings/src/types.rs`): how the windows' own text
//! (every label and every line of code) is rasterised. [`TextRenderer`] is the person's choice, saved by name; [`State`] is the state machine of which mode the window then
//! draws (`rune::FontSmoothing`): the choice as it is, or what it falls back to here and why. The driver (`app/src/text_rendering.rs`) hands the mode to `Tx::set_font_smoothing`.
//!
//! **The default is what OpenCode's is.** On a Mac, `FontSmoothing::default()` is `On` (CoreText's stem thickening: heavier and more saturated text); the default choice
//! draws **without** it there (`Off`: "CoreText's text without font smoothing, as official draws it"), and elsewhere it is rune's own (Windfoil with Chromium's weight).
//!
//! Nothing here reads a process-wide fact: what the system's classic smoothing is, whether this is Windows and what the renderer can draw come in as [`Facts`], so a table test
//! stands in for a Mac, for Windows and for a GPU that cannot build the outline shader.

use rune::{FontSmoothing, SmoothingSupport};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// What the machine says: the system's own mode (`FontSmoothing::default()`: `On` on a Mac, which draws with stem thickening), whether this is Windows, and what the renderer
/// can draw (`FontSmoothing::support`, which reads what the GPU reported).
#[derive(Clone, Copy, Debug)]
pub struct Facts {
    pub system: FontSmoothing,
    pub windows: bool,
    pub support: fn(FontSmoothing) -> SmoothingSupport,
}

impl Facts {
    /// This machine.
    pub fn here() -> Facts {
        Facts { system: FontSmoothing::default(), windows: cfg!(target_os = "windows"), support: FontSmoothing::support }
    }

    /// Whether the system's own text is drawn with font smoothing on (a Mac, whose default `FontSmoothing` is `On`).
    pub fn mac(&self) -> bool {
        self.system == FontSmoothing::On
    }
}

/// A Text rendering choice, as saved (`text_renderer`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum TextRenderer {
    /// Rune's default here: Windfoil with Chromium's weight; on a Mac, CoreText's text without font smoothing ([`default_mode`]).
    #[default]
    Default,
    WindfoilMac,
    WindfoilChromium,
    Slug,
    WindfoilRgb,
    /// DirectWrite grayscale with Skia's gamma on Windows, hinted grayscale elsewhere.
    ChromiumLike,
    ClearType,
    RetinaLike,
    HintedGpu,
}

/// What the default choice draws: the system's own mode, but where that is font smoothing's stem thickening (a Mac) the text without it.
pub fn default_mode(system: FontSmoothing) -> FontSmoothing {
    if system == FontSmoothing::On { FontSmoothing::Off } else { system }
}

impl TextRenderer {
    pub const ALL: [TextRenderer; 9] = [
        TextRenderer::Default,
        TextRenderer::WindfoilMac,
        TextRenderer::WindfoilChromium,
        TextRenderer::Slug,
        TextRenderer::WindfoilRgb,
        TextRenderer::ChromiumLike,
        TextRenderer::ClearType,
        TextRenderer::RetinaLike,
        TextRenderer::HintedGpu,
    ];

    /// The name it is saved by, and `--text-renderer` and the command take.
    pub fn name(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::WindfoilMac => "windfoil",
            Self::WindfoilChromium => "windfoil-chromium",
            Self::Slug => "slug",
            Self::WindfoilRgb => "windfoil-rgb",
            Self::ChromiumLike => "chromium",
            Self::ClearType => "cleartype",
            Self::RetinaLike => "retina",
            Self::HintedGpu => "hinted-gpu",
        }
    }

    /// A saved name. One that is not a choice (a hand edit, a later version's) is the default, so a file never fails to load for it.
    pub fn parse(name: &str) -> TextRenderer {
        Self::ALL.into_iter().find(|r| r.name() == name.trim()).unwrap_or_default()
    }

    /// What the row and the toast call it.
    pub fn label(self, facts: Facts) -> &'static str {
        match self {
            Self::Default if facts.mac() => "Default (antialiased)",
            Self::Default => "Default (Windfoil, Chromium weight)",
            Self::WindfoilMac => "Windfoil, macOS weight",
            Self::WindfoilChromium => "Windfoil, Chromium weight",
            Self::Slug => "Slug",
            Self::WindfoilRgb => "Windfoil RGB subpixel (ClearType-like)",
            Self::ChromiumLike if facts.windows => "Chromium-like (DirectWrite grayscale)",
            Self::ChromiumLike => "Chromium-like (hinted grayscale)",
            Self::ClearType => "ClearType",
            Self::RetinaLike => "Retina-like (CoreText reproduction)",
            Self::HintedGpu => "Hinted GPU",
        }
    }

    /// The mode it draws with.
    pub fn mode(self, facts: Facts) -> FontSmoothing {
        match self {
            Self::Default => default_mode(facts.system),
            Self::WindfoilMac => FontSmoothing::Windfoil,
            Self::WindfoilChromium => FontSmoothing::WindfoilChromium,
            Self::Slug => FontSmoothing::Slug,
            Self::ChromiumLike if facts.windows => FontSmoothing::DirectWrite,
            Self::ChromiumLike => FontSmoothing::Hinted,
            Self::RetinaLike => FontSmoothing::On,
            Self::HintedGpu => FontSmoothing::HintedGpu,
            Self::WindfoilRgb => FontSmoothing::WindfoilRgb,
            Self::ClearType => FontSmoothing::ClearType,
        }
    }

    /// Whether this machine draws it as named, and why not in a line.
    pub fn support(self, facts: Facts) -> SmoothingSupport {
        match self.mode(facts) {
            FontSmoothing::ClearType if !facts.windows => SmoothingSupport::No("Windows only"),
            mode => (facts.support)(mode),
        }
    }

    /// The next choice after this one that draws here, for the palette.
    pub fn cycle(self, facts: Facts) -> TextRenderer {
        let at = Self::ALL.iter().position(|r| *r == self).unwrap_or(0);
        (1..Self::ALL.len()).map(|i| Self::ALL[(at + i) % Self::ALL.len()]).find(|r| !matches!(r.support(facts), SmoothingSupport::No(_))).unwrap_or(self)
    }
}

impl Serialize for TextRenderer {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(self.name())
    }
}

impl<'de> Deserialize<'de> for TextRenderer {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<TextRenderer, D::Error> {
        Ok(TextRenderer::parse(&String::deserialize(d)?))
    }
}

/// Which mode the windows draw for the saved choice.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum State {
    /// Nothing applied yet: the first poll applies the saved choice.
    #[default]
    Unapplied,
    /// The choice draws as named.
    Applied { choice: TextRenderer, mode: FontSmoothing },
    /// It draws `mode` instead, for `reason`: what the choice falls back to here.
    FellBack { choice: TextRenderer, mode: FontSmoothing, reason: &'static str },
}

#[derive(Clone, Copy, Debug)]
pub enum Event {
    /// The person picked a choice (Settings, the palette).
    Pick { choice: TextRenderer, facts: Facts },
    /// A frame, with the saved choice: what this machine can draw may have changed (a GPU that cannot build the outline shader says so after its first frame).
    Poll { choice: TextRenderer, facts: Facts },
}

#[derive(Clone, Debug, PartialEq)]
pub enum Effect {
    /// A toast "Text rendering: …", so a screenshot names its renderer.
    Announce(String),
    /// A line in the log that the choice fell back, and why.
    Log(String),
}

impl State {
    /// The mode the windows draw now (`system` is `Facts::system`, for a state that has applied nothing yet).
    pub fn mode(self, system: FontSmoothing) -> FontSmoothing {
        match self {
            State::Unapplied => default_mode(system),
            State::Applied { mode, .. } | State::FellBack { mode, .. } => mode,
        }
    }
}

/// What the choice comes to on this machine.
pub fn resolve(choice: TextRenderer, facts: Facts) -> State {
    let mode = choice.mode(facts);
    match choice.support(facts) {
        SmoothingSupport::Yes => State::Applied { choice, mode },
        SmoothingSupport::Fallback(reason) => State::FellBack { choice, mode, reason },
        SmoothingSupport::No(reason) => State::FellBack { choice, mode: default_mode(facts.system), reason },
        // A kind of support rune adds later is not known to draw as named: the default is what is drawn.
        _ => State::FellBack { choice, mode: default_mode(facts.system), reason: "" },
    }
}

pub fn step(state: &mut State, event: Event) -> Vec<Effect> {
    let (choice, facts, picked) = match event {
        Event::Pick { choice, facts } => (choice, facts, true),
        Event::Poll { choice, facts } => (choice, facts, false),
    };
    let next = resolve(choice, facts);
    let changed = next != *state;
    *state = next;
    let mut effects = Vec::new();
    if picked {
        let text = match next {
            State::FellBack { reason, .. } if !reason.is_empty() => format!("{} ({reason})", choice.label(facts)),
            _ => choice.label(facts).to_owned(),
        };
        effects.push(Effect::Announce(text));
    }
    if changed && let State::FellBack { mode, reason, .. } = next {
        effects.push(Effect::Log(format!("text rendering: {} draws as {mode:?}: {reason}", choice.name())));
    }
    effects
}

/// Whether text drawn in `mode` has stems thickened by font smoothing's dilation (CoreText's `On`, and the Windfoil that matches it): what the terminal's `Auto` follows, so the grid
/// weighs what the labels beside it do.
pub fn thickens(mode: FontSmoothing) -> bool {
    mode.pipeline().dilate
}

/// The window's one call a frame: what the saved `choice` comes to on this machine. A choice that is not the one the state holds is a pick (the Settings row, the palette, a
/// hand edit of the file: each says which it is in a toast); the same one is a poll, which is quiet unless what the machine can draw has changed. Returns the mode to hand to
/// `Tx::set_font_smoothing`, only when it is not the one already drawn (the first call returns the first), and what to do (`Effect`).
pub fn poll(state: &mut State, choice: TextRenderer, facts: Facts) -> (Option<FontSmoothing>, Vec<Effect>) {
    let picked = matches!(*state, State::Applied { choice: held, .. } | State::FellBack { choice: held, .. } if held != choice);
    if !picked && resolve(choice, facts) == *state {
        return (None, Vec::new());
    }
    let effects = step(state, if picked { Event::Pick { choice, facts } } else { Event::Poll { choice, facts } });
    (Some(state.mode(facts.system)), effects)
}

/// [`poll`] for a window: the mode goes to `tx` when it changed, unless the run was started with `--font-smoothing MODE` (rune's own flag, for measuring and proofs), which draws
/// that mode whatever the setting says. The effects are the caller's (a toast, a line of log).
pub fn apply(state: &mut State, choice: TextRenderer, tx: &mut rune::Tx) -> Vec<Effect> {
    static FORCED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    let forced = *FORCED.get_or_init(|| std::env::args().any(|a| a == "--font-smoothing"));
    let (mode, effects) = poll(state, choice, Facts::here());
    if let Some(mode) = mode.filter(|_| !forced) {
        tx.set_font_smoothing(mode);
    }
    effects
}

#[cfg(test)]
#[path = "rendering_tests.rs"]
mod tests;
