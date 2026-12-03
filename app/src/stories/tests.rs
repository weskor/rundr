use super::*;

#[test]
fn there_are_at_least_forty_stories_each_named_once_with_a_group_and_a_line_on_what_it_shows() {
    let all = all();
    assert!(all.len() >= 40, "{} stories", all.len());
    let mut names: Vec<&str> = all.iter().map(|s| s.name).collect();
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), all.len(), "a name is one story");
    for s in all {
        assert!(s.name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-'), "{}", s.name);
        assert!(!s.group.is_empty() && s.about.len() > 10, "{}", s.name);
    }
}

#[test]
fn the_order_file_is_the_list_of_stories_in_order() {
    let listed: Vec<&str> = all().iter().map(|s| s.name).collect();
    assert_eq!(ordered(), listed, "app/src/stories/ORDER and the stories differ: edit the file with the story");
    assert_eq!(list().lines().collect::<Vec<_>>(), listed);
}

#[test]
fn every_scene_a_story_starts_from_is_there() {
    for s in all() {
        if let Some(scene) = s.from {
            assert!(crate::scenes::table().iter().any(|(n, _)| *n == scene), "{} starts from {scene}", s.name);
        }
    }
}


#[test]
fn a_name_that_is_not_a_story_is_refused_with_the_way_to_the_list() {
    let argv = |a: &[&str]| a.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
    assert_eq!(rewrite(&argv(&["rundr", "--theme", "dark"])), Ok(None));
    assert_eq!(rewrite(&argv(&["rundr", "--story", "buttons", "--snap", "x.png"])), Ok(Some(argv(&["rundr", "--scene", "story", "--snap", "x.png"]))));
    assert!(rewrite(&argv(&["rundr", "--story", "no-such"])).unwrap_err().contains("--list-stories"));
    assert!(rewrite(&argv(&["rundr", "--story"])).is_err());
}

