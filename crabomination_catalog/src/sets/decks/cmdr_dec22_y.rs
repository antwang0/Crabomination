//! EDHREC-ranked Commander cards no list had yet: the plain ones of ranks 27,700-32,664.
//! Tests in `tests/recent_b/cmdr_dec22_y.rs`.

use std::sync::Arc;

use crate::card::{ActivatedAbility, ArtifactSubtype, CardDefinition, CardType, CounterType, CreatureType, Keyword, LandType, SelectionRequirement as R, Selector, Subtypes};
use crate::effect::shortcut::{target_filtered, target_any, etb, on_attack, on_dies};
use crate::effect::{Duration, Effect, ManaPayload, PlayerRef, Value, ZoneDest};
use crate::mana::{Color, ManaCost, b, cost, g, generic, hybrid, r, u, w};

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

fn permanent(name: &'static str, mana: ManaCost, kind: CardType) -> CardDefinition {
    card(name, mana, kind, Effect::Noop)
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

fn deal(to: Selector, amount: Value) -> Effect {
    Effect::DealDamage { to, amount }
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

/// Mystic of the Hidden Way — {4}{U} 3/2. This creature can't be blocked. Morph {2}{U}
pub fn mystic_of_the_hidden_way() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Unblockable, Keyword::Morph(cost(&[generic(2), u()]))], ..creature("Mystic of the Hidden Way", cost(&[generic(4), u()]), vec![CreatureType::Human, CreatureType::Monk], 3, 2) }
}

/// Ticked Off — {1}{R}. Target creature gains double strike until end of turn.
pub fn ticked_off() -> CardDefinition {
    card("Ticked Off", cost(&[generic(1), r()]), CardType::Sorcery, grant_eot(target_filtered(R::Creature), Keyword::DoubleStrike))
}

/// Ethereal Guidance — {2}{W}. Creatures you control get +2/+1 until end of turn.
pub fn ethereal_guidance() -> CardDefinition {
    card("Ethereal Guidance", cost(&[generic(2), w()]), CardType::Sorcery, pump(each(yours(R::Creature)), 2, 1))
}

/// Hand of Death — {2}{B}. Destroy target nonblack creature.
pub fn hand_of_death() -> CardDefinition {
    card("Hand of Death", cost(&[generic(2), b()]), CardType::Sorcery, Effect::Destroy { what: target_filtered(R::Creature.and(R::HasColor(Color::Black).negate())) })
}

/// Pierce the Sky — {1}{G}. Pierce the Sky deals 7 damage to target creature with flying.
pub fn pierce_the_sky() -> CardDefinition {
    card("Pierce the Sky", cost(&[generic(1), g()]), CardType::Instant, deal(target_filtered(R::Creature.and(R::HasKeyword(Keyword::Flying))), Value::Const(7)))
}

/// Daring Demolition — {2}{B}{B}. Destroy target creature or Vehicle.
pub fn daring_demolition() -> CardDefinition {
    card("Daring Demolition", cost(&[generic(2), b(), b()]), CardType::Sorcery, Effect::Destroy { what: target_filtered(R::Creature.or(R::HasArtifactSubtype(ArtifactSubtype::Vehicle))) })
}

/// Monstrify — {3}{G}. Target creature gets +4/+4 until end of turn. Retrace
pub fn monstrify() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Retrace], ..card("Monstrify", cost(&[generic(3), g()]), CardType::Sorcery, pump(target_filtered(R::Creature), 4, 4)) }
}

/// Precise Strike — {R}. Target creature gets +1/+0 and gains first strike until end of turn.
pub fn precise_strike() -> CardDefinition {
    card("Precise Strike", cost(&[r()]), CardType::Instant, Effect::Seq(vec![pump(target_filtered(R::Creature), 1, 0), grant_eot(Selector::Target(0), Keyword::FirstStrike)]))
}

/// Bonded Horncrest — {3}{R} 5/5. This creature can't attack or block alone.
pub fn bonded_horncrest() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::CantAttackOrBlockAlone], ..creature("Bonded Horncrest", cost(&[generic(3), r()]), vec![CreatureType::Dinosaur], 5, 5) }
}

/// Thunderhead Squadron — {5}{U} 3/4. Convoke Flying
pub fn thunderhead_squadron() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Convoke, Keyword::Flying], ..creature("Thunderhead Squadron", cost(&[generic(5), u()]), vec![CreatureType::Human, CreatureType::Knight], 3, 4) }
}

/// Faithbearer Paladin — {4}{W} 3/4. Lifelink
pub fn faithbearer_paladin() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Lifelink], ..creature("Faithbearer Paladin", cost(&[generic(4), w()]), vec![CreatureType::Human, CreatureType::Knight], 3, 4) }
}

/// Fire Tempest — {5}{R}{R}. Fire Tempest deals 6 damage to each creature and each player.
pub fn fire_tempest() -> CardDefinition {
    card("Fire Tempest", cost(&[generic(5), r(), r()]), CardType::Sorcery, deal(Selector::Both(Arc::new(each(R::Creature)), Arc::new(Selector::Player(PlayerRef::EachPlayer))), Value::Const(6)))
}

/// Augmenting Automaton — {1} 1/1. {1}{B}: This creature gets +1/+1 until end of turn.
pub fn augmenting_automaton() -> CardDefinition {
    CardDefinition { card_types: vec![CardType::Artifact, CardType::Creature], activated_abilities: vec![act(cost(&[generic(1), b()]), pump(Selector::This, 1, 1))], ..creature("Augmenting Automaton", cost(&[generic(1)]), vec![CreatureType::Construct], 1, 1) }
}

