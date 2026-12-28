//! Judge questions about a spell on its way to the stack and there: the face it is cast as, and its X (CR 202.3e, 709.3b, 715.3b).

use super::judge_kit::*;
use crabomination::card::{CardDefinition, CardId, CounterType};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::effect::{Effect, PlayerRef, Selector};
use crabomination::game::types::{GameAction as A, StackItem, Target, TurnStep};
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
    script(&mut g, [DecisionAnswer::Bool(true), DecisionAnswer::Bool(true)]);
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

/// CR 305.1, 101.2 — what bars a land, or bills for it, does so from the graveyard too: City in a Bottle, Cornered Market, and a
/// land with a mana cost.
#[test]
fn a_land_from_the_graveyard_is_barred_and_billed_as_from_the_hand() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::crucible_of_worlds());
    let plays = |g: &GameState, def: crabomination::card::CardDefinition, buried: bool, mana: bool| {
        let mut g = g.clone();
        if mana {
            flood(&mut g, 0);
        }
        let id = if buried { bury(&mut g, 0, def) } else { hand(&mut g, 0, def) };
        g.perform_action(if buried { A::PlayLandFromGraveyard(id) } else { A::PlayLand(id) }).is_ok()
    };
    for buried in [false, true] {
        assert!(plays(&g, catalog::library_of_alexandria(), buried, false));
        let mut h = g.clone();
        ready(&mut h, 1, catalog::city_in_a_bottle());
        assert!(!plays(&h, catalog::library_of_alexandria(), buried, false), "City in a Bottle, {buried}");
        let mut h = g.clone();
        ready(&mut h, 1, catalog::cornered_market());
        ready(&mut h, 1, catalog::mutavault());
        assert!(!plays(&h, catalog::mutavault(), buried, false), "Cornered Market, {buried}");
        assert!(plays(&g, catalog::glade_of_the_pump_spells(), buried, true));
        assert!(!plays(&g, catalog::glade_of_the_pump_spells(), buried, false), "its cost, {buried}");
    }
}

/// CR 614.12 — Gather Specimens takes a Dryad Arbor as it is played: a creature that would enter under an opponent's control.
#[test]
fn gather_specimens_takes_a_land_creature() {
    let mut g = pod(2);
    g.active_player_idx = 1;
    announce(&mut g, 0, catalog::gather_specimens(), &[]);
    drain_stack(&mut g);
    g.priority.player_with_priority = 1;
    let arbor = hand(&mut g, 1, catalog::dryad_arbor());
    g.perform_action(A::PlayLand(arbor)).unwrap();
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(arbor).unwrap().controller, 0);
    assert_eq!(g.players[1].lands_played_this_turn, 1);
}

/// CR 701.7 — destroyed by an opponent's spell, whichever verb it destroys with: Karmic Justice and Cobra Trap hear Seeds of Innocence.
#[test]
fn a_sweep_that_pays_its_victims_still_destroys_them() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::karmic_justice());
    ready(&mut g, 0, catalog::sol_ring());
    ready(&mut g, 1, catalog::sol_ring());
    let theirs = ready(&mut g, 1, catalog::grizzly_bears());
    g.active_player_idx = 1;
    answering(&mut g, 0, &[DecisionAnswer::Target(Target::Permanent(theirs)), DecisionAnswer::Bool(true)], |g| {
        cast_by(g, 1, catalog::seeds_of_innocence(), &[]);
        drain_stack(g);
    });
    assert!(g.players[0].noncreature_destroyed_by_opponent_this_turn);
    assert!(!g.players[1].noncreature_destroyed_by_opponent_this_turn, "its own controller's");
    assert!(g.battlefield_find(theirs).is_none(), "Karmic Justice's answer");
}

/// CR 701.34 — a proliferated counter was put on Wakka too.
#[test]
fn wakka_counts_a_proliferated_counter() {
    let mut g = pod(2);
    let wakka = ready(&mut g, 0, catalog::wakka_devoted_guardian());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    g.battlefield_find_mut(wakka).unwrap().add_counters(CounterType::PlusOnePlusOne, 1);
    let end = |g: &mut GameState| {
        g.step = TurnStep::End;
        g.fire_step_triggers(TurnStep::End);
        drain_stack(g);
        g.battlefield_find(bear).unwrap().counter_count(CounterType::PlusOnePlusOne)
    };
    assert_eq!(end(&mut g.clone()), 0);
    resolve(&mut g, &Effect::Proliferate, wakka, 0);
    assert_eq!(end(&mut g), 1);
}

/// Churning Reservoir — "a permanent with an oil counter on it was put into a graveyard this turn", anyone's; a bounce isn't one.
#[test]
fn churning_reservoir_counts_anyones_oiled_permanent() {
    let mut g = pod(2);
    let reservoir = ready(&mut g, 0, catalog::churning_reservoir());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    put(&mut g, bear, CounterType::Oil, 1);
    let mints = |g: &mut GameState| {
        flood(g, 0);
        activate_by(g, 0, reservoir, 0, &[])
    };
    let mut h = g.clone();
    let home = Effect::Move { what: Selector::ExactObjects(vec![bear]), to: crabomination::effect::ZoneDest::Hand(PlayerRef::OwnerOf(Selector::ExactObjects(vec![bear]).into())) };
    resolve(&mut h, &home, reservoir, 0);
    assert!(!mints(&mut h), "bounced");
    destroy(&mut g, bear);
    assert!(mints(&mut g));
}

/// CR 700.13 — a triggered ability that targets an opponent's permanent is a crime, and so is an activated one whose second
/// target is; one aimed at your own side is not, nor at a card an opponent owns outside a graveyard.
#[test]
fn a_crime_by_a_trigger_or_a_second_target() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::gisa_the_hellraiser());
    let mine = ready(&mut g, 0, catalog::grizzly_bears());
    let theirs = ready(&mut g, 1, catalog::grizzly_bears());
    let zombies = |g: &GameState| of_name(g, "Zombie Rogue").len();
    let mut h = g.clone();
    enters(&mut h, 0, catalog::ravenous_chupacabra());
    assert_eq!(zombies(&h), 2, "the trigger");
    let tracker = ready(&mut g, 0, catalog::ulvenwald_tracker());
    let other = ready(&mut g, 0, catalog::grizzly_bears());
    let fight = |foe: CardId| {
        let mut g = g.clone();
        assert!(activate_by(&mut g, 0, tracker, 0, &[Target::Permanent(mine), Target::Permanent(foe)]));
        drain_stack(&mut g);
        zombies(&g)
    };
    assert_eq!(fight(theirs), 2, "the second target");
    let mut h = g.clone();
    let teferi = walker(&mut h, 0, catalog::teferi_hero_of_dominaria(), 4);
    assert!(loyalty(&mut h, teferi, 1, Some(Target::Permanent(theirs))));
    drain_stack(&mut h);
    assert_eq!(zombies(&h), 2, "a loyalty ability");
    assert_eq!(fight(other), 0);
}

/// Terror of the Peaks — "cost an additional 3 life to cast", whatever way the spell is cast, and only from a life total that has it.
#[test]
fn terror_of_the_peaks_bills_every_way_to_cast() {
    for (life, paid) in [(20, true), (2, false)] {
        let mut g = table();
        g.players[0].life = life;
        let terror = Some(Target::Permanent(ready(&mut g, 1, catalog::terror_of_the_peaks())));
        let giant = hand(&mut g, 0, catalog::bonecrusher_giant());
        let bolt = bury(&mut g, 0, catalog::firebolt());
        let zap = hand(&mut g, 0, catalog::shock());
        for (way, action) in [
            ("hand", plain(zap, terror.clone(), None)),
            ("Adventure", adventure(giant, terror.clone())),
            (
                "flashback",
                A::CastFlashback { card_id: bolt, target: terror.clone(), additional_targets: vec![], mode: None, x_value: None },
            ),
        ] {
            let mut g = g.clone();
            assert_eq!(does(&mut g, action), paid, "{way}");
            assert_eq!(g.players[0].life, if paid { life - 3 } else { life }, "{way}");
        }
    }
}

/// CR 601.2f — a discount for what a spell targets reads every target: a fight's second creature, each creature Battlefield
/// Thaumaturge counts, and This Town's {3} once.
#[test]
fn a_target_discount_reads_every_target() {
    use crabomination::game::actions::cost_reduction_for_spell;
    let mut g = table();
    let bear = Target::Permanent(ready(&mut g, 0, catalog::grizzly_bears()));
    let ouphe = Target::Permanent(ready(&mut g, 1, catalog::spellwild_ouphe()));
    let foe = Target::Permanent(ready(&mut g, 1, catalog::grizzly_bears()));
    let less = |g: &mut GameState, def: CardDefinition, aims: &[&Target]| {
        let id = hand(g, 0, def);
        let card = g.players[0].hand.iter().find(|c| c.id == id).unwrap().clone();
        let more: Vec<Target> = aims[1..].iter().map(|t| (*t).clone()).collect();
        cost_reduction_for_spell(g, 0, &card, (Some(aims[0]), &more))
    };
    assert_eq!(less(&mut g, catalog::prey_upon(), &[&bear, &ouphe]), 2);
    assert_eq!(less(&mut g, catalog::prey_upon(), &[&bear, &foe]), 0);
    assert_eq!(less(&mut g, catalog::this_town_aint_big_enough(), &[&foe, &bear]), 3);
    ready(&mut g, 0, catalog::battlefield_thaumaturge());
    assert_eq!(less(&mut g, catalog::prey_upon(), &[&bear, &foe]), 2);
}

