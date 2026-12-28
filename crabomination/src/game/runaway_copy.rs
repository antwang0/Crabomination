//! CR 614.13 — token copies that compound: a token copier (Ocelot Pride, Chief
//! Magistrate of Mercadia) and populate's pick, beside the static doublers `token_copy_is_runaway_doubler`
//! already weighs. The engine default and the bot's pick share these.

use super::GameState;
use crate::card::{CardId, CardInstance};
use crate::effect::{Effect, Selector};

impl GameState {
    /// A trigger that copies each token its controller controls — Ocelot
    /// Pride's "that entered this turn", Chief Magistrate of Mercadia's every
    /// creature token, Hollowhenge Overlord's Wolf per Wolf: a doubler in
    /// trigger form, one doubling a copy.
    pub fn copies_own_tokens(c: &CardInstance) -> bool {
        use crate::card::SelectionRequirement as R;
        fn tokens(r: &R) -> bool {
            match r {
                R::IsToken => true,
                R::And(a, b) => tokens(a) || tokens(b),
                _ => false,
            }
        }
        c.definition.triggered_abilities.iter().any(|t| {
            t.effect.any_nested(&|e| {
                matches!(e, Effect::ForEach { selector: Selector::EachPermanent(r), body }
                    if tokens(r) && matches!(**body, Effect::CreateTokenCopyOf { source: Selector::TriggerSource, .. }))
                    || Self::mints_one_per_own_kind(e)
            })
        })
    }

    /// "Create a [T] for each [T] you control" — the count reads a creature
    /// type the token has, so each fire doubles it: five Hollowhenge Overlords
    /// under Extravagant Replication made Wolves x32 an upkeep (8 seats 32101 game 722).
    fn mints_one_per_own_kind(e: &Effect) -> bool {
        use crate::card::SelectionRequirement as R;
        use crate::effect::Value;
        fn types_read(r: &R, out: &mut Vec<crate::card::CreatureType>, yours: &mut bool) {
            match r {
                R::HasCreatureType(t) => out.push(*t),
                R::ControlledByYou => *yours = true,
                R::And(a, b) | R::Or(a, b) => {
                    types_read(a, out, yours);
                    types_read(b, out, yours);
                }
                _ => {}
            }
        }
        let Effect::CreateToken { count: Value::CountOf(sel), definition, .. } = e else { return false };
        let Selector::EachPermanent(r) = &**sel else { return false };
        let (mut read, mut yours) = (Vec::new(), false);
        types_read(r, &mut read, &mut yours);
        yours && read.iter().any(|t| definition.subtypes.creature_types.contains(t))
    }

    /// `c` multiplies its controller's tokens: a static doubler or a token
    /// copier. A host copier (Helm of the Host, Endless Evil) skips such a
    /// host — Helm on Chief Magistrate made 263 of them (4 seats 32064 game 689).
    pub fn multiplies_tokens(c: &CardInstance) -> bool {
        Self::token_multiplier_weight(c) > 0 || Self::copies_own_tokens(c)
    }

    /// A token copy of token copier `c` for `seat`: each of the `k` copies the
    /// new copies with the rest, so the next turn holds at least
    /// `k + made * 2^k` — Extravagant Replication on Ocelot Pride made 423
    /// (7 seats 32063 game 385).
    pub(super) fn token_copier_copy_runs_away(&self, seat: usize, c: &CardInstance) -> bool {
        if !Self::copies_own_tokens(c) {
            return false;
        }
        let k = self.battlefield.iter().filter(|o| o.controller == seat && Self::copies_own_tokens(o)).count() as u32;
        let made = self.scaled_token_count(seat, 1, false);
        let after = k.saturating_add(made.saturating_mul(1u32.checked_shl(k).unwrap_or(u32::MAX)));
        self.token_doubling_equivalents(seat).saturating_add(after) >= crate::recommend::TOKEN_DOUBLER_CEILING
    }