/// Bloodtallow Candle — {1}. {6}, {T}, Sacrifice this artifact: Target creature gets -5/-5 until end of turn.
pub fn bloodtallow_candle() -> CardDefinition {
    CardDefinition { activated_abilities: vec![ActivatedAbility { tap_cost: true, sac_cost: true, ..act(cost(&[generic(6)]), pump(target_filtered(R::Creature), -5, -5)) }], ..permanent("Bloodtallow Candle", cost(&[generic(1)]), CardType::Artifact) }
}

/// Natural Spring — {3}{G}{G}. Target player gains 8 life.
pub fn natural_spring() -> CardDefinition {
    card("Natural Spring", cost(&[generic(3), g(), g()]), CardType::Sorcery, Effect::GainLife { who: target_filtered(R::Player), amount: Value::Const(8) })
}

/// Zealous Strike — {1}{W}. Target creature gets +2/+2 and gains first strike until end of turn.
pub fn zealous_strike() -> CardDefinition {
    card("Zealous Strike", cost(&[generic(1), w()]), CardType::Instant, Effect::Seq(vec![pump(target_filtered(R::Creature), 2, 2), grant_eot(Selector::Target(0), Keyword::FirstStrike)]))
}

/// Slash of Talons — {W}. Slash of Talons deals 2 damage to target attacking or blocking creature.
pub fn slash_of_talons() -> CardDefinition {
    card("Slash of Talons", cost(&[w()]), CardType::Instant, deal(target_filtered(R::Creature.and(R::IsAttacking.or(R::IsBlocking))), Value::Const(2)))
}

/// Cavalry Drillmaster — {1}{W} 2/1. When this creature enters, target creature gets +2/+0 and gains first strike until end of turn.
pub fn cavalry_drillmaster() -> CardDefinition {
    CardDefinition { triggered_abilities: vec![etb(Effect::Seq(vec![pump(target_filtered(R::Creature), 2, 0), grant_eot(Selector::Target(0), Keyword::FirstStrike)]))], ..creature("Cavalry Drillmaster", cost(&[generic(1), w()]), vec![CreatureType::Human, CreatureType::Knight], 2, 1) }
}

/// Fiery Finish — {4}{R}{R}. Fiery Finish deals 7 damage to target creature.
pub fn fiery_finish() -> CardDefinition {
    card("Fiery Finish", cost(&[generic(4), r(), r()]), CardType::Sorcery, deal(target_filtered(R::Creature), Value::Const(7)))
}

/// Volcanic Submersion — {4}{R}. Destroy target artifact or land. Cycling {2}
pub fn volcanic_submersion() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Cycling(cost(&[generic(2)]))], ..card("Volcanic Submersion", cost(&[generic(4), r()]), CardType::Sorcery, Effect::Destroy { what: target_filtered(R::Artifact.or(R::Land)) }) }
}

/// Dark Nourishment — {4}{B}. Dark Nourishment deals 3 damage to any target. You gain 3 life.
pub fn dark_nourishment() -> CardDefinition {
    card("Dark Nourishment", cost(&[generic(4), b()]), CardType::Instant, Effect::Seq(vec![deal(target_any(), Value::Const(3)), gain(3)]))
}

/// Willow Dryad — {G} 1/1. Forestwalk
pub fn willow_dryad() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Landwalk(LandType::Forest)], ..creature("Willow Dryad", cost(&[g()]), vec![CreatureType::Dryad], 1, 1) }
}

/// Trained Jackal — {G} 1/2. Vanilla.
pub fn trained_jackal() -> CardDefinition {
    creature("Trained Jackal", cost(&[g()]), vec![CreatureType::Jackal], 1, 2)
}

/// Void Squall — {4}{U}. Return target nonland permanent to its owner's hand. Rebound
pub fn void_squall() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Rebound], ..card("Void Squall", cost(&[generic(4), u()]), CardType::Sorcery, to_hand(target_filtered(R::Permanent.and(R::Nonland)))) }
}

/// Watchful Automaton — {3} 2/2. {2}{U}: Scry 1.
pub fn watchful_automaton() -> CardDefinition {
    CardDefinition { card_types: vec![CardType::Artifact, CardType::Creature], activated_abilities: vec![act(cost(&[generic(2), u()]), Effect::Scry { who: PlayerRef::You, amount: Value::Const(1) })], ..creature("Watchful Automaton", cost(&[generic(3)]), vec![CreatureType::Construct], 2, 2) }
}

/// Unfriendly Fire — {4}{R}. Unfriendly Fire deals 4 damage to any target.
pub fn unfriendly_fire() -> CardDefinition {
    card("Unfriendly Fire", cost(&[generic(4), r()]), CardType::Instant, deal(target_any(), Value::Const(4)))
}

/// Gryff Vanguard — {4}{U} 3/2. Flying When this creature enters, draw a card.
pub fn gryff_vanguard() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Flying], triggered_abilities: vec![etb(draw(1))], ..creature("Gryff Vanguard", cost(&[generic(4), u()]), vec![CreatureType::Human, CreatureType::Knight], 3, 2) }
}

/// Knight of the Tusk — {4}{W}{W} 3/7. Vigilance
pub fn knight_of_the_tusk() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Vigilance], ..creature("Knight of the Tusk", cost(&[generic(4), w(), w()]), vec![CreatureType::Human, CreatureType::Knight], 3, 7) }
}

/// Bastion Mastodon — {5} 4/5. {W}: This creature gains vigilance until end of turn.
pub fn bastion_mastodon() -> CardDefinition {
    CardDefinition { card_types: vec![CardType::Artifact, CardType::Creature], activated_abilities: vec![act(cost(&[w()]), grant_eot(Selector::This, Keyword::Vigilance))], ..creature("Bastion Mastodon", cost(&[generic(5)]), vec![CreatureType::Elephant], 4, 5) }
}

/// Hamato Ninpō — {1}{W}. Hamato Ninpō deals 4 damage to target attacking or blocking creature.
pub fn hamato_ninpo() -> CardDefinition {
    card("Hamato Ninpō", cost(&[generic(1), w()]), CardType::Instant, deal(target_filtered(R::Creature.and(R::IsAttacking.or(R::IsBlocking))), Value::Const(4)))
}

/// Bogardan Rager — {5}{R} 3/4. Flash When this creature enters, target creature gets +4/+0 until end of turn.
pub fn bogardan_rager() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Flash], triggered_abilities: vec![etb(pump(target_filtered(R::Creature), 4, 0))], ..creature("Bogardan Rager", cost(&[generic(5), r()]), vec![CreatureType::Elemental], 3, 4) }
}

/// Drain the Well — {2}{B/G}{B/G}. Destroy target land. You gain 2 life.
pub fn drain_the_well() -> CardDefinition {
    card("Drain the Well", cost(&[generic(2), hybrid(Color::Black, Color::Green), hybrid(Color::Black, Color::Green)]), CardType::Sorcery, Effect::Seq(vec![Effect::Destroy { what: target_filtered(R::Land) }, gain(2)]))
}

/// Plover Knights — {3}{W}{W} 3/3. Flying, first strike
pub fn plover_knights() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Flying, Keyword::FirstStrike], ..creature("Plover Knights", cost(&[generic(3), w(), w()]), vec![CreatureType::Kithkin, CreatureType::Knight], 3, 3) }
}

/// Flatten — {3}{B}. Target creature gets -4/-4 until end of turn.
pub fn flatten() -> CardDefinition {
    card("Flatten", cost(&[generic(3), b()]), CardType::Instant, pump(target_filtered(R::Creature), -4, -4))
}

/// Preemptive Strike — {1}{U}. Counter target creature spell.
pub fn preemptive_strike() -> CardDefinition {
    card("Preemptive Strike", cost(&[generic(1), u()]), CardType::Instant, Effect::CounterSpell { what: target_filtered(R::IsSpellOnStack.and(R::Creature)) })
}

/// Soul of the Rapids — {3}{U}{U} 3/2. Flying Hexproof
pub fn soul_of_the_rapids() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Flying, Keyword::Hexproof], ..creature("Soul of the Rapids", cost(&[generic(3), u(), u()]), vec![CreatureType::Elemental], 3, 2) }
}

/// Dakmor Lancer — {4}{B}{B} 3/3. When this creature enters, destroy target nonblack creature.
pub fn dakmor_lancer() -> CardDefinition {
    CardDefinition { triggered_abilities: vec![etb(Effect::Destroy { what: target_filtered(R::Creature.and(R::HasColor(Color::Black).negate())) })], ..creature("Dakmor Lancer", cost(&[generic(4), b(), b()]), vec![CreatureType::Human, CreatureType::Knight], 3, 3) }
}

/// Razorfield Thresher — {7} 6/4. Vanilla.
pub fn razorfield_thresher() -> CardDefinition {
    CardDefinition { card_types: vec![CardType::Artifact, CardType::Creature], ..creature("Razorfield Thresher", cost(&[generic(7)]), vec![CreatureType::Construct], 6, 4) }
}

/// Fervent Cathar — {2}{R} 2/1. Haste When this creature enters, target creature can't block this turn.
pub fn fervent_cathar() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Haste], triggered_abilities: vec![etb(grant_eot(target_filtered(R::Creature), Keyword::CantBlock))], ..creature("Fervent Cathar", cost(&[generic(2), r()]), vec![CreatureType::Human, CreatureType::Knight], 2, 1) }
}

/// Fireforger's Puzzleknot — {2}. When this artifact enters, it deals 1 damage to any target. {2}{R}, Sacrifice this artifact: It deals 1 damage to any target.
pub fn fireforgers_puzzleknot() -> CardDefinition {
    CardDefinition { triggered_abilities: vec![etb(deal(target_any(), Value::Const(1)))], activated_abilities: vec![ActivatedAbility { sac_cost: true, ..act(cost(&[generic(2), r()]), deal(target_any(), Value::Const(1))) }], ..permanent("Fireforger's Puzzleknot", cost(&[generic(2)]), CardType::Artifact) }
}

/// Constricting Tendrils — {U}. Target creature gets -3/-0 until end of turn. Cycling {2}
pub fn constricting_tendrils() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Cycling(cost(&[generic(2)]))], ..card("Constricting Tendrils", cost(&[u()]), CardType::Instant, pump(target_filtered(R::Creature), -3, 0)) }
}

/// Pygmy Allosaurus — {2}{G} 2/2. Swampwalk
pub fn pygmy_allosaurus() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Landwalk(LandType::Swamp)], ..creature("Pygmy Allosaurus", cost(&[generic(2), g()]), vec![CreatureType::Dinosaur], 2, 2) }
}

/// Vengeance — {3}{W}. Destroy target tapped creature.
pub fn vengeance() -> CardDefinition {
    card("Vengeance", cost(&[generic(3), w()]), CardType::Sorcery, Effect::Destroy { what: target_filtered(R::Creature.and(R::Tapped)) })
}

/// Burning Oil — {1}{R}. Burning Oil deals 3 damage to target attacking or blocking creature. Flashback {3}{W}
pub fn burning_oil() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Flashback(cost(&[generic(3), w()]))], ..card("Burning Oil", cost(&[generic(1), r()]), CardType::Instant, deal(target_filtered(R::Creature.and(R::IsAttacking.or(R::IsBlocking))), Value::Const(3))) }
}

/// Noble Steeds — {2}{W}. {1}{W}: Target creature gains first strike until end of turn.
pub fn noble_steeds() -> CardDefinition {
    CardDefinition { activated_abilities: vec![act(cost(&[generic(1), w()]), grant_eot(target_filtered(R::Creature), Keyword::FirstStrike))], ..permanent("Noble Steeds", cost(&[generic(2), w()]), CardType::Enchantment) }
}

