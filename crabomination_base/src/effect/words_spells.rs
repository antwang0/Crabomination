//! The words of what one spell does; [`super::words_sole`] falls through to these.

use super::words::{a_card, card_kind, many, much, outright, with_article};
use super::words_rare::{cards, noun, permanents, then_say, top};
use super::*;

/// "white and blue".
fn colors(list: &[crate::mana::Color]) -> String {
    list.iter().map(|c| format!("{c:?}").to_lowercase()).collect::<Vec<_>>().join(" and ")
}

impl Effect {
    /// Damage, prevention, combat and turns.
    pub(super) fn spell_words(&self) -> String {
        use Effect as E;
        match self {
            E::PreventAllDamageByCreaturesThisTurn { attacking, gain_life, .. } => format!(
                "prevent all damage {} would deal this turn{}",
                if *attacking { "attacking creatures" } else { "creatures" },
                if *gain_life { "; you gain that much life" } else { "" }
            ),
            E::PreventAllDamageByMatchingThisTurn { filter } => format!("prevent all damage {} would deal this turn", permanents(filter)),
            E::PreventAllDamageFromChosenColorGlobally => "choose a color; prevent all damage sources of that color would deal this turn".into(),
            E::PreventCombatDamageExceptByTarget { .. } => format!("prevent all combat damage creatures other than {} would deal this turn", self.target_phrase()),
            E::PreventDamageFromColorsThisTurn { colors: list, to_your_creatures } => {
                let to = if *to_your_creatures { " to creatures you control" } else { "" };
                format!("prevent all damage {} sources would deal{to} this turn", colors(list))
            }
            E::PreventNextDamageAndGainLife { target, amount } => {
                format!("prevent the next {} that would be dealt to {} this turn; that much life is gained", much(amount, "damage"), self.on(target))
            }
            E::PreventNextDamageToYouFromChosenSourceWithRider { rider, .. } => {
                let said = rider.effect_short_text();
                format!("prevent the next damage a source of your choice would deal to you this turn{}{said}", if said.is_empty() { "" } else { "; if you do, " })
            }
            E::PreventNextFromChosenSourceTo { what, .. } => format!("prevent the next damage a source of your choice would deal to {} this turn", self.on(what)),
            E::PreventTargetingDamageThisTurn { what } => format!("prevent damage spells and abilities that target {} would deal to it this turn", self.on(what)),
            E::ShieldYouThisTurn { from_flying, from_opponents, .. } => format!(
                "prevent all damage that would be dealt to you this turn{}",
                match (from_flying, from_opponents) {
                    (true, _) => " by creatures with flying",
                    (_, true) => " by sources your opponents control",
                    _ => "",
                }
            ),
            E::ShieldTeamDealing { amount, .. } => {
                format!("prevent the next {} that would be dealt to you or your permanents this turn and deal that much to {}", much(amount, "damage"), self.target_phrase())
            }
            E::ShieldFromColoredSpellsThisTurn { colors: list, .. } => {
                format!("this turn, {} spells can't counter your spells or target your creatures", colors(list))
            }
            E::MirrorNextDamageToYouThisTurn => "the next damage a source of your choice deals to you this turn is dealt to its controller too".into(),
            E::RedirectYourCombatDamageToTarget { .. } => format!("combat damage that would be dealt to you this turn is dealt to {} instead", self.target_phrase()),
            E::RedirectSpellDamageToItsController { .. } => format!("damage {} would deal this turn is dealt to its controller instead", self.target_phrase()),
            E::RedirectCreatureDamageToYouThisTurn => "damage that would be dealt to creatures this turn may be dealt to you instead".into(),
            E::RegenerateThenGainControl { .. } => format!("regenerate {}; gain control of it when it regenerates this way", self.target_phrase()),
            E::DamageToStands { body: Some(body), .. } => format!("{}; it can't be prevented or redirected", body.effect_short_text()),
            E::DamageToStands { body: None, .. } => "damage dealt to it this turn can't be prevented or redirected".into(),
            E::DealDamageExcessTo { amount, .. } => format!("deal {} to {}; the excess is dealt elsewhere", much(amount, "damage"), self.target_phrase()),
            E::DamageTargetPlayerMayRedirect { amount } => {
                format!("deal {} to target player or planeswalker; that player may have it dealt to a creature of theirs instead", much(amount, "damage"))
            }
            E::DamageEachCreaturePerAura { amount } => format!("deal {} to each creature for each Aura attached to it", much(amount, "damage")),
            E::DamageEachCreatureOfChosenColor { amount } => format!("choose a color; deal {} to each creature of that color", much(amount, "damage")),
            E::DoubleDamageFromSourceThisTurn { .. } => format!("{} deals double damage this turn", self.target_phrase()),
            E::EnchantmentsBiteControllersAndHosts { amount } => {
                format!("each enchantment deals {} to its controller, then each Aura deals as much to the creature it's attached to", much(amount, "damage"))
            }
            E::CoinFlipDoubleOrPreventNextDamage { .. } => "choose a source and flip a coin: its next damage this turn is doubled on a win, prevented on a loss".into(),
            E::ManaClash { .. } => "you and target opponent flip coins, taking 1 damage for each tails, until both come up heads".into(),
            E::FlipCoinsUntilLoseOrStop { .. } => "flip a coin until you lose a flip or stop; the more wins, the more happens".into(),
            E::OpponentsChooseSilenceOrSnitch { all_silence, all_snitch, mixed } => format!(
                "each opponent secretly chooses silence or snitch: {all_silence} damage each if all are silent, {all_snitch} if all snitch, else {mixed} to each who was silent"
            ),
            E::WheelOfMisfortune { .. } => "each player secretly chooses a number; the highest take that much damage, and all but the lowest discard their hand and draw seven cards".into(),
            E::GoblinGame => "each player hides at least one item and loses that much life; the fewest lose half their life too".into(),
            // Combat.
            E::AttackingCreaturesBecomeBlocked => "attacking creatures become blocked".into(),
            E::BlocksInRandomPiles => "this turn, blockers are put in piles that meet attackers at random".into(),
            E::ChooseCombatThisTurn => "you choose which creatures attack and block this turn, and how".into(),
            E::CopyAttackersAsBlockers => "for each creature attacking you, create a token copy of it that's blocking it; exile them at end of combat".into(),
            E::TruceThisTurnAndNext => "this turn and next turn, creatures can't attack, and nothing can be the target of spells or activated abilities".into(),
            // Turns and players.
            E::PlayersControlEachOthersNextTurn { .. } => "two target players control each other during their next turns".into(),
            E::PlayerGainsShroudThisTurn { .. } => "you gain shroud until end of turn".into(),
            E::PlaySubgame => "play a subgame with your libraries; each player who doesn't win loses half their life, rounded up".into(),
            E::SkipPlayerDrawStep { .. } => "target player skips their next draw step".into(),
            E::RedirectDrawsThisTurn { .. } => "if target player would draw a card this turn, you draw one instead".into(),
            E::AnyLifeGainPunishedThisTurn { per } => format!("whenever a player gains life this turn, they lose {per} life for each 1 gained"),
            E::WheneverOpponentMakesYouDiscardThisTurn { body } => then_say("whenever an opponent makes you discard a card this turn", body),
            E::LifeBidding { then, .. } => then_say("players bid life; the highest bidder loses that much, and", then),
            E::BidLifeToCounterTargetSpell { .. } => "you and target spell's controller bid life; counter the spell if you win".into(),
            // Mana.
            E::ChannelLifeForMana => "this turn, you may pay 1 life for {C}".into(),
            E::DrainPower { .. } => "target player taps all their lands for mana and loses it; you add what was lost".into(),
            E::TapAnyLandsThisTurn => "this turn, you may tap lands you don't control for mana to cast spells".into(),
            _ => self.spell_words_of_cards(),
        }
    }