    /// A cast of multiplier `card` whose `copies` resolve as tokens (CR
    /// 707.10f), then copied again by an end-step token copier: The Sixth
    /// Doctor copied Adrix and Nev twice, and Octomancer's "copy target token
    /// that entered this turn" had only those to pick, 3 -> 11 doublings
    /// (`--a dflt` 5 seats 32134 game 187).
    pub(crate) fn multiplier_cast_copies_run_away(&self, seat: usize, card: &CardInstance, copies: i64) -> bool {
        let w = i64::from(Self::token_multiplier_weight(card));
        if w == 0 || copies <= 0 {
            return false;
        }
        let ceiling = i64::from(crate::recommend::TOKEN_DOUBLER_CEILING);
        let after = i64::from(self.token_doubling_equivalents(seat)) + w * (1 + copies);
        let end_step_copier = self.battlefield.iter().any(|c| {
            c.controller == seat
                && c.definition.triggered_abilities.iter().any(|t| {
                    t.event.kind == crate::card::EventKind::StepBegins(crate::game::TurnStep::End)
                        && t.effect.any_nested(&|e| matches!(e, Effect::CreateTokenCopyOf { .. }))
                })
        });
        // CR 714.2 — each "copy target token you control" chapter still to come
        // on `seat`'s Sagas is one more copier pass: an Adrix and Nev copied by
        // The Sixth Doctor with City of Death at III was the only non-Saga token
        // its chapters could take, 80 -> 1,025 (8 seats 32254 game 522).
        let chapters: usize = self
            .battlefield
            .iter()
            .filter(|c| c.controller == seat)
            .map(|c| {
                let lore = c.counter_count(crate::card::CounterType::Lore);
                c.definition
                    .saga_chapters
                    .iter()
                    .filter(|(n, e)| *n > lore && e.any_nested(&|e| matches!(e, Effect::CreateTokenCopyOf { .. })))
                    .count()
            })
            .sum();
        let mut d = after;
        for _ in 0..chapters + usize::from(end_step_copier) {
            if d >= ceiling {
                break;
            }
            d += (1i64 << d.clamp(0, 30)) * w;
        }
        d >= ceiling
    }

    /// Doublings `seat`'s token copies of a multiplier already on the stack
    /// add as they resolve: Cackling Counterpart and Quasiduplicate on an
    /// Exalted Sunborn each priced 2 + 4 alone and resolved to 70 (4 seats 32132 game 763).
    pub(crate) fn pending_doubler_copy_doublings(&self, seat: usize) -> u32 {
        let cap = crate::recommend::TOKEN_DOUBLER_CEILING;
        let base = self.token_doubling_equivalents(seat);
        let mut e = base;
        for item in self.stack.iter() {
            let (ctrl, target, effect) = match item {
                crate::game::StackItem::Spell { card, caster, target, .. } => (*caster, target, &card.definition.effect),
                crate::game::StackItem::Trigger { controller, target, effect, .. } => (*controller, target, &**effect),
            };
            let Some(crate::game::Target::Permanent(t)) = target else { continue };
            if ctrl != seat || !effect.any_nested(&|e| matches!(e, Effect::CreateTokenCopyOf { .. })) {
                continue;
            }
            let w = self.battlefield_find(*t).map_or(0, Self::token_multiplier_weight);
            if w > 0 {
                e = e.saturating_add(1u32.checked_shl(e.min(cap)).unwrap_or(u32::MAX).saturating_mul(w));
            }
            if e >= cap {
                break;
            }
        }
        e - base
    }

    /// Populate (CR 701.36) copying token `id` for `p` runs away: a doubler
    /// past the ceiling (Elda's Exalted Sunborn under Growing Ranks: 766, seed
    /// 99300254), a populating token with a ceiling's worth out (Nesting
    /// Dovehawk: seed 922560), or a token copier.
    pub(crate) fn populate_copy_runs_away(&self, p: usize, id: CardId) -> bool {
        let Some(c) = self.battlefield_find(id) else { return false };
        let w = Self::token_multiplier_weight(c);
        if w > 0 {
            let made = self.scaled_token_count(p, 1, true);
            return self.token_doubling_equivalents(p).saturating_add(made.saturating_mul(w))
                >= crate::recommend::TOKEN_DOUBLER_CEILING;
        }
        let populates = c.definition.triggered_abilities.iter().any(|t| t.effect.any_nested(&|e| matches!(e, Effect::Populate { .. })));
        (populates
            && self.battlefield.iter().filter(|o| o.controller == p && o.definition.name == c.definition.name).count()
                >= crate::recommend::TOKEN_DOUBLER_CEILING as usize)
            || self.token_copier_copy_runs_away(p, c)
    }
}

