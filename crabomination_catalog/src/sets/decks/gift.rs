//! Bloomburrow **Gift** cards (CR 702.165). Each spell may promise its gift to
//! an opponent as it's cast (`GameAction::CastGift`); if promised, the opponent
//! receives the gift and the spell resolves its enhanced `gifted_effect`
//! instead of the printed base `effect`. Tracked in `docs/DECK_FEATURES.md`.

use crate::card::{
    AdditionalCastCost, CardDefinition, CardType, CreatureType, Effect, Gift, Keyword,
    SelectionRequirement, Selector, Subtypes, TokenDefinition, Value,
};
use crate::effect::shortcut::{each_your_creature, target_filtered};
use crate::effect::{Duration, PlayerRef, ZoneDest};
use crate::mana::{Color, b, cost, g, generic, r, u, w};

/// The promised opponent draws a card — the "Gift a card" payload (CR 702.174e).
fn opponent_draws_one() -> Effect {
    Effect::Draw {
        who: Selector::Player(PlayerRef::ChosenPlayerOfSource),
        amount: Value::Const(1),
    }
}

/// The promised opponent creates a Food — the "Gift a Food" payload (CR 702.174d).
fn opponent_food() -> Effect {
    Effect::CreateToken {
        who: PlayerRef::ChosenPlayerOfSource,
        count: Value::Const(1),
        definition: std::sync::Arc::new(crabomination_base::tokens::food_token()),
    }
}

/// A tapped 1/1 blue Fish — the gift on the Bloomburrow blue/green cards.
fn tapped_fish_token() -> TokenDefinition {
    TokenDefinition {
        name: "Fish".into(),
        power: 1,
        toughness: 1,
        card_types: vec![CardType::Creature],
        colors: vec![Color::Blue],
        subtypes: Subtypes {
            creature_types: vec![CreatureType::Fish],
            ..Default::default()
        },
        tapped: true,
        ..Default::default()
    }
}

/// Crumb and Get It — {W} Instant. Gift a Food. Target creature you control
/// gets +2/+2; if the gift was promised, it also gains indestructible.
pub fn crumb_and_get_it() -> CardDefinition {
    let pump = Effect::PumpPT {
        what: target_filtered(
            SelectionRequirement::Creature.and(SelectionRequirement::ControlledByYou),
        ),
        power: Value::Const(2),
        toughness: Value::Const(2),
        duration: Duration::EndOfTurn,
    };
    CardDefinition {
        name: "Crumb and Get It",
        cost: cost(&[w()]),
        card_types: vec![CardType::Instant],
        effect: pump.clone(),
        gift: Some(Box::new(Gift {
            label: "a Food",
            gifted_effect: Effect::Seq(vec![
                Effect::CreateToken {
                    who: PlayerRef::ChosenPlayerOfSource,
                    count: Value::Const(1),
                    definition: std::sync::Arc::new(crabomination_base::tokens::food_token()),
                },
                pump,
                Effect::GrantKeyword {
                    what: Selector::Target(0),
                    keyword: Keyword::Indestructible,
                    duration: Duration::EndOfTurn,
                },
            ]),
        })),
        ..Default::default()
    }
}

/// Blooming Blast — {1}{R} Instant. Gift a Treasure. Deal 2 damage to target
/// creature; if the gift was promised, also deal 3 damage to that creature's
/// controller.
pub fn blooming_blast() -> CardDefinition {
    let bolt = Effect::DealDamage {
        to: crate::effect::shortcut::target_filtered(crate::card::SelectionRequirement::Creature),
        amount: Value::Const(2),
    };
    CardDefinition {
        name: "Blooming Blast",
        cost: cost(&[generic(1), r()]),
        card_types: vec![CardType::Instant],
        effect: bolt.clone(),
        gift: Some(Box::new(Gift {
            label: "a Treasure",
            gifted_effect: Effect::Seq(vec![
                Effect::CreateToken {
                    who: PlayerRef::ChosenPlayerOfSource,
                    count: Value::Const(1),
                    definition: std::sync::Arc::new(crabomination_base::tokens::treasure_token()),
                },
                bolt,
                Effect::DealDamage {
                    to: Selector::Player(PlayerRef::ControllerOf(std::sync::Arc::new(Selector::Target(0)))),
                    amount: Value::Const(3),
                },
            ]),
        })),
        ..Default::default()
    }
}

