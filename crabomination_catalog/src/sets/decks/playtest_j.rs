//! Unstable's Contraptions: cards of a Contraption deck, each "Whenever you crank this Contraption, …" (the rules are
//! `game/contraptions.rs`). Tests in `tests/recent_b/playtest_j.rs`.

use super::cmdr_kit::*;
use super::playtest_kit::*;
use crate::card::{
    ActivatedAbility, ArtifactSubtype, CardDefinition, CardType, CreatureType as C, EventKind, Keyword, SelectionRequirement as R, Subtypes,
    TokenDefinition,
};
use crate::effect::shortcut::{choose_one_then, chosen_one};
use crate::effect::{Duration, Effect, KeywordAct, LookPick, PlayerRef, Selector, Value};
use crate::mana::{Color, ManaCost, cost, generic};

fn contraption(name: &'static str, crank: Effect) -> CardDefinition {
    CardDefinition {
        name,
        card_types: vec![CardType::Artifact],
        subtypes: Subtypes { artifact_subtypes: vec![ArtifactSubtype::Contraption], ..Default::default() },
        triggered_abilities: vec![on_self(EventKind::Performed(KeywordAct::CrankedContraption), crank)],
        ..Default::default()
    }
}

fn host() -> Selector {
    tgt(R::Creature)
}

/// The creature a first step already targeted.
fn it() -> Selector {
    Selector::Target(0)
}

fn also_artifact(what: Selector) -> Effect {
    Effect::AddCardTypeIndefinitely { what, card_type: CardType::Artifact, until_eot: true }
}

fn learns(what: Selector, mana: ManaCost, tap: bool, effect: Effect) -> Effect {
    let ability = ActivatedAbility { tap_cost: tap, ..act(mana, effect) };
    Effect::GainActivatedAbility { what, ability: Box::new(ability), duration: Duration::EndOfTurn }
}

/// "Until end of turn, target creature gains 'Whenever this creature deals combat damage to a player, …'"
fn learns_to_strike(effect: Effect) -> Effect {
    Effect::GrantTriggeredAbility {
        what: host(),
        trigger: Box::new(on_self(EventKind::DealsCombatDamageToPlayer, effect)),
        duration: Duration::EndOfTurn,
    }
}

/// Two six-sided dice, then `then`, which reads their difference (`Value::LastRollSpread`).
pub(super) fn two_dice(then: Effect) -> Effect {
    let roll = Effect::RollDie {
        sides: 6,
        count: n(2),
        modifier: n(0),
        reroll_at_most: 0,
        ignore_lowest: 0,
        results: vec![],
        on_doubles: None,
    };
    seq(vec![roll, then])
}

fn your_creatures() -> Value {
    how_many(yours(R::Creature))
}

fn mightiest() -> Value {
    Value::GreatestPowerControlled { who: PlayerRef::You }
}

fn your_artifacts() -> Value {
    how_many(yours(R::Artifact))
}

fn made(name: &str, colors: Vec<Color>, kind: C, pt: i32) -> TokenDefinition {
    token(name, pt, pt, colors, vec![kind])
}

fn made_of_metal(mut t: TokenDefinition) -> TokenDefinition {
    t.card_types.insert(0, CardType::Artifact);
    t
}

/// Accessories to Murder — target creature gets +X/+0, X the creatures you control.
pub fn accessories_to_murder() -> CardDefinition {
    contraption("Accessories to Murder", pump_by(host(), your_creatures(), n(0)))
}

/// Applied Aeronautics — target creature gets +1/+0 and flying, and is an artifact too.
pub fn applied_aeronautics() -> CardDefinition {
    contraption("Applied Aeronautics", seq(vec![pump(host(), 1, 0), grant_eot(it(), Keyword::Flying), also_artifact(it())]))
}

/// Arms Depot — two +1/+1 counters on target creature.
pub fn arms_depot() -> CardDefinition {
    contraption("Arms Depot", grow(host(), 2))
}

