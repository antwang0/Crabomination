//! The hundred-fifth Commander run: CR 113.10b / 613.1f — the hundred-third's
//! strip residuals. A permanent that lost all abilities has no static
//! abilities, including the rules-modifying ones read straight off a
//! battlefield walk (replacements, draw / loss funnels, cleanup).

use crabomination::card::CardId;
use crabomination::catalog;
use crabomination::effect::{Effect, PlayerRef, Selector, ZoneDest};
use crabomination::game::effects::EffectContext;
use crabomination::game::types::Target;
use crabomination::game::*;

/// Turn `victim` into a 1/1 Frog with no abilities (Turn to Frog, seat 1's).
fn frog(g: &mut GameState, victim: CardId) {
    let frog = catalog::turn_to_frog();
    let fx = frog.effect.clone();
    let src = g.add_card_to_battlefield(1, frog);
    g.resolve_effect(&fx, &EffectContext::for_ability(src, 1, Some(Target::Permanent(victim)))).expect("frog");
}

/// CR 614.1 + 113.10b — a frogged Containment Priest exiles no reanimated
/// creature (`nontoken_creature_etb_exile_active` read the printed list).
#[test]
fn cr_113_10b_a_stripped_containment_priest_lets_a_reanimation_through() {
    for stripped in [false, true] {
        let mut g = two_player_game();
        let priest = g.add_card_to_battlefield(1, catalog::containment_priest());
        if stripped {
            frog(&mut g, priest);
        }
        let bear = g.add_card_to_graveyard(0, catalog::grizzly_bears());
        let body = Effect::Move {
            what: Selector::Target(0),
            to: ZoneDest::Battlefield { controller: PlayerRef::You, tapped: false },
        };
        g.resolve_effect(&body, &EffectContext::for_ability(bear, 0, Some(Target::Permanent(bear)))).expect("move");
        assert_eq!(g.battlefield_find(bear).is_some(), stripped, "stripped: {stripped}");
    }
}

/// CR 104.3c + 113.10b — a frogged Laboratory Maniac wins nothing: the empty
/// draw loses as usual (`lose_to_empty_draw` read the printed list).
#[test]
fn cr_104_3c_a_stripped_laboratory_maniac_loses_to_the_empty_draw() {
    for stripped in [false, true] {
        let mut g = two_player_game();
        let maniac = g.add_card_to_battlefield(0, catalog::laboratory_maniac());
        if stripped {
            frog(&mut g, maniac);
        }
        g.players[0].library.clear();
        g.draw_one_or_deck(0, &mut Vec::new());
        g.check_state_based_actions();
        assert_eq!(g.players[0].eliminated, stripped, "stripped: {stripped}");
        assert_eq!(g.players[1].eliminated, !stripped, "stripped: {stripped}");
    }
}

/// CR 614.1 + 113.10b — a frogged Notion Thief steals no extra draw.
#[test]
fn cr_113_10b_a_stripped_notion_thief_steals_nothing() {
    for stripped in [false, true] {
        let mut g = two_player_game();
        let thief = g.add_card_to_battlefield(1, catalog::notion_thief());
        if stripped {
            frog(&mut g, thief);
        }
        g.add_card_to_library(0, catalog::grizzly_bears());
        g.add_card_to_library(1, catalog::grizzly_bears());
        let (h0, h1) = (g.players[0].hand.len(), g.players[1].hand.len());
        g.draw_one(0, &mut Vec::new());
        assert_eq!(g.players[0].hand.len(), h0 + usize::from(stripped), "stripped: {stripped}");
        assert_eq!(g.players[1].hand.len(), h1 + usize::from(!stripped), "stripped: {stripped}");
    }
}

/// CR 701.34 + 113.10b — a frogged Tekuthal doubles no proliferate.
#[test]
fn cr_701_34_a_stripped_tekuthal_proliferates_once() {
    use crabomination::card::CounterType;
    for stripped in [false, true] {
        let mut g = two_player_game();
        let tek = g.add_card_to_battlefield(0, catalog::tekuthal_inquiry_dominus());
        if stripped {
            frog(&mut g, tek);
        }
        let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
        g.battlefield_find_mut(bear).unwrap().add_counters(CounterType::PlusOnePlusOne, 1);
        g.resolve_effect(&Effect::Proliferate, &EffectContext::for_ability(bear, 0, None)).expect("proliferate");
        let n = g.battlefield_find(bear).unwrap().counter_count(CounterType::PlusOnePlusOne);
        assert_eq!(n, if stripped { 2 } else { 3 }, "stripped: {stripped}");
    }
}

