//! How likely each deck at a table is to win, before a card is drawn: a model
//! of bot games (`scripts/deck_odds_fit.py`, ML_NOTES "Deck odds").
//!
//! A deck gets one number, whoever it meets, and its chance is its share of
//! the table's: `exp(own) / sum(exp(each))`. The number adds up what each card
//! is worth, by its name if the bots have played it often enough and by its
//! rules text ([`definition_tokens`]) in any case, what the commanders are
//! worth as such, and [`dense`]: the deck's lands, curve and colors. There is
//! a model for Commander pods and one for duels.
//!
//! It is about the decks if the same bot plays them all. What their players do
//! with them is not in it, nor who goes first.

use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex};

use serde::Deserialize;

use crate::card::CardDefinition;
use crate::deck_value::mana_feats_of;
use crate::server::card_tokens::definition_tokens;

/// How many numbers [`dense`] is.
pub const DENSE: usize = 20;

/// What of a deck isn't in its cards one by one: its size, lands and curve,
/// and whether its lands pay for its spells.
///
/// 0 cards / 60; 1 the share of lands; 2..=9 the share of the spells at mana
/// value 0 .. 7+; 10 of them creatures; 11 their mean mana value / 4; 12
/// colors / 3; 13..=17 [`crate::deck_value::mana_feats`]; 18 the share of the
/// lands that are basic; 19 commanders.
pub fn dense(commanders: &[&CardDefinition], main: &[&CardDefinition]) -> [f32; DENSE] {
    let deck: Vec<&CardDefinition> = commanders.iter().chain(main).copied().collect();
    let mut out = [0f32; DENSE];
    let (mut lands, mut basics, mut creatures, mut spells, mut mana) = (0f32, 0f32, 0f32, 0f32, 0f32);
    let mut colors = crate::mana::ColorSet::empty();
    for def in &deck {
        if def.is_land() {
            lands += 1.0;
            basics += f32::from(def.is_basic());
            continue;
        }
        let mv = def.cost.cmc();
        spells += 1.0;
        mana += mv as f32;
        out[2 + mv.min(7) as usize] += 1.0;
        creatures += f32::from(def.is_creature());
        for c in def.cost.colored_symbols() {
            colors.insert(c);
        }
    }
    for share in &mut out[2..10] {
        *share /= spells.max(1.0);
    }
    out[0] = deck.len() as f32 / 60.0;
    out[1] = lands / (deck.len() as f32).max(1.0);
    out[10] = creatures / spells.max(1.0);
    out[11] = mana / spells.max(1.0) / 4.0;
    out[12] = colors.iter().count() as f32 / 3.0;
    out[13..18].copy_from_slice(&mana_feats_of(&deck));
    out[18] = basics / lands.max(1.0);
    out[19] = commanders.len() as f32;
    out
}

/// What the model knows of one kind of game. Every number is in the units of
/// the score.
#[derive(Deserialize)]
struct Head {
    /// Which number of [`dense`], and what each unit of it adds above what.
    bends: Vec<(usize, f32, f32)>,
    /// What a copy of a card adds: for each word of its text, and by its name.
    tokens: Vec<f32>,
    cards: HashMap<String, f32>,
    /// The same for a commander, on top of that.
    commander_tokens: Vec<f32>,
    commanders: HashMap<String, f32>,
    /// The mean score of a deck, to take off.
    middle: f32,
    /// The scores of the stock decks, from the lowest to the highest.
    field: Vec<f32>,
}

#[derive(Deserialize)]
struct Model {
    pod: Head,
    duel: Head,
}

static MODEL: LazyLock<Model> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../../nets/deck-odds.json")).expect("the repo's deck odds")
});

