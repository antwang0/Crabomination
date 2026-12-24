//! The most-seated cards read against their printed text (two-hundred-twenty-first).

use crabomination::card::{CardDefinition, CardId, CounterType, CreatureType, Keyword};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::effect::{Duration, Effect, PlayerRef, Selector, Value, ZoneDest};
use crabomination::game::types::{AttackTarget, TurnStep};
use crabomination::game::{GameState, Target, drain_stack};

use super::cmdr_kit::*;

fn bear() -> CardDefinition {
    catalog::grizzly_bears()
}

fn with(mut def: CardDefinition, k: Keyword) -> CardDefinition {
    def.keywords.push(k);
    def
}

fn at(id: CardId) -> Selector {
    Selector::ExactObjects(vec![id])
}

fn steal(g: &mut GameState, id: CardId, seat: usize) {
    resolve(g, &Effect::GainControl { what: at(id), to: None, duration: Duration::Permanent }, id, seat);
}

fn controller(g: &GameState, id: CardId) -> usize {
    g.battlefield_find(id).unwrap().controller
}

// ── Whose, and whose control ────────────────────────────────────────────────

/// CR 603.10a — a stolen creature that dies was its thief's: "another creature you control dies" is the thief's to hear;
/// Athreos asks who owned it.
#[test]
fn cr_603_10a_a_stolen_creature_dies_under_its_thief() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::the_meathook_massacre());
    ready(&mut g, 1, catalog::the_meathook_massacre());
    let theirs = ready(&mut g, 1, bear());
    steal(&mut g, theirs, 0);
    destroy(&mut g, theirs);
    // "Whenever a creature you control dies, each opponent loses 1 life": seat 0's. "…an opponent controls dies, you gain 1".
    assert_eq!((life(&g, 0), life(&g, 1)), (20, 20));

    let mut g = pod(2);
    let teysa = ready(&mut g, 0, catalog::garna_bloodfist_of_keld());
    let theirs = ready(&mut g, 1, bear());
    steal(&mut g, theirs, 0);
    destroy(&mut g, theirs);
    assert!(on_board(&g, teysa));
    assert_eq!(life(&g, 1), 19, "seat 0 controlled it as it died");
}

/// "Return … transformed under its owner's control": a thief's activation gives it back.
#[test]
fn a_flipped_praetor_goes_home() {
    let mut g = pod(2);
    let jin = ready(&mut g, 1, catalog::jin_gitaxias());
    steal(&mut g, jin, 0);
    for _ in 0..7 {
        hand(&mut g, 0, bear());
    }
    assert!(activate(&mut g, jin, 0, &[]));
    assert_eq!(controller(&g, jin), 1);
}

/// Guardian Beast keeps other players from gaining control of your artifacts, while it is untapped.
#[test]
fn guardian_beast_holds_on() {
    let mut g = pod(2);
    let beast = ready(&mut g, 1, catalog::guardian_beast());
    let ring = ready(&mut g, 1, catalog::sol_ring());
    let thopter = ready(&mut g, 1, catalog::ornithopter());
    steal(&mut g, ring, 0);
    steal(&mut g, thopter, 0);
    assert_eq!((controller(&g, ring), controller(&g, thopter)), (1, 0));
    g.battlefield_find_mut(beast).unwrap().tapped = true;
    steal(&mut g, ring, 0);
    assert_eq!(controller(&g, ring), 0);
}

/// "Your commander" is one you own.
#[test]
fn a_stolen_commander_is_not_yours() {
    let mut g = edh(2);
    ready(&mut g, 0, catalog::archivist_of_gondor());
    let theirs = ready(&mut g, 1, bear());
    g.players[1].commanders.push(theirs);
    steal(&mut g, theirs, 0);
    g.battlefield_find_mut(theirs).unwrap().summoning_sick = false;
    assert!(attack(&mut g, theirs, 1));
    combat(&mut g);
    assert_eq!(g.monarch, None);
}

/// Akroan Horse enters under you, then goes to an opponent.
#[test]
fn the_horse_is_given() {
    let mut g = pod(2);
    let horse = enters(&mut g, 0, catalog::akroan_horse());
    assert_eq!(controller(&g, horse), 1);
}