impl GameState {
    /// A "whenever another nontoken creature you control enters, create a
    /// token that's a copy of it" trigger (Preston, the Vanisher).
    pub(crate) fn copies_entering_creatures(t: &crate::card::TriggeredAbility) -> bool {
        t.event.kind == crate::card::EventKind::EntersBattlefield
            && matches!(t.event.scope, crate::card::EventScope::AnotherOfYours | crate::card::EventScope::YourControl)
            && t.effect.any_nested(&|e| matches!(e, Effect::CreateTokenCopyOf { source: Selector::TriggerSource, .. }))
    }

    /// `e` exiles something and returns it to the battlefield — a blink
    /// variant, or an exile then a move onto the battlefield (Felidar
    /// Guardian). An upper bound: the gates below also need a doubler target.
    pub fn effect_blinks(e: &Effect) -> bool {
        e.any_nested(&|e| {
            matches!(
                e,
                Effect::ExileAndReturnToOwner { .. }
                    | Effect::ExileAndReturnUnderYourControl { .. }
                    | Effect::ExileReturnAtYourNextUpkeep { .. }
                    | Effect::ExileReturnNextEndStep { .. }
                    | Effect::ExileReturnToOwnerNextEndStep { .. }
                    | Effect::ExileReturnAtOwnersNextEndStep { .. }
            )
        }) || e.any_nested(&|e| matches!(e, Effect::Exile { .. }))
            && e.any_nested(&|e| matches!(e, Effect::Move { to: crate::effect::ZoneDest::Battlefield { .. }, .. }))
    }

    /// A blink of `seat`'s nontoken doubler `id` under its entering-copy
    /// triggers (CR 707.2): each fire copies the doubler under the doublings
    /// the earlier fires made. Semester's End on Exalted Sunborn under Preston
    /// and Delney made 1 + 2 + 8 = 11 Sunborns, then 901 Inspiring Overseers
    /// (6 seats 32101 game 815). Any nontoken creature runs away once its
    /// copies' entry triggers would flood the stack ([`Self::copy_entry_triggers`]).
    pub(crate) fn blink_copy_runs_away(&self, seat: usize, id: CardId) -> bool {
        self.blinks_copy_runs_away(seat, id, 1)
    }

    /// [`Self::blink_copy_runs_away`] over `blinks` blinks of one resolution:
    /// every entry's copy triggers wait for the resolution to end, so each
    /// pass sees the same board (Another Round X 7 under Preston, 32742 8s g2389).
    pub(crate) fn blinks_copy_runs_away(&self, seat: usize, id: CardId, blinks: u32) -> bool {
        let Some(c) = self.battlefield_find(id).filter(|c| !c.is_token && c.controller == seat) else { return false };
        // No entering copier, no fires: the common board leaves here.
        if !self.battlefield.iter().any(|o| {
            o.controller == seat && o.id != c.id && o.definition.triggered_abilities.iter().any(Self::copies_entering_creatures)
        }) {
            return false;
        }
        let fires = self.entering_copier_fires(seat, c).saturating_mul(blinks.max(1));
        if fires > 0 && self.copy_entry_triggers(seat, c, fires) > (crate::recommend::MAX_STACK_ITEMS / 2) as u64 {
            return true;
        }
        let w = Self::token_multiplier_weight(c);
        if w == 0 {
            return self.trigger_doubler_blink_runs_away(seat, c, fires);
        }
        let mut d = self.token_doubling_equivalents(seat);
        for _ in 0..fires {
            d = d.saturating_add(1u32.checked_shl(d).unwrap_or(u32::MAX).saturating_mul(w));
            if d >= crate::recommend::TOKEN_DOUBLER_CEILING {
                return true;
            }
        }
        false
    }

