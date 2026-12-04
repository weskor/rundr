use super::ghostty::{self, Env, Source, ThemeNames};
use super::{Problem, Scheme, Variant, clean_name, contrast, iterm, store};
use rundr_testkit::tmp::Tmp;

const MOCHA: &str = include_str!("fixtures/catppuccin-mocha");
const LATTE: &str = include_str!("fixtures/catppuccin-latte");
const GHOSTTY_CONFIG: &str = include_str!("fixtures/ghostty-config");
const SOLARIZED_DARK: &str = include_str!("fixtures/solarized-dark.itermcolors");
const SOLARIZED_LIGHT: &str = include_str!("fixtures/solarized-light.itermcolors");

fn hex(s: &str) -> super::Rgb {
    super::parse_hex(s).unwrap()
}

fn error(r: Result<impl std::fmt::Debug, Problem>) -> String {
    r.unwrap_err().0
}

#[test]
fn a_ghostty_theme_gives_every_colour_it_names() {
    let v = ghostty::parse_theme(MOCHA).unwrap();
    assert_eq!(v.background, hex("#1e1e2e"));
    assert_eq!(v.foreground, hex("#cdd6f4"));
    assert_eq!(v.palette[1], hex("#f38ba8"));
    assert_eq!(v.palette[15], hex("#a6adc8"));
    assert_eq!((v.cursor, v.cursor_text), (Some(hex("#f5e0dc")), Some(hex("#11111b"))));
    assert_eq!((v.selection_background, v.selection_foreground), (Some(hex("#585b70")), Some(hex("#cdd6f4"))));
}

#[test]
fn ghostty_colours_read_with_or_without_the_hash_and_comments_and_quotes_are_skipped() {
    let mut text = String::from("# a comment, with = in it\n\n  # indented comment\n");
    for i in 0..16 {
        text += &format!("palette = {i}={}\n", if i % 2 == 0 { "#0a0b0c" } else { "\"0a0b0c\"" });
    }
    text += "palette = 100=#ffffff\nbackground=fff\nforeground = #102030\ncursor-color = cell-foreground\nfont-size = 14\n";
    let v = ghostty::parse_theme(&text).unwrap();
    assert_eq!(v.palette, [[10, 11, 12]; 16]);
    assert_eq!(v.background, [255, 255, 255], "the short form");
    assert_eq!(v.cursor, None, "a keyword is the cell's own colour, not the scheme's");
}

#[test]
fn a_ghostty_theme_that_is_not_whole_is_refused_by_name() {
    let without = |key: &str| MOCHA.lines().filter(|l| !l.starts_with(key)).collect::<Vec<_>>().join("\n");
    let table = [
        (without("palette = 7="), "palette 7 is missing"),
        (without("background"), "background is missing"),
        (without("foreground"), "foreground is missing"),
        (MOCHA.replace("palette = 3=#f9e2af", "palette = 3=#f9e2a"), "line 5: palette 3 is \"#f9e2a\""),
        (MOCHA.replace("background = 1e1e2e", "background = blue"), "line 18: background is \"blue\""),
        (MOCHA.replace("cursor-color = f5e0dc", "cursor-color = zzzzzz"), "cursor-color is \"zzzzzz\""),
        (MOCHA.replace("palette = 3=#f9e2af", "palette = x=#f9e2af"), "palette index \"x\""),
        (MOCHA.replace("palette = 3=#f9e2af", "palette = 300=#f9e2af"), "over 255"),
        (MOCHA.replace("palette = 3=#f9e2af", "palette = #f9e2af"), "not N=#rrggbb"),
        (String::new(), "palette 0 is missing"),
    ];
    for (text, want) in table {
        let e = error(ghostty::parse_theme(&text));
        assert!(e.contains(want), "{e:?} should contain {want:?}");
    }
}

#[test]
fn a_config_names_its_theme() {
    let names = |t: &str| ghostty::config_theme(t).unwrap();
    let both = ThemeNames { light: "Catppuccin Latte".into(), dark: "Catppuccin Mocha".into() };
    assert_eq!(names(GHOSTTY_CONFIG), Some(both));
    let one = |n: &str| ThemeNames { light: n.into(), dark: n.into() };
    assert_eq!(names("theme = Dracula\n"), Some(one("Dracula")));
    assert_eq!(names("theme = \"Gruvbox Dark\"\n"), Some(one("Gruvbox Dark")));
    assert_eq!(names("theme = dark:Nord,light:Nord Light\n"), Some(ThemeNames { light: "Nord Light".into(), dark: "Nord".into() }), "either order");
    assert_eq!(names("theme = dark:Nord\n"), Some(one("Nord")), "a half that is missing takes the other's");
    assert_eq!(names("theme = A\ntheme = B\n"), Some(one("B")), "the last line wins");
    assert_eq!(names("# theme = A\nfont-size = 12\n"), None);
    assert_eq!(names("theme = /home/me/my-theme\n"), Some(one("/home/me/my-theme")), "a path may have a colon-free name");
    for bad in ["theme = light:A,sepia:B\n", "theme = light:,dark:\n", "theme = light:A,B\n"] {
        assert!(error(ghostty::config_theme(bad)).contains("theme is"), "{bad:?}");
    }
}

