//! `decks::cmdr_dec23_d` — cards that waited for a primitive: spells of exactly three colors, transformed
//! permanents, the Heralds of Alara, Auras that shield their host, old combat tricks.

use crabomination::card::{CardDefinition, CardId, CounterType, CreatureType, Keyword};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::effect::{Duration, Effect, PlayerRef, Selector, Value};
use crabomination::game::drain_stack;
use crabomination::game::effects::EffectContext;
use crabomination::game::types::{GameAction, Target, TurnStep};
use crabomination::game::GameState;
use crabomination::mana::Color;

use super::cmdr_kit::*;

const P1: CounterType = CounterType::PlusOnePlusOne;
const M1: CounterType = CounterType::MinusOneMinusOne;

/// `seat` takes `what` for good.
fn steal(g: &mut GameState, what: CardId, seat: usize) {
    let take = Effect::GainControl { what: Selector::This, to: None, duration: Duration::Permanent };
    resolve(g, &take, what, seat);
}

fn hit(g: &mut GameState, id: CardId) {
    cast(g, catalog::shock(), &[perm(id)]);
}

// ── Transformed permanents, colors, mana value ──────────────────────────────

/// "Transformed permanents you control" are the ones with their back face up.
#[test]
fn transformed_permanents_are_counted() {
    let mut g = pod(3);
    let mutant = ready(&mut g, 0, catalog::mutagen_connoisseur());
    let whelp = ready(&mut g, 0, catalog::oculus_whelp());
    let guardian = ready(&mut g, 0, catalog::sun_blessed_guardian());
    ready(&mut g, 1, catalog::sun_blessed_guardian());
    assert_eq!(pt(&g, mutant), (0, 5));
    let before = cards(&g, 0);
    let early = ready(&mut g, 0, catalog::oculus_whelp());
    destroy(&mut g, early);
    assert_eq!(cards(&g, 0), before, "nothing has transformed yet");
    assert!(activate(&mut g, guardian, 0, &[]));
    assert_eq!(g.battlefield_find(guardian).unwrap().definition.name, "Furnace-Blessed Conqueror");
    assert_eq!(pt(&g, mutant), (1, 5));
    destroy(&mut g, whelp);
    assert_eq!(cards(&g, 0), before + 1);
}

/// Pyrulea draws off a land on top; its back lends trample and ward to the other transformed ones only.
#[test]
fn invasion_of_pyrulea_and_its_slabhorn() {
    let mut g = pod(2);
    let before = cards(&g, 0);
    enters(&mut g, 0, catalog::invasion_of_pyrulea());
    assert_eq!(cards(&g, 0), before + 1, "an Island is a land");
    let guardian = ready(&mut g, 0, catalog::sun_blessed_guardian());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let horn = *catalog::invasion_of_pyrulea().back_face.unwrap();
    let horn = ready(&mut g, 0, horn);
    assert!(!has(&g, guardian, Keyword::Trample));
    assert!(activate(&mut g, guardian, 0, &[]));
    assert!(has(&g, guardian, Keyword::Trample) && !has(&g, bear, Keyword::Trample));
    assert!(has(&g, horn, Keyword::Trample));
}

/// The token copy brings the Conqueror's +1/+1 counters along and goes at end step.
#[test]
fn furnace_blessed_conqueror_brings_a_copy() {
    let mut g = pod(3);
    let c = ready(&mut g, 0, catalog::sun_blessed_guardian());
    assert!(activate(&mut g, c, 0, &[]));
    g.battlefield_find_mut(c).unwrap().add_counters(P1, 2);
    assert!(attack(&mut g, c, 1));
    let t = tokens(&g, 0);
    assert_eq!(t.len(), 1);
    assert!(tapped(&g, t[0]) && count(&g, t[0], P1) == 2 && pt(&g, t[0]) == (5, 5));
    combat(&mut g);
    assert_eq!(life(&g, 1), 20 - 10);
    end_step(&mut g, 0);
    assert!(tokens(&g, 0).is_empty() && on_board(&g, c));
}

/// Exactly three colors: a two-color and a four-or-more-color spell get no replicate.
#[test]
fn threefold_signal_replicates_three_color_spells() {
    for (def, copies) in [(catalog::lightning_helix as fn() -> CardDefinition, false), (catalog::esper_charm, true)] {
        let mut g = pod(2);
        ready(&mut g, 0, catalog::threefold_signal());
        let id = hand(&mut g, 0, def());
        flood(&mut g, 0);
        let twice = GameAction::CastSpellReplicate {
            card_id: id,
            times: 1,
            target: Some(Target::Player(1)),
            additional_targets: vec![],
            mode: Some(1),
            x_value: None,
        };
        assert_eq!(g.perform_action(twice).is_ok(), copies, "{}", def().name);
    }
}

/// Greater than or equal to your life total.
#[test]
fn blazing_hope_measures_your_life() {
    let mut g = pod(2);
    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    g.players[0].life = 7;
    assert!(!legal(&g, catalog::blazing_hope(), &[perm(wurm)]));
    g.players[0].life = 6;
    cast(&mut g, catalog::blazing_hope(), &[perm(wurm)]);
    assert!(exiled(&g, wurm));
}

/// The greatest mana value on the battlefield, ties included, whoever controls it.
#[test]
fn favor_of_the_mighty_protects_the_greatest() {
    let mut g = pod(3);
    ready(&mut g, 0, catalog::favor_of_the_mighty());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let wurms = [1, 2].map(|s| ready(&mut g, s, catalog::craw_wurm()));
    let safe = |g: &GameState, id| Color::ALL.iter().all(|&c| has(g, id, Keyword::Protection(c)));
    assert!(wurms.iter().all(|&w| safe(&g, w)) && !has(&g, bear, Keyword::Protection(Color::Red)));
    for w in wurms {
        destroy(&mut g, w);
    }
    assert!(safe(&g, bear));
}

// ── The Heralds of Alara ────────────────────────────────────────────────────

/// One creature per color, matched so a gold creature fills the slot the others can't.
#[test]
fn heralds_sacrifice_one_creature_of_each_color() {
    for (herald, colors, name) in [
        (catalog::behemoths_herald as fn() -> CardDefinition, [Color::Red, Color::Green, Color::White], "Godsire"),
        (catalog::angels_herald, [Color::Green, Color::White, Color::Blue], "Empyrial Archangel"),
        (catalog::dragons_herald, [Color::Black, Color::Red, Color::Green], "Hellkite Overlord"),
        (catalog::demons_herald, [Color::Blue, Color::Black, Color::Red], "Prince of Thralls"),
        (catalog::sphinxs_herald, [Color::White, Color::Blue, Color::Black], "Sphinx Sovereign"),
    ] {
        let mut g = pod(2);
        let h = ready(&mut g, 0, herald());
        let titan = [
            catalog::godsire as fn() -> CardDefinition,
            catalog::empyrial_archangel,
            catalog::hellkite_overlord,
            catalog::prince_of_thralls,
            catalog::sphinx_sovereign,
        ]
        .into_iter()
        .find(|f| f().name == name)
        .unwrap();
        let titan = g.add_card_to_library(0, titan());
        let of = |colors: &[Color]| {
            let mut c = catalog::grizzly_bears();
            c.color_override = Some(colors.to_vec());
            c
        };
        // A gold creature first in line for the first color, which only it can't be spared from.
        let gold = ready(&mut g, 0, of(&[colors[0], colors[1]]));
        let first = ready(&mut g, 0, of(&[colors[0]]));
        assert!(!activate(&mut g, h, 0, &[]), "{name}: nothing of the third color");
        assert!(on_board(&g, gold) && !tapped(&g, h));
        let third = ready(&mut g, 0, of(&[colors[2]]));
        assert!(activate(&mut g, h, 0, &[]), "{name}");
        assert!([gold, first, third].iter().all(|&c| !on_board(&g, c)) && on_board(&g, h));
        assert!(on_board(&g, titan), "{name}");
    }
}

// ── Auras and Equipment that shield ─────────────────────────────────────────

#[test]
fn shield_of_the_realm_takes_two_off_each_source() {
    let mut g = pod(2);
    let wurm = ready(&mut g, 0, catalog::craw_wurm());
    let shield = ready(&mut g, 0, catalog::shield_of_the_realm());
    g.battlefield_find_mut(shield).unwrap().attached_to = Some(wurm);
    hit(&mut g, wurm);
    assert_eq!(g.battlefield_find(wurm).unwrap().damage, 0);
    cast(&mut g, catalog::lightning_bolt(), &[perm(wurm)]);
    assert_eq!(g.battlefield_find(wurm).unwrap().damage, 1);
}

/// The chosen color only; Chromatic Armor chooses again for {X}, X its sleight counters.
#[test]
fn wards_stop_the_chosen_color() {
    for armor in [catalog::prismatic_ward as fn() -> CardDefinition, catalog::chromatic_armor] {
        let mut g = pod(2);
        let bear = ready(&mut g, 0, catalog::grizzly_bears());
        script(&mut g, [DecisionAnswer::Color(Color::Red)]);
        let aura = cast(&mut g, armor(), &[perm(bear)]);
        hit(&mut g, bear);
        assert!(on_board(&g, bear), "red is chosen");
        if armor().name == "Chromatic Armor" {
            assert_eq!(count(&g, aura, CounterType::Sleight), 1);
            script(&mut g, [DecisionAnswer::Color(Color::Black)]);
            assert!(activate(&mut g, aura, 0, &[]));
            assert_eq!(count(&g, aura, CounterType::Sleight), 2);
        }
        let other = ready(&mut g, 0, catalog::craw_wurm());
        let was = on_board(&g, bear);
        let bite = Effect::DealDamageFrom {
            source: Selector::This,
            to: Selector::ExactObjects(vec![bear]),
            amount: Value::Const(2),
        };
        resolve(&mut g, &bite, other, 0);
        assert!(was && !on_board(&g, bear), "green is not");
    }
}

/// The Aura goes instead and the land stays, indestructible for the turn.
#[test]
fn emergences_save_their_land() {
    for (def, body) in
        [(catalog::harmonious_emergence as fn() -> CardDefinition, (4, 5)), (catalog::crackling_emergence, (3, 3))]
    {
        let mut g = pod(2);
        let land = ready(&mut g, 0, catalog::island());
        let theirs = ready(&mut g, 1, catalog::island());
        assert!(!legal(&g, def(), &[perm(theirs)]), "enchant land you control");
        let aura = cast(&mut g, def(), &[perm(land)]);
        assert!(pt(&g, land) == body && has(&g, land, Keyword::Haste));
        destroy(&mut g, land);
        assert!(on_board(&g, land) && in_graveyard(&g, 0, aura));
        assert!(has(&g, land, Keyword::Indestructible));
        destroy(&mut g, land);
        assert!(on_board(&g, land));
    }
}

/// Lethal damage is destruction too.
#[test]
fn crackling_emergence_answers_lethal_damage() {
    let mut g = pod(2);
    let land = ready(&mut g, 0, catalog::island());
    let aura = cast(&mut g, catalog::crackling_emergence(), &[perm(land)]);
    cast(&mut g, catalog::lightning_bolt(), &[perm(land)]);
    assert!(on_board(&g, land) && !on_board(&g, aura));
}

#[test]
fn revoke_privileges_stops_crewing() {
    let mut g = pod(2);
    let wurm = ready(&mut g, 0, catalog::craw_wurm());
    let car = ready(&mut g, 0, catalog::smugglers_copter());
    let crew = GameAction::Crew { vehicle: car, crew_creatures: vec![wurm] };
    assert!(g.clone().perform_action(crew.clone()).is_ok());
    cast(&mut g, catalog::revoke_privileges(), &[perm(wurm)]);
    assert!(g.perform_action(crew).is_err());
    assert!(!attack(&mut g, wurm, 1));
}

#[test]
fn goblin_furrier_spares_snow_creatures() {
    let mut g = pod(2);
    let furrier = ready(&mut g, 0, catalog::goblin_furrier());
    let snow = ready(&mut g, 1, catalog::boreal_druid());
    assert!(attack(&mut g, furrier, 1));
    assert!(block(&mut g, &[(snow, furrier)]));
    combat(&mut g);
    assert!(on_board(&g, snow));
}

#[test]
fn veteran_bodyguard_takes_the_unblocked_damage() {
    let mut g = pod(3);
    g.active_player_idx = 1;
    let guard = ready(&mut g, 0, catalog::veteran_bodyguard());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    assert!(attack(&mut g, bear, 0));
    combat(&mut g);
    assert_eq!((life(&g, 0), g.battlefield_find(guard).unwrap().damage), (20, 2));
}

/// "All damage that would be dealt to you by unblocked creatures": an unblocked attacker's trigger too (CR 509.1h), not
/// a creature that isn't attacking, and nothing once it is tapped.
#[test]
fn veteran_bodyguard_takes_an_unblocked_creatures_noncombat_damage() {
    let burn = Effect::DealDamage { to: Selector::Player(PlayerRef::Seat(0)), amount: Value::Const(1) };
    let mut g = pod(3);
    g.active_player_idx = 1;
    let guard = ready(&mut g, 0, catalog::veteran_bodyguard());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let idle = ready(&mut g, 1, catalog::grizzly_bears());
    assert!(attack(&mut g, bear, 0));
    resolve(&mut g, &burn, bear, 1);
    assert_eq!(life(&g, 0), 19, "attacking, but not unblocked before blocks");
    g.step = TurnStep::DeclareBlockers;
    resolve(&mut g, &burn, bear, 1);
    resolve(&mut g, &burn, idle, 1);
    assert_eq!((life(&g, 0), g.battlefield_find(guard).unwrap().damage), (18, 1));
    g.battlefield_find_mut(guard).unwrap().tapped = true;
    resolve(&mut g, &burn, bear, 1);
    assert_eq!(life(&g, 0), 17);
}