    /// CR 603.2d — triggers `copies` token copies of `c` put on the stack as
    /// they enter under `seat`: each copy's own "when this enters" and each of
    /// `seat`'s "whenever a creature enters" listeners, every one under the
    /// entry's doublers. Preston beside 95 Starfield Vocalist copies made 96
    /// Knights of the White Orchid a blink, ~9,000 Plains searches (7 seats
    /// 32792 game 51, action cap).
    fn copy_entry_triggers(&self, seat: usize, c: &CardInstance, copies: u32) -> u64 {
        use crate::card::{EventKind, EventScope};
        let etb = |t: &&crate::card::TriggeredAbility| t.event.kind == EventKind::EntersBattlefield;
        let own = c.definition.triggered_abilities.iter().filter(etb).filter(|t| t.event.scope == EventScope::SelfSource).count();
        let heard = self
            .battlefield
            .iter()
            .filter(|o| o.controller == seat)
            .flat_map(|o| o.definition.triggered_abilities.iter())
            .filter(etb)
            .filter(|t| matches!(t.event.scope, EventScope::YourControl | EventScope::AnotherOfYours | EventScope::AnyPlayer))
            .count();
        let fires = self.entering_etb_fires(seat, c).max(1) as u64;
        u64::from(copies).saturating_mul((own + heard) as u64).saturating_mul(fires)
    }

    /// CR 603.2d / 707.2 — a blink of entry-trigger doubler `c` (Starfield
    /// Vocalist) whose entering copier fires `fires` times: every copy is another doubler,
    /// and each doubler fires the copier again, so the copies compound blink
    /// over blink (95 Vocalists under Preston and Displacer Kitten, 7 seats
    /// 32792 game 51). Runs away once the doublers reach
    /// [`crate::recommend::TOKEN_DOUBLER_CEILING`], as a token copy's does.
    fn trigger_doubler_blink_runs_away(&self, seat: usize, c: &CardInstance, fires: u32) -> bool {
        if fires == 0 || !self.doubles_triggers(c) {
            return false;
        }
        let doublers = self.battlefield.iter().filter(|o| o.controller == seat && self.doubles_triggers(o)).count() as u32;
        let made = self.scaled_token_count(seat, fires, self.computed_is_creature(c));
        doublers.saturating_add(made) >= crate::recommend::TOKEN_DOUBLER_CEILING
    }

    /// True when a nontoken doubler `seat` owns waits in exile for a delayed
    /// return to the battlefield (a flicker's "return it at the beginning of
    /// the next end step", CR 603.7): it re-enters uncast, under whatever
    /// entering-copy triggers are out by then (CR 707.2).
    pub(crate) fn doubler_awaits_return(&self, seat: usize) -> bool {
        let doubles = |id: &CardId| {
            self.exile.iter().any(|c| c.id == *id && c.owner == seat && !c.is_token && Self::token_multiplier_weight(c) > 0)
        };
        self.delayed_triggers.iter().any(|d| {
            let named = matches!(&d.target, Some(super::types::Target::Permanent(id)) if doubles(id));
            d.effect.any_nested(&|e| match e {
                Effect::Move { what, to: crate::effect::ZoneDest::Battlefield { .. } } => {
                    named
                        || matches!(what, Selector::MatchingAmong { inner, .. }
                            if matches!(&**inner, Selector::ExactObjects(ids) if ids.iter().any(doubles)))
                }
                _ => false,
            })
        })
    }

