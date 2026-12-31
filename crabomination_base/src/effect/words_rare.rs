//! The words of the effects few cards have; the common ones are in [`super::words`].

use super::words::{a_card, at_later, card_kind, does, if_you, many, much, outright, plural, put_where, selector_words, toll, with_article};
use super::*;

/// "creature cards", "cards".
pub(super) fn cards(filter: &SelectionRequirement) -> String {
    format!("{} cards", card_kind(filter).trim_end_matches("card").trim_end()).trim_start().to_string()
}

/// "creatures", "nonland permanents".
pub(super) fn permanents(filter: &SelectionRequirement) -> String {
    plural(&noun(filter))
}

pub(super) fn noun(filter: &SelectionRequirement) -> String {
    filter.target_noun().unwrap_or_else(|| "permanent".into()).replace(" you control", "")
}

/// "the top card", "the top 3 cards".
pub(super) fn top(count: &Value) -> String {
    match count {
        Value::Const(1) => "the top card".into(),
        n => outright(n).map_or_else(|| "the top cards".into(), |n| format!("the top {n} cards")),
    }
}

/// "`when`, `body`", or nothing for a body with no words.
pub(super) fn then_say(when: &str, body: &Effect) -> String {
    let said = body.effect_short_text();
    if said.is_empty() { said } else { format!("{when}, {said}") }
}

/// "half `of`, rounded up".
fn half(of: &str, rounded_up: bool) -> String {
    format!("half {of}, rounded {}", if rounded_up { "up" } else { "down" })
}

/// "its", "your", "target creature's".
fn whose(what: &str) -> String {
    match what {
        "it" => "its".into(),
        "you" => "your".into(),
        what => format!("{what}'s"),
    }
}

/// "`who` gains", "you gain", "the tokens gain".
pub(super) fn gain(who: &str) -> String {
    format!("{who} gain{}", if who == "you" || who == "the tokens" { "" } else { "s" })
}

/// "{2}", "{X}".
pub(super) fn generic_cost(amount: &Value) -> String {
    format!("{{{}}}", outright(amount).unwrap_or_else(|| "X".into()))
}

/// "look at the top 5 cards of your library; you may put a creature card into your hand".
fn look_words(look: &LookPick) -> String {
    let kind = look.pick_filter.as_ref().map(card_kind).unwrap_or_default();
    let which = match &look.take {
        Some(n) => many(n, &a_card(&kind), format!("{kind} cards").trim()),
        None => a_card(&kind),
    };
    let to = if look.to_battlefield { "onto the battlefield" } else { "into your hand" };
    let may = if look.optional { "you may put" } else { "put" };
    format!("look at {} of your library; {may} {which} {to}", top(&look.count))
}

impl Effect {
    /// What `what` names: the target in its filter's words, a group, or "it".
    pub(super) fn on(&self, what: &Selector) -> String {
        match what {
            Selector::Target(_) | Selector::TargetFiltered { .. } => match self.target_phrase() {
                t if t == "target" => "it".into(),
                t => t,
            },
            Selector::LastCreatedToken => "the token".into(),
            Selector::LastCreatedTokens => "the tokens".into(),
            what => selector_words(what).unwrap_or_else(|| "it".into()),
        }
    }

    pub(super) fn doer(&self, who: &PlayerRef) -> Option<String> {
        self.subject(&Selector::Player(who.clone()))
    }

    /// "your library", "target player's library".
    pub(super) fn whose(&self, who: &PlayerRef, zone: &str) -> String {
        match self.doer(who) {
            None => format!("your {zone}"),
            Some(who) => format!("{who}'s {zone}"),
        }
    }

    /// [`effect_short_text`](Self::effect_short_text)'s last arm. Nothing for bookkeeping and for what only its card says.
    pub(super) fn rare_text(&self) -> String {
        self.rare_words().replace("this this turn", "it this turn")
    }

