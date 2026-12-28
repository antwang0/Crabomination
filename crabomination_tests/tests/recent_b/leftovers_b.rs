//! Judge questions about a spell on its way to the stack and there: the face it is cast as, and its X (CR 202.3e, 709.3b, 715.3b).

use super::judge_kit::*;
use crabomination::card::{CardDefinition, CardId, CounterType};
use crabomination::catalog;
use crabomination::effect::{Effect, Selector};
use crabomination::game::types::{GameAction as A, StackItem, Target};
use crabomination::game::{GameState, drain_stack};

fn table() -> GameState {
    let mut g = pod(2);
    flood(&mut g, 0);
    g
}

fn plain(card_id: CardId, target: Option<Target>, x_value: Option<u32>) -> A {
    A::CastSpell { card_id, target, additional_targets: vec![], mode: None, x_value }
}

fn adventure(card_id: CardId, target: Option<Target>) -> A {
    A::CastAdventure { card_id, target, additional_targets: vec![], mode: None, x_value: None }
}

fn does(g: &mut GameState, action: A) -> bool {
    g.priority.player_with_priority = 0;
    flood(g, 0);
    g.perform_action(action).inspect_err(|e| eprintln!("{e:?}")).is_ok()
}

fn triggers(g: &GameState) -> usize {
    g.stack.iter().filter(|s| matches!(s, StackItem::Trigger { .. })).count()
}

fn face() -> Option<Target> {
    Some(Target::Player(1))
}

/// CR 715.3b — an Adventure cast is an instant or a sorcery to what allows one noncreature, or nonartifact, spell a turn.
#[test]
fn one_noncreature_spell_a_turn_counts_an_adventure() {
    for lock in [catalog::deafening_silence, catalog::ethersworn_canonist] {
        let mut g = table();
        ready(&mut g, 1, lock());
        let [a, b, c] = [0; 3].map(|_| hand(&mut g, 0, catalog::bonecrusher_giant()));
        assert!(does(&mut g, adventure(a, face())));
        drain_stack(&mut g);
        assert!(!does(&mut g, adventure(b, face())), "{}", lock().name);
        // Its creature is a spell the Canonist counts and the Silence doesn't.
        assert_eq!(does(&mut g, plain(c, None, None)), lock().name == "Deafening Silence");
    }
}

/// "Whenever you cast a spell with mana value 5 or greater": X counts, and so does the half, never the whole card.
#[test]
fn a_cast_trigger_by_mana_value_reads_the_spell() {
    let mut g = table();
    ready(&mut g, 0, catalog::up_the_beanstalk());
    for (x, heard) in [(3, 0), (4, 1)] {
        let mut g = g.clone();
        let id = hand(&mut g, 0, catalog::blaze());
        assert!(does(&mut g, plain(id, face(), Some(x))));
        assert_eq!(triggers(&g), heard, "Blaze for {x}");
    }
    // Commit is four, Memory six, the card ten.
    let mut h = g.clone();
    let bear = ready(&mut h, 1, catalog::grizzly_bears());
    let id = hand(&mut h, 0, catalog::commit_memory());
    assert!(does(&mut h, plain(id, Some(Target::Permanent(bear)), None)));
    assert_eq!(triggers(&h), 0, "Commit");
    let id = bury(&mut g, 0, catalog::commit_memory());
    let memory = A::CastAftermath { card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None };
    assert!(does(&mut g, memory));
    assert_eq!(triggers(&g), 1, "Memory");
}

/// Imoti: a Hydroid Krasis for 4 is a six and cascades, one for 3 doesn't.
#[test]
fn imoti_gives_cascade_by_the_x_chosen() {
    for (x, cascades) in [(3, 0), (4, 1)] {
        let mut g = table();
        ready(&mut g, 0, catalog::imoti_celebrant_of_bounty());
        let id = hand(&mut g, 0, catalog::hydroid_krasis());
        assert!(does(&mut g, plain(id, None, Some(x))));
        // The Krasis has a cast trigger of its own.
        assert_eq!(triggers(&g), 1 + cascades, "X = {x}");
    }
}

/// CR 115.4 / 202.3e — "target spell with mana value N or less" on an X spell and an Adventure.
#[test]
fn a_counterspell_by_mana_value_reads_the_spell() {
    let aims = |spell: &dyn Fn(CardId) -> A, theirs: CardDefinition, counter: CardDefinition| {
        let mut g = table();
        let id = hand(&mut g, 0, theirs);
        assert!(does(&mut g, spell(id)));
        may_cast(&g, 1, counter, &[Target::Permanent(id)])
    };
    let stomp = |id| adventure(id, face());
    let giant = |id| plain(id, None, None);
    assert!(aims(&stomp, catalog::bonecrusher_giant(), catalog::spell_snare()));
    assert!(!aims(&giant, catalog::bonecrusher_giant(), catalog::spell_snare()));
    for (x, reached) in [(2, false), (3, true)] {
        let blaze = move |id| plain(id, face(), Some(x));
        assert_eq!(aims(&blaze, catalog::blaze(), catalog::disdainful_stroke()), reached, "X = {x}");
        assert_eq!(aims(&blaze, catalog::blaze(), catalog::spell_snare()), false);
    }
}

