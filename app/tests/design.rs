//! The window's cards, through the real binary (headless): every pane is a raised card on the deep ground with an 8 pt seam to its neighbour and to the sidebar, and it reads as
//! a card in the render's pixels, in the light half of every theme as in the dark one: a rim of its own and a shadow under it, not a fill alone (`#fff` on `#fafafa` is 1.04:1).

use serde_json::Value;

mod common;

/// A headless render: its pixels and the element tree of the same frame.
struct Shot {
    width: usize,
    pixels: Vec<u8>,
    elements: Vec<Value>,
    scale: f64,
}

impl Shot {
    fn key(&self, key: &str) -> &Value {
        self.elements.iter().find(|e| e["key"] == key).unwrap_or_else(|| panic!("no element keyed {key}"))
    }

    fn rect(&self, key: &str) -> [f64; 4] {
        let r = &self.key(key)["rect"];
        [r[0].as_f64().unwrap(), r[1].as_f64().unwrap(), r[2].as_f64().unwrap(), r[3].as_f64().unwrap()]
    }

    /// The pixel at device pixel `(x, y)`.
    fn at(&self, x: usize, y: usize) -> [u8; 3] {
        let i = (y * self.width + x) * 4;
        [self.pixels[i], self.pixels[i + 1], self.pixels[i + 2]]
    }
}

fn render(scene: &str, theme: &str, size: &str) -> Shot {
    let dir = common::tmp::Tmp::new("design-shot");
    let (png, tree) = (dir.join("shot.png"), dir.join("tree.json"));
    common::run(scene, theme, &[&"--snap", &png, &"--tree", &tree, &"--size", &size]);
    let (width, _, pixels) = common::read_png(&png);
    let t: Value = serde_json::from_str(&std::fs::read_to_string(&tree).unwrap()).unwrap();
    Shot { width: width as usize, pixels, elements: t["elements"].as_array().cloned().unwrap_or_default(), scale: t["scale"].as_f64().unwrap_or(2.0) }
}

/// The largest difference of one channel between two pixels.
fn apart(a: [u8; 3], b: [u8; 3]) -> u8 {
    (0..3).map(|i| a[i].abs_diff(b[i])).max().unwrap()
}

/// The themes the cards are looked at in: the default's two halves, and two dark and two light themes with tinted grounds.
const THEMES: [&str; 6] = ["dark", "light", "catppuccin:dark", "gruvbox:dark", "github:light", "solarized:light"];

#[test]
fn every_pane_is_a_card_with_an_8_pt_seam_to_its_neighbour_and_to_the_sidebar() {
    let shot = render("split", "dark", "1280x800");
    let (sidebar, one, two) = (shot.rect("sidebar"), shot.rect("pane-p1"), shot.rect("pane-p2"));
    assert_eq!(one[0], sidebar[0] + sidebar[2] + 8.0, "the first card is 8 pt from the sidebar");
    assert_eq!(two[0], one[0] + one[2] + 8.0, "and the second 8 pt from the first: a seam of space");
    assert_eq!(two[0] + two[2], 1280.0 - 8.0, "8 pt from the window's right edge");
    assert_eq!(one[1] + one[3], 800.0 - 8.0, "and from the bottom");
    assert_eq!(shot.key("pane-p1")["radius"].as_f64(), Some(10.0), "r10 cards");
    // Nothing is drawn in the seam at rest: it is the ground, a shade darker where the two cards' shadows meet in it, and the same from the cards' top to their bottom (no line).
    let seam = shot.rect("divider-tab1-0");
    let (x, ground) = (((seam[0] + seam[2] / 2.0) * shot.scale) as usize, shot.at(((seam[0] + 1.0) * shot.scale) as usize, 400));
    for y in [120usize, 400, 900, 1400] {
        assert!(apart(shot.at(x, y), ground) <= 3, "the seam is bare ground at y {y}: {:?} against {ground:?}", shot.at(x, y));
    }
}

/// The ring and the shadow of the first pane in every theme and both halves, read from the pixels: the ring is the pixel just outside the card's left edge, the shadow the pixels
/// under its bottom edge, the ground what is 8 pt out of the card at the left (the seam beside the sidebar's edge is 8 pt wide: the pixel next to the sidebar is the ground).
#[test]
fn a_pane_reads_as_a_card_in_every_theme_by_its_rim_and_its_shadow_in_light_as_in_dark() {
    for theme in THEMES {
        let shot = render("split", theme, "1280x800");
        let card = shot.rect("pane-p1");
        let s = shot.scale;
        let (left, bottom, mid) = ((card[0] * s) as usize, ((card[1] + card[3]) * s) as usize, ((card[1] + card[3] / 2.0) * s) as usize);
        let ground = shot.at(left - 8 * s as usize, mid);
        let fill = shot.at(left + 40, mid);
        let rim = shot.at(left - 1, mid);
        let sum = |p: [u8; 3]| p.iter().map(|c| u32::from(*c)).sum::<u32>();
        assert!(apart(rim, ground) >= 14, "{theme}: the rim is a line of its own, {rim:?} against the ground {ground:?}");
        // A dark card is lit at its edge (the ring is brighter than the card), a light one is drawn round (the ring is darker than the ground it lies on).
        if sum(fill) < 384 {
            assert!(sum(rim) > sum(fill), "{theme}: the rim of a dark card is lit: {rim:?} against its fill {fill:?}");
        } else {
            assert!(sum(rim) < sum(ground), "{theme}: the rim of a light card is darker than the ground it lies on: {rim:?} against {ground:?}");
        }
        let under = shot.at(left + 400, bottom + 1);
        let far = shot.at(left + 400, bottom + 12);
        assert!(apart(under, far) >= 2, "{theme}: the shadow darkens the ground under the card: {under:?} against {far:?}");
        assert_eq!(far, ground, "{theme}: and the ground is the ground again a little way out");
    }
}

/// A pane's header has the card's own fill and a hairline under it, not a band of another grey: the pixel row under the header differs from the fill above and below it.
#[test]
fn a_pane_header_has_the_cards_fill_and_a_rule_under_it_in_both_halves() {
    for theme in ["dark", "light"] {
        let shot = render("split", theme, "1280x800");
        let (card, head) = (shot.rect("pane-p1"), shot.rect("header-p1"));
        let s = shot.scale;
        let x = ((card[0] + 3.0) * s) as usize;
        let above = shot.at(x, ((head[1] + 14.0) * s) as usize);
        let below = shot.at(x, ((head[1] + head[3] + 14.0) * s) as usize);
        let rule = shot.at(x, ((head[1] + head[3]) * s) as usize - 1);
        assert_eq!(above, below, "{theme}: the header and the terminal under it are one fill: no band");
        assert!(apart(rule, above) >= 6, "{theme}: the last device pixel of the header is the rule: {rule:?} against {above:?}");
    }
}
