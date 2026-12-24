//! What dresses the Christmas theme: the pictures knitted into the landscape,
//! the string of lights under the tabs, and the winter evening shown while
//! there is nothing to download.
//!
//! The lights are the overall progress: one more bulb comes on for every
//! step, and all of them burn when nothing is left. Nothing here moves by
//! itself.

use tiny_skia::{
    Color, FillRule, GradientStop, LineCap, Paint, PathBuilder, Pixmap, Point, RadialGradient,
    SpreadMode, Stroke, Transform,
};

type Rgb = [u8; 3];

const REINDEER: &[&str] = &[
    "........#.#.#.",
    "........#####.",
    "..........#...",
    ".........####.",
    ".........#####",
    "#.......###...",
    ".#########....",
    "..########....",
    "..########....",
    "..##....##....",
    "..#.#..#.#....",
    "..#.#..#.#....",
];
const FIR: &[&str] = &[
    "....#....",
    "...###...",
    "..#####..",
    "...###...",
    "..#####..",
    ".#######.",
    "..#####..",
    ".#######.",
    "#########",
    "....#....",
    "....#....",
];
const FLAKE: &[&str] = &[
    ".....#.....",
    "...#.#.#...",
    "....###....",
    ".#...#...#.",
    "..#..#..#..",
    "###########",
    "..#..#..#..",
    ".#...#...#.",
    "....###....",
    "...#.#.#...",
    ".....#.....",
];

/// One turn of the frieze: where each picture starts.
const FRIEZE: [(usize, &[&str]); 4] = [(1, FLAKE), (15, REINDEER), (32, FIR), (44, REINDEER)];
const TURN: usize = 60;
/// Rows below the pictures: the border of the jumper.
const HEM: i32 = 2;

/// Whether a stitch belongs to the white pattern. `crests` is the height of
/// the knitting in every column; a picture is only knitted where all of it
/// fits, so there is never half a reindeer.
pub fn pattern(column: usize, row: i32, crests: &[i32]) -> bool {
    if row < HEM {
        return row == 0 && column % 2 == 0;
    }
    let turn = column / TURN * TURN;
    FRIEZE.iter().any(|(start, picture)| {
        let from = turn + start;
        let (wide, tall) = (picture[0].len(), picture.len() as i32);
        let up = row - HEM;
        (from..from + wide).contains(&column)
            && up < tall
            && (from..from + wide).all(|c| crests.get(c).is_none_or(|top| *top > HEM + tall + 1))
            && picture[(tall - 1 - up) as usize].as_bytes()[column - from] == b'#'
    })
}

const BULBS: [Rgb; 4] = [
    [0xe5, 0x39, 0x2f],
    [0xf5, 0xb9, 0x3b],
    [0x35, 0xa8, 0x6b],
    [0x4c, 0x9b, 0xe8],
];
/// Bulbs between two hooks, and about how far the hooks are apart.
const BULBS_IN_SPAN: usize = 5;
const SPAN: f32 = 170.0;
/// Height of the string with its glow.
const LIGHTS: f32 = 32.0;

fn paint(colour: Rgb, alpha: f32) -> Paint<'static> {
    let mut paint = Paint {
        anti_alias: true,
        ..Default::default()
    };
    paint.set_color(tone(colour, alpha));
    paint
}

fn tone([r, g, b]: Rgb, alpha: f32) -> Color {
    Color::from_rgba8(r, g, b, (alpha.clamp(0.0, 1.0) * 255.0) as u8)
}

fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    std::array::from_fn(|i| (f32::from(a[i]) + (f32::from(b[i]) - f32::from(a[i])) * t) as u8)
}

