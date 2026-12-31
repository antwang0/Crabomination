//! The planes and phenomena of OPCA, MOC and WHO (`catalog::sets::planes_*`)
//! and what they need of CR 311 / 312 / 901.

use super::cmdr_kit::*;
use crabomination::card::{ArtifactSubtype, CardDefinition, CardId, CardType, CounterType, CreatureType, Keyword};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::game::types::{AttackTarget, GameAction, PlanarFace, Target, TurnStep};
use crabomination::game::{GameState, drain_stack};
use crabomination::mana::Color;

fn settle(g: &mut GameState) {
    let ev = g.check_state_based_actions();
    g.dispatch_triggers_for_events(&ev);
    drain_stack(g);
}

/// `n` seats; seat 0's planar deck holds `planes`, the first of them face up.
/// Everyone brought a deck (CR 901.3), so each turn's player is the controller.
fn on(n: usize, planes: Vec<CardDefinition>) -> GameState {
    let mut g = pod(n);
    for seat in 1..n {
        g.seat_planar_deck(seat, vec![catalog::krosa()]);
    }
    g.seat_planar_deck(0, planes);
    g.set_starting_plane(0);
    g
}

fn chaos(g: &mut GameState) {
    g.chaos_ensues(0);
    drain_stack(g);
    settle(g);
}

fn walk(g: &mut GameState) {
    g.planeswalk(0);
    drain_stack(g);
    settle(g);
}

/// Seat 0 planeswalks to `plane`.
fn arrive(n: usize, plane: CardDefinition) -> GameState {
    let mut g = on(n, vec![catalog::krosa(), plane]);
    walk(&mut g);
    g
}

fn up(g: &GameState) -> Vec<&'static str> {
    g.players.iter().flat_map(|p| p.command.iter()).filter(|c| c.definition.is_plane()).map(|c| c.definition.name).collect()
}

fn here(g: &GameState) -> CardId {
    g.face_up_planes()[0]
}

fn counters_here(g: &GameState, kind: CounterType) -> u32 {
    let id = here(g);
    g.players.iter().flat_map(|p| p.command.iter()).find(|c| c.id == id).map_or(0, |c| c.counter_count(kind))
}

/// Whether `seat` may activate the first ability of `id`, off a full pool.
fn activatable(g: &GameState, seat: usize, id: CardId) -> bool {
    let mut g = g.clone();
    flood(&mut g, seat);
    g.priority.player_with_priority = seat;
    let host = ready(&mut g, seat, bear());
    [None, Some(perm(host))].into_iter().any(|target| {
        g.would_accept(GameAction::ActivateAbility { card_id: id, ability_index: 0, target, additional_targets: vec![], mode: None, x_value: None })
    })
}

fn bear() -> CardDefinition {
    catalog::grizzly_bears()
}

fn roll(g: &mut GameState, face: PlanarFace) {
    let die = match face {
        PlanarFace::Planeswalker => 1,
        PlanarFace::Chaos => 2,
        PlanarFace::Blank => 5,
    };
    script(g, [DecisionAnswer::DieRoll(die)]);
    flood(g, 0);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::RollPlanarDie).expect("roll");
    drain_stack(g);
    settle(g);
}

// ── the rules ───────────────────────────────────────────────────────────────

/// CR 311.5 / 901.6: "you" on a face-up plane is whoever's turn it is.
#[test]
fn cr_311_5_the_planar_controller_changes_with_the_turn() {
    let mut g = on(2, vec![catalog::the_cave_of_skulls()]);
    let (mine, theirs) = (bury(&mut g, 0, bear()), bury(&mut g, 1, bear()));
    assert!(activatable(&g, 0, mine) && !activatable(&g, 1, theirs));
    until(&mut g, 1, TurnStep::PreCombatMain);
    assert!(!activatable(&g, 0, mine) && activatable(&g, 1, theirs));
}

/// CR 901.7: a face-up plane hears combat damage from the command zone.
#[test]
fn cr_901_7_a_plane_hears_combat_damage() {
    let mut g = on(2, vec![catalog::undercity_reaches()]);
    let b = ready(&mut g, 0, bear());
    script(&mut g, [yes()]);
    assert!(attack(&mut g, b, 1));
    combat(&mut g);
    assert_eq!(cards(&g, 0), 1, "a card for the hit");

    // "Whenever one or more creatures you control": one Treasure for two hits.
    let mut g = on(2, vec![catalog::kerblam_warehouse()]);
    let two = [0, 1].map(|_| ready(&mut g, 0, bear()));
    assert!(attack_all(&mut g, &two.map(|b| (b, 1))));
    combat(&mut g);
    assert_eq!(named(&g, "Treasure"), 1);
}

/// CR 311.2: two planes may be face up at once, and each has its say.
#[test]
fn several_planes_at_once() {
    let planes = vec![catalog::krosa(), catalog::spatial_merging(), catalog::sokenzan(), catalog::jund(), catalog::naya()];
    let mut g = on(2, planes);
    let b = ready(&mut g, 1, bear());
    walk(&mut g);
    assert_eq!(up(&g), ["Sokenzan", "Jund"]);
    assert_eq!(pt(&g, b), (3, 3), "Sokenzan's, and no longer Krosa's");
    chaos(&mut g);
    assert_eq!(named(&g, "Goblin"), 2);
    // Both leave together.
    walk(&mut g);
    assert_eq!(up(&g), ["Naya"]);

    // Norn's Seedcore adds one without leaving.
    let g = arrive(2, catalog::norns_seedcore());
    assert_eq!(up(&g), ["Norn's Seedcore", "Krosa"], "chaos on arrival");
}

/// "Until a player planeswalks": Agyrem, Eloren Wilds, Celestine Reef, Chaotic Aether.
#[test]
fn until_a_player_planeswalks() {
    let mut g = on(2, vec![catalog::agyrem(), catalog::jund(), catalog::krosa()]);
    let b = ready(&mut g, 1, bear());
    chaos(&mut g);
    until(&mut g, 1, TurnStep::DeclareAttackers);
    assert!(!attack(&mut g, b, 0), "nobody attacks you");
    // It outlasts the turn of the player it guards.
    until(&mut g, 0, TurnStep::PreCombatMain);
    until(&mut g, 1, TurnStep::DeclareAttackers);
    assert!(!attack(&mut g, b, 0));
    walk(&mut g);
    assert!(attack(&mut g, b, 0));

    let mut g = on(2, vec![catalog::eloren_wilds(), catalog::jund()]);
    g.chaos_ensues(0);
    drain_stack(&mut g);
    let silenced: Vec<bool> = g.players.iter().map(|p| p.silenced_this_turn).collect();
    assert_eq!(silenced.iter().filter(|s| **s).count(), 1, "one target player");
    until(&mut g, 1, TurnStep::PreCombatMain);
    assert_eq!(silenced, g.players.iter().map(|p| p.silenced_this_turn).collect::<Vec<_>>(), "past the turn");
    walk(&mut g);
    assert!(g.players.iter().all(|p| !p.silenced_this_turn));

    let mut g = on(2, vec![catalog::celestine_reef(), catalog::jund()]);
    chaos(&mut g);
    g.players[0].life = 0;
    settle(&mut g);
    assert!(g.players[0].is_alive() && g.player_cant_win_game(1));
    walk(&mut g);
    assert!(!g.players[0].is_alive(), "the Reef no longer holds");
}

