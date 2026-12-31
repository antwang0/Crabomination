//! The words of the effects one card has; [`super::words_rare`] falls through to these.

use super::words::{a_card, card_kind, does, many, much, outright, selector_words, with_article};
use super::words_rare::{cards, gain, generic_cost, noun, permanents, then_say, top};
use super::*;

/// "3 +1/+1 counters", "a time counter".
fn counters(kind: &crate::card::CounterType, n: &Value) -> String {
    match n {
        Value::Const(n) => kind.counted((*n).max(0) as u32),
        n => many(n, "", &format!("{} counters", kind.label().to_lowercase())),
    }
}

impl PlanarAct {
    fn words(&self) -> String {
        match self {
            Self::AddPlane => "reveal until a plane card, then planeswalk to it too".into(),
            Self::MergeTwo => "reveal until two plane cards, then planeswalk to both".into(),
            Self::KeepOneOfFive => "reveal until five plane cards; put one on top of the planar deck".into(),
            Self::ChaosOnNextPlane => "reveal until a plane card; chaos ensues on it".into(),
            Self::ChaosOnTop(n) => format!("reveal the top {n} cards of the planar deck; chaos ensues on each"),
            Self::PeekMayBottom => "reveal the top card of the planar deck; you may put it on the bottom".into(),
            Self::NoAttacksOnYou => "creatures can't attack you until a player planeswalks".into(),
            Self::Silence { .. } => "target player can't cast spells until a player planeswalks".into(),
            Self::CantLose => "until a player planeswalks, you can't lose the game and your opponents can't win".into(),
            Self::BlanksAreChaos => "until a player planeswalks, a blank planar die is chaos".into(),
            Self::WalksAreChaos => "until your next turn, the planar die's planeswalker face is chaos".into(),
            Self::TickYourSuspended(n) => format!("remove {} from each suspended card you own", crate::card::CounterType::Time.counted(u32::from(*n))),
            Self::NothingEntersFromExileThisTurn => "cards can't enter the battlefield from exile this turn".into(),
            Self::PraiseHim { .. } => "choose a color; put +1/+1 counters equal to your devotion to it on target creature, then sacrifice another".into(),
            Self::CastAForetoldFree => "you may cast a foretold card you own free this turn".into(),
            Self::ChooseStreams { swap: false } => "each player chooses green anchor or red waterfall".into(),
            Self::ChooseStreams { swap: true } => "each player changes their stream".into(),
            Self::Flux => "each player sacrifices a nonland permanent; flip a coin and repeat on a loss".into(),
            Self::ShieldYoursFromNamesakes => "planes of this name deal no damage to permanents you control for the rest of the game".into(),
        }
    }
}

