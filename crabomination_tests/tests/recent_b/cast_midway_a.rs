//! CR 601.2, 118.9 — a spell cast as an effect resolves is a spell: by any face of its card, with whatever optional costs it
//! has (`game/midway.rs`, `game/free_face.rs`).

use super::judge_kit::*;
use crabomination::card::{CardDefinition, CardId, Zone};
use crabomination::catalog;
use crabomination::decision::{AutoDecider, Decider, Decision, DecisionAnswer};
use crabomination::effect::{Effect, Selector};
use crabomination::game::types::{GameAction as A, Target, TriggerPush};
use crabomination::game::{GameState, drain_stack};

fn cast_it(id: CardId, source_zone: Zone, pay_own_cost: bool, copy: bool) -> Effect {
    Effect::CastWithoutPayingImmediate {
        what: Selector::ExactObjects(vec![id]),
        source_zone,
        exile_after: false,
        copy,
        reduce_generic: 0,
        pay_own_cost,
    }
}

fn table() -> GameState {
    let mut g = pod(2);
    g.players[0].wants_ui = true;
    g.players[0].manual_mana = true;
    flood(&mut g, 0);
    g
}

/// Seat 0, a person, resolves `effect`: takes what is offered, answers an option question with the first of `say` it holds and
/// aims at `at`. What each option question offered.
fn resolve(g: &mut GameState, effect: Effect, say: &[&str], at: &[Target]) -> Vec<Vec<String>> {
    let source = ready(g, 0, catalog::sol_ring());
    g.push_stack(TriggerPush::new(source, 0, effect).build());
    let (mut offered, mut aims) = (Vec::new(), at.iter());
    for _ in 0..60 {
        let Some(p) = g.pending_decision.clone() else {
            if g.stack.is_empty() {
                break;
            }
            g.perform_action(A::PassPriority).unwrap();
            continue;
        };
        let answer = match &p.decision {
            Decision::OptionalTrigger { .. } => DecisionAnswer::Bool(true),
            Decision::ChooseOption { options, .. } => {
                offered.push(options.clone());
                let at = say.iter().find_map(|s| options.iter().position(|o| o.contains(s)));
                DecisionAnswer::Amount(at.unwrap_or_else(|| panic!("{say:?} in {options:?}")) as u32)
            }
            Decision::ChooseTarget { .. } => DecisionAnswer::Target(aims.next().or(at.last()).expect("a target").clone()),
            Decision::ChooseAmount { max, .. } => DecisionAnswer::Amount(*max),
            Decision::ChooseCards { min, candidates, .. } => DecisionAnswer::Cards(candidates.iter().take(*min as usize).map(|c| c.0).collect()),
            d => AutoDecider.decide(d),
        };
        g.perform_action(A::SubmitDecision(answer)).unwrap();
    }
    drain_stack(g);
    offered
}

const PLAIN: &str = "No additional cost";

fn exiled(g: &mut GameState, def: CardDefinition) -> CardId {
    g.add_card_to_exile(0, def)
}

/// CR 118.8 / 118.9d: "without paying its mana cost" leaves the kicker to be paid.
#[test]
fn a_spell_cast_midway_may_be_kicked() {
    for zone in [Zone::Exile, Zone::Graveyard, Zone::Hand, Zone::Library] {
        for (say, harm, mana) in [("Kicked", 4, 4), (PLAIN, 2, 0)] {
            let mut g = table();
            let def = catalog::burst_lightning();
            let id = match zone {
                Zone::Exile => exiled(&mut g, def),
                Zone::Graveyard => bury(&mut g, 0, def),
                Zone::Hand => hand(&mut g, 0, def),
                _ => super::cmdr_kit::on_top(&mut g, 0, def),
            };
            let before = g.players[0].mana_pool.floating();
            let offered = resolve(&mut g, cast_it(id, zone, false, false), &[say], &[Target::Player(1)]);
            assert_eq!(offered, [["Kicked {4}", PLAIN]], "{zone:?}");
            assert_eq!(20 - g.players[1].life, harm, "{zone:?} {say}");
            assert_eq!(before - g.players[0].mana_pool.floating(), mana, "{zone:?} {say}");
            assert!(g.players[0].graveyard.iter().any(|c| c.id == id), "{zone:?}");
        }
    }
}

