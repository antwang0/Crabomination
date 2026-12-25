//! The two-hundred-twenty-ninth run, first part: the newer mechanics (evoke,
//! impending, warp, mutate, rooms, roles) under effects that change the board.

use super::cr_subrules_a::*;
use crabomination::card::{CardType, CounterType, Keyword, LandType};
use crabomination::catalog;
use crabomination::decision::ScriptedDecider;
use crabomination::game::*;
use crabomination::mana::Color;

pub(super) fn perm(id: CardId) -> Option<Target> {
    Some(Target::Permanent(id))
}

pub(super) fn script(g: &mut GameState, answers: Vec<DecisionAnswer>) {
    g.decider = Box::new(ScriptedDecider::new(answers));
}

pub(super) fn on_board(g: &GameState, id: CardId) -> bool {
    g.battlefield_find(id).is_some()
}

pub(super) fn buried(g: &GameState, p: usize, id: CardId) -> bool {
    g.players[p].graveyard.iter().any(|c| c.id == id)
}

pub(super) fn held(g: &GameState, p: usize, id: CardId) -> bool {
    g.players[p].hand.iter().any(|c| c.id == id)
}

pub(super) fn exiled(g: &GameState, id: CardId) -> bool {
    g.exile.iter().any(|c| c.id == id)
}

/// Exactly `n` mana of each color and `c` colorless in `p`'s pool.
pub(super) fn pool(g: &mut GameState, p: usize, n: u32, c: u32) {
    g.players[p].mana_pool = Default::default();
    for color in Color::ALL {
        g.players[p].mana_pool.add(color, n);
    }
    g.players[p].mana_pool.add_colorless(c);
}

/// `p` acts with priority, off whatever is in the pool; nothing resolves yet.
pub(super) fn act(g: &mut GameState, p: usize, action: GameAction) -> bool {
    g.priority.player_with_priority = p;
    g.perform_action(action).is_ok()
}

/// `p` acts off a full pool on their own turn, and the stack settles.
pub(super) fn go(g: &mut GameState, p: usize, action: GameAction) -> bool {
    fund(g, p);
    if g.stack.is_empty() {
        g.active_player_idx = p;
    }
    let ok = act(g, p, action);
    drain_stack(g);
    ok
}

/// The top of the stack resolves, and nothing after it.
pub(super) fn resolve_top(g: &mut GameState) {
    g.resolve_top_of_stack().unwrap();
}

/// Turns pass until `p`'s next precombat main phase.
pub(super) fn main_of(g: &mut GameState, p: usize) {
    step_to(g, TurnStep::Upkeep);
    loop {
        g.perform_action(GameAction::PassPriority).unwrap();
        if g.active_player_idx == p && g.step == TurnStep::PreCombatMain && g.stack.is_empty() {
            return;
        }
    }
}

pub(super) fn plain(card_id: CardId, target: Option<Target>) -> GameAction {
    GameAction::CastSpell { card_id, target, additional_targets: vec![], mode: None, x_value: None }
}

pub(super) fn plain_x(card_id: CardId, x: u32) -> GameAction {
    GameAction::CastSpell { card_id, target: None, additional_targets: vec![], mode: None, x_value: Some(x) }
}

pub(super) fn alt(card_id: CardId, pitch_card: Option<CardId>, target: Option<Target>) -> GameAction {
    GameAction::CastSpellAlternative { card_id, pitch_card, target, additional_targets: vec![], mode: None, x_value: None }
}

pub(super) fn adventure(card_id: CardId, target: Option<Target>) -> GameAction {
    GameAction::CastAdventure { card_id, target, additional_targets: vec![], mode: None, x_value: None }
}

pub(super) fn ability(card_id: CardId, ability_index: usize, target: Option<Target>) -> GameAction {
    GameAction::ActivateAbility { card_id, ability_index, target, additional_targets: vec![], x_value: None, mode: None }
}

fn evoke_solitude(g: &mut GameState, p: usize) -> CardId {
    let id = g.add_card_to_hand(p, catalog::solitude());
    let pitch = g.add_card_to_hand(p, catalog::serra_angel());
    fund(g, p);
    g.active_player_idx = p;
    assert!(act(g, p, alt(id, Some(pitch), None)));
    id
}

/// CR 702.74a — evoke's sacrifice is an enters trigger: Torpor Orb, an
/// opponent's Elesh Norn or Humility leaves the evoked creature in play.
#[test]
fn cr_702_74a_an_evoked_creature_without_its_trigger_stays() {
    let quiet = [(0, catalog::torpor_orb()), (1, catalog::elesh_norn_mother_of_machines()), (1, catalog::humility())];
    for hush in std::iter::once(None).chain(quiet.map(Some)) {
        let mut g = game(2);
        let quiet = hush.is_some();
        if let Some((p, def)) = hush {
            g.add_card_to_battlefield(p, def);
        }
        let id = evoke_solitude(&mut g, 0);
        drain_stack(&mut g);
        assert_eq!(on_board(&g, id), quiet);
    }
}

/// CR 400.7 / 702.74a — blinked with the sacrifice trigger waiting, an evoked
/// Solitude comes back as a new object that nobody sacrifices.
#[test]
fn cr_702_74a_a_blinked_evoke_creature_stays() {
    let mut g = game(2);
    let id = evoke_solitude(&mut g, 0);
    resolve_top(&mut g);
    assert!(on_board(&g, id) && !g.stack.is_empty(), "triggers wait");
    let blink = g.add_card_to_hand(0, catalog::ephemerate());
    fund(&mut g, 0);
    assert!(act(&mut g, 0, plain(blink, perm(id))));
    drain_stack(&mut g);
    assert!(on_board(&g, id));
}

/// CR 614.1c / 616.1 — Walking Ballista for one under Hardened Scales enters
/// with two counters, three under a Winding Constrictor besides.
#[test]
fn cr_614_1c_hardened_scales_on_an_x_creature() {
    let mut g = game(2);
    g.add_card_to_battlefield(0, catalog::hardened_scales());
    for want in [2, 3] {
        let id = g.add_card_to_hand(0, catalog::walking_ballista());
        assert!(go(&mut g, 0, plain_x(id, 1)));
        assert_eq!(pt(&g, id), (want, want));
        g.add_card_to_battlefield(0, catalog::winding_constrictor());
    }
}

/// CR 603.2 — Bonecrusher Giant answers the spell that targets it, whether or
/// not the spell kills it.
#[test]
fn cr_603_2_bonecrusher_giant_hits_the_caster() {
    let mut g = game(2);
    let giant = g.add_card_to_battlefield(0, catalog::bonecrusher_giant());
    let life = g.players[1].life;
    play(&mut g, 1, catalog::murder(), perm(giant));
    assert!(!on_board(&g, giant));
    assert_eq!(life - g.players[1].life, 2);
}

/// CR 715.3d — an Adventure that fizzles isn't exiled on an adventure.
#[test]
fn cr_715_3d_a_fizzled_adventure_goes_to_the_graveyard() {
    for fizzle in [false, true] {
        let mut g = game(2);
        let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
        let id = g.add_card_to_hand(0, catalog::brazen_borrower());
        fund(&mut g, 0);
        assert!(act(&mut g, 0, adventure(id, perm(bear))));
        if fizzle {
            let kill = g.add_card_to_hand(1, catalog::murder());
            fund(&mut g, 1);
            assert!(act(&mut g, 1, plain(kill, perm(bear))));
        }
        drain_stack(&mut g);
        assert_eq!((exiled(&g, id), buried(&g, 0, id)), (!fizzle, fizzle));
    }
}

/// CR 715.4 — on the stack an Adventure has its own mana value: Chalice at two
/// counters Petty Theft, not the Borrower.
#[test]
fn cr_715_4_chalice_reads_the_adventures_mana_value() {
    for theft in [false, true] {
        let mut g = game(2);
        let chalice = g.add_card_to_battlefield(1, catalog::chalice_of_the_void());
        g.battlefield_find_mut(chalice).unwrap().add_counters(CounterType::Charge, 2);
        let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
        let id = g.add_card_to_hand(0, catalog::brazen_borrower());
        let action = if theft { adventure(id, perm(bear)) } else { plain(id, None) };
        assert!(go(&mut g, 0, action));
        assert_eq!((on_board(&g, id), on_board(&g, bear)), (!theft, true));
    }
}

/// CR 603.6a — Valakut and six Mountains returned at once: each Mountain sees
/// the five others.
#[test]
fn cr_603_6a_valakut_returned_with_its_mountains() {
    let mut g = game(2);
    g.add_card_to_graveyard(0, catalog::valakut_the_molten_pinnacle());
    for _ in 0..6 {
        g.add_card_to_graveyard(0, catalog::mountain());
    }
    script(&mut g, vec![DecisionAnswer::Bool(true); 12]);
    play(&mut g, 0, catalog::splendid_reclamation(), None);
    assert_eq!(g.players[1].life, 20 - 18);
}

/// CR 702.66 — Murktide Regent counts the instants and sorceries delved, not
/// the rest.
#[test]
fn cr_702_66_murktide_counts_what_it_delved() {
    let mut g = game(2);
    let mut delve_cards: Vec<CardId> = (0..3).map(|_| g.add_card_to_graveyard(0, catalog::lightning_bolt())).collect();
    delve_cards.extend((0..2).map(|_| g.add_card_to_graveyard(0, catalog::grizzly_bears())));
    let id = g.add_card_to_hand(0, catalog::murktide_regent());
    assert!(go(
        &mut g,
        0,
        GameAction::CastSpellDelve { card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None, delve_cards }
    ));
    assert_eq!(pt(&g, id), (6, 6));
}

/// CR 702.93a / 603.2 — Hushbringer: a dying creature's undying doesn't
/// trigger.
#[test]
fn cr_603_2_hushbringer_stops_undying() {
    for hush in [false, true] {
        let mut g = game(2);
        if hush {
            g.add_card_to_battlefield(1, catalog::hushbringer());
        }
        let wolf = g.add_card_to_battlefield(0, catalog::young_wolf());
        play(&mut g, 1, catalog::murder(), perm(wolf));
        assert_eq!(on_board(&g, wolf), !hush);
    }
}

/// CR 613.7 — Blood Moon and Harbinger of the Seas: the later one names the
/// land's type.
#[test]
fn cr_613_7_blood_moon_and_harbinger_of_the_seas() {
    for moon_last in [false, true] {
        let mut g = game(2);
        let land = g.add_card_to_battlefield(0, catalog::steam_vents());
        let mut both = vec![catalog::blood_moon(), catalog::harbinger_of_the_seas()];
        if moon_last {
            both.reverse();
        }
        for def in both {
            play(&mut g, 0, def, None);
        }
        let want = if moon_last { LandType::Mountain } else { LandType::Island };
        assert_eq!(g.computed_permanent(land).unwrap().subtypes().land_types, vec![want]);
    }
}

/// CR 205.1a — Oko's and Kenrith's Elks are creatures and nothing else, but
/// stay legendary.
#[test]
fn cr_205_1a_an_elk_is_no_artifact() {
    let mut g = game(2);
    let bird = g.add_card_to_battlefield(1, catalog::ornithopter());
    play(&mut g, 0, catalog::kenriths_transformation(), perm(bird));
    assert_eq!(pt(&g, bird), (3, 3));
    let oko = g.add_card_to_battlefield(0, catalog::oko_thief_of_crowns());
    let sheet = g.add_card_to_battlefield(1, catalog::ornithopter());
    assert!(go(&mut g, 0, GameAction::ActivateLoyaltyAbility { card_id: oko, ability_index: 1, target: perm(sheet), x_value: None }));
    for id in [bird, sheet] {
        assert_eq!(g.computed_permanent(id).unwrap().card_types(), &[CardType::Creature]);
        assert!(!has(&g, id, &Keyword::Flying));
    }
}

/// CR 702.170d — a plotted card waits for a later turn.
#[test]
fn cr_702_170d_a_plotted_card_waits_a_turn() {
    let mut g = game(2);
    let id = g.add_card_to_hand(0, catalog::slickshot_show_off());
    let cast = || GameAction::CastPlotted { card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None };
    assert!(go(&mut g, 0, GameAction::Plot { card_id: id }));
    assert!(!go(&mut g, 0, cast()));
    main_of(&mut g, 0);
    g.players[0].mana_pool = Default::default();
    assert!(act(&mut g, 0, cast()), "free");
}

/// CR 702.143d / 118.7 — a foretold spell still pays Thalia's tax.
#[test]
fn cr_702_143_a_foretold_spell_is_taxed() {
    for tax in [false, true] {
        let mut g = game(2);
        let id = g.add_card_to_hand(0, catalog::behold_the_multiverse());
        assert!(go(&mut g, 0, GameAction::Foretell { card_id: id }));
        main_of(&mut g, 0);
        if tax {
            g.add_card_to_battlefield(1, catalog::thalia_guardian_of_thraben());
        }
        g.players[0].mana_pool = Default::default();
        g.players[0].mana_pool.add(Color::Blue, 2);
        let cast = GameAction::CastForetold { card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None };
        assert_eq!(act(&mut g, 0, cast), !tax);
    }
}

/// CR 702.176a — an impending Overlord is a creature once its last time counter
/// is gone, however it went; Doubling Season doubles them.
#[test]
fn cr_702_176a_impending_counters() {
    let mut g = game(2);
    g.add_card_to_battlefield(0, catalog::doubling_season());
    let id = g.add_card_to_hand(0, catalog::overlord_of_the_mistmoors());
    assert!(go(&mut g, 0, alt(id, None, None)));
    assert_eq!(g.battlefield_find(id).unwrap().counter_count(CounterType::Time), 8);
    assert!(!g.computed_permanent(id).unwrap().card_types().contains(&CardType::Creature));
    let mage = g.add_card_to_battlefield(0, catalog::vampire_hexmage());
    assert!(go(&mut g, 0, ability(mage, 0, perm(id))));
    assert!(g.computed_permanent(id).unwrap().card_types().contains(&CardType::Creature));
    assert_eq!(pt(&g, id), (6, 6));
}

/// CR 704.5z — a second Role by the same player sends the older one away; one
/// by another player doesn't.
#[test]
fn cr_704_5z_the_newest_role_stays() {
    let mut g = game(2);
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let roles = |g: &GameState| -> Vec<String> {
        g.battlefield.iter().filter(|c| c.is_token && c.attached_to == Some(bear)).map(|c| c.definition.name.to_string()).collect()
    };
    play(&mut g, 0, catalog::royal_treatment(), perm(bear));
    assert_eq!(roles(&g).len(), 1);
    play(&mut g, 0, catalog::monstrous_rage(), perm(bear));
    assert_eq!(roles(&g).len(), 1);
    assert!(roles(&g)[0].contains("Monster"));
    g.battlefield_find_mut(bear).unwrap().controller = 1;
    play(&mut g, 1, catalog::monstrous_rage(), perm(bear));
    assert_eq!(roles(&g).len(), 2);
}

/// CR 310.11b — a Siege's last defense counter taken by Vampire Hexmage defeats
/// it: it is exiled and cast transformed.
#[test]
fn cr_310_11b_a_siege_without_counters_is_defeated() {
    let mut g = game(2);
    let id = play(&mut g, 0, catalog::invasion_of_zendikar(), None);
    let mage = g.add_card_to_battlefield(0, catalog::vampire_hexmage());
    assert!(go(&mut g, 0, ability(mage, 0, perm(id))));
    assert_eq!(g.battlefield_find(id).map(|c| c.definition.name), Some("Awakened Skyclave"));
}

/// CR 702.140 / 730.3 — a merged permanent leaves as one: both cards go to the
/// same zone, and it died once.
#[test]
fn cr_730_3_a_merged_permanent_leaves_together() {
    for bounce in [false, true] {
        let mut g = game(2);
        let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
        let id = g.add_card_to_hand(0, catalog::gemrazer());
        assert!(go(&mut g, 0, GameAction::CastMutate { card_id: id, target: bear, on_top: true, x_value: None }));
        let merged = g.battlefield.iter().find(|c| c.definition.name == "Gemrazer").expect("on top").id;
        assert_eq!(g.battlefield.iter().filter(|c| c.controller == 0).count(), 1);
        g.add_card_to_battlefield(1, catalog::blood_artist());
        let life = g.players[0].life;
        play(&mut g, 1, if bounce { catalog::unsummon() } else { catalog::murder() }, perm(merged));
        let zone = |p: &crabomination::player::Player| if bounce { p.hand.len() } else { p.graveyard.len() };
        assert_eq!(zone(&g.players[0]), 2, "bounce {bounce}");
        assert_eq!(life - g.players[0].life, i32::from(!bounce));
    }
}

