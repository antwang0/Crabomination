//! A headless seat's aim: a target the effect would do nothing to ranks last
//! ("gains flying" on what flies, "tap" on what is tapped, "destroy" on what is
//! indestructible). Pods; a duel keeps the picks its nets were trained on.

use crate::card::{CardId, CardInstance, CounterType, Keyword, Zone};
use crate::effect::{Effect, PlayerRef, Predicate, Selector, Value};
use crate::game::GameState;
use crate::game::effects::EffectContext;
use crate::game::types::Target;

/// The keywords that do nothing twice.
fn once_is_enough(k: &Keyword) -> bool {
    use Keyword::*;
    matches!(
        k,
        Flying | FirstStrike | DoubleStrike | Deathtouch | Haste | Hexproof | Indestructible | Lifelink | Menace | Reach
            | Shroud | Trample | Vigilance | Defender | Unblockable | CantBlock | CantAttack | MustAttack | Fear
            | Intimidate | Shadow | Horsemanship | Skulk
    )
}

fn is_slot_zero(what: &Selector) -> bool {
    matches!(what, Selector::Target(0) | Selector::TargetFiltered { slot: 0, .. })
}

fn is_player_zero(who: &Selector) -> bool {
    is_slot_zero(who) || matches!(who, Selector::Player(PlayerRef::Target(0)))
}

impl GameState {
    /// The opponent a headless seat aims a hostile `eff` at: `opp`, or the next worst that has something for it to take.
    /// An edict went to whoever had the fewest creatures, nobody's included.
    pub(crate) fn opponent_it_hurts(&self, eff: &Effect, seat: usize, opp: usize) -> usize {
        let idle = |q: usize| self.idle_on_player(eff, q) == Some(true);
        if !(self.players.len() > 2 && self.commander_game()) || !idle(opp) {
            return opp;
        }
        self.opponents_in_turn_order(seat)
            .filter(|&q| self.players[q].is_alive() && !idle(q))
            .max_by_key(|&q| (self.hostile_opponent_score(seat, q), std::cmp::Reverse(q)))
            .unwrap_or(opp)
    }

    /// Pods: the player of whom `eff` counts the most for its controller's cards, life or tokens. `None` when it counts
    /// nothing of a target player's, or costs its controller life by it (Corpse Augur).
    pub(crate) fn player_it_counts_most(&self, eff: &Effect, seat: usize) -> Option<usize> {
        fn counted(e: &Effect) -> Option<&Value> {
            match e {
                Effect::Seq(v) if v.iter().any(|e| matches!(e, Effect::LoseLife { who: Selector::You, .. })) => None,
                Effect::Seq(v) => v.iter().find_map(counted),
                Effect::TargetPlayerThen { then: body, .. } | Effect::ApplyToTargets { effect: body, max_targets: 1, .. } | Effect::MayDo { body, .. } => {
                    counted(body)
                }
                Effect::GainLife { who: Selector::You, amount } | Effect::Draw { who: Selector::You, amount } => Some(amount),
                Effect::CreateToken { who: PlayerRef::You, count, .. } => Some(count),
                Effect::AddEnergy(amount) => Some(amount),
                _ => None,
            }
        }
        if !(self.players.len() > 2 && self.commander_game()) {
            return None;
        }
        let amount = counted(eff).filter(|v| !matches!(v, Value::Const(_)))?;
        let of = |q: usize| {
            let ctx = EffectContext::for_ability(CardId(0), seat, Some(Target::Player(q)));
            self.evaluate_value(amount, &ctx)
        };
        let worth: Vec<(i32, bool, usize)> = self.living_seats().map(|q| (of(q), !self.same_team(q, seat), q)).collect();
        let least = worth.iter().map(|w| w.0).min()?;
        worth.into_iter().max_by_key(|&(n, foe, q)| (n, foe, std::cmp::Reverse(q))).filter(|w| w.0 > least).map(|w| w.2)
    }

