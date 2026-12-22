//! EDHREC-ranked Commander cards no list had yet: more plain ones of ranks 27,706-32,676.
//! Tests in `tests/recent_b/cmdr_dec22_z.rs`.

use std::sync::Arc;

use crate::card::{ActivatedAbility, CardDefinition, CardType, CounterType, CreatureType, EnchantmentSubtype, EquipBonus, EventKind, EventScope, EventSpec, Keyword, LandType, SelectionRequirement as R, Selector, StaticAbility, Subtypes, TokenDefinition, TriggeredAbility, WardCost};
use crate::effect::shortcut::{target_filtered, target_any, drain_target_opponent, etb, on_attack, on_dies, exalted, unearth, renown, fabricate};
use crate::effect::{Duration, Effect, PlayerRef, Predicate, StaticEffect, Value, ZoneDest};
use crate::game::types::TurnStep;
use crate::mana::{Color, ManaCost, b, cost, g, generic, hybrid, r, u, w};

fn controls(f: R) -> Predicate {
    Predicate::SelectorExists(each(yours(f)))
}

fn creature(name: &'static str, mana: ManaCost, types: Vec<CreatureType>, p: i32, t: i32) -> CardDefinition {
    CardDefinition {
        name,
        cost: mana,
        card_types: vec![CardType::Creature],
        subtypes: Subtypes {
            creature_types: types,
            ..Default::default()
        },
        power: p,
        toughness: t,
        ..Default::default()
    }
}

fn card(name: &'static str, mana: ManaCost, kind: CardType, effect: Effect) -> CardDefinition {
    CardDefinition {
        name,
        cost: mana,
        card_types: vec![kind],
        effect,
        ..Default::default()
    }
}

fn token(name: &str, p: i32, t: i32, colors: Vec<Color>, types: Vec<CreatureType>) -> TokenDefinition {
    TokenDefinition {
        name: name.into(),
        power: p,
        toughness: t,
        card_types: vec![CardType::Creature],
        colors,
        subtypes: Subtypes {
            creature_types: types,
            ..Default::default()
        },
        ..Default::default()
    }
}

fn mint(count: Value, definition: TokenDefinition) -> Effect {
    Effect::CreateToken {
        who: PlayerRef::You,
        count,
        definition: Arc::new(definition),
    }
}

fn yours(f: R) -> R {
    f.and(R::ControlledByYou)
}

fn each(f: R) -> Selector {
    Selector::EachPermanent(f)
}

fn draw(n: i32) -> Effect {
    Effect::Draw {
        who: Selector::You,
        amount: Value::Const(n),
    }
}

fn pump(what: Selector, power: i32, toughness: i32) -> Effect {
    Effect::PumpPT {
        what,
        power: Value::Const(power),
        toughness: Value::Const(toughness),
        duration: Duration::EndOfTurn,
    }
}

fn grant_eot(what: Selector, keyword: Keyword) -> Effect {
    Effect::GrantKeyword {
        what,
        keyword,
        duration: Duration::EndOfTurn,
    }
}

fn act(mana: ManaCost, effect: Effect) -> ActivatedAbility {
    ActivatedAbility {
        mana_cost: mana,
        effect,
        ..Default::default()
    }
}

fn to_hand(what: Selector) -> Effect {
    Effect::Move {
        what,
        to: ZoneDest::Hand(PlayerRef::OwnerOfMoved),
    }
}

fn static_ab(description: &'static str, effect: StaticEffect) -> StaticAbility {
    StaticAbility { description, effect }
}

fn aura(name: &'static str, mana: ManaCost, enchant: R, bonus: EquipBonus) -> CardDefinition {
    CardDefinition {
        subtypes: Subtypes {
            enchantment_subtypes: vec![EnchantmentSubtype::Aura],
            ..Default::default()
        },
        equipped_bonus: Some(bonus),
        ..card(
            name,
            mana,
            CardType::Enchantment,
            Effect::Attach {
                what: Selector::This,
                to: target_filtered(enchant),
            },
        )
    }
}

fn deal(to: Selector, amount: Value) -> Effect {
    Effect::DealDamage { to, amount }
}

fn enchanted() -> Selector {
    Selector::attached_to(Selector::This)
}

fn step(step: TurnStep, scope: EventScope, effect: Effect) -> TriggeredAbility {
    TriggeredAbility {
        event: EventSpec::new(EventKind::StepBegins(step), scope),
        effect,
    }
}

fn enters_with(counter: CounterType, n: Value) -> Option<(CounterType, Value)> {
    Some((counter, n))
}

fn gain(n: i32) -> Effect {
    Effect::GainLife {
        who: Selector::You,
        amount: Value::Const(n),
    }
}

fn counters(what: Selector, n: i32) -> Effect {
    Effect::AddCounter {
        what,
        kind: CounterType::PlusOnePlusOne,
        amount: Value::Const(n),
    }
}

fn may(description: &str, body: Effect) -> Effect {
    Effect::MayDo { description: description.into(), body: Box::new(body) }
}

/// Rhox Oracle — {4}{G} 4/2. When this creature enters, draw a card.
pub fn rhox_oracle() -> CardDefinition {
    CardDefinition { triggered_abilities: vec![etb(draw(1))], ..creature("Rhox Oracle", cost(&[generic(4), g()]), vec![CreatureType::Rhino, CreatureType::Monk], 4, 2) }
}

/// Aerial Engineer — {2}{W}{U} 2/4. As long as you control an artifact, this creature gets +2/+0 and has flying.
pub fn aerial_engineer() -> CardDefinition {
    CardDefinition { static_abilities: vec![static_ab("As long as you control an artifact, this creature gets +2/+0 and has flying.", StaticEffect::PumpSelfIf { condition: controls(R::Artifact), power: 2, toughness: 0, keywords: vec![Keyword::Flying] })], ..creature("Aerial Engineer", cost(&[generic(2), w(), u()]), vec![CreatureType::Human, CreatureType::Artificer], 2, 4) }
}

/// Sky-Eel School — {3}{U}{U} 3/3. Flying When this creature enters, draw a card, then discard a card.
pub fn sky_eel_school() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Flying], triggered_abilities: vec![etb(Effect::Seq(vec![draw(1), Effect::Discard { who: Selector::You, amount: Value::ONE, random: false }]))], ..creature("Sky-Eel School", cost(&[generic(3), u(), u()]), vec![CreatureType::Fish], 3, 3) }
}

/// Exultant Cultist — {2}{U} 2/2. When this creature dies, draw a card.
pub fn exultant_cultist() -> CardDefinition {
    CardDefinition { triggered_abilities: vec![on_dies(draw(1))], ..creature("Exultant Cultist", cost(&[generic(2), u()]), vec![CreatureType::Human, CreatureType::Wizard], 2, 2) }
}

/// Goblin Commando — {4}{R} 2/2. When this creature enters, it deals 2 damage to target creature.
pub fn goblin_commando() -> CardDefinition {
    CardDefinition { triggered_abilities: vec![etb(deal(target_filtered(R::Creature), Value::Const(2)))], ..creature("Goblin Commando", cost(&[generic(4), r()]), vec![CreatureType::Goblin], 2, 2) }
}

/// Sledding Otter-Penguin — {2}{W} 2/3. {3}: Put a +1/+1 counter on this creature.
pub fn sledding_otter_penguin() -> CardDefinition {
    CardDefinition { activated_abilities: vec![act(cost(&[generic(3)]), counters(Selector::This, 1))], ..creature("Sledding Otter-Penguin", cost(&[generic(2), w()]), vec![CreatureType::Otter, CreatureType::Bird], 2, 3) }
}

/// Bant Battlemage — {2}{W} 2/2. {G}, {T}: Target creature gains trample until end of turn. {U}, {T}: Target creature gains flying until end of turn.
pub fn bant_battlemage() -> CardDefinition {
    CardDefinition { activated_abilities: vec![ActivatedAbility { tap_cost: true, ..act(cost(&[g()]), grant_eot(target_filtered(R::Creature), Keyword::Trample)) }, ActivatedAbility { tap_cost: true, ..act(cost(&[u()]), grant_eot(target_filtered(R::Creature), Keyword::Flying)) }], ..creature("Bant Battlemage", cost(&[generic(2), w()]), vec![CreatureType::Human, CreatureType::Wizard], 2, 2) }
}

/// Spell Snip — {2}{U}. Counter target spell unless its controller pays {1}. Cycling {2}
pub fn spell_snip() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Cycling(cost(&[generic(2)]))], ..card("Spell Snip", cost(&[generic(2), u()]), CardType::Instant, Effect::CounterUnlessPaid { what: target_filtered(R::IsSpellOnStack), mana_cost: cost(&[generic(1)]), exile: false, extra_generic: None, if_paid: None }) }
}

/// Deadshot Minotaur — {3}{R}{G} 3/4. When this creature enters, it deals 3 damage to target creature with flying. Cycling {R/G}
pub fn deadshot_minotaur() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Cycling(cost(&[hybrid(Color::Red, Color::Green)]))], triggered_abilities: vec![etb(deal(target_filtered(R::Creature.and(R::HasKeyword(Keyword::Flying))), Value::Const(3)))], ..creature("Deadshot Minotaur", cost(&[generic(3), r(), g()]), vec![CreatureType::Minotaur], 3, 4) }
}

/// Rabid Bloodsucker — {4}{B} 3/2. Flying When this creature enters, each player loses 2 life.
pub fn rabid_bloodsucker() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Flying], triggered_abilities: vec![etb(Effect::LoseLife { who: Selector::Player(PlayerRef::EachPlayer), amount: Value::Const(2) })], ..creature("Rabid Bloodsucker", cost(&[generic(4), b()]), vec![CreatureType::Vampire], 3, 2) }
}

/// Goblin Raider — {1}{R} 2/2. This creature can't block.
pub fn goblin_raider() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::CantBlock], ..creature("Goblin Raider", cost(&[generic(1), r()]), vec![CreatureType::Goblin, CreatureType::Warrior], 2, 2) }
}

/// Custodian of the Trove — {3} 2/5. Defender This creature enters tapped.
pub fn custodian_of_the_trove() -> CardDefinition {
    CardDefinition { card_types: vec![CardType::Artifact, CardType::Creature], keywords: vec![Keyword::Defender], static_abilities: vec![crate::sets::enters_tapped()], ..creature("Custodian of the Trove", cost(&[generic(3)]), vec![CreatureType::Golem], 2, 5) }
}

/// Venser's Sliver — {5} 3/3. Vanilla.
pub fn vensers_sliver() -> CardDefinition {
    CardDefinition { card_types: vec![CardType::Artifact, CardType::Creature], ..creature("Venser's Sliver", cost(&[generic(5)]), vec![CreatureType::Sliver], 3, 3) }
}

/// Elgaud Inquisitor — {3}{W} 2/2. Lifelink When this creature dies, create a 1/1 white Spirit creature token with flying.
pub fn elgaud_inquisitor() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Lifelink], triggered_abilities: vec![on_dies(mint(Value::Const(1), TokenDefinition { keywords: vec![Keyword::Flying], ..token("Spirit", 1, 1, vec![Color::White], vec![CreatureType::Spirit]) }))], ..creature("Elgaud Inquisitor", cost(&[generic(3), w()]), vec![CreatureType::Human, CreatureType::Cleric], 2, 2) }
}

/// Guardian Lions — {4}{W} 1/6. Vigilance
pub fn guardian_lions() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Vigilance], ..creature("Guardian Lions", cost(&[generic(4), w()]), vec![CreatureType::Cat], 1, 6) }
}

/// Guardian of Pilgrims — {1}{W} 2/2. When this creature enters, target creature gets +1/+1 until end of turn.
pub fn guardian_of_pilgrims() -> CardDefinition {
    CardDefinition { triggered_abilities: vec![etb(pump(target_filtered(R::Creature), 1, 1))], ..creature("Guardian of Pilgrims", cost(&[generic(1), w()]), vec![CreatureType::Spirit, CreatureType::Cleric], 2, 2) }
}

/// Sigiled Behemoth — {4}{G}{W} 5/4. Exalted
pub fn sigiled_behemoth() -> CardDefinition {
    CardDefinition { triggered_abilities: vec![exalted()], ..creature("Sigiled Behemoth", cost(&[generic(4), g(), w()]), vec![CreatureType::Beast], 5, 4) }
}

/// Drudge Reavers — {3}{B} 2/1. Flash {B}: Regenerate this creature.
pub fn drudge_reavers() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Flash], activated_abilities: vec![act(cost(&[b()]), Effect::Regenerate { what: Selector::This })], ..creature("Drudge Reavers", cost(&[generic(3), b()]), vec![CreatureType::Skeleton], 2, 1) }
}

/// Bloodborn Scoundrels — {5}{B} 4/4. Assist When this creature enters, target opponent loses 2 life and you gain 2 life.
pub fn bloodborn_scoundrels() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Assist], triggered_abilities: vec![etb(drain_target_opponent(2))], ..creature("Bloodborn Scoundrels", cost(&[generic(5), b()]), vec![CreatureType::Vampire, CreatureType::Rogue], 4, 4) }
}

/// Old Ghastbark — {3}{G/W}{G/W} 3/6. Vanilla.
pub fn old_ghastbark() -> CardDefinition {
    creature("Old Ghastbark", cost(&[generic(3), hybrid(Color::Green, Color::White), hybrid(Color::Green, Color::White)]), vec![CreatureType::Treefolk, CreatureType::Warrior], 3, 6)
}

/// Rotting Fensnake — {3}{B} 5/1. Vanilla.
pub fn rotting_fensnake() -> CardDefinition {
    creature("Rotting Fensnake", cost(&[generic(3), b()]), vec![CreatureType::Zombie, CreatureType::Snake], 5, 1)
}

/// Bogstomper — {4}{B}{B} 6/5. Vanilla.
pub fn bogstomper() -> CardDefinition {
    creature("Bogstomper", cost(&[generic(4), b(), b()]), vec![CreatureType::Beast], 6, 5)
}

/// Furtive Analyst — {2}{U} 1/4. Vigilance {2}, {T}: Draw a card, then discard a card.
pub fn furtive_analyst() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Vigilance], activated_abilities: vec![ActivatedAbility { tap_cost: true, ..act(cost(&[generic(2)]), Effect::Seq(vec![draw(1), Effect::Discard { who: Selector::You, amount: Value::ONE, random: false }])) }], ..creature("Furtive Analyst", cost(&[generic(2), u()]), vec![CreatureType::Human, CreatureType::Wizard], 1, 4) }
}

/// Ravenous Bloodseeker — {1}{R} 1/3. Discard a card: This creature gets +2/-2 until end of turn.
pub fn ravenous_bloodseeker() -> CardDefinition {
    CardDefinition { activated_abilities: vec![ActivatedAbility { discard_cost: Some((R::Any, 1)), ..act(ManaCost::default(), pump(Selector::This, 2, -2)) }], ..creature("Ravenous Bloodseeker", cost(&[generic(1), r()]), vec![CreatureType::Vampire, CreatureType::Berserker], 1, 3) }
}

/// Stoic Builder — {2}{G} 2/3. When this creature enters, you may return target land card from your graveyard to your hand.
pub fn stoic_builder() -> CardDefinition {
    CardDefinition { triggered_abilities: vec![etb(may("Return target land card from your graveyard to your hand?", to_hand(target_filtered(R::HasCardType(CardType::Land).from_your_graveyard()))))], ..creature("Stoic Builder", cost(&[generic(2), g()]), vec![CreatureType::Human], 2, 3) }
}

/// Rust Monster — {2}{R} 2/1. First strike Sacrifice an artifact: This creature gets +2/+0 until end of turn.
pub fn rust_monster() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::FirstStrike], activated_abilities: vec![ActivatedAbility { sac_other_filter: Some((R::Artifact, 1)), ..act(ManaCost::default(), pump(Selector::This, 2, 0)) }], ..creature("Rust Monster", cost(&[generic(2), r()]), vec![CreatureType::Beast], 2, 1) }
}

/// Citywatch Sphinx — {5}{U} 5/4. Flying When this creature dies, surveil 2.
pub fn citywatch_sphinx() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Flying], triggered_abilities: vec![on_dies(Effect::Surveil { who: PlayerRef::You, amount: Value::Const(2) })], ..creature("Citywatch Sphinx", cost(&[generic(5), u()]), vec![CreatureType::Sphinx], 5, 4) }
}

/// Hearthfire Hobgoblin — {R/W}{R/W}{R/W} 2/2. Double strike
pub fn hearthfire_hobgoblin() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::DoubleStrike], ..creature("Hearthfire Hobgoblin", cost(&[hybrid(Color::Red, Color::White), hybrid(Color::Red, Color::White), hybrid(Color::Red, Color::White)]), vec![CreatureType::Goblin, CreatureType::Soldier], 2, 2) }
}

/// Ramroller — {3} 2/3. This creature attacks each combat if able. This creature gets +2/+0 as long as you control another artifact.
pub fn ramroller() -> CardDefinition {
    CardDefinition { card_types: vec![CardType::Artifact, CardType::Creature], keywords: vec![Keyword::MustAttack], static_abilities: vec![static_ab("This creature gets +2/+0 as long as you control another artifact.", StaticEffect::PumpSelfIf { condition: controls(R::Artifact.and(R::OtherThanSource)), power: 2, toughness: 0, keywords: vec![] })], ..creature("Ramroller", cost(&[generic(3)]), vec![CreatureType::Juggernaut], 2, 3) }
}

/// Vampire Noble — {2}{B} 3/2. Vanilla.
pub fn vampire_noble() -> CardDefinition {
    creature("Vampire Noble", cost(&[generic(2), b()]), vec![CreatureType::Vampire, CreatureType::Noble], 3, 2)
}

/// Deeptread Merrow — {1}{U} 2/1. {U}: This creature gains islandwalk until end of turn.
pub fn deeptread_merrow() -> CardDefinition {
    CardDefinition { activated_abilities: vec![act(cost(&[u()]), grant_eot(Selector::This, Keyword::Landwalk(LandType::Island)))], ..creature("Deeptread Merrow", cost(&[generic(1), u()]), vec![CreatureType::Merfolk, CreatureType::Rogue], 2, 1) }
}

/// Gaea's Protector — {3}{G} 4/2. This creature must be blocked if able.
pub fn gaeas_protector() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::MustBeBlocked], ..creature("Gaea's Protector", cost(&[generic(3), g()]), vec![CreatureType::Elemental, CreatureType::Warrior], 4, 2) }
}

/// Thorn-Thrash Viashino — {3}{R} 2/2. Devour 2 {G}: This creature gains trample until end of turn.
pub fn thorn_thrash_viashino() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Devour(2)], activated_abilities: vec![act(cost(&[g()]), grant_eot(Selector::This, Keyword::Trample))], ..creature("Thorn-Thrash Viashino", cost(&[generic(3), r()]), vec![CreatureType::Lizard, CreatureType::Warrior], 2, 2) }
}

