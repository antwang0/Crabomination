//! `decks::cmdr_dec23_f` — lands whose mana changes type, Back from the Brink, Taunt, Taste of Paradise.

use crabomination::card::{CardDefinition, Keyword, SelectionRequirement as R};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::effect::{Effect, Selector, Value};
use crabomination::game::effects::EffectContext;
use crabomination::game::types::{GameAction, Target, TurnStep};
use crabomination::game::{drain_stack, GameState};
use crabomination::mana::Color;

use super::cmdr_kit::*;

/// WUBRG then colorless.
fn pool(g: &GameState, seat: usize) -> [u32; 6] {
    let p = &g.players[seat].mana_pool;
    [
        p.amount(Color::White),
        p.amount(Color::Blue),
        p.amount(Color::Black),
        p.amount(Color::Red),
        p.amount(Color::Green),
        p.colorless_amount(),
    ]
}

fn tap_for_mana(g: &mut GameState, id: crabomination::card::CardId, index: usize) {
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::ActivateAbility {
        card_id: id,
        ability_index: index,
        target: None,
        additional_targets: vec![],
        x_value: None,
        mode: None,
    })
    .unwrap();
}

/// CR 614 — "instead of any other type" keeps the amount (Infernal Darkness's and Ritual of Subdual's rulings); only
/// "any other type and amount" (Contamination) makes it one. A land sacrificed for its mana was tapped for it too.
#[test]
fn cr_614_a_land_tapped_for_another_type_makes_as_much() {
    type Card = fn() -> CardDefinition;
    let rows: [(Card, Card, usize, [u32; 6]); 10] = [
        (catalog::infernal_darkness, catalog::ancient_tomb, 0, [0, 0, 2, 0, 0, 0]),
        (catalog::infernal_darkness, catalog::crystal_vein, 1, [0, 0, 2, 0, 0, 0]),
        (catalog::contamination, catalog::ancient_tomb, 0, [0, 0, 1, 0, 0, 0]),
        (catalog::ritual_of_subdual, catalog::forest, 0, [0, 0, 0, 0, 0, 1]),
        (catalog::ritual_of_subdual, catalog::boros_garrison, 0, [0, 0, 0, 0, 0, 2]),
        (catalog::naked_singularity, catalog::island, 0, [0, 0, 0, 0, 1, 0]),
        (catalog::naked_singularity, catalog::mountain, 0, [0, 1, 0, 0, 0, 0]),
        (catalog::naked_singularity, catalog::ancient_tomb, 0, [0, 0, 0, 0, 0, 2]),
        (catalog::reality_twist, catalog::plains, 0, [0, 0, 0, 1, 0, 0]),
        // Reality Twist leaves Islands alone.
        (catalog::reality_twist, catalog::island, 0, [0, 1, 0, 0, 0, 0]),
    ];
    for (warp, land, index, want) in rows {
        let mut g = pod(3);
        ready(&mut g, 1, warp());
        let id = ready(&mut g, 0, land());
        tap_for_mana(&mut g, id, index);
        assert_eq!(pool(&g, 0), want, "{} under {}", land().name, warp().name);
    }
}

/// Nor does it touch a mana rock's mana.
#[test]
fn cr_614_only_land_mana_changes_type() {
    let mut g = pod(3);
    ready(&mut g, 0, catalog::ritual_of_subdual());
    let elf = ready(&mut g, 0, catalog::llanowar_elves());
    tap_for_mana(&mut g, elf, 0);
    assert_eq!(pool(&g, 0), [0, 0, 0, 0, 1, 0]);
}

/// Naked Singularity's ruling — a land of two types makes whichever color its player chooses.
#[test]
fn a_plains_swamp_makes_red_or_white_under_naked_singularity() {
    for (pick, want) in [(Color::Red, [0, 0, 0, 1, 0, 0]), (Color::White, [1, 0, 0, 0, 0, 0])] {
        let mut g = pod(3);
        ready(&mut g, 0, catalog::naked_singularity());
        let dual = ready(&mut g, 0, catalog::scrubland());
        script(&mut g, [DecisionAnswer::Color(pick)]);
        tap_for_mana(&mut g, dual, 0);
        assert_eq!(pool(&g, 0), want);
    }
}