#[test]
fn a_file_given_to_import_is_a_theme_or_a_config_that_names_one() {
    assert!(matches!(ghostty::parse_source(MOCHA), Ok(Source::Theme(_))));
    assert!(matches!(ghostty::parse_source(GHOSTTY_CONFIG), Ok(Source::Config(_))));
    assert!(error(ghostty::parse_source("font-size = 12\n")).contains("palette 0 is missing"));
}

#[test]
fn ghostty_folders_and_theme_lookup() {
    let linux = Env { home: "/home/me".into(), xdg_config: None, shipped: ghostty::shipped("/home/me".as_ref(), Some("/opt/g/share/ghostty".as_ref()), false), mac: false };
    let dirs = linux.theme_dirs();
    assert_eq!(dirs[0], std::path::Path::new("/home/me/.config/ghostty/themes"));
    assert!(dirs.contains(&"/opt/g/share/ghostty/themes".into()) && dirs.contains(&"/usr/share/ghostty/themes".into()));
    let xdg = Env { xdg_config: Some("/x".into()), ..linux.clone() };
    assert_eq!(xdg.config_paths(), vec![std::path::PathBuf::from("/x/ghostty/config")]);
    let mac = Env { mac: true, shipped: ghostty::shipped("/home/me".as_ref(), None, true), ..linux };
    assert!(mac.config_paths().contains(&"/home/me/Library/Application Support/com.mitchellh.ghostty/config".into()));
    assert!(mac.theme_dirs().iter().any(|d| d.starts_with("/Applications/Ghostty.app")));

    let there = |p: &std::path::Path| p == std::path::Path::new("/b/Nord");
    let dirs = vec!["/a".into(), "/b".into()];
    assert_eq!(ghostty::find_theme("Nord", &dirs, there).unwrap(), std::path::Path::new("/b/Nord"));
    assert!(error(ghostty::find_theme("Dracula", &dirs, there)).contains("no theme named"));
    for escape in ["../secret", "a/b", "..", ""] {
        assert!(error(ghostty::find_theme(escape, &dirs, |_| true)).contains("not a theme name"), "{escape:?} stays in the theme folders");
    }
    assert!(ghostty::find_theme("/etc/passwd", &dirs, |_| false).is_err());
}

#[test]
fn an_iterm_file_gives_its_srgb_colours() {
    let v = iterm::parse(SOLARIZED_DARK).unwrap();
    assert_eq!(v.background, hex("#002b36"));
    assert_eq!(v.foreground, hex("#839496"));
    assert_eq!(v.palette[1], hex("#dc322f"));
    assert_eq!(v.palette[15], hex("#fdf6e3"));
    assert_eq!((v.cursor, v.cursor_text), (Some(hex("#839496")), Some(hex("#073642"))));
    assert_eq!((v.selection_background, v.selection_foreground), (Some(hex("#073642")), Some(hex("#93a1a1"))));
    assert_eq!(iterm::parse(SOLARIZED_LIGHT).unwrap().background, hex("#fdf6e3"));
}

#[test]
fn display_p3_is_converted_and_the_primaries_stay_in_gamut() {
    // White and black do not move; a P3 mid grey is the same sRGB grey; a saturated P3 red is outside sRGB and clips to its red.
    assert_eq!(iterm::p3_to_srgb([1.0, 1.0, 1.0]).map(|v| (v * 255.0).round() as u8), [255, 255, 255]);
    assert_eq!(iterm::p3_to_srgb([0.0; 3]), [0.0; 3]);
    let grey = iterm::p3_to_srgb([0.5; 3]).map(|v| (v * 255.0).round() as u8);
    assert!(grey.iter().all(|c| c.abs_diff(128) <= 1), "{grey:?}");
    assert_eq!(iterm::p3_to_srgb([1.0, 0.0, 0.0]).map(|v| (v * 255.0).round() as u8), [255, 0, 0]);
    // A colour inside both gamuts moves: P3 (0.5, 0.25, 0.75) is more saturated than the same numbers in sRGB.
    let [r, g, b] = iterm::p3_to_srgb([0.5, 0.25, 0.75]).map(|v| (v * 255.0).round() as u8);
    assert_eq!((r, g, b), (137, 59, 198), "computed with the P3 to XYZ to sRGB matrices");
    let p3 = SOLARIZED_DARK.replace("sRGB", "P3");
    let v = iterm::parse(&p3).unwrap();
    assert_ne!(v.palette[1], hex("#dc322f"), "the space is honoured");
    let calibrated = iterm::parse(&SOLARIZED_DARK.replace("sRGB", "Calibrated")).unwrap();
    assert_eq!(calibrated.palette[1], hex("#dc322f"), "Calibrated is read as sRGB (stated approximation)");
}