/// Vigilant Baloth — {3}{G}{G} 5/5. Vigilance
pub fn vigilant_baloth() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Vigilance], ..creature("Vigilant Baloth", cost(&[generic(3), g(), g()]), vec![CreatureType::Beast], 5, 5) }
}

/// Whirlwind Adept — {4}{U} 4/2. Hexproof Prowess
pub fn whirlwind_adept() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Hexproof, Keyword::Prowess], ..creature("Whirlwind Adept", cost(&[generic(4), u()]), vec![CreatureType::Djinn, CreatureType::Monk], 4, 2) }
}

/// Shambling Attendants — {7}{B} 3/5. Delve Deathtouch
pub fn shambling_attendants() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Delve, Keyword::Deathtouch], ..creature("Shambling Attendants", cost(&[generic(7), b()]), vec![CreatureType::Zombie], 3, 5) }
}

/// Flamekin Brawler — {R} 0/2. {R}: This creature gets +1/+0 until end of turn.
pub fn flamekin_brawler() -> CardDefinition {
    CardDefinition { activated_abilities: vec![act(cost(&[r()]), pump(Selector::This, 1, 0))], ..creature("Flamekin Brawler", cost(&[r()]), vec![CreatureType::Elemental, CreatureType::Warrior], 0, 2) }
}

/// Enlightened Maniac — {3}{U} 0/2. When this creature enters, create a 3/2 colorless Eldrazi Horror creature token.
pub fn enlightened_maniac() -> CardDefinition {
    CardDefinition { triggered_abilities: vec![etb(mint(Value::Const(1), token("Eldrazi Horror", 3, 2, vec![], vec![CreatureType::Eldrazi, CreatureType::Horror])))], ..creature("Enlightened Maniac", cost(&[generic(3), u()]), vec![CreatureType::Human], 0, 2) }
}

/// Wind Strider — {4}{U} 3/3. Flash Flying
pub fn wind_strider() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Flash, Keyword::Flying], ..creature("Wind Strider", cost(&[generic(4), u()]), vec![CreatureType::Merfolk, CreatureType::Wizard], 3, 3) }
}

/// Queen's Bay Soldier — {1}{B} 2/2. Vanilla.
pub fn queens_bay_soldier() -> CardDefinition {
    creature("Queen's Bay Soldier", cost(&[generic(1), b()]), vec![CreatureType::Vampire, CreatureType::Soldier], 2, 2)
}

/// Seer of the Last Tomorrow — {2}{U} 1/4. {U}, {T}, Discard a card: Target player mills three cards.
pub fn seer_of_the_last_tomorrow() -> CardDefinition {
    CardDefinition { activated_abilities: vec![ActivatedAbility { tap_cost: true, discard_cost: Some((R::Any, 1)), ..act(cost(&[u()]), Effect::Mill { who: target_filtered(R::Player), amount: Value::Const(3) }) }], ..creature("Seer of the Last Tomorrow", cost(&[generic(2), u()]), vec![CreatureType::Snake, CreatureType::Cleric], 1, 4) }
}

/// Rhox War Monk — {G}{W}{U} 3/4. Lifelink
pub fn rhox_war_monk() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Lifelink], ..creature("Rhox War Monk", cost(&[g(), w(), u()]), vec![CreatureType::Rhino, CreatureType::Monk], 3, 4) }
}

/// Segmented Krotiq — {5}{G} 6/5. Megamorph {6}{G}
pub fn segmented_krotiq() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Megamorph(cost(&[generic(6), g()]))], ..creature("Segmented Krotiq", cost(&[generic(5), g()]), vec![CreatureType::Insect], 6, 5) }
}

/// Niblis of Dusk — {2}{U} 2/1. Flying Prowess
pub fn niblis_of_dusk() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Flying, Keyword::Prowess], ..creature("Niblis of Dusk", cost(&[generic(2), u()]), vec![CreatureType::Spirit], 2, 1) }
}

/// Vampire Champion — {3}{B} 3/3. Deathtouch
pub fn vampire_champion() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Deathtouch], ..creature("Vampire Champion", cost(&[generic(3), b()]), vec![CreatureType::Vampire, CreatureType::Soldier], 3, 3) }
}

/// Nimble Birdsticker — {2}{R} 2/3. Reach
pub fn nimble_birdsticker() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Reach], ..creature("Nimble Birdsticker", cost(&[generic(2), r()]), vec![CreatureType::Goblin], 2, 3) }
}

/// Blood Ogre — {2}{R} 2/2. Bloodthirst 1 First strike
pub fn blood_ogre() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Bloodthirst(1), Keyword::FirstStrike], ..creature("Blood Ogre", cost(&[generic(2), r()]), vec![CreatureType::Ogre, CreatureType::Warrior], 2, 2) }
}

/// Nearheath Stalker — {4}{R} 4/1. Undying
pub fn nearheath_stalker() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Undying], ..creature("Nearheath Stalker", cost(&[generic(4), r()]), vec![CreatureType::Vampire, CreatureType::Rogue], 4, 1) }
}

/// Barbarian General — {4}{R} 3/2. Horsemanship
pub fn barbarian_general() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Horsemanship], ..creature("Barbarian General", cost(&[generic(4), r()]), vec![CreatureType::Human, CreatureType::Barbarian, CreatureType::Soldier], 3, 2) }
}

/// Darkslick Drake — {2}{U}{U} 2/4. Flying When this creature dies, draw a card.
pub fn darkslick_drake() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Flying], triggered_abilities: vec![on_dies(draw(1))], ..creature("Darkslick Drake", cost(&[generic(2), u(), u()]), vec![CreatureType::Phyrexian, CreatureType::Drake], 2, 4) }
}

/// Vampire Warlord — {4}{B} 4/2. Sacrifice another creature: Regenerate this creature.
pub fn vampire_warlord() -> CardDefinition {
    CardDefinition { activated_abilities: vec![ActivatedAbility { sac_other_filter: Some((R::Creature, 1)), ..act(ManaCost::default(), Effect::Regenerate { what: Selector::This }) }], ..creature("Vampire Warlord", cost(&[generic(4), b()]), vec![CreatureType::Vampire, CreatureType::Warrior], 4, 2) }
}

/// Gorger Wurm — {3}{R}{G} 5/5. Devour 1
pub fn gorger_wurm() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Devour(1)], ..creature("Gorger Wurm", cost(&[generic(3), r(), g()]), vec![CreatureType::Wurm], 5, 5) }
}

/// Ringwarden Owl — {3}{U}{U} 3/3. Flying Prowess
pub fn ringwarden_owl() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Flying, Keyword::Prowess], ..creature("Ringwarden Owl", cost(&[generic(3), u(), u()]), vec![CreatureType::Bird], 3, 3) }
}

/// Ember Weaver — {2}{G} 2/3. Reach As long as you control a red permanent, this creature gets +1/+0 and has first strike.
pub fn ember_weaver() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Reach], static_abilities: vec![static_ab("As long as you control a red permanent, this creature gets +1/+0 and has first strike.", StaticEffect::PumpSelfIf { condition: controls(R::Permanent.and(R::HasColor(Color::Red))), power: 1, toughness: 0, keywords: vec![Keyword::FirstStrike] })], ..creature("Ember Weaver", cost(&[generic(2), g()]), vec![CreatureType::Spider], 2, 3) }
}

/// Scrapskin Drake — {2}{U} 2/3. Flying This creature can block only creatures with flying.
pub fn scrapskin_drake() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Flying, Keyword::CanBlockOnlyFlying], ..creature("Scrapskin Drake", cost(&[generic(2), u()]), vec![CreatureType::Zombie, CreatureType::Drake], 2, 3) }
}

/// Propeller Pioneer — {3}{W} 2/1. Flying Fabricate 1
pub fn propeller_pioneer() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Flying], triggered_abilities: vec![fabricate(1)], ..creature("Propeller Pioneer", cost(&[generic(3), w()]), vec![CreatureType::Human, CreatureType::Artificer], 2, 1) }
}

/// Roc Hunter — {1}{R} 3/1. Reach
pub fn roc_hunter() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Reach], ..creature("Roc Hunter", cost(&[generic(1), r()]), vec![CreatureType::Human, CreatureType::Soldier], 3, 1) }
}

/// Watcher in the Mist — {3}{U}{U} 3/4. Flying When this creature enters, surveil 2.
pub fn watcher_in_the_mist() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Flying], triggered_abilities: vec![etb(Effect::Surveil { who: PlayerRef::You, amount: Value::Const(2) })], ..creature("Watcher in the Mist", cost(&[generic(3), u(), u()]), vec![CreatureType::Spirit], 3, 4) }
}

/// Scrounger of Souls — {4}{B} 3/4. Lifelink
pub fn scrounger_of_souls() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Lifelink], ..creature("Scrounger of Souls", cost(&[generic(4), b()]), vec![CreatureType::Horror], 3, 4) }
}

/// Aven Battle Priest — {5}{W} 3/3. Flying When this creature enters, you gain 3 life.
pub fn aven_battle_priest() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Flying], triggered_abilities: vec![etb(gain(3))], ..creature("Aven Battle Priest", cost(&[generic(5), w()]), vec![CreatureType::Bird, CreatureType::Cleric], 3, 3) }
}

/// Colorful Feiyi Sparrow — {1}{W} 1/3. Flying
pub fn colorful_feiyi_sparrow() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Flying], ..creature("Colorful Feiyi Sparrow", cost(&[generic(1), w()]), vec![CreatureType::Bird], 1, 3) }
}

/// Naga Oracle — {3}{U} 2/4. When this creature enters, surveil 3.
pub fn naga_oracle() -> CardDefinition {
    CardDefinition { triggered_abilities: vec![etb(Effect::Surveil { who: PlayerRef::You, amount: Value::Const(3) })], ..creature("Naga Oracle", cost(&[generic(3), u()]), vec![CreatureType::Snake, CreatureType::Cleric], 2, 4) }
}

/// Two-Headed Zombie — {3}{B} 4/2. Menace
pub fn two_headed_zombie() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Menace], ..creature("Two-Headed Zombie", cost(&[generic(3), b()]), vec![CreatureType::Zombie], 4, 2) }
}

/// Rhox Maulers — {4}{G} 4/4. Trample Renown 2
pub fn rhox_maulers() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Trample], triggered_abilities: vec![renown(2)], ..creature("Rhox Maulers", cost(&[generic(4), g()]), vec![CreatureType::Rhino, CreatureType::Soldier], 4, 4) }
}

/// Neurok Replica — {3} 1/4. {1}{U}, Sacrifice this creature: Return target creature to its owner's hand.
pub fn neurok_replica() -> CardDefinition {
    CardDefinition { card_types: vec![CardType::Artifact, CardType::Creature], activated_abilities: vec![ActivatedAbility { sac_cost: true, ..act(cost(&[generic(1), u()]), to_hand(target_filtered(R::Creature))) }], ..creature("Neurok Replica", cost(&[generic(3)]), vec![CreatureType::Wizard], 1, 4) }
}

/// Masked Blackguard — {1}{B} 2/1. Flash {2}{B}: This creature gets +1/+1 until end of turn.
pub fn masked_blackguard() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Flash], activated_abilities: vec![act(cost(&[generic(2), b()]), pump(Selector::This, 1, 1))], ..creature("Masked Blackguard", cost(&[generic(1), b()]), vec![CreatureType::Human, CreatureType::Rogue], 2, 1) }
}

/// Giltgrove Stalker — {1}{G} 2/1. This creature can't be blocked by creatures with power 2 or less.
pub fn giltgrove_stalker() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::CantBeBlockedByPowerAtMost(2)], ..creature("Giltgrove Stalker", cost(&[generic(1), g()]), vec![CreatureType::Merfolk, CreatureType::Warrior], 2, 1) }
}

/// Aven Reedstalker — {3}{U} 2/3. Flash Flying
pub fn aven_reedstalker() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Flash, Keyword::Flying], ..creature("Aven Reedstalker", cost(&[generic(3), u()]), vec![CreatureType::Bird, CreatureType::Warrior], 2, 3) }
}

/// Nacatl Outlander — {R}{G} 2/2. Protection from blue
pub fn nacatl_outlander() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Protection(Color::Blue)], ..creature("Nacatl Outlander", cost(&[r(), g()]), vec![CreatureType::Cat, CreatureType::Scout], 2, 2) }
}

/// Hulking Devil — {3}{R} 5/2. Vanilla.
pub fn hulking_devil() -> CardDefinition {
    creature("Hulking Devil", cost(&[generic(3), r()]), vec![CreatureType::Devil], 5, 2)
}

/// Hostile Minotaur — {3}{R} 3/3. Haste
pub fn hostile_minotaur() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Haste], ..creature("Hostile Minotaur", cost(&[generic(3), r()]), vec![CreatureType::Minotaur], 3, 3) }
}

/// Jungle Lion — {G} 2/1. This creature can't block.
pub fn jungle_lion() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::CantBlock], ..creature("Jungle Lion", cost(&[g()]), vec![CreatureType::Cat], 2, 1) }
}

/// Valiant Guard — {W} 0/3. Vanilla.
pub fn valiant_guard() -> CardDefinition {
    creature("Valiant Guard", cost(&[w()]), vec![CreatureType::Human, CreatureType::Soldier], 0, 3)
}

/// Sentinels of Glen Elendra — {3}{U} 2/3. Flash Flying
pub fn sentinels_of_glen_elendra() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Flash, Keyword::Flying], ..creature("Sentinels of Glen Elendra", cost(&[generic(3), u()]), vec![CreatureType::Faerie, CreatureType::Soldier], 2, 3) }
}

/// Renegade Demon — {3}{B}{B} 5/3. Vanilla.
pub fn renegade_demon() -> CardDefinition {
    creature("Renegade Demon", cost(&[generic(3), b(), b()]), vec![CreatureType::Demon], 5, 3)
}

/// Magefire Wings — {U}{R}. Enchant creature Enchanted creature gets +2/+0 and has flying.
pub fn magefire_wings() -> CardDefinition {
    aura("Magefire Wings", cost(&[u(), r()]), R::Creature, EquipBonus { power: 2, toughness: 0, keywords: vec![Keyword::Flying], ..Default::default() })
}

/// Sea Gate Banneret — {W} 1/2. {4}{W}: Creatures you control get +1/+1 until end of turn.
pub fn sea_gate_banneret() -> CardDefinition {
    CardDefinition { activated_abilities: vec![act(cost(&[generic(4), w()]), pump(each(yours(R::Creature)), 1, 1))], ..creature("Sea Gate Banneret", cost(&[w()]), vec![CreatureType::Kor, CreatureType::Warrior], 1, 2) }
}

/// Stalker Hag — {B/G}{B/G}{B/G} 3/2. Swampwalk, forestwalk
pub fn stalker_hag() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Landwalk(LandType::Swamp), Keyword::Landwalk(LandType::Forest)], ..creature("Stalker Hag", cost(&[hybrid(Color::Black, Color::Green), hybrid(Color::Black, Color::Green), hybrid(Color::Black, Color::Green)]), vec![CreatureType::Hag], 3, 2) }
}

/// Vithian Renegades — {1}{R}{G} 3/2. When this creature enters, destroy target artifact.
pub fn vithian_renegades() -> CardDefinition {
    CardDefinition { triggered_abilities: vec![etb(Effect::Destroy { what: target_filtered(R::Artifact) })], ..creature("Vithian Renegades", cost(&[generic(1), r(), g()]), vec![CreatureType::Human, CreatureType::Shaman], 3, 2) }
}

/// Akroan Sergeant — {2}{R} 2/2. First strike Renown 1
pub fn akroan_sergeant() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::FirstStrike], triggered_abilities: vec![renown(1)], ..creature("Akroan Sergeant", cost(&[generic(2), r()]), vec![CreatureType::Human, CreatureType::Soldier], 2, 2) }
}

/// Turntimber Ascetic — {4}{G} 5/4. When this creature enters, you gain 3 life.
pub fn turntimber_ascetic() -> CardDefinition {
    CardDefinition { triggered_abilities: vec![etb(gain(3))], ..creature("Turntimber Ascetic", cost(&[generic(4), g()]), vec![CreatureType::Giant, CreatureType::Cleric], 5, 4) }
}

/// Carrion Screecher — {3}{B} 3/1. Flying
pub fn carrion_screecher() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Flying], ..creature("Carrion Screecher", cost(&[generic(3), b()]), vec![CreatureType::Zombie, CreatureType::Bird], 3, 1) }
}

/// Loxodon Line Breaker — {2}{W} 3/2. Vanilla.
pub fn loxodon_line_breaker() -> CardDefinition {
    creature("Loxodon Line Breaker", cost(&[generic(2), w()]), vec![CreatureType::Elephant, CreatureType::Soldier], 3, 2)
}

/// Imperial Lancer — {W} 1/1. This creature has double strike as long as you control a Dinosaur.
pub fn imperial_lancer() -> CardDefinition {
    CardDefinition { static_abilities: vec![static_ab("This creature has double strike as long as you control a Dinosaur.", StaticEffect::PumpSelfIf { condition: controls(R::HasCreatureType(CreatureType::Dinosaur)), power: 0, toughness: 0, keywords: vec![Keyword::DoubleStrike] })], ..creature("Imperial Lancer", cost(&[w()]), vec![CreatureType::Human, CreatureType::Knight], 1, 1) }
}

/// Bull Hippo — {3}{G} 3/3. Islandwalk
pub fn bull_hippo() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Landwalk(LandType::Island)], ..creature("Bull Hippo", cost(&[generic(3), g()]), vec![CreatureType::Hippo], 3, 3) }
}

/// Oxidda Scrapmelter — {3}{R} 3/3. When this creature enters, destroy target artifact.
pub fn oxidda_scrapmelter() -> CardDefinition {
    CardDefinition { triggered_abilities: vec![etb(Effect::Destroy { what: target_filtered(R::Artifact) })], ..creature("Oxidda Scrapmelter", cost(&[generic(3), r()]), vec![CreatureType::Beast], 3, 3) }
}

/// Zealous Guardian — {W/U} 1/1. Flash
pub fn zealous_guardian() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Flash], ..creature("Zealous Guardian", cost(&[hybrid(Color::White, Color::Blue)]), vec![CreatureType::Kithkin, CreatureType::Soldier], 1, 1) }
}

/// Rotcrown Ghoul — {4}{U} 3/3. When this creature dies, target player mills five cards.
pub fn rotcrown_ghoul() -> CardDefinition {
    CardDefinition { triggered_abilities: vec![on_dies(Effect::Mill { who: target_filtered(R::Player), amount: Value::Const(5) })], ..creature("Rotcrown Ghoul", cost(&[generic(4), u()]), vec![CreatureType::Zombie], 3, 3) }
}

