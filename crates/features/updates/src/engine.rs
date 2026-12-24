//! The working half: Rune's updater (`rune-update`) with rundr's names, key and feed. It asks GitHub for the newest release's `latest.json`, downloads that system's archive in the background, checks
//! rundr's signature and the archive's checksum, and unpacks it beside the install. A restart is asked for by the person only: a helper process then swaps the whole install, starts the new version, waits
//! for its first frame, and puts the old one back when that does not come.
//!
//! Only a copy made for a release looks for updates ([`RELEASED`]): one built from the source is updated the way it was made.

use crate::{Ask, Phase, UpdatesHost};
use rune::{AppHandle, QuitReason, Tx};
use rune_update::config::UpdaterConfig;
use rune_update::feed::{CheckCtx, Feed, FeedOutcome, GitHubReleasesFeed};
use rune_update::machine::View;
use rune_update::model::{BuildChannel, UpdateError};
use rune_update::platform::Platform;
use rune_update::service::{Answer, MakePlatform, QuitDecision, QuitRequester, Ticket, UpdaterService};
use rune_update::store::{ApplyFailureKind, FileUpdateStore, UpdateStore};
use rune_update::transport::{Transport, UreqTransport};
use rune_update::trust::{SignatureMode, TrustPolicy};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Where the releases are, for a person.
pub const PAGE: &str = "https://github.com/weskor/rundr/releases/latest";

/// The public half of the key every release is signed with (docs/development.md, "Making a release"). A copy takes no update that this key did not sign.
const KEY: [u8; 32] = [
    0x8f, 0x6b, 0x46, 0x21, 0xee, 0x53, 0x74, 0xcb, 0xfb, 0x62, 0xae, 0x17, 0xfa, 0xbb, 0x23, 0x1c, 0x2e, 0x56, 0x32, 0xf5, 0x78, 0x1d, 0xfe, 0xba, 0x0f, 0xf8, 0xa4, 0xa6, 0x85, 0x07, 0x10, 0xfa,
];

/// Whether this copy was made by `scripts/package.sh`, for others.
const RELEASED: bool = option_env!("RUNDR_RELEASE").is_some();

/// The Apple team whose signature a new version must carry on a Mac; `scripts/package.sh` takes it from the certificate. Without one a Mac's copy does not update itself.
const MAC_TEAM: Option<&str> = option_env!("RUNDR_MAC_TEAM");

const EVERY: Duration = Duration::from_secs(4 * 60 * 60);

/// Where another feed and key come from in a developer build, so that a whole update can be tried on one computer (docs/development.md, "Trying an update"). A release has no such door.
#[derive(Clone, Default)]
struct Trial {
    feed: Option<String>,
    key: Option<[u8; 32]>,
}

#[cfg(debug_assertions)]
fn trial() -> Trial {
    let hex = std::env::var("RUNDR_UPDATE_KEY").ok();
    let key = hex.filter(|h| h.len() == 64 && h.is_ascii()).and_then(|h| (0..32).map(|i| u8::from_str_radix(&h[i * 2..i * 2 + 2], 16).ok()).collect::<Option<Vec<u8>>>()).and_then(|k| k.try_into().ok());
    Trial { feed: std::env::var("RUNDR_UPDATE_FEED").ok(), key }
}

#[cfg(not(debug_assertions))]
fn trial() -> Trial {
    Trial::default()
}

fn config(version: &str) -> UpdaterConfig {
    let mut c = UpdaterConfig::new("rundr", version).with_channels(BuildChannel::Stable, "stable");
    c.bundle_id = "dev.rundr.app".to_owned();
    c.check_interval = EVERY;
    c.user_agent = Some(format!("rundr/{version}"));
    // The swap ends what still runs the old program. rundr's other processes have its name (the automation engine, a `rundr show` that waits for an answer) and must live: the engine finishes its runs
    // and hands over by itself (docs/automations.md). So the name is on the list of what is left alone.
    c.excluded_sibling_binaries = vec!["rundr".to_owned()];
    c.trust = TrustPolicy { ed25519_public_keys: vec![trial().key.unwrap_or(KEY)], signature_mode: SignatureMode::Required, enforce_monotonic_sequence: true, ..TrustPolicy::default() };
    #[cfg(target_os = "macos")]
    if let Some(team) = MAC_TEAM {
        c.trust.mac_team = rune_update::trust::MacTeamPolicy::TeamId(team.to_owned());
    }
    c
}

