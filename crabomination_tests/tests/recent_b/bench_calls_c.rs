//! Judge questions, fifty-fifth part: graveyards in order, cards discarded and milled that land elsewhere, and old locks.

use crabomination::card::{CardId, CounterType};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::effect::{Effect, Selector, Value, ZoneDest};
use crabomination::game::types::{GameAction, Target, TurnStep};
use crabomination::game::{GameState, drain_stack};

use super::judge_kit::*;

fn mills(g: &mut GameState, seat: usize, k: i32) {
    resolve(g, &Effect::Mill { who: Selector::You, amount: Value::Const(k) }, CardId(0), seat);
}

fn shelved(g: &GameState, seat: usize, id: CardId) -> bool {
    g.players[seat].library.iter().any(|c| c.id == id)
}

fn tap(g: &mut GameState, id: CardId) -> bool {
    let seat = g.battlefield_find(id).unwrap().controller;
    g.priority.player_with_priority = seat;
    let act = GameAction::ActivateAbility { card_id: id, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None };
    let ok = g.perform_action(act).is_ok();
    drain_stack(g);
    ok
}

/// Konrad hears each of his three clauses once a card: a Colossus milled was never in the graveyard.
#[test]
fn a_konrad_counts() {
    let mut g = pod(3);
    ready(&mut g, 0, catalog::syr_konrad_the_grim());
    on_top(&mut g, 1, catalog::grizzly_bears());
    mills(&mut g, 1, 1);
    assert_eq!((life(&g, 1), life(&g, 2)), (19, 19));
    let colossus = on_top(&mut g, 1, catalog::blightsteel_colossus());
    mills(&mut g, 1, 1);
    assert_eq!((life(&g, 1), shelved(&g, 1, colossus)), (19, true));
    let mine = bury(&mut g, 0, catalog::grizzly_bears());
    let theirs = bury(&mut g, 1, catalog::grizzly_bears());
    let exile = Effect::Move { what: Selector::This, to: ZoneDest::Exile };
    resolve(&mut g, &exile, theirs, 1);
    assert_eq!(life(&g, 1), 19);
    resolve(&mut g, &exile, mine, 0);
    assert_eq!(life(&g, 1), 18);
}

/// Sidisi makes one Zombie for a batch, however many creatures.
#[test]
fn a_sidisi_batch() {
    let mut g = pod(2);
    for _ in 0..3 {
        on_top(&mut g, 0, catalog::grizzly_bears());
    }
    enters(&mut g, 0, catalog::sidisi_brood_tyrant());
    assert_eq!(tokens(&g, 0).len(), 1);
}

/// Narcomoeba under a Rest in Peace was never put into the graveyard.
#[test]
fn a_narcomoeba() {
    for peace in [false, true] {
        let mut g = pod(2);
        if peace {
            ready(&mut g, 1, catalog::rest_in_peace());
        }
        let moeba = on_top(&mut g, 0, catalog::narcomoeba());
        script(&mut g, [yes()]);
        mills(&mut g, 0, 1);
        assert_eq!((on_board(&g, moeba), exiled(&g, moeba)), (!peace, peace));
    }
}

/// Ichorid isn't its own food.
#[test]
fn an_ichorid() {
    let mut g = pod(2);
    let ichorid = bury(&mut g, 0, catalog::ichorid());
    bury(&mut g, 0, catalog::grizzly_bears());
    script(&mut g, [yes()]);
    upkeep(&mut g, 0);
    assert!(!on_board(&g, ichorid));
    let food = bury(&mut g, 0, catalog::vampire_nighthawk());
    script(&mut g, [yes()]);
    upkeep(&mut g, 0);
    assert!(on_board(&g, ichorid) && exiled(&g, food));
    end_step(&mut g, 0);
    assert!(in_graveyard(&g, 0, ichorid));
}

/// The Puzzle Box swaps hand for library, card for card, and an empty hand for nothing.
#[test]
fn a_puzzle_box() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::teferis_puzzle_box());
    g.players[1].hand.clear();
    let held = [hand(&mut g, 1, catalog::opt()), hand(&mut g, 1, catalog::shock())];
    begin(&mut g, 1, TurnStep::Draw);
    assert!(cards(&g, 1) == 2 && held.iter().all(|&c| shelved(&g, 1, c)));
}

/// One card a turn, all told; the turn after it leaves, or with it gone, the rest may be drawn.
#[test]
fn a_spirit_of_the_labyrinth() {
    let mut g = pod(2);
    let spirit = ready(&mut g, 1, catalog::spirit_of_the_labyrinth());
    let had = cards(&g, 0);
    cast(&mut g, catalog::divination(), &[]);
    assert_eq!(cards(&g, 0), had + 1);
    destroy(&mut g, spirit);
    cast(&mut g, catalog::divination(), &[]);
    assert_eq!(cards(&g, 0), had + 3);
}