    fn rare_words(&self) -> String {
        use Effect as E;
        let eot = " until end of turn";
        match self {
            // Moves between zones.
            E::MoveChosen { count, to, up_to, filter, .. } => {
                let kind = filter.as_ref().map(card_kind).unwrap_or_default();
                let which = many(count, &a_card(&kind), format!("{kind} cards").trim());
                format!("choose {}{which}{}", if *up_to { "up to " } else { "" }, put_where(to))
            }
            E::SacrificePermanent { what } | E::SacrificeSelected { what } => format!("sacrifice {}", self.on(what)),
            E::ExileWithSource { what } | E::ExileTaggedWithSource { what } | E::ExileLinked { what } => format!("exile {}", self.on(what)),
            E::ExileIfWouldDieThisTurn { what } => format!("if {} would die this turn, exile it instead", self.on(what)),
            E::ExileIfLeavesBattlefield { what } => format!("if {} would leave the battlefield, exile it instead", self.on(what)),
            E::ExileAtNextEndStep { what } => format!("exile {} at the next end step", self.on(what)),
            E::ToThoseStillThere { body, .. } => match **body {
                E::SacrificePermanent { .. } => "sacrifice them".into(),
                E::Destroy { .. } => "destroy them".into(),
                E::Exile { .. } => "exile them".into(),
                _ => "return them to their owners' hands".into(),
            },
            E::DestroyAtNextEndStep { what } => format!("destroy {} at the next end step", self.on(what)),
            E::ReturnToOwnersHandAtNextEndStep { what } => format!("return {} to its owner's hand at the next end step", self.on(what)),
            E::SacrificeAtNextUpkeep { what, .. } => format!("sacrifice {} at the next upkeep", self.on(what)),
            E::ExileSelfReturnTransformed | E::ExileSelfReturnTransformedToOwner => "exile this, then return it transformed".into(),
            E::ExileSelfReturnFrontFace => "exile this, then return it front face up".into(),
            E::ReturnSelfTapped => "return this to the battlefield tapped".into(),
            E::ReturnSelfAsEnchantment => "return this to the battlefield as an enchantment".into(),
            E::ReturnSelfAttachedTo { host } => format!("return this to the battlefield attached to {}", self.on(host)),
            E::ReturnSelfTransformedAttachedTo { host } => format!("return this transformed, attached to {}", self.on(host)),
            E::ReturnResolvingSpellToHand => "return this to its owner's hand".into(),
            E::ExileResolvingSpell => "exile this".into(),
            E::ExileSelfSuspended => "exile this with time counters on it".into(),
            E::PutResolvingSpellInLibraryFromTop(_) => "put this into its owner's library".into(),
            E::PutIntoLibraryBeneathTop { what, count } => {
                format!("put {} into its owner's library, {} from the top", self.on(what), outright(count).unwrap_or_else(|| "X".into()))
            }
            E::BottomInRandomOrder { .. } => "put the rest on the bottom in a random order".into(),
            E::OrderLibraryBottom { .. } => "put those cards on the bottom in any order".into(),
            E::ExileSameNameAsTarget { .. } | E::ExileAllCopiesOfTargetName { .. } => {
                "exile every card with that name from its owner's graveyard, hand and library".into()
            }
            E::ExileFromGraveyard { who, count, filter } => {
                does(self.doer(who), "exile", &format!("{} from their graveyard", many(count, &a_card(&card_kind(filter)), &cards(filter)))).replace("exile a card from their", "exile a card from your")
            }
            E::ExileHand { who } => format!("exile {}", self.whose(who, "hand")),
            E::ExileHandLinked { who } => format!("exile {} face down", self.whose(who, "hand")),
            E::ExileFromHandLinked { amount, .. } => format!("exile {} from your hand", many(amount, "a card", "cards")),
            E::ExileChosenFromHandOrGraveyard { filter, .. } => format!("exile {} from their hand or graveyard", a_card(&card_kind(filter))),
            E::ExileLibraryExceptBottom { who, .. } => format!("exile all but the bottom of {}", self.whose(who, "library")),
            E::PlayerExilesPermanents { who, count, filter } => {
                does(self.doer(who), "exile", &many(count, &with_article(&noun(filter)), &permanents(filter)))
            }
            E::PlayerReturnsPermanentsToHand { who, count, filter, .. } => {
                let what = many(count, &with_article(&noun(filter)), &permanents(filter));
                does(self.doer(who), "return", &format!("{what} to its owner's hand"))
            }
            E::PlayerChoosesFromGraveyard { who, filter, to } => {
                let verb = if matches!(to, ZoneDest::Exile) { "exile" } else { "return" };
                does(self.doer(who), verb, &format!("{} from their graveyard", a_card(&card_kind(filter))))
            }
            E::ReturnRandomFromGraveyard { filter, count, .. } => {
                format!("return {} at random from your graveyard to your hand", many(count, &a_card(&card_kind(filter)), &cards(filter)))
            }
            E::ReturnAllMatchingFromGraveyardToBattlefield { who, filter, .. } => {
                format!("return all {} from {} to the battlefield", cards(filter), self.whose(who, "graveyard"))
            }
            E::PutGraveyardCardOntoBattlefield { filter } => {
                format!("put {} from a graveyard onto the battlefield", a_card(&card_kind(filter)))
            }
            E::PutFromHandOrGraveyardOntoBattlefield { filter, .. } => {
                format!("put {} from your hand or graveyard onto the battlefield", a_card(&card_kind(filter)))
            }
            E::ReturnFromGraveyardOpponentChooses { filter, .. } => {
                format!("return {} of an opponent's choice from your graveyard to your hand", a_card(&card_kind(filter)))
            }
            E::ReturnGraveyardCreaturesUpToTotalManaValue { max_total, .. } => {
                let n = outright(max_total).unwrap_or_else(|| "X".into());
                format!("return creature cards with total mana value {n} or less from your graveyard to the battlefield")
            }
            E::MoveWithinTotalManaValue { filter, cap, .. } => {
                format!("return any number of {} with total mana value {} or less", cards(filter), outright(cap).unwrap_or_else(|| "X".into()))
            }
            E::ReturnExiledBySourceToBattlefield { .. } => "return the cards exiled with this to the battlefield".into(),
            E::ReturnLinkedExilesToHand { .. } => "return those exiled cards to hand".into(),
            E::PutOnLibraryFromHand { count, .. } => format!("put {} from your hand on top of your library", many(count, "a card", "cards")),
            E::PutCardFromHandOnTopOfLibrary { who } => does(self.subject(who), "put", "a card from their hand on top of their library").replace("put a card from their hand on top of their", "put a card from your hand on top of your"),
            E::PutCardsFromHandOnBottom { count, .. } => format!("put {} from your hand on the bottom of your library", many(count, "a card", "cards")),
            E::BottomHandThenDrawThatMany { .. } => "put your hand on the bottom of your library, then draw that many cards".into(),
            E::BottomChosenFromHandAndDraw { .. } => "put cards from a hand on the bottom of the library; their owner draws that many".into(),
            E::PutLandsFromHandOntoBattlefieldTapped { count } => {
                format!("you may put {} from your hand onto the battlefield tapped", many(count, "a land card", "land cards"))
            }
            E::EachPlayerMayPutPermanentFromHand { filter, .. } => {
                format!("each player may put {} from their hand onto the battlefield", a_card(&card_kind(filter)))
            }
            E::PutFaceDownOntoBattlefield { what, .. } => format!("put {} onto the battlefield face down", self.on(what)),
            E::PutAuraFromHandAttachedTo { host, .. } => format!("put an Aura card from your hand onto the battlefield attached to {}", self.on(host)),
            E::AttachAuraFromGraveyardTo { aura, .. } => format!("put {} onto the battlefield attached to a creature you control", self.on(aura)),

            // Libraries.
            E::ShuffleGraveyardIntoLibrary { who } => does(self.doer(who), "shuffle", "their graveyard into their library").replace("shuffle their graveyard into their", "shuffle your graveyard into your"),
            E::ShuffleHandAndGraveyardIntoLibrary { who } => {
                does(self.doer(who), "shuffle", "their hand and graveyard into their library").replace("shuffle their hand and graveyard into their", "shuffle your hand and graveyard into your")
            }
            E::ShuffleFilteredGraveyardIntoLibrary { filter, .. } => format!("shuffle all {} from a graveyard into its owner's library", cards(filter)),
            E::ShuffleGraveyardCardsIntoLibrary { max, filter, .. } => {
                format!("shuffle up to {} from a graveyard into the library", much(max, &cards(filter)))
            }
            E::ShuffleHandsDrawSame { .. } => "each player shuffles their hand into their library, then draws that many cards".into(),
            E::ShuffleAnyNumberFromHandThenDraw { .. } => "put any number of cards from your hand into your library, then draw that many".into(),
            E::MillHalf { who, rounded_up } => does(self.subject(who), "mill", &half("their library", *rounded_up)),
            E::MillThenToHandN { amount, filter, .. } => {
                format!("mill {}, then you may put {} from among them into your hand", many(amount, "a card", "cards"), a_card(&card_kind(filter)))
            }
            E::MillThenBranchByType { .. } => "mill a card; what follows goes by its type".into(),
            E::SearchPickedBy { filter, to, .. } => format!("search that library for {}{}", a_card(&card_kind(filter)), put_where(to)),
            E::SearchSameNameAs { to, .. } => format!("search your library for a card with the same name{}", put_where(to)),
            E::SearchSameNameToBattlefield { .. } => "search your library for a card with that name and put it onto the battlefield".into(),
            E::SearchOpponentLibraryForSameName { .. } => "search that player's library for a card with the same name and put it onto the battlefield under your control".into(),
            E::SearchSplitOpponentChooses { count, .. } => format!("search your library for {count} cards; an opponent chooses among them"),
            E::SearchSplitWithOpponent { count, filter, .. } => format!("search your library for up to {count} {}; an opponent chooses among them", cards(filter)),
            E::SearchAuraAttachToSource { .. } => "search for an Aura card and put it onto the battlefield attached to this".into(),
            E::SearchAttachToPlayer { filter, .. } => format!("search your library for {} and put it onto the battlefield attached to a player", a_card(&card_kind(filter))),
            E::SearchAndCastFree { filter, .. } => format!("search your library for {} and cast it without paying its mana cost", a_card(&card_kind(filter))),
            E::SearchExileLinked { filter, .. } => format!("search your library for {} and exile them", cards(filter)),
            E::NameCardThenExileFromZones { count, who, .. } => {
                format!("name a card; exile {}cards with that name from {}, hand and library", if *count < 20 { format!("up to {count} ") } else { "all ".into() }, self.whose(who, "graveyard"))
            }
            E::WishToHand { filter } | E::WishToHandOrFaceUpExile { filter } => {
                format!("put {} you own from outside the game into your hand", a_card(&card_kind(filter)))
            }
            E::ExileTopUntilNonland { who } => format!("exile the top of {} until a nonland card", self.whose(who, "library")),
            E::RevealTopTakeMatchingRestToGraveyard { count, filter, .. } => {
                format!("reveal {} of your library; {} go to your hand, the rest to your graveyard", top(count), cards(filter))
            }
            E::RevealTopNPutMatchingToBattlefield { count, filter, .. } => {
                format!("reveal {} of your library and put {} from among them onto the battlefield", top(count), cards(filter))
            }
            E::RevealTopDeployIfMatch { filter, .. } => {
                format!("reveal the top card of your library; put it onto the battlefield if it's {}", a_card(&card_kind(filter)))
            }
            E::RevealTopMayPutOntoBattlefield { filter, .. } => {
                format!("reveal the top card of the library; it may enter the battlefield if it's {}", a_card(&card_kind(filter)))
            }
            E::RevealTopLandToBattlefieldElseHand { .. } => "reveal the top card of your library: a land enters the battlefield, anything else goes to your hand".into(),
            E::RevealTopToHandLoseMv { .. } => "reveal the top card of your library and put it into your hand; life is lost equal to its mana value".into(),
            E::RevealTopMayCastOneFree { count, .. } => format!("reveal {} of your library; you may cast one without paying its mana cost", top(count)),
            E::RevealTopMayCastFreeKeepOnTop { .. } => "reveal the top card of your library; you may cast it without paying its mana cost".into(),
            E::RevealTopTakeOnePerType { count, .. } => format!("reveal {} of your library and take one card of each card type", top(count)),
            E::RevealTopOpponentBinsOne { count, .. } => format!("reveal the top {count} cards of your library; an opponent puts one into your graveyard"),
            E::RevealTopOpponentChoosesToHand { count, .. } => format!("reveal {} of your library; an opponent chooses one for your hand", top(count)),
            E::RevealTopChooseToGraveyard { reveal, .. } => format!("reveal {} of that library and choose what goes to the graveyard", top(reveal)),
            E::RevealTopMatchingToGraveyard { count, filter, .. } => format!("reveal {} of the library; {} go to the graveyard", top(count), cards(filter)),
            E::RevealTopPayOrTake { count, life, .. } => {
                format!("reveal {} of your library; each goes to your hand unless an opponent pays {}", top(count), much(life, "life"))
            }
            E::RevealUntilOneToBattlefieldRestBottom { filter, .. } => {
                format!("reveal from the top of your library until {}; put it onto the battlefield", a_card(&card_kind(filter)))
            }
            E::RevealUntilMatchingToBattlefield { count, filter, .. } => {
                let what = many(count, &a_card(&card_kind(filter)), &cards(filter));
                let them = if *count == Value::ONE { "it" } else { "them" };
                format!("reveal from the top of your library until {what}, and put {them} onto the battlefield")
            }
            E::RevealUntilLandsToBattlefield { count, .. } => {
                let them = if *count == Value::ONE { "it" } else { "them" };
                format!("reveal from the top of your library until {}, and put {them} onto the battlefield", many(count, "a land card", "land cards"))
            }
            E::RevealUntilNFound { count, find, to, .. } => {
                format!("reveal from the top of the library until {}{}", many(count, &a_card(&card_kind(find)), &cards(find)), put_where(to).replace(" it ", " them "))
            }
            E::RevealUntilNonlandThen { then, .. } => {
                then_say("reveal from the top of your library until a nonland card", then)
            }
            E::RevealUntilNonlandDamage { to } | E::RevealUntilNonlandDamageToHand { to } => {
                format!("reveal from the top of your library until a nonland card; deal damage equal to its mana value to {}", self.on(to))
            }
            E::RevealUntilMayCastFree { .. } => "reveal from the top of the library until a card that may be cast without paying its mana cost".into(),
            E::RevealUntilPutAttachedElseHand { filter, .. } => {
                format!("reveal from the top of your library until {}; put it onto the battlefield or into your hand", a_card(&card_kind(filter)))
            }
            E::LookTopExileOneMayPlay { count, .. } => format!("exile one of {} of the library; you may play it", top(count)),
            E::LookTopExileOneFaceDownMayPlay { count, .. } => format!("exile one of {} of that library face down; you may play it", top(count)),
            E::LookTopExileOneOfN { count, .. } => format!("look at {} of that library and exile one of them", top(count)),
            E::LookTopMayPayLifeToBin { .. } => "look at the top card of the library; you may put it into the graveyard".into(),
            E::LookTopMayBottomAllElse { count, .. } => format!("look at {} of the library; you may put them on the bottom", top(count)),
            E::LookTopKeepMatchingOnTop { count, filter, .. } => {
                format!("look at {} of your library; {} may stay on top", top(count), cards(filter))
            }
            E::LookTopMayDeployAttacking { count, filter, .. } => {
                format!("look at {} of your library; you may put {} from among them onto the battlefield attacking", top(count), a_card(&card_kind(filter)))
            }
            E::FactOrFiction { count, you_split, .. } => {
                let (splits, takes) = if *you_split { ("you separate", "an opponent chooses") } else { ("an opponent separates", "you choose") };
                format!("{splits} {} of your library into two piles; {takes} the one for your hand", top(count))
            }
            E::SeparateIntoPiles { .. } => "separate them into two piles, one to be chosen".into(),
            E::ExileTopFaceDownGrantPlay { library, .. } => format!("exile the top card of {} face down; you may play it", self.whose(library, "library")),
            E::ShuffleExiledPile => "shuffle the exiled pile".into(),
            E::AnteTopOfLibrary { who, .. } => does(self.doer(who), "ante", "the top card of their library").replace("ante the top card of their", "ante the top card of your"),

            // Hands.
            E::RevealHand { who } => does(self.doer(who), "reveal", "their hand").replace("reveal their", "reveal your"),
            E::DiscardUnlessKind { count, instead, .. } => {
                format!("discard {} unless you discard {}", many(count, "a card", "cards"), a_card(&card_kind(instead)))
            }
            E::DiscardChosenFromRevealed { reveal, .. } => {
                format!("reveal {} from hand; one you choose is discarded", many(reveal, "a card", "cards"))
            }
            E::DiscardHalf { who, rounded_up } => does(self.subject(who), "discard", &half("the cards in hand", *rounded_up)),
            E::DiscardThese { exile: true, .. } => "exile that card".into(),
            E::DiscardThese { .. } => "discard that card".into(),
            E::DiscardOneOfDrawn { .. } => "discard one of the cards drawn".into(),
            E::RevealHandDiscardAllMatching { filter, .. } => format!("reveal that hand and discard all {}", cards(filter)),
            E::RevealAnyNumberFromHand { filter, then } => then_say(&format!("reveal any number of {} from your hand", cards(filter)), then),
            E::ChooseFromHandToTopOfLibrary { count, .. } => {
                format!("choose {} from that hand to go on top of the library", many(count, "a card", "cards"))
            }
            E::LookAtHandCastFree { .. } => "look at that hand; you may cast a spell from it without paying its mana cost".into(),
            E::MayPickFromHand { body } => match body.effect_short_text() {
                said if said.is_empty() || said.starts_with("look at") => said,
                said => format!("look at that hand, {said}"),
            },
            E::EachPlayerDrawsUpToElseGainsLife { max, .. } => format!("each player may draw up to {max} cards"),
            E::ManifestFromHand { count, .. } => format!("manifest {} from hand", many(count, "a card", "cards")),
            E::Learn { .. } => "learn".into(),
            E::SetNoMaxHandSize { who } => match self.subject(who) {
                None => "you have no maximum hand size".into(),
                Some(who) => format!("{who} has no maximum hand size"),
            },

            // Casting and playing.
            E::CopySpellMayChooseTargets { what, count } => match count {
                Value::Const(1) => format!("copy {}; you may choose new targets for the copy", self.on(what)),
                n => format!("copy {} {} times; you may choose new targets for the copies", self.on(what), outright(n).unwrap_or_else(|| "X".into())),
            },
            E::CopySpellNotLegendary { what, .. } | E::CopySpellNonLegendary { what } => format!("copy {}; the copy isn't legendary", self.on(what)),
            E::CopySpellForPlayer { what, .. } => format!("{} controller copies it", whose(&self.on(what))),
            E::MayCopyThisSpell { who, .. } => format!("{} may copy this spell", self.doer(who).unwrap_or_else(|| "you".into())),
            E::CopyNextInstantSorceryThisTurn { .. } => "copy the next instant or sorcery spell you cast this turn".into(),
            E::CopyCardAndCastFree { what } => format!("copy {}; you may cast the copy without paying its mana cost", self.on(what)),
            E::CopyCardMayCast { what } => format!("copy {}; you may cast the copy", self.on(what)),
            E::CastRandomCopyFree { .. } => "cast a copy of a random card without paying its mana cost".into(),
            E::CastExiledFree { .. } => "you may cast the exiled cards without paying their mana costs".into(),
            E::MayCastExiledWithSource { .. } => "you may cast a card exiled with this without paying its mana cost".into(),
            E::CastFromGraveyardsThisTurn { filter, any_graveyard, .. } => {
                format!("you may cast {} from {} this turn", cards(filter).replace(" cards", " spells"), if *any_graveyard { "any graveyard" } else { "your graveyard" })
            }
            E::CastOneFromGraveyardThisTurn { filter, .. } => {
                format!("you may cast a {} from that player's graveyard this turn", cards(filter).replace(" cards", " spell"))
            }
            E::PlayFromGraveyardThisTurn => "you may play lands and cast spells from your graveyard this turn".into(),
            E::ExileYourGraveyardBoundThisTurn => "cards that would go to your graveyard this turn are exiled instead".into(),
            E::GrantSpellsFlashThisTurn { .. } => "you may cast spells this turn as though they had flash".into(),
            E::GrantMayPlayForLife { what, .. } => format!("you may play {}, paying life for its mana cost", self.on(what)),
            E::GrantSuspend { what, time_counters } => format!("exile {} with {time_counters} time counters on it; it gains suspend", self.on(what)),
            E::GrantSuspendManaValueCounters { what } => format!("{} gets time counters equal to its mana value and gains suspend", self.on(what)),
            E::GrantMiracle { what, cost } => format!("{} has miracle {}", self.on(what), cost.summary()),
            E::GrantExtraLandPlay { count, .. } => format!("you may play {} this turn", many(count, "an additional land", "additional lands")),
            E::ChangeSpellTarget { what } => format!("change the target of {}", self.on(what)),
            E::ChangeSpellTargetAmong { what, among } => format!("change the target of {} to another {}", self.on(what), noun(among)),
            E::ChangeTargetsOfSpell { what } => format!("you may change the targets of {}", self.on(what)),
            E::ChooseNewTargetsForSpell { what } => format!("you may choose new targets for {}", self.on(what)),
            E::RedirectSpellTargetToSelf { what } => format!("change a target of {} to this", self.on(what)),
            E::CounterAbilityAndDestroySource { .. } => "counter target ability and destroy its source".into(),
            E::CounterSpellExileSameNamed { .. } => "counter target spell and exile every card with its name".into(),
            E::NextSpellCantBeCountered { .. } => "the next spell you cast this turn can't be countered".into(),
            E::SilencePlayersThisTurn { who } => match self.doer(who) {
                None => "you can't cast spells this turn".into(),
                Some(who) => format!("{who} can't cast spells this turn"),
            },
            E::PlayerCantCastMatchingThisTurn { who, filter } => {
                let spells = format!("{} spells", card_kind(filter));
                format!("{} can't cast {} this turn", self.doer(who).unwrap_or_else(|| "you".into()), spells.trim())
            }
            E::CantCastNoncreatureThisTurn { who } => format!("{} can't cast noncreature spells this turn", self.subject(who).unwrap_or_else(|| "you".into())),
            E::PlayerCantPlayLandsThisTurn { player } => format!("{} can't play lands this turn", self.doer(player).unwrap_or_else(|| "you".into())),
            E::SpellsCostLessThisTurn { filter, amount } => {
                format!("{} spells you cast this turn cost {{{amount}}} less", card_kind(filter)).trim_start().to_string()
            }
            E::SpellsCostLessThisTurnByValue { filter, .. } => {
                format!("{} spells you cast this turn cost less", card_kind(filter)).trim_start().to_string()
            }
            E::SpellDiscountUntilYourNextTurn { amount, filter, .. } => {
                format!("{} spells you cast until your next turn cost {{{amount}}} less", card_kind(filter)).trim_start().to_string()
            }
            E::SpellEntersWithCounters { kind, amount, .. } => {
                let n = many(amount, "an additional counter", &format!("additional {} counters", kind.label().to_lowercase()));
                format!("it enters with {}", if *amount == Value::ONE { format!("an additional {} counter", kind.label().to_lowercase()) } else { n })
            }
            E::SpellGainsKeyword { what, keyword } => format!("{} gains {}", self.on(what), keyword.words()),
            E::GrantKeywordsToSpell { what, keywords } => {
                let words: Vec<String> = keywords.iter().map(|k| k.words()).collect();
                format!("{} gains {}", self.on(what), words.join(" and "))
            }
            E::SpellGainsTrigger { what, .. } => format!("{} gains a triggered ability", self.on(what)),
            E::SpellBecomesChosenColor { what, colorless } => {
                format!("{} becomes {}", self.on(what), if *colorless { "colorless" } else { "the color of your choice" })
            }
            E::OnYourNextSpellCastThisTurn { body } => then_say("when you next cast a spell this turn", body),
            E::OnYourNextSpellOfTypeThisTurn { card_type, body } => {
                then_say(&format!("when you next cast {} spell this turn", with_article(&format!("{card_type:?}").to_lowercase())), body)
            }
            E::OnEachSpellCastThisTurn { body } => then_say("whenever you cast a spell this turn", body),
            E::Cipher => "you may encode this on a creature you control".into(),

            // Combat.
            E::MatchingCantBlockThisTurn { filter, .. } => format!("{} can't block this turn", permanents(filter)),
            E::CantAttackThisTurn { what } => format!("{} can't attack this turn", self.on(what)),
            E::MustBlockTarget { attacker, .. } => format!("a creature blocks {} this turn if able", self.on(attacker)),
            E::MustBlockSource { what, .. } => format!("{} blocks this turn if able", self.on(what)),
            E::AttackIfAbleThisTurn { .. } => "their creatures attack this turn if able".into(),
            E::MustAttackPlayerFor { attacker, .. } => format!("{} attacks that player each combat if able", self.on(attacker)),
            E::BecomeBlocked { what } => format!("{} becomes blocked", self.on(what)),
            E::ReselectAttackTarget { what, .. } => format!("reselect what {} is attacking", self.on(what)),
            E::JoinCombatAttacking { what } | E::JoinCombatAttackingUntapped { what, .. } | E::JoinCombatAttackingPlayer { what, .. } => {
                let what = self.on(what);
                format!("{what} {} attacking", if what == "the tokens" { "are" } else { "is" })
            }
            E::AssignsNoCombatDamageThisTurn { what } => format!("{} assigns no combat damage this turn", self.on(what)),
            E::MayDealPowerThenNoCombatDamage { to, .. } => {
                format!("it may deal damage equal to its power to {} instead of its combat damage", self.on(to))
            }
            E::CantAttackYouDuringTheirNextTurn { who } => {
                format!("{} can't attack you during their next turn", self.doer(who).unwrap_or_else(|| "that player".into()))
            }
            E::AdditionalCombatPhaseAfterMain { .. } => "there is an additional combat phase followed by an additional main phase".into(),
            E::AdditionalCombatPhaseOnly { count } => format!("after this main phase, there is {}", many(count, "an additional combat phase", "additional combat phases")),
            E::AdditionalUpkeepStep { count } => format!("there is {}", many(count, "an additional upkeep step", "additional upkeep steps")),
            E::AdditionalBeginningPhase { .. } => "there is an additional beginning phase".into(),
            E::SkipNextCombatPhase { who, .. } => does(self.doer(who), "skip", "their next combat phase").replace("skip their", "skip your"),
            E::SkipCombatPhasesOfNextTurn { who } => does(self.doer(who), "skip", "the combat phases of their next turn").replace("skip the combat phases of their", "skip the combat phases of your"),
            E::AtTheAddedCombat { body } => then_say("at the beginning of that combat", body),
            E::OnMatchingAttacksThisTurn { filter, body } => then_say(&format!("whenever {} attacks this turn", with_article(&noun(filter))), body),
            E::OnAttackedUntilYourNextTurn { body, .. } => then_say("until your next turn, whenever a creature attacks you", body),
            E::CreaturesYouControlDealingCombatDamageThisTurn { body, .. } | E::MatchingCreaturesDealingCombatDamageBatchThisTurn { body, .. } => {
                then_say("whenever a creature you control deals combat damage to a player this turn", body)
            }
            E::WhenTargetDealsCombatDamageToPlayerThisTurn { body, .. } => then_say("when it deals combat damage to a player this turn", body),
            E::WhenTargetAttacksUnblockedThisTurn { body, .. } => then_say("when it attacks and isn't blocked this turn", body),

            // Damage and its prevention.
            E::DamageCantBePrevented { body } => {
                let said = body.effect_short_text();
                if said.is_empty() { said } else { format!("{said} (it can't be prevented)") }
            }
            E::DamageCantBePreventedThisTurn => "damage can't be prevented this turn".into(),
            E::PreventAllDamageThisTurn { target, .. } => format!("prevent all damage to {} this turn", self.on(target)),
            E::PreventAllCombatDamageThisTurn => "prevent all combat damage this turn".into(),
            E::PreventCombatDamageByTargetThisTurn { target } => format!("prevent all combat damage {} would deal this turn", self.on(target)),
            E::PreventCombatDamageToTargetThisTurn { target } => format!("prevent all combat damage to {} this turn", self.on(target)),
            E::PreventAllCombatDamageInvolving { target, .. } => format!("prevent all combat damage to and by {} this turn", self.on(target)),
            E::PreventAllCombatDamageByMatchingThisTurn { filter } => format!("prevent all combat damage {} would deal this turn", permanents(filter)),
            E::PreventCombatDamageExceptDealtBy { except } => format!("prevent all combat damage this turn except by {}", permanents(except)),
            E::PreventAllCombatDamageToPlayerThisTurn { who } => format!("prevent all combat damage to {} this turn", self.doer(who).unwrap_or_else(|| "you".into())),
            E::PreventAllDamageToPlayerThisTurn { who } => format!("prevent all damage to {} this turn", self.doer(who).unwrap_or_else(|| "you".into())),
            E::PreventAllDamageFromTargetThisTurn { what, .. } => format!("prevent the damage {} would deal this turn", self.on(what)),
            E::PreventDamageToAndByUntilYourNextTurn { target } => format!("until your next turn, prevent all damage to and by {}", self.on(target)),
            E::PreventNextDamageWithCounters { target, amount, .. } => {
                format!("prevent the next {} to {} this turn, with a counter for each", much(amount, "damage"), self.on(target))
            }
            E::RedirectNextDamage { target, to, amount } => {
                format!("the next {} to {} this turn is dealt to {} instead", much(amount, "damage"), self.on(target), selector_words(to).unwrap_or_else(|| "another".into()))
            }
            E::RedirectYourDamageToChosen { .. } => "all damage to you and your permanents this turn is dealt to one you choose instead".into(),
            E::DoubleYourSourcesDamageThisTurn => "your sources deal double damage this turn".into(),
            E::ShieldYouThisTurn { from_flying: true, .. } => "prevent all damage creatures with flying would deal to you this turn".into(),
            E::RadianceDamage { subject, amount } => {
                format!("deal {} to {} and each other creature that shares a color with it", much(amount, "damage"), self.on(subject))
            }
            E::SameNameDamage { subject, amount } => {
                format!("deal {} to {} and each other creature with its name", much(amount, "damage"), self.on(subject))
            }
            E::DealDamageToEachPlayerPerPermanent { filter, .. } => format!("deal damage to each player equal to the number of {} they control", permanents(filter)),
            E::WheneverDealtDamageThisTurn { body, .. } => then_say("whenever it is dealt damage this turn", body),

            // Control, copies, characteristics.
            E::GainControlWhileYouControlSource { what } => format!("gain control of {} for as long as you control this", self.on(what)),
            E::GainControlWhileSourceRemains { what } => format!("gain control of {} for as long as this remains on the battlefield", self.on(what)),
            E::GainControlWhileSourceAttached => "gain control of what this is attached to".into(),
            E::OwnersGainControlOf { filter } => format!("each player gains control of the {} they own", permanents(filter)),
            E::ExchangeOwnership { .. } => "exchange ownership of them".into(),
            E::BecomeCopyOf { what, source, .. } => format!("{} becomes a copy of {}", selector_words(what).unwrap_or_else(|| "it".into()), self.on(source)),
            E::BecomeCopyOfFor { what, source, duration, .. } => {
                format!("{} becomes a copy of {}{}", selector_words(what).unwrap_or_else(|| "it".into()), self.on(source), duration.words())
            }
            E::CreateTokenCopiesHasteSac { source, count, .. } => {
                format!("create {} of {} with haste, gone at the next end step", many(count, "a token copy", "token copies"), self.on(source))
            }
            E::TokenCopyTappedAttacking { source } | E::TokenCopyAttackingUntilEndOfCombat { source, .. } => {
                format!("create a tapped and attacking token copy of {}", self.on(source))
            }
            E::LoseKeyword { what, keyword, duration } => format!("{} loses {}{}", self.on(what), keyword.words(), duration.words()),
            E::GrantProtectionFromChosenColor { what, duration } => {
                format!("{} protection from the color of your choice{}", gain(&self.on(what)), duration.words())
            }
            E::GainProtectionFromPlayer { what, from, duration } => format!(
                "{} protection from {}{}",
                gain(&self.on(what)),
                self.doer(from).unwrap_or_else(|| "you".into()),
                duration.words()
            ),
            E::BecomeChosenColor { what, duration } => format!("{} becomes the color of your choice{}", self.on(what), duration.words()),
            E::BecomeChosenColors { what, duration } => format!("{} becomes the color or colors of your choice{}", self.on(what), duration.words()),
            E::BecomeChosenCreatureType { what, duration, .. } => {
                format!("{} becomes the creature type of your choice{}", self.on(what), duration.words())
            }
            E::BecomeLegendary { what, duration } => format!("{} becomes legendary{}", self.on(what), duration.words()),
            E::BecomeTreasure { what, .. } => format!("{} becomes a Treasure", self.on(what)),
            E::BecomeNamed { what, .. } => format!("{} changes its name", self.on(what)),
            E::AddCardTypeIndefinitely { what, card_type, until_eot } => format!(
                "{} becomes {} in addition to its other types{}",
                self.on(what),
                with_article(&format!("{card_type:?}").to_lowercase()),
                if *until_eot { eot } else { "" }
            ),
            E::LoseCardTypeUntilEot { what, card_type } => {
                format!("{} isn't {}{eot}", self.on(what), with_article(&format!("{card_type:?}").to_lowercase()))
            }
            E::ChangeSupertype { what, supertype, gain, duration } => format!(
                "{} {} {}{}",
                self.on(what),
                if *gain { "becomes" } else { "is no longer" },
                format!("{supertype:?}").to_lowercase(),
                duration.words()
            ),
            E::SwitchPowerToughness { what, duration } => format!("switch {} power and toughness{}", whose(&self.on(what)), duration.words()),
            E::ReplaceColorWord { what, .. } => format!("change one color word on {} to another", self.on(what)),
            E::ReplaceBasicLandType { what, .. } => format!("change one basic land type on {} to another", self.on(what)),
            E::LandsBecomeChosenBasicType { what, duration, .. } => {
                format!("{} becomes the basic land type of your choice{}", self.on(what), duration.words())
            }
            E::GainAllBasicLandTypes { what, duration } => format!("{} is every basic land type{}", self.on(what), duration.words()),
            E::GainAllActivatedAbilitiesOf { what, .. } => format!("this gains the activated abilities of {}", self.on(what)),
            E::GrantTriggeredAbility { what, trigger, duration } => {
                let said = trigger.effect.effect_short_text();
                let what = self.on(what);
                if said.is_empty() { format!("{what} gains a triggered ability{}", duration.words()) } else { format!("{what} gains a trigger ({said}){}", duration.words()) }
            }
            E::GrantTriggeredAbilityThisTurnToMatching { filter, .. } => format!("{} gain a triggered ability this turn", permanents(filter)),
            E::GrantActivatedAbilityToMatching { filter, .. } => format!("{} gain an activated ability{eot}", permanents(filter)),
            E::GrantChosenTypeLandwalk { what, duration } => format!("{} gains landwalk of the chosen type{}", self.on(what), duration.words()),
            E::GrantDamageDeniesRegenerationThisTurn { what } => format!("creatures {} damages this turn can't be regenerated", self.on(what)),
            E::ShareKeywordsAmongYourCreatures { .. } => "your creatures share their keywords until end of turn".into(),
            E::PlayerHexproofThisTurn { who } => format!("{} hexproof this turn", self.subject(who).map_or_else(|| "you gain".into(), |w| format!("{w} gains"))),
            E::PlayerProtectionUntilNextTurn { who } => {
                format!("{} protection from everything until your next turn", self.doer(who).map_or_else(|| "you have".into(), |w| format!("{w} has")))
            }
            E::LockActivatedAbilitiesThisTurn { what } => format!("{} activated abilities can't be activated this turn", whose(&self.on(what))),
            E::Unattach { what } => format!("unattach {}", self.on(what)),
            E::ReattachAura { what, .. } => format!("attach {} to another permanent it can enchant", self.on(what)),
            E::ClearSuspected { what } => format!("{} is no longer suspected", self.on(what)),
            E::Harness { what } => format!("harness {}", self.on(what)),
            E::Airbend { what } => format!("airbend {}", self.on(what)),
            E::Assimilate { what } => format!("assimilate {}", self.on(what)),

            // Tapping.
            E::TapAnyNumberThen { filter, body } => then_say(&format!("tap any number of {} you control", permanents(filter)), body),
            E::TapAnyNumberThenDraw { filter } => format!("tap any number of {} you control and draw a card for each", permanents(filter)),
            E::TapAnyNumberThenPumpPerTapped { filter, .. } => format!("tap any number of {} you control for a bonus each", permanents(filter)),
            E::TapUpToValue { count, filter, .. } => format!("tap up to {}", much(count, &permanents(filter))),
            E::TapAndHoldWhileSourceTapped { what } => {
                format!("tap {}; it doesn't untap for as long as this is tapped", self.on(what))
            }
            E::SwapTappedState { what } => format!("tap {} if untapped and untap it if tapped", self.on(what)),
            E::SkipPlayerUntapStep { player } => does(self.doer(player), "skip", "their next untap step").replace("skip their", "skip your"),
            E::LandsDontUntapNextUntapStep { who } => format!("lands {} controls don't untap during their next untap step", self.subject(who).unwrap_or_else(|| "that player".into())),
            E::CreaturesDontUntapNextUntapStep { who } => format!("creatures {} controls don't untap during their next untap step", self.subject(who).unwrap_or_else(|| "that player".into())),

            // Counters.
            E::RemoveAllCounters { what } => format!("remove all counters from {}", self.on(what)),
            E::RemoveCountersUpTo { what, amount, .. } => format!("remove up to {} from {}", much(amount, "counters"), self.on(what)),
            E::RemoveKeywordCounter { what, keyword, .. } => format!("remove a {} counter from {}", keyword.words(), self.on(what)),
            E::RemoveAnyCounterFromAmongThen { filter, then } => {
                if_you(&format!("remove a counter from {} you control", with_article(&noun(filter))), then)
            }
            E::RemoveAllPlayerCounters { who } => does(self.doer(who), "lose", "all counters"),
            E::MoveAnyNumberOfCounters { from, .. } => format!("move any number of counters from {} onto another", self.on(from)),
            E::MoveAllCounters { from, .. } => format!("move all counters from {} onto another", self.on(from)),
            E::PutCountersOf { to, .. } | E::CopyCountersOnto { to, .. } => format!("put its counters on {}", self.on(to)),
            E::DistributeCountersAmong { total, counter, what } => {
                let n = outright(total).unwrap_or_else(|| "X".into());
                format!("distribute {n} {} counters among {}", counter.label().to_lowercase(), self.on(what).replace("each ", "any number of "))
            }
            E::AddCounterOfTriggerKind { what, .. } | E::AddCounterOfPresentKind { what } => format!("put another counter of that kind on {}", self.on(what)),
            E::AddCounterOfEachKindOn { what } => format!("put another counter of each kind {} has on it", self.on(what)),
            E::Blight { n } => format!("blight {}", outright(n).unwrap_or_else(|| "X".into())),
            E::EmpowerJace { count, .. } => format!("empower Jace {}", outright(count).unwrap_or_else(|| "X".into())),

            // Sacrifices.
            E::SacrificeAllMatching { who, filter } => does(self.subject(who), "sacrifice", &format!("all {}", permanents(filter))),
            E::SacrificeGreatestMV { who, filter, by_power, .. } => {
                let most = if *by_power { "power" } else { "mana value" };
                does(self.subject(who), "sacrifice", &format!("{} with the greatest {most}", with_article(&noun(filter))))
            }
            E::SacrificeHalf { who, filter, rounded_up } => {
                does(self.subject(who), "sacrifice", &half(&format!("the {}", permanents(filter)), *rounded_up))
            }
            E::SacrificeAllButN { who, keep, filter } => {
                does(self.subject(who), "sacrifice", &format!("all but {}", much(keep, &permanents(filter))))
            }
            E::SacrificeAllButOnePerType { who, .. } => does(self.subject(who), "sacrifice", "all but one permanent of each type"),
            E::SacrificeAllButOnePerTypeYouChoose { .. } => "for each player, choose one permanent of each type; they sacrifice the rest".into(),
            E::SacrificeOneOfEach { who, filters } => {
                let kinds: Vec<String> = filters.iter().map(|f| with_article(&noun(f))).collect();
                does(self.subject(who), "sacrifice", &kinds.join(" and "))
            }
            E::EachPlayerKeepsNSacrificesRest { keep, destroy, .. } => {
                let n = outright(keep).unwrap_or_else(|| "X".into());
                format!("each player keeps {n} permanents; {} the rest", if *destroy { "destroy" } else { "they sacrifice" })
            }
            E::EachPlayerKeepsOneSacrificeRest { filter, destroy, bounce, .. } => {
                let rest = match (destroy, bounce) {
                    (true, _) => "destroy the rest",
                    (_, true) => "return the rest to hand",
                    _ => "they sacrifice the rest",
                };
                format!("each player keeps {}; {rest}", with_article(&noun(filter)))
            }
            E::SacrificeSourceUnlessPayValue { .. } => "sacrifice this unless you pay its toll".into(),
            E::SacrificeSourceUnlessTapMatching { filter } => format!("sacrifice this unless you tap {}", with_article(&noun(filter))),
            E::DestroyOnePerOpponent { filter, .. } => format!("for each opponent, destroy {} they control", with_article(&noun(filter))),

            // Turns and the game.
            E::TakeExtraTurn { who, count } => does(self.doer(who), "take", &many(count, "an extra turn after this one", "extra turns after this one")),
            E::EndTheTurn => "end the turn".into(),
            E::WinGame { who } => match self.doer(who) {
                None => "you win the game".into(),
                Some(who) => format!("{who} wins the game"),
            },
            E::ControlPlayerNextTurn { who } => format!("you control {} during their next turn", self.doer(who).unwrap_or_else(|| "that player".into())),
            E::ReverseTurnOrder => "reverse the turn order".into(),
            E::BecomeDay => "it becomes day".into(),
            E::BecomeNight => "it becomes night".into(),
            E::Ascend { .. } => "ascend".into(),
            E::Planeswalk { .. } => "planeswalk".into(),
            E::ChaosEnsues { .. } => "chaos ensues".into(),
            E::AdvanceClassLevel => "this becomes the next level".into(),
            E::CreateEmblem { who, .. } => does(self.doer(who), "get", "an emblem"),
            E::Meld { into, .. } => format!("exile both and meld them into {into}"),
            E::Cloak { amount, .. } => format!("cloak {}", many(amount, "a card", "cards")),
            E::CloakPileWithTop { .. } => "cloak that pile".into(),
            E::RollToVisitAttractions => "roll to visit your Attractions".into(),
            E::UnlockRoomDoor { what } => format!("unlock a locked door of {}", self.on(what)),
            E::LoseUnspentMana { who } => does(self.doer(who), "lose", "all unspent mana"),
            E::CantLoseThisTurn { .. } => "you can't lose the game this turn and your opponents can't win".into(),
            E::LifeLockUntilNextTurn { who } => format!("{} life total can't change until your next turn", self.subject(who).map_or_else(|| "your".into(), |w| format!("{w}'s"))),
            E::LifeGainLockGame { who } => format!("{} can't gain life for the rest of the game", self.subject(who).unwrap_or_else(|| "you".into())),
            E::VillainousChoice { option_a, option_b, .. } => {
                let (a, b) = (option_a.effect_short_text(), option_b.effect_short_text());
                if a.is_empty() || b.is_empty() { "face a villainous choice".into() } else { format!("face a villainous choice: {a}, or {b}") }
            }

            // Mana that stays.
            E::AddManaKeptThisTurnCount { color, amount, .. } => format!("add {}, kept until end of turn", much(amount, &format!("{{{color}}}"))),
            E::AddManaKeptThisTurnAnyOneColor { amount, .. } => format!("add {} of any one color, kept until end of turn", much(amount, "mana")),
            E::AddColorlessKeptThisTurn { amount, .. } => format!("add {}, kept until end of turn", much(amount, "{C}")),
            E::AddManaAtNextMainPhase { amount, .. } => format!("at your next main phase, add {}", much(amount, "mana")),
            E::ExtraManaOnLandTapThisTurn { land, extra } => format!("whenever {} is tapped for mana this turn, it adds an additional {{{extra}}}", with_article(&format!("{land:?}"))),

            // Choices as it enters or resolves.
            E::ChooseColorForSelf => "choose a color".into(),
            E::NameCreatureType { .. } => "choose a creature type".into(),
            E::ChoosePlayerForSource { opponent } => if *opponent { "choose an opponent".into() } else { "choose a player".into() },
            E::ChoosePermanentForSource { filter, .. } => format!("choose {}", with_article(&noun(filter))),
            E::ChooseNumberForSource { .. } => "choose a number".into(),
            E::ChooseBasicLandTypeForSource => "choose a basic land type".into(),
            E::ChooseCardTypeForSource | E::ChooseCardTypeFromForSource { .. } => "choose a card type".into(),
            E::ChooseLetterForSource => "choose a letter".into(),
            E::FriendOrFoe { friend, foe } => {
                let (a, b) = (friend.effect_short_text(), foe.effect_short_text());
                format!("choose friend or foe for each player{}", if a.is_empty() || b.is_empty() { String::new() } else { format!(" (friend: {a}; foe: {b})") })
            }
            E::SecretNumbersMatch { max, .. } => format!("you and an opponent each secretly choose a number up to {max}"),
            E::JoinForces { body, .. } => then_say("join forces", body),
            E::TemptingOffer { body, .. } => then_say("tempting offer", body),
            E::FlipCoinBy { on_heads, on_tails, .. } => {
                let (a, b) = (on_heads.effect_short_text(), on_tails.effect_short_text());
                match (a.is_empty(), b.is_empty()) {
                    (false, false) => format!("flip a coin: {a} on a win, {b} on a loss"),
                    (false, true) => format!("flip a coin: {a} on a win"),
                    (true, false) => format!("flip a coin: {b} on a loss"),
                    _ => "flip a coin".into(),
                }
            }
            E::RollTwoDiceAssign { sides, .. } => format!("roll two d{sides} and assign the results"),
            E::WillOfTheCouncilExile { filter } => format!("each player votes for {}; exile the winners", with_article(&noun(filter))),

            // Later, or if.
            E::AtYourNextUpkeep { body } => at_later("at the beginning of your next upkeep", body),
            E::WheneverCreatureDiesThisTurn { body, .. } => then_say("whenever a creature dies this turn", body),
            E::CreaturesYouControlDyingThisTurn { body } => then_say("whenever a creature you control dies this turn", body),
            E::CreaturesYouControlEnteringThisTurn { body } => then_say("whenever a creature you control enters this turn", body),
            E::WheneverCreatureEntersThisTurn { body, .. } => then_say("whenever a creature enters this turn", body),
            E::WhenLastCreatedTokenLeaves { body } => then_say("when the token leaves the battlefield", body),
            E::ExileDyingCreaturesThisTurn { .. } => "creatures that would die this turn are exiled instead".into(),
            E::UnlessPlayerPays { who, cost, then, .. } => {
                let said = then.effect_short_text();
                let price = toll(cost);
                match self.doer(who) {
                    None => format!("{said} unless you {price}"),
                    Some(who) => format!("{said} unless {who} {}", price.replacen("pay ", "pays ", 1).replacen("discard ", "discards ", 1)),
                }
            }
            E::PayManaOrElse { mana_cost, otherwise } => format!("{} unless you pay {}", otherwise.effect_short_text(), mana_cost.summary()),
            E::PayEnergyOrElse { amount, otherwise } => {
                format!("{} unless you pay {}", otherwise.effect_short_text(), "{E}".repeat((*amount).min(12) as usize))
            }
            E::PayAnyEnergy { then } => then_say("pay any amount of {E}", then),
            E::PayEnergyValue { then, .. } => then_say("you may pay {E}; if you do", then),
            E::PlayerMayPayLifeElse { life, else_, .. } => format!("{} unless its controller pays {}", else_.effect_short_text(), much(life, "life")),
            E::MayDoElse { body, else_, .. } => {
                let (a, b) = (body.effect_short_text(), else_.effect_short_text());
                match (a.is_empty(), b.is_empty()) {
                    (false, false) => format!("you may {a}; if you don't, {b}"),
                    (false, true) => format!("you may {a}"),
                    _ => b,
                }
            }
            E::WithX { body, .. }
            | E::WithTargets { body, .. }
            | E::ForEachChosen { body, .. }
            | E::RepeatWhile { body, .. }
            | E::ExileFaceDown { body }
            | E::ReflexiveTrigger { body }
            | E::WithRandomOpponent { body }
            | E::WithRandomPlayer { body }
            | E::AsPlayer { body, .. }
            | E::ChooseOpponentLedBy { then: body, .. }
            | E::ChooseOpponentWithMostLifeThen { then: body }
            | E::ChooseOneAmong { chosen: body, .. }
            | E::ChooseSomeAmong { chosen: body, .. }
            | E::PlayerChoosesNumber { then: body, .. } => body.effect_short_text(),
            _ => self.lone_words(),
        }
    }