#[cfg(target_os = "linux")]
fn linux(version: &str) -> rune_update::linux::LinuxUpdateConfig {
    let mut c = rune_update::linux::LinuxUpdateConfig::from_updater(&config(version));
    c.wm_class = "rundr".to_owned();
    c.extra_share_files = ["licenses/rundr/LICENSE", "licenses/rundr/THIRD_PARTY_LICENSES.txt", "icons/hicolor/scalable/apps/rundr.svg"].map(str::to_owned).to_vec();
    c
}

/// First thing in `main`: does what the updater's helper and the installer are started for, and leaves. Linux: `rundr --install-linux` puts the unpacked download in `~/.local/lib/rundr`, with its entry in
/// the launcher and `~/.local/bin/rundr`; `--uninstall-linux` takes it away. Both: `--apply-update …`, which only the updater writes.
pub fn run_if_asked(version: &'static str) {
    #[cfg(target_os = "linux")]
    if std::env::args_os().nth(1).is_some_and(|a| a == "--install-linux") && let Some(data) = rune_update::linux::xdg::xdg_data_home() {
        match rundr_skills::launcher::source_build(&data) {
            Ok(true) => eprintln!("The launcher started a rundr built from the source; now it starts this one."),
            Ok(false) => {}
            Err(why) => eprintln!("rundr: the launcher's old entry stays: {why}"),
        }
    }
    // Before the swap, and before the old window leaves. The update goes on when this fails: at worst the new version is in place and its window has to be opened by hand.
    #[cfg(target_os = "linux")]
    if let Some(update) = rune_update::apply::parse_linux_apply_argv(&std::env::args_os().skip(1).collect::<Vec<_>>()) {
        rundr_core::scope::leave_service(&update.updates.join("apply.log"));
    }
    let host = rune_update::apply::ApplyHostConfig::new(|| None);
    #[cfg(target_os = "linux")]
    let host = host.with_linux(move || linux(version));
    #[cfg(target_os = "macos")]
    let host = host.with_macos(move || rune_update::macos::SupervisorOptions { excluded_sibling_binaries: config(version).excluded_sibling_binaries, ..Default::default() });
    rune_update::apply::run_if_asked_with(host);
}

type Notes = Arc<Mutex<Option<(String, String)>>>;

/// The feed, remembering what it said is new: the updater keeps the version only.
struct Noted {
    feed: Box<dyn Feed>,
    notes: Notes,
}

impl Feed for Noted {
    fn id(&self) -> &str {
        self.feed.id()
    }

    fn check(&self, ctx: &CheckCtx<'_>) -> Result<FeedOutcome, UpdateError> {
        let said = self.feed.check(ctx)?;
        if let FeedOutcome::Available(found) = &said {
            *self.notes.lock().unwrap_or_else(|e| e.into_inner()) = Some((found.offer.version.clone(), found.offer.notes.clone().unwrap_or_default()));
        }
        Ok(said)
    }

    fn external_artifact_url(&self, ctx: &CheckCtx<'_>, target: &str) -> Option<String> {
        self.feed.external_artifact_url(ctx, target)
    }
}

fn feed(notes: Notes) -> Arc<dyn Feed> {
    let feed: Box<dyn Feed> = match trial().feed {
        Some(url) => Box::new(rune_update::feed::StaticJsonFeed::new(url).with_version_policy(rune_update::feed::VersionPolicy::SemverNewer)),
        None => Box::new(GitHubReleasesFeed::latest_download("weskor", "rundr")),
    };
    Arc::new(Noted { feed, notes })
}

/// This system's way to replace the program at `exe`; none when it is not in a place that can be replaced.
#[cfg(target_os = "linux")]
fn platform(exe: &Path, version: &str, notes: Notes, store: Arc<dyn UpdateStore>) -> Option<Arc<dyn Platform>> {
    let net: Arc<dyn Transport> = Arc::new(UreqTransport::new());
    rune_update::linux::Linux::new(exe, linux(version), feed(notes), net, store, Arc::new(rune_update::hooks::DefaultHooks)).map(|p| Arc::new(p) as Arc<dyn Platform>)
}

