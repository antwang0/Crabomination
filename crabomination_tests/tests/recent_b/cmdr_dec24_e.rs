//! Shipped cards read against their printed text: clauses that had been lost,
//! widened or invented (two-hundred-nineteenth). Every assert fails on the old encoding.

use crabomination::card::{CardDefinition, CardId, CardType, CounterType, CreatureType, Keyword};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::effect::{Effect, Selector, Value};
use crabomination::game::types::TurnStep;
use crabomination::game::{GameAction, GameState, Target, drain_stack};

use super::cmdr_kit::*;

fn bear() -> CardDefinition {
    catalog::grizzly_bears()
}

fn is(g: &GameState, id: CardId, t: CreatureType) -> bool {
    g.computed_permanent(id).unwrap().subtypes().creature_types.contains(&t)
}

fn alive(g: &GameState, ids: &[CardId]) -> Vec<bool> {
    ids.iter().map(|&id| on_board(g, id)).collect()
}

/// `body` hits every one of `to` for 1, the way a source of its own would.
fn sting(g: &mut GameState, source: CardId, seat: usize, to: Selector, amount: i32) {
    resolve(g, &Effect::DealDamage { to, amount: Value::Const(amount) }, source, seat);
}

fn at(id: CardId) -> Selector {
    Selector::ExactObjects(vec![id])
}

// ── What may be targeted ────────────────────────────────────────────────────

/// Targets a card's text rules out, beside one it allows.
#[test]
fn printed_target_lines_hold() {
    let mut g = pod(3);
    let grizzly = ready(&mut g, 1, bear());
    let wall = ready(&mut g, 1, catalog::wall_of_stone());
    let mine = ready(&mut g, 0, bear());

    // Glyph of Life: "target Wall creature".
    assert!(!legal(&g, catalog::glyph_of_life(), &[perm(grizzly)]));
    assert!(legal(&g, catalog::glyph_of_life(), &[perm(wall)]));
    // Eternal Flame: "target opponent or planeswalker".
    assert!(!legal(&g, catalog::eternal_flame(), &[Target::Player(0)]));
    assert!(legal(&g, catalog::eternal_flame(), &[Target::Player(2)]));
    // Superior Numbers counts one target opponent.
    ready(&mut g, 0, bear());
    ready(&mut g, 0, bear());
    let mut h = g.clone();
    cast(&mut h, catalog::superior_numbers(), &[Target::Player(2), perm(wall)]);
    assert_eq!(h.battlefield_find(wall).unwrap().damage, 3, "three creatures against none");

    // Rix Maadi Guildmage: "target player who lost life this turn".
    let guild = ready(&mut g, 0, catalog::rix_maadi_guildmage());
    assert!(!activate(&mut g, guild, 1, &[Target::Player(1)]));
    sting(&mut g, mine, 0, Selector::Player(crabomination::effect::PlayerRef::Seat(1)), 1);
    assert!(activate(&mut g, guild, 1, &[Target::Player(1)]));
    assert_eq!(life(&g, 1), 18);
}

/// Gravegouger and Dwell on the Past: cards of one graveyard only.
#[test]
fn one_graveyard_at_a_time() {
    let mut g = pod(3);
    let a = bury(&mut g, 1, bear());
    let b = bury(&mut g, 1, catalog::serra_angel());
    let c = bury(&mut g, 2, bear());
    assert!(!legal(&g, catalog::dwell_on_the_past(), &[perm(a), perm(c)]));
    cast(&mut g, catalog::dwell_on_the_past(), &[perm(a), perm(b)]);
    assert!(g.players[1].graveyard.is_empty() && in_graveyard(&g, 2, c));
}

/// CR 702.11 against 702.18 — "can't be the target of [color] spells" stops its own controller's too.
#[test]
fn untargetable_by_a_color_binds_everyone() {
    let mut g = pod(2);
    let informer = ready(&mut g, 0, catalog::mercenary_informer());
    let centaur = ready(&mut g, 0, catalog::spellbane_centaur());
    let grizzly = ready(&mut g, 0, bear());
    assert!(!legal(&g, catalog::unholy_strength(), &[perm(informer)]));
    assert!(legal(&g, catalog::unholy_strength(), &[perm(grizzly)]));
    assert!(!legal(&g, catalog::unsummon(), &[perm(centaur)]) && !legal(&g, catalog::unsummon(), &[perm(grizzly)]));
}

/// "Up to one target": the rest of the trigger resolves with none.
#[test]
fn up_to_one_is_not_one() {
    let mut g = pod(2);
    let lammasu = ready(&mut g, 0, catalog::absolving_lammasu());
    destroy(&mut g, lammasu);
    assert_eq!(life(&g, 0), 23, "nothing to suspect, but the life is gained");

    let brawler = catalog::pheres_band_brawler();
    assert!(matches!(brawler.triggered_abilities[0].effect, Effect::OptionalTargets { min: 0, .. }));
}

/// Become Brutes makes Monsters of two.
#[test]
fn become_brutes_takes_two() {
    let mut g = pod(2);
    let (a, b) = (ready(&mut g, 0, bear()), ready(&mut g, 0, bear()));
    cast(&mut g, catalog::become_brutes(), &[perm(a), perm(b)]);
    assert_eq!((pt(&g, a), pt(&g, b)), ((3, 3), (3, 3)));
    assert!(has(&g, a, Keyword::Haste) && has(&g, b, Keyword::Trample));
}

/// Martial Glory does both halves.
#[test]
fn martial_glory_is_not_modal() {
    let mut g = pod(2);
    let (a, b) = (ready(&mut g, 0, bear()), ready(&mut g, 0, bear()));
    cast(&mut g, catalog::martial_glory(), &[perm(a), perm(b)]);
    assert_eq!((pt(&g, a), pt(&g, b)), ((5, 2), (2, 5)));
}