/// The string of lights, `width` logical pixels from the first hook to the
/// last. `share` of the bulbs are on, from the left.
pub fn lights(width: f32, scale: f32, dark: bool, share: f32) -> Option<Pixmap> {
    let spans = (width / SPAN).round().max(1.0);
    let span = width / spans;
    let cable = |x: f32| {
        let t = (x / span).rem_euclid(1.0);
        1.0 + 4.0 * 5.5 * t * (1.0 - t)
    };
    let px = |v: f32| (v * scale).round().max(1.0) as u32;
    let mut out = Pixmap::new(px(width), px(LIGHTS))?;
    let view = Transform::from_scale(scale, scale);
    let cord = if dark {
        [0x4f, 0x7d, 0x68]
    } else {
        [0x2c, 0x5a, 0x46]
    };
    let mut line = PathBuilder::new();
    line.move_to(0.0, cable(0.0));
    let mut x = 0.0;
    while x < width {
        x += 2.0;
        line.line_to(x, cable(x));
    }
    let stroke = Stroke {
        width: 1.4,
        ..Default::default()
    };
    out.stroke_path(&line.finish()?, &paint(cord, 0.9), &stroke, view, None);

    let count = spans as usize * BULBS_IN_SPAN;
    let step = width / count as f32;
    let lit = (share.clamp(0.0, 1.0) * count as f32).round() as usize;
    for k in 0..count {
        let x = (k as f32 + 0.5) * step;
        let y = cable(x);
        let own = BULBS[k % BULBS.len()];
        let on = k < lit;
        if on {
            let centre = Point::from_xy(x, y + 8.5);
            let mut glow = paint(own, 1.0);
            glow.shader = RadialGradient::new(
                centre,
                0.0,
                centre,
                14.0,
                vec![
                    GradientStop::new(0.0, tone(own, if dark { 0.55 } else { 0.38 })),
                    GradientStop::new(1.0, tone(own, 0.0)),
                ],
                SpreadMode::Pad,
                Transform::identity(),
            )?;
            let disc = PathBuilder::from_circle(centre.x, centre.y, 14.0)?;
            out.fill_path(&disc, &glow, FillRule::Winding, view, None);
        }
        // The socket, then the glass: round below, pointed towards the cord.
        let mut socket = PathBuilder::new();
        socket.move_to(x, y);
        socket.line_to(x, y + 3.2);
        let wide = Stroke {
            width: 3.4,
            line_cap: LineCap::Butt,
            ..Default::default()
        };
        out.stroke_path(&socket.finish()?, &paint(cord, 1.0), &wide, view, None);
        let mut glass = PathBuilder::new();
        glass.move_to(x, y + 14.6);
        glass.cubic_to(x + 4.4, y + 13.6, x + 4.6, y + 7.4, x + 1.7, y + 3.0);
        glass.line_to(x - 1.7, y + 3.0);
        glass.cubic_to(x - 4.6, y + 7.4, x - 4.4, y + 13.6, x, y + 14.6);
        glass.close();
        let off = if dark {
            mix(own, [0x18, 0x2c, 0x26], 0.62)
        } else {
            mix(own, [0xc4, 0xcc, 0xc6], 0.62)
        };
        let body = if on { own } else { off };
        let glass = glass.finish()?;
        out.fill_path(&glass, &paint(body, 1.0), FillRule::Winding, view, None);
        let spark = PathBuilder::from_circle(x - 1.3, y + 8.0, if on { 1.5 } else { 0.8 })?;
        let shine = if on { 0.95 } else { 0.4 };
        out.fill_path(
            &spark,
            &paint([255; 3], shine),
            FillRule::Winding,
            view,
            None,
        );
    }
    Some(out)
}

/// The ground for a winter evening: the upper edge of the snow and of the hill
/// behind it, in pixels from the top, one for each column. Every picture of
/// the frieze fits.
pub fn hills(width: u32, height: u32, scale: f32) -> Vec<Vec<f32>> {
    let edge = |tall: f32, wave: f32, turn: f32| {
        (0..=width)
            .map(|x| {
                let x = x as f32 / scale;
                height as f32 - scale * (tall + wave * (x / turn).sin())
            })
            .collect()
    };
    vec![edge(108.0, 10.0, 150.0), edge(143.0, 9.0, 210.0)]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_is_knitted_whole_or_not_at_all() {
        for picture in [REINDEER, FIR, FLAKE] {
            assert!(picture.iter().all(|row| row.len() == picture[0].len()));
        }
        let count = |crests: &[i32]| {
            (0..TURN)
                .flat_map(|c| (HEM..30).map(move |r| (c, r)))
                .filter(|(c, r)| pattern(*c, *r, crests))
                .count()
        };
        let whole: usize = FRIEZE
            .iter()
            .flat_map(|(_, picture)| picture.iter())
            .map(|row| row.bytes().filter(|b| *b == b'#').count())
            .sum();
        assert_eq!(count(&[40; TURN]), whole);
        assert_eq!(count(&[12; TURN]), 0, "too low for any of them");
        // One low column under the first reindeer takes only that one away.
        let mut dip = [40; TURN];
        dip[20] = 5;
        let deer: usize = REINDEER
            .iter()
            .map(|row| row.bytes().filter(|b| *b == b'#').count())
            .sum();
        assert_eq!(count(&dip), whole - deer);
    }

    #[test]
    fn more_bulbs_burn_as_the_files_go_on() {
        let light = |share: f32| -> u64 {
            let p = lights(500.0, 1.0, true, share).unwrap();
            p.pixels()
                .iter()
                .map(|c| u64::from(c.red()) + u64::from(c.blue()))
                .sum()
        };
        assert!(light(0.0) < light(0.5) && light(0.5) < light(1.0));
    }
}
