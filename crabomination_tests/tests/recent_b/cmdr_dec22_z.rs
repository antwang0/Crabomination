//! `decks::cmdr_dec22_z` — Commander cards, more plain ones of ranks 27,706-32,676.

use crabomination::card::{CardDefinition, CardId, CounterType, Keyword, LandType};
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

fn p1p1(g: &GameState, id: CardId) -> u32 {
    g.battlefield_find(id).unwrap().counter_count(CounterType::PlusOnePlusOne)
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

fn tokens(g: &GameState, seat: usize) -> usize {
    g.battlefield.iter().filter(|c| c.is_token && c.controller == seat).count()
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

fn end_step(g: &mut GameState, seat: usize) {
    g.active_player_idx = seat;
    g.step = TurnStep::End;
    g.fire_step_triggers(TurnStep::End);
    drain_stack(g);
}

fn upkeep(g: &mut GameState, seat: usize) {
    g.active_player_idx = seat;
    g.step = TurnStep::Upkeep;
    g.fire_step_triggers(TurnStep::Upkeep);
    drain_stack(g);
}

type Def = fn() -> CardDefinition;

/// What an activation cost eats besides mana and the source.
#[derive(Clone, Copy)]
enum Fodder {
    None,
    Discard,
    Artifact,
    Creature,
    Land,
}

fn feed(g: &mut GameState, fodder: Fodder) {
    match fodder {
        Fodder::None => {}
        Fodder::Discard => drop(hand(g, 0, catalog::island())),
        Fodder::Artifact => drop(ready(g, 0, catalog::sol_ring())),
        Fodder::Creature => drop(ready(g, 0, catalog::grizzly_bears())),
        Fodder::Land => drop(ready(g, 0, catalog::island())),
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Fate {
    Destroyed,
    Bounced,
    Tapped,
}

/// (card, power, toughness, enters tapped, keywords) as printed, the counters
/// it enters with included.
#[test]
fn creatures_enter_with_their_printed_body_and_keywords() {
    use Keyword::*;
    let table: &[(Def, i32, i32, bool, &[Keyword])] = &[
        (catalog::rhox_oracle, 4, 2, false, &[]),
        (catalog::aerial_engineer, 2, 4, false, &[]),
        (catalog::sky_eel_school, 3, 3, false, &[Flying]),
        (catalog::exultant_cultist, 2, 2, false, &[]),
        (catalog::goblin_commando, 2, 2, false, &[]),
        (catalog::sledding_otter_penguin, 2, 3, false, &[]),
        (catalog::bant_battlemage, 2, 2, false, &[]),
        (catalog::deadshot_minotaur, 3, 4, false, &[]),
        (catalog::rabid_bloodsucker, 3, 2, false, &[Flying]),
        (catalog::goblin_raider, 2, 2, false, &[CantBlock]),
        (catalog::custodian_of_the_trove, 2, 5, true, &[Defender]),
        (catalog::vensers_sliver, 3, 3, false, &[]),
        (catalog::elgaud_inquisitor, 2, 2, false, &[Lifelink]),
        (catalog::guardian_lions, 1, 6, false, &[Vigilance]),
        (catalog::guardian_of_pilgrims, 2, 2, false, &[]),
        (catalog::sigiled_behemoth, 5, 4, false, &[]),
        (catalog::drudge_reavers, 2, 1, false, &[Flash]),
        (catalog::bloodborn_scoundrels, 4, 4, false, &[Assist]),
        (catalog::old_ghastbark, 3, 6, false, &[]),
        (catalog::rotting_fensnake, 5, 1, false, &[]),
        (catalog::bogstomper, 6, 5, false, &[]),
        (catalog::furtive_analyst, 1, 4, false, &[Vigilance]),
        (catalog::ravenous_bloodseeker, 1, 3, false, &[]),
        (catalog::stoic_builder, 2, 3, false, &[]),
        (catalog::rust_monster, 2, 1, false, &[FirstStrike]),
        (catalog::citywatch_sphinx, 5, 4, false, &[Flying]),
        (catalog::hearthfire_hobgoblin, 2, 2, false, &[DoubleStrike]),
        (catalog::ramroller, 2, 3, false, &[MustAttack]),
        (catalog::vampire_noble, 3, 2, false, &[]),
        (catalog::deeptread_merrow, 2, 1, false, &[]),
        (catalog::gaeas_protector, 4, 2, false, &[]),
        (catalog::thorn_thrash_viashino, 2, 2, false, &[Devour(2)]),
        (catalog::vigilant_baloth, 5, 5, false, &[Vigilance]),
        (catalog::whirlwind_adept, 4, 2, false, &[Hexproof, Prowess]),
        (catalog::shambling_attendants, 3, 5, false, &[Delve, Deathtouch]),
        (catalog::flamekin_brawler, 0, 2, false, &[]),
        (catalog::enlightened_maniac, 0, 2, false, &[]),
        (catalog::wind_strider, 3, 3, false, &[Flash, Flying]),
        (catalog::queens_bay_soldier, 2, 2, false, &[]),
        (catalog::seer_of_the_last_tomorrow, 1, 4, false, &[]),
        (catalog::rhox_war_monk, 3, 4, false, &[Lifelink]),
        (catalog::segmented_krotiq, 6, 5, false, &[]),
        (catalog::niblis_of_dusk, 2, 1, false, &[Flying, Prowess]),
        (catalog::vampire_champion, 3, 3, false, &[Deathtouch]),
        (catalog::nimble_birdsticker, 2, 3, false, &[Reach]),
        (catalog::blood_ogre, 2, 2, false, &[Bloodthirst(1), FirstStrike]),
        (catalog::nearheath_stalker, 4, 1, false, &[Undying]),
        (catalog::barbarian_general, 3, 2, false, &[Horsemanship]),
        (catalog::darkslick_drake, 2, 4, false, &[Flying]),
        (catalog::vampire_warlord, 4, 2, false, &[]),
        (catalog::gorger_wurm, 5, 5, false, &[Devour(1)]),
        (catalog::ringwarden_owl, 3, 3, false, &[Flying, Prowess]),
        (catalog::ember_weaver, 2, 3, false, &[Reach]),
        (catalog::scrapskin_drake, 2, 3, false, &[Flying]),
        (catalog::roc_hunter, 3, 1, false, &[Reach]),
        (catalog::watcher_in_the_mist, 3, 4, false, &[Flying]),
        (catalog::scrounger_of_souls, 3, 4, false, &[Lifelink]),
        (catalog::aven_battle_priest, 3, 3, false, &[Flying]),
        (catalog::colorful_feiyi_sparrow, 1, 3, false, &[Flying]),
        (catalog::naga_oracle, 2, 4, false, &[]),
        (catalog::two_headed_zombie, 4, 2, false, &[Menace]),
        (catalog::rhox_maulers, 4, 4, false, &[Trample]),
        (catalog::neurok_replica, 1, 4, false, &[]),
        (catalog::masked_blackguard, 2, 1, false, &[Flash]),
        (catalog::giltgrove_stalker, 2, 1, false, &[]),
        (catalog::aven_reedstalker, 2, 3, false, &[Flash, Flying]),
        (catalog::nacatl_outlander, 2, 2, false, &[Protection(Color::Blue)]),
        (catalog::hulking_devil, 5, 2, false, &[]),
        (catalog::hostile_minotaur, 3, 3, false, &[Haste]),
        (catalog::jungle_lion, 2, 1, false, &[CantBlock]),
        (catalog::valiant_guard, 0, 3, false, &[]),
        (catalog::sentinels_of_glen_elendra, 2, 3, false, &[Flash, Flying]),
        (catalog::renegade_demon, 5, 3, false, &[]),
        (catalog::sea_gate_banneret, 1, 2, false, &[]),
        (catalog::stalker_hag, 3, 2, false, &[Landwalk(LandType::Swamp), Landwalk(LandType::Forest)]),
        (catalog::vithian_renegades, 3, 2, false, &[]),
        (catalog::akroan_sergeant, 2, 2, false, &[FirstStrike]),
        (catalog::turntimber_ascetic, 5, 4, false, &[]),
        (catalog::carrion_screecher, 3, 1, false, &[Flying]),
        (catalog::loxodon_line_breaker, 3, 2, false, &[]),
        (catalog::imperial_lancer, 1, 1, false, &[]),
        (catalog::bull_hippo, 3, 3, false, &[Landwalk(LandType::Island)]),
        (catalog::oxidda_scrapmelter, 3, 3, false, &[]),
        (catalog::zealous_guardian, 1, 1, false, &[Flash]),
        (catalog::rotcrown_ghoul, 3, 3, false, &[]),
        (catalog::ravenous_harpy, 1, 2, false, &[Flying]),
        (catalog::norwood_archers, 3, 3, false, &[Reach]),
        (catalog::spiteflame_witch, 2, 1, false, &[]),
        (catalog::ridged_kusite, 1, 1, false, &[]),
        (catalog::riverwheel_aerialists, 4, 5, false, &[Flying, Prowess]),
        (catalog::kinsbaile_skirmisher, 2, 2, false, &[]),
        (catalog::prized_elephant, 3, 3, false, &[]),
        (catalog::adarkar_sentinel, 3, 3, false, &[]),
        (catalog::voiceless_spirit, 2, 1, false, &[Flying, FirstStrike]),
        (catalog::those_who_serve, 2, 4, false, &[]),
        (catalog::wolf_cove_villager, 2, 2, true, &[]),
        (catalog::territorial_roc, 1, 3, false, &[Flying]),
        (catalog::straw_soldiers, 1, 3, false, &[]),
        (catalog::bastion_inventor, 4, 4, false, &[Improvise, Hexproof]),
        (catalog::toucan_puffin, 2, 2, false, &[Flying]),
        (catalog::gale_swooper, 3, 2, false, &[Flying]),
        (catalog::undersea_invader, 5, 6, true, &[Flash]),
        (catalog::shambling_ghoul, 2, 3, true, &[]),
        (catalog::wildwood_patrol, 4, 2, false, &[Trample]),
        (catalog::grixis_battlemage, 2, 2, false, &[]),
        (catalog::outland_boar, 4, 4, false, &[]),
        (catalog::niblis_of_the_mist, 2, 1, false, &[Flying]),
        (catalog::gore_swine, 4, 1, false, &[]),
        (catalog::seagraf_skaab, 1, 3, false, &[]),
        (catalog::regathan_firecat, 4, 1, false, &[]),
        (catalog::primal_huntbeast, 3, 3, false, &[Hexproof]),
        (catalog::order_of_leitbur, 2, 1, false, &[Protection(Color::Black)]),
        (catalog::zombie_outlander, 2, 2, false, &[Protection(Color::Green)]),
        (catalog::flinthoof_boar, 2, 2, false, &[]),
        (catalog::minotaur_abomination, 4, 6, false, &[]),
        (catalog::shambling_remains, 4, 3, false, &[CantBlock]),
        (catalog::gloomhunter, 2, 1, false, &[Flying]),
        (catalog::war_oracle, 3, 3, false, &[Lifelink]),
        (catalog::mountain_bandit, 1, 1, false, &[Haste]),
        (catalog::bastion_enforcer, 3, 2, false, &[]),
        (catalog::mage_ring_bully, 2, 2, false, &[Prowess, MustAttack]),
        (catalog::vizzerdrix, 6, 6, false, &[]),
        (catalog::kraul_raider, 2, 3, false, &[Menace]),
        (catalog::gilded_sentinel, 3, 3, false, &[]),
        (catalog::inescapable_brute, 3, 3, false, &[Wither]),
        (catalog::zodiac_snake, 2, 2, false, &[Landwalk(LandType::Swamp)]),
        (catalog::crooked_custodian, 3, 2, true, &[]),
        (catalog::goblin_outlander, 2, 2, false, &[Protection(Color::White)]),
        (catalog::enraged_giant, 4, 4, false, &[Improvise, Trample, Haste]),
        (catalog::sidisis_pet, 1, 4, false, &[Lifelink]),
        (catalog::bull_cerodon, 5, 5, false, &[Vigilance, Haste]),
        (catalog::weldfast_monitor, 3, 2, false, &[]),
        (catalog::valley_dasher, 2, 2, false, &[Haste, MustAttack]),
        (catalog::flowstone_kavu, 2, 3, false, &[Menace]),
        (catalog::enatu_golem, 3, 5, false, &[]),
        (catalog::hurler_cyclops, 5, 4, false, &[]),
        (catalog::zombie_goliath, 4, 3, false, &[]),
        (catalog::sultai_scavenger, 3, 3, false, &[Delve, Flying]),
        (catalog::kederekt_creeper, 2, 3, false, &[Menace, Deathtouch]),
        (catalog::kelinore_bat, 2, 1, false, &[Flying]),
        (catalog::yellow_scarves_general, 2, 2, false, &[Horsemanship, CantBlock]),
        (catalog::wall_of_pine_needles, 3, 3, false, &[Defender]),
        (catalog::flamekin_spitfire, 1, 1, false, &[]),
        (catalog::aven_sentry, 3, 2, false, &[Flying]),
        (catalog::thraben_purebloods, 3, 5, false, &[]),
        (catalog::spiderwig_boggart, 2, 2, false, &[]),
        (catalog::axegrinder_giant, 6, 4, false, &[]),
        (catalog::angel_of_light, 3, 3, false, &[Flying, Vigilance]),
        (catalog::sagu_archer, 2, 5, false, &[Reach]),
        (catalog::frostwind_invoker, 3, 3, false, &[Flying]),
        (catalog::undead_minotaur, 2, 3, false, &[]),
        (catalog::putrid_leech, 2, 2, false, &[]),
        (catalog::alaborn_trooper, 2, 3, false, &[]),
        (catalog::viashino_bladescout, 2, 1, false, &[Flash]),
        (catalog::blind_phantasm, 2, 3, false, &[]),
        (catalog::jedits_dragoons, 2, 5, false, &[Vigilance]),
        (catalog::thunder_wall, 0, 2, false, &[Defender, Flying]),
        (catalog::vampire_revenant, 3, 1, false, &[Flying]),
        (catalog::akoum_boulderfoot, 4, 5, false, &[]),
        (catalog::orcish_bloodpainter, 2, 1, false, &[]),
        (catalog::charging_binox, 7, 5, false, &[Assist, Trample]),
        (catalog::riveteers_initiate, 2, 2, false, &[]),
        (catalog::icatian_scout, 1, 1, false, &[]),
        (catalog::pterodon_knight, 3, 3, false, &[]),
        (catalog::ixallis_keeper, 2, 2, false, &[]),
        (catalog::wild_ox, 3, 3, false, &[Landwalk(LandType::Swamp)]),
        (catalog::toxic_abomination, 3, 2, false, &[]),
        (catalog::fomori_nomad, 4, 4, false, &[]),
        (catalog::sweatworks_brawler, 3, 3, false, &[Improvise, Menace]),
        (catalog::norwood_riders, 3, 3, false, &[]),
        (catalog::wasp_lancer, 3, 2, false, &[Flying]),
        (catalog::wall_of_lava, 1, 3, false, &[Defender]),
        (catalog::headwater_sentries, 2, 5, false, &[]),
        (catalog::goblin_bully, 2, 1, false, &[]),
        (catalog::battleflight_eagle, 2, 2, false, &[Flying]),
        (catalog::zodiac_tiger, 3, 4, false, &[Landwalk(LandType::Forest)]),
        (catalog::hornet_harasser, 2, 2, false, &[]),
        (catalog::skirsdag_cultist, 2, 2, false, &[]),
        (catalog::talon_trooper, 2, 3, false, &[Flying]),
        (catalog::starlit_angel, 3, 4, false, &[Flying]),
        (catalog::thraben_valiant, 2, 1, false, &[Vigilance]),
        (catalog::spiked_baloth, 4, 2, false, &[Trample]),
        (catalog::crabapple_cohort, 4, 4, false, &[]),
        (catalog::ogre_arsonist, 3, 3, false, &[]),
        (catalog::revered_dead, 1, 1, false, &[]),
        (catalog::corrupted_harvester, 6, 3, false, &[]),
        (catalog::keen_glidemaster, 2, 1, false, &[]),
        (catalog::deft_duelist, 2, 1, false, &[FirstStrike, Shroud]),
        (catalog::malach_of_the_dawn, 2, 4, false, &[Flying]),
        (catalog::odious_trow, 1, 1, false, &[]),
        (catalog::seasoned_marshal, 2, 2, false, &[]),
        (catalog::wilt_leaf_cavaliers, 3, 4, false, &[Vigilance]),
        (catalog::spotted_griffin, 2, 3, false, &[Flying]),
        (catalog::magma_hellion, 5, 4, false, &[Assist, Trample, Haste]),
        (catalog::monster_mashup, 4, 3, false, &[Reach, Menace]),
        (catalog::ghirapur_osprey, 2, 2, false, &[Flying]),
        (catalog::douser_of_lights, 4, 5, false, &[]),
        (catalog::chapel_geist, 2, 3, false, &[Flying]),
        (catalog::jadecraft_artisan, 3, 3, false, &[]),
        (catalog::devout_monk, 1, 1, false, &[]),
        (catalog::witness_of_the_ages, 4, 4, false, &[]),
        (catalog::fire_field_ogre, 4, 2, false, &[FirstStrike]),
        (catalog::temple_acolyte, 1, 3, false, &[]),
        (catalog::moorland_inquisitor, 2, 2, false, &[]),
        (catalog::fearless_halberdier, 3, 2, false, &[]),
        (catalog::naya_battlemage, 2, 2, false, &[]),
        (catalog::oxidda_daredevil, 2, 1, false, &[]),
        (catalog::suture_spirit, 1, 1, false, &[Flying]),
        (catalog::undercity_troll, 2, 2, false, &[]),
        (catalog::dukhara_peafowl, 2, 4, false, &[]),
        (catalog::esper_cormorants, 3, 3, false, &[Flying]),
        (catalog::mist_leopard, 3, 2, false, &[Shroud]),
        (catalog::abzan_guide, 4, 4, false, &[Lifelink]),
        (catalog::hobgoblin_dragoon, 1, 2, false, &[Flying, FirstStrike]),
        (catalog::ashenmoor_gouger, 4, 4, false, &[CantBlock]),
        (catalog::plated_wurm, 4, 5, false, &[]),
        (catalog::warpath_ghoul, 3, 2, false, &[]),
        (catalog::sun_sentinel, 2, 2, false, &[Vigilance]),
        (catalog::stampeding_rhino, 4, 4, false, &[Trample]),
        (catalog::kithkin_greatheart, 2, 1, false, &[]),
        (catalog::okos_accomplices, 2, 3, false, &[Flying]),
        (catalog::raging_poltergeist, 6, 1, false, &[]),
        (catalog::silent_observer, 1, 5, false, &[Flying]),
        (catalog::tattered_apparition, 2, 2, false, &[Flying]),
        (catalog::saltfield_recluse, 1, 2, false, &[]),
        (catalog::yavimaya_gnats, 0, 1, false, &[Flying]),
        (catalog::lathnu_sailback, 5, 4, false, &[]),
        (catalog::farbog_explorer, 2, 3, false, &[Landwalk(LandType::Swamp)]),
        (catalog::rubblebelt_boar, 3, 3, false, &[]),
        (catalog::etherium_abomination, 4, 3, false, &[]),
        (catalog::forgotten_sentinel, 4, 3, true, &[]),
        (catalog::dispersal_technician, 3, 2, false, &[]),
        (catalog::burrenton_shield_bearers, 3, 3, false, &[]),
        (catalog::foot_soldiers, 2, 4, false, &[]),
        (catalog::tomakul_honor_guard, 3, 1, false, &[]),
        (catalog::stream_hopper, 1, 1, false, &[]),
        (catalog::goblin_cavaliers, 3, 2, false, &[]),
        (catalog::pestilent_kathari, 1, 1, false, &[Flying, Deathtouch]),
        (catalog::wayward_giant, 4, 5, false, &[Menace]),
        (catalog::wetland_sambar, 2, 1, false, &[]),
        (catalog::ojutai_interceptor, 3, 1, false, &[Flying]),
        (catalog::ardent_militia, 2, 5, false, &[Vigilance]),
        (catalog::necrogen_scudder, 3, 3, false, &[Flying]),
        (catalog::prakhata_club_security, 3, 4, false, &[]),
        (catalog::heavy_infantry, 3, 4, false, &[]),
        (catalog::river_merfolk, 2, 1, false, &[]),
        (catalog::plated_seastrider, 1, 4, false, &[]),
        (catalog::vedalken_blademaster, 2, 3, false, &[Prowess]),
        (catalog::tattered_haunter, 2, 1, false, &[Flying]),
        (catalog::tattermunge_maniac, 2, 1, false, &[MustAttack]),
        (catalog::hillcomber_giant, 3, 3, false, &[Landwalk(LandType::Mountain)]),
        (catalog::zodiac_pig, 3, 3, false, &[Landwalk(LandType::Swamp)]),
        (catalog::flameborn_hellion, 5, 4, false, &[Haste, MustAttack]),
        (catalog::cloud_dragon, 5, 4, false, &[Flying]),
        (catalog::firefiend_elemental, 3, 2, false, &[Haste]),
        (catalog::border_guard, 1, 4, false, &[]),
        (catalog::snowhorn_rider, 5, 5, false, &[Trample]),
        (catalog::incurable_ogre, 5, 1, false, &[]),
        (catalog::devotee_of_strength, 3, 2, false, &[]),
        (catalog::berserkers_of_blood_ridge, 4, 4, false, &[MustAttack]),
        (catalog::vedalken_outlander, 2, 2, false, &[Protection(Color::Red)]),
        (catalog::ravaging_horde, 3, 3, false, &[]),
        (catalog::moon_sprite, 1, 1, false, &[Flying]),
        (catalog::ogre_sentry, 3, 3, false, &[Defender]),
        (catalog::great_horn_krushok, 3, 5, false, &[]),
        (catalog::bloodfire_mentor, 0, 5, false, &[]),
        (catalog::hammerheim_deadeye, 3, 3, false, &[]),
        (catalog::shu_foot_soldiers, 2, 3, false, &[]),
        (catalog::obscura_initiate, 2, 2, false, &[Flying]),
        (catalog::canyon_lurkers, 5, 2, false, &[]),
        (catalog::riot_devils, 2, 3, false, &[]),
        (catalog::soulbound_guardians, 4, 5, false, &[Defender, Flying]),
        (catalog::farbog_boneflinger, 2, 2, false, &[]),
        (catalog::leopard_spotted_jiao, 3, 1, false, &[]),
        (catalog::sage_eye_harrier, 1, 5, false, &[Flying]),
        (catalog::searchlight_geist, 2, 1, false, &[Flying]),
        (catalog::somnomancer, 2, 1, false, &[]),
        (catalog::barbarian_horde, 3, 3, false, &[]),
        (catalog::tolarian_scholar, 2, 3, false, &[]),
        (catalog::dawn_gryff, 2, 2, false, &[Flying]),
        (catalog::moor_fiend, 3, 3, false, &[Landwalk(LandType::Swamp)]),
        (catalog::frontline_rebel, 3, 3, false, &[MustAttack]),
        (catalog::skyswirl_harrier, 3, 4, false, &[Flying]),
        (catalog::krumar_bond_kin, 5, 3, false, &[]),
        (catalog::royal_falcon, 1, 1, false, &[Flying]),
        (catalog::lizard_warrior, 4, 2, false, &[]),
        (catalog::veiled_shade, 2, 2, false, &[]),
        (catalog::loamdragger_giant, 7, 6, false, &[]),
        (catalog::arrogant_vampire, 4, 3, false, &[Flying]),
        (catalog::wu_infantry, 2, 1, false, &[]),
        (catalog::hyena_pack, 3, 4, false, &[]),
        (catalog::rhox_brute, 4, 4, false, &[]),
        (catalog::talas_air_ship, 3, 2, false, &[Flying]),
        (catalog::tenth_district_guard, 2, 2, false, &[]),
        (catalog::emerald_oryx, 2, 3, false, &[Landwalk(LandType::Forest)]),
        (catalog::sewn_eye_drake, 3, 1, false, &[Flying, Haste]),
        (catalog::hulking_goblin, 2, 2, false, &[CantBlock]),
        (catalog::viashino_spearhunter, 2, 1, false, &[FirstStrike]),
        (catalog::smoldering_efreet, 2, 2, false, &[]),
        (catalog::dakmor_ghoul, 2, 2, false, &[]),
        (catalog::spiritual_guardian, 3, 4, false, &[]),
        (catalog::zof_shade, 2, 2, false, &[]),
        (catalog::silver_erne, 2, 2, false, &[Flying, Trample]),
        (catalog::dreg_reaver, 4, 3, false, &[]),
        (catalog::wind_kin_raiders, 4, 3, false, &[Improvise, Flying]),
        (catalog::duergar_cave_guard, 1, 3, false, &[Wither]),
        (catalog::dakmor_scorpion, 2, 1, false, &[]),
        (catalog::trapjaw_kelpie, 3, 3, false, &[Flash, Persist]),
        (catalog::welkin_guide, 2, 2, false, &[Flying]),
        (catalog::russet_wolves, 3, 3, false, &[]),
        (catalog::vampiric_spirit, 4, 3, false, &[Flying]),
        (catalog::embraal_bruiser, 3, 1, true, &[]),
        (catalog::lagac_lizard, 3, 3, false, &[]),
        (catalog::scarwood_treefolk, 3, 5, true, &[]),
        (catalog::valeron_outlander, 2, 2, false, &[Protection(Color::Black)]),
        (catalog::cloud_spirit, 3, 1, false, &[Flying]),
        (catalog::trusty_companion, 3, 2, false, &[Vigilance]),
        (catalog::viashino_slaughtermaster, 1, 1, false, &[DoubleStrike]),
        (catalog::kathari_screecher, 2, 2, false, &[Flying]),
        (catalog::krovikan_scoundrel, 2, 1, false, &[]),
        (catalog::screeching_drake, 2, 2, false, &[Flying]),
        (catalog::phantasmal_forces, 4, 1, false, &[Flying]),
        (catalog::sorcerer_of_the_fang, 1, 3, false, &[]),
        (catalog::stomper_cub, 5, 3, false, &[Trample]),
        (catalog::saberclaw_golem, 4, 2, false, &[]),
        (catalog::harvest_gwyllion, 2, 4, false, &[Wither]),
        (catalog::nema_siltlurker, 3, 5, false, &[]),
        (catalog::raging_cougar, 2, 2, false, &[Haste]),
        (catalog::pyromantic_pilgrim, 3, 1, false, &[Haste]),
        (catalog::stonehorn_chanter, 4, 4, false, &[]),
        (catalog::unyielding_krumar, 3, 3, false, &[]),
        (catalog::moaning_spirit, 2, 1, false, &[Flying]),
        (catalog::woodland_patrol, 3, 2, false, &[Vigilance]),
        (catalog::keen_eyed_archers, 2, 2, false, &[Reach]),
        (catalog::viashino_skeleton, 2, 1, false, &[]),
        (catalog::raiding_nightstalker, 2, 2, false, &[Landwalk(LandType::Swamp)]),
        (catalog::icatian_priest, 1, 1, false, &[]),
        (catalog::retrieval_agent, 2, 5, false, &[]),
        (catalog::moriok_reaver, 3, 2, false, &[]),
        (catalog::stormcloud_spirit, 4, 4, false, &[Flying]),
        (catalog::centaur_archer, 3, 2, false, &[]),
        (catalog::curio_vendor, 2, 1, false, &[]),
        (catalog::ghost_tactician, 2, 5, false, &[]),
        (catalog::independent_troops, 2, 1, false, &[]),
        (catalog::ashenmoor_cohort, 4, 3, false, &[]),
        (catalog::boggart_sprite_chaser, 1, 2, false, &[]),
        (catalog::cavern_thoctar, 5, 5, false, &[]),
        (catalog::war_behemoth, 3, 6, false, &[]),
        (catalog::talas_merchant, 1, 3, false, &[]),
        (catalog::scornful_aether_lich, 2, 4, false, &[]),
        (catalog::rune_cervin_rider, 2, 2, false, &[Flying]),
        (catalog::djinn_of_the_lamp, 5, 6, false, &[Flying]),
        (catalog::tor_giant, 3, 3, false, &[]),
        (catalog::bloodied_ghost, 2, 2, false, &[Flying]),
        (catalog::dreadwing, 1, 1, false, &[]),
        (catalog::vulshok_heartstoker, 2, 2, false, &[]),
        (catalog::steam_spitter, 1, 5, false, &[Reach]),
        (catalog::flowstone_channeler, 2, 2, false, &[]),
        (catalog::obsidian_giant, 4, 4, false, &[]),
        (catalog::yellow_scarves_troops, 2, 2, false, &[CantBlock]),
        (catalog::sea_spirit, 2, 3, false, &[]),
        (catalog::sandstorm_charger, 3, 4, false, &[]),
        (catalog::jhessian_lookout, 2, 1, false, &[]),
        (catalog::wild_leotau, 5, 4, false, &[]),
        (catalog::earthshaking_si, 5, 5, false, &[Trample]),
        (catalog::kranioceros, 5, 2, false, &[]),
        (catalog::sacellum_archers, 2, 3, false, &[]),
        (catalog::storm_spirit, 3, 3, false, &[Flying]),
        (catalog::ogre_taskmaster, 4, 3, false, &[CantBlock]),
        (catalog::windseeker_centaur, 2, 2, false, &[Vigilance]),
        (catalog::shore_snapper, 2, 2, false, &[]),
        (catalog::henchfiend_of_ukor, 3, 2, false, &[Haste]),
        (catalog::hedge_troll, 2, 2, false, &[]),
        (catalog::renegade_troops, 4, 2, false, &[Haste]),
        (catalog::vectis_silencers, 1, 2, false, &[]),
        (catalog::undead_leotau, 3, 4, false, &[]),
        (catalog::ogre_berserker, 4, 2, false, &[Haste]),
        (catalog::parapet_watchers, 2, 2, false, &[]),
        (catalog::foxfire_oak, 3, 6, false, &[]),
        (catalog::loch_korrigan, 1, 1, false, &[]),
    ];
    let mut bad = Vec::new();
    for (def, p, t, tapped, keywords) in table {
        let mut g = pod(2);
        // Alone on the board, an aimed arrival would hit its own source.
        let aims = def().triggered_abilities.iter().any(|t| t.effect.requires_target());
        let id = if aims { ready(&mut g, 0, def()) } else { cast(&mut g, def(), &[]) };
        let body = (pt(&g, id), g.battlefield_find(id).unwrap().tapped);
        if body != ((*p, *t), *tapped) || !keywords.iter().all(|k| has(&g, id, k.clone())) {
            bad.push((def().name, body));
        }
    }
    assert!(bad.is_empty(), "{bad:?}");
}

/// (card, ability, aimed at a 6/4, cost, power, toughness, keywords)
#[test]
fn abilities_pump_the_source_or_a_target() {
    use Keyword::*;
    let table: &[(Def, usize, bool, Fodder, i32, i32, &[Keyword])] = &[
        (catalog::sledding_otter_penguin, 0, false, Fodder::None, 3, 4, &[]),
        (catalog::bant_battlemage, 0, true, Fodder::None, 6, 4, &[Trample]),
        (catalog::bant_battlemage, 1, true, Fodder::None, 6, 4, &[Flying]),
        (catalog::ravenous_bloodseeker, 0, false, Fodder::Discard, 3, 1, &[]),
        (catalog::rust_monster, 0, false, Fodder::Artifact, 4, 1, &[]),
        (catalog::deeptread_merrow, 0, false, Fodder::None, 2, 1, &[Landwalk(LandType::Island)]),
        (catalog::thorn_thrash_viashino, 0, false, Fodder::None, 2, 2, &[Trample]),
        (catalog::flamekin_brawler, 0, false, Fodder::None, 1, 2, &[]),
        (catalog::masked_blackguard, 0, false, Fodder::None, 3, 2, &[]),
        (catalog::ravenous_harpy, 0, false, Fodder::Creature, 2, 3, &[]),
        (catalog::ridged_kusite, 0, true, Fodder::Discard, 7, 4, &[FirstStrike]),
        (catalog::prized_elephant, 0, false, Fodder::None, 3, 3, &[Trample]),
        (catalog::adarkar_sentinel, 0, false, Fodder::None, 3, 4, &[]),
        (catalog::order_of_leitbur, 0, false, Fodder::None, 2, 1, &[FirstStrike]),
        (catalog::order_of_leitbur, 1, false, Fodder::None, 3, 1, &[]),
        (catalog::flinthoof_boar, 0, false, Fodder::None, 2, 2, &[Haste]),
        (catalog::weldfast_monitor, 0, false, Fodder::None, 3, 2, &[Menace]),
        (catalog::flowstone_kavu, 0, false, Fodder::None, 3, 2, &[]),
        (catalog::putrid_leech, 0, false, Fodder::None, 4, 4, &[]),
        (catalog::thunder_wall, 0, false, Fodder::None, 1, 3, &[]),
        (catalog::riveteers_initiate, 0, false, Fodder::None, 2, 2, &[Deathtouch]),
        (catalog::icatian_scout, 0, true, Fodder::None, 6, 4, &[FirstStrike]),
        (catalog::ixallis_keeper, 0, true, Fodder::None, 11, 9, &[Trample]),
        (catalog::wall_of_lava, 0, false, Fodder::None, 2, 4, &[]),
        (catalog::keen_glidemaster, 0, true, Fodder::None, 6, 4, &[Flying]),
        (catalog::moorland_inquisitor, 0, false, Fodder::None, 2, 2, &[FirstStrike]),
        (catalog::naya_battlemage, 0, true, Fodder::None, 8, 4, &[]),
        (catalog::oxidda_daredevil, 0, false, Fodder::Artifact, 2, 1, &[Haste]),
        (catalog::dukhara_peafowl, 0, false, Fodder::None, 2, 4, &[Flying]),
        (catalog::tattered_apparition, 0, false, Fodder::None, 3, 3, &[]),
        (catalog::saltfield_recluse, 0, true, Fodder::None, 4, 4, &[]),
        (catalog::stream_hopper, 0, false, Fodder::None, 1, 1, &[Flying]),
        (catalog::pestilent_kathari, 0, false, Fodder::None, 1, 1, &[FirstStrike]),
        (catalog::river_merfolk, 0, false, Fodder::None, 2, 1, &[Landwalk(LandType::Mountain)]),
        (catalog::devotee_of_strength, 0, true, Fodder::None, 8, 6, &[]),
        (catalog::obscura_initiate, 0, false, Fodder::None, 2, 2, &[Lifelink]),
        (catalog::searchlight_geist, 0, false, Fodder::None, 2, 1, &[Deathtouch]),
        (catalog::veiled_shade, 0, false, Fodder::None, 3, 3, &[]),
        (catalog::zof_shade, 0, false, Fodder::None, 4, 4, &[]),
        (catalog::duergar_cave_guard, 0, false, Fodder::None, 2, 3, &[]),
        (catalog::viashino_slaughtermaster, 0, false, Fodder::None, 2, 2, &[]),
        (catalog::saberclaw_golem, 0, false, Fodder::None, 4, 2, &[FirstStrike]),
        (catalog::stonehorn_chanter, 0, false, Fodder::None, 4, 4, &[Vigilance, Lifelink]),
        (catalog::unyielding_krumar, 0, false, Fodder::None, 3, 3, &[FirstStrike]),
        (catalog::icatian_priest, 0, true, Fodder::None, 7, 5, &[]),
        (catalog::retrieval_agent, 0, false, Fodder::None, 3, 4, &[]),
        (catalog::cavern_thoctar, 0, false, Fodder::None, 6, 5, &[]),
        (catalog::scornful_aether_lich, 0, false, Fodder::None, 2, 4, &[Fear, Vigilance]),
        (catalog::rune_cervin_rider, 0, false, Fodder::None, 3, 3, &[]),
        (catalog::dreadwing, 0, false, Fodder::None, 4, 1, &[Flying]),
        (catalog::steam_spitter, 0, false, Fodder::None, 2, 5, &[]),
        (catalog::flowstone_channeler, 0, true, Fodder::Discard, 7, 3, &[Haste]),
        (catalog::sea_spirit, 0, false, Fodder::None, 3, 3, &[]),
        (catalog::kranioceros, 0, false, Fodder::None, 5, 5, &[]),
        (catalog::shore_snapper, 0, false, Fodder::None, 2, 2, &[Landwalk(LandType::Island)]),
        (catalog::henchfiend_of_ukor, 0, false, Fodder::None, 4, 2, &[]),
        (catalog::vectis_silencers, 0, false, Fodder::None, 1, 2, &[Deathtouch]),
        (catalog::undead_leotau, 0, false, Fodder::None, 4, 3, &[]),
        (catalog::parapet_watchers, 0, false, Fodder::None, 2, 3, &[]),
        (catalog::foxfire_oak, 0, false, Fodder::None, 6, 6, &[]),
        (catalog::loch_korrigan, 0, false, Fodder::None, 2, 2, &[]),
    ];
    for (def, index, aimed, fodder, p, t, keywords) in table {
        let mut g = pod(2);
        let id = ready(&mut g, 0, def());
        let wurm = ready(&mut g, 0, catalog::craw_wurm());
        feed(&mut g, *fodder);
        let targets = [perm(wurm)];
        assert!(activate(&mut g, id, *index, if *aimed { &targets } else { &[] }), "{}", def().name);
        let who = if *aimed { wurm } else { id };
        assert_eq!(pt(&g, who), (*p, *t), "{}", def().name);
        for k in *keywords {
            assert!(has(&g, who, k.clone()), "{} {k:?}", def().name);
        }
    }
}

/// CR 701.19a — the shield replaces the next destruction this turn.
#[test]
fn cr_701_19a_regeneration_shields_hold() {
    let table: &[(Def, usize, Fodder)] = &[
        (catalog::drudge_reavers, 0, Fodder::None),
        (catalog::vampire_warlord, 0, Fodder::Creature),
        (catalog::wall_of_pine_needles, 0, Fodder::None),
        (catalog::revered_dead, 0, Fodder::None),
        (catalog::corrupted_harvester, 0, Fodder::Creature),
        (catalog::malach_of_the_dawn, 0, Fodder::None),
        (catalog::odious_trow, 0, Fodder::None),
        (catalog::suture_spirit, 0, Fodder::None),
        (catalog::undercity_troll, 0, Fodder::None),
        (catalog::yavimaya_gnats, 0, Fodder::None),
        (catalog::viashino_skeleton, 0, Fodder::Discard),
        (catalog::hedge_troll, 0, Fodder::None),
    ];
    for (def, index, fodder) in table {
        let mut g = pod(2);
        let id = ready(&mut g, 0, def());
        feed(&mut g, *fodder);
        let targets = [perm(id)];
        let aimed = def().name == "Suture Spirit";
        assert!(activate(&mut g, id, *index, if aimed { &targets } else { &[] }), "{}", def().name);
        destroy(&mut g, id);
        assert!(on_board(&g, id), "{} regenerates", def().name);
        destroy(&mut g, id);
        assert!(!on_board(&g, id), "{} once", def().name);
    }
}

#[test]
fn abilities_ping_a_chosen_player() {
    let table: &[(Def, usize, Fodder, i32)] = &[
        (catalog::hurler_cyclops, 0, Fodder::Creature, 1),
        (catalog::flamekin_spitfire, 0, Fodder::None, 1),
        (catalog::orcish_bloodpainter, 0, Fodder::Creature, 1),
        (catalog::skirsdag_cultist, 0, Fodder::Creature, 2),
        (catalog::sorcerer_of_the_fang, 0, Fodder::None, 2),
    ];
    for (def, index, fodder, damage) in table {
        let mut g = pod(3);
        let id = ready(&mut g, 0, def());
        feed(&mut g, *fodder);
        assert!(activate(&mut g, id, *index, &[Target::Player(2)]), "{}", def().name);
        assert_eq!((life(&g, 1), life(&g, 2)), (20, 20 - damage), "{}", def().name);
    }
}

/// (card, your life, the opponent's life, cards kept)
#[test]
fn arrivals_move_life_and_cards() {
    let table: &[(Def, i32, i32, usize)] = &[
        (catalog::rhox_oracle, 0, 0, 1),
        (catalog::sky_eel_school, 0, 0, 0),
        (catalog::rabid_bloodsucker, -2, -2, 0),
        (catalog::bloodborn_scoundrels, 2, -2, 0),
        (catalog::aven_battle_priest, 3, 0, 0),
        (catalog::turntimber_ascetic, 3, 0, 0),
        (catalog::jedits_dragoons, 4, 0, 0),
        (catalog::toxic_abomination, -2, 0, 0),
        (catalog::devout_monk, 1, 0, 0),
        (catalog::temple_acolyte, 3, 0, 0),
        (catalog::necrogen_scudder, -3, 0, 0),
        (catalog::dakmor_ghoul, 2, -2, 0),
        (catalog::spiritual_guardian, 4, 0, 0),
        (catalog::vampiric_spirit, -4, 0, 0),
        (catalog::screeching_drake, 0, 0, 0),
    ];
    for (def, mine, theirs, cards) in table {
        let mut g = pod(2);
        cast(&mut g, def(), &[]);
        let got = (life(&g, 0) - 20, life(&g, 1) - 20, g.players[0].hand.len());
        assert_eq!(got, (*mine, *theirs, *cards), "{}", def().name);
    }
}

#[test]
fn arrivals_pump_a_target() {
    use Keyword::*;
    let table: &[(Def, i32, i32, &[Keyword])] = &[
        (catalog::guardian_of_pilgrims, 7, 5, &[]),
        (catalog::kinsbaile_skirmisher, 7, 5, &[]),
        (catalog::toucan_puffin, 8, 4, &[]),
        (catalog::gale_swooper, 6, 4, &[Flying]),
        (catalog::spiderwig_boggart, 6, 4, &[Fear]),
        (catalog::viashino_bladescout, 6, 4, &[FirstStrike]),
        (catalog::battleflight_eagle, 8, 6, &[Flying]),
        (catalog::jadecraft_artisan, 8, 6, &[]),
        (catalog::rubblebelt_boar, 8, 4, &[]),
        (catalog::farbog_boneflinger, 4, 2, &[]),
        (catalog::tenth_district_guard, 6, 5, &[]),
        (catalog::welkin_guide, 8, 6, &[Flying]),
        (catalog::vulshok_heartstoker, 8, 4, &[]),
        (catalog::leonin_armorguard, 7, 5, &[]),
    ];
    for (def, p, t, keywords) in table {
        let mut g = pod(2);
        let wurm = ready(&mut g, usize::from(*p < 6), catalog::craw_wurm());
        script(&mut g, vec![DecisionAnswer::Target(perm(wurm))]);
        cast(&mut g, def(), &[]);
        assert_eq!(pt(&g, wurm), (*p, *t), "{}", def().name);
        for k in *keywords {
            assert!(has(&g, wurm, k.clone()), "{} {k:?}", def().name);
        }
    }
    let mut g = pod(2);
    let lion = cast(&mut g, catalog::leonin_armorguard(), &[]);
    assert_eq!(pt(&g, lion), (4, 4), "a 3/3 that counts itself");
}

#[test]
fn arrivals_answer_a_permanent() {
    let table: &[(Def, Def, Fate)] = &[
        (catalog::vithian_renegades, catalog::sol_ring, Fate::Destroyed),
        (catalog::oxidda_scrapmelter, catalog::sol_ring, Fate::Destroyed),
        (catalog::niblis_of_the_mist, catalog::craw_wurm, Fate::Tapped),
        (catalog::ogre_arsonist, catalog::island, Fate::Destroyed),
        (catalog::dispersal_technician, catalog::sol_ring, Fate::Bounced),
        (catalog::heavy_infantry, catalog::craw_wurm, Fate::Tapped),
        (catalog::ravaging_horde, catalog::island, Fate::Destroyed),
        (catalog::hammerheim_deadeye, catalog::soaring_drake, Fate::Destroyed),
        (catalog::somnomancer, catalog::craw_wurm, Fate::Tapped),
        (catalog::goblin_commando, catalog::grizzly_bears, Fate::Destroyed),
        (catalog::deadshot_minotaur, catalog::soaring_drake, Fate::Destroyed),
    ];
    for (def, victim, fate) in table {
        let mut g = pod(2);
        let id = ready(&mut g, 1, victim());
        script(&mut g, vec![DecisionAnswer::Bool(true)]);
        cast(&mut g, def(), &[]);
        let got = match fate {
            Fate::Destroyed => in_graveyard(&g, 1, id),
            Fate::Bounced => in_hand(&g, 1, id),
            Fate::Tapped => g.battlefield_find(id).is_some_and(|c| c.tapped),
        };
        assert!(got, "{}", def().name);
    }
}

#[test]
fn hosts_wear_their_bonus() {
    use Keyword::*;
    let table: &[(Def, i32, i32, &[Keyword])] = &[
        (catalog::magefire_wings, 8, 4, &[Flying]),
        (catalog::sensory_deprivation, 3, 4, &[]),
        (catalog::lance, 6, 4, &[FirstStrike]),
        (catalog::guise_of_fire, 7, 3, &[]), //  and attacks each combat if able
        (catalog::zephyr_net, 6, 4, &[Defender]), //  and flying
        (catalog::wings_of_aesthir, 7, 4, &[Flying]), //  and first strike
        (catalog::stonehands, 6, 6, &[]),
        (catalog::sangrite_backlash, 9, 1, &[]),
        (catalog::torpor_dust, 3, 4, &[]),
    ];
    for (def, p, t, keywords) in table {
        let mut g = pod(2);
        let wurm = ready(&mut g, 0, catalog::craw_wurm());
        cast(&mut g, def(), &[perm(wurm)]);
        assert_eq!(pt(&g, wurm), (*p, *t), "{}", def().name);
        for k in *keywords {
            assert!(has(&g, wurm, k.clone()), "{} {k:?}", def().name);
        }
    }
}

/// CR 702.84a — unearth from the graveyard: back with haste until the end step.
#[test]
fn cr_702_84a_the_dead_unearth() {
    for def in [catalog::shambling_remains as Def, catalog::fire_field_ogre, catalog::etherium_abomination, catalog::kathari_screecher, catalog::undead_leotau] {
        let def: Def = def;
        let mut g = pod(2);
        let id = g.add_card_to_graveyard(0, def());
        let index = def().activated_abilities.len() - 1;
        assert!(activate(&mut g, id, index, &[]), "{}", def().name);
        assert!(on_board(&g, id) && has(&g, id, Keyword::Haste), "{}", def().name);
        end_step(&mut g, 0);
        assert!(!on_board(&g, id) && !in_graveyard(&g, 0, id), "{} is exiled", def().name);
    }
}

/// (card, its company, power, toughness, keyword) — alone it has neither.
#[test]
fn company_makes_them_stronger() {
    use Keyword::*;
    let table: &[(Def, Def, i32, i32, Option<Keyword>)] = &[
        (catalog::aerial_engineer, catalog::sol_ring, 4, 4, Some(Flying)),
        (catalog::ramroller, catalog::sol_ring, 4, 3, None),
        (catalog::ember_weaver, catalog::goblin_raider, 3, 3, Some(FirstStrike)),
        (catalog::imperial_lancer, catalog::pygmy_allosaurus, 1, 1, Some(DoubleStrike)),
        (catalog::prized_elephant, catalog::forest, 4, 4, None),
        (catalog::flinthoof_boar, catalog::mountain, 3, 3, None),
        (catalog::hedge_troll, catalog::plains, 3, 3, None),
        (catalog::pterodon_knight, catalog::pygmy_allosaurus, 3, 3, Some(Flying)),
        (catalog::crabapple_cohort, catalog::grizzly_bears, 5, 5, None),
        (catalog::ashenmoor_cohort, catalog::craven_knight, 5, 4, None),
        (catalog::kithkin_greatheart, catalog::hill_giant, 3, 2, Some(FirstStrike)),
        (catalog::boggart_sprite_chaser, catalog::faerie_miscreant, 2, 3, Some(Flying)),
        (catalog::embraal_bruiser, catalog::sol_ring, 3, 1, Some(Menace)),
    ];
    for (def, company, p, t, keyword) in table {
        let mut g = pod(2);
        let id = ready(&mut g, 0, def());
        let alone = def();
        ready(&mut g, 1, company());
        assert_eq!(pt(&g, id), (alone.power, alone.toughness), "{} reads yours", alone.name);
        ready(&mut g, 0, company());
        assert_eq!(pt(&g, id), (*p, *t), "{}", alone.name);
        assert!(keyword.clone().is_none_or(|k| has(&g, id, k)), "{}", alone.name);
    }
}

/// CR 702.112a — renown: combat damage to a player makes it bigger, once.
#[test]
fn cr_702_112a_renown_counts_once() {
    for (def, n) in [
        (catalog::rhox_maulers as Def, 2),
        (catalog::akroan_sergeant as Def, 1),
        (catalog::war_oracle as Def, 1),
        (catalog::undercity_troll as Def, 1),
        (catalog::firefiend_elemental as Def, 1),
    ] {
        let mut g = pod(2);
        let id = ready(&mut g, 0, def());
        for _ in 0..2 {
            g.battlefield_find_mut(id).unwrap().tapped = false;
            attack(&mut g, id, 1);
            while g.step != TurnStep::PostCombatMain {
                g.perform_action(GameAction::PassPriority).unwrap();
            }
            g.active_player_idx = 0;
        }
        assert_eq!(p1p1(&g, id), n, "{}", def().name);
    }
}

#[test]
fn deaths_leave_something_behind() {
    let table: &[(Def, i32, usize, usize)] = &[
        (catalog::exultant_cultist, 0, 1, 0),
        (catalog::darkslick_drake, 0, 1, 0),
        (catalog::elgaud_inquisitor, 0, 0, 1),
        (catalog::enatu_golem, 4, 0, 0),
        (catalog::smoldering_efreet, -2, 0, 0),
        (catalog::citywatch_sphinx, 0, 0, 0),
    ];
    for (def, gained, cards, minted) in table {
        let mut g = pod(2);
        let id = ready(&mut g, 0, def());
        destroy(&mut g, id);
        let got = (life(&g, 0) - 20, g.players[0].hand.len(), tokens(&g, 0));
        assert_eq!(got, (*gained, *cards, *minted), "{}", def().name);
    }
    let mut g = pod(2);
    let ghoul = ready(&mut g, 0, catalog::rotcrown_ghoul());
    destroy(&mut g, ghoul);
    assert_eq!(g.players.iter().map(|p| p.library.len()).sum::<usize>(), 15);
    let mut g = pod(2);
    let (harasser, bear) = (ready(&mut g, 0, catalog::hornet_harasser()), ready(&mut g, 1, catalog::grizzly_bears()));
    destroy(&mut g, harasser);
    assert!(in_graveyard(&g, 1, bear));
}

#[test]
fn looters_draw_then_discard() {
    for def in [
        catalog::furtive_analyst as Def,
        catalog::grixis_battlemage as Def,
        catalog::bloodfire_mentor as Def,
    ] {
        let mut g = pod(2);
        let id = ready(&mut g, 0, def());
        assert!(activate(&mut g, id, 0, &[]), "{}", def().name);
        assert_eq!((g.players[0].hand.len(), g.players[0].graveyard.len()), (0, 1), "{}", def().name);
    }
}

#[test]
fn fabricators_take_a_servo_or_counters() {
    for (def, n) in [
        (catalog::propeller_pioneer as Def, 1),
        (catalog::ambitious_aetherborn as Def, 1),
        (catalog::elegant_edgecrafters as Def, 2),
    ] {
        let mut g = pod(2);
        let id = cast(&mut g, def(), &[]);
        let grown = p1p1(&g, id);
        assert_eq!(grown + tokens(&g, 0) as u32, n, "{}", def().name);
        let (p, t) = (def().power, def().toughness);
        assert_eq!(pt(&g, id), (p + grown as i32, t + grown as i32), "{}", def().name);
    }
}

#[test]
fn aimed_abilities_and_spells() {
    let mut g = pod(3);
    let mage = ready(&mut g, 0, catalog::naya_battlemage());
    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    assert!(activate(&mut g, mage, 1, &[perm(wurm)]));
    assert!(g.battlefield_find(wurm).unwrap().tapped);
    let grixis = ready(&mut g, 0, catalog::grixis_battlemage());
    assert!(activate(&mut g, grixis, 1, &[perm(wurm)]));
    assert!(has(&g, wurm, Keyword::CantBlock));
    let replica = ready(&mut g, 0, catalog::neurok_replica());
    assert!(activate(&mut g, replica, 0, &[perm(wurm)]));
    assert!(in_hand(&g, 1, wurm) && !on_board(&g, replica));
    let seer = ready(&mut g, 0, catalog::seer_of_the_last_tomorrow());
    hand(&mut g, 0, catalog::island());
    assert!(activate(&mut g, seer, 0, &[Target::Player(2)]));
    assert_eq!(g.players[2].library.len(), 7);
    let witch = ready(&mut g, 0, catalog::spiteflame_witch());
    assert!(activate(&mut g, witch, 0, &[]));
    assert_eq!((life(&g, 0), life(&g, 1), life(&g, 2)), (19, 19, 19));
    for _ in 0..3 {
        hand(&mut g, 2, catalog::island());
    }
    cast(&mut g, catalog::deception(), &[Target::Player(2)]);
    assert_eq!(g.players[2].hand.len(), 1);
    let spirit = ready(&mut g, 0, catalog::storm_spirit());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    assert!(activate(&mut g, spirit, 0, &[perm(bear)]));
    assert!(in_graveyard(&g, 1, bear));
    let archer = ready(&mut g, 0, catalog::centaur_archer());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    assert!(!activate(&mut g, archer, 0, &[perm(bear)]), "only fliers");
    let archers = ready(&mut g, 0, catalog::sacellum_archers());
    assert!(!activate(&mut g, archers, 0, &[perm(bear)]), "only in combat");
}

#[test]
fn sweeps_and_team_pumps() {
    let mut g = pod(2);
    let (bear, drake) = (ready(&mut g, 0, catalog::grizzly_bears()), ready(&mut g, 1, catalog::desert_drake()));
    cast(&mut g, catalog::squall(), &[]);
    assert!(on_board(&g, bear) && !on_board(&g, drake));
    cast(&mut g, catalog::desert_sandstorm(), &[]);
    cast(&mut g, catalog::desert_sandstorm(), &[]);
    assert!(!on_board(&g, bear));
    for (def, p, t, flies) in [
        (catalog::sea_gate_banneret as Def, 3, 3, false),
        (catalog::ghost_tactician as Def, 3, 2, false),
        (catalog::frostwind_invoker as Def, 2, 2, true),
    ] {
        let mut g = pod(2);
        let (id, bear) = (ready(&mut g, 0, def()), ready(&mut g, 0, catalog::grizzly_bears()));
        let theirs = ready(&mut g, 1, catalog::grizzly_bears());
        hand(&mut g, 0, catalog::island());
        assert!(activate(&mut g, id, 0, &[]), "{}", def().name);
        assert_eq!((pt(&g, bear), pt(&g, theirs)), ((p, t), (2, 2)), "{}", def().name);
        assert_eq!(has(&g, bear, Keyword::Flying), flies);
    }
    let mut g = pod(2);
    let wurm = ready(&mut g, 0, catalog::craw_wurm());
    let hands = cast(&mut g, catalog::stonehands(), &[perm(wurm)]);
    assert!(activate(&mut g, hands, 0, &[]));
    assert_eq!(pt(&g, wurm), (7, 6));
}

#[test]
fn attackers_trigger_as_they_swing() {
    let mut g = pod(2);
    let (marshal, wurm) = (ready(&mut g, 0, catalog::seasoned_marshal()), ready(&mut g, 1, catalog::craw_wurm()));
    script(&mut g, vec![DecisionAnswer::Bool(true)]);
    attack(&mut g, marshal, 1);
    assert!(g.battlefield_find(wurm).unwrap().tapped);
    let mut g = pod(2);
    let bearers = ready(&mut g, 0, catalog::burrenton_shield_bearers());
    attack(&mut g, bearers, 1);
    assert_eq!(pt(&g, bearers), (3, 6));
    let mut g = pod(2);
    let (_ox, bear) = (ready(&mut g, 0, catalog::sigiled_behemoth()), ready(&mut g, 0, catalog::grizzly_bears()));
    attack(&mut g, bear, 1);
    assert_eq!(pt(&g, bear), (3, 3), "exalted");
    let mut g = pod(2);
    let lone = ready(&mut g, 0, catalog::trusty_companion());
    g.step = TurnStep::DeclareAttackers;
    let swing = Attack { attacker: lone, target: AttackTarget::Player(1) };
    assert!(g.perform_action(GameAction::DeclareAttackers(vec![swing])).is_err(), "not alone");
}

/// CR 508.1 / 509.1b — evasion and blocking limits as printed.
#[test]
fn evasion_is_printed_on_the_card() {
    use Keyword::*;
    for (def, k) in [
        (catalog::gaeas_protector as Def, MustBeBlocked),
        (catalog::inescapable_brute as Def, MustBeBlocked),
        (catalog::scrapskin_drake as Def, CanBlockOnlyFlying),
        (catalog::tattered_haunter as Def, CanBlockOnlyFlying),
        (catalog::cloud_dragon as Def, CanBlockOnlyFlying),
        (catalog::cloud_spirit as Def, CanBlockOnlyFlying),
        (catalog::giltgrove_stalker as Def, CantBeBlockedByPowerAtMost(2)),
        (catalog::outland_boar as Def, CantBeBlockedByPowerAtMost(2)),
        (catalog::elegant_edgecrafters as Def, CantBeBlockedByPowerAtMost(2)),
        (catalog::norwood_riders as Def, CantBeBlockedByMoreThanOne),
    ] {
        let mut g = pod(2);
        let id = ready(&mut g, 0, def());
        assert!(has(&g, id, k), "{}", def().name);
    }
}

#[test]
fn upkeep_payers_die_unpaid() {
    for def in [catalog::phantasmal_forces as Def, catalog::wild_leotau as Def] {
        let mut g = pod(2);
        let id = ready(&mut g, 0, def());
        upkeep(&mut g, 0);
        assert!(!on_board(&g, id), "{}", def().name);
    }
}

#[test]
fn odds_and_ends() {
    let mut g = pod(2);
    cast(&mut g, catalog::enlightened_maniac(), &[]);
    assert_eq!(tokens(&g, 0), 1);
    for def in [catalog::watcher_in_the_mist(), catalog::naga_oracle()] {
        cast(&mut g, def, &[]);
    }
    assert_eq!(g.players[0].library.len() + g.players[0].graveyard.len(), 10, "surveil draws nothing");
    let land = g.add_card_to_graveyard(0, catalog::forest());
    script(&mut g, vec![DecisionAnswer::Bool(true)]);
    cast(&mut g, catalog::stoic_builder(), &[]);
    let _ = land;
    assert_eq!(g.players[0].hand.iter().filter(|c| c.definition.is_land()).count(), 1);
    let rite = g.add_card_to_graveyard(0, catalog::divination());
    cast(&mut g, catalog::sages_knowledge(), &[perm(rite)]);
    assert!(in_hand(&g, 0, rite));
    let mut g = pod(2);
    cast(&mut g, catalog::akoum_boulderfoot(), &[]);
    assert_eq!(life(&g, 1), 19);
}

#[test]
fn spell_snip_taxes_one() {
    for (paid, resolves) in [(true, true), (false, false)] {
        let mut g = pod(2);
        let spell = hand(&mut g, 0, catalog::grizzly_bears());
        g.players[0].mana_pool.add(Color::Green, 2 + u32::from(paid));
        let act = |card_id, target| GameAction::CastSpell {
            card_id,
            target,
            additional_targets: vec![],
            mode: None,
            x_value: None,
        };
        g.perform_action(act(spell, None)).unwrap();
        let snip = hand(&mut g, 1, catalog::spell_snip());
        flood(&mut g, 1);
        g.priority.player_with_priority = 1;
        g.perform_action(act(snip, Some(perm(spell)))).unwrap();
        drain_stack(&mut g);
        assert_eq!(on_board(&g, spell), resolves);
    }
}