/// CR 601.2f — strive bills a spell cast from the graveyard for its further targets as well.
#[test]
fn strive_is_paid_with_flashback() {
    let mut g = table();
    g.players[0].mana_pool = Default::default();
    let fleet = bury(&mut g, 0, catalog::launch_the_fleet());
    let [a, b] = [0; 2].map(|_| ready(&mut g, 0, catalog::grizzly_bears()));
    resolve(&mut g, &Effect::GrantFlashbackThisTurn { what: Selector::ExactObjects(vec![fleet]) }, CardId(0), 0);
    let two = |g: &GameState, extra: u32| {
        let mut g = g.clone();
        g.priority.player_with_priority = 0;
        g.players[0].mana_pool.add(crabomination::mana::Color::White, 1);
        g.players[0].mana_pool.add_colorless(extra);
        g.perform_action(A::CastFlashback {
            card_id: fleet,
            target: Some(Target::Permanent(a)),
            additional_targets: vec![Target::Permanent(b)],
            mode: None,
            x_value: None,
        })
        .is_ok()
    };
    assert!(!two(&g, 0));
    assert!(two(&g, 1));
}

/// CR 106.6 — what mana says of the spell it is spent on, it says however the spell is cast: Delighted Halfling's on an escape and
/// a foretold card, Path of Ancestry's scry on an escaped commander's kin.
#[test]
fn mana_riders_follow_the_spell_out_of_any_zone() {
    use crabomination::mana::{Color, SpendRestriction};
    let mut g = table();
    g.players[0].mana_pool = Default::default();
    let kroxa = bury(&mut g, 0, catalog::kroxa());
    let fuel: Vec<CardId> = (0..5).map(|_| bury(&mut g, 0, catalog::shock())).collect();
    for c in [Color::Black, Color::Black, Color::Red] {
        g.players[0].mana_pool.add(c, 1);
    }
    let escape = |g: &GameState, rider: SpendRestriction| {
        let mut g = g.clone();
        g.players[0].mana_pool.add_restricted(Color::Red, 1, rider);
        g.priority.player_with_priority = 0;
        g.perform_action(A::CastEscape {
            card_id: kroxa,
            exile_cards: fuel.clone(),
            target: None,
            additional_targets: vec![],
            mode: None,
            x_value: None,
        })
        .unwrap();
        g
    };
    let locked = |g: &GameState| g.stack.iter().any(|s| matches!(s, StackItem::Spell { uncounterable: true, .. }));
    assert!(locked(&escape(&g, SpendRestriction::LegendarySpellUncounterable)));
    let quick = escape(&g, SpendRestriction::CreatureHaste);
    assert!(!locked(&quick) && quick.players[0].pending_creature_etb_keywords.len() == 1, "Generator Servant");
}

/// "If you controlled a Dragon as you cast this spell" is asked of a flashback as well (Draconic Roar).
#[test]
fn as_you_cast_is_asked_of_a_flashback() {
    let mut g = table();
    let roar = bury(&mut g, 0, catalog::draconic_roar());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    resolve(&mut g, &Effect::GrantFlashbackThisTurn { what: Selector::ExactObjects(vec![roar]) }, CardId(0), 0);
    let burnt = |g: &GameState, dragon: bool| {
        let mut g = g.clone();
        if dragon {
            ready(&mut g, 0, catalog::shivan_dragon());
        }
        let target = Some(Target::Permanent(bear));
        assert!(does(&mut g, A::CastFlashback { card_id: roar, target, additional_targets: vec![], mode: None, x_value: None }));
        drain_stack(&mut g);
        20 - g.players[1].life
    };
    assert_eq!((burnt(&g, false), burnt(&g, true)), (0, 3));
}

/// CR 702.34a, 118.9 — a flashback may be kicked, and delved for: its cost stands for the mana cost, and the rest is paid beside it.
#[test]
fn a_flashback_is_kicked_and_delved() {
    let mut g = table();
    let bolt = bury(&mut g, 0, catalog::burst_lightning());
    let cruise = bury(&mut g, 0, catalog::treasure_cruise());
    let fuel: Vec<CardId> = (0..5).map(|_| bury(&mut g, 0, catalog::shock())).collect();
    for _ in 0..3 {
        g.add_card_to_library(0, catalog::island());
    }
    let kicked = A::CastSpellKicked { card_id: bolt, target: face(), additional_targets: vec![], mode: None, x_value: None };
    let delved = A::CastSpellDelve { card_id: cruise, target: None, additional_targets: vec![], mode: None, x_value: None, delve_cards: fuel };
    assert!(!does(&mut g, kicked.clone()), "no flashback");
    resolve(&mut g, &Effect::GrantFlashbackThisTurn { what: Selector::ExactObjects(vec![bolt, cruise]) }, CardId(0), 0);
    g.players[0].mana_pool = Default::default();
    let total = g.players[0].mana_pool.total();
    assert_eq!(total, 0);
    for (action, mana, spell) in [(kicked, 5, bolt), (delved, 3, cruise)] {
        for (short, ok) in [(1, false), (0, true)] {
            let mut g = g.clone();
            g.priority.player_with_priority = 0;
            let color = if spell == bolt { crabomination::mana::Color::Red } else { crabomination::mana::Color::Blue };
            g.players[0].mana_pool.add(color, mana - short);
            assert_eq!(g.perform_action(action.clone()).is_ok(), ok, "{mana} mana, {short} short");
            drain_stack(&mut g);
            assert_eq!(g.exile.iter().any(|c| c.id == spell), ok, "exiled as it leaves the stack");
            if ok && spell == bolt {
                assert_eq!(g.players[1].life, 16);
            }
        }
    }
}

/// CR 700.2a, 601.2b — modes chosen as a spell is cast are chosen, and paid for, out of the graveyard and exile too: Cryptic
/// Command by flashback does two things, a plotted Spree costs what its modes do.
#[test]
fn modes_are_named_by_a_flashback_and_a_plotted_card() {
    let mut g = table();
    let command = bury(&mut g, 0, catalog::cryptic_command());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    g.add_card_to_library(0, catalog::island());
    resolve(&mut g, &Effect::GrantFlashbackThisTurn { what: Selector::ExactObjects(vec![command]) }, CardId(0), 0);
    let flash = |mode| A::CastFlashback { card_id: command, target: None, additional_targets: vec![], mode, x_value: None };
    for action in [
        flash(None),
        A::CastSpellSpree { card_id: command, spree_modes: vec![1, 3], target: Some(Target::Permanent(bear)), additional_targets: vec![], x_value: None },
    ] {
        let mut g = g.clone();
        assert!(does(&mut g, action));
        let two = |s: &StackItem| matches!(s, StackItem::Spell { card, .. } if card.spree_modes.len() == 2);
        assert!(g.stack.iter().any(two));
        drain_stack(&mut g);
        assert!(g.exile.iter().any(|c| c.id == command));
    }
    let mut g = pod(2);
    let avarice = g.add_card_to_exile(0, catalog::insatiable_avarice());
    g.plotted_cards.insert(avarice);
    for _ in 0..3 {
        g.add_card_to_library(0, catalog::island());
    }
    let you = Some(Target::Player(0));
    let modes = |spree_modes| A::CastSpellSpree { card_id: avarice, spree_modes, target: you.clone(), additional_targets: vec![], x_value: None };
    let free = A::CastPlotted { card_id: avarice, target: you.clone(), additional_targets: vec![], mode: None, x_value: None };
    for (action, mana, ok) in [(free.clone(), 0, false), (modes(vec![1]), 1, false), (modes(vec![1]), 2, true), (free, 2, true)] {
        let mut g = g.clone();
        g.priority.player_with_priority = 0;
        g.players[0].mana_pool.add(crabomination::mana::Color::Black, mana);
        assert_eq!(g.perform_action(action).is_ok(), ok, "{mana} mana");
        drain_stack(&mut g);
        assert_eq!(g.players[0].graveyard.iter().any(|c| c.id == avarice), ok);
        assert_eq!(g.exile.iter().any(|c| c.id == avarice), !ok);
    }
}

