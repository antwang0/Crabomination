//! Decks for the games with commanders that nobody publishes lists for:
//! [`deck`] puts one together from the cards the kind allows. Commander itself
//! has its own ([`crate::pod::target_decks`]).
//!
//! What a card is worth is what it did for the bots ([`crate::deck_odds`]); what
//! goes with whoever leads the deck counts besides, and so do the curve and
//! enough creatures and removal to play with.

use std::sync::OnceLock;

use rand::Rng;
use rand::RngExt;
use rand::seq::SliceRandom;

use crate::card::{CardDefinition, CreatureType};
use crate::color_identity::color_identity;
use crate::cube::CardFactory;
use crate::decklist::CommanderList;
use crate::draft::basic_land_factory;
use crate::format::CommanderKind;
use crate::mana::{Color, ColorSet};

/// One card a deck of some kind may have.
struct Known {
    make: CardFactory,
    name: &'static str,
    colors: ColorSet,
    mana: u32,
    land: bool,
    creature: bool,
    leads: bool,
    signature: bool,
    /// One of the 58, 59 or 99.
    rest: bool,
    worth: f32,
    types: Vec<CreatureType>,
}

/// How many cards of a deck are lands.
fn lands(kind: CommanderKind) -> usize {
    if kind.deck_size() == 100 { 38 } else { 24 }
}

impl Known {
    fn of(make: CardFactory, def: &CardDefinition, kind: CommanderKind) -> Known {
        Known {
            make,
            name: def.name,
            colors: color_identity(def),
            mana: def.cost.cmc(),
            land: def.is_land(),
            creature: def.is_creature(),
            leads: kind.leads(def) && !def.cost.symbols.is_empty(),
            signature: kind.is_signature(def) && def.cost.cmc() <= 4,
            rest: kind.allows(def.name),
            worth: crate::deck_odds::card_worth(false, def),
            types: def.subtypes.creature_types.clone(),
        }
    }
}

fn cards(kind: CommanderKind) -> &'static [Known] {
    static CARDS: [OnceLock<Vec<Known>>; 5] = [const { OnceLock::new() }; 5];
    CARDS[kind as usize].get_or_init(|| {
        let format = kind.format();
        let mut all: Vec<Known> = crate::card_registry::names()
            // What nobody printed is legal in Commander alone.
            .filter(|(name, _)| crate::printings::legality(name, format).is_some_and(|how| how.is_allowed()))
            .filter_map(|(name, make)| {
                let def = make();
                let plain = !def.is_basic() && !def.specialized && def.companion.is_none();
                (plain && def.name == name).then(|| Known::of(make, &def, kind))
            })
            .collect();
        all.sort_by_key(|known| known.name);
        all
    })
}

/// The creature types that `leader` is about: those its rules text names.
fn cares_for(leader: &CardDefinition) -> Vec<CreatureType> {
    let mut rest = leader.clone();
    let own = std::mem::take(&mut rest.subtypes.creature_types);
    let text = format!("{rest:?}");
    own.into_iter().filter(|kind| text.contains(&format!("({kind:?})"))).collect()
}

/// A deck of `kind`, legal and dealt from `rng`.
pub fn deck<R: Rng>(kind: CommanderKind, rng: &mut R) -> CommanderList {
    let all = cards(kind);
    let leaders: Vec<&Known> = all.iter().filter(|known| known.leads).collect();
    // The better half of those that lead, each as likely.
    let mut worth: Vec<f32> = leaders.iter().map(|known| known.worth).collect();
    worth.sort_by(f32::total_cmp);
    let floor = worth[worth.len() / 2];
    let leaders: Vec<&Known> = leaders.into_iter().filter(|known| known.worth >= floor).collect();
    let leader = leaders[rng.random_range(0..leaders.len())];
    led_by(kind, leader, rng)
}

fn led_by<R: Rng>(kind: CommanderKind, leader: &Known, rng: &mut R) -> CommanderList {
    let all = cards(kind);
    let within = |known: &&Known| known.colors.is_subset_of(leader.colors) && known.name != leader.name;
    let theme = cares_for(&(leader.make)());
    // What it is worth here, and a little luck, so that no two decks are the same.
    let mut value = |known: &Known| {
        let kin = known.types.iter().any(|t| theme.contains(t));
        known.worth + if kin { 0.15 } else { 0.0 } + rng.random_range(-0.12..0.12f32)
    };
    let mut commanders = vec![leader.make];
    let mut signature = None;
    if kind == CommanderKind::Oathbreaker {
        let spells = all.iter().filter(within).filter(|known| known.signature);
        signature = spells.max_by(|a, b| value(a).total_cmp(&value(b)));
        commanders.extend(signature.map(|known| known.make));
    }
    let size = kind.deck_size() as usize - commanders.len();
    let lands = lands(kind);
    let spells = size - lands;
    let mut offered: Vec<(f32, &Known)> = all
        .iter()
        .filter(within)
        .filter(|known| known.rest && !known.land && signature.is_none_or(|spell| spell.name != known.name))
        .map(|known| (value(known), known))
        .collect();
    let picked = choose(&mut offered, spells);
    let mut main: Vec<CardFactory> = picked.iter().map(|known| known.make).collect();
    main.extend(mana(all.iter(), leader.colors, &picked, size - main.len(), rng));
    CommanderList { commanders, main }
}