/// CR 400.7 — dash and warp follow the object: blinked, the creature is neither
/// returned nor exiled at end of turn.
#[test]
fn cr_400_7_a_blinked_dash_or_warp_creature_stays() {
    for def in [catalog::mardu_scout(), catalog::nova_hellkite()] {
        for blink in [false, true] {
            let mut g = game(2);
            let id = g.add_card_to_hand(0, def.clone());
            assert!(go(&mut g, 0, alt(id, None, None)), "{}", def.name);
            if blink {
                play(&mut g, 0, catalog::cloudshift(), perm(id));
            }
            step_to(&mut g, TurnStep::Upkeep);
            assert_eq!(on_board(&g, id), blink, "{}", def.name);
        }
    }
}

/// CR 702.122c / 301.7 — a crewed Vehicle stays a creature after its crew dies,
/// until end of turn.
#[test]
fn cr_702_122_a_crew_that_dies_leaves_a_creature() {
    let mut g = game(2);
    let copter = g.add_card_to_battlefield(0, catalog::smugglers_copter());
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    assert!(go(&mut g, 0, GameAction::Crew { vehicle: copter, crew_creatures: vec![bear] }), "a sick creature crews");
    play(&mut g, 1, catalog::murder(), perm(bear));
    let is_creature = |g: &GameState| g.computed_permanent(copter).unwrap().card_types().contains(&CardType::Creature);
    assert!(is_creature(&g));
    step_to(&mut g, TurnStep::Upkeep);
    assert!(!is_creature(&g));
}

/// CR 702.51a — convoke pays colored mana only with a creature of the color;
/// summoning sickness doesn't matter.
#[test]
fn cr_702_51a_convoke_and_colors() {
    for red in [false, true] {
        let mut g = game(2);
        let def = if red { catalog::raging_goblin() } else { catalog::grizzly_bears() };
        let convoke_creatures: Vec<CardId> = (0..4).map(|_| g.add_card_to_battlefield(0, def.clone())).collect();
        let id = g.add_card_to_hand(0, catalog::stoke_the_flames());
        g.players[0].mana_pool = Default::default();
        let cast = GameAction::CastSpellConvoke {
            card_id: id,
            target: Some(Target::Player(1)),
            additional_targets: vec![],
            mode: None,
            x_value: None,
            convoke_creatures,
        };
        assert_eq!(act(&mut g, 0, cast), red);
    }
}

/// CR 702.35a / 614.6 — madness replaces the discard's destination: under Rest
/// in Peace the card may still be exiled for madness and cast.
#[test]
fn cr_702_35a_madness_under_rest_in_peace() {
    let mut g = game(2);
    g.add_card_to_battlefield(1, catalog::rest_in_peace());
    let id = g.add_card_to_hand(0, catalog::basking_rootwalla());
    script(&mut g, vec![DecisionAnswer::Discard(vec![id]), DecisionAnswer::Bool(true), DecisionAnswer::Bool(true)]);
    play(&mut g, 1, catalog::mind_rot(), Some(Target::Player(0)));
    assert!(on_board(&g, id));
}

/// CR 702.61a — under split second no spell or non-mana ability, but mana
/// abilities work.
#[test]
fn cr_702_61a_split_second_allows_mana_abilities() {
    let mut g = game(2);
    let rock = g.add_card_to_battlefield(1, catalog::sol_ring());
    let mage = g.add_card_to_battlefield(1, catalog::vampire_hexmage());
    let elf = g.add_card_to_battlefield(1, catalog::llanowar_elves());
    g.clear_sickness(elf);
    put_on_stack(&mut g, 0, catalog::krosan_grip(), perm(rock));
    let bolt = g.add_card_to_hand(1, catalog::lightning_bolt());
    fund(&mut g, 1);
    assert!(!act(&mut g, 1, plain(bolt, Some(Target::Player(0)))));
    assert!(!act(&mut g, 1, ability(mage, 0, perm(rock))));
    assert!(act(&mut g, 1, ability(elf, 0, None)));
}

