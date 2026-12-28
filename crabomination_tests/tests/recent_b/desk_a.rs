//! Two ways to one thing, asked of both: a spell off the stack is the printed card whatever took it.

use crabomination::card::{CardDefinition, CardId, CounterType};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::effect::{Effect, PlayerRef, Selector, Value, ZoneDest};
use crabomination::game::types::{GameAction, TurnStep};
use crabomination::game::{GameState, drain_stack};

use super::judge_kit::*;

/// Where the card is, and what it says it is.
fn found(g: &GameState, id: CardId) -> (&'static str, CardDefinition, &'static str) {
    let p = &g.players[0];
    let piles = [("hand", &p.hand[..]), ("library", &p.library[..]), ("graveyard", &p.graveyard[..]), ("exile", &g.exile[..])];
    for (zone, pile) in piles {
        if let Some(c) = pile.iter().find(|c| c.id == id) {
            let still = if c.face_down {
                "face down"
            } else if c.has_cast_history() {
                "as it was cast"
            } else {
                ""
            };
            return (zone, (**c.definition).clone(), still);
        }
    }
    panic!("the card is nowhere: {:?}", g.battlefield_find(id).map(|c| c.definition.name))
}

/// CR 708.9, 712.6a, 718.3, 400.7: a kicked, a face-down, a disturbed and a prototyped spell are the cards that are printed wherever they go but the
/// battlefield.
#[test]
fn cr_708_9_off_the_stack_it_is_the_card() {
    type Cast = fn(CardId) -> GameAction;
    let spells: [(&str, fn() -> CardDefinition, Cast); 4] = [
        ("kicked", catalog::kavu_titan, |card_id| GameAction::CastSpellKicked { card_id, target: None, additional_targets: vec![], mode: None, x_value: None }),
        ("face down", catalog::exalted_angel, |card_id| GameAction::CastFaceDown { card_id }),
        ("prototyped", catalog::combat_thresher, |card_id| GameAction::CastPrototype { card_id, target: None, additional_targets: vec![], mode: None, x_value: None }),
        ("disturbed", catalog::lunarch_veteran, |card_id| GameAction::CastDisturb { card_id, target: None, additional_targets: vec![] }),
    ];
    let removers: [fn() -> CardDefinition; 24] = [
        catalog::counterspell,
        catalog::remand,
        catalog::memory_lapse,
        catalog::dissipate,
        catalog::hinder,
        catalog::spell_crumple,
        catalog::mindbreak_trap,
        catalog::unsubstantiate,
        catalog::reprieve,
        catalog::summary_dismissal,
        catalog::delay,
        catalog::spelljack,
        catalog::time_stop,
        catalog::unexpectedly_absent,
        catalog::void_shatter,
        catalog::faerie_trickery,
        catalog::lapse_of_certainty,
        catalog::remove_soul,
        catalog::ertais_meddling,
        catalog::failed_inspection,
        catalog::test_of_talents,
        catalog::divide_by_zero,
        catalog::venser_shaper_savant,
        catalog::mandate_of_peace,
    ];
    let mut wrong = vec![];
    for (how, def, cast) in spells {
        for remover in removers {
            let mut g = pod(2);
            let id = if how == "disturbed" { bury(&mut g, 0, now(def())) } else { hand(&mut g, 0, def()) };
            let printed = now(def());
            flood(&mut g, 0);
            g.perform_action(cast(id)).unwrap_or_else(|e| panic!("{how}: {e:?}"));
            let name = remover().name;
            flood(&mut g, 1);
            let answer = hand(&mut g, 1, remover());
            g.priority.player_with_priority = 1;
            let at = |target| GameAction::CastSpell { card_id: answer, target, additional_targets: vec![], mode: None, x_value: Some(1) };
            if g.perform_action(at(Some(perm(id)))).is_err() && g.perform_action(at(None)).is_err() {
                continue;
            }
            drain_stack(&mut g);
            if g.battlefield_find(id).is_some() {
                continue;
            }
            let (zone, is, still) = found(&g, id);
            if is != printed || !still.is_empty() {
                wrong.push(format!("{how}, {name}: in {zone} it is {} {}/{} {still}", is.name, is.power, is.toughness));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// CR 400.7: what the last cast, or the last stay in play, wrote on a card isn't there the next time. An overloaded Cyclonic Rift is
/// flashed back at one target; a Licid that died as an Aura is a creature card; a Primal Clay is chosen again.
#[test]
fn cr_400_7_a_card_forgets_what_it_was() {
    let mut g = pod(2);
    let theirs: Vec<_> = (0..2).map(|_| ready(&mut g, 1, catalog::grizzly_bears())).collect();
    let rift = hand(&mut g, 0, catalog::cyclonic_rift());
    let printed = now(catalog::cyclonic_rift());
    flood(&mut g, 0);
    let overload = GameAction::CastSpellAlternative { card_id: rift, pitch_card: None, target: None, additional_targets: vec![], mode: None, x_value: None };
    g.perform_action(overload).unwrap();
    drain_stack(&mut g);
    assert!(theirs.iter().all(|&b| in_hand(&g, 1, b)));
    assert!(found(&g, rift).1 == printed, "the graveyard's Rift is the printed one");

    let licid = ready(&mut g, 0, catalog::enraging_licid());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    assert!(activate(&mut g, licid, 0, &[perm(bear)]));
    destroy(&mut g, licid);
    assert!(found(&g, licid).1 == now(catalog::enraging_licid()));

    let clay = enters(&mut g, 0, catalog::primal_clay());
    assert_ne!(pt(&g, clay), (0, 0));
    destroy(&mut g, clay);
    assert!(found(&g, clay).1 == now(catalog::primal_clay()));

    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    destroy(&mut g, bear);
    cast(&mut g, catalog::supper_for_spiders(), &[]);
    assert!(on_board(&g, bear));
    destroy(&mut g, bear);
    let snack = g.players[1].graveyard.iter().find(|c| c.id == bear).unwrap();
    assert!(**snack.definition == now(catalog::grizzly_bears()), "no Food in the graveyard");

    ready(&mut g, 0, catalog::forest());
    let land = ready(&mut g, 1, catalog::forest());
    let raze = cast(&mut g, catalog::raze(), &[perm(land)]);
    assert!(found(&g, raze).1 == now(catalog::raze()));
}

/// "Creatures that were exiled under your opponents' control this turn": by a spell as by a replacement.
#[test]
fn a_vren_and_two_ways_into_exile() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::vren_the_relentless());
    for spell in [catalog::swords_to_plowshares(), catalog::path_to_exile()] {
        let bear = ready(&mut g, 1, catalog::grizzly_bears());
        cast(&mut g, spell, &[perm(bear)]);
        assert!(exiled(&g, bear));
    }
    end_step(&mut g, 0);
    assert_eq!(tokens(&g, 0).len(), 2);
}

/// CR 400.7, 707.2: a Siege that comes back chooses again, and has that mode alone; so does a Clone of one.
#[test]
fn cr_614_12_a_siege_chooses_again() {
    let mode = |k| DecisionAnswer::Mode(k);
    let triggers = |g: &GameState, id: CardId| g.battlefield_find(id).unwrap().definition.triggered_abilities.len();
    for how in ["blinked", "regrown", "copied"] {
        let mut g = pod(2);
        script(&mut g, [mode(0)]);
        let siege = enters(&mut g, 0, catalog::citadel_siege());
        assert_eq!(triggers(&g, siege), 1);
        let again = match how {
            "blinked" => {
                script(&mut g, [mode(1)]);
                resolve(&mut g, &Effect::ExileAndReturnToOwner { what: Selector::This }, siege, 0);
                siege
            }
            "regrown" => {
                destroy(&mut g, siege);
                script(&mut g, [mode(1)]);
                raise(&mut g, siege);
                siege
            }
            _ => {
                script(&mut g, [DecisionAnswer::Cards(vec![siege]), mode(1)]);
                cast(&mut g, catalog::copy_enchantment(), &[])
            }
        };
        assert_eq!(triggers(&g, again), 1, "{how}: {}", asked(&g));
        let bear = ready(&mut g, 0, catalog::grizzly_bears());
        begin(&mut g, 0, TurnStep::BeginCombat);
        let both = if how == "copied" { 2 } else { 0 };
        assert_eq!(count(&g, bear, CounterType::PlusOnePlusOne), both, "{how}: the Dragons don't");
    }
}

/// Back from the graveyard under seat 0.
fn raise(g: &mut GameState, id: CardId) {
    let there = ZoneDest::Battlefield { controller: PlayerRef::You, tapped: false };
    resolve(g, &Effect::Move { what: Selector::This, to: there }, id, 0);
}

/// CR 702.27a, 400.7: a bought-back Constant Mists is the printed card in hand, and cast again without buyback it stays in the graveyard.
#[test]
fn cr_702_27_bought_back_once() {
    let mut g = pod(2);
    for _ in 0..2 {
        ready(&mut g, 0, catalog::forest());
    }
    let mists = hand(&mut g, 0, catalog::constant_mists());
    flood(&mut g, 0);
    g.perform_action(GameAction::CastSpellBuyback { card_id: mists, target: None, additional_targets: vec![], mode: None, x_value: None }).unwrap();
    drain_stack(&mut g);
    assert_eq!(g.battlefield.len(), 1, "a land for the buyback");
    let (zone, is, still) = found(&g, mists);
    assert_eq!((zone, still), ("hand", ""));
    assert!(is == now(catalog::constant_mists()));
    assert!(cast_x(&mut g, mists, &[], None, None));
    assert!(in_graveyard(&g, 0, mists));
}

/// CR 400.7: a creature that blinks hasn't attacked this turn, nor dealt or been dealt damage, nor been tapped.
#[test]
fn cr_400_7_a_blinked_creature_did_nothing() {
    use crabomination::card::SelectionRequirement as R;
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    assert!(attack(&mut g, bear, 1));
    combat(&mut g);
    let is = |g: &GameState, f: &R| g.evaluate_requirement_static(f, &perm(bear), 0, None);
    resolve(&mut g, &Effect::DealDamage { to: Selector::This, amount: Value::ONE }, bear, 1);
    let did = [R::AttackedThisTurn, R::DealtDamageThisTurnAsSource, R::DealtDamageThisTurn];
    assert!(did.iter().all(|f| is(&g, f)));
    resolve(&mut g, &Effect::ExileAndReturnToOwner { what: Selector::This }, bear, 0);
    for f in &did {
        assert!(!is(&g, f), "{f:?}");
    }
    let c = g.battlefield_find(bear).unwrap();
    assert!(!c.attacked_own_turn && !c.tapped_this_turn && !c.has_damage_history());
}

/// CR 400.7: an airbent Serra Angel may be cast for {2} from exile; back in a hand she costs what she says.
#[test]
fn cr_701_65_airbent_and_brought_back() {
    let mut g = pod(2);
    let angel = ready(&mut g, 0, catalog::serra_angel());
    resolve(&mut g, &Effect::Airbend { what: Selector::This }, angel, 0);
    assert!(exiled(&g, angel));
    resolve(&mut g, &Effect::Move { what: Selector::This, to: ZoneDest::Hand(PlayerRef::You) }, angel, 0);
    assert!(in_hand(&g, 0, angel));
    g.players[0].mana_pool.empty();
    g.players[0].mana_pool.add_colorless(2);
    g.priority.player_with_priority = 0;
    let cast = GameAction::CastSpell { card_id: angel, target: None, additional_targets: vec![], mode: None, x_value: None };
    assert!(g.perform_action(cast).is_err());
    assert!(g.players[0].hand.iter().find(|c| c.id == angel).unwrap().granted_alt_cast_cost_eot.is_none());
}
