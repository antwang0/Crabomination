//! What a census of the effect arms found: exile counted where cards arrive, mana value read as the spell stands (CR 202.3e).

use super::judge_kit::*;
use crabomination::card::{CardId, CounterType, Keyword};
use crabomination::catalog;
use crabomination::effect::{Effect, PlayerRef, Selector};
use crabomination::game::types::{GameAction as A, Target, TurnStep};
use crabomination::game::{GameState, drain_stack};

/// Seat 1 casts `def` for `x` with everything it could need: whether it may.
fn seat_1_may(g: &GameState, def: crabomination::card::CardDefinition, target: Option<Target>, x: Option<u32>) -> bool {
    let mut g = g.clone();
    g.active_player_idx = 1;
    flood(&mut g, 1);
    let card_id = hand(&mut g, 1, def);
    g.priority.player_with_priority = 1;
    g.perform_action(A::CastSpell { card_id, target, additional_targets: vec![], mode: None, x_value: x }).is_ok()
}

/// "If a card was put into exile this turn" (Ennis; Ashiok's Nightmares) counts every way there: Rest in Peace, Bojuka Bog, a
/// hand exiled face down, a library's top; and none on the next turn.
#[test]
fn a_card_put_into_exile_is_counted_whichever_way_it_went() {
    use crabomination::effect::Predicate;
    let ways: Vec<(&str, Effect)> = vec![
        ("each graveyard", Effect::ExileAllGraveyards { filter: None, opponents_only: false }),
        ("a graveyard", Effect::ExilePlayerGraveyard { who: PlayerRef::Seat(1), filter: None }),
        ("a hand, face down", Effect::ExileHandLinked { who: PlayerRef::Seat(1) }),
        ("a random card", Effect::ExileRandomFromHandMayPlayThisTurn { who: PlayerRef::Seat(1) }),
    ];
    for (way, effect) in ways {
        let mut g = pod(2);
        let ennis = ready(&mut g, 0, catalog::ennis_debate_moderator());
        bury(&mut g, 1, catalog::grizzly_bears());
        hand(&mut g, 1, catalog::grizzly_bears());
        g.exile.take_arrivals();
        let asked = Predicate::CardsExiledThisTurnAtLeast { who: PlayerRef::EachPlayer, at_least: crabomination::effect::Value::ONE };
        let ctx = crabomination::game::effects::EffectContext::for_trigger(ennis, 0, None, 0);
        assert!(!g.evaluate_predicate(&asked, &ctx), "{way}: not yet");
        resolve(&mut g, &effect, ennis, 0);
        assert!(g.evaluate_predicate(&asked, &ctx), "{way}");
        let json = serde_json::to_string(&g).unwrap();
        let back: GameState = serde_json::from_str(&json).unwrap();
        assert!(back.evaluate_predicate(&asked, &ctx), "{way}: reloaded");
        g.fire_step_triggers(TurnStep::End);
        drain_stack(&mut g);
        assert_eq!(g.battlefield_find(ennis).unwrap().counter_count(CounterType::PlusOnePlusOne), 1, "{way}");
    }
}

/// A token in exile is no card (CR 111.7).
#[test]
fn an_exiled_token_is_no_card_in_exile() {
    let mut g = pod(2);
    let token = g.add_token_to_battlefield(0, &crabomination_base::tokens::food_token());
    g.exile.take_arrivals();
    resolve(&mut g, &Effect::Exile { what: Selector::ExactObjects(vec![token]) }, CardId(0), 0);
    assert_eq!(g.exile.arrivals(), 0);
}

/// Ranar: "whenever one or more cards are put into exile from your hand" hears a hand exiled face down and a card plotted.
#[test]
fn ranar_hears_a_hand_exiled_face_down() {
    for effect in [Effect::ExileHandLinked { who: PlayerRef::You }, Effect::IgnorantBliss, Effect::ExileRandomFromHandMayPlayThisTurn { who: PlayerRef::You }] {
        let mut g = pod(2);
        let ranar = ready(&mut g, 0, catalog::ranar_the_ever_watchful());
        hand(&mut g, 0, catalog::island());
        resolve(&mut g, &effect, ranar, 0);
        assert_eq!(of_name(&g, "Spirit").len(), 1, "{effect:?}");
    }
}

/// CR 202.3e — Void Winnower asks an X spell's mana value with its X (ruling 2015-08-25): Endless One for 5, not for 6.
#[test]
fn a_mana_value_lock_counts_x() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::void_winnower());
    assert!(seat_1_may(&g, catalog::endless_one(), None, Some(5)));
    assert!(!seat_1_may(&g, catalog::endless_one(), None, Some(6)));
    let mut g = pod(2);
    let prelate = ready(&mut g, 0, catalog::sanctum_prelate());
    g.battlefield_find_mut(prelate).unwrap().chosen_number = Some(4);
    let me = Some(Target::Player(0));
    // {X}{R}{R}, the ruling's own (2016-08-23).
    assert!(!seat_1_may(&g, catalog::craters_claws(), me.clone(), Some(3)));
    assert!(seat_1_may(&g, catalog::craters_claws(), me.clone(), Some(2)));
    let mut g = pod(2);
    ready(&mut g, 0, catalog::lavinia_azorius_renegade());
    for _ in 0..3 {
        ready(&mut g, 1, catalog::mountain());
    }
    assert!(seat_1_may(&g, catalog::craters_claws(), me.clone(), Some(2)));
    assert!(!seat_1_may(&g, catalog::craters_claws(), me, Some(3)));
}

