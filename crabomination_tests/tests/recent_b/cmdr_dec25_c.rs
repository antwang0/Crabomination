//! The 3,000 most-seated cards against their own rulings (two-hundred-twenty-seventh).

use crabomination::card::{CardDefinition, CounterType};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::effect::Effect;
use crabomination::game::types::{Target, TurnStep};
use crabomination::game::{GameAction, GameState, drain_stack};

use super::cmdr_kit::*;

fn bear() -> CardDefinition {
    catalog::grizzly_bears()
}

/// Double Down copies the outlaw spell and nothing says the copy is re-aimed (CR 707.10c).
#[test]
fn double_downs_copy_keeps_its_target() {
    let mut g = pod(3);
    ready(&mut g, 0, catalog::double_down());
    script(&mut g, [DecisionAnswer::Target(Target::Player(2))]);
    cast(&mut g, catalog::morsel_theft(), &[Target::Player(1)]);
    assert_eq!((life(&g, 1), life(&g, 2)), (14, 20));
}

/// The equipped attacker's last known power sizes Tanuki Transplanter's mana.
#[test]
fn tanuki_transplanter_reads_an_attacker_that_died() {
    use crabomination::game::types::{Attack, AttackTarget};
    let mut g = pod(2);
    let tanuki = ready(&mut g, 0, catalog::tanuki_transplanter());
    let giant = ready(&mut g, 0, catalog::hill_giant());
    g.battlefield_find_mut(tanuki).unwrap().attached_to = Some(giant);
    g.step = TurnStep::DeclareAttackers;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker: giant, target: AttackTarget::Player(1) }]))
        .unwrap();
    destroy(&mut g, giant);
    assert_eq!(g.players[0].mana_pool.amount(crabomination::mana::Color::Green), 3);
}

/// CR 601.2b — Open the Way's X can't be greater than the number of players.
#[test]
fn open_the_way_caps_x_as_it_is_chosen() {
    for (x, ok) in [(4, false), (3, true)] {
        let mut g = pod(3);
        let spell = hand(&mut g, 0, catalog::open_the_way());
        assert_eq!(cast_x(&mut g, spell, &[], Some(x), None), ok, "X = {x}");
        assert_eq!(named(&g, "Island"), if ok { 3 } else { 0 });
    }
}

/// CR 701.17b — a one-card library can't be the two cards Hedge Shredder may mill.
#[test]
fn hedge_shredder_needs_two_cards_to_mill() {
    for (left, after) in [(1, 1), (3, 1)] {
        let mut g = pod(2);
        let shredder = ready(&mut g, 0, catalog::hedge_shredder());
        while g.players[0].library.len() > left {
            g.players[0].library.pop();
        }
        script(&mut g, [yes()]);
        let mill = catalog::hedge_shredder().triggered_abilities[0].effect.clone();
        resolve(&mut g, &mill, shredder, 0);
        assert_eq!(g.players[0].library.len(), after);
    }
}

/// Chain Reaction's X is counted once, not again as its victims die.
#[test]
fn chain_reaction_counts_its_creatures_once() {
    let mut g = pod(2);
    for _ in 0..3 {
        ready(&mut g, 1, bear());
    }
    let angel = ready(&mut g, 1, catalog::serra_angel());
    cast(&mut g, catalog::chain_reaction(), &[]);
    assert!(!on_board(&g, angel), "4 damage to a 4/4");
}

/// "Two target players", "a second target permanent": two different ones (rulings).
#[test]
fn a_second_target_is_another_one() {
    let mut g = pod(2);
    let splendor = ready(&mut g, 0, catalog::gleaming_splendor());
    assert!(!activate(&mut g, splendor, 0, &[Target::Player(1), Target::Player(1)]));
    assert!(activate(&mut g, splendor, 0, &[Target::Player(1), Target::Player(0)]));

    let land = ready(&mut g, 0, catalog::nesting_grounds());
    let (a, b) = (ready(&mut g, 0, bear()), ready(&mut g, 1, bear()));
    g.battlefield_find_mut(a).unwrap().add_counters(CounterType::PlusOnePlusOne, 1);
    assert!(!activate(&mut g, land, 1, &[perm(a), perm(a)]));
    assert!(activate(&mut g, land, 1, &[perm(a), perm(b)]));
    assert_eq!((count(&g, a, CounterType::PlusOnePlusOne), count(&g, b, CounterType::PlusOnePlusOne)), (0, 1));
}

/// A kindred Rogue sorcery is a Rogue spell too.
#[test]
fn nalia_casts_kindred_party_spells_off_the_top() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::nalia_dearnise());
    let theft = on_top(&mut g, 0, catalog::morsel_theft());
    assert!(g.library_top_playable(0, theft));
    let other = on_top(&mut g, 0, catalog::divination());
    assert!(!g.library_top_playable(0, other));
}

/// "It's legal to cast Officious Interrogation with no targets" (ruling).
#[test]
fn officious_interrogation_may_question_no_one() {
    let mut g = pod(2);
    ready(&mut g, 1, bear());
    let spell = hand(&mut g, 0, catalog::officious_interrogation());
    assert!(cast_x(&mut g, spell, &[], None, None));
    assert_eq!(named(&g, "Clue"), 0);
}

/// Runic Armasaur hears permanents: a land sacrificed for its own ability, not a card cycled from hand.
#[test]
fn runic_armasaur_ignores_cycling() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::runic_armasaur());
    g.active_player_idx = 1;
    let had = cards(&g, 0);

    let wraith = hand(&mut g, 1, catalog::street_wraith());
    g.priority.player_with_priority = 1;
    script(&mut g, [yes()]);
    g.perform_action(GameAction::Cycle { card_id: wraith, x_value: None }).unwrap();
    drain_stack(&mut g);
    assert_eq!(cards(&g, 0), had);

    let wilds = ready(&mut g, 1, catalog::evolving_wilds());
    g.priority.player_with_priority = 1;
    script(&mut g, [yes()]);
    g.perform_action(GameAction::ActivateAbility {
        card_id: wilds,
        ability_index: 0,
        target: None,
        additional_targets: vec![],
        x_value: None,
        mode: None,
    })
    .unwrap();
    drain_stack(&mut g);
    assert_eq!(cards(&g, 0), had + 1);
}

