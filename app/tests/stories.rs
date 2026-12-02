//! The story playground through the real binary: `--list-stories`, `--story NAME` with `--snap` and `--tree`, headless. Nothing here compares a pixel to a golden:
//! a picture is looked at for what it is not (blank), and the two themes for being different.

mod common;

use std::process::{Command, Stdio};

fn rundr(home: &std::path::Path, args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_rundr"))
        .args(args)
        .env("RUNDR_HOME", home)
        .env("RUNDR_NO_SOUND", "1")
        .env("RUNDR_NO_NOTIFY", "1")
        .env("HC_SESSION", "rundr-test-unused")
        .stdin(Stdio::null())
        .output()
        .unwrap()
}

#[test]
fn the_list_is_the_order_file_and_needs_no_window_and_no_core() {
    let tmp = common::tmp::Tmp::new("stories-list");
    let out = rundr(&tmp.join(""), &["--list-stories"]);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let listed = String::from_utf8(out.stdout).unwrap();
    let order = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/stories/ORDER")).unwrap();
    let names: Vec<&str> = order.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')).collect();
    assert_eq!(listed.lines().collect::<Vec<_>>(), names);
    assert!(names.len() >= 40);
}

fn snap(story: &str, theme: &str, tmp: &common::tmp::Tmp) -> (u32, u32, Vec<u8>) {
    let (png, tree) = (tmp.join(format!("{story}-{theme}.png")), tmp.join(format!("{story}-{theme}.json")));
    let out = rundr(
        &tmp.join("home"),
        &["--story", story, "--theme", theme, "--size", "1280x800", "--scale", "1", "--at", "1", "--snap", png.to_str().unwrap(), "--tree", tree.to_str().unwrap()],
    );
    assert!(out.status.success(), "{story} {theme}: {}", String::from_utf8_lossy(&out.stderr));
    assert!(std::fs::read_to_string(&tree).unwrap().contains("story-stage"));
    common::read_png(&png)
}

#[test]
fn a_story_snaps_headless_in_both_themes_and_the_themes_differ() {
    let tmp = common::tmp::Tmp::new("stories-snap");
    std::fs::create_dir_all(tmp.join("home")).unwrap();
    let (dark, light) = (snap("buttons", "dark", &tmp), snap("buttons", "light", &tmp));
    assert_eq!((dark.0, dark.1), (1280, 800));
    let mean = |p: &[u8]| p.chunks(4).map(|c| u64::from(c[0]) + u64::from(c[1]) + u64::from(c[2])).sum::<u64>() / (p.len() as u64 / 4);
    let (d, l) = (mean(&dark.2), mean(&light.2));
    assert!(l > d + 150, "the light ground is lighter than the dark one ({l} vs {d})");
    // Not blank: more than a few colours on the stage.
    let colours: std::collections::HashSet<[u8; 3]> = dark.2.chunks(4).map(|c| [c[0], c[1], c[2]]).collect();
    assert!(colours.len() > 12, "{} colours", colours.len());
}

#[test]
fn a_name_that_is_not_a_story_fails_and_names_the_list() {
    let tmp = common::tmp::Tmp::new("stories-bad");
    let out = rundr(&tmp.join(""), &["--story", "no-such-story"]);
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("--list-stories"));
}