#[test]
fn an_iterm_file_that_is_not_whole_is_refused_by_key() {
    let table = [
        (SOLARIZED_DARK.replace("<key>Ansi 9 Color</key>", "<key>Ansi 9 Colour</key>"), "\"Ansi 9 Color\" is missing"),
        (SOLARIZED_DARK.replace("<key>Background Color</key>", "<key>Back Color</key>"), "\"Background Color\" is missing"),
        (SOLARIZED_DARK.replace("<key>Foreground Color</key>", "<key>Fore</key>"), "\"Foreground Color\" is missing"),
        (SOLARIZED_DARK.replacen("<real>0.2588235294117647</real>", "<real>1.5</real>", 1), "\"Ansi 0 Color\": Blue Component is \"1.5\""),
        (SOLARIZED_DARK.replacen("<real>0.2588235294117647</real>", "<real>dark</real>", 1), "\"Ansi 0 Color\": Blue Component is \"dark\""),
        (SOLARIZED_DARK.replacen("<key>Blue Component</key>", "<key>Blue</key>", 1), "\"Ansi 0 Color\" has no Blue Component"),
        ("hello".to_owned(), "not a property list"),
    ];
    for (text, want) in table {
        let e = error(iterm::parse(&text));
        assert!(e.contains(want), "{e:?} should contain {want:?}");
    }
}

fn scheme(name: &str) -> Scheme {
    Scheme { name: name.into(), light: Some(ghostty::parse_theme(LATTE).unwrap()), dark: Some(ghostty::parse_theme(MOCHA).unwrap()) }
}

#[test]
fn a_scheme_survives_its_own_file_and_a_broken_one_is_refused_whole() {
    let s = scheme("Catppuccin");
    assert_eq!(Scheme::from_json(&s.to_json()).unwrap(), s);
    let json = s.to_json();
    for (broken, want) in [
        (json.replace("\"#1e1e2e\"", "\"nope\""), "dark.background is \"nope\""),
        (json.replacen("\"#45475a\"", "\"#45475\"", 1), "dark.palette[0]"),
        (json.replace("\"version\": 1", "\"version\": 7"), "version 7"),
        ("{\"version\": 1, \"name\": \"x\"}".to_owned(), "neither a light nor a dark"),
        ("[]".to_owned(), "not a colour scheme file"),
    ] {
        assert!(error(Scheme::from_json(&broken)).contains(want), "{broken}");
    }
}

#[test]
fn one_variant_serves_both_appearances() {
    let mut s = scheme("c");
    assert!(!s.is_single());
    assert_eq!(s.variant(false).background, hex("#eff1f5"));
    assert_eq!(s.variant(true).background, hex("#1e1e2e"));
    s.light = None;
    assert!(s.is_single());
    assert_eq!(s.variant(false).background, hex("#1e1e2e"));
}

#[test]
fn text_under_three_to_one_is_dim_and_the_scheme_is_left_alone() {
    let mut v: Variant = ghostty::parse_theme(MOCHA).unwrap();
    assert!(!v.is_dim());
    v.foreground = hex("#2a2a3a");
    assert!(v.is_dim());
    assert!((contrast(hex("#000000"), hex("#ffffff")) - 21.0).abs() < 0.01);
}

#[test]
fn names_cannot_leave_the_folder() {
    for (given, want) in [("../../etc/passwd", "_.._etc_passwd"), (".hidden", "hidden"), ("", "scheme"), ("a/b\\c", "a_b_c"), ("Solarized Dark", "Solarized Dark")] {
        assert_eq!(clean_name(given), want);
    }
    assert!(clean_name(&"x".repeat(300)).len() <= 64);
}