/// The +1/+0 per hone counter is the counter's own: Sting doesn't add it again.
#[test]
fn sting_counts_a_hone_counter_once() {
    let mut g = pod(2);
    let host = ready(&mut g, 0, catalog::grizzly_bears());
    let sting = ready(&mut g, 0, catalog::sting_bilbos_sword());
    let c = g.battlefield_find_mut(sting).unwrap();
    c.attached_to = Some(host);
    c.add_counters(CounterType::Hone, 2);
    assert_eq!(pt(&g, host), (4, 2));
}

/// "It gains haste" is no part of the copy (CR 707.9): a copy of the token has none.
#[test]
fn a_hasty_borrowed_copy_isnt_copied_hasty() {
    use crabomination::card::Keyword;
    for feldon in [false, true] {
        let mut g = pod(2);
        if feldon {
            let dead = bury(&mut g, 0, catalog::grizzly_bears());
            let it = ready(&mut g, 0, catalog::feldon_of_the_third_path());
            assert!(activate(&mut g, it, 0, &[perm(dead)]));
        } else {
            let it = ready(&mut g, 0, catalog::grizzly_bears());
            cast(&mut g, catalog::molten_duplication(), &[perm(it)]);
        }
        let first = tokens(&g, 0)[0];
        assert!(has(&g, first, Keyword::Haste));
        cast(&mut g, catalog::relms_sketching(), &[perm(first)]);
        let second = tokens(&g, 0).into_iter().find(|t| *t != first).unwrap();
        assert!(!has(&g, second, Keyword::Haste), "feldon={feldon}");
    }
}

/// Valakut (2009-10-01): the entering Mountain leaving doesn't lower the count, another one does.
#[test]
fn valakut_counts_the_mountains_other_than_the_entrant() {
    use crabomination::effect::Selector;
    use crabomination::game::effects::EffectContext;
    for entrant_leaves in [true, false] {
        let mut g = pod(2);
        ready(&mut g, 0, catalog::valakut_the_molten_pinnacle());
        let others: Vec<_> = (0..5).map(|_| ready(&mut g, 0, catalog::mountain())).collect();
        let sixth = hand(&mut g, 0, catalog::mountain());
        script(&mut g, [yes(), yes()]);
        g.perform_action(GameAction::PlayLand(sixth)).unwrap();
        assert_eq!(g.stack.len(), 1);
        let gone = if entrant_leaves { sixth } else { others[0] };
        g.resolve_effect(&Effect::Destroy { what: Selector::This }, &EffectContext::for_ability(gone, 0, None)).unwrap();
        drain_stack(&mut g);
        assert_eq!(life(&g, 1), if entrant_leaves { 17 } else { 20 });
    }
}

/// An attack trigger's "it" is the attacker, wherever the Equipment is when it resolves.
#[test]
fn an_equipments_attack_trigger_stays_with_the_attacker() {
    use crabomination::game::types::{Attack, AttackTarget};
    for sigil in [false, true] {
        let mut g = pod(2);
        let it = ready(&mut g, 0, catalog::grizzly_bears());
        let other = ready(&mut g, 0, catalog::grizzly_bears());
        let gear = ready(&mut g, 0, if sigil { catalog::sigil_of_valor() } else { catalog::armory_of_iroas() });
        g.battlefield_find_mut(gear).unwrap().attached_to = Some(it);
        g.step = TurnStep::DeclareAttackers;
        g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker: it, target: AttackTarget::Player(1) }]))
            .unwrap();
        g.battlefield_find_mut(gear).unwrap().attached_to = Some(other);
        drain_stack(&mut g);
        assert_eq!(pt(&g, it), (3, 3), "sigil={sigil}");
        assert_eq!(pt(&g, other), (2, 2), "sigil={sigil}");
    }
}

/// CR 603.4 — Krang with four cards in hand doesn't trigger at all.
#[test]
fn krang_doesnt_trigger_on_a_full_grip() {
    let mut g = pod(2);
    for _ in 0..4 {
        hand(&mut g, 0, catalog::island());
    }
    let krang = hand(&mut g, 0, catalog::krang_master_mind());
    flood(&mut g, 0);
    g.perform_action(GameAction::CastSpell { card_id: krang, target: None, additional_targets: vec![], mode: None, x_value: None })
        .unwrap();
    while !on_board(&g, krang) {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    assert!(g.stack.is_empty());
}

/// CR 702.85c — "cascade, cascade" is two triggers, not one doing both.
#[test]
fn zhulodok_grants_two_cascade_triggers() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::zhulodok_void_gorger());
    let big = hand(&mut g, 0, catalog::it_that_betrays());
    flood(&mut g, 0);
    g.perform_action(GameAction::CastSpell { card_id: big, target: None, additional_targets: vec![], mode: None, x_value: None })
        .unwrap();
    assert_eq!(g.stack.len(), 3);
}

/// Soul Shatter: every opponent's pick is sacrificed at once, so the dying Artist sees the Bears.
#[test]
fn soul_shatter_sacrifices_all_at_once() {
    let mut g = pod(3);
    ready(&mut g, 1, catalog::blood_artist());
    ready(&mut g, 2, catalog::grizzly_bears());
    cast(&mut g, catalog::soul_shatter(), &[]);
    assert_eq!(life(&g, 1), 22);
}

/// The Moment with two counters is destroyed by its own sweep, so nothing is sacrificed.
#[test]
fn the_moment_destroys_itself_first() {
    for counters in [1, 2] {
        let mut g = pod(2);
        ready(&mut g, 1, catalog::mayhem_devil());
        let it = ready(&mut g, 0, catalog::the_moment());
        g.battlefield_find_mut(it).unwrap().add_counters(CounterType::Time, counters);
        let total = life(&g, 0) + life(&g, 1);
        assert!(activate(&mut g, it, 1, &[]));
        assert!(in_graveyard(&g, 0, it));
        assert_eq!(life(&g, 0) + life(&g, 1) == total, counters == 2);
    }
}

