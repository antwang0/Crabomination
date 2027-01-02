//! The second read (two-hundred-sixty-seventh): damage shields, suppressors, keyword costs, what one permanent pays twice.

use super::judge_kit::*;
use crabomination::card::{CardDefinition, CardId, CounterType, Keyword};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::effect::{Effect, Selector};
use crabomination::game::types::{GameAction, StackItem, Target, TurnStep};
use crabomination::game::{GameState, drain_stack};
use crabomination::mana::Color;

type Card = fn() -> CardDefinition;

const PLUS: CounterType = CounterType::PlusOnePlusOne;

fn face(n: usize) -> Target {
    Target::Player(n)
}

fn pick(ids: &[CardId]) -> DecisionAnswer {
    DecisionAnswer::Cards(ids.to_vec())
}

fn person(g: &mut GameState, seat: usize, answers: &[DecisionAnswer], act: impl FnOnce(&mut GameState)) {
    g.players[seat].manual_mana = true;
    answering(g, seat, answers, act);
    g.players[seat].manual_mana = false;
}

fn sides() -> GameState {
    let mut g = pod(4);
    g.assign_teams(vec![vec![0, 1], vec![2, 3]]).unwrap();
    g
}

/// Seat 0 casts `def` off what floats.
fn try_cast(g: &mut GameState, def: CardDefinition, targets: &[Target]) -> bool {
    let card_id = hand(g, 0, def);
    g.priority.player_with_priority = 0;
    let (target, additional_targets) = (targets.first().cloned(), targets.iter().skip(1).cloned().collect());
    let ok = g.perform_action(GameAction::CastSpell { card_id, target, additional_targets, mode: None, x_value: None }).is_ok();
    drain_stack(g);
    ok
}

/// Seat 0 activates off what floats.
fn try_ability(g: &mut GameState, card_id: CardId, ability_index: usize, targets: &[Target]) -> bool {
    g.priority.player_with_priority = 0;
    let target = targets.first().cloned();
    let ok = g
        .perform_action(GameAction::ActivateAbility { card_id, ability_index, target, additional_targets: vec![], x_value: None, mode: None })
        .is_ok();
    drain_stack(g);
    ok
}

// ── Shields ─────────────────────────────────────────────────────────────────

/// CR 615.12 — "prevent 1 of that damage" prevents nothing under a Leyline of Punishment.
#[test]
fn cr_615_12_an_armor_punished() {
    for (shield, dealt) in [(catalog::urzas_armor as Card, 2), (catalog::gisela_blade_of_goldnight, 1)] {
        for leyline in [false, true] {
            let mut g = pod(2);
            ready(&mut g, 1, shield());
            if leyline {
                ready(&mut g, 0, catalog::leyline_of_punishment());
            }
            let was = life(&g, 1);
            cast(&mut g, catalog::lightning_bolt(), &[face(1)]);
            assert_eq!(was - life(&g, 1), if leyline { 3 } else { dealt }, "{}", shield().name);
        }
    }
}