/// CR 514.2 + 113.10b — a stripped Ancient Adamantoise loses its marked damage
/// at cleanup like any creature.
#[test]
fn cr_514_2_a_stripped_adamantoise_heals_at_cleanup() {
    for stripped in [false, true] {
        let mut g = two_player_game();
        let toise = g.add_card_to_battlefield(0, catalog::ancient_adamantoise());
        if stripped {
            // A lasting strip (a Turn to Frog would end in this very cleanup).
            g.add_card_to_battlefield(1, catalog::humility());
        }
        g.battlefield_find_mut(toise).unwrap().damage = 7;
        g.do_cleanup(&mut vec![]);
        // Read the mark before any SBA pass (Humility's 1/1 would die).
        assert_eq!(g.battlefield_find(toise).unwrap().damage, if stripped { 0 } else { 7 }, "stripped: {stripped}");
    }
}

/// Seat 0 casts Song of the Dryads on `victim`: a Forest with no other
/// abilities (CR 305.7-style "loses all other card types and abilities").
fn sing(g: &mut GameState, victim: CardId) {
    use crabomination::game::types::GameAction;
    use crabomination::mana::Color;
    let aura = g.add_card_to_hand(0, catalog::song_of_the_dryads());
    g.players[0].mana_pool.add(Color::Green, 1);
    g.players[0].mana_pool.add_colorless(2);
    g.perform_action(GameAction::CastSpell {
        card_id: aura,
        target: Some(Target::Permanent(victim)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("song");
    drain_stack(g);
}

/// CR 113.10b — a sung Grafdigger's Cage (any nonland permanent, not only a
/// creature, can be stripped) locks no reanimation.
#[test]
fn cr_113_10b_a_sung_grafdiggers_cage_lets_a_reanimation_through() {
    for stripped in [false, true] {
        let mut g = two_player_game();
        let cage = g.add_card_to_battlefield(1, catalog::grafdiggers_cage());
        if stripped {
            sing(&mut g, cage);
        }
        let bear = g.add_card_to_graveyard(0, catalog::grizzly_bears());
        let body = Effect::Move {
            what: Selector::Target(0),
            to: ZoneDest::Battlefield { controller: PlayerRef::You, tapped: false },
        };
        g.resolve_effect(&body, &EffectContext::for_ability(bear, 0, Some(Target::Permanent(bear)))).expect("move");
        assert_eq!(g.battlefield_find(bear).is_some(), stripped, "stripped: {stripped}");
    }
}

/// CR 704.5j + 113.10b — a sung Mirror Box no longer turns off the legend
/// rule for its controller.
#[test]
fn cr_704_5j_a_sung_mirror_box_restores_the_legend_rule() {
    for stripped in [false, true] {
        let mut g = two_player_game();
        let mbox = g.add_card_to_battlefield(0, catalog::mirror_box());
        if stripped {
            sing(&mut g, mbox);
        }
        g.add_card_to_battlefield(0, catalog::kalitas_traitor_of_ghet());
        g.add_card_to_battlefield(0, catalog::kalitas_traitor_of_ghet());
        g.check_state_based_actions();
        let n = g.battlefield.iter().filter(|c| c.definition.name.starts_with("Kalitas")).count();
        assert_eq!(n, if stripped { 1 } else { 2 }, "stripped: {stripped}");
    }
}

/// CR 701.19 + 113.10b — a frogged Mossbridge Troll is destroyed: its
/// "regenerate instead" is gone (`has_regeneration` read the printed list).
#[test]
fn cr_701_19_a_stripped_mossbridge_troll_doesnt_regenerate() {
    for stripped in [false, true] {
        let mut g = two_player_game();
        let troll = g.add_card_to_battlefield(0, catalog::mossbridge_troll());
        if stripped {
            frog(&mut g, troll);
        }
        g.resolve_effect(
            &Effect::Destroy { what: Selector::Target(0) },
            &EffectContext::for_ability(troll, 1, Some(Target::Permanent(troll))),
        )
        .expect("destroy");
        assert_eq!(g.battlefield_find(troll).is_none(), stripped, "stripped: {stripped}");
    }
}

/// CR 704.3 — state-based actions wait for a player to receive priority. A copy of a legend that enters with a counter
/// (or gets one) used to meet the legend rule before the effect that made it was done.
#[test]
fn cr_704_3_the_legend_rule_waits_for_the_resolution_to_end() {
    use crabomination::card::{CounterType, SelectionRequirement as R};
    use crabomination::effect::{Effect, PlayerRef, Selector, Value, shortcut::token_copy_of};
    use crabomination::game::effects::EffectContext;
    for def in [catalog::isamaru_hound_of_konda(), catalog::denry_klin_editor_in_chief()] {
        let mut g = multi_player_game(3);
        let name = def.name;
        let model = g.add_card_to_battlefield(0, def);
        let of_that_name = Selector::EachPermanent(R::HasName(name.into()));
        let body = Effect::Seq(vec![
            token_copy_of(PlayerRef::You, Value::ONE, Selector::This),
            Effect::AddCounter { what: Selector::LastCreatedToken, kind: CounterType::PlusOnePlusOne, amount: Value::ONE },
            Effect::GainLife { who: Selector::You, amount: Value::CountOf(std::sync::Arc::new(of_that_name)) },
        ]);
        let life = g.players[0].life;
        g.resolve_effect(&body, &EffectContext::for_ability(model, 0, None)).unwrap();
        assert_eq!(g.players[0].life, life + 2, "{name}: both are there as it resolves");
        g.check_state_based_actions();
        assert_eq!(g.battlefield.iter().filter(|c| c.definition.name == name).count(), 1, "{name}: then one is");
    }
}

/// CR 701.21a / 603.2 — a creature sacrificed to cast a spell dies as any other does: a "whenever a creature dies" and a
/// "whenever you sacrifice a creature" each hear it once, whatever the cost is called (emerge, offering, bargain,
/// "rather than pay").
#[test]
fn cr_701_21_a_creature_sacrificed_to_a_cost_is_heard() {
    let alternative = |card_id| GameAction::CastSpellAlternative {
        card_id,
        pitch_card: None,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
    };
    for (spell, fodder) in [
        (catalog::wretched_gryff(), catalog::grizzly_bears()),
        (catalog::patron_of_the_akki(), catalog::goblin_instigator()),
        (catalog::dark_triumph(), catalog::grizzly_bears()),
        (catalog::torch_the_tower(), catalog::ornithopter()),
    ] {
        let name = spell.name;
        let mut g = two_player_game();
        g.add_card_to_battlefield(0, catalog::swamp());
        let theirs = g.add_card_to_battlefield(1, catalog::blood_artist());
        let fodder = g.add_card_to_battlefield(0, fodder);
        let spell = g.add_card_to_hand(0, spell);
        for c in crabomination::mana::Color::ALL {
            g.players[0].mana_pool.add(c, 9);
        }
        let action = if name == "Torch the Tower" {
            GameAction::CastSpellBargain {
                card_id: spell,
                sacrifice: Some(fodder),
                target: Some(Target::Permanent(theirs)),
                additional_targets: vec![],
                mode: None,
                x_value: None,
            }
        } else {
            alternative(spell)
        };
        let events = g.perform_action(action).unwrap_or_else(|e| panic!("{name}: {e:?}"));
        assert!(g.battlefield_find(fodder).is_none(), "{name}");
        let heard = |f: fn(&GameEvent, CardId) -> bool| events.iter().filter(|e| f(e, fodder)).count();
        let died = heard(|e, id| matches!(e, GameEvent::CreatureDied { card_id } if *card_id == id));
        let sacrificed = heard(|e, id| matches!(e, GameEvent::CreatureSacrificed { card_id, .. } if *card_id == id));
        assert_eq!((sacrificed, died), (1, 1), "{name}");
        drain_stack(&mut g);
        assert_eq!(g.players[1].life, 21, "{name}: Blood Artist heard it once");
    }
}

/// CR 714.4 / 701.21a — a creature Saga sacrificed after its last chapter dies, once.
#[test]
fn cr_714_4_a_creature_saga_dies_of_its_last_chapter() {
    let mut g = two_player_game();
    g.add_card_to_battlefield(1, catalog::blood_artist());
    let saga = g.add_card_to_battlefield(0, catalog::summon_valefor());
    let last = g.battlefield_find(saga).unwrap().definition.saga_chapters.iter().map(|(n, _)| *n).max().unwrap();
    let kind = crabomination::card::CounterType::Lore;
    g.battlefield_find_mut(saga).unwrap().add_counters(kind, last);
    let events = g.check_state_based_actions();
    let died = events.iter().filter(|e| matches!(e, GameEvent::CreatureDied { card_id } if *card_id == saga)).count();
    assert!(g.battlefield_find(saga).is_none());
    assert_eq!(died, 1);
}