    /// The effects one card has, mostly.
    fn lone_words(&self) -> String {
        use Effect as E;
        match self {
            E::LookPickToHand(look) => look_words(look),
            E::ChooseMode(modes) | E::ChooseUpToN { modes, .. } => {
                let said: Vec<_> = modes.iter().map(Effect::effect_short_text).collect();
                let none = modes.iter().filter(|m| **m == E::Noop).count();
                let said: Vec<_> = said.into_iter().filter(|s| !s.is_empty()).collect();
                if said.len() > 3 || said.len() + none < modes.len() {
                    format!("choose one of {}", modes.len() - none)
                } else if let ([only], 1..) = (&said[..], none) {
                    format!("you may {only}")
                } else {
                    format!("choose one: {}", said.join(", or "))
                }
            }
            E::PlayerChoosesOne { who, options } => {
                let labels: Vec<_> = options.iter().map(|o| o.label.to_lowercase()).collect();
                does(self.doer(who), "choose", &format!("one: {}", labels.join(", or ")))
            }
            E::If { then, else_, .. } => match then.effect_short_text() {
                said if said.is_empty() => else_.effect_short_text(),
                said => said,
            },
            E::TargetPlayerThen { then: body, .. } | E::ForEach { body, .. } | E::Repeat { body, .. } => body.effect_short_text(),
            // Cards combined, worn or remembered.
            E::CombineWithHost { host, .. } => format!("combine this with {}", self.on(host)),
            E::LicidAttach { host, end_cost, .. } => {
                format!("this becomes an Aura attached to {}; pay {} to end it", self.on(host), end_cost.summary())
            }
            E::AssembleContraptions { amount, .. } => format!("assemble {}", many(amount, "a Contraption", "Contraptions")),
            E::ReassembleContraption { what } => format!("reassemble {}", self.on(what)),
            E::CrankNextSprocket => "crank the Contraptions on the next sprocket".into(),
            E::AuraSwapFromHand => "exchange this with an Aura card from your hand".into(),
            E::BecomeCopyOfExiledCard { what, .. } => format!("{} becomes a copy of a card exiled with it", self.on(what)),
            E::BecomeCopyKeepingIdentity { source, .. } => format!("become a copy of {}, keeping its own name", self.on(source)),
            E::ExileFromGraveyardBecomeCopy { what } => format!("exile {}, then become a copy of it", self.on(what)),
            E::BorrowAbilitiesOfChosenExiled { .. } => "gain the abilities of a card exiled with this".into(),
            E::BecomeChosenColorWithHexproof { what, duration } => {
                format!("{} becomes the color of your choice and gains hexproof from it{}", self.on(what), duration.words())
            }
            E::BecomeCreatureLosingTypes { power, toughness, .. } => {
                let n = |v: &Value| outright(v).unwrap_or_else(|| "X".into());
                format!("this becomes a {}/{} creature", n(power), n(toughness))
            }
            E::SetCardTypesTo { what, card_types } => {
                let kinds: Vec<_> = card_types.iter().map(|t| format!("{t:?}").to_lowercase()).collect();
                format!("{} becomes {}", self.on(what), with_article(&kinds.join(" ")))
            }
            E::FlickerHostWithAuras => "exile the enchanted creature and its Auras until the next end step".into(),
            E::CoffinExile { what } => format!("exile {} and its Auras until this untaps or leaves", self.on(what)),
            E::WeldArtifacts { .. } => "exchange an artifact with an artifact card from its controller's graveyard".into(),
            // Gaining control.
            E::GainControlWhileYouControlSourceTapped { what } | E::GainControlWhileSourceTapped { what } | E::GainControlWhileSourceTappedAndMatches { what, .. } => {
                format!("gain control of {} for as long as this remains tapped", self.on(what))
            }
            E::GainControlWhileMatches { what, .. } => format!("gain control of {}", self.on(what)),
            // Damage kept off or turned.
            E::PreventAllDamageFromChosenSourceThisTurn { .. } | E::PreventAllDamageFromChosenColorThisTurn { .. } => {
                "prevent all damage a source of your choice would deal this turn".into()
            }
            E::PreventNextEventFromChosenSourceAnywhere { .. } | E::PreventNextFromChosenSourceToTeam { .. } => {
                "prevent the next damage a source of your choice would deal this turn".into()
            }
            E::PreventAllDamageByTargetThisTurn { target } => format!("prevent all damage {} would deal this turn", self.on(target)),
            E::PreventAllDamageBetweenThisTurn { from, to } => format!("prevent all damage {} would deal to {} this turn", self.on(from), self.on(to)),
            E::PreventAllButOneFromChosenSource { .. } => "prevent all but 1 of the next damage a source of your choice would deal to you this turn".into(),
            E::PreventNextCombatDamage { target, amount } => format!("prevent the next {} combat damage to {} this turn", outright(amount).unwrap_or_else(|| "X".into()), self.on(target)),
            E::PreventNextDamageFromSourceThisTurn { amount } => format!("prevent the next {} damage this would deal this turn", outright(amount).unwrap_or_else(|| "X".into())),
            E::PreventNextDamageAndDeal { to, .. } => format!("prevent the next X damage to you this turn; this deals that much to {}", self.on(to)),
            E::PreventNextHalfDamageToYouThisTurn => "prevent half the next damage to you this turn, rounded down".into(),
            E::TurnOffDamagePreventionThisTurn { .. } => "damage to this isn't prevented this turn".into(),
            E::RedirectNextDamageTo { to, .. } | E::RedirectNextCombatDamageTo { to, .. } => format!("the next damage this turn is dealt to {} instead", self.on(to)),
            E::RedirectNextDamageBackAtSource { .. } => "the next damage a creature would deal to this this turn is dealt to that creature instead".into(),
            E::RedirectAllDamageBetweenThisTurn { from, redirect_to, .. } => {
                format!("all damage {} would deal to you this turn is dealt to {} instead", self.on(from), self.on(redirect_to))
            }
            E::RedirectUnblockedCombatDamageToSource => "combat damage unblocked creatures would deal to you this turn is dealt to this instead".into(),
            E::ReplaceNextDamageWithDestroy { target } => format!("the next time {} would be dealt damage this turn, destroy it instead", self.on(target)),
            E::PreventNextToSelfBySpellNamed { name } => format!("prevent the next 1 damage {name} would deal to this this turn"),
            E::ReturnSelfAttachedElseUnattached { .. } => "return this attached to a creature of that player's choice".into(),
            // Combat.
            E::CantBlockSourceThisTurn { target } => format!("{} can't block this this turn", self.on(target)),
            E::RemoveBlockerThenReblock { what, .. } => format!("{} stops blocking what it blocks, and may block another attacker", self.on(what)),
            E::SwitchBlockers { .. } | E::SwapBlockAssignments { .. } => "two blocked attackers exchange blockers".into(),
            E::ShieldYouFromGroundAttackersThisTurn => "prevent all damage attackers without flying would deal to you this turn".into(),
            E::AddAttackTaxThisTurn { amount } => format!("creatures can't attack this turn unless their controller pays {} for each", generic_cost(amount)),
            E::AddBlockTaxThisTurn { amount } => format!("creatures can't block this turn unless their controller pays {} for each", generic_cost(amount)),
            E::SetSaddled { what } => format!("{} becomes saddled", self.on(what)),
            // Counters.
            E::MoveCounter { from, to, .. } => format!("move a counter from {} onto {}", self.on(from), self.on(to)),
            E::MoveOneOfEachAbsentKind { .. } => "move a counter of each kind this lacks from another permanent onto it".into(),
            E::RemoveAnyCounter { what } => format!("remove a counter from {}", self.on(what)),
            E::RemoveAnyNumberOfCounters { what } => format!("remove any number of counters from {}", self.on(what)),
            E::RemoveTimeCounterFromSuspendedSource => "remove a time counter from this".into(),
            E::TimeTravel { .. } => "time travel".into(),
            E::AdaptAsThoughNoCounters { what } => format!("{} adapts as though it had no +1/+1 counters this turn", self.on(what)),
            E::AdjustBattleDefense { what } => format!("add or remove a defense counter on {}", self.on(what)),
            E::CreaturesEnterWithExtraCounterThisTurn { .. } => "creatures you control enter with an additional +1/+1 counter this turn".into(),
            E::GrantExtraPlusOneCountersThisTurn { .. } => "+1/+1 counters come with one more this turn".into(),
            // The spells and draws to come.
            E::ReplaceYourNextDrawThisTurn { body } => then_say("instead of the next card you would draw this turn", body),
            E::StaticsThisTurn { statics } => statics.first().map_or_else(String::new, |s| s.description.trim_end_matches('.').to_lowercase()),
            E::IgnoreStaticFromSourceThisTurn => "ignore this effect until end of turn".into(),
            E::MakeSpellUncounterable { .. } => "target spell can't be countered".into(),
            E::CounterSpellIfNameExiledWithSource { .. } => "counter target spell if a card with its name is exiled with this".into(),
            E::NextSpellGainsConvokeThisTurn => "the next spell you cast this turn has convoke".into(),
            E::NextSpellGainsImproviseThisTurn => "the next spell you cast this turn has improvise".into(),
            E::NextSpellOfChosenTypeHasFlashThisTurn => "you may cast the next spell of the chosen type this turn as though it had flash".into(),
            E::NextSpellThisTurnMayCostLife { .. } => "you may pay life rather than mana for your next spell this turn".into(),
            E::NextFaceDownSpellCostsLessThisTurn { amount } => format!("your next face-down spell this turn costs {{{amount}}} less"),
            E::GrantNextInstantOrSorceryDiscountThisTurn { .. } => "your next instant or sorcery spell this turn costs less".into(),
            E::GrantCreatureSpellsFlashThisTurn { .. } => "you may cast creature spells this turn as though they had flash".into(),
            E::MaySpendManaAsAnyTypeOnOneSpell { .. } => "you may spend mana of any type on one spell this turn".into(),
            E::OnYourNextExhaustActivationThisTurn { .. } | E::CopyNextCostlyAbilityThisTurn { .. } => "copy the next such ability you activate this turn".into(),
            E::MayCastCreatureFromGraveyardThisTurn | E::GrantForageGraveyardCreatureCastsThisTurn => "you may cast a creature spell from your graveyard this turn".into(),
            E::CastFromGraveyardTopThisTurn => "you may cast the top card of your graveyard this turn if it's an instant or sorcery".into(),
            E::CastFromHandPayingSuspendCost => "cast a spell with suspend from hand for its suspend cost".into(),
            E::CastMaskedCreature => "cast a creature card from hand face down".into(),
            E::IceASpell => "exile a nonland card from hand, to cast later with the mana kept here".into(),
            E::CantCastNoncreatureUntilYourNextTurn { who } => {
                format!("{} can't cast noncreature spells until your next turn", self.subject(who).unwrap_or_else(|| "you".into()))
            }
            E::LockUntilYourNextTurn { who, spells, attack } => {
                let mut cant = Vec::new();
                if let Some(f) = spells {
                    cant.push(format!("cast {} spells", card_kind(f)).replace("  ", " "));
                }
                if *attack {
                    cant.push("attack with creatures".into());
                }
                format!("{} can't {} until your next turn", self.subject(who).unwrap_or_else(|| "you".into()), cant.join(" or "))
            }
            E::MayTapTotalPower { power, then, .. } => {
                then_say(&format!("that player may tap creatures with total power {power} or greater; if they do"), then)
            }
            E::ExileUncastNontokenCreaturesThisTurn => "nontoken creatures that weren't cast are exiled instead of entering this turn".into(),
            E::CopyCardsAndCastFreeUpTo { max, .. } => format!("copy the exiled cards; you may cast up to {max} of the copies free"),
            E::GrantEscapeThisTurn { what, .. } | E::GrantEscapeWithCostThisTurn { what, .. } => format!("{} gains escape until end of turn", self.on(what)),
            E::GrantEncoreThisTurn { what } => format!("{} gains encore until end of turn", self.on(what)),
            E::GrantEmbalmThisTurn { what } => format!("{} gains embalm until end of turn", self.on(what)),
            E::GrantExtraLoyaltyActivations => "you may activate a loyalty ability of each of your planeswalkers once more this turn".into(),
            E::DoubleTriggersWhileSourceTapped { what } => format!("{}'s triggered abilities trigger once more while this stays tapped", self.on(what)),
            // Protections and keywords.
            E::GrantProtectionFromChosenColorOrColorless { what, duration } => format!("{} gains protection from colorless or the color of your choice{}", self.on(what), duration.words()),
            E::GrantProtectionFromChosenCardType { what, duration } => format!("{} gains protection from the card type of your choice{}", self.on(what), duration.words()),
            E::GrantProtectionFromColorsOf { what, of, duration } => format!("{} gains protection from the colors of {}{}", self.on(what), self.on(of), duration.words()),
            E::GrantHexproofAndEvasionFromChosenColor { what, duration } => format!("{} gains hexproof from the color of your choice and can't be blocked by it{}", self.on(what), duration.words()),
            E::GrantKeywordWhileSourceTapped { what, keyword } => format!("{} has {} while this remains tapped", self.on(what), keyword.words()),
            E::GrantSacrificedLandTypesLandwalk { what, duration } => format!("{} gains landwalk of the sacrificed land's types{}", self.on(what), duration.words()),
            E::LoseAllLandwalk { what, duration } => format!("{} loses all landwalk abilities{}", self.on(what), duration.words()),
            E::IgnoreOpponentHexproofThisTurn => "opponents and their creatures lose hexproof this turn".into(),
            E::WaiveShroudForPlayerThisTurn { .. } => "target player may target this this turn as though it lacked shroud".into(),
            E::GainChosenBasicLandType { what, duration } => format!("{} becomes the basic land type of your choice too{}", self.on(what), duration.words()),
            // Life.
            E::LifeGainLockThisTurn { who } => format!("{} can't gain life this turn", self.subject(who).unwrap_or_else(|| "you".into())),
            E::LoseLifePerControlled { who, filter, .. } => does(self.subject(who), "lose", &format!("life for each of their {}", permanents(filter))),
            E::DealHalfLifeDamage { to, rounded_up } => {
                let way = if *rounded_up { "up" } else { "down" };
                match self.subject(to) {
                    Some(who) => format!("deal damage to {who} equal to half its life, rounded {way}"),
                    None => format!("deal damage to you equal to half your life, rounded {way}"),
                }
            }
            E::ExchangeLifeWithSourcePower => "exchange your life total with this creature's power".into(),
            E::ExchangeLifeWithSourceToughness => "exchange your life total with this creature's toughness".into(),
            E::WheneverYouGainLifeThisTurn { body } => then_say("whenever you gain life this turn", body),
            E::GainLifeWhenTargetDealsDamageThisTurn { .. } => "whenever target creature deals damage this turn, you gain that much life".into(),
            E::WheneverCardEntersOpponentGraveyardThisTurn { body } => then_say("whenever a card is put into an opponent's graveyard this turn", body),
            // Cards.
            E::ExileTopAndGrantMayPlay { count, .. } => {
                let them = if *count == Value::ONE { "it" } else { "them" };
                format!("exile {} of your library; you may play {them}", top(count))
            }
            E::PlayTopFreeElseExile => "reveal the top card of your library; play it free or exile it".into(),
            E::EachPlayerExilesHandDrawsSeven => "each player exiles their hand and draws seven cards, then takes the old hand back at the next end step".into(),
            E::EachPlayerMayDrawThenTakersGainLife { life } => format!("each player may draw a card; each who does gains {life} life"),
            E::Balance => "each player keeps as many lands, creatures and cards as the one with the fewest".into(),
            E::ScrollRack => "exile any number of cards from hand, draw that many from the top, then put the exiled ones on top".into(),
            E::RevealUntilLandDamage { to, .. } => format!("reveal until you reveal a land; deal damage to {} equal to the cards revealed", self.on(to)),
            E::LookTopMayRevealMatchToHandElseBottom { filter } => {
                format!("look at the top card of your library; put it into your hand if it's {}, or on the bottom", a_card(&card_kind(filter)))
            }
            E::RevealTopAndDrawIf { reveal_filter, .. } => format!("reveal the top card of your library; put it into your hand if it's {}", a_card(&card_kind(reveal_filter))),
            E::PutTopOnBottom { who } => match self.subject(who) {
                None => "put the top card of your library on the bottom".into(),
                Some(who) => format!("put the top card of {who}'s library on the bottom"),
            },
            E::BottomCardToGraveyardThenDeploy { .. } => "put the bottom card of your library into your graveyard; a small enough creature enters instead".into(),
            E::BottomThenRevealUntilCreature { what } => format!("put {} on the bottom of its owner's library; they reveal until a creature card and put it onto the battlefield", self.on(what)),
            E::TopOfGraveyardToLibraryTop { .. } => "put the top card of the graveyard on top of its owner's library if it's a creature card".into(),
            E::TopTwoGraveyardOpponentSplits { .. } => "an opponent picks which of the top two cards of your graveyard is exiled; the other goes to your hand".into(),
            E::ExileBottomOfGraveyard { who } => format!("exile the bottom card of {}", self.whose(who, "graveyard")),
            E::ReturnRandomExiledWithSource => "return a card exiled with this at random to its owner's hand".into(),
            E::StudyTopCard { .. } => "exile the top card of your library with a study counter".into(),
            E::HoneFromHand { .. } => "exile an instant or sorcery card from hand with hone counters".into(),
            E::ExileLibraryThenTopFromExile { .. } => "exile your library, then put chosen exiled cards on top".into(),
            E::SearchExileThenTokensPerCard { filter, .. } => format!("search your library for any number of {} and exile them, then create a token for each", cards(filter)),
            E::ShuffleFilteredGraveyardIntoLibraryGainLife { filter, .. } => format!("shuffle all {} from your graveyard into your library and gain that much life", cards(filter)),
            E::OpponentRevealsPickToBattlefield { .. } => "target opponent reveals cards from the top of their library; put one of them onto the battlefield".into(),
            E::NameCardThenRevealTopBin { .. } => "target player names a card and reveals the top card of their library: into hand if it's that card, else into the graveyard".into(),
            E::MillAddManaForColoredSymbols { .. } => "mill a card, then add mana for each colored symbol in its cost".into(),
            E::DiscardUnlessPutCardOnTop { who, .. } => does(self.doer(who), "discard", "a card unless a card from hand goes on top of the library"),
            E::BasicLandFromOutsideGameToHand => "put a basic land card from outside the game into your hand".into(),
            // Tokens.
            E::CreateTokenOfChosenColorAndType { .. } => "create an X/X creature token of the chosen color and type".into(),
            E::CreateTokenReturnSelfWhenItDies { definition } => format!("create a {} token; this returns when that token dies", definition.name),
            // Destruction by mana value.
            E::DestroyEachCreatureWithManaValue { .. } => "destroy each creature with that mana value".into(),
            E::DestroyEachMatchingWithManaValue { filter, .. } => format!("destroy each {} with that mana value", noun(filter)),
            E::TapMatchingDealPowerAndTakeDivided { filter, target } => {
                format!("tap your untapped {}; each deals its power to {}, which deals its power back divided", permanents(filter), self.on(target))
            }
            // Mana.
            E::DoubleUnspentMana => "double your unspent mana of each type".into(),
            E::YourLandsProduceColorThisTurn(color) => format!("lands you control add {{{color}}} this turn instead of any other mana"),
            E::ReplaceLandManaThisTurn { .. } => "tapped lands add mana of the color of your choice this turn".into(),
            E::ReplaceTargetLandManaWithColorless { what, .. } => format!("{} adds colorless mana instead", self.on(what)),
            // Damage dealt more, or as cards.
            E::DoubleYourSourcesDamageToOpponentPlayersThisTurn => "sources you control deal double damage to opponents this turn".into(),
            E::YourNoncombatDamageBonusThisTurn { .. } => "your sources deal X more noncombat damage this turn".into(),
            E::CombatDamageToPlayersBecomesDrawsThisTurn { .. } => "this turn, its combat damage to a player becomes cards you both draw".into(),
            E::RollPlanarDie { .. } => "roll the planar die".into(),
            E::NextSixSidedRollIsTwo => "the next six-sided die you roll this turn is a 2".into(),
            E::LockOrUnlockRoomDoor { what } => format!("lock or unlock a door of {}", self.on(what)),
            E::ChooseSecondBasicLandTypeForSource => "choose another basic land type".into(),
            E::ChooseAttackDirection | E::ChooseAttackDirectionUntilYourNextTurn => "choose left or right".into(),
            E::ChooseTwoPlayersForSource { .. } => "choose two players".into(),
            E::DiscardThese { exile: false, .. } | E::DiscardTheseLater { exile: false, .. } => "discard those cards".into(),
            E::DiscardThese { .. } | E::DiscardTheseLater { .. } => "exile those cards from a hand".into(),
            E::ExileTopUntilMatching { filter } => {
                format!("exile cards from the top of your library until {}", a_card(&card_kind(filter)))
            }
            E::LookTopMayDeployLand { tapped } => {
                format!("look at the top card; a land may go onto the battlefield{}", if *tapped { " tapped" } else { "" })
            }
            E::LookTopPutOneOnBottom { .. } => "look at the top cards and put one on the bottom".into(),
            E::DigForLandToBattlefield { count } => format!("look at {}; put a land onto the battlefield", top(count)),
            E::ExchangeHandAndLibrary { .. } => "exchange your hand and library, then shuffle".into(),
            E::ExileReturnAtYourNextUpkeep { .. } => format!("exile {}; it returns at your next upkeep", self.target_phrase()),
            E::GrantReboundToSpell { .. } => "it gains rebound".into(),
            E::CopyNextLoyaltyAbility { .. } => "copy the next loyalty ability you activate this turn".into(),
            E::RemoveFromCombatUnblocking { .. } => format!("remove {} from combat", self.target_phrase()),
            E::AdditionalStepAfterPhase { step } => {
                format!("after this phase, there is an additional {} step", format!("{step:?}").to_lowercase())
            }
            E::RetireCommanders => "your commanders stop being commanders; shuffle them into your library".into(),
            E::ExileChosenUntilSourceLeaves { filter, .. } => {
                format!("exile {} until this leaves the battlefield", with_article(&noun(filter)))
            }
            E::ExileAnyNumberUntilSourceLeaves { filter, .. } => {
                format!("exile any number of {} until this leaves the battlefield", permanents(filter))
            }
            E::PutOntoBattlefieldAttached { filter, .. } => {
                format!("put {} onto the battlefield attached", a_card(&card_kind(filter)))
            }
            E::CantLoseLifeThisTurn { who } => format!("{} can't lose life this turn", selector_words(who).unwrap_or_else(|| "you".into())),
            E::EachPlayerFlipsCoin { .. } => "each player flips a coin".into(),
            E::Tribute { n, otherwise } => then_say(&format!("tribute {n}; if it isn't paid"), otherwise),
            E::EachPlayerChoosesCreatureTypeThen { then, .. } => then_say("each player chooses a creature type", then),
            E::PutFaceDownAsCyberman { .. } => format!("put {} onto the battlefield face down as a Cyberman", self.target_phrase()),
            E::PutCommanderOntoBattlefield { who, .. } => format!("put {} onto the battlefield", self.whose(who, "commander")),
            E::SeekByCardType { shares, .. } => {
                format!("seek a card that {} a card type with it", if *shares { "shares" } else { "doesn't share" })
            }
            E::Ripple { n, .. } => format!("ripple {}", outright(n).unwrap_or_else(|| "X".into())),
            E::MayExileFromHandSuspended { filter, .. } => {
                format!("you may exile {} from hand; it's suspended", a_card(&card_kind(filter)))
            }
            E::AddCounterOfEachKindAmong { .. } => "put a counter of each kind among them on it".into(),
            E::EntryCounterRider { .. } => "it enters with extra counters".into(),
            E::GrantNextCreatureSpellCounters { .. } => "your next creature spell enters with extra counters".into(),
            E::CreateTokenCopyOfAttachedToEach { .. } => "create a token copy of it attached to each".into(),
            E::PreventOpposingDamageThisTurnReflecting { .. } => "prevent the damage opposing sources would deal this turn".into(),
            E::AddMusicCounterGrantUpkeepToll { .. } => format!("put a music counter on {}; it owes an upkeep", self.target_phrase()),
            E::CoinFlipDestroyLoop { .. } => "flip a coin; destroy a creature by how it lands".into(),
            E::ExileOntoAttractionWithMidway { .. } => format!("exile {} onto an Attraction of yours", self.target_phrase()),
            E::GarthOneEye { .. } => "choose a card you haven't yet; you may cast a copy of it".into(),
            E::HostsAbility => "do what the host does".into(),
            E::IfCountersPut { body, then, .. } => {
                let said = then_say("; if you do", then);
                format!("{}{said}", body.effect_short_text())
            }
            E::IfDiscardedForCost { filter, then } => then_say(&format!("if you discarded {}", a_card(&card_kind(filter))), then),
            E::LiarsPendulum => "name a card; an opponent guesses whether you hold it".into(),
            E::PreventRandomEachTimeThisTurn { .. } => format!("prevent some of each damage to {} this turn", self.target_phrase()),
            E::PutFaceDownAsNotedSpell { .. } => format!("put {} onto the battlefield face down as a 3/3", self.target_phrase()),
            E::RaidingParty => "each player taps white creatures to save two Plains each; destroy the rest".into(),
            E::SearchCombine { .. } => "search your library for a card with augment and combine it".into(),
            E::DoublePlayerCounters { .. } => "double the counters you have".into(),
            E::CantBeBlockedByPlayer { .. } => format!("{} can't be blocked by that player's creatures", self.target_phrase()),
            E::CantHaveKeywordThisTurn { .. } => "they lose those abilities and can't have them this turn".into(),
            E::ExchangePlayerLifeWithSourceToughness { .. } => "exchange a player's life total with this creature's toughness".into(),
            E::NextRollExtraDieThisTurn { .. } => "their next roll this turn has an extra die, and you ignore one".into(),
            E::RevealTopNamedToHandElse { .. } => "reveal the top card; keep it if it was named".into(),
            E::Voyage { home } => if *home { "sail home" } else { "voyage" }.into(),
            _ => self.sole_words(),
        }
    }
}
