//! What an effect does, in a card's words: menu rows, mode pickers, prompts.

use super::*;

/// What kind of card a filter asks for: "creature", "" for any. Where it is goes unsaid.
pub fn card_kind(filter: &SelectionRequirement) -> String {
    let mut said = filter.target_noun().unwrap_or_default();
    for more in [" permanent", " in your graveyard", " in a graveyard", " in an opponent's graveyard"] {
        said = said.replace(more, "");
    }
    said
}

/// "a creature card", "an artifact card", "a card", of a filter's noun.
pub(super) fn a_card(noun: &str) -> String {
    let noun = noun.trim_end_matches("card").trim_end();
    let an = if noun.to_lowercase().starts_with(['a', 'e', 'i', 'o', 'u']) { "an" } else { "a" };
    // "a creature card with power 2 or less".
    let at = [" with ", " named ", " that "].iter().filter_map(|tail| noun.find(tail)).min().unwrap_or(noun.len());
    if noun.is_empty() { "a card".into() } else { format!("{an} {} card{}", &noun[..at], &noun[at..]) }
}

/// "target creature gains flying until end of turn"; "can't block" isn't gained.
fn gains(who: &str, keywords: &[crate::card::Keyword], until: &str) -> String {
    let said = |k: &String| match k.as_str() {
        "unblockable" => "can't be blocked".to_string(),
        k => k.to_string(),
    };
    const DOES: [&str; 8] = ["can ", "can't ", "must ", "doesn't ", "deals ", "assigns ", "attacks ", "untaps "];
    let (does, has): (Vec<String>, Vec<String>) =
        keywords.iter().map(|k| said(&k.words())).partition(|w| DOES.iter().any(|d| w.starts_with(d)));
    match (does.is_empty(), has.is_empty()) {
        (false, true) => format!("{who} {}{}", does.join(" and "), until.replace(" until end of turn", " this turn")),
        (false, false) => format!("{who} gains {} and {}{until}", has.join(", "), does.join(" and ")),
        _ => format!("{who} gains {}{until}", has.join(", ")),
    }
}

/// "Elves", "Treasures", "artifacts or creatures".
pub fn plural(noun: &str) -> String {
    // "creatures with power 2 or less", "creatures or Vehicles you control".
    const TAILS: [&str; 8] = [" with ", " named ", " that ", " attached ", " in ", " you control", " an opponent controls", " that player controls"];
    let tail = TAILS.iter().filter_map(|t| noun.find(t)).min().unwrap_or(noun.len());
    if let Some((a, b)) = noun[..tail].split_once(" or ") {
        return format!("{} or {}{}", plural(a), plural(b), &noun[tail..]);
    }
    if tail < noun.len() {
        return plural(&noun[..tail]) + &noun[tail..];
    }
    let same = ["Merfolk", "Kithkin", "Eldrazi", "Samurai", "Equipment"];
    let ends = |e: &str| noun.ends_with(e);
    match noun {
        _ if same.iter().any(|s| ends(s)) => noun.into(),
        _ if ends("lf") || ends("Dwarf") => format!("{}ves", &noun[..noun.len() - 1]),
        _ if ends("y") && !ends("ey") && !ends("ay") => format!("{}ies", &noun[..noun.len() - 1]),
        _ if ends("s") || ends("x") || ends("sh") || ends("ch") => format!("{noun}es"),
        _ => format!("{noun}s"),
    }
}

/// "an artifact", "another creature".
pub fn with_article(noun: &str) -> String {
    if noun.starts_with("other ") {
        return format!("an{noun}");
    }
    let vowel = noun.starts_with(['a', 'e', 'i', 'o', 'A', 'E', 'I', 'O']) || noun.starts_with("un");
    format!("{} {noun}", if vowel { "an" } else { "a" })
}

/// A filter over cards in a graveyard: "creature card in your graveyard".
fn card_noun(req: &SelectionRequirement) -> Option<String> {
    use SelectionRequirement as R;
    if !req.mentions_offboard_zone() {
        return None;
    }
    let said = match req {
        R::InYourGraveyard => " in your graveyard".to_string(),
        R::InGraveyard => " in a graveyard".into(),
        R::InOpponentGraveyard => " in an opponent's graveyard".into(),
        // A filter of qualities alone still needs a noun.
        req => req.target_noun().or_else(|| R::Permanent.and(req.clone()).target_noun())?,
    };
    let at = [" with ", " named ", " in ", " that "].iter().filter_map(|tail| said.find(tail)).min().unwrap_or(said.len());
    let kind = said[..at].replace(" permanent", "").replace("permanent", "").replace(" spell", "");
    let kind = kind.trim();
    let card = if kind.ends_with("card") { "" } else { " card" };
    Some(format!("{kind}{card}{}", &said[at..]).trim_start().to_string())
}

/// A player as the subject of what is done; `None` is you, spoken to.
fn player_words(who: &PlayerRef) -> Option<&'static str> {
    match who {
        PlayerRef::EachOpponent => Some("each opponent"),
        PlayerRef::EachOtherPlayer => Some("each other player"),
        PlayerRef::EachPlayer => Some("each player"),
        PlayerRef::Target(_) => Some("target player"),
        PlayerRef::ControllerOf(_) => Some("its controller"),
        PlayerRef::OwnerOf(_) | PlayerRef::OwnerOfMoved => Some("its owner"),
        PlayerRef::Triggerer | PlayerRef::ActivePlayer => Some("that player"),
        PlayerRef::DefendingPlayer => Some("defending player"),
        _ => None,
    }
}

/// "draw 2 cards", "each opponent loses 1 life".
pub(super) fn does(who: Option<String>, verb: &str, what: &str) -> String {
    match who {
        None => format!("{verb} {what}"),
        Some(who) if verb == "lose" => format!("{who} loses {what}"),
        Some(who) => format!("{who} {verb}s {what}"),
    }
}

/// Whose number it is: "this creature's", "the target's".
fn possessive(of: &Selector) -> Option<&'static str> {
    Some(match of {
        Selector::This => "this creature's",
        Selector::Target(_) | Selector::TargetFiltered { .. } => "the target's",
        Selector::TriggerSource => "that creature's",
        Selector::AttachedTo(_) => "its bearer's",
        _ => return None,
    })
}

/// What a computed number is: "this creature's power", "the number of Elves you control".
fn equal_to(value: &Value) -> Option<String> {
    let count = |f: &SelectionRequirement| f.target_noun().map(|noun| format!("the number of {}", plural(&noun)));
    Some(match value {
        Value::PowerOf(of) => format!("{} power", possessive(of)?),
        Value::ToughnessOf(of) => format!("{} toughness", possessive(of)?),
        Value::ManaValueOf(of) => format!("{} mana value", possessive(of)?.replace("this creature's", "its").replace("that creature's", "its")),
        Value::HandSizeOf(PlayerRef::You) => "the number of cards in your hand".into(),
        Value::HandSizeOf(PlayerRef::Target(_)) => "the number of cards in their hand".into(),
        Value::GraveyardSizeOf(PlayerRef::You) => "the number of cards in your graveyard".into(),
        Value::LifeOf(PlayerRef::You) => "your life total".into(),
        Value::LifeOf(PlayerRef::Target(_)) => "their life total".into(),
        Value::CountOf(of) => match &**of {
            Selector::EachPermanent(f) => count(f)?,
            Selector::ControlledBy { who: PlayerRef::You, filter } => count(filter)?.replace(" you control", "") + " you control",
            Selector::CardsInZone { who: PlayerRef::You, zone: crate::card::Zone::Graveyard, filter } => {
                let noun = card_kind(filter);
                format!("the number of {} in your graveyard", format!("{noun} cards").trim())
            }
            _ => return None,
        },
        Value::PermanentCountControlledByMatching(PlayerRef::You, f) => count(f)?.replace(" you control", "") + " you control",
        Value::CreatureCountControlledBy(PlayerRef::You) => "the number of creatures you control".into(),
        Value::CountersOn { what, kind } if **what == Selector::This => {
            format!("the number of {} counters on this", kind.label().to_lowercase())
        }
        Value::SacrificedPower => "the sacrificed creature's power".into(),
        Value::SacrificedToughness => "the sacrificed creature's toughness".into(),
        Value::SacrificedManaValue => "the sacrificed permanent's mana value".into(),
        Value::CountersRemovedAsCost => "the number of counters removed".into(),
        Value::GreatestPowerControlled { who: PlayerRef::You } => "the greatest power among creatures you control".into(),
        Value::OpponentCount => "the number of your opponents".into(),
        Value::LifeGainedThisTurn(PlayerRef::You) => "the life you gained this turn".into(),
        Value::LifeLostThisTurn(PlayerRef::Target(_) | PlayerRef::Triggerer) => "the life they lost this turn".into(),
        Value::CreaturesDiedThisTurnTotal => "the number of creatures that died this turn".into(),
        Value::DevotionTo(colors) => {
            let words: Vec<String> = colors.iter().map(|c| format!("{c:?}").to_lowercase()).collect();
            format!("your devotion to {}", words.join(" and "))
        }
        _ => return None,
    })
}

