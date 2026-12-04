//! Text rendering's machine, and what the default draws on each kind of machine. The machine is told what the system's smoothing is and what the renderer can draw
//! (`Facts`), so a Mac, Windows and a GPU with no outline shader are all stood in for here.

use super::*;
use rundr_testkit::machine_table::{self, Spec, outcome};

fn all_yes(_: FontSmoothing) -> SmoothingSupport {
    SmoothingSupport::Yes
}

/// A renderer that cannot build the outline shader: what is drawn from outlines is filled by the CPU, Slug cannot be drawn.
fn no_shader(mode: FontSmoothing) -> SmoothingSupport {
    match mode {
        FontSmoothing::Slug => SmoothingSupport::No("Slug draws on the GPU"),
        FontSmoothing::Windfoil => SmoothingSupport::Fallback("the CPU fills the masks"),
        _ => SmoothingSupport::Yes,
    }
}

const MAC: Facts = Facts { system: FontSmoothing::On, windows: false, support: all_yes };
const LINUX: Facts = Facts { system: FontSmoothing::WindfoilChromium, windows: false, support: all_yes };
const WINDOWS: Facts = Facts { system: FontSmoothing::WindfoilChromium, windows: true, support: all_yes };
const LINUX_NO_SHADER: Facts = Facts { system: FontSmoothing::WindfoilChromium, windows: false, support: no_shader };

#[test]
fn the_default_draws_without_font_smoothing_where_the_system_has_it_on_and_as_rune_does_elsewhere() {
    // The Mac: CoreText's stem thickening is the system's own, and OpenCode's default is the text without it.
    assert_eq!(default_mode(FontSmoothing::On), FontSmoothing::Off);
    assert_eq!(default_mode(FontSmoothing::WindfoilChromium), FontSmoothing::WindfoilChromium);
    assert_eq!(default_mode(FontSmoothing::Off), FontSmoothing::Off, "a system that never thickens is left as it is");
    // What the window is told on each machine, with nothing chosen.
    for (facts, want) in [(MAC, FontSmoothing::Off), (LINUX, FontSmoothing::WindfoilChromium), (WINDOWS, FontSmoothing::WindfoilChromium)] {
        assert_eq!(TextRenderer::default().mode(facts), want);
        assert_eq!(resolve(TextRenderer::Default, facts), State::Applied { choice: TextRenderer::Default, mode: want });
        assert_eq!(State::Unapplied.mode(facts.system), want, "before the first poll the window already draws the default");
    }
    // What is chosen is drawn as it is chosen, on a Mac too.
    assert_eq!(resolve(TextRenderer::RetinaLike, MAC), State::Applied { choice: TextRenderer::RetinaLike, mode: FontSmoothing::On }, "the thickening is one pick away");
    assert_eq!(resolve(TextRenderer::WindfoilMac, MAC), State::Applied { choice: TextRenderer::WindfoilMac, mode: FontSmoothing::Windfoil });
    assert_eq!(TextRenderer::Default.label(MAC), "Default (antialiased)");
    assert_eq!(TextRenderer::Default.label(LINUX), "Default (Windfoil, Chromium weight)");
}

#[test]
fn the_terminals_auto_thickens_where_the_window_does_and_so_not_on_a_mac_by_default() {
    // Auto is "what the window's mode does": the default on a Mac is the text without font smoothing, so the grid is plain beside plain labels.
    assert!(!thickens(TextRenderer::Default.mode(MAC)));
    assert!(!thickens(TextRenderer::Default.mode(LINUX)));
    // One pick away on a Mac, the thickened text: the grid follows it.
    assert!(thickens(TextRenderer::RetinaLike.mode(MAC)));
    assert!(thickens(TextRenderer::WindfoilMac.mode(LINUX)));
    assert!(!thickens(TextRenderer::WindfoilChromium.mode(LINUX)));
}