/// ... and every other optional cost, each once for what it buys.
#[test]
fn every_optional_cost_is_offered_midway() {
    let me = Target::Player(1);
    // Buyback: back to the hand.
    let mut g = table();
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let id = exiled(&mut g, catalog::capsize());
    assert_eq!(resolve(&mut g, cast_it(id, Zone::Exile, false, false), &["Buyback"], &[perm(bear)]), [["Buyback {3}", PLAIN]]);
    assert!(g.players[0].hand.iter().any(|c| c.id == id));
    // Entwine: both modes, each its target.
    let mut g = table();
    let id = exiled(&mut g, catalog::tooth_and_nail());
    let offered = resolve(&mut g, cast_it(id, Zone::Exile, false, false), &["Entwine"], &[]);
    assert_eq!(offered[0], ["Entwine {2}", PLAIN]);
    // Multikicker: the most the mana allows leads.
    let mut g = table();
    let id = exiled(&mut g, catalog::everflowing_chalice());
    let offered = resolve(&mut g, cast_it(id, Zone::Exile, false, false), &["{2} × 3"], &[]);
    assert_eq!(offered[0].last().map(String::as_str), Some(PLAIN));
    assert_eq!(g.battlefield_find(id).unwrap().kick_count, 3);
    // Casualty and bargain, behind the plain cast.
    let mut g = table();
    ready(&mut g, 0, catalog::grizzly_bears());
    let id = exiled(&mut g, catalog::torch_the_tower());
    let bear = ready(&mut g, 1, catalog::hill_giant());
    let offered = resolve(&mut g, cast_it(id, Zone::Exile, false, false), &["Bargain: sacrifice Sol Ring"], &[perm(bear)]);
    assert_eq!(offered, [[PLAIN, "Bargain: sacrifice Sol Ring"]]);
    assert!(g.battlefield_find(bear).is_none(), "three damage");
    let mut g = table();
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let id = exiled(&mut g, catalog::light_em_up());
    let foes = [catalog::grizzly_bears(), catalog::grizzly_bears()].map(|d| ready(&mut g, 1, d));
    let offered = resolve(&mut g, cast_it(id, Zone::Exile, false, false), &["Casualty"], &[perm(foes[0]), perm(foes[1])]);
    assert_eq!(offered[0], [PLAIN, "Casualty: sacrifice Grizzly Bears"]);
    assert!(g.battlefield_find(bear).is_none());
    // Replicate.
    let mut g = table();
    let rocks = [catalog::arcane_signet(), catalog::arcane_signet()].map(|d| ready(&mut g, 1, d));
    let id = exiled(&mut g, catalog::shattering_spree());
    let offered = resolve(&mut g, cast_it(id, Zone::Exile, false, false), &["Replicate {R}"], &[perm(rocks[0]), perm(rocks[1])]);
    assert!(offered[0].contains(&"Replicate {R}".to_string()), "{offered:?}");
    // For its cost, the kicker on top; a copy is kicked too, and the card stays.
    for copy in [false, true] {
        let mut g = table();
        let id = exiled(&mut g, catalog::burst_lightning());
        let before = g.players[0].mana_pool.floating();
        resolve(&mut g, cast_it(id, Zone::Exile, true, copy), &["Kicked"], std::slice::from_ref(&me));
        assert_eq!((20 - g.players[1].life, before - g.players[0].mana_pool.floating()), (4, 5), "copy: {copy}");
        assert_eq!(g.exile.iter().any(|c| c.id == id), copy);
        assert!(g.players[0].hand.is_empty());
    }
    // No mana, no question.
    let mut g = table();
    g.players[0].mana_pool = Default::default();
    let id = exiled(&mut g, catalog::burst_lightning());
    assert!(resolve(&mut g, cast_it(id, Zone::Exile, false, false), &[], &[me]).is_empty());
    assert_eq!(g.players[1].life, 18);
}