/// A number said outright: "3", "X", "twice X".
pub(super) fn outright(value: &Value) -> Option<String> {
    Some(match value {
        Value::Const(n) => n.to_string(),
        Value::XFromCost => "X".into(),
        Value::LastDieRoll => "the result".into(),
        Value::Times(a, b) if **a == Value::Const(2) => format!("twice {}", outright(b)?),
        Value::Sum(parts) if parts.len() == 2 => format!("{} plus {}", outright(&parts[0])?, outright(&parts[1])?),
        _ => return None,
    })
}

/// "3 life", "that much damage", "life equal to this creature's power", "life".
pub fn much(value: &Value, noun: &str) -> String {
    match value {
        Value::TriggerEventAmount => format!("that much {noun}"),
        v => outright(v).map(|n| format!("{n} {noun}")).unwrap_or_else(|| match equal_to(v) {
            Some(what) => format!("{noun} equal to {what}"),
            None => noun.to_string(),
        }),
    }
}

/// "a card", "2 cards", "X cards", "cards equal to the number of Elves you control".
pub(super) fn many(value: &Value, one: &str, all: &str) -> String {
    match value {
        Value::Const(1) => one.into(),
        Value::TriggerEventAmount => format!("that many {all}"),
        v => much(v, all),
    }
}

/// Where a found card goes.
pub(super) fn put_where(to: &ZoneDest) -> &'static str {
    match to {
        ZoneDest::Battlefield { tapped: true, .. } => " and put it onto the battlefield tapped",
        ZoneDest::Battlefield { .. } => " and put it onto the battlefield",
        ZoneDest::Hand(_) => " and put it into your hand",
        ZoneDest::Graveyard => " and put it into your graveyard",
        _ => "",
    }
}

/// "you may pay {2}; if you do, draw a card".
pub(super) fn if_you(what: &str, then: &Effect) -> String {
    let said = then.effect_short_text();
    if said.is_empty() { format!("you may {what}") } else { format!("you may {what}; if you do, {said}") }
}

/// "a creature", "2 other artifacts", of what is paid.
fn counted(filter: &SelectionRequirement, count: &Value) -> String {
    let noun = filter.target_noun().unwrap_or_else(|| "permanent".into()).replace(" you control", "");
    many(count, &with_article(&noun), &plural(&noun))
}

/// What a "sacrifice this unless you …" asks for.
pub(super) fn toll(cost: &crate::card::WardCost) -> String {
    use crate::card::WardCost as W;
    match cost {
        W::Mana(cost) => format!("pay {}", cost.summary()),
        W::Life(n) => format!("pay {n} life"),
        W::Discard(1) => "discard a card".into(),
        W::Discard(n) => format!("discard {n} cards"),
        W::DiscardRandom(1) => "discard a card at random".into(),
        W::DiscardRandom(n) => format!("discard {n} cards at random"),
        W::DiscardMatching(filter, 1) => {
            format!("discard {}", a_card(&card_kind(filter)))
        }
        W::DiscardHand => "discard your hand".into(),
        _ => "pay its price".into(),
    }
}

/// "at the next end step, sacrifice this", or just the time for a body with no words.
pub(super) fn at_later(when: &str, body: &Effect) -> String {
    let said = body.effect_short_text();
    if said.is_empty() { when.to_string() } else { format!("{when}, {said}") }
}

/// What a selector that targets nothing names: "each creature", "this", "each opponent".
pub(super) fn selector_words(what: &Selector) -> Option<String> {
    Some(match what {
        Selector::EachPermanent(req) => format!(
            "each {}",
            req.target_noun()
                .or_else(|| SelectionRequirement::Permanent.and(req.clone()).target_noun())
                .unwrap_or_else(|| "matching permanent".into())
        ),
        Selector::ControlledBy { who, filter } => {
            let whose = match who {
                PlayerRef::You => "you control",
                PlayerRef::EachOpponent => "your opponents control",
                PlayerRef::EachOtherPlayer => "other players control",
                PlayerRef::Target(_) => "target player controls",
                _ => return None,
            };
            format!("each {} {whose}", filter.target_noun().unwrap_or_else(|| "permanent".into()).replace(" you control", ""))
        }
        Selector::This => "this".into(),
        Selector::SeparatedPile { chosen: false } => "the rest".into(),
        Selector::SeparatedPile { chosen: true } => "those chosen".into(),
        Selector::TriggerSource => "it".into(),
        Selector::AttachedTo(of) if **of == Selector::This => "what this is attached to".into(),
        Selector::You | Selector::Player(PlayerRef::You) => "you".into(),
        Selector::CreaturesInChosenSector => "each creature in that sector".into(),
        Selector::Player(who) => player_words(who)?.into(),
        _ => return None,
    })
}

/// "`who`: `body`", or nothing for a body with no words.
fn said_of(who: &str, body: &Effect) -> String {
    let said = body.effect_short_text();
    if said.is_empty() { said } else { format!("{who}: {said}") }
}

impl ManaPayload {
    /// "add {G}{G}", "add one mana of any color".
    pub fn words(&self) -> String {
        let pips = |c: &crate::mana::Color| format!("{{{c}}}");
        // A constant is its pips; a computed amount can't be.
        let amount = |sym: String, v: &Value| match v {
            Value::Const(n) => sym.repeat((*n).clamp(1, 8) as usize),
            Value::XFromCost => format!("X {sym}"),
            v => equal_to(v).map_or_else(|| sym.clone(), |x| format!("an amount of {sym} equal to {x}")),
        };
        let mana = |v: &Value, one: &str, all: &str| match v {
            Value::Const(1) => format!("one mana of {one}"),
            v => format!("{} {all}", much(v, "mana")),
        };
        let what = match self {
            ManaPayload::Colors(colors) => colors.iter().map(pips).collect(),
            ManaPayload::Colorless(n) => amount("{C}".into(), n),
            ManaPayload::OfColor(c, n) => amount(pips(c), n),
            ManaPayload::OfColors(colors, n) => {
                let colors: Vec<String> = colors.iter().map(pips).collect();
                match n {
                    Value::Const(1) => colors.join(" or "),
                    n => format!("{} in any combination of {}", much(n, "mana"), colors.join(" and/or ")),
                }
            }
            ManaPayload::AnyOneColor(n) => mana(n, "any color", "of any one color"),
            ManaPayload::AnyColors(n) => mana(n, "any color", "in any combination of colors"),
            ManaPayload::DifferentColors(n) => mana(n, "any color", "of different colors"),
            ManaPayload::AnyColorInCommanderIdentity => "one mana of any color in your commander's color identity".into(),
            ManaPayload::AnyColorOpponentCouldProduce => "one mana of any color a land an opponent controls could produce".into(),
            ManaPayload::AnyColorYouCouldProduce | ManaPayload::AnyTypeALandYouControlCouldProduce(_) => {
                "one mana of any type a land you control could produce".into()
            }
            ManaPayload::AnyColorABasicLandYouControlCouldProduce => {
                "one mana of any color a basic land you control could produce".into()
            }
            ManaPayload::AnyColorAGateYouControlCouldProduce | ManaPayload::AnyTypeAGateYouControlCouldProduce => {
                "one mana of any type a Gate you control could produce".into()
            }
            ManaPayload::Restricted(inner, only) => {
                return match only.words() {
                    "" => format!("{} (restricted)", inner.words()),
                    only => format!("{} (only for {only})", inner.words()),
                };
            }
            ManaPayload::RestrictedToChosenType(inner)
            | ManaPayload::RestrictedToChosenTypePlain(inner)
            | ManaPayload::RestrictedToChosenTypeOrAbility(inner)
            | ManaPayload::RestrictedToChosenTypeSpellOrAbility(inner)
            | ManaPayload::RestrictedToChosenTypeOrLegendary(inner) => {
                return format!("{} (only for the chosen type)", inner.words());
            }
            ManaPayload::RestrictedToChosenColorMono(inner) => return format!("{} (restricted)", inner.words()),
            ManaPayload::ChosenColorOfSource => "one mana of the chosen color".into(),
            ManaPayload::ImprintedCardColor | ManaPayload::AnyColorAmongExiledWithSource => "one mana of an exiled card's color".into(),
            ManaPayload::EachOfDifferentColors { each, colors } => format!("{each} mana of each of {colors} different colors"),
            ManaPayload::AnyColorAmongLegendaries => "one mana of a color among your legendary permanents".into(),
            ManaPayload::AnyColorAmongYourPermanents => "one mana of a color among your permanents".into(),
            ManaPayload::AnyColorAmongPermanents => "one mana of a color among permanents".into(),
            ManaPayload::AnyColorAmongCardsInYourGraveyard | ManaPayload::AnyColorAmongLegendaryCreatureCardsInYourGraveyard => {
                "one mana of a color among cards in your graveyard".into()
            }
            ManaPayload::AnyColorOfSource => "one mana of any of this card's colors".into(),
            ManaPayload::OneOfEachColorAmongYourPermanents | ManaPayload::OneOfEachColorAmongYourMonocoloredPermanents => {
                "one mana of each color among your permanents".into()
            }
            ManaPayload::OneOfEachColorAmongExiledWithSource => "one mana of each color among the exiled cards".into(),
            ManaPayload::AnyTypeTriggerSourceProduces | ManaPayload::AnyTypeUntappedLandCouldProduce => {
                "one mana of any type that land could produce".into()
            }
            ManaPayload::AnyTypeSacrificedLandProduces => "one mana of any type the sacrificed land could produce".into(),
            ManaPayload::DevotionOfChosenColor => "mana equal to your devotion to a color".into(),
            _ => "mana".into(),
        };
        format!("add {what}")
    }
}

