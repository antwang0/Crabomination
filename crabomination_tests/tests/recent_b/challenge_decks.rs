//! The Theros challenge decks (`game/challenge.rs`, `decks::challenge_decks`): what the playmats say, then the cards.

use super::cmdr_kit::*;
use super::judge_kit::{of_name, settle, swing_at};
use crabomination::card::{CardDefinition, CardId, Keyword};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::game::challenge::ChallengeKind;
use crabomination::game::types::{AttackTarget, GameAction, Target, TurnStep};
use crabomination::game::{GameState, drain_stack};
use crabomination::variant::{Difficulty, Variant};

/// The deck sits in the last of `n` seats; nothing in its library but `top`, first card first.
fn against(kind: ChallengeKind, n: usize, top: Vec<CardDefinition>) -> (GameState, usize) {
    let mut g = pod(n);
    let boss = n - 1;
    g.seat_challenge(kind, Difficulty::Normal, boss);
    g.step = TurnStep::PreCombatMain;
    g.players[boss].library.clear();
    for def in top {
        g.add_card_to_library(boss, def);
    }
    settle(&mut g);
    (g, boss)
}

/// Nothing of the deck's is on the battlefield but `with`.
fn facing(kind: ChallengeKind, with: Vec<CardDefinition>, top: Vec<CardDefinition>) -> (GameState, Vec<CardId>) {
    let (mut g, boss) = against(kind, 2, top);
    let ids = with.into_iter().map(|d| ready(&mut g, boss, d)).collect::<Vec<_>>();
    g.battlefield.retain(|c| c.controller != boss || ids.contains(&c.id));
    settle(&mut g);
    (g, ids)
}

fn main_phase(g: &mut GameState, seat: usize) {
    begin(g, seat, TurnStep::PreCombatMain);
    settle(g);
}

fn head() -> CardDefinition {
    catalog::hydra_head()
}

fn filler(n: usize) -> Vec<CardDefinition> {
    std::iter::repeat_with(catalog::xenagoss_strike).take(n).collect()
}

/// `def` resolves for the deck.
fn deck_casts(g: &mut GameState, def: CardDefinition) {
    let boss = g.challenge_seat().unwrap();
    on_top(g, boss, def);
    resolve(g, &crabomination::effect::Effect::CastTopOfLibrary { count: crabomination::effect::Value::ONE }, CardId(0), boss);
    settle(g);
}

fn over(g: &GameState) -> Option<usize> {
    g.game_over.flatten()
}

// ── The tables ───────────────────────────────────────────────────────────────

#[test]
fn the_decks_are_sixty_cards() {
    for deck in [catalog::hydra_deck(), catalog::horde_deck(), catalog::xenagos_deck()] {
        assert_eq!(deck.len(), 60);
    }
}

/// Setup: three Heads out, the heroes one team and first, the Hydra without a hand.
#[test]
fn a_hydra_is_seated_with_its_heads() {
    let mut g = pod(3);
    g.seat_challenge(ChallengeKind::Hydra, Difficulty::Normal, 2);
    assert_eq!((named(&g, "Hydra Head"), g.players[2].library.len()), (3, 57));
    assert!(g.same_team(0, 1) && !g.same_team(0, 2));
    assert_eq!((g.active_player_idx, g.starting_hand_size(2), life(&g, 2)), (0, 0, 9));
    assert_eq!((life(&g, 0), life(&g, 1)), (20, 20), "each hero has their own life");
    let before = g.players[2].library.len();
    super::judge_kit::draws(&mut g, 2, 2);
    assert_eq!((cards(&g, 2), g.players[2].library.len()), (0, before), "it draws nothing");
}

/// "Easy: 2 Heads. Normal: 3. Hard: 4"; four, three or two turns before the Horde's; one, two or three Throngs.
#[test]
fn each_playmat_has_three_difficulties() {
    for (i, difficulty) in Difficulty::ALL.into_iter().enumerate() {
        let table = |kind| {
            let mut g = pod(2);
            g.seat_challenge(kind, difficulty, 1);
            g
        };
        assert_eq!(named(&table(ChallengeKind::Hydra), "Hydra Head"), 2 + i);
        assert_eq!(table(ChallengeKind::Horde).players[1].skip_turns, 3 - i as u32);
        assert_eq!(named(&table(ChallengeKind::Xenagos), "Rollicking Throng"), 1 + i);
    }
}