/// CR 709.5 — a Room has the mana value of its unlocked halves, both of them in
/// hand.
#[test]
fn cr_709_5_a_rooms_mana_value() {
    let mut g = game(2);
    let id = g.add_card_to_hand(0, catalog::bottomless_pool_locker_room());
    let card = g.players[0].hand.iter().find(|c| c.id == id).unwrap().face_view(false).unwrap();
    assert_eq!(card.definition.cost.cmc(), 6, "both halves in hand");
    assert!(go(&mut g, 0, GameAction::CastRoomDoor { card_id: id, right: false }));
    assert_eq!(mv(&g, id), 1);
    assert!(go(&mut g, 0, GameAction::UnlockRoomDoor { card_id: id, right: true }));
    assert_eq!(mv(&g, id), 6);
}

/// CR 601.3 / 101.2 — Drannith Magistrate stops a cast from exile: a creature
/// back from its adventure stays there.
#[test]
fn cr_101_2_drannith_magistrate_and_an_adventure() {
    for lock in [false, true] {
        let mut g = game(2);
        let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
        let id = g.add_card_to_hand(0, catalog::brazen_borrower());
        assert!(go(&mut g, 0, adventure(id, perm(bear))));
        if lock {
            g.add_card_to_battlefield(1, catalog::drannith_magistrate());
        }
        let cast = GameAction::CastAdventureCreature { card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None };
        assert_eq!(go(&mut g, 0, cast), !lock);
    }
}

/// CR 119.4 — life can't be paid that isn't there: Street Wraith at one life.
#[test]
fn cr_119_4_a_life_cost_past_the_life_total() {
    for life in [1, 2] {
        let mut g = game(2);
        g.players[0].life = life;
        let id = g.add_card_to_hand(0, catalog::street_wraith());
        fund(&mut g, 0);
        assert_eq!(act(&mut g, 0, GameAction::Cycle { card_id: id, x_value: None }), life == 2);
    }
}

/// CR 107.4f — a Phyrexian symbol at one life takes mana or nothing.
#[test]
fn cr_107_4f_phyrexian_mana_at_one_life() {
    for (life, blue, ok) in [(1, 0, false), (1, 1, true), (2, 0, false), (3, 0, true)] {
        let mut g = game(2);
        g.players[0].life = life;
        g.players[0].mana_pool = Default::default();
        g.players[0].mana_pool.add(Color::Blue, blue);
        let id = g.add_card_to_hand(0, catalog::gitaxian_probe());
        let cast = act(&mut g, 0, plain(id, Some(Target::Player(1))));
        // Two life is payable from two (CR 119.4), and loses the game.
        assert_eq!(cast, ok || life == 2, "life {life}, blue {blue}");
    }
}

/// CR 119.4 / 118.9 — Bolas's Citadel: a spell off the top costs its mana value
/// in life, a land nothing.
#[test]
fn cr_118_9_bolass_citadel() {
    let mut g = game(2);
    g.add_card_to_battlefield(0, catalog::bolass_citadel());
    g.players[0].life = 3;
    g.players[0].mana_pool = Default::default();
    let next = g.next_id();
    g.players[0].add_to_library_top(next, catalog::serra_angel());
    assert!(!act(&mut g, 0, plain(next, None)), "five life from three");
    let next = g.next_id();
    g.players[0].add_to_library_top(next, catalog::grizzly_bears());
    assert!(act(&mut g, 0, plain(next, None)));
    drain_stack(&mut g);
    assert!(on_board(&g, next));
    assert_eq!(g.players[0].life, 1);
}