/// Winter Blast taps exactly the paid X.
#[test]
fn winter_blast_taps_x() {
    let mut g = pod(2);
    let ids: Vec<CardId> = (0..3).map(|_| ready(&mut g, 1, bear())).collect();
    let id = hand(&mut g, 0, catalog::winter_blast());
    let all: Vec<Target> = ids.iter().map(|&i| perm(i)).collect();
    assert!(!cast_x(&mut g.clone(), id, &all, Some(2), None));
    assert!(cast_x(&mut g, id, &all[..2], Some(2), None));
    assert_eq!(ids.iter().map(|&i| tapped(&g, i)).collect::<Vec<_>>(), [true, true, false]);
}

/// Reward the Faithful reaches any number of players.
#[test]
fn reward_the_faithful_rewards_the_table() {
    let mut g = pod(3);
    ready(&mut g, 0, catalog::serra_angel());
    cast(&mut g, catalog::reward_the_faithful(), &[Target::Player(0), Target::Player(2)]);
    assert_eq!([life(&g, 0), life(&g, 1), life(&g, 2)], [25, 20, 25]);
}

// ── Costs ───────────────────────────────────────────────────────────────────

/// Battlefield Scrounger pays with three cards from the graveyard, bottomed.
#[test]
fn the_scrounger_pays_with_its_graveyard() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::battlefield_scrounger());
    for _ in 0..7 {
        bury(&mut g, 0, bear());
    }
    let deck = g.players[0].library.len();
    assert!(activate(&mut g, id, 0, &[]));
    assert_eq!((g.players[0].graveyard.len(), g.players[0].library.len(), g.exile.len()), (4, deck + 3, 0));
    assert_eq!(pt(&g, id), (6, 6));
}

/// Molten Hydra and Hankyu: "Remove all counters" is the cost, off the Equipment for the second.
#[test]
fn all_the_counters_are_the_price() {
    let mut g = pod(2);
    let hydra = ready(&mut g, 0, catalog::molten_hydra());
    assert!(!activate(&mut g, hydra, 1, &[Target::Player(1)]), "no counter to remove");
    assert!(activate(&mut g, hydra, 0, &[]));
    assert!(activate(&mut g, hydra, 1, &[Target::Player(1)]));
    assert_eq!((count(&g, hydra, CounterType::PlusOnePlusOne), life(&g, 1)), (0, 19));

    let mut g = pod(2);
    let archer = ready(&mut g, 0, bear());
    let bow = ready(&mut g, 0, catalog::hankyu());
    g.battlefield_find_mut(bow).unwrap().attached_to = Some(archer);
    g.battlefield_find_mut(bow).unwrap().add_counters(CounterType::Aim, 3);
    assert!(activate(&mut g, archer, 1, &[Target::Player(1)]));
    assert_eq!((life(&g, 1), count(&g, bow, CounterType::Aim)), (17, 0));
}

/// Mechtitan Core exiles four others to activate, and they return when Mechtitan goes.
#[test]
fn mechtitan_is_built_of_four() {
    let mut g = pod(2);
    let core = ready(&mut g, 0, catalog::mechtitan_core());
    let mut parts: Vec<CardId> = (0..3).map(|_| ready(&mut g, 0, catalog::ornithopter())).collect();
    assert!(!activate(&mut g, core, 0, &[]));
    parts.push(ready(&mut g, 0, catalog::ornithopter()));
    assert!(activate(&mut g, core, 0, &[]));
    assert!(parts.iter().all(|&p| exiled(&g, p)));
    let titan = tokens(&g, 0)[0];
    destroy(&mut g, titan);
    assert_eq!(alive(&g, &parts), [true; 4]);
    assert!(exiled(&g, core));
}

/// Spend only red mana on X.
#[test]
fn crimson_hellkites_x_is_red() {
    let mut g = pod(2);
    let kite = ready(&mut g, 0, catalog::crimson_hellkite());
    let ox = ready(&mut g, 1, catalog::colossal_dreadmaw());
    assert!(!activate_x(&mut g.clone(), kite, 0, &[perm(ox)], Some(6), None), "five red floating");
    assert!(activate_x(&mut g, kite, 0, &[perm(ox)], Some(5), None));
}

/// Chill Haunting's X is the creature cards exiled.
#[test]
fn chill_hauntings_x_is_the_exiled() {
    let mut g = pod(2);
    for _ in 0..3 {
        bury(&mut g, 0, bear());
    }
    let ox = ready(&mut g, 1, catalog::colossal_dreadmaw());
    let id = hand(&mut g, 0, catalog::chill_haunting());
    assert!(cast_x(&mut g, id, &[perm(ox)], Some(3), None));
    assert_eq!((pt(&g, ox), g.exile.len()), ((3, 3), 3));
}

/// Kami of Jealous Thirst drains for nothing after three draws.
#[test]
fn jealous_thirst_gets_cheap() {
    let mut g = pod(2);
    let kami = ready(&mut g, 0, catalog::kami_of_jealous_thirst());
    let free = GameAction::ActivateAbility {
        card_id: kami,
        ability_index: 0,
        target: None,
        additional_targets: vec![],
        x_value: None,
        mode: None,
    };
    g.priority.player_with_priority = 0;
    assert!(g.clone().perform_action(free.clone()).is_err());
    for _ in 0..3 {
        g.add_card_to_library(0, bear());
    }
    resolve(&mut g, &crabomination::effect::shortcut::draw(3), kami, 0);
    g.priority.player_with_priority = 0;
    g.perform_action(free).unwrap();
    drain_stack(&mut g);
    assert_eq!((life(&g, 0), life(&g, 1)), (22, 18));
}

/// Land's Edge takes any card; only a land burns.
#[test]
fn lands_edge_burns_for_lands() {
    let mut g = pod(2);
    let edge = ready(&mut g, 0, catalog::lands_edge());
    hand(&mut g, 0, bear());
    assert!(activate(&mut g, edge, 0, &[Target::Player(1)]));
    assert_eq!((life(&g, 1), cards(&g, 0)), (20, 0));
    hand(&mut g, 0, catalog::mountain());
    assert!(activate(&mut g, edge, 0, &[Target::Player(1)]));
    assert_eq!(life(&g, 1), 18);
}

