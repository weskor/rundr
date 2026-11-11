// One instanced quad pipeline for a terminal: solid rects, glyph coverage from the mask atlas,
// premultiplied color glyphs, and kitty images. Prepended with rune's CLIP_WGSL.

struct Globals {
    // The pass's target size, and the grid's top-left in it, device pixels.
    extent: vec2<f32>,
    origin: vec2<f32>,
    // The window position of the pass's top-left pixel (nonzero inside an isolated layer).
    window_origin: vec2<f32>,
    // Bit 0: colors are blended sRGB-encoded (rune's default); else linear.
    flags: u32,
    // How much a flight scales the grid about `origin` (1 at rest).
    scale: f32,
    clip: vec4<f32>,
    fade: vec4<u32>,
}

@group(0) @binding(0) var<uniform> g: Globals;
@group(1) @binding(0) var mask_tex: texture_2d<f32>;
@group(1) @binding(1) var color_tex: texture_2d<f32>;
@group(2) @binding(0) var image_tex: texture_2d<f32>;
@group(2) @binding(1) var image_samp: sampler;

struct VIn {
    @builtin(vertex_index) vi: u32,
    @location(0) rect: vec4<f32>,
    @location(1) uv: vec4<f32>,
    @location(2) color: vec4<f32>,
    @location(3) kind: u32,
}

struct VOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) @interpolate(flat) corner: vec2<f32>,
    @location(1) @interpolate(flat) uv0: vec2<f32>,
    @location(2) @interpolate(flat) color: vec4<f32>,
    @location(3) @interpolate(flat) kind: u32,
    @location(4) tex: vec2<f32>,
}

@vertex
fn vs(i: VIn) -> VOut {
    let c = vec2<f32>(f32(i.vi & 1u), f32((i.vi >> 1u) & 1u));
    let top_left = g.origin + i.rect.xy * g.scale;
    let p = top_left + c * i.rect.zw * g.scale;
    var o: VOut;
    o.pos = vec4<f32>(p.x / g.extent.x * 2.0 - 1.0, 1.0 - p.y / g.extent.y * 2.0, 0.0, 1.0);
    o.corner = top_left;
    o.uv0 = i.uv.xy;
    o.color = i.color;
    o.kind = i.kind;
    o.tex = c;
    return o;
}

fn to_linear(c: vec3<f32>) -> vec3<f32> {
    let lo = c / 12.92;
    let hi = pow((c + vec3<f32>(0.055)) / 1.055, vec3<f32>(2.4));
    return select(hi, lo, c <= vec3<f32>(0.04045));
}

@fragment
fn fs(i: VOut) -> @location(0) vec4<f32> {
    // Nearest, in the grid's own pixels: a scaled flight is brief.
    let texel = vec2<i32>(floor((i.pos.xy - i.corner) / g.scale) + i.uv0);
    // Always sampled: `textureSample` needs uniform control flow, and the kind isn't.
    let image = textureSampleLevel(image_tex, image_samp, i.tex, 0.0);
    let mask = textureLoad(mask_tex, texel, 0).r;
    let glyph = textureLoad(color_tex, texel, 0);
    var rgb = i.color.rgb;
    var a = i.color.a;
    if (i.kind == 1u) {
        a = a * mask;
    } else if (i.kind == 2u) {
        // Premultiplied: back to straight color for the encoding below.
        a = a * glyph.a;
        rgb = select(vec3<f32>(0.0), glyph.rgb / glyph.a, glyph.a > 0.0);
    } else if (i.kind == 3u) {
        a = a * image.a;
        rgb = image.rgb;
    }
    a = a * clip_alpha(i.pos.xy + g.window_origin, g.clip, g.fade);
    if ((g.flags & 1u) == 0u) {
        rgb = to_linear(rgb);
    }
    return vec4<f32>(rgb * a, a);
}