impl Effect {
    /// What a dig, a graveyard or an exile pile gives up.
    pub(super) fn sole_words(&self) -> String {
        use Effect as E;
        match self {
            E::Planar(act) => act.words(),
            E::ChooseN { modes, picks, up_to } => {
                let most = up_to.as_deref().map_or_else(|| Some(picks.len().to_string()), outright);
                let up_to = if up_to.is_some() { "up to " } else { "" };
                if up_to.is_empty() && picks.len() == modes.len() {
                    return format!("choose one or more of {}", modes.len());
                }
                format!("choose {up_to}{} of {}", most.unwrap_or_else(|| "X".into()), modes.len())
            }
            // Your library.
            E::CastTopOfLibrary { count } => {
                format!("reveal {} of the library and cast {}", top(count), if *count == Value::ONE { "it" } else { "them" })
            },
            E::ManifestTopAttachSource => "manifest the top card of your library and attach this to it".into(),
            E::ManifestTopOfLibraryUnderYou { who } => format!("manifest the top card of {}", self.whose(who, "library")),
            E::ExileTopLandTokenElseMayPlay { token } => {
                format!("exile the top card of your library; create {} token if it's a land, or you may play it", with_article(&token.name))
            }
            E::ExileTopUntilPermanentToBattlefieldOrHand => "exile from the top of your library until a nonland permanent card; put it onto the battlefield or into your hand".into(),
            E::ExileUntilCastOneTakeOne { count, .. } => {
                format!("exile from the top of your library until {count} nonland cards; cast one free and put one into your hand")
            }
            E::ExileUntilNonlandToHandRepeat { again_at_least, damage_each } => {
                format!("exile from the top of your library until a nonland card and put it into your hand, taking {damage_each} damage; repeat while its mana value is {again_at_least} or more")
            }
            E::ExileTopSelfPumpIfCreature => "exile the top card of your library; if it's a creature card, this gets +X/+Y equal to its power and toughness until end of turn".into(),
            E::ExileTopFaceDownTokenReturns { token } => {
                format!("exile the top card of your library face down and create {} token; the card goes to your hand when it leaves", with_article(&token.name))
            }
            E::ExileSourceAndTopThenManifest => "exile this and the top card of your library, shuffle them, then manifest them".into(),
            E::LookTopLandToHandElseBin { who } => {
                format!("look at the top card of {}; a land may go to hand, else it may go to the graveyard", self.whose(who, "library"))
            }
            E::LookExileAnyNumberRestBack { count, .. } => format!("look at {} of a library; exile any number and put the rest back in any order", top(count)),
            E::LookTopMayPutLandOrCreatureMvAtMost { .. } => "look at the top card of your library; a land or a small enough creature may enter the battlefield".into(),
            E::LookTopTakeOneDeployLandsRestGraveyard { count } => {
                format!("look at {} of your library; put one into your hand, lands onto the battlefield tapped and the rest into your graveyard", top(count))
            }
            E::LookTopTakeParty { count, .. } => format!("look at {} of your library; take a Cleric, a Rogue, a Warrior and a Wizard", top(count)),
            E::NameCardRevealTop { count } => format!("name a nonland card and reveal {} of your library; put those named into your hand and the rest into your graveyard", top(count)),
            E::NivMizzetReveal => "reveal the top 10 cards of your library; put a card of each color pair into your hand".into(),
            E::RevealTopCastOrLandElseDraw { .. } => "reveal the top card of your library; play it free if it's cheap enough, or draw a card".into(),
            E::CastTopFreeIfElseDraw { filter, .. } => {
                format!("reveal the top card of your library; you may cast it free if it's {}, or it goes to your hand", a_card(&card_kind(filter)))
            }
            E::RevealTopCastFreeIfLesserElseHand => "reveal the top card of your library; cast it free if it has lesser mana value, or put it into your hand".into(),
            E::RevealTopPutPermanentMvElseHand { max_mv, .. } => format!(
                "reveal the top card of your library; a permanent card with mana value {} or less enters the battlefield, any other goes to your hand",
                outright(max_mv).unwrap_or_else(|| "X".into())
            ),
            E::RevealTopPutAttached { count, filter } => format!("reveal {} of your library; put the {} among them onto the battlefield attached", top(count), cards(filter)),
            E::RevealTopTakeOnePerCastType { count, .. } => format!("reveal {} of your library; take one card of each noncreature type you've cast this turn", top(count)),
            E::RevealUntilCreatureDoubleBasePt => "reveal until a creature card; this has twice its power and toughness until your next turn".into(),
            E::RevealUntilNonlandsExileOnePerColor { count } => {
                format!("reveal until {} nonland cards; you may exile one of each color among your permanents and cast them this turn", outright(count).unwrap_or_else(|| "X".into()))
            }
            E::RevealDrawnCardThenIf { filter, then } => then_say(&format!("reveal the card you drew; if it's {}", a_card(&card_kind(filter))), then),
            E::SearchForOtherChosenName => "search your library for the creature card with the other chosen name and put it into your hand".into(),
            E::SearchLibraryCreaturesUpToTotalManaValue { max_total } => {
                format!("search your library for creature cards with total mana value {} or less and put them onto the battlefield", outright(max_total).unwrap_or_else(|| "X".into()))
            }
            E::SearchTheirLibraryAgainstNamedCard { .. } => "search that player's library for a card; they name one, and a creature of another name may enter under your control".into(),
            E::ShuffleIntoTopPile { depth, .. } => format!("shuffle this in with {} of your library, face down, and put them back on top", top(depth)),
            E::WishToLibrary { filter, on_top, .. } => {
                format!("put {} you own from outside the game {} your library", cards(filter), if *on_top { "on top of" } else { "into" })
            }
            // Your graveyard.
            E::MayExileFromYourGraveyard { filter, max, then } => {
                let which = match max {
                    Some(1) => a_card(&card_kind(filter)),
                    Some(n) => format!("up to {n} {}", cards(filter)),
                    None => format!("any number of {}", cards(filter)),
                };
                with_then(format!("you may exile {which} from your graveyard"), then)
            }
            E::CollectEvidence { amount, then } => with_then(format!("you may collect evidence {}", outright(amount).unwrap_or_else(|| "X".into())), then),
            E::CollectEvidenceX { then } => with_then("you may collect evidence X".into(), then),
            E::Forage { then } => with_then("you may forage".into(), then),
            E::AnyPlayerMayExileFromGraveyard { count, then } => {
                let said = format!("any player may exile {} from their graveyard", many(count, "a card", "cards"));
                with_then(said, then).replacen("if you do", "if one does", 1)
            },
            E::MayExileFromGraveyardElse { otherwise, .. } => format!("that player may exile a card from their graveyard; if they don't, {}", otherwise.effect_short_text()),
            E::ExileTypeSpreadReturnPermanent { min_types } => {
                format!("you may exile cards of {min_types} or more types from your graveyard; one permanent card among them enters with a finality counter")
            }
            E::ExileOnePerCardTypeFromGraveyardGrow { .. } => "exile up to one card of each type from a graveyard; put a +1/+1 counter on this for each".into(),
            E::KeywordCountersFromGraveyard { .. } => "put a counter of each keyword among creature cards in your graveyard on creatures you control, and that many +1/+1 counters on this".into(),
            E::CycleRecurFromGraveyard { threshold } => format!("shuffle this into your library, or put it onto the battlefield once you've cycled {threshold}"),
            E::GrantAdventureFromGraveyard => "you may cast this from your graveyard as an Adventure until the end of your next turn".into(),
            E::GraveyardCardsGainUnearthThisTurn { filter, cost } => format!("{} in your graveyard gain unearth {} until end of turn", cards(filter), cost.summary()),
            E::RandomGraveyardCardToBattlefieldElse { miss, .. } => {
                let to = if matches!(miss, ZoneDest::Exile) { "exile it" } else { "put it into your hand" };
                format!("choose a card at random from the graveyard; put it onto the battlefield if it's a creature card, or {to}")
            }
            E::ReanimateAurasExileEot => "return the Aura cards from your graveyard to the battlefield attached to creatures; exile them at the next end step".into(),
            E::ReturnSameNameFromAllGraveyards { .. } => "each player returns the cards with its name from their graveyard to the battlefield".into(),
            E::ChooseGraveyardCreaturesEachMayReturn => "choose a creature card in an opponent's graveyard, they choose one in yours; you may return both to the battlefield".into(),
            // This, coming back.
            E::ReturnSelfTransformedTappedToOwner | E::ReturnSelfTransformedTapped => "return this to the battlefield tapped and transformed".into(),
            E::ReturnSelfTransformedAttached => "return this transformed, attached to a creature you control".into(),
            E::ReturnSelfAttachedToChoiceOf { filter, .. } => format!("return this to the battlefield attached to {} of a player's choice", with_article(&noun(filter))),
            E::ReturnSelfTappedWithCounters { kind, amount } => format!("return this to the battlefield tapped with {} on it", kind.counted(*amount)),
            E::ReturnSelfRetypedWithCounters { kind, amount, types, .. } => {
                let types: Vec<_> = types.iter().map(|t| format!("{t:?}")).collect();
                format!("return this to the battlefield with {} on it; it's a {}", kind.counted(*amount), types.join(" "))
            }
            E::ReturnSelfAtNextUpkeepTapped => "return this to the battlefield tapped at its owner's next upkeep".into(),
            E::MayExileSelfReturnNextUpkeepHaste => "you may exile this; it returns with haste at your next upkeep".into(),
            E::PersistUndyingReturn { kind } => format!("return this to the battlefield with {} on it", kind.counted(1)),
            E::ReturnVictimAndAttachSelf => "return that creature to the battlefield under your control and attach this to it".into(),
            E::ReturnDyingSubjectAttachmentsTo { host, .. } => format!("attach what was attached to it to {}", self.on(host)),
            // Things in exile.
            E::CoffinReturn => "return the exiled creature tapped, with its counters and Auras".into(),
            E::ExileHandThenReclaimLinked => "you may exile your hand face down; if you do, put the other cards exiled with this into your hand".into(),
            E::ExileRandomGraveyardCopyTapped { .. } => "exile a permanent card at random from a graveyard and create a tapped token copy of it; repeat if it's a land".into(),
            E::RevealImprintDeployCreature => "turn the exiled card face up; put it onto the battlefield if it's a creature card".into(),
            E::SearchTheCityReturn => "return an exiled card with its name; when none is left, sacrifice this and take an extra turn".into(),
            E::CastUpToNFromOpponentsExile { count } => format!("you may cast up to {} your opponents own from exile free", many(count, "one card", "cards")),
            E::MayCastFromExileFree { .. } => "you may cast one of those cards from exile free".into(),
            E::PutExiledCreatureOntoBattlefield { .. } => "put a creature card exiled with this onto the battlefield under your control; it's also a Nightmare".into(),
            E::ReturnFromExileWithCounter { counter } => format!("put a card you own with {} on it from exile into your hand", counter.counted(1)),
            E::ReturnSomeExiledWithSourceRestToBottom { count } => {
                format!("return {count} cards exiled with this to the battlefield or a hand, and put the rest on the bottom of their libraries")
            }
            E::RemoveTimeCountersFromSuspended { amount } => format!("remove {} from a suspended card you own", counters(&crate::card::CounterType::Time, amount)),
            E::TimeCountersOnEachPermanentAndSuspended { add, amount } => {
                let (verb, prep) = if *add { ("put", "on") } else { ("remove", "from") };
                format!("{verb} {} {prep} each permanent with one and each suspended card", crate::card::CounterType::Time.counted(*amount))
            }
            E::ExileSelfForetold => "exile this face down; it becomes foretold".into(),
            E::PhaseInHeldBySource => "what this phased out phases in".into(),
            E::RestartGame { .. } => "restart the game, leaving cards exiled with this in exile".into(),
            _ => self.sole_words_of_spells(),
        }
    }

    /// Spells cast, copied, countered or taxed.
    fn sole_words_of_spells(&self) -> String {
        use Effect as E;
        match self {
            E::NoteTypeForNextSpell => "note a creature type; your next creature spell of it this turn enters with an additional +1/+1 counter".into(),
            E::CastImmediateAnyManaType { .. } => "you may cast that card, spending mana of any type".into(),
            E::CastImmediatePayingExtra { extra, .. } => format!("you may cast {} by paying {} more", self.target_phrase(), extra.summary()),
            E::CopySpellForEachOtherLegalCreature { .. } | E::CopyForEachOtherTargetableCreature => "copy the spell for each other creature it could target".into(),
            E::CasterCopiesSpellForEachOtherMatchingTarget { filter, .. } => format!("its caster copies the spell for each other {} it could target", noun(filter)),
            E::CopySpellForEachOtherLegalTarget { .. } => "copy the spell for each other permanent or player it could target".into(),
            E::CopyForChosenOtherTargetableCreature => "choose another creature the spell could target and copy the spell for it".into(),
            E::CopySpellOntoAnotherOpponentsPermanent { .. } => "copy the spell for a permanent another opponent controls".into(),
            E::CopySpellAsOneOne { creature_type, .. } => format!("copy the spell; the copy is a 1/1 {creature_type:?}"),
            E::CopySpellUnlessPaid { mana_cost, .. } => format!("copy the spell unless its caster pays {}", mana_cost.summary()),
            E::CopyBackupAbilityOn { .. } => "copy the backup ability".into(),
            E::CopyLoyaltyAbilitiesOfChosenTypeThisTurn => "choose a planeswalker type; copy each loyalty ability of that type you activate this turn".into(),
            E::MayPayToCopyOntoOtherCreatures { per_copy } => format!("you may pay {} for each other creature the spell could target to copy it for that creature", per_copy.summary()),
            E::EachOtherPlayerMayCopy { .. } => "each other player may copy the spell".into(),
            E::ChooseNewTargetsForAnyNumber => "you may choose new targets for any number of other spells and abilities".into(),
            E::RevealTopGreatestMayChangeTargets => "each player reveals the top card of their library; the one with the greatest mana value may change the targets".into(),
            E::DoubleXOfSpell { .. } => "double the value of X".into(),
            E::AnyPlayerMayPayLifeToCounterThis { life } => format!("any player may pay {life} life to counter this"),
            E::OtherPlayerMayPayToCounter { .. } => "any other player may pay the spell's mana cost to counter it".into(),
            E::CounterAllAbilitiesOf { .. } => "counter all abilities your opponents control".into(),
            E::CounterAllOtherSpells => "counter all other spells".into(),
            E::CounterSpellExileMayPlayFree { .. } => "counter target spell and exile it; you may cast it free".into(),
            E::ExileSpellLinked { .. } => format!("exile {}", self.target_phrase()),
            E::ExileSpellOnResolveWithCounter { counter, .. } => format!("exile the spell with {} on it as it resolves", counter.counted(1)),
            E::MarkExileReturnOnResolve { .. } => "exile the spell as it resolves; it returns to your hand at the next end step".into(),
            E::PlotSpellOnResolve { .. } => "exile the spell as it resolves; it becomes plotted".into(),
            E::SuspendSpellOnResolve { time_counters, .. } => {
                format!("exile the spell with {} on it as it resolves; it gains suspend", crate::card::CounterType::Time.counted(u32::from(*time_counters)))
            }
            E::SpellGainsSunburst { .. } => "the spell gains sunburst".into(),
            E::SpellBecomesCreature { power, toughness, .. } => format!("the spell also becomes a {power}/{toughness} creature"),
            E::SpellweaverVolute { attach: true } => "attach this to an instant card in a graveyard".into(),
            E::SpellweaverVolute { attach: false } => "copy the enchanted card and cast the copy free; then exile the card and attach this to another".into(),
            E::SpellweaverCopy => "copy the other exiled card and cast the copy free".into(),
            E::EyeOfTheStorm { .. } => "exile the spell, then its caster casts a copy of each card exiled with this free".into(),
            E::KnowledgePool => "exile the spell; its caster may cast another spell exiled with this free".into(),
            E::PossibilityStorm => "exile the spell; its caster exiles from the top of their library until a card that shares a type, and may cast it free".into(),
            E::ExileEachTopFreePlayLesser => "each player exiles the top card of their library; you may play yours free this turn, and those of lesser mana value".into(),
            E::ExileTopMayCastFreeIfNonland { .. } => "that player exiles the top card of their library; you may cast it free".into(),
            E::ExileTopOfEachLibraryMayPlayForLife => "exile the top card of each library; you may play one this turn, paying life for its mana value".into(),
            E::EachPlayerMillsYouMayCastOne { count } => format!("each player mills {}; you may cast a spell from among each player's free", many(count, "a card", "cards")),
            E::GuessManaValueAboveElseCastFree { .. } | E::GuessManaValueAgainstValue { .. } => {
                "choose a card in your hand; an opponent guesses its mana value, and you may cast it free if they're wrong".into()
            }
            E::MayCastFromHandOrGraveyardForLife { filter } => format!("you may cast {} from your hand or graveyard by paying life equal to its mana value", a_card(&card_kind(filter))),
            E::MayCastPermanentFromHandFree { max_mv, .. } => {
                format!("you may cast a permanent spell with mana value {} or less from your hand free", outright(max_mv).unwrap_or_else(|| "X".into()))
            }
            E::RandomHandCardDeployOrCastFree { .. } => "that player reveals a card at random from hand and plays it free".into(),
            E::ExileFromHandTaxed { extra_cost, .. } => format!("look at a hand and exile a card from it; its owner may play it for {{{extra_cost}}} more"),
            E::EachOpponentExilesHandCardMayPlay { surcharge } => format!("each opponent exiles a card from their hand; they may play it for {{{surcharge}}} more"),
            // What your next spell gains.
            E::GrantNextCreatureSpellKeyword { keyword } => format!("your next creature spell this turn has {}", keyword.words()),
            E::GrantNextSpellDiscountThisTurn { amount } => format!("the next spell you cast this turn costs {} less", generic_cost(amount)),
            E::GrantNextMatchingSpellDiscountThisTurn { filter, amount } => format!("the next {} spell you cast this turn costs {{{amount}}} less", noun(filter)),
            E::GrantNextMatchingSpellFreeThisTurn { filter } => format!("the next {} spell you cast this turn is free", noun(filter)),
            E::FaceDownSpellsCostLessThisTurn { amount } => format!("face-down spells you cast this turn cost {{{amount}}} less"),
            E::NameSpellsCostLessThisTurn { amount } => format!("name a card; spells with that name cost {{{amount}}} less this turn"),
            E::GrantPlayFromTopPayLifeThisTurn => "you may play cards from the top of your library this turn, paying life for their mana value".into(),
            E::GrantCreatureSpellsFlashUntilYourNextTurn { .. } => "you may cast creature spells as though they had flash until your next turn".into(),
            E::GrantSorceriesAsFlash { .. } => "you may cast sorcery spells as though they had flash until your next turn".into(),
            E::GrantHarmonizeThisTurn { .. } => format!("{} gains harmonize until end of turn", self.target_phrase()),
            E::GrantMiracleReduced { reduce, .. } => format!("nonland cards in your hand have miracle for their cost less {{{reduce}}}"),
            E::NextInstantOrSorceryGainsStormThisTurn => "the next instant or sorcery spell you cast this turn has storm".into(),
            E::NextNoncreatureSpellHasAffinityForArtifacts => "the next noncreature spell you cast this turn has affinity for artifacts".into(),
            E::NextSpellHasAffinityForArtifacts => "the next spell you cast this turn has affinity for artifacts".into(),
            E::OnYourNextNamedSpellThisTurn { body } => then_say("when you next cast a spell with the chosen name this turn", body),
            E::PlayerCantCastMatchingDuringTheirNextTurn { filter, who } => {
                format!("{} can't cast {} spells during their next turn", self.doer(who).unwrap_or_else(|| "you".into()), noun(filter))
            }
            E::LoyaltyAbilitiesTwiceThisTurn => "you may activate loyalty abilities of planeswalkers you control twice this turn".into(),
            _ => self.sole_words_of_combat(),
        }
    }

