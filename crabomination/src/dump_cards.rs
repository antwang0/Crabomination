//! `dump_cards`' body: every card definition from the catalog, as JSON or one
//! scan-shaped TSV row a card. The bin prints it; `structural_audit` feeds it to
//! `scripts/audit_gates.py` in-process.
use crate::fxhash::HashSet;

use crate::card::{CardDefinition, CardType, Keyword, Supertype};
use crate::catalog::all_known_factories;
use crate::mana::{ManaCost, ManaSymbol};
use serde::Serialize;

#[derive(Serialize)]
struct CardSummary {
    name: String,
    mana_cost: String,
    cmc: u32,
    card_types: Vec<String>,
    supertypes: Vec<String>,
    creature_types: Vec<String>,
    land_types: Vec<String>,
    power: Option<i32>,
    toughness: Option<i32>,
    keywords: Vec<String>,
    base_loyalty: Option<u32>,
}

fn format_mana_cost(cost: &ManaCost) -> String {
    cost.symbols
        .iter()
        .map(|sym| match sym {
            ManaSymbol::Colored(c) => format!("{{{}}}", c.short_name()),
            ManaSymbol::Generic(n) => format!("{{{}}}", n),
            ManaSymbol::Colorless(n) => "{C}".repeat(*n as usize),
            ManaSymbol::Hybrid(a, b) => format!("{{{}/{}}}", a.short_name(), b.short_name()),
            ManaSymbol::Phyrexian(c) => format!("{{{}/P}}", c.short_name()),
            ManaSymbol::PhyrexianHybrid(a, b) => {
                format!("{{{}/{}/P}}", a.short_name(), b.short_name())
            }
            ManaSymbol::MonoHybrid(n, c) => format!("{{{}/{}}}", n, c.short_name()),
            ManaSymbol::ColorlessHybrid(c) => format!("{{C/{}}}", c.short_name()),
            ManaSymbol::Snow => "{S}".to_string(),
            ManaSymbol::X => "{X}".to_string(),
        })
        .collect()
}

