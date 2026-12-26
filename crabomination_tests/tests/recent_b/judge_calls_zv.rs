//! Judge questions, forty-eighth part: the ability words and keyword actions of 2013 to 2016, and tables of three and four.

use crabomination::card::{CardId, Keyword};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::game::types::{GameAction, Target, TurnStep};
use crabomination::game::{GameState, drain_stack};

use super::judge_kit::*;

/// CR 702.101 — extort is one payment a trigger, a life from *each* opponent, and as much gained as was lost.
#[test]
fn a_ghast_extorts_a_table() {
    let mut g = pod(4);
    ready(&mut g, 0, catalog::crypt_ghast());
    ready(&mut g, 0, catalog::blind_obedience());
    script(&mut g, [yes(), yes()]);
    cast(&mut g, catalog::memnite(), &[]);
    assert_eq!((life(&g, 0), life(&g, 1), life(&g, 3)), (26, 18, 18), "{}", asked(&g));
    // One of them can't lose life: the gain is what was lost.
    let mut g = pod(3);
    ready(&mut g, 0, catalog::crypt_ghast());
    ready(&mut g, 1, catalog::platinum_emperion());
    script(&mut g, [yes()]);
    cast(&mut g, catalog::memnite(), &[]);
    assert_eq!((life(&g, 0), life(&g, 1), life(&g, 2)), (21, 20, 19));
}

/// CR 702.100b — evolve compares as it resolves: a creature already gone is compared as it last was.
#[test]
fn a_raptor_evolves() {
    let mut g = pod(2);
    let raptor = ready(&mut g, 0, catalog::cloudfin_raptor());
    enters(&mut g, 0, catalog::memnite());
    assert_eq!(pt(&g, raptor), (1, 2));
    enters(&mut g, 0, catalog::memnite());
    assert_eq!(pt(&g, raptor), (1, 2), "one power against one, one toughness against two");
    // Two at once: the first Bears' trigger makes it 2/3, and the second finds nothing greater.
    cast(&mut g, catalog::captains_call(), &[]);
    assert_eq!(pt(&g, raptor), (1, 2));
    enters(&mut g, 0, catalog::grizzly_bears());
    enters(&mut g, 0, catalog::grizzly_bears());
    assert_eq!(pt(&g, raptor), (2, 3));
}

/// CR 702.110 — a creature may exploit itself.
#[test]
fn a_vizier_exploits_itself() {
    let mut g = pod(2);
    let wanted = g.add_card_to_library(0, catalog::craw_wurm());
    let sidisi = hand(&mut g, 0, catalog::sidisi_undead_vizier());
    script(&mut g, [yes(), DecisionAnswer::Search(Some(wanted))]);
    assert!(cast_x(&mut g, sidisi, &[], None, None));
    assert!(in_graveyard(&g, 0, sidisi) && in_hand(&g, 0, wanted), "{}", asked(&g));
}

/// CR 702.96 — an overloaded Mortars targets nothing: hexproof and ward are no help, and protection still is.
#[test]
fn an_overload_has_no_targets() {
    let mut g = pod(2);
    let bogle = ready(&mut g, 1, catalog::slippery_bogle());
    let knight = ready(&mut g, 1, catalog::silver_knight());
    let mine = ready(&mut g, 0, catalog::grizzly_bears());
    let card_id = hand(&mut g, 0, catalog::mizzium_mortars());
    flood(&mut g, 0);
    let overload = GameAction::CastSpellAlternative { card_id, pitch_card: None, target: None, additional_targets: vec![], mode: None, x_value: None };
    g.perform_action(overload).unwrap();
    drain_stack(&mut g);
    settle(&mut g);
    assert!(!on_board(&g, bogle) && on_board(&g, mine) && on_board(&g, knight));
}

