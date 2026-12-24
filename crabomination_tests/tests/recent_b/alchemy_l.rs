//! `decks::alchemy_l` — the last of Arena's own cards, H to S.

use crabomination::card::{ArtifactSubtype, CardId, CardType, CounterType, CreatureType, Keyword};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::effect::{Effect, PlayerRef, Selector, Value};
use crabomination::game::types::{Target, TurnStep};
use crabomination::game::{GameAction, GameState, drain_stack};
use crabomination::mana::Color;

use super::cmdr_kit::*;

fn held(g: &GameState, seat: usize) -> Vec<&'static str> {
    g.players[seat].hand.iter().map(|c| c.definition.name).collect()
}

fn act(g: &mut GameState, seat: usize, a: GameAction) -> bool {
    flood(g, seat);
    g.priority.player_with_priority = seat;
    let done = g.perform_action(a);
    drain_stack(g);
    done.inspect_err(|e| eprintln!("{e:?}")).is_ok()
}

fn spell(id: CardId, target: Option<Target>) -> GameAction {
    GameAction::CastSpell { card_id: id, target, additional_targets: vec![], mode: None, x_value: None }
}

fn anywhere(g: &GameState, id: CardId) -> &crabomination::card::CardInstance {
    g.find_card_anywhere(id).unwrap()
}

/// Attached, one copy, and the copy makes none.
#[test]
fn inchblade_companion_splits() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let blade = ready(&mut g, 0, catalog::inchblade_companion());
    assert!(act(&mut g, 0, GameAction::Reconfigure { equipment: blade, target: Some(bear) }));
    assert_eq!(pt(&g, bear), (3, 3));
    let twin = tokens(&g, 0);
    assert_eq!(twin.len(), 1);
    assert!(act(&mut g, 0, GameAction::Reconfigure { equipment: twin[0], target: Some(bear) }));
    assert_eq!((pt(&g, bear), tokens(&g, 0).len()), ((4, 4), 1));
}

/// Three chapters: mana, a Sentinel, a Jace.
#[test]
fn jaces_saga_tells_itself() {
    let mut g = pod(2);
    let saga = hand(&mut g, 0, catalog::jaces_saga());
    assert!(act(&mut g, 0, GameAction::PlayLand(saga)));
    assert!(activate(&mut g, saga, 0, &[]));
    until(&mut g, 1, TurnStep::PreCombatMain);
    until(&mut g, 0, TurnStep::PreCombatMain);
    assert!(activate(&mut g, saga, 1, &[]));
    assert_eq!(named(&g, "Jace's Sentinel"), 1);
    until(&mut g, 1, TurnStep::PreCombatMain);
    until(&mut g, 0, TurnStep::PreCombatMain);
    assert_eq!((named(&g, "Jace"), on_board(&g, saga)), (1, false));
}

/// Intensity 1, then 2.
#[test]
fn jarsyl_replays_the_graveyard() {
    let mut g = pod(2);
    let jarsyl = ready(&mut g, 0, catalog::jarsyl_dark_age_scion());
    let ring = bury(&mut g, 0, catalog::sol_ring());
    let bear = bury(&mut g, 0, catalog::grizzly_bears());
    for _ in 0..2 {
        script(&mut g, [yes(), yes()]);
        begin(&mut g, 0, TurnStep::BeginCombat);
    }
    assert!(on_board(&g, ring) && on_board(&g, bear));
    assert_eq!(anywhere(&g, jarsyl).definition.intensity, 3);
}

/// Something bigger dies, and the mourner comes back.
#[test]
fn kami_of_mourning_answers_greater_deaths() {
    let mut g = pod(2);
    let kami = enters(&mut g, 0, catalog::kami_of_mourning());
    destroy(&mut g, kami);
    let (small, big) = (ready(&mut g, 0, catalog::llanowar_elves()), ready(&mut g, 0, catalog::serra_angel()));
    destroy(&mut g, small);
    assert!(in_graveyard(&g, 0, kami));
    destroy(&mut g, big);
    assert!(tapped(&g, kami));
}

/// Equip {1}, whatever the card printed.
#[test]
fn kembas_outfitter_lightens_gear() {
    let mut g = pod(2);
    let gear = ready(&mut g, 0, catalog::loxodon_warhammer());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let cat = hand(&mut g, 0, catalog::kembas_outfitter());
    script(&mut g, [DecisionAnswer::Mode(1)]);
    assert!(cast_x(&mut g, cat, &[], None, None));
    g.players[0].mana_pool.empty();
    g.players[0].mana_pool.add_colorless(1);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::Equip { equipment: gear, target: bear }).expect("equip {1}");
    drain_stack(&mut g);
    assert_eq!(pt(&g, bear), (5, 2));
}