    /// Attacks, blocks, damage and life.
    fn sole_words_of_combat(&self) -> String {
        use Effect as E;
        let eot = "until end of turn";
        match self {
            E::AttackElsewhereUntilYourNextTurn { opponents_only } => {
                format!("until your next turn, creatures {}attack each combat if able, and a player other than you", if *opponents_only { "your opponents control " } else { "" })
            }
            E::MustAttackPlayerThisCombat { .. } => "this attacks that player this combat if able".into(),
            E::AttackIfAbleDuringTheirNextTurn { .. } => "creatures target player controls attack during their next turn if able".into(),
            E::LureCreaturesToSourceNextTurn { to_you, .. } => {
                format!("creatures that player controls attack {} during their next turn if able", if *to_you { "you" } else { "this" })
            }
            E::CantAttackNextTurn { what } => format!("{} can't attack during its controller's next turn", self.on(what)),
            E::BlockUnblockedAttackersOfYou => "unblocked creatures attacking you become blocked by this".into(),
            E::ChooseBlocksThisCombat => "you choose which creatures block this combat and how".into(),
            E::ChooseRandomOpponentNotAttackedLastCombat => "choose an opponent at random that this didn't attack last combat; it attacks that player".into(),
            E::EnlistThen { then } => with_then("enlist".into(), then),
            E::OpponentWeakCreaturesCantBlockByYourCounters => "opponents' creatures with power up to the number of +1/+1 counters on your creatures can't block this turn".into(),
            E::OpponentsBlockWithAtMost { n } => format!("each opponent can't block with more than {n} creature{} this combat", if *n == 1 { "" } else { "s" }),
            E::SectorBlockLockThisTurn => "creatures can be blocked this turn only by creatures in the same sector".into(),
            E::ChooseSector { body } => then_say("choose a sector", body),
            E::RagingRiver => "defending players split their creatures without flying into left and right; you send each attacker to a side".into(),
            E::EnchantedPlayerPaysPerArtifactOrNoAttacks => "that player pays {1} for each artifact they control or can't attack this combat".into(),
            E::EachPlayerRollsSourceCantAttackHighest { sides } => format!("each player rolls a d{sides}; this can't attack the opponents who rolled highest"),
            E::TaxAttackersAtYouUntilYourNextTurn { amount } => format!("until your next turn, creatures can't attack you unless their controller pays {} for each", generic_cost(amount)),
            E::TaxAttackersUntilYourNextTurn { amount } => {
                format!("until your next turn, creatures can't attack you or planeswalkers you control unless their controller pays {} for each", generic_cost(amount))
            }
            E::TaxAttackersInLifeUntilYourNextTurn { amount } => {
                format!("until your next turn, creatures can't attack you or planeswalkers you control unless their controller pays {} for each", much(amount, "life"))
            }
            E::CreateTokenBlockingThat { definition } => format!("create {} token that's blocking that creature", with_article(&definition.name)),
            E::CopiesAttackEachOtherOpponent { .. } => "create a token copy of this attacking each other opponent".into(),
            E::SacrificeEnchantedForExtraCombat => "sacrifice the enchanted creature and attach this to another; if you do, untap your creatures and there is an additional combat phase".into(),
            E::PumpOtherAttackersOnSamePlayer { power, toughness } => format!(
                "other creatures you control attacking that player get +{}/+{} {eot}",
                outright(power).unwrap_or_else(|| "X".into()),
                outright(toughness).unwrap_or_else(|| "X".into())
            ),
            // Damage.
            E::DestroyBlockPairWeakerSide { attacker_side } => format!("destroy the {} creature if its power is less", if *attacker_side { "attacking" } else { "blocking" }),
            E::DamagedCreaturesDieThisTurn => "whenever a creature is dealt damage this turn, destroy it".into(),
            E::CreatureDeathsDrainToughnessThisTurn => "whenever a creature dies this turn, its controller loses life equal to its toughness".into(),
            E::DealDamageToPlayerOrPlaneswalker { amount, .. } => format!("deal {} to that player or a planeswalker they control", much(amount, "damage")),
            E::EachControlledCreatureDealsDamage { amount, to } => format!("each creature you control deals {} to {}", much(amount, "damage"), self.on(to)),
            E::OpponentChoosesTargetForDamage { amount } => format!("deal {} to any target of an opponent's choice", much(amount, "damage")),
            E::IfTriggerDamageNoncombat { body } => body.effect_short_text(),
            E::PreventAllDamageThisTurnWithCounters { target, .. } => {
                format!("prevent all damage that would be dealt to {} this turn; put a +1/+1 counter on it for each 1 prevented", self.on(target))
            }
            E::PreventCombatDamageToMatchingThisTurn { filter } => format!("prevent all combat damage that would be dealt to {} this turn", permanents(filter)),
            E::PreventNextDamageByTargetMintMites => format!("prevent the next combat damage {} would deal to players this combat; create that many Mite tokens", self.target_phrase()),
            E::RedirectDamageToThisThisTurn { to } => format!("damage that would be dealt to this {eot} is dealt to {} instead", self.on(to)),
            E::StaggerPlayerUntilYourNextTurn { .. } => "until your next turn, that player and their permanents are dealt double damage".into(),
            E::TripleCombatDamageToYourOpponentsUntilYourNextTurn { what } => format!("until your next turn, combat damage {} deals to your opponents is tripled", self.on(what)),
            E::YourRedSourcesDealExtraDamageThisTurn { amount } => format!("red sources you control deal {amount} more damage this turn"),
            E::NameCardThenNamedCreatureCombatDamageThisTurn { body } => {
                then_say("name a card; whenever a creature with that name deals combat damage to a player this turn", body)
            }
            E::DamageFloorThisTurn => "you can't lose the game this turn, and damage doesn't reduce your life below 1".into(),
            // Life.
            E::LoseAllButLifeRemembered { keep, .. } => format!("you lose all but {}", much(keep, "life")),
            E::NextLossThisTurnDraws { cards, life } => format!("the next time you would lose the game this turn, draw {cards} cards and your life total becomes {life} instead"),
            E::OtherChosenPlayerLosesLife { amount } => format!("the other chosen player loses {}", much(amount, "life")),
            E::PayLifeDraw { .. } => "you may pay any amount of life and draw that many cards".into(),
            E::RedistributeLifeTotals => "redistribute any number of players' life totals".into(),
            E::EachPlayerChoosesNumberHighestLoses { max, .. } => format!("each player secretly chooses a number up to {max}; the highest lose that much life"),
            E::EachOpponentWithoutLegendaryLoses => "each opponent without a legendary creature or planeswalker loses the game".into(),
            E::ExileTopGreatestManaValueTakesExtraTurn => "each player exiles the top card of their library; the one with the greatest mana value takes an extra turn".into(),
            _ => self.sole_words_of_permanents(),
        }
    }

