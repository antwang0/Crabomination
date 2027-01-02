//! Helpers that move cards between zones (battlefield ↔ graveyard / hand /
//! library / exile) and apply damage to entities. Called from the resolver
//! `match` arms for `Effect::Move`, `Effect::Destroy`, `Effect::DealDamage`,
//! etc.

use crate::game::KeywordSlice;

use super::{EffectContext, EntityRef};
use crate::decision::OptionalKind;
use crate::card::{CardId, CardInstance, CounterType};
use crate::effect::{LibraryPosition, PlayerRef, ZoneDest};
use crate::game::{GameEvent, GameState, TriggerPush};

/// A re-dealing shield's identity within one damage event's chain: its
/// target, source scope, redirect destinations and reflector.
type RedirectKey =
    (crate::game::types::PreventionTarget, Option<CardId>, Option<CardId>, Option<usize>, Option<CardId>, bool);

thread_local! {
    /// CR 614.5 — the shields whose soaked damage is being re-dealt right now
    /// (redirects: Carom, Sivvi's Valor; reflections: Deflecting Palm,
    /// Comeuppance). A replacement gets one opportunity at an event and the
    /// events replacing it, so a shield in this chain doesn't apply again to
    /// the damage it sent on; otherwise two redirects aimed at each other (or a
    /// Comeuppance each side, CR 104.4b) recursed until the stack overflowed.
    /// Thread-local, not on the state: it lives only inside one synchronous
    /// re-deal, and the common path reads one empty `Vec`.
    static REDIRECT_CHAIN: std::cell::RefCell<Vec<RedirectKey>> = const { std::cell::RefCell::new(Vec::new()) };
}

fn redirect_key(s: &crate::game::types::PreventionShield) -> RedirectKey {
    (s.target, s.source, s.redirect_to, s.redirect_to_player, s.reflect_by, s.reflect)
}

/// Does this shield send its soaked damage on (and so take part in the chain)?
fn re_deals(s: &crate::game::types::PreventionShield) -> bool {
    s.redirect_to.is_some() || s.redirect_to_player.is_some() || s.reflect_by.is_some() || s.reflect
}

/// Does this shield replace damage rather than prevent it (CR 614.9)?
fn replaces_damage(s: &crate::game::types::PreventionShield) -> bool {
    s.destroy || s.redirect_to.is_some() || s.redirect_to_player.is_some()
}

/// Which of the damage-prevention funnel's battlefield statics exist right
/// now, as a bit per family, gathered in one walk.
///
/// Same device as [`cast_static`](crate::game::actions::cast_static):
/// `apply_prevention_shields` otherwise walks the battlefield once per
/// static family (seven) per damage event. A bit is a pure
/// over-approximation — the gated block still runs its own tests — so a set
/// bit can only cost a walk and a clear bit only skips a no-op.
///
/// Sound because every gated block's own test is a `matches!` for one
/// `StaticEffect` variant on a battlefield card's `static_abilities`, which
/// is exactly what this walk reads. The two blocks asking something more
/// (the global can't-be-prevented gate, and the blocked/matching pair) carry
/// a `debug_assert!` instead. **A leg that reads statics from anywhere else
/// is deliberately left ungated** — the Ajani emblem
/// (`players[seat].emblems`), `damage_prevented_sources`,
/// `prevention_shields`, and the two player flags.
pub(crate) mod prevent_static {
    /// `DamageCantBePrevented` (Flameshadow Conjuring-style global).
    pub const CANT_PREVENT: u32 = 1 << 0;
    /// `CombatDamageCantBePrevented` / `ControllerCreaturesCombatDamageCantBePrevented`.
    pub const COMBAT_UNPREVENTABLE: u32 = 1 << 1;
    /// `SourceDamageCantBePrevented` (Excruciator).
    pub const SOURCE_UNPREVENTABLE: u32 = 1 << 2;
    /// `PreventTargetingDamageWhileYouControlAnotherCreature` (Bronze Horse).
    pub const TARGETING_SHIELD: u32 = 1 << 3;
    /// `PreventAllDamageToThisFromBlocked` (Wall of Vapor).
    pub const FROM_BLOCKED: u32 = 1 << 4;
    /// `PreventCombatDamageToThisFromMatching`.
    pub const FROM_MATCHING: u32 = 1 << 5;
    /// `ReduceDamageToControllerFromSource` (Sphere of Purity) /
    /// `ControllerProtectionFromMatching` (Gor Muldrak).
    pub const REDUCE_FROM_SOURCE: u32 = 1 << 6;
    /// `PreventSmallDamageToThis` (Callous Giant).
    pub const SMALL_DAMAGE: u32 = 1 << 7;
    /// `PreventDamageToAttachedPerPermanent` (Shield of the Avatar).
    pub const ATTACHED_PER_PERM: u32 = 1 << 8;
    /// `PreventDamageByRemovingCounters` (Polukranos, Unchained).
    pub const REMOVE_COUNTERS: u32 = 1 << 9;
    /// `PreventDamageToThisRedirect` (Phyrexian Vindicator).
    pub const THIS_REDIRECT: u32 = 1 << 10;
    /// `PreventAllDamageToControllerFromOthersSources` (Energy Field).
    pub const FROM_OTHERS: u32 = 1 << 11;
    /// `AllDamageDealtAsThoughWither` (Everlasting Torment) — not a shield,
    /// but it rides this lane so the damage funnel's read stays one walk.
    pub const ALL_WITHER: u32 = 1 << 12;
    /// `PreventSpellDamageToYouAndYourOtherPermanents` (Rem Karolus).
    pub const SPELL_SHIELD: u32 = 1 << 13;
    /// `PreventAllButOneDamageToYouAndYourHeroes` (Hyperion, Supreme Hero).
    pub const ALL_BUT_ONE: u32 = 1 << 14;
    /// `PreventDamageToYouAndYoursFromNamed` (Gideon's Intervention).
    pub const NAMED_SHIELD: u32 = 1 << 15;
    /// `PreventAllSpellDamage` (Energy Storm).
    pub const ALL_SPELL: u32 = 1 << 16;
    /// `ReduceCreatureCombatDamageToYouAndYoursByCounters` (Cover of Winter).
    pub const COMBAT_FROM_CREATURES: u32 = 1 << 17;
    /// Soul-Scar Mage's -1/-1 counters in place of noncombat damage.
    pub const DAMAGE_AS_COUNTERS: u32 = 1 << 18;
}

/// `statics` without the combat-only "can't be prevented" family (Questing
/// Beast, Frenzied Baloth) when the damage isn't combat damage.
pub(crate) fn combat_masked(statics: u32, combat: bool) -> u32 {
    if combat { statics } else { statics & !prevent_static::COMBAT_UNPREVENTABLE }
}

/// See [`prevent_static`]. One battlefield walk; `u32::MAX` is the ungated
/// reading every gated site is equivalent to.
pub(crate) fn prevent_static_scan(state: &GameState) -> u32 {
    use crate::effect::StaticEffect as SE;
    // The lane's predicate is this match's own arm list, so a clear lane is
    // a zero mask without the walk (PERF `(-240)`); a board with any of the
    // twelve walks as before.
    if !state.battlefield.has_prevent_static() && state.command_zone_sources().next().is_none() {
        return 0;
    }
    let mut m = 0u32;
    for card in state.battlefield.iter().chain(state.command_zone_sources()) {
        for sa in state.live_statics(card) {
            m |= match sa.effect {
                SE::DamageCantBePrevented => prevent_static::CANT_PREVENT,
                SE::CombatDamageCantBePrevented
                | SE::ControllerCreaturesCombatDamageCantBePrevented => {
                    prevent_static::COMBAT_UNPREVENTABLE
                }
                SE::SourceDamageCantBePrevented => prevent_static::SOURCE_UNPREVENTABLE,
                SE::PreventTargetingDamageWhileYouControlAnotherCreature => {
                    prevent_static::TARGETING_SHIELD
                }
                SE::PreventAllDamageToThisFromBlocked => prevent_static::FROM_BLOCKED,
                SE::PreventCombatDamageToThisFromMatching { .. } => prevent_static::FROM_MATCHING,
                SE::ReduceDamageToControllerFromSource { .. }
                | SE::ControllerProtectionFromMatching { .. } => prevent_static::REDUCE_FROM_SOURCE,
                SE::PreventSmallDamageToThis { .. } => prevent_static::SMALL_DAMAGE,
                SE::PreventDamageToAttachedPerPermanent { .. } => {
                    prevent_static::ATTACHED_PER_PERM
                }
                SE::PreventDamageToAttached { .. } => prevent_static::ATTACHED_PER_PERM,
                SE::PreventDamageByRemovingCounters { .. } => prevent_static::REMOVE_COUNTERS,
                SE::PreventDamageToThisRedirect => prevent_static::THIS_REDIRECT,
                SE::PreventAllDamageToControllerFromOthersSources => prevent_static::FROM_OTHERS,
                SE::AllDamageDealtAsThoughWither => prevent_static::ALL_WITHER,
                SE::YourNoncombatDamageToOpposingCreaturesIsCounters => prevent_static::DAMAGE_AS_COUNTERS,
                SE::PreventSpellDamageToYouAndYourOtherPermanents => prevent_static::SPELL_SHIELD,
                SE::PreventAllButOneDamageToYouAndYourHeroes => prevent_static::ALL_BUT_ONE,
                SE::PreventDamageToYouAndYoursFromNamed => prevent_static::NAMED_SHIELD,
                SE::PreventAllSpellDamage => prevent_static::ALL_SPELL,
                SE::ReduceCreatureCombatDamageToYouAndYoursByCounters { .. } => {
                    prevent_static::COMBAT_FROM_CREATURES
                }
                _ => 0,
            };
        }
    }
    m
}

impl GameState {
    /// Sacred Boon's payout: one next-end-step delayed trigger per shield
    /// source and creature, its count raised by each later soak. CR 400.7 —
    /// bound to the creature's entry stamp: a blinked creature is a new
    /// object, so it neither collects the old payout nor merges into it.
    fn defer_prevention_counters(&mut self, controller: usize, source: CardId, cid: CardId, kind: CounterType, n: u32) {
        use crate::effect::{Effect, Selector, Value};
        let body = |n: i32| Effect::AddCounter { what: Selector::ExactObjects(vec![cid]), kind, amount: Value::Const(n) };
        let Effect::If { cond, .. } = self.only_while_captured_object(cid, body(0)) else { return };
        let target = Some(crate::game::types::Target::Permanent(cid));
        let pending = self.delayed_triggers.iter_mut().find_map(|d| match &mut d.effect {
            Effect::If { cond: c0, then, .. }
                if d.source == source
                    && d.controller == controller
                    && d.target == target
                    && matches!(d.kind, crate::game::types::DelayedKind::NextEndStep)
                    && *c0 == cond =>
            {
                match &mut **then {
                    Effect::AddCounter { kind: k, amount: Value::Const(c), .. } if *k == kind => Some(c),
                    _ => None,
                }
            }
            _ => None,
        });
        if let Some(c) = pending {
            *c = c.saturating_add(n as i32);
            return;
        }
        self.delayed_triggers.push(crate::game::types::DelayedTrigger {
            controller,
            source,
            kind: crate::game::types::DelayedKind::NextEndStep,
            effect: Effect::If { cond, then: Box::new(body(n as i32)), else_: Box::new(Effect::Noop) },
            target,
            bound_token: None,
            bound_subject: None,
            fires_once: true,
            expires_after_turn: None,
        });
    }

    /// CR 603.12 — a prevention static's "when damage is prevented / counters
    /// are removed this way, this deals that much damage to any [other]
    /// target" (Phyrexian Vindicator, Magma Pummeler), put on the stack now.
    fn queue_prevention_reflexive_damage(&mut self, cid: CardId, controller: usize, amount: u32, other: bool) {
        let redirect = crate::effect::Effect::DealDamage {
            to: crate::effect::shortcut::target_any(),
            amount: crate::effect::Value::Const(amount as i32),
        };
        // CR 603.3d — a prompting controller names the target.
        if self.trigger_asks_targets(controller, &redirect) {
            self.queue_trigger_asking(crate::game::types::PendingTriggerPush {
                source: cid,
                controller,
                effect: redirect,
                subject: None,
                event_amount: 0,
                mode: None,
                intervening_if: None,
                actor: None,
                from_mana_ability: false,
                x_value: 0,
                converged_value: 0,
                mana_spent: 0,
            });
            return;
        }
        let target = self.auto_target_for_trigger_xc(&redirect, controller, other.then_some(cid).as_slice(), 0, 0, cid);
        self.push_trigger_announced(crate::game::types::TriggerPush::new(cid, controller, redirect).target(target).build());
    }

    /// CR 614.1 — damage that would be dealt to player `p` (by a source
    /// `dealer` controls, when known) replaced by a static: The Mindskinner's
    /// mill, Crumbling Sanctuary's library exile, Delaying Shield's counters,
    /// Nefarious Lich's graveyard exile. `true` when one applied — the damage
    /// is not dealt. The noncombat and combat damage paths both ask this.
    /// The two worded "prevent that damage" (The Mindskinner, Nine Lives) are
    /// preventions (CR 615): damage from `source` that can't be prevented is dealt.
    pub(crate) fn replace_damage_to_player(
        &mut self,
        p: usize,
        amount: u32,
        dealer: Option<usize>,
        source: Option<crate::card::CardId>,
        events: &mut Vec<GameEvent>,
    ) -> bool {
        // One lane read in front of the four player-damage
        // replacement walks below (PERF `(-235)`): every static they
        // match is in the lane's predicate.
        let damage_statics = self.battlefield.has_damage_replacement_static();
        if !damage_statics {
            return false;
        }
        // The Mindskinner — "if a source you control would deal damage
        // to an opponent, prevent that damage and each opponent mills
        // that many cards."
        if damage_statics
            && amount > 0
            && let Some(dealer) = dealer
            && self.damage_to_opponent_becomes_mill(dealer, p)
        {
            // CR 615.12 — damage that can't be prevented is dealt, and the rest
            // of the replacement still happens: this mill, Nine Lives' counter,
            // Angel of Suffering's and Immortal Coil's toll.
            let prevented = !self.damage_is_unpreventable_now(source);
            if prevented {
                events.push(GameEvent::DamagePrevented { amount, to_player: Some(p), to_card: None });
            }
            self.mill_each_live_opponent(dealer, amount, events);
            if prevented {
                return true;
            }
        }
        // CR 614.1b — Crumbling Sanctuary: damage to a player becomes
        // exiling that many cards off their library instead.
        if damage_statics
            && self.battlefield.iter().any(|c| {
                self.live_statics(c).iter().any(|sa| {
                    matches!(
                        sa.effect,
                        crate::effect::StaticEffect::PlayerDamageBecomesExileFromLibrary
                    )
                })
            })
        {
            // "From the top of their library" — index 0 is the top.
            for _ in 0..amount {
                if self.players[p].library.is_empty() {
                    break;
                }
                let card = self.players[p].library.remove(0);
                let cid = card.id;
                self.exile.push(card);
                events.push(GameEvent::PermanentExiled { card_id: cid });
                self.note_exiled_from_library(p, cid, events);
            }
            return true;
        }
        // CR 614 — Delaying Shield: damage to its controller becomes
        // delay counters on the enchantment instead.
        if damage_statics
            && let Some(shield) = self.battlefield.iter().find_map(|c| {
            (c.controller == p).then(|| {
                self.live_statics(c).iter().find_map(|sa| {
                    match &sa.effect {
                        crate::effect::StaticEffect::
                            ReplaceDamageToYouWithCountersOnSource { kind, one } =>
                            Some((c.id, *kind, *one)),
                        _ => None,
                    }
                })
            }).flatten()
        }) {
            let (cid, kind, one) = shield;
            // Nine Lives (2020-06-23 ruling): damage that can't be prevented
            // is dealt, and the incarnation counter is still put on.
            let dealt_anyway = one && self.damage_is_unpreventable_now(source);
            if one && !dealt_anyway {
                events.push(GameEvent::DamagePrevented { amount, to_player: Some(p), to_card: None });
            }
            let n = self.place_counters(cid, kind, if one { 1 } else { amount });
            if n > 0 {
                events.push(GameEvent::CounterAdded {
                    card_id: cid,
                    counter_type: kind,
                    count: n, placer: self.resolution_causer,
                });
            }
            if !dealt_anyway {
                return true;
            }
        }
        // CR 614.1a — Soul Echo, while its stamp holds: each 1 damage removes
        // an echo counter instead, counters or not (2004-10-04 ruling).
        if damage_statics && let Some((cid, kind)) = self.stamped_damage_replacement(p) {
            let removed = self.battlefield_find_mut(cid).map_or(0, |c| c.remove_counters(kind, amount));
            if removed > 0 {
                events.push(GameEvent::CounterRemoved { card_id: cid, counter_type: kind, count: removed });
            }
            return true;
        }
        // CR 615 — Angel of Suffering: the damage is prevented and its
        // controller mills twice that many, dealt or not.
        if amount > 0
            && self.battlefield.iter().any(|c| {
                c.controller == p
                    && self.live_statics(c).iter().any(|sa| {
                        matches!(sa.effect, crate::effect::StaticEffect::PreventDamageToYouMillTwice)
                    })
            })
        {
            for _ in 0..amount.saturating_mul(2) {
                if self.players[p].library.is_empty() {
                    break;
                }
                let card = self.players[p].library.remove(0);
                self.mill_card(p, card, events);
            }
            if !self.damage_is_unpreventable_now(source) {
                return true;
            }
        }
        // CR 615 — Immortal Coil: the damage is prevented and its controller
        // exiles a graveyard card per point, as many as there are. Running
        // out is the card's own state trigger, not this.
        if amount > 0
            && self.battlefield.iter().any(|c| {
                c.controller == p
                    && self.live_statics(c).iter().any(|sa| {
                        matches!(sa.effect, crate::effect::StaticEffect::PreventDamageToYouExileFromGraveyard)
                    })
            })
        {
            // Top first, for a seat nobody asks.
            let yard: Vec<crate::card::CardId> = self.players[p].graveyard.iter().rev().map(|c| c.id).collect();
            let n = (amount as usize).min(yard.len());
            let picked = self
                .person_picks(p, None, format!("Exile {n} cards from your graveyard"), &yard, (n, n), crate::decision::PickValue::Cost)
                .unwrap_or_else(|| yard[..n].to_vec());
            for cid in picked {
                let Some(card) = Self::take_card(&mut self.players[p].graveyard, cid) else { continue };
                self.exile.push(card);
                events.push(GameEvent::PermanentExiled { card_id: cid });
                self.note_exiled_from_graveyard(p, cid, events);
            }
            if !self.damage_is_unpreventable_now(source) {
                return true;
            }
        }
        // CR 614 — Nefarious Lich: damage to its controller exiles
        // that many graveyard cards instead; failing that, they lose.
        if damage_statics
            && self.battlefield.iter().any(|c| {
                c.controller == p
                    && self.live_statics(c).iter().any(|sa| {
                        matches!(
                            sa.effect,
                            crate::effect::StaticEffect::
                                ReplaceDamageToYouWithGraveyardExile
                        )
                    })
            })
        {
            // Platinum Angel: a player who can't lose stays in; the damage is still replaced.
            if (self.players[p].graveyard_card_count() as u32) < amount {
                if self.player_cant_lose_game(p) {
                    return true;
                }
                self.players[p].eliminated = true;
                // CR 800.4a — they leave now, not at the next sweep.
                self.settle_then_sweep_mid_resolution(events);
            } else {
                let yard: Vec<crate::card::CardId> = self.players[p].graveyard.iter().rev().map(|c| c.id).collect();
                let n = (amount as usize).min(yard.len());
                let picked = self
                    .person_picks(p, None, format!("Exile {n} cards from your graveyard"), &yard, (n, n), crate::decision::PickValue::Cost)
                    .unwrap_or_else(|| yard[..n].to_vec());
                for cid in picked {
                    let Some(card) = Self::take_card(&mut self.players[p].graveyard, cid) else { continue };
                    self.exile.push(card);
                    events.push(GameEvent::PermanentExiled { card_id: cid });
                    self.note_exiled_from_graveyard(p, cid, events);
                }
            }
            return true;
        }
        false
    }

    /// The Mindskinner: does damage from a source `dealer` controls to player
    /// `p` become a mill (CR 614.1a)? `p` must be an opponent of `dealer`.
    pub(crate) fn damage_to_opponent_becomes_mill(&self, dealer: usize, p: usize) -> bool {
        !self.same_team(dealer, p)
            && self.battlefield.iter().any(|c| {
                c.controller == dealer
                    && self.live_statics(c).iter().any(|sa| {
                        matches!(sa.effect, crate::effect::StaticEffect::YourDamageToOpponentsBecomesMill)
                    })
            })
    }

    /// "…each opponent mills that many cards" — every opponent of `dealer`
    /// still in the game (CR 800.4a).
    pub(crate) fn mill_each_live_opponent(&mut self, dealer: usize, amount: u32, events: &mut Vec<GameEvent>) {
        let victims: Vec<usize> = (0..self.players.len())
            .filter(|&o| !self.same_team(o, dealer) && self.players[o].is_alive())
            .collect();
        for o in victims {
            for _ in 0..amount {
                if self.players[o].library.is_empty() {
                    break;
                }
                let card = self.players[o].library.remove(0);
                self.mill_card(o, card, events);
            }
        }
    }

    /// Everlasting Torment — is every source's damage dealt as though it had
    /// wither right now? One lane read on a board without it.
    pub(crate) fn all_damage_is_wither_now(&self) -> bool {
        prevent_static_scan(self) & prevent_static::ALL_WITHER != 0
    }

    /// CR 614.1a — `seat` controls a Soul-Scar Mage and `victim` is an opposing creature.
    fn noncombat_damage_is_counters(&self, seat: usize, victim: crate::card::CardId) -> bool {
        prevent_static_scan(self) & prevent_static::DAMAGE_AS_COUNTERS != 0
            && self.battlefield.iter().any(|c| {
                c.controller == seat
                    && self.live_statics(c).iter().any(|sa| {
                        matches!(sa.effect, crate::effect::StaticEffect::YourNoncombatDamageToOpposingCreaturesIsCounters)
                    })
            })
            && self
                .battlefield_find(victim)
                .is_some_and(|v| !self.same_team(v.controller, seat) && self.computed_is_creature(v))
    }

    /// CR 614.9 — the standing turn-scoped redirect registered for `cid`
    /// (Karona's Zealot), if its destination is still on the battlefield.
    pub(crate) fn turn_damage_redirect_for(
        &self,
        cid: crate::card::CardId,
    ) -> Option<crate::card::CardId> {
        if self.damage_to_stands(cid) {
            return None;
        }
        self.turn.turn_damage_redirect
            .iter()
            .find(|(c, _)| *c == cid)
            .and_then(|(_, to)| to.as_permanent_id())
            // CR 614.9 — only something damage can still be dealt to.
            .filter(|id| {
                use crate::card::CardType as T;
                self.computed_permanent(*id)
                    .is_some_and(|c| [T::Creature, T::Planeswalker, T::Battle].iter().any(|t| c.card_types().contains(t)))
            })
            .or_else(|| self.creature_damage_bearer(cid))
    }

    /// CR 614.9 — the creature that takes damage aimed at `cid`, another of its controller's creatures, until that
    /// player's next turn (Ascent of the Worthy).
    fn creature_damage_bearer(&self, cid: crate::card::CardId) -> Option<crate::card::CardId> {
        if self.players.iter().all(|p| p.creature_damage_bearer.is_none()) {
            return None;
        }
        let hit = self.battlefield_find(cid)?;
        let bearer = self.players[hit.controller].creature_damage_bearer?;
        (bearer != cid && self.battlefield_find(bearer).is_some() && self.computed_is_creature(hit)).then_some(bearer)
    }

    /// CR 614.9 — if damage aimed at `ent` (a player, or a permanent that
    /// player controls) is covered by a `RedirectDamageToSelf` static
    /// (Palisade Giant), return the redirecting permanent. The redirector
    /// never re-redirects its own damage.
    pub(crate) fn damage_redirect_target(&self, ent: EntityRef) -> Option<crate::card::CardId> {
        use crate::effect::StaticEffect;
        // Karona's Zealot — a turn-scoped "all damage to it is dealt to that
        // creature instead" outranks the standing Palisade-Giant statics.
        if let EntityRef::Permanent(c) = ent
            && let Some(to) = self.turn_damage_redirect_for(c)
        {
            return Some(to);
        }
        let protected = match ent {
            EntityRef::Player(p) => p,
            EntityRef::Permanent(c) => self.battlefield_find(c)?.controller,
            EntityRef::Card(_) => return None,
        };
        let aimed_at = match ent {
            EntityRef::Permanent(c) => Some(c),
            _ => None,
        };
        // One lane read for the two static walks (PERF `(-235)`); the
        // turn-scoped redirects above and below are state, not statics.
        let damage_statics = self.battlefield.has_damage_replacement_static();
        // Pariah's Shield — a player's damage is dealt to the equipped
        // creature instead. Only player-directed damage redirects.
        if damage_statics
            && let EntityRef::Player(p) = ent
            && let Some(cid) = self.battlefield.iter().find_map(|c| {
                (c.controller == p
                    && self.live_statics(c).iter().any(|sa| {
                        matches!(
                            sa.effect,
                            StaticEffect::RedirectControllerDamageToEquippedCreature
                        )
                    }))
                .then_some(c.attached_to)
                .flatten()
            })
        {
            return Some(cid);
        }
        if damage_statics
            && let Some(cid) = self.battlefield.iter().find_map(|c| {
                (c.controller == protected
                    && Some(c.id) != aimed_at
                    && self.live_statics(c).iter().any(|sa| match sa.effect {
                        StaticEffect::RedirectDamageToSelf => true,
                        StaticEffect::RedirectControllerDamageToSelf => aimed_at.is_none(),
                        _ => false,
                    }))
                .then_some(c.id)
            })
        {
            return Some(cid);
        }
        // Gideon's Sacrifice — a one-shot "all damage to you and your
        // permanents this turn goes to the chosen permanent instead", so long
        // as it's still on the battlefield and isn't itself the aimed-at card.
        // Heroic Sacrifice's "you and CREATURES you control" skips a
        // noncreature permanent.
        let aimed_noncreature =
            aimed_at.and_then(|c| self.battlefield_find(c)).is_some_and(|c| !self.computed_is_creature(c));
        self.damage_redirect_this_turn.iter().find_map(|(p, to, creatures_only)| {
            (*p == protected
                && Some(*to) != aimed_at
                && !(*creatures_only && aimed_noncreature)
                && self.battlefield_find(*to).is_some_and(|c| {
                    self.computed_is_creature(c) || self.computed_has_card_type(c, crate::card::CardType::Planeswalker)
                }))
            .then_some(*to)
        })
    }