    /// How many entering-copy triggers (Preston, the Vanisher) fire for
    /// `seat` as its nontoken creature `c` enters, `c`'s own excluded.
    fn entering_copier_fires(&self, seat: usize, c: &CardInstance) -> u32 {
        use crate::effect::StaticEffect as S;
        // CR 603.2d — an entering-keyed doubler (Panharmonicon) fires each
        // copier again; a source-keyed one (Delney) is per copier below.
        let mut etb_extra = 0u32;
        for o in self.battlefield.iter() {
            for sa in self.live_statics(o).iter() {
                // Elesh Norn, Mother of Machines: one more fire of yours, none
                // under an opponent's (The Mind Stone's blink of an Exalted
                // Sunborn read one Preston fire, 2 -> 6 doublings, and was two:
                // 1,025 permanents, 7 seats 32325 game 187).
                if matches!(sa.effect, S::EtbTriggerSpotlight) {
                    if !self.same_team(o.controller, seat) {
                        return 0;
                    }
                    if o.controller == seat {
                        etb_extra += 1;
                    }
                    continue;
                }
                if o.controller != seat {
                    continue;
                }
                if let S::DoubleControllerEtbTriggers { entering } = &sa.effect
                    && (matches!(entering, crate::card::SelectionRequirement::Any)
                        || self.evaluate_requirement_on_card(entering, c, seat))
                {
                    etb_extra += 1;
                }
            }
        }
        self
            .battlefield
            .iter()
            .filter(|o| o.controller == seat && o.id != c.id)
            .map(|o| {
                let n = o.definition.triggered_abilities.iter().filter(|t| Self::copies_entering_creatures(t)).count() as u32;
                if n == 0 {
                    return 0;
                }
                n * (1 + etb_extra + crate::game::actions::ally_trigger_extra_fires(self, seat, o.id) as u32)
            })
            .sum()
    }

    /// Token copies `seat`'s entering-copy triggers mint as the nontoken
    /// creature card `c` enters (not cast): Emeria's upkeep return of Priest of
    /// Ancient Lore under Preston and eleven Exalted Sunborns minted 977 (6
    /// seats 32155 game 2521).
    pub(crate) fn entering_copy_mint(&self, seat: usize, c: &CardInstance) -> i64 {
        if c.is_token
            || !c.definition.is_creature()
            || !self.battlefield.iter().any(|o| {
                o.controller == seat && o.definition.triggered_abilities.iter().any(Self::copies_entering_creatures)
            })
        {
            return 0;
        }
        let n = self.entering_copier_fires(seat, c);
        let w = i64::from(Self::token_multiplier_weight(c));
        if n == 0 || w == 0 {
            return i64::from(n).saturating_mul(i64::from(self.scaled_token_count(seat, 1, true)));
        }
        // CR 614.13 — each copy of a doubler doubles the next fire's copies:
        // The Mind Stone's blink of a nontoken Exalted Sunborn under Preston
        // and Elesh Norn, Mother of Machines went 62 -> 1,025 permanents (7
        // seats 32325 game 187).
        let cap = crate::recommend::MAX_BATTLEFIELD as i64 + 1;
        let ceiling = i64::from(crate::recommend::TOKEN_DOUBLER_CEILING);
        let (mut doublings, mut extra, mut total) = (i64::from(self.token_doubling_equivalents(seat)), 0u32, 0i64);
        for _ in 0..n {
            let made = (i64::from(self.scaled_token_count(seat, 1, true)) << extra.min(16)).min(cap);
            doublings = doublings.saturating_add(made.saturating_mul(w));
            if doublings >= ceiling {
                return cap;
            }
            extra = extra.saturating_add(u32::try_from(made.saturating_mul(w)).unwrap_or(u32::MAX));
            total = total.saturating_add(made);
        }
        total
    }
}

impl GameState {
    /// How many times a "when this enters" trigger of `card` (not yet on the
    /// battlefield) fires for `seat` (CR 603.2d): one, plus each doubler
    /// `seat` controls that matches it (Panharmonicon, Delney); 0 under an
    /// opponent's Elesh Norn. Hare Apparent under both made three Rabbit
    /// batches a cast, priced as one (8 seats 32070 game 617).
    pub(crate) fn entering_etb_fires(&self, seat: usize, card: &CardInstance) -> i64 {
        use crate::effect::StaticEffect as S;
        let def = &card.definition;
        let legendary_creature = def.is_creature() && def.supertypes.contains(&crate::card::Supertype::Legendary);
        let mut fires = 1i64;
        for c in self.battlefield.iter() {
            for sa in self.live_statics(c).iter() {
                if matches!(sa.effect, S::EtbTriggerSpotlight) {
                    if c.controller != seat {
                        return 0;
                    }
                    fires += 1;
                    continue;
                }
                if c.controller != seat {
                    continue;
                }
                let hit = match &sa.effect {
                    S::DoubleControllerEtbTriggers { entering: crate::card::SelectionRequirement::Any } => true,
                    S::DoubleControllerEtbTriggers { entering: f } | S::DoubleControllerTriggersMatching { filter: f, .. } => {
                        self.evaluate_requirement_on_card(f, card, seat)
                    }
                    S::DoubleControllerAllyTriggers => def.subtypes.creature_types.contains(&crate::card::CreatureType::Ally),
                    S::DoubleControllerTriggersOfType { types, .. } => {
                        types.iter().any(|t| def.subtypes.creature_types.contains(t))
                    }
                    S::DoubleControllerLegendaryCreatureTriggers => legendary_creature,
                    S::DoubleControllerPermanentTriggers => true,
                    _ => false,
                };
                fires += i64::from(hit);
            }
        }
        fires
    }
}

