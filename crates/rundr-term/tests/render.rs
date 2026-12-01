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
/// into a plain target, rune's default) or as a linear-light one (blending in linear light into
/// an sRGB target, `OFFSCREEN_FORMAT_LINEAR`). Both are asked for explicitly: rune's defaults have
/// been sRGB blending off screen too since `OFFSCREEN_FORMAT` became the plain `Rgba8Unorm`, so
/// leaving the linear case to them would draw the first case twice.
fn shoot(gpu: &Gpu, term: &Terminal, srgb: bool, scale: f32) -> Shot {
    let (w, h) = ((320.0 * scale) as u32, (160.0 * scale) as u32);
    let format = if srgb { rune::render::OFFSCREEN_FORMAT } else { rune::render::OFFSCREEN_FORMAT_LINEAR };
    let mut renderer = Renderer::new(&gpu.device, format);
    let mut rt = Runtime::new(Fixture { term: term.clone() }, view, (320.0, 160.0), Env::new(true, scale));
    rt.set_srgb_blend(srgb);
    renderer.set_srgb_blend(srgb);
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
fn find_matches_are_washed_and_the_current_one_has_its_own_colour() {
    let Some(gpu) = gpu() else { return };
    let term = terminal();
    shoot(&gpu, &term, true, 1.0);
    // The blanks between the letters show the wash alone: a pixel there is the colour exactly.
    term.write(b"\x1b[2J\x1b[Hx y z\r\n...\r\nx y z");
    let theme = term.config().theme;
    let rgb = |c: rundr_term::Rgb| [c.0, c.1, c.2];
    assert_eq!(term.find("x y z", false).total, 2);
    let lit = shoot(&gpu, &term, true, 1.0);
    assert_eq!(lit.cell(1, 2), rgb(theme.find_current), "the newest match is the current one");
    assert_eq!(lit.cell(1, 0), rgb(theme.find_match), "the other is washed");
    assert_eq!(lit.cell(1, 1), rgb(theme.bg), "nothing else is");
    assert_eq!(lit.cell(5, 0), rgb(theme.bg), "the wash ends with the match");
    term.find_step(true);
    let stepped = shoot(&gpu, &term, true, 1.0);
    assert_eq!((stepped.cell(1, 0), stepped.cell(1, 2)), (rgb(theme.find_current), rgb(theme.find_match)), "stepping moves the colour");
    term.find_clear();
    let clear = shoot(&gpu, &term, true, 1.0);
    assert_eq!((clear.cell(1, 0), clear.cell(1, 2)), (rgb(theme.bg), rgb(theme.bg)), "closing the find takes the wash off");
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

/// A terminal in the shipped mono, so the pixels don't depend on the machine's fonts.
fn plex(smoothing: rundr_term::Smoothing, fg: rundr_term::Rgb, bg: rundr_term::Rgb) -> Terminal {
    let mut config = Config {
        font_family: "IBM Plex Mono".into(),
        font_size: 13.0,
        extra_fonts: vec![std::sync::Arc::from(rune_theme_opencode::FONTS[1])],
        padding: [0.0, 0.0],
        smoothing,
        ..Config::default()
    };
    config.theme.fg = fg;
    config.theme.bg = bg;
    Terminal::new(config)
}

/// The width in pixels of the vertical bar `|` in cell 0 of the first row: its ink across a middle row, as a share of the
/// difference between ink and ground.
fn bar(gpu: &Gpu, smoothing: rundr_term::Smoothing, fg: rundr_term::Rgb, bg: rundr_term::Rgb, scale: f32) -> f32 {
    let term = plex(smoothing, fg, bg);
    shoot(gpu, &term, true, scale);
    term.write(b"\x1b[2J\x1b[H|");
    let shot = shoot(gpu, &term, true, scale);
    let (cw, ch) = shot.cell;
    let y = ch / 2;
    (0..cw).map(|x| (shot.at(x, y)[0] as f32 - bg.0 as f32) / (fg.0 as f32 - bg.0 as f32)).sum()
}

#[test]
fn text_is_thickened_on_screen_by_the_brightness_of_its_ink() {
    use rundr_term::{Rgb, Smoothing};
    let Some(gpu) = gpu() else { return };
    // Graphite's text on its ground, and paper's: light ink on dark and dark ink on white.
    let dark_ground = (Rgb(0xd2, 0xd4, 0xd9), Rgb(0x17, 0x19, 0x1d));
    let light_ground = (Rgb(0x25, 0x27, 0x2c), Rgb(0xff, 0xff, 0xff));
    for scale in [1.0f32, 2.0] {
        let ppem = 13.0 * scale;
        let plain_dark = bar(&gpu, Smoothing::Off, dark_ground.0, dark_ground.1, scale);
        let plain_light = bar(&gpu, Smoothing::Off, light_ground.0, light_ground.1, scale);
        assert!((plain_dark - plain_light).abs() < 0.02, "{scale}: off draws the same bar on both grounds: {plain_dark:.2} {plain_light:.2}");
        let grew_dark = bar(&gpu, Smoothing::On, dark_ground.0, dark_ground.1, scale) - plain_dark;
        let grew_light = bar(&gpu, Smoothing::On, light_ground.0, light_ground.1, scale) - plain_light;
        // The model: a stem gains twice the radius, by the ink's bucket (3 for graphite's text, 0 for paper's).
        let (want_dark, want_light) = (2.0 * 0.93 * (13.0 * 0.0058 + (13.0 * 0.0025 * 3.0)) * scale as f64, 2.0 * 0.93 * 13.0 * 0.0058 * scale as f64);
        let cap = 2.0 * 0.3 * 0.93;
        let (want_dark, want_light) = (want_dark.min(cap), want_light.min(cap));
        assert!((grew_dark as f64 - want_dark).abs() < 0.08, "{scale} (ppem {ppem}): light ink grew {grew_dark:.2}, the model says {want_dark:.2}");
        assert!((grew_light as f64 - want_light).abs() < 0.08, "{scale} (ppem {ppem}): dark ink grew {grew_light:.2}, the model says {want_light:.2}");
        assert!(grew_dark > grew_light + 0.1, "{scale}: light ink on dark is firmer than dark on light");
        // `Auto` is what rune's own text does here: macOS dilates it, everywhere else rune draws Chromium's weight, plain.
        let auto = bar(&gpu, Smoothing::Auto, dark_ground.0, dark_ground.1, scale);
        let want_auto = if cfg!(target_os = "macos") { plain_dark + grew_dark } else { plain_dark };
        assert!((auto - want_auto).abs() < 0.01, "{scale}: auto {auto:.2}, wanted {want_auto:.2}");
    }
}

#[test]
fn thickening_leaves_cells_and_sprites_alone() {
    use rundr_term::{Rgb, Smoothing};
    let Some(gpu) = gpu() else { return };
    let (fg, bg) = (Rgb(0xd2, 0xd4, 0xd9), Rgb(0x17, 0x19, 0x1d));
    // Box drawing, blocks, a powerline separator and an emoji (when the machine has a font for it), then text.
    let text = "\u{2500}\u{2502}\u{256d}\u{2588}\u{2593}\u{e0b0}\u{1f600}";
    let shots: Vec<Shot> = [Smoothing::Off, Smoothing::On]
        .into_iter()
        .map(|smoothing| {
            let term = plex(smoothing, fg, bg);
            shoot(&gpu, &term, true, 2.0);
            term.write(format!("\x1b[2J\x1b[H{text}").as_bytes());
            shoot(&gpu, &term, true, 2.0)
        })
        .collect();
    let ((off, on), (cw, ch)) = ((&shots[0], &shots[1]), shots[0].cell);
    assert_eq!(shots[1].cell, (cw, ch), "the same cells");
    for col in 0..6 {
        for y in 0..ch {
            for x in 0..cw {
                assert_eq!(on.at(col * cw + x, y), off.at(col * cw + x, y), "cell {col} ({x},{y}) differs: a sprite is not text");
            }
        }
    }
    // An emoji takes two cells and is the same too (nothing to compare when no font draws it: the cells are blank in both).
    for y in 0..ch {
        for x in 0..2 * cw {
            assert_eq!(on.at(6 * cw + x, y), off.at(6 * cw + x, y), "emoji ({x},{y})");
        }
    }
}

/// A terminal in OpenMono as the app bundles it (the three faces and its Nerd Font icons), so the pixels don't depend on the machine's fonts.
fn open_mono() -> Terminal {
    let files: [&[u8]; 4] = [
        include_bytes!("../../../app/assets/fonts/OpenMono-Regular.ttf"),
        include_bytes!("../../../app/assets/fonts/OpenMono-Bold.ttf"),
        include_bytes!("../../../app/assets/fonts/OpenMono-Italic.ttf"),
        include_bytes!("../../../app/assets/fonts/OpenMono-Icons.ttf"),
    ];
    let mut config = Config {
        font_family: "OpenMono".into(),
        font_size: 14.0,
        extra_fonts: files.map(std::sync::Arc::from).to_vec(),
        padding: [0.0, 0.0],
        ..Config::default()
    };
    config.theme.bg = rundr_term::Rgb(0x21, 0x25, 0x2b);
    Terminal::new(config)
}

#[test]
fn nerd_font_icons_are_drawn_from_the_bundled_font() {
    let Some(gpu) = gpu() else { return };
    let term = open_mono();
    shoot(&gpu, &term, true, 3.0);
    // Powerline arrow, Font Awesome terminal, Devicons git branch, Codicons git-branch, Material Design folder: each in its own cell, a space between (an icon's ink may spill into it).
    term.write("\x1b[2J\x1b[H\u{e0b0} \u{f121} \u{e725} \u{ea68} \u{f07b} \u{e0b2}\r\n\x1b[1;36m\u{e725} main\x1b[0m \x1b[3mitalic\x1b[0m \x1b[1mbold\x1b[0m".as_bytes());
    let shot = shoot(&gpu, &term, true, 3.0);
    let bg = [0x21, 0x25, 0x2b];
    // Cells 0 (a powerline sprite), 2, 4, 6, 8 and 10 hold icons: not one is blank.
    for col in [0, 2, 4, 6, 8, 10] {
        assert!(shot.inked(col, 0, bg), "cell {col} holds an icon, not a blank");
    }
    // Where a developer looks: the picture is kept when the run is asked to (RUNDR_PROOF_DIR, a PPM that `magick` or PIL reads).
    if let Ok(dir) = std::env::var("RUNDR_PROOF_DIR") {
        let (w, h) = (shot.width, shot.pixels.len() as u32 / 4 / shot.width);
        let mut ppm = format!("P6\n{w} {h}\n255\n").into_bytes();
        ppm.extend(shot.pixels.chunks(4).flat_map(|p| [p[0], p[1], p[2]]));
        std::fs::write(std::path::Path::new(&dir).join("terminal-open-mono-nerd.ppm"), ppm).expect("the proof directory is writable");
    }
}