/// Chalice of the Void on 2 counters Stomp, not its Giant; on 0, a face-down creature (ruling 2021-03-19).
#[test]
fn a_chalice_reads_the_spell() {
    let on = |n: u32| {
        let mut g = table();
        let id = ready(&mut g, 1, catalog::chalice_of_the_void());
        put(&mut g, id, CounterType::Charge, n);
        g
    };
    let mut g = on(2);
    let id = hand(&mut g, 0, catalog::bonecrusher_giant());
    assert!(does(&mut g, adventure(id, face())));
    assert_eq!(triggers(&g), 1);
    let mut g = on(2);
    let id = hand(&mut g, 0, catalog::bonecrusher_giant());
    assert!(does(&mut g, plain(id, None, None)));
    assert_eq!(triggers(&g), 0);
    let mut g = on(0);
    let id = hand(&mut g, 0, catalog::exalted_angel());
    assert!(does(&mut g, A::CastFaceDown { card_id: id }));
    assert_eq!(triggers(&g), 1);
}

/// CR 601.2f — a discount comes off what X adds: Blaze for 3 under a Goblin Electromancer is {3}.
#[test]
fn a_discount_comes_off_x() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::goblin_electromancer());
    let id = hand(&mut g, 0, catalog::blaze());
    let may = |mana: u32| {
        let mut g = g.clone();
        g.players[0].mana_pool.add(crabomination::mana::Color::Red, 1);
        g.players[0].mana_pool.add_colorless(mana - 1);
        g.perform_action(plain(id, face(), Some(3))).is_ok()
    };
    assert!(may(3) && !may(2));
}

/// Kozilek, the Great Distortion: discard a card with the spell's mana value — a split card's is both halves' (CR 709.4b), and
/// an X in a hand is 0.
#[test]
fn kozilek_matches_the_spell_with_the_card() {
    let mut g = table();
    ready(&mut g, 0, catalog::kozilek_the_great_distortion());
    g.active_player_idx = 1;
    let theirs = announce_x(&mut g, 1, catalog::blaze(), &[Target::Player(0)], Some(3));
    let at = |g: &GameState, card: CardDefinition| {
        let mut g = g.clone();
        g.players[0].hand.clear();
        hand(&mut g, 0, card);
        let kozilek = of_name(&g, "Kozilek, the Great Distortion")[0];
        activate_by(&mut g, 0, kozilek, 0, &[Target::Permanent(theirs)])
    };
    assert!(at(&g, catalog::fire_ice()), "2 + 2");
    assert!(!at(&g, catalog::blaze()), "1");
    assert!(!at(&g, catalog::grizzly_bears()), "2");
}

/// Tempt with Mayhem: each opponent's copy goes on the stack first, so its caster's resolve first (ruling 2024-06-07).
#[test]
fn tempt_with_mayhem_puts_its_casters_copies_on_top() {
    let mut g = pod(3);
    let bolt = announce(&mut g, 0, catalog::lightning_bolt(), &[Target::Player(1)]);
    let tempt = announce(&mut g, 0, catalog::tempt_with_mayhem(), &[Target::Permanent(bolt)]);
    script(&mut g, [crabomination::decision::DecisionAnswer::Bool(true), crabomination::decision::DecisionAnswer::Bool(true)]);
    while g.stack.iter().any(|s| matches!(s, StackItem::Spell { card, .. } if card.id == tempt)) {
        g.perform_action(A::PassPriority).unwrap();
    }
    let casters: Vec<usize> = g.stack.iter().filter_map(|s| match s { StackItem::Spell { caster, .. } => Some(*caster), _ => None }).collect();
    assert_eq!(casters, [0, 1, 2, 0, 0, 0]);
}

/// Virtus's Maneuver: the foes' creatures are sacrificed at the same time, so each foe's Blood Artist sees both (ruling 2018-06-08).
#[test]
fn foes_sacrifice_together() {
    let mut g = pod(3);
    for seat in [1, 2] {
        ready(&mut g, seat, catalog::blood_artist());
    }
    let id = announce(&mut g, 0, catalog::virtuss_maneuver(), &[]);
    while g.stack.iter().any(|s| matches!(s, StackItem::Spell { card, .. } if card.id == id)) {
        g.perform_action(A::PassPriority).unwrap();
    }
    assert!(g.battlefield.is_empty());
    assert_eq!(triggers(&g), 4, "each Artist sees the other and itself");
}