/// ... and by an escape and a card a spell lets you cast from exile (Underworld Breach, Light Up the Stage).
#[test]
fn modes_are_named_by_an_escape_and_a_lent_card() {
    let mut g = table();
    ready(&mut g, 0, catalog::underworld_breach());
    g.add_card_to_library(0, catalog::island());
    ready(&mut g, 1, catalog::grizzly_bears());
    let two = |g: &GameState| g.stack.iter().any(|s| matches!(s, StackItem::Spell { card, .. } if card.spree_modes.len() == 2));
    let mut h = g.clone();
    let command = bury(&mut h, 0, catalog::cryptic_command());
    let fuel: Vec<CardId> = (0..4).map(|_| bury(&mut h, 0, catalog::shock())).collect();
    let exile_cards = fuel[1..].to_vec();
    let escape = A::CastEscape { card_id: command, exile_cards, target: None, additional_targets: vec![], mode: None, x_value: None };
    assert!(does(&mut h, escape) && two(&h));
    let left: Vec<CardId> = h.players[0].graveyard.iter().map(|c| c.id).collect();
    assert_eq!(left, [fuel[0]]);
    for def in [catalog::light_up_the_stage(), catalog::yawgmoths_will()] {
        let mut h = g.clone();
        let command = if def.name == "Yawgmoth's Will" {
            bury(&mut h, 0, catalog::cryptic_command())
        } else {
            h.players[0].library = Default::default();
            h.add_card_to_library(0, catalog::cryptic_command())
        };
        cast_by(&mut h, 0, def, &[]);
        let lent = A::CastFromZoneWithoutPaying { card_id: command, target: None, additional_targets: vec![], mode: None, x_value: None };
        assert!(does(&mut h, lent) && two(&h));
    }
}

/// CR 601.2c — a spell cast from the graveyard names as many targets as it asks for: both of Prey Upon's, X of Curse of the Swine's.
#[test]
fn a_flashback_names_every_target_it_requires() {
    let mut g = table();
    let [prey, curse] = [catalog::prey_upon(), catalog::curse_of_the_swine()].map(|d| bury(&mut g, 0, d));
    let bear = Target::Permanent(ready(&mut g, 0, catalog::grizzly_bears()));
    let foe = Target::Permanent(ready(&mut g, 1, catalog::grizzly_bears()));
    resolve(&mut g, &Effect::GrantFlashbackThisTurn { what: Selector::ExactObjects(vec![prey, curse]) }, CardId(0), 0);
    let cast = |card_id, more: &[&Target], x_value| {
        let additional_targets = more.iter().map(|t| (*t).clone()).collect();
        let action = A::CastFlashback { card_id, target: Some(bear.clone()), additional_targets, mode: None, x_value };
        does(&mut g.clone(), action)
    };
    assert!(!cast(prey, &[], None) && cast(prey, &[&foe], None));
    assert!(!cast(curse, &[], Some(2)) && cast(curse, &[&foe], Some(2)) && !cast(curse, &[&foe], Some(1)));
}

/// CR 707.10 — a chain spell's copy is a spell copied by the player who paid for it: Archmage Emeritus draws.
#[test]
fn a_chain_copy_is_heard_as_a_copy() {
    let mut g = table();
    flood(&mut g, 1);
    ready(&mut g, 1, catalog::archmage_emeritus());
    for _ in 0..2 {
        g.add_card_to_library(1, catalog::island());
    }
    script(&mut g, [DecisionAnswer::Bool(true), DecisionAnswer::Target(Target::Player(0))]);
    announce(&mut g, 0, catalog::chain_lightning(), &[Target::Player(1)]);
    drain_stack(&mut g);
    assert_eq!((g.players[0].life, g.players[1].hand.len()), (17, 1));
}

/// CR 601.2f, 118.9d — the other costs a spell prints are paid whatever way it is cast: Hatred's X life by flashback (and no more
/// than there is), Dargo's sacrifices for his discount by an escape, a waterbend.
#[test]
fn printed_additional_costs_are_paid_out_of_any_zone() {
    use crabomination::mana::Color;
    let mut g = table();
    ready(&mut g, 0, catalog::underworld_breach());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let [hatred, dargo, spirit] =
        [catalog::hatred(), catalog::dargo_the_shipwrecker(), catalog::benevolent_river_spirit()].map(|d| bury(&mut g, 0, d));
    let fuel: Vec<CardId> = (0..3).map(|_| bury(&mut g, 0, catalog::shock())).collect();
    resolve(&mut g, &Effect::GrantFlashbackThisTurn { what: Selector::ExactObjects(vec![hatred]) }, CardId(0), 0);
    let hate = |x| A::CastFlashback { card_id: hatred, target: Some(Target::Permanent(bear)), additional_targets: vec![], mode: None, x_value: Some(x) };
    assert!(!does(&mut g.clone(), hate(21)));
    let mut h = g.clone();
    assert!(does(&mut h, hate(7)));
    drain_stack(&mut h);
    assert_eq!((h.players[0].life, h.computed_permanent(bear).unwrap().power), (13, 9));
    let escape = |g: &GameState, card_id, x_value, color, mana| {
        let mut g = g.clone();
        g.priority.player_with_priority = 0;
        g.players[0].mana_pool = Default::default();
        g.players[0].mana_pool.add(color, mana);
        let cast = A::CastEscape { card_id, exile_cards: fuel.clone(), target: None, additional_targets: vec![], mode: None, x_value };
        g.perform_action(cast).is_ok().then_some(g)
    };
    assert!(escape(&g, dargo, Some(1), Color::Red, 4).is_none());
    assert!(escape(&g, dargo, Some(1), Color::Red, 5).is_some_and(|g| g.battlefield_find(bear).is_none()));
    // {U}{U}, waterbend {5}.
    assert!(escape(&g, spirit, None, Color::Blue, 6).is_none() && escape(&g, spirit, None, Color::Blue, 7).is_some());
}

/// CR 120.1 — damage is dealt to creatures, planeswalkers, battles and players: none to a Vehicle nobody crews, crewed later or not.
#[test]
fn a_noncreature_permanent_is_dealt_no_damage() {
    let mut g = table();
    let copter = ready(&mut g, 1, catalog::smugglers_copter());
    let hit = Effect::DealDamage { to: Selector::ExactObjects(vec![copter]), amount: crabomination::effect::Value::Const(5) };
    resolve(&mut g, &hit, CardId(0), 0);
    let c = g.battlefield_find(copter).unwrap();
    assert!(c.damage == 0 && !c.dealt_damage_this_turn);
}

/// CR 601.2a, 601.2f — a spell flashed back has left the graveyard as its cost is counted (Furygale Flocking), and "or pay {3}{B}"
/// is all of it (Eaten Alive).
#[test]
fn a_flashback_counts_and_pays_as_from_the_hand() {
    use crabomination::mana::Color;
    let mut g = pod(2);
    let [flock, eaten] = [catalog::furygale_flocking(), catalog::eaten_alive()].map(|d| bury(&mut g, 0, d));
    bury(&mut g, 0, catalog::grizzly_bears());
    let foe = Target::Permanent(ready(&mut g, 1, catalog::grizzly_bears()));
    resolve(&mut g, &Effect::GrantFlashbackThisTurn { what: Selector::ExactObjects(vec![flock, eaten]) }, CardId(0), 0);
    // {8}{R}{R} less {1} for the other sorcery; {B} and {3}{B}.
    for (card_id, target, color, mana) in [(flock, None, Color::Red, 9), (eaten, Some(foe), Color::Black, 5)] {
        for (short, ok) in [(1, false), (0, true)] {
            let mut g = g.clone();
            g.priority.player_with_priority = 0;
            g.players[0].mana_pool.add(color, mana - short);
            let cast = A::CastFlashback { card_id, target: target.clone(), additional_targets: vec![], mode: None, x_value: None };
            assert_eq!(g.perform_action(cast).is_ok(), ok, "{mana} less {short}");
        }
    }
}

/// CR 601.2c — a person flashing back a strive spell is asked for the next target, if they can pay for it.
#[test]
fn a_person_strives_from_the_graveyard() {
    let mut g = pod(2);
    let fleet = bury(&mut g, 0, catalog::launch_the_fleet());
    let bears = [0; 2].map(|_| ready(&mut g, 0, catalog::grizzly_bears()));
    resolve(&mut g, &Effect::GrantFlashbackThisTurn { what: Selector::ExactObjects(vec![fleet]) }, CardId(0), 0);
    (g.players[0].wants_ui, g.players[0].manual_mana) = (true, true);
    for (mana, asked) in [(1, false), (2, true)] {
        let mut g = g.clone();
        g.priority.player_with_priority = 0;
        g.players[0].mana_pool.add(crabomination::mana::Color::White, mana);
        let target = Some(Target::Permanent(bears[0]));
        g.perform_action(A::CastFlashback { card_id: fleet, target, additional_targets: vec![], mode: None, x_value: None }).unwrap();
        assert_eq!(g.pending_decision.is_some(), asked, "{mana} mana");
    }
}