#[test]
fn what_the_planar_die_means() {
    // Chaotic Aether: a blank is chaos until somebody planeswalks.
    let mut g = on(2, vec![catalog::krosa(), catalog::chaotic_aether(), catalog::jund(), catalog::naya()]);
    walk(&mut g);
    assert_eq!(up(&g), ["Jund"], "the phenomenon moved on, its effect with it gone");
    roll(&mut g, PlanarFace::Blank);
    assert_eq!(named(&g, "Goblin"), 2, "leaving a phenomenon ends nothing");
    walk(&mut g);
    roll(&mut g, PlanarFace::Blank);
    assert_eq!(named(&g, "Goblin"), 2);

    // Fixed Point in Time: nobody rolls their way out.
    let mut g = on(2, vec![catalog::krosa(), catalog::fixed_point_in_time(), catalog::jund()]);
    walk(&mut g);
    roll(&mut g, PlanarFace::Planeswalker);
    assert_eq!((up(&g), named(&g, "Goblin")), (vec!["Jund"], 2));
    until(&mut g, 0, TurnStep::PreCombatMain);
    until(&mut g, 1, TurnStep::PreCombatMain);
    until(&mut g, 0, TurnStep::PreCombatMain);
    roll(&mut g, PlanarFace::Planeswalker);
    assert_ne!(up(&g), ["Jund"], "your next turn came");
}

#[test]
fn whenever_you_roll_the_planar_die() {
    let mut g = on(2, vec![catalog::stairs_to_infinity()]);
    roll(&mut g, PlanarFace::Blank);
    assert_eq!(cards(&g, 0), 1);
    let mut g = on(2, vec![catalog::the_drum_mining_facility()]);
    let b = ready(&mut g, 0, bear());
    roll(&mut g, PlanarFace::Blank);
    assert!(pt(&g, b) == (3, 3) && has(&g, b, Keyword::Haste));
    let mut g = on(2, vec![catalog::ten_wizards_mountain()]);
    let b = ready(&mut g, 0, bear());
    roll(&mut g, PlanarFace::Blank);
    assert_eq!(count(&g, b, CounterType::PlusOnePlusOne), 1);
    // Pompeii hears blanks only.
    let mut g = arrive(2, catalog::pompeii());
    assert_eq!(counters_here(&g, CounterType::Eruption), 1);
    roll(&mut g, PlanarFace::Blank);
    assert_eq!(counters_here(&g, CounterType::Eruption), 2);
    // A die that isn't the planar die is no such roll.
    let mut g = on(2, vec![catalog::stairs_to_infinity()]);
    let die = crabomination::effect::Effect::RollDie { sides: 6, count: crabomination::effect::Value::ONE, modifier: crabomination::effect::Value::ZERO, reroll_at_most: 0, ignore_lowest: 0, results: vec![], on_doubles: None };
    let src = here(&g);
    resolve(&mut g, &die, src, 0);
    assert_eq!(cards(&g, 0), 0);
}

#[test]
fn the_planar_deck_itself() {
    // Interplanar Tunnel: the plane you pick is next.
    let planes = vec![
        catalog::krosa(),
        catalog::interplanar_tunnel(),
        catalog::jund(),
        catalog::naya(),
        catalog::esper(),
        catalog::bant(),
        catalog::grixis(),
    ];
    let mut g = on(2, planes);
    script(&mut g, [DecisionAnswer::Amount(3)]);
    walk(&mut g);
    assert_eq!(up(&g), ["Bant"]);

    // Pools of Becoming: the next three planes' chaos, and they go to the bottom.
    let mut g = on(2, vec![catalog::pools_of_becoming(), catalog::jund(), catalog::mutual_epiphany(), catalog::paliano(), catalog::krosa()]);
    chaos(&mut g);
    assert_eq!((named(&g, "Goblin"), named(&g, "Assassin")), (2, 1));
    assert_eq!(g.players[0].planar_deck[0].definition.name, "Krosa");

    // Saulvinia: one plane's, past a phenomenon.
    let mut g = on(2, vec![catalog::the_fertile_lands_of_saulvinia(), catalog::mutual_epiphany(), catalog::jund(), catalog::krosa()]);
    chaos(&mut g);
    assert_eq!((named(&g, "Goblin"), up(&g)), (2, vec!["The Fertile Lands of Saulvinia"]));

    // Stairs to Infinity: a plane you don't want goes to the bottom.
    let mut g = on(2, vec![catalog::stairs_to_infinity(), catalog::jund(), catalog::krosa()]);
    script(&mut g, [DecisionAnswer::Amount(1)]);
    chaos(&mut g);
    assert_eq!(g.players[0].planar_deck[0].definition.name, "Krosa");
}

// ── statics from the command zone ───────────────────────────────────────────

#[test]
fn what_everyone_may_do() {
    // Akoum: enchantments at instant speed, for the other player too.
    let mut g = on(2, vec![catalog::akoum()]);
    let aura = hand(&mut g, 1, catalog::glorious_anthem());
    flood(&mut g, 1);
    g.priority.player_with_priority = 1;
    let act = GameAction::CastSpell { card_id: aura, target: None, additional_targets: vec![], mode: None, x_value: None };
    assert!(g.would_accept(act));

    // Otaria: flashback in every graveyard; Trail of the Mage-Rings, Lake Silencio and Ood Sphere likewise.
    let mut g = on(2, vec![catalog::otaria()]);
    for seat in [0, 1] {
        let bolt = bury(&mut g, seat, catalog::lightning_bolt());
        let card = g.players[seat].graveyard.iter().find(|c| c.id == bolt).unwrap().clone();
        assert!(g.graveyard_flashback_grant(seat, &card).is_some());
    }
    // Lux Foundation Library: no maximum hand size for anyone.
    let g = on(2, vec![catalog::the_lux_foundation_library()]);
    assert!((0..2).all(|s| g.effective_max_hand_size(s).is_none()));
    // Naya: lands for the player whose turn it is.
    let g = on(2, vec![catalog::naya()]);
    assert!(g.max_lands_per_turn(0) > 100 && g.max_lands_per_turn(1) == 1);
}

#[test]
fn cheaper_spells() {
    let table = [
        (catalog::esper(), catalog::sol_ring(), 0),
        (catalog::turri_island(), catalog::hill_giant(), 2),
        (catalog::feeding_grounds(), catalog::hill_giant(), 3),
        (catalog::feeding_grounds(), catalog::grizzly_bears(), 1),
    ];
    for (plane, spell, mana) in table {
        let name = (plane.name, spell.name);
        let mut g = on(2, vec![plane]);
        let card = hand(&mut g, 0, spell);
        let total = |g: &GameState| g.players[0].mana_pool.total();
        flood(&mut g, 0);
        g.priority.player_with_priority = 0;
        let before = total(&g);
        let act = GameAction::CastSpell { card_id: card, target: None, additional_targets: vec![], mode: None, x_value: None };
        g.perform_action(act).expect(name.0);
        assert_eq!(before - total(&g), mana, "{name:?}");
    }
}

#[test]
fn single_combat() {
    let mut g = on(2, vec![catalog::astral_arena()]);
    let two = [0, 1].map(|_| ready(&mut g, 0, bear()));
    assert!(!attack_all(&mut g, &two.map(|b| (b, 1))));
    assert!(attack(&mut g, two[0], 1));
    // Celestine Reef: only fliers and islandwalkers.
    let mut g = on(2, vec![catalog::celestine_reef()]);
    let (b, bird) = (ready(&mut g, 0, bear()), ready(&mut g, 0, catalog::birds_of_paradise()));
    assert!(!attack(&mut g, b, 1));
    assert!(attack(&mut g, bird, 1));
}

#[test]
fn bant_and_exalted() {
    let mut g = on(2, vec![catalog::bant()]);
    let [a, b] = [0, 1].map(|_| ready(&mut g, 0, bear()));
    chaos(&mut g);
    let holy = [a, b].into_iter().find(|c| count(&g, *c, CounterType::Divinity) == 1).expect("a green creature");
    assert!(has(&g, holy, Keyword::Indestructible));
    assert!(attack(&mut g, a, 1));
    drain_stack(&mut g);
    assert_eq!(pt(&g, a), (4, 4), "exalted twice: both have it");
}