/// Brass Herald pumps the chosen type for everyone; Oviya tramples for whoever attacks your opponents.
#[test]
fn everyones_creatures() {
    let mut g = pod(3);
    let theirs = ready(&mut g, 1, bear());
    script(&mut g, [DecisionAnswer::CreatureType(CreatureType::Bear)]);
    enters(&mut g, 0, catalog::brass_herald());
    assert_eq!(pt(&g, theirs), (3, 3));

    let mut g = pod(3);
    ready(&mut g, 1, catalog::oviya_automech_artisan());
    let (at_her, away) = (ready(&mut g, 0, bear()), ready(&mut g, 0, bear()));
    assert!(attack_all(&mut g, &[(at_her, 1), (away, 2)]));
    assert_eq!((has(&g, at_her, Keyword::Trample), has(&g, away, Keyword::Trample)), (false, true));
}

// ── The dealer of the damage ────────────────────────────────────────────────

/// Ram Through and Chocobo Kick: the creature deals it, so its lifelink and deathtouch come along.
#[test]
fn the_creature_deals_the_damage() {
    for spell in [catalog::ram_through(), catalog::chocobo_kick()] {
        let mut g = pod(2);
        let mine = ready(&mut g, 0, with(with(bear(), Keyword::Lifelink), Keyword::Deathtouch));
        let ox = ready(&mut g, 1, catalog::colossal_dreadmaw());
        cast(&mut g, spell, &[perm(mine), perm(ox)]);
        assert_eq!(life(&g, 0), 22);
        assert!(!on_board(&g, ox));
    }
}

/// Artist's Talent, level 3: noncombat damage only, and to permanents too.
#[test]
fn artists_talent_is_no_combat_trick() {
    let mut g = pod(2);
    let talent = ready(&mut g, 0, catalog::artists_talent());
    g.battlefield_find_mut(talent).unwrap().class_level = 3;
    let mine = ready(&mut g, 0, bear());
    let ox = ready(&mut g, 1, catalog::colossal_dreadmaw());
    resolve(&mut g, &Effect::DealDamage { to: at(ox), amount: Value::ONE }, mine, 0);
    assert_eq!(g.battlefield_find(ox).unwrap().damage, 3);
    assert!(attack(&mut g, mine, 1));
    combat(&mut g);
    assert_eq!(life(&g, 1), 18);
}

/// Goblin Bomb goes off once: the sacrifice is part of the cost.
#[test]
fn goblin_bomb_is_spent() {
    let mut g = pod(2);
    let bomb = ready(&mut g, 0, catalog::goblin_bomb());
    g.battlefield_find_mut(bomb).unwrap().add_counters(CounterType::Fuse, 5);
    assert!(activate(&mut g, bomb, 0, &[Target::Player(1)]));
    assert!(!on_board(&g, bomb));
}

/// Palace Siege's Dragons gain 2, however many lose 2.
#[test]
fn palace_siege_gains_two() {
    let mut g = pod(4);
    script(&mut g, [DecisionAnswer::Mode(1)]);
    enters(&mut g, 0, catalog::palace_siege());
    upkeep(&mut g, 0);
    assert_eq!([life(&g, 0), life(&g, 1), life(&g, 3)], [22, 18, 18]);
}

// ── Attacking as though ─────────────────────────────────────────────────────

/// Instill Energy: the creature may attack, and it still has no haste to tap with.
#[test]
fn instill_energy_is_not_haste() {
    let mut g = pod(2);
    let elf = ready(&mut g, 0, catalog::llanowar_elves());
    g.battlefield_find_mut(elf).unwrap().summoning_sick = true;
    let aura = cast(&mut g, catalog::instill_energy(), &[perm(elf)]);
    assert!(on_board(&g, aura) && !has(&g, elf, Keyword::Haste));
    assert!(!activate(&mut g.clone(), elf, 0, &[]));
    assert!(attack(&mut g, elf, 1));
}

// ── Once a turn, counted from the turn's start ──────────────────────────────

/// "For the first time each turn" counts what happened before the listener came.
#[test]
fn the_first_time_is_the_turns() {
    let mut g = pod(2);
    let gain = crabomination::effect::shortcut::gain_life(1);
    let src = ready(&mut g, 0, bear());
    resolve(&mut g, &gain, src, 0);
    let bond = ready(&mut g, 0, catalog::cleric_of_lifes_bond());
    let cat = ready(&mut g, 0, catalog::cat_collector());
    resolve(&mut g, &gain, src, 0);
    assert_eq!(count(&g, bond, CounterType::PlusOnePlusOne), 0);
    assert!(on_board(&g, cat) && tokens(&g, 0).is_empty());

    let mut g = pod(2);
    cast(&mut g, catalog::opt(), &[]);
    let fish = ready(&mut g, 0, catalog::aquatic_alchemist());
    cast(&mut g, catalog::opt(), &[]);
    assert_eq!(pt(&g, fish), (1, 3));
}