/// CR 715.3b — a permission to cast creature spells, or sorceries, as though they had flash reads the half: Yeva lets the Beast in
/// and not Heart's Desire, Hypersonic Dragon the other way round.
#[test]
fn a_flash_permission_reads_the_half() {
    for (def, creature) in [(catalog::yeva_natures_herald(), true), (catalog::hypersonic_dragon(), false)] {
        let name = def.name;
        let mut g = table();
        g.active_player_idx = 1;
        ready(&mut g, 0, def);
        let id = hand(&mut g, 0, catalog::lovestruck_beast());
        assert_eq!(does(&mut g.clone(), plain(id, None, None)), creature, "{name}: the Beast");
        assert_eq!(does(&mut g, adventure(id, None)), !creature, "{name}: Heart's Desire");
    }
}

/// CR 715.3d — an Adventure is exiled as it resolves; countered, or a copy, it isn't. Its creature is cast from there.
#[test]
fn only_an_adventure_that_resolves_is_exiled() {
    let resolved = |then: &dyn Fn(&mut GameState, CardId)| {
        let mut g = table();
        let id = hand(&mut g, 0, catalog::bonecrusher_giant());
        assert!(does(&mut g, adventure(id, face())));
        then(&mut g, id);
        drain_stack(&mut g);
        (g, id)
    };
    let (mut g, id) = resolved(&|_, _| {});
    assert!(g.exile.iter().any(|c| c.id == id));
    assert!(does(&mut g, A::CastAdventureCreature { card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None }));
    let (g, id) = resolved(&|g, id| {
        announce(g, 1, catalog::counterspell(), &[Target::Permanent(id)]);
    });
    assert!(g.players[0].graveyard.iter().any(|c| c.id == id), "countered");
    let (g, id) = resolved(&|g, id| {
        announce(g, 1, catalog::reverberate(), &[Target::Permanent(id)]);
    });
    assert_eq!(g.exile.iter().filter(|c| c.definition.name == "Bonecrusher Giant").map(|c| c.id).collect::<Vec<_>>(), [id], "the copy is no card");
}

/// CR 715.3b — "whenever you cast an instant or sorcery spell" hears Stomp, "a creature spell" doesn't; and the reverse.
#[test]
fn a_cast_trigger_reads_the_half() {
    let mut g = table();
    ready(&mut g, 0, catalog::young_pyromancer());
    ready(&mut g, 0, catalog::beast_whisperer());
    let id = hand(&mut g, 0, catalog::bonecrusher_giant());
    let mut stomp = g.clone();
    assert!(does(&mut stomp, adventure(id, face())));
    let hears = |g: &GameState| -> Vec<&str> {
        g.stack.iter().filter_map(|s| match s { StackItem::Trigger { source, .. } => Some(name(g, *source)), _ => None }).collect()
    };
    assert_eq!(hears(&stomp), ["Young Pyromancer"]);
    assert!(does(&mut g, plain(id, None, None)));
    assert_eq!(hears(&g), ["Beast Whisperer"]);
}