#[test]
fn velis_vel_counts_kin() {
    let mut g = on(2, vec![catalog::velis_vel()]);
    let (a, _) = (ready(&mut g, 0, bear()), ready(&mut g, 1, bear()));
    let giant = ready(&mut g, 0, catalog::hill_giant());
    assert_eq!((pt(&g, a), pt(&g, giant)), ((3, 3), (3, 3)));
    chaos(&mut g);
    assert!([a, giant].iter().any(|c| pt(&g, *c).0 > 3) || g.battlefield.iter().any(|c| has(&g, c.id, Keyword::Changeling)));
}

#[test]
fn mana_doubles() {
    let tap = |g: &mut GameState, id| {
        let act = GameAction::ActivateAbility { card_id: id, ability_index: 0, target: None, additional_targets: vec![], mode: None, x_value: None };
        g.perform_action(act).expect("tap");
        drain_stack(g);
    };
    // Eloren Wilds: any permanent; Saulvinia: lands only.
    for (plane, from_creature) in [(catalog::eloren_wilds(), 2), (catalog::the_fertile_lands_of_saulvinia(), 1)] {
        let mut g = on(2, vec![plane]);
        let (land, elf) = (ready(&mut g, 0, catalog::forest()), ready(&mut g, 0, catalog::llanowar_elves()));
        tap(&mut g, land);
        assert_eq!(g.players[0].mana_pool.amount(Color::Green), 2);
        g.players[0].mana_pool = Default::default();
        tap(&mut g, elf);
        assert_eq!(g.players[0].mana_pool.amount(Color::Green), from_creature);
    }
    // Selesnya Loft Gardens: after chaos, your lands, this turn.
    let mut g = on(2, vec![catalog::selesnya_loft_gardens()]);
    let land = ready(&mut g, 0, catalog::forest());
    chaos(&mut g);
    tap(&mut g, land);
    assert_eq!(g.players[0].mana_pool.amount(Color::Green), 2);
}

#[test]
fn selesnya_doubles_tokens_and_counters_for_everyone() {
    let mut g = on(2, vec![catalog::selesnya_loft_gardens()]);
    cast(&mut g, catalog::raise_the_alarm(), &[]);
    assert_eq!(tokens(&g, 0).len(), 4);
    let b = ready(&mut g, 1, bear());
    let put = crabomination::effect::Effect::AddCounter {
        what: crabomination::effect::Selector::Target(0),
        kind: CounterType::PlusOnePlusOne,
        amount: crabomination::effect::Value::ONE,
    };
    let src = here(&g);
    let mut ctx = crabomination::game::effects::EffectContext::for_ability(src, 0, Some(perm(b)));
    ctx.targets = vec![perm(b)].into();
    g.resolve_effect(&put, &ctx).expect("counter");
    assert_eq!(count(&g, b, CounterType::PlusOnePlusOne), 2);
}

#[test]
fn untap_steps() {
    // Horizon Boughs: everything, on everyone's turn.
    let mut g = on(2, vec![catalog::horizon_boughs()]);
    let b = ready(&mut g, 0, bear());
    g.battlefield_find_mut(b).unwrap().tapped = true;
    until(&mut g, 1, TurnStep::Upkeep);
    assert!(!tapped(&g, b));
    // Edge of Malacol: two counters instead, for the creatures of whoever untaps.
    let mut g = on(2, vec![catalog::edge_of_malacol()]);
    let (b, land) = (ready(&mut g, 1, bear()), ready(&mut g, 1, catalog::forest()));
    for id in [b, land] {
        g.battlefield_find_mut(id).unwrap().tapped = true;
    }
    until(&mut g, 1, TurnStep::PreCombatMain);
    assert!(tapped(&g, b) && !tapped(&g, land));
    assert_eq!(count(&g, b, CounterType::PlusOnePlusOne), 2);
}

#[test]
fn damage_that_isnt_dealt() {
    // Kessig: only Werewolves deal combat damage, until chaos makes yours some.
    let mut g = on(2, vec![catalog::kessig()]);
    let b = ready(&mut g, 0, bear());
    assert!(attack(&mut g, b, 1));
    combat(&mut g);
    assert_eq!(life(&g, 1), 20);
    let mut g = on(2, vec![catalog::kessig()]);
    let b = ready(&mut g, 0, bear());
    chaos(&mut g);
    assert!(attack(&mut g, b, 1));
    combat(&mut g);
    assert_eq!(life(&g, 1), 16);
    // The Western Cloud: your creatures shrug it off, and chaos burns the rest.
    let mut g = on(2, vec![catalog::the_western_cloud()]);
    let (mine, theirs) = (ready(&mut g, 0, bear()), ready(&mut g, 1, bear()));
    cast(&mut g, catalog::lightning_bolt(), &[perm(mine)]);
    assert!(on_board(&g, mine));
    chaos(&mut g);
    assert!(on_board(&g, mine) && !on_board(&g, theirs), "three damage each");
    assert!(tokens(&g, 0).iter().all(|t| tapped(&g, *t)));
}

#[test]
fn locks_on_casting() {
    // Prahv: cast or attack.
    let mut g = on(2, vec![catalog::prahv()]);
    let b = ready(&mut g, 0, bear());
    cast(&mut g, catalog::lightning_bolt(), &[Target::Player(1)]);
    assert!(!attack(&mut g, b, 1));
    let mut g = on(2, vec![catalog::prahv()]);
    let b = ready(&mut g, 0, bear());
    assert!(attack(&mut g, b, 1));
    assert!(!legal(&g, catalog::lightning_bolt(), &[Target::Player(1)]));
    // Skybreen: nothing like the top of a library.
    let mut g = on(2, vec![catalog::skybreen()]);
    on_top(&mut g, 1, catalog::hill_giant());
    assert!(!legal(&g, bear(), &[]));
    assert!(legal(&g, catalog::lightning_bolt(), &[Target::Player(1)]));
}

#[test]
fn the_library_tops_of_windriddle_palaces() {
    let mut g = on(2, vec![catalog::windriddle_palaces()]);
    let (mine, theirs) = (on_top(&mut g, 0, catalog::hill_giant()), on_top(&mut g, 1, catalog::lightning_bolt()));
    assert!(cast_x(&mut g, theirs, &[Target::Player(1)], None, None), "off an opponent's library");
    assert_eq!(life(&g, 1), 17);
    assert!(cast_x(&mut g, mine, &[], None, None));
    assert!(on_board(&g, mine));
    chaos(&mut g);
    assert!((0..2).all(|s| !g.players[s].graveyard.is_empty()));
}

// ── cards with abilities they weren't printed with ──────────────────────────

