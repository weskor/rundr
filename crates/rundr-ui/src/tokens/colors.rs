//! The colour roles, and the one function that makes a colour readable: [`ensure`].
//!
//! A theme's palette gives a hue for each status and accent, and three greys for text. Some of them do not reach 4.5:1 as WORDS on the theme's grounds (`#808080` on white is 3.95:1,
//! the success green of a light theme 3.6 to 4.4). Where a theme's palette becomes the window's roles (`theme::pal`, `theme::kit`) the three text inks are moved, and each hue
//! gets a second role for words, so that a caller names what it draws and cannot pick the wrong one:
//!
//! |You draw|Take|
//! |---|---|
//! |a dot, a ring, an icon, a bar, a fill, a border|`success`, `warning`, `danger`, `info`, `accent`, `interactive` (the theme's own hue)|
//! |words in that hue (`+12`, "Live", an error line, a link)|`success_text`, `warning_text`, `danger_text`, `info_text`, `accent_text`, `interactive_text`|
//! |words: the three steps|`text` is the thing itself, `muted` is what a person needs to read about it (a count or a status they act on), `faint` is what may be skipped (a placeholder, a separator, a caption under a row); each 4.5:1 on `base` and on `deep`|
//! |secondary words on a hovered, pressed, selected or lit row, a raised layer|`Colors::muted_on(surface, ground)`: `muted` moved the least that reads 4.5:1 on that surface, never brighter than `text`; a shared piece takes an [`On`] and calls `Colors::dim(on)`|
//! |words in a hue on a raised layer or a wash|`Colors::words_on(hue, surface, ground)`: the `*_text` form moved the least that reads 4.5:1 there (the `*_text` forms read on `base` and `deep` only: moving them to read on the layers too would grey onedarkpro's blue by 67 in a channel)|
//!
//! **A word is never drawn in a raw hue** (`success`, `warning`, `danger`, `info`, `accent`, `interactive`): the `leftovers` guardrail counts every call that does.
//!
//! Every text role reaches 4.5:1 on `base` and on `deep` (the muted ink on a surface on its own surface); `docs/design-system.md` ("Colour") says it in prose and `tests` below hold it for all 47 themes in both halves.

use opencode_ui::palette::{Pal, flat};
use rune::Color;
use std::sync::Mutex;

use crate::theme::{BLACK, WHITE, contrast};

/// The ink of the least change from `ink` toward `toward` that reaches `ratio`:1 on every `(surface, ratio)` of `on`; `ink` itself when it already does, `toward` when
/// nothing short of it does. The change is a mix in sRGB, a 32nd of the way at a time and then bisected in five halvings (to 1/1024), judged on the bytes the ink is drawn in. A surface
/// must be opaque (`flat` an alpha wash over what lies under it first).
pub fn ensure_all(ink: Color, toward: Color, on: &[(Color, f64)]) -> Color {
    let reaches = |c: Color| on.iter().all(|(surface, ratio)| contrast(c, *surface) >= *ratio);
    if reaches(ink) {
        return ink;
    }
    if !reaches(toward) {
        return toward;
    }
    let at = |t: f32| opencode_ui::palette::over(ink, toward, t);
    let (mut lo, mut hi) = (0.0_f32, 1.0_f32);
    for i in 1..=32 {
        let t = i as f32 / 32.0;
        if reaches(at(t)) {
            (lo, hi) = ((i - 1) as f32 / 32.0, t);
            break;
        }
    }
    for _ in 0..5 {
        let mid = (lo + hi) / 2.0;
        if reaches(at(mid)) { hi = mid } else { lo = mid }
    }
    at(hi)
}

/// [`ensure_all`] for one surface: `ink` moved toward `toward` (the theme's `text`) by the least amount that reaches `ratio`:1 on `on`.
pub fn ensure(ink: Color, on: Color, ratio: f64, toward: Color) -> Color {
    ensure_all(ink, toward, &[(on, ratio)])
}

/// The least ratio between two of the three text inks (`text` over `muted`, `muted` over `faint`) where `text` leaves room for it.
pub const STEP: f64 = 1.15;