/// CR 601.3b — "you may cast spells as though they had flash" is for every way there is to cast one: evoked, face down, foretold,
/// a sorcery half, a disturbed back, from exile. Teferi's "sorcery spells" lets in sorceries alone.
#[test]
fn flash_for_every_spell_is_for_every_way_to_cast_it() {
    use crabomination::card::CardDefinition;
    type Way = (&'static str, fn() -> CardDefinition, bool, bool, fn(CardId) -> A);
    let ways: [Way; 7] = [
        ("cast", catalog::grizzly_bears, false, false, |c| plain(c, None, None)),
        ("a sorcery", catalog::divination, false, true, |c| plain(c, None, None)),
        ("evoked", catalog::mulldrifter, false, false, |c| A::CastSpellAlternative { card_id: c, pitch_card: None, target: None, additional_targets: vec![], mode: None, x_value: None }),
        ("face down", catalog::exalted_angel, false, false, |c| A::CastFaceDown { card_id: c }),
        ("an Adventure", catalog::lovestruck_beast, false, true, |c| adventure(c, None)),
        ("the right half", catalog::dusk_dawn, true, true, |c| A::CastAftermath { card_id: c, target: None, additional_targets: vec![], mode: None, x_value: None }),
        ("disturbed", catalog::baithook_angler, true, false, |c| A::CastDisturb { card_id: c, target: None, additional_targets: vec![] }),
    ];
    for (way, def, buried, sorcery, action) in ways {
        for (grant, may) in [(None, false), (Some(catalog::leyline_of_anticipation()), true)] {
            let mut g = table();
            g.active_player_idx = 1;
            let granted = grant.is_some();
            if let Some(grant) = grant {
                ready(&mut g, 0, grant);
            }
            let id = if buried { bury(&mut g, 0, def()) } else { hand(&mut g, 0, def()) };
            assert_eq!(does(&mut g, action(id)), may, "{way}, Leyline: {granted}");
        }
        let mut g = table();
        g.active_player_idx = 1;
        g.players[0].sorceries_as_flash = true;
        let id = if buried { bury(&mut g, 0, def()) } else { hand(&mut g, 0, def()) };
        assert_eq!(does(&mut g, action(id)), sorcery, "{way}, Teferi");
    }
}

/// "The next spell you cast this turn ..." is spent by the next one cast, however it is: an evoked one, a flashed-back one, an Adventure.
#[test]
fn the_next_spell_is_the_next_one_however_it_is_cast() {
    let evoked = |g: &mut GameState| {
        let card_id = hand(g, 0, catalog::mulldrifter());
        does(g, A::CastSpellAlternative { card_id, pitch_card: None, target: None, additional_targets: vec![], mode: None, x_value: None })
    };
    let flashed_back = |g: &mut GameState| {
        let card_id = bury(g, 0, catalog::think_twice());
        does(g, A::CastFlashback { card_id, target: None, additional_targets: vec![], mode: None, x_value: None })
    };
    let halved = |g: &mut GameState| {
        let id = hand(g, 0, catalog::bonecrusher_giant());
        does(g, adventure(id, face()))
    };
    let ways: [(&str, &dyn Fn(&mut GameState) -> bool); 3] = [("evoked", &evoked), ("flashed back", &flashed_back), ("an Adventure", &halved)];
    for (way, cast) in ways {
        let mut g = table();
        g.players[0].next_spell_flash_this_turn = true;
        g.players[0].next_spell_convoke_this_turn = true;
        g.players[0].next_spell_improvise_this_turn = true;
        assert!(cast(&mut g), "{way}");
        let pl = &g.players[0];
        assert!(!pl.next_spell_flash_this_turn && !pl.next_spell_convoke_this_turn && !pl.next_spell_improvise_this_turn, "{way}");
    }
    // Quicken's is for a sorcery: an instant half leaves it.
    let mut g = table();
    g.active_player_idx = 1;
    cast(&mut g, catalog::quicken(), &[]);
    assert!(halved(&mut g));
    drain_stack(&mut g);
    let beast = hand(&mut g, 0, catalog::lovestruck_beast());
    assert!(does(&mut g, adventure(beast, None)), "Heart's Desire");
    drain_stack(&mut g);
    let id = hand(&mut g, 0, catalog::divination());
    assert!(!does(&mut g, plain(id, None, None)), "spent");
}

/// CR 601.3, 205.4e — "cast this spell only during combat" and a legendary sorcery's legend bind a cast from the graveyard too.
#[test]
fn a_cast_window_binds_a_flashback() {
    use crabomination::game::types::TurnStep;
    let aimed = |g: &mut GameState, card_id, target| does(g, A::CastFlashback { card_id, target, additional_targets: vec![], mode: None, x_value: None });
    let back = |g: &mut GameState, card_id| aimed(g, card_id, None);
    let mut g = table();
    ready(&mut g, 0, catalog::lier_disciple_of_the_drowned());
    let aggression = bury(&mut g, 0, catalog::relentless_assault());
    assert!(back(&mut g.clone(), aggression), "Lier's flashback");
    // Lier is a legend; without one Urza's Ruinous Blast can't be cast.
    let blast = bury(&mut g, 0, catalog::urzas_ruinous_blast());
    assert!(back(&mut g.clone(), blast));
    let mut h = table();
    ready(&mut h, 0, catalog::snapcaster_mage());
    let blast = bury(&mut h, 0, catalog::urzas_ruinous_blast());
    let grant = Effect::GrantFlashbackThisTurn { what: Selector::ExactObjects(vec![blast]) };
    resolve(&mut h, &grant, CardId(0), 0);
    assert!(!back(&mut h, blast), "no legend");
    let mut g = table();
    let dance = bury(&mut g, 0, catalog::cauldron_dance());
    let bear = Some(Target::Permanent(bury(&mut g, 0, catalog::grizzly_bears())));
    hand(&mut g, 0, catalog::grizzly_bears());
    resolve(&mut g, &Effect::GrantFlashbackThisTurn { what: Selector::ExactObjects(vec![dance]) }, CardId(0), 0);
    assert!(!aimed(&mut g.clone(), dance, bear.clone()), "main phase");
    g.step = TurnStep::BeginCombat;
    assert!(aimed(&mut g, dance, bear), "combat");
}
