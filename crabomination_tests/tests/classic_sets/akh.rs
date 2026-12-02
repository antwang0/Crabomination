//! Functionality tests for Amonkhet Embalm (CR 702.128) / Eternalize
//! (CR 702.91) creatures (`catalog::sets::akh`).

use crabomination::catalog;
use crabomination::game::*;
use crabomination::mana::Color;
use crabomination::TurnStep;
use crabomination::game::{drain_stack, two_player_game};

fn advance_to(g: &mut GameState, step: TurnStep) {
    while g.step != step {
        g.perform_action(GameAction::PassPriority).expect("pass priority");
    }
}

/// Embalm exiles the card from the graveyard and mints a Zombie token copy
/// with the original's P/T; Eternalize mints a 4/4 instead.
#[test]
fn embalm_and_eternalize_mint_token_copies() {
    use crabomination::card::CreatureType;
    // Embalm: Sacred Cat → 1/1 Zombie Cat token copy, original exiled.
    {
        let mut g = two_player_game();
        let cat = g.add_card_to_graveyard(0, catalog::sacred_cat());
        g.players[0].mana_pool.add(Color::White, 1);
        g.priority.player_with_priority = 0;
        g.step = TurnStep::PreCombatMain;
        g.perform_action(GameAction::ActivateAbility {
            card_id: cat, ability_index: 0, target: None, additional_targets: Vec::new(), x_value: None , mode: None})
            .expect("Embalm {W} from graveyard");
        drain_stack(&mut g);
        assert!(!g.players[0].graveyard.iter().any(|c| c.id == cat), "card exiled by Embalm");
        assert!(g.exile.iter().any(|c| c.id == cat));
        let tok = g.battlefield.iter().find(|c| c.is_token && c.definition.name == "Sacred Cat")
            .expect("token copy minted");
        assert_eq!((tok.power(), tok.toughness()), (1, 1));
        assert!(tok.definition.subtypes.creature_types.contains(&CreatureType::Zombie),
            "token gains Zombie type");
        assert!(tok.definition.subtypes.creature_types.contains(&CreatureType::Cat),
            "token keeps original Cat type");
    }
    // Eternalize: Adorned Pouncer → 4/4 token copy that keeps Double Strike.
    {
        let mut g = two_player_game();
        let p = g.add_card_to_graveyard(0, catalog::adorned_pouncer());
        g.players[0].mana_pool.add(Color::White, 2);
        g.players[0].mana_pool.add_colorless(3);
        g.priority.player_with_priority = 0;
        g.step = TurnStep::PreCombatMain;
        g.perform_action(GameAction::ActivateAbility {
            card_id: p, ability_index: 0, target: None, additional_targets: Vec::new(), x_value: None , mode: None})
            .expect("Eternalize {3}{W}{W}");
        drain_stack(&mut g);
        let tok = g.battlefield.iter().find(|c| c.is_token && c.definition.name == "Adorned Pouncer")
            .expect("token copy minted");
        assert_eq!((tok.power(), tok.toughness()), (4, 4), "Eternalize token is 4/4");
        assert!(tok.definition.keywords.contains(&crabomination::card::Keyword::DoubleStrike),
            "token keeps Double Strike");
    }
}

/// CR 702.128a / 702.129a — an embalmed token is white and an eternalized one
/// black, both with no mana cost (mana value 0), whatever the card's color.
#[test]
fn cr_702_128a_embalm_and_eternalize_set_color_and_drop_the_cost() {
    use crabomination::card::CardDefinition;
    let cases: [(fn() -> CardDefinition, Color); 2] =
        [(catalog::aven_initiate, Color::White), (catalog::proven_combatant, Color::Black)];
    for (def, color) in cases {
        let mut g = two_player_game();
        let card = g.add_card_to_graveyard(0, def());
        for c in [Color::Blue, Color::Black, Color::White] {
            g.players[0].mana_pool.add(c, 4);
        }
        g.players[0].mana_pool.add_colorless(6);
        g.priority.player_with_priority = 0;
        g.step = TurnStep::PreCombatMain;
        g.perform_action(GameAction::ActivateAbility {
            card_id: card, ability_index: 0, target: None, additional_targets: Vec::new(), x_value: None, mode: None,
        })
        .expect("activate from the graveyard");
        drain_stack(&mut g);
        let tok = g.battlefield.iter().find(|c| c.is_token).expect("token minted");
        assert_eq!(tok.definition.cost.cmc(), 0, "no mana cost");
        let cp = g.computed_permanent(tok.id).unwrap();
        assert!(cp.colors.contains(color) && !cp.colors.contains(Color::Blue), "{color:?}, not blue");
    }
}