#[test]
fn a_choice_this_machine_cannot_draw_says_why_and_draws_the_default_and_a_poll_notices_when_that_changes() {
    // ClearType is Windows' own.
    assert_eq!(resolve(TextRenderer::ClearType, LINUX), State::FellBack { choice: TextRenderer::ClearType, mode: FontSmoothing::WindfoilChromium, reason: "Windows only" });
    assert_eq!(resolve(TextRenderer::ClearType, MAC), State::FellBack { choice: TextRenderer::ClearType, mode: FontSmoothing::Off, reason: "Windows only" }, "the default of a Mac is drawn in its place");
    assert_eq!(resolve(TextRenderer::ClearType, WINDOWS), State::Applied { choice: TextRenderer::ClearType, mode: FontSmoothing::ClearType });
    // The Chromium-like choice is DirectWrite on Windows and hinted grayscale elsewhere.
    assert_eq!(TextRenderer::ChromiumLike.mode(WINDOWS), FontSmoothing::DirectWrite);
    assert_eq!(TextRenderer::ChromiumLike.mode(LINUX), FontSmoothing::Hinted);
    // A renderer that cannot build the outline shader draws Windfoil with the CPU (as named, for a reason) and cannot draw Slug.
    assert!(matches!(resolve(TextRenderer::WindfoilMac, LINUX_NO_SHADER), State::FellBack { mode: FontSmoothing::Windfoil, .. }));
    assert!(matches!(resolve(TextRenderer::Slug, LINUX_NO_SHADER), State::FellBack { mode: FontSmoothing::WindfoilChromium, .. }));
    // The cycle of the palette skips what cannot be drawn and returns to where it began.
    let mut seen = vec![TextRenderer::Default];
    let mut at = TextRenderer::Default;
    loop {
        at = at.cycle(LINUX_NO_SHADER);
        if at == TextRenderer::Default {
            break;
        }
        seen.push(at);
        assert!(seen.len() <= TextRenderer::ALL.len(), "the cycle comes back");
    }
    assert!(!seen.contains(&TextRenderer::Slug) && !seen.contains(&TextRenderer::ClearType), "{seen:?}");
    assert!(seen.contains(&TextRenderer::WindfoilRgb) && seen.contains(&TextRenderer::HintedGpu));
}