#[test]
fn graveyards_that_work() {
    // Grixis, Naktamun, the Cave of Skulls: unearth, embalm, scavenge at the card's own cost.
    for (plane, blue) in [(catalog::grixis(), true), (catalog::naktamun(), false), (catalog::the_cave_of_skulls(), false)] {
        let name = plane.name;
        let mut g = on(2, vec![plane]);
        let target = ready(&mut g, 0, bear());
        let giant = bury(&mut g, 0, if blue { catalog::hill_giant() } else { bear() });
        flood(&mut g, 0);
        let aim: &[Target] = if name == "The Cave of Skulls" { &[perm(target)] } else { &[] };
        assert!(activate(&mut g, giant, 0, aim), "{name}");
        match name {
            "Grixis" => assert!(on_board(&g, giant) && has(&g, giant, Keyword::Haste)),
            "Naktamun" => assert!(exiled(&g, giant) && tokens(&g, 0).len() == 1),
            _ => assert_eq!(count(&g, target, CounterType::PlusOnePlusOne), 2),
        }
    }
    // Green has no unearth on Grixis.
    let mut g = on(2, vec![catalog::grixis()]);
    let b = bury(&mut g, 0, bear());
    assert!(!activatable(&g, 0, b));
    // Stormcage: escape.
    let mut g = on(2, vec![catalog::stormcage_containment_facility()]);
    let b = bury(&mut g, 0, bear());
    let exile_cards: Vec<CardId> = (0..3).map(|_| bury(&mut g, 0, catalog::forest())).collect();
    flood(&mut g, 0);
    let act = GameAction::CastEscape { card_id: b, exile_cards, target: None, additional_targets: vec![], mode: None, x_value: None };
    assert!(g.would_accept(act));
}

#[test]
fn the_caldaias_blitz_is_three() {
    let mut g = on(2, vec![catalog::the_caldaia()]);
    let wurm = hand(&mut g, 0, catalog::craw_wurm());
    g.players[0].mana_pool.add(Color::Red, 3);
    let act = GameAction::CastSpellAlternative { card_id: wurm, pitch_card: None, target: None, additional_targets: vec![], mode: None, x_value: None };
    g.perform_action(act).expect("blitz");
    drain_stack(&mut g);
    assert!(on_board(&g, wurm) && has(&g, wurm, Keyword::Haste));
    end_step(&mut g, 0);
    drain_stack(&mut g);
    assert_eq!((on_board(&g, wurm), cards(&g, 0)), (false, 1), "sacrificed, for a card");
}

#[test]
fn spells_get_more() {
    // Izzet Steam Maze: a copy for whoever casts.
    let mut g = on(2, vec![catalog::izzet_steam_maze()]);
    cast(&mut g, catalog::lightning_bolt(), &[Target::Player(1)]);
    assert_eq!(life(&g, 1), 14);
    // Lake Silencio: split second.
    let mut g = on(2, vec![catalog::lake_silencio()]);
    let bolt = hand(&mut g, 0, catalog::lightning_bolt());
    flood(&mut g, 0);
    g.perform_action(GameAction::CastSpell { card_id: bolt, target: Some(Target::Player(1)), additional_targets: vec![], mode: None, x_value: None }).expect("cast");
    let reply = hand(&mut g, 1, catalog::lightning_bolt());
    flood(&mut g, 1);
    g.priority.player_with_priority = 1;
    let act = GameAction::CastSpell { card_id: reply, target: Some(Target::Player(0)), additional_targets: vec![], mode: None, x_value: None };
    assert!(!g.would_accept(act));
    // Trail of the Mage-Rings: exiled to rebound.
    let mut g = on(2, vec![catalog::trail_of_the_mage_rings()]);
    let bolt = cast(&mut g, catalog::lightning_bolt(), &[Target::Player(1)]);
    assert!(exiled(&g, bolt));
    // Jund: devour 5.
    let mut g = on(2, vec![catalog::jund()]);
    chaos(&mut g);
    let giant = cast(&mut g, catalog::hill_giant(), &[]);
    assert_eq!((count(&g, giant, CounterType::PlusOnePlusOne), named(&g, "Goblin")), (10, 0));
    // Mirrored Depths: a lost flip counters.
    let mut g = on(2, vec![catalog::mirrored_depths()]);
    script(&mut g, [DecisionAnswer::Bool(false)]);
    cast(&mut g, catalog::lightning_bolt(), &[Target::Player(1)]);
    assert_eq!(life(&g, 1), 20);
    // TARDIS Bay: the first spell worth two cascades.
    let mut g = on(2, vec![catalog::tardis_bay()]);
    on_top(&mut g, 0, catalog::ornithopter());
    script(&mut g, [yes()]);
    cast(&mut g, bear(), &[]);
    assert_eq!(named(&g, "Ornithopter"), 1);
    on_top(&mut g, 0, catalog::ornithopter());
    cast(&mut g, bear(), &[]);
    assert_eq!(named(&g, "Ornithopter"), 1, "only the first");
    // Coal Hill School: a card for the historic.
    let mut g = on(2, vec![catalog::coal_hill_school()]);
    cast(&mut g, catalog::ornithopter(), &[]);
    cast(&mut g, bear(), &[]);
    assert_eq!(cards(&g, 0), 1);
}

#[test]
fn glimmervoid_and_strixhaven_copy() {
    let mut g = on(3, vec![catalog::glimmervoid_basin()]);
    cast(&mut g, catalog::lightning_bolt(), &[Target::Player(1)]);
    assert_eq!([0, 1, 2].map(|s| life(&g, s)), [17, 17, 17], "everyone it could target");
    let b = ready(&mut g, 1, bear());
    script(&mut g, [DecisionAnswer::Target(perm(b))]);
    chaos(&mut g);
    assert_eq!([0, 1, 2].map(|s| tokens(&g, s).len()), [1, 0, 1], "all but its controller");

    let mut g = on(2, vec![catalog::strixhaven()]);
    script(&mut g, [yes()]);
    cast(&mut g, catalog::divination(), &[]);
    assert_eq!((cards(&g, 0), cards(&g, 1)), (4, 2), "a copy each");
}

#[test]
fn foretelling_and_waiting() {
    // Talon Gates: an activated ability from the command zone.
    let mut g = on(2, vec![catalog::talon_gates()]);
    let b = hand(&mut g, 0, bear());
    let gates = here(&g);
    assert!(activate(&mut g, gates, 0, &[]));
    assert!(exiled(&g, b));
    let time = |g: &GameState| g.exile.iter().find(|c| c.id == b).map_or(0, |c| c.counter_count(CounterType::Time));
    assert_eq!(time(&g), 2);
    chaos(&mut g);
    assert!(on_board(&g, b), "two off, and it's cast");
    // Amy's Home.
    let mut g = on(2, vec![catalog::krosa(), catalog::amys_home()]);
    let b = hand(&mut g, 0, bear());
    script(&mut g, [yes(), DecisionAnswer::Cards(vec![b])]);
    walk(&mut g);
    assert_eq!(g.exile.iter().find(|c| c.id == b).map(|c| c.counter_count(CounterType::Time)), Some(2));
    // Singing Towers of Darillium: one foretold card, free.
    let mut g = on(2, vec![catalog::singing_towers_of_darillium()]);
    let wurm = hand(&mut g, 0, catalog::craw_wurm());
    flood(&mut g, 0);
    g.perform_action(GameAction::Foretell { card_id: wurm }).expect("foretell");
    chaos(&mut g);
    g.players[0].mana_pool = Default::default();
    let act = GameAction::CastFromZoneWithoutPaying { card_id: wurm, target: None, additional_targets: vec![], mode: None, x_value: None };
    g.perform_action(act).expect("free");
    drain_stack(&mut g);
    assert!(on_board(&g, wurm));
}

#[test]
fn the_matrix_of_time_plays_anyones_cards() {
    let mut g = on(2, vec![catalog::krosa(), catalog::the_matrix_of_time()]);
    let theirs = on_top(&mut g, 1, catalog::ornithopter());
    on_top(&mut g, 0, catalog::mountain());
    walk(&mut g);
    assert!(exiled(&g, theirs));
    flood(&mut g, 0);
    let act = |card_id| GameAction::CastFromZoneWithoutPaying { card_id, target: None, additional_targets: vec![], mode: None, x_value: None };
    g.perform_action(act(theirs)).expect("cast from the Matrix");
    drain_stack(&mut g);
    assert!(on_board(&g, theirs));
    assert_eq!((life(&g, 0), life(&g, 1)), (20, 17), "its owner pays");
    assert_eq!(g.exile.len(), 2, "and another of theirs is in");
    // The next player's turn: theirs to play now.
    let mine = g.exile.iter().find(|c| c.owner == 0).unwrap().id;
    until(&mut g, 1, TurnStep::PreCombatMain);
    let holder = g.exile.iter().find(|c| c.id == mine).and_then(|c| c.may_play_until).map(|m| m.player);
    assert_eq!(holder, Some(1));
}

