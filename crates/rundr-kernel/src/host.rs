//! The traits every feature's own Host trait extends. A feature never sees the window's state: it is handed `&mut dyn <Feature>Host`, and the window implements
//! that trait (and these) on its state. Each method is here because more than one feature needs it and the feature cannot know it (the toast queue is the
//! window's; whether a test seam may be read is the window's too).

/// Work off the UI thread.
pub trait Background {
    /// Runs `work` on a thread of its own, named `name`, and draws the window again when it has finished (what it set is shown then).
    fn background(&self, name: &str, work: Box<dyn FnOnce() + Send>);
}

/// What the window gives every feature.
pub trait ShellHost: Background {
    /// Shows a toast: a title and a line under it; an `error` stays longer and has "Copy details".
    fn toast(&mut self, title: &str, body: &str, error: bool);

    /// The value of the test seam `name` (`RUNDR_TEST_*`) from the environment, where seams are allowed: only for a scene (the headless run the tests and the proof
    /// scripts drive) and in the window's own tests (`scenes::seam`). A feature never reads the environment for a seam itself: `cfg!(test)` of its own crate says
    /// nothing about the window's tests.
    fn seam(&self, name: &str) -> Option<String>;

    /// Whether seams are allowed at all (`scenes::seams_allowed`).
    fn seams_allowed(&self) -> bool;
}
