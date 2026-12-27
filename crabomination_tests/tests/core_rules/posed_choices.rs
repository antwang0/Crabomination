//! CR 608.2d — a choice made as an effect resolves is the named player's: a
//! prompting seat makes it, not the engine's default (`game/effects/choices.rs`).

use crabomination::card::{CardDefinition, CardId, CardType, CounterType, CreatureType, Keyword, SelectionRequirement as R};
use crabomination::catalog;
use crabomination::decision::{Decision, DecisionAnswer};
use crabomination::effect::{CounteredSpellZone, Effect, ManaPayload, PlayerRef, Selector, Value};
use crabomination::game::types::{GameAction, Target, TurnStep};
use crabomination::game::*;
use crabomination::mana::Color;

/// Three seats, all at a UI; seat 0 is about to act.
fn table() -> GameState {
    let mut g = multi_player_game(3);
    g.seat_commanders(0, vec![catalog::sigarda_host_of_herons()]);
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    for p in &mut g.players {
        p.wants_ui = true;
    }
    g
}

/// Seat 0 casts a free sorcery reading `effect`, up to its first question.
fn resolve(g: &mut GameState, effect: Effect) {
    let def = CardDefinition { name: "Test Rite", card_types: vec![CardType::Sorcery], effect, ..Default::default() };
    let card_id = g.add_card_to_hand(0, def);
    let cast = GameAction::CastSpell { card_id, target: None, additional_targets: vec![], mode: None, x_value: None };
    g.perform_action(cast).expect("the rite");
    to_question(g);
}