/// Energy Field stops sources you don't control: your own Ancient Tomb still burns.
#[test]
fn a_field_against_others() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::energy_field());
    let tomb = ready(&mut g, 0, catalog::ancient_tomb());
    let was = life(&g, 0);
    assert!(activate(&mut g, tomb, 0, &[]));
    assert_eq!(was - life(&g, 0), 2);
    cast_by(&mut g, 1, catalog::lightning_bolt(), &[face(0)]);
    assert_eq!(was - life(&g, 0), 2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    g.active_player_idx = 1;
    assert!(attack(&mut g, bear, 0));
    while g.step != TurnStep::PostCombatMain {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    assert_eq!(was - life(&g, 0), 2);
}

/// CR 305.7 — a Glacial Chasm under a Blood Moon is a Mountain: no shield.
#[test]
fn cr_305_7_a_chasm_under_the_moon() {
    let mut g = pod(2);
    ready(&mut g, 1, catalog::glacial_chasm());
    ready(&mut g, 0, catalog::blood_moon());
    settle(&mut g);
    let was = life(&g, 1);
    cast(&mut g, catalog::lightning_bolt(), &[face(1)]);
    assert_eq!(was - life(&g, 1), 3);
}

/// The Wanderer shields "you and other permanents you control", not herself.
#[test]
fn a_wanderer_unshielded() {
    let mut g = pod(2);
    let (wanderer, bear) = (walker(&mut g, 1, catalog::the_wanderer(), 5), ready(&mut g, 1, catalog::grizzly_bears()));
    cast(&mut g, catalog::lightning_bolt(), &[perm(wanderer)]);
    cast(&mut g, catalog::lightning_bolt(), &[perm(bear)]);
    assert_eq!((count(&g, wanderer, CounterType::Loyalty), on_board(&g, bear)), (2, true));
}

/// CR 702.16e — protection from a player stops what their Pyroclasm would deal; from a parity, an Earthquake's with its X.
#[test]
fn cr_702_16e_a_nemesis_in_a_sweep() {
    let mut g = pod(2);
    script(&mut g, [DecisionAnswer::Amount(0)]);
    let nemesis = enters(&mut g, 1, catalog::true_name_nemesis());
    cast(&mut g, catalog::pyroclasm(), &[]);
    settle(&mut g);
    assert!(on_board(&g, nemesis));
}

/// CR 702.89a — umbra armor takes the deathtouch off with the damage.
#[test]
fn cr_702_89a_an_umbra_against_rats() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    cast(&mut g, catalog::boar_umbra(), &[perm(bear)]);
    g.battlefield_find_mut(bear).unwrap().damage = 1;
    g.battlefield_find_mut(bear).unwrap().dealt_deathtouch_damage = true;
    settle(&mut g);
    assert!(on_board(&g, bear) && named(&g, "Boar Umbra") == 0);
    let sorcerer = ready(&mut g, 0, catalog::prodigal_sorcerer());
    assert!(activate(&mut g, sorcerer, 0, &[perm(bear)]));
    settle(&mut g);
    assert!(on_board(&g, bear));
}

// ── Lands, counters, zones ──────────────────────────────────────────────────

/// CR 721.3d — a countered Omen is in the graveyard; one that resolves is in the library.
#[test]
fn cr_721_3d_an_omen_countered() {
    for countered in [false, true] {
        let mut g = pod(2);
        let bear = ready(&mut g, 1, catalog::grizzly_bears());
        let dragon = hand(&mut g, 0, catalog::dirgur_island_dragon());
        flood(&mut g, 0);
        g.priority.player_with_priority = 0;
        let act = |target| GameAction::CastOmen { card_id: dragon, target, additional_targets: vec![], mode: None, x_value: None };
        assert!(g.perform_action(act(Some(perm(bear)))).is_ok() || g.perform_action(act(None)).is_ok());
        if countered {
            cast_by(&mut g, 1, catalog::counterspell(), &[perm(dragon)]);
        }
        drain_stack(&mut g);
        let home = g.players[0].library.iter().any(|c| c.id == dragon);
        assert_eq!((in_graveyard(&g, 0, dragon), home), (countered, !countered));
    }
}

/// CR 305.7 — an Urborg that is a Mountain makes no Swamps for a Nightmare to count.
#[test]
fn cr_305_7_a_nightmare_without_swamps() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::urborg_tomb_of_yawgmoth());
    for _ in 0..3 {
        ready(&mut g, 0, catalog::plains());
    }
    let horse = ready(&mut g, 0, catalog::nightmare());
    assert_eq!(pt(&g, horse), (4, 4));
    ready(&mut g, 1, catalog::blood_moon());
    assert_eq!(pt(&g, horse), (0, 0));
}

/// CR 305.7 — what another effect gave a land stays under a Blood Moon: a Terra Eternal older than it.
#[test]
fn cr_305_7_a_land_keeps_what_it_was_given() {
    for moon_first in [false, true] {
        let mut g = pod(2);
        let order: [Card; 2] = if moon_first { [catalog::blood_moon, catalog::terra_eternal] } else { [catalog::terra_eternal, catalog::blood_moon] };
        for def in order {
            enters(&mut g, 0, def());
        }
        let land = ready(&mut g, 1, catalog::wasteland());
        assert!(has(&g, land, Keyword::Indestructible), "{moon_first}");
        assert!(!activate_by(&mut g, 1, land, 1, &[perm(land)]));
    }
}