/// Gallia wants three in one declaration, not three over the turn.
#[test]
fn gallia_counts_the_declaration() {
    let gallia = catalog::gallia_of_the_endless_dance();
    let filter = gallia.triggered_abilities[0].event.filter.clone();
    assert!(matches!(filter, Some(crabomination::effect::Predicate::AttackedWithCountAtLeast { at_least: 3, .. })));
}

// ── "~ or another nontoken" ─────────────────────────────────────────────────

/// A token copy of the card still hears itself.
#[test]
fn a_token_copy_hears_itself() {
    let mut g = pod(2);
    let pawn = ready(&mut g, 0, catalog::pawn_of_ulamog());
    g.battlefield_find_mut(pawn).unwrap().is_token = true;
    script(&mut g, [yes()]);
    destroy(&mut g, pawn);
    assert_eq!(tokens(&g, 0).len(), 1);
    // Another token stays silent.
    let mut g = pod(2);
    ready(&mut g, 0, catalog::totentanz_swarm_piper());
    let other = ready(&mut g, 0, bear());
    g.battlefield_find_mut(other).unwrap().is_token = true;
    destroy(&mut g, other);
    assert!(tokens(&g, 0).is_empty());
}

// ── Combat ──────────────────────────────────────────────────────────────────

/// CR 508.4 — a token put onto the battlefield attacking attacks what its controller picks.
#[test]
fn cr_508_4_an_attacking_token_is_aimed() {
    let mut g = pod(3);
    let hero = ready(&mut g, 0, catalog::hero_of_bladehold());
    script(&mut g, [DecisionAnswer::Target(Target::Player(2)), DecisionAnswer::Target(Target::Player(1))]);
    assert!(attack(&mut g, hero, 1));
    let mut aims: Vec<_> = g.attacking.iter().filter(|a| a.attacker != hero).map(|a| a.target).collect();
    aims.sort_by_key(|t| matches!(t, AttackTarget::Player(1)));
    assert_eq!(aims, [AttackTarget::Player(2), AttackTarget::Player(1)]);
}

/// CR 500.8 — "after this main phase, there is an additional combat phase": right then, and no main phase with it.
#[test]
fn cr_500_8_a_bare_combat_brings_no_main() {
    let mut g = pod(2);
    let src = ready(&mut g, 0, bear());
    resolve(&mut g, &Effect::AdditionalCombatPhaseOnly { count: Value::Const(2) }, src, 0);
    let mut seen = vec![g.step];
    while g.active_player_idx == 0 && g.step != TurnStep::End {
        g.perform_action(crabomination::game::GameAction::PassPriority).unwrap();
        if seen.last() != Some(&g.step) {
            seen.push(g.step);
        }
    }
    let begins = seen.iter().filter(|s| **s == TurnStep::BeginCombat).count();
    let mains = seen.iter().filter(|s| matches!(s, TurnStep::PreCombatMain | TurnStep::PostCombatMain)).count();
    assert_eq!((begins, mains), (3, 2), "{seen:?}");
}

/// Garna reads whether the creature was attacking, not whether it had attacked.
#[test]
fn garna_asks_if_it_was_attacking() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::garna_bloodfist_of_keld());
    let grizzly = ready(&mut g, 0, bear());
    assert!(attack(&mut g, grizzly, 1));
    combat(&mut g);
    let held = cards(&g, 0);
    destroy(&mut g, grizzly);
    assert_eq!((cards(&g, 0), life(&g, 1)), (held, 17));
}

// ── Costs, and what "if you do" waits for ───────────────────────────────────

/// Sanctum of Ugin: with the land gone there is nothing to sacrifice, and no card.
#[test]
fn no_land_no_tutor() {
    let mut g = pod(2);
    let sanctum = ready(&mut g, 0, catalog::sanctum_of_ugin());
    on_top(&mut g, 0, catalog::ornithopter());
    let tutor = g.battlefield_find(sanctum).unwrap().definition.triggered_abilities[0].effect.clone();
    destroy(&mut g, sanctum);
    script(&mut g, [yes()]);
    resolve(&mut g, &tutor, sanctum, 0);
    assert_eq!(cards(&g, 0), 0);
}

