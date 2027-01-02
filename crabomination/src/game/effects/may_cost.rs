//! CR 118.3 / 603.12 / 608.2c — "you may [pay a cost]. If you do, [payoff]."
//! A player can't choose to pay a cost they can't pay, and the payoff hangs
//! on the payment: an `Effect::MayDo` whose body opens with the cost (a
//! `Seq` of discard-then-draw, sacrifice-then-…) must not run the rest after
//! a discard from an empty hand.

use super::{EffectContext, GameState};
use crate::card::Zone;
use crate::effect::{Effect, PlayerRef, Selector, Value, ZoneDest, ZoneRef};
use crate::game::types::Target;

impl GameState {
    /// The seat `body` starts by having search its own library.
    pub(super) fn own_searcher(&self, body: &Effect, ctx: &EffectContext) -> Option<usize> {
        match body {
            Effect::Seq(steps) => self.own_searcher(steps.first()?, ctx),
            Effect::OneSearch { body, .. } | Effect::Repeat { body, .. } => self.own_searcher(body, ctx),
            Effect::Search { who, .. } | Effect::SearchUpToN { who, .. } | Effect::SearchAnyNumber { who, .. } => {
                (!who.is_fan_out()).then(|| self.resolve_player(who, ctx)).flatten()
            }
            _ => None,
        }
    }

    /// The `MayDo` body opens with a fixed cost its controller can't pay in
    /// full — a discard of more cards than they hold, a sacrifice of more
    /// matching permanents than they control, counters its source doesn't
    /// have, a source that's gone — so it isn't offered.
    pub(super) fn may_do_cost_unpayable(&self, body: &Effect, ctx: &EffectContext) -> bool {
        // "You may [do X]" gated on a condition that fails does nothing, so it
        // isn't offered (Mimic Vat's dead card no longer in a graveyard).
        if let Effect::If { cond, else_, .. } = body
            && matches!(**else_, Effect::Noop)
        {
            return !self.evaluate_predicate(cond, ctx);
        }
        // "You may search your library": a player who can't search can't choose to (Stranglehold's ruling), so nothing
        // shuffles either.
        if self.own_searcher(body, ctx) == Some(ctx.controller) && !self.library_search_allowed(ctx.controller) {
            return true;
        }
        // CR 701.17b — a player can't choose to mill more cards than their library holds.
        let first = if let Effect::Seq(steps) = body { steps.first() } else { Some(body) };
        if let Some(Effect::Mill { who: Selector::You, amount: Value::Const(n) }) = first {
            return self.players.get(ctx.controller).is_none_or(|pl| (pl.library.len() as i64) < i64::from(*n));
        }
        let Effect::Seq(steps) = body else { return false };
        let (Some(cost), true) = (steps.first(), steps.len() > 1) else { return false };
        let p = ctx.controller;
        let you = |who: &Selector| match who {
            Selector::You => true,
            Selector::Player(r) => !r.is_fan_out() && self.resolve_player(r, ctx) == Some(p),
            _ => false,
        };
        match cost {
            Effect::Discard { who, amount: Value::Const(n), .. } if you(who) => {
                self.players.get(p).is_none_or(|pl| (pl.hand.len() as i64) < i64::from(*n))
            }
            // "Exile / put on the bottom N cards from your hand" (Forsaken City,
            // The Wrath of Khan, Manhole Missile) — fewer than N matching there.
            Effect::ExileChosenFromHand { from, count: Value::Const(n), filter, .. } if you(from) => {
                self.players.get(p).is_none_or(|pl| {
                    let have = pl.hand.iter().filter(|c| self.evaluate_requirement_on_card(filter, c, p)).count();
                    (have as i64) < i64::from(*n)
                })
            }
            Effect::PutCardsFromHandOnBottom { who, count: Value::Const(n) } if you(who) => {
                self.players.get(p).is_none_or(|pl| (pl.hand.len() as i64) < i64::from(*n))
            }
            Effect::Sacrifice { who, count: Value::Const(n), filter } if you(who) => {
                let have = self
                    .battlefield
                    .iter()
                    .filter(|c| {
                        c.controller == p
                            && self.can_be_sacrificed(c.id)
                            && self.evaluate_requirement_static(filter, &Target::Permanent(c.id), p, ctx.source)
                    })
                    .count();
                (have as i64) < i64::from(*n)
            }
            // "Sacrifice another creature / an enchantment. If you do" with the
            // sacrifice remembered (Enigmatic Incarnation, Fire Lord Ozai).
            Effect::SacrificeAndRemember { who: PlayerRef::You, filter } => !self.battlefield.iter().any(|c| {
                c.controller == p
                    && self.can_be_sacrificed(c.id)
                    && self.evaluate_requirement_static(filter, &Target::Permanent(c.id), p, ctx.source)
            }),
            // CR 701.68b — blight needs a creature you control to take it.
            Effect::Blight { .. } => !self.battlefield.iter().any(|c| c.controller == p && self.permanent_is_creature(c.id)),
            // "You may tap it. If you do" (Gitaxian Anatomist) — CR 701.26a:
            // tapping a tapped permanent isn't tapping it.
            Effect::Tap { what: Selector::This } => {
                ctx.source.and_then(|id| self.battlefield_find(id)).is_none_or(|c| c.tapped)
            }
            // "Pay N life" (written as the controller losing it — every MayDo
            // opening that way, censused 2026-12-08, is a payment): CR 119.4.
            Effect::LoseLife { who, amount: Value::Const(n) } if you(who) => {
                !self.can_pay_life(p, (*n).max(0) as u32)
            }
            // "Remove N [kind] counters from this" — fewer than N on it.
            Effect::RemoveCounter { what: Selector::This, kind, amount: Value::Const(n) } => ctx
                .source
                .and_then(|id| self.battlefield_find(id))
                .is_none_or(|c| i64::from(c.counter_count(*kind)) < i64::from(*n)),
            // "Remove N [keyword] counters from this" (Biting-Palm Ninja's menace).
            Effect::RemoveKeywordCounter { what: Selector::This, keyword, amount: Value::Const(n) } => ctx
                .source
                .and_then(|id| self.battlefield_find(id))
                .is_none_or(|c| i64::from(c.keyword_counters.get(keyword).copied().unwrap_or(0)) < i64::from(*n)),
            // "Sacrifice this" — it's no longer a permanent you control.
            Effect::SacrificeSource | Effect::SacrificePermanent { what: Selector::This } => ctx
                .source
                .and_then(|id| self.battlefield_find(id))
                .is_none_or(|c| c.controller != p),
            // "Sacrifice [the granting Equipment]. If you do, …" (Trickster's
            // Talisman): nothing it names is a permanent you control.
            Effect::SacrificeSelected { what: what @ Selector::AttachmentGranting } => !self
                .resolve_selector(what, ctx)
                .iter()
                .filter_map(|e| e.as_permanent_id())
                .any(|id| self.battlefield_find(id).is_some_and(|c| c.controller == p)),
            // "Exile this [from your graveyard]" — it's gone, or already exiled.
            Effect::Exile { what: Selector::This } => ctx
                .source
                .is_none_or(|id| self.find_card_in_zones(id).is_none() || self.exile.iter().any(|c| c.id == id)),
            // "Exile / sacrifice / return this (or that card)" spelled as a
            // move: it's gone, or already where the move would put it
            // (Angelic Renewal's second trigger after the first sacrificed it).
            Effect::Move { what: what @ (Selector::This | Selector::TriggerSource), to } => {
                let id = match what {
                    Selector::This => ctx.source,
                    _ => ctx.trigger_source.and_then(|e| e.as_card_id()),
                };
                let Some(zone) = id.and_then(|id| self.find_card_zone(id)) else { return true };
                // CR 400.7 — a trigger's card that went to a hidden zone is a
                // new object: "you may exile it" (a dead creature shuffled
                // back, a discarded card returned to hand) finds nothing. So
                // does a dead commander its owner sent home (CR 903.9a).
                if matches!(what, Selector::TriggerSource) && matches!(zone, Zone::Hand | Zone::Library | Zone::Command) {
                    return true;
                }
                matches!(
                    (zone, to),
                    (Zone::Exile, ZoneDest::Exile)
                        | (Zone::Graveyard, ZoneDest::Graveyard)
                        | (Zone::Battlefield, ZoneDest::Battlefield { .. })
                        | (Zone::Hand, ZoneDest::Hand(_))
                )
            }
            // "Exile N cards from your graveyard" — fewer than N there
            // (Aegis Sculptor exiled the one card it had and grew anyway).
            Effect::Move { what: Selector::Take { inner, count }, .. }
                if matches!(
                    &**inner,
                    Selector::EachMatching { zone: ZoneRef::Graveyard(_), .. }
                        | Selector::CardsInZone { zone: Zone::Graveyard, .. }
                ) =>
            {
                let Value::Const(n) = **count else { return false };
                (self.resolve_selector(inner, ctx).len() as i64) < i64::from(n)
            }
            Effect::ExileFromGraveyard { who, count: Value::Const(n), filter } => {
                let have: usize = self
                    .resolve_players(who, ctx)
                    .into_iter()
                    .map(|p| {
                        self.players[p]
                            .graveyard
                            .iter()
                            .filter(|c| self.evaluate_requirement_on_card(filter, c, p))
                            .count()
                    })
                    .sum();
                (have as i64) < i64::from(*n)
            }
            _ => false,
        }
    }

