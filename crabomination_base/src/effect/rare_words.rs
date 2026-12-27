//! [`words`](super::words) for the effects most of which only a card or two has: `effect_short_text` asks here last.
//! Structural wrappers (`ForEachChosen`, `Reflexive`) are left out, so the client words what is in them.

use super::words::{plural, with_article};
use super::*;

/// "creature", "Elf card", or `other` for a filter with no clean noun.
fn noun(filter: &SelectionRequirement, other: &str) -> String {
    filter.target_noun().unwrap_or_else(|| other.into())
}

/// "creatures", "permanents".
fn nouns(filter: &SelectionRequirement, other: &str) -> String {
    plural(&noun(filter, other)).replace(" you control", "")
}

/// "artifact card", "card".
fn a_kind_of_card(filter: &SelectionRequirement) -> String {
    let kind = super::words::card_kind(filter).replace(" card", "");
    if kind.is_empty() { "a card".into() } else { with_article(&format!("{kind} card")) }
}

fn cards_of(filter: &SelectionRequirement) -> String {
    let kind = super::words::card_kind(filter).replace(" card", "");
    format!("{kind} cards").trim().to_string()
}

/// "3", "X".
fn n(value: &Value) -> String {
    match value {
        Value::Const(n) => n.to_string(),
        _ => "X".into(),
    }
}

/// "a card", "3 cards", "X cards".
fn some(value: &Value, one: &str) -> String {
    match value {
        Value::Const(1) => with_article(one),
        v => format!("{} {}", n(v), plural(one)),
    }
}

/// Whose it is: "your", "their".
fn whose(who: &PlayerRef) -> &'static str {
    match who {
        PlayerRef::You => "your",
        PlayerRef::Target(_) => "target player's",
        PlayerRef::EachPlayer => "each player's",
        PlayerRef::EachOpponent => "each opponent's",
        _ => "their",
    }
}

/// The one who does it: "you", "target player".
fn who_does(who: &PlayerRef) -> &'static str {
    match who {
        PlayerRef::You => "you",
        PlayerRef::Target(_) => "target player",
        PlayerRef::EachPlayer => "each player",
        PlayerRef::EachOpponent => "each opponent",
        _ => "that player",
    }
}

fn seat(who: &Selector) -> &'static str {
    match who {
        Selector::You => "you",
        Selector::Player(who) => who_does(who),
        _ => "target player",
    }
}

/// "you skip", "target player skips".
fn verb(who: &str, verb: &str) -> String {
    if who == "you" { format!("you {verb}") } else { format!("{who} {verb}s") }
}

fn then(lead: &str, body: &Effect) -> String {
    let said = body.effect_short_text();
    if said.is_empty() { lead.into() } else { format!("{lead}, {said}") }
}

fn rounded(rounded_up: bool) -> &'static str {
    if rounded_up { "rounded up" } else { "rounded down" }
}

fn or_else(pay: &str, otherwise: &Effect) -> String {
    let said = otherwise.effect_short_text();
    if said.is_empty() { pay.into() } else { format!("{pay} or else {said}") }
}