/// Fallow Wurm wants a land card.
#[test]
fn fallow_wurm_wants_a_land() {
    let mut g = pod(2);
    hand(&mut g, 0, bear());
    let wurm = enters(&mut g, 0, catalog::fallow_wurm());
    assert!(!on_board(&g, wurm) && cards(&g, 0) == 1);
    hand(&mut g, 0, catalog::forest());
    script(&mut g, [yes()]);
    let wurm = enters(&mut g, 0, catalog::fallow_wurm());
    assert!(on_board(&g, wurm) && cards(&g, 0) == 1);
}

/// Null Champion regenerates from level 4.
#[test]
fn null_champion_regenerates_at_four() {
    let mut g = pod(2);
    let champion = ready(&mut g, 0, catalog::null_champion());
    assert!(!activate(&mut g, champion, 1, &[]));
    g.battlefield_find_mut(champion).unwrap().add_counters(CounterType::Level, 4);
    assert!(activate(&mut g, champion, 1, &[]));
}

// ── Triggers and conditions ─────────────────────────────────────────────────

/// Void — nothing left the battlefield, so Roving Actuator's trigger never fires.
#[test]
fn the_actuator_needs_the_void() {
    let mut g = pod(2);
    let bolt = bury(&mut g, 0, catalog::lightning_bolt());
    enters(&mut g, 0, catalog::roving_actuator());
    assert!(in_graveyard(&g, 0, bolt));
    let grizzly = ready(&mut g, 0, bear());
    destroy(&mut g, grizzly);
    enters(&mut g, 0, catalog::roving_actuator());
    assert!(exiled(&g, bolt), "exiled, and the copy is what may be cast");
}

/// Akroan Line Breaker pumps itself, whatever else is about.
#[test]
fn heroic_is_this_creature() {
    let mut g = pod(2);
    let breaker = ready(&mut g, 0, catalog::akroan_line_breaker());
    let ox = ready(&mut g, 0, catalog::colossal_dreadmaw());
    cast(&mut g, catalog::giant_growth(), &[perm(breaker)]);
    assert_eq!((pt(&g, breaker), pt(&g, ox)), ((7, 4), (6, 6)));
    assert!(has(&g, breaker, Keyword::Intimidate));
}

/// Mechanics that arrive late: Rukh Egg hatches at the end step, The Wretched steals at end of combat.
#[test]
fn some_things_wait() {
    let mut g = pod(2);
    let egg = ready(&mut g, 0, catalog::rukh_egg());
    destroy(&mut g, egg);
    assert!(tokens(&g, 0).is_empty());
    end_step(&mut g, 0);
    assert_eq!(tokens(&g, 0).len(), 1);

    let mut g = pod(2);
    let wretched = ready(&mut g, 0, catalog::the_wretched());
    let ox = ready(&mut g, 1, catalog::colossal_dreadmaw());
    assert!(attack(&mut g, wretched, 1));
    assert!(block(&mut g, &[(ox, wretched)]));
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(ox).unwrap().controller, 1, "it still deals its damage");
}

/// Lurking Jackals: a state trigger (CR 603.8) sees an opponent already at 10.
#[test]
fn jackals_smell_old_blood() {
    let mut g = pod(2);
    g.players[1].life = 9;
    let jackals = ready(&mut g, 0, catalog::lurking_jackals());
    g.check_state_based_actions();
    drain_stack(&mut g);
    g.perform_action(GameAction::PassPriority).unwrap();
    drain_stack(&mut g);
    assert_eq!(pt(&g, jackals), (3, 2));
}

/// Sahagin counts the mana spent, and slips through.
#[test]
fn sahagin_counts_mana_spent() {
    let mut g = pod(2);
    let fish = ready(&mut g, 0, catalog::sahagin());
    cast(&mut g, catalog::opt(), &[]);
    assert_eq!(count(&g, fish, CounterType::PlusOnePlusOne), 0);
    cast(&mut g, catalog::fact_or_fiction(), &[]);
    assert_eq!(count(&g, fish, CounterType::PlusOnePlusOne), 1);
    assert!(has(&g, fish, Keyword::Unblockable));
}

/// Ichneumon Druid: the second instant, whatever else was cast first.
#[test]
fn the_druid_counts_instants() {
    let mut g = pod(2);
    ready(&mut g, 1, catalog::ichneumon_druid());
    cast(&mut g, catalog::sol_ring(), &[]);
    cast(&mut g, catalog::opt(), &[]);
    assert_eq!(life(&g, 0), 20);
    cast(&mut g, catalog::opt(), &[]);
    assert_eq!(life(&g, 0), 16);
}

/// Urza's Miter pays for an artifact that was destroyed, not sacrificed.
#[test]
fn the_miter_ignores_sacrifices() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::urzas_miter());
    for _ in 0..4 {
        g.add_card_to_library(0, bear());
    }
    let (a, b) = (ready(&mut g, 0, catalog::ornithopter()), ready(&mut g, 0, catalog::ornithopter()));
    flood(&mut g, 0);
    script(&mut g, [yes(), yes()]);
    resolve(&mut g, &Effect::SacrificePermanent { what: at(a) }, a, 0);
    assert_eq!(cards(&g, 0), 0);
    destroy(&mut g, b);
    assert_eq!(cards(&g, 0), 1);
}

/// Balduvian Fallen is fed by the black and red in its upkeep.
#[test]
fn the_fallen_burns_black_mana() {
    let mut g = pod(2);
    let fallen = ready(&mut g, 0, catalog::balduvian_fallen());
    for land in [catalog::swamp(), catalog::swamp(), catalog::forest()] {
        ready(&mut g, 0, land);
    }
    g.battlefield_find_mut(fallen).unwrap().add_counters(CounterType::Age, 1);
    until(&mut g, 0, TurnStep::Draw);
    assert_eq!(count(&g, fallen, CounterType::Age), 2);
    let black = g.battlefield.iter().filter(|c| c.tapped && c.definition.name == "Swamp").count() as i32;
    assert!(black > 0);
    assert_eq!(pt(&g, fallen), (3 + black, 5));
}

