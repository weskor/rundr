use super::*;
use rundr_settings::scheme::ghostty;

const MOCHA: &str = include_str!("../../../rundr-settings/src/scheme/fixtures/catppuccin-mocha");

#[test]
fn a_scheme_that_is_gone_leaves_the_apps_theme_with_a_notice_never_a_half_scheme() {
    let gone = Applied::of("Solarized Dark", Err(Problem("terminal-colors/Solarized Dark.json cannot be read: No such file".into())));
    assert!(gone.scheme.is_none(), "nothing of it is applied");
    let notice = gone.notice.expect("the row and the toast say why");
    assert!(notice.contains("Solarized Dark") && notice.contains("cannot be read") && notice.contains("app's theme"), "{notice}");
    // What the terminals then draw is the app's theme: ink and ground that differ, not black on black.
    for dark in [true, false] {
        let t = terminal_theme_of(pal(dark), 1.0, None);
        assert!(scheme::contrast([t.fg.0, t.fg.1, t.fg.2], [t.bg.0, t.bg.1, t.bg.2]) > 3.0);
    }
    let read = Applied::of("Mocha", Ok(Scheme { name: "Mocha".into(), light: None, dark: Some(ghostty::parse_theme(MOCHA).unwrap()) }));
    assert!(read.scheme.is_some() && read.notice.is_none());
}

#[test]
fn a_scheme_gives_its_own_colours_and_the_theme_fills_what_it_leaves_out() {
    let mut v = ghostty::parse_theme(MOCHA).unwrap();
    let t = terminal_theme_of(pal(true), 1.0, Some(&v));
    assert_eq!((t.bg, t.fg), (Rgb(0x1e, 0x1e, 0x2e), Rgb(0xcd, 0xd6, 0xf4)));
    assert_eq!((t.cursor, t.selection_bg, t.palette16[1]), (Rgb(0xf5, 0xe0, 0xdc), Rgb(0x58, 0x5b, 0x70), Rgb(0xf3, 0x8b, 0xa8)));
    v.cursor = None;
    v.selection_background = None;
    let t = terminal_theme_of(pal(true), 1.0, Some(&v));
    assert_eq!(t.cursor, t.fg, "no cursor colour: the text's");
    assert_ne!(t.selection_bg, t.bg, "no selection colour: a wash of the accent over the scheme's ground");
}