impl Effect {
    /// Empty for an effect with no words here either.
    pub(super) fn rare_short_text(&self) -> String {
        let t = || self.target_phrase();
        match self {
            // ── What is chosen, and for whom ────────────────────────────────
            Effect::ChooseColorForSelf => "choose a color".into(),
            Effect::ChoosePlayerForSource { opponent: true } => "choose an opponent".into(),
            Effect::ChoosePlayerForSource { .. } => "choose a player".into(),
            Effect::ChooseBasicLandTypeForSource => "choose a basic land type".into(),
            Effect::ChooseSecondBasicLandTypeForSource => "choose another basic land type".into(),
            Effect::ChooseNumberForSource { max, min, .. } if *max < 100 => format!("choose a number between {min} and {max}"),
            Effect::ChooseNumberForSource { .. } => "choose a number".into(),
            Effect::ChoosePermanentForSource { filter, .. } => format!("choose {}", with_article(&noun(filter, "permanent"))),
            Effect::ChooseCardTypeFromForSource { .. } | Effect::ChooseCardTypeForSource => "choose a card type".into(),
            Effect::ChooseLetterForSource => "choose a letter".into(),
            Effect::ChooseAttackDirection | Effect::ChooseAttackDirectionUntilYourNextTurn => "choose left or right".into(),
            Effect::ChooseTwoPlayersForSource { .. } => "choose two players".into(),
            // ── Hands and libraries ─────────────────────────────────────────
            Effect::RevealHand { who } => format!("{} {} hand", verb(who_does(who), "reveal"), if *who == PlayerRef::You { "your" } else { "their" }),
            Effect::ShuffleHandAndGraveyardIntoLibrary { who } => match who {
                PlayerRef::You => "shuffle your hand and graveyard into your library".into(),
                who => format!("{} shuffles their hand and graveyard into their library", who_does(who)),
            },
            Effect::ShuffleHandsDrawSame { who } => {
                format!("{} hand into a library, then draw that many cards", if *who == PlayerRef::You { "shuffle your" } else { "each player shuffles their" })
            }
            Effect::DiscardUnlessKind { who, count, instead } => {
                format!("{} {} unless it's {}", verb(who_does(who), "discard"), some(count, "card"), a_kind_of_card(instead))
            }
            Effect::DiscardHalf { who, rounded_up } => format!("{} half of a hand, {}", verb(seat(who), "discard"), rounded(*rounded_up)),
            Effect::DiscardThese { exile: false, .. } | Effect::DiscardTheseLater { exile: false, .. } => "discard those cards".into(),
            Effect::DiscardThese { .. } | Effect::DiscardTheseLater { .. } => "exile those cards from a hand".into(),
            Effect::DiscardOneOfDrawn { count } => format!("discard {} drawn this way", some(count, "card")),
            Effect::PutCardsFromHandOnBottom { count, .. } => format!("put {} from a hand on the bottom of a library", some(count, "card")),
            Effect::PutCardFromHandOnTopOfLibrary { .. } => "put a card from your hand on top of your library".into(),
            Effect::BottomHandThenDrawThatMany { .. } => "put your hand on the bottom of your library, then draw that many cards".into(),
            Effect::BottomInRandomOrder { .. } => "put the rest on the bottom in a random order".into(),
            Effect::OrderLibraryBottom { .. } => "put the rest on the bottom in any order".into(),
            Effect::PutTopOnBottom { .. } => "put the top card of a library on the bottom".into(),
            Effect::MillThenToHandN { amount, filter, take, .. } => {
                let found = if matches!(take, Value::Const(1)) { a_kind_of_card(filter) } else { cards_of(filter) };
                format!("mill {}, then you may put {found} from among them into your hand", some(amount, "card"))
            }
            Effect::MillHalf { who, rounded_up } => format!("{} half of a library, {}", verb(seat(who), "mill"), rounded(*rounded_up)),
            Effect::MillThenBranchByType { .. } => "mill a card; what happens goes by its type".into(),
            Effect::ExileTopUntilNonland { who } => format!("exile cards from the top of {} library until a nonland card", whose(who)),
            Effect::ExileTopUntilMatching { filter } => format!("exile cards from the top of your library until {}", a_kind_of_card(filter)),
            Effect::ExileLibraryExceptBottom { who, keep } => format!("exile all but the bottom {} of {} library", some(keep, "card"), whose(who)),
            Effect::ExileTopFaceDownGrantPlay { .. } => "exile the top card of a library face down; it may be played".into(),
            Effect::LookTopExileOneMayPlay { count, .. } | Effect::LookTopExileOneFaceDownMayPlay { count, .. } => {
                format!("look at the top {}, exile one; you may play it", some(count, "card"))
            }
            Effect::LookTopExileOneOfN { count, .. } => format!("look at the top {}, then exile one", some(count, "card")),
            Effect::LookTopMayDeployLand { tapped } => {
                format!("look at the top card; a land may go onto the battlefield{}", if *tapped { " tapped" } else { "" })
            }
            Effect::LookTopMayPayLifeToBin { life, .. } => format!("look at the top card; you may pay {life} life to put it into a graveyard"),
            Effect::LookTopPutOneOnBottom { .. } => "look at the top cards and put one on the bottom".into(),
            Effect::RevealTopToHandLoseMv { .. } => "reveal the top card, put it into a hand and lose life equal to its mana value".into(),
            Effect::RevealTopMayCastOneFree { count, .. } => {
                format!("reveal the top {}; you may cast one without paying its mana cost", some(count, "card"))
            }
            Effect::RevealTopDeployIfMatch { filter, .. } => {
                format!("reveal the top card; {} goes onto the battlefield", a_kind_of_card(filter))
            }
            Effect::RevealTopTakeMatchingRestToGraveyard { count, filter, .. } => {
                format!("reveal the top {}; {} go to hand, the rest to the graveyard", some(count, "card"), cards_of(filter))
            }
            Effect::RevealTopTakeOnePerType { count, .. } => format!("reveal the top {} and take one of each card type", some(count, "card")),
            Effect::RevealTopNPutMatchingToBattlefield { .. } => "reveal the top cards and put the matching ones onto the battlefield".into(),
            Effect::RevealUntilOneToBattlefieldRestBottom { filter, .. } => {
                format!("reveal cards until {}; it goes onto the battlefield", a_kind_of_card(filter))
            }
            Effect::RevealUntilMatchingToBattlefield { filter, count, .. } => {
                format!("reveal cards until {} {} and put them onto the battlefield", n(count), cards_of(filter))
            }
            Effect::RevealUntilLandsToBattlefield { count, tapped } => format!(
                "reveal cards until {} and put them onto the battlefield{}",
                some(count, "land card"),
                if *tapped { " tapped" } else { "" }
            ),
            Effect::RevealUntilMayCastFree { .. } => "reveal cards until one you may cast without paying its mana cost".into(),
            Effect::DigForLandToBattlefield { count } => format!("look at the top {}; put a land onto the battlefield", some(count, "card")),
            Effect::FactOrFiction { count, .. } => {
                format!("reveal the top {}; they are split into two piles, one for your hand", some(count, "card"))
            }
            Effect::SeparateIntoPiles { .. } => "separate them into two piles".into(),
            Effect::SearchPickedBy { who, filter, .. } => format!("search {} library for {}", whose(who), a_kind_of_card(filter)),
            Effect::SearchSameNameAs { who, .. } => format!("search {} library for a card with the same name", whose(who)),
            Effect::SearchSameNameToBattlefield { .. } => "search your library for a card with the same name and put it onto the battlefield".into(),
            Effect::SearchSplitOpponentChooses { count, opponent_picks, .. } => {
                format!("search your library for up to {count} cards; an opponent chooses {opponent_picks} of them")
            }
            Effect::SearchAndCastFree { .. } => "search your library for a card and cast it without paying its mana cost".into(),
            Effect::SearchAuraAttachToSource { .. } => "search your library for an Aura and attach it to this".into(),
            Effect::SearchOpponentLibraryForSameName { .. } => "search their library for cards with the same name".into(),
            Effect::WishToHand { filter } => format!("put {} you own from outside the game into your hand", a_kind_of_card(filter)),
            Effect::ExileSameNameAsTarget { .. } | Effect::ExileAllCopiesOfTargetName { .. } => {
                format!("exile {} and every card with its name from its owner's graveyard, hand and library", t())
            }
            Effect::NameCardThenExileFromZones { who, .. } => {
                format!("name a card; exile it from {} graveyard, hand and library", whose(who))
            }
            Effect::ExileHand { .. } | Effect::ExileHandLinked { .. } => "exile a whole hand".into(),
            Effect::ExileFromHandLinked { amount, .. } => format!("exile {} from your hand", some(amount, "card")),
            Effect::PutLandsFromHandOntoBattlefieldTapped { count } => {
                format!("put up to {} from your hand onto the battlefield tapped", some(count, "land card"))
            }
            Effect::EachPlayerMayPutPermanentFromHand { filter, .. } => {
                format!("each player may put {} from their hand onto the battlefield", a_kind_of_card(filter))
            }
            Effect::ExchangeHandAndLibrary { .. } => "exchange your hand and library, then shuffle".into(),
            Effect::ShuffleAnyNumberFromHandThenDraw { .. } => "shuffle any number of cards from your hand into your library, then draw that many".into(),
            Effect::PutIntoLibraryBeneathTop { count, .. } => format!("put {} into its owner's library beneath the top {}", t(), some(count, "card")),
            // ── Graveyards and exile ────────────────────────────────────────
            Effect::ExileFromGraveyard { who, count, filter } => {
                format!("exile {} {} from {} graveyard", n(count), cards_of(filter), whose(who))
            }
            Effect::ExileFaceDown { body } => then("face down", body),
            Effect::ReturnRandomFromGraveyard { filter, count, .. } => {
                let what = if matches!(count, Value::Const(1)) { a_kind_of_card(filter) } else { format!("{} {}", n(count), cards_of(filter)) };
                format!("return {what} at random from your graveyard to your hand")
            }
            Effect::ReturnAllMatchingFromGraveyardToBattlefield { who, filter, .. } => {
                format!("return all {} from {} graveyard to the battlefield", cards_of(filter), whose(who))
            }
            Effect::ReturnExiledBySourceToBattlefield { .. } => "return the exiled cards to the battlefield under your control".into(),
            Effect::ReturnLinkedExilesToHand { .. } => "return the exiled cards to your hand".into(),
            Effect::ExileReturnAtYourNextUpkeep { .. } => format!("exile {}; it returns at your next upkeep", t()),
            Effect::ShuffleFilteredGraveyardIntoLibrary { who, filter } => {
                format!("shuffle all {} from {} graveyard into a library", cards_of(filter), whose(who))
            }
            Effect::PlayFromGraveyardThisTurn { .. } => "you may play cards from your graveyard this turn".into(),
            Effect::CastFromGraveyardsThisTurn { any_graveyard, filter, .. } => format!(
                "you may cast {} from {} graveyard this turn",
                nouns(filter, "spell").replace(" cards", " spells"),
                if *any_graveyard { "any" } else { "your" }
            ),
            Effect::PutFromHandOrGraveyardOntoBattlefield { .. } => "put a card from your hand or graveyard onto the battlefield".into(),
            Effect::MayCastExiledWithSource { .. } => "you may cast a spell from among the exiled cards without paying its mana cost".into(),
            Effect::CastExiledFree { .. } => "you may cast any of the exiled cards without paying their mana costs".into(),
            Effect::CopyCardAndCastFree { .. } | Effect::CopyCardsAndCastFreeUpTo { .. } => {
                "copy it; you may cast the copy without paying its mana cost".into()
            }
            Effect::CopyCardMayCast { .. } => "copy it; you may cast the copy".into(),
            Effect::CastRandomCopyFree { filter } => format!("cast a copy of a random {} without paying its mana cost", a_kind_of_card(filter).trim_start_matches("an ").trim_start_matches("a ")),
            Effect::GrantMayPlayForLife { .. } => "you may play those cards, paying life for a spell's mana value".into(),
            Effect::GrantSuspend { time_counters, .. } => format!("exile {} with {time_counters} time counters on it; it gains suspend", t()),
            Effect::GrantSuspendManaValueCounters { .. } => "exile it with a time counter for each mana of its value; it gains suspend".into(),
            Effect::RemoveTimeCounterFromSuspendedSource => "remove a time counter from this card".into(),
            Effect::TimeTravel { .. } => "time travel".into(),
            // ── What this spell does with itself ────────────────────────────
            Effect::ReturnResolvingSpellToHand => "return this spell to its owner's hand".into(),
            Effect::ExileResolvingSpell => "exile this spell".into(),
            Effect::ExileSelfSuspended => "exile this spell with its time counters".into(),
            Effect::PutResolvingSpellInLibraryFromTop(at) => format!("put this spell into its owner's library {at} from the top"),
            Effect::MayCopyThisSpell { .. } => "that player may copy this spell".into(),
            Effect::Cipher => "you may encode this spell on a creature you control".into(),
            Effect::DamageCantBePrevented { body } => then("the damage can't be prevented", body),
            // ── Spells on the stack ─────────────────────────────────────────
            Effect::ChangeSpellTarget { .. } | Effect::ChangeSpellTargetAmong { .. } => format!("change the target of {}", t()),
            Effect::RedirectSpellTargetToSelf { .. } => format!("change the target of {} to this", t()),
            Effect::SpellEntersWithCounters { kind, amount, .. } => {
                format!("it enters with {}", some(amount, &format!("additional {} counter", kind.label().to_lowercase())))
            }
            Effect::SpellGainsKeyword { keyword, .. } => format!("it gains {}", keyword.words()),
            Effect::GrantKeywordsToSpell { keywords, .. } => {
                format!("that spell gains {}", keywords.iter().map(|k| k.words()).collect::<Vec<_>>().join(", "))
            }
            Effect::GrantReboundToSpell { .. } => "it gains rebound".into(),
            Effect::CounterSpellExileSameNamed { .. } => format!("counter {} and exile every card with its name", t()),
            Effect::CounterAbilityAndDestroySource { .. } => format!("counter {} and destroy what it came from", t()),
            Effect::CopySpellNotLegendary { .. } | Effect::CopySpellNonLegendary { .. } => "copy that spell; the copy isn't legendary".into(),
            Effect::CopySpellForPlayer { .. } => "that player copies the spell".into(),
            Effect::CopyNextInstantSorceryThisTurn { count } => {
                format!("copy the next instant or sorcery spell you cast this turn{}", if matches!(count, Value::Const(1)) { String::new() } else { format!(" {} times", n(count)) })
            }
            Effect::CopyNextLoyaltyAbility { .. } => "copy the next loyalty ability you activate this turn".into(),
            Effect::NextSpellCantBeCountered { filter } => format!("the next {} you cast this turn can't be countered", spell_noun(filter)),
            Effect::SpellsCostLessThisTurn { filter, amount } => format!("{} you cast this turn cost {{{amount}}} less", plural(&spell_noun(filter))),
            Effect::GrantSpellsFlashThisTurn { .. } => "you may cast spells this turn as though they had flash".into(),
            Effect::CantCastNoncreatureThisTurn { who } => format!("{} can't cast noncreature spells this turn", seat(who)),
            Effect::PlayerCantCastMatchingThisTurn { who, filter } => format!("{} can't cast {} this turn", who_does(who), plural(&spell_noun(filter))),
            Effect::SilencePlayersThisTurn { who } => format!("{} can't cast spells this turn", who_does(who)),
            Effect::OnYourNextSpellCastThisTurn { body } => then("when you next cast a spell this turn", body),
            Effect::OnEachSpellCastThisTurn { body } => then("whenever you cast a spell this turn", body),
            // ── Creatures and combat ────────────────────────────────────────
            Effect::MatchingCantBlockThisTurn { filter, .. } => format!("{} can't block this turn", nouns(filter, "creature")),
            Effect::CantAttackThisTurn { .. } => format!("{} can't attack this turn", t()),
            Effect::MustBlockTarget { .. } => format!("{} blocks this turn if able", t()),
            Effect::AttackIfAbleThisTurn { .. } => format!("{} attacks this turn if able", t()),
            Effect::AssignsNoCombatDamageThisTurn { .. } => format!("{} assigns no combat damage this turn", t()),
            Effect::JoinCombatAttacking { .. } | Effect::JoinCombatAttackingPlayer { .. } | Effect::JoinCombatAttackingUntapped { .. } => {
                "it enters combat attacking".into()
            }
            Effect::TokenCopyTappedAttacking { .. } => format!("create a tapped and attacking token copy of {}", t()),
            Effect::ReselectAttackTarget { .. } => format!("you may choose anew what {} is attacking", t()),
            Effect::BecomeBlocked { .. } => format!("{} becomes blocked", t()),
            Effect::RemoveFromCombatUnblocking { .. } => format!("remove {} from combat", t()),
            Effect::AdditionalCombatPhaseAfterMain { .. } => "there is an additional combat phase and main phase after this one".into(),
            Effect::AdditionalCombatPhaseOnly { .. } => "there is an additional combat phase after this phase".into(),
            Effect::AdditionalBeginningPhase { .. } => "there is an additional beginning phase after this phase".into(),
            Effect::AdditionalStepAfterPhase { step } => format!("after this phase, there is an additional {} step", format!("{step:?}").to_lowercase()),
            Effect::RetireCommanders => "your commanders stop being commanders; shuffle them into your library".into(),
            Effect::AdditionalUpkeepStep { .. } => "you get an additional upkeep step".into(),
            Effect::SkipNextCombatPhase { who, .. } => format!("{} next combat phase", verb(who_does(who), "skip")),
            Effect::PreventCombatDamageToTargetThisTurn { .. } => format!("prevent all combat damage that would be dealt to {} this turn", t()),
            Effect::PreventAllDamageFromTargetThisTurn { .. } => format!("prevent all damage {} would deal this turn", t()),
            Effect::PreventAllCombatDamageToPlayerThisTurn { .. } => "prevent all combat damage that would be dealt to you this turn".into(),
            Effect::PreventAllDamageToPlayerThisTurn { .. } => "prevent all damage that would be dealt to you this turn".into(),
            Effect::PreventCombatDamageExceptDealtBy { except } => {
                format!("prevent all combat damage this turn except from {}", nouns(except, "creature"))
            }
            Effect::PreventNextDamageWithCounters { .. } => format!("prevent damage to {}, with a counter for each", t()),
            Effect::RadianceDamage { amount, .. } => format!("deal {} damage to {} and each creature that shares a color with it", n(amount), t()),
            Effect::MayDealPowerThenNoCombatDamage { .. } => "it may deal damage equal to its power instead of combat damage".into(),
            Effect::DoubleYourSourcesDamageThisTurn { .. } => "damage your sources deal this turn is doubled".into(),
            Effect::SwitchPowerToughness { .. } => format!("switch {}'s power and toughness", t()),
            Effect::GainProtectionFromPlayer { .. } => format!("{} gains protection from that player", t()),
            Effect::LoseCardTypeUntilEot { card_type, .. } => format!("{} isn't {} until end of turn", t(), with_article(&format!("{card_type:?}").to_lowercase())),
            Effect::GrantChosenTypeLandwalk { .. } => format!("{} gains landwalk of the chosen type", t()),
            Effect::GainAllActivatedAbilitiesOf { .. } => "it gains all activated abilities of that card".into(),
            Effect::LockActivatedAbilitiesThisTurn { .. } => format!("{}'s activated abilities can't be activated this turn", t()),
            Effect::BecomeLegendary { .. } => format!("{} becomes legendary", t()),
            Effect::BecomeNamed { name, .. } if name.is_empty() => format!("{} loses its name", t()),
            Effect::BecomeNamed { name, .. } => format!("{} becomes named {name}", t()),
            Effect::BecomeTreasure { .. } => format!("{} becomes a Treasure", t()),
            Effect::ReplaceColorWord { .. } => format!("change a color word in {}'s text", t()),
            Effect::ReplaceBasicLandType { .. } => format!("change a basic land type in {}'s text", t()),
            Effect::ClearSuspected { .. } => format!("{} is no longer suspected", t()),
            Effect::Harness { .. } => "harness this".into(),
            Effect::Assimilate { .. } => format!("assimilate {}", t()),
            Effect::Airbend { .. } => format!("airbend {}", t()),
            Effect::Blight { n: amount } => format!("blight {}", n(amount)),
            Effect::Cloak { amount, from_hand: false, .. } => format!("cloak the top {} of your library", some(amount, "card")),
            Effect::Cloak { .. } | Effect::CloakPileWithTop { .. } => "cloak a card".into(),
            Effect::ManifestFromHand { .. } => "manifest a card from your hand".into(),
            Effect::Meld { into, .. } => format!("meld them into {into}"),
            // ── Permanents changing hands and places ────────────────────────
            Effect::MoveChosen { from: _, count, up_to, to, .. } => {
                let to = match to {
                    ZoneDest::Battlefield { tapped: true, .. } => "onto the battlefield tapped",
                    ZoneDest::Battlefield { .. } => "onto the battlefield",
                    ZoneDest::Hand(PlayerRef::You) => "into your hand",
                    ZoneDest::Hand(_) => "into a hand",
                    ZoneDest::Graveyard => "into a graveyard",
                    ZoneDest::Library { .. } => "into a library",
                    ZoneDest::Exile | ZoneDest::ExileWithSourceStamp => "into exile",
                    _ => return String::new(),
                };
                format!("put {}{} of your choice {to}", if *up_to { "up to " } else { "" }, some(count, "card"))
            }
            Effect::ExileChosenUntilSourceLeaves { filter, .. } => format!("exile {} until this leaves the battlefield", with_article(&noun(filter, "card"))),
            Effect::ExileAnyNumberUntilSourceLeaves { filter, .. } => format!("exile any number of {} until this leaves the battlefield", nouns(filter, "permanent")),
            Effect::ExileAtNextEndStep { .. } => "exile it at the next end step".into(),
            Effect::DestroyAtNextEndStep { .. } => "destroy it at the next end step".into(),
            Effect::ReturnToOwnersHandAtNextEndStep { .. } => "return it to its owner's hand at the next end step".into(),
            Effect::SacrificeAtNextUpkeep { .. } => "sacrifice it at the next upkeep".into(),
            Effect::ReturnSelfTapped => "return this to the battlefield tapped".into(),
            Effect::ReturnSelfAsEnchantment => "return this to the battlefield as an enchantment".into(),
            Effect::ExileSelfReturnFrontFace => "exile this, then return it to the battlefield front face up".into(),
            Effect::PlayerExilesPermanents { who, count, filter } => {
                format!("{} {} {}", verb(who_does(who), "exile"), n(count), nouns(filter, "permanent"))
            }
            Effect::PlayerReturnsPermanentsToHand { who, count, filter, up_to } => format!(
                "{} {}{} {} to hand",
                verb(who_does(who), "return"),
                if *up_to { "up to " } else { "" },
                n(count),
                nouns(filter, "permanent")
            ),
            Effect::SacrificeAllMatching { who, filter } => format!("{} all {}", verb(seat(who), "sacrifice"), nouns(filter, "permanent")),
            Effect::SacrificeHalf { who, filter, rounded_up } => {
                format!("{} half of their {}, {}", verb(seat(who), "sacrifice"), nouns(filter, "permanent"), rounded(*rounded_up))
            }
            Effect::SacrificeAllButN { who, keep, filter } => {
                format!("{} all but {} of their {}", verb(seat(who), "sacrifice"), n(keep), nouns(filter, "permanent"))
            }
            Effect::EachPlayerKeepsNSacrificesRest { keep, destroy, .. } => {
                format!("each player chooses {} and {} the rest", some(keep, "permanent"), if *destroy { "destroys" } else { "sacrifices" })
            }
            Effect::SacrificeAllButOnePerType { .. } => "each player keeps one permanent of each type and sacrifices the rest".into(),
            Effect::OwnersGainControlOf { filter } => format!("each player gains control of all {} they own", nouns(filter, "permanent")),
            Effect::Unattach { .. } => "unattach it".into(),
            Effect::AttachAuraFromGraveyardTo { .. } => format!("put {} onto the battlefield attached", t()),
            Effect::ReattachAura { .. } => format!("attach {} to another permanent", t()),
            Effect::PutOntoBattlefieldAttached { filter, .. } => format!("put {} onto the battlefield attached", a_kind_of_card(filter)),
            Effect::TapAnyNumberThen { filter, body } => then(&format!("tap any number of untapped {}; for each", nouns(filter, "permanent")), body),
            Effect::SkipPlayerUntapStep { player } => format!("{} next untap step", verb(who_does(player), "skip")),
            Effect::LandsDontUntapNextUntapStep { who } => format!("lands {} control don't untap during their next untap step", seat(who)),
            Effect::CreaturesDontUntapNextUntapStep { who } => format!("creatures {} control don't untap during their next untap step", seat(who)),
            Effect::CreateTokenCopiesHasteSac { count, exile, .. } => format!(
                "create {} of {} with haste; {} at the next end step",
                some(count, "token copy"),
                t(),
                if *exile { "exile them" } else { "sacrifice them" }
            ),
            // ── Counters ────────────────────────────────────────────────────
            Effect::RemoveAllCounters { .. } => format!("remove all counters from {}", t()),
            Effect::RemoveAllPlayerCounters { .. } => "lose all counters".into(),
            Effect::MoveAnyNumberOfCounters { .. } => format!("move any number of counters onto {}", t()),
            Effect::CopyCountersOnto { .. } => "put the same counters on it".into(),
            Effect::PutCountersOf { .. } => "put its counters on that permanent".into(),
            Effect::DistributeCountersAmong { total, counter, .. } => {
                format!("distribute {} among them", some(total, &format!("{} counter", counter.label().to_lowercase())))
            }
            Effect::AddCounterOfEachKindOn { .. } => "put another counter of each kind already there on it".into(),
            // ── Mana, lands and turns ───────────────────────────────────────
            Effect::GrantExtraLandPlay { count, .. } => format!("you may play {} this turn", some(count, "additional land")),
            Effect::PlayerCantPlayLandsThisTurn { player } => format!("{} can't play lands this turn", who_does(player)),
            Effect::AddManaKeptThisTurnCount { color, .. } => format!("add {{{color}}}; it lasts until end of turn"),
            Effect::AddManaKeptThisTurnAnyOneColor { amount, .. } => format!("add {} mana of any one color; it lasts until end of turn", n(amount)),
            Effect::AddColorlessKeptThisTurn { .. } => "add {C}; it lasts until end of turn".into(),
            Effect::AddManaAtNextMainPhase { .. } => "add mana at the beginning of your next main phase".into(),
            Effect::ExtraManaOnLandTapThisTurn { land, extra } => format!("{} tapped for mana this turn also add {{{extra}}}", plural(&format!("{land:?}"))),
            Effect::LoseUnspentMana { who } => format!("{} all unspent mana", verb(who_does(who), "lose")),
            Effect::BecomeDay => "it becomes day".into(),
            Effect::BecomeNight => "it becomes night".into(),
            Effect::ControlPlayerNextTurn { .. } => "you control target player during their next turn".into(),
            Effect::ReverseTurnOrder => "reverse the turn order".into(),
            Effect::Planeswalk { .. } => "planeswalk".into(),
            Effect::ChaosEnsues { .. } => "chaos ensues".into(),
            // ── Players ─────────────────────────────────────────────────────
            Effect::PlayerHexproofThisTurn { who } => format!("{} hexproof until end of turn", verb(seat(who), "gain")),
            Effect::CantLoseThisTurn { .. } => "you can't lose the game this turn".into(),
            Effect::CantLoseLifeThisTurn { who } => format!("{} can't lose life this turn", seat(who)),
            Effect::LifeGainLockGame { who } => format!("{} can't gain life for the rest of the game", seat(who)),
            Effect::EachPlayerDrawsUpToElseGainsLife { max, life_per_card, .. } => {
                format!("each player may draw up to {max} cards; {life_per_card} life for each not drawn")
            }
            Effect::TemptingOffer { body, .. } => then("tempting offer", body),
            Effect::PayEnergyOrElse { amount, otherwise } => or_else(&format!("pay {amount} energy"), otherwise),
            Effect::PayManaOrElse { mana_cost, otherwise } => or_else(&format!("pay {}", mana_cost.summary()), otherwise),
            Effect::PayAnyEnergy { then: body } => then("you may pay any amount of energy; if you do", body),
            Effect::SacrificeSourceUnlessPayValue { .. } => "sacrifice this unless you pay {1} for each".into(),
            Effect::AnteTopOfLibrary { .. } => "ante the top card of a library".into(),
            Effect::EachPlayerFlipsCoin { .. } => "each player flips a coin".into(),
            Effect::RollTwoDiceAssign { sides, .. } => format!("roll two d{sides} and choose which is which"),
            Effect::RepeatWhile { body, .. } => then("as often as it can", body),
            // ── Paid for, or else ───────────────────────────────────────────
            Effect::UnlessPlayerPays { who, then, .. } => {
                let said = then.effect_short_text();
                if said.is_empty() { String::new() } else { format!("{said} unless {} pays", who_does(who)).replace("you pays", "you pay") }
            }
            Effect::PlayerMayPayLifeElse { who, life, else_ } => {
                or_else(&format!("{} may pay {} life", who_does(who), n(life)), else_)
            }
            Effect::PayEnergyValue { amount, then: body } => then(&format!("pay {} energy", n(amount)), body),
            Effect::Tribute { n, otherwise } => then(&format!("tribute {n}; if it isn't paid"), otherwise),
            Effect::JoinForces { body, .. } => then("each player may pay any amount of mana", body),
            Effect::FriendOrFoe { friend, foe } => {
                format!("each friend: {}; each foe: {}", friend.effect_short_text(), foe.effect_short_text())
            }
            Effect::VillainousChoice { who, option_a, option_b } => {
                let (a, b) = (option_a.effect_short_text(), option_b.effect_short_text());
                format!("{} faces a villainous choice: {a}, or {b}", seat(who)).replace("you faces", "you face")
            }
            Effect::ChooseUpToN { max, modes } => {
                let said: Vec<String> = modes.iter().map(|m| m.effect_short_text()).filter(|m| !m.is_empty()).collect();
                format!("choose up to {}: {}", n(max), said.join("; "))
            }
            Effect::ChooseOpponentLedBy { then: body, .. } => then("choose an opponent", body),
            Effect::ChooseOpponentWithMostLifeThen { then: body } => then("choose an opponent with the most life", body),
            Effect::WithRandomOpponent { body } => then("choose an opponent at random", body),
            Effect::ChooseOneAtRandomAmong { chosen, .. } => then("choose one at random", chosen),
            Effect::PlayerChoosesNumber { who, then: body, .. } => then(&(verb(seat(who), "choose") + " a number"), body),
            Effect::EachPlayerChoosesCreatureTypeThen { then: body, .. } => then("each player chooses a creature type", body),
            // ── Later ───────────────────────────────────────────────────────
            Effect::EndTheTurn => "end the turn".into(),
            Effect::AtYourNextUpkeep { body } => then("at the beginning of your next upkeep", body),
            Effect::AtTheAddedCombat { body } => then("at the beginning of that combat", body),
            Effect::WhenLastCreatedTokenLeaves { body } => then("when that token leaves the battlefield", body),
            Effect::WhenTargetDealsCombatDamageToPlayerThisTurn { body, .. } => {
                then("when it deals combat damage to a player this turn", body)
            }
            Effect::WheneverCreatureDiesThisTurn { filter, body } => {
                then(&format!("whenever {} dies this turn", with_article(&noun(filter, "creature"))), body)
            }
            Effect::CreaturesYouControlDyingThisTurn { body } => then("whenever a creature you control dies this turn", body),
            Effect::CreaturesYouControlEnteringThisTurn { body } => then("whenever a creature you control enters this turn", body),
            Effect::CreaturesYouControlDealingCombatDamageThisTurn { body, .. } => {
                then("whenever a creature you control deals combat damage to a player this turn", body)
            }
            Effect::MatchingCreaturesDealingCombatDamageBatchThisTurn { body, .. } => {
                then("whenever one or more creatures deal combat damage to a player this turn", body)
            }
            Effect::OnMatchingAttacksThisTurn { filter, body } => {
                then(&format!("whenever {} attacks this turn", with_article(&noun(filter, "creature"))), body)
            }
            Effect::OnAttackedUntilYourNextTurn { body, .. } => then("until your next turn, whenever you're attacked", body),
            Effect::OnYourNextSpellOfTypeThisTurn { card_type, body } => {
                let kind = format!("{card_type:?}").to_lowercase();
                then(&format!("when you next cast {} spell this turn", with_article(&kind)), body)
            }
            // ── Cards moved ─────────────────────────────────────────────────
            Effect::DiscardChosenFromRevealed { from, pick, .. } => {
                let who = seat(from);
                format!("{}; you choose {} to discard", verb(who, "reveal") + " cards from hand", some(pick, "card"))
            }
            Effect::ExileChosenFromHandOrGraveyard { who, filter } => {
                format!("exile {} from {} hand or graveyard", a_kind_of_card(filter), whose(who))
            }
            Effect::RevealUntilNonlandThen { then: body, .. } => then("reveal cards from the top of your library until a nonland card", body),
            Effect::RevealUntilNFound { find, count, .. } => {
                let one = a_kind_of_card(find);
                let found = if matches!(count, Value::Const(1)) { one } else { format!("{} {}", n(count), cards_of(find)) };
                format!("reveal cards from the top of a library until {found}")
            }
            Effect::PutFaceDownOntoBattlefield { .. } => format!("put {} onto the battlefield face down", t()),
            Effect::PutFaceDownAsCyberman { .. } => format!("put {} onto the battlefield face down as a Cyberman", t()),
            Effect::MoveWithinTotalManaValue { filter, cap, by_power, .. } => {
                let measure = if *by_power { "power" } else { "mana value" };
                format!("choose any number of {} with total {measure} {} or less", cards_of(filter), n(cap))
            }
            Effect::ReturnGraveyardCreaturesUpToTotalManaValue { max_total, .. } => {
                format!("return creature cards with total mana value {} or less from your graveyard to the battlefield", n(max_total))
            }
            Effect::ReturnFromGraveyardOpponentChooses { filter, .. } => {
                format!("an opponent chooses {} in your graveyard; return it", a_kind_of_card(filter))
            }
            Effect::PutGraveyardCardOntoBattlefield { filter } => {
                format!("put {} from a graveyard onto the battlefield", a_kind_of_card(filter))
            }
            Effect::PutCommanderOntoBattlefield { who, .. } => format!("put {} commander onto the battlefield", whose(who)),
            Effect::PutAuraFromHandAttachedTo { .. } => "put an Aura card from your hand onto the battlefield attached to it".into(),
            Effect::BottomChosenFromHandAndDraw { .. } => "put cards from your hand on the bottom of your library, then draw that many".into(),
            Effect::ChooseFromHandToTopOfLibrary { count, .. } => {
                format!("put {} from hand on top of a library", some(count, "card"))
            }
            Effect::LookTopMayDeployAttacking { count, filter, .. } => {
                format!("look at the top {}; put {} from among them onto the battlefield attacking", some(count, "card"), a_kind_of_card(filter))
                    .replace("top a card", "top card")
            }
            Effect::LookTopKeepMatchingOnTop { count, .. } => format!("look at the top {}", some(count, "card")).replace("top a card", "top card"),
            Effect::RevealTopOpponentChoosesToHand { count, .. } => {
                format!("reveal the top {}; an opponent chooses one for your hand", some(count, "card")).replace("top a card", "top card")
            }
            Effect::SearchSplitWithOpponent { count, filter, .. } => {
                format!("search your library for up to {count} {}; an opponent chooses between them", cards_of(filter))
            }
            Effect::SeekByCardType { shares, .. } => {
                format!("seek a card that {} a card type with it", if *shares { "shares" } else { "doesn't share" })
            }
            Effect::Ripple { n: k, .. } => format!("ripple {}", n(k)),
            Effect::LookAtHandCastFree { who, .. } => format!("look at {} hand; you may cast a spell from it free", match seat(who) {
                "you" => "your",
                "each opponent" => "each opponent's",
                _ => "target player's",
            }),
            Effect::MayExileFromHandSuspended { filter, .. } => format!("you may exile {} from hand; it's suspended", a_kind_of_card(filter)),
            Effect::PlayerChoosesFromGraveyard { who, filter, .. } => {
                format!("{} {} in a graveyard", verb(who_does(who), "choose"), a_kind_of_card(filter))
            }
            // ── Permanents ──────────────────────────────────────────────────
            Effect::SacrificeOneOfEach { who, filters } => {
                let each: Vec<String> = filters.iter().map(|f| with_article(&noun(f, "permanent")).replace(" you control", "")).collect();
                format!("{} {}", verb(seat(who), "sacrifice"), each.join(", "))
            }
            Effect::EachPlayerKeepsOneSacrificeRest { filter, destroy, .. } => {
                let kept = noun(filter, "permanent");
                format!("each player keeps one {kept}; {} the rest", if *destroy { "destroy" } else { "sacrifice" })
            }
            Effect::DestroyOnePerOpponent { filter, .. } => {
                format!("destroy {} of each opponent's", with_article(&noun(filter, "permanent")).replace(" an opponent controls", ""))
            }
            Effect::ExileDyingCreaturesThisTurn { filter } => {
                format!("if {} would die this turn, exile it instead", with_article(&noun(filter, "creature")))
            }
            Effect::ExileYourGraveyardBoundThisTurn => "cards that would go to your graveyard this turn are exiled instead".into(),
            Effect::DealDamageToEachPlayerPerPermanent { filter, amount, .. } => {
                format!("deal {} damage to each player for each of their {}", n(amount), nouns(filter, "permanent"))
            }
            Effect::TapAnyNumberThenPumpPerTapped { filter, power, toughness } => {
                format!("tap any number of {}; +{power}/+{toughness} for each", nouns(filter, "creature"))
            }
            Effect::RemoveKeywordCounter { keyword, .. } => format!("remove {} counter from {}", with_article(&keyword.words()), t()),
            Effect::RemoveAnyCounterFromAmongThen { filter, then: body } => {
                then(&format!("you may remove a counter from {}", with_article(&noun(filter, "permanent"))), body)
            }
            Effect::AddCounterOfPresentKind { .. } => format!("put another counter of a kind it has on {}", t()),
            Effect::AddCounterOfEachKindAmong { .. } => "put a counter of each kind among them on it".into(),
            Effect::EntryCounterRider { .. } => "it enters with extra counters".into(),
            Effect::GrantNextCreatureSpellCounters { .. } => "your next creature spell enters with extra counters".into(),
            Effect::MustAttackPlayerFor { .. } => format!("{} must attack that player", t()),
            Effect::CreateTokenCopyOfAttachedToEach { .. } => "create a token copy of it attached to each".into(),
            Effect::ReturnSelfAttachedTo { .. } => "return this to the battlefield attached to it".into(),
            Effect::ReturnSelfTransformedAttachedTo { .. } => "return this transformed, attached to it".into(),
            Effect::ChangeSupertype { supertype, gain, .. } => {
                format!("{} {} {}", t(), if *gain { "becomes" } else { "isn't" }, format!("{supertype:?}").to_lowercase())
            }
            // ── Players and rules ───────────────────────────────────────────
            Effect::CantAttackYouDuringTheirNextTurn { who } => format!("{} can't attack you during their next turn", who_does(who)),
            Effect::LifeLockUntilNextTurn { .. } => "life totals can't change until your next turn".into(),
            Effect::PlayerProtectionUntilNextTurn { who } => format!("{} protection from everything until your next turn", verb(who_does(who), "gain")),
            Effect::PreventDamageToAndByUntilYourNextTurn { .. } => format!("prevent all damage to and by {} until your next turn", t()),
            Effect::PreventOpposingDamageThisTurnReflecting { .. } => "prevent the damage opposing sources would deal this turn".into(),
            Effect::RedirectYourDamageToChosen { .. } => format!("damage that would be dealt to you is dealt to {} instead", t()),
            Effect::GrantDamageDeniesRegenerationThisTurn { .. } => "creatures it damages can't be regenerated this turn".into(),
            Effect::SpellsCostLessThisTurnByValue { filter, amount } => {
                format!("{} you cast this turn cost {{{}}} less", plural(&spell_noun(filter)), n(amount))
            }
            Effect::GrantMiracle { cost, .. } => format!("{} gains miracle {}", t(), cost.summary()),
            Effect::FlipUntilLoss { per_win } => then("flip a coin until you lose a flip; for each won", per_win),
            Effect::FlipCoinBy { flipper, .. } => format!("{} a coin", verb(who_does(flipper), "flip")),
            Effect::ExchangeOwnership { .. } => "exchange ownership of them".into(),
            Effect::Voyage { home } => if *home { "sail home" } else { "voyage" }.into(),
            _ => String::new(),
        }
    }
}