    /// CR 118.3 — `seat` has no way to pay `cost` for a "you may pay": an
    /// empty pool and no untapped mana source (all `pay_mana_cost_with_picks`'s
    /// auto-tap reaches), with no pip that life could pay instead.
    pub(super) fn may_pay_mana_unpayable(&self, seat: usize, cost: &crate::mana::ManaCost) -> bool {
        use crate::mana::ManaSymbol as S;
        let Some(pl) = self.players.get(seat) else { return false };
        let needs_mana = cost.symbols.iter().any(|s| !matches!(s, S::X | S::Generic(0) | S::Colorless(0)));
        if !needs_mana
            || !pl.mana_pool.is_empty()
            || cost.symbols.iter().any(|s| matches!(s, S::Phyrexian(_) | S::PhyrexianHybrid(..)))
        {
            return false;
        }
        let scan = self.grant_scan();
        if self
            .battlefield
            .iter()
            .any(|c| c.controller == seat && !c.tapped && !self.effective_mana_abilities_of(c, &scan).is_empty())
        {
            return false;
        }
        // K'rrik turns black pips Phyrexian for its controller.
        let mut relaxed = cost.clone();
        self.phyrexianize_for_payer(seat, &mut relaxed);
        !relaxed.symbols.iter().any(|s| matches!(s, S::Phyrexian(_) | S::PhyrexianHybrid(..)))
    }
}
