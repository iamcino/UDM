//! UDM's icons, drawn for the material they sit on.
//!
//! One table holds the drawings (`assets/glyphs/set.tsv`): the main line, and
//! the one piece that completes it, as a line, as a shape or both. Each look
//! then makes them the way its material is made: glaze over cobalt, tinted
//! glass, a folded strip, a brush stroke, a stitched thread. So an icon is
//! shaped by the theme instead of only taking its colour.

use std::cell::RefCell;
use std::fmt::Write as _;

use slint::{Image, ModelRc, VecModel};

const TABLE: &str = include_str!("../assets/glyphs/set.tsv");

pub use crate::logo::Look;

/// One row of the table, on a 20 unit grid.
struct Drawing<'a> {
    #[cfg_attr(not(test), allow(dead_code))]
    name: &'a str,
    body: &'a str,
    piece: &'a str,
    shape: &'a str,
    /// Says something by itself: "red", "amber", "green". A kind of file has
    /// a dye of its own, see [`dye`]. Empty follows the accent.
    tone: &'a str,
}

fn drawings() -> impl Iterator<Item = Drawing<'static>> {
    TABLE.lines().map(|row| {
        let mut cells = row.split('\t');
        let mut next = || cells.next().unwrap_or("");
        Drawing {
            name: next(),
            body: next(),
            piece: next(),
            shape: next(),
            tone: next(),
        }
    })
}

type Rgb = [u8; 3];

/// Colour of a piece that means something, readable on the window.
fn tone(name: &str, dark: bool) -> Option<&'static str> {
    Some(match (name, dark) {
        ("red", false) => "#c42b1c",
        ("red", true) => "#ff8f85",
        ("amber", false) => "#a35a00",
        ("amber", true) => "#f5b942",
        ("green", false) => "#1a7f4b",
        ("green", true) => "#5fd394",
        _ => return None,
    })
}

/// Colour of a kind of file, so a list can be told apart at a glance. The
/// tiles in `CategoryIcons` have the same ones. Cobalt porcelain and ink know
/// one colour only; there the drawing alone says it.
fn dye(name: &str, look: Look, dark: bool) -> Option<&'static str> {
    if matches!(look, Look::Porcelain | Look::Ink) {
        return None;
    }
    let (light, night) = match name {
        "blue" => ("#1f5fbf", "#8ab4ff"),
        "pink" => ("#b8326e", "#ff9cc4"),
        "violet" => ("#6d3fc4", "#c3a6ff"),
        "leaf" => ("#1a7f4b", "#5fd394"),
        "sand" => ("#a35a00", "#f5b942"),
        "teal" => ("#0b7285", "#6fd3e3"),
        "clay" => ("#9a4a2a", "#e8a88c"),
        _ => return None,
    };
    Some(if dark { night } else { light })
}

struct Pen {
    svg: String,
    ends: &'static str,
}

impl Pen {
    fn line(&mut self, path: &str, colour: &str, width: f32, more: &str) {
        if !path.is_empty() {
            let ends = self.ends;
            let _ = write!(
                self.svg,
                r#"<path d="{path}" fill="none" stroke="{colour}" stroke-width="{width}" {ends} {more}/>"#
            );
        }
    }

    fn fill(&mut self, path: &str, colour: &str, more: &str) {
        if !path.is_empty() {
            let _ = write!(
                self.svg,
                r#"<path d="{path}" fill="{colour}" fill-rule="evenodd" {more}/>"#
            );
        }
    }
}

const ROUND: &str = r#"stroke-linecap="round" stroke-linejoin="round""#;
/// Cut and folded, never rounded.
const CUT: &str = r#"stroke-linecap="butt" stroke-linejoin="miter""#;

/// The closed outlines of a path. Glass has a body there, not only an edge.
fn closed(path: &str) -> String {
    path.split_inclusive('z')
        .filter(|part| part.ends_with('z'))
        .filter_map(|part| part.rfind('M').map(|from| &part[from..]))
        .collect()
}