    /// A player's gift is its caster's own, but there is nothing to shuffle back out of an empty graveyard: Endurance is then
    /// for somebody else's.
    pub(crate) fn gift_is_worth_keeping(&self, eff: &Effect, seat: usize) -> bool {
        let refill = |e: &Effect| matches!(e, Effect::ShuffleGraveyardIntoLibrary { .. } | Effect::ShuffleFilteredGraveyardIntoLibrary { .. });
        eff.gifts_player_slot(0, None) && !(self.players[seat].graveyard.is_empty() && eff.any_nested(&refill))
    }

    /// Whether `q` has any of the `ControlledBy` / `CardsInZone` a slot-0 player's `what` names. A hidden card may be anything.
    fn owns_any_of(&self, what: &Selector, q: usize) -> bool {
        match what {
            Selector::ControlledBy { filter, .. } => {
                self.battlefield.iter().any(|c| c.controller == q && self.evaluate_requirement_static_on(filter, c, q, None))
            }
            Selector::CardsInZone { zone: Zone::Graveyard, filter, .. } => {
                self.players[q].graveyard.iter().any(|c| self.evaluate_requirement_on_card(filter, c, q))
            }
            Selector::CardsInZone { zone: Zone::Hand, .. } => !self.players[q].hand.is_empty(),
            _ => true,
        }
    }

    /// Whether all `eff` does to its first target would be nothing to player `q`. `None`: `eff` says nothing of it.
    fn idle_on_player(&self, eff: &Effect, q: usize) -> Option<bool> {
        match eff {
            Effect::Seq(v) => v.iter().filter_map(|e| self.idle_on_player(e, q)).reduce(|a, b| a && b),
            Effect::TargetPlayerThen { then: body, .. }
            | Effect::ApplyToTargets { effect: body, .. }
            | Effect::MayDo { body, .. }
            | Effect::MayPickFromHand { body }
            | Effect::If { then: body, .. } => self.idle_on_player(body, q),
            Effect::Sacrifice { who, filter, .. } | Effect::SacrificeHalf { who, filter, .. } if is_player_zero(who) => Some(
                !self.battlefield.iter().any(|c| c.controller == q && self.evaluate_requirement_static_on(filter, c, q, None)),
            ),
            Effect::PlayerExilesPermanents { who: PlayerRef::Target(0), filter, .. } => {
                Some(!self.battlefield.iter().any(|c| c.controller == q && self.evaluate_requirement_static_on(filter, c, q, None)))
            }
            Effect::Discard { who, .. }
            | Effect::DiscardHalf { who, .. }
            | Effect::DiscardChosen { from: who, .. }
            | Effect::DiscardChosenFromRevealed { from: who, .. }
            | Effect::ExileChosenFromHand { from: who, .. }
            | Effect::ExileChosenUntilSourceLeaves { from: who, .. }
            | Effect::ExileFromHandTaxed { from: who, .. }
            | Effect::ExileFromHand { who, .. }
            | Effect::RevealRandomFromHand { who }
            | Effect::LookAtHand { who }
                if is_player_zero(who) =>
            {
                Some(self.players[q].hand.is_empty())
            }
            // "Draw a card / add mana for each card in target opponent's hand."
            Effect::RevealHand { who: PlayerRef::Target(0) }
            | Effect::Draw { amount: Value::HandSizeOf(PlayerRef::Target(0)), .. }
            | Effect::AddManaKeptThisTurnCount { amount: Value::HandSizeOf(PlayerRef::Target(0)), .. } => Some(self.players[q].hand.is_empty()),
            Effect::Mill { who, .. } | Effect::MillHalf { who, .. } if is_player_zero(who) => Some(self.players[q].library.is_empty()),
            Effect::ExilePlayerGraveyard { who: PlayerRef::Target(0), .. } | Effect::ExileFromGraveyard { who: PlayerRef::Target(0), .. } => Some(self.players[q].graveyard.is_empty()),
            // "… all creatures target player controls", "… all cards from target player's graveyard".
            Effect::Tap { what } | Effect::Destroy { what } | Effect::DestroyNoRegen { what } | Effect::Exile { what } | Effect::SkipNextUntap { what }
            | Effect::Move { what, .. } | Effect::PumpPT { what, .. } | Effect::DealDamage { to: what, .. } | Effect::LoseAllAbilities { what, .. }
            | Effect::SetBasePT { what, .. } | Effect::ChooseOneAmong { what, .. } | Effect::ChooseSomeAmong { what, .. }
            | Effect::MoveChosen { from: what, .. } | Effect::ForEach { selector: what, .. }
                if matches!(what, Selector::ControlledBy { who: PlayerRef::Target(0), .. } | Selector::CardsInZone { who: PlayerRef::Target(0), .. }) =>
            {
                Some(!self.owns_any_of(what, q))
            }
            // Life lost, damage, poison: nobody is past those.
            Effect::LoseLife { who, .. } | Effect::DealDamage { to: who, .. } if is_player_zero(who) => Some(false),
            e if e.requires_target() => Some(false),
            _ => None,
        }
    }

