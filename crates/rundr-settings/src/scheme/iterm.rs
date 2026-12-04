//! iTerm2's `.itermcolors`: an XML property list of colour dictionaries (`Ansi 0 Color` … `Ansi 15 Color`, `Background Color`, `Foreground Color`, `Cursor Color`,
//! `Cursor Text Color`, `Selection Color`, `Selected Text Color`), each with `Red Component`, `Green Component`, `Blue Component` between 0 and 1 and a `Color Space`.
//!
//! sRGB is read as it is. **Display P3** is converted to sRGB (the same transfer curve, the P3 to sRGB matrix through XYZ, clipped to the sRGB gamut). **Calibrated** (the old
//! generic RGB of macOS, a 1.8 gamma) and any space that is not named are read as sRGB: that is an approximation, a slightly different tone.

use super::{Problem, Rgb, Variant};

/// A tag or a run of text of a plist.
enum Tok<'a> {
    Open(&'a str),
    Close(&'a str),
    Empty,
    Text(&'a str),
}

fn tokens(text: &str) -> Vec<Tok<'_>> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(at) = rest.find('<') {
        let before = rest[..at].trim();
        if !before.is_empty() {
            out.push(Tok::Text(before));
        }
        rest = &rest[at..];
        // Comments, the declaration and the doctype carry nothing.
        let end = if rest.starts_with("<!--") { rest.find("-->").map(|e| e + 3) } else { rest.find('>').map(|e| e + 1) };
        let Some(end) = end else { break };
        let tag = &rest[1..end - 1];
        rest = &rest[end..];
        if tag.starts_with('?') || tag.starts_with('!') {
            continue;
        }
        if let Some(close) = tag.strip_prefix('/') {
            out.push(Tok::Close(close.trim()));
        } else if tag.ends_with('/') {
            out.push(Tok::Empty);
        } else {
            out.push(Tok::Open(tag.split_whitespace().next().unwrap_or("")));
        }
    }
    out
}

/// One colour dictionary: its three components and its space.
#[derive(Default)]
struct Colour {
    red: Option<String>,
    green: Option<String>,
    blue: Option<String>,
    space: String,
}

/// The colour dictionaries of the top dictionary, by key.
fn colours(text: &str) -> Result<Vec<(String, Colour)>, Problem> {
    let toks = tokens(text);
    let mut i = 0;
    let mut found = Vec::new();
    // Skip to the top dictionary: `<plist><dict>`.
    while i < toks.len() && !matches!(toks[i], Tok::Open("dict")) {
        i += 1;
    }
    if i == toks.len() {
        return Err(Problem("not a property list: there is no <dict>".to_owned()));
    }
    i += 1;
    while i < toks.len() {
        match &toks[i] {
            Tok::Open("key") => {
                let Some(Tok::Text(key)) = toks.get(i + 1) else { return Err(Problem("a <key> has no name".to_owned())) };
                i += 3;
                if matches!(toks.get(i), Some(Tok::Open("dict"))) {
                    let mut c = Colour::default();
                    i += 1;
                    while i < toks.len() && !matches!(toks[i], Tok::Close("dict")) {
                        if let (Tok::Open("key"), Some(Tok::Text(k))) = (&toks[i], toks.get(i + 1)) {
                            // key, </key>, then the value: `<real>x</real>` or `<string>x</string>`.
                            if let (Some(Tok::Open(_)), Some(Tok::Text(v))) = (toks.get(i + 3), toks.get(i + 4)) {
                                match *k {
                                    "Red Component" => c.red = Some((*v).to_owned()),
                                    "Green Component" => c.green = Some((*v).to_owned()),
                                    "Blue Component" => c.blue = Some((*v).to_owned()),
                                    "Color Space" => c.space = (*v).to_owned(),
                                    _ => {}
                                }
                            }
                            i += 3;
                        } else {
                            i += 1;
                        }
                    }
                    found.push(((*key).to_owned(), c));
                } else {
                    // A value that is not a colour (a number, a flag, a string): one token or a pair.
                    while i < toks.len() && !matches!(toks[i], Tok::Close(_) | Tok::Empty) {
                        i += 1;
                    }
                }
            }
            _ => i += 1,
        }
    }
    Ok(found)
}

fn to_linear(v: f32) -> f32 {
    if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
}

fn from_linear(v: f32) -> f32 {
    if v <= 0.003_130_8 { v * 12.92 } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 }
}

/// A Display P3 colour (components 0 to 1) as sRGB: linearise (P3 has sRGB's curve), the P3 to sRGB matrix, clip to the gamut, encode.
pub fn p3_to_srgb([r, g, b]: [f32; 3]) -> [f32; 3] {
    let (r, g, b) = (to_linear(r), to_linear(g), to_linear(b));
    let out = [
        1.224_940_2 * r - 0.224_940_4 * g,
        -0.042_056_9 * r + 1.042_057_1 * g,
        -0.019_637_6 * r - 0.078_636_1 * g + 1.098_273_5 * b,
    ];
    out.map(|v| from_linear(v.clamp(0.0, 1.0)))
}

fn rgb_of(key: &str, c: &Colour) -> Result<Rgb, Problem> {
    let part = |name: &str, v: &Option<String>| -> Result<f32, Problem> {
        let v = v.as_deref().ok_or_else(|| Problem(format!("\"{key}\" has no {name} Component")))?;
        match v.trim().parse::<f32>() {
            Ok(x) if (0.0..=1.0).contains(&x) => Ok(x),
            _ => Err(Problem(format!("\"{key}\": {name} Component is {v:?}, not a number from 0 to 1"))),
        }
    };
    let rgb = [part("Red", &c.red)?, part("Green", &c.green)?, part("Blue", &c.blue)?];
    let rgb = if c.space.eq_ignore_ascii_case("P3") || c.space.eq_ignore_ascii_case("Display P3") { p3_to_srgb(rgb) } else { rgb };
    Ok(rgb.map(|v| (v * 255.0).round() as u8))
}

/// A `.itermcolors` file as one variant. All of it or the key that is wrong.
pub fn parse(text: &str) -> Result<Variant, Problem> {
    let all = colours(text)?;
    let find = |key: &str| all.iter().find(|(k, _)| k == key).map(|(_, c)| c);
    let need = |key: &str| find(key).ok_or_else(|| Problem(format!("\"{key}\" is missing"))).and_then(|c| rgb_of(key, c));
    let option = |key: &str| find(key).map(|c| rgb_of(key, c)).transpose();
    let mut palette = [[0; 3]; 16];
    for (i, slot) in palette.iter_mut().enumerate() {
        *slot = need(&format!("Ansi {i} Color"))?;
    }
    Ok(Variant {
        palette,
        background: need("Background Color")?,
        foreground: need("Foreground Color")?,
        cursor: option("Cursor Color")?,
        cursor_text: option("Cursor Text Color")?,
        selection_background: option("Selection Color")?,
        selection_foreground: option("Selected Text Color")?,
    })
}
