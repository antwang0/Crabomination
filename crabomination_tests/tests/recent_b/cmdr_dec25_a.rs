//! The phrase census's other names and the unseated catalog's second read (two-hundred-twenty-fifth).

use crabomination::card::{CardDefinition, CounterType, Keyword};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::effect::{Effect, Selector, Value};
use crabomination::game::types::{Target, TurnStep};
use crabomination::game::{GameState, drain_stack};

use super::cmdr_kit::*;

fn bear() -> CardDefinition {
    catalog::grizzly_bears()
}

fn plus_one(g: &mut GameState, id: crabomination::card::CardId) {
    let add = Effect::AddCounter { what: Selector::This, kind: CounterType::PlusOnePlusOne, amount: Value::ONE };
    resolve(g, &add, id, 0);
}

/// CR 603.2c / 510.2 — "whenever this creature is dealt damage" triggers once for the damage of one
/// combat damage step, with the total (Polyraptor and Boros Reckoner rulings); "whenever a source
/// deals damage to this" once a dealer.
#[test]
fn cr_510_2_a_double_block_is_one_dealt_damage_event() {
    let gang = |def: CardDefinition, blockers: usize| {
        let mut g = pod(2);
        let it = ready(&mut g, 0, def);
        let foes: Vec<_> = (0..blockers).map(|_| ready(&mut g, 1, bear())).collect();
        assert!(attack(&mut g, it, 1));
        assert!(block(&mut g, &foes.iter().map(|f| (*f, it)).collect::<Vec<_>>()));
        combat(&mut g);
        g
    };
    assert_eq!(named(&gang(catalog::polyraptor(), 2), "Polyraptor"), 2, "one copy, not two");
    // Boros Reckoner dies to four damage, and still deals all of it once.
    let g = gang(catalog::boros_reckoner(), 2);
    assert_eq!(life(&g, 1), 20 - 4);
    // Mogg Maniac: the same total either way.
    assert_eq!(life(&gang(catalog::mogg_maniac(), 2), 1), 20 - 4);
    // "Whenever a source deals damage to this creature".
    assert_eq!(tokens(&gang(catalog::nested_ghoul(), 2), 0).len(), 2);
}

/// "If it's the first time counters have been put on that creature this turn": whoever counted, and
/// whether or not the listener was there.
#[test]
fn the_first_counters_of_the_turn_came_before_the_listener() {
    let mut g = pod(2);
    let early = ready(&mut g, 0, bear());
    let late = ready(&mut g, 0, bear());
    plus_one(&mut g, early);
    ready(&mut g, 0, catalog::stalwart_successor());
    plus_one(&mut g, early);
    assert_eq!(count(&g, early, CounterType::PlusOnePlusOne), 2, "its second time");
    plus_one(&mut g, late);
    assert_eq!(count(&g, late, CounterType::PlusOnePlusOne), 2, "its first, and the Successor's own");
    plus_one(&mut g, late);
    assert_eq!(count(&g, late, CounterType::PlusOnePlusOne), 3);

    let mut g = pod(2);
    let early = ready(&mut g, 0, bear());
    plus_one(&mut g, early);
    ready(&mut g, 0, catalog::danny_pink());
    let before = cards(&g, 0);
    plus_one(&mut g, early);
    assert_eq!(cards(&g, 0), before);
    let late = ready(&mut g, 0, bear());
    plus_one(&mut g, late);
    assert_eq!(cards(&g, 0), before + 1);
}

/// CR 702.107 — Herald of Anafenza hears its outlast ability, no other one.
#[test]
fn herald_of_anafenza_hears_outlast_alone() {
    let mut g = pod(2);
    let herald = ready(&mut g, 0, catalog::herald_of_anafenza());
    assert!(activate(&mut g, herald, 0, &[]));
    assert_eq!(tokens(&g, 0).len(), 1);

    let mut g = pod(2);
    let mut def = catalog::herald_of_anafenza();
    def.activated_abilities = catalog::prodigal_sorcerer().activated_abilities;
    let herald = ready(&mut g, 0, def);
    assert!(activate(&mut g, herald, 0, &[Target::Player(1)]));
    assert_eq!(tokens(&g, 0).len(), 0);
}

/// "If it was the second spell you cast this turn" is asked of the Cleric, not of the turn.
#[test]
fn codespell_cleric_was_the_second_spell() {
    let mut g = pod(2);
    cast(&mut g, bear(), &[]);
    let cleric = cast(&mut g, catalog::codespell_cleric(), &[]);
    let total = |g: &GameState| -> u32 { g.battlefield.iter().map(|c| c.counter_count(CounterType::PlusOnePlusOne)).sum() };
    assert_eq!(total(&g), 1);
    assert!(on_board(&g, cleric));

    // Put onto the battlefield after two spells, it was none of them.
    let mut g = pod(2);
    cast(&mut g, bear(), &[]);
    cast(&mut g, bear(), &[]);
    enters(&mut g, 0, catalog::codespell_cleric());
    assert_eq!(total(&g), 0);
}

