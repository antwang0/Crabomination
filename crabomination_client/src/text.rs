//! Small English helpers for player-facing text, so a creature type starting
//! with a vowel doesn't read "a Elf". Counts are `ui_kit::count`'s.

/// The indefinite article for `word`, by its first letter: "an Elf",
/// "a Goblin". Spelling, not sound (an "a" before "Unicorn" reads oddly,
/// but no creature type or counter the client names hits that).
pub fn a_or_an(word: &str) -> &'static str {
    match word.chars().next().map(|c| c.to_ascii_lowercase()) {
        Some('a' | 'e' | 'i' | 'o' | 'u') => "an",
        _ => "a",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn articles_follow_the_first_letter() {
        assert_eq!(a_or_an("Elf"), "an");
        assert_eq!(a_or_an("Goblin"), "a");
        assert_eq!(a_or_an(""), "a");
    }
}