/// Formation Breaker likes any counter; Unwilling Vessel leaves one Spirit for all of them.
#[test]
fn counters_of_any_kind() {
    let mut g = pod(2);
    let breaker = ready(&mut g, 0, catalog::formation_breaker());
    let vessel = ready(&mut g, 0, catalog::unwilling_vessel());
    g.battlefield_find_mut(vessel).unwrap().add_counters(CounterType::Charge, 3);
    assert_eq!(pt(&g, breaker), (3, 3));
    destroy(&mut g, vessel);
    let spirit = tokens(&g, 0)[0];
    assert_eq!(pt(&g, spirit), (3, 3));
}

/// Skirk Drill Sergeant hears every Goblin, and bins what isn't one.
#[test]
fn the_sergeant_digs() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::skirk_drill_sergeant());
    let theirs = ready(&mut g, 1, catalog::raging_goblin());
    let miss = on_top(&mut g, 0, bear());
    flood(&mut g, 0);
    script(&mut g, [yes()]);
    destroy(&mut g, theirs);
    assert!(in_graveyard(&g, 0, miss));
}

/// Horn of Plenty's {1} is the caster's to pay.
#[test]
fn the_horn_bills_the_caster() {
    let mut g = pod(2);
    ready(&mut g, 1, catalog::horn_of_plenty());
    g.add_card_to_library(0, bear());
    script(&mut g, [yes()]);
    cast(&mut g, catalog::sol_ring(), &[]);
    end_step(&mut g, 0);
    assert_eq!(cards(&g, 0), 1, "its controller had no mana, the caster did");
}

/// Contested War Zone goes to whoever hits its controller.
#[test]
fn the_war_zone_changes_hands() {
    let mut g = pod(3);
    let zone = ready(&mut g, 1, catalog::contested_war_zone());
    let grizzly = ready(&mut g, 0, bear());
    assert!(attack(&mut g.clone(), grizzly, 2));
    let mut other = g.clone();
    attack(&mut other, grizzly, 2);
    combat(&mut other);
    assert_eq!(other.battlefield_find(zone).unwrap().controller, 1);
    attack(&mut g, grizzly, 1);
    combat(&mut g);
    assert_eq!(g.battlefield_find(zone).unwrap().controller, 0);
}

/// Typhoon weighs each opponent's own Islands.
#[test]
fn typhoon_counts_per_player() {
    let mut g = pod(3);
    for _ in 0..3 {
        ready(&mut g, 1, catalog::island());
    }
    ready(&mut g, 2, catalog::island());
    cast(&mut g, catalog::typhoon(), &[]);
    assert_eq!((life(&g, 1), life(&g, 2)), (17, 19));
}

// ── Combat ──────────────────────────────────────────────────────────────────

/// Mogg Jailer and Tanglewalker read the player being attacked.
#[test]
fn the_defending_player_is_the_one_attacked() {
    let mut g = pod(3);
    let jailer = ready(&mut g, 0, catalog::mogg_jailer());
    ready(&mut g, 1, bear());
    assert!(!attack(&mut g.clone(), jailer, 1));
    assert!(attack(&mut g, jailer, 2));

    let mut g = pod(3);
    ready(&mut g, 0, catalog::tanglewalker());
    let grizzly = ready(&mut g, 0, bear());
    ready(&mut g, 1, catalog::seat_of_the_synod());
    let theirs = ready(&mut g, 2, bear());
    assert!(attack(&mut g, grizzly, 2));
    assert!(block(&mut g, &[(theirs, grizzly)]), "seat 2 has no artifact land");
}

/// Marble Priest lures Walls alone.
#[test]
fn the_priest_lures_walls() {
    let mut g = pod(2);
    let priest = ready(&mut g, 0, catalog::marble_priest());
    ready(&mut g, 1, bear());
    let wall = ready(&mut g, 1, catalog::wall_of_stone());
    assert!(attack(&mut g, priest, 1));
    assert!(block(&mut g, &[(wall, priest)]));
    combat(&mut g);
    assert_eq!(g.battlefield_find(priest).unwrap().damage, 0);
}

/// Ogre Leadfoot destroys the artifact creature, not its companion.
#[test]
fn the_ogre_crushes_artifacts() {
    let mut g = pod(2);
    let ogre = ready(&mut g, 0, catalog::ogre_leadfoot());
    let (thopter, wall) = (ready(&mut g, 1, catalog::ornithopter()), ready(&mut g, 1, catalog::wall_of_stone()));
    assert!(attack(&mut g, ogre, 1));
    assert!(block(&mut g, &[(thopter, ogre), (wall, ogre)]));
    drain_stack(&mut g);
    assert_eq!(alive(&g, &[thopter, wall]), [false, true]);
}

/// Hobble grounds a black creature entirely; Charging Hooligan tramples behind a Rat.
#[test]
fn riders_on_the_side() {
    let mut g = pod(2);
    let black = ready(&mut g, 1, catalog::drudge_skeletons());
    let green = ready(&mut g, 1, bear());
    for host in [black, green] {
        let aura = ready(&mut g, 0, catalog::hobble());
        g.battlefield_find_mut(aura).unwrap().attached_to = Some(host);
    }
    assert!(has(&g, black, Keyword::CantBlock) && !has(&g, green, Keyword::CantBlock));

    let mut g = pod(2);
    let hooligan = ready(&mut g, 0, catalog::charging_hooligan());
    let rat = ready(&mut g, 0, catalog::typhoid_rats());
    assert!(attack_all(&mut g, &[(hooligan, 1), (rat, 1)]));
    drain_stack(&mut g);
    assert_eq!(pt(&g, hooligan), (5, 3));
    assert!(has(&g, hooligan, Keyword::Trample));
}

