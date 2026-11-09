//! The compositor against a real (headless) GPU: terminals go through rune's runtime and
//! `TermCompositor` into an offscreen target, and pixels are read back. Skipped where there is
//! no GPU.

use rundr_term::{Config, Hooks, Select, TermCompositor, Terminal, terminal_view};
use rune::compose::{Compositor, Frame};
use rune::render::{Gpu, Offscreen, Renderer};
use rune::{Cx, El, Env, Runtime};

struct Fixture {
    term: Terminal,
}

fn view(s: &Fixture, cx: &mut Cx<Fixture>) -> El {
    terminal_view(&s.term, cx.env().scale, Hooks::<Fixture>::new())
}

struct Shot {
    pixels: Vec<u8>,
    width: u32,
    cell: (u32, u32),
}

impl Shot {
    fn at(&self, x: u32, y: u32) -> [u8; 3] {
        let i = ((y * self.width + x) * 4) as usize;
        [self.pixels[i], self.pixels[i + 1], self.pixels[i + 2]]
    }

    /// The pixel in the middle of cell (`col`, `row`).
    fn cell(&self, col: u32, row: u32) -> [u8; 3] {
        self.at(col * self.cell.0 + self.cell.0 / 2, row * self.cell.1 + self.cell.1 / 2)
    }

    /// Whether any pixel of cell (`col`, `row`) is not `color`.
    fn inked(&self, col: u32, row: u32, color: [u8; 3]) -> bool {
        (0..self.cell.1).any(|y| (0..self.cell.0).any(|x| self.at(col * self.cell.0 + x, row * self.cell.1 + y) != color))
    }
}

fn gpu() -> Option<Gpu> {
    std::panic::catch_unwind(Gpu::headless).ok()
}

/// Draws a 320x160 point window holding `term`, as a window does (`srgb`: sRGB-encoded blending
/// into a plain target, rune's default) or as a linear-light one.
fn shoot(gpu: &Gpu, term: &Terminal, srgb: bool, scale: f32) -> Shot {
    let (w, h) = ((320.0 * scale) as u32, (160.0 * scale) as u32);
    let format = if srgb { wgpu::TextureFormat::Rgba8Unorm } else { rune::render::OFFSCREEN_FORMAT };
    let mut renderer = Renderer::new(&gpu.device, format);
    let mut rt = Runtime::new(Fixture { term: term.clone() }, view, (320.0, 160.0), Env::new(true, scale));
    if srgb {
        rt.set_srgb_blend(true);
        renderer.set_srgb_blend(true);
    }
    // Handlers (the layout's) run between frames: the second one sees the laid-out grid.
    rt.frame(0.0);
    rt.frame(1.0 / 60.0);
    let target = Offscreen::with_format(&gpu.device, w, h, format);
    let mut encoder = gpu.device.create_command_encoder(&Default::default());
    let mut compositor = TermCompositor::new();
    {
        let mut frame = Frame { device: &gpu.device, queue: &gpu.queue, encoder: &mut encoder, target: &target.view, format, size: (w, h), dt: 0.0, update_ms: 0.0, rt: &mut rt, ui: &mut renderer };
        Compositor::<Fixture>::render(&mut compositor, &mut frame);
    }
    target.copy(&mut encoder);
    gpu.queue.submit([encoder.finish()]);
    let pixels = target.read(&gpu.device);
    Shot { pixels, width: w, cell: term.cell_px() }
}

fn terminal() -> Terminal {
    let mut config = Config { padding: [0.0, 0.0], ..Config::default() };
    config.theme.bg = rundr_term::Rgb(0x21, 0x25, 0x2b);
    Terminal::new(config)
}

#[test]
fn backgrounds_and_box_drawing_are_exact_in_both_blend_modes() {
    let Some(gpu) = gpu() else { return };
    for (srgb, scale) in [(true, 1.0), (false, 1.0), (true, 2.0), (false, 2.0)] {
        let term = terminal();
        shoot(&gpu, &term, srgb, scale);
        term.write(b"\x1b[2J\x1b[H\x1b[48;2;200;30;40m  \x1b[0m\x1b[38;2;250;200;20m\xe2\x94\x80\xe2\x94\x82\xe2\x96\x88\r\n\xe2\x94\x82");
        let shot = shoot(&gpu, &term, srgb, scale);
        let what = format!("srgb={srgb} scale={scale}");
        let (cw, ch) = shot.cell;
        // A cell a program colored is exactly that color, whichever way blending is encoded.
        assert_eq!(shot.cell(0, 0), [200, 30, 40], "{what}");
        assert_eq!(shot.cell(1, 0), [200, 30, 40], "{what}");
        assert_eq!(shot.cell(10, 5), [0x21, 0x25, 0x2b], "{what}: the terminal's own background");
        // The full block fills its cell to every corner.
        let amber = [250, 200, 20];
        let block = (4 * cw, 0);
        for (dx, dy) in [(0, 0), (cw - 1, 0), (0, ch - 1), (cw - 1, ch - 1), (cw / 2, ch / 2)] {
            assert_eq!(shot.at(block.0 + dx, block.1 + dy), amber, "{what}: block corner {dx},{dy}");
        }
        // The horizontal line runs edge to edge through the middle of its cell and nowhere else.
        let mid = ch / 2;
        let line_rows: Vec<u32> = (0..ch).filter(|y| shot.at(2 * cw, *y) == amber).collect();
        assert!(!line_rows.is_empty() && line_rows.iter().all(|y| y.abs_diff(mid) <= 2), "{what}: {line_rows:?}");
        for x in 0..cw {
            assert_eq!(shot.at(2 * cw + x, line_rows[0]), amber, "{what}: line column {x}");
        }
        // The vertical line meets the cell below it without a gap.
        let col: Vec<u32> = (0..ch).filter(|y| shot.at(3 * cw + cw / 2, *y) == amber).collect();
        assert_eq!((col.first().copied(), col.last().copied()), (Some(0), Some(ch - 1)), "{what}");
        let below = (0..ch).filter(|y| shot.at(cw / 2, ch + *y) == amber).count();
        assert_eq!(below as u32, ch, "{what}: │ on the next row continues it");
    }
}

