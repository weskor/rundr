//! Stories: marks of state: the dots, the spinner, the odometer, the rings, and the empty, loading and failed states.

use super::{Ctx, Story};
use rundr_ui::story::states;
use opencode_ui::odometer::odometer;
use opencode_ui::style::{UI, UI_SMALL, activity_ring_sized};
use opencode_ui::widgets::status_dot;
use rune::{Color, El, col, el, row, text};
use rundr_ui::tokens::border::Borders as _;

pub const STORIES: &[Story] = &[
    Story::new("status-dots", "Status", "widgets::status_dot: failed, connected, needs sign-in, done and the rest", status_dots),
    Story::new("spinner", "Status", "The one ring spinner, at the sizes the window draws it", spinner),
    Story::new("odometer", "Status", "The odometer: digits that roll (a change\u{2019}s added and removed lines, a count)", odometer_story),
    Story::new("activity-ring", "Status", "The activity ring and the progress ring of a space: none, part way, done", rings),
    Story::new("agent-marks", "Status", "An agent\u{2019}s mark: working, idle, done, needs you", agent_marks),
    Story::new("avatars", "Status", "A space\u{2019}s avatar: the theme\u{2019}s tiles with a letter", avatars),
    Story::new("empty-state", "Status", "An empty state: a title, a line, one action", empty),
    Story::new("loading-state", "Status", "A loading state: the ring and what it waits for", loading),
    Story::new("failed-state", "Status", "A failed state: why, in words, and a way to try again", failed),
    Story::new("theme-card", "Status", "A theme card: the picture in the theme\u{2019}s own ground, its name, an outline on the chosen one", theme_card),
];

fn status_dots(ctx: &Ctx, _layer: &mut Vec<El>) -> El {
    let p = ctx.p;
    let dot = |status: &str| row().gap(8.0).center_y().child(status_dot(p, status)).child(text(status.to_owned()).font(UI).color(p.muted));
    states(ctx, "story-status-dots", ["failed", "connected", "needs_auth", "done", "pending"].into_iter().map(|st| (st, dot(st))).collect())
}

fn spinner(ctx: &Ctx, _layer: &mut Vec<El>) -> El {
    states(ctx, "story-spinner", [12.0, 14.0, 16.0, 24.0, 32.0].into_iter().map(|size| (if size == 14.0 { "14, a row" } else { "" }, rundr_ui::widgets::spinner(ctx.k, size))).collect())
}

fn odometer_story(ctx: &Ctx, _layer: &mut Vec<El>) -> El {
    let p = ctx.p;
    let font = UI_SMALL.lh(16.0);
    let counter = |key: &'static str, value: f64, color: Color| odometer(key, format!("{}", value as u64), value, font, color);
    states(
        ctx,
        "story-odometer",
        vec![
            ("added", counter("story-odo-add", 68.0, p.diff_add)),
            ("removed", counter("story-odo-del", 6.0, p.diff_del)),
            ("steps", counter("story-odo-steps", 12.0, p.text)),
            ("a time", row().gap(2.0).child(counter("story-odo-min", 4.0, p.muted)).child(text("m").font(font).color(p.muted))),
        ],
    )
}

fn rings(ctx: &Ctx, _layer: &mut Vec<El>) -> El {
    let (k, p) = (ctx.k, ctx.p);
    let progress = |share: f32| {
        // As the spaces list draws its chip: a ring on `border_strong`, an arc from twelve o'clock in `success`, a filled dot when done.
        let size = 14.0;
        if share >= 1.0 {
            return el().size(size, size).radius(size / 2.0).fill(k.c.success.fg);
        }
        let mut ring = el().size(size, size).radius(size / 2.0).ring(k.c.border_strong);
        if share > 0.0 {
            let r = size / 2.0 - 0.75;
            let steps = ((share * 48.0).ceil() as usize).max(2);
            let points: Vec<[f32; 2]> = (0..=steps)
                .map(|i| {
                    let a = -std::f32::consts::FRAC_PI_2 + share * std::f32::consts::TAU * i as f32 / steps as f32;
                    [size / 2.0 + r * a.cos(), size / 2.0 + r * a.sin()]
                })
                .collect();
            ring = ring.child(rune::canvas(rune::Shape::new().stroke(points, 1.5, k.c.success.fg)).absolute(-1.5, -1.5).size(size, size));
        }
        ring
    };
    states(
        ctx,
        "story-rings",
        vec![("activity", activity_ring_sized(p, 16.0)), ("progress: none", progress(0.0)), ("progress: a third", progress(0.33)), ("progress: most", progress(0.8)), ("progress: all seen", progress(1.0))],
    )
}

fn agent_marks(ctx: &Ctx, _layer: &mut Vec<El>) -> El {
    let (k, p) = (ctx.k, ctx.p);
    let pill = row().h(18.0).px(6.0).radius(rundr_ui::tokens::radius::round(18.0)).center().fill(p.danger.alpha(0.15)).child(text("Needs you").font(UI_SMALL.lh(14.0)).color(p.danger));
    states(
        ctx,
        "story-agent-marks",
        vec![
            ("working", rundr_ui::widgets::spinner(k, 14.0)),
            ("idle", activity_ring_sized(p, 14.0)),
            ("done", status_dot(p, "done")),
            ("blocked", pill),
        ],
    )
}

fn avatars(ctx: &Ctx, _layer: &mut Vec<El>) -> El {
    let p = ctx.p;
    let tile = |i: usize, letter: &str| {
        let (bg, fg) = p.avatars[i % p.avatars.len()];
        // 18 pt, radius 5, the first letter in 10.5 pt at weight 700, in a 16 pt slot (1 pt overhangs each side).
        el().size(18.0, 18.0).radius(rundr_ui::tokens::radius::CONTROL).fill(bg).center().child(text(letter.to_owned()).font(rune::TextStyle::new(10.5, 700.0)).color(fg))
    };
    states(ctx, "story-avatars", ["R", "H", "C", "O", "T", "W"].into_iter().enumerate().map(|(i, l)| ("", tile(i, l))).collect())
}

fn empty(ctx: &Ctx, _layer: &mut Vec<El>) -> El {
    let p = ctx.p;
    col().key("story-empty").w(420.0).h(220.0).child(rundr_ui::empty::state(p, "story-empty-state", "Nothing to read here", "This branch has no commits that its base does not have.", false, Some(rundr_ui::buttons::ghost_button(p, "story-empty-action", "Show uncommitted changes"))))
}

fn loading(ctx: &Ctx, _layer: &mut Vec<El>) -> El {
    col().key("story-loading").w(420.0).h(220.0).child(crate::change::frame::loading(ctx.p))
}

fn failed(ctx: &Ctx, _layer: &mut Vec<El>) -> El {
    let p = ctx.p;
    col().key("story-failed").w(420.0).h(220.0).child(rundr_ui::empty::state(p, "story-failed-state", "Couldn\u{2019}t read the change", "git: fatal: not a git repository", false, Some(rundr_ui::buttons::text_button(p, "story-failed-action", "Try again", true))))
}

fn theme_card(ctx: &Ctx, _layer: &mut Vec<El>) -> El {
    // The picker's own cards (`theme-<id>`): the Settings page's grid, from the page's state.
    let mut grid = row().key("story-theme-cards").gap(12.0).flex_wrap().w(760.0);
    for (i, t) in rundr_feature_settings::themes::matching("").into_iter().take(6).enumerate() {
        grid = grid.child(rundr_feature_settings::themes::card::<crate::state::Rundr>(ctx.k, t, i == 0, ctx.dark));
    }
    grid
}
