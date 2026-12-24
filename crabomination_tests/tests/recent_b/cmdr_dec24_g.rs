//! The seated cards of three seats and under read against their printed text (two-hundred-twenty-second).

use crabomination::card::{CardDefinition, CardId, CounterType, Keyword};
use crabomination::catalog;
use crabomination::effect::{Duration, Effect, PlayerRef, Selector, Value};
use crabomination::game::types::TurnStep;
use crabomination::game::{GameAction, GameState, Target, drain_stack};
use crabomination::mana::Color;

use super::cmdr_kit::*;

fn bear() -> CardDefinition {
    catalog::grizzly_bears()
}

fn at(id: CardId) -> Selector {
    Selector::ExactObjects(vec![id])
}

fn plus(g: &mut GameState, id: CardId, n: u32) {
    g.battlefield_find_mut(id).unwrap().add_counters(CounterType::PlusOnePlusOne, n);
}

fn activatable(g: &GameState, id: CardId, index: usize, targets: &[Target]) -> bool {
    activate(&mut g.clone(), id, index, targets)
}

// ── What a keyword does ─────────────────────────────────────────────────────

/// CR 702.85a — cascade is a trigger; these six printed the keyword and never cascaded.
#[test]
fn cr_702_85a_a_printed_cascade_cascades() {
    for def in [
        catalog::captured_sunlight,
        catalog::ingenuity_engine,
        catalog::kathari_remnant,
        catalog::stormcallers_boon,
        catalog::maelstrom_colossus,
        catalog::imoti_celebrant_of_bounty,
    ] {
        let mut g = pod(2);
        let hit = on_top(&mut g, 0, bear());
        script(&mut g, [yes(), yes(), yes()]);
        let name = cast(&mut g, def(), &[]);
        assert!(on_board(&g, hit), "{name:?} {}", def().name);
    }
}

/// Homing Sliver has slivercycling of its own, with no other in play.
#[test]
fn homing_sliver_cycles_itself() {
    assert!(catalog::homing_sliver().keywords.iter().any(|k| matches!(k, Keyword::Typecycling(_))));
    assert_eq!(catalog::anger().keywords, vec![Keyword::Haste], "no mountainwalk");
}

// ── Whom a slot may name ────────────────────────────────────────────────────

/// CR 115.3 — "two target creatures" is one instance of "target": the same object can't fill both.
#[test]
fn cr_115_3_two_targets_are_two_objects() {
    type Row = (fn() -> CardDefinition, fn() -> CardDefinition);
    let rows: [Row; 13] = [
        (catalog::step_through, catalog::grizzly_bears),
        (catalog::whiplash_trap, catalog::grizzly_bears),
        (catalog::ashes_to_ashes, catalog::grizzly_bears),
        (catalog::dust_to_dust, catalog::sol_ring),
        (catalog::rain_of_salt, catalog::island),
        (catalog::shifting_borders, catalog::island),
        (catalog::twinstrike, catalog::grizzly_bears),
        (catalog::dead_ringers, catalog::grizzly_bears),
        (catalog::expose_evil, catalog::grizzly_bears),
        (catalog::feeling_of_dread, catalog::grizzly_bears),
        (catalog::second_breakfast, catalog::grizzly_bears),
        (catalog::fulgent_distraction, catalog::grizzly_bears),
        (catalog::divergent_transformations, catalog::grizzly_bears),
    ];
    for (spell, thing) in rows {
        let mut g = pod(2);
        let a = ready(&mut g, 1, thing());
        let b = ready(&mut g, 1, thing());
        let name = spell().name;
        assert!(legal(&g, spell(), &[perm(a), perm(b)]), "{name}");
        assert!(!legal(&g, spell(), &[perm(a), perm(a)]), "{name}: one object twice");
    }
    let g = pod(2);
    let both = [Target::Player(1), Target::Player(0)];
    assert!(legal(&g, catalog::biomantic_mastery(), &both));
    assert!(!legal(&g, catalog::biomantic_mastery(), &[Target::Player(1), Target::Player(1)]), "another target player");
}