// ── triggers ────────────────────────────────────────────────────────────────

#[test]
fn the_dead() {
    // Agyrem: white ones come back to the battlefield, others to hand.
    let mut g = on(2, vec![catalog::agyrem()]);
    let (white, green) = (ready(&mut g, 1, catalog::savannah_lions()), ready(&mut g, 1, bear()));
    destroy(&mut g, white);
    destroy(&mut g, green);
    settle(&mut g);
    end_step(&mut g, 0);
    assert!(on_board(&g, white) && in_hand(&g, 1, green));
    // The Doctor's Tomb: exiled, and two life for it.
    let mut g = on(2, vec![catalog::the_doctors_tomb()]);
    let b = ready(&mut g, 1, bear());
    destroy(&mut g, b);
    assert!(exiled(&g, b));
    assert_eq!(life(&g, 1), 18);
    // Gardens of Tranquil Repose: X is one plus the kept.
    let mut g = on(2, vec![catalog::gardens_of_tranquil_repose()]);
    let b = ready(&mut g, 1, bear());
    destroy(&mut g, b);
    settle(&mut g);
    assert!(exiled(&g, b));
    chaos(&mut g);
    assert_eq!(named(&g, "Dalek"), 2);
    // Grand Ossuary: its power in counters, shared by its controller.
    let mut g = on(2, vec![catalog::grand_ossuary(), catalog::jund()]);
    let (b, c) = (ready(&mut g, 1, bear()), ready(&mut g, 1, bear()));
    destroy(&mut g, b);
    settle(&mut g);
    assert_eq!(count(&g, c, CounterType::PlusOnePlusOne), 2);
    chaos(&mut g);
    assert_eq!((named(&g, "Saproling"), up(&g)), (4, vec!["Jund"]));
    // The Dark Barony: a life for a nonblack card.
    let mut g = on(2, vec![catalog::the_dark_barony()]);
    let b = ready(&mut g, 1, bear());
    destroy(&mut g, b);
    settle(&mut g);
    assert_eq!(life(&g, 1), 19);
}

#[test]
fn creatures_entering() {
    // Isle of Vesuva: a copy for its controller.
    let mut g = on(2, vec![catalog::isle_of_vesuva()]);
    enters(&mut g, 1, bear());
    drain_stack(&mut g);
    assert_eq!(named(&g, "Grizzly Bears"), 2);
    chaos(&mut g);
    assert_eq!(named(&g, "Grizzly Bears"), 0, "one name, all of them");
    // Immersturm: damage equal to its power, if they like.
    let mut g = on(2, vec![catalog::immersturm()]);
    script(&mut g, [yes(), DecisionAnswer::Target(Target::Player(1))]);
    enters(&mut g, 0, bear());
    drain_stack(&mut g);
    assert_eq!(life(&g, 1), 18);
    // Nyx: a creature is an enchantment too, so it is constellation as well.
    let mut g = on(2, vec![catalog::nyx()]);
    enters(&mut g, 0, bear());
    drain_stack(&mut g);
    assert_eq!(life(&g, 0), 21);
    // The Doctor's Childhood Barn: tapped.
    let mut g = on(2, vec![catalog::the_doctors_childhood_barn()]);
    let b = enters(&mut g, 1, bear());
    assert!(tapped(&g, b));
    let giant = ready(&mut g, 1, catalog::hill_giant());
    chaos(&mut g);
    let away = [b, giant].into_iter().filter(|c| !on_board(&g, *c)).count();
    assert_eq!(away, 1, "up to one an opponent");
    until(&mut g, 1, TurnStep::PreCombatMain);
    assert_eq!([b, giant].into_iter().filter(|c| !on_board(&g, *c)).count(), 1, "held");
    walk(&mut g);
    assert!(on_board(&g, b) && on_board(&g, giant), "a player planeswalked");
}

#[test]
fn attacking() {
    // New Argive, Mondassian Colony Ship.
    let mut g = on(2, vec![catalog::new_argive()]);
    let thopter = ready(&mut g, 0, catalog::ornithopter());
    assert!(attack(&mut g, thopter, 1));
    drain_stack(&mut g);
    assert_eq!(pt(&g, thopter), (2, 4));
    let mut g = on(2, vec![catalog::mondassian_colony_ship()]);
    let [a, _, _] = [0, 1, 2].map(|_| ready(&mut g, 0, bear()));
    assert!(attack(&mut g, a, 1));
    drain_stack(&mut g);
    assert_eq!(pt(&g, a), (4, 4));
    // Valor's Reach: exactly two.
    let mut g = on(2, vec![catalog::valors_reach()]);
    let two = [0, 1].map(|_| ready(&mut g, 0, bear()));
    assert!(attack_all(&mut g, &two.map(|b| (b, 1))));
    drain_stack(&mut g);
    assert!(two.iter().all(|b| has(&g, *b, Keyword::DoubleStrike)));
    // City of the Daleks.
    let mut g = on(2, vec![catalog::city_of_the_daleks()]);
    for _ in 0..2 {
        ready(&mut g, 0, catalog::sol_ring());
    }
    let b = ready(&mut g, 0, bear());
    assert!(attack(&mut g, b, 1));
    drain_stack(&mut g);
    assert_eq!(life(&g, 1), 18);
    let mut g = on(3, vec![catalog::city_of_the_daleks()]);
    chaos(&mut g);
    assert_eq!(named(&g, "Dalek"), 2, "one an opponent");
    end_step(&mut g, 0);
    assert_eq!(named(&g, "Dalek"), 0);
    // Kharasha Foothills: a copy at the other opponent, until the end step.
    let mut g = on(3, vec![catalog::kharasha_foothills()]);
    let b = ready(&mut g, 0, bear());
    script(&mut g, [yes()]);
    assert!(attack(&mut g, b, 1));
    drain_stack(&mut g);
    assert!(g.attacking().iter().any(|a| a.attacker != b && a.target == AttackTarget::Player(2)));
    combat(&mut g);
    assert_eq!(named(&g, "Grizzly Bears"), 2, "it outlives the combat");
    end_step(&mut g, 0);
    assert_eq!(named(&g, "Grizzly Bears"), 1);
}

#[test]
fn connecting() {
    let hit = |plane: CardDefinition, answers: Vec<DecisionAnswer>| {
        let mut g = on(2, vec![plane]);
        let b = ready(&mut g, 0, bear());
        script(&mut g, answers);
        assert!(attack(&mut g, b, 1));
        combat(&mut g);
        drain_stack(&mut g);
        (g, b)
    };
    assert_eq!(hit(catalog::paliano(), vec![]).0.monarch, Some(0));
    assert_eq!(named(&hit(catalog::the_golden_city_of_orazca(), vec![]).0, "Treasure"), 1);
    assert_eq!(cards(&hit(catalog::the_lux_foundation_library(), vec![yes()]).0, 0), 1);
    let (g, b) = hit(catalog::stensia(), vec![]);
    assert_eq!(count(&g, b, CounterType::PlusOnePlusOne), 1);
    // Towashi: only the modified.
    let mut g = on(2, vec![catalog::towashi()]);
    let [a, b] = [0, 1].map(|_| ready(&mut g, 0, bear()));
    g.battlefield_find_mut(a).unwrap().add_counters(CounterType::PlusOnePlusOne, 1);
    assert!(has(&g, a, Keyword::Trample) && !has(&g, b, Keyword::Trample));
    assert!(attack_all(&mut g, &[(a, 1), (b, 1)]));
    combat(&mut g);
    drain_stack(&mut g);
    assert_eq!(cards(&g, 0), 1);
    // Paliano: an occupied throne stays so.
    let mut g = on(2, vec![catalog::paliano()]);
    g.monarch = Some(1);
    let b = ready(&mut g, 0, bear());
    let blocker = ready(&mut g, 1, catalog::wall_of_omens());
    assert!(attack(&mut g, b, 1));
    block(&mut g, &[(blocker, b)]);
    combat(&mut g);
    assert_eq!(g.monarch, Some(1));
}

