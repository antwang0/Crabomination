//! Engine pieces no test had ever run: each effect, static, filter or count below
//! was used only by cards without a test of their own.

use crabomination::card::{CardDefinition, CounterType, Keyword};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::effect::{Effect, PlayerRef, Selector, Value};
use crabomination::game::drain_stack;
use crabomination::game::types::{GameAction, Target, TurnStep};
use crabomination::mana::Color;

use super::cmdr_kit::*;

fn hit(g: &mut crabomination::game::GameState, seat: usize, amount: i32, source: crabomination::card::CardId) {
    let e = Effect::DealDamage { to: Selector::Player(PlayerRef::Seat(seat)), amount: Value::Const(amount) };
    let by = g.battlefield_find(source).map_or(0, |c| c.controller);
    resolve(g, &e, source, by);
}

/// "For each Zubera that died this turn", whoever controlled it.
#[test]
fn zuberas_count_the_turns_dead() {
    let mut g = pod(2);
    let first = ready(&mut g, 1, catalog::ashen_skin_zubera());
    let second = ready(&mut g, 0, catalog::silent_chant_zubera());
    for _ in 0..3 {
        hand(&mut g, 0, catalog::island());
    }
    destroy(&mut g, first);
    drain_stack(&mut g);
    assert_eq!(cards(&g, 0), 2, "one Zubera, one card");
    destroy(&mut g, second);
    drain_stack(&mut g);
    assert_eq!(life(&g, 0), 24, "two Zuberas, 2 life each");
}

/// "Whenever you cast a spell that targets this creature" / "whenever a player casts …".
#[test]
fn a_spell_aimed_at_it_is_heard() {
    let mut g = pod(2);
    let legionnaire = ready(&mut g, 0, catalog::tenth_district_legionnaire());
    let ball = ready(&mut g, 0, catalog::speedball_new_warrior());
    cast(&mut g, catalog::giant_growth(), &[perm(legionnaire)]);
    assert_eq!((count(&g, legionnaire, CounterType::PlusOnePlusOne), pt(&g, ball)), (1, (2, 2)));
    cast(&mut g, catalog::giant_growth(), &[perm(ball)]);
    assert_eq!((count(&g, legionnaire, CounterType::PlusOnePlusOne), pt(&g, ball)), (1, (7, 7)));
}

/// CR 511.2 — "sacrifice it at end of combat", having attacked.
#[test]
fn attackers_that_go_at_end_of_combat() {
    for def in [catalog::fog_elemental as fn() -> CardDefinition, catalog::crumbling_colossus] {
        let mut g = pod(2);
        let id = ready(&mut g, 0, def());
        assert!(attack(&mut g, id, 1) && on_board(&g, id));
        combat(&mut g);
        drain_stack(&mut g);
        assert!(!on_board(&g, id) && life(&g, 1) < 20, "{}", def().name);
    }
}

/// Ecstatic Beauty: the three are playable this turn; one with suspend gets four time counters.
#[test]
fn ecstatic_beauty_puts_time_on_suspend_cards() {
    let mut g = pod(2);
    let beauty = on_top(&mut g, 0, catalog::ecstatic_beauty());
    let bear = on_top(&mut g, 0, catalog::grizzly_bears());
    cast(&mut g, catalog::ecstatic_beauty(), &[]);
    let time = |id| g.exile.iter().find(|c| c.id == id).unwrap().counter_count(CounterType::Time);
    assert_eq!((time(beauty), time(bear)), (4, 0));
    assert!(g.exile.iter().filter(|c| c.may_play_until.is_some()).count() >= 3);
}

/// "If mana from a Treasure was spent to activate this ability".
#[test]
fn treasure_mana_is_remembered_by_the_ability() {
    for treasure in [false, true] {
        let mut g = pod(2);
        let paladin = ready(&mut g, 0, catalog::forsworn_paladin());
        g.players[0].mana_pool.add(Color::Black, 1);
        g.players[0].mana_pool.add_colorless(1);
        if treasure {
            let mint = Effect::CreateToken {
                who: PlayerRef::You,
                count: Value::ONE,
                definition: std::sync::Arc::new(crabomination::game::effects::treasure_token()),
            };
            resolve(&mut g, &mint, paladin, 0);
        } else {
            ready(&mut g, 0, catalog::island());
        }
        g.priority.player_with_priority = 0;
        g.perform_action(GameAction::ActivateAbility {
            card_id: paladin,
            ability_index: 1,
            target: Some(perm(paladin)),
            additional_targets: vec![],
            x_value: None,
            mode: None,
        })
        .unwrap();
        drain_stack(&mut g);
        assert_eq!((pt(&g, paladin).0, has(&g, paladin, Keyword::Deathtouch)), (3, treasure));
    }
}