#[test]
fn the_choice_is_saved_by_name_and_a_name_nobody_knows_is_the_default() {
    for r in TextRenderer::ALL {
        assert_eq!(TextRenderer::parse(r.name()), r);
    }
    assert_eq!(TextRenderer::parse("from-a-later-version"), TextRenderer::Default);
    assert_eq!(TextRenderer::parse(""), TextRenderer::Default);
    let s = crate::Settings::parse(r#"{"text_renderer": "windfoil-rgb"}"#).unwrap();
    assert_eq!(s.text_renderer, TextRenderer::WindfoilRgb);
    assert!(s.text().contains(r#""text_renderer": "windfoil-rgb""#));
    assert_eq!(crate::Settings::parse(r#"{"text_renderer": "no-such"}"#).unwrap().text_renderer, TextRenderer::Default, "a file is never refused for it");
    assert_eq!(crate::Settings::default().text_renderer, TextRenderer::Default);
}

#[test]
fn a_window_is_told_its_mode_once_and_again_only_when_it_changes_and_a_mac_is_told_off() {
    let mut state = State::default();
    // The first frame on a Mac: the default, drawn without font smoothing, and no toast for what nobody picked.
    assert_eq!(poll(&mut state, TextRenderer::Default, MAC), (Some(FontSmoothing::Off), vec![]));
    // Every later frame costs nothing and tells the window nothing.
    assert_eq!(poll(&mut state, TextRenderer::Default, MAC), (None, vec![]));
    // A pick (the row, the palette, the file edited) is told, and says which it is.
    let (mode, effects) = poll(&mut state, TextRenderer::RetinaLike, MAC);
    assert_eq!(mode, Some(FontSmoothing::On));
    assert_eq!(effects, vec![Effect::Announce("Retina-like (CoreText reproduction)".into())]);
    // The GPU says after its first frame that it cannot build the outline shader: the same choice now draws as the fallback, quietly, and is logged.
    let mut state = State::default();
    assert_eq!(poll(&mut state, TextRenderer::Slug, LINUX).0, Some(FontSmoothing::Slug));
    let (mode, effects) = poll(&mut state, TextRenderer::Slug, LINUX_NO_SHADER);
    assert_eq!(mode, Some(FontSmoothing::WindfoilChromium));
    assert!(matches!(effects.as_slice(), [Effect::Log(_)]), "{effects:?}");
    // Windows and Linux draw rune's own default.
    assert_eq!(poll(&mut State::default(), TextRenderer::Default, WINDOWS).0, Some(FontSmoothing::WindfoilChromium));
}

fn state_variant(s: &State) -> &'static str {
    match s {
        State::Unapplied => "Unapplied",
        State::Applied { .. } => "Applied",
        State::FellBack { .. } => "FellBack",
    }
}

fn event_variant(e: &Event) -> &'static str {
    match e {
        Event::Pick { .. } => "Pick",
        Event::Poll { .. } => "Poll",
    }
}

fn run(mut s: State, e: Event) -> String {
    let before = state_variant(&s);
    let effects = step(&mut s, e);
    outcome(before, state_variant(&s), &effects.iter().map(|e| format!("{e:?}")).collect::<Vec<_>>())
}

const SLUG_REASON: &str = "Slug draws on the GPU";

#[rustfmt::skip]
const TABLE: &[(&str, &str, &str)] = &[
    // The saved choice is the default on a Mac: applied, drawn without font smoothing.
    ("unapplied", "pick default (mac)", r#"Applied [Announce("Default (antialiased)")]"#),
    ("unapplied", "poll default (mac)", "Applied"),
    ("unapplied", "pick slug (no shader)", r#"FellBack [Announce("Slug (Slug draws on the GPU)"), Log("text rendering: slug draws as WindfoilChromium: Slug draws on the GPU")]"#),
    ("unapplied", "poll slug (no shader)", r#"FellBack [Log("text rendering: slug draws as WindfoilChromium: Slug draws on the GPU")]"#),
    ("unapplied", "pick cleartype (linux)", r#"FellBack [Announce("ClearType (Windows only)"), Log("text rendering: cleartype draws as WindfoilChromium: Windows only")]"#),
    ("unapplied", "poll windfoil (linux)", "Applied"),
    // Applied as the default on a Mac.
    ("applied default (mac)", "pick default (mac)", r#"Applied [Announce("Default (antialiased)")]"#),
    ("applied default (mac)", "poll default (mac)", "ignored"),
    ("applied default (mac)", "pick slug (no shader)", r#"FellBack [Announce("Slug (Slug draws on the GPU)"), Log("text rendering: slug draws as WindfoilChromium: Slug draws on the GPU")]"#),
    ("applied default (mac)", "poll slug (no shader)", r#"FellBack [Log("text rendering: slug draws as WindfoilChromium: Slug draws on the GPU")]"#),
    ("applied default (mac)", "pick cleartype (linux)", r#"FellBack [Announce("ClearType (Windows only)"), Log("text rendering: cleartype draws as WindfoilChromium: Windows only")]"#),
    ("applied default (mac)", "poll windfoil (linux)", "ignored"), // another choice, still applied: the window is told the new mode
    // The choice fell back: it says so again when it is picked again, and a poll that finds it still so is quiet.
    ("fell back slug", "pick default (mac)", r#"Applied [Announce("Default (antialiased)")]"#),
    ("fell back slug", "poll default (mac)", "Applied"),
    ("fell back slug", "pick slug (no shader)", r#"FellBack [Announce("Slug (Slug draws on the GPU)")]"#),
    ("fell back slug", "poll slug (no shader)", "ignored"),
    ("fell back slug", "pick cleartype (linux)", r#"FellBack [Announce("ClearType (Windows only)"), Log("text rendering: cleartype draws as WindfoilChromium: Windows only")]"#),
    ("fell back slug", "poll windfoil (linux)", "Applied"),
];

#[test]
fn every_state_meets_every_event() {
    let slug = |facts| Event::Pick { choice: TextRenderer::Slug, facts };
    machine_table::check(Spec {
        what: "text rendering",
        states: vec![
            ("unapplied", State::Unapplied),
            ("applied default (mac)", State::Applied { choice: TextRenderer::Default, mode: FontSmoothing::Off }),
            ("fell back slug", State::FellBack { choice: TextRenderer::Slug, mode: FontSmoothing::WindfoilChromium, reason: SLUG_REASON }),
        ],
        events: vec![
            ("pick default (mac)", Event::Pick { choice: TextRenderer::Default, facts: MAC }),
            ("poll default (mac)", Event::Poll { choice: TextRenderer::Default, facts: MAC }),
            ("pick slug (no shader)", slug(LINUX_NO_SHADER)),
            ("poll slug (no shader)", Event::Poll { choice: TextRenderer::Slug, facts: LINUX_NO_SHADER }),
            ("pick cleartype (linux)", Event::Pick { choice: TextRenderer::ClearType, facts: LINUX }),
            ("poll windfoil (linux)", Event::Poll { choice: TextRenderer::WindfoilMac, facts: LINUX }),
        ],
        state_variant,
        event_variant,
        state_variants: &["Unapplied", "Applied", "FellBack"],
        event_variants: &["Pick", "Poll"],
        run,
        table: TABLE,
    });
}