/// CR 102.3 — a teammate's spell takes no counter off a Deep-Sea Kraken.
#[test]
fn cr_102_3_a_kraken_and_a_friend() {
    let mut g = sides();
    let kraken = hand(&mut g, 0, catalog::deep_sea_kraken());
    flood(&mut g, 0);
    g.perform_action(GameAction::Suspend { card_id: kraken }).unwrap();
    let time = |g: &GameState| g.exile.iter().find(|c| c.id == kraken).unwrap().counter_count(CounterType::Time);
    let was = time(&g);
    cast_by(&mut g, 1, catalog::lightning_bolt(), &[face(2)]);
    assert_eq!(time(&g), was);
    cast_by(&mut g, 2, catalog::lightning_bolt(), &[face(0)]);
    assert_eq!(time(&g), was - 1);
}

/// CR 122.6 — no counter was put: an Animation Module hears nothing of a bloodthirst a Blightbeetle stopped.
#[test]
fn cr_122_6_a_mauler_beside_a_beetle() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::animation_module());
    ready(&mut g, 1, catalog::blightbeetle());
    cast(&mut g, catalog::lightning_bolt(), &[face(1)]);
    script(&mut g, vec![yes(); 3]);
    let mauler = cast(&mut g, catalog::scab_clan_mauler(), &[]);
    drain_stack(&mut g);
    assert_eq!((pt(&g, mauler), tokens(&g, 0).len()), ((1, 1), 0), "{}", asked(&g));
}

/// CR 106.7 — a land "could produce" what a Chromatic Lantern gives it, and a Blood-Mooned Tropical Island only {R}.
#[test]
fn cr_106_7_a_vitalist_reads_the_lands() {
    let colors = |g: &GameState, v: CardId| {
        Color::ALL
            .into_iter()
            .filter(|&c| {
                let mut g = g.clone();
                script(&mut g, [DecisionAnswer::Color(c)]);
                try_ability(&mut g, v, 0, &[]) && g.players[0].mana_pool.amount(c) > 0
            })
            .count()
    };
    let mut g = pod(2);
    let v = ready(&mut g, 0, catalog::naga_vitalist());
    ready(&mut g, 0, catalog::tropical_island());
    assert_eq!(colors(&g, v), 2);
    let mut moon = g.clone();
    ready(&mut moon, 1, catalog::blood_moon());
    assert_eq!(colors(&moon, v), 1);
    ready(&mut g, 0, catalog::chromatic_lantern());
    assert_eq!(colors(&g, v), 5);
}

// ── Triggers that nothing should hear ───────────────────────────────────────

/// CR 700.4, 614.6 — under a Rest in Peace nothing dies: Massacre Girl's first wave is the only one.
#[test]
fn cr_700_4_a_massacre_in_peace() {
    for peace in [false, true] {
        let mut g = pod(2);
        if peace {
            ready(&mut g, 1, catalog::rest_in_peace());
        }
        ready(&mut g, 1, catalog::llanowar_elves());
        let bear = ready(&mut g, 1, catalog::grizzly_bears());
        enters(&mut g, 0, catalog::massacre_girl());
        assert_eq!(on_board(&g, bear), peace);
    }
}

/// Torpor Orb: an entry causes no ability to trigger, a Rite of Harmony's or a First Day of Class's either.
#[test]
fn an_orb_over_the_first_day() {
    for orb in [false, true] {
        let mut g = pod(2);
        if orb {
            ready(&mut g, 1, catalog::torpor_orb());
        }
        cast(&mut g, catalog::rite_of_harmony(), &[]);
        cast(&mut g, catalog::first_day_of_class(), &[]);
        let was = cards(&g, 0);
        let bear = cast(&mut g, catalog::grizzly_bears(), &[]);
        drain_stack(&mut g);
        let heard = usize::from(!orb);
        assert_eq!((cards(&g, 0) - was, count(&g, bear, PLUS) as usize), (heard, heard));
    }
}

/// A teammate's Elesh Norn, Mother of Machines is no opponent's.
#[test]
fn cr_102_3_a_friends_norn() {
    for (seat, drawn) in [(1, 1), (2, 0)] {
        let mut g = sides();
        ready(&mut g, seat, catalog::elesh_norn_mother_of_machines());
        let was = cards(&g, 0);
        cast(&mut g, catalog::elvish_visionary(), &[]);
        drain_stack(&mut g);
        assert_eq!(cards(&g, 0) - was, drawn, "seat {seat}'s");
    }
}