/// Auto-Key — target creature is an artifact too, with "{T}: You gain 3 life."
pub fn auto_key() -> CardDefinition {
    contraption("Auto-Key", seq(vec![learns(host(), ManaCost::default(), true, gain(3)), also_artifact(it())]))
}

/// Bee-Bee Gun — target creature has "{2}: This creature fights another target creature."
pub fn bee_bee_gun() -> CardDefinition {
    let sting = Effect::Fight { attacker: Selector::This, defender: tgt(R::Creature.and(R::OtherThanSource)) };
    contraption("Bee-Bee Gun", learns(host(), cost(&[generic(2)]), false, sting))
}

/// Boomflinger — two dice; their difference in damage to target player or planeswalker.
pub fn boomflinger() -> CardDefinition {
    contraption("Boomflinger", two_dice(dmg(tgt(R::Player.or(R::Planeswalker)), Value::LastRollSpread)))
}

/// Buzz Buggy — target creature gets +2/+0 and trample.
pub fn buzz_buggy() -> CardDefinition {
    contraption("Buzz Buggy", seq(vec![pump(host(), 2, 0), grant_eot(it(), Keyword::Trample)]))
}

/// Deadly Poison Sampler — target creature's hits on a player destroy target creature of theirs.
pub fn deadly_poison_sampler() -> CardDefinition {
    contraption("Deadly Poison Sampler", learns_to_strike(destroy(tgt(R::Creature.and(R::ControlledByTriggerPlayer)))))
}

/// Dictation Quillograph — target creature's hits on a player may loot.
pub fn dictation_quillograph() -> CardDefinition {
    let loot = may("Draw a card, then discard a card?", seq(vec![draw(1), discards(Selector::You, 1, false)]));
    contraption("Dictation Quillograph", learns_to_strike(loot))
}

/// Dispatch Dispensary — a 2/2 black Rogue with menace.
pub fn dispatch_dispensary() -> CardDefinition {
    let rogue = TokenDefinition { keywords: vec![Keyword::Menace], ..made("Rogue", vec![Color::Black], C::Rogue, 2) };
    contraption("Dispatch Dispensary", mint(n(1), rogue))
}

/// Division Table — target player loses 2 life.
pub fn division_table() -> CardDefinition {
    contraption("Division Table", lose(tgt(R::Player), 2))
}

/// Dogsnail Engine — target player gains life equal to your greatest power.
pub fn dogsnail_engine() -> CardDefinition {
    contraption("Dogsnail Engine", Effect::GainLife { who: tgt(R::Player), amount: mightiest() })
}

/// Dual Doomsuits — your sources deal double damage this turn.
pub fn dual_doomsuits() -> CardDefinition {
    contraption("Dual Doomsuits", Effect::DoubleYourSourcesDamageThisTurn)
}

/// Duplication Device — target creature is a copy of any creature, and an artifact too, this turn.
pub fn duplication_device() -> CardDefinition {
    let double = seq(vec![
        Effect::BecomeCopyOfFor { what: it(), source: chosen_one(), duration: Duration::EndOfTurn, non_legendary: false },
        also_artifact(it()),
    ]);
    // The target is named by the first step; the copied creature is chosen, not targeted.
    let model = choose_one_then(each(R::Creature), PlayerRef::You, double);
    contraption("Duplication Device", seq(vec![pump(host(), 0, 0), model]))
}

/// Faerie Aerie — two hasty flying Faerie Spies that draw as they connect, exiled at the next end step.
pub fn faerie_aerie() -> CardDefinition {
    let spy = TokenDefinition {
        keywords: vec![Keyword::Flying, Keyword::Haste],
        triggered_abilities: vec![on_self(EventKind::DealsCombatDamageToPlayer, draw(1))],
        ..token("Faerie Spy", 1, 1, vec![Color::Blue], vec![C::Faerie, C::Spy])
    };
    contraption("Faerie Aerie", seq(vec![mint(n(2), spy), Effect::ExileLastCreatedTokensAtNextEndStep]))
}