/// "At the start of its turn, untap Heads; it casts its top card; then 1 damage for each untapped Head and 2 for each elite."
#[test]
fn the_hydra_takes_its_turn() {
    let (mut g, boss) = against(ChallengeKind::Hydra, 2, vec![catalog::ravenous_brute_head(), head()]);
    let first = of_name(&g, "Hydra Head")[0];
    g.battlefield_find_mut(first).unwrap().tapped = true;
    main_phase(&mut g, boss);
    assert_eq!((named(&g, "Ravenous Brute Head"), g.players[boss].library.len()), (1, 1));
    begin(&mut g, boss, TurnStep::PostCombatMain);
    assert_eq!(life(&g, 0), 20 - 2 - 2);
}

/// "You can attack Heads directly": nobody blocks for them, and two cards are turned up when one leaves.
#[test]
fn a_head_is_attacked_and_two_cards_grow() {
    let (mut g, boss) = against(ChallengeKind::Hydra, 2, vec![head(), catalog::unified_lunge(), head()]);
    let giant = ready(&mut g, 0, catalog::hill_giant());
    let target = of_name(&g, "Hydra Head")[0];
    assert!(swing_at(&mut g, giant, AttackTarget::Planeswalker(target)));
    assert!(g.legal_blockers(boss).is_empty());
    combat(&mut g);
    assert!(in_graveyard(&g, boss, target));
    assert_eq!((named(&g, "Hydra Head"), g.players[boss].library.len()), (3, 1), "one lost, one grown");
    assert_eq!((life(&g, 0), g.players[boss].graveyard.len()), (22, 2), "the reward; the sorcery is binned uncast");
}

/// "If the Hydra would be dealt damage or lose life, instead deal that much damage to a Head of your choice."
#[test]
fn damage_to_the_hydra_is_a_heads() {
    let (mut g, boss) = against(ChallengeKind::Hydra, 2, filler(4));
    cast(&mut g, catalog::lightning_bolt(), &[Target::Player(boss)]);
    settle(&mut g);
    assert_eq!(named(&g, "Hydra Head"), 2);
    assert!(g.game_over.is_none());
}

/// Binding Agony on a Head that can't die: its damage is the Hydra's, and comes back round. A bot sends it to the other Head.
#[test]
fn a_bot_breaks_the_loop_of_an_agonized_head() {
    use crabomination::server::bot::{Bot, HeuristicBot};
    let hide = || CardDefinition { keywords: vec![Keyword::Indestructible], ..head() };
    let (mut g, heads) = facing(ChallengeKind::Hydra, vec![hide(), hide()], filler(4));
    let agony = ready(&mut g, 0, catalog::binding_agony());
    g.battlefield_find_mut(agony).unwrap().attached_to = Some(heads[0]);
    g.players[0].wants_ui = true;
    cast(&mut g, catalog::shock(), &[Target::Permanent(heads[0])]);
    let mut bot = HeuristicBot::new();
    for asked in 0.. {
        assert!(asked < 5, "round and round");
        if g.pending_decision.is_none() {
            break;
        }
        let answer = bot.next_action(&g, 0).unwrap();
        g.perform_action(answer).unwrap();
        drain_stack(&mut g);
    }
    assert_eq!([0, 1].map(|i| g.battlefield_find(heads[i]).unwrap().damage), [2, 2]);
}

/// "At the end of any turn, if there are no Heads on the battlefield, you win."
#[test]
fn no_heads_at_end_of_turn_wins() {
    let (mut g, heads) = facing(ChallengeKind::Hydra, vec![head()], filler(4));
    end_step(&mut g, 0);
    assert!(g.game_over.is_none());
    destroy(&mut g, heads[0]);
    settle(&mut g);
    assert!(g.game_over.is_none(), "not before the turn ends");
    end_step(&mut g, 0);
    settle(&mut g);
    assert_eq!(over(&g), Some(0));
}

/// "If a Head would move to any zone other than the graveyard, instead put it into the Hydra's graveyard."
#[test]
fn a_bounced_or_exiled_head_dies() {
    let (mut g, _) = against(ChallengeKind::Hydra, 2, filler(8));
    let heads = of_name(&g, "Hydra Head");
    cast(&mut g, catalog::unsummon(), &[perm(heads[0])]);
    cast(&mut g, catalog::swords_to_plowshares(), &[perm(heads[1])]);
    settle(&mut g);
    assert!(in_graveyard(&g, 1, heads[0]) && in_graveyard(&g, 1, heads[1]));
    assert_eq!(life(&g, 0), 24, "both rewards");
}

/// The Horde's life is its library: damage mills it. An empty library and no creatures is a win.
#[test]
fn the_horde_is_milled() {
    let mut top = filler(2);
    top.push(catalog::refreshing_elixir());
    let (mut g, boss) = against(ChallengeKind::Horde, 2, top);
    let younghorn = ready(&mut g, boss, catalog::minotaur_younghorn());
    settle(&mut g);
    assert_eq!(life(&g, boss), 4);
    cast(&mut g, catalog::lightning_bolt(), &[Target::Player(boss)]);
    settle(&mut g);
    assert_eq!((g.players[boss].library.len(), life(&g, 0)), (0, 25), "the reward from the library");
    assert!(g.game_over.is_none());
    destroy(&mut g, younghorn);
    settle(&mut g);
    assert_eq!(over(&g), Some(0));
}

/// Three turns before its first; heroes together share a life total, and it casts one card more for each past the first.
#[test]
fn the_horde_waits_and_grows_with_the_heroes() {
    let (mut g, boss) = against(ChallengeKind::Horde, 3, vec![catalog::minotaur_younghorn(); 9]);
    assert_eq!((g.players[boss].skip_turns, g.teams[0].shared_life), (2, Some(20)));
    main_phase(&mut g, boss);
    assert_eq!((g.players[boss].library.len(), named(&g, "Minotaur Younghorn")), (6, 3));
    super::judge_kit::gains(&mut g, 0, 2);
    assert_eq!((life(&g, 0), life(&g, 1)), (22, 22));
}

/// Two Throngs and Xenagos begin; he can't leave while a Reveler is out, and when he does the heroes win.
#[test]
fn xenagos_is_rooted_by_his_revelers() {
    let mut g = pod(2);
    g.seat_challenge(ChallengeKind::Xenagos, Difficulty::Normal, 1);
    let god = of_name(&g, "Xenagos Ascended")[0];
    assert_eq!((named(&g, "Rollicking Throng"), g.players[1].library.len()), (2, 57), "the Throngs' triggers are silent");
    cast(&mut g, catalog::swords_to_plowshares(), &[perm(god)]);
    cast(&mut g, catalog::unsummon(), &[perm(god)]);
    destroy(&mut g, god);
    cast(&mut g, catalog::dismember(), &[perm(god)]);
    settle(&mut g);
    assert!(on_board(&g, god) && g.game_over.is_none());
    let revelers = of_name(&g, "Rollicking Throng");
    revelers.into_iter().for_each(|id| destroy(&mut g, id));
    settle(&mut g);
    assert_eq!(over(&g), Some(0), "the toughness he lost is felt now");
}

/// "You may target Xenagos as though he were a player": the damage is Xenagos Ascended's.
#[test]
fn damage_to_the_player_is_the_gods() {
    let (mut g, ids) = facing(ChallengeKind::Xenagos, vec![catalog::xenagos_ascended()], filler(3));
    cast(&mut g, catalog::lightning_bolt(), &[Target::Player(1)]);
    settle(&mut g);
    assert_eq!(g.battlefield_find(ids[0]).unwrap().damage, 3);
    cast(&mut g, catalog::lightning_bolt(), &[Target::Player(1)]);
    settle(&mut g);
    assert_eq!(over(&g), Some(0));
}

/// "Xenagos Ascended and Reveler creatures don't attack unless a card specifically says they do."
#[test]
fn revelers_attack_when_told() {
    let (mut g, ids) =
        facing(ChallengeKind::Xenagos, vec![catalog::xenagos_ascended(), catalog::wild_maenads()], filler(9));
    let can = |g: &mut GameState| {
        g.active_player_idx = 1;
        g.step = TurnStep::DeclareAttackers;
        g.priority.player_with_priority = 1;
        g.legal_attackers(1)
    };
    assert!(can(&mut g).is_empty());
    deck_casts(&mut g, catalog::xenagoss_scorn());
    assert_eq!(can(&mut g), [ids[0]]);
    assert!(has(&g, ids[0], Keyword::Trample));
    begin(&mut g, 1, TurnStep::PreCombatMain);
    deck_casts(&mut g, catalog::impulsive_charge());
    begin(&mut g, 1, TurnStep::BeginCombat);
    assert_eq!(can(&mut g).len(), 2);
}

// ── The Hydra's cards ────────────────────────────────────────────────────────

#[test]
fn heads_reward_and_bite() {
    let elite = [catalog::ravenous_brute_head(), catalog::savage_vigor_head(), catalog::shrieking_titan_head(), catalog::snapping_fang_head()];
    for (def, gain) in elite.into_iter().zip([2, 4, 4, 4]) {
        let name = def.name;
        let (mut g, ids) = facing(ChallengeKind::Hydra, vec![def], filler(4));
        destroy(&mut g, ids[0]);
        assert_eq!((life(&g, 0), cards(&g, 0)), (20 + gain, 1), "{name}");
    }
    let (mut g, _) = facing(ChallengeKind::Hydra, vec![catalog::savage_vigor_head()], vec![head()]);
    end_step(&mut g, 1);
    assert_eq!(named(&g, "Hydra Head"), 1);
    let (mut g, _) = facing(ChallengeKind::Hydra, vec![catalog::shrieking_titan_head(), catalog::snapping_fang_head()], vec![]);
    hand(&mut g, 0, catalog::island());
    end_step(&mut g, 1);
    assert_eq!((cards(&g, 0), life(&g, 0)), (0, 19));
}

#[test]
fn disorienting_glower_and_hide_last_to_the_hydras_turn() {
    let (mut g, ids) = facing(ChallengeKind::Hydra, vec![head()], filler(4));
    deck_casts(&mut g, catalog::disorienting_glower());
    deck_casts(&mut g, catalog::hydras_impenetrable_hide());
    g.active_player_idx = 0;
    assert!(!legal(&g, catalog::grizzly_bears(), &[]));
    assert!(has(&g, ids[0], Keyword::Indestructible));
}

#[test]
fn distract_the_hydra_asks_for_a_creature() {
    let (mut g, ids) = facing(ChallengeKind::Hydra, vec![head()], vec![]);
    deck_casts(&mut g, catalog::distract_the_hydra());
    assert_eq!(life(&g, 0), 17, "nothing to give");
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    script(&mut g, [yes()]);
    deck_casts(&mut g, catalog::distract_the_hydra());
    assert_eq!((life(&g, 0), on_board(&g, bear), tapped(&g, ids[0])), (17, false, true));
}

#[test]
fn grown_from_the_stump_wants_two() {
    let (mut g, _) = facing(ChallengeKind::Hydra, vec![], vec![catalog::unified_lunge(), catalog::snapping_fang_head(), head()]);
    bury(&mut g, 1, head());
    deck_casts(&mut g, catalog::grown_from_the_stump());
    assert_eq!((named(&g, "Snapping Fang Head"), named(&g, "Hydra Head")), (1, 0), "one is not two");
    bury(&mut g, 1, head());
    deck_casts(&mut g, catalog::grown_from_the_stump());
    assert_eq!(named(&g, "Hydra Head"), 2);
}

#[test]
fn neck_tangle_ties_up_two_of_five() {
    let (mut g, _) = facing(ChallengeKind::Hydra, vec![head(); 4], vec![head()]);
    deck_casts(&mut g, catalog::neck_tangle());
    assert_eq!(named(&g, "Hydra Head"), 5, "four: the next card is cast");
    deck_casts(&mut g, catalog::neck_tangle());
    let tied = |g: &GameState| of_name(g, "Hydra Head").into_iter().filter(|&h| tapped(g, h)).count();
    assert_eq!(tied(&g), 2);
    g.active_player_idx = 0;
    until(&mut g, 1, TurnStep::Upkeep);
    assert_eq!(tied(&g), 2, "nor do they untap");
}

#[test]
fn noxious_hydra_breath_is_the_heroes_choice() {
    for (pick, expect) in [(0, (15, true)), (1, (20, false))] {
        let (mut g, ids) = facing(ChallengeKind::Hydra, vec![head()], vec![]);
        let bear = ready(&mut g, 0, catalog::grizzly_bears());
        for id in [bear, ids[0]] {
            g.battlefield_find_mut(id).unwrap().tapped = true;
        }
        script(&mut g, [DecisionAnswer::Amount(pick)]);
        deck_casts(&mut g, catalog::noxious_hydra_breath());
        assert_eq!((life(&g, 0), on_board(&g, bear)), expect);
        assert!(on_board(&g, ids[0]));
    }
}

#[test]
fn strike_the_weak_spot_costs_a_turn_for_an_elite() {
    for (def, turns) in [(head(), 0), (catalog::ravenous_brute_head(), 1)] {
        let (mut g, ids) = facing(ChallengeKind::Hydra, vec![def], filler(3));
        deck_casts(&mut g, catalog::strike_the_weak_spot());
        assert!(!on_board(&g, ids[0]));
        assert_eq!(g.players[1].extra_turns, turns);
    }
}

#[test]
fn a_swallowed_creature_comes_back_with_a_head() {
    let (mut g, ids) = facing(ChallengeKind::Hydra, vec![head()], filler(3));
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    deck_casts(&mut g, catalog::swallow_the_hero_whole());
    assert!(exiled(&g, bear));
    destroy(&mut g, ids[0]);
    settle(&mut g);
    assert!(on_board(&g, bear) && g.battlefield_find(bear).unwrap().controller == 0);
}

#[test]
fn torn_between_heads_and_unified_lunge() {
    let (mut g, ids) = facing(ChallengeKind::Hydra, vec![head(); 3], vec![]);
    deck_casts(&mut g, catalog::torn_between_heads());
    assert_eq!((life(&g, 0), ids.iter().filter(|&&h| tapped(&g, h)).count()), (15, 2));
    deck_casts(&mut g, catalog::unified_lunge());
    assert_eq!(life(&g, 0), 12);
}

// ── The Horde's cards ────────────────────────────────────────────────────────

fn charge(g: &mut GameState, attacker: CardId) {
    g.active_player_idx = 1;
    g.battlefield_find_mut(attacker).unwrap().tapped = false;
    assert!(attack(g, attacker, 0));
}

#[test]
fn the_hordes_sorceries_reach_attacking_minotaurs() {
    let (mut g, ids) = facing(ChallengeKind::Horde, vec![catalog::minotaur_goreseeker()], filler(4));
    g.active_player_idx = 1;
    let sorceries =
        [catalog::consuming_rage(), catalog::descend_on_the_prey(), catalog::touch_of_the_horned_god(), catalog::unquenchable_fury_tbth()];
    for def in sorceries {
        deck_casts(&mut g, def);
    }
    charge(&mut g, ids[0]);
    assert_eq!(pt(&g, ids[0]), (5, 2));
    for k in [Keyword::FirstStrike, Keyword::MustBeBlocked, Keyword::Deathtouch, Keyword::Menace] {
        assert!(has(&g, ids[0], k.clone()), "{k:?}");
    }
    combat(&mut g);
    assert!(!on_board(&g, ids[0]), "consumed at end of combat");
    assert_eq!(life(&g, 0), 15);
}

#[test]
fn keranos_strikes_as_combat_begins() {
    let (mut g, ids) = facing(ChallengeKind::Horde, vec![catalog::minotaur_goreseeker(), catalog::mogiss_chosen()], filler(4));
    g.active_player_idx = 1;
    deck_casts(&mut g, catalog::intervention_of_keranos());
    assert!(on_board(&g, ids[0]));
    begin(&mut g, 1, TurnStep::BeginCombat);
    settle(&mut g);
    assert!(!on_board(&g, ids[0]) && on_board(&g, ids[1]));
}

#[test]
fn the_reckless_and_the_chosen() {
    let (mut g, ids) = facing(ChallengeKind::Horde, vec![catalog::reckless_minotaur()], filler(4));
    end_step(&mut g, 0);
    assert!(!on_board(&g, ids[0]));
    deck_casts(&mut g, catalog::mogiss_chosen());
    assert!(tapped(&g, of_name(&g, "Mogis's Chosen")[0]));
}

/// Each idol casts one card more, and rewards from the battlefield or the library.
#[test]
fn idols_speed_the_horde_and_reward_the_heroes() {
    let idols = [catalog::altar_of_mogis(), catalog::massacre_totem(), catalog::plundered_statue(), catalog::refreshing_elixir(), catalog::vitality_salve()];
    for def in idols {
        let name = def.name;
        let (mut g, ids) = facing(ChallengeKind::Horde, vec![def], vec![catalog::minotaur_younghorn(); 11]);
        main_phase(&mut g, 1);
        assert_eq!(named(&g, "Minotaur Younghorn"), 3, "{name}");
        let bear = bury(&mut g, 0, catalog::grizzly_bears());
        destroy(&mut g, ids[0]);
        settle(&mut g);
        let state = (named(&g, "Minotaur Younghorn"), g.players[1].library.len(), cards(&g, 0), life(&g, 0), on_board(&g, bear));
        let expect = match name {
            "Altar of Mogis" => (1, 8, 0, 20, false),
            "Massacre Totem" => (3, 1, 0, 20, false),
            "Plundered Statue" => (3, 8, 1, 20, false),
            "Refreshing Elixir" => (3, 8, 0, 25, false),
            _ => (3, 8, 0, 20, true),
        };
        assert_eq!(state, expect, "{name}");
    }
}

// ── Xenagos's cards ──────────────────────────────────────────────────────────

#[test]
fn revelers_reward() {
    let all = [
        (catalog::ecstatic_piper(), (2, 0)),
        (catalog::maddened_oread(), (3, 0)),
        (catalog::pheres_band_revelers(), (0, 1)),
        (catalog::serpent_dancers(), (0, 1)),
        (catalog::wild_maenads(), (3, 0)),
        (catalog::rollicking_throng(), (0, 0)),
    ];
    for (def, (gain, draw)) in all {
        let name = def.name;
        let (mut g, ids) = facing(ChallengeKind::Xenagos, vec![catalog::xenagos_ascended(), def], filler(4));
        destroy(&mut g, ids[1]);
        assert_eq!((life(&g, 0), cards(&g, 0)), (20 + gain, draw), "{name}");
    }
}

#[test]
fn a_piper_and_a_throng_arrive() {
    let (mut g, ids) = facing(ChallengeKind::Xenagos, vec![catalog::xenagos_ascended()], vec![catalog::ecstatic_piper()]);
    deck_casts(&mut g, catalog::rollicking_throng());
    assert_eq!(named(&g, "Ecstatic Piper"), 1, "the Throng's next card");
    assert!(has(&g, ids[0], Keyword::MustAttack), "the Piper's call");
}

#[test]
fn five_revelers_panic() {
    let mut with = vec![catalog::maddened_oread(), catalog::dance_of_panic(), catalog::dance_of_flame()];
    with.extend(vec![catalog::rollicking_throng(); 3]);
    let (mut g, ids) = facing(ChallengeKind::Xenagos, with, filler(4));
    assert!(!has(&g, ids[0], Keyword::MustAttack) && !has(&g, ids[3], Keyword::Haste));
    ready(&mut g, 1, catalog::rollicking_throng());
    assert!(has(&g, ids[0], Keyword::MustAttack) && has(&g, ids[3], Keyword::Haste) && has(&g, ids[3], Keyword::MustAttack));
    g.active_player_idx = 1;
    let all: Vec<_> = of_name(&g, "Rollicking Throng").into_iter().chain([ids[0]]).map(|id| (id, 0)).collect();
    assert!(attack_all(&mut g, &all));
    assert_eq!(life(&g, 0), 15, "Dance of Flame, once for each");
}

#[test]
fn the_impulses_and_the_strike() {
    let (mut g, _) = facing(ChallengeKind::Xenagos, vec![catalog::xenagos_ascended()], vec![]);
    deck_casts(&mut g, catalog::xenagoss_strike());
    assert_eq!(life(&g, 0), 16);
    deck_casts(&mut g, catalog::impulsive_destruction());
    assert_eq!(life(&g, 0), 13, "no artifact, no enchantment");
    let ring = ready(&mut g, 0, catalog::sol_ring());
    script(&mut g, [yes()]);
    deck_casts(&mut g, catalog::impulsive_destruction());
    assert_eq!((life(&g, 0), on_board(&g, ring)), (13, false));
    for _ in 0..3 {
        bury(&mut g, 1, catalog::ecstatic_piper());
    }
    g.active_player_idx = 1;
    deck_casts(&mut g, catalog::impulsive_return());
    assert_eq!((named(&g, "Ecstatic Piper"), life(&g, 0)), (2, 13));
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    deck_casts(&mut g, catalog::rip_to_pieces());
    begin(&mut g, 1, TurnStep::BeginCombat);
    settle(&mut g);
    assert_eq!((life(&g, 0), on_board(&g, bear)), (13 - 2 - 2, false));
}

// ── The heroes ───────────────────────────────────────────────────────────────

/// Seat 0 has `def`; a 2/2 of its own and one of seat 1's.
fn hero(def: CardDefinition) -> (GameState, CardId, CardId, CardId) {
    let mut g = pod(2);
    let it = g.seat_hero(0, def);
    flood(&mut g, 0);
    let (mine, theirs) = (ready(&mut g, 0, catalog::grizzly_bears()), ready(&mut g, 1, catalog::grizzly_bears()));
    (g, it, mine, theirs)
}

#[test]
fn heroes_that_tap() {
    let (mut g, h, mine, _) = hero(catalog::the_avenger());
    assert!(activate(&mut g, h, 0, &[perm(mine)]) && has(&g, mine, Keyword::Deathtouch) && tapped(&g, h));
    let (mut g, h, mine, _) = hero(catalog::the_hunter());
    assert!(activate(&mut g, h, 0, &[perm(mine)]) && pt(&g, mine) == (3, 3));
    let (mut g, h, mine, _) = hero(catalog::the_warrior());
    assert!(activate(&mut g, h, 0, &[perm(mine)]) && has(&g, mine, Keyword::Haste));
    let (mut g, h, _, theirs) = hero(catalog::the_philosopher());
    assert!(activate(&mut g, h, 0, &[perm(theirs)]) && tapped(&g, theirs));
    let (mut g, h, ..) = hero(catalog::the_harvester());
    hand(&mut g, 0, catalog::island());
    assert!(activate(&mut g, h, 0, &[]));
    assert_eq!((cards(&g, 0), g.players[0].graveyard.len()), (1, 1));
    let (mut g, h, mine, _) = hero(catalog::the_protector());
    assert!(activate(&mut g, h, 0, &[perm(mine)]));
    cast(&mut g, catalog::shock(), &[perm(mine)]);
    assert!(on_board(&g, mine), "one of the two is prevented");
}

#[test]
fn heroes_that_leave() {
    let (mut g, h, mine, _) = hero(catalog::the_general());
    g.battlefield_find_mut(mine).unwrap().tapped = true;
    assert!(activate(&mut g, h, 0, &[]));
    assert!(pt(&g, mine) == (3, 3) && !tapped(&g, mine) && exiled(&g, h));
    let (mut g, h, mine, _) = hero(catalog::the_provider());
    assert!(activate(&mut g, h, 0, &[perm(mine)]));
    assert_eq!((pt(&g, mine), life(&g, 0)), ((4, 4), 24));
    let (mut g, h, mine, theirs) = hero(catalog::the_savant());
    assert!(activate(&mut g, h, 0, &[]));
    assert!(tapped(&g, theirs) && !tapped(&g, mine));
    until(&mut g, 1, TurnStep::Upkeep);
    assert!(tapped(&g, theirs));
    let (mut g, h, mine, theirs) = hero(catalog::the_tyrant());
    assert!(activate(&mut g, h, 0, &[]));
    assert_eq!((pt(&g, mine), pt(&g, theirs)), ((2, 2), (1, 1)));
    let (mut g, h, mine, _) = hero(catalog::the_warmonger());
    assert!(activate(&mut g, h, 0, &[]) && pt(&g, mine) == (4, 2) && has(&g, mine, Keyword::Haste));
    let (mut g, h, ..) = hero(catalog::the_champion());
    let relic = on_top(&mut g, 0, catalog::the_one_ring());
    assert!(activate(&mut g, h, 0, &[]));
    assert!(on_board(&g, relic) && exiled(&g, h));
}