/// CR 608.2h — the sacrificed creature deals the damage, not the spell that made it.
#[test]
fn throw_shade_deals_the_shades_damage() {
    let mut g = pod(2);
    let foe = ready(&mut g, 1, catalog::giant_spider());
    cast(&mut g, catalog::throw_shade(), &[]);
    let shade = tokens(&g, 0)[0];
    end_step(&mut g, 0);
    assert!(!on_board(&g, shade));
    let hurt = g.battlefield_find(foe).unwrap();
    assert_eq!((hurt.damage, hurt.damaged_by_this_turn.last()), (1, Some(&shade)));
}

/// Animist's Might and Tracker: the creature named is the source of the damage.
#[test]
fn the_named_creature_deals_the_damage() {
    let mut g = pod(2);
    let mine = ready(&mut g, 0, catalog::vampire_nighthawk());
    let foe = ready(&mut g, 1, catalog::colossal_dreadmaw());
    cast(&mut g, catalog::animists_might(), &[perm(mine), perm(foe)]);
    assert!(in_graveyard(&g, 1, foe));
    assert_eq!(life(&g, 0), 24, "lifelink");

    let mut g = pod(2);
    let tracker = ready(&mut g, 0, catalog::tracker());
    let foe = ready(&mut g, 1, catalog::vampire_nighthawk());
    assert!(activate(&mut g, tracker, 0, &[perm(foe)]));
    assert!(in_graveyard(&g, 0, tracker));
    assert_eq!(life(&g, 1), 22, "the Nighthawk dealt its own 2");
}

/// CR 601.2f — "if it targets a permanent you control" asks every target.
#[test]
fn a_discount_reads_the_second_target() {
    let mut g = pod(2);
    let mine = ready(&mut g, 0, bear());
    let theirs = ready(&mut g, 1, bear());
    let afford = |g: &GameState, targets: &[Target]| {
        let mut g = g.clone();
        let id = hand(&mut g, 0, catalog::this_town_aint_big_enough());
        g.players[0].mana_pool.add(crabomination::mana::Color::Blue, 2);
        g.perform_action(crabomination::game::GameAction::CastSpell {
            card_id: id,
            target: Some(targets[0].clone()),
            additional_targets: targets[1..].to_vec(),
            mode: None,
            x_value: None,
        })
        .is_ok()
    };
    assert!(afford(&g, &[perm(theirs), perm(mine)]));
    assert!(afford(&g, &[perm(mine), perm(theirs)]));
    assert!(!afford(&g, &[perm(theirs)]));
}

/// "Destroy it" is no sacrifice, and damage "if it's destroyed this way" waits for that.
#[test]
fn a_printed_destroy_can_fail() {
    let steel = |g: &mut GameState, id| {
        resolve(
            g,
            &Effect::GrantKeyword {
                what: Selector::This,
                keyword: Keyword::Indestructible,
                duration: crabomination::effect::Duration::Permanent,
            },
            id,
            0,
        )
    };
    for tough in [false, true] {
        let mut g = pod(2);
        let horror = ready(&mut g, 0, catalog::cosmic_horror());
        if tough {
            steel(&mut g, horror);
        }
        upkeep(&mut g, 0);
        assert_eq!(on_board(&g, horror), tough);
        assert_eq!(life(&g, 0), if tough { 20 } else { 13 });
    }
    let mut g = pod(2);
    let worms = ready(&mut g, 0, catalog::worms_of_the_earth());
    for _ in 0..2 {
        ready(&mut g, 0, catalog::island());
    }
    steel(&mut g, worms);
    script(&mut g, [yes()]);
    upkeep(&mut g, 0);
    assert!(on_board(&g, worms));
}

/// "Those creatures" are the ones named as the spell or ability resolved.
#[test]
fn those_creatures_are_fixed_at_resolution() {
    let mut g = pod(2);
    let imp = ready(&mut g, 0, catalog::maddening_imp());
    let home = ready(&mut g, 1, bear());
    g.active_player_idx = 1;
    assert!(activate(&mut g, imp, 0, &[]));
    let late = ready(&mut g, 1, bear());
    end_step(&mut g, 1);
    assert!(!on_board(&g, home));
    assert!(on_board(&g, late), "it came after the ability resolved");

    let mut g = pod(2);
    let swinger = ready(&mut g, 0, bear());
    let earlier = ready(&mut g, 0, bear());
    g.battlefield_find_mut(earlier).unwrap().attacked_this_turn = true;
    assert!(attack(&mut g, swinger, 1));
    cast(&mut g, catalog::tears_of_rage(), &[]);
    combat(&mut g);
    end_step(&mut g, 0);
    assert!(!on_board(&g, swinger));
    assert!(on_board(&g, earlier), "it attacked in an earlier combat");
}

/// CR 118.12 — "that player may discard a card. If they do" isn't offered to an empty hand.
#[test]
fn apathy_asks_for_a_real_card() {
    for held in [false, true] {
        let mut g = pod(2);
        let host = ready(&mut g, 1, bear());
        let aura = ready(&mut g, 0, catalog::apathy());
        g.battlefield_find_mut(aura).unwrap().attached_to = Some(host);
        g.battlefield_find_mut(host).unwrap().tapped = true;
        if held {
            hand(&mut g, 1, catalog::island());
        }
        script(&mut g, [yes()]);
        upkeep(&mut g, 1);
        assert_eq!(tapped(&g, host), !held);
    }
}

