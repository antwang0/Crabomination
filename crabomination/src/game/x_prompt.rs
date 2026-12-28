//! CR 107.3a / 601.2b — the largest X a hand-paying seat is offered: what the
//! cost can really be paid at, taxes, reductions and colours included, found by
//! paying it on a clone. An offer past it was refused as often as it was
//! answered (Mimeoplasm and Rock Slide in a person pod, 64 times running).

use super::GameState;
use super::types::{GameAction, GameError, PendingDecision, ResumeContext};
use crate::card::{CardId, Keyword};
use crate::decision::{AmountKind, Decision};
use crate::effect::ActivatedAbility;
use crate::mana::{ManaCost, ManaError, ManaSymbol};

impl GameState {
    /// CR 601.2b — asks a person for the X of a cast whose own path doesn't: a foretold or aftermath
    /// cast, an alternative cost, another face, X cycling (Shark Typhoon). It was cast for X = 0.
    pub(crate) fn pose_cast_x(&mut self, action: &GameAction) -> bool {
        let p = self.priority.player_with_priority;
        if !self.poses_to_person(p) || action.announced_x().is_some() {
            return false;
        }
        let Some(cost) = self.cost_named_by(p, action).filter(|c| c.has_x()) else { return false };
        let guess = self.max_prompt_x(p, &cost, None);
        let most = self.payable_x(p, guess, |g, x| {
            let mut a = action.clone();
            if let Some(slot) = a.x_slot() {
                *slot = Some(x);
            }
            g.perform_action(a)
        });
        // None at all: the cast says itself what is missing.
        let Some(max) = most else { return false };
        let source = action.cast_card_id().or(match action {
            GameAction::Cycle { card_id, .. } => Some(*card_id),
            _ => None,
        });
        let Some(source) = source else { return false };
        let name = self.find_card_anywhere(source).map_or("", |c| c.definition.name);
        self.pending_decision = Some(Box::new(PendingDecision {
            decision: Decision::ChooseAmount { source, max, prompt: format!("{name}: choose X"), kind: AmountKind::Upside },
            resume: ResumeContext::CastXPick { caster: p, action: Box::new(action.clone()) },
        }));
        true
    }

    /// The mana cost `action` pays where no other path asks for its X.
    fn cost_named_by(&self, p: usize, action: &GameAction) -> Option<ManaCost> {
        use GameAction as A;
        let id = match action {
            A::Cycle { card_id, .. } => *card_id,
            _ => action.cast_card_id()?,
        };
        let card = self.find_card_anywhere(id)?;
        let def = &card.definition;
        Some(match action {
            A::Cycle { .. } => def.keywords.iter().find_map(|k| match k {
                Keyword::Cycling(m) => Some(m.clone()),
                _ => None,
            })?,
            A::CastForetold { .. } => def.foretell_cost.clone()?,
            A::CastAftermath { .. } | A::CastSplitRight { .. } => def.split.as_ref()?.right.cost.clone(),
            A::CastSplitFused { .. } => {
                let mut both = def.cost.clone();
                both.symbols.extend(def.split.as_ref()?.right.cost.symbols.iter().cloned());
                both
            }
            A::CastHarmonize { .. } => card.effective_harmonize()?.clone(),
            A::CastMayhem { .. } => self.effective_mayhem_cost(p, card)?,
            A::CastEscape { exile_cards, .. } => match self.escape_paid_with(p, card, exile_cards) {
                Ok(paid) => paid.cost,
                Err(_) => self.effective_escape(card, p)?.0,
            },
            A::CastAdventure { .. } => def.has_adventure()?.cost.clone(),
            A::CastOmen { .. } => def.has_omen()?.cost.clone(),
            A::CastSpellBack { .. } => def.back_face.as_ref()?.cost.clone(),
            A::CastPrototype { .. } => def.has_prototype()?.cost.clone(),
            A::CastBestow { .. } => def.has_bestow()?.clone(),
            A::CastSpellAlternative { .. } | A::CastFromCommandZone { alternative: true, .. } => {
                self.effective_alternative_cost(p, id)?.mana_cost
            }
            A::CastSpellBuyback { .. }
            | A::CastSpellEntwine { .. }
            | A::CastSpellConvoke { .. }
            | A::CastSpellWaterbend { .. }
            | A::CastSpellDelve { .. }
            | A::CastSpellConvokeDelve { .. }
            | A::CastGift { .. }
            | A::CastRetrace { .. } => def.cost.clone(),
            _ => return None,
        })
    }

    /// Is the open question which objects pay for a cast or an activation?
    fn asks_a_cost_pick(&self) -> bool {
        use super::types::ResumeContext as R;
        self.pending_decision
            .as_ref()
            .is_some_and(|d| matches!(d.resume, R::ActivateAbilityChoice { .. } | R::CastAdditionalCost { .. } | R::CostCards { .. }))
    }