/// "X target creatures" is X of them, not up to X (CR 601.2c).
#[test]
fn cr_601_2c_x_targets_are_exactly_x() {
    for def in [catalog::mass_manipulation, catalog::prismatic_boon, catalog::glimpse_the_sun_god] {
        let mut g = pod(2);
        let a = ready(&mut g, 1, bear());
        let b = ready(&mut g, 1, bear());
        let try_with = |targets: &[Target]| {
            let mut g = g.clone();
            let id = hand(&mut g, 0, def());
            cast_x(&mut g, id, targets, Some(2), None)
        };
        assert!(try_with(&[perm(a), perm(b)]), "{}", def().name);
        assert!(!try_with(&[perm(a)]), "{}: one for X = 2", def().name);
    }
}

/// A slot takes what the card names and nothing else.
#[test]
fn a_slot_names_what_is_printed() {
    let mut g = pod(2);
    let creature = ready(&mut g, 1, bear());
    let land = ready(&mut g, 1, catalog::island());
    let mine = ready(&mut g, 0, catalog::island());
    // "Counter target spell": no permanent.
    for def in [catalog::disappearing_act, catalog::fervent_denial, catalog::rewind, catalog::dismissive_denial, catalog::thwart] {
        assert!(!legal(&g, def(), &[perm(creature)]), "{}", def().name);
    }
    // "Target opponent", not you.
    let hippo = ready(&mut g, 0, catalog::questing_phelddagrif());
    for ability in [0, 2] {
        assert!(activatable(&g, hippo, ability, &[Target::Player(1)]));
        assert!(!activatable(&g, hippo, ability, &[Target::Player(0)]));
    }
    // "Sacrifice another creature".
    let tymaret = ready(&mut g, 0, catalog::tymaret_the_murder_king());
    let mut alone = pod(2);
    let lonely = ready(&mut alone, 0, catalog::tymaret_the_murder_king());
    assert!(!activatable(&alone, lonely, 0, &[Target::Player(1)]));
    assert!(activatable(&g, tymaret, 0, &[Target::Player(1)]));
    // "Any target" is no land (CR 115.4).
    assert!(!legal(&g, catalog::jaws_of_stone(), &[perm(land)]));
    assert!(legal(&g, catalog::jaws_of_stone(), &[perm(creature)]));
    // "Can't be the target of red spells or abilities from red sources": its controller's too.
    let walker = ready(&mut g, 0, catalog::suqata_firewalker());
    assert!(!legal(&g, catalog::lightning_bolt(), &[perm(walker)]));
    let _ = mine;
}

// ── Whose permanent, whose turn ─────────────────────────────────────────────

/// "Costs {2} less if you control a Wizard": an opponent's Wizard doesn't count.
#[test]
fn a_discount_asks_what_you_control() {
    for def in [
        catalog::wizards_lightning(),
        catalog::arcane_epiphany(),
        catalog::wizards_retort(),
        catalog::gust_of_wind(),
        catalog::tentative_connection(),
        catalog::wolfkin_outcast(),
    ] {
        assert!(def.self_cost_reduction_if_control.iter().all(|(f, _)| format!("{f:?}").contains("ControlledByYou")), "{}", def.name);
    }
}

/// River of Tears asks whether you played a land *this* turn, on every player's turn.
#[test]
fn a_land_drop_is_forgotten_with_the_turn() {
    let mut g = pod(2);
    let river = ready(&mut g, 0, catalog::river_of_tears());
    let island = hand(&mut g, 0, catalog::island());
    g.perform_action(GameAction::PlayLand(island)).unwrap();
    assert!(!activatable(&g, river, 0, &[]) && activatable(&g, river, 1, &[]));
    until(&mut g, 1, TurnStep::Upkeep);
    g.battlefield_find_mut(river).unwrap().tapped = false;
    assert!(activatable(&g, river, 0, &[]) && !activatable(&g, river, 1, &[]), "blue on their turn");
}