    /// Libraries, hands and graveyards.
    fn spell_words_of_cards(&self) -> String {
        use Effect as E;
        let x = |v: &Value| outright(v).unwrap_or_else(|| "X".into());
        match self {
            E::LoreChain { cost, .. } => format!("target opponent chooses a card in your graveyard, and another each time you pay {}; the last goes to your hand", cost.summary()),
            E::WordOfCommand { .. } => "look at target opponent's hand and choose a card; they play it if able".into(),
            E::WishPairOpponentChooses => "reveal two cards you own from outside the game; an opponent chooses the one for your hand".into(),
            E::PlayFromOutsideThisTurn => "you may play a card you own from outside the game this turn".into(),
            E::UnexpectedResults => "shuffle your library and reveal the top card; you may play it free".into(),
            E::TakeAnteCardForLibraryTop { .. } => "you own target card in the ante; exchange it with the top card of your library".into(),
            E::SignalTheClans => "search your library for three creature cards with different names; one at random goes to your hand".into(),
            E::ShamansTrance => "this turn, only you may play cards from graveyards, and all of them as though they were yours".into(),
            E::SearchTopThird => "search the top third of your library for a card and put it into your hand".into(),
            E::SearchRevealPunishSameNameCasters { amount } => {
                format!("search your library for a nonland card; each opponent who cast a spell with its name this turn loses {}", much(amount, "life"))
            }
            E::SearchEachBasicLandType { .. } => "search your library for a land card of each basic land type and put them onto the battlefield".into(),
            E::SearchDistinctPowersOpponentReturnsTwo { max, back } => {
                format!("search your library for up to {max} creature cards with different powers; an opponent shuffles {back} back and the rest go to your hand")
            }
            E::SacrificeThenRevealUntilSharedType { .. } => {
                format!("the controller of {} sacrifices it, then reveals until a permanent card that shares a type and puts it onto the battlefield", self.target_phrase())
            }
            E::ReversalOfFortune => "target opponent reveals their hand; you may copy an instant or sorcery card in it and cast the copy free".into(),
            E::RevealTopToHandLoseLifeRepeat => "put the top card of your library into your hand and lose life equal to its mana value, as many times as you like".into(),
            E::RevealTopExileOnePerCardType { count, .. } => {
                format!("reveal {} of your library; exile one for each card type, then put the exiled cards into your hand", top(count))
            }
            E::RevealTopEachOpponentChoosesToHand { count, .. } => format!("reveal {} of your library; each opponent chooses one for your hand", top(count)),
            E::RevealTopChooseByKeyword { count, .. } => format!("reveal {} of your library; choose one for each keyword; one enters and the others go to your hand", top(count)),
            E::RevealHandDiscardMatchingUnlessPayLife { filter, life, .. } => {
                format!("target player reveals their hand and discards each {} in it unless they pay {life} life", a_card(&card_kind(filter)).trim_start_matches("a ").trim_start_matches("an "))
            }
            E::RevealFiveDraftAgainstOpponent => "reveal the top 5 cards of your library; you and an opponent take turns putting one into your hand and one on the bottom".into(),
            E::RevealDeployOneTakeOne { count, .. } => format!("reveal {} of your library; put a permanent card onto the battlefield and a card into your hand", top(count)),
            E::RevealChosenCardsLowestCreaturesEnter => "each player reveals a card from their hand; the creature cards with the lowest mana value enter the battlefield".into(),
            E::RevealAndReplayNamedPermanent => "reveal a card in your hand; put it onto the battlefield if it has the name of a permanent".into(),
            E::ReturnOnePerPermanentType { life_per_card } => {
                format!("return up to one card of each permanent type from your graveyard to the battlefield; you lose {life_per_card} life for each")
            }
            E::ReturnGraveyardPermanentsDifferentNames => "return any number of permanent cards with different names from your graveyard to the battlefield".into(),
            E::ReturnDistinctManaValuesFromGraveyard { .. } => "return any number of cards with different mana values from your graveyard to your hand".into(),
            E::RepeatWhileClashWon { body } => match body.effect_short_text() {
                said if said.is_empty() => "clash with an opponent and repeat if you win".into(),
                said => format!("{said}, then clash with an opponent; repeat if you win"),
            },
            E::RemoveCountersFromAmongDrawAndLoseLife => "remove any number of counters from permanents; draw a card and lose 1 life for each".into(),
            E::ReanimateTargetsForLife { filter, .. } => {
                format!("put any number of target {} from graveyards onto the battlefield; you take damage equal to their total mana value", cards(filter))
            }
            E::OwnerShufflesInExilesTopPlaysOrCasts { .. } => {
                format!("the owner of {} shuffles it into their library, then exiles the top card and may play it free", self.target_phrase())
            }
            E::OverTheTop => "each player reveals a card for each nonland permanent they control, and puts the permanent cards onto the battlefield".into(),
            E::NextEntriesEnterAsCopy { .. } => format!("the next creatures or planeswalkers to enter this turn enter as copies of {}", self.target_phrase()),
            E::NameCardTargetDiscardsOneOrYouDraw => "name a nonland card; target player discards one with that name, or you draw a card".into(),
            E::NameCardTargetDiscardsMatching => "name a nonland card; target player discards all cards with that name".into(),
            E::NameCardRevealUntilThenBin { .. } => "name a card; target player reveals until that card, puts the others into their graveyard and that card back on top".into(),
            E::MillThenDrawPerType { amount, filter, .. } => {
                format!("target player mills {}; you draw a card for each {} card milled", many(amount, "a card", "cards"), card_kind(filter))
            }
            E::MillDeployCreaturesUntilEndStep { amount } => {
                format!("shuffle your library, then mill {}; creature cards milled enter with haste and return to hand at the next end step", many(amount, "a card", "cards"))
            }
            E::MassPolymorph => "exile all creatures you control, then reveal until that many creature cards and put them onto the battlefield".into(),
            E::ManifestOneOfTopTwoRestTopOrBottom { .. } => "look at the top two cards of your library; manifest one and put the other on the top or bottom".into(),
            E::ManifestFromGraveyard { filter, .. } => format!("exile all {} from target player's graveyard, shuffle them, then manifest them", cards(filter)),
            E::ManifestDreadRepeatThenCounters { count, counters } => format!("manifest dread {} times; put {} +1/+1 counters on each", x(count), x(counters)),
            E::LookTopNDeployPermanentsRestToHand { count } => format!("look at {} of your library; put any permanent cards onto the battlefield and the rest into your hand", top(count)),
            E::LookTopEachPayLifeOrBin { count, life } => format!("look at {} of your library; each goes to your graveyard unless you pay {life} life, then the rest to your hand", top(count)),
            E::LookTopDeployLandOrHand { count } => format!("look at {} of your library; put a land onto the battlefield tapped or a card into your hand", top(count)),
            E::LookTopArrangeTopOrBottom { amount, .. } => format!("look at {} of a library; put any on the bottom and the rest back on top", top(amount)),
            E::GlimpseOfTomorrow => "shuffle your permanents into your library, then reveal that many cards and put the permanent cards onto the battlefield".into(),
            E::GenesisWave => "reveal the top X cards of your library; put permanent cards with mana value X or less onto the battlefield".into(),
            E::FinaleOfPromise => "you may cast an instant and a sorcery card with mana value X or less from your graveyard free".into(),
            E::ExileUntilDuplicateName { .. } => "exile the top card of your library and take it or go on; you stop at a name already exiled".into(),
            E::ExileTopBatchesUntilLandLast { batch, then } => {
                then_say(&format!("exile the top {batch} cards of your library, repeating until the last is a land"), then)
            }
            E::ExileSpellWithDelayCounters { count, .. } => {
                format!("exile {} with {} delay counters; it's cast again when the last is removed", self.target_phrase(), x(count))
            }
            E::ExileSelfWithCountdown => "exile this with counters on it; one is removed each upkeep".into(),
            E::ExchangeHandAndGraveyard { .. } => "exchange your hand and graveyard".into(),
            E::ExchangeGraveyardAndLibrary { .. } => "exchange your graveyard and library, then shuffle".into(),
            E::EachPlayerRevealsCreaturesForTokens { token } => {
                format!("each player may reveal creature cards from their hand and creates {} token for each", with_article(&token.name))
            }
            E::EachPlayerRevealTopNKeepLandsExileRest { count } => {
                format!("each player reveals {} of their library, puts the lands onto the battlefield tapped and exiles the rest", top(count))
            }
            E::EachPlayerMayShuffleHandAndGraveyardThenDraw { draw } => {
                format!("each player may shuffle their hand and graveyard into their library; those who do draw {draw} cards")
            }
            E::EachPlayerMayExileAnyNumberFromGraveyard { then } => then_say("each player may exile any number of cards from their graveyard, then", then).replacen("then,", "then", 1),
            E::EachPlayerMayDiscardUpToThenDamage { max } => format!("each player may discard up to {max} cards; deal {max} damage to each, less 1 for each card discarded"),
            E::EachPlayerKeepsOneOfEachColorDiscardsRest => "each player reveals their hand, keeps a card of each color and discards the other nonland cards".into(),
            E::EachPlayerDiscardsHandMakeTokens { token } => format!("each player discards their hand, then creates that many {} tokens", token.name),
            E::EachPlayerDiscardsElseLosesLife { life } => format!("each player discards a card; each who didn't discard a creature card loses {life} life"),
            E::EachOpponentChoosesFromGraveyard { filter, .. } => {
                format!("each opponent chooses {} in their graveyard; put those onto the battlefield under your control", a_card(&card_kind(filter)))
            }
            E::Doomsday => "search your library and graveyard for five cards, exile the rest and put those on top; you lose half your life, rounded up".into(),
            E::DiscardHandDrawThatManyLess { less, .. } => format!("each player discards their hand, then draws that many cards minus {less}"),
            E::DeliverUntoEvil { max_targets, .. } => {
                format!("return up to {max_targets} target cards from your graveyard to your hand; without a Bolas planeswalker, an opponent leaves two behind")
            }
            E::ChooseColorThenDiscardMatching { .. } => "choose a color; target player reveals their hand and discards all cards of that color".into(),
            E::CastUpToFreeFromHandAndGraveyard { count, filter, total_mana_value } => format!(
                "you may cast up to {count} {} spells with total mana value {total_mana_value} or less from your graveyard or hand free",
                noun(filter)
            ),
            E::AlternatingExileFromHand { .. } => {
                "target opponent reveals their hand; you take turns exiling cards from it; theirs go back to hand, yours to the graveyard".into()
            }
            E::AllureOfTheUnknown => "reveal the top 6 cards of your library; an opponent exiles a nonland card, the rest go to your hand, and you may cast the exiled card free".into(),
            E::RevealTopPutLandsRestBottomRandom { count, tapped } => {
                format!("reveal {} of your library; put the lands onto the battlefield{}", top(count), if *tapped { " tapped" } else { "" })
            }
            E::TransmuteArtifact => "search your library for an artifact card and put it onto the battlefield, paying any difference in mana value".into(),
            _ => self.spell_words_of_the_board(),
        }
    }