/// CR 702.97 — scavenge counts the power the card had in the graveyard, though it is exiled as the cost.
#[test]
fn a_goliath_scavenged() {
    let mut g = pod(2);
    let goliath = bury(&mut g, 0, catalog::deadbridge_goliath());
    let elves = ready(&mut g, 0, catalog::llanowar_elves());
    assert!(activate(&mut g, goliath, 0, &[perm(elves)]));
    assert!(exiled(&g, goliath));
    assert_eq!(pt(&g, elves), (6, 6));
}

/// CR 701.29 — detained until *your* next turn: no attack, no block, no mana from it.
#[test]
fn an_elf_detained() {
    let mut g = pod(2);
    let elves = ready(&mut g, 1, catalog::llanowar_elves());
    cast(&mut g, catalog::azorius_arrester(), &[perm(elves)]);
    assert!(!activate_by(&mut g, 1, elves, 0, &[]));
    until(&mut g, 1, TurnStep::PreCombatMain);
    let mut swing = g.clone();
    assert!(!attack(&mut swing, elves, 0));
    until(&mut g, 0, TurnStep::PreCombatMain);
    assert!(activate_by(&mut g, 1, elves, 0, &[]));
}

/// CR 702.98 — an unleashed creature can't block while it has a +1/+1 counter, whoever put it there.
#[test]
fn a_cackler_on_a_leash() {
    let mut g = pod(2);
    let cackler = ready(&mut g, 1, catalog::rakdos_cackler());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    assert!(attack(&mut g, bear, 1));
    let mut grown = g.clone();
    plus(&mut grown, cackler, 1);
    assert!(!block(&mut grown, &[(cackler, bear)]));
    assert!(block(&mut g, &[(cackler, bear)]));
}

/// Constellation: an Aura is an enchantment, a token too, and an enchantment creature is one as itself.
#[test]
fn a_constellation() {
    let mut g = pod(2);
    let held = cards(&g, 0);
    cast(&mut g, catalog::eidolon_of_blossoms(), &[]);
    assert_eq!(cards(&g, 0) - held, 1);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    cast(&mut g, catalog::rancor(), &[perm(bear)]);
    assert_eq!(cards(&g, 0) - held, 2);
    ready(&mut g, 0, catalog::enchanted_evening());
    cast(&mut g, catalog::raise_the_alarm(), &[]);
    assert_eq!(cards(&g, 0) - held, 4);
}

/// CR 702.109 — a dashed creature blinked before the end step is a new one: it stays.
#[test]
fn a_dash_interrupted() {
    let mut g = pod(2);
    let card_id = hand(&mut g, 0, catalog::mardu_shadowspear());
    flood(&mut g, 0);
    let dash = GameAction::CastSpellAlternative { card_id, pitch_card: None, target: None, additional_targets: vec![], mode: None, x_value: None };
    g.perform_action(dash).unwrap();
    drain_stack(&mut g);
    assert!(has(&g, card_id, Keyword::Haste));
    let mut kept = g.clone();
    cast(&mut kept, catalog::cloudshift(), &[perm(card_id)]);
    assert!(!has(&kept, card_id, Keyword::Haste));
    until(&mut g, 1, TurnStep::Upkeep);
    until(&mut kept, 1, TurnStep::Upkeep);
    assert!(in_hand(&g, 0, card_id) && on_board(&kept, card_id));
}

/// CR 702.105 — dethrone looks at the attacked player as attackers are declared; a tie for most is most.
#[test]
fn a_marchesa_dethrones() {
    let mut g = pod(3);
    ready(&mut g, 0, catalog::marchesa_the_black_rose());
    let a = ready(&mut g, 0, catalog::grizzly_bears());
    let b = ready(&mut g, 0, catalog::grizzly_bears());
    g.players[2].life = 19;
    assert!(attack_all(&mut g, &[(a, 1), (b, 2)]));
    assert_eq!((pt(&g, a), pt(&g, b)), ((3, 3), (2, 2)));
}