impl GameState {
    /// A token copy of trigger doubler `c` for `seat` (CR 603.2d: each one
    /// adds a fire to every trigger it doubles, a cast-target copier's too):
    /// Vesuvan Duplimancy on Veyran, Voice of Duality made n + 1 Veyrans a
    /// cast — 63 of them, 4,095 pumps on the stack (2 seats 32211 game 670).
    pub(super) fn trigger_doubler_copy_runs_away(&self, seat: usize, c: &CardInstance) -> bool {
        if !self.doubles_triggers(c) {
            return false;
        }
        let doublers = self.battlefield.iter().filter(|o| o.controller == seat && self.doubles_triggers(o)).count() as u32;
        let made = self.scaled_token_count(seat, 1, self.computed_is_creature(c));
        doublers.saturating_add(made) >= crate::recommend::TOKEN_DOUBLER_CEILING
    }

    /// A token copy of extra-upkeep granter `c` (Paradox Haze) while `seat`
    /// has an upkeep token copier (CR 500.9 / 603.2): each copy adds an upkeep,
    /// so a fire the copier may spend on it again — 883 Hazes under
    /// Extravagant Replication (debug sweep 32317 seed 3235348).
    pub(super) fn upkeep_grant_copy_runs_away(&self, seat: usize, c: &CardInstance) -> bool {
        use crate::card::EventKind;
        use crate::game::TurnStep;
        let grants = c
            .definition
            .triggered_abilities
            .iter()
            .any(|t| t.effect.any_nested(&|e| matches!(e, Effect::AdditionalUpkeepStep { .. })));
        grants
            && self.battlefield.iter().any(|o| {
                o.controller == seat
                    && o.definition.triggered_abilities.iter().any(|t| {
                        matches!(t.event.kind, EventKind::StepBegins(TurnStep::Upkeep))
                            && t.effect.any_nested(&|e| matches!(e, Effect::CreateTokenCopyOf { .. }))
                    })
            })
    }

    /// `c` makes its controller's triggers fire again (Panharmonicon,
    /// Gandalf the White, Delney, Veyran, Drivnod).
    fn doubles_triggers(&self, c: &CardInstance) -> bool {
        use crate::effect::StaticEffect as S;
        self.live_statics(c).iter().any(|sa| {
            matches!(
                sa.effect,
                S::DoubleControllerEtbTriggers { .. }
                    | S::DoubleControllerTriggersMatching { .. }
                    | S::DoubleControllerAllyTriggers
                    | S::DoubleControllerTriggersOfType { .. }
                    | S::DoubleControllerLegendaryCreatureTriggers
                    | S::DoubleControllerPermanentTriggers
                    | S::DoubleYourInstantSorceryCastTriggers
                    | S::DoubleControllerDeathTriggers
                    | S::DoubleControllerLeaveTriggers { .. }
            )
        })
    }

