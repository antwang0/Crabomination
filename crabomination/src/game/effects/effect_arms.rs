//! Which of `GameState::run_effects_NN` has an effect's arm.

use crate::effect::Effect;

/// The function of `effect`'s arm. Exhaustive on purpose: a new effect fails to compile here until it names one.
pub(super) fn arm_group(effect: &Effect) -> u8 {
    use Effect as E;
    match effect {
        E::Noop { .. } | E::ClearLastMoved { .. } | E::ExileRandomFromHandMayPlayThisTurn { .. }
        | E::ReturnToHandAtYourNextUntapStep { .. } | E::SwapPhasedState { .. } | E::TopOfGraveyardToLibraryTop { .. }
        | E::LookTopMayPayLifeToBin { .. } | E::GameIsADraw { .. } | E::MaySpendManaAsAnyColorThisTurn { .. }
        | E::MaySpendManaAsAnyTypeOnOneSpell { .. } | E::AnteTopOfLibrary { .. } | E::Ante { .. } | E::AnteToGraveyard { .. }
        | E::TakeAnteCardForLibraryTop { .. } | E::ExchangeOwnership { .. } | E::AsEntersChooseMode { .. }
        | E::SourceEntersTapped { .. } | E::PlayerMayPayLifeElse { .. } | E::GrantProtectionFromColorsOf { .. }
        | E::SearchExileLinked { .. } | E::RollAndStoreDice { .. } | E::RerollStoredResults { .. }
        | E::MatchingCantBlockThisTurn { .. } | E::DimensionalBreach { .. } | E::DimensionalBreachReturn { .. }
        | E::ExileYourCreaturesForDragons { .. } | E::ShuffleExiledPile { .. } | E::GrantActivatedAbilityToMatching { .. }
        | E::EachPlayerSparesOneTheyDontControl { .. } | E::NextSpellThisTurnMayCostLife { .. }
        | E::PutFaceDownAsCyberman { .. } | E::ReturnFaceDownAsForest { .. } | E::ReturnOnePerPermanentType { .. }
        | E::RevokeGrantedActivatedAbility { .. } | E::DistributeCountersFromSource { .. } | E::RevealDrawnCardThenIf { .. }
        | E::RedirectDamageToThisThisTurn { .. } | E::RedirectNextCombatDamageToController { .. }
        | E::RedirectNextCombatDamageTo { .. } | E::GrantSacrificedLandTypesLandwalk { .. } | E::PutSticker { .. }
        | E::PumpPerStickerLetter { .. } | E::MoveChosenKeyword { .. } => 0,
        E::ScrollRack { .. } | E::DestroyBlockPairWeakerSide { .. } | E::RedirectSpellDamageToItsController { .. }
        | E::TapAndHoldWhileSourceTapped { .. } | E::ExileSelfSuspended { .. } | E::ExileSelfWithCountdown { .. }
        | E::TruceThisTurnAndNext { .. } | E::MayRepeat { .. } | E::DrainDefendersLandsForManaNextMain { .. }
        | E::PlayerGainsShroudThisTurn { .. } | E::PlayersWithMostSacrifice { .. }
        | E::PlayerGainsProtectionFromChosenColor { .. } | E::OpponentsBlockWithAtMost { .. }
        | E::RedirectNextDamageTo { .. } | E::TransmuteArtifact { .. } | E::RemoveCountersToCreateTokens { .. }
        | E::ExileTokensCreatedBySourceForCounters { .. } | E::GoblinGame { .. } | E::ReturnRandomExiledWithSource { .. }
        | E::EachPlayerKeepsOneOfEachColorDiscardsRest { .. } | E::EachPlayerReturnsALandOfEachBasicType { .. }
        | E::Seq { .. } | E::If { .. } | E::ForEachChosen { .. } | E::ForEach { .. } | E::EachPlayerDoes { .. }
        | E::Repeat { .. } | E::FlipCoin { .. } | E::FlipUntilLoss { .. } => 1,
        E::FlipUntilLossThenTokenCopies { .. } | E::RevealUntilCreatureDoubleBasePt { .. }
        | E::CopyAbilityTargetingSourceForEachOtherCreature { .. } | E::CopyActivatedAbilityMayChooseTargets { .. }
        | E::FreeSpellsFromHandThisTurn { .. } | E::PlayFromGraveyardThisTurn { .. } | E::Adapt { .. }
        | E::AdaptAsThoughNoCounters { .. } | E::CastFromGraveyardsThisTurn { .. } | E::CastOneFromGraveyardThisTurn { .. }
        | E::ExileYourGraveyardBoundThisTurn { .. } | E::CollisionOfRealms { .. }
        | E::AttackElsewhereUntilYourNextTurn { .. } | E::GlimpseOfTomorrow { .. } | E::GarthOneEye { .. }
        | E::SignalTheClans { .. } | E::UnexpectedResults { .. } | E::YourNoncombatDamageBonusThisTurn { .. }
        | E::PlotSpellOnResolve { .. } | E::SuspendSpellOnResolve { .. } | E::ExileSpellOnResolveWithCounter { .. }
        | E::MayCastPermanentFromHandFree { .. } | E::MayCastFromHandFreeMatching { .. } | E::Assimilate { .. }
        | E::RevealUntilCreatureAssimilate { .. } | E::PlayerMayCastFromHandFree { .. }
        | E::PutLandsFromHandOntoBattlefieldTapped { .. } | E::ChefsKiss { .. } | E::AdjustBattleDefense { .. }
        | E::GristPlusOne { .. } | E::ChooseCardTypeForSource { .. } | E::ChooseCardTypeFromForSource { .. }
        | E::ChooseCardTypeSharedByExiledWithSource { .. } => 2,
        E::OpponentRevealsPickToBattlefield { .. } | E::FlipCoinsChooseCount { .. } | E::PutCountersOf { .. }
        | E::SpellGainsSunburst { .. } | E::MoveCounters { .. } | E::ModularCounters { .. } | E::GrantSuspend { .. }
        | E::Clockspin { .. } | E::RestrictMayPlayToCasting { .. } | E::PhaseInHeldBySource { .. }
        | E::AcquireAbilitiesOfExiledWithSource { .. } | E::BorrowAbilitiesOfChosenExiled { .. } | E::Voyage { .. }
        | E::ShuffleIntoTopPile { .. } | E::ExileOtherCreaturesKeepingUpTo { .. } | E::SetCopiableCreatureTypes { .. }
        | E::SetCopiableNameAndTypes { .. } | E::FlipCoinsUntilLoseOrStop { .. } | E::ManaClash { .. } | E::RollDie { .. }
        | E::ChooseMode { .. } | E::ChooseN { .. } | E::ChooseUpToN { .. } | E::Escalate { .. } | E::Spree { .. }
        | E::Tiered { .. } => 3,
        E::ChooseModesCast { .. } | E::ChooseModesByPoints { .. } | E::AsSubjectsAbility { .. } | E::SlotGroups { .. }
        | E::ChooseUnchosenMode { .. } | E::ChooseUnchosenModeThisTurn { .. } | E::ChooseModeNotLastCombat { .. }
        | E::SearchTopThird { .. } | E::MakeCommander { .. } | E::StripCommander { .. } | E::RandomMissingToken { .. }
        | E::ForgetChosenModes { .. } | E::MayDoBy { .. } | E::MayDo { .. } | E::Process { .. } | E::IfRevealFromHand { .. }
        | E::MayDoElse { .. } | E::PayAnyTime { .. } | E::MayPayBy { .. } | E::MayPay { .. } | E::MayPayX { .. }
        | E::MayPayXUpTo { .. } | E::MayPayXTimes { .. } | E::MayPayXPlus { .. } | E::MayPayXOfColor { .. }
        | E::MayPayLife { .. } | E::MayPayGenericUpTo { .. } | E::Reflexive { .. } | E::MaySacrifice { .. }
        | E::MaySacrificeSource { .. } | E::MayTap { .. } | E::MayDiscard { .. } | E::DiscardOneOfDrawn { .. }
        | E::MayDiscardMatching { .. }
        | E::MayPayRepeatedly { .. } => 4,
        E::DealDamage { .. } | E::DealDamageExcessTo { .. } | E::RadianceDamage { .. } | E::SameNameDamage { .. }
        | E::EachControlledCreatureDealsDamage { .. } | E::DealDamageExcessToController { .. } | E::DealDamageDivided { .. }
        | E::PreventNextDamageDivided { .. } | E::DealDamageDividedEvenly { .. } | E::SupportCounters { .. }
        | E::OptionalTargets { .. } | E::WithX { .. } | E::CapTargetsAtX { .. } | E::TargetsExactlyX { .. }
        | E::CapTargetsAt { .. } | E::DamageThisWayExiles { .. } | E::CastFreeIfAble { .. } | E::BindTargetSlot { .. }
        | E::BindTargetObjects { .. } | E::BindScratch { .. } | E::ForEachOpponentTarget { .. }
        | E::ForEachPlayerTarget { .. } | E::ApplyToTargets { .. } | E::DistributeCounters { .. }
        | E::DistributeCountersAmong { .. } | E::CreateTokensToFightEach { .. } | E::Fight { .. }
        | E::DealDamageToEachOther { .. } | E::EachDealsDamage { .. } | E::EachDealsDamageEqualToPower { .. }
        | E::DealDamageEqualToPower { .. } | E::DealDamageFrom { .. } | E::DealDamageEqualToPowerToEach { .. }
        | E::GainLife { .. } | E::LoseLife { .. } | E::DoubleLife { .. } | E::LoseLifePerControlled { .. }
        | E::LoseHalfLife { .. } | E::DealHalfLifeDamage { .. } | E::MillHalf { .. } | E::DiscardHalf { .. }
        | E::SacrificeAllButN { .. } | E::EachCreatureSacrificedUnlessLife { .. } | E::ExileSelfForetold { .. }
        | E::ForetellFromHand { .. } | E::ExileFromHandCopyCreature { .. } | E::EachOpponentChoosesFromGraveyard { .. }
        | E::PlayerChoosesFromGraveyard { .. } | E::EachOtherPlayerMayDraw { .. } | E::GreatestDiscardersLoseLife { .. }
        | E::EachPlayerChoosesWarOrPeace { .. } | E::EachOpponentSacrificesSharingTypeWith { .. }
        | E::WheneverCreatureEntersUntilYourNextTurn { .. } => 5,
        E::SacrificeHalf { .. } | E::SetLifeTotal { .. } | E::ExchangeLifeTotals { .. } | E::RedistributeLifeTotals { .. }
        | E::LifeGainLockThisTurn { .. } | E::LifeLockThisTurn { .. } | E::PlayerHexproofThisTurn { .. }
        | E::CantLoseLifeThisTurn { .. } | E::ChannelLifeForMana { .. } | E::TaxAttackersInLifeUntilYourNextTurn { .. }
        | E::TaxAttackersUntilYourNextTurn { .. } | E::TaxAttackersAtYouUntilYourNextTurn { .. }
        | E::NextLossThisTurnDraws { .. } | E::DamageFloorThisTurn { .. } | E::CantLoseThisTurn { .. }
        | E::LifeGainLockGame { .. } | E::GrantSpellsUncounterableThisTurn { .. }
        | E::GrantCreatureSpellsUncounterableThisTurn { .. } | E::GainHexproofUntilYourNextTurn { .. }
        | E::ShieldFromColoredSpellsThisTurn { .. } | E::GrantHexproofFromColorThisTurn { .. }
        | E::GrantReboundToSpell { .. } | E::MakeSpellUncounterable { .. } | E::CantCastNoncreatureThisTurn { .. }
        | E::CantCastNoncreatureUntilYourNextTurn { .. } | E::Drain { .. } | E::DrainLifeLost { .. } | E::AddEnergy { .. }
        | E::AddExperience { .. } | E::PayEnergy { .. } | E::PayEnergyValue { .. } | E::PayAnyEnergy { .. }
        | E::PayAnyEnergyDealDamage { .. } | E::RemoveTimeCounterFromSuspendedSource { .. }
        | E::CastSuspendedSourceFree { .. } | E::CastReboundSourceFree { .. } | E::TimeTravel { .. }
        | E::TimeCountersOnEachPermanentAndSuspended { .. } | E::PayEnergyOrElse { .. } | E::PayEnergyOrElseValue { .. }
        | E::PayManaOrElse { .. } | E::EchoPayOrSacrifice { .. } | E::CumulativeUpkeepPayOrSacrifice { .. }
        | E::KeywordTick { .. } | E::MadnessCast { .. } | E::Balance { .. } | E::BalanceMatching { .. }
        | E::RevealTopChooseToGraveyard { .. } | E::GainControlAndReattachAura { .. } | E::ReattachAura { .. }
        | E::MillAddManaForColoredSymbols { .. } | E::ExileFromGraveyard { .. } => 6,
        E::ExileBottomOfGraveyard { .. } | E::SearchSameNameToBattlefield { .. }
        | E::ExileUntilNonlandMayPayEnergyToCast { .. } | E::Draw { .. } | E::DiscardHandDrawThatMany { .. }
        | E::DiscardHandDrawThatManyLess { .. } | E::Learn { .. } | E::Discard { .. } | E::DiscardMatchingAtRandom { .. }
        | E::ExileEachMatchingThenControllerDraws { .. } | E::ExileFromHandLinked { .. }
        | E::RevealFromHandExileChosen { .. } | E::ExileFromHand { .. } | E::Mill { .. } | E::MillThenBranchByType { .. }
        | E::MillThenDrawPerType { .. } | E::MillUntilLands { .. } | E::MillUntilMatching { .. } | E::MillThenToHand { .. }
        | E::MillThenToHandN { .. } | E::MillTwoRepeatSharing { .. } | E::ExileTopOfLibrary { .. }
        | E::ExileBottomOfLibraryLinked { .. } | E::LookTopEachPayLifeOrBin { .. } | E::PayLifeOrPutBackDrawnThisTurn { .. } => 7,
        E::TurnFaceDown { .. } | E::TurnFaceDownAs { .. } | E::ReplaceYourNextDrawThisTurn { .. } | E::TurnFaceUpFree { .. }
        | E::ShareKeywordsAmongYourCreatures { .. } | E::NameCardRevealUntilThenBin { .. }
        | E::NameCardThenRevealTopBin { .. } | E::ExileCostSacrificedBatch { .. } | E::ExileTopThenRevealUntilNamed { .. }
        | E::RevealChosenCardsLowestCreaturesEnter { .. } | E::EachPlayerSacrificesDownTo { .. }
        | E::TurnOffDamagePreventionThisTurn { .. } | E::GrantTriggeredAbilityThisTurnToMatching { .. }
        | E::PumpAttackersThisTurn { .. } | E::TargetAttackersNowAttackTargetPlayer { .. } | E::ReselectAttackTarget { .. }
        | E::AttackingCreaturesBecomeBlocked { .. } | E::RevealTopDeployIfMatch { .. } | E::ExileTopSelfPumpIfCreature { .. }
        | E::SetNoMaxHandSize { .. } | E::NoMaxHandSizeUntilNextTurn { .. } | E::LookAtHand { .. }
        | E::ChooseStepToSkipThisTurn { .. } | E::SearchRevealPunishSameNameCasters { .. }
        | E::PlayersControlEachOthersNextTurn { .. } | E::ControlPlayerNextTurn { .. } | E::ExtraTurnAfterNext { .. }
        | E::ControlPlayerNextCombat { .. } | E::PutCardFromHandOnTopOfLibrary { .. } | E::PutCardsFromHandOnBottom { .. }
        | E::BottomHandThenDrawThatMany { .. } | E::LookTopExileOneOfN { .. } | E::GainChosenBasicLandType { .. }
        | E::ChooseOnePerPlayerDestroyRest { .. } | E::EachPlayerKeepsCreaturesTotalPower { .. }
        | E::EachPlayerKeepsNSacrificesRest { .. } | E::EachPlayerReturnsAMatchingPermanent { .. }
        | E::PlayerReturnsPermanentUnlessPaysLife { .. } | E::SearchSameNameAs { .. }
        | E::ChooseColorThenDiscardMatching { .. } | E::ChooseCardTypeRevealHandDamage { .. } => 8,
        E::CoinFlipDestroyLoop { .. } | E::ThievesAuction { .. } | E::ReturnCreaturesWithPowerGreaterThanHand { .. }
        | E::DealDamageToEachPlayerPerPermanent { .. } | E::ReduceMaxHandSize { .. } | E::SetMaxHandSize { .. }
        | E::DiscardAnyNumber { .. } | E::MoveWithinTotalManaValue { .. } | E::LookTopKeepMatchingOnTop { .. }
        | E::OrderLibraryBottom { .. } | E::RevealUntilNonlandsExileOnePerColor { .. } | E::RevealUntilNFound { .. }
        | E::Scry { .. } | E::Surveil { .. } | E::LookAtTop { .. } | E::RearrangeTop { .. }
        | E::LookTopArrangeTopOrBottom { .. } | E::Monstrosity { .. } | E::GrantCantAttackYou { .. }
        | E::ChooseRandomOpponentNotAttackedLastCombat { .. } | E::GoadWhile { .. } | E::Ungoad { .. } | E::Goad { .. }
        | E::RemoveFromCombatUnblocking { .. } | E::RemoveFromCombat { .. } | E::PreventNextHalfDamageToYouThisTurn { .. }
        | E::MirrorNextDamageToYouThisTurn { .. } | E::RedirectCreatureDamageToYouThisTurn { .. }
        | E::CantAttackThisTurn { .. } | E::YourLandsProduceColorThisTurn { .. }
        | E::AllLandsProduceChosenColorThisTurn { .. } | E::EachPlayerMayDiscardThenTutorBasic { .. }
        | E::EachPlayerMayDiscardUpToThenDamage { .. } | E::CantAttackNextTurn { .. } | E::Suspect { .. }
        | E::ClearSuspected { .. } | E::Detain { .. } | E::CopyAttackersAsBlockers { .. }
        | E::EachPlayerRecyclesArtifacts { .. } | E::YouAndPlayerChooseTheirPermanentsToSacrifice { .. }
        | E::OpponentChoosesPermanentThen { .. } | E::ReturnTargetCardsAtRandom { .. }
        | E::GoadForTheGame { .. } => 9,
        E::BecomeFoodArtifact { .. } | E::AmendCopiableValues { .. } | E::AddCopiableStaticAbilities { .. }
        | E::CasterCopiesSpellForEachOtherMatchingTarget { .. } | E::CopySpellForEachOtherLegalTarget { .. }
        | E::RollTwoDiceAssign { .. } | E::AssignTwoDieResults { .. } | E::EachPlayerRollsSourceCantAttackHighest { .. }
        | E::AddManaKeptThisTurnAnyColors { .. } | E::AddManaKeptThisTurnOfColors { .. }
        | E::AddManaKeptThisTurnAnyOneColor { .. } | E::AddColorlessKeptThisTurn { .. }
        | E::ExileTypeSpreadReturnPermanent { .. } | E::TapMatchingDealPowerAndTakeDivided { .. }
        | E::EachPlayerSacrificesUnlikeChosen { .. } | E::SearchTheirLibraryAgainstNamedCard { .. }
        | E::ChooseGraveyardCreaturesEachMayReturn { .. } | E::CreateTokenBlocking { .. } | E::CreateTokenBlockingThat { .. }
        | E::TakeInitiative { .. } | E::CompleteDungeon { .. } | E::Venture { .. } | E::VentureInto { .. }
        | E::Fateseal { .. } | E::DigToHandLoseLife { .. } | E::DiscardUnlessKind { .. }
        | E::RevealTopToHandLoseLifeRepeat { .. } | E::Provoke { .. } | E::MustBlockSource { .. }
        | E::MustAttackPlayerThisTurn { .. } | E::MustAttackPlayerFor { .. } | E::PumpOtherAttackersOnSamePlayer { .. }
        | E::ExileRandomFromGraveyardWithSource { .. } | E::MustBlockTarget { .. } | E::Explore { .. }
        | E::ExploreAfterScry { .. } | E::CommanderToHand { .. } | E::PutCommandersFromCommandZonesOntoBattlefield { .. }
        | E::CastCommanderWithoutPaying { .. } | E::NextSpellHasAffinityForArtifacts { .. }
        | E::NextNoncreatureSpellHasAffinityForArtifacts { .. } | E::ExileTopPushingLuck { .. }
        | E::PutCommanderOntoBattlefield { .. } => 10,
        E::AddMana { .. } | E::AddManaAmongColorsOf { .. } | E::ExileUntilCastOneTakeOne { .. }
        | E::AddManaEqualToPermanentCost { .. } | E::AddManaKeptThisTurn { .. } | E::AddRedUntilEndOfCombat { .. }
        | E::Firebend { .. } | E::SagaFinalChapterResolved { .. } | E::AddManaKeptThisTurnCount { .. }
        | E::DestroyAllNoRegenGainControllerLifePerManaValue { .. } | E::Destroy { .. } | E::DestroyNoRegen { .. }
        | E::DestroyThenVictimControllersMakeToken { .. } | E::DestroyEachNonlandWithManaValue { .. }
        | E::DestroyEachCreatureWithManaValue { .. } | E::DestroyEachMatchingWithManaValue { .. }
        | E::DestroyEachMatchingWithPowerAtLeast { .. } | E::ChooseNumberDestroyByPower { .. } => 11,
        E::ChooseNumberEachPlayerSacrifices { .. } | E::Regenerate { .. } | E::HealInsteadOfDestroyedThisTurn { .. }
        | E::EndCopiesFromThis { .. } | E::AttackingDoesntTapThisCombat { .. } | E::RegenerateThenGainControl { .. }
        | E::CantBeRegeneratedThisTurn { .. } | E::ExileLinkedTo { .. } | E::ExileIfLeavesBattlefield { .. }
        | E::ExileIfLeavesBattlefieldThisTurn { .. } | E::ExileYourDyingPermanentsThisTurn { .. }
        | E::ReturnCardsExiledInsteadBySource { .. } | E::ExileIfWouldDieThisTurn { .. }
        | E::ExileDyingCreaturesThisTurn { .. } | E::ExileIfWouldDieThisTurnLinked { .. } | E::GrantMiracle { .. }
        | E::GrantMiracleReduced { .. } | E::GrantFlashbackWithCostThisTurn { .. } | E::GrantFlashbackThisTurn { .. }
        | E::GrantJumpStartThisTurn { .. } | E::GrantEscapeThisTurn { .. } | E::GrantEscapeWithCostThisTurn { .. }
        | E::GrantEncoreThisTurn { .. } | E::GrantEmbalmThisTurn { .. } | E::GrantHarmonizeThisTurn { .. } | E::Exile { .. }
        | E::ExileLinked { .. } | E::LinkLastMovedExilesToSource { .. } | E::SearchTheCityReturn { .. }
        | E::ExileReturnNextEndStep { .. } | E::ExileReturnAtYourNextUpkeep { .. } | E::ExileReturnToOwnerNextEndStep { .. }
        | E::ExileReturnAtOwnersNextEndStep { .. } | E::MayExileSelfReturnNextUpkeepHaste { .. } | E::HauntCreature { .. }
        | E::ExileTaggedWithSource { .. } | E::ExileAnyNumberFromGraveyards { .. } | E::MayExileFromYourGraveyard { .. }
        | E::ExileAllGraveyards { .. } | E::LivingEnd { .. } | E::ExilePlayerGraveyard { .. } | E::ExileHand { .. }
        | E::ControlVotesThisTurn { .. } => 12,
        E::Vote { .. } | E::WillOfTheCouncilOnCards { .. } | E::BottomCardToGraveyardThenDeploy { .. }
        | E::EachPlayerChoosesToDestroy { .. } | E::EachPlayerDestroysChosenFromLeftNeighbor { .. }
        | E::WillOfTheCouncilExile { .. } | E::ExileChosenFromHandOrGraveyard { .. } | E::ExileSameNameAsTarget { .. }
        | E::ExileUntilSourceLeaves { .. } | E::ExileUntilAnchorLeaves { .. } | E::ReturnOtherLinkedExiles { .. } | E::ReturnExiledAs { .. }
        | E::EachPlayerExilesChosenUntilSourceLeaves { .. } | E::ExileAnyNumberUntilSourceLeaves { .. }
        | E::ExileUntilOpponentMonarch { .. } | E::Tap { .. } | E::SetSaddled { .. } | E::PlayerTapsUntapped { .. }
        | E::GrantExtraPlusOneCountersThisTurn { .. } | E::GrantExtraCountersThisTurn { .. }
        | E::CreaturesEnterWithExtraCounterUntilYourNextTurn { .. } | E::GrantCreatureSpellsFlashUntilYourNextTurn { .. }
        | E::NextEnchantmentCreaturesEnterWithCountersThisTurn { .. } | E::CreaturesEnterWithExtraCounterThisTurn { .. }
        | E::BecomeBlocked { .. } | E::ExileTopUntilNonland { .. } | E::ExileTopUntilNonlandWithSource { .. }
        | E::EachPlayerMayExileHandDraw { .. } | E::EachPlayerGainsChosenFromRightNeighbor { .. }
        | E::ExileUntilNonlandToHandRepeat { .. } | E::ExileTopBatchesUntilLandLast { .. } | E::PlayerChoosesNumber { .. }
        | E::EachPlayerPaysLifeForTokens { .. } | E::LifeBidding { .. } | E::RevealTopOpponentBinsOne { .. }
        | E::MayCastFromExileFree { .. } | E::CastUpToFreeFromHandAndGraveyard { .. }
        | E::CastOneFreeFromHandGraveyardOrExile { .. } | E::MayCastExiledWithSource { .. } => 13,
        E::ReturnAnyNumberToHand { .. } | E::TapAnyNumberThenPumpPerTapped { .. } | E::TapAnyNumberThenDraw { .. }
        | E::TapAnyNumberThen { .. } | E::TapAnyNumberThenCounters { .. }
        | E::LookTopKeepOneRestToGraveyard { who: Some(_), .. } | E::SecondSunrise { .. } | E::CycleRecurFromGraveyard { .. }
        | E::ExileTopUntilPermanentToBattlefieldOrHand { .. } | E::ReturnGraveyardCreaturesUpToTotalPower { .. }
        | E::ReturnGraveyardCreaturesUpToTotalManaValue { .. } | E::ReturnGraveyardCardsToHandUpToTotalManaValue { .. }
        | E::SearchLibraryCreaturesUpToTotalManaValue { .. } | E::CounterAllOtherSpellsDrawPer { .. }
        | E::CounterAllOtherSpells { .. } | E::RevealRandomFromHand { .. } | E::RevealRandomDiscardNonland { .. }
        | E::NameCardRevealRandomDiscardNamed { .. } | E::MassPolymorph { .. } | E::RandomHandCardDeployOrCastFree { .. }
        | E::ReturnGraveyardPermanentsDifferentNames { .. } | E::ReturnAllMatchingFromGraveyardToBattlefield { .. }
        | E::GrantForageGraveyardCreatureCastsThisTurn { .. } | E::MayCastCreatureFromGraveyardThisTurn { .. }
        | E::MayCastCreatureFromGraveyardThisTurnAs { .. } | E::PutGraveyardCardOntoBattlefield { .. }
        | E::ReturnGraveyardCardsToHand { .. } => 14,
        E::ShuffleGraveyardCardsIntoLibrary { .. } | E::LookTopNDeployPermanentsRestToHand { .. } | E::TapUpToValue { .. }
        | E::TapBlockedByAndSkipUntap { .. } | E::SectorBlockLockThisTurn { .. } | E::ChooseSector { .. }
        | E::TapAndLockWhileSourcePresent { .. } | E::TapAndUntapLock { .. } | E::PhaseOut { .. }
        | E::HoldPhasedOutWhileYouControlSource { .. } | E::PhaseOutUntilYourNextTurnEnds { .. } | E::Untap { .. }
        | E::PumpPT { .. } | E::DoublePower { .. } | E::LoseAllAbilities { .. } | E::GainAllBasicLandTypes { .. }
        | E::GainLandType { .. } | E::SetBasePT { .. } | E::SwitchPT { .. } | E::BecomeCreature { .. }
        | E::SetBasePtLive { .. } | E::BecomeCreatureLosingTypes { .. } | E::SetCardTypesFor { .. }
        | E::SetCardTypesTo { .. } | E::CantHaveKeywordThisTurn { .. } | E::GrantKeywordToMatchingThisTurn { .. }
        | E::AnimateAsCreature { .. } | E::SetBasePower { .. } | E::SetBaseToughness { .. } => 15,
        E::WatchCombatDamageUntilYourNextTurn { .. } | E::GrantTriggeredAbility { .. } | E::GainStaticAbility { .. }
        | E::GrantStateTrigger { .. } | E::GrantKeyword { .. } | E::GrantKeywordThroughControllersNextCombat { .. }
        | E::GrantKeywords { .. } | E::LoseKeyword { .. } | E::LoseAllLandwalk { .. } | E::LoseProtectiveKeywords { .. }
        | E::AbandonThisScheme { .. } | E::SkipNextUntap { .. } | E::SkipNextUntaps { .. } | E::SkipPlayerUntapStep { .. }
        | E::LandsDontUntapNextUntapStep { .. } | E::ArtifactsDontUntapNextUntapStep { .. }
        | E::CreaturesDontUntapNextUntapStep { .. } | E::ReturnSelfAsEnchantment { .. }
        | E::ReturnSelfRetypedWithCounters { .. } | E::ReturnSelfTappedWithCounters { .. } | E::ReturnSelfTapped { .. }
        | E::ReturnSelf { .. } | E::ExileAndReturnSelfWithSaddler { .. } | E::ReturnTopCreatureFromGraveyard { .. }
        | E::Transform { .. } | E::BecomeRenowned { .. } | E::Harness { .. } | E::Flip { .. } | E::Meld { .. }
        | E::SpellsCostLessThisTurn { .. } | E::NameSpellsCostLessThisTurn { .. } | E::SpellsCostLessThisTurnByValue { .. }
        | E::FaceDownSpellsCostLessThisTurn { .. } | E::NextFaceDownSpellCostsLessThisTurn { .. }
        | E::GrantKeywordsToSpell { .. } | E::SpellGainsKeyword { .. } | E::SpellBecomesCreature { .. }
        | E::SpellReturnsToHandOnResolve { .. } | E::SpellGainsTrigger { .. } | E::EntryCounterRider { .. }
        | E::SpellEntersWithCounters { .. } | E::BecomeChosenColor { .. } | E::BecomeChosenColors { .. }
        | E::BecomeChosenCreatureType { .. } | E::GainChosenCreatureType { .. } | E::ReplaceCreatureTypeText { .. }
        | E::ReplaceColorWord { .. } => 16,
        E::ReplaceBasicLandType { .. } | E::BecomeLegendary { .. } | E::ChangeSupertype { .. } | E::BecomeColor { .. }
        | E::SwitchPowerToughness { .. } | E::BecomeCreatureType { .. } | E::LoseCreatureType { .. }
        | E::GainAllCreatureTypes { .. } | E::AddCreatureTypes { .. } | E::ChooseColorForSelf { .. }
        | E::ChooseColorForSelfOtherThan { .. } | E::ChooseColorForSelfAmong { .. } | E::ChooseTwoColorsForSource { .. }
        | E::GainLifePerChosenColorOfCast { .. } | E::GrantProtectionFromChosenColor { .. }
        | E::GrantProtectionFromChosenColorOrColorless { .. } | E::GrantProtectionFromChosenCardType { .. }
        | E::BecomeChosenColorWithHexproof { .. } | E::GrantHexproofAndEvasionFromChosenColor { .. } | E::Endure { .. }
        | E::Blight { .. } | E::IfCountersPut { .. } | E::BlightThen { .. } | E::Earthbend { .. } | E::Airbend { .. }
        | E::AddCounterCapped { .. } | E::AddCountersUpTo { .. } | E::AddCounter { .. }
        | E::AddCountersForPowerOverBase { .. } | E::DoubleCountersOnEach { .. } | E::DoubleAllCountersOn { .. } => 17,
        E::CounterOnMatchingOfEachColor { .. } | E::RemoveCounter { .. } | E::RemoveAnyCounter { .. }
        | E::RemoveCountersUpTo { .. } | E::CoinFlipEachCreatureDestroyOnTails { .. }
        | E::EachPlayerDiscardsHandMakeTokens { .. } | E::OpponentWeakCreaturesCantBlockByYourCounters { .. }
        | E::DoubleP1P1CountersFromYourCreatures { .. } | E::GrantNextCreatureSpellCounters { .. }
        | E::GrantNextCreatureSpellKeyword { .. } | E::RemoveCountersOfKindAmongUpTo { .. } | E::RemoveAllCounters { .. }
        | E::SetLoyalty { .. } | E::BlockersPoisonedThisTurn { .. } | E::GrantLoyaltyTwiceThisTurn { .. }
        | E::AddKeywordCounter { .. } | E::AddRandomMissingCounter { .. } | E::RemoveKeywordCounter { .. }
        | E::ReflexiveTrigger { .. } | E::MoveAllCounters { .. } | E::RemoveAnyNumberOfCounters { .. }
        | E::MoveAnyNumberOfCounters { .. } | E::MoveCounter { .. } | E::Proliferate { .. } | E::GainControl { .. }
        | E::DistributeControlAmongOpponents { .. } | E::EachPlayerMillsYouMayCastOne { .. }
        | E::GainControlWhileSourceRemains { .. } | E::GainControlWhileYouControlSource { .. }
        | E::ExileSpellWithDelayCounters { .. } | E::AttackMandateNextTurn { .. } | E::GainControlWhileSourceAttached { .. }
        | E::GainControlWhileTriggerAuraAttached { .. } | E::GainControlWhileSourceTapped { .. }
        | E::GainControlWhileSourceTappedAndMatches { .. } | E::GainControlWhileYouControlSourceTapped { .. }
        | E::GainControlWhileCounter { .. } | E::GainControlWhileMatches { .. } => 18,
        E::GainControlWhileMonarch { .. } | E::DoubleTriggersWhileSourceTapped { .. }
        | E::GrantKeywordWhileSourceTapped { .. } | E::RevealLibraryNamedCountPunish { .. } | E::ExileHandLinked { .. }
        | E::ReturnLinkedExilesToHand { .. } | E::LookExileAnyNumberRestBack { .. } | E::ExileFromGraveyardBecomeCopy { .. }
        | E::ReturnSameNameFromAllGraveyards { .. } | E::PutTopOnBottom { .. } | E::MayReturnSharingPermanentType { .. }
        | E::LookAtHandCastFree { .. } | E::ChangeTargetOfAbility { .. } | E::ReturnSelfDeployBlocker { .. }
        | E::CopySpellTargeting { .. } | E::CopySpellForEachOtherLegalCreature { .. }
        | E::ExileLibraryCardsNamedLikeExiledThisResolution { .. } | E::SearchOpponentLibraryForSameName { .. }
        | E::TokenUnlessOpponentLetsYouDraw { .. } | E::SearchAndCastFree { .. } | E::CoffinExile { .. } => 19,
        E::CoffinReturn { .. } | E::FlickerHostWithAuras { .. } | E::ReturnLinkedExilesToBattlefieldAttached { .. }
        | E::SacrificeEnchantedForExtraCombat { .. } | E::EyeOfTheStorm { .. } | E::SpellweaverVolute { .. }
        | E::OverTheTop { .. } | E::WarpWorld { .. } | E::ExileHandThenReclaimLinked { .. }
        | E::ExileThenRevealUntilSharedType { .. } | E::SacrificeThenRevealUntilSharedType { .. }
        | E::AlternatingExileFromHand { .. } | E::DoubleUnspentMana { .. } | E::DoubleYourSourcesDamageThisTurn { .. }
        | E::CreaturesCantAttackYouUntilYourNextTurn { .. } | E::YourCreaturesUntargetableByOpponentsThisTurn { .. }
        | E::GrantSorcerySpellsFlashThisTurn { .. } | E::GrantMatchingSpellsFlashThisTurn { .. } | E::RagingRiver { .. }
        | E::RaidingParty { .. } | E::NameCardsWithAnOpponent { .. } | E::PlayFromOutsideThisTurn { .. }
        | E::TapAnyLandsThisTurn { .. } | E::BlocksInRandomPiles { .. } | E::WordOfCommand { .. } | E::IceASpell { .. }
        | E::CastMaskedCreature { .. } | E::DrainMireCounters { .. } | E::CopyBackupAbilityOn { .. }
        | E::RevealHandWhileSourceRemains { .. } | E::RegenerateThenMayDraw { .. } | E::Parade { .. }
        | E::DamageToPlayersAndBattlesPlusThisTurn { .. } | E::YourRedSourcesDealExtraDamageThisTurn { .. }
        | E::TripleYourSourcesDamageToOpponentsThisTurn { .. } | E::DoubleYourSourcesDamageToOpponentPlayersThisTurn { .. }
        | E::ExileUncastNontokenCreaturesThisTurn { .. } | E::ExileUncastCreaturesThisTurn { .. } | E::WeldArtifacts { .. }
        | E::ExchangeGreatest { .. } | E::ExchangeControl { .. } | E::ExchangeControlWithTriggeringSpell { .. }
        | E::EachPlayerSplitsAndSacrificesRandomPile { .. } | E::SeparateIntoPiles { .. }
        | E::RevealTopTakeNamedExileRest { .. } | E::EachPlayerKeepsOneOfEachBasicTypeSacrificesRest { .. }
        | E::GrantChosenTypeLandwalk { .. } | E::BidLifeToCounterTargetSpell { .. } | E::SacrificeSelected { .. }
        | E::WithTargets { .. } | E::ChooseOneAmong { .. } | E::PlayerChoosesOne { .. } | E::ChoosePerDistinctPower { .. }
        | E::ChoosePerManaValue { .. } | E::ChooseSomeAmong { .. } | E::ReturnOneYouControl { .. } => 20,
        E::ChooseOneAtRandomAmong { .. } | E::OpponentVetoesOne { .. } | E::FaceDownFaceUpPiles { .. }
        | E::ExchangeCreaturesBetween { .. } | E::ExchangeControlChoosing { .. }
        | E::EachPlayerCreatesTokenPerControlled { .. } | E::CreateToken { .. } | E::DoubleTokensThisTurn { .. }
        | E::Incubate { .. } | E::Amass { .. } | E::LoyaltyAbilitiesTwiceThisTurn { .. }
        | E::JaceLoyaltyAtInstantSpeedThisTurn { .. } | E::SpellBecomesCopyOf { .. } | E::CopyChapterOf { .. }
        | E::EndMonarchy { .. } | E::BecomeCopyOfRandomCard { .. } | E::StakeLife { .. } | E::ResetCommanderTax { .. }
        | E::ForgetCommanderDamage { .. } | E::ReduceSpeedIfFastest { .. } | E::IncreaseSpeed { .. } | E::EmpowerJace { .. }
        | E::CreateTokenAttacking { .. } | E::JoinCombatAttacking { .. } | E::JoinCombatAttackingPlayer { .. }
        | E::JoinCombatAttackingChosen { .. } | E::JoinCombatAttackingUntapped { .. }
        | E::TokenCopyAttackingUntilEndOfCombat { .. } | E::TokenCopyTappedAttacking { .. } | E::Myriad { .. }
        | E::CopiesAttackEachOtherOpponent { .. } | E::GrantNextInstantOrSorceryDiscountThisTurn { .. }
        | E::GrantNextSpellDiscountThisTurn { .. } | E::EnlistThen { .. } | E::NoteExploited { .. } => 21,
        E::Enlist { .. } | E::CreateTokenCopyOf { .. } | E::ExileRandomGraveyardCopyTapped { .. }
        | E::CreateTokenCopiesHasteSac { .. } | E::Populate { .. } | E::AdvanceClassLevel { .. }
        | E::AnyPlayerMayPayLifeToCounterThis { .. } | E::EachPlayerDiscardsAnyThenDrawsThatMany { .. }
        | E::EachPlayerShufflesHandAndPermanentsThenDraws { .. } | E::EachPlayerKeepsUpToFromHandShufflesRest { .. }
        | E::RollDiceSetBasePt { .. } | E::GainTickets { .. } | E::NextSpellOfSourceChosenTypeFreeThisTurn { .. }
        | E::GrantNextMatchingSpellFreeThisTurn { .. } | E::BinExiledWithSourceNamedLike { .. }
        | E::PlayerMayStampSourceTurn { .. } | E::EachPlayerKeepsUpToPermanentsRestPhaseOut { .. }
        | E::LoseUnspentMana { .. } | E::WhenPlayedThisWayThisTurn { .. } | E::GrantNextMatchingSpellDiscountThisTurn { .. }
        | E::GrantNextMatchingSpellUndauntedThisTurn { .. } | E::SpellsCostMoreThisTurn { .. }
        | E::SetArtifactSubtypes { .. } | E::AddArtifactSubtypeFor { .. } | E::BecomeArtifactSubtypesFor { .. }
        | E::AnyPlayerMaySacrificeToTopdeckSource { .. } | E::CounterSpell { .. } | E::CounterSpellExileSameNamed { .. }
        | E::CounterSpellDrawIfUnderpaid { .. } | E::CounterSpellToZone { .. } | E::MoveSpellToZone { .. }
        | E::CounterSpellExileNameLock { .. } | E::CounterUnlessPaid { .. } => 22,
        E::CounterUnless { .. } | E::UnlessPlayerPays { .. } | E::CounterAbility { .. }
        | E::CounterAbilityAndDestroySource { .. } | E::CounterAbilityAndLockSource { .. }
        | E::CounterAbilityAndStripSource { .. } | E::CounterSpellOrAbility { .. } | E::CopyAbility { .. }
        | E::SacrificeAllMatching { .. } | E::LivingDeath { .. } | E::EscalatingThisTurn { .. }
        | E::SacrificeOthersThenReanimate { .. } | E::EachPlayerMayPutPermanentFromHand { .. } | E::Sacrifice { .. }
        | E::SacrificeOneOfEach { .. } | E::PlayerExilesPermanents { .. } | E::MoveChosen { .. } => 23,
        E::PlayerReturnsPermanentsToHand { .. } | E::SacrificeSource { .. } | E::ExileSource { .. }
        | E::SacrificePermanent { .. } | E::SacrificeSourceUnlessSacrifice { .. } | E::SacrificeSourceUnlessCost { .. }
        | E::SacrificeSourceUnlessReturn { .. } | E::SacrificeGreatestMV { .. } | E::Punisher { .. }
        | E::VillainousChoice { .. } | E::AddPoison { .. } | E::AddRadCounters { .. } | E::BottomInRandomOrder { .. }
        | E::Move { .. } | E::PutFromHandOntoBattlefield { .. } | E::OverTriggerBatch { .. } | E::WithTriggerBatch { .. }
        | E::PutFromHandOrCommandZoneOntoBattlefield { .. } | E::LockCreatureAndPlaneswalkerCasts { .. }
        | E::ExileTopFaceDownTokenReturns { .. } => 24,
        E::DeployCreatureFromHandAttacking { .. } | E::DeployLandsFromHandAndGraveyard { .. } | E::ManifestFromHand { .. }
        | E::CreateTokenAttachedTo { .. } | E::CreateTokenAttachedToEach { .. } | E::DestroyTargetsPolymorph { .. }
        | E::DestroyLandOfEachBasicType { .. } | E::DestroyTargets { .. } | E::SoulbondPair { .. } | E::Champion { .. }
        | E::ExileUpToNFromGraveyards { .. } | E::SpellTaxUntilYourNextTurn { .. } | E::SpellDiscountUntilYourNextTurn { .. }
        | E::ExchangePower { .. } | E::EachPlayerTakesCreatureOfNext { .. } | E::ReturnSourceWhenTargetLeaves { .. }
        | E::DestroyOnePerOpponent { .. } | E::ChooseModeAtRandom { .. } | E::EachOpponentReturnsFromYourGraveyard { .. }
        | E::GrantCastSpellRiders { .. } | E::CastExiledFreeOwnersLoseLife { .. } | E::CastExiledFree { .. }
        | E::RevealDeployOneTakeOne { .. } | E::ReverseTurnOrder { .. } | E::DoublePlayerCounters { .. }
        | E::AddCounterOfEachKindAmong { .. } | E::AddCounterOfEachKindOn { .. } | E::AddOrRemoveCounterOfEachKindOn { .. }
        | E::AddMissingCounterKindFromYours { .. } | E::SpreadCounterKindToOthers { .. } | E::BecomeCopyKeepingName { .. }
        | E::RemoveAllCountersFromAnyNumber { .. } | E::CopyCountersOnto { .. } | E::ExileSameNameInvestigate { .. }
        | E::OwnersGainControlOfNontokens { .. } | E::OwnersGainControlOf { .. } | E::DamageEachCreatureOfChosenColor { .. }
        | E::LookTopFiveDigForLife { .. } | E::SacrificeAllButOnePerType { .. }
        | E::SacrificeAllButOnePerTypeYouChoose { .. } | E::EachPlayerKeepsOneSacrificeRest { .. }
        | E::EachPlayerChoosesOpponentPermanentExile { .. } | E::WishToHand { .. } | E::WishPairOpponentChooses { .. }
        | E::WishToHandOrFaceUpExile { .. } | E::ExileThenBranchByController { .. } | E::SearchForOtherChosenName { .. }
        | E::BasicLandFromOutsideGameToHand { .. } | E::WishToLibrary { .. } | E::Manifest { .. }
        | E::ManifestFromGraveyard { .. } | E::PutFaceDownOntoBattlefield { .. } | E::PutFaceDownAsNotedSpell { .. }
        | E::Cloak { .. } | E::CloakPileWithTop { .. } | E::ManifestOneOfTopTwoRestTopOrBottom { .. }
        | E::ManifestDread { .. } | E::ManifestDreadRepeatThenCounters { .. } | E::SearchExileThenTokensPerCard { .. }
        | E::SearchUpToN { .. } | E::OneSearch { .. }
        | E::ExileTopMintPerChosenColor { .. } => 25,
        E::Search { .. } | E::SearchPickedBy { .. } | E::SearchZones { .. } | E::SearchEachBasicLandType { .. }
        | E::SearchAnyNumber { .. } | E::ColoredManaBecomesThisTurn { .. } | E::SpellBecomesChosenColor { .. }
        | E::OtherPlayerMayPayToCounter { .. } | E::Seek { .. } | E::Conjure { .. } | E::Perpetually { .. }
        | E::SeekByCardType { .. } | E::GetBoon { .. } | E::SpellEntersWithKeywordCounter { .. } | E::SpendBoon { .. }
        | E::MarkTriggeredOnce { .. } | E::DiscardThese { .. } | E::DiscardTheseLater { .. } | E::Specialize { .. }
        | E::SeekPrevalentType { .. } | E::NotePrevalentTypes { .. } | E::Heist { .. } | E::HeistTake { .. }
        | E::SeekAmongTop { .. } | E::WhenWinsFight { .. } | E::AddCounterToBuriedSource { .. } | E::SpellEntersTapped { .. }
        | E::ExchangeBasePowerPerpetually { .. } | E::GainRandomMissingColor { .. } | E::NextSpellCosts { .. }
        | E::WatchHandArrivals { .. } | E::ChooseAmongRandom { .. } | E::MayPayValue { .. }
        | E::ChooseHandColorsForSource { .. } | E::ForgePlaneswalker { .. } | E::GrantWarpThisTurn { .. }
        | E::ManifestCards { .. } | E::CastRandomCopyFree { .. } | E::PreventRandomEachTimeThisTurn { .. }
        | E::GainRandomKeywords { .. } | E::OfferRandomCopies { .. } | E::TokenOfRandomCard { .. } | E::LoseNonManaAbilities { .. } | E::FaceUpCostsLess { .. } | E::GetBoonNoting { .. }
        | E::DoubleTeam { .. } | E::ReturnRandomFromGraveyard { .. } | E::RandomGraveyardCardToBattlefieldElse { .. }
        | E::RedirectSpellTargetToSelf { .. } | E::RedirectYourDamageToChosen { .. } | E::AddCountersOfChosenKind { .. }
        | E::DamagedCreaturesDieThisTurn { .. } | E::ReturnDistinctManaValuesFromGraveyard { .. }
        | E::CreatureDeathsDrainToughnessThisTurn { .. } | E::RedirectYourCombatDamageToTarget { .. } => 26,
        E::SearchSplitOpponentChooses { .. } | E::LookPickToHand { .. } | E::DigForLandToBattlefield { .. }
        | E::LookTopKeepOneRestToGraveyard { .. } | E::RevealTopPayOrTake { .. } | E::Hideaway { .. }
        | E::RemoveAllCountersDiscountNextSpell { .. } | E::ExileWithSource { .. } | E::JoinForces { .. }
        | E::ForEachOpponent { .. } | E::TemptingOffer { .. } | E::PlayersMayAccept { .. }
        | E::StealOpponentTokensThisTurn { .. } | E::StealCreatureEtbThisTurn { .. }
        | E::PutFromHandOrGraveyardOntoBattlefield { .. } | E::RevealTopToHandLoseMv { .. } => 27,
        E::LookTopExileOneMayPlay { .. } | E::LiarsPendulum { .. } | E::GuessTopCardKind { .. }
        | E::ReturnVictimAndAttachSelf { .. } | E::SpellweaverCopy { .. } | E::NameCardTargetDiscardsMatching { .. }
        | E::RevealHandDiscardAllMatching { .. } | E::RevealHandDiscardMatchingUnlessPayLife { .. } | E::RevealHand { .. }
        | E::NameCardExileMatchingAllZones { .. } | E::ExileNamesakes { .. } | E::NameCardTargetDiscardsOneOrYouDraw { .. }
        | E::NameCardThenExileFromZones { .. } | E::EachPlayerNamesCard { .. } | E::EachPlayerRevealTopKeepIfNamed { .. }
        | E::RevealTopNamedToHandElse { .. } | E::NameCardRevealTop { .. } | E::PutExiledCreatureOntoBattlefield { .. }
        | E::DeployExiledCreature { .. } | E::CopyCardsAndCastFreeUpTo { .. } | E::CopyCardsAndCastFreeTotalMv { .. }
        | E::CopyCardMayCast { .. } | E::CopyCardAndCastFree { .. } | E::TurnExiledWithSourceFaceUp { .. }
        | E::RevealImprintDeployCreature { .. } | E::EachPlayerSacrificesUnlessDiscards { .. } | E::ReversalOfFortune { .. }
        | E::RevealOpponentTopPutOntoBattlefield { .. } => 28,
        E::RevealTopTakeOnePerType { .. } | E::RevealTopTakeMatchingToHand { .. } | E::RevealTopMatchingToGraveyard { .. }
        | E::ChooseTypeRevealTopPartition { .. } | E::GuildFeud { .. } | E::AethermagesTouch { .. }
        | E::KindleTheCarnage { .. } | E::GraveBetrayalRegister { .. } | E::GraveBetrayalReanimate { .. }
        | E::IsperiaReveal { .. } | E::Dovescape { .. } | E::IgnorantBliss { .. } | E::FertileImagination { .. }
        | E::RevealTopExileOnePerCardType { .. } | E::RevealTopTakeMatchingRestToGraveyard { .. }
        | E::LookTopMayDeployAttacking { .. } | E::MillDeployCreaturesUntilEndStep { .. } | E::LookTopDeployLandOrHand { .. } => 29,
        E::LookTopMayRevealMatchToHandElseBottom { .. } | E::LookTopMayDeployLand { .. }
        | E::LookTopPutMatchingOntoBattlefield { .. } | E::ReanimateTargetsForLife { .. } | E::DeliverUntoEvil { .. }
        | E::ExileOntoAttractionWithMidway { .. } | E::AssembleContraptions { .. } | E::ReassembleContraption { .. }
        | E::CombineWithHost { .. } | E::GainTextBoxOf { .. } | E::MashTogether { .. } | E::HostsAbility { .. }
        | E::PickLetterThen { .. } | E::SearchCombine { .. } | E::BlockUnblockedAttackersOfYou { .. }
        | E::NextSixSidedRollIsTwo { .. } | E::CrankNextSprocket { .. } | E::OpenAnAttraction { .. }
        | E::EachOpponentExilesOwnCreature { .. } | E::EachOpponentExilesHandCardMayPlay { .. }
        | E::EachOpponentExilesHandCardOrPermanent { .. } | E::FinaleOfPromise { .. }
        | E::EachOpponentWithoutLegendaryLoses { .. } | E::MarkExileReturnOnResolve { .. } | E::NivMizzetReveal { .. }
        | E::ExileLibraryThenTopFromExile { .. } | E::ExileLibraryExceptBottom { .. } | E::ShuffleGraveyardIntoLibrary { .. }
        | E::ShuffleFilteredGraveyardIntoLibrary { .. } | E::ShuffleFilteredGraveyardIntoLibraryGainLife { .. }
        | E::ShuffleHandAndGraveyardIntoLibrary { .. } | E::ShuffleEverythingOwnedIntoLibrary { .. }
        | E::ExchangeCreatureControlWith { .. } | E::EnchantmentsBiteControllersAndHosts { .. }
        | E::CounterSpellDiscardSplicedNames { .. } | E::DoubleDamageFromSourceThisTurn { .. } => 30,
        E::GenesisWave { .. } | E::ShuffleHandsDrawSame { .. } | E::ExchangeHandAndGraveyard { .. }
        | E::ExchangeHandAndLibrary { .. } | E::ShuffleLibrary { .. } | E::ShuffleSelfRevealUntilSameNameToBattlefield { .. }
        | E::ShuffleSelfIntoLibrary { .. } | E::ReturnResolvingSpellToHand { .. } | E::ExileResolvingSpell { .. }
        | E::EndMayPlayOnCardsExiledWithSource { .. } | E::DistributeCountersAmongLastCreated { .. }
        | E::PutResolvingSpellInLibraryFromTop { .. } | E::PutResolvingSpellOnBattlefieldTransformed { .. }
        | E::EndTheTurn { .. } | E::EndTheCombatPhase { .. } | E::ReplaceLandManaThisTurn { .. }
        | E::ReplaceTargetLandManaWithColorless { .. } | E::PreventTargetingDamageThisTurn { .. }
        | E::SilencePlayersThisTurn { .. } | E::OpponentsCantCastFromNonHandUntilYourNextTurn { .. }
        | E::NextDrawThisTurnBecomesImpulse { .. } | E::SilencePlayersUntilTheirNextTurn { .. }
        | E::ReturnFromGraveyardOpponentChooses { .. } | E::RevealTopEachOpponentChoosesToHand { .. }
        | E::RevealTopOpponentChoosesToHand { .. } | E::EachPlayerChoosesNumberHighestLoses { .. }
        | E::WheelOfMisfortune { .. } | E::LookAtFaceDown { .. } | E::CreateTokenOfChosenColorAndType { .. }
        | E::BecomeMonarch { .. } | E::CantBecomeMonarchThisTurn { .. } | E::RingTempts { .. }
        | E::SacrificeAtEndOfCombat { .. } | E::ExileAtEndOfCombat { .. } | E::BecomeDay { .. } | E::EndDayAndNight { .. }
        | E::BecomeNight { .. } | E::Ascend { .. } | E::ReturnFromExileWithCounter { .. }
        | E::ReturnExiledBySourceToBattlefield { .. } | E::StudyTopCard { .. } | E::ExileTopWithCounters { .. }
        | E::GrantPlayFromTopPayLifeThisTurn { .. } | E::GrantPlayFromTopThisTurn { .. } | E::MayPlayHandOfThisTurn { .. }
        | E::MayPlayLibraryTopOfThisTurn { .. } | E::CastUpToNFromOpponentsExile { .. } | E::ExileFromHandTaxed { .. }
        | E::NthResolutionThisTurn { .. } | E::CatchUpBasicLands { .. } | E::HoneFromHand { .. }
        | E::RememberPermanentOnSource { .. } | E::ChoosePlayerForSource { .. } | E::GainProtectionFromPlayer { .. } => 31,
        E::CantBeBlockedByPlayer { .. } | E::RememberPlayerOnSource { .. } | E::MustAttackPlayerThisCombat { .. }
        | E::AnyPlayerMayExileFromGraveyard { .. } | E::SacrificeUnlessItsCostPaid { .. }
        | E::ExileUntilLesserMayCastFree { .. } | E::RedealLandsAtRandom { .. } | E::ExchangeGraveyardAndLibrary { .. }
        | E::EachPlayerMayExileAnyNumberFromGraveyard { .. } | E::LoseLifePerCardInGraveyard { .. }
        | E::ExileTopRepeatOnDuplicateNames { .. } | E::IfTriggerDamageNoncombat { .. } | E::NoteAmountOnSource { .. }
        | E::LoseAllButLifeRemembered { .. } | E::CounterSpellExileMayPlayFree { .. }
        | E::ExileAnyNumberFromGraveyardOnSource { .. } | E::UntapChosenPerCardInGraveyard { .. }
        | E::MayExileFromGraveyardElse { .. } | E::CantAttackPlayerThisCombat { .. } | E::CantAttackPlayerThisTurn { .. }
        | E::CantAttackPlayerOrWalkersThisTurn { .. } | E::CantAttackYouDuringTheirNextTurn { .. }
        | E::CantAttackPlaneswalkerTypeThisTurn { .. } | E::PreventDamageFromColorsThisTurn { .. }
        | E::PreventAllDamageFromChosenColorGlobally { .. } | E::ShamansTrance { .. } | E::FlipCoinBy { .. }
        | E::EachPlayerFlipsCoin { .. } | E::AnyPlayerMayAccept { .. } | E::RedirectDrawsThisTurn { .. }
        | E::DamageBecomesThisTurn { .. } | E::DamageTargetPlayerMayRedirect { .. } | E::CopySpellForPlayer { .. }
        | E::BecomeEquipment { .. } | E::BecomeNamed { .. } | E::CopySpellForEachOtherTarget { .. }
        | E::RevealAndReplayNamedPermanent { .. } | E::CopyEachCreatureToken { .. } | E::PutAuraFromHandAttachedTo { .. }
        | E::AttachAnyNumberTo { .. } | E::AttachEachToCreatureYouControl { .. } | E::AttachDistinctToEach { .. }
        | E::ExileAllOtherSpellsCounterAllAbilities { .. } | E::EachPushesTrigger { .. }
        | E::EachPlayerKeepsPartySacrificesRest { .. } | E::LookTopTakeParty { .. }
        | E::ChooseCreaturesByPowerExileRest { .. } | E::SearchDistinctPowersOpponentReturnsTwo { .. } | E::DrainPower { .. }
        | E::NoteTypeForNextSpell { .. } | E::PutHandFaceDownAsConstructs { .. } | E::RedirectSpellTargetToHost { .. }
        | E::LoreChain { .. } | E::ReorderGraveyard { .. } | E::ShieldYouThisTurn { .. } | E::ShieldTeamDealing { .. }
        | E::BearYourCreaturesDamage { .. } | E::NoteCountersBefore { .. } | E::RemoveNewCountersAtNextCleanup { .. }
        | E::RemoveNewCountersAtNextEndStep { .. } | E::ShieldYouFromGroundAttackersThisTurn { .. }
        | E::PreventNextFromChosenSourceTo { .. } | E::EachPlayerExilesPermanentsOrHand { .. }
        | E::EachPlayerSecretlyDooms { .. } | E::RedirectUnblockedCombatDamageToSource { .. }
        | E::RemoveBlockerThenReblock { .. } | E::AddMusicCounterGrantUpkeepToll { .. }
        | E::BounceStealAttachmentsReattach { .. } | E::RevealTopTakeOnePerCastType { .. }
        | E::StampTokenCopyExceptions { .. } => 32,
        E::Attach { .. } | E::KeywordAttach { .. } | E::BecomeCrewed { .. } | E::BecomeSaddled { .. } | E::CycleDraw { .. }
        | E::NinjutsuEnter { .. } | E::LicidAttach { .. } | E::LicidDetach { .. } | E::TargetPlayerThen { .. }
        | E::OathCatchUp { .. } | E::MoveOneOfEachAbsentKind { .. } | E::MoveAllCountersOfKind { .. }
        | E::PutOnLibraryFromHand { .. } | E::EachPlayerPutsHandCardOnTop { .. } | E::RevealTopAndDrawIf { .. }
        | E::RevealTopCard { .. } | E::RevealTopThenIf { .. } | E::RevealTopPutPermanentOntoBattlefield { .. }
        | E::RevealTopMayPutOntoBattlefield { .. } | E::RevealTopNPutMatchingToBattlefield { .. }
        | E::RevealTopPutPermanentMvElseHand { .. } | E::RevealTopLandToBattlefieldElseHand { .. }
        | E::LookTopLandToHandElseBin { .. } | E::DiscardChosen { .. } | E::DiscardChosenFromRevealed { .. }
        | E::BottomChosenFromHandAndDraw { .. } | E::TopChosenFromHand { .. } | E::ExileChosenUntilSourceLeaves { .. }
        | E::ExileChosenFromHand { .. } | E::WithSacrificedPt { .. } | E::WithTappedPower { .. } => 33,
        E::WithTreasureManaSpent { .. } | E::WithCountersRemovedAsCost { .. } | E::WithPaidCosts { .. }
        | E::WithRevealedForCost { .. } | E::WithDiscardedForCost { .. } | E::IfDiscardedForCost { .. }
        | E::ExileFaceDown { .. } | E::MayPickFromHand { .. } | E::CopiesAreColor { .. } | E::Investigate { .. }
        | E::WithCastDiscards { .. } | E::SacrificeAndRemember { .. } | E::DestroyAndRemember { .. }
        | E::SacrificeAnyNumber { .. } | E::PayLifeDraw { .. } | E::OnAttackedUntilYourNextTurn { .. }
        | E::OnMatchingBlocksThisTurn { .. } | E::OnMatchingAttacksThisTurn { .. }
        | E::TripleCombatDamageToYourOpponentsUntilYourNextTurn { .. } | E::StaggerPlayerUntilYourNextTurn { .. }
        | E::ClashWithOpponent { .. } | E::RevealUntilLandDamage { .. }
        | E::RevealUntilCreatureAboveLastMovedToBattlefield { .. } | E::RevealUntilOneToBattlefieldRestBottom { .. }
        | E::RevealUntilSharesCardTypeToBattlefield { .. } | E::RevealUntilMatchingToBattlefield { .. }
        | E::RevealUntilLandsToBattlefield { .. } | E::RevealUntilNonlandDamage { .. }
        | E::RevealUntilNonlandDamageToHand { .. } | E::HeadGames { .. } | E::TradeSecrets { .. }
        | E::EachPlayerDiscardsElseLosesLife { .. } | E::EachPlayerRevealsCreaturesForTokens { .. }
        | E::AnyLifeGainPunishedThisTurn { .. } | E::RevealUntilNonlandThen { .. } | E::ChooseCreatureTypeThen { .. }
        | E::EachPlayerChoosesCreatureTypeThen { .. } | E::AsPlayer { .. } | E::ChooseOpponentThen { .. } => 34,
        E::ChooseOpponentLedBy { .. } | E::ChooseOpponentWithMostLifeThen { .. } | E::ChoosePlayerWithLowestLifeThen { .. }
        | E::DealDamageToPlayerOrPlaneswalker { .. } | E::DealDamageToChosenCreatureOrPlayer { .. }
        | E::IgnoreAllButHighestRoll { .. } | E::LoyaltyTwoMoreTimesThisTurn { .. } | E::CastExiledFreeAsking { .. }
        | E::CastFreeNaming { .. } | E::SettleUncast { .. } | E::WithRandomPlayer { .. } | E::WithRandomOpponent { .. }
        | E::MarkDoneThisTurn { .. } | E::GrantAdventureFromGraveyard { .. } | E::PayLifeLookTake { .. }
        | E::PayLifeRevealExileFromHand { .. } | E::DelayUntil { .. } | E::DelayUntilWithCapture { .. }
        | E::AddManaAtNextMainPhase { .. } | E::WhenLastCreatedTokenLeaves { .. } | E::DamageCantBePrevented { .. }
        | E::DamageToStands { .. } | E::WhenTargetAttacksOpponentThisTurn { .. }
        | E::WhenTargetAttacksUnblockedThisTurn { .. } | E::WhenTargetDies { .. } | E::WhenSourceDiesThisTurn { .. }
        | E::WhenTargetDiesThisTurn { .. } | E::CreaturesYouControlEnteringThisTurn { .. }
        | E::WhenTargetDealsCombatDamageToPlayerThisTurn { .. } | E::NoteSpentManaTypeOnSource { .. }
        | E::WhenObjectDealsCombatDamageToPlayerThisTurn { .. } | E::GainLifeWhenTargetDealsDamageThisTurn { .. }
        | E::CreaturesYouControlDyingThisTurn { .. } | E::WheneverCreatureEntersThisTurn { .. }
        | E::WheneverCreatureDamagedByDiesThisTurn { .. } | E::WheneverDealtDamageThisTurn { .. }
        | E::WheneverCreatureDiesThisTurn { .. } | E::NameCardThenNamedCreatureCombatDamageThisTurn { .. }
        | E::CreaturesYouControlDealingCombatDamageThisTurn { .. }
        | E::MatchingCreaturesDealingCombatDamageBatchThisTurn { .. } | E::WheneverOpponentMakesYouDiscardThisTurn { .. }
        | E::WheneverYouGainLifeThisTurn { .. } | E::WheneverCombatDamageToYouPreventedThisTurn { .. }
        | E::WheneverCardEntersOpponentGraveyardThisTurn { .. } => 35,
        E::SearchSplitWithOpponent { .. } | E::OnEachSpellCastThisTurn { .. } | E::OnYourNextExhaustActivationThisTurn { .. }
        | E::OnYourNextSpellCastThisTurn { .. } | E::OnYourNextAttackThisTurn { .. }
        | E::OnEachSpellYouCastUntilEndOfYourNextTurn { .. } | E::OnYourNextSpellOfTypeThisTurn { .. }
        | E::OnYourNextSpellMatchingThisTurn { .. } | E::OwnerShufflesInExilesTopPlaysOrCasts { .. }
        | E::EachPlayerKeepsTotalPowerAtMost { .. } | E::ExchangePlayerLifeWithSourceToughness { .. }
        | E::RadOnCastUntilEndOfTheirNextTurn { .. } | E::NoteCreatureTypeOf { .. } | E::SecretNumbersMatch { .. }
        | E::GiveContractCounter { .. } | E::OpponentsBidDamageForFreeCast { .. }
        | E::EnchantedPlayerPaysPerArtifactOrNoAttacks { .. } | E::ReturnSomeExiledWithSourceRestToBottom { .. }
        | E::DestroyWithinTotalManaValue { .. } | E::ReturnToBattlefieldAttachedToPlayer { .. }
        | E::SearchAttachToPlayer { .. } | E::ReattachPlayerAurasToOpponents { .. } | E::EachOtherPlayerMayCopy { .. }
        | E::RollToVisitAttractions { .. } | E::ClaimThePrize { .. } | E::NextRollExtraDieThisTurn { .. }
        | E::SwitchBlockers { .. } | E::ReturnSelfTransformedAttachedTo { .. } | E::RepeatWhileMay { .. }
        | E::RepeatWhile { .. } | E::RepeatWhileClashWon { .. } | E::RemoveCountersFromAmongDrawAndLoseLife { .. }
        | E::ExchangeLifeWithSourceToughness { .. } | E::ExchangeLifeWithSourcePower { .. }
        | E::GrantSpellsFlashThisTurn { .. } | E::SetXOfTriggering { .. } | E::DoubleXOfSpell { .. }
        | E::OnYourNextInstantSorceryThisTurn { .. } | E::CopyNextInstantSorceryThisTurn { .. } | E::GameOfChaosRound { .. } => 36,
        E::FactOrFiction { .. } | E::AllureOfTheUnknown { .. } | E::GrantSuspendManaValueCounters { .. }
        | E::ExileFromHandWithTimeCountersThenTick { .. } | E::MayExileFromHandSuspended { .. }
        | E::RemoveTimeCountersFromSuspended { .. } | E::DealDamageToTargetAndTypeSharers { .. }
        | E::ExileAllButConvokerKin { .. } | E::CastFromHandPayingSuspendCost { .. }
        | E::CreaturesFromExileShuffleThisTurn { .. } | E::PermanentsEnterTappedThisTurn { .. }
        | E::YourLandsEnterTappedThisTurn { .. } | E::CastHandSpellsFreeThisTurn { .. }
        | E::OpponentsCreaturesEnterTappedUntilYourNextTurn { .. } | E::KnowledgePool { .. } | E::PossibilityStorm { .. }
        | E::ReanimateAurasExileEot { .. } | E::ExileLastCreatedTokensAtNextEndStep { .. }
        | E::ExileLastCreatedTokensAtNextCleanup { .. } | E::ToThoseStillThere { .. } | E::SacrificeLastCreatedTokensAtNextEndStep { .. }
        | E::OnYourNextNamedSpellThisTurn { .. } | E::PayOrLoseGame { .. } | E::GrantSorceriesAsFlash { .. }
        | E::RevealUntilFind { .. } | E::ExileUntilDuplicateName { .. } | E::BecomeCopyKeepingColorAndThisAbility { .. }
        | E::BecomeCopyKeepingIdentity { .. } | E::BecomeCopyOf { .. } | E::AmendCopy { .. }
        | E::CombatDamageToPlayersBecomesDrawsThisTurn { .. } | E::SetCopyTypeLine { .. } | E::CopyExceptionAddTypes { .. } => 37,
        E::BecomeCopyOfFor { .. } | E::ResetCreature { .. } | E::BecomeBasicLand { .. } | E::LoseLandTypesAndAbilities { .. }
        | E::LandsBecomeChosenBasicType { .. } | E::ChooseLandTypeForSource { .. } | E::ChooseBasicLandTypeForSource { .. }
        | E::ChooseLandTypeForSourceAmong { .. } | E::ChooseSecondBasicLandTypeForSource { .. } | E::CopySpell { .. }
        | E::CopySpellWithRiders { .. } | E::Connive { .. } | E::ConniveFinish { .. } | E::SecretCouncilPlayerVote { .. }
        | E::SecretCouncilPermanentVote { .. } | E::SecretCouncilPermanentVoteMost { .. } | E::CopySpellAsOneOne { .. }
        | E::CopySpellNotLegendary { .. } | E::CopySpellAddingTypes { .. } | E::ChangeSpellTarget { .. }
        | E::ChangeSpellTargetAmong { .. } | E::CopySpellMayChooseTargets { .. } | E::MayCopyThisSpell { .. }
        | E::MayPayToCopyOntoOtherCreatures { .. } | E::CopyForEachOtherTargetableCreature { .. }
        | E::CopyForChosenOtherTargetableCreature { .. } | E::LookTopExileOneFaceDownWithCounter { .. }
        | E::Demonstrate { .. } | E::RevealTopGreatestMayChangeTargets { .. } | E::ChooseNewTargetsForAnyNumber { .. }
        | E::ChooseNewTargetsForSpell { .. } | E::ChangeTargetsOfSpell { .. } | E::GainControlOfSpell { .. } | E::CopySpellUnlessPaid { .. } => 38,
        E::NameCreatureType { .. } | E::NameCreatureTypeBy { .. } | E::NameCreatureTypeAmong { .. }
        | E::NamePlaneswalkerType { .. } | E::RememberNamedCard { .. } | E::NameCard { .. }
        | E::NameCardAmongOpponentsHands { .. } | E::BumpSourceChosenNumber { .. } | E::SetSourceChosenNumber { .. }
        | E::ChooseNumberForSource { .. } | E::ChooseLetterForSource { .. } | E::PlaySubgame { .. }
        | E::SwapBlockAssignments { .. } | E::GrantDamageExilesVictimThisTurn { .. }
        | E::GrantDamageDeniesRegenerationThisTurn { .. } | E::WhenTargetLeavesBattlefieldThisTurn { .. }
        | E::PersistUndyingReturn { .. } | E::SacrificeEachWhenOtherLeavesThisTurn { .. }
        | E::EnterExilingGraveyardCreaturesForCounters { .. } | E::PayAnyAmountOfLifeCapped { .. }
        | E::AsEntersSacrificeForTotalPt { .. } | E::ChoosePermanentForSource { .. } | E::NameOpponentCastLock { .. }
        | E::NamePlayLockForAll { .. } | E::LockTargetNameUntilYourNextTurn { .. }
        | E::LockOpponentsManaValueUntilYourNextTurn { .. } | E::GrantCastBackFromGraveyard { .. }
        | E::PreventAllCombatDamageByMatchingThisTurn { .. } | E::ReturnSelfAtNextUpkeepTapped { .. }
        | E::PreventAllCombatDamageThisTurn { .. } | E::PreventCombatDamageExceptDealtBy { .. }
        | E::PreventCombatDamageExceptByTarget { .. } | E::EachPlayerMayCounterForPeace { .. }
        | E::EachPlayerMayCounterThenGoad { .. } | E::EachPlayerVotesForAPlayer { .. } | E::FriendOrFoe { .. }
        | E::ChooseDistinctPlayers { .. } | E::EachOpponentChooses { .. } | E::OpponentsChooseSilenceOrSnitch { .. }
        | E::EachPlayerMayDrawThenTakersGainLife { .. } | E::EachPlayerMayShuffleHandAndGraveyardThenDraw { .. }
        | E::ChooseAttackDirection { .. } | E::SourceBecomesAura { .. } | E::ManifestTopAttachSource { .. }
        | E::ExileSourceAndTopThenManifest { .. } | E::ChooseTwoPlayersForSource { .. }
        | E::OtherChosenPlayerLosesLife { .. } | E::RotateNonlandPermanents { .. } | E::GrantFreeCastOnePerCardType { .. }
        | E::CastTopFreeIfElseDraw { .. } | E::CastTopOfLibrary { .. } | E::PlayTopFreeElseExile { .. }
        | E::PlayLandAmongNow { .. } | E::EachPlayerChoosesColorExileOthers { .. }
        | E::CopyAllSpellsAndAbilitiesYouControl { .. } | E::CopyOnePerOpponentWithTotalStats { .. }
        | E::ChooseAttackDirectionUntilYourNextTurn { .. } | E::CopyNextLoyaltyAbility { .. }
        | E::CopyNextXAbilityThisTurn { .. } | E::CopyNextCostlyAbilityThisTurn { .. } | E::DropLinkedLoyaltyCopies { .. }
        | E::CopyLoyaltyAbilitiesOfChosenTypeThisTurn { .. } | E::ShuffleInThenCastFromTopFree { .. }
        | E::LureTargetToSourceNextTurn { .. } | E::AttackIfAbleDuringTheirNextTurn { .. } | E::AttackIfAbleThisTurn { .. }
        | E::LureCreaturesToSourceNextTurn { .. } | E::RollPlanarDie { .. } | E::Planeswalk { .. } | E::Planar { .. }
        | E::ChaosEnsues { .. } | E::PreventAllDamageToPlayerThisTurn { .. }
        | E::PreventAllDamageToPlayerUntilTheirNextTurn { .. } => 39,
        E::PreventAllCombatDamageToPlayerAndWalkersThisTurn { .. } | E::PreventAllCombatDamageToPlayerThisTurn { .. }
        | E::PreventAllCombatDamageToPlayerThisCombat { .. } | E::SacrificeSourceUnlessPayManaValue { .. }
        | E::SacrificeSourceUnlessPay { .. } | E::ShuffleAnyNumberFromHandThenDraw { .. }
        | E::EachPlayerRevealTopAllEnterIfAllCreatures { .. } | E::EachPlayerRevealTopNKeepLandsExileRest { .. }
        | E::AddAttackTaxThisTurn { .. } | E::AddBlockTaxThisTurn { .. } | E::PayPerCounterOrSacrifice { .. }
        | E::OpponentChoosesTargetForDamage { .. } | E::DestroySourceUnlessPayValue { .. }
        | E::SacrificeSourceUnlessPayValue { .. } | E::PreventAllCombatDamageInvolving { .. }
        | E::PreventCombatDamageToTargetThisTurn { .. } | E::MayDealPowerThenNoCombatDamage { .. }
        | E::PreventCombatDamageByTargetThisTurn { .. } | E::PreventAllDamageByTargetThisTurn { .. }
        | E::PreventAllDamageByMatchingThisTurn { .. } | E::MarkSourceThisTurn { .. }
        | E::PreventCombatDamageToMatchingThisTurn { .. } | E::PreventAllDamageFromChosenSourceThisTurn { .. }
        | E::PreventNextDamageToYouFromChosenSourceWithRider { .. } | E::PreventAllDamageFromTargetThisTurn { .. }
        | E::PreventNextDamageFromChosenSource { .. } | E::PreventAllButOneFromChosenSource { .. }
        | E::PreventNextFromChosenSourceToTeam { .. } | E::RevealAnyNumberFromHand { .. }
        | E::ExileTokensSharingNameWith { .. } | E::RedirectNextDamageBackAtSource { .. }
        | E::ExileAllCopiesOfTargetName { .. } | E::SkipDrawStepThisTurn { .. } | E::SkipPlayerDrawStep { .. }
        | E::RestartGame { .. } | E::SwapTappedState { .. } | E::PlayersCantPlayFromHandUntilYourNextTurn { .. }
        | E::PlayerCantCastMatchingDuringTheirNextTurn { .. } | E::PlayerCantCastMatchingThisTurn { .. }
        | E::PlayerCantActivateNonManaAbilitiesThisTurn { .. } | E::PlayerCantActivateAbilitiesThisTurn { .. }
        | E::GrantCreatureSpellsFlashThisTurn { .. } | E::CastFromGraveyardTopThisTurn { .. }
        | E::ChooseFromHandToTopOfLibrary { .. } | E::NextCombatDamageThisTurn { .. }
        | E::CoinFlipDoubleOrPreventNextDamage { .. } | E::TapLandsSharingProductionWith { .. } => 40,
        E::EachPlayerSacrificesGreatestManaValueUnlessPays { .. } | E::Doomsday { .. } | E::NextSpellCantBeCountered { .. }
        | E::RevealTopOfLibrary { .. } | E::RevealTopThenShuffle { .. } | E::RemoveAllPlayerCounters { .. }
        | E::RemoveCountersFromAmongThen { .. } | E::RemoveAnyCounterFromAmongThen { .. } | E::RemoveAllRadCounters { .. }
        | E::RemoveAllPoison { .. } | E::DamageEachCreaturePerAura { .. } | E::SacrificeSourceUnlessTapCreature { .. }
        | E::SacrificeSourceUnlessTapMatching { .. } | E::EachPlayerDrawsUpToElseGainsLife { .. }
        | E::PlayerCantPlayLandsThisTurn { .. } | E::DestroyAllSharingNameWith { .. } | E::MayExileSelfThen { .. }
        | E::AttachSourceTo { .. } | E::AttachAuraFromGraveyardTo { .. } | E::AttachSourcesFormerEquipmentTo { .. }
        | E::ReturnDyingSubjectAttachmentsTo { .. } | E::CreateTokenCopyOfAttachedToEach { .. }
        | E::TreasurePerPairedManaValueInHand { .. } | E::GuessColorCountInHand { .. } | E::ExtraManaOnLandTapThisTurn { .. }
        | E::Parley { .. } | E::ExileAndReturnToOwner { .. } | E::ExileAndReturnToOwnerTapped { .. }
        | E::ExileAndReturnUnderYourControl { .. } | E::PreventNextDamageFromSourceThisTurn { .. }
        | E::PreventNextEventFromChosenSourceAnywhere { .. } | E::IgnoreStaticFromSourceThisTurn { .. }
        | E::EachPlayerExilesHandDrawsSeven { .. } | E::EachPlayerDiscardsHandReturnsExiledWithSource { .. }
        | E::ExileSelfReturnFrontFace { .. } => 41,
        E::ExileSelfReturnTransformed { .. } | E::ExileSelfReturnTransformedToOwner { .. }
        | E::ReturnSelfTransformedTappedToOwner { .. } | E::ReturnSelfTransformedTapped { .. }
        | E::ReturnSelfAttachedToTarget { .. } | E::ReturnSelfAttachedToTrigger { .. } | E::ReturnSelfAttachedTo { .. }
        | E::ReturnSelfAttachedToChoiceOf { .. } | E::ReturnSelfAttachedElseUnattached { .. }
        | E::PreventNextToSelfBySpellNamed { .. } | E::ReturnSelfTransformedAttached { .. }
        | E::CantBlockSourceThisTurn { .. } | E::AttackDespiteDefenderThisTurn { .. } | E::PreventNextDamage { .. }
        | E::PreventNextCombatDamage { .. } | E::PreventNextDamageWithCounters { .. } | E::RedirectNextDamage { .. }
        | E::PreventNextDamageAndDeal { .. } | E::PreventNextDamageAndGainLife { .. }
        | E::PreventDamageToAndByUntilYourNextTurn { .. } | E::CounterSpellIfNameExiledWithSource { .. }
        | E::PreventAllDamageByCreaturesThisTurn { .. } | E::PreventAllDamageThisTurn { .. }
        | E::PreventOpposingDamageThisTurnReflecting { .. } | E::ReflectNextSpellDamage { .. }
        | E::PreventAllDamageThisTurnWithCounters { .. } | E::PreventAllDamageBetweenThisTurn { .. }
        | E::RedirectAllDamageBetweenThisTurn { .. } | E::PutIntoLibraryBeneathTop { .. } | E::TapOrUntap { .. }
        | E::ReplaceNextDamageWithDestroy { .. } | E::DamageCantBePreventedThisTurn { .. }
        | E::PreventSearchesThisTurn { .. } | E::LifeLockUntilNextTurn { .. } | E::PlayerProtectionUntilNextTurn { .. }
        | E::DiminishCreaturesExceptChosenType { .. } | E::PreventAllDamageFromChosenColorThisTurn { .. }
        | E::PutOntoBattlefieldAttached { .. } | E::RevealTopPutAttached { .. } | E::KeywordCountersFromGraveyard { .. }
        | E::GainKeywordsYourCreaturesHave { .. } | E::RevealTopChooseByKeyword { .. } | E::MoveOneCounter { .. }
        | E::RevealTopCastFreeIfLesserElseHand { .. } | E::RevealUntilCreatureBecomeCopy { .. }
        | E::RevealTopPutLandsRestBottomRandom { .. } | E::LookTopMayPutLandOrCreatureMvAtMost { .. }
        | E::ExileOnePerCardTypeFromGraveyardGrow { .. } | E::TakeContestedLand { .. } | E::ExileSpellLinked { .. }
        | E::LookTopExileOneFaceDownMayPlay { .. } | E::ExileTopMayCastFreeIfNonland { .. }
        | E::ExileTopOfEachLibraryMayPlayForLife { .. } | E::ManifestTopOfLibraryUnderYou { .. }
        | E::CounterAllAbilitiesOf { .. } | E::CounterOpponentsSpellsAndAbilities { .. }
        | E::ReturnCommandersToCommandZone { .. } | E::ExchangeSpellAndCreatureControl { .. }
        | E::ChooseCardTypeAmongForSource { .. } | E::NextSpellGainsConvokeThisTurn { .. } | E::ExchangeTextBoxes { .. }
        | E::KeepUnspentColorManaThisTurn { .. } | E::NextInstantOrSorceryGainsStormThisTurn { .. }
        | E::NextSpellGainsImproviseThisTurn { .. } | E::NextSpellHasFlashThisTurn { .. }
        | E::NextMatchingSpellHasFlashThisTurn { .. } | E::NextCreatureSpellHasFlashThisTurn { .. }
        | E::NextSpellOfChosenTypeHasFlashThisTurn { .. } | E::RevealUntilPutAttachedElseHand { .. }
        | E::SearchAuraAttachToSource { .. } | E::GrantExtraLoyaltyActivations { .. }
        | E::GuessManaValueAboveElseCastFree { .. } | E::GuessManaValueAgainstValue { .. } | E::CopySpellNonLegendary { .. }
        | E::AddOneOfAChosenCounterToEach { .. }
        | E::OpponentChoosesXFromHandCastOneFree { .. } => 42,
        E::ExileTopAndGrantMayPlay { .. } | E::ExileTopLandTokenElseMayPlay { .. }
        | E::ExileTopFaceDownPlayIfYouControl { .. } | E::ExileTopFaceDownGrantPlay { .. }
        | E::AsEntersExileFromYourGraveyard { .. } | E::BecomeCopyOfExiledCard { .. } | E::LookTopMayBottomAllElse { .. }
        | E::ReturnEachUnlessPays { .. } | E::SacrificeEachUnlessPays { .. } | E::TopTwoGraveyardOpponentSplits { .. }
        | E::LockActivatedAbilitiesThisTurn { .. } | E::DestroyEachUnlessPaysLife { .. }
        | E::WaiveShroudForPlayerThisTurn { .. } | E::CreateTokenReturnSelfWhenItDies { .. } | E::AtEndOfCombat { .. }
        | E::AtNextEndStep { .. } | E::Unattach { .. } | E::ReduceEquipCost { .. } | E::AtYourNextUpkeep { .. }
        | E::AtNextTurnsUpkeep { .. } | E::ReturnToOwnersHandAtNextEndStep { .. } | E::SacrificeAtNextEndStep { .. }
        | E::DestroyAtNextEndStep { .. } | E::LookTopPutOneOnBottom { .. } | E::ExileAtNextEndStep { .. }
        | E::ExileAtNextEndStepUnless { .. } | E::SacrificeSourceUnlessSacrificeTotalPower { .. }
        | E::DiscardUnlessPutCardOnTop { .. } | E::DoubleCombatDamageToCreaturesThisTurn { .. }
        | E::AssignsNoCombatDamageThisTurn { .. } | E::SacrificeAtNextUpkeep { .. } | E::ExileAtYourNextUpkeep { .. }
        | E::EncoreTokens { .. } | E::RevealFiveDraftAgainstOpponent { .. }
        | E::LookTopTakeOneDeployLandsRestGraveyard { .. } | E::ExileEachTopFreePlayLesser { .. }
        | E::UntargetableByYourOpponentsThisTurn { .. } => 43,
        E::LoseCardTypeUntilEot { .. } | E::AddCardTypeIndefinitely { .. } | E::AuraSwapFromHand { .. }
        | E::PreventNextDamageByTargetMintMites { .. } | E::AddCounterOfPresentKind { .. } | E::BecomeTreasure { .. }
        | E::GainAllActivatedAbilitiesOf { .. } | E::BottomThenRevealUntilCreature { .. }
        | E::ExileTopGreatestManaValueTakesExtraTurn { .. } | E::GainActivatedAbility { .. }
        | E::IgnoreOpponentHexproofThisTurn { .. } | E::LegendRuleOffThisTurn { .. } | E::NextEntriesEnterAsCopy { .. }
        | E::GrantMayPlay { .. } | E::GrantMayPlayForLife { .. } | E::StampMayPlaySurcharge { .. }
        | E::LockSpellsAfterGrantedCast { .. } | E::AddCounterOfTriggerKind { .. } | E::EntersTappedAfterGrantedPlay { .. }
        | E::AffinityAfterGrantedCast { .. } | E::BottomInsteadAfterGrantedCast { .. } | E::OneCastPerTurnAmongGranted { .. }
        | E::CapGrantedCastsAtCast { .. } | E::GrantedCastOnly { .. } | E::PlaysAmongGranted { .. }
        | E::OneCastAmongGranted { .. } | E::Cascade { .. } | E::CopySpellForEachOtherOpponent { .. }
        | E::CopySpellOntoAnotherOpponentsPermanent { .. } | E::ExileAllThenTokenPerPlayerByPower { .. }
        | E::EachPlayerDrawsDamageTheyDealtToSource { .. } | E::RevealTopMayCastOneFree { .. }
        | E::RevealUntilMayCastFree { .. } | E::RevealTopCastOrLandElseDraw { .. } | E::RevealTopMayCastFreeKeepOnTop { .. }
        | E::ExileTopUntilMatching { .. }
        | E::Ripple { .. } => 44,
        E::Discover { .. } | E::ExileTopUntilNonlandMayPlay { .. } | E::CollectEvidence { .. } | E::CollectEvidenceX { .. }
        | E::Forage { .. } | E::CastWithoutPayingImmediate { .. } | E::CastImmediateAnyManaType { .. }
        | E::CastImmediateForLife { .. } | E::CastCopyForCost { .. } | E::CastImmediatePayingExtra { .. }
        | E::CastAnyOrderWithoutPaying { .. } | E::MayCastFromHandOrGraveyardForLife { .. }
        | E::GraveyardCardsGainUnearthThisTurn { .. } | E::CastFromHandWithoutPaying { .. } | E::Tribute { .. }
        | E::RegisterParadigm { .. } => 45,
        E::CastFreeParadigmCopy { .. } | E::Cipher { .. } | E::CreateEmblem { .. } | E::CapSpellsThisTurn { .. }
        | E::StaticsThisTurn { .. } | E::StaticsUntilYourNextTurn { .. } | E::TriggersThisTurn { .. }
        | E::TriggersUntilYourNextTurn { .. } | E::SkipTurns { .. } | E::SkipNextCombatPhase { .. }
        | E::SkipCombatPhasesOfNextTurn { .. } | E::TakeExtraTurn { .. } | E::PowerUpLockedDuringExtraTurn { .. }
        | E::SetSchemeInMotionAgain { .. } | E::NextSchemesSetInMotion { .. } | E::LockUntilYourNextTurn { .. } | E::MayTapTotalPower { .. }
        | E::NoSchemesDuringExtraTurn { .. } | E::AdditionalCombatPhase { .. } | E::ChooseCombatThisTurn { .. }
        | E::ChooseBlocksThisTurn { .. } | E::ChooseBlocksThisCombat { .. } | E::AdditionalCombatPhaseAfterMain { .. }
        | E::AdditionalCombatPhaseOnly { .. } | E::AdditionalEndStep { .. } | E::AdditionalBeginningPhase { .. }
        | E::AdditionalStepAfterPhase { .. } | E::RetireCommanders { .. } | E::AdditionalUpkeepStep { .. }
        | E::UnlockRoomDoor { .. } | E::LockOrUnlockRoomDoor { .. } | E::OnlyTargetsCanAttackNextCombat { .. }
        | E::CantAttackThisCombatExcept { .. } | E::AtTheAddedCombat { .. } | E::AtEachCombatThisTurn { .. }
        | E::WinGame { .. } | E::HighestLifeWinsElseDraw { .. } | E::LoseGame { .. } | E::GrantExtraLandPlay { .. } => 46,
    }
}