impl Effect {
    /// The slot-0 target phrase for label text — "target creature",
    /// "any target", a plain "target" when the filter has no clean noun
    /// (complex `Or`/`Not`/stat gates), or "it" when nothing here is targeted.
    /// Lets `effect_short_text` surface a target's restriction so a modal like
    /// Abrade reads "destroy target artifact" rather than "destroy target".
    pub fn target_phrase(&self) -> String {
        let named = |req: &SelectionRequirement| {
            if *req == SelectionRequirement::Any || *req == SelectionRequirement::any_target() {
                return "any target".to_string();
            }
            match card_noun(req).or_else(|| req.target_noun()) {
                Some(noun) => match noun.strip_prefix("other ") {
                    Some(noun) => format!("another target {noun}"),
                    None => format!("target {noun}"),
                },
                None => "target".to_string(),
            }
        };
        match self.target_filter_for_slot(0) {
            Some(req) => named(req),
            // A later clause: a target of its own, or what an earlier one named.
            None => self
                .untargeted_phrase()
                .or_else(|| (1..4).find_map(|slot| self.target_filter_for_slot(slot)).map(named))
                .unwrap_or_else(|| "it".to_string()),
        }
    }

    /// Who does it, `None` for you: "target player", "each opponent".
    pub(super) fn subject(&self, who: &Selector) -> Option<String> {
        match who {
            Selector::TargetFiltered { .. } | Selector::Target(_) => Some(match self.target_phrase() {
                t if t == "target" || t == "it" => "target player".into(),
                t => t,
            }),
            Selector::Player(PlayerRef::Target(_)) => Some(match self.target_phrase() {
                t if t.starts_with("target opponent") => t,
                _ => "target player".into(),
            }),
            Selector::Player(who) => player_words(who).map(String::from),
            _ => None,
        }
    }

    /// What an effect that targets nothing acts on: "each creature", "this", "each opponent".
    fn untargeted_phrase(&self) -> Option<String> {
        let what = match self {
            Effect::Destroy { what, .. }
            | Effect::DestroyNoRegen { what, .. }
            | Effect::Exile { what, .. }
            | Effect::Tap { what, .. }
            | Effect::Untap { what, .. }
            | Effect::Move { what, .. }
            | Effect::AddCounter { what, .. }
            | Effect::RemoveCounter { what, .. }
            | Effect::AddKeywordCounter { what, .. }
            | Effect::PumpPT { what, .. }
            | Effect::GrantKeyword { what, .. }
            | Effect::GrantKeywords { what, .. }
            | Effect::LoseAllAbilities { what, .. }
            | Effect::SetBasePT { what, .. }
            | Effect::Regenerate { what }
            | Effect::Transform { what }
            | Effect::GainControl { what, .. }
            | Effect::SkipNextUntap { what }
            | Effect::CantBeRegeneratedThisTurn { what }
            | Effect::AttackDespiteDefenderThisTurn { what }
            | Effect::GainActivatedAbility { what, .. }
            | Effect::SetBasePower { what, .. }
            | Effect::SetBaseToughness { what, .. }
            | Effect::SacrificeAtNextEndStep { what }
            | Effect::SacrificeAtEndOfCombat { what }
            | Effect::ExileAndReturnToOwner { what }
            | Effect::DoubleCountersOnEach { what, .. }
            | Effect::DoubleAllCountersOn { what }
            | Effect::TurnFaceDown { what }
            | Effect::TurnFaceUpFree { what, .. }
            | Effect::SwitchPT { what, .. }
            | Effect::BecomeCreature { what, .. }
            | Effect::AnimateAsCreature { what, .. }
            | Effect::CopySpell { what, .. }
            | Effect::CopyAbility { what, .. }
            | Effect::GrantMayPlay { what, .. }
            | Effect::GrantFlashbackThisTurn { what }
            | Effect::Connive { what, .. }
            | Effect::Explore { who: what }
            | Effect::PreventNextDamage { target: what, .. }
            | Effect::DealDamageEqualToPower { target: what, .. }
            | Effect::DealDamage { to: what, .. } => what,
            _ => return None,
        };
        selector_words(what)
    }

    /// [`target_phrase`](Self::target_phrase) for the counter family, whose
    /// slot is always a spell even when its filter names no noun ("target"
    /// alone reads as a missing word in "counter target unless …").
    fn spell_target_phrase(&self) -> String {
        let phrase = self.target_phrase();
        if phrase == "target" || phrase == "it" { "target spell".to_string() } else { phrase }
    }

    /// Human-readable text for one slot, for a multi-target spell's per-slot
    /// prompt. [`effect_short_text`](Self::effect_short_text) describes the
    /// whole effect and reports a `Seq`'s first informative child, so both
    /// halves of Together as One read as the draw; this describes the child
    /// that declares `slot`. `None` when no child does or it has no useful
    /// phrasing; callers fall back to a generic prompt.
    pub fn target_slot_text(&self, slot: u8, mode: Option<usize>) -> Option<String> {
        // A child that declares the slot is a better answer than `self`, so
        // recurse first and only describe `self` as the leaf case.
        let children: &[Effect] = match self {
            Effect::Seq(v) => v,
            Effect::SlotGroups(v) => {
                return Self::slot_group_owner(v, slot).and_then(|(m, rel)| m.target_slot_text(rel, None));
            }
            Effect::ChooseMode(modes) => match mode.and_then(|m| modes.get(m)) {
                Some(m) => return m.target_slot_text(slot, mode),
                // No mode chosen yet: any mode declaring the slot will do.
                None => modes,
            },
            Effect::If { then, else_, .. } => {
                return then
                    .target_slot_text(slot, mode)
                    .or_else(|| else_.target_slot_text(slot, mode));
            }
            Effect::MayDo { body, .. }
            | Effect::MayDoBy { body, .. }
            | Effect::OptionalTargets { body, .. }
            | Effect::CollectEvidence { then: body, .. }
            | Effect::CollectEvidenceX { then: body } => return body.target_slot_text(slot, mode),
            Effect::TargetPlayerThen { then, .. } if slot > 0 => return then.target_slot_text(slot, mode),
            _ => &[],
        };
        for child in children {
            if let Some(text) = child.target_slot_text(slot, mode) {
                return Some(text);
            }
        }
        if children.is_empty()
            && self.target_filter_for_slot_in_mode(slot, mode).is_some()
        {
            let text = self.effect_short_text();
            if !text.is_empty() {
                return Some(text);
            }
        }
        None
    }

    /// [`effect_short_text`](Self::effect_short_text), or for a shape it has no words for the choice itself ("choose target
    /// creature"): what a person is asked is never a blank line.
    pub fn prompt_text(&self) -> String {
        let said = self.effect_short_text();
        if said.trim().is_empty() { format!("choose {}", self.target_phrase()) } else { said }
    }

