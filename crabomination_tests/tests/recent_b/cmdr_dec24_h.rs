//! Attachments' own triggers and the last named approximations (two-hundred-twenty-third).

use crabomination::card::{CardDefinition, CardId, CounterType};
use crabomination::catalog;
use crabomination::game::types::{Attack, AttackTarget, StackItem, TurnStep};
use crabomination::effect::{Effect, PlayerRef, Selector, ZoneDest};
use crabomination::game::effects::EffectContext;
use crabomination::game::{GameAction, GameEvent, GameState, Target, drain_stack};

use super::cmdr_kit::*;

fn bear() -> CardDefinition {
    catalog::grizzly_bears()
}

/// `def` under seat 0, attached to seat 1's fresh creature or land.
fn on_theirs(g: &mut GameState, def: CardDefinition, host: CardDefinition) -> (CardId, CardId) {
    let host = ready(g, 1, host);
    let id = ready(g, 0, def);
    let c = g.battlefield_find_mut(id).unwrap();
    c.attached_to = Some(host);
    // An enchantment creature is attached only while bestowed (CR 704.5p).
    c.bestowed = c.definition.is_enchantment() && c.definition.is_creature();
    (id, host)
}

/// (source, controller) of every trigger waiting on the stack.
fn triggers(g: &GameState) -> Vec<(CardId, usize)> {
    g.stack
        .iter()
        .filter_map(|i| match i {
            StackItem::Trigger { source, controller, .. } => Some((*source, *controller)),
            _ => None,
        })
        .collect()
}

/// CR 603.3a — "whenever equipped / enchanted creature …" is the attachment's own ability: its
/// controller's, with the attachment as its source, whoever controls the creature.
#[test]
fn cr_603_3a_an_attachments_trigger_is_its_controllers() {
    type Def = fn() -> CardDefinition;
    let attacks: [Def; 17] = [
        catalog::spiteful_returned,
        catalog::heliods_emissary,
        catalog::nettling_curse,
        catalog::writ_of_passage,
        catalog::lothlorien_blade,
        catalog::mjolnir_storm_hammer,
        catalog::nuka_nuke_launcher,
        catalog::contaminated_bond,
        catalog::seismic_tutelage,
        catalog::chainflail_centipede,
        catalog::tanuki_transplanter,
        catalog::razorfield_ripper,
        catalog::acquired_mutation,
        catalog::captain_americas_shield,
        catalog::greatsword_of_tyr,
        catalog::sinister_possession,
        catalog::anduril_flame_of_the_west,
    ];
    for def in attacks {
        let mut g = pod(2);
        ready(&mut g, 0, bear());
        g.active_player_idx = 1;
        let (id, host) = on_theirs(&mut g, def(), bear());
        g.step = TurnStep::DeclareAttackers;
        g.priority.player_with_priority = 1;
        let swing = vec![Attack { attacker: host, target: AttackTarget::Player(0) }];
        g.perform_action(GameAction::DeclareAttackers(swing)).unwrap();
        assert!(triggers(&g).contains(&(id, 0)), "{}: {:?}", def().name, triggers(&g));
        drain_stack(&mut g);
    }
    let hurt: [Def; 4] = [catalog::hot_soup, catalog::ragged_veins, catalog::druids_call, catalog::spiteful_shadows];
    let tapped: [(Def, Def); 5] = [
        (catalog::contaminated_ground, catalog::island),
        (catalog::spreading_algae, catalog::swamp),
        (catalog::blight, catalog::island),
        (catalog::chronic_flooding, catalog::island),
        (catalog::spirit_shackle, catalog::grizzly_bears),
    ];
    for def in hurt {
        let mut g = pod(2);
        let (id, host) = on_theirs(&mut g, def(), catalog::risen_sanctuary());
        g.dispatch_triggers_for_events(&[GameEvent::DamageDealt {
            amount: 2,
            to_player: None,
            to_card: Some(host),
            combat: false,
            from_controller: None,
            from_card: None,
        }]);
        assert_eq!(triggers(&g), [(id, 0)], "{}", def().name);
        drain_stack(&mut g);
    }
    for (def, host) in tapped {
        let mut g = pod(2);
        let (id, host) = on_theirs(&mut g, def(), host());
        g.dispatch_triggers_for_events(&[GameEvent::PermanentTapped { card_id: host, actor: None, as_attacker: false }]);
        assert_eq!(triggers(&g), [(id, 0)], "{}", def().name);
        drain_stack(&mut g);
    }
}