/// Volatile Stormdrake: no exchange, no energy and no sacrifice.
#[test]
fn the_stormdrake_swaps_or_nothing() {
    let mut g = pod(2);
    let ox = ready(&mut g, 1, catalog::colossal_dreadmaw());
    let drake = ready(&mut g, 0, catalog::volatile_stormdrake());
    let etb = g.battlefield_find(drake).unwrap().definition.triggered_abilities[0].effect.clone();
    destroy(&mut g, drake);
    let mut ctx = crabomination::game::effects::EffectContext::for_trigger(drake, 0, Some(perm(ox)), 0);
    ctx.source = Some(drake);
    g.resolve_effect(&etb, &ctx).unwrap();
    drain_stack(&mut g);
    assert!(on_board(&g, ox));
    assert_eq!((controller(&g, ox), g.players[0].energy), (1, 0));
}

/// Sage of Hours pays its counters: they are gone before the ability resolves, the turns are still taken.
#[test]
fn sage_of_hours_pays_first() {
    let mut g = pod(2);
    let sage = ready(&mut g, 0, catalog::sage_of_hours());
    g.battlefield_find_mut(sage).unwrap().add_counters(CounterType::PlusOnePlusOne, 11);
    assert!(activate(&mut g, sage, 0, &[]));
    assert_eq!((count(&g, sage, CounterType::PlusOnePlusOne), g.players[0].extra_turns), (0, 2));
}

/// Mazemind Tome: any fourth page counter exiles it.
#[test]
fn the_tome_closes_itself() {
    let mut g = pod(2);
    let tome = ready(&mut g, 0, catalog::mazemind_tome());
    resolve(&mut g, &Effect::AddCounter { what: at(tome), kind: CounterType::Page, amount: Value::Const(4) }, tome, 0);
    assert!(exiled(&g, tome));
    assert_eq!(life(&g, 0), 24);
}

/// Ox of Agonas escapes with its counter: a 5/3 as it enters.
#[test]
fn the_ox_escapes_bigger() {
    let ox = catalog::ox_of_agonas();
    assert!(matches!(ox.enters_with_counters, Some((CounterType::PlusOnePlusOne, Value::OneIf(_)))));
    let mut g = pod(2);
    let id = enters(&mut g, 0, ox);
    assert_eq!(pt(&g, id), (4, 2), "not escaped, no counter");
}

/// Matsu-Tribe Sniper's ping does nothing but ping when the damage is prevented.
#[test]
fn the_sniper_only_pings() {
    let mut g = pod(2);
    let snake = ready(&mut g, 0, catalog::matsu_tribe_sniper());
    let angel = ready(&mut g, 1, catalog::serra_angel());
    let shield = Effect::PreventAllDamageByTargetThisTurn { target: at(snake) };
    resolve(&mut g, &shield, snake, 0);
    assert!(activate(&mut g, snake, 0, &[perm(angel)]));
    assert!(!tapped(&g, angel));
}

// ── Library and exile ───────────────────────────────────────────────────────

/// "Exile … face down": nobody else sees the card.
#[test]
fn face_down_exile_stays_face_down() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::connecting_the_dots());
    let top = on_top(&mut g, 0, catalog::serra_angel());
    let grizzly = ready(&mut g, 0, bear());
    assert!(attack(&mut g, grizzly, 1));
    assert!(g.exile.iter().any(|c| c.id == top && c.face_down));

    let mut g = pod(2);
    let scarlett = ready(&mut g, 0, catalog::headliner_scarlett());
    let top = on_top(&mut g, 0, catalog::serra_angel());
    upkeep(&mut g, 0);
    assert!(on_board(&g, scarlett));
    let card = g.exile.iter().find(|c| c.id == top).unwrap();
    assert!(card.face_down && card.may_play_until.is_some());
}

/// Momir Vig's blue half and Esper Maduin leave a miss on top.
#[test]
fn a_miss_stays_on_top() {
    let mut g = pod(2);
    let vig = ready(&mut g, 0, catalog::momir_vig_simic_visionary());
    let miss = on_top(&mut g, 0, catalog::opt());
    let blue = g.battlefield_find(vig).unwrap().definition.triggered_abilities[1].effect.clone();
    resolve(&mut g, &blue, vig, 0);
    assert_eq!(g.players[0].library[0].id, miss);
    let hit = on_top(&mut g, 0, bear());
    resolve(&mut g, &blue, vig, 0);
    assert!(in_hand(&g, 0, hit));
}