/// The planes that pay whoever arrives, and each upkeep.
#[test]
fn arrivals_and_upkeeps() {
    let mut g = arrive(2, catalog::the_wilds());
    assert_eq!(named(&g, "Food"), 1);
    until(&mut g, 1, TurnStep::PreCombatMain);
    assert_eq!(named(&g, "Food"), 2, "the other player's upkeep pays them");

    // Aretopolis: more life each time, and it moves on at ten.
    let mut g = on(2, vec![catalog::krosa(), catalog::aretopolis(), catalog::jund()]);
    walk(&mut g);
    assert_eq!((life(&g, 0), counters_here(&g, CounterType::Scroll)), (21, 1));
    chaos(&mut g);
    assert_eq!(cards(&g, 0), 2);
    let id = here(&g);
    g.players[0].command.iter_mut().find(|c| c.id == id).unwrap().add_counters(CounterType::Scroll, 8);
    settle(&mut g);
    assert_eq!(up(&g), ["Jund"]);

    let g = arrive(2, catalog::kilnspire_district());
    assert_eq!(counters_here(&g, CounterType::Charge), 1);
    assert_eq!(g.players[0].mana_pool.amount(Color::Red), 1);

    // Lair of the Ashen Idol: no creature, no stay.
    let mut g = on(2, vec![catalog::lair_of_the_ashen_idol(), catalog::jund()]);
    upkeep(&mut g, 0);
    drain_stack(&mut g);
    assert_eq!(up(&g), ["Jund"]);
    let mut g = on(2, vec![catalog::lair_of_the_ashen_idol(), catalog::jund()]);
    let b = ready(&mut g, 0, bear());
    upkeep(&mut g, 0);
    drain_stack(&mut g);
    assert!(!on_board(&g, b) && up(&g) == ["Lair of the Ashen Idol"]);

    let mut g = on(2, vec![catalog::aplan_mortarium()]);
    upkeep(&mut g, 0);
    drain_stack(&mut g);
    assert_eq!(life(&g, 0), 19);

    // Dalek Intensive Care; the Cheetah Planet; the Great Aerie; Ketria.
    let with_bear = |plane: CardDefinition, answers: Vec<DecisionAnswer>| {
        let mut g = on(2, vec![catalog::krosa(), plane]);
        let b = ready(&mut g, 0, bear());
        script(&mut g, answers);
        walk(&mut g);
        (g, b)
    };
    let (g, b) = with_bear(catalog::dalek_intensive_care(), vec![]);
    assert!(exiled(&g, b) && named(&g, "Dalek") == 1);
    let (g, b) = with_bear(catalog::the_cheetah_planet(), vec![]);
    assert_eq!(count(&g, b, CounterType::PlusOnePlusOne), 2);
    assert!(g.computed_permanent(b).unwrap().subtypes().creature_types.contains(&CreatureType::Cat));
    let (g, b) = with_bear(catalog::the_great_aerie(), vec![]);
    assert_eq!(count(&g, b, CounterType::PlusOnePlusOne), 3);
    let (g, b) = with_bear(catalog::ketria(), vec![DecisionAnswer::Mode(2)]);
    assert!([Keyword::Vigilance, Keyword::Menace, Keyword::Trample].into_iter().any(|k| has(&g, b, k)));
}

#[test]
fn arrivals_that_dig() {
    let mut g = on(2, vec![catalog::krosa(), catalog::grove_of_the_dreampods()]);
    let b = on_top(&mut g, 0, bear());
    walk(&mut g);
    assert!(on_board(&g, b));

    let mut g = on(2, vec![catalog::krosa(), catalog::the_aether_flues()]);
    let (b, wurm) = (ready(&mut g, 0, bear()), on_top(&mut g, 0, catalog::craw_wurm()));
    script(&mut g, [yes()]);
    walk(&mut g);
    assert!(!on_board(&g, b) && on_board(&g, wurm));

    let mut g = on(2, vec![catalog::krosa(), catalog::the_maelstrom()]);
    let wurm = on_top(&mut g, 0, catalog::craw_wurm());
    script(&mut g, [yes(), yes()]);
    walk(&mut g);
    assert!(on_board(&g, wurm));
    let mut g = on(2, vec![catalog::krosa(), catalog::the_maelstrom()]);
    let bolt = on_top(&mut g, 0, catalog::lightning_bolt());
    script(&mut g, [yes()]);
    walk(&mut g);
    assert_eq!(g.players[0].library.last().map(|c| c.id), Some(bolt), "no permanent: the bottom");

    // Enigma Ridges: up to the difference in lands.
    let mut g = on(2, vec![catalog::krosa(), catalog::enigma_ridges()]);
    for _ in 0..2 {
        ready(&mut g, 1, catalog::forest());
    }
    let islands: Vec<CardId> = g.players[0].library.iter().take(2).map(|c| c.id).collect();
    script(&mut g, islands.iter().map(|i| DecisionAnswer::Search(Some(*i))).collect::<Vec<_>>());
    walk(&mut g);
    assert_eq!((cards(&g, 0), cards(&g, 1)), (2, 0));
}

#[test]
fn farewells() {
    // Mount Keralia: the pressure goes off, but not on those sheltered from it.
    for sheltered in [false, true] {
        let mut g = on(2, vec![catalog::mount_keralia(), catalog::jund()]);
        let (mine, theirs) = (ready(&mut g, 0, catalog::hill_giant()), ready(&mut g, 1, catalog::hill_giant()));
        let id = here(&g);
        g.players[0].command.iter_mut().find(|c| c.id == id).unwrap().add_counters(CounterType::Pressure, 3);
        if sheltered {
            chaos(&mut g);
        }
        walk(&mut g);
        assert_eq!((on_board(&g, mine), on_board(&g, theirs)), (sheltered, false));
    }
    // Norn's Dominion: the fated live, and forget.
    let mut g = on(2, vec![catalog::norns_dominion(), catalog::jund()]);
    let (a, b) = (ready(&mut g, 0, bear()), ready(&mut g, 1, bear()));
    g.battlefield_find_mut(a).unwrap().add_counters(CounterType::Fate, 1);
    let land = ready(&mut g, 1, catalog::forest());
    walk(&mut g);
    assert!(on_board(&g, a) && !on_board(&g, b) && on_board(&g, land));
    assert_eq!(count(&g, a, CounterType::Fate), 0);
    // Orzhova: everyone's creatures.
    let mut g = on(2, vec![catalog::orzhova(), catalog::jund()]);
    let (a, b) = (bury(&mut g, 0, bear()), bury(&mut g, 1, bear()));
    walk(&mut g);
    assert!(on_board(&g, a) && on_board(&g, b));
}

