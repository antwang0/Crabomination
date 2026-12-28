//! Convention promos and holiday cards the ordinary rules carry whole. Tests in `tests/recent_b/playtest_y.rs`.

use super::cmdr_kit::*;
use super::playtest_kit::*;
use crate::card::{
    CardDefinition, CardType, CounterType, CreatureType as C, EventKind, EventScope, Keyword, LoyaltyAbility, Predicate, SelectionRequirement as R,
    Supertype, TokenDefinition,
};
use crate::effect::{Effect, ManaPayload, PlayerRef, Selector, StaticEffect, Value};
use crate::mana::{b, cost, g, generic, mono_hybrid, r, u, w, Color};

fn legend(d: CardDefinition) -> CardDefinition {
    CardDefinition { supertypes: vec![Supertype::Legendary], ..d }
}

fn loyalty(loyalty_cost: i32, effect: Effect) -> LoyaltyAbility {
    LoyaltyAbility { loyalty_cost, effect, ..Default::default() }
}

fn walker(name: &'static str, mana: crate::mana::ManaCost, base_loyalty: u32, loyalty_abilities: Vec<LoyaltyAbility>) -> CardDefinition {
    CardDefinition { base_loyalty, loyalty_abilities, ..legend(card(name, mana, CardType::Planeswalker, Effect::Noop)) }
}

/// Gleemox — {0} artifact. {T}: one mana of any color. This card is banned.
pub fn gleemox() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![tap_act(cost(&[]), add(ManaPayload::AnyOneColor(n(1))))],
        ..card("Gleemox", cost(&[]), CardType::Artifact, Effect::Noop)
    }
}

/// Dungeon Master — {2}{W}{U}, loyalty 1d4+1. +1: a target opponent gets a 1/1 Skeleton whose death gains their opponents 2 life. +1: roll
/// a d20; a 1 skips your next turn, 12 or more draws a card. −6: a party of four.
pub fn dungeon_master() -> CardDefinition {
    let skeleton = TokenDefinition {
        triggered_abilities: vec![crate::effect::shortcut::on_dies(Effect::GainLife { who: opponents(), amount: n(2) })],
        ..token("Skeleton", 1, 1, vec![Color::Black], vec![C::Skeleton])
    };
    let hand_over = target_player(R::OpponentPlayer, Effect::CreateToken { who: PlayerRef::Target(0), count: n(1), definition: arc(skeleton) });
    // "Fighter" is no creature type.
    let member = |name, p, t, c, kinds, k| TokenDefinition { keywords: vec![k], ..token(name, p, t, vec![c], kinds) };
    let party = seq(vec![
        mint(n(1), member("Fighter", 3, 3, Color::Red, vec![], Keyword::FirstStrike)),
        mint(n(1), member("Cleric", 1, 1, Color::White, vec![C::Cleric], Keyword::Lifelink)),
        mint(n(1), member("Rogue", 2, 2, Color::Black, vec![C::Rogue], Keyword::Hexproof)),
        mint(n(1), member("Wizard", 1, 1, Color::Blue, vec![C::Wizard], Keyword::Flying)),
    ]);
    let skip = Effect::SkipTurns { who: PlayerRef::You, count: n(1) };
    let nerve = Effect::AddCounter { what: Selector::This, kind: CounterType::Loyalty, amount: Value::LastDieRoll };
    let plays = vec![loyalty(1, hand_over), loyalty(1, roll(20, vec![(1, 1, skip), (12, 20, draw(1))])), loyalty(-6, party)];
    CardDefinition { as_enters_effect: Some(roll(4, vec![(1, 4, nerve)])), ..walker("Dungeon Master", cost(&[generic(2), w(), u()]), 1, plays) }
}

fn roll(sides: u8, results: Vec<(u8, u8, Effect)>) -> Effect {
    Effect::RollDie { sides, count: n(1), modifier: n(0), reroll_at_most: 0, ignore_lowest: 0, results, on_doubles: None }
}