    /// CR 614.9 — the permanent `seat`'s *combat* damage is redirected to
    /// (Turn the Tables), if any. Narrower than `damage_redirect_target`, which
    /// also covers noncombat damage and permanents.
    pub(crate) fn combat_damage_redirect_for(&self, seat: usize) -> Option<crate::card::CardId> {
        self.combat_damage_redirect_this_turn
            .iter()
            .find(|(p, to)| *p == seat && self.battlefield_find(*to).is_some())
            .map(|(_, to)| *to)
    }

    /// CR 615.7 — true while every point of damage `source` would deal is
    /// prevented for the turn (Hallow, Burrenton Forge-Tender's chosen source).
    pub(crate) fn source_damage_fully_prevented(&self, source: crate::card::CardId) -> bool {
        !self.prevention_off()
            && self.damage_prevented_sources.iter().any(|sh| sh.source == source && sh.to_player.is_none())
    }

    /// CR 616.1 — which of `src`'s shields applies to damage to `ent` (a "…to you" one only
    /// to its seat). The affected player orders them; headless, their own "to you" shield
    /// first, then a turn-long one before a one-shot, then timestamp order.
    fn applied_source_shield(&self, src: crate::card::CardId, ent: EntityRef) -> Option<usize> {
        self.damage_prevented_sources
            .iter()
            .enumerate()
            .filter(|(_, sh)| sh.source == src && sh.to_player.is_none_or(|p| ent == EntityRef::Player(p)))
            // CR 609.7b — "a red source": one that is no longer red isn't shielded against.
            .filter(|(_, sh)| {
                sh.while_it_is.as_ref().is_none_or(|f| {
                    self.battlefield_find(src).is_none()
                        || self.evaluate_requirement_static(f, &crate::game::types::Target::Permanent(src), 0, None)
                })
            })
            .min_by_key(|(i, sh)| (sh.to_player.is_none(), sh.one_instance && !sh.spent, *i))
            .map(|(i, _)| i)
    }

    /// CR 615.7 — add a damage shield around a source. Shields stack: a later one never
    /// replaces or merges into an earlier one (a used one-shot would take the rest with it);
    /// only an exact turn-long duplicate, which can never apply twice, collapses.
    pub(crate) fn push_prevented_source(&mut self, shield: crate::game::types::PreventedSource) {
        if !shield.one_instance && self.damage_prevented_sources.contains(&shield) {
            return;
        }
        self.damage_prevented_sources.push(shield);
    }

    /// CR 120.6 — how much more damage would be lethal to `cid` right now,
    /// with damage already marked subtracted. A deathtouch source needs only 1
    /// (CR 702.2c). `None` when the permanent isn't a creature.
    pub(crate) fn lethal_damage_needed(&self, cid: CardId, deathtouch: bool) -> Option<u32> {
        let cp = self.computed_permanent(cid)?;
        if !cp.card_types().contains(&crate::card::CardType::Creature) {
            return None;
        }
        if deathtouch {
            return Some(1);
        }
        let prior = self.battlefield_find(cid).map(|c| c.damage).unwrap_or(0);
        Some((cp.toughness.max(0) as u32).saturating_sub(prior))
    }

    /// CR 120.10 — `amount` damage from `source` is about to be marked on
    /// `cid`: tally what it deals beyond lethal on the creature's
    /// `excess_damage_this_turn`, and note the source as a creature-damager.
    /// A victim whose new damage heals the old (Wolverine, Fierce Fighter —
    /// CR 614.1a) is healed first. Call before the damage is marked. Returns
    /// the excess.
    pub(crate) fn note_excess_damage(
        &mut self,
        cid: CardId,
        amount: u32,
        deathtouch: bool,
        source: Option<CardId>,
    ) -> u32 {
        if amount == 0 {
            return 0;
        }
        if let Some(src) = source
            && src != cid
            && !self.turn.creature_damage_sources.contains(&src)
            && self.battlefield_find(cid).is_some_and(|c| self.computed_is_creature(c))
        {
            self.turn.creature_damage_sources.push(src);
        }
        if self.battlefield_find(cid).is_some_and(|c| {
            c.damage > 0
                && self.live_statics(c)
                    .iter()
                    .any(|sa| matches!(sa.effect, crate::effect::StaticEffect::NewDamageHealsOldDamage))
        }) && let Some(c) = self.battlefield_find_mut(cid)
        {
            c.damage = 0;
        }
        let Some(lethal) = self.lethal_damage_needed(cid, deathtouch) else { return 0 };
        let excess = amount.saturating_sub(lethal);
        if excess > 0
            && let Some(c) = self.battlefield_find_mut(cid)
        {
            c.excess_damage_this_turn = c.excess_damage_this_turn.saturating_add(excess);
            let seat = c.controller;
            self.note_excess_damaged_seat(seat);
        }
        excess
    }

    /// CR 120.4a — damage beyond a planeswalker's loyalty is excess too.
    /// Returns the excess.
    pub(crate) fn note_planeswalker_excess(&mut self, cid: CardId, amount: u32) -> u32 {
        if let Some(c) = self.battlefield_find(cid)
            && amount > c.counter_count(CounterType::Loyalty)
        {
            let (seat, excess) = (c.controller, amount - c.counter_count(CounterType::Loyalty));
            self.note_excess_damaged_seat(seat);
            return excess;
        }
        0
    }

    /// CR 120.3c — damage takes that many loyalty counters off `cid`.
    pub(crate) fn remove_loyalty_for_damage(&mut self, cid: CardId, amount: u32, events: &mut Vec<GameEvent>) {
        let current = self.battlefield_find(cid).map_or(0, |c| c.counter_count(CounterType::Loyalty));
        let new_loyalty = self.loyalty_after_damage(cid, current, amount);
        let Some(c) = self.battlefield_find_mut(cid) else { return };
        c.counters.insert(CounterType::Loyalty, new_loyalty);
        events.push(GameEvent::LoyaltyChanged { card_id: cid, new_loyalty: new_loyalty as i32 });
        let count = current.saturating_sub(new_loyalty);
        if count > 0 {
            events.push(GameEvent::CounterRemoved { card_id: cid, counter_type: CounterType::Loyalty, count });
        }
    }

    /// CR 120.3 — a creature that is a planeswalker too, just dealt damage as a
    /// creature, loses the loyalty as well.
    pub(crate) fn damage_walker_creature(&mut self, cid: CardId, amount: u32, events: &mut Vec<GameEvent>) {
        if amount > 0
            && self.battlefield_find(cid).is_some_and(|c| {
                c.counter_count(CounterType::Loyalty) > 0
                    && self.computed_has_card_type(c, crate::card::CardType::Planeswalker)
            })
        {
            self.remove_loyalty_for_damage(cid, amount, events);
        }
    }

    /// The other half: a planeswalker that is a creature too, just dealt damage
    /// as a planeswalker, has it marked (or gets the wither counters) as well.
    pub(crate) fn mark_creature_walker(
        &mut self,
        cid: CardId,
        amount: u32,
        as_counters: bool,
        deathtouch: bool,
        events: &mut Vec<GameEvent>,
    ) {
        if amount == 0 || !self.battlefield_find(cid).is_some_and(|c| self.computed_is_creature(c)) {
            return;
        }
        let n = if as_counters { self.place_counters(cid, CounterType::MinusOneMinusOne, amount) } else { 0 };
        if n > 0 {
            events.push(GameEvent::CounterAdded {
                card_id: cid,
                counter_type: CounterType::MinusOneMinusOne,
                count: n,
                placer: self.resolution_causer,
            });
        }
        if let Some(c) = self.battlefield_find_mut(cid) {
            if !as_counters {
                c.damage = c.damage.saturating_add(amount);
            }
            c.dealt_deathtouch_damage |= deathtouch;
        }
    }

    /// CR 120.10 / 120.4a — announce `excess` damage just noted on `cid` (a
    /// creature or planeswalker still on the battlefield) as the matching
    /// excess-damage event. Noncombat excess also feeds
    /// `DealtExcessDamage { noncombat_only }` (Fall of Cair Andros, Toralf).
    pub(crate) fn push_excess_damage_event(
        &self,
        cid: CardId,
        excess: u32,
        combat: bool,
        events: &mut Vec<GameEvent>,
    ) {
        if excess == 0 {
            return;
        }
        let Some(c) = self.battlefield_find(cid) else { return };
        let controller = c.controller;
        events.push(if combat {
            GameEvent::ExcessCombatDamage { card_id: cid, controller, amount: excess }
        } else {
            GameEvent::ExcessNoncombatDamage { card_id: cid, controller, amount: excess }
        });
    }

    fn note_excess_damaged_seat(&mut self, seat: usize) {
        if !self.turn.excess_damaged_seats.contains(&seat) {
            self.turn.excess_damaged_seats.push(seat);
        }
    }

    /// CR 122.1c — a shield counter: "if damage would be dealt to this
    /// permanent, prevent that damage and remove a shield counter". True when
    /// the damage is prevented. CR 615.12 — unpreventable damage from `source`
    /// is dealt and the counter still goes (SNC ruling). Shared by the
    /// noncombat funnel and every combat damage leg.
    pub(crate) fn consume_shield_counter(
        &mut self,
        cid: CardId,
        source: Option<CardId>,
        combat: bool,
        events: &mut Vec<GameEvent>,
    ) -> bool {
        // Read first: a `_mut` find can unshare the card's data (CoW).
        // Combat damage dealt together is one event: one counter, not one a source.
        let shed = combat && self.scratch.combat_counter_shed.contains(&cid);
        if !shed && self.battlefield_find(cid).is_none_or(|c| c.counter_count(CounterType::Shield) == 0) {
            return false;
        }
        if shed {
            return !self.damage_is_unpreventable_now_for(source, combat);
        }
        if combat {
            self.scratch.combat_counter_shed.push(cid);
        }
        let Some(c) = self.battlefield_find_mut(cid) else { return false };
        c.remove_counters(CounterType::Shield, 1);
        // No 0-count residue (CR 700.9 IsModified).
        if c.counter_count(CounterType::Shield) == 0 {
            c.counters.remove(&CounterType::Shield);
        }
        events.push(GameEvent::CounterRemoved { card_id: cid, counter_type: CounterType::Shield, count: 1 });
        !self.damage_is_unpreventable_now_for(source, combat)
    }

    /// CR 615.1 / 615.7 / 615.12 — apply prevention shields to a pending damage
    /// event aimed at `ent`: "prevent all" zeroes it, "prevent next N" soaks up
    /// to N then expires; bypassed while `damage_cant_be_prevented_this_turn`.
    /// Emits `GameEvent::DamagePrevented` (CR 615.13) and returns the
    /// unprevented remainder.
    pub fn apply_prevention_shields(
        &mut self,
        ent: EntityRef,
        amount: u32,
        source: Option<crate::card::CardId>,
        events: &mut Vec<GameEvent>,
    ) -> u32 {
        let statics = prevent_static_scan(self);
        self.apply_prevention_shields_with(ent, amount, source, events, statics, false)
    }

    /// [`apply_prevention_shields`](Self::apply_prevention_shields) for a
    /// combat damage event: `combat_only` shields (Forcefield) apply too.
    pub fn apply_combat_prevention_shields(
        &mut self,
        ent: EntityRef,
        amount: u32,
        source: Option<crate::card::CardId>,
        events: &mut Vec<GameEvent>,
    ) -> u32 {
        let statics = prevent_static_scan(self);
        self.apply_prevention_shields_with(ent, amount, source, events, statics, true)
    }

    /// [`Self::damage_is_unpreventable`] for a caller without a scan.
    pub(crate) fn unpreventable_from(&self, source: crate::card::CardId) -> bool {
        self.damage_is_unpreventable(Some(source), prevent_static_scan(self))
    }

    /// CR 615.12 — can damage from `source` not be prevented right now: the
    /// turn flag, a `DamageCantBePrevented` static, Questing Beast's creature
    /// damage, or Excruciator's own. `statics` is [`prevent_static_scan`]'s.
    pub(crate) fn damage_is_unpreventable(
        &self,
        source: Option<crate::card::CardId>,
        statics: u32,
    ) -> bool {
        if self.prevention_off()
            || (statics & prevent_static::CANT_PREVENT != 0 && self.damage_cant_be_prevented_now())
        {
            return true;
        }
        // CR 615.12 (scoped) — Questing Beast: combat damage dealt by creatures
        // the controller controls can't be prevented. Bypass shields when the
        // damage source is a creature whose controller has the static.
        if statics & prevent_static::COMBAT_UNPREVENTABLE != 0
            && let Some(src_id) = source
            && let Some(src) = self.battlefield_find(src_id)
            && self.computed_is_creature(src)
        {
            let ctrl = src.controller;
            let unpreventable = self.battlefield.iter().any(|c| {
                self.live_statics(c).iter().any(|sa| {
                    matches!(sa.effect, crate::effect::StaticEffect::CombatDamageCantBePrevented)
                        || (c.controller == ctrl
                            && matches!(
                                sa.effect,
                                crate::effect::StaticEffect::ControllerCreaturesCombatDamageCantBePrevented
                            ))
                })
            });
            if unpreventable {
                return true;
            }
        }
        // CR 615.12 (source-scoped) — Excruciator: damage dealt by this
        // permanent can't be prevented. Keyed on the damage source itself.
        if statics & prevent_static::SOURCE_UNPREVENTABLE != 0
            && let Some(src_id) = source
            && self.battlefield_find(src_id).is_some_and(|src| {
                self.live_statics(src).iter().any(|sa| {
                    matches!(sa.effect, crate::effect::StaticEffect::SourceDamageCantBePrevented)
                })
            })
        {
            return true;
        }
        false
    }

    /// [`damage_is_unpreventable`](Self::damage_is_unpreventable) with its
    /// own board scan.
    pub(crate) fn damage_is_unpreventable_now(&self, source: Option<crate::card::CardId>) -> bool {
        self.damage_is_unpreventable(source, prevent_static_scan(self))
    }

    /// [`damage_is_unpreventable_now`](Self::damage_is_unpreventable_now) for
    /// a damage event that is (`combat`) or isn't combat damage: Questing
    /// Beast's and Frenzied Baloth's statics name combat damage only.
    pub(crate) fn damage_is_unpreventable_now_for(&self, source: Option<crate::card::CardId>, combat: bool) -> bool {
        self.damage_is_unpreventable(source, combat_masked(prevent_static_scan(self), combat))
    }

    /// "If damage would be dealt to this while it has a [kind] counter, prevent that damage and remove
    /// that many counters" (Polukranos, Unchained): whether it applies to `amount` for `cid`. The counters
    /// go though the damage can't be prevented (CR 615.12).
    fn shed_counters_for_damage(
        &mut self,
        cid: crate::card::CardId,
        amount: u32,
        combat: bool,
        prevented: bool,
        events: &mut Vec<GameEvent>,
    ) -> bool {
        if amount == 0 {
            return false;
        }
        let Some((kind, single, deal_removed, or_sacrifice)) = self.battlefield_find(cid).and_then(|c| {
            self.live_statics(c).iter().find_map(|sa| match sa.effect {
                crate::effect::StaticEffect::PreventDamageByRemovingCounters { kind, single, even_without, deal_removed, or_sacrifice } => {
                    (even_without || c.counter_count(kind) > 0 || combat && self.scratch.combat_counter_shed.contains(&cid))
                        .then_some((kind, single, deal_removed, or_sacrifice))
                }
                _ => None,
            })
        }) else {
            return false;
        };
        if prevented {
            events.push(GameEvent::DamagePrevented { amount, to_player: None, to_card: Some(cid) });
        }
        // Damage dealt together is one event: one counter, not one a source.
        if single && combat {
            if self.scratch.combat_counter_shed.contains(&cid) {
                return true;
            }
            self.scratch.combat_counter_shed.push(cid);
        }
        // CR 122.8-style bookkeeping: the counters removed are an event
        // (Protean Hydra's "whenever a +1/+1 counter is removed").
        if let Some(c) = self.battlefield_find_mut(cid) {
            let had = c.counter_count(kind);
            c.remove_counters(kind, if single { 1 } else { amount });
            let removed = had - c.counter_count(kind);
            let controller = c.controller;
            if removed > 0 {
                events.push(GameEvent::CounterRemoved { card_id: cid, counter_type: kind, count: removed });
                // CR 603.12 — Magma Pummeler's "when counters are removed
                // this way, it deals that much damage to any target".
                if deal_removed {
                    self.queue_prevention_reflexive_damage(cid, controller, removed, false);
                }
            }
            // Underdark Beholder: "If you can't, sacrifice it."
            if or_sacrifice && removed < amount {
                self.sacrifice_by(&EffectContext::for_ability(cid, controller, None), cid, controller, events);
            }
        }
        true
    }