/// Coils of the Medusa strikes what blocks its host.
#[test]
fn the_coils_find_their_hosts_blockers() {
    let mut g = pod(2);
    let (host, other) = (ready(&mut g, 0, catalog::colossal_dreadmaw()), ready(&mut g, 0, catalog::colossal_dreadmaw()));
    let coils = ready(&mut g, 0, catalog::coils_of_the_medusa());
    g.battlefield_find_mut(coils).unwrap().attached_to = Some(host);
    let (a, b) = (ready(&mut g, 1, bear()), ready(&mut g, 1, bear()));
    assert!(attack_all(&mut g, &[(host, 1), (other, 1)]));
    assert!(block(&mut g, &[(a, host), (b, other)]));
    assert!(activate(&mut g, coils, 0, &[]));
    assert_eq!(alive(&g, &[a, b]), [false, true]);
}

/// Al-abara's Carpet shields its controller, not their blockers.
#[test]
fn the_carpet_covers_you_alone() {
    let mut g = pod(2);
    let carpet = ready(&mut g, 0, catalog::al_abaras_carpet());
    let blocker = ready(&mut g, 0, bear());
    let (a, b) = (ready(&mut g, 1, bear()), ready(&mut g, 1, bear()));
    let angel = ready(&mut g, 1, catalog::serra_angel());
    assert!(activate(&mut g, carpet, 0, &[]));
    g.active_player_idx = 1;
    assert!(attack_all(&mut g, &[(a, 0), (b, 0), (angel, 0)]));
    assert!(block(&mut g, &[(blocker, a)]));
    combat(&mut g);
    assert_eq!((life(&g, 0), on_board(&g, blocker)), (16, false), "only the Angel gets through");
}

/// Safeguard stops what the creature deals, not what it takes.
#[test]
fn safeguard_is_one_way() {
    let mut g = pod(2);
    let ward = ready(&mut g, 0, catalog::safeguard());
    let mine = ready(&mut g, 0, bear());
    let theirs = ready(&mut g, 1, bear());
    assert!(activate(&mut g, ward, 0, &[perm(theirs)]));
    assert!(attack(&mut g, mine, 1));
    assert!(block(&mut g, &[(theirs, mine)]));
    combat(&mut g);
    assert_eq!(alive(&g, &[mine, theirs]), [true, false]);
}

/// Cruel Deceiver's gift is a trigger: a creature that can't be destroyed by damage alone still goes.
#[test]
fn deadly_touches_that_are_triggers() {
    let mut g = pod(2);
    let deceiver = ready(&mut g, 0, catalog::cruel_deceiver());
    on_top(&mut g, 0, catalog::swamp());
    assert!(activate(&mut g, deceiver, 1, &[]));
    assert!(!has(&g, deceiver, Keyword::Deathtouch));
    let ox = ready(&mut g, 1, catalog::colossal_dreadmaw());
    sting(&mut g, deceiver, 0, at(ox), 1);
    assert!(!on_board(&g, ox));
}

/// "You gain that much life" is not lifelink: noncombat damage gives nothing.
#[test]
fn life_for_combat_damage_only() {
    let mut g = pod(2);
    let ox = ready(&mut g, 0, catalog::colossal_dreadmaw());
    let id = hand(&mut g, 0, catalog::vigorous_charge());
    flood(&mut g, 0);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastSpellKicked {
        card_id: id,
        target: Some(perm(ox)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .unwrap();
    drain_stack(&mut g);
    sting(&mut g, ox, 0, Selector::Player(crabomination::effect::PlayerRef::Seat(1)), 2);
    assert_eq!(life(&g, 0), 20);
    assert!(attack(&mut g, ox, 1));
    combat(&mut g);
    assert_eq!((life(&g, 0), life(&g, 1)), (26, 12));
}

// ── Damage and prevention ───────────────────────────────────────────────────

/// Embolden splits its four points.
#[test]
fn embolden_divides() {
    let mut g = pod(2);
    let grizzly = ready(&mut g, 0, bear());
    script(&mut g, [DecisionAnswer::DamageDivision(vec![1, 3])]);
    cast(&mut g, catalog::embolden(), &[perm(grizzly), Target::Player(0)]);
    let foe = ready(&mut g, 1, bear());
    sting(&mut g, foe, 1, Selector::Player(crabomination::effect::PlayerRef::Seat(0)), 5);
    assert!(life(&g, 0) > 15 && life(&g, 0) < 20, "part of it covers the bear: {}", life(&g, 0));
}

/// Honorable Passage: the next hit on its target; a red source's controller is dealt it.
#[test]
fn honorable_passage_answers_red() {
    let mut g = pod(2);
    let grizzly = ready(&mut g, 0, bear());
    let goblin = ready(&mut g, 1, catalog::raging_goblin());
    cast(&mut g, catalog::honorable_passage(), &[perm(grizzly)]);
    sting(&mut g, goblin, 1, at(grizzly), 5);
    assert!(on_board(&g, grizzly));
    assert_eq!(life(&g, 1), 15);
}

/// Kitsune Palliator covers players too.
#[test]
fn the_palliator_covers_players() {
    let mut g = pod(2);
    let fox = ready(&mut g, 0, catalog::kitsune_palliator());
    assert!(activate(&mut g, fox, 0, &[]));
    sting(&mut g, fox, 0, Selector::Player(crabomination::effect::PlayerRef::EachPlayer), 2);
    assert_eq!((life(&g, 0), life(&g, 1)), (19, 19));
}

/// Damage first, then exile only if it dies.
#[test]
fn exile_replaces_the_death() {
    for spell in [catalog::reduce_to_ashes(), catalog::narsets_rebuke()] {
        let mut g = pod(2);
        let grizzly = ready(&mut g, 1, bear());
        let ox = ready(&mut g, 1, catalog::colossal_dreadmaw());
        cast(&mut g, spell.clone(), &[perm(grizzly)]);
        assert!(exiled(&g, grizzly), "{}", spell.name);
        cast(&mut g, spell.clone(), &[perm(ox)]);
        assert_eq!(g.battlefield_find(ox).unwrap().damage, 5);
        assert_eq!(count(&g, ox, CounterType::Finality), 0);
    }
}

/// Builder's Bane bills each player for their own artifacts.
#[test]
fn builders_bane_bills_each() {
    let mut g = pod(3);
    let a = ready(&mut g, 1, catalog::ornithopter());
    let b = ready(&mut g, 1, catalog::ornithopter());
    let c = ready(&mut g, 2, catalog::ornithopter());
    let id = hand(&mut g, 0, catalog::builders_bane());
    assert!(cast_x(&mut g, id, &[perm(a), perm(b), perm(c)], Some(3), None));
    assert_eq!([life(&g, 0), life(&g, 1), life(&g, 2)], [20, 18, 19]);
}

// ── What it becomes, makes, or takes ────────────────────────────────────────

/// The right tokens, the right types.
#[test]
fn tokens_and_types_as_printed() {
    let mut g = pod(3);
    for _ in 0..2 {
        ready(&mut g, 1, bear());
    }
    let keeper = ready(&mut g, 0, catalog::keeper_of_the_beasts());
    assert!(activate(&mut g, keeper, 0, &[Target::Player(1)]));
    let beast = tokens(&g, 0)[0];
    assert!(g.battlefield_find(beast).unwrap().definition.card_types.contains(&CardType::Creature));

    let guild = ready(&mut g, 0, catalog::clan_guildmage());
    let land = ready(&mut g, 0, catalog::forest());
    assert!(activate(&mut g, guild, 1, &[perm(land)]));
    assert!(is(&g, land, CreatureType::Elemental) && !is(&g, land, CreatureType::Shaman));

    let mut g = pod(2);
    script(&mut g, [DecisionAnswer::Mode(2)]);
    let clay = enters(&mut g, 0, catalog::primal_clay());
    assert!(is(&g, clay, CreatureType::Wall) && pt(&g, clay) == (1, 6));
}

/// Molten Sentry enters as one of its two bodies (CR 614.12).
#[test]
fn the_sentry_is_cast_in_a_coin() {
    let mut g = pod(2);
    let sentry = enters(&mut g, 0, catalog::molten_sentry());
    let body = (pt(&g, sentry), has(&g, sentry, Keyword::Haste), has(&g, sentry, Keyword::Defender));
    assert!([((5, 2), true, false), ((2, 5), false, true)].contains(&body), "{body:?}");
}

/// Wickerwing Effigy's flock.
#[test]
fn the_effigy_makes_birds() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::wickerwing_effigy());
    let ox = on_top(&mut g, 0, catalog::colossal_dreadmaw());
    assert!(cast_x(&mut g, ox, &[], None, None));
    assert_eq!(pt(&g, ox), (1, 1));
    assert!(has(&g, ox, Keyword::Flying) && has(&g, ox, Keyword::Trample) && is(&g, ox, CreatureType::Bird));
    let colors = g.computed_permanent(ox).unwrap().colors.clone();
    assert_eq!(colors.len(), 2, "black and green: {colors:?}");
}

