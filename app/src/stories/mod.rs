//! The story playground: one component of the design system alone on a neutral ground, in the states it has, drawn by the real component with the real tokens, in the
//! theme that is chosen (`--theme dark|light`, `--theme <id>:light`). Modelled on OpenCode's `--playground` and its stories (`apps/desktop/src/stories`, MIT,
//! `THIRD_PARTY_NOTICES.md`).
//!
//! ```sh
//! target/debug/rundr --list-stories                          # the names, in the order of `app/src/stories/ORDER`
//! target/debug/rundr --story buttons --theme dark --snap out.png --size 1280x800
//! target/debug/rundr --story toast --theme light --snap out.png --script hover.json
//! ```
//!
//! `--story NAME` is `--scene story` for the story `NAME` (the scene [`scene`] reads the name from the arguments), so every flag a scene takes works: `--snap`, `--tree`, `--script`,
//! `--size`, `--scale`, `--at`. A story is for looking: no test compares its pixels. The smoke test (`smoke_tests`) draws every story and every scene in both themes and fails on a
//! panic or an empty frame; `scripts/look.sh` renders them to look at; another test holds the list to [`ORDER`], the file `app/src/stories/ORDER`, which `scripts/check-stories.sh` checks against `--list-stories` too, so a story
//! cannot be added, renamed or dropped without the order file saying so.
//!
//! A story is a [`Story`]: its name, its group, a line on what it shows, the scene its state starts from (a component that draws a part of the Changes view needs that view's data), and
//! the function that draws it. The stage is the element keyed `story-stage`; a script finds what a story marks with `story-<name>-…` keys.

mod automations;
mod controls;
mod overlays;
mod review;
mod status;
pub(crate) mod tools;
#[cfg(test)]
mod smoke_tests;
#[cfg(test)]
mod tests;

use crate::state::Rundr;
use opencode_ui::palette::Pal;
use rune::{Anim, Cx, El, col, row, text};
use rune_kit::Kit;

/// What a story draws with.
pub struct Ctx<'a> {
    pub s: &'a Rundr,
    pub k: &'static Kit,
    pub p: &'static Pal,
    pub dark: bool,
}

pub struct Story {
    pub name: &'static str,
    /// What it belongs to in the design system's words: Controls, Menus and overlays, Status, Review, Tools.
    pub group: &'static str,
    /// What it shows, in a line.
    pub about: &'static str,
    /// The scene whose state it starts from (`scenes::SCENES`), for a component that needs data of the window.
    pub from: Option<&'static str>,
    /// Puts the state it needs in place (a menu opened, a toast queued), after the scene.
    pub setup: Option<fn(&mut Rundr)>,
    /// Draws the component; anything floating (a dialog, a menu) goes in the layer.
    pub draw: fn(&Ctx, &mut Vec<El>) -> El,
}

impl Story {
    pub const fn new(name: &'static str, group: &'static str, about: &'static str, draw: fn(&Ctx, &mut Vec<El>) -> El) -> Story {
        Story { name, group, about, from: None, setup: None, draw }
    }

    /// Starts from the scene `scene`'s state.
    pub const fn from(mut self, scene: &'static str) -> Story {
        self.from = Some(scene);
        self
    }

    pub const fn setup(mut self, f: fn(&mut Rundr)) -> Story {
        self.setup = Some(f);
        self
    }
}

/// The order file: one story name a line, `#` a comment. The stories below are in exactly this order.
#[cfg(test)]
pub const ORDER: &str = include_str!("ORDER");

/// Every story: the order of this list is the order of [`ORDER`].
pub fn all() -> Vec<&'static Story> {
    [controls::STORIES, overlays::STORIES, status::STORIES, review::STORIES, tools::STORIES, automations::STORIES].into_iter().flatten().collect()
}

pub fn find(name: &str) -> Option<&'static Story> {
    all().into_iter().find(|s| s.name == name)
}

/// The names in the order file.
#[cfg(test)]
pub fn ordered() -> Vec<&'static str> {
    ORDER.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')).collect()
}

/// `--list-stories`: the names, one a line, in the order of the stories, which the order file says.
pub fn list() -> String {
    all().iter().map(|s| format!("{}\n", s.name)).collect()
}

