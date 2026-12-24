//! `decks::playtest_c` — poison tolerance, the highest commander tax, and sorceries that lead a deck.

use crabomination::card::{CardDefinition, Keyword};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::format::{Deck, validate_commander_deck};
use crabomination::game::types::Target;
use crabomination::game::GameState;

use super::cmdr_kit::*;

/// CR 104.3d — ten and what is tolerated, together, for its controller alone.
#[test]
fn poison_tolerance_raises_the_bar() {
    let lost = |g: &GameState, seat: usize, poison| {
        let mut g = g.clone();
        g.players[seat].poison_counters = poison;
        g.check_state_based_actions();
        g.is_game_over()
    };
    let mut g = pod(2);
    assert!(lost(&g, 0, 10) && !lost(&g, 0, 9));
    let table: [(CardDefinition, u32); 6] = [
        (catalog::drake_with_sets_mechanic(), 12),
        (catalog::burn_the_phyresis(), 14),
        (catalog::naturalize_the_phyresis(), 15),
        (catalog::long_term_phyresis_study(), 16),
        (catalog::meliras_snacks(), 19),
        (catalog::rosewaters_nemesis(), 22),
    ];
    for (def, bar) in table {
        let name = def.name;
        ready(&mut g, 0, def);
        assert_eq!(g.poison_loss_threshold(0), bar, "{name}");
        assert!(lost(&g, 0, bar) && !lost(&g, 0, bar - 1), "{name}");
    }
    assert!(lost(&g, 1, 10), "yours alone");
}

#[test]
fn the_phyresis_enchantments_arrive_with_something() {
    let mut g = pod(2);
    enters(&mut g, 0, catalog::burn_the_phyresis());
    assert_eq!(life(&g, 1), 17);
    let ring = ready(&mut g, 1, catalog::sol_ring());
    enters(&mut g, 0, catalog::naturalize_the_phyresis());
    assert!(!on_board(&g, ring));
    let bear = bury(&mut g, 0, catalog::grizzly_bears());
    enters(&mut g, 0, catalog::long_term_phyresis_study());
    assert!(in_hand(&g, 0, bear) && cards(&g, 0) == 2);
    let snacks = enters(&mut g, 0, catalog::meliras_snacks());
    assert!(cards(&g, 0) == 3 && activate(&mut g, snacks, 0, &[]) && life(&g, 0) == 23);
}

/// CR 903.8 — two for each cast of the dearest commander, not of all together.
#[test]
fn the_highest_commander_tax() {
    let mut g = edh(2);
    let first = g.players[0].commanders[0];
    let second = g.add_card_to_exile(0, catalog::isamaru_hound_of_konda());
    g.players[0].commanders.push(second);
    g.commander_cast_count.insert(first, 2);
    g.commander_cast_count.insert(second, 1);
    let keeper = ready(&mut g, 0, catalog::tax_keeper());
    assert_eq!(pt(&g, keeper), (5, 5));
    let before = life(&g, 1);
    cast(&mut g, catalog::tax_bolt(), &[Target::Player(1)]);
    cast(&mut g, catalog::tax_draw(), &[]);
    cast(&mut g, catalog::tax_hounds(), &[]);
    assert_eq!((before - life(&g, 1), cards(&g, 0), named(&g, "Dog")), (4, 4, 4));
    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    cast(&mut g, catalog::tax_sweeper(), &[]);
    assert!(!on_board(&g, wurm) && named(&g, "Dog") == 0 && pt(&g, keeper) == (1, 1), "five less four");
}

/// CR 903.3a — a sorcery may lead a deck when it says so.
#[test]
fn spell_commanders_lead() {
    let table: [(fn() -> CardDefinition, fn() -> CardDefinition); 5] = [
        (catalog::lava_axe_commander, catalog::mountain),
        (catalog::clear_the_mind_commander, catalog::island),
        (catalog::rampant_growth_commander, catalog::forest),
        (catalog::ransack_the_lab_commander, catalog::swamp),
        (catalog::gather_the_townsfolk_commander, catalog::plains),
    ];
    for (leads, basic) in table {
        let of = |commander| Deck { main: vec![basic(); 99], commanders: vec![commander], ..Default::default() };
        let identity = |d: &Deck| validate_commander_deck(d).err().map_or(0, |(_, errors)| errors.len());
        assert_eq!(identity(&of(leads())), 0, "{}", leads().name);
        assert!(identity(&of(catalog::lightning_bolt())) > 0);
    }

    let mut g = pod(2);
    cast(&mut g, catalog::lava_axe_commander(), &[Target::Player(1)]);
    cast(&mut g, catalog::gather_the_townsfolk_commander(), &[]);
    assert_eq!((life(&g, 1), named(&g, "Human")), (15, 2));
    g.players[0].life = 5;
    cast(&mut g, catalog::gather_the_townsfolk_commander(), &[]);
    assert_eq!(named(&g, "Human"), 7);

    let mut g = pod(2);
    bury(&mut g, 1, catalog::craw_wurm());
    let library = g.players[1].library.len();
    cast(&mut g, catalog::clear_the_mind_commander(), &[Target::Player(1)]);
    assert_eq!((g.players[1].library.len(), g.players[1].graveyard.len(), cards(&g, 0)), (library + 1, 0, 1));
    let land = g.add_card_to_library(0, catalog::forest());
    script(&mut g, [DecisionAnswer::Search(Some(land))]);
    cast(&mut g, catalog::rampant_growth_commander(), &[]);
    assert!(tapped(&g, land));
    let buried = g.players[0].graveyard.len();
    cast(&mut g, catalog::ransack_the_lab_commander(), &[]);
    assert_eq!((cards(&g, 0), g.players[0].graveyard.len()), (2, buried + 3), "two cards and the spell");
}

#[test]
fn segovian_sword_raises_a_very_small_squid() {
    let mut g = pod(2);
    enters(&mut g, 0, catalog::segovian_sword());
    let squid = tokens(&g, 0)[0];
    assert!(pt(&g, squid) == (1, 1) && has(&g, squid, Keyword::Skulk));
}