/// Ravenous Harpy — {2}{B} 1/2. Flying {1}, Sacrifice another creature: Put a +1/+1 counter on this creature.
pub fn ravenous_harpy() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Flying], activated_abilities: vec![ActivatedAbility { sac_other_filter: Some((R::Creature, 1)), ..act(cost(&[generic(1)]), counters(Selector::This, 1)) }], ..creature("Ravenous Harpy", cost(&[generic(2), b()]), vec![CreatureType::Harpy], 1, 2) }
}

/// Norwood Archers — {3}{G} 3/3. Reach
pub fn norwood_archers() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Reach], ..creature("Norwood Archers", cost(&[generic(3), g()]), vec![CreatureType::Elf, CreatureType::Archer], 3, 3) }
}

/// Spiteflame Witch — {1}{B/R} 2/1. {B}{R}: Each player loses 1 life.
pub fn spiteflame_witch() -> CardDefinition {
    CardDefinition { activated_abilities: vec![act(cost(&[b(), r()]), Effect::LoseLife { who: Selector::Player(PlayerRef::EachPlayer), amount: Value::Const(1) })], ..creature("Spiteflame Witch", cost(&[generic(1), hybrid(Color::Black, Color::Red)]), vec![CreatureType::Elemental, CreatureType::Shaman], 2, 1) }
}

/// Sage's Knowledge — {2}{U}. Return target sorcery card from your graveyard to your hand.
pub fn sages_knowledge() -> CardDefinition {
    card("Sage's Knowledge", cost(&[generic(2), u()]), CardType::Sorcery, to_hand(target_filtered(R::HasCardType(CardType::Sorcery).from_your_graveyard())))
}

/// Ridged Kusite — {B} 1/1. {1}{B}, {T}, Discard a card: Target creature gets +1/+0 and gains first strike until end of turn.
pub fn ridged_kusite() -> CardDefinition {
    CardDefinition { activated_abilities: vec![ActivatedAbility { tap_cost: true, discard_cost: Some((R::Any, 1)), ..act(cost(&[generic(1), b()]), Effect::Seq(vec![pump(target_filtered(R::Creature), 1, 0), grant_eot(Selector::Target(0), Keyword::FirstStrike)])) }], ..creature("Ridged Kusite", cost(&[b()]), vec![CreatureType::Horror, CreatureType::Spellshaper], 1, 1) }
}

/// Riverwheel Aerialists — {5}{U} 4/5. Flying Prowess
pub fn riverwheel_aerialists() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Flying, Keyword::Prowess], ..creature("Riverwheel Aerialists", cost(&[generic(5), u()]), vec![CreatureType::Djinn, CreatureType::Monk], 4, 5) }
}

/// Kinsbaile Skirmisher — {1}{W} 2/2. When this creature enters, target creature gets +1/+1 until end of turn.
pub fn kinsbaile_skirmisher() -> CardDefinition {
    CardDefinition { triggered_abilities: vec![etb(pump(target_filtered(R::Creature), 1, 1))], ..creature("Kinsbaile Skirmisher", cost(&[generic(1), w()]), vec![CreatureType::Kithkin, CreatureType::Soldier], 2, 2) }
}

/// Desert Sandstorm — {2}{R}. Desert Sandstorm deals 1 damage to each creature.
pub fn desert_sandstorm() -> CardDefinition {
    card("Desert Sandstorm", cost(&[generic(2), r()]), CardType::Sorcery, deal(each(R::Creature), Value::Const(1)))
}

/// Prized Elephant — {3}{W} 3/3. This creature gets +1/+1 as long as you control a Forest. {G}: This creature gains trample until end of turn.
pub fn prized_elephant() -> CardDefinition {
    CardDefinition { static_abilities: vec![static_ab("This creature gets +1/+1 as long as you control a Forest.", StaticEffect::PumpSelfIf { condition: controls(R::HasLandType(LandType::Forest)), power: 1, toughness: 1, keywords: vec![] })], activated_abilities: vec![act(cost(&[g()]), grant_eot(Selector::This, Keyword::Trample))], ..creature("Prized Elephant", cost(&[generic(3), w()]), vec![CreatureType::Elephant], 3, 3) }
}

/// Adarkar Sentinel — {5} 3/3. {1}: This creature gets +0/+1 until end of turn.
pub fn adarkar_sentinel() -> CardDefinition {
    CardDefinition { card_types: vec![CardType::Artifact, CardType::Creature], activated_abilities: vec![act(cost(&[generic(1)]), pump(Selector::This, 0, 1))], ..creature("Adarkar Sentinel", cost(&[generic(5)]), vec![CreatureType::Soldier], 3, 3) }
}

/// Voiceless Spirit — {2}{W} 2/1. Flying, first strike
pub fn voiceless_spirit() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Flying, Keyword::FirstStrike], ..creature("Voiceless Spirit", cost(&[generic(2), w()]), vec![CreatureType::Spirit], 2, 1) }
}

/// Sensory Deprivation — {U}. Enchant creature Enchanted creature gets -3/-0.
pub fn sensory_deprivation() -> CardDefinition {
    aura("Sensory Deprivation", cost(&[u()]), R::Creature, EquipBonus { power: -3, toughness: 0, ..Default::default() })
}

/// Those Who Serve — {2}{W} 2/4. Vanilla.
pub fn those_who_serve() -> CardDefinition {
    creature("Those Who Serve", cost(&[generic(2), w()]), vec![CreatureType::Zombie], 2, 4)
}

/// Wolf Cove Villager — {W} 2/2. This creature enters tapped.
pub fn wolf_cove_villager() -> CardDefinition {
    CardDefinition { static_abilities: vec![crate::sets::enters_tapped()], ..creature("Wolf Cove Villager", cost(&[w()]), vec![CreatureType::Human, CreatureType::Peasant], 2, 2) }
}

/// Territorial Roc — {1}{W} 1/3. Flying
pub fn territorial_roc() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Flying], ..creature("Territorial Roc", cost(&[generic(1), w()]), vec![CreatureType::Bird], 1, 3) }
}

/// Straw Soldiers — {1}{U} 1/3. Vanilla.
pub fn straw_soldiers() -> CardDefinition {
    creature("Straw Soldiers", cost(&[generic(1), u()]), vec![CreatureType::Scarecrow, CreatureType::Soldier], 1, 3)
}

/// Bastion Inventor — {5}{U} 4/4. Improvise Hexproof
pub fn bastion_inventor() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Improvise, Keyword::Hexproof], ..creature("Bastion Inventor", cost(&[generic(5), u()]), vec![CreatureType::Vedalken, CreatureType::Artificer], 4, 4) }
}

/// Toucan-Puffin — {2}{W} 2/2. Flying When this creature enters, target creature you control gets +2/+0 until end of turn.
pub fn toucan_puffin() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Flying], triggered_abilities: vec![etb(pump(target_filtered(yours(R::Creature)), 2, 0))], ..creature("Toucan-Puffin", cost(&[generic(2), w()]), vec![CreatureType::Bird], 2, 2) }
}

/// Lance — {W}. Enchant creature Enchanted creature has first strike.
pub fn lance() -> CardDefinition {
    aura("Lance", cost(&[w()]), R::Creature, EquipBonus { keywords: vec![Keyword::FirstStrike], ..Default::default() })
}

/// Gale Swooper — {3}{W} 3/2. Flying When this creature enters, target creature gains flying until end of turn.
pub fn gale_swooper() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Flying], triggered_abilities: vec![etb(grant_eot(target_filtered(R::Creature), Keyword::Flying))], ..creature("Gale Swooper", cost(&[generic(3), w()]), vec![CreatureType::Griffin], 3, 2) }
}

/// Undersea Invader — {4}{U}{U} 5/6. Flash This creature enters tapped.
pub fn undersea_invader() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Flash], static_abilities: vec![crate::sets::enters_tapped()], ..creature("Undersea Invader", cost(&[generic(4), u(), u()]), vec![CreatureType::Giant, CreatureType::Rogue], 5, 6) }
}

/// Guise of Fire — {R}. Enchant creature Enchanted creature gets +1/-1 and attacks each combat if able.
pub fn guise_of_fire() -> CardDefinition {
    aura("Guise of Fire", cost(&[r()]), R::Creature, EquipBonus { power: 1, toughness: -1, keywords: vec![Keyword::MustAttack], ..Default::default() })
}

/// Shambling Ghoul — {1}{B} 2/3. This creature enters tapped.
pub fn shambling_ghoul() -> CardDefinition {
    CardDefinition { static_abilities: vec![crate::sets::enters_tapped()], ..creature("Shambling Ghoul", cost(&[generic(1), b()]), vec![CreatureType::Zombie], 2, 3) }
}

/// Wildwood Patrol — {2}{G} 4/2. Trample
pub fn wildwood_patrol() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Trample], ..creature("Wildwood Patrol", cost(&[generic(2), g()]), vec![CreatureType::Centaur, CreatureType::Scout], 4, 2) }
}

/// Grixis Battlemage — {2}{B} 2/2. {U}, {T}: Draw a card, then discard a card. {R}, {T}: Target creature can't block this turn.
pub fn grixis_battlemage() -> CardDefinition {
    CardDefinition { activated_abilities: vec![ActivatedAbility { tap_cost: true, ..act(cost(&[u()]), Effect::Seq(vec![draw(1), Effect::Discard { who: Selector::You, amount: Value::ONE, random: false }])) }, ActivatedAbility { tap_cost: true, ..act(cost(&[r()]), grant_eot(target_filtered(R::Creature), Keyword::CantBlock)) }], ..creature("Grixis Battlemage", cost(&[generic(2), b()]), vec![CreatureType::Human, CreatureType::Wizard], 2, 2) }
}

/// Outland Boar — {2}{R}{G} 4/4. This creature can't be blocked by creatures with power 2 or less.
pub fn outland_boar() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::CantBeBlockedByPowerAtMost(2)], ..creature("Outland Boar", cost(&[generic(2), r(), g()]), vec![CreatureType::Boar], 4, 4) }
}

/// Niblis of the Mist — {2}{W} 2/1. Flying When this creature enters, you may tap target creature.
pub fn niblis_of_the_mist() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Flying], triggered_abilities: vec![etb(may("Tap target creature?", Effect::Tap { what: target_filtered(R::Creature) }))], ..creature("Niblis of the Mist", cost(&[generic(2), w()]), vec![CreatureType::Spirit], 2, 1) }
}

/// Gore Swine — {2}{R} 4/1. Vanilla.
pub fn gore_swine() -> CardDefinition {
    creature("Gore Swine", cost(&[generic(2), r()]), vec![CreatureType::Boar], 4, 1)
}

/// Seagraf Skaab — {1}{U} 1/3. Vanilla.
pub fn seagraf_skaab() -> CardDefinition {
    creature("Seagraf Skaab", cost(&[generic(1), u()]), vec![CreatureType::Zombie], 1, 3)
}

/// Regathan Firecat — {2}{R} 4/1. Vanilla.
pub fn regathan_firecat() -> CardDefinition {
    creature("Regathan Firecat", cost(&[generic(2), r()]), vec![CreatureType::Elemental, CreatureType::Cat], 4, 1)
}

/// Primal Huntbeast — {3}{G} 3/3. Hexproof
pub fn primal_huntbeast() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Hexproof], ..creature("Primal Huntbeast", cost(&[generic(3), g()]), vec![CreatureType::Beast], 3, 3) }
}

/// Order of Leitbur — {W}{W} 2/1. Protection from black {W}: This creature gains first strike until end of turn. {W}{W}: This creature gets +1/+0 until end of turn.
pub fn order_of_leitbur() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Protection(Color::Black)], activated_abilities: vec![act(cost(&[w()]), grant_eot(Selector::This, Keyword::FirstStrike)), act(cost(&[w(), w()]), pump(Selector::This, 1, 0))], ..creature("Order of Leitbur", cost(&[w(), w()]), vec![CreatureType::Human, CreatureType::Cleric, CreatureType::Knight], 2, 1) }
}

/// Zombie Outlander — {U}{B} 2/2. Protection from green
pub fn zombie_outlander() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Protection(Color::Green)], ..creature("Zombie Outlander", cost(&[u(), b()]), vec![CreatureType::Zombie, CreatureType::Scout], 2, 2) }
}

/// Flinthoof Boar — {1}{G} 2/2. This creature gets +1/+1 as long as you control a Mountain. {R}: This creature gains haste until end of turn.
pub fn flinthoof_boar() -> CardDefinition {
    CardDefinition { static_abilities: vec![static_ab("This creature gets +1/+1 as long as you control a Mountain.", StaticEffect::PumpSelfIf { condition: controls(R::HasLandType(LandType::Mountain)), power: 1, toughness: 1, keywords: vec![] })], activated_abilities: vec![act(cost(&[r()]), grant_eot(Selector::This, Keyword::Haste))], ..creature("Flinthoof Boar", cost(&[generic(1), g()]), vec![CreatureType::Boar], 2, 2) }
}

/// Minotaur Abomination — {4}{B}{B} 4/6. Vanilla.
pub fn minotaur_abomination() -> CardDefinition {
    creature("Minotaur Abomination", cost(&[generic(4), b(), b()]), vec![CreatureType::Zombie, CreatureType::Minotaur], 4, 6)
}

/// Shambling Remains — {1}{B}{R} 4/3. This creature can't block. Unearth {B}{R}
pub fn shambling_remains() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::CantBlock], activated_abilities: vec![unearth(cost(&[b(), r()]))], ..creature("Shambling Remains", cost(&[generic(1), b(), r()]), vec![CreatureType::Zombie, CreatureType::Horror], 4, 3) }
}

/// Gloomhunter — {2}{B} 2/1. Flying
pub fn gloomhunter() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Flying], ..creature("Gloomhunter", cost(&[generic(2), b()]), vec![CreatureType::Bat], 2, 1) }
}

/// War Oracle — {2}{W}{W} 3/3. Lifelink Renown 1
pub fn war_oracle() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Lifelink], triggered_abilities: vec![renown(1)], ..creature("War Oracle", cost(&[generic(2), w(), w()]), vec![CreatureType::Human, CreatureType::Cleric], 3, 3) }
}

/// Mountain Bandit — {R} 1/1. Haste
pub fn mountain_bandit() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Haste], ..creature("Mountain Bandit", cost(&[r()]), vec![CreatureType::Human, CreatureType::Soldier, CreatureType::Rogue], 1, 1) }
}

/// Bastion Enforcer — {2}{W} 3/2. Vanilla.
pub fn bastion_enforcer() -> CardDefinition {
    creature("Bastion Enforcer", cost(&[generic(2), w()]), vec![CreatureType::Dwarf, CreatureType::Soldier], 3, 2)
}

/// Mage-Ring Bully — {1}{R} 2/2. Prowess This creature attacks each combat if able.
pub fn mage_ring_bully() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Prowess, Keyword::MustAttack], ..creature("Mage-Ring Bully", cost(&[generic(1), r()]), vec![CreatureType::Human, CreatureType::Warrior], 2, 2) }
}

/// Vizzerdrix — {6}{U} 6/6. Vanilla.
pub fn vizzerdrix() -> CardDefinition {
    creature("Vizzerdrix", cost(&[generic(6), u()]), vec![CreatureType::Rabbit, CreatureType::Beast], 6, 6)
}

/// Kraul Raider — {2}{B} 2/3. Menace
pub fn kraul_raider() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Menace], ..creature("Kraul Raider", cost(&[generic(2), b()]), vec![CreatureType::Insect, CreatureType::Warrior], 2, 3) }
}

/// Gilded Sentinel — {4} 3/3. Vanilla.
pub fn gilded_sentinel() -> CardDefinition {
    CardDefinition { card_types: vec![CardType::Artifact, CardType::Creature], ..creature("Gilded Sentinel", cost(&[generic(4)]), vec![CreatureType::Golem], 3, 3) }
}

/// Inescapable Brute — {5}{R} 3/3. Wither This creature must be blocked if able.
pub fn inescapable_brute() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Wither, Keyword::MustBeBlocked], ..creature("Inescapable Brute", cost(&[generic(5), r()]), vec![CreatureType::Giant, CreatureType::Warrior], 3, 3) }
}

/// Zodiac Snake — {2}{B} 2/2. Swampwalk
pub fn zodiac_snake() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Landwalk(LandType::Swamp)], ..creature("Zodiac Snake", cost(&[generic(2), b()]), vec![CreatureType::Snake], 2, 2) }
}

/// Crooked Custodian — {1}{B} 3/2. This creature enters tapped.
pub fn crooked_custodian() -> CardDefinition {
    CardDefinition { static_abilities: vec![crate::sets::enters_tapped()], ..creature("Crooked Custodian", cost(&[generic(1), b()]), vec![CreatureType::Ogre, CreatureType::Rogue], 3, 2) }
}

/// Goblin Outlander — {B}{R} 2/2. Protection from white
pub fn goblin_outlander() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Protection(Color::White)], ..creature("Goblin Outlander", cost(&[b(), r()]), vec![CreatureType::Goblin, CreatureType::Scout], 2, 2) }
}

/// Enraged Giant — {5}{R} 4/4. Improvise Trample, haste
pub fn enraged_giant() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Improvise, Keyword::Trample, Keyword::Haste], ..creature("Enraged Giant", cost(&[generic(5), r()]), vec![CreatureType::Giant], 4, 4) }
}

/// Sidisi's Pet — {3}{B} 1/4. Lifelink Morph {1}{B}
pub fn sidisis_pet() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Lifelink, Keyword::Morph(cost(&[generic(1), b()]))], ..creature("Sidisi's Pet", cost(&[generic(3), b()]), vec![CreatureType::Zombie, CreatureType::Ape], 1, 4) }
}

/// Bull Cerodon — {4}{R}{W} 5/5. Vigilance, haste
pub fn bull_cerodon() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Vigilance, Keyword::Haste], ..creature("Bull Cerodon", cost(&[generic(4), r(), w()]), vec![CreatureType::Beast], 5, 5) }
}

/// Weldfast Monitor — {3} 3/2. {R}: This creature gains menace until end of turn.
pub fn weldfast_monitor() -> CardDefinition {
    CardDefinition { card_types: vec![CardType::Artifact, CardType::Creature], activated_abilities: vec![act(cost(&[r()]), grant_eot(Selector::This, Keyword::Menace))], ..creature("Weldfast Monitor", cost(&[generic(3)]), vec![CreatureType::Lizard], 3, 2) }
}

/// Valley Dasher — {1}{R} 2/2. Haste This creature attacks each combat if able.
pub fn valley_dasher() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Haste, Keyword::MustAttack], ..creature("Valley Dasher", cost(&[generic(1), r()]), vec![CreatureType::Human, CreatureType::Berserker], 2, 2) }
}

/// Flowstone Kavu — {2}{R} 2/3. Menace {R}: This creature gets +1/-1 until end of turn.
pub fn flowstone_kavu() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Menace], activated_abilities: vec![act(cost(&[r()]), pump(Selector::This, 1, -1))], ..creature("Flowstone Kavu", cost(&[generic(2), r()]), vec![CreatureType::Kavu], 2, 3) }
}

