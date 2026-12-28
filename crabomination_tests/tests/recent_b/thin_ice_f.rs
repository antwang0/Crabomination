//! A trigger a creature has from another card does what it says, once, for the creature's controller (CR 113.1a, 603.2).

use crabomination::card::{CardDefinition, CardId, CounterType, Keyword};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::game::types::{Target, TurnStep};
use crabomination::game::GameState;

use super::judge_kit::*;
use super::thin_ice_e::{moved, tally};

type Row = (&'static str, fn(&mut GameState) -> CardId, fn(&mut GameState, CardId), &'static str);

fn check(rows: Vec<Row>) {
    let mut wrong = vec![];
    for (name, set_up, act, expected) in rows {
        let mut g = pod(2);
        let it = set_up(&mut g);
        let was = tally(&g);
        act(&mut g, it);
        let did = moved(&g, &was);
        if did != expected {
            wrong.push(format!("{name}: {did} (not {expected}); {}", asked(&g)));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

fn bears(g: &mut GameState) -> CardId {
    ready(g, 0, catalog::grizzly_bears())
}

/// A Bear beside `def`.
fn beside(g: &mut GameState, def: CardDefinition) -> CardId {
    ready(g, 0, def);
    bears(g)
}

fn wearing(g: &mut GameState, def: CardDefinition) -> CardId {
    let it = bears(g);
    let gear = ready(g, 0, def);
    assert!(equip(g, gear, it));
    it
}

fn enchanted(g: &mut GameState, def: CardDefinition) -> CardId {
    let it = bears(g);
    cast(g, def, &[perm(it)]);
    it
}

/// A Bear in command, `background` out.
fn led(g: &mut GameState, background: CardDefinition) -> CardId {
    let it = beside(g, background);
    g.players[0].commanders.push(it);
    it
}

/// A Bear for which `def` has been cast.
fn told(g: &mut GameState, def: CardDefinition) -> CardId {
    let it = bears(g);
    cast(g, def, &[perm(it)]);
    it
}

fn swing(g: &mut GameState, it: CardId) {
    fight_out(g, &[(it, 1)], &[]);
}

fn fought(g: &mut GameState, it: CardId, by: CardDefinition) {
    let wall = ready(g, 1, by);
    fight_out(g, &[(it, 1)], &[(wall, it)]);
}

fn shocked(g: &mut GameState, it: CardId) {
    cast(g, catalog::shock(), &[perm(it)]);
}

fn grown(g: &mut GameState, it: CardId) {
    cast(g, catalog::giant_growth(), &[perm(it)]);
}

fn counters(g: &GameState, id: CardId) -> u32 {
    count(g, id, CounterType::PlusOnePlusOne)
}

#[test]
fn cr_113_1a_lent_by_equipment() {
    check(vec![
        ("Field-Tested Frying Pan", |g| wearing(g, catalog::field_tested_frying_pan()), |g, it| {
            gains(g, 0, 3);
            assert_eq!(pt(g, it), (5, 5));
        }, "life +3"),
        ("Red Mage's Rapier", |g| wearing(g, catalog::red_mages_rapier()), |g, it| {
            let was = pt(g, it);
            cast(g, catalog::sol_ring(), &[]);
            assert_eq!(pt(g, it), (was.0 + 2, was.1));
        }, "board +1"),
        ("Black Mage's Rod", |g| wearing(g, catalog::black_mages_rod()), |g, _| {
            cast(g, catalog::sol_ring(), &[]);
            cast(g, catalog::llanowar_elves(), &[]);
        }, "board +2, their life -1"),
        // The noncreature spell, and the third card.
        ("Astrologian's Planisphere", |g| wearing(g, catalog::astrologians_planisphere()), |g, it| {
            cast(g, catalog::sol_ring(), &[]);
            draws(g, 0, 4);
            assert_eq!(counters(g, it), 2);
        }, "hand +4, board +1"),
        ("Livewire Lash", |g| wearing(g, catalog::livewire_lash()), |g, it| {
            script(g, [DecisionAnswer::Target(Target::Player(1))]);
            grown(g, it);
        }, "grave +1, their life -2"),
        ("Veteran's Armaments", |g| wearing(g, catalog::veterans_armaments()), |g, it| {
            let other = bears(g);
            fight_out(g, &[(it, 1), (other, 1)], &[]);
        }, "board +1, their life -6"),
        ("Diviner's Wand", |g| wearing(g, catalog::diviners_wand()), |g, it| {
            draws(g, 0, 2);
            assert_eq!(pt(g, it), (4, 4));
            assert!(flying(g, it));
        }, "hand +2"),
        ("Ceremonial Knife", |g| wearing(g, catalog::ceremonial_knife()), swing, "board +1, their life -3"),
        ("Quintessential Katana", |g| wearing(g, catalog::quintessential_katana()), |g, it| {
            swing(g, it);
            assert!(!tapped(g, it));
        }, "life +2, their life -3"),
        ("Voltaic Whip", |g| wearing(g, catalog::voltaic_whip()), swing, "life -1, hand +1, their life -4"),
        ("Voltaic Whip, in company", |g| wearing(g, catalog::voltaic_whip()), |g, it| {
            let other = bears(g);
            fight_out(g, &[(it, 1), (other, 1)], &[]);
        }, "board +1, their life -6"),
        // Its own damage counts too, on your turn.
        ("The Aetherspark", |g| {
            let it = bears(g);
            let spark = walker(g, 0, catalog::the_aetherspark(), 4);
            assert!(loyalty(g, spark, 0, Some(perm(it))));
            it
        }, |g, it| {
            let spark = of_name(g, "The Aetherspark")[0];
            let was = count(g, spark, CounterType::Loyalty) as i32;
            let hits = pt(g, it).0;
            let their = life(g, 1);
            swing(g, it);
            assert_eq!((count(g, spark, CounterType::Loyalty) as i32 - was, their - life(g, 1)), (hits, hits));
            g.players[1].life = their;
        }, ""),
    ]);
}

#[test]
fn cr_113_1a_lent_by_an_aura() {
    check(vec![
        ("Sunbond", |g| enchanted(g, catalog::sunbond()), |g, it| {
            gains(g, 0, 3);
            gains(g, 1, 3);
            assert_eq!(counters(g, it), 3);
        }, "life +3, their life +3"),
        ("Light of Promise", |g| enchanted(g, catalog::light_of_promise()), |g, it| {
            gains(g, 0, 2);
            assert_eq!(counters(g, it), 2);
        }, "life +2"),
        ("Nurturing Presence", |g| enchanted(g, catalog::nurturing_presence()), |g, it| {
            let was = pt(g, it).0;
            enters(g, 0, catalog::grizzly_bears());
            enters(g, 1, catalog::grizzly_bears());
            assert_eq!(pt(g, it).0, was + 1);
        }, "board +1, their board +1"),
        // Another creature, whoever's; not itself.
        ("Necrosynthesis", |g| enchanted(g, catalog::necrosynthesis()), |g, it| {
            let theirs = ready(g, 1, catalog::grizzly_bears());
            destroy(g, theirs);
            assert_eq!(counters(g, it), 1);
        }, "their grave +1"),
        ("Helm of the Ghastlord", |g| {
            let it = ready(g, 0, catalog::merfolk_of_the_pearl_trident());
            cast(g, catalog::helm_of_the_ghastlord(), &[perm(it)]);
            it
        }, swing, "hand +1, their life -2"),
        ("Helm of the Ghastlord, on green", |g| enchanted(g, catalog::helm_of_the_ghastlord()), swing, "their life -2"),
        ("Snake Umbra", |g| enchanted(g, catalog::snake_umbra()), |g, it| {
            script(g, [yes()]);
            swing(g, it);
        }, "hand +1, their life -3"),
        // Bestowed: sacrificed at the target, and the Nautilus stays a creature.
        ("Crystalline Nautilus", |g| {
            let it = ready(g, 0, catalog::crystalline_nautilus());
            bears(g);
            it
        }, grown, "board -1, grave +2"),
        ("Idolized", |g| enchanted(g, catalog::idolized()), |g, it| {
            ready(g, 0, catalog::sol_ring());
            // The Bear, the Aura and the Ring.
            swing(g, it);
        }, "board +1, their life -5"),
        ("Verdant Embrace", |g| enchanted(g, catalog::verdant_embrace()), |g, _| {
            upkeep(g, 0);
            upkeep(g, 1);
        }, "board +2"),
        // Only once each turn.
        ("Well Rested", |g| enchanted(g, catalog::well_rested()), |g, it| {
            for _ in 0..2 {
                g.battlefield_find_mut(it).unwrap().tapped = true;
                script(g, [yes()]);
                cast(g, catalog::twiddle(), &[perm(it)]);
            }
            assert_eq!(counters(g, it), 2);
        }, "life +2, hand +1, grave +2"),
    ]);
}

#[test]
fn cr_113_1a_lent_by_a_background() {
    check(vec![
        // Not from the hand.
        ("Passionate Archaeologist", |g| led(g, catalog::passionate_archaeologist()), |g, _| {
            cast(g, catalog::hill_giant(), &[]);
        }, "board +1"),
        ("Haunted One", |g| led(g, catalog::haunted_one()), |g, it| {
            let kin = bears(g);
            let elf = ready(g, 0, catalog::llanowar_elves());
            cast(g, catalog::twiddle(), &[perm(it)]);
            assert_eq!((pt(g, it), pt(g, kin), pt(g, elf)), ((4, 2), (4, 2), (1, 1)));
            assert!(has(g, kin, Keyword::Undying));
        }, "board +2, grave +1"),
        ("Popular Entertainer", |g| led(g, catalog::popular_entertainer()), |g, it| {
            let theirs = ready(g, 1, catalog::craw_wurm());
            script(g, [DecisionAnswer::Target(perm(theirs))]);
            let other = bears(g);
            fight_out(g, &[(it, 1), (other, 1)], &[]);
            assert!(!g.battlefield_find(theirs).unwrap().goaded_by.is_empty());
        }, "board +1, their life -4, their board +1"),
        ("Guild Artisan", |g| led(g, catalog::guild_artisan()), swing, "board +2, their life -2"),
        // Somebody has more life.
        ("Agent of the Shadow Thieves", |g| led(g, catalog::agent_of_the_shadow_thieves()), |g, it| {
            swing(g, it);
            assert!(counters(g, it) == 1 && has(g, it, Keyword::Indestructible));
        }, "their life -3"),
        ("Hardy Outlander", |g| led(g, catalog::hardy_outlander()), |g, it| {
            let other = bears(g);
            script(g, [DecisionAnswer::Target(perm(other))]);
            swing(g, it);
            assert_eq!(pt(g, other), (4, 4));
        }, "board +1, their life -2"),
        // Once a turn, and only its kind.
        ("Folk Hero", |g| led(g, catalog::folk_hero()), |g, _| {
            cast(g, catalog::llanowar_elves(), &[]);
            cast(g, catalog::grizzly_bears(), &[]);
            cast(g, catalog::grizzly_bears(), &[]);
        }, "hand +1, board +3"),
        // Once for the two of them.
        ("Feywild Visitor", |g| led(g, catalog::feywild_visitor()), |g, it| {
            let other = bears(g);
            fight_out(g, &[(it, 1), (other, 1)], &[]);
        }, "board +2, their life -4"),
        ("Candlekeep Sage", |g| led(g, catalog::candlekeep_sage()), |g, it| {
            destroy(g, it);
            assert!(!on_board(g, it));
        }, "hand +1, board -1"),
    ]);
}

#[test]
fn cr_113_1a_lent_to_the_whole_board() {
    check(vec![
        // Twice each turn; Islands go to hand or to play.
        ("Nadu, Winged Wisdom", |g| beside(g, catalog::nadu_winged_wisdom()), |g, it| {
            grown(g, it);
            grown(g, it);
            grown(g, it);
        }, "board +2, grave +3"),
        ("Vampiric Sliver", |g| {
            ready(g, 0, catalog::vampiric_sliver());
            ready(g, 0, catalog::metallic_sliver())
        }, |g, it| {
            fought(g, it, catalog::llanowar_elves());
            assert!(in_graveyard(g, 0, it) || counters(g, it) == 1);
        }, "board -1, grave +1, their grave +1"),
        ("Retaliation", |g| beside(g, catalog::retaliation()), |g, it| {
            fought(g, it, catalog::grizzly_bears());
            assert_eq!(pt(g, it), (3, 3));
        }, "their grave +1"),
        ("Unctus, Grand Metatect", |g| {
            ready(g, 0, catalog::unctus_grand_metatect());
            ready(g, 0, catalog::merfolk_of_the_pearl_trident())
        }, swing, "grave +1, their life -1"),
        ("Tale of Katara and Toph", |g| beside(g, catalog::tale_of_katara_and_toph()), |g, it| {
            for _ in 0..3 {
                script(g, [yes()]);
                cast(g, catalog::twiddle(), &[perm(it)]);
            }
            assert_eq!(counters(g, it), 1);
        }, "grave +3"),
        ("Fungus Sliver", |g| {
            ready(g, 0, catalog::fungus_sliver());
            let it = ready(g, 0, catalog::metallic_sliver());
            grown(g, it);
            it
        }, |g, it| {
            shocked(g, it);
            assert_eq!(counters(g, it), 1);
        }, "grave +1"),
        ("Spiteful Sliver", |g| {
            ready(g, 0, catalog::spiteful_sliver());
            ready(g, 0, catalog::metallic_sliver())
        }, |g, it| {
            script(g, [DecisionAnswer::Target(Target::Player(1))]);
            shocked(g, it);
        }, "board -1, grave +2, their life -2"),
        // Once a turn for each.
        ("Danny Pink", |g| beside(g, catalog::danny_pink()), |g, it| {
            plus_by(g, it);
            plus_by(g, it);
        }, "hand +1"),
        ("Tyvar the Bellicose", |g| {
            ready(g, 0, catalog::tyvar_the_bellicose());
            ready(g, 0, catalog::llanowar_elves())
        }, |g, it| {
            assert!(activate(g, it, 0, &[]));
            assert_eq!(counters(g, it), 1);
        }, ""),
        ("Mephidross Vampire", |g| beside(g, catalog::mephidross_vampire()), |g, it| {
            fought(g, it, catalog::llanowar_elves());
            assert_eq!(counters(g, it), 1);
        }, "their grave +1"),
        ("Opaline Sliver", |g| {
            ready(g, 0, catalog::opaline_sliver());
            ready(g, 0, catalog::metallic_sliver())
        }, |g, it| {
            grown(g, it);
            script(g, [yes()]);
            cast_by(g, 1, catalog::giant_growth(), &[perm(it)]);
        }, "hand +1, grave +1, their grave +1"),
        ("Dismiss into Dream", |g| {
            ready(g, 0, catalog::dismiss_into_dream());
            ready(g, 1, catalog::craw_wurm())
        }, grown, "grave +1, their board -1, their grave +1"),
        ("Dionus, Elvish Archdruid", |g| {
            ready(g, 0, catalog::dionus_elvish_archdruid());
            ready(g, 0, catalog::llanowar_elves())
        }, |g, it| {
            assert!(activate(g, it, 0, &[]));
            assert!(!tapped(g, it) && counters(g, it) == 1);
            assert!(activate(g, it, 0, &[]));
            assert!(tapped(g, it));
        }, ""),
        // The one it adds is a batch of its own: no third.
        ("Cursed Wombat", |g| beside(g, catalog::cursed_wombat()), |g, it| {
            plus_by(g, it);
            assert_eq!(counters(g, it), 2);
        }, ""),
        ("Kira, Great Glass-Spinner", |g| beside(g, catalog::kira_great_glass_spinner()), |g, it| {
            grown(g, it);
            assert_eq!(pt(g, it), (2, 2));
            grown(g, it);
            assert_eq!(pt(g, it), (5, 5));
        }, "grave +2"),
    ]);
}

/// A +1/+1 counter by an effect.
fn plus_by(g: &mut GameState, it: CardId) {
    use crabomination::effect::{Effect, Selector, Value};
    let put = Effect::AddCounter { what: Selector::This, kind: CounterType::PlusOnePlusOne, amount: Value::ONE };
    resolve(g, &put, it, 0);
}

#[test]
fn cr_113_1a_lent_for_the_turn_or_to_itself() {
    check(vec![
        ("Stir the Pride", |g| {
            let it = bears(g);
            // Its second mode.
            let card = hand(g, 0, catalog::stir_the_pride());
            assert!(super::cmdr_kit::cast_x(g, card, &[], None, Some(1)));
            it
        }, swing, "life +2, their life -2"),
        ("Hellish Rebuke", |g| {
            let theirs = ready(g, 1, catalog::prodigal_sorcerer());
            cast(g, catalog::hellish_rebuke(), &[]);
            theirs
        }, |g, it| {
            assert!(activate_by(g, 1, it, 0, &[Target::Player(0)]));
            settle(g);
        }, "life -1, their life -2, their board -1, their grave +1"),
        ("Storm the Citadel", |g| {
            let it = bears(g);
            ready(g, 1, catalog::sol_ring());
            cast(g, catalog::storm_the_citadel(), &[]);
            it
        }, swing, "their life -4, their board -1, their grave +1"),
        ("Arm with Aether", |g| {
            let it = bears(g);
            let wurm = ready(g, 1, catalog::craw_wurm());
            cast(g, catalog::arm_with_aether(), &[]);
            script(g, [yes(), DecisionAnswer::Target(perm(wurm))]);
            it
        }, swing, "their life -2, their hand +1, their board -1"),
        ("Ashnod's Intervention", |g| told(g, catalog::ashnods_intervention()), destroy, "hand +1, board -1"),
        ("Ashnod's Intervention, exiled", |g| told(g, catalog::ashnods_intervention()), |g, it| {
            cast_by(g, 1, catalog::swords_to_plowshares(), &[perm(it)]);
        }, "life +4, hand +1, board -1, their grave +1"),
        ("Vorpal Sword", |g| {
            let it = wearing(g, catalog::vorpal_sword());
            let sword = of_name(g, "Vorpal Sword")[0];
            assert!(activate(g, sword, 0, &[]));
            it
        }, |g, it| {
            assert!(attack(g, it, 1));
            while g.game_over.is_none() {
                g.perform_action(crabomination::game::types::GameAction::PassPriority).unwrap();
            }
            assert!(!g.players[1].is_alive());
        }, "their life -4"),
        ("Simic Basilisk", |g| {
            let it = ready(g, 0, catalog::llanowar_elves());
            plus(g, it, 1);
            let basilisk = ready(g, 0, catalog::simic_basilisk());
            assert!(activate(g, basilisk, 0, &[perm(it)]));
            it
        }, |g, it| {
            fought(g, it, catalog::craw_wurm());
        }, "board -1, grave +1, their grave +1"),
        // Seven buried: a Slasher is no safer a target than an Illusion.
        ("Boneshard Slasher", |g| {
            for _ in 0..7 {
                bury(g, 0, catalog::forest());
            }
            ready(g, 0, catalog::boneshard_slasher())
        }, grown, "board -1, grave +2"),
        ("Boneshard Slasher, short of it", |g| ready(g, 0, catalog::boneshard_slasher()), grown, "grave +1"),
        ("Makeshift Mannequin", |g| {
            let it = bury(g, 0, catalog::grizzly_bears());
            cast(g, catalog::makeshift_mannequin(), &[perm(it)]);
            it
        }, grown, "board -1, grave +2"),
        ("Hunting Grounds", |g| {
            for _ in 0..7 {
                bury(g, 0, catalog::forest());
            }
            hand(g, 0, catalog::craw_wurm());
            ready(g, 0, catalog::hunting_grounds())
        }, |g, _| {
            let wurm = g.players[0].hand[0].id;
            script(g, [yes(), DecisionAnswer::Cards(vec![wurm])]);
            cast_by(g, 1, catalog::healing_salve(), &[Target::Player(1)]);
        }, "hand -1, board +1, their life +3, their grave +1"),
        ("Decaying Soil", |g| {
            for _ in 0..7 {
                bury(g, 0, catalog::forest());
            }
            beside(g, catalog::decaying_soil())
        }, |g, it| {
            flood(g, 0);
            script(g, [yes()]);
            destroy(g, it);
        }, "hand +1, board -1"),
        ("Descendant of Kiyomaro", |g| {
            hand(g, 0, catalog::forest());
            ready(g, 0, catalog::descendant_of_kiyomaro())
        }, swing, "life +3, their life -3"),
        ("Relic Vial", |g| {
            ready(g, 0, catalog::cleric_of_the_forward_order());
            beside(g, catalog::relic_vial())
        }, destroy, "life +1, board -1, grave +1, their life -1"),
        ("Relic Vial, no Cleric", |g| beside(g, catalog::relic_vial()), destroy, "board -1, grave +1"),
        ("Tandem Lookout", |g| {
            let it = bears(g);
            script(g, [yes()]);
            let lookout = cast(g, catalog::tandem_lookout(), &[]);
            g.battlefield_find_mut(it).unwrap().soulbond_partner = Some(lookout);
            g.battlefield_find_mut(lookout).unwrap().soulbond_partner = Some(it);
            it
        }, swing, "hand +1, their life -2"),
        ("Thundering Mightmare", |g| {
            let it = bears(g);
            script(g, [yes()]);
            let mare = cast(g, catalog::thundering_mightmare(), &[]);
            g.battlefield_find_mut(it).unwrap().soulbond_partner = Some(mare);
            g.battlefield_find_mut(mare).unwrap().soulbond_partner = Some(it);
            it
        }, |g, it| {
            cast_by(g, 1, catalog::healing_salve(), &[Target::Player(1)]);
            assert_eq!(counters(g, it), 1);
        }, "their life +3, their grave +1"),
        ("Mirage Phalanx", |g| {
            let it = bears(g);
            script(g, [yes()]);
            let phalanx = cast(g, catalog::mirage_phalanx(), &[]);
            g.battlefield_find_mut(it).unwrap().soulbond_partner = Some(phalanx);
            g.battlefield_find_mut(phalanx).unwrap().soulbond_partner = Some(it);
            it
        }, |g, _| begin(g, 0, TurnStep::BeginCombat), "board +2"),
        ("Kosei, Penitent Warlord", |g| {
            let it = ready(g, 0, catalog::kosei_penitent_warlord());
            plus(g, it, 1);
            let gear = ready(g, 0, catalog::vorpal_sword());
            assert!(equip(g, gear, it));
            cast(g, catalog::sunbond(), &[perm(it)]);
            it
        }, |g, it| {
            let hits = pt(g, it).0;
            swing(g, it);
            assert_eq!(cards(g, 0) as i32, hits);
            assert_eq!(20 - life(g, 1), hits);
            g.players[0].hand.clear();
            g.players[1].life = 20;
        }, ""),
    ]);
}