/// Bilbo exiles only the instants and sorceries: a countered artifact goes back to the graveyard.
#[test]
fn bilbos_countered_artifact_isnt_exiled() {
    let mut g = pod(2);
    let bilbo = ready(&mut g, 0, catalog::bilbo_thief_in_the_night());
    let chalice = ready(&mut g, 1, catalog::chalice_of_the_void());
    g.battlefield_find_mut(chalice).unwrap().add_counters(CounterType::Charge, 1);
    let ring = bury(&mut g, 0, catalog::sol_ring());
    flood(&mut g, 0);
    script(&mut g, [yes(), DecisionAnswer::Cards(vec![ring]), yes()]);
    assert!(attack(&mut g, bilbo, 1));
    assert!(in_graveyard(&g, 0, ring) && !on_board(&g, ring));
}

/// Botanical Brawler: counters put on a permanent before Brawler arrived were that turn's first.
#[test]
fn botanical_brawler_knows_the_turns_earlier_counters() {
    use crabomination::effect::{Selector, Value};
    let grow = Effect::AddCounter { what: Selector::This, kind: CounterType::PlusOnePlusOne, amount: Value::ONE };
    let mut g = pod(2);
    let (old, fresh) = (ready(&mut g, 0, catalog::grizzly_bears()), ready(&mut g, 0, catalog::grizzly_bears()));
    resolve(&mut g, &grow, old, 0);
    let it = cast(&mut g, catalog::botanical_brawler(), &[]);
    resolve(&mut g, &grow, old, 0);
    assert_eq!(count(&g, it, CounterType::PlusOnePlusOne), 2);
    resolve(&mut g, &grow, fresh, 0);
    assert_eq!(count(&g, it, CounterType::PlusOnePlusOne), 3);
}

/// River Kelpie: a creature cast from a graveyard enters from the stack, one card in all.
#[test]
fn river_kelpie_draws_once_for_a_graveyard_cast() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::river_kelpie());
    ready(&mut g, 0, catalog::gravecrawler());
    let crawler = bury(&mut g, 0, catalog::gravecrawler());
    flood(&mut g, 0);
    let before = cards(&g, 0);
    g.perform_action(GameAction::CastFlashback { card_id: crawler, target: None, additional_targets: vec![], x_value: None, mode: None })
        .unwrap();
    drain_stack(&mut g);
    assert!(on_board(&g, crawler));
    assert_eq!(cards(&g, 0), before + 1);
}

/// Green Dragon answers damage dealt after it enters; a creature already hurt lives.
#[test]
fn green_dragon_spares_the_already_damaged() {
    use crabomination::effect::{Selector, Value};
    let mut g = pod(2);
    let (mine, theirs) = (ready(&mut g, 0, catalog::craw_wurm()), ready(&mut g, 1, catalog::craw_wurm()));
    g.battlefield_find_mut(theirs).unwrap().damage = 1;
    cast(&mut g, catalog::green_dragon(), &[]);
    assert!(on_board(&g, theirs));
    let ping = Effect::DealDamage { to: Selector::This, amount: Value::ONE };
    for id in [mine, theirs] {
        resolve(&mut g, &ping, id, 0);
    }
    assert!(on_board(&g, mine) && !on_board(&g, theirs));
}

/// CR 613.4c — Kor Spiritdancer's +2/+2 per Aura is a bonus over a set base (Flatline's 0/1).
#[test]
fn kor_spiritdancer_keeps_its_bonus_over_a_set_base() {
    let mut g = pod(2);
    let dancer = ready(&mut g, 1, catalog::kor_spiritdancer());
    let aura = ready(&mut g, 1, catalog::pacifism());
    g.battlefield_find_mut(aura).unwrap().attached_to = Some(dancer);
    assert_eq!(pt(&g, dancer), (2, 4));
    cast(&mut g, catalog::flatline(), &[]);
    assert_eq!(pt(&g, dancer), (2, 3));
}

/// Carpet of Flowers: no Islands is no mana added, so the second main phase still asks.
#[test]
fn carpet_of_flowers_isnt_spent_on_no_islands() {
    use crabomination::mana::Color;
    let mut g = pod(2);
    ready(&mut g, 0, catalog::carpet_of_flowers());
    script(&mut g, [yes()]);
    begin(&mut g, 0, TurnStep::PreCombatMain);
    assert_eq!(g.players[0].mana_pool.total(), 0);
    ready(&mut g, 1, catalog::island());
    script(&mut g, [yes(), DecisionAnswer::Color(Color::Green)]);
    begin(&mut g, 0, TurnStep::PostCombatMain);
    assert_eq!(g.players[0].mana_pool.total(), 1);
}

/// Vicious Battlerager triggers once per blocker; a blocker gone in response still costs its controller.
#[test]
fn vicious_battlerager_bills_a_blocker_that_died() {
    use crabomination::effect::Selector;
    use crabomination::game::effects::EffectContext;
    let mut g = pod(2);
    let it = ready(&mut g, 0, catalog::vicious_battlerager());
    let pair = [ready(&mut g, 1, catalog::grizzly_bears()), ready(&mut g, 1, catalog::grizzly_bears())];
    assert!(attack(&mut g, it, 1));
    g.step = TurnStep::DeclareBlockers;
    g.priority.player_with_priority = 1;
    g.perform_action(GameAction::DeclareBlockers(pair.iter().map(|&b| (b, it)).collect())).unwrap();
    assert_eq!(g.stack.len(), 2);
    g.resolve_effect(&Effect::Destroy { what: Selector::This }, &EffectContext::for_ability(pair[0], 0, None)).unwrap();
    drain_stack(&mut g);
    assert_eq!(life(&g, 1), 10);
}

/// CR 707.2 — Kiki-Jiki's "except it has haste" is part of what the token is.
#[test]
fn cr_707_2_kiki_jikis_haste_is_copiable() {
    use crabomination::card::Keyword;
    let mut g = pod(2);
    let kiki = ready(&mut g, 0, catalog::kiki_jiki_mirror_breaker());
    let it = ready(&mut g, 0, catalog::grizzly_bears());
    assert!(activate(&mut g, kiki, 0, &[perm(it)]));
    let token = tokens(&g, 0)[0];
    assert!(g.battlefield_find(token).unwrap().definition.keywords.contains(&Keyword::Haste));
}