/// Ambitious Aetherborn — {4}{B} 4/3. Fabricate 1
pub fn ambitious_aetherborn() -> CardDefinition {
    CardDefinition { triggered_abilities: vec![fabricate(1)], ..creature("Ambitious Aetherborn", cost(&[generic(4), b()]), vec![CreatureType::Aetherborn, CreatureType::Artificer], 4, 3) }
}

/// Enatu Golem — {6} 3/5. When this creature dies, you gain 4 life.
pub fn enatu_golem() -> CardDefinition {
    CardDefinition { card_types: vec![CardType::Artifact, CardType::Creature], triggered_abilities: vec![on_dies(gain(4))], ..creature("Enatu Golem", cost(&[generic(6)]), vec![CreatureType::Golem], 3, 5) }
}

/// Hurler Cyclops — {3}{R}{R} 5/4. {1}, Sacrifice another creature: This creature deals 1 damage to any target.
pub fn hurler_cyclops() -> CardDefinition {
    CardDefinition { activated_abilities: vec![ActivatedAbility { sac_other_filter: Some((R::Creature, 1)), ..act(cost(&[generic(1)]), deal(target_any(), Value::Const(1))) }], ..creature("Hurler Cyclops", cost(&[generic(3), r(), r()]), vec![CreatureType::Cyclops], 5, 4) }
}

/// Zombie Goliath — {4}{B} 4/3. Vanilla.
pub fn zombie_goliath() -> CardDefinition {
    creature("Zombie Goliath", cost(&[generic(4), b()]), vec![CreatureType::Zombie, CreatureType::Giant], 4, 3)
}

/// Sultai Scavenger — {5}{B} 3/3. Delve Flying
pub fn sultai_scavenger() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Delve, Keyword::Flying], ..creature("Sultai Scavenger", cost(&[generic(5), b()]), vec![CreatureType::Bird, CreatureType::Warrior], 3, 3) }
}

/// Kederekt Creeper — {U}{B}{R} 2/3. Menace Deathtouch
pub fn kederekt_creeper() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Menace, Keyword::Deathtouch], ..creature("Kederekt Creeper", cost(&[u(), b(), r()]), vec![CreatureType::Horror], 2, 3) }
}

/// Kelinore Bat — {2}{B} 2/1. Flying
pub fn kelinore_bat() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Flying], ..creature("Kelinore Bat", cost(&[generic(2), b()]), vec![CreatureType::Bat], 2, 1) }
}

/// Yellow Scarves General — {3}{R} 2/2. Horsemanship This creature can't block.
pub fn yellow_scarves_general() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Horsemanship, Keyword::CantBlock], ..creature("Yellow Scarves General", cost(&[generic(3), r()]), vec![CreatureType::Human, CreatureType::Soldier], 2, 2) }
}

/// Leonin Armorguard — {2}{G}{W} 3/3. When this creature enters, creatures you control get +1/+1 until end of turn.
pub fn leonin_armorguard() -> CardDefinition {
    CardDefinition { triggered_abilities: vec![etb(pump(each(yours(R::Creature)), 1, 1))], ..creature("Leonin Armorguard", cost(&[generic(2), g(), w()]), vec![CreatureType::Cat, CreatureType::Soldier], 3, 3) }
}

/// Wall of Pine Needles — {3}{G} 3/3. Defender {G}: Regenerate this creature.
pub fn wall_of_pine_needles() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Defender], activated_abilities: vec![act(cost(&[g()]), Effect::Regenerate { what: Selector::This })], ..creature("Wall of Pine Needles", cost(&[generic(3), g()]), vec![CreatureType::Plant, CreatureType::Wall], 3, 3) }
}

/// Flamekin Spitfire — {1}{R} 1/1. {3}{R}: This creature deals 1 damage to any target.
pub fn flamekin_spitfire() -> CardDefinition {
    CardDefinition { activated_abilities: vec![act(cost(&[generic(3), r()]), deal(target_any(), Value::Const(1)))], ..creature("Flamekin Spitfire", cost(&[generic(1), r()]), vec![CreatureType::Elemental, CreatureType::Shaman], 1, 1) }
}

/// Aven Sentry — {3}{W} 3/2. Flying
pub fn aven_sentry() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Flying], ..creature("Aven Sentry", cost(&[generic(3), w()]), vec![CreatureType::Bird, CreatureType::Soldier], 3, 2) }
}

/// Thraben Purebloods — {4}{W} 3/5. Vanilla.
pub fn thraben_purebloods() -> CardDefinition {
    creature("Thraben Purebloods", cost(&[generic(4), w()]), vec![CreatureType::Dog], 3, 5)
}

/// Spiderwig Boggart — {2}{B} 2/2. When this creature enters, target creature gains fear until end of turn.
pub fn spiderwig_boggart() -> CardDefinition {
    CardDefinition { triggered_abilities: vec![etb(grant_eot(target_filtered(R::Creature), Keyword::Fear))], ..creature("Spiderwig Boggart", cost(&[generic(2), b()]), vec![CreatureType::Goblin, CreatureType::Shaman], 2, 2) }
}

/// Axegrinder Giant — {4}{R}{R} 6/4. Vanilla.
pub fn axegrinder_giant() -> CardDefinition {
    creature("Axegrinder Giant", cost(&[generic(4), r(), r()]), vec![CreatureType::Giant, CreatureType::Warrior], 6, 4)
}

/// Elegant Edgecrafters — {4}{G}{G} 3/4. This creature can't be blocked by creatures with power 2 or less. Fabricate 2
pub fn elegant_edgecrafters() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::CantBeBlockedByPowerAtMost(2)], triggered_abilities: vec![fabricate(2)], ..creature("Elegant Edgecrafters", cost(&[generic(4), g(), g()]), vec![CreatureType::Elf, CreatureType::Artificer], 3, 4) }
}

/// Angel of Light — {4}{W} 3/3. Flying, vigilance
pub fn angel_of_light() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Flying, Keyword::Vigilance], ..creature("Angel of Light", cost(&[generic(4), w()]), vec![CreatureType::Angel], 3, 3) }
}

/// Sagu Archer — {4}{G} 2/5. Reach Morph {4}{G}
pub fn sagu_archer() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Reach, Keyword::Morph(cost(&[generic(4), g()]))], ..creature("Sagu Archer", cost(&[generic(4), g()]), vec![CreatureType::Snake, CreatureType::Archer], 2, 5) }
}

/// Frostwind Invoker — {4}{U} 3/3. Flying {8}: Creatures you control gain flying until end of turn.
pub fn frostwind_invoker() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Flying], activated_abilities: vec![act(cost(&[generic(8)]), grant_eot(each(yours(R::Creature)), Keyword::Flying))], ..creature("Frostwind Invoker", cost(&[generic(4), u()]), vec![CreatureType::Merfolk, CreatureType::Wizard], 3, 3) }
}

/// Undead Minotaur — {2}{B} 2/3. Vanilla.
pub fn undead_minotaur() -> CardDefinition {
    creature("Undead Minotaur", cost(&[generic(2), b()]), vec![CreatureType::Zombie, CreatureType::Minotaur], 2, 3)
}

/// Putrid Leech — {B}{G} 2/2. Pay 2 life: This creature gets +2/+2 until end of turn. Activate only once each turn.
pub fn putrid_leech() -> CardDefinition {
    CardDefinition { activated_abilities: vec![ActivatedAbility { life_cost: 2, once_per_turn: true, ..act(ManaCost::default(), pump(Selector::This, 2, 2)) }], ..creature("Putrid Leech", cost(&[b(), g()]), vec![CreatureType::Zombie, CreatureType::Leech], 2, 2) }
}

/// Alaborn Trooper — {2}{W} 2/3. Vanilla.
pub fn alaborn_trooper() -> CardDefinition {
    creature("Alaborn Trooper", cost(&[generic(2), w()]), vec![CreatureType::Human, CreatureType::Soldier], 2, 3)
}

/// Viashino Bladescout — {1}{R}{R} 2/1. Flash When this creature enters, target creature gains first strike until end of turn.
pub fn viashino_bladescout() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Flash], triggered_abilities: vec![etb(grant_eot(target_filtered(R::Creature), Keyword::FirstStrike))], ..creature("Viashino Bladescout", cost(&[generic(1), r(), r()]), vec![CreatureType::Lizard, CreatureType::Scout], 2, 1) }
}

/// Zephyr Net — {1}{U}. Enchant creature Enchanted creature has defender and flying.
pub fn zephyr_net() -> CardDefinition {
    aura("Zephyr Net", cost(&[generic(1), u()]), R::Creature, EquipBonus { keywords: vec![Keyword::Defender, Keyword::Flying], ..Default::default() })
}

/// Blind Phantasm — {2}{U} 2/3. Vanilla.
pub fn blind_phantasm() -> CardDefinition {
    creature("Blind Phantasm", cost(&[generic(2), u()]), vec![CreatureType::Illusion], 2, 3)
}

/// Jedit's Dragoons — {5}{W} 2/5. Vigilance When this creature enters, you gain 4 life.
pub fn jedits_dragoons() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Vigilance], triggered_abilities: vec![etb(gain(4))], ..creature("Jedit's Dragoons", cost(&[generic(5), w()]), vec![CreatureType::Cat, CreatureType::Soldier], 2, 5) }
}

/// Thunder Wall — {1}{U}{U} 0/2. Defender Flying {U}: This creature gets +1/+1 until end of turn.
pub fn thunder_wall() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Defender, Keyword::Flying], activated_abilities: vec![act(cost(&[u()]), pump(Selector::This, 1, 1))], ..creature("Thunder Wall", cost(&[generic(1), u(), u()]), vec![CreatureType::Wall], 0, 2) }
}

/// Vampire Revenant — {3}{B} 3/1. Flying
pub fn vampire_revenant() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Flying], ..creature("Vampire Revenant", cost(&[generic(3), b()]), vec![CreatureType::Vampire, CreatureType::Spirit], 3, 1) }
}

/// Akoum Boulderfoot — {4}{R}{R} 4/5. When this creature enters, it deals 1 damage to any target.
pub fn akoum_boulderfoot() -> CardDefinition {
    CardDefinition { triggered_abilities: vec![etb(deal(target_any(), Value::Const(1)))], ..creature("Akoum Boulderfoot", cost(&[generic(4), r(), r()]), vec![CreatureType::Giant, CreatureType::Warrior], 4, 5) }
}

/// Orcish Bloodpainter — {2}{R} 2/1. {T}, Sacrifice a creature: This creature deals 1 damage to any target.
pub fn orcish_bloodpainter() -> CardDefinition {
    CardDefinition { activated_abilities: vec![ActivatedAbility { tap_cost: true, sac_other_filter: Some((R::Creature, 1)), sac_other_may_be_source: true, ..act(ManaCost::default(), deal(target_any(), Value::Const(1))) }], ..creature("Orcish Bloodpainter", cost(&[generic(2), r()]), vec![CreatureType::Orc, CreatureType::Shaman], 2, 1) }
}

/// Charging Binox — {7}{G} 7/5. Assist Trample
pub fn charging_binox() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Assist, Keyword::Trample], ..creature("Charging Binox", cost(&[generic(7), g()]), vec![CreatureType::Beast], 7, 5) }
}

/// Riveteers Initiate — {1}{R} 2/2. {1}{B/G}: This creature gains deathtouch until end of turn.
pub fn riveteers_initiate() -> CardDefinition {
    CardDefinition { activated_abilities: vec![act(cost(&[generic(1), hybrid(Color::Black, Color::Green)]), grant_eot(Selector::This, Keyword::Deathtouch))], ..creature("Riveteers Initiate", cost(&[generic(1), r()]), vec![CreatureType::Lizard, CreatureType::Citizen], 2, 2) }
}

/// Icatian Scout — {W} 1/1. {1}, {T}: Target creature gains first strike until end of turn.
pub fn icatian_scout() -> CardDefinition {
    CardDefinition { activated_abilities: vec![ActivatedAbility { tap_cost: true, ..act(cost(&[generic(1)]), grant_eot(target_filtered(R::Creature), Keyword::FirstStrike)) }], ..creature("Icatian Scout", cost(&[w()]), vec![CreatureType::Human, CreatureType::Soldier, CreatureType::Scout], 1, 1) }
}

/// Pterodon Knight — {3}{W} 3/3. This creature has flying as long as you control a Dinosaur.
pub fn pterodon_knight() -> CardDefinition {
    CardDefinition { static_abilities: vec![static_ab("This creature has flying as long as you control a Dinosaur.", StaticEffect::PumpSelfIf { condition: controls(R::HasCreatureType(CreatureType::Dinosaur)), power: 0, toughness: 0, keywords: vec![Keyword::Flying] })], ..creature("Pterodon Knight", cost(&[generic(3), w()]), vec![CreatureType::Human, CreatureType::Knight], 3, 3) }
}

/// Ixalli's Keeper — {1}{G} 2/2. {7}{G}, {T}, Sacrifice this creature: Target creature gets +5/+5 and gains trample until end of turn.
pub fn ixallis_keeper() -> CardDefinition {
    CardDefinition { activated_abilities: vec![ActivatedAbility { tap_cost: true, sac_cost: true, ..act(cost(&[generic(7), g()]), Effect::Seq(vec![pump(target_filtered(R::Creature), 5, 5), grant_eot(Selector::Target(0), Keyword::Trample)])) }], ..creature("Ixalli's Keeper", cost(&[generic(1), g()]), vec![CreatureType::Human, CreatureType::Shaman], 2, 2) }
}

/// Wild Ox — {3}{G} 3/3. Swampwalk
pub fn wild_ox() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Landwalk(LandType::Swamp)], ..creature("Wild Ox", cost(&[generic(3), g()]), vec![CreatureType::Ox], 3, 3) }
}

/// Toxic Abomination — {1}{B} 3/2. When this creature enters, you lose 2 life.
pub fn toxic_abomination() -> CardDefinition {
    CardDefinition { triggered_abilities: vec![etb(Effect::LoseLife { who: Selector::You, amount: Value::Const(2) })], ..creature("Toxic Abomination", cost(&[generic(1), b()]), vec![CreatureType::Phyrexian, CreatureType::Zombie], 3, 2) }
}

/// Fomori Nomad — {4}{R} 4/4. Vanilla.
pub fn fomori_nomad() -> CardDefinition {
    creature("Fomori Nomad", cost(&[generic(4), r()]), vec![CreatureType::Nomad, CreatureType::Giant], 4, 4)
}

/// Sweatworks Brawler — {3}{R} 3/3. Improvise Menace
pub fn sweatworks_brawler() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Improvise, Keyword::Menace], ..creature("Sweatworks Brawler", cost(&[generic(3), r()]), vec![CreatureType::Human, CreatureType::Artificer], 3, 3) }
}

/// Norwood Riders — {3}{G} 3/3. This creature can't be blocked by more than one creature.
pub fn norwood_riders() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::CantBeBlockedByMoreThanOne], ..creature("Norwood Riders", cost(&[generic(3), g()]), vec![CreatureType::Elf], 3, 3) }
}

/// Wasp Lancer — {U/B}{U/B}{U/B} 3/2. Flying
pub fn wasp_lancer() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Flying], ..creature("Wasp Lancer", cost(&[hybrid(Color::Blue, Color::Black), hybrid(Color::Blue, Color::Black), hybrid(Color::Blue, Color::Black)]), vec![CreatureType::Faerie, CreatureType::Soldier], 3, 2) }
}

/// Wall of Lava — {1}{R}{R} 1/3. Defender {R}: This creature gets +1/+1 until end of turn.
pub fn wall_of_lava() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Defender], activated_abilities: vec![act(cost(&[r()]), pump(Selector::This, 1, 1))], ..creature("Wall of Lava", cost(&[generic(1), r(), r()]), vec![CreatureType::Wall], 1, 3) }
}

/// Headwater Sentries — {3}{U} 2/5. Vanilla.
pub fn headwater_sentries() -> CardDefinition {
    creature("Headwater Sentries", cost(&[generic(3), u()]), vec![CreatureType::Merfolk, CreatureType::Warrior], 2, 5)
}

/// Goblin Bully — {1}{R} 2/1. Vanilla.
pub fn goblin_bully() -> CardDefinition {
    creature("Goblin Bully", cost(&[generic(1), r()]), vec![CreatureType::Goblin], 2, 1)
}

/// Battleflight Eagle — {4}{W} 2/2. Flying When this creature enters, target creature gets +2/+2 and gains flying until end of turn.
pub fn battleflight_eagle() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Flying], triggered_abilities: vec![etb(Effect::Seq(vec![pump(target_filtered(R::Creature), 2, 2), grant_eot(Selector::Target(0), Keyword::Flying)]))], ..creature("Battleflight Eagle", cost(&[generic(4), w()]), vec![CreatureType::Bird], 2, 2) }
}

/// Zodiac Tiger — {2}{G}{G} 3/4. Forestwalk
pub fn zodiac_tiger() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Landwalk(LandType::Forest)], ..creature("Zodiac Tiger", cost(&[generic(2), g(), g()]), vec![CreatureType::Cat], 3, 4) }
}

/// Hornet Harasser — {2}{B}{B} 2/2. When this creature dies, target creature gets -2/-2 until end of turn.
pub fn hornet_harasser() -> CardDefinition {
    CardDefinition { triggered_abilities: vec![on_dies(pump(target_filtered(R::Creature), -2, -2))], ..creature("Hornet Harasser", cost(&[generic(2), b(), b()]), vec![CreatureType::Goblin, CreatureType::Shaman], 2, 2) }
}

/// Skirsdag Cultist — {2}{R}{R} 2/2. {R}, {T}, Sacrifice a creature: This creature deals 2 damage to any target.
pub fn skirsdag_cultist() -> CardDefinition {
    CardDefinition { activated_abilities: vec![ActivatedAbility { tap_cost: true, sac_other_filter: Some((R::Creature, 1)), sac_other_may_be_source: true, ..act(cost(&[r()]), deal(target_any(), Value::Const(2))) }], ..creature("Skirsdag Cultist", cost(&[generic(2), r(), r()]), vec![CreatureType::Human, CreatureType::Shaman], 2, 2) }
}

/// Talon Trooper — {1}{W}{U} 2/3. Flying
pub fn talon_trooper() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Flying], ..creature("Talon Trooper", cost(&[generic(1), w(), u()]), vec![CreatureType::Bird, CreatureType::Scout], 2, 3) }
}

/// Starlit Angel — {3}{W}{W} 3/4. Flying
pub fn starlit_angel() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Flying], ..creature("Starlit Angel", cost(&[generic(3), w(), w()]), vec![CreatureType::Angel], 3, 4) }
}

/// Wings of Aesthir — {W}{U}. Enchant creature Enchanted creature gets +1/+0 and has flying and first strike.
pub fn wings_of_aesthir() -> CardDefinition {
    aura("Wings of Aesthir", cost(&[w(), u()]), R::Creature, EquipBonus { power: 1, toughness: 0, keywords: vec![Keyword::Flying, Keyword::FirstStrike], ..Default::default() })
}