/// CR 601.2g — the auto-payer reads what the lands make now, colour by colour.
#[test]
fn the_auto_payer_pays_with_the_changed_types() {
    let rows: [(fn() -> CardDefinition, bool); 3] =
        [(catalog::counterspell, true), (catalog::grizzly_bears, false), (catalog::raise_the_alarm, false)];
    for (def, ok) in rows {
        let mut g = pod(2);
        ready(&mut g, 1, catalog::naked_singularity());
        for _ in 0..2 {
            ready(&mut g, 0, catalog::mountain());
        }
        if ok {
            // Something to counter.
            let shock = hand(&mut g, 1, catalog::shock());
            g.players[1].mana_pool.add(Color::Red, 1);
            g.priority.player_with_priority = 1;
            g.perform_action(cast_at(shock, Target::Player(0))).unwrap();
            g.priority.player_with_priority = 0;
            let id = hand(&mut g, 0, def());
            g.perform_action(cast_at(id, perm(shock))).unwrap();
        } else {
            let id = hand(&mut g, 0, def());
            let cast = GameAction::CastSpell { card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None };
            assert!(g.perform_action(cast).is_err(), "{}", def().name);
        }
    }
}

fn cast_at(id: crabomination::card::CardId, target: Target) -> GameAction {
    GameAction::CastSpell { card_id: id, target: Some(target), additional_targets: vec![], mode: None, x_value: None }
}

/// Hall of Gemstone says "any other color": a Wastes still makes {C}.
#[test]
fn hall_of_gemstone_leaves_colorless_mana_alone() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::hall_of_gemstone());
    until(&mut g, 1, TurnStep::PreCombatMain);
    until(&mut g, 0, TurnStep::PreCombatMain);
    let named = g.players[0].lands_produce_color_this_turn.expect("named a color");
    let tomb = ready(&mut g, 0, catalog::ancient_tomb());
    tap_for_mana(&mut g, tomb, 0);
    assert_eq!(pool(&g, 0)[5], 2);
    let garrison = ready(&mut g, 0, catalog::boros_garrison());
    tap_for_mana(&mut g, garrison, 0);
    assert_eq!(g.players[0].mana_pool.amount(named), 2);
}

/// Back from the Brink: each creature card at its own mana cost, {X} being 0 (ruling 2011-09-22); the token is a
/// plain copy.
#[test]
fn back_from_the_brink_copies_a_card_for_its_mana_cost() {
    let mut g = pod(3);
    let angel = bury(&mut g, 0, catalog::serra_angel());
    assert!(!activate(&mut g, angel, 0, &[]), "nothing offers it yet");
    ready(&mut g, 0, catalog::back_from_the_brink());
    flood(&mut g, 0);
    let before = g.players[0].mana_pool.total();
    assert!(activate(&mut g, angel, 0, &[]));
    assert_eq!(before + 35 - g.players[0].mana_pool.total(), 5, "`activate` floods again");
    assert!(exiled(&g, angel));
    let [token] = tokens(&g, 0)[..] else { panic!("one token") };
    assert_eq!(pt(&g, token), (4, 4));
    assert!(has(&g, token, Keyword::Flying));
    let c = g.battlefield_find(token).unwrap();
    assert_eq!((c.definition.name, c.definition.cost.cmc()), ("Serra Angel", 5), "no Zombie, no missing cost");
    // Sorcery speed.
    let bears = bury(&mut g, 0, catalog::grizzly_bears());
    until(&mut g, 1, TurnStep::PreCombatMain);
    assert!(!activate(&mut g, bears, 0, &[]));
}

/// CR 508.1d — in a pod the taunted player's creatures attack the one who said it, on their next turn only.
#[test]
fn cr_508_1d_taunt_aims_the_whole_side_at_you() {
    let mut g = pod(3);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    cast(&mut g, catalog::taunt(), &[Target::Player(1)]);
    until(&mut g, 1, TurnStep::PreCombatMain);
    assert!(!attack(&mut g, bear, 2), "it could have attacked seat 0");
    assert!(!attack_all(&mut g, &[]));
    assert!(attack(&mut g, bear, 0));
    until(&mut g, 2, TurnStep::PreCombatMain);
    until(&mut g, 1, TurnStep::PreCombatMain);
    assert!(attack_all(&mut g, &[]), "that turn is over");
}