/// Dakmor Plague — {3}{B}{B}. Dakmor Plague deals 3 damage to each creature and each player.
pub fn dakmor_plague() -> CardDefinition {
    card("Dakmor Plague", cost(&[generic(3), b(), b()]), CardType::Sorcery, deal(Selector::Both(Arc::new(each(R::Creature)), Arc::new(Selector::Player(PlayerRef::EachPlayer))), Value::Const(3)))
}

/// Cruel Finality — {2}{B}. Target creature gets -2/-2 until end of turn. Scry 1.
pub fn cruel_finality() -> CardDefinition {
    card("Cruel Finality", cost(&[generic(2), b()]), CardType::Instant, Effect::Seq(vec![pump(target_filtered(R::Creature), -2, -2), Effect::Scry { who: PlayerRef::You, amount: Value::Const(1) }]))
}

/// Bee Sting — {3}{G}. Bee Sting deals 2 damage to any target.
pub fn bee_sting() -> CardDefinition {
    card("Bee Sting", cost(&[generic(3), g()]), CardType::Sorcery, deal(target_any(), Value::Const(2)))
}

/// Stormcrag Elemental — {5}{R} 5/5. Trample Megamorph {4}{R}{R}
pub fn stormcrag_elemental() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Trample, Keyword::Megamorph(cost(&[generic(4), r(), r()]))], ..creature("Stormcrag Elemental", cost(&[generic(5), r()]), vec![CreatureType::Elemental], 5, 5) }
}

/// Strangling Spores — {3}{B}. Target creature gets -3/-3 until end of turn.
pub fn strangling_spores() -> CardDefinition {
    card("Strangling Spores", cost(&[generic(3), b()]), CardType::Instant, pump(target_filtered(R::Creature), -3, -3))
}

/// Seacoast Drake — {1}{U} 1/3. Flying
pub fn seacoast_drake() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Flying], ..creature("Seacoast Drake", cost(&[generic(1), u()]), vec![CreatureType::Drake], 1, 3) }
}

/// White Shield Crusader — {W}{W} 2/1. Protection from black {W}: This creature gains flying until end of turn. {W}{W}: This creature gets +1/+0 until end of turn.
pub fn white_shield_crusader() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Protection(Color::Black)], activated_abilities: vec![act(cost(&[w()]), grant_eot(Selector::This, Keyword::Flying)), act(cost(&[w(), w()]), pump(Selector::This, 1, 0))], ..creature("White Shield Crusader", cost(&[w(), w()]), vec![CreatureType::Human, CreatureType::Knight], 2, 1) }
}

/// Pendulum of Patterns — {2}. When this artifact enters, you gain 3 life. {5}, {T}, Sacrifice this artifact: Draw a card.
pub fn pendulum_of_patterns() -> CardDefinition {
    CardDefinition { triggered_abilities: vec![etb(gain(3))], activated_abilities: vec![ActivatedAbility { tap_cost: true, sac_cost: true, ..act(cost(&[generic(5)]), draw(1)) }], ..permanent("Pendulum of Patterns", cost(&[generic(2)]), CardType::Artifact) }
}

/// Siege Mastodon — {4}{W} 3/5. Vanilla.
pub fn siege_mastodon() -> CardDefinition {
    creature("Siege Mastodon", cost(&[generic(4), w()]), vec![CreatureType::Elephant], 3, 5)
}

/// Trailblazer — {2}{G}{G}. Target creature can't be blocked this turn.
pub fn trailblazer() -> CardDefinition {
    card("Trailblazer", cost(&[generic(2), g(), g()]), CardType::Instant, grant_eot(target_filtered(R::Creature), Keyword::Unblockable))
}

/// Soaring Drake — {2}{U} 2/3. Flying
pub fn soaring_drake() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Flying], ..creature("Soaring Drake", cost(&[generic(2), u()]), vec![CreatureType::Drake], 2, 3) }
}

/// Volcanic Rambler — {5}{R} 6/4. {2}{R}: This creature deals 1 damage to target player or planeswalker.
pub fn volcanic_rambler() -> CardDefinition {
    CardDefinition { activated_abilities: vec![act(cost(&[generic(2), r()]), deal(target_filtered(R::Player.or(R::Planeswalker)), Value::Const(1)))], ..creature("Volcanic Rambler", cost(&[generic(5), r()]), vec![CreatureType::Elemental], 6, 4) }
}

/// Terror of the Fairgrounds — {3}{R} 5/2. Vanilla.
pub fn terror_of_the_fairgrounds() -> CardDefinition {
    creature("Terror of the Fairgrounds", cost(&[generic(3), r()]), vec![CreatureType::Gremlin], 5, 2)
}

/// Steadfastness — {1}{W}. Creatures you control get +0/+3 until end of turn.
pub fn steadfastness() -> CardDefinition {
    card("Steadfastness", cost(&[generic(1), w()]), CardType::Sorcery, pump(each(yours(R::Creature)), 0, 3))
}

/// Earth Elemental — {3}{R}{R} 4/5. Vanilla.
pub fn earth_elemental() -> CardDefinition {
    creature("Earth Elemental", cost(&[generic(3), r(), r()]), vec![CreatureType::Elemental], 4, 5)
}

/// Verdant Automaton — {2} 1/2. {3}{G}: Put a +1/+1 counter on this creature.
pub fn verdant_automaton() -> CardDefinition {
    CardDefinition { card_types: vec![CardType::Artifact, CardType::Creature], activated_abilities: vec![act(cost(&[generic(3), g()]), counters(Selector::This, 1))], ..creature("Verdant Automaton", cost(&[generic(2)]), vec![CreatureType::Construct], 1, 2) }
}