/// The ink of the least change from `ink` toward `down` that brings its contrast on every `(surface, most)` of `on` to `most` or under; `ink` itself when it is. The mirror of
/// [`ensure_all`], for an ink that is too near `text` to be told from it. `down` when nothing short of it does.
pub fn ease_all(ink: Color, down: Color, on: &[(Color, f64)]) -> Color {
    let fits = |c: Color| on.iter().all(|(surface, most)| contrast(c, *surface) <= *most);
    if fits(ink) {
        return ink;
    }
    if !fits(down) {
        return down;
    }
    let at = |t: f32| opencode_ui::palette::over(ink, down, t);
    let (mut lo, mut hi) = (0.0_f32, 1.0_f32);
    for i in 1..=32 {
        let t = i as f32 / 32.0;
        if fits(at(t)) {
            (lo, hi) = ((i - 1) as f32 / 32.0, t);
            break;
        }
    }
    for _ in 0..5 {
        let mid = (lo + hi) / 2.0;
        if fits(at(mid)) { hi = mid } else { lo = mid }
    }
    at(hi)
}

/// How far from its ground the hover wash is on `deep`, at least, in every theme, dark and light: the least a person sees a row or a button take the pointer on the titlebar and the footer. OpenCode's light `hover` is
/// 4 % of the ink, 1.08:1, and a dark one on the near-black `deep` is as near.
pub const HOVER_MIN: f64 = 1.12;

/// The same for a dark theme: its wash is white over a near-black ground, so a step less already shows; and the selected wash is made a step over it, which the words on a selected row (the diff tree's
/// modified ink) must still read on (`scripts/guardrails.sh contrast`).
pub const HOVER_MIN_DARK: f64 = 1.12;

/// The wash under the pointer (`hover`) for a palette: the theme's own, and at least [`HOVER_MIN`] over `deep`. The selected wash ([`selected_wash`]) is made after it, so it stays a [`STEP`] over it.
pub fn hover_wash(p: &Pal) -> Color {
    let mut hover = p.hover;
    // A wash past a fifth of the ink is a fill, not a wash: it stops there.
    let least = if p.dark { HOVER_MIN_DARK } else { HOVER_MIN };
    while contrast(flat(hover, p.bg_deep), p.bg_deep) < least && hover.a < 0.2 {
        hover.a += 0.004;
    }
    hover
}

/// The selected row's wash (`pressed`) for a palette: the theme's own where it can be told from the wash of a row under the pointer (`hover`), else made stronger by the least that can.
/// Laid over `base`, `deep` and `layer1`, `pressed` is at least [`STEP`] times `hover` in contrast, so a hovered row beside the selected one never looks chosen. A theme's two washes are
/// about 1.09:1 apart in OpenCode's tokens (4 % and 8 % of the ink in light), which a person cannot see between two rows.
pub fn selected_wash(p: &Pal) -> Color {
    let apart = |pressed: Color| [p.bg_base, p.bg_deep, p.layer1].iter().all(|g| contrast(flat(pressed, *g), flat(p.hover, *g)) >= STEP);
    let mut pressed = p.pressed;
    // A wash past a third of the ink is a fill, not a wash: it stops there (no theme needs it).
    while !apart(pressed) && pressed.a < 0.33 {
        pressed.a += 0.004;
    }
    pressed
}

/// The text inks of a palette as words on its two grounds: `text`, `muted`, `faint` in that order of contrast, each at least 4.5:1 on `base` and on `deep` and, on a ground where
/// `text` leaves room (`text` at least [`STEP`] twice over 4.5), each [`STEP`] times the next: `muted` is raised to that, or lowered toward `faint` when it is nearer `text`.
/// Returns them as `(text, muted, faint)`.
pub fn text_steps(p: &Pal) -> (Color, Color, Color) {
    let grounds = [p.bg_base, p.bg_deep];
    let on = |ratio: f64| grounds.map(|g| (g, ratio));
    let text = ensure_all(p.text, if p.dark { WHITE } else { BLACK }, &on(4.5));
    // Where `text` has room for two steps over 4.5, the ink below it is at most `text` over that many steps.
    let caps = |steps: f64| -> Vec<(Color, f64)> {
        grounds.iter().filter(|g| contrast(text, **g) >= 4.5 * STEP * STEP).map(|g| (*g, contrast(text, *g) / steps)).collect()
    };
    let faint = ensure_all(p.faint, text, &on(4.5));
    let faint = ease_all(faint, p.bg_base, &caps(STEP * STEP));
    let muted_on = grounds.map(|g| (g, (contrast(faint, g) * STEP).min(contrast(text, g) / STEP).max(4.5)));
    let muted = ensure_all(p.muted, text, &muted_on);
    let muted = ease_all(muted, faint, &caps(STEP));
    (text, muted, faint)
}

