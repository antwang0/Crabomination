//! The last seated cards against their own rulings, second half (two-hundred-twenty-eighth).

mod part_5 {
    use crabomination::card::{CardId, CounterType, CreatureType, Keyword};
    use crabomination::catalog;
    use crabomination::decision::DecisionAnswer;
    use crabomination::effect::{Effect, PlayerRef, Selector, ZoneDest};
    use crabomination::game::effects::EffectContext;
    use crabomination::game::types::{Attack, AttackTarget, GameAction, Target, TurnStep};
    use crabomination::game::{GameState, drain_stack};
    use crabomination::mana::Color;

    use super::super::cmdr_kit::*;

    fn exile_it() -> Effect {
        Effect::Move { what: Selector::This, to: ZoneDest::Exile }
    }

    /// Seat 0 declares `attacker` at `seat` and nobody has passed yet.
    fn declare(g: &mut GameState, attacker: CardId, seat: usize) {
        g.step = TurnStep::DeclareAttackers;
        g.priority.player_with_priority = 0;
        let attack = Attack { attacker, target: AttackTarget::Player(seat) };
        g.perform_action(GameAction::DeclareAttackers(vec![attack])).unwrap();
    }

    /// Seat 0 casts `card` and nobody has passed yet.
    fn announce(g: &mut GameState, card: CardId, targets: &[Target]) {
        flood(g, 0);
        g.perform_action(GameAction::CastSpell {
            card_id: card,
            target: targets.first().cloned(),
            additional_targets: targets.iter().skip(1).cloned().collect(),
            mode: None,
            x_value: None,
        })
        .unwrap();
    }

    /// "Remove a counter from this. If you do, …": killed in response, it has none to
    /// remove, whatever it last had.
    #[test]
    fn a_departed_source_has_no_counters_to_remove() {
        for dead in [false, true] {
            let mut g = pod(2);
            let nazar = ready(&mut g, 0, catalog::nazar_the_velvet_fang());
            g.battlefield_find_mut(nazar).unwrap().add_counters(CounterType::Feeding, 3);
            script(&mut g, [yes()]);
            declare(&mut g, nazar, 1);
            if dead {
                destroy(&mut g, nazar);
            }
            drain_stack(&mut g);
            assert_eq!((cards(&g, 0), life(&g, 0)), if dead { (0, 20) } else { (3, 17) }, "Nazar, dead: {dead}");

            let mut g = pod(2);
            let walker = ready(&mut g, 0, catalog::slumbering_walker());
            g.battlefield_find_mut(walker).unwrap().add_counters(CounterType::MinusOneMinusOne, 2);
            let small = bury(&mut g, 0, catalog::grizzly_bears());
            script(&mut g, [yes()]);
            g.step = TurnStep::End;
            g.fire_step_triggers(TurnStep::End);
            if dead {
                destroy(&mut g, walker);
            }
            drain_stack(&mut g);
            assert_eq!(on_board(&g, small), !dead, "Slumbering Walker, dead: {dead}");

            let mut g = pod(2);
            let mob = ready(&mut g, 0, catalog::noosegraf_mob());
            g.battlefield_find_mut(mob).unwrap().add_counters(CounterType::PlusOnePlusOne, 5);
            let spell = hand(&mut g, 0, catalog::divination());
            announce(&mut g, spell, &[]);
            if dead {
                destroy(&mut g, mob);
            }
            drain_stack(&mut g);
            assert_eq!(tokens(&g, 0).len(), usize::from(!dead), "Noosegraf Mob, dead: {dead}");

            // "If no counters were removed this way, … draw a card."
            let mut g = pod(2);
            let bounty = ready(&mut g, 0, catalog::bounty_of_the_luxa());
            g.battlefield_find_mut(bounty).unwrap().add_counters(CounterType::Flood, 1);
            g.fire_step_triggers(TurnStep::PreCombatMain);
            if dead {
                destroy(&mut g, bounty);
            }
            drain_stack(&mut g);
            assert_eq!(cards(&g, 0), usize::from(dead), "Bounty of the Luxa, dead: {dead}");
        }
    }