/// "Another creature or an artifact": a Gut that became an artifact may eat itself.
#[test]
fn an_artifact_gut_may_be_sacrificed_to_itself() {
    for artifact in [false, true] {
        let mut g = pod(2);
        let mut def = catalog::gut_true_soul_zealot();
        if artifact {
            def.card_types.push(crabomination::card::CardType::Artifact);
        }
        let gut = ready(&mut g, 0, def);
        script(&mut g, [yes()]);
        assert!(attack(&mut g, gut, 1));
        assert_eq!((on_board(&g, gut), named(&g, "Skeleton")), (!artifact, artifact as usize));
    }
}

/// Zhur-Taa Druid's ping isn't a mana ability: it waits on the stack.
#[test]
fn zhur_taa_druids_ping_uses_the_stack() {
    let mut g = pod(3);
    let druid = ready(&mut g, 0, catalog::zhur_taa_druid());
    g.perform_action(GameAction::ActivateAbility {
        card_id: druid, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None,
    })
    .unwrap();
    assert_eq!(g.players[0].mana_pool.amount(crabomination::mana::Color::Green), 1);
    assert_eq!((life(&g, 1), g.stack.len()), (20, 1));
    drain_stack(&mut g);
    assert_eq!((life(&g, 1), life(&g, 2)), (19, 19));
}

/// Golem Artisan's keyword is picked as the ability resolves, not as it is activated.
#[test]
fn golem_artisan_picks_the_keyword_on_resolution() {
    use crabomination::card::Keyword;
    let mut g = pod(2);
    let golem = ready(&mut g, 0, catalog::golem_artisan());
    script(&mut g, [DecisionAnswer::Amount(1)]);
    assert!(activate(&mut g, golem, 1, &[perm(golem)]));
    assert!(has(&g, golem, Keyword::Trample) && !has(&g, golem, Keyword::Flying));
}

/// Tinybones' permission is a static ability's: live from the discard on, gone with Tinybones.
#[test]
fn tinybones_permission_lasts_while_it_does() {
    use crabomination::effect::{PlayerRef, Selector, Value};
    let mut g = pod(2);
    let bones = ready(&mut g, 0, catalog::tinybones_bauble_burglar());
    let it = hand(&mut g, 1, catalog::grizzly_bears());
    g.active_player_idx = 1;
    let discard = Effect::Discard { who: Selector::Player(PlayerRef::EachOpponent), amount: Value::ONE, random: false };
    resolve(&mut g, &discard, bones, 0);
    let grant = |g: &GameState| g.exile.iter().find(|c| c.id == it).unwrap().may_play_until;
    assert!(grant(&g).is_some_and(|m| m.player == 0), "stashed on their turn");
    destroy(&mut g, bones);
    assert!(grant(&g).is_none());
}

/// "Two target players" are two different players (CR 601.2c).
#[test]
fn profane_transfusion_wants_two_players() {
    let g = pod(3);
    let two = |a, b| legal(&g, catalog::profane_transfusion(), &[Target::Player(a), Target::Player(b)]);
    assert!(two(1, 2));
    assert!(!two(1, 1));
}

/// Mizzix's Mastery overloaded exiles every card first: a copied Mystic Retrieval finds no target.
#[test]
fn mizzixs_mastery_empties_the_graveyard_before_casting() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::firebrand_archer());
    let cards = [catalog::mystic_retrieval(), catalog::divination()].map(|d| bury(&mut g, 0, d));
    let spell = hand(&mut g, 0, catalog::mizzixs_mastery());
    script(&mut g, [yes(), yes()]);
    flood(&mut g, 0);
    g.perform_action(GameAction::CastSpellAlternative {
        card_id: spell, pitch_card: None, target: None, additional_targets: vec![], mode: None, x_value: None,
    })
    .unwrap();
    drain_stack(&mut g);
    assert!(cards.iter().all(|c| exiled(&g, *c)));
    assert_eq!(life(&g, 1), 18, "the Mastery and the Divination were cast");
}

/// Necropotence returns "that card": one exiled with the triggers on the stack waits a turn.
#[test]
fn necropotence_keeps_a_card_exiled_during_the_end_step() {
    let mut g = pod(2);
    let necro = ready(&mut g, 0, catalog::necropotence());
    let held = cards(&g, 0);
    let pay = |g: &mut GameState| {
        g.priority.player_with_priority = 0;
        g.perform_action(GameAction::ActivateAbility {
            card_id: necro, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None,
        })
        .unwrap();
    };
    pay(&mut g);
    drain_stack(&mut g);
    g.step = TurnStep::End;
    g.fire_step_triggers(TurnStep::End);
    pay(&mut g);
    drain_stack(&mut g);
    assert_eq!((cards(&g, 0), g.exile.len()), (held + 1, 1));
}

/// Skeleton Crew returning itself wasn't there to see a creature card leave (ruling).
#[test]
fn skeleton_crews_own_return_makes_no_pirate() {
    let mut g = pod(2);
    let crew = bury(&mut g, 0, catalog::skeleton_crew());
    assert!(activate(&mut g, crew, 0, &[]));
    assert!(on_board(&g, crew));
    assert_eq!(named(&g, "Skeleton Pirate"), 0);
}

/// Rewind untaps lands "no matter who controls them".
#[test]
fn rewind_may_untap_an_opponents_land() {
    let mut g = pod(2);
    let theirs = ready(&mut g, 1, catalog::island());
    g.battlefield_find_mut(theirs).unwrap().tapped = true;
    g.players[0].wants_ui = true;
    g.players[0].manual_mana = true;
    let spell = hand(&mut g, 1, catalog::divination());
    g.active_player_idx = 1;
    g.priority.player_with_priority = 1;
    flood(&mut g, 1);
    g.perform_action(GameAction::CastSpell { card_id: spell, target: None, additional_targets: vec![], mode: None, x_value: None })
        .unwrap();
    let rewind = hand(&mut g, 0, catalog::rewind());
    flood(&mut g, 0);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastSpell {
        card_id: rewind, target: Some(perm(spell)), additional_targets: vec![], mode: None, x_value: None,
    })
    .unwrap();
    while g.pending_decision.is_none() && !g.stack.is_empty() {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    g.perform_action(GameAction::SubmitDecision(DecisionAnswer::Cards(vec![theirs]))).unwrap();
    assert!(!tapped(&g, theirs));
}