    /// Is X, of an activated ability, a number of something besides mana?
    pub(crate) fn x_is_not_mana(a: &ActivatedAbility) -> bool {
        a.sac_other_x
            || a.exile_other_x
            || a.tap_n_x
            || a.remove_counter_x.is_some()
            || a.remove_counter_among_x.is_some()
            || a.energy_x_cost
            || a.x_life_cost
            || a.blight_x
            || a.discard_cost_x
    }

    /// [`payable_x`](Self::payable_x) where X counts something else ([`x_is_not_mana`](Self::x_is_not_mana)): from all
    /// `p` has of it down, since X = 0 may be refused and a bigger X taken.
    pub(crate) fn payable_x_of_things<T>(
        &self,
        p: usize,
        source: CardId,
        a: &ActivatedAbility,
        pays: impl Fn(&mut GameState, u32) -> Result<T, GameError>,
    ) -> Option<u32> {
        let me = &self.players[p];
        let mine = || self.battlefield.iter().filter(|c| c.controller == p);
        let all = if let Some(kind) = a.remove_counter_x {
            self.battlefield_find(source).map_or(0, |c| c.counter_count(kind))
        } else if a.remove_counter_among_x.is_some() {
            mine().map(|c| c.counter_sum()).sum()
        } else if a.energy_x_cost {
            me.energy
        } else if a.x_life_cost {
            me.life.max(0) as u32
        } else if a.blight_x {
            self.greatest_toughness_of(p)
        } else if a.discard_cost_x {
            me.hand.len() as u32
        } else if a.exile_other_x {
            me.graveyard.len() as u32
        } else {
            mine().count() as u32
        };
        (0..=all.min(200)).rev().find(|&x| matches!(self.tries_x(p, x, &pays), Ok(()) | Err(GameError::ManualTapRequired { .. })))
    }

    /// Would `seat` pay for this X, tapping mana for it if it comes to that?
    fn tries_x<T>(
        &self,
        seat: usize,
        x: u32,
        pays: &impl Fn(&mut GameState, u32) -> Result<T, GameError>,
    ) -> Result<(), GameError> {
        let any_mana = ManaCost { symbols: vec![ManaSymbol::Generic(1)] };
        // "Tap your mana for it" is said of any board with a source left to
        // choose, one that makes nothing included (a Gyre Sage with no
        // counters): only tapping all of them tells.
        let mut g = self.clone();
        let asked = pays(&mut g, x);
        // A cost pick (Fiend Artisan's sacrifice) comes before the mana, so
        // an ask for one said every X could be paid: let the engine pick.
        if asked.is_ok() && g.asks_a_cost_pick() {
            let mut g = self.clone();
            g.players[seat].let_the_engine_pay();
            return pays(&mut g, x).and_then(|_| g.settle_target_asks());
        }
        let first = asked.and_then(|_| {
            // Asked for another target: the mana comes after the answer.
            g.players[seat].let_the_engine_pay();
            g.settle_target_asks()
        });
        match first {
            Err(e @ GameError::ManualTapRequired { .. }) if !self.hand_mana_source_could_pay(seat, &any_mana) => {
                let mut g = self.clone();
                g.players[seat].let_the_engine_pay();
                match pays(&mut g, x).and_then(|_| g.settle_target_asks()) {
                    Err(short @ GameError::Mana(ManaError::InsufficientGeneric { .. })) => Err(short),
                    _ => Err(e),
                }
            }
            r => r,
        }
    }

    /// The largest payable X, `guess` a first bound from the board; `None` when
    /// not even X = 0 is. `pays` announces that X on the clone it is handed.
    pub(crate) fn payable_x<T>(
        &self,
        seat: usize,
        guess: u32,
        pays: impl Fn(&mut GameState, u32) -> Result<T, GameError>,
    ) -> Option<u32> {
        let attempt = |x: u32| self.tries_x(seat, x, &pays);
        // "X target creatures" (Runed Arch) stops at the targets there are: a
        // refusal X = 0 doesn't meet is X's doing. One it does meet leaves the
        // guess: the cast itself reports it.
        let asks = |r: &Result<(), GameError>| matches!(r, Ok(_) | Err(GameError::ManualTapRequired { .. }));
        let short = |x: u32| match attempt(x) {
            Err(GameError::Mana(_)) => true,
            r => !asks(&r) && x > 0 && asks(&attempt(0)),
        };
        let (mut lo, mut hi);
        if short(guess) {
            if guess == 0 || short(0) {
                return None;
            }
            (lo, hi) = (0, guess);
        } else {
            // Sources that make more than one mana, and reductions.
            let found = |x: u32| asks(&attempt(x));
            let mut step = 1;
            lo = guess;
            while step <= 256 && found(lo + step) {
                lo += step;
                step *= 2;
            }
            hi = lo + step;
        }
        // `lo` can be paid, `hi` can't.
        while hi - lo > 1 {
            let mid = lo + (hi - lo) / 2;
            if short(mid) { hi = mid } else { lo = mid }
        }
        Some(lo)
    }
}