/// Pass until the stack is empty or somebody is asked.
fn to_question(g: &mut GameState) {
    while !g.stack.is_empty() && g.pending_decision.is_none() {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
}

/// The seat asked, answering `a`.
fn answer(g: &mut GameState, a: DecisionAnswer) -> usize {
    let seat = g.pending_decision.as_ref().expect("a question").acting_player();
    g.submit_decision(a.clone()).unwrap_or_else(|e| panic!("{a:?}: {e:?}"));
    seat
}

fn pick(id: CardId) -> DecisionAnswer {
    DecisionAnswer::Cards(vec![id])
}

/// `defs` on top of seat 0's library, first on top.
fn stack_library(g: &mut GameState, defs: Vec<CardDefinition>) -> Vec<CardId> {
    let ids: Vec<CardId> = defs.into_iter().map(|d| g.add_card_to_hand(0, d)).collect();
    for id in ids.iter().rev() {
        let card = g.players[0].remove_from_hand(*id).unwrap();
        g.players[0].library.insert(0, card);
    }
    ids
}

fn in_graveyard(g: &GameState, seat: usize, id: CardId) -> bool {
    g.players[seat].graveyard.iter().any(|c| c.id == id)
}

/// CR 701.62a — manifest dread: the player picks which of the two to manifest.
#[test]
fn cr_701_62a_the_manifester_picks_the_card() {
    let mut g = table();
    let top = stack_library(&mut g, vec![catalog::island(), catalog::serra_angel()]);
    resolve(&mut g, Effect::ManifestDread { who: PlayerRef::You });
    assert_eq!(answer(&mut g, pick(top[1])), 0);
    drain_stack(&mut g);
    assert!(g.battlefield_find(top[1]).is_some_and(|c| c.face_down));
    assert!(in_graveyard(&g, 0, top[0]));
}

/// "Mill four cards. You may put a creature card from among them into your
/// hand": milled once, then their pick — or none, and what follows still runs.
#[test]
fn a_milled_card_is_the_players_pick() {
    for take in [true, false] {
        let mut g = table();
        let top = stack_library(&mut g, vec![catalog::serra_angel(), catalog::grizzly_bears(), catalog::island(), catalog::island()]);
        g.add_card_to_library(0, catalog::island());
        let salvage = Effect::MillThenToHand { amount: Value::Const(4), filter: R::Creature, otherwise: None, optional: true };
        let gain = Effect::GainLife { who: Selector::You, amount: Value::ONE };
        resolve(&mut g, Effect::seq(vec![salvage, gain]));
        answer(&mut g, if take { pick(top[1]) } else { DecisionAnswer::Cards(vec![]) });
        drain_stack(&mut g);
        assert_eq!(g.players[0].hand.iter().any(|c| c.id == top[1]), take);
        assert!(in_graveyard(&g, 0, top[0]));
        assert_eq!((g.players[0].library.len(), g.players[0].life), (1, 21));
    }
}

/// The "up to N" form, and its "if you don't" half.
#[test]
fn milled_cards_up_to_n_and_the_otherwise() {
    for n in [2, 0] {
        let mut g = table();
        let top = stack_library(&mut g, vec![catalog::serra_angel(), catalog::grizzly_bears(), catalog::llanowar_elves()]);
        let effect = Effect::MillThenToHandN {
            amount: Value::Const(3),
            filter: R::Creature,
            take: Value::Const(2),
            otherwise: Some(Box::new(Effect::GainLife { who: Selector::You, amount: Value::Const(3) })), mandatory: false
        };
        resolve(&mut g, effect);
        answer(&mut g, DecisionAnswer::Cards(top[1..1 + n].to_vec()));
        drain_stack(&mut g);
        assert_eq!((g.players[0].hand.len(), g.players[0].life), (n, if n == 0 { 23 } else { 20 }));
    }
}

/// CR 701.63a — endure: its controller picks the token or the counters.
#[test]
fn cr_701_63a_endure_asks() {
    for token in [true, false] {
        let mut g = table();
        let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
        resolve(&mut g, Effect::Endure { target: Selector::ExactObjects(vec![bear]), n: Value::Const(2) });
        answer(&mut g, DecisionAnswer::Bool(token));
        drain_stack(&mut g);
        let counters = g.battlefield_find(bear).unwrap().counter_count(CounterType::PlusOnePlusOne);
        assert_eq!((g.battlefield.iter().filter(|c| c.is_token).count(), counters), if token { (1, 0) } else { (0, 2) });
    }
}

/// CR 702.99a — cipher: the caster picks the creature, or none.
#[test]
fn cr_702_99a_cipher_encodes_the_chosen_creature() {
    let mut g = table();
    g.add_card_to_battlefield(0, catalog::serra_angel());
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let gain = Effect::GainLife { who: Selector::You, amount: Value::ONE };
    resolve(&mut g, Effect::seq(vec![gain, Effect::Cipher]));
    answer(&mut g, pick(bear));
    drain_stack(&mut g);
    let rite = g.exile.iter().find(|c| c.definition.name == "Test Rite").expect("exiled");
    assert_eq!((rite.encoded_on, g.players[0].life), (Some(bear), 21));
}

/// CR 701.6a — "its owner puts it on their choice of the top or bottom": the
/// countered spell's owner, not the counter's controller.
#[test]
fn a_countered_spells_owner_picks_top_or_bottom() {
    for top in [true, false] {
        let mut g = table();
        g.add_card_to_library(0, catalog::island());
        let mut bolt = catalog::lightning_bolt();
        bolt.cost = Default::default();
        let bolt = g.add_card_to_hand(0, bolt);
        let to = |card_id, t| GameAction::CastSpell { card_id, target: Some(t), additional_targets: vec![], mode: None, x_value: None };
        g.perform_action(to(bolt, Target::Player(1))).expect("bolt");
        let counter = CardDefinition {
            name: "Test Counter",
            card_types: vec![CardType::Instant],
            effect: Effect::CounterSpellToZone {
                what: crabomination::effect::shortcut::target_filtered(R::IsSpellOnStack),
                zone: CounteredSpellZone::OwnerLibraryTopOrBottom,
            },
            ..Default::default()
        };
        let counter = g.add_card_to_hand(1, counter);
        g.priority.player_with_priority = 1;
        g.perform_action(to(counter, Target::Permanent(bolt))).expect("counter");
        while g.pending_decision.is_none() {
            g.perform_action(GameAction::PassPriority).unwrap();
        }
        assert_eq!(answer(&mut g, DecisionAnswer::Bool(top)), 0);
        drain_stack(&mut g);
        let lib = &g.players[0].library;
        assert_eq!(if top { lib.first() } else { lib.last() }.map(|c| c.id), Some(bolt));
        assert_eq!(g.players[1].life, 20);
    }
}

/// CR 101.4 / 608.2d — each opponent picks their own, and all are picked before
/// any is exiled.
#[test]
fn cr_101_4_each_opponent_picks_what_they_exile() {
    let mut g = table();
    let boards: Vec<[CardId; 2]> = (1..3)
        .map(|q| [g.add_card_to_battlefield(q, catalog::grizzly_bears()), g.add_card_to_battlefield(q, catalog::serra_angel())])
        .collect();
    resolve(&mut g, Effect::EachOpponentExilesOwnCreature);
    assert_eq!(answer(&mut g, pick(boards[0][1])), 1);
    assert!(g.exile.is_empty(), "not until everyone has chosen");
    assert_eq!(answer(&mut g, pick(boards[1][0])), 2);
    drain_stack(&mut g);
    let gone: Vec<CardId> = boards.iter().flatten().copied().filter(|&c| g.battlefield_find(c).is_none()).collect();
    assert_eq!(gone, vec![boards[0][1], boards[1][0]]);
}

/// The looked-at card and its price are the looker's call (Mohiam); each card of
/// a Moonlight Bargain is bought or binned on its own.
#[test]
fn looked_at_cards_are_bought_one_by_one() {
    let mut g = table();
    let top = stack_library(&mut g, vec![catalog::serra_angel(), catalog::island(), catalog::grizzly_bears()]);
    resolve(&mut g, Effect::LookTopEachPayLifeOrBin { count: Value::Const(3), life: 2 });
    for yes in [true, false, true] {
        assert!(matches!(g.pending_decision.as_ref().map(|p| &p.decision), Some(Decision::OptionalTrigger { .. })));
        answer(&mut g, DecisionAnswer::Bool(yes));
    }
    drain_stack(&mut g);
    assert_eq!((g.players[0].life, g.players[0].hand.len(), in_graveyard(&g, 0, top[1])), (16, 2, true));
}

/// A duel's bot seat keeps the engine's default its nets were trained on; a
/// player tapping their own mana is asked there too.
#[test]
fn a_duels_bot_keeps_the_default() {
    for human in [false, true] {
        let mut g = two_player_game();
        g.step = TurnStep::PreCombatMain;
        g.players[0].wants_ui = true;
        g.players[0].manual_mana = human;
        stack_library(&mut g, vec![catalog::island(), catalog::serra_angel()]);
        resolve(&mut g, Effect::ManifestDread { who: PlayerRef::You });
        assert_eq!(g.pending_decision.is_some(), human);
    }
}

/// CR 201.4 — "choose a card name" is a player's to answer, at a UI too.
#[test]
fn a_named_card_is_the_casters_to_name() {
    let mut g = table();
    let bear = g.add_card_to_graveyard(1, catalog::grizzly_bears());
    g.add_card_to_graveyard(1, catalog::serra_angel());
    let who = PlayerRef::Seat(1);
    let count = 4;
    resolve(&mut g, Effect::NameCardThenExileFromZones { who, count, filter: R::Any, per_hand_card: Box::new(Effect::Noop) });
    answer(&mut g, DecisionAnswer::NamedCard("Grizzly Bears".into()));
    drain_stack(&mut g);
    assert_eq!(g.exile.iter().map(|c| c.id).collect::<Vec<_>>(), vec![bear]);
}

/// [`table`] with seat 0 a person, tapping their own mana.
fn person() -> GameState {
    let mut g = table();
    g.players[0].manual_mana = true;
    g
}

fn activate(g: &mut GameState, card_id: CardId, ability_index: usize, target: Option<Target>) {
    let additional_targets = vec![];
    let action = GameAction::ActivateAbility { card_id, ability_index, target, additional_targets, x_value: None, mode: None };
    g.perform_action(action).expect("activate");
    while !g.stack.is_empty() && g.pending_decision.is_none() {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
}

fn palette(g: &GameState) -> Vec<Color> {
    match g.pending_decision.as_ref().map(|p| &p.decision) {
        Some(Decision::ChooseColor { legal, .. }) => legal.clone(),
        d => panic!("a colour: {d:?}"),
    }
}

/// "Protection from the color of your choice" is a person's choice; a bot keeps
/// the engine's, which reads the removal on the stack.
#[test]
fn the_color_of_your_choice_is_asked() {
    for human in [true, false] {
        let mut g = person();
        g.players[0].manual_mana = human;
        let mother = g.add_card_to_battlefield(0, catalog::mother_of_runes());
        g.clear_sickness(mother);
        let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
        activate(&mut g, mother, 0, Some(Target::Permanent(bear)));
        assert_eq!(g.pending_decision.is_some(), human);
        if human {
            assert_eq!(palette(&g).len(), 5);
            answer(&mut g, DecisionAnswer::Color(Color::Blue));
            assert!(g.computed_permanent(bear).unwrap().keywords().contains(&Keyword::Protection(Color::Blue)));
        }
    }
}

/// CR 106.7 — a person picks which of the colours an opponent's lands could
/// produce their Exotic Orchard makes; the tap makes one mana, not one an ask.
#[test]
fn cr_106_7_an_orchards_color_is_the_tappers() {
    let mut g = person();
    let orchard = g.add_card_to_battlefield(0, catalog::exotic_orchard());
    g.add_card_to_battlefield(1, catalog::island());
    g.add_card_to_battlefield(2, catalog::mountain());
    activate(&mut g, orchard, 0, None);
    assert_eq!(palette(&g), vec![Color::Blue, Color::Red]);
    answer(&mut g, DecisionAnswer::Color(Color::Red));
    let pool = &g.players[0].mana_pool;
    assert_eq!((pool.total(), pool.amount(Color::Red)), (1, 1));
    assert!(g.battlefield_find(orchard).unwrap().tapped && g.pending_decision.is_none());
}

/// "Add two mana in any combination of colors": a colour a pip.
#[test]
fn each_pip_of_any_colors_is_asked() {
    let mut g = person();
    let pool = ManaPayload::AnyColors(Value::Const(2));
    let gain = Effect::GainLife { who: Selector::You, amount: Value::ONE };
    resolve(&mut g, Effect::seq(vec![Effect::AddMana { who: PlayerRef::You, pool }, gain]));
    for c in [Color::Green, Color::White] {
        palette(&g);
        assert_eq!(g.players[0].mana_pool.total(), 0, "nothing until both are named");
        answer(&mut g, DecisionAnswer::Color(c));
    }
    let pool = &g.players[0].mana_pool;
    assert_eq!((pool.total(), pool.amount(Color::Green), pool.amount(Color::White)), (2, 1, 1));
    assert_eq!(g.players[0].life, 21);
}

/// CR 609.7a — the source a prevention shield watches is the player's to choose.
#[test]
fn cr_609_7a_the_damage_source_is_chosen() {
    let mut g = person();
    let reds = [catalog::hill_giant(), catalog::goblin_guide()].map(|d| g.add_card_to_battlefield(1, d));
    let filter = R::HasColor(Color::Red);
    resolve(&mut g, Effect::PreventAllDamageFromChosenSourceThisTurn { filter, gain_life_from_colors: vec![] });
    answer(&mut g, pick(reds[1]));
    assert_eq!(g.damage_prevented_sources_debug().iter().map(|s| s.source).collect::<Vec<_>>(), vec![reds[1]]);
}

/// CR 614.12a — "as this enters, choose a color".
#[test]
fn cr_614_12a_a_color_chosen_as_it_enters() {
    let mut g = person();
    let mut banner = catalog::heraldic_banner();
    banner.cost = Default::default();
    let id = g.add_card_to_hand(0, banner);
    let cast = GameAction::CastSpell { card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None };
    g.perform_action(cast).expect("banner");
    to_question(&mut g);
    palette(&g);
    answer(&mut g, DecisionAnswer::Color(Color::Black));
    assert_eq!(g.battlefield_find(id).unwrap().chosen_color, Some(Color::Black));
}

/// A read-ahead Saga's starting chapter (CR 702.155a) is asked before it enters,
/// a creature type too; a spell with nothing to ask resolves at once.
#[test]
fn cr_614_12a_as_enters_questions_come_before_the_entry() {
    let cast_free = |g: &mut GameState, mut def: CardDefinition| {
        def.cost = Default::default();
        let id = g.add_card_to_hand(0, def);
        let cast = GameAction::CastSpell { card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None };
        g.perform_action(cast).expect("cast");
        while !g.stack.is_empty() && g.pending_decision.is_none() {
            g.perform_action(GameAction::PassPriority).unwrap();
        }
        id
    };
    let mut g = person();
    let mimic = cast_free(&mut g, catalog::metallic_mimic());
    assert!(matches!(g.pending_decision.as_ref().map(|p| &p.decision), Some(Decision::ChooseCreatureType { .. })));
    assert!(g.battlefield_find(mimic).is_none(), "still a spell");
    answer(&mut g, DecisionAnswer::CreatureType(CreatureType::Elf));
    assert_eq!(g.battlefield_find(mimic).unwrap().chosen_creature_type, Some(CreatureType::Elf));

    let mut saga = catalog::the_elder_dragon_war();
    saga.read_ahead = true;
    let saga = cast_free(&mut g, saga);
    assert!(matches!(g.pending_decision.as_ref().map(|p| &p.decision), Some(Decision::ChooseAmount { max: 3, .. })));
    answer(&mut g, DecisionAnswer::Amount(2));
    assert_eq!(g.battlefield_find(saga).unwrap().counter_count(CounterType::Lore), 2);
    g.pending_decision = None;

    let mut g = person();
    let bear = cast_free(&mut g, catalog::grizzly_bears());
    assert!(g.battlefield_find(bear).is_some() && g.pending_decision.is_none());
}

/// [`person`] with Etali's effect about to exile a bolt and a counterable bear.
fn etali() -> (GameState, Vec<CardId>) {
    let mut g = person();
    let ids = stack_library(&mut g, vec![catalog::lightning_bolt(), catalog::grizzly_bears()]);
    resolve(
        &mut g,
        Effect::Seq(vec![
            Effect::ExileTopOfLibrary { who: Selector::You, amount: Value::Const(2), link_to_source: false, face_down: false },
            Effect::CastExiledFree { what: Selector::ExiledThisResolution { filter: R::Any } },
        ]),
    );
    (g, ids)
}

/// CR 608.2d / 601.2c — cards exiled and cast in one breath (Etali, Primal
/// Storm): the person takes or leaves each and aims it, and nothing has moved
/// while they are asked.
#[test]
fn cr_608_2d_a_cast_from_the_cards_just_exiled_is_the_players() {
    let (mut g, ids) = etali();
    let library = g.players[0].library.len();
    assert!(g.exile.is_empty(), "the resolution has not started");
    assert!(g.submit_decision(DecisionAnswer::Amount(1)).is_err(), "not an answer to a pick");
    assert!(g.pending_decision.is_some(), "so the question stands");
    assert_eq!(answer(&mut g, DecisionAnswer::Cards(vec![ids[0]])), 0);
    let Some(Decision::ChooseTarget { legal, .. }) = g.pending_decision.as_ref().map(|p| &p.decision) else {
        panic!("the bolt's target: {:?}", g.pending_decision)
    };
    assert!(legal.contains(&Target::Player(2)));
    answer(&mut g, DecisionAnswer::Target(Target::Player(2)));
    assert_eq!(g.players[0].library.len(), library, "still nothing exiled");
    answer(&mut g, DecisionAnswer::Cards(vec![]));
    drain_stack(&mut g);
    assert_eq!(g.exile.iter().map(|c| c.id).collect::<Vec<_>>(), vec![ids[1]], "the bear was declined");
    assert_eq!((g.players[1].life, g.players[2].life), (20, 17));
}

/// CR 800.4a — an opponent leaving mid-question drops the rehearsal, not the spell.
#[test]
fn cr_800_4a_a_rehearsed_question_survives_a_departure() {
    let (mut g, ids) = etali();
    answer(&mut g, DecisionAnswer::Cards(vec![ids[0]]));
    g.concede(2);
    to_question(&mut g);
    answer(&mut g, DecisionAnswer::Cards(vec![ids[0]]));
    answer(&mut g, DecisionAnswer::Target(Target::Player(1)));
    answer(&mut g, DecisionAnswer::Cards(vec![ids[1]]));
    drain_stack(&mut g);
    assert!(g.battlefield_find(ids[1]).is_some());
    assert_eq!(g.players[1].life, 17);
}

/// CR 707.10c — "you may choose new targets for the copy", with the copy not
/// yet made.
#[test]
fn cr_707_10c_a_copys_new_target_is_the_copiers() {
    let mut g = person();
    let free = |mut def: CardDefinition| {
        def.cost = Default::default();
        def
    };
    let bolt = g.add_card_to_hand(0, free(catalog::lightning_bolt()));
    let twincast = g.add_card_to_hand(0, free(catalog::twincast()));
    for (card_id, target) in [(bolt, Target::Player(1)), (twincast, Target::Permanent(bolt))] {
        let additional_targets = vec![];
        g.perform_action(GameAction::CastSpell { card_id, target: Some(target), additional_targets, mode: None, x_value: None })
            .expect("cast");
    }
    while g.pending_decision.is_none() {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    assert_eq!(g.stack.len(), 2, "no copy yet");
    assert_eq!(answer(&mut g, DecisionAnswer::Target(Target::Player(2))), 0);
    drain_stack(&mut g);
    assert_eq!((g.players[1].life, g.players[2].life), (17, 17));
}

/// A question met after the resolution has already parked once is asked too, of
/// each player it names (Thieves' Auction behind a scry).
#[test]
fn a_resumed_resolution_asks_the_rest() {
    let mut g = person();
    stack_library(&mut g, vec![catalog::island()]);
    let (mine, theirs) = (g.add_card_to_battlefield(0, catalog::grizzly_bears()), g.add_card_to_battlefield(1, catalog::serra_angel()));
    resolve(&mut g, Effect::Seq(vec![Effect::Scry { who: PlayerRef::You, amount: Value::Const(1) }, Effect::ThievesAuction]));
    let top = g.players[0].library[0].id;
    answer(&mut g, DecisionAnswer::ScryOrder { kept_top: vec![top], bottom: vec![] });
    assert!(g.battlefield_find(mine).is_some(), "asked before anything is exiled");
    assert_eq!(answer(&mut g, pick(theirs)), 0);
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(theirs).unwrap().controller, 0);
    assert_eq!(g.battlefield_find(mine).unwrap().controller, 1, "the next player had one card left to claim");
}

/// Two picks in one arm (Sleight of Mind), and CR 702.104a: the controller names
/// the tribute's opponent, once.
#[test]
fn an_arm_with_several_picks_asks_each_once() {
    let mut g = person();
    let knight = g.add_card_to_battlefield(1, catalog::white_knight());
    let what = Selector::EachPermanent(R::Creature);
    resolve(&mut g, Effect::ReplaceColorWord { what, duration: crabomination::effect::Duration::EndOfTurn });
    assert_eq!(palette(&g).len(), 4, "the one word it prints is no choice, nor its own replacement");
    answer(&mut g, DecisionAnswer::Color(Color::Green));
    assert!(g.pending_decision.is_none());
    assert!(g.computed_permanent(knight).unwrap().keywords().contains(&Keyword::Protection(Color::Green)));

    let mut g = person();
    let effect = Effect::Tribute { n: 2, otherwise: Box::new(Effect::Noop) };
    let tribute = crabomination::effect::ActivatedAbility { effect, ..Default::default() };
    let giant = CardDefinition { activated_abilities: vec![tribute], ..catalog::grizzly_bears() };
    let giant = g.add_card_to_battlefield(0, giant);
    activate(&mut g, giant, 0, None);
    assert_eq!(answer(&mut g, DecisionAnswer::Amount(1)), 0);
    let asked = answer(&mut g, DecisionAnswer::Bool(true));
    assert_ne!(asked, 0, "the named opponent pays or not");
    assert!(g.pending_decision.is_none(), "named once");
    assert_eq!(g.battlefield_find(giant).unwrap().counter_count(CounterType::PlusOnePlusOne), 2);
}

/// CR 608.2d — Kathril's counters go where a person says, one creature a
/// keyword; Aven Courier's counter is one they name.
#[test]
fn cr_608_2d_a_person_places_each_keyword_counter() {
    let mut g = person();
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let giant = g.add_card_to_battlefield(0, catalog::hill_giant());
    g.add_card_to_graveyard(0, catalog::serra_angel()); // flying, vigilance
    resolve(
        &mut g,
        Effect::KeywordCountersFromGraveyard { keywords: vec![Keyword::Flying, Keyword::Trample, Keyword::Vigilance] },
    );
    answer(&mut g, pick(bear));
    answer(&mut g, pick(giant));
    assert!(g.pending_decision.is_none(), "nothing there has trample");
    drain_stack(&mut g);
    assert!(g.permanent_has_keyword(bear, &Keyword::Flying) && !g.permanent_has_keyword(giant, &Keyword::Flying));
    assert!(g.permanent_has_keyword(giant, &Keyword::Vigilance) && !g.permanent_has_keyword(bear, &Keyword::Vigilance));
}

/// "Choose a kind of counter on a creature you control. Put a counter of that
/// kind on each other creature you control": the kind and where it is read off.
#[test]
fn cr_608_2d_a_person_names_the_kind_of_counter_spread() {
    let mut g = person();
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let giant = g.add_card_to_battlefield(0, catalog::hill_giant());
    g.battlefield_find_mut(bear).unwrap().add_counters(CounterType::PlusOnePlusOne, 1);
    g.battlefield_find_mut(giant).unwrap().add_counters(CounterType::Charge, 1);
    resolve(&mut g, Effect::SpreadCounterKindToOthers { shield_first: false });
    let Some(Decision::ChooseOption { options, .. }) = g.pending_decision.as_ref().map(|p| p.decision.clone()) else {
        panic!("the kind: {:?}", g.pending_decision)
    };
    let i = options.iter().position(|o| o.starts_with("charge")).expect("the giant's");
    answer(&mut g, DecisionAnswer::Amount(i as u32));
    drain_stack(&mut g);
    let on = |id, k| g.battlefield_find(id).unwrap().counter_count(k);
    assert_eq!([on(bear, CounterType::Charge), on(giant, CounterType::Charge)], [1, 1]);
    assert_eq!(on(giant, CounterType::PlusOnePlusOne), 0);
}

/// Selective Adaptation: a card a keyword, one of them onto the battlefield.
#[test]
fn cr_608_2d_a_person_picks_a_card_per_keyword() {
    let mut g = person();
    let top = stack_library(&mut g, vec![catalog::serra_angel(), catalog::storm_crow(), catalog::island()]);
    resolve(&mut g, Effect::RevealTopChooseByKeyword { count: Value::Const(3), keywords: vec![Keyword::Flying, Keyword::Vigilance] });
    while let Some(Decision::ChooseCards { prompt, .. }) = g.pending_decision.as_ref().map(|p| p.decision.clone()) {
        assert_ne!(prompt, "Choose a card with vigilance", "the Angel alone has it");
        answer(&mut g, pick(top[1]));
    }
    drain_stack(&mut g);
    assert!(g.battlefield_find(top[1]).is_some(), "the Crow, over the pricier Angel");
    assert!(g.players[0].hand.iter().any(|c| c.id == top[0]));
    assert!(in_graveyard(&g, 0, top[2]));
}

/// Grim Reminder's nonland card and Signal the Clans' three are the searcher's.
#[test]
fn cr_701_23a_a_person_searches_for_what_they_name() {
    let mut g = person();
    let top = stack_library(&mut g, vec![catalog::serra_angel(), catalog::grizzly_bears(), catalog::hill_giant()]);
    resolve(&mut g, Effect::SignalTheClans);
    answer(&mut g, DecisionAnswer::Cards(vec![top[0], top[1]]));
    drain_stack(&mut g);
    assert!(g.players[0].hand.is_empty(), "two names, not three");
    for (named, lost) in [(top[1], 6), (top[0], 0)] {
        let mut g = g.clone();
        g.players[1].spell_names_cast_this_turn.push("Grizzly Bears");
        resolve(&mut g, Effect::SearchRevealPunishSameNameCasters { amount: Value::Const(6) });
        answer(&mut g, pick(named));
        drain_stack(&mut g);
        assert_eq!(20 - g.players[1].life, lost);
    }
}

/// CR 608.2d — Tolarian Contempt: each chosen creature's owner says top or
/// bottom, one opponent after the other.
#[test]
fn cr_608_2d_each_owner_picks_the_end_of_their_library() {
    let mut g = table();
    let bears = [1, 2].map(|seat| {
        g.add_card_to_library(seat, catalog::island());
        g.add_card_to_library(seat, catalog::island());
        g.add_card_to_battlefield(seat, catalog::grizzly_bears())
    });
    let what = Selector::EachPermanent(R::Creature.and(R::ControlledByOpponent));
    let to = crabomination::effect::ZoneDest::Library {
        who: PlayerRef::OwnerOfMoved,
        pos: crabomination::effect::LibraryPosition::OwnerChoice,
    };
    resolve(&mut g, Effect::Move { what, to });
    assert_eq!(answer(&mut g, DecisionAnswer::Bool(true)), 1);
    assert_eq!(answer(&mut g, DecisionAnswer::Bool(false)), 2);
    drain_stack(&mut g);
    assert_eq!(g.players[1].library.first().map(|c| c.id), Some(bears[0]));
    assert_eq!(g.players[2].library.last().map(|c| c.id), Some(bears[1]));
}

/// CR 701.40a — "manifest the top card of your library, then put X +1/+1
/// counters on it" (Wildcall): the counters go on the manifested card, not on
/// what an earlier effect moved.
#[test]
fn cr_701_40a_a_manifested_card_is_the_one_it_names() {
    let mut g = table();
    let top = stack_library(&mut g, vec![catalog::island(), catalog::serra_angel()]);
    let counters = Effect::AddCounter {
        what: Selector::LastMoved,
        kind: CounterType::PlusOnePlusOne,
        amount: Value::Const(2),
    };
    let manifest = || Effect::Manifest { who: PlayerRef::You, amount: Value::ONE };
    resolve(&mut g, Effect::Seq(vec![manifest(), manifest(), counters]));
    drain_stack(&mut g);
    let on = |id| g.battlefield_find(id).unwrap().counter_count(CounterType::PlusOnePlusOne);
    assert_eq!((on(top[0]), on(top[1])), (0, 2));
}

/// CR 115.3 — "one or two target creatures" are two creatures from the
/// graveyard as from the hand (65 flashbacks in the FRA corpus doubled up).
#[test]
fn cr_115_3_a_flashback_names_each_target_once() {
    let mut g = table();
    let prep = g.add_card_to_graveyard(0, catalog::predictive_preparations());
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let other = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let cast = |extra: Vec<Target>| GameAction::CastFlashback {
        card_id: prep,
        target: Some(Target::Permanent(bear)),
        additional_targets: extra,
        mode: None,
        x_value: None,
    };
    g.players[0].mana_pool.add(Color::White, 4);
    assert!(g.perform_action(cast(vec![Target::Permanent(bear)])).is_err(), "the same bear twice");
    g.perform_action(cast(vec![Target::Permanent(other)])).expect("two bears");
    to_question(&mut g);
    for id in [bear, other] {
        assert_eq!(g.battlefield_find(id).unwrap().counter_count(CounterType::PlusOnePlusOne), 1);
    }
}

/// CR 122.1d — a stun counter comes off at the untap step though an Aura
/// elsewhere keeps its own creature tapped.
#[test]
fn cr_122_1d_a_stun_counter_comes_off_beside_an_untap_static() {
    let mut g = two_player_game();
    let [held, stunned] = [(); 2].map(|()| g.add_card_to_battlefield(0, catalog::grizzly_bears()));
    let aura = g.add_card_to_battlefield(1, catalog::infinite_coursework());
    g.battlefield_find_mut(aura).unwrap().attached_to = Some(held);
    for id in [held, stunned] {
        g.battlefield_find_mut(id).unwrap().tapped = true;
    }
    g.battlefield_find_mut(stunned).unwrap().add_counters(CounterType::Stun, 1);
    g.active_player_idx = 0;
    g.do_untap();
    let c = g.battlefield_find(stunned).unwrap();
    assert!(c.tapped && c.counter_count(CounterType::Stun) == 0, "the counter came off instead");
    g.do_untap();
    assert!(!g.battlefield_find(stunned).unwrap().tapped);
    assert!(g.battlefield_find(held).unwrap().tapped, "the Aura still holds its own");
}

/// CR 510.1a / 613.4 — "toughness greater than its power" compares the
/// creature as damage is assigned, continuous effects included.
#[test]
fn cr_510_1a_toughness_damage_compares_computed_values() {
    for source in [
        catalog::ghalta_the_immovable,
        catalog::ancient_lumberknot,
        catalog::bedrock_tortoise,
        catalog::tapestry_warden,
    ] {
        for (dp, dealt) in [(-1, 2), (1, 3)] {
            let mut g = two_player_game();
            g.add_card_to_battlefield(0, source());
            let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
            g.battlefield_find_mut(bear).unwrap().power_bonus = dp;
            g.clear_sickness(bear);
            g.active_player_idx = 0;
            g.step = TurnStep::DeclareAttackers;
            g.priority.player_with_priority = 0;
            let attack = Attack { attacker: bear, target: AttackTarget::Player(1) };
            g.perform_action(GameAction::DeclareAttackers(vec![attack])).expect("attack");
            while g.step != TurnStep::PostCombatMain {
                g.perform_action(GameAction::PassPriority).expect("pass");
            }
            assert_eq!(g.players[1].life, 20 - dealt, "{} {dp:+}", source().name);
        }
    }
}

/// CR 603.2 / 603.3d / 510.3 — a combat that asks for a damage assignment and
/// then for a dies trigger's target still sees its lifelink trigger, asks for
/// that one's target too, and leaves the active player with priority.
#[test]
fn cr_603_2_a_combat_with_two_questions_keeps_its_life_gain_triggers() {
    use crabomination::card::{EventKind, EventScope, EventSpec, TriggeredAbility};
    let mut g = two_player_game();
    let attacker = g.add_card_to_battlefield(0, CardDefinition {
        name: "Linked",
        card_types: vec![CardType::Creature],
        power: 4,
        toughness: 4,
        keywords: vec![Keyword::Lifelink],
        ..Default::default()
    });
    let myr = g.add_card_to_battlefield(0, catalog::perilous_myr());
    g.add_card_to_battlefield(0, catalog::ajanis_pridemate());
    let gainer = CardDefinition {
        name: "Gainer",
        card_types: vec![CardType::Enchantment],
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::LifeGained, EventScope::YourControl),
            effect: Effect::DealDamage {
                to: crabomination::effect::shortcut::target_filtered(R::Player),
                amount: Value::ONE,
            },
        }],
        ..Default::default()
    };
    g.add_card_to_battlefield(0, gainer);
    let blockers = [(); 3].map(|()| g.add_card_to_battlefield(1, catalog::grizzly_bears()));
    for id in [attacker, myr] {
        g.clear_sickness(id);
    }
    g.players[0].wants_ui = true;
    g.active_player_idx = 0;
    g.step = TurnStep::DeclareAttackers;
    g.priority.player_with_priority = 0;
    let at = |attacker| Attack { attacker, target: AttackTarget::Player(1) };
    g.perform_action(GameAction::DeclareAttackers(vec![at(attacker), at(myr)])).expect("attack");
    while g.step != TurnStep::DeclareBlockers {
        g.perform_action(GameAction::PassPriority).expect("pass");
    }
    g.perform_action(GameAction::DeclareBlockers(vec![
        (blockers[0], attacker),
        (blockers[1], attacker),
        (blockers[2], myr),
    ]))
    .expect("blocks");
    let mut targets = 0;
    for _ in 0..40 {
        if g.step != TurnStep::DeclareBlockers && g.step != TurnStep::CombatDamage {
            break;
        }
        match g.pending_decision.as_ref().map(|d| d.decision.clone()) {
            None if targets == 2 => break,
            None => drop(g.perform_action(GameAction::PassPriority).expect("pass")),
            Some(Decision::CombatDamageOrder { .. }) => {
                answer(&mut g, DecisionAnswer::DamageOrder(vec![]));
            }
            Some(Decision::AssignCombatDamage { .. }) => {
                answer(&mut g, DecisionAnswer::CombatDamageAssignment(vec![]));
            }
            Some(Decision::ChooseTarget { .. }) => {
                targets += 1;
                answer(&mut g, DecisionAnswer::Target(Target::Player(1)));
            }
            d => panic!("{d:?}"),
        }
    }
    assert_eq!(targets, 2, "the Myr's and the life gain's");
    assert_eq!(g.players[0].life, 24);
    assert_eq!(g.stack.len(), 3, "the Pridemate's trigger too");
    assert_eq!(g.priority.player_with_priority, 0, "the active player's (CR 510.3)");
}