/// Cut a Deal pays for the opponents who drew: under Narset, one who already had drew nothing.
#[test]
fn cut_a_deal_skips_an_opponent_who_cant_draw() {
    let mut g = pod(3);
    ready(&mut g, 0, catalog::narset_parter_of_veils());
    g.players[1].cards_drawn_this_turn = 1;
    let held = cards(&g, 0);
    cast(&mut g, catalog::cut_a_deal(), &[]);
    assert_eq!((cards(&g, 0), cards(&g, 1), cards(&g, 2)), (held + 1, 0, 1));
}

/// A milled card a replacement exiled is still "among the milled cards" (Gyruda's ruling).
#[test]
fn gyruda_takes_a_card_milled_into_exile() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::leyline_of_the_void());
    let wurm = on_top(&mut g, 1, catalog::craw_wurm());
    enters(&mut g, 0, catalog::gyruda_doom_of_depths());
    assert_eq!(g.battlefield_find(wurm).map(|c| c.controller), Some(0));
}

/// CR 603.4 — Acererak asks after the Tomb again as its ability resolves.
#[test]
fn acererak_stays_once_the_tomb_is_done() {
    let mut g = pod(2);
    let spell = hand(&mut g, 0, catalog::acererak_the_archlich());
    flood(&mut g, 0);
    g.perform_action(GameAction::CastSpell { card_id: spell, target: None, additional_targets: vec![], mode: None, x_value: None })
        .unwrap();
    while !on_board(&g, spell) {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    assert!(!g.stack.is_empty());
    g.players[0].completed_dungeons.push("Tomb of Annihilation".into());
    drain_stack(&mut g);
    assert!(on_board(&g, spell));
    assert!(g.players[0].dungeon.is_none());
}

/// CR 603.4 — a spell mana was spent on doesn't trigger Vexing Bauble at all.
#[test]
fn vexing_bauble_ignores_a_paid_spell() {
    let mut g = pod(2);
    ready(&mut g, 1, catalog::vexing_bauble());
    let spell = hand(&mut g, 0, catalog::divination());
    flood(&mut g, 0);
    g.perform_action(GameAction::CastSpell { card_id: spell, target: None, additional_targets: vec![], mode: None, x_value: None })
        .unwrap();
    assert_eq!(g.stack.len(), 1);
}

/// Nevinyrral's Disk destroys once: an artifact creature's shield counter (CR 122.1c) saves it.
#[test]
fn nevinyrrals_disk_destroys_an_artifact_creature_once() {
    let mut g = pod(2);
    let disk = ready(&mut g, 0, catalog::nevinyrrals_disk());
    let shielded = ready(&mut g, 1, catalog::ornithopter());
    g.battlefield_find_mut(shielded).unwrap().add_counters(CounterType::Shield, 1);
    let doomed = ready(&mut g, 1, bear());
    assert!(activate(&mut g, disk, 0, &[]));
    assert!(on_board(&g, shielded));
    assert!(!on_board(&g, doomed) && !on_board(&g, disk));
}

/// Anointed Procession's ruling: what happens to the token later happens to every one of them.
#[test]
fn doubled_tokens_all_join_combat_and_all_leave() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::anointed_procession());
    ready(&mut g, 0, catalog::echoing_assault());
    let wurm = ready(&mut g, 0, catalog::craw_wurm());
    assert!(attack(&mut g, wurm, 1));
    let copies = tokens(&g, 0);
    assert_eq!(copies.len(), 2);
    assert!(copies.iter().all(|&c| g.attacking().iter().any(|a| a.attacker == c)));

    let mut g = pod(2);
    ready(&mut g, 0, catalog::anointed_procession());
    ready(&mut g, 0, catalog::manaform_hellkite());
    let bolt = hand(&mut g, 0, catalog::lightning_bolt());
    assert!(cast_x(&mut g, bolt, &[Target::Player(1)], None, None));
    assert_eq!(tokens(&g, 0).len(), 2);
    end_step(&mut g, 0);
    assert!(tokens(&g, 0).is_empty());
}

/// Rankle's ruling: the chosen creatures are sacrificed at the same time, so Blood Artist sees both.
#[test]
fn rankles_sacrifices_are_simultaneous() {
    let mut g = pod(2);
    let rankle = ready(&mut g, 0, catalog::rankle_master_of_pranks());
    let artist = ready(&mut g, 0, catalog::blood_artist());
    let theirs = ready(&mut g, 1, bear());
    let before = life(&g, 1);
    assert!(attack(&mut g, rankle, 1));
    combat(&mut g);
    assert!(!on_board(&g, artist) && !on_board(&g, theirs));
    // Three from combat, one from the second mode, one for each death.
    assert_eq!(life(&g, 1), before - 3 - 1 - 2);
}

/// CR 603.4 — an attack trigger's "if" is asked again on resolution (ED-E, Hardy Outlander).
#[test]
fn cr_603_4_attack_ifs_are_rechecked() {
    use crabomination::game::types::{Attack, AttackTarget};
    let declare = |g: &mut GameState, attacker| {
        g.step = TurnStep::DeclareAttackers;
        g.priority.player_with_priority = 0;
        g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker, target: AttackTarget::Player(1) }]))
            .unwrap();
    };
    for respond in [false, true] {
        let mut g = pod(2);
        let ed_e = ready(&mut g, 0, catalog::ed_e_lonesome_eyebot());
        let attacker = ready(&mut g, 0, bear());
        declare(&mut g, attacker);
        if respond {
            g.battlefield_find_mut(ed_e).unwrap().add_counters(CounterType::Quest, 1);
        }
        drain_stack(&mut g);
        assert_eq!(count(&g, ed_e, CounterType::Quest), 1);

        let mut g = pod(3);
        ready(&mut g, 0, catalog::hardy_outlander());
        let general = ready(&mut g, 0, catalog::serra_angel());
        g.players[0].commanders.push(general);
        let friend = ready(&mut g, 0, bear());
        declare(&mut g, general);
        if respond {
            g.players[2].life += 10;
        }
        drain_stack(&mut g);
        assert_eq!(pt(&g, friend), if respond { (2, 2) } else { (6, 6) });
    }
}

