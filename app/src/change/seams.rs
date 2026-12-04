//! The test seams of the Changes view's clocks: the narration's speed and the two dwell times, which a scene or a test may set in the environment
//! (`RUNDR_EXPLAIN_WPM`, `RUNDR_EXPLAIN_DWELL_LINE_MS`, `RUNDR_EXPLAIN_DWELL_STEP_MS`). They are read only where [`crate::scenes::seam`] allows seams, which is the window's to decide
//! (`cfg!(test)` of the model's crate would answer for its own tests only); the model's functions take the value (`walk::wpm_from`).

use rundr_change::{dwell, walk};

/// The narration's speed (see `walk::wpm_from`).
pub fn wpm() -> f64 {
    walk::wpm_from(crate::scenes::seam("RUNDR_EXPLAIN_WPM").as_deref())
}

/// How long a manually arrived step is shown before its lines count as seen (see `walk::dwell_from`).
pub fn dwell_secs() -> f64 {
    walk::dwell_from(crate::scenes::seam("RUNDR_EXPLAIN_DWELL_STEP_MS").as_deref())
}

/// How long a changed line stays in view before it counts as seen (see `dwell::secs_from`).
pub fn line_secs() -> f64 {
    dwell::secs_from(crate::scenes::seam("RUNDR_EXPLAIN_DWELL_LINE_MS").as_deref())
}

/// Where the generator looks for `claude` (`RUNDR_TEST_CLAUDE_DIR`: a folder that is its whole `PATH` and `HOME`), only for a scene or a test; none otherwise (see `rundr_change::generate::env_from`). The window's own tests with no such folder get one where no model CLI exists, so they never reach the person's `claude` or `omp`.
pub fn claude_env() -> Option<Vec<(String, String)>> {
    rundr_change::generate::env_from(crate::scenes::seam(rundr_change::generate::CLAUDE_DIR_VAR).or_else(|| cfg!(test).then(|| "/nonexistent/rundr-no-model-cli".to_owned())))
}