/// Titania's Song: "if this enchantment leaves the battlefield, this effect continues until end of turn."
#[test]
fn titanias_song_lingers_until_end_of_turn() {
    let mut g = pod(2);
    let tome = ready(&mut g, 0, catalog::jalum_tome());
    let song = ready(&mut g, 0, catalog::titanias_song());
    destroy(&mut g, song);
    let c = g.computed_permanent(tome).unwrap();
    assert_eq!((c.power, c.toughness, c.lost_all_abilities), (3, 3, true));
    until(&mut g, 1, TurnStep::PreCombatMain);
    let c = g.computed_permanent(tome).unwrap();
    assert!(!c.card_types().contains(&crabomination::card::CardType::Creature) && !c.lost_all_abilities);
}

/// North Star, CR 609.4b: one spell, and one that didn't need it doesn't use it up.
#[test]
fn north_star_covers_one_spell() {
    let mut g = pod(2);
    let star = ready(&mut g, 0, catalog::north_star());
    assert!(activate(&mut g, star, 0, &[]));
    let bolt = |g: &mut GameState, with: Color| {
        let id = hand(g, 0, catalog::lightning_bolt());
        g.players[0].mana_pool.empty();
        g.players[0].mana_pool.add(with, 1);
        let ok = g.perform_action(GameAction::CastSpell {
            card_id: id,
            target: Some(Target::Player(1)),
            additional_targets: vec![],
            mode: None,
            x_value: None,
        });
        drain_stack(g);
        ok.is_ok()
    };
    assert!(bolt(&mut g, Color::Red));
    assert!(bolt(&mut g, Color::Green), "red mana paid for the first by itself");
    assert!(!bolt(&mut g, Color::Green), "for one spell");
}

/// Light Up the Night's flashback: X loyalty from among your planeswalkers, never 0.
#[test]
fn light_up_the_night_flashes_back_for_loyalty() {
    let flash = |g: &mut GameState, id, x| {
        flood(g, 0);
        let ok = g.perform_action(GameAction::CastFlashback {
            card_id: id,
            target: Some(Target::Player(1)),
            additional_targets: vec![],
            mode: None,
            x_value: Some(x),
        });
        drain_stack(g);
        ok.is_ok()
    };
    let mut g = pod(2);
    let spell = bury(&mut g, 0, catalog::light_up_the_night());
    assert!(!flash(&mut g, spell, 1), "no planeswalker");
    let walker = ready(&mut g, 0, catalog::jace_beleren());
    let loyalty = count(&g, walker, CounterType::Loyalty);
    assert!(!flash(&mut g, spell, 0) && !flash(&mut g, spell, loyalty + 1));
    assert!(flash(&mut g, spell, 2));
    assert_eq!((life(&g, 1), count(&g, walker, CounterType::Loyalty)), (18, loyalty - 2));
    assert!(exiled(&g, spell));
}