/// Genetic Recombinator — up to two target creatures each get +2/+2.
pub fn genetic_recombinator() -> CardDefinition {
    contraption("Genetic Recombinator", up_to(2, R::Creature, pump(it(), 2, 2)))
}

/// Gift Horse — two dice; their difference in 1/1 red Goblins.
pub fn gift_horse() -> CardDefinition {
    contraption("Gift Horse", two_dice(mint(Value::LastRollSpread, made("Goblin", vec![Color::Red], C::Goblin, 1))))
}

/// Gnomeball Machine — two 1/1 colorless Gnome artifact creatures.
pub fn gnomeball_machine() -> CardDefinition {
    contraption("Gnomeball Machine", mint(n(2), made_of_metal(made("Gnome", vec![], C::Gnome, 1))))
}

/// Goblin Slingshot — your creatures get +2/+0 and trample.
pub fn goblin_slingshot() -> CardDefinition {
    let team = || each(yours(R::Creature));
    contraption("Goblin Slingshot", seq(vec![pump(team(), 2, 0), grant_eot(team(), Keyword::Trample)]))
}

/// Guest List — target creature gets -X/-X, X the creature cards in its controller's graveyard.
pub fn guest_list() -> CardDefinition {
    let buried = || Value::CardsInGraveyardMatching { who: PlayerRef::ControllerOf(arc(it())), filter: R::Creature };
    let less = || Value::Diff(arc(n(0)), arc(buried()));
    contraption("Guest List", pump_by(host(), less(), less()))
}

/// Hard Hat Area — two dice; assemble as many Contraptions as they differ by.
pub fn hard_hat_area() -> CardDefinition {
    contraption("Hard Hat Area", two_dice(assemble_by(Value::LastRollSpread)))
}

/// Head Banger — target creature must be blocked this turn if able.
pub fn head_banger() -> CardDefinition {
    contraption("Head Banger", grant_eot(host(), Keyword::MustBeBlocked))
}

/// Hypnotic Swirly Disc — target player mills a card per creature you control.
pub fn hypnotic_swirly_disc() -> CardDefinition {
    contraption("Hypnotic Swirly Disc", Effect::Mill { who: tgt(R::Player), amount: your_creatures() })
}

/// Inflation Station — target creature gets +3/+3.
pub fn inflation_station() -> CardDefinition {
    contraption("Inflation Station", pump(host(), 3, 3))
}

/// Insufferable Syphon — target player discards a card.
pub fn insufferable_syphon() -> CardDefinition {
    contraption("Insufferable Syphon", discards(tgt(R::Player), 1, false))
}

/// Jamming Device — target player's creatures get -1/-1.
pub fn jamming_device() -> CardDefinition {
    let crowd = Selector::ControlledBy { who: PlayerRef::Target(0), filter: R::Creature };
    contraption("Jamming Device", target_player(R::Player, pump(crowd, -1, -1)))
}

/// Lackey Recycler — target creature card from your graveyard to the top of your library.
pub fn lackey_recycler() -> CardDefinition {
    contraption("Lackey Recycler", on_top(tgt(R::Creature.from_your_graveyard())))
}

/// Mandatory Friendship Shackles — target creature gets -1/-1.
pub fn mandatory_friendship_shackles() -> CardDefinition {
    contraption("Mandatory Friendship Shackles", pump(host(), -1, -1))
}

/// Neural Network — borrow target creature of an opponent's no stronger than its controller's graveyard has creature cards.
pub fn neural_network() -> CardDefinition {
    let mark = tgt(theirs(R::Creature).and(R::PowerAtMostItsControllersBuriedCreatures));
    contraption(
        "Neural Network",
        seq(vec![
            Effect::GainControl { what: mark, to: None, duration: Duration::EndOfTurn },
            untap(it()),
            grant_eot(it(), Keyword::Haste),
        ]),
    )
}

/// Oaken Power Suit — target creature gets +X/+X, X your greatest power.
pub fn oaken_power_suit() -> CardDefinition {
    contraption("Oaken Power Suit", pump_by(host(), mightiest(), mightiest()))
}