/// CR 601.2f — each {1}{G} paid on top is 3 more life, and it is no kicker (CR 702.33).
#[test]
fn taste_of_paradise_counts_what_was_paid_on_top() {
    for times in [0, 2] {
        let mut g = pod(2);
        let id = hand(&mut g, 0, catalog::taste_of_paradise());
        flood(&mut g, 0);
        g.priority.player_with_priority = 0;
        let before = (life(&g, 0), g.players[0].mana_pool.total());
        g.perform_action(GameAction::CastSpellSquad {
            card_id: id,
            times,
            target: None,
            additional_targets: vec![],
            mode: None,
            x_value: None,
        })
        .unwrap();
        assert_eq!(before.1 - g.players[0].mana_pool.total(), 4 + 2 * times);
        drain_stack(&mut g);
        assert_eq!(life(&g, 0) - before.0, 3 + 3 * times as i32);
    }
}

/// Vorinclex, Voice of Hunger: "whenever you tap a LAND for mana, add ONE mana of any type that land produced" — not
/// Mana Reflection.
#[test]
fn vorinclex_adds_one_mana_for_a_land_and_none_for_a_rock() {
    type Card = fn() -> CardDefinition;
    let rows: [(Card, [u32; 6]); 4] = [
        (catalog::forest, [0, 0, 0, 0, 2, 0]),
        (catalog::ancient_tomb, [0, 0, 0, 0, 0, 3]),
        (catalog::sol_ring, [0, 0, 0, 0, 0, 2]),
        (catalog::llanowar_elves, [0, 0, 0, 0, 1, 0]),
    ];
    for (source, want) in rows {
        let mut g = pod(3);
        ready(&mut g, 0, catalog::commander_text(&catalog::vorinclex_voice_of_hunger()).unwrap());
        let id = ready(&mut g, 0, source());
        tap_for_mana(&mut g, id, 0);
        assert_eq!(pool(&g, 0), want, "{}", source().name);
    }
}

/// ... and an opponent's land is held only by being tapped for mana.
#[test]
fn vorinclex_leaves_a_land_tapped_for_something_else() {
    let mut g = pod(3);
    ready(&mut g, 0, catalog::commander_text(&catalog::vorinclex_voice_of_hunger()).unwrap());
    let land = ready(&mut g, 1, catalog::forest());
    resolve(&mut g, &Effect::Tap { what: Selector::EachPermanent(R::Land) }, land, 0);
    assert!(tapped(&g, land) && !g.battlefield_find(land).unwrap().skip_next_untap);
}

/// CR 104.3 — Lich's Tomb waives the loss for 0 life, and no other.
#[test]
fn cr_104_3c_lichs_tomb_does_not_save_you_from_poison() {
    let mut g = pod(3);
    ready(&mut g, 0, catalog::lichs_tomb());
    g.players[0].life = 0;
    g.check_state_based_actions();
    assert!(g.players[0].is_alive());
    g.players[0].poison_counters = 10;
    g.check_state_based_actions();
    assert!(!g.players[0].is_alive());
}

/// CR 614.9 — "that would be dealt to you", not to your other permanents (Ancient Adamantoise's words).
#[test]
fn cr_614_9_an_archangel_takes_your_damage_not_your_creatures() {
    for (guard, creatures_too) in [
        (catalog::empyrial_archangel as fn() -> CardDefinition, false),
        (catalog::protector_of_the_crown, false),
        (catalog::palisade_giant, true),
    ] {
        let mut g = pod(3);
        let guard = ready(&mut g, 0, guard());
        let wall = ready(&mut g, 0, catalog::wall_of_stone());
        let hit = |g: &mut GameState, to: Target| {
            let what = match to {
                Target::Player(_) => Selector::You,
                _ => Selector::Target(0),
            };
            let mut ctx = EffectContext::for_ability(guard, 0, Some(to));
            ctx.source = Some(wall);
            g.resolve_effect(&Effect::DealDamage { to: what, amount: Value::ONE }, &ctx).unwrap();
        };
        hit(&mut g, Target::Player(0));
        let taken = g.battlefield_find(guard).unwrap().damage;
        assert_eq!((taken, life(&g, 0)), (1, 20));
        hit(&mut g, perm(wall));
        assert_eq!(g.battlefield_find(wall).unwrap().damage, u32::from(!creatures_too));
    }
}