/// Seat 0 casts `card_id` for free from an open main phase.
fn cast_from_hand(g: &mut GameState, def: CardDefinition, target: Option<Target>) -> Result<(), GameError> {
    let card_id = g.add_card_to_hand(0, def);
    for c in Color::ALL {
        g.players[0].mana_pool.add(c, 5);
    }
    g.perform_action(GameAction::CastSpell { card_id, target, additional_targets: vec![], mode: None, x_value: None }).map(drop)
}

/// CR 601.2c — "any number of target creatures with equal toughness" offers
/// only creatures that share the first one's: V.A.T.S. listed a Serra Angel
/// beside a Grizzly Bears and then refused it.
#[test]
fn cr_601_2c_a_further_target_offered_is_one_the_spell_can_have() {
    let mut g = table();
    let [bear, twin] = [1, 2].map(|s| g.add_card_to_battlefield(s, catalog::grizzly_bears()));
    g.add_card_to_battlefield(1, catalog::serra_angel());
    cast_from_hand(&mut g, catalog::v_a_t_s(), Some(Target::Permanent(bear))).expect("cast");
    let Some(Decision::ChooseTarget { legal, .. }) = g.pending_decision.as_ref().map(|d| d.decision.clone()) else {
        panic!("a second target is asked for")
    };
    assert_eq!(legal, vec![Target::Permanent(twin)]);
}