/// CR 715.3a / 709.3a / 712.11b — "you may cast that card" is any of its faces.
#[test]
fn that_card_is_cast_by_either_half() {
    let mut g = table();
    let giant = exiled(&mut g, catalog::bonecrusher_giant());
    let offered = resolve(&mut g, cast_it(giant, Zone::Exile, false, false), &["Stomp"], &[Target::Player(1)]);
    assert_eq!(offered, [["Bonecrusher Giant", "Stomp"]]);
    assert_eq!(g.players[1].life, 18);
    assert!(g.exile.iter().any(|c| c.id == giant && c.on_adventure));
    // Paid for, each its own cost; the dearer isn't offered where only the other can be paid.
    let mut g = table();
    let giant = exiled(&mut g, catalog::bonecrusher_giant());
    let before = g.players[0].mana_pool.floating();
    resolve(&mut g, cast_it(giant, Zone::Exile, true, false), &["Stomp"], &[Target::Player(1)]);
    assert_eq!(before - g.players[0].mana_pool.floating(), 2);
    // A copy is a copy of the whole card (CR 707.12).
    let mut g = table();
    let giant = exiled(&mut g, catalog::bonecrusher_giant());
    resolve(&mut g, cast_it(giant, Zone::Exile, false, true), &["Stomp"], &[Target::Player(1)]);
    assert_eq!(g.players[1].life, 18);
    assert!(g.exile.iter().any(|c| c.id == giant && !c.on_adventure));
    // Tibalt off Valki: a card named, not a mana value.
    let mut g = table();
    let valki = exiled(&mut g, catalog::valki_god_of_lies());
    resolve(&mut g, cast_it(valki, Zone::Exile, false, false), &["Tibalt"], &[]);
    assert_eq!(name(&g, valki), "Tibalt, Cosmic Impostor");
}

/// CR 601.3e — "you may cast it if it's an instant or sorcery spell": Stomp off a Bonecrusher Giant, and never the Giant.
#[test]
fn a_restricted_cast_is_held_to_the_face() {
    use crabomination::card::{CardType, SelectionRequirement as R};
    let fitting = |id: CardId, fits: R| match cast_it(id, Zone::Exile, false, false) {
        Effect::CastWithoutPayingImmediate { what, source_zone, exile_after, copy, reduce_generic, pay_own_cost } => {
            let what = crabomination::effect::shortcut::castable_as(what, fits);
            Effect::CastWithoutPayingImmediate { what, source_zone, exile_after, copy, reduce_generic, pay_own_cost }
        }
        _ => unreachable!(),
    };
    let spell = || R::HasCardType(CardType::Instant).or(R::HasCardType(CardType::Sorcery));
    let mut g = table();
    let giant = exiled(&mut g, catalog::bonecrusher_giant());
    assert!(resolve(&mut g, fitting(giant, spell()), &[], &[Target::Player(1)]).is_empty());
    assert_eq!(g.players[1].life, 18, "Stomp, unasked");
    let mut g = table();
    let bear = exiled(&mut g, catalog::grizzly_bears());
    resolve(&mut g, fitting(bear, spell()), &[], &[]);
    assert!(g.exile.iter().any(|c| c.id == bear));
    let mut g = table();
    let valki = exiled(&mut g, catalog::valki_god_of_lies());
    assert!(resolve(&mut g, fitting(valki, R::ManaValueAtMost(4)), &[], &[]).is_empty());
    assert_eq!(name(&g, valki), "Valki, God of Lies");
    // Galvanoth, on the card itself; a headless seat casts fronts alone.
    for person in [true, false] {
        let mut g = table();
        (g.players[0].wants_ui, g.players[0].manual_mana) = (person, person);
        let giant = super::cmdr_kit::on_top(&mut g, 0, catalog::bonecrusher_giant());
        let upkeep = catalog::galvanoth().triggered_abilities[0].effect.clone();
        resolve(&mut g, upkeep, &[], &[Target::Player(1)]);
        assert_eq!(g.players[1].life, if person { 18 } else { 20 });
        assert_eq!(g.exile.iter().any(|c| c.id == giant), person);
    }
}