#[test]
fn text_selection_cursor_and_decorations_are_drawn() {
    let Some(gpu) = gpu() else { return };
    let term = terminal();
    shoot(&gpu, &term, true, 2.0);
    term.write(b"\x1b[2J\x1b[Hhello \x1b[4;31mred\x1b[0m wide: \xe4\xb8\xad end");
    let selection = term.config().theme.selection_bg;
    let bg = [0x21, 0x25, 0x2b];
    let plain = shoot(&gpu, &term, true, 2.0);
    // Ink where letters are (a font is installed on macOS), none in the blank row below.
    if cfg!(target_os = "macos") {
        assert!(plain.inked(0, 0, bg), "the h is drawn");
        assert!(plain.inked(1, 0, bg), "the e is drawn");
        assert!((6..9).all(|c| plain.inked(c, 0, bg)), "red is drawn");
        // The wide character spans two cells of the row.
        assert!(plain.inked(16, 0, bg) && plain.inked(17, 0, bg), "the wide glyph's two cells");
    }
    assert!(!plain.inked(0, 3, bg), "a blank row stays the background");
    // The underline is a line across the whole of each underlined cell (not the one before it).
    let underlined = |c: u32| (0..plain.cell.1).any(|y| (0..plain.cell.0).all(|x| plain.at(c * plain.cell.0 + x, y) != bg && plain.at(c * plain.cell.0 + x, y) == plain.at(c * plain.cell.0, y)));
    assert!(underlined(6) && underlined(7) && underlined(8) && !underlined(5));

    // Selecting paints the selection color behind the letters.
    let (cw, ch) = term.cell_px();
    let scale = 2.0;
    let at = |col: f32, row: u32| (col * cw as f32 / scale, (row as f32 + 0.5) * ch as f32 / scale);
    term.select(Select::Press, at(0.25, 0));
    term.select(Select::Drag, at(3.75, 0));
    term.select(Select::Release, at(3.75, 0));
    let selected = shoot(&gpu, &term, true, 2.0);
    assert_eq!(selected.at(0, 1), [selection.0, selection.1, selection.2], "the top-left of the selected cell");
    assert_eq!(selected.at(4 * cw - 1, ch - 1), [selection.0, selection.1, selection.2]);
    assert_eq!(selected.at(4 * cw + 1, ch - 1), bg, "the cell after the selection");
    term.clear_selection();

    // A focused block cursor is the cursor color; unfocused it's an outline with a hollow middle.
    let cursor = term.config().theme.cursor;
    term.write(b"\x1b[1;30H");
    let hollow = shoot(&gpu, &term, true, 2.0);
    let (cx, cy) = (29 * cw, 0);
    assert_eq!(hollow.at(cx, cy + ch / 2), [cursor.0, cursor.1, cursor.2], "outline's left edge");
    assert_eq!(hollow.at(cx + cw / 2, cy + ch / 2), bg, "hollow middle");
    term.set_focused(true);
    let solid = shoot(&gpu, &term, true, 2.0);
    assert_eq!(solid.at(cx + cw / 2, cy + ch / 2), [cursor.0, cursor.1, cursor.2], "solid block");
}

#[test]
fn a_resized_view_redraws_at_its_new_grid() {
    let Some(gpu) = gpu() else { return };
    let term = terminal();
    let shot = shoot(&gpu, &term, true, 1.0);
    let (cw, ch) = shot.cell;
    // 320 x 160 points at scale 1, no padding.
    assert_eq!(term.size(), ((320 / cw) as u16, (160 / ch) as u16));
    let shot = shoot(&gpu, &term, true, 2.0);
    let (cw2, ch2) = shot.cell;
    assert_eq!(term.size(), ((640 / cw2) as u16, (320 / ch2) as u16));
    assert!(cw2 > cw && ch2 > ch, "bigger cells at a bigger scale");
}

#[test]
fn kitty_images_are_drawn_over_the_cells_they_cover() {
    let Some(gpu) = gpu() else { return };
    let term = terminal();
    shoot(&gpu, &term, true, 1.0);
    // A 1x1 red PNG shown over two cells of the first row.
    term.write(b"\x1b[2J\x1b[H\x1b_Ga=T,f=100,i=7,c=2,r=1,q=2;iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR4nGP4z8DwHwAFAAH/iZk9HQAAAABJRU5ErkJggg==\x1b\\");
    let shot = shoot(&gpu, &term, true, 1.0);
    let (cw, ch) = shot.cell;
    for (x, y) in [(1, 1), (2 * cw - 2, ch - 2), (cw, ch / 2)] {
        assert_eq!(shot.at(x, y), [255, 0, 0], "inside the image at {x},{y}");
    }
    assert_eq!(shot.at(2 * cw + 2, ch / 2), [0x21, 0x25, 0x2b], "past it");
}
