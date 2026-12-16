//! Theme setting keys aligned with extension wire v2 appearance.
pub const THEME_NAMES: [&str; 2] = ["cinder", "liquid-glass"];
pub fn valid_theme_name(name: &str) -> bool { THEME_NAMES.contains(&name) }
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names() { assert!(valid_theme_name("cinder")); assert!(valid_theme_name("liquid-glass")); assert!(!valid_theme_name("x")); }
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Appearance { pub theme_name: &'static str, pub frosted: bool }
impl Default for Appearance { fn default() -> Self { Self { theme_name: "cinder", frosted: false } } }
pub fn appearance_wire(a: Appearance, theme: &str) -> String {
    format!("{{\"theme\":\"{}\",\"theme_name\":\"{}\",\"frosted\":{}}}", theme, a.theme_name, a.frosted)
}
