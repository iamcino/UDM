//! The sidebar and window icons must not carry a white matte on the
//! transparent exterior. A downscale or a stroke centered on the tile
//! edge rasterizes white into partial pixels that composite as a pale
//! ring on the dark sidebar. Transparent texels stay (0, 0, 0, 0). A
//! partial pixel touching transparency must be the tile color, not white.

use std::path::PathBuf;

fn assets() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets")
}

fn assert_no_white_fringe(relative: &str) {
    let path = assets().join(relative);
    let image = image::open(&path)
        .unwrap_or_else(|error| panic!("{}: {error}", path.display()))
        .to_rgba8();
    assert_pixels(relative, &image);
}

fn assert_pixels(relative: &str, image: &image::RgbaImage) {
    let (width, height) = image.dimensions();
    for (x, y, pixel) in image.enumerate_pixels() {
        let [r, g, b, a] = pixel.0;
        if a == 0 {
            assert_eq!(
                (r, g, b),
                (0, 0, 0),
                "{relative} transparent texel at {x},{y} is {r},{g},{b}"
            );
            continue;
        }
        if a == 255 {
            continue;
        }
        let mut outer = x == 0 || y == 0 || x + 1 == width || y + 1 == height;
        if !outer {
            for (nx, ny) in [(x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1)] {
                if image.get_pixel(nx, ny).0[3] == 0 {
                    outer = true;
                    break;
                }
            }
        }
        if !outer {
            continue;
        }
        let average = (u16::from(r) + u16::from(g) + u16::from(b)) / 3;
        assert!(
            average <= 220,
            "{relative} outer partial at {x},{y} is a white matte ({r},{g},{b}, alpha {a})"
        );
    }
}

#[test]
fn committed_icons_have_no_white_fringe() {
    for file in ["icon-256.png", "icon-christmas-256.png", "icon-source.png"] {
        assert_no_white_fringe(file);
    }
}

#[test]
fn standard_glyphs_have_no_white_fringe() {
    for entry in std::fs::read_dir(assets().join("glyphs")).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().and_then(|s| s.to_str()) == Some("png") {
            assert_no_white_fringe(&format!(
                "glyphs/{}",
                path.file_name().unwrap().to_str().unwrap()
            ));
        }
    }
}

#[test]
fn browser_logos_and_windows_icon_frames_have_no_white_fringe() {
    for file in [
        "../../../extension/icons/icon48.png",
        "../../../extension/icons/icon128.png",
    ] {
        assert_no_white_fringe(file);
    }
    for file in ["icon.ico", "icon-christmas.ico"] {
        let bytes = std::fs::read(assets().join(file)).unwrap();
        assert_eq!(&bytes[..4], &[0, 0, 1, 0]);
        let count = u16::from_le_bytes([bytes[4], bytes[5]]) as usize;
        assert!(count >= 7);
        for i in 0..count {
            let e = 6 + i * 16;
            let len = u32::from_le_bytes(bytes[e + 8..e + 12].try_into().unwrap()) as usize;
            let off = u32::from_le_bytes(bytes[e + 12..e + 16].try_into().unwrap()) as usize;
            assert!(off + len <= bytes.len());
            let frame = image::load_from_memory(&bytes[off..off + len])
                .unwrap()
                .to_rgba8();
            assert_pixels(&format!("{file} frame {i}"), &frame);
        }
    }
}

/// Windows asks for these sizes; one that is missing is scaled from another
/// frame and looks jagged.
#[test]
fn windows_icon_has_a_frame_for_each_display_scale() {
    let bytes = std::fs::read(assets().join("icon.ico")).unwrap();
    let count = u16::from_le_bytes([bytes[4], bytes[5]]) as usize;
    let sizes: Vec<u32> = (0..count).map(|i| u32::from(bytes[6 + i * 16])).collect();
    // Title bar (16 px) and taskbar button (24 px) at 100, 125, 150, 200
    // and, for the taskbar, 250%.
    for size in [16, 20, 24, 32, 30, 36, 48, 60] {
        assert!(sizes.contains(&size), "no {size} px frame in {sizes:?}");
    }
}