/// Claim Jumper's ruling: with no opponent ahead on lands as it enters, nothing triggers.
#[test]
fn claim_jumper_only_triggers_while_behind() {
    for behind in [false, true] {
        let mut g = pod(2);
        if behind {
            ready(&mut g, 1, catalog::island());
        }
        let jumper = ready(&mut g, 0, catalog::claim_jumper());
        g.fire_self_etb_triggers(jumper, 0);
        assert_eq!(g.stack.is_empty(), !behind);
    }
}

/// Pact Weapon's ruling: no card drawn, no bonus and no life lost.
#[test]
fn pact_weapon_without_a_draw_does_nothing() {
    let mut g = pod(2);
    let pact = ready(&mut g, 0, catalog::pact_weapon());
    let bearer = ready(&mut g, 0, bear());
    g.battlefield_find_mut(pact).unwrap().attached_to = Some(bearer);
    // Seat 0's one draw of the turn is spent, on a Hill Giant.
    ready(&mut g, 1, catalog::narset_parter_of_veils());
    let giant = on_top(&mut g, 0, catalog::hill_giant());
    resolve(&mut g, &Effect::Draw { who: crabomination::effect::Selector::You, amount: crabomination::card::Value::ONE }, pact, 0);
    assert!(in_hand(&g, 0, giant));
    let before = life(&g, 0);
    assert!(attack(&mut g, bearer, 1));
    assert_eq!(pt(&g, bearer), (2, 2));
    assert_eq!((life(&g, 0), cards(&g, 0)), (before, 1));
}

/// CR 604.3 — Karn's power and toughness are a CDA, so a base-P/T setter overwrites them.
#[test]
fn karns_size_is_a_base_value() {
    use crabomination::card::Value;
    use crabomination::effect::{Duration, Selector};
    let mut g = pod(2);
    let karn = ready(&mut g, 0, catalog::karn_legacy_reforged());
    assert_eq!(pt(&g, karn), (5, 5));
    let shrink = Effect::SetBasePT {
        what: Selector::This,
        power: Value::Const(3),
        toughness: Value::Const(3),
        duration: Duration::EndOfTurn,
    };
    resolve(&mut g, &shrink, karn, 0);
    assert_eq!(pt(&g, karn), (3, 3));
}

/// ⚠ Needs `battle_land` (bfz/lands.rs) fixed to one `tap_for` per color: a battle land taps for one mana.
#[test]
fn a_battle_land_taps_for_one_mana() {
    for index in [0, 1] {
        let mut g = pod(2);
        let land = ready(&mut g, 0, catalog::eclipsed_steppe());
        g.perform_action(GameAction::ActivateAbility {
            card_id: land,
            ability_index: index,
            target: None,
            additional_targets: vec![],
            x_value: None,
            mode: None,
        })
        .unwrap();
        assert_eq!(g.players[0].mana_pool.total(), 1);
    }
}

/// "Whenever equipped creature attacks … it": the attacker, though the Equipment has moved since.
#[test]
fn an_equipments_attack_trigger_follows_the_attacker() {
    use crabomination::game::types::{Attack, AttackTarget};
    for pact in [false, true] {
        let mut g = pod(2);
        let def = if pact { catalog::pact_weapon() } else { catalog::sword_of_hours() };
        let gear = ready(&mut g, 0, def);
        let (attacker, other) = (ready(&mut g, 0, bear()), ready(&mut g, 0, bear()));
        g.battlefield_find_mut(gear).unwrap().attached_to = Some(attacker);
        on_top(&mut g, 0, catalog::ornithopter());
        on_top(&mut g, 0, catalog::elvish_mystic());
        g.step = TurnStep::DeclareAttackers;
        g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker, target: AttackTarget::Player(1) }]))
            .unwrap();
        g.battlefield_find_mut(gear).unwrap().attached_to = Some(other);
        drain_stack(&mut g);
        assert_eq!((pt(&g, attacker), pt(&g, other)), ((3, 3), (2, 2)));
    }
}

/// Criminal Past grants "this creature gets +X/+0": X reads the graveyard of the commander's controller.
#[test]
fn criminal_past_reads_the_commanders_controllers_graveyard() {
    let mut g = pod(2);
    let cmdr = ready(&mut g, 0, bear());
    g.players[0].commanders.push(cmdr);
    ready(&mut g, 0, catalog::criminal_past());
    bury(&mut g, 0, bear());
    for _ in 0..3 {
        bury(&mut g, 1, bear());
    }
    for (seat, power) in [(0, 3), (1, 5)] {
        g.battlefield_find_mut(cmdr).unwrap().controller = seat;
        g.check_state_based_actions();
        assert_eq!(pt(&g, cmdr), (power, 2));
    }
}

/// "Those creatures" are the eight declared, one removed from combat included.
#[test]
fn champions_from_beyond_pumps_an_attacker_removed_from_combat() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::champions_from_beyond());
    let team: Vec<_> = (0..8).map(|_| ready(&mut g, 0, bear())).collect();
    g.step = TurnStep::DeclareAttackers;
    let attacks = team
        .iter()
        .map(|&attacker| crabomination::game::types::Attack {
            attacker,
            target: crabomination::game::types::AttackTarget::Player(1),
        })
        .collect();
    g.perform_action(GameAction::DeclareAttackers(attacks)).unwrap();
    g.attacking.retain(|a| a.attacker != team[0]);
    drain_stack(&mut g);
    assert!(team.iter().all(|&id| pt(&g, id) == (6, 6)));
}