/// Grotesque Hybrid destroys what it damaged.
#[test]
fn grotesque_hybrid_destroys_its_blocker() {
    let mut g = pod(2);
    let it = ready(&mut g, 0, catalog::grotesque_hybrid());
    let wall = ready(&mut g, 1, catalog::wall_of_stone());
    assert!(attack(&mut g, it, 1));
    assert!(block(&mut g, &[(wall, it)]));
    combat(&mut g);
    assert!(in_graveyard(&g, 1, wall));
}

/// "On your choice of the top or bottom": the caster is asked, not the card's owner.
#[test]
fn not_forgotten_asks_its_caster() {
    for top in [true, false] {
        let mut g = pod(2);
        let card = bury(&mut g, 1, bear());
        g.players[0].wants_ui = true;
        let id = hand(&mut g, 0, catalog::not_forgotten());
        assert!(cast_x(&mut g, id, &[perm(card)], None, None));
        let asked = g.pending_decision.as_ref().expect("the caster is asked").acting_player();
        assert_eq!(asked, 0);
        g.perform_action(crabomination::game::GameAction::SubmitDecision(DecisionAnswer::Bool(top))).unwrap();
        drain_stack(&mut g);
        let lib = &g.players[1].library;
        assert_eq!(if top { lib.first() } else { lib.last() }.unwrap().id, card);
    }
}

/// CR 509.3d — "becomes blocked by a white creature": one white blocker among them is enough.
#[test]
fn one_blocker_of_the_kind_is_enough() {
    for (def, kind) in [
        (catalog::serra_inquisitors as fn() -> CardDefinition, catalog::vampire_nighthawk as fn() -> CardDefinition),
        (catalog::ghost_hounds, catalog::savannah_lions),
    ] {
        let mut g = pod(2);
        let it = ready(&mut g, 0, def());
        let (a, b) = (ready(&mut g, 1, kind()), ready(&mut g, 1, bear()));
        assert!(attack(&mut g, it, 1));
        let before = (pt(&g, it), has(&g, it, Keyword::FirstStrike));
        assert!(block(&mut g, &[(a, it), (b, it)]));
        drain_stack(&mut g);
        assert_ne!((pt(&g, it), has(&g, it, Keyword::FirstStrike)), before, "{}", def().name);
    }
}

/// Limited Resources counts lands only, and Spirit Mirror Reflection tokens only.
#[test]
fn a_filter_the_text_prints() {
    let mut g = pod(2);
    let mine: Vec<_> = (0..7).map(|_| ready(&mut g, 0, bear())).collect();
    for _ in 0..7 {
        ready(&mut g, 1, catalog::island());
    }
    enters(&mut g, 0, catalog::limited_resources());
    assert!(mine.iter().all(|c| on_board(&g, *c)));
    assert_eq!(named(&g, "Island"), 5);

    let mut g = pod(2);
    ready(&mut g, 0, catalog::spirit_mirror());
    ready(&mut g, 1, catalog::universal_automaton());
    upkeep(&mut g, 0);
    assert_eq!(tokens(&g, 0).len(), 1, "a changeling is a Reflection, not a Reflection token");
    upkeep(&mut g, 0);
    assert_eq!(tokens(&g, 0).len(), 1);
}

/// Old Man of the Sea keeps only what stays no stronger than him.
#[test]
fn old_man_of_the_sea_lets_go_of_a_grown_creature() {
    let mut g = pod(2);
    let man = ready(&mut g, 0, catalog::old_man_of_the_sea());
    let prize = ready(&mut g, 1, bear());
    assert!(activate(&mut g, man, 0, &[perm(prize)]));
    assert_eq!(g.battlefield_find(prize).unwrap().controller, 0);
    plus_one(&mut g, prize);
    g.check_state_based_actions();
    assert_eq!(g.battlefield_find(prize).unwrap().controller, 1);
}

/// CR 201.4a — a printed restriction on the name binds.
#[test]
fn slaughter_games_names_no_land() {
    let mut g = pod(2);
    script(&mut g, [DecisionAnswer::NamedCard("Island".into())]);
    let library = g.players[1].library.len();
    cast(&mut g, catalog::slaughter_games(), &[Target::Player(1)]);
    assert_eq!(g.players[1].library.len(), library);
}

/// Lobotomy takes its name from the revealed hand.
#[test]
fn lobotomy_names_a_card_it_sees() {
    let mut g = pod(2);
    let (held, buried, stocked) = (hand(&mut g, 1, bear()), bury(&mut g, 1, bear()), on_top(&mut g, 1, bear()));
    let island = hand(&mut g, 1, catalog::island());
    cast(&mut g, catalog::lobotomy(), &[Target::Player(1)]);
    assert!([held, buried, stocked].iter().all(|c| exiled(&g, *c)));
    assert!(in_hand(&g, 1, island));
}