/// CR 702.138a (Underworld Breach, 2020-01-24) — a card with an escape of its own may be cast by the one it was given: what is
/// exiled says which, and a person is offered both.
#[test]
fn a_card_with_two_escapes_uses_either() {
    use crabomination::mana::Color;
    let mut g = pod(2);
    ready(&mut g, 0, catalog::underworld_breach());
    let uro = bury(&mut g, 0, catalog::uro());
    let fuel = [0; 5].map(|_| bury(&mut g, 0, catalog::ornithopter()));
    g.priority.player_with_priority = 0;
    let cast = |n: usize| A::CastEscape {
        card_id: uro, exile_cards: fuel[..n].to_vec(), target: None, additional_targets: vec![], mode: None, x_value: None,
    };
    let own = catalog::uro().has_escape().map(|(c, n)| (c.cmc(), n)).unwrap();
    let mana = catalog::uro().cost.cmc();
    assert!(own.0 != mana && own.1 == 5);
    for (n, spent) in [(3, Some(mana)), (5, Some(own.0)), (4, None)] {
        let mut g = g.clone();
        for c in [Color::Blue, Color::Green] { g.players[0].mana_pool.add(c, 4); }
        let done = g.perform_action(cast(n));
        assert_eq!(done.is_ok(), spent.is_some(), "{n} exiled: {done:?}");
        if let Some(spent) = spent { assert_eq!(g.players[0].mana_pool.total(), 8 - spent, "{n} exiled"); }
    }
    (g.players[0].wants_ui, g.players[0].manual_mana) = (true, true);
    for c in [Color::Blue, Color::Green] { g.players[0].mana_pool.add(c, 4); }
    g.perform_action(cast(0)).unwrap();
    assert!(g.pending_decision.is_some(), "asked which it exiles");
}

/// CR 607.2 — what an Underworld Breach's escape exiles is not "exiled with" the spell: Abdel Adrian makes no Soldier for it.
#[test]
fn a_lent_escape_links_nothing() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::underworld_breach());
    let abdel = bury(&mut g, 0, catalog::abdel_adrian_gorions_ward());
    let exile_cards = (0..3).map(|_| bury(&mut g, 0, catalog::ornithopter())).collect();
    for c in [crabomination::mana::Color::White; 5] { g.players[0].mana_pool.add(c, 1); }
    g.priority.player_with_priority = 0;
    g.perform_action(A::CastEscape { card_id: abdel, exile_cards, target: None, additional_targets: vec![], mode: None, x_value: None }).unwrap();
    drain_stack(&mut g);
    assert!(g.battlefield_find(abdel).is_some());
    let exiled = usize::from(!g.battlefield.iter().any(|c| c.definition.name == "Underworld Breach"));
    assert_eq!(g.battlefield.iter().filter(|c| c.is_token).count(), exiled, "one for the Breach, if it went");
}

/// CR 113.2c — a printed flashback and a given one are two, and either pays (Snapcaster Mage on a Faithless Looting). The given
/// one asks for nothing but its mana: Lava Dart's own is a Mountain, and a person says which.
#[test]
fn a_flashback_of_its_own_or_the_one_it_was_given() {
    use crabomination::mana::Color;
    let mut g = pod(2);
    let [looting, dart] = [catalog::faithless_looting(), catalog::lava_dart()].map(|d| bury(&mut g, 0, d));
    let grant = Effect::GrantFlashbackThisTurn { what: Selector::ExactObjects(vec![looting, dart]) };
    resolve(&mut g, &grant, CardId(0), 0);
    g.priority.player_with_priority = 0;
    let flash = |card_id, target| A::CastFlashback { card_id, target, additional_targets: vec![], mode: None, x_value: None };
    for (mana, can) in [(0, false), (1, true)] {
        let mut g = g.clone();
        g.players[0].mana_pool.add(Color::Red, mana);
        assert_eq!(g.perform_action(flash(looting, None)).is_ok(), can, "{mana} mana");
        assert_eq!(g.perform_action(flash(dart, Some(Target::Player(1)))).is_ok(), false, "no Mountain, no more mana");
    }
    // A Mountain or {R}: a person says.
    let mountain = ready(&mut g, 0, catalog::mountain());
    (g.players[0].wants_ui, g.players[0].manual_mana) = (true, true);
    g.players[0].mana_pool.add(Color::Red, 1);
    g.perform_action(flash(dart, Some(Target::Player(1)))).unwrap();
    for paid in [true, false] {
        let mut g = g.clone();
        g.submit_decision(DecisionAnswer::Bool(paid)).unwrap();
        assert_eq!(g.battlefield_find(mountain).is_some(), paid);
        assert_eq!(g.players[0].mana_pool.total(), u32::from(!paid));
    }
}

/// CR 113.2c — so with cycling (Fetid Pools under Tectonic Reformation), miracle (Terminus under Lorehold), unearth, and a
/// scavenge given to a card with a graveyard ability of another kind (Angel of Sanctions).
#[test]
fn a_keyword_had_twice_costs_the_less() {
    use crabomination::mana::Color;
    let mut g = pod(2);
    ready(&mut g, 0, catalog::tectonic_reformation());
    let pools = g.add_card_to_hand(0, catalog::fetid_pools());
    g.priority.player_with_priority = 0;
    g.players[0].mana_pool.add(Color::Red, 1);
    g.perform_action(A::Cycle { card_id: pools, x_value: None }).unwrap();

    let mut g = pod(2);
    let terminus = g.next_id();
    g.players[0].add_to_library_top(terminus, catalog::terminus());
    ready(&mut g, 0, catalog::lorehold_the_historian());
    g.players[0].cards_drawn_this_turn = 0;
    resolve(&mut g, &Effect::Draw { who: Selector::You, amount: crabomination::effect::Value::ONE }, CardId(0), 0);
    drain_stack(&mut g);
    let card = g.players[0].hand.iter().find(|c| c.id == terminus).expect("drawn");
    assert_eq!(card.granted_alt_cast_cost_eot, catalog::terminus().miracle, "its own is the cheaper");

    let mut g = pod(2);
    ready(&mut g, 0, catalog::varolz_the_scar_striped());
    let angel = bury(&mut g, 0, catalog::angel_of_sanctions());
    let card = g.players[0].graveyard.iter().find(|c| c.id == angel).unwrap();
    assert!(g.effective_scavenge_cost(0, card).is_some(), "embalm is not scavenge");
}

/// CR 113.2c — a keyword whose instances each work, given for good to a creature that has it, is a second one
/// (annihilator 1 twice takes two permanents); a flyer given flying has flying.
#[test]
fn a_keyword_given_for_good_is_another_instance() {
    use crabomination::card::Keyword as K;
    let mut g = pod(2);
    let def = CardDefinition { keywords: vec![K::Annihilator(1), K::Flying], ..catalog::grizzly_bears() };
    let bear = ready(&mut g, 0, def);
    for keyword in [K::Annihilator(1), K::Flying] {
        let what = Selector::ExactObjects(vec![bear]);
        resolve(&mut g, &Effect::GrantKeyword { what, keyword, duration: crabomination::effect::Duration::Permanent }, bear, 0);
    }
    let c = g.computed_permanent(bear).unwrap();
    let n = |k: &K| c.keywords().iter().filter(|x| *x == k).count();
    assert_eq!((n(&K::Annihilator(1)), n(&K::Flying)), (2, 1));
}

/// CR 702.29e — two landcyclings are two: Igneous Pouncer finds a Swamp or a Mountain, a person's pick; a bot's is the one it lacks.
#[test]
fn a_card_with_two_landcyclings_uses_either() {
    use crabomination::mana::Color;
    let mut g = pod(2);
    let pouncer = g.add_card_to_hand(0, catalog::igneous_pouncer());
    ready(&mut g, 0, catalog::swamp());
    for d in [catalog::swamp(), catalog::mountain()] { g.add_card_to_library(0, d); }
    g.players[0].mana_pool.add(Color::Red, 2);
    g.priority.player_with_priority = 0;
    let found = |g: &GameState| g.players[0].hand.iter().map(|c| c.definition.name).collect::<Vec<_>>();
    let mut bot = g.clone();
    bot.perform_action(A::Landcycle { card_id: pouncer }).unwrap();
    drain_stack(&mut bot);
    assert_eq!(found(&bot), ["Mountain"]);
    (g.players[0].wants_ui, g.players[0].manual_mana) = (true, true);
    g.perform_action(A::Landcycle { card_id: pouncer }).unwrap();
    g.submit_decision(DecisionAnswer::Amount(0)).unwrap();
    drain_stack(&mut g);
    if g.pending_decision.is_some() {
        let swamp = g.players[0].library.iter().find(|c| c.definition.name == "Swamp").map(|c| c.id);
        g.submit_decision(DecisionAnswer::Search(swamp)).unwrap();
        drain_stack(&mut g);
    }
    assert_eq!(found(&g), ["Swamp"]);
}