/// Embalm is sorcery-speed only: rejected on the opponent's turn.
#[test]
fn embalm_rejected_at_instant_speed() {
    let mut g = two_player_game();
    let cat = g.add_card_to_graveyard(0, catalog::sacred_cat());
    g.players[0].mana_pool.add(Color::White, 1);
    // Opponent's turn / stack-nonempty equivalents: hand priority to p0 during
    // an opponent main isn't sorcery speed for p0.
    g.priority.player_with_priority = 0;
    g.step = TurnStep::PreCombatMain;
    g.active_player_idx = 1;
    let res = g.perform_action(GameAction::ActivateAbility {
        card_id: cat, ability_index: 0, target: None, additional_targets: Vec::new(), x_value: None , mode: None});
    assert!(res.is_err(), "Embalm only as a sorcery — rejected on opponent's turn");
}

/// Batch: simple ETB triggers and self-pumps across the AKH pack.
#[test]
fn akh_etb_and_pump_batch() {
    use crabomination::card::Keyword;
    // Anointer Priest gains 1 life when a creature token you control enters.
    {
        let mut g = two_player_game();
        g.add_card_to_battlefield(0, catalog::anointer_priest());
        let life = g.players[0].life;
        let servo = crabomination::card::TokenDefinition {
            name: "Servo".into(), power: 1, toughness: 1,
            card_types: vec![crabomination::card::CardType::Creature],
            ..Default::default()
        };
        let tok = g.add_token_to_battlefield(0, &servo);
        g.dispatch_triggers_for_events(&[GameEvent::PermanentEntered { card_id: tok }]);
        drain_stack(&mut g);
        assert_eq!(g.players[0].life, life + 1, "Anointer Priest gains 1 life per token");
    }
    // Timeless Witness returns a card from your graveyard to hand on ETB.
    {
        let mut g = two_player_game();
        let bolt = g.add_card_to_graveyard(0, catalog::lightning_bolt());
        let wit = g.add_card_to_battlefield(0, catalog::timeless_witness());
        g.fire_self_etb_triggers(wit, 0);
        drain_stack(&mut g);
        assert!(g.players[0].hand.iter().any(|c| c.id == bolt), "Bolt returned to hand");
    }
    // Sunscourge Champion gains life equal to its power on ETB.
    {
        let mut g = two_player_game();
        let life = g.players[0].life;
        let champ = g.add_card_to_battlefield(0, catalog::sunscourge_champion());
        g.fire_self_etb_triggers(champ, 0);
        drain_stack(&mut g);
        assert_eq!(g.players[0].life, life + 2, "gains 2 life (its power)");
    }
    // Bloodrage Brawler discards a card on ETB.
    {
        let mut g = two_player_game();
        g.add_card_to_hand(0, catalog::island());
        let hand = g.players[0].hand.len();
        let bb = g.add_card_to_battlefield(0, catalog::bloodrage_brawler());
        g.fire_self_etb_triggers(bb, 0);
        drain_stack(&mut g);
        assert_eq!(g.players[0].hand.len(), hand - 1, "discards a card on ETB");
    }
    // Earthshaker Khenra's ETB makes a low-power creature unable to block.
    {
        let mut g = two_player_game();
        let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears()); // 2/2, power 2
        let khenra = g.add_card_to_battlefield(0, catalog::earthshaker_khenra());
        g.fire_self_etb_triggers(khenra, 0);
        drain_stack(&mut g);
        let cp = g.computed_permanent(bear).unwrap();
        assert!(cp.keywords().contains(&Keyword::CantBlock), "bear can't block this turn");
    }
    // The bound is this creature's power, read live: a 2/1 can't reach a 3/3,
    // a pumped (or eternalized 4/4) Khenra can.
    {
        let mut g = two_player_game();
        let ogre = g.add_card_to_battlefield(1, catalog::hill_giant()); // 3/3
        let khenra = g.add_card_to_battlefield(0, catalog::earthshaker_khenra());
        g.fire_self_etb_triggers(khenra, 0);
        drain_stack(&mut g);
        assert!(!g.computed_permanent(ogre).unwrap().keywords().contains(&Keyword::CantBlock), "power 3 > 2");
        g.battlefield_find_mut(khenra).unwrap().add_counters(crabomination::card::CounterType::PlusOnePlusOne, 2);
        g.fire_self_etb_triggers(khenra, 0);
        drain_stack(&mut g);
        assert!(g.computed_permanent(ogre).unwrap().keywords().contains(&Keyword::CantBlock), "power 3 <= 4");
    }
    // Sinuous Striker's {U}: +1/-1 pump resolves.
    {
        let mut g = two_player_game();
        let s = g.add_card_to_battlefield(0, catalog::sinuous_striker());
        g.clear_sickness(s);
        g.players[0].mana_pool.add(Color::Blue, 1);
        g.perform_action(GameAction::ActivateAbility {
            card_id: s, ability_index: 0, target: None, additional_targets: Vec::new(), x_value: None , mode: None})
            .expect("activate {U} pump");
        drain_stack(&mut g);
        let cp = g.computed_permanent(s).unwrap();
        assert_eq!((cp.power, cp.toughness), (3, 1), "2/2 +1/-1 = 3/1");
    }
}