/// CR 707.9b — Dermotaxi is a Vehicle artifact besides what it copies.
#[test]
fn dermotaxi_stays_a_vehicle() {
    let mut g = pod(2);
    bury(&mut g, 1, catalog::colossal_dreadmaw());
    let taxi = enters(&mut g, 0, catalog::dermotaxi());
    for _ in 0..2 {
        ready(&mut g, 0, bear());
    }
    assert!(activate(&mut g, taxi, 0, &[]));
    let c = g.battlefield_find(taxi).unwrap();
    assert_eq!(c.definition.name, "Colossal Dreadmaw");
    assert!(c.definition.card_types.contains(&crabomination::card::CardType::Artifact));
    assert!(c.definition.subtypes.artifact_subtypes.contains(&crabomination::card::ArtifactSubtype::Vehicle));
}

/// The Landers are the Intimidator's controller's.
#[test]
fn terrapact_intimidators_landers_are_yours() {
    for deal in [true, false] {
        let mut g = pod(2);
        script(&mut g, [DecisionAnswer::Bool(deal)]);
        let it = enters(&mut g, 0, catalog::terrapact_intimidator());
        assert_eq!(tokens(&g, 0).len(), if deal { 2 } else { 0 });
        assert_eq!(tokens(&g, 1).len(), 0);
        assert_eq!(count(&g, it, CounterType::PlusOnePlusOne), if deal { 0 } else { 2 });
    }
}

/// "Can't attack you this combat" ends with the combat (CR 511.2).
#[test]
fn champions_of_minas_tirith_bar_one_combat() {
    let mut g = pod(2);
    enters(&mut g, 1, catalog::champions_of_minas_tirith());
    hand(&mut g, 0, bear());
    begin(&mut g, 0, TurnStep::BeginCombat);
    assert_eq!(g.cant_attack_player_this_combat, vec![(0, 1)]);
    g.priority.player_with_priority = 0;
    combat(&mut g);
    assert!(g.cant_attack_player_this_combat.is_empty());
}

/// Boast abilities *you* activate cost less, not the Berserker's alone.
#[test]
fn dragonkin_berserker_discounts_every_boast() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::dragonkin_berserker());
    for _ in 0..2 {
        ready(&mut g, 0, catalog::shivan_dragon());
    }
    let other = ready(&mut g, 0, CardDefinition { static_abilities: vec![], ..catalog::dragonkin_berserker() });
    g.battlefield_find_mut(other).unwrap().attacked_this_turn = true;
    g.players[0].mana_pool.add(crabomination::mana::Color::Red, 3);
    let boast = |g: &mut GameState| {
        g.perform_action(crabomination::game::GameAction::ActivateAbility {
            card_id: other,
            ability_index: 0,
            target: None,
            additional_targets: vec![],
            x_value: None,
            mode: None,
        })
    };
    assert!(boast(&mut g).is_ok(), "{{4}}{{R}} less two Dragons");
}

/// Infinite Authority reads toughness at the block, and pays for each creature it destroyed.
#[test]
fn infinite_authority_reads_the_block() {
    let mut g = pod(2);
    let host = ready(&mut g, 0, CardDefinition { keywords: vec![], ..catalog::wall_of_stone() });
    let aura = ready(&mut g, 0, catalog::infinite_authority());
    g.battlefield_find_mut(aura).unwrap().attached_to = Some(host);
    let (small, big) = (ready(&mut g, 1, bear()), ready(&mut g, 1, catalog::giant_spider()));
    assert!(attack(&mut g, host, 1));
    assert!(block(&mut g, &[(small, host), (big, host)]));
    drain_stack(&mut g);
    for _ in 0..2 {
        plus_one(&mut g, small);
    }
    assert_eq!(pt(&g, small), (4, 4), "grown after the block");
    combat(&mut g);
    assert!(!on_board(&g, small));
    assert!(on_board(&g, big));
    end_step(&mut g, 0);
    assert_eq!(count(&g, host, CounterType::PlusOnePlusOne), 1);
}

/// Khârn's trigger hears it die: leaving the battlefield is losing control of it (ruling).
#[test]
fn kharn_pays_as_it_leaves() {
    let mut g = pod(2);
    let kharn = ready(&mut g, 0, catalog::kharn_the_betrayer());
    let before = cards(&g, 0);
    destroy(&mut g, kharn);
    assert_eq!(cards(&g, 0), before + 2);
}

/// Search the City hears a card played, not a land put in.
#[test]
fn search_the_city_hears_a_play() {
    let mut g = pod(2);
    let city = enters(&mut g, 0, catalog::search_the_city());
    let under = |g: &GameState| g.exile.iter().filter(|c| c.exiled_with == Some(city)).count();
    assert_eq!(under(&g), 5);
    enters(&mut g, 0, catalog::island());
    assert_eq!(under(&g), 5);
    let land = hand(&mut g, 0, catalog::island());
    script(&mut g, [yes()]);
    g.priority.player_with_priority = 0;
    g.perform_action(crabomination::game::GameAction::PlayLand(land)).unwrap();
    drain_stack(&mut g);
    assert_eq!(under(&g), 4);
}