fn keyword_name(kw: &Keyword) -> Option<String> {
    // Only emit keywords that Scryfall also tracks as a keyword ability.
    // Non-standard or engine-internal keywords are skipped.
    let s = match kw {
        Keyword::Flying => "Flying",
        Keyword::Reach => "Reach",
        Keyword::Menace => "Menace",
        Keyword::Haste => "Haste",
        Keyword::Vigilance => "Vigilance",
        Keyword::FirstStrike => "First strike",
        Keyword::DoubleStrike => "Double strike",
        Keyword::LastStrike => "Last strike",
        Keyword::TripleStrike => "Triple strike",
        Keyword::AlphaStrike => "Alpha strike",
        Keyword::Trample => "Trample",
        Keyword::TrampleOverPlaneswalkers => "Trample over planeswalkers",
        Keyword::Lifelink => "Lifelink",
        Keyword::Deathtouch => "Deathtouch",
        Keyword::Indestructible => "Indestructible",
        Keyword::Hexproof => "Hexproof",
        Keyword::HexproofFromColor(_) => "Hexproof from",
        Keyword::HexproofFromItsColors => "Hexproof from each of its colors",
        Keyword::HexproofFromMonocolored | Keyword::HexproofFromMulticolored => "Hexproof from",
        Keyword::HexproofExceptColors(_) => "Hexproof except",
        Keyword::ShroudExceptColors(_) => "Shroud except",
        Keyword::HexproofFromAbilities => "Hexproof from abilities",
        Keyword::HexproofFromInstants => "Hexproof from instants",
        Keyword::HexproofFromCardTypes(_) => "Hexproof from",
        Keyword::Shroud => "Shroud",
        Keyword::Flash => "Flash",
        Keyword::Defender => "Defender",
        Keyword::Decayed => "Decayed",
        Keyword::Persist => "Persist",
        Keyword::Undying => "Undying",
        Keyword::Augment => "Augment",
        Keyword::Cascade => "Cascade",
        Keyword::Epic => "Epic",
        Keyword::Assist => "Assist",
        Keyword::Prismatic => "Prismatic",
        Keyword::Convoke => "Convoke",
        Keyword::Improvise => "Improvise",
        Keyword::TapCreaturesForGeneric => "Tap creatures for {1} each",
        Keyword::Delve => "Delve",
        Keyword::Storm => "Storm",
        Keyword::SplitSecond => "Split second",
        Keyword::Gravestorm => "Gravestorm",
        Keyword::SpellStorm => "SpellStorm",
        Keyword::CantBeCopied => "Can't be copied",
        Keyword::Prowess => "Prowess",
        Keyword::CounterFirstTargetingEachTurn => "Counters first targeting each turn",
        Keyword::Infect => "Infect",
        Keyword::Wither => "Wither",
        Keyword::Toxic(_) => "Toxic",
        Keyword::Modular(_) => "Modular",
        Keyword::Sunburst => "Sunburst",
        Keyword::Poisonous(_) => "Poisonous",
        Keyword::Compleated => "Compleated",
        Keyword::Changeling => "Changeling",
        Keyword::Companion => "Companion",
        Keyword::Partner => "Partner",
        Keyword::PartnerWith(_) => "Partner with",
        Keyword::AlsoCommander(_) => "Shares the command zone",
        Keyword::PartnerLabel(_) => "Partner—[text]",
        Keyword::ChooseABackground => "Choose a Background",
        Keyword::DoctorsCompanion => "Doctor's companion",
        Keyword::Daybound => "Daybound",
        Keyword::Nightbound => "Nightbound",
        Keyword::Phasing => "Phasing",
        Keyword::CantPhaseOut => "Can't phase out",
        Keyword::Banding => "Banding",
        Keyword::BandsWithOther(_) => "Bands with other",
        Keyword::Retrace => "Retrace",
        Keyword::Escape(_, _) => "Escape",
        Keyword::Shadow => "Shadow",
        Keyword::Horsemanship => "Horsemanship",
        Keyword::Intimidate => "Intimidate",
        Keyword::Skulk => "Skulk",
        Keyword::CanBlockShadow => "Can block shadow",
        Keyword::CanBlockLandwalkers => "Can block landwalkers",
        Keyword::CanBlockCreatureTypeAsThoughReach(_) => "Can block a creature type as though it had reach",
        Keyword::SpaceSculptor => "Space sculptor",
        Keyword::Fear => "Fear",
        Keyword::Rebound => "Rebound",
        Keyword::BedtimeStory => return None,
        Keyword::Exert | Keyword::ExertOncePerTurn => "Exert",
        Keyword::Dredge(_) => "Dredge",
        Keyword::Crew(_) => "Crew",
        Keyword::Saddle(_) => "Saddle",
        Keyword::Casualty(_) => "Casualty",
        Keyword::Soulbond => "Soulbond",
        Keyword::ControllerCantLoseGame => "You can't lose the game",
        Keyword::StartYourEngines => "Start your engines!",
        Keyword::Devoid => "Devoid",
        Keyword::Annihilator(_) => "Annihilator",
        Keyword::Firebending(_)
        | Keyword::FirebendingPower
        | Keyword::FirebendingCreaturesYouControl
        | Keyword::FirebendingExperience => "Firebending",
        Keyword::Sneak(_) => "Sneak",
        Keyword::Bloodthirst(_) => "Bloodthirst",
        Keyword::Devour(_) => "Devour",
        Keyword::Flanking => "Flanking",
        Keyword::Bushido(_) => "Bushido",
        Keyword::Melee => "Melee",
        Keyword::Absorb(_) => "Absorb",
        Keyword::Rampage(_) => "Rampage",
        Keyword::Frenzy(_) => "Frenzy",
        Keyword::Ward(_) => "Ward",
        Keyword::Flashback(_) => "Flashback",
        Keyword::FlashbackTap { .. } => "Flashback",
        Keyword::JumpStart => "Jump-start",
        Keyword::GraveyardCast | Keyword::ExileCast => return None,
        Keyword::Kicker(_) => "Kicker",
        Keyword::Multikicker(_) => "Multikicker",
        Keyword::Buyback(_) => "Buyback",
        Keyword::Echo(_) | Keyword::EchoDiscard | Keyword::EchoLifeTotal | Keyword::EchoSacrifice { .. } => "Echo",
        Keyword::ProtectionFromCardType(_) => "Protection",
        Keyword::DoesntUntapWhileCounter(_)
        | Keyword::MayChooseNotToUntap
        | Keyword::DamageToThisGoesToItsController => return None,
        Keyword::CumulativeUpkeep(_) => "Cumulative upkeep",
        Keyword::Fading(_) => "Fading",
        Keyword::Vanishing(_) => "Vanishing",
        Keyword::Impending(_) => "Impending",
        Keyword::Cycling(_) => "Cycling",
        Keyword::Splice(_, _) | Keyword::SpliceOntoInstantOrSorcery(_) => "Splice",
        Keyword::CyclingLife(_) | Keyword::CyclingSacrifice(_) => "Cycling",
        Keyword::Entwine(_) => "Entwine",
        Keyword::Landcycling(_, _) => "Landcycling",
        Keyword::Typecycling(_) => "Typecycling",
        Keyword::Madness(_) => "Madness",
        Keyword::Mayhem(_) => "Mayhem",
        Keyword::Harmonize(_) => "Harmonize",
        Keyword::Morph(_) | Keyword::MorphCost(_) => "Morph",
        Keyword::Megamorph(_) => "Megamorph",
        Keyword::Disguise(_) => "Disguise",
        Keyword::Disturb(_) => "Disturb",
        Keyword::Reinforce(_, _) => "Reinforce",
        Keyword::Equip(_) => "Equip",
        Keyword::Reconfigure(_) => "Reconfigure",
        Keyword::Offspring(_) => "Offspring",
        Keyword::Squad(_) => "Squad",
        Keyword::Replicate(_) => "Replicate",
        Keyword::ReplicateEnergy(_) | Keyword::ReplicateTap(_) => "Replicate",
        Keyword::Conspire => "Conspire",
        Keyword::Fortify(_) => "Fortify",
        Keyword::Protection(_)
        | Keyword::ProtectionFromColoredSpells
        | Keyword::ProtectionFromSpells
        | Keyword::ProtectionFromCreatureType(_)
        | Keyword::ProtectionFromMatching(_)
        | Keyword::ProtectionFromSpellSubtype(_)
        | Keyword::ProtectionFromManaValueExcept(_)
        | Keyword::ProtectionFromManaValueParity { .. }
        | Keyword::ProtectionFromMulticolored
        | Keyword::ProtectionFromMonocolored
        | Keyword::ProtectionFromInstants
        | Keyword::ProtectionFromOwnColors
        | Keyword::ProtectionFromColorsOutsideCommanderIdentity
        | Keyword::ProtectionFromEverything
        | Keyword::ProtectionFromChosenPlayer
        | Keyword::ProtectionFromEachOpponent => "Protection",
        Keyword::Landwalk(lt) => {
            return Some(format!("{:?}walk", lt));
        }
        Keyword::LandwalkFiltered(_)
        | Keyword::DomainLandwalk
        | Keyword::LegendaryLandwalk => "Landwalk",
        // Engine-internal keywords with no Scryfall equivalent:
        // (CantBlock is a card-text restriction, not a Scryfall-tagged
        // keyword, so it's filtered the same way as Unblockable.)
        Keyword::CantBeTargetedByAuras
        | Keyword::CantBeTargetedBySpells
        | Keyword::SurvivesSplitLethalDamage
        | Keyword::SurvivesZeroToughness
        | Keyword::StaysOneOne
        | Keyword::CommanderNinjutsuTaxed
        | Keyword::DamageBecomesMinusCounters
        | Keyword::Regenerate(_) | Keyword::Unblockable | Keyword::CantBeCountered
        | Keyword::Recursion | Keyword::Inspired | Keyword::CantBlock | Keyword::CantBeSacrificed | Keyword::CantBeSuspected | Keyword::CantCrew
        | Keyword::CantBlockPowerAtLeast(_)
        | Keyword::CantBlockPowerAtMost(_)
        | Keyword::CantBlockMatching(_)
        | Keyword::CantBlockAuraControllers
        | Keyword::CantBlockPowerAtLeastOwnToughness
        | Keyword::CantActivateTapAbilities
        | Keyword::CantBlockGreaterPowerThanSelf
        | Keyword::CanBlockAdditional(_)
        | Keyword::CanBlockAnyNumber
        | Keyword::CantAttack | Keyword::CantBeAttacked | Keyword::CantActivateAbilities
        | Keyword::CantActivateNonManaAbilities
        | Keyword::MustBeBlocked | Keyword::MustBeBlockedByAtLeast(_) | Keyword::AllMustBlock
        | Keyword::MustAttack | Keyword::MustBlock | Keyword::MustAttackOrBlock | Keyword::MustBlockEach
        | Keyword::MustAttackIfAnotherAttacks
        | Keyword::MustAttackChosenPlayer
        | Keyword::CantBlockCreatureType(_)
        | Keyword::AssignsDamageAsThoughUnblocked
        | Keyword::MustAssignDamageAsThoughUnblocked
        | Keyword::CantAttackUnlessDefenderIsMonarch
        | Keyword::CanAttackOnlyIfDefenderControls(_)
        | Keyword::CanAttackOnlyIfYouControl(_)
        | Keyword::CantAttackOrBlockUnlessYouControlCount { .. }
        | Keyword::CantAttackOrBlockUnlessEvenCounters
        | Keyword::CantAttackOrBlockUnlessHandSizeAtMost(_)
        | Keyword::CantAttackOrBlockUnlessAHandIsEmpty
        | Keyword::CantAttackOrBlockUnlessCardsInExile(_)
        | Keyword::CantAttackOrBlockUnlessDelirium
        | Keyword::CantAttackOrBlockUnlessPay(_)
        | Keyword::CantAttackUnlessPay(_)
        | Keyword::CantAttackUnlessPayPerCounter(_)
        | Keyword::DoesntUntapIfAttackedLastTurn
        | Keyword::CantBeTargetedBySpellsUnlessAttackedOrBlocked
        | Keyword::CantAttackOrBlockUnlessPayPerCounter(_)
        | Keyword::CantAttackOrBlockUnlessPayPerCardInEnchanterHand
        | Keyword::CantAttackOrBlockUnlessPayPerPermanent(_)
        | Keyword::AttackBlockCostTapAnother(_)
        | Keyword::AttackCostSacrifice(_, _)
        | Keyword::LivingMetal
        | Keyword::CantAttackOrBlockUnlessCreatureDiedThisTurn
        | Keyword::CantAttackOrBlockUnlessDescend(_)
        | Keyword::CantAttackOrBlockUnlessCityBlessing
        | Keyword::AttacksAlone | Keyword::CantAttackAlone | Keyword::CantAttackOrBlockAlone
        | Keyword::CantAttackUnlessOthersAttack(_) | Keyword::CantBlockUnlessOthersBlock(_) | Keyword::CantAttackUnlessCastCreatureThisTurn
        | Keyword::CantAttackUnlessLandTypeOnBattlefield(_)
        | Keyword::CantAttackUnlessDefenderControlsLandType(_)
        | Keyword::CantAttackUnlessLandCount(_, _)
        | Keyword::CantAttackUnlessOpponentDamaged
        | Keyword::CantAttackUnlessMoreLandsThanDefender
        | Keyword::CantBlockUnlessMoreLandsThanAttacker
        | Keyword::CantAttackUnlessGreaterPowerAttacks
        | Keyword::CantBlockUnlessGreaterPowerBlocks
        | Keyword::CantAttackIfDefenderHasUntappedLand
        | Keyword::CantAttackIfDefenderControls(_)
        | Keyword::CantAttackAuraController
        | Keyword::CantAttackPlayerAttackedThisTurn
        | Keyword::AttackTriggerQuestCopy
        | Keyword::CantAttackPlayer(_)
        | Keyword::CantAttackOwner
        | Keyword::CantAttackIfAttackedLastTurn
        | Keyword::CantBlockIfYouHaveUntappedLand
        | Keyword::CantAttackUnlessDefenderGraveyardAtLeast(_)
        | Keyword::CantAttackUnlessDefenderPoisoned
        | Keyword::CantBlockUnlessHandSizeAtLeast(_)
        | Keyword::CantAttackUnlessMoreCreaturesThanDefender
        | Keyword::CantBlockUnlessMoreCreaturesThanAttacker
        | Keyword::DealsNoCombatDamage | Keyword::CombatDamageItDealsPrevented | Keyword::DealsNoDamage | Keyword::TapsOnlyToAttack | Keyword::AssignsCombatDamageByToughness
        | Keyword::AssignsCombatDamageByGreaterToughness
        | Keyword::AssignsCombatDamageByManaValue
        | Keyword::AssignsCombatDamageAsThoughPowerPositive
        | Keyword::DividesCombatDamageAmongDefenders
        | Keyword::AssignsUnblockedDamageToOneDefender
        | Keyword::PreventDamageFromMatching(_)
        | Keyword::CantBeTargetedByAbilitiesFromMatching(_)
        | Keyword::CantBeTargetedBySpellsMatching(_)
        | Keyword::CantBeTargetedByOpponentSpellsMatching(_)
        | Keyword::CantBeBlockedExceptBy(_) | Keyword::CantBeBlockedBy(_)
        | Keyword::CantBeBlockedExceptByWhilePowerAtMost(_, _)
        | Keyword::CantBeBlockedByMoreThanOne | Keyword::CantBeBlockedExceptByN(_)
        | Keyword::CantBeBlockedByPowerLess
        | Keyword::CantBeBlockedByPowerAtMost(_)
        | Keyword::CantBeBlockedByCreatureType(_)
        | Keyword::CantBeBlockedByPowerAtLeast(_)
        | Keyword::AttacksAsThoughNoDefender | Keyword::AttacksAsThoughHaste
        | Keyword::CantBeBlockedIfControllerCastSpells(_)
        | Keyword::CantBeBlockedIfDefenderControls(_)
        | Keyword::CantBeBlockedIfDefenderHasMostCreatures
        | Keyword::SplitSecondIfKicked
        | Keyword::PaidNotKicked
        | Keyword::UntapsByRemoving(_)
        | Keyword::CantBeBlockedUnlessDefenderSharedType(_)
        | Keyword::CantBeBlockedUnlessAttackingOwner
        | Keyword::CantBeEquipped
        | Keyword::AttackCostBounce(_)
        | Keyword::CantBeBlockedByPowerLessThanCount(_)
        | Keyword::CantBeBlockedByPowerLessThanGreatestAmong(_)
        | Keyword::UnblockableWhilePowerOrToughnessAtMost(_)
        | Keyword::UnblockableWhilePowerAtMost(_)
        | Keyword::CantBeBlockedUnlessAllBlock
        | Keyword::HexproofUnlessAttackingOrBlocking
        | Keyword::CanBlockOnlyFlying
        | Keyword::CantBeCounteredIfXAtLeast(_)
        | Keyword::CantBeCounteredIfCastCondition
        | Keyword::CantBeCounteredWhileCastCondition
        | Keyword::ProtectionFromCreatures | Keyword::UmbraArmor | Keyword::UmbraArmorWhileHostIsYours => return None,
        Keyword::Unleash => "Unleash",
        Keyword::Riot => "Riot",
        Keyword::Bargain => "Bargain",
        Keyword::Ninjutsu(_) => "Ninjutsu",
        Keyword::CommanderNinjutsu(_) => "Commander ninjutsu",
        Keyword::Suspend(..) => "Suspend",
        Keyword::SuspendAccelerant => "Suspend accelerant",
    };
    Some(s.to_string())
}

