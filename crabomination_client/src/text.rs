//! Small English helpers for player-facing text, so a count of one doesn't
//! read "1 cards" and a creature type starting with a vowel doesn't read
//! "a Elf".

/// `n` and `noun`, pluralised by a trailing "s" unless `n` is one:
/// "1 card", "2 cards", "0 land drops". Fine for the regular nouns the
/// client counts (card, pick, spell, land, bot, land drop).
pub fn count(n: usize, noun: &str) -> String {
    if n == 1 { format!("1 {noun}") } else { format!("{n} {noun}s") }
}

/// The indefinite article for `word`, by its first letter: "an Elf",
/// "a Goblin". Spelling, not sound (an "a" before "Unicorn" reads oddly,
/// but no creature type or counter the client names hits that).
pub fn a_or_an(word: &str) -> &'static str {
    match word.chars().next().map(|c| c.to_ascii_lowercase()) {
        Some('a' | 'e' | 'i' | 'o' | 'u') => "an",
        _ => "a",
    }
}

/// A type or variant name in CamelCase as words: "TimeLord" → "Time Lord".
/// For enum names shown to the player through `{:?}`.
pub fn camel_words(name: &str) -> String {
    let mut out = String::with_capacity(name.len() + 4);
    for (i, ch) in name.char_indices() {
        if ch.is_uppercase() && i != 0 {
            out.push(' ');
        }
        out.push(ch);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_articles_and_words() {
        assert_eq!(count(1, "card"), "1 card");
        assert_eq!(count(2, "card"), "2 cards");
        assert_eq!(count(0, "land drop"), "0 land drops");
        assert_eq!(count(1, "bot"), "1 bot");
        assert_eq!(a_or_an("Elf"), "an");
        assert_eq!(a_or_an("Goblin"), "a");
        assert_eq!(a_or_an(""), "a");
        assert_eq!(camel_words("TimeLord"), "Time Lord");
        assert_eq!(camel_words("Elf"), "Elf");
    }
}
