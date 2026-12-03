//! A story: one component of the design system alone on a neutral ground, in the states it has, drawn by the real component with the real tokens (`rundr --story NAME`).
//! The playground itself (the stage, the listing, `--story` rewriting) is the window's (`app/src/stories`); what a feature needs to list a story is here, generic over the window's
//! state type `H`, so a feature registers its own (`Registry::story`).

use opencode_ui::palette::Pal;
use rune::{El, col, row, text};
use rune_kit::Kit;

/// What a story draws with.
pub struct Ctx<'a, H> {
    pub s: &'a H,
    pub k: &'static Kit,
    pub p: &'static Pal,
    pub dark: bool,
}

pub struct Story<H> {
    pub name: &'static str,
    /// What it belongs to in the design system's words: Controls, Menus and overlays, Status, Review, Tools.
    pub group: &'static str,
    /// What it shows, in a line.
    pub about: &'static str,
    /// The scene whose state it starts from, for a component that needs data of the window.
    pub from: Option<&'static str>,
    /// Puts the state it needs in place (a menu opened, a toast queued), after the scene.
    pub setup: Option<fn(&mut H)>,
    /// Draws the component; anything floating (a dialog, a menu) goes in the layer.
    pub draw: fn(&Ctx<H>, &mut Vec<El>) -> El,
}

impl<H> Clone for Story<H> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<H> Copy for Story<H> {}

impl<H> Story<H> {
    pub const fn new(name: &'static str, group: &'static str, about: &'static str, draw: fn(&Ctx<H>, &mut Vec<El>) -> El) -> Story<H> {
        Story { name, group, about, from: None, setup: None, draw }
    }

    /// Starts from the scene `scene`'s state.
    pub const fn from(mut self, scene: &'static str) -> Story<H> {
        self.from = Some(scene);
        self
    }

    pub const fn setup(mut self, f: fn(&mut H)) -> Story<H> {
        self.setup = Some(f);
        self
    }
}

/// What a feature registers itself in: the kernel's registry, with this crate's stories.
pub type Registry<H> = rundr_kernel::registry::Registry<H, Story<H>>;

/// A row of labelled things: what a story is mostly made of (a component in its states).
pub fn states<H>(ctx: &Ctx<H>, key: &'static str, items: Vec<(&str, El)>) -> El {
    let mut r = row().key(key).gap(24.0).items_start().flex_wrap();
    for (i, (label, item)) in items.into_iter().enumerate() {
        r = r.child(col().key(format!("{key}-{i}")).gap(8.0).items_start().child(item).child(text(label.to_owned()).font(ctx.k.ty.small).color(ctx.k.c.text_faint).key("label")));
    }
    r
}
