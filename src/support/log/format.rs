use super::init::emit;

pub const G: &str = "\x1b[1;32m";
pub const Y: &str = "\x1b[1;33m";
pub const R: &str = "\x1b[1;31m";

pub fn lg(msg: &str) {
    emit(G, msg);
}

pub fn ly(msg: &str) {
    emit(Y, msg);
}

pub fn lr(msg: &str) {
    emit(R, msg);
}

pub fn mask_key(key: &str) -> String {
    let chars: Vec<char> = key.chars().collect();
    if chars.len() <= 18 {
        return "**".to_string();
    }
    let head: String = chars[..8].iter().collect();
    let tail: String = chars[chars.len() - 10..].iter().collect();
    format!("{}**{}", head, tail)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_keeps_the_head_and_the_tail() {
        let masked = mask_key("wb_aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa");
        assert!(masked.starts_with("wb_aaaa"));
        assert!(masked.contains("**"));
        assert!(masked.ends_with("aaaaaaaaaa"));
    }

    #[test]
    fn a_short_key_is_fully_hidden() {
        assert_eq!(mask_key("wb_short"), "**");
    }
}