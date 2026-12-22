//! `decks::cmdr_dec22_y` — Commander cards, the plain ones of ranks 27,700-32,664.

use crabomination::card::{CardDefinition, CardId, Keyword, LandType};
use crabomination::catalog;
use crabomination::decision::{DecisionAnswer, ScriptedDecider};
use crabomination::effect::{Effect, Selector};
use crabomination::game::types::{GameAction, Target, TurnStep};
use crabomination::game::*;
use crabomination::mana::Color;

fn pod(n: usize) -> GameState {
    let mut g = multi_player_game(n);
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    for seat in 0..n {
        for _ in 0..10 {
            g.add_card_to_library(seat, catalog::island());
        }
    }
    g
}

fn flood(g: &mut GameState, seat: usize) {
    for c in Color::ALL {
        g.players[seat].mana_pool.add(c, 5);
    }
    g.players[seat].mana_pool.add_colorless(10);
}

fn ready(g: &mut GameState, seat: usize, def: CardDefinition) -> CardId {
    let id = g.add_card_to_battlefield(seat, def);
    g.clear_sickness(id);
    id
}

fn cast(g: &mut GameState, def: CardDefinition, targets: &[Target]) -> CardId {
    let name = def.name;
    let id = g.add_card_to_hand(0, def);
    flood(g, 0);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastSpell {
        card_id: id,
        target: targets.first().cloned(),
        additional_targets: targets.iter().skip(1).cloned().collect(),
        mode: None,
        x_value: None,
    })
    .expect(name);
    drain_stack(g);
    id
}

fn destroy(g: &mut GameState, id: CardId) {
    let ctx = EffectContext::for_ability(id, 0, None);
    let ev = g.resolve_effect(&Effect::Destroy { what: Selector::This }, &ctx).unwrap();
    g.dispatch_triggers_for_events(&ev);
    drain_stack(g);
}

fn pt(g: &GameState, id: CardId) -> (i32, i32) {
    let c = g.computed_permanent(id).unwrap();
    (c.power, c.toughness)
}

fn has(g: &GameState, id: CardId, k: Keyword) -> bool {
    g.computed_permanent(id).unwrap().keywords().contains(&k)
}

fn perm(id: CardId) -> Target {
    Target::Permanent(id)
}

fn script(g: &mut GameState, answers: Vec<DecisionAnswer>) {
    g.decider = Box::new(ScriptedDecider::new(answers));
}

fn activate(g: &mut GameState, id: CardId, index: usize, targets: &[Target]) -> bool {
    flood(g, 0);
    g.priority.player_with_priority = 0;
    let ok = g
        .perform_action(GameAction::ActivateAbility {
            card_id: id,
            ability_index: index,
            target: targets.first().cloned(),
            additional_targets: targets.iter().skip(1).cloned().collect(),
            x_value: None,
            mode: None,
        })
        .is_ok();
    drain_stack(g);
    ok
}

fn in_graveyard(g: &GameState, seat: usize, id: CardId) -> bool {
    g.players[seat].graveyard.iter().any(|c| c.id == id)
}

fn in_hand(g: &GameState, seat: usize, id: CardId) -> bool {
    g.players[seat].hand.iter().any(|c| c.id == id)
}

fn attack(g: &mut GameState, attacker: CardId, seat: usize) {
    g.step = TurnStep::DeclareAttackers;
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker, target: AttackTarget::Player(seat) }]))
        .expect("attack");
    drain_stack(g);
}

fn hand(g: &mut GameState, seat: usize, def: CardDefinition) -> CardId {
    g.add_card_to_hand(seat, def)
}

fn on_board(g: &GameState, id: CardId) -> bool {
    g.battlefield_find(id).is_some()
}

fn life(g: &GameState, seat: usize) -> i32 {
    g.players[seat].life
}

type Def = fn() -> CardDefinition;

#[test]
fn creatures_enter_with_their_printed_body_and_keywords() {
    use Keyword::*;
    let table: &[(Def, i32, i32, &[Keyword])] = &[
        (catalog::mystic_of_the_hidden_way, 3, 2, &[Unblockable]),
        (catalog::bonded_horncrest, 5, 5, &[CantAttackOrBlockAlone]),
        (catalog::jackal_familiar, 2, 2, &[CantAttackOrBlockAlone]),
        (catalog::thunderhead_squadron, 3, 4, &[Convoke, Flying]),
        (catalog::faithbearer_paladin, 3, 4, &[Lifelink]),
        (catalog::willow_dryad, 1, 1, &[Landwalk(LandType::Forest)]),
        (catalog::pygmy_allosaurus, 2, 2, &[Landwalk(LandType::Swamp)]),
        (catalog::trained_jackal, 1, 2, &[]),
        (catalog::knight_of_the_tusk, 3, 7, &[Vigilance]),
        (catalog::veteran_cavalier, 2, 2, &[Vigilance]),
        (catalog::plover_knights, 3, 3, &[Flying, FirstStrike]),
        (catalog::soul_of_the_rapids, 3, 2, &[Flying, Hexproof]),
        (catalog::razorfield_thresher, 6, 4, &[]),
        (catalog::siege_mastodon, 3, 5, &[]),
        (catalog::terror_of_the_fairgrounds, 5, 2, &[]),
        (catalog::earth_elemental, 4, 5, &[]),
        (catalog::scoria_elemental, 6, 1, &[]),
        (catalog::summit_prowler, 4, 3, &[]),
        (catalog::southern_elephant, 3, 4, &[]),
        (catalog::trokin_high_guard, 3, 3, &[]),
        (catalog::imperial_outrider, 1, 5, &[]),
        (catalog::stormcrag_elemental, 5, 5, &[Trample]),
        (catalog::misthoof_kirin, 2, 1, &[Flying, Vigilance]),
        (catalog::glacial_stalker, 4, 5, &[]),
        (catalog::whip_spine_drake, 3, 3, &[Flying]),
        (catalog::seacoast_drake, 1, 3, &[Flying]),
        (catalog::soaring_drake, 2, 3, &[Flying]),
        (catalog::desert_drake, 2, 2, &[Flying]),
        (catalog::living_tempest, 3, 3, &[Flash, Flying]),
        (catalog::updraft_elemental, 1, 4, &[Flying]),
        (catalog::lucent_liminid, 3, 3, &[Flying]),
        (catalog::venerable_lammasu, 5, 4, &[Flying]),
        (catalog::craven_knight, 2, 2, &[CantBlock]),
        (catalog::tectonic_fiend, 7, 7, &[MustAttack]),
        (catalog::flamecore_elemental, 5, 4, &[]),
    ];
    for (def, p, t, keywords) in table {
        let mut g = pod(2);
        let id = cast(&mut g, def(), &[]);
        assert_eq!(pt(&g, id), (*p, *t), "{}", def().name);
        for k in *keywords {
            assert!(has(&g, id, k.clone()), "{} {k:?}", def().name);
        }
    }
}

#[test]
fn pump_spells_change_one_creature() {
    use Keyword::*;
    let table: &[(Def, i32, i32, Option<Keyword>)] = &[
        (catalog::ticked_off, 6, 4, Some(DoubleStrike)),
        (catalog::monstrify, 10, 8, None),
        (catalog::precise_strike, 7, 4, Some(FirstStrike)),
        (catalog::zealous_strike, 8, 6, Some(FirstStrike)),
        (catalog::skillful_lunge, 8, 4, Some(FirstStrike)),
        (catalog::fanatical_fever, 9, 4, Some(Trample)),
        (catalog::sangrite_surge, 9, 7, Some(DoubleStrike)),
        (catalog::snare_the_skies, 7, 5, Some(Reach)),
        (catalog::trailblazer, 6, 4, Some(Unblockable)),
        (catalog::qilins_blessing, 8, 6, None),
        (catalog::dark_remedy, 7, 7, None),
        (catalog::thrill_of_the_hunt, 7, 6, None),
        (catalog::howling_fury, 10, 4, None),
        (catalog::constricting_tendrils, 3, 4, None),
        (catalog::strangling_spores, 3, 1, None),
        (catalog::cruel_finality, 4, 2, None),
    ];
    for (def, p, t, keyword) in table {
        let mut g = pod(2);
        let wurm = ready(&mut g, 0, catalog::craw_wurm());
        let other = ready(&mut g, 0, catalog::craw_wurm());
        cast(&mut g, def(), &[perm(wurm)]);
        assert_eq!((pt(&g, wurm), pt(&g, other)), ((*p, *t), (6, 4)), "{}", def().name);
        assert!(keyword.clone().is_none_or(|k| has(&g, wurm, k)), "{}", def().name);
    }
}

#[test]
fn team_pumps_reach_only_their_casters_creatures() {
    let table: &[(Def, i32, i32)] = &[
        (catalog::ethereal_guidance, 4, 3),
        (catalog::steadfastness, 2, 5),
        (catalog::chorus_of_woe, 3, 2),
        (catalog::warriors_charge, 3, 3),
    ];
    for (def, p, t) in table {
        let mut g = pod(3);
        let (mine, theirs) = (ready(&mut g, 0, catalog::grizzly_bears()), ready(&mut g, 2, catalog::grizzly_bears()));
        cast(&mut g, def(), &[]);
        assert_eq!((pt(&g, mine), pt(&g, theirs)), ((*p, *t), (2, 2)), "{}", def().name);
    }
}