/// Orcs, Mercenaries and Knights: whose, and which.
#[test]
fn anthems_reach_what_they_print() {
    let mut g = pod(2);
    let theirs = ready(&mut g, 1, catalog::ironclaw_orcs());
    let general = ready(&mut g, 0, catalog::orc_general());
    ready(&mut g, 0, catalog::raging_goblin());
    assert!(activate(&mut g, general, 0, &[]));
    assert_eq!((pt(&g, theirs), pt(&g, general)), ((3, 3), (2, 2)));

    let mut g = pod(2);
    let driver = enters(&mut g, 0, catalog::phyrexian_driver());
    assert_eq!(pt(&g, driver), (1, 1), "\"other\" Mercenaries");
}

/// Heroic Defiance fails a host of the most common color.
#[test]
fn defiance_is_for_the_uncommon() {
    let mut g = pod(2);
    let grizzly = ready(&mut g, 0, bear());
    let aura = ready(&mut g, 0, catalog::heroic_defiance());
    g.battlefield_find_mut(aura).unwrap().attached_to = Some(grizzly);
    ready(&mut g, 0, bear());
    assert_eq!(pt(&g, grizzly), (2, 2));
    for _ in 0..3 {
        ready(&mut g, 1, catalog::serra_angel());
    }
    assert_eq!(pt(&g, grizzly), (5, 5));
}

/// Favorable Destiny asks after the host's controller; Essence Leak bills them.
#[test]
fn auras_on_the_other_side() {
    let mut g = pod(2);
    let theirs = ready(&mut g, 1, bear());
    let destiny = ready(&mut g, 0, catalog::favorable_destiny());
    g.battlefield_find_mut(destiny).unwrap().attached_to = Some(theirs);
    ready(&mut g, 0, bear());
    assert!(!has(&g, theirs, Keyword::Shroud));
    ready(&mut g, 1, bear());
    assert!(has(&g, theirs, Keyword::Shroud));

    let mut g = pod(2);
    let theirs = ready(&mut g, 1, bear());
    let leak = ready(&mut g, 0, catalog::essence_leak());
    g.battlefield_find_mut(leak).unwrap().attached_to = Some(theirs);
    flood(&mut g, 0);
    upkeep(&mut g, 0);
    assert!(on_board(&g, theirs));
    upkeep(&mut g, 1);
    assert!(!on_board(&g, theirs), "its controller has nothing to pay with");
}

/// Remove Enchantments reaches the Auras on your permanents.
#[test]
fn remove_enchantments_takes_auras_off_yours() {
    let mut g = pod(2);
    let mine = ready(&mut g, 0, bear());
    let pacifism = ready(&mut g, 1, catalog::pacifism());
    g.battlefield_find_mut(pacifism).unwrap().attached_to = Some(mine);
    let own = ready(&mut g, 0, catalog::holy_strength());
    g.battlefield_find_mut(own).unwrap().attached_to = Some(mine);
    cast(&mut g, catalog::remove_enchantments(), &[]);
    assert!(in_graveyard(&g, 1, pacifism) && in_hand(&g, 0, own));
}