/// CR 118.9a — of two alternative costs it was given (Henzie's blitz, Fist of Suns), a spell is cast for the one its caster names;
/// unasked, for one they can pay.
#[test]
fn a_spell_given_two_alternative_costs_takes_either() {
    use crabomination::mana::Color;
    let mut g = pod(2);
    for d in [catalog::henzie_toolbox_torre(), catalog::fist_of_suns()] { ready(&mut g, 0, d); }
    let wurm = g.add_card_to_hand(0, catalog::craw_wurm());
    g.priority.player_with_priority = 0;
    let cast = A::CastSpellAlternative { card_id: wurm, pitch_card: None, target: None, additional_targets: vec![], mode: None, x_value: None };
    let blitzed = |g: &GameState| g.computed_permanent(wurm).unwrap().keywords().contains(&crabomination::card::Keyword::Haste);
    let mut bot = g.clone();
    for c in Color::ALL { bot.players[0].mana_pool.add(c, 1); }
    bot.perform_action(cast.clone()).unwrap();
    drain_stack(&mut bot);
    assert!(!blitzed(&bot), "five mana, one of each: Fist of Suns");
    (g.players[0].wants_ui, g.players[0].manual_mana) = (true, true);
    for c in Color::ALL { g.players[0].mana_pool.add(c, 4); }
    g.perform_action(cast).unwrap();
    for (pick, blitz) in [(0, true), (1, false)] {
        let mut g = g.clone();
        g.submit_decision(DecisionAnswer::Amount(pick)).unwrap();
        while g.pending_decision.is_some() { g.submit_decision(DecisionAnswer::Bool(true)).unwrap(); }
        drain_stack(&mut g);
        assert_eq!(blitzed(&g), blitz);
    }
}

/// CR 111.7, 603.6c — a token copy of a titan is put into the graveyard before it ceases to be: the graveyard is shuffled away.
#[test]
fn a_token_titan_shuffles_the_graveyard() {
    let mut g = pod(2);
    // Not legendary, for the two to be there at once.
    let kozilek = ready(&mut g, 0, CardDefinition { supertypes: vec![], ..catalog::kozilek_butcher_of_truth() });
    bury(&mut g, 0, catalog::grizzly_bears());
    let what = Selector::ExactObjects(vec![kozilek]);
    let mint = crabomination::effect::shortcut::token_copy_of(PlayerRef::You, crabomination::effect::Value::ONE, what);
    resolve(&mut g, &mint, CardId(0), 0);
    let token = g.battlefield.iter().find(|c| c.is_token).map(|c| c.id).unwrap();
    g.remove_from_battlefield_to_exile(kozilek);
    g.exile.retain(|c| c.id != kozilek);
    let e = g.resolve_effect(&Effect::Destroy { what: Selector::ExactObjects(vec![token]) }, &crabomination::game::effects::EffectContext::for_spell(1, None, 0, 0));
    g.dispatch_triggers_for_events(&e.unwrap_or_default());
    drain_stack(&mut g);
    assert!(g.battlefield_find(token).is_none());
    assert!(g.players[0].graveyard.is_empty(), "the bear went with it");
}

/// CR 510.2 — combat damage is dealt all at once: Caduceus's shield is on or off by the life its controller had before their
/// lifelinker's damage.
#[test]
fn a_life_total_shield_is_read_before_the_damage() {
    use crabomination::game::types::{Attack, AttackTarget};
    let mut g = pod(2);
    let staff = ready(&mut g, 1, catalog::caduceus_staff_of_hermes());
    let nighthawk = ready(&mut g, 1, catalog::vampire_nighthawk());
    g.battlefield_find_mut(staff).unwrap().attached_to = Some(nighthawk);
    g.players[1].life = 29;
    let wurm = ready(&mut g, 0, catalog::craw_wurm());
    g.step = TurnStep::DeclareAttackers;
    g.priority.player_with_priority = 0;
    g.active_player_idx = 0;
    g.perform_action(A::DeclareAttackers(vec![Attack { attacker: wurm, target: AttackTarget::Player(1) }])).unwrap();
    while g.step != TurnStep::DeclareBlockers { g.perform_action(A::PassPriority).unwrap(); }
    g.perform_action(A::DeclareBlockers(vec![(nighthawk, wurm)])).unwrap();
    while g.step != TurnStep::PostCombatMain { g.perform_action(A::PassPriority).unwrap(); }
    assert_eq!(g.players[1].life, 31);
    assert_eq!(g.battlefield_find(nighthawk).map(|c| c.damage), Some(6), "no shield at 29, and it is big enough to live at 31");
}

/// CR 601.2 — a buried card whose cast stops to ask (is the {G} floating to pay for {2}?) lies where it lay until it is
/// cast, as does one whose cast is refused.
#[test]
fn a_buried_cast_that_asks_stays_buried() {
    use crabomination::mana::Color;
    let mut g = pod(2);
    let from_there = crabomination::card::AlternativeCost {
        mana_cost: crabomination::mana::cost(&[crabomination::mana::generic(2)]),
        from_graveyard: true,
        ..Default::default()
    };
    let bear = bury(&mut g, 0, CardDefinition { alternative_cost: Some(from_there), ..catalog::grizzly_bears() });
    let over = bury(&mut g, 0, catalog::forest());
    for d in [catalog::swamp(), catalog::swamp()] { ready(&mut g, 0, d); }
    let cast = A::CastSpellAlternative { card_id: bear, pitch_card: None, target: None, additional_targets: vec![], mode: None, x_value: None };
    let lies = |g: &GameState| g.players[0].graveyard.iter().map(|c| c.id).collect::<Vec<_>>();
    g.priority.player_with_priority = 0;
    let mut broke = g.clone();
    for c in broke.battlefield.iter_mut().filter(|c| c.definition.is_land()) { c.tapped = true; }
    assert!(broke.perform_action(cast.clone()).is_err());
    assert_eq!(lies(&broke), [bear, over], "refused");
    (g.players[0].wants_ui, g.players[0].manual_mana) = (true, true);
    g.players[0].mana_pool.add(Color::Green, 1);
    g.perform_action(cast).unwrap();
    let mut asked = 0;
    while let Some(pd) = &g.pending_decision {
        asked += 1;
        assert_eq!(lies(&g), [bear, over], "{:?}", pd.decision);
        let yes = match &pd.decision {
            crabomination::decision::Decision::ChooseCards { candidates, min, .. } => {
                DecisionAnswer::Cards(candidates.iter().take(*min as usize).map(|c| c.0).collect())
            }
            _ => DecisionAnswer::Bool(true),
        };
        g.submit_decision(yes).unwrap();
        assert!(asked < 9);
    }
    assert!(asked > 0 && g.stack.iter().any(|i| matches!(i, StackItem::Spell { card, .. } if card.id == bear)));
}

/// CR 702.103b, 303.4 — a bestowed permanent is an Aura, and "becomes attached" as it resolves (Siona).
#[test]
fn a_bestowed_aura_becomes_attached() {
    use crabomination::mana::Color;
    let mut g = pod(2);
    ready(&mut g, 0, catalog::siona_captain_of_the_pyleas());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let satyr = g.add_card_to_hand(0, catalog::boon_satyr());
    g.priority.player_with_priority = 0;
    g.players[0].mana_pool.add(Color::Green, 5);
    g.perform_action(A::CastBestow { card_id: satyr, target: Some(Target::Permanent(bear)), additional_targets: vec![], mode: None, x_value: None }).unwrap();
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(satyr).unwrap().attached_to, Some(bear));
    assert_eq!(g.battlefield.iter().filter(|c| c.is_token).count(), 1, "a Soldier");
    // It counts as one: Kor Spiritdancer gets +2/+2 for it.
    let kor = ready(&mut g, 0, catalog::kor_spiritdancer());
    let was = g.computed_permanent(kor).unwrap().power;
    g.battlefield_find_mut(satyr).unwrap().attached_to = Some(kor);
    // Boon Satyr's own +4/+2 beside it.
    assert_eq!(g.computed_permanent(kor).unwrap().power - was, 2 + 4);
}