/// CR 107.3a — a flashback whose X only an additional cost pays asks a person for X (Conflagrate's discards); it was
/// cast for X = 0.
#[test]
fn cr_107_3a_flashback_asks_for_an_x_its_additional_cost_pays() {
    use crabomination::decision::Decision;
    let mut g = pod(2);
    g.players[0].manual_mana = true;
    g.players[0].wants_ui = true;
    for _ in 0..3 {
        hand(&mut g, 0, catalog::island());
    }
    let spell = bury(&mut g, 0, catalog::conflagrate());
    flood(&mut g, 0);
    g.perform_action(GameAction::CastFlashback {
        card_id: spell,
        target: Some(Target::Player(1)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .unwrap();
    let asked = g.pending_decision.as_ref().map(|d| d.decision.clone());
    assert!(matches!(asked, Some(Decision::ChooseAmount { max: 3, .. })), "{asked:?}");
}

/// Close Encounter: no creature and no warped card, no cast; a warped creature card you own in exile will do.
#[test]
fn close_encounter_chooses_a_creature_or_a_warped_card() {
    let mut g = pod(2);
    let foe = ready(&mut g, 1, catalog::grizzly_bears());
    assert!(!legal(&g, catalog::close_encounter(), &[perm(foe)]));
    let away = g.add_card_to_exile(0, catalog::hill_giant());
    assert!(!legal(&g, catalog::close_encounter(), &[perm(foe)]), "exiled, not warped");
    g.find_card_anywhere_mut(away).unwrap().warped = true;
    cast(&mut g, catalog::close_encounter(), &[perm(foe)]);
    assert!(!on_board(&g, foe));
}

/// CR 601.2b / 601.2h — a person picks what pays an additional cost: the creatures Dread Return's flashback eats, the
/// cards Skaab Ruinator exiles from its caster's graveyard, the creature Finish sacrifices. Each took the cheapest.
#[test]
fn cr_601_2h_a_person_picks_what_pays_an_additional_cost() {
    use crabomination::decision::Decision;
    let person = |g: &mut GameState| {
        g.players[0].manual_mana = true;
        g.players[0].wants_ui = true;
        flood(g, 0);
    };
    let pick = |g: &mut GameState, action: GameAction, ids: Vec<CardId>| {
        g.perform_action(action).unwrap();
        let asked = g.pending_decision.as_ref().map(|d| d.decision.clone());
        let want = ids.len() as u32;
        assert!(matches!(asked, Some(Decision::ChooseCards { min, .. }) if min == want), "{asked:?}");
        g.perform_action(GameAction::SubmitDecision(DecisionAnswer::Cards(ids))).unwrap();
        assert!(g.pending_decision.is_none(), "{:?}", g.pending_decision.as_ref().map(|d| &d.decision));
    };

    let mut g = pod(2);
    let angel = bury(&mut g, 0, catalog::serra_angel());
    let spell = bury(&mut g, 0, catalog::dread_return());
    let elves = ready(&mut g, 0, catalog::llanowar_elves());
    let giants = [0; 3].map(|_| ready(&mut g, 0, catalog::hill_giant()));
    person(&mut g);
    let flash = GameAction::CastFlashback {
        card_id: spell,
        target: Some(perm(angel)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    };
    pick(&mut g, flash, giants.to_vec());
    assert!(on_board(&g, elves) && giants.iter().all(|id| in_graveyard(&g, 0, *id)));

    let mut g = pod(2);
    let dead: Vec<CardId> = (0..3).map(|_| bury(&mut g, 0, catalog::hill_giant())).collect();
    let kept = bury(&mut g, 0, catalog::llanowar_elves());
    let ruinator = hand(&mut g, 0, catalog::skaab_ruinator());
    person(&mut g);
    let cast = GameAction::CastSpell {
        card_id: ruinator,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
    };
    pick(&mut g, cast, dead.clone());
    assert!(in_graveyard(&g, 0, kept) && dead.iter().all(|id| exiled(&g, *id)));

    let mut g = pod(2);
    let finish = bury(&mut g, 0, catalog::start_finish());
    let elves = ready(&mut g, 0, catalog::llanowar_elves());
    let giant = ready(&mut g, 0, catalog::hill_giant());
    let foe = ready(&mut g, 1, catalog::serra_angel());
    person(&mut g);
    let aftermath = GameAction::CastAftermath {
        card_id: finish,
        target: Some(perm(foe)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    };
    pick(&mut g, aftermath, vec![giant]);
    assert!(on_board(&g, elves) && !on_board(&g, giant), "paid as it is cast");
    assert!(on_board(&g, foe), "still on the stack");

    // An alternative cost's permanents (CR 118.9): Fireblast's two Mountains.
    let mut g = pod(2);
    let mountains: Vec<CardId> = (0..4).map(|_| ready(&mut g, 0, catalog::mountain())).collect();
    let blast = hand(&mut g, 0, catalog::fireblast());
    person(&mut g);
    let alternative = GameAction::CastSpellAlternative {
        card_id: blast,
        pitch_card: None,
        target: Some(Target::Player(1)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    };
    pick(&mut g, alternative, mountains[2..].to_vec());
    assert_eq!(mountains.iter().map(|id| on_board(&g, *id)).collect::<Vec<_>>(), [true, true, false, false]);

    // An activation's (CR 602.2b): Heritage Druid's three Elves.
    let mut g = pod(2);
    let druid = ready(&mut g, 0, catalog::heritage_druid());
    let elves: Vec<CardId> = (0..4).map(|_| ready(&mut g, 0, catalog::elvish_visionary())).collect();
    person(&mut g);
    let tap = GameAction::ActivateAbility {
        card_id: druid,
        ability_index: 0,
        target: None,
        additional_targets: vec![],
        x_value: None,
        mode: None,
    };
    pick(&mut g, tap, elves[1..].to_vec());
    assert!(!tapped(&g, druid) && !tapped(&g, elves[0]) && tapped(&g, elves[3]));

    // Two lands returned, a card put on the library, and what a craft exiles (CR 702.167a), from play over the graveyard.
    let act = |id, index, target| GameAction::ActivateAbility {
        card_id: id,
        ability_index: index,
        target,
        additional_targets: vec![],
        x_value: None,
        mode: None,
    };
    let mut g = pod(2);
    let seer = ready(&mut g, 0, catalog::soratami_seer());
    let lands: Vec<CardId> = (0..4).map(|_| ready(&mut g, 0, catalog::island())).collect();
    person(&mut g);
    pick(&mut g, act(seer, 0, None), lands[2..].to_vec());
    assert!(on_board(&g, lands[0]) && in_hand(&g, 0, lands[3]));

    let mut g = pod(2);
    let penance = ready(&mut g, 0, catalog::penance());
    let held = [catalog::memnite(), catalog::serra_angel()].map(|d| hand(&mut g, 0, d));
    person(&mut g);
    pick(&mut g, act(penance, 0, None), vec![held[1]]);
    assert_eq!(g.players[0].library.first().map(|c| c.id), Some(held[1]));

    let mut g = pod(2);
    let tablet = ready(&mut g, 0, catalog::spring_loaded_sawblades());
    let ring = ready(&mut g, 0, catalog::sol_ring());
    let dead = bury(&mut g, 0, catalog::sol_ring());
    person(&mut g);
    let craft = catalog::spring_loaded_sawblades().activated_abilities.iter().position(|a| a.craft_exile_cost.is_some());
    pick(&mut g, act(tablet, craft.unwrap(), None), vec![ring]);
    assert!(exiled(&g, ring) && in_graveyard(&g, 0, dead));
}

/// Kaervek's Spite: "discard your hand", two cards or nine. It took exactly seven, and couldn't be cast with fewer.
#[test]
fn kaerveks_spite_discards_the_whole_hand() {
    for held in [0, 2, 9] {
        let mut g = pod(2);
        ready(&mut g, 0, catalog::grizzly_bears());
        for _ in 0..held {
            hand(&mut g, 0, catalog::island());
        }
        cast(&mut g, catalog::kaerveks_spite(), &[Target::Player(1)]);
        assert_eq!((life(&g, 1), cards(&g, 0)), (15, 0), "{held} cards");
        assert!(g.battlefield.iter().all(|c| c.controller != 0));
    }
}

/// CR 608.2d — "an opponent gains control of it": which one is a person's choice (Rainbow Vale). It went to the engine's
/// most hostile seat.
#[test]
fn cr_608_2d_a_person_names_the_opponent_who_gains_control() {
    use crabomination::decision::Decision;
    for want in [1, 2] {
        let mut g = pod(3);
        let vale = ready(&mut g, 0, catalog::rainbow_vale());
        assert!(activate(&mut g, vale, 0, &[]));
        g.players[0].manual_mana = true;
        g.players[0].wants_ui = true;
        g.step = TurnStep::PostCombatMain;
        let mut asked = false;
        for _ in 0..40 {
            if g.battlefield_find(vale).unwrap().controller != 0 {
                break;
            }
            let answer = match g.pending_decision.as_ref().map(|d| &d.decision) {
                Some(Decision::ChooseOption { options, .. }) if options.len() == 2 => {
                    asked = true;
                    let i = options.iter().position(|o| *o == format!("Player {}", want + 1)).unwrap();
                    GameAction::SubmitDecision(DecisionAnswer::Amount(i as u32))
                }
                _ => GameAction::PassPriority,
            };
            g.perform_action(answer).unwrap();
        }
        assert!(asked);
        assert_eq!(g.battlefield_find(vale).unwrap().controller, want);
    }
}

/// Monitor Monitor, CR 706.6: a person is asked whether to pay {1} for a reroll, whatever the die shows, once a turn;
/// the engine paid it on a low roll without asking.
#[test]
fn monitor_monitor_asks_before_it_rerolls() {
    use crabomination::decision::Decision;
    use crabomination::effect::ActivatedAbility;
    let gambler = CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            effect: Effect::RollDie {
                sides: 20,
                count: Value::Const(1),
                modifier: Value::Const(0),
                reroll_at_most: 0,
                ignore_lowest: 0,
                results: vec![],
                on_doubles: None,
            },
            ..Default::default()
        }],
        ..catalog::grizzly_bears()
    };
    let mut g = pod(2);
    ready(&mut g, 0, catalog::monitor_monitor());
    let bear = ready(&mut g, 0, gambler);
    g.players[0].manual_mana = true;
    g.players[0].wants_ui = true;
    let mut asked = vec![];
    for says in [false, true, true] {
        flood(&mut g, 0);
        let had = g.players[0].mana_pool.total();
        g.perform_action(GameAction::ActivateAbility {
            card_id: bear,
            ability_index: 0,
            target: None,
            additional_targets: vec![],
            x_value: None,
            mode: None,
        })
        .unwrap();
        let mut posed = false;
        while !g.stack.is_empty() || g.pending_decision.is_some() {
            let action = match g.pending_decision.as_ref().map(|d| &d.decision) {
                Some(Decision::OptionalTrigger { .. }) => {
                    posed = true;
                    GameAction::SubmitDecision(DecisionAnswer::Bool(says))
                }
                _ => GameAction::PassPriority,
            };
            g.perform_action(action).unwrap();
        }
        asked.push((posed, had - g.players[0].mana_pool.total()));
    }
    assert_eq!(asked, [(true, 0), (true, 1), (false, 0)], "asked, declined; asked, paid; once each turn");
}

/// CR 608.2d, 702.95a, 508.1g, 118.12 — which card comes back, which creature is paired, which permanent pays:
/// a person is asked, and the answer isn't the first in line.
#[test]
fn a_person_picks_what_the_engine_took_first() {
    use crabomination::decision::Decision;
    use crabomination::game::types::{Attack, AttackTarget};
    /// Seat 0 does `action`; every card pick is answered with `want`. How many were asked.
    fn play(g: &mut GameState, action: GameAction, want: &[CardId]) -> usize {
        g.players[0].manual_mana = true;
        g.players[0].wants_ui = true;
        flood(g, 0);
        g.priority.player_with_priority = 0;
        g.perform_action(action).unwrap();
        let mut asked = 0;
        while !g.stack.is_empty() || g.pending_decision.is_some() {
            let action = match g.pending_decision.as_ref().map(|d| &d.decision) {
                Some(Decision::ChooseCards { candidates, .. }) => {
                    assert!(want.iter().all(|w| candidates.iter().any(|(id, _)| id == w)), "{candidates:?}");
                    asked += 1;
                    GameAction::SubmitDecision(DecisionAnswer::Cards(want.to_vec()))
                }
                Some(Decision::OptionalTrigger { .. }) => GameAction::SubmitDecision(yes()),
                _ => GameAction::PassPriority,
            };
            g.perform_action(action).unwrap();
        }
        asked
    }
    let spell = |card_id| GameAction::CastSpell { card_id, target: None, additional_targets: vec![], mode: None, x_value: None };

    let mut g = pod(2);
    let bear = bury(&mut g, 0, catalog::grizzly_bears());
    let angel = bury(&mut g, 0, catalog::serra_angel());
    let overlord = hand(&mut g, 0, catalog::overlord_of_the_balemurk());
    assert_eq!(play(&mut g, spell(overlord), &[angel]), 1);
    assert!(in_hand(&g, 0, angel) && in_graveyard(&g, 0, bear));

    for want in [1usize, 0] {
        let mut g = pod(2);
        let line = [ready(&mut g, 0, catalog::grizzly_bears()), ready(&mut g, 0, catalog::serra_angel())];
        let crafter = hand(&mut g, 0, catalog::wingcrafter());
        let picks = &line[1..1 + want];
        assert_eq!(play(&mut g, spell(crafter), picks), 1);
        assert_eq!(g.battlefield_find(crafter).unwrap().soulbond_partner, picks.first().copied(), "may pair");
    }

    let mut g = pod(2);
    let serpent = ready(&mut g, 0, catalog::floodtide_serpent());
    let kept = ready(&mut g, 0, catalog::glorious_anthem());
    let sent = ready(&mut g, 0, catalog::glorious_anthem());
    g.step = TurnStep::DeclareAttackers;
    let swing = GameAction::DeclareAttackers(vec![Attack { attacker: serpent, target: AttackTarget::Player(1) }]);
    assert_eq!(play(&mut g, swing, &[sent]), 1);
    assert!(on_board(&g, kept) && in_hand(&g, 0, sent));

    let mut g = pod(2);
    let kept = ready(&mut g, 0, catalog::island());
    let sent = ready(&mut g, 0, catalog::island());
    let dig = hand(&mut g, 0, catalog::soldevi_excavations());
    assert_eq!(play(&mut g, GameAction::PlayLand(dig), &[sent]), 1);
    assert!(on_board(&g, dig) && on_board(&g, kept) && in_graveyard(&g, 0, sent));
}

/// CR 602.2b, 701.68b, 601.2b — what an activation taps or exiles, and how much blight on whom, is asked too;
/// {S} the pool can't pay never spends a creature through a mana ability nobody activated.
#[test]
fn a_person_picks_what_pays() {
    use crabomination::decision::Decision;
    let person = |g: &mut GameState| {
        flood(g, 0);
        g.players[0].manual_mana = true;
        g.players[0].wants_ui = true;
    };
    let act = |card_id, ability_index, target| GameAction::ActivateAbility {
        card_id,
        ability_index,
        target,
        additional_targets: vec![],
        x_value: None,
        mode: None,
    };
    let answer = |g: &mut GameState, a: DecisionAnswer| g.perform_action(GameAction::SubmitDecision(a)).unwrap();

    let mut g = pod(2);
    let sentinel = ready(&mut g, 0, catalog::jaspera_sentinel());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let angel = ready(&mut g, 0, catalog::serra_angel());
    person(&mut g);
    g.perform_action(act(sentinel, 0, None)).unwrap();
    answer(&mut g, DecisionAnswer::Cards(vec![angel]));
    assert!(tapped(&g, angel) && !tapped(&g, bear));

    let mut g = pod(2);
    let foundry = ready(&mut g, 0, catalog::fabrication_foundry());
    let ring = ready(&mut g, 0, catalog::sol_ring());
    let juggernaut = ready(&mut g, 0, catalog::juggernaut());
    let back = bury(&mut g, 0, catalog::sol_ring());
    person(&mut g);
    g.perform_action(act(foundry, 1, Some(perm(back)))).unwrap();
    answer(&mut g, DecisionAnswer::Cards(vec![juggernaut]));
    drain_stack(&mut g);
    let ends = (exiled(&g, juggernaut), on_board(&g, ring), on_board(&g, back));
    assert_eq!(ends, (true, true, true), "{:?}", g.pending_decision.as_ref().map(|d| &d.decision));

    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let angel = ready(&mut g, 0, catalog::serra_angel());
    person(&mut g);
    let bolt = hand(&mut g, 0, catalog::soul_immolation());
    let cast = GameAction::CastSpell { card_id: bolt, target: None, additional_targets: vec![], mode: None, x_value: None };
    g.perform_action(cast).unwrap();
    let asked = g.pending_decision.as_ref().map(|d| d.decision.clone());
    assert!(matches!(asked, Some(Decision::ChooseAmount { max: 4, .. })), "{asked:?}");
    answer(&mut g, DecisionAnswer::Amount(2));
    answer(&mut g, DecisionAnswer::Cards(vec![angel]));
    drain_stack(&mut g);
    assert_eq!((count(&g, angel, M1), count(&g, bear, M1), life(&g, 1)), (2, 0, 18));

    let mut g = pod(2);
    let pod_ = ready(&mut g, 0, catalog::thermopod());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    person(&mut g);
    let _ = g.perform_action(act(pod_, 0, None));
    assert!(on_board(&g, bear) && on_board(&g, pod_));
}

/// CR 605.3a — a payment made for a seat spends lands before an altar's creatures, whichever came first.
#[test]
fn lands_pay_before_an_altar_does() {
    for altar in [catalog::ashnods_altar(), catalog::phyrexian_altar()] {
        let mut g = pod(2);
        let name = altar.name;
        ready(&mut g, 0, altar);
        let bear = ready(&mut g, 0, catalog::grizzly_bears());
        let lands = [ready(&mut g, 0, catalog::forest()), ready(&mut g, 0, catalog::forest())];
        g.players[0].mana_pool.empty();
        let card_id = hand(&mut g, 0, catalog::grizzly_bears());
        g.perform_action(GameAction::CastSpell { card_id, target: None, additional_targets: vec![], mode: None, x_value: None })
            .unwrap();
        assert!(on_board(&g, bear) && lands.iter().all(|&l| tapped(&g, l)), "{name}");
    }
}

// ── Creatures with an upkeep ────────────────────────────────────────────────

/// Farmstead gives the ability to the land: its controller's upkeep, mana and life.
#[test]
fn farmstead_pays_the_lands_controller() {
    let mut g = pod(2);
    let plains = ready(&mut g, 1, catalog::plains());
    cast(&mut g, catalog::farmstead(), &[perm(plains)]);
    for seat in [0, 1] {
        g.players[seat].mana_pool.empty();
        g.players[seat].mana_pool.add(Color::White, 2);
        script(&mut g, [yes()]);
        upkeep(&mut g, seat);
    }
    assert_eq!((life(&g, 0), life(&g, 1)), (20, 21));
}

#[test]
fn rogue_skycaptain_is_paid_or_leaves() {
    let mut g = pod(3);
    let rogue = ready(&mut g, 0, catalog::rogue_skycaptain());
    for owed in 1..=2u32 {
        g.players[0].mana_pool.add_colorless(2 * owed);
        script(&mut g, [yes()]);
        upkeep(&mut g, 0);
        assert_eq!(count(&g, rogue, CounterType::Wage), owed);
        assert_eq!(g.players[0].mana_pool.total(), 0, "{{2}} for each counter");
        assert_eq!(g.battlefield_find(rogue).unwrap().controller, 0);
    }
    upkeep(&mut g, 0);
    let c = g.battlefield_find(rogue).unwrap();
    assert!(c.controller != 0 && c.counter_count(CounterType::Wage) == 0);
}

#[test]
fn ebon_praetor_feeds_on_thralls() {
    let mut g = pod(2);
    let praetor = ready(&mut g, 0, catalog::ebon_praetor());
    let mut thrull = catalog::grizzly_bears();
    thrull.subtypes.creature_types = vec![CreatureType::Thrull];
    ready(&mut g, 0, thrull);
    upkeep(&mut g, 0);
    assert_eq!(pt(&g, praetor), (3, 3));
    assert!(activate(&mut g, praetor, 0, &[]), "the weakest creature pays, not the Praetor");
    assert_eq!(pt(&g, praetor), (6, 5));
    ready(&mut g, 0, catalog::grizzly_bears());
    assert!(!activate(&mut g, praetor, 0, &[]), "only once each turn");
}

#[test]
fn energy_vortex_taxes_one_opponent() {
    let mut g = pod(3);
    let v = enters(&mut g, 0, catalog::energy_vortex());
    let who = g.battlefield_find(v).unwrap().chosen_player.unwrap();
    assert_ne!(who, 0);
    assert!(!activate_x(&mut g, v, 0, &[], Some(2), None), "only during your upkeep");
    upkeep(&mut g, 0);
    assert!(activate_x(&mut g, v, 0, &[], Some(2), None));
    for seat in [1, 2] {
        upkeep(&mut g, seat);
        assert_eq!(life(&g, seat), if seat == who { 17 } else { 20 });
    }
    upkeep(&mut g, 0);
    assert_eq!(count(&g, v, CounterType::Vortex), 0);
}

/// The number of permanents is checked as it would trigger; the Lord goes to an opponent.
#[test]
fn chaos_lord_changes_sides_on_an_even_board() {
    for extra in [0, 1] {
        let mut g = pod(3);
        let lord = enters(&mut g, 0, catalog::chaos_lord());
        assert!(!has(&g, lord, Keyword::Haste), "it entered this turn");
        for _ in 0..extra {
            ready(&mut g, 1, catalog::island());
        }
        upkeep(&mut g, 0);
        assert_eq!(g.battlefield_find(lord).unwrap().controller != 0, extra == 1);
        g.turn_number += 1;
        assert!(has(&g, lord, Keyword::Haste));
    }
}

#[test]
fn lim_duls_paladin_unblocked_and_blocked() {
    let mut g = pod(3);
    let p = ready(&mut g, 0, catalog::lim_duls_paladin());
    let before = cards(&g, 0);
    hand(&mut g, 0, catalog::island());
    script(&mut g, [yes()]);
    upkeep(&mut g, 0);
    assert!(on_board(&g, p) && cards(&g, 0) == before);
    assert!(attack(&mut g, p, 2));
    combat(&mut g);
    assert_eq!((life(&g, 1), life(&g, 2)), (20, 16), "four life, no combat damage");
    upkeep(&mut g, 0);
    assert!(!on_board(&g, p) && cards(&g, 0) == before + 1);
    let p = ready(&mut g, 0, catalog::lim_duls_paladin());
    let wall = ready(&mut g, 1, catalog::grizzly_bears());
    g.step = TurnStep::PreCombatMain;
    assert!(attack(&mut g, p, 1) && block(&mut g, &[(wall, p)]));
    assert_eq!(pt(&g, p), (6, 6));
}

#[test]
fn gargantuan_gorilla_wants_a_forest() {
    let mut g = pod(2);
    let ape = ready(&mut g, 0, catalog::gargantuan_gorilla());
    ready(&mut g, 0, catalog::snow_covered_forest());
    script(&mut g, [yes()]);
    upkeep(&mut g, 0);
    assert!(on_board(&g, ape) && has(&g, ape, Keyword::Trample), "a snow Forest");
    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    assert!(activate(&mut g, ape, 0, &[perm(wurm)]));
    assert_eq!(g.battlefield_find(ape).unwrap().damage, 6, "it hits back");
    assert!(!on_board(&g, wurm));
    upkeep(&mut g, 0);
    assert!(!on_board(&g, ape) && life(&g, 0) == 13);
}

#[test]
fn phantasmal_sphere_leaves_its_size_behind() {
    let mut g = pod(3);
    let s = ready(&mut g, 0, catalog::phantasmal_sphere());
    g.players[0].mana_pool.add_colorless(1);
    script(&mut g, [yes()]);
    upkeep(&mut g, 0);
    assert_eq!(count(&g, s, P1), 1);
    g.battlefield_find_mut(s).unwrap().add_counters(P1, 2);
    script(&mut g, [DecisionAnswer::Target(Target::Player(2))]);
    destroy(&mut g, s);
    let orbs: Vec<_> = (1..3).flat_map(|p| tokens(&g, p)).collect();
    assert_eq!(orbs.len(), 1);
    assert_eq!(pt(&g, orbs[0]), (3, 3));
}

/// Its own turn's draw and the borrowed creature: random, hasty, gone at end step, exiled whatever happens.
#[test]
fn kheru_lich_lord_borrows_a_creature() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::kheru_lich_lord());
    let wurm = bury(&mut g, 0, catalog::craw_wurm());
    flood(&mut g, 0);
    script(&mut g, [yes()]);
    upkeep(&mut g, 0);
    assert!(on_board(&g, wurm) && has(&g, wurm, Keyword::Haste) && has(&g, wurm, Keyword::Flying));
    let mut other = g.clone();
    destroy(&mut other, wurm);
    assert!(exiled(&other, wurm));
    end_step(&mut g, 0);
    assert!(exiled(&g, wurm));
}

#[test]
fn maelstrom_djinn_vanishes_once_turned_up() {
    let mut g = pod(2);
    let d = hand(&mut g, 0, catalog::maelstrom_djinn());
    flood(&mut g, 0);
    g.perform_action(GameAction::CastFaceDown { card_id: d }).unwrap();
    drain_stack(&mut g);
    flood(&mut g, 0);
    g.perform_action(GameAction::TurnFaceUp { card_id: d }).unwrap();
    drain_stack(&mut g);
    assert_eq!(count(&g, d, CounterType::Time), 2);
    until(&mut g, 1, TurnStep::Upkeep);
    until(&mut g, 0, TurnStep::Draw);
    assert_eq!(count(&g, d, CounterType::Time), 1);
    until(&mut g, 1, TurnStep::Upkeep);
    until(&mut g, 0, TurnStep::Draw);
    assert!(!on_board(&g, d));
}

// ── Reanimation with strings ────────────────────────────────────────────────

/// "Sacrifice it when you lose control of this creature": leaving counts, and so does theft.
#[test]
fn seraph_and_the_vampire_lose_what_they_borrowed() {
    for borrower in [catalog::seraph as fn() -> CardDefinition, catalog::krovikan_vampire] {
        for stolen in [false, true] {
            let mut g = pod(3);
            let b = ready(&mut g, 0, borrower());
            let bear = ready(&mut g, 1, catalog::grizzly_bears());
            let other = ready(&mut g, 1, catalog::grizzly_bears());
            assert!(attack(&mut g, b, 1));
            if borrower().name == "Seraph" {
                let bite = Effect::DealDamageFrom {
                    source: Selector::This,
                    to: Selector::ExactObjects(vec![bear]),
                    amount: Value::Const(2),
                };
                resolve(&mut g, &bite, b, 0);
            } else {
                assert!(block(&mut g, &[(bear, b)]));
                combat(&mut g);
            }
            destroy(&mut g, other);
            assert!(in_graveyard(&g, 1, bear));
            end_step(&mut g, 0);
            assert!(on_board(&g, bear) && !on_board(&g, other), "{}", borrower().name);
            assert_eq!(g.battlefield_find(bear).unwrap().controller, 0);
            if stolen {
                steal(&mut g, b, 2);
                assert!(on_board(&g, b));
            } else {
                destroy(&mut g, b);
            }
            assert!(in_graveyard(&g, 1, bear), "{} stolen: {stolen}", borrower().name);
        }
    }
}

#[test]
fn loyal_cathar_returns_transformed() {
    let mut g = pod(2);
    let c = ready(&mut g, 0, catalog::loyal_cathar());
    destroy(&mut g, c);
    assert!(in_graveyard(&g, 0, c));
    end_step(&mut g, 1);
    let back = g.battlefield_find(c).unwrap();
    assert!(back.definition.name == "Unhallowed Cathar" && !back.tapped && back.transformed);
    assert!(has(&g, c, Keyword::CantBlock));
}

#[test]
fn dreams_of_the_dead_ask_for_upkeep() {
    let mut g = pod(2);
    let e = ready(&mut g, 0, catalog::dreams_of_the_dead());
    let green = bury(&mut g, 0, catalog::craw_wurm());
    let white = bury(&mut g, 0, catalog::savannah_lions());
    assert!(!activate(&mut g, e, 0, &[perm(green)]));
    assert!(activate(&mut g, e, 0, &[perm(white)]));
    assert!(on_board(&g, white));
    g.players[0].mana_pool.empty();
    until(&mut g, 1, TurnStep::Upkeep);
    until(&mut g, 0, TurnStep::Draw);
    assert!(exiled(&g, white), "the upkeep went unpaid, and it is exiled instead");
}

/// The Aura comes back on a creature that shares a type with the dead one, or not at all.
#[test]
fn reins_of_the_vinesteed_find_kin() {
    for kin in [true, false] {
        let mut g = pod(2);
        let bear = ready(&mut g, 0, catalog::grizzly_bears());
        let next = ready(&mut g, 0, if kin { catalog::grizzly_bears() } else { catalog::craw_wurm() });
        let aura = cast(&mut g, catalog::reins_of_the_vinesteed(), &[perm(bear)]);
        assert_eq!(pt(&g, bear), (4, 4));
        script(&mut g, [yes(), DecisionAnswer::Cards(vec![next])]);
        cast(&mut g, catalog::murder(), &[perm(bear)]);
        assert_eq!(g.battlefield_find(aura).and_then(|a| a.attached_to), kin.then_some(next));
        assert_eq!(in_graveyard(&g, 0, aura), !kin);
    }
}

/// It comes back attacking on your next turn, whomever you like.
#[test]
fn meandering_towershell_returns_next_turn() {
    let mut g = pod(2);
    let t = ready(&mut g, 0, catalog::meandering_towershell());
    assert!(attack(&mut g, t, 1));
    assert!(exiled(&g, t));
    combat(&mut g);
    assert_eq!(life(&g, 1), 20);
    until(&mut g, 1, TurnStep::Upkeep);
    until(&mut g, 0, TurnStep::DeclareAttackers);
    if g.battlefield_find(t).is_none() {
        g.perform_action(GameAction::DeclareAttackers(vec![])).unwrap();
        drain_stack(&mut g);
    }
    assert!(on_board(&g, t) && tapped(&g, t));
    combat(&mut g);
    assert_eq!(life(&g, 1), 15);
}

/// A discarded card buys it back when an opponent's creature card leaves their graveyard.
#[test]
fn erebos_titan_hears_an_opponents_graveyard() {
    let mut g = pod(2);
    let titan = ready(&mut g, 0, catalog::ereboss_titan());
    assert!(has(&g, titan, Keyword::Indestructible));
    ready(&mut g, 1, catalog::grizzly_bears());
    assert!(!has(&g, titan, Keyword::Indestructible));
    destroy(&mut g, titan);
    let (mine, theirs) = (bury(&mut g, 0, catalog::craw_wurm()), bury(&mut g, 1, catalog::craw_wurm()));
    hand(&mut g, 0, catalog::island());
    for (card, back) in [(mine, false), (theirs, true)] {
        script(&mut g, [yes()]);
        cast(&mut g, catalog::cremate(), &[perm(card)]);
        assert_eq!(in_hand(&g, 0, titan), back);
    }
}

// ── Combat ──────────────────────────────────────────────────────────────────

#[test]
fn gaze_of_pain_trades_the_hit_for_a_kill() {
    let mut g = pod(2);
    let wurm = ready(&mut g, 0, catalog::craw_wurm());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    cast(&mut g, catalog::gaze_of_pain(), &[]);
    script(&mut g, [yes()]);
    assert!(attack(&mut g, wurm, 1));
    while g.step != TurnStep::PostCombatMain {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    assert!(!on_board(&g, bear) && life(&g, 1) == 20);
}

/// Blocking puts four fungus counters on the attacker, which come off at its controller's upkeeps.
#[test]
fn mindbender_spores_hold_what_they_block() {
    let mut g = pod(2);
    let spores = ready(&mut g, 1, catalog::mindbender_spores());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    assert!(attack(&mut g, bear, 1) && block(&mut g, &[(spores, bear)]));
    assert_eq!(count(&g, bear, CounterType::Fungus), 4);
    combat(&mut g);
    until(&mut g, 1, TurnStep::Upkeep);
    until(&mut g, 0, TurnStep::Draw);
    assert!(tapped(&g, bear) && count(&g, bear, CounterType::Fungus) == 3);
}

#[test]
fn harsh_justice_reflects_the_attack() {
    let mut g = pod(3);
    let mut early = g.clone();
    let id = hand(&mut early, 0, catalog::harsh_justice());
    assert!(!cast_x(&mut early, id, &[], None, None));
    g.active_player_idx = 1;
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    assert!(attack_all(&mut g, &[(bear, 0), (wurm, 2)]));
    cast(&mut g, catalog::harsh_justice(), &[]);
    combat(&mut g);
    assert_eq!((life(&g, 0), life(&g, 1), life(&g, 2)), (18, 18, 14), "only what hit you");
}

#[test]
fn rally_pumps_blockers() {
    let mut g = pod(2);
    let (a, bl) = (ready(&mut g, 0, catalog::grizzly_bears()), ready(&mut g, 1, catalog::grizzly_bears()));
    assert!(attack(&mut g, a, 1) && block(&mut g, &[(bl, a)]));
    cast(&mut g, catalog::rally(), &[]);
    assert_eq!((pt(&g, a), pt(&g, bl)), ((2, 2), (3, 3)));
}

#[test]
fn heroism_silences_red_attackers() {
    let mut g = pod(2);
    g.active_player_idx = 1;
    let h = ready(&mut g, 0, catalog::heroism());
    let lion = ready(&mut g, 0, catalog::savannah_lions());
    let (red, green) = (ready(&mut g, 1, catalog::raging_goblin()), ready(&mut g, 1, catalog::grizzly_bears()));
    assert!(attack_all(&mut g, &[(red, 0), (green, 0)]));
    assert!(activate(&mut g, h, 0, &[]));
    assert!(!on_board(&g, lion));
    combat(&mut g);
    assert_eq!(life(&g, 0), 18);
}

#[test]
fn tidal_flats_sharpen_your_blockers() {
    let mut g = pod(2);
    let flats = ready(&mut g, 1, catalog::tidal_flats());
    let a = ready(&mut g, 0, catalog::grizzly_bears());
    let bl = ready(&mut g, 1, catalog::grizzly_bears());
    assert!(attack(&mut g, a, 1) && block(&mut g, &[(bl, a)]));
    flood(&mut g, 1);
    g.priority.player_with_priority = 1;
    g.perform_action(GameAction::ActivateAbility {
        card_id: flats,
        ability_index: 0,
        target: None,
        additional_targets: vec![],
        x_value: None,
        mode: None,
    })
    .unwrap();
    drain_stack(&mut g);
    assert!(has(&g, bl, Keyword::FirstStrike) && !has(&g, a, Keyword::FirstStrike));
}

/// A land for each black attacker.
#[test]
fn reclamation_charges_black_attackers() {
    let mut g = pod(2);
    ready(&mut g, 1, catalog::reclamation());
    let zombies = [0, 1].map(|_| ready(&mut g, 0, catalog::walking_corpse()));
    ready(&mut g, 0, catalog::island());
    assert!(!attack_all(&mut g.clone(), &zombies.map(|z| (z, 1))), "one land, two attackers");
    ready(&mut g, 0, catalog::island());
    assert!(attack_all(&mut g, &zombies.map(|z| (z, 1))));
    assert_eq!(named(&g, "Island"), 0);
}

#[test]
fn ogre_geargrabber_keeps_it_only_for_the_turn() {
    let mut g = pod(2);
    let ogre = ready(&mut g, 0, catalog::ogre_geargrabber());
    let axe = ready(&mut g, 1, catalog::bonesplitter());
    assert!(attack(&mut g, ogre, 1));
    assert_eq!(g.battlefield_find(axe).unwrap().attached_to, Some(ogre));
    assert_eq!(pt(&g, ogre), (6, 4));
    until(&mut g, 1, TurnStep::Upkeep);
    let axe = g.battlefield_find(axe).unwrap();
    assert!(axe.controller == 1 && axe.attached_to.is_none());
}

#[test]
fn stone_giant_throws_the_small() {
    let mut g = pod(2);
    let giant = ready(&mut g, 0, catalog::stone_giant());
    let wurm = ready(&mut g, 0, catalog::craw_wurm());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    assert!(!activate(&mut g, giant, 0, &[perm(wurm)]), "toughness 4 is not less than power 3");
    assert!(activate(&mut g, giant, 0, &[perm(bear)]));
    assert!(has(&g, bear, Keyword::Flying));
    end_step(&mut g, 0);
    assert!(!on_board(&g, bear));
}

/// The next 1 damage goes to the owner, and only the owner may ask; dying costs them half their life.
#[test]
fn personal_incarnation_hurts_its_owner() {
    let mut g = pod(2);
    let p = ready(&mut g, 0, catalog::personal_incarnation());
    assert!(activate(&mut g, p, 0, &[]));
    hit(&mut g, p);
    assert_eq!((life(&g, 0), g.battlefield_find(p).unwrap().damage), (19, 1));
    steal(&mut g, p, 1);
    assert!(activate(&mut g, p, 0, &[]), "still its owner's to use");
    g.priority.player_with_priority = 1;
    let theirs = GameAction::ActivateAbility {
        card_id: p,
        ability_index: 0,
        target: None,
        additional_targets: vec![],
        x_value: None,
        mode: None,
    };
    assert!(g.perform_action(theirs).is_err());
    destroy(&mut g, p);
    assert_eq!((life(&g, 0), life(&g, 1)), (9, 20));
}

// ── Lands and enchantments ──────────────────────────────────────────────────

#[test]
fn natures_wrath_answers_blue_and_black() {
    let mut g = pod(3);
    ready(&mut g, 0, catalog::natures_wrath());
    let old = ready(&mut g, 1, catalog::island());
    let forest = enters(&mut g, 1, catalog::forest());
    assert!(on_board(&g, old) && on_board(&g, forest));
    enters(&mut g, 1, catalog::island());
    assert_eq!(named(&g, "Island"), 1);
    enters(&mut g, 2, catalog::walking_corpse());
    assert_eq!(named(&g, "Walking Corpse"), 0);
}

#[test]
fn thelons_chant_punishes_swamps() {
    let mut g = pod(3);
    ready(&mut g, 0, catalog::thelons_chant());
    enters(&mut g, 1, catalog::swamp());
    assert_eq!(life(&g, 1), 17, "no creature to weaken");
    let wurm = ready(&mut g, 2, catalog::craw_wurm());
    script(&mut g, [yes()]);
    enters(&mut g, 2, catalog::swamp());
    assert_eq!((life(&g, 2), count(&g, wurm, M1)), (20, 1));
}

/// Each player untaps their own blue creatures, at {U} apiece.
#[test]
fn thelons_curse_and_magnetic_mountain_hold_blue_creatures() {
    for (def, toll) in [(catalog::thelons_curse as fn() -> CardDefinition, 1), (catalog::magnetic_mountain, 4)] {
        let mut g = pod(2);
        let first = ready(&mut g, 0, catalog::fugitive_wizard());
        ready(&mut g, 0, def());
        let wiz = ready(&mut g, 1, catalog::fugitive_wizard());
        for id in [first, wiz] {
            g.battlefield_find_mut(id).unwrap().tapped = true;
        }
        until(&mut g, 1, TurnStep::Upkeep);
        assert!(tapped(&g, wiz), "{}", def().name);
        g.players[1].mana_pool.add(Color::Blue, toll);
        script(&mut g, [yes()]);
        upkeep(&mut g, 1);
        assert!(!tapped(&g, wiz) && tapped(&g, first), "{}: your own only", def().name);
    }
}

/// "Lands you control don't untap" binds its controller's lands, not everyone's (CR 502.3 / 109.5).
#[test]
fn cr_502_3_an_untap_static_reads_its_own_controller() {
    let mut g = pod(2);
    let lands = [0, 1].map(|s| ready(&mut g, s, catalog::island()));
    ready(&mut g, 0, catalog::strixhaven_stasis_glyph_b160());
    for id in lands {
        g.battlefield_find_mut(id).unwrap().tapped = true;
    }
    until(&mut g, 1, TurnStep::Upkeep);
    assert!(!tapped(&g, lands[1]), "the other player's lands untap");
    until(&mut g, 0, TurnStep::Upkeep);
    assert!(tapped(&g, lands[0]));
}

/// The chosen creature type is the Ruins' own choice, read wherever the creature sits.
#[test]
fn an_zerrin_ruins_holds_the_chosen_type() {
    let mut g = pod(2);
    let ruins = ready(&mut g, 0, catalog::an_zerrin_ruins());
    g.battlefield_find_mut(ruins).unwrap().chosen_creature_type = Some(CreatureType::Bear);
    let (bear, wurm) = (ready(&mut g, 1, catalog::grizzly_bears()), ready(&mut g, 1, catalog::craw_wurm()));
    for id in [bear, wurm] {
        g.battlefield_find_mut(id).unwrap().tapped = true;
    }
    until(&mut g, 1, TurnStep::Upkeep);
    assert_eq!((tapped(&g, bear), tapped(&g, wurm)), (true, false));
}

#[test]
fn kudzu_moves_on() {
    let mut g = pod(2);
    let land = ready(&mut g, 1, catalog::forest());
    let next = ready(&mut g, 0, catalog::island());
    let kudzu = cast(&mut g, catalog::kudzu(), &[perm(land)]);
    script(&mut g, [DecisionAnswer::Cards(vec![next])]);
    g.priority.player_with_priority = 1;
    g.perform_action(GameAction::ActivateAbility {
        card_id: land,
        ability_index: 0,
        target: None,
        additional_targets: vec![],
        x_value: None,
        mode: None,
    })
    .unwrap();
    drain_stack(&mut g);
    assert!(!on_board(&g, land));
    assert_eq!(g.battlefield_find(kudzu).and_then(|k| k.attached_to), Some(next));
}

#[test]
fn sheltered_valley_stands_alone() {
    let mut g = pod(2);
    let old = ready(&mut g, 0, catalog::sheltered_valley());
    let theirs = ready(&mut g, 1, catalog::sheltered_valley());
    let new = enters(&mut g, 0, catalog::sheltered_valley());
    assert!(!on_board(&g, old) && on_board(&g, theirs) && on_board(&g, new));
    upkeep(&mut g, 0);
    assert_eq!(life(&g, 0), 21);
    for _ in 0..3 {
        ready(&mut g, 0, catalog::island());
    }
    upkeep(&mut g, 0);
    assert_eq!(life(&g, 0), 21);
}

/// Two damage at the host's controller's upkeep, less what they pay.
#[test]
fn power_leak_and_errant_minion_can_be_paid_off() {
    for leak in [catalog::power_leak as fn() -> CardDefinition, catalog::errant_minion] {
        let mut g = pod(3);
        let host = if leak().name == "Power Leak" { catalog::reclamation() } else { catalog::craw_wurm() };
        let host = ready(&mut g, 1, host);
        cast(&mut g, leak(), &[perm(host)]);
        upkeep(&mut g, 0);
        upkeep(&mut g, 1);
        assert_eq!((life(&g, 0), life(&g, 1)), (20, 18), "{}", leak().name);
        g.players[1].mana_pool.add_colorless(1);
        script(&mut g, [DecisionAnswer::Amount(1)]);
        upkeep(&mut g, 1);
        assert_eq!(life(&g, 1), 17, "{}", leak().name);
    }
}

/// As it enters your life goes; you live at zero until damage outruns your permanents.
#[test]
fn lich_lives_on_permanents() {
    let mut g = pod(3);
    let lich = cast(&mut g, catalog::lich(), &[]);
    assert!(life(&g, 0) == 0 && g.players[0].is_alive());
    let before = cards(&g, 0);
    cast(&mut g, catalog::healing_salve(), &[Target::Player(0)]);
    assert_eq!(cards(&g, 0), before + 3, "three cards instead of three life");
    for _ in 0..3 {
        ready(&mut g, 0, catalog::island());
    }
    script(&mut g, []);
    cast(&mut g, catalog::shock(), &[Target::Player(0)]);
    assert!(g.players[0].is_alive());
    assert_eq!(g.battlefield.iter().filter(|c| c.controller == 0).count(), 2);
    if on_board(&g, lich) {
        cast(&mut g, catalog::lightning_bolt(), &[Target::Player(0)]);
    }
    assert!(!g.players[0].is_alive());
}

#[test]
fn soulcipher_board_counts_buried_creatures() {
    let mut g = pod(2);
    let board = enters(&mut g, 0, catalog::soulcipher_board());
    assert_eq!(count(&g, board, CounterType::Omen), 3);
    for k in 0..3 {
        let bear = g.add_card_to_library(0, catalog::grizzly_bears());
        let lib = &mut g.players[0].library;
        let c = lib.iter().position(|c| c.id == bear).unwrap();
        let c = lib.remove(c);
        lib.insert(0, c);
        g.battlefield_find_mut(board).unwrap().tapped = false;
        script(&mut g, [DecisionAnswer::Cards(vec![bear])]);
        assert!(activate(&mut g, board, 0, &[]));
        assert!(in_graveyard(&g, 0, bear), "activation {k}");
    }
    assert_eq!(g.battlefield_find(board).unwrap().definition.name, "Cipherbound Spirit");
    assert!(pt(&g, board) == (3, 2) && has(&g, board, Keyword::Flying));
}

#[test]
fn shapeshifters_marrow_becomes_what_it_buries() {
    let mut g = pod(3);
    let m = ready(&mut g, 0, catalog::shapeshifters_marrow());
    upkeep(&mut g, 0);
    upkeep(&mut g, 1);
    assert_eq!(g.battlefield_find(m).unwrap().definition.name, "Shapeshifter's Marrow", "an Island stays put");
    let wurm = g.add_card_to_library(2, catalog::craw_wurm());
    g.players[2].library.rotate_right(1);
    upkeep(&mut g, 2);
    assert!(in_graveyard(&g, 2, wurm));
    assert_eq!(pt(&g, m), (6, 4));
}

#[test]
fn essence_of_the_wild_makes_more_of_itself() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::essence_of_the_wild());
    let mine = cast(&mut g, catalog::grizzly_bears(), &[]);
    let theirs = enters(&mut g, 1, catalog::grizzly_bears());
    assert_eq!((pt(&g, mine), pt(&g, theirs)), ((6, 6), (2, 2)));
}

