//! What sets a triggered ability off, in a card's words: "Whenever another creature you control dies".

use super::cost_words::{condition_words, step_words};
use crate::card::{EventKind, EventScope, EventSpec, Predicate, SelectionRequirement as R};
use crate::effect::words::with_article;
use crate::effect::{KeywordAct, PlayerRef, Selector, Value};
use crate::game::types::TurnStep;

/// The part of a trigger's filter that is about what triggered it.
fn subject_filter(p: Option<&Predicate>) -> Option<&R> {
    match p? {
        Predicate::EntityMatches { what: Selector::TriggerSource, filter }
        | Predicate::CastSpellMatches(filter)
        | Predicate::CastSpellFirstMatchingThisTurn(filter) => Some(filter),
        Predicate::All(all) => all.iter().find_map(|p| subject_filter(Some(p))),
        _ => None,
    }
}

/// The filter in words; one of qualities alone takes the noun of what the event is about.
fn filter_noun(event: &EventSpec, plain: &str) -> Option<String> {
    let filter = subject_filter(event.filter.as_ref()).or(event.dealer_filter.as_ref())?;
    let base = match plain {
        "creature" => R::Creature,
        "spell" => R::IsSpellOnStack,
        _ => R::Permanent,
    };
    filter.target_noun().or_else(|| base.and(filter.clone()).target_noun())
}

/// "second", when the trigger is about the nth of a turn.
fn nth(p: Option<&Predicate>) -> Option<&'static str> {
    let n = match p? {
        Predicate::SpellsCastThisTurnEquals { count: Value::Const(n), .. }
        | Predicate::ValueEquals(Value::CardsDrawnThisTurn(_) | Value::SpellsCastThisTurn(_) | Value::InstantsOrSorceriesCastThisTurn(_), Value::Const(n)) => *n,
        Predicate::CastSpellFirstMatchingThisTurn(_) => 1,
        Predicate::All(all) => return all.iter().find_map(|p| nth(Some(p))),
        _ => return None,
    };
    ["first", "second", "third", "fourth", "fifth"].get(usize::try_from(n - 1).ok()?).copied()
}

/// The filter's noun, without whose it is: "nontoken creature".
fn noun(event: &EventSpec, plain: &str) -> String {
    let said = filter_noun(event, plain).unwrap_or_default();
    let said = said.replace(" you control", "").replace(" an opponent controls", "");
    let said = said.trim_start_matches("other ");
    // "nonland permanent" of a spell is a nonland spell.
    if plain == "spell" {
        let kind = said.replace(" permanent", "").replace("permanent", "").replace(" spell", "").replace("spell", "");
        return format!("{} spell", kind.trim()).trim().to_string();
    }
    if said.is_empty() { plain.to_string() } else { said.to_string() }
}

/// Which permanents: "this", "another creature you control", "a creature an opponent controls".
fn permanent(event: &EventSpec, plain: &str) -> String {
    let noun = noun(event, plain);
    let other = filter_noun(event, plain).is_some_and(|n| n.starts_with("other "));
    let one = |noun: &str| if other { format!("another {noun}") } else { with_article(noun) };
    match event.scope {
        EventScope::SelfSource => "this".into(),
        EventScope::EnchantedBySource => "what this is attached to".into(),
        EventScope::AnotherOfYours => format!("another {noun} you control"),
        EventScope::YourControl | EventScope::YourCreatureTargeted | EventScope::FromYourGraveyard => one(&format!("{noun} you control")),
        EventScope::OpponentControl => one(&format!("{noun} an opponent controls")),
        _ => one(&noun),
    }
}

/// Who: "you", "an opponent", "a player".
fn player(event: &EventSpec) -> &'static str {
    if event.actor_is_opponent {
        return "an opponent";
    }
    match event.scope {
        EventScope::EnchantedBySource => "enchanted player",
        EventScope::OpponentControl => "an opponent",
        EventScope::AnyPlayer | EventScope::FromYourGraveyardAnyPlayer => "a player",
        EventScope::ActivePlayer => "the active player",
        _ => "you",
    }
}