    /// The engine's pick for "any number of tokens; copy each" (CR 614.13):
    /// drops a copy that compounds — a token multiplier, or a trigger doubler
    /// or spell copier whose copies take `seat` to the doubler ceiling — and stops adding
    /// copies (with their ETB mints) past the board gate.
    pub(crate) fn trim_any_number_token_copies(
        &self,
        seat: usize,
        source: Option<CardId>,
        mut picks: Vec<crate::game::effects::EntityRef>,
    ) -> Vec<crate::game::effects::EntityRef> {
        let _memo = crate::game::token_scale_memo::Scope::open(self);
        let ceiling = crate::recommend::TOKEN_DOUBLER_CEILING as i64;
        let doublers = self.battlefield.iter().filter(|o| o.controller == seat && self.doubles_triggers(o)).count() as i64;
        let mut room = crate::recommend::BOARD_GATE as i64 - self.battlefield.len() as i64;
        picks.retain(|e| {
            let Some(c) = e.as_card_id().and_then(|id| self.battlefield_find(id)) else { return true };
            if self.token_copy_compounds(seat, source, c.id) {
                return false;
            }
            let made = i64::from(self.scaled_token_count(seat, 1, self.computed_is_creature(c)));
            if self.doubles_triggers(c) && doublers + made >= ceiling {
                return false;
            }
            // A spell copier's copies copy every later cast (The Sixth Doctor).
            if Self::copies_spells_cast(c) {
                let same = self.battlefield.iter().filter(|o| o.controller == seat && o.definition.name == c.definition.name);
                if same.count() as i64 + made >= ceiling {
                    return false;
                }
            }
            let cost = made.saturating_add(made.saturating_mul(self.entering_mint_estimate(c, seat, 0)));
            if cost > room {
                return false;
            }
            room -= cost;
            true
        });
        picks
    }
}

impl GameState {
    /// A "whenever you cast …, copy it" trigger (The Sixth Doctor).
    fn copies_spells_cast(c: &CardInstance) -> bool {
        c.definition.triggered_abilities.iter().any(|t| {
            t.event.kind == crate::card::EventKind::SpellCast
                && t.effect.any_nested(&|e| {
                    matches!(
                        e,
                        Effect::CopySpell { what: Selector::TriggerSource, .. }
                            | Effect::CopySpellMayChooseTargets { what: Selector::TriggerSource, .. }
                            | Effect::CopySpellWithRiders { what: Selector::TriggerSource, .. }
                            | Effect::CopySpellNonLegendary { what: Selector::TriggerSource }
                    )
                })
        })
    }

    /// CR 707.10 — `seat`'s cast triggers copying permanent spell `card`
    /// compound: copies of a token doubler past the ceiling, or of a
    /// multiplier, trigger doubler or spell copier that take its count there.
    /// Two Sixth Doctors copied Adrix and Nev, then a Doctor recast from the
    /// command zone, to 146 Doctors (7 seats 32120 game 632).
    pub(crate) fn cast_copies_compound(&self, seat: usize, card: &CardInstance) -> bool {
        if !card.definition.is_permanent() {
            return false;
        }
        let w = i64::from(Self::token_multiplier_weight(card));
        if w == 0 && !Self::copies_spells_cast(card) && !Self::copies_own_tokens(card) && !self.doubles_triggers(card) {
            return false;
        }
        let copies = self.cast_copy_estimate(seat, card);
        if copies == 0 {
            return false;
        }
        let ceiling = i64::from(crate::recommend::TOKEN_DOUBLER_CEILING);
        if w > 0 {
            return i64::from(self.token_doubling_equivalents(seat)) + (copies + 1) * w >= ceiling;
        }
        let same = self.battlefield.iter().filter(|o| o.controller == seat && o.definition.name == card.definition.name).count();
        same as i64 + copies + 1 >= ceiling
    }
}