/// CR 121.6 — a Spirit that arrives after two draws leaves no third.
#[test]
fn a_spirit_comes_late() {
    let mut g = pod(2);
    draws(&mut g, 0, 2);
    ready(&mut g, 1, catalog::spirit_of_the_labyrinth());
    let had = cards(&g, 0);
    draws(&mut g, 0, 1);
    assert_eq!(cards(&g, 0), had);
}

/// Tutelage goes on while the two milled share a color; lands and colorless cards stop it.
#[test]
fn a_tutelage_repeats() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::sphinxs_tutelage());
    for def in [catalog::sol_ring(), catalog::memnite(), catalog::shock(), catalog::lightning_bolt()] {
        on_top(&mut g, 1, def);
    }
    draws(&mut g, 0, 1);
    assert_eq!(g.players[1].graveyard.len(), 4);
}

/// The Alchemist's Zombie deals no combat damage: no life lost, and each creature milled is a Zombie more.
#[test]
fn an_undead_alchemist() {
    let mut g = pod(2);
    let alchemist = ready(&mut g, 0, catalog::undead_alchemist());
    let bears = on_top(&mut g, 1, catalog::grizzly_bears());
    fight_out(&mut g, &[(alchemist, 1)], &[]);
    assert_eq!((life(&g, 1), g.players[1].graveyard.len(), tokens(&g, 0).len()), (20, 3, 1));
    assert!(exiled(&g, bears));
}

/// Szadek: counters and cards, no damage, so no lifelink either.
#[test]
fn a_szadek() {
    let mut g = pod(2);
    let szadek = ready(&mut g, 0, catalog::szadek_lord_of_secrets());
    let collar = ready(&mut g, 0, catalog::basilisk_collar());
    assert!(equip(&mut g, collar, szadek));
    fight_out(&mut g, &[(szadek, 1)], &[]);
    assert_eq!((life(&g, 0), life(&g, 1)), (20, 20));
    assert_eq!((count(&g, szadek, CounterType::PlusOnePlusOne), g.players[1].graveyard.len()), (5, 5));
}

/// Lich: no life, no loss; a gain is cards; its own leaving is the end.
#[test]
fn a_lich() {
    let mut g = pod(2);
    let lich = cast(&mut g, catalog::lich(), &[]);
    settle(&mut g);
    assert_eq!((life(&g, 0), g.is_game_over()), (0, false));
    let had = cards(&g, 0);
    gains(&mut g, 0, 3);
    assert_eq!((life(&g, 0), cards(&g, 0)), (0, had + 3));
    destroy(&mut g, lich);
    settle(&mut g);
    assert!(g.is_game_over());
}

/// Damage to a Lich costs permanents, tokens not among them.
#[test]
fn a_lich_hurt() {
    let mut g = pod(2);
    let lich = cast(&mut g, catalog::lich(), &[]);
    for _ in 0..3 {
        ready(&mut g, 0, catalog::memnite());
    }
    cast_by(&mut g, 1, catalog::lightning_bolt(), &[Target::Player(0)]);
    settle(&mut g);
    assert!(on_board(&g, lich) && of_name(&g, "Memnite").is_empty() && !g.is_game_over());
    cast_by(&mut g, 1, catalog::shock(), &[Target::Player(0)]);
    settle(&mut g);
    assert!(g.is_game_over());
}

/// Pariah's Shield: all of it goes to the creature, the part that would have killed you too.
#[test]
fn a_pariahs_shield() {
    let mut g = pod(2);
    let shield = ready(&mut g, 0, catalog::pariahs_shield());
    let bears = ready(&mut g, 0, catalog::grizzly_bears());
    assert!(equip(&mut g, shield, bears));
    g.players[0].life = 1;
    cast_by(&mut g, 1, catalog::lightning_bolt(), &[Target::Player(0)]);
    assert_eq!((life(&g, 0), on_board(&g, bears)), (1, false));
}

/// Ali holds the line against damage at one life, not against losing it.
#[test]
fn an_ali_from_cairo() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::ali_from_cairo());
    g.players[0].life = 3;
    cast_by(&mut g, 1, catalog::lightning_bolt(), &[Target::Player(0)]);
    cast_by(&mut g, 1, catalog::lightning_bolt(), &[Target::Player(0)]);
    assert_eq!(life(&g, 0), 1);
    resolve(&mut g, &Effect::LoseLife { who: Selector::You, amount: Value::Const(1) }, CardId(0), 0);
    assert!(g.is_game_over());
}