/// CR 702.35a — what a Breathstealer's Crypt has you discard is discarded: madness, and the drawer is asked.
#[test]
fn cr_702_35a_mad_in_the_crypt() {
    let mut g = pod(2);
    ready(&mut g, 1, catalog::breathstealers_crypt());
    let bear = on_top(&mut g, 0, catalog::grizzly_bears());
    let was = life(&g, 0);
    script(&mut g, [DecisionAnswer::Bool(false)]);
    draws(&mut g, 0, 1);
    assert!(in_graveyard(&g, 0, bear) && life(&g, 0) == was, "{}", asked(&g));
    assert_eq!(g.players[0].cards_discarded_this_turn, 1);
}

// ── Costs ───────────────────────────────────────────────────────────────────

/// CR 702.6d — a Puresteel Paladin's "equip {0}" is its own ability: a Demonmail Hauberk eats nobody, a Nightmare Lash takes no life.
#[test]
fn cr_702_6d_a_paladins_equip() {
    for def in [catalog::demonmail_hauberk as Card, catalog::nightmare_lash] {
        let mut g = pod(2);
        let paladin = ready(&mut g, 0, catalog::puresteel_paladin());
        let (gear, bear) = (ready(&mut g, 0, def()), ready(&mut g, 0, catalog::grizzly_bears()));
        for _ in 0..2 {
            ready(&mut g, 0, catalog::sol_ring());
        }
        let was = life(&g, 0);
        g.priority.player_with_priority = 0;
        g.perform_action(GameAction::Equip { equipment: gear, target: bear }).unwrap();
        drain_stack(&mut g);
        assert!(on_board(&g, paladin) && life(&g, 0) == was);
        assert_eq!(g.battlefield_find(gear).unwrap().attached_to, Some(bear), "{}", def().name);
    }
}

/// CR 508.1f — an attacker is tapped before its tax is paid: Llanowar Elves don't pay a Ghostly Prison for themselves.
#[test]
fn cr_508_1f_an_elf_at_the_prison() {
    for forests in [1, 2] {
        let mut g = pod(2);
        ready(&mut g, 1, catalog::ghostly_prison());
        for _ in 0..forests {
            ready(&mut g, 0, catalog::forest());
        }
        let elf = ready(&mut g, 0, catalog::llanowar_elves());
        assert_eq!(attack(&mut g, elf, 1), forests == 2);
    }
}

/// CR 601.2h — a creature taps once for one cost: a Selesnya Evangel's other creature doesn't make its {1}.
#[test]
fn cr_601_2h_an_evangel_and_an_elf() {
    for forest in [false, true] {
        let mut g = pod(2);
        let evangel = ready(&mut g, 0, catalog::selesnya_evangel());
        ready(&mut g, 0, catalog::llanowar_elves());
        if forest {
            ready(&mut g, 0, catalog::forest());
        }
        assert_eq!(try_ability(&mut g, evangel, 0, &[]), forest);
        assert_eq!(tokens(&g, 0).len(), usize::from(forest));
    }
}

/// CR 601.2h — the one creature a Village Rites can have isn't spent on its mana.
#[test]
fn cr_601_2h_a_pet_for_the_rites() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::blood_pet());
    assert!(!try_cast(&mut g, catalog::village_rites(), &[]));
    let mut g = pod(2);
    ready(&mut g, 0, catalog::blood_pet());
    ready(&mut g, 0, catalog::swamp());
    assert!(try_cast(&mut g, catalog::village_rites(), &[]));
    assert_eq!((cards(&g, 0), named(&g, "Blood Pet")), (2, 0));
}

/// CR 118.3 — Yasharn: a Final Payment can be paid by no life and no creature, and a Food isn't foraged.
#[test]
fn cr_118_3_yasharn_holds_the_line() {
    let mut g = pod(2);
    ready(&mut g, 1, catalog::yasharn_implacable_earth());
    let (bear, prey) = (ready(&mut g, 0, catalog::grizzly_bears()), ready(&mut g, 1, catalog::craw_wurm()));
    flood(&mut g, 0);
    assert!(!try_cast(&mut g, catalog::final_payment(), &[perm(prey)]));
    let camellia = ready(&mut g, 0, catalog::camellia_the_seedmiser());
    resolve(&mut g, &Effect::CreateToken { who: crabomination::effect::PlayerRef::You, count: crabomination::effect::Value::ONE, definition: std::sync::Arc::new(crabomination_base::tokens::food_token()) }, camellia, 0);
    let food = tokens(&g, 0)[0];
    for i in 0..2 {
        activate(&mut g, camellia, i, &[]);
    }
    assert!(on_board(&g, food) && on_board(&g, bear));
}