/// CR 707.12 — "copy it, then you may cast the copy": a person says whether, and at what (Reenact the Crime and sixteen
/// others cast it for them); the copy is cast from where the card is, and leaves nothing behind.
#[test]
fn a_copy_cast_midway_is_its_casters() {
    for zone in [Zone::Graveyard, Zone::Exile] {
        for declined in [false, true] {
            let mut g = table();
            let id = if zone == Zone::Exile { exiled(&mut g, catalog::burst_lightning()) } else { bury(&mut g, 0, catalog::burst_lightning()) };
            let source = ready(&mut g, 0, catalog::sol_ring());
            g.push_stack(TriggerPush::new(source, 0, Effect::CopyCardAndCastFree { what: Selector::ExactObjects(vec![id]) }).build());
            g.perform_action(A::PassPriority).unwrap();
            g.perform_action(A::PassPriority).unwrap();
            let mut from = None;
            for a in [DecisionAnswer::Bool(!declined), DecisionAnswer::Amount(1), DecisionAnswer::Target(Target::Player(1))] {
                g.submit_decision(a).unwrap();
                if let Some(crabomination::game::types::StackItem::Spell { card, .. }) = g.stack.last() {
                    from = Some((card.cast_from_hand, card.cast_from_exile, card.cast_from_graveyard));
                }
                if declined {
                    break;
                }
            }
            drain_stack(&mut g);
            assert_eq!(g.players[1].life, if declined { 20 } else { 18 });
            assert_eq!(from, (!declined).then_some((false, zone == Zone::Exile, zone == Zone::Graveyard)));
            assert_eq!(g.exile.len() + g.players[0].graveyard.len(), 1, "the card alone");
            assert!(g.players[0].hand.is_empty());
        }
    }
}

/// CR 118.9d — life "rather than" the mana cost (Bolas's Citadel) is an alternative cost, and the kicker is owed beside it.
#[test]
fn off_a_citadel_a_spell_may_be_kicked() {
    let mut g = table();
    ready(&mut g, 0, catalog::bolass_citadel());
    let id = super::cmdr_kit::on_top(&mut g, 0, catalog::burst_lightning());
    let (mana, life) = (g.players[0].mana_pool.floating(), g.players[0].life);
    g.perform_action(A::CastSpellKicked { card_id: id, target: Some(Target::Player(1)), additional_targets: vec![], mode: None, x_value: None }).unwrap();
    drain_stack(&mut g);
    assert_eq!((g.players[1].life, life - g.players[0].life, mana - g.players[0].mana_pool.floating()), (16, 1, 4));
    // Rashmi: Stomp off the top is a spell with lesser mana value, whatever the Giant's is.
    let mut g = table();
    ready(&mut g, 0, catalog::rashmi_eternities_crafter());
    let giant = super::cmdr_kit::on_top(&mut g, 0, catalog::bonecrusher_giant());
    resolve(&mut g, Effect::Noop, &[], &[]);
    let bear = hand(&mut g, 0, catalog::hill_giant());
    g.perform_action(A::CastSpell { card_id: bear, target: None, additional_targets: vec![], mode: None, x_value: None }).unwrap();
    resolve(&mut g, Effect::Noop, &["Stomp"], &[Target::Player(1)]);
    assert_eq!(g.players[1].life, 18);
    assert!(g.exile.iter().any(|c| c.id == giant && c.on_adventure));
}

/// CR 601.2d / 608.2b — what was divided stays divided when a target leaves, in a group of targets too, and "earthbend 3, then
/// earthbend 3" gives the land that is left its own three counters.
#[test]
fn a_target_that_left_leaves_the_others_their_share() {
    use crabomination::card::CounterType::PlusOnePlusOne;
    let mut g = pod(2);
    let rock = ready(&mut g, 1, catalog::sol_ring());
    let bears = [0, 1, 2].map(|_| ready(&mut g, 0, catalog::grizzly_bears()));
    let rhino = ready(&mut g, 0, catalog::rhino_terrible_trampler());
    let effect = catalog::rhino_terrible_trampler().triggered_abilities[0].effect.clone();
    g.push_stack(TriggerPush::new(rhino, 0, effect).target(Some(perm(rock))).additional_targets(bears.map(perm).to_vec()).build());
    destroy(&mut g, bears[0]);
    drain_stack(&mut g);
    assert!(g.battlefield_find(rock).is_none());
    assert_eq!([count(&g, bears[1], PlusOnePlusOne), count(&g, bears[2], PlusOnePlusOne)], [1, 1]);
    let mut g = pod(2);
    flood(&mut g, 0);
    let lands = [0, 1].map(|_| ready(&mut g, 0, catalog::forest()));
    announce(&mut g, 0, catalog::cracked_earth_technique(), &lands.map(perm));
    destroy(&mut g, lands[0]);
    drain_stack(&mut g);
    assert_eq!(count(&g, lands[1], PlusOnePlusOne), 3);
}