/// Exert (CR 701.43) attackers: buff on attack, skip the next untap.
#[test]
fn akh_exert_batch() {
    use crabomination::card::Keyword;
    // Tah-Crop Elite's exert attack pumps your team +1/+1 and it won't untap.
    {
        let mut g = two_player_game();
        let elite = g.add_card_to_battlefield(0, catalog::tah_crop_elite());
        let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
        g.clear_sickness(elite);
        advance_to(&mut g, TurnStep::DeclareAttackers);
        g.perform_action(GameAction::DeclareAttackers(vec![Attack {
            attacker: elite, target: AttackTarget::Player(1),
        }])).expect("attack");
        drain_stack(&mut g);
        let b = g.computed_permanent(bear).unwrap();
        assert_eq!((b.power, b.toughness), (3, 3), "team +1/+1 from exert");
        assert!(g.battlefield_find(elite).unwrap().skip_next_untap, "exerted creature skips untap");
    }
    // Glory-Bound Initiate's exert attack gives it +1/+3 and lifelink.
    {
        let mut g = two_player_game();
        let gbi = g.add_card_to_battlefield(0, catalog::glory_bound_initiate());
        g.clear_sickness(gbi);
        advance_to(&mut g, TurnStep::DeclareAttackers);
        g.perform_action(GameAction::DeclareAttackers(vec![Attack {
            attacker: gbi, target: AttackTarget::Player(1),
        }])).expect("attack");
        drain_stack(&mut g);
        let cp = g.computed_permanent(gbi).unwrap();
        assert_eq!((cp.power, cp.toughness), (4, 4), "3/1 +1/+3 = 4/4");
        assert!(cp.keywords().contains(&Keyword::Lifelink), "gains lifelink");
    }
}