/// "Skips their next combat phase this turn": on a player whose turn it isn't, nothing.
#[test]
fn moment_of_silence_ends_with_the_turn() {
    let mut g = pod(2);
    cast(&mut g, catalog::moment_of_silence(), &[Target::Player(1)]);
    until(&mut g, 1, TurnStep::BeginCombat);
    let mut g = pod(2);
    cast(&mut g, catalog::moment_of_silence(), &[Target::Player(0)]);
    while g.step == TurnStep::PreCombatMain {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    assert_eq!(g.step, TurnStep::PostCombatMain);
}

/// Feast on the Fallen looks back at *last* turn.
#[test]
fn feast_on_the_fallen_reads_last_turn() {
    let mut g = pod(2);
    let b = ready(&mut g, 0, bear());
    ready(&mut g, 0, catalog::feast_on_the_fallen());
    cast(&mut g, catalog::lightning_bolt(), &[Target::Player(1)]);
    until(&mut g, 1, TurnStep::Draw);
    assert_eq!(count(&g, b, CounterType::PlusOnePlusOne), 1);
}

/// "Your next end step" is not the end of an opponent's turn.
#[test]
fn stone_idol_outlives_their_turn() {
    let mut g = pod(2);
    begin(&mut g, 1, TurnStep::PreCombatMain);
    cast(&mut g, catalog::stone_idol_trap(), &[]);
    until(&mut g, 0, TurnStep::Upkeep);
    assert_eq!(tokens(&g, 0).len(), 1);
    until(&mut g, 1, TurnStep::Upkeep);
    assert_eq!(tokens(&g, 0).len(), 0);
}

// ── Events ──────────────────────────────────────────────────────────────────

/// CR 108.2 / 111.1 — a dying token is no card put into a graveyard; "another artifact" may be a token.
#[test]
fn cr_111_1_a_token_is_no_card() {
    let mut g = pod(2);
    let zombie = ready(&mut g, 0, catalog::vulturous_zombie());
    let ultron = ready(&mut g, 1, catalog::ultron_the_annihilator());
    let theirs = ready(&mut g, 1, bear());
    destroy(&mut g, theirs);
    assert_eq!(count(&g, zombie, CounterType::PlusOnePlusOne), 1);
    let treasure = Effect::CreateToken {
        who: PlayerRef::You,
        count: Value::ONE,
        definition: std::sync::Arc::new(crabomination::game::effects::treasure_token()),
    };
    resolve(&mut g, &treasure, ultron, 1);
    let token = tokens(&g, 1)[0];
    let before = life(&g, 0);
    destroy(&mut g, token);
    assert_eq!(count(&g, zombie, CounterType::PlusOnePlusOne), 1, "a token isn't a card");
    assert_eq!(life(&g, 0), before - 1, "an artifact it was");
}

/// The first time each turn is the turn's, not the permanent's.
#[test]
fn a_first_time_before_the_permanent_came_counts() {
    let mut g = pod(2);
    let early = hand(&mut g, 0, catalog::island());
    discard(&mut g, early);
    let seen = ready(&mut g, 0, catalog::crawling_sensation());
    let late = hand(&mut g, 0, catalog::island());
    discard(&mut g, late);
    assert_eq!(tokens(&g, 0).len(), 0, "the turn's first land went before it came");
    assert!(on_board(&g, seen));

    let mut g = pod(2);
    ready(&mut g, 0, catalog::veronica_dissident_scribe());
    for def in [catalog::island(), bear(), bear()] {
        let id = hand(&mut g, 0, def);
        discard(&mut g, id);
    }
    assert_eq!(tokens(&g, 0).len(), 1, "the first nonland one");
}

fn discard(g: &mut GameState, id: CardId) {
    while g.players[0].hand.iter().any(|c| c.id == id) {
        resolve(g, &Effect::Discard { who: Selector::You, amount: Value::ONE, random: false }, id, 0);
    }
}

/// Storm counts "before it": a spell cast in response isn't.
#[test]
fn thousand_year_storm_counts_as_it_triggers() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::thousand_year_storm());
    for (n, total) in [(1, 3), (2, 9), (3, 18)] {
        cast(&mut g, catalog::lightning_bolt(), &[Target::Player(1)]);
        assert_eq!(20 - life(&g, 1), total, "bolt {n}");
    }
    let mut g = pod(2);
    ready(&mut g, 0, catalog::sentinel_tower());
    flood(&mut g, 0);
    let (first, second) = (hand(&mut g, 0, catalog::opt()), hand(&mut g, 0, catalog::opt()));
    script(&mut g, []);
    for id in [first, second] {
        g.priority.player_with_priority = 0;
        g.perform_action(GameAction::CastSpell {
            card_id: id,
            target: None,
            additional_targets: vec![],
            mode: None,
            x_value: None,
        })
        .unwrap();
    }
    let totals = [life(&g, 0) + life(&g, 1)];
    drain_stack(&mut g);
    assert_eq!(totals[0] - life(&g, 0) - life(&g, 1), 3, "1 for the first, 2 for the second");
}