#[test]
fn heroes_that_change_the_start() {
    let (g, ..) = hero(catalog::the_slayer());
    assert_eq!((life(&g, 0), life(&g, 1)), (27, 20));
    let (g, ..) = hero(catalog::the_vanquisher());
    assert_eq!((g.starting_hand_size(0), g.starting_hand_size(1)), (8, 7));
    let (mut g, ..) = hero(catalog::the_explorer());
    for expect in [true, true, false] {
        let land = hand(&mut g, 0, catalog::island());
        assert_eq!(g.perform_action(GameAction::PlayLand(land)).is_ok(), expect);
    }
    let (mut g, _, mine, theirs) = hero(catalog::the_destined());
    g.players[0].mana_pool = Default::default();
    g.players[0].mana_pool.add(crabomination::mana::Color::Green, 1);
    let card_id = hand(&mut g, 0, catalog::monstrous_growth());
    for (at, expect) in [(theirs, false), (mine, true)] {
        let growth = GameAction::CastSpell { card_id, target: Some(perm(at)), additional_targets: vec![], mode: None, x_value: None };
        assert_eq!(g.perform_action(growth).is_ok(), expect, "{{1}}{{G}} is {{G}}");
    }
}

#[test]
fn hero_gear() {
    let gear = [
        (catalog::axe_of_the_warmonger(), (4, 3), Some(Keyword::Haste)),
        (catalog::cloak_of_the_philosopher(), (3, 3), None),
        (catalog::lash_of_the_tyrant(), (3, 4), Some(Keyword::Deathtouch)),
        (catalog::spear_of_the_general(), (4, 2), Some(Keyword::FirstStrike)),
        (catalog::bow_of_the_hunter(), (2, 2), None),
    ];
    for (def, size, keyword) in gear {
        let name = def.name;
        let (mut g, h, mine, theirs) = hero(def);
        assert!(super::judge_kit::equip(&mut g, h, mine), "{name}");
        assert!(pt(&g, mine) == size && keyword.is_none_or(|k| has(&g, mine, k)), "{name}");
        match name {
            "Bow of the Hunter" => {
                assert!(activate(&mut g, mine, 0, &[perm(theirs)]) && !on_board(&g, theirs));
            }
            "Cloak of the Philosopher" => {
                g.battlefield_find_mut(mine).unwrap().tapped = true;
                assert!(activate(&mut g, h, 0, &[]) && !tapped(&g, mine));
            }
            _ => {}
        }
    }
}

/// The table is laid out for any seat, its Hero cards dealt (`Variant::set_up`), and saves and loads.
#[test]
fn a_variant_deals_the_heroes() {
    for (variant, cards) in [(Variant::Hydra, 2), (Variant::Horde, 3), (Variant::Xenagos, 3)] {
        let mut g = pod(3);
        variant.set_up(&mut g, 1, Difficulty::Normal);
        assert_eq!((g.challenge_seat(), g.active_player_idx), (Some(1), 2));
        for seat in [0, 2] {
            let heroes = g.battlefield.iter().filter(|c| c.controller == seat && c.definition.is_hero());
            assert_eq!(heroes.count(), cards, "{variant:?}");
        }
        let back: GameState = serde_json::from_str(&serde_json::to_string(&g).unwrap()).unwrap();
        assert_eq!(back.challenge_seat(), Some(1));
        drain_stack(&mut g);
    }
}

/// "If the Horde would lose life, put that many cards … into its graveyard" *instead* (CR 614.6): nobody has lost life, so
/// Vito and Bloodthirsty Conqueror don't feed each other for ever (3-seat pod, seed 36905 game 11).
#[test]
fn a_deck_that_would_lose_life_has_lost_none() {
    for (kind, taken) in [(ChallengeKind::Horde, 1), (ChallengeKind::Hydra, 0), (ChallengeKind::Xenagos, 0)] {
        let (mut g, boss) = against(kind, 2, filler(9));
        ready(&mut g, 0, catalog::vito_thorn_of_the_dusk_rose());
        ready(&mut g, 0, catalog::bloodthirsty_conqueror());
        let was = life(&g, 0);
        resolve(&mut g, &crabomination::effect::shortcut::gain_life(1), CardId(0), 0);
        settle(&mut g);
        assert!(g.game_over.is_none(), "{kind:?}");
        assert_eq!((life(&g, 0) - was, g.players[boss].graveyard.len()), (1, taken), "{kind:?}");
        assert_eq!(g.players[boss].life_lost_this_turn, 0, "{kind:?}");
    }
}