/// Batch: AKH removal spells (Open Fire, Gideon's Reproach, Cast Out).
#[test]
fn akh_removal_spells_batch() {
    // Open Fire deals 3 to any target.
    {
        let mut g = two_player_game();
        let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
        let of = g.add_card_to_hand(0, catalog::open_fire());
        g.players[0].mana_pool.add(Color::Red, 1);
        g.players[0].mana_pool.add_colorless(2);
        g.perform_action(GameAction::CastSpell {
            card_id: of, target: Some(Target::Permanent(bear)),
            additional_targets: vec![], mode: None, x_value: None })
            .expect("cast Open Fire");
        drain_stack(&mut g);
        assert!(g.battlefield_find(bear).is_none(), "2/2 bear dies to 3 damage");
    }
    // Gideon's Reproach only hits an attacking or blocking creature.
    {
        let mut g = two_player_game();
        let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
        let gr = g.add_card_to_hand(0, catalog::gideons_reproach());
        g.players[0].mana_pool.add(Color::White, 1);
        g.players[0].mana_pool.add_colorless(1);
        let res = g.perform_action(GameAction::CastSpell {
            card_id: gr, target: Some(Target::Permanent(bear)),
            additional_targets: vec![], mode: None, x_value: None });
        assert!(res.is_err(), "idle creature isn't attacking/blocking");
    }
    // Cast Out flashes in and exiles a permanent until it leaves.
    {
        let mut g = two_player_game();
        let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
        let co = g.add_card_to_hand(0, catalog::cast_out());
        g.players[0].mana_pool.add(Color::White, 1);
        g.players[0].mana_pool.add_colorless(3);
        g.perform_action(GameAction::CastSpell {
            card_id: co, target: Some(Target::Permanent(bear)),
            additional_targets: vec![], mode: None, x_value: None })
            .expect("cast Cast Out");
        drain_stack(&mut g);
        assert!(g.battlefield_find(bear).is_none(), "bear exiled by Cast Out");
    }
}

/// Angel of Sanctions exiles an opponent's permanent on ETB and returns it
/// when the Angel leaves.
#[test]
fn angel_of_sanctions_exiles_until_it_leaves() {
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let angel = g.add_card_to_hand(0, catalog::angel_of_sanctions());
    g.players[0].mana_pool.add(Color::White, 2);
    g.players[0].mana_pool.add_colorless(3);
    g.perform_action(GameAction::CastSpell {
        card_id: angel, target: Some(Target::Permanent(bear)),
        additional_targets: vec![], mode: None, x_value: None })
        .expect("cast Angel of Sanctions");
    drain_stack(&mut g);
    assert!(g.battlefield_find(bear).is_none(), "bear exiled by Angel ETB");
    // Angel leaves → bear returns.
    g.remove_from_battlefield_to_graveyard_raw(angel);
    g.check_state_based_actions();
    assert!(g.battlefield.iter().any(|c| c.id == bear), "bear returns when Angel leaves");
}

/// Every vanilla Embalm/Eternalize body has correct stats and a graveyard
/// token-copy activated ability.
#[test]
fn akh_embalm_bodies_have_graveyard_ability() {
    type Case = (fn() -> crabomination::card::CardDefinition, i32, i32);
    let cases: &[Case] = &[
        (catalog::unwavering_initiate, 3, 2),
        (catalog::steadfast_sentinel, 2, 3),
        (catalog::aven_initiate, 3, 2),
        (catalog::proven_combatant, 1, 1),
        (catalog::tah_crop_skirmisher, 2, 1),
        (catalog::honored_hydra, 6, 6),
        (catalog::dreamstealer, 1, 2),
        (catalog::oketras_attendant, 3, 3),
    ];
    for (f, p, t) in cases {
        let d = f();
        assert_eq!((d.power, d.toughness), (*p, *t), "{} stats", d.name);
        assert!(d.activated_abilities.iter().any(|a| a.from_graveyard && a.exile_self_cost),
            "{} has an Embalm/Eternalize graveyard ability", d.name);
    }
}