/// `hue` as words in palette `p`: moved toward its `text` until it reads 4.5:1 on `base` and on `deep`. On a raised layer or a wash it is [`Colors::words_on`].
pub(crate) fn as_words(hue: Color, p: &Pal) -> Color {
    ensure_all(hue, p.text, &[p.bg_base, p.bg_deep].map(|g| (g, 4.5)))
}

/// What secondary words sit on, other than `base` and `deep` themselves: an alpha wash or a raised layer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Surface {
    /// Under the pointer: a row, a tab, a ghost button.
    Hover,
    /// Pressed, or the selected row, or the active titlebar tab.
    Pressed,
    /// The keyboard-lit row of a list.
    Lit,
    Layer1,
    Layer2,
}

impl Surface {
    pub const ALL: [Surface; 5] = [Surface::Hover, Surface::Pressed, Surface::Lit, Surface::Layer1, Surface::Layer2];
}

/// What a [`Surface`] is laid over.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ground {
    Base,
    Deep,
    Layer1,
}

impl Ground {
    pub const ALL: [Ground; 3] = [Ground::Base, Ground::Deep, Ground::Layer1];
}

/// What a piece's dim words sit on, which the piece must know to choose their ink ([`Colors::dim`]): the plain card (`base`, `deep`), the default, or a [`Surface`] over a [`Ground`].
/// A shared piece takes this as a parameter (`.on(On::LAYER1)`) and picks its own ink, so a caller never chooses the dim ink for it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum On {
    /// `base` or `deep`: the dim ink is `muted`.
    #[default]
    Card,
    /// A wash or a raised layer, over what lies under it.
    Surface(Surface, Ground),
}

impl On {
    /// `layer1` on a card: a menu, a dialog, a toast, a settings group.
    pub const LAYER1: On = On::Surface(Surface::Layer1, Ground::Base);
    /// `layer2` on a card: the active panel tab, a selected segment.
    pub const LAYER2: On = On::Surface(Surface::Layer2, Ground::Base);
    /// A row under the pointer on a card.
    pub const HOVER: On = On::Surface(Surface::Hover, Ground::Base);
    /// The selected row on a card.
    pub const PRESSED: On = On::Surface(Surface::Pressed, Ground::Base);
    /// The keyboard-lit row of a list that sits on `layer1` (the palette, a menu).
    pub const LIT: On = On::Surface(Surface::Lit, Ground::Layer1);

    /// The surface one layer up from this one, for a piece that fills itself (a command block on a dialog's `layer1` is `layer2`). A card has `layer1` over it; `layer1` has `layer2`; a
    /// wash or `layer2` has nothing above it and stays.
    pub fn raised(self) -> On {
        match self {
            On::Card => On::LAYER1,
            On::Surface(Surface::Layer1, g) => On::Surface(Surface::Layer2, g),
            other => other,
        }
    }
}

/// The six hues words can be drawn in as `Colors::*_text`; [`Colors::words_on`] takes one for a surface that is not `base` or `deep`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hue {
    Success,
    Warning,
    Danger,
    Info,
    Accent,
    Interactive,
}

impl Hue {
    pub const ALL: [Hue; 6] = [Hue::Success, Hue::Warning, Hue::Danger, Hue::Info, Hue::Accent, Hue::Interactive];
}

/// The muted-on ink on `surface`: `muted` moved toward `text` the least that reads 4.5:1 there, never brighter than `text` (where `text` itself does not read on the surface, `text`),
/// and, where `text` leaves room for [`STEP`], at most `text` over that (so the two are told apart).
fn muted_ink(text: Color, muted: Color, surface: Color) -> Color {
    let top = contrast(text, surface);
    let ink = ensure(muted, surface, 4.5, text);
    if contrast(ink, surface) > top {
        return text;
    }
    if top >= 4.5 * STEP { ease_all(ink, surface, &[(surface, top / STEP)]) } else { ink }
}