/// Small fields: counters of any kind, a random reveal, a mandatory pair, a payoff's own condition.
#[test]
fn printed_details_of_five_cards() {
    // Demon Wall attacks with any counter on it.
    let mut g = pod(2);
    let wall = ready(&mut g, 0, catalog::demon_wall());
    g.battlefield_find_mut(wall).unwrap().add_counters(CounterType::Stun, 1);
    assert!(attack(&mut g, wall, 1));

    // Searing Soloist's bonus is any red source's: a red creature's combat damage.
    let mut g = pod(2);
    let it = ready(&mut g, 0, catalog::searing_soloist());
    assert!(attack(&mut g, it, 1));
    combat(&mut g);
    assert_eq!(life(&g, 1), 20 - 4);

    // Puppet Master: a token host comes back to nobody's hand, so nothing is offered.
    let mut g = pod(2);
    let maker = enters(&mut g, 0, catalog::spirit_mirror());
    upkeep(&mut g, 0);
    let token = tokens(&g, 0)[0];
    let aura = ready(&mut g, 0, catalog::puppet_master());
    g.battlefield_find_mut(aura).unwrap().attached_to = Some(token);
    flood(&mut g, 0);
    script(&mut g, [yes()]);
    destroy(&mut g, token);
    assert!(in_graveyard(&g, 0, aura));
    assert!(on_board(&g, maker));

    // Wood Elemental's power and toughness are the Forests given up, not counters.
    let mut g = pod(2);
    let woods: Vec<_> = (0..3).map(|_| ready(&mut g, 0, catalog::forest())).collect();
    script(&mut g, [DecisionAnswer::Cards(woods)]);
    let it = cast(&mut g, catalog::wood_elemental(), &[]);
    assert_eq!(pt(&g, it), (3, 3));
    assert_eq!(count(&g, it, CounterType::PlusOnePlusOne), 0);

    // Flowstone Flood's buyback takes 3 life and a card at random.
    let def = catalog::flowstone_flood();
    assert_eq!(def.buyback_additional_cost.len(), 2);
}

/// Urborg Panther fetches the Spirit of the Night for itself and its two named friends.
#[test]
fn urborg_panther_calls_the_spirit_of_the_night() {
    let mut g = pod(2);
    let panther = ready(&mut g, 0, catalog::urborg_panther());
    on_top(&mut g, 0, catalog::spirit_of_the_night());
    ready(&mut g, 0, catalog::feral_shadow());
    assert!(!activate(&mut g.clone(), panther, 1, &[]), "no Breathstealer");
    ready(&mut g, 0, catalog::breathstealer());
    assert!(activate(&mut g, panther, 1, &[]));
    assert_eq!(named(&g, "Spirit of the Night"), 1);
    assert_eq!(g.battlefield.iter().filter(|c| c.controller == 0).count(), 1);
}

/// Kaito on his own turn is a creature and no planeswalker (ruling): damage takes no loyalty, and
/// his loyalty abilities still work.
#[test]
fn kaito_stops_being_a_planeswalker_on_his_turn() {
    use crabomination::card::CardType;
    let mut g = pod(2);
    let kaito = enters(&mut g, 0, catalog::kaito_bane_of_nightmares());
    let is = |g: &GameState, t: CardType| g.computed_permanent(kaito).unwrap().card_types().contains(&t);
    assert!(is(&g, CardType::Creature) && !is(&g, CardType::Planeswalker));
    resolve(&mut g, &Effect::DealDamage { to: Selector::This, amount: Value::ONE }, kaito, 0);
    assert_eq!(count(&g, kaito, CounterType::Loyalty), 4);
    g.priority.player_with_priority = 0;
    g.perform_action(crabomination::game::GameAction::ActivateLoyaltyAbility {
        card_id: kaito,
        ability_index: 0,
        target: None,
        x_value: None,
    })
    .unwrap();
    drain_stack(&mut g);
    assert_eq!(count(&g, kaito, CounterType::Loyalty), 5);
    g.active_player_idx = 1;
    assert!(is(&g, CardType::Planeswalker) && !is(&g, CardType::Creature));
}

/// Reflector Mage's lock is the creature's owner's alone (Commander has other opponents).
#[test]
fn reflector_mage_locks_the_owner() {
    let mut g = pod(3);
    let victim = ready(&mut g, 1, bear());
    let mage = cast(&mut g, catalog::reflector_mage(), &[]);
    assert!(on_board(&g, mage) && in_hand(&g, 1, victim));
    let recast = |seat: usize| {
        let mut g = g.clone();
        g.active_player_idx = seat;
        g.priority.player_with_priority = seat;
        let id = hand(&mut g, seat, bear());
        flood(&mut g, seat);
        g.perform_action(crabomination::game::GameAction::CastSpell {
            card_id: id,
            target: None,
            additional_targets: vec![],
            mode: None,
            x_value: None,
        })
        .is_ok()
    };
    assert!(!recast(1));
    assert!(recast(2));
}