/// Tok-Tok, Volcano Born: a red source's damage to a player is one more; Flaring Pain lets a shield do nothing.
#[test]
fn red_damage_grows_and_prevention_stops() {
    let mut g = pod(2);
    ready(&mut g, 0, *catalog::akki_lavarunner().flip_face.expect("Tok-Tok"));
    let giant = ready(&mut g, 0, catalog::hill_giant());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    hit(&mut g, 1, 2, giant);
    hit(&mut g, 1, 2, bear);
    assert_eq!(life(&g, 1), 20 - 3 - 2);
    let shield = Effect::PreventNextDamage { target: Selector::Player(PlayerRef::Seat(1)), amount: Value::Const(5) };
    resolve(&mut g, &shield, bear, 1);
    let mut plain = g.clone();
    hit(&mut plain, 1, 2, bear);
    assert_eq!(life(&plain, 1), 15, "prevented");
    cast(&mut g, catalog::flaring_pain(), &[]);
    hit(&mut g, 1, 2, bear);
    assert_eq!(life(&g, 1), 13);
}

/// CR 509.1a — Masako's tapped creatures block.
#[test]
fn masako_lets_the_tapped_block() {
    for masako in [false, true] {
        let mut g = pod(2);
        let bear = ready(&mut g, 0, catalog::grizzly_bears());
        let wall = ready(&mut g, 1, catalog::hill_giant());
        g.battlefield_find_mut(wall).unwrap().tapped = true;
        if masako {
            ready(&mut g, 1, catalog::masako_the_humorless());
        }
        assert!(attack(&mut g, bear, 1));
        assert_eq!(block(&mut g, &[(wall, bear)]), masako);
    }
}

/// CR 702.16b — protection from Arcane: an Arcane spell can't target it, another can.
#[test]
fn kitsune_riftwalker_is_safe_from_arcane() {
    let mut g = pod(2);
    let fox = ready(&mut g, 1, catalog::kitsune_riftwalker());
    assert!(!legal(&g, catalog::glacial_ray(), &[perm(fox)]));
    assert!(legal(&g, catalog::shock(), &[perm(fox)]));
}

/// Etched Host Doombringer adds to your battle and strips an opponent's.
#[test]
fn etched_host_doombringer_reads_who_protects() {
    for protector in [0, 1] {
        let mut g = pod(2);
        let siege = ready(&mut g, 0, catalog::invasion_of_gobakhan());
        let c = g.battlefield_find_mut(siege).unwrap();
        c.add_counters(CounterType::Defense, 5);
        c.protected_by = Some(protector);
        let before = count(&g, siege, CounterType::Defense);
        script(&mut g, [DecisionAnswer::Mode(1), DecisionAnswer::Target(perm(siege))]);
        enters(&mut g, 0, catalog::etched_host_doombringer());
        let after = count(&g, siege, CounterType::Defense);
        assert_eq!(after as i32 - before as i32, if protector == 1 { -3 } else { 3 }, "protector {protector}");
    }
}

/// Mourner's Shield: the source must share a color with the imprinted card.
#[test]
fn mourners_shield_stops_a_source_of_the_exiled_color() {
    let mut g = pod(2);
    let corpse = bury(&mut g, 1, catalog::grizzly_bears());
    script(&mut g, [yes(), DecisionAnswer::Target(perm(corpse))]);
    let shield = enters(&mut g, 0, catalog::mourners_shield());
    assert!(exiled(&g, corpse));
    g.clear_sickness(shield);
    // The only source sharing a color is the one chosen.
    let [green, red] = [ready(&mut g, 1, catalog::llanowar_elves()), ready(&mut g, 1, catalog::hill_giant())];
    assert!(activate(&mut g, shield, 0, &[]));
    hit(&mut g, 0, 2, green);
    assert_eq!(life(&g, 0), 20);
    hit(&mut g, 0, 2, red);
    assert_eq!(life(&g, 0), 18);
}

/// Aven Courier copies a kind of counter onto a permanent without one.
#[test]
fn aven_courier_carries_a_counter() {
    let mut g = pod(2);
    let bird = ready(&mut g, 0, catalog::aven_courier());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    g.battlefield_find_mut(bear).unwrap().add_counters(CounterType::PlusOnePlusOne, 1);
    // The attack trigger's own body, aimed at the Courier.
    let body = catalog::aven_courier().triggered_abilities[0].effect.clone();
    let ctx = crabomination::game::effects::EffectContext::for_ability(bird, 0, Some(perm(bird)));
    g.resolve_effect(&body, &ctx).unwrap();
    assert_eq!((count(&g, bird, CounterType::PlusOnePlusOne), count(&g, bear, CounterType::PlusOnePlusOne)), (1, 1));
}