/// Optical Optimizer — target creature is an artifact too, with "{T}: Draw a card."
pub fn optical_optimizer() -> CardDefinition {
    contraption("Optical Optimizer", seq(vec![learns(host(), ManaCost::default(), true, draw(1)), also_artifact(it())]))
}

/// Pet Project — target creature card from an opponent's graveyard onto your battlefield.
pub fn pet_project() -> CardDefinition {
    let pet = tgt(R::Creature.and(R::InOpponentGraveyard));
    contraption("Pet Project", Effect::Move { what: pet, to: onto_yours(false) })
}

/// Quick-Stick Lick Trick — target creature gets +1/+1 and lifelink.
pub fn quick_stick_lick_trick() -> CardDefinition {
    contraption("Quick-Stick Lick Trick", seq(vec![pump(host(), 1, 1), grant_eot(it(), Keyword::Lifelink)]))
}

/// Rapid Prototyper — an X/X colorless Construct artifact creature, X the artifacts you control.
pub fn rapid_prototyper() -> CardDefinition {
    let model = TokenDefinition {
        dynamic_pt: Some((your_artifacts(), your_artifacts())),
        ..made_of_metal(made("Construct", vec![], C::Construct, 0))
    };
    contraption("Rapid Prototyper", mint(n(1), model))
}

/// Record Store — one of your top X cards to hand, the rest on the bottom at random, X the artifacts you control.
pub fn record_store() -> CardDefinition {
    contraption(
        "Record Store",
        Effect::LookPickToHand(Box::new(LookPick { count: your_artifacts(), rest_bottom_random: true, ..Default::default() })),
    )
}

/// Refibrillator — target creature card from your graveyard to your hand.
pub fn refibrillator() -> CardDefinition {
    contraption("Refibrillator", to_hand(tgt(R::Creature.from_your_graveyard())))
}

/// Sap Sucker — {G} that stays until end of turn.
pub fn sap_sucker() -> CardDefinition {
    contraption("Sap Sucker", Effect::AddManaKeptThisTurn { who: PlayerRef::You, colors: vec![Color::Green] })
}

/// Sundering Fork — destroy target artifact.
pub fn sundering_fork() -> CardDefinition {
    contraption("Sundering Fork", destroy(tgt(R::Artifact)))
}

/// Targeting Rocket — target creature blocks this turn if able.
pub fn targeting_rocket() -> CardDefinition {
    contraption("Targeting Rocket", grant_eot(host(), Keyword::MustBlock))
}

/// Thud-for-Duds — two dice; their difference in damage to target creature.
pub fn thud_for_duds() -> CardDefinition {
    contraption("Thud-for-Duds", two_dice(dmg(host(), Value::LastRollSpread)))
}

/// Top-Secret Tunnel — target creature can't be blocked this turn.
pub fn top_secret_tunnel() -> CardDefinition {
    contraption("Top-Secret Tunnel", grant_eot(host(), Keyword::Unblockable))
}

/// Tread Mill — target creature gets +1/+2 and vigilance, and is an artifact too.
pub fn tread_mill() -> CardDefinition {
    contraption("Tread Mill", seq(vec![pump(host(), 1, 2), grant_eot(it(), Keyword::Vigilance), also_artifact(it())]))
}

/// Turbo-Thwacking Auto-Hammer — target creature gains double strike.
pub fn turbo_thwacking_auto_hammer() -> CardDefinition {
    contraption("Turbo-Thwacking Auto-Hammer", grant_eot(host(), Keyword::DoubleStrike))
}

/// Twiddlestick Charger — tap or untap target creature.
pub fn twiddlestick_charger() -> CardDefinition {
    contraption("Twiddlestick Charger", Effect::TapOrUntap { what: host() })
}

/// Widget Contraption — it assembles a Contraption.
pub fn widget_contraption() -> CardDefinition {
    contraption("Widget Contraption", assemble(1))
}