/// Seat 0, a person, sends `action` with no target: the prompts it is asked, each answered with the next of `at`.
fn sent(g: &mut GameState, action: A, at: &[Target]) -> usize {
    g.perform_action(action).unwrap();
    let mut aims = at.iter();
    while let Some(p) = g.pending_decision.clone() {
        let answer = match &p.decision {
            Decision::ChooseTarget { legal, .. } => {
                let t = aims.next().expect("a target");
                assert!(legal.contains(t), "{t:?} in {legal:?}");
                DecisionAnswer::Target(t.clone())
            }
            Decision::ChooseCards { candidates, .. } => {
                let Some(Target::Permanent(id)) = aims.next() else { panic!("a card") };
                assert!(candidates.iter().any(|c| c.0 == *id));
                DecisionAnswer::Cards(vec![*id])
            }
            d => AutoDecider.decide(d),
        };
        g.submit_decision(answer).unwrap();
    }
    drain_stack(g);
    at.len() - aims.len()
}

/// CR 601.2c / 702.33 — kicked out of the hand, a spell that is then aimed at a second creature asks for both. It asked for the
/// first and refused the cast.
#[test]
fn a_kicked_spell_asks_for_every_target() {
    let kicked = |card_id| A::CastSpellKicked { card_id, target: None, additional_targets: vec![], mode: None, x_value: None };
    for midway in [false, true] {
        let mut g = table();
        let foes = [catalog::hill_giant(), catalog::grizzly_bears()].map(|d| ready(&mut g, 1, d));
        let id = hand(&mut g, 0, catalog::jilt());
        if midway {
            resolve(&mut g, cast_it(id, Zone::Hand, true, false), &["Kicked"], &foes.map(perm));
        } else {
            assert_eq!(sent(&mut g, kicked(id), &foes.map(perm)), 2);
        }
        assert!(g.players[1].hand.iter().any(|c| c.id == foes[0]), "midway: {midway}");
        assert!(g.battlefield_find(foes[1]).is_none(), "midway: {midway}");
    }
}

/// CR 702.42b — entwined, a spell takes both modes and a target for each, wherever it is cast from; each is held to its own.
#[test]
fn an_entwined_spell_aims_each_of_its_modes() {
    let entwined = |card_id, target: Option<Target>, more: Vec<Target>| {
        A::CastSpellEntwine { card_id, target, additional_targets: more, mode: None, x_value: None }
    };
    for midway in [false, true] {
        let mut g = table();
        let bear = bury(&mut g, 0, catalog::grizzly_bears());
        let id = hand(&mut g, 0, catalog::gravedig());
        let at = [Target::Player(0), perm(bear)];
        if midway {
            resolve(&mut g, cast_it(id, Zone::Hand, true, false), &["Entwine"], &at);
        } else {
            assert_eq!(sent(&mut g, entwined(id, None, vec![]), &at), 2);
        }
        assert_eq!(super::cmdr_kit::tokens(&g, 0).len(), 1, "midway: {midway}");
        assert!(g.players[0].hand.iter().any(|c| c.id == bear), "midway: {midway}");
    }
    // The second mode's target is checked against that mode.
    let mut g = table();
    (g.players[0].wants_ui, g.players[0].manual_mana) = (false, false);
    let id = hand(&mut g, 0, catalog::gravedig());
    let ring = bury(&mut g, 0, catalog::sol_ring());
    assert!(g.perform_action(entwined(id, Some(Target::Player(0)), vec![perm(ring)])).is_err());
}