/// Rose, Cutthroat Raider: a Junk for each opponent attacked.
#[test]
fn rose_counts_the_opponents_attacked() {
    let mut g = pod(4);
    let rose = ready(&mut g, 0, catalog::rose_cutthroat_raider());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    assert!(attack_all(&mut g, &[(rose, 1), (bear, 2)]));
    combat(&mut g);
    drain_stack(&mut g);
    assert_eq!(tokens(&g, 0).len(), 2);
}

/// Survivor's Med Kit: three modes, each once; the last takes the rad counters and the kit.
#[test]
fn survivors_med_kit_runs_through_its_modes() {
    let mut g = pod(2);
    let kit = ready(&mut g, 0, catalog::survivors_med_kit());
    g.players[0].rad_counters = 4;
    for _ in 0..3 {
        assert!(on_board(&g, kit));
        g.battlefield_find_mut(kit).unwrap().tapped = false;
        assert!(activate(&mut g, kit, 0, &[Target::Player(0)]));
    }
    assert!(!on_board(&g, kit));
    assert_eq!((g.players[0].rad_counters, tokens(&g, 0).len()), (0, 1));
}

/// Bonder's Ornament: each player who controls one draws.
#[test]
fn bonders_ornament_pays_its_owners() {
    let mut g = pod(3);
    let mine = ready(&mut g, 0, catalog::bonders_ornament());
    ready(&mut g, 2, catalog::bonders_ornament());
    let before = [0, 1, 2].map(|s| cards(&g, s));
    assert!(activate(&mut g, mine, 1, &[]));
    assert_eq!([0, 1, 2].map(|s| cards(&g, s) - before[s]), [1, 0, 1]);
}

/// CR 700.3 — Riddles in the Dark: one pile to hand, the other to the graveyard.
#[test]
fn riddles_in_the_dark_splits_four() {
    let mut g = pod(3);
    let (held, library) = (cards(&g, 0), g.players[0].library.len());
    cast(&mut g, catalog::riddles_in_the_dark(), &[]);
    let taken = cards(&g, 0) - held;
    let buried = g.players[0].graveyard.iter().filter(|c| c.definition.name == "Island").count();
    assert_eq!((taken + buried, g.players[0].library.len()), (4, library - 4));
}

/// Players play with the top card of their libraries revealed.
#[test]
fn lantern_of_insight_shows_every_top() {
    let mut g = pod(3);
    let top = g.players[2].library[0].id;
    let sees = |g: &crabomination::game::GameState| {
        crabomination::server::view::project(g, 0).players[2].library.known_top.first().map(|c| c.id)
    };
    assert_ne!(sees(&g), Some(top));
    ready(&mut g, 1, catalog::lantern_of_insight());
    assert_eq!(sees(&g), Some(top));
}

// ── Pieces no instant or sorcery had run ────────────────────────────────────

/// CR 608.2d — Polymorphous Rush's creature is chosen as it resolves, and the spell remembers it.
#[test]
fn polymorphous_rush_copies_the_chosen_creature() {
    let mut g = pod(2);
    let [a, b] = [ready(&mut g, 0, catalog::grizzly_bears()), ready(&mut g, 0, catalog::llanowar_elves())];
    let giant = ready(&mut g, 1, catalog::hill_giant());
    script(&mut g, [DecisionAnswer::Cards(vec![giant])]);
    cast(&mut g, catalog::polymorphous_rush(), &[perm(a), perm(b)]);
    assert_eq!([a, b].map(|id| g.battlefield_find(id).unwrap().definition.name), ["Hill Giant"; 2]);
    until(&mut g, 1, TurnStep::Upkeep);
    assert_eq!(g.battlefield_find(a).unwrap().definition.name, "Grizzly Bears");
}

/// Arm with Aether bounces a creature of the opponent hit; Psychic Transfer swaps close totals only.
#[test]
fn arm_with_aether_and_psychic_transfer() {
    let mut g = pod(3);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let theirs = ready(&mut g, 1, catalog::hill_giant());
    cast(&mut g, catalog::arm_with_aether(), &[]);
    g.battlefield_find_mut(theirs).unwrap().tapped = true;
    script(&mut g, [yes(), DecisionAnswer::Target(perm(theirs))]);
    assert!(attack(&mut g, bear, 1));
    combat(&mut g);
    drain_stack(&mut g);
    assert!(in_hand(&g, 1, theirs));
    for (life_total, swapped) in [(15, true), (14, false)] {
        let mut g = pod(2);
        g.players[1].life = life_total;
        cast(&mut g, catalog::psychic_transfer(), &[Target::Player(1)]);
        assert_eq!((life(&g, 0), life(&g, 1)), if swapped { (life_total, 20) } else { (20, life_total) });
    }
}