/// What a card adds, itself and as a commander, by the model and its name:
/// working it out takes reading its whole definition.
type Known = Mutex<HashMap<(bool, &'static str), [f32; 2]>>;
static KNOWN: LazyLock<Known> = LazyLock::new(Known::default);

/// The words of a card's rules text ([`definition_tokens`]), by its name.
type Words = Mutex<HashMap<&'static str, Arc<[u16]>>>;
static WORDS: LazyLock<Words> = LazyLock::new(Words::default);

pub(crate) fn words_of(def: &CardDefinition) -> Arc<[u16]> {
    let known = WORDS.lock().unwrap_or_else(|p| p.into_inner()).get(def.name).cloned();
    known.unwrap_or_else(|| {
        let words: Arc<[u16]> = definition_tokens(def).into();
        WORDS.lock().unwrap_or_else(|p| p.into_inner()).insert(def.name, Arc::clone(&words));
        words
    })
}

impl Head {
    fn worth(&self, duel: bool, def: &CardDefinition) -> [f32; 2] {
        let known = |known: &Known| known.lock().unwrap_or_else(|p| p.into_inner()).get(&(duel, def.name)).copied();
        if let Some(worth) = known(&KNOWN) {
            return worth;
        }
        let words = words_of(def);
        let of = |tokens: &[f32], names: &HashMap<String, f32>| {
            words.iter().filter_map(|w| tokens.get(*w as usize)).sum::<f32>() + names.get(def.name).unwrap_or(&0.0)
        };
        let worth = [of(&self.tokens, &self.cards), of(&self.commander_tokens, &self.commanders)];
        KNOWN.lock().unwrap_or_else(|p| p.into_inner()).insert((duel, def.name), worth);
        worth
    }

    fn score(&self, duel: bool, commanders: &[&CardDefinition], main: &[&CardDefinition]) -> f32 {
        let numbers = dense(commanders, main);
        let dense: f32 = self.bends.iter().map(|&(i, from, worth)| (numbers[i] - from).max(0.0) * worth).sum();
        let cards: f32 = commanders.iter().chain(main).map(|def| self.worth(duel, def)[0]).sum();
        let as_commanders: f32 = commanders.iter().map(|def| self.worth(duel, def)[1]).sum();
        dense + cards + as_commanders - self.middle
    }
}

/// What a copy of `def` adds to a deck's score, but for what it does to its
/// curve and its colors.
pub(crate) fn card_worth(duel: bool, def: &CardDefinition) -> f32 {
    (if duel { &MODEL.duel } else { &MODEL.pod }).worth(duel, def)[0]
}

/// Whether bots have played the card in such games.
pub(crate) fn is_known(duel: bool, name: &str) -> bool {
    (if duel { &MODEL.duel } else { &MODEL.pod }).cards.contains_key(name)
}

/// The score of a deck in a Commander pod.
pub fn pod_score<'a>(
    commanders: impl IntoIterator<Item = &'a CardDefinition>,
    main: impl IntoIterator<Item = &'a CardDefinition>,
) -> f32 {
    MODEL.pod.score(false, &commanders.into_iter().collect::<Vec<_>>(), &main.into_iter().collect::<Vec<_>>())
}

/// The score of a deck in a duel.
pub fn duel_score<'a>(main: impl IntoIterator<Item = &'a CardDefinition>) -> f32 {
    MODEL.duel.score(true, &[], &main.into_iter().collect::<Vec<_>>())
}

/// How likely a deck with this score is to win in a pod for `seats` whose
/// others play stock decks: the mean over every table of them that is about as
/// likely as another.
pub fn against_stock(score: f32, seats: usize) -> f32 {
    let field = &MODEL.pod.field;
    let n = field.len();
    // Every deck meets others from all over the field.
    let tables = (0..n * n).map(|i| {
        let mut scores = vec![score];
        scores.extend((1..seats).map(|k| field[(i / n * k + i * (2 * k - 1)) % n]));
        odds(&scores)[0]
    });
    tables.sum::<f32>() / (n * n) as f32
}

