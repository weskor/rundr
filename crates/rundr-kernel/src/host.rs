//! The traits every feature's own Host trait extends. A feature never sees the window's state: it is handed `&mut dyn <Feature>Host`, and the window implements
//! that trait (and these) on its state. Each method is here because more than one feature needs it and the feature cannot know it (the toast queue is the
//! window's; whether a test seam may be read is the window's too).

use rundr_core::model::Model;
use serde_json::Value;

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

    /// Whether the window draws dark (the person's choice, or the system's).
    fn dark(&self) -> bool;
}

/// What the window does with an address a feature has already decided may be opened (the request's page, a link in a forge's text): it goes to the system's opener.
pub trait Opener {
    fn open_url(&mut self, url: &str);
}

/// What a feature's scenes may arrange of the window (`rundr --scene NAME`): a scene is a synthetic state, built from fixed values, that never meets a core, so a render does not
/// depend on the machine. A scene is `fn<H: <Feature>Host + SceneHost>(&mut H)`: its own state through its own host trait, the window around it through this one.
pub trait SceneHost: ShellHost {
    /// The model of spaces, tabs and panes the scene fills in.
    fn model_mut(&mut self) -> &mut Model;
    /// The machines `machine.list` would have named.
    fn machines_mut(&mut self) -> &mut Vec<Value>;
    /// The window every scene starts from: the fixed settings, the seams, an empty model.
    fn scene_base(&mut self);
    /// The core's records of live terminals (`terminal.list` shapes).
    fn scene_listing(&mut self, terminals: Value);
    /// Another registered scene's state, to start from (`split`, `agents-long`): a scene that adds one thing to a window another scene built.
    fn scene_from(&mut self, name: &str);
    /// A terminal on screen for `pane`, showing `bytes` (written from the top, so it reads the same at any size).
    fn scene_screen(&mut self, pane: &str, address: &str, bytes: &str);
    /// The keyboard is in `pane`.
    fn scene_focus(&mut self, pane: &str);
    /// What git said of the folder of terminal `address`: the checkout `top` of the repository whose main checkout is `main`, on `branch`.
    fn scene_repo(&mut self, address: &str, top: &str, main: &str, branch: &str);
    /// The folder terminal `address` is in, as its shell last said.
    fn scene_cwd(&mut self, address: &str, folder: &str);
}