/// CR 601.2c — "up to two target cards" may be none: a prompting caster of
/// Brought Back was refused outright with an empty graveyard, and could not
/// decline the first card with a full one.
#[test]
fn cr_601_2c_an_optional_graveyard_target_may_be_declined() {
    for cards in [0, 1] {
        let mut g = table();
        for _ in 0..cards {
            let dead = g.add_card_to_battlefield(0, catalog::grizzly_bears());
            g.remove_to_graveyard_with_triggers(dead);
        }
        cast_from_hand(&mut g, catalog::brought_back(), None).expect("up to two");
        if cards == 1 {
            let Some(Decision::ChooseCards { min: 0, .. }) = g.pending_decision.as_ref().map(|d| d.decision.clone()) else {
                panic!("{:?}", g.pending_decision)
            };
            answer(&mut g, DecisionAnswer::Cards(vec![]));
        }
        assert!(g.pending_decision.is_none(), "{:?}", g.pending_decision);
        assert_eq!(g.stack.len(), 1, "cast with no targets");
    }
}

/// CR 608.2c — "then put two cards from your hand on top" is no "up to".
#[test]
fn cr_608_2c_a_mandatory_put_back_asks_for_every_card() {
    let mut g = table();
    stack_library(&mut g, vec![catalog::island(), catalog::forest(), catalog::serra_angel()]);
    cast_from_hand(&mut g, catalog::hidetsugu_and_kairi(), None).expect("cast");
    to_question(&mut g);
    let Some(Decision::ChooseCards { min, max, .. }) = g.pending_decision.as_ref().map(|d| d.decision.clone()) else {
        panic!("{:?}", g.pending_decision)
    };
    assert_eq!((min, max), (2, 2));
}