    /// The battlefield and the stack.
    fn spell_words_of_the_board(&self) -> String {
        use Effect as E;
        let x = |v: &Value| outright(v).unwrap_or_else(|| "X".into());
        match self {
            E::ExileReturnNextEndStep { .. } => format!("exile {}; it returns at the next end step with an extra counter", self.target_phrase()),
            E::ExileYourDyingPermanentsThisTurn => "permanents of yours that would go to the graveyard this turn are exiled instead".into(),
            E::ReturnCardsExiledInsteadBySource => "return the cards exiled this way to the battlefield".into(),
            E::SpreadCounterKindToOthers { .. } => "choose a counter on a permanent; put one of that kind on each other permanent you control without one".into(),
            E::SacrificeAndRemember { filter, .. } => format!("sacrifice {}", with_article(&noun(filter))),
            E::BalanceMatching { filters, hands } => {
                let kinds: Vec<_> = filters.iter().map(permanents).collect();
                format!("each player keeps as many {}{} as the player with the fewest", kinds.join(" and "), if *hands { " and cards in hand" } else { "" })
            }
            E::ThievesAuction => "exile all nontoken permanents; players take turns putting one of those cards onto the battlefield tapped".into(),
            E::SwapPhasedState { filter } => format!("all phased-out {} phase in, and all {} with phasing phase out", permanents(filter), permanents(filter)),
            E::StealCreatureEtbThisTurn => "creatures that would enter under an opponent's control this turn enter under yours instead".into(),
            E::SpellBecomesCopyOf { name, .. } => format!("{} becomes a copy of {name}", self.target_phrase()),
            E::SecretCouncilPermanentVote { per_vote, .. } => then_say("each player secretly votes for a permanent; for each vote", per_vote),
            E::SecondSunrise => "each player returns the permanent cards that went to their graveyard from the battlefield this turn".into(),
            E::SacrificeEachUnlessPays { filter, cost } => format!("for each {}, its controller sacrifices a permanent unless they pay {}", noun(filter), cost.summary()),
            E::ReturnEachUnlessPays { filter, cost } => format!("return each {} to its owner's hand unless its controller pays {}", noun(filter), cost.summary()),
            E::RedealLandsAtRandom => "exile all lands, then deal them back at random, as many to each player as they had".into(),
            E::MakeCommander { .. } => format!("{} becomes its owner's commander", self.target_phrase()),
            E::LivingEnd | E::LivingDeath => {
                "each player exiles the creature cards in their graveyard, sacrifices their creatures, then puts the exiled cards onto the battlefield".into()
            }
            E::GainControlAndReattachAura { .. } => format!("gain control of {} and attach it to another permanent", self.target_phrase()),
            E::ExileSameNameInvestigate { .. } => format!("exile {} and its controller's other creatures with its name; that player investigates for each", self.target_phrase()),
            E::ExileEachMatchingThenControllerDraws { filter } => format!("exile all {}; their controllers draw a card for each", permanents(filter)),
            E::ExileAllThenTokenPerPlayerByPower { filter, definition } => {
                format!("exile all {}; each player creates {} token with counters equal to the power they lost", permanents(filter), with_article(&definition.name))
            }
            E::ExileAllOtherSpellsCounterAllAbilities => "exile all other spells and counter all abilities".into(),
            E::ExileAllButConvokerKin => "exile all artifacts and enchantments, and all creatures that share no type with one that convoked this".into(),
            E::ExchangeSpellAndCreatureControl { .. } => "exchange control of target spell and target creature".into(),
            E::ExchangeCreatureControlWith { duration, .. } => format!("you and target opponent exchange control of all creatures{}; they untap and gain haste", duration.words()),
            E::EachPlayerVotesForAPlayer { on_opponent, .. } => then_say("each player secretly votes for another player; for each vote", on_opponent),
            E::EachPlayerTakesCreatureOfNext => "choose left or right; each player gains control of a creature of the next player that way".into(),
            E::EachPlayerSplitsAndSacrificesRandomPile { piles } => format!("each player separates their permanents into {piles} piles and sacrifices one at random"),
            E::EachPlayerSparesOneTheyDontControl => "each player chooses a nonland permanent they don't control; destroy the rest".into(),
            E::EachPlayerSecretlyDooms => "each player secretly chooses a creature they control and one they don't; destroy those chosen".into(),
            E::EachPlayerSacrificesUnlikeChosen => "for each player, choose a creature they control; they sacrifice those that share no type with it".into(),
            E::EachPlayerSacrificesGreatestManaValueUnlessPays => "each player sacrifices their creature with the greatest mana value unless they pay its mana cost".into(),
            E::EachPlayerReturnsALandOfEachBasicType => "each player returns a land of each basic land type to hand".into(),
            E::EachPlayerRecyclesArtifacts => {
                "each player exiles the artifact cards in their graveyard, sacrifices their artifacts, then puts the exiled cards onto the battlefield".into()
            }
            E::EachPlayerPaysLifeForTokens { definition } => format!("players may pay any amount of life in turn, creating {} token for each", with_article(&definition.name)),
            E::EachPlayerKeepsTotalPowerAtMost { max } => format!("each player keeps creatures with total power {max} or less and sacrifices the rest"),
            E::EachPlayerKeepsCreaturesTotalPower { max_power } => format!("each player keeps creatures with total power {max_power} or less and sacrifices the rest"),
            E::EachPlayerKeepsPartySacrificesRest => "each player chooses a party from their creatures and sacrifices the rest".into(),
            E::EachPlayerKeepsOneOfEachBasicTypeSacrificesRest => "each player keeps a land of each basic land type and sacrifices the rest".into(),
            E::EachPlayerCreatesTokenPerControlled { filter, definition } => {
                format!("each player creates {} token for each {} they control", with_article(&definition.name), noun(filter))
            }
            E::EachPlayerChoosesColorExileOthers => "each player chooses a color; exile each permanent that isn't colorless or only the color its controller chose".into(),
            E::EachCreatureSacrificedUnlessLife { amount } => format!("for each creature, its controller sacrifices it unless they pay {}", much(amount, "life")),
            E::DiminishCreaturesExceptChosenType { power, toughness } => {
                format!("choose a creature type; creatures that aren't of it get {}/{} until end of turn", x(power), x(toughness))
            }
            E::DimensionalBreach => "exile all permanents; each player returns one they own at the beginning of each of their upkeeps".into(),
            E::DestroyThenVictimControllersMakeToken { what, definition, .. } => {
                let what = match super::words::selector_words(what) {
                    Some(group) => group,
                    None => self.target_phrase(),
                };
                format!("destroy {what}; its controller creates {} token", with_article(&definition.name))
            }
            E::DestroyTargetsPolymorph { filter } => {
                format!("destroy X target {}; for each, its controller reveals until an artifact or creature card and puts it onto the battlefield", permanents(filter))
            }
            E::DestroyAllSharingNameWith { .. } => format!("destroy {} and all other permanents with its name", self.target_phrase()),
            E::DestroyAllNoRegenGainControllerLifePerManaValue { filter } => {
                format!("destroy all {}; each controller gains life equal to their mana value", permanents(filter))
            }
            E::CreaturesFromExileShuffleThisTurn => "creatures that would enter from exile this turn are shuffled into their owners' libraries instead".into(),
            E::CreateTokensToFightEach { filter, definition } => {
                format!("for each {}, create {} token that fights it", noun(filter), with_article(&definition.name))
            }
            E::CreateTokenAttachedToEach { definition, .. } => format!("create {} token attached to each target", with_article(&definition.name)),
            E::CounterSpellDiscardSplicedNames { .. } => "counter target spell; its controller discards the cards named as those spliced onto it".into(),
            E::CounterOpponentsSpellsAndAbilities { token } => {
                format!("counter all spells and abilities your opponents control; create {} token for each", with_article(&token.name))
            }
            E::CounterAllOtherSpellsDrawPer => "counter all other spells; draw a card for each".into(),
            E::CounterAbilityAndLockSource { .. } => "counter target activated or triggered ability; its source's activated abilities can't be activated this turn".into(),
            E::CopyEachCreatureToken => "for each creature token, its controller creates a copy of it".into(),
            E::CollisionOfRealms => "each player shuffles their creatures into their library, then reveals until a creature card and puts it onto the battlefield".into(),
            E::Clockspin { .. } => format!("remove a counter from {}, or put another of that kind on it", self.target_phrase()),
            E::ChoosePerManaValue { chosen, values, .. } => {
                let values: Vec<_> = values.iter().map(u32::to_string).collect();
                then_say(&format!("choose a card of each mana value {}", values.join(", ")), chosen)
            }
            E::ChooseOneAtRandomAmong { chosen, other, .. } => match (chosen.effect_short_text(), other.effect_short_text()) {
                (a, b) if a.is_empty() => format!("choose one at random; {b} for the rest"),
                (a, _) => format!("choose one at random and {a}"),
            },
            E::ChooseNumberEachPlayerSacrifices { max, filter } => format!("choose a number up to {max}; each player sacrifices that many {}", permanents(filter)),
            E::ChooseNumberDestroyByPower { max } => format!("choose a number up to {max}; destroy all creatures with power that much or greater"),
            E::ChooseCreaturesByPowerExileRest => "choose a creature you control, and each opponent one with equal or lesser power; exile the rest".into(),
            E::ChefsKiss => "gain control of target spell with a single target and copy it; new targets are chosen at random, never you or your permanents".into(),
            E::BounceStealAttachmentsReattach { .. } => format!("return {} to its owner's hand; gain control of what was attached to it and attach it elsewhere", self.target_phrase()),
            E::AttachEachToCreatureYouControl { .. } => "you may attach each of your Auras and Equipment to a creature you control".into(),
            _ => String::new(),
        }
    }
}