#[cfg(target_os = "macos")]
fn platform(exe: &Path, version: &str, notes: Notes, store: Arc<dyn UpdateStore>) -> Option<Arc<dyn Platform>> {
    use rune_update::{engine::UpdateEngine, macos};
    let net: Arc<dyn Transport> = Arc::new(UreqTransport::new());
    let config = config(version);
    let engine = Arc::new(UpdateEngine::new(config.clone(), feed(notes), net, store.clone()));
    macos::MacPlatform::from_bundle(exe, config, macos::MacUpdateConfig { preferred_targets: vec!["macos-arm64-zst".to_owned()], ..Default::default() }, Some(engine), store, Arc::new(rune_update::hooks::DefaultHooks)).map(|p| Arc::new(p) as Arc<dyn Platform>)
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn platform(_: &Path, _: &str, _: Notes, _: Arc<dyn UpdateStore>) -> Option<Arc<dyn Platform>> {
    None
}

/// What the running window keeps of the updater.
pub struct Engine {
    service: UpdaterService,
    notes: Notes,
    /// The restart the person asked for, until the updater says what came of it.
    asked: Option<Ticket>,
    /// The version that was not put in place, and why: said until the next look, or until there is another version.
    undone: Option<(String, String)>,
}

/// Starts looking, in a real window (never in a scene). It touches neither the disk nor the network on this thread. `app`: the window's handle, which the updater wakes and asks whether it may quit.
pub fn start<H: UpdatesHost>(s: &mut H, app: AppHandle<H>, version: &'static str) {
    let auto = s.settings().check_updates;
    let u = s.updates_mut();
    u.version = version.to_owned();
    if !(RELEASED || trial().feed.is_some()) || (cfg!(target_os = "macos") && MAC_TEAM.is_none()) {
        u.phase = Phase::OwnBuild;
        return;
    }
    let Some(exe) = rundr_skills::exe::this().map(|t| t.path.clone()) else {
        u.phase = Phase::NotInstalled;
        return;
    };
    let mut config = config(version);
    config.auto_check = auto;
    let store: Arc<dyn UpdateStore> = Arc::new(FileUpdateStore::new(rundr_settings::file("updates.json")));
    let notes = Notes::default();
    let make: MakePlatform = {
        let (notes, store) = (notes.clone(), store.clone());
        Box::new(move || platform(&exe, version, notes, store))
    };
    let asked = app.clone();
    let quit: QuitRequester = Arc::new(move |_, answer| asked.request_quit_then(QuitReason::Update, move |yes| answer(if yes { QuitDecision::Approved } else { QuitDecision::Cancelled })));
    let service = UpdaterService::start(&config, make, Some(store), None, Some(quit), Some(Arc::new(move || app.wake())));
    u.engine = Some(Engine { service, notes, asked: None, undone: None });
}

/// Every poll, cheap: takes what the updater's thread said. True when something visible changed.
pub fn poll<H: UpdatesHost>(s: &mut H, active: bool, tx: &mut Tx) -> bool {
    let auto = s.settings().check_updates;
    let u = s.updates_mut();
    let was = u.offered().map(str::to_owned);
    let Some(e) = &mut u.engine else { return false };
    e.service.set_auto_check_enabled(auto);
    e.service.set_app_focused(active);
    e.service.poll();
    if e.service.take_handoff_quit() {
        tx.quit();
    }
    // It failed before this window had to go, or after: then this is the old version, started again.
    let refused = e.asked.and_then(|t| e.service.take_answer(t)).and_then(|a| {
        e.asked = None;
        if let Answer::Installed(Err(why)) = a { Some(why) } else { None }
    });
    let undone = refused.or_else(|| e.service.take_apply_error()).map(|why| {
        eprintln!("rundr: updates: not installed: {why}");
        match e.service.failed_apply().map(|f| f.kind) {
            Some(ApplyFailureKind::ReplacementCrashed) => "It did not start on this computer, so rundr went back to the version you had".to_owned(),
            _ => short(&why),
        }
    });
    if let Some(why) = &undone {
        let version = was.clone().or_else(|| e.service.failed_apply().map(|f| f.version.clone())).unwrap_or_default();
        e.undone = Some((version, why.clone()));
    }
    let snapshot = e.service.snapshot();
    let share = snapshot.progress.as_ref().filter(|p| p.total > 0).map_or(0.0, |p| (p.downloaded as f32 / p.total as f32).clamp(0.0, 1.0));
    let phase = phase(&snapshot.state, share, e.undone.as_ref());
    if phase == u.phase {
        return false;
    }
    if let Phase::Failed { why } = &phase {
        eprintln!("rundr: updates: {why}");
    }
    if u.phase == Phase::Checking {
        u.looked = Some(now());
    }
    u.phase = phase;
    if let Some(version) = u.offered().map(str::to_owned) {
        let said = u.engine.as_ref().and_then(|e| e.notes.lock().unwrap_or_else(|e| e.into_inner()).clone());
        u.notes = said.filter(|(v, _)| *v == version).map(|(_, text)| lines(&text)).unwrap_or_default();
    } else if was.is_some() {
        // The dialog has nothing left to offer; Settings › Updates says why.
        s.updates_dialog(false);
    }
    if let Some(why) = undone {
        s.toast("The update was not installed", &why, true);
    }
    true
}

/// Does what a press asked for.
pub fn ask<H: UpdatesHost>(s: &mut H, ask: Ask) {
    match ask {
        Ask::Page => s.open_url(PAGE),
        Ask::Look => {
            if let Some(e) = &mut s.updates_mut().engine {
                e.undone = None;
                e.service.check();
            }
        }
        Ask::Restart => {
            if let Some(e) = &mut s.updates_mut().engine {
                e.undone = None;
                e.asked = Some(e.service.install());
            }
        }
    }
}

/// What the updater's state is to a person. `undone`: the version that could not be put in place, which is not offered again as if nothing had happened, nor is this one called the newest.
fn phase(view: &View, share: f32, undone: Option<&(String, String)>) -> Phase {
    if let Some((version, why)) = undone {
        let newer = matches!(view, View::Ready(v) | View::DownloadRequired(v) | View::Downloading(v) | View::Installing(v) if v != version);
        if !newer {
            return Phase::Failed { why: format!("rundr {version} was not installed. {why}") };
        }
    }
    match view {
        View::Starting | View::Idle => Phase::Idle,
        View::Disabled => Phase::NotInstalled,
        View::Checking => Phase::Checking,
        View::Downloading(version) => Phase::Fetching { version: version.clone(), share },
        View::UpToDate | View::Installed(_) => Phase::Current,
        View::Ready(version) => Phase::Ready { version: version.clone() },
        View::DownloadRequired(version) => Phase::Elsewhere { version: version.clone() },
        View::Installing(version) => Phase::Restarting { version: version.clone() },
        View::Error(why) => Phase::Failed { why: format!("Updating did not work: {}", short(why)) },
    }
}

/// The wall clock, in milliseconds since 1970.
pub(crate) fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

/// The first line of an error, at most 160 characters of it.
fn short(why: &str) -> String {
    cut(why.trim().lines().next().unwrap_or_default(), 160)
}

fn cut(text: &str, most: usize) -> String {
    let text: String = text.chars().filter(|c| !c.is_control()).collect();
    if text.chars().count() <= most { text } else { format!("{}\u{2026}", text.chars().take(most - 1).collect::<String>().trim_end()) }
}

/// A release's text as the dialog's lines: its list items, at most eight, as plain words. The signature does not cover this text, so nothing in it is a link or a picture.
fn lines(text: &str) -> Vec<String> {
    text.lines().filter_map(|l| l.trim_start().strip_prefix("- ")).map(|l| cut(&l.replace("**", "").replace('`', ""), 200)).filter(|l| !l.is_empty()).take(8).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The public half in the source is the one the releases are signed with only as long as it is a real key: an all-zero or shortened one would refuse every update, for good.
    #[test]
    fn a_release_trusts_one_key_and_demands_its_signature() {
        let c = config("0.1.0");
        assert_eq!(c.trust.signature_mode, SignatureMode::Required);
        assert!(c.trust.enforce_monotonic_sequence);
        assert_eq!(c.trust.ed25519_public_keys, [KEY]);
        assert_eq!(c.excluded_sibling_binaries, ["rundr"], "the swap must not end the automation engine");
        assert!(!c.auto_install_on_ready && !c.install_on_quit, "only the person installs");
    }

    #[test]
    fn a_version_that_did_not_start_is_not_offered_again_until_the_next_look() {
        let undone = ("0.2.0".to_owned(), "it ended".to_owned());
        for view in [View::Idle, View::UpToDate, View::Ready("0.2.0".into())] {
            assert!(matches!(phase(&view, 0.0, Some(&undone)), Phase::Failed { .. }), "{view:?}");
        }
        assert_eq!(phase(&View::Ready("0.3.0".into()), 0.0, Some(&undone)), Phase::Ready { version: "0.3.0".into() });
        assert_eq!(phase(&View::Ready("0.2.0".into()), 0.0, None), Phase::Ready { version: "0.2.0".into() });
    }

    #[test]
    fn the_releases_text_is_plain_lines() {
        assert_eq!(lines("The first.\n\n- **Files.** Open `a.rs`\n  more\n- \u{1b}[31mred\n"), ["Files. Open a.rs", "[31mred"]);
        assert_eq!(lines(&"- x\n".repeat(20)).len(), 8);
    }
}