/// Namesakes in play and in the graveyard; a lent double team.
#[test]
fn liara_drills_the_namesakes() {
    let mut g = pod(2);
    let liara = ready(&mut g, 0, catalog::liara_of_the_flaming_fist());
    let (bear, elf) = (ready(&mut g, 0, catalog::grizzly_bears()), ready(&mut g, 0, catalog::llanowar_elves()));
    bury(&mut g, 0, catalog::grizzly_bears());
    assert!(activate(&mut g, liara, 0, &[perm(bear)]));
    begin(&mut g, 0, TurnStep::BeginCombat);
    assert_eq!((pt(&g, bear), pt(&g, elf)), ((3, 3), (1, 1)));
    assert!(attack(&mut g, bear, 1));
    assert_eq!(held(&g, 0), ["Grizzly Bears"]);
    assert!(!activate(&mut g, liara, 0, &[perm(elf)]), "only once");
}

/// A Lorwyn spell, free this turn.
#[test]
fn limitless_rekindling_finds_a_spell() {
    let mut g = pod(2);
    cast(&mut g, catalog::limitless_rekindling(), &[]);
    let found = g.exile.iter().filter(|c| c.may_play_until.is_some()).count();
    assert_eq!(found, 1);
}

/// The land is the creature this turn, and still a land.
#[test]
fn loose_in_the_park_wakes_the_land() {
    let mut g = pod(2);
    let forest = ready(&mut g, 0, catalog::forest());
    let aura = hand(&mut g, 0, catalog::loose_in_the_park());
    script(&mut g, [DecisionAnswer::Amount(0)]);
    assert!(cast_x(&mut g, aura, &[perm(forest)], None, None));
    assert_eq!(cards(&g, 0), 1);
    assert!(activate(&mut g, aura, 0, &[]));
    let land = g.computed_permanent(forest).unwrap();
    assert!(land.card_types().contains(&CardType::Land) && land.card_types().contains(&CardType::Creature));
    assert!(has(&g, forest, Keyword::Haste));
}

/// Five red pips.
#[test]
fn managorger_phoenix_eats_red() {
    let mut g = pod(2);
    let bird = bury(&mut g, 0, catalog::managorger_phoenix());
    for _ in 0..2 {
        cast(&mut g, catalog::ball_lightning(), &[]);
    }
    assert!(on_board(&g, bird));
    assert_eq!(pt(&g, bird), (3, 3));
}

/// Stationing leaves a mark; the exhaust launches a pilot.
#[test]
fn spacecraft_reward_their_crews() {
    let mut g = pod(2);
    let ship = ready(&mut g, 0, catalog::monoist_gravliner());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    assert!(activate(&mut g, ship, 0, &[]));
    assert_eq!(count(&g, ship, CounterType::Charge), 2);
    assert!(has(&g, bear, Keyword::Deathtouch) && has(&g, bear, Keyword::Lifelink));
    let carrier = ready(&mut g, 0, catalog::squadron_carrier());
    assert!(activate(&mut g, carrier, 1, &[]));
    assert_eq!(named(&g, "Starfighter Pilot"), 1);
    assert!(!activate(&mut g, carrier, 1, &[]), "exhausted");
    g.battlefield_find_mut(carrier).unwrap().add_counters(CounterType::Charge, 10);
    assert!(pt(&g, carrier) == (4, 4) && has(&g, bear, Keyword::Flying));
}

/// What it bins leaves a Zombie when it leaves.
#[test]
fn oglor_stitches() {
    let mut g = pod(2);
    let bear = on_top(&mut g, 0, catalog::grizzly_bears());
    ready(&mut g, 0, catalog::oglor_devoted_assistant());
    script(&mut g, [DecisionAnswer::Cards(vec![bear])]);
    upkeep(&mut g, 0);
    assert!(in_graveyard(&g, 0, bear));
    resolve(&mut g, &Effect::Exile { what: Selector::This }, bear, 0);
    let zombie = tokens(&g, 0)[0];
    assert!(tapped(&g, zombie) && pt(&g, zombie) == (2, 2));
}

/// The secret number springs the box.
#[test]
fn ominous_lockbox_springs() {
    let mut g = pod(2);
    let safe = hand(&mut g, 0, catalog::ominous_lockbox());
    script(&mut g, [DecisionAnswer::Amount(3)]);
    assert!(cast_x(&mut g, safe, &[], None, None));
    let number = g.battlefield_find(safe).unwrap().chosen_number;
    assert_eq!(number, Some(3));
    let (ring, giant) = (hand(&mut g, 1, catalog::sol_ring()), hand(&mut g, 1, catalog::divination()));
    g.active_player_idx = 1;
    assert!(act(&mut g, 1, spell(ring, None)) && on_board(&g, safe));
    assert!(act(&mut g, 1, spell(giant, None)));
    assert!(!on_board(&g, safe));
    assert_eq!((cards(&g, 0), cards(&g, 1)), (2, 2));
}

/// The torch is passed once.
#[test]
fn pass_the_torch_is_relayed() {
    let mut g = pod(2);
    let bear = hand(&mut g, 0, catalog::grizzly_bears());
    let first = cast(&mut g, catalog::pass_the_torch(), &[Target::Player(1)]);
    assert!(cast_x(&mut g, bear, &[], None, None));
    g.clear_sickness(bear);
    let before = life(&g, 1);
    script(&mut g, [yes()]);
    assert!(attack(&mut g, bear, 1));
    combat(&mut g);
    assert_eq!(before - life(&g, 1), 4);
    assert!(in_graveyard(&g, 0, first));
    assert!(anywhere(&g, bear).definition.triggered_abilities.is_empty());
}

/// Overpaid, it comes back dearer.
#[test]
fn plunderers_prize_returns() {
    for (x, back) in [(1, false), (3, true)] {
        let mut g = pod(2);
        let ring = on_top(&mut g, 0, catalog::sol_ring());
        let prize = hand(&mut g, 0, catalog::plunderers_prize());
        assert!(cast_x(&mut g, prize, &[], Some(x), None));
        assert!(on_board(&g, ring));
        assert_eq!(in_hand(&g, 0, prize), back);
        assert_eq!(anywhere(&g, prize).definition.static_abilities.len(), usize::from(back));
    }
}

/// The chosen one dies, another Sludge.
#[test]
fn predatory_sludge_stalks() {
    let mut g = pod(2);
    let (angel, bear) = (ready(&mut g, 1, catalog::serra_angel()), ready(&mut g, 1, catalog::grizzly_bears()));
    let ooze = hand(&mut g, 0, catalog::predatory_sludge());
    script(&mut g, [DecisionAnswer::Target(perm(angel))]);
    assert!(cast_x(&mut g, ooze, &[], None, None));
    destroy(&mut g, bear);
    assert_eq!(cards(&g, 0), 0);
    destroy(&mut g, angel);
    assert_eq!(held(&g, 0), ["Predatory Sludge"]);
}

/// Keywords off the top seven, for good.
#[test]
fn priest_of_possibility_learns() {
    let mut g = pod(2);
    on_top(&mut g, 0, catalog::serra_angel());
    let priest = enters(&mut g, 0, catalog::priest_of_possibility());
    let keywords = &anywhere(&g, priest).definition.keywords;
    assert_eq!(keywords.len(), 2);
    assert!(keywords.contains(&Keyword::Flying) && keywords.contains(&Keyword::Vigilance));
}

/// Crewed, it is what it hides; its cousin hands out fumes.
#[test]
fn vehicles_change_and_reward() {
    let mut g = pod(2);
    let engine = hand(&mut g, 0, catalog::protean_war_engine());
    assert!(cast_x(&mut g, engine, &[], None, None));
    let hidden = g.exile[0].definition.name;
    let giant = ready(&mut g, 0, catalog::hill_giant());
    assert!(act(&mut g, 0, GameAction::Crew { vehicle: engine, crew_creatures: vec![giant] }));
    assert_eq!(anywhere(&g, engine).definition.name, hidden);
    let cp = g.computed_permanent(engine).unwrap();
    assert!(cp.card_types().contains(&CardType::Artifact));
    assert!(cp.subtypes().artifact_subtypes.contains(&ArtifactSubtype::Vehicle));

    let mut g = pod(2);
    let car = ready(&mut g, 0, catalog::smogbelcher_chariot());
    let giant = ready(&mut g, 0, catalog::hill_giant());
    assert!(act(&mut g, 0, GameAction::Crew { vehicle: car, crew_creatures: vec![giant] }));
    script(&mut g, [DecisionAnswer::Amount(2)]);
    assert!(attack(&mut g, car, 1));
    assert!(anywhere(&g, giant).definition.keywords == [Keyword::Lifelink]);
}

/// A cast creature is rebuilt as a Robot, once.
#[test]
fn prototype_x_8_rebuilds() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::prototype_x_8());
    let bear = cast(&mut g, catalog::grizzly_bears(), &[]);
    assert!(in_graveyard(&g, 0, bear));
    let robot = g.battlefield.iter().find(|c| c.definition.name == "Grizzly Bears").unwrap();
    assert!(!robot.is_token && robot.definition.card_types.contains(&CardType::Artifact));
    assert!(robot.definition.subtypes.creature_types.contains(&CreatureType::Robot));
}

/// The opponent drafts, and may cast it.
#[test]
fn razor_demon_offers_a_bargain() {
    let mut g = pod(2);
    let demon = cast(&mut g, catalog::razor_demon(), &[Target::Player(1)]);
    assert!(on_board(&g, demon));
    let p = &g.players[1];
    let everywhere = p.hand.iter().chain(&p.graveyard).chain(p.library.iter()).chain(g.battlefield.iter()).chain(g.exile.iter());
    let gifts = ["Demonic Bargain", "Demonic Pact", "Ever After"];
    assert_eq!(everywhere.filter(|c| c.owner == 1 && gifts.contains(&c.definition.name)).count(), 1);
}

/// A creature of yours takes the caught one's shape.
#[test]
fn reflection_net_reflects() {
    let mut g = pod(2);
    let angel = ready(&mut g, 1, catalog::serra_angel());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let net = hand(&mut g, 0, catalog::reflection_net());
    script(&mut g, [DecisionAnswer::Target(perm(angel))]);
    assert!(cast_x(&mut g, net, &[], None, None));
    assert!(exiled(&g, angel) && activate(&mut g, net, 0, &[perm(bear)]));
    assert_eq!(pt(&g, bear), (4, 4));
    destroy(&mut g, net);
    assert!(on_board(&g, angel) && pt(&g, bear) == (4, 4));
}

/// A Food you can play from the graveyard.
#[test]
fn resourceful_collector_cooks() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::resourceful_collector());
    let bear = bury(&mut g, 0, catalog::grizzly_bears());
    end_step(&mut g, 0);
    let card = anywhere(&g, bear);
    assert!(card.definition.subtypes.artifact_subtypes.contains(&ArtifactSubtype::Food));
    assert!(card.may_play_until.is_some());
    g.step = TurnStep::PreCombatMain;
    let play = GameAction::CastFromZoneWithoutPaying {
        card_id: bear, target: None, additional_targets: vec![], mode: None, x_value: None,
    };
    assert!(act(&mut g, 0, play) && on_board(&g, bear));
}

/// A 2/2 at top speed, on your own combat.
#[test]
fn rising_chicane_revs() {
    let mut g = pod(2);
    let land = enters(&mut g, 0, catalog::rising_chicane());
    assert!(tapped(&g, land));
    g.players[0].speed = 4;
    begin(&mut g, 0, TurnStep::BeginCombat);
    assert_eq!(pt(&g, land), (2, 2));
}

/// Cards played from exile come again.
#[test]
fn scalesoul_gnome_doubles_exile() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::scalesoul_gnome());
    for def in [catalog::sol_ring(), catalog::forest()] {
        let (name, land) = (def.name, def.is_land());
        let id = g.add_card_to_exile(0, def);
        let grant = Effect::GrantMayPlay {
            what: Selector::This,
            duration: crabomination::card::MayPlayDuration::EndOfThisTurn,
            to_owner: false,
            exile_after: false,
            pay_own_cost: false,
            any_color: false,
        };
        resolve(&mut g, &grant, id, 0);
        let play = if land {
            GameAction::PlayLand(id)
        } else {
            GameAction::CastFromZoneWithoutPaying {
                card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
            }
        };
        assert!(act(&mut g, 0, play), "{name}, a land: {land}");
        assert!(held(&g, 0).contains(&name), "{name}");
    }
}

/// Two signatures, and a copy each upkeep.
#[test]
fn signature_spells_are_signed() {
    let mut g = pod(2);
    for _ in 0..2 {
        on_top(&mut g, 0, catalog::divination());
    }
    enters(&mut g, 0, catalog::signature_spells());
    assert_eq!(g.exile.len(), 2);
    let sheet = g.exile[0].id;
    script(&mut g, [DecisionAnswer::Cards(vec![sheet]), yes()]);
    upkeep(&mut g, 0);
    assert_eq!((cards(&g, 0), g.exile.len()), (2, 2));
}

/// A card only for the winner.
#[test]
fn skyshroud_ambush_rewards_the_winner() {
    for (mine, drawn) in [(catalog::serra_angel(), 1), (catalog::llanowar_elves(), 0)] {
        let mut g = pod(2);
        let (mine, bear) = (ready(&mut g, 0, mine), ready(&mut g, 1, catalog::grizzly_bears()));
        cast(&mut g, catalog::skyshroud_ambush(), &[perm(mine), perm(bear)]);
        assert_eq!(cards(&g, 0), drawn);
    }
}

/// One lead, ever.
#[test]
fn sleuth_instructor_follows_one_lead() {
    let mut g = pod(2);
    for _ in 0..2 {
        on_top(&mut g, 0, catalog::grizzly_bears());
    }
    let sleuth = hand(&mut g, 0, catalog::sleuth_instructor());
    assert!(act(&mut g, 0, GameAction::CastFaceDown { card_id: sleuth }));
    assert!(act(&mut g, 0, GameAction::TurnFaceUp { card_id: sleuth }));
    let hidden = g.battlefield.iter().find(|c| c.face_down).expect("a cloaked creature").id;
    assert!(act(&mut g, 0, GameAction::TurnFaceUp { card_id: hidden }));
    assert!(on_board(&g, hidden) && !g.battlefield.iter().any(|c| c.face_down));
}

/// Trophies ride out at top speed.
#[test]
fn smog_smasher_collects() {
    let mut g = pod(2);
    let mutant = ready(&mut g, 0, catalog::smog_smasher());
    ready(&mut g, 1, catalog::serra_angel());
    for id in g.battlefield.iter().filter(|c| c.controller == 1).map(|c| c.id).collect::<Vec<_>>() {
        g.battlefield_find_mut(id).unwrap().tapped = true;
    }
    assert!(attack(&mut g, mutant, 1));
    combat(&mut g);
    assert_eq!(g.exile.len(), 1);
    g.players[0].speed = 4;
    let trophy = g.exile[0].id;
    begin(&mut g, 0, TurnStep::BeginCombat);
    assert!(has(&g, trophy, Keyword::Haste));
    end_step(&mut g, 0);
    assert!(!on_board(&g, trophy));
}

/// The next spell's twin; unkicked, only until the end step.
#[test]
fn spellchain_scatter_echoes() {
    for kicked in [false, true] {
        let mut g = pod(2);
        let chain = hand(&mut g, 0, catalog::spellchain_scatter());
        let action = if kicked {
            GameAction::CastSpellKicked {
                card_id: chain, target: None, additional_targets: vec![], mode: None, x_value: None,
            }
        } else {
            spell(chain, None)
        };
        assert!(act(&mut g, 0, action));
        cast(&mut g, catalog::divination(), &[]);
        assert!(held(&g, 0).contains(&"Divination"));
        until(&mut g, 1, TurnStep::Upkeep);
        assert_eq!(held(&g, 0).contains(&"Divination"), kicked);
    }
}

/// Evidence brings another.
#[test]
fn spotlight_falcon_collects_evidence() {
    let mut g = pod(2);
    bury(&mut g, 0, catalog::colossal_dreadmaw());
    let falcon = hand(&mut g, 0, catalog::spotlight_falcon());
    script(&mut g, [yes()]);
    assert!(act(&mut g, 0, spell(falcon, None)));
    assert!(g.players[0].graveyard.is_empty());
    assert_eq!(held(&g, 0), ["Spotlight Falcon"]);
}

/// Life for steel, lightning for free.
#[test]
fn stormforged_armor_strikes() {
    let mut g = pod(2);
    let (armor, bear) = (ready(&mut g, 0, catalog::stormforged_armor()), ready(&mut g, 0, catalog::grizzly_bears()));
    let before = life(&g, 0);
    assert!(act(&mut g, 0, GameAction::Equip { equipment: armor, target: bear }));
    assert_eq!(before - life(&g, 0), 3);
    assert!(attack(&mut g, bear, 1));
    let ball = g.battlefield.iter().find(|c| c.definition.name == "Ball Lightning").unwrap().id;
    assert!(g.attacking().iter().any(|a| a.attacker == ball));
}

/// The curator hangs what you have.
#[test]
fn stormkeld_curator_hangs_auras() {
    let mut g = pod(2);
    let armor = bury(&mut g, 0, catalog::ethereal_armor());
    script(&mut g, [yes()]);
    let giant = enters(&mut g, 0, catalog::stormkeld_curator());
    assert_eq!(g.battlefield_find(armor).unwrap().attached_to, Some(giant));
    let card = hand(&mut g, 0, catalog::stormkeld_curator());
    let side = GameAction::CastAdventure {
        card_id: card, target: None, additional_targets: vec![], mode: None, x_value: Some(2),
    };
    assert!(act(&mut g, 0, side));
    assert_eq!(cards(&g, 0), 2);
}

/// Three of a name for 3 life.
#[test]
fn stroke_of_luck_takes_a_set() {
    let mut g = pod(2);
    on_top(&mut g, 0, catalog::sol_ring());
    let bears: Vec<_> = (0..3).map(|_| on_top(&mut g, 0, catalog::grizzly_bears())).collect();
    let before = life(&g, 0);
    script(&mut g, [DecisionAnswer::Cards(vec![bears[0]])]);
    cast(&mut g, catalog::stroke_of_luck(), &[]);
    assert_eq!((cards(&g, 0), before - life(&g, 0)), (3, 3));
    assert_eq!(g.players[0].library.last().unwrap().definition.name, "Sol Ring");
}

/// Compleated, damage costs permanents.
#[test]
fn subversive_acolyte_chooses_a_side() {
    for (mode, size, keyword) in [(0, (3, 4), Keyword::Lifelink), (1, (5, 5), Keyword::Trample)] {
        let mut g = pod(2);
        let id = ready(&mut g, 0, catalog::subversive_acolyte());
        for _ in 0..3 {
            ready(&mut g, 0, catalog::island());
        }
        assert!(activate_x(&mut g, id, 0, &[], None, Some(mode)));
        assert!(pt(&g, id) == size && has(&g, id, keyword));
        assert!(!activate_x(&mut g, id, 0, &[], None, Some(mode)));
        let hit = Effect::DealDamage { to: Selector::This, amount: Value::Const(2) };
        resolve(&mut g, &hit, id, 1);
        assert_eq!(g.battlefield.iter().filter(|c| c.controller == 0).count(), if mode == 0 { 4 } else { 2 });
    }
}

/// Hits harder every time it comes back.
#[test]
fn sundering_sentinel_returns() {
    let mut g = pod(2);
    let start = life(&g, 1);
    let sentinel = enters(&mut g, 0, catalog::sundering_sentinel());
    assert_eq!((start - life(&g, 1), life(&g, 0) - start), (2, 2));
    until(&mut g, 1, TurnStep::Upkeep);
    assert!(exiled(&g, sentinel));
    until(&mut g, 0, TurnStep::PreCombatMain);
    assert!(has(&g, sentinel, Keyword::Haste));
    assert_eq!(start - life(&g, 1), 5);
}

/// Two of them are a pair; three are not.
#[test]
fn the_syrs_ride_in_pairs() {
    let mut g = pod(2);
    let pair = [0, 1].map(|_| ready(&mut g, 0, catalog::syr_joshua_and_syr_saxon()));
    g.check_state_based_actions();
    assert!(pair.iter().all(|&id| on_board(&g, id)));
    assert!(attack_all(&mut g, &pair.map(|id| (id, 1))));
    assert_eq!(pair.map(|id| pt(&g, id)), [(3, 3), (3, 3)]);
    ready(&mut g, 0, catalog::syr_joshua_and_syr_saxon());
    g.check_state_based_actions();
    assert_eq!(named(&g, "Syr Joshua and Syr Saxon"), 1);
}

/// "It perpetually gains this ability": it spreads, and spreads again.
#[test]
fn abilities_pass_themselves_on() {
    let mut g = pod(2);
    let (rat, wall) = (ready(&mut g, 0, catalog::snarlfang_vermin()), ready(&mut g, 1, catalog::colossal_dreadmaw()));
    assert!(attack(&mut g, rat, 1) && block(&mut g, &[(wall, rat)]));
    combat(&mut g);
    let bitten = &anywhere(&g, wall).definition;
    assert_eq!(bitten.triggered_abilities.len(), 1);
    assert_eq!(bitten.triggered_abilities[0], catalog::snarlfang_vermin().triggered_abilities[0]);
    let before = life(&g, 1);
    destroy(&mut g, wall);
    assert_eq!(before - life(&g, 1), 1, "a suspected creature died with the rat in the graveyard");

    let mut g = pod(2);
    let artisan = bury(&mut g, 0, catalog::sibsigs_artisan());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    assert!(activate(&mut g, artisan, 0, &[perm(bear)]));
    assert_eq!(pt(&g, bear), (5, 5));
    assert_eq!(anywhere(&g, bear).definition.activated_abilities, catalog::sibsigs_artisan().activated_abilities);
}

/// Explored: a Merfolk instead of a card.
#[test]
fn heralds_reveille_hears_explorers() {
    let mut g = pod(2);
    let fish = g.add_card_to_library(0, catalog::merfolk_of_the_pearl_trident());
    cast(&mut g, catalog::heralds_reveille(), &[]);
    assert!(!in_hand(&g, 0, fish));
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    resolve(&mut g, &Effect::Explore { who: Selector::This }, bear, 0);
    cast(&mut g, catalog::heralds_reveille(), &[]);
    assert!(in_hand(&g, 0, fish));
}

/// The boon is theirs, and it bites once.
#[test]
fn loch_larent_drags_one_under() {
    let mut g = pod(2);
    let lake = ready(&mut g, 0, catalog::loch_larent());
    assert!(activate(&mut g, lake, 1, &[Target::Player(1)]));
    g.active_player_idx = 1;
    let bears = [0, 1].map(|_| hand(&mut g, 1, catalog::grizzly_bears()));
    assert!(bears.iter().all(|&b| act(&mut g, 1, spell(b, None))));
    assert_eq!(bears.map(|b| (tapped(&g, b), count(&g, b, CounterType::Stun))), [(true, 1), (false, 0)]);
}

/// It digs while the boon waits for three deaths.
#[test]
fn underbridge_warlock_waits() {
    let mut g = pod(2);
    enters(&mut g, 0, catalog::underbridge_warlock());
    let start = life(&g, 1);
    end_step(&mut g, 0);
    assert_eq!((cards(&g, 0), g.players[0].emblems.len(), start - life(&g, 1)), (1, 1, 0));
    for _ in 0..3 {
        let elf = ready(&mut g, 1, catalog::llanowar_elves());
        destroy(&mut g, elf);
    }
    end_step(&mut g, 0);
    assert_eq!((g.players[0].emblems.len(), start - life(&g, 1)), (0, 5));
}

/// A shield for the card in hand, or for itself.
#[test]
fn sparas_bodyguard_shares_shields() {
    let mut g = pod(2);
    let bear = hand(&mut g, 0, catalog::grizzly_bears());
    script(&mut g, [yes()]);
    let rhino = enters(&mut g, 0, catalog::sparas_bodyguard());
    assert_eq!(count(&g, rhino, CounterType::Shield), 0);
    assert!(cast_x(&mut g, bear, &[], None, None));
    assert_eq!(count(&g, bear, CounterType::Shield), 1);
    begin(&mut g, 1, TurnStep::BeginCombat);
    assert_eq!(pt(&g, rhino), (4, 4));
    let alone = enters(&mut g, 1, catalog::sparas_bodyguard());
    assert_eq!(count(&g, alone, CounterType::Shield), 1);
}

/// Proliferating feeds it, alive or dead.
#[test]
fn ichor_aberration_swells() {
    let mut g = pod(2);
    let (alive, dead) = (ready(&mut g, 0, catalog::ichor_aberration()), bury(&mut g, 0, catalog::ichor_aberration()));
    resolve(&mut g, &Effect::Proliferate, alive, 0);
    assert_eq!((pt(&g, alive), anywhere(&g, dead).definition.power), ((4, 4), 4));
    assert!(anywhere(&g, dead).may_play_until.is_some());
    assert!(!attack(&mut g, alive, 1));
    g.battlefield_find_mut(alive).unwrap().add_counters(CounterType::PlusOnePlusOne, 3);
    assert!(attack(&mut g, alive, 1));
}

/// Out on an adventure, back when something returns from exile.
#[test]
fn hex_fetches() {
    let mut g = pod(2);
    let dog = ready(&mut g, 0, catalog::hex_kellans_companion());
    let otter = hand(&mut g, 0, catalog::accident_prone_apprentice());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let side = GameAction::CastAdventure {
        card_id: otter, target: Some(perm(bear)), additional_targets: vec![], mode: None, x_value: None,
    };
    assert!(act(&mut g, 0, side));
    assert!(exiled(&g, dog));
    let back = GameAction::CastAdventureCreature {
        card_id: otter, target: None, additional_targets: vec![], mode: None, x_value: None,
    };
    assert!(act(&mut g, 0, back));
    assert_eq!(pt(&g, dog), (2, 2));
}

/// Base power changes hands for good.
#[test]
fn high_fae_prankster_swaps() {
    let mut g = pod(2);
    let (elf, maw) = (ready(&mut g, 0, catalog::llanowar_elves()), ready(&mut g, 1, catalog::colossal_dreadmaw()));
    let imp = ready(&mut g, 0, catalog::high_fae_prankster());
    let trade = Effect::ExchangeBasePowerPerpetually {
        a: Selector::ExactObjects(vec![elf]),
        b: Selector::ExactObjects(vec![maw]),
    };
    resolve(&mut g, &trade, imp, 0);
    assert_eq!((pt(&g, elf), pt(&g, maw)), ((6, 1), (1, 6)));
    let another = hand(&mut g, 0, catalog::high_fae_prankster());
    script(&mut g, [DecisionAnswer::Mode(1)]);
    assert!(cast_x(&mut g, another, &[], None, None));
    assert_eq!(pt(&g, another), (4, 1));
}

/// It remembers every attack.
#[test]
fn rampaging_ursaguana_keeps_growing() {
    let mut g = pod(2);
    let beast = ready(&mut g, 0, catalog::rampaging_ursaguana());
    assert!(attack(&mut g, beast, 1));
    assert_eq!(pt(&g, beast), (6, 6));
    until(&mut g, 1, TurnStep::PreCombatMain);
    until(&mut g, 0, TurnStep::PreCombatMain);
    assert!(attack(&mut g, beast, 1));
    assert_eq!(pt(&g, beast), (8, 8));
    let bounce = Effect::Move {
        what: Selector::This,
        to: crabomination::effect::ZoneDest::Hand(PlayerRef::OwnerOf(Selector::This.into())),
    };
    resolve(&mut g, &bounce, beast, 0);
    g.step = TurnStep::PostCombatMain;
    assert!(cast_x(&mut g, beast, &[], None, None));
    assert_eq!(pt(&g, beast), (4, 4), "a new object");
}