/// CR 702.103b, 702.151b — a bestowed creature card is an Aura and no creature, an attached reconfigure Equipment no creature either:
/// to a static that asks while the layers are gathered, to a lock on other Auras, and to what moves Auras about.
#[test]
fn a_creature_card_set_aside_is_no_creature() {
    use crabomination::card::Keyword as K;
    let set = |def: CardDefinition| {
        let mut g = pod(2);
        let bear = ready(&mut g, 0, catalog::grizzly_bears());
        let satyr = ready(&mut g, 1, catalog::boon_satyr());
        let blades = ready(&mut g, 0, catalog::lizard_blades());
        for id in [satyr, blades] { g.battlefield_find_mut(id).unwrap().attached_to = Some(bear); }
        g.battlefield_find_mut(satyr).unwrap().bestowed = true;
        let it = ready(&mut g, 0, def);
        (g, bear, satyr, it)
    };
    // The green creature is the bear's; the Blades are red and no creature.
    let (g, _, _, scarecrow) = set(catalog::blazethorn_scarecrow());
    let kw = g.computed_permanent(scarecrow).unwrap();
    assert_eq!([K::Wither, K::Haste].map(|k| kw.keywords().contains(&k)), [true, false]);
    // "Creatures enchanted player controls lose all abilities": not their Satyr, which goes on giving +4/+2.
    let (mut g, bear, _, splendor) = set(catalog::overwhelming_splendor());
    g.battlefield_find_mut(splendor).unwrap().attached_to_player = Some(1);
    assert_eq!(g.computed_permanent(bear).unwrap().toughness, 2 + 2);
    // Another Aura that shuts Auras out: the Satyr falls off, a creature again.
    let (mut g, bear, satyr, land) = set(catalog::consecrate_land());
    g.battlefield_find_mut(land).unwrap().attached_to = Some(bear);
    g.check_state_based_actions();
    assert_eq!(g.battlefield_find(satyr).map(|c| (c.bestowed, c.attached_to)), Some((false, None)));
    // Bruna takes it.
    let (mut g, _, satyr, bruna) = set(catalog::bruna_light_of_alabaster());
    let gather = Effect::AttachAnyNumberTo {
        what: Selector::EachPermanent(crabomination::card::SelectionRequirement::HasEnchantmentSubtype(crabomination::card::EnchantmentSubtype::Aura)),
        to: Selector::This,
    };
    script(&mut g, [DecisionAnswer::Cards(vec![satyr])]);
    resolve(&mut g, &gather, bruna, 0);
    assert_eq!(g.battlefield_find(satyr).unwrap().attached_to, Some(bruna));
}

/// CR 305.7, 613.1d — "whenever you tap a Swamp" is any land that is one now: a Plains under Urborg, for Crypt Ghast.
#[test]
fn a_land_tapped_is_what_it_has_become() {
    let taps = |board: Vec<CardDefinition>, land: CardDefinition| {
        let mut g = pod(2);
        ready(&mut g, 0, catalog::crypt_ghast());
        for d in board { ready(&mut g, 1, d); }
        let id = ready(&mut g, 0, land);
        g.priority.player_with_priority = 0;
        // Urborg's own black mana ability comes after a Plains's.
        g.perform_action(A::ActivateAbility { card_id: id, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None }).unwrap();
        g.players[0].mana_pool.total()
    };
    assert_eq!(taps(vec![], catalog::swamp()), 2);
    assert_eq!(taps(vec![], catalog::plains()), 1);
    assert_eq!(taps(vec![catalog::urborg_tomb_of_yawgmoth()], catalog::plains()), 2);
}

/// CR 702.151b — nor can an attached reconfigure Equipment be tapped as "an untapped creature" (Reservoir Kraken), and an animated
/// land can.
#[test]
fn what_a_player_taps_is_what_it_is_now() {
    use crabomination::card::SelectionRequirement as R;
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let blades = ready(&mut g, 0, catalog::lizard_blades());
    g.battlefield_find_mut(blades).unwrap().attached_to = Some(bear);
    let tap = Effect::PlayerTapsUntapped { who: PlayerRef::You, filter: R::Creature, amount: crabomination::effect::Value::Const(2) };
    resolve(&mut g, &tap, CardId(0), 0);
    assert_eq!([bear, blades].map(|id| g.battlefield_find(id).unwrap().tapped), [true, false]);
}

/// A permission to play a card that sleeps till a later turn is nobody's: the view names no one and asks no price of them (a
/// five-seat pod's view panicked on it, seed 37506).
#[test]
fn a_sleeping_permission_is_shown_as_nobodys() {
    use crabomination::card::{MAY_PLAY_DORMANT, MayPlayDuration};
    let mut g = pod(2);
    let bear = g.add_card_to_exile(0, catalog::grizzly_bears());
    let grant = Effect::GrantMayPlay {
        what: Selector::ExactObjects(vec![bear]), duration: MayPlayDuration::EndOfThisTurn, to_owner: false, exile_after: false,
        pay_own_cost: true, any_color: false,
    };
    resolve(&mut g, &grant, CardId(0), 0);
    let shown = |g: &GameState| {
        let view = crabomination::server::view::project(g, 1);
        let c = view.exile.iter().find(|c| c.id == bear).unwrap();
        (c.may_play_recipient, c.may_play_alt_cost)
    };
    assert_eq!(shown(&g), (Some(0), Some(2)));
    let card = g.exile.iter_mut().find(|c| c.id == bear).unwrap();
    card.may_play_until = card.may_play_until.map(|m| crabomination::card::MayPlayPermission { player: MAY_PLAY_DORMANT, ..m });
    assert_eq!(shown(&g), (None, None));
}

/// CR 601.2a — a card flashed back is on the stack as its targets are named, and none of "up to four target cards from your graveyard":
/// the engine's aim leaves it out, or the cast would be refused and never offered (Cathartic Parting).
#[test]
fn a_flashback_does_not_aim_at_itself() {
    use crabomination::mana::Color;
    let mut g = pod(2);
    ready(&mut g, 1, catalog::sol_ring());
    let parting = bury(&mut g, 0, catalog::cathartic_parting());
    resolve(&mut g, &Effect::GrantFlashbackThisTurn { what: Selector::ExactObjects(vec![parting]) }, CardId(0), 0);
    bury(&mut g, 0, catalog::ornithopter());
    g.priority.player_with_priority = 0;
    g.players[0].mana_pool.add(Color::Green, 2);
    assert!(g.compute_hand_affordances(0).castable_graveyard.contains(&parting));
}

/// CR 601.2b-c — "X target …" for as many as there are and can be paid for, by a pod's bot: By Force, one with a rider (Volcanic
/// Eruption), and one its creatures help cast (Return to the Ranks).
#[test]
fn a_bot_counts_its_x_targets() {
    use crabomination::server::bot::{Bot, HeuristicBot};
    let plays = |card: CardDefinition, land: fn() -> CardDefinition, lands: usize, set: &dyn Fn(&mut GameState)| {
        let mut g = super::cmdr_kit::edh(3);
        g.step = TurnStep::PostCombatMain;
        for _ in 0..lands { ready(&mut g, 0, land()); }
        set(&mut g);
        let id = g.add_card_to_hand(0, card);
        match HeuristicBot::new().next_action(&g, 0) {
            Some(
                A::CastSpell { card_id, x_value, additional_targets, .. }
                | A::CastSpellConvoke { card_id, x_value, additional_targets, .. },
            ) if card_id == id => (x_value, additional_targets.len() + 1),
            other => panic!("{other:?}"),
        }
    };
    assert_eq!(plays(catalog::by_force(), catalog::mountain, 5, &|g| for _ in 0..2 { ready(g, 1, catalog::sol_ring()); }), (Some(2), 2));
    assert_eq!(plays(catalog::volcanic_eruption(), catalog::island, 6, &|g| for _ in 0..5 { ready(g, 1, catalog::mountain()); }), (Some(3), 3));
    assert_eq!(plays(catalog::return_to_the_ranks(), catalog::plains, 2, &|g| {
        for _ in 0..3 { ready(g, 0, catalog::ornithopter()); }
        for _ in 0..2 { bury(g, 0, catalog::grizzly_bears()); }
    }), (Some(2), 2));
}

/// CR 601.2f — a pod's bot casts what the card itself discounts: Khalni Hydra's pips, and Torgaar at full price or for as many tokens as
/// the mana is short.
#[test]
fn a_bot_counts_the_spells_own_discount() {
    use crabomination::server::bot::cast_proposals;
    let casts = |card: CardDefinition, land: fn() -> CardDefinition, lands: usize, set: &dyn Fn(&mut GameState)| {
        let mut g = super::cmdr_kit::edh(3);
        for _ in 0..lands { ready(&mut g, 0, land()); }
        set(&mut g);
        let id = g.add_card_to_hand(0, card);
        cast_proposals(&g, 0)
            .into_iter()
            .filter_map(|a| match a { A::CastSpell { card_id, x_value, .. } if card_id == id => Some(x_value), _ => None })
            .collect::<Vec<_>>()
    };
    let elves = |g: &mut GameState| for _ in 0..3 { ready(g, 0, catalog::elvish_mystic()); };
    assert_eq!(casts(catalog::khalni_hydra(), catalog::forest, 2, &elves), vec![None]);
    assert_eq!(casts(catalog::khalni_hydra(), catalog::forest, 1, &elves), vec![]);
    let two_tokens = |g: &mut GameState| {
        for _ in 0..2 {
            let id = ready(g, 0, catalog::ornithopter());
            g.battlefield_find_mut(id).unwrap().is_token = true;
        }
    };
    assert_eq!(casts(catalog::torgaar_famine_incarnate(), catalog::swamp, 8, &two_tokens), vec![Some(0)]);
    assert_eq!(casts(catalog::torgaar_famine_incarnate(), catalog::swamp, 5, &two_tokens), vec![Some(2)]);
    assert_eq!(casts(catalog::torgaar_famine_incarnate(), catalog::swamp, 3, &two_tokens), vec![]);
}