/// CR 602.2b / 601.2c — an ability with two targets is activated by clicking one and being asked for the other. It was refused
/// (Brass Squire, Goblin Welder, Soul Conduit and some forty more). The second is offered only where it is legal.
#[test]
fn an_ability_asks_for_every_target() {
    let click = |card_id, target| A::ActivateAbility { card_id, ability_index: 0, target: Some(target), additional_targets: vec![], x_value: None, mode: None };
    let mut g = table();
    let squire = ready(&mut g, 0, catalog::brass_squire());
    let axe = ready(&mut g, 0, catalog::bonesplitter());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    assert_eq!(sent(&mut g, click(squire, perm(axe)), &[perm(bear)]), 1);
    assert_eq!(g.battlefield_find(axe).unwrap().attached_to, Some(bear));
    let mut g = table();
    let conduit = ready(&mut g, 0, catalog::soul_conduit());
    g.players[1].life = 3;
    let mine = g.players[0].life;
    assert_eq!(sent(&mut g, click(conduit, Target::Player(0)), &[Target::Player(1)]), 1);
    assert_eq!((g.players[0].life, g.players[1].life), (3, mine));
}

/// CR 606.4 — an ultimate of several targets isn't offered, nor asked about, before its loyalty is there.
#[test]
fn an_ultimate_is_not_offered_early() {
    for (loyalty, offered) in [(3, false), (6, true)] {
        let mut g = table();
        ready(&mut g, 1, catalog::grizzly_bears());
        let sorin = walker(&mut g, 0, catalog::sorin_lord_of_innistrad(), loyalty);
        let live = g.compute_hand_affordances(0).activatable_loyalty;
        assert_eq!(live.contains(&(sorin, 2)), offered, "at {loyalty}");
    }
}

/// CR 601.2b — "target creature card with mana value X in your graveyard": the card says X, and one too dear isn't offered.
#[test]
fn a_buried_card_names_its_x() {
    let mut g = table();
    let lazav = ready(&mut g, 0, catalog::lazav_the_multifarious());
    let giant = bury(&mut g, 0, catalog::hill_giant());
    let wurm = bury(&mut g, 0, catalog::craw_wurm());
    g.players[0].mana_pool = Default::default();
    g.players[0].mana_pool.add_colorless(5);
    g.perform_action(A::ActivateAbility { card_id: lazav, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None }).unwrap();
    let Some(Decision::ChooseCards { candidates, .. }) = g.pending_decision.as_ref().map(|p| p.decision.clone()) else { panic!("which card") };
    assert_eq!(candidates.iter().map(|c| c.0).collect::<Vec<_>>(), [giant], "not {wurm:?}, for six");
    g.submit_decision(DecisionAnswer::Cards(vec![giant])).unwrap();
    drain_stack(&mut g);
    assert_eq!((pt(&g, lazav), g.players[0].mana_pool.floating()), ((3, 3), 1));
}