/// Greater Sandwurm can't be blocked by a power-2 creature; Naga Vitalist taps
/// for a color your lands make; Hooded Brawler exerts for +2/+2.
#[test]
fn akh_green_batch_functionality() {
    use crabomination::card::Keyword;
    // Greater Sandwurm evasion keyword present.
    let sw = catalog::greater_sandwurm();
    assert!(sw.keywords.iter().any(|k| matches!(k, Keyword::CantBeBlockedBy(_))));
    assert!(sw.keywords.iter().any(|k| matches!(k, Keyword::Cycling(_))));

    // Naga Vitalist taps for a color one of your basic lands could make.
    let mut g = two_player_game();
    let naga = g.add_card_to_battlefield(0, catalog::naga_vitalist());
    g.clear_sickness(naga);
    g.add_card_to_battlefield(0, catalog::forest());
    g.perform_action(GameAction::ActivateAbility {
        card_id: naga, ability_index: 0, target: None, additional_targets: Vec::new(), x_value: None , mode: None})
        .expect("Naga taps for mana");
    assert_eq!(g.players[0].mana_pool.amount(Color::Green), 1);

    // Hooded Brawler exerts for +2/+2 on attack.
    let hb = g.add_card_to_battlefield(0, catalog::hooded_brawler());
    g.clear_sickness(hb);
    advance_to(&mut g, TurnStep::DeclareAttackers);
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: hb, target: AttackTarget::Player(1),
    }])).expect("attack");
    drain_stack(&mut g);
    let cp = g.computed_permanent(hb).unwrap();
    assert_eq!((cp.power, cp.toughness), (5, 4), "3/2 +2/+2 = 5/4 exerted");
}

/// Greater Sandwurm's CantBeBlockedBy(PowerAtMost 2) is enforced at block
/// declaration: a power-2 blocker is illegal, a power-4 blocker is legal.
#[test]
fn greater_sandwurm_power_evasion_enforced() {
    use crabomination::game::types::{Attack, AttackTarget};
    let mut g = two_player_game();
    let sw = g.add_card_to_battlefield(0, catalog::greater_sandwurm()); // 7/7
    let small = g.add_card_to_battlefield(1, catalog::grizzly_bears()); // power 2
    let big = g.add_card_to_battlefield(1, catalog::serra_angel());     // power 4
    g.clear_sickness(sw);
    g.active_player_idx = 0;
    g.step = TurnStep::DeclareAttackers;
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: sw, target: AttackTarget::Player(1),
    }])).expect("attack");
    g.step = TurnStep::DeclareBlockers;
    assert!(g.perform_action(GameAction::DeclareBlockers(vec![(small, sw)])).is_err(),
        "power-2 creature can't block Greater Sandwurm");
    assert!(g.perform_action(GameAction::DeclareBlockers(vec![(big, sw)])).is_ok(),
        "power-4 creature may block it");
}

/// Printed keyword costs (keyword-cost scan): Honored Hydra's embalm is
/// {3}{G}, Timeless Witness's eternalize {5}{G}{G} (it shipped as an embalm),
/// Sunscourge Champion's {2}{W}{W}, Dreamstealer's {4}{B}{B}. Each is
/// payable with exactly its printed mana and not with a mana less.
#[test]
fn embalm_eternalize_costs_are_the_printed_ones() {
    type Case = (fn() -> crabomination::card::CardDefinition, &'static [Color], u32, (i32, i32));
    let cases: &[Case] = &[
        (catalog::honored_hydra, &[Color::Green], 3, (6, 6)),
        (catalog::timeless_witness, &[Color::Green, Color::Green], 5, (4, 4)),
        (catalog::sunscourge_champion, &[Color::White, Color::White], 2, (4, 4)),
        (catalog::dreamstealer, &[Color::Black, Color::Black], 4, (4, 4)),
    ];
    for &(f, colors, generic, pt) in cases {
        let name = f().name;
        for short in [true, false] {
            let mut g = two_player_game();
            let id = g.add_card_to_graveyard(0, f());
            g.add_card_to_hand(0, catalog::island());
            for &c in colors {
                g.players[0].mana_pool.add(c, 1);
            }
            g.players[0].mana_pool.add_colorless(generic - u32::from(short));
            g.priority.player_with_priority = 0;
            g.step = TurnStep::PreCombatMain;
            let r = g.perform_action(GameAction::ActivateAbility {
                card_id: id, ability_index: 0, target: None, additional_targets: Vec::new(), x_value: None, mode: None,
            });
            if short {
                assert!(r.is_err(), "{name}: one mana short");
                continue;
            }
            r.unwrap_or_else(|e| panic!("{name}: {e:?}"));
            drain_stack(&mut g);
            let tok = g.battlefield.iter().find(|c| c.is_token).unwrap_or_else(|| panic!("{name}: a token"));
            assert_eq!((tok.power(), tok.toughness()), pt, "{name}");
        }
    }
}
