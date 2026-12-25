//! `CRAB_POD_SALT=<n>`: each game, `n` nonland cards of every pod deck are
//! swapped for catalog cards **no seated deck plays**, inside the commander's
//! color identity (CR 903.5c). About 10,400 of the catalog's 33,700 factories
//! (2026-12-22) are seated nowhere: they ship on unit tests alone. A sweep tool: the
//! draw is a pure function of (seed, game, seat), so a salted game replays under
//! the same variable, and the decks are no format's.
//!
//! `CRAB_POD_SALT_NAMES="Yixlid Jailer|Drain Power"` draws from those cards only,
//! seated or not: a batch of new cards, over and over. Alone it salts four a
//! deck, and a name no castable card answers to is called out.

use std::sync::OnceLock;

use crate::card::CardType;
use crate::cube::CardFactory;
use crate::mana::ColorSet;

use super::PodDeck;

/// Cards per deck, read once (`None`: off).
pub(crate) fn rate() -> Option<usize> {
    static RATE: OnceLock<Option<usize>> = OnceLock::new();
    *RATE.get_or_init(|| match std::env::var("CRAB_POD_SALT") {
        Ok(n) => n.parse().ok().filter(|&n| n > 0),
        Err(_) => std::env::var_os("CRAB_POD_SALT_NAMES").map(|_| 4),
    })
}

struct Grain {
    factory: CardFactory,
    name: &'static str,
    identity: ColorSet,
}

/// Every castable paper catalog card outside the seated decks, in catalog order.
/// Seated is judged by factory address — a duplicate the linker split only
/// salts a card that is played already.
fn shaker() -> &'static [Grain] {
    static SHAKER: OnceLock<Vec<Grain>> = OnceLock::new();
    SHAKER.get_or_init(|| {
        let seated: crate::fxhash::HashSet<usize> = super::target_decks()
            .iter()
            .flat_map(|d| d.commanders.iter().chain(d.main))
            .map(|f| *f as usize)
            .collect();
        let named = std::env::var("CRAB_POD_SALT_NAMES").ok();
        let wanted = |name: &str| named.as_ref().is_some_and(|l| l.split('|').any(|n| n == name));
        let grains: Vec<Grain> = crabomination_catalog::sets::all_factories::all_catalog_card_factories()
            .filter(|f| named.is_some() || !seated.contains(&(*f as usize)))
            .filter_map(|factory| {
                let d = factory();
                if named.is_some() && !wanted(d.name) {
                    return None;
                }
                use crabomination_catalog::sets::all_factories::{is_digital_only, is_playtest};
                if named.is_none() && (is_digital_only(d.name) || is_playtest(d.name)) {
                    return None;
                }
                let castable = !d.cost.symbols.is_empty() && !d.ante_only;
                let deck_card = d.card_types.iter().all(|t| {
                    matches!(
                        t,
                        CardType::Creature
                            | CardType::Artifact
                            | CardType::Enchantment
                            | CardType::Instant
                            | CardType::Sorcery
                            | CardType::Planeswalker
                            | CardType::Battle
                            | CardType::Kindred
                    )
                });
                (castable && deck_card).then(|| Grain { factory, name: d.name, identity: crate::format::color_identity(&d) })
            })
            .collect();
        for name in named.iter().flat_map(|l| l.split('|')).filter(|n| !grains.iter().any(|g| g.name == *n)) {
            eprintln!("salt: no castable nonland card is named {name:?}");
        }
        grains
    })
}

/// `deck` with `n` of its nonlands swapped, for game `game` of `seed` at `seat`.
/// The list is leaked: a few hundred bytes a seat a game, in a sweep.
pub(crate) fn salted(deck: &PodDeck, n: usize, seed: u64, seat: usize) -> PodDeck {
    let mut x = seed ^ (seat as u64 + 1).wrapping_mul(0xA24B_AED4_963E_E407);
    let mut next = |below: usize| {
        x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = x;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((z ^ (z >> 31)) % below.max(1) as u64) as usize
    };
    let mut identity = ColorSet::empty();
    for f in deck.commanders {
        identity = identity.union(crate::format::color_identity(&f()));
    }
    let grains: Vec<&Grain> = shaker().iter().filter(|g| g.identity.is_subset_of(identity)).collect();
    let mut main = deck.main.to_vec();
    let mut spells: Vec<usize> = (0..main.len()).filter(|&i| !main[i]().is_land()).collect();
    let mut names: Vec<&'static str> = Vec::new();
    for _ in 0..n {
        if grains.is_empty() || spells.is_empty() {
            break;
        }
        let slot = spells.swap_remove(next(spells.len()));
        let grain = grains[next(grains.len())];
        main[slot] = grain.factory;
        names.push(grain.name);
    }
    if std::env::var_os("CRAB_POD_SALT_LOG").is_some() {
        eprintln!("salt seat {seat} ({}): {}", deck.name, names.join(", "));
    }
    PodDeck { main: Box::leak(main.into_boxed_slice()), ..*deck }
}