/// The colour roles of the theme in force in one appearance, by OpenCode's `Pal` names (`palette.rs:437-477`). Nothing else of the `Pal` is a role a view may name.
#[derive(Clone, Copy, Debug)]
pub struct Colors {
    /// `bg_deep`: the window, the titlebar, the sidebar and the seams between cards.
    pub deep: Color,
    /// `bg_base`: every card, the headers inside one, the terminal's ground.
    pub base: Color,
    /// `layer1`: a raised control on a card (menus, dialogs, toasts, settings groups, the segmented track).
    pub layer1: Color,
    /// `layer2`: the one active panel tab, a launcher card's hover, the selected segment, a skeleton bar.
    pub layer2: Color,
    /// `layer3`: keycaps, a progress track.
    pub layer3: Color,
    /// `layer4`: the grey primary button.
    pub layer4: Color,
    /// An alpha wash: every row, tab and ghost button under the pointer.
    pub hover: Color,
    /// An alpha wash: a press, the selected row, the active titlebar tab.
    pub pressed: Color,
    /// A keyboard-lit list row (palette, menus).
    pub row_active: Color,
    /// An alpha rule, drawn 0.5 pt: under headers, between sidebar sections, the titlebar divider.
    pub border_muted: Color,
    /// An alpha edge, drawn 0.5 pt: an inner card that is not raised (a code block, a launcher card).
    pub border: Color,
    /// A hovered edge, the scrollbar thumb under the pointer, an empty checkbox.
    pub border_strong: Color,
    /// Words: 4.5:1 on `base` and on `deep` in every theme.
    pub text: Color,
    /// Secondary words: 4.5:1 on `base` and on `deep`, 1.25 times `faint` where the theme allows.
    pub muted: Color,
    /// The quietest words (a count, a placeholder, a hint): 4.5:1 on `base` and on `deep`. Information is never `faint`: it is for decoration, placeholders and separators.
    pub faint: Color,
    pub icon: Color,
    pub icon_muted: Color,
    pub icon_faint: Color,
    /// The theme's accent as a dot, a ring, an icon (the unread dot, the done mark). Words in it: [`Colors::accent_text`].
    pub accent: Color,
    /// The drop line while dragging, a gutter `+`.
    pub interactive: Color,
    /// The keyboard focus ring, never a selection.
    pub focus: Color,
    /// The theme's success hue as a dot, an icon, a bar, a fill. Words in it: [`Colors::success_text`].
    pub success: Color,
    pub warning: Color,
    pub danger: Color,
    pub info: Color,
    /// Behind modal dialogs.
    pub scrim: Color,
    /// Behind a destructive confirm.
    pub dim: Color,
    /// Text selection: the accent at 30 %.
    pub selection: Color,
    /// A control floating over scrolling content: `base` at 92 % (the backdrop blur is the element's).
    pub frost: Color,
    /// `success` as WORDS: moved toward `text` until it reads 4.5:1 on `base` and on `deep`. The `+N` of a count, a "Live" or "Added" label.
    pub success_text: Color,
    /// `warning` as words.
    pub warning_text: Color,
    /// `danger` as words: the `\u{2212}N` of a count, an error line.
    pub danger_text: Color,
    /// `info` as words.
    pub info_text: Color,
    /// `accent` as words: a link, the done word.
    pub accent_text: Color,
    /// `interactive` as words.
    pub interactive_text: Color,
    /// Secondary words on a wash or a raised layer, by [`Colors::muted_on`]: `muted` moved the least it must to read 4.5:1 on that surface, never brighter than `text`.
    muted_over: [[Color; 3]; 5],
    /// A hue's words on a wash or a raised layer, by [`Colors::words_on`].
    words_over: [[[Color; 3]; 5]; 6],
}

