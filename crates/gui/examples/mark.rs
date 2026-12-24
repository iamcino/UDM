//! Writes the rabbit of `src/logo.rs` as a PNG, for tools/make_icons.py:
//! `mark <look> <light|dark> <pixels> <file>`.
#![allow(dead_code)]

#[path = "../src/ember.rs"]
mod ember;
#[path = "../src/logo.rs"]
mod logo;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [look, ground, size, file] = &args[..] else {
        panic!("mark <look> <light|dark> <pixels> <file>");
    };
    let look = match look.as_str() {
        "cinder" => logo::Look::Ember,
        "porcelain" => logo::Look::Porcelain,
        "glass" => logo::Look::Glass,
        "paper" => logo::Look::Paper,
        "ink" => logo::Look::Ink,
        "christmas" => logo::Look::Wool,
        other => panic!("no such rabbit: {other}"),
    };
    let dark = ground == "dark";
    let size = size.parse().expect("a size in pixels");
    // The fire of a new install.
    let accent = if dark {
        [0xff, 0xb3, 0x7a]
    } else {
        [0xc7, 0x4b, 0x0a]
    };
    let picture = logo::draw(look, dark, accent, size).expect("a picture");
    picture.save_png(file).expect("the file can be written");
}