/// Yorion exiles what you pick, and may leave everything be.
#[test]
fn yorion_asks_what_to_take() {
    let mut g = pod(2);
    let (a, b) = (ready(&mut g, 0, bear()), ready(&mut g, 0, bear()));
    script(&mut g, [DecisionAnswer::Cards(vec![a])]);
    enters(&mut g, 0, catalog::yorion_sky_nomad());
    assert!(exiled(&g, a) && on_board(&g, b));
}

/// Parallax Wave: what is exiled after it left never comes back.
#[test]
fn the_wave_leaves_twice() {
    let mut g = pod(2);
    let wave = ready(&mut g, 0, catalog::parallax_wave());
    g.battlefield_find_mut(wave).unwrap().add_counters(CounterType::Fade, 3);
    let (a, b) = (ready(&mut g, 1, bear()), ready(&mut g, 1, bear()));
    assert!(activate(&mut g, wave, 0, &[perm(a)]));
    assert!(exiled(&g, a));
    destroy(&mut g, wave);
    assert!(on_board(&g, a));
    let gone = catalog::parallax_wave().activated_abilities[0].effect.clone();
    let mut ctx = crabomination::game::effects::EffectContext::for_trigger(wave, 0, Some(perm(b)), 0);
    ctx.source = Some(wave);
    g.resolve_effect(&gone, &ctx).unwrap();
    assert!(exiled(&g, b));
}

/// Six mills three, so the land comes out of the graveyard.
#[test]
fn six_mills() {
    let mut g = pod(2);
    let six = ready(&mut g, 0, catalog::six());
    let deck = g.players[0].library.len();
    assert!(attack(&mut g, six, 1));
    assert_eq!((g.players[0].library.len(), g.players[0].milled_ids_this_turn.len()), (deck - 3, 3));
}

// ── The recorded approximations ─────────────────────────────────────────────

/// Soul Sculptor's enchantment is a creature again once anyone casts a creature spell.
#[test]
fn soul_sculptor_ends_with_a_creature_spell() {
    let mut g = pod(2);
    let sculptor = ready(&mut g, 0, catalog::soul_sculptor());
    let angel = ready(&mut g, 1, catalog::serra_angel());
    assert!(activate(&mut g, sculptor, 0, &[perm(angel)]));
    assert!(!g.computed_permanent(angel).unwrap().card_types().contains(&crabomination::card::CardType::Creature));
    cast(&mut g, catalog::opt(), &[]);
    assert!(!has(&g, angel, Keyword::Flying));
    cast(&mut g, bear(), &[]);
    assert!(has(&g, angel, Keyword::Flying));
    assert_eq!(pt(&g, angel), (4, 4));
}

/// Elemental Expressionist: a bounced creature is exiled instead, this turn only.
#[test]
fn the_expressionist_catches_a_bounce() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::elemental_expressionist());
    let grizzly = ready(&mut g, 0, bear());
    cast(&mut g, catalog::giant_growth(), &[perm(grizzly)]);
    let other = ready(&mut g, 0, bear());
    for id in [grizzly, other] {
        let bounce = Effect::Move { what: at(id), to: ZoneDest::Hand(PlayerRef::OwnerOfMoved) };
        resolve(&mut g, &bounce, id, 1);
    }
    let caught = [grizzly, other].iter().filter(|&&id| exiled(&g, id)).count();
    assert_eq!((caught, tokens(&g, 0).len()), (1, 1));
}

/// Liquid Fire's split is announced with the spell.
#[test]
fn liquid_fire_splits_five() {
    let mut g = pod(2);
    let ox = ready(&mut g, 1, catalog::colossal_dreadmaw());
    let id = hand(&mut g, 0, catalog::liquid_fire());
    assert!(cast_x(&mut g, id, &[perm(ox)], None, Some(2)));
    assert_eq!((g.battlefield_find(ox).unwrap().damage, life(&g, 1)), (2, 17));
}