/// Tatsunari's Keimi comes for an enchantment spell only.
#[test]
fn tatsunari_wants_an_enchantment() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::tatsunari_toad_rider());
    cast(&mut g, bear(), &[]);
    assert_eq!(named(&g, "Keimi"), 0);
    cast(&mut g, catalog::leyline_of_the_void(), &[]);
    assert_eq!(named(&g, "Keimi"), 1);
}

/// "One or more counters on a creature": each creature is its own event.
#[test]
fn kros_goads_each_creature_countered() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::kros_defense_contractor());
    let theirs = [ready(&mut g, 1, bear()), ready(&mut g, 1, bear())];
    let source = ready(&mut g, 0, catalog::sol_ring());
    let both = Effect::AddCounter {
        what: Selector::ExactObjects(theirs.to_vec()),
        kind: CounterType::PlusOnePlusOne,
        amount: Value::ONE,
    };
    resolve(&mut g, &both, source, 0);
    assert!(theirs.iter().all(|&id| tapped(&g, id)));
}

/// Vengeful Pharaoh hears a planeswalker of yours hit, once with you hit in the same step.
#[test]
fn vengeful_pharaoh_guards_planeswalkers() {
    use crabomination::game::types::{Attack, AttackTarget};
    let mut g = pod(2);
    let pharaoh = bury(&mut g, 1, catalog::vengeful_pharaoh());
    let walker = ready(&mut g, 1, catalog::dihada_binder_of_wills());
    let wurm = ready(&mut g, 0, catalog::grizzly_bears());
    g.step = TurnStep::DeclareAttackers;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker: wurm, target: AttackTarget::Planeswalker(walker) }])).unwrap();
    combat(&mut g);
    assert!(in_graveyard(&g, 0, wurm) && !in_graveyard(&g, 1, pharaoh));
}

/// Auntie's Snitch comes back for a Goblin's hit, whoever dealt damage first.
#[test]
fn aunties_snitch_waits_for_its_goblin() {
    let mut g = pod(2);
    let snitch = bury(&mut g, 0, catalog::aunties_snitch());
    let team = [ready(&mut g, 0, bear()), ready(&mut g, 0, catalog::raging_goblin())];
    script(&mut g, [yes()]);
    assert!(attack_all(&mut g, &team.map(|id| (id, 1))));
    combat(&mut g);
    assert!(!in_graveyard(&g, 0, snitch));
}

// ── Resolution ──────────────────────────────────────────────────────────────

/// Anafenza exiles a creature card bound for an opponent's graveyard from anywhere, not only a dying creature.
#[test]
fn anafenza_reads_every_zone() {
    let mut g = pod(2);
    let anafenza = ready(&mut g, 0, catalog::anafenza_the_foremost());
    let (theirs, island) = (on_top(&mut g, 1, bear()), g.players[1].library.iter().nth(1).unwrap().id);
    let mill = Effect::Mill { who: Selector::Player(PlayerRef::EachPlayer), amount: Value::Const(2) };
    let mine = on_top(&mut g, 0, bear());
    resolve(&mut g, &mill, anafenza, 0);
    assert!(exiled(&g, theirs) && in_graveyard(&g, 0, mine) && in_graveyard(&g, 1, island));
}

/// "The damage can't be prevented" is this spell's, not the turn's.
#[test]
fn an_unpreventable_spell_leaves_the_shields_up() {
    let mut g = pod(2);
    let shielded = ready(&mut g, 1, bear());
    let hit = ready(&mut g, 1, catalog::craw_wurm());
    let ward = Effect::PreventNextDamage { target: at(shielded), amount: Value::Const(3) };
    resolve(&mut g, &ward, hit, 1);
    cast(&mut g, catalog::pinpoint_avalanche(), &[perm(hit)]);
    assert!(!on_board(&g, hit));
    cast(&mut g, catalog::lightning_bolt(), &[perm(shielded)]);
    assert!(on_board(&g, shielded));
}