/// CR 119.4 — a Dismember at a Terror of the Peaks owes seven life in all: nobody at five pays it.
#[test]
fn cr_119_4_one_life_total() {
    for (total, ok) in [(5, false), (8, true)] {
        let mut g = pod(2);
        let terror = ready(&mut g, 1, catalog::terror_of_the_peaks());
        g.players[0].life = total;
        g.players[0].mana_pool.add_colorless(1);
        assert_eq!(try_cast(&mut g, catalog::dismember(), &[perm(terror)]), ok);
        assert_eq!(life(&g, 0), if ok { 1 } else { 5 });
    }
}

/// CR 118.3 — an Arc-Slogger with three cards below it has no ten to exile.
#[test]
fn cr_118_3_a_slogger_runs_dry() {
    let mut g = pod(2);
    g.players[0].library.truncate(3);
    let slogger = ready(&mut g, 0, catalog::arc_slogger());
    assert!(!activate(&mut g, slogger, 0, &[face(1)]));
    assert_eq!(g.players[0].library.len(), 3);
}

/// Jarad comes back for an Overgrown Tomb and a Swamp, whichever was played first.
#[test]
fn jarad_for_a_tomb_and_a_swamp() {
    for tomb_first in [true, false] {
        let mut g = pod(2);
        let jarad = bury(&mut g, 0, catalog::jarad_golgari_lich_lord());
        let lands: [Card; 2] = if tomb_first { [catalog::overgrown_tomb, catalog::swamp] } else { [catalog::swamp, catalog::overgrown_tomb] };
        for def in lands {
            ready(&mut g, 0, def());
        }
        let ok = (0..3).any(|i| try_ability(&mut g, jarad, i, &[]));
        assert!(ok && in_hand(&g, 0, jarad), "{tomb_first}");
    }
}

/// CR 608.2h — a Sword of the Ages counts a Goblin as big as the King made it.
#[test]
fn cr_608_2h_a_sword_for_the_king() {
    let mut g = pod(2);
    let sword = ready(&mut g, 0, catalog::sword_of_the_ages());
    ready(&mut g, 0, catalog::goblin_king());
    ready(&mut g, 0, catalog::goblin_king());
    let was = life(&g, 1);
    assert!(activate(&mut g, sword, 0, &[face(1)]));
    assert_eq!(was - life(&g, 1), 6, "two Kings, 3/3 each");
}

/// CR 119.8 — a ward of life, and a "you may pay 1 life", are nothing a Platinum Emperion's controller can pay.
#[test]
fn cr_119_8_an_emperion_pays_no_life() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::platinum_emperion());
    let amalia = ready(&mut g, 1, catalog::amalia_benavides_aguirre());
    script(&mut g, vec![yes(); 4]);
    cast(&mut g, catalog::murder(), &[perm(amalia)]);
    assert!(on_board(&g, amalia));
    let bandit = ready(&mut g, 0, catalog::zhentarim_bandit());
    script(&mut g, vec![yes(); 4]);
    assert!(attack(&mut g, bandit, 1));
    drain_stack(&mut g);
    assert_eq!(tokens(&g, 0).len(), 0);
}

/// CR 701.59 — evidence collected for a ward leaves the graveyard: Tormod, the Desecrator hears it.
#[test]
fn cr_701_59_evidence_for_a_ferox() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::tormod_the_desecrator());
    for _ in 0..2 {
        bury(&mut g, 0, catalog::grizzly_bears());
    }
    let ferox = ready(&mut g, 1, catalog::axebane_ferox());
    script(&mut g, vec![yes(); 4]);
    cast(&mut g, catalog::murder(), &[perm(ferox)]);
    drain_stack(&mut g);
    assert!(!on_board(&g, ferox));
    assert_eq!(tokens(&g, 0).len(), 1, "{}", asked(&g));
}

/// Sigarda, Host of Herons: nobody is made, nor allowed, to sacrifice for a Shivan Wumpus.
#[test]
fn a_wumpus_and_a_host() {
    for host in [false, true] {
        let mut g = pod(2);
        for _ in 0..8 {
            ready(&mut g, 1, catalog::forest());
        }
        if host {
            ready(&mut g, 1, catalog::sigarda_host_of_herons());
        }
        script(&mut g, [DecisionAnswer::Bool(false), yes()]);
        let wumpus = enters(&mut g, 0, catalog::shivan_wumpus());
        assert!(!host || on_board(&g, wumpus), "{}", asked(&g));
    }
}

