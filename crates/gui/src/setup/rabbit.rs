//! The rabbit that a setup scene builds: its body takes colour from the feet up
//! to the ears while files are copied, and the cloud that is its tail falls into
//! place at the end.

use std::sync::Arc;

use cino_ui::scene::mark::{Bar, Mark, MarkPart};
use cino_ui::scene::{Canvas, Look as Scene};

use crate::logo::{self, Look, Piece};

/// Pixels of the kit's 256 wide square per unit of the logo's canvas. The rabbit
/// takes four fifths of the square, like the kit's own marks.
const FILL: f32 = 0.8;
const UNIT: f32 = FILL * logo::ZOOM / 4.0;

fn at(x: f32, y: f32) -> [f32; 2] {
    let (cx, cy) = logo::CENTRE;
    [128.0 + (x - cx) * UNIT, 128.0 + (y - cy) * UNIT]
}

/// The kit draws glass from these bars, and prints them on the wrapping paper.
/// In every other material the logo's own drawing is used.
pub fn mark() -> Mark {
    let deep = [[0.02, 0.27, 0.86], [0.10, 0.38, 0.98]];
    let clear = [[0.08, 0.56, 1.0], [0.30, 0.74, 1.0]];
    let cloud = [[0.62, 0.90, 1.0], [0.80, 0.97, 1.0]];
    let bar = |from: (f32, f32), to: (f32, f32), radius: f32, tint| Bar {
        from: at(from.0, from.1),
        to: at(to.0, to.1),
        radius: radius * UNIT,
        above: -999.0,
        below: 999.0,
        tint,
    };
    Mark {
        bars: vec![
            bar((512.0, 612.0), (512.0, 594.0), 226.0, deep),
            bar((400.0, 190.0), (438.0, 400.0), 50.0, clear),
            bar((598.0, 390.0), (672.0, 214.0), 46.0, clear),
            bar((672.0, 214.0), (780.0, 226.0), 40.0, clear),
            bar((520.0, 656.0), (520.0, 666.0), 104.0, cloud),
        ],
        flow: vec![at(512.0, 850.0), at(512.0, 480.0), at(512.0, 130.0)],
        paint: Some(Arc::new(picture)),
        hat: Some([58.0, 19.5, 0.56]),
        snow: Some([76.0, 36.0, 0.5]),
    }
}

fn look_of(scene: Scene) -> Look {
    match scene {
        Scene::Glass => Look::Glass,
        Scene::Paper => Look::Paper,
        Scene::Ink => Look::Ink,
        Scene::Christmas => Look::Wool,
        Scene::Tet => Look::Lacquer,
        Scene::Cinder => Look::Cinder,
        Scene::Porcelain => Look::Porcelain,
    }
}

fn picture(scene: Scene, dark: bool, part: MarkPart, side: usize) -> Canvas {
    let look = look_of(scene);
    let size = (side as f32 * FILL) as u32;
    let mut canvas = Canvas::new(side as f32, side as f32, 1.0);
    let edge = (side - size as usize) / 2;
    let pieces: &[Piece] = match part {
        MarkPart::Mold => &[Piece::Body, Piece::Last],
        MarkPart::Body => &[Piece::Body],
        MarkPart::Tip => &[Piece::Last],
    };
    for piece in pieces {
        let Some(drawn) = logo::piece(look, dark, *piece, size) else {
            continue;
        };
        for (row, line) in drawn.data().chunks_exact(size as usize * 4).enumerate() {
            let start = (row + edge) * side + edge;
            for (to, c) in canvas.pixels[start..].iter_mut().zip(line.chunks_exact(4)) {
                let left = 255 - u32::from(c[3]);
                for (to, c) in to.iter_mut().zip(c) {
                    *to = (u32::from(*c) + u32::from(*to) * left / 255).min(255) as u8;
                }
            }
        }
    }
    if part == MarkPart::Mold {
        let bare = bare(look, dark);
        for pixel in &mut canvas.pixels {
            *pixel = unfinished(*pixel, bare);
        }
    }
    canvas
}

/// The material before it has a colour.
fn bare(look: Look, dark: bool) -> [f32; 3] {
    match (look, dark) {
        (Look::Paper, false) => [0.90, 0.82, 0.71],
        (Look::Paper, true) => [0.40, 0.29, 0.22],
        (Look::Ink, false) => [0.62, 0.62, 0.63],
        (Look::Ink, true) => [0.40, 0.40, 0.42],
        (Look::Wool, false) => [0.90, 0.84, 0.74],
        (Look::Wool, true) => [0.56, 0.56, 0.60],
        (Look::Cinder, false) => [0.42, 0.39, 0.37],
        (Look::Cinder, true) => [0.24, 0.22, 0.21],
        (Look::Lacquer, _) => [0.24, 0.10, 0.07],
        (_, false) => [0.78, 0.83, 0.90],
        (_, true) => [0.33, 0.38, 0.49],
    }
}

/// Keeps the light and shade of the drawing and gives up its colour.
fn unfinished([r, g, b, a]: [u8; 4], bare: [f32; 3]) -> [u8; 4] {
    if a == 0 {
        return [0; 4];
    }
    let alpha = f32::from(a);
    let light = (0.30 * f32::from(r) + 0.59 * f32::from(g) + 0.11 * f32::from(b)) / alpha;
    let [r, g, b] = bare.map(|c| (c * (0.74 + 0.36 * light)).min(1.0) * alpha);
    [r as u8, g as u8, b as u8, a]
}