/// "spell", "creature spell", "instant or sorcery spell".
fn spell_noun(filter: &SelectionRequirement) -> String {
    let kind = super::words::card_kind(filter).replace(" spell", "").replace(" card", "");
    if kind.is_empty() || kind == "spell" { "spell".into() } else { format!("{kind} spell") }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rare_effects_read_as_a_card_would() {
        let you = || PlayerRef::You;
        for (effect, words) in [
            (Effect::ChooseColorForSelf, "choose a color"),
            (Effect::RevealHand { who: PlayerRef::Target(0) }, "target player reveals their hand"),
            (Effect::GrantExtraLandPlay { who: you(), count: Value::ONE }, "you may play an additional land this turn"),
            (Effect::GrantExtraLandPlay { who: you(), count: Value::Const(2) }, "you may play 2 additional lands this turn"),
            (Effect::MillHalf { who: Selector::Player(PlayerRef::EachPlayer), rounded_up: true }, "each player mills half of a library, rounded up"),
            (Effect::NextSpellCantBeCountered { filter: SelectionRequirement::Creature }, "the next creature spell you cast this turn can't be countered"),
            (
                Effect::SacrificeAllMatching { who: Selector::Player(PlayerRef::EachPlayer), filter: SelectionRequirement::Creature },
                "each player sacrifices all creatures",
            ),
            (
                Effect::PayManaOrElse {
                    mana_cost: crate::mana::cost(&[crate::mana::generic(2)]),
                    otherwise: Box::new(Effect::SacrificeSource),
                },
                "pay {2} or else sacrifice this",
            ),
            (Effect::Planeswalk { who: you() }, "planeswalk"),
            (Effect::EndTheTurn, "end the turn"),
            (Effect::AtYourNextUpkeep { body: Box::new(Effect::Planeswalk { who: you() }) }, "at the beginning of your next upkeep, planeswalk"),
            (
                Effect::PlayerChoosesNumber {
                    who: Selector::Player(PlayerRef::EachPlayer),
                    prompt: String::new(),
                    max: Value::Const(5),
                    then: Box::new(Effect::EndTheTurn),
                    uncapped: false,
                },
                "each player chooses a number, end the turn",
            ),
        ] {
            assert_eq!(effect.effect_short_text(), words);
        }
    }
}