#[test]
fn burn_hits_the_chosen_player_and_pays_its_caster() {
    let table: &[(Def, i32, i32)] = &[
        (catalog::dark_nourishment, 3, 3),
        (catalog::unfriendly_fire, 4, 0),
        (catalog::bee_sting, 2, 0),
        (catalog::scorching_spear, 1, 0),
        (catalog::fires_of_undeath, 2, 0),
        (catalog::burning_fields, 5, 0),
        (catalog::cleansing_screech, 4, 0),
        (catalog::kiss_of_death, 4, 4),
        (catalog::stolen_grain, 5, 5),
    ];
    for (def, damage, gain) in table {
        let mut g = pod(3);
        cast(&mut g, def(), &[Target::Player(2)]);
        assert_eq!((life(&g, 0), life(&g, 1), life(&g, 2)), (20 + gain, 20, 20 - damage), "{}", def().name);
    }
}

#[test]
fn sweeping_fires_hit_every_creature_and_player() {
    for (def, damage) in [(catalog::fire_tempest as Def, 6), (catalog::dakmor_plague as Def, 3)] {
        let mut g = pod(3);
        let (bear, wurm) = (ready(&mut g, 1, catalog::grizzly_bears()), ready(&mut g, 0, catalog::craw_wurm()));
        cast(&mut g, def(), &[]);
        assert!(!on_board(&g, bear));
        assert_eq!(on_board(&g, wurm), damage < 4);
        assert!((0..3).all(|s| life(&g, s) == 20 - damage), "{}", def().name);
    }
}

#[test]
fn removal_takes_what_it_may_target() {
    let table: &[(Def, Def, i32)] = &[
        (catalog::hand_of_death, catalog::craw_wurm, 0),
        (catalog::daring_demolition, catalog::craw_wurm, 0),
        (catalog::fiery_finish, catalog::craw_wurm, 0),
        (catalog::flatten, catalog::craw_wurm, 0),
        (catalog::poison_arrow, catalog::craw_wurm, 3),
        (catalog::dark_offering, catalog::craw_wurm, 3),
        (catalog::pierce_the_sky, catalog::venerable_lammasu, 0),
        (catalog::leaf_arrow, catalog::soaring_drake, 0),
        (catalog::volcanic_submersion, catalog::island, 0),
        (catalog::drain_the_well, catalog::island, 2),
    ];
    for (def, victim, gain) in table {
        let mut g = pod(2);
        let id = ready(&mut g, 1, victim());
        cast(&mut g, def(), &[perm(id)]);
        assert!(in_graveyard(&g, 1, id), "{}", def().name);
        assert_eq!(life(&g, 0), 20 + gain, "{}", def().name);
    }
}

/// CR 601.2c: a target must meet the spell's restriction as it is chosen.
#[test]
fn removal_refuses_what_it_may_not_target() {
    let table: &[(Def, Def)] = &[
        (catalog::hand_of_death, catalog::craven_knight),
        (catalog::poison_arrow, catalog::craven_knight),
        (catalog::dark_offering, catalog::craven_knight),
        (catalog::pierce_the_sky, catalog::craw_wurm),
        (catalog::leaf_arrow, catalog::craw_wurm),
        (catalog::vengeance, catalog::craw_wurm),
        (catalog::slash_of_talons, catalog::craw_wurm),
        (catalog::hamato_ninpo, catalog::craw_wurm),
        (catalog::burning_oil, catalog::craw_wurm),
        (catalog::void_squall, catalog::island),
        (catalog::volcanic_submersion, catalog::craw_wurm),
    ];
    for (def, other) in table {
        let mut g = pod(2);
        let id = ready(&mut g, 1, other());
        let spell = hand(&mut g, 0, def());
        flood(&mut g, 0);
        let cast = g.perform_action(GameAction::CastSpell {
            card_id: spell,
            target: Some(perm(id)),
            additional_targets: vec![],
            mode: None,
            x_value: None,
        });
        assert!(cast.is_err(), "{}", def().name);
    }
}

#[test]
fn combat_burn_hits_attackers_and_vengeance_the_tapped() {
    for def in [
        catalog::slash_of_talons as Def,
        catalog::hamato_ninpo as Def,
        catalog::burning_oil as Def,
        catalog::vengeance as Def,
    ] {
        let mut g = pod(2);
        let bear = ready(&mut g, 0, catalog::grizzly_bears());
        attack(&mut g, bear, 1);
        if def().is_sorcery() {
            g.step = TurnStep::PostCombatMain;
        }
        cast(&mut g, def(), &[perm(bear)]);
        assert!(in_graveyard(&g, 0, bear), "{}", def().name);
    }
}