impl GameState {
    /// Tokens `card`'s "when this enters" mints add for the permanent spells
    /// `above` it on the stack, which resolve first: a count of matching
    /// permanents you control (Hare Apparent's "other creatures named Hare
    /// Apparent") grows by each. Thrumming Stone stacked ~25 Hares, each priced
    /// against the board alone, to 949 Rabbits (3 seats 32161 game 1550).
    pub(crate) fn stacked_permanent_count_mint(
        &self,
        card: &CardInstance,
        caster: usize,
        above: &[crate::game::StackItem],
    ) -> i64 {
        use crate::card::SelectionRequirement as R;
        use crate::effect::{PlayerRef, Value};
        use crate::game::StackItem;
        if !card.definition.is_permanent() {
            return 0;
        }
        let mut peers = above.iter().filter_map(|si| match si {
            StackItem::Spell { card: c, caster: cc, .. } if *cc == caster && c.definition.is_permanent() => Some(c),
            _ => None,
        });
        if peers.next().is_none() {
            return 0;
        }
        // Each peer is another permanent you'll control; the caster check
        // already stands in for "you control" and "other than this".
        fn strip(r: &R) -> R {
            match r {
                R::OtherThanSource | R::ControlledByYou => R::Any,
                R::And(a, b) => R::And(std::sync::Arc::new(strip(a)), std::sync::Arc::new(strip(b))),
                _ => r.clone(),
            }
        }
        let total = std::cell::Cell::new(0i64);
        for t in card.definition.triggered_abilities.iter().filter(|t| {
            t.event.kind == crate::card::EventKind::EntersBattlefield
                && t.event.scope == crate::card::EventScope::SelfSource
        }) {
            t.effect.any_nested(&|e| {
                if let Effect::CreateToken {
                    who: PlayerRef::You,
                    count: Value::CountMatching { sel, filter },
                    definition,
                } = e
                    && let Selector::EachPermanent(req) = &**sel
                {
                    let (req, filter) = (strip(req), strip(filter));
                    let k = above
                        .iter()
                        .filter(|si| match si {
                            StackItem::Spell { card: c, caster: cc, .. } => {
                                *cc == caster
                                    && c.definition.is_permanent()
                                    && self.evaluate_requirement_on_card(&req, c, caster)
                                    && self.evaluate_requirement_on_card(&filter, c, caster)
                            }
                            _ => false,
                        })
                        .count() as u32;
                    if k > 0 {
                        let creature = definition.card_types.contains(&crate::card::CardType::Creature);
                        let n = self.scaled_token_count(caster, k, creature);
                        total.set(total.get().saturating_add(self.token_replacement_estimate(caster, n, &definition.name)));
                    }
                }
                false
            });
        }
        match total.get() {
            0 => 0,
            t => t.saturating_mul(self.entering_etb_fires(caster, card)),
        }
    }
}

#[cfg(test)]
mod tests {
    /// CR 603.2d — each Veyran, Voice of Duality adds a fire to Vesuvan
    /// Duplimancy's copy trigger, so copying Veyran compounds: past the ceiling
    /// a copy of it is a runaway (2 seats 32211 game 670: 63 Veyrans).
    #[test]
    fn a_token_copy_of_a_trigger_doubler_runs_away_at_the_ceiling() {
        let mut g = crate::game::multi_player_game(2);
        let veyran = g.add_card_to_battlefield(0, crate::catalog::veyran_voice_of_duality());
        assert!(!g.token_copy_is_runaway_doubler(0, veyran), "one Veyran");
        for _ in 0..8 {
            g.add_card_to_battlefield(0, crate::catalog::veyran_voice_of_duality());
        }
        assert!(g.token_copy_is_runaway_doubler(0, veyran), "nine Veyrans and a tenth");
        let bear = g.add_card_to_battlefield(0, crate::catalog::grizzly_bears());
        assert!(!g.token_copy_is_runaway_doubler(0, bear));
    }

    /// CR 500.9 / 603.2 — a copy of Paradox Haze adds an upkeep, and so a
    /// fire of Extravagant Replication that copies it again: it ranks last
    /// (debug sweep 32317 seed 3235348, 883 Hazes at the turn cap).
    #[test]
    fn a_copy_of_an_extra_upkeep_granter_compounds_under_an_upkeep_copier() {
        let mut g = crate::game::multi_player_game(2);
        let haze = g.add_card_to_battlefield(0, crate::catalog::paradox_haze());
        assert!(!g.token_copy_is_runaway_doubler(0, haze), "no copier");
        g.add_card_to_battlefield(0, crate::catalog::extravagant_replication());
        assert!(g.token_copy_is_runaway_doubler(0, haze));
        assert!(!g.token_copy_is_runaway_doubler(1, haze), "the copier is seat 0's");
    }
}