    /// Counters, control, tokens, mana and what each player does.
    fn sole_words_of_permanents(&self) -> String {
        use Effect as E;
        let eot = "until end of turn";
        match self {
            // Counters.
            E::AddOneOfAChosenCounterToEach { filter } => format!("for each {}, you may add a counter of a kind already on it", noun(filter)),
            E::AddOrRemoveCounterOfEachKindOn { what } => format!("add or remove a counter of each kind on {}", self.on(what)),
            E::AddCountersForPowerOverBase { filter } => format!("put +1/+1 counters on each {} equal to its power above its base power", noun(filter)),
            E::AddMissingCounterKindFromYours { what } => format!("put a counter on {} of a kind it lacks and another permanent you control has", self.on(what)),
            E::AddRandomMissingCounter { what, .. } => format!("put a counter of a random kind it lacks on {}", self.on(what)),
            E::CounterOnMatchingOfEachColor { filter, kind, win_at } => {
                format!("for each color, put {} on {} of that color; put {win_at} this way and you win the game", kind.counted(1), with_article(&noun(filter)))
            }
            E::DoubleP1P1CountersFromYourCreatures => "remove any number of +1/+1 counters from creatures you control and put twice that many on this".into(),
            E::MoveAllCountersOfKind { from, to, kind } => {
                format!("move all {} counters from {} onto {}", kind.label().to_lowercase(), self.on(from), selector_words(to).unwrap_or_else(|| "this".into()))
            }
            E::GrantExtraCountersThisTurn { .. } => "permanents you control get an additional counter of each kind put on them this turn".into(),
            E::EachPlayerMayCounterForPeace { counters } => {
                format!("each player may put {} on a creature; their creatures can't attack you until your next turn", crate::card::CounterType::PlusOnePlusOne.counted(*counters))
            }
            E::EachPlayerMayCounterThenGoad { counters } => {
                format!("each player may put {} on a creature they control; goad those creatures", crate::card::CounterType::PlusOnePlusOne.counted(*counters))
            }
            E::RemoveCountersToCreateTokens { kind, definition } => {
                format!("remove any number of {} counters from this and create that many {} tokens", kind.label().to_lowercase(), definition.name)
            }
            E::ExileTokensCreatedBySourceForCounters { kind } => {
                format!("exile any number of tokens this created and put that many {} counters on this", kind.label().to_lowercase())
            }
            E::PumpPerStickerLetter { what } => format!("choose a letter; {} gets +1/+1 {eot} for each name sticker on it that begins with it", self.on(what)),
            E::Parade => format!("line up creatures you control; each gets +1/+1 {eot} for each before it"),
            // Control.
            E::GainControlWhileMonarch { what, .. } => format!("gain control of {} for as long as that player is the monarch", self.on(what)),
            E::GainControlWhileTriggerAuraAttached => "gain control of that permanent for as long as the Aura is attached to it".into(),
            E::EachPlayerGainsChosenFromRightNeighbor { filter } => format!("each player gains control of {} the player to their right controls", with_article(&noun(filter))),
            E::OwnersGainControlOfNontokens => "each player gains control of the nontoken permanents they own".into(),
            E::RotateNonlandPermanents => "choose left or right; each player gains control of the nonland permanents of the next player that way".into(),
            E::StealOpponentTokensThisTurn => "tokens created under an opponent's control this turn are created under yours instead".into(),
            E::TakeContestedLand => "that creature's controller gains control of a contested land of the player's and untaps it".into(),
            // Abilities, copies and types.
            E::GainKeywordsYourCreaturesHave { what, in_graveyard, .. } => {
                let who = if *in_graveyard { "creature cards in your graveyard have" } else { "creatures you control have" };
                format!("{} the keywords {who} {eot}", gain(&self.on(what)))
            }
            E::GainLandType { what, land_type, duration } => format!("{} becomes {} too{}", self.on(what), with_article(&format!("{land_type:?}")), duration.words()),
            E::BecomeCopyOfRandomCard { what, filter } => format!("{} becomes a copy of {} chosen at random", self.on(what), a_card(&card_kind(filter))),
            E::ExchangePower { duration, .. } => format!("exchange their powers{}", duration.words()),
            E::ExchangeTextBoxes { .. } => "exchange the text boxes of two creatures".into(),
            E::PlayerGainsProtectionFromChosenColor { .. } => format!("you gain protection from the color of your choice {eot}"),
            E::YourCreaturesUntargetableByOpponentsThisTurn => "creatures you control can't be the targets of your opponents' spells or abilities this turn".into(),
            E::StaticsUntilYourNextTurn { .. } => "until your next turn, an effect applies".into(),
            E::EndDayAndNight => "it stops being day or night".into(),
            // Tokens.
            E::CopyOnePerOpponentWithTotalStats => "choose a creature of each opponent's and create a token copy of one, with their total power and toughness".into(),
            E::DoubleTokensThisTurn { .. } => "twice as many tokens are created under your control this turn".into(),
            E::RandomMissingToken { .. } => "create a token at random that you don't already control".into(),
            E::ExileYourCreaturesForDragons { token } => format!("exile all creatures you control, then create that many {} tokens", token.name),
            E::ExileTokensSharingNameWith { .. } => "exile the tokens with its name".into(),
            E::GristPlusOne => "create an Insect token, then mill a card; put a loyalty counter on this and repeat if an Insect card was milled".into(),
            E::TreasurePerPairedManaValueInHand { max } => format!("reveal up to {max} nonland cards from your hand; create a Treasure for each that shares a mana value with another"),
            // Mana.
            E::AddManaKeptThisTurnOfColors { amount, colors, .. } => {
                let pips: Vec<_> = colors.iter().map(|c| format!("{{{c}}}")).collect();
                format!("add {} in any combination of {}; you keep it this turn", many(amount, "one mana", "mana"), pips.join(" and/or "))
            }
            E::AddManaKeptThisTurnAnyColors { amount, .. } => format!("add {} in any combination of colors, only for spells; you keep it this turn", much(amount, "mana")),
            E::AddRedUntilEndOfCombat { amount } => format!("add {} in {{R}}; you keep it until end of combat", much(amount, "mana")),
            E::AllLandsProduceChosenColorThisTurn { .. } => "lands tapped for mana this turn produce the chosen color instead".into(),
            E::TapLandsSharingProductionWith { .. } => "tap the lands that player controls that could produce mana of a type that land could".into(),
            E::CatchUpBasicLands { .. } => "each player with fewer lands than the leader searches for that many basic lands and puts them onto the battlefield".into(),
            // Hands.
            E::PutHandFaceDownAsConstructs => "put any number of cards from your hand onto the battlefield face down as 5/5 artifact creatures".into(),
            E::PutFromHandOrCommandZoneOntoBattlefield { filter, .. } => {
                format!("you may put {} from your hand or the command zone onto the battlefield", a_card(&card_kind(filter)))
            }
            E::NextDrawThisTurnBecomesImpulse { .. } => "the next time that player would draw a card this turn, they exile the top card of their library and may play it instead".into(),
            E::MayPickFromHand { body } => body.effect_short_text(),
            // Coins, dice and votes.
            E::FlipUntilLoss { per_win } => match per_win.effect_short_text() {
                said if said.is_empty() => "flip a coin until you lose a flip".into(),
                said => format!("flip a coin until you lose a flip; for each win, {said}"),
            },
            E::FlipUntilLossThenTokenCopies { .. } => "flip a coin until you lose a flip; create a hasty token copy of it for each win".into(),
            E::FlipCoinsChooseCount { max, per_win, per_loss, .. } => {
                format!("flip up to {max} coins; for each win, {}, and for each loss, {}", per_win.effect_short_text(), per_loss.effect_short_text())
            }
            E::CoinFlipEachCreatureDestroyOnTails { exclude_types } => {
                let but: Vec<_> = exclude_types.iter().map(|t| format!("{t:?}")).collect();
                format!("flip a coin for each creature that isn't a {}; destroy those that come up tails", but.join(" or "))
            }
            E::IgnoreAllButHighestRoll { .. } => "roll a die for each and ignore all but the highest roll".into(),
            E::RollAndStoreDice { sides, count, what } => format!("roll {} and store the results on {}", many(count, &format!("a d{sides}"), &format!("d{sides}s")), self.on(what)),
            E::SecretCouncilPermanentVoteMost { filter, .. } => format!("each player secretly votes for {}", with_article(&noun(filter))),
            E::SecretCouncilPlayerVote { per_vote, .. } => then_say("each player secretly votes for a player; for each vote", per_vote),
            E::WillOfTheCouncilOnCards { .. } => "each player votes for one of those cards; the ones with the most votes move".into(),
            E::EachOpponentChooses { options, .. } => {
                let labels: Vec<_> = options.iter().map(|o| o.label.to_lowercase()).collect();
                format!("each opponent chooses {}", labels.join(" or "))
            }
            _ => self.sole_words_of_players(),
        }
    }