/// ... and the spell it is, not the card: an Adventure's own mana value, 0 for a face-down one (ruling 2015-08-25).
#[test]
fn a_mana_value_lock_asks_the_face_cast() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::void_winnower());
    g.active_player_idx = 1;
    flood(&mut g, 1);
    g.priority.player_with_priority = 1;
    // Bonecrusher Giant is three, Stomp two.
    let card_id = hand(&mut g, 1, catalog::bonecrusher_giant());
    let stomp = A::CastAdventure { card_id, target: Some(Target::Player(0)), additional_targets: vec![], mode: None, x_value: None };
    assert!(g.clone().perform_action(stomp).is_err());
    let card_id = hand(&mut g, 1, catalog::exalted_angel());
    assert!(g.clone().perform_action(A::CastFaceDown { card_id }).is_err());
}

/// CR 702.16b, 202.3e — protection from a mana value counts X too (Haktos, Lavabrink Venturer; rulings 2020).
#[test]
fn protection_from_a_mana_value_counts_x() {
    let mut g = pod(2);
    let it = ready(&mut g, 0, catalog::grizzly_bears());
    let at = Some(Target::Permanent(it));
    let keyword = Keyword::ProtectionFromManaValueExcept(3);
    resolve(&mut g, &Effect::GrantKeyword { what: Selector::ExactObjects(vec![it]), keyword, duration: crabomination::effect::Duration::Permanent }, it, 0);
    assert!(seat_1_may(&g, catalog::craters_claws(), at.clone(), Some(2)));
    assert!(!seat_1_may(&g, catalog::craters_claws(), at, Some(1)));
}

/// CR 202.3e — "a permanent spell with mana value 2 or less" asks an X spell with its X (Lurrus' ruling 2020-04-17: {X}{W} for 1, not for 2).
#[test]
fn a_permission_by_mana_value_counts_x() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::lurrus_of_the_dream_den());
    flood(&mut g, 0);
    let card_id = bury(&mut g, 0, catalog::hangarback_walker());
    let cast = |x| A::CastSpell { card_id, target: None, additional_targets: vec![], mode: None, x_value: Some(x) };
    assert!(g.clone().perform_action(cast(1)).is_ok());
    assert!(g.clone().perform_action(cast(2)).is_err());
}

/// ... and so does a discount: Thryx takes {1} off a Hydroid Krasis for 3, none off one for 2 (ruling 2020-01-24).
#[test]
fn a_discount_by_mana_value_counts_x() {
    use crabomination::mana::Color;
    let mut g = pod(2);
    ready(&mut g, 0, catalog::thryx_the_sudden_storm());
    let card_id = hand(&mut g, 0, catalog::hydroid_krasis());
    let may = |x: u32, mana: u32| {
        let mut g = g.clone();
        for c in [Color::Green, Color::Blue] {
            g.players[0].mana_pool.add(c, 1);
        }
        g.players[0].mana_pool.add_colorless(mana - 2);
        g.perform_action(A::CastSpell { card_id, target: None, additional_targets: vec![], mode: None, x_value: Some(x) }).is_ok()
    };
    assert!(may(3, 4) && !may(3, 3));
    assert!(may(2, 4) && !may(2, 3));
}

/// CR 613.7 — a keyword lost this turn and gained afterwards is there: a spell, a counter or an Equipment after a Shadowspear.
/// "Loses hexproof" takes "hexproof from blue" with it (CR 702.11d).
#[test]
fn a_keyword_gained_after_it_was_lost_is_there() {
    use crabomination::effect::{Duration, Value};
    let lose = |keyword| Effect::LoseKeyword { what: Selector::EachPermanent(crabomination::card::SelectionRequirement::Creature), keyword, duration: Duration::EndOfTurn };
    let mut g = pod(2);
    let it = ready(&mut g, 0, catalog::darksteel_myr());
    resolve(&mut g, &lose(Keyword::Indestructible), it, 1);
    resolve(&mut g, &lose(Keyword::Hexproof), it, 1);
    assert!(!has(&g, it, Keyword::Indestructible));
    let what = Selector::ExactObjects(vec![it]);
    for duration in [Duration::EndOfTurn, Duration::Permanent] {
        let mut g = g.clone();
        resolve(&mut g, &Effect::GrantKeyword { what: what.clone(), keyword: Keyword::Indestructible, duration }, it, 0);
        assert!(has(&g, it, Keyword::Indestructible), "{duration:?}");
        resolve(&mut g, &lose(Keyword::Indestructible), it, 1);
        assert!(!has(&g, it, Keyword::Indestructible), "lost again");
    }
    let mut h = g.clone();
    resolve(&mut h, &Effect::AddKeywordCounter { what, keyword: Keyword::Indestructible, amount: Value::ONE }, it, 0);
    assert!(has(&h, it, Keyword::Indestructible), "a counter");
    let boots = ready(&mut g, 0, catalog::swiftfoot_boots());
    assert!(equip(&mut g, boots, it));
    assert!(has(&g, it, Keyword::Hexproof), "Equipment attached since");

    let mut g = pod(2);
    let knight = ready(&mut g, 0, catalog::knight_of_grace());
    assert!(has(&g, knight, Keyword::HexproofFromColor(crabomination::mana::Color::Black)));
    resolve(&mut g, &lose(Keyword::Hexproof), knight, 1);
    assert!(!has(&g, knight, Keyword::HexproofFromColor(crabomination::mana::Color::Black)));
}