/// CR 303.4 — a pod's bot enchants its own permanent with an Aura that gives it something, and theirs with one that takes away.
#[test]
fn a_bot_knows_whom_an_aura_is_for() {
    use crabomination::server::bot::cast_proposals;
    let hosts = |card: CardDefinition| {
        let mut g = super::cmdr_kit::edh(3);
        for land in [catalog::plains, catalog::island, catalog::swamp, catalog::mountain, catalog::forest] {
            for _ in 0..3 { ready(&mut g, 0, land()); }
        }
        ready(&mut g, 0, catalog::grizzly_bears());
        ready(&mut g, 1, catalog::serra_angel());
        ready(&mut g, 1, catalog::forest());
        let id = g.add_card_to_hand(0, card);
        let mut whose: Vec<usize> = cast_proposals(&g, 0)
            .iter()
            .filter(|a| a.announced_card() == Some(id))
            .filter_map(|a| match a.targets().0 { Some(Target::Permanent(t)) => g.battlefield_find(*t).map(|c| c.controller), _ => None })
            .collect();
        whose.dedup();
        whose
    };
    for ours in [
        catalog::presence_of_gond, catalog::commanders_authority, catalog::spawning_grounds, catalog::trace_of_abundance,
        catalog::all_that_glitters, catalog::lofty_dreams, catalog::firebreathing, catalog::pentarch_ward, catalog::inviolability,
        catalog::mantle_of_leadership, catalog::gnarled_scarhide,
    ] {
        assert_eq!(hosts(ours()), vec![0], "{}", ours().name);
    }
    for theirs in [
        catalog::hold_for_ransom, catalog::bonds_of_faith, catalog::shifting_shadow, catalog::muzzle, catalog::boon_of_emrakul,
        catalog::spiteful_shadows, catalog::tricksters_elk,
    ] {
        assert_eq!(hosts(theirs()), vec![1], "{}", theirs().name);
    }
}

/// CR 903.8 — a pod's bot casts its commander every way a card in hand is cast: as its back face, with its kicker paid more than once, and
/// convoked where something lends it convoke.
#[test]
fn a_bot_casts_its_commander_every_way() {
    use crabomination::mana::Color;
    use crabomination::server::bot::cast_proposals;
    let ways = |card: CardDefinition, colors: &[Color], set: &dyn Fn(&mut GameState)| {
        let mut g = super::cmdr_kit::edh(3);
        let id = g.seat_commanders(0, vec![card])[0];
        for &c in colors { g.players[0].mana_pool.add(c, 1); }
        set(&mut g);
        cast_proposals(&g, 0).into_iter().filter(|a| a.announced_card() == Some(id)).collect::<Vec<_>>()
    };
    let all = ways(catalog::esika_god_of_the_tree(), &Color::ALL, &|_| {});
    assert!(all.iter().any(|a| matches!(a, A::CastSpellBack { .. })), "{all:?}");
    let all = ways(catalog::batroc_the_leaper(), &[Color::Red; 8], &|_| {});
    assert!(all.iter().any(|a| matches!(a, A::CastSpellMultikicked { times: 2.., .. })), "{all:?}");
    let engineer = |g: &mut GameState, owed: u32| {
        ready(g, 0, catalog::chief_engineer());
        for _ in 0..4 { ready(g, 0, catalog::grizzly_bears()); }
        let id = g.players[0].command[0].id;
        g.commander_cast_count.insert(id, owed);
    };
    let helpers = |owed: u32| {
        ways(catalog::hope_of_ghirapur(), &[], &|g| engineer(g, owed)).iter().find_map(|a| match a {
            A::CastSpellConvoke { convoke_creatures, .. } => Some(convoke_creatures.len()),
            _ => None,
        })
    };
    assert_eq!((helpers(0), helpers(1)), (Some(1), Some(3)));
}

/// CR 702.51 — a pod's bot takes the convoked cast its mana alone won't pay for: from the hand, and its commander.
#[test]
fn a_bot_convokes() {
    use crabomination::mana::Color;
    use crabomination::server::bot::{Bot, HeuristicBot};
    for zone in ["hand", "command"] {
        let mut g = super::cmdr_kit::edh(3);
        g.step = TurnStep::PostCombatMain;
        let id = if zone == "hand" {
            g.add_card_to_hand(0, catalog::emmara_voice_of_the_conclave())
        } else {
            g.seat_commanders(0, vec![catalog::emmara_voice_of_the_conclave()])[0]
        };
        for c in [Color::Green, Color::White] { g.players[0].mana_pool.add(c, 1); }
        ready(&mut g, 0, catalog::grizzly_bears());
        // Something small and castable beside it.
        g.add_card_to_hand(0, catalog::ornithopter());
        let picked = HeuristicBot::new().next_action(&g, 0).unwrap();
        assert_eq!(picked.announced_card(), Some(id), "{zone}: {picked:?}");
    }
}

/// CR 702.170 / 601.3e — a pod's bot plots with idle mana, from the hand and off the library (Fblthp), and plays what a permission lets
/// it: Hostage Taker's catch out of exile, and a milled land out of the graveyard (Tablet of Discovery).
#[test]
fn a_bot_plots_and_plays_by_permission() {
    use crabomination::card::MayPlayDuration;
    use crabomination::mana::Color;
    use crabomination::server::bot::{Bot, HeuristicBot};
    let table = |mana: &[(Color, u32)], set: &dyn Fn(&mut GameState) -> CardId| {
        let mut g = super::cmdr_kit::edh(3);
        g.step = TurnStep::PostCombatMain;
        for &(c, n) in mana { g.players[0].mana_pool.add(c, n); }
        let id = set(&mut g);
        (HeuristicBot::new().next_action(&g, 0).unwrap(), id)
    };
    let may_play = |g: &mut GameState, id: CardId| {
        let grant = Effect::GrantMayPlay {
            what: Selector::ExactObjects(vec![id]), duration: MayPlayDuration::EndOfThisTurn, to_owner: false, exile_after: false,
            pay_own_cost: true, any_color: false,
        };
        resolve(g, &grant, CardId(0), 0);
    };
    // {3}{G}{G}, and plot {3}{G}.
    let (a, id) = table(&[(Color::Green, 4)], &|g| g.add_card_to_hand(0, catalog::railway_brawler()));
    assert_eq!(a, A::Plot { card_id: id });
    let (a, id) = table(&[(Color::Green, 2)], &|g| {
        ready(g, 0, catalog::fblthp_lost_on_the_range());
        let id = g.next_id();
        g.players[0].add_to_library_top(id, catalog::grizzly_bears());
        id
    });
    assert_eq!(a, A::Plot { card_id: id });
    let (a, id) = table(&[(Color::White, 5)], &|g| {
        let id = g.add_card_to_exile(1, catalog::serra_angel());
        may_play(g, id);
        id
    });
    assert!(matches!(a, A::CastFromZoneWithoutPaying { card_id, .. } if card_id == id), "{a:?}");
    let (a, id) = table(&[], &|g| {
        let id = bury(g, 0, catalog::forest());
        may_play(g, id);
        id
    });
    assert!(matches!(a, A::PlayLand(land) | A::PlayLandFromGraveyard(land) if land == id), "{a:?}");
}

/// CR 702.77 / 702.112 — a pod's bot with its Hill Giant in a fight with another reinforces it, or bloodrushes, once blocks are in.
#[test]
fn a_bot_discards_for_a_combat_trick() {
    use crabomination::game::types::{Attack, AttackTarget};
    use crabomination::mana::Color;
    use crabomination::server::bot::{Bot, HeuristicBot};
    for card in [catalog::mosquito_guard, catalog::slaughterhorn] {
        let mut g = super::cmdr_kit::edh(3);
        let (ours, theirs) = (ready(&mut g, 0, catalog::hill_giant()), ready(&mut g, 1, catalog::hill_giant()));
        let id = g.add_card_to_hand(0, card());
        g.step = TurnStep::DeclareAttackers;
        g.perform_action(A::DeclareAttackers(vec![Attack { attacker: ours, target: AttackTarget::Player(1) }])).unwrap();
        while g.step != TurnStep::DeclareBlockers { g.perform_action(A::PassPriority).unwrap(); }
        g.perform_action(A::DeclareBlockers(vec![(theirs, ours)])).unwrap();
        g.priority.player_with_priority = 0;
        for c in Color::ALL { g.players[0].mana_pool.add(c, 1); }
        let mut bot = HeuristicBot::new();
        let picks: Vec<_> = (0..2).map(|_| bot.next_action(&g, 0)).collect();
        assert!(
            picks.iter().flatten().any(|a| matches!(a,
                A::Reinforce { card_id, .. } | A::ActivateAbility { card_id, .. } if *card_id == id)),
            "{}: {picks:?}", card().name
        );
    }
}