/// CR 603.2c / 701.9 — each player who discards does so once, however many
/// questions the discards stop for: Tinybones saw the first two players'
/// discards again at every later question and dealt 6, not 3.
#[test]
fn cr_603_2c_asked_discards_are_one_batch_each() {
    let mut g = table();
    for s in [1, 2] {
        for d in [catalog::island(), catalog::forest()] {
            g.add_card_to_hand(s, d);
        }
    }
    let life = [1, 2].map(|s| g.players[s].life);
    cast_from_hand(&mut g, catalog::tinybones_pocket_nuisance(), None).expect("cast");
    for _ in 0..40 {
        match g.pending_decision.as_ref().map(|d| d.decision.clone()) {
            Some(Decision::Discard { hand, .. }) => {
                answer(&mut g, DecisionAnswer::Discard(vec![hand[0].0]));
            }
            Some(Decision::OrderTriggers { .. }) => {
                answer(&mut g, DecisionAnswer::TriggerOrder(vec![]));
            }
            Some(d) => panic!("{d:?}"),
            None if g.stack.is_empty() => break,
            None => drop(g.perform_action(GameAction::PassPriority).expect("pass")),
        }
    }
    assert_eq!([1, 2].map(|s| g.players[s].life), life.map(|l| l - 2), "two players discarded");
}