#[test]
fn the_store_keeps_a_copy_that_outlives_its_source() {
    let home = Tmp::new("scheme-store");
    crate::set_test_home(home.to_path_buf());
    let source = home.join("Solarized Dark.itermcolors");
    std::fs::write(&source, SOLARIZED_DARK).unwrap();
    let env = Env { home: home.to_path_buf(), ..Env::default() };
    let s = store::read_source(&source, &env).unwrap();
    assert_eq!(s.name, "Solarized Dark");
    assert!(s.is_single());
    let saved = store::save(&s).unwrap();
    assert_eq!((saved.name.as_str(), saved.replaced), ("Solarized Dark", false));
    std::fs::remove_file(&source).unwrap();
    assert_eq!(store::load("Solarized Dark").unwrap(), s, "the source moved; the copy works");
    assert_eq!(store::list(), vec!["Solarized Dark".to_owned()]);
    // A scheme that is gone is an error that names the file, not an empty scheme.
    std::fs::remove_file(home.join("terminal-colors/Solarized Dark.json")).unwrap();
    assert!(error(store::load("Solarized Dark")).contains("cannot be read"));
    assert!(error(store::load("never imported")).contains("cannot be read"));
    // A broken file is refused whole.
    std::fs::write(home.join("terminal-colors/Bad.json"), "{ not json").unwrap();
    assert!(error(store::load("Bad")).contains("not a colour scheme file"));
}

/// Harm: a scheme listed that cannot be loaded, and one import silently taking the place of another.
#[test]
fn the_store_lists_only_what_load_can_load_and_says_when_an_import_replaces_another() {
    let home = Tmp::new("scheme-store-names");
    crate::set_test_home(home.to_path_buf());
    let mut scheme = Scheme { name: "a:b".into(), light: None, dark: Some(ghostty::parse_theme(MOCHA).unwrap()) };
    let first = store::save(&scheme).unwrap();
    assert_eq!((first.name.as_str(), first.replaced), ("a_b", false));
    // Another source whose name cleans to the same file: the import says it replaced one.
    scheme.name = "a/b".into();
    let second = store::save(&scheme).unwrap();
    assert_eq!((second.name.as_str(), second.replaced), ("a_b", true));
    // A file dropped in by hand under a name `load` would clean into another is not offered.
    std::fs::write(home.join("terminal-colors/c:d.json"), scheme.to_json()).unwrap();
    assert_eq!(store::list(), vec!["a_b".to_owned()]);
    assert!(error(store::load("c:d")).contains("cannot be read"), "it could not be loaded");
    assert!(store::load("a_b").is_ok());
}

#[test]
fn a_source_file_over_the_cap_is_refused_unread() {
    let home = Tmp::new("scheme-cap");
    let big = home.join("big.itermcolors");
    std::fs::write(&big, vec![b' '; (1 << 20) + 1]).unwrap();
    assert!(error(store::read_source(&big, &Env { home: home.to_path_buf(), ..Env::default() })).contains("is not a colour scheme file"));
    let link = home.join("zero.conf");
    std::os::unix::fs::symlink("/dev/zero", &link).unwrap();
    assert!(error(store::read_source(&link, &Env { home: home.to_path_buf(), ..Env::default() })).contains("is not a colour scheme file"), "a device is not a file");
}

#[test]
fn a_ghostty_config_is_read_through_its_theme_files() {
    let home = Tmp::new("scheme-ghostty");
    crate::set_test_home(home.to_path_buf());
    let config_dir = home.join(".config/ghostty");
    std::fs::create_dir_all(config_dir.join("themes")).unwrap();
    std::fs::write(config_dir.join("config"), GHOSTTY_CONFIG).unwrap();
    let env = Env { home: home.to_path_buf(), ..Env::default() };
    assert!(error(store::read_ghostty(&env)).contains("no theme named \"Catppuccin Latte\""), "a theme that is not there says which");
    std::fs::write(config_dir.join("themes/Catppuccin Latte"), LATTE).unwrap();
    std::fs::write(config_dir.join("themes/Catppuccin Mocha"), MOCHA).unwrap();
    let s = store::read_ghostty(&env).unwrap();
    assert_eq!(s.name, "Catppuccin Latte + Catppuccin Mocha");
    assert_eq!((s.variant(false).background, s.variant(true).background), (hex("#eff1f5"), hex("#1e1e2e")));
    std::fs::write(config_dir.join("themes/Catppuccin Mocha"), MOCHA.replace("palette = 2=#a6e3a1", "palette = 2=green")).unwrap();
    assert!(error(store::read_ghostty(&env)).contains("palette 2 is \"green\""), "never half applied");
    std::fs::remove_file(config_dir.join("config")).unwrap();
    assert!(store::ghostty_config(&env).is_none());
}
