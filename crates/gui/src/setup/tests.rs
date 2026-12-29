//! What the installer says to its window, and pictures of that window with
//! `UDM_SETUP_RENDER_DIR` set.

use std::path::PathBuf;

use slint::ComponentHandle as _;

use super::{order, Install, Order, Remove};
use crate::{SetupState, SetupWindow};

fn words(line: &str) -> impl Iterator<Item = String> + '_ {
    line.split('|').map(String::from)
}

#[test]
fn only_the_installer_opens_the_setup_window() {
    for line in [
        "",
        "--minimized",
        "--theme=ink",
        "C:\\a.zip|--setup",
        "--setup",
    ] {
        assert_eq!(order(words(line)), None, "{line}");
    }
    // Without its folders there is nothing to open at the end.
    assert_eq!(order(words("--setup|s.exe|--everyone")), None);
}

#[test]
fn the_silent_installer_gets_the_choices_of_the_window() {
    let line = "--setup|C:\\Down loads\\s.exe|--update|--everyone|--everyone-dir|C:\\P F\\UDM|--own-dir|C:\\U\\UDM";
    let Some(Order::Install(install)) = order(words(line)) else {
        panic!("{line}")
    };
    assert_eq!(
        install,
        Install {
            setup: PathBuf::from("C:\\Down loads\\s.exe"),
            update: true,
            everyone: true,
            everyone_dir: PathBuf::from("C:\\P F\\UDM"),
            own_dir: PathBuf::from("C:\\U\\UDM"),
            fixed_dir: false,
            alone: false,
        }
    );
    assert_eq!(install.switches(true), "/S /PERMACHINE /ELEVATED /NOLAUNCH");
    assert_eq!(install.switches(false), "/S /PERUSER /NOLAUNCH");
    let fixed = Install {
        fixed_dir: true,
        ..install
    };
    assert_eq!(
        fixed.switches(false),
        "/S /PERUSER /NOLAUNCH /D=C:\\U\\UDM",
        "NSIS reads the folder to the end of the line"
    );
}

#[test]
fn removing_keeps_the_data_unless_asked() {
    let Some(Order::Remove(remove)) = order(words("--setup-remove|C:\\P F\\UDM|--everyone")) else {
        panic!()
    };
    assert_eq!(
        remove,
        Remove {
            dir: PathBuf::from("C:\\P F\\UDM"),
            everyone: true,
            alone: false,
        }
    );
    assert_eq!(remove.switches(false), "/S _?=C:\\P F\\UDM");
    assert_eq!(remove.switches(true), "/S /REMOVEDATA _?=C:\\P F\\UDM");
}

#[test]
fn every_choice_is_a_theme_of_udm() {
    let names: Vec<_> = (0..=6).map(super::theme_name).collect();
    let want = [
        "porcelain",
        "glass",
        "paper",
        "ink",
        "christmas",
        "tet",
        "cinder",
    ];
    assert_eq!(names, want);
    // The last one, Classic, is no material and is not offered here.
    for (family, name) in usagi::config::THEME_NAMES[..7].iter().enumerate() {
        assert_eq!(super::theme_name(super::kind_of(family as i32)), *name);
    }
}

const W: u32 = super::SIZE.0 as u32;
const H: u32 = super::SIZE.1 as u32;
/// The painters are slow in a test build.
const SCALE: u32 = 1;

fn draw(family: i32, state: SetupState, dark: bool, vietnamese: bool) -> Vec<slint::Rgb8Pixel> {
    crate::state::test_platform::install();
    crate::state::test_platform::set_event_loop_proxy(true);
    let ui = SetupWindow::new().unwrap();
    ui.set_version("0.15.0".into());
    ui.set_asks_everyone(state == SetupState::Start);
    ui.set_failure(
        if vietnamese {
            "Bạn chưa cho phép nên chưa cài gì."
        } else {
            "Nothing was installed: Windows was not allowed to."
        }
        .into(),
    );
    ui.set_state(state);
    let stage = super::dress(&ui, family, dark, vietnamese, false);
    ui.set_season(family > 4);
    ui.show().unwrap();
    let window = crate::state::test_platform::latest_window();
    ui.window()
        .dispatch_event(slint::platform::WindowEvent::ScaleFactorChanged {
            scale_factor: SCALE as f32,
        });
    window.set_size(slint::PhysicalSize::new(W * SCALE, H * SCALE));
    stage.still();
    let mut pixels = vec![slint::Rgb8Pixel::default(); (W * H * SCALE * SCALE) as usize];
    for _ in 0..3 {
        window.request_redraw();
        window.draw_if_needed(|renderer| {
            renderer.render(&mut pixels, (W * SCALE) as usize);
        });
        crate::state::test_platform::settle_animations();
    }
    pixels
}

/// The rabbit of the end is whole and coloured, in every material.
#[test]
fn every_part_of_the_setup_draws() {
    let states = [
        ("start", SetupState::Start),
        ("working", SetupState::Working),
        ("done", SetupState::Done),
        ("failed", SetupState::Failed),
        ("remove", SetupState::Remove),
        ("upgrade", SetupState::Upgrade),
    ];
    let folder = std::env::var_os("UDM_SETUP_RENDER_DIR").map(PathBuf::from);
    for family in 0..usagi::config::THEME_NAMES.len() as i32 {
        for (i, (name, state)) in states.iter().enumerate() {
            for dark in [false, true] {
                // Without a folder for the pictures a few are enough; with one,
                // each part is there once in every theme.
                let turn = i as i32 + family;
                if (turn % 2 == 1) != dark || (folder.is_none() && turn % 6 != 0) {
                    continue;
                }
                let pixels = draw(family, *state, dark, !dark);
                let first = pixels[0];
                assert!(pixels.iter().any(|p| *p != first), "{family} {name}: empty");
                let Some(folder) = &folder else { continue };
                std::fs::create_dir_all(folder).unwrap();
                let bytes: Vec<u8> = pixels.iter().flat_map(|p| [p.r, p.g, p.b]).collect();
                let theme = usagi::config::THEME_NAMES[family as usize];
                let shade = if dark { "dark" } else { "light" };
                image::save_buffer(
                    folder.join(format!("{theme}-{name}-{shade}.png")),
                    &bytes,
                    W * SCALE,
                    H * SCALE,
                    image::ColorType::Rgb8,
                )
                .unwrap();
            }
        }
    }
}