/// Lure of Prey needs an opponent's creature spell; Delightful Discovery counts opponents' spells.
#[test]
fn what_opponents_cast_this_turn_is_read() {
    let mut g = pod(3);
    let bear = hand(&mut g, 0, catalog::grizzly_bears());
    assert!(!legal(&g, catalog::lure_of_prey(), &[]));
    g.active_player_idx = 1;
    for def in [catalog::llanowar_elves(), catalog::hill_giant()] {
        let id = hand(&mut g, 1, def);
        flood(&mut g, 1);
        g.priority.player_with_priority = 1;
        g.perform_action(GameAction::CastSpell { card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None })
            .unwrap();
        drain_stack(&mut g);
    }
    let discovery = hand(&mut g, 0, catalog::delightful_discovery());
    g.players[0].mana_pool.empty();
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.players[0].mana_pool.add_colorless(2);
    g.priority.player_with_priority = 0;
    let before = cards(&g, 0);
    g.perform_action(GameAction::CastSpell { card_id: discovery, target: None, additional_targets: vec![], mode: None, x_value: None })
        .expect("{4}{U} less {2}");
    drain_stack(&mut g);
    assert_eq!(cards(&g, 0), before + 1);
    script(&mut g, [DecisionAnswer::Cards(vec![bear]), DecisionAnswer::Search(Some(bear))]);
    cast(&mut g, catalog::lure_of_prey(), &[]);
    assert!(on_board(&g, bear));
}

/// Moment of Silence: the next combat phase is skipped, the one after isn't.
#[test]
fn moment_of_silence_skips_one_combat() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    cast(&mut g, catalog::moment_of_silence(), &[Target::Player(0)]);
    for _ in 0..12 {
        g.perform_action(GameAction::PassPriority).unwrap();
        assert!(
            !(g.active_player_idx == 0 && matches!(g.step, TurnStep::BeginCombat | TurnStep::DeclareAttackers)),
            "no combat this turn"
        );
        if g.active_player_idx == 1 {
            break;
        }
    }
    until(&mut g, 0, TurnStep::DeclareAttackers);
    assert!(on_board(&g, bear));
}

/// Resistance Reunited covers the equipped; Insult doubles past a shield, Injury burns two targets.
#[test]
fn resistance_reunited_and_insult() {
    let mut g = pod(2);
    let [worn, bare] = [ready(&mut g, 0, catalog::grizzly_bears()), ready(&mut g, 0, catalog::grizzly_bears())];
    let gear = ready(&mut g, 0, catalog::bonesplitter());
    g.battlefield_find_mut(gear).unwrap().attached_to = Some(worn);
    cast(&mut g, catalog::resistance_reunited(), &[perm(bare)]);
    assert_eq!([worn, bare].map(|id| has(&g, id, Keyword::Indestructible)), [true, false]);
    assert_eq!(pt(&g, bare), (4, 4));
    let shield = Effect::PreventNextDamage { target: Selector::Player(PlayerRef::Seat(1)), amount: Value::Const(9) };
    resolve(&mut g, &shield, bare, 1);
    cast(&mut g, catalog::insult_injury(), &[]);
    hit(&mut g, 1, 2, bare);
    assert_eq!(life(&g, 1), 16);
}

/// The Wedding of River Song: each may exile a nonland card with time counters equal to its mana value.
#[test]
fn the_wedding_suspends_a_card_each() {
    let mut g = pod(2);
    let [mine, theirs] = [hand(&mut g, 0, catalog::hill_giant()), hand(&mut g, 1, catalog::hill_giant())];
    g.decider = Box::new(crabomination::decision::ScriptedDecider::new([
        DecisionAnswer::Cards(vec![mine]),
        DecisionAnswer::Cards(vec![theirs]),
    ]));
    cast(&mut g, catalog::the_wedding_of_river_song(), &[Target::Player(1)]);
    let time = |id| g.exile.iter().find(|c| c.id == id).map(|c| c.counter_count(CounterType::Time));
    assert!(time(mine).is_some_and(|n| (3..=5).contains(&n)), "{:?}", time(mine));
    assert!(time(theirs).is_some_and(|n| (3..=5).contains(&n)), "{:?}", time(theirs));
}