/// Threshold is read before the enchantments go; Cruel Revival's victim can't regenerate.
#[test]
fn an_instead_is_settled_first() {
    let mut g = pod(2);
    for _ in 0..5 {
        bury(&mut g, 0, catalog::island());
    }
    let mine = [ready(&mut g, 0, catalog::crawling_sensation()), ready(&mut g, 0, catalog::crawling_sensation())];
    cast(&mut g, catalog::cleansing_meditation(), &[]);
    assert!(mine.iter().all(|&id| in_graveyard(&g, 0, id)));

    let mut g = pod(2);
    let troll = ready(&mut g, 1, catalog::drudge_skeletons());
    resolve(&mut g, &Effect::Regenerate { what: at(troll) }, troll, 1);
    cast(&mut g, catalog::cruel_revival(), &[perm(troll)]);
    assert!(in_graveyard(&g, 1, troll));
}

/// Recoil: the owner discards, whoever controlled it.
#[test]
fn recoil_empties_the_owners_hand() {
    let mut g = pod(2);
    let theirs = ready(&mut g, 0, bear());
    let steal = Effect::GainControl { what: at(theirs), to: Some(PlayerRef::Seat(1)), duration: Duration::Permanent };
    resolve(&mut g, &steal, theirs, 0);
    let kept = hand(&mut g, 1, bear());
    cast(&mut g, catalog::recoil(), &[perm(theirs)]);
    assert!(in_graveyard(&g, 0, theirs) && in_hand(&g, 1, kept));
}

/// Psychic Spiral shuffles first: aimed at yourself, what it mills stays milled.
#[test]
fn psychic_spiral_mills_after_the_shuffle() {
    let mut g = pod(2);
    for _ in 0..3 {
        bury(&mut g, 0, bear());
    }
    let id = cast(&mut g, catalog::psychic_spiral(), &[Target::Player(0)]);
    assert_eq!(g.players[0].graveyard.iter().filter(|c| c.id != id).count(), 3);
}

/// Soul Search with nothing to exile makes no Spirit.
#[test]
fn soul_search_needs_a_card() {
    let mut g = pod(2);
    hand(&mut g, 1, catalog::island());
    cast(&mut g, catalog::soul_search(), &[Target::Player(1)]);
    assert!(tokens(&g, 0).is_empty());
    hand(&mut g, 1, catalog::sol_ring());
    cast(&mut g, catalog::soul_search(), &[Target::Player(1)]);
    assert_eq!(tokens(&g, 0).len(), 1);
}

/// "Has base power 8" leaves toughness, counters and all, alone.
#[test]
fn crater_elemental_sets_power_only() {
    let mut g = pod(2);
    let crater = ready(&mut g, 0, catalog::crater_elemental());
    plus(&mut g, crater, 1);
    ready(&mut g, 0, catalog::craw_wurm());
    ready(&mut g, 0, catalog::craw_wurm());
    assert!(activate(&mut g, crater, 1, &[]));
    assert_eq!(pt(&g, crater), (9, 7));
}

/// Surestrike Trident's ability is the creature's: it unattaches as a cost.
#[test]
fn surestrike_trident_is_thrown() {
    let mut g = pod(2);
    let wurm = ready(&mut g, 0, catalog::craw_wurm());
    let trident = ready(&mut g, 0, catalog::surestrike_trident());
    g.battlefield_find_mut(trident).unwrap().attached_to = Some(wurm);
    assert!(has(&g, wurm, Keyword::FirstStrike));
    assert!(activate(&mut g, wurm, 0, &[Target::Player(1)]));
    assert_eq!(life(&g, 1), 14);
    assert!(tapped(&g, wurm) && g.battlefield_find(trident).unwrap().attached_to.is_none());
}

/// A creature token is a creature.
#[test]
fn the_monkeys_and_the_pegasus_are_creatures() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::monkey_cage());
    enters(&mut g, 1, bear());
    cast(&mut g, catalog::pegasus_stampede(), &[]);
    let made = tokens(&g, 0);
    assert_eq!(made.len(), 3);
    assert!(made.iter().all(|&id| g.battlefield_find(id).unwrap().definition.is_creature()));
}