/// Thraben Valiant — {1}{W} 2/1. Vigilance
pub fn thraben_valiant() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Vigilance], ..creature("Thraben Valiant", cost(&[generic(1), w()]), vec![CreatureType::Human, CreatureType::Soldier], 2, 1) }
}

/// Deception — {2}{B}. Target opponent discards two cards.
pub fn deception() -> CardDefinition {
    card("Deception", cost(&[generic(2), b()]), CardType::Sorcery, Effect::Discard { who: target_filtered(R::OpponentPlayer), amount: Value::Const(2), random: false })
}

/// Spiked Baloth — {3}{G} 4/2. Trample
pub fn spiked_baloth() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Trample], ..creature("Spiked Baloth", cost(&[generic(3), g()]), vec![CreatureType::Beast], 4, 2) }
}

/// Crabapple Cohort — {4}{G} 4/4. This creature gets +1/+1 as long as you control another green creature.
pub fn crabapple_cohort() -> CardDefinition {
    CardDefinition { static_abilities: vec![static_ab("This creature gets +1/+1 as long as you control another green creature.", StaticEffect::PumpSelfIf { condition: controls(R::Permanent.and(R::HasColor(Color::Green)).and(R::Creature).and(R::OtherThanSource)), power: 1, toughness: 1, keywords: vec![] })], ..creature("Crabapple Cohort", cost(&[generic(4), g()]), vec![CreatureType::Treefolk, CreatureType::Warrior], 4, 4) }
}

/// Ogre Arsonist — {4}{R} 3/3. When this creature enters, destroy target land.
pub fn ogre_arsonist() -> CardDefinition {
    CardDefinition { triggered_abilities: vec![etb(Effect::Destroy { what: target_filtered(R::Land) })], ..creature("Ogre Arsonist", cost(&[generic(4), r()]), vec![CreatureType::Ogre], 3, 3) }
}

/// Revered Dead — {1}{W} 1/1. {W}: Regenerate this creature.
pub fn revered_dead() -> CardDefinition {
    CardDefinition { activated_abilities: vec![act(cost(&[w()]), Effect::Regenerate { what: Selector::This })], ..creature("Revered Dead", cost(&[generic(1), w()]), vec![CreatureType::Spirit, CreatureType::Soldier], 1, 1) }
}

/// Corrupted Harvester — {4}{B}{B} 6/3. {B}, Sacrifice a creature: Regenerate this creature.
pub fn corrupted_harvester() -> CardDefinition {
    CardDefinition { activated_abilities: vec![ActivatedAbility { sac_other_filter: Some((R::Creature, 1)), sac_other_may_be_source: true, ..act(cost(&[b()]), Effect::Regenerate { what: Selector::This }) }], ..creature("Corrupted Harvester", cost(&[generic(4), b(), b()]), vec![CreatureType::Phyrexian, CreatureType::Horror], 6, 3) }
}

/// Keen Glidemaster — {1}{U} 2/1. {2}{U}: Target creature gains flying until end of turn.
pub fn keen_glidemaster() -> CardDefinition {
    CardDefinition { activated_abilities: vec![act(cost(&[generic(2), u()]), grant_eot(target_filtered(R::Creature), Keyword::Flying))], ..creature("Keen Glidemaster", cost(&[generic(1), u()]), vec![CreatureType::Human, CreatureType::Soldier], 2, 1) }
}

/// Deft Duelist — {W}{U} 2/1. First strike Shroud
pub fn deft_duelist() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::FirstStrike, Keyword::Shroud], ..creature("Deft Duelist", cost(&[w(), u()]), vec![CreatureType::Human, CreatureType::Rogue], 2, 1) }
}

/// Malach of the Dawn — {2}{W}{W} 2/4. Flying {W}{W}{W}: Regenerate this creature.
pub fn malach_of_the_dawn() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Flying], activated_abilities: vec![act(cost(&[w(), w(), w()]), Effect::Regenerate { what: Selector::This })], ..creature("Malach of the Dawn", cost(&[generic(2), w(), w()]), vec![CreatureType::Angel], 2, 4) }
}

/// Odious Trow — {B/G} 1/1. {1}{B/G}: Regenerate this creature.
pub fn odious_trow() -> CardDefinition {
    CardDefinition { activated_abilities: vec![act(cost(&[generic(1), hybrid(Color::Black, Color::Green)]), Effect::Regenerate { what: Selector::This })], ..creature("Odious Trow", cost(&[hybrid(Color::Black, Color::Green)]), vec![CreatureType::Troll], 1, 1) }
}

/// Seasoned Marshal — {2}{W}{W} 2/2. Whenever this creature attacks, you may tap target creature.
pub fn seasoned_marshal() -> CardDefinition {
    CardDefinition { triggered_abilities: vec![on_attack(may("Tap target creature?", Effect::Tap { what: target_filtered(R::Creature) }))], ..creature("Seasoned Marshal", cost(&[generic(2), w(), w()]), vec![CreatureType::Human, CreatureType::Soldier], 2, 2) }
}

/// Wilt-Leaf Cavaliers — {G/W}{G/W}{G/W} 3/4. Vigilance
pub fn wilt_leaf_cavaliers() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Vigilance], ..creature("Wilt-Leaf Cavaliers", cost(&[hybrid(Color::Green, Color::White), hybrid(Color::Green, Color::White), hybrid(Color::Green, Color::White)]), vec![CreatureType::Elf, CreatureType::Knight], 3, 4) }
}

/// Spotted Griffin — {3}{W} 2/3. Flying
pub fn spotted_griffin() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Flying], ..creature("Spotted Griffin", cost(&[generic(3), w()]), vec![CreatureType::Griffin], 2, 3) }
}

/// Magma Hellion — {6}{R} 5/4. Assist Trample, haste
pub fn magma_hellion() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Assist, Keyword::Trample, Keyword::Haste], ..creature("Magma Hellion", cost(&[generic(6), r()]), vec![CreatureType::Hellion], 5, 4) }
}

/// Monster Mashup — {3}{R} 4/3. Reach Menace
pub fn monster_mashup() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Reach, Keyword::Menace], ..creature("Monster Mashup", cost(&[generic(3), r()]), vec![CreatureType::Werewolf, CreatureType::Fish, CreatureType::Zombie, CreatureType::Vampire], 4, 3) }
}

/// Ghirapur Osprey — {2}{W} 2/2. Flying
pub fn ghirapur_osprey() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Flying], ..creature("Ghirapur Osprey", cost(&[generic(2), w()]), vec![CreatureType::Bird], 2, 2) }
}

/// Douser of Lights — {4}{B} 4/5. Vanilla.
pub fn douser_of_lights() -> CardDefinition {
    creature("Douser of Lights", cost(&[generic(4), b()]), vec![CreatureType::Horror], 4, 5)
}

/// Chapel Geist — {1}{W}{W} 2/3. Flying
pub fn chapel_geist() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Flying], ..creature("Chapel Geist", cost(&[generic(1), w(), w()]), vec![CreatureType::Spirit], 2, 3) }
}

/// Jadecraft Artisan — {3}{G} 3/3. When this creature enters, target creature gets +2/+2 until end of turn.
pub fn jadecraft_artisan() -> CardDefinition {
    CardDefinition { triggered_abilities: vec![etb(pump(target_filtered(R::Creature), 2, 2))], ..creature("Jadecraft Artisan", cost(&[generic(3), g()]), vec![CreatureType::Merfolk, CreatureType::Shaman], 3, 3) }
}

/// Devout Monk — {W} 1/1. When this creature enters, you gain 1 life.
pub fn devout_monk() -> CardDefinition {
    CardDefinition { triggered_abilities: vec![etb(gain(1))], ..creature("Devout Monk", cost(&[w()]), vec![CreatureType::Human, CreatureType::Monk, CreatureType::Cleric], 1, 1) }
}

/// Witness of the Ages — {6} 4/4. Morph {5}
pub fn witness_of_the_ages() -> CardDefinition {
    CardDefinition { card_types: vec![CardType::Artifact, CardType::Creature], keywords: vec![Keyword::Morph(cost(&[generic(5)]))], ..creature("Witness of the Ages", cost(&[generic(6)]), vec![CreatureType::Golem], 4, 4) }
}

/// Fire-Field Ogre — {1}{U}{B}{R} 4/2. First strike Unearth {U}{B}{R}
pub fn fire_field_ogre() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::FirstStrike], activated_abilities: vec![unearth(cost(&[u(), b(), r()]))], ..creature("Fire-Field Ogre", cost(&[generic(1), u(), b(), r()]), vec![CreatureType::Ogre, CreatureType::Mutant], 4, 2) }
}

/// Temple Acolyte — {1}{W} 1/3. When this creature enters, you gain 3 life.
pub fn temple_acolyte() -> CardDefinition {
    CardDefinition { triggered_abilities: vec![etb(gain(3))], ..creature("Temple Acolyte", cost(&[generic(1), w()]), vec![CreatureType::Human, CreatureType::Cleric], 1, 3) }
}

/// Moorland Inquisitor — {1}{W} 2/2. {2}{W}: This creature gains first strike until end of turn.
pub fn moorland_inquisitor() -> CardDefinition {
    CardDefinition { activated_abilities: vec![act(cost(&[generic(2), w()]), grant_eot(Selector::This, Keyword::FirstStrike))], ..creature("Moorland Inquisitor", cost(&[generic(1), w()]), vec![CreatureType::Human, CreatureType::Soldier], 2, 2) }
}

/// Fearless Halberdier — {2}{R} 3/2. Vanilla.
pub fn fearless_halberdier() -> CardDefinition {
    creature("Fearless Halberdier", cost(&[generic(2), r()]), vec![CreatureType::Human, CreatureType::Warrior], 3, 2)
}

/// Naya Battlemage — {2}{G} 2/2. {R}, {T}: Target creature gets +2/+0 until end of turn. {W}, {T}: Tap target creature.
pub fn naya_battlemage() -> CardDefinition {
    CardDefinition { activated_abilities: vec![ActivatedAbility { tap_cost: true, ..act(cost(&[r()]), pump(target_filtered(R::Creature), 2, 0)) }, ActivatedAbility { tap_cost: true, ..act(cost(&[w()]), Effect::Tap { what: target_filtered(R::Creature) }) }], ..creature("Naya Battlemage", cost(&[generic(2), g()]), vec![CreatureType::Human, CreatureType::Shaman], 2, 2) }
}

/// Oxidda Daredevil — {1}{R} 2/1. Sacrifice an artifact: This creature gains haste until end of turn.
pub fn oxidda_daredevil() -> CardDefinition {
    CardDefinition { activated_abilities: vec![ActivatedAbility { sac_other_filter: Some((R::Artifact, 1)), ..act(ManaCost::default(), grant_eot(Selector::This, Keyword::Haste)) }], ..creature("Oxidda Daredevil", cost(&[generic(1), r()]), vec![CreatureType::Goblin, CreatureType::Artificer], 2, 1) }
}

/// Suture Spirit — {1}{W} 1/1. Flying {W/B}{W/B}{W/B}: Regenerate target creature.
pub fn suture_spirit() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Flying], activated_abilities: vec![act(cost(&[hybrid(Color::White, Color::Black), hybrid(Color::White, Color::Black), hybrid(Color::White, Color::Black)]), Effect::Regenerate { what: target_filtered(R::Creature) })], ..creature("Suture Spirit", cost(&[generic(1), w()]), vec![CreatureType::Spirit], 1, 1) }
}

/// Undercity Troll — {1}{G} 2/2. Renown 1 {2}{G}: Regenerate this creature.
pub fn undercity_troll() -> CardDefinition {
    CardDefinition { triggered_abilities: vec![renown(1)], activated_abilities: vec![act(cost(&[generic(2), g()]), Effect::Regenerate { what: Selector::This })], ..creature("Undercity Troll", cost(&[generic(1), g()]), vec![CreatureType::Troll], 2, 2) }
}

/// Dukhara Peafowl — {4} 2/4. {U}: This creature gains flying until end of turn.
pub fn dukhara_peafowl() -> CardDefinition {
    CardDefinition { card_types: vec![CardType::Artifact, CardType::Creature], activated_abilities: vec![act(cost(&[u()]), grant_eot(Selector::This, Keyword::Flying))], ..creature("Dukhara Peafowl", cost(&[generic(4)]), vec![CreatureType::Bird], 2, 4) }
}

/// Esper Cormorants — {2}{W}{U} 3/3. Flying
pub fn esper_cormorants() -> CardDefinition {
    CardDefinition { card_types: vec![CardType::Artifact, CardType::Creature], keywords: vec![Keyword::Flying], ..creature("Esper Cormorants", cost(&[generic(2), w(), u()]), vec![CreatureType::Bird], 3, 3) }
}

/// Mist Leopard — {3}{G} 3/2. Shroud
pub fn mist_leopard() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Shroud], ..creature("Mist Leopard", cost(&[generic(3), g()]), vec![CreatureType::Cat], 3, 2) }
}

/// Abzan Guide — {3}{W}{B}{G} 4/4. Lifelink Morph {2}{W}{B}{G}
pub fn abzan_guide() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Lifelink, Keyword::Morph(cost(&[generic(2), w(), b(), g()]))], ..creature("Abzan Guide", cost(&[generic(3), w(), b(), g()]), vec![CreatureType::Human, CreatureType::Warrior], 4, 4) }
}

/// Hobgoblin Dragoon — {2}{R/W} 1/2. Flying, first strike
pub fn hobgoblin_dragoon() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Flying, Keyword::FirstStrike], ..creature("Hobgoblin Dragoon", cost(&[generic(2), hybrid(Color::Red, Color::White)]), vec![CreatureType::Goblin, CreatureType::Knight], 1, 2) }
}

/// Ashenmoor Gouger — {B/R}{B/R}{B/R} 4/4. This creature can't block.
pub fn ashenmoor_gouger() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::CantBlock], ..creature("Ashenmoor Gouger", cost(&[hybrid(Color::Black, Color::Red), hybrid(Color::Black, Color::Red), hybrid(Color::Black, Color::Red)]), vec![CreatureType::Elemental, CreatureType::Warrior], 4, 4) }
}

/// Plated Wurm — {4}{G} 4/5. Vanilla.
pub fn plated_wurm() -> CardDefinition {
    creature("Plated Wurm", cost(&[generic(4), g()]), vec![CreatureType::Wurm], 4, 5)
}

/// Warpath Ghoul — {2}{B} 3/2. Vanilla.
pub fn warpath_ghoul() -> CardDefinition {
    creature("Warpath Ghoul", cost(&[generic(2), b()]), vec![CreatureType::Zombie], 3, 2)
}

/// Sun Sentinel — {1}{W} 2/2. Vigilance
pub fn sun_sentinel() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Vigilance], ..creature("Sun Sentinel", cost(&[generic(1), w()]), vec![CreatureType::Human, CreatureType::Soldier], 2, 2) }
}

/// Stampeding Rhino — {4}{G} 4/4. Trample
pub fn stampeding_rhino() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Trample], ..creature("Stampeding Rhino", cost(&[generic(4), g()]), vec![CreatureType::Rhino], 4, 4) }
}

/// Kithkin Greatheart — {1}{W} 2/1. As long as you control a Giant, this creature gets +1/+1 and has first strike.
pub fn kithkin_greatheart() -> CardDefinition {
    CardDefinition { static_abilities: vec![static_ab("As long as you control a Giant, this creature gets +1/+1 and has first strike.", StaticEffect::PumpSelfIf { condition: controls(R::HasCreatureType(CreatureType::Giant)), power: 1, toughness: 1, keywords: vec![Keyword::FirstStrike] })], ..creature("Kithkin Greatheart", cost(&[generic(1), w()]), vec![CreatureType::Kithkin, CreatureType::Soldier], 2, 1) }
}

/// Oko's Accomplices — {2}{U} 2/3. Flying
pub fn okos_accomplices() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Flying], ..creature("Oko's Accomplices", cost(&[generic(2), u()]), vec![CreatureType::Faerie], 2, 3) }
}

/// Raging Poltergeist — {4}{R} 6/1. Vanilla.
pub fn raging_poltergeist() -> CardDefinition {
    creature("Raging Poltergeist", cost(&[generic(4), r()]), vec![CreatureType::Spirit], 6, 1)
}

/// Silent Observer — {3}{U} 1/5. Flying
pub fn silent_observer() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Flying], ..creature("Silent Observer", cost(&[generic(3), u()]), vec![CreatureType::Spirit], 1, 5) }
}

/// Tattered Apparition — {3}{B} 2/2. Flying {1}{B}: This creature gets +1/+1 until end of turn.
pub fn tattered_apparition() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Flying], activated_abilities: vec![act(cost(&[generic(1), b()]), pump(Selector::This, 1, 1))], ..creature("Tattered Apparition", cost(&[generic(3), b()]), vec![CreatureType::Shade], 2, 2) }
}

/// Saltfield Recluse — {2}{W} 1/2. {T}: Target creature gets -2/-0 until end of turn.
pub fn saltfield_recluse() -> CardDefinition {
    CardDefinition { activated_abilities: vec![ActivatedAbility { tap_cost: true, ..act(ManaCost::default(), pump(target_filtered(R::Creature), -2, 0)) }], ..creature("Saltfield Recluse", cost(&[generic(2), w()]), vec![CreatureType::Human, CreatureType::Rebel, CreatureType::Cleric], 1, 2) }
}

/// Yavimaya Gnats — {2}{G} 0/1. Flying {G}: Regenerate this creature.
pub fn yavimaya_gnats() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Flying], activated_abilities: vec![act(cost(&[g()]), Effect::Regenerate { what: Selector::This })], ..creature("Yavimaya Gnats", cost(&[generic(2), g()]), vec![CreatureType::Insect], 0, 1) }
}

/// Lathnu Sailback — {4}{R} 5/4. Vanilla.
pub fn lathnu_sailback() -> CardDefinition {
    creature("Lathnu Sailback", cost(&[generic(4), r()]), vec![CreatureType::Lizard], 5, 4)
}

/// Farbog Explorer — {2}{W} 2/3. Swampwalk
pub fn farbog_explorer() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Landwalk(LandType::Swamp)], ..creature("Farbog Explorer", cost(&[generic(2), w()]), vec![CreatureType::Human, CreatureType::Scout], 2, 3) }
}

/// Rubblebelt Boar — {3}{R} 3/3. When this creature enters, target creature gets +2/+0 until end of turn.
pub fn rubblebelt_boar() -> CardDefinition {
    CardDefinition { triggered_abilities: vec![etb(pump(target_filtered(R::Creature), 2, 0))], ..creature("Rubblebelt Boar", cost(&[generic(3), r()]), vec![CreatureType::Boar], 3, 3) }
}