/// CR 118.3 — an Assault Suit's bearer can't be sacrificed for a Skyfisher Spider's "if you do".
#[test]
fn cr_118_3_a_suit_for_a_spider() {
    let mut g = pod(2);
    let (bear, suit) = (ready(&mut g, 0, catalog::grizzly_bears()), ready(&mut g, 0, catalog::assault_suit()));
    assert!(equip(&mut g, suit, bear));
    let ring = ready(&mut g, 1, catalog::sol_ring());
    script(&mut g, [yes(), DecisionAnswer::Target(perm(ring))]);
    enters(&mut g, 0, catalog::skyfisher_spider());
    drain_stack(&mut g);
    assert!(on_board(&g, bear) && on_board(&g, ring), "{}", asked(&g));
}

/// CR 601.2h — cards exiled for a delve are not the three an Underworld Breach wants.
#[test]
fn cr_601_2h_a_cruise_through_the_breach() {
    for (dead, ok) in [(7, false), (10, true)] {
        let mut g = pod(2);
        ready(&mut g, 0, catalog::underworld_breach());
        let cruise = bury(&mut g, 0, catalog::treasure_cruise());
        let fuel: Vec<_> = (0..dead).map(|_| bury(&mut g, 0, catalog::forest())).collect();
        g.players[0].mana_pool.add(Color::Blue, 1);
        g.priority.player_with_priority = 0;
        let act = GameAction::CastSpellDelve {
            card_id: cruise,
            target: None,
            additional_targets: vec![],
            mode: None,
            x_value: None,
            delve_cards: fuel[..7].to_vec(),
        };
        assert_eq!(g.perform_action(act).is_ok(), ok, "{dead}");
    }
}

/// CR 601.2f — a madness {X} is what is left after a Sphere of Resistance.
#[test]
fn cr_601_2f_mad_under_a_sphere() {
    let mut g = pod(2);
    ready(&mut g, 1, catalog::sphere_of_resistance());
    for _ in 0..6 {
        ready(&mut g, 0, catalog::swamp());
    }
    let floor = hand(&mut g, 0, catalog::from_under_the_floorboards());
    resolve(&mut g, &Effect::Discard { who: Selector::You, amount: crabomination::effect::Value::ONE, random: true }, CardId(0), 0);
    drain_stack(&mut g);
    assert!(!on_board(&g, floor));
    assert_eq!(tokens(&g, 0).len(), 3);
}

/// CR 702.24a — each age counter's Survivor is a choice of its own.
#[test]
fn cr_702_24a_a_survivor_each() {
    let mut g = pod(3);
    let riders = ready(&mut g, 0, catalog::varchilds_war_riders());
    put(&mut g, riders, CounterType::Age, 1);
    g.active_player_idx = 2;
    g.step = TurnStep::End;
    g.priority.player_with_priority = 2;
    person(&mut g, 0, &[yes(), DecisionAnswer::Amount(0), DecisionAnswer::Amount(1)], |g| {
        while !(g.active_player_idx == 0 && g.step == TurnStep::Upkeep) {
            g.perform_action(GameAction::PassPriority).unwrap();
        }
    });
    assert_eq!((tokens(&g, 1).len(), tokens(&g, 2).len()), (1, 1));
}

