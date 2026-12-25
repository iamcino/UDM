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
        flow: vec![at(512.0, 850.0), at(512.0, 130.0)],
        paint: Some(Arc::new(picture)),
        adapt: Some(Arc::new(|scene, mark| {
            let to = |x, y, size| placed(scene, [x, y, size]);
            for point in &mut mark.flow {
                let [x, y, _] = to(point[0], point[1], 1.0);
                *point = [x, y];
            }
            // On the upright ear, and on the fold of the other one.
            mark.hat = Some(to(58.0, 19.5, 0.56));
            mark.snow = Some(to(76.0, 36.0, 0.5));
        })),
        ..Mark::default()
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

/// The kit's square on the stage, in pixels of the window.
const SQUARE: f32 = 440.0;

/// How large the rabbit is in a scene, and how far from the middle of the square,
/// in pixels of the window. It has a place in the picture and covers nothing that
/// tells the story: on the ash beside the hearth, on the front ridge, at the lake,
/// on the bank between the swan and the bamboo, on the roof, above the firs.
fn place(scene: Scene) -> (f32, [f32; 2]) {
    match scene {
        Scene::Cinder => (0.76, [-90.0, 70.0]),
        Scene::Paper => (0.76, [0.0, 95.0]),
        Scene::Ink => (0.76, [-48.0, 90.0]),
        Scene::Porcelain => (0.72, [8.0, 107.0]),
        Scene::Tet => (0.80, [-105.0, -28.0]),
        Scene::Christmas => (0.72, [0.0, -38.0]),
        // Clear: the scene shows through it.
        Scene::Glass => (1.0, [0.0, 0.0]),
    }
}

/// Where a thing goes that was measured on a rabbit of full size: x, y and size.
fn placed(scene: Scene, [x, y, size]: [f32; 3]) -> [f32; 3] {
    let (k, by) = place(scene);
    let to = |v: f32, by: f32| 128.0 + (v - 128.0) * k + by * 256.0 / SQUARE;
    [to(x, by[0]), to(y, by[1]), size * k]
}

fn picture(scene: Scene, dark: bool, part: MarkPart, side: usize) -> Canvas {
    let look = look_of(scene);
    let (k, by) = place(scene);
    let size = (side as f32 * FILL * k) as u32;
    let edge = by.map(|by| ((side as f32 - size as f32) / 2.0 + by * side as f32 / SQUARE) as i32);
    let mut canvas = Canvas::new(side as f32, side as f32, 1.0);
    let pieces: &[Piece] = match part {
        MarkPart::Mold => &[Piece::Body, Piece::Last],
        MarkPart::Body => &[Piece::Body],
        MarkPart::Tip => &[Piece::Last],
    };
    let inside = 0..side as i32;
    for piece in pieces {
        let Some(drawn) = logo::piece(look, dark, *piece, size) else {
            continue;
        };
        for (i, c) in drawn.data().chunks_exact(4).enumerate() {
            let x = (i % size as usize) as i32 + edge[0];
            let y = (i / size as usize) as i32 + edge[1];
            if c[3] == 0 || !inside.contains(&x) || !inside.contains(&y) {
                continue;
            }
            over(&mut canvas.pixels[y as usize * side + x as usize], c);
        }
    }
    if part == MarkPart::Mold {
        let bare = bare(look, dark);
        for pixel in &mut canvas.pixels {
            *pixel = unfinished(*pixel, bare);
        }
        if scene == Scene::Cinder {
            stand(&mut canvas, side);
        }
    }
    canvas
}

fn over(to: &mut [u8; 4], c: &[u8]) {
    let left = 255 - u32::from(c[3]);
    for (to, c) in to.iter_mut().zip(c) {
        *to = (u32::from(*c) + u32::from(*to) * left / 255).min(255) as u8;
    }
}

/// The shadow under the feet of a rabbit that sits on the ground.
fn stand(canvas: &mut Canvas, side: usize) {
    let [x, y, unit] = placed(Scene::Cinder, [128.0, 214.0, side as f32 / 256.0]);
    let (x, y) = (x * side as f32 / 256.0, y * side as f32 / 256.0);
    for (i, pixel) in canvas.pixels.iter_mut().enumerate() {
        let across = ((i % side) as f32 - x) / (78.0 * unit);
        let along = ((i / side) as f32 - y) / (9.0 * unit);
        let near = (1.0 - across.hypot(along)).clamp(0.0, 1.0);
        let mut under = [0, 0, 0, (near * 130.0) as u8];
        over(&mut under, &*pixel);
        *pixel = under;
    }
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
