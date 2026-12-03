//! The setting that draws generated `ui` blocks in prose is off by default, and a settings file without it loads (the rules of which blocks are drawn are `rundr_ui::richview`'s).

use rundr_settings::Settings;

#[test]
fn the_setting_is_off_by_default_and_a_settings_file_without_it_loads() {
    assert!(!Settings::default().walk_rich_blocks);
    assert!(!Settings::parse("{}").unwrap().walk_rich_blocks);
    assert!(Settings::parse(r#"{"walk_rich_blocks": true}"#).unwrap().walk_rich_blocks);
    assert!(Settings { walk_rich_blocks: true, ..Default::default() }.text().contains(r#""walk_rich_blocks": true"#));
}