    /// [`apply_prevention_shields`](Self::apply_prevention_shields) with
    /// [`prevent_static_scan`]'s mask: each battlefield-static leg of the
    /// funnel is skipped when no permanent carries its family. See
    /// [`prevent_static`].
    pub(crate) fn apply_prevention_shields_with(
        &mut self,
        ent: EntityRef,
        amount: u32,
        source: Option<crate::card::CardId>,
        events: &mut Vec<GameEvent>,
        statics: u32,
        combat: bool,
    ) -> u32 {
        use crate::game::types::PreventionTarget;
        debug_assert!(
            statics & prevent_static::CANT_PREVENT != 0 || !self.damage_cant_be_prevented_now(),
            "prevent_static_scan missed a DamageCantBePrevented static",
        );
        // CR 615.12 — unpreventable damage leaves every shield untouched,
        // Dark Sphere's half-shield included.
        if self.damage_is_unpreventable(source, combat_masked(statics, combat)) {
            // "Prevent that damage and put that many +1/+1 counters on it": the counters
            // still go on (Gatta and Luzzu's ruling).
            if amount > 0
                && let EntityRef::Permanent(cid) = ent
                && self.turn.prevention_shields.iter().any(|s| s.counters_stand && s.target == PreventionTarget::Permanent(cid))
            {
                let n = self.place_counters(cid, CounterType::PlusOnePlusOne, amount);
                if n > 0 {
                    events.push(GameEvent::CounterAdded {
                        card_id: cid,
                        counter_type: CounterType::PlusOnePlusOne,
                        count: n,
                        placer: self.resolution_causer,
                    });
                }
            }
            if let EntityRef::Permanent(cid) = ent
                && statics & prevent_static::REMOVE_COUNTERS != 0
            {
                self.shed_counters_for_damage(cid, amount, combat, false, events);
            }
            // A redirection or "destroy it instead" prevents nothing, so it still applies.
            return if self.turn.prevention_shields.iter().any(replaces_damage) {
                self.apply_shields(ent, amount, source, events, combat, true)
            } else {
                amount
            };
        }
        // Dark Sphere — "prevent half that damage, rounded down" from the next
        // source to hit you this turn. One shield, one damage event.
        if let EntityRef::Player(p) = ent
            && let Some(i) = self.players[p].halved_sources.iter().position(|c| Some(*c) == source)
        {
            self.players[p].halved_sources.remove(i);
            let prevented = amount / 2;
            if prevented > 0 {
                events.push(GameEvent::DamagePrevented {
                    amount: prevented,
                    to_player: Some(p),
                    to_card: None,
                });
            }
            return self.apply_prevention_shields_with(
                ent,
                amount - prevented,
                source,
                events,
                statics,
                combat,
            );
        }
        // CR 615 — damage from a spell or ability that TARGETS the recipient
        // (Silhouette's turn shield, Bronze Horse's static). The resolution's
        // own target list is the discriminator.
        if let (EntityRef::Permanent(tgt), Some(_)) = (ent, source)
            && self.scratch.resolution_targets.contains(&tgt)
        {
            let shielded = self.targeting_damage_prevented_this_turn.contains(&tgt)
                || (statics & prevent_static::TARGETING_SHIELD != 0
                    && self.battlefield_find(tgt).is_some_and(|c| {
                    self.live_statics(c).iter().any(|sa| {
                        matches!(
                            sa.effect,
                            crate::effect::StaticEffect::PreventTargetingDamageWhileYouControlAnotherCreature
                        )
                    }) && self
                        .battlefield
                        .iter()
                        .any(|o| o.id != tgt && o.controller == c.controller && self.computed_is_creature(o))
                }));
            if shielded {
                if amount > 0 {
                    events.push(GameEvent::DamagePrevented {
                        amount,
                        to_player: None,
                        to_card: Some(tgt),
                    });
                }
                return 0;
            }
        }
        // CR 615 — "prevent all damage that would be dealt to this creature by
        // creatures it's blocking" (Wall of Vapor). Combat and noncombat alike,
        // so it sits in the funnel rather than the combat resolver.
        debug_assert!(
            statics & (prevent_static::FROM_BLOCKED | prevent_static::FROM_MATCHING) != 0
                || !matches!((ent, source), (EntityRef::Permanent(t), Some(s))
                    if self.damage_from_blocked_prevented(t, s)
                        || self.combat_damage_from_matching_prevented(t, s)),
            "prevent_static_scan missed a blocked/matching damage shield",
        );
        if statics & (prevent_static::FROM_BLOCKED | prevent_static::FROM_MATCHING) != 0
            && let (EntityRef::Permanent(tgt), Some(src)) = (ent, source)
            && (self.damage_from_blocked_prevented(tgt, src)
                || self.combat_damage_from_matching_prevented(tgt, src))
        {
            if amount > 0 {
                events.push(GameEvent::DamagePrevented {
                    amount,
                    to_player: None,
                    to_card: Some(tgt),
                });
            }
            return 0;
        }
        // CR 615.7 — "prevent all damage [source] would deal this turn"
        // (Burrenton Forge-Tender's chosen source, Hallow, Awe Strike). Lives
        // here rather than in `deal_damage_to_from` so the combat path — which
        // reaches this funnel directly — honours it too.
        if let Some(src) = source
            && let Some(pos) = self.applied_source_shield(src, ent)
        {
            let shield = self.damage_prevented_sources[pos].clone();
            // CR 615.8 — a "next time it would deal damage" shield expires
            // after soaking one instance; the source's other shields stay.
            if shield.one_instance {
                self.damage_prevented_sources[pos].spent = true;
                self.note_one_shot_spent(combat);
            }
            if amount > 0 {
                let (to_player, to_card) = match ent {
                    EntityRef::Player(p) => (Some(p), None),
                    EntityRef::Permanent(id) | EntityRef::Card(id) => (None, Some(id)),
                };
                events.push(GameEvent::DamagePrevented { amount, to_player, to_card });
                // Hallow / Awe Strike — "gain life equal to the damage
                // prevented this way." Samite Ministration gates the refund on
                // the source's colour, rechecked here (CR 615.9).
                let color_ok = shield.gain_life_colors.is_empty()
                    || self
                        .computed_permanent(src)
                        .map(|cp| cp.colors)
                        .or_else(|| {
                            self.offboard_source(src).map(|c| self.color_set_here(c))
                        })
                        .is_some_and(|cs| shield.gain_life_colors.iter().any(|c| cs.contains(c)));
                if let Some(seat) = shield.gain_life_to.filter(|_| color_ok) {
                    self.adjust_life_emit(seat, crate::game::life_amount(amount), events);
                }
                // "When damage is prevented this way, …" (New Way Forward) —
                // a reflexive trigger reading how much was prevented.
                if let Some(rider) = shield.rider.clone() {
                    let mut rctx = crate::game::effects::EffectContext::for_spell(
                        shield.rider_controller,
                        None,
                        0,
                        0,
                    );
                    rctx.source = shield.rider_source.or(Some(src));
                    rctx.targets = shield.rider_targets.clone();
                    rctx.trigger_source = Some(EntityRef::Permanent(src));
                    rctx.event_amount = amount;
                    if let Ok(mut sub) = self.resolve_effect_driven(&rider, &rctx) {
                        events.append(&mut sub);
                    }
                }
            }
            return 0;
        }
        // Protection from everything (The One Ring) — all damage to the
        // player is prevented until their next turn; Selfless Squire's
        // "prevent all damage that would be dealt to you this turn";
        // Morningtide's Light's "until your next turn".
        if let EntityRef::Player(p) = ent
            && (self.players[p].protected_from_everything
                || self.players[p].all_damage_prevented_this_turn
                || self.players[p].all_damage_prevented_until_next_turn)
        {
            if amount > 0 {
                events.push(GameEvent::DamagePrevented { amount, to_player: Some(p), to_card: None });
            }
            return 0;
        }
        // CR 702.16e — protection from a player prevents damage from sources
        // that player controls (Guardian Archon, Eon Frolicker).
        if let (EntityRef::Player(p), Some(src)) = (ent, source)
            && (self.players[p].protected_from_seats_eot | self.players[p].protected_from_seats_until_next_turn) != 0
            && self.damage_source_controller(src).is_some_and(|q| self.players[p].protected_from_seat(q))
        {
            if amount > 0 {
                events.push(GameEvent::DamagePrevented { amount, to_player: Some(p), to_card: None });
            }
            return 0;
        }
        // CR 702.16e — protection from a color prevents that color's damage
        // to the player (Seht's Tiger).
        if let (EntityRef::Player(p), Some(src)) = (ent, source)
            && !self.players[p].protection_colors_eot.is_empty()
            && self.source_colors(src).iter().any(|c| self.players[p].protection_colors_eot.contains(c))
            && !self.ghostly_source(src)
        {
            if amount > 0 {
                events.push(GameEvent::DamagePrevented { amount, to_player: Some(p), to_card: None });
            }
            return 0;
        }
        // CR 615.10 — "if a [filter] source would deal damage to you, prevent
        // N of that damage" (Sphere of Purity). Per-event, controller-scoped.
        let mut amount = amount;
        if statics & prevent_static::REDUCE_FROM_SOURCE != 0
            && let (EntityRef::Player(p), Some(src)) = (ent, source)
        {
            let shaved: u32 = self
                .battlefield
                .iter()
                .chain(self.command_zone_sources())
                .filter(|c| c.controller == p)
                .flat_map(|c| self.live_statics(c).iter())
                .filter_map(|sa| match &sa.effect {
                    crate::effect::StaticEffect::ReduceDamageToControllerFromSource {
                        filter,
                        amount,
                    } => Some((filter.clone(), *amount)),
                    // CR 702.16e — protection prevents all of it.
                    crate::effect::StaticEffect::ControllerProtectionFromMatching { filter } => {
                        Some((filter.clone(), u32::MAX))
                    }
                    _ => None,
                })
                .filter(|(filter, _)| {
                    let filter = &*self.as_damage_source(filter, src);
                    // A spell source (Lightning Bolt) is off the battlefield
                    // by the time it deals damage; read the card wherever it
                    // is so "a source an opponent controls" sees it.
                    if self.battlefield_find(src).is_none() {
                        if let Some(card) = self.offboard_source(src) {
                            return self.evaluate_requirement_on_card(filter, card, p);
                        }
                        // Mid-resolution the spell is in no zone: rebuild it
                        // from the resolving snapshot, controlled by its caster.
                        if let (Some((id, caster, ..)), Some(snap)) =
                            (&self.scratch.resolving_source, &self.scratch.resolving_spell_snapshot)
                            && *id == src
                        {
                            let card = crate::card::CardInstance::new(src, snap.definition.clone(), *caster);
                            return self.evaluate_requirement_on_card(filter, &card, p);
                        }
                    }
                    self.evaluate_requirement_static(
                        filter,
                        &crate::game::types::Target::Permanent(src),
                        p,
                        Some(src),
                    )
                })
                .map(|(_, n)| n)
                // A protection static shaves `u32::MAX`; two of them saturate.
                .fold(0u32, u32::saturating_add);
            let soaked = shaved.min(amount);
            if soaked > 0 {
                events.push(GameEvent::DamagePrevented {
                    amount: soaked,
                    to_player: Some(p),
                    to_card: None,
                });
                amount -= soaked;
                if amount == 0 {
                    return 0;
                }
            }
        }
        // CR 615 — Cover of Winter: X of a creature's combat damage to the
        // static's controller or a creature they control, X its counters —
        // X in total across that creature's recipients this damage step.
        if combat
            && statics & prevent_static::COMBAT_FROM_CREATURES != 0
            && amount > 0
            && let Some(src) = source
            && self.battlefield_find(src).is_some_and(|c| self.computed_is_creature(c))
            && let Some(owner) = match ent {
                EntityRef::Player(p) => Some(p),
                EntityRef::Permanent(cid) => {
                    self.battlefield_find(cid).filter(|c| self.computed_is_creature(c)).map(|c| c.controller)
                }
                EntityRef::Card(_) => None,
            }
        {
            let shaved: u32 = self
                .battlefield
                .iter()
                .filter(|c| c.controller == owner)
                .flat_map(|c| {
                    self.live_statics(c).iter().filter_map(move |sa| match sa.effect {
                        crate::effect::StaticEffect::ReduceCreatureCombatDamageToYouAndYoursByCounters {
                            counter,
                        } => Some(c.counter_count(counter)),
                        _ => None,
                    })
                })
                .sum();
            let used = self
                .scratch
                .combat_counter_shield_used
                .iter()
                .find(|e| e.0 == src && e.1 == owner)
                .map_or(0, |e| e.2);
            let soaked = shaved.saturating_sub(used).min(amount);
            if soaked > 0 {
                let budget = &mut self.scratch.combat_counter_shield_used;
                match budget.iter_mut().find(|e| e.0 == src && e.1 == owner) {
                    Some(e) => e.2 += soaked,
                    None => budget.push((src, owner, soaked)),
                }
                let (to_player, to_card) = match ent {
                    EntityRef::Player(p) => (Some(p), None),
                    EntityRef::Permanent(id) | EntityRef::Card(id) => (None, Some(id)),
                };
                events.push(GameEvent::DamagePrevented { amount: soaked, to_player, to_card });
                amount -= soaked;
                if amount == 0 {
                    return 0;
                }
            }
        }
        // Callous Giant — "if a source would deal N or less damage to this,
        // prevent that damage": all-or-nothing on the whole event.
        if statics & prevent_static::SMALL_DAMAGE != 0
            && let EntityRef::Permanent(cid) = ent
            && amount > 0
            && self.battlefield_find(cid).is_some_and(|c| {
                self.live_statics(c).iter().any(|sa| {
                    matches!(sa.effect,
                        crate::effect::StaticEffect::PreventSmallDamageToThis { max } if amount <= max)
                })
            })
        {
            events.push(GameEvent::DamagePrevented {
                amount,
                to_player: None,
                to_card: Some(cid),
            });
            return 0;
        }
        // CR 702.64 — Absorb N on the damaged creature prevents N of this
        // event's damage per instance (each instance applies separately).
        // The gate is the same shape as the protection one above it: the
        // answer is `0` on every board with no Absorb source, and proving that
        // was a whole-game gather per damage event aimed at a permanent.
        if let EntityRef::Permanent(cid) = ent
            && self.card_keyword_possible(cid, |k| {
                matches!(k, crate::card::Keyword::Absorb(_))
            })
        {
            let absorbed: u32 = self
                .computed_permanent(cid)
                .map(|cp| {
                    cp.keywords()
                        .iter()
                        .filter_map(|k| match k {
                            crate::card::Keyword::Absorb(n) => Some(*n),
                            _ => None,
                        })
                        .sum()
                })
                .unwrap_or(0);
            let soaked = absorbed.min(amount);
            if soaked > 0 {
                events.push(GameEvent::DamagePrevented {
                    amount: soaked,
                    to_player: None,
                    to_card: Some(cid),
                });
                amount -= soaked;
                if amount == 0 {
                    return 0;
                }
            }
        }
        // Shield of the Avatar — an attached source prevents N of the damage,
        // where N counts the equipment controller's matching permanents.
        if statics & prevent_static::ATTACHED_PER_PERM != 0
            && let EntityRef::Permanent(cid) = ent
            && amount > 0
        {
            let shields: Vec<_> = self
                .battlefield
                .iter()
                .filter(|c| c.attached_to == Some(cid))
                .flat_map(|c| {
                    self.live_statics(c).iter().filter_map(move |sa| match &sa.effect {
                        crate::effect::StaticEffect::PreventDamageToAttachedPerPermanent {
                            filter,
                        } => Some((c.controller, filter.clone())),
                        _ => None,
                    })
                })
                .collect();
            let soak: u32 = shields
                .iter()
                .map(|(ctrl, filter)| {
                    self.battlefield
                        .iter()
                        .filter(|c| {
                            self.evaluate_requirement(
                                filter,
                                &crate::game::types::Target::Permanent(c.id),
                                *ctrl,
                            )
                        })
                        .count() as u32
                })
                .sum();
            let soak = soak.saturating_add(self.attached_damage_soak(cid, source));
            let soaked = soak.min(amount);
            if soaked > 0 {
                events.push(GameEvent::DamagePrevented {
                    amount: soaked,
                    to_player: None,
                    to_card: Some(cid),
                });
                amount -= soaked;
                if amount == 0 {
                    return 0;
                }
            }
        }
        // Ajani Steadfast's emblem — "prevent all but 1 of that damage" to its
        // owner and to planeswalkers they control.
        if amount > 1 {
            let protected_seat = match ent {
                EntityRef::Player(p) => Some(p),
                EntityRef::Permanent(cid) => self
                    .battlefield_find(cid)
                    .filter(|c| self.computed_has_card_type(c, crate::card::CardType::Planeswalker))
                    .map(|c| c.controller),
                EntityRef::Card(_) => None,
            };
            // Hyperion — the damaged player, or the controller of a damaged
            // Hero creature, controls the static.
            let hero_seat = (statics & prevent_static::ALL_BUT_ONE != 0)
                .then(|| match ent {
                    EntityRef::Player(p) => Some(p),
                    EntityRef::Permanent(cid) => self
                        .battlefield_find(cid)
                        .filter(|_| {
                            self.computed_permanent(cid).is_some_and(|cp| {
                                cp.card_types().contains(&crate::card::CardType::Creature)
                                    && cp.is_type(crate::card::CreatureType::Hero)
                            })
                        })
                        .map(|c| c.controller),
                    EntityRef::Card(_) => None,
                })
                .flatten()
                .filter(|&seat| {
                    self.battlefield.iter().any(|c| {
                        c.controller == seat
                            && self.live_statics(c).iter().any(|sa| {
                                matches!(sa.effect, crate::effect::StaticEffect::PreventAllButOneDamageToYouAndYourHeroes)
                            })
                    })
                });
            let emblem_seat = protected_seat.filter(|&seat| {
                self.players[seat].emblems.iter().any(|e| {
                    e.statics.iter().any(|sa| {
                        matches!(
                            sa.effect,
                            crate::effect::StaticEffect::PreventAllButOneDamageToYouAndYourPlaneswalkers
                        )
                    })
                })
            });
            if let Some(seat) = emblem_seat.or(hero_seat) {
                events.push(GameEvent::DamagePrevented {
                    amount: amount - 1,
                    to_player: matches!(ent, EntityRef::Player(_)).then_some(seat),
                    to_card: match ent {
                        EntityRef::Permanent(c) => Some(c),
                        _ => None,
                    },
                });
                return 1;
            }
        }
        if let EntityRef::Permanent(cid) = ent
            && statics & prevent_static::REMOVE_COUNTERS != 0
            && self.shed_counters_for_damage(cid, amount, combat, true, events)
        {
            return 0;
        }
        // Phyrexian Vindicator — "If damage would be dealt to this creature,
        // prevent that damage. When damage is prevented this way, this
        // creature deals that much damage to any other target" (auto-picked).
        if statics & prevent_static::THIS_REDIRECT != 0
            && let EntityRef::Permanent(cid) = ent
            && amount > 0
            && self.battlefield_find(cid).is_some_and(|c| {
                self.live_statics(c).iter().any(|sa| {
                    matches!(
                        sa.effect,
                        crate::effect::StaticEffect::PreventDamageToThisRedirect
                    )
                })
            })
        {
            events.push(GameEvent::DamagePrevented {
                amount,
                to_player: None,
                to_card: Some(cid),
            });
            let controller = self.battlefield_find(cid).map(|c| c.controller).unwrap_or(0);
            self.queue_prevention_reflexive_damage(cid, controller, amount, true);
            return 0;
        }
        // Energy Field — "prevent all damage that would be dealt to you by
        // sources you don't control." The source's controller is read from the
        // battlefield, falling back to the resolving spell's caster.
        if statics & prevent_static::FROM_OTHERS != 0
            && let EntityRef::Player(p) = ent
            && amount > 0
            && self.battlefield.iter().any(|c| {
                c.controller == p
                    && self.live_statics(c).iter().any(|sa| {
                        matches!(
                            sa.effect,
                            crate::effect::StaticEffect::PreventAllDamageToControllerFromOthersSources
                        )
                    })
            })
        {
            let src_ctrl = source.and_then(|id| self.damage_source_controller(id));
            if src_ctrl != Some(p) {
                events.push(GameEvent::DamagePrevented {
                    amount,
                    to_player: Some(p),
                    to_card: None,
                });
                return 0;
            }
        }
        // Energy Storm — "prevent all damage that would be dealt by instant
        // and sorcery spells."
        if statics & prevent_static::ALL_SPELL != 0 && amount > 0 && source.is_some_and(|s| self.damage_source_is_spell(s))
        {
            events.push(GameEvent::DamagePrevented {
                amount,
                to_player: if let EntityRef::Player(p) = ent { Some(p) } else { None },
                to_card: if let EntityRef::Permanent(c) = ent { Some(c) } else { None },
            });
            return 0;
        }
        // Rem Karolus — "if a spell would deal damage to you or another
        // permanent you control, prevent that damage."
        if statics & prevent_static::SPELL_SHIELD != 0
            && amount > 0
            && source.is_some_and(|s| self.damage_source_is_spell(s))
        {
            let (side, this) = match ent {
                EntityRef::Player(p) => (Some(p), None),
                EntityRef::Permanent(c) => (self.battlefield_find(c).map(|c| c.controller), Some(c)),
                EntityRef::Card(_) => (None, None),
            };
            let shielded = side.is_some_and(|p| {
                self.battlefield.iter().any(|c| {
                    c.controller == p
                        && Some(c.id) != this
                        && self.live_statics(c).iter().any(|sa| {
                            matches!(
                                sa.effect,
                                crate::effect::StaticEffect::PreventSpellDamageToYouAndYourOtherPermanents
                            )
                        })
                })
            });
            if shielded {
                events.push(GameEvent::DamagePrevented {
                    amount,
                    to_player: if let EntityRef::Player(p) = ent { Some(p) } else { None },
                    to_card: this,
                });
                return 0;
            }
        }
        // Gideon's Intervention — damage to you or yours from a source with
        // the name its controller chose.
        if statics & prevent_static::NAMED_SHIELD != 0 && amount > 0 && self.named_source_shield(ent, source) {
            events.push(GameEvent::DamagePrevented {
                amount,
                to_player: if let EntityRef::Player(p) = ent { Some(p) } else { None },
                to_card: if let EntityRef::Permanent(c) = ent { Some(c) } else { None },
            });
            return 0;
        }
        if let EntityRef::Permanent(c) = ent
            && self.all_damage_to_matches_a_shield(c)
        {
            return 0;
        }
        if self.turn.prevention_shields.is_empty() {
            return amount;
        }
        self.apply_shields(ent, amount, source, events, combat, false)
    }

    /// The turn's shields over one damage event; `replacements_only` for damage
    /// that can't be prevented (CR 615.12).
    fn apply_shields(
        &mut self,
        ent: EntityRef,
        amount: u32,
        source: Option<crate::card::CardId>,
        events: &mut Vec<GameEvent>,
        combat: bool,
        replacements_only: bool,
    ) -> u32 {
        use crate::game::types::PreventionTarget;
        let (to_player, to_card, key) = match ent {
            EntityRef::Player(p) => (Some(p), None, PreventionTarget::Player(p)),
            EntityRef::Permanent(c) => (None, Some(c), PreventionTarget::Permanent(c)),
            EntityRef::Card(_) => return amount,
        };
        // Refraction Trap — a team shield's shared pool also covers the seat's
        // permanents, so resolve the damaged object's controller once.
        let team_key = match ent {
            EntityRef::Player(p) => Some(PreventionTarget::PlayerAndPermanents(p)),
            EntityRef::Permanent(c) => self
                .battlefield_find(c)
                .map(|c| PreventionTarget::PlayerAndPermanents(c.controller)),
            EntityRef::Card(_) => None,
        };
        // Surge of Salvation — a shield over a seat's creatures.
        let creature_key = match ent {
            EntityRef::Permanent(c) => self
                .battlefield_find(c)
                .filter(|c| self.computed_is_creature(c))
                .map(|c| PreventionTarget::CreaturesOf(c.controller)),
            _ => None,
        };
        let walker_of = match ent {
            EntityRef::Permanent(c) if self.turn.prevention_shields.iter().any(|s| matches!(s.target, PreventionTarget::PlaneswalkersOf(_))) => {
                self.battlefield_find(c).filter(|c| self.computed_has_card_type(c, crate::card::CardType::Planeswalker)).map(|c| c.controller)
            }
            _ => None,
        };
        let mut remaining = amount;
        let mut prevented = 0u32;
        // CR 615.1 — life gained by `gain_life` shields that soak damage.
        let mut life_gain = 0u32;
        // Deflecting Palm — damage soaked by `reflect` shields, dealt to
        // the source's controller after the shield pass (stamped controller
        // as the fallback when the source has left every visible zone).
        let mut reflected = 0u32;
        let mut reflect_ctrl: Option<usize> = None;
        // Carom / Razia — damage soaked by `redirect_to` shields, dealt to a
        // chosen permanent after the shield pass.
        let mut redirected: Vec<(crate::card::CardId, u32)> = Vec::new();
        let mut redirected_players: Vec<(usize, u32)> = Vec::new();
        // One-event (Circle of Protection) shields spent in this event.
        let mut spent_one_event: Vec<usize> = Vec::new();
        // Ria Ivor — (seat, prevented) mite mints owed after the loop.
        let mut mite_mints: Vec<(usize, u32)> = Vec::new();
        let mut exile_tolls: Vec<(usize, u32)> = Vec::new();
        let mut life_gain_to: Option<usize> = None;
        let mut counters_for_target: u32 = 0;
        let mut deferred_counters: Vec<((usize, CardId), CardId, CounterType, u32)> = Vec::new();
        let mut counter_kind = CounterType::PlusOnePlusOne;
        // Kill-Suit Cultist — the permanent to destroy after the shield pass
        // when a `destroy` shield soaks this event.
        let mut destroy_after: Option<crate::card::CardId> = None;
        // CR 615.7 — colors of the damage source, resolved before the loop
        // borrows the shield list (Avacyn's chosen-color shields).
        let src_colors = source
            .filter(|id| !self.ghostly_source(*id))
            .map(|id| self.card_colors_anywhere(id))
            .unwrap_or_default();
        // CR 609.7b — a source that has left every zone keeps its last known
        // characteristics; with nothing observable, the colour recheck can't
        // disprove a match. A resolving spell is known (its snapshot).
        let src_known =
            source.is_some_and(|id| self.find_card_anywhere(id).is_some() || self.resolving_spell(id).is_some());
        // CR 113.7a — a source that has left is judged as it last was.
        let src_creature = self.turn.prevention_shields.iter().any(|s| s.from_creatures)
            && source.is_some_and(|id| match self.battlefield_find(id).or_else(|| self.resolving_ability_card(id)) {
                Some(c) => self.computed_is_creature(c),
                None => self.find_card_anywhere(id).is_some_and(|c| c.definition.is_creature() && self.find_card_zone(id) != Some(crate::card::Zone::Stack)),
            });
        let src_spell = self.turn.prevention_shields.iter().any(|s| s.from_spells)
            && source
                .and_then(|id| self.resolving_spell_def(id).or_else(|| self.find_card_anywhere(id).map(|c| &**c.definition)))
                .is_some_and(|d| d.is_instant() || d.is_sorcery());
        let src_grounded = self.turn.prevention_shields.iter().any(|s| s.from_ground_attackers)
            && source.is_some_and(|s| self.is_or_was_attacking(s) && !self.permanent_has_keyword(s, &crate::card::Keyword::Flying));
        let src_attacking = self.turn.prevention_shields.iter().any(|s| s.from_attackers)
            && source.is_some_and(|id| self.is_or_was_attacking(id));
        let src_flying = self.turn.prevention_shields.iter().any(|s| s.from_flying)
            && source.is_some_and(|id| self.source_is_flying_creature(id));
        // Judgment of Alexander asks whether the soaked damage came from a creature still here to be answered.
        let mut answered: Vec<(usize, CardId)> = Vec::new();
        // Comeuppance — the source's controller, read only when a shield
        // filters or reflects on it (almost never).
        let src_ctrl = if self
            .turn
            .prevention_shields
            .iter()
            .any(|s| s.not_from_controller.is_some() || s.reflect_by.is_some())
        {
            source.and_then(|src| self.reflect_source_controller(src))
        } else {
            None
        };
        // The dealer, the amount, the aim, and who may decline (`None`: it just happens).
        let mut reflected_by: Vec<(crate::card::CardId, u32, Option<EntityRef>, Option<usize>)> = Vec::new();
        // CR 614.5 — shields already redirecting this event's damage.
        let chain: Option<Vec<RedirectKey>> =
            REDIRECT_CHAIN.with(|c| (!c.borrow().is_empty()).then(|| c.borrow().clone()));
        let mut redirect_keys: Vec<RedirectKey> = Vec::new();
        // A redirection whose new recipient is gone redirects nothing (Harm's
        // Way, Captain's Maneuver): the damage is dealt as it was going to be.
        let gone: Vec<crate::card::CardId> = self
            .turn
            .prevention_shields
            .iter()
            .filter_map(|s| s.redirect_to)
            .filter(|id| self.battlefield_find(*id).is_none_or(|c| !self.can_be_dealt_damage(c)))
            .collect();
        for (i, shield) in self
            .turn
            .prevention_shields
            .iter_mut()
            .enumerate()
            .filter(|(_, s)| {
                (s.target == key
                    || Some(s.target) == team_key
                    || Some(s.target) == creature_key
                    || match (s.target, ent) {
                        (PreventionTarget::PlayerAndCreatures(p), EntityRef::Player(q)) => p == q,
                        (PreventionTarget::PlayerAndCreatures(p), _) => creature_key == Some(PreventionTarget::CreaturesOf(p)),
                        (PreventionTarget::PlaneswalkersOf(p), _) => walker_of == Some(p),
                        _ => false,
                    }
                    || s.target == PreventionTarget::Anything)
                    && (!replacements_only || replaces_damage(s))
                    && (s.source.is_none() || s.source == source)
                    && (!s.from_creatures || src_creature)
                    && (!s.from_attackers || src_attacking)
                    && (!s.from_spells || src_spell)
                    && (!s.from_flying || src_flying)
                    && (!s.from_ground_attackers || src_grounded)
                    && (!src_known || s.source_color.is_none_or(|c| src_colors.contains(&c)))
                    && s.not_from_controller.is_none_or(|p| src_ctrl.is_some_and(|c| c != p))
                    && (combat || !s.combat_only)
                    && !s.redirect_to.is_some_and(|id| gone.contains(&id))
                    && chain.as_ref().is_none_or(|ch| !re_deals(s) || !ch.contains(&redirect_key(s)))
            })
        {
            if remaining == 0 {
                break;
            }
            let soak = match shield.remaining {
                None if shield.random_most > 0 => {
                    let soak = remaining.min({
                        use rand::RngExt;
                        self.rng.draw().random_range(1..=shield.random_most)
                    });
                    remaining -= soak;
                    soak
                }
                // Forcefield — all but `all_but` of the event.
                None if shield.all_but > 0 => {
                    let soak = remaining.saturating_sub(shield.all_but);
                    remaining -= soak;
                    soak
                }
                // Prevent-all: soak everything; the shield stays for the
                // turn unless it's a one-event shield.
                None => std::mem::take(&mut remaining),
                Some(ref mut n) => {
                    let soak = remaining.min(*n);
                    remaining -= soak;
                    *n -= soak;
                    soak
                }
            };
            if shield.one_event && soak > 0 {
                spent_one_event.push(i);
            }
            if soak > 0 && let Some(seat) = shield.mint_mites_for {
                mite_mints.push((seat, soak));
            }
            if soak > 0 && shield.counters_on_target {
                match (shield.counters_at_end_step, to_card) {
                    (Some(by), Some(cid)) => {
                        deferred_counters.push((by, cid, shield.counter_kind.unwrap_or(CounterType::PlusOnePlusOne), soak));
                    }
                    _ => {
                        counters_for_target += soak;
                        counter_kind = shield.counter_kind.unwrap_or(CounterType::PlusOnePlusOne);
                    }
                }
            }
            if soak > 0 && let Some(seat) = shield.exile_top_for {
                exile_tolls.push((seat, soak));
            }
            prevented += soak;
            if shield.gain_life
                // Shadowbane's rider only pays out on a black source.
                && shield.gain_life_color.is_none_or(|c| src_colors.contains(&c))
            {
                life_gain += soak;
                life_gain_to = life_gain_to.or(shield.gain_life_to);
            }
            if shield.reflect {
                reflected += soak;
                reflect_ctrl = reflect_ctrl.or(shield.source_controller);
                if soak > 0 {
                    redirect_keys.push(redirect_key(shield));
                }
            }
            if soak > 0 && let Some(by) = shield.reflect_by {
                let aim = shield.reflect_to.map(EntityRef::Permanent);
                // "You may have Channel Harm deal that much damage to target creature."
                let may = shield.reflect_to.and(shield.not_from_controller);
                reflected_by.push((by, soak, aim.or(shield.reflect_to_player.map(EntityRef::Player)), may));
                redirect_keys.push(redirect_key(shield));
            }
            if soak > 0 && let (Some(by), PreventionTarget::Player(seat)) = (shield.commanders_answer, shield.target) {
                answered.push((seat, by));
            }
            if soak > 0 && let Some(dst) = shield.redirect_to {
                redirected.push((dst, soak));
                redirect_keys.push(redirect_key(shield));
            }
            if soak > 0 && let Some(seat) = shield.redirect_to_player {
                redirected_players.push((seat, soak));
                redirect_keys.push(redirect_key(shield));
            }
            if shield.destroy && soak > 0 {
                destroy_after = to_card;
            }
        }
        // Drop spent "next N" shields and used one-event shields.
        let mut idx = 0;
        self.turn.prevention_shields.retain_mut(|s| {
            s.spent |= spent_one_event.contains(&idx);
            idx += 1;
            s.remaining != Some(0)
        });
        if !spent_one_event.is_empty() {
            self.note_one_shot_spent(combat);
        }
        if prevented > 0 && !replacements_only {
            events.push(GameEvent::DamagePrevented { amount: prevented, to_player, to_card });
        }
        for (seat, by) in answered {
            self.queue_commanders_answer(seat, by, source);
        }
        // Brace for Impact — one +1/+1 counter per point the shield soaked.
        if counters_for_target > 0
            && let Some(cid) = to_card
        {
            let n = self.place_counters(cid, counter_kind, counters_for_target);
            if n > 0 {
                events.push(GameEvent::CounterAdded {
                    card_id: cid,
                    counter_type: counter_kind,
                    count: n, placer: self.resolution_causer,
                });
            }
        }
        // Sacred Boon — "at the beginning of the next end step, put a +0/+1
        // counter on that creature for each 1 damage prevented this way".
        for ((controller, source), cid, kind, n) in deferred_counters {
            self.defer_prevention_counters(controller, source, cid, kind, n);
        }
        if life_gain > 0 && let Some(p) = life_gain_to.or(to_player) {
            self.adjust_life_emit(p, crate::game::life_amount(life_gain), events);
        }
        // Bone Mask — exile one card off the top per point the shield ate.
        for (seat, n) in exile_tolls {
            for _ in 0..n {
                if self.players[seat].library.is_empty() {
                    break;
                }
                let card = self.players[seat].library.remove(0);
                self.place_card_in_dest(card, seat, &ZoneDest::Exile, events);
            }
        }
        // Ria Ivor — one Phyrexian Mite per point of damage the shield ate.
        for (seat, n) in mite_mints {
            let def = crabomination_base::tokens::token_card_arc(
                &crabomination_base::tokens::phyrexian_mite_token(),
            );
            self.mint_tokens_scaled(def, seat, n, false, events);
        }
        // Kill-Suit Cultist — "destroy that creature instead". The shield
        // both prevented the damage (above) and now destroys the target.
        if let Some(cid) = destroy_after
            && self.battlefield_find(cid).is_some()
        {
            self.destroy_permanent(cid, false, events);
        }
        // Carom / Razia — redirect the soaked damage onto the chosen
        // permanent. Its own event, keyed to the original source so
        // protection/prevention on the new target still applies.
        let depth = REDIRECT_CHAIN.with(|c| {
            let mut c = c.borrow_mut();
            let depth = c.len();
            c.extend(redirect_keys);
            depth
        });
        // A backstop under the per-shield rule: a chain this deep is a loop
        // through some shield shape the key does not tell apart, and the
        // soaked damage stays prevented rather than overflow the stack.
        if depth >= 64 {
            REDIRECT_CHAIN.with(|c| c.borrow_mut().truncate(depth));
            return remaining;
        }
        for (dst, amt) in redirected {
            if self.battlefield_find(dst).is_some() {
                self.deal_redirected(EntityRef::Permanent(dst), amt, source, events);
            }
        }
        for (seat, amt) in redirected_players {
            self.deal_redirected(EntityRef::Player(seat), amt, source, events);
        }
        // Deflecting Palm's "deals that much damage to that source's
        // controller". The reflected damage is its own event (source: the
        // prevention effect, not the original source), so it can itself be
        // prevented/replaced — bounded because each reflect shield is
        // one-event and already spent.
        if reflected > 0 {
            let ctrl = source.and_then(|src| self.reflect_source_controller(src)).or(reflect_ctrl);
            if let Some(ctrl) = ctrl {
                self.deal_damage_to_from(EntityRef::Player(ctrl), reflected, None, events);
            }
        }
        // Comeuppance — back at a creature source, else at its controller.
        for (by, amt, aim, may) in reflected_by {
            match aim {
                Some(EntityRef::Permanent(dst)) if self.battlefield_find(dst).is_none() => continue,
                Some(EntityRef::Permanent(dst))
                    if may.is_some_and(|seat| {
                        let name = self.battlefield_find(dst).map_or("the creature", |c| c.definition.name);
                        let ask = format!("{amt} damage prevented: deal that much to {name}?");
                        self.person_says(seat, Some(by), ask, crate::decision::OptionalKind::Neutral) == Some(false)
                    }) =>
                {
                    continue;
                }
                Some(dst) => {
                    self.deal_damage_to_from(dst, amt, Some(by), events);
                    continue;
                }
                None => {}
            }
            let creature = source.filter(|&src| self.permanent_is_creature(src));
            if let Some(src) = creature {
                self.deal_damage_to_from(EntityRef::Permanent(src), amt, Some(by), events);
            } else if let Some(ctrl) = src_ctrl {
                self.deal_damage_to_from(EntityRef::Player(ctrl), amt, Some(by), events);
            }
        }
        REDIRECT_CHAIN.with(|c| c.borrow_mut().truncate(depth));
        remaining
    }