/// CR 603.4 — Liberator and Veteran Soldier ask their "if" again on resolution.
#[test]
fn cr_603_4_liberator_and_veteran_soldier_ask_twice() {
    for grown in [false, true] {
        let mut g = pod(2);
        let lib = ready(&mut g, 0, catalog::liberator_urzas_battlethopter());
        let spell = hand(&mut g, 0, bear());
        g.players[0].mana_pool.add(crabomination::mana::Color::Green, 2);
        g.perform_action(GameAction::CastSpell { card_id: spell, target: None, additional_targets: vec![], mode: None, x_value: None })
            .unwrap();
        g.battlefield_find_mut(lib).unwrap().power_bonus = grown as i32;
        drain_stack(&mut g);
        assert_eq!(count(&g, lib, CounterType::PlusOnePlusOne), !grown as u32);
    }
    for outgrown in [false, true] {
        let mut g = pod(3);
        ready(&mut g, 0, catalog::veteran_soldier());
        let cmdr = ready(&mut g, 0, bear());
        g.players[0].commanders = vec![cmdr];
        g.step = TurnStep::DeclareAttackers;
        g.perform_action(GameAction::DeclareAttackers(vec![crabomination::game::types::Attack {
            attacker: cmdr,
            target: crabomination::game::types::AttackTarget::Player(1),
        }]))
        .unwrap();
        if outgrown {
            g.players[2].life = 30;
        }
        drain_stack(&mut g);
        assert_eq!(tokens(&g, 0).len(), if outgrown { 0 } else { 2 });
    }
}

/// "If you do": a Hawk that died in response fetches nothing.
#[test]
fn cartographers_hawk_gone_fetches_nothing() {
    let mut g = pod(2);
    let hawk = ready(&mut g, 0, catalog::cartographers_hawk());
    ready(&mut g, 1, catalog::island());
    let plains = on_top(&mut g, 0, catalog::plains());
    assert!(attack(&mut g, hawk, 1));
    while g.stack.is_empty() {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    script(&mut g, [DecisionAnswer::Bool(true), DecisionAnswer::Search(Some(plains))]);
    destroy(&mut g, hawk);
    assert!(in_graveyard(&g, 0, hawk));
    assert_eq!(named(&g, "Plains"), 0);
}

/// Tend the Pests creates its X Pests at once: "those tokens plus a Frog" adds one Frog.
#[test]
fn tend_the_pests_is_one_creation() {
    let mut g = pod(2);
    let mut quina = catalog::quina_qu_gourmet();
    quina.card_types = vec![crabomination::card::CardType::Enchantment];
    ready(&mut g, 0, quina);
    ready(&mut g, 0, bear());
    cast(&mut g, catalog::tend_the_pests(), &[]);
    assert_eq!((named(&g, "Pest"), named(&g, "Frog")), (2, 1));
}

/// CR 604.3 — Stonework Packbeast's types are its own in every zone; Celebr-8000 has no row past a 6.
#[test]
fn packbeast_types_and_celebr_rows() {
    use crabomination::card::CreatureType;
    let types = catalog::stonework_packbeast().subtypes.creature_types;
    assert!(types.contains(&CreatureType::Beast) && types.contains(&CreatureType::Wizard));
    let celebr = catalog::celebr_8000();
    let Effect::RollDie { results, .. } = &celebr.triggered_abilities[0].effect else { panic!("no roll") };
    assert!(results.iter().all(|(_, high, _)| *high <= 6));
}

/// Made during an end step, Mimic Vat's token lasts until the next one, and keeps its haste.
#[test]
fn mimic_vat_token_keeps_haste() {
    let mut g = pod(2);
    let vat = ready(&mut g, 0, catalog::mimic_vat());
    let card = g.add_card_to_exile(0, bear());
    g.exile.iter_mut().find(|c| c.id == card).unwrap().exiled_with = Some(vat);
    end_step(&mut g, 0);
    assert!(activate(&mut g, vat, 0, &[]));
    let token = tokens(&g, 0)[0];
    until(&mut g, 1, TurnStep::PreCombatMain);
    assert!(has(&g, token, crabomination::card::Keyword::Haste));
}

/// CR 707.9b — the sacrifice clause is copiable, and a doubled copy has it on both tokens.
#[test]
fn face_yourself_copies_carry_the_sacrifice() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::parallel_lives());
    ready(&mut g, 1, bear());
    cast(&mut g, catalog::face_yourself(), &[Target::Player(1)]);
    let token = tokens(&g, 0)[0];
    resolve(&mut g, &Effect::Populate { who: crabomination::effect::PlayerRef::You }, token, 0);
    assert_eq!(tokens(&g, 0).len(), 4);
    until(&mut g, 0, TurnStep::End);
    assert!(tokens(&g, 0).is_empty());
}

/// "This creature or another creature you control with …": the condition is only the other's.
#[test]
fn this_or_another_with_a_quality_has_no_condition_on_itself() {
    let mut g = pod(2);
    let mut tyrant = catalog::vaultborn_tyrant();
    tyrant.power = 3;
    enters(&mut g, 0, tyrant);
    assert_eq!(life(&g, 0), 23);

    let mut g = pod(2);
    let top = on_top(&mut g, 0, bear());
    let mut shell = catalog::fecund_greenshell();
    shell.toughness = 4;
    enters(&mut g, 0, shell);
    assert!(in_hand(&g, 0, top));

    let mut g = pod(2);
    let mut savior = catalog::jackdaw_savior();
    savior.keywords.clear();
    let savior = ready(&mut g, 0, savior);
    let elves = bury(&mut g, 0, catalog::llanowar_elves());
    destroy(&mut g, savior);
    assert!(on_board(&g, elves));
}

/// Harsh Mentor hears a land sacrificed to pay for its own ability: it was on the battlefield.
#[test]
fn harsh_mentor_hears_a_land_sacrificed_as_the_cost() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::harsh_mentor());
    let wilds = ready(&mut g, 1, catalog::evolving_wilds());
    g.active_player_idx = 1;
    g.priority.player_with_priority = 1;
    let before = life(&g, 1);
    g.perform_action(GameAction::ActivateAbility {
        card_id: wilds,
        ability_index: 0,
        target: None,
        additional_targets: vec![],
        x_value: None,
        mode: None,
    })
    .unwrap();
    drain_stack(&mut g);
    assert_eq!(life(&g, 1), before - 2);
}