fn svg(drawing: &Drawing, seed: usize, look: Look, dark: bool, accent: Rgb) -> String {
    let Drawing {
        body, piece, shape, ..
    } = *drawing;
    let own = tone(drawing.tone, dark).or_else(|| dye(drawing.tone, look, dark));
    let pick = |light: &'static str, night: &'static str| if dark { night } else { light };
    let mut pen = Pen {
        svg: String::with_capacity(1600),
        ends: ROUND,
    };
    pen.svg.push_str(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="20" viewBox="0 0 20 20">"#,
    );
    match look {
        Look::Plain => {
            let [r, g, b] = accent;
            let accent = format!("#{r:02x}{g:02x}{b:02x}");
            let colour = own.unwrap_or(&accent);
            pen.line(body, pick("#1b1a19", "#f4f1ee"), 1.5, "");
            pen.line(piece, colour, 1.7, "");
            pen.fill(shape, colour, "");
        }
        // A burnt stick, chipped at its ends, and the piece is what still
        // burns: brightest in its core.
        Look::Ember => {
            let hot = |heat: f32| {
                let [r, g, b] = crate::ember::flame(accent, heat);
                format!("#{r:02x}{g:02x}{b:02x}")
            };
            let (rim, core) = if dark { (0.42, 0.95) } else { (0.22, 0.55) };
            let (rim, core) = match own {
                Some(own) => (own.to_string(), own.to_string()),
                None => (hot(rim), hot(core)),
            };
            let _ = write!(
                pen.svg,
                r##"<defs><linearGradient id="g" gradientUnits="userSpaceOnUse" x1="10" y1="18" x2="10" y2="2"><stop offset="0" stop-color="{core}"/><stop offset="1" stop-color="{rim}"/></linearGradient></defs>"##
            );
            pen.line(body, pick("#2a2523", "#e6dfd7"), 1.7, "");
            pen.line(
                body,
                pick("#8d837a", "#8b8078"),
                0.4,
                r#"stroke-dasharray="2.3 3.1" opacity="0.8""#,
            );
            pen.line(piece, &rim, 3.4, r#"opacity="0.28""#);
            pen.line(piece, "url(#g)", 2.2, "");
            pen.line(shape, &rim, 1.4, r#"opacity="0.28""#);
            pen.fill(shape, "url(#g)", "");
        }
        // Cobalt under the glaze, and on the piece the small sharp light that
        // only a hard glaze gives back.
        Look::Porcelain => {
            let deep = own.unwrap_or(pick("#173f9e", "#a9c6ff"));
            let pale = own.unwrap_or(pick("#3f74d8", "#dbe8ff"));
            let _ = write!(
                pen.svg,
                r##"<defs><linearGradient id="g" gradientUnits="userSpaceOnUse" x1="4" y1="2" x2="14" y2="17"><stop offset="0" stop-color="{pale}"/><stop offset="1" stop-color="{deep}"/></linearGradient><clipPath id="c"><path d="{shape}"/></clipPath></defs>"##
            );
            pen.line(body, pick("#173f9e", "#a9c6ff"), 1.7, "");
            pen.line(piece, "url(#g)", 2.7, "");
            pen.line(
                piece,
                "#fff",
                0.55,
                r#"opacity="0.8" transform="translate(-0.55 -0.6)""#,
            );
            pen.fill(shape, "url(#g)", "");
            if !shape.is_empty() {
                pen.svg.push_str(r##"<g clip-path="url(#c)">"##);
                pen.line(
                    shape,
                    "#fff",
                    0.9,
                    r#"opacity="0.55" transform="translate(0.7 0.8)""#,
                );
                pen.svg.push_str("</g>");
            }
        }
        // Tinted panes: the body lets light through, the edge collects it.
        Look::Glass => {
            let pane = pick("#0f56cf", "#8fdcff");
            let second = own.unwrap_or(pick("#0b93c9", "#6f9bff"));
            let edge = pick("#ffffff", "#f2fdff");
            pen.fill(
                &closed(body),
                pane,
                pick(r#"opacity="0.16""#, r#"opacity="0.22""#),
            );
            pen.line(body, pane, 2.0, r#"opacity="0.87""#);
            pen.line(
                body,
                edge,
                0.45,
                r#"opacity="0.7" transform="translate(-0.4 -0.45)""#,
            );
            pen.line(piece, second, 2.8, r#"opacity="0.88""#);
            pen.line(
                piece,
                edge,
                0.6,
                r#"opacity="0.95" transform="translate(-0.6 -0.6)""#,
            );
            pen.fill(shape, second, r#"opacity="0.88""#);
            pen.line(shape, edge, 0.45, r#"opacity="0.75""#);
        }
        // Strips with cut ends that lie on the sheet, and a fold across the
        // piece: one side faces the light, the other does not.
        Look::Paper => {
            pen.ends = CUT;
            let strip = pick("#a5432a", "#f0b27a");
            let lit = own.unwrap_or(pick("#e4794f", "#ffe0b0"));
            let turned = own.unwrap_or(strip);
            let shine = if own.is_some() { 0.7 } else { 1.0 };
            let under = pick("#7d2c1b", "#c26a34");
            let _ = write!(
                pen.svg,
                r##"<defs><linearGradient id="g" x1="0" y1="0" x2="1" y2="1"><stop offset="0.5" stop-color="{lit}" stop-opacity="{shine}"/><stop offset="0.5" stop-color="{turned}"/></linearGradient></defs>"##
            );
            pen.line(
                body,
                pick("#d9b99c", "#8a5230"),
                2.3,
                r#"opacity="0.7" transform="translate(0.35 0.55)""#,
            );
            pen.line(body, strip, 1.9, "");
            pen.line(
                piece,
                under,
                2.9,
                r#"opacity="0.35" transform="translate(0.3 0.5)""#,
            );
            pen.line(piece, lit, 2.7, "");
            pen.fill(
                shape,
                under,
                r#"opacity="0.35" transform="translate(0.35 0.55)""#,
            );
            pen.fill(shape, "url(#g)", "");
        }
        // A thin stroke and a loaded one. The fibres pull the edge about, and
        // the thin stroke is two hairs of the same brush.
        Look::Ink => {
            let ink = pick("#17171a", "#eceae4");
            let _ = write!(
                pen.svg,
                r##"<defs><filter id="f" x="-20%" y="-20%" width="140%" height="140%"><feTurbulence type="fractalNoise" baseFrequency="0.16 0.24" numOctaves="1" seed="{seed}"/><feDisplacementMap in="SourceGraphic" scale="1.1" xChannelSelector="R" yChannelSelector="G"/></filter></defs><g filter="url(#f)" transform="translate(0.3 0.3)">"##
            );
            pen.line(body, ink, 1.5, r#"opacity="0.9""#);
            pen.line(
                body,
                ink,
                1.1,
                r#"opacity="0.75" transform="translate(0.42 0.42)""#,
            );
            let loaded = own.unwrap_or(ink);
            pen.line(piece, loaded, 2.9, "");
            pen.fill(shape, loaded, "");
            pen.svg.push_str("</g>");
        }
        // Thick thread with the stitches showing.
        Look::Wool => {
            let green = pick("#1d5a45", "#8fd0ae");
            let red = own.unwrap_or(pick("#b3221c", "#ff8a7a"));
            pen.line(body, green, 2.1, "");
            pen.line(
                body,
                "#fff",
                0.5,
                r#"stroke-dasharray="0.9 1.5" opacity="0.75""#,
            );
            pen.line(piece, red, 3.0, "");
            pen.line(
                piece,
                "#fff",
                0.55,
                r#"stroke-dasharray="0.9 1.5" opacity="0.85""#,
            );
            pen.fill(shape, red, "");
            pen.line(
                shape,
                "#fff",
                0.45,
                r#"stroke-dasharray="0.8 1.3" opacity="0.7""#,
            );
        }
        // Inlay: a groove cut in the coat with gold rubbed into it, and the
        // piece in cinnabar with a gold rim. Polished, so a line of light.
        Look::Lacquer => {
            let groove = pick("#3d160d", "#8a5a1e");
            let gold = pick("#d79b35", "#f7d488");
            let cinnabar = own.unwrap_or(pick("#b3261a", "#e8583a"));
            pen.line(body, groove, 2.2, "");
            pen.line(body, gold, 0.75, "");
            pen.line(piece, pick("#5e130c", "#f0c063"), 3.4, "");
            pen.line(piece, cinnabar, 2.3, "");
            pen.line(
                piece,
                "#fff",
                0.5,
                r#"opacity="0.6" transform="translate(-0.45 -0.5)""#,
            );
            pen.fill(shape, cinnabar, "");
            pen.line(shape, gold, 0.8, "");
        }
    }
    pen.svg.push_str("</svg>\n");
    pen.svg
}

type Key = (Look, bool, Rgb);

thread_local! {
    /// The set in use. Every window shows the same one.
    static LAST: RefCell<Option<(Key, ModelRc<Image>)>> = const { RefCell::new(None) };
}

fn images(key: Key) -> ModelRc<Image> {
    LAST.with(|last| {
        let mut last = last.borrow_mut();
        if let Some((_, set)) = last.as_ref().filter(|(kept, _)| *kept == key) {
            return set.clone();
        }
        let (look, dark, accent) = key;
        let set: Vec<Image> = drawings()
            .enumerate()
            .map(|(i, drawing)| {
                let svg = svg(&drawing, i, look, dark, accent);
                Image::load_from_svg_data(svg.as_bytes()).unwrap_or_default()
            })
            .collect();
        let set = ModelRc::new(VecModel::from(set));
        *last = Some((key, set.clone()));
        set
    })
}

type MarkKey = (Look, bool, u32);

/// The pictures drawn so far. A window asks for a handful of sizes and the
/// themes are few, so nothing is ever thrown away.
static DRAWN: std::sync::Mutex<Vec<(MarkKey, Vec<u8>)>> = std::sync::Mutex::new(Vec::new());

/// The rabbit for a window, drawn once for each size and theme.
fn mark(look: Look, dark: bool, size: i32) -> Image {
    let size = size.clamp(0, 512) as u32;
    if size == 0 || look == Look::Plain {
        return Image::default();
    }
    let key = (look, dark, size);
    let mut drawn = DRAWN.lock().unwrap_or_else(|e| e.into_inner());
    if !drawn.iter().any(|(own, _)| *own == key) {
        let Some(picture) = crate::logo::draw(look, dark, size) else {
            return Image::default();
        };
        drawn.push((key, picture.take()));
    }
    let bytes = drawn.iter().find(|(own, _)| *own == key);
    bytes.map_or_else(Image::default, |(_, bytes)| {
        Image::from_rgba8_premultiplied(slint::SharedPixelBuffer::clone_from_slice(
            bytes, size, size,
        ))
    })
}

impl Look {
    /// By the place of a theme in `usagi::config::THEME_NAMES`.
    pub fn of_theme(theme: i32) -> Self {
        match theme {
            0 => Self::Ember,
            1 => Self::Porcelain,
            2 => Self::Glass,
            3 => Self::Paper,
            4 => Self::Ink,
            5 => Self::Wool,
            6 => Self::Lacquer,
            _ => Self::Plain,
        }
    }

    /// What a window shows now: contrast themes stay plain.
    pub fn of(state: &crate::UdmState<'_>) -> Self {
        if state.get_material() {
            Self::of_theme(state.get_theme_family())
        } else {
            Self::Plain
        }
    }
}

/// Gives a window its icons and the painter of the material, for the theme it
/// has now. Cheap when nothing changed.
pub fn dress(
    glyphs: &crate::Glyphs<'_>,
    theme: &crate::Theme<'_>,
    state: &crate::UdmState<'_>,
    material: &crate::Material<'_>,
) {
    if state.get_material() && !material.get_bound() {
        crate::ember_kit::bind(material);
    }
    glyphs.on_mark(|size, theme, dark| mark(Look::of_theme(theme), dark, size));
    material.set_touch_sounds(crate::sound::touches());
    let look = Look::of(state);
    state.set_see_through(look == Look::Glass && crate::kit_frame::backdrop_is_active_glass());
    let accent = theme.get_accent_text();
    let set = images((
        look,
        theme.get_dark(),
        [accent.red(), accent.green(), accent.blue()],
    ));
    if glyphs.get_set() != set {
        glyphs.set_set(set);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOOKS: [Look; 8] = [
        Look::Plain,
        Look::Ember,
        Look::Porcelain,
        Look::Glass,
        Look::Paper,
        Look::Ink,
        Look::Wool,
        Look::Lacquer,
    ];
    const LIGHT_ACCENT: Rgb = [0x09, 0x55, 0xb0];
    const DARK_ACCENT: Rgb = [0x7c, 0xc0, 0xff];

    #[test]
    fn every_icon_draws_in_every_look() {
        for look in LOOKS {
            for dark in [false, true] {
                for (i, drawing) in drawings().enumerate() {
                    let svg = svg(&drawing, i, look, dark, LIGHT_ACCENT);
                    let image = Image::load_from_svg_data(svg.as_bytes())
                        .unwrap_or_else(|_| panic!("{} in {look:?}: {svg}", drawing.name));
                    assert_eq!(image.size().width, 20, "{} in {look:?}", drawing.name);
                }
            }
        }
    }

    /// `Glyphs` picks an image by its place in the table.
    #[test]
    fn the_slint_side_keeps_the_order_of_the_table() {
        let slint = include_str!("../ui/glyphs.slint");
        for (i, drawing) in drawings().enumerate() {
            let name = drawing.name;
            let start =
                format!("out property <IconData> {name}: {{ asset: root.dressed ? root.set[{i}] :");
            assert!(slint.contains(&start), "{name} is not number {i}");
        }
        let count = slint.matches("root.dressed ? root.set[").count();
        assert_eq!(count, drawings().count());
    }

    /// The files for the default look come from the same table. After a change
    /// to it, run this test with UDM_WRITE_GLYPHS=1.
    #[test]
    fn the_default_files_match_the_table() {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/assets/glyphs/svg");
        let write = std::env::var_os("UDM_WRITE_GLYPHS").is_some();
        for (i, drawing) in drawings().enumerate() {
            for (sub, dark, accent) in [("", false, LIGHT_ACCENT), ("/dark", true, DARK_ACCENT)] {
                let path = format!("{dir}{sub}/{}.svg", drawing.name);
                let want = svg(&drawing, i, Look::Plain, dark, accent);
                if write {
                    std::fs::write(&path, &want).unwrap();
                }
                let have = std::fs::read_to_string(&path).unwrap_or_default();
                assert_eq!(have.replace("\r\n", "\n"), want, "{path} is out of date");
            }
        }
    }

    #[test]
    fn a_warning_keeps_its_colour_whatever_the_accent() {
        let (i, trash) = drawings()
            .enumerate()
            .find(|(_, drawing)| drawing.name == "trash")
            .unwrap();
        for look in LOOKS {
            assert!(
                svg(&trash, i, look, false, LIGHT_ACCENT).contains("#c42b1c"),
                "{look:?}"
            );
        }
    }
}