/// Each deck's chance to win against the others, from their scores.
pub fn odds(scores: &[f32]) -> Vec<f32> {
    let top = scores.iter().copied().fold(f32::MIN, f32::max);
    let weights: Vec<f32> = scores.iter().map(|s| (s - top).exp()).collect();
    let all: f32 = weights.iter().sum();
    weights.into_iter().map(|w| w / all).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::card_registry::lookup_arc_by_name;
    use crate::cube::card_def;

    /// `scripts/deck_odds_fit.py` writes down a deck and its score with each
    /// model. What they read of a deck has to stay the same: the words of its
    /// cards' rules text, its lands and its curve. One of its cards changed
    /// moves it only a little.
    #[test]
    fn a_deck_scores_what_it_did_in_the_fit() {
        #[derive(Deserialize)]
        struct Example {
            commanders: Vec<(String, usize)>,
            main: Vec<(String, usize)>,
            score: f32,
        }
        #[derive(Deserialize)]
        struct Fitted {
            example: Example,
        }
        let fitted: HashMap<String, Fitted> =
            serde_json::from_str(include_str!("../../nets/deck-odds.json")).unwrap();
        for (kind, Fitted { example }) in &fitted {
            let cards = |list: &[(String, usize)]| -> Vec<_> {
                let copies = |(name, n): &(String, usize)| vec![lookup_arc_by_name(name).expect(name); *n];
                list.iter().flat_map(copies).collect()
            };
            let (commanders, main) = (cards(&example.commanders), cards(&example.main));
            let score = match kind.as_str() {
                "pod" => pod_score(commanders.iter().map(|c| &**c), main.iter().map(|c| &**c)),
                _ => duel_score(main.iter().map(|c| &**c)),
            };
            assert!((score - example.score).abs() < 0.15, "{kind}: {score}, and {} in the fit", example.score);
        }
    }

    /// The stock decks whose power was measured (`pod::power`) come in much the
    /// same order by their scores. Those were other games, of six players.
    #[test]
    fn strong_decks_score_high() {
        let (mut measured, mut scores) = (Vec::new(), Vec::new());
        for d in crate::pod::target_decks() {
            if let Some(share) = crate::pod::power::measured_share(d.name) {
                measured.push(f32::from(share));
                scores.push(pod_score(d.commanders.iter().map(|f| card_def(*f)), d.main.iter().map(|f| card_def(*f))));
            }
        }
        let ranks = |of: &[f32]| -> Vec<f32> {
            of.iter().map(|x| of.iter().filter(|y| *y < x).count() as f32).collect()
        };
        let correlation = |a: &[f32], b: &[f32]| {
            let n = a.len() as f32;
            let (mean_a, mean_b) = (a.iter().sum::<f32>() / n, b.iter().sum::<f32>() / n);
            let sum = |x: &[f32], mx: f32, y: &[f32], my: f32| -> f32 {
                x.iter().zip(y).map(|(x, y)| (x - mx) * (y - my)).sum()
            };
            sum(a, mean_a, b, mean_b) / (sum(a, mean_a, a, mean_a) * sum(b, mean_b, b, mean_b)).sqrt()
        };
        let alike = correlation(&ranks(&measured), &ranks(&scores));
        assert!(measured.len() > 150 && alike > 0.6, "{alike} of {}", measured.len());
    }

    /// Decks that somebody would put together only to see what happens.
    #[test]
    fn lands_alone_win_nothing() {
        let [forest, bear, krenko] =
            ["Forest", "Grizzly Bears", "Krenko, Mob Boss"].map(|name| lookup_arc_by_name(name).unwrap());
        let pod = against_stock(pod_score([&*krenko], (0..99).map(|_| &*forest)), 4);
        assert!(pod < 0.05, "{pod}");
        let half = (0..60).map(|i| if i < 24 { &*forest } else { &*bear });
        let duel = odds(&[duel_score((0..60).map(|_| &*forest)), duel_score(half)]);
        assert!(duel[0] < 0.1, "{duel:?}");
    }

    #[test]
    fn every_deck_has_its_share() {
        assert_eq!(odds(&[0.3, 0.3]), [0.5, 0.5]);
        let three = odds(&[2.0, 0.0, 0.0]);
        assert!(three[0] > 0.75 && (three.iter().sum::<f32>() - 1.0).abs() < 1e-5);
        // Over all of them a stock deck wins its share against the others.
        for seats in 2..=4 {
            let field = &MODEL.pod.field;
            let mean = field.iter().map(|s| against_stock(*s, seats)).sum::<f32>() / field.len() as f32;
            assert!((mean - 1.0 / seats as f32).abs() < 0.02, "{mean} of {seats}");
        }
    }
}