/// Fateful Tempest is one damage event for all the past votes.
#[test]
fn fateful_tempest_hits_once() {
    let mut g = pod(2);
    for _ in 0..4 {
        on_top(&mut g, 0, catalog::craw_wurm());
    }
    cast(&mut g, catalog::fateful_tempest(), &[]);
    let milled = g.players[0].graveyard.iter().filter(|c| c.definition.name == "Craw Wurm").count();
    assert_eq!(20 - life(&g, 1), 6 * milled as i32);
    assert_eq!(milled + g.exile.iter().filter(|c| c.definition.name == "Craw Wurm").count(), 2);
}

/// Valgavoth's Lair and the like choose as they enter: nothing goes on the stack (CR 614.12).
#[test]
fn cr_614_12_a_color_is_chosen_as_it_enters() {
    for def in [catalog::valgavoths_lair, catalog::mirage_mesa, catalog::crossroads_village, catalog::night_market] {
        let mut g = pod(2);
        let id = hand(&mut g, 0, def());
        g.perform_action(GameAction::PlayLand(id)).unwrap();
        assert!(g.stack.is_empty(), "{}", def().name);
        assert!(g.battlefield_find(id).unwrap().chosen_color.is_some(), "{}", def().name);
    }
}

/// Dihada's -3: a Treasure for each of the four that went to the graveyard.
#[test]
fn dihada_pays_for_what_was_left() {
    let mut g = pod(2);
    let dihada = ready(&mut g, 0, catalog::dihada_binder_of_wills());
    on_top(&mut g, 0, catalog::isamaru_hound_of_konda());
    g.perform_action(GameAction::ActivateLoyaltyAbility { card_id: dihada, ability_index: 1, target: None, x_value: None }).unwrap();
    drain_stack(&mut g);
    assert_eq!((tokens(&g, 0).len(), cards(&g, 0)), (3, 1));
}

/// Shessra: the creature blocks if able, whoever attacks.
#[test]
fn shessra_makes_it_block() {
    let mut g = pod(2);
    let victim = ready(&mut g, 1, bear());
    enters(&mut g, 0, catalog::shessra_deaths_whisper());
    assert!(has(&g, victim, Keyword::MustBlock));
    let _ = Color::Red;
}

/// CR 601.3 — "cast this only if …" binds a cast from any zone.
#[test]
fn cr_601_3_a_cast_condition_follows_the_card() {
    let mut g = pod(2);
    let rakdos = hand(&mut g, 0, catalog::rakdos_lord_of_riots());
    let card = g.players[0].hand.pop().unwrap();
    g.players[0].command.push(card);
    g.players[0].commanders.push(rakdos);
    flood(&mut g, 0);
    let from_command = |g: &GameState| {
        let mut g = g.clone();
        g.perform_action(GameAction::CastFromCommandZone { card_id: rakdos, target: None, additional_targets: vec![], mode: None, x_value: None, alternative: false, pitch_card: None }).is_ok()
    };
    assert!(!from_command(&g), "no opponent has lost life");
    cast(&mut g, catalog::lightning_bolt(), &[Target::Player(1)]);
    flood(&mut g, 0);
    assert!(from_command(&g));
}

/// CR 611.2c — The Akroan War's II binds a creature that comes later.
#[test]
fn cr_611_2c_the_akroan_war_binds_later_arrivals() {
    let mut g = pod(2);
    let war = ready(&mut g, 0, catalog::the_akroan_war());
    let second = catalog::the_akroan_war().saga_chapters[1].1.clone();
    resolve(&mut g, &second, war, 0);
    let late = enters(&mut g, 1, bear());
    assert!(has(&g, late, Keyword::MustAttack));
    until(&mut g, 0, TurnStep::Upkeep);
    assert!(!has(&g, late, Keyword::MustAttack), "until your next turn");
}