/// So many of those `offered`, by what each is worth, with a curve and creatures enough.
fn choose<'a>(offered: &mut Vec<(f32, &'a Known)>, spells: usize) -> Vec<&'a Known> {
    offered.sort_by(|a, b| b.0.total_cmp(&a.0));
    // So many of each cost at most, out of a hundred, from none to seven and up.
    let room = [8, 18, 28, 22, 16, 11, 7, 4].map(|share: usize| (share * spells).div_ceil(100));
    let creatures = spells * 45 / 100;
    let mut used = [0usize; 8];
    let mut picked: Vec<&'a Known> = Vec::new();
    let mut take = |only_creatures: bool, most: usize, picked: &mut Vec<&'a Known>, used: &mut [usize; 8], strict: bool| {
        offered.retain(|(_, known)| {
            let cost = known.mana.min(7) as usize;
            let fits = picked.len() < most && (!strict || used[cost] < room[cost]) && (!only_creatures || known.creature);
            if fits {
                used[cost] += 1;
                picked.push(known);
            }
            !fits
        });
    };
    take(true, creatures, &mut picked, &mut used, true);
    take(false, spells, &mut picked, &mut used, true);
    take(false, spells, &mut picked, &mut used, false);
    picked
}

/// A deck of `size` cards, `lands` of them lands, that these lead, out of `pool`, in
/// these `colors`. What it `has` already goes before the rest.
pub(crate) fn out_of<R: Rng>(
    pool: &[CardFactory],
    commanders: Vec<CardFactory>,
    colors: ColorSet,
    has: &[CardFactory],
    (size, lands): (usize, usize),
    rng: &mut R,
) -> CommanderList {
    let known: Vec<Known> = pool.iter().map(|make| Known::of(*make, crate::cube::card_def(*make), CommanderKind::Draft)).collect();
    let mut leaders: Vec<&str> = commanders.iter().map(|make| crate::cube::card_def(*make).name).collect();
    let within = |known: &&Known| {
        let leads = leaders.iter().position(|name| *name == known.name);
        leads.inspect(|at| _ = leaders.swap_remove(*at)).is_none() && known.colors.is_subset_of(colors)
    };
    let fits: Vec<&Known> = known.iter().filter(within).collect();
    let mut has: Vec<&str> = has.iter().map(|make| crate::cube::card_def(*make).name).collect();
    let mut worth = |known: &Known| {
        let at = has.iter().position(|name| *name == known.name);
        known.worth + if at.map(|at| has.swap_remove(at)).is_some() { 100.0 } else { 0.0 }
    };
    let mut offered: Vec<(f32, &Known)> = fits.iter().filter(|known| !known.land).map(|known| (worth(known), *known)).collect();
    let size = size - commanders.len();
    let picked = choose(&mut offered, size - lands);
    let mut main: Vec<CardFactory> = picked.iter().map(|known| known.make).collect();
    main.extend(mana(fits.into_iter(), colors, &picked, size - main.len(), rng));
    CommanderList { commanders, main }
}

/// So many lands: those that make more than one of the colors, and basic ones
/// by how much each color is asked for.
fn mana<'a, R: Rng>(
    all: impl Iterator<Item = &'a Known>,
    colors: ColorSet,
    spells: &[&Known],
    many: usize,
    rng: &mut R,
) -> Vec<CardFactory> {
    let own: Vec<Color> = Color::ALL.into_iter().filter(|color| colors.contains(*color)).collect();
    let mut special: Vec<&Known> = all
        .filter(|known| known.land && known.rest && known.colors.is_subset_of(colors) && known.colors.len() >= 2)
        .collect();
    special.shuffle(rng);
    let few = many * [0, 0, 30, 45, 55, 65][own.len()] / 100;
    let mut out: Vec<CardFactory> = special.into_iter().take(few).map(|known| known.make).collect();
    if own.is_empty() {
        out.resize(many, crate::catalog::wastes as CardFactory);
        return out;
    }
    let asked: Vec<f32> = own
        .iter()
        .map(|color| 1.0 + spells.iter().filter(|known| known.colors.contains(*color)).count() as f32)
        .collect();
    let mut given = vec![0.0f32; own.len()];
    while out.len() < many {
        let most = (0..own.len()).max_by(|a, b| (asked[*a] / (given[*a] + 1.0)).total_cmp(&(asked[*b] / (given[*b] + 1.0))));
        let next = most.expect("a color");
        given[next] += 1.0;
        out.push(basic_land_factory(own[next]));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::format::{Deck, validate_command_deck};
    use rand::SeedableRng;

    #[test]
    fn every_deck_is_legal_and_no_two_are_the_same() {
        let mut rng = rand::rngs::StdRng::seed_from_u64(7);
        for kind in [CommanderKind::Brawl, CommanderKind::Oathbreaker, CommanderKind::Pauper] {
            let mut leaders = std::collections::HashSet::new();
            for _ in 0..12 {
                let CommanderList { commanders, main } = deck(kind, &mut rng);
                let defs = |cards: &[CardFactory]| cards.iter().map(|make| make()).collect::<Vec<_>>();
                let deck = Deck { main: defs(&main), commanders: defs(&commanders), sideboard: vec![] };
                assert_eq!(validate_command_deck(&deck, kind), Ok(()), "{}: {}", kind.label(), deck.commanders[0].name);
                let creatures = deck.main.iter().filter(|def| def.is_creature()).count();
                assert!(creatures * 4 >= deck.main.len(), "{creatures} creatures");
                leaders.insert(deck.commanders[0].name);
            }
            assert!(leaders.len() >= 10, "{}: {leaders:?}", kind.label());
        }
    }
}
