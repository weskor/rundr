//! Updates: a newer rundr is found and fetched quietly, and put in place when the person says so. One row over the sidebar's footer while a version is ready, a dialog that says what is new and
//! what a restart does, and Settings › Updates with the version, how the last look went and the switch.
//!
//! The cards of a window that cannot start (no herdr-core, one that is too old) are here too, with the buttons that install and update it: `start_card`.
//!
//! The window implements [`UpdatesHost`] and [`start_card::StartHost`] and calls [`register`] once; nothing here names its state.

#![forbid(unsafe_code)]

use rundr_kernel::command::cmd;
use rundr_kernel::host::{Opener, SceneHost};
use rundr_kernel::registry::{Area, Registry};
use rundr_settings::SettingsHost;
use rundr_ui::window::Commands;
use rundr_ui::dialog::DialogHost;
use rune::Tx;

pub mod engine;
mod poses;
pub mod scenes;
pub mod start_card;
pub mod view;

/// Where an update stands, as the person is told it.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Phase {
    /// Nothing was asked yet.
    #[default]
    Idle,
    Checking,
    /// This is the newest version.
    Current,
    /// The version is being fetched: how much of it is here, 0 to 1.
    Fetching { version: String, share: f32 },
    /// Fetched and checked: a restart of the window puts it in place.
    Ready { version: String },
    /// There is a version, but this copy cannot replace itself (another program installed it): its page is where it is fetched.
    Elsewhere { version: String },
    /// The window is about to restart into the version.
    Restarting { version: String },
    /// The last look or the last fetch failed, and why, in a person's words.
    Failed { why: String },
    /// This copy was built from the source: it is updated the way it was made.
    OwnBuild,
    /// A download that runs from where it was unpacked: there is no install to replace.
    NotInstalled,
}

/// What the window keeps for this feature.
#[derive(Default)]
pub struct Updates {
    pub phase: Phase,
    /// The version that runs.
    pub version: String,
    /// When the last look ended, in milliseconds since 1970; none before the first.
    pub looked: Option<i64>,
    /// What is new in the version that is ready: a line each.
    pub notes: Vec<String>,
    /// The updater itself; none in a scene and in a copy built from the source.
    pub engine: Option<engine::Engine>,
}

impl Updates {
    /// The version the sidebar's row and the dialog are about: one that a press can do something with.
    pub fn offered(&self) -> Option<&str> {
        match &self.phase {
            Phase::Ready { version } | Phase::Elsewhere { version } | Phase::Restarting { version } => Some(version),
            _ => None,
        }
    }
}

/// What this feature asks of the window.
pub trait UpdatesHost: Commands + SettingsHost + DialogHost + Opener {
    fn updates(&self) -> &Updates;

    fn updates_mut(&mut self) -> &mut Updates;

    /// Puts the dialog on the window's overlay stack, or takes it off (the person closed it).
    fn updates_dialog(&mut self, open: bool);
}

/// What the person asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ask {
    /// Look for a newer version now.
    Look,
    /// Put the version that is ready in place: the window restarts.
    Restart,
    /// Open the release's page in the browser.
    Page,
}

/// `app.update`: the dialog of the version that is ready; with none, Settings › Updates, which looks for one.
pub fn open<H: UpdatesHost>(s: &mut H, tx: &mut Tx) {
    if s.updates().offered().is_some() {
        s.updates_dialog(true);
    } else {
        s.run("app.settings", serde_json::json!({ "section": "updates" }), tx);
    }
}

/// Lists the command, its palette entry and the scenes.
pub fn register<H: start_card::StartHost + SceneHost, S>(r: &mut Registry<H, S>) {
    r.poses_from(poses::POSES);
    r.command(cmd("app.update", &[], "Look for a newer rundr, or show the one that is ready: what is new, and the restart that puts it in place. Terminals and agents keep running"));
    r.palette("Check for updates\u{2026}", "app.update", Some("app.settings"));
    r.scene("update-ready", scenes::ready::<H>);
    r.scene("update-dialog", scenes::dialog::<H>);
    r.scene("update-elsewhere", scenes::elsewhere::<H>);
    r.scene("core-missing", scenes::core_missing::<H>);
    r.scene("core-old", scenes::core_old::<H>);
    r.scene("core-installing", scenes::core_installing::<H>);
    r.scene("core-updating", scenes::core_updating::<H>);
    r.scene("core-install-failed", scenes::core_install_failed::<H>);
    r.area(Area { name: "updates", about: "a newer rundr: the row over the sidebar's footer, its dialog, Settings \u{203a} Updates", paths: &["crates/features/updates/"], scenes: &["update-*", "settings-updates*"], stories: &[] });
}