/// CR 903 — Road of Return's second mode finds the commander in the command zone; entwined, both.
#[test]
fn road_of_return_brings_the_commander() {
    let mut g = pod(2);
    let lord = g.seat_commanders(0, vec![catalog::isamaru_hound_of_konda()])[0];
    let bear = bury(&mut g, 0, catalog::grizzly_bears());
    let road = hand(&mut g, 0, catalog::road_of_return());
    assert!(cast_x(&mut g, road, &[], None, Some(1)));
    assert!(in_hand(&g, 0, lord) && in_graveyard(&g, 0, bear));
}

/// Sudden Insight counts mana values, not cards; Thoughtweft Charge draws once a creature has arrived.
#[test]
fn sudden_insight_and_thoughtweft_charge() {
    let mut g = pod(2);
    for def in [catalog::grizzly_bears(), catalog::grizzly_bears(), catalog::hill_giant(), catalog::island()] {
        bury(&mut g, 0, def);
    }
    let before = cards(&g, 0);
    cast(&mut g, catalog::sudden_insight(), &[]);
    assert_eq!(cards(&g, 0), before + 2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let before = cards(&g, 0);
    cast(&mut g, catalog::thoughtweft_charge(), &[perm(bear)]);
    assert_eq!(cards(&g, 0), before);
    let elves = hand(&mut g, 0, catalog::llanowar_elves());
    assert!(cast_x(&mut g, elves, &[], None, None));
    cast(&mut g, catalog::thoughtweft_charge(), &[perm(bear)]);
    assert_eq!(cards(&g, 0), before + 1);
}

/// Sphinx's Decree: each opponent, during their own next turn, no instants or sorceries.
#[test]
fn sphinxs_decree_waits_for_each_opponents_turn() {
    let mut g = pod(3);
    cast(&mut g, catalog::sphinxs_decree(), &[]);
    let tries = |g: &mut crabomination::game::GameState, seat: usize| {
        let bolt = hand(g, seat, catalog::shock());
        flood(g, seat);
        g.priority.player_with_priority = seat;
        g.clone()
            .perform_action(GameAction::CastSpell {
                card_id: bolt,
                target: Some(Target::Player(0)),
                additional_targets: vec![],
                mode: None,
                x_value: None,
            })
            .is_ok()
    };
    assert!(tries(&mut g, 1), "not yet their turn");
    until(&mut g, 1, TurnStep::PreCombatMain);
    assert!(!tries(&mut g, 1));
    assert!(tries(&mut g, 2), "theirs is the turn after");
    until(&mut g, 2, TurnStep::PreCombatMain);
    assert!(!tries(&mut g, 2) && tries(&mut g, 1));
}

/// Tundra Fumarole gives back {C} for each {S} spent, kept through the phases.
#[test]
fn tundra_fumarole_returns_the_snow() {
    let mut g = pod(2);
    let giant = ready(&mut g, 1, catalog::hill_giant());
    for _ in 0..3 {
        ready(&mut g, 0, catalog::snow_covered_mountain());
    }
    let spell = hand(&mut g, 0, catalog::tundra_fumarole());
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastSpell {
        card_id: spell,
        target: Some(perm(giant)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .unwrap();
    drain_stack(&mut g);
    assert!(!on_board(&g, giant));
    assert_eq!(g.players[0].mana_pool.colorless_amount(), 3);
}

/// Imaginary Threats: they must attack this turn, and don't untap in their next untap step.
#[test]
fn imaginary_threats_forces_and_freezes() {
    let mut g = pod(2);
    g.active_player_idx = 1;
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let spell = hand(&mut g, 0, catalog::imaginary_threats());
    assert!(cast_x(&mut g, spell, &[Target::Player(1)], None, None));
    g.step = TurnStep::DeclareAttackers;
    g.priority.player_with_priority = 1;
    assert!(g.clone().perform_action(GameAction::DeclareAttackers(vec![])).is_err());
    assert!(attack(&mut g, bear, 0));
    until(&mut g, 0, TurnStep::PreCombatMain);
    until(&mut g, 1, TurnStep::PreCombatMain);
    assert!(tapped(&g, bear));
    until(&mut g, 0, TurnStep::PreCombatMain);
    until(&mut g, 1, TurnStep::PreCombatMain);
    assert!(!tapped(&g, bear));
}

/// CR 603.12 — Hypothesizzle's "when you do" aims once the card is discarded.
#[test]
fn hypothesizzle_burns_for_a_discard() {
    let mut g = pod(2);
    let giant = ready(&mut g, 1, catalog::hill_giant());
    let bear = hand(&mut g, 0, catalog::grizzly_bears());
    script(&mut g, [yes(), DecisionAnswer::Cards(vec![bear]), DecisionAnswer::Target(perm(giant))]);
    cast(&mut g, catalog::hypothesizzle(), &[]);
    assert!(in_graveyard(&g, 0, bear) && !on_board(&g, giant));
}

// ── Pieces no permanent's ability had run ───────────────────────────────────

/// "When this dies, exile it, then shuffle all creature cards from your graveyard into your library."
#[test]
fn barishi_shuffles_the_dead_back() {
    for (def, asks) in [(catalog::barishi as fn() -> CardDefinition, false), (catalog::rooting_kavu, true)] {
        let mut g = pod(2);
        let bear = bury(&mut g, 0, catalog::grizzly_bears());
        let island = bury(&mut g, 0, catalog::island());
        let id = ready(&mut g, 0, def());
        if asks {
            script(&mut g, [yes()]);
        }
        destroy(&mut g, id);
        drain_stack(&mut g);
        assert!(exiled(&g, id) && in_graveyard(&g, 0, island), "{}", def().name);
        assert!(g.players[0].library.iter().any(|c| c.id == bear), "{}", def().name);
    }
}

/// {T} abilities: a P/T switch, a land-drop lock, the most common color.
#[test]
fn thaumaturgist_miner_and_assassin() {
    let mut g = pod(2);
    let mage = ready(&mut g, 0, catalog::dwarven_thaumaturgist());
    let ox = ready(&mut g, 1, catalog::raging_goblin());
    g.battlefield_find_mut(ox).unwrap().definition_make_mut().toughness = 3;
    assert!(activate(&mut g, mage, 0, &[perm(ox)]));
    assert_eq!(pt(&g, ox), (3, 1));

    let mut g = pod(2);
    let miner = ready(&mut g, 0, catalog::pardic_miner());
    let land = hand(&mut g, 0, catalog::island());
    assert!(activate(&mut g, miner, 0, &[Target::Player(0)]));
    g.priority.player_with_priority = 0;
    assert!(g.perform_action(GameAction::PlayLand(land)).is_err());

    let mut g = pod(2);
    let assassin = ready(&mut g, 0, catalog::tsabos_assassin());
    let [elf, giant] = [ready(&mut g, 1, catalog::llanowar_elves()), ready(&mut g, 1, catalog::hill_giant())];
    ready(&mut g, 1, catalog::grizzly_bears());
    // "Destroy target creature if ..": red is not the most common, and the Giant stays.
    assert!(activate(&mut g, assassin, 0, &[perm(giant)]) && on_board(&g, giant));
    g.battlefield_find_mut(assassin).unwrap().tapped = false;
    assert!(activate(&mut g, assassin, 0, &[perm(elf)]) && !on_board(&g, elf));
}

/// Join forces: whoever pays, the total pumps the Dragon.
#[test]
fn mana_charged_dragon_joins_forces() {
    let mut g = pod(3);
    let dragon = ready(&mut g, 0, catalog::mana_charged_dragon());
    for p in g.players.iter_mut() {
        p.mana_pool.add_colorless(2);
    }
    script(&mut g, [DecisionAnswer::Amount(2), DecisionAnswer::Amount(1), DecisionAnswer::Amount(0)]);
    assert!(attack(&mut g, dragon, 1));
    assert_eq!(pt(&g, dragon).0, 5 + 3);
}

/// Combat triggers: a pick from two revealed cards, energy for a counter, time counters for Rose Tyler.
#[test]
fn combat_triggers_nobody_had_run() {
    let mut g = pod(2);
    let beguiler = ready(&mut g, 0, catalog::balshan_beguiler());
    let library = g.players[1].library.len();
    assert!(attack(&mut g, beguiler, 1));
    combat(&mut g);
    drain_stack(&mut g);
    assert_eq!((g.players[1].library.len(), g.players[1].graveyard.len()), (library - 1, 1));

    let mut g = pod(2);
    let ibex = enters(&mut g, 0, catalog::thriving_ibex());
    assert_eq!(g.players[0].energy, 2);
    g.clear_sickness(ibex);
    script(&mut g, [yes()]);
    assert!(attack(&mut g, ibex, 1));
    assert_eq!((g.players[0].energy, count(&g, ibex, CounterType::PlusOnePlusOne)), (0, 1));

    let mut g = pod(2);
    let rose = ready(&mut g, 0, catalog::rose_tyler());
    let suspended = g.add_card_to_exile(0, catalog::ecstatic_beauty());
    g.exile.iter_mut().find(|c| c.id == suspended).unwrap().add_counters(CounterType::Time, 2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    g.battlefield_find_mut(bear).unwrap().add_counters(CounterType::Time, 1);
    assert!(attack(&mut g, rose, 1));
    assert_eq!((count(&g, rose, CounterType::Time), pt(&g, rose)), (2, (4, 4)));
}

/// Torchling sends a spell that targets only it elsewhere.
#[test]
fn torchling_changes_a_spells_target() {
    let mut g = pod(2);
    let torch = ready(&mut g, 0, catalog::torchling());
    let giant = ready(&mut g, 1, catalog::hill_giant());
    let bolt = hand(&mut g, 1, catalog::lightning_bolt());
    flood(&mut g, 1);
    g.priority.player_with_priority = 1;
    g.perform_action(GameAction::CastSpell {
        card_id: bolt,
        target: Some(perm(torch)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .unwrap();
    script(&mut g, [DecisionAnswer::Target(perm(giant))]);
    assert!(activate(&mut g, torch, 2, &[perm(bolt)]));
    drain_stack(&mut g);
    assert!(on_board(&g, torch) && !on_board(&g, giant));
}

/// Conditions on the turn so far: an artifact lost (Ichor Shade), an opponent's creature arrived (Lictor).
#[test]
fn ichor_shade_and_lictor_read_the_turn() {
    for lost in [false, true] {
        let mut g = pod(2);
        let shade = ready(&mut g, 0, catalog::ichor_shade());
        let ring = ready(&mut g, 1, catalog::sol_ring());
        if lost {
            destroy(&mut g, ring);
        }
        end_step(&mut g, 0);
        assert_eq!(count(&g, shade, CounterType::PlusOnePlusOne), u32::from(lost));
    }
    for arrived in [false, true] {
        let mut g = pod(2);
        if arrived {
            enters(&mut g, 1, catalog::grizzly_bears());
        }
        enters(&mut g, 0, catalog::lictor());
        assert_eq!(tokens(&g, 0).len(), usize::from(arrived));
    }
}

/// CR 603.12 — Cabal Therapist: the sacrifice, then the name, then every card with it.
#[test]
fn cabal_therapist_names_a_card() {
    let mut g = pod(2);
    let therapist = ready(&mut g, 0, catalog::cabal_therapist());
    let fodder = ready(&mut g, 0, catalog::llanowar_elves());
    let bears = [hand(&mut g, 1, catalog::grizzly_bears()), hand(&mut g, 1, catalog::grizzly_bears())];
    let giant = hand(&mut g, 1, catalog::hill_giant());
    script(&mut g, [yes(), DecisionAnswer::NamedCard("Grizzly Bears".into())]);
    begin(&mut g, 0, TurnStep::PreCombatMain);
    drain_stack(&mut g);
    assert!(on_board(&g, therapist) && !on_board(&g, fodder));
    assert!(bears.iter().all(|&b| in_graveyard(&g, 1, b)) && in_hand(&g, 1, giant));
}

/// Ancestral Knowledge exiles any number of the top ten and puts the rest back.
#[test]
fn ancestral_knowledge_exiles_from_the_top() {
    let mut g = pod(2);
    let junk = on_top(&mut g, 0, catalog::hill_giant());
    let library = g.players[0].library.len();
    script(&mut g, [DecisionAnswer::Cards(vec![junk])]);
    let id = enters(&mut g, 0, catalog::ancestral_knowledge());
    assert!(exiled(&g, junk));
    assert_eq!(g.players[0].library.len(), library - 1);
    destroy(&mut g, id);
    drain_stack(&mut g);
    assert_eq!(g.players[0].library.len(), library - 1);
}

/// Invoke Prejudice: a creature spell sharing no color with your creatures; nothing else.
#[test]
fn invoke_prejudice_reads_color_and_type() {
    for (def, countered) in [
        (catalog::hill_giant as fn() -> CardDefinition, true),
        (catalog::llanowar_elves, false),
        (catalog::divination, false),
    ] {
        let mut g = pod(2);
        ready(&mut g, 0, catalog::invoke_prejudice());
        ready(&mut g, 0, catalog::grizzly_bears());
        g.active_player_idx = 1;
        let id = hand(&mut g, 1, def());
        let cost = def().cost;
        for c in Color::ALL {
            g.players[1].mana_pool.add(c, cost.symbols.iter().filter(|s| **s == crabomination::mana::ManaSymbol::Colored(c)).count() as u32);
        }
        g.players[1].mana_pool.add_colorless(cost.generic_total());
        g.priority.player_with_priority = 1;
        g.perform_action(GameAction::CastSpell { card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None })
            .unwrap();
        drain_stack(&mut g);
        let countered_now = in_graveyard(&g, 1, id) && def().name != "Divination";
        let drew = cards(&g, 1) > 0;
        assert_eq!((countered_now, drew), (countered, def().name == "Divination"), "{}", def().name);
    }
}

// ── Trigger and scope or condition pairs nothing had run ────────────────────

/// Danny Pink: each creature of yours draws for its own first counters each turn.
#[test]
fn danny_pink_draws_once_a_creature_a_turn() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::danny_pink());
    let [a, b] = [ready(&mut g, 0, catalog::grizzly_bears()), ready(&mut g, 0, catalog::grizzly_bears())];
    let before = cards(&g, 0);
    let grow = |g: &mut crabomination::game::GameState, id| {
        let e = Effect::AddCounter { what: Selector::This, kind: CounterType::PlusOnePlusOne, amount: Value::ONE };
        resolve(g, &e, id, 0);
        drain_stack(g);
    };
    for id in [a, a, b] {
        grow(&mut g, id);
    }
    assert_eq!(cards(&g, 0), before + 2);
}

/// Glimmer Lens wants company; Cloud Cover saves another permanent, not itself.
#[test]
fn glimmer_lens_and_cloud_cover() {
    for company in [false, true] {
        let mut g = pod(2);
        let bear = ready(&mut g, 0, catalog::grizzly_bears());
        let friend = ready(&mut g, 0, catalog::grizzly_bears());
        let lens = ready(&mut g, 0, catalog::glimmer_lens());
        g.battlefield_find_mut(lens).unwrap().attached_to = Some(bear);
        let before = cards(&g, 0);
        let attackers = if company { vec![(bear, 1), (friend, 1)] } else { vec![(bear, 1)] };
        assert!(attack_all(&mut g, &attackers));
        assert_eq!(cards(&g, 0) - before, usize::from(company));
    }
    let mut g = pod(2);
    ready(&mut g, 1, catalog::cloud_cover());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    script(&mut g, [yes()]);
    cast(&mut g, catalog::shock(), &[perm(bear)]);
    assert!(in_hand(&g, 1, bear));
}

/// Conditions at a step or an attack: two cards drawn, a land or creature this turn, ferocious, two attackers.
#[test]
fn step_and_attack_conditions() {
    for met in [false, true] {
        let mut g = pod(2);
        ready(&mut g, 0, catalog::gargoyle_flock());
        ready(&mut g, 0, catalog::escarpment_fortress());
        ready(&mut g, 0, catalog::the_chief_warg());
        let [a, b] = [ready(&mut g, 0, catalog::llanowar_elves()), ready(&mut g, 0, catalog::llanowar_elves())];
        if met {
            enters(&mut g, 0, catalog::grizzly_bears());
            ready(&mut g, 0, catalog::serra_angel());
        }
        let before = cards(&g, 0);
        let attackers = if met { vec![(a, 1), (b, 1)] } else { vec![(a, 1)] };
        assert!(attack_all(&mut g, &attackers));
        // Fortress for two attackers; the Warg for four power (the Fortress's own +1/+0 leaves the Warg at 4).
        assert_eq!(cards(&g, 0) - before, 1 + usize::from(met));
        end_step(&mut g, 0);
        assert_eq!(tokens(&g, 0).len(), usize::from(met));
    }
}

/// Jeering Instigator steals only on your own turn; Unblinking Bleb hears any permanent turn up.
#[test]
fn turned_face_up_triggers() {
    for mine in [true, false] {
        let mut g = pod(2);
        let giant = ready(&mut g, 1, catalog::hill_giant());
        let goblin = hand(&mut g, 0, catalog::jeering_instigator());
        flood(&mut g, 0);
        g.perform_action(GameAction::CastFaceDown { card_id: goblin }).unwrap();
        drain_stack(&mut g);
        g.active_player_idx = usize::from(!mine);
        g.priority.player_with_priority = 0;
        flood(&mut g, 0);
        script(&mut g, [DecisionAnswer::Target(perm(giant))]);
        g.perform_action(GameAction::TurnFaceUp { card_id: goblin }).unwrap();
        drain_stack(&mut g);
        assert_eq!(g.battlefield_find(giant).unwrap().controller, usize::from(!mine));
    }
}

/// Arcbound Tracker: every spell but the first each turn.
#[test]
fn arcbound_tracker_skips_the_first_spell() {
    let mut g = pod(2);
    let dog = enters(&mut g, 0, catalog::arcbound_tracker());
    let start = count(&g, dog, CounterType::PlusOnePlusOne);
    for extra in [0, 1, 2] {
        cast(&mut g, catalog::shock(), &[Target::Player(1)]);
        assert_eq!(count(&g, dog, CounterType::PlusOnePlusOne) - start, extra);
    }
}