/// Mage Slayer: the creature that attacked deals its power, though another wears the Equipment by then.
#[test]
fn mage_slayer_reads_the_creature_that_attacked() {
    use crabomination::game::types::{Attack, AttackTarget};
    let mut g = pod(2);
    let bear_id = ready(&mut g, 0, bear());
    let giant = ready(&mut g, 0, catalog::hill_giant());
    let slayer = ready(&mut g, 0, catalog::mage_slayer());
    g.battlefield_find_mut(slayer).unwrap().attached_to = Some(bear_id);
    g.step = TurnStep::DeclareAttackers;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker: bear_id, target: AttackTarget::Player(1) }])).unwrap();
    g.battlefield_find_mut(slayer).unwrap().attached_to = Some(giant);
    let before = life(&g, 1);
    drain_stack(&mut g);
    assert_eq!(life(&g, 1), before - 2);
}

/// "When you do" needs the deed: a Smoke Bomb destroyed in response is not sacrificed, nor does a
/// dead Leatherhead give up a counter.
#[test]
fn a_reflexive_trigger_needs_its_deed_done() {
    use crabomination::card::Keyword;
    let mut g = pod(2);
    let mine = ready(&mut g, 0, bear());
    let bomb = ready(&mut g, 0, catalog::smoke_bomb());
    g.step = TurnStep::Upkeep;
    g.fire_step_triggers(TurnStep::Upkeep);
    destroy(&mut g, bomb);
    assert!(!has(&g, mine, Keyword::Unblockable));

    let mut g = pod(2);
    let ring = ready(&mut g, 1, catalog::sol_ring());
    let croc = enters(&mut g, 0, catalog::leatherhead_swamp_stalker());
    g.clear_sickness(croc);
    script(&mut g, [yes(), yes()]);
    assert!(attack(&mut g, croc, 1));
    while g.stack.is_empty() {
        assert_ne!(g.step, TurnStep::PostCombatMain, "her trigger goes on the stack");
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    destroy(&mut g, croc);
    assert!(on_board(&g, ring));
}

/// The War Doctor counts exiled cards, not tokens; with no counters it damages, and so dooms, nothing.
#[test]
fn the_war_doctor_wants_cards_and_counters() {
    use crabomination::effect::Selector;
    use crabomination::game::EffectContext;
    let mut g = pod(2);
    let doctor = ready(&mut g, 0, catalog::the_war_doctor());
    let token = ready(&mut g, 1, bear());
    g.battlefield_find_mut(token).unwrap().is_token = true;
    resolve(&mut g, &Effect::Exile { what: Selector::ExactObjects(vec![token]) }, doctor, 0);
    assert_eq!(count(&g, doctor, CounterType::Time), 0);

    let foe = ready(&mut g, 1, bear());
    let shot = catalog::the_war_doctor().triggered_abilities[2].effect.clone();
    g.resolve_effect(&shot, &EffectContext::for_ability(doctor, 0, Some(perm(foe)))).unwrap();
    destroy(&mut g, foe);
    assert!(in_graveyard(&g, 1, foe));
}

/// Akroma counts "hexproof from [quality]" as hexproof.
#[test]
fn akroma_counts_hexproof_from() {
    use crabomination::card::Keyword;
    let mut g = pod(2);
    ready(&mut g, 0, catalog::akroma_vision_of_ixidor());
    let mut shy = bear();
    shy.keywords.push(Keyword::HexproofFromColor(crabomination::mana::Color::Black));
    let shy = ready(&mut g, 0, shy);
    begin(&mut g, 0, TurnStep::BeginCombat);
    assert_eq!(pt(&g, shy), (3, 3));
}

/// Screaming Nemesis locks only a player it dealt damage to.
#[test]
fn screaming_nemesis_locks_only_whom_it_damaged() {
    use crabomination::game::EffectContext;
    for amount in [0, 2] {
        let mut g = pod(2);
        let nemesis = ready(&mut g, 0, catalog::screaming_nemesis());
        let hit = catalog::screaming_nemesis().triggered_abilities[0].effect.clone();
        let mut ctx = EffectContext::for_ability(nemesis, 0, Some(Target::Player(1)));
        ctx.event_amount = amount;
        g.resolve_effect(&hit, &ctx).unwrap();
        assert_eq!(g.players[1].cannot_gain_life, amount > 0);
    }
}

/// Storm of Saruman's copy may take a new target.
#[test]
fn storm_of_saruman_retargets_the_copy() {
    let mut g = pod(3);
    ready(&mut g, 0, catalog::storm_of_saruman());
    let start = life(&g, 1);
    cast(&mut g, catalog::lightning_bolt(), &[Target::Player(1)]);
    script(&mut g, [DecisionAnswer::Target(Target::Player(2))]);
    cast(&mut g, catalog::lightning_bolt(), &[Target::Player(1)]);
    assert_eq!((life(&g, 1), life(&g, 2)), (start - 6, start - 3));
}

/// Share the Spoils' cards can't be played once it has left.
#[test]
fn share_the_spoils_closes_as_it_leaves() {
    let mut g = pod(2);
    let spoils = cast(&mut g, catalog::share_the_spoils(), &[]);
    let open = |g: &GameState| g.exile.iter().filter(|c| c.may_play_until.is_some()).count();
    assert_eq!(open(&g), 2);
    destroy(&mut g, spoils);
    assert_eq!(open(&g), 0);
}

/// A battle is "any target that isn't a Dinosaur" (Wrathful Raptors).
#[test]
fn wrathful_raptors_can_aim_at_a_battle() {
    use crabomination::effect::Selector;
    let mut g = pod(2);
    let siege = ready(&mut g, 1, catalog::invasion_of_zendikar());
    let raptors = ready(&mut g, 0, catalog::wrathful_raptors());
    let Effect::DealDamageFrom { to: Selector::TargetFiltered { filter, .. }, .. } =
        catalog::wrathful_raptors().triggered_abilities[0].effect.clone()
    else {
        panic!("deals damage to a target");
    };
    let aims = |id| g.evaluate_requirement_static(&filter, &perm(id), 0, Some(raptors));
    assert!(aims(siege) && !aims(raptors));
}