fn card_type_str(ct: &CardType) -> &'static str {
    match ct {
        CardType::Land => "Land",
        CardType::Creature => "Creature",
        CardType::Artifact => "Artifact",
        CardType::Enchantment => "Enchantment",
        CardType::Planeswalker => "Planeswalker",
        CardType::Battle => "Battle",
        CardType::Instant => "Instant",
        CardType::Sorcery => "Sorcery",
        CardType::Kindred => "Kindred",
        CardType::Vanguard => "Vanguard",
        CardType::Conspiracy => "Conspiracy",
        CardType::Scheme => "Scheme",
        CardType::Plane => "Plane",
        CardType::Phenomenon => "Phenomenon",
        CardType::Hero => "Hero",
    }
}

fn supertype_str(st: &Supertype) -> &'static str {
    match st {
        Supertype::Basic => "Basic",
        Supertype::Legendary => "Legendary",
        Supertype::Snow => "Snow",
        Supertype::World => "World",
        Supertype::Ongoing => "Ongoing",
        Supertype::Host => "Host",
        Supertype::Elite => "Elite",
    }
}

fn summarize(def: &CardDefinition) -> CardSummary {
    CardSummary {
        name: def.name.to_string(),
        mana_cost: format_mana_cost(&def.cost),
        cmc: def.cost.cmc(),
        card_types: def.card_types.iter().map(card_type_str).map(str::to_string).collect(),
        supertypes: def.supertypes.iter().map(supertype_str).map(str::to_string).collect(),
        creature_types: def
            .subtypes
            .creature_types
            .iter()
            .map(|ct| format!("{ct:?}"))
            .collect(),
        land_types: def
            .subtypes
            .land_types
            .iter()
            .map(|lt| format!("{lt:?}"))
            .collect(),
        power: def.is_creature().then_some(def.power),
        toughness: def.is_creature().then_some(def.toughness),
        keywords: def.keywords.iter().filter_map(keyword_name).collect(),
        base_loyalty: def.is_planeswalker().then_some(def.base_loyalty),
    }
}