/// A color a turn.
#[test]
fn opulent_clomper_collects_colors() {
    let mut g = pod(2);
    let ouphe = ready(&mut g, 0, catalog::opulent_clomper());
    for size in 1..=5 {
        assert_eq!(pt(&g, ouphe), (size, size));
        upkeep(&mut g, 0);
    }
    assert_eq!(pt(&g, ouphe), (5, 5));
}

/// No card for a type the library has.
#[test]
fn menagerie_curator_wants_strangers() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::menagerie_curator());
    g.add_card_to_library(0, catalog::grizzly_bears());
    cast(&mut g, catalog::grizzly_bears(), &[]);
    assert_eq!(cards(&g, 0), 0);
    cast(&mut g, catalog::serra_angel(), &[]);
    assert_eq!(cards(&g, 0), 1);
}

/// Hexproof until it bites; then blue mana for blue creatures.
#[test]
fn oyaminartok_fishes() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::oyaminartok_polar_werebear());
    assert!(has(&g, bear, Keyword::Hexproof));
    assert!(attack(&mut g, bear, 1));
    combat(&mut g);
    assert!(!has(&g, bear, Keyword::Hexproof));
    assert_eq!(tokens(&g, 0).len(), 1);
    g.players[0].mana_pool.empty();
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.priority.player_with_priority = 0;
    let fish = GameAction::ActivateAbility {
        card_id: bear, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None,
    };
    g.perform_action(fish).unwrap();
    drain_stack(&mut g);
    assert_eq!(cards(&g, 0), 1);
    let ring = hand(&mut g, 0, catalog::sol_ring());
    g.priority.player_with_priority = 0;
    assert!(g.perform_action(spell(ring, None)).is_err(), "blue creature spells only");
    let fish = hand(&mut g, 0, catalog::merfolk_of_the_pearl_trident());
    g.perform_action(spell(fish, None)).unwrap();
}

/// Steel for blood.
#[test]
fn outfitted_jouster_loses_gear() {
    let mut g = pod(2);
    let knight = enters(&mut g, 0, catalog::outfitted_jouster());
    let gear = |g: &GameState| g.battlefield.iter().filter(|c| c.attached_to == Some(knight)).count();
    assert_eq!(gear(&g), 2);
    let hit = Effect::DealDamage { to: Selector::ExactObjects(vec![knight]), amount: Value::Const(9) };
    let source = ready(&mut g, 1, catalog::mountain());
    for left in [1, 0] {
        resolve(&mut g, &hit, source, 1);
        assert_eq!((on_board(&g, knight), gear(&g)), (true, left));
    }
    resolve(&mut g, &hit, source, 1);
    assert!(!on_board(&g, knight));
}

/// Hybrid costs double.
#[test]
fn providence_of_night_copies_hybrids() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::providence_of_night());
    cast(&mut g, catalog::boros_recruit(), &[]);
    cast(&mut g, catalog::grizzly_bears(), &[]);
    assert_eq!((named(&g, "Boros Recruit"), named(&g, "Grizzly Bears")), (2, 1));
}

/// An exhaust ability, twice.
#[test]
fn sala_repeats_exhausts() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::sala_deck_boss());
    let carrier = ready(&mut g, 0, catalog::squadron_carrier());
    assert!(activate(&mut g, carrier, 1, &[]));
    assert_eq!(named(&g, "Starfighter Pilot"), 2);
}

/// Two green pips, two more Oracles, one big turn.
#[test]
fn nyleas_oracle_overfills_the_library() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    g.players[0].starting_deck_size = 11;
    enters(&mut g, 0, catalog::nyleas_oracle());
    assert_eq!(g.players[0].library.len(), 13);
    assert_eq!(pt(&g, bear), (5, 5), "devotion: its own {{G}}{{G}} and the bear's");
}

/// Cheaper to turn up, and bigger.
#[test]
fn harrowing_swarm_hides_more() {
    let mut g = pod(2);
    let maw = on_top(&mut g, 0, catalog::colossal_dreadmaw());
    script(&mut g, [DecisionAnswer::Cards(vec![maw])]);
    cast(&mut g, catalog::harrowing_swarm(), &[]);
    let hidden = g.battlefield.iter().find(|c| c.face_down).unwrap().id;
    assert_eq!(hidden, maw);
    assert_eq!(g.turn_up_mana_cost(0, maw, 0).unwrap().cmc(), 4);
    assert!(act(&mut g, 0, GameAction::TurnFaceUp { card_id: maw }));
    assert_eq!(pt(&g, maw), (7, 7));
}