/// Etherium Abomination — {3}{U}{B} 4/3. Unearth {1}{U}{B}
pub fn etherium_abomination() -> CardDefinition {
    CardDefinition { card_types: vec![CardType::Artifact, CardType::Creature], activated_abilities: vec![unearth(cost(&[generic(1), u(), b()]))], ..creature("Etherium Abomination", cost(&[generic(3), u(), b()]), vec![CreatureType::Horror], 4, 3) }
}

/// Forgotten Sentinel — {4} 4/3. This creature enters tapped.
pub fn forgotten_sentinel() -> CardDefinition {
    CardDefinition { card_types: vec![CardType::Artifact, CardType::Creature], static_abilities: vec![crate::sets::enters_tapped()], ..creature("Forgotten Sentinel", cost(&[generic(4)]), vec![CreatureType::Golem], 4, 3) }
}

/// Dispersal Technician — {4}{U} 3/2. When this creature enters, you may return target artifact to its owner's hand.
pub fn dispersal_technician() -> CardDefinition {
    CardDefinition { triggered_abilities: vec![etb(may("Return target artifact to its owner's hand?", to_hand(target_filtered(R::Artifact))))], ..creature("Dispersal Technician", cost(&[generic(4), u()]), vec![CreatureType::Vedalken, CreatureType::Artificer], 3, 2) }
}

/// Stonehands — {2}{R}. Enchant creature Enchanted creature gets +0/+2. {R}: Enchanted creature gets +1/+0 until end of turn.
pub fn stonehands() -> CardDefinition {
    CardDefinition { activated_abilities: vec![act(cost(&[r()]), pump(enchanted(), 1, 0))], ..aura("Stonehands", cost(&[generic(2), r()]), R::Creature, EquipBonus { power: 0, toughness: 2, ..Default::default() }) }
}

/// Burrenton Shield-Bearers — {4}{W} 3/3. Whenever this creature attacks, target creature gets +0/+3 until end of turn.
pub fn burrenton_shield_bearers() -> CardDefinition {
    CardDefinition { triggered_abilities: vec![on_attack(pump(target_filtered(R::Creature), 0, 3))], ..creature("Burrenton Shield-Bearers", cost(&[generic(4), w()]), vec![CreatureType::Kithkin, CreatureType::Soldier], 3, 3) }
}

/// Foot Soldiers — {3}{W} 2/4. Vanilla.
pub fn foot_soldiers() -> CardDefinition {
    creature("Foot Soldiers", cost(&[generic(3), w()]), vec![CreatureType::Human, CreatureType::Soldier], 2, 4)
}

/// Tomakul Honor Guard — {1}{G} 3/1. Ward {2}
pub fn tomakul_honor_guard() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Ward(WardCost::Mana(cost(&[generic(2)])))], ..creature("Tomakul Honor Guard", cost(&[generic(1), g()]), vec![CreatureType::Human, CreatureType::Soldier], 3, 1) }
}

/// Stream Hopper — {U/R} 1/1. {U/R}: This creature gains flying until end of turn.
pub fn stream_hopper() -> CardDefinition {
    CardDefinition { activated_abilities: vec![act(cost(&[hybrid(Color::Blue, Color::Red)]), grant_eot(Selector::This, Keyword::Flying))], ..creature("Stream Hopper", cost(&[hybrid(Color::Blue, Color::Red)]), vec![CreatureType::Goblin], 1, 1) }
}

/// Goblin Cavaliers — {2}{R} 3/2. Vanilla.
pub fn goblin_cavaliers() -> CardDefinition {
    creature("Goblin Cavaliers", cost(&[generic(2), r()]), vec![CreatureType::Goblin], 3, 2)
}

/// Pestilent Kathari — {2}{B} 1/1. Flying Deathtouch {2}{R}: This creature gains first strike until end of turn.
pub fn pestilent_kathari() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Flying, Keyword::Deathtouch], activated_abilities: vec![act(cost(&[generic(2), r()]), grant_eot(Selector::This, Keyword::FirstStrike))], ..creature("Pestilent Kathari", cost(&[generic(2), b()]), vec![CreatureType::Bird, CreatureType::Warrior], 1, 1) }
}

/// Wayward Giant — {4}{R} 4/5. Menace
pub fn wayward_giant() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Menace], ..creature("Wayward Giant", cost(&[generic(4), r()]), vec![CreatureType::Giant], 4, 5) }
}

/// Wetland Sambar — {1}{U} 2/1. Vanilla.
pub fn wetland_sambar() -> CardDefinition {
    creature("Wetland Sambar", cost(&[generic(1), u()]), vec![CreatureType::Elk], 2, 1)
}

/// Ojutai Interceptor — {3}{U} 3/1. Flying Megamorph {3}{U}
pub fn ojutai_interceptor() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Flying, Keyword::Megamorph(cost(&[generic(3), u()]))], ..creature("Ojutai Interceptor", cost(&[generic(3), u()]), vec![CreatureType::Bird, CreatureType::Soldier], 3, 1) }
}

/// Ardent Militia — {4}{W} 2/5. Vigilance
pub fn ardent_militia() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Vigilance], ..creature("Ardent Militia", cost(&[generic(4), w()]), vec![CreatureType::Human, CreatureType::Soldier], 2, 5) }
}

/// Necrogen Scudder — {2}{B} 3/3. Flying When this creature enters, you lose 3 life.
pub fn necrogen_scudder() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Flying], triggered_abilities: vec![etb(Effect::LoseLife { who: Selector::You, amount: Value::Const(3) })], ..creature("Necrogen Scudder", cost(&[generic(2), b()]), vec![CreatureType::Phyrexian, CreatureType::Horror], 3, 3) }
}

/// Prakhata Club Security — {3}{B} 3/4. Vanilla.
pub fn prakhata_club_security() -> CardDefinition {
    creature("Prakhata Club Security", cost(&[generic(3), b()]), vec![CreatureType::Aetherborn, CreatureType::Warrior], 3, 4)
}

/// Heavy Infantry — {4}{W} 3/4. When this creature enters, tap target creature an opponent controls.
pub fn heavy_infantry() -> CardDefinition {
    CardDefinition { triggered_abilities: vec![etb(Effect::Tap { what: target_filtered(R::ControlledByOpponent.and(R::Creature)) })], ..creature("Heavy Infantry", cost(&[generic(4), w()]), vec![CreatureType::Human, CreatureType::Soldier], 3, 4) }
}

/// River Merfolk — {U}{U} 2/1. {U}: This creature gains mountainwalk until end of turn.
pub fn river_merfolk() -> CardDefinition {
    CardDefinition { activated_abilities: vec![act(cost(&[u()]), grant_eot(Selector::This, Keyword::Landwalk(LandType::Mountain)))], ..creature("River Merfolk", cost(&[u(), u()]), vec![CreatureType::Merfolk], 2, 1) }
}

/// Plated Seastrider — {U}{U} 1/4. Vanilla.
pub fn plated_seastrider() -> CardDefinition {
    creature("Plated Seastrider", cost(&[u(), u()]), vec![CreatureType::Beast], 1, 4)
}

/// Vedalken Blademaster — {2}{U} 2/3. Prowess
pub fn vedalken_blademaster() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Prowess], ..creature("Vedalken Blademaster", cost(&[generic(2), u()]), vec![CreatureType::Vedalken, CreatureType::Soldier], 2, 3) }
}

/// Tattered Haunter — {1}{U} 2/1. Flying This creature can block only creatures with flying.
pub fn tattered_haunter() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Flying, Keyword::CanBlockOnlyFlying], ..creature("Tattered Haunter", cost(&[generic(1), u()]), vec![CreatureType::Spirit], 2, 1) }
}

/// Tattermunge Maniac — {R/G} 2/1. This creature attacks each combat if able.
pub fn tattermunge_maniac() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::MustAttack], ..creature("Tattermunge Maniac", cost(&[hybrid(Color::Red, Color::Green)]), vec![CreatureType::Goblin, CreatureType::Warrior], 2, 1) }
}

/// Hillcomber Giant — {2}{W}{W} 3/3. Mountainwalk
pub fn hillcomber_giant() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Landwalk(LandType::Mountain)], ..creature("Hillcomber Giant", cost(&[generic(2), w(), w()]), vec![CreatureType::Giant, CreatureType::Scout], 3, 3) }
}

/// Zodiac Pig — {3}{B} 3/3. Swampwalk
pub fn zodiac_pig() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Landwalk(LandType::Swamp)], ..creature("Zodiac Pig", cost(&[generic(3), b()]), vec![CreatureType::Boar], 3, 3) }
}

/// Flameborn Hellion — {5}{R} 5/4. Haste This creature attacks each combat if able.
pub fn flameborn_hellion() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Haste, Keyword::MustAttack], ..creature("Flameborn Hellion", cost(&[generic(5), r()]), vec![CreatureType::Hellion], 5, 4) }
}

/// Cloud Dragon — {5}{U} 5/4. Flying This creature can block only creatures with flying.
pub fn cloud_dragon() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Flying, Keyword::CanBlockOnlyFlying], ..creature("Cloud Dragon", cost(&[generic(5), u()]), vec![CreatureType::Illusion, CreatureType::Dragon], 5, 4) }
}

/// Firefiend Elemental — {3}{R} 3/2. Haste Renown 1
pub fn firefiend_elemental() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Haste], triggered_abilities: vec![renown(1)], ..creature("Firefiend Elemental", cost(&[generic(3), r()]), vec![CreatureType::Elemental], 3, 2) }
}

/// Border Guard — {2}{W} 1/4. Vanilla.
pub fn border_guard() -> CardDefinition {
    creature("Border Guard", cost(&[generic(2), w()]), vec![CreatureType::Human, CreatureType::Soldier], 1, 4)
}

/// Snowhorn Rider — {3}{G}{U}{R} 5/5. Trample Morph {2}{G}{U}{R}
pub fn snowhorn_rider() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Trample, Keyword::Morph(cost(&[generic(2), g(), u(), r()]))], ..creature("Snowhorn Rider", cost(&[generic(3), g(), u(), r()]), vec![CreatureType::Human, CreatureType::Warrior], 5, 5) }
}

/// Incurable Ogre — {3}{R} 5/1. Vanilla.
pub fn incurable_ogre() -> CardDefinition {
    creature("Incurable Ogre", cost(&[generic(3), r()]), vec![CreatureType::Ogre, CreatureType::Mutant], 5, 1)
}

/// Devotee of Strength — {2}{G} 3/2. {4}{G}: Target creature gets +2/+2 until end of turn.
pub fn devotee_of_strength() -> CardDefinition {
    CardDefinition { activated_abilities: vec![act(cost(&[generic(4), g()]), pump(target_filtered(R::Creature), 2, 2))], ..creature("Devotee of Strength", cost(&[generic(2), g()]), vec![CreatureType::Snake, CreatureType::Wizard], 3, 2) }
}

/// Berserkers of Blood Ridge — {4}{R} 4/4. This creature attacks each combat if able.
pub fn berserkers_of_blood_ridge() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::MustAttack], ..creature("Berserkers of Blood Ridge", cost(&[generic(4), r()]), vec![CreatureType::Human, CreatureType::Berserker], 4, 4) }
}

/// Vedalken Outlander — {W}{U} 2/2. Protection from red
pub fn vedalken_outlander() -> CardDefinition {
    CardDefinition { card_types: vec![CardType::Artifact, CardType::Creature], keywords: vec![Keyword::Protection(Color::Red)], ..creature("Vedalken Outlander", cost(&[w(), u()]), vec![CreatureType::Vedalken, CreatureType::Scout], 2, 2) }
}

/// Ravaging Horde — {3}{R}{R} 3/3. When this creature enters, destroy target land.
pub fn ravaging_horde() -> CardDefinition {
    CardDefinition { triggered_abilities: vec![etb(Effect::Destroy { what: target_filtered(R::Land) })], ..creature("Ravaging Horde", cost(&[generic(3), r(), r()]), vec![CreatureType::Human, CreatureType::Soldier], 3, 3) }
}

/// Moon Sprite — {1}{G} 1/1. Flying
pub fn moon_sprite() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Flying], ..creature("Moon Sprite", cost(&[generic(1), g()]), vec![CreatureType::Faerie], 1, 1) }
}

/// Ogre Sentry — {1}{R} 3/3. Defender
pub fn ogre_sentry() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Defender], ..creature("Ogre Sentry", cost(&[generic(1), r()]), vec![CreatureType::Ogre, CreatureType::Warrior], 3, 3) }
}

/// Great-Horn Krushok — {4}{W} 3/5. Vanilla.
pub fn great_horn_krushok() -> CardDefinition {
    creature("Great-Horn Krushok", cost(&[generic(4), w()]), vec![CreatureType::Beast], 3, 5)
}

/// Bloodfire Mentor — {2}{R} 0/5. {2}{U}, {T}: Draw a card, then discard a card.
pub fn bloodfire_mentor() -> CardDefinition {
    CardDefinition { activated_abilities: vec![ActivatedAbility { tap_cost: true, ..act(cost(&[generic(2), u()]), Effect::Seq(vec![draw(1), Effect::Discard { who: Selector::You, amount: Value::ONE, random: false }])) }], ..creature("Bloodfire Mentor", cost(&[generic(2), r()]), vec![CreatureType::Efreet, CreatureType::Shaman], 0, 5) }
}

/// Hammerheim Deadeye — {3}{R} 3/3. Echo {5}{R} When this creature enters, destroy target creature with flying.
pub fn hammerheim_deadeye() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Echo(cost(&[generic(5), r()]))], triggered_abilities: vec![etb(Effect::Destroy { what: target_filtered(R::Creature.and(R::HasKeyword(Keyword::Flying))) })], ..creature("Hammerheim Deadeye", cost(&[generic(3), r()]), vec![CreatureType::Giant, CreatureType::Warrior], 3, 3) }
}

/// Shu Foot Soldiers — {2}{W} 2/3. Vanilla.
pub fn shu_foot_soldiers() -> CardDefinition {
    creature("Shu Foot Soldiers", cost(&[generic(2), w()]), vec![CreatureType::Human, CreatureType::Soldier], 2, 3)
}

/// Obscura Initiate — {2}{U} 2/2. Flying {1}{W/B}: This creature gains lifelink until end of turn.
pub fn obscura_initiate() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Flying], activated_abilities: vec![act(cost(&[generic(1), hybrid(Color::White, Color::Black)]), grant_eot(Selector::This, Keyword::Lifelink))], ..creature("Obscura Initiate", cost(&[generic(2), u()]), vec![CreatureType::Bird, CreatureType::Citizen], 2, 2) }
}

/// Canyon Lurkers — {4}{R} 5/2. Morph {3}{R}
pub fn canyon_lurkers() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Morph(cost(&[generic(3), r()]))], ..creature("Canyon Lurkers", cost(&[generic(4), r()]), vec![CreatureType::Human, CreatureType::Rogue], 5, 2) }
}

/// Riot Devils — {2}{R} 2/3. Vanilla.
pub fn riot_devils() -> CardDefinition {
    creature("Riot Devils", cost(&[generic(2), r()]), vec![CreatureType::Devil], 2, 3)
}

/// Soulbound Guardians — {4}{W} 4/5. Defender, flying
pub fn soulbound_guardians() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Defender, Keyword::Flying], ..creature("Soulbound Guardians", cost(&[generic(4), w()]), vec![CreatureType::Kor, CreatureType::Spirit], 4, 5) }
}

/// Farbog Boneflinger — {4}{B} 2/2. When this creature enters, target creature gets -2/-2 until end of turn.
pub fn farbog_boneflinger() -> CardDefinition {
    CardDefinition { triggered_abilities: vec![etb(pump(target_filtered(R::Creature), -2, -2))], ..creature("Farbog Boneflinger", cost(&[generic(4), b()]), vec![CreatureType::Zombie], 2, 2) }
}

/// Leopard-Spotted Jiao — {1}{R} 3/1. Vanilla.
pub fn leopard_spotted_jiao() -> CardDefinition {
    creature("Leopard-Spotted Jiao", cost(&[generic(1), r()]), vec![CreatureType::Beast], 3, 1)
}

/// Sage-Eye Harrier — {4}{W} 1/5. Flying Morph {3}{W}
pub fn sage_eye_harrier() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Flying, Keyword::Morph(cost(&[generic(3), w()]))], ..creature("Sage-Eye Harrier", cost(&[generic(4), w()]), vec![CreatureType::Bird, CreatureType::Warrior], 1, 5) }
}

/// Searchlight Geist — {2}{B} 2/1. Flying {3}{B}: This creature gains deathtouch until end of turn.
pub fn searchlight_geist() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Flying], activated_abilities: vec![act(cost(&[generic(3), b()]), grant_eot(Selector::This, Keyword::Deathtouch))], ..creature("Searchlight Geist", cost(&[generic(2), b()]), vec![CreatureType::Spirit], 2, 1) }
}

/// Somnomancer — {1}{W/U} 2/1. When this creature enters, you may tap target creature.
pub fn somnomancer() -> CardDefinition {
    CardDefinition { triggered_abilities: vec![etb(may("Tap target creature?", Effect::Tap { what: target_filtered(R::Creature) }))], ..creature("Somnomancer", cost(&[generic(1), hybrid(Color::White, Color::Blue)]), vec![CreatureType::Kithkin, CreatureType::Wizard], 2, 1) }
}

/// Barbarian Horde — {3}{R} 3/3. Vanilla.
pub fn barbarian_horde() -> CardDefinition {
    creature("Barbarian Horde", cost(&[generic(3), r()]), vec![CreatureType::Human, CreatureType::Barbarian, CreatureType::Soldier], 3, 3)
}

/// Tolarian Scholar — {2}{U} 2/3. Vanilla.
pub fn tolarian_scholar() -> CardDefinition {
    creature("Tolarian Scholar", cost(&[generic(2), u()]), vec![CreatureType::Human, CreatureType::Wizard], 2, 3)
}

/// Dawn Gryff — {2}{W} 2/2. Flying
pub fn dawn_gryff() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Flying], ..creature("Dawn Gryff", cost(&[generic(2), w()]), vec![CreatureType::Hippogriff], 2, 2) }
}

/// Moor Fiend — {3}{B} 3/3. Swampwalk
pub fn moor_fiend() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Landwalk(LandType::Swamp)], ..creature("Moor Fiend", cost(&[generic(3), b()]), vec![CreatureType::Horror], 3, 3) }
}

/// Frontline Rebel — {2}{R} 3/3. This creature attacks each combat if able.
pub fn frontline_rebel() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::MustAttack], ..creature("Frontline Rebel", cost(&[generic(2), r()]), vec![CreatureType::Human, CreatureType::Warrior], 3, 3) }
}

/// Skyswirl Harrier — {4}{W} 3/4. Flying
pub fn skyswirl_harrier() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Flying], ..creature("Skyswirl Harrier", cost(&[generic(4), w()]), vec![CreatureType::Bird], 3, 4) }
}