/// War Chariot — {3}. {3}, {T}: Target creature gains trample until end of turn.
pub fn war_chariot() -> CardDefinition {
    CardDefinition { activated_abilities: vec![ActivatedAbility { tap_cost: true, ..act(cost(&[generic(3)]), grant_eot(target_filtered(R::Creature), Keyword::Trample)) }], ..permanent("War Chariot", cost(&[generic(3)]), CardType::Artifact) }
}

/// Qilin's Blessing — {W}. Target creature gets +2/+2 until end of turn.
pub fn qilins_blessing() -> CardDefinition {
    card("Qilin's Blessing", cost(&[w()]), CardType::Instant, pump(target_filtered(R::Creature), 2, 2))
}

/// Messenger Drake — {3}{U}{U} 3/3. Flying When this creature dies, draw a card.
pub fn messenger_drake() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Flying], triggered_abilities: vec![on_dies(draw(1))], ..creature("Messenger Drake", cost(&[generic(3), u(), u()]), vec![CreatureType::Drake], 3, 3) }
}

/// Jackal Familiar — {R} 2/2. This creature can't attack or block alone.
pub fn jackal_familiar() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::CantAttackOrBlockAlone], ..creature("Jackal Familiar", cost(&[r()]), vec![CreatureType::Jackal], 2, 2) }
}

/// Bloodpyre Elemental — {4}{R} 4/1. Sacrifice this creature: It deals 4 damage to target creature. Activate only as a sorcery.
pub fn bloodpyre_elemental() -> CardDefinition {
    CardDefinition { activated_abilities: vec![ActivatedAbility { sac_cost: true, sorcery_speed: true, ..act(ManaCost::default(), deal(target_filtered(R::Creature), Value::Const(4))) }], ..creature("Bloodpyre Elemental", cost(&[generic(4), r()]), vec![CreatureType::Elemental], 4, 1) }
}

/// Scepter of Insight — {1}{U}{U}. {3}{U}, {T}: Draw a card.
pub fn scepter_of_insight() -> CardDefinition {
    CardDefinition { activated_abilities: vec![ActivatedAbility { tap_cost: true, ..act(cost(&[generic(3), u()]), draw(1)) }], ..permanent("Scepter of Insight", cost(&[generic(1), u(), u()]), CardType::Artifact) }
}

/// Scorching Spear — {R}. Scorching Spear deals 1 damage to any target.
pub fn scorching_spear() -> CardDefinition {
    card("Scorching Spear", cost(&[r()]), CardType::Sorcery, deal(target_any(), Value::Const(1)))
}

/// Scoria Elemental — {4}{R} 6/1. Vanilla.
pub fn scoria_elemental() -> CardDefinition {
    creature("Scoria Elemental", cost(&[generic(4), r()]), vec![CreatureType::Elemental], 6, 1)
}

/// Thrill of the Hunt — {G}. Target creature gets +1/+2 until end of turn. Flashback {W}
pub fn thrill_of_the_hunt() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Flashback(cost(&[w()]))], ..card("Thrill of the Hunt", cost(&[g()]), CardType::Instant, pump(target_filtered(R::Creature), 1, 2)) }
}

/// Living Tempest — {4}{U} 3/3. Flash Flying
pub fn living_tempest() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Flash, Keyword::Flying], ..creature("Living Tempest", cost(&[generic(4), u()]), vec![CreatureType::Elemental], 3, 3) }
}

/// Char-Rumbler — {2}{R}{R} -1/3. Double strike {R}: This creature gets +1/+0 until end of turn.
pub fn char_rumbler() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::DoubleStrike], activated_abilities: vec![act(cost(&[r()]), pump(Selector::This, 1, 0))], ..creature("Char-Rumbler", cost(&[generic(2), r(), r()]), vec![CreatureType::Elemental], -1, 3) }
}

/// Touch of Brilliance — {3}{U}. Draw two cards.
pub fn touch_of_brilliance() -> CardDefinition {
    card("Touch of Brilliance", cost(&[generic(3), u()]), CardType::Sorcery, draw(2))
}

/// Sangrite Surge — {4}{R}{G}. Target creature gets +3/+3 and gains double strike until end of turn.
pub fn sangrite_surge() -> CardDefinition {
    card("Sangrite Surge", cost(&[generic(4), r(), g()]), CardType::Sorcery, Effect::Seq(vec![pump(target_filtered(R::Creature), 3, 3), grant_eot(Selector::Target(0), Keyword::DoubleStrike)]))
}

/// Granite Gargoyle — {2}{R} 2/2. Flying {R}: This creature gets +0/+1 until end of turn.
pub fn granite_gargoyle() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Flying], activated_abilities: vec![act(cost(&[r()]), pump(Selector::This, 0, 1))], ..creature("Granite Gargoyle", cost(&[generic(2), r()]), vec![CreatureType::Gargoyle], 2, 2) }
}

/// Celestial Prism — {3}. {2}, {T}: Add one mana of any color.
pub fn celestial_prism() -> CardDefinition {
    CardDefinition { activated_abilities: vec![ActivatedAbility { tap_cost: true, ..act(cost(&[generic(2)]), Effect::AddMana { who: PlayerRef::You, pool: ManaPayload::AnyOneColor(Value::ONE) }) }], ..permanent("Celestial Prism", cost(&[generic(3)]), CardType::Artifact) }
}

/// Fires of Undeath — {2}{R}. Fires of Undeath deals 2 damage to any target. Flashback {5}{B}
pub fn fires_of_undeath() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Flashback(cost(&[generic(5), b()]))], ..card("Fires of Undeath", cost(&[generic(2), r()]), CardType::Instant, deal(target_any(), Value::Const(2))) }
}

