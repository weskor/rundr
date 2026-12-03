use super::*;

#[test]
fn old_folders_are_pruned_beyond_the_keep_count_and_only_ours() {
    let dir = rundr_testkit::tmp::Tmp::new("rewind-prune");
    for i in 0..(KEEP + 5) {
        std::fs::create_dir_all(dir.join(format!("{}", 1000 + i))).unwrap();
    }
    std::fs::create_dir_all(dir.join("notes-of-mine")).unwrap();
    prune(&dir);
    let mut left: Vec<String> = std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    left.sort();
    assert_eq!(left.len(), KEEP + 1);
    assert!(left.contains(&"notes-of-mine".to_owned()), "a folder this module did not write is never removed");
    assert!(!left.contains(&"1000".to_owned()) && left.contains(&format!("{}", 1000 + KEEP + 4)), "the oldest go first");
}

#[test]
fn the_message_names_the_folder_and_what_is_in_it_on_one_plain_line() {
    let dir = rundr_testkit::tmp::Tmp::new("rewind-message");
    let clip = crate::scenes::demo_clip();
    let bundle = clip.write_bundle(&dir.join("out"), 0..clip.len(), "x").unwrap();
    let text = message(&bundle);
    assert!(text.starts_with("[rundr] rewind") && text.contains(&bundle.dir().display().to_string()) && !text.contains('\n'), "{text}");
}