/// Krumar Bond-Kin — {3}{B}{B} 5/3. Morph {4}{B}
pub fn krumar_bond_kin() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Morph(cost(&[generic(4), b()]))], ..creature("Krumar Bond-Kin", cost(&[generic(3), b(), b()]), vec![CreatureType::Orc, CreatureType::Warrior], 5, 3) }
}

/// Royal Falcon — {1}{W} 1/1. Flying
pub fn royal_falcon() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Flying], ..creature("Royal Falcon", cost(&[generic(1), w()]), vec![CreatureType::Bird], 1, 1) }
}

/// Sangrite Backlash — {B/G}{R}. Enchant creature Enchanted creature gets +3/-3.
pub fn sangrite_backlash() -> CardDefinition {
    aura("Sangrite Backlash", cost(&[hybrid(Color::Black, Color::Green), r()]), R::Creature, EquipBonus { power: 3, toughness: -3, ..Default::default() })
}

/// Lizard Warrior — {3}{R} 4/2. Vanilla.
pub fn lizard_warrior() -> CardDefinition {
    creature("Lizard Warrior", cost(&[generic(3), r()]), vec![CreatureType::Lizard, CreatureType::Warrior], 4, 2)
}

/// Veiled Shade — {2}{B} 2/2. {1}{B}: This creature gets +1/+1 until end of turn.
pub fn veiled_shade() -> CardDefinition {
    CardDefinition { activated_abilities: vec![act(cost(&[generic(1), b()]), pump(Selector::This, 1, 1))], ..creature("Veiled Shade", cost(&[generic(2), b()]), vec![CreatureType::Shade], 2, 2) }
}

/// Loamdragger Giant — {4}{R/G}{R/G}{R/G} 7/6. Vanilla.
pub fn loamdragger_giant() -> CardDefinition {
    creature("Loamdragger Giant", cost(&[generic(4), hybrid(Color::Red, Color::Green), hybrid(Color::Red, Color::Green), hybrid(Color::Red, Color::Green)]), vec![CreatureType::Giant, CreatureType::Warrior], 7, 6)
}

/// Arrogant Vampire — {3}{B}{B} 4/3. Flying
pub fn arrogant_vampire() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Flying], ..creature("Arrogant Vampire", cost(&[generic(3), b(), b()]), vec![CreatureType::Vampire], 4, 3) }
}

/// Wu Infantry — {1}{U} 2/1. Vanilla.
pub fn wu_infantry() -> CardDefinition {
    creature("Wu Infantry", cost(&[generic(1), u()]), vec![CreatureType::Human, CreatureType::Soldier], 2, 1)
}

/// Hyena Pack — {2}{R}{R} 3/4. Vanilla.
pub fn hyena_pack() -> CardDefinition {
    creature("Hyena Pack", cost(&[generic(2), r(), r()]), vec![CreatureType::Hyena], 3, 4)
}

/// Rhox Brute — {2}{R}{G} 4/4. Vanilla.
pub fn rhox_brute() -> CardDefinition {
    creature("Rhox Brute", cost(&[generic(2), r(), g()]), vec![CreatureType::Rhino, CreatureType::Warrior], 4, 4)
}

/// Talas Air Ship — {3}{U} 3/2. Flying
pub fn talas_air_ship() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Flying], ..creature("Talas Air Ship", cost(&[generic(3), u()]), vec![CreatureType::Human, CreatureType::Pirate], 3, 2) }
}

/// Tenth District Guard — {1}{W} 2/2. When this creature enters, target creature gets +0/+1 until end of turn.
pub fn tenth_district_guard() -> CardDefinition {
    CardDefinition { triggered_abilities: vec![etb(pump(target_filtered(R::Creature), 0, 1))], ..creature("Tenth District Guard", cost(&[generic(1), w()]), vec![CreatureType::Human, CreatureType::Soldier], 2, 2) }
}

/// Emerald Oryx — {3}{G} 2/3. Forestwalk
pub fn emerald_oryx() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Landwalk(LandType::Forest)], ..creature("Emerald Oryx", cost(&[generic(3), g()]), vec![CreatureType::Antelope], 2, 3) }
}

/// Sewn-Eye Drake — {2}{U/R}{B} 3/1. Flying, haste
pub fn sewn_eye_drake() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Flying, Keyword::Haste], ..creature("Sewn-Eye Drake", cost(&[generic(2), hybrid(Color::Blue, Color::Red), b()]), vec![CreatureType::Zombie, CreatureType::Drake], 3, 1) }
}

/// Hulking Goblin — {1}{R} 2/2. This creature can't block.
pub fn hulking_goblin() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::CantBlock], ..creature("Hulking Goblin", cost(&[generic(1), r()]), vec![CreatureType::Goblin], 2, 2) }
}

/// Viashino Spearhunter — {2}{R} 2/1. First strike
pub fn viashino_spearhunter() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::FirstStrike], ..creature("Viashino Spearhunter", cost(&[generic(2), r()]), vec![CreatureType::Lizard, CreatureType::Warrior], 2, 1) }
}

/// Smoldering Efreet — {1}{R} 2/2. When this creature dies, it deals 2 damage to you.
pub fn smoldering_efreet() -> CardDefinition {
    CardDefinition { triggered_abilities: vec![on_dies(deal(Selector::You, Value::Const(2)))], ..creature("Smoldering Efreet", cost(&[generic(1), r()]), vec![CreatureType::Efreet, CreatureType::Monk], 2, 2) }
}

/// Dakmor Ghoul — {2}{B}{B} 2/2. When this creature enters, target opponent loses 2 life and you gain 2 life.
pub fn dakmor_ghoul() -> CardDefinition {
    CardDefinition { triggered_abilities: vec![etb(drain_target_opponent(2))], ..creature("Dakmor Ghoul", cost(&[generic(2), b(), b()]), vec![CreatureType::Zombie], 2, 2) }
}

/// Spiritual Guardian — {3}{W}{W} 3/4. When this creature enters, you gain 4 life.
pub fn spiritual_guardian() -> CardDefinition {
    CardDefinition { triggered_abilities: vec![etb(gain(4))], ..creature("Spiritual Guardian", cost(&[generic(3), w(), w()]), vec![CreatureType::Spirit], 3, 4) }
}

/// Zof Shade — {3}{B} 2/2. {2}{B}: This creature gets +2/+2 until end of turn.
pub fn zof_shade() -> CardDefinition {
    CardDefinition { activated_abilities: vec![act(cost(&[generic(2), b()]), pump(Selector::This, 2, 2))], ..creature("Zof Shade", cost(&[generic(3), b()]), vec![CreatureType::Shade], 2, 2) }
}

/// Silver Erne — {3}{U} 2/2. Flying, trample
pub fn silver_erne() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Flying, Keyword::Trample], ..creature("Silver Erne", cost(&[generic(3), u()]), vec![CreatureType::Bird], 2, 2) }
}

/// Squall — {2}{G}. Squall deals 2 damage to each creature with flying.
pub fn squall() -> CardDefinition {
    card("Squall", cost(&[generic(2), g()]), CardType::Sorcery, deal(each(R::Creature.and(R::HasKeyword(Keyword::Flying))), Value::Const(2)))
}

/// Dreg Reaver — {4}{B} 4/3. Vanilla.
pub fn dreg_reaver() -> CardDefinition {
    creature("Dreg Reaver", cost(&[generic(4), b()]), vec![CreatureType::Zombie, CreatureType::Beast], 4, 3)
}

/// Wind-Kin Raiders — {4}{U}{U} 4/3. Improvise Flying
pub fn wind_kin_raiders() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Improvise, Keyword::Flying], ..creature("Wind-Kin Raiders", cost(&[generic(4), u(), u()]), vec![CreatureType::Human, CreatureType::Artificer], 4, 3) }
}

/// Duergar Cave-Guard — {3}{R} 1/3. Wither {R/W}: This creature gets +1/+0 until end of turn.
pub fn duergar_cave_guard() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Wither], activated_abilities: vec![act(cost(&[hybrid(Color::Red, Color::White)]), pump(Selector::This, 1, 0))], ..creature("Duergar Cave-Guard", cost(&[generic(3), r()]), vec![CreatureType::Dwarf, CreatureType::Warrior], 1, 3) }
}

/// Dakmor Scorpion — {1}{B} 2/1. Vanilla.
pub fn dakmor_scorpion() -> CardDefinition {
    creature("Dakmor Scorpion", cost(&[generic(1), b()]), vec![CreatureType::Scorpion], 2, 1)
}

/// Trapjaw Kelpie — {4}{G/U}{G/U} 3/3. Flash Persist
pub fn trapjaw_kelpie() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Flash, Keyword::Persist], ..creature("Trapjaw Kelpie", cost(&[generic(4), hybrid(Color::Green, Color::Blue), hybrid(Color::Green, Color::Blue)]), vec![CreatureType::Beast], 3, 3) }
}

/// Welkin Guide — {4}{W} 2/2. Flying When this creature enters, target creature gets +2/+2 and gains flying until end of turn.
pub fn welkin_guide() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Flying], triggered_abilities: vec![etb(Effect::Seq(vec![pump(target_filtered(R::Creature), 2, 2), grant_eot(Selector::Target(0), Keyword::Flying)]))], ..creature("Welkin Guide", cost(&[generic(4), w()]), vec![CreatureType::Bird, CreatureType::Cleric], 2, 2) }
}

/// Russet Wolves — {3}{R} 3/3. Vanilla.
pub fn russet_wolves() -> CardDefinition {
    creature("Russet Wolves", cost(&[generic(3), r()]), vec![CreatureType::Wolf], 3, 3)
}

/// Vampiric Spirit — {2}{B}{B} 4/3. Flying When this creature enters, you lose 4 life.
pub fn vampiric_spirit() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Flying], triggered_abilities: vec![etb(Effect::LoseLife { who: Selector::You, amount: Value::Const(4) })], ..creature("Vampiric Spirit", cost(&[generic(2), b(), b()]), vec![CreatureType::Spirit], 4, 3) }
}

/// Embraal Bruiser — {1}{B} 3/1. This creature enters tapped. This creature has menace as long as you control an artifact.
pub fn embraal_bruiser() -> CardDefinition {
    CardDefinition { static_abilities: vec![crate::sets::enters_tapped(), static_ab("This creature has menace as long as you control an artifact.", StaticEffect::PumpSelfIf { condition: controls(R::Artifact), power: 0, toughness: 0, keywords: vec![Keyword::Menace] })], ..creature("Embraal Bruiser", cost(&[generic(1), b()]), vec![CreatureType::Human, CreatureType::Warrior], 3, 1) }
}

/// Lagac Lizard — {3}{R} 3/3. Vanilla.
pub fn lagac_lizard() -> CardDefinition {
    creature("Lagac Lizard", cost(&[generic(3), r()]), vec![CreatureType::Lizard], 3, 3)
}

/// Scarwood Treefolk — {3}{G} 3/5. This creature enters tapped.
pub fn scarwood_treefolk() -> CardDefinition {
    CardDefinition { static_abilities: vec![crate::sets::enters_tapped()], ..creature("Scarwood Treefolk", cost(&[generic(3), g()]), vec![CreatureType::Treefolk], 3, 5) }
}

/// Valeron Outlander — {G}{W} 2/2. Protection from black
pub fn valeron_outlander() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Protection(Color::Black)], ..creature("Valeron Outlander", cost(&[g(), w()]), vec![CreatureType::Human, CreatureType::Scout], 2, 2) }
}

/// Cloud Spirit — {2}{U} 3/1. Flying This creature can block only creatures with flying.
pub fn cloud_spirit() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Flying, Keyword::CanBlockOnlyFlying], ..creature("Cloud Spirit", cost(&[generic(2), u()]), vec![CreatureType::Spirit], 3, 1) }
}

/// Trusty Companion — {1}{W} 3/2. Vigilance This creature can't attack alone.
pub fn trusty_companion() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Vigilance, Keyword::CantAttackAlone], ..creature("Trusty Companion", cost(&[generic(1), w()]), vec![CreatureType::Hyena], 3, 2) }
}

/// Viashino Slaughtermaster — {1}{R} 1/1. Double strike {B}{G}: This creature gets +1/+1 until end of turn. Activate only once each turn.
pub fn viashino_slaughtermaster() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::DoubleStrike], activated_abilities: vec![ActivatedAbility { once_per_turn: true, ..act(cost(&[b(), g()]), pump(Selector::This, 1, 1)) }], ..creature("Viashino Slaughtermaster", cost(&[generic(1), r()]), vec![CreatureType::Lizard, CreatureType::Warrior], 1, 1) }
}

/// Kathari Screecher — {2}{U} 2/2. Flying Unearth {2}{U}
pub fn kathari_screecher() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Flying], activated_abilities: vec![unearth(cost(&[generic(2), u()]))], ..creature("Kathari Screecher", cost(&[generic(2), u()]), vec![CreatureType::Bird, CreatureType::Soldier], 2, 2) }
}

/// Krovikan Scoundrel — {1}{B} 2/1. Vanilla.
pub fn krovikan_scoundrel() -> CardDefinition {
    creature("Krovikan Scoundrel", cost(&[generic(1), b()]), vec![CreatureType::Human, CreatureType::Rogue], 2, 1)
}

/// Screeching Drake — {3}{U} 2/2. Flying When this creature enters, draw a card, then discard a card.
pub fn screeching_drake() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Flying], triggered_abilities: vec![etb(Effect::Seq(vec![draw(1), Effect::Discard { who: Selector::You, amount: Value::ONE, random: false }]))], ..creature("Screeching Drake", cost(&[generic(3), u()]), vec![CreatureType::Drake], 2, 2) }
}

/// Phantasmal Forces — {3}{U} 4/1. Flying At the beginning of your upkeep, sacrifice this creature unless you pay {U}.
pub fn phantasmal_forces() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Flying], triggered_abilities: vec![step(TurnStep::Upkeep, EventScope::YourControl, Effect::SacrificeSourceUnlessPay { cost: cost(&[u()]) })], ..creature("Phantasmal Forces", cost(&[generic(3), u()]), vec![CreatureType::Illusion], 4, 1) }
}

/// Sorcerer of the Fang — {1}{B} 1/3. {5}{B}, {T}: This creature deals 2 damage to target opponent or planeswalker.
pub fn sorcerer_of_the_fang() -> CardDefinition {
    CardDefinition { activated_abilities: vec![ActivatedAbility { tap_cost: true, ..act(cost(&[generic(5), b()]), deal(target_filtered(R::OpponentPlayer.or(R::Planeswalker)), Value::Const(2))) }], ..creature("Sorcerer of the Fang", cost(&[generic(1), b()]), vec![CreatureType::Human, CreatureType::Wizard, CreatureType::Sorcerer], 1, 3) }
}

/// Stomper Cub — {3}{G}{G} 5/3. Trample
pub fn stomper_cub() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Trample], ..creature("Stomper Cub", cost(&[generic(3), g(), g()]), vec![CreatureType::Beast], 5, 3) }
}

/// Saberclaw Golem — {5} 4/2. {R}: This creature gains first strike until end of turn.
pub fn saberclaw_golem() -> CardDefinition {
    CardDefinition { card_types: vec![CardType::Artifact, CardType::Creature], activated_abilities: vec![act(cost(&[r()]), grant_eot(Selector::This, Keyword::FirstStrike))], ..creature("Saberclaw Golem", cost(&[generic(5)]), vec![CreatureType::Golem], 4, 2) }
}

/// Harvest Gwyllion — {2}{W/B}{W/B} 2/4. Wither
pub fn harvest_gwyllion() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Wither], ..creature("Harvest Gwyllion", cost(&[generic(2), hybrid(Color::White, Color::Black), hybrid(Color::White, Color::Black)]), vec![CreatureType::Hag], 2, 4) }
}

/// Nema Siltlurker — {4}{G} 3/5. Vanilla.
pub fn nema_siltlurker() -> CardDefinition {
    creature("Nema Siltlurker", cost(&[generic(4), g()]), vec![CreatureType::Lizard], 3, 5)
}

/// Raging Cougar — {2}{R} 2/2. Haste
pub fn raging_cougar() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Haste], ..creature("Raging Cougar", cost(&[generic(2), r()]), vec![CreatureType::Cat], 2, 2) }
}

/// Pyromantic Pilgrim — {2}{R} 3/1. Haste
pub fn pyromantic_pilgrim() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Haste], ..creature("Pyromantic Pilgrim", cost(&[generic(2), r()]), vec![CreatureType::Human, CreatureType::Wizard], 3, 1) }
}

/// Stonehorn Chanter — {5}{W} 4/4. {5}{W}: This creature gains vigilance and lifelink until end of turn.
pub fn stonehorn_chanter() -> CardDefinition {
    CardDefinition { activated_abilities: vec![act(cost(&[generic(5), w()]), Effect::Seq(vec![grant_eot(Selector::This, Keyword::Vigilance), grant_eot(Selector::This, Keyword::Lifelink)]))], ..creature("Stonehorn Chanter", cost(&[generic(5), w()]), vec![CreatureType::Rhino, CreatureType::Cleric], 4, 4) }
}

/// Unyielding Krumar — {3}{B} 3/3. {1}{W}: This creature gains first strike until end of turn.
pub fn unyielding_krumar() -> CardDefinition {
    CardDefinition { activated_abilities: vec![act(cost(&[generic(1), w()]), grant_eot(Selector::This, Keyword::FirstStrike))], ..creature("Unyielding Krumar", cost(&[generic(3), b()]), vec![CreatureType::Orc, CreatureType::Warrior], 3, 3) }
}

/// Moaning Spirit — {2}{B} 2/1. Flying
pub fn moaning_spirit() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Flying], ..creature("Moaning Spirit", cost(&[generic(2), b()]), vec![CreatureType::Spirit], 2, 1) }
}

/// Woodland Patrol — {2}{G} 3/2. Vigilance
pub fn woodland_patrol() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Vigilance], ..creature("Woodland Patrol", cost(&[generic(2), g()]), vec![CreatureType::Human, CreatureType::Scout], 3, 2) }
}

/// Keen-Eyed Archers — {2}{W} 2/2. Reach
pub fn keen_eyed_archers() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Reach], ..creature("Keen-Eyed Archers", cost(&[generic(2), w()]), vec![CreatureType::Elf, CreatureType::Archer], 2, 2) }
}

/// Viashino Skeleton — {3}{R} 2/1. {1}{B}, Discard a card: Regenerate this creature.
pub fn viashino_skeleton() -> CardDefinition {
    CardDefinition { activated_abilities: vec![ActivatedAbility { discard_cost: Some((R::Any, 1)), ..act(cost(&[generic(1), b()]), Effect::Regenerate { what: Selector::This }) }], ..creature("Viashino Skeleton", cost(&[generic(3), r()]), vec![CreatureType::Lizard, CreatureType::Skeleton], 2, 1) }
}