/// A card a permanent (or a spell this turn) lets a player cast from the graveyard is offered to a person there, whichever
/// permission it is: what the engine takes, the client lights.
#[test]
fn every_lender_of_the_graveyard_is_offered() {
    type Def = fn() -> CardDefinition;
    let rows: [(&str, Def, Def); 12] = [
        ("Kess", catalog::kess_dissident_mage, catalog::divination),
        ("Karador", catalog::karador_ghost_chieftain, catalog::grizzly_bears),
        ("Lurrus", catalog::lurrus_of_the_dream_den, catalog::grizzly_bears),
        ("Muldrotha", catalog::muldrotha_the_gravetide, catalog::grizzly_bears),
        ("Gisa and Geralf", catalog::gisa_and_geralf, catalog::diregraf_ghoul),
        ("Serra Paragon", catalog::serra_paragon, catalog::grizzly_bears),
        ("Rivaz", catalog::rivaz_of_the_claw, catalog::dragon_hatchling),
        ("Underworld Breach", catalog::underworld_breach, catalog::divination),
        ("Kotis", catalog::kotis_sibsig_champion, catalog::grizzly_bears),
        ("Abandoned Sarcophagus", catalog::abandoned_sarcophagus, catalog::hieroglyphic_illumination),
        ("Haakon", catalog::haakon_stromgald_scourge, catalog::white_knight),
        ("Yawgmoth's Will", catalog::yawgmoths_will, catalog::divination),
    ];
    let mut wrong = Vec::new();
    for (name, lender, card) in rows {
        let mut g = pod(2);
        for _ in 0..4 {
            bury(&mut g, 0, catalog::ornithopter());
        }
        let id = bury(&mut g, 0, card());
        if lender().is_permanent() {
            ready(&mut g, 0, lender());
        } else {
            cast(&mut g, lender(), &[]);
        }
        flood(&mut g, 0);
        let plain = |card_id| A::CastSpell { card_id, target: None, additional_targets: vec![], mode: None, x_value: None };
        let takes = g.clone().perform_action(plain(id)).is_ok();
        g.players[0].wants_ui = true;
        let live = g.compute_hand_affordances(0);
        let lit = live.castable_graveyard.contains(&id) || live.zone_plays.iter().any(|z| z.card == id) || live.play_ways.iter().any(|w| w.card == id);
        if !lit {
            wrong.push(format!("{name}: engine takes it plainly: {takes}, not offered"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// CR 601.2f — a spell is offered if it can be paid for at some target: one, of any number (strive), or one it costs less at.
#[test]
fn a_spell_is_offered_at_the_target_it_can_be_paid_for() {
    let lit = |spell: fn() -> CardDefinition, mana: u32, bears: usize| {
        let mut g = pod(2);
        for _ in 0..bears {
            ready(&mut g, 0, catalog::grizzly_bears());
            ready(&mut g, 1, catalog::grizzly_bears());
        }
        let id = hand(&mut g, 0, spell());
        g.players[0].mana_pool = Default::default();
        for c in crabomination::mana::Color::ALL {
            g.players[0].mana_pool.add(c, mana);
        }
        g.players[0].wants_ui = true;
        g.compute_hand_affordances(0).castable.contains(&id)
    };
    // {2}{W}, and {1}{W} more for each target past the first.
    assert!(lit(catalog::phalanx_formation, 1, 4));
    assert!(!lit(catalog::phalanx_formation, 0, 4));
}

/// CR 601.2b — "Kicker—Sacrifice a land" midway: the caster says which.
#[test]
fn a_kicker_paid_midway_takes_the_land_its_caster_names() {
    let mut g = table();
    let lands = [catalog::forest(), catalog::island(), catalog::swamp()].map(|d| ready(&mut g, 0, d));
    let foe = ready(&mut g, 1, catalog::grizzly_bears());
    let id = exiled(&mut g, catalog::magma_burst());
    g.push_stack(TriggerPush::new(foe, 0, cast_it(id, Zone::Exile, false, false)).build());
    let mut asked = false;
    for _ in 0..30 {
        let Some(p) = g.pending_decision.clone() else {
            if g.stack.is_empty() { break; }
            g.perform_action(A::PassPriority).unwrap();
            continue;
        };
        let answer = match &p.decision {
            Decision::ChooseOption { options, .. } => DecisionAnswer::Amount(options.iter().position(|o| o == "Kicked").expect("a kicker") as u32),
            Decision::ChooseCards { candidates, min, .. } => {
                asked = true;
                assert_eq!((candidates.len(), *min), (3, 2));
                DecisionAnswer::Cards(vec![lands[1], lands[2]])
            }
            Decision::ChooseTarget { legal, .. } => DecisionAnswer::Target(legal[0].clone()),
            Decision::OptionalTrigger { .. } => DecisionAnswer::Bool(true),
            d => AutoDecider.decide(d),
        };
        g.submit_decision(answer).unwrap();
    }
    assert!(asked);
    assert!(g.battlefield_find(lands[0]).is_some() && g.battlefield_find(lands[1]).is_none() && g.battlefield_find(lands[2]).is_none());
}

/// CR 601.2c, 601.2h / 602.2b — targets are chosen before costs are paid: what is sacrificed may be what is aimed at. Casualty's
/// copy is then free to be aimed elsewhere (702.153a).
#[test]
fn what_is_aimed_at_may_be_sacrificed() {
    let at = |id| Some(perm(id));
    let buried = |g: &GameState, id| g.players[0].graveyard.iter().any(|c| c.id == id);
    type Build = fn(CardId, CardId, Option<Target>) -> A;
    let plain: Build = |card_id, _, target| A::CastSpell { card_id, target, additional_targets: vec![], mode: None, x_value: None };
    let kicked: Build = |card_id, _, target| A::CastSpellKicked { card_id, target, additional_targets: vec![], mode: None, x_value: None };
    let casualty: Build =
        |card_id, sacrifice, target| A::CastSpellCasualty { card_id, sacrifice, target, additional_targets: vec![], mode: None, x_value: None };
    let bargain: Build =
        |card_id, sac, target| A::CastSpellBargain { card_id, sacrifice: Some(sac), target, additional_targets: vec![], mode: None, x_value: None };
    for (def, cast) in [
        (catalog::bone_splinters(), plain),
        (catalog::vicious_offering(), kicked),
        (catalog::light_em_up(), casualty),
        (catalog::torch_the_tower(), bargain),
    ] {
        let mut g = pod(2);
        flood(&mut g, 0);
        let name = def.name;
        let id = hand(&mut g, 0, def);
        let golem = ready(&mut g, 0, catalog::stone_golem());
        g.perform_action(cast(id, golem, at(golem))).unwrap_or_else(|e| panic!("{name}: {e:?}"));
        assert!(buried(&g, golem) && g.stack.len() == 1 + usize::from(name == "Light 'Em Up"), "{name}");
        drain_stack(&mut g);
        assert!(buried(&g, id), "{name}");
    }
    let mut g = pod(2);
    flood(&mut g, 0);
    let (from, golem) = (ready(&mut g, 0, catalog::attrition()), ready(&mut g, 0, catalog::stone_golem()));
    assert!(activate_by(&mut g, 0, from, 0, &[perm(golem)]));
    assert!(buried(&g, golem));
}

/// Spellweaver Volute's copy is cast by its controller, who names the target and then the card the Aura moves to.
#[test]
fn spellweaver_volute_casts_as_its_controller() {
    for declined in [false, true] {
        let mut g = table();
        let bolt = bury(&mut g, 1, catalog::lightning_bolt());
        let volute = hand(&mut g, 0, catalog::spellweaver_volute());
        g.perform_action(A::CastSpell { card_id: volute, target: None, additional_targets: vec![], mode: None, x_value: None }).unwrap();
        let next = [catalog::shock(), catalog::cancel()].map(|d| {
            while !g.stack.is_empty() || g.pending_decision.is_some() {
                match g.pending_decision.clone() {
                    Some(p) => g.submit_decision(AutoDecider.decide(&p.decision)).map(|_| ()).unwrap(),
                    None => g.perform_action(A::PassPriority).map(|_| ()).unwrap(),
                }
            }
            bury(&mut g, 0, d)
        });
        let bear = ready(&mut g, 1, catalog::grizzly_bears());
        let sorcery = hand(&mut g, 0, catalog::lava_axe());
        g.perform_action(A::CastSpell { card_id: sorcery, target: Some(Target::Player(1)), additional_targets: vec![], mode: None, x_value: None }).unwrap();
        for _ in 0..30 {
            let Some(p) = g.pending_decision.clone() else {
                if g.stack.is_empty() { break; }
                g.perform_action(A::PassPriority).unwrap();
                continue;
            };
            let answer = match &p.decision {
                Decision::OptionalTrigger { .. } => DecisionAnswer::Bool(!declined),
                Decision::ChooseTarget { .. } => DecisionAnswer::Target(perm(bear)),
                Decision::ChooseCards { .. } => DecisionAnswer::Cards(vec![next[0]]),
                d => AutoDecider.decide(d),
            };
            g.submit_decision(answer).unwrap();
        }
        assert_eq!(g.battlefield_find(bear).is_none(), !declined);
        assert_eq!(g.exile.iter().any(|c| c.id == bolt), !declined);
        let linked = g.battlefield_find(volute).and_then(|c| c.chosen_permanent);
        assert_eq!(linked, Some(if declined { bolt } else { next[0] }));
    }
}