/// Voice of Resurgence's token has a base P/T, which another setter overwrites.
#[test]
fn the_voices_token_is_defined_by_its_count() {
    let mut g = pod(2);
    let voice = ready(&mut g, 0, catalog::voice_of_resurgence());
    ready(&mut g, 0, bear());
    destroy(&mut g, voice);
    let token = tokens(&g, 0)[0];
    assert_eq!(pt(&g, token), (2, 2));
    let shrink = Effect::SetBasePT {
        what: at(token),
        power: Value::ONE,
        toughness: Value::ONE,
        duration: Duration::EndOfTurn,
    };
    resolve(&mut g, &shrink, token, 1);
    assert_eq!(pt(&g, token), (1, 1));
}

/// Power Pack offers only the card its own hit exiled.
#[test]
fn power_pack_casts_that_card() {
    let mut g = pod(2);
    let pack = ready(&mut g, 0, catalog::power_pack());
    let hit = catalog::power_pack().triggered_abilities[0].effect.clone();
    let old = bury(&mut g, 0, catalog::lightning_bolt());
    resolve(&mut g, &Effect::ExileWithSource { what: at(old) }, pack, 0);
    let new = bury(&mut g, 0, catalog::opt());
    resolve(&mut g, &hit, pack, 0);
    assert!(exiled(&g, new));
    script(&mut g, [yes(), yes()]);
    upkeep(&mut g, 0);
    assert!(exiled(&g, old), "the old card isn't offered again");
    assert_eq!(life(&g, 1), 20);
}

/// Akiri draws once per player attacked by an equipped creature.
#[test]
fn akiri_draws_per_player() {
    let mut g = pod(3);
    ready(&mut g, 0, catalog::akiri_fearless_voyager());
    let mut arm = || {
        let c = ready(&mut g, 0, bear());
        let e = ready(&mut g, 0, catalog::bonesplitter());
        g.battlefield_find_mut(e).unwrap().attached_to = Some(c);
        c
    };
    let (a, b) = (arm(), arm());
    assert!(attack_all(&mut g, &[(a, 1), (b, 2)]));
    drain_stack(&mut g);
    assert_eq!(cards(&g, 0), 2);
}

/// Hobgoblin Bandit Lord counts itself the turn it enters.
#[test]
fn the_bandit_lord_counts_itself() {
    let mut g = pod(2);
    let lord = enters(&mut g, 0, with(catalog::hobgoblin_bandit_lord(), Keyword::Haste));
    assert!(activate(&mut g, lord, 0, &[Target::Player(1)]));
    assert_eq!(life(&g, 1), 19);
}

/// A God-Eternal exiled out of a graveyard stays exiled; off the battlefield it may go home.
#[test]
fn a_god_eternal_is_exiled_from_the_graveyard() {
    let mut g = pod(2);
    let kefnet = bury(&mut g, 0, catalog::god_eternal_kefnet());
    script(&mut g, [yes()]);
    resolve(&mut g, &Effect::Exile { what: at(kefnet) }, kefnet, 1);
    assert!(exiled(&g, kefnet));
    let bontu = ready(&mut g, 0, catalog::god_eternal_bontu());
    script(&mut g, [yes()]);
    resolve(&mut g, &Effect::Exile { what: at(bontu) }, bontu, 1);
    assert_eq!(g.players[0].library.iter().position(|c| c.id == bontu), Some(2));
}

/// Raffine and Spymaster's Vault connive: the creature that does is the one targeted.
#[test]
fn raffine_connives() {
    for (def, index) in [(catalog::raffine_scheming_seer(), None), (catalog::spymasters_vault(), Some(1))] {
        let effect = match index {
            Some(i) => def.activated_abilities[i as usize].effect.clone(),
            None => def.triggered_abilities[0].effect.clone(),
        };
        assert!(matches!(effect, Effect::Connive { .. }));
    }
}

/// Impulsive Maneuvers' flip is about the next combat damage only.
#[test]
fn impulsive_maneuvers_is_one_shot() {
    for (doubled, dealt) in [(true, 4), (false, 0)] {
        let mut g = pod(2);
        let grizzly = ready(&mut g, 0, bear());
        assert!(attack(&mut g, grizzly, 1));
        resolve(&mut g, &Effect::NextCombatDamageThisTurn { what: at(grizzly), doubled }, grizzly, 0);
        resolve(&mut g, &Effect::DealDamageFrom {
            source: at(grizzly),
            to: Selector::Player(PlayerRef::Seat(1)),
            amount: Value::ONE,
        }, grizzly, 0);
        assert_eq!(life(&g, 1), 19, "noncombat damage is as it was");
        combat(&mut g);
        assert_eq!(life(&g, 1), 19 - dealt);
        // The next combat is an ordinary one.
        g.battlefield_find_mut(grizzly).unwrap().tapped = false;
        assert!(attack(&mut g, grizzly, 1));
        combat(&mut g);
        assert_eq!(life(&g, 1), 17 - dealt);
    }
}