/// What such a trigger does still lands on the creature and on whoever controls it.
#[test]
fn an_attachments_trigger_reads_its_host() {
    // Combat damage: Celestial Mantle doubles the creature's controller, Destructive Urge asks the
    // damaged player, Thassa's Emissary and Acquisition Octopus draw for their own controller.
    let swing = |def: CardDefinition| {
        let mut g = pod(2);
        g.active_player_idx = 1;
        for _ in 0..3 {
            ready(&mut g, 0, catalog::island());
        }
        let (id, host) = on_theirs(&mut g, def, catalog::risen_sanctuary());
        g.priority.player_with_priority = 1;
        assert!(attack(&mut g, host, 0));
        combat(&mut g);
        (g, id, host)
    };
    let (g, _, _) = swing(catalog::celestial_mantle());
    assert_eq!((life(&g, 0), life(&g, 1)), (9, 40));
    let (g, _, _) = swing(catalog::destructive_urge());
    assert_eq!(named(&g, "Island"), 2);
    for def in [catalog::thassas_emissary, catalog::acquisition_octopus] {
        let (g, _, _) = swing(def());
        assert_eq!((cards(&g, 0), cards(&g, 1)), (1, 0), "{}", def().name);
    }

    // The attack ones that read "it".
    let (g, _, host) = swing(catalog::greatsword_of_tyr());
    assert_eq!(count(&g, host, CounterType::PlusOnePlusOne), 1);
    let (g, _, host) = swing(catalog::chainflail_centipede());
    assert_eq!(pt(&g, host).0, 8 + 2);
    let (g, _, _) = swing(catalog::nettling_curse());
    assert_eq!(life(&g, 1), 17, "its controller loses 3");
    let (g, _, _) = swing(catalog::anduril_flame_of_the_west());
    assert_eq!((tokens(&g, 0).len(), tokens(&g, 1).len()), (2, 0), "its controller's Spirits");

    // Dies: the card goes to its owner's hand.
    for def in [catalog::squees_embrace, catalog::demonic_vigor] {
        let mut g = pod(2);
        let (_, host) = on_theirs(&mut g, def(), bear());
        destroy(&mut g, host);
        assert!(in_hand(&g, 1, host), "{}", def().name);
    }
    // Dealt damage.
    for (def, gone) in [(catalog::hot_soup(), true), (catalog::ragged_veins(), false)] {
        let mut g = pod(2);
        let (_, host) = on_theirs(&mut g, def, catalog::risen_sanctuary());
        cast(&mut g, catalog::shock(), &[perm(host)]);
        assert_eq!((on_board(&g, host), life(&g, 1)), if gone { (false, 20) } else { (true, 18) });
    }
    // Upkeep and draw step of the creature's controller, not the Aura's.
    let mut g = pod(2);
    on_theirs(&mut g, catalog::super_intelligence(), bear());
    upkeep(&mut g, 0);
    assert_eq!((cards(&g, 0), cards(&g, 1)), (0, 0));
    upkeep(&mut g, 1);
    assert_eq!((cards(&g, 0), cards(&g, 1)), (0, 1));
}

/// Of the creatures its host met, the ones with toughness 3 or less go at end of combat.
#[test]
fn infinite_authority_destroys_the_small_one() {
    let mut g = pod(2);
    let lion = ready(&mut g, 0, catalog::risen_sanctuary());
    let aura = ready(&mut g, 0, catalog::infinite_authority());
    g.battlefield_find_mut(aura).unwrap().attached_to = Some(lion);
    let wall = ready(&mut g, 1, catalog::wall_of_stone());
    let small = ready(&mut g, 1, bear());
    assert!(attack(&mut g, lion, 1));
    assert!(block(&mut g, &[(wall, lion), (small, lion)]));
    begin(&mut g, 0, TurnStep::EndCombat);
    assert!(!on_board(&g, small));
    assert!(on_board(&g, wall), "toughness 8");
}