/// CR 700.4 — Planar Void is a trigger: a creature dies, its own "when this dies" is heard, and then the card goes.
#[test]
fn cr_700_4_a_creature_dies_under_planar_void() {
    let mut g = pod(3);
    ready(&mut g, 1, catalog::planar_void());
    let pest = ready(&mut g, 0, catalog::doomed_traveler());
    destroy(&mut g, pest);
    assert_eq!(tokens(&g, 0).len(), 1, "it died");
    assert!(exiled(&g, pest));
    // Discarded, milled and countered cards go the same way; the Void itself stays.
    let card = hand(&mut g, 0, catalog::shock());
    resolve(&mut g, &Effect::Discard { who: Selector::You, amount: Value::ONE, random: false }, card, 0);
    assert!(exiled(&g, card));
    resolve(&mut g, &Effect::Mill { who: Selector::You, amount: Value::Const(3) }, card, 0);
    assert_eq!((cards(&g, 0), g.players[0].graveyard.len(), g.exile.len()), (0, 0, 5));
    let void = g.battlefield.iter().find(|c| c.definition.name == "Planar Void").unwrap().id;
    destroy(&mut g, void);
    assert!(in_graveyard(&g, 1, void));
}

/// Cards that shared another's encoding under different words: whom and what each may be aimed at (CR 115.1).
#[test]
fn cr_115_1_targets_are_the_printed_ones() {
    type Card = fn() -> CardDefinition;
    let mut g = pod(3);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let ring = ready(&mut g, 1, catalog::sol_ring());
    let walker = ready(&mut g, 1, catalog::gideon_jura());
    let (me, foe) = (Target::Player(0), Target::Player(1));
    let rows: [(Card, Target, bool); 9] = [
        (catalog::zealot_of_the_god_pharaoh, me, false),
        (catalog::zealot_of_the_god_pharaoh, foe.clone(), true),
        (catalog::vulshok_replica, perm(bear), false),
        (catalog::vulshok_replica, foe, true),
        (catalog::vulshok_replica, perm(walker), true),
        (catalog::catch_release, perm(ring), true),
        (catalog::catch_release, perm(bear), true),
        (catalog::final_payment, perm(bear), true),
        (catalog::final_payment, perm(walker), false),
    ];
    for (card, target, ok) in rows {
        let def = card();
        let label = format!("{} at {target:?}", def.name);
        let took = if def.is_creature() {
            let mut g = g.clone();
            let id = ready(&mut g, 0, def);
            activate(&mut g, id, 0, &[target])
        } else {
            legal(&g, def, &[target])
        };
        assert_eq!(took, ok, "{label}");
    }
}

/// CR 615.7 — Pilgrim of Virtue: "would deal damage", to anything; Decorated Griffin: combat damage alone.
#[test]
fn cr_615_7_shields_cover_what_they_print() {
    let mut g = pod(3);
    let source = ready(&mut g, 1, catalog::black_knight());
    let bear = ready(&mut g, 2, catalog::grizzly_bears());
    let pilgrim = ready(&mut g, 0, catalog::pilgrim_of_virtue());
    assert!(activate(&mut g, pilgrim, 0, &[]));
    let hit = |g: &mut GameState, to: Target| {
        let ctx = EffectContext::for_ability(source, 1, Some(to));
        g.resolve_effect(&Effect::DealDamage { to: Selector::Target(0), amount: Value::ONE }, &ctx).unwrap();
    };
    hit(&mut g, perm(bear));
    assert_eq!(g.battlefield_find(bear).unwrap().damage, 0, "somebody else's creature");
    hit(&mut g, perm(bear));
    assert_eq!(g.battlefield_find(bear).unwrap().damage, 1, "the next time only");
    let griffin = ready(&mut g, 0, catalog::decorated_griffin());
    assert!(activate(&mut g, griffin, 0, &[]));
    let ctx = EffectContext::for_ability(source, 1, None);
    let burn = Effect::DealDamage { to: Selector::Player(crabomination::effect::PlayerRef::Seat(0)), amount: Value::ONE };
    g.resolve_effect(&burn, &ctx).unwrap();
    assert_eq!(life(&g, 0), 19, "not combat damage");
}