    /// Whether all `eff` does to its first target would be nothing to `c`.
    pub(crate) fn aim_is_idle(&self, eff: &Effect, c: &CardInstance, seat: usize) -> bool {
        (self.players.len() > 2 || self.commander_game()) && self.idle_on(eff, c, seat) == Some(true)
    }

    /// `None`: `eff` says nothing of the target.
    fn idle_on(&self, eff: &Effect, c: &CardInstance, seat: usize) -> Option<bool> {
        let has = |k: &Keyword| once_is_enough(k) && self.permanent_has_keyword(c.id, k);
        let every = |parts: &mut dyn Iterator<Item = Option<bool>>| {
            parts.fold(None, |all: Option<bool>, one| match (all, one) {
                (Some(a), Some(b)) => Some(a && b),
                (a, b) => a.or(b),
            })
        };
        match eff {
            Effect::Seq(v) | Effect::SlotGroups(v) | Effect::ChooseMode(v) => every(&mut v.iter().map(|e| self.idle_on(e, c, seat))),
            Effect::PlayerChoosesOne { options, .. } => every(&mut options.iter().map(|o| self.idle_on(&o.effect, c, seat))),
            Effect::MayDo { body, .. } | Effect::MayPay { body, else_: None, .. } => self.idle_on(body, c, seat),
            Effect::GrantKeyword { what, keyword, .. } if is_slot_zero(what) => Some(match keyword {
                // Haste is for one that couldn't attack.
                Keyword::Haste => has(keyword) || !c.summoning_sick,
                Keyword::Reach => has(keyword) || has(&Keyword::Flying),
                Keyword::FirstStrike => has(keyword) || has(&Keyword::DoubleStrike),
                _ => has(keyword),
            }),
            Effect::GrantKeywords { what, keywords, .. } if is_slot_zero(what) => Some(keywords.iter().all(has)),
            Effect::Tap { what } if is_slot_zero(what) => Some(c.tapped),
            Effect::Untap { what, .. } if is_slot_zero(what) => Some(!c.tapped),
            Effect::Destroy { what } | Effect::DestroyNoRegen { what } if is_slot_zero(what) => {
                Some(has(&Keyword::Indestructible) || c.counter_count(CounterType::Indestructible) > 0)
            }
            // "Exile target creature if it has mana value 3 or less."
            Effect::If { cond: Predicate::EntityMatches { what, filter }, then, else_ } if is_slot_zero(what) => {
                if self.evaluate_requirement_static(filter, &Target::Permanent(c.id), seat, None) {
                    self.idle_on(then, c, seat)
                } else {
                    self.idle_on(else_, c, seat).or(Some(true))
                }
            }
            Effect::RemoveCounter { what, kind, .. } | Effect::DoubleCountersOnEach { what, kind } if is_slot_zero(what) => {
                Some(c.counter_count(*kind) == 0)
            }
            Effect::DoubleAllCountersOn { what } | Effect::AddCounterOfPresentKind { what } | Effect::AddCounterOfEachKindOn { what }
                if is_slot_zero(what) =>
            {
                Some(c.counter_sum() == 0)
            }
            e if e.requires_target() => Some(false),
            _ => None,
        }
    }
}