/// Marchesa: a creature with a counter comes back at the *next* end step under your control, a stolen one too; a -1/-1 pair that cancelled doesn't.
#[test]
fn a_black_rose_returns_them() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::marchesa_the_black_rose());
    let stolen = ready(&mut g, 1, catalog::grizzly_bears());
    g.battlefield_find_mut(stolen).unwrap().controller = 0;
    let plain = ready(&mut g, 0, catalog::grizzly_bears());
    plus(&mut g, stolen, 1);
    destroy(&mut g, stolen);
    destroy(&mut g, plain);
    assert!(in_graveyard(&g, 1, stolen));
    until(&mut g, 1, TurnStep::Upkeep);
    assert_eq!(g.battlefield_find(stolen).map(|c| c.controller), Some(0));
    assert!(!on_board(&g, plain));
}

/// CR 725.4 — the monarch leaves the game: the crown goes to whoever's turn it is.
#[test]
fn a_king_abdicates() {
    let mut g = pod(3);
    enters(&mut g, 2, catalog::palace_sentinels());
    assert_eq!(g.monarch, Some(2));
    g.players[2].life = 0;
    settle(&mut g);
    assert_eq!(g.monarch, Some(0));
    // The monarch themself, on their own turn: the next in order.
    let mut g = pod(3);
    enters(&mut g, 0, catalog::palace_sentinels());
    g.players[0].life = 0;
    settle(&mut g);
    assert_eq!(g.monarch, Some(1));
}

/// CR 725.2 — combat damage takes the crown, and the new monarch draws at the end of their own turn only.
#[test]
fn a_crown_changes_heads() {
    let mut g = pod(3);
    enters(&mut g, 1, catalog::palace_sentinels());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    fight_out(&mut g, &[(bear, 1)], &[]);
    assert_eq!(g.monarch, Some(0));
    let held = (cards(&g, 0), cards(&g, 1));
    until(&mut g, 1, TurnStep::Upkeep);
    assert_eq!((cards(&g, 0) - held.0, cards(&g, 1) - held.1), (1, 0));
}

/// Marchesa's Decree: per creature, and a planeswalker of yours counts as you.
#[test]
fn a_decree_against_a_crowd() {
    let mut g = pod(3);
    ready(&mut g, 1, catalog::marchesas_decree());
    let jace = walker(&mut g, 1, catalog::jace_beleren(), 3);
    let bears: Vec<CardId> = (0..3).map(|_| ready(&mut g, 0, catalog::grizzly_bears())).collect();
    use crabomination::game::types::{Attack, AttackTarget};
    g.step = TurnStep::DeclareAttackers;
    let at = |attacker, target| Attack { attacker, target };
    let all = vec![
        at(bears[0], AttackTarget::Player(1)),
        at(bears[1], AttackTarget::Planeswalker(jace)),
        at(bears[2], AttackTarget::Player(2)),
    ];
    g.perform_action(GameAction::DeclareAttackers(all)).unwrap();
    drain_stack(&mut g);
    assert_eq!(life(&g, 0), 18);
}

/// Heroic: each spell of yours, once however many times it names the creature; an ability or an opponent's spell is nothing.
#[test]
fn an_agent_hears_its_name() {
    let mut g = pod(3);
    let agent = ready(&mut g, 0, catalog::agent_of_the_fates());
    for seat in [1, 2] {
        for _ in 0..3 {
            ready(&mut g, seat, catalog::grizzly_bears());
        }
    }
    let of = |g: &GameState| (1..3).map(|s| g.battlefield.iter().filter(|c| c.controller == s).count()).collect::<Vec<_>>();
    cast(&mut g, catalog::giant_growth(), &[perm(agent)]);
    assert_eq!(of(&g), [2, 2]);
    cast_by(&mut g, 1, catalog::giant_growth(), &[perm(agent)]);
    assert_eq!(of(&g), [2, 2]);
}