    /// What players keep, give up or pay, and what waits.
    fn sole_words_of_players(&self) -> String {
        use Effect as E;
        match self {
            E::TriggersThisTurn { triggered } => triggered.iter().find_map(|t| {
                let said = then_say("you have an ability this turn", &t.effect);
                (!said.is_empty()).then_some(said)
            }).unwrap_or_default(),
            E::TriggersUntilYourNextTurn { triggered } => triggered.iter().find_map(|t| {
                let said = then_say("you have an ability until your next turn", &t.effect);
                (!said.is_empty()).then_some(said)
            }).unwrap_or_default(),
            E::OathCatchUp { body, .. } => then_say("that player chooses an opponent who has more than they do; if there is one", body),
            E::SacrificeSourceUnlessReturn { filter } => format!("sacrifice this unless you return {} you control to its owner's hand", with_article(&noun(filter))),
            E::SacrificeSourceUnlessSacrificeTotalPower { filter, total_power } => {
                format!("sacrifice this unless you sacrifice {} with total power {} or more", permanents(filter), outright(total_power).unwrap_or_else(|| "X".into()))
            }
            E::SacrificeSourceUnlessTapCreature => "sacrifice this unless you tap an untapped creature you control".into(),
            E::MayPayGenericUpTo { body, .. } => then_say("you may pay {X}; if you do", body),
            E::ChoosePerDistinctPower { chosen, other, filter, .. } => {
                let choose = format!("choose {} with different powers", permanents(filter));
                match chosen.effect_short_text() {
                    said if said.is_empty() => then_say(&format!("{choose}; the rest"), other).replacen("rest,", "rest:", 1),
                    said => format!("{choose}, {said}"),
                }
            }
            E::DelayUntil { body, .. } | E::DelayUntilWithCapture { body, .. } => then_say("later", body),
            E::EachPlayerDoes { body, .. } | E::ForEachOpponent { body } | E::OptionalTargets { body, .. } | E::AsSubjectsAbility(body) => body.effect_short_text(),
            E::ChooseModeNotLastCombat { modes } => format!("choose one of {} that wasn't chosen during your last combat", modes.len()),
            E::ChooseDistinctPlayers(bodies) => format!("choose {} different players; each gets something else", bodies.len()),
            E::ChoosePlayerWithLowestLifeThen { then } => then_say("the player with the lowest life total", then).replacen(',', ":", 1),
            E::ChooseStepToSkipThisTurn { who } => does(self.doer(who), "choose", "draw step, main phase or combat phase and skips it this turn"),
            E::RememberPermanentOnSource { .. } | E::RememberPlayerOnSource { .. } => "this remembers it".into(),
            E::AbandonThisScheme => "abandon this scheme".into(),
            E::SetSchemeInMotionAgain { .. } => "set that scheme in motion again".into(),
            E::NextSchemesSetInMotion { count } => format!("the next time you would set a scheme in motion, set {count} in motion instead"),
            E::AnyPlayerMaySacrificeToTopdeckSource { filter } => format!("any player may sacrifice {} to put this on top of its owner's library", with_article(&noun(filter))),
            E::EachPlayerChoosesToDestroy { filter, .. } => format!("each player chooses {}; destroy those chosen", with_article(&noun(filter))),
            E::ChooseOnePerPlayerDestroyRest { keep, of } => {
                format!("for each player, choose {} they control; destroy all other {}", with_article(&noun(keep)), permanents(of))
            }
            E::EachOpponentExilesOwnCreature => "each opponent exiles a creature they control".into(),
            E::EachOpponentSacrificesSharingTypeWith { .. } => "each opponent sacrifices a permanent that shares a card type with it".into(),
            E::EachPlayerChoosesOpponentPermanentExile { filter } => format!("each player may choose {} your opponents control; exile those chosen", with_article(&noun(filter))),
            E::EachPlayerDrawsDamageTheyDealtToSource => "each player draws cards equal to the damage their sources dealt to this this turn".into(),
            E::EachPlayerExilesChosenUntilSourceLeaves { filter, count } => {
                format!("each player exiles {} they control until this leaves the battlefield", many(count, &with_article(&noun(filter)), &permanents(filter)))
            }
            E::EachPlayerKeepsUpToPermanentsRestPhaseOut { keep } => format!("each player chooses up to {keep} permanents they control; the rest phase out"),
            E::EachPlayerMayDiscardThenTutorBasic => "each player may discard a card and search their library for a basic land card".into(),
            E::EachPlayerPutsHandCardOnTop { .. } => "each player puts a card from their hand on top of their library".into(),
            E::EachPlayerReturnsAMatchingPermanent { filter, opponents } => {
                format!("each {} returns {} they control to its owner's hand", if *opponents { "opponent" } else { "player" }, with_article(&noun(filter)))
            }
            E::EachPlayerRevealTopAllEnterIfAllCreatures => "each player reveals the top card of their library; if they're all creature cards, put them onto the battlefield".into(),
            E::EachPlayerSacrificesDownTo { filter, keep } => {
                format!("each player sacrifices all {} they control except for {}", permanents(filter), outright(keep).unwrap_or_else(|| "X".into()))
            }
            E::EachPlayerSacrificesUnlessDiscards => "each player sacrifices a permanent unless they discard a card".into(),
            E::PlayersWithMostSacrifice { filter, count } => {
                format!("each player who controls the most {} sacrifices {}", permanents(filter), outright(count).unwrap_or_else(|| "X".into()))
            }
            E::PlayerReturnsPermanentUnlessPaysLife { life, .. } => format!("that player returns a permanent they control to its owner's hand unless they pay {life} life"),
            E::PlayerTapsUntapped { filter, amount, .. } => {
                let (one, all) = (with_article(&noun(filter)), permanents(filter));
                format!("that player taps {}", many(amount, &format!("{one} they control"), &format!("{all} they control")))
            },
            E::UntapChosenPerCardInGraveyard { .. } => "that player untaps a permanent for each card in their graveyard".into(),
            E::ExileThenBranchByController { theirs, .. } => {
                format!("exile {}; if you controlled it, it returns tapped, otherwise {}", self.target_phrase(), theirs.effect_short_text())
            }
            E::ExileTopRepeatOnDuplicateNames { count, .. } => format!("that player exiles {} of their library; repeat if two share a name", top(count)),
            E::Fateseal { amount, .. } => format!("look at {} of target opponent's library; you may put any on the bottom", top(amount)),
            E::MayReturnSharingPermanentType { .. } => "you may return another permanent you control that shares a permanent type with it to its owner's hand".into(),
            E::ReturnCreaturesWithPowerGreaterThanHand { .. } => "that player returns creatures with power greater than their hand size to hand".into(),
            E::YouAndPlayerChooseTheirPermanentsToSacrifice { filter, .. } => {
                format!("you and that player each secretly choose {} they control; they sacrifice those", with_article(&noun(filter)))
            }
            // What only another effect's body holds.
            E::CounterAbilityAndStripSource { .. } => "counter target activated or triggered ability; its source loses all abilities".into(),
            E::EachPlayerNamesCard { .. } => "each player names a card".into(),
            E::EachPlayerRevealTopKeepIfNamed { .. } => "each player reveals the top card of their library: into hand if it's the named card, else into the graveyard".into(),
            E::ExileReturnAtOwnersNextEndStep { .. } => format!("exile {}; it returns at its owner's next end step", self.target_phrase()),
            E::SacrificeOthersThenReanimate => "each player sacrifices all other creatures, then returns the creature cards that were in their graveyard to the battlefield".into(),
            E::ExileAndReturnSelfWithSaddler { .. } => "exile this and a creature that saddled it, then return them to the battlefield".into(),
            E::PreventAllCombatDamageToPlayerThisCombat { who } => {
                format!("prevent all combat damage that would be dealt to {} this combat", self.doer(who).unwrap_or_else(|| "you".into()))
            }
            E::ExileAndReturnToOwnerTapped { what } => format!("exile {}, then return it to the battlefield tapped", self.on(what)),
            E::ExileTopUntilNonlandWithSource { .. } => "that player exiles from the top of their library until a nonland card".into(),
            E::ReturnToBattlefieldAttachedToPlayer { .. } => "return it to the battlefield attached to you".into(),
            E::PlayerMayCastFromHandFree { else_, .. } => match else_.effect_short_text() {
                said if said.is_empty() => "that player may cast a spell from their hand free".into(),
                said => format!("that player may cast a spell from their hand free; if they don't, {said}"),
            },
            E::RevealUntilCreatureAssimilate { .. } => "that player reveals until a creature card; it enters under your control as a Borg".into(),
            E::GrantNextMatchingSpellUndauntedThisTurn { filter } => format!("the next {} spell you cast this turn has undaunted", noun(filter)),
            E::ExchangeBasePowerPerpetually { .. } => "two target creatures perpetually exchange base power".into(),
            E::GainRandomMissingColor { what } => format!("{} becomes a random color it isn't", self.on(what)),
            E::GainRandomKeywords { what, among, count, duration, .. } => {
                let names: Vec<_> = among.iter().map(|k| k.words()).collect();
                format!("{} gains {count} of {} at random{}", self.on(what), names.join(", "), duration.words())
            }
            E::OfferRandomCopies(o) => format!("copy {} random {} card(s); you may play one of the copies free", o.count.max(1), card_kind(&o.filter)),
            E::ChooseAmongRandom { count, .. } => format!("choose one of {count} offers chosen at random"),
            E::HealInsteadOfDestroyedThisTurn { .. } => format!("the next time {} would be destroyed this turn, remove all damage from it instead", self.target_phrase()),
            E::RedirectSpellTargetToHost { .. } => "the spell targets the enchanted creature instead".into(),
            E::DrainMireCounters => "remove a mire counter from a land that has one".into(),
            E::CopySpellForEachOtherTarget { .. } => "copy the spell for each other target it could have".into(),
            E::SetSourceChosenNumber(n) => format!("its number becomes {n}"),
            E::BumpSourceChosenNumber => "its number goes up by one".into(),
            E::IncreaseSpeed => "your speed increases by 1".into(),
            E::EndMonarchy => "there is no monarch any more".into(),
            E::WarpWorld { .. } => "each player shuffles their permanents into their library and puts permanents from that many cards onto the battlefield".into(),
            _ => self.spell_words(),
        }
    }
}

/// "`when`; if you do, `then`", or `when` alone.
fn with_then(when: String, then: &Effect) -> String {
    match then.effect_short_text() {
        said if said.is_empty() => when,
        said => format!("{when}; if you do, {said}"),
    }
}