/// CR 601.2b-c — what a pod's bot announces for spells it never cast: a bite's two targets, one on each side; the X that is a target's mana
/// value; X targets that share a type; and X cards given up for it.
#[test]
fn a_bot_announces_bites_and_exact_xs() {
    use crabomination::mana::Color;
    use crabomination::server::bot::cast_proposals;
    let cast = |card: CardDefinition| {
        let mut g = super::cmdr_kit::edh(3);
        for c in Color::ALL { g.players[0].mana_pool.add(c, 3); }
        let ours = ready(&mut g, 0, catalog::craw_wurm());
        let theirs: Vec<CardId> =
            [catalog::serra_angel(), catalog::hill_giant(), catalog::hill_giant()].into_iter().map(|c| ready(&mut g, 1, c)).collect();
        bury(&mut g, 0, catalog::grizzly_bears());
        let id = g.add_card_to_hand(0, card);
        let all: Vec<A> = cast_proposals(&g, 0).into_iter().filter(|a| a.announced_card() == Some(id)).collect();
        let Some(A::CastSpell { target, additional_targets, x_value, .. }) = all.first().cloned() else { panic!("{all:?}") };
        let aims: Vec<Target> = target.into_iter().chain(additional_targets).collect();
        let on = |t: &Target| matches!(t, Target::Permanent(id) if *id == ours) as usize * 10
            + theirs.iter().position(|id| *t == Target::Permanent(*id)).map_or(0, |i| i + 1);
        (aims.iter().map(on).collect::<Vec<_>>(), x_value)
    };
    for bite in [catalog::natures_way, catalog::venom_blast, catalog::hunters_edge] {
        assert_eq!(cast(bite()).0, vec![10, 1], "{}", bite().name);
    }
    assert_eq!(cast(catalog::entrancing_melody()), (vec![1], Some(5)));
    assert_eq!(cast(catalog::selective_snare()), (vec![2, 3], Some(2)));
    assert_eq!(cast(catalog::haunting_misery()).1, Some(1));
}

/// CR 509.4 — a pod's bot casts an instant that decides a combat whose blocks are in: a new base power and toughness on their blocker, a
/// whole-team pump, and, attacked by a Craw Wurm, the sacrifice of an attacker.
#[test]
fn a_bot_casts_an_instant_into_the_combat() {
    use crabomination::game::types::{Attack, AttackTarget};
    use crabomination::mana::Color;
    use crabomination::server::bot::{Bot, HeuristicBot};
    for (card, defends) in
        [(catalog::turn_to_frog(), false), (catalog::square_up(), false), (catalog::glorious_charge(), false), (catalog::celestial_flare(), true)]
    {
        let mut g = super::cmdr_kit::edh(3);
        let (ours, theirs) = (ready(&mut g, 0, catalog::hill_giant()), ready(&mut g, 1, catalog::hill_giant()));
        let wurm = ready(&mut g, 1, catalog::craw_wurm());
        let name = card.name;
        let id = g.add_card_to_hand(0, card);
        let active = usize::from(defends);
        (g.active_player_idx, g.priority.player_with_priority) = (active, active);
        g.step = TurnStep::DeclareAttackers;
        let attacker = if defends { wurm } else { ours };
        g.perform_action(A::DeclareAttackers(vec![Attack { attacker, target: AttackTarget::Player(1 - active) }])).unwrap();
        while g.step != TurnStep::DeclareBlockers { g.perform_action(A::PassPriority).unwrap(); }
        g.perform_action(A::DeclareBlockers(if defends { vec![] } else { vec![(theirs, ours)] })).unwrap();
        g.priority.player_with_priority = 0;
        for c in Color::ALL { g.players[0].mana_pool.add(c, 2); }
        let mut bot = HeuristicBot::new();
        let picks: Vec<_> = (0..2).filter_map(|_| bot.next_action(&g, 0)).collect();
        assert!(picks.iter().any(|a| matches!(a, A::CastSpell { card_id, .. } if *card_id == id)), "{name}: {picks:?}");
    }
}

/// CR 500.7 — a pod's bot takes an extra turn (Time Walk moved nothing its evaluator counts), but not one it loses the game at the end of.
#[test]
fn a_bot_wants_an_extra_turn() {
    use crabomination::mana::Color;
    use crabomination::server::bot::{Bot, EvalWeights, HeuristicBot};
    let casts = |card: CardDefinition, w: EvalWeights| {
        let mut g = super::cmdr_kit::edh(3);
        g.step = TurnStep::PostCombatMain;
        for c in Color::ALL { g.players[0].mana_pool.add(c, 5); }
        let id = g.add_card_to_hand(0, card);
        matches!(HeuristicBot::with_weights(w).next_action(&g, 0), Some(A::CastSpell { card_id, .. }) if card_id == id)
    };
    for w in [EvalWeights::commander(), EvalWeights::default()] {
        assert!(casts(catalog::time_walk(), w));
        assert!(casts(catalog::expropriate(), w));
        assert!(!casts(catalog::final_fortune(), w));
        assert!(!casts(catalog::last_chance(), w));
    }
}

/// CR 704.5j — a pod's bot copies its Serra Angel, not the bigger legend it has already, and nothing where the legend is all there is.
#[test]
fn a_bot_does_not_copy_its_own_legend() {
    use crabomination::server::bot::cast_proposals;
    for card in [catalog::quasiduplicate, catalog::spitting_image, catalog::cackling_counterpart] {
        let mut g = super::cmdr_kit::edh(3);
        for _ in 0..6 { ready(&mut g, 0, catalog::island()); }
        ready(&mut g, 0, catalog::sigarda_host_of_herons());
        let id = g.add_card_to_hand(0, card());
        let aims = |g: &GameState| {
            cast_proposals(g, 0).iter().filter(|a| a.announced_card() == Some(id)).filter_map(|a| a.targets().0.cloned()).collect::<Vec<_>>()
        };
        assert_eq!(aims(&g), vec![], "{}", card().name);
        let angel = ready(&mut g, 0, catalog::serra_angel());
        assert_eq!(aims(&g), vec![Target::Permanent(angel)], "{}", card().name);
    }
}

/// CR 701.15b — a pod's bot goads the table (Disrupt Decorum moved nothing its evaluator counted), and copies the best creature there is,
/// whoever's it is (Spitting Image).
#[test]
fn a_bot_goads_the_table_and_copies_its_best() {
    use crabomination::mana::Color;
    use crabomination::server::bot::{Bot, EvalWeights, HeuristicBot};
    let next = |card: CardDefinition| {
        let mut g = super::cmdr_kit::edh(4);
        g.step = TurnStep::PostCombatMain;
        for c in Color::ALL { g.players[0].mana_pool.add(c, 5); }
        ready(&mut g, 0, catalog::grizzly_bears());
        let theirs = ready(&mut g, 1, catalog::craw_wurm());
        for p in 2..4 { ready(&mut g, p, catalog::hill_giant()); }
        let id = g.add_card_to_hand(0, card);
        let a = HeuristicBot::with_weights(EvalWeights::commander()).next_action(&g, 0).unwrap();
        (a.announced_card() == Some(id), a.targets().0 == Some(&Target::Permanent(theirs)))
    };
    assert!(next(catalog::disrupt_decorum()).0);
    assert_eq!(next(catalog::spitting_image()), (true, true));
}

/// CR 509.1b — a pod's bot spends what takes the blockers away, or doubles the damage, when the swing kills somebody for it, and not
/// otherwise.
#[test]
fn a_bot_clears_the_way_for_a_lethal_swing() {
    use crabomination::mana::Color;
    use crabomination::server::bot::{Bot, HeuristicBot};
    for card in [catalog::magmatic_chasm, catalog::bond_of_discipline, catalog::cleaver_riot] {
        for (life, casts) in [(6, true), (30, false)] {
            // Three lifelinkers are worth the card anyway.
            if !casts && card().name == "Bond of Discipline" { continue; }
            let mut g = super::cmdr_kit::edh(3);
            g.step = TurnStep::PreCombatMain;
            for _ in 0..3 { ready(&mut g, 0, catalog::grizzly_bears()); }
            ready(&mut g, 1, catalog::grizzly_bears());
            g.players[1].life = life;
            for c in Color::ALL { g.players[0].mana_pool.add(c, 5); }
            let id = g.add_card_to_hand(0, card());
            let a = HeuristicBot::new().next_action(&g, 0).unwrap();
            assert_eq!(a.announced_card() == Some(id), casts, "{} at {life}: {a:?}", card().name);
        }
    }
}