impl Colors {
    /// The roles of `p`. `p` is a palette `theme::pal` made: its `text`, `muted` and `faint` are already the readable ones.
    pub fn of(p: &Pal) -> Colors {
        let words = |hue: Color| as_words(hue, p);
        let mut c = Colors {
            deep: p.bg_deep,
            base: p.bg_base,
            layer1: p.layer1,
            layer2: p.layer2,
            layer3: p.layer3,
            layer4: p.q.layer4,
            hover: p.hover,
            pressed: p.pressed,
            row_active: p.row_active,
            border_muted: p.border_muted,
            border: p.border,
            border_strong: p.q.border_strong,
            text: p.text,
            muted: p.muted,
            faint: p.faint,
            icon: p.icon,
            icon_muted: p.icon_muted,
            icon_faint: p.icon_faint,
            accent: p.accent,
            interactive: p.interactive,
            focus: p.v2.border_focus,
            success: p.success,
            warning: p.warning,
            danger: p.danger,
            info: p.info,
            scrim: p.scrim,
            dim: p.dim,
            selection: p.selection,
            frost: p.frost,
            success_text: words(p.success),
            warning_text: words(p.warning),
            danger_text: words(p.danger),
            info_text: words(p.info),
            accent_text: words(p.accent),
            interactive_text: words(p.interactive),
            muted_over: [[p.muted; 3]; 5],
            words_over: [[[p.text; 3]; 5]; 6],
        };
        for (i, surface) in Surface::ALL.into_iter().enumerate() {
            for (j, ground) in Ground::ALL.into_iter().enumerate() {
                let on = c.surface(surface, ground);
                c.muted_over[i][j] = muted_ink(p.text, p.muted, on);
                for hue in Hue::ALL {
                    // From the words that read on `base` and `deep`, so it is never less readable than they are; where `text` itself does not read on the surface, `text`.
                    c.words_over[hue as usize][i][j] = ensure(c.words(hue), on, 4.5, p.text);
                }
            }
        }
        c
    }
}

impl Colors {
    /// The opaque colour `surface` is when laid over `ground`.
    pub fn surface(&self, surface: Surface, ground: Ground) -> Color {
        let under = match ground {
            Ground::Base => self.base,
            Ground::Deep => self.deep,
            Ground::Layer1 => self.layer1,
        };
        let on = match surface {
            Surface::Hover => self.hover,
            Surface::Pressed => self.pressed,
            Surface::Lit => self.row_active,
            Surface::Layer1 => self.layer1,
            Surface::Layer2 => self.layer2,
        };
        flat(on, under)
    }

    /// The muted-on ink for secondary words on `surface` laid over `ground` (a selected row's path and count, a lit row's description, a menu item's keys, a caption on `layer2`):
    /// the one muted-on ink there is on a wash. It is `muted`, moved the least it must to read 4.5:1 on THAT surface and never brighter than `text`; on a plain card take `muted` itself.
    pub fn muted_on(&self, surface: Surface, ground: Ground) -> Color {
        self.muted_over[surface as usize][ground as usize]
    }

    /// The dim ink for words on `on`: `muted` on a plain card, [`Colors::muted_on`] on a wash or a raised layer. What a shared piece calls with the `On` it was given.
    pub fn dim(&self, on: On) -> Color {
        match on {
            On::Card => self.muted,
            On::Surface(surface, ground) => self.muted_on(surface, ground),
        }
    }

    /// `hue` as words on `base` and `deep`: `success_text` and the others.
    pub fn words(&self, hue: Hue) -> Color {
        match hue {
            Hue::Success => self.success_text,
            Hue::Warning => self.warning_text,
            Hue::Danger => self.danger_text,
            Hue::Info => self.info_text,
            Hue::Accent => self.accent_text,
            Hue::Interactive => self.interactive_text,
        }
    }

    /// `hue` as words on `surface` laid over `ground` (an error line in a dialog, a "Live" in a menu): the least move of [`Colors::words`] toward `text` that reads 4.5:1 there. The `*_text`
    /// forms read only on `base` and `deep`; on `layer1`, `layer2` or a wash take this. Where `text` itself does not read on the surface (a few dark themes on a pressed or lit row) it is `text`.
    pub fn words_on(&self, hue: Hue, surface: Surface, ground: Ground) -> Color {
        self.words_over[hue as usize][surface as usize][ground as usize]
    }
}