/// Shambling Swarm's counters come off at the next end step.
#[test]
fn the_swarm_passes() {
    let mut g = pod(2);
    let ox = ready(&mut g, 1, catalog::colossal_dreadmaw());
    let swarm = ready(&mut g, 0, catalog::shambling_swarm());
    destroy(&mut g, swarm);
    assert_eq!(count(&g, ox, CounterType::MinusOneMinusOne), 3);
    end_step(&mut g, 0);
    assert_eq!(count(&g, ox, CounterType::MinusOneMinusOne), 0);
}

/// Triassic Egg hatches from the hand as well.
#[test]
fn the_egg_hatches_from_the_hand() {
    let mut g = pod(2);
    let egg = ready(&mut g, 0, catalog::triassic_egg());
    g.battlefield_find_mut(egg).unwrap().add_counters(CounterType::Hatchling, 2);
    let ox = hand(&mut g, 0, catalog::colossal_dreadmaw());
    script(&mut g, [DecisionAnswer::Cards(vec![ox])]);
    assert!(activate_x(&mut g, egg, 1, &[], None, Some(0)));
    assert!(on_board(&g, ox));
}

// ── Hands and libraries ─────────────────────────────────────────────────────

/// Encroach takes one; Hint of Insanity takes duplicates; Forget pays back what was discarded.
#[test]
fn hands_lose_what_is_printed() {
    let mut g = pod(2);
    for _ in 0..2 {
        hand(&mut g, 1, catalog::seat_of_the_synod());
    }
    cast(&mut g, catalog::encroach(), &[Target::Player(1)]);
    assert_eq!(cards(&g, 1), 1);

    let mut g = pod(2);
    ready(&mut g, 0, catalog::serra_angel());
    ready(&mut g, 0, catalog::serra_angel());
    let angel = hand(&mut g, 1, catalog::serra_angel());
    hand(&mut g, 1, bear());
    hand(&mut g, 1, bear());
    cast(&mut g, catalog::hint_of_insanity(), &[Target::Player(1)]);
    assert!(in_hand(&g, 1, angel) && cards(&g, 1) == 1);

    let mut g = pod(2);
    for _ in 0..3 {
        g.add_card_to_library(1, bear());
    }
    hand(&mut g, 1, bear());
    cast(&mut g, catalog::forget(), &[Target::Player(1)]);
    assert_eq!(cards(&g, 1), 1);
}

/// Hanabi Blast is back in hand before the random discard.
#[test]
fn the_blast_may_discard_itself() {
    let mut g = pod(2);
    let blast = cast(&mut g, catalog::hanabi_blast(), &[Target::Player(1)]);
    assert!(in_graveyard(&g, 0, blast) && cards(&g, 0) == 0);
}

/// Discover the Formula: three nonland cards, each {1} cheaper for good.
#[test]
fn the_formula_is_sought() {
    let mut g = pod(2);
    for _ in 0..3 {
        g.add_card_to_library(0, catalog::serra_angel());
        g.add_card_to_library(0, catalog::plains());
    }
    cast(&mut g, catalog::discover_the_formula(), &[]);
    assert_eq!(cards(&g, 0), 3);
    let angel = g.players[0].hand[0].id;
    assert_eq!(g.players[0].hand[0].definition.name, "Serra Angel");
    g.players[0].mana_pool = Default::default();
    g.players[0].mana_pool.add(crabomination::mana::Color::White, 4);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastSpell {
        card_id: angel,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .unwrap();
}

/// Relentless Pursuit takes one creature and one land; Gurmag Drowner's rest is milled.
#[test]
fn piles_go_where_they_say() {
    let mut g = pod(2);
    for _ in 0..4 {
        on_top(&mut g, 0, bear());
    }
    cast(&mut g, catalog::relentless_pursuit(), &[]);
    assert_eq!(cards(&g, 0), 1, "never two creatures");

    let mut g = pod(2);
    for _ in 0..4 {
        on_top(&mut g, 0, catalog::serra_angel());
    }
    let fodder = ready(&mut g, 0, bear());
    script(&mut g, [yes(), DecisionAnswer::Cards(vec![fodder])]);
    enters(&mut g, 0, catalog::gurmag_drowner());
    let binned = g.players[0].graveyard.iter().filter(|c| c.definition.name == "Serra Angel").count();
    assert_eq!((cards(&g, 0), binned), (1, 3));
}

/// Frostpyre Arcanist may name any card in the graveyard.
#[test]
fn the_arcanist_matches_any_name() {
    let mut g = pod(2);
    bury(&mut g, 0, catalog::opt());
    bury(&mut g, 0, catalog::lightning_bolt());
    let bolt = g.add_card_to_library(0, catalog::lightning_bolt());
    script(&mut g, [DecisionAnswer::Search(Some(bolt))]);
    enters(&mut g, 0, catalog::frostpyre_arcanist());
    assert!(in_hand(&g, 0, bolt));
}

// ── "Attached to this", seated cards, frozen rows ───────────────────────────

/// "Attached to it" is this creature's own gear (Shagrat, Three Dog), and Snowblind finds its host.
#[test]
fn attached_to_this_one() {
    let on = |g: &mut GameState, seat: usize, def: CardDefinition, host: CardId| {
        let id = ready(g, seat, def);
        g.battlefield_find_mut(id).unwrap().attached_to = Some(host);
        id
    };
    let mut g = pod(2);
    let shagrat = ready(&mut g, 0, catalog::shagrat_loot_bearer());
    let other = ready(&mut g, 0, bear());
    on(&mut g, 0, catalog::bonesplitter(), other);
    assert!(attack(&mut g, shagrat, 1));
    drain_stack(&mut g);
    let armies = g.battlefield.iter().filter(|c| is(&g, c.id, CreatureType::Army)).count();
    let stolen = g.battlefield.iter().filter(|c| c.attached_to == Some(shagrat)).count();
    assert_eq!(armies, stolen, "one Orc per Equipment on Shagrat");

    let mut g = pod(2);
    let dog = ready(&mut g, 0, catalog::three_dog_galaxy_news_dj());
    let other = ready(&mut g, 0, bear());
    let aura = on(&mut g, 0, catalog::unholy_strength(), other);
    flood(&mut g, 0);
    script(&mut g, [yes()]);
    assert!(attack(&mut g, dog, 1));
    drain_stack(&mut g);
    assert!(on_board(&g, aura), "that Aura isn't on Three Dog");
}

/// Hog-Monkey wants a +1/+1 counter, not any counter.
#[test]
fn seated_text() {
    let mut g = pod(2);
    let pig = ready(&mut g, 0, catalog::hog_monkey());
    let grizzly = ready(&mut g, 0, bear());
    g.battlefield_find_mut(grizzly).unwrap().add_counters(CounterType::Charge, 1);
    begin(&mut g, 0, TurnStep::BeginCombat);
    drain_stack(&mut g);
    assert!(!has(&g, grizzly, Keyword::Menace) && !has(&g, pig, Keyword::Menace));
}

/// Concerted Effort shares landwalk and protection too.
#[test]
fn effort_is_concerted() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::concerted_effort());
    let knight = ready(&mut g, 0, catalog::white_knight());
    let grizzly = ready(&mut g, 0, bear());
    until(&mut g, 1, TurnStep::Draw);
    let black = Keyword::Protection(crabomination::mana::Color::Black);
    assert!(has(&g, knight, black.clone()) && has(&g, grizzly, black));
    assert!(!has(&g, grizzly, Keyword::Flying));
}

