use super::seam_from;
use rundr_change::generate;
use rundr_change::{dwell, walk};

/// An environment where every seam is set to something that would change what the app does.
fn set(name: &str) -> Option<String> {
    Some(if name == "RUNDR_TEST_CLAUDE_DIR" { "/tmp/fake-claude-dir" } else { "0" }.to_owned())
}

#[test]
fn review_5_6_a_normal_launch_ignores_every_test_seam_and_a_scene_or_a_test_reads_them() {
    for name in [generate::CLAUDE_DIR_VAR, "RUNDR_EXPLAIN_DWELL_LINE_MS", "RUNDR_EXPLAIN_DWELL_STEP_MS", "RUNDR_EXPLAIN_WPM"] {
        assert_eq!(seam_from(false, set, name), None, "{name} in a normal launch");
        assert!(seam_from(true, set, name).is_some(), "{name} in a scene or a test");
    }
    let closed = |name: &str| seam_from(false, set, name);
    let open = |name: &str| seam_from(true, set, name);
    assert_eq!(generate::env_from(closed(generate::CLAUDE_DIR_VAR)), None);
    assert!(generate::env_from(open(generate::CLAUDE_DIR_VAR)).is_some());
    assert_eq!(dwell::secs_from(closed("RUNDR_EXPLAIN_DWELL_LINE_MS").as_deref()), dwell::LINE, "a dwell of 0 does not count in a normal launch");
    assert_eq!(dwell::secs_from(open("RUNDR_EXPLAIN_DWELL_LINE_MS").as_deref()), 0.0);
    assert_eq!(walk::dwell_from(closed("RUNDR_EXPLAIN_DWELL_STEP_MS").as_deref()), walk::STEP_DWELL);
    assert_eq!(walk::dwell_from(open("RUNDR_EXPLAIN_DWELL_STEP_MS").as_deref()), 0.0);
    assert_eq!(walk::wpm_from(open("RUNDR_EXPLAIN_WPM").as_deref()), walk::BASE_WPM, "0 is not a speed");
    assert_eq!(walk::wpm_from(closed("RUNDR_EXPLAIN_WPM").as_deref()), walk::BASE_WPM);
}