#[test]
fn draws_and_discards() {
    let mut g = on(2, vec![catalog::sea_of_sand()]);
    resolve(&mut g, &crabomination::effect::shortcut::draw(1), CardId(0), 1);
    settle(&mut g);
    assert_eq!(life(&g, 1), 23, "an Island");
    on_top(&mut g, 1, catalog::lightning_bolt());
    resolve(&mut g, &crabomination::effect::shortcut::draw(1), CardId(0), 1);
    settle(&mut g);
    assert_eq!(life(&g, 1), 20);
    // Furnace Layer: one player at random, three life for a land.
    let mut g = on(2, vec![catalog::krosa(), catalog::furnace_layer()]);
    for seat in [0, 1] {
        hand(&mut g, seat, catalog::mountain());
    }
    walk(&mut g);
    assert_eq!(cards(&g, 0) + cards(&g, 1), 1);
    assert_eq!(life(&g, 0) + life(&g, 1), 37);
}

#[test]
fn combat_on_the_way() {
    // Ghirapur and New New York: trinkets turn Vehicle, and are still what they were.
    for (plane, size, crew) in [(catalog::ghirapur(), (5, 3), 2), (catalog::new_new_york(), (3, 3), 1)] {
        let mut g = on(2, vec![plane]);
        let ring = ready(&mut g, 0, catalog::sol_ring());
        until(&mut g, 0, TurnStep::BeginCombat);
        drain_stack(&mut g);
        let cp = g.computed_permanent(ring).unwrap();
        assert!(cp.subtypes().artifact_subtypes.contains(&ArtifactSubtype::Vehicle));
        assert!(!cp.card_types().contains(&CardType::Creature));
        assert_eq!((cp.power, cp.toughness), size);
        assert!(has(&g, ring, Keyword::Crew(crew)) && has(&g, ring, Keyword::Haste));
    }
    // Bad Wolf Bay: gone until the end step.
    let mut g = on(2, vec![catalog::bad_wolf_bay()]);
    let b = ready(&mut g, 0, bear());
    until(&mut g, 0, TurnStep::BeginCombat);
    drain_stack(&mut g);
    assert!(exiled(&g, b));
    end_step(&mut g, 0);
    assert!(on_board(&g, b));
    // ... unless chaos ensued: cards can't enter from exile this turn.
    let mut g = on(2, vec![catalog::bad_wolf_bay(), catalog::jund()]);
    let b = ready(&mut g, 0, bear());
    until(&mut g, 0, TurnStep::BeginCombat);
    drain_stack(&mut g);
    chaos(&mut g);
    assert_eq!(up(&g), ["Jund"], "then planeswalk");
    end_step(&mut g, 0);
    assert!(exiled(&g, b));
    // Prime Minister's Cabinet Room: yours becomes theirs.
    let mut g = on(2, vec![catalog::prime_ministers_cabinet_room()]);
    let (mine, _) = (ready(&mut g, 0, bear()), ready(&mut g, 1, catalog::craw_wurm()));
    until(&mut g, 0, TurnStep::BeginCombat);
    drain_stack(&mut g);
    assert_eq!(pt(&g, mine), (6, 4));
    // Glen Elendra: the one that connected for one of theirs.
    let mut g = on(2, vec![catalog::glen_elendra()]);
    let (mine, wurm) = (ready(&mut g, 0, bear()), ready(&mut g, 1, catalog::craw_wurm()));
    g.battlefield_find_mut(wurm).unwrap().tapped = true;
    script(&mut g, [yes()]);
    assert!(attack(&mut g, mine, 1));
    combat(&mut g);
    let seat_of = |g: &GameState, id| g.battlefield_find(id).unwrap().controller;
    assert_eq!((seat_of(&g, mine), seat_of(&g, wurm)), (1, 0));
}

#[test]
fn unyaro_sends_them_away() {
    let mut g = on(2, vec![catalog::krosa(), catalog::unyaro(), catalog::jund()]);
    let b = ready(&mut g, 1, bear());
    walk(&mut g);
    end_step(&mut g, 0);
    drain_stack(&mut g);
    assert!(!on_board(&g, b));
    until(&mut g, 1, TurnStep::PreCombatMain);
    assert!(!on_board(&g, b), "not back with its controller's untap step");
    walk(&mut g);
    assert!(on_board(&g, b));
    // Only the turn somebody arrived.
    let mut g = on(2, vec![catalog::unyaro()]);
    let b = ready(&mut g, 1, bear());
    end_step(&mut g, 0);
    drain_stack(&mut g);
    assert!(on_board(&g, b));
}

#[test]
fn two_streams() {
    let mut g = on(2, vec![catalog::krosa(), catalog::two_streams_facility()]);
    let (a, b) = (ready(&mut g, 0, bear()), ready(&mut g, 1, bear()));
    script(&mut g, [DecisionAnswer::Amount(0), DecisionAnswer::Amount(1)]);
    walk(&mut g);
    assert_eq!((pt(&g, a), pt(&g, b)), ((2, 2), (4, 2)));
    assert!(has(&g, b, Keyword::Haste) && !has(&g, a, Keyword::Haste));
    assert_eq!((g.max_lands_per_turn(0), g.max_lands_per_turn(1)), (2, 1));
    chaos(&mut g);
    assert_eq!((pt(&g, a), pt(&g, b)), ((4, 2), (2, 2)));
    assert_eq!((g.max_lands_per_turn(0), g.max_lands_per_turn(1)), (1, 2));
}

// ── phenomena ───────────────────────────────────────────────────────────────

#[test]
fn phenomena() {
    // Time Distortion.
    let mut g = on(3, vec![catalog::krosa(), catalog::time_distortion(), catalog::jund()]);
    walk(&mut g);
    until(&mut g, 2, TurnStep::PreCombatMain);
    assert_eq!(g.active_player_idx, 2, "from 0 to 2");
    // Reality Shaping.
    let mut g = on(2, vec![catalog::krosa(), catalog::reality_shaping(), catalog::jund()]);
    let (a, b) = (hand(&mut g, 0, bear()), hand(&mut g, 1, catalog::craw_wurm()));
    script(&mut g, [DecisionAnswer::Cards(vec![a]), DecisionAnswer::Cards(vec![b])]);
    walk(&mut g);
    assert!(on_board(&g, a) && on_board(&g, b));
    // Unleash the Flux: once for a win; the lands are spared.
    let mut g = on(2, vec![catalog::krosa(), catalog::unleash_the_flux(), catalog::jund()]);
    for seat in [0, 1] {
        ready(&mut g, seat, catalog::forest());
        for _ in 0..3 {
            ready(&mut g, seat, bear());
        }
    }
    script(&mut g, [DecisionAnswer::Bool(false), DecisionAnswer::Bool(true)]);
    walk(&mut g);
    assert_eq!((named(&g, "Grizzly Bears"), named(&g, "Forest")), (2, 2), "a loss, then a win");
    // Morphic Tide: planeswalkers too.
    let mut g = on(2, vec![catalog::krosa(), catalog::morphic_tide(), catalog::jund()]);
    let b = ready(&mut g, 0, bear());
    walk(&mut g);
    assert!(!on_board(&g, b) || g.players[0].library.len() == 10);
    // Caught in a Parallel Universe: a menacing copy of the neighbor's.
    let mut g = on(3, vec![catalog::krosa(), catalog::caught_in_a_parallel_universe(), catalog::jund()]);
    ready(&mut g, 1, bear());
    walk(&mut g);
    let copy = tokens(&g, 0);
    assert_eq!((copy.len(), tokens(&g, 1).len()), (1, 0));
    assert!(has(&g, copy[0], Keyword::Menace));
    // Human—Time Lord Meta-Crisis: the second one's power on the first one's copy.
    let mut g = on(2, vec![catalog::krosa(), catalog::human_time_lord_meta_crisis(), catalog::jund()]);
    let (a, wurm) = (ready(&mut g, 0, bear()), ready(&mut g, 0, catalog::craw_wurm()));
    script(&mut g, [DecisionAnswer::Cards(vec![a]), DecisionAnswer::Cards(vec![wurm])]);
    walk(&mut g);
    let copy = tokens(&g, 0);
    assert_eq!(copy.len(), 1);
    assert_eq!(count(&g, copy[0], CounterType::PlusOnePlusOne), 6);
}