    /// The controller of a damage source: `damage_source_controller` (the
    /// battlefield and the resolving spell), then a spell on the stack, a
    /// creature that has since died (its snapshot), or the card's instance.
    fn reflect_source_controller(&self, src: crate::card::CardId) -> Option<usize> {
        self.damage_source_controller(src)
            .or_else(|| {
                self.stack.iter().find_map(|si| match si {
                    crate::game::StackItem::Spell { card, caster, .. } if card.id == src => {
                        Some(*caster)
                    }
                    _ => None,
                })
            })
            .or_else(|| self.died_card_snapshots.get(&src).map(|c| c.controller))
            // A spell mid-resolution is off the stack; its instance still
            // names the caster.
            .or_else(|| self.find_card_anywhere(src).map(|c| c.controller))
    }

    /// Ojer Axonil — `amount` noncombat damage from `source` (controlled by
    /// `seat`) to opponent `victim`, raised to the greatest power among
    /// `seat`'s `RaiseRedNoncombatDamageToOpponentsToPower` permanents when
    /// the source is red.
    fn raise_red_noncombat_to_power(&self, source: Option<crate::card::CardId>, seat: usize, victim: usize, amount: u32) -> u32 {
        if self.same_team(seat, victim) {
            return amount;
        }
        let power = self
            .battlefield
            .iter()
            .filter(|c| {
                c.controller == seat
                    && self.live_statics(c).iter().any(|sa| {
                        matches!(sa.effect, crate::effect::StaticEffect::RaiseRedNoncombatDamageToOpponentsToPower)
                    })
            })
            .filter_map(|c| self.computed_permanent(c.id).map(|cp| cp.power.max(0) as u32))
            .max();
        match (power, source) {
            (Some(p), Some(src)) if p > amount && self.source_has_color(src, crate::mana::Color::Red) && !self.ghostly_source(src) => p,
            _ => amount,
        }
    }

    /// Damage delivery with the source's identity threaded through, so CR
    /// 702.90b (Infect) turns player damage into poison. `source` is the
    /// damaging permanent (typically `ctx.source`); combat damage has its own
    /// infect-aware path in `combat.rs`.
    /// CR 614.9 — Martyrs of Korlis: the untapped martyr `victim` controls
    /// that takes damage `source` (an artifact) would deal to them. Read by
    /// the funnel and by the combat resolver's player arm.
    pub(crate) fn artifact_damage_martyr(&self, victim: usize, source: crate::card::CardId) -> Option<crate::card::CardId> {
        self.battlefield
            .iter()
            .find(|c| {
                c.controller == victim
                    && !c.tapped
                    && c.definition.static_abilities.iter().any(|sa| {
                        self.static_active_is(&sa.effect, c, |e| {
                            matches!(e, crate::effect::StaticEffect::RedirectArtifactDamageToSourceWhileUntapped)
                        })
                    })
            })
            .map(|c| c.id)
            .filter(|_| self.source_is_artifact(source))
    }

    /// CR 614.9 / 615.12 — can damage to creature `id` be neither prevented nor
    /// dealt to something else (`Effect::DamageToStands`)?
    pub(crate) fn damage_to_stands(&self, id: crate::card::CardId) -> bool {
        !self.turn.standing_damage.is_empty()
            && self.turn.standing_damage.contains(&id)
            && self.permanent_is_creature(id)
    }

    /// The combat resolver's half of [`Self::damage_to_stands`]: prevention is off
    /// while damage to `to` is worked out, on top of the batch's own `base`.
    pub(crate) fn scope_standing_damage(&mut self, to: Option<crate::card::CardId>, base: bool) {
        if self.turn.standing_damage.is_empty() {
            return;
        }
        let off = base || to.is_some_and(|id| self.damage_to_stands(id));
        if self.scratch.damage_unpreventable_in_effect != off {
            self.scratch.damage_unpreventable_in_effect = off;
        }
    }

    /// CR 614.5 / 614.9 — damage already doubled on its way elsewhere lands on `ent` at that size.
    fn deal_redirected(&mut self, ent: EntityRef, amount: u32, source: Option<crate::card::CardId>, events: &mut Vec<GameEvent>) {
        let was = std::mem::replace(&mut self.scratch.redirected_scaled, true);
        self.deal_damage_to_from(ent, amount, source, events);
        self.scratch.redirected_scaled = was;
    }

    pub fn deal_damage_to_from(
        &mut self,
        ent: EntityRef,
        amount: u32,
        source: Option<crate::card::CardId>,
        events: &mut Vec<GameEvent>,
    ) {
        if !self.masked.is_empty() && amount > 0 {
            self.unmask_for_damage(ent, source, events);
        }
        // CR 615.12 — a source whose damage can't be prevented (Malignus,
        // Excruciator; Questing Beast's creatures in combat) switches every
        // prevention site below off for this one event. Written only when
        // it applies (the scratch group is copy-on-write).
        let stands = matches!(ent, EntityRef::Permanent(id) if self.damage_to_stands(id));
        let scoped = !self.prevention_off()
            && (stands
                || (source.is_some()
                    && self.battlefield.has_prevent_static()
                    && self.damage_is_unpreventable_now_for(source, self.scratch.in_combat_redirect)));
        if scoped {
            self.scratch.damage_unpreventable_in_effect = true;
        }
        // CR 614.9 — nor can it be dealt to something else instead.
        let redirecting = self.in_damage_redirect;
        self.in_damage_redirect |= stands;
        self.deal_damage_to_from_inner(ent, amount, source, events);
        self.in_damage_redirect = redirecting;
        if scoped {
            self.scratch.damage_unpreventable_in_effect = false;
        }
    }

