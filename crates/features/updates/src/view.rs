//! What a newer rundr looks like: the sidebar's row, the dialog and the row of Settings › Updates.

use crate::{Ask, Phase, UpdatesHost, engine};
use opencode_ui::dialog::DialogSize;
use opencode_ui::palette::Pal;
use rundr_kernel::when;
use rundr_settings::rows;
use rundr_ui::buttons::{ghost_button, text_button};
use rundr_ui::dialog::{self, Spec, cancel, focusable, primary, primary_off};
use rundr_ui::rows::Row;
use rundr_ui::tokens::{self, On, space, ty};
use rundr_ui::{icons, progress_row, theme, widgets};
use rune::{El, Tx, col, icon, row, text};
use rune_kit::{ControlSize, IconButton, IconButtonVariant, Kit};

/// The row over the sidebar's footer while a version is ready; none otherwise. `rail`: the narrow sidebar's button.
pub fn footer_row<H: UpdatesHost>(s: &H, k: &Kit, rail: bool) -> Option<El> {
    let version = s.updates().offered()?;
    let label = format!("rundr {version} is ready");
    let press = |s: &mut H, _: &mut Tx| s.updates_dialog(true);
    if rail {
        let b = IconButton::new(&icons::UPDATE).control_size(ControlSize::Large).variant(IconButtonVariant::GhostMuted).label(label.clone()).on_press(press).build(k);
        return Some(widgets::tip_row(b.key("footer-update"), &label));
    }
    let c = tokens::colors(k.dark);
    let lead = icon(&icons::UPDATE, space::ICON).color(c.icon);
    Some(Row::new("footer-update", "Update rundr").detail(version).lead(lead).build(k).label(label).preserve_focus_on_press(true).on_press(press))
}

/// The dialog of the version that is ready: what is new, what a restart does, "Later" (which the dialog opens on) and the restart.
pub fn dialog<H: UpdatesHost>(s: &H, p: &'static Pal) -> Vec<El> {
    let u = s.updates();
    let Some(version) = u.offered() else { return Vec::new() };
    let c = tokens::colors(p.dark);
    let ink = c.dim(On::LAYER1);
    let line = |i: usize, words: &str| {
        row().key(format!("update-note-{i}")).w_full().gap(space::S4).child(text("\u{2022}").font(ty::BODY).color(ink)).child(text(words.to_owned()).font(ty::BODY).color(p.text).wrap().grow(1.0).shrink().min_w(0.0).key("words"))
    };
    let does = match u.phase {
        Phase::Elsewhere { .. } => "This copy was installed by another program, so rundr cannot replace it. Update it there, or download it from the release\u{2019}s page.",
        _ => "The window closes and opens again where you left it. Your terminals and agents keep running.",
    };
    let body = col()
        .key("update-body")
        .w_full()
        .gap(space::S2)
        .children(u.notes.iter().enumerate().map(|(i, n)| line(i, n)))
        .child(text(does).font(ty::BODY).color(ink).wrap().w_full().pt(space::S4).key("update-does"));
    let spec = Spec::new("update", format!("What\u{2019}s new in rundr {version}"), DialogSize::Normal, |s: &mut H| s.updates_dialog(false)).body(body).own_keys();
    let spec = match u.phase {
        Phase::Restarting { .. } => spec.button(primary_off(p, "update-restart", "Restarting\u{2026}")),
        Phase::Elsewhere { .. } => later(p, spec).button(focusable(p, primary(p, "update-page", "Open release page", |s: &mut H, _: &mut Tx| engine::ask(s, Ask::Page)))),
        _ => later(p, spec).button(focusable(p, primary(p, "update-restart", "Restart and update", |s: &mut H, _: &mut Tx| engine::ask(s, Ask::Restart)))),
    };
    dialog::layer(s, p, s.window_size(), spec)
}

fn later<H: UpdatesHost>(p: &'static Pal, spec: Spec<H>) -> Spec<H> {
    spec.button(focusable(p, cancel(p, "update-later", "Later", |s: &mut H| s.updates_dialog(false))).autofocus())
}

/// The first row of Settings › Updates: the version that runs, how the last look went, and the one thing to press.
pub fn version_row<H: UpdatesHost>(s: &H, k: &Kit) -> Vec<El> {
    let u = s.updates();
    let p = theme::pal(k.dark);
    let title = format!("rundr {}", u.version);
    let look = |label: &str| ghost_button(p, "update-look", label).on_press(|s: &mut H, _: &mut Tx| engine::ask(s, Ask::Look));
    let show = |label: &str| text_button(p, "update-show", label, true).on_press(|s: &mut H, _: &mut Tx| s.updates_dialog(true));
    let busy = |words: &str| row().key("update-busy").gap(space::S4).center_y().child(widgets::spinner(k, 14.0)).child(text(words.to_owned()).font(ty::UI).color(k.c.text_muted));
    let ago = u.looked.map_or_else(String::new, |at| format!("Last checked {}", when::ago(at, engine::now())));
    let (detail, control) = match &u.phase {
        Phase::Idle => ("Not checked yet".to_owned(), look("Check now")),
        Phase::Checking => (ago, busy("Checking\u{2026}")),
        Phase::Current => (format!("This is the newest version. {ago}"), look("Check now")),
        Phase::Fetching { version, share } => {
            let row = progress_row::Progress::new("update-fetch", format!("Downloading rundr {version}"), format!("{:.0}%", share * 100.0), *share);
            let bar = col().key("update-fetch-row").w_full().px(16.0).py(space::S5).child(progress_row::build(p, row));
            return vec![rows::line(k, "updates-version", &title, "Nothing changes until you restart", row_none()), bar];
        }
        Phase::Ready { version } => (format!("rundr {version} is ready. Terminals and agents keep running while the window restarts"), show("Update\u{2026}")),
        Phase::Elsewhere { version } => (format!("rundr {version} is out. Another program installed this copy"), show("Show\u{2026}")),
        Phase::Restarting { version } => (format!("rundr {version} is being installed"), busy("Restarting\u{2026}")),
        Phase::Failed { why } => (why.clone(), look("Try again")),
        Phase::OwnBuild => ("You built this copy from the source, so it does not update itself".to_owned(), row_none()),
        Phase::NotInstalled if cfg!(target_os = "macos") => ("This copy cannot replace itself where it is. Move rundr to Applications, and it keeps itself up to date".to_owned(), row_none()),
        Phase::NotInstalled => ("This copy runs from where it was unpacked. Run it once with --install-linux, and it keeps itself up to date".to_owned(), row_none()),
    };
    vec![rows::line(k, "updates-version", &title, &detail, control)]
}

fn row_none() -> El {
    row().key("update-none")
}
