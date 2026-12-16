//! Theme setting keys aligned with extension wire v2 appearance.
pub const THEME_NAMES: [&str; 2] = ["cinder", "liquid-glass"];
pub fn valid_theme_name(name: &str) -> bool { THEME_NAMES.contains(&name) }
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names() { assert!(valid_theme_name("cinder")); assert!(valid_theme_name("liquid-glass")); assert!(!valid_theme_name("x")); }
}