    fn deal_damage_to_from_inner(
        &mut self,
        ent: EntityRef,
        amount: u32,
        source: Option<crate::card::CardId>,
        events: &mut Vec<GameEvent>,
    ) {
        // CR 120.8 — a source dealing 0 damage deals no damage at all:
        // nothing triggers and replacements have no event to modify. So
        // bail out entirely: no `DamageDealt`, `LifeLost`, `PoisonAdded`
        // or `LoyaltyChanged` event.
        if amount == 0 {
            return;
        }
        // CR 800.4a / 800.4e — a seat that has left the game is dealt no damage (no event, no
        // lifelink), whatever stored it as a recipient.
        if let EntityRef::Player(p) = ent
            && self.players.get(p).is_some_and(|pl| !pl.is_alive())
        {
            return;
        }
        // CR 120.1 — nor is a permanent that is neither a creature, a planeswalker nor a battle.
        if let EntityRef::Permanent(id) = ent
            && !self.permanent_is_creature(id)
            && self.battlefield_find(id).is_some_and(|c| {
                !c.definition.is_battle() && !self.computed_has_card_type(c, crate::card::CardType::Planeswalker)
            })
        {
            return;
        }
        // CR 510.2 — combat damage a replacement rerouted here is still combat
        // damage: the noncombat-only arms below skip it, and the caller has
        // already scaled it once (CR 614.5).
        let combat = self.scratch.in_combat_redirect;
        // CR 615 — Kiora's +1 locks a permanent out of dealing *and* taking
        // damage until her controller's next turn (prevention: CR 615.12).
        if !self.damage_locked_until_turn_of.is_empty() && !self.prevention_off() {
            let locked = |id: crate::card::CardId| {
                self.damage_locked_until_turn_of.iter().any(|(c, _)| *c == id)
            };
            if source.is_some_and(locked)
                || matches!(ent, EntityRef::Permanent(id) if locked(id))
            {
                return;
            }
        }
        // Damage-source attribution: the source permanent's controller, the
        // resolving spell's caster (mirrors `scale_damage_to`), or — for an
        // ability functioning from the command zone (Eminence) — its owner.
        let from_controller = source.and_then(|s| {
            self.battlefield_find(s)
                .map(|c| c.controller)
                .or_else(|| match &self.scratch.resolving_source {
                    Some((id, caster, _, _)) if *id == s => Some(*caster),
                    _ => self.resolving_ability_controller(s),
                })
                .or_else(|| self.command_card(s).map(|c| c.owner))
        });
        // CR 614.9 — Mirrorwood Treefolk's one-shot: the next damage aimed at
        // a registered permanent goes somewhere else instead. Consumed here.
        if !self.in_damage_redirect
            && let EntityRef::Permanent(hit) = ent
            && let Some(idx) = self
                .turn
                .next_damage_redirect
                .iter()
                .position(|r| r.hit == hit && r.source.is_none_or(|s| source == Some(s)))
        {
            let r = self.turn.next_damage_redirect[idx];
            if !r.whole_turn {
                self.turn.next_damage_redirect[idx].spent = true;
                self.note_one_shot_spent(combat);
            }
            let to = r.to;
            self.in_damage_redirect = true;
            self.deal_damage_to_from(to, amount, source, events);
            self.in_damage_redirect = false;
            return;
        }
        // CR 614.9 — Blood of the Martyr; one redirect per event (CR 614.5).
        if !self.in_damage_redirect
            && let EntityRef::Permanent(cid) = ent
            && let Some(martyr) = self.martyr_takes_damage(cid, amount)
        {
            self.in_damage_redirect = true;
            self.deal_damage_to_from(EntityRef::Player(martyr), amount, source, events);
            self.in_damage_redirect = false;
            return;
        }
        // CR 614.9 — redirect the whole event to a Palisade-Giant-style
        // permanent. One redirect per event (CR 614.5; the flag also stops
        // two redirectors ping-ponging).
        if !self.in_damage_redirect
            && let Some(redirect) = self.damage_redirect_target(ent)
        {
            self.in_damage_redirect = true;
            self.deal_damage_to_from(EntityRef::Permanent(redirect), amount, source, events);
            self.in_damage_redirect = false;
            return;
        }
        // "Prevent all damage that would be dealt to this by [filter] sources"
        // (Argothian Treefolk / Pixies, Artifact Ward's host).
        if let (EntityRef::Permanent(tgt), Some(src)) = (ent, source)
            && !self.prevention_off()
            && let cp = self.computed_permanent(tgt)
            && cp
                .iter()
                .flat_map(|cp| cp.keywords().iter())
                .any(|k| match k {
                    crate::card::Keyword::PreventDamageFromMatching(f) => self
                        .evaluate_requirement_static(&self.as_damage_source(f, src), &crate::game::types::Target::Permanent(src), self.battlefield_find(tgt).map_or(0, |c| c.controller), Some(src)),
                    _ => false,
                })
        {
            return;
        }
        // CR 702.16e — protection from the source's color prevents the whole
        // damage event to a permanent (noncombat damage path); off under CR 615.12.
        if let (EntityRef::Permanent(tgt), Some(src)) = (ent, source)
            && !self.prevention_off()
            && self.damage_prevented_by_protection(src, tgt)
        {
            return;
        }
        // CR 615 — Heart of Light: the enchanted creature deals no damage
        // either (the receiving half rides
        // `permanent_prevents_all_damage_to_self`).
        if let Some(src) = source
            && (self.damage_sealed_by_aura(src, false)
                || (!self.prevention_off()
                    && (self.all_damage_prevented_by_this_turn.contains(&src)
                        || self.all_damage_from_source_matches_a_shield(src)
                        || self.source_deals_no_damage(src))))
        {
            return;
        }
        // CR 615 — Light of Sanction: "prevent all damage to creatures you
        // control by sources you control."
        if let (EntityRef::Permanent(tgt), Some(src)) = (ent, source)
            && self.damage_from_your_source_to_your_creature_prevented(src, tgt)
        {
            return;
        }
        // CR 615 — Indentured Oaf: this source prevents its own damage to
        // creatures of a chosen color.
        if let (EntityRef::Permanent(tgt), Some(src)) = (ent, source)
            && self.source_damage_to_color_prevented(src, tgt)
        {
            return;
        }
        // CR 615 — Well-Laid Plans: creatures never hurt creatures of a
        // shared colour.
        if let (EntityRef::Permanent(tgt), Some(src)) = (ent, source)
            && self.shared_color_creature_damage_prevented(src, tgt)
        {
            return;
        }
        // CR 614.9 — Martyrs of Korlis: while it's untapped, artifact damage
        // aimed at its controller lands on it instead.
        if !self.in_damage_redirect
            && let EntityRef::Player(victim) = ent
            && let Some(to) = source
                .and_then(|s| self.artifact_damage_martyr(victim, s).or_else(|| self.unblocked_damage_absorber(victim, s)))
        {
            self.in_damage_redirect = true;
            self.deal_damage_to_from(EntityRef::Permanent(to), amount, source, events);
            self.in_damage_redirect = false;
            return;
        }
        // CR 614.9 — Reverberation: everything the targeted spell would deal
        // this turn hits that spell's controller instead.
        if !self.in_damage_redirect
            && let Some(src) = source
            && let Some((_, to)) =
                self.turn.spell_damage_to_controller.iter().find(|(s, _)| *s == src).copied()
            && ent != EntityRef::Player(to)
        {
            self.in_damage_redirect = true;
            self.deal_damage_to_from(EntityRef::Player(to), amount, source, events);
            self.in_damage_redirect = false;
            return;
        }
        // CR 614.9 — Harsh Judgment: an I/S spell of the chosen colour burns
        // its own controller instead of the enchantment's controller.
        if !self.in_damage_redirect
            && let EntityRef::Player(p) = ent
            && let Some(to) = self.chosen_color_spell_damage_redirect(p, source)
        {
            self.in_damage_redirect = true;
            self.deal_damage_to_from(EntityRef::Player(to), amount, source, events);
            self.in_damage_redirect = false;
            return;
        }
        // CR 615 — Iroas-style "prevent all damage to attacking creatures
        // you control".
        if let EntityRef::Permanent(tgt) = ent
            && self.damage_to_attacker_prevented(tgt)
        {
            return;
        }
        // CR 615 — Glacial-Chasm-style "prevent all damage that would be dealt
        // to you" (combat and noncombat alike).
        if let EntityRef::Player(p) = ent
            && self.all_damage_to_player_prevented(p)
        {
            return;
        }
        // CR 615 / 616.1 — Hostility turns a spell's damage to an opponent
        // into tokens (prevention first: the damaged player orders it ahead
        // of any doubler).
        if let EntityRef::Player(p) = ent
            && self.spell_damage_becomes_tokens(source, p, amount, events)
        {
            return;
        }
        // CR 702.16j — a player with protection from a card type (Serra's
        // Emissary) takes no damage from a source of that type (prevention,
        // CR 702.16e: off under CR 615.12).
        if let (EntityRef::Player(p), Some(src)) = (ent, source)
            && !self.prevention_off()
        {
            let types = self.player_protection_card_types(p);
            if !types.is_empty() {
                let src_types = self
                    .computed_permanent(src)
                    .map(|c| c.card_types().to_vec())
                    .or_else(|| {
                        self.offboard_source(src)
                            .map(|c| c.definition.card_types.clone())
                    })
                    .or_else(|| self.resolving_spell_def(src).map(|d| d.card_types.clone()))
                    .unwrap_or_default();
                if types.iter().any(|t| src_types.contains(t)) {
                    return;
                }
            }
        }
        // CR 615 — self-static "prevent all damage to this permanent"
        // (Gideon Blackblade during your turn); the combat half is gated in
        // the combat resolver.
        if let EntityRef::Permanent(tgt) = ent
            && self.permanent_prevents_all_damage_to_self(tgt)
        {
            return;
        }
        // CR 615 — "… by creatures" (Istvan): a creature source's noncombat
        // damage; the combat half is `combat_damage_prevented_to_self`.
        if let (EntityRef::Permanent(tgt), Some(src)) = (ent, source)
            && !self.prevention_off()
            && self.battlefield_find(tgt).is_some_and(|c| {
                c.definition.static_abilities.iter().any(|sa| {
                    self.static_active_is(&sa.effect, c, |e| matches!(e, crate::effect::StaticEffect::PreventAllDamageToThisFromCreatures))
                })
            })
            && self.battlefield_find(src).is_some_and(|s| self.computed_is_creature(s))
        {
            return;
        }
        // CR 615 — Mark-of-Asylum-style "prevent all noncombat damage to
        // creatures you control" (this funnel only carries noncombat damage to
        // permanents; combat damage is marked elsewhere).
        if !combat
            && let EntityRef::Permanent(tgt) = ent
            && self.noncombat_damage_to_creature_prevented(tgt)
        {
            return;
        }
        // CR 615 — The Wanderer: "prevent all noncombat damage to you and other
        // permanents you control" (shields the player and any permanent, not
        // just creatures).
        if !combat && self.noncombat_damage_to_you_and_permanents_prevented(ent) {
            return;
        }
        // CR 615 — Purity: prevented, and that much life gained instead.
        if !combat
            && let EntityRef::Player(p) = ent
            && amount > 0
            && self.noncombat_damage_to_you_becomes_life(p)
        {
            self.adjust_life_emit(p, crate::game::life_amount(amount), events);
            return;
        }
        // CR 615 — Emmara-Tandris-style "prevent all damage to creature tokens
        // you control" (both damage paths; combat is gated in combat.rs).
        if let EntityRef::Permanent(tgt) = ent
            && (self.all_damage_to_creature_token_prevented(tgt)
                || self.all_damage_to_your_creature_prevented(tgt))
        {
            return;
        }
        // CR 614.2 / 614.5 — global damage doubling (Furnace of Rath) then
        // halving (Ghosts of the Innocent), applied before prevention so a
        // shield soaks the already-scaled total (CR 616 lets the affected
        // player order the replacements — double-then-halve is the common
        // pick and keeps the event single-pass here).
        let combat_or_moved = combat || self.scratch.redirected_scaled;
        let amount = if combat_or_moved { amount } else { self.scale_damage_asking(source, ent, amount) };
        // Desperate Gambit — "the next time that source would deal damage this
        // turn, it deals double that damage instead". One-shot per entry.
        // Combat damage took it in `attached_combat_damage_doubling`.
        let gambits = source
            .filter(|_| !combat_or_moved)
            .map_or(0, |s| self.turn.double_next_damage_from.iter().filter(|&&d| d == s).count());
        let amount = if gambits > 0 {
            self.turn.doubles_spent.extend(source);
            self.note_one_shot_spent(combat);
            amount.saturating_mul(1 << gambits.min(31))
        } else {
            amount
        };
        // CR 614.5 — Solphim, Mayhem Dominus: a noncombat-only doubler scoped
        // to "a source you control" hitting an opponent / their permanent.
        // Applied here (not in `scale_damage_to`) so combat damage is exempt.
        let amount = if combat_or_moved {
            amount
        } else {
            let n = self.noncombat_damage_doublers_for(source, ent);
            amount.saturating_mul(1 << n.min(16))
        };
        // Taii Wakeen's {X}, {T} — "it deals that much damage plus X instead",
        // scoped to the activating seat's sources and to this turn.
        let amount = if combat_or_moved || self.turn.noncombat_damage_bonus_this_turn.is_empty() {
            amount
        } else {
            // A spell's too, and an ability's whose source has left (CR 109.5).
            let ctrl = from_controller;
            let bonus: u32 = self
                .turn
                .noncombat_damage_bonus_this_turn
                .iter()
                .filter(|(seat, _)| Some(*seat) == ctrl)
                .map(|(_, n)| *n)
                .sum();
            amount.saturating_add(bonus)
        };
        // CR 614 — Phytohydra: "If damage would be dealt to this creature, put
        // that many +1/+1 counters on it instead", grown by the full scaled
        // amount; the prevention-worded kin (Panther Habit, Vigor) read
        // unpreventable damage per CR 615.12. Combat damage is replaced on the
        // combat path (`ironscale_replace`).
        let amount = if let EntityRef::Permanent(tgt) = ent
            && let Some((kind, how, placer)) = self.creature_replaces_damage_with_counters(tgt)
        {
            let unpreventable = how != crate::effect::DamageToCounters::Instead
                && self.damage_is_unpreventable_now_for(source, combat);
            let (grow, left) = crate::game::combat::damage_to_counters_split(how, unpreventable, amount);
            let grow = self.place_counters(tgt, kind, grow);
            if grow > 0 {
                // CR 109.5 / 614.1a — the replacement's controller puts the counters.
                events.push(GameEvent::CounterAdded { card_id: tgt, counter_type: kind, count: grow, placer: Some(placer) });
            }
            if left == 0 {
                return;
            }
            left
        } else {
            amount
        };
        // CR 614.9 — Treacherous Link: damage bound for the host lands on its
        // controller instead. Applied before shields so the host's own
        // protection can't soak damage it never receives.
        if let EntityRef::Permanent(tgt) = ent
            && amount > 0
            && let Some(owner) = self.creature_redirects_damage_to_controller(tgt)
        {
            self.deal_redirected(EntityRef::Player(owner), amount, source, events);
            return;
        }
        // CR 615 — Sekki, Seasons' Guide: prevent the damage, trading that
        // many +1/+1 counters for that many Spirit tokens.
        if let EntityRef::Permanent(tgt) = ent
            && self.trade_counters_for_damage(tgt, amount, source, combat, events)
        {
            return;
        }
        // CR 615 — Stormwild Capridor: "If noncombat damage would be dealt
        // to this creature, prevent that damage. Put a +1/+1 counter on it
        // for each 1 damage prevented this way." Applied after scaling so
        // the counter count matches the damage that WOULD have been dealt;
        // skipped when prevention is off (CR 615.12).
        if !combat
            && let EntityRef::Permanent(tgt) = ent
            && self
                .battlefield_find(tgt)
                .is_some_and(|c| self.live_statics(c).iter().any(|sa| {
                    matches!(
                        sa.effect,
                        crate::effect::StaticEffect::PreventNoncombatDamageToSelfAddCounters
                    )
                }))
            && !self.damage_is_unpreventable_now_for(source, combat)
        {
            let n = self.place_counters(tgt, crate::card::CounterType::PlusOnePlusOne, amount);
            if n > 0 {
                events.push(GameEvent::CounterAdded {
                    card_id: tgt,
                    counter_type: crate::card::CounterType::PlusOnePlusOne,
                    count: n, placer: self.resolution_causer,
                });
            }
            return;
        }
        // "…deals that much damage plus N instead" (Aether Revolt) — additive,
        // opponent-scoped, applied after the doublers. Only when damage is
        // actually being dealt (amount > 0), so a 0 stays 0.
        let amount = if amount > 0 && !combat_or_moved {
            amount.saturating_add(self.noncombat_damage_bonus_for(source, ent))
        } else {
            amount
        };
        let amount = match (ent, from_controller) {
            (EntityRef::Player(victim), Some(seat)) if amount > 0 && !combat => {
                self.raise_red_noncombat_to_power(source, seat, victim, amount)
            }
            _ => amount,
        };
        // CR 615.1 — prevention shields. Before applying the damage, let
        // any shield around the target soak it (unless a "damage can't be
        // prevented this turn" effect is active, CR 615.12). Returns the
        // unprevented remainder; 0 means the whole event is prevented.
        let amount = self.apply_prevention_shields(ent, amount, source, events);
        if amount == 0 {
            return;
        }
        // Case of the Burning Masks / Dragon Cultist — tally the damage each
        // source dealt while each seat controlled it. Combat damage is tallied
        // from its events by `log_combat_damage_sources`.
        if !combat
            && let (Some(src), Some(seat)) = (source, from_controller)
        {
            match self.turn.damage_sources_this_turn.iter_mut().find(|(s, c, _)| *s == seat && *c == src) {
                Some((_, _, n)) => *n = n.saturating_add(amount),
                None => self.turn.damage_sources_this_turn.push((seat, src, amount)),
            }
        }
        if !combat
            && let Some(src) = source
        {
            match self.turn.damage_by_source_this_turn.iter_mut().find(|(s, _)| *s == src) {
                Some((_, n)) => *n = n.saturating_add(amount),
                None => self.turn.damage_by_source_this_turn.push((src, amount)),
            }
        }
        // Reverse Polarity — tally artifact damage dealt to each player.
        if !combat
            && let (EntityRef::Player(victim), Some(src)) = (ent, source)
            && self.source_is_artifact(src)
        {
            match self.turn.artifact_damage_to_players_this_turn.iter_mut().find(|(s, _)| *s == victim) {
                Some(entry) => entry.1 += amount,
                None => self.turn.artifact_damage_to_players_this_turn.push((victim, amount)),
            }
        }
        // Temple of Power — noncombat damage by red sources, per controller.
        if !combat
            && let (Some(src), Some(seat)) = (source, from_controller)
            && self.source_has_color(src, crate::mana::Color::Red)
            && !self.ghostly_source(src)
        {
            match self.turn.red_noncombat_damage_this_turn.iter_mut().find(|(s, _)| *s == seat) {
                Some(entry) => entry.1 = entry.1.saturating_add(amount),
                None => self.turn.red_noncombat_damage_this_turn.push((seat, amount)),
            }
        }
        // Suffocation — the last red instant or sorcery spell to have hurt each player.
        if let (EntityRef::Player(victim), Some(src)) = (ent, source)
            && let Some(caster) = self.scratch.resolving_source.as_ref().and_then(|(rid, caster, _, types)| {
                use crate::card::CardType as T;
                (*rid == src && (types.contains(&T::Instant) || types.contains(&T::Sorcery))).then_some(*caster)
            })
            && self.source_has_color(src, crate::mana::Color::Red)
        {
            match self.turn.last_red_spell_damager.iter_mut().find(|(v, _)| *v == victim) {
                Some(entry) => entry.1 = caster,
                None => self.turn.last_red_spell_damager.push((victim, caster)),
            }
        }
        // Backdraft — tally the damage each sorcery spell deals as it resolves.
        let sorcery_caster = self.scratch.resolving_source.as_ref().and_then(|(rid, caster, _, types)| {
            (Some(*rid) == source && types.contains(&crate::card::CardType::Sorcery))
                .then_some((*rid, *caster))
        });
        if let Some((src, caster)) = sorcery_caster {
            match self.turn.sorcery_damage_this_turn.iter_mut().find(|(s, _, _)| *s == src) {
                Some(entry) => entry.2 = entry.2.saturating_add(amount),
                None => self.turn.sorcery_damage_this_turn.push((src, caster, amount)),
            }
        }
        // CR 702.90b — damage dealt to a player by a source with infect
        // doesn't cause life loss; it gives the player poison counters
        // equal to that damage. We check the source's effective
        // keywords via `computed_permanent` so layered grants (e.g.
        // Triumph of the Hordes-style anthems) are honored.
        let src_cp = source.and_then(|s| self.computed_permanent(s));
        // CR 702.80a — a resolving spell's own printed keywords count too
        // (Puncture Blast's wither): it has no computed permanent.
        // Mid-resolution the spell is in no zone: read the resolving snapshot.
        // CR 113.7a — so does an ability's source that left the battlefield.
        let spell_kws = match (&src_cp, &self.scratch.resolving_source, &self.scratch.resolving_spell_snapshot) {
            (None, Some((rid, ..)), Some(snap)) if Some(*rid) == source => Some(snap.definition.keywords.as_slice()),
            (None, ..) => source
                .and_then(|s| self.resolving_ability_card(s))
                .map(|c| c.definition.keywords.as_slice()),
            _ => None,
        };
        let src_kws: &[crate::card::Keyword] =
            src_cp.as_ref().map_or(spell_kws.unwrap_or(&[]), |cp| cp.keywords());
        let source_has_infect = src_kws.has_kw(&crate::card::Keyword::Infect);
        // CR 702.80a / 702.90e — wither/infect damage to a creature lands as
        // -1/-1 counters instead of marked damage; CR 702.2c — nonzero
        // deathtouch damage flags the creature for the destroy SBA.
        let source_has_wither = source_has_infect
            || src_kws.has_kw(&crate::card::Keyword::Wither)
            || self.all_damage_is_wither_now();
        let mut source_has_deathtouch = src_kws.has_kw(&crate::card::Keyword::Deathtouch);
        // Pestilent Spirit — "instant and sorcery spells you control have
        // deathtouch." The resolving I/S caster's seat is stamped in
        // `resolve_top_of_stack`; damage from that same spell is deathtouch.
        if !source_has_deathtouch
            && self.resolving_spell_deathtouch_seat.is_some()
            && match (source, &self.scratch.resolving_source) {
                (Some(s), Some((rid, _, _, _))) => *rid == s,
                _ => false,
            }
        {
            source_has_deathtouch = true;
        }
        // Kumano / Frostwielder: a creature this source damages is exiled
        // instead of dying for the rest of the turn (source-bound CR 614
        // replacement). Registered after the damage lands below.
        let source_exiles_damaged = source
            .map(|s| {
                self.damage_exiles_victim_eot.contains(&s)
                    || self.damage_exiles_what_it_kills(s)
            })
            .unwrap_or(false);
        // Runesword — a creature this source damages can't be regenerated
        // for the rest of the turn.
        let source_denies_regen = source.is_some_and(|s| self.damage_denies_regen_eot.contains(&s));
        match ent {
            EntityRef::Player(p) => {
                // CR 614.1 — the damage-to-a-player replacements (The
                // Mindskinner, Crumbling Sanctuary, Delaying Shield,
                // Nefarious Lich), before anything remembers damage that is
                // then never dealt (614.6); combat damage takes the same walk.
                if self.replace_damage_to_player(p, amount, from_controller, source, events) {
                    return;
                }
                let dealer = from_controller;
                // Bloodthirst (CR 702.54) window: any damage to a player
                // (combat or not, incl. infect→poison) marks them damaged
                // this turn.
                self.players[p].was_dealt_damage_this_turn = true;
                if combat {
                    self.scratch.in_combat_redirect = false;
                }
                self.answer_eye_for_an_eye(p, source, amount, events);
                if combat {
                    self.scratch.in_combat_redirect = true;
                }
                // The Fallen — the source remembers who it has bled, forever.
                //
                // ⚠ The definition gate comes FIRST: `battlefield_find_mut`
                // unshares the battlefield, so calling it before the `contains`
                // check deep-copied the zone on every damage event. PERF `(-154)`.
                if let Some(src) = source
                    && self
                        .battlefield_find(src)
                        .is_some_and(|c| c.definition.remembers_damage_victims())
                    && let Some(c) = self.battlefield_find_mut(src)
                    && !c.damaged_players_this_game.contains(&p)
                {
                    c.damaged_players_this_game.push(p);
                }
                {
                    let pl = &mut *self.players[p];
                    pl.damage_taken_this_turn = pl.damage_taken_this_turn.saturating_add(amount);
                    pl.record_damage_from(source, amount);
                }
                // Record the damaging creature so "destroy target creature
                // that dealt damage to you this turn" (Spear of Heliod) can
                // filter targets. Only track battlefield creatures.
                if let Some(src) = source {
                    let is_creature = self
                        .computed_permanent(src)
                        .map(|cp| cp.card_types().contains(&crate::card::CardType::Creature))
                        .unwrap_or(false);
                    if is_creature && !self.players[p].creatures_that_damaged_me_this_turn.contains(&src) {
                        self.players[p].creatures_that_damaged_me_this_turn.push(src);
                    }
                }
                // Phyrexian Unlife — at ≤ 0 life all damage lands as poison.
                let unlife_infect = self.players[p].life <= 0 && self.player_unlife_active(p);
                if source_has_infect || unlife_infect {
                    // The one poison funnel (Melira's cap and lock, counter
                    // doublers), as combat's infect uses.
                    self.add_poison(p, amount, dealer, events);
                    events.push(GameEvent::DamageDealt {
                        amount,
                        to_player: Some(p),
                        to_card: None,
                        combat,
                        from_controller,
                        from_card: source,
                    });
                } else {
                    // Angel's Grace / Worship — the damage is dealt in full
                    // (the event below carries `amount`), but the life
                    // reduction is clamped to the floor.
                    let life_delta = self.clamp_damage_to_life_floor(p, amount);
                    let applied = self.adjust_life_applied(p, -crate::game::life_amount(life_delta));
                    events.push(GameEvent::DamageDealt { amount, to_player: Some(p), to_card: None, combat, from_controller, from_card: source });
                    let lost = (-applied).max(0) as u32;
                    if lost > 0 {
                        events.push(GameEvent::LifeLost { player: p, amount: lost });
                    }
                }
                // No commander-damage tally here: CR 903.10a / 704.6c count
                // *combat* damage only, which `resolve_combat` records.
                // "Whenever this deals damage" (Kiyomaro) — the non-combat,
                // player-side half; combat fires the same kind from
                // `resolve_combat`.
                if let Some(src) = source
                    && combat
                {
                    self.fire_combat_damage_to_player_triggers(src, p, amount);
                } else if let Some(src) = source {
                    self.fire_noncombat_damage_to_player_triggers(src, p, amount);
                    self.fire_spell_damage_listeners(src, crate::game::types::Target::Player(p), amount);
                }
            }
            EntityRef::Permanent(cid) => {
                // CR 122.1c — Shield counters: if damage would be dealt
                // to this permanent, prevent that damage and remove a
                // shield counter from it.
                if self.consume_shield_counter(cid, source, combat, events) {
                    return;
                }
                // CR 120.3c — damage to a planeswalker removes that many loyalty
                // counters (rather than being marked as damage), as combat's
                // `AttackTarget::Planeswalker` path already does.
                let is_pw = self
                    .battlefield_find(cid)
                    .map(|c| self.computed_has_card_type(c, crate::card::CardType::Planeswalker))
                    .unwrap_or(false);
                // CR 310.6 — damage dealt to a battle removes that many
                // defense counters (the noncombat analogue of the combat path
                // in `combat.rs`; a battle isn't a creature, so without this it
                // would mark useless `c.damage`). The defeat trigger fires from
                // the SBA once the last counter is gone.
                let is_battle = self
                    .battlefield_find(cid)
                    .map(|c| c.definition.is_battle())
                    .unwrap_or(false);
                if is_pw {
                    let excess = self.note_planeswalker_excess(cid, amount);
                    self.push_excess_damage_event(cid, excess, combat, events);
                    if let Some(c) = self.battlefield_find_mut(cid) {
                        // The creature branch's per-victim record, so a
                        // planeswalker's `LastDamagerOf` (Vraska the Unseen)
                        // resolves off noncombat damage too.
                        c.dealt_damage_this_turn = true;
                        c.dealt_noncombat_damage_this_turn |= !combat;
                        c.damage_dealt_to_this_turn = c.damage_dealt_to_this_turn.saturating_add(amount);
                        if let Some(src) = source {
                            c.damaged_by_this_turn.push(src);
                            c.record_damage_from(src, amount);
                        }
                        events.push(GameEvent::DamageDealt {
                            amount,
                            to_player: None,
                            to_card: Some(cid),
                            combat,
                            from_controller,
                            from_card: source,
                        });
                        self.remove_loyalty_for_damage(cid, amount, events);
                        self.mark_creature_walker(cid, amount, source_has_wither, source_has_deathtouch, events);
                    }
                } else if is_battle {
                    if let Some(c) = self.battlefield_find_mut(cid) {
                        let current = c.counter_count(CounterType::Defense);
                        let new_defense = current.saturating_sub(amount);
                        c.counters.insert(CounterType::Defense, new_defense);
                        events.push(GameEvent::DamageDealt {
                            amount,
                            to_player: None,
                            to_card: Some(cid),
                            combat,
                            from_controller,
                            from_card: source,
                        });
                    }
                } else {
                    // CR 120.10 — excess damage: amount beyond what's lethal,
                    // accounting for damage already marked. Deathtouch makes any
                    // damage past 1 excess (CR 702.2c). Computed before the
                    // mutable borrow below applies the new damage.
                    let excess = self.note_excess_damage(cid, amount, source_has_deathtouch, source);
                    self.excess_damage_this_resolution =
                        self.excess_damage_this_resolution.saturating_add(excess);
                    if self.battlefield_find(cid).is_some_and(|c| self.computed_is_creature(c)) {
                        self.push_excess_damage_event(cid, excess, combat, events);
                    }
                    // Name of the damaging source, read before the mutable
                    // borrow (Blazing Effigy's per-name tally).
                    let source_name = source
                        .filter(|s| *s != cid)
                        .and_then(|s| self.find_card_anywhere(s).map(|c| c.definition.name));
                    // Same gate, same reason (PERF `(-154)`).
                    if let Some(src) = source
                        && src != cid
                        && self
                            .battlefield_find(cid)
                            .is_some_and(|c| self.computed_has_card_type(c, crate::card::CardType::Planeswalker))
                        && self
                            .battlefield_find(src)
                            .is_some_and(|c| c.definition.remembers_damage_victims())
                        && let Some(c) = self.battlefield_find_mut(src)
                        && !c.damaged_permanents_this_game.contains(&cid)
                    {
                        c.damaged_permanents_this_game.push(cid);
                    }
                    // Lichenthrope — the victim itself converts damage to
                    // -1/-1 counters, whatever the source is.
                    let victim_converts = self.computed_permanent(cid).is_some_and(|cp| {
                        cp.keywords().has_kw(&crate::card::Keyword::DamageBecomesMinusCounters)
                    });
                    let placer = self.resolution_causer;
                    // CR 614.1a — Soul-Scar Mage: counters, and no damage.
                    if !combat
                        && let Some(mage) = from_controller
                        && self.noncombat_damage_is_counters(mage, cid)
                    {
                        let n = self.scaled_counter_count_on(cid, CounterType::MinusOneMinusOne, amount);
                        if n > 0
                            && let Some(c) = self.battlefield_find_mut(cid)
                        {
                            c.add_counters(CounterType::MinusOneMinusOne, n);
                            events.push(GameEvent::CounterAdded {
                                card_id: cid,
                                counter_type: CounterType::MinusOneMinusOne,
                                count: n,
                                placer,
                            });
                        }
                        return;
                    }
                    // CR 614.16 / 122.1 — wither's counters are a placement:
                    // scaled (Vizier, doublers) and locked (Solemnity), read
                    // before the mutable borrow.
                    let wither_n = if source_has_wither || victim_converts {
                        self.scaled_counter_count_on(cid, CounterType::MinusOneMinusOne, amount)
                    } else {
                        0
                    };
                    // CR 120.3 / 702.2b — a creature *now* (a crewed Vehicle, an
                    // animated land), not by its printed type line.
                    let is_creature = self.battlefield_find(cid).is_some_and(|c| self.computed_is_creature(c));
                    if let Some(c) = self.battlefield_find_mut(cid) {
                    if is_creature {
                        c.dealt_damage_this_turn = true;
                        c.dealt_noncombat_damage_this_turn |= !combat;
                        c.damage_dealt_to_this_turn = c.damage_dealt_to_this_turn.saturating_add(amount);
                        if let Some(src) = source {
                            c.damaged_by_this_turn.push(src);
                            c.record_damage_from(src, amount);
                        }
                        // Blazing Effigy is the only card that reads this
                        // tally, and its `Vec` was cloned on every `CardData`
                        // unshare carrying entries nobody could read.
                        if let Some(name) = source_name
                            && c.definition.counts_damage_by_source_name()
                        {
                            c.record_damage_from_named(name, amount);
                        }
                    }
                    if (source_has_wither || victim_converts) && is_creature {
                        if wither_n > 0 {
                            c.add_counters(CounterType::MinusOneMinusOne, wither_n);
                            events.push(GameEvent::CounterAdded {
                                card_id: cid,
                                counter_type: CounterType::MinusOneMinusOne,
                                count: wither_n, placer,
                            });
                        }
                    } else {
                        c.damage = c.damage.saturating_add(amount);
                        if source_has_deathtouch && is_creature {
                            c.dealt_deathtouch_damage = true;
                        }
                    }
                    events.push(GameEvent::DamageDealt {
                        amount,
                        to_player: None,
                        to_card: Some(cid),
                        combat,
                        from_controller,
                        from_card: source,
                    });
                    if source_exiles_damaged && is_creature {
                        self.turn.dies_to_exile_eot.insert(cid);
                    }
                    if source_denies_regen
                        && is_creature
                        && let Some(v) = self.battlefield_find_mut(cid)
                    {
                        v.cant_regenerate_this_turn = true;
                    }
                    }
                    // "Whenever this deals damage to a creature" (Neko-Te,
                    // Kumano's Blessing) — the non-combat half; the combat
                    // step fires the same kind from `resolve_combat`.
                    if let Some(src) = source
                        && self
                            .battlefield_find(cid)
                            .is_some_and(|c| self.computed_is_creature(c))
                    {
                        if combat {
                            self.fire_redirected_combat_damage_to_creature_triggers(src, cid, amount);
                        } else {
                            self.fire_noncombat_damage_to_creature_triggers(src, cid, amount);
                        }
                    }
                    if let Some(src) = source {
                        self.fire_spell_damage_listeners(src, crate::game::types::Target::Permanent(cid), amount);
                    }
                }
                // CR 120.3 — "whenever ~ deals damage" hears a planeswalker or
                // battle hit too (Hooded Blightfang).
                if (is_pw || is_battle)
                    && let Some(src) = source
                {
                    if combat {
                        self.fire_redirected_combat_damage_to_noncreature_triggers(src, cid, is_pw, amount);
                    } else {
                        self.fire_noncombat_damage_to_noncreature_triggers(src, cid, amount);
                    }
                }
            }
            EntityRef::Card(_) => {}
        }
        // Record "damaged this way" for `Selector::DamagedThisResolution`
        // (Aurelia's Fury). Reached only after every prevention / shield /
        // replacement early-return, so it captures creatures and players that
        // truly took damage. Planeswalkers/battles are excluded (only combat-
        // relevant creatures + players are ever queried).
        match ent {
            EntityRef::Player(_) => self.scratch.damaged_this_resolution.push(ent),
            EntityRef::Permanent(cid)
                if self
                    .battlefield_find(cid)
                    .is_some_and(|c| self.computed_is_creature(c)) =>
            {
                self.scratch.damaged_this_resolution.push(ent)
            }
            _ => {}
        }
        // Running total for "equal to the damage dealt this way" riders
        // (Brightflame). Same gate as `damaged_this_resolution`: only damage
        // that actually landed counts.
        self.damage_dealt_this_resolution =
            self.damage_dealt_this_resolution.saturating_add(amount);
        // CR 702.15 — lifelink on the non-combat damage path: if the source is
        // a lifelink permanent (a ping ability) or an instant/sorcery spell
        // whose controller has "your spells have lifelink" (Radiant
        // Scrollwielder), that controller gains life equal to the damage dealt.
        // (Combat damage handles its own lifelink in `combat.rs`.)
        if let Some(seat) = self.noncombat_lifelink_seat(source) {
            self.adjust_life_emit(seat, crate::game::life_amount(amount), events);
        }
        // CR 603.4 — "whenever [this creature] deals damage this turn" delayed
        // triggers watching the noncombat source (Paladin of Prahv's Forecast).
        // The combat trigger sets above fire these watchers themselves.
        if !combat
            && let Some(src) = source
        {
            self.fire_source_dealt_damage_watchers(src, amount);
        }
        // "Whenever an instant or sorcery spell you control deals damage"
        // (Blaze Commando). Fires once per resolution across a multi-hit spell.
        self.fire_your_spell_dealt_damage(source, amount);
        // The damage-to-a-player sibling (Satyr Firedancer) — once per damaged
        // player, with that player bound as the trigger subject.
        if let EntityRef::Player(victim) = ent {
            self.fire_your_spell_damaged_player(source, victim, amount);
        }
    }

    /// Fire `EventKind::YourInstantOrSorceryDealtDamageToPlayer` for the caster
    /// of the instant/sorcery currently resolving — once per damaged player,
    /// with that player bound as the trigger subject so
    /// `SelectionRequirement::ControlledByTriggerPlayer` narrows "target
    /// creature that player controls" (Satyr Firedancer).
    fn fire_your_spell_damaged_player(
        &mut self,
        source: Option<crate::card::CardId>,
        victim: usize,
        amount: u32,
    ) {
        use crate::effect::{EventKind, EventScope};
        if amount == 0 {
            return;
        }
        let Some(seat) = self.resolving_spell_caster else { return };
        // "Deals damage to an opponent" (Satyr Firedancer, the kind's only
        // user) — Earthquake hitting its caster is not a trigger.
        if victim == seat {
            return;
        }
        if let (Some(src), Some((res_id, _, _, _))) = (source, &self.scratch.resolving_source)
            && src != *res_id
        {
            return;
        }
        let queue: Vec<crate::game::types::PendingTriggerPush> = self
            .battlefield
            .iter()
            .filter(|c| c.controller == seat)
            .flat_map(|c| {
                self.live_triggers(c)
                    .iter()
                    .filter(|ta| {
                        ta.event.kind == EventKind::YourInstantOrSorceryDealtDamageToPlayer
                            && ta.event.scope == EventScope::YourControl
                    })
                    .map(move |ta| crate::game::types::PendingTriggerPush {
                        from_mana_ability: false,
                        x_value: 0,
                        converged_value: 0,
                        mana_spent: 0,
                    actor: None,
                        source: c.id,
                        controller: c.controller,
                        effect: ta.effect.clone(),
                        subject: Some(EntityRef::Player(victim)),
                        event_amount: amount,
                        mode: None,
                        intervening_if: None,
                    })
            })
            .collect();
        if !queue.is_empty() {
            let queue = self.repeat_fires(queue, |q| (q.controller, q.source));
            self.drain_trigger_queue(queue);
        }
    }