    /// CR 603.4: Ichorplate Golem asks again whether the creature has an oil counter.
    #[test]
    fn ichorplate_golem_asks_for_oil_again() {
        for wiped in [false, true] {
            let mut g = pod(2);
            ready(&mut g, 0, catalog::ichorplate_golem());
            let mantis = bury(&mut g, 0, catalog::lattice_blade_mantis());
            let enter = Effect::Move {
                what: Selector::This,
                to: ZoneDest::Battlefield { controller: PlayerRef::You, tapped: false },
            };
            let ev = g.resolve_effect(&enter, &EffectContext::for_ability(mantis, 0, None)).unwrap();
            g.dispatch_triggers_for_events(&ev);
            assert_eq!(count(&g, mantis, CounterType::Oil), 2);
            if wiped {
                g.battlefield_find_mut(mantis).unwrap().remove_counters(CounterType::Oil, 2);
            }
            drain_stack(&mut g);
            assert_eq!(count(&g, mantis, CounterType::Oil), if wiped { 0 } else { 3 });
        }
    }

    /// "If its mana value was …" is the permanent's, not the card's: a bounced token's is 0, and so
    /// is a face-down creature's.
    #[test]
    fn its_mana_value_was_the_permanents() {
        let mut g = pod(2);
        let adept = ready(&mut g, 0, catalog::flamespeaker_adept());
        enters(&mut g, 1, catalog::alirios_enraptured());
        let token = tokens(&g, 1)[0];
        cast(&mut g, catalog::perilous_voyage(), &[perm(token)]);
        assert!(!on_board(&g, token));
        assert_eq!(pt(&g, adept).0, 4, "scried");

        let mut g = pod(2);
        let angel = ready(&mut g, 1, catalog::serra_angel());
        g.battlefield_find_mut(angel).unwrap().turn_face_down();
        cast(&mut g, catalog::vindictive_triumph(), &[perm(angel)]);
        assert_eq!(g.battlefield_find(angel).map(|c| c.controller), Some(0));
    }

    /// Drop of Honey, Porphyry Nodes: of those tied for least power, one without indestructible.
    #[test]
    fn the_least_creature_is_one_that_can_be_destroyed() {
        for def in [catalog::drop_of_honey(), catalog::porphyry_nodes()] {
            for first in [0, 1] {
                let name = def.name;
                let mut g = pod(2);
                ready(&mut g, 0, def.clone());
                let myr = ready(&mut g, 1, catalog::darksteel_myr());
                let thopter = ready(&mut g, 1, catalog::ornithopter());
                script(&mut g, [DecisionAnswer::Cards(vec![[myr, thopter][first]])]);
                upkeep(&mut g, 0);
                assert_eq!((on_board(&g, myr), on_board(&g, thopter)), (true, false), "{name}");
            }
        }
    }

    /// Hazezon Tamar exiles what is both a Sand and a Warrior.
    #[test]
    fn hazezon_exiles_sand_warriors_only() {
        let mut g = pod(2);
        let of = |types: Vec<CreatureType>| {
            let mut def = catalog::grizzly_bears();
            def.subtypes.creature_types = types;
            def
        };
        let hazezon = ready(&mut g, 0, catalog::hazezon_tamar());
        let sand = ready(&mut g, 1, of(vec![CreatureType::Sand]));
        let both = ready(&mut g, 1, of(vec![CreatureType::Sand, CreatureType::Warrior]));
        destroy(&mut g, hazezon);
        assert_eq!((on_board(&g, sand), on_board(&g, both)), (true, false));
    }

    /// Kayla's Music Box: "cards you own exiled with" it, not another player's.
    #[test]
    fn kaylas_music_box_plays_your_own_cards() {
        let mut g = pod(2);
        let music = ready(&mut g, 0, catalog::kaylas_music_box());
        let [mine, theirs] = [0, 1].map(|seat| {
            let id = g.add_card_to_exile(seat, catalog::divination());
            g.exile.iter_mut().find(|c| c.id == id).unwrap().exiled_with = Some(music);
            id
        });
        assert!(activate(&mut g, music, 1, &[]));
        let playable = |id| g.exile.iter().find(|c| c.id == id).unwrap().may_play_until.is_some();
        assert_eq!((playable(mine), playable(theirs)), (true, false));
    }