/// The roles of the theme in force, in an appearance. Made once for each palette and kept for the run (a reference, not a copy: a call costs a lock and a short scan, nothing is
/// copied), because the text forms and the wash inks are searched for, not read.
pub fn colors(dark: bool) -> &'static Colors {
    static KEPT: Mutex<Vec<(usize, &'static Colors)>> = Mutex::new(Vec::new());
    let p = crate::theme::pal(dark);
    let key = std::ptr::from_ref(p) as usize;
    let mut kept = KEPT.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, c)) = kept.iter().find(|(k, _)| *k == key) {
        return c;
    }
    let c: &'static Colors = Box::leak(Box::new(Colors::of(p)));
    kept.push((key, c));
    c
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme;
    use opencode_ui::themes;

    fn rgb(hex: &str) -> Color {
        theme::hex(hex).expect("a colour")
    }

    /// `ensure`: unchanged when it reads, else the least step toward the ink that does; the table is the contract.
    #[test]
    fn ensure_moves_an_ink_only_as_far_as_the_ratio_needs() {
        let (white, black) = (rgb("#ffffff"), rgb("#000000"));
        // (ink, on, ratio, toward)
        let cases: [(&str, Color, f64, Color); 6] = [
            ("#767676", white, 4.5, black),          // 4.54:1 already: unchanged
            ("#808080", white, 4.5, black),          // 3.95:1: a little darker
            ("#808080", white, 4.5, white),          // nothing toward white reaches: it is `toward`
            ("#0dbe4e", white, 4.5, black),          // a bright green: darker, its hue kept
            ("#808080", rgb("#161616"), 4.5, white), // already 4.58:1 on the dark card
            ("#ffffff", white, 4.5, black),          // white on white: as far as the ratio needs
        ];
        for (ink, on, ratio, toward) in cases {
            let got = ensure(rgb(ink), on, ratio, toward);
            if contrast(toward, on) >= ratio {
                assert!(contrast(got, on) >= ratio, "{ink} on {} reaches {ratio}: {}", on.hex(), got.hex());
                // The least: a step back toward the ink (a 32nd of the way, a hundredth) no longer reaches, unless it did not move.
                if got.hex() != rgb(ink).hex() {
                    let back = opencode_ui::palette::over(got, rgb(ink), 0.02);
                    assert!(contrast(back, on) < ratio || back.hex() == got.hex(), "{ink}: {} is not the least", got.hex());
                }
            } else {
                assert_eq!(got.hex(), toward.hex(), "{ink}: nothing toward it reaches, so it is `toward`");
            }
        }
        assert_eq!(ensure(rgb("#767676"), white, 4.5, black).hex(), rgb("#767676").hex(), "an ink that reads is returned as it is");
        assert_eq!(ensure(rgb("#808080"), rgb("#161616"), 4.5, white).hex(), rgb("#808080").hex());
    }

    /// Two surfaces at once: the least step that reaches both, not the first one's.
    #[test]
    fn ensure_all_reaches_every_surface() {
        let (white, black) = (rgb("#ffffff"), rgb("#000000"));
        let on = [(white, 4.5), (rgb("#d0d0d0"), 4.5)];
        let got = ensure_all(rgb("#808080"), black, &on);
        assert!(on.iter().all(|(s, r)| contrast(got, *s) >= *r), "{}", got.hex());
        assert!(contrast(got, white) > contrast(ensure(rgb("#808080"), white, 4.5, black), white), "the darker surface asks for more");
    }

    /// Every theme, both halves, both code colourings. Each text role is 4.5:1 on `base` and on `deep`; the three steps keep their order and are `STEP` apart on a ground where `text`
    /// leaves room (`text` at least `STEP` twice over 4.5); and the muted ink on a surface of every surface reads 4.5:1 on it, is never brighter than `text`, is `muted` itself where `muted` already
    /// does, and is told from `text` by `STEP` where `text` leaves room. Where there is no room the test prints the halves; where `text` itself does not read on a wash it prints those.
    #[test]
    fn every_text_role_reads_where_it_is_drawn_in_every_theme() {
        let mut worst: Vec<(f64, String)> = Vec::new();
        let mut failures: Vec<String> = Vec::new();
        let mut no_room: Vec<String> = Vec::new();
        let mut text_short: Vec<String> = Vec::new();
        let mut order: Vec<(f64, String)> = Vec::new();
        for pierre in [true, false] {
            theme::set_code_colors(pierre);
            for t in themes::all().iter() {
                theme::set_color_theme(&t.id);
                for dark in [true, false] {
                    let half = format!("{} {}{}", t.id, if dark { "dark" } else { "light" }, if pierre { "" } else { " (theme code colours)" });
                    let c = colors(dark);
                    let roles = [
                        ("text", c.text), ("muted", c.muted), ("faint", c.faint), ("success_text", c.success_text), ("warning_text", c.warning_text),
                        ("danger_text", c.danger_text), ("info_text", c.info_text), ("accent_text", c.accent_text), ("interactive_text", c.interactive_text),
                    ];
                    for (name, ink) in roles {
                        for (surface, on) in [("base", c.base), ("deep", c.deep)] {
                            let r = contrast(ink, on);
                            worst.push((r, format!("{half} {name} on {surface}: {r:.2}")));
                            if r < 4.5 {
                                failures.push(format!("{half} {name} on {surface}: {r:.2}"));
                            }
                        }
                    }
                    // The words of a hue on every surface read 4.5:1 through `words_on`, wherever `text` itself does (where it does not, the word is `text` and nothing reads better).
                    for hue in Hue::ALL {
                        for surface in Surface::ALL {
                            for ground in Ground::ALL {
                                let on = c.surface(surface, ground);
                                let (ink, top) = (c.words_on(hue, surface, ground), contrast(c.text, on));
                                let r = contrast(ink, on);
                                worst.push((r, format!("{half} words_on {hue:?} {surface:?} over {ground:?}: {r:.2}")));
                                if r < 4.5 && top >= 4.5 {
                                    failures.push(format!("{half} words_on {hue:?} on {surface:?} over {ground:?}: {r:.2}"));
                                }
                                if contrast(c.words(hue), on) >= 4.5 && ink.hex() != c.words(hue).hex() {
                                    failures.push(format!("{half} words_on {hue:?} on {surface:?} over {ground:?} moved though the text form reads"));
                                }
                            }
                        }
                    }
                    // What the `contrast` guardrail held before this test took the window's words over, each at the floor it held it to: `muted` on `layer1` and `layer2` (3.0), `faint` on `layer1` (2.0), and the
                    // description of a command on the palette's lit row (3.0), which is the muted-on ink there (the raw `muted` is never drawn on a lit row). A hue's words on `layer1` (the accent, 4.5 before, and the status
                    // hues, 3.0) are `words_on` above, 4.5 where `text` reads; the floor under it, where `text` does not, is 3.0.
                    let lit = c.surface(Surface::Lit, Ground::Layer1);
                    let old = [
                        ("muted on layer1", c.muted, c.layer1, 3.0),
                        ("muted on layer2", c.muted, c.layer2, 3.0),
                        ("faint on layer1", c.faint, c.layer1, 2.0),
                        ("the palette's description on its lit row", c.muted_on(Surface::Lit, Ground::Layer1), lit, 3.0),
                    ]
                    .into_iter()
                    .chain(Hue::ALL.into_iter().map(|hue| ("a hue's words on layer1", c.words_on(hue, Surface::Layer1, Ground::Base), c.layer1, 3.0)));
                    for (what, ink, on, floor) in old {
                        let r = contrast(ink, on);
                        worst.push((r, format!("{half} {what}: {r:.2}")));
                        if r < floor {
                            failures.push(format!("{half} {what}: {r:.2}, the guardrail held it to {floor}"));
                        }
                    }
                    let mut roomless = false;
                    for (ground, g) in [("base", c.base), ("deep", c.deep)] {
                        let (a, b, f) = (contrast(c.text, g), contrast(c.muted, g), contrast(c.faint, g));
                        order.push((a / f, format!("{half} text/muted/faint on {ground}: {a:.2} {b:.2} {f:.2}")));
                        if a < b || b < f {
                            failures.push(format!("{half} the order text>muted>faint is broken on {ground}: {a:.2} {b:.2} {f:.2}"));
                        }
                        if a >= 4.5 * STEP * STEP {
                            if a / b < STEP - 1e-3 || b / f < STEP - 1e-3 {
                                failures.push(format!("{half} on {ground}: text {a:.2}, muted {b:.2}, faint {f:.2} are not {STEP} apart"));
                            }
                        } else {
                            roomless = true;
                        }
                    }
                    if roomless {
                        no_room.push(half.clone());
                    }
                    for surface in Surface::ALL {
                        for ground in Ground::ALL {
                            let on = c.surface(surface, ground);
                            let (dim, top) = (c.muted_on(surface, ground), contrast(c.text, on));
                            let (r, muted) = (contrast(dim, on), contrast(c.muted, on));
                            let at = format!("{half} muted_on {surface:?} over {ground:?}: {r:.2} (text {top:.2}, muted {muted:.2})");
                            worst.push((r.min(top), at.clone()));
                            if r > top + 1e-9 {
                                failures.push(format!("{at}: brighter than text"));
                            }
                            if top < 4.5 {
                                text_short.push(format!("{half} {surface:?} over {ground:?}: text {top:.2}"));
                            } else if r < 4.5 {
                                failures.push(format!("{at}: does not read"));
                            }
                            if top >= 4.5 * STEP && top / r < STEP - 1e-3 {
                                failures.push(format!("{at}: not {STEP} from text"));
                            }
                            // The least move: `muted` itself where it reads and is not too near `text`.
                            if muted >= 4.5 && (top < 4.5 * STEP || top / muted >= STEP) && dim.hex() != c.muted.hex() {
                                failures.push(format!("{at}: moved though muted reads"));
                            }
                        }
                    }
                }
            }
        }
        theme::set_code_colors(true);
        worst.sort_by(|a, b| a.0.total_cmp(&b.0));
        eprintln!("the five lowest ratios of all text roles and muted-on inks:\n  {}", worst.iter().take(5).map(|w| w.1.clone()).collect::<Vec<_>>().join("\n  "));
        order.sort_by(|a, b| a.0.total_cmp(&b.0));
        eprintln!("the narrowest text-to-faint spans:\n  {}", order.iter().take(3).map(|w| w.1.clone()).collect::<Vec<_>>().join("\n  "));
        no_room.sort();
        no_room.dedup();
        eprintln!("{} theme halves where text has no room for {STEP} between its three steps on one ground (muted and faint keep 4.5:1 and their order there): {}", no_room.len(), no_room.join(", "));
        eprintln!("{} (theme half, surface) where text itself is under 4.5:1 (the muted ink on a surface is text there): {}", text_short.len(), text_short.join("; "));
        assert!(failures.is_empty(), "{} failures:\n{}", failures.len(), failures.join("\n"));
    }

    /// A hovered row beside the selected one must not look chosen: in every theme, on every ground a list sits on, the selected wash is a step over the hover wash, and it stays a wash.
    #[test]
    fn the_selected_wash_is_told_from_the_hover_wash_in_every_theme() {
        let mut failures: Vec<String> = Vec::new();
        let mut most = 0.0_f32;
        for t in themes::all().iter() {
            theme::set_color_theme(&t.id);
            for dark in [true, false] {
                let c = colors(dark);
                most = most.max(c.pressed.a);
                for ground in Ground::ALL {
                    let (hover, pressed) = (c.surface(Surface::Hover, ground), c.surface(Surface::Pressed, ground));
                    let r = contrast(pressed, hover);
                    if r < STEP {
                        failures.push(format!("{} {} {ground:?}: {r:.3}", t.id, if dark { "dark" } else { "light" }));
                    }
                }
            }
        }
        assert!(failures.is_empty(), "{} theme grounds where selected is not a step over hover:\n{}", failures.len(), failures.join("\n"));
        assert!(most < 0.2, "the strongest selected wash is {most:.3} of the ink: a wash, not a fill");
    }

    /// The wash under the pointer shows on the titlebar and the footer (`deep`) in every theme, dark and light, and the selected wash is still a step over it (the test above).
    #[test]
    fn the_hover_wash_shows_on_deep_in_every_theme_dark_and_light() {
        let mut failures: Vec<String> = Vec::new();
        for t in themes::all().iter() {
            theme::set_color_theme(&t.id);
            for dark in [true, false] {
                let c = colors(dark);
                let r = contrast(flat(c.hover, theme::pal(dark).bg_deep), theme::pal(dark).bg_deep);
                if r < if dark { HOVER_MIN_DARK } else { HOVER_MIN } {
                    failures.push(format!("{} {}: {r:.3}", t.id, if dark { "dark" } else { "light" }));
                }
            }
        }
        assert!(failures.is_empty(), "{} theme halves where the hover wash is under {HOVER_MIN}:1 (light) or {HOVER_MIN_DARK}:1 (dark) on deep:\n{}", failures.len(), failures.join("\n"));
    }
}