    /// Fire `EventKind::YourInstantOrSorceryDealtDamage` for the caster of the
    /// instant/sorcery currently resolving, once per resolution (Blaze Commando).
    /// `source` is the damage source (the spell); we only fire when it is the
    /// resolving spell so combat/ability damage during the same window is
    /// ignored.
    fn fire_your_spell_dealt_damage(&mut self, source: Option<crate::card::CardId>, amount: u32) {
        use crate::effect::{EventKind, EventScope};
        if self.spell_damage_trigger_fired || amount == 0 {
            return;
        }
        let Some(seat) = self.resolving_spell_caster else { return };
        // The damage must be dealt by the resolving spell itself.
        if let (Some(src), Some((res_id, _, _, _))) = (source, &self.scratch.resolving_source)
            && src != *res_id
        {
            return;
        }
        let listeners: Vec<(crate::card::CardId, crate::effect::Effect, usize)> = self
            .battlefield
            .iter()
            .filter(|c| c.controller == seat)
            .flat_map(|c| {
                self.live_triggers(c)
                    .iter()
                    .filter(|ta| {
                        ta.event.kind == EventKind::YourInstantOrSorceryDealtDamage
                            && ta.event.scope == EventScope::YourControl
                    })
                    .map(move |ta| (c.id, ta.effect.clone(), c.controller))
            })
            .collect();
        if listeners.is_empty() {
            return;
        }
        self.spell_damage_trigger_fired = true;
        for (listener, effect, controller) in self.repeat_fires(listeners, |l| (l.2, l.0)) {
            // CR 603.3d — a prompting controller names the targets.
            if self.trigger_asks_targets(controller, &effect) {
                self.queue_trigger_asking(crate::game::types::PendingTriggerPush {
                    source: listener,
                    controller,
                    effect,
                    subject: None,
                    event_amount: amount,
                    mode: None,
                    intervening_if: None,
                    actor: None,
                    from_mana_ability: false,
                    x_value: 0,
                    converged_value: 0,
                    mana_spent: 0,
                });
                continue;
            }
            let auto_target = self.auto_target_for_trigger_xc(&effect, controller, &[listener], 0, 0, listener);
            self.push_trigger_announced(
                TriggerPush::new(listener, controller, effect)
                    .target(auto_target)
                    .event_amount(amount)
                    .build(),
            );
        }
    }

    /// Seat that gains life from lifelink on a *non-combat* damage event from
    /// `source`, if any (CR 702.15). Returns the source's controller when the
    /// source is a lifelink permanent, or the caster of an instant/sorcery
    /// spell whose controller grants spells lifelink.
    fn noncombat_lifelink_seat(&self, source: Option<crate::card::CardId>) -> Option<usize> {
        use crate::card::Keyword;
        // A lifelink permanent (e.g. a ping ability from a lifelink creature).
        if let Some(src) = source
            && let Some(cp) = self.computed_permanent(src)
            && cp.keywords().has_kw(&Keyword::Lifelink)
        {
            return Some(cp.controller);
        }
        // CR 113.7a / 702.15b — an ability whose lifelink source left the
        // battlefield (a sacrificed or dead creature's damage).
        if let Some(src) = source
            && let Some(ctrl) = self.resolving_ability_controller(src)
            && self.resolving_ability_card(src).is_some_and(|c| c.definition.keywords.has_kw(&Keyword::Lifelink))
        {
            return Some(ctrl);
        }
        // The currently-resolving instant/sorcery whose controller grants
        // spells lifelink (stamped in `resolve_top_of_stack`), when it is what
        // deals the damage: a Rabid Bite's is its creature's (CR 702.15b).
        let by_the_spell = source.is_some() && self.scratch.resolving_source.as_ref().map(|r| r.0) == source;
        self.resolving_spell_lifelink_seat.filter(|_| by_the_spell)
    }

    /// True if a "that spell gains [keyword]" grant is riding the stack item
    /// for `spell` (Judith, Carnage Connoisseur).
    pub(crate) fn spell_granted_keyword(
        &self,
        spell: CardId,
        kw: &crate::card::Keyword,
    ) -> bool {
        self.spell_keyword_grants.iter().any(|(id, k)| *id == spell && k == kw)
    }

    /// True if `seat` controls a permanent granting
    /// `StaticEffect::YourInstantSorcerySpellsHaveLifelink` (Radiant Scrollwielder).
    /// `StaticEffect::YourMatchingInstantSorcerySpellsHaveLifelink` whose
    /// filter `spell` matches (Firesong and Sunspeaker's red ones).
    pub(crate) fn controller_grants_spell_lifelink(&self, seat: usize, spell: &crate::card::CardInstance) -> bool {
        use crate::effect::StaticEffect;
        self.battlefield.iter().any(|c| {
            c.controller == seat
                && self.live_statics(c).iter().any(|sa| match &sa.effect {
                    StaticEffect::YourInstantSorcerySpellsHaveLifelink => true,
                    StaticEffect::YourMatchingInstantSorcerySpellsHaveLifelink { filter } => {
                        self.evaluate_requirement_on_card(filter, spell, seat)
                    }
                    _ => false,
                })
        })
    }

    /// True if `seat` controls a permanent granting
    /// `StaticEffect::YourISSpellsHaveDeathtouch` (Pestilent Spirit).
    pub(crate) fn controller_grants_spell_deathtouch(&self, seat: usize) -> bool {
        use crate::effect::StaticEffect;
        self.battlefield.iter().any(|c| {
            c.controller == seat
                && self.live_statics(c).iter().any(|sa| {
                    matches!(sa.effect, StaticEffect::YourISSpellsHaveDeathtouch)
                })
        })
    }

    /// The seats whose Blood of the Martyr covers damage to creature `cid`, its
    /// controller first. A headless martyr answers only for its own creatures.
    /// CR 800.4a — never a seat that has left.
    pub(crate) fn martyrs_over(&self, cid: CardId) -> Vec<usize> {
        if !self.players.iter().any(|p| p.creature_damage_to_you_this_turn) {
            return Vec::new();
        }
        let Some(owner) = self.battlefield_find(cid).filter(|c| self.computed_is_creature(c)).map(|c| c.controller) else {
            return Vec::new();
        };
        let mut seats: Vec<usize> = (0..self.players.len())
            .filter(|&s| {
                let p = &self.players[s];
                p.is_alive() && p.creature_damage_to_you_this_turn && (s == owner || self.poses_to_person(s))
            })
            .collect();
        seats.sort_by_key(|&s| s != owner);
        seats
    }

    /// CR 614.9 — "if damage would be dealt to any creature, you may have that
    /// damage dealt to you instead": the seat that takes it. A person is asked;
    /// a headless martyr takes what it survives.
    fn martyr_takes_damage(&mut self, cid: CardId, amount: u32) -> Option<usize> {
        for seat in self.martyrs_over(cid) {
            let name = self.battlefield_find(cid).map_or(String::new(), |c| c.definition.name.to_string());
            let prompt = format!("Have the {amount} damage to {name} dealt to you instead?");
            let headless = i64::from(self.players[seat].life) > i64::from(amount);
            let says = self.person_says(seat, None, prompt, crate::decision::OptionalKind::Neutral);
            if says.unwrap_or(headless) {
                return Some(seat);
            }
        }
        None
    }

    /// CR 701.40 — manifest the card `cid` (in player `p`'s library): flip it
    /// face down in place so it enters as a vanilla 2/2 (no real-card ETB
    /// triggers), then put it onto the battlefield under `p`'s control.
    pub fn manifest_card(
        &mut self,
        cid: CardId,
        p: usize,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
    ) {
        let dest = ZoneDest::Battlefield {
            controller: crate::effect::PlayerRef::Seat(p),
            tapped: false,
        };
        self.face_down_onto_battlefield(cid, crate::card::CardInstance::turn_face_down, &dest, ctx, events);
    }

    /// CR 701.40a / 708 — turn `cid` face down with `turn`, then move it to
    /// `dest`. A card that didn't reach the battlefield (a replacement,
    /// Grafdigger's Cage, the board bound) is face up again where it stayed —
    /// unless it was face down before (a foretold card). Ghastly Conscription,
    /// Missy's Cyberman.
    pub(crate) fn face_down_onto_battlefield(
        &mut self,
        cid: CardId,
        turn: fn(&mut crate::card::CardInstance),
        dest: &ZoneDest,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
    ) {
        let was_down = self.find_card_anywhere(cid).is_none_or(|c| c.face_down);
        if let Some(c) = self.find_card_anywhere_mut(cid) {
            turn(c);
        }
        self.move_card_to(cid, dest, ctx, events);
        if !was_down
            && self.battlefield_find(cid).is_none()
            && let Some(c) = self.find_card_anywhere_mut(cid)
            && c.face_down
        {
            c.reveal();
        }
    }

    /// [`Self::manifest_card`] out of `owner`'s graveyard, under the resolving
    /// controller: the card turns face down and enters as a 2/2.
    pub(crate) fn manifest_from_graveyard(
        &mut self,
        cid: CardId,
        _owner: usize,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
    ) {
        let dest = ZoneDest::Battlefield { controller: crate::effect::PlayerRef::Seat(ctx.controller), tapped: false };
        self.face_down_onto_battlefield(cid, crate::card::CardInstance::turn_face_down, &dest, ctx, events);
    }

    /// Eye for an Eye — the chosen source has dealt `amount` to `p`: the Eye,
    /// not that source, deals as much to its controller (ruling), `p` included.
    pub(crate) fn answer_eye_for_an_eye(&mut self, p: usize, source: Option<CardId>, amount: u32, events: &mut Vec<GameEvent>) {
        if amount == 0 || self.in_damage_redirect || self.players[p].mirrored_sources.is_empty() {
            return;
        }
        let Some(source) = source else { return };
        let Some(dealer) = self.damage_source_controller(source) else { return };
        let eyes: Vec<Option<CardId>> =
            self.players[p].mirrored_sources.iter().filter(|(s, _)| *s == source).map(|(_, eye)| *eye).collect();
        if eyes.is_empty() {
            return;
        }
        self.players[p].mirrored_sources.retain(|(s, _)| *s != source);
        self.in_damage_redirect = true;
        for eye in eyes {
            self.deal_damage_to_from(EntityRef::Player(dealer), amount, eye, events);
        }
        self.in_damage_redirect = false;
    }

    /// The name "cards with the same name as that card" asks for, and whose
    /// zones are searched: a permanent's (or a just-exiled target's, CR
    /// 608.2h) controller — Crumble to Dust, The End — else the card's owner
    /// (Surgical Extraction). A permanent is exiled on the way.
    pub(crate) fn exile_name_anchor(&mut self, anchor_id: CardId, events: &mut Vec<GameEvent>) -> Option<(usize, &'static str)> {
        let (name, owner) = self.find_card_anywhere(anchor_id).map(|c| (c.definition.name, c.owner))?;
        let owner = self
            .battlefield_find(anchor_id)
            .or_else(|| self.target_lki(anchor_id))
            .map_or(owner, |c| c.controller);
        if self.battlefield_find(anchor_id).is_some() {
            self.remove_from_battlefield_to_exile(anchor_id);
            self.push_exiled_off_field(anchor_id, events);
        }
        Some((owner, name))
    }

    /// CR 614.12a — "enters with a counter for each … card in your graveyard" is
    /// counted before the card leaves: one returned from there counts itself
    /// (Diregraf Colossus; Ulamog, the Defiler from exile). [`Self::count_entering_together`] counts for several at once.
    fn count_entering_counters_in_place(&mut self, cid: CardId, dest: &ZoneDest, ctx: &EffectContext) {
        let ZoneDest::Battlefield { controller, .. } = dest else { return };
        let card = self.exile.iter().chain(self.players.iter().flat_map(|p| p.graveyard.iter())).find(|c| c.id == cid);
        let Some(card) = card else { return };
        let Some((_, value)) = card.definition.enters_with_counters.clone() else { return };
        if self.scratch.entering_counters_counted.iter().any(|(id, _)| *id == cid) {
            return;
        }
        // Only a count of cards where it is: the battlefield is read as it enters.
        let counts_there = |v: &crate::effect::Value| {
            let text = format!("{v:?}");
            text.contains("Graveyard") || text.contains("Exile")
        };
        if matches!(value, crate::effect::Value::Const(_)) || !counts_there(&value) {
            return;
        }
        let owner = card.owner;
        let seat = self.resolve_player(controller, ctx).unwrap_or(owner);
        let n = self.evaluate_value(&value, &EffectContext::for_ability(cid, seat, None));
        self.scratch.entering_counters_counted.push((cid, n));
    }

    /// Cards put onto the battlefield at once each count the others where they were (two Grave-Trolls, a Troll and a Bear).
    /// The caller clears the counts once they have moved.
    pub(crate) fn count_entering_together(&mut self, cards: &[CardId], dest: &ZoneDest, ctx: &EffectContext) {
        if cards.len() > 1 {
            for &cid in cards {
                self.count_entering_counters_in_place(cid, dest, ctx);
            }
        }
    }

    /// CR 120.1 — damage is dealt to creatures, planeswalkers and battles.
    fn can_be_dealt_damage(&self, c: &crate::card::CardInstance) -> bool {
        use crate::card::CardType as T;
        self.computed_is_creature(c)
            || self.computed_has_card_type(c, T::Planeswalker)
            || self.computed_has_card_type(c, T::Battle)
    }

    pub fn move_card_to(
        &mut self,
        cid: CardId,
        dest: &ZoneDest,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
    ) {
        // CR 607 — the linked-exile stamp, applied after the hop lands.
        if matches!(dest, ZoneDest::ExileWithSourceStamp) {
            self.move_card_to(cid, &ZoneDest::Exile, ctx, events);
            self.stamp_exiled(cid, |c| c.exiled_with = ctx.source);
            return;
        }
        if let ZoneDest::Battlefield { controller, tapped } = dest {
            let pile = self.exiled_pile(cid);
            if !pile.is_empty() {
                // The merged permanent's own owner is no longer a card's to ask.
                let controller = match controller {
                    PlayerRef::OwnerOf(_) => PlayerRef::OwnerOfMoved,
                    p => p.clone(),
                };
                let dest = ZoneDest::Battlefield { controller, tapped: *tapped };
                for part in pile {
                    self.move_card_to(part, &dest, ctx, events);
                }
                return;
            }
        }
        // The Master, Multiplied — your own trigger can't exile your creature
        // token.
        if matches!(dest, ZoneDest::Exile) && self.trigger_shields_token(cid) {
            return;
        }
        // CR 111.8 — a token that has left the battlefield can't move again
        // (Eldrazi Displacer), though it is still in its new zone until the
        // next state-based actions.
        if self.exile.iter().chain(self.players.iter().flat_map(|p| p.graveyard.iter().chain(p.hand.iter())))
            .any(|c| c.id == cid && c.is_token)
        {
            return;
        }
        // CR 400.7 — the trigger's subject left the graveyard it triggered
        // from before the trigger resolved: a new object "it" no longer names
        // (a discarded card back in hand before Tinybones' stash resolved).
        if ctx.trigger_source_gone == Some(cid)
            || ctx.source_gone && ctx.source == Some(cid)
        {
            return;
        }
        // A permanent already on the battlefield can't be put onto it: the
        // card a "return it" names has become a new object there (CR 400.7).
        // Moving it anyway was a blink — it left and re-entered, so two
        // Missys' triggers for one death killed the returned card and both
        // fired again, forever.
        if matches!(dest, ZoneDest::Battlefield { .. }) && self.battlefield.find_by_id(cid).is_some() {
            return;
        }
        if matches!(dest, ZoneDest::Battlefield { .. }) && ctx.source != Some(cid) {
            self.drop_old_links(cid);
        }
        // CR 400.4a — a nonpermanent card that would enter the battlefield
        // remains in its previous zone (CR 712.14a: a modal card as its front). Face-down cards are exempt: they enter
        // as 2/2 creatures (CR 708.2a), whatever the real card's types are.
        if matches!(dest, ZoneDest::Battlefield { .. })
            && self.find_card_anywhere(cid).is_some_and(|c| {
                !c.face_down && !c.definition.is_permanent()
            })
        {
            return;
        }
        // "[This] can't leave the battlefield" (Xenagos Ascended).
        if !matches!(dest, ZoneDest::Battlefield { .. }) && self.cant_leave(cid) {
            return;
        }
        // Worms of the Earth — "lands can't enter the battlefield". The card
        // stays where it is.
        if matches!(dest, ZoneDest::Battlefield { .. })
            && self.find_card_anywhere(cid).is_some_and(|c| c.definition.is_land())
            && self.lands_cant_enter_the_battlefield()
        {
            return;
        }
        // Don't Blink — a creature card entering from exile is shuffled into
        // its owner's library instead.
        if matches!(dest, ZoneDest::Battlefield { .. })
            && self.creatures_from_exile_shuffle_this_turn
            && let Some(owner) = self
                .exile
                .iter()
                .find(|c| c.id == cid && !c.face_down && self.computed_is_creature(c))
                .map(|c| c.owner)
        {
            let to_library = ZoneDest::Library {
                who: crate::effect::PlayerRef::Seat(owner),
                pos: crate::effect::LibraryPosition::Shuffled,
            };
            self.move_card_to(cid, &to_library, ctx, events);
            return;
        }
        // Grafdigger's Cage / Soulless Jailer — locked cards in graveyards
        // and libraries can't enter the battlefield.
        if matches!(dest, ZoneDest::Battlefield { .. }) {
            use crate::card::Zone;
            let blocked = self.players.iter().any(|pl| {
                pl.graveyard
                    .iter()
                    .map(|c| (c, Zone::Graveyard))
                    .chain(pl.library.iter().map(|c| (c, Zone::Library)))
                    .any(|(c, zone)| {
                        // CR 701.40f — a card about to be manifested is still
                        // the card it was in this zone; but no card at all is
                        // manifested past the Cage (ruling 2019-07-12).
                        c.id == cid
                            && (c.face_down && self.graveyard_library_locked()
                                || self.battlefield_entry_from_zone_blocked(c.face_up_def.as_ref().unwrap_or(&c.definition), zone))
                    })
            });
            if blocked || self.turn.nothing_enters_from_exile && self.exile.iter().any(|c| c.id == cid) {
                return;
            }
        }
        // Resolve any selector-based player refs in the destination *now*,
        // while the card is still findable in its source zone — otherwise
        // `PlayerRef::OwnerOf(Target(0))` can't see the card after we remove
        // it. The resolved dest uses concrete `PlayerRef::You`-anchored refs.
        let resolved_dest = self.resolve_zonedest_player(dest, ctx);
        if matches!(resolved_dest, ZoneDest::Battlefield { .. }) {
            self.count_entering_counters_in_place(cid, &resolved_dest, ctx);
        }
        // CR 800.4b — an object that would be put onto the battlefield under
        // the control of a player who has left the game remains in its zone
        // (a delayed "return it under the chosen opponent's control" whose
        // opponent left first — pod sweep 3124786).
        if let ZoneDest::Battlefield { controller, .. } = &resolved_dest
            && !matches!(controller, PlayerRef::OwnerOfMoved)
            && let Some(p) = self.resolve_player(controller, ctx)
            && !self.players.get(p).is_some_and(|q| q.is_alive())
        {
            return;
        }

        // CR 700.4 — a permanent put into a graveyard from the battlefield
        // DIES, whatever put it there ("put this into its owner's
        // graveyard", the Illusions' "sacrifice it" templates): the death
        // funnel takes it — dies/LTB triggers with LKI, the graveyard
        // replacements (Rest in Peace, Kalitas), persist/undying, the tally.
        if matches!(resolved_dest, ZoneDest::Graveyard)
            && let Some(c) = self.battlefield.find_by_id(cid)
        {
            // As `destroy_permanent`: the LKI snapshot (CR 603.10) and the
            // death event are the caller's half of the funnel.
            self.died_card_snapshots.insert(cid, self.lki_clone(c));
            if self.permanent_is_creature(cid) {
                events.push(GameEvent::CreatureDied { card_id: cid });
            }
            let evs = self.remove_to_graveyard_with_triggers(cid);
            events.extend(evs);
            return;
        }
        // Try battlefield first.
        if let Some(pos) = self.battlefield.iter().position(|c| c.id == cid) {
            // CR 603.10a — a "returned to your hand" listener sees its own
            // return; the departed-listener pass reads this snapshot.
            if matches!(resolved_dest, ZoneDest::Hand(_)) {
                let c = &self.battlefield[pos];
                if c.definition
                    .triggered_abilities
                    .iter()
                    .any(|t| t.event.kind == crate::effect::EventKind::PermanentReturnedToHand)
                {
                    self.died_card_snapshots.insert(cid, self.lki_clone(c));
                }
            }
            // CR 608.2h — leaving creature-ness is last-known (an animated land counts).
            let was_creature = self.computed_is_creature(&self.battlefield[pos]);
            let was_artifact = self.computed_has_card_type(&self.battlefield[pos], crate::card::CardType::Artifact);
            if !matches!(resolved_dest, ZoneDest::Battlefield { .. }) {
                let controller = self.battlefield[pos].controller;
                self.note_permanent_left_battlefield(controller, was_creature);
            }
            self.note_target_lki(cid);
            let was = (!matches!(resolved_dest, ZoneDest::Graveyard | ZoneDest::Battlefield { .. }))
                .then(|| self.lki_clone(&self.battlefield[pos]));
            let mut card = self.battlefield.remove(pos);
            self.remove_effects_from_source(cid);
            // CR 708.10 — a face-down permanent is turned face up as it leaves
            // the battlefield (no-op unless it carries a stashed real def).
            card.turn_face_up();
            // CR 709.5c — Room unlocked designations are battlefield-only.
            card.reset_room_doors();
            // MKM — a Case's solved designation is battlefield-only.
            card.reset_case();
            // CR 400.7 — the card is a new object in its next zone, so every
            // "until end of turn" effect on it ends here rather than at the
            // next cleanup: a bounced creature recast this turn is not still
            // pumped, hasted or unable to block. The per-turn history stays
            // (it is LKI for the death triggers); guarded, so a clean card
            // pays no CoW unshare.
            card.clear_effects_on_zone_change();
            // CR 400.7 / 607 — a permanent cast out of an exile pile carried
            // its links in (Share the Spoils' "play cards exiled with it"
            // reads them as it lands); leaving, it sheds them.
            if card.exiled_with.is_some() || card.exiled_by.is_some() {
                card.exiled_with = None;
                card.exiled_by = None;
            }
            // CR 717.2 — a Class's level is battlefield-only.
            card.reset_class_level();
            // CR 707 — a temporary copy reverts as it leaves.
            self.revert_copy_on_leave(&mut card);
            card.damage = 0;
            card.tapped = false;
            if let Some(host) = card.attached_to.take() {
                self.note_unattached(card.id, &card.definition, card.controller, host);
            }
            // CR 400.7 — and the rest of the old object's battlefield state,
            // as the death and bounce routes shed it: an "enchant player"
            // Curse exiled by Urza's Ruinous Blast stayed attached to its
            // player in exile (pod seed 819001).
            card.leave_battlefield_state();
            // CR 506.4 — A permanent leaving the battlefield is removed
            // from combat. The helper prunes `self.attacking` and
            // `self.block_map` so the post-move combat state stays
            // consistent for downstream selectors and trigger dispatchers.
            self.remove_from_combat(cid);
            // CR 603.6 — note a creature leaving for a non-graveyard zone
            // (bounce / exile / library) *without dying* before it's consumed.
            let leaver = (was_creature && !matches!(resolved_dest, ZoneDest::Graveyard))
                .then_some((card.id, card.controller));
            if let Some(was) = was {
                self.note_left_without_dying(was, events);
            }
            // EOE Void — any nonland permanent leaving the battlefield (bounce,
            // sacrifice, exile, …) latches the turn-wide flag.
            if !card.definition.is_land() {
                self.nonland_permanent_left_bf_this_turn = true;
            }
            // Second Sunrise's restore set — battlefield → graveyard moves.
            if matches!(resolved_dest, ZoneDest::Graveyard) {
                self.deaths.graveyard_from_battlefield_this_turn.insert(cid);
                if was_artifact {
                    self.turn.artifacts_to_graveyard_this_turn = self.turn.artifacts_to_graveyard_this_turn.saturating_add(1);
                }
                if card.definition.is_land() {
                    self.turn.land_died_seats |= 1u64.checked_shl(card.controller as u32).unwrap_or(0);
                }
            }
            // CR 400.7 — "put into exile from the battlefield" (Ketramose).
            if matches!(resolved_dest, ZoneDest::Exile | ZoneDest::ExilePlotted) {
                if let Some(seat) = self.resolution_causer {
                    self.note_exiled_from_hand_or_by(seat);
                }
                events.push(GameEvent::CardExiledFrom {
                    card_id: cid,
                    player: card.controller,
                    from: crate::effect::exile_from::BATTLEFIELD,
                });
                // Vren, the Relentless counts creatures exiled from under each
                // player's control this turn.
                if was_creature {
                    let seat = card.controller;
                    self.players[seat].creatures_exiled_from_control_this_turn =
                        self.players[seat].creatures_exiled_from_control_this_turn.saturating_add(1);
                }
            }
            self.place_card_in_dest(card, ctx.controller, &resolved_dest, events);
            self.on_left_battlefield(cid, events);
            // "Whenever a permanent is returned to your hand" (Azorius
            // Aethermage) — reported after the move so the hand it landed in
            // is the one the scope reads.
            if matches!(resolved_dest, ZoneDest::Hand(_))
                && let Some(p) = self.players.iter().position(|pl| pl.hand.iter().any(|c| c.id == cid))
            {
                self.players[p].permanent_to_hand_this_turn = true;
                events.push(GameEvent::PermanentReturnedToHand { card_id: cid, player: p });
            }
            if let Some((card_id, controller)) = leaver {
                events.push(GameEvent::CreatureLeftWithoutDying { card_id, controller });
            }
            return;
        }
        // Then graveyards. Emit `CardLeftGraveyard` so Strixhaven
        // "cards leave your graveyard" payoffs (Garrison Excavator,
        // Living History, Spirit Mascot, Hardened Academic) trigger.
        for p in 0..self.players.len() {
            if let Some(pos) = self.players[p].graveyard.iter().position(|c| c.id == cid) {
                let card = self.players[p].graveyard.remove(pos);
                self.players[p].note_card_left_graveyard(&card);
                events.push(GameEvent::CardLeftGraveyard { player: p, card_id: cid });
                // CR 400.7 — "put into exile from a graveyard" (Ketramose).
                if matches!(resolved_dest, ZoneDest::Exile | ZoneDest::ExilePlotted) {
                    self.turn.exiled_from_graveyard_this_turn.push((p as u8, cid));
                    events.push(GameEvent::CardExiledFrom {
                        card_id: cid,
                        player: p,
                        from: crate::effect::exile_from::GRAVEYARD,
                    });
                }
                // Prized Amalgam's gate — record gy→battlefield entries.
                if matches!(resolved_dest, ZoneDest::Battlefield { .. }) {
                    self.entered_from_graveyard_this_turn.insert(cid);
                    if self.entered_from_hand_this_turn.contains(&cid) {
                        self.entered_from_hand_this_turn.remove(&cid);
                    }
                }
                // "When this card is put into your hand from your graveyard"
                // (Golgari Brownscale). Emitted for any graveyard→hand return.
                if matches!(resolved_dest, ZoneDest::Hand(_)) {
                    events.push(GameEvent::CardPutIntoHandFromGraveyard { player: p, card_id: cid });
                }
                self.place_card_in_dest(card, p, &resolved_dest, events);
                return;
            }
        }
        // Then exile.
        if let Some(pos) = self.exile.iter().position(|c| c.id == cid) {
            // CR 400.7 / 406.7 — leaving exile, or re-exiling an exiled
            // object, makes a *new* object: the exiler's links (CR 607) can
            // no longer find it (Foreboding Steamboat put a card into a
            // graveyard; exiled again later, it still waited on the boat).
            let mut card = self.exile_remove_at(pos);
            card.exiled_with = None;
            // A face-up exiled card is public: every seat knows it wherever
            // it goes next (a hand, a library — `CardInstance::known_to`).
            // Stamped on the way out, not in: some exilers turn the card
            // face down after it lands.
            if !card.face_down {
                card.known_to = crate::card::KNOWN_ALL;
            }
            let owner = card.owner;
            if !matches!(resolved_dest, ZoneDest::Exile | ZoneDest::ExilePlotted | ZoneDest::ExileWithSourceStamp)
                && card.face_down
                && card.face_up_def.is_none()
            {
                // CR 406.3 — a face-down exiled card leaves exile face up.
                card.face_down = false;
            }
            // Fire Lord Zuko's gate — record exile→battlefield entries so a
            // "whenever a permanent you control enters from exile" trigger can
            // distinguish them from cast / reanimate-from-graveyard entries.
            if matches!(resolved_dest, ZoneDest::Battlefield { .. }) {
                self.entered_from_exile_this_turn.insert(cid);
                // A blinked one entered from exile, wherever it came from before.
                if self.entered_from_graveyard_this_turn.contains(&cid) {
                    self.entered_from_graveyard_this_turn.remove(&cid);
                }
                if self.entered_from_hand_this_turn.contains(&cid) {
                    self.entered_from_hand_this_turn.remove(&cid);
                }
            }
            self.place_card_in_dest(card, owner, &resolved_dest, events);
            return;
        }
        // Hands. Used by start-of-game opening-hand effects
        // (Leyline of Sanctity, Gemstone Caverns) that move a hand card
        // to the battlefield.
        for p in 0..self.players.len() {
            if let Some(pos) = self.players[p].hand.iter().position(|c| c.id == cid) {
                let card = self.players[p].hand.remove(pos);
                if matches!(resolved_dest, ZoneDest::Exile | ZoneDest::ExilePlotted) {
                    self.note_exiled_from_hand_or_by(p);
                }
                if matches!(resolved_dest, ZoneDest::Battlefield { .. }) {
                    self.entered_from_hand_this_turn.insert(cid);
                }
                self.place_card_in_dest(card, p, &resolved_dest, events);
                // Moved, not discarded — the "from your hand" family still
                // sees it if it landed (a CR 614.6 redirect means it didn't).
                if matches!(resolved_dest, ZoneDest::Graveyard)
                    && self.players[p].graveyard.iter().any(|c| c.id == cid)
                {
                    events.push(GameEvent::CardPutIntoGraveyardFromHand { player: p, card_id: cid });
                }
                return;
            }
        }
        // Libraries. Used by `Selector::TopOfLibrary` → `ZoneDest::Exile`
        // / `Hand` / etc. (Suspend Aggression's exile-top-of-library half,
        // Daydream's exile-then-return flicker pattern in passing).
        for p in 0..self.players.len() {
            if let Some(pos) = self.players[p].library.iter().position(|c| c.id == cid) {
                let card = self.players[p].library.remove(pos);
                self.place_card_in_dest(card, p, &resolved_dest, events);
                if matches!(resolved_dest, ZoneDest::Exile | ZoneDest::ExilePlotted) {
                    self.note_exiled_from_library(p, cid, events);
                }
                return;
            }
        }
        // CR 408 — the command zone: a commander's own "put this onto the
        // battlefield from the command zone" ability (Derevi, Empyrial
        // Tactician). Not a cast, so no commander tax. Only a card moving
        // *itself*: anything else naming a card now in the command zone names
        // a new object (CR 400.7) — a flickered commander that went home must
        // not come back with the flicker's return.
        for p in (0..self.players.len()).filter(|_| ctx.source == Some(cid)) {
            if let Some(pos) = self.players[p].command.iter().position(|c| c.id == cid) {
                let card = self.players[p].command.remove(pos);
                self.place_card_in_dest(card, p, &resolved_dest, events);
                return;
            }
        }
    }