/// "Choose 2, 3, or 4 at random" rolls no die (CR 706).
#[test]
fn haktos_rolls_no_die() {
    let mut g = pod(2);
    let it = enters(&mut g, 0, catalog::haktos_the_unscarred());
    let shields = g.computed_permanent(it).unwrap().keywords().iter().filter(|k| matches!(k, Keyword::ProtectionFromManaValueExcept(2..=4))).count();
    assert_eq!(shields, 1);
}

/// "For each attacking creature", whoever each of them attacks, once.
#[test]
fn orims_prayer_counts_the_whole_attack() {
    let mut g = pod(3);
    ready(&mut g, 1, catalog::orims_prayer());
    let team: Vec<_> = [1, 1, 2].iter().map(|seat| (ready(&mut g, 0, bear()), *seat)).collect();
    assert!(attack_all(&mut g, &team));
    drain_stack(&mut g);
    assert_eq!(life(&g, 1), 20 + 3);
}

/// "A creature card and/or a land card" at X = 5 too: never two creatures.
#[test]
fn green_suns_twilight_takes_one_of_each() {
    let mut g = pod(2);
    for _ in 0..3 {
        on_top(&mut g, 0, bear());
    }
    let id = hand(&mut g, 0, catalog::green_suns_twilight());
    assert!(cast_x(&mut g, id, &[], Some(5), None));
    assert_eq!(named(&g, "Grizzly Bears"), 1);
    assert_eq!(named(&g, "Island"), 1);
}

/// Turning a creature face up isn't one entering face down.
#[test]
fn tunnel_tipster_wants_an_arrival() {
    for (entered, turned) in [(false, true), (true, false)] {
        let mut g = pod(2);
        let mole = ready(&mut g, 0, catalog::tunnel_tipster());
        g.players[0].face_down_entered_this_turn = entered;
        g.players[0].face_down_activity_this_turn = entered || turned;
        end_step(&mut g, 0);
        assert_eq!(count(&g, mole, CounterType::PlusOnePlusOne), u32::from(entered));
    }
}

/// "All Auras attached to it" leaves the Equipment behind, and the other way round.
#[test]
fn a_strip_takes_the_attachment_it_names() {
    type Def = fn() -> CardDefinition;
    for (spell, auras_go) in
        [(catalog::hubris as Def, true), (catalog::blastfire_bolt, false), (catalog::silence_the_believers, true)]
    {
        let mut g = pod(2);
        let host = ready(&mut g, 1, bear());
        let (aura, blade) = (ready(&mut g, 1, catalog::holy_strength()), ready(&mut g, 1, catalog::bonesplitter()));
        for a in [aura, blade] {
            g.battlefield_find_mut(a).unwrap().attached_to = Some(host);
        }
        cast(&mut g, spell(), &[perm(host)]);
        // An Aura with its host gone goes to the graveyard anyway: read where it went.
        assert_eq!(on_board(&g, blade), auras_go, "{}", spell().name);
        assert_eq!(in_graveyard(&g, 1, aura), !auras_go, "{}", spell().name);
    }
}

/// Damage "dealt by it": the enchanted creature, the exiled card, the destroyed artifact, the Torch.
#[test]
fn it_deals_the_damage() {
    let mut g = pod(2);
    let host = ready(&mut g, 0, catalog::vampire_nighthawk());
    let aura = ready(&mut g, 0, catalog::extra_arms());
    g.battlefield_find_mut(aura).unwrap().attached_to = Some(host);
    script(&mut g, [DecisionAnswer::Target(Target::Player(1))]);
    assert!(attack(&mut g, host, 1));
    drain_stack(&mut g);
    assert_eq!(life(&g, 0), 22, "the Nighthawk's lifelink");

    let mut g = pod(2);
    let host = ready(&mut g, 0, catalog::vampire_nighthawk());
    let torch = ready(&mut g, 0, catalog::blazing_torch());
    g.battlefield_find_mut(torch).unwrap().attached_to = Some(host);
    let foe = ready(&mut g, 1, catalog::giant_spider());
    assert!(activate(&mut g, host, 0, &[perm(foe)]));
    assert_eq!(life(&g, 0), 20, "no lifelink of the bearer's");
    assert_eq!(g.battlefield_find(foe).unwrap().damage, 2);
}

/// "That dealt damage this turn" is the dealer, and "destroy that creature" the one it hit.
#[test]
fn the_dealer_and_the_dealt() {
    let mut g = pod(2);
    let (mine, theirs) = (ready(&mut g, 0, catalog::giant_spider()), ready(&mut g, 1, catalog::wall_of_stone()));
    assert!(attack(&mut g, mine, 1));
    assert!(block(&mut g, &[(theirs, mine)]));
    combat(&mut g);
    assert!(legal(&g, catalog::avenging_arrow(), &[perm(mine)]));
    assert!(!legal(&g, catalog::avenging_arrow(), &[perm(theirs)]), "a 0-power Wall dealt none");

    let mut g = pod(2);
    let snake = ready(&mut g, 0, catalog::voracious_cobra());
    let wall = ready(&mut g, 1, catalog::wall_of_stone());
    assert!(attack(&mut g, snake, 1));
    assert!(block(&mut g, &[(wall, snake)]));
    combat(&mut g);
    assert!(in_graveyard(&g, 1, wall));
}