    /// CR 707.10: a copy wasn't cast, so not "during your main phase" either.
    #[test]
    fn a_copied_careful_consideration_discards_three() {
        let mut g = pod(2);
        let spell = hand(&mut g, 0, catalog::careful_consideration());
        announce(&mut g, spell, &[Target::Player(0)]);
        cast(&mut g, catalog::twincast(), &[perm(spell)]);
        assert_eq!(cards(&g, 0), 3, "four less three, then four less two");
    }

    /// CR 608.2b: a target card that left the graveyard is illegal and stays where it went; Foul
    /// Renewal then has no card returned to measure.
    #[test]
    fn a_graveyard_target_that_left_is_left_alone() {
        let mut g = pod(2);
        let bear = bury(&mut g, 0, catalog::grizzly_bears());
        let angel = ready(&mut g, 1, catalog::serra_angel());
        let spell = hand(&mut g, 0, catalog::foul_renewal());
        announce(&mut g, spell, &[perm(bear), perm(angel)]);
        resolve(&mut g, &exile_it(), bear, 1);
        drain_stack(&mut g);
        assert!(exiled(&g, bear));
        assert_eq!(pt(&g, angel), (4, 4));
    }

    /// CR 603.4, eminence: an Edgar Markov that has left makes no Vampire.
    #[test]
    fn a_departed_edgar_makes_no_vampire() {
        for dead in [false, true] {
            let mut g = pod(2);
            let edgar = ready(&mut g, 0, catalog::edgar_markov());
            let spell = hand(&mut g, 0, catalog::bloodcrazed_paladin());
            announce(&mut g, spell, &[]);
            if dead {
                destroy(&mut g, edgar);
            }
            drain_stack(&mut g);
            assert_eq!(tokens(&g, 0).len(), usize::from(!dead), "dead: {dead}");
        }
    }

    /// Calibrated Blast is cast without a target: it is picked once the card has been revealed.
    #[test]
    fn calibrated_blast_aims_after_the_reveal() {
        let mut g = pod(2);
        on_top(&mut g, 0, catalog::serra_angel());
        assert!(catalog::calibrated_blast().keywords.iter().any(|k| matches!(k, Keyword::Flashback(_))));
        let spell = hand(&mut g, 0, catalog::calibrated_blast());
        announce(&mut g, spell, &[]);
        drain_stack(&mut g);
        assert_eq!(life(&g, 1), 15);
    }

    /// CR 110.2a: the dead creature's controller returns Traveling Plague, so it enters under their control.
    #[test]
    fn traveling_plague_changes_hands() {
        let mut g = pod(2);
        let host = ready(&mut g, 1, catalog::grizzly_bears());
        let next = ready(&mut g, 0, catalog::serra_angel());
        let plague = cast(&mut g, catalog::traveling_plague(), &[perm(host)]);
        cast(&mut g, catalog::murder(), &[perm(host)]);
        let back = g.battlefield_find(plague).unwrap();
        assert_eq!((back.controller, back.attached_to), (1, Some(next)));
    }

    /// Tablet of the Guilds' life comes though the Tablet left with the trigger on the stack.
    #[test]
    fn a_departed_tablet_still_knows_its_colors() {
        let mut g = pod(2);
        let tablet = ready(&mut g, 0, catalog::tablet_of_the_guilds());
        g.battlefield_find_mut(tablet).unwrap().chosen_colors = vec![Color::Blue, Color::Red];
        let spell = hand(&mut g, 0, catalog::divination());
        announce(&mut g, spell, &[]);
        destroy(&mut g, tablet);
        drain_stack(&mut g);
        assert_eq!(life(&g, 0), 21);
    }

    /// Wasteful Harvest finds a card milled this way in exile (CR 701.17c).
    #[test]
    fn a_milled_card_is_found_in_exile() {
        let mut g = pod(2);
        ready(&mut g, 1, catalog::leyline_of_the_void());
        let bear = on_top(&mut g, 0, catalog::grizzly_bears());
        let had = cards(&g, 0);
        script(&mut g, [DecisionAnswer::Cards(vec![bear])]);
        cast(&mut g, catalog::wasteful_harvest(), &[]);
        assert!(in_hand(&g, 0, bear));
        assert_eq!(cards(&g, 0), had + 1);
    }