/// "draw a card" / "draws a card" as the player is you or not.
fn does(who: &str, verb: &str, rest: &str) -> String {
    let verb = match verb {
        _ if who == "you" => verb.to_string(),
        "lose" => "loses".into(),
        v if v.ends_with("ch") => format!("{v}es"),
        v if v.ends_with('y') && !v.ends_with("ay") => format!("{}ies", &v[..v.len() - 1]),
        v => format!("{v}s"),
    };
    format!("{who} {verb} {rest}").trim_end().to_string()
}

/// "At the beginning of your upkeep", "Whenever you draw a card", "When this enters".
pub(crate) fn trigger_words(event: &EventSpec) -> String {
    if let EventKind::StepBegins(step) = event.kind {
        let whose = match event.scope {
            EventScope::YourControl | EventScope::SelfSource | EventScope::FromYourGraveyard => "your",
            EventScope::OpponentControl => "each opponent's",
            _ if matches!(event.filter, Some(Predicate::IsTurnOf(PlayerRef::EnchantedPlayer))) => "enchanted player's",
            _ => "each player's",
        };
        let step = match step {
            TurnStep::PreCombatMain => "first main phase".into(),
            TurnStep::PostCombatMain => "second main phase".into(),
            TurnStep::Upkeep => "upkeep".into(),
            TurnStep::BeginCombat => return format!("At the beginning of combat on {whose} turn"),
            step => format!("{} step", step_words(step)),
        };
        return format!("At the beginning of {whose} {step}");
    }
    let who = player(event);
    let mine = |plain: &str| permanent(event, plain);
    let act = |verb: &str, rest: &str| does(who, verb, rest);
    let causer = event.causer_filter.as_ref().and_then(R::target_noun);
    let once = matches!(event.scope, EventScope::SelfSource)
        && matches!(
            event.kind,
            EventKind::EntersBattlefield | EventKind::CreatureDied | EventKind::PermanentLeavesBattlefield
                | EventKind::PutIntoGraveyard | EventKind::TurnedFaceUp | EventKind::SpellCast | EventKind::CardCycled
        );
    let what = match &event.kind {
        EventKind::EntersBattlefield => format!("{} enters", mine("permanent")),
        EventKind::CreatureDied => format!("{} dies", mine("creature")),
        EventKind::PermanentDied | EventKind::PutIntoGraveyard => {
            format!("{} is put into a graveyard from the battlefield", mine("permanent"))
        }
        EventKind::CreatureOrArtifactDied => format!("{} is put into a graveyard from the battlefield", mine("creature or artifact")),
        EventKind::PermanentLeavesBattlefield => format!("{} leaves the battlefield", mine("permanent")),
        EventKind::CreatureLeavesBattlefieldNotDying => format!("{} leaves the battlefield without dying", mine("creature")),
        EventKind::CreatureSacrificed | EventKind::PermanentSacrificed if event.scope == EventScope::SelfSource => "you sacrifice this".into(),
        EventKind::CreatureSacrificed => act("sacrifice", &with_article(&noun(event, "creature"))),
        EventKind::PermanentSacrificed => act("sacrifice", &with_article(&noun(event, "permanent"))),
        EventKind::Attacks => match event.scope {
            EventScope::ControllerAttackedByOpponent | EventScope::ControllerAttackedDirectlyByOpponent => "an opponent attacks you".into(),
            _ => format!("{} attacks", mine("creature")),
        },
        EventKind::YouAttack => "you attack".into(),
        EventKind::Exerted => format!("you exert {}", mine("creature")),
        EventKind::Blocks => format!("{} blocks", mine("creature")),
        EventKind::BecomesBlocked => format!("{} becomes blocked", mine("creature")),
        EventKind::BlocksNOrMore(n) => format!("{} blocks {n} or more creatures", mine("creature")),
        EventKind::BecomesBlockedByNOrMore(n) => format!("{} becomes blocked by {n} or more creatures", mine("creature")),
        EventKind::AttacksAndIsntBlocked => format!("{} attacks and isn't blocked", mine("creature")),
        EventKind::DealsCombatDamageToPlayer => format!("{} deals combat damage to a player", mine("creature")),
        EventKind::DealsDamageToPlayer => format!("{} deals damage to a player", mine("creature")),
        EventKind::DealsCombatDamageToPlaneswalker => format!("{} deals combat damage to a planeswalker", mine("creature")),
        EventKind::DealsCombatDamageToCreature => format!("{} deals combat damage to a creature", mine("creature")),
        EventKind::DealsDamageToCreature => format!("{} deals damage to a creature", mine("creature")),
        EventKind::DealsCombatDamage => format!("{} deals combat damage", mine("creature")),
        EventKind::DealsDamage => format!("{} deals damage", mine("creature")),
        EventKind::DealtDamage => format!("{} is dealt damage", mine("creature")),
        EventKind::DealtCombatDamage => format!("{} is dealt combat damage", mine("creature")),
        EventKind::Performed(KeywordAct::Investigated { .. }) => act("investigate", ""),
        EventKind::Performed(KeywordAct::Exploited | KeywordAct::ExploitedNonHuman | KeywordAct::ExploitedNontoken) => {
            format!("{} exploits a creature", mine("creature"))
        }
        EventKind::Performed(KeywordAct::Enlisted) => format!("{} enlists a creature", mine("creature")),
        EventKind::Performed(KeywordAct::BecameRenowned) => format!("{} becomes renowned", mine("creature")),
        EventKind::Performed(KeywordAct::OpenedAttraction) => act("open", "an Attraction"),
        EventKind::Performed(KeywordAct::Bent(_)) => act("bend", ""),
        EventKind::CardExiled | EventKind::CardExiledFrom(_) => "a card is put into exile".into(),
        EventKind::CrewsOrSaddles { .. } => format!("{} crews a Vehicle or saddles a Mount", mine("creature")),
        EventKind::Discovered => act("discover", ""),
        EventKind::Foraged => act("forage", ""),
        EventKind::EvidenceCollected => act("collect", "evidence"),
        EventKind::Encountered => "you encounter this".into(),
        EventKind::Regenerated => format!("{} regenerates", mine("creature")),
        EventKind::WonContest { clash: true } => act("win", "a clash"),
        EventKind::WonContest { .. } => act("win", "a coin flip"),
        EventKind::PermanentDestroyedByEffect => format!("{} is destroyed by a spell or ability", mine("permanent")),
        EventKind::PlayerLeftGame => "a player leaves the game".into(),
        EventKind::PermanentReturnedToHand => format!("{} is returned to its owner's hand", mine("permanent")),
        EventKind::Performed(KeywordAct::DamagedNoncreature) => "a planeswalker or battle is dealt damage".into(),
        EventKind::ControllerDealtCombatDamage => "you're dealt combat damage".into(),
        EventKind::PlayerDamaged => match event.scope {
            EventScope::OpponentControl | EventScope::YourSourceDamagedOpponent => "an opponent is dealt damage".into(),
            EventScope::AnyPlayer | EventScope::YourSourceDamagedAnyPlayer => "a player is dealt damage".into(),
            _ => "you're dealt damage".into(),
        },
        EventKind::YourInstantOrSorceryDealtDamage => "an instant or sorcery spell you control deals damage".into(),
        EventKind::YourInstantOrSorceryDealtDamageToPlayer => "an instant or sorcery spell you control deals damage to an opponent".into(),
        EventKind::CardDrawn if event.scope == EventScope::SelfSource => "you draw this".into(),
        EventKind::CardDrawn => act("draw", &match nth(event.filter.as_ref()) {
            Some(nth) if who == "you" => format!("your {nth} card each turn"),
            Some(nth) => format!("their {nth} card each turn"),
            None => "a card".into(),
        }),
        EventKind::FirstCardDrawnThisTurn => act("draw", if who == "you" { "your first card each turn" } else { "their first card each turn" }),
        EventKind::NthCardDrawnThisTurn(n) => {
            let nth = ["first", "second", "third", "fourth", "fifth"].get((*n as usize).saturating_sub(1)).copied().unwrap_or("next");
            act("draw", &format!("{} {nth} card each turn", if who == "you" { "your" } else { "their" }))
        }
        EventKind::CardDiscarded if event.scope == EventScope::SelfSource => "you discard this".into(),
        EventKind::CardDiscarded => act("discard", &card(event)),
        EventKind::DiscardedOneOrMore => act("discard", "one or more cards"),
        EventKind::CardCycled if event.scope == EventScope::SelfSource => "you cycle this".into(),
        EventKind::CardCycled => act("cycle", &card(event)),
        EventKind::CardMilled | EventKind::Milled => act("mill", "a card"),
        EventKind::LandPlayed => match event.scope {
            EventScope::OpponentControl => "a land an opponent controls enters".into(),
            EventScope::AnyPlayer => "a land enters".into(),
            _ => "a land you control enters".into(),
        },
        EventKind::SpellCast if event.scope == EventScope::SelfSource => "you cast this".into(),
        EventKind::SpellCast => act("cast", &match nth(event.filter.as_ref()) {
            Some(nth) if who == "you" => format!("your {nth} {} each turn", noun(event, "spell")),
            Some(nth) => format!("their {nth} {} each turn", noun(event, "spell")),
            None => with_article(&noun(event, "spell")),
        }),
        EventKind::SpellCopied => act("copy", "a spell"),
        EventKind::SpellCountered => "a spell is countered".into(),
        EventKind::LifeGained => act("gain", "life"),
        EventKind::LifeLost => act("lose", "life"),
        EventKind::PaidLife => act("pay", "life"),
        EventKind::ScriedOrSurveiled => act("scry", "or surveil"),
        EventKind::Scried => act("scry", ""),
        EventKind::Surveilled => act("surveil", ""),
        EventKind::Proliferated => act("proliferate", ""),
        EventKind::CommittedCrime => act("commit", "a crime"),
        EventKind::PlayerSearchedLibrary => act("search", "a library"),
        EventKind::TokenCreated => act("create", "a token"),
        EventKind::RingTempted => "the Ring tempts you".into(),
        EventKind::BecameMonarch => act("become", "the monarch"),
        EventKind::CardLeftGraveyard => match event.scope {
            EventScope::SelfSource => "this leaves your graveyard".into(),
            EventScope::OpponentControl => "a card leaves an opponent's graveyard".into(),
            EventScope::AnyPlayer => "a card leaves a graveyard".into(),
            _ => "one or more cards leave your graveyard".into(),
        },
        EventKind::CounterAdded(kind) => {
            let counter = kind.counted(1);
            match event.scope {
                EventScope::YouPutCounters => format!("you put {counter} on {}", with_article(&noun(event, "permanent"))),
                _ => format!("{counter} is put on {}", mine("permanent")),
            }
        }
        EventKind::AnyCounterAdded => match event.scope {
            EventScope::YouPutCounters => format!("you put a counter on {}", with_article(&noun(event, "permanent"))),
            _ => format!("a counter is put on {}", mine("permanent")),
        },
        EventKind::CounterRemoved(kind) => format!("{} is removed from {}", kind.counted(1), mine("permanent")),
        EventKind::BecameTarget => {
            let by = causer.map_or_else(|| "a spell or ability".into(), |c| with_article(&format!("{c} spell or ability").replace("spell spell", "spell").replace(" permanent", "")));
            match event.scope {
                EventScope::YouTargeted => format!("you become the target of {by}"),
                EventScope::ChosenPlayerTargeted => format!("the chosen player becomes the target of {by}"),
                EventScope::YourPermanentTargetedByOpponent | EventScope::YouOrYourPermanentTargetedByOpponent => {
                    format!("{} you control becomes the target of {by} an opponent controls", with_article(&noun(event, "permanent")))
                }
                _ => format!("{} becomes the target of {by}", mine("permanent")),
            }
        }
        EventKind::Tapped => match event.scope {
            EventScope::YouTapped => format!("you tap {}", with_article(&noun(event, "permanent"))),
            _ => format!("{} becomes tapped", mine("permanent")),
        },
        EventKind::BecomesUntapped => format!("{} becomes untapped", mine("permanent")),
        EventKind::TappedForMana => act("tap", &format!("{} for mana", with_article(&noun(event, "permanent")))),
        EventKind::TurnedFaceUp => format!("{} is turned face up", mine("permanent")),
        EventKind::Transformed => format!("{} transforms", mine("permanent")),
        EventKind::Explored => format!("{} explores", mine("creature")),
        EventKind::Connived => format!("{} connives", mine("creature")),
        EventKind::Mutated => format!("{} mutates", mine("creature")),
        EventKind::Fights => format!("{} fights", mine("creature")),
        EventKind::BecameMonstrous => format!("{} becomes monstrous", mine("creature")),
        EventKind::PhasesIn => format!("{} phases in", mine("permanent")),
        EventKind::PhasesOut => format!("{} phases out", mine("permanent")),
        EventKind::BecameAttached | EventKind::AuraAttached => format!("{} becomes attached", mine("permanent")),
        EventKind::AbilityActivated => "an ability is activated".into(),
        EventKind::AbilityActivatedWith(with) => format!("an ability with {} is activated", format!("{with:?}").to_lowercase()),
        EventKind::RolledDice => act("roll", "one or more dice"),
        EventKind::LostCoinFlip => act("lose", "a coin flip"),
        EventKind::VisitedAttraction => act("visit", "an Attraction"),
        EventKind::DoorUnlocked | EventKind::RoomFullyUnlocked => act("unlock", "a door"),
        EventKind::DungeonCompleted => act("complete", "a dungeon"),
        EventKind::EnergyGained => act("get", "one or more {E}"),
        EventKind::LandPutIntoGraveyard => "a land is put into a graveyard".into(),
        EventKind::DayNightChanged => "day becomes night or night becomes day".into(),
        EventKind::TurnBegins => return "At the beginning of each turn".into(),
        EventKind::ChaosEnsues => "chaos ensues".into(),
        EventKind::SetInMotion => "you set this in motion".into(),
        // No words of its own: the kind's name, split.
        kind => {
            let name = format!("{kind:?}");
            let name = name.split(['(', ' ', '{']).next().unwrap_or_default().to_string();
            let mut out = String::new();
            for ch in name.chars() {
                if ch.is_uppercase() && !out.is_empty() {
                    out.push(' ');
                }
                out.extend(ch.to_lowercase());
            }
            out
        }
    };
    let first = if event.once_per_turn && !once { " for the first time each turn" } else { "" };
    format!("{} {what}{first}", if once { "When" } else { "Whenever" })
}

/// "a creature card", "a card", of a discard or cycling trigger's filter.
fn card(event: &EventSpec) -> String {
    let kind = noun(event, "").replace(" permanent", "").replace("permanent", "");
    with_article(format!("{} card", kind.trim()).trim())
}

/// The trigger's "if": "you control an artifact". "" without one that has words.
pub(crate) fn trigger_condition(event: &EventSpec) -> String {
    fn state(p: &Predicate) -> String {
        match p {
            Predicate::EntityMatches { what: Selector::TriggerSource, .. } => String::new(),
            Predicate::All(all) => {
                let said: Vec<String> = all.iter().map(state).filter(|w| !w.is_empty()).collect();
                said.join(" and ")
            }
            p => condition_words(p),
        }
    }
    event.filter.as_ref().map(state).unwrap_or_default()
}