/// Longstalk Brawl — {G} Sorcery. Gift a tapped Fish. Choose target creature
/// you control and target creature you don't control. If the gift was promised,
/// put a +1/+1 counter on the creature you control. Then they fight.
pub fn longstalk_brawl() -> CardDefinition {
    let fight = Effect::Fight {
        attacker: Selector::TargetFiltered {
            slot: 0,
            filter: SelectionRequirement::Creature.and(SelectionRequirement::ControlledByYou),
        },
        defender: Selector::TargetFiltered {
            slot: 1,
            filter: SelectionRequirement::Creature.and(SelectionRequirement::ControlledByYou.negate()),
        },
    };
    CardDefinition {
        name: "Longstalk Brawl",
        cost: cost(&[g()]),
        card_types: vec![CardType::Sorcery],
        effect: fight.clone(),
        gift: Some(Box::new(Gift {
            label: "a tapped Fish",
            gifted_effect: Effect::Seq(vec![
                Effect::CreateToken {
                    who: PlayerRef::ChosenPlayerOfSource,
                    count: Value::Const(1),
                    definition: std::sync::Arc::new(tapped_fish_token()),
                },
                Effect::AddCounter {
                    what: Selector::Target(0),
                    kind: crate::card::CounterType::PlusOnePlusOne,
                    amount: Value::Const(1),
                },
                fight,
            ]),
        })),
        ..Default::default()
    }
}

/// Into the Flood Maw — {U} Instant. Gift a tapped Fish. Return target creature
/// an opponent controls to its owner's hand; if the gift was promised, instead
/// return target nonland permanent an opponent controls.
pub fn into_the_flood_maw() -> CardDefinition {
    CardDefinition {
        name: "Into the Flood Maw",
        cost: cost(&[u()]),
        card_types: vec![CardType::Instant],
        effect: Effect::Move {
            what: target_filtered(
                SelectionRequirement::Creature.and(SelectionRequirement::ControlledByOpponent),
            ),
            to: ZoneDest::Hand(PlayerRef::OwnerOf(std::sync::Arc::new(Selector::Target(0)))),
        },
        gift: Some(Box::new(Gift {
            label: "a tapped Fish",
            gifted_effect: Effect::Seq(vec![
                Effect::CreateToken {
                    who: PlayerRef::ChosenPlayerOfSource,
                    count: Value::Const(1),
                    definition: std::sync::Arc::new(tapped_fish_token()),
                },
                Effect::Move {
                    what: target_filtered(
                        SelectionRequirement::Permanent
                            .and(SelectionRequirement::Nonland)
                            .and(SelectionRequirement::ControlledByOpponent),
                    ),
                    to: ZoneDest::Hand(PlayerRef::OwnerOf(std::sync::Arc::new(Selector::Target(0)))),
                },
            ]),
        })),
        ..Default::default()
    }
}

/// Long River's Pull — {U}{U} Instant. Gift a card. Counter target creature
/// spell; if the gift was promised, instead counter target spell.
pub fn long_rivers_pull() -> CardDefinition {
    CardDefinition {
        name: "Long River's Pull",
        cost: cost(&[u(), u()]),
        card_types: vec![CardType::Instant],
        effect: Effect::CounterSpell {
            what: target_filtered(
                SelectionRequirement::IsSpellOnStack
                    .and(SelectionRequirement::HasCardType(CardType::Creature)),
            ),
        },
        gift: Some(Box::new(Gift {
            label: "a card",
            gifted_effect: Effect::Seq(vec![
                opponent_draws_one(),
                Effect::CounterSpell {
                    what: target_filtered(SelectionRequirement::IsSpellOnStack),
                },
            ]),
        })),
        ..Default::default()
    }
}

/// Dawn's Truce — {1}{W} Instant. Gift a card. Permanents you control gain
/// hexproof, and so do you; if the gift was promised, they also gain
/// indestructible.
pub fn dawns_truce() -> CardDefinition {
    let your_perms = || Selector::ControlledBy {
        who: PlayerRef::You,
        filter: SelectionRequirement::Permanent,
    };
    let grant = |kw| Effect::GrantKeyword {
        what: your_perms(),
        keyword: kw,
        duration: Duration::EndOfTurn,
    };
    let you_hexproof = || Effect::PlayerHexproofThisTurn { who: Selector::You };
    CardDefinition {
        name: "Dawn's Truce",
        cost: cost(&[generic(1), w()]),
        card_types: vec![CardType::Instant],
        effect: Effect::Seq(vec![you_hexproof(), grant(Keyword::Hexproof)]),
        gift: Some(Box::new(Gift {
            label: "a card",
            gifted_effect: Effect::Seq(vec![
                opponent_draws_one(),
                you_hexproof(),
                grant(Keyword::Hexproof),
                grant(Keyword::Indestructible),
            ]),
        })),
        ..Default::default()
    }
}