/// CR 702.11 / 702.21 — Nowhere to Run: an opponent's hexproof creature can be
/// targeted, and ward doesn't trigger.
#[test]
fn cr_702_11_nowhere_to_run() {
    for run in [false, true] {
        let mut g = game(2);
        if run {
            g.add_card_to_battlefield(0, catalog::commander_text(&catalog::nowhere_to_run()).unwrap());
        }
        let hex = g.add_card_to_battlefield(1, body("Hex", 2, 2, vec![Keyword::Hexproof]));
        let id = g.add_card_to_hand(0, catalog::murder());
        assert_eq!(go(&mut g, 0, plain(id, perm(hex))), run);
        assert_eq!(on_board(&g, hex), !run);
        let warded = g.add_card_to_battlefield(1, catalog::tomakul_honor_guard());
        let id = g.add_card_to_hand(0, catalog::murder());
        pool(&mut g, 0, 0, 0);
        g.players[0].mana_pool.add(Color::Black, 3);
        assert!(act(&mut g, 0, plain(id, perm(warded))));
        drain_stack(&mut g);
        assert_eq!(on_board(&g, warded), !run, "ward {{2}} unpaid");
    }
}

/// CR 205.1b / 105.3 — Leyline of the Guildpact: every land has each basic land
/// type and its own, every nonland permanent all colors.
#[test]
fn cr_205_1b_leyline_of_the_guildpact() {
    let mut g = game(2);
    g.add_card_to_battlefield(0, catalog::leyline_of_the_guildpact());
    let pool_land = g.add_card_to_battlefield(0, catalog::urborg_tomb_of_yawgmoth());
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let kavu = g.add_card_to_battlefield(0, catalog::territorial_kavu());
    assert_eq!(g.computed_permanent(pool_land).unwrap().subtypes().land_types.len(), 5);
    assert_eq!(g.computed_permanent(bear).unwrap().colors.len(), 5);
    assert_eq!(pt(&g, kavu), (5, 5));
}

/// CR 702.16b / 608.2b — protection gained in response makes a red spell fizzle
/// whole: no card from Electrolyze.
#[test]
fn cr_608_2b_a_fizzled_spell_does_nothing_else() {
    let mut g = game(2);
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let giver = g.add_card_to_battlefield(1, catalog::mother_of_runes());
    g.clear_sickness(giver);
    let hand = g.players[0].hand.len();
    put_on_stack(&mut g, 0, catalog::electrolyze(), perm(bear));
    script(&mut g, vec![DecisionAnswer::Color(Color::Red), DecisionAnswer::Color(Color::Red)]);
    assert!(act(&mut g, 1, ability(giver, 0, perm(bear))));
    drain_stack(&mut g);
    assert!(on_board(&g, bear));
    assert_eq!(g.players[0].hand.len(), hand, "no card");
}

/// CR 603.4 — Dreadhorde Arcanist casts by its live power.
#[test]
fn cr_603_4_dreadhorde_arcanist_reads_live_power() {
    for pump in [false, true] {
        let mut g = game(2);
        let id = g.add_card_to_battlefield(0, catalog::dreadhorde_arcanist());
        let spell = g.add_card_to_graveyard(0, catalog::divination());
        g.active_player_idx = 0;
        if pump {
            g.battlefield_find_mut(id).unwrap().add_counters(CounterType::PlusOnePlusOne, 2);
        }
        script(&mut g, vec![DecisionAnswer::Bool(true)]);
        attack(&mut g, &[id], 1);
        drain_stack(&mut g);
        assert_eq!(exiled(&g, spell), pump);
    }
}

/// CR 702.49 — a ninja enters attacking the player its partner attacked, and
/// never "attacked" itself.
#[test]
fn cr_702_49c_a_ninja_attacks_the_same_player() {
    let mut g = game(3);
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let ninja = g.add_card_to_hand(0, catalog::ingenious_infiltrator());
    g.active_player_idx = 0;
    attack(&mut g, &[bear], 2);
    step_to(&mut g, TurnStep::DeclareBlockers);
    fund(&mut g, 0);
    assert!(act(&mut g, 0, GameAction::Ninjutsu { ninja, returning: bear }));
    drain_stack(&mut g);
    assert!(held(&g, 0, bear));
    step_to(&mut g, TurnStep::PostCombatMain);
    assert_eq!((g.players[1].life, g.players[2].life), (20, 18));
}