    /// CR 508.4: Winota's controller picks what the Human attacks.
    #[test]
    fn winotas_human_attacks_whom_you_please() {
        let mut g = pod(3);
        g.players[0].wants_ui = true;
        ready(&mut g, 0, catalog::winota_joiner_of_forces());
        let bear = ready(&mut g, 0, catalog::grizzly_bears());
        let human = on_top(&mut g, 0, catalog::elite_vanguard());
        declare(&mut g, bear, 1);
        for answer in [DecisionAnswer::Cards(vec![human]), DecisionAnswer::Target(Target::Player(2))] {
            while g.pending_decision.is_none() {
                g.perform_action(GameAction::PassPriority).unwrap();
            }
            g.perform_action(GameAction::SubmitDecision(answer)).unwrap();
        }
        let at = g.attacking.iter().find(|a| a.attacker == human).map(|a| a.target);
        assert_eq!(at, Some(AttackTarget::Player(2)));
        assert!(tapped(&g, human) && has(&g, human, Keyword::Indestructible));
    }

    /// Fiery Annihilation leaves an Equipment that has come off the creature.
    #[test]
    fn fiery_annihilation_leaves_a_loose_equipment() {
        for dead in [false, true] {
            let mut g = pod(2);
            let bear = ready(&mut g, 1, catalog::grizzly_bears());
            let bow = ready(&mut g, 1, catalog::heart_piercer_bow());
            g.battlefield_find_mut(bow).unwrap().attached_to = Some(bear);
            let spell = hand(&mut g, 0, catalog::fiery_annihilation());
            announce(&mut g, spell, &[perm(bear), perm(bow)]);
            if dead {
                destroy(&mut g, bear);
            }
            drain_stack(&mut g);
            assert_eq!(on_board(&g, bow), dead);
        }
    }
}

mod part_6 {
    use crabomination::card::{CardId, Keyword};
    use crabomination::catalog;
    use crabomination::decision::DecisionAnswer;
    use crabomination::effect::{Effect, Selector};
    use crabomination::game::effects::EffectContext;
    use crabomination::game::types::GameEvent;
    use crabomination::game::{GameAction, GameState, drain_stack};
    use crabomination::mana::Color;

    use super::super::cmdr_kit::*;

    /// `effect` resolves for `seat` and its triggers go on the stack, unresolved.
    fn step(g: &mut GameState, effect: &Effect, source: CardId, seat: usize) {
        let ev = g.resolve_effect(effect, &EffectContext::for_ability(source, seat, None)).unwrap();
        g.dispatch_triggers_for_events(&ev);
    }

    /// Karmic Justice answers the opponent who did the destroying, not another one.
    #[test]
    fn karmic_justice_answers_the_destroyer() {
        let mut g = pod(3);
        ready(&mut g, 0, catalog::karmic_justice());
        let stone = ready(&mut g, 0, catalog::catalyst_stone());
        let bystander = ready(&mut g, 1, catalog::serra_angel());
        let theirs = ready(&mut g, 2, catalog::grizzly_bears());
        script(&mut g, [yes()]);
        step(&mut g, &Effect::Destroy { what: Selector::This }, stone, 2);
        drain_stack(&mut g);
        assert!(on_board(&g, bystander));
        assert!(!on_board(&g, theirs));
    }

    /// Aurelia's Vindicator exiles *up to* X: a surplus X doesn't reach its controller's own creatures.
    #[test]
    fn aurelias_vindicator_exiles_up_to_x() {
        let mut g = pod(2);
        let angel = ready(&mut g, 0, catalog::aurelias_vindicator());
        let mine = ready(&mut g, 0, catalog::grizzly_bears());
        let theirs = ready(&mut g, 1, catalog::hill_giant());
        g.battlefield_find_mut(angel).unwrap().cast_x_value = 3;
        g.dispatch_triggers_for_events(&[GameEvent::TurnedFaceUp { card_id: angel }]);
        drain_stack(&mut g);
        assert!(exiled(&g, theirs));
        assert!(on_board(&g, mine));
    }

    /// Kinzu of the Bleak Coven: with the dead card gone from the graveyard there is nothing to exile,
    /// so no life is paid and no copy is made.
    #[test]
    fn kinzu_needs_the_card_to_exile() {
        for gone in [false, true] {
            let mut g = pod(2);
            ready(&mut g, 0, catalog::kinzu_of_the_bleak_coven());
            let bear = ready(&mut g, 0, catalog::grizzly_bears());
            script(&mut g, [yes()]);
            step(&mut g, &Effect::Destroy { what: Selector::This }, bear, 0);
            if gone {
                step(&mut g, &Effect::Exile { what: Selector::This }, bear, 1);
            }
            let before = life(&g, 0);
            drain_stack(&mut g);
            assert_eq!((before - life(&g, 0), tokens(&g, 0).len()), if gone { (0, 0) } else { (2, 1) });
        }
    }

    /// CR 702.11d — Odric, Blood-Cursed counts hexproof from black as hexproof, beside first strike.
    #[test]
    fn odric_counts_hexproof_from_a_color() {
        let mut g = pod(2);
        ready(&mut g, 0, catalog::knight_of_grace());
        enters(&mut g, 0, catalog::odric_blood_cursed());
        assert_eq!(named(&g, "Blood"), 2);
    }

    /// Animist's Might is cheaper for a legendary creature you control, not for an opponent's.
    #[test]
    fn animists_might_discount_is_for_your_legend() {
        for yours in [true, false] {
            let mut g = pod(2);
            let (a, b) = if yours {
                (catalog::isamaru_hound_of_konda(), catalog::grizzly_bears())
            } else {
                (catalog::grizzly_bears(), catalog::isamaru_hound_of_konda())
            };
            let mine = ready(&mut g, 0, a);
            let theirs = ready(&mut g, 1, b);
            let spell = hand(&mut g, 0, catalog::animists_might());
            g.players[0].mana_pool.add(Color::Green, 1);
            let cast = g.perform_action(GameAction::CastSpell {
                card_id: spell,
                target: Some(perm(mine)),
                additional_targets: vec![perm(theirs)],
                mode: None,
                x_value: None,
            });
            assert_eq!(cast.is_ok(), yours);
        }
    }

    /// CR 104.4a — Triskaidekaphobia with everyone at 13: all lose at once, a draw.
    #[test]
    fn triskaidekaphobia_over_a_table_at_thirteen_is_a_draw() {
        let mut g = pod(3);
        ready(&mut g, 0, catalog::triskaidekaphobia());
        for p in &mut g.players {
            p.life = 13;
        }
        upkeep(&mut g, 0);
        assert_eq!(g.game_over, Some(None));
    }

    /// Rashka the Slayer: one black creature among those it blocks is enough, and it swells once.
    #[test]
    fn rashka_blocking_two_needs_one_black() {
        let mut g = pod(2);
        ready(&mut g, 1, catalog::brave_the_sands());
        let rashka = ready(&mut g, 1, catalog::rashka_the_slayer());
        let white = ready(&mut g, 0, catalog::savannah_lions());
        let black = ready(&mut g, 0, catalog::walking_corpse());
        assert!(attack_all(&mut g, &[(white, 1), (black, 1)]));
        assert!(block(&mut g, &[(rashka, white), (rashka, black)]));
        assert_eq!(pt(&g, rashka), (4, 5));
    }

    /// CR 701.17b — "you may mill two cards" isn't offered over a library of one.
    #[test]
    fn an_optional_mill_needs_the_cards() {
        for left in [1, 2] {
            let mut g = pod(2);
            g.players[0].library.clear();
            for _ in 0..left {
                g.add_card_to_library(0, catalog::island());
            }
            script(&mut g, [yes()]);
            enters(&mut g, 0, catalog::daggerfang_duo());
            assert_eq!(g.players[0].library.len(), if left == 1 { 1 } else { 0 });
        }
    }

    /// Ballroom Brawlers: first strike or lifelink is chosen as the ability resolves, and both gain it.
    #[test]
    fn ballroom_brawlers_choose_on_resolution() {
        let mut g = pod(2);
        let brawlers = ready(&mut g, 0, catalog::ballroom_brawlers());
        let bear = ready(&mut g, 0, catalog::grizzly_bears());
        script(&mut g, [DecisionAnswer::Amount(1)]);
        assert!(attack(&mut g, brawlers, 1));
        for id in [brawlers, bear] {
            assert!(has(&g, id, Keyword::Lifelink));
            assert!(!has(&g, id, Keyword::FirstStrike));
        }
    }
}

mod part_7 {
    use super::super::cmdr_kit::*;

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
}

mod part_8 {
    use crabomination::card::{CardDefinition, CardId, CounterType};
    use crabomination::catalog;
    use crabomination::decision::DecisionAnswer;
    use crabomination::effect::{Duration, Effect, Selector, Value};
    use crabomination::game::types::{GameAction, TurnStep};
    use crabomination::game::effects::EffectContext;
    use crabomination::game::{GameState, drain_stack};

    use super::super::cmdr_kit::*;

    fn bear() -> CardDefinition {
        catalog::grizzly_bears()
    }

    /// Seat `to` gains control of `id` for good.
    fn steal(g: &mut GameState, id: CardId, to: usize) {
        resolve(g, &Effect::GainControl { what: Selector::This, to: None, duration: Duration::Permanent }, id, to);
        assert_eq!(g.battlefield_find(id).unwrap().controller, to);
    }

    /// CR 613.4a — "power and toughness are each equal to …" is set first: a later
    /// base 1/1 overwrites it instead of being added to.
    #[test]
    fn a_counted_power_is_a_characteristic_defining_ability() {
        let shrunk = |g: &mut GameState, id: CardId, name: &str| {
            let small = Effect::SetBasePT { what: Selector::This, power: Value::ONE, toughness: Value::ONE, duration: Duration::EndOfTurn };
            resolve(g, &small, id, 0);
            assert_eq!(pt(g, id), (1, 1), "{name}");
        };
        for (def, before) in [
            (catalog::detritivore(), (1, 1)),
            (catalog::robobrain_war_mind(), (2, 5)),
            (catalog::uchuulon(), (1, 4)),
        ] {
            let mut g = pod(2);
            bury(&mut g, 1, catalog::evolving_wilds());
            hand(&mut g, 0, bear());
            hand(&mut g, 0, bear());
            let name = def.name;
            let id = ready(&mut g, 0, def);
            assert_eq!(pt(&g, id), before, "{name}");
            shrunk(&mut g, id, name);
        }
        for (def, sized) in [(catalog::doomed_artisan(), 1), (catalog::vernal_sovereign(), 2), (catalog::thousand_moons_smithy(), 2)] {
            let mut g = pod(2);
            let name = def.name;
            enters(&mut g, 0, def);
            if tokens(&g, 0).is_empty() {
                end_step(&mut g, 0);
            }
            let token = tokens(&g, 0)[0];
            assert_eq!(pt(&g, token), (sized, sized), "{name}");
            shrunk(&mut g, token, name);
        }
    }

    /// "If you have fewer than six cards in your library … the ability will do nothing."
    #[test]
    fn saint_katherine_needs_six_cards_to_hide_among() {
        let mut g = pod(2);
        while g.players[0].library.len() > 5 {
            g.players[0].library.pop();
        }
        let saint = ready(&mut g, 0, catalog::triumph_of_saint_katherine());
        destroy(&mut g, saint);
        assert!(in_graveyard(&g, 0, saint));
    }

    /// Muddle's myriad comes with the copy: no target, no myriad.
    #[test]
    fn muddle_without_a_target_has_no_myriad() {
        let mut g = pod(3);
        let muddle = ready(&mut g, 0, catalog::muddle_the_ever_changing());
        cast(&mut g, catalog::opt(), &[]);
        assert!(attack(&mut g, muddle, 1));
        assert!(tokens(&g, 0).is_empty());
    }

    /// "Triggers and deals damage only if you sacrifice it while resolving" (ruling).
    #[test]
    fn lavabrink_floodgates_already_gone_deals_nothing() {
        let mut g = pod(2);
        let gates = ready(&mut g, 0, catalog::lavabrink_floodgates());
        g.battlefield_find_mut(gates).unwrap().add_counters(CounterType::Doom, 3);
        let bear = ready(&mut g, 1, bear());
        g.step = TurnStep::Upkeep;
        g.fire_step_triggers(TurnStep::Upkeep);
        assert_eq!(g.stack.len(), 1);
        destroy(&mut g, gates);
        assert!(on_board(&g, bear));
    }

    /// CR 603.12 — Nevinyrral's "when you do" waits on the stack for a response.
    #[test]
    fn nevinyrrals_disk_is_a_reflexive_trigger() {
        let mut g = pod(2);
        let nev = ready(&mut g, 0, catalog::nevinyrral_urborg_tyrant());
        let bear = ready(&mut g, 1, bear());
        flood(&mut g, 0);
        script(&mut g, [yes()]);
        let ev = g.resolve_effect(&Effect::Destroy { what: Selector::This }, &EffectContext::for_ability(nev, 0, None)).unwrap();
        g.dispatch_triggers_for_events(&ev);
        assert_eq!(g.stack.len(), 1);
        g.priority.player_with_priority = 0;
        for _ in 0..2 {
            g.perform_action(GameAction::PassPriority).unwrap();
        }
        assert!(on_board(&g, bear), "paid, the payoff not yet resolved");
        assert_eq!(g.stack.len(), 1);
        drain_stack(&mut g);
        assert!(!on_board(&g, bear));
    }

    /// The creature is sacrificed first, so a Mondrak doubles nothing on its way out.
    #[test]
    fn mercy_killing_sacrifices_before_it_pays() {
        let mut g = pod(2);
        let mondrak = ready(&mut g, 1, catalog::mondrak_glory_dominus());
        cast(&mut g, catalog::mercy_killing(), &[perm(mondrak)]);
        assert!(!on_board(&g, mondrak));
        assert_eq!(tokens(&g, 1).len(), 4);
    }

    /// CR 701.21a — a delayed "sacrifice it" does nothing once you've lost control of it.
    #[test]
    fn a_stolen_creature_is_not_sacrificed_at_the_end_step() {
        let mut g = pod(3);
        let wurm = ready(&mut g, 1, catalog::craw_wurm());
        let thrall = hand(&mut g, 0, catalog::in_thrall_to_the_pit());
        flood(&mut g, 0);
        let kicked = GameAction::CastSpellKicked { card_id: thrall, target: Some(perm(wurm)), additional_targets: vec![], mode: None, x_value: None };
        g.perform_action(kicked).unwrap();
        drain_stack(&mut g);
        assert_eq!(g.battlefield_find(wurm).unwrap().controller, 0);
        steal(&mut g, wurm, 2);
        end_step(&mut g, 0);
        assert!(on_board(&g, wurm));

        let mut g = pod(2);
        let alarmist = ready(&mut g, 0, catalog::skirk_alarmist());
        let hidden = ready(&mut g, 0, catalog::sootfeather_flock());
        g.battlefield_find_mut(hidden).unwrap().turn_face_down();
        assert!(activate(&mut g, alarmist, 0, &[perm(hidden)]));
        steal(&mut g, hidden, 1);
        end_step(&mut g, 0);
        assert!(on_board(&g, hidden));
    }

    /// "Checks at each end step whether it was kicked": its new controller's, too.
    #[test]
    fn skizzik_leaves_whoever_controls_it() {
        for (kicked, stays) in [(false, false), (true, true)] {
            let mut g = pod(2);
            let skizzik = ready(&mut g, 0, catalog::skizzik());
            g.battlefield_find_mut(skizzik).unwrap().kicked = kicked;
            steal(&mut g, skizzik, 1);
            end_step(&mut g, 0);
            assert_eq!(on_board(&g, skizzik), stays, "kicked: {kicked}");
        }
    }

    /// Pest Control destroys everything at once: a dying Disciple hears the artifact beside it.
    #[test]
    fn pest_control_destroys_all_at_once() {
        let mut g = pod(2);
        ready(&mut g, 0, catalog::disciple_of_the_vault());
        ready(&mut g, 0, catalog::ornithopter());
        script(&mut g, [yes()]);
        cast(&mut g, catalog::pest_control(), &[]);
        assert_eq!(life(&g, 1), 19);
    }