/// Tome of the Infinite conjures a page of its spellbook, castable with any colour.
#[test]
fn the_tome_opens() {
    let mut g = pod(2);
    let tome = ready(&mut g, 0, catalog::tome_of_the_infinite());
    let deck = g.players[0].library.len();
    assert!(activate(&mut g, tome, 0, &[]));
    assert_eq!((cards(&g, 0), g.players[0].library.len()), (1, deck));
    assert!(g.players[0].hand[0].definition.keywords.contains(&Keyword::Prismatic));
}

/// Stonehide Ancient's Warning Tremor waits for the next Dragon spell, whichever turn.
#[test]
fn the_next_dragon_is_cheaper() {
    use crabomination::card::SelectionRequirement as R;
    let mut g = pod(2);
    let mine = ready(&mut g, 0, bear());
    let grant = Effect::GrantNextMatchingSpellDiscountThisTurn {
        filter: R::HasCreatureType(CreatureType::Dragon),
        amount: 2,
        lasting: true,
    };
    resolve(&mut g, &grant, mine, 0);
    until(&mut g, 1, TurnStep::Draw);
    assert_eq!(g.players[0].lasting_spell_discounts.len(), 1);
    until(&mut g, 0, TurnStep::PreCombatMain);
    cast(&mut g, bear(), &[]);
    assert_eq!(g.players[0].lasting_spell_discounts.len(), 1, "no Dragon");
    cast(&mut g, catalog::shivan_dragon(), &[]);
    assert!(g.players[0].lasting_spell_discounts.is_empty());
}

/// The Commander texts: Myr Battlesphere taps as many Myr as you like; Locker Room draws each combat.
#[test]
fn frozen_cards_read_right_in_commander() {
    use crabomination::catalog::commander_text;
    let text = |d: CardDefinition| commander_text(&d).unwrap_or(d);
    let mut g = pod(2);
    let sphere = ready(&mut g, 0, text(catalog::myr_battlesphere()));
    let myr: Vec<CardId> = (0..3).map(|_| ready(&mut g, 0, catalog::myr_enforcer())).collect();
    script(&mut g, [DecisionAnswer::Cards(myr[..2].to_vec())]);
    assert!(attack(&mut g, sphere, 1));
    drain_stack(&mut g);
    assert_eq!((pt(&g, sphere), life(&g, 1)), ((6, 7), 18));

    let warden = text(catalog::crowd_control_warden());
    assert!(warden.triggered_abilities.is_empty() && warden.as_turned_face_up.is_some());
}

/// Nissa digs the second time the ability resolves, whether or not the lands were played.
#[test]
fn nissa_digs_on_the_second_resolution() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::nissa_resurgent_animist());
    let elf = on_top(&mut g, 0, catalog::llanowar_elves());
    enters(&mut g, 0, catalog::forest());
    assert!(!in_hand(&g, 0, elf));
    enters(&mut g, 0, catalog::forest());
    assert!(in_hand(&g, 0, elf));
}

/// Juju Bubble pops for a card played, not for a land put onto the battlefield (CR 305.4).
#[test]
fn a_fetched_land_is_not_played() {
    let mut g = pod(2);
    let bubble = ready(&mut g, 0, catalog::juju_bubble());
    enters(&mut g, 0, catalog::forest());
    assert!(on_board(&g, bubble));
    let land = hand(&mut g, 0, catalog::forest());
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::PlayLand(land)).unwrap();
    drain_stack(&mut g);
    assert!(!on_board(&g, bubble));
}

/// Bronze Cudgels counts resolutions: two activations stacked give +1 and +2.
#[test]
fn cudgels_count_resolutions() {
    let mut g = pod(2);
    let grizzly = ready(&mut g, 0, bear());
    let cudgels = ready(&mut g, 0, catalog::bronze_cudgels());
    g.battlefield_find_mut(cudgels).unwrap().attached_to = Some(grizzly);
    flood(&mut g, 0);
    for _ in 0..2 {
        g.priority.player_with_priority = 0;
        g.perform_action(GameAction::ActivateAbility {
            card_id: cudgels,
            ability_index: 0,
            target: None,
            additional_targets: vec![],
            x_value: None,
            mode: None,
        })
        .unwrap();
    }
    assert_eq!(g.stack.len(), 2);
    drain_stack(&mut g);
    assert_eq!(pt(&g, grizzly), (5, 2));
}