// ── the rest of the chaos abilities ─────────────────────────────────────────

#[test]
fn chaos_on_each() {
    let answered = |n: usize, plane: CardDefinition, answers: Vec<DecisionAnswer>| {
        let mut g = on(n, vec![plane, catalog::krosa()]);
        let (mine, theirs) = (ready(&mut g, 0, bear()), ready(&mut g, 1, catalog::hill_giant()));
        for _ in 0..2 {
            ready(&mut g, 0, catalog::forest());
        }
        bury(&mut g, 0, catalog::craw_wurm());
        script(&mut g, answers);
        chaos(&mut g);
        (g, mine, theirs)
    };
    let run = |plane: CardDefinition| answered(2, plane, vec![]);

    let made = [
        (catalog::jund(), "Goblin", 2),
        (catalog::paliano(), "Assassin", 1),
        (catalog::aplan_mortarium(), "Alien Angel", 2),
        (catalog::the_cave_of_skulls(), "Warrior", 2),
        (catalog::unyaro(), "Knight", 2),
        (catalog::the_matrix_of_time(), "Treasure", 2),
        (catalog::new_new_york(), "Alien", 1),
        (catalog::north_pole_research_base(), "Alien", 1),
    ];
    for (plane, token, n) in made {
        assert_eq!(named(&run(plane).0, token), n, "{token}");
    }
    // Returned to hand or to the battlefield.
    for plane in [catalog::the_caldaia(), catalog::grove_of_the_dreampods(), catalog::the_pyramid_of_mars(), catalog::the_maelstrom(), catalog::grixis()] {
        let name = plane.name;
        let (g, ..) = run(plane);
        assert!(g.players[0].graveyard.is_empty(), "{name}");
    }
    assert!(!on_board(&run(catalog::lake_silencio()).0, run(catalog::lake_silencio()).2));
    assert!(exiled(&run(catalog::lake_silencio()).0, run(catalog::lake_silencio()).2), "it would have died");
    let (g, mine, _) = run(catalog::naya());
    assert_eq!(pt(&g, mine), (4, 4), "two lands");
    let (g, mine, theirs) = run(catalog::mount_keralia());
    assert!(on_board(&g, mine) && on_board(&g, theirs));
    let (g, mine, _) = run(catalog::ten_wizards_mountain());
    assert!(has(&g, mine, Keyword::Flying));
    let (g, mine, _) = run(catalog::esper());
    assert!(!has(&g, mine, Keyword::Lifelink), "a green Bear isn't Esper's");
    let (g, ..) = run(catalog::prahv());
    assert_eq!(life(&g, 0), 20, "an empty hand");
    let (g, _, theirs) = run(catalog::stormcage_containment_facility());
    assert_eq!(g.battlefield_find(theirs).unwrap().detained_by, Some(0));
    let (g, ..) = run(catalog::otaria());
    assert_eq!(g.players[0].extra_turns, 1);
    // Ood Sphere: goaded, and it taps for nothing else.
    let (mut g, _, theirs) = run(catalog::ood_sphere());
    assert!(has(&g, theirs, Keyword::TapsOnlyToAttack));
    let tap = crabomination::effect::Effect::Tap { what: crabomination::effect::Selector::EachPermanent(crabomination::card::SelectionRequirement::Creature) };
    resolve(&mut g, &tap, CardId(0), 0);
    assert!(!tapped(&g, theirs));
    // Temple of Atropos, TARDIS Bay, Pompeii: "then planeswalk".
    for plane in [catalog::temple_of_atropos(), catalog::tardis_bay(), catalog::pompeii()] {
        assert_eq!(up(&run(plane).0), ["Krosa"]);
    }
    // Hotel of Fears: counters for devotion, and another creature pays.
    let mut g = on(2, vec![catalog::hotel_of_fears()]);
    for _ in 0..2 {
        ready(&mut g, 0, bear());
    }
    chaos(&mut g);
    let left: Vec<_> = g.battlefield.iter().filter(|c| c.definition.name == "Grizzly Bears").collect();
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].counter_count(CounterType::PlusOnePlusOne), 2, "two Bears' devotion to green");
    // The Moonbase: a Cyberman an opponent.
    let mut g = on(3, vec![catalog::the_moonbase()]);
    let dead = [bury(&mut g, 1, bear()), bury(&mut g, 2, bear())];
    chaos(&mut g);
    assert!(dead.iter().all(|d| on_board(&g, *d) && g.battlefield_find(*d).unwrap().controller == 0));
    // Kharasha Foothills: two creatures, two damage.
    let mut g = on(2, vec![catalog::kharasha_foothills()]);
    let theirs = ready(&mut g, 1, bear());
    for _ in 0..2 {
        ready(&mut g, 0, catalog::ornithopter());
    }
    script(&mut g, [DecisionAnswer::Amount(2)]);
    chaos(&mut g);
    assert!(named(&g, "Ornithopter") < 2 && !on_board(&g, theirs), "{}", named(&g, "Ornithopter"));
    // The Wilds: a big one is worth two.
    let mut g = on(2, vec![catalog::the_wilds()]);
    ready(&mut g, 1, catalog::craw_wurm());
    chaos(&mut g);
    assert_eq!(named(&g, "Food"), 2);
    // The Great Aerie: toughness to each other.
    let (g, mine, theirs) = run(catalog::the_great_aerie());
    assert!(!on_board(&g, mine));
    assert_eq!(g.battlefield_find(theirs).map(|c| c.damage), Some(2));
    // The Pit eats one each.
    let (g, mine, theirs) = run(catalog::the_pit());
    assert!(!on_board(&g, mine) && !on_board(&g, theirs));
    // Akoum, Furnace Layer, Skybreen, Turri Island, New Argive, Naktamun, Quicksilver Sea.
    let (g, mine, theirs) = run(catalog::akoum());
    assert_eq!([mine, theirs].iter().filter(|c| on_board(&g, **c)).count(), 1);
    let mut g = on(2, vec![catalog::quicksilver_sea()]);
    let wurm = on_top(&mut g, 0, catalog::craw_wurm());
    script(&mut g, [yes()]);
    chaos(&mut g);
    assert!(on_board(&g, wurm));
    let mut g = on(2, vec![catalog::new_argive()]);
    let ring = on_top(&mut g, 0, catalog::sol_ring());
    chaos(&mut g);
    assert!(in_hand(&g, 0, ring));
    let mut g = on(2, vec![catalog::the_dining_car()]);
    let food = {
        let make = crabomination::effect::Effect::CreateToken {
            who: crabomination::effect::PlayerRef::You,
            count: crabomination::effect::Value::ONE,
            definition: std::sync::Arc::new(crabomination_base::tokens::food_token()),
        };
        resolve(&mut g, &make, CardId(0), 0);
        tokens(&g, 0)[0]
    };
    chaos(&mut g);
    g.players[0].mana_pool = Default::default();
    assert!(activate_x(&mut g, food, 0, &[], None, None), "{{2}} less is free");
    assert_eq!(life(&g, 0), 23);
}

/// Everything a plane says is said by some definition, and each is a plane or a phenomenon.
#[test]
fn every_plane_is_in_the_planar_deck() {
    let planes = catalog::planes();
    assert_eq!(planes.len(), 151);
    assert!(planes.iter().all(|c| (c.is_plane() || c.is_phenomenon()) && !c.triggered_abilities.is_empty()));
}