    /// Pre-resolve selector-based player refs in a `ZoneDest` against the
    /// active ctx: `place_card_in_dest` builds its own bare ctx without the
    /// caster's targets, so `OwnerOf(Selector)` / `ControllerOf(Selector)` are
    /// flattened to `PlayerRef::Seat(n)` while the card is still in its origin
    /// zone. Other refs pass through.
    pub(super) fn resolve_zonedest_player(&self, dest: &ZoneDest, ctx: &EffectContext) -> ZoneDest {
        let flatten = |who: &PlayerRef| -> PlayerRef {
            match who {
                // `Target(n)` and `Triggerer` read the caster's targets and the
                // trigger's subject, which the bare placement context doesn't
                // have (The Beamtown Bullies' "target opponent … under their
                // control").
                PlayerRef::OwnerOf(_)
                | PlayerRef::ControllerOf(_)
                | PlayerRef::Target(_)
                | PlayerRef::Triggerer => {
                    if let Some(p) = self.resolve_player(who, ctx) {
                        PlayerRef::Seat(p)
                    } else {
                        who.clone()
                    }
                }
                // Flatten `You` to the caster now: `place_card_in_dest`'s context
                // is anchored to the card's origin owner (the graveyard owner for
                // Mind Roots), so `controller: You` would otherwise hand the
                // stolen land back to the opponent.
                PlayerRef::You => PlayerRef::Seat(ctx.controller),
                _ => who.clone(),
            }
        };
        match dest {
            ZoneDest::Hand(who) => ZoneDest::Hand(flatten(who)),
            ZoneDest::Library { who, pos } => ZoneDest::Library {
                who: flatten(who),
                // "Beneath the top X cards" reads the resolving spell's X.
                pos: match pos {
                    LibraryPosition::BeneathTopX => LibraryPosition::FromTop(ctx.x_value as usize),
                    other => *other,
                },
            },
            ZoneDest::Battlefield { controller, tapped } => ZoneDest::Battlefield {
                controller: flatten(controller),
                tapped: *tapped,
            },
            ZoneDest::Graveyard
            | ZoneDest::Exile
            | ZoneDest::ExilePlotted
            | ZoneDest::ExileWithSourceStamp
            | ZoneDest::Ante
            | ZoneDest::Command
            | ZoneDest::BattlefieldAttached { .. } => dest.clone(),
            ZoneDest::IfCard { filter, then, else_ } => ZoneDest::IfCard {
                filter: filter.clone(),
                then: Box::new(self.resolve_zonedest_player(then, ctx)),
                else_: Box::new(self.resolve_zonedest_player(else_, ctx)),
            },
        }
    }

    /// [`Self::place_card_in_dest`] for a card just taken out of `default_player`'s library: one that can't enter the
    /// battlefield from there (Grafdigger's Cage, Worms of the Earth; CR 101.2) goes back, to the bottom. Every arm that
    /// lifts cards off a library before it places them comes through here; `move_card_to` asks for itself.
    pub(crate) fn place_from_library(
        &mut self,
        card: CardInstance,
        default_player: usize,
        dest: &ZoneDest,
        events: &mut Vec<GameEvent>,
    ) {
        if let ZoneDest::IfCard { filter, then, else_ } = dest {
            let next = if self.evaluate_requirement_on_card(filter, &card, default_player) { then } else { else_ };
            let next = (**next).clone();
            return self.place_from_library(card, default_player, &next, events);
        }
        if matches!(dest, ZoneDest::Battlefield { .. } | ZoneDest::BattlefieldAttached { .. })
            && self.battlefield_entry_from_zone_blocked(&card.definition, crate::card::Zone::Library)
        {
            let owner = card.owner;
            self.players[owner].library.push(card);
            return;
        }
        self.place_card_in_dest(card, default_player, dest, events)
    }

    pub(crate) fn place_card_in_dest(
        &mut self,
        mut card: CardInstance,
        default_player: usize,
        dest: &ZoneDest,
        events: &mut Vec<GameEvent>,
    ) {
        if let ZoneDest::IfCard { filter, then, else_ } = dest {
            let next = if self.evaluate_requirement_on_card(filter, &card, default_player) { then } else { else_ };
            let next = (**next).clone();
            return self.place_card_in_dest(card, default_player, &next, events);
        }
        if let ZoneDest::Library { who, pos: LibraryPosition::WithinTop(n) } = dest {
            let at = rand::RngExt::random_range(&mut self.rng.draw(), 0..(*n).max(1));
            let next = ZoneDest::Library { who: who.clone(), pos: LibraryPosition::FromTop(at) };
            return self.place_card_in_dest(card, default_player, &next, events);
        }
        // Attached placement is `Effect::Move`'s (it needs the host and the
        // CR 303.4i check); a bare placement just enters.
        if let ZoneDest::BattlefieldAttached { .. } = dest {
            let plain = ZoneDest::Battlefield { controller: PlayerRef::Seat(default_player), tapped: false };
            return self.place_card_in_dest(card, default_player, &plain, events);
        }
        if matches!(dest, ZoneDest::Battlefield { .. })
            && let Some(aside) = self.set_aside_co_arrivals()
        {
            self.place_card_in_dest(card, default_player, dest, events);
            self.restore_co_arrivals(aside);
            return;
        }
        // Phase H — consult the replacement registry. It sees only the
        // destination kind; origin is passed as `Zone::Battlefield` (fine
        // for the Commander replacement, `from: None`). A redirect goes to
        // `place_card_at_resolved_zone`; same-zone falls through to the
        // `ZoneDest` logic below, keeping player / tapped / position info.
        let intended = match dest {
            ZoneDest::Hand(_) => crate::card::Zone::Hand,
            ZoneDest::Library { .. } => crate::card::Zone::Library,
            ZoneDest::Battlefield { .. } => crate::card::Zone::Battlefield,
            ZoneDest::Graveyard => crate::card::Zone::Graveyard,
            ZoneDest::Ante => crate::card::Zone::Ante,
            ZoneDest::Command => crate::card::Zone::Command,
            ZoneDest::Exile | ZoneDest::ExilePlotted | ZoneDest::ExileWithSourceStamp => {
                crate::card::Zone::Exile
            }
            // Branched to a plain destination above.
            ZoneDest::IfCard { .. } | ZoneDest::BattlefieldAttached { .. } => return,
        };
        // CR 702.47e — a spell loses its splice changes once it leaves the
        // stack for any reason. Guarded: both live in the `CardCold` group,
        // and every card moved by this function would otherwise unshare it
        // to clear two vectors that are already empty.
        if !card.spliced_effects.is_empty() || !card.spliced_names.is_empty() {
            card.spliced_effects.clear();
            card.spliced_names.clear();
        }
        // CR 713.8/712.14 — a melded permanent leaving the battlefield
        // leaves as its two component cards; the melded shell ceases to
        // exist.
        if !card.meld_parts.is_empty() && intended != crate::card::Zone::Battlefield {
            for mut part in std::mem::take(&mut card.meld_parts) {
                if intended == crate::card::Zone::Exile {
                    part.pile_left = Some(card.id);
                }
                self.place_card_in_dest(part, default_player, dest, events);
            }
            return;
        }
        // CR 702.140e — a merged (mutated) permanent leaving the battlefield
        // becomes its individual component cards in that zone.
        if !card.mutate_stack.is_empty() && intended != crate::card::Zone::Battlefield {
            self.drop_pile_copies(card.id);
            for mut part in std::mem::take(&mut card.mutate_stack) {
                if intended == crate::card::Zone::Exile {
                    part.pile_left = Some(card.id);
                }
                self.place_card_in_dest(part, default_player, dest, events);
            }
            return;
        }
        let resolved = self.resolve_zone_change(
            card.id,
            crate::card::Zone::Battlefield,
            intended,
        );
        if resolved != intended {
            self.place_card_at_resolved_zone(card, resolved);
            return;
        }
        // CR 718.6 — a card with an Astrotorium back headed anywhere but the
        // battlefield, exile, or the command zone is put into its owner's
        // face-up "junkyard" pile in the command zone instead.
        if !card.definition.attraction_lights.is_empty()
            && !card.is_token
            && matches!(
                intended,
                crate::card::Zone::Hand
                    | crate::card::Zone::Library
                    | crate::card::Zone::Graveyard
            )
        {
            card.counters.clear();
            card.keyword_counters.clear();
            let owner = card.owner;
            card.controller = owner;
            self.players[owner].attraction_junkyard.push(card);
            return;
        }
        if card.definition.is_contraption_card()
            && !card.is_token
            && matches!(intended, crate::card::Zone::Hand | crate::card::Zone::Library | crate::card::Zone::Graveyard)
        {
            self.scrap(card);
            return;
        }
        // CR 122.2 — counters are not retained when an object changes
        // zones; they cease to exist. Cleared for every destination (the
        // battlefield arm additionally re-seeds planeswalker loyalty).
        // Dies-with-counters triggers read the `died_card_snapshots` /
        // `leaves_bf_lki` LKI caches, not the new zone's object.
        card.drop_counters_for_zone_change(intended);
        // CR 400.7 — a hand or library card is a new object: a graveyard
        // cast permission doesn't follow it (Silas Renn's grant rode a
        // Filigree Angel Sanctum Gargoyle returned to hand; fuzzed audit
        // pod, seed 3195549 game 14).
        // CR 400.7 — so is every other zone's: how the card was last cast
        // doesn't follow it (a reanimated X permanent has X = 0).
        card.forget_cast_history();
        if matches!(intended, crate::card::Zone::Hand | crate::card::Zone::Library) {
            card.forget_spell_choices();
        }
        // CR 710.4 — a flip card has only its normal characteristics off the
        // battlefield, and keeps no memory of having flipped. (The
        // replacement-redirect path does this in `place_card_at_resolved_zone`;
        // this is the direct path. Its DFC/prototype reverts skip exile — a
        // defeated battle transforms *through* exile.)
        if intended != crate::card::Zone::Battlefield {
            card.revert_flip();
        }
        // CR 712.6a / 702.160a — a transformed DFC or prototyped card bound
        // anywhere but exile shows its front / printed face (Evacuation on a
        // disturbed Generous Soul). In exile only a battle keeps its back
        // face, since a defeated Siege is cast transformed from there.
        let siege = intended == crate::card::Zone::Exile
            && card.front_face.as_ref().is_some_and(|f| f.card_types.contains(&crate::card::CardType::Battle));
        if intended != crate::card::Zone::Battlefield && !siege {
            card.revert_transform();
        }
        if !matches!(intended, crate::card::Zone::Battlefield | crate::card::Zone::Exile) {
            card.revert_prototype();
        }
        // CR 123.5 — stickers are not retained into a hidden zone (and the
        // sticker is free again, CR 123.3). Guarded inside.
        if matches!(intended, crate::card::Zone::Hand | crate::card::Zone::Library) {
            card.strip_stickers();
        }
        match dest {
            // CR 400.3 — a card bound for a hand or library other than its
            // owner's goes to its owner's: "return it to your hand" on a
            // stolen permanent, "put it on top of your library" on another
            // player's card (a stolen Sensei's Divining Top).
            ZoneDest::Hand(_) => {
                let p = card.owner;
                card.controller = p;
                self.players[p].hand.push(card);
            }
            ZoneDest::Library { pos, .. } => {
                let p = card.owner;
                // A one-shot top reveal (Aven Windreader) only covers the card
                // that was on top; any insertion can displace it.
                retain_cold!(self.library_tops_revealed, |s| *s != p);
                // CR 111.7 — a token is gone before anyone looks at the
                // library it went to; the shuffle still happens (Chaos Warp).
                if card.is_token {
                    if matches!(pos, LibraryPosition::Shuffled) {
                        self.shuffle_library(p, events);
                    }
                    return;
                }
                match pos {
                    // Unflattened only when no effect context reached it: no
                    // X, so the top.
                    // `WithinTop` was rolled on the way in.
                    LibraryPosition::Top | LibraryPosition::BeneathTopX | LibraryPosition::WithinTop(_) => {
                        self.players[p].library.insert(0, card)
                    }
                    LibraryPosition::Bottom => self.players[p].library.push(card),
                    LibraryPosition::OwnerChoice | LibraryPosition::YourChoice => {
                        // CR 701: "owner's choice" placement — ask the owner (`p`, whose
                        // library it is) yes/no via `OptionalTrigger`: true = top. Auto
                        // default: TOP, since the owner nearly always wants their tucked
                        // card back next draw (Run Behind). Scripted deciders steer; a
                        // suspension isn't reachable this deep in `place_card_in_dest`
                        // (TODO.md).
                        let put_on_top = match self.decider.kind() {
                            crate::decision::DeciderKind::Auto => true,
                            _ => matches!(
                                self.decider.decide(&crate::decision::Decision::OptionalTrigger {
                                    source: card.id,
                                    description: "Put on top of library? (no = bottom)".into(),
                                    kind: OptionalKind::Neutral,
                                }),
                                crate::decision::DecisionAnswer::Bool(true)
                            ),
                        };
                        if put_on_top {
                            self.players[p].library.insert(0, card);
                        } else {
                            self.players[p].library.push(card);
                        }
                    }
                    LibraryPosition::SecondFromTopOrBottom => {
                        // Deem Inferior — owner picks second-from-top or
                        // bottom. Yes = second from top; no/default = bottom.
                        // Auto default: second-from-top (the owner wants the
                        // card back soon); scripted deciders steer.
                        let second_from_top = match self.decider.kind() {
                            crate::decision::DeciderKind::Auto => true,
                            _ => matches!(
                                self.decider.decide(&crate::decision::Decision::OptionalTrigger {
                                    source: card.id,
                                    description: "Put second from the top of library? (no = bottom)".into(),
                                    kind: OptionalKind::Neutral,
                                }),
                                crate::decision::DecisionAnswer::Bool(true)
                            ),
                        };
                        if second_from_top && !self.players[p].library.is_empty() {
                            self.players[p].library.insert(1, card);
                        } else {
                            self.players[p].library.push(card);
                        }
                    }
                    LibraryPosition::Shuffled => {
                        // Push, then shuffle the whole library so the card lands at a
                        // random position (Chaos Warp and kin), not the bottom.
                        self.players[p].library.push(card);
                        self.shuffle_library(p, events);
                    }
                    LibraryPosition::FromTop(n) => {
                        // CR 401.7: "Nth from the top" of a library with fewer than N
                        // cards goes to the bottom. `FromTop(0)` = top.
                        let lib_len = self.players[p].library.len();
                        if *n >= lib_len {
                            self.players[p].library.push(card);
                        } else {
                            self.players[p].library.insert(*n, card);
                        }
                    }
                }
            }
            ZoneDest::Graveyard => {
                // CR 614.6 — graveyard-hate statics redirect to exile.
                self.route_to_graveyard(card, events);
            }
            // CR 407.4 — the ante zone belongs to the card's owner.
            ZoneDest::Ante => {
                let owner = card.owner;
                self.players[owner].ante.push(card);
            }
            // CR 408.1 — the command zone is its owner's. Counters were
            // cleared above (CR 400.7); a commander's command-zone keyword
            // grants are re-gathered.
            ZoneDest::Command => {
                let owner = card.owner;
                card.exiled_with = None;
                card.controller = owner;
                card.revert_transform(); // CR 712.6a
                card.forget_spell_choices(); // CR 400.7
                self.players[owner].command.push(card);
                self.offboard_keyword_grants = true;
            }
            // Branched to a plain destination at the top.
            ZoneDest::IfCard { .. } | ZoneDest::BattlefieldAttached { .. } => {}
            ZoneDest::ExilePlotted => {
                // CR 702.170 — exile it face up and mark it plotted so its
                // owner may cast it for free as a sorcery on a later turn.
                let cid = card.id;
                self.exile.push(card);
                self.plotted_cards.insert(cid);
                self.plotted_this_turn.insert(cid);
                events.push(GameEvent::PermanentExiled { card_id: cid });
                self.fire_becomes_plotted_triggers(cid, default_player);
            }
            ZoneDest::Exile | ZoneDest::ExileWithSourceStamp => {
                let cid = card.id;
                self.note_exiled_mana_value(self.zone_mana_value(&card));
                self.exile.push(card);
                // Record for `Selector::ExiledThisResolution` ("if you exiled
                // a [type] card this way" — Bonehoard Dracosaur).
                self.scratch.exiled_card_ids_this_resolution.push(cid);
                // Bump the controller-of-the-exile-effect's per-turn
                // exile tally for Strixhaven "if one or more cards were
                // put into exile this turn" payoffs (Ennis the Debate
                // Moderator). Reset on `do_untap`.
                if default_player < self.players.len() {
                    self.players[default_player].cards_exiled_this_turn =
                        self.players[default_player].cards_exiled_this_turn.saturating_add(1);
                }
                events.push(GameEvent::PermanentExiled { card_id: cid });
            }
            ZoneDest::Battlefield { controller, tapped } => {
                // CR 614.x — Containment Priest. A nontoken creature put onto
                // the battlefield without being cast (reanimate / blink /
                // reveal-and-put — anything routed through this path rather
                // than `resolve_spell`) is exiled instead.
                if (!card.is_token
                    && card.definition.is_creature()
                    && (self.nontoken_creature_etb_exile_active()
                        || self.uncast_creature_entry_exiled()
                        || self.players.iter().any(|p| p.exiles_uncast_nontokens_this_turn)))
                    || Self::exiled_if_enters_uncast_or_free(&card)
                {
                    // CR 713.8 — a melded permanent that never reaches the
                    // battlefield is its two cards (Gisela and Bruna melding
                    // under a Containment Priest exiled the shell whole, its
                    // commander half inside it).
                    let parts = std::mem::take(&mut card.meld_parts);
                    for mut card in if parts.is_empty() { vec![card] } else { parts } {
                        // CR 712.6a — and a card returned transformed (a Saga's
                        // chapter III) is front face up in exile; it kept its
                        // back face (pod sweep 305001, The Legend of Roku).
                        card.revert_transform();
                        let cid = card.id;
                        self.exile.push(card);
                        events.push(GameEvent::PermanentExiled { card_id: cid });
                    }
                    return;
                }
                let ctx = EffectContext::for_spell(default_player, None, 0, 0);
                // `OwnerOfMoved` routes each card back under *its own* owner's
                // control (CR 400.7 — Cleansing Meditation's Threshold rebuild).
                let p = match controller {
                    PlayerRef::OwnerOfMoved => card.owner,
                    _ => self.resolve_player(controller, &ctx).unwrap_or(default_player),
                };
                // CR 614.1c — an entry cost (Mox Diamond, Lotus Vale) is paid
                // before it enters; refused, it goes to the graveyard instead.
                if Self::has_entry_cost(&card) && self.entry_refused(&card, p, events) {
                    if !card.is_token {
                        self.route_to_graveyard(card, events);
                    }
                    return;
                }
                card.controller = p;
                card.tapped = *tapped;
                card.summoning_sick = card.definition.is_creature();
                // CR 603.4 — stamp the entry turn immediately (the central
                // dispatch loop also sets it, but doing it here makes it
                // readable mid-resolution — Emergent Sequence counts the land
                // it just put in). Same for the CR 613.7d object timestamp.
                card.entered_turn = Some(self.turn_number);
                self.part_from_old_object(&card);
                card.battlefield_timestamp = self.next_timestamp();
                // A permanent entering the battlefield from another zone is
                // a brand-new object (rule 400.7): `enter_as_new_object` is
                // the one list every entry route shares.
                card.enter_as_new_object();
                // Not a cast: reanimation / blink / put-onto-battlefield clears
                // the "if you cast it" flag (CR 400.7 new object).
                card.entered_by_cast = false;
                // CR 122.2 cleared the counters above; re-seed a
                // planeswalker's starting loyalty (CR 306.5b) so a reanimated
                // / blinked planeswalker enters with full base loyalty rather
                // than its last-known (possibly 0) value.
                if card.definition.is_planeswalker() && card.definition.base_loyalty > 0 {
                    // CR 702.150c — a Compleated planeswalker cast with life
                    // enters with two fewer loyalty counters per {C/P} paid
                    // with life (2 life each, so the reduction = life paid).
                    let loyalty = card
                        .definition
                        .base_loyalty
                        .saturating_sub(card.compleated_life_paid);
                    card.compleated_life_paid = 0;
                    // CR 306.5b / 614.16 — entering with loyalty is a counter
                    // placement: Doubling Season doubles it (lock aside:
                    // Solemnity doesn't reach planeswalkers).
                    let loyalty = self.scaled_counter_count(p, CounterType::Loyalty, loyalty, false);
                    if loyalty > 0 {
                        card.counters.insert(CounterType::Loyalty, loyalty);
                    } else {
                        card.counters.remove(&CounterType::Loyalty);
                    }
                }
                self.turn_daybound_arrival(&mut card);
                // CR 310.4b — a battle enters with defense counters equal to
                // its printed defense, and (CR 310.9a / 310.12a) its
                // controller chooses one of their opponents to protect it.
                if card.definition.is_battle() {
                    if card.definition.defense > 0 {
                        // Doubled as loyalty is (Doubling Season ruling 2024-11-08).
                        let defense = self.scaled_counter_count(p, CounterType::Defense, card.definition.defense, false);
                        card.counters.insert(CounterType::Defense, defense);
                    }
                    if card.protected_by.is_none() {
                        card.protected_by =
                            self.name_opponent(card.controller, card.id, "Choose the Siege's protector");
                    }
                }
                let cid = card.id;
                // CR 614.12 — apply "enters with N counters" BEFORE the permanent
                // is exposed to SBAs or ETB triggers, so a printed 0/0 or 1/0
                // (Pterafractyl, Symmathematics) survives. The Value is evaluated
                // in a self-ability ctx on the new permanent: exact for
                // `Value::Const(N)`; X-on-cast bodies would need the cast-time
                // x_value plumbed through `move_card_to` (tracked separately).
                let mut enters_spec = card.definition.enters_with_counters.clone();
                // CR 614.12 — "enters with N counters if you cast it from your
                // hand" (Patched Plaything) reads the resolving card's cast
                // zone via `Predicate::CastFromHand`. Capture it before the
                // instance is moved onto the battlefield.
                let entered_from_hand = card.cast_from_hand;
                let mut card = card;
                card.controller = self.apply_etb_control_replacement(&card, card.controller);
                // CR 717.2 — a Class enters the battlefield at level 1.
                if card.definition.is_class() {
                    card.class_level = 1;
                }
                self.shed_stale_attachments(cid);
                self.battlefield.push(card);
                // CR 707.2 / 614.1c — "enters as a copy" is a replacement on
                // EVERY entry too: a reanimated or blinked Clone, a defeated
                // Siege's Lazotep Convert. Before the as-enters replacements
                // below, which then read the copied card (the token and
                // land-drop order); the entering counters follow the copy.
                let ctrl = self.battlefield.find_by_id(cid).map_or(p, |c| c.controller);
                let copied = self.apply_enters_as_copy(cid, ctrl, events);
                if copied {
                    self.reseed_entering_counters_after_copy(cid);
                    if self.copy_entry_refused(cid, ctrl, true, events) {
                        return;
                    }
                    // CR 707.5 — it enters with what it copies enters with.
                    enters_spec = self.battlefield_find(cid).and_then(|c| c.definition.enters_with_counters.clone());
                }
                // CR 614.12 — the as-enters replacements apply on EVERY
                // battlefield entry (reanimation, blink, put-onto-the-
                // battlefield), not just spell resolution. Runs before the
                // first SBA sweep and before the enters-with-counters spec, so
                // a printed 0/0 devourer never dies at 0 toughness.
                self.apply_as_enters_replacements(cid);
                self.tally_permanent_entry(cid);
                // CR 122.1 — Solemnity drops the enters-with-counters too.
                let mut counter_specs: Vec<(crate::card::CounterType, crate::effect::Value)> =
                    Vec::new();
                // CR 614.12 / 113.10b — none from a stripped entrant's own ability.
                let counted = self.scratch.entering_counters_counted.iter().position(|(id, _)| *id == cid);
                let counted = counted.map(|i| self.scratch.entering_counters_counted.remove(i));
                if let Some((kind, value)) = enters_spec.filter(|_| !self.lost_all_abilities(cid)) {
                    counter_specs.push((kind, counted.map_or(value, |(_, n)| crate::effect::Value::Const(n))));
                }
                // Metallic Mimic-style chosen-type ETB counters (any matching
                // creature entry — tokens, reanimation, search-to-battlefield).
                for (kind, n) in self.chosen_type_etb_counter_specs(cid, p) {
                    counter_specs.push((kind, crate::effect::Value::Const(n as i32)));
                }
                self.spend_ench_creature_etb_bonus(cid, p);
                // "Return it to the battlefield with N counters on it" (Grave
                // Endeavor) — stamped on the card just before the move. Read
                // through `&self` first: a `CardCold` field, empty on nearly
                // every entry.
                if self
                    .battlefield
                    .find_by_id(cid)
                    .is_some_and(|c| c.cold_any(|k| !k.pending_etb_counters.is_empty()))
                    && let Some(c) = self.battlefield.find_by_id_mut(cid)
                {
                    for (kind, n) in std::mem::take(&mut c.pending_etb_counters) {
                        counter_specs.push((kind, crate::effect::Value::Const(n as i32)));
                    }
                }
                // CR 614.1c — a resolution's "it enters with N additional
                // counters" rider (`Effect::EntryCounterRider`); empty on
                // nearly every entry.
                if !self.scratch.entry_counter_riders.is_empty() {
                    let riders = self.scratch.entry_counter_riders.clone();
                    let entrant = crate::game::Target::Permanent(cid);
                    for (filter, kind, n) in riders {
                        if self.evaluate_requirement_static(&filter, &entrant, ctrl, None) {
                            counter_specs.push((kind, crate::effect::Value::Const(n as i32)));
                        }
                    }
                }
                self.apply_etb_type_riders(cid, p);
                self.refresh_fetch_grants_for(cid);
                self.apply_etb_keyword_counters(cid, p, events);
                if self.counters_locked_on(cid) { counter_specs.clear(); }
                for (kind, value) in counter_specs {
                    let mut etb_ctx = crate::game::effects::EffectContext::for_ability(cid, p, None);
                    etb_ctx.cast_from_hand = entered_from_hand;
                    let base = self.evaluate_value(&value, &etb_ctx);
                    if base > 0 {
                        // CR 614.16: counter replacement statics also apply
                        // to the "enters with N counters" replacement.
                        let n = self.scaled_counter_count_on(cid, kind, base as u32);
                        if let Some(card_mut) =
                            self.battlefield.find_by_id_mut(cid)
                        {
                            card_mut.add_counters(kind, n);
                        }
                        events.push(GameEvent::CounterAdded {
                            card_id: cid,
                            counter_type: kind,
                            count: n, placer: self.resolution_causer,
                        });
                    }
                }
                self.note_entering_loyalty(cid, events);
                // CR 702.32 / 702.63 — Fading / Vanishing enter-with-counters.
                self.apply_fading_vanishing_etb(cid, events);
                // CR 715.2b — a Saga entering from anywhere (reanimated,
                // blinked, or a Dominant's exile-and-return-transformed) gets
                // its first lore counter; the cast path does this itself.
                if self
                    .battlefield
                    .iter()
                    .any(|c| c.id == cid && !c.definition.saga_chapters.is_empty())
                {
                    self.saga_enter_advance(cid);
                }
                events.push(GameEvent::PermanentEntered { card_id: cid });
                // Landfall reads "whenever a land you control **enters**", not
                // "whenever you play a land" — a fetched, reanimated or
                // put-onto-the-battlefield land counts. `play_land` emits its
                // own `LandPlayed`; this covers every other entry path.
                events.extend(self.land_entry_event(cid));
                // Fire self-source ETB triggers so reanimate / flicker / put-onto-
                // battlefield paths trigger like casting. CR 603.3d — controlled
                // by the permanent's controller after any ETB control replacement
                // (Gather Specimens), not the pre-replacement seat.
                let etb_ctrl = self
                    .battlefield
                    .find_by_id(cid)
                    .map(|c| c.controller)
                    .unwrap_or(p);
                self.fire_self_etb_triggers(cid, etb_ctrl);
            }
        }
    }