/// "If a creature would die this turn, exile it instead" binds one that comes later (CR 614.1a).
#[test]
fn cr_614_1a_a_turn_long_exile_hears_later_arrivals() {
    let mut g = pod(2);
    cast(&mut g, catalog::flaying_tendrils(), &[]);
    let late = ready(&mut g, 1, bear());
    destroy(&mut g, late);
    assert!(exiled(&g, late));

    let mut g = pod(2);
    cast(&mut g, catalog::malicious_eclipse(), &[]);
    let (mine, theirs) = (ready(&mut g, 0, bear()), ready(&mut g, 1, bear()));
    destroy(&mut g, mine);
    destroy(&mut g, theirs);
    assert!(in_graveyard(&g, 0, mine), "an opponent's only");
    assert!(exiled(&g, theirs));
}

/// "It becomes a 3/5 Soldier creature": no enchantment any more, and at once if it's already due.
#[test]
fn an_opal_that_wakes_is_no_enchantment() {
    use crabomination::card::CardType;
    let mut g = pod(2);
    g.players[0].life = 9;
    let opal = cast(&mut g, catalog::opal_avenger(), &[]);
    g.check_state_based_actions();
    drain_stack(&mut g);
    let c = g.computed_permanent(opal).unwrap();
    assert_eq!((c.power, c.toughness), (3, 5));
    assert_eq!(c.card_types(), &[CardType::Creature]);
}

/// "Mana value X or less", "X target creatures", "discard X land cards", "for each … this way".
#[test]
fn x_means_what_it_says() {
    let mut g = pod(2);
    let (ornithopter, two, four) =
        (ready(&mut g, 1, catalog::ornithopter()), ready(&mut g, 1, bear()), ready(&mut g, 1, catalog::giant_spider()));
    let id = hand(&mut g, 0, catalog::forced_march());
    assert!(cast_x(&mut g, id, &[], Some(2), None));
    assert!(!on_board(&g, ornithopter) && !on_board(&g, two) && on_board(&g, four));

    let mut g = pod(2);
    let mage = ready(&mut g, 0, catalog::hammer_mage());
    hand(&mut g, 0, bear());
    let (cheap, dear) = (ready(&mut g, 1, catalog::ornithopter()), ready(&mut g, 1, catalog::bonesplitter()));
    assert!(activate_x(&mut g, mage, 0, &[], Some(1), None));
    assert!(!on_board(&g, cheap) && !on_board(&g, dear));

    let mut g = pod(2);
    let foes: Vec<_> = (0..2).map(|_| perm(ready(&mut g, 1, bear()))).collect();
    let id = hand(&mut g, 0, catalog::serene_sunset());
    assert!(!cast_x(&mut g.clone(), id, &foes, Some(1), None), "two targets at X = 1");

    let mut g = pod(2);
    let land = ready(&mut g, 1, catalog::island());
    hand(&mut g, 0, bear());
    let id = hand(&mut g, 0, catalog::scorched_earth());
    assert!(!cast_x(&mut g.clone(), id, &[perm(land)], Some(1), None), "a Bear is no land card");
    hand(&mut g, 0, catalog::island());
    assert!(cast_x(&mut g, id, &[perm(land)], Some(1), None));
    assert!(!on_board(&g, land));
}