/// Raiding Nightstalker — {2}{B} 2/2. Swampwalk
pub fn raiding_nightstalker() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Landwalk(LandType::Swamp)], ..creature("Raiding Nightstalker", cost(&[generic(2), b()]), vec![CreatureType::Nightstalker], 2, 2) }
}

/// Icatian Priest — {W} 1/1. {1}{W}{W}: Target creature gets +1/+1 until end of turn.
pub fn icatian_priest() -> CardDefinition {
    CardDefinition { activated_abilities: vec![act(cost(&[generic(1), w(), w()]), pump(target_filtered(R::Creature), 1, 1))], ..creature("Icatian Priest", cost(&[w()]), vec![CreatureType::Human, CreatureType::Cleric], 1, 1) }
}

/// Retrieval Agent — {3}{U} 2/5. {2}: This creature gets +1/-1 until end of turn.
pub fn retrieval_agent() -> CardDefinition {
    CardDefinition { activated_abilities: vec![act(cost(&[generic(2)]), pump(Selector::This, 1, -1))], ..creature("Retrieval Agent", cost(&[generic(3), u()]), vec![CreatureType::Human, CreatureType::Soldier], 2, 5) }
}

/// Moriok Reaver — {2}{B} 3/2. Vanilla.
pub fn moriok_reaver() -> CardDefinition {
    creature("Moriok Reaver", cost(&[generic(2), b()]), vec![CreatureType::Human, CreatureType::Warrior], 3, 2)
}

/// Stormcloud Spirit — {3}{U}{U} 4/4. Flying
pub fn stormcloud_spirit() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Flying], ..creature("Stormcloud Spirit", cost(&[generic(3), u(), u()]), vec![CreatureType::Spirit], 4, 4) }
}

/// Centaur Archer — {1}{R}{G} 3/2. {T}: This creature deals 1 damage to target creature with flying.
pub fn centaur_archer() -> CardDefinition {
    CardDefinition { activated_abilities: vec![ActivatedAbility { tap_cost: true, ..act(ManaCost::default(), deal(target_filtered(R::Creature.and(R::HasKeyword(Keyword::Flying))), Value::Const(1))) }], ..creature("Centaur Archer", cost(&[generic(1), r(), g()]), vec![CreatureType::Centaur, CreatureType::Archer], 3, 2) }
}

/// Curio Vendor — {1}{U} 2/1. Vanilla.
pub fn curio_vendor() -> CardDefinition {
    creature("Curio Vendor", cost(&[generic(1), u()]), vec![CreatureType::Vedalken], 2, 1)
}

/// Ghost Tactician — {4}{W} 2/5. {W}, {T}, Discard a card: Creatures you control get +1/+0 until end of turn.
pub fn ghost_tactician() -> CardDefinition {
    CardDefinition { activated_abilities: vec![ActivatedAbility { tap_cost: true, discard_cost: Some((R::Any, 1)), ..act(cost(&[w()]), pump(each(yours(R::Creature)), 1, 0)) }], ..creature("Ghost Tactician", cost(&[generic(4), w()]), vec![CreatureType::Spirit, CreatureType::Spellshaper], 2, 5) }
}

/// Independent Troops — {1}{R} 2/1. Vanilla.
pub fn independent_troops() -> CardDefinition {
    creature("Independent Troops", cost(&[generic(1), r()]), vec![CreatureType::Human, CreatureType::Soldier], 2, 1)
}

/// Ashenmoor Cohort — {5}{B} 4/3. This creature gets +1/+1 as long as you control another black creature.
pub fn ashenmoor_cohort() -> CardDefinition {
    CardDefinition { static_abilities: vec![static_ab("This creature gets +1/+1 as long as you control another black creature.", StaticEffect::PumpSelfIf { condition: controls(R::Permanent.and(R::HasColor(Color::Black)).and(R::Creature).and(R::OtherThanSource)), power: 1, toughness: 1, keywords: vec![] })], ..creature("Ashenmoor Cohort", cost(&[generic(5), b()]), vec![CreatureType::Elemental, CreatureType::Warrior], 4, 3) }
}

/// Boggart Sprite-Chaser — {1}{R} 1/2. As long as you control a Faerie, this creature gets +1/+1 and has flying.
pub fn boggart_sprite_chaser() -> CardDefinition {
    CardDefinition { static_abilities: vec![static_ab("As long as you control a Faerie, this creature gets +1/+1 and has flying.", StaticEffect::PumpSelfIf { condition: controls(R::HasCreatureType(CreatureType::Faerie)), power: 1, toughness: 1, keywords: vec![Keyword::Flying] })], ..creature("Boggart Sprite-Chaser", cost(&[generic(1), r()]), vec![CreatureType::Goblin, CreatureType::Warrior], 1, 2) }
}

/// Cavern Thoctar — {5}{G} 5/5. {1}{R}: This creature gets +1/+0 until end of turn.
pub fn cavern_thoctar() -> CardDefinition {
    CardDefinition { activated_abilities: vec![act(cost(&[generic(1), r()]), pump(Selector::This, 1, 0))], ..creature("Cavern Thoctar", cost(&[generic(5), g()]), vec![CreatureType::Beast], 5, 5) }
}

/// War Behemoth — {5}{W} 3/6. Morph {4}{W}
pub fn war_behemoth() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Morph(cost(&[generic(4), w()]))], ..creature("War Behemoth", cost(&[generic(5), w()]), vec![CreatureType::Beast], 3, 6) }
}

/// Torpor Dust — {2}{U/B}. Flash Enchant creature Enchanted creature gets -3/-0.
pub fn torpor_dust() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Flash], ..aura("Torpor Dust", cost(&[generic(2), hybrid(Color::Blue, Color::Black)]), R::Creature, EquipBonus { power: -3, toughness: 0, ..Default::default() }) }
}

/// Talas Merchant — {1}{U} 1/3. Vanilla.
pub fn talas_merchant() -> CardDefinition {
    creature("Talas Merchant", cost(&[generic(1), u()]), vec![CreatureType::Human, CreatureType::Pirate], 1, 3)
}

/// Scornful Aether-Lich — {3}{U} 2/4. {W}{B}: This creature gains fear and vigilance until end of turn.
pub fn scornful_aether_lich() -> CardDefinition {
    CardDefinition { card_types: vec![CardType::Artifact, CardType::Creature], activated_abilities: vec![act(cost(&[w(), b()]), Effect::Seq(vec![grant_eot(Selector::This, Keyword::Fear), grant_eot(Selector::This, Keyword::Vigilance)]))], ..creature("Scornful Aether-Lich", cost(&[generic(3), u()]), vec![CreatureType::Zombie, CreatureType::Wizard], 2, 4) }
}

/// Rune-Cervin Rider — {3}{W} 2/2. Flying {G/W}{G/W}: This creature gets +1/+1 until end of turn.
pub fn rune_cervin_rider() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Flying], activated_abilities: vec![act(cost(&[hybrid(Color::Green, Color::White), hybrid(Color::Green, Color::White)]), pump(Selector::This, 1, 1))], ..creature("Rune-Cervin Rider", cost(&[generic(3), w()]), vec![CreatureType::Elf, CreatureType::Knight], 2, 2) }
}

/// Djinn of the Lamp — {5}{U}{U} 5/6. Flying
pub fn djinn_of_the_lamp() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Flying], ..creature("Djinn of the Lamp", cost(&[generic(5), u(), u()]), vec![CreatureType::Djinn], 5, 6) }
}

/// Tor Giant — {3}{R} 3/3. Vanilla.
pub fn tor_giant() -> CardDefinition {
    creature("Tor Giant", cost(&[generic(3), r()]), vec![CreatureType::Giant], 3, 3)
}

/// Bloodied Ghost — {1}{W/B}{W/B} 3/3. Flying This creature enters with a -1/-1 counter on it.
pub fn bloodied_ghost() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Flying], enters_with_counters: enters_with(CounterType::MinusOneMinusOne, Value::Const(1)), ..creature("Bloodied Ghost", cost(&[generic(1), hybrid(Color::White, Color::Black), hybrid(Color::White, Color::Black)]), vec![CreatureType::Spirit], 3, 3) }
}

/// Dreadwing — {B} 1/1. {1}{U}{R}: This creature gets +3/+0 and gains flying until end of turn.
pub fn dreadwing() -> CardDefinition {
    CardDefinition { activated_abilities: vec![act(cost(&[generic(1), u(), r()]), Effect::Seq(vec![pump(Selector::This, 3, 0), grant_eot(Selector::This, Keyword::Flying)]))], ..creature("Dreadwing", cost(&[b()]), vec![CreatureType::Zombie], 1, 1) }
}

/// Vulshok Heartstoker — {2}{R} 2/2. When this creature enters, target creature gets +2/+0 until end of turn.
pub fn vulshok_heartstoker() -> CardDefinition {
    CardDefinition { triggered_abilities: vec![etb(pump(target_filtered(R::Creature), 2, 0))], ..creature("Vulshok Heartstoker", cost(&[generic(2), r()]), vec![CreatureType::Human, CreatureType::Shaman], 2, 2) }
}

/// Steam Spitter — {4}{G} 1/5. Reach {R}: This creature gets +1/+0 until end of turn.
pub fn steam_spitter() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Reach], activated_abilities: vec![act(cost(&[r()]), pump(Selector::This, 1, 0))], ..creature("Steam Spitter", cost(&[generic(4), g()]), vec![CreatureType::Spider], 1, 5) }
}

/// Flowstone Channeler — {2}{R} 2/2. {1}{R}, {T}, Discard a card: Target creature gets +1/-1 and gains haste until end of turn.
pub fn flowstone_channeler() -> CardDefinition {
    CardDefinition { activated_abilities: vec![ActivatedAbility { tap_cost: true, discard_cost: Some((R::Any, 1)), ..act(cost(&[generic(1), r()]), Effect::Seq(vec![pump(target_filtered(R::Creature), 1, -1), grant_eot(Selector::Target(0), Keyword::Haste)])) }], ..creature("Flowstone Channeler", cost(&[generic(2), r()]), vec![CreatureType::Human, CreatureType::Spellshaper], 2, 2) }
}

/// Obsidian Giant — {4}{R} 4/4. Vanilla.
pub fn obsidian_giant() -> CardDefinition {
    creature("Obsidian Giant", cost(&[generic(4), r()]), vec![CreatureType::Giant], 4, 4)
}

/// Yellow Scarves Troops — {1}{R} 2/2. This creature can't block.
pub fn yellow_scarves_troops() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::CantBlock], ..creature("Yellow Scarves Troops", cost(&[generic(1), r()]), vec![CreatureType::Human, CreatureType::Soldier], 2, 2) }
}

/// Sea Spirit — {4}{U} 2/3. {U}: This creature gets +1/+0 until end of turn.
pub fn sea_spirit() -> CardDefinition {
    CardDefinition { activated_abilities: vec![act(cost(&[u()]), pump(Selector::This, 1, 0))], ..creature("Sea Spirit", cost(&[generic(4), u()]), vec![CreatureType::Elemental, CreatureType::Spirit], 2, 3) }
}

/// Sandstorm Charger — {4}{W} 3/4. Megamorph {4}{W}
pub fn sandstorm_charger() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Megamorph(cost(&[generic(4), w()]))], ..creature("Sandstorm Charger", cost(&[generic(4), w()]), vec![CreatureType::Beast], 3, 4) }
}

/// Jhessian Lookout — {1}{U} 2/1. Vanilla.
pub fn jhessian_lookout() -> CardDefinition {
    creature("Jhessian Lookout", cost(&[generic(1), u()]), vec![CreatureType::Human, CreatureType::Scout], 2, 1)
}

/// Wild Leotau — {2}{G}{G} 5/4. At the beginning of your upkeep, sacrifice this creature unless you pay {G}.
pub fn wild_leotau() -> CardDefinition {
    CardDefinition { triggered_abilities: vec![step(TurnStep::Upkeep, EventScope::YourControl, Effect::SacrificeSourceUnlessPay { cost: cost(&[g()]) })], ..creature("Wild Leotau", cost(&[generic(2), g(), g()]), vec![CreatureType::Cat], 5, 4) }
}

/// Earthshaking Si — {5}{G} 5/5. Trample
pub fn earthshaking_si() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Trample], ..creature("Earthshaking Si", cost(&[generic(5), g()]), vec![CreatureType::Beast], 5, 5) }
}

/// Kranioceros — {4}{R} 5/2. {1}{W}: This creature gets +0/+3 until end of turn.
pub fn kranioceros() -> CardDefinition {
    CardDefinition { activated_abilities: vec![act(cost(&[generic(1), w()]), pump(Selector::This, 0, 3))], ..creature("Kranioceros", cost(&[generic(4), r()]), vec![CreatureType::Beast], 5, 2) }
}

/// Sacellum Archers — {2}{G} 2/3. {R}{W}, {T}: This creature deals 2 damage to target attacking or blocking creature.
pub fn sacellum_archers() -> CardDefinition {
    CardDefinition { activated_abilities: vec![ActivatedAbility { tap_cost: true, ..act(cost(&[r(), w()]), deal(target_filtered(R::Creature.and(R::IsAttacking.or(R::IsBlocking))), Value::Const(2))) }], ..creature("Sacellum Archers", cost(&[generic(2), g()]), vec![CreatureType::Elf, CreatureType::Archer], 2, 3) }
}

/// Storm Spirit — {3}{G}{W}{U} 3/3. Flying {T}: This creature deals 2 damage to target creature.
pub fn storm_spirit() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Flying], activated_abilities: vec![ActivatedAbility { tap_cost: true, ..act(ManaCost::default(), deal(target_filtered(R::Creature), Value::Const(2))) }], ..creature("Storm Spirit", cost(&[generic(3), g(), w(), u()]), vec![CreatureType::Elemental, CreatureType::Spirit], 3, 3) }
}

/// Ogre Taskmaster — {3}{R} 4/3. This creature can't block.
pub fn ogre_taskmaster() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::CantBlock], ..creature("Ogre Taskmaster", cost(&[generic(3), r()]), vec![CreatureType::Ogre], 4, 3) }
}

/// Windseeker Centaur — {1}{R}{R} 2/2. Vigilance
pub fn windseeker_centaur() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Vigilance], ..creature("Windseeker Centaur", cost(&[generic(1), r(), r()]), vec![CreatureType::Centaur], 2, 2) }
}

/// Shore Snapper — {2}{B} 2/2. {U}: This creature gains islandwalk until end of turn.
pub fn shore_snapper() -> CardDefinition {
    CardDefinition { activated_abilities: vec![act(cost(&[u()]), grant_eot(Selector::This, Keyword::Landwalk(LandType::Island)))], ..creature("Shore Snapper", cost(&[generic(2), b()]), vec![CreatureType::Beast], 2, 2) }
}

/// Henchfiend of Ukor — {3}{R} 3/2. Haste Echo {1}{B} {B/R}: This creature gets +1/+0 until end of turn.
pub fn henchfiend_of_ukor() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Haste, Keyword::Echo(cost(&[generic(1), b()]))], activated_abilities: vec![act(cost(&[hybrid(Color::Black, Color::Red)]), pump(Selector::This, 1, 0))], ..creature("Henchfiend of Ukor", cost(&[generic(3), r()]), vec![CreatureType::Ogre], 3, 2) }
}

/// Hedge Troll — {2}{G} 2/2. This creature gets +1/+1 as long as you control a Plains. {W}: Regenerate this creature.
pub fn hedge_troll() -> CardDefinition {
    CardDefinition { static_abilities: vec![static_ab("This creature gets +1/+1 as long as you control a Plains.", StaticEffect::PumpSelfIf { condition: controls(R::HasLandType(LandType::Plains)), power: 1, toughness: 1, keywords: vec![] })], activated_abilities: vec![act(cost(&[w()]), Effect::Regenerate { what: Selector::This })], ..creature("Hedge Troll", cost(&[generic(2), g()]), vec![CreatureType::Troll, CreatureType::Cleric], 2, 2) }
}

/// Renegade Troops — {4}{R} 4/2. Haste
pub fn renegade_troops() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Haste], ..creature("Renegade Troops", cost(&[generic(4), r()]), vec![CreatureType::Human, CreatureType::Soldier], 4, 2) }
}

/// Vectis Silencers — {2}{U} 1/2. {2}{B}: This creature gains deathtouch until end of turn.
pub fn vectis_silencers() -> CardDefinition {
    CardDefinition { card_types: vec![CardType::Artifact, CardType::Creature], activated_abilities: vec![act(cost(&[generic(2), b()]), grant_eot(Selector::This, Keyword::Deathtouch))], ..creature("Vectis Silencers", cost(&[generic(2), u()]), vec![CreatureType::Human, CreatureType::Rogue], 1, 2) }
}

/// Undead Leotau — {5}{B} 3/4. {R}: This creature gets +1/-1 until end of turn. Unearth {2}{B}
pub fn undead_leotau() -> CardDefinition {
    CardDefinition { activated_abilities: vec![act(cost(&[r()]), pump(Selector::This, 1, -1)), unearth(cost(&[generic(2), b()]))], ..creature("Undead Leotau", cost(&[generic(5), b()]), vec![CreatureType::Zombie, CreatureType::Cat], 3, 4) }
}

/// Ogre Berserker — {4}{R} 4/2. Haste
pub fn ogre_berserker() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Haste], ..creature("Ogre Berserker", cost(&[generic(4), r()]), vec![CreatureType::Ogre, CreatureType::Berserker], 4, 2) }
}

/// Parapet Watchers — {2}{U} 2/2. {W/U}: This creature gets +0/+1 until end of turn.
pub fn parapet_watchers() -> CardDefinition {
    CardDefinition { activated_abilities: vec![act(cost(&[hybrid(Color::White, Color::Blue)]), pump(Selector::This, 0, 1))], ..creature("Parapet Watchers", cost(&[generic(2), u()]), vec![CreatureType::Kithkin, CreatureType::Soldier], 2, 2) }
}

/// Foxfire Oak — {5}{G} 3/6. {R/G}{R/G}{R/G}: This creature gets +3/+0 until end of turn.
pub fn foxfire_oak() -> CardDefinition {
    CardDefinition { activated_abilities: vec![act(cost(&[hybrid(Color::Red, Color::Green), hybrid(Color::Red, Color::Green), hybrid(Color::Red, Color::Green)]), pump(Selector::This, 3, 0))], ..creature("Foxfire Oak", cost(&[generic(5), g()]), vec![CreatureType::Treefolk, CreatureType::Shaman], 3, 6) }
}

/// Loch Korrigan — {3}{B} 1/1. {U/B}: This creature gets +1/+1 until end of turn.
pub fn loch_korrigan() -> CardDefinition {
    CardDefinition { activated_abilities: vec![act(cost(&[hybrid(Color::Blue, Color::Black)]), pump(Selector::This, 1, 1))], ..creature("Loch Korrigan", cost(&[generic(3), b()]), vec![CreatureType::Spirit], 1, 1) }
}
