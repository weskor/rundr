//! The Read page's layout: a pure function of the panel's width, as `rundr_change::bar` is of the bar's. It says how wide the page is, how wide its prose is (a comfortable measure, not the page's
//! width), where the Map sits, and whether the steps' list is beside the page. Nothing here draws; `readview` draws what it says. Table-tested.
//!
//! | Band | Panel (card) | What the page is |
//! |---|---|---|
//! | `Narrow` | under 760 | one column, the steps in the bar's dropdown; prose, code and tables are the column's width; the Map is a folded row until it is opened |
//! | `Medium` | 760 up to where the column has less than 1200 | the list beside the page when the card is 900 or more (else the dropdown); the page is the column (at most 1100), the prose at most 720 at its left, the code, the Map and the tables the page's width |
//! | `Wide` | the column beside the list has 1200 or more | the page is 1100 centred; the prose is 688 at the left and the Map (when it is open) a 380 column at its right, level with the title; code, tables and the Map's fold run the page's width under them |

/// Under this card width the page is one column and the Map is folded until it is opened.
pub const NARROW_BELOW: f32 = 760.0;
/// The card width under which the steps' list folds into the bar's dropdown (`read::rail_folded`).
pub const RAIL_FOLDS_BELOW: f32 = 900.0;
/// From this much room beside the list the page is `Wide`.
pub const WIDE_FROM: f32 = 1200.0;
/// The page's side padding.
pub const SIDE: f32 = 24.0;
/// The widest the page is, and the widest its prose is where there is no Map beside it.
pub const PAGE_MAX: f32 = 1100.0;
pub const PROSE_MAX: f32 = 720.0;
/// The Map's column beside the prose, and the gap between them.
pub const MAP_W: f32 = 380.0;
pub const GAP: f32 = 32.0;
/// The least a page is, however narrow the panel.
pub const PAGE_MIN: f32 = 240.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Band {
    Narrow,
    Medium,
    Wide,
}

/// Where the Map sits when it is open.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Place {
    /// A column at the right of the prose, this wide.
    Beside(f32),
    /// The page's width, under the lead.
    Under,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Plan {
    pub band: Band,
    /// What the code, the Map's fold and the tables are as wide as.
    pub page: f32,
    /// What the prose is as wide as.
    pub prose: f32,
    pub map: Place,
}

/// The layout for a card `card_w` wide whose main column (the page's room, the list taken out) is `main_w` wide; either is 0 before the first layout.
pub fn plan(card_w: f32, main_w: f32) -> Plan {
    let room = if main_w > 0.0 { main_w } else if card_w > 0.0 { if card_w < RAIL_FOLDS_BELOW { card_w } else { card_w - crate::stepsview::LIST_W } } else { PAGE_MAX };
    let page = (room - 2.0 * SIDE).clamp(PAGE_MIN, PAGE_MAX);
    let band = if card_w > 0.0 && card_w < NARROW_BELOW {
        Band::Narrow
    } else if room >= WIDE_FROM {
        Band::Wide
    } else {
        Band::Medium
    };
    match band {
        Band::Wide => Plan { band, page, prose: (page - MAP_W - GAP).min(PROSE_MAX), map: Place::Beside(MAP_W) },
        _ => Plan { band, page, prose: page.min(PROSE_MAX), map: Place::Under },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// (card, main) -> (band, page, prose, map): the breakpoints and the limits.
    #[test]
    fn the_layout_for_each_width() {
        let table: [(f32, f32, Band, f32, f32, Place); 8] = [
            (0.0, 0.0, Band::Medium, 1052.0, 720.0, Place::Under),
            (480.0, 480.0, Band::Narrow, 432.0, 432.0, Place::Under),
            (759.0, 759.0, Band::Narrow, 711.0, 711.0, Place::Under),
            (760.0, 760.0, Band::Medium, 712.0, 712.0, Place::Under),
            (1210.0, 930.0, Band::Medium, 882.0, 720.0, Place::Under),
            (1480.0, 1200.0, Band::Wide, 1100.0, 688.0, Place::Beside(MAP_W)),
            (1850.0, 1570.0, Band::Wide, 1100.0, 688.0, Place::Beside(MAP_W)),
            (200.0, 200.0, Band::Narrow, PAGE_MIN, PAGE_MIN, Place::Under),
        ];
        for (card, main, band, page, prose, map) in table {
            assert_eq!(plan(card, main), Plan { band, page, prose, map }, "card {card}, main {main}");
        }
    }
}