#[test]
fn void_squall_bounces_a_nonland_permanent() {
    let mut g = pod(2);
    let id = ready(&mut g, 1, catalog::craw_wurm());
    cast(&mut g, catalog::void_squall(), &[perm(id)]);
    assert!(in_hand(&g, 1, id));
}

#[test]
fn preemptive_strike_counters_only_creature_spells() {
    for (def, countered) in [(catalog::craw_wurm as Def, true), (catalog::touch_of_brilliance as Def, false)] {
        let mut g = pod(2);
        let spell = hand(&mut g, 0, def());
        flood(&mut g, 0);
        let act = |card_id, target| GameAction::CastSpell {
            card_id,
            target,
            additional_targets: vec![],
            mode: None,
            x_value: None,
        };
        g.perform_action(act(spell, None)).unwrap();
        let strike = hand(&mut g, 1, catalog::preemptive_strike());
        flood(&mut g, 1);
        g.priority.player_with_priority = 1;
        assert_eq!(g.perform_action(act(strike, Some(perm(spell)))).is_ok(), countered);
        drain_stack(&mut g);
        assert_eq!(on_board(&g, spell), false);
        assert!(in_graveyard(&g, 0, spell));
    }
}

#[test]
fn life_and_card_spells_pay_out() {
    for (def, gain, cards) in [
        (catalog::natural_spring as Def, 8, 0),
        (catalog::spring_of_eternal_peace as Def, 8, 0),
        (catalog::touch_of_brilliance as Def, 0, 2),
    ] {
        let mut g = pod(2);
        let targets = [Target::Player(0)];
        cast(&mut g, def(), if def().name == "Natural Spring" { &targets } else { &[] });
        assert_eq!((life(&g, 0), g.players[0].hand.len()), (20 + gain, cards), "{}", def().name);
    }
}

#[test]
fn creatures_pump_themselves() {
    use Keyword::*;
    let table: &[(Def, usize, i32, i32, Option<Keyword>)] = &[
        (catalog::augmenting_automaton, 0, 2, 2, None),
        (catalog::verdant_automaton, 0, 2, 3, None),
        (catalog::bastion_mastodon, 0, 4, 5, Some(Vigilance)),
        (catalog::white_shield_crusader, 0, 2, 1, Some(Flying)),
        (catalog::white_shield_crusader, 1, 3, 1, None),
        (catalog::char_rumbler, 0, 0, 3, Some(DoubleStrike)),
        (catalog::granite_gargoyle, 0, 2, 3, None),
        (catalog::basalt_gargoyle, 0, 3, 3, None),
        (catalog::darklit_gargoyle, 0, 3, 1, None),
        (catalog::watercourser, 0, 3, 2, None),
        (catalog::scion_of_glaciers, 0, 3, 4, None),
        (catalog::shambling_strider, 0, 6, 4, None),
        (catalog::talonrend, 0, 1, 4, None),
        (catalog::leaping_master, 0, 2, 1, Some(Flying)),
        (catalog::cloudheath_drake, 0, 3, 3, Some(Vigilance)),
        (catalog::narstad_scrapper, 0, 4, 3, None),
        (catalog::knight_of_the_skyward_eye, 0, 5, 5, None),
        (catalog::blistering_dieflyn, 0, 1, 1, None),
        (catalog::folk_of_the_pines, 0, 3, 5, None),
    ];
    for (def, index, p, t, keyword) in table {
        let mut g = pod(2);
        let id = ready(&mut g, 0, def());
        assert!(activate(&mut g, id, *index, &[]), "{}", def().name);
        assert_eq!(pt(&g, id), (*p, *t), "{}", def().name);
        assert!(keyword.clone().is_none_or(|k| has(&g, id, k)), "{}", def().name);
    }
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::knight_of_the_skyward_eye());
    assert!(activate(&mut g, id, 0, &[]) && !activate(&mut g, id, 0, &[]));
}

