//! Writes the rabbit of `src/logo.rs` as a PNG, for tools/make_icons.py:
//! `mark <paper|christmas> <pixels> <file>`.
#![allow(dead_code)]

#[path = "../src/ember.rs"]
mod ember;
#[path = "../src/logo.rs"]
mod logo;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [look, size, file] = &args[..] else {
        panic!("mark <paper|christmas> <pixels> <file>");
    };
    let look = match look.as_str() {
        "paper" => logo::Look::Paper,
        "christmas" => logo::Look::Wool,
        other => panic!("no such rabbit: {other}"),
    };
    let size = size.parse().expect("a size in pixels");
    // The colours for a dark ground: the brighter ones.
    let picture = logo::draw(look, true, [0xff, 0xb3, 0x7a], size).expect("a picture");
    picture.save_png(file).expect("the file can be written");
}