/// Fyndhorn Bow — {2}. {3}, {T}: Target creature gains first strike until end of turn.
pub fn fyndhorn_bow() -> CardDefinition {
    CardDefinition { activated_abilities: vec![ActivatedAbility { tap_cost: true, ..act(cost(&[generic(3)]), grant_eot(target_filtered(R::Creature), Keyword::FirstStrike)) }], ..permanent("Fyndhorn Bow", cost(&[generic(2)]), CardType::Artifact) }
}

/// Chasm Drake — {4}{U} 3/3. Flying Whenever this creature attacks, target creature you control gains flying until end of turn.
pub fn chasm_drake() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Flying], triggered_abilities: vec![on_attack(grant_eot(target_filtered(yours(R::Creature)), Keyword::Flying))], ..creature("Chasm Drake", cost(&[generic(4), u()]), vec![CreatureType::Drake], 3, 3) }
}

/// Summit Prowler — {2}{R}{R} 4/3. Vanilla.
pub fn summit_prowler() -> CardDefinition {
    creature("Summit Prowler", cost(&[generic(2), r(), r()]), vec![CreatureType::Yeti], 4, 3)
}

/// Snare the Skies — {G}. Target creature gets +1/+1 and gains reach until end of turn.
pub fn snare_the_skies() -> CardDefinition {
    card("Snare the Skies", cost(&[g()]), CardType::Instant, Effect::Seq(vec![pump(target_filtered(R::Creature), 1, 1), grant_eot(Selector::Target(0), Keyword::Reach)]))
}

/// Burning Fields — {4}{R}. Burning Fields deals 5 damage to target opponent or planeswalker.
pub fn burning_fields() -> CardDefinition {
    card("Burning Fields", cost(&[generic(4), r()]), CardType::Sorcery, deal(target_filtered(R::OpponentPlayer.or(R::Planeswalker)), Value::Const(5)))
}

/// Southern Elephant — {3}{G} 3/4. Vanilla.
pub fn southern_elephant() -> CardDefinition {
    creature("Southern Elephant", cost(&[generic(3), g()]), vec![CreatureType::Elephant], 3, 4)
}

/// Misthoof Kirin — {2}{W} 2/1. Flying, vigilance Megamorph {1}{W}
pub fn misthoof_kirin() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Flying, Keyword::Vigilance, Keyword::Megamorph(cost(&[generic(1), w()]))], ..creature("Misthoof Kirin", cost(&[generic(2), w()]), vec![CreatureType::Kirin], 2, 1) }
}

/// Skillful Lunge — {1}{W}. Target creature gets +2/+0 and gains first strike until end of turn.
pub fn skillful_lunge() -> CardDefinition {
    card("Skillful Lunge", cost(&[generic(1), w()]), CardType::Instant, Effect::Seq(vec![pump(target_filtered(R::Creature), 2, 0), grant_eot(Selector::Target(0), Keyword::FirstStrike)]))
}

/// Cleansing Screech — {4}{R}. Cleansing Screech deals 4 damage to any target.
pub fn cleansing_screech() -> CardDefinition {
    card("Cleansing Screech", cost(&[generic(4), r()]), CardType::Sorcery, deal(target_any(), Value::Const(4)))
}

/// Leaf Arrow — {G}. Leaf Arrow deals 3 damage to target creature with flying.
pub fn leaf_arrow() -> CardDefinition {
    card("Leaf Arrow", cost(&[g()]), CardType::Instant, deal(target_filtered(R::Creature.and(R::HasKeyword(Keyword::Flying))), Value::Const(3)))
}

/// Glacial Stalker — {5}{U} 4/5. Morph {4}{U}
pub fn glacial_stalker() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Morph(cost(&[generic(4), u()]))], ..creature("Glacial Stalker", cost(&[generic(5), u()]), vec![CreatureType::Elemental], 4, 5) }
}

/// Kiss of Death — {4}{B}{B}. Kiss of Death deals 4 damage to target opponent or planeswalker. You gain 4 life.
pub fn kiss_of_death() -> CardDefinition {
    card("Kiss of Death", cost(&[generic(4), b(), b()]), CardType::Sorcery, Effect::Seq(vec![deal(target_filtered(R::OpponentPlayer.or(R::Planeswalker)), Value::Const(4)), gain(4)]))
}

/// Watercourser — {2}{U} 2/3. {U}: This creature gets +1/-1 until end of turn.
pub fn watercourser() -> CardDefinition {
    CardDefinition { activated_abilities: vec![act(cost(&[u()]), pump(Selector::This, 1, -1))], ..creature("Watercourser", cost(&[generic(2), u()]), vec![CreatureType::Elemental], 2, 3) }
}

/// Leaping Master — {1}{R} 2/1. {2}{W}: This creature gains flying until end of turn.
pub fn leaping_master() -> CardDefinition {
    CardDefinition { activated_abilities: vec![act(cost(&[generic(2), w()]), grant_eot(Selector::This, Keyword::Flying))], ..creature("Leaping Master", cost(&[generic(1), r()]), vec![CreatureType::Human, CreatureType::Monk], 2, 1) }
}

/// Herald of the Fair — {2}{W} 3/2. When this creature enters, target creature you control gets +1/+1 until end of turn.
pub fn herald_of_the_fair() -> CardDefinition {
    CardDefinition { triggered_abilities: vec![etb(pump(target_filtered(yours(R::Creature)), 1, 1))], ..creature("Herald of the Fair", cost(&[generic(2), w()]), vec![CreatureType::Human], 3, 2) }
}

/// Dark Remedy — {1}{B}. Target creature gets +1/+3 until end of turn.
pub fn dark_remedy() -> CardDefinition {
    card("Dark Remedy", cost(&[generic(1), b()]), CardType::Instant, pump(target_filtered(R::Creature), 1, 3))
}