/// The arguments of a run with `--story NAME`, as rune takes them: `--scene story` in its place. `None` for a run without it; an error for a name that is not a story.
pub fn rewrite(argv: &[String]) -> Result<Option<Vec<String>>, String> {
    let Some(i) = argv.iter().position(|a| a == "--story") else { return Ok(None) };
    let name = argv.get(i + 1).ok_or("--story needs a name: --list-stories has them")?;
    if find(name).is_none() {
        return Err(format!("no story {name:?}: --list-stories has them"));
    }
    let mut out = argv.to_vec();
    out.splice(i..=i + 1, ["--scene".to_owned(), "story".to_owned()]);
    Ok(Some(out))
}

/// The story `--story NAME` asked for, from the process's arguments.
fn requested() -> Option<String> {
    let args: Vec<String> = std::env::args().collect();
    args.iter().position(|a| a == "--story").and_then(|i| args.get(i + 1).cloned())
}

/// The one scene of the stories (`--scene story`): the state the story starts from, and the story itself.
pub fn scene(s: &mut Rundr) {
    let name = requested().unwrap_or_else(|| all()[0].name.to_owned());
    start(s, &name);
}

/// Puts `s` in the state story `name` draws from, and says which story the window shows. Panics for a name that is not a story (the playground's callers check it first).
pub fn start(s: &mut Rundr, name: &str) {
    let story = find(name).unwrap_or_else(|| panic!("no story {name:?}: --list-stories has them"));
    if let Some(scene) = story.from {
        let (_, build) = crate::scenes::SCENES.iter().find(|(n, _)| *n == scene).unwrap_or_else(|| panic!("story {name:?} starts from scene {scene:?}, which is not there"));
        build(s);
        // The code view of the Changes view is brought up to date with its model by the poll; a story is drawn before one.
        for v in s.changes.values_mut() {
            v.next_sync(true);
        }
    }
    if let Some(setup) = story.setup {
        setup(s);
    }
    s.phase = crate::state::Phase::Running;
    s.toolbox.story = Some(story.name);
}

/// A row of labelled things: what a story is mostly made of (a component in its states).
pub fn states(ctx: &Ctx, key: &'static str, items: Vec<(&str, El)>) -> El {
    let mut r = row().key(key).gap(24.0).items_start().flex_wrap();
    for (i, (label, item)) in items.into_iter().enumerate() {
        r = r.child(col().key(format!("{key}-{i}")).gap(8.0).items_start().child(item).child(text(label.to_owned()).font(ctx.k.ty.small).color(ctx.k.c.text_faint).key("label")));
    }
    r
}

/// The window of a story: a caption (its group and name) over the stage on the neutral ground (`bg_base`).
pub fn view(name: &str, s: &Rundr, cx: &mut Cx<Rundr>, k: &'static Kit) -> El {
    let story = find(name).unwrap_or_else(|| panic!("no story {name:?}: --list-stories has them"));
    let dark = k.dark;
    let p = crate::theme::pal(dark);
    crate::views::tooltips(cx, k);
    cx.focus_ring(opencode_ui::focus::WIDTH, opencode_ui::focus::OFFSET, opencode_ui::focus::color(p));
    let ctx = Ctx { s, k, p, dark };
    let mut layer = Vec::new();
    let drawn = (story.draw)(&ctx, &mut layer);
    s.next_floating(p, &mut layer);
    let caption = row()
        .key("story-caption")
        .gap(8.0)
        .center_y()
        .child(text(story.group.to_owned()).font(k.ty.small).color(k.c.text_faint).key("group"))
        .child(text(story.name.to_owned()).font(k.ty.ui_medium).color(k.c.text_base).key("name"))
        .child(text(story.about.to_owned()).font(k.ty.small).color(k.c.text_muted).key("about").truncate());
    let stage = col().key("story-stage").w_full().grow(1.0).min_h(0.0).items_start().child(drawn);
    let base = col().key("story-window").w_full().h_full().fill(k.c.bg_base).padding(24.0).gap(20.0).hover_motion_within(Anim::INSTANT, Anim::INSTANT).child(caption).child(stage);
    rune_kit::root(base, layer)
}
