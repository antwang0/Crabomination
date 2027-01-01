//! Whom an effect on a target player is for. `player_slot_is_hostile` (`query.rs`) is what duel bots were trained under and
//! names the plain shapes; these two are read beside it in pods, where Persecute and Worst Fears went to their own caster and
//! a cascaded Walk the Aeons to an opponent.

use super::{Effect, PlayerRef, Selector, Value, ZoneDest};
use crate::card::{Keyword, Zone};

fn is(who: &PlayerRef, slot: u8) -> bool {
    match who {
        PlayerRef::Target(n) => *n == slot,
        PlayerRef::ControllerOf(s) => matches!(&**s, Selector::TargetFiltered { slot: n, .. } if *n == slot),
        _ => false,
    }
}

fn names(who: &Selector, slot: u8) -> bool {
    match who {
        Selector::Target(n) | Selector::TargetFiltered { slot: n, .. } => *n == slot,
        Selector::Player(p) => is(p, slot),
        _ => false,
    }
}

/// The player's whole board, or what of it a filter takes.
fn board(what: &Selector, slot: u8) -> bool {
    matches!(what, Selector::ControlledBy { who, .. } if is(who, slot))
}

/// Cards of the player's hand, or of their graveyard.
fn cards_in(what: &Selector, zone: Zone, slot: u8) -> bool {
    matches!(what, Selector::CardsInZone { who, zone: z, .. } if *z == zone && is(who, slot))
}

fn harms(e: &Effect, s: u8) -> bool {
    match e {
        // Turns, steps, spells and lands they don't get.
        Effect::ControlPlayerNextTurn { who }
        | Effect::LoseGame { who }
        | Effect::SkipNextCombatPhase { who, .. }
        | Effect::SkipTurns { who, .. }
        | Effect::PlayerCantCastMatchingThisTurn { who, .. }
        | Effect::PlayerCantActivateNonManaAbilitiesThisTurn { who }
        | Effect::PlayerCantActivateAbilitiesThisTurn { who }
        | Effect::SilencePlayersThisTurn { who }
        | Effect::StaggerPlayerUntilYourNextTurn { who } => is(who, s),
        Effect::SkipPlayerDrawStep { player } | Effect::SkipPlayerUntapStep { player } | Effect::PlayerCantPlayLandsThisTurn { player } => is(player, s),
        Effect::RedirectDrawsThisTurn { from } => is(from, s),
        // Cards out of a library, a hand or a graveyard.
        Effect::SearchPickedBy { who, picker: PlayerRef::You, to, .. } => is(who, s) && !matches!(to, ZoneDest::Hand(_)),
        Effect::NameCardRevealUntilThenBin { who }
        | Effect::NameCardThenRevealTopBin { who }
        | Effect::SearchTheirLibraryAgainstNamedCard { who }
        | Effect::ExileLibraryExceptBottom { who, .. }
        | Effect::LookTopMayPayLifeToBin { who, .. }
        | Effect::LookTopExileOneFaceDownMayPlay { who, .. }
        | Effect::Fateseal { who, .. }
        | Effect::ChooseColorThenDiscardMatching { who }
        | Effect::DiscardUnlessKind { who, .. }
        | Effect::ExileFromGraveyard { who, .. }
        | Effect::ManifestFromGraveyard { who, .. } => is(who, s),
        Effect::ExileTopFaceDownGrantPlay { library, grantee, .. } => is(library, s) && !is(grantee, s),
        Effect::LookExileAnyNumberRestBack { who, .. }
        | Effect::RevealLibraryNamedCountPunish { who, .. }
        | Effect::RevealRandomFromHand { who }
        | Effect::AddRadCounters { who, .. }
        | Effect::LoseHalfLife { who, .. }
        | Effect::AttackIfAbleDuringTheirNextTurn { who }
        | Effect::SacrificeGreatestMV { who, .. } => names(who, s),
        Effect::ChooseOneAmong { what, chosen, .. } | Effect::ChooseSomeAmong { what, chosen, .. } => {
            (cards_in(what, Zone::Hand, s) || board(what, s)) && !matches!(&**chosen, Effect::Untap { .. })
        }
        Effect::Move { what, to } => match to {
            ZoneDest::Exile | ZoneDest::Graveyard => board(what, s) || cards_in(what, Zone::Graveyard, s) || cards_in(what, Zone::Hand, s),
            _ => false,
        },
        Effect::Exile { what } | Effect::SeparateIntoPiles { what, .. } => board(what, s),
        Effect::GainControl { what, to: None | Some(PlayerRef::You), .. } => board(what, s),
        Effect::DealDamage { to, .. } => board(to, s),
        Effect::ForEach { selector, body } => board(selector, s) && matches!(&**body, Effect::DealDamage { .. } | Effect::DealDamageEqualToPower { .. }),
        Effect::AsPlayer { who, body } => {
            is(who, s) && matches!(&**body, Effect::GrantKeywordToMatchingThisTurn { keyword: Keyword::MustAttack, .. } | Effect::ExileChosenFromHand { .. })
        }
        _ => false,
    }
}

fn gifts(e: &Effect, s: u8) -> bool {
    match e {
        Effect::TakeExtraTurn { who, .. }
        | Effect::AddMana { who, .. }
        | Effect::CreateEmblem { who, .. }
        | Effect::CreateToken { who, .. }
        | Effect::Search { who, .. }
        | Effect::ShuffleGraveyardIntoLibrary { who }
        | Effect::ShuffleFilteredGraveyardIntoLibrary { who, .. }
        | Effect::TopOfGraveyardToLibraryTop { who, .. } => is(who, s),
        Effect::WaiveShroudForPlayerThisTurn { player } => is(player, s),
        Effect::Draw { who, .. } | Effect::GainLife { who, .. } => names(who, s),
        Effect::PumpPT { what, power: Value::Const(p), toughness: Value::Const(t), .. } => board(what, s) && *p >= 0 && *t >= 0,
        _ => false,
    }
}

/// Whether `f` holds somewhere in `e`, counting of a "choose two" the modes a headless seat picks.
fn somewhere(e: &Effect, f: &impl Fn(&Effect) -> bool) -> bool {
    match e {
        Effect::ChooseN { picks, modes, .. } => picks.iter().filter_map(|&i| modes.get(i as usize)).any(|m| somewhere(m, f)),
        _ => e.any_nested(f),
    }
}

impl Effect {
    /// What `mode` of a modal effect does, or the whole of any other.
    fn in_mode(&self, mode: Option<usize>) -> &Effect {
        match (self, mode) {
            (Effect::ChooseMode(modes), Some(m)) => modes.get(m).unwrap_or(self),
            _ => self,
        }
    }

    /// Takes something from the player in `slot` and gives them nothing for it.
    pub fn harms_player_slot(&self, slot: u8, mode: Option<usize>) -> bool {
        let e = self.in_mode(mode);
        somewhere(e, &|e| harms(e, slot)) && !somewhere(e, &|e| gifts(e, slot))
    }

    /// Gives the player in `slot` something and takes nothing.
    pub fn gifts_player_slot(&self, slot: u8, mode: Option<usize>) -> bool {
        let e = self.in_mode(mode);
        somewhere(e, &|e| gifts(e, slot)) && !somewhere(e, &|e| harms(e, slot)) && !e.player_slot_is_hostile(slot, None)
    }
}