    /// Short human-readable summary of this effect's target shape, used
    /// in trigger prompts ("<source name> — exile target card from a
    /// graveyard"). Covers the common cases (Move-to-zone, Destroy,
    /// Exile, AddCounter, DealDamage, PumpPT); returns an empty string
    /// for effect shapes that aren't worth phrasing. Walks into Seq /
    /// If / MayDo / ForEach to find the first informative inner effect.
    pub fn effect_short_text(&self) -> String {
        match self {
            Effect::Move { to, .. } => {
                // The slot is the player whose card it is (Cellar Door).
                let t = match self.target_phrase() {
                    t if matches!(t.as_str(), "target player" | "target opponent") => format!("a card of {t}'s"),
                    t => t,
                };
                match to {
                    ZoneDest::Exile => format!("exile {t}"),
                    ZoneDest::ExilePlotted => format!("exile {t}; it becomes plotted"),
                    ZoneDest::ExileWithSourceStamp => format!("exile {t}"),
                    ZoneDest::Hand(_) => format!("return {t} to its owner's hand"),
                    ZoneDest::Graveyard => format!("put {t} into its owner's graveyard"),
                    ZoneDest::Battlefield { .. } => format!("put {t} onto the battlefield"),
                    ZoneDest::BattlefieldAttached { .. } => format!("put {t} onto the battlefield attached"),
                    ZoneDest::Library { .. } => format!("put {t} into its owner's library"),
                    ZoneDest::Ante => format!("ante {t}"),
                    ZoneDest::Command => format!("put {t} into the command zone"),
                    ZoneDest::IfCard { .. } => format!("move {t}"),
                }
            }
            Effect::Destroy { .. } | Effect::DestroyAndRemember { .. } => {
                format!("destroy {}", self.target_phrase())
            }
            // The counter family had no arm at all, so every "counter target
            // spell" mode of a charm rendered blank — and the client's mode
            // picker showed the index ("Mode 1") instead of the text.
            Effect::CounterUnlessPaid { mana_cost, .. } => format!(
                "counter {} unless its controller pays {}",
                self.spell_target_phrase(),
                mana_cost.summary(),
            ),
            Effect::CounterUnless { .. } => {
                format!("counter {} unless its cost is paid", self.spell_target_phrase())
            }
            Effect::CounterAbility { .. } => {
                "counter target activated or triggered ability".to_string()
            }
            Effect::CounterSpellOrAbility { .. } => {
                format!("counter {} or ability", self.spell_target_phrase())
            }
            Effect::DestroyLandOfEachBasicType => {
                "choose a land of each basic land type, then destroy those lands".into()
            }
            Effect::ExilePlayerGraveyard { who, .. } => match who {
                crate::effect::PlayerRef::EachOpponent => "exile each opponent's graveyard".into(),
                crate::effect::PlayerRef::You => "exile your graveyard".into(),
                _ => "exile target player's graveyard".into(),
            },
            Effect::Spree { .. } => "spree (choose one or more additional costs)".into(),
            Effect::Tiered { .. } => "tiered (choose one additional cost)".into(),
            Effect::ChooseModesCast { min, max, .. } => {
                format!("choose {min}-{max} modes")
            }
            Effect::ChooseModesByPoints { budget, .. } => {
                format!("choose up to {budget} points of modes")
            }
            Effect::DestroyNoRegen { .. } => {
                format!("destroy {} (can't be regenerated)", self.target_phrase())
            }
            Effect::Exile { .. } => format!("exile {}", self.target_phrase()),
            Effect::ExileUntilSourceLeaves { .. } => {
                format!(
                    "exile {} until this leaves the battlefield",
                    self.target_phrase()
                )
            }
            Effect::ExileUntilAnchorLeaves { .. } => {
                format!("exile {} until another target leaves the battlefield", self.target_phrase())
            }
            Effect::ExileUntilOpponentMonarch { .. } => {
                format!(
                    "exile {} until an opponent becomes the monarch",
                    self.target_phrase()
                )
            }
            Effect::DealDamage { amount, .. } => format!("deal {} to {}", much(amount, "damage"), self.target_phrase()),
            Effect::DealDamageExcessToController { amount, .. } => {
                let t = self.target_phrase();
                match amount {
                    Value::Const(n) => {
                        format!("deal {n} damage to {t}; excess is dealt to its controller")
                    }
                    _ => format!("deal damage to {t}; excess is dealt to its controller"),
                }
            }
            Effect::PreventNextDamageDivided { total, .. }
            | Effect::DealDamageDivided { total, .. } => match total {
                Value::Const(n) => format!("deal {n} damage divided among targets"),
                _ => "deal damage divided among targets".into(),
            },
            Effect::DealDamageDividedEvenly { total, .. } => match total {
                Value::Const(n) => format!("deal {n} damage divided evenly among targets"),
                _ => "deal damage divided evenly among targets".into(),
            },
            Effect::DistributeCounters { total, counter, .. } => match total {
                Value::Const(n) => format!("distribute {} among targets", counter.counted(*n as u32)),
                _ => "distribute counters among targets".into(),
            },
            Effect::ApplyToTargets { effect, max_targets, min_targets, filter } => {
                let what = filter.target_noun().map_or_else(|| "target".into(), |noun| format!("target {noun}"));
                // The body names the wrapper's target only as "it".
                let mut done = effect.effect_short_text();
                if effect.target_filter_for_slot(0).is_none() {
                    done = match done.strip_prefix("it ") {
                        Some(rest) => format!("{what} {rest}"),
                        None => format!("{done} ").replacen(" it ", &format!(" {what} "), 1).trim_end().to_string(),
                    };
                }
                let many = match (min_targets, max_targets) {
                    (1, 1) => String::new(),
                    (lo, hi) if lo == hi => format!(" ({hi} targets)"),
                    (0, 1) => " (up to one)".into(),
                    (_, hi) if *hi >= 20 => " (any number)".into(),
                    (_, hi) => format!(" (up to {hi})"),
                };
                if done.is_empty() { format!("choose {what}{many}") } else { format!("{done}{many}") }
            }
            Effect::AddCounter { kind, amount, .. } => {
                let kind = match amount {
                    Value::Const(n) => kind.counted((*n).max(0) as u32),
                    v => many(v, "", &format!("{} counters", kind.label().to_lowercase())),
                };
                format!("put {kind} on {}", self.target_phrase())
            }
            Effect::PumpPT { power, toughness, duration, .. } => {
                let signed = |v: &Value| match v {
                    Value::Const(n) => Some(format!("{n:+}")),
                    Value::XFromCost => Some("+X".into()),
                    Value::Negate(x) if **x == Value::XFromCost => Some("-X".into()),
                    _ => None,
                };
                let (t, end) = (self.target_phrase(), duration.words());
                match (signed(power), signed(toughness)) {
                    (Some(p), Some(tn)) => format!("{t} gets {p}/{tn}{end}"),
                    _ => match equal_to(if matches!(power, Value::Const(_)) { toughness } else { power }) {
                        Some(x) => {
                            let of = |v: &Value| if matches!(v, Value::Const(_)) { signed(v).unwrap_or_default() } else { "+X".into() };
                            format!("{t} gets {}/{}{end}, where X is {x}", of(power), of(toughness))
                        }
                        None => format!("pump {t}{end}"),
                    },
                }
            }
            Effect::Tap { .. }
            | Effect::TapAndUntapLock { .. }
            | Effect::TapAndLockWhileSourcePresent { .. }
            | Effect::TapBlockedByAndSkipUntap { .. } => format!("tap {}", self.target_phrase()),
            Effect::PhaseOut { .. } => format!("phase out {}", self.target_phrase()),
            Effect::PhaseOutUntilYourNextTurnEnds { .. } => format!("phase out {} until the end of your next turn", self.target_phrase()),
            Effect::UntargetableByYourOpponentsThisTurn { .. } => format!("{} can't be the target of spells or abilities your opponents control this turn", self.target_phrase()),
            Effect::RemoveFromCombat { .. } => {
                format!("remove {} from combat", self.target_phrase())
            }
            Effect::Untap { .. } => format!("untap {}", self.target_phrase()),
            Effect::CounterSpell { .. }
            | Effect::CounterSpellDrawIfUnderpaid { .. }
            | Effect::CounterSpellToZone { .. }
            | Effect::CounterSpellExileNameLock { .. } => "counter target spell".into(),
            Effect::MoveSpellToZone { .. } => "move target spell".into(),
            Effect::Fight { .. } => "fight".into(),
            Effect::DealDamageEqualToPower { source, .. } => {
                let whose = if *source == Selector::This { "its" } else { "that creature's" };
                format!("deal damage equal to {whose} power to {}", self.target_phrase())
            }
            Effect::DealDamageFrom { .. } | Effect::EachDealsDamage { .. } | Effect::DealDamageToEachOther { .. } => {
                "deal damage".into()
            }
            Effect::DealDamageEqualToPowerToEach { .. }
            | Effect::EachDealsDamageEqualToPower { .. } => {
                "deal damage equal to power to each".into()
            }
            Effect::ExchangeControl { .. }
            | Effect::ExchangeControlChoosing { .. }
            | Effect::ExchangeGreatest { .. }
            | Effect::ExchangeCreaturesBetween { .. } => {
                "exchange control".into()
            }
            Effect::CreateToken {
                count, definition, ..
            } => {
                let n = match count {
                    Value::Const(n) => *n,
                    _ => 1,
                };
                let count_word = if n <= 1 {
                    "a".to_string()
                } else {
                    ["two", "three", "four", "five", "six"].get(n as usize - 2).map_or_else(|| n.to_string(), |w| (*w).to_string())
                };
                let pt = if definition
                    .card_types
                    .contains(&crate::card::CardType::Creature)
                {
                    format!(" {}/{}", definition.power, definition.toughness)
                } else {
                    String::new()
                };
                let kw = if definition.keywords.is_empty() {
                    String::new()
                } else {
                    let words: Vec<String> = definition
                        .keywords
                        .iter()
                        .map(crate::card::Keyword::words)
                        .collect();
                    format!(" with {}", words.join(", "))
                };
                let pluralised = if n > 1 && !definition.name.ends_with('s') {
                    format!("{} tokens", definition.name)
                } else {
                    definition.name.clone()
                };
                format!("create {count_word}{pt} {pluralised}{kw}")
            }
            Effect::GrantKeyword { keyword, duration, .. } => {
                gains(&self.target_phrase(), std::slice::from_ref(keyword), duration.words())
            }
            Effect::GrantKeywordThroughControllersNextCombat { keyword, .. } => {
                format!("grant {}", keyword.words())
            }
            Effect::GrantKeywords { keywords, duration, .. } => gains(&self.target_phrase(), keywords, duration.words()),
            Effect::Draw { who, amount } => does(self.subject(who), "draw", &many(amount, "a card", "cards")),
            Effect::GainLife { who, amount } => does(self.subject(who), "gain", &much(amount, "life")),
            Effect::LoseLife { who, amount } => does(self.subject(who), "lose", &much(amount, "life")),
            Effect::DrainLifeLost { from, amount, .. } => format!("{}, then you gain the life lost", does(self.subject(from), "lose", &much(amount, "life"))),
            Effect::Drain { from, amount, .. } => {
                let life = much(amount, "life");
                let back = if matches!(amount, Value::Const(_) | Value::XFromCost) { life.as_str() } else { "that much life" };
                format!("{}, then you gain {back}", does(self.subject(from), "lose", &life))
            }
            Effect::DoubleLife { .. } => "double target player's life total".into(),
            Effect::ShuffleSelfIntoLibrary => "shuffle this card into its owner's library".into(),
            Effect::ShuffleSelfRevealUntilSameNameToBattlefield => {
                "shuffle this into its owner's library, then reveal until a card with its name and put it onto the battlefield".into()
            }
            Effect::Scry { amount, .. } => match amount {
                Value::Const(n) => format!("scry {n}"),
                _ => "scry".into(),
            },
            Effect::Surveil { amount, .. } => match amount {
                Value::Const(n) => format!("surveil {n}"),
                _ => "surveil".into(),
            },
            Effect::Mill { who, amount } => does(self.subject(who), "mill", &many(amount, "a card", "cards")),
            Effect::MillUntilLands { .. } => "mill until lands".into(),
            Effect::MillUntilMatching { .. } => "mill until a match".into(),
            Effect::MillTwoRepeatSharing { .. } => "mill two, maybe repeat".into(),
            Effect::ExileTopOfLibrary { amount, .. } => match amount {
                Value::Const(n) => format!("exile top {n} of library"),
                _ => "exile top of library".into(),
            },
            Effect::ExileTopMintPerChosenColor { .. } => {
                "exile top of library; a token per chosen-color card".into()
            }
            Effect::DestroyTargets { .. } => "destroy the chosen targets".into(),
            Effect::Champion { .. } => "champion a permanent".into(),
            Effect::SoulbondPair => "pair two creatures".into(),
            Effect::ExileUpToNFromGraveyards { .. } => "exile cards from graveyards".into(),
            Effect::SpellTaxUntilYourNextTurn { amount, .. } => {
                format!("opponents' spells cost {{{amount}}} more until your next turn")
            }
            Effect::Discard { who, amount, random } => {
                let many = if matches!(amount, Value::Const(n) if *n >= 20) || matches!(amount, Value::HandSizeOf(_)) { "their hand".into() } else { many(amount, "a card", "cards") };
                let what = if self.subject(who).is_none() { many.replace("their", "your") } else { many };
                does(self.subject(who), "discard", &format!("{what}{}", if *random { " at random" } else { "" }))
            }
            Effect::Sacrifice { who, count, filter } => {
                let noun = filter.target_noun().unwrap_or_else(|| "permanent".into()).replace(" you control", "");
                does(self.subject(who), "sacrifice", &many(count, &with_article(&noun), &plural(&noun)))
            }
            Effect::SacrificeSource => "sacrifice this".into(),
            Effect::ExileSource => "exile this".into(),
            Effect::Explore { .. } => format!("{} explores", self.target_phrase()),
            Effect::ExploreAfterScry { .. } => "explore".into(),
            Effect::Investigate { .. } => "investigate".into(),
            Effect::Goad { .. } | Effect::GoadForTheGame { .. } | Effect::GoadWhile { .. } => {
                "goad target creature".into()
            }
            Effect::Ungoad { .. } => "end goad".into(),
            Effect::Suspect { .. } => "suspect target creature".into(),
            Effect::ReplaceCreatureTypeText { .. } => {
                "change all instances of one creature type to another".into()
            }
            Effect::Discover { n, .. } => outright(n).map_or_else(|| "discover".into(), |n| format!("discover {n}")),
            Effect::ExileTopUntilNonlandMayPlay { free, .. } => {
                if *free {
                    "exile from the top of your library until a nonland card; you may cast it"
                        .into()
                } else {
                    "exile from the top of your library until a nonland card; you may play it this turn".into()
                }
            }
            // Walk every child and concatenate the non-empty pieces. The
            // earlier "first non-empty wins" version produced a misleading
            // summary for cards like Artistic Process mode 2 — Seq([
            // CreateToken, GrantKeyword]) returned the GrantKeyword text
            // alone (CreateToken had no arm), dropping the headline create
            // action.
            Effect::NamePlayLockForAll => {
                "nobody can play cards with the named name until your next turn".into()
            }
            Effect::NameOpponentCastLock => {
                "opponents can't cast the named card until your next turn".into()
            }
            Effect::ResetCreature {
                power,
                toughness,
                creature_types,
                ..
            } => {
                let ty = creature_types
                    .first()
                    .map(|t| format!("{t:?}").to_lowercase())
                    .unwrap_or_else(|| "creature".into());
                match (power, toughness) {
                    (Value::Const(p), Value::Const(tn)) => {
                        format!("{} becomes a {p}/{tn} {ty}", self.target_phrase())
                    }
                    _ => format!("{} becomes a {ty}", self.target_phrase()),
                }
            }
            Effect::BecomeColor { colors, .. } => {
                let words: Vec<String> = colors
                    .iter()
                    .map(|c| format!("{c:?}").to_lowercase())
                    .collect();
                format!("{} becomes {}", self.target_phrase(), words.join(" and "))
            }
            Effect::BecomeCreatureType { creature_types, .. }
            | Effect::AddCreatureTypes { creature_types, .. } => {
                let words: Vec<String> = creature_types.iter().map(|t| format!("{t:?}")).collect();
                format!("{} becomes a {}", self.target_phrase(), words.join(" "))
            }
            Effect::GainAllCreatureTypes { .. } => format!("{} gains all creature types", self.target_phrase()),
            Effect::LoseCreatureType { creature_type, .. } => {
                format!("{} isn't a {creature_type:?}", self.target_phrase())
            }
            Effect::LoseAllAbilities { .. } => {
                format!("{} loses all abilities", self.target_phrase())
            }
            Effect::SetBasePT {
                power, toughness, ..
            }
            | Effect::SetBasePtLive {
                power, toughness, ..
            } => {
                let t = self.target_phrase();
                match (power, toughness) {
                    (Value::Const(p), Value::Const(tn)) => {
                        format!("{t} has base power and toughness {p}/{tn}")
                    }
                    _ => format!("{t} has a new base power and toughness"),
                }
            }
            Effect::SourceEntersTapped => "it enters tapped".into(),
            Effect::AddKeywordCounter { keyword, .. } => {
                format!("put a {} counter on {}", keyword.words(), self.target_phrase())
            }
            Effect::RemoveCounter { kind, amount: Value::Const(n), .. } => {
                format!("remove {} from {}", kind.counted((*n).max(1) as u32), self.target_phrase())
            }
            Effect::BecomeBasicLand { land_type, .. } => format!("{} becomes a {land_type:?}", self.target_phrase()),
            Effect::PreventNextDamage { amount: Value::Const(n), .. } => {
                format!("prevent the next {n} damage to {}", self.target_phrase())
            }
            Effect::DiscardChosen { filter, .. } => {
                let noun = filter.target_noun().unwrap_or_else(|| "card".into());
                format!("look at their hand and choose {} to be discarded", a_card(&noun.replace(" permanent", "")))
            }
            Effect::ExileReturnToOwnerNextEndStep { .. } => {
                format!("exile {}, and return it at the next end step", self.target_phrase())
            }
            Effect::PutFromHandOntoBattlefield { filter, .. } => {
                let noun = filter.target_noun().unwrap_or_else(|| "permanent".into());
                format!("put {} from your hand onto the battlefield", a_card(&noun))
            }
            Effect::Regenerate { .. } => format!("regenerate {}", self.target_phrase()),
            Effect::GainControl { duration, .. } => format!("gain control of {}{}", self.target_phrase(), duration.words()),
            Effect::TapOrUntap { .. } => format!("tap or untap {}", self.target_phrase()),
            Effect::Proliferate => "proliferate".into(),
            Effect::CreateTokenAttacking { definition, count, .. } => {
                let (one, all) = (with_article(&format!("{} token", definition.name)), format!("{} tokens", definition.name));
                format!("create {}, attacking", many(count, &one, &all))
            }
            Effect::CreateTokenAttachedTo { definition, .. } => {
                format!("create a {} token attached to {}", definition.name, self.target_phrase())
            }
            Effect::SearchUpToN { count, filter, to, .. } => {
                let kind = card_kind(filter);
                let cards = match count {
                    Value::Const(1) => a_card(&kind),
                    n => format!("up to {} {}", outright(n).unwrap_or_else(|| "X".into()), format!("{kind} cards").trim()),
                };
                format!("search your library for {cards}{}", put_where(to))
            }
            Effect::ExileTopAndGrantMayPlay { count: Value::Const(n), .. } => {
                format!("exile the top {} of your library; you may play {}", if *n == 1 { "card".into() } else { format!("{n} cards") }, if *n == 1 { "it" } else { "them" })
            }
            Effect::TargetPlayerThen { then, .. } => then.effect_short_text(),
            Effect::OptionalTargets { body, .. } => body.effect_short_text(),
            Effect::EachPlayerDoes { who, body } => said_of(player_words(who).unwrap_or("each player"), body),
            Effect::ForEachOpponent { body } => said_of("for each opponent", body),
            Effect::Seq(v) | Effect::SlotGroups(v) => {
                let parts: Vec<String> = v
                    .iter()
                    .map(|e| e.effect_short_text())
                    .filter(|s| !s.is_empty())
                    .collect();
                parts.join(", then ")
            }
            Effect::If { then, else_, .. } => {
                let t = then.effect_short_text();
                if !t.is_empty() {
                    t
                } else {
                    else_.effect_short_text()
                }
            }
            Effect::MayPay { mana_cost, body, .. } => if_you(&format!("pay {}", mana_cost.summary()), body),
            Effect::MayPayValue { body, .. } => if_you("pay", body),
            Effect::MayPayLife { amount, body, .. } => if_you(&format!("pay {}", much(amount, "life")), body),
            Effect::MaySacrifice { filter, count, then, .. } => if_you(&format!("sacrifice {}", counted(filter, count)), then),
            Effect::MaySacrificeSource { then, .. } => if_you("sacrifice this", then),
            Effect::MayTap { filter, count, then, .. } => if_you(&format!("tap {}", counted(filter, count)), then),
            Effect::MayDiscard { count, then, .. } => if_you(&format!("discard {}", many(count, "a card", "cards")), then),
            Effect::MayDiscardMatching { filter, then, .. } => {
                if_you(&format!("discard {}", a_card(&card_kind(filter))), then)
            }
            Effect::MayExileSelfThen { body } => if_you("exile this", body),
            Effect::PayEnergy { amount, then } => if_you(&format!("pay {}", "{E}".repeat(*amount as usize)), then),
            Effect::MayDo { body, description } | Effect::MayPayBy { body, description, .. } => match body.effect_short_text() {
                said if said.is_empty() => description.trim_end_matches(['?', '.']).into(),
                said => said,
            },
            Effect::MayDoBy { body, .. }
            | Effect::CapTargetsAtX { body }
            | Effect::TargetsExactlyX { body }
            | Effect::RepeatWhileMay { body, .. }
            | Effect::OneSearch { body, .. }
            | Effect::CapTargetsAt { body, .. }
            | Effect::DamageThisWayExiles { body }
            | Effect::ForEachOpponentTarget { body }
            | Effect::ForEachPlayerTarget { body }
            | Effect::BindTargetSlot { body, .. }
            | Effect::BindTargetObjects { body, .. }
            | Effect::BindScratch { body, .. }
            | Effect::PickLetterThen { then: body, .. }
            | Effect::MayPayX { body, .. } | Effect::MayPayXTimes { body, .. } | Effect::MayPayXPlus { body, .. } | Effect::MayPayXOfColor { body, .. } | Effect::MayPayXUpTo { body, .. }
            | Effect::PayAnyTime { unpaid: body, .. }
            | Effect::DelayUntilWithCapture { body, .. }
            | Effect::DelayUntil { body, .. }
            | Effect::Repeat { body, .. }
            | Effect::Reflexive { body }
            | Effect::ForEach { body, .. } => body.effect_short_text(),
            Effect::Process { then, .. } => then.effect_short_text(),
            // Library tutor / dig — surfaced so modal pickers (Glimpse the Core,
            // the Confluence cycle) render a real label instead of a blank row.
            Effect::Search { filter, to, .. } => {
                let kind = card_kind(filter);
                format!("search your library for {}{}", a_card(&kind), put_where(to))
            }
            Effect::SearchZones { zones, .. } => {
                let names: Vec<&str> = zones
                    .iter()
                    .map(|z| match z {
                        crate::card::Zone::Library => "library",
                        crate::card::Zone::Graveyard => "graveyard",
                        crate::card::Zone::Hand => "hand",
                        _ => "zone",
                    })
                    .collect();
                format!("search your {} for a card", names.join(" and/or "))
            }
            Effect::AddManaEqualToPermanentCost { .. } => {
                "add mana equal to the enchanted permanent's mana cost".into()
            }
            Effect::NameCardExileMatchingAllZones => {
                "name a card; exile every copy from that player's hand, graveyard, and library"
                    .into()
            }
            Effect::ChooseTypeRevealTopPartition { count } => match count {
                Value::Const(n) => format!(
                    "choose a card type, then reveal the top {n}; keep that type, bin the rest"
                ),
                _ => "choose a card type, then reveal cards; keep that type, bin the rest".into(),
            },
            Effect::FertileImagination { per } => match per {
                Value::Const(n) => format!(
                    "choose a card type; make {n} Saprolings per matching card in target hand"
                ),
                _ => "choose a card type; make Saprolings per matching card in target hand".into(),
            },
            Effect::GainTextBoxOf { .. } => "it has that card's text box in addition to its own".into(),
            Effect::MashTogether { .. } => "put two target creature cards from graveyards onto the battlefield as one creature".into(),
            Effect::GuildFeud => {
                "each side reveals three, deploys a creature; the two deployed creatures fight"
                    .into()
            }
            Effect::IgnorantBliss => {
                "exile your hand face down; return it and draw at the next end step".into()
            }
            Effect::Dovescape => {
                "counter that noncreature spell; its caster makes a Bird per mana value".into()
            }
            Effect::ReflectNextSpellDamage => {
                "the next instant or sorcery damage to you this turn hits its controller instead".into()
            }
            Effect::IsperiaReveal => {
                "name a card; if the defender reveals it, tutor a flying creature".into()
            }
            Effect::GraveBetrayalRegister => {
                "reanimate that creature under your control at the next end step".into()
            }
            Effect::GraveBetrayalReanimate => "reanimate the fallen creature".into(),
            Effect::KindleTheCarnage => {
                "discard at random → deal its mana value to each creature, repeatable".into()
            }
            Effect::Seek { count: Value::Const(1), .. } => "seek a card".into(),
            Effect::Seek { .. } => "seek cards".into(),
            Effect::Conjure(c) => {
                use crate::effect::Conjured as C;
                match &c.what {
                    C::Named(names) => format!("conjure {}", names.join(" and ")),
                    C::Draft(_) => "draft a card from a spellbook".into(),
                    C::ChosenFrom(_) | C::RandomFrom(_) => "conjure a card from a spellbook".into(),
                    C::RandomMatching(_) | C::RandomPerManaValueUpToX(_) => "conjure a random card".into(),
                    C::RandomFromMatching(..) => "conjure a random card from a spellbook".into(),
                    C::FromOutsideTheGame(_) => "conjure a card you own from outside the game".into(),
                    C::DuplicateOf(_) => format!("conjure a duplicate of {}", self.target_phrase()),
                }
            }
            Effect::Perpetually { change, .. } => change.short_text(),
            Effect::Specialize { into, quiet: false } => format!("specialize into {into}"),
            Effect::Specialize { .. } => "unspecialize".into(),
            Effect::Heist { .. } => "heist a library".into(),
            Effect::SeekAmongTop { depth, .. } => format!("seek among your top {depth} cards"),
            Effect::ExchangeBasePowerPerpetually { .. } => "perpetually exchange base power".into(),
            Effect::ForgePlaneswalker { .. } => "make it a planeswalker".into(),
            Effect::LoseNonManaAbilities { .. } => format!("{} loses its other abilities", self.target_phrase()),
            Effect::NextSpellCosts { .. } => "the next such spell costs less or more".into(),
            Effect::SeekPrevalentType => "seek a creature card of your most common type".into(),
            Effect::GetBoon { .. } | Effect::GetBoonNoting { .. } => "get a boon".into(),
            Effect::ChooseTwoColorsForSource => "choose two colors".into(),
            Effect::GainLifePerChosenColorOfCast => {
                "gain 1 life per chosen color the cast spell is".into()
            }
            Effect::AethermagesTouch { count } => match count {
                Value::Const(n) => format!(
                    "reveal the top {n}; put a creature onto the battlefield until your end step, bottom the rest"
                ),
                _ => "reveal cards; deploy a creature until your end step, bottom the rest".into(),
            },
            Effect::AddMana { pool, .. } => pool.words(),
            Effect::SacrificeSourceUnlessPay { cost } => format!("sacrifice this unless you pay {}", cost.summary()),
            Effect::SacrificeSourceUnlessCost { cost } => format!("sacrifice this unless you {}", toll(cost)),
            Effect::SacrificeSourceUnlessSacrifice { filter, count } => {
                format!("sacrifice this unless you sacrifice {}", counted(filter, &Value::Const(*count as i32)))
            }
            Effect::ReturnOneYouControl { filter, .. } => {
                let noun = filter.target_noun().unwrap_or_else(|| "permanent".into()).replace(" you control", "");
                format!("return {} you control to its owner's hand", with_article(&noun))
            }
            Effect::Myriad => "myriad".into(),
            Effect::ModularCounters { .. } => format!("put its +1/+1 counters on {}", self.target_phrase()),
            Effect::WithTriggerBatch { body, .. } | Effect::OverTriggerBatch { body, .. } => body.effect_short_text(),
            Effect::ManifestDread { .. } => "manifest dread".into(),
            Effect::DoubleTeam => "conjure a duplicate of this; both lose double team".into(),
            Effect::AddPoison { who, amount } => does(self.subject(who), "get", &many(amount, "a poison counter", "poison counters")),
            Effect::AddRadCounters { who, amount } => does(self.subject(who), "get", &many(amount, "a rad counter", "rad counters")),
            Effect::AddExperience(n) => format!("get {}", many(n, "an experience counter", "experience counters")),
            Effect::OpenAnAttraction => "open an Attraction".into(),
            Effect::Hideaway { count } => format!("hideaway {}", outright(count).unwrap_or_else(|| "X".into())),
            Effect::DiscardAnyNumber { who, .. } => does(self.subject(who), "discard", "any number of cards"),
            Effect::JoinCombatAttackingChosen { .. } => "it joins combat attacking".into(),
            Effect::RevealTopTakeMatchingToHand { count, filter, .. } => {
                let noun = card_kind(filter);
                format!("reveal the top {}; put the {} into your hand", many(count, "card", "cards"), format!("{noun} cards").trim())
            }
            Effect::MillThenToHand { amount, filter, .. } => {
                let noun = card_kind(filter);
                format!("mill {}, then put {} among them into your hand", many(amount, "a card", "cards"), a_card(&noun))
            }
            Effect::MoveAllCounters { .. } => "move all counters".into(),
            Effect::PlayersMayAccept { description, .. } => format!("each opponent is asked: {description}"),
            Effect::Punisher { options, .. } => {
                let said: Vec<String> = options.iter().map(Effect::effect_short_text).filter(|m| !m.is_empty()).collect();
                format!("their choice: {}", said.join(" or "))
            }
            Effect::ChooseUnchosenMode { modes } | Effect::ChooseUnchosenModeThisTurn { modes } | Effect::EscalatingThisTurn { modes } => {
                let said: Vec<String> = modes.iter().map(Effect::effect_short_text).filter(|m| !m.is_empty()).collect();
                format!("one not chosen yet: {}", said.join(" or "))
            }
            Effect::LoseGame { who } => match player_words(who) {
                None => "you lose the game".into(),
                Some(who) => format!("{who} loses the game"),
            },
            Effect::LookTopPutMatchingOntoBattlefield { count, filter, .. } => {
                let noun = card_kind(filter);
                format!("look at the top {}; put {} among them onto the battlefield", many(count, "card", "cards"), a_card(&noun))
            }
            Effect::Endure { n, .. } => format!("endure {}", outright(n).unwrap_or_else(|| "X".into())),
            Effect::Vote { options, .. } => {
                let said: Vec<String> = options.iter().map(|o| o.label.to_lowercase()).collect();
                format!("vote: {}", said.join(" or "))
            }
            Effect::SacrificeSelected { .. } => "its controller sacrifices it".into(),
            Effect::Demonstrate => "demonstrate".into(),
            Effect::ClashWithOpponent { on_win, .. } => at_later("clash with an opponent; if you win", on_win),
            Effect::LoseHalfLife { who, .. } => does(self.subject(who), "lose", if self.subject(who).is_some() { "half their life" } else { "half your life" }),
            Effect::DeployCreatureFromHandAttacking { filter, .. } => {
                let noun = filter.target_noun().unwrap_or_else(|| "creature".into());
                format!("put {} from your hand onto the battlefield attacking", a_card(&noun))
            }
            Effect::DoublePower { duration, .. } => format!("double its power{}", duration.words()),
            Effect::SacrificeAnyNumber { filter, .. } => {
                let noun = filter.target_noun().unwrap_or_else(|| "permanent".into()).replace(" you control", "");
                format!("sacrifice any number of {}", plural(&noun))
            }
            Effect::CopyActivatedAbilityMayChooseTargets => "copy that ability; you may choose new targets".into(),
            Effect::AddManaKeptThisTurn { colors, .. } => {
                format!("add {}; you keep it this turn", colors.iter().map(|c| format!("{{{c}}}")).collect::<String>())
            }
            Effect::AttachAnyNumberTo { .. } => "attach any number of them to this".into(),
            Effect::Detain { .. } => format!("detain {}", self.target_phrase()),
            Effect::Provoke { .. } => format!("untap {}; it blocks this if able", self.target_phrase()),
            Effect::MayPayRepeatedly { mana_cost, body, .. } => {
                if_you(&format!("pay {} any number of times", mana_cost.summary()), body)
            }
            Effect::LookAtHand { .. } => "look at a player's hand".into(),
            Effect::Parley { then } => at_later("parley: each player reveals the top card of their library", then),
            Effect::LookTopKeepOneRestToGraveyard { count, .. } => {
                format!("look at the top {}; put one into your hand", many(count, "card", "cards"))
            }
            Effect::HauntCreature { .. } => format!("exile this haunting {}", self.target_phrase()),
            Effect::ExileLinked { .. } => format!("exile {}", self.target_phrase()),
            Effect::SupportCounters { max_targets, .. } => format!("support {max_targets}"),
            Effect::ReturnGraveyardCardsToHand { filter, max } => {
                let noun = card_kind(filter);
                let cards = many(max, &a_card(&noun), &format!("{noun} cards"));
                format!("return {} from your graveyard to your hand", cards.trim())
            }
            Effect::Cascade { .. } => "cascade".into(),
            Effect::Enlist => "enlist".into(),
            Effect::MarkDoneThisTurn | Effect::ClearLastMoved => String::new(),
            Effect::TokenOfRandomCard { filter } => {
                let noun = card_kind(filter);
                format!("create a token copy of a random {}", format!("{noun} card").trim())
            }
            Effect::Transform { .. } => format!("transform {}", self.target_phrase()),
            Effect::Flip { .. } => "flip this".into(),
            Effect::Monstrosity { n } => format!("monstrosity {}", outright(n).unwrap_or_else(|| "X".into())),
            Effect::Adapt { amount } => format!("adapt {}", outright(amount).unwrap_or_else(|| "X".into())),
            Effect::EncoreTokens => "for each opponent, create a token copy of this that attacks them this turn".into(),
            Effect::GrantMayPlay { .. } => match self.target_phrase() {
                t if t == "target" || t == "it" => "you may play it".into(),
                t => format!("you may play {t}"),
            },
            Effect::RollDie { sides, count, .. } => match count {
                Value::Const(1) => format!("roll a d{sides}"),
                n => format!("roll {}", much(n, &format!("d{sides}s"))),
            },
            Effect::FlipCoin { on_heads, .. } => match on_heads.effect_short_text() {
                won if won.is_empty() => "flip a coin".into(),
                won => format!("flip a coin; if you win, {won}"),
            },
            Effect::Attach { what, .. } => match selector_words(what) {
                Some(it) => format!("attach {it} to {}", self.target_phrase()),
                None => format!("attach {}", self.target_phrase()),
            },
            Effect::AttachSourceTo { .. } => format!("attach this to {}", self.target_phrase()),
            Effect::CopyAbility { .. } | Effect::CopySpell { .. } => format!("copy {}", self.target_phrase()),
            Effect::SacrificeAtNextEndStep { .. } => match self.target_phrase() {
                t if t == "target" || t == "it" => "sacrifice it at the next end step".into(),
                t => format!("sacrifice {t} at the next end step"),
            },
            Effect::SacrificeAtEndOfCombat { .. } => match self.target_phrase() {
                t if t == "target" || t == "it" => "sacrifice it at end of combat".into(),
                t => format!("sacrifice {t} at end of combat"),
            },
            Effect::SacrificeLastCreatedTokensAtNextEndStep => "sacrifice the token at the next end step".into(),
            Effect::ExileLastCreatedTokensAtNextEndStep => "exile the token at the next end step".into(),
            Effect::AtNextEndStep { body } => at_later("at the next end step", body),
            Effect::AtEndOfCombat { body } => at_later("at end of combat", body),
            Effect::AtNextTurnsUpkeep { body } => at_later("at the beginning of the next turn's upkeep", body),
            Effect::WhenTargetDiesThisTurn { body, .. } => at_later("when it dies this turn", body),
            Effect::WhenTargetLeavesBattlefieldThisTurn { body, .. } => at_later("when it leaves the battlefield this turn", body),
            Effect::ReflexiveTrigger { body } => at_later("when you do", body),
            Effect::ChooseOpponentThen { then } => at_later("choose an opponent", then),
            Effect::ChooseCreatureTypeThen { then, .. } => at_later("choose a creature type", then),
            Effect::OnYourNextInstantSorceryThisTurn { body } => at_later("when you next cast an instant or sorcery spell this turn", body),
            Effect::OnYourNextSpellMatchingThisTurn { body, .. } => at_later("when you next cast such a spell this turn", body),
            Effect::ChooseOneAmong { chosen, .. } => at_later("choose one of them", chosen),
            Effect::ChooseSomeAmong { chosen, .. } => at_later("choose some of them", chosen),
            Effect::AsPlayer { who, body } => match player_words(who) {
                Some(who) => said_of(who, body),
                None => body.effect_short_text(),
            },
            Effect::ChooseModeAtRandom(modes) => {
                let said: Vec<String> = modes.iter().map(Effect::effect_short_text).filter(|m| !m.is_empty()).collect();
                format!("at random: {}", said.join(" or "))
            }
            Effect::NthResolutionThisTurn { branches } => branches.first().map(Effect::effect_short_text).unwrap_or_default(),
            Effect::LookAtTop { who, amount } => match player_words(who) {
                None => format!("look at the top {} of your library", many(amount, "card", "cards")),
                Some(who) => format!("look at the top {} of {who}'s library", many(amount, "card", "cards")),
            },
            Effect::RearrangeTop { who, amount } => match player_words(who) {
                None => format!("look at the top {} of your library and put them back in any order", many(amount, "card", "cards")),
                Some(who) => format!("look at the top {} of {who}'s library and put them back in any order", many(amount, "card", "cards")),
            },
            Effect::MoveCounters { .. } | Effect::MoveOneCounter { .. } => "move counters".into(),
            Effect::AddEnergy(amount) => format!("get {}", match amount {
                Value::Const(n) if *n <= 6 => "{E}".repeat((*n).max(0) as usize),
                n => format!("{} {{E}}", outright(n).unwrap_or_else(|| "that many".into())),
            }),
            Effect::AttackDespiteDefenderThisTurn { .. } => {
                format!("{} can attack this turn as though it didn't have defender", self.target_phrase())
            }
            Effect::CantBeRegeneratedThisTurn { .. } => format!("{} can't be regenerated this turn", self.target_phrase()),
            Effect::SkipNextUntap { .. } => format!("{} doesn't untap during its controller's next untap step", self.target_phrase()),
            Effect::ShuffleLibrary { who } => match player_words(who) {
                None => "shuffle your library".into(),
                Some(who) => format!("{who} shuffles their library"),
            },
            Effect::GainActivatedAbility { ability, duration, .. } => match ability.effect.effect_short_text() {
                said if said.is_empty() => format!("{} gains an ability{}", self.target_phrase(), duration.words()),
                said => format!("{} gains an ability ({said}){}", self.target_phrase(), duration.words()),
            },
            Effect::RevealTopThenIf { then, .. } => at_later("reveal the top card of your library; if it matches", then),
            Effect::RevealTopOfLibrary { .. } => "reveal the top card of a library".into(),
            Effect::RevealRandomFromHand { .. } => format!("{} reveals a card at random from their hand", match self.target_phrase() {
                t if t == "target" || t == "it" => "target player".into(),
                t => t,
            }),
            Effect::RevealUntilFind { find, .. } => format!(
                "reveal cards from the top of your library until {}",
                a_card(&card_kind(find))
            ),
            Effect::PlayLandAmongNow { .. } => "play it if it's a land".into(),
            Effect::CastWithoutPayingImmediate { .. } => "cast it without paying its mana cost".into(),
            Effect::CastAnyOrderWithoutPaying { .. } => "cast them without paying their mana costs".into(),
            Effect::SetBasePower { power, duration, .. } => match outright(power) {
                Some(p) => format!("{} has base power {p}{}", self.target_phrase(), duration.words()),
                None => format!("{} has a new base power{}", self.target_phrase(), duration.words()),
            },
            Effect::SetBaseToughness { toughness, duration, .. } => match outright(toughness) {
                Some(t) => format!("{} has base toughness {t}{}", self.target_phrase(), duration.words()),
                None => format!("{} has a new base toughness{}", self.target_phrase(), duration.words()),
            },
            Effect::SwitchPT { duration, .. } => format!("switch the power and toughness of {}{}", self.target_phrase(), duration.words()),
            Effect::BecomeCreature { power, toughness, creature_types, duration, .. } => {
                let types: Vec<String> = creature_types.iter().map(|t| format!("{t:?}")).collect();
                let size = match (outright(power), outright(toughness)) {
                    (Some(p), Some(t)) => format!("{p}/{t} "),
                    _ => String::new(),
                };
                let what = format!("{} creature", types.join(" "));
                format!("{} becomes a {size}{}{}", self.target_phrase(), what.trim(), duration.words())
            }
            Effect::AnimateAsCreature { duration, .. } => format!("{} becomes a creature{}", self.target_phrase(), duration.words()),
            Effect::SkipTurns { .. } => "skip turns".into(),
            Effect::OpponentChoosesPermanentThen { filter, body, .. } => {
                let noun = filter.target_noun().unwrap_or_else(|| "permanent".into());
                at_later(&format!("an opponent chooses {}", with_article(&noun)), body)
            }
            Effect::DoubleCountersOnEach { kind, .. } => format!("double the {} counters on {}", kind.label().to_lowercase(), self.target_phrase()),
            Effect::DoubleAllCountersOn { .. } => format!("double each kind of counter on {}", self.target_phrase()),
            Effect::Connive { .. } => format!("{} connives", self.target_phrase()),
            Effect::GrantKeywordToMatchingThisTurn { filter, keyword } => {
                let noun = filter.target_noun().unwrap_or_else(|| "permanent".into());
                gains(&format!("each {noun}"), std::slice::from_ref(keyword), " until end of turn")
            }
            Effect::NameCard { .. } => "choose a card name".into(),
            Effect::Populate { .. } => "populate".into(),
            Effect::Venture => "venture into the dungeon".into(),
            Effect::BecomeMonarch { .. } => "become the monarch".into(),
            Effect::RingTempts { .. } => "the Ring tempts you".into(),
            Effect::TakeInitiative { .. } => "take the initiative".into(),
            Effect::Manifest { .. } => "manifest the top card of your library".into(),
            Effect::Incubate { amount, .. } => format!("incubate {}", outright(amount).unwrap_or_else(|| "X".into())),
            Effect::Amass { count, extra_type, .. } => format!(
                "amass {}{}",
                extra_type.as_ref().map_or_else(String::new, |t| format!("{} ", plural(&format!("{t:?}")))),
                outright(count).unwrap_or_else(|| "X".into())
            ),
            Effect::Earthbend { n } => format!("earthbend {}", outright(n).unwrap_or_else(|| "X".into())),
            Effect::RemoveCounter { kind, amount, .. } => {
                format!("remove {} from {}", many(amount, "a counter", &format!("{} counters", kind.label().to_lowercase())), self.target_phrase())
            }
            Effect::AddCounterCapped { kind, cap, .. } => format!(
                "put {} counters on this, up to {}",
                kind.label().to_lowercase(),
                outright(cap).unwrap_or_else(|| "its limit".into())
            ),
            Effect::ExileChosenFromHand { .. } | Effect::ExileFromHand { .. } => "exile a card from a hand".into(),
            Effect::ExileAllGraveyards { opponents_only, .. } => {
                if *opponents_only { "exile your opponents' graveyards".into() } else { "exile all graveyards".into() }
            }
            Effect::ExileAndReturnToOwner { .. } => format!("exile {}, then return it to the battlefield", self.target_phrase()),
            Effect::ExileAndReturnUnderYourControl { .. } => {
                format!("exile {}, then return it under your control", self.target_phrase())
            }
            Effect::GainTickets { amount, .. } => format!("get {}", "{TK}".repeat(*amount as usize)),
            Effect::SearchAnyNumber { filter, .. } => {
                let noun = card_kind(filter);
                format!("search your library for any number of {}", format!("{noun} cards").trim())
            }
            Effect::TurnFaceUpFree { .. } => format!("turn {} face up", self.target_phrase()),
            Effect::TurnFaceDown { .. } => format!("turn {} face down", self.target_phrase()),
            Effect::DestroyEachNonlandWithManaValue { value } => format!(
                "destroy each nonland permanent with mana value {}",
                equal_to(value).map_or_else(|| "X".into(), |v| format!("equal to {v}"))
            ),
            Effect::MayCastFromHandFreeMatching { .. } | Effect::CastFromHandWithoutPaying { .. } => {
                "you may cast a spell from your hand without paying its mana cost".into()
            }
            Effect::ReturnSelf => "return this to the battlefield".into(),
            Effect::LookAtFaceDown { .. } => format!("look at {}", self.target_phrase()),
            Effect::PutSticker(_) => "put a sticker on it".into(),
            Effect::CommanderToHand { .. } => "put your commander into your hand from the command zone".into(),
            Effect::AnyPlayerMayAccept { prompt, .. } => prompt.trim_end_matches('?').to_lowercase(),
            Effect::ExchangeLifeTotals { .. } => "exchange life totals".into(),
            Effect::SetLifeTotal { amount, .. } => match outright(amount) {
                Some(n) => format!("a life total becomes {n}"),
                None => "set a life total".into(),
            },
            Effect::DiscardHandDrawThatMany { .. } => "discard your hand, then draw that many cards".into(),
            Effect::GrantFlashbackThisTurn { .. } => format!("{} gains flashback until end of turn", self.target_phrase()),
            Effect::MustAttackPlayerThisTurn { .. } => format!("{} attacks this turn if able", self.target_phrase()),
            Effect::AdditionalCombatPhase { .. } => "there is an additional combat phase".into(),
            Effect::PreventNextDamage { .. } => format!("prevent damage to {}", self.target_phrase()),
            Effect::PreventNextDamageFromChosenSource { .. } => "prevent the next damage from a source of your choice".into(),
            Effect::CreateTokenCopyOf { .. } => match self.target_phrase() {
                t if t == "target" || t == "it" => "create a token copy of it".into(),
                t => format!("create a token copy of {t}"),
            },
            rare => rare.rare_text(),
        }
    }
}