    /// CR 603.10 — a permanent leaving for a zone other than a graveyard.
    /// Snapshots the leaver for the dispatcher's LKI walk (its own "when this
    /// leaves the battlefield" fires off the snapshot, the card being gone by
    /// dispatch — the death path collects that trigger before removal
    /// instead) and reports the leave to every other listener. Every
    /// non-graveyard exit calls this beside `on_left_battlefield`.
    /// `was` is [`GameState::lki_clone`] taken before the card left: its counters
    /// and computed P/T (CR 608.2h), and no printed triggers if it was stripped
    /// (CR 113.10b), so its own "when this leaves" doesn't fire.
    pub(crate) fn note_left_without_dying(&mut self, was: crate::card::CardInstance, events: &mut Vec<GameEvent>) {
        events.push(GameEvent::PermanentLeftBattlefield {
            card_id: was.id,
            controller: was.controller,
            replaced_death: false,
        });
        self.died_card_snapshots.insert(was.id, was);
    }

    /// CR 614 — [`Effect::ExileIfLeavesBattlefield`]: a replacement bound
    /// to `id` rewriting its next trip off the battlefield to exile.
    /// [`on_left_battlefield`](Self::on_left_battlefield) drops it, since
    /// the object that comes back is a new one (CR 400.7).
    pub(crate) fn exile_if_leaves_battlefield(&mut self, id: CardId, until_eot: bool) {
        use crate::card::Zone;
        use crate::replacement::{ReplacementEffect, ReplacementId, ReplacementSource};
        if self.battlefield_find(id).is_none() {
            return;
        }
        self.register_replacement(ReplacementEffect {
            id: ReplacementId(0),
            source: ReplacementSource::Card(id),
            from: Some(Zone::Battlefield),
            to_zones: vec![Zone::Graveyard, Zone::Hand, Zone::Library],
            redirect_to: Zone::Exile,
            optional: false,
            until_eot,
        });
    }

    /// Shared leaves-battlefield bookkeeping, called from every
    /// battlefield-removal path: CR 603.6e linked-exile returns plus
    /// "when [that permanent] leaves the battlefield" delayed triggers
    /// (`DelayedKind::WhenCardLeavesBattlefield` — Hofri Ghostforge).
    pub(crate) fn on_left_battlefield(&mut self, id: CardId, events: &mut Vec<GameEvent>) {
        // CR 400.7 — a leaves-the-battlefield replacement bound to this
        // object (`exile_if_leaves_battlefield`) is spent with it.
        if self.replacement_effects.iter().any(|r| {
            r.from == Some(crate::card::Zone::Battlefield)
                && r.source == crate::replacement::ReplacementSource::Card(id)
        }) {
            self.replacement_effects.retain(|r| {
                r.from != Some(crate::card::Zone::Battlefield)
                    || r.source != crate::replacement::ReplacementSource::Card(id)
            });
        }
        if !self.push_leave_return(id) {
            self.return_linked_exiles(id, events);
        }
        self.end_source_bound_grants(id);
        self.refresh_fetch_grants_for(id);
        // CR 702.26 — permanents phased out "until [this] leaves the
        // battlefield" (Out of Time) phase in now.
        self.phase_in_held_by(id, events);
        // Source-bound control steals end with their source (Sower of
        // Temptation — CR 800.4 hands the permanent back).
        // `temporary_control` is a `ColdState` field: an unguarded `take`
        // deep-copies the cold group on every leave, so gate it on a steal
        // actually bound to `id` (as `revert_temporary_control` does).
        if self.temporary_control.iter().any(|tc| tc.source == Some(id)) {
            let all = std::mem::take(&mut self.temporary_control);
            let ended: Vec<bool> = all.iter().map(|tc| tc.source == Some(id)).collect();
            self.temporary_control = self.settle_temporary_control(all, &ended);
        }
        // CR 400.7 — the card is a new object in its next zone: effects
        // that granted abilities to the permanent don't follow it, and
        // per-object activation limits (CR 602.5f "only once each turn",
        // CR 702.177a exhaust's "activate only once") start over.
        let mut fold = None;
        let mut sings = false;
        if let Some(c) = self.find_card_anywhere_mut(id) {
            sings = c
                .definition
                .static_abilities
                .iter()
                .any(|sa| matches!(sa.effect, crate::effect::StaticEffect::NoncreatureArtifactsLoseAbilities));
            fold = Some((c.owner, c.max_damage_from_single_source()));
            // All four are `CardCold` fields; clearing unconditionally would
            // unshare the group for every permanent that leaves the
            // battlefield, and they are empty on nearly all of them.
            // Keywords and triggers a permanent grant baked into the
            // definition go too, as does a permanent "loses [keyword]".
            c.revert_baked_grants();
            if !c.removed_keywords.is_empty() {
                c.removed_keywords.clear();
            }
            if !c.granted_statics.is_empty() {
                c.granted_statics.clear();
            }
            if !c.devoured.is_empty() {
                c.devoured.clear();
            }
            if c.unearthed {
                c.unearthed = false;
            }
            if !c.granted_activated_abilities.is_empty()
                || !c.granted_activated_eot.is_empty()
                || !c.exhausted_abilities.is_empty()
                || !c.once_per_turn_used.is_empty()
            {
                c.granted_activated_abilities.clear();
                c.granted_activated_eot.clear();
                c.exhausted_abilities.clear();
                c.once_per_turn_used.clear();
            }
            // …and so does how it got here: a reanimated permanent wasn't cast
            // from anywhere, so "if you didn't cast it from your hand" riders
            // see the new object (Phage the Untouchable). Guarded reads first:
            // each write is an `Arc::make_mut`.
            c.forget_cast_history();
            if c.put_onto_battlefield_by.is_some() || c.bottom_on_leave_stack {
                let c = &mut **c;
                c.bottom_on_leave_stack = false;
                c.put_onto_battlefield_by = None;
            }
        }
        // Impact Resonance — a damaged permanent's per-source tally outlives
        // it on its owner's record (2014-11-07). Read first: only a leaver
        // carrying a bigger tally writes.
        if let Some((owner, hit)) = fold
            && hit > self.players.get(owner).map_or(u32::MAX, |p| p.greatest_hit_this_turn)
        {
            self.players[owner].greatest_hit_this_turn = hit;
        }
        if sings {
            self.linger_artifact_song(id);
        }
        self.drop_self_scoped_effects(id);
        self.forget_object_registries(id);
        self.end_text_exchanges_on_leave(id);
        // CR 611.2c — continuous effects aimed at this permanent end with
        // it (no re-attach if the same card re-enters).
        // `continuous_effects` is a `CowBox`, so `iter_mut` deep-copies the
        // list; the gate is the disjunction of what the two statements
        // below can change (an entry holding `id`, or an already-empty one
        // for `retain`), so a clear answer means both are no-ops.
        if self.continuous_effects.iter().any(|e| {
            matches!(&e.affected,
                crate::game::layers::AffectedPermanents::Specific(ids)
                if ids.contains(&id) || ids.is_empty())
        }) {
            for e in self.continuous_effects.iter_mut() {
                if let crate::game::layers::AffectedPermanents::Specific(ids) = &mut e.affected {
                    ids.retain(|cid| *cid != id);
                }
            }
            self.continuous_effects.retain(|e| {
                !matches!(&e.affected,
                    crate::game::layers::AffectedPermanents::Specific(ids) if ids.is_empty())
            });
        }
        use crate::game::types::DelayedKind;
        let mut fire: Vec<crate::game::types::DelayedTrigger> = Vec::new();
        self.delayed_triggers.retain(|dt| {
            if dt.kind == DelayedKind::WhenCardLeavesBattlefield(id)
                || dt.kind == DelayedKind::WhenCardLeavesBattlefieldThisTurn(id)
                || dt.kind == DelayedKind::WhenCardLeavesOrUntaps(id)
                || matches!(dt.kind, DelayedKind::WhenPlayerLosesSource { card, .. } if card == id)
            {
                fire.push(dt.clone());
                false
            } else {
                // A "when you lose control of it" watcher has nothing left
                // to watch once the permanent is gone; nor (CR 400.7) does a
                // watch on what that object does — the card back is a new one
                // (Tamiyo's "until your next turn" draw, Paladin of Prahv). A
                // damage watch has fired by now: it fires as damage is dealt.
                !matches!(dt.kind,
                    DelayedKind::WhenPlayerLosesControlOf { card, .. }
                    | DelayedKind::SourceDealsDamageThisTurn(card)
                    | DelayedKind::SourceDealsCombatDamageToPlayerThisTurn(card)
                    | DelayedKind::SourceDealsCombatDamageUntilYourNextTurn(card)
                    | DelayedKind::SourceDealsCombatDamageToPlayerUntilYourNextTurn(card)
                    | DelayedKind::WhenCardAttacksOpponentThisTurn(card)
                    | DelayedKind::WhenCardAttacksUnblockedThisTurn(card)
                    if card == id)
            }
        });
        for dt in fire {
            self.push_stack(
                TriggerPush::new(dt.source, dt.controller, dt.effect)
                    .target(dt.target)
                    .target_bound(true)
                    .trigger_source(Some(super::EntityRef::Card(id)))
                    .build(),
            );
        }
    }

    /// CR 603.6e — when a permanent that exiled cards via
    /// `Effect::ExileUntilSourceLeaves` leaves, return them to the zone the
    /// linking ability names (battlefield: Banisher Priest, Oblivion Ring;
    /// hand: Brain Maggot, Tidehollow Sculler). Called from every removal
    /// path, resolved directly rather than as a stack trigger — a deliberate
    /// simplification with the same observable result.
    pub(crate) fn return_linked_exiles(
        &mut self,
        source: CardId,
        events: &mut Vec<GameEvent>,
    ) {
        self.return_linked_exiles_except(source, &[], events);
    }

    /// [`Self::return_linked_exiles`] leaving `except` in exile — Mysterious
    /// Limousine's "return each *other* card exiled with this Vehicle".
    pub(crate) fn return_linked_exiles_except(
        &mut self,
        source: CardId,
        except: &[CardId],
        events: &mut Vec<GameEvent>,
    ) {
        let linked: Vec<CardId> = self
            .exile
            .iter()
            // Monarch-guarded exiles (Palace Jailer) return when the monarchy
            // moves, not when the source leaves — `set_monarch` handles them.
            .filter(|c| {
                c.exiled_by.map(|l| l.source) == Some(source)
                    && c.exiled_by.and_then(|l| l.monarch_guard).is_none()
                    && !except.contains(&c.id)
            })
            .map(|c| c.id)
            .collect();
        self.return_exiled_cards(source, linked, events);
    }

    /// CR 603.6e — `id` left the battlefield and says "when this leaves the battlefield, return the exiled card"
    /// (Oblivion Ring, Fiend Hunter): that trigger goes on the stack. `false` for an "until this leaves" exile,
    /// which ends at once (CR 610.3). Hushed with a creature's death under a Hushbringer.
    fn push_leave_return(&mut self, id: CardId) -> bool {
        use crate::effect::StaticEffect;
        if !self.exile.iter().any(|c| c.exiled_by.is_some_and(|l| l.source == id && l.monarch_guard.is_none())) {
            return false;
        }
        let Some(was) = self.departed_snapshot(id) else { return false };
        if !self.live_statics(was).iter().any(|sa| matches!(sa.effect, StaticEffect::ExileReturnIsLeaveTrigger)) {
            return false;
        }
        let (controller, creature) = (was.controller, was.definition.is_creature());
        let died = self.players.iter().any(|p| p.graveyard.iter().any(|c| c.id == id));
        let mut cards = Vec::new();
        for c in self.exile.iter_mut() {
            if let Some(l) = c.exiled_by.filter(|l| l.source == id && l.monarch_guard.is_none()) {
                c.exiled_by = None;
                cards.push((c.id, l.return_to));
            }
        }
        if !(creature && died && super::super::actions::creature_dies_triggers_suppressed(self)) {
            let effect = crate::effect::Effect::ReturnExiledAs { cards };
            self.push_stack(TriggerPush::new(id, controller, effect).build());
        }
        true
    }

    /// `linked`, exiled by `source`, return (or are paid for) as their links say.
    pub(crate) fn return_exiled_cards(&mut self, source: CardId, linked: Vec<CardId>, events: &mut Vec<GameEvent>) {
        use crate::card::ExileReturnZone;
        let mut tokens: Vec<(usize, (&'static str, crate::card::CreatureType, crate::mana::Color), i32)> = Vec::new();
        for cid in linked {
            let Some(pos) = self.exile.iter().position(|c| c.id == cid) else {
                continue;
            };
            // Skyclave Apparition / Severance Priest: the card stays in exile;
            // its owner gets an X/X token (X = the card's mana value) instead.
            let token = match self.exile[pos].exiled_by.map(|l| l.return_to) {
                Some(ExileReturnZone::IllusionToken) => {
                    Some(("Illusion", crate::card::CreatureType::Illusion, crate::mana::Color::Blue))
                }
                Some(ExileReturnZone::SpiritToken) => {
                    Some(("Spirit", crate::card::CreatureType::Spirit, crate::mana::Color::White))
                }
                _ => None,
            };
            if let Some(kind) = token {
                let owner = self.exile[pos].owner;
                let mv = self.zone_mana_value(&self.exile[pos]) as i32;
                self.exile[pos].exiled_by = None;
                // One token a player, for the sum of the cards they own (2020-09-25).
                match tokens.iter_mut().find(|t| t.0 == owner && t.1.0 == kind.0) {
                    Some(t) => t.2 += mv,
                    None => tokens.push((owner, kind, mv)),
                }
                continue;
            }
            let return_to = self.exile[pos].exiled_by.map(|l| l.return_to);
            let card = self.exile_remove_at(pos);
            let owner = card.owner;
            // CR 800.4a — a departed owner's card leaves the game rather than
            // return: the departure pass exiled a stolen Yannik, whose return
            // put the departing seat's Etali onto the battlefield before its
            // exile was cleared (six-seat census pod, seed 440109 game 34).
            if !self.players.get(owner).is_some_and(|pl| pl.is_alive()) {
                continue;
            }
            // "When an exiled card enters under your control this way, put
            // two +1/+1 counters on it" — you being the source's controller.
            let bonus = match return_to {
                Some(ExileReturnZone::BattlefieldCountersIfYours(n)) => {
                    let you = self
                        .battlefield_find(source)
                        .or_else(|| self.leaves_bf_lki.get(&source))
                        .map(|c| c.controller)
                        .or_else(|| self.find_card_anywhere(source).map(|c| c.owner));
                    (you == Some(owner)).then_some(u32::from(n))
                }
                _ => None,
            };
            let entering = card.id;
            let dest = match return_to {
                Some(ExileReturnZone::Hand) => ZoneDest::Hand(PlayerRef::Seat(owner)),
                Some(ExileReturnZone::Graveyard) => ZoneDest::Graveyard,
                Some(ExileReturnZone::BattlefieldTapped) => ZoneDest::Battlefield {
                    controller: PlayerRef::Seat(owner),
                    tapped: true,
                },
                _ => ZoneDest::Battlefield {
                    controller: PlayerRef::Seat(owner),
                    tapped: false,
                },
            };
            self.place_card_in_dest(card, owner, &dest, events);
            if let Some(n) = bonus {
                let kind = crate::card::CounterType::PlusOnePlusOne;
                let n = self.place_counters(entering, kind, n);
                if n > 0 {
                    events.push(GameEvent::CounterAdded {
                        card_id: entering,
                        counter_type: kind,
                        count: n,
                        placer: Some(owner),
                    });
                }
            }
        }
        for (owner, (name, creature_type, color), mv) in tokens {
            let def = crate::card::CardDefinition {
                name,
                cost: crate::mana::ManaCost::default(),
                card_types: vec![crate::card::CardType::Creature],
                subtypes: crate::card::Subtypes { creature_types: vec![creature_type], ..Default::default() },
                color_indicator: vec![color],
                power: mv,
                toughness: mv,
                ..Default::default()
            };
            // CR 111.1 — the owner's token takes their multipliers.
            self.mint_tokens_scaled(def.into(), owner, 1, false, events);
        }
    }

    /// CR 726 — after the monarchy moves to `new_monarch`, return every
    /// monarch-guarded exile (Palace Jailer) whose guard player is no longer
    /// the monarch, to the battlefield under its owner's control.
    pub(crate) fn return_monarch_guarded_exiles(
        &mut self,
        new_monarch: Option<usize>,
        events: &mut Vec<GameEvent>,
    ) {
        let freed: Vec<CardId> = self
            .exile
            .iter()
            .filter(|c| {
                c.exiled_by
                    .and_then(|l| l.monarch_guard)
                    .is_some_and(|guard| new_monarch != Some(guard))
            })
            .map(|c| c.id)
            .collect();
        for cid in freed {
            let Some(pos) = self.exile.iter().position(|c| c.id == cid) else { continue };
            let mut card = self.exile_remove_at(pos);
            card.exiled_by = None;
            let owner = card.owner;
            // CR 800.4a — as above.
            if !self.players.get(owner).is_some_and(|pl| pl.is_alive()) {
                continue;
            }
            let dest = ZoneDest::Battlefield { controller: PlayerRef::Seat(owner), tapped: false };
            self.place_card_in_dest(card, owner, &dest, events);
        }
    }
}