/// CR 611.2c — "lands / artifacts and creatures target player controls don't untap" binds what they control then.
#[test]
fn cr_611_2c_a_player_wide_untap_lock_binds_late_arrivals() {
    let mut g = pod(2);
    cast(&mut g, catalog::mana_vapors(), &[Target::Player(1)]);
    let land = ready(&mut g, 1, catalog::island());
    g.battlefield_find_mut(land).unwrap().tapped = true;
    until(&mut g, 1, TurnStep::Upkeep);
    assert!(tapped(&g, land));

    let mut g = pod(2);
    cast(&mut g, catalog::icebreaker_kraken(), &[]);
    let ring = ready(&mut g, 1, catalog::sol_ring());
    let late = ready(&mut g, 1, bear());
    let isle = ready(&mut g, 1, catalog::island());
    for id in [ring, late, isle] {
        g.battlefield_find_mut(id).unwrap().tapped = true;
    }
    until(&mut g, 1, TurnStep::Upkeep);
    assert_eq!([ring, late, isle].map(|id| tapped(&g, id)), [true, true, false]);
    until(&mut g, 0, TurnStep::Upkeep);
    until(&mut g, 1, TurnStep::Upkeep);
    assert!(!tapped(&g, ring) && !tapped(&g, late), "one untap step");
}

/// "Doesn't untap during its controller's next two untap steps", and no counter to move or remove.
#[test]
fn telekinesis_holds_for_two_untap_steps() {
    let mut g = pod(2);
    let it = ready(&mut g, 1, bear());
    cast(&mut g, catalog::telekinesis(), &[perm(it)]);
    assert_eq!(count(&g, it, CounterType::Stun), 0);
    for held in [true, true, false] {
        until(&mut g, 1, TurnStep::Upkeep);
        assert_eq!(tapped(&g, it), held);
        until(&mut g, 0, TurnStep::Upkeep);
    }
}

/// CR 707.10 — a copy wasn't cast from anywhere, so it isn't "cast from anywhere other than your hand".
#[test]
fn cr_707_10_a_copy_was_not_cast_from_elsewhere() {
    let mut g = pod(2);
    let spell = hand(&mut g, 0, catalog::see_the_truth());
    flood(&mut g, 0);
    g.perform_action(GameAction::CastSpell { card_id: spell, target: None, additional_targets: vec![], mode: None, x_value: None }).unwrap();
    let twin = hand(&mut g, 0, catalog::twincast());
    assert!(cast_x(&mut g, twin, &[perm(spell)], None, None));
    assert_eq!(cards(&g, 0), 2, "one from each");
}

/// "Creatures with power less than that creature's power": read once, the chosen one spared.
#[test]
fn mandate_of_abaddon_reads_one_power() {
    let mut g = pod(2);
    let lord = ready(&mut g, 0, catalog::risen_sanctuary());
    let equal = ready(&mut g, 1, catalog::risen_sanctuary());
    let small = ready(&mut g, 1, bear());
    cast(&mut g, catalog::mandate_of_abaddon(), &[perm(lord)]);
    assert_eq!([lord, equal, small].map(|id| on_board(&g, id)), [true, true, false]);
    let mut g = pod(2);
    let weak = ready(&mut g, 0, catalog::wall_of_stone());
    let other = ready(&mut g, 1, catalog::wall_of_stone());
    cast(&mut g, catalog::mandate_of_abaddon(), &[perm(weak)]);
    assert!(on_board(&g, weak) && on_board(&g, other), "none has less than no power");
}

/// The X counters are part of the copy: with nothing copied there are none.
#[test]
fn altered_ego_gets_its_counters_as_a_copy_only() {
    for there in [true, false] {
        let mut g = pod(2);
        if there {
            ready(&mut g, 1, bear());
        }
        let ego = hand(&mut g, 0, catalog::altered_ego());
        script(&mut g, [yes()]);
        assert!(cast_x(&mut g, ego, &[], Some(3), None));
        assert_eq!(on_board(&g, ego), there);
        if there {
            assert_eq!(pt(&g, ego), (5, 5));
        }
    }
}

/// "Return this card to the battlefield tapped under your control": the thief's, not the owner's.
#[test]
fn princess_yue_comes_back_under_your_control() {
    let mut g = pod(2);
    let yue = ready(&mut g, 1, catalog::princess_yue());
    g.battlefield_find_mut(yue).unwrap().controller = 0;
    destroy(&mut g, yue);
    let moon = g.battlefield_find(yue).expect("back");
    assert_eq!((moon.controller, moon.tapped), (0, true));
}

/// "Attached to a creature or land to another permanent of that type."
#[test]
fn enchantment_alteration_keeps_to_the_hosts_type() {
    let mut g = pod(2);
    let from = ready(&mut g, 1, bear());
    let aura = ready(&mut g, 0, catalog::pacifism());
    g.battlefield_find_mut(aura).unwrap().attached_to = Some(from);
    ready(&mut g, 1, catalog::island());
    cast(&mut g, catalog::enchantment_alteration(), &[perm(aura)]);
    assert_eq!(g.battlefield_find(aura).unwrap().attached_to, Some(from), "a land is no host of that type");
    let to = ready(&mut g, 1, bear());
    cast(&mut g, catalog::enchantment_alteration(), &[perm(aura)]);
    assert_eq!(g.battlefield_find(aura).unwrap().attached_to, Some(to));
}

// ── Read against the printed text, by what a phrase usually looks like ───────

/// CR 603.6e — Fiend Hunter's return is a second trigger: gone before the first resolves, it exiles
/// for good. "Until this leaves the battlefield" (Banisher Priest) exiles nothing (CR 610.3b).
#[test]
fn cr_603_6e_a_two_trigger_exile_outlives_a_source_that_left_first() {
    for (def, gone) in [
        (catalog::fiend_hunter(), true),
        (catalog::faceless_butcher(), true),
        (catalog::oblivion_ring(), true),
        (catalog::fear_of_abduction(), true),
        (catalog::icy_prison(), true),
        (catalog::banisher_priest(), false),
    ] {
        let name = def.name;
        let mut g = pod(2);
        let victim = ready(&mut g, 1, bear());
        script(&mut g, [yes(), yes()]);
        let source = bury(&mut g, 0, def);
        let enter = Effect::Move {
            what: Selector::This,
            to: ZoneDest::Battlefield { controller: PlayerRef::You, tapped: false },
        };
        let ev = g.resolve_effect(&enter, &EffectContext::for_ability(source, 0, None)).unwrap();
        g.dispatch_triggers_for_events(&ev);
        assert_eq!(triggers(&g), [(source, 0)], "{name}");
        // Gone in response to its own trigger.
        g.destroy_permanent(source, false, &mut Vec::new());
        drain_stack(&mut g);
        assert_eq!(exiled(&g, victim), gone, "{name}");
    }
    // It resolved first: what it took comes back.
    let mut g = pod(2);
    let victim = ready(&mut g, 1, bear());
    script(&mut g, [yes()]);
    let hunter = enters(&mut g, 0, catalog::fiend_hunter());
    assert!(exiled(&g, victim));
    destroy(&mut g, hunter);
    assert!(on_board(&g, victim));
}

/// What a card enters with, and a keyword action that is one.
#[test]
fn a_clause_that_was_missing_is_there() {
    let mut g = pod(2);
    let duelist = enters(&mut g, 0, catalog::disciplined_duelist());
    assert_eq!(count(&g, duelist, CounterType::Shield), 1);

    // Highway Robbery: a land will do.
    let mut g = pod(2);
    let land = ready(&mut g, 0, catalog::island());
    script(&mut g, [yes(), yes()]);
    cast(&mut g, catalog::highway_robbery(), &[]);
    assert!(!on_board(&g, land));
    assert_eq!(cards(&g, 0), 2);

    // Charforger digs a card, it doesn't mint a Goblin.
    let mut g = pod(2);
    let forge = ready(&mut g, 0, catalog::charforger());
    g.battlefield_find_mut(forge).unwrap().add_counters(CounterType::Oil, 3);
    assert!(activate(&mut g, forge, 0, &[]));
    assert_eq!((tokens(&g, 0).len(), g.exile.len()), (0, 1));

    // Stalking Stones is an artifact creature.
    let mut g = pod(2);
    let stones = ready(&mut g, 0, catalog::stalking_stones());
    assert!(activate(&mut g, stones, 1, &[]));
    let types = g.computed_permanent(stones).unwrap().card_types().clone();
    use crabomination::card::CardType;
    assert!([CardType::Artifact, CardType::Creature, CardType::Land].iter().all(|t| types.contains(t)));
}

/// "Any target" names no land (CR 115.4); "counter target spell" no permanent.
#[test]
fn cr_115_4_a_bare_slot_names_what_its_text_does() {
    let mut g = pod(2);
    let land = ready(&mut g, 1, catalog::island());
    let theirs = ready(&mut g, 1, bear());
    let spell = |g: &GameState, def: CardDefinition, mode: Option<usize>, at: CardId| {
        let mut g = g.clone();
        let id = hand(&mut g, 0, def);
        cast_x(&mut g, id, &[perm(at)], Some(0), mode)
    };
    assert!(spell(&g, catalog::start_from_scratch(), Some(0), theirs));
    assert!(!spell(&g, catalog::start_from_scratch(), Some(0), land));
    assert!(spell(&g, catalog::legion_leadership(), None, theirs));
    assert!(!spell(&g, catalog::legion_leadership(), None, land));
    for def in [catalog::cancel, catalog::dissipate, catalog::mana_tithe, catalog::overrule, catalog::spelljack, catalog::void_shatter] {
        assert!(!spell(&g, def(), None, theirs), "{}", def().name);
    }
}

/// CR 702.149a — training asks as attackers are declared, and not again.
#[test]
fn cr_702_149a_training_is_decided_as_attackers_are_declared() {
    let mut g = pod(2);
    let trainee = ready(&mut g, 0, catalog::savior_of_ollenbock());
    let big = ready(&mut g, 0, catalog::risen_sanctuary());
    g.step = TurnStep::DeclareAttackers;
    g.priority.player_with_priority = 0;
    let swing = [trainee, big].map(|attacker| Attack { attacker, target: AttackTarget::Player(1) });
    g.perform_action(GameAction::DeclareAttackers(swing.to_vec())).unwrap();
    assert_eq!(triggers(&g), [(trainee, 0)]);
    // The bigger attacker goes away in response.
    g.remove_from_battlefield_to_exile(big);
    drain_stack(&mut g);
    assert_eq!(count(&g, trainee, CounterType::PlusOnePlusOne), 1);
    // With nobody bigger it doesn't trigger at all.
    let mut g = pod(2);
    let alone = ready(&mut g, 0, catalog::savior_of_ollenbock());
    let small = ready(&mut g, 0, catalog::wall_of_stone());
    g.battlefield_find_mut(small).unwrap().add_counters(CounterType::PlusOnePlusOne, 1);
    assert!(attack(&mut g, alone, 1));
    assert_eq!(count(&g, alone, CounterType::PlusOnePlusOne), 0);
}

/// One read for the lot, and only what the text removes.
#[test]
fn a_count_or_a_removal_reads_what_it_names() {
    // Nightmare Unmaking: a lord exiled among them changes nobody's fate.
    let mut g = pod(2);
    let lord = ready(&mut g, 1, catalog::lord_of_atlantis());
    let fish = ready(&mut g, 1, catalog::merfolk_of_the_pearl_trident());
    for _ in 0..2 {
        hand(&mut g, 0, catalog::island());
    }
    let id = hand(&mut g, 0, catalog::nightmare_unmaking());
    // Two cards in hand: the lord (2) and its 2/2 fish both stay under "greater".
    assert!(cast_x(&mut g, id, &[], None, Some(0)));
    assert!(on_board(&g, lord) && on_board(&g, fish));

    // Flunk with eight cards in that player's hand gives nothing (CR 107.1b).
    let mut g = pod(2);
    let it = ready(&mut g, 1, bear());
    for _ in 0..8 {
        hand(&mut g, 1, catalog::island());
    }
    cast(&mut g, catalog::flunk(), &[perm(it)]);
    assert_eq!(pt(&g, it), (2, 2));

    // Ventifact Bottle: the charge counters only.
    let mut g = pod(2);
    let bottle = ready(&mut g, 0, catalog::ventifact_bottle());
    let b = g.battlefield_find_mut(bottle).unwrap();
    b.add_counters(CounterType::Charge, 2);
    b.add_counters(CounterType::Shield, 1);
    begin(&mut g, 0, TurnStep::PreCombatMain);
    assert_eq!([CounterType::Charge, CounterType::Shield].map(|k| count(&g, bottle, k)), [0, 1]);

    // Spiteful Squad hands on every kind.
    let mut g = pod(2);
    let squad = enters(&mut g, 0, catalog::spiteful_squad());
    let heir = ready(&mut g, 0, bear());
    g.battlefield_find_mut(squad).unwrap().add_counters(CounterType::Oil, 1);
    destroy(&mut g, squad);
    assert_eq!([CounterType::PlusOnePlusOne, CounterType::Oil].map(|k| count(&g, heir, k)), [2, 1]);
}

/// Sasaya's Essence: one more mana for each *other* land of that name.
#[test]
fn sasayas_essence_counts_the_other_namesakes() {
    for (forests, made) in [(1, 1), (3, 3)] {
        let mut g = pod(2);
        let sasaya = ready(&mut g, 0, catalog::sasaya_orochi_ascendant());
        for _ in 0..7 {
            hand(&mut g, 0, catalog::island());
        }
        assert!(activate(&mut g, sasaya, 0, &[]));
        g.players[0].mana_pool.empty();
        let lands: Vec<CardId> = (0..forests).map(|_| ready(&mut g, 0, catalog::forest())).collect();
        g.priority.player_with_priority = 0;
        g.perform_action(GameAction::ActivateAbility {
            card_id: lands[0],
            ability_index: 0,
            target: None,
            additional_targets: vec![],
            x_value: None,
            mode: None,
        })
        .unwrap();
        assert_eq!(g.players[0].mana_pool.total(), made, "{forests} Forests");
    }
}

/// CR 614.1a — a replacement on the enchanted creature's damage is there before the creature dies of it.
#[test]
fn kumanos_blessing_exiles_what_its_host_kills() {
    let mut g = pod(2);
    let host = ready(&mut g, 0, bear());
    let aura = ready(&mut g, 0, catalog::kumanos_blessing());
    g.battlefield_find_mut(aura).unwrap().attached_to = Some(host);
    let foe = ready(&mut g, 1, bear());
    assert!(attack(&mut g, host, 1));
    assert!(block(&mut g, &[(foe, host)]));
    combat(&mut g);
    assert!(exiled(&g, foe));
    assert!(in_graveyard(&g, 0, host));
}

/// A condition that lasts the turn is read off the turn.
#[test]
fn keldon_twilight_knows_who_attacked() {
    for swung in [true, false] {
        let mut g = pod(2);
        ready(&mut g, 1, catalog::keldon_twilight());
        let it = ready(&mut g, 0, catalog::risen_sanctuary());
        if swung {
            assert!(attack(&mut g, it, 1));
            combat(&mut g);
        }
        end_step(&mut g, 0);
        assert_eq!(on_board(&g, it), swung);
    }
}

/// A cost is paid as the ability is activated, and "you may" can be declined.
#[test]
fn a_cost_is_a_cost_and_a_may_is_a_may() {
    let mut g = pod(2);
    let leash = ready(&mut g, 0, catalog::leashling());
    assert!(!activate(&mut g.clone(), leash, 0, &[]), "no card to put back");
    let card = hand(&mut g, 0, bear());
    assert!(activate(&mut g, leash, 0, &[]));
    assert_eq!(g.players[0].library[0].id, card);
    assert!(in_hand(&g, 0, leash));

    // Galadriel: a land scried to the top may stay there.
    let mut g = pod(2);
    ready(&mut g, 0, catalog::galadriel_of_lothlorien());
    let opt = hand(&mut g, 0, catalog::preordain());
    script(&mut g, []);
    let lands = named(&g, "Island");
    assert!(cast_x(&mut g, opt, &[], None, None));
    assert_eq!(named(&g, "Island"), lands, "declined");

    // Miasma Demon: the targets follow the discard.
    let mut g = pod(2);
    let it = ready(&mut g, 1, bear());
    let toss = hand(&mut g, 0, catalog::island());
    script(&mut g, [crabomination::decision::DecisionAnswer::Discard(vec![toss])]);
    enters(&mut g, 0, catalog::miasma_demon());
    assert!(in_graveyard(&g, 0, toss));
    assert!(!on_board(&g, it), "-2/-2 on a 2/2");
}

/// CR 510.1c — the granted trigger is no deathtouch, and it still destroys.
#[test]
fn venomous_fangs_destroys_by_a_trigger() {
    let mut g = pod(2);
    let host = ready(&mut g, 0, bear());
    let aura = ready(&mut g, 0, catalog::venomous_fangs());
    g.battlefield_find_mut(aura).unwrap().attached_to = Some(host);
    assert!(!has(&g, host, crabomination::card::Keyword::Deathtouch));
    let foe = ready(&mut g, 1, catalog::risen_sanctuary());
    assert!(attack(&mut g, host, 1));
    assert!(block(&mut g, &[(foe, host)]));
    combat(&mut g);
    assert!(in_graveyard(&g, 1, foe));
}

/// "If they do" / "when they do": a Yes Man already dead, a Kain nobody can take, pay nothing.
#[test]
fn a_gift_nobody_took_pays_nothing() {
    use crabomination::game::effects::EntityRef;
    // Yes Man dies in response.
    let mut g = pod(2);
    let yes_man = ready(&mut g, 0, catalog::yes_man_personal_securitron());
    let cards = g.players[0].hand.len();
    g.perform_action(GameAction::ActivateAbility {
        card_id: yes_man, ability_index: 0, target: Some(Target::Player(1)), additional_targets: vec![], x_value: None, mode: None,
    })
    .expect("activate");
    destroy(&mut g, yes_man);
    drain_stack(&mut g);
    assert_eq!(g.players[0].hand.len(), cards, "no gift, no cards");

    // Kain is dead by the time his trigger resolves.
    let mut g = pod(2);
    let kain = ready(&mut g, 0, catalog::kain_traitorous_dragoon());
    let cards = g.players[0].hand.len();
    let effect = catalog::kain_traitorous_dragoon().triggered_abilities[0].effect.clone();
    destroy(&mut g, kain);
    let mut ctx = EffectContext::for_trigger(kain, 0, Some(Target::Player(1)), 0);
    ctx.event_amount = 2;
    ctx.trigger_source = Some(EntityRef::Permanent(kain));
    g.resolve_effect(&effect, &ctx).unwrap();
    assert_eq!((g.players[0].hand.len(), g.players[0].life), (cards, 20));
}

/// "Up to N target creatures": the ability is there on a board without one.
#[test]
fn distributed_counters_may_have_no_target() {
    for (def, index) in [(catalog::vivien_arkbow_ranger(), 0), (catalog::ajani_sleeper_agent(), 1)] {
        let mut g = pod(2);
        let name = def.name;
        let loyalty = def.base_loyalty as u32;
        let pw = ready(&mut g, 0, def);
        g.battlefield_find_mut(pw).unwrap().counters.insert(CounterType::Loyalty, loyalty);
        g.perform_action(GameAction::ActivateLoyaltyAbility { card_id: pw, ability_index: index, target: None, x_value: None })
            .unwrap_or_else(|e| panic!("{name}: {e:?}"));
        drain_stack(&mut g);
    }
}

/// Disrupting Shoal may target any spell and asks its mana value as it resolves; Flowstone
/// Flood's buyback is 3 life and a card at random.
#[test]
fn a_shoal_asks_on_resolution_and_a_flood_takes_a_card() {
    for (x, countered) in [(1, true), (2, false)] {
        let mut g = pod(2);
        let bolt = hand(&mut g, 1, catalog::lightning_bolt());
        g.players[1].mana_pool.add(crabomination::mana::Color::Red, 1);
        g.priority.player_with_priority = 1;
        g.perform_action(GameAction::CastSpell { card_id: bolt, target: Some(Target::Player(0)), additional_targets: vec![], mode: None, x_value: None })
            .expect("bolt");
        let shoal = hand(&mut g, 0, catalog::disrupting_shoal());
        assert!(cast_x(&mut g, shoal, &[perm(bolt)], Some(x), None), "any spell is a legal target");
        assert_eq!(g.players[0].life, if countered { 20 } else { 17 });
    }

    let mut g = pod(2);
    let land = ready(&mut g, 1, catalog::island());
    let flood_card = hand(&mut g, 0, catalog::flowstone_flood());
    let fodder = hand(&mut g, 0, bear());
    flood(&mut g, 0);
    g.perform_action(GameAction::CastSpellBuyback { card_id: flood_card, target: Some(perm(land)), additional_targets: vec![], mode: None, x_value: None })
        .expect("bought back");
    drain_stack(&mut g);
    assert!(in_graveyard(&g, 0, fodder) && in_hand(&g, 0, flood_card) && !on_board(&g, land));
    assert_eq!(g.players[0].life, 17);
}