/// Harald's first chapter reaches a card it has just milled.
#[test]
fn harald_finds_a_milled_elf() {
    let mut g = pod(2);
    let harald = ready(&mut g, 0, catalog::harald_unites_the_elves());
    let elf = on_top(&mut g, 0, catalog::llanowar_elves());
    script(&mut g, [DecisionAnswer::Cards(vec![elf])]);
    let chapter = catalog::harald_unites_the_elves().saga_chapters[0].1.clone();
    resolve(&mut g, &chapter, harald, 0);
    assert!(on_board(&g, elf));
}

/// Nissa, Worldwaker untaps up to four target Forests.
#[test]
fn nissa_untaps_four_forests() {
    let mut g = pod(2);
    let nissa = ready(&mut g, 0, catalog::nissa_worldwaker());
    let forests: Vec<CardId> = (0..4).map(|_| ready(&mut g, 0, catalog::forest())).collect();
    for &f in &forests {
        g.battlefield_find_mut(f).unwrap().tapped = true;
    }
    let mut ctx = crabomination::game::effects::EffectContext::for_ability(nissa, 0, Some(perm(forests[0])));
    ctx.targets = forests.iter().map(|&f| perm(f)).collect();
    let untap = catalog::nissa_worldwaker().loyalty_abilities[1].effect.clone();
    g.resolve_effect(&untap, &ctx).unwrap();
    assert!(forests.iter().all(|&f| !tapped(&g, f)));
}

/// Druid Class: the extra land play is a static, gone with the Class.
#[test]
fn druid_class_level_two_is_static() {
    let mut g = pod(2);
    let class = ready(&mut g, 0, catalog::druid_class());
    g.battlefield_find_mut(class).unwrap().class_level = 2;
    let (a, b) = (hand(&mut g, 0, catalog::forest()), hand(&mut g, 0, catalog::forest()));
    let play = crabomination::game::GameAction::PlayLand;
    g.perform_action(play(a)).unwrap();
    drain_stack(&mut g);
    let mut gone = g.clone();
    destroy(&mut gone, class);
    gone.priority.player_with_priority = 0;
    assert!(gone.perform_action(play(b)).is_err());
    g.priority.player_with_priority = 0;
    g.perform_action(play(b)).unwrap();
}

/// CR 603.3a — an Equipment's own trigger is its controller's, whoever controls the creature.
#[test]
fn cr_603_3a_the_beatstick_pays_its_owner() {
    let mut g = pod(2);
    let grizzly = ready(&mut g, 0, bear());
    let stick = ready(&mut g, 1, catalog::beamtown_beatstick());
    g.battlefield_find_mut(stick).unwrap().attached_to = Some(grizzly);
    assert!(attack(&mut g, grizzly, 1));
    combat(&mut g);
    assert_eq!((tokens(&g, 0).len(), tokens(&g, 1).len()), (0, 1));
}

/// Grolnok: another Grolnok may play what the first one's croak counters mark.
#[test]
fn grolnok_reads_the_counters() {
    let mut g = pod(2);
    let first = ready(&mut g, 0, catalog::grolnok_the_omnivore());
    let card = on_top(&mut g, 0, bear());
    resolve(&mut g, &Effect::Mill { who: Selector::You, amount: Value::ONE }, first, 0);
    assert!(exiled(&g, card));
    destroy(&mut g, first);
    enters(&mut g, 0, catalog::grolnok_the_omnivore());
    let marked = g.exile.iter().find(|c| c.id == card).unwrap();
    assert!(marked.may_play_until.is_some());
}

/// Snort spares its caster, whoever's turn it is.
#[test]
fn snort_spares_the_caster() {
    let mut g = pod(3);
    script(&mut g, [yes(), yes(), yes()]);
    cast(&mut g, catalog::snort(), &[]);
    assert_eq!([life(&g, 0), life(&g, 1), life(&g, 2)], [20, 15, 15]);
}