    /// CR 608.2h — the Borgs count the copy's mana value as it last existed, not the card's.
    #[test]
    fn deliver_from_chaos_reads_the_permanent_as_it_was() {
        let mut g = pod(2);
        let wurm = ready(&mut g, 1, catalog::craw_wurm());
        let copy = ready(&mut g, 1, bear());
        let become_wurm = Effect::BecomeCopyOfFor {
            what: Selector::This,
            source: Selector::ExactObjects(vec![wurm]),
            duration: Duration::EndOfTurn,
            non_legendary: false,
        };
        resolve(&mut g, &become_wurm, copy, 1);
        cast(&mut g, catalog::deliver_from_chaos(), &[perm(copy)]);
        assert_eq!(tokens(&g, 0).len(), 6);
    }

    /// Triumph of Ferocity always triggers; the greatest power is asked as it resolves (ruling).
    #[test]
    fn triumph_of_ferocity_asks_on_resolution() {
        let mut g = pod(2);
        ready(&mut g, 0, catalog::triumph_of_ferocity());
        ready(&mut g, 0, bear());
        let wurm = ready(&mut g, 1, catalog::craw_wurm());
        let had = cards(&g, 0);
        g.step = TurnStep::Upkeep;
        g.fire_step_triggers(TurnStep::Upkeep);
        destroy(&mut g, wurm);
        assert_eq!(cards(&g, 0), had + 1);
    }

    /// CR 400.7 — a Firemane Angel that died in response is another object: no life.
    #[test]
    fn firemane_angel_gone_in_response_gains_nothing() {
        let mut g = pod(2);
        let angel = ready(&mut g, 0, catalog::firemane_angel());
        g.step = TurnStep::Upkeep;
        g.fire_step_triggers(TurnStep::Upkeep);
        assert_eq!(g.stack.len(), 1);
        script(&mut g, [yes()]);
        destroy(&mut g, angel);
        assert_eq!(life(&g, 0), 20);
    }

    /// CR 303.4f — Nomad Mythmaker's host is one the Aura can enchant; with none it stays (CR 303.4g).
    #[test]
    fn nomad_mythmaker_picks_a_legal_host() {
        let mut g = pod(2);
        let nomad = ready(&mut g, 0, catalog::nomad_mythmaker());
        let knight = ready(&mut g, 0, catalog::white_knight());
        let aura = bury(&mut g, 1, catalog::quag_sickness());
        script(&mut g, [DecisionAnswer::Cards(vec![knight])]);
        assert!(activate(&mut g, nomad, 0, &[perm(aura)]));
        assert_eq!(g.battlefield_find(aura).and_then(|c| c.attached_to), Some(nomad));

        let mut g = pod(2);
        let drake = catalog::iridescent_drake();
        let aura = bury(&mut g, 0, catalog::wild_growth());
        enters(&mut g, 0, drake);
        assert!(in_graveyard(&g, 0, aura), "it enchants lands");
    }

    /// Bomb Squad hears the fourth fuse counter however it got there.
    #[test]
    fn bomb_squad_hears_any_fuse_counter() {
        let mut g = pod(2);
        ready(&mut g, 0, catalog::bomb_squad());
        let bear = ready(&mut g, 1, bear());
        g.battlefield_find_mut(bear).unwrap().add_counters(CounterType::Fuse, 3);
        resolve(&mut g, &Effect::AddCounter { what: Selector::This, kind: CounterType::Fuse, amount: Value::ONE }, bear, 1);
        assert!(!on_board(&g, bear));
        assert_eq!(life(&g, 1), 16);
    }

    /// CR 115.4 — "each of X targets" is any target, a battle among them.
    #[test]
    fn meteor_blast_may_hit_a_battle() {
        let mut g = pod(2);
        let battle = ready(&mut g, 1, catalog::invasion_of_zendikar());
        g.battlefield_find_mut(battle).unwrap().add_counters(CounterType::Defense, 9);
        let before = count(&g, battle, CounterType::Defense);
        let blast = hand(&mut g, 0, catalog::meteor_blast());
        assert!(cast_x(&mut g, blast, &[perm(battle)], Some(1), None));
        assert_eq!(count(&g, battle, CounterType::Defense), before - 4);
    }
}