/// Write the dump `args` (a full argv, flags after `[0]`) asks for to `out`.
pub fn dump(args: &[String], out: &mut dyn std::io::Write) -> std::io::Result<()> {
    let factories = all_known_factories();
    // `--grep NEEDLE`: one line per card whose `Debug` form contains NEEDLE,
    // `name\tdebug` — for oracle-vs-definition scans (step-trigger scopes).
    // `--shape`: `name\tstatic\tactivated\ttriggered\tloyalty\tspell` —
    // top-level ability counts, for "the printed text has abilities the
    // definition doesn't" scans (the `Debug` form nests token definitions).
    if args.iter().any(|a| a == "--shape") {
        let mut seen: HashSet<String> = HashSet::default();
        for factory in factories {
            let def = factory();
            if seen.insert(def.name.to_string()) {
                writeln!(out, 
                    "{}\t{}\t{}\t{}\t{}\t{}",
                    def.name,
                    def.static_abilities.len(),
                    def.activated_abilities.len(),
                    def.triggered_abilities.len(),
                    def.loyalty_abilities.len(),
                    u8::from(!matches!(def.effect, crate::effect::Effect::Noop)),
                )?;
            }
        }
        return Ok(());
    }
    // `--enters-with`: `name\tDebug(enters_with_counters)` for every card
    // that has one — the card's OWN field, not a nested token's
    // (`scripts/audit_enters_with.py` reads it against the oracle).
    if args.iter().any(|a| a == "--enters-with") {
        let mut seen: HashSet<String> = HashSet::default();
        for factory in factories {
            let def = factory();
            if let Some(ewc) = &def.enters_with_counters
                && seen.insert(def.name.to_string())
            {
                writeln!(out, "{}\t{:?}", def.name, ewc)?;
            }
        }
        return Ok(());
    }
    // `--pod`: the distinct card names across `pod::target_decks()`, one a
    // line — the scope for oracle-vs-definition scans of the Commander decks.
    if args.iter().any(|a| a == "--pod") {
        let mut names: Vec<String> = crate::pod::target_decks()
            .iter()
            .flat_map(|d| d.commanders.iter().chain(d.main.iter()))
            .map(|f| f().name.to_string())
            .collect();
        names.sort();
        names.dedup();
        for n in &names {
            writeln!(out, "{n}")?;
        }
        return Ok(());
    }
    // `--targets`: `name\tslots\tmin\tmodal` for every instant/sorcery —
    // the spell effect's declared target slots and required minimum
    // (`scripts/audit_target_counts.py`).
    if args.iter().any(|a| a == "--targets") {
        let mut seen: HashSet<String> = HashSet::default();
        for factory in factories {
            let def = factory();
            if !(def.is_instant() || def.is_sorcery()) || !seen.insert(def.name.to_string()) {
                continue;
            }
            let modal = format!("{:?}", def.effect).contains("ChooseMode");
            writeln!(out, 
                "{}\t{}\t{}\t{}",
                def.name,
                def.effect.target_slot_count(),
                def.effect.min_targets_in_mode(None).map_or("-".to_string(), |m| m.to_string()),
                u8::from(modal),
            )?;
        }
        return Ok(());
    }
    // `--ability-targets`: `name\twhere\tslots\trequires\tnested` for every
    // instant / sorcery spell effect and activated / triggered / loyalty
    // ability; `nested` is any target selector
    // anywhere in the tree (reflexive / modal bodies — `scripts/audit_ability_targets.py`).
    if args.iter().any(|a| a == "--ability-targets") {
        let mut seen: HashSet<String> = HashSet::default();
        for factory in factories {
            let def = factory();
            if !seen.insert(def.name.to_string()) {
                continue;
            }
            let mut rows: Vec<(String, &crate::effect::Effect)> = Vec::new();
            if def.is_instant() || def.is_sorcery() {
                rows.push(("spell0".into(), &def.effect));
            }
            rows.extend(def.activated_abilities.iter().enumerate().map(|(i, a)| (format!("activated{i}"), &a.effect)));
            rows.extend(def.triggered_abilities.iter().enumerate().map(|(i, t)| (format!("triggered{i}"), &t.effect)));
            rows.extend(def.loyalty_abilities.iter().enumerate().map(|(i, l)| (format!("loyalty{i}"), &l.effect)));
            for (w, e) in rows {
                let dbg = format!("{e:?}");
                let nested = dbg.contains("Target(")
                    || dbg.contains("TargetFiltered")
                    || e.any_nested(&|x| x.requires_target());
                writeln!(
                    out,
                    "{}\t{w}\t{}\t{}\t{}",
                    def.name,
                    e.target_slot_count(),
                    u8::from(e.requires_target()),
                    u8::from(nested)
                )?;
            }
        }
        return Ok(());
    }
    // `--effects`: `name\twhere\tDebug(effect)`, one line per spell effect /
    // activated / triggered / loyalty ability — for per-ability scans
    // (`scripts/audit_slot_reuse.py`).
    if args.iter().any(|a| a == "--effects") {
        use crate::effect::Effect;
        let mut seen: HashSet<String> = HashSet::default();
        for factory in factories {
            let def = factory();
            if !seen.insert(def.name.to_string()) {
                continue;
            }
            if !matches!(def.effect, Effect::Noop) {
                writeln!(out, "{}\tspell\t{:?}", def.name, def.effect)?;
            }
            for (i, a) in def.activated_abilities.iter().enumerate() {
                writeln!(out, "{}\tactivated{i}\t{:?}", def.name, a.effect)?;
            }
            for (i, t) in def.triggered_abilities.iter().enumerate() {
                writeln!(out, "{}\ttriggered{i}\t{:?}", def.name, t.effect)?;
            }
            for (i, l) in def.loyalty_abilities.iter().enumerate() {
                writeln!(out, "{}\tloyalty{i}\t{:?}", def.name, l.effect)?;
            }
        }
        return Ok(());
    }
    // `--trigger-events`: `name\ttriggeredI\tDebug(event)\tDebug(effect)` —
    // the event carries the fire-time filter (CR 603.4 intervening "if":
    // `scripts/audit_intervening_if.py`).
    if args.iter().any(|a| a == "--trigger-events") {
        let mut seen: HashSet<String> = HashSet::default();
        for factory in factories {
            let def = factory();
            if !seen.insert(def.name.to_string()) {
                continue;
            }
            for (i, t) in def.triggered_abilities.iter().enumerate() {
                writeln!(out, "{}\ttriggered{i}\t{:?}\t{:?}", def.name, t.event, t.effect)?;
            }
        }
        return Ok(());
    }
    // `--activated`: `name\tindex\ttap\tuntap\tsac\tsorcery\tonce\tlife\tmv`
    // per printed activated ability (the card's own, not a token's) —
    // `scripts/audit_activated_costs.py` reads the cost flags against the oracle.
    if args.iter().any(|a| a == "--activated") {
        let mut seen: HashSet<String> = HashSet::default();
        for factory in factories {
            let def = factory();
            let mut faces = vec![def];
            if let Some(back) = faces[0].back_face.clone() {
                faces.push(*back);
            }
            for face in faces {
                if !seen.insert(face.name.to_string()) {
                    continue;
                }
                for (i, a) in face.activated_abilities.iter().enumerate() {
                    writeln!(out, 
                        "{}\t{i}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
                        face.name,
                        u8::from(a.tap_cost),
                        u8::from(a.untap_self_cost),
                        u8::from(a.sac_cost),
                        u8::from(a.sorcery_speed),
                        u8::from(a.once_per_turn),
                        a.life_cost,
                        a.mana_cost.cmc(),
                    )?;
                }
            }
        }
        return Ok(());
    }
    if let Some(i) = args.iter().position(|a| a == "--grep") {
        let needle = args.get(i + 1).expect("--grep NEEDLE");
        let mut seen: HashSet<String> = HashSet::default();
        for factory in factories {
            let def = factory();
            let dbg = format!("{def:?}");
            if dbg.contains(needle.as_str()) && seen.insert(def.name.to_string()) {
                writeln!(out, "{}\t{}", def.name, dbg)?;
            }
        }
        return Ok(());
    }
    let mut seen: HashSet<String> = HashSet::default();
    let mut cards: Vec<CardSummary> = Vec::new();

    for factory in factories {
        let def = factory();
        // Skip duplicate names (same card in multiple decks/cube).
        if seen.insert(def.name.to_string()) {
            cards.push(summarize(&def));
            // Also include MDFC back faces as separate entries.
            if let Some(back) = &def.back_face
                && seen.insert(back.name.to_string())
            {
                cards.push(summarize(back));
            }
        }
    }

    cards.sort_by(|a, b| a.name.cmp(&b.name));
    writeln!(out, "{}", serde_json::to_string_pretty(&cards).unwrap())?;
    Ok(())
}
