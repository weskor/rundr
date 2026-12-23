//! Frame time of a full 200x60 screen of changing colored text, offscreen on the local GPU:
//! `cargo run --release -p rundr-term --example bench`.
//!
//! Every frame rewrites every cell (so no row is reused), then runs rune's frame and the
//! compositor, and waits for the GPU to finish (no readback). Times are wall clock per frame.

use rundr_term::{Config, Hooks, TermCompositor, Terminal, terminal_view};
use rune::compose::{Compositor, Frame};
use rune::render::{Gpu, Offscreen, Renderer};
use rune::{Cx, El, Env, Runtime};
use std::time::Instant;

struct Fixture {
    term: Terminal,
}

fn view(s: &Fixture, cx: &mut Cx<Fixture>) -> El {
    terminal_view(&s.term, cx.env().scale, Hooks::<Fixture>::new())
}

fn screen(frame: u64, cols: u64, rows: u64, color: bool) -> String {
    let mut out = String::from("\x1b[H");
    for y in 0..rows {
        for x in 0..cols {
            let ch = (b'!' + ((x + y + frame) % 90) as u8) as char;
            if color {
                let (fg, bg) = ((frame + x + y * 3) % 256, (frame * 7 + y + x / 4) % 256);
                out.push_str(&format!("\x1b[38;5;{fg};48;5;{bg}m{ch}"));
            } else {
                out.push(ch);
            }
        }
        if y + 1 < rows {
            out.push_str("\x1b[0m\r\n");
        }
    }
    out
}

fn main() {
    let gpu = Gpu::headless();
    for scale in [1.0f32, 2.0] {
        let term = Terminal::new(Config { padding: [0.0, 0.0], ..Config::default() });
        let (cw, ch) = {
            term.resize_to_px(100, 100, scale);
            term.cell_px()
        };
        let (w, h) = (200 * cw, 60 * ch);
        let viewport = (w as f32 / scale, h as f32 / scale);
        let format = rune::wgpu::TextureFormat::Rgba8Unorm;
        let mut renderer = Renderer::new(&gpu.device, format);
        renderer.set_srgb_blend(true);
        let mut rt = Runtime::new(Fixture { term: term.clone() }, view, viewport, Env::new(true, scale));
        rt.set_srgb_blend(true);
        rt.frame(0.0);
        rt.frame(1.0 / 60.0);
        assert_eq!(term.size(), (200, 60));
        let target = Offscreen::with_format(&gpu.device, w, h, format);
        let mut compositor = TermCompositor::new();
        for color in [true, false] {
            let mut times = Vec::new();
            for frame in 0..130u64 {
                term.write(screen(frame, 200, 60, color).as_bytes());
                let started = Instant::now();
                rt.frame(1.0 / 60.0);
                let mut encoder = gpu.device.create_command_encoder(&Default::default());
                {
                    let mut f = Frame { device: &gpu.device, queue: &gpu.queue, encoder: &mut encoder, target: &target.view, format, size: (w, h), dt: 1.0 / 60.0, update_ms: 0.0, rt: &mut rt, ui: &mut renderer };
                    Compositor::<Fixture>::render(&mut compositor, &mut f);
                }
                gpu.queue.submit([encoder.finish()]);
                gpu.device.poll(rune::wgpu::PollType::wait_indefinitely()).expect("poll");
                times.push(started.elapsed().as_secs_f64() * 1000.0);
            }
            // The first frames fill the glyph atlas.
            let mut steady = times[30..].to_vec();
            steady.sort_by(f64::total_cmp);
            let mean = steady.iter().sum::<f64>() / steady.len() as f64;
            println!(
                "scale {scale}: {w}x{h} px, cells {cw}x{ch}, {}: mean {mean:.2} ms, p50 {:.2}, p95 {:.2}, max {:.2} (first frame {:.1} ms)",
                if color { "256 colors" } else { "one color" },
                steady[steady.len() / 2],
                steady[steady.len() * 95 / 100],
                steady[steady.len() - 1],
                times[0],
            );
        }
        if let Some(summary) = Compositor::<Fixture>::summary(&mut compositor, &gpu.device) {
            println!("  {summary}");
        }
    }
}