/// Wildfire Howl — {1}{R}{R} Sorcery. Gift a card. Deal 2 damage to each
/// creature; if the gift was promised, also deal 1 damage to any target.
pub fn wildfire_howl() -> CardDefinition {
    let sweep = || Effect::ForEach {
        selector: Selector::EachPermanent(SelectionRequirement::Creature),
        body: Box::new(Effect::DealDamage {
            to: Selector::TriggerSource,
            amount: Value::Const(2),
        }),
    };
    CardDefinition {
        name: "Wildfire Howl",
        cost: cost(&[generic(1), r(), r()]),
        card_types: vec![CardType::Sorcery],
        effect: sweep(),
        gift: Some(Box::new(Gift {
            label: "a card",
            gifted_effect: Effect::Seq(vec![
                opponent_draws_one(),
                Effect::DealDamage {
                    to: crate::effect::shortcut::target_any(),
                    amount: Value::Const(1),
                },
                sweep(),
            ]),
        })),
        ..Default::default()
    }
}

/// Mind Spiral — {4}{U} Sorcery. Gift a tapped Fish. Target player draws three
/// cards; if the gift was promised, tap target creature an opponent controls
/// and put a stun counter on it.
pub fn mind_spiral() -> CardDefinition {
    let draw3 = || Effect::Draw {
        who: target_filtered(SelectionRequirement::Player),
        amount: Value::Const(3),
    };
    let opp_creature = || Selector::TargetFiltered {
        slot: 1,
        filter: SelectionRequirement::Creature.and(SelectionRequirement::ControlledByOpponent),
    };
    CardDefinition {
        name: "Mind Spiral",
        cost: cost(&[generic(4), u()]),
        card_types: vec![CardType::Sorcery],
        effect: draw3(),
        gift: Some(Box::new(Gift {
            label: "a tapped Fish",
            gifted_effect: Effect::Seq(vec![
                Effect::CreateToken {
                    who: PlayerRef::ChosenPlayerOfSource,
                    count: Value::Const(1),
                    definition: std::sync::Arc::new(tapped_fish_token()),
                },
                draw3(),
                Effect::Tap {
                    what: opp_creature(),
                },
                Effect::AddCounter {
                    what: opp_creature(),
                    kind: crate::card::CounterType::Stun,
                    amount: Value::Const(1),
                },
            ]),
        })),
        ..Default::default()
    }
}

/// Peerless Recycling — {1}{G} Instant. Gift a card. Return target permanent
/// card from your graveyard to your hand; if the gift was promised, return two.
pub fn peerless_recycling() -> CardDefinition {
    let ret = |slot| Effect::Move {
        what: Selector::TargetFiltered {
            slot,
            filter: SelectionRequirement::InYourGraveyard.and(SelectionRequirement::Permanent).unlike_slots(0..slot),
        },
        to: ZoneDest::Hand(PlayerRef::You),
    };
    CardDefinition {
        name: "Peerless Recycling",
        cost: cost(&[generic(1), g()]),
        card_types: vec![CardType::Instant],
        effect: ret(0),
        gift: Some(Box::new(Gift {
            label: "a card",
            gifted_effect: Effect::Seq(vec![opponent_draws_one(), ret(0), ret(1)]),
        })),
        ..Default::default()
    }
}