/// Darklit Gargoyle — {1}{W} 1/2. Flying {B}: This creature gets +2/-1 until end of turn.
pub fn darklit_gargoyle() -> CardDefinition {
    CardDefinition { card_types: vec![CardType::Artifact, CardType::Creature], keywords: vec![Keyword::Flying], activated_abilities: vec![act(cost(&[b()]), pump(Selector::This, 2, -1))], ..creature("Darklit Gargoyle", cost(&[generic(1), w()]), vec![CreatureType::Gargoyle], 1, 2) }
}

/// Trokin High Guard — {3}{W} 3/3. Vanilla.
pub fn trokin_high_guard() -> CardDefinition {
    creature("Trokin High Guard", cost(&[generic(3), w()]), vec![CreatureType::Human, CreatureType::Knight], 3, 3)
}

/// Veteran Cavalier — {W}{W} 2/2. Vigilance
pub fn veteran_cavalier() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Vigilance], ..creature("Veteran Cavalier", cost(&[w(), w()]), vec![CreatureType::Human, CreatureType::Knight], 2, 2) }
}

/// Imperial Outrider — {3}{W} 1/5. Vanilla.
pub fn imperial_outrider() -> CardDefinition {
    creature("Imperial Outrider", cost(&[generic(3), w()]), vec![CreatureType::Human, CreatureType::Knight], 1, 5)
}

/// Elven Lyre — {2}. {1}, {T}, Sacrifice this artifact: Target creature gets +2/+2 until end of turn.
pub fn elven_lyre() -> CardDefinition {
    CardDefinition { activated_abilities: vec![ActivatedAbility { tap_cost: true, sac_cost: true, ..act(cost(&[generic(1)]), pump(target_filtered(R::Creature), 2, 2)) }], ..permanent("Elven Lyre", cost(&[generic(2)]), CardType::Artifact) }
}

/// Updraft Elemental — {2}{U} 1/4. Flying
pub fn updraft_elemental() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Flying], ..creature("Updraft Elemental", cost(&[generic(2), u()]), vec![CreatureType::Elemental], 1, 4) }
}

/// Chorus of Woe — {B}. Creatures you control get +1/+0 until end of turn.
pub fn chorus_of_woe() -> CardDefinition {
    card("Chorus of Woe", cost(&[b()]), CardType::Sorcery, pump(each(yours(R::Creature)), 1, 0))
}

/// Narstad Scrapper — {5} 3/3. {2}: This creature gets +1/+0 until end of turn.
pub fn narstad_scrapper() -> CardDefinition {
    CardDefinition { card_types: vec![CardType::Artifact, CardType::Creature], activated_abilities: vec![act(cost(&[generic(2)]), pump(Selector::This, 1, 0))], ..creature("Narstad Scrapper", cost(&[generic(5)]), vec![CreatureType::Construct], 3, 3) }
}

/// Poison Arrow — {4}{B}{B}. Destroy target nonblack creature. You gain 3 life.
pub fn poison_arrow() -> CardDefinition {
    card("Poison Arrow", cost(&[generic(4), b(), b()]), CardType::Sorcery, Effect::Seq(vec![Effect::Destroy { what: target_filtered(R::Creature.and(R::HasColor(Color::Black).negate())) }, gain(3)]))
}

/// Scaldkin — {3}{U} 2/2. Flying {2}{R}, Sacrifice this creature: It deals 2 damage to any target.
pub fn scaldkin() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Flying], activated_abilities: vec![ActivatedAbility { sac_cost: true, ..act(cost(&[generic(2), r()]), deal(target_any(), Value::Const(2))) }], ..creature("Scaldkin", cost(&[generic(3), u()]), vec![CreatureType::Elemental], 2, 2) }
}

/// Stolen Grain — {4}{B}{B}. Stolen Grain deals 5 damage to target opponent or planeswalker. You gain 5 life.
pub fn stolen_grain() -> CardDefinition {
    card("Stolen Grain", cost(&[generic(4), b(), b()]), CardType::Sorcery, Effect::Seq(vec![deal(target_filtered(R::OpponentPlayer.or(R::Planeswalker)), Value::Const(5)), gain(5)]))
}

/// Tectonic Fiend — {4}{R}{R} 7/7. Echo {4}{R}{R} This creature attacks each combat if able.
pub fn tectonic_fiend() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Echo(cost(&[generic(4), r(), r()])), Keyword::MustAttack], ..creature("Tectonic Fiend", cost(&[generic(4), r(), r()]), vec![CreatureType::Elemental], 7, 7) }
}

/// Lucent Liminid — {3}{W}{W} 3/3. Flying
pub fn lucent_liminid() -> CardDefinition {
    CardDefinition { card_types: vec![CardType::Enchantment, CardType::Creature], keywords: vec![Keyword::Flying], ..creature("Lucent Liminid", cost(&[generic(3), w(), w()]), vec![CreatureType::Elemental], 3, 3) }
}

/// Dark Offering — {4}{B}{B}. Destroy target nonblack creature. You gain 3 life.
pub fn dark_offering() -> CardDefinition {
    card("Dark Offering", cost(&[generic(4), b(), b()]), CardType::Sorcery, Effect::Seq(vec![Effect::Destroy { what: target_filtered(R::Creature.and(R::HasColor(Color::Black).negate())) }, gain(3)]))
}

/// Spring of Eternal Peace — {3}{G}{G}. You gain 8 life.
pub fn spring_of_eternal_peace() -> CardDefinition {
    card("Spring of Eternal Peace", cost(&[generic(3), g(), g()]), CardType::Sorcery, gain(8))
}

/// Howling Fury — {2}{B}. Target creature gets +4/+0 until end of turn.
pub fn howling_fury() -> CardDefinition {
    card("Howling Fury", cost(&[generic(2), b()]), CardType::Sorcery, pump(target_filtered(R::Creature), 4, 0))
}