/// CR 608.2b — Wall of Corpses, sacrificed for its cost, still kills what it was blocking, and nothing else.
#[test]
fn cr_608_2b_wall_of_corpses_takes_the_creature_it_blocked() {
    let mut g = pod(2);
    let wall = ready(&mut g, 0, catalog::wall_of_corpses());
    let (a, b) = (ready(&mut g, 1, catalog::hill_giant()), ready(&mut g, 1, catalog::hill_giant()));
    begin(&mut g, 1, TurnStep::DeclareAttackers);
    assert!(attack_all(&mut g, &[(a, 0), (b, 0)]));
    assert!(block(&mut g, &[(wall, a)]));
    assert!(!activate(&mut g, wall, 0, &[perm(b)]));
    assert!(activate(&mut g, wall, 0, &[perm(a)]));
    assert!(!on_board(&g, a) && on_board(&g, b));
}

/// Ether Well: a red creature may go to the bottom instead.
#[test]
fn ether_well_may_bury_a_red_creature() {
    for (def, asked, bottom) in [(catalog::hill_giant(), true, true), (catalog::hill_giant(), false, false), (catalog::grizzly_bears(), true, false)] {
        let mut g = pod(2);
        let id = ready(&mut g, 1, def);
        script(&mut g, [DecisionAnswer::Bool(asked)]);
        cast(&mut g, catalog::ether_well(), &[perm(id)]);
        let library = &g.players[1].library;
        assert_eq!(library.iter().position(|c| c.id == id), Some(if bottom { library.len() - 1 } else { 0 }));
    }
}

/// Triggers keyed to another card's event: "whenever you cast a spell" is not "when you cast this" (CR 603.2).
#[test]
fn cr_603_2_an_untapper_hears_your_spells() {
    for def in [catalog::pristine_angel(), catalog::leonin_battlemage()] {
        let mut g = pod(2);
        let name = def.name;
        let id = ready(&mut g, 0, def);
        g.battlefield_find_mut(id).unwrap().tapped = true;
        script(&mut g, [yes()]);
        cast(&mut g, catalog::sol_ring(), &[]);
        assert!(!tapped(&g, id), "{name}");
    }
}

/// Mongrel Pack: "when this creature dies during combat"; Sunhome Enforcer: combat damage to anything.
#[test]
fn a_combat_trigger_keeps_to_combat() {
    for (step, dogs) in [(TurnStep::PreCombatMain, 0), (TurnStep::DeclareBlockers, 4)] {
        let mut g = pod(2);
        let pack = ready(&mut g, 0, catalog::mongrel_pack());
        g.step = step;
        destroy(&mut g, pack);
        assert_eq!(tokens(&g, 0).len(), dogs, "{step:?}");
    }
    let mut g = pod(2);
    let enforcer = ready(&mut g, 0, catalog::sunhome_enforcer());
    let wall = ready(&mut g, 1, catalog::wall_of_stone());
    assert!(attack(&mut g, enforcer, 1));
    assert!(block(&mut g, &[(wall, enforcer)]));
    let before = life(&g, 0);
    until(&mut g, 0, TurnStep::PostCombatMain);
    assert_eq!(life(&g, 0) - before, 2, "blocked, it still dealt 2");
}

/// CR 104.2b — Lich's Mastery says "you can't lose", not "your opponents can't win": Platinum Angel stops both.
#[test]
fn cr_104_2b_lichs_mastery_does_not_stop_an_opponents_win() {
    for (def, wins) in [(catalog::lichs_mastery(), true), (catalog::platinum_angel(), false)] {
        let mut g = pod(3);
        let id = ready(&mut g, 0, def);
        g.players[0].life = 0;
        g.check_state_based_actions();
        assert!(g.players[0].is_alive());
        resolve(&mut g, &Effect::WinGame { who: crabomination::effect::PlayerRef::You }, id, 1);
        assert_eq!(g.is_game_over(), wins);
    }
}