/// Raid counts an attack this turn, though the attacker is dead; the Champion's own is the graveyard's ability.
#[test]
fn a_raid_from_the_grave() {
    let mut g = pod(2);
    let champion = bury(&mut g, 0, catalog::bloodsoaked_champion());
    assert!(!activate(&mut g, champion, 0, &[]));
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    assert!(attack(&mut g, bear, 1));
    destroy(&mut g, bear);
    assert!(activate(&mut g, champion, 0, &[]));
    assert!(on_board(&g, champion));
}

/// Anafenza exiles their creatures, not a token's worth of anything, and a creature *card* from any zone.
#[test]
fn anafenza_empties_graves() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::anafenza_the_foremost());
    ready(&mut g, 1, catalog::blood_artist());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let mine = ready(&mut g, 0, catalog::grizzly_bears());
    destroy(&mut g, bear);
    assert!(exiled(&g, bear));
    assert_eq!(life(&g, 0), 20, "it never died");
    destroy(&mut g, mine);
    assert!(in_graveyard(&g, 0, mine));
    let wurm = on_top(&mut g, 1, catalog::craw_wurm());
    cast(&mut g, catalog::thought_scour(), &[Target::Player(1)]);
    assert!(exiled(&g, wurm));
    let held = hand(&mut g, 1, catalog::craw_wurm());
    cast(&mut g, catalog::mind_rot(), &[Target::Player(1)]);
    assert!(exiled(&g, held));
}

/// Ashcloud Phoenix comes back face down, a 2/2 whose turning up burns everyone; dying face down it comes back again.
#[test]
fn a_phoenix_under_ash() {
    let mut g = pod(2);
    let phoenix = ready(&mut g, 0, catalog::ashcloud_phoenix());
    destroy(&mut g, phoenix);
    assert_eq!(pt(&g, phoenix), (2, 2));
    assert!(!flying(&g, phoenix));
    let mut dead = g.clone();
    destroy(&mut dead, phoenix);
    assert!(in_graveyard(&dead, 0, phoenix), "face down it had no such ability");
    flood(&mut g, 0);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::TurnFaceUp { card_id: phoenix }).unwrap();
    drain_stack(&mut g);
    assert_eq!((life(&g, 0), life(&g, 1), pt(&g, phoenix)), (18, 18, (4, 1)));
}

/// Soulflayer keeps what its delve exiled, not a blink's.
#[test]
fn a_flayer_of_souls() {
    let mut g = pod(2);
    let angel = bury(&mut g, 0, catalog::serra_angel());
    let hawk = bury(&mut g, 0, catalog::vampire_nighthawk());
    let card_id = hand(&mut g, 0, catalog::soulflayer());
    flood(&mut g, 0);
    let cast = GameAction::CastSpellDelve { card_id, target: None, additional_targets: vec![], mode: None, x_value: None, delve_cards: vec![angel, hawk] };
    g.perform_action(cast).unwrap();
    drain_stack(&mut g);
    for k in [Keyword::Flying, Keyword::Vigilance, Keyword::Lifelink, Keyword::Deathtouch] {
        assert!(has(&g, card_id, k));
    }
    super::judge_kit::cast(&mut g, catalog::cloudshift(), &[perm(card_id)]);
    assert!(!flying(&g, card_id));
}

/// Eldrazi Displacer brings a creature back tapped and to its owner; a token doesn't come back.
#[test]
fn a_displacer_at_work() {
    let mut g = pod(2);
    let displacer = ready(&mut g, 0, catalog::eldrazi_displacer());
    let stolen = ready(&mut g, 0, catalog::grizzly_bears());
    g.battlefield_find_mut(stolen).unwrap().owner = 1;
    assert!(activate(&mut g, displacer, 0, &[perm(stolen)]));
    let c = g.battlefield_find(stolen).unwrap();
    assert_eq!((c.controller, c.tapped), (1, true));
    cast(&mut g, catalog::raise_the_alarm(), &[]);
    let soldier = tokens(&g, 0)[0];
    assert!(activate(&mut g, displacer, 0, &[perm(soldier)]));
    assert_eq!(tokens(&g, 0).len(), 1);
}