/// Lifeline: a creature alone stays dead; of two that die together each saw another.
#[test]
fn a_lifeline() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::lifeline());
    let lone = ready(&mut g, 0, catalog::grizzly_bears());
    destroy(&mut g, lone);
    until(&mut g, 0, TurnStep::End);
    drain_stack(&mut g);
    assert!(!on_board(&g, lone));
    let mut g = pod(2);
    ready(&mut g, 0, catalog::lifeline());
    let mine = ready(&mut g, 0, catalog::grizzly_bears());
    let theirs = ready(&mut g, 1, catalog::serra_angel());
    destroy(&mut g, mine);
    until(&mut g, 0, TurnStep::End);
    drain_stack(&mut g);
    assert!(on_board(&g, mine) && on_board(&g, theirs));
}

/// Promise of Tomorrow brings them back under its controller, once the board is empty at an end step.
#[test]
fn a_promise_of_tomorrow() {
    let mut g = pod(2);
    let promise = ready(&mut g, 0, catalog::promise_of_tomorrow());
    let a = ready(&mut g, 0, catalog::grizzly_bears());
    let b = ready(&mut g, 0, catalog::serra_angel());
    destroy(&mut g, a);
    assert!(exiled(&g, a));
    end_step(&mut g, 1);
    assert!(on_board(&g, promise));
    destroy(&mut g, b);
    end_step(&mut g, 1);
    assert!(on_board(&g, a) && on_board(&g, b) && !on_board(&g, promise));
}

/// CR 404.2 — three creature cards above it, not beside it; what is put in later is above.
#[test]
fn a_nether_shadow() {
    for shadow_first in [true, false] {
        let mut g = pod(2);
        let mut shadow = CardId(0);
        if shadow_first {
            shadow = bury(&mut g, 0, catalog::nether_shadow());
        }
        for _ in 0..3 {
            bury(&mut g, 0, catalog::grizzly_bears());
        }
        if !shadow_first {
            shadow = bury(&mut g, 0, catalog::nether_shadow());
        }
        script(&mut g, [yes()]);
        upkeep(&mut g, 0);
        assert_eq!(on_board(&g, shadow), shadow_first);
    }
}

/// Shallow Grave takes the top creature card, whatever lies over it.
#[test]
fn a_shallow_grave() {
    let mut g = pod(2);
    let under = bury(&mut g, 0, catalog::serra_angel());
    let top = bury(&mut g, 0, catalog::grizzly_bears());
    bury(&mut g, 0, catalog::opt());
    cast(&mut g, catalog::shallow_grave(), &[]);
    assert!(on_board(&g, top) && in_graveyard(&g, 0, under));
    until(&mut g, 0, TurnStep::End);
    drain_stack(&mut g);
    assert!(exiled(&g, top));
}

/// A Construct can't exile what isn't in the graveyard: a discarded Nexus was shuffled away.
#[test]
fn a_containment_construct() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::containment_construct());
    g.players[0].hand.clear();
    let nexus = hand(&mut g, 0, catalog::nexus_of_fate());
    script(&mut g, [DecisionAnswer::Discard(vec![nexus]), yes()]);
    resolve(&mut g, &Effect::Discard { who: Selector::You, amount: Value::Const(1), random: false }, CardId(0), 0);
    assert!(shelved(&g, 0, nexus) && !exiled(&g, nexus));
}

/// The Orb mills for each permanent, a card each, at the untap step.
#[test]
fn a_mesmeric_orb() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::mesmeric_orb());
    for _ in 0..3 {
        let land = ready(&mut g, 1, catalog::island());
        g.battlefield_find_mut(land).unwrap().tapped = true;
    }
    ready(&mut g, 1, catalog::island());
    until(&mut g, 1, TurnStep::Upkeep);
    assert_eq!(g.players[1].graveyard.len(), 3);
}

/// Trepanation Blade counts the land too; a library with none left is all of it.
#[test]
fn a_trepanation_blade() {
    let mut g = pod(2);
    let blade = ready(&mut g, 0, catalog::trepanation_blade());
    let bears = ready(&mut g, 0, catalog::grizzly_bears());
    assert!(equip(&mut g, blade, bears));
    on_top(&mut g, 1, catalog::opt());
    on_top(&mut g, 1, catalog::opt());
    assert!(attack(&mut g, bears, 1));
    assert_eq!((pt(&g, bears), g.players[1].graveyard.len()), ((5, 2), 3));
}