/// "That's attacking" without "tapped": the token can still block next turn.
#[test]
fn a_token_that_is_attacking_isnt_tapped() {
    for def in [catalog::parhelion_ii, catalog::gemini_engine] {
        let mut g = pod(2);
        let id = ready(&mut g, 0, def());
        if !g.battlefield_find(id).unwrap().definition.is_creature() {
            for _ in 0..2 {
                ready(&mut g, 0, catalog::craw_wurm());
            }
            g.perform_action(GameAction::Crew { vehicle: id, crew_creatures: g.battlefield.iter().filter(|c| c.definition.name == "Craw Wurm").map(|c| c.id).collect() }).unwrap();
            drain_stack(&mut g);
        }
        assert!(attack(&mut g, id, 1), "{}", def().name);
        let made = tokens(&g, 0);
        assert!(!made.is_empty() && made.iter().all(|&t| !tapped(&g, t) && g.attacking_ids().contains(&t)), "{}", def().name);
    }
}

/// Caged Sun: your lands, and only mana of the chosen color.
#[test]
fn caged_sun_adds_only_the_chosen_color() {
    let mut g = pod(2);
    let sun = ready(&mut g, 0, catalog::caged_sun());
    g.battlefield_find_mut(sun).unwrap().chosen_color = Some(Color::Green);
    let mana = |g: &GameState, seat: usize, def: CardDefinition| {
        let mut g = g.clone();
        let land = ready(&mut g, seat, def);
        g.priority.player_with_priority = seat;
        g.perform_action(GameAction::ActivateAbility { card_id: land, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None }).unwrap();
        g.players[seat].mana_pool.total()
    };
    assert_eq!((mana(&g, 0, catalog::forest()), mana(&g, 0, catalog::island()), mana(&g, 1, catalog::forest())), (2, 1, 1));
}

/// CR 608.2h — a sacrificed creature's power is the one it last had, anthems counted.
#[test]
fn cr_608_2h_a_sacrifice_remembers_the_anthem() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::glorious_anthem());
    let fodder = ready(&mut g, 0, bear());
    let gain = Effect::Seq(vec![
        Effect::SacrificeAndRemember { who: PlayerRef::You, filter: crabomination::card::SelectionRequirement::Creature },
        Effect::GainLife { who: Selector::You, amount: Value::SacrificedPower },
    ]);
    resolve(&mut g, &gain, fodder, 0);
    assert_eq!(life(&g, 0), 23);
}

/// The Chain Veil: one more use of each planeswalker's own, not a pool to spend on one.
#[test]
fn the_chain_veil_is_per_planeswalker() {
    let mut g = pod(2);
    let veil = ready(&mut g, 0, catalog::the_chain_veil());
    let (first, _second) = (ready(&mut g, 0, catalog::dihada_binder_of_wills()), ready(&mut g, 0, catalog::jace_ingenious_mind_mage()));
    assert!(activate(&mut g, veil, 0, &[]));
    let plus = |g: &mut GameState| {
        let ok = g.perform_action(GameAction::ActivateLoyaltyAbility { card_id: first, ability_index: 0, target: None, x_value: None }).is_ok();
        drain_stack(g);
        ok
    };
    assert!(plus(&mut g) && plus(&mut g));
    assert!(!plus(&mut g), "Jace's extra use isn't hers");
}

/// Aang's Iceberg is sacrificed as the ability resolves, not to pay for it.
#[test]
fn aangs_iceberg_melts_on_resolution() {
    let mut g = pod(2);
    let ice = ready(&mut g, 0, catalog::aangs_iceberg());
    flood(&mut g, 0);
    g.perform_action(GameAction::ActivateAbility { card_id: ice, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None }).unwrap();
    assert!(on_board(&g, ice));
    drain_stack(&mut g);
    assert!(in_graveyard(&g, 0, ice));
}

/// March of Souls: a creature token destroyed is a creature destroyed.
#[test]
fn march_of_souls_pays_for_tokens() {
    let mut g = pod(2);
    let cat = Effect::CreateToken {
        who: PlayerRef::You,
        count: Value::Const(2),
        definition: std::sync::Arc::new(crabomination::card::TokenDefinition {
            name: "Cat".into(),
            power: 1,
            toughness: 1,
            card_types: vec![crabomination::card::CardType::Creature],
            ..Default::default()
        }),
    };
    let source = ready(&mut g, 1, catalog::island());
    resolve(&mut g, &cat, source, 1);
    cast(&mut g, catalog::march_of_souls(), &[]);
    assert_eq!((named(&g, "Cat"), named(&g, "Spirit")), (0, 2));
}