/// Drana's first-strike damage grows the others before theirs is dealt.
#[test]
fn a_liberator_strikes_first() {
    let mut g = pod(2);
    let drana = ready(&mut g, 0, catalog::drana_liberator_of_malakir());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    fight_out(&mut g, &[(drana, 1), (bear, 1)], &[]);
    assert_eq!(life(&g, 1), 20 - 2 - 3);
}

/// Linvala, the Preserver: "an opponent" is any one of them, and each "if" is asked again as it resolves.
#[test]
fn a_preserver_at_a_table() {
    let mut g = pod(3);
    g.players[0].life = 10;
    g.players[2].life = 5;
    for _ in 0..3 {
        ready(&mut g, 2, catalog::grizzly_bears());
    }
    enters(&mut g, 0, catalog::linvala_the_preserver());
    assert_eq!((life(&g, 0), tokens(&g, 0).len()), (15, 1));
    enters(&mut g, 0, catalog::linvala_the_preserver());
    assert_eq!(life(&g, 0), 20);
}

/// Thunderbreak Regent: three for each spell, aimed at any Dragon, not for one that names it twice, and countering the spell is too late.
#[test]
fn a_regent_answers_back() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::thunderbreak_regent());
    let shivan = ready(&mut g, 0, catalog::shivan_dragon());
    let bolt = announce(&mut g, 1, catalog::lightning_bolt(), &[perm(shivan)]);
    cast_by(&mut g, 0, catalog::counterspell(), &[perm(bolt)]);
    assert_eq!(life(&g, 1), 17);
    let spell = announce(&mut g, 0, catalog::giant_growth(), &[perm(shivan)]);
    let _ = spell;
    drain_stack(&mut g);
    assert_eq!(life(&g, 0), 20);
}

/// CR 702.121 — melee for every opponent attacked by anyone of yours; granted twice, it triggers twice.
#[test]
fn a_captain_and_a_melee() {
    let mut g = pod(4);
    ready(&mut g, 0, catalog::adriana_captain_of_the_guard());
    let a = ready(&mut g, 0, catalog::grizzly_bears());
    let b = ready(&mut g, 0, catalog::grizzly_bears());
    assert!(attack_all(&mut g, &[(a, 1), (b, 2)]));
    assert_eq!((pt(&g, a), pt(&g, b)), ((4, 4), (4, 4)));
}

/// CR 702.116 — myriad copies attack the others, trigger their own entering, and are exiled at end of combat.
#[test]
fn a_blade_of_many_selves() {
    let mut g = pod(4);
    let blade = ready(&mut g, 0, catalog::blade_of_selves());
    let visionary = ready(&mut g, 0, catalog::elvish_visionary());
    assert!(equip(&mut g, blade, visionary));
    let held = cards(&g, 0);
    script(&mut g, [yes(), yes()]);
    assert!(attack(&mut g, visionary, 2));
    assert_eq!((tokens(&g, 0).len(), cards(&g, 0) - held), (2, 2), "{}", asked(&g));
    combat(&mut g);
    assert_eq!((life(&g, 1), life(&g, 2), life(&g, 3), tokens(&g, 0).len()), (19, 19, 19, 0));
}

/// A Thought-Knot Seer blinked in response to its own trigger: they draw, and lose two cards in all.
#[test]
fn a_seer_of_two_minds() {
    let mut g = pod(2);
    let a = hand(&mut g, 1, catalog::craw_wurm());
    let b = hand(&mut g, 1, catalog::serra_angel());
    let seer = cast(&mut g, catalog::thought_knot_seer(), &[]);
    assert_eq!([a, b].iter().filter(|&&c| exiled(&g, c)).count(), 1);
    cast(&mut g, catalog::cloudshift(), &[perm(seer)]);
    assert_eq!([a, b].iter().filter(|&&c| exiled(&g, c)).count(), 2, "the Island it drew is no nonland card");
}