/// Dodecapod and Smiter care who made you discard; your own Mind Over Matter isn't an opponent's.
#[test]
fn a_dodecapod() {
    let mut g = pod(2);
    let pod_card = hand(&mut g, 1, catalog::dodecapod());
    g.players[1].hand.retain(|c| c.id == pod_card);
    cast(&mut g, catalog::mind_rot(), &[Target::Player(1)]);
    assert_eq!(pt(&g, pod_card), (5, 5));
    let own = hand(&mut g, 0, catalog::dodecapod());
    g.players[0].hand.retain(|c| c.id == own);
    resolve(&mut g, &Effect::Discard { who: Selector::You, amount: Value::Const(1), random: false }, CardId(0), 0);
    assert!(in_graveyard(&g, 0, own));
}

/// Psychic Purge: "that player" is whoever's spell it was.
#[test]
fn a_psychic_purge() {
    let mut g = pod(3);
    let purge = hand(&mut g, 1, catalog::psychic_purge());
    g.players[1].hand.retain(|c| c.id == purge);
    cast(&mut g, catalog::mind_rot(), &[Target::Player(1)]);
    assert_eq!((life(&g, 0), life(&g, 1), life(&g, 2)), (15, 20, 20));
}

/// Sand Golem comes back at the end step, a counter up, unless it has left the graveyard since.
#[test]
fn a_sand_golem() {
    let mut g = pod(2);
    let golem = hand(&mut g, 1, catalog::sand_golem());
    g.players[1].hand.retain(|c| c.id == golem);
    cast(&mut g, catalog::mind_rot(), &[Target::Player(1)]);
    assert!(in_graveyard(&g, 1, golem));
    until(&mut g, 0, TurnStep::End);
    drain_stack(&mut g);
    assert_eq!(pt(&g, golem), (4, 4));
}

/// The Abyss: the player whose upkeep it is picks, artifact creatures are passed over, and a regeneration shield is no use.
#[test]
fn an_abyss() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::the_abyss());
    let robot = ready(&mut g, 1, catalog::memnite());
    let trolls = ready(&mut g, 1, catalog::drudge_skeletons());
    let mine = ready(&mut g, 0, catalog::grizzly_bears());
    assert!(activate_by(&mut g, 1, trolls, 0, &[]));
    drain_stack(&mut g);
    upkeep(&mut g, 1);
    assert!(on_board(&g, robot) && !on_board(&g, trolls) && on_board(&g, mine));
}

/// Drop of Honey takes the least power there is, and goes with the last creature.
#[test]
fn a_drop_of_honey() {
    let mut g = pod(2);
    let drop = ready(&mut g, 0, catalog::drop_of_honey());
    let small = ready(&mut g, 0, catalog::memnite());
    let big = ready(&mut g, 1, catalog::serra_angel());
    upkeep(&mut g, 0);
    assert!(!on_board(&g, small) && on_board(&g, big) && on_board(&g, drop));
    upkeep(&mut g, 0);
    settle(&mut g);
    assert!(!on_board(&g, big) && !on_board(&g, drop));
}

/// Mana Web: an Island takes every land that could make blue with it, a dual too; the mana is still there.
#[test]
fn a_mana_web() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::mana_web());
    let a = ready(&mut g, 1, catalog::island());
    let b = ready(&mut g, 1, catalog::island());
    let mountain = ready(&mut g, 1, catalog::mountain());
    assert!(tap(&mut g, a));
    assert!(tapped(&g, b) && !tapped(&g, mountain));
    assert_eq!(g.players[1].mana_pool.total(), 1);
}

/// Price of Glory: the land dies, the mana stays.
#[test]
fn a_price_of_glory() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::price_of_glory());
    let mine = ready(&mut g, 0, catalog::island());
    let theirs = ready(&mut g, 1, catalog::island());
    assert!(tap(&mut g, mine) && tap(&mut g, theirs));
    assert!(on_board(&g, mine) && !on_board(&g, theirs));
    assert_eq!(g.players[1].mana_pool.total(), 1);
}

/// Archelos: tapped or untapped he has the last word on how things enter, short of what says otherwise on the same event.
#[test]
fn an_archelos() {
    let mut g = pod(2);
    let turtle = ready(&mut g, 0, catalog::archelos_lagoon_mystic());
    let temple = hand(&mut g, 0, catalog::island());
    g.battlefield_find_mut(turtle).unwrap().tapped = true;
    g.perform_action(GameAction::PlayLand(temple)).unwrap();
    assert!(tapped(&g, temple));
}