/// Inzerva, Master of Insights — {1}{2/U}{2/R}, loyalty 4. +2: draw two, discard one. −2: arrange the top two of each other player's
/// library, some on the bottom; scry 2. −4: an emblem: their hands are revealed, and each card they draw costs them 1.
pub fn inzerva_master_of_insights() -> CardDefinition {
    let pry = Effect::ForEachOpponent {
        body: Box::new(Effect::LookTopArrangeTopOrBottom { who: PlayerRef::Triggerer, amount: n(2) }),
    };
    let emblem = Effect::CreateEmblem {
        who: PlayerRef::You,
        name: "Inzerva, Master of Insights".into(),
        triggered: vec![on(EventKind::CardDrawn, EventScope::OpponentControl, dmg(player(PlayerRef::Triggerer), n(1)))],
        statics: vec![stat("Your opponents play with their hands revealed.", StaticEffect::OpponentsPlayWithHandsRevealed)],
    };
    walker(
        "Inzerva, Master of Insights",
        cost(&[generic(1), mono_hybrid(2, Color::Blue), mono_hybrid(2, Color::Red)]),
        4,
        vec![
            loyalty(2, seq(vec![draw(2), discards(Selector::You, 1, false)])),
            loyalty(-2, seq(vec![pry, Effect::Scry { who: PlayerRef::You, amount: n(2) }])),
            loyalty(-4, emblem),
        ],
    )
}

/// Kharis & the Beholder — {1}{G}{G}{W}{W} 1/20 flier. Enters and each of your upkeeps: a 1/1 white Human and a charisma check, a d20
/// and your creatures. Over 11, each of them gets a +1/+1 counter; a natural 20 copies the nonlegendary ones.
pub fn kharis_and_the_beholder() -> CardDefinition {
    let creatures = || yours(R::Creature);
    let charm = when(
        Predicate::ValueAtLeast(Value::Sum(vec![Value::LastDieRoll, how_many(creatures())]), n(12)),
        grow(each(creatures()), 1),
    );
    let crit = when(
        Predicate::ValueEquals(Value::LastDieRoll, n(20)),
        Effect::ForEach {
            selector: each(creatures().and(R::HasSupertype(Supertype::Legendary).negate())),
            body: Box::new(crate::effect::shortcut::token_copy_of(PlayerRef::You, n(1), Selector::TriggerSource)),
        },
    );
    let check = || seq(vec![mint(n(1), token("Human", 1, 1, vec![Color::White], vec![C::Human])), roll(20, vec![(1, 20, seq(vec![charm.clone(), crit.clone()]))])]);
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![crate::effect::shortcut::etb(check()), upkeep(check())],
        ..legend(creature("Kharis & the Beholder", cost(&[generic(1), g(), g(), w(), w()]), vec![C::Dragon, C::Eye, C::Wizard], 1, 20))
    }
}

/// Ersta, Friend to All — {W}{U}{B}{R}{G}, loyalty 5, a commander. +1: a 1/1 Human Wizard of all colors. −3: a free copy of a tutor of
/// your choice (Booster Tutor aside: no game here has a booster to open). −8: an emblem: twenty Wizards on your upkeep win the game.
pub fn ersta_friend_to_all() -> CardDefinition {
    let tutors = ["Enlightened Tutor", "Mystical Tutor", "Imperial Recruiter", "Worldly Tutor"];
    let ask = choose_among(tutors.iter().map(|&t| (t, Effect::CastRandomCopyFree { filter: named(t) })).collect());
    let crowd = filtered(upkeep(Effect::WinGame { who: PlayerRef::You }), control_n(kind(C::Wizard), 20));
    let emblem = Effect::CreateEmblem { who: PlayerRef::You, name: "Ersta, Friend to All".into(), triggered: vec![crowd], statics: vec![] };
    CardDefinition {
        can_be_commander: true,
        ..walker(
            "Ersta, Friend to All",
            cost(&[w(), u(), b(), r(), g()]),
            5,
            vec![loyalty(1, mint(n(1), token("Human Wizard", 1, 1, Color::ALL.to_vec(), vec![C::Human, C::Wizard]))), loyalty(-3, ask), loyalty(-8, emblem)],
        )
    }
}