// ── Artifacts ───────────────────────────────────────────────────────────────

#[test]
fn haunted_plate_mail_walks_alone() {
    let mut g = pod(2);
    let mail = ready(&mut g, 0, catalog::haunted_plate_mail());
    assert!(activate(&mut g, mail, 0, &[]));
    assert_eq!(pt(&g, mail), (4, 4));
    assert!(!activate(&mut g, mail, 0, &[]), "it is a creature you control now");
    until(&mut g, 1, TurnStep::Upkeep);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    g.battlefield_find_mut(mail).unwrap().attached_to = Some(bear);
    assert_eq!(pt(&g, bear), (6, 6));
    assert!(!activate(&mut g, mail, 0, &[]));
}

#[test]
fn twinning_glass_repeats_a_name() {
    let mut g = pod(2);
    let glass = ready(&mut g, 0, catalog::twinning_glass());
    let second = hand(&mut g, 0, catalog::grizzly_bears());
    script(&mut g, [DecisionAnswer::Cards(vec![second]), yes()]);
    assert!(activate(&mut g, glass, 0, &[]));
    assert!(in_hand(&g, 0, second), "no Bears cast this turn");
    g.battlefield_find_mut(glass).unwrap().tapped = false;
    cast(&mut g, catalog::grizzly_bears(), &[]);
    script(&mut g, [DecisionAnswer::Cards(vec![second]), yes()]);
    assert!(activate(&mut g, glass, 0, &[]));
    assert!(on_board(&g, second));
}