#[test]
fn permanents_pump_or_shrink_a_target() {
    use Keyword::*;
    let table: &[(Def, i32, i32, Option<Keyword>, bool)] = &[
        (catalog::bloodtallow_candle, 1, -1, None, false),
        (catalog::elven_lyre, 8, 6, None, false),
        (catalog::noble_steeds, 6, 4, Some(FirstStrike), true),
        (catalog::war_chariot, 6, 4, Some(Trample), true),
        (catalog::fyndhorn_bow, 6, 4, Some(FirstStrike), true),
    ];
    for (def, p, t, keyword, stays) in table {
        let mut g = pod(2);
        let (id, wurm) = (ready(&mut g, 0, def()), ready(&mut g, 0, catalog::craw_wurm()));
        assert!(activate(&mut g, id, 0, &[perm(wurm)]), "{}", def().name);
        assert_eq!(on_board(&g, id), *stays, "{}", def().name);
        if *t > 0 {
            assert_eq!(pt(&g, wurm), (*p, *t), "{}", def().name);
        } else {
            assert!(!on_board(&g, wurm));
        }
        assert!(keyword.clone().is_none_or(|k| has(&g, wurm, k)), "{}", def().name);
    }
}

#[test]
fn abilities_burn_scry_draw_and_filter() {
    for (def, damage, stays) in [
        (catalog::volcanic_rambler as Def, 1, true),
        (catalog::scaldkin as Def, 2, false),
        (catalog::fireforgers_puzzleknot as Def, 1, false),
    ] {
        let mut g = pod(3);
        let id = ready(&mut g, 0, def());
        assert!(activate(&mut g, id, 0, &[Target::Player(2)]), "{}", def().name);
        assert_eq!((life(&g, 1), life(&g, 2), on_board(&g, id)), (20, 20 - damage, stays), "{}", def().name);
    }
    for (def, cards) in [
        (catalog::scepter_of_insight as Def, 1),
        (catalog::pendulum_of_patterns as Def, 1),
        (catalog::watchful_automaton as Def, 0),
    ] {
        let mut g = pod(2);
        let id = ready(&mut g, 0, def());
        assert!(activate(&mut g, id, 0, &[]), "{}", def().name);
        assert_eq!(g.players[0].hand.len(), cards, "{}", def().name);
    }
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::celestial_prism());
    assert!(activate(&mut g, id, 0, &[]));
    assert_eq!(g.players[0].mana_pool.total(), 25 + 10 - 2 + 1);
}

#[test]
fn bloodpyre_elemental_erupts_only_as_a_sorcery() {
    let mut g = pod(2);
    let (id, wurm) = (ready(&mut g, 0, catalog::bloodpyre_elemental()), ready(&mut g, 1, catalog::craw_wurm()));
    g.step = TurnStep::Upkeep;
    assert!(!activate(&mut g, id, 0, &[perm(wurm)]));
    g.step = TurnStep::PreCombatMain;
    assert!(activate(&mut g, id, 0, &[perm(wurm)]));
    assert!(!on_board(&g, id) && !on_board(&g, wurm));
}

#[test]
fn arrivals_and_departures_trigger() {
    use Keyword::*;
    for (def, p, t, keyword) in [
        (catalog::cavalry_drillmaster as Def, 8, 4, Some(FirstStrike)),
        (catalog::bogardan_rager as Def, 10, 4, None),
        (catalog::herald_of_the_fair as Def, 7, 5, None),
        (catalog::fervent_cathar as Def, 6, 4, Some(CantBlock)),
    ] {
        let mut g = pod(2);
        let seat = usize::from(def().name == "Fervent Cathar");
        let wurm = ready(&mut g, seat, catalog::craw_wurm());
        script(&mut g, vec![DecisionAnswer::Target(perm(wurm))]);
        cast(&mut g, def(), &[]);
        assert_eq!(pt(&g, wurm), (p, t), "{}", def().name);
        assert!(keyword.is_none_or(|k| has(&g, wurm, k)), "{}", def().name);
    }
    let mut g = pod(2);
    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    cast(&mut g, catalog::dakmor_lancer(), &[]);
    assert!(in_graveyard(&g, 1, wurm));
    cast(&mut g, catalog::gryff_vanguard(), &[]);
    assert_eq!(g.players[0].hand.len(), 1);
    let drake = ready(&mut g, 0, catalog::messenger_drake());
    destroy(&mut g, drake);
    assert_eq!(g.players[0].hand.len(), 2);
    cast(&mut g, catalog::pendulum_of_patterns(), &[]);
    assert_eq!(life(&g, 0), 23);
}

#[test]
fn chasm_drake_lifts_an_ally_as_it_attacks() {
    let mut g = pod(2);
    let (drake, wurm) = (ready(&mut g, 0, catalog::chasm_drake()), ready(&mut g, 0, catalog::craw_wurm()));
    script(&mut g, vec![DecisionAnswer::Target(perm(wurm))]);
    attack(&mut g, drake, 1);
    assert!(has(&g, wurm, Keyword::Flying));
}
