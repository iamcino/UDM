//! Puts the charcoal of `ember` into the kit's parts, next to the kit's own
//! materials.

use std::cell::RefCell;

use tiny_skia::Pixmap;

use crate::ember::{ground, key, well, Key};

/// The number of this material in the kit's `Material.kind`. The kit has 0 to
/// 5 and keeps 9 for this one.
pub const KIND: i32 = 9;

/// Pictures kept, as a key asks for the same few again and again.
const KEPT: usize = 48;

type Asked = [i32; 13];

fn kept(asked: Asked, paint: impl FnOnce() -> Option<Pixmap>) -> slint::Image {
    thread_local! {
        static MADE: RefCell<Vec<(Asked, slint::Image)>> = const { RefCell::new(Vec::new()) };
    }
    MADE.with(|made| {
        if let Some((_, image)) = made.borrow().iter().find(|(key, _)| *key == asked) {
            return image.clone();
        }
        let Some(p) = paint() else {
            return slint::Image::default();
        };
        let image = slint::Image::from_rgba8_premultiplied(
            slint::SharedPixelBuffer::clone_from_slice(p.data(), p.width(), p.height()),
        );
        let mut made = made.borrow_mut();
        if made.len() >= KEPT {
            made.remove(0);
        }
        made.push((asked, image.clone()));
        image
    })
}

/// Gives a window the painters of all materials: the kit's, and this one.
pub fn bind(material: &crate::Material<'_>) {
    cino_ui::bind_materials!(material);
    let cents = |v: f32| (v * 100.0).round() as i32;
    let fits = |v: f32| v > 0.0 && v <= 4000.0;
    material.on_surface(
        move |kind, part, width, height, radius, dark, fill, on, press, glow, x, y, seed, scale| {
            if kind != KIND {
                return cino_ui::material::slint_surface(
                    kind, part, width, height, radius, dark, fill, on, press, glow, x, y, seed,
                    scale,
                );
            }
            // Keys, cards and trays: a card is a slab of cold coal.
            if !matches!(part, 0..=2) || !fits(width) || !fits(height) {
                return slint::Image::default();
            }
            // Nobody sees a finger's place to the pixel.
            let near = |v: f32, side: f32| (v.clamp(0.0, side) / 8.0).round() * 8.0;
            let touch = if press > 0.0 {
                (near(x, width), near(y, height))
            } else {
                (0.0, 0.0)
            };
            let [r, g, b] = [fill.red(), fill.green(), fill.blue()];
            let asked = [
                part,
                i32::from(dark),
                cents(width),
                cents(height),
                cents(radius),
                i32::from_be_bytes([0, r, g, b]),
                cents(on),
                cents(press),
                cents(glow),
                touch.0 as i32,
                touch.1 as i32,
                seed,
                cents(scale),
            ];
            kept(asked, || {
                if part == 2 {
                    return well(width, height, radius, scale, dark);
                }
                key(&Key {
                    width,
                    height,
                    radius,
                    scale,
                    dark,
                    fill: [r, g, b],
                    on,
                    heat: glow,
                    press,
                    touch,
                    seed: seed.unsigned_abs(),
                })
            })
        },
    );
    material.on_sound(|kind, cue| {
        if kind != KIND {
            cino_ui::sound::slint_play(kind, cue);
        } else if let Some(cue) = cino_ui::sound::Cue::from_index(cue) {
            crate::sound::play_ember(cue);
        }
    });
    material.on_ground(move |kind, width, height, dark, scale| {
        if kind != KIND {
            return cino_ui::material::slint_ground(kind, width, height, dark, scale);
        }
        if !fits(width) || !fits(height) {
            return slint::Image::default();
        }
        let pixels = |v: f32| (v * scale).round().max(1.0) as u32;
        ground(pixels(width), pixels(height), scale, dark)
            .map(|p| {
                slint::Image::from_rgba8_premultiplied(slint::SharedPixelBuffer::clone_from_slice(
                    p.data(),
                    p.width(),
                    p.height(),
                ))
            })
            .unwrap_or_default()
    });
}