#[test]
fn foraging_wickermaw_wears_its_mana() {
    let mut g = pod(2);
    let w = ready(&mut g, 0, catalog::foraging_wickermaw());
    script(&mut g, [DecisionAnswer::Color(Color::Green)]);
    g.players[0].mana_pool.add_colorless(1);
    let tap = GameAction::ActivateAbility {
        card_id: w,
        ability_index: 0,
        target: None,
        additional_targets: vec![],
        x_value: None,
        mode: None,
    };
    g.perform_action(tap.clone()).unwrap();
    assert_eq!(g.players[0].mana_pool.amount(Color::Green), 1);
    assert_eq!(g.computed_permanent(w).unwrap().colors.to_vec(), vec![Color::Green]);
    g.players[0].mana_pool.add_colorless(1);
    assert!(g.perform_action(tap).is_err(), "once each turn");
}

#[test]
fn ashnods_cylix_keeps_one_of_three() {
    let mut g = pod(2);
    let cylix = ready(&mut g, 0, catalog::ashnods_cylix());
    let lib = g.players[1].library.len();
    assert!(activate(&mut g, cylix, 0, &[Target::Player(1)]));
    assert_eq!((g.players[1].library.len(), g.exile.len(), cards(&g, 1)), (lib - 2, 2, 0));
}

#[test]
fn jesters_mask_rebuilds_a_hand() {
    let mut g = pod(2);
    let mask = enters(&mut g, 0, catalog::jesters_mask());
    assert!(tapped(&g, mask));
    g.battlefield_find_mut(mask).unwrap().tapped = false;
    for _ in 0..3 {
        hand(&mut g, 1, catalog::craw_wurm());
    }
    let lib = g.players[1].library.len();
    assert!(activate(&mut g, mask, 0, &[Target::Player(1)]));
    assert!(!on_board(&g, mask));
    assert_eq!((cards(&g, 1), g.players[1].library.len()), (3, lib));
}

#[test]
fn bison_whistle_reads_the_top_card() {
    for (top, answers, place) in [
        (catalog::grizzly_bears as fn() -> CardDefinition, vec![yes()], "hand"),
        (catalog::sol_ring, vec![yes()], "graveyard"),
        (catalog::sol_ring, vec![DecisionAnswer::Bool(false)], "library"),
    ] {
        let mut g = pod(2);
        let whistle = ready(&mut g, 0, catalog::bison_whistle());
        let id = g.add_card_to_library(0, top());
        g.players[0].library.rotate_right(1);
        script(&mut g, answers);
        assert!(activate(&mut g, whistle, 0, &[]));
        let at = if in_hand(&g, 0, id) {
            "hand"
        } else if in_graveyard(&g, 0, id) {
            "graveyard"
        } else {
            "library"
        };
        assert_eq!(at, place, "{}", top().name);
    }
    let mut g = pod(2);
    let whistle = ready(&mut g, 0, catalog::bison_whistle());
    let mut bison = catalog::craw_wurm();
    bison.subtypes.creature_types = vec![CreatureType::Bison];
    let id = g.add_card_to_library(0, bison);
    g.players[0].library.rotate_right(1);
    script(&mut g, [yes()]);
    assert!(activate(&mut g, whistle, 0, &[]));
    assert!(on_board(&g, id));
}

