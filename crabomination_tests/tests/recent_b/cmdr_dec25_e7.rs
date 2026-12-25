//! Seated cards against their own rulings (two-hundred-twenty-eighth), part 7.

use super::cmdr_kit::*;

use crabomination::card::CounterType;
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::effect::{Effect, PlayerRef, Selector, Value, ZoneDest};
use crabomination::game::types::{GameAction, Target};
use crabomination::game::{GameState, drain_stack};
use crabomination::mana::Color;

/// `seat` casts `def` off a full pool; the spell stays on the stack.
fn put_on_stack(g: &mut GameState, seat: usize, def: crabomination::card::CardDefinition, target: Option<Target>) -> crabomination::card::CardId {
    let id = hand(g, seat, def);
    flood(g, seat);
    g.priority.player_with_priority = seat;
    g.perform_action(GameAction::CastSpell { card_id: id, target, additional_targets: vec![], mode: None, x_value: None })
        .unwrap();
    id
}

/// Ruling: the life is gained each time the shield prevents, whoever was to be hit and
/// whenever the creature came.
#[test]
fn chant_of_vitu_ghazi_gains_what_it_prevents() {
    let mut g = pod(3);
    let giant = ready(&mut g, 1, catalog::hill_giant());
    cast(&mut g, catalog::chant_of_vitu_ghazi(), &[]);
    let late = ready(&mut g, 2, catalog::grizzly_bears());
    let hit = |n| Effect::DealDamageFrom {
        source: Selector::This,
        to: Selector::Player(PlayerRef::Seat(2)),
        amount: Value::Const(n),
    };
    resolve(&mut g, &hit(3), giant, 1);
    resolve(&mut g, &hit(2), late, 2);
    assert_eq!((life(&g, 0), life(&g, 2)), (25, 20));
}

/// Ruling: the creature that tapped or was damaged is destroyed "even if [the Aura] has
/// left the battlefield or is somehow enchanting a different creature by then".
#[test]
fn a_destroy_it_aura_means_the_creature_that_triggered_it() {
    for (aura, tap) in [
        (catalog::cryoshatter(), true),
        (catalog::cryoshatter(), false),
        (catalog::mortal_wound(), false),
        (catalog::frozen_solid(), false),
    ] {
        let name = aura.name;
        let mut g = pod(2);
        let host = ready(&mut g, 1, catalog::hill_giant());
        let other = ready(&mut g, 1, catalog::hill_giant());
        let aura = ready(&mut g, 0, aura);
        g.battlefield_find_mut(aura).unwrap().attached_to = Some(host);
        let act = if tap {
            Effect::Tap { what: Selector::ExactObjects(vec![host]) }
        } else {
            Effect::DealDamage { to: Selector::ExactObjects(vec![host]), amount: Value::ONE }
        };
        let ctx = crabomination::game::effects::EffectContext::for_ability(aura, 0, None);
        let ev = g.resolve_effect(&act, &ctx).unwrap();
        g.dispatch_triggers_for_events(&ev);
        g.battlefield_find_mut(aura).unwrap().attached_to = Some(other);
        drain_stack(&mut g);
        assert_eq!((on_board(&g, host), on_board(&g, other)), (false, true), "{name}");
    }
}

/// The spell is countered, then the discover: a Raise Dead it finds may take the countered card.
#[test]
fn hurl_into_history_counters_before_it_discovers() {
    let mut g = pod(2);
    on_top(&mut g, 0, catalog::raise_dead());
    let angel = put_on_stack(&mut g, 0, catalog::serra_angel(), None);
    script(&mut g, [yes()]);
    put_on_stack(&mut g, 0, catalog::hurl_into_history(), Some(perm(angel)));
    drain_stack(&mut g);
    assert!(in_hand(&g, 0, angel));
}

/// Ruling: the exiled cards are lost once Kheru Mind-Eater leaves.
#[test]
fn kheru_mind_eaters_cards_go_with_it() {
    for stays in [true, false] {
        let mut g = pod(2);
        let kheru = ready(&mut g, 0, catalog::kheru_mind_eater());
        let ring = hand(&mut g, 1, catalog::sol_ring());
        assert!(attack(&mut g, kheru, 1));
        combat(&mut g);
        assert!(exiled(&g, ring));
        if !stays {
            destroy(&mut g, kheru);
        }
        flood(&mut g, 0);
        g.priority.player_with_priority = 0;
        let cast = g.perform_action(GameAction::CastFromZoneWithoutPaying {
            card_id: ring,
            target: None,
            additional_targets: vec![],
            mode: None,
            x_value: None,
        });
        assert_eq!(cast.is_ok(), stays);
    }
}