/// Sazacap's Brew — {1}{R} Instant. Additional cost: discard a card. Gift a
/// tapped Fish. Target player draws two cards; if the gift was promised, target
/// creature you control gets +2/+0 until end of turn.
pub fn sazacaps_brew() -> CardDefinition {
    let draw2 = || Effect::Draw {
        who: target_filtered(SelectionRequirement::Player),
        amount: Value::Const(2),
    };
    CardDefinition {
        name: "Sazacap's Brew",
        cost: cost(&[generic(1), r()]),
        card_types: vec![CardType::Instant],
        additional_cast_cost: vec![AdditionalCastCost::Discard {
            count: 1,
            filter: None,
        }],
        effect: draw2(),
        gift: Some(Box::new(Gift {
            label: "a tapped Fish",
            gifted_effect: Effect::Seq(vec![
                Effect::CreateToken {
                    who: PlayerRef::ChosenPlayerOfSource,
                    count: Value::Const(1),
                    definition: std::sync::Arc::new(tapped_fish_token()),
                },
                draw2(),
                Effect::PumpPT {
                    what: Selector::TargetFiltered {
                        slot: 1,
                        filter: SelectionRequirement::Creature
                            .and(SelectionRequirement::ControlledByYou),
                    },
                    power: Value::Const(2),
                    toughness: Value::Const(0),
                    duration: Duration::EndOfTurn,
                },
            ]),
        })),
        ..Default::default()
    }
}

/// Dewdrop Cure — {2}{W} Sorcery. Gift a card. Return up to two target creature
/// cards each with mana value 2 or less from your graveyard to the battlefield;
/// if the gift was promised, return up to three instead.
pub fn dewdrop_cure() -> CardDefinition {
    let reanimate = |max| Effect::ApplyToTargets {
        max_targets: max,
        min_targets: 0,
        filter: SelectionRequirement::Creature
            .and(SelectionRequirement::InYourGraveyard)
            .and(SelectionRequirement::ManaValueAtMost(2)),
        effect: Box::new(Effect::Move {
            what: Selector::Target(0),
            to: ZoneDest::Battlefield {
                controller: PlayerRef::You,
                tapped: false,
            },
        }),
    };
    CardDefinition {
        name: "Dewdrop Cure",
        cost: cost(&[generic(2), w()]),
        card_types: vec![CardType::Sorcery],
        effect: reanimate(2),
        gift: Some(Box::new(Gift {
            label: "a card",
            gifted_effect: Effect::Seq(vec![opponent_draws_one(), reanimate(3)]),
        })),
        ..Default::default()
    }
}

/// Consumed by Greed — {1}{B}{B} Instant. Gift a card. Target opponent
/// sacrifices a creature with the greatest power among creatures they control;
/// if the gift was promised, also return target creature card from your
/// graveyard to your hand.
pub fn consumed_by_greed() -> CardDefinition {
    // "**Target** opponent sacrifices …" — one opponent, chosen at cast time.
    // `EachOpponent` is the same seat in a duel and the whole table in a pod,
    // which turned a one-creature edict into a board sweep.
    let edict = || Effect::SacrificeGreatestMV {
        who: target_filtered(SelectionRequirement::OpponentPlayer),
        count: Value::Const(1),
        filter: SelectionRequirement::Creature,
        by_power: true,
    };
    CardDefinition {
        name: "Consumed by Greed",
        cost: cost(&[generic(1), b(), b()]),
        card_types: vec![CardType::Instant],
        effect: edict(),
        gift: Some(Box::new(Gift {
            label: "a card",
            gifted_effect: Effect::Seq(vec![
                opponent_draws_one(),
                edict(),
                // Slot 1: the opponent above is slot 0 now.
                Effect::Move {
                    what: Selector::TargetFiltered {
                        slot: 1,
                        filter: SelectionRequirement::Creature
                            .and(SelectionRequirement::InYourGraveyard),
                    },
                    to: ZoneDest::Hand(PlayerRef::You),
                },
            ]),
        })),
        ..Default::default()
    }
}

/// Valley Rally — {2}{R} Instant. Gift a Food. Creatures you control get +2/+0;
/// if the gift was promised, target creature you control also gains first strike.
pub fn valley_rally() -> CardDefinition {
    let pump = Effect::PumpPT {
        what: each_your_creature(),
        power: Value::Const(2),
        toughness: Value::Const(0),
        duration: Duration::EndOfTurn,
    };
    CardDefinition {
        name: "Valley Rally",
        cost: cost(&[generic(2), r()]),
        card_types: vec![CardType::Instant],
        effect: pump.clone(),
        gift: Some(Box::new(Gift {
            label: "a Food",
            gifted_effect: Effect::Seq(vec![
                opponent_food(),
                pump,
                Effect::GrantKeyword {
                    what: Selector::TargetFiltered { slot: 0, filter: crate::card::SelectionRequirement::Creature.and(crate::card::SelectionRequirement::ControlledByYou) },
                    keyword: Keyword::FirstStrike,
                    duration: Duration::EndOfTurn,
                },
            ]),
        })),
        ..Default::default()
    }
}