/// Cloudheath Drake — {4}{U} 3/3. Flying {1}{W}: This creature gains vigilance until end of turn.
pub fn cloudheath_drake() -> CardDefinition {
    CardDefinition { card_types: vec![CardType::Artifact, CardType::Creature], keywords: vec![Keyword::Flying], activated_abilities: vec![act(cost(&[generic(1), w()]), grant_eot(Selector::This, Keyword::Vigilance))], ..creature("Cloudheath Drake", cost(&[generic(4), u()]), vec![CreatureType::Drake], 3, 3) }
}

/// Scion of Glaciers — {2}{U}{U} 2/5. {U}: This creature gets +1/-1 until end of turn.
pub fn scion_of_glaciers() -> CardDefinition {
    CardDefinition { activated_abilities: vec![act(cost(&[u()]), pump(Selector::This, 1, -1))], ..creature("Scion of Glaciers", cost(&[generic(2), u(), u()]), vec![CreatureType::Elemental], 2, 5) }
}

/// Warrior's Charge — {2}{W}. Creatures you control get +1/+1 until end of turn.
pub fn warriors_charge() -> CardDefinition {
    card("Warrior's Charge", cost(&[generic(2), w()]), CardType::Sorcery, pump(each(yours(R::Creature)), 1, 1))
}

/// Knight of the Skyward Eye — {1}{W} 2/2. {3}{G}: This creature gets +3/+3 until end of turn. Activate only once each turn.
pub fn knight_of_the_skyward_eye() -> CardDefinition {
    CardDefinition { activated_abilities: vec![ActivatedAbility { once_per_turn: true, ..act(cost(&[generic(3), g()]), pump(Selector::This, 3, 3)) }], ..creature("Knight of the Skyward Eye", cost(&[generic(1), w()]), vec![CreatureType::Human, CreatureType::Knight], 2, 2) }
}

/// Blistering Dieflyn — {3}{R} 0/1. Flying {B/R}: This creature gets +1/+0 until end of turn.
pub fn blistering_dieflyn() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Flying], activated_abilities: vec![act(cost(&[hybrid(Color::Black, Color::Red)]), pump(Selector::This, 1, 0))], ..creature("Blistering Dieflyn", cost(&[generic(3), r()]), vec![CreatureType::Imp], 0, 1) }
}

/// Folk of the Pines — {4}{G} 2/5. {1}{G}: This creature gets +1/+0 until end of turn.
pub fn folk_of_the_pines() -> CardDefinition {
    CardDefinition { activated_abilities: vec![act(cost(&[generic(1), g()]), pump(Selector::This, 1, 0))], ..creature("Folk of the Pines", cost(&[generic(4), g()]), vec![CreatureType::Dryad], 2, 5) }
}

/// Fanatical Fever — {2}{G}{G}. Target creature gets +3/+0 and gains trample until end of turn.
pub fn fanatical_fever() -> CardDefinition {
    card("Fanatical Fever", cost(&[generic(2), g(), g()]), CardType::Instant, Effect::Seq(vec![pump(target_filtered(R::Creature), 3, 0), grant_eot(Selector::Target(0), Keyword::Trample)]))
}

/// Shambling Strider — {4}{G}{G} 5/5. {R}{G}: This creature gets +1/-1 until end of turn.
pub fn shambling_strider() -> CardDefinition {
    CardDefinition { activated_abilities: vec![act(cost(&[r(), g()]), pump(Selector::This, 1, -1))], ..creature("Shambling Strider", cost(&[generic(4), g(), g()]), vec![CreatureType::Yeti], 5, 5) }
}

/// Basalt Gargoyle — {2}{R} 3/2. Flying Echo {2}{R} {R}: This creature gets +0/+1 until end of turn.
pub fn basalt_gargoyle() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Flying, Keyword::Echo(cost(&[generic(2), r()]))], activated_abilities: vec![act(cost(&[r()]), pump(Selector::This, 0, 1))], ..creature("Basalt Gargoyle", cost(&[generic(2), r()]), vec![CreatureType::Gargoyle], 3, 2) }
}

/// Venerable Lammasu — {6}{W} 5/4. Flying
pub fn venerable_lammasu() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Flying], ..creature("Venerable Lammasu", cost(&[generic(6), w()]), vec![CreatureType::Lammasu], 5, 4) }
}

/// Flamecore Elemental — {2}{R}{R} 5/4. Echo {2}{R}{R}
pub fn flamecore_elemental() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Echo(cost(&[generic(2), r(), r()]))], ..creature("Flamecore Elemental", cost(&[generic(2), r(), r()]), vec![CreatureType::Elemental], 5, 4) }
}

/// Craven Knight — {1}{B} 2/2. This creature can't block.
pub fn craven_knight() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::CantBlock], ..creature("Craven Knight", cost(&[generic(1), b()]), vec![CreatureType::Human, CreatureType::Knight], 2, 2) }
}

/// Desert Drake — {3}{R} 2/2. Flying
pub fn desert_drake() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Flying], ..creature("Desert Drake", cost(&[generic(3), r()]), vec![CreatureType::Drake], 2, 2) }
}

/// Whip-Spine Drake — {3}{U}{U} 3/3. Flying Morph {2}{W}
pub fn whip_spine_drake() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Flying, Keyword::Morph(cost(&[generic(2), w()]))], ..creature("Whip-Spine Drake", cost(&[generic(3), u(), u()]), vec![CreatureType::Drake], 3, 3) }
}

/// Talonrend — {4}{U} 0/5. Flying {U/R}: This creature gets +1/-1 until end of turn.
pub fn talonrend() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Flying], activated_abilities: vec![act(cost(&[hybrid(Color::Blue, Color::Red)]), pump(Selector::This, 1, -1))], ..creature("Talonrend", cost(&[generic(4), u()]), vec![CreatureType::Elemental], 0, 5) }
}