/// "Untap up to six lands": a person picks which.
#[test]
fn an_untap_up_to_asks_a_person() {
    let mut g = pod(2);
    let lands: Vec<_> = (0..8).map(|_| ready(&mut g, 0, catalog::island())).collect();
    for l in &lands {
        g.battlefield_find_mut(*l).unwrap().tapped = true;
    }
    g.players[0].wants_ui = true;
    g.players[0].manual_mana = true;
    let id = hand(&mut g, 0, catalog::time_spiral());
    flood(&mut g, 0);
    g.perform_action(crabomination::game::GameAction::CastSpell {
        card_id: id,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .unwrap();
    while g.pending_decision.is_none() {
        g.perform_action(crabomination::game::GameAction::PassPriority).unwrap();
    }
    g.perform_action(crabomination::game::GameAction::SubmitDecision(DecisionAnswer::Cards(lands[6..].to_vec()))).unwrap();
    drain_stack(&mut g);
    let up: Vec<_> = lands.iter().filter(|l| !tapped(&g, **l)).copied().collect();
    assert_eq!(up, lands[6..]);
}

/// Small printed facts of eleven cards.
#[test]
fn printed_details_of_short_texts() {
    // Quirion Druid's land is green.
    let mut g = pod(2);
    let druid = ready(&mut g, 0, catalog::quirion_druid());
    let land = ready(&mut g, 0, catalog::island());
    assert!(activate(&mut g, druid, 0, &[perm(land)]));
    assert_eq!(g.computed_permanent(land).unwrap().colors.iter().count(), 1);

    // Winnow draws whatever it aimed at.
    let mut g = pod(2);
    let lone = ready(&mut g, 1, bear());
    let before = cards(&g, 0);
    cast(&mut g, catalog::winnow(), &[perm(lone)]);
    assert!(on_board(&g, lone));
    assert_eq!(cards(&g, 0), before + 1);

    // Topan Ascetic may tap itself.
    let mut g = pod(2);
    let monk = ready(&mut g, 0, catalog::topan_ascetic());
    assert!(activate(&mut g, monk, 0, &[]));
    assert!(tapped(&g, monk) && pt(&g, monk) == (3, 3));

    // Savaen Elves and Miracle Worker want an Aura on the right thing.
    let mut g = pod(2);
    let (elf, worker) = (ready(&mut g, 0, catalog::savaen_elves()), ready(&mut g, 0, catalog::miracle_worker()));
    let host = ready(&mut g, 1, bear());
    let aura = ready(&mut g, 1, catalog::holy_strength());
    g.battlefield_find_mut(aura).unwrap().attached_to = Some(host);
    assert!(!activate(&mut g.clone(), elf, 0, &[perm(aura)]));
    assert!(!activate(&mut g.clone(), worker, 0, &[perm(aura)]));
    g.battlefield_find_mut(aura).unwrap().attached_to = Some(elf);
    assert!(activate(&mut g, worker, 0, &[perm(aura)]));

    // Flame Wave burns the creatures of a planeswalker's controller.
    let mut g = pod(2);
    let walker = enters(&mut g, 1, catalog::kaito_bane_of_nightmares());
    let foe = ready(&mut g, 1, bear());
    cast(&mut g, catalog::flame_wave(), &[perm(walker)]);
    assert!(!on_board(&g, foe));

    // Vex asks the spell's controller.
    let mut g = pod(2);
    let theirs = hand(&mut g, 1, bear());
    g.active_player_idx = 1;
    g.priority.player_with_priority = 1;
    flood(&mut g, 1);
    g.perform_action(crabomination::game::GameAction::CastSpell {
        card_id: theirs,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .unwrap();
    script(&mut g, [yes()]);
    let before = cards(&g, 1);
    cast(&mut g, catalog::vex(), &[perm(theirs)]);
    assert!(in_graveyard(&g, 1, theirs));
    assert_eq!(cards(&g, 1), before + 1);

    // Liability is paid by the owner.
    let mut g = pod(3);
    ready(&mut g, 0, catalog::liability());
    let stolen = ready(&mut g, 1, bear());
    g.battlefield_find_mut(stolen).unwrap().controller = 2;
    destroy(&mut g, stolen);
    assert_eq!((life(&g, 1), life(&g, 2)), (19, 20));

    // Caprichrome devours as it enters.
    let mut g = pod(2);
    let snack = ready(&mut g, 0, catalog::ornithopter());
    script(&mut g, [DecisionAnswer::Cards(vec![snack])]);
    let goat = cast(&mut g, catalog::caprichrome(), &[]);
    assert_eq!(pt(&g, goat), (3, 3));

    // Sindbad's nonland is a discard.
    let mut g = pod(2);
    let sailor = ready(&mut g, 0, catalog::sindbad());
    let drawn = on_top(&mut g, 0, bear());
    assert!(activate(&mut g, sailor, 0, &[]));
    assert!(in_graveyard(&g, 0, drawn));
    assert_eq!(g.players[0].cards_discarded_this_turn, 1);
}

/// CR 508.1d — "if this attacks, all creatures you control attack if able" binds the declaration it is in.
#[test]
fn cr_508_1d_viashino_bey_brings_the_team() {
    let mut g = pod(2);
    let bey = ready(&mut g, 0, catalog::viashino_bey());
    let bear = ready(&mut g, 0, bear());
    assert!(!attack(&mut g.clone(), bey, 1), "the Bear is able");
    assert!(attack(&mut g.clone(), bear, 1), "without the Bey nobody else has to");
    assert!(attack_all(&mut g, &[(bey, 1), (bear, 1)]));
}

/// Cannibalize: which of the two goes is chosen as it resolves.
#[test]
fn cannibalize_picks_on_resolution() {
    let mut g = pod(2);
    let (a, b) = (ready(&mut g, 0, bear()), ready(&mut g, 0, bear()));
    script(&mut g, [DecisionAnswer::Cards(vec![b])]);
    cast(&mut g, catalog::cannibalize(), &[perm(a), perm(b)]);
    assert!(exiled(&g, b));
    assert_eq!(count(&g, a, CounterType::PlusOnePlusOne), 2);
}

/// "Unless you pay its mana cost": the artifact's coloured pips, not its mana value.
#[test]
fn disruption_aura_bills_the_mana_cost() {
    for blue in [false, true] {
        let mut g = pod(2);
        let host = ready(&mut g, 1, catalog::ethersworn_canonist());
        let aura = ready(&mut g, 0, catalog::disruption_aura());
        g.battlefield_find_mut(aura).unwrap().attached_to = Some(host);
        g.players[1].mana_pool.add_colorless(1);
        g.players[1].mana_pool.add(if blue { crabomination::mana::Color::White } else { crabomination::mana::Color::Red }, 1);
        script(&mut g, [yes()]);
        upkeep(&mut g, 1);
        assert_eq!(on_board(&g, host), blue);
    }
}