/// CR 608.2 — an echo waived by a Thick-Skinned Goblin that died in response is owed after all.
#[test]
fn cr_608_2_an_echo_after_the_goblin() {
    let mut g = pod(2);
    let goblin = ready(&mut g, 0, catalog::thick_skinned_goblin());
    let imp = enters(&mut g, 0, catalog::mogg_war_marshal());
    g.active_player_idx = 1;
    g.step = TurnStep::End;
    while !(g.active_player_idx == 0 && g.step == TurnStep::Upkeep) {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    assert!(g.stack.iter().any(|s| matches!(s, StackItem::Trigger { .. })));
    cast_by(&mut g, 1, catalog::murder(), &[perm(goblin)]);
    drain_stack(&mut g);
    assert!(!on_board(&g, goblin) && !on_board(&g, imp), "{{1}}{{R}} nobody has");
}

/// Herald of Leshrac takes "a land you don't control": a teammate's will do.
#[test]
fn a_herald_robs_a_friend() {
    let mut g = sides();
    let herald = ready(&mut g, 0, catalog::herald_of_leshrac());
    let land = ready(&mut g, 1, catalog::forest());
    script(&mut g, vec![yes(), pick(&[land])]);
    g.active_player_idx = 3;
    g.step = TurnStep::End;
    while !(g.active_player_idx == 0 && g.step == TurnStep::PreCombatMain) {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    assert!(on_board(&g, herald), "{}", asked(&g));
    assert_eq!(g.battlefield_find(land).unwrap().controller, 0);
}

/// CR 510.1c — a 4/4 blocked by two splits its damage as its controller says, in no order.
#[test]
fn cr_510_1c_two_and_two() {
    let mut g = pod(2);
    let angel = ready(&mut g, 0, catalog::hill_giant());
    plus(&mut g, angel, 1);
    let wall = [ready(&mut g, 1, catalog::hill_giant()), ready(&mut g, 1, catalog::hill_giant())];
    assert!(attack(&mut g, angel, 1) && block(&mut g, &[(wall[0], angel), (wall[1], angel)]));
    script(&mut g, [DecisionAnswer::CombatDamageAssignment(vec![(wall[0], 2), (wall[1], 2)]), DecisionAnswer::CombatDamageAssignment(vec![(wall[0], 2), (wall[1], 2)])]);
    combat(&mut g);
    assert_eq!(wall.map(|w| g.battlefield_find(w).map_or(0, |c| c.damage)), [2, 2], "{}", asked(&g));
}

/// CR 508.1d — "all creatures attack if able" past a Silent Arbiter asks for one, and a Master of Cruelties goes alone.
#[test]
fn cr_508_1d_one_is_enough() {
    let mut g = pod(3);
    ready(&mut g, 1, catalog::silent_arbiter());
    let gideon = walker(&mut g, 1, catalog::gideon_jura(), 6);
    let bears = [ready(&mut g, 0, catalog::grizzly_bears()), ready(&mut g, 0, catalog::grizzly_bears())];
    g.active_player_idx = 1;
    g.priority.player_with_priority = 1;
    g.perform_action(GameAction::ActivateLoyaltyAbility { card_id: gideon, ability_index: 0, target: Some(face(0)), x_value: None }).unwrap();
    drain_stack(&mut g);
    until(&mut g, 0, TurnStep::PreCombatMain);
    let at = crabomination::game::types::AttackTarget::Planeswalker(gideon);
    assert!(swing_at(&mut g.clone(), bears[0], at));
    let mut g = pod(3);
    let (master, bear) = (ready(&mut g, 1, catalog::master_of_cruelties()), ready(&mut g, 1, catalog::grizzly_bears()));
    cast(&mut g, catalog::disrupt_decorum(), &[]);
    until(&mut g, 1, TurnStep::PreCombatMain);
    assert!(attack(&mut g.clone(), master, 2) && attack(&mut g.clone(), bear, 2));
    assert!(!attack_all(&mut g, &[(master, 2), (bear, 2)]));
}

/// Scroll of Fate manifests the card its player names.
#[test]
fn a_scroll_for_the_wurm() {
    let mut g = pod(2);
    let scroll = ready(&mut g, 0, catalog::scroll_of_fate());
    let (bolt, wurm) = (hand(&mut g, 0, catalog::lightning_bolt()), hand(&mut g, 0, catalog::craw_wurm()));
    person(&mut g, 0, &[pick(&[wurm])], |g| {
        g.perform_action(GameAction::ActivateAbility { card_id: scroll, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None })
            .unwrap();
    });
    assert!(on_board(&g, wurm) && in_hand(&g, 0, bolt));
}

/// CR 701.3b — an Inventory Management moves nothing onto what protection keeps it off.
#[test]
fn cr_701_3b_no_strength_for_a_knight() {
    let mut g = pod(2);
    let (elf, knight) = (ready(&mut g, 0, catalog::llanowar_elves()), ready(&mut g, 0, catalog::white_knight()));
    let aura = cast(&mut g, catalog::unholy_strength(), &[perm(elf)]);
    plus(&mut g, knight, 3);
    cast(&mut g, catalog::inventory_management(), &[]);
    settle(&mut g);
    assert!(on_board(&g, aura));
}

/// CR 707.10 — a copy of a Swallow Whole rewards the same creature.
#[test]
fn cr_707_10_swallowed_twice() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let prey: Vec<_> = (0..2)
        .map(|_| {
            let id = ready(&mut g, 1, catalog::craw_wurm());
            g.battlefield_find_mut(id).unwrap().tapped = true;
            id
        })
        .collect();
    let spell = announce(&mut g, 0, catalog::swallow_whole(), &[perm(prey[0])]);
    script(&mut g, [DecisionAnswer::Target(perm(prey[1]))]);
    cast(&mut g, catalog::twincast(), &[perm(spell)]);
    drain_stack(&mut g);
    assert_eq!(count(&g, bear, PLUS), 2, "{}", asked(&g));
}

/// Terry Pin, Turboturtle: a reconfigure's "only as a sorcery" is ignored.
#[test]
fn blades_out_of_turn() {
    let mut g = pod(2);
    let (blades, bear) = (ready(&mut g, 0, catalog::lizard_blades()), ready(&mut g, 0, catalog::grizzly_bears()));
    g.active_player_idx = 1;
    flood(&mut g, 0);
    g.priority.player_with_priority = 0;
    let act = GameAction::Reconfigure { equipment: blades, target: Some(bear) };
    assert!(g.clone().perform_action(act.clone()).is_err());
    ready(&mut g, 0, catalog::terry_pin_turboturtle());
    assert!(g.perform_action(act).is_ok());
}

/// CR 700.2a — a flashback that names no mode asks for one instead of taking the first.
#[test]
fn cr_700_2a_a_flashback_asks_its_mode() {
    let mut g = pod(2);
    let ring = ready(&mut g, 1, catalog::sol_ring());
    let spell = g.add_card_to_graveyard(0, catalog::wreck_and_rebuild());
    for _ in 0..6 {
        g.add_card_to_library(0, catalog::grizzly_bears());
    }
    flood(&mut g, 0);
    let cast = GameAction::CastFlashback { card_id: spell, target: None, additional_targets: vec![], mode: None, x_value: None };
    person(&mut g, 0, &[DecisionAnswer::Mode(1), DecisionAnswer::Bool(false)], |g| {
        g.perform_action(cast).unwrap();
    });
    assert!(on_board(&g, ring));
    assert_eq!(g.players[0].graveyard.len(), 5);
}

/// CR 310.12b — a person is asked whether to cast a defeated Siege's back face, then whom it aims at.
#[test]
fn cr_310_12b_a_defeated_siege_asks_its_controller() {
    for take in [false, true] {
        let mut g = crabomination::game::two_player_game();
        g.step = TurnStep::PreCombatMain;
        for _ in 0..2 {
            ready(&mut g, 1, catalog::sol_ring());
        }
        let inv = g.add_card_to_battlefield(0, catalog::invasion_of_alara());
        announce(&mut g, 0, catalog::lightning_bolt(), &[face(1)]);
        g.battlefield_find_mut(inv).unwrap().remove_counters(CounterType::Defense, 7);
        g.players[0].manual_mana = true;
        g.players[0].wants_ui = true;
        while g.pending_decision.is_none() {
            g.perform_action(GameAction::PassPriority).unwrap();
        }
        let first = format!("{:?}", g.pending_decision.as_ref().unwrap().decision);
        assert!(first.starts_with("OptionalTrigger"), "{first}");
        g.perform_action(GameAction::SubmitDecision(DecisionAnswer::Bool(take))).unwrap();
        let next = g.pending_decision.as_ref().map(|p| format!("{:?}", p.decision)).unwrap_or_default();
        assert_eq!(next.starts_with("ChooseTarget"), take, "{next}");
        assert_eq!(g.exile.iter().any(|c| c.id == inv), !take, "{next}");
    }
}

/// Trade Secrets draws "up to four": a person says how many.
#[test]
fn trade_secrets_up_to_four() {
    let mut g = pod(2);
    let before = g.players[0].hand.len();
    let spell = hand(&mut g, 0, catalog::trade_secrets());
    flood(&mut g, 0);
    let cast = GameAction::CastSpell { card_id: spell, target: Some(face(1)), additional_targets: vec![], mode: None, x_value: None };
    person(&mut g, 0, &[DecisionAnswer::Amount(1)], |g| {
        g.perform_action(cast).unwrap();
    });
    assert_eq!(g.players[0].hand.len(), before + 1);
}