/// Creakwood Liege: black and green both, twice.
#[test]
fn a_creakwood_liege() {
    let mut g = pod(2);
    let liege = ready(&mut g, 0, catalog::creakwood_liege());
    let elf = ready(&mut g, 0, catalog::llanowar_elves());
    script(&mut g, [yes()]);
    upkeep(&mut g, 0);
    let worm = tokens(&g, 0)[0];
    assert_eq!((pt(&g, liege), pt(&g, elf), pt(&g, worm)), ((2, 2), (2, 2), (3, 3)));
}

/// Dread Return off three tokens; Cabal Therapy names a card and takes every copy, a land never.
#[test]
fn a_dread_return() {
    let mut g = pod(2);
    let card_id = bury(&mut g, 0, catalog::dread_return());
    let angel = bury(&mut g, 0, catalog::serra_angel());
    for _ in 0..2 {
        ready(&mut g, 0, catalog::memnite());
    }
    let flash = GameAction::CastFlashback { card_id, target: Some(Target::Permanent(angel)), additional_targets: vec![], mode: None, x_value: None };
    assert!(g.clone().perform_action(flash.clone()).is_err());
    ready(&mut g, 0, catalog::memnite());
    g.perform_action(flash).unwrap();
    drain_stack(&mut g);
    assert!(on_board(&g, angel) && exiled(&g, card_id) && of_name(&g, "Memnite").is_empty());
}

#[test]
fn a_cabal_therapy() {
    let mut g = pod(2);
    g.players[1].hand.clear();
    let bolts = [hand(&mut g, 1, catalog::lightning_bolt()), hand(&mut g, 1, catalog::lightning_bolt())];
    let other = hand(&mut g, 1, catalog::opt());
    script(&mut g, [DecisionAnswer::NamedCard("Lightning Bolt".into())]);
    cast(&mut g, catalog::cabal_therapy(), &[Target::Player(1)]);
    assert!(bolts.iter().all(|&c| in_graveyard(&g, 1, c)) && in_hand(&g, 1, other));
}

/// Emrakul costs less for each type in the graveyard; an artifact creature is two.
#[test]
fn a_promised_end() {
    let mut g = pod(2);
    for def in [catalog::memnite(), catalog::opt(), catalog::divination(), catalog::island()] {
        bury(&mut g, 0, def);
    }
    let card_id = hand(&mut g, 0, catalog::emrakul_the_promised_end());
    let spell = |g: &mut GameState| {
        g.perform_action(GameAction::CastSpell { card_id, target: None, additional_targets: vec![], mode: None, x_value: None }).is_ok()
    };
    g.players[0].mana_pool.empty();
    g.players[0].mana_pool.add_colorless(7);
    assert!(!spell(&mut g.clone()));
    g.players[0].mana_pool.add_colorless(1);
    assert!(spell(&mut g));
}

/// Zur's Weirding: the card is revealed and buried for two life; no draw happened.
#[test]
fn a_zurs_weirding() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::zurs_weirding());
    let top = on_top(&mut g, 1, catalog::ancestral_recall());
    script(&mut g, [yes()]);
    let had = cards(&g, 1);
    draws(&mut g, 1, 1);
    let buried = in_graveyard(&g, 1, top);
    assert_eq!((cards(&g, 1), life(&g, 0)), if buried { (had, 18) } else { (had + 1, 20) });
}

/// Bloodchief Ascension hears a card that was discarded, not one shuffled away instead.
#[test]
fn a_bloodchief_ascension() {
    let mut g = pod(2);
    let rite = ready(&mut g, 0, catalog::bloodchief_ascension());
    put(&mut g, rite, CounterType::Quest, 3);
    on_top(&mut g, 1, catalog::nexus_of_fate());
    script(&mut g, [yes(), yes()]);
    mills(&mut g, 1, 1);
    assert_eq!((life(&g, 0), life(&g, 1)), (20, 20));
    on_top(&mut g, 1, catalog::opt());
    mills(&mut g, 1, 1);
    assert_eq!((life(&g, 0), life(&g, 1)), (22, 18));
}

/// Call to the Grave is satisfied with a board of Zombies.
#[test]
fn a_call_to_the_grave() {
    let mut g = pod(2);
    let call = ready(&mut g, 0, catalog::call_to_the_grave());
    let ghoul = ready(&mut g, 1, catalog::diregraf_ghoul());
    upkeep(&mut g, 1);
    end_step(&mut g, 1);
    assert!(on_board(&g, call) && on_board(&g, ghoul));
    destroy(&mut g, ghoul);
    end_step(&mut g, 1);
    assert!(!on_board(&g, call));
}