/// Ruling: the token is a copy of the card, so it has Tarmogoyf's mana value.
#[test]
fn tarmogoyf_nests_token_has_a_mana_cost() {
    let mut g = pod(2);
    let land = ready(&mut g, 0, catalog::forest());
    let nest = ready(&mut g, 0, catalog::tarmogoyf_nest());
    g.battlefield_find_mut(nest).unwrap().attached_to = Some(land);
    assert!(activate(&mut g, land, 1, &[]));
    let goyf = g.battlefield.iter().find(|c| c.definition.name == "Tarmogoyf").unwrap();
    assert_eq!(goyf.definition.cost.cmc(), 2);
}

/// Ruling: Master Skald may exile the very card it targets, and then doesn't return it.
#[test]
fn master_skald_leaves_the_target_it_exiled() {
    let mut g = pod(2);
    let golem = bury(&mut g, 0, catalog::ornithopter());
    script(&mut g, [yes(), DecisionAnswer::Cards(vec![golem])]);
    enters(&mut g, 0, catalog::master_skald());
    assert!(exiled(&g, golem) && !in_hand(&g, 0, golem));
}

/// Ruling: the player who controlled Necrotic Plague returns it, whoever owns it.
#[test]
fn necrotic_plague_comes_back_to_who_controlled_it() {
    let mut g = pod(3);
    let host = ready(&mut g, 1, catalog::hill_giant());
    let next = ready(&mut g, 2, catalog::hill_giant());
    let plague = ready(&mut g, 2, catalog::necrotic_plague());
    let aura = g.battlefield_find_mut(plague).unwrap();
    aura.attached_to = Some(host);
    aura.controller = 0;
    cast(&mut g, catalog::murder(), &[perm(host)]);
    let aura = g.battlefield_find(plague).expect("back");
    assert_eq!((aura.controller, aura.attached_to), (0, Some(next)));
}

/// Ruling: an ability of a card that isn't on the battlefield doesn't count; one paid for
/// by sacrificing its permanent does.
#[test]
fn an_ability_of_an_artifact_or_creature_is_a_permanents() {
    let mut g = pod(2);
    let construct = ready(&mut g, 0, catalog::crackdown_construct());
    let phoenix = bury(&mut g, 0, catalog::firewing_phoenix());
    assert!(activate(&mut g, phoenix, 0, &[]));
    assert_eq!(pt(&g, construct), (2, 2));
    let bomb = ready(&mut g, 0, catalog::flight_spellbomb());
    assert!(activate(&mut g, bomb, 0, &[perm(construct)]));
    assert_eq!(pt(&g, construct), (3, 3));
}

/// "You may exile an instant card from your hand."
#[test]
fn elite_arcanist_may_keep_its_instant() {
    for (exile, answer) in [(false, DecisionAnswer::Bool(false)), (true, yes())] {
        let mut g = pod(2);
        let bolt = hand(&mut g, 0, catalog::lightning_bolt());
        script(&mut g, [answer]);
        enters(&mut g, 0, catalog::elite_arcanist());
        assert_eq!(exiled(&g, bolt), exile);
    }
}

/// Ruling: with Jhoira gone, X is the counters she last had (and she gets no more).
#[test]
fn jhoira_ageless_innovator_remembers_her_counters() {
    for (counters, put) in [(1, true), (0, false)] {
        let mut g = pod(2);
        let jhoira = ready(&mut g, 0, catalog::jhoira_ageless_innovator());
        g.battlefield_find_mut(jhoira).unwrap().add_counters(CounterType::Ingenuity, counters);
        let ring = hand(&mut g, 0, catalog::sol_ring());
        script(&mut g, [DecisionAnswer::Cards(vec![ring])]);
        g.priority.player_with_priority = 0;
        g.perform_action(GameAction::ActivateAbility {
            card_id: jhoira,
            ability_index: 0,
            target: None,
            additional_targets: vec![],
            x_value: None,
            mode: None,
        })
        .unwrap();
        let ev = g
            .resolve_effect(
                &Effect::Move { what: Selector::ExactObjects(vec![jhoira]), to: ZoneDest::Graveyard },
                &crabomination::game::effects::EffectContext::for_spell(1, None, 0, 0),
            )
            .unwrap();
        g.dispatch_triggers_for_events(&ev);
        drain_stack(&mut g);
        assert_eq!(on_board(&g, ring), put, "{counters} counters");
    }
}

/// CR 603.3d — "when this exploits a creature" targets as it triggers: with no spell to
/// counter the exploit still happens.
#[test]
fn silumgar_sorcerer_exploits_with_nothing_to_counter() {
    let mut g = pod(2);
    let fodder = ready(&mut g, 0, catalog::grizzly_bears());
    script(&mut g, [yes(), DecisionAnswer::Cards(vec![fodder])]);
    enters(&mut g, 0, catalog::silumgar_sorcerer());
    assert!(!on_board(&g, fodder));
}

/// CR 111.4 — an unnamed token is named for its subtypes.
#[test]
fn militias_prides_token_is_a_kithkin_soldier() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::militias_pride());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    g.players[0].mana_pool.add(Color::White, 1);
    script(&mut g, [yes()]);
    assert!(attack(&mut g, bear, 1));
    assert_eq!(named(&g, "Kithkin Soldier"), 1);
}