/// Runes cost {1}, and the Crown fetches one onto itself.
#[test]
fn rune_champions_and_crowns() {
    let mut g = pod(2);
    let rune = g.add_card_to_library(0, catalog::rune_of_might());
    script(&mut g, [yes(), DecisionAnswer::Search(Some(rune)), DecisionAnswer::Search(Some(rune))]);
    enters(&mut g, 0, catalog::runeforge_champion());
    assert!(in_hand(&g, 0, rune));
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    g.players[0].mana_pool.empty();
    g.players[0].mana_pool.add_colorless(1);
    g.perform_action(GameAction::CastSpellAlternative {
        card_id: rune,
        pitch_card: None,
        target: Some(perm(bear)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .unwrap();
    let mut g = pod(2);
    let rune = bury(&mut g, 0, catalog::rune_of_might());
    script(&mut g, [yes(), DecisionAnswer::Search(Some(rune)), DecisionAnswer::Search(Some(rune))]);
    let crown = enters(&mut g, 0, catalog::runed_crown());
    assert_eq!(g.battlefield_find(rune).and_then(|r| r.attached_to), Some(crown));
}

// ── Spells ──────────────────────────────────────────────────────────────────

/// Six orders to choose from; each player gives up one, two and three.
#[test]
fn rite_of_ruin_takes_one_two_three() {
    let mut g = pod(3);
    for seat in 0..3 {
        for _ in 0..4 {
            for def in [catalog::sol_ring(), catalog::grizzly_bears(), catalog::island()] {
                ready(&mut g, seat, def);
            }
        }
    }
    script(&mut g, [DecisionAnswer::Mode(5)]);
    cast(&mut g, catalog::rite_of_ruin(), &[]);
    let left = ["Sol Ring", "Grizzly Bears", "Island"].map(|k| named(&g, k));
    assert!([[3, 6, 9], [9, 6, 3]].contains(&left), "{left:?}");
}

#[test]
fn temporal_firestorm_spares_one_per_kick() {
    for kicks in [0, 1, 2] {
        let mut g = pod(2);
        let mine = [0, 1, 2].map(|_| ready(&mut g, 0, catalog::craw_wurm()));
        let theirs = ready(&mut g, 1, catalog::craw_wurm());
        script(&mut g, [DecisionAnswer::Cards(mine[..kicks].to_vec())]);
        let id = hand(&mut g, 0, catalog::temporal_firestorm());
        flood(&mut g, 0);
        g.perform_action(GameAction::CastSpellKickers {
            card_id: id,
            kickers: (0..kicks as u8).collect(),
            target: None,
            additional_targets: vec![],
            mode: None,
            x_value: None,
        })
        .unwrap();
        drain_stack(&mut g);
        assert!(!on_board(&g, theirs));
        assert_eq!(g.phased_out.len(), kicks);
        assert!(mine.iter().all(|&m| !on_board(&g, m)));
    }
}

/// The countered spell's controller digs for theirs and may cast it.
#[test]
fn spellshift_gives_another_spell() {
    let mut g = pod(2);
    let bolt = g.add_card_to_library(1, catalog::lightning_bolt());
    let shock = hand(&mut g, 1, catalog::shock());
    flood(&mut g, 1);
    g.priority.player_with_priority = 1;
    g.perform_action(GameAction::CastSpell {
        card_id: shock,
        target: Some(Target::Player(0)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .unwrap();
    script(&mut g, [DecisionAnswer::Cards(vec![bolt]), DecisionAnswer::Target(Target::Player(0))]);
    cast(&mut g, catalog::spellshift(), &[perm(shock)]);
    assert!(in_graveyard(&g, 1, shock) && in_graveyard(&g, 1, bolt));
    assert_eq!(life(&g, 0), 17);
}

/// Its controller pays life equal to its toughness, or it dies past regeneration.
#[test]
fn essence_vortex_asks_the_creatures_controller() {
    for pays in [true, false] {
        let mut g = pod(2);
        let wurm = ready(&mut g, 1, catalog::craw_wurm());
        script(&mut g, [DecisionAnswer::Bool(pays)]);
        cast(&mut g, catalog::essence_vortex(), &[perm(wurm)]);
        assert_eq!((on_board(&g, wurm), life(&g, 1)), (pays, if pays { 16 } else { 20 }));
    }
}

#[test]
fn grind_then_dust() {
    let mut g = pod(2);
    let wurms = [0, 1, 2].map(|_| ready(&mut g, 1, catalog::craw_wurm()));
    let card = cast(&mut g, catalog::grind(), &[perm(wurms[0]), perm(wurms[1])]);
    assert_eq!(wurms.map(|w| count(&g, w, M1)), [1, 1, 0]);
    flood(&mut g, 0);
    let dust = |t: Vec<CardId>| GameAction::CastAftermath {
        card_id: card,
        target: t.first().map(|&i| perm(i)),
        additional_targets: t.iter().skip(1).map(|&i| perm(i)).collect(),
        mode: None,
        x_value: None,
    };
    assert!(g.clone().perform_action(dust(vec![wurms[2]])).is_err());
    g.perform_action(dust(vec![wurms[0], wurms[1]])).unwrap();
    drain_stack(&mut g);
    assert_eq!(wurms.map(|w| exiled(&g, w)), [true, true, false]);
}

/// Only a God's name is hunted through the hand.
#[test]
fn hour_of_glory_exiles_the_gods_name() {
    for god in [true, false] {
        let mut g = pod(2);
        let def = || {
            let mut d = catalog::craw_wurm();
            if god {
                d.subtypes.creature_types = vec![CreatureType::God];
            }
            d
        };
        let victim = ready(&mut g, 1, def());
        let held = hand(&mut g, 1, def());
        let other = hand(&mut g, 1, catalog::grizzly_bears());
        cast(&mut g, catalog::hour_of_glory(), &[perm(victim)]);
        assert!(exiled(&g, victim) && in_hand(&g, 1, other));
        assert_eq!(exiled(&g, held), god);
    }
}

#[test]
fn legions_end_takes_the_name_from_one_player() {
    let mut g = pod(3);
    let bears: Vec<_> = (0..2).map(|_| ready(&mut g, 1, catalog::grizzly_bears())).collect();
    let spared = [ready(&mut g, 0, catalog::grizzly_bears()), ready(&mut g, 2, catalog::grizzly_bears())];
    let (held, dead) = (hand(&mut g, 1, catalog::grizzly_bears()), bury(&mut g, 1, catalog::grizzly_bears()));
    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    assert!(!legal(&g, catalog::legions_end(), &[perm(wurm)]));
    cast(&mut g, catalog::legions_end(), &[perm(bears[0])]);
    assert!(bears.iter().chain([&held, &dead]).all(|&b| exiled(&g, b)));
    assert!(spared.iter().all(|&s| on_board(&g, s)));
}

#[test]
fn lammastide_weave_names_a_card() {
    for (name, gained) in [("Craw Wurm", 6), ("Island", 0)] {
        let mut g = pod(2);
        g.add_card_to_library(1, catalog::craw_wurm());
        g.players[1].library.rotate_right(1);
        script(&mut g, [DecisionAnswer::NamedCard(name.into())]);
        let before = cards(&g, 0);
        cast(&mut g, catalog::lammastide_weave(), &[Target::Player(1)]);
        assert_eq!((life(&g, 0), cards(&g, 0)), (20 + gained, before + 1), "{name}");
    }
}

/// Three damage a copy in hand; every zone is searched.
#[test]
fn thought_hemorrhage_and_unmoored_ego() {
    for (def, damage, drawn) in
        [(catalog::thought_hemorrhage as fn() -> CardDefinition, 6, 0), (catalog::unmoored_ego, 0, 2)]
    {
        let mut g = pod(2);
        let copies = [
            hand(&mut g, 1, catalog::craw_wurm()),
            hand(&mut g, 1, catalog::craw_wurm()),
            bury(&mut g, 1, catalog::craw_wurm()),
            g.add_card_to_library(1, catalog::craw_wurm()),
        ];
        script(&mut g, [DecisionAnswer::NamedCard("Craw Wurm".into())]);
        cast(&mut g, def(), &[Target::Player(1)]);
        assert!(copies.iter().all(|&c| exiled(&g, c)), "{}", def().name);
        assert_eq!((life(&g, 1), cards(&g, 1)), (20 - damage, drawn), "{}", def().name);
    }
}

#[test]
fn spoils_of_the_hunt_hits_with_your_creature() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    cast(&mut g, catalog::spoils_of_the_hunt(), &[perm(bear), perm(wurm)]);
    assert_eq!((g.battlefield_find(wurm).unwrap().damage, pt(&g, bear)), (2, (2, 2)), "no Treasure was spent");
}

/// The nonland card deals its mana value and is drawn out of the reveal.
#[test]
fn explosive_revelation_keeps_the_card() {
    let mut g = pod(2);
    let wurm = g.add_card_to_library(0, catalog::craw_wurm());
    let lib = g.players[0].library.len();
    cast(&mut g, catalog::explosive_revelation(), &[Target::Player(1)]);
    assert_eq!((life(&g, 1), in_hand(&g, 0, wurm), g.players[0].library.len()), (14, true, lib - 1));
}

/// X divided by how many there are, rounded down.
#[test]
fn dwarven_catapult_spreads_its_stones() {
    let mut g = pod(3);
    let wurms = [0, 1].map(|_| ready(&mut g, 1, catalog::craw_wurm()));
    let spared = ready(&mut g, 2, catalog::craw_wurm());
    let id = hand(&mut g, 0, catalog::dwarven_catapult());
    assert!(cast_x(&mut g, id, &[Target::Player(1)], Some(7), None));
    assert_eq!(wurms.map(|w| g.battlefield_find(w).unwrap().damage), [3, 3]);
    assert_eq!(g.battlefield_find(spared).unwrap().damage, 0);
}

#[test]
fn stench_of_evil_bills_each_plains() {
    let mut g = pod(3);
    for (seat, plains) in [(1, 2), (2, 1)] {
        for _ in 0..plains {
            ready(&mut g, seat, catalog::plains());
        }
    }
    let island = ready(&mut g, 1, catalog::island());
    cast(&mut g, catalog::stench_of_evil(), &[]);
    assert!(named(&g, "Plains") == 0 && on_board(&g, island));
    assert_eq!((life(&g, 0), life(&g, 1), life(&g, 2)), (20, 18, 19));
}

// ── Creatures that do something as they enter, attack or tap ────────────────

#[test]
fn voltaic_visionary_turns_on_the_card_it_exiled() {
    let mut g = pod(2);
    let v = ready(&mut g, 0, catalog::voltaic_visionary());
    let shock = g.add_card_to_library(0, catalog::shock());
    g.players[0].library.rotate_right(1);
    assert!(activate(&mut g, v, 0, &[]));
    assert!(life(&g, 0) == 18 && exiled(&g, shock));
    cast(&mut g, catalog::shock(), &[Target::Player(1)]);
    assert!(!g.battlefield_find(v).unwrap().transformed, "another card");
    flood(&mut g, 0);
    g.perform_action(GameAction::CastFromZoneWithoutPaying {
        card_id: shock,
        target: Some(Target::Player(1)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .unwrap();
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(v).unwrap().definition.name, "Volt-Charged Berserker");
}

#[test]
fn azra_bladeseeker_rummages() {
    let mut g = pod(2);
    let junk = hand(&mut g, 0, catalog::craw_wurm());
    script(&mut g, [yes()]);
    enters(&mut g, 0, catalog::azra_bladeseeker());
    assert!(in_graveyard(&g, 0, junk) && cards(&g, 0) == 1);
}

/// All of the target's Auras move to another permanent of the same controller.
#[test]
fn glamer_spinners_carry_the_auras() {
    let mut g = pod(3);
    let (from, to) = (ready(&mut g, 1, catalog::grizzly_bears()), ready(&mut g, 1, catalog::craw_wurm()));
    let foreign = ready(&mut g, 2, catalog::craw_wurm());
    let auras = [0, 1].map(|_| cast(&mut g, catalog::holy_strength(), &[perm(from)]));
    let spinners = ready(&mut g, 0, catalog::glamer_spinners());
    let enters = catalog::glamer_spinners().triggered_abilities.remove(0).effect;
    script(&mut g, [DecisionAnswer::Cards(vec![to])]);
    let ctx = EffectContext::for_ability(spinners, 0, Some(perm(from)));
    g.resolve_effect(&enters, &ctx).unwrap();
    assert!(auras.iter().all(|&a| g.battlefield_find(a).unwrap().attached_to == Some(to)));
    script(&mut g, [DecisionAnswer::Cards(vec![foreign])]);
    let _ = g.resolve_effect(&enters, &EffectContext::for_ability(spinners, 0, Some(perm(to))));
    assert!(auras.iter().all(|&a| g.battlefield_find(a).unwrap().attached_to != Some(foreign)), "same controller only");
}

/// Black cards in hand cap the targets, all from one graveyard.
#[test]
fn martyr_of_bones_empties_one_graveyard() {
    let mut g = pod(3);
    let m = ready(&mut g, 0, catalog::martyr_of_bones());
    for _ in 0..2 {
        hand(&mut g, 0, catalog::walking_corpse());
    }
    let dead: Vec<_> = (0..3).map(|_| bury(&mut g, 1, catalog::grizzly_bears())).collect();
    let other = bury(&mut g, 2, catalog::grizzly_bears());
    let all = |ids: &[CardId]| ids.iter().map(|&i| perm(i)).collect::<Vec<_>>();
    assert!(!activate(&mut g.clone(), m, 0, &all(&[dead[0], other])), "two graveyards");
    assert!(activate(&mut g, m, 0, &all(&dead[..2])));
    assert!(exiled(&g, dead[0]) && exiled(&g, dead[1]) && !exiled(&g, dead[2]));
}

#[test]
fn venerated_teacher_levels_the_levelers() {
    let mut g = pod(2);
    let student = ready(&mut g, 0, catalog::student_of_warfare());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let theirs = ready(&mut g, 1, catalog::student_of_warfare());
    enters(&mut g, 0, catalog::venerated_teacher());
    assert_eq!([student, bear, theirs].map(|c| count(&g, c, CounterType::Level)), [2, 0, 0]);
}

/// A basic of a type you lack, and an Insect as big as your domain.
#[test]
fn hiveheart_shaman_widens_the_domain() {
    let mut g = pod(2);
    let s = ready(&mut g, 0, catalog::hiveheart_shaman());
    ready(&mut g, 0, catalog::island());
    let forest = g.add_card_to_library(0, catalog::forest());
    script(&mut g, [yes(), DecisionAnswer::Search(Some(forest))]);
    assert!(attack(&mut g, s, 1));
    assert!(on_board(&g, forest));
    g.step = TurnStep::PostCombatMain;
    assert!(activate(&mut g, s, 0, &[]));
    assert_eq!(pt(&g, tokens(&g, 0)[0]), (3, 3));
}

/// Playable on any turn you attacked with it, not before.
#[test]
fn goblin_researcher_unlocks_by_attacking() {
    let mut g = pod(2);
    let gob = enters(&mut g, 0, catalog::goblin_researcher());
    let card = g.exile.last().unwrap().id;
    let play = GameAction::PlayLand(card);
    assert!(g.clone().perform_action(play.clone()).is_err());
    g.clear_sickness(gob);
    assert!(attack(&mut g, gob, 1));
    combat(&mut g);
    g.perform_action(play).unwrap();
}

#[test]
fn memory_vampire_collects_evidence() {
    let mut g = pod(3);
    let v = ready(&mut g, 0, catalog::memory_vampire());
    for _ in 0..2 {
        bury(&mut g, 0, catalog::craw_wurm());
    }
    let prize = bury(&mut g, 1, catalog::grizzly_bears());
    let lib = [1, 2].map(|s| g.players[s].library.len());
    script(
        &mut g,
        [yes(), yes(), yes()],
    );
    assert!(attack(&mut g, v, 1));
    combat(&mut g);
    assert_eq!(g.players[1].library.len(), lib[0] - 4);
    assert!(on_board(&g, prize) && g.battlefield_find(prize).unwrap().controller == 0);
}

/// 5/1 or 1/5, chosen as it enters and again as it is turned face up.
#[test]
fn aquamorph_entity_chooses_its_shape() {
    let mut g = pod(2);
    script(&mut g, [DecisionAnswer::Mode(1)]);
    let up = cast(&mut g, catalog::aquamorph_entity(), &[]);
    assert_eq!(pt(&g, up), (1, 5));
    let down = hand(&mut g, 0, catalog::aquamorph_entity());
    flood(&mut g, 0);
    g.perform_action(GameAction::CastFaceDown { card_id: down }).unwrap();
    drain_stack(&mut g);
    assert_eq!(pt(&g, down), (2, 2));
    script(&mut g, [DecisionAnswer::Mode(0)]);
    flood(&mut g, 0);
    g.perform_action(GameAction::TurnFaceUp { card_id: down }).unwrap();
    drain_stack(&mut g);
    assert_eq!(pt(&g, down), (5, 1));
}

/// 0/1 until your next upkeep, then a +1/+1 counter; only a creature you cast this turn.
#[test]
fn cycle_of_life_rests_a_new_creature() {
    let mut g = pod(2);
    let e = ready(&mut g, 0, catalog::cycle_of_life());
    let old = ready(&mut g, 0, catalog::craw_wurm());
    assert!(!activate(&mut g, e, 0, &[perm(old)]));
    let new = cast(&mut g, catalog::craw_wurm(), &[]);
    assert!(activate(&mut g, e, 0, &[perm(new)]));
    assert!(in_hand(&g, 0, e) && pt(&g, new) == (0, 1));
    until(&mut g, 1, TurnStep::Upkeep);
    assert_eq!(pt(&g, new), (0, 1));
    until(&mut g, 0, TurnStep::Draw);
    assert_eq!(pt(&g, new), (7, 5));
}

// ── Rules the cards above turned up ─────────────────────────────────────────

/// CR 702.56a — a spell without replicate has no replicate cost to pay, so it can't be copied for nothing.
#[test]
fn cr_702_56a_only_a_spell_with_replicate_replicates() {
    let mut g = pod(2);
    let bolt = hand(&mut g, 0, catalog::lightning_bolt());
    flood(&mut g, 0);
    let free = GameAction::CastSpellReplicate {
        card_id: bolt,
        times: 3,
        target: Some(Target::Player(1)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    };
    assert!(g.perform_action(free).is_err());
    assert!(in_hand(&g, 0, bolt) && g.stack.is_empty());
}

/// CR 109.5 — "lands you control are every basic land type" is its controller's lands: a count of Swamps
/// taken for another player's creature doesn't reach their Island through it.
#[test]
fn cr_109_5_a_land_type_grant_stops_at_its_controller() {
    for (dryads, swamps) in [(1, 1), (0, 2)] {
        let mut g = pod(2);
        let leeches = ready(&mut g, 0, catalog::swamp());
        ready(&mut g, 0, catalog::island());
        ready(&mut g, dryads, catalog::dryad_of_the_ilysian_grove());
        g.battlefield_find_mut(leeches).unwrap().tapped = true;
        let leeches = ready(&mut g, 0, catalog::squelching_leeches());
        assert_eq!(pt(&g, leeches), (swamps, swamps), "seat {dryads} controls the Dryad");
    }
}

/// The first spell on your own turn is free, for every player, under anyone's Weftwalking.
#[test]
fn weftwalking_frees_everyones_first_spell() {
    let mut g = pod(3);
    ready(&mut g, 0, catalog::weftwalking());
    let free = |g: &mut GameState, seat: usize| {
        let id = hand(g, seat, catalog::grizzly_bears());
        g.priority.player_with_priority = seat;
        let ok = g
            .perform_action(GameAction::CastSpellAlternative {
                card_id: id,
                pitch_card: None,
                target: None,
                additional_targets: vec![],
                mode: None,
                x_value: None,
            })
            .is_ok();
        drain_stack(g);
        ok
    };
    g.active_player_idx = 1;
    assert!(free(&mut g, 1));
    assert!(!free(&mut g, 1), "only the first");
    assert!(!free(&mut g, 2) && !free(&mut g, 0), "only on their own turn");
}

/// Its controller buys the turn off with three graveyard cards, and nobody else can.
#[test]
fn lost_in_thought_can_be_bought_off() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let aura = ready(&mut g, 1, catalog::lost_in_thought());
    g.battlefield_find_mut(aura).unwrap().attached_to = Some(bear);
    assert!(!attack(&mut g.clone(), bear, 1));
    for _ in 0..2 {
        bury(&mut g, 0, catalog::island());
    }
    assert!(!activate(&mut g, aura, 0, &[]), "two cards are not three");
    bury(&mut g, 0, catalog::island());
    assert!(activate(&mut g, aura, 0, &[]));
    assert_eq!(g.exile.len(), 3);
    assert!(attack(&mut g, bear, 1));
}

// ── Seven more ──────────────────────────────────────────────────────────────

/// Borrowed for the turn; at the end step a land, targeted then, deals it 3.
#[test]
fn swooping_pteranodon_drops_what_it_carries() {
    for (def, dies) in [(catalog::grizzly_bears as fn() -> CardDefinition, true), (catalog::craw_wurm, false)] {
        let mut g = pod(2);
        let prey = ready(&mut g, 1, def());
        g.battlefield_find_mut(prey).unwrap().tapped = true;
        ready(&mut g, 0, catalog::island());
        enters(&mut g, 0, catalog::swooping_pteranodon());
        assert_eq!(g.battlefield_find(prey).unwrap().controller, 0);
        assert!(!tapped(&g, prey) && has(&g, prey, Keyword::Flying));
        end_step(&mut g, 0);
        assert_eq!(on_board(&g, prey), !dies);
        assert!(dies || g.battlefield_find(prey).unwrap().damage == 3);
    }
}

/// One of five; a cheap instant may be cast on the spot, anything else goes to hand.
#[test]
fn discover_the_impossible_casts_or_keeps() {
    for (def, cast_it) in [(catalog::shock as fn() -> CardDefinition, true), (catalog::craw_wurm, false)] {
        let mut g = pod(2);
        let id = g.add_card_to_library(0, def());
        g.players[0].library.rotate_right(1);
        let lib = g.players[0].library.len();
        script(&mut g, [DecisionAnswer::Cards(vec![id]), yes(), DecisionAnswer::Target(Target::Player(1))]);
        cast(&mut g, catalog::discover_the_impossible(), &[]);
        assert_eq!((in_graveyard(&g, 0, id), in_hand(&g, 0, id)), (cast_it, !cast_it), "{}", def().name);
        assert_eq!(g.players[0].library.len(), lib - 1);
    }
}

/// The opponent takes one of the two, or neither.
#[test]
fn dubious_challenge_splits_two_creatures() {
    for takes in [true, false] {
        let mut g = pod(3);
        let (a, b) = (g.add_card_to_library(0, catalog::craw_wurm()), g.add_card_to_library(0, catalog::grizzly_bears()));
        g.players[0].library.rotate_right(2);
        let taken = if takes { vec![a] } else { vec![] };
        script(&mut g, [DecisionAnswer::Cards(vec![a, b]), DecisionAnswer::Cards(taken)]);
        cast(&mut g, catalog::dubious_challenge(), &[Target::Player(2)]);
        let seat = |id| g.battlefield_find(id).map(|c| c.controller);
        assert_eq!((seat(a), seat(b)), (Some(if takes { 2 } else { 0 }), Some(0)));
    }
}

/// A copy of each of the five from the library, tapped.
#[test]
fn clarion_ultimatum_finds_five_names() {
    let mut g = pod(2);
    let defs: [fn() -> CardDefinition; 5] =
        [catalog::craw_wurm, catalog::grizzly_bears, catalog::sol_ring, catalog::forest, catalog::swamp];
    let five = defs.map(|d| ready(&mut g, 0, d()));
    let found = defs.map(|d| g.add_card_to_library(0, d()));
    script(&mut g, [DecisionAnswer::Cards(five.to_vec())]);
    cast(&mut g, catalog::clarion_ultimatum(), &[]);
    assert!(found.iter().all(|&f| on_board(&g, f) && tapped(&g, f)));
}

/// Two Swamps, or an opponent borrows one of your creatures until the Demon goes.
#[test]
fn infernal_denizen_is_fed_or_robbed() {
    let mut g = pod(2);
    let demon = ready(&mut g, 0, catalog::infernal_denizen());
    let wurm = ready(&mut g, 0, catalog::craw_wurm());
    for _ in 0..2 {
        ready(&mut g, 0, catalog::swamp());
    }
    upkeep(&mut g, 0);
    assert!(named(&g, "Swamp") == 0 && !tapped(&g, demon));
    script(&mut g, [DecisionAnswer::Cards(vec![wurm])]);
    upkeep(&mut g, 0);
    assert!(tapped(&g, demon));
    assert_eq!(g.battlefield_find(wurm).unwrap().controller, 1);
    let theirs = ready(&mut g, 1, catalog::grizzly_bears());
    g.battlefield_find_mut(demon).unwrap().tapped = false;
    assert!(activate(&mut g, demon, 0, &[perm(theirs)]));
    assert_eq!(g.battlefield_find(theirs).unwrap().controller, 0);
    destroy(&mut g, demon);
    assert_eq!([wurm, theirs].map(|c| g.battlefield_find(c).unwrap().controller), [0, 1]);
}

#[test]
fn goblin_flotilla_arms_its_blockers_unless_paid() {
    for paid in [true, false] {
        let mut g = pod(2);
        let gob = ready(&mut g, 0, catalog::goblin_flotilla());
        let wall = ready(&mut g, 1, catalog::grizzly_bears());
        g.players[0].mana_pool.add(Color::Red, 1);
        script(&mut g, [DecisionAnswer::Bool(paid)]);
        begin(&mut g, 0, TurnStep::BeginCombat);
        assert!(attack(&mut g, gob, 1) && block(&mut g, &[(wall, gob)]));
        assert_eq!(has(&g, wall, Keyword::FirstStrike), !paid);
    }
}

#[test]
fn sworn_defender_mirrors_its_opponent() {
    let mut g = pod(2);
    let d = ready(&mut g, 0, catalog::sworn_defender());
    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    assert!(!activate(&mut g, d, 0, &[perm(wurm)]), "not in combat with it");
    assert!(attack(&mut g, d, 1) && block(&mut g, &[(wurm, d)]));
    assert!(activate(&mut g, d, 0, &[perm(wurm)]));
    assert_eq!(pt(&g, d), (3, 7));
}

/// Nothing chosen from the hand: a face-up card they own in exile goes to their graveyard instead.
#[test]
fn binding_negotiation_reaches_into_exile() {
    let mut g = pod(2);
    let held = hand(&mut g, 1, catalog::craw_wurm());
    let gone = g.add_card_to_exile(1, catalog::grizzly_bears());
    let mut other = g.clone();
    script(&mut g, [DecisionAnswer::Amount(0), DecisionAnswer::Discard(vec![held])]);
    cast(&mut g, catalog::binding_negotiation(), &[Target::Player(1)]);
    assert!(in_graveyard(&g, 1, held) && exiled(&g, gone));
    script(&mut other, [DecisionAnswer::Amount(1), DecisionAnswer::Cards(vec![gone])]);
    cast(&mut other, catalog::binding_negotiation(), &[Target::Player(1)]);
    assert!(in_hand(&other, 1, held) && in_graveyard(&other, 1, gone));
}

/// CR 109.5 — "you" on a permanent is its controller: these four bound or fed every seat at the table.
#[test]
fn cr_109_5_you_is_the_permanents_controller() {
    for (def, seat, spells) in [
        (catalog::moderation as fn() -> CardDefinition, 0, 1),
        (catalog::moderation, 1, 2),
        (catalog::yawgmoths_agenda, 0, 1),
        (catalog::yawgmoths_agenda, 1, 2),
    ] {
        let mut g = pod(2);
        ready(&mut g, seat, def());
        let cast = (0..2)
            .filter(|_| {
                let id = hand(&mut g, 0, catalog::grizzly_bears());
                cast_x(&mut g, id, &[], None, None)
            })
            .count();
        assert_eq!(cast, spells, "{} under seat {seat}", def().name);
    }
    for (seat, mana) in [(0, 2), (1, 1)] {
        let mut g = pod(2);
        ready(&mut g, seat, catalog::nikya_of_the_old_ways());
        let land = ready(&mut g, 0, catalog::forest());
        g.perform_action(GameAction::ActivateAbility {
            card_id: land,
            ability_index: 0,
            target: None,
            additional_targets: vec![],
            x_value: None,
            mode: None,
        })
        .unwrap();
        assert_eq!(g.players[0].mana_pool.total(), mana, "Nikya under seat {seat}");
    }
    let mut g = pod(2);
    ready(&mut g, 0, catalog::forethought_amulet());
    for seat in [0, 1] {
        cast(&mut g, catalog::lightning_bolt(), &[Target::Player(seat)]);
    }
    assert_eq!((life(&g, 0), life(&g, 1)), (18, 17));
    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    let hit =
        Effect::DealDamageFrom { source: Selector::This, to: Selector::Player(PlayerRef::Seat(0)), amount: Value::Const(3) };
    resolve(&mut g, &hit, wurm, 1);
    assert_eq!(life(&g, 0), 15, "a creature is no instant or sorcery");
}

/// Yawgmoth's Agenda lets you cast any spell from your graveyard, and each is exiled after.
#[test]
fn yawgmoths_agenda_casts_a_sorcery_from_the_graveyard() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::yawgmoths_agenda());
    let bolt = bury(&mut g, 0, catalog::lightning_bolt());
    flood(&mut g, 0);
    g.perform_action(GameAction::CastSpell {
        card_id: bolt,
        target: Some(Target::Player(1)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .unwrap();
    drain_stack(&mut g);
    assert!(life(&g, 1) == 17 && exiled(&g, bolt));
}

/// CR 113.10b — a permanent that lost all abilities does nothing: these fields of the definition were read
/// off a stripped permanent as if it still had them.
#[test]
fn cr_113_10b_a_permanent_without_abilities_does_nothing() {
    type Row = (fn() -> CardDefinition, fn(&mut GameState, CardId) -> i32);
    let rows: [Row; 13] = [
        // "Whenever an instant or sorcery spell you control deals damage to an opponent": their Wurm is hit.
        (catalog::satyr_firedancer, |g, _| {
            let wurm = ready(g, 1, catalog::craw_wurm());
            cast(g, catalog::lightning_bolt(), &[Target::Player(1)]);
            g.battlefield_find(wurm).unwrap().damage as i32
        }),
        // An Equipment's own trigger off its host's damage.
        (catalog::neko_te, |g, neko| {
            let bear = ready(g, 0, catalog::grizzly_bears());
            g.battlefield_find_mut(neko).unwrap().attached_to = Some(bear);
            begin(g, 0, TurnStep::BeginCombat);
            attack(g, bear, 1);
            combat(g);
            18 - life(g, 1)
        }),
        // A shield over your creatures' combat.
        (catalog::statecraft, |g, _| {
            let bear = ready(g, 0, catalog::grizzly_bears());
            begin(g, 0, TurnStep::BeginCombat);
            attack(g, bear, 1);
            combat(g);
            life(g, 1) - 18
        }),
        (catalog::dolmen_gate, |g, _| {
            let bear = ready(g, 0, catalog::grizzly_bears());
            let wall = ready(g, 1, catalog::hill_giant());
            begin(g, 0, TurnStep::BeginCombat);
            attack(g, bear, 1);
            block(g, &[(wall, bear)]);
            combat(g);
            i32::from(on_board(g, bear))
        }),
        // Spells castable from the graveyard.
        (catalog::yawgmoths_agenda, |g, _| {
            let bolt = bury(g, 0, catalog::lightning_bolt());
            i32::from(cast_x(g, bolt, &[Target::Player(1)], None, None))
        }),
        (catalog::topography_tracker, |g, _| {
            for _ in 0..3 {
                g.add_card_to_library(0, catalog::island());
            }
            let bear = ready(g, 0, catalog::grizzly_bears());
            let had = cards(g, 0);
            resolve(g, &Effect::Explore { who: Selector::This }, bear, 0);
            (cards(g, 0) - had) as i32 - 1
        }),
        (catalog::rod_of_absorption, |g, _| {
            let bolt = cast(g, catalog::lightning_bolt(), &[Target::Player(1)]);
            i32::from(exiled(g, bolt))
        }),
        (catalog::omniscience, |g, _| {
            let bear = hand(g, 0, catalog::grizzly_bears());
            let free = GameAction::CastFromZoneWithoutPaying {
                card_id: bear,
                target: None,
                additional_targets: vec![],
                mode: None,
                x_value: None,
            };
            i32::from(g.perform_action(free).is_ok())
        }),
        (catalog::llawan_cephalid_empress, |g, _| {
            let spell = hand(g, 1, catalog::air_elemental());
            begin(g, 1, TurnStep::PreCombatMain);
            g.priority.player_with_priority = 1;
            flood(g, 1);
            let cast =
                GameAction::CastSpell { card_id: spell, target: None, additional_targets: vec![], mode: None, x_value: None };
            i32::from(g.perform_action(cast).is_err())
        }),
        // What an Equipment or a soulbond half lends its partner to activate.
        (catalog::viridian_longbow, |g, bow| {
            let bear = ready(g, 0, catalog::grizzly_bears());
            g.battlefield_find_mut(bow).unwrap().attached_to = Some(bear);
            i32::from(activate(g, bear, 0, &[Target::Player(1)]))
        }),
        (catalog::deadeye_navigator, |g, eye| {
            let bear = ready(g, 0, catalog::grizzly_bears());
            g.battlefield_find_mut(eye).unwrap().soulbond_partner = Some(bear);
            g.battlefield_find_mut(bear).unwrap().soulbond_partner = Some(eye);
            i32::from(activate(g, bear, 0, &[]))
        }),
        (catalog::trouble_in_pairs, |g, _| i32::from(g.extra_turn_denied_for(1))),
        (catalog::inquisitors_flail, |g, flail| {
            let bear = ready(g, 0, catalog::grizzly_bears());
            g.battlefield_find_mut(flail).unwrap().attached_to = Some(bear);
            begin(g, 0, TurnStep::BeginCombat);
            attack(g, bear, 1);
            combat(g);
            18 - life(g, 1)
        }),
    ];
    for (def, did) in rows {
        let mut g = pod(2);
        let id = ready(&mut g, 0, def());
        let mut stripped = g.clone();
        assert!(did(&mut g, id) > 0, "{} does its thing", def().name);
        let lose = Effect::LoseAllAbilities { what: Selector::This, duration: Duration::Permanent };
        resolve(&mut stripped, &lose, id, 1);
        assert!(did(&mut stripped, id) <= 0, "{} without abilities", def().name);
    }
}

/// CR 708.5 — a Lens shows its controller, and nobody else, what a face-down creature is.
#[test]
fn lenses_look_at_face_down_creatures() {
    use crabomination::server::view::project;
    let seen = |g: &GameState, viewer: usize, id: CardId| {
        let view = project(g, viewer);
        view.battlefield.into_iter().find(|p| p.id == id).unwrap().face_down_name
    };
    for def in [catalog::keeper_of_the_lens as fn() -> CardDefinition, catalog::lens_of_clarity, catalog::lumbering_laundry] {
        let mut g = pod(3);
        let hidden = ready(&mut g, 1, catalog::craw_wurm());
        resolve(&mut g, &Effect::TurnFaceDown { what: Selector::This }, hidden, 1);
        assert_eq!(seen(&g, 0, hidden), None);
        let lens = ready(&mut g, 0, def());
        if def().name == "Lumbering Laundry" {
            assert!(activate(&mut g, lens, 0, &[]));
        }
        assert_eq!(seen(&g, 0, hidden).as_deref(), Some("Craw Wurm"), "{}", def().name);
        assert_eq!(seen(&g, 2, hidden), None);
    }
}

/// Flowering Lumberknot fights only while paired; Joint Assault pumps both of a pair.
#[test]
fn lumberknot_and_joint_assault_ask_for_a_pair() {
    let mut g = pod(2);
    let knot = ready(&mut g, 0, catalog::flowering_lumberknot());
    assert!(has(&g, knot, Keyword::CantAttack) && has(&g, knot, Keyword::CantBlock));
    cast(&mut g, catalog::joint_assault(), &[perm(knot)]);
    assert_eq!(pt(&g, knot), (7, 7));
    let pal = ready(&mut g, 0, catalog::wingcrafter());
    g.battlefield_find_mut(knot).unwrap().soulbond_partner = Some(pal);
    g.battlefield_find_mut(pal).unwrap().soulbond_partner = Some(knot);
    assert!(!has(&g, knot, Keyword::CantAttack) && !has(&g, knot, Keyword::CantBlock));
    let was = pt(&g, pal);
    cast(&mut g, catalog::joint_assault(), &[perm(knot)]);
    assert_eq!((pt(&g, knot), pt(&g, pal)), ((9, 9), (was.0 + 2, was.1 + 2)));
}

/// Touch of Vitae: haste, one free untap and no second, a card at the next upkeep.
#[test]
fn touch_of_vitae_untaps_once() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    g.add_card_to_library(0, catalog::island());
    g.battlefield_find_mut(bear).unwrap().tapped = true;
    cast(&mut g, catalog::touch_of_vitae(), &[perm(bear)]);
    assert!(has(&g, bear, Keyword::Haste));
    assert!(activate(&mut g, bear, 0, &[]) && !tapped(&g, bear));
    g.battlefield_find_mut(bear).unwrap().tapped = true;
    assert!(!activate(&mut g, bear, 0, &[]), "only once");
    let had = cards(&g, 0);
    until(&mut g, 0, TurnStep::End);
    until(&mut g, 1, TurnStep::Upkeep);
    assert_eq!(cards(&g, 0), had + 1);
}

/// Barbarian Guides: the chosen type of snow landwalk, then the creature goes home.
#[test]
fn barbarian_guides_walk_on_snow() {
    let mut g = pod(2);
    let guides = ready(&mut g, 0, catalog::barbarian_guides());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let wall = ready(&mut g, 1, catalog::hill_giant());
    ready(&mut g, 1, catalog::snow_covered_mountain());
    ready(&mut g, 1, catalog::forest());
    script(&mut g, [DecisionAnswer::Amount(3)]);
    assert!(activate(&mut g, guides, 0, &[perm(bear)]));
    begin(&mut g, 0, TurnStep::BeginCombat);
    assert!(attack(&mut g, bear, 1) && !block(&mut g, &[(wall, bear)]), "a snow Mountain");
    end_step(&mut g, 0);
    assert!(in_hand(&g, 0, bear));
}

/// Baneblade Scoundrel shrinks its blockers; by night each blocker that dies costs its controller a life.
#[test]
fn baneblade_scoundrel_shrinks_its_blockers() {
    for night in [false, true] {
        let mut g = pod(2);
        let mut def = catalog::baneblade_scoundrel();
        if night {
            def = *def.back_face.unwrap();
            def.keywords.clear();
        }
        let rogue = ready(&mut g, 0, def);
        let (bear, elf) = (ready(&mut g, 1, catalog::hill_giant()), ready(&mut g, 1, catalog::llanowar_elves()));
        begin(&mut g, 0, TurnStep::BeginCombat);
        attack(&mut g, rogue, 1);
        assert!(block(&mut g, &[(bear, rogue), (elf, rogue)]));
        assert!(!on_board(&g, elf) && pt(&g, bear) == (2, 2));
        assert_eq!(life(&g, 1), if night { 19 } else { 20 });
    }
}

/// CR 602.2b — a tapped source is refused before its costs are asked for: a person was posed Phyrexian Tower's
/// sacrifice, or an X, and had every answer refused.
#[test]
fn cr_602_2b_a_tapped_source_asks_nothing() {
    for (def, index) in [(catalog::phyrexian_tower as fn() -> CardDefinition, 1), (catalog::berta_wise_extrapolator, 0)] {
        let mut g = pod(2);
        for p in &mut g.players {
            p.wants_ui = true;
            p.manual_mana = true;
        }
        flood(&mut g, 0);
        let id = ready(&mut g, 0, def());
        for _ in 0..2 {
            ready(&mut g, 0, catalog::grizzly_bears());
        }
        let act = GameAction::ActivateAbility {
            card_id: id,
            ability_index: index,
            target: None,
            additional_targets: vec![],
            x_value: None,
            mode: None,
        };
        let mut untapped = g.clone();
        assert!(untapped.perform_action(act.clone()).is_ok() && untapped.pending_decision.is_some(), "{}", def().name);
        g.battlefield_find_mut(id).unwrap().tapped = true;
        assert!(g.perform_action(act).is_err() && g.pending_decision.is_none(), "{}", def().name);
    }
}

/// CR 601.2g — what the engine taps to pay for a spell asks its player nothing: under Black Market, Phyrexian
/// Tower's sacrifice was asked and the cast went on without the answer.
#[test]
fn cr_601_2g_an_auto_tap_leaves_no_question_open() {
    let mut g = pod(2);
    g.players[0].wants_ui = true;
    g.players[0].manual_mana = true;
    ready(&mut g, 0, catalog::phyrexian_tower());
    for _ in 0..3 {
        ready(&mut g, 0, catalog::swamp());
    }
    let bears = [ready(&mut g, 0, catalog::grizzly_bears()), ready(&mut g, 0, catalog::grizzly_bears())];
    let market = hand(&mut g, 0, catalog::black_market());
    let cast =
        GameAction::CastSpell { card_id: market, target: None, additional_targets: vec![], mode: None, x_value: None };
    g.perform_action(cast).unwrap();
    assert!(g.pending_decision.is_none());
    assert_eq!(bears.iter().filter(|&&b| on_board(&g, b)).count(), 1, "one paid for it");
}