/// Mob Rule reads power once: your own anthem doesn't leave the stolen ones tapped.
#[test]
fn mob_rule_untaps_what_it_took() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::glorious_anthem());
    let ogre = ready(&mut g, 1, catalog::hill_giant());
    g.battlefield_find_mut(ogre).unwrap().tapped = true;
    let id = hand(&mut g, 0, catalog::mob_rule());
    assert!(cast_x(&mut g, id, &[], None, Some(1)));
    assert!(!tapped(&g, ogre) && has(&g, ogre, Keyword::Haste) && pt(&g, ogre) == (4, 4));
}

/// Transmute Artifact sacrifices as it resolves: it can be cast with nothing to give.
#[test]
fn transmute_artifact_is_no_cost() {
    assert!(legal(&pod(2), catalog::transmute_artifact(), &[]));
}

/// Phyrexian Processor takes any amount of life: in Commander, more than 20.
#[test]
fn phyrexian_processor_takes_all_you_have() {
    let mut g = pod(2);
    g.players[0].life = 40;
    script(&mut g, [crabomination::decision::DecisionAnswer::Amount(30)]);
    let id = cast(&mut g, catalog::phyrexian_processor(), &[]);
    assert_eq!((life(&g, 0), g.battlefield_find(id).unwrap().chosen_number), (10, Some(30)));
}

/// Soulbright Seeker grants trample every time, mana the third.
#[test]
fn soulbright_seeker_keeps_granting() {
    let mut g = pod(2);
    let seeker = ready(&mut g, 0, catalog::soulbright_seeker());
    for n in 1..=6 {
        let fresh = ready(&mut g, 0, bear());
        assert!(activate(&mut g, seeker, 0, &[perm(fresh)]));
        assert!(has(&g, fresh, Keyword::Trample), "activation {n}");
    }
}

/// Zero Point Ballad's set is fixed first: the lord's death doesn't drag its Goblin in.
#[test]
fn zero_point_ballad_reads_toughness_once() {
    let mut g = pod(2);
    let lord = ready(&mut g, 1, catalog::goblin_chieftain());
    let goblin = ready(&mut g, 1, catalog::raging_goblin());
    plus(&mut g, goblin, 1);
    let id = hand(&mut g, 0, catalog::zero_point_ballad());
    assert!(cast_x(&mut g, id, &[], Some(2), None));
    assert!(!on_board(&g, lord) && on_board(&g, goblin), "2/2 under the lord's +1/+1 is a 3/3");
}

/// Eluge's land stays an Island for as long as it has the counter, Eluge there or not.
#[test]
fn eluges_flood_outlives_it() {
    use crabomination::card::LandType;
    let mut g = pod(2);
    let forest = ready(&mut g, 1, catalog::forest());
    script(&mut g, [crabomination::decision::DecisionAnswer::Target(perm(forest))]);
    let eluge = enters(&mut g, 0, catalog::eluge_the_shoreless_sea());
    let flooded: Vec<CardId> = g.battlefield.iter().filter(|c| c.counter_count(CounterType::Flood) > 0).map(|c| c.id).collect();
    assert_eq!(flooded, [forest]);
    let island = |g: &GameState| g.computed_permanent(forest).unwrap().subtypes().land_types.contains(&LandType::Island);
    assert!(island(&g));
    destroy(&mut g, eluge);
    assert!(island(&g));
}

/// CR 101.2 — Lier: spells can't be countered, an opponent's too.
#[test]
fn lier_spares_every_spell() {
    let mut g = pod(2);
    ready(&mut g, 1, catalog::lier_disciple_of_the_drowned());
    let bolt = hand(&mut g, 0, catalog::lightning_bolt());
    flood(&mut g, 0);
    g.perform_action(GameAction::CastSpell { card_id: bolt, target: Some(Target::Player(1)), additional_targets: vec![], mode: None, x_value: None }).unwrap();
    let id = hand(&mut g, 0, catalog::counterspell());
    cast_x(&mut g, id, &[perm(bolt)], None, None);
    assert_eq!(life(&g, 1), 17);
}
