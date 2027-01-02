use super::*;
use crate::card::{Keyword, Supertype};
use crate::decision::{AmountKind, Decision, DecisionAnswer, OptionalKind};
use crate::effect::{Effect, EventKind, EventScope};
use crate::game::types::{DelayedKind, DelayedTrigger};

/// CR 704.5j's same-name groups for one sweep, keyed `(controller, name)` in
/// insertion order — see `check_state_based_actions_into`'s legend block for
/// why this is an association list and not a `HashMap`.
type LegendGroups<'a> = SmallVec<[(usize, &'a str, SmallVec<[CardId; 2]>); 4]>;

/// A collected self-death trigger: source, effect, controller, intervening
/// filter, and whether it is a death ("dies" / "put into a graveyard") rather
/// than a leaves-the-battlefield trigger — the half a replaced death drops.
type DeathTrigger = (CardId, Effect, usize, Option<crate::card::Predicate>, bool);

/// `CRAB_SBA_CENSUS` — the state-based-action re-sweep census: counts how
/// many SBA sweeps see a state the previous sweep on this thread already saw
/// (PERF `(-88)`'s open half). Off unless the variable is set; one
/// `OnceLock`-backed atomic load when it is. See
/// [`GameState::sba_census_tick`] for the fingerprint and why the count is a
/// lower bound.
///
/// Answered no (pass 97, at `ec5dc3a9`): 17.8-19.0 % of sweeps repeat, but
/// a skip would save only a cheap no-op sweep while proving "unchanged"
/// needs a whole-board walk on every sweep. Kept as an instrument, not a lead.
pub mod sba_census {
    use std::cell::Cell;
    use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

    pub static SWEEPS: AtomicU64 = AtomicU64::new(0);
    pub static REPEATS: AtomicU64 = AtomicU64::new(0);
    /// PERF `(-128)`: sweeps that followed **no `&mut` reach at the
    /// battlefield** since the previous sweep — the population a dirty-bit
    /// gate could serve, against `REPEATS`' ceiling of sweeps whose board is
    /// genuinely unchanged. Needs the `trig-census` feature for the counter
    /// (`zone::BATTLEFIELD_REACHES`); zero without it.
    pub static NO_REACH: AtomicU64 = AtomicU64::new(0);

    thread_local! {
        static PREV: Cell<u64> = const { Cell::new(u64::MAX) };
        static PREV_REACHES: Cell<u64> = const { Cell::new(u64::MAX) };
    }

    pub fn on() -> bool {
        static LEVEL: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        *LEVEL.get_or_init(|| match std::env::var("CRAB_SBA_CENSUS") {
            Ok(v) => !v.is_empty() && v != "0",
            _ => false,
        })
    }

    pub(crate) fn tick(fingerprint: u64) {
        SWEEPS.fetch_add(1, Relaxed);
        if PREV.with(|p| p.replace(fingerprint)) == fingerprint {
            REPEATS.fetch_add(1, Relaxed);
        }
        #[cfg(feature = "trig-census")]
        {
            let now = crate::zone::BATTLEFIELD_REACHES.load(Relaxed);
            if PREV_REACHES.with(|p| p.replace(now)) == now {
                NO_REACH.fetch_add(1, Relaxed);
            }
        }
    }

    /// `(sweeps, repeats, no_reach)` for a caller that wants to print.
    pub fn snapshot() -> (u64, u64, u64) {
        (SWEEPS.load(Relaxed), REPEATS.load(Relaxed), NO_REACH.load(Relaxed))
    }

    /// PERF `(-306)`: how often the zone's packed board fold is still valid
    /// when `sba_board_scan` asks. Unlike `NO_REACH` above this counts *this
    /// board's* writes, not the process's, so a probe clone's mutation does
    /// not invalidate the parent's answer. Compile-time gated so the shipped
    /// binary carries neither counter.
    pub static FOLD_ASKS: AtomicU64 = AtomicU64::new(0);
    pub static FOLD_HITS: AtomicU64 = AtomicU64::new(0);

    #[cfg(feature = "trig-census")]
    #[inline]
    pub(crate) fn tick_fold(hit: bool) {
        FOLD_ASKS.fetch_add(1, Relaxed);
        FOLD_HITS.fetch_add(hit as u64, Relaxed);
    }

    #[cfg(not(feature = "trig-census"))]
    #[inline(always)]
    pub(crate) fn tick_fold(_hit: bool) {}

    /// `(asks, hits)` for the board fold.
    pub fn fold_snapshot() -> (u64, u64) {
        (FOLD_ASKS.load(Relaxed), FOLD_HITS.load(Relaxed))
    }
}

/// How much of the board the CR 704.5f/g/h death sweep has to compute layers
/// for — see [`GameState::death_sweep_scope`].
enum DeathSweep {
    /// Nothing on this board can die; skip the layer pass entirely.
    Skip,
    /// A board-global condition (Zilortha, a live layer-7 reduction) puts every
    /// creature in reach, so the whole creature board is computed.
    WholeBoard,
    /// Only these can die, so only these are computed. Non-empty.
    Only(SmallVec<[CardId; 4]>),
}

/// Presence flags for the rare state-based actions, taken in one battlefield
/// pass by [`GameState::sba_board_scan`]. See that method for the contract.
#[derive(Debug, Default, Clone, Copy)]
struct SbaBoardScan {
    flip_keyword: bool,
    flip_predicate: bool,
    state_trigger: bool,
    steal_penalty: bool,
    no_other: bool,
    persist_undying: bool,
    pm_both: bool,
    max_counters: bool,
    /// Permanents whose current definition is printed Legendary. The legend
    /// rule needs two under one controller, so the leg is skipped below two
    /// unless a supertype grant is live (PERF `(-260)`).
    legendary_count: u32,
    supertype_grant: bool,
    legend_rule_off: bool,
    lethal_by_power: bool,
    static_grant: bool,
    world: bool,
    saga: bool,
    planeswalker: bool,
    battle: bool,
    bestowed: bool,
    aura: bool,
    role: bool,
    start_engines: bool,
    equipment_attached: bool,
    other_attached: bool,
    soulbond: bool,
    shapeshifter: bool,
    sculptor: bool,
    sector_set: bool,
}

/// Where the four instance-only flags and the legendary count sit in
/// [`GameState::sba_board_walk`]'s packed word. `sba_bits` occupies 8..29, so
/// the low 32 are the mask's and these start above it.
/// Bit 30 is free in the low word (`sba_bits` stop at 29) and is not a memo
/// bit: a `GrantStaticAbility` source, read off the statics in the walk.
const SBA_STATIC_GRANT: u32 = 30;
/// A permanent that is neither a printed Aura nor a printed Equipment is
/// attached to something (an artifact a static made an Equipment).
const SBA_OTHER_ATTACHED: u32 = 31;
const SBA_BESTOWED: u32 = 32;
const SBA_SOULBOND: u32 = 33;
const SBA_SECTOR_SET: u32 = 34;
const SBA_PM_BOTH: u32 = 35;
/// A permanent dealt deathtouch damage since the last check.
const SBA_DEATHTOUCHED: u32 = 36;
const SBA_LEGENDARY_COUNT: u32 = 37;

/// How a CR 514 cleanup round ended, telling the caller how to continue.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CleanupOutcome {
    /// Suspended on a `wants_ui` discard-down decision (CR 514.1);
    /// `submit_decision` resumes via `finish_cleanup`.
    Suspended,
    /// The cleanup actions fired triggers or SBAs acted — players receive
    /// priority in the cleanup step (CR 514.3a); when they all pass with an
    /// empty stack another cleanup round runs.
    PriorityGranted,
    /// Nothing happened: no priority window (CR 514.3), the turn is over and
    /// `end_turn` already ran — advance to the next turn's untap.
    TurnOver,
}

/// CR 122.1d — one stun counter comes off in place of the untap.
fn stun_shed(card: &mut crate::card::CardInstance) -> GameEvent {
    card.remove_counters(crate::card::CounterType::Stun, 1);
    GameEvent::CounterRemoved { card_id: card.id, counter_type: crate::card::CounterType::Stun, count: 1 }
}

impl GameState {
    /// CR 700.2b — "The controller of a modal triggered ability chooses
    /// the mode(s) as part of putting that ability on the stack."
    ///
    /// Finds the governing `Effect::ChooseMode` (descending `If` /
    /// `HauntCreature`) and asks the controller via the `Decider`. Returns
    /// `Some(idx)`, clamped to `modes.len() - 1`, for modal triggers and
    /// `None` for non-modal ones. `AutoDecider` picks mode 0;
    /// `ScriptedDecider::new([DecisionAnswer::Mode(idx)])` injects picks in
    /// tests (Prismari Apprentice).
    ///
    /// ⚠ `None` means `mode.unwrap_or(0)` downstream, so a modal this can't
    /// see resolves at mode 0 forever without asking. Nine cards shipped that
    /// way (Orzhov Pontiff, Merrow Reejerey's "tap or untap", Prophetic
    /// Titan's `If` branch...). A nested modal whose mode targets asks the
    /// decider synchronously, like the top-level path (the pick precedes
    /// target assignment). Gate: `nested_modals_are_all_reachable`.
    pub(crate) fn pick_trigger_mode(
        &mut self,
        effect: &Effect,
        source: CardId,
        controller: usize,
    ) -> Option<usize> {
        let top_level = matches!(effect, Effect::ChooseMode(_));
        let modes = match effect {
            Effect::ChooseMode(modes) => modes,
            // CR 603.7 — a modal buried behind a reflexive payment (Voltstorm
            // Angel's "pay {E}{E}. When you do, choose one …"), a haunt body,
            // or one branch of an `If`.
            _ => match Self::governing_modal(effect) {
                Some(modes) => modes,
                None => {
                    // A modal picked at resolution (Kobayashi Maru Scenario's
                    // "one that hasn't been chosen") still faces its dilemma
                    // as it goes on the stack (CR 700.2b).
                    if crate::game::effects::commander::effect_is_modal(effect) {
                        self.note_faced_dilemma(controller);
                    }
                    return None;
                }
            },
        };
        if modes.is_empty() {
            return None;
        }
        // CR 700.2b — choosing the mode as it goes on the stack (Elim Garak).
        self.note_faced_dilemma(controller);
        // Deferral hands the pick to resolution time. A targeting mode can
        // never defer — target slots are assigned at push time, before a
        // deferred pick exists — so those fall through to the synchronous
        // decider below, which is what the top-level path has always done.
        if modes.iter().all(|m| !m.requires_target()) {
            // Top level: only a `wants_ui` seat defers, picking through the
            // client modal (the synchronous decider would take mode 0 — Riot
            // creatures never hasty). A bot is asked here, keeping its answer
            // in the push-time trace. Nested: every seat defers, since the
            // enclosing wrappers must run before the mode is read.
            if !top_level || self.seat_prompts(controller) {
                return Some(crate::game::types::MODE_PICK_DEFERRED);
            }
        }
        let answer = self.decider.decide(&Decision::ChooseMode {
            source,
            num_modes: modes.len(),
            mode_texts: crate::game::mode_texts(modes),
        });
        if let DecisionAnswer::Mode(idx) = answer {
            let idx = idx.min(modes.len() - 1);
            let idx = self.legal_trigger_mode(modes, idx, source, controller);
            let idx = self.skip_fruitless_auto_mode(modes, idx, source, controller);
            return Some(self.decline_self_hostile_mode(modes, idx, source, controller));
        }
        None
    }

    /// CR 603.3c — a mode whose targets can't be chosen can't be chosen: a
    /// pick that needs a target with none legal falls to the first mode that
    /// can be (the pick itself when none can).
    pub(crate) fn legal_trigger_mode(&self, modes: &[Effect], idx: usize, source: CardId, controller: usize) -> usize {
        let can = |m: &Effect| self.trigger_mode_open(m, controller, source);
        if can(&modes[idx]) {
            return idx;
        }
        modes.iter().position(can).unwrap_or(idx)
    }

    /// The headless default (mode 0) for a mode that puts a card from hand
    /// when the hand holds none: the first other mode that can be chosen
    /// instead (Scaretiller with no land in hand returns one from the
    /// graveyard). A prompted or scripted seat's pick stands.
    ///
    /// `RF_PAYOFF` seats (bots) get the same screen on their own answers:
    /// Divining Duelist untapped an already-untapped creature 16 times.
    pub(crate) fn skip_fruitless_auto_mode(&self, modes: &[Effect], idx: usize, source: CardId, controller: usize) -> usize {
        let rf_payoff = self.players.get(controller).is_some_and(|p| p.rating_fixes & crate::server::bot::seat_fixes(crate::server::bot::RF_PAYOFF) != 0);
        if !rf_payoff && !matches!(self.decider.kind(), crate::decision::DeciderKind::Auto) {
            return idx;
        }
        let tap_timing = self.players[controller].tap_timing || rf_payoff;
        let targeted = |w: &crate::effect::Selector| {
            matches!(w, crate::effect::Selector::Target(_) | crate::effect::Selector::TargetFiltered { .. })
        };
        let fruitless = |m: &Effect| match m {
            Effect::PutFromHandOntoBattlefield { who: crate::effect::PlayerRef::You, filter, .. } => {
                !self.players[controller].hand.iter().any(|c| self.evaluate_requirement_on_card(filter, c, controller))
            }
            // An untargeted pick over nothing (Ghostly Dancers' "return an
            // enchantment card from your graveyard" beside its Room unlock).
            Effect::Move { what, .. } | Effect::UnlockRoomDoor { what } if !m.requires_target() => {
                let ctx = crate::game::effects::EffectContext::for_trigger(source, controller, None, 0);
                self.resolve_selector(what, &ctx).is_empty()
            }
            // A resolution-time pick (`choose_one_then`) over nothing.
            Effect::ChooseOneAmong { what, other, .. } | Effect::ChooseSomeAmong { what, other, .. }
                if matches!(**other, Effect::Noop) && !m.requires_target() =>
            {
                let ctx = crate::game::effects::EffectContext::for_trigger(source, controller, None, 0);
                self.resolve_selector(what, &ctx).is_empty()
            }
            // `Player::tap_timing`: a plain tap or untap of one target
            // creature (Divining Duelist's first two modes).
            Effect::Tap { what } if tap_timing && targeted(what) => {
                !self.plain_tap_can_matter(controller)
            }
            Effect::Untap { what, .. } if tap_timing && targeted(what) => {
                !self.battlefield.iter().any(|c| c.controller == controller && c.tapped && self.computed_is_creature(c))
            }
            _ => false,
        };
        if !fruitless(&modes[idx]) {
            return idx;
        }
        let can = |m: &Effect| {
            !fruitless(m)
                && (!m.requires_target() || self.trigger_mode_has_target(m, controller, source))
        };
        modes.iter().position(can).unwrap_or(idx)
    }

    /// Can tapping an opposing creature now change a combat before its
    /// controller untaps it? On an opponent's turn, yes: before their attack
    /// it can't attack, after it it can't block ours. On our own turn only
    /// before blockers are declared, and only with a creature that can be
    /// attacking by then.
    fn plain_tap_can_matter(&self, controller: usize) -> bool {
        use crate::game::types::TurnStep as S;
        if !self.on_active_team(controller) {
            return true;
        }
        match self.step {
            S::DeclareAttackers => self.battlefield.iter().any(|c| c.controller == controller && self.attack_for(c.id).is_some()),
            S::Untap | S::Upkeep | S::Draw | S::PreCombatMain | S::BeginCombat => self.battlefield.iter().any(|c| {
                c.controller == controller
                    && !c.tapped
                    && self.computed_is_creature(c)
                    && (!c.summoning_sick || c.has_keyword(&crate::card::Keyword::Haste))
            }),
            _ => false,
        }
    }

    /// "Choose up to one" (an empty `Noop` mode beside the real ones): a
    /// hostile targeted mode whose only target is the controller's own
    /// permanent is declined for the empty mode instead. Hullbreaker Horror
    /// with no opposing nonland permanent bounced its own controller's Sol
    /// Ring and Talisman on each recast — a mana-neutral loop to the action
    /// cap (pod seed 2103005, game 46).
    pub(crate) fn decline_self_hostile_mode(&self, modes: &[Effect], idx: usize, source: CardId, controller: usize) -> usize {
        let mode = &modes[idx];
        if !mode.requires_target() || mode.prefers_friendly_target() {
            return idx;
        }
        let own = |m: &Effect| {
            matches!(self.auto_target_for_trigger_xc(m, controller, &[source], 0, 0, source),
                Some(crate::game::types::Target::Permanent(id))
                    if self.battlefield_find(id).is_some_and(|c| c.controller == controller))
        };
        if let Some(empty) = modes.iter().position(|m| matches!(m, Effect::Noop)) {
            return if own(mode) { empty } else { idx };
        }
        // `RF_TRIGGER_MODE`: no empty mode, so any other mode that is
        // targetless, friendly, or finds a target that isn't ours.
        if self.players.get(controller).is_some_and(|p| p.rating_fixes & crate::server::bot::seat_fixes(crate::server::bot::RF_TRIGGER_MODE) != 0)
            && own(mode)
        {
            let ok = |m: &Effect| {
                !m.requires_target()
                    || m.prefers_friendly_target()
                    || (self.trigger_mode_has_target(m, controller, source) && !own(m))
            };
            // `RF_PAYOFF`: a targetless mode first (Divining Duelist's loot
            // over its untap, which was the first friendly mode and often
            // found nothing tapped), and never a fruitless one.
            if self.players[controller].rating_fixes & crate::server::bot::seat_fixes(crate::server::bot::RF_PAYOFF) != 0 {
                let alt = modes.iter().enumerate().position(|(i, m)| i != idx && !m.requires_target()).or_else(|| {
                    modes
                        .iter()
                        .enumerate()
                        .position(|(i, m)| i != idx && ok(m) && self.skip_fruitless_auto_mode(modes, i, source, controller) == i)
                });
                if let Some(i) = alt {
                    return i;
                }
            }
            return modes.iter().enumerate().position(|(i, m)| i != idx && ok(m)).unwrap_or(idx);
        }
        idx
    }

    /// CR 700.2a — pick a directly-pushed trigger's mode, then auto-target the
    /// picked mode (a targetless mode takes no target). A non-modal effect is
    /// `(None, auto_target_for_effect_avoiding(effect))`, as these sites were.
    pub(crate) fn trigger_mode_and_target(
        &mut self,
        effect: &Effect,
        controller: usize,
        source: Option<CardId>,
    ) -> (Option<usize>, Option<crate::game::types::Target>) {
        let mode = self.pick_trigger_mode(effect, source.unwrap_or(CardId(0)), controller);
        let view = effect.targeting_view(mode);
        let target = if !std::ptr::eq(view, effect) && !view.requires_target() {
            None
        } else if let Some(src) = source {
            // CR 702.16b — a pick protected from the source is passed over.
            let x = self.battlefield_find(src).map_or(0, |c| c.cast_x_value);
            self.auto_target_for_trigger_xc(view, controller, &[src], x, 0, src)
        } else {
            self.auto_target_for_effect_avoiding(view, controller, source)
        };
        (mode, target)
    }

    /// Unwrap reflexive-payment wrappers (`MayDo`/`MayPay*`/`PayEnergy*`) and
    /// the cost-capture wrappers the activation path adds
    /// (`WithSacrificedPt`/`WithTappedPower`) to find a nested `ChooseMode`.
    /// Only descends single-child bodies — a `Seq` or branching effect is left
    /// to its own resolution-time handling.
    pub(crate) fn governing_modal(effect: &Effect) -> Option<&Vec<Effect>> {
        match effect {
            Effect::ChooseMode(modes) => Some(modes),
            Effect::MayDo { body, .. }
            | Effect::PayEnergy { then: body, .. }
            | Effect::PayEnergyValue { then: body, .. }
            | Effect::WithSacrificedPt { body, .. }
            | Effect::WithTappedPower { body, .. }
            | Effect::WithTreasureManaSpent { body, .. }
            | Effect::WithCountersRemovedAsCost { body, .. }
            | Effect::WithTriggerBatch { body, .. }
            | Effect::WithPaidCosts { body, .. }
            | Effect::WithCastDiscards { body, .. }
            | Effect::WithRevealedForCost { body, .. }
            | Effect::WithDiscardedForCost { body, .. }
            | Effect::IfDiscardedForCost { then: body, .. }
            | Effect::ExileFaceDown { body }
            | Effect::MayPickFromHand { body }
            | Effect::CopiesAreColor { body, .. }
            | Effect::Investigate { body }
            // The wrappers a push carries a resolution's scratch under: the
            // pushed effect is `BindScratch { ChooseMode }` whenever the
            // resolution had anything to carry (`carry_into_reflexive`), and a
            // modal this walk cannot see resolves at mode 0 for ever.
            | Effect::BindScratch { body, .. }
            | Effect::BindTargetSlot { body, .. }
            | Effect::BindTargetObjects { body, .. }
            | Effect::WithX { body, .. }
            | Effect::OneSearch { body, .. } => Self::governing_modal(body),
            Effect::MayPay { body, .. } | Effect::MayPayValue { body, .. } | Effect::MayPayLife { body, .. } => {
                Self::governing_modal(body)
            }
            // A modal step inside a sequence still governs the whole
            // resolution's mode slot — Urza's Avenger's "-1/-1 and gains your
            // choice of …". The first modal step wins.
            Effect::Seq(steps) => steps.iter().find_map(Self::governing_modal),
            // A haunt body is a single-child wrapper like the ones above —
            // Orzhov Pontiff's "choose one" rides both its ETB and its haunt.
            Effect::HauntCreature { body, .. } => Self::governing_modal(body),
            // Only ONE branch of an `If` can run, and in every catalog card
            // with this shape only one carries the modal (the other is the
            // "choose both" / `Noop` half), so first-match is unambiguous.
            // The condition is evaluated at resolution, so a pick made for a
            // branch that does not run is simply never read.
            Effect::If { then, else_, .. } => {
                Self::governing_modal(then).or_else(|| Self::governing_modal(else_))
            }
            _ => None,
        }
    }
}

impl GameState {
    // ── Pass priority ─────────────────────────────────────────────────────────

    /// True when the next [`pass_priority`](Self::pass_priority) will take its
    /// early return (not everyone has passed: bump the counter, hand priority
    /// on). That branch is infallible and writes two integers, so
    /// `perform_action` skips its transaction checkpoint for it.
    pub(crate) fn pass_priority_is_trivial(&self) -> bool {
        self.priority.consecutive_passes + 1 < self.alive_count() && !self.defender_declares_first()
    }

    /// CR 509.1 — declaring blockers is the declare blockers step's
    /// turn-based action: it happens before anyone receives priority. Duels
    /// hand the step's first priority to the defender ([`advance_step`]),
    /// and while this holds the defender's pass is its declaration of no
    /// blocks. Previously the active player got priority first, so it could
    /// pump or cast into a board with no blocks yet (Undulating Witness's
    /// +1/-1 before the block: 25 Witnesses that would have lived died).
    /// A pod's defenders each have their turn to (`game/declare_first.rs`).
    pub(crate) fn defender_declares_first(&self) -> bool {
        if self.players.len() > 2 {
            return self.more_blocks_due() && self.block_declaration_due(self.priority.player_with_priority);
        }
        self.players.len() == 2
            && self.step == TurnStep::DeclareBlockers
            && !self.attacking.is_empty()
            && !self.blockers_declared
            && self.block_chooser().is_none()
            && !self.on_active_team(self.priority.player_with_priority)
            && self.may_declare_blocks(self.priority.player_with_priority)
    }

    /// CR 502.4 — leave the untap step, where no player receives priority.
    /// The seeded pass counts as everyone passing; but a trigger the step's
    /// phasing or day/night action put on the stack must wait for the upkeep
    /// (King of the Oathbreakers' phase-in Spirit resolved in the untap step),
    /// so a non-empty stack advances the step instead of resolving it.
    fn leave_untap_step(&mut self, ap: usize) -> Result<Vec<GameEvent>, GameError> {
        self.priority.player_with_priority = self.priority_recipient(ap);
        if !self.stack.is_empty() {
            self.priority.consecutive_passes = 0;
            let events = self.event_scratch.take();
            return self.advance_step(events);
        }
        self.priority.consecutive_passes = self.alive_count().saturating_sub(1);
        self.pass_priority()
    }

    pub fn pass_priority(&mut self) -> Result<Vec<GameEvent>, GameError> {
        if self.defender_declares_first() {
            if let Ok(events) = self.declare_blockers(Vec::new()) {
                return Ok(events);
            }
            if self.more_blocks_due() {
                return Ok(self.forgo_blocks());
            }
        }
        // The declarer's pass is an attack with nothing (CR 508.1a).
        if self.attack_owed_by(self.priority.player_with_priority) {
            self.attack_declared();
        }
        let alive = self.alive_count();
        self.priority.consecutive_passes += 1;

        if self.priority.consecutive_passes < alive {
            // Move priority to the next non-eliminated player.
            self.priority.player_with_priority =
                self.next_alive_seat(self.priority.player_with_priority);
            return Ok(vec![]);
        }

        // All players passed — either resolve top of stack or advance the step.
        self.priority.consecutive_passes = 0;

        if !self.stack.is_empty() {
            let events = self.resolve_top_of_stack()?;
            // After resolution, active player gets priority again.
            self.give_priority_to_active();
            return Ok(events);
        }

        // Stack is empty — advance to next step.

        // MTG rule 500.4: mana pools empty at the end of each step and phase
        // (Kruphix converts to colorless instead, CR 106.4 override).
        let (stack_before, asked_before) = (self.stack.len(), self.pending_decision.is_some());
        self.empty_mana_pools();
        // CR 117.5 — mana burn's life loss (Yurlok) triggered something:
        // players get priority before the step ends, as for the unblocked
        // triggers below.
        if self.stack.len() > stack_before || (!asked_before && self.pending_decision.is_some()) {
            self.give_priority_to_active();
            return Ok(Vec::new());
        }

        // Auto-declare empty blockers if no one blocked.
        //
        // Taken from the scratch slot rather than allocated (PERF `(-80)`):
        // the buffer's first push allocated once per step advance. A caller
        // that hands it back (`recycle_events`) removes that allocation; one
        // that doesn't is unaffected.
        let mut events = self.event_scratch.take();
        debug_assert!(events.is_empty(), "the event scratch is stored cleared");
        if self.step == TurnStep::DeclareBlockers
            && !self.attacking.is_empty()
            && !self.blockers_declared
        {
            self.blockers_declared = true;
            // CR 509.3g — every attacker went unblocked; "attacks and isn't
            // blocked" triggers fire on this path too, not just on an
            // explicit DeclareBlockers action. Dispatch inline: if anything
            // triggered, stop here (priority round for the trigger) instead
            // of advancing into combat damage in the same pass.
            let unblocked: Vec<GameEvent> = self
                .attacking
                .iter()
                .filter(|atk| self.blocker_count_of(atk.attacker) == 0)
                .map(|atk| GameEvent::AttackerWentUnblocked { attacker: atk.attacker })
                .collect();
            // Dispatched here, not via the returned events — the caller
            // (`perform_action`) re-dispatches returned events, which would
            // double-fire the triggers.
            let stack_before = self.stack.len();
            self.dispatch_triggers_for_events(&unblocked);
            if self.stack.len() > stack_before || self.pending_decision.is_some() {
                self.give_priority_to_active();
                return Ok(events);
            }
        }

        if self.step == TurnStep::Cleanup {
            // All players passed during a CR 514.3a cleanup priority round
            // with an empty stack — another cleanup round happens. It may
            // suspend (UI discard), grant priority again (more triggers), or
            // finish the turn.
            return match self.do_cleanup(&mut events) {
                CleanupOutcome::Suspended | CleanupOutcome::PriorityGranted => Ok(events),
                CleanupOutcome::TurnOver => self.advance_step(events),
            };
        }

        self.advance_step(events)
    }

    /// Spend a "skip your next combat phase" on the one about to begin (Stonehorn Dignitary).
    fn skips_this_combat(&mut self) -> bool {
        let turn = self.turn_number;
        if let Some(q) = self.active_member_where(|pl| pl.skip_combat_in_turn != 0 && pl.skip_combat_in_turn == turn) {
            self.players[q].skip_combat_in_turn = 0;
            return true;
        }
        let charged = self.active_member_where(|pl| pl.skip_next_combat > 0);
        if let Some(q) = charged {
            self.players[q].skip_next_combat -= 1;
        }
        charged.is_some()
    }

    /// CR 502.3 — `seat`'s permanents a cap ("no more than one land") leaves
    /// tapped, once the person untapping has said which it lets up.
    fn untaps_kept_down(
        &mut self,
        seat: usize,
        caps: &[(crate::fxhash::HashSet<CardId>, u32)],
        prevented: &crate::fxhash::HashSet<CardId>,
        down: &mut crate::fxhash::HashSet<CardId>,
    ) {
        for (set, max) in caps {
            let candidates: Vec<(CardId, String)> = self
                .battlefield
                .iter()
                .filter(|c| c.controller == seat && c.tapped && set.contains(&c.id))
                .filter(|c| !prevented.contains(&c.id) && !down.contains(&c.id))
                .map(|c| (c.id, c.definition.name.to_string()))
                .collect();
            if candidates.len() <= *max as usize || *max == 0 {
                continue;
            }
            let decision = crate::decision::Decision::ChooseCards {
                source: CardId(0),
                prompt: format!("Untap which {max} of these this step?"),
                candidates: candidates.clone(),
                min: *max,
                max: *max,
                eligible: None,
                value: crate::decision::PickValue::Gain,
            };
            let Some(crate::decision::DecisionAnswer::Cards(up)) = self.rehearsed_answer(seat, &decision) else { return };
            down.extend(candidates.iter().map(|(id, _)| *id).filter(|id| !up.contains(id)));
        }
    }

    /// CR 614.10 — does "skip your draw step" (Necropotence), a "skip your next draw step"
    /// charge or an accepted offer (Fasting) skip the one that would begin?
    fn draw_step_skipped(&mut self, events: &mut Vec<GameEvent>) -> bool {
        let skip = crate::effect::StaticEffect::ControllerSkipsDrawStep;
        let always = self
            .rule_sources()
            .any(|c| self.on_active_team(c.controller) && self.live_statics(c).iter().any(|sa| sa.effect == skip));
        // CR 614.13 — a charge is only spent when it's the effect doing the skipping.
        if always {
            return true;
        }
        if let Some(q) = self.active_member_where(|pl| pl.skip_next_draw_step > 0) {
            self.players[q].skip_next_draw_step -= 1;
            return true;
        }
        self.offer_optional_draw_step_skip(events)
    }

    /// CR 614 — Fasting: "if you would begin your draw step, you may skip
    /// that step instead. If you do, you gain N life." Returns true when the
    /// active player takes the skip; the life rider is paid here.
    fn offer_optional_draw_step_skip(&mut self, events: &mut Vec<GameEvent>) -> bool {
        let offers: Vec<(crate::card::CardId, &'static str, u32, usize)> = self
            .battlefield
            .iter()
            .filter(|c| self.on_active_team(c.controller))
            .flat_map(|c| {
                self.live_statics(c).iter().filter_map(move |sa| {
                    match sa.effect {
                        crate::effect::StaticEffect::ControllerMaySkipDrawStepForLife { life } => {
                            Some((c.id, c.definition.name, life, c.controller))
                        }
                        _ => None,
                    }
                })
            })
            .collect();
        for (id, name, life, active) in offers {
            // A bot reaches `AutoDecider`, whose blanket "no" never took the skip (and
            // Fasting destroys itself on the next draw anyway). Take it on an
            // empty library (drawing loses) and when the hand is already at 5+
            // of the 7-card limit; a thin hand wants the card over two life.
            let decision = crate::decision::Decision::OptionalTrigger {
                source: id,
                description: format!("Skip your draw step to gain {life} life ({name})?"),
                kind: OptionalKind::Neutral,
            };
            let yes = if let Some(a) = self.rehearsed_answer(active, &decision) {
                matches!(a, crate::decision::DecisionAnswer::Bool(true))
            } else if matches!(self.decider.kind(), crate::decision::DeciderKind::Auto) {
                self.players[active].library.is_empty()
                    || self.players[active].hand.len() >= 5
            } else {
                matches!(self.decider.decide(&decision), crate::decision::DecisionAnswer::Bool(true))
            };
            if yes {
                self.adjust_life_emit(active, crate::game::life_amount(life), events);
                return true;
            }
        }
        false
    }

    /// Compute and enter the step following the current one, running its
    /// turn-based entry actions (untap, draw, combat resolution, step
    /// triggers, …). Split out of `pass_priority` so the cleanup discard
    /// resume path can re-run it after a suspended discard is answered.
    pub fn advance_step(
        &mut self,
        mut events: Vec<GameEvent>,
    ) -> Result<Vec<GameEvent>, GameError> {
        self.declaring = Default::default();
        // CR 702.94 — a step-bounded Miracle window ("cast it now or lose
        // the chance") dies at the step transition; the alt-cost shares the
        // permission's lifetime.
        self.clear_step_bounded_may_play();
        // Skip FirstStrikeDamage if no first/double-strike creatures are in combat.
        let mut next = self.step.next();
        if next == TurnStep::FirstStrikeDamage && !self.has_first_strikers() {
            next = next.next(); // skip directly to CombatDamage
        }
        // Unstable — last strike's own damage step follows the regular one.
        if self.step == TurnStep::CombatDamage && !self.last_strike_step && self.has_last_strikers() {
            next = TurnStep::CombatDamage;
            self.last_strike_step = true;
            self.set_combat_damage_dealt(false);
        }
        // CR 506.1 — with no attackers declared, skip DeclareBlockers and the
        // damage steps straight to EndCombat ("at the beginning of combat"
        // already fired at BeginCombat).
        if self.step == TurnStep::DeclareAttackers && self.attacking.is_empty() {
            next = TurnStep::EndCombat;
        }

        // CR 506 — skip the active player's combat phase (Stonehorn
        // Dignitary). When we'd enter Begin Combat with a banked skip charge,
        // consume it and jump straight to the postcombat main — no
        // begin-combat triggers, declares, or damage. CR 500.11 — an additional
        // combat this turn is "the next combat phase" as much (`skips_this_combat`).
        // A shared turn skips it when either member would (CR 805.8).
        let turn = self.turn_number;
        let skips_all = self
            .active_member_where(|pl| pl.skips_all_combats_turn != 0 && pl.skips_all_combats_turn == turn)
            .is_some();
        if next == TurnStep::BeginCombat && self.step == TurnStep::PreCombatMain {
            if skips_all || self.skips_this_combat() {
                next = TurnStep::PostCombatMain;
            }
        }
        // CR 500.11 — "all combat phases": a banked extra one is skipped too.
        if skips_all && self.additional_post_main_combats > 0 {
            self.additional_post_main_combats = 0;
        }

        // CR 500.8 — additional combat phase. When the active player leaves
        // End of Combat with a banked extra phase, loop back to Begin Combat
        // (a fresh combat) instead of advancing to the postcombat main.
        while next != TurnStep::BeginCombat && self.step == TurnStep::EndCombat && self.additional_combat_phases > 0 {
            self.additional_combat_phases -= 1;
            if !self.skips_this_combat() {
                next = TurnStep::BeginCombat;
            }
        }

        // CR 500.8 — "after this main phase, an additional combat phase
        // followed by an additional main phase" (Relentless Assault). When
        // the active player leaves the postcombat main with one banked,
        // enter Begin Combat; EndCombat → PostCombatMain then supplies the
        // extra main. (A precombat-main cast banks the phase until after
        // the turn's scheduled combat rather than inserting it before.)
        if self.step == TurnStep::PostCombatMain && self.additional_post_main_combats > 0 {
            self.additional_post_main_combats -= 1;
            // Skipped, its main phase still comes.
            next = if self.skips_this_combat() { TurnStep::PostCombatMain } else { TurnStep::BeginCombat };
        }

        // CR 500.8 — "after this main phase, there is an additional combat
        // phase" and no main phase after it: straight in from either main, and
        // back to whatever that main was going to.
        if skips_all {
            self.additional_bare_combats = 0;
        }
        if self.additional_bare_combats > 0
            && matches!(self.step, TurnStep::PreCombatMain | TurnStep::PostCombatMain)
        {
            self.additional_bare_combats -= 1;
            if !self.skips_this_combat() {
                self.after_bare_combat = Some(next);
                next = TurnStep::BeginCombat;
            }
        } else if self.step == TurnStep::EndCombat
            && next == TurnStep::PostCombatMain
            && let Some(then) = self.after_bare_combat
        {
            if self.additional_bare_combats > 0 {
                self.additional_bare_combats -= 1;
                next = TurnStep::BeginCombat;
            } else {
                self.after_bare_combat = None;
                next = then;
            }
        }

        // CR 500.8 — "an additional beginning phase after this phase" (Sphinx
        // of the Second Sun): leaving the postcombat main with one banked, the
        // turn runs an extra untap / upkeep / draw, then moves on to the end
        // phase. The extra untap step is only its turn-based action.
        if next == TurnStep::End && self.step == TurnStep::PostCombatMain && self.additional_beginning_phases > 0 {
            self.additional_beginning_phases -= 1;
            self.in_additional_beginning_phase = true;
            next = TurnStep::Untap;
        }
        if next == TurnStep::PostCombatMain
            && self.step == TurnStep::EndCombat
            && self.additional_beginning_phases_after_combat > 0
        {
            self.additional_beginning_phases_after_combat -= 1;
            self.in_additional_beginning_phase = true;
            self.additional_beginning_returns_to_main = true;
            next = TurnStep::Untap;
        }
        if self.step == TurnStep::Draw && self.in_additional_beginning_phase {
            self.in_additional_beginning_phase = false;
            next = if std::mem::take(&mut self.additional_beginning_returns_to_main) {
                TurnStep::PostCombatMain
            } else {
                TurnStep::End
            };
            // Another banked one follows it (two Sphinxes, a doubled trigger).
            let banked = if next == TurnStep::End {
                &mut self.additional_beginning_phases
            } else {
                &mut self.additional_beginning_phases_after_combat
            };
            if *banked > 0 {
                *banked -= 1;
                self.in_additional_beginning_phase = true;
                self.additional_beginning_returns_to_main = next == TurnStep::PostCombatMain;
                next = TurnStep::Untap;
            }
        }
        // CR 500.10a — "additional upkeep steps after this phase" (Obeka,
        // Splitter of Seconds): a beginning phase of upkeeps alone, then main.
        if next == TurnStep::PostCombatMain && self.step == TurnStep::EndCombat && self.additional_upkeep_steps > 0 {
            self.additional_upkeep_steps -= 1;
            self.additional_beginning_returns_to_main = true;
            next = TurnStep::Upkeep;
        } else if self.step == TurnStep::Upkeep
            && self.additional_beginning_returns_to_main
            && !self.in_additional_beginning_phase
            && self.additional_upkeep_steps == 0
        {
            self.additional_beginning_returns_to_main = false;
            next = TurnStep::PostCombatMain;
        }

        // CR 500.7 — additional end step. When the active player leaves the
        // End step with one banked, loop back to another End step instead of
        // advancing to cleanup (Y'shtola Rhul).
        if self.step == TurnStep::End && self.additional_end_steps > 0 {
            self.additional_end_steps -= 1;
            next = TurnStep::End;
        }

        // CR 500.9 — additional upkeep step. When the active player leaves
        // the Upkeep with one banked, loop back to another Upkeep instead of
        // advancing to Draw (Paradox Haze).
        if self.step == TurnStep::Upkeep && self.additional_upkeep_steps > 0 {
            self.additional_upkeep_steps -= 1;
            next = TurnStep::Upkeep;
        }

        // CR 500.8 — "after this phase, there is an additional upkeep step".
        if !self.steps_after_phase.is_empty() || self.after_those_steps.is_some() {
            if self.after_those_steps.is_none() && matches!(self.step, TurnStep::PreCombatMain | TurnStep::PostCombatMain) {
                self.after_those_steps = Some(next);
            }
            if let Some(then) = self.after_those_steps {
                next = if self.steps_after_phase.is_empty() {
                    self.after_those_steps = None;
                    then
                } else {
                    self.steps_after_phase.remove(0)
                };
                self.in_additional_beginning_phase = next == TurnStep::Untap;
            }
        }

        // CR 511.2 — "Effects that last 'until end of combat' expire at the
        // end of the combat phase." Sweep `UntilEndOfCombat` continuous
        // effects whenever we leave EndCombat — including into an additional
        // combat phase, since each combat phase has its own end.
        let left_combat = self.step == TurnStep::EndCombat;
        if left_combat {
            self.leave_combat(true, &mut events);
        }

        self.step = next;
        // CR 724.2 — a combat-phase player-control grant starts with the phase.
        if next == TurnStep::BeginCombat && !self.pending_combat_control.is_empty() {
            self.begin_combat_control();
        }
        // Per-step draw tallies reset at every step boundary (Orcish
        // Bowmasters' "first card drawn in the draw step" exemption).
        // Only *write* when the tally is non-zero: `&mut` on a `Player`
        // unshares the whole `PlayerData` (see `CowBox`), and a player draws
        // in one step of the turn out of a dozen.
        for i in 0..self.players.len() {
            if self.players[i].cards_drawn_this_step != 0 {
                self.players[i].cards_drawn_this_step = 0;
            }
        }
        events.push(GameEvent::StepChanged(next));

        // "Until the end of your next upkeep" (Halfdane) has run out, though the draw step be skipped.
        if next == TurnStep::Draw {
            let (team, turn) = (self.turn_team(), self.turn_number);
            self.continuous_effects.retain(|e| {
                !matches!(e.duration, crate::game::layers::EffectDuration::UntilEndOfYourNextUpkeep { player, installed_turn }
                    if team.has(player) && turn > installed_turn)
            });
        }

        // CR 614.10 — skip-step replacements (Eon Hub / Stasis family). A
        // skipped upkeep or draw step never occurs: no turn-based actions,
        // step triggers, or priority — advance straight through. (A skipped
        // untap is handled in the Untap arm so the turn still starts.)
        if matches!(next, TurnStep::Upkeep | TurnStep::Draw)
            && self.turn_step_skipped(next)
        {
            return self.advance_step(events);
        }

        // CR 103.8a — only the *starting player's first* draw step is
        // skipped. Consuming the flag unconditionally handed the skip
        // to whoever reached a draw step first, so a game advanced
        // past turn 1 (every test fixture) robbed the wrong seat.
        // Both players still get priority in it: the nets were trained so.
        let first_draw_skip =
            next == TurnStep::Draw && std::mem::take(&mut self.skip_first_draw) && self.turn_number == 1;
        if next == TurnStep::Draw && !first_draw_skip && self.draw_step_skipped(&mut events) {
            return self.advance_step(events);
        }

        match next {
            // CR 500.8 / 502.3 — an additional beginning phase's untap step:
            // phase and untap the active player's permanents; the turn has
            // already begun, so nothing expires and no turn starts.
            TurnStep::Untap if self.in_additional_beginning_phase => {
                let ap = self.active_player_idx;
                // The untap step itself, locks and caps included; what came
                // under control this turn stays summoning sick, since no turn
                // began (CR 302.6).
                let sick: Vec<CardId> =
                    self.battlefield.iter().filter(|c| c.summoning_sick).map(|c| c.id).collect();
                let mut untapped = Vec::new();
                // CR 614.10 — Stasis and a Yosei's charge skip this one as they would the turn's own.
                let charge = self.active_member_where(|pl| pl.skip_next_untap_step > 0);
                let barred = self.turn_step_skipped(TurnStep::Untap);
                if let Some(q) = charge.filter(|_| !barred) {
                    self.players[q].skip_next_untap_step -= 1;
                }
                let skip = barred || charge.is_some();
                self.for_each_active_member(|g| untapped.extend(g.untap_permanents(skip)));
                for id in sick {
                    if let Some(c) = self.battlefield_find_mut(id) {
                        c.summoning_sick = true;
                    }
                }
                self.announce_untapped(untapped);
                let mut upkeep_events = self.leave_untap_step(ap)?;
                events.append(&mut upkeep_events);
                self.recycle_events(upkeep_events);
                return Ok(events);
            }
            // Untap has no priority window — auto-execute and move on.
            TurnStep::Untap => {
                // CR 615 — "until your next turn" damage locks (Kiora's +1)
                // end as the granting player's turn begins.
                let team = self.turn_team();
                // Power Surge's "untapped lands they controlled at the
                // beginning of this turn", before anything untaps.
                self.untapped_lands_at_turn_start = self
                    .battlefield
                    .iter()
                    .filter(|c| team.has(c.controller) && !c.tapped && self.is_land_now(c))
                    .count()
                    .min(usize::from(u16::MAX)) as u16;
                // CR 800.4m — "any continuous effects with durations that last
                // until that player's next turn or until a specific point in
                // that turn will last until that turn would have begun. They
                // neither expire immediately nor last indefinitely." The turn
                // that would have begun is the boundary that skipped the seat,
                // which is this one. Zero on a table nobody has left.
                let departed = self.departed_seats_skipped_into_this_turn();
                let ends_for = |seat: usize| team.has(seat) || departed & (1u64 << (seat & 63)) != 0;
                // Both fields are `ColdState` and both are empty on almost
                // every untap step; `retain` and `iter_mut` each deep-copy the
                // whole cold group, so ask with `&self` first.
                if self.damage_locked_until_turn_of.iter().any(|(_, seat)| ends_for(*seat)) {
                    retain_cold!(self.damage_locked_until_turn_of, |(_, seat)| !ends_for(*seat));
                }
                if self.non_hand_casts_locked_until_turn_of.iter().any(|seat| ends_for(*seat)) {
                    retain_cold!(self.non_hand_casts_locked_until_turn_of, |seat| !ends_for(*seat));
                }
                // Oracle en-Vec's mandate arms as its victim's turn begins.
                if self.attack_mandates.iter().any(|m| team.has(m.seat) && !m.armed) {
                    for m in self.attack_mandates.iter_mut().filter(|m| team.has(m.seat)) {
                        m.armed = true;
                    }
                }
                // Arboria — the active player's "acted during their last turn"
                // flag starts over as their new turn begins.
                for q in self.active_team_members() {
                    self.acted_on_own_turn_mask &= !crate::game::seat_bit(q);
                }
                // CR 614.10 — a skipped untap step skips its turn-based
                // actions (untapping, phasing, day/night), but the turn
                // itself still begins.
                if !self.turn_step_skipped(TurnStep::Untap) {
                    // CR 502.2 — day/night turn-based check. Runs BEFORE
                    // do_untap so an extra turn (previous active == active)
                    // reads the real previous-turn spell count rather than
                    // the counter do_untap is about to reset. A transition
                    // here fires "day becomes night …" triggers (Brimstone
                    // Vandal) — dispatch them before priority is given out.
                    let mut dn_evs = Vec::new();
                    self.check_day_night_transition(&mut dn_evs);
                    if !dn_evs.is_empty() {
                        self.dispatch_triggers_for_events(&dn_evs);
                        events.append(&mut dn_evs);
                    }
                    self.do_untap();
                } else {
                    // The turn still begins (CR 614.10's skipped step skips
                    // the untapping, not the turn's start). CR 302.6 —
                    // summoning sickness is about control since the turn
                    // began, so it lifts without an untap too.
                    self.stamp_tapped_at_turn_start();
                    for c in self.battlefield.iter_mut().filter(|c| team.has(c.controller)) {
                        c.clear_summoning_sickness();
                    }
                    self.begin_turn_resets();
                }
                // CR 611.2b — "until the next turn" / "until your next turn"
                // continuous effects end as the relevant turn begins.
                // CR 800.4m rides along in `ends_for`: a departed player's
                // upkeep would have been inside the turn that would have begun,
                // and there is no Upkeep step of theirs left to end it at, so
                // `UntilYourNextUpkeep` ends here too rather than never.
                let turn = self.turn_number;
                let ends_now = |d: &crate::game::layers::EffectDuration| match *d {
                    crate::game::layers::EffectDuration::UntilNextTurn => true,
                    crate::game::layers::EffectDuration::UntilYourNextTurn {
                        player,
                        installed_turn,
                    } => ends_for(player) && turn > installed_turn,
                    // CR 800.4m — "until the end of your next turn" of a
                    // departed player ends where that turn would have begun
                    // (its own cleanup will never come).
                    crate::game::layers::EffectDuration::UntilYourNextUpkeep {
                        player,
                        installed_turn,
                    }
                    | crate::game::layers::EffectDuration::UntilEndOfYourNextTurn {
                        player,
                        installed_turn,
                    }
                    | crate::game::layers::EffectDuration::UntilEndOfYourNextUpkeep {
                        player,
                        installed_turn,
                    }
                    // "Until a specific point in that turn" — a departed
                    // controller's next combat (Sizzling Soloist's must-attack
                    // on a stolen creature 800.4a handed back) never comes.
                    | crate::game::layers::EffectDuration::ThroughPlayersNextCombat {
                        player,
                        installed_turn,
                    } => departed & (1u64 << (player & 63)) != 0 && turn > installed_turn,
                    _ => false,
                };
                let (effects, copies) = (self.continuous_effects.len(), self.temporary_copies.len());
                self.continuous_effects.retain(|e| !ends_now(&e.duration));
                self.expire_granted_triggers(|g| ends_now(&g.expiry));
                self.revert_next_turn_copies(turn, false, departed);
                // CR 704.3 — an ended pump or a copy reverting to a 0/0 emits
                // nothing; the step-advance sweep's gate reads this flag.
                if (self.continuous_effects.len(), self.temporary_copies.len()) != (effects, copies)
                    && !self.scratch.phased_since_sweep
                {
                    self.scratch.phased_since_sweep = true;
                }
                // So does a type change that reads whose turn it is: Living
                // metal's Vehicle stops being a creature and its Equipment
                // falls off (CR 704.5n; six-seat audit pod, seed 3136558).
                // And "for as long as this remains tapped" ends as it untaps (Endoskeleton's +0/+3).
                if !self.scratch.phased_since_sweep && (self.card_type_change_in_scope() || self.tracks_a_tapped_source()) {
                    self.scratch.phased_since_sweep = true;
                }
                // CR 801.2c — ranges of influence are determined as each turn
                // begins, so a player leaving only shifts them now.
                self.refresh_range_matrix();
                // CR 724.1 — a pending player-control effect applies to the
                // next turn its target actually takes, and expires here.
                self.apply_pending_player_control(self.active_player_idx);
                self.for_each_active_member(|g| {
                    let ap = g.active_player_idx;
                    let owed = g.extra_turn_after_next.iter().filter(|&&s| s == ap).count();
                    if owed > 0 {
                        g.extra_turn_after_next.retain(|&s| s != ap);
                        g.bank_extra_turns(ap, owed as u32);
                    }
                    events.push(GameEvent::TurnStarted { player: g.active_player_idx, turn: g.turn_number });
                });
                // No priority in Untap (CR 502.4) — immediately advance to
                // Upkeep. Seed the pass count so the single pass below counts
                // as everyone passing rather than needing a phantom extra
                // client pass.
                let mut upkeep_events = self.leave_untap_step(self.active_player_idx)?;
                events.append(&mut upkeep_events);
                // The nested pass took the scratch slot's replacement (the
                // outer one holds `events`); hand it back rather than drop
                // it, or every turn start leaks one buffer to the allocator
                // (PERF `(-279)`: 4,970 first pushes a sealed six-game run).
                self.recycle_events(upkeep_events);
                return Ok(events);
            }
            TurnStep::Draw => {
                // CR 504.1 — the turn-based draw.
                if !first_draw_skip {
                    // CR 805.4b / 805.6a — each player on the active team
                    // draws, in seat order. A singleton team is just the
                    // active player.
                    for p in self.active_team_members() {
                        // CR 614.1a — Island Sanctuary replaces this draw with
                        // nothing plus an attack shield.
                        if self.offer_draw_skip_shield(p) {
                            continue;
                        }
                        // CR 504.1 — the turn-based draw-step draw is exempt from
                        // Notion Thief's redirect ("except the first one they draw").
                        let bonus = self.draw_plus_bonus(p);
                        self.in_turn_based_draw = true;
                        // CR 104.3c (or the Lab-Man win override), armed inside
                        // the helper and ONLY for a draw that was attempted: a
                        // draw the board skips (a per-turn cap, Omen Machine)
                        // never became one. Game-over check happens inside SBA.
                        let mut drew = self.draw_one_or_deck(p, &mut events);
                        self.in_turn_based_draw = false;
                        // CR 614.1a — Quantum Riddler's "that many plus one".
                        for _ in 0..bonus {
                            drew &= self.draw_one_or_deck(p, &mut events);
                        }
                        if !drew {
                            self.check_state_based_actions_into(&mut events);
                            if self.is_game_over() {
                                return Ok(events);
                            }
                        }
                    }
                    // Teferi, Who Slows the Sunset's emblem: each opponent of
                    // the active player holding it draws next, in turn order,
                    // off the stack (its 2021-09-24 ruling: no priority between).
                    if self.players.iter().any(|pl| !pl.emblems.is_empty()) {
                        let (a, n) = (self.active_player_idx, self.players.len());
                        for q in (1..n).map(|d| (a + d) % n) {
                            let holds = self.players[q].is_alive()
                                && !self.same_team(q, a)
                                && self.players[q].emblems.iter().any(|e| {
                                    e.statics.iter().any(|sa| {
                                        matches!(
                                            sa.effect,
                                            crate::effect::StaticEffect::DrawDuringEachOpponentsDrawStep
                                        )
                                    })
                                });
                            if holds && !self.draw_n(q, 1, &mut events) {
                                self.check_state_based_actions_into(&mut events);
                                if self.is_game_over() {
                                    return Ok(events);
                                }
                            }
                        }
                    }
                }
                // CR 504.1 — "at the beginning of your draw step" triggers go
                // on the stack after the turn-based draw (Armageddon Clock).
                if !first_draw_skip {
                    self.fire_step_triggers(TurnStep::Draw);
                }
                self.give_priority_to_active();
            }
            TurnStep::Upkeep => {
                self.upkeep_steps_this_turn = self.upkeep_steps_this_turn.saturating_add(1);
                // CR 611.2b — "until your next upkeep" ends as that upkeep
                // begins, before any of this step's turn-based actions.
                let (team, turn) = (self.turn_team(), self.turn_number);
                let ends_now = |d: &crate::game::layers::EffectDuration| match *d {
                    crate::game::layers::EffectDuration::UntilYourNextUpkeep {
                        player,
                        installed_turn,
                    } => team.has(player) && turn > installed_turn,
                    _ => false,
                };
                let effects = self.continuous_effects.len();
                self.continuous_effects.retain(|e| !ends_now(&e.duration));
                self.expire_granted_triggers(|g| ends_now(&g.expiry));
                if self.continuous_effects.len() != effects && !self.scratch.phased_since_sweep {
                    self.scratch.phased_since_sweep = true;
                }
                self.for_each_active_member(|g| {
                    // CR 702.32a / 702.63a — fading and vanishing tick down.
                    g.upkeep_countdowns(&mut events);
                    // CR 702.62a — each suspended card's "remove a time counter"
                    // trigger goes on the stack; the last removal triggers the cast.
                    events.append(&mut g.process_suspend());
                    g.exiled_counter_ticks();
                    // CR 727.2 — "At the beginning of the upkeep of the player who
                    // has the initiative, that player ventures into Undercity."
                    if g.initiative == Some(g.active_player_idx) {
                        g.push_undercity_venture(g.active_player_idx);
                    }
                    // CR 702.24a / 702.30a — cumulative upkeep and echo.
                    g.upkeep_keywords(&mut events);
                    g.upkeep_crank(&mut events);
                    // CR 702.50a — Epic spells copy at the controller's upkeep.
                    g.epic_begins(&mut events);
                });
                self.fire_step_triggers(TurnStep::Upkeep);
                self.give_priority_to_active();
            }
            TurnStep::PreCombatMain => {
                self.for_each_active_member(|g| {
                    // CR 122.1i / 729.1 — rad counters.
                    g.radiation_begins(&mut events);
                    // CR 715.2b — as the active player's precombat main phase
                    // begins, put a lore counter on each Saga they control,
                    // firing that chapter's ability.
                    let sagas: Vec<CardId> = g
                        .battlefield
                        .iter()
                        .filter(|c| c.controller == g.active_player_idx && g.saga_has_chapters(c))
                        .filter(|c| !c.definition.keywords.has_kw(&crate::card::Keyword::BedtimeStory))
                        .map(|c| c.id)
                        .collect();
                    for id in sagas {
                        g.saga_advance(id);
                    }
                    // CR 703.4g / 718.4 — right after the lore counters, an active
                    // player who controls an Attraction rolls to visit them.
                    let mut visits = g.roll_to_visit_attractions(g.active_player_idx);
                    events.append(&mut visits);
                    // CR 904.9 — immediately after the archenemy's precombat main
                    // phase begins, they set the top scheme in motion. A turn-based
                    // action, so it precedes the step triggers.
                    if g.sets_schemes(g.active_player_idx) {
                        let player = g.active_player_idx;
                        for _ in 0..g.take_schemes_this_time(player) {
                            let Some(card_id) = g.set_scheme_in_motion(player) else { break };
                            // Another scheme hears of it (My Laughter Echoes).
                            g.dispatch_triggers_for_events(&[GameEvent::SchemeSetInMotion { player, card_id }]);
                            events.push(GameEvent::SchemeSetInMotion { player, card_id });
                        }
                    }
                });
                self.fire_step_triggers(TurnStep::PreCombatMain);
                self.give_priority_to_active();
            }
            TurnStep::BeginCombat => {
                self.combat_phases_this_turn = self.combat_phases_this_turn.saturating_add(1);
                for p in self.active_team_members() {
                    self.players[p].combats_begun += 1;
                }
                let from = self.blocks_declared_this_turn.len();
                if self.combat_blocks_from != from {
                    self.combat_blocks_from = from;
                }
                // Read first: the write unshares a CoW seat.
                for p in 0..self.players.len() {
                    let n = self.players[p].graveyard_ids_this_turn.len() as u32;
                    if self.players[p].graveyard_ids_at_combat != n {
                        self.players[p].graveyard_ids_at_combat = n;
                    }
                }
                self.fire_step_triggers(TurnStep::BeginCombat);
                self.give_priority_to_active();
            }
            TurnStep::FirstStrikeDamage => {
                self.resolve_first_strike_damage_into(&mut events)?;
                // Combat damage may suspend on a `wants_ui` player's ordering /
                // assignment choice; leave priority alone until it's answered.
                if !self.combat_damage_paused() {
                    self.give_priority_to_active();
                }
            }
            TurnStep::CombatDamage => {
                self.resolve_combat_into(&mut events)?;
                if !self.combat_damage_paused() {
                    self.give_priority_to_active();
                }
            }
            TurnStep::End => {
                self.end_steps_this_turn = self.end_steps_this_turn.saturating_add(1);
                self.for_each_active_member(|g| {
                    // Oracle en-Vec — the mandate's payoff: every chosen creature
                    // that sat out is destroyed, then the mandate expires.
                    let seat = g.active_player_idx;
                    let bedtime = |c: &&CardInstance| {
                        c.controller == seat
                            && c.definition.keywords.has_kw(&crate::card::Keyword::BedtimeStory)
                            && g.saga_has_chapters(c)
                    };
                    let stories: Vec<CardId> = g.battlefield.iter().filter(bedtime).map(|c| c.id).collect();
                    for id in stories {
                        g.saga_advance(id);
                    }
                    if let Some(chosen) = g.armed_attack_mandate_for(seat) {
                        retain_cold!(g.attack_mandates, |m| !(m.seat == seat && m.armed));
                        for id in chosen {
                            if g
                                .battlefield_find(id)
                                .is_some_and(|c| !c.attacked_this_turn)
                            {
                                g.destroy_permanent(id, false, &mut events);
                            }
                        }
                    }
                    // CR 726.2 — "At the beginning of the monarch's end step,
                    // that player draws a card." An inherent triggered ability
                    // with no source, so it uses the stack and can be responded
                    // to (and doubled) like any other trigger.
                    if g.monarch == Some(g.active_player_idx) {
                        let seat = g.active_player_idx;
                        g.push_stack(
                            crate::game::types::TriggerPush::new(
                                CardId(0),
                                seat,
                                Effect::Draw {
                                    who: crate::effect::Selector::You,
                                    amount: crate::card::Value::ONE,
                                },
                            )
                            .build(),
                        );
                    }
                    // CR 702.176a / 720.3a — impending and "to solve".
                    g.end_step_keywords(&mut events);
                });
                self.fire_step_triggers(TurnStep::End);
                self.give_priority_to_active();
            }
            TurnStep::Cleanup => {
                // Reset per-turn spell counter and the Gravestorm
                // permanents-died tally. Snapshot the most spells any one
                // player cast first, for the werewolf checks at the next
                // upkeep: "no spells were cast" (0) and "a player cast two or
                // more spells" (one player's count, not the table's sum).
                // CR 514.3 — the cleanup discard has no causing spell or
                // ability, so no earlier resolution may be attributed to it.
                self.resolution_causer = None;
                self.spells_cast_last_turn =
                    self.players.iter().map(|pl| pl.spells_cast_this_game_turn).max().unwrap_or(0);
                self.spells_cast_this_turn = 0;
                self.last_cast_spell_colors.clear();
                self.noncreature_spells_cast_this_turn = 0;
                for q in self.active_team_members() {
                    let bit = crate::game::seat_bit(q) as u32;
                    self.opponent_cast_since_your_turn &= !bit;
                    self.combat_damaged_since_your_turn &= !bit;
                }
                // A funded spell that never entered leaves its grant behind.
                if !self.pending_etb_keyword_grants.is_empty() {
                    self.pending_etb_keyword_grants.clear();
                }
                if !self.pending_spell_trigger_grants.is_empty() {
                    self.pending_spell_trigger_grants.clear();
                }
                for pl in &mut self.players {
                    // One `Player::deref_mut` for the run: `Player` is a CoW
                    // handle, so each write below was its own `Arc::make_mut`.
                    let pl = &mut **pl;
                    pl.spells_cast_this_game_turn = 0;
                    // "Attacked this turn" is the current turn's attack (Angelic
                    // Arbiter, Fire and Brimstone): cleared for every seat here,
                    // not only as the attacker's own next turn begins.
                    // `attacked_players_this_turn` stays — it is "their last
                    // turn" for Avenge (CR 800.4i).
                    pl.attacked_this_turn = false;
                    pl.attacked_with_commander_this_turn = false;
                    pl.attacked_with_spacecraft_this_turn = false;
                    pl.creatures_attacked_this_turn = 0;
                    if !pl.attacked_types_this_turn.is_empty() {
                        pl.attacked_types_this_turn.clear();
                    }
                    pl.attacked_changelings_this_turn = 0;
                    pl.sorceries_cast_this_turn = 0;
                    pl.noncreature_spells_cast_this_game_turn = 0;
                    pl.nonartifact_spells_cast_this_game_turn = 0;
                    pl.non_phyrexian_spells_cast_this_game_turn = 0;
                    if pl.dice_rolled_this_turn != 0 {
                        pl.dice_rolled_this_turn = 0;
                        pl.die_faces_this_turn = 0;
                    }
                    if pl.next_roll_extra_die_by.is_some() {
                        pl.next_roll_extra_die_by = None;
                    }
                    pl.spell_cap_this_turn = None;
                    pl.multicolored_spells_cast_this_turn = 0;
                    pl.spell_names_cast_this_turn.clear();
                    pl.spell_ids_cast_this_turn.clear();
                    pl.cast_turns_second_spell = None;
                    pl.forage_graveyard_casts_turn = None;
                    pl.spells_cast_from_hand_this_turn = 0;
                    if pl.spells_cast_from_exile_this_turn != 0 {
                        pl.spells_cast_from_exile_this_turn = 0;
                    }
                    if pl.played_land_from_exile_this_turn {
                        pl.played_land_from_exile_this_turn = false;
                    }
                    if pl.played_land_not_from_hand_this_turn {
                        pl.played_land_not_from_hand_this_turn = false;
                    }
                    if pl.instants_sorceries_cast_from_graveyard_this_turn != 0 {
                        pl.instants_sorceries_cast_from_graveyard_this_turn = 0;
                    }
                    pl.oil_activity_this_turn = false;
                    pl.kept_colors_this_turn = crate::mana::ColorSet::empty();
                    pl.channel_life_for_mana = false;
                    // CR 603.7e — unused "your next creature spell this turn"
                    // riders expire with the turn.
                    pl.pending_creature_etb_counters.clear();
                    if !pl.pending_creature_etb_keywords.is_empty() {
                        pl.pending_creature_etb_keywords.clear();
                    }
                    // The Chain Veil's banked activations and the
                    // "did you activate a loyalty ability" flag are per-turn.
                    pl.extra_loyalty_activations = 0;
                    if !pl.loyalty_copy_grants.is_empty() {
                        pl.loyalty_copy_grants.clear();
                    }
                    pl.activated_loyalty_this_turn = false;
                    pl.tapped_land_for_mana_this_turn = false;
                }
                self.mana_spent_on_spells_this_turn = 0;
                self.permanents_to_graveyard_this_turn = 0;
                // CR 514.3 — "at the beginning of the next cleanup step"
                // delayed triggers (Waylay) go on the stack here; the
                // `finish_cleanup` check below then grants priority.
                self.fire_step_triggers(TurnStep::Cleanup);
                // CR 514.3 — no player receives priority during cleanup
                // unless its turn-based actions fire triggers or SBAs act;
                // run them immediately on entering the step.
                match self.do_cleanup(&mut events) {
                    CleanupOutcome::Suspended | CleanupOutcome::PriorityGranted => {}
                    CleanupOutcome::TurnOver => return self.advance_step(events),
                }
            }
            TurnStep::PostCombatMain => {
                // CR 505.1a / 603.2 — "at the beginning of your postcombat
                // main phase" (Survival, Tymna the Weaver, Florian). Each
                // postcombat main — an extra combat's too — begins anew.
                self.fire_step_triggers(TurnStep::PostCombatMain);
                self.give_priority_to_active();
            }
            TurnStep::EndCombat => {
                // Odric's "this combat" block choice is over.
                if self.turn.block_chooser_this_combat.is_some() {
                    self.turn.block_chooser_this_combat = None;
                }
                // CR 511.3 — "this combat" prevention shields end with it.
                clear_cold!(self.combat_damage_prevented_to_players_this_combat);
                // CR 511.1 — "at end of combat" triggers, including the
                // `DelayedKind::EndOfCombat` queue (Triton Tactics, Fortune).
                self.end_this_combat_prevention();
                self.fire_step_triggers(TurnStep::EndCombat);
                self.give_priority_to_active();
            }
            // Master Warcraft — the declaration steps hand priority to the
            // outside chooser so it, not the active/defending player, submits
            // the declaration. Without a chooser these behave like `_`.
            // CR 800.4j — never a seat that has left (Invasion Plans' "the
            // attacking player" during a departed active player's turn).
            TurnStep::DeclareAttackers if self.combat_chooser.is_some() => {
                self.priority.player_with_priority =
                    self.priority_recipient(self.combat_chooser.unwrap_or(self.active_player_idx));
                self.priority.consecutive_passes = 0;
            }
            TurnStep::DeclareBlockers if self.block_chooser().is_some() => {
                self.priority.player_with_priority =
                    self.priority_recipient(self.block_chooser().unwrap_or(self.active_player_idx));
                self.priority.consecutive_passes = 0;
            }
            // CR 509.1 — the defender declares before anyone has priority
            // (see `defender_declares_first`).
            TurnStep::DeclareBlockers
                if self.players.len() == 2
                    && !self.attacking.is_empty()
                    && !self.blockers_declared
                    && self.may_declare_blocks(1 - self.active_player_idx)
                    && !self.players[1 - self.active_player_idx].eliminated =>
            {
                self.priority.player_with_priority = 1 - self.active_player_idx;
                self.priority.consecutive_passes = 0;
            }
            // CR 509.1 / 802.4a — each attacked player in turn order.
            TurnStep::DeclareBlockers if self.players.len() > 2 && self.open_block_declarations() => {}
            _ => {
                self.give_priority_to_active();
            }
        }
        if self.step == TurnStep::DeclareAttackers {
            self.open_attack_declaration();
        }

        // CR 704.3 — SBAs are checked whenever a player would receive
        // priority, step beginnings included (untap-step phasing can create a
        // legend pair; a commander gone home leaves its Aura on nothing).
        // Gated like the post-action sweep, and skipped after combat damage,
        // which sweeps itself (ungated: -5.75 % median wall on `--bench`).
        // Leaving combat and the untap/upkeep expiries (which emit nothing,
        // e.g. a copy reverting to a 0/0) also set the flag; an unconditional
        // upkeep sweep cost +0.91 % Ir on `fixed`.
        if self.pending_decision.is_none()
            && self.suspend_signal.is_none()
            && !self.is_game_over()
            && !matches!(self.step, TurnStep::FirstStrikeDamage | TurnStep::CombatDamage)
            // Read before the clear: `scratch` is a CoW group (CLAUDE.md).
            && ((self.scratch.phased_since_sweep && {
                self.scratch.phased_since_sweep = false;
                true
            }) || left_combat
                || !events.iter().all(GameEvent::inert_for_state_based_actions)
                || self.pt_reduction_in_scope()
                || self.lethal_damage_survivor_in_scope()
                || self.a_seat_stands_on_a_loss())
        {
            self.check_state_based_actions_into(&mut events);
        }
        Ok(events)
    }

    /// Tapped sources whose untapping would kill their controller's own creature (Endoskeleton's +0/+3).
    fn creatures_held_up_by_tapped_sources(&self) -> Vec<CardId> {
        use crate::game::layers::{AffectedPermanents, EffectDuration, Modification};
        let held = |e: &&crate::game::layers::ContinuousEffect| {
            let (EffectDuration::WhileSourceTapped, Modification::ModifyPowerToughness(_, t), AffectedPermanents::Specific(ids)) =
                (&e.duration, &e.modification, &e.affected)
            else {
                return false;
            };
            let Some(seat) = self.battlefield_find(e.source).map(|c| c.controller) else { return false };
            *t > 0
                && ids.iter().filter_map(|id| self.battlefield_find(*id)).any(|c| {
                    c.controller == seat && self.computed_is_creature(c) && self.effective_toughness(c) - (c.damage as i32) <= *t
                })
        };
        self.continuous_effects.iter().filter(held).map(|e| e.source).collect()
    }

    /// Does anything last "for as long as" something remains tapped?
    fn tracks_a_tapped_source(&self) -> bool {
        use crate::game::layers::EffectDuration as D;
        let tapped = |d: &D| matches!(d, D::WhileSourceTapped | D::WhileTapped);
        self.continuous_effects.iter().any(|e| tapped(&e.duration))
            || self.temporary_control.iter().any(|tc| tc.while_source_tapped)
            || self.granted_triggers_timed.iter().any(|(_, gs)| gs.iter().any(|g| tapped(&g.expiry)))
            || self.temporary_copies.iter().any(|tc| tc.duration == crate::effect::Duration::WhileSourceTapped)
    }

    /// The active player's unsolved Cases whose "To solve" condition holds.
    pub(crate) fn cases_ready_to_solve(&self) -> Vec<CardId> {
        let active = self.active_player_idx;
        self.battlefield
            .iter()
            // CR 720.3a / 113.10b — "To solve" is a triggered ability; a Case
            // that lost all abilities has none.
            .filter(|c| c.controller == active && self.case_condition_met(c.id, active))
            .map(|c| c.id)
            .collect()
    }

    fn case_condition_met(&self, id: CardId, controller: usize) -> bool {
        let Some(c) = self.battlefield_find(id).filter(|c| !c.case_solved) else { return false };
        let Some(case) = c.definition.case.as_ref() else { return false };
        let ctx = crate::game::effects::EffectContext::for_trigger(id, controller, None, 0);
        !self.lost_all_abilities(id) && self.evaluate_predicate(&case.to_solve, &ctx)
    }

    /// CR 720.3a — "if this Case is not solved and [condition], it becomes
    /// solved": the condition is checked again here (CR 603.4).
    pub(crate) fn solve_case_now(&mut self, id: CardId, controller: usize, events: &mut Vec<GameEvent>) {
        if self.case_condition_met(id, controller)
            && let Some(card) = self.battlefield.find_by_id_mut(id)
            && card.solve_case()
        {
            events.push(GameEvent::CaseSolved { case: id, controller });
        }
    }

    /// MKM — at the beginning of the active player's end step, each of their
    /// unsolved Cases whose "To solve" condition holds becomes solved, in place,
    /// and "whenever you solve a Case" triggers fire (Case File Auditor).
    pub fn process_case_solves(&mut self, events: &mut Vec<GameEvent>) {
        let active = self.active_player_idx;
        let mut solved = Vec::new();
        for id in self.cases_ready_to_solve() {
            self.solve_case_now(id, active, &mut solved);
        }
        if !solved.is_empty() {
            self.dispatch_triggers_for_events(&solved);
            events.extend(solved);
        }
    }

    /// Push step-based triggers onto the stack for the given step.
    /// Fires `EventKind::StepBegins(step)` triggers. Scope controls which
    /// players' permanents' triggers fire: `ActivePlayer` is default for
    /// "at the beginning of your upkeep"; `AnyPlayer` fires for everyone.
    /// Also processes any `delayed_triggers` whose kind matches this step
    /// (e.g. Pact upkeep cost, Goryo's exile-at-end-step).
    pub fn fire_step_triggers(&mut self, step: TurnStep) {
        let active = self.active_player_idx;
        let kind = EventKind::StepBegins(step);
        // Collect (source, effect, controller, filter) candidates, keeping
        // each `event.filter` so it can be re-checked after gathering
        // (`evaluate_predicate` can't run inside the `iter` borrow).
        let scope_matches_kind = |scope: &EventScope, controller: usize| match scope {
            EventScope::AnyPlayer => true,
            EventScope::ActivePlayer | EventScope::YourControl | EventScope::SelfSource => {
                self.on_active_team(controller)
            }
            EventScope::OpponentControl => !self.same_team(controller, active),
            EventScope::AnotherOfYours => false,
            // Walked separately below.
            EventScope::FromYourGraveyard
            | EventScope::FromYourGraveyardAnyPlayer
            | EventScope::FromYourGraveyardSourceDamagedOpponent => false,
            EventScope::YourPermanentTargetedByOpponent
            | EventScope::YouOrYourPermanentTargetedByOpponent
            | EventScope::YouTargeted
            | EventScope::ChosenPlayerTargeted
            | EventScope::YourCreatureOrCreatureSpellTargetedByOpponent
            | EventScope::YourCreatureTargeted
            | EventScope::OpponentCreatureTargetedByYou
            | EventScope::PlayerOrPermanentTargetedByYourAbility
            | EventScope::EnchantedBySource
            | EventScope::YourSourceDamagedOpponent
            | EventScope::YourCreatureCombatDamagedOpponent
            | EventScope::YourSourceDamagedAnyPlayer
            | EventScope::OpponentSourceDamagedYou
            | EventScope::SourceDamagedYou
            | EventScope::YourSourceDamagedYou
            | EventScope::OpponentSourceDamagedYourPermanent
            | EventScope::YourOtherSourceDamagedOpponent
            | EventScope::YouTapped
            | EventScope::YouPutCounters
            | EventScope::OpponentPutsCountersOnTheirOwn => false, // event-based
            EventScope::ControllerAttackedByOpponent
            | EventScope::ControllerPlaneswalkerAttackedByOpponent
            | EventScope::ControllerAttackedDirectlyByOpponent
            | EventScope::OpponentAttackerUnblockedAttackingYou
        | EventScope::OpponentOfYoursAttacked
        | EventScope::AnyPlayerAttacks
        | EventScope::YouAttackedPlayer => false, // combat-based
        };
        // `from_opponent` ("at the beginning of each opponent's upkeep" —
        // Fatespinner) is the active player being an opponent: the step has
        // no actor, so the walk asks it here (it fired on its controller's
        // own upkeep, a 4-seat pod's 116-turn no-progress draw).
        let scope_matches = |ev: &crate::effect::EventSpec, controller: usize| {
            (!ev.actor_is_opponent || !self.same_team(controller, active)) && scope_matches_kind(&ev.scope, controller)
        };
        // One board-level scan for the whole walk (the per-card shim rebuilds
        // it: O(cards²)). Kept only for grants firing on *this* step, the
        // dispatcher's batch pre-filter one call up (PERF `(-181)`). Both
        // filters sit behind an emptiness test: `retain` on an empty list
        // still cost `fixed` +0.08 %.
        let mut trigger_grants = self.trigger_grant_sources();
        if !trigger_grants.is_empty() {
            trigger_grants.retain(|g| g.ability.event.kind == kind);
        }
        // Presence gate for the per-card grant walk (the dispatcher's device):
        // on a board that grants nothing on this step it returns empty for
        // every permanent.
        let any_static_grant = !trigger_grants.is_empty()
            || (!self.turn.turn_granted_triggers.is_empty()
                && self.turn.turn_granted_triggers.iter().any(|(_, t, _)| t.event.kind == kind));
        // Instance grants (`Effect::GrantTriggeredAbility`) of this kind: none
        // in the catalog today, read so the hook cannot drop one silently.
        let any_own_grant = self.any_granted_trigger_of_kind(&kind);
        let mut candidates: Vec<(CardId, Effect, usize, Option<crate::card::Predicate>)> =
            Vec::new();
        let mut capped: Vec<(CardId, usize)> = Vec::new();
        let shared_turn = self.turn_is_shared();
        // CR 613 — grant requirements read the *computed* type line, a
        // whole-game effect gather per (permanent, grant) pair outside a
        // freeze scope, so freeze here. The loop only holds a shared borrow
        // of `self.battlefield`, so no `&mut self` call happens inside. Gated
        // on `any_static_grant`; measurements at `dispatch_triggers_for_events`.
        if any_static_grant {
            self.freeze_layers_push();
        }
        // Not gated on `CardData::trigger_kind_fold`: PERF `(-196)` measured
        // that gate here as a wash and took it out.
        // Printed triggers plus statics-granted ones (Kataki), both firing
        // off `c`. Filter on the borrowed ability and clone only survivors.
        // CR 113.10b — a permanent that lost all abilities has no printed
        // step trigger (Kimahri under Darksteel Mutation); the lane word
        // answers the strip set.
        let stripped = self.stripped_permanents();
        let visit = |c: &crate::card::CardInstance| {
            let printed: &[crate::card::TriggeredAbility] =
                if stripped.contains(&c.id) { &[] } else { &c.definition.triggered_abilities };
            for (i, t) in printed.iter().enumerate() {
                // CR 113.6b — a command-zone-only trigger (Oloro's second
                // upkeep ability) doesn't function from the battlefield; the
                // command-zone walk below gathers it. Last in the `&&` so
                // only a kind match pays for the compare.
                if t.event.kind == kind
                    && scope_matches(&t.event, c.controller)
                    && !t.event.zone.command_zone_only()
                {
                    // CR 603.3d — "only once (each turn)", in a step the turn has twice.
                    if t.event.once_per_turn {
                        if self.triggered_once_per_turn_used.contains(&(c.id, i)) {
                            continue;
                        }
                        capped.push((c.id, i));
                    }
                    candidates.push((c.id, t.effect.clone(), c.controller, t.event.filter.clone()));
                }
            }
            if any_own_grant {
                self.for_each_granted_trigger_matching(
                    c.id,
                    |t| t.event.kind == kind && scope_matches(&t.event, c.controller),
                    |t| candidates.push((c.id, t.effect.clone(), c.controller, t.event.filter.clone())),
                );
            }
            if any_static_grant || !c.definition.station.is_empty() {
                for t in self.statics_granted_triggers_on(c, &trigger_grants) {
                    if t.event.kind == kind && scope_matches(&t.event, c.controller) {
                        candidates.push((c.id, t.effect.clone(), c.controller, t.event.filter.clone()));
                    }
                }
            }
        };
        // A live static grant can hand a trigger to any permanent, so that
        // board is walked whole; without one only a permanent with a printed
        // trigger or a Station band can contribute, which is exactly the
        // trigger member list (PERF `(-228)`, the `(-222)` device on the walk
        // every step of every turn makes).
        self.battlefield.for_each_triggerer_or_all(any_static_grant || any_own_grant, visit);
        if any_static_grant {
            self.freeze_layers_pop();
        }
        // CR 702.6e / 303.4 — step triggers granted by an attached
        // Aura/Equipment's `equipped_bonus` fire as though printed on the
        // host (Pillory of the Sleepless); source is the host unless
        // `triggers_on_equipment`, and "your" keys on the host's controller.
        // Through the dispatcher's `EQUIP_TRIGGER_GRANT` member lane (PERF
        // `(-328)`); the `attached_to` half stays here, since a lane
        // predicate must be definition-only.
        self.for_each_board_scan_source(
            crate::card::dispatch_bits::EQUIP_TRIGGER_GRANT,
            |eq| {
                let Some(host_id) = eq.attached_to else { return };
                let Some(bonus) = self.host_bonus(eq) else { return };
                let Some(host) = self.battlefield.find_by_id(host_id) else { return };
                let (source, controller) = bonus.trigger_binding((eq.id, eq.controller), (host_id, host.controller));
                for t in &bonus.triggered_abilities {
                    if t.event.kind == kind && scope_matches(&t.event, controller) {
                        candidates.push((
                            source,
                            t.effect.clone(),
                            controller,
                            t.event.filter.clone(),
                        ));
                    }
                }
            },
        );
        // Graveyard-scoped step triggers: `FromYourGraveyard` on its owner's
        // step (Ichorid), `FromYourGraveyardAnyPlayer` on every player's
        // (Kami of Transience). Behind the zone's `(-210)` lane, since a
        // graveyard grows all game and this fires every step (PERF `(-218)`).
        for (seat, player) in self.players.iter().enumerate() {
            if !player.graveyard.has_graveyard_trigger() {
                continue;
            }
            for c in &player.graveyard {
                for t in &c.definition.triggered_abilities {
                    let fires = match t.event.scope {
                        EventScope::FromYourGraveyard => self.on_active_team(seat),
                        EventScope::FromYourGraveyardAnyPlayer => true,
                        _ => false,
                    };
                    if t.event.kind == kind && fires {
                        candidates.push((c.id, t.effect.clone(), c.owner, t.event.filter.clone()));
                    }
                }
            }
        }
        // CR 113.6 — an exiled card's `WhileExiled` step triggers ("at the
        // beginning of your upkeep, if this card is exiled…" — Darigaaz
        // Reincarnated), owned and so controlled by its owner (CR 108.4a);
        // CR 702.62b — a suspended card's `WhileSuspended` ones ("at the
        // beginning of each player's upkeep, if this card is suspended" —
        // Curse of the Cabal). Behind the exile pile's lane: one word load on
        // a board without one.
        if self.exile.has_exile_trigger() {
            for c in self.exile.iter() {
                for t in &c.definition.triggered_abilities {
                    let zone_ok = match t.event.zone {
                        crate::effect::TriggerZone::WhileExiled => true,
                        crate::effect::TriggerZone::WhileSuspended => c.is_suspended(),
                        _ => false,
                    };
                    if zone_ok
                        && t.event.kind == kind
                        && scope_matches(&t.event, c.owner)
                    {
                        candidates.push((c.id, t.effect.clone(), c.owner, t.event.filter.clone()));
                    }
                }
            }
        }
        // CR 902.5 — a Vanguard avatar's step triggers fire from the command
        // zone (Arcbound Overseer Avatar). Behind one emptiness test, as in
        // `sweep_finished_schemes` / `trigger_grant_sources`: no format the
        // simulator plays fills a command zone (PERF `(-329)`).
        if !self.command_zones_are_empty() {
            for (seat, player) in self.players.iter().enumerate() {
                for c in player.command.iter().filter(|c| {
                    c.command_zone_abilities_active()
                        || c.definition.is_scheme()
                        || c.definition.has_command_zone_trigger()
                }) {
                    // CR 901.6 — a plane's controller is the planar controller,
                    // normally the active player, so its "your" triggers fire on
                    // every turn regardless of who owns the planar deck.
                    let plane = c.definition.is_plane();
                    // A Vanguard / plane / scheme card's abilities all function
                    // here; everything else brings only the triggers that say
                    // they do (CR 113.6b — Eminence).
                    let all_active =
                        c.command_zone_abilities_active() || c.definition.is_scheme();
                    for t in &c.definition.triggered_abilities {
                        if !all_active && !t.event.zone.in_command_zone() {
                            continue;
                        }
                        let scoped_to_owner = matches!(
                            t.event.scope,
                            EventScope::YourControl
                                | EventScope::ActivePlayer
                                | EventScope::SelfSource
                        );
                        if t.event.kind == kind
                            && (matches!(t.event.scope, EventScope::AnyPlayer)
                                || (scoped_to_owner && (plane || self.on_active_team(seat)))
                                || (t.event.scope == EventScope::OpponentControl && !plane && !self.on_active_team(seat)))
                        {
                            let controller = if plane { active } else { seat };
                            candidates.push((
                                c.id,
                                t.effect.clone(),
                                controller,
                                t.event.filter.clone(),
                            ));
                        }
                    }
                }
            }
        }
        // CR 114 — step-keyed emblem triggers ("at the beginning of your
        // upkeep, draw a card", Sorin, Solemn Visitor's "each opponent's").
        for (seat, player) in self.players.iter().enumerate() {
            for em in &player.emblems {
                for t in &em.triggered {
                    if t.event.kind == kind && scope_matches(&t.event, seat) {
                        candidates.push((em.source.unwrap_or(CardId(0)), t.effect.clone(), seat, t.event.filter.clone()));
                    }
                }
            }
        }
        // CR 603.4 — intervening 'if': drop triggers whose `event.filter`
        // is false now (Triskaidekaphile's 13 cards, Felidar Sovereign's 40
        // life) and keep the predicate on the survivors so the resolver
        // re-checks it (`intervening_if`). In place, and only when non-empty:
        // `retain` costs even on an empty list (PERF `(-218)`).
        // CR 805.4d — on a shared turn a trigger naming "that player" fires for
        // each active player, `actor` binding which.
        type StepFire = (CardId, Effect, usize, Option<crate::card::Predicate>, Option<usize>);
        let mut triggers_with_filter: Vec<StepFire> = Vec::with_capacity(candidates.len());
        for (src, effect, ctrl, filter) in candidates {
            if shared_turn {
                for actor in self.step_trigger_fires(&effect, filter.as_ref()) {
                    triggers_with_filter.push((src, effect.clone(), ctrl, filter.clone(), actor));
                }
            } else {
                triggers_with_filter.push((src, effect, ctrl, filter, None));
            }
        }
        if !triggers_with_filter.is_empty() {
            triggers_with_filter.retain(|(src, _eff, ctrl, filter, actor)| {
                let Some(pred) = filter else { return true };
                let mut ctx = crate::game::effects::EffectContext::for_trigger(*src, *ctrl, None, 0);
                ctx.event_player = actor.and_then(|q| u8::try_from(q).ok());
                self.evaluate_predicate(pred, &ctx)
            });
            for (id, i) in capped {
                let fired = self.battlefield_find(id).is_some_and(|c| {
                    let body = &c.definition.triggered_abilities[i].effect;
                    triggers_with_filter.iter().any(|t| t.0 == id && t.1 == *body)
                });
                if fired {
                    self.triggered_once_per_turn_used.insert((id, i));
                }
            }
            // CR 603.2d — "triggers an additional time" covers a beginning-of-
            // step trigger as much as an event one (Chief of the Wilds over a
            // Wolf's upkeep trigger, Katara over an Ally's). Each copy sits
            // beside its original, so the APNAP sort below keeps them together.
            let mut i = 0;
            while i < triggers_with_filter.len() {
                let (src, ctrl) = (triggers_with_filter[i].0, triggers_with_filter[i].2);
                let extra = if self.battlefield_find(src).is_some() {
                    self.trigger_fires(ctrl, src) - 1
                } else {
                    0
                };
                for _ in 0..extra {
                    let copy = triggers_with_filter[i].clone();
                    triggers_with_filter.insert(i + 1, copy);
                }
                i += 1 + extra;
            }
        }

        // Drain matching delayed triggers off the queue and queue them up
        // alongside the regular battlefield triggers. Fires-once triggers
        // are removed; this keeps `pact_of_negation`-style "next upkeep"
        // logic correct without leaking back into the next turn.
        type DelayedFire = (
            CardId,
            Effect,
            usize,
            Option<Target>,
            Option<crate::game::effects::EntityRef>,
        );
        let mut delayed_to_fire: Vec<DelayedFire> = Vec::new();
        let turn = self.turn_number;
        let combat_no = self.combat_phases_this_turn;
        let team = self.turn_team();
        let delayed_matches = |dt: &DelayedTrigger| match (&dt.kind, step) {
            (DelayedKind::YourNextUpkeep, TurnStep::Upkeep) => team.has(dt.controller),
            (DelayedKind::EachPlayersUpkeep, TurnStep::Upkeep) => true,
            (DelayedKind::NextUpkeep { after_turn }, TurnStep::Upkeep) => turn > *after_turn,
            (DelayedKind::YourNextMainPhase, TurnStep::PreCombatMain) => team.has(dt.controller),
            (DelayedKind::YourNextMainPhaseAny, TurnStep::PreCombatMain | TurnStep::PostCombatMain) => {
                team.has(dt.controller)
            }
            (DelayedKind::NextEndStep, TurnStep::End) => true,
            (DelayedKind::PlayersNextEndStep { player, after_turn }, TurnStep::End) => {
                team.has(*player) && turn > *after_turn
            }
            (DelayedKind::PlayersNextUpkeep { player, after_turn }, TurnStep::Upkeep) => {
                team.has(*player) && turn > *after_turn
            }
            (DelayedKind::PlayersNextDrawStep { player, after_turn }, TurnStep::Draw) => {
                team.has(*player) && turn > *after_turn
            }
            (DelayedKind::NextCleanupStep, TurnStep::Cleanup) => true,
            (DelayedKind::EachCombatThisTurn, TurnStep::BeginCombat) => team.has(dt.controller),
            (DelayedKind::CombatNumberThisTurn(n), TurnStep::BeginCombat) => {
                team.has(dt.controller) && *n == combat_no
            }
            (DelayedKind::EndOfCombat, TurnStep::EndCombat) => true,
            (DelayedKind::NextCombat, TurnStep::BeginCombat) => true,
            _ => false,
        };
        // Read before rebuilding: the take-and-rebuild below moves every live
        // entry out of the list and back — two memcpys of a ~500-byte
        // `DelayedTrigger` each — on every step of every turn, and a step on
        // which nothing matches (nearly all of them) leaves the list as it
        // was. PERF `(-257)`.
        if self.delayed_triggers.iter().any(&delayed_matches) {
            let mut keep: Vec<DelayedTrigger> = Vec::new();
            for dt in std::mem::take(&mut self.delayed_triggers) {
                if delayed_matches(&dt) {
                    delayed_to_fire.push((
                        dt.source,
                        dt.effect.clone(),
                        dt.controller,
                        dt.target.clone(),
                        dt.bound_subject.or_else(|| {
                            dt.bound_token.map(crate::game::effects::EntityRef::Permanent)
                        }),
                    ));
                    if !dt.fires_once {
                        keep.push(dt);
                    }
                } else {
                    keep.push(dt);
                }
            }
            self.delayed_triggers = keep;
        }

        // Build a single queue (delayed triggers first, then step
        // triggers; APNAP-sorted below) so `drain_trigger_queue` can surface
        // `Decision::ChooseTarget` for wants_ui controllers instead of
        // silently auto-targeting them.
        let mut queue: Vec<PendingTriggerPush> = Vec::new();
        for (source, effect, controller, captured_target, subject) in delayed_to_fire {
            let mode = self.pick_trigger_mode(&effect, source, controller);
            // Delayed triggers may have captured a target at registration
            // time (e.g. Pact's "lose the game"). If so, push immediately
            // with that target — we already passed the targeting moment.
            if captured_target.is_some() {
                self.push_pending_trigger_bound(
                    PendingTriggerPush {
                        from_mana_ability: false,
                        x_value: 0,
                        converged_value: 0,
                        mana_spent: 0,
                    actor: None,
                        source,
                        controller,
                        effect,
                        subject,
                        event_amount: 0,
                        mode,
                        intervening_if: None,
                    },
                    captured_target,
                );
                continue;
            }
            queue.push(PendingTriggerPush {
                from_mana_ability: false,
                x_value: 0,
                converged_value: 0,
                mana_spent: 0,
                    actor: None,
                source,
                controller,
                effect,
                subject,
                event_amount: 0,
                mode,
                intervening_if: None,
            });
        }
        for (source, effect, controller, intervening_if, actor) in triggers_with_filter {
            let mode = self.pick_trigger_mode(&effect, source, controller);
            queue.push(PendingTriggerPush {
                from_mana_ability: false,
                x_value: 0,
                converged_value: 0,
                mana_spent: 0,
                    actor,
                source,
                controller,
                effect,
                subject: None,
                event_amount: 0,
                mode,
                intervening_if,
            });
        }
        // CR 603.3b — APNAP order: the active player's triggers push first
        // (resolving last); the stable sort keeps battlefield order within a
        // controller. Ranked by `apnap_sort` (turn order, so Aeon Engine
        // reversals and departed seats count), not seat index.
        if queue.len() > 1 {
            let order = self.apnap_sort((0..self.players.len()).collect());
            let apnap_rank = |seat: usize| order.iter().position(|&s| s == seat).unwrap_or(usize::MAX);
            queue.sort_by_key(|t| apnap_rank(t.controller));
        }
        self.drain_trigger_queue(queue);
    }

    /// CR 715.2b — a Saga entering the battlefield gets its first lore
    /// counter. CR 702.155 (Read Ahead): a read-ahead Saga instead enters with
    /// a chosen number of lore counters (1..final chapter), firing only the
    /// chosen chapter. Non-read-ahead Sagas defer to [`saga_advance`].
    /// CR 715.2d / 715.3c / 715.4 — a Saga "with one or more chapter
    /// abilities": one that lost all abilities (Urza's Saga under Blood Moon)
    /// has none, so it gets no lore counter, fires no chapter, isn't sacrificed.
    pub(crate) fn saga_has_chapters(&self, c: &CardInstance) -> bool {
        !c.definition.saga_chapters.is_empty() && !self.lost_all_abilities(c.id)
    }

    pub(crate) fn saga_enter_advance(&mut self, card_id: CardId) {
        let Some(card) = self.battlefield.find_by_id(card_id) else {
            return;
        };
        if !self.saga_has_chapters(card) || card.definition.keywords.has_kw(&crate::card::Keyword::BedtimeStory) {
            return;
        }
        // Barbara Wright — "Sagas you control have read ahead".
        let granted = !card.definition.read_ahead && {
            let ctrl = card.controller;
            self.battlefield.iter().any(|c| {
                c.controller == ctrl
                    && self.live_statics(c)
                        .iter()
                        .any(|sa| matches!(sa.effect, crate::effect::StaticEffect::YourSagasHaveReadAhead))
            })
        };
        if !card.definition.read_ahead && !granted {
            self.saga_advance(card_id);
            return;
        }
        let final_ch = card
            .definition
            .saga_chapters
            .iter()
            .map(|(n, _)| *n)
            .max()
            .unwrap_or(1);
        let controller = card.controller;
        // Choose the starting chapter (1..=final). AutoDecider/tests answer
        // through the installed decider; the amount is clamped into range.
        let decision = crate::decision::Decision::ChooseAmount {
            source: card_id,
            max: final_ch,
            prompt: "Read ahead — choose a starting chapter".into(),
            kind: AmountKind::Upside,
        };
        let chosen = match self.decide_for(controller, &decision) {
            crate::decision::DecisionAnswer::Amount(n) => n.clamp(1, final_ch),
            _ => 1,
        };
        // CR 614.16 — "enters with" is a placement: Doubling Season doubles the
        // chosen number, and the chapter that triggers is the total's (CR
        // 702.155c).
        let chosen = self.place_counters(card_id, crate::card::CounterType::Lore, chosen);
        if chosen == 0 {
            return;
        }
        self.note_lore_counters(card_id, controller, chosen);
        let effects: Vec<Effect> = self
            .battlefield
            .find_by_id(card_id)
            .map(|card| {
                card.definition
                    .saga_chapters
                    .iter()
                    .filter(|(n, _)| *n == chosen)
                    .map(|(_, e)| e.clone())
                    .collect()
            })
            .unwrap_or_default();
        let mut queue: Vec<PendingTriggerPush> = Vec::new();
        for effect in self.repeat_fires(effects, |_| (controller, card_id)) {
            let mode = self.pick_trigger_mode(&effect, card_id, controller);
            queue.push(PendingTriggerPush {
                from_mana_ability: false,
                x_value: 0,
                converged_value: 0,
                mana_spent: 0,
                    actor: None,
                source: card_id,
                controller,
                effect,
                subject: None,
                event_amount: 0,
                mode,
                intervening_if: None,
            });
        }
        self.drain_trigger_queue(queue);
    }

    /// CR 714.3 — a lore counter is a counter its controller put there.
    fn note_lore_counters(&mut self, card_id: CardId, seat: usize, count: u32) {
        if count > 0 {
            self.scratch.pending_cost_events.push(GameEvent::CounterAdded {
                card_id, counter_type: crate::card::CounterType::Lore, count, placer: Some(seat),
            });
        }
    }

    /// CR 715 — put a lore counter on a Saga and fire the chapter ability/ies
    /// for the new lore-counter total. Called on ETB (chapter I) and as a
    /// turn-based action at the start of the controller's precombat main.
    pub fn saga_advance(&mut self, card_id: CardId) {
        use crate::card::CounterType::Lore;
        let Some(card) = self.battlefield.find_by_id(card_id) else {
            return;
        };
        if !self.saga_has_chapters(card) || self.counters_locked_on(card_id) {
            return;
        }
        let (before, seat) = (card.counter_count(Lore), card.controller);
        // CR 715.3a-b / 614.16 — the lore counter is a counter placement, so
        // the replacements apply: under Doubling Season a Saga gets two and
        // its next two chapters trigger (Doubling Season's 2018 ruling).
        let n = self.scaled_counter_count_on(card_id, Lore, 1);
        if let Some(card) = self.battlefield.find_by_id_mut(card_id) {
            card.add_counters(Lore, n);
        }
        self.note_lore_counters(card_id, seat, n);
        self.saga_chapters_crossed(card_id, before, before + n);
    }

    /// CR 904.9 — "set a scheme in motion": move the top card of `seat`'s
    /// scheme deck face up into the command zone and fire its
    /// `EventKind::SetInMotion` triggers. A turn-based action; it doesn't use
    /// the stack itself. No-ops on an empty scheme deck.
    pub fn set_scheme_in_motion(&mut self, seat: usize) -> Option<CardId> {
        let locked = |pl: &crate::player::Player| pl.schemes_locked_turn == Some(self.turn_number);
        if self.players[seat].scheme_deck.is_empty() || self.players.iter().any(|pl| locked(pl)) {
            return None;
        }
        let scheme = self.players[seat].scheme_deck.remove(0);
        let id = scheme.id;
        self.players[seat].command.push(scheme);
        self.offboard_keyword_grants = true;
        self.fire_scheme(seat, id);
        Some(id)
    }

    /// "The next time you would set a scheme in motion, set three in motion
    /// instead": how many this time is, the next one being one again.
    pub(crate) fn take_schemes_this_time(&mut self, seat: usize) -> u32 {
        if self.players[seat].schemes_next_time == 0 { 1 } else { std::mem::take(&mut self.players[seat].schemes_next_time) }
    }

    /// The "when you set this scheme in motion" triggers of the face-up scheme `id`.
    pub(crate) fn fire_scheme(&mut self, seat: usize, id: CardId) {
        let Some(scheme) = self.players[seat].command.iter().find(|c| c.id == id) else { return };
        let triggers: Vec<Effect> = scheme
            .definition
            .triggered_abilities
            .iter()
            .filter(|t| t.event.kind == EventKind::SetInMotion)
            .map(|t| t.effect.clone())
            .collect();
        let queue: Vec<PendingTriggerPush> = triggers
            .into_iter()
            .map(|effect| {
                let mode = self.pick_trigger_mode(&effect, id, seat);
                PendingTriggerPush {
                    from_mana_ability: false,
                    x_value: 0,
                    converged_value: 0,
                    mana_spent: 0,
                    actor: None,
                    source: id,
                    controller: seat,
                    effect,
                    subject: None,
                    event_amount: 0,
                    mode,
                    intervening_if: None,
                }
            })
            .collect();
        if !queue.is_empty() {
            self.drain_trigger_queue(queue);
        }
    }

    /// CR 901.9 — the roll-the-planar-die special action. Legal only while the
    /// active player has priority on an empty stack in their own main phase;
    /// costs {N} for the Nth roll of the turn. A blank face does nothing, chaos
    /// fires every face-up plane's chaos trigger, and the Planeswalker symbol
    /// planeswalks (CR 901.9a–c).
    pub fn roll_planar_die(&mut self) -> Result<Vec<GameEvent>, GameError> {
        let seat = self.active_player_idx;
        if self.priority.player_with_priority != seat {
            return Err(GameError::NotYourPriority);
        }
        if !self.stack.is_empty()
            || !matches!(self.step, TurnStep::PreCombatMain | TurnStep::PostCombatMain)
        {
            return Err(GameError::WrongStep { actual: self.step });
        }
        let surcharge = self.players[seat].planar_die_rolls_this_turn;
        self.try_pay_with_auto_tap_queued(seat, &crate::mana::cost(&[crate::mana::generic(surcharge)]))?;
        self.players[seat].planar_die_rolls_this_turn = surcharge.saturating_add(1);
        // CR 901.9d — the planar die fires "whenever you roll dice" triggers
        // but has no numeric result, so `last_die_roll` is left alone.
        let face = self.planar_die_face(seat);
        // CR 901.9d — no numeric result, so the reported high is 0.
        let mut events = vec![GameEvent::DiceRolled { player: seat, count: 1, high: 0 }];
        self.planar_die_came_up(seat, face, &mut events);
        Ok(events)
    }

    /// The face-up plane / phenomenon cards in the command zone (CR 901.4).
    pub fn face_up_planes(&self) -> Vec<CardId> {
        self.players
            .iter()
            .flat_map(|p| p.command.iter())
            .filter(|c| c.definition.is_plane() || c.definition.is_phenomenon())
            .map(|c| c.id)
            .collect()
    }

    /// CR 901.6 — the planar controller: normally the active player, but the
    /// owner of the face-up plane when the active player has no planar deck of
    /// their own (a two-player game where only one seat brought one).
    pub fn planar_controller(&self) -> usize {
        if self.cold.planar.communal {
            return self.active_player_idx;
        }
        if !self.players[self.active_player_idx].planar_deck.is_empty()
            || self.players[self.active_player_idx]
                .command
                .iter()
                .any(|c| c.definition.is_plane() || c.definition.is_phenomenon())
        {
            return self.active_player_idx;
        }
        // The face-up plane's owner before any other seat with a deck: a
        // departed active player's heir (CR 311.5) turned theirs up.
        self.players
            .iter()
            .position(|p| p.command.iter().any(|c| c.definition.is_plane() || c.definition.is_phenomenon()))
            .or_else(|| self.players.iter().position(|p| !p.planar_deck.is_empty()))
            .unwrap_or(self.active_player_idx)
    }

    /// CR 901.5 — turn the top of `seat`'s planar deck face up as the starting
    /// plane, skipping phenomena to the bottom. No abilities trigger.
    pub fn set_starting_plane(&mut self, seat: usize) -> Option<CardId> {
        for _ in 0..self.players[seat].planar_deck.len() {
            let card = self.players[seat].planar_deck.remove(0);
            if card.definition.is_plane() {
                let id = card.id;
                self.players[seat].command.push(card);
                self.offboard_keyword_grants = true;
                self.sync_planar_controller();
                return Some(id);
            }
            self.players[seat].planar_deck.push(card);
        }
        None
    }

    /// CR 701.31 / 901.11 — `seat` planeswalks: every face-up plane fires its
    /// "when you planeswalk away from this" triggers and goes to the bottom of
    /// its owner's planar deck, then the top of `seat`'s planar deck is turned
    /// face up. A phenomenon turned up this way fires its encounter trigger;
    /// `sweep_finished_phenomena` planeswalks again once that leaves the stack.
    pub fn planeswalk(&mut self, seat: usize) -> Option<CardId> {
        // Susan Foreman's replacement looks at the deck as it stands.
        self.order_top_two_planes(seat);
        let mut queue: Vec<PendingTriggerPush> = Vec::new();
        self.leave_planes(seat, &mut queue);
        let turned = (!self.players[seat].planar_deck.is_empty()).then(|| {
            let card = self.players[seat].planar_deck.remove(0);
            self.turn_up_plane(seat, card, &mut queue)
        });
        if !queue.is_empty() {
            self.drain_trigger_queue(queue);
        }
        turned
    }

    /// CR 311.6 / 901.11: the face-up planes go to the bottom of their owners' planar decks.
    pub(crate) fn leave_planes(&mut self, seat: usize, queue: &mut Vec<PendingTriggerPush>) {
        self.planar_holds_end();
        // Chaotic Aether lasts until someone walks away from a *plane*.
        if self.cold.planar.blanks_are_chaos && self.command_zone_sources().any(|c| c.definition.is_plane()) {
            self.cold.planar.blanks_are_chaos = false;
        }
        for id in self.face_up_planes() {
            for owner in 0..self.players.len() {
                let Some(pos) = self.players[owner].command.iter().position(|c| c.id == id) else {
                    continue;
                };
                let mut card = self.players[owner].command.remove(pos);
                queue.extend(self.planar_trigger_pushes(
                    &card,
                    EventKind::PlaneswalkedAwayFrom,
                    seat,
                ));
                // What the farewell reads off the plane (Mount Keralia's pressure).
                if queue.iter().any(|t| t.source == id) && !card.counters.is_empty() {
                    self.leaves_bf_lki.insert(id, card.clone());
                }
                // CR 311.6 / 312.6 — turned face down, it is a new object:
                // Naar Isle comes back round with no flame counters.
                card.enter_as_new_object();
                card.counters.clear();
                self.players[owner].planar_deck.push(card);
                break;
            }
        }
    }

    /// Turn `card`, off `seat`'s planar deck, face up: `seat` planeswalks to it.
    pub(crate) fn turn_up_plane(&mut self, seat: usize, card: CardInstance, queue: &mut Vec<PendingTriggerPush>) -> CardId {
        let id = card.id;
        queue.extend(self.planar_trigger_pushes(&card, EventKind::Encountered, seat));
        self.players[seat].command.push(card);
        self.offboard_keyword_grants = true;
        self.turn.planeswalked_to.push(id);
        self.sync_planar_controller();
        id
    }

    /// CR 901.9b — chaos ensues: every face-up plane's chaos trigger goes on
    /// the stack, controlled by `roller`.
    pub fn chaos_ensues(&mut self, roller: usize) {
        let cards: Vec<CardInstance> = self
            .players
            .iter()
            .flat_map(|p| p.command.iter())
            .filter(|c| c.definition.is_plane() || c.definition.is_phenomenon())
            .cloned()
            .collect();
        let queue: Vec<PendingTriggerPush> = cards
            .iter()
            .flat_map(|c| self.planar_trigger_pushes(c, EventKind::ChaosEnsues, roller))
            .collect();
        if !queue.is_empty() {
            self.drain_trigger_queue(queue);
        }
    }

    /// The `kind`-keyed triggered abilities of a plane / phenomenon card,
    /// packaged for `drain_trigger_queue` under `controller`.
    pub(crate) fn planar_trigger_pushes(
        &mut self,
        card: &CardInstance,
        kind: EventKind,
        controller: usize,
    ) -> Vec<PendingTriggerPush> {
        let effects: Vec<Effect> = card
            .definition
            .triggered_abilities
            .iter()
            .filter(|t| t.event.kind == kind)
            .map(|t| t.effect.clone())
            .collect();
        effects
            .into_iter()
            .map(|effect| {
                let mode = self.pick_trigger_mode(&effect, card.id, controller);
                PendingTriggerPush {
                    from_mana_ability: false,
                    x_value: 0,
                    converged_value: 0,
                    mana_spent: 0,
                    actor: None,
                    source: card.id,
                    controller,
                    effect,
                    subject: None,
                    event_amount: 0,
                    mode,
                    intervening_if: None,
                }
            })
            .collect()
    }

    /// CR 704.6f — a face-up phenomenon whose encounter trigger has left the
    /// stack makes its controller planeswalk. Checked where finished schemes
    /// are swept.
    pub(crate) fn sweep_finished_phenomena(&mut self) -> Option<GameEvent> {
        // Both this and `sweep_finished_schemes` only ever act on cards in a
        // command zone, and `check_state_based_actions` calls both on every
        // sweep. One length check per seat instead of a `flat_map` + `collect`
        // over the whole zone list: outside Planechase/Archenemy every command
        // zone is empty for the whole game.
        if self.command_zones_are_empty() {
            return None;
        }
        let phenomena: Vec<CardId> = self
            .players
            .iter()
            .flat_map(|p| p.command.iter())
            .filter(|c| c.definition.is_phenomenon())
            .map(|c| c.id)
            .collect();
        if phenomena.is_empty()
            || self.stack.iter().any(|item| {
                matches!(item, StackItem::Trigger { source, .. } if phenomena.contains(source))
            })
        {
            return None;
        }
        let player = self.planar_controller();
        self.planeswalk(player).map(|card_id| GameEvent::Planeswalked { player, card_id })
    }

    /// The presence gate the two command-zone sweeps share.
    pub(crate) fn command_zones_are_empty(&self) -> bool {
        self.players.iter().all(|p| p.command.is_empty())
    }

    /// CR 701.33 / 904.10 — abandon a face-up scheme: off the command zone and
    /// onto the bottom of its owner's scheme deck.
    pub(crate) fn abandon_scheme(&mut self, scheme: CardId) {
        for seat in 0..self.players.len() {
            if let Some(pos) = self.players[seat].command.iter().position(|c| c.id == scheme) {
                let mut card = self.players[seat].command.remove(pos);
                // Turned face down, it is a new object, as a plane is (CR 311.6): no doom counters, nobody chosen.
                card.enter_as_new_object();
                card.counters.clear();
                card.chosen_player = None;
                self.players[seat].scheme_deck.push(card);
                return;
            }
        }
    }

    /// CR 904.10 — a face-up non-ongoing scheme is abandoned the next time a
    /// player would receive priority, once no scheme trigger is on the stack.
    pub(crate) fn sweep_finished_schemes(&mut self) {
        // See `sweep_finished_phenomena` — and this gate goes *before* the
        // stack walk, whose predicate reads the command zones too.
        if self.command_zones_are_empty() {
            return;
        }
        if self.stack.iter().any(|item| self.stack_item_is_scheme_trigger(item)) {
            return;
        }
        let done: Vec<CardId> = self
            .players
            .iter()
            .flat_map(|p| p.command.iter())
            .filter(|c| c.definition.is_scheme() && !c.definition.is_ongoing_scheme())
            .map(|c| c.id)
            .collect();
        for id in done {
            self.abandon_scheme(id);
        }
    }

    /// Is this stack item a triggered ability whose source is a face-up scheme?
    fn stack_item_is_scheme_trigger(&self, item: &StackItem) -> bool {
        let StackItem::Trigger { source, .. } = item else { return false };
        self.players
            .iter()
            .flat_map(|p| p.command.iter())
            .any(|c| c.id == *source && c.definition.is_scheme())
    }

    /// CR 715.2b — "when one or more lore counters are put onto this Saga, if
    /// the number of lore counters on it was less than N and became at least
    /// N, [effect]". Fires every chapter whose threshold the count just
    /// crossed, in chapter order, so a proliferate or a doubled placement
    /// doesn't skip a chapter. Called from `saga_advance` and from every
    /// generic lore-counter placement.
    pub(crate) fn saga_chapters_crossed(&mut self, card_id: CardId, before: u32, after: u32) {
        if after <= before {
            return;
        }
        self.wake_lore_counter_grants(card_id);
        let Some(card) = self.battlefield.find_by_id(card_id).filter(|c| self.saga_has_chapters(c)) else {
            return;
        };
        let controller = card.controller;
        let final_ch = card.definition.saga_chapters.iter().map(|(n, _)| *n).max().unwrap_or(0);
        let mut chapters: Vec<(u32, Effect)> = card
            .definition
            .saga_chapters
            .iter()
            .filter(|(n, _)| *n > before && *n <= after)
            .map(|(n, e)| (*n, e.clone()))
            .collect();
        chapters.sort_by_key(|(n, _)| *n);
        let mut queue: Vec<PendingTriggerPush> = Vec::new();
        for (n, mut effect) in self.repeat_fires(chapters, |_| (controller, card_id)) {
            // CR 715.2e — the final chapter announces its own resolution, for
            // "whenever the final chapter ability of a Saga you control
            // resolves" (Narci, Fable Singer; Tom Bombadil).
            if n == final_ch {
                // First, so the mana value is the Saga's before the chapter
                // can exile or flip it (Esper Terra's IV returns as Terra).
                effect = Effect::Seq(vec![Effect::SagaFinalChapterResolved, effect]);
                self.scratch.pending_cost_events.push(GameEvent::Acted {
                    act: crate::effect::KeywordAct::FinalChapterTriggered,
                    player: controller,
                    card_id,
                });
            }
            let mode = self.pick_trigger_mode(&effect, card_id, controller);
            queue.push(PendingTriggerPush {
                from_mana_ability: false,
                x_value: 0,
                converged_value: 0,
                mana_spent: 0,
                    actor: None,
                source: card_id,
                controller,
                effect,
                subject: None,
                event_amount: 0,
                mode,
                intervening_if: None,
            });
        }
        if !queue.is_empty() {
            self.drain_trigger_queue(queue);
        }
    }

    // ── Stack resolution ──────────────────────────────────────────────────────

    /// CR 104.4b / 733.4 — how many consecutive triggered-ability resolutions
    /// may leave the game-state fingerprint untouched before the loop is
    /// declared mandatory and the game a draw. Set well above any legitimate
    /// trigger chain (storm counts, cascade webs) so it only fires on a real
    /// loop.
    pub const MANDATORY_LOOP_DRAW_REPEATS: u32 = 400;

    /// CR 104.4b / 733.4 — the longest loop, in trigger resolutions, the
    /// watchdog can see: a chain that has not returned the fingerprint to its
    /// anchor within this many resolutions re-anchors on its latest state.
    /// The found loop (two Portable Holes and a mandatory Relic-Warder) has
    /// period 3; two of each would be 6.
    pub const MANDATORY_LOOP_MAX_PERIOD: u32 = 8;

    /// CR 733.3 — how many times the *same* free activation (`{0}:` with no
    /// cost line) may be repeated without the game-state fingerprint moving
    /// before it's rejected. A fragmented loop is broken by a different game
    /// choice, not by a draw, so this is a rejection rather than 104.4b's
    /// `game_over`. Set far above any legitimate repeat.
    pub const FREE_ACTIVATION_REPEAT_CAP: u32 = 50;

    /// CR 104.4 — how many times a whole turn may return the game to the same
    /// state before the game is a draw. With the commonest period (2, one
    /// turn each seat) this is 50 turns in which no life total, zone size,
    /// permanent, counter or dungeon room moved at all — a game that is over
    /// in every sense but the bookkeeping. A real board that stalls still
    /// mills a card a turn, so its library size moves and it never anchors.
    pub const NO_PROGRESS_DRAW_REPEATS: u32 = 12;

    /// Sample one turn in this many. A loop of period `p` sampled every `k`
    /// turns has period `p / gcd(p, k)` in sample space, which for `k = 4` and
    /// every `p` up to [`NO_PROGRESS_MAX_PERIOD`](Self::NO_PROGRESS_MAX_PERIOD)
    /// stays inside the visible period — so sampling costs only latency.
    pub const NO_PROGRESS_SAMPLE_EVERY: u32 = 4;

    /// The longest turn-loop this can see, in turns, before it re-anchors on
    /// the latest state — [`MANDATORY_LOOP_MAX_PERIOD`](Self::MANDATORY_LOOP_MAX_PERIOD)'s
    /// role one level up. Two seats alternating is period 2; four seats, 4.
    ///
    /// ⚠ Priced and not moved (2026-09-13): `all` 1159 survived the cap
    /// because its digest stream was aperiodic (one permanent's tap), not
    /// because this was too small — more budget didn't converge, and raising
    /// this (or lowering
    /// [`NO_PROGRESS_DRAW_REPEATS`](Self::NO_PROGRESS_DRAW_REPEATS)) would
    /// only change which board survives. The fix was to stop digesting
    /// `tapped` on the turn watch. A periodicity detector
    /// can't be tuned into seeing an aperiodic stream: when one shows up, ask
    /// which field makes it aperiodic and whether that field is progress.
    /// `fresh_seed_sweep.sh`'s header has the numbers.
    pub const NO_PROGRESS_MAX_PERIOD: u32 = 8;

    /// The turn the watch starts sampling on. Bot probes end turns on clones
    /// too, and a digest per turn cost +0.167 % of `cube`; a draw needs
    /// [`NO_PROGRESS_DRAW_REPEATS`](Self::NO_PROGRESS_DRAW_REPEATS) returns,
    /// so none can happen before turn 48 anyway, and sampling from 30 costs
    /// one compare on turns that couldn't be in a loop.
    pub const NO_PROGRESS_WATCH_FROM_TURN: u32 = 30;

    /// CR 733.3 guard — reject an activation that repeats a loop. Called before
    /// any cost is paid, so a rejected activation leaves no trace.
    ///
    /// The watch is `(source, ability)` plus [`activation_fingerprint`], and it
    /// fires when the same ability is announced
    /// [`FREE_ACTIVATION_REPEAT_CAP`](Self::FREE_ACTIVATION_REPEAT_CAP) times
    /// with nothing but the stack moving.
    ///
    /// ⚠ Three past bugs (found by the robustness grid's `abilarms` pilot)
    /// that made the cap unreachable — don't reintroduce them:
    /// * hashing [`loop_fingerprint`](Self::loop_fingerprint), which counts
    ///   the stack, so no announcement matched the last (Blinking Spirit
    ///   stacked 49,905 copies);
    /// * watching only `is_free()` abilities — a cost spelled in the effect is
    ///   paid at resolution (Greater Good: 49,427 copies). The question is
    ///   whether the state moved, not the printed cost;
    /// * a mana ability resetting the watch (Basalt Monolith paying its own
    ///   untap). The caller skips mana abilities (CR 602.2b: part of the cost).
    ///
    /// The fingerprint is computed only when the key repeats (PERF `(-220)`):
    /// a reset stores `n == 0` ("pending"), which counts as unchanged on the
    /// next same-key announcement. A repeat whose first two announcements saw
    /// different states is refused one announcement earlier than before.
    ///
    /// [`activation_fingerprint`]: Self::activation_fingerprint
    pub(crate) fn check_free_activation_loop(
        &mut self,
        card_id: CardId,
        ability_index: usize,
    ) -> Result<(), GameError> {
        let key = Some((card_id, ability_index as u32));
        let (fp, prev_key, n) = self.free_activation_watch;
        if prev_key != key {
            self.free_activation_watch = (0, key, 0);
            return Ok(());
        }
        let now = self.activation_fingerprint();
        if n == 0 {
            self.free_activation_watch = (now, key, 2);
        } else if fp == now {
            if n >= Self::FREE_ACTIVATION_REPEAT_CAP {
                return Err(GameError::LoopMustBeBroken);
            }
            self.free_activation_watch.2 = n + 1;
        } else {
            self.free_activation_watch = (now, key, 1);
        }
        Ok(())
    }

    /// [`loop_fingerprint`](Self::loop_fingerprint) for the *announcement* side:
    /// the stack is left out because announcing is what grows it, and the mana
    /// pools are folded in because paying mana is the commonest way an
    /// activation moves the state without touching a zone.
    fn activation_fingerprint(&self) -> u64 {
        self.fingerprint(false)
    }

    pub fn resolve_top_of_stack(&mut self) -> Result<Vec<GameEvent>, GameError> {
        // A spell resolution consumed a cast, so only abilities can loop with
        // nothing spent: every triggered ability, plus activations whose cost
        // line is empty (`{0}:` with no tap/sac/cap — `ActivatedAbility::is_free`).
        let was_trigger = match self.stack.last() {
            Some(StackItem::Trigger { activated: false, .. }) => true,
            Some(StackItem::Trigger { source, activated: true, .. }) => self
                .find_card_anywhere(*source)
                .is_some_and(|c| c.definition.activated_abilities.iter().any(|a| a.is_free())),
            _ => false,
        };
        let (depth_before, board_before) = (self.stack.len(), self.battlefield.len());
        if self.commanded.is_some() {
            self.command_takes_hold();
        }
        let mut events = self.resolve_top_of_stack_inner()?;
        if self.commanded.is_some() {
            self.command_lets_go();
        }
        if self.triggers_held() && self.pending_decision.is_none() {
            self.flush_held_triggers();
        }
        // The growing-loop watch rides in the high halves of the exact watch's
        // two counters and its trough in `.2`'s bits 4..16 above `since`
        // (`GameState` has no room for a field of its own).
        const _: () = assert!(GameState::MANDATORY_LOOP_MAX_PERIOD < 0xF);
        let (w1, w2) = (self.mandatory_loop_watch.1, self.mandatory_loop_watch.2);
        self.mandatory_loop_watch.1 = w1 & 0xFFFF;
        self.mandatory_loop_watch.2 = w2 & 0xF;
        // Counters are growth too (Heliod + lifelinking Shalai + Pariah add
        // one every cycle; pod seed 196001) — read only for a trigger. So is
        // life lost by a seat that can't lose at 0 or less (Platinum Angel;
        // Vito + Exquisite Blood, CR 104.4b, pod seed 924354): a runaway
        // number, not progress. So is life gained past `RUNAWAY_LIFE` (Vito +
        // Bloodthirsty Conqueror against a Wedding Ring copy that re-gains its
        // last opponent's loss first; pod seed 31095).
        let grew = self.battlefield.len() > board_before
            || (was_trigger
                && events.iter().any(|e| match *e {
                    GameEvent::CounterAdded { .. } => true,
                    GameEvent::LifeLost { player, .. } => {
                        self.players.get(player).is_some_and(|p| p.is_alive() && p.life <= 0)
                    }
                    GameEvent::LifeGained { player, .. } => {
                        self.players.get(player).is_some_and(|p| p.life > super::growth_loop::RUNAWAY_LIFE)
                    }
                    _ => false,
                }));
        let grow = self.note_growth_loop(
            was_trigger,
            depth_before,
            grew,
            (w2 >> 16, w1 >> 16, (w2 >> 4) & super::growth_loop::TROUGH_MAX),
            &mut events,
        );
        let mut long_chain = false;
        if was_trigger && self.game_over.is_none() {
            // The watch holds an *anchor* and counts resolutions returning to
            // it; comparing only with the previous resolution saw period-1
            // loops only (two Portable Holes + Leonin Relic-Warder cycled
            // three boards for 6,000 actions). A chain that hasn't returned
            // within `MANDATORY_LOOP_MAX_PERIOD` is progress and re-anchors.
            let (anchor, repeats, since) = self.mandatory_loop_watch;
            // PERF `(-344)` — the digest's scalar head first, its O(board)
            // tail only when the head can't settle it. `fp_mix` is injective
            // in its accumulator, so a moved head means a moved digest, and
            // that branch (anchor set, `since` inside the period) is
            // `since + 1`, which never reads the digest.
            let head = self.fingerprint_head(true, self.turn_number, false, true);
            let settled_by_head =
                anchor != 0 && since < Self::MANDATORY_LOOP_MAX_PERIOD && head != self.mandatory_loop_head;
            if settled_by_head {
                // The audit that keeps the shortcut honest, `(-303)`'s point 2:
                // under `debug-assertions` the full digest still runs and must
                // disagree with the anchor. The suite and every sweep cell are
                // the ratchet.
                debug_assert_ne!(
                    self.fingerprint_tail(head, false),
                    anchor,
                    "loop-watch head shortcut skipped a digest that DID match the anchor",
                );
                self.mandatory_loop_watch.2 = since + 1;
            } else {
                let fp = self.fingerprint_tail(head, false);
                if fp == anchor {
                    let repeats = repeats + 1;
                    self.mandatory_loop_watch = (anchor, repeats, 0);
                    if repeats >= Self::MANDATORY_LOOP_DRAW_REPEATS {
                        self.game_over = Some(None);
                        events.push(GameEvent::GameOver { winner: None });
                    }
                } else if anchor == 0 || since >= Self::MANDATORY_LOOP_MAX_PERIOD {
                    long_chain = anchor != 0;
                    self.mandatory_loop_watch = (fp, 0, 0);
                    self.mandatory_loop_head = head;
                } else {
                    self.mandatory_loop_watch.2 = since + 1;
                }
            }
        } else {
            self.mandatory_loop_watch = (0, 0, 0);
        }
        self.mandatory_loop_watch.1 |= grow.1 << 16;
        self.mandatory_loop_watch.2 |= grow.0 << 16 | grow.2 << 4;
        self.note_drain_loop(was_trigger, long_chain);
        Ok(events)
    }

    /// The digest behind both loop watchdogs; `with_stack` is the difference.
    /// The resolution watch (CR 104.4b) includes the stack — a re-pushing
    /// chain returns to the same depth, so a moving depth is progress. The
    /// announcement watch (CR 733.3) must not, since announcing grows the
    /// stack. Mana pools are mixed on the announcement side only.
    fn fingerprint(&self, with_stack: bool) -> u64 {
        self.fingerprint_as(with_stack, self.turn_number, false)
    }

    /// The game-state digest the three watchdogs compare: everything a
    /// progressing chain would move (life, zone sizes, counters, stack
    /// shape). Deliberately coarse — a false negative only misses a draw; a
    /// false positive would end a live game.
    ///
    /// Mixed with SplitMix64's finalizer ([`fp_mix`]): full avalanche in ten
    /// instructions, where SipHash cost 0.78 % of `sos` (fifty-ninth tip);
    /// `fxhash` is a map hasher, not collision-resistant. Split into
    /// [`fingerprint_head`](Self::fingerprint_head) /
    /// [`fingerprint_tail`](Self::fingerprint_tail) for PERF `(-344)`.
    ///
    /// `turn` is the turn to mix (the turn watch passes `0`: a whole-turn
    /// loop moves the real number every cycle). `player_counters` is the turn
    /// watch's flag: it adds energy, experience and dungeon room (progress a
    /// turn can make with every zone still) and drops saturated life and
    /// tapped-ness (progress within a turn but not across one). The other two
    /// digests keep their historical field lists.
    fn fingerprint_as(&self, with_stack: bool, turn: u32, player_counters: bool) -> u64 {
        let h = self.fingerprint_head(with_stack, turn, player_counters, true);
        self.fingerprint_tail(h, player_counters)
    }

    /// The scalar half of [`fingerprint_as`](Self::fingerprint_as): turn,
    /// stack depth, per-seat totals and the two zone lengths. Because
    /// [`fp_mix`] is injective in its accumulator, an unequal head proves an
    /// unequal digest. `with_life: false` leaves life totals out (the CR 733.2
    /// drain watch, `drain_shortcut.rs`, reads them separately).
    pub(crate) fn fingerprint_head(&self, with_stack: bool, turn: u32, player_counters: bool, with_life: bool) -> u64 {
        // ⚠ A life total past the saturation band is a state ("can't be
        // killed"), not a number: `all` 1159 (Beacon of Immortality + an
        // extort) drained 1 a turn off a saturated seat and the turn watch
        // never settled, running to the action cap. Clamp to
        // `SCALE_CEILING * 1_000` (what `cap_diagnosis` calls saturated) —
        // on the turn watch only (`player_counters`).
        let life_of = |p: &crate::player::Player| -> i32 {
            let band = crate::player::SCALE_CEILING.saturating_mul(1_000);
            if player_counters && p.life > band { band } else { p.life }
        };
        let mut h = fp_mix(0, fp_pair(turn, if with_stack { self.stack.len() as u32 } else { 0 }));
        for p in &self.players {
            h = fp_mix(h, fp_pair(if with_life { life_of(p) as u32 } else { 0 }, p.hand.len() as u32));
            h = fp_mix(h, fp_pair(p.library.len() as u32, p.graveyard.len() as u32));
            if with_stack {
                h = fp_mix(h, u64::from(p.poison_counters));
            } else {
                h = fp_mix(h, fp_pair(p.poison_counters, p.mana_pool.total()));
                h = fp_mix(h, u64::from(p.mana_pool.colorless_amount()));
            }
            if player_counters {
                h = fp_mix(h, fp_pair(p.energy, p.experience));
                h = fp_mix(h, u64::from(p.dungeon.as_ref().map_or(0, |(_, room)| *room as u32 + 1)));
            }
        }
        fp_mix(h, fp_pair(self.exile.len() as u32, self.battlefield.len() as u32))
    }

    /// The per-permanent half, chained onto [`fingerprint_head`]'s value.
    pub(crate) fn fingerprint_tail(&self, head: u64, player_counters: bool) -> u64 {
        let mut h = head;
        // ⚠ Which permanents are tapped at end of turn is bookkeeping, not
        // progress, and it alone kept `all` 1159 running to the action cap:
        // after the life clamp its two states differed only in one tap, in
        // runs just longer than `NO_PROGRESS_MAX_PERIOD`. Dropped on the turn
        // watch only (`player_counters`); within a turn a tap is a real move.
        //
        // ⚠ The same shape remains in `c.id`: a board that replaces a
        // permanent with an identical new object each turn (token made and
        // sacrificed, a CR 400.7 blink) never returns to its anchor. Pinned
        // in `cr_104_4_the_turn_digest_reads_progress_and_not_bookkeeping`
        // and NOT fixed — no board has needed it, and keying definitions
        // instead changes what the digest means. Fix only with a board in
        // hand and a negative control.
        let tap_bit = u64::from(!player_counters);
        for c in &self.battlefield {
            // One word a permanent — id, tapped and a 30-bit damage — and a
            // second, tagged in bit 63, only when the permanent carries
            // counters or a damage total the field cannot hold. A permanent
            // word never sets bit 63, so the stream parses back into
            // permanents uniquely: the extra word is *distinguishable* from
            // the next permanent's, which is what keeps two boards from ever
            // sharing a stream (PERF `(-179)`).
            let counters = c.counter_sum();
            let head = u64::from(c.id.0) | ((u64::from(c.tapped) & tap_bit) << 32);
            // Damage past the printed toughness is not progress: a creature
            // still here with that much marked survives it (indestructible,
            // or pumped), and more of it changes nothing. Brash Taunter
            // wearing an opponent's Pariah, with that opponent the only legal
            // target, looped a mandatory trigger 5,697 times while its damage
            // climbed by 1 each lap, so the watchdog never saw the repeat
            // (CR 104.4b; seed 21091, game 48).
            let damage = c.damage.min(c.definition.toughness.max(1) as u32);
            if counters == 0 && damage < (1 << 30) {
                h = fp_mix(h, head | (u64::from(damage) << 33));
            } else {
                h = fp_mix(h, head);
                h = fp_mix(h, (1 << 63) | fp_pair(damage, counters));
            }
        }
        h
    }

    pub(crate) fn resolve_top_of_stack_inner(&mut self) -> Result<Vec<GameEvent>, GameError> {
        let Some(item) = self.stack.pop() else {
            return Ok(vec![]);
        };
        let mut events = vec![];
        // CR 701.27g — scoped to the resolution the Trigger arm is about to
        // start. Cleared here rather than at that arm's end so a suspended
        // resolution keeps it across the answer (the resume runs out of
        // `submit_decision`, not through here) and a spell can never read a
        // trigger's leftover. Guarded: the flag is false on essentially every
        // resolution, and an unguarded store unshares the whole scratch group.
        if self.scratch.named_opponent.is_some() {
            self.scratch.named_opponent = None;
        }
        if self.scratch.resolving_source_transformed {
            self.scratch.resolving_source_transformed = false;
        }

        match item {
            StackItem::Spell {
                card,
                caster,
                mut target,
                additional_targets,
                mode,
                x_value,
                converged_value,
                mana_spent,
                uncounterable: _,
            } => {
                let mut card = *card;
                // CR 400.7 / 607 — a card cast from exile was "exiled with" its
                // exiler only while it sat there; the cast read the link, and
                // the permanent or graveyard card it becomes is a new object.
                if card.exiled_with.is_some() {
                    card.exiled_with = None;
                }
                let card_id = card.id;
                let division = card.cast_division.clone();
                self.note_resolving_division(division, target.as_ref(), &additional_targets);
                self.note_resolving_opponent_picks(card.cast_opponent_picks, target.as_ref(), &additional_targets);
                // CR 706 — stash the copy-relevant fields before anything else
                // runs; a "copy this spell" rider resolves after the stack
                // entry is already popped (the Chain cycle).
                self.scratch.resolving_spell_snapshot =
                    Some(std::sync::Arc::new(crate::game::ResolvingSpell {
                        card_id,
                        definition: card.definition.arc(),
                        target: target.clone(),
                        additional_targets: additional_targets.clone(),
                        mode,
                        x_value,
                        cast_desert_mana: card.cast_desert_mana,
                        cast_cave_mana: card.cast_cave_mana,
                        squad_count: card.squad_count,
                        cast_snow_mana: card.cast_snow_mana,
                        cast_treasure_mana: card.cast_treasure_mana,
                        cast_artifact_mana: card.cast_artifact_mana,
                        cost_tapped: card.cost_tapped,
                        cast_choices: crate::game::spell_copy::CastChoices::of(&card),
                        counters: card.counters.iter().map(|(kind, n)| (*kind, *n)).collect(),
                    }));

                // CR 702.140 — a creature with mutate merges onto its host
                // permanent instead of entering on its own. If the host is no
                // longer a legal mutate target it enters as a normal creature
                // (CR 702.140i), so we only divert when the host is legal.
                if let Some((host_id, on_top)) = card.mutate_onto {
                    // CR 702.140a — the cast-time target rule again: a non-Human
                    // (current types) creature with the spell's owner.
                    let legal_host = self.battlefield.iter().any(|c| {
                        c.id == host_id
                            && c.owner == card.owner
                            && self.computed_is_creature(c)
                            && !self.permanent_has_creature_type(c.id, crate::card::CreatureType::Human)
                    }) && self.spell_target_legal(&card, caster, &Target::Permanent(host_id)).is_ok();
                    if legal_host {
                        let mut incoming = card;
                        incoming.mutate_onto = None;
                        let host = self
                            .battlefield
                            .find_by_id_mut(host_id)
                            .expect("legal_host verified");
                        host.apply_mutate(incoming, on_top);
                        for tc in self.temporary_copies.iter_mut().filter(|tc| tc.card == host_id) {
                            tc.in_pile = true;
                        }
                        events.push(GameEvent::Mutated { card_id: host_id });
                        // CR 702.140f — "Whenever this creature mutates" from
                        // every card in the merged pile (now unioned into the
                        // host's live definition).
                        let mutate_effects: Vec<Effect> = self
                            .battlefield
                            .find_by_id(host_id)
                            .map(|c| {
                                self.live_triggers(c)
                                    .iter()
                                    .filter(|t| {
                                        t.event.kind == EventKind::Mutated
                                            && matches!(t.event.scope, EventScope::SelfSource)
                                    })
                                    .map(|t| t.effect.clone())
                                    .collect()
                            })
                            .unwrap_or_default();
                        for effect in self.repeat_fires(mutate_effects, |_| (caster, host_id)) {
                            // CR 603.3d — a prompting caster names the targets.
                            if self.trigger_asks_targets(caster, &effect) {
                                self.queue_trigger_asking(crate::game::types::PendingTriggerPush {
                                source: host_id,
                                controller: caster,
                                effect,
                                subject: Some(crate::game::effects::EntityRef::Permanent(host_id)),
                                event_amount: 0,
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
                            // CR 702.16b — a pick protected from the host is passed over.
                            let auto_target = self.auto_target_for_trigger_xc(&effect, caster, &[host_id], 0, 0, host_id);
                            // CR 115.1c — "any number of target …" (Nethroi).
                            let additional =
                                self.auto_extra_targets_for(&effect, host_id, caster, auto_target.clone());
                            self.push_trigger_announced(
                                TriggerPush::new(host_id, caster, effect)
                                    .target(auto_target)
                                    .additional_targets(additional)
                                    .trigger_source(Some(
                                        crate::game::effects::EntityRef::Permanent(host_id),
                                    ))
                                    .build(),
                            );
                        }
                        self.check_state_based_actions_into(&mut events);
                        return Ok(events);
                    }
                }

                // CR 702.103e, 608.3b — a bestowed Aura whose target became illegal (hexproof, no
                // creature any more) stops being bestowed and enters as the creature it is.
                if card.bestowed
                    && let Some(t @ Target::Permanent(tid)) = &target
                    && !self.follows_its_commander(&card, *tid)
                    && (self.battlefield_find(*tid).is_none()
                        || !self.permanent_is_creature(*tid)
                        || self.spell_target_legal(&card, caster, t).is_err())
                {
                    card.bestowed = false;
                    target = None;
                }

                // CR 716 / 702.183 — while cast as its Adventure/Omen half the
                // card is its instant/sorcery half, so it resolves down the
                // spell path (not onto the battlefield) regardless of its
                // creature card type.
                let is_noncreature = card.casting_alt_half() || !self.computed_is_creature(&card);

                // CR 608.2b — an Aura spell re-checks its enchant target as
                // it tries to resolve; if the target is illegal (gone,
                // filter mismatch, granted Hexproof/Shroud) the spell
                // doesn't resolve — countered into its owner's graveyard,
                // never entering the battlefield (no ETB). Bestowed casts
                // are exempt: CR 702.103e resolves them as the creature.
                if card.definition.is_aura()
                    && !card.bestowed
                    && !card.casting_alt_half()
                    && let Some(t) = &target
                {
                    // Animate Dead's target is a graveyard card; its filter asks where it is.
                    let gone = !card.definition.enchants_a_graveyard_card()
                        && matches!(t, Target::Permanent(tid)
                            if self.battlefield_find(*tid).is_none() && !self.follows_its_commander(&card, *tid));
                    let filter_fail = card
                        .definition
                        .effect
                        .target_filter_for_slot_in_mode_kicked(0, mode, card.kicked)
                        .is_some_and(|f| {
                            // CR 601.2c — "as you cast it" isn't re-checked here.
                            let f = f.without_cast_only();
                            !self.evaluate_requirement_static(f, t, caster, Some(card.id))
                        });
                    // CR 702.16b — protection from the Aura's colour gained
                    // in response (Gods Willing against a Pacifism).
                    let untargetable = self.spell_target_legal(&card, caster, t).is_err();
                    if gone || filter_fail || untargetable {
                        if !card.is_token {
                            self.route_to_graveyard(card, &mut events);
                        }
                        return Ok(events);
                    }
                }

                // Don't Blink — a creature cast from exile goes to its owner's
                // library instead of the battlefield.
                if card.cast_from_exile
                    && card.definition.is_creature()
                    && self.creatures_from_exile_shuffle_this_turn
                {
                    let owner = card.owner;
                    self.players[owner].library.push(card);
                    self.shuffle_library(owner, &mut events);
                    return Ok(events);
                }
                // CR 702.88a — a permanent spell with rebound, cast from hand, is exiled as it resolves (Jeskai Baller).
                if card.definition.is_permanent() && card.cast_from_hand && card.definition.keywords.contains(&Keyword::Rebound) {
                    self.schedule_rebound(&card, caster);
                    self.exile_off_stack(card);
                    return Ok(events);
                }
                // CR 702.27a — a bought-back permanent spell goes to hand as it resolves (Innocuous Insect).
                if card.bought_back && card.definition.is_permanent() {
                    let owner = card.owner;
                    self.put_in_hand(owner, card, crate::card::Zone::Stack);
                    return Ok(events);
                }
                // CR 614.12 — "if no mana was spent to cast it, exile it
                // instead" (Primeval Spawn); a copy was never cast either.
                if card.definition.is_permanent()
                    && !card.casting_alt_half()
                    && mana_spent == 0
                    && Self::exiled_if_enters_uncast_or_free(&card)
                {
                    let cid = card.id;
                    self.exile.push(card);
                    events.push(GameEvent::PermanentExiled { card_id: cid });
                    return Ok(events);
                }
                // CR 614.1c — "if this would enter, [cost] instead" (Mox
                // Diamond): unpaid, it goes from the stack to the graveyard.
                if card.definition.is_permanent()
                    && !card.casting_alt_half()
                    && Self::has_entry_cost(&card)
                    && self.entry_refused(&card, caster, &mut events)
                {
                    if !card.is_token {
                        self.route_to_graveyard(card, &mut events);
                    }
                    return Ok(events);
                }
                if card.definition.is_permanent() && !card.casting_alt_half() {
                    let mut card = card;
                    self.turn_daybound_arrival(&mut card);
                    // Collect ETB triggers before the card moves (`mut` so the
                    // enters-as-copy path can swap in the copied object's,
                    // CR 707.5). Each keeps its intervening-`if`
                    // (`event.filter`) for CR 603.4 re-evaluation on the
                    // battlefield. CR 701.28 / 712.11 — a converted cast enters
                    // face up with the back face's ETBs and counters (Blaster).
                    let entering_def: &crate::card::CardDefinition = match &card.definition.back_face {
                        Some(back) if card.cast_converted => back,
                        _ => &card.definition,
                    };
                    let mut etb_triggers: Vec<(Effect, Option<crate::card::Predicate>)> = entering_def
                        .triggered_abilities
                        .iter()
                        .filter(|t| t.event.kind == EventKind::EntersBattlefield
                            && matches!(t.event.scope, EventScope::SelfSource))
                        .map(|t| (t.effect.clone(), t.event.filter.clone()))
                        .collect();
                    let evoked = card.evoked;
                    let dashed = card.dashed;
                    // CR 614.12 — capture the "enters with N counters"
                    // replacement before the card moves to the battlefield;
                    // we apply the counters immediately after pushing,
                    // BEFORE the next state-based-action sweep, so a printed
                    // 0/0 body (Pterafractyl, Symmathematics) survives ETB.
                    let mut enters_spec = entering_def.enters_with_counters.clone();
                    // CR 614.12 — Patched Plaything's "enters with two -1/-1
                    // counters if you cast it from your hand" reads the cast
                    // zone via `Predicate::CastFromHand`.
                    let cast_from_hand = card.cast_from_hand;
                    let cast_from_graveyard = card.cast_from_graveyard;
                    let mut card = card;
                    // CR 608.3a — a permanent spell enters under the control
                    // of its caster (matters for casts of opponent-owned
                    // cards: Gonti, Hostage Taker).
                    card.controller = caster;
                    card.controller = self.apply_etb_control_replacement(&card, card.controller);
                    // CR 616.1b — whoever it enters under gets its abilities.
                    let caster = card.controller;
                    // Stamp the cast cost so ETB riders can read it after the
                    // spell leaves the stack (Astelli Reclaimer's MV-≤-X return).
                    card.cast_mana_spent = mana_spent;
                    // Stamp the cast's X so ETB *triggered* abilities can read
                    // it (Dune Drifter's MV-≤-X graveyard return).
                    card.cast_x_value = x_value;
                    // CR 306.5b — a resolving planeswalker spell enters with its
                    // printed loyalty, always: a recast walker (bounce, Suspend
                    // Aggression) had its counters cleared on leaving (CR 122.2)
                    // and used to enter at 0 and die to SBA. CR 702.150c — a
                    // Compleated walker enters with two fewer per {C/P} pip
                    // paid with life.
                    if card.definition.is_planeswalker() && card.definition.base_loyalty > 0 {
                        let loyalty = card
                            .definition
                            .base_loyalty
                            .saturating_sub(card.compleated_life_paid);
                        card.compleated_life_paid = 0;
                        // CR 306.5b / 614.16 — entering with loyalty is a
                        // counter placement: Doubling Season doubles it.
                        let loyalty = self.scaled_counter_count(
                            caster, crate::card::CounterType::Loyalty, loyalty, false,
                        );
                        if loyalty > 0 {
                            card.counters
                                .insert(crate::card::CounterType::Loyalty, loyalty);
                        } else {
                            card.counters.remove(&crate::card::CounterType::Loyalty);
                        }
                    }
                    // CR 310.7 — likewise a Battle's defense counters, which
                    // the move path also re-seeds and this path also dropped.
                    if card.definition.is_battle() && card.definition.defense > 0 {
                        // Doubled as loyalty is (Doubling Season ruling 2024-11-08).
                        let defense = self.scaled_counter_count(
                            caster, crate::card::CounterType::Defense, card.definition.defense, false,
                        );
                        card.counters.insert(crate::card::CounterType::Defense, defense);
                    }
                    let room_door = card.definition.room.as_ref().map(|_| {
                        usize::from(card.split_cast == Some(1))
                    });
                    // `Effect::CopySpellWithRiders` — the copy's stamped
                    // riders apply as it resolves into a permanent.
                    let resolve_riders = card.resolve_riders.take();
                    // This permanent entered because its spell was cast (CR
                    // 400.7 new object) — powers "if you cast it" ETB gates.
                    // A copy of a permanent spell wasn't cast (CR 707.10): it
                    // resolves into a token (707.10f) that never was.
                    card.entered_by_cast = !card.is_token;
                    // CR 302.6 — a new object is summoning sick again. A card
                    // that had been on the battlefield kept its cleared flag
                    // through a bounce and could attack the turn it was
                    // recast; `Effect::Move` into play already re-arms it.
                    card.summoning_sick = card.definition.is_creature();
                    // CR 400.7 — a new object, but NOT `enter_as_new_object`:
                    // CR 400.7d keeps characteristic changes applied to the
                    // permanent spell (`cr_112_4_permanent_spell_pump_survives_
                    // resolution`); the old life's state was cleared where the
                    // card left. Damage alone resets here (see
                    // `place_card_at_resolved_zone`); the card is already unshared.
                    card.damage = 0;
                    // CR 613.7d — its timestamp is its entry time. The event
                    // dispatch stamps it again, but this resolution's own
                    // sweep runs first: unstamped, an Aura read as older than
                    // every effect already there (Imprisoned in the Moon lost
                    // to the Minimus Containment it should have shed).
                    self.part_from_old_object(&card);
                    card.battlefield_timestamp = self.next_timestamp();
                    self.battlefield.push(card);
                    // CR 400.7a — what the permanent spell gained until end of turn, the permanent has (Tyvar Kell's haste).
                    if self.spell_keyword_grants.iter().any(|(id, _)| *id == card_id) {
                        let had = std::mem::take(&mut self.spell_keyword_grants);
                        for (id, kw) in had {
                            if id == card_id {
                                self.grant_keyword_eot(id, kw);
                            } else {
                                self.spell_keyword_grants.push((id, kw));
                            }
                        }
                    }
                    if let Some((grant_haste, sacrifice_eot)) = resolve_riders {
                        if grant_haste {
                            self.grant_keyword_eot(card_id, crate::card::Keyword::Haste);
                        }
                        if sacrifice_eot {
                            let effect = self.only_while_same_object(card_id, Effect::SacrificeSource);
                            self.delayed_triggers.push(crate::game::types::DelayedTrigger {
                                controller: caster,
                                source: card_id,
                                kind: crate::game::types::DelayedKind::NextEndStep,
                                effect,
                                target: None,
                                bound_token: None,
                                bound_subject: None,
                                fires_once: true,
                                expires_after_turn: None,
                            });
                        }
                    }
                    // CR 310.9a / 310.12a — as a cast Siege enters, its
                    // controller chooses one of their opponents to protect it.
                    if let Some(c) = self.battlefield.find_by_id(card_id)
                        && c.definition.is_battle()
                        && c.protected_by.is_none()
                    {
                        let (ctrl, own) = (c.controller, c.definition.is_control_point());
                        let protector =
                            if own { Some(ctrl) } else { self.name_opponent(ctrl, card_id, "Choose the Siege's protector") };
                        if let Some(c) = self.battlefield.find_by_id_mut(card_id) {
                            c.protected_by = protector;
                        }
                    }
                    // CR 614 — control-setting and enters-tapped replacements
                    // (Captive Audience; Imposing Sovereign, Urabrask) apply to
                    // cast permanents too.
                    self.apply_enters_under_opponent_control(card_id);
                    self.apply_enters_tapped_replacement(card_id);
                    self.apply_enters_attacking_replacement(card_id);
                    // CR 709.5d — a Room enters with the cast door unlocked
                    // (709.5h: its unlock trigger fires).
                    if let Some(door) = room_door {
                        self.set_room_door_unlocked(card_id, door == 1, &mut events);
                    }
                    // CR 614.12 — the as-enters replacements, through the one
                    // funnel every entry path shares (`game::as_enters`).
                    // Before the first SBA sweep so a `*/*` body sized off the
                    // effect never dies as a 0/0, and before the counter specs
                    // below so an enters-with count can read what it did
                    // (Mimeoplasm's three counters per card it exiled).
                    // A copier becomes its copy first (CR 616.1c, 707.6).
                    let name_before = self.battlefield.find_by_id(card_id).map(|c| c.definition.name);
                    // CR 707 — "enters as a copy of [filter]" replacement.
                    // Before the entering counters: what it copies "enters
                    // with" them too (CR 707.5, a Clone's Triskelion).
                    // "Enter tapped as a copy" is the copy replacement's own.
                    let enters_tapped_as_copy = self
                        .battlefield_find(card_id)
                        .and_then(|c| c.definition.enters_as_copy.as_ref())
                        .is_some_and(|s| s.tapped);
                    if self.apply_enters_as_copy(card_id, caster, &mut events) {
                        // CR 616.1c/616.1g — the copy replacement outranks the
                        // enters-tapped one, so re-decide tappedness against the
                        // copied characteristics.
                        self.reapply_enters_tapped_after_copy(card_id);
                        if enters_tapped_as_copy
                            && let Some(c) = self.battlefield_find_mut(card_id)
                        {
                            c.tapped = true;
                        }
                        // CR 306.5b / 310.7 — and the entering counters, for
                        // the same reason and at the same point.
                        self.reseed_entering_counters_after_copy(card_id);
                        if self.copy_entry_refused(card_id, caster, mana_spent == 0, &mut events) {
                            return Ok(events);
                        }
                        // CR 616.1f — a copy of Xantcha is an opponent's too.
                        self.apply_enters_under_opponent_control(card_id);
                        enters_spec = self.battlefield_find(card_id).and_then(|c| c.definition.enters_with_counters.clone());
                        // CR 707.5 — the copy's own ETB triggers fire. The
                        // list collected above was the copier's (usually
                        // empty); re-read it from the post-copy definition.
                        etb_triggers = self
                            .battlefield
                            .find_by_id(card_id)
                            .map(|c| {
                                c.definition
                                    .triggered_abilities
                                    .iter()
                                    .filter(|t| t.event.kind == EventKind::EntersBattlefield
                                        && matches!(t.event.scope, EventScope::SelfSource))
                                    .map(|t| (t.effect.clone(), t.event.filter.clone()))
                                    .collect()
                            })
                            .unwrap_or_default();
                    }
                    self.apply_as_enters_replacements(card_id);
                    if let Some(i) = self.graveyard_play_riders.iter().position(|(id, _)| *id == card_id) {
                        let (_, rider) = self.graveyard_play_riders.remove(i);
                        self.bake_graveyard_play_rider(card_id, rider);
                    }
                    if self.graveyard_cast_enters_tapped.contains(&card_id) {
                        self.graveyard_cast_enters_tapped.remove(&card_id);
                        if let Some(c) = self.battlefield.find_by_id_mut(card_id) {
                            c.tapped = true;
                        }
                    }
                    // CR 702.190b — a sneaked permanent enters tapped and
                    // attacking what the returned creature was attacking.
                    if let Some(i) = self.sneak_defenders.iter().position(|(id, _)| *id == card_id) {
                        let (_, target) = self.sneak_defenders.swap_remove(i);
                        if let Some(c) = self.battlefield.find_by_id_mut(card_id) {
                            c.tapped = true;
                        }
                        self.put_into_combat_attacking(card_id, target);
                    }
                    // CR 707.5 — an as-enters copy (The Mimeoplasm) enters with
                    // the copied card's "when this enters" abilities, not its own.
                    if let (Some(before), Some(c)) = (name_before, self.battlefield.find_by_id(card_id))
                        && before != c.definition.name
                    {
                        etb_triggers = c
                            .definition
                            .triggered_abilities
                            .iter()
                            .filter(|t| t.event.kind == EventKind::EntersBattlefield
                                && matches!(t.event.scope, EventScope::SelfSource))
                            .map(|t| (t.effect.clone(), t.event.filter.clone()))
                            .collect();
                        // … and its "enters with N counters" (Triskelion).
                        enters_spec = c.definition.enters_with_counters.clone();
                    }
                    // Collect the printed `enters_with_counters` spec and
                    // any active `ExtraEtbCountersForCreatureCasts` static
                    // effects controlled by the caster. The static fires
                    // only for creature spells (we gate on the resolving
                    // card's type).
                    let is_creature_resolve = self
                        .battlefield
                        .find_by_id(card_id)
                        .map(|c| self.computed_is_creature(c))
                        .unwrap_or(false);
                    let mut counter_specs: Vec<(crate::card::CounterType, crate::effect::Value)> =
                        Vec::new();
                    // CR 614.12 / 113.10b — "enters with" is the entrant's own
                    // ability: one stripped as it enters (Humility) has none.
                    if let Some(spec) = enters_spec.filter(|_| !self.lost_all_abilities(card_id)) {
                        counter_specs.push(spec);
                    }
                    if is_creature_resolve && self.battlefield.has_etb_counter_static() {
                        for src in &self.battlefield {
                            if src.controller != caster {
                                continue;
                            }
                            for sa in self.live_statics(src) {
                                if let crate::effect::StaticEffect::ExtraEtbCountersForCreatureCasts {
                                    kind,
                                    value,
                                } = &sa.effect
                                {
                                    counter_specs.push((*kind, value.clone()));
                                }
                            }
                        }
                    }
                    // Metallic Mimic-style chosen-type ETB counters (any matching
                    // creature entry the caster controls), Oath of Gideon's
                    // loyalty rider, and a filtered rider that admits a
                    // noncreature (Thunderous Velocipede's Vehicles) — the
                    // collector decides, as on every other entry path.
                    for (kind, n) in self.chosen_type_etb_counter_specs(card_id, caster) {
                        counter_specs.push((kind, crate::effect::Value::Const(n as i32)));
                    }
                    if is_creature_resolve || self.battlefield.iter().any(|c| {
                        c.id == card_id && self.computed_has_card_type(c, crate::card::CardType::Planeswalker)
                    }) {
                        self.spend_ench_creature_etb_bonus(card_id, caster);
                    }
                    if is_creature_resolve {
                        self.apply_etb_type_riders(card_id, caster);
                        self.refresh_fetch_grants_for(card_id);
                        self.apply_etb_keyword_counters(card_id, caster, &mut events);
                    }
                    // CR 603.7e — one-shot "your next creature spell enters
                    // with these keywords" riders (FIN "Summon" sagas:
                    // Brynhildr Gestalt); its counters rode the spell from its
                    // cast. The take sits behind a read: a `PlayerCold` field,
                    // and an unguarded one deep-copies the group (PERF `(-284)`).
                    if is_creature_resolve && !self.players[caster].pending_creature_etb_keywords.is_empty() {
                        let kws = std::mem::take(&mut self.players[caster].pending_creature_etb_keywords);
                        for kw in kws {
                            self.grant_keyword_eot(card_id, kw);
                        }
                    }
                    // Cast-time ETB-counter riders stamped on the instance
                    // (Noctis's graveyard-cast finality counter).
                    // The presence check is `&self`: the field is a `CardCold`
                    // one and empty on every ordinary ETB, so an unguarded
                    // `iter_mut` here would deep-copy the permanent (and its
                    // cold group) once per permanent entering.
                    if self
                        .battlefield
                        .iter()
                        .any(|c| c.id == card_id && c.cold_any(|k| !k.pending_etb_counters.is_empty()))
                        && let Some(c) = self.battlefield.find_by_id_mut(card_id)
                    {
                        for (kind, n) in std::mem::take(&mut c.pending_etb_counters) {
                            counter_specs.push((kind, crate::effect::Value::Const(n as i32)));
                        }
                    }
                    // CR 400.7a — a grant to the spell applies to the permanent.
                    if self.pending_spell_trigger_grants.iter().any(|(id, _)| *id == card_id) {
                        let (mine, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut self.pending_spell_trigger_grants)
                            .into_iter()
                            .partition(|(id, _)| *id == card_id);
                        self.pending_spell_trigger_grants = rest;
                        // One that hears this very entry (Cherished Hatchling's Dinosaurs).
                        etb_triggers.extend(
                            mine.iter()
                                .filter(|(_, t)| {
                                    t.event.kind == EventKind::EntersBattlefield
                                        && matches!(t.event.scope, EventScope::SelfSource)
                                })
                                .map(|(_, t)| (t.effect.clone(), t.event.filter.clone())),
                        );
                        if let Some(c) = self.battlefield.find_by_id_mut(card_id) {
                            c.bake_grant().triggered_abilities.extend(mine.into_iter().map(|(_, t)| t));
                        }
                    }
                    if self.pending_etb_keyword_grants.iter().any(|(id, ..)| *id == card_id) {
                        let (mine, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut self.pending_etb_keyword_grants)
                            .into_iter()
                            .partition(|(id, ..)| *id == card_id);
                        self.pending_etb_keyword_grants = rest;
                        for (_, kw, duration) in mine {
                            self.keyword_layer_effect(
                                card_id,
                                crate::game::layers::Modification::AddKeyword(kw),
                                duration,
                                caster,
                                card_id,
                            );
                        }
                    }
                    // CR 702.44 — Sunburst: one counter per color of mana
                    // spent (a +1/+1 counter when it enters as a creature, a
                    // charge counter otherwise). The cast's converge count is
                    // exactly "colors of mana spent".
                    let sunbursts = if converged_value == 0 {
                        0
                    } else {
                        // CR 702.44d — each instance works separately; none under
                        // Humility (CR 113.10b).
                        self.battlefield_find(card_id)
                            .map_or(0, |c| {
                                c.definition.keywords.iter().filter(|k| **k == crate::card::Keyword::Sunburst).count()
                            })
                            * usize::from(!self.lost_all_abilities(card_id))
                    };
                    if sunbursts > 0 {
                        let kind = if is_creature_resolve {
                            crate::card::CounterType::PlusOnePlusOne
                        } else {
                            crate::card::CounterType::Charge
                        };
                        counter_specs
                            .push((kind, crate::effect::Value::Const(converged_value as i32 * sunbursts as i32)));
                    }
                    // CR 122.1 — Solemnity drops enters-with-counters.
                    if self.counters_locked_on(card_id) { counter_specs.clear(); }
                    for (kind, value) in counter_specs {
                        let mut etb_ctx = crate::game::effects::EffectContext::for_spell_with_source(
                            card_id,
                            self.battlefield
                                .find_by_id(card_id)
                                .map(|c| c.definition.name)
                                .unwrap_or(""),
                            caster,
                            target.clone(),
                            additional_targets.clone(),
                            mode.unwrap_or(0),
                            x_value,
                            converged_value,
                            mana_spent,
                        );
                        etb_ctx.cast_from_hand = cast_from_hand;
                        etb_ctx.cast_from_graveyard = cast_from_graveyard;
                        // CR 702.33d — "if it was kicked, it enters with …".
                        if let Some(c) = self.battlefield_find(card_id) {
                            etb_ctx.kicked = c.kicked;
                            if !c.kicked_options.is_empty() {
                                etb_ctx.kicked_options = c.kicked_options.clone();
                            }
                        }
                        let base = self.evaluate_value(&value, &etb_ctx);
                        if base > 0 {
                            // CR 614.16: the counter replacements also apply
                            // to the "enters with N counters" replacement —
                            // the adders (Hardened Scales, Winding
                            // Constrictor) as well as the doublers.
                            let n = self.scaled_counter_count_on(card_id, kind, base as u32);
                            if let Some(card_mut) =
                                self.battlefield.find_by_id_mut(card_id)
                            {
                                card_mut.add_counters(kind, n);
                            }
                            events.push(GameEvent::CounterAdded {
                                card_id,
                                counter_type: kind,
                                count: n, placer: self.resolution_causer,
                            });
                        }
                    }
                    self.note_entering_loyalty(card_id, &mut events);
                    // CR 702.32 / 702.63 — Fading / Vanishing enter-with-counters.
                    self.apply_fading_vanishing_etb(card_id, &mut events);
                    // CR 701.28 — a spell cast converted (More Than Meets the
                    // Eye) enters with its back face up.
                    self.apply_cast_converted_etb(card_id);
                    // CR 702.176 — Impending: a permanent cast for its impending
                    // cost enters with N time counters (and isn't a creature
                    // until they tick off).
                    self.apply_impending_etb(card_id, &mut events);
                    // Statics-granted ETBs ("Slivers you control have 'When
                    // this enters…'" — Lavabelly) fire as though printed;
                    // gathered now that the entrant is on the battlefield.
                    if let Some(c) = self.battlefield_find(card_id) {
                        etb_triggers.extend(
                            self.statics_granted_triggers_for(c)
                                .into_iter()
                                .filter(|t| {
                                    t.event.kind == EventKind::EntersBattlefield
                                        && matches!(t.event.scope, EventScope::SelfSource)
                                })
                                .map(|t| (t.effect, t.event.filter)),
                        );
                    }

                    self.tally_permanent_entry(card_id);
                    events.push(GameEvent::PermanentEntered { card_id });
                    // A creature spell entering as a land (Ashaya) is landfall.
                    events.extend(self.land_entry_event(card_id));

                    // CR 702.165 — a permanent spell cast with its Gift promised
                    // gives the gift as it enters. Emit once for "whenever you
                    // give a gift" payoffs (Jolly Gerbils).
                    if let Some(gifted) = self.battlefield_find(card_id).and_then(|c| {
                        c.gift_promised
                            .then(|| c.definition.gift.as_ref().map(|g| g.gifted_effect.clone()))
                            .flatten()
                    }) {
                        events.push(GameEvent::GiftGiven { player: caster });
                        // The gifted half of a permanent's Gift ("when it
                        // enters, they create …, then attach it") resolves as
                        // it enters, with the permanent as the source.
                        let mut ctx = crate::game::effects::EffectContext::for_spell(
                            caster, target.clone(), 0, 0,
                        );
                        ctx.source = Some(card_id);
                        if let Ok(mut sub) = self.resolve_effect_driven(&gifted, &ctx) {
                            events.append(&mut sub);
                        }
                    }

                    // CR 702.145d — a daybound permanent entering while it's
                    // neither day nor night makes it day.
                    if self.day_night.is_none()
                        && self
                            .battlefield_find(card_id)
                            .is_some_and(|c| c.definition.keywords.has_kw(&Keyword::Daybound))
                        && !self.lost_all_abilities(card_id)
                    {
                        self.set_day_night(crate::game::types::DayNight::Day, &mut events);
                    }

                    // CR 303.4f / 303.4h — an Aura permanent spell enters
                    // attached to its target, so its `equipped_bonus` flows
                    // (layers 6/7c) and the stale-link SBA can bin it later.
                    // Also a bestowed creature cast as an Aura (CR 702.103).
                    // CR 303.4a — "enchant player" Auras anchor to a seat.
                    if let Some(crate::game::types::Target::Player(seat)) = target
                        && let Some(aura) =
                            self.battlefield.find_by_id_mut(card_id)
                        && aura.definition.is_aura()
                    {
                        aura.attached_to_player = Some(seat);
                    }
                    if self
                        .battlefield
                        .iter()
                        .any(|c| c.id == card_id && (c.definition.is_aura() || c.bestowed))
                        && let Some(crate::game::types::Target::Permanent(tid)) = target
                        && (self.battlefield.find_by_id(tid).is_some()
                            || self.battlefield.find_by_id(card_id).is_some_and(|c| self.follows_its_commander(c, tid)))
                        && let Some(aura) =
                            self.battlefield.find_by_id_mut(card_id)
                    {
                        aura.attached_to = Some(tid);
                        // CR 303.4 — fire "an Aura you control became attached"
                        // triggers (Siona); a bestowed creature is one (CR 702.103b).
                        if self.battlefield.find_by_id(card_id).is_some_and(|c| c.is_aura_now())
                        {
                            events.push(GameEvent::AuraAttached { aura: card_id, attached_to: tid });
                        }
                    }

                    // Evoke: schedule a self-sacrifice trigger that resolves
                    // AFTER the ETB triggers (so the ETB exile happens first,
                    // then the creature sacrifices itself). CR 702.74a says
                    // *sacrifices* — a plain move to the graveyard skipped the
                    // sacrifice funnel, so leave-the-battlefield triggers
                    // (Spitebellows) and sacrifice payoffs never saw it.
                    // An enters trigger like any other: Torpor Orb and an opposing
                    // Elesh Norn stop it, and Humility takes it.
                    if evoked
                        && super::actions::etb_trigger_multiplier(self, caster, Some(card_id)) > 0
                        && !self.stripped_now(card_id)
                    {
                        self.push_stack(
                        TriggerPush::new(card_id, caster, Effect::SacrificePermanent {
                            what: crate::effect::Selector::This,
                        })
                        .build(),
                        );
                    }

                    // Dash (CR 702.109): the dashed creature gains haste and
                    // returns to its owner's hand at the beginning of the next
                    // end step. Grant haste on the entering instance and arm
                    // the delayed bounce.
                    if dashed
                        && self.battlefield.find_by_id(card_id).is_some()
                    {
                        self.grant_keyword_eot(card_id, Keyword::Haste);
                        self.delayed_triggers.push(crate::game::types::DelayedTrigger {
                            controller: caster,
                            source: card_id,
                            kind: crate::game::types::DelayedKind::NextEndStep,
                            // CR 400.7 — a dashed creature that died stays dead.
                            effect: self.only_while_same_object(card_id, Effect::Move {
                                what: crate::effect::Selector::This,
                                to: crate::effect::ZoneDest::Hand(crate::effect::PlayerRef::OwnerOf(std::sync::Arc::new(
                                    crate::effect::Selector::This,
                                ))),
                            }),
                            target: None,
                            bound_token: None,
                            bound_subject: None,
                            fires_once: true,
                            expires_after_turn: None,
                        });
                    }

                    // Blitz (CR 702.152a): for as long as it is this object it has
                    // haste and "When this creature dies, draw a card" — its own
                    // abilities, whoever controls it — and its caster sacrifices it
                    // at the beginning of the next end step.
                    if let Some(c) = self.battlefield.find_by_id_mut(card_id).filter(|c| c.blitzed) {
                        let def = c.bake_grant();
                        def.keywords.push(Keyword::Haste);
                        def.triggered_abilities.push(crate::effect::shortcut::on_dies(Effect::Draw {
                            who: crate::effect::Selector::You,
                            amount: crate::effect::Value::Const(1),
                        }));
                        self.delayed_triggers.push(crate::game::types::DelayedTrigger {
                            controller: caster,
                            source: card_id,
                            kind: crate::game::types::DelayedKind::NextEndStep,
                            effect: self.only_while_same_object(card_id, Effect::SacrificeSource),
                            target: None,
                            bound_token: None,
                            bound_subject: None,
                            fires_once: true,
                            expires_after_turn: None,
                        });
                    }

                    // Warp (EOE): a permanent cast for its warp cost is exiled
                    // at the beginning of the next end step and may be recast
                    // from exile later for its full cost. Arm a delayed
                    // exile-then-grant-may-play. The flag stays: Full Bore asks
                    // it of the permanent.
                    if self.battlefield_find(card_id).is_some_and(|c| c.warped) {
                        self.delayed_triggers.push(crate::game::types::DelayedTrigger {
                            controller: caster,
                            source: card_id,
                            kind: crate::game::types::DelayedKind::NextEndStep,
                            // CR 400.7 — a warped permanent that died stays dead.
                            effect: self.only_while_same_object(card_id, Effect::Seq(vec![
                                Effect::Move {
                                    what: crate::effect::Selector::This,
                                    to: crate::effect::ZoneDest::Exile,
                                },
                                Effect::GrantMayPlay {
                                    what: crate::effect::Selector::LastMoved,
                                    duration: crate::card::MayPlayDuration::WhileExiledFromALaterTurn,
                                    to_owner: true,
                                    exile_after: false,
                                    pay_own_cost: true,
                                    any_color: false,
                                },
                            ])),
                            target: None,
                            bound_token: None,
                            bound_subject: None,
                            fires_once: true,
                            expires_after_turn: None,
                        });
                    }

                    // CR 702.62a — a creature cast off its last time counter
                    // has haste until its caster loses control of it. The flag
                    // rode the instance from exile; clear it once consumed.
                    if let Some(c) = self.battlefield.find_by_id_mut(card_id)
                        && c.cast_from_suspend
                    {
                        c.cast_from_suspend = false;
                        self.keyword_layer_effect(
                            card_id,
                            crate::game::layers::Modification::AddKeyword(Keyword::Haste),
                            crate::effect::Duration::WhileYouControlSource,
                            caster,
                            card_id,
                        );
                    }

                    // Storied (and ascend) latch the moment the permanent is
                    // on the battlefield, so its own entry triggers already
                    // see the enduring story — Bifur's gated Dwarf doubler.
                    // The entry-event funnel asks again later; both latches
                    // are idempotent.
                    self.apply_permanent_ascend(card_id);

                    // Push ETB triggers; Elesh Norn adjusts the count (0 =
                    // suppressed by an opponent's Norn, 1+N with N of yours).
                    // `x_value` is threaded so `Value::XFromCost` ETBs
                    // (Pterafractyl, Static Prison) read the paid X.
                    // CR 603.6d / 613.1f — stripped as it enters (Humility), it
                    // has no such ability; one a static or its spell was
                    // granted is judged with the rest.
                    if self.lost_all_abilities(card_id) {
                        etb_triggers.clear();
                    }
                    let base_mult = crate::game::actions::etb_trigger_multiplier(
                        self,
                        caster,
                        Some(card_id),
                    );
                    // Subtype/supertype-keyed trigger doublers (Harmonic
                    // Prodigy, Annie Joins Up) apply to the entrant's own ETB
                    // on the cast path too, not only to `fire_self_etb_triggers`.
                    let etb_multiplier = if base_mult == 0 {
                        0
                    } else {
                        base_mult
                            + crate::game::actions::ally_trigger_extra_fires(self, caster, card_id)
                    };
                    // Queued rather than pushed inline: `drain_trigger_queue`
                    // asks a `wants_ui` controller for the target (CR 115.1 —
                    // the controller chooses as it goes on the stack). Pushing
                    // here auto-targeted every human-cast creature's ETB.
                    let mut etb_queue: Vec<crate::game::types::PendingTriggerPush> = Vec::new();
                    // Animate Dead returns the card its spell targeted.
                    let buried_host = match &target {
                        Some(Target::Permanent(tid))
                            if self.battlefield_find(card_id).is_some_and(|c| c.definition.enchants_a_graveyard_card()) =>
                        {
                            Some(*tid)
                        }
                        _ => None,
                    };
                    for (mut effect, filter) in etb_triggers {
                        if let Some(host) = buried_host {
                            effect.aim_returns_at(host);
                        }
                        // CR 603.4 — honor the trigger's intervening-`if`
                        // (`event.filter`) now that the source is on the
                        // battlefield; a false condition skips the fire.
                        if let Some(pred) = &filter {
                            let mut ctx = crate::game::effects::EffectContext::for_trigger(
                                card_id, caster, None, 0,
                            );
                            // Carry the source's cast-mode flags so cast-property
                            // intervening-`if`s (SpellWasKicked / SpellWasBargained
                            // / …) read true when the mode was paid.
                            if let Some(c) = self.battlefield_find(card_id) {
                                ctx.kicked = c.kicked;
                                ctx.kicked_options = c.kicked_options.clone();
                                ctx.bargained = c.bargained;
                                ctx.cast_collected_evidence = c.cast_collected_evidence;
                                ctx.cast_from_hand = c.cast_from_hand;
                                ctx.cast_from_graveyard = c.cast_from_graveyard;
                                ctx.cast_via_mayhem = c.cast_via_mayhem;
                                ctx.cast_via_madness = c.cast_via_madness;
                            }
                            if !self.evaluate_predicate(pred, &ctx) {
                                continue;
                            }
                        }
                        // Strict Proctor — pay {2} per fire or it's countered.
                        let etb_multiplier = crate::game::actions::untaxed_entry_fires(
                            self, card_id, caster, etb_multiplier,
                        );
                        // CR 700.2b — modal ETB trigger mode pick at
                        // push-time (Biblioplex Tomekeeper's "choose up
                        // to one — prepare / unprepare").
                        let mode = self.pick_trigger_mode(&effect, card_id, caster);
                        // Per-copy target choice for doubled fires
                        // (CR 603.3d) is handled by the drain, which tracks
                        // the targets already picked for this source.
                        for _ in 0..etb_multiplier {
                            etb_queue.push(crate::game::types::PendingTriggerPush {
                                from_mana_ability: false,
                                actor: None,
                                source: card_id,
                                controller: caster,
                                effect: effect.clone(),
                                subject: Some(
                                    crate::game::effects::EntityRef::Permanent(card_id),
                                ),
                                event_amount: 0,
                                mode,
                                intervening_if: None,
                                x_value,
                                converged_value,
                                mana_spent,
                            });
                        }
                        // Aboleth Spawn — each opponent's Probing Telepathy
                        // trigger is bound to its fire as the drain pushes it.
                        if etb_multiplier > 0 {
                            for (copier, aboleth) in crate::game::actions::entering_trigger_copiers(
                                self, caster, card_id,
                            ) {
                                for _ in 0..etb_multiplier {
                                    etb_queue.push(crate::game::types::PendingTriggerPush {
                                        from_mana_ability: false,
                                        actor: None,
                                        source: aboleth,
                                        controller: copier,
                                        effect: crate::game::probing_telepathy::probing_telepathy_trigger(),
                                        subject: Some(
                                            crate::game::effects::EntityRef::Permanent(card_id),
                                        ),
                                        event_amount: 0,
                                        mode: None,
                                        intervening_if: None,
                                        x_value: 0,
                                        converged_value: 0,
                                        mana_spent: 0,
                                    });
                                }
                            }
                        }
                    }
                    if !etb_queue.is_empty() {
                        // CR 603.3 / 704.3 — after this resolution's sweep.
                        if self.commander_game()
                            && !etb_queue.iter().any(|t| Self::is_probing_telepathy(&t.effect))
                        {
                            self.scratch.arrival_triggers.append(&mut etb_queue);
                        } else {
                            self.drain_trigger_queue(etb_queue);
                        }
                    }

                    // CR 715.2b — a Saga enters with its first lore counter;
                    // chapter I fires off the same lore-counter placement.
                    let is_saga = self
                        .battlefield
                        .iter()
                        .any(|c| c.id == card_id && !c.definition.saga_chapters.is_empty());
                    if is_saga {
                        self.saga_enter_advance(card_id);
                    }

                    // CR 717.2 — a Class enters the battlefield at level 1.
                    if let Some(c) = self.battlefield.find_by_id_mut(card_id)
                        && c.definition.is_class()
                    {
                        c.class_level = 1;
                    }

                    // AnotherOfYours creature-ETB triggers are dispatched only
                    // by the event pipeline (`dispatch_triggers_for_events` on
                    // `PermanentEntered`). A synchronous push here used to
                    // double-fire them with the CR 603.4 filter ignored
                    // (Silverquill Chastiser).
                } else {
                    let chosen_mode = mode.unwrap_or(0);
                    // CR 702.15 — Radiant Scrollwielder: while this instant/
                    // sorcery resolves, its controller gains life from any
                    // damage it deals. Stamp the seat so `deal_damage_to_from`
                    // can credit it, then clear after resolution.
                    let is_is = card.definition.card_types.iter().any(|t| {
                        matches!(t, crate::card::CardType::Instant | crate::card::CardType::Sorcery)
                    });
                    // Judith, Carnage Connoisseur — a per-spell grant onto this
                    // stack item counts the same as the blanket static.
                    let granted_ll = self.spell_granted_keyword(card.id, &Keyword::Lifelink);
                    let granted_dt = self.spell_granted_keyword(card.id, &Keyword::Deathtouch);
                    retain_cold!(self.spell_keyword_grants, |(id, _)| *id != card.id);
                    self.resolving_spell_lifelink_seat = (is_is
                        && (granted_ll || self.controller_grants_spell_lifelink(caster, &card)))
                    .then_some(caster);
                    // Pestilent Spirit — the resolving I/S has deathtouch while
                    // its controller has the granting static.
                    self.resolving_spell_deathtouch_seat = (is_is
                        && (granted_dt || self.controller_grants_spell_deathtouch(caster)))
                    .then_some(caster);
                    // Track the I/S caster so damage the spell deals can fire
                    // "whenever an instant or sorcery you control deals damage"
                    // (Blaze Commando), once per resolution.
                    self.resolving_spell_caster = is_is.then_some(caster);
                    self.spell_damage_trigger_fired = false;
                    let spell_id = card.id;
                    let mut spell_events = self.continue_spell_resolution(
                        card,
                        caster,
                        target,
                        additional_targets,
                        chosen_mode,
                        x_value,
                        converged_value,
                        mana_spent,
                        None,
                        0,
                    )?;
                    self.resolving_spell_lifelink_seat = None;
                    self.resolving_spell_deathtouch_seat = None;
                    self.resolving_spell_caster = None;
                    // "Whenever a [color] instant or sorcery spell causes you
                    // to gain life" (Firesong and Sunspeaker): one event per
                    // gainer, totalling the resolution's gains.
                    if is_is && spell_events.iter().any(|e| matches!(e, GameEvent::LifeGained { .. })) {
                        let mut gains: Vec<(usize, u32)> = Vec::new();
                        for e in &spell_events {
                            if let GameEvent::LifeGained { player, amount } = e {
                                match gains.iter_mut().find(|(p, _)| p == player) {
                                    Some((_, n)) => *n += amount,
                                    None => gains.push((*player, *amount)),
                                }
                            }
                        }
                        for (player, amount) in gains {
                            spell_events.push(GameEvent::SpellCausedLifeGain { player, spell: spell_id, amount });
                        }
                    }
                    events.append(&mut spell_events);
                    if self.pending_decision.is_some() {
                        return Ok(events);
                    }
                }

                // SpellCast / YourControl triggers (Prowess, Magecraft,
                // Repartee, …) fire at *cast time* now (see
                // `finalize_cast`). The post-resolve fire here would
                // double-fire them. Kept the call site as a placeholder
                // for any future "after spell resolves" trigger types.
                let _ = (caster, card_id, is_noncreature);
            }
            StackItem::Trigger {
                source,
                controller,
                effect,
                target,
                mode,
                x_value,
                converged_value,
                trigger_source,
                mana_spent,
                event_amount,
                intervening_if,
                additional_targets,
                activated,
                trigger_player,
                mana_spent_by_color,
                source_transformed_since_push,
                ability_id: _,
                bf_slots,
                gone,
                target_bound,
                division,
                opponent_picks,
                host,
            } => {
                if self.scratch.host_then.is_some() {
                    self.scratch.host_then = None;
                }
                let effect = match host {
                    Some(host) => {
                        if self.source_or_last_known(source).is_some_and(|c| c.attached_to.is_none()) {
                            self.scratch.host_then = Some(host.0);
                        }
                        self.about_its_host_then(source, host, effect)
                    }
                    None => effect,
                };
                self.note_resolving_division(division, target.as_ref(), &additional_targets);
                self.note_resolving_opponent_picks(opponent_picks, target.as_ref(), &additional_targets);
                // `mana_spent_by_color` is empty for every trigger and every
                // activation that paid no coloured mana, and the field is
                // already empty from `take_scratch!`; an unguarded `&mut`
                // here unshares `ResolutionScratch` on a probe's clone. Same
                // guard as `clear_scratch` / `take_scratch`; PERF `(-293)`.
                if !mana_spent_by_color.is_empty()
                    || !self.scratch.activation_mana_colors_scratch.is_empty()
                {
                    self.scratch.activation_mana_colors_scratch = mana_spent_by_color;
                }
                // CR 701.27g — scoped to this resolution; `Effect::Transform`
                // reads it when the thing it would transform is the ability's
                // own permanent.
                if source_transformed_since_push {
                    self.scratch.resolving_source_transformed = true;
                }
                // CR 603.4 — re-check the intervening 'if' as the ability
                // resolves: if false, it is removed from the stack and does
                // nothing (already popped; skip its `effect`).
                if let Some(pred) = &intervening_if {
                    let mut ctx = crate::game::effects::EffectContext::for_trigger(
                        source,
                        controller,
                        target.clone(),
                        mode.unwrap_or(0),
                    );
                    ctx.trigger_source = trigger_source;
                    ctx.event_amount = event_amount;
                    ctx.x_value = x_value;
                    if !self.evaluate_predicate(pred, &ctx) {
                        // Trigger fizzles — no effect, no events.
                        self.check_state_based_actions_into(&mut events);
                        return Ok(events);
                    }
                }
                let chosen_mode = mode.unwrap_or(0);
                // CR 603.10 — scope the leaves-battlefield LKI read to this
                // resolution so `Value::PowerOf(This)` on a "when this dies"
                // body sees the dying object's last on-battlefield P/T.
                let had_lki = self.leaves_bf_lki.contains_key(&source);
                if had_lki {
                    self.resolving_lki_source = Some(source);
                }
                // CR 603.10 — scope the dead *subject*'s LKI read too, so
                // Jenova's "draw cards equal to its power" reads the dying
                // Mutant's counter-boosted power (not its printed value).
                let lki_subject = match trigger_source {
                    Some(crate::game::effects::EntityRef::Card(c))
                    | Some(crate::game::effects::EntityRef::Permanent(c))
                        if c != source && self.leaves_bf_lki.contains_key(&c) =>
                    {
                        self.resolving_lki_subject = Some(c);
                        Some(c)
                    }
                    _ => None,
                };
                // The Master, Multiplied — guarded, so an ordinary trigger
                // never writes the scratch.
                let token_shield = !activated && self.has_token_shield(controller);
                if token_shield {
                    self.scratch.token_shield_seat = Some(controller);
                }
                let resolved = self.continue_trigger_resolution_with_source_into(
                    source,
                    controller,
                    *effect,
                    target,
                    chosen_mode,
                    x_value,
                    converged_value,
                    mana_spent,
                    trigger_source,
                    event_amount,
                    trigger_player,
                    additional_targets,
                    bf_slots,
                    gone | if activated { new_object::ACTIVATED } else { 0 }
                        | if target_bound { new_object::BOUND } else { 0 },
                    false,
                    &mut events,
                );
                // Kept across this trigger's own suspend (nothing else resolves
                // while its decision is pending); the resume clears it.
                if token_shield && self.pending_decision.is_none() {
                    self.scratch.token_shield_seat = None;
                }
                resolved?;
                // CR 603.10 — a suspended resolution is the SAME resolution, so
                // its continuation still reads the dying object's LKI (Giant
                // Albatross's "each creature that dealt damage to it" found no
                // victims on resume when it was torn down here). The
                // continuation removes it (`submit_decision`'s Trigger arm);
                // only the scoping flags are dropped now.
                let suspended = self.pending_decision.is_some();
                if had_lki {
                    self.resolving_lki_source = None;
                    if !suspended && !self.lki_still_named(source) {
                        // The gone host an Aura's trigger read (`note_stacked_source_lki`).
                        if let Some(host) = self.leaves_bf_lki.remove(&source).and_then(|c| c.attached_to)
                            && self.battlefield_find(host).is_none()
                            && !self.lki_still_named(host)
                        {
                            self.leaves_bf_lki.remove(&host);
                        }
                    }
                }
                if let Some(sid) = lki_subject {
                    self.resolving_lki_subject = None;
                    if !suspended && !self.lki_still_named(sid) {
                        self.leaves_bf_lki.remove(&sid);
                    }
                }
                if suspended {
                    return Ok(events);
                }
            }
        }

        // CR 725 — Effect::EndTheTurn fired during this resolution: exile
        // the rest of the stack, clear combat, and jump to cleanup.
        if self.end_requested.is_some() {
            self.drop_held_arrivals();
        }
        match self.end_requested.take() {
            Some(crate::game::EndRequest::Turn) => return self.do_end_the_turn(events),
            Some(crate::game::EndRequest::Combat) => return self.do_end_the_combat_phase(events),
            None => {}
        }

        self.check_state_based_actions_into(&mut events);

        Ok(events)
    }

    /// CR 725.1 — end the turn: exile every spell and ability still on the
    /// stack (real cards go to exile; trigger items and token copies cease),
    /// remove everything from combat, then advance from the end step
    /// straight into cleanup (damage wear-off, "this turn" expiry, and the
    /// discard-to-hand-size all happen there as normal).
    pub(crate) fn do_end_the_turn(
        &mut self,
        events: Vec<GameEvent>,
    ) -> Result<Vec<GameEvent>, GameError> {
        // CR 725.1a / 725.2a — what triggered before the process began and
        // isn't on the stack yet ceases to exist; 724.1f / 724.2f's triggers
        // (the sweep below, the next step) still fire.
        self.scratch.quiet_events.extend(events);
        self.pending_permanent_deaths.clear();
        let mut events = Vec::new();
        while let Some(item) = self.stack.pop() {
            match item {
                StackItem::Spell { card, .. } if !card.is_token => {
                    let cid = card.id;
                    self.exile_off_stack(*card);
                    events.push(GameEvent::PermanentExiled { card_id: cid });
                }
                StackItem::Trigger { source, activated: false, .. } => self.rearm_state_triggers(source),
                _ => {}
            }
        }
        // CR 725.1b — remove all attackers and blockers from combat; a combat
        // cut short is over (CR 511.2).
        self.leave_combat(self.step.is_combat_phase(), &mut events);
        // CR 725.1d — the turn skips straight to the cleanup step, a banked
        // end step included.
        self.additional_end_steps = 0;
        self.steps_after_phase.clear();
        self.after_those_steps = None;
        self.step = TurnStep::End;
        self.advance_step(events)
    }

    /// CR 511.2 / 511.3 — nothing attacks or blocks any more; with `ends` the
    /// combat phase is over too, and what lasts "until end of combat" with it.
    fn leave_combat(&mut self, ends: bool, events: &mut Vec<GameEvent>) {
        self.remove_all_from_combat();
        clear_cold!(self.cant_attack_player_this_combat);
        if ends {
            self.expire_end_of_combat_effects();
            self.revert_temporary_control(&[crate::effect::Duration::EndOfCombat]);
            self.revert_temporary_copies(&[crate::effect::Duration::EndOfCombat]);
            self.end_combat_control();
            events.append(&mut self.process_attacking_token_cleanup());
        }
    }

    /// CR 725.2 — end the combat phase: exile the stack (724.2b), then leave
    /// from the end of combat step without entering it, so "at end of combat"
    /// triggers never fire (724.2e) while "until end of combat" effects expire
    /// and every creature leaves combat (724.2d).
    pub(crate) fn do_end_the_combat_phase(
        &mut self,
        events: Vec<GameEvent>,
    ) -> Result<Vec<GameEvent>, GameError> {
        // CR 725.1a / 725.2a — what triggered before the process began and
        // isn't on the stack yet ceases to exist; 724.1f / 724.2f's triggers
        // (the sweep below, the next step) still fire.
        self.scratch.quiet_events.extend(events);
        self.pending_permanent_deaths.clear();
        let mut events = Vec::new();
        while let Some(item) = self.stack.pop() {
            match item {
                StackItem::Spell { card, .. } if !card.is_token => {
                    let cid = card.id;
                    self.exile_off_stack(*card);
                    events.push(GameEvent::PermanentExiled { card_id: cid });
                }
                // CR 603.8 — off the stack, a state trigger may trigger again.
                StackItem::Trigger { source, activated: false, .. } => self.rearm_state_triggers(source),
                _ => {}
            }
        }
        self.check_state_based_actions_into(&mut events);
        self.step = TurnStep::EndCombat;
        self.advance_step(events)
    }

    // ── Automatic step effects ────────────────────────────────────────────────

    /// CR 702.50a — copy each of the active player's resolved Epic spells
    /// onto the stack at the beginning of their upkeep. The copy keeps the
    /// original targets while they're legal, else auto-picks fresh ones
    /// ("you may choose new targets"; AutoDecider keeps/repairs).
    pub fn process_epic(&mut self) -> Vec<GameEvent> {
        let p = self.active_player_idx;
        let mut events = Vec::new();
        if self.players[p].epic_spells.is_empty() {
            return events;
        }
        for at in 0..self.players[p].epic_spells.len() {
            self.epic_copy(p, at, &mut events);
        }
        events
    }

    /// One epic copy (CR 702.50a) of `p`'s `at`-th epic spell.
    pub(crate) fn epic_copy(&mut self, p: usize, at: usize, events: &mut Vec<GameEvent>) {
        let Some(e) = self.players[p].epic_spells.get(at).cloned() else { return };
        let Some(def) = crate::catalog::lookup_by_name(&e.name) else { return };
        let new_id = self.next_id();
        let mut copy = crate::card::CardInstance::new(new_id, def.clone(), p);
        // CR 707.10a — a copy of a spell ceases to exist off the stack.
        copy.is_token = true;
        let target = match &e.target {
            Some(t @ Target::Permanent(tid)) => {
                let still_legal =
                    self.battlefield_find(*tid).is_some() && self.spell_target_legal(&copy, p, t).is_ok();
                if still_legal { e.target.clone() } else { self.auto_target_for_spell(&copy, p) }
            }
            other => other.clone(),
        };
        // CR 702.50a — "you may choose new targets for the copy".
        let target = if target.is_some() && self.poses_to_person(p) {
            self.repoint_copy_target(&def, p, &target, crate::game::effects::CopyGuard::Spell(&copy))
        } else {
            target
        };
        self.push_stack(StackItem::Spell {
            card: Box::new(copy),
            caster: p,
            target,
            additional_targets: e.additional_targets.clone(),
            mode: e.mode,
            x_value: e.x_value,
            converged_value: 0,
            mana_spent: 0,
            uncounterable: false, // a copy is a spell; it can be countered (CR 707.10)
        });
        events.push(GameEvent::SpellsCopied { copy: new_id, count: 1, controller: p });
    }

    /// CR 701.52a — roll a d6; every Attraction `p` controls with that number
    /// lit up is visited, firing its visit ability (CR 718.5). A turn-based
    /// action: it doesn't use the stack, but the visit triggers do.
    pub(crate) fn roll_to_visit_attractions(&mut self, p: usize) -> Vec<GameEvent> {
        if !self.battlefield.iter().any(|c| c.controller == p && !c.definition.attraction_lights.is_empty()) {
            return Vec::new();
        }
        self.roll_to_visit(p)
    }

    /// CR 701.52a — the roll itself (a d6 die roll, CR 706.2, so "whenever you
    /// roll" listeners see it), then a visit per lit Attraction `p` controls,
    /// each counted toward `p`'s visits this turn. Shared by the turn-based
    /// action and `Effect::RollToVisitAttractions`.
    pub(crate) fn roll_to_visit(&mut self, p: usize) -> Vec<GameEvent> {
        let result = self.roll_one_die(p, 6);
        let mut events = vec![
            GameEvent::DiceRolled { player: p, count: 1, high: result },
            GameEvent::DieResult { player: p, result },
            GameEvent::RolledToVisitAttractions { player: p, result },
        ];
        let lit: Vec<CardId> = self
            .battlefield
            .iter()
            .filter(|c| c.controller == p && c.definition.attraction_lights.contains(&result))
            .map(|c| c.id)
            .collect();
        if !lit.is_empty() {
            let turn = self.turn_number;
            let seen = self.attractions_visited_this_turn(p);
            if let Some(pl) = self.players.get_mut(p) {
                pl.attractions_visited = (turn, seen + lit.len() as u32);
            }
        }
        events.extend(lit.into_iter().map(|card_id| GameEvent::AttractionVisited { card_id }));
        events
    }

    /// CR 718.5 — Attractions `p` has visited this turn.
    pub(crate) fn attractions_visited_this_turn(&self, p: usize) -> u32 {
        self.players
            .get(p)
            .map(|pl| pl.attractions_visited)
            .filter(|&(turn, _)| turn == self.turn_number)
            .map_or(0, |(_, n)| n)
    }

    /// CR 122.1i / 122.1i — rad-counter turn-based action. As the active
    /// player begins their precombat main phase, if they have any rad
    /// counters they mill that many cards; for each *nonland* card milled
    /// this way they lose 1 life and remove one rad counter.
    pub(crate) fn do_rad_counters(&mut self) -> Vec<GameEvent> {
        self.radiate(self.active_player_idx)
    }

    /// CR 729.1 — `p` mills one card per rad counter, losing 1 life and a rad
    /// counter for each nonland one.
    pub(crate) fn radiate(&mut self, p: usize) -> Vec<GameEvent> {
        use crate::card::CardType;
        let mut events = Vec::new();
        let n = self.players[p].rad_counters;
        if n == 0 {
            return events;
        }
        for _ in 0..n {
            if self.players[p].library.is_empty() {
                break;
            }
            let card = self.players[p].library.remove(0);
            let is_land = card.definition.card_types.contains(&CardType::Land);
            self.mill_card(p, card, &mut events);
            if !is_land {
                self.players[p].rad_counters = self.players[p].rad_counters.saturating_sub(1);
                // Strong, the Brutish Thespian — the radiation heals instead.
                let heals = self.battlefield.iter().any(|c| {
                    c.controller == p
                        && self.live_statics(c).iter().any(|sa| {
                            matches!(sa.effect, crate::effect::StaticEffect::GainLifeFromRadiation)
                        })
                });
                self.adjust_life_emit(p, if heals { 1 } else { -1 }, &mut events);
            }
        }
        self.check_state_based_actions_into(&mut events);
        events
    }

    /// CR 702.26 / 502.1 — phasing turn-based action at the start of the
    /// untap step: the active player's phased-out permanents phase in, and
    /// their phasing permanents (plus attachments) phase out. Not a zone
    /// change (no ETB/LTB, state kept): the `CardInstance` moves between
    /// `battlefield` and `phased_out`.
    pub fn do_phasing(&mut self) {
        let p = self.active_player_idx;
        // Direct phasers in play, computed before phase-in (so a permanent
        // that phases in this step doesn't phase straight back out), plus
        // Auras/Equipment attached to them. Computed keywords, so layer-
        // granted Phasing (Teferi's Veil) counts; `CantPhaseOut` only shrinks
        // the set, so a presence gate on Phasing is exact.
        //
        // The gate runs *outside* the freeze scope, as in `do_untap`: inside,
        // `board_keyword_in_scope` reads `frozen_effects()` and pays the
        // gather it exists to avoid, and on "no" nothing else here reads the
        // memo. In `declare_attackers_banded` / `declare_blockers` the same
        // hoist lost (+0.30 %), because `compute_permanents` runs anyway.
        let phasing_possible = self.board_keyword_in_scope(&[crate::card::Keyword::Phasing]);
        let mut to_phase_out: crate::fxhash::HashSet<crate::card::CardId> = if !phasing_possible {
            crate::fxhash::HashSet::default()
        } else {
            self.with_frozen_layers(|g| {
                g.compute_battlefield()
                    .iter()
                    .filter(|c| {
                        c.controller == p
                            && c.keywords().has_kw(&crate::card::Keyword::Phasing)
                            // CR 702.26 — Spatial Binding pins a permanent in phase.
                            && !c.keywords().has_kw(&crate::card::Keyword::CantPhaseOut)
                    })
                    .map(|c| c.id)
                    .collect()
            })
        };
        if !to_phase_out.is_empty() {
            let attached: Vec<crate::card::CardId> = self
                .battlefield
                .iter()
                .filter(|c| c.attached_to.is_some_and(|h| to_phase_out.contains(&h)))
                .map(|c| c.id)
                .collect();
            to_phase_out.extend(attached);
        }
        // Phase IN: every phased-out permanent this player controls returns —
        // except "until [source] leaves" phase-outs (CR 702.26 — Out of
        // Time), which `on_left_battlefield` returns instead.
        // CR 702.26g — a permanent that phased out *indirectly* (attached to
        // one that phased out) phases in with its host, whoever controls it:
        // another seat's Aura came back on its own controller's untap and sat
        // attached to a host still phased out (Fool's Demise, a pod).
        let mut phased_in: Vec<crate::card::CardId> = Vec::new();
        let returns_directly = |g: &Self, c: &crate::card::CardInstance| {
            c.controller == p
                && c.phased_out_by.is_none()
                && !c.attached_to.is_some_and(|h| g.phased_out.iter().any(|o| o.id == h))
        };
        // CR 702.26 — "until the end of your next turn, they can't phase in"
        // (Teferi, Timeless Voyager): a row holds while its player's next
        // turn hasn't begun — this untap step is someone else's, so once it
        // has begun it has also ended. A row whose permanent is back, or
        // whose player left the game (CR 800.4a), goes.
        if !self.cold.phase_in_locks.is_empty() {
            let expired = |g: &Self, &(id, holder, until): &(crate::card::CardId, usize, u32)| {
                !g.players[holder].is_alive()
                    || g.players[holder].turns_begun >= until
                    || !g.phased_out.iter().any(|c| c.id == id)
            };
            if self.cold.phase_in_locks.iter().any(|row| expired(self, row)) {
                let keep: Vec<(crate::card::CardId, usize, u32)> =
                    self.cold.phase_in_locks.iter().filter(|row| !expired(self, row)).copied().collect();
                self.cold.phase_in_locks = keep;
            }
        }
        let hosts: Vec<crate::card::CardId> = if self.phase_in_locked() {
            Vec::new()
        } else {
            self.phased_out
                .iter()
                .filter(|c| returns_directly(self, c) && !self.cold.phase_in_locks.iter().any(|&(id, _, _)| id == c.id))
                .map(|c| c.id)
                .collect()
        };
        let mut i = 0;
        while i < self.phased_out.len() {
            let c = &self.phased_out[i];
            if hosts.contains(&c.id) || c.attached_to.is_some_and(|h| hosts.contains(&h)) {
                let c = self.phased_out.remove(i);
                phased_in.push(c.id);
                self.phase_in_card(c);
            } else {
                i += 1;
            }
        }
        // CR 702.26 — "when this phases out" fires while the permanent is still
        // on the battlefield, so its own trigger can be found.
        if !to_phase_out.is_empty() {
            let evs: Vec<GameEvent> = to_phase_out
                .iter()
                .map(|&card_id| GameEvent::PermanentPhasedOut { card_id })
                .collect();
            self.dispatch_triggers_for_events(&evs);
        }
        // Phase OUT the set captured above.
        if !to_phase_out.is_empty() {
            let mut idx = 0;
            while idx < self.battlefield.len() {
                if to_phase_out.contains(&self.battlefield[idx].id) {
                    let c = self.battlefield.remove(idx);
                    self.phased_out.push(c);
                } else {
                    idx += 1;
                }
            }
            for &id in &to_phase_out {
                self.end_effects_tracking(id);
            }
        }
        // CR 702.26 — "when this phases in" triggers. Phasing in isn't an ETB,
        // so we dispatch a dedicated `PermanentPhasedIn` event for each.
        if !phased_in.is_empty() || !to_phase_out.is_empty() {
            // CR 704.3 — the step's sweep gate (`advance_step`) reads this.
            self.scratch.phased_since_sweep = true;
        }
        if !phased_in.is_empty() {
            let evs: Vec<GameEvent> = phased_in
                .into_iter()
                .map(|card_id| GameEvent::PermanentPhasedIn { card_id })
                .collect();
            self.dispatch_triggers_for_events(&evs);
        }
    }

    /// Blind Fury — creature-to-creature combat damage is doubled once per
    /// active doubler this turn (CR 614.x). Player-facing and noncombat damage
    /// are untouched.
    pub fn double_creature_combat_damage(&self, amount: u32) -> u32 {
        amount.saturating_mul(1u32 << self.creature_combat_damage_doublers.min(8))
    }

    /// CR 614.1a — The Sound of Drums: combat damage `source` deals, doubled
    /// once per attachment on it carrying `AttachedDealsDoubleCombatDamage`,
    /// and once per attachment on the receiving creature `to` carrying
    /// `AttachedTakesDoubleCombatDamage` (Inquisitor's Flail; "another
    /// creature", so never the equipped creature's own damage). Behind the
    /// damage-scaling presence gate, so a board without one pays a memoized
    /// flag read. Every combat-damage site passes through here, so Desperate
    /// Gambit's one-shot double rides it too (consumed per batch by
    /// `consume_combat_damage_doubles`).
    pub(crate) fn attached_combat_damage_doubling(
        &self,
        source: Option<crate::card::CardId>,
        to: Option<crate::card::CardId>,
        amount: u32,
    ) -> u32 {
        use crate::effect::StaticEffect as SE;
        let Some(src) = source else { return amount };
        // Two Gambits on one source are two replacements of the same event.
        let gambits = self.turn.double_next_damage_from.iter().filter(|&&d| d == src).count()
            + self.turn.next_combat_damage.iter().filter(|&&e| e == (src, true)).count();
        let amount = amount.saturating_mul(1u32 << gambits.min(8));
        if amount == 0 || !self.battlefield.has_damage_scaler(crate::game::card_can_scale_damage) {
            return amount;
        }
        let to = to.filter(|&t| t != src);
        let n: usize = self
            .battlefield
            .iter()
            .filter(|c| c.attached_to.is_some() && (c.attached_to == Some(src) || c.attached_to == to))
            .map(|c| {
                let on_src = c.attached_to == Some(src);
                self.live_statics(c)
                    .iter()
                    .filter(|sa| match sa.effect {
                        SE::AttachedDealsDoubleCombatDamage => on_src,
                        SE::AttachedTakesDoubleCombatDamage => !on_src,
                        _ => false,
                    })
                    .count()
            })
            .sum();
        amount.saturating_mul(1u32 << n.min(8))
    }

    /// CR 510.1a — this creature assigns no combat damage for the rest of the
    /// turn, whether by a printed keyword (Master of Cruelties) or a
    /// turn-scoped effect (Kukemssa Pirates). Both damage-assignment sites
    /// consult the same two sources; this is the read-only mirror the client
    /// badge uses.
    pub fn assigns_no_combat_damage(&self, card_id: crate::card::CardId) -> bool {
        self.assigns_no_combat_damage_this_turn.contains(&card_id)
            || self.computed_permanent(card_id).is_some_and(|cp| {
                cp.keywords().has_kw(&crate::card::Keyword::DealsNoCombatDamage)
            })
    }

    /// A stun counter on `id` can't leave it — moved as well as removed
    /// (Fear of Sleep Paralysis guards its controller's opponents').
    pub(crate) fn stun_locked_on(&self, id: crate::card::CardId) -> bool {
        self.battlefield_find(id).is_some_and(|c| self.stun_counters_stay(c.controller))
    }

    /// Whether an effect may remove `kind` counters from permanent `id`: every
    /// "remove counters" resolver asks this, so the stun lock has one gate.
    pub(crate) fn counter_removable(&self, id: crate::card::CardId, kind: crate::card::CounterType) -> bool {
        kind != crate::card::CounterType::Stun || !self.stun_locked_on(id)
    }

    /// Fear of Sleep Paralysis — "stun counters can't be removed from
    /// permanents your opponents control": true when an opponent of `seat`
    /// controls the static.
    pub(crate) fn stun_counters_stay(&self, seat: usize) -> bool {
        use crate::effect::StaticEffect;
        self.battlefield.iter().any(|c| {
            self.reaches_foe(c.controller, seat)
                && self.live_statics(c).iter().any(|sa| matches!(sa.effect, StaticEffect::OpponentsStunCountersStay))
        })
    }

    pub fn untap_prevented_by_static(&self, card_id: crate::card::CardId) -> bool {
        use crate::card::CounterType;
        let Some(card) = self.battlefield_find(card_id) else { return false };
        if card.counter_count(CounterType::Stun) > 0 {
            return true;
        }
        // Every other reason `do_untap` skips a permanent, so the client's
        // "won't untap" badge tells the same story the untap step will.
        if card.skips_controllers_untap()
            || self.computed_permanent(card.id).is_some_and(|cp| {
                cp.keywords().iter().any(|k| {
                    matches!(k, crate::card::Keyword::DoesntUntapWhileCounter(kind)
                        if card.counter_count(*kind) > 0)
                        || (matches!(
                            k,
                            crate::card::Keyword::DoesntUntapIfAttackedLastTurn
                        ) && card.attacked_own_turn)
                })
            })
            || card
                .untap_locked_by
                .is_some_and(|src| self.battlefield_find(src).is_some_and(|s| s.tapped))
            || card
                .untap_locked_while_present
                .and_then(|src| self.battlefield_find(src))
                .is_some_and(|s| card.untap_lock_controller.is_none_or(|p| usize::from(p) == s.controller))
            // Vedalken Shackles / Entrancing Lyre keep *themselves* down while
            // the lock they installed still holds.
            || self
                .temporary_control
                .iter()
                .any(|tc| tc.while_source_tapped && tc.source == Some(card_id))
        {
            return true;
        }
        // Turn-scoped player locks (Bontu's Last Reckoning, Blinding Beam).
        let pl = &self.players[card.controller];
        if (pl.lands_dont_untap_next_untap > 0 && self.is_land_now(card))
            || (pl.artifacts_dont_untap_next_untap > 0 && self.source_is_artifact(card_id))
            || (pl.creatures_dont_untap_next_untap > 0 && self.computed_is_creature(card))
            || pl.skip_next_untap_step > 0
        {
            return true;
        }
        self.untap_static_holds(card_id)
    }

    /// Whether a static ability in play keeps `card_id` tapped: the half of
    /// [`untap_prevented_by_static`](Self::untap_prevented_by_static) that
    /// isn't the permanent's own counters, flags and locks.
    fn untap_static_holds(&self, card_id: crate::card::CardId) -> bool {
        use crate::effect::{Selector, StaticEffect};
        if self.battlefield_find(card_id).is_none() {
            return false;
        }
        if self.cant_become_untapped(card_id) {
            return true;
        }
        self.battlefield.iter().chain(self.command_zone_sources()).any(|c| {
            self.live_statics(c).iter().filter_map(|sa| self.active_static(&sa.effect, c)).any(|effect| match effect {
                StaticEffect::PreventUntap { applies_to: Selector::This } => c.id == card_id,
                StaticEffect::PreventUntap { applies_to: Selector::AttachedTo(inner) }
                    if matches!(**inner, Selector::This) =>
                {
                    c.attached_to == Some(card_id)
                }
                StaticEffect::PreventUntap { applies_to: Selector::EachPermanent(req) } => {
                    self.evaluate_requirement_static(
                        req,
                        &crate::game::types::Target::Permanent(card_id),
                        c.controller,
                        Some(c.id),
                    )
                }
                StaticEffect::PreventUntapGlobal { applies_to, condition } => {
                    let hits = match applies_to {
                        Selector::This => c.id == card_id,
                        Selector::AttachedTo(inner) if matches!(**inner, Selector::This) => {
                            c.attached_to == Some(card_id)
                        }
                        Selector::EachPermanent(req) => self.evaluate_requirement_static(
                            req,
                            &crate::game::types::Target::Permanent(card_id),
                            c.controller,
                            Some(c.id),
                        ),
                        _ => false,
                    };
                    hits && condition.as_ref().is_none_or(|p| {
                        self.evaluate_predicate(
                            p,
                            &crate::game::effects::EffectContext::for_ability(
                                c.id,
                                c.controller,
                                None,
                            ),
                        )
                    })
                }
                _ => false,
            })
        })
    }

    /// CR 502 — the untap step's turn-based actions, then the bookkeeping
    /// every turn begins with. The two halves are separate because a skipped
    /// untap step (CR 614.10: Stasis, The Eon Fog) or one where nothing
    /// untaps (Mist of Stagnation) still begins a turn: "until your next
    /// turn" effects end, the land drop resets, goad lifts.
    pub fn do_untap(&mut self) {
        self.stamp_tapped_at_turn_start();
        // CR 805.8 — one charge skips the whole team's untap step.
        let charge = self.active_member_where(|pl| pl.skip_next_untap_step > 0);
        if let Some(q) = charge {
            self.players[q].skip_next_untap_step -= 1;
        }
        let mut untapped_now = Vec::new();
        self.for_each_active_member(|g| {
            let mut mine = g.untap_permanents(charge.is_some());
            if untapped_now.is_empty() {
                untapped_now = mine;
            } else {
                untapped_now.append(&mut mine);
            }
        });
        self.begin_turn_resets();
        // CR 702.108 — fire "becomes untapped" (Inspired) triggers for every
        // permanent that flipped tapped→untapped this step.
        self.announce_untapped(untapped_now);
    }

    fn announce_untapped(&mut self, untapped: Vec<GameEvent>) {
        if !untapped.is_empty() {
            self.dispatch_triggers_for_events(&untapped);
        }
    }

    /// What was tapped as the turn began, before anything untaps ("if ~
    /// started the turn untapped"). Guarded: most boards change nothing.
    pub(crate) fn stamp_tapped_at_turn_start(&mut self) {
        for c in self.battlefield.iter_mut() {
            if c.tapped_at_turn_start != c.tapped {
                c.tapped_at_turn_start = c.tapped;
            }
        }
    }

    /// CR 502.2-502.4 — phasing and untapping. Returns what became untapped
    /// (CR 702.108 Inspired) and the counters that came off instead.
    fn untap_permanents(&mut self, skip_step: bool) -> Vec<GameEvent> {
        let p = self.active_player_idx;
        // CR 614.10 / 702.26m — a skipped step (Yosei) phases and untaps
        // nothing, another player's Seedborn Muse included; what ends or ticks
        // in "the next untap step" waits. CR 302.6 — sickness is about control
        // since the turn began, so it lifts all the same.
        if skip_step {
            for c in self.battlefield.iter_mut().filter(|c| c.controller == p && c.summoning_sick) {
                c.clear_summoning_sickness();
            }
            return Vec::new();
        }
        // CR 502.1 — phasing happens first, as a turn-based action.
        self.do_phasing();
        // Untap permanents you CONTROL (a stolen creature untaps on its
        // thief's turn), not ones you own.
        //
        // CR 701.46a / 122.1d — a stun counter replaces the untap: remove
        // one counter instead of flipping `tapped`. CR 502.3 — `PreventUntap`
        // statics block the flip too (pre-computed set below). Summoning
        // sickness clears regardless (CR 302.1 / 506.4: it's the turn
        // boundary, not the untap event).
        use crate::card::CounterType;
        use crate::card::SelectionRequirement;
        use crate::effect::StaticEffect;
        // CR 502.3 — Seedborn Muse: any player *other* than the active player
        // who controls an `UntapAllYoursEachUntapStep` permanent also untaps
        // their permanents during this untap step.
        // Bontu's Last Reckoning — the active player's lands skip this untap.
        let active_lands_skip_untap = if self.players[p].lands_dont_untap_next_untap > 0 {
            self.players[p].lands_dont_untap_next_untap -= 1;
            true
        } else {
            false
        };
        // Icebreaker Kraken — and their artifacts.
        let active_artifacts_skip_untap = self.players[p].artifacts_dont_untap_next_untap > 0;
        if active_artifacts_skip_untap {
            self.players[p].artifacts_dont_untap_next_untap -= 1;
        }
        // Blinding Beam — the active player's creatures skip this untap.
        let active_creatures_skip_untap =
            if self.players[p].creatures_dont_untap_next_untap > 0 {
                self.players[p].creatures_dont_untap_next_untap -= 1;
                true
            } else {
                false
            };
        // The eight static-driven walks below (Mist of Stagnation, Seedborn
        // untappers, filtered/Endbringer, Storage Matrix, prevention, untap
        // caps, off-turn self-untappers, Urban Burgeoning) can only produce
        // anything through one of the `StaticEffect`s `card_has_untap_static`
        // names, so a board with none skips them all. The two player-scoped
        // skips are counters, not statics, and stay outside. The battlefield
        // half is a lane (PERF `(-249)`).
        let any_static = self.battlefield.has_untap_static()
            || self.command_zone_sources().any(crate::zone::card_has_untap_static);
        // Fear of Sleep Paralysis — seats whose stun counters stay put: an
        // opponent of theirs controls the static.
        let stun_locked: Vec<usize> = if any_static {
            (0..self.players.len())
                .filter(|&seat| {
                    self.battlefield.iter().any(|c| {
                        self.reaches_foe(c.controller, seat)
                            && self.live_statics(c)
                                .iter()
                                .any(|sa| matches!(sa.effect, StaticEffect::OpponentsStunCountersStay))
                    })
                })
                .collect()
        } else {
            Vec::new()
        };
        debug_assert!(
            any_static
                || !self.battlefield.iter().chain(self.command_zone_sources()).any(|c| {
                    c.definition.static_abilities.iter().any(|sa| {
                        self.static_active_is(&sa.effect, c, |e| matches!(e, StaticEffect::PermanentsDontUntap
                                    | StaticEffect::UntapAllYoursEachUntapStep
                                    | StaticEffect::UntapYoursEachUntapStepFiltered(_)
                                    | StaticEffect::UntapSelfEachOtherUntapStep
                                    | StaticEffect::UntapOnlyChosenTypeWhileUntapped
                                    | StaticEffect::PreventUntap { .. }
                                    | StaticEffect::PreventUntapGlobal { .. }
                                    | StaticEffect::CantBecomeUntapped { .. }
                                    | StaticEffect::MaxOneUntapPerStep { .. }
                                    | StaticEffect::MaxUntapsPerStep { .. }
                                    | StaticEffect::UntapSelfEachUntapStep
                                    | StaticEffect::UntapAttachedEachUntapStep))
                    })
                }),
            "card_has_untap_static missed a static do_untap reads: a lane that reads clear would skip it",
        );
        // CR 502.4 — The Eon Fog: nothing untaps in a step that is skipped. Mist of Stagnation, on the battlefield,
        // holds only what would untap in its controller's.
        let stays_down = |c: &crate::card::CardInstance| {
            self.live_statics(c).iter().any(|sa| matches!(sa.effect, StaticEffect::PermanentsDontUntap))
        };
        let mist = any_static && self.battlefield.iter().any(stays_down);
        if any_static && self.command_zone_sources().any(stays_down) {
            for c in self.battlefield.iter_mut().filter(|c| c.controller == p) {
                c.clear_summoning_sickness();
            }
            return Vec::new();
        }
        // Inline: seats, and the list dies with the untap step. PERF `(-366)`.
        let untappers: SmallVec<[usize; 4]> = {
            let mut u: SmallVec<[usize; 4]> = SmallVec::new();
            u.push(p);
            // `any_static` was the first term of the per-permanent condition,
            // so a static-free board walked the whole battlefield to answer
            // "no" 23 times. It is a board-level answer: ask it once.
            if any_static {
                for c in self.battlefield.iter() {
                    if !self.on_active_team(c.controller)
                        && !u.contains(&c.controller)
                        && c.definition.static_abilities.iter().any(|sa| {
                            self.static_active_is(&sa.effect, c, |e| matches!(e, StaticEffect::UntapAllYoursEachUntapStep))
                        })
                    {
                        u.push(c.controller);
                    }
                }
                // Horizon Boughs: everybody's, on every untap step.
                for q in 0..self.players.len() {
                    if !u.contains(&q)
                        && self.players[q].is_alive()
                        && self.command_static_sources(q).any(|c| {
                            self.live_statics(c).iter().any(|sa| matches!(sa.effect, StaticEffect::UntapAllYoursEachUntapStep))
                        })
                    {
                        u.push(q);
                    }
                }
            }
            // An emblem's "untap all permanents you control during each
            // opponent's untap step" (Teferi, Who Slows the Sunset). Emblems
            // live on the player, outside the board lane above.
            for (q, pl) in self.players.iter().enumerate() {
                if q != p
                    && pl.is_alive()
                    && !u.contains(&q)
                    && !self.same_team(q, p)
                    && pl.emblems.iter().any(|e| {
                        e.statics.iter().any(|sa| matches!(sa.effect, StaticEffect::UntapAllYoursEachUntapStep))
                    })
                {
                    u.push(q);
                }
            }
            u
        };
        // CR 502.3 — the filtered sibling (Prophet of Kruphix): an off-turn
        // controller untaps only the permanents matching the static's filter.
        let filtered_untap: crate::fxhash::HashSet<crate::card::CardId> = if !any_static {
            crate::fxhash::HashSet::default()
        } else {
            let filters: Vec<(usize, SelectionRequirement)> = self
                .battlefield
                .iter()
                .filter(|c| !self.on_active_team(c.controller) && !untappers.contains(&c.controller))
                .flat_map(|c| {
                    c.definition.static_abilities.iter().filter_map(|sa| {
                        match self.active_static_where(&sa.effect, c, |e| matches!(e, StaticEffect::UntapYoursEachUntapStepFiltered(..))) {
                            Some(StaticEffect::UntapYoursEachUntapStepFiltered(f)) => {
                                Some((c.controller, f.clone()))
                            }
                            _ => None,
                        }
                    })
                })
                .collect();
            let mut set = crate::fxhash::HashSet::default();
            // Endbringer — "untap this during each other player's untap step".
            for c in &self.battlefield {
                if c.controller != p
                    && self.live_statics(c)
                        .iter()
                        .any(|sa| matches!(sa.effect, StaticEffect::UntapSelfEachOtherUntapStep))
                {
                    set.insert(c.id);
                }
            }
            for (seat, req) in &filters {
                for c in &self.battlefield {
                    if c.controller == *seat
                        && self.evaluate_requirement(
                            req,
                            &crate::game::types::Target::Permanent(c.id),
                            *seat,
                        )
                    {
                        set.insert(c.id);
                    }
                }
            }
            set
        };
        // Storage Matrix — while an untapped one is out, each untapping player
        // picks artifact / creature / land and untaps only that type this step.
        // The auto pick is whichever type would free the most permanents.
        let matrix_choice: crate::fxhash::HashMap<usize, crate::card::CardType> = {
            let live = any_static
                && self.battlefield.iter().any(|c| {
                    !c.tapped
                        && self.live_statics(c).iter().any(|sa| {
                            matches!(sa.effect, StaticEffect::UntapOnlyChosenTypeWhileUntapped)
                        })
                });
            let mut out = crate::fxhash::HashMap::default();
            if live {
                use crate::card::CardType;
                for seat in &untappers {
                    let kinds = [CardType::Artifact, CardType::Creature, CardType::Land];
                    let decision = crate::decision::Decision::ChooseOption {
                        source: CardId(0),
                        prompt: "Untap only which type of permanent this step?".into(),
                        options: kinds.iter().map(|t| format!("{t:?}")).collect(),
                    };
                    if let Some(crate::decision::DecisionAnswer::Amount(i)) = self.rehearsed_answer(*seat, &decision) {
                        out.insert(*seat, kinds[(i as usize).min(2)].clone());
                        continue;
                    }
                    let count = |t: &CardType| {
                        self.battlefield
                            .iter()
                            .filter(|c| {
                                c.controller == *seat
                                    && c.tapped
                                    && self.computed_has_card_type(c, t.clone())
                            })
                            .count()
                    };
                    let best = [CardType::Land, CardType::Creature, CardType::Artifact]
                        .into_iter()
                        .max_by_key(|t| count(t))
                        .unwrap();
                    out.insert(*seat, best);
                }
            }
            out
        };
        let prevented: crate::fxhash::HashSet<crate::card::CardId> = {
            let mut blocked = crate::fxhash::HashSet::default();
            // Storage Matrix's off-type permanents are simply blocked.
            if !matrix_choice.is_empty() {
                for c in &self.battlefield {
                    if let Some(t) = matrix_choice.get(&c.controller)
                        && !self.computed_has_card_type(c, t.clone())
                    {
                        blocked.insert(c.id);
                    }
                }
            }
            // Walk static abilities in play and OR each PreventUntap
            // selector's match set into the blocked set. `Selector::This`
            // blocks the static's own source (Basalt/Grim Monolith);
            // `EachPermanent(req)` blocks every matching permanent.
            let mut prevent_filters: Vec<(SelectionRequirement, usize, crate::card::CardId)> = Vec::new();
            let mut global_prevent = false;
            // Same shape as `untappers` above: everything this walk can find
            // is a `static_abilities` entry, so a static-free board has none.
            // An empty slice answers that without a per-permanent test.
            let prevent_scan: &[crate::card::CardInstance] =
                if any_static { &self.battlefield } else { &[] };
            for c in prevent_scan.iter().chain(self.command_zone_sources()) {
                // Behind any gate the static wears ("if this Aura has a net counter on it").
                for effect in self.live_statics(c).iter().filter_map(|sa| self.active_static(&sa.effect, c)) {
                    match effect {
                        StaticEffect::PreventUntap {
                            applies_to: crate::effect::Selector::This,
                        } => {
                            blocked.insert(c.id);
                        }
                        StaticEffect::PreventUntap {
                            applies_to: crate::effect::Selector::EachPermanent(req),
                        } => prevent_filters.push((req.clone(), c.controller, c.id)),
                        // The global sibling reaches every seat and can be
                        // gated, so defer to the per-permanent walk.
                        StaticEffect::PreventUntapGlobal { .. } => global_prevent = true,
                        // CR 701.26b — "can't become untapped" (Blossombind).
                        StaticEffect::CantBecomeUntapped { .. } => global_prevent = true,
                        // Aura-anchored prevention ("enchanted creature doesn't
                        // untap" — Claustrophobia): block the permanent this
                        // source is attached to.
                        StaticEffect::PreventUntap {
                            applies_to: crate::effect::Selector::AttachedTo(inner),
                        } if matches!(**inner, crate::effect::Selector::This) => {
                            if let Some(host) = c.attached_to {
                                blocked.insert(host);
                            }
                        }
                        _ => {}
                    }
                }
            }
            if global_prevent {
                for id in self.battlefield.iter().map(|c| c.id).collect::<Vec<_>>() {
                    // Not the badge's wider question: a stun counter comes off
                    // in the loop below (CR 122.1d), and so do one-shot flags.
                    if self.untap_static_holds(id) {
                        blocked.insert(id);
                    }
                }
            }
            if !prevent_filters.is_empty() {
                for c in &self.battlefield {
                    if !untappers.contains(&c.controller) {
                        continue;
                    }
                    for (req, seat, src) in &prevent_filters {
                        if self.evaluate_requirement_static(
                            req,
                            &crate::game::types::Target::Permanent(c.id),
                            *seat,
                            Some(*src),
                        ) {
                            blocked.insert(c.id);
                            break;
                        }
                    }
                }
            }
            // CR 502.3 — all of these say "its controller's untap step": a Seedborn Muse's is another's. Only "can't
            // become untapped" holds there too.
            if !blocked.is_empty() && (untappers.len() > 1 || !filtered_untap.is_empty()) {
                blocked.retain(|&id| {
                    self.battlefield.find_by_id(id).is_some_and(|c| c.controller == p) || self.cant_become_untapped(id)
                });
            }
            if mist {
                blocked.extend(self.battlefield.iter().filter(|c| c.controller == p).map(|c| c.id));
            }
            // Bontu's Last Reckoning — block the active player's lands.
            if active_lands_skip_untap {
                for c in &self.battlefield {
                    if c.controller == p && self.is_land_now(c) {
                        blocked.insert(c.id);
                    }
                }
            }
            if active_artifacts_skip_untap {
                for c in &self.battlefield {
                    if c.controller == p && self.source_is_artifact(c.id) {
                        blocked.insert(c.id);
                    }
                }
            }
            // Blinding Beam — block the active player's creatures.
            if active_creatures_skip_untap {
                for c in &self.battlefield {
                    if c.controller == p && self.computed_is_creature(c) {
                        blocked.insert(c.id);
                    }
                }
            }
            blocked
        };
        // Entrancing Lyre / Vedalken Shackles tap-lock: a lock source that
        // prints "you may choose not to untap this" stays tapped while it
        // still locks something (Kill Switch, without the clause, untaps and
        // releases); a locked permanent skips its untap while its source is
        // tapped. The sets are read only by the loop's lock arms, so one walk
        // decides whether to build them; an empty set answers `contains` as
        // an unbuilt one would.
        let (any_tap_lock, any_presence_lock) = self.battlefield.iter().fold(
            (false, false),
            |(t, pr), c| {
                (t || c.untap_locked_by.is_some(), pr || c.untap_locked_while_present.is_some())
            },
        );
        let held_up = self.creatures_held_up_by_tapped_sources();
        let any_lock_source = any_tap_lock
            || !held_up.is_empty()
            || self.temporary_control.iter().any(|tc| tc.while_source_tapped);
        let lock_sources: crate::fxhash::HashSet<crate::card::CardId> = if !any_lock_source {
            crate::fxhash::HashSet::default()
        } else {
            self.battlefield
                .iter()
                .filter_map(|c| c.untap_locked_by)
                .chain(
                    self.temporary_control
                        .iter()
                        .filter(|tc| tc.while_source_tapped)
                        .filter_map(|tc| tc.source),
                )
                .chain(held_up)
                .filter(|id| {
                    self.battlefield_find(*id).is_some_and(|c| {
                        c.definition.keywords.has_kw(&crate::card::Keyword::MayChooseNotToUntap)
                    }) && !self.lost_all_abilities(*id)
                })
                .collect()
        };
        let tapped_now_set: crate::fxhash::HashSet<crate::card::CardId> = if !any_tap_lock {
            crate::fxhash::HashSet::default()
        } else {
            self.battlefield.iter().filter(|c| c.tapped).map(|c| c.id).collect()
        };
        // Shipbreaker Kraken — a presence-lock holds while its source is still
        // on the battlefield (id -> controller, for "as long as you control").
        let on_battlefield: crate::fxhash::HashMap<crate::card::CardId, usize> = if !any_presence_lock {
            crate::fxhash::HashMap::default()
        } else {
            self.battlefield.iter().map(|c| (c.id, c.controller)).collect()
        };
        // CR 502.3 — "Players can't untap more than one [filter] during their
        // untap steps" (Winter Moon, Imi Statue). Pre-resolve each cap's
        // matching permanents (the untap loop below borrows the battlefield
        // mutably), then let each player untap at most one per cap.
        // Same gate: the caps are `static_abilities` entries, so a
        // static-free board has none and the walk is dead.
        let cap_scan: &[crate::card::CardInstance] =
            if any_static { &self.battlefield } else { &[] };
        let mut untap_caps: Vec<(crate::fxhash::HashSet<crate::card::CardId>, u32)> = cap_scan
            .iter()
            .flat_map(|c| c.definition.static_abilities.iter().map(move |sa| (c, sa)))
            .filter_map(|(c, sa)| match self.active_static_where(&sa.effect, c, |e| matches!(e, StaticEffect::MaxOneUntapPerStep { .. } | StaticEffect::MaxUntapsPerStep { .. })) {
                Some(StaticEffect::MaxOneUntapPerStep { filter }) => Some((filter, 1)),
                Some(StaticEffect::MaxUntapsPerStep { filter, max }) => Some((filter, *max)),
                _ => None,
            })
            .map(|(filter, max)| {
                let set = self
                    .battlefield
                    .iter()
                    .filter(|c| {
                        self.evaluate_requirement_static(
                            filter,
                            &Target::Permanent(c.id),
                            c.controller,
                            None,
                        )
                    })
                    .map(|c| c.id)
                    .collect();
                (set, max)
            })
            .collect();
        // Dovin Baan's emblem — "your opponents can't untap more than two
        // permanents during their untap steps": one cap per opponent seat.
        for (owner, pl) in self.players.iter().enumerate() {
            for em in &pl.emblems {
                for sa in &em.statics {
                    if let StaticEffect::OpponentsMaxUntapsPerStep(max) = sa.effect {
                        for opp in (0..self.players.len()).filter(|&q| !self.same_team(q, owner)) {
                            let set = self.battlefield.iter().filter(|c| c.controller == opp).map(|c| c.id).collect();
                            untap_caps.push((set, max));
                        }
                    }
                }
            }
        }
        let mut capped_untaps: crate::fxhash::HashMap<(usize, usize), u32> =
            crate::fxhash::HashMap::default();
        // CR 502.1 — ask each `MayChooseNotToUntap` permanent's controller
        // before the loop (which borrows the battlefield mutably). Headless
        // answer is "untap" on purpose: the clause exists for combo holds the
        // engine can't see, and untapping is the ordinary line.
        let may_decline: crate::fxhash::HashSet<crate::card::CardId> = {
            let mut asking: Vec<(crate::card::CardId, usize, &'static str)> = Vec::new();
            for c in &self.battlefield {
                if c.tapped
                    && untappers.contains(&c.controller)
                    && c.definition.keywords.has_kw(&crate::card::Keyword::MayChooseNotToUntap)
                    && !self.lost_all_abilities(c.id)
                {
                    asking.push((c.id, c.controller, c.definition.name));
                }
            }
            let mut set = crate::fxhash::HashSet::default();
            for (id, seat, name) in asking {
                // A headless seat keeps down what still locks something.
                if lock_sources.contains(&id) {
                    let ask = format!("Leave {name} tapped?");
                    if self.person_says(seat, Some(id), ask, OptionalKind::Neutral).unwrap_or(true) {
                        set.insert(id);
                    }
                } else if let crate::decision::DecisionAnswer::Bool(true) =
                    self.decide_for(seat, &crate::decision::Decision::OptionalTrigger {
                        source: id,
                        description: format!("Leave {name} tapped?"),
                        kind: OptionalKind::Neutral,
                    })
                {
                    set.insert(id);
                }
            }
            // CR 502.3 — under a Winter Orb a person says which ones untap.
            if !untap_caps.is_empty() && self.poses_to_anyone() {
                // "During their untap steps": the active player's own.
                self.untaps_kept_down(p, &untap_caps, &prevented, &mut set);
            }
            set
        };
        // CR 502.3 / 613 — both untap locks are read off *computed* keywords
        // so grants count (Temporal Distortion's counters, Steel Dromedary,
        // Tangle Kelp). One whole-board layer pass answers both, behind a
        // presence gate on the two keywords. The gate runs *outside* the
        // freeze scope on purpose: inside, `board_keyword_matching` reads
        // `frozen_effects()` and pays the very gather it exists to avoid.
        let untap_lock_keyword_possible = self.board_keyword_matching(|k| {
            matches!(
                k,
                crate::card::Keyword::DoesntUntapWhileCounter(_)
                    | crate::card::Keyword::DoesntUntapIfAttackedLastTurn
                    | crate::card::Keyword::UntapsByRemoving(_)
            )
        });
        let (counter_locked, attack_locked, counter_paid) = if !untap_lock_keyword_possible {
            (Vec::new(), Vec::new(), Vec::new())
        } else {
            self.with_frozen_layers(|g| {
            let mut counter_locked: Vec<crate::card::CardId> = Vec::new();
            let mut attack_locked: Vec<crate::card::CardId> = Vec::new();
            let mut counter_paid: Vec<(crate::card::CardId, crate::card::CounterType)> = Vec::new();
            for (c, cp) in g.battlefield.iter().zip(&g.compute_battlefield()) {
                if cp.keywords().iter().any(|k| {
                    matches!(k, crate::card::Keyword::DoesntUntapWhileCounter(kind)
                        if c.counter_count(*kind) > 0)
                }) {
                    counter_locked.push(c.id);
                }
                if cp.keywords().has_kw(&crate::card::Keyword::DoesntUntapIfAttackedLastTurn) {
                    attack_locked.push(c.id);
                }
                if let Some(kind) = cp.keywords().iter().find_map(|k| match k {
                    crate::card::Keyword::UntapsByRemoving(kind) => Some(*kind),
                    _ => None,
                }) {
                    counter_paid.push((c.id, kind));
                }
            }
            (counter_locked, attack_locked, counter_paid)
            })
        };
        // Freyalise's Winds — the counter kinds whose removal replaces an untap.
        let untap_replacing: Vec<crate::card::CounterType> = self
            .battlefield
            .iter()
            .flat_map(|c| self.live_statics(c))
            .filter_map(|sa| match sa.effect {
                crate::effect::StaticEffect::CountersReplaceUntap(kind) => Some(kind),
                _ => None,
            })
            .collect();
        // Track which permanents actually flip tapped→untapped so we can
        // fire CR 702.108 Inspired ("becomes untapped") triggers afterward.
        let mut untapped_now: Vec<GameEvent> = Vec::new();
        // "Your next untap step" passes for a permanent that is another
        // player's now, too.
        let passed: SmallVec<[CardId; 4]> = self
            .battlefield
            .iter()
            .filter(|c| c.skip_next_untap && c.controller != p && c.untap_skip_seat.is_some_and(|s| usize::from(s) == p))
            .map(|c| c.id)
            .collect();
        for id in passed {
            if let Some(c) = self.battlefield_find_mut(id) {
                c.skip_next_untap = false;
                c.untap_skip_seat = None;
            }
        }
        let (instead_n, counters_instead) = self.counters_instead_of_untapping(p);
        let mut replaced_untaps: Vec<CardId> = Vec::new();
        for card in self.battlefield.iter_mut() {
            if untappers.contains(&card.controller) || filtered_untap.contains(&card.id) {
                // Summoning sickness clears only for the *active* player at the
                // turn boundary (CR 302.1 / 506.4). A Seedborn-untapped
                // permanent (controlled by another player) untaps but does not
                // shed sickness on someone else's turn.
                let active = card.controller == p;
                if prevented.contains(&card.id) {
                    // CR 502.3 — untap is prevented. Summoning sickness still
                    // clears per CR 506.4 (the turn-boundary tag, not the
                    // untap event).
                    if active {
                        card.clear_summoning_sickness();
                    }
                    continue;
                }
                // CR 702.83 — an exerted creature skips this untap. The flag
                // is one-shot: clear it so the creature untaps normally next
                // turn. No tapped→untapped flip, so no Inspired trigger. It
                // names *its controller's* untap step: a Seedborn untap on
                // another player's step neither honours nor spends it.
                if active && card.skips_controllers_untap() {
                    if card.untap_skips_after_next > 0 {
                        card.untap_skips_after_next -= 1;
                    } else {
                        card.skip_next_untap = false;
                    }
                    card.clear_summoning_sickness();
                    continue;
                }
                // Goblin Rock Sled / Tangle Kelp — "doesn't untap … if it
                // attacked during your last turn". `attacked_own_turn` still
                // holds the previous own-turn attack; the roll-over into
                // `attacked_last_turn` happens after this loop.
                if active && card.attacked_own_turn && attack_locked.contains(&card.id) {
                    card.clear_summoning_sickness();
                    continue;
                }
                // Steel Dromedary / Temporal Distortion — "doesn't untap …
                // if it has a [kind] counter on it" (printed or granted).
                if active && counter_locked.contains(&card.id) {
                    card.clear_summoning_sickness();
                    continue;
                }
                // CR 502.1 — "you may choose not to untap this" (Hisoka's
                // Guard). Asked as "leave tapped?", so a headless seat's
                // default `false` untaps normally.
                if card.tapped && may_decline.contains(&card.id) {
                    if active {
                        card.clear_summoning_sickness();
                    }
                    continue;
                }
                // A locked permanent skips its untap while its source is still
                // tapped on the battlefield; otherwise the lock releases.
                if let Some(src) = card.untap_locked_by {
                    if tapped_now_set.contains(&src) {
                        if active {
                            card.clear_summoning_sickness();
                        }
                        continue;
                    }
                    card.untap_locked_by = None;
                }
                if let Some(src) = card.untap_locked_while_present {
                    // Shipbreaker Kraken — the lock also ends once its locker
                    // no longer controls the source (CR 611.2b: for good).
                    if on_battlefield.get(&src).is_some_and(|&ctl| {
                        card.untap_lock_controller.is_none_or(|p| usize::from(p) == ctl)
                    }) {
                        if active {
                            card.clear_summoning_sickness();
                        }
                        continue;
                    }
                    card.untap_locked_while_present = None;
                    card.untap_lock_controller = None;
                }
                // CR 614 — the untap itself is replaced: Freyalise's Winds takes the counters off instead, Bewitching
                // Leechcraft asks for one.
                if active && card.tapped && counters_instead.contains(&card.id) {
                    card.clear_summoning_sickness();
                    replaced_untaps.push(card.id);
                    continue;
                }
                if active && card.tapped {
                    if let Some(kind) = untap_replacing.iter().copied().find(|k| card.counter_count(*k) > 0) {
                        let n = card.counter_count(kind);
                        card.remove_counters(kind, n);
                        untapped_now.push(GameEvent::CounterRemoved { card_id: card.id, counter_type: kind, count: n });
                        card.clear_summoning_sickness();
                        continue;
                    }
                    if let Some((_, kind)) = counter_paid.iter().find(|(id, _)| *id == card.id) {
                        if card.remove_counters(*kind, 1) == 0 {
                            card.clear_summoning_sickness();
                            continue;
                        }
                        untapped_now.push(GameEvent::CounterRemoved { card_id: card.id, counter_type: *kind, count: 1 });
                        // CR 704.3 — a 0/0 that paid its last +1/+1 counter dies at the next check.
                        self.scratch.phased_since_sweep = true;
                    }
                }
                // CR 502.3 — a tapped permanent beyond the first this player
                // untaps under any active cap stays tapped.
                if active
                    && card.tapped
                    && let Some(i) = untap_caps.iter().position(|(s, _)| s.contains(&card.id))
                {
                    let n = capped_untaps.entry((i, card.controller)).or_insert(0);
                    if *n >= untap_caps[i].1 {
                        card.clear_summoning_sickness();
                        continue;
                    }
                    *n += 1;
                }
                if card.counter_count(CounterType::Stun) > 0 {
                    if !stun_locked.contains(&card.controller) {
                        untapped_now.push(stun_shed(card));
                    }
                } else if card.tapped {
                    untapped_now.push(GameEvent::PermanentUntapped { card_id: card.id });
                    card.tapped = false;
                }
                if active {
                    card.clear_summoning_sickness();
                }
            }
        }
        // CR 502.1 — Undiscovered Paradise: the bounce is part of the untap
        // turn-based action, so it happens here rather than as a trigger.
        let bouncing: Vec<CardId> = self
            .battlefield
            .iter()
            .filter(|c| c.bounce_at_next_untap && untappers.contains(&c.controller))
            .map(|c| c.id)
            .collect();
        for id in bouncing {
            if let Some(c) = self.battlefield_find_mut(id) {
                c.bounce_at_next_untap = false;
            }
            let ctx = crate::game::effects::EffectContext::for_ability(id, p, None);
            let mut evs = Vec::new();
            self.move_card_to(
                id,
                &crate::effect::ZoneDest::Hand(crate::effect::PlayerRef::OwnerOfMoved),
                &ctx,
                &mut evs,
            );
            self.dispatch_triggers_for_events(&evs);
        }
        // CR 502.3 — "untap this during each other player's untap step"
        // (Thousand Moons Infantry): on someone else's untap step, untap each
        // such permanent not already untapped (Stun counters still apply).
        // Summoning sickness is untouched. Behind `any_static` like the walks
        // above (PERF `(-226)`); the `&mut` iteration is no second unshare.
        if any_static {
            let stripped = self.stripped_permanents();
            for card in self.battlefield.iter_mut() {
                if untappers.contains(&card.controller) || stripped.contains(&card.id) {
                    continue;
                }
                if !card.definition.static_abilities
                    .iter()
                    .any(|sa| matches!(sa.effect, StaticEffect::UntapSelfEachUntapStep))
                {
                    continue;
                }
                if card.counter_count(CounterType::Stun) > 0 {
                    if !stun_locked.contains(&card.controller) {
                        untapped_now.push(stun_shed(card));
                    }
                } else if card.tapped {
                    untapped_now.push(GameEvent::PermanentUntapped { card_id: card.id });
                    card.tapped = false;
                }
            }
        }
        // CR 502.3 — an Aura's "Enchanted land has 'Untap this land during
        // each other player's untap step'" (Urban Burgeoning): the granted
        // ability is the land's, so "other" is relative to the LAND's
        // controller, not the Aura's.
        let untap_hosts: Vec<CardId> = if !any_static {
            Vec::new()
        } else {
            self.battlefield
                .iter()
                .filter(|src| {
                    self.live_statics(src).iter().any(|sa| {
                        matches!(sa.effect, StaticEffect::UntapAttachedEachUntapStep)
                    })
                })
                .filter_map(|src| src.attached_to)
                .filter(|host| self.battlefield_find(*host).is_some_and(|h| !untappers.contains(&h.controller)))
                .collect()
        };
        for host in untap_hosts {
            if let Some(card) = self.battlefield.find_by_id_mut(host) {
                if card.counter_count(CounterType::Stun) > 0 {
                    if !stun_locked.contains(&card.controller) {
                        untapped_now.push(stun_shed(card));
                    }
                } else if card.tapped {
                    card.tapped = false;
                    untapped_now.push(GameEvent::PermanentUntapped { card_id: host });
                }
            }
        }
        self.put_untap_counters(instead_n, replaced_untaps, &mut untapped_now);
        untapped_now
    }

    /// Turn-start bookkeeping that belongs to the turn beginning, not to
    /// untapping — run even when the untap step is skipped (see `do_untap`).
    pub(crate) fn begin_turn_resets(&mut self) {
        let team = self.turn_team();
        // CR 701.15 — goad lasts "until your next turn." When the goader's
        // (= active player p's) turn begins, drop their goad on every
        // creature so the must-attack requirement lifts. CR 800.4m — a
        // departed goader's turn "would have begun" at this boundary, so
        // their goad lifts here too rather than never (zero in a duel).
        let departed = self.departed_seats_skipped_into_this_turn();
        let ends = |g: usize| team.has(g) || departed & (1u64 << (g & 63)) != 0;
        // CR 611.2b — "until your next turn" control ends as that turn begins
        // (it used to snap back in the cleanup of the turn it was taken).
        self.revert_temporary_control(&[crate::effect::Duration::UntilNextTurn]);
        // Every write below is gated on the field not already holding the
        // value: each is a `DerefMut` on a CoW `CardData`, i.e. a deep copy
        // of the permanent, and on a quiet board none of these flags is set.
        self.note_combat_history();
        // The phased-out too: their time runs as well (CR 702.26f).
        let away = if self.phased_out.is_empty() { None } else { Some(self.phased_out.iter_mut()) };
        for card in self.battlefield.iter_mut().chain(away.into_iter().flatten()) {
            if card.cold_any(|k| k.goaded_by.iter().any(|&g| ends(g))) {
                card.goaded_by.retain(|&g| !ends(g));
            }
            // CR 701.35 — detain lasts "until your next turn"; lift it when the
            // detaining player's (= active player p's) turn begins.
            if card.detained_by.is_some_and(ends) {
                card.detained_by = None;
            }
            // CR 702.142 — "attacked this turn" (Boast gate) resets each turn.
            if card.attacked_this_turn {
                card.attacked_this_turn = false;
                card.times_attacked_this_turn = 0;
                card.attacked_players = 0;
            }
            if card.definition.keywords.has_kw(&crate::card::Keyword::CantAttackPlayerAttackedThisTurn)
                && card.cold_any(|k| k.combat_defenders.is_some())
            {
                card.combat_defenders = None;
            }
            if card.blocked_this_turn {
                card.blocked_this_turn = false;
            }
            if card.tapped_this_turn {
                card.tapped_this_turn = false;
                card.tapped_again_this_turn = false;
            }
            if team.has(card.controller) {
                // "…during your last turn" rolls over as its controller's turn
                // begins (Giant Turtle), and so does a pending Wall of Dust
                // attack ban — armed on the previous turn, live on this one.
                if card.attacked_last_turn != card.attacked_own_turn {
                    card.attacked_last_turn = card.attacked_own_turn;
                }
                if card.attacked_own_turn {
                    card.attacked_own_turn = false;
                }
                match card.attack_ban {
                    crate::card::AttackBan::Pending => {
                        card.attack_ban = crate::card::AttackBan::Active;
                    }
                    crate::card::AttackBan::None => {}
                    _ => card.attack_ban = crate::card::AttackBan::None,
                }
            }
        }
        for p in self.active_team_members() {
            self.reset_seat_for_its_turn(p);
        }
        // "Opponents' spells cost more until your next turn" expires too
        // (Elspeth Conquers Death II).
        // CR 800.4m — a departed controller's "until your next turn" ends
        // where that turn would have begun (`ends`), never "indefinitely".
        retain_cold!(self.turn_scoped_spell_taxes, |t| !ends(t.controller));
        // "Opponents can't cast spells named X until your next turn"
        // (Academic Probation mode 0) expires as the lock owner's turn begins.
        for q in 0..self.players.len() {
            if ends(q) && !self.players[q].opponents_cant_cast_named.is_empty() {
                self.players[q].opponents_cant_cast_named.clear();
            }
            if ends(q) && !self.players[q].seats_cant_cast_named.is_empty() {
                self.players[q].seats_cant_cast_named.clear();
            }
            if ends(q) && !self.players[q].nobody_can_play_named.is_empty() {
                self.players[q].nobody_can_play_named.clear();
            }
            if ends(q) && !self.players[q].opponents_cant_cast_mv.is_empty() {
                self.players[q].opponents_cant_cast_mv.clear();
            }
        }
        // Stagger damage-doubling windows expire as the registrant's turn
        // begins (Lightning, Army of One).
        retain_cold!(self.staggered_damage_players, |(_, reg)| !ends(*reg));
        // Single Combat ("until the end of your next turn") ends at its
        // registrant's cleanup; a DEPARTED registrant's ends here, where that
        // turn would have begun (CR 800.4m) — else nobody casts a creature
        // spell for the rest of the game.
        retain_cold!(self.creature_pw_cast_locks, |(reg, _)| team.has(*reg) || !ends(*reg));
        retain_cold!(self.tripled_combat_damage_to_opponents, |(_, reg)| !ends(*reg));
        // "Until your next turn, whenever a creature attacks you…" floating
        // triggers (Tamiyo +2) expire as their controller's turn begins.
        self.delayed_triggers.retain(|dt| {
            !(matches!(
                dt.kind,
                crate::game::types::DelayedKind::CreatureAttacksYouUntilYourNextTurn(_)
                    | crate::game::types::DelayedKind::OpponentCreatureAttacksUntilYourNextTurn
                    | crate::game::types::DelayedKind::MatchingCreatureEntersUntilYourNextTurn(_)
                    | crate::game::types::DelayedKind::SourceDealsCombatDamageUntilYourNextTurn(_)
                    | crate::game::types::DelayedKind::SourceDealsCombatDamageToPlayerUntilYourNextTurn(_)
            ) && team.has(dt.controller))
        });
        // Reset the Bloodthirst "damaged this turn" flag for *every* player
        // CR 701.38 — a vote-control grant lasts only for its own turn.
        self.vote_controller_this_turn = None;
        // CR 726 — snapshot the crown for "…as the turn began" riders.
        self.monarch_at_turn_start = self.monarch;
        // at the turn boundary (not just the active player) so a creature
        // cast on your turn reads damage dealt since this turn began.
        //
        // Collections in the [`PlayerCold`] group are cleared behind an
        // `is_empty()` guard: `clear()` on an empty one still takes `&mut`,
        // and that unshares the whole cold group for nothing.
        if !self.convoke_granted_spells.is_empty() {
            self.convoke_granted_spells.clear();
        }
        if !self.rebound_granted_spells.is_empty() {
            self.rebound_granted_spells.clear();
        }
        if !self.spell_keyword_grants.is_empty() {
            self.spell_keyword_grants.clear();
        }
        if !self.convoked_by.is_empty() {
            self.convoked_by.clear();
        }
        // Nuka-Nuke Launcher — the grant lasts through its player's next turn.
        for i in 0..self.players.len() {
            if self.players[i].rad_per_cast == 0 {
                continue;
            }
            let pl = &mut self.players[i];
            if team.has(i) && !pl.rad_per_cast_their_turn {
                pl.rad_per_cast_their_turn = true;
            } else if !team.has(i) && pl.rad_per_cast_their_turn {
                pl.rad_per_cast = 0;
                pl.rad_per_cast_their_turn = false;
            }
        }
        // Named now, while the sources can still be found (Herald of Vengeance).
        let damagers: Vec<Vec<_>> = self
            .players
            .iter()
            .map(|p| {
                let of = |id: &CardId| self.find_card_anywhere(*id).or_else(|| self.lki_snapshot(*id));
                p.creatures_that_damaged_me_this_turn.iter().filter_map(of).map(|c| c.definition.name).collect()
            })
            .collect();
        let plane_silenced = self.cold.planar.silenced.clone();
        for (pl, damagers) in self.players.iter_mut().zip(damagers) {
            // `Player` is a CoW handle over `PlayerData`, so each of the ~55
            // writes below was its own `Player::deref_mut` -> `Arc::make_mut`.
            // One reach for the whole reset: the same single unshare, and
            // ~54 fewer refcount checks per seat per untap step.
            let pl = &mut **pl;
            let noncombat = pl.damage_taken_this_turn > pl.combat_damage_taken_this_turn;
            if pl.dealt_noncombat_damage_last_turn != noncombat {
                pl.dealt_noncombat_damage_last_turn = noncombat;
            }
            pl.was_dealt_damage_this_turn = false;
            pl.damage_taken_this_turn = 0;
            pl.greatest_hit_this_turn = 0;
            if !pl.damage_by_source_this_turn.is_empty() {
                pl.damage_by_source_this_turn.clear();
            }
            pl.combat_damage_taken_this_turn = 0;
            pl.token_copy_replacement_used_this_turn = false;
            pl.tokens_created_this_turn = 0;
            pl.treasures_created_this_turn = 0;
            if pl.artifact_ability_activated_this_turn {
                pl.artifact_ability_activated_this_turn = false;
            }
            if pl.explored_this_turn {
                pl.explored_this_turn = false;
            }
            if pl.unearthed_this_turn {
                pl.unearthed_this_turn = false;
            }
            if pl.aimed_at_a_creature_this_turn {
                pl.aimed_at_a_creature_this_turn = false;
            }
            if pl.own_creature_ability_this_turn {
                pl.own_creature_ability_this_turn = false;
            }
            pl.cards_cycled_this_turn = 0;
            if pl.die_shift_used_this_turn {
                pl.die_shift_used_this_turn = false;
            }
            if pl.ventured_this_turn {
                pl.ventured_this_turn = false;
            }
            if pl.next_creature_spell_flash_this_turn {
                pl.next_creature_spell_flash_this_turn = false;
            }
            if !pl.next_matching_spell_flash.is_empty() {
                pl.next_matching_spell_flash.clear();
            }
            if !pl.matching_spells_flash_this_turn.is_empty() {
                pl.matching_spells_flash_this_turn.clear();
            }
            pl.token_doublings_this_turn = 0;
            pl.steals_opponent_tokens_this_turn = false;
            pl.poison_capped_this_turn = false;
            pl.lost_life_last_turn = pl.lost_life_this_turn;
            pl.drew_last_turn = pl.cards_drawn_this_turn > 0;
            pl.lost_life_this_turn = false;
            pl.life_lost_this_turn = 0;
            if !damagers.is_empty() || !pl.last_turns_damager_names.is_empty() {
                pl.last_turns_damager_names = damagers;
            }
            pl.creatures_that_damaged_me_this_turn.clear();
            pl.creatures_that_combat_damaged_me_this_turn.clear();
            pl.lands_entered_this_turn = 0;
            // "If you played a land this turn" is asked on every player's turn (River of Tears).
            pl.lands_played_this_turn = 0;
            pl.creature_spell_countered_by_opponent_this_turn = false;
            pl.noncreature_destroyed_by_opponent_this_turn = false;
            pl.prowl_types_this_turn.clear();
            pl.prowl_any_type_this_turn = false;
            // Veil of Summer's "this turn" riders clear at the turn boundary
            // for every seat (CR 514.2 cleanup-scope grants).
            if !pl.next_draw_replacements.is_empty() {
                pl.next_draw_replacements.clear();
            }
            // CR 901.9 — the planar-die roll surcharge resets each turn.
            pl.planar_die_rolls_this_turn = 0;
            pl.spells_uncounterable_this_turn = false;
            pl.creature_spells_uncounterable_this_turn = false;
            pl.uncounterable_by_spell_colors_this_turn = crate::mana::ColorSet::empty();
            pl.creatures_untargetable_by_spell_colors_this_turn = crate::mana::ColorSet::empty();
            if !pl.hexproof_from_colors_this_turn.is_empty() {
                pl.hexproof_from_colors_this_turn.clear();
            }
            pl.cast_blue_or_black_this_turn = false;
            pl.spell_casts_this_turn.clear();
            if !pl.statics_ignored_this_turn.is_empty() {
                pl.statics_ignored_this_turn.clear();
            }
            // Hope of Ghirapur's lock lasts until the locker's next turn.
            if pl.noncreature_locked_by != 0 {
                for q in 0..64 {
                    if team.has(q) {
                        pl.noncreature_locked_by &= !(1u64 << q);
                    }
                }
            }
            pl.cant_cast_noncreature_this_turn = pl.noncreature_locked_by != 0;
            if !pl.locks_until_turn_of.is_empty() {
                pl.locks_until_turn_of.retain(|l| !team.has(l.by));
            }
            pl.free_spells_from_hand_this_turn = false;
            pl.play_from_graveyard_this_turn = false;
            if pl.used_graveyard_this_turn {
                pl.used_graveyard_this_turn = false;
            }
            pl.graveyard_bound_exiled_this_turn = false;
            // Innocuous Researcher's lock outlasts the boundary.
            pl.silenced_this_turn = pl.silenced_until_their_turn || plane_silenced.contains(&pl.id.0);
            pl.warped_spell_this_turn = false;
            pl.searched_library_this_turn = false;
            pl.flipped_coin_this_turn = false;
            pl.shroud_this_turn = false;
            pl.all_damage_prevented_this_turn = false;
            if !pl.protection_colors_eot.is_empty() {
                pl.protection_colors_eot = crate::mana::ColorSet::empty();
            }
            if pl.protected_from_seats_eot != 0 {
                pl.protected_from_seats_eot = 0;
            }
            pl.cards_to_graveyard_this_turn = 0;
            pl.creature_cards_to_graveyard_this_turn = 0;
            pl.spell_tax_this_turn = 0;
            pl.kicked_spells_cast_this_turn = 0;
            pl.graveyard_ids_this_turn.clear();
            pl.graveyard_ids_at_combat = 0;
            if !pl.milled_ids_this_turn.is_empty() {
                pl.milled_ids_this_turn.clear();
            }
            if !pl.binned_from_library_this_turn.is_empty() {
                pl.binned_from_library_this_turn.clear();
            }
            pl.descended_this_turn = false;
            pl.descend_count_this_turn = 0;
            if !pl.discarded_this_turn.is_empty() {
                pl.discarded_this_turn.clear();
            }
            pl.permanents_sacrificed_this_turn = 0;
            pl.artifacts_sacrificed_this_turn = 0;
            pl.nontoken_sacrificed_this_turn = 0;
            pl.foods_sacrificed_this_turn = 0;
            pl.clues_sacrificed_this_turn = 0;
            pl.artifacts_or_creatures_sacrificed_this_turn = 0;
            pl.sacrificed_card_types_this_turn = 0;
            pl.dealt_combat_damage_to_player_this_turn = false;
            // CR 702.173a — Freerunning's combat-damage gate is per-turn.
            if pl.freerunning_unlocked_this_turn {
                pl.freerunning_unlocked_this_turn = false;
            }
            if pl.attacked_by_assassins_of != 0 {
                pl.attacked_by_assassins_of = 0;
            }
            // Quest for Pure Flame's turn-scoped source-damage doubling.
            pl.double_your_source_damage_this_turn = 0;
            pl.red_source_damage_bonus_this_turn = 0;
            pl.triple_your_source_damage_to_opponents_this_turn = 0;
            pl.double_your_source_damage_to_opponents_this_turn = 0;
            pl.exiles_uncast_creatures_this_turn = false;
            pl.exiles_uncast_nontokens_this_turn = false;
            // Turf Wound's land-play lock is turn-scoped.
            pl.cant_play_lands_this_turn = false;
            if !pl.cant_cast_matching_this_turn.is_empty() {
                pl.cant_cast_matching_this_turn.clear();
            }
            pl.cant_activate_nonmana_abilities_this_turn = false;
            pl.cant_activate_mana_abilities_this_turn = false;
            pl.creature_spells_as_flash_this_turn = false;
            pl.sorcery_spells_as_flash_this_turn = false;
            pl.creatures_untargetable_by_opponents_this_turn = false;
            pl.spells_as_flash_this_turn = false;
            pl.cast_from_graveyard_top_this_turn = false;
            if !pl.next_spell_uncounterable.is_empty() {
                pl.next_spell_uncounterable.clear();
            }
            // CR 700.13 — "committed a crime this turn" resets each turn.
            pl.committed_crime_this_turn = false;
            pl.investigated_this_turn = false;
            pl.permanent_to_hand_this_turn = false;
            // CR 708 — "entered face down / turned face up this turn" resets.
            pl.face_down_activity_this_turn = false;
            pl.face_down_entered_this_turn = false;
            // Warped Space's once-per-turn free cast from exile.
            pl.free_exile_cast_used_this_turn = false;
            pl.life_alt_cast_used_this_turn = false;
            pl.zero_alt_casts_this_turn = 0;
            if !pl.free_type_cast_budgets.is_empty() {
                pl.free_type_cast_budgets.clear();
            }
            pl.life_alt_next_spell_this_turn = false;
            pl.next_spell_convoke_this_turn = false;
            pl.next_is_spell_storm_this_turn = false;
            pl.next_spell_improvise_this_turn = false;
            pl.next_spell_flash_this_turn = false;
            if !pl.next_typed_spell_flash_this_turn.is_empty() {
                pl.next_typed_spell_flash_this_turn.clear();
            }
            pl.creatures_exiled_from_control_this_turn = 0;
            // CR 401.6 — turn-scoped play-from-top permission ends at cleanup.
            pl.play_from_top_this_turn = false;
            pl.play_from_top_pay_life_this_turn = false;
            if !pl.may_play_library_top_of.is_empty() {
                pl.may_play_library_top_of.clear();
            }
            if !pl.may_play_hand_of.is_empty() {
                pl.may_play_hand_of.clear();
            }
            // Johann's once-per-turn top-of-library cast resets each turn.
            pl.cast_from_library_top_this_turn = false;
        }
        if self.exile.arrivals() != 0 {
            self.exile.take_arrivals();
        }
        // Azor's "during that player's next turn" cast locks arm now (after the per-turn clear above); a
        // departed seat's are dropped.
        if !self.cast_locks_next_turn.is_empty() {
            for (seat, filter) in std::mem::take(&mut self.cast_locks_next_turn) {
                if team.has(seat) {
                    self.players[seat].cant_cast_matching_this_turn.push(filter);
                } else if !ends(seat) {
                    self.cast_locks_next_turn.push((seat, filter));
                }
            }
        }
        // "This turn" is the one shared current turn, so "if you gained life
        // this turn" resets for EVERY player at each untap. Unlike land drops
        // (`lands_played_this_turn`), life gain happens on any turn; resetting
        // only the active player kept Thornfist Striker's pump on through the
        // opponent's whole turn.
        for pl in &mut self.players {
            pl.life_gained_this_turn = 0;
            pl.life_at_turn_start = pl.life;
            if pl.nonmana_activations_this_turn != 0 {
                pl.nonmana_activations_this_turn = 0;
            }
            if pl.dilemmas_faced_this_turn != 0 {
                pl.dilemmas_faced_this_turn = 0;
            }
            if pl.returned_to_hand_this_turn != 0 {
                pl.returned_to_hand_this_turn = 0;
            }
            // "For the first time each turn" life-gain gates key on the same
            // turn boundary.
            pl.gained_life_earlier_this_turn = false;
            if pl.life_gain_events_this_turn != 0 {
                pl.life_gain_events_this_turn = 0;
            }
            if pl.token_batches_this_turn != 0
                || pl.surveil_batches_this_turn != 0
                || pl.scry_batches_this_turn != 0
                || pl.life_loss_batches_this_turn != 0
                || pl.first_batches_this_turn != [0; 4]
            {
                pl.token_batches_this_turn = 0;
                pl.surveil_batches_this_turn = 0;
                pl.scry_batches_this_turn = 0;
                pl.life_loss_batches_this_turn = 0;
                pl.first_batches_this_turn = [0; 4];
            }
            // Cards drawn "this turn" is the same kind of tally: every seat
            // draws on other players' turns (Elenda and Azor's end step,
            // "your second card each turn", Spirit of the Labyrinth's cap),
            // so it resets for every player, not only the active one.
            if pl.cards_drawn_this_turn != 0 {
                pl.cards_drawn_this_turn = 0;
            }
            if pl.drew_in_own_draw_step {
                pl.drew_in_own_draw_step = false;
            }
            // The same "this turn" tallies, read at instant speed and in other
            // players' end steps (a Lorehold "a card left your graveyard this
            // turn" instant on an opponent's turn, revolt, morbid-style
            // gates): reset for every seat, or a non-active seat's own last
            // turn stood through every turn after it. Gated per field: each
            // write unshares the seat's data.
            if pl.energy_spent_this_turn != 0 {
                pl.energy_spent_this_turn = 0;
            }
            if pl.cards_left_graveyard_this_turn != 0 || pl.creature_cards_left_graveyard_this_turn != 0 {
                pl.cards_left_graveyard_this_turn = 0;
                pl.creature_cards_left_graveyard_this_turn = 0;
            }
            if pl.creatures_died_this_turn != 0 {
                pl.creatures_died_this_turn = 0;
            }
            if pl.zuberas_died_this_turn != 0 {
                pl.zuberas_died_this_turn = 0;
            }
            if pl.permanent_left_battlefield_this_turn {
                pl.permanent_left_battlefield_this_turn = false;
                pl.creature_left_battlefield_this_turn = false;
                pl.creatures_left_battlefield_count = 0;
            }
            if pl.bends_this_turn != 0 {
                pl.bends_this_turn = 0;
            }
            if pl.cards_exiled_this_turn != 0 || pl.cards_discarded_this_turn != 0 {
                pl.cards_exiled_this_turn = 0;
                pl.cards_discarded_this_turn = 0;
            }
            // Per-spell-type tallies (instants cast on an opponent's turn
            // count) and the one-shot discounts keyed off them, in lockstep (a
            // stale `granted_at == 0` entry would otherwise re-match).
            if pl.instants_or_sorceries_cast_this_turn != 0
                || pl.greatest_is_mana_value_this_turn != 0
                || pl.creatures_cast_this_turn != 0
                || pl.historic_spells_cast_this_turn != 0
                || !pl.pending_is_discounts.is_empty()
                || !pl.pending_spell_discounts.is_empty()
                || !pl.next_matching_spell_discounts.is_empty()
                || !pl.free_next_spells.is_empty()
                || !pl.pending_affinity_next_spell.is_empty()
                || !pl.pending_affinity_next_noncreature.is_empty()
            {
                let pl = &mut **pl;
                pl.instants_or_sorceries_cast_this_turn = 0;
                pl.greatest_is_mana_value_this_turn = 0;
                pl.creatures_cast_this_turn = 0;
                pl.historic_spells_cast_this_turn = 0;
                pl.pending_is_discounts.clear();
                pl.pending_spell_discounts.clear();
                pl.next_matching_spell_discounts.clear();
                pl.free_next_spells.clear();
                pl.pending_affinity_next_spell.clear();
                pl.pending_affinity_next_noncreature.clear();
            }
        }
        if !self.deaths.creature_deaths_this_turn.is_empty() {
            self.deaths.creature_deaths_this_turn.clear();
        }
        // EOE Void — reset the game-wide "a nonland permanent left this turn"
        // flag at the turn boundary.
        self.nonland_permanent_left_bf_this_turn = false;
        // Teyo's −2 lasts until its controller's next turn.
        if matches!(self.temporary_attack_direction, Some((_, s)) if ends(s)) {
            self.temporary_attack_direction = None;
        }
        // CR 609.4b — the permission lasts the turn, for every seat
        // that was granted one.
        for pl in self.players.iter_mut() {
            // Gated: the write unshares the seat's whole `PlayerData`, and
            // the flag is false on every seat that was never granted one.
            if pl.may_spend_any_color_this_turn {
                pl.may_spend_any_color_this_turn = false;
            }
            if pl.any_type_spells_this_turn != 0 {
                pl.any_type_spells_this_turn = 0;
            }
        }
        // Reset per-spell-type tallies (instant/sorcery vs creature casts),
        // which refine `spells_cast_this_turn` (Potioner's Trove).
        // CR 104.3d / 704.3 — a seat that couldn't lose this turn may have to
        // now (21 commander damage taken under Everybody Lives!): the end
        // leaves no event, so the step-advance sweep gate is told.
        if self.players.iter().any(|pl| pl.cant_lose_this_turn) {
            self.scratch.phased_since_sweep = true;
        }
        // Clear "this turn" lifegain locks for every player: "this turn" is
        // the current turn, and the lock sits on whichever player was
        // targeted (Skullcrack), not the active one.
        for pl in &mut self.players {
            let pl = &mut **pl;
            pl.cannot_gain_life_this_turn = false;
            pl.life_locked_this_turn = false;
            pl.hexproof_this_turn = false;
            pl.cant_lose_life_this_turn = false;
            // CR 104.3d — Angel's Grace's protections end with the turn.
            pl.cant_lose_this_turn = false;
            pl.damage_floor_this_turn = false;
        }
        // Deep Water / Dark Sphere / Blood of the Martyr all expire with the
        // turn they were made in.
        for pl in &mut self.players {
            let pl = &mut **pl;
            pl.lands_produce_color_this_turn = None;
            if !pl.halved_sources.is_empty() {
                pl.halved_sources.clear();
            }
            if !pl.mirrored_sources.is_empty() {
                pl.mirrored_sources.clear();
            }
            pl.creature_damage_to_you_this_turn = false;
        }
    }

    /// [`begin_turn_resets`](Self::begin_turn_resets) for one active player:
    /// what resets or expires on that seat as its own turn begins.
    fn reset_seat_for_its_turn(&mut self, p: usize) {
        // CR 611.2b — "until your next turn, whenever …" emblems end now.
        if self.players[p].emblems.iter().any(|e| e.until_your_next_turn) {
            self.players[p].emblems.retain(|e| !e.until_your_next_turn);
        }
        self.players[p].lands_played_this_turn = 0;
        if !self.players[p].graveyard_cast_types_this_turn.is_empty() {
            self.players[p].graveyard_cast_types_this_turn.clear();
        }
        self.players[p].equips_activated_this_turn = 0;
        if self.players[p].milled_spell_cast_this_turn
            || self.players[p].milled_land_played_this_turn
            || self.players[p].milled_once_used_this_turn
        {
            self.players[p].milled_spell_cast_this_turn = false;
            self.players[p].milled_land_played_this_turn = false;
            self.players[p].milled_once_used_this_turn = false;
        }
        if !self.players[p].graveyard_sac_cast_sources_this_turn.is_empty() {
            self.players[p].graveyard_sac_cast_sources_this_turn.clear();
        }
        if self.players[p].library_top_grant_used.is_some() {
            self.players[p].library_top_grant_used = None;
        }
        // "Protection from everything until your next turn" expires as that
        // player's turn begins (The One Ring).
        self.players[p].protected_from_everything = false;
        if self.players[p].creature_damage_bearer.is_some() {
            self.players[p].creature_damage_bearer = None;
        }
        if self.players[p].all_damage_prevented_until_next_turn {
            self.players[p].all_damage_prevented_until_next_turn = false;
        }
        if self.players[p].attackable_only_by_until_next_turn.is_some() && !self.cold.planar.no_attacks_on.contains(&p) {
            self.players[p].attackable_only_by_until_next_turn = None;
        }
        // Memory Vessel's hand lock binds every seat until *its* controller's
        // next turn, so this turn's player releases the seats it locked.
        for q in 0..self.players.len() {
            if self.players[q].hand_locked_until_turn_of == Some(p) {
                self.players[q].hand_locked_until_turn_of = None;
            }
        }
        if !self.players[p].hand_cards_locked.is_empty() {
            self.players[p].hand_cards_locked.clear();
        }
        if self.players[p].protected_from_seats_until_next_turn != 0 {
            self.players[p].protected_from_seats_until_next_turn = 0;
        }
        self.players[p].life_locked_until_next_turn = false;
        if self.players[p].no_max_hand_until_next_turn {
            self.players[p].no_max_hand_until_next_turn = false;
        }
        self.end_grants_until_turn_of(p);
        {
            // One `Player::deref_mut` for the run: `Player` is a CoW handle,
            // so each write below was its own `Arc::make_mut`.
            let me = &mut *self.players[p];
            me.extra_land_plays = 0;
            // "Until your next turn" grants end as it begins (CR 611.2b).
            me.extra_etb_p1p1_until_your_turn = 0;
            me.creature_flash_until_your_turn = false;
            // CR 702.179 — "speed increases once on each of your turns": clear the
            // active player's per-turn speed-bump flag as their turn begins.
            me.speed_increased_this_turn = false;
            // Raid (CR 702.108): the active player hasn't attacked yet this turn.
            me.attacked_this_turn = false;
            me.attacked_with_commander_this_turn = false;
            me.attacked_with_spacecraft_this_turn = false;
            if !me.attacked_players_this_turn.is_empty() {
                me.attacked_players_this_turn.clear();
            }
            if !me.attacked_walkers_of_this_turn.is_empty() {
                me.attacked_walkers_of_this_turn.clear();
            }
            // "Until your next turn" player grants expire at their owner's untap
            // (Blossoming Calm's hexproof).
            me.hexproof_until_next_turn = false;
            if me.silenced_until_their_turn {
                me.silenced_until_their_turn = false;
            }
            me.creatures_attacked_this_turn = 0;
            if !me.attacked_types_this_turn.is_empty() {
                me.attacked_types_this_turn.clear();
            }
            me.attacked_changelings_this_turn = 0;
            me.spells_cast_this_turn = 0;
            me.spells_cast_from_hand_this_turn = 0;
        }
        // Cone of Cold's "until your next turn" ends as its caster's turn begins.
        if self.players[p].opponents_creatures_enter_tapped {
            self.players[p].opponents_creatures_enter_tapped = false;
        }
        if self.players[p].last_drawn_card.is_some() {
            self.players[p].last_drawn_card = None;
        }
        // Clear Teferi, Time Raveler's "you may cast sorceries as though they
        // had flash" flag — it expires on the start of your next turn.
        if self.players[p].sorceries_as_flash {
            self.players[p].sorceries_as_flash = false;
        }
        // Forbidding Spirit's "until your next turn" attack tax expires when
        // the taxed player's own turn begins.
        self.players[p].attack_tax_until_your_turn = 0;
        self.players[p].attack_you_tax_until_your_turn = 0;
        self.players[p].attack_life_tax_until_your_turn = 0;
    }

    /// CR 514 cleanup step turn-based actions (514.1 discard-down, 514.2
    /// wear-off, 514.3 priority check). See `CleanupOutcome` for how callers
    /// continue.
    pub fn do_cleanup(&mut self, events: &mut Vec<GameEvent>) -> CleanupOutcome {
        // CR 603.7c — this turn's "until end of turn, whenever …" triggers end.
        for p in 0..self.players.len() {
            if self.players[p].emblems.iter().any(|e| e.this_turn) {
                self.players[p].emblems.retain(|e| !e.this_turn);
            }
        }
        // CR 514.1 — the active player discards down to maximum hand size
        // (turn-based, no stack). A `wants_ui` seat gets an interactive
        // `Decision::Discard`; other seats dump deterministically from the
        // front. Both go through `discard_card`, so `CardDiscarded` fires
        // (CR 514.3) and Madness (CR 702.35) is honored.
        // On a shared turn each member does (CR 805.4): a resumed prompt
        // re-enters here, and a member already at the maximum is skipped.
        for active in self.active_team_members() {
            if self.cleanup_discard_down(active) {
                return CleanupOutcome::Suspended;
            }
        }
        self.finish_cleanup(events)
    }

    /// CR 514.1 for one active player; true when a prompting seat was asked.
    fn cleanup_discard_down(&mut self, active: usize) -> bool {
        // Before the discard: what the table saw the active player hold
        // through their turn (bots' bookkeeping, `CardInstance::hand_evidence`).
        self.note_hand_evidence(active);
        // CR 402.2 — "Each player's maximum hand size is normally seven
        // cards. A player may have any number of cards in their hand, but as
        // part of their cleanup step, the player must discard excess cards
        // down to the maximum hand size." `Player.max_hand_size` is `None`
        // for "no maximum hand size" effects (skip entirely) and `Some(n)`
        // otherwise (discard down to `n`).
        if let Some(max) = self.effective_max_hand_size(active)
            && self.players[active].hand.len() > max
        {
            if self.seat_prompts(active) {
                let excess = (self.players[active].hand.len() - max) as u32;
                self.set_cleanup_discard_decision(active, excess);
                return true;
            }
            let mut cleanup_events = Vec::new();
            let mut discarded = 0u32;
            while self.players[active].hand.len() > max {
                let Some(cid) = self.players[active].hand.first().map(|c| c.id) else {
                    break;
                };
                self.discard_card_not_effect(active, cid, &mut cleanup_events);
                discarded += 1;
            }
            // CR 701.9 / 514.3 — the cleanup discard is still "discard one or
            // more cards"; emit the batch so those triggers fire (Containment
            // Construct-style payoffs, "whenever you discard …").
            if discarded > 0 {
                cleanup_events.push(GameEvent::DiscardedBatch { player: active, count: discarded });
            }
            if !cleanup_events.is_empty() {
                // Dispatched here only — the caller re-dispatches whatever it
                // returns, so appending these would double-fire the triggers.
                self.dispatch_triggers_for_events(&cleanup_events);
            }
        }
        false
    }

    /// Stamp [`CardInstance::hand_evidence`] on `p`'s hand at their cleanup:
    /// every seat saw `p` end the turn holding these cards with `untapped`
    /// lands open, and — when `p` played no land though it could have — saw
    /// that none of them was a land it wanted to play. Public facts about
    /// hidden cards; read only by the bots' posterior redeal. Writes only
    /// when a card's byte changes, so a quiet turn unshares nothing.
    ///
    /// [`CardInstance::hand_evidence`]: crate::card::CardInstance::hand_evidence
    fn note_hand_evidence(&mut self, p: usize) {
        use crate::card::{HELD_MANA_MASK, HELD_NO_LAND};
        let Some(pl) = self.players.get(p) else { return };
        if pl.hand.is_empty() {
            return;
        }
        let no_land = if pl.lands_played_this_turn == 0 && pl.can_play_land() { HELD_NO_LAND } else { 0 };
        let untapped = self
            .battlefield
            .iter()
            .filter(|c| c.controller == p && !c.tapped && c.definition.is_land())
            .count()
            .min(HELD_MANA_MASK as usize) as u8;
        let next = |old: u8| (old & HELD_NO_LAND) | no_land | (old & HELD_MANA_MASK).max(untapped);
        if self.players[p].hand.iter().any(|c| next(c.hand_evidence) != c.hand_evidence) {
            for c in self.players[p].hand.iter_mut() {
                c.hand_evidence = next(c.hand_evidence);
            }
        }
    }

    /// Pose the CR 514.1 cleanup discard-down as an interactive decision:
    /// the active player picks exactly `excess` cards from hand to discard.
    pub(crate) fn set_cleanup_discard_decision(&mut self, player: usize, excess: u32) {
        let hand: Vec<(CardId, String)> = self.players[player]
            .hand
            .iter()
            .map(|c| (c.id, c.definition.name.to_string()))
            .collect();
        self.pending_decision = Some(Box::new(crate::game::types::PendingDecision {
            decision: Decision::Discard { player, count: excess, hand },
            resume: crate::game::types::ResumeContext::CleanupDiscard { player },
        }));
    }

    /// CR 514.2 onward — the part of cleanup that runs after the discard-down
    /// step (which may have suspended for a UI player): wear-off, then the
    /// CR 514.3 priority check, then (if nothing is pending) the turn end.
    pub(crate) fn finish_cleanup(&mut self, events: &mut Vec<GameEvent>) -> CleanupOutcome {
        self.cleanup_wear_off();
        // CR 514.3a — a control change the wear-off made (an "until end of
        // turn" steal ending) triggers now, in this cleanup step (Ray of
        // Command's tap), not at whatever action comes next.
        self.dispatch_triggers_for_events(&[]);
        // CR 514.3a — check state-based actions and triggered abilities. If
        // anything is waiting, players receive priority in the cleanup step;
        // once they all pass with an empty stack, another cleanup happens.
        let mark = events.len();
        self.check_state_based_actions_into(events);
        // Heard here: the turn is over before the caller could dispatch them.
        let swept = events.split_off(mark);
        let acted = !swept.is_empty();
        if acted {
            self.dispatch_triggers_for_events(&swept);
            self.scratch.quiet_events.extend(swept);
        }
        if acted || !self.stack.is_empty() || self.pending_decision.is_some() {
            if self.pending_decision.is_none() {
                self.give_priority_to_active();
            }
            return CleanupOutcome::PriorityGranted;
        }
        // CR 514.3 — normally no player receives priority during cleanup;
        // the turn simply ends.
        self.end_turn();
        CleanupOutcome::TurnOver
    }

    /// CR 514.2 — the cleanup wear-off: clears "until end of turn" / "this
    /// turn" state and removes marked damage.
    fn cleanup_wear_off(&mut self) {
        // Bubbling Muck's floating "Swamps add an extra {B}" grant is a
        // "until end of turn" effect (CR 514.2).
        clear_cold!(self.extra_mana_on_land_tap_this_turn);
        clear_cold!(self.countered_activations_this_turn);
        clear_cold!(self.sources_marked_this_turn);
        // CR 514.2 — Second, the following actions happen simultaneously:
        // all damage marked on permanents is removed and all "until end of
        // turn" and "this turn" effects end.
        // Clear temporary pump effects (CardInstance-level bonuses still used
        // as base). Phased-out permanents are still on the battlefield for
        // this purpose (CR 702.26e), so they expire on the same schedule.
        for card in self.battlefield.iter_mut().chain(self.phased_out.iter_mut()) {
            card.clear_end_of_turn_effects();
        }
        // The eot grants are gone; the keyword counters are what is left.
        self.board_instance_keywords =
            self.battlefield.iter().any(|c| c.cold_any(|k| !k.keyword_counters.is_empty()));
        self.offboard_keyword_grants = self.offboard_keyword_grants_now();
        // Until-end-of-turn flashback grants (SOS "Flashback") live on
        // graveyard cards, which `clear_end_of_turn_effects` doesn't reach;
        // expire them here. Every write is a CoW `DerefMut` (`PlayerData`, the
        // zone, the `CardData`), so decide from a shared borrow and take the
        // `&mut` only when something is set — same guard as
        // `clear_end_of_turn_effects`.
        for pi in 0..self.players.len() {
            let player = &self.players[pi];
            let stale_grants = player.graveyard.iter().any(|c| {
                c.cold_any(|k| {
                    k.granted_flashback_eot.is_some() || k.granted_harmonize_eot.is_some() || k.granted_jumpstart_eot
                })
            });
            let stale_scalars = !player.turn_spell_discounts.is_empty()
                || player.face_down_discount_this_turn != 0
                || player.next_face_down_discount_this_turn != 0
                || player.face_down_spells_cast_this_turn != 0
                || player.extra_plus_one_counters_this_turn != 0
                || player.extra_counters_this_turn != 0
                || player.extra_etb_p1p1_counters_this_turn != 0;
            if !stale_grants && !stale_scalars {
                continue;
            }
            let player = &mut self.players[pi];
            if stale_grants {
                // Per card as well as per seat: one card carrying a grant
                // must not deep-copy the fifteen beside it that do not.
                for card in &mut player.graveyard {
                    if card.cold_any(|k| k.granted_flashback_eot.is_some()) {
                        card.granted_flashback_eot = None;
                    }
                    if card.cold_any(|k| k.granted_harmonize_eot.is_some()) {
                        card.granted_harmonize_eot = None;
                    }
                    if card.cold_any(|k| k.granted_jumpstart_eot) {
                        card.granted_jumpstart_eot = false;
                    }
                }
            }
            if stale_scalars {
                // "[Filter] spells cost {N} less this turn" grants end (CR 514.2).
                player.turn_spell_discounts.clear();
                player.face_down_discount_this_turn = 0;
                player.next_face_down_discount_this_turn = 0;
                player.face_down_spells_cast_this_turn = 0;
                // "Until end of turn" +1/+1 counter bonus (Prairie Dog) ends.
                player.extra_plus_one_counters_this_turn = 0;
                player.extra_counters_this_turn = 0;
                player.extra_etb_p1p1_counters_this_turn = 0;
            }
        }
        // Expire UntilEndOfTurn continuous effects from the layer system
        self.expire_end_of_turn_effects();
        // Snap control of EOT-stolen permanents (Act of Treason / Threaten)
        // back to their pre-steal controllers (CR 800.4).
        self.revert_temporary_control(&[
            crate::effect::Duration::EndOfTurn,
            crate::effect::Duration::UntilEndOfYourNextTurn,
        ]);
        // CR 707 — "becomes a copy ... until end of turn" swaps snap back.
        self.revert_temporary_copies(&[crate::effect::Duration::EndOfTurn]);
        self.revert_next_turn_copies(self.turn_number, true, 0);
        // CR 702.143b — foretold-this-turn cards become castable next turn.
        // Autumn Willow's "until end of turn" shroud waiver (CR 514.2).
        clear_cold!(self.shroud_waivers);
        clear_cold!(self.untargetable_by_opponents_of);
        clear_cold!(self.abilities_locked_this_turn);
        clear_cold!(self.exerted_this_turn);
        clear_cold!(self.exile_instead_for_controllers_this_turn);
        clear_cold!(self.foretold_this_turn);
        clear_cold!(self.foretold_casts_this_turn);
        clear_cold!(self.plotted_this_turn);
        clear_cold!(self.entered_from_graveyard_this_turn);
        clear_cold!(self.graveyard_play_riders);
        clear_cold!(self.graveyard_cast_enters_tapped);
        clear_cold!(self.entered_from_exile_this_turn);
        clear_cold!(self.entered_from_hand_this_turn);
        clear_cold!(self.token_deaths_replaced);
        // CR 603.3d — "triggers only once each turn" abilities reset.
        if !self.triggered_once_per_turn_used.is_empty() {
            // "Only once" is spent for good.
            let ever = |g: &Self, (id, i): (CardId, usize)| {
                g.battlefield_find(id)
                    .and_then(|c| c.definition.triggered_abilities.get(i))
                    .is_some_and(|t| t.event.once_ever)
            };
            let kept: Vec<_> = self.triggered_once_per_turn_used.iter().copied().filter(|&k| ever(self, k)).collect();
            clear_cold!(self.triggered_once_per_turn_used);
            for k in kept {
                self.triggered_once_per_turn_used.insert(k);
            }
        }
        clear_cold!(self.per_subject_trigger_uses);
        // Single Combat — the creature/planeswalker cast lock ends at the end
        // of the registerer's first turn strictly after it was registered
        // ("until the end of your next turn").
        let (team, turn) = (self.turn_team(), self.turn_number);
        retain_cold!(self.creature_pw_cast_locks, |(reg, t)| !(team.has(*reg) && turn > *t));
        self.expire_attack_bans();
        // CR 500.8 — discard any unconsumed additional combat phases so they
        // don't bleed into the next turn (e.g. the turn ended before combat).
        self.additional_combat_phases = 0;
        self.combat_chooser = None;
        self.additional_post_main_combats = 0;
        self.additional_bare_combats = 0;
        self.after_bare_combat = None;
        self.combat_phases_this_turn = 0;
        self.permanents_enter_tapped_this_turn = false;
        for pl in self.players.iter_mut() {
            if pl.lands_enter_tapped_this_turn {
                pl.lands_enter_tapped_this_turn = false;
            }
            if pl.cast_hand_free_this_turn {
                pl.cast_hand_free_this_turn = false;
            }
        }
        self.additional_end_steps = 0;
        self.end_steps_this_turn = 0;
        self.additional_upkeep_steps = 0;
        self.upkeep_steps_this_turn = 0;
        // Cold state: only written when set, so an ordinary turn doesn't
        // unshare it.
        if self.additional_beginning_phases != 0
            || self.in_additional_beginning_phase
            || self.additional_beginning_phases_after_combat != 0
            || self.additional_beginning_returns_to_main
            || !self.steps_after_phase.is_empty()
            || self.after_those_steps.is_some()
        {
            self.steps_after_phase.clear();
            self.after_those_steps = None;
            self.additional_beginning_phases = 0;
            self.in_additional_beginning_phase = false;
            self.additional_beginning_phases_after_combat = 0;
            self.additional_beginning_returns_to_main = false;
        }
        if !self.deaths.graveyard_from_battlefield_this_turn.is_empty() {
            self.deaths.graveyard_from_battlefield_this_turn.clear();
        }
        // CR 514.2 — all damage marked on permanents is removed, phased-out
        // ones included (they're treated as nonexistent, not as gone). Decided
        // from a shared borrow: `iter_mut` unshares both zone vectors and the
        // write deep-copies a `CardData` that already held 0, and most turns
        // end with nothing marked anywhere.
        if self.battlefield.iter().chain(self.phased_out.iter()).any(|c| c.damage != 0) {
            let stripped = self.stripped_permanents();
            let all_creatures = self.battlefield.iter().any(|c| {
                self.live_statics(c)
                    .iter()
                    .any(|sa| matches!(sa.effect, crate::effect::StaticEffect::CreaturesKeepDamageThroughCleanup))
            });
            let creatures: Vec<CardId> = if all_creatures {
                self.battlefield.iter().filter(|c| c.damage != 0 && self.computed_is_creature(c)).map(|c| c.id).collect()
            } else {
                Vec::new()
            };
            let keeps = |c: &CardInstance| {
                creatures.contains(&c.id) ||
                !stripped.contains(&c.id)
                    && c.definition.static_abilities
                    .iter()
                    .any(|sa| matches!(sa.effect, crate::effect::StaticEffect::KeepsDamageThroughCleanup))
            };
            for card in self.battlefield.iter_mut().chain(self.phased_out.iter_mut()) {
                if card.damage != 0 && !keeps(card) {
                    card.damage = 0;
                }
            }
        }
        // Clear the per-turn "permanents gained a counter this turn"
        // tracker (used by Fractal Tender's end-step trigger). Resetting
        // at cleanup is the canonical "until end of turn" scope.
        clear_turn!(self.p1p1_put_this_turn);
        clear_turn!(self.planeswalked_to);
        if self.turn.nothing_enters_from_exile {
            self.turn.nothing_enters_from_exile = false;
        }
        clear_turn!(self.hand_arrivals);
        clear_turn!(self.exiled_from_graveyard_this_turn);
        self.turn.p1p1_on_permanent_seats = 0;
        self.turn.land_died_seats = 0;
        clear_turn!(self.counter_put_this_turn);
        clear_turn!(self.counter_batches);
        clear_turn!(self.assisted_spells);
        clear_turn!(self.excess_damaged_seats);
        clear_turn!(self.one_cast_groups_spent_this_turn);
        clear_turn!(self.granted_cast_mv_caps);
        clear_turn!(self.played_this_way_triggers);
        clear_turn!(self.creature_damage_sources);
        // CR 603-style "Nth time this turn" escalation counters reset.
        clear_cold!(self.ability_resolutions_this_turn);
        // Until-end-of-turn granted triggers end (Rabid Attack, Root
        // Manipulation); a longer grant (Vraska's +1) waits for its sweep.
        self.expire_granted_triggers(|g| {
            matches!(
                g.expiry,
                crate::game::layers::EffectDuration::UntilEndOfTurn
                    | crate::game::layers::EffectDuration::UntilEndOfCombat
            )
        });
        // Close the "if it would die this turn, exile it instead" window
        // (Wilt in the Heat).
        clear_turn!(self.dies_to_exile_eot);
        clear_turn!(self.dying_creatures_exiled);
        clear_turn!(self.gone_tokens);
        clear_turn!(self.more_loyalty_uses);
        if self.replacement_effects.iter().any(|r| r.until_eot) {
            self.replacement_effects.retain(|r| !r.until_eot);
        }
        clear_turn!(self.dies_exiled_with);
        clear_turn!(self.turned_face_up_this_turn);
        clear_turn!(self.fought_this_turn);
        clear_turn!(self.exhaust_activators_this_turn);
        clear_turn!(self.combat_damage_becomes_draws);
        clear_turn!(self.mirrormind_used);
        clear_cold!(self.damage_exiles_victim_eot);
        clear_cold!(self.healed_instead_of_destroyed_eot);
        clear_cold!(self.damage_denies_regen_eot);
        // Expire event-keyed "when [card] dies this turn" delayed triggers
        // that never fired (CR 603.4 — the "this turn" window closes). A
        // watcher carrying an explicit `expires_after_turn` runs on its own
        // clock instead ("until the end of your next turn").
        let turn = self.turn_number;
        // CR 400.7 — an untimed object watch whose object has left the
        // battlefield (without dying, or by a death it already answered)
        // watches nothing any more.
        let bf = &self.battlefield;
        self.delayed_triggers.retain(|dt| match dt.kind {
            crate::game::types::DelayedKind::WhenObjectDies(cid, ts, _) => {
                bf.find_by_id(cid).is_some_and(|c| c.battlefield_timestamp == ts)
            }
            _ => true,
        });
        self.delayed_triggers.retain(|dt| match dt.expires_after_turn {
            Some(last) => turn < last,
            None => true,
        });
        // A captured token's last-known object outlives no delayed trigger
        // that names it.
        if !self.captured_token_lki.is_empty() {
            let named: Vec<CardId> = self
                .delayed_triggers
                .iter()
                .filter_map(|dt| match dt.target {
                    Some(crate::game::types::Target::Permanent(c)) => Some(c),
                    _ => None,
                })
                .collect();
            self.captured_token_lki.retain(|c| named.contains(&c.id));
        }
        self.delayed_triggers.retain(|dt| {
            dt.expires_after_turn.is_some()
                || !matches!(
                    dt.kind,
                    crate::game::types::DelayedKind::WhenCardLeavesBattlefieldThisTurn(_)
                        | crate::game::types::DelayedKind::CreatureYouControlEntersThisTurn
                        | crate::game::types::DelayedKind::MatchingCreatureEntersThisTurn(_)
                        | crate::game::types::DelayedKind::CreatureYouControlDiesThisTurn
                        | crate::game::types::DelayedKind::MatchingCreatureDiesThisTurn(_)
                        | crate::game::types::DelayedKind::CreatureYouControlDealsCombatDamageThisTurn(_)
                        | crate::game::types::DelayedKind::MatchingCreaturesDealCombatDamageBatchThisTurn(_)
                        | crate::game::types::DelayedKind::NamedCreatureDealsCombatDamageToPlayerThisTurn(_)
                        | crate::game::types::DelayedKind::YourNextSpellCastThisTurn
                        | crate::game::types::DelayedKind::YourNextAttackThisTurn
                        | crate::game::types::DelayedKind::YourNextExhaustActivationThisTurn
                        | crate::game::types::DelayedKind::YourNextInstantSorceryCastThisTurn
                        | crate::game::types::DelayedKind::YourNextSpellOfTypeThisTurn(_)
                        | crate::game::types::DelayedKind::YourNextSpellMatchingThisTurn(_)
                        | crate::game::types::DelayedKind::EachCombatThisTurn
                        | crate::game::types::DelayedKind::CombatNumberThisTurn(_)
                        | crate::game::types::DelayedKind::MatchingCreatureAttacksThisTurn(_)
                        | crate::game::types::DelayedKind::WhenCardAttacksOpponentThisTurn(_)
                        | crate::game::types::DelayedKind::WhenCardAttacksUnblockedThisTurn(_)
                        | crate::game::types::DelayedKind::MatchingCreatureBlocksThisTurn(_)
                        | crate::game::types::DelayedKind::SourceDealsDamageThisTurn(_)
                        | crate::game::types::DelayedKind::WhenCardDealtDamageThisTurn(_)
                        | crate::game::types::DelayedKind::WhenCardDealtDamageByAttackerThisTurn(_)
                        | crate::game::types::DelayedKind::SourceDealsCombatDamageToPlayerThisTurn(_)
                        | crate::game::types::DelayedKind::YouGainLifeThisTurn
                        | crate::game::types::DelayedKind::CombatDamageToYouPreventedThisTurn
                        | crate::game::types::DelayedKind::CardEntersOpponentGraveyardThisTurn
                        | crate::game::types::DelayedKind::OpponentCausesYouToDiscardThisTurn
                        | crate::game::types::DelayedKind::OpponentPermanentDamagesYouThisTurn(_)
                        | crate::game::types::DelayedKind::OfferedThisTurn
                )
        });
        // CR 514.2 / CR 615.1 — "this turn" combat damage prevention
        // (Owlin Shieldmage's ETB, Holy Day-style fogs) expires at
        // cleanup along with the other until-end-of-turn flags.
        self.prevent_combat_damage_this_turn = false;
        // Cold-group guard — see `clear_cold!`.
        if self.prevent_combat_damage_except.is_some() {
            self.prevent_combat_damage_except = None;
        }
        clear_cold!(self.combat_damage_prevented_creatures);
        clear_cold!(self.combat_damage_prevented_this_combat);
        clear_cold!(self.combat_damage_prevented_to_this_turn);
        clear_cold!(self.combat_damage_prevented_by_this_turn);
        clear_cold!(self.all_damage_prevented_by_this_turn);
        clear_cold!(self.all_damage_prevented_by_matching_this_turn);
        clear_cold!(self.combat_damage_prevented_to_matching_this_turn);
        clear_cold!(self.all_damage_prevented_to_matching_this_turn);
        self.life_gain_punish_this_turn = 0;
        clear_cold!(self.draws_redirected_this_turn);
        clear_cold!(self.next_draw_impulse_this_turn);
        self.damage_becomes_this_turn = None;
        if self.damage_to_players_bonus_this_turn != 0 {
            self.damage_to_players_bonus_this_turn = 0;
        }
        if self.pile_or_guess_effects_this_turn != 0 {
            self.pile_or_guess_effects_this_turn = 0;
        }
        clear_cold!(self.combat_damage_prevented_to_players_this_turn);
        clear_cold!(self.combat_damage_prevented_to_players_this_combat);
        clear_cold!(self.combat_damage_prevented_to_walkers_this_turn);
        clear_cold!(self.auras_at_death);
        clear_cold!(self.creature_etb_steal_this_turn);
        clear_cold!(self.search_tax_paid_this_turn);
        clear_cold!(self.damage_prevented_sources);
        retain_cold!(self.land_mana_replacements_this_turn, |r| r.indefinite);
        clear_cold!(self.targeting_damage_prevented_this_turn);
        clear_cold!(self.colored_mana_becomes_this_turn);
        if !self.blocks_declared_this_turn.is_empty() {
            self.keep_blocked_for_history();
            self.blocks_declared_this_turn.clear();
            if self.combat_blocks_from != 0 {
                self.combat_blocks_from = 0;
            }
        }
        clear_turn!(self.turn_granted_triggers);
        clear_cold!(self.cant_block_pairs);
        clear_turn!(self.cant_block_this_turn);
        clear_cold!(self.attack_despite_defender_this_turn);
        // CR 615 — prevention shields and the "can't be prevented" rider
        // are "this turn" effects; they expire at cleanup too.
        clear_turn!(self.prevention_shields);
        self.damage_cant_be_prevented_this_turn = false;
        self.attack_tax_this_turn = 0;
        self.block_tax_this_turn = 0;
        clear_cold!(self.damage_redirect_this_turn);
        clear_turn!(self.next_damage_redirect);
        clear_turn!(self.turn_damage_redirect);
        clear_turn!(self.next_combat_damage_to_controller);
        clear_turn!(self.standing_damage);
        clear_turn!(self.next_combat_damage_redirect);
        clear_turn!(self.spell_damage_to_controller);
        clear_turn!(self.sorcery_damage_this_turn);
        clear_turn!(self.last_red_spell_damager);
        clear_turn!(self.pirates);
        if self.turn.blocks_in_piles {
            self.turn.blocks_in_piles = false;
        }
        clear_turn!(self.graveyard_unearth_eot);
        clear_turn!(self.graveyard_cast_eot);
        clear_turn!(self.adapt_waivers);
        if self.turn.block_chooser_this_turn.is_some() {
            self.turn.block_chooser_this_turn = None;
        }
        if self.turn.block_chooser_this_combat.is_some() {
            self.turn.block_chooser_this_combat = None;
        }
        clear_turn!(self.artifact_damage_to_players_this_turn);
        clear_turn!(self.red_noncombat_damage_this_turn);
        if self.turn.artifacts_to_graveyard_this_turn > 0 {
            self.turn.artifacts_to_graveyard_this_turn = 0;
        }
        clear_turn!(self.cant_become_monarch_this_turn);
        clear_turn!(self.attack_locks);
        clear_turn!(self.block_locks);
        clear_cold!(self.combat_damage_redirect_this_turn);
        clear_cold!(self.unblocked_damage_redirect_this_turn);
        clear_turn!(self.battle_attackers_this_turn);
        clear_cold!(self.doubled_damage_sources_this_turn);
        clear_cold!(self.assigns_no_combat_damage_this_turn);
        self.creature_combat_damage_doublers = 0;
        clear_turn!(self.damage_sources_this_turn);
        clear_turn!(self.damage_by_source_this_turn);
        clear_turn!(self.combat_damaged_a_creature_this_turn);
        if !self.turn.recolored_spells.is_empty() || !self.turn.reworded_spells.is_empty() {
            self.end_spell_changes();
        }
        clear_turn!(self.sacrificed_this_turn);
        clear_turn!(self.noncombat_damage_bonus_this_turn);
        // Desperate Gambit's unspent doubler expires with the turn.
        clear_turn!(self.double_next_damage_from);
        clear_turn!(self.next_combat_damage);
        self.damaged_creatures_die_this_turn = false;
        self.creature_deaths_drain_toughness_this_turn = false;
        self.no_search_this_turn = false;
        clear_cold!(self.skipped_steps_this_turn);
        clear_cold!(self.cant_attack_player_this_turn);
        clear_cold!(self.granted_escape_eot);
        if self.creatures_from_exile_shuffle_this_turn {
            self.creatures_from_exile_shuffle_this_turn = false;
        }
        clear_cold!(self.emerged_this_turn);
        clear_cold!(self.cant_attack_pw_type_this_turn);
        clear_cold!(self.cant_attack_walkers_this_turn);
        clear_cold!(self.ench_creature_etb_bonus);
        self.graveyard_play_pooled_for = None;
        self.block_poison_this_turn = 0;
        // CR 500.4 — "kept this turn" mana (Savage Ventmaw) expires now, so the
        // final empty of the turn actually removes it.
        for p in self.players.iter_mut() {
            if !p.kept_mana_this_turn.is_empty() {
                p.kept_mana_this_turn.empty();
            }
        }
        // Empty mana pools (Kruphix converts to colorless instead).
        self.empty_mana_pools();
    }

    /// CR 614.10 — "if you would begin your turn while this is tapped, you may
    /// skip that turn instead. If you do, untap this" (Time Vault), asked as
    /// `seat`'s turn would begin. A bot never trades the turn it has for the
    /// one the Vault owes it.
    fn offer_turn_skip_to_untap(&mut self, seat: usize) -> bool {
        use crate::decision::{Decision, DecisionAnswer};
        let vaults: Vec<_> = self
            .battlefield
            .iter()
            .filter(|c| c.tapped && self.same_team(c.controller, seat))
            .filter(|c| {
                self.live_statics(c).iter().any(|sa| matches!(sa.effect, crate::effect::StaticEffect::MaySkipTurnToUntap))
            })
            .map(|c| (c.id, c.definition.name, c.controller))
            .collect();
        for (id, name, controller) in vaults {
            let decision = Decision::OptionalTrigger {
                source: id,
                description: format!("Skip your turn to untap {name}?"),
                kind: OptionalKind::Neutral,
            };
            let answer = match self.rehearsed_answer(controller, &decision) {
                Some(answer) => answer,
                None => self.decider.decide(&decision),
            };
            if matches!(answer, DecisionAnswer::Bool(true)) {
                let mut untapped = Vec::new();
                self.untap_permanent(id, &mut untapped);
                self.scratch.pending_cost_events.extend(untapped);
                return true;
            }
        }
        false
    }

    /// Give `p` `n` extra turns after this one (CR 500.7).
    pub(crate) fn bank_extra_turns(&mut self, p: usize, n: u32) {
        let Some(pl) = self.players.get_mut(p) else { return };
        pl.extra_turns = pl.extra_turns.saturating_add(n);
        self.extra_turn_order.extend(std::iter::repeat_n(p, n as usize));
    }

    /// The seat whose banked extra turn comes next, off the list. A count
    /// nobody listed (an older save) is the active team's.
    fn newest_extra_turn(&mut self) -> Option<usize> {
        while !self.extra_turn_order.is_empty() {
            let p = self.extra_turn_order.pop()?;
            if self.players.get(p).is_some_and(|pl| pl.is_alive() && pl.extra_turns > 0) {
                return Some(p);
            }
        }
        // CR 805.8 — a teammate's extra turn is the team's.
        self.active_member_where(|pl| pl.is_alive() && pl.extra_turns > 0)
    }

    /// CR 614.10a — "skip your next turn" is spent on an extra one too.
    fn skips_the_turn(&mut self, p: usize) -> bool {
        let owes = |g: &Self, q: usize| g.players[q].skip_turns > 0;
        let team = |g: &Self, q| q == p || g.shared_team_turns && g.same_team(q, p);
        let Some(q) = self.living_seats().find(|&q| team(self, q) && owes(self, q)) else {
            return false;
        };
        self.players[q].skip_turns -= 1;
        true
    }

    /// The end of the turn: consume extra turns / skip-turn debt, advance the
    /// active player and turn number, and sweep expired play permissions.
    fn end_turn(&mut self) {
        // Rotate the per-turn creature-entry log (Ephara reads "last turn"
        // at each upkeep, so the rotation is per game turn, not per player).
        for pl in &mut self.players {
            let pl = &mut **pl;
            pl.creatures_entered_last_turn = std::mem::take(&mut pl.creatures_entered_this_turn);
            pl.artifacts_entered_this_turn = 0;
            pl.foods_entered_this_turn = 0;
            pl.planeswalkers_entered_this_turn = 0;
            pl.nonland_permanents_entered_this_turn = 0;
            pl.mounts_vehicles_entered_this_turn = 0;
            pl.equipment_spacecraft_entered_this_turn = 0;
        }
        // CR 500.7 — extra turns. If the active player banked an extra
        // turn (Time Walk, Ral Zarek's -7 emblem), keep the turn instead
        // of passing: consume one charge and just bump the turn number.
        let active = self.active_player_idx;
        // Remember the just-ended turn's active player for the CR 502.2
        // day/night turn-based check at the next untap.
        self.previous_turn_active = Some(active);
        // The turn that is ending, captured before the bumps below — the
        // `may_play_until` sweep needs "whose turn just ended", not "whose
        // turn is starting".
        let ended_turn = self.turn_number;
        let ended_team = self.turn_team();
        for q in self.active_team_members() {
            self.expire_attack_lure(q, ended_turn);
            self.players[q].last_turn_ended = ended_turn;
            self.expire_adventure_grants(q, ended_turn);
        }
        // CR 614 — "If an opponent would begin an extra turn, that player
        // skips that turn instead" (Trouble in Pairs). A replacement on
        // *beginning* the turn, so the charge is still spent: without that,
        // one Time Warp under it would re-offer the same extra turn every
        // pass and the game would never move on.
        // CR 500.7 — the newest extra turn is the one taken, whoever it
        // belongs to; its Kang lock bit is spent with it either way.
        let mut taken = None;
        while let Some(p) = self.newest_extra_turn() {
            let denied = self.extra_turn_denied_for(p) || self.skips_the_turn(p) || self.offer_turn_skip_to_untap(p);
            let pl = &mut self.players[p];
            let bit = 1u32.checked_shl(pl.extra_turns - 1).unwrap_or(0);
            let locked = pl.power_up_locked_extra & bit != 0;
            if locked {
                pl.power_up_locked_extra &= !bit;
            }
            let no_schemes = pl.schemes_locked_extra & bit != 0;
            if no_schemes {
                pl.schemes_locked_extra &= !bit;
            }
            pl.extra_turns -= 1;
            if !denied {
                taken = Some((p, locked, no_schemes));
                break;
            }
        }
        if let Some((seat, locked, no_schemes)) = taken {
            // The turn order picks up where it was interrupted.
            if !self.same_team(seat, active) && self.turn_rotation_from.is_none() {
                self.turn_rotation_from = Some(active);
            }
            // CR 805.8 — the team's own extra turn keeps the member it had.
            let active = if self.shared_team_turns && self.same_team(seat, active) { active } else { seat };
            self.active_player_idx = active;
            self.players[active].extra_turns_begun += 1;
            self.current_turn_is_extra = true;
            self.turn_number += 1;
            if locked {
                self.players[active].power_up_locked_turn = Some(self.turn_number);
            }
            if no_schemes {
                self.players[active].schemes_locked_turn = Some(self.turn_number);
            }
        } else {
            self.current_turn_is_extra = false;
            // Advance to the next non-eliminated player's turn (TurnStarted
            // fires on Untap entry), decrementing and skipping any player
            // with skip-turn debt (Ral Zarek's -7). Capped at `players.len()`
            // iterations in case everyone skips.
            let n_players = self.players.len();
            if self.turn_rotation_from.is_some()
                && let Some(seat) = self.turn_rotation_from.take()
            {
                self.active_player_idx = seat;
            }
            for _ in 0..n_players.max(1) {
                let from = self.active_player_idx;
                self.active_player_idx = self.next_turn_seat(from);
                // CR 800.4i — a departed seat's "last turn" actions are
                // findable only until its next turn would have begun, which
                // is now for every seat the rotation just walked past.
                let n = n_players;
                let mut s = from;
                loop {
                    s = if self.turn_order_reversed { (s + n - 1) % n } else { (s + 1) % n };
                    if s == self.active_player_idx || s == from {
                        break;
                    }
                    // A teammate whose shared turn just ended (CR 805.4).
                    if self.players[s].is_alive() {
                        continue;
                    }
                    if !self.players[s].attacked_players_this_turn.is_empty() {
                        self.players[s].attacked_players_this_turn.clear();
                    }
                    if !self.players[s].attacked_walkers_of_this_turn.is_empty() {
                        self.players[s].attacked_walkers_of_this_turn.clear();
                    }
                }
                self.turn_number += 1;
                let Some(q) = self.active_member_where(|pl| pl.skip_turns > 0) else {
                    if self.offer_turn_skip_to_untap(self.active_player_idx) {
                        continue;
                    }
                    break;
                };
                self.players[q].skip_turns -= 1;
                // Loop again — the current player's turn was just consumed
                // by the skip and we advance to the next.
            }
        }
        // An extra turn one member was given is the team's (CR 805.8).
        self.active_player_idx = self.primary_player(self.active_player_idx);
        self.sync_planar_controller();
        if self.cold.planar.walks_are_chaos_until_turn_of == Some(self.active_player_idx) {
            self.cold.planar.walks_are_chaos_until_turn_of = None;
        }
        // `Value::TurnsBegunBy`: whoever now holds the turn has begun one
        // more (the game's first turn never passes through here, so the
        // Value credits it to `starting_player`).
        // False Peace — this is "their next turn": every combat of it is skipped.
        let turn_now = self.turn_number;
        for q in self.active_team_members() {
            let pl = &mut self.players[q];
            pl.turns_begun = pl.turns_begun.saturating_add(1);
            pl.noncreature_spells_at_turns = [pl.noncreature_spells_at_turns[1], pl.noncreature_spells_cast_this_game];
            if pl.skip_all_combats_next_turns > 0 {
                pl.skip_all_combats_next_turns -= 1;
                pl.skips_all_combats_turn = turn_now;
            }
        }
        // Sweep expired `may_play_until` permissions across every zone. Runs
        // after the turn-number bump, so `EndOfThisTurn` reads `elapsed >= 1`.
        //
        // `EndOfControllersNextTurn` expires at the cleanup of the holder's
        // first turn strictly after the grant, asked of the turn that just
        // ended. Counting `elapsed >= player_count` was wrong for a grant on
        // your own turn (Suspend Aggression on turn 5 expired before your
        // turn 7) and breaks under extra/skipped turns.
        let turn_number = self.turn_number;
        let next_team = self.turn_team();
        let sweep = |c: &mut crate::card::CardInstance| {
            if let Some(perm) = c.may_play_until {
                let elapsed = turn_number.saturating_sub(perm.granted_turn);
                let expired = match perm.duration {
                    crate::card::MayPlayDuration::EndOfThisTurn
                    | crate::card::MayPlayDuration::ThisTurnWhileSource { .. } => elapsed >= 1,
                    crate::card::MayPlayDuration::EndOfControllersNextTurn => {
                        ended_team.has(perm.player) && ended_turn > perm.granted_turn
                    }
                    crate::card::MayPlayDuration::UntilSeatsNextTurn { seat } => next_team.has(seat),
                    crate::card::MayPlayDuration::WhileExiled
                    | crate::card::MayPlayDuration::WhileExiledColorlessAsAny
                    | crate::card::MayPlayDuration::WhileExiledFromALaterTurn
                    | crate::card::MayPlayDuration::WhileExiledIfHolderControls { .. }
                    | crate::card::MayPlayDuration::WhileExiledIfHolderControlsPlaneswalker { .. }
                    | crate::card::MayPlayDuration::WhileExiledAfterAnotherSpell
                    | crate::card::MayPlayDuration::WhileExiledIfHolderControlsCounterCaster { .. }
                    | crate::card::MayPlayDuration::UntilSourceExilesAnother => false,
                    // Ends with its source; re-armed below.
                    crate::card::MayPlayDuration::WhileSourceOnBattlefield { .. }
                    | crate::card::MayPlayDuration::WhileSourceOnBattlefieldWithThreshold { .. }
                    | crate::card::MayPlayDuration::WhileHolderControlsSource { .. } => false,
                    // Parked and woken as a fetch player enters or leaves.
                    crate::card::MayPlayDuration::WhileHolderControlsFetchPlayer { .. } => false,
                    // Swept as the holder's end step begins, not here.
                    crate::card::MayPlayDuration::UntilYourNextEndStep
                    | crate::card::MayPlayDuration::UntilSeatsNextEndStep { .. } => false,
                    // Step-bounded miracle windows are also dead by turn end.
                    crate::card::MayPlayDuration::EndOfThisStep => true,
                    // Swept as the holder's next combat ends; a next turn with
                    // no combat ends it here.
                    crate::card::MayPlayDuration::UntilEndOfCombatOnYourNextTurn => {
                        ended_team.has(perm.player) && ended_turn > perm.granted_turn
                    }
                    crate::card::MayPlayDuration::TurnsHolderAttacksWithAToken { .. }
                    | crate::card::MayPlayDuration::TurnsHolderAttacksWithACommander { .. }
                    | crate::card::MayPlayDuration::TurnsHolderAttacksWithType { .. }
                    | crate::card::MayPlayDuration::TurnsHolderAttacksWithEither { .. }
                    | crate::card::MayPlayDuration::TurnsHolderAttacks { .. }
                    | crate::card::MayPlayDuration::TurnsSourceAttacks { .. }
                    | crate::card::MayPlayDuration::TurnsHolderAttacksWithThreeOrMore { .. }
                    | crate::card::MayPlayDuration::HolderTurnsAfterOpponentLostLife { .. }
                    | crate::card::MayPlayDuration::HolderTurnsAfterNontokenSacrifice { .. }
                    | crate::card::MayPlayDuration::TurnsLoreCounterPutOnSource { .. } => {
                        if perm.player != crate::card::MAY_PLAY_DORMANT {
                            c.may_play_until = Some(crate::card::MayPlayPermission { cast_only: false, locks_further_casts: false, one_cast_group: None,
                                player: crate::card::MAY_PLAY_DORMANT,
                                ..perm
                            });
                        }
                        false
                    }
                    // Galvanic Relay's: woken as the holder's next turn
                    // begins, over as that turn ends.
                    crate::card::MayPlayDuration::DuringHoldersNextTurn { holder } => {
                        if perm.player == holder {
                            ended_team.has(holder)
                        } else {
                            if next_team.has(holder) {
                                c.may_play_until = Some(crate::card::MayPlayPermission { player: holder, ..perm });
                            }
                            false
                        }
                    }
                    // Azula's: woken for the holder's turn, parked otherwise.
                    crate::card::MayPlayDuration::HolderTurnsWhileSource { holder, .. } => {
                        let seat = if next_team.has(holder) { holder } else { crate::card::MAY_PLAY_DORMANT };
                        if perm.player != seat {
                            c.may_play_until = Some(crate::card::MayPlayPermission { player: seat, ..perm });
                        }
                        false
                    }
                };
                if expired {
                    c.may_play_until = None;
                    // The miracle alt-cost shares the permission's lifetime.
                    c.granted_alt_cast_cost_eot = None;
                }
            }
        };
        // Each `iter_mut` unshares the zone, and reaching one through
        // `Player` unshares the whole `PlayerData` first — so every zone is
        // gated on actually holding a permission. Almost none ever do; the
        // libraries alone are ~35 cards a seat.
        let pending =
            |c: &crate::card::CardInstance| c.cold_any(|k| k.may_play_until.is_some());
        if self.battlefield.iter().any(pending) {
            for c in self.battlefield.iter_mut() { sweep(c); }
        }
        if self.exile.iter().any(pending) {
            for c in self.exile.iter_mut() { sweep(c); }
        }
        for p in self.players.iter_mut() {
            if p.hand.iter().any(pending) {
                for c in p.hand.iter_mut() { sweep(c); }
            }
            if p.graveyard.iter().any(pending) {
                for c in p.graveyard.iter_mut() { sweep(c); }
            }
            if p.library.iter().any(pending) {
                for c in p.library.iter_mut() { sweep(c); }
            }
        }
        self.rearm_source_bound_grants();
        self.watch_turn_progress();
        self.give_priority_to_active();
    }

    /// The digest the turn watch compares, exposed so tests can pin the field
    /// list: what is left out decides whether an unwinnable board ever gets
    /// its draw (two of the exclusions came from boards that hit the action
    /// cap). Not used by the engine itself.
    pub fn progress_fingerprint(&self) -> u64 {
        self.fingerprint_as(false, 0, true)
    }

    /// CR 104.4 — the turn watch samples at the end of every turn (after the
    /// turn bump and permission sweep), like [`resolve_top_of_stack`]'s watch
    /// one level up; it is gated by `NO_PROGRESS_SAMPLE_EVERY` /
    /// `NO_PROGRESS_WATCH_FROM_TURN` because bot probes end turns on clones
    /// too.
    fn watch_turn_progress(&mut self) {
        if self.game_over.is_some()
            || self.turn_number < Self::NO_PROGRESS_WATCH_FROM_TURN
            || !self.turn_number.is_multiple_of(Self::NO_PROGRESS_SAMPLE_EVERY)
        {
            return;
        }
        let fp = self.fingerprint_as(false, 0, true);
        let (watch, draw) = Self::no_progress_step(self.no_progress_watch, fp);
        self.no_progress_watch = watch;
        if draw {
            self.game_over = Some(None);
        }
    }

    /// [`watch_turn_progress`](Self::watch_turn_progress)'s state machine over
    /// one digest sample: the new `(anchor, repeats, since)` and whether the
    /// game is now a draw. Split out so tests can feed a digest stream
    /// directly — the shapes that decide whether the watch fires are
    /// properties of the stream (the board that defeated it, `all` 1159,
    /// needed 2,270 turns to produce a four-line stream).
    ///
    /// Hold the first sample as anchor; each return is a repeat, and
    /// [`NO_PROGRESS_DRAW_REPEATS`](Self::NO_PROGRESS_DRAW_REPEATS) of them is
    /// CR 104.4's draw. A miss doesn't cost the count (a loop may be longer
    /// than one sampling period), but more than
    /// [`NO_PROGRESS_MAX_PERIOD`](Self::NO_PROGRESS_MAX_PERIOD) misses in a row
    /// re-anchors on the current state with the count reset.
    pub fn no_progress_step(watch: (u64, u32, u32), fp: u64) -> ((u64, u32, u32), bool) {
        let (anchor, repeats, since) = watch;
        if fp == anchor {
            let repeats = repeats + 1;
            ((anchor, repeats, 0), repeats >= Self::NO_PROGRESS_DRAW_REPEATS)
        } else if anchor == 0 || since >= Self::NO_PROGRESS_MAX_PERIOD {
            ((fp, 0, 0), false)
        } else {
            ((anchor, repeats, since + 1), false)
        }
    }

    // ── State-based actions ───────────────────────────────────────────────────

    /// CR 701.15 — apply a regeneration shield: remove one shield, tap the
    /// permanent, remove it from combat (as both attacker and blocker), and
    /// heal all marked damage. The permanent stays on the battlefield.
    pub(crate) fn apply_regeneration(&mut self, id: CardId, events: &mut Vec<GameEvent>) {
        let mut grant = None;
        let mut drawer = None;
        if let Some(c) = self.battlefield_find_mut(id) {
            c.regeneration_shields = c.regeneration_shields.saturating_sub(1);
            // Soldevi Sentry — a shield with no rider goes first; its controller picks (CR 616.1).
            if c.cold_any(|k| k.regeneration_draws.len() > c.regeneration_shields as usize) {
                drawer = c.regeneration_draws.pop().map(|q| (usize::from(q), c.controller));
            }
            if !std::mem::replace(&mut c.tapped, true) {
                events.push(GameEvent::PermanentTapped { card_id: id, actor: None, as_attacker: false });
            }
            c.damage = 0;
            c.dealt_deathtouch_damage = false;
            grant = c.regeneration_control_grant.take();
        }
        // Debt of Loyalty — "you gain control of that creature if it
        // regenerates this way": the grant rides the spent shield.
        if let Some(seat) = grant {
            self.layer_control(id, seat, None);
        }
        // Remove from combat: drop it as a declared attacker and as a blocker.
        self.remove_permanent_from_combat(id);
        events.push(GameEvent::Regenerated { card_id: id });
        // "When it regenerates this way, that player may draw a card."
        if let Some((q, controller)) = drawer {
            let effect = Effect::MayDoBy {
                who: crate::effect::PlayerRef::Seat(q),
                description: "Draw a card?".into(),
                body: Box::new(Effect::Draw {
                    who: crate::effect::Selector::You,
                    amount: crate::effect::Value::ONE,
                }),
            };
            self.push_pending_trigger(
                crate::game::types::PendingTriggerPush {
                    source: id,
                    controller,
                    effect,
                    subject: None,
                    event_amount: 0,
                    mode: None,
                    intervening_if: None,
                    actor: None,
                    from_mana_ability: false,
                    x_value: 0,
                    converged_value: 0,
                    mana_spent: 0,
                },
                None,
            );
        }
    }

    /// CR 506.4 — remove a permanent from combat: it stops being a declared
    /// attacker and stops blocking anything. An attacker it was blocking
    /// remains blocked (CR 509.1b); the permanent stays on the battlefield.
    pub(crate) fn remove_permanent_from_combat(&mut self, id: CardId) {
        if let Some(a) = self.attack_for(id).copied() {
            self.removed_attacks.push(a);
            self.attacking.retain(|atk| atk.attacker != id);
        }
        self.block_map.remove(&id);
        self.release_blockers_of(id);
    }

    /// CR 506.4 — an attacker or blocker that stopped being a creature (a God
    /// below its devotion, an animation that ended) is removed from combat.
    pub(crate) fn remove_noncreature_combatants(&mut self) {
        let gone: SmallVec<[CardId; 4]> = self
            .attacking
            .iter()
            .map(|a| a.attacker)
            .chain(self.block_map.keys().copied())
            .filter(|&id| self.battlefield_find(id).is_some_and(|c| !self.computed_is_creature(c)))
            .collect();
        for id in gone {
            self.remove_permanent_from_combat(id);
            if !self.attack_bands.is_empty() {
                for band in self.attack_bands.iter_mut() {
                    band.retain(|m| *m != id);
                }
                self.attack_bands.retain(|b| b.len() > 1);
            }
        }
    }

    /// "When enchanted player loses the game" (Curse of Vengeance): each
    /// Aura on `p` that another player owns triggers now, while it is still
    /// attached, with its counter total as the event amount; and "whenever a
    /// player loses the game" (Blood Tyrant) on any other player's permanent.
    /// A controller leaving at the same time gets nothing (CR 800.4d, in the
    /// push).
    fn queue_enchanted_player_left_triggers(&mut self, p: usize) {
        use crate::effect::EventKind;
        let queued: Vec<(CardId, usize, crate::effect::Effect, u32)> = self
            .battlefield
            .iter()
            .filter(|c| c.owner != p)
            .flat_map(|c| {
                let amount = c.counter_sum();
                let on_p = c.attached_to_player == Some(p);
                self.live_triggers(c)
                    .iter()
                    .filter(move |t| match t.event.kind {
                        EventKind::EnchantedPlayerLeftGame => on_p,
                        EventKind::PlayerLeftGame => true,
                        _ => false,
                    })
                    .map(move |t| (c.id, c.controller, t.effect.clone(), amount))
            })
            .collect();
        for (source, controller, effect, event_amount) in self.repeat_fires(queued, |q| (q.1, q.0)) {
            self.push_pending_trigger(
                crate::game::types::PendingTriggerPush {
                    source,
                    controller,
                    effect,
                    subject: None,
                    event_amount,
                    mode: None,
                    intervening_if: None,
                    actor: Some(p),
                    from_mana_ability: false,
                    x_value: 0,
                    converged_value: 0,
                    mana_spent: 0,
                },
                None,
            );
        }
    }

    /// Sanctum Lurker — `seat`'s planeswalkers are exempt from CR 704.5i.
    pub(crate) fn planeswalkers_survive_zero_loyalty(&self, seat: usize) -> bool {
        self.battlefield.iter().any(|s| {
            s.controller == seat
                && self.live_statics(s)
                    .iter()
                    .any(|sa| matches!(sa.effect, crate::effect::StaticEffect::YourPlaneswalkersSurviveZeroLoyalty))
        })
    }

    /// Stamp `seats`' [`Departure`](crate::player::Departure): this turn, and
    /// how many seats had left before this batch — shared by the batch, since
    /// its seats left at once. A seat already stamped keeps its stamp.
    pub(crate) fn stamp_departures(&mut self, seats: &[usize]) {
        let before = self.players.iter().filter(|q| q.left_game).count() as u32;
        let turn = self.turn_number;
        for &p in seats {
            if self.players[p].departure.is_none() {
                self.players[p].departure = Some(crate::player::Departure { turn, before });
            }
        }
    }

    /// Where `seat` finished, 1-based, once it is settled: the winner is 1st,
    /// and a seat that left is behind every seat still in and every seat that
    /// left after it (seats that left together share a placing). `None` for
    /// a seat still playing an unfinished game.
    pub fn placement(&self, seat: usize) -> Option<usize> {
        let me = self.players.get(seat)?;
        let Some(mine) = me.departure else {
            return (self.game_over.is_some() && !me.eliminated).then_some(1);
        };
        let ahead = self
            .players
            .iter()
            .filter(|q| match q.departure {
                None => !q.eliminated,
                Some(d) => d.before > mine.before,
            })
            .count();
        Some(ahead + 1)
    }

    /// CR 800.4a — handle a player leaving the game: all cards/tokens they
    /// own leave with them (every zone), and permanents they controlled but
    /// don't own revert to their owners' control. Objects leaving this way
    /// are removed directly (not via the death/exile pipelines) since a
    /// departing player's objects "cease to exist" rather than being
    /// destroyed or sacrificed.
    pub(crate) fn objects_leave_with_player(&mut self, p: usize, events: &mut Vec<GameEvent>) {
        // The one place CR 800.4a is applied, and the flag that says so —
        // `check_state_based_actions` drives it off this for every seat, no
        // matter which rule or effect put them out.
        self.players[p].left_game = true;
        // CR 104.3a — a "you lose the game" effect (Lich's Mastery leaving,
        // Door to Nothingness) sets no SBA cause; every way out has one.
        self.players[p].loss_cause.get_or_insert(crate::player::LossCause::Other);
        self.queue_enchanted_player_left_triggers(p);
        self.queue_contract_copies(p);
        // CR 506.4 / 800.4a — a creature that leaves the battlefield is removed
        // from combat. Doing the `retain` alone left `attacking` and `block_map`
        // naming `CardId`s that no longer exist anywhere, which combat damage
        // then looked up. One attacking the player who left isn't: it stays an
        // attacking creature (CR 508.1k) that deals no damage (CR 800.4e,
        // `prevent_combat_to_target`).
        let gone: Vec<CardId> =
            self.battlefield.iter().filter(|c| c.owner == p).map(|c| c.id).collect();
        for id in gone {
            self.remove_permanent_from_combat(id);
        }
        // CR 610.3 — an "until this leaves the battlefield" exile/phase-out
        // ends when its source leaves, including with its owner (Cast Out
        // ruling). Read before the sources go; returns run after the
        // departed seat's cards are gone, so only others' cards come back.
        // A return that is a leave TRIGGER (Leonin Relic-Warder) is the
        // departed seat's and never goes on the stack (CR 800.4d): the card
        // stays exiled.
        let mut durations: Vec<CardId> = Vec::new();
        let mut leave_triggers: Vec<CardId> = Vec::new();
        // A phased-out permanent is still on the battlefield (CR 702.26a) and
        // leaves it with its owner: its "until this leaves" exile ends too.
        for c in self.battlefield.iter().chain(self.phased_out.iter()).filter(|c| c.owner == p) {
            let trigger = self.live_statics(c)
                .iter()
                .any(|sa| matches!(sa.effect, crate::effect::StaticEffect::ExileReturnIsLeaveTrigger));
            if trigger {
                leave_triggers.push(c.id);
            } else {
                durations.push(c.id);
            }
        }
        // CR 800.4a — leaving the game is leaving the battlefield: every
        // other player's "whenever a … leaves the battlefield" sees each one
        // (Twilight Drover's ruling: once per creature token). The departed
        // seat's own leave triggers are refused on push (CR 800.4d).
        // CR 113.7a / 608.2h — an ability another seat controls still reads
        // what left as it last was, and what lasted while it was here ends:
        // each is noted as any other exit is, all of them before the first goes.
        let leavers: Vec<(CardId, usize, bool, bool)> = self
            .battlefield
            .iter()
            .filter(|c| c.owner == p)
            .map(|c| (c.id, c.controller, self.computed_is_creature(c), self.is_land_now(c)))
            .collect();
        for &(id, ..) in &leavers {
            self.note_target_lki(id);
        }
        for &(id, controller, creature, land) in &leavers {
            if let Some(was) = self.dying_snapshot(id) {
                self.note_left_without_dying(was, events);
            }
            self.note_permanent_left_battlefield(controller, creature);
            if !land {
                self.nonland_permanent_left_bf_this_turn = true;
            }
            if creature {
                events.push(GameEvent::CreatureLeftWithoutDying { card_id: id, controller });
            }
            // "Whenever this becomes unattached, sacrifice that permanent"
            // (Stitcher's Graft) is its controller's trigger.
            if controller != p
                && let Some((host, def)) =
                    self.battlefield_find(id).and_then(|c| Some((c.attached_to?, c.definition.arc())))
            {
                self.note_unattached(id, &def, controller, host);
            }
        }
        self.battlefield.retain(|c| c.owner != p);
        for &(id, ..) in &leavers {
            self.remove_effects_from_source(id);
        }
        // The departed seat's phased-out permanents first (CR 702.26a — still
        // on the battlefield): the control reverts below exile a permanent it
        // held with no effect under it, and that leaving phases in what the
        // permanent held — a stolen Kate Stewart, phased out by Out of Time
        // under the departing seat's control, came back still under it
        // (six-seat audit pod, seed 172001).
        if self.phased_out.iter().any(|c| c.owner == p || c.controller == p) {
            self.phased_out.retain(|c| c.owner != p);
            // The battlefield's rule below: an effect's hold ends, a hold
            // with no effect under it is exiled.
            let mut exiled = Vec::new();
            for c in self.phased_out.iter_mut() {
                if c.controller == p {
                    match c.pre_effect_controller.map(usize::from).filter(|&q| q != p) {
                        Some(q) if self.players.get(q).is_some_and(|pl| pl.is_alive()) => c.controller = q,
                        Some(_) => c.controller = c.owner,
                        None => exiled.push(c.id),
                    }
                }
            }
            for id in exiled {
                if let Some(pos) = self.phased_out.iter().position(|c| c.id == id) {
                    let mut card = self.phased_out.remove(pos);
                    card.controller = card.owner;
                    // CR 400.7 — a new object in exile: no phasing hold, no
                    // battlefield state (Birgi, held by p4's card under p3's
                    // control, kept the hold — six-seat audit pod, seed
                    // 3141116 game 11).
                    card.phased_out_by = None;
                    card.tapped = false;
                    card.leave_battlefield_state();
                    events.push(GameEvent::PermanentExiled { card_id: id });
                    self.exile.push(card);
                }
            }
        }
        // A recorded steal hands the permanent to whoever the effect under it
        // gives (another stealer whose effect still holds), not straight to
        // the owner; this also drops the departed seat's entries so a later
        // steal of the same permanent still ends.
        self.end_temporary_control_granted_to(p);
        // CR 800.4a — control-changing effects that give the departed seat a
        // permanent end, handing it back to whoever held it before the first
        // of them (its owner if that seat is gone too); one it controls with
        // no such effect — it cast another seat's card, or an effect put the
        // card onto the battlefield under its control — "is still controlled
        // by that player" and is exiled.
        let held: Vec<(CardId, Option<usize>, usize)> = self
            .battlefield
            .iter()
            .filter(|c| c.controller == p)
            .map(|c| (c.id, c.pre_effect_controller.map(usize::from).filter(|&q| q != p), c.owner))
            .collect();
        for (id, before, owner) in held {
            match before {
                Some(q) if self.players.get(q).is_some_and(|pl| pl.is_alive()) => {
                    self.change_control(id, q);
                }
                Some(_) => {
                    self.change_control(id, owner);
                }
                None => {
                    self.remove_from_battlefield_to_exile(id);
                    events.push(GameEvent::PermanentExiled { card_id: id });
                }
            }
        }
        // CR 800.4a — effects giving that player control of objects *or
        // players* end; this is the player half (CR 724, Mindslaver). CR
        // 800.4b — a player can't be controlled by one who left, so a grant
        // naming the departed seat on either side never lands (otherwise a
        // live seat's turn routes through `acting_seat_for` to a dead seat).
        if !self.controlled_by.is_empty() {
            for slot in self.controlled_by.iter_mut() {
                if *slot == Some(p) {
                    *slot = None;
                }
            }
            if let Some(slot) = self.controlled_by.get_mut(p) {
                *slot = None;
            }
        }
        retain_cold!(self.pending_player_control, |(c, ctrl)| *c != p && *ctrl != p);
        self.drop_combat_control_for(p);
        // CR 800.4a / 800.4h — a combat declaration handed to the departed seat
        // (Master Warcraft's attackers and blockers, Odric's blockers) goes
        // back to the seats the rules name; left in place, the declare step
        // waited on a seat that can no longer act.
        if self.combat_chooser == Some(p) {
            self.combat_chooser = None;
        }
        if self.turn.block_chooser_this_turn == Some(p) {
            self.turn.block_chooser_this_turn = None;
        }
        if self.turn.block_chooser_this_combat == Some(p) {
            self.turn.block_chooser_this_combat = None;
        }
        // CR 724.4's reveal and CR 701.19's peeks both name a player; neither
        // half means anything once one of them has left (and their hand has
        // left with them).
        retain_cold!(self.hands_revealed_to, |(a, b)| *a != p && *b != p);
        retain_cold!(self.hands_shown_while, |(_, q)| *q != p);
        self.exile.retain(|c| c.owner != p);
        // CR 800.4a — "all objects OWNED by that player leave": also their
        // cards in another seat's hand, library or graveyard (a stolen card
        // taken into hand was cast after its owner left — Ruinous Ultimatum).
        // Their phased-out permanents, which live off the battlefield list and
        // phased back in later (Benthic Biomancer), went above — before the
        // "until this leaves" returns below, which phased a departed seat's
        // own commander back in.
        for q in 0..self.players.len() {
            if q == p {
                continue;
            }
            let theirs = |c: &crate::card::CardInstance| c.owner == p;
            let pl = &self.players[q];
            let (h, l, g) = (pl.hand.iter().any(theirs), pl.library.iter().any(theirs), pl.graveyard.iter().any(theirs));
            if h {
                self.players[q].hand.retain(|c| c.owner != p);
            }
            if l {
                self.players[q].library.retain(|c| c.owner != p);
            }
            if g {
                self.players[q].graveyard.retain(|c| c.owner != p);
            }
        }
        if !leave_triggers.is_empty() {
            for c in self.exile.iter_mut() {
                if c.exiled_by.is_some_and(|l| leave_triggers.contains(&l.source)) {
                    c.exiled_by = None;
                }
            }
        }
        let departed: Vec<CardId> = durations.iter().chain(&leave_triggers).copied().collect();
        for id in durations {
            // A token in the card's place (Skyclave Apparition, Severance
            // Priest) is a leave TRIGGER's doing — CR 800.4a drops it.
            for c in self.exile.iter_mut() {
                if c.exiled_by.is_some_and(|l| {
                    l.source == id
                        && matches!(
                            l.return_to,
                            crate::card::ExileReturnZone::IllusionToken | crate::card::ExileReturnZone::SpiritToken
                        )
                }) {
                    c.exiled_by = None;
                }
            }
        }
        for id in departed {
            self.on_left_battlefield(id, events);
        }
        self.players[p].hand.clear();
        self.players[p].library.clear();
        self.players[p].graveyard.clear();
        // CR 800.4a — *every* zone, which includes the command zone (a
        // departed Commander player's commander does not sit there for the
        // rest of the game) and the outside-the-game sideboard.
        // CR 901.15b, 901.6 — the communal deck is the next planar controller's.
        if self.cold.planar.communal {
            let n = self.players.len();
            let from = if self.active_player_idx == p { p + 1 } else { self.active_player_idx };
            if let Some(q) = (0..n).map(|off| (from + off) % n).find(|&q| q != p && !self.players[q].eliminated) {
                self.pass_planar_deck(q);
            }
        }
        let owned_face_up_plane =
            self.players[p].command.iter().any(|c| c.definition.is_plane() || c.definition.is_phenomenon());
        self.players[p].command.clear();
        self.players[p].sideboard.clear();
        // The supplementary decks go too (guarded: a cold group). Left behind,
        // the planar deck kept its dead owner as the planar controller.
        if !self.players[p].planar_deck.is_empty() {
            self.players[p].planar_deck.clear();
        }
        if !self.players[p].scheme_deck.is_empty() {
            self.players[p].scheme_deck.clear();
        }
        if !self.players[p].attraction_deck.is_empty() {
            self.players[p].attraction_deck.clear();
        }
        if !self.players[p].contraption_deck.is_empty() {
            self.players[p].contraption_deck.clear();
        }
        // Emblems are objects in the command zone they own (CR 114.2).
        if !self.players[p].emblems.is_empty() {
            self.players[p].emblems.clear();
        }
        // CR 800.4a — a spell they own leaves with them, and their abilities
        // and spell copies on the stack ("objects not represented by cards")
        // cease to exist. A card spell they were casting that another player
        // owns is "still controlled by that player" and is exiled (Villainous
        // Wealth's free casts of an opponent's cards, then a concession).
        // Nothing resolves them, so nothing runs: none is countered.
        let mut orphaned: Vec<crate::card::CardInstance> = Vec::new();
        self.stack.retain(|item| match item {
            crate::game::types::StackItem::Spell { card, caster, .. } => {
                if *caster == p && card.owner != p && !card.is_token {
                    orphaned.push((**card).clone());
                }
                *caster != p && card.owner != p
            }
            crate::game::types::StackItem::Trigger { controller, .. } => *controller != p,
        });
        for mut card in orphaned {
            card.controller = card.owner;
            events.push(GameEvent::PermanentExiled { card_id: card.id });
            self.exile_off_stack(card);
        }
        // CR 800.4d — a delayed triggered ability the departed player controls
        // can never be put onto the stack (`push_pending_trigger` refuses it),
        // so it is dropped rather than left as a watcher that matches for ever.
        // 800.4a's retain above is the stack; this is the registry behind it.
        self.delayed_triggers.retain(|dt| dt.controller != p);
        self.drop_rehearsal_on_departure();
        // CR 800.4 — a choice the departed player was being asked is not
        // made; left pending it would wedge every other seat (a four-player
        // pod produced 15 % "no legal move" games). Its continuation's replay
        // log goes too. So does an ask another seat owes while the departed
        // player's own spell/ability resolves (CR 800.4a). Another seat's
        // resolution paused on the departed seat's answer (a Mob Verdict
        // vote) stays; `resume_past_departed_asker` runs it past the seat.
        let resumes = self
            .pending_decision
            .as_ref()
            .is_some_and(|d| d.acting_player() == p && !d.resolves_for(p) && d.departed_filler().is_some());
        if !resumes && self.pending_decision.as_ref().is_some_and(|d| d.acting_player() == p || d.resolves_for(p)) {
            let dropped = self.pending_decision.take();
            self.clear_answer_log();
            // The mulligans go on to the next seat still in the game.
            if let Some(crate::game::types::ResumeContext::Mulligan { player, next_player, .. }) =
                dropped.as_ref().map(|d| &d.resume)
                && *player == p
            {
                self.advance_mulligan(*next_player);
            }
            // The paused spell's card is off the stack, in the resume: it
            // must land somewhere (a 5-seat pod: a seat conceded owing its
            // Mob Verdict vote, and the card left the game). Cast by the
            // departed seat → exiled, as on the stack above; another seat's
            // spell stops here and leaves the stack as a fizzle does.
            if let Some(crate::game::types::ResumeContext::Spell { card, caster, .. }) = dropped.map(|d| d.resume)
                && card.owner != p
                && !card.is_token
            {
                let mut card = *card;
                card.controller = card.owner;
                if caster == p || card.exiled_off_the_stack() {
                    events.push(GameEvent::PermanentExiled { card_id: card.id });
                    self.exile_off_stack(card);
                } else if let Some(card) = self.bottom_instead_of_graveyard(card) {
                    self.route_to_graveyard(card, events);
                }
            }
        }
        // The same ask one step earlier: suspended but not yet installed as
        // `pending_decision` when the seat left mid-action. Left in place, the
        // next resolution turns it into a decision owed by a seat that is gone
        // (a six-seat pod: a graveyard pick asked of a player who lost to the
        // same priority pass).
        if self.suspend_signal.as_ref().is_some_and(|s| s.1.answering_player() == Some(p)) {
            self.suspend_signal = None;
            self.clear_answer_log();
        }
        // CR 800.4a — "If the player who left the game had priority at the time
        // they left, priority passes to the next player in turn order who's
        // still in the game." Same wedge as the ask above: every other seat's
        // actions are gated on the seat that holds priority, so leaving it on a
        // departed player is a table that cannot move. `give_priority_to_active`
        // covers the *next* grant (CR 800.4j); this is the one already made.
        if self.priority.player_with_priority == p {
            self.priority.player_with_priority = self.next_alive_seat(p);
        }
        self.resettle_block_declarations(events);
        // CR 726.4 — if the monarch leaves the game, the active player
        // becomes the monarch; if the active player is the one leaving (or
        // there is no active player), the next player in turn order who can
        // still become the monarch does.
        if self.monarch == Some(p) {
            // A seat Jared Carthalion barred this turn can't inherit; the
            // crown passes over it rather than staying with the departed.
            let n = self.players.len();
            let heir = (0..n).map(|off| (self.active_player_idx + off) % n).find(|&q| {
                q != p && !self.players[q].eliminated && !self.turn.cant_become_monarch_this_turn.contains(&q)
            });
            // The heir BECOMES the monarch: `MonarchChanged` (its "becomes
            // the monarch" triggers) and Palace Jailer's returns go out with
            // the leave's own events, not into a dropped buffer.
            match heir {
                Some(q) => self.set_monarch(q, events),
                None => {
                    self.monarch = None;
                    self.return_monarch_guarded_exiles(None, events);
                    self.sync_monarch_control();
                }
            }
        }
        // CR 727.4 — the same succession for the initiative, and the heir
        // *takes* it, so CR 727.2's "whenever a player takes the initiative,
        // that player ventures into Undercity" triggers for them.
        if self.initiative == Some(p) {
            let heir = if self.active_player_idx != p
                && !self.players[self.active_player_idx].eliminated
            {
                Some(self.active_player_idx)
            } else {
                let n = self.players.len();
                (1..n)
                    .map(|off| (self.active_player_idx + off) % n)
                    .find(|&q| q != p && !self.players[q].eliminated)
            };
            self.initiative = None;
            if let Some(q) = heir {
                self.take_initiative(q, events);
            }
        }
        // CR 901.10 — a face-up plane that left with its owner is replaced at
        // once from the planar controller's deck. CR 311.5 / 800.4p — if the
        // controller is who left, the next player still in the game is it.
        if owned_face_up_plane && self.game_over.is_none() {
            let n = self.players.len();
            let heir = (0..n).map(|off| (self.active_player_idx + off) % n).find(|&q| q != p && !self.players[q].eliminated);
            if let Some(q) = heir {
                self.planeswalk(q);
            }
        }
    }


    /// CR 704.5u / 702.158c — while a space-sculptor permanent is on the
    /// battlefield, every creature without a sector gets one (its controller
    /// chooses; opponents of the sculptor's controller first; auto-assign is
    /// round-robin). The last sculptor leaving clears them (CR 702.158b).
    /// The SBA caller gates on `sba_board_scan`'s `sculptor`/`sector_set`
    /// bits, so an ordinary board never gets here.
    pub(crate) fn assign_sectors(&mut self) {
        use crate::card::{Keyword, Sector};
        // Hot path: this runs on every SBA check, so bail before allocating
        // when no sculptor is out and nothing carries a designation.
        let mut sculptors: Vec<usize> = Vec::new();
        let mut any_sector = false;
        for c in &self.battlefield {
            // The seat test first: `sculptors` is empty on every board that
            // has no Space Sculptor, so it costs a length check, while the
            // keyword test is a `Keyword::eq` call per printed keyword.
            if !sculptors.contains(&c.controller)
                && c.definition.keywords.iter().any(|k| matches!(k, Keyword::SpaceSculptor))
            {
                sculptors.push(c.controller);
            }
            any_sector |= c.sector.is_some();
        }
        if sculptors.is_empty() {
            if any_sector {
                for c in self.battlefield.iter_mut() {
                    c.sector = None;
                }
            }
            return;
        }
        // Only a board that actually has a sculptor needs to know whether
        // anything is unassigned — this was a `CardDefinition::is_creature`
        // per permanent per SBA sweep, 167,024 calls over six bench games,
        // on boards that can never reach the assignment below.
        if !self
            .battlefield
            .iter()
            .any(|c| c.sector.is_none() && self.computed_is_creature(c))
        {
            return;
        }
        // Opponents of a sculptor's controller assign first (CR 702.158c).
        let mut seats: Vec<usize> = (0..self.players.len()).collect();
        seats.sort_by_key(|p| sculptors.contains(p));
        for seat in seats {
            let mut next = self
                .battlefield
                .iter()
                .filter(|c| c.controller == seat && c.sector.is_some())
                .count();
            let unplaced: Vec<CardId> = self
                .battlefield
                .iter()
                .filter(|c| c.controller == seat && c.sector.is_none() && self.computed_is_creature(c))
                .map(|c| c.id)
                .collect();
            for id in unplaced {
                let of = self.battlefield_find(id).map_or("", |c| c.definition.name);
                let named = self.person_picks_option(seat, Some(id), format!("Which sector for {of}?"), Sector::ALL.len(), || {
                    Sector::ALL.iter().map(|s| format!("{s:?}")).collect()
                });
                if let Some(c) = self.battlefield.find_by_id_mut(id) {
                    c.sector = Some(Sector::ALL[named.unwrap_or(next % Sector::ALL.len())]);
                    next += 1;
                }
            }
        }
    }

    /// CR 613 layer 1 — keep each `copies_top_graveyard_creature` permanent
    /// (Volrath's Shapeshifter) matching the top creature card of its
    /// controller's graveyard, reverting to its printed self (kept on a
    /// `shapeshifter` `TempCopy` entry) otherwise. Returns whether any
    /// definition was rewritten, i.e. whether the caller's board scan is stale.
    fn sync_graveyard_shapeshifters(&mut self) -> bool {
        let any_tmp = self.temporary_copies.iter().any(|tc| tc.shapeshifter);
        let ids: Vec<CardId> = self
            .battlefield
            .iter()
            .filter(|c| {
                c.definition.copies_top_graveyard_creature
                    || (any_tmp
                        && self
                            .temporary_copies
                            .iter()
                            .any(|tc| tc.card == c.id && tc.shapeshifter))
            })
            .map(|c| c.id)
            .collect();
        let mut rewrote = false;
        for id in ids {
            let printed = match self
                .temporary_copies
                .iter()
                .find(|tc| tc.card == id && tc.shapeshifter)
                .and_then(|tc| tc.original_def())
            {
                Some(d) => d,
                None => match self.battlefield_find(id) {
                    Some(c) => c.definition.arc(),
                    None => continue,
                },
            };
            if !printed.copies_top_graveyard_creature {
                continue;
            }
            let Some(controller) = self.battlefield_find(id).map(|c| c.controller) else {
                continue;
            };
            let want = self.players[controller]
                .graveyard
                .last()
                .filter(|c| self.computed_is_creature(c))
                .map(|c| c.definition.arc());
            let target = match want {
                Some(top) => {
                    // The printed card's own abilities ride along on the copy
                    // ("… and has '{2}: Discard a card.'").
                    let mut d = (*top).clone();
                    d.copies_top_graveyard_creature = false;
                    d.activated_abilities
                        .extend(printed.activated_abilities.iter().cloned());
                    std::sync::Arc::new(d)
                }
                None => printed.clone(),
            };
            let Some(card) = self.battlefield_find_mut(id) else {
                continue;
            };
            if card.definition.name == target.name {
                continue;
            }
            card.set_definition(target);
            rewrote = true;
            if !self
                .temporary_copies
                .iter()
                .any(|tc| tc.card == id && tc.shapeshifter)
            {
                self.temporary_copies.push(crate::game::TempCopy { in_pile: false,
                    until_turn_of: None,
                    card: id,
                    original: Some(printed.clone()),
                    original_name: printed.name.to_string(),
                    duration: crate::effect::Duration::Permanent,
                    source: None,
                    shapeshifter: true,
                });
            }
        }
        rewrote
    }

    /// `(-88)`'s open half as a count: how many SBA sweeps see a state the
    /// previous sweep on this thread already saw? The fingerprint covers the
    /// sweep's read set (battlefield instance fields and definition pointer,
    /// both seats' life/poison/Ring level, lengths of every gated leg's
    /// lists). A census instrument, not a gate; a lower bound, since bot
    /// clones sweep on the same thread and each hop counts as a change.
    ///
    /// ```text
    /// CRAB_SBA_CENSUS=1 bot_ladder --a gang --b gang --games 6 --threads 1 \
    ///   --seed 1 --decks cube
    /// ```
    fn sba_census_tick(&self) {
        use std::hash::{Hash, Hasher};
        let mut h = crate::fxhash::FxHasher::default();
        self.battlefield.len().hash(&mut h);
        for c in self.battlefield.iter() {
            (std::sync::Arc::as_ptr(&c.definition) as usize).hash(&mut h);
            (c.id.0, c.controller, c.owner).hash(&mut h);
            (c.tapped, c.flipped, c.bestowed, c.attached_to, c.sector).hash(&mut h);
            (c.damage, c.toughness_bonus, c.perm_toughness_bonus).hash(&mut h);
            (c.dealt_deathtouch_damage, c.soulbond_partner).hash(&mut h);
            c.counters.len().hash(&mut h);
            for (k, n) in c.counters.iter() {
                (*k as u8, *n).hash(&mut h);
            }
        }
        for p in self.players.iter() {
            (p.life, p.poison_counters, p.ring_temptations).hash(&mut h);
        }
        (
            self.stack.len(),
            self.continuous_effects.len(),
            self.temporary_control.len(),
            self.temporary_copies.len(),
            self.state_trigger_armed.len(),
            self.no_other_sacrifice_armed.len(),
            self.steal_penalty_armed.len(),
            self.damaged_creatures_die_this_turn,
        )
            .hash(&mut h);
        sba_census::tick(h.finish());
    }

    /// The battlefield half of [`sba_board_scan`](Self::sba_board_scan),
    /// packed into one word so the zone can hold it: `m` in the low 32 bits
    /// (`sba_bits` occupies 8..29), the four instance-only flags above it, and
    /// the legendary count in the top 32.
    fn sba_board_walk(&self) -> u64 {
        use crate::card::{sba_bits as b, CounterType};
        let mut m = 0u64;
        let mut legendary_count = 0u32;
        let mut flags = 0u64;
        for c in self.battlefield.iter() {
            let d = c.sba_scan_bits();
            m |= d & b::UNCONDITIONAL;
            legendary_count += (d & b::LEGENDARY != 0) as u32;
            if !c.flipped {
                m |= d & b::UNFLIPPED;
            }
            if c.controller != c.owner {
                m |= d & b::STEAL_PENALTY;
            }
            if c.attached_to.is_some() {
                m |= d & b::EQUIPMENT;
                if d & b::EQUIPMENT == 0 && !c.definition.is_aura() {
                    flags |= 1 << SBA_OTHER_ATTACHED;
                }
            }
            // CR 704.5q — a non-Aura on a player (a Curse Mirrorform made an
            // Owlbear) is unattached by the sweep below.
            if c.attached_to_player.is_some() && !c.definition.is_aura() {
                flags |= 1 << SBA_OTHER_ATTACHED;
            }
            flags |= (c.bestowed as u64) << SBA_BESTOWED;
            flags |= (c.dealt_deathtouch_damage as u64) << SBA_DEATHTOUCHED;
            flags |= (c.soulbond_partner.is_some() as u64) << SBA_SOULBOND;
            flags |= (c.sector.is_some() as u64) << SBA_SECTOR_SET;
            // One walk per vector rather than one per flag.
            if !c.counters.is_empty() {
                flags |= ((c.counter_count(CounterType::PlusOnePlusOne) > 0
                    && c.counter_count(CounterType::MinusOneMinusOne) > 0)
                    as u64)
                    << SBA_PM_BOTH;
            }
        }
        // After the loop: its `sba_scan_bits` calls are what raise the flag.
        if crate::card::static_grant_seen()
            && self.battlefield.iter().any(|c| {
                // As printed: the fold may read nothing the zone's write counter
                // misses, and a strip (a Domestication that lost its abilities) isn't
                // on the card. The sweep behind the flag asks what is live.
                c.gather_scan_bits() & crate::card::gather_spec::HAS_STATICS != 0
                    && c.definition.static_abilities
                        .iter()
                        .any(|sa| {
                            matches!(
                                sa.effect,
                                crate::effect::StaticEffect::GrantStaticAbility { .. }
                                    | crate::effect::StaticEffect::GraveyardCardsLoseAbilities
                                    | crate::effect::StaticEffect::ControlEnchanted
                            )
                        })
            })
        {
            flags |= 1 << SBA_STATIC_GRANT;
        }
        debug_assert_eq!(m >> SBA_STATIC_GRANT, 0, "sba_bits outgrew bits 8..29 of the packed fold");
        debug_assert!(legendary_count < 1 << 28, "legendary count outgrew the packed fold");
        m | flags | ((legendary_count as u64) << SBA_LEGENDARY_COUNT)
    }

    /// One pass answering "is this SBA's shape present at all?" for every rare
    /// state-based action, so the sweep pays one walk instead of ~20 empty
    /// `filter(...).collect()` passes. Every flag over-approximates its
    /// block's own filter: false means the block provably does nothing, true
    /// re-runs the original code. Definition-derived flags come off the
    /// per-object memo (`sba_scan_bits`), once per printing.
    fn sba_board_scan(&self) -> SbaBoardScan {
        use crate::card::sba_bits as b;
        let mut s = SbaBoardScan::default();
        // The walk reads instance fields, so it is keyed on the zone's write
        // counter rather than on `definition_epoch` like the lanes beside it:
        // a stamp that still matches means no `&mut` has reached these cards
        // since, which is exactly the walk's read set (PERF `(-306)`). The
        // one input that is *not* the battlefield — the Ring's emblem, two
        // player reads — stays outside the memo at the bottom.
        let fold = self.battlefield.sba_fold();
        sba_census::tick_fold(fold.is_some());
        let packed = match fold {
            Some(hit) => {
                debug_assert_eq!(
                    hit,
                    crabomination_base::memo_audit::board_audit(|| self.sba_board_walk()),
                    "the SBA board fold is stale: a write reached the zone without bumping it",
                );
                hit
            }
            None => {
                let packed = self.sba_board_walk();
                self.battlefield.store_sba_fold(packed);
                packed
            }
        };
        let m = packed & 0xFFFF_FFFF;
        s.legendary_count = (packed >> SBA_LEGENDARY_COUNT) as u32;
        s.bestowed = packed & (1 << SBA_BESTOWED) != 0;
        s.soulbond = packed & (1 << SBA_SOULBOND) != 0;
        s.sector_set = packed & (1 << SBA_SECTOR_SET) != 0;
        s.pm_both = packed & (1 << SBA_PM_BOTH) != 0;
        s.flip_keyword = m & b::FLIP_KEYWORD != 0;
        s.flip_predicate = m & b::FLIP_PREDICATE != 0;
        s.state_trigger = m & b::STATE_TRIGGER != 0;
        s.steal_penalty = m & b::STEAL_PENALTY != 0;
        s.no_other = m & b::NO_OTHER != 0;
        s.max_counters = m & b::MAX_COUNTERS != 0;
        s.saga = m & b::SAGA != 0;
        s.persist_undying = m & b::PERSIST_UNDYING != 0;
        s.start_engines = m & b::START_ENGINES != 0;
        s.sculptor = m & b::SCULPTOR != 0;
        s.world = m & b::WORLD != 0;
        s.planeswalker = m & b::PLANESWALKER != 0;
        s.battle = m & b::BATTLE != 0;
        s.aura = m & b::AURA != 0;
        s.role = m & b::ROLE != 0;
        s.equipment_attached = m & b::EQUIPMENT != 0;
        s.shapeshifter = m & b::SHAPESHIFTER != 0;
        s.supertype_grant = m & b::SUPERTYPE_GRANT != 0;
        s.legend_rule_off = m & b::LEGEND_RULE_OFF != 0;
        s.lethal_by_power = m & b::LETHAL_BY_POWER != 0;
        s.static_grant = packed & (1 << SBA_STATIC_GRANT) != 0;
        s.other_attached = packed & (1 << SBA_OTHER_ATTACHED) != 0;
        // CR 704.5j — the Ring's emblem grants the supertype without a
        // battlefield source.
        s.supertype_grant |= self.players.iter().any(|p| p.ring_temptations >= 1)
            // A resolved "becomes legendary" (Awakening of Vitu-Ghazi) has none either.
            || self.continuous_effects.iter().any(|e| {
                matches!(
                    e.modification,
                    crate::game::layers::Modification::AddSupertype(crate::card::Supertype::Legendary)
                        | crate::game::layers::Modification::RemoveSupertype(crate::card::Supertype::Legendary)
                )
            });
        s
    }

    /// What the CR 704.5f/g/h death sweep has to compute layers for. When
    /// neither board-global bail fires, the per-card leg is a *necessary*
    /// condition for death (audited by the sweep's `debug_assert!`), so the
    /// cards it names are the only ones the layer pass needs — a pass over
    /// the damaged permanents instead of the whole board.
    fn death_sweep_scope(&self, scan: &SbaBoardScan) -> DeathSweep {
        // Two board-global bails first. Zilortha (`lethal_by_power`) measures
        // lethal damage against *computed power*, about which the instance
        // lower bound below says nothing; and a live layer-7 toughness
        // reduction ([`GameState::pt_reduction_in_scope`]) is exactly the case
        // where that lower bound stops being one. With neither in scope every
        // permanent's computed toughness is at or above its instance toughness,
        // so the per-card leg decides — for the whole board and for each card.
        if scan.lethal_by_power || self.pt_reduction_in_scope() {
            return DeathSweep::WholeBoard;
        }
        // A permanent printed without the Creature type can die only once
        // something animates it (the same test
        // `compute_battlefield_creatures` uses), asked first so a land never
        // pays `card_death_possible`'s counter sum.
        //
        // Three short-circuiting `any` walks, not one fused pass — measured:
        // fusing read +0.55 % (+1.24 % with the death legs inside), and
        // moving `card_type_change_unscoped` into `sba_board_scan` read
        // +0.255 % sos / +0.295 % fixed and was reverted (a scan bit runs the
        // static check on every permanent; `any` short-circuits). Only
        // caller is `&mut self`, so this is outside every freeze scope.
        //
        // The candidate walk doesn't short-circuit — it buys the layer pass
        // over the tail. A loop, not `collect`: `SmallVec`'s `Extend` is
        // external iteration and gave the whole win back on `sealed`.
        let type_change = self.card_type_change_unscoped();
        let mut candidates: SmallVec<[CardId; 4]> = SmallVec::new();
        for c in &self.battlefield {
            if (type_change || self.computed_is_creature(c)) && self.card_death_possible(c) {
                candidates.push(c.id);
            }
        }
        if candidates.is_empty() { DeathSweep::Skip } else { DeathSweep::Only(candidates) }
    }

    /// The per-card half of [`death_sweep_scope`](Self::death_sweep_scope):
    /// instance reads only, and sound only where no layer-7 reduction is in
    /// scope (the caller checks). One leg per rule the death filter applies —
    /// CR 704.5f toughness ≤ 0, CR 704.5g lethal damage, CR 704.5h deathtouch,
    /// and Shriveling Rot's "any damage destroys" for the turn.
    fn card_death_possible(&self, c: &crate::card::CardInstance) -> bool {
        // `CardInstance::toughness` is seven lookups into the counter map, and
        // this runs per permanent per priority pass. An undamaged, uncountered
        // permanent with a positive printed toughness and no negative bonus
        // cannot be on any of the four legs, and that is most of a board — so
        // answer those from five field reads and never build the sum.
        if c.damage == 0
            && c.counters.is_empty()
            && c.toughness_bonus >= 0
            && c.perm_toughness_bonus >= 0
            && c.definition.base_toughness() > 0
        {
            return false;
        }
        let t = c.toughness();
        t <= 0
            || (c.damage > 0
                && ((c.damage as i32) >= t
                    || c.dealt_deathtouch_damage
                    || self.damaged_creatures_die_this_turn))
    }

    /// CR 704.5f/g/h for one permanent, against a computed view the caller
    /// supplies. A `find(id)` miss falls back to the instance reads, which is
    /// the same answer the full view gives for any permanent
    /// [`death_sweep_scope`](Self::death_sweep_scope) left out.
    fn dies_to_sba(
        &self,
        c: &crate::card::CardInstance,
        computed: &[ComputedPermanent],
        scan: &SbaBoardScan,
    ) -> bool {
        // CR 704.5g/CR 305.7 — use the *computed* type so an animated land
        // (earthbend, creature-lands granted Creature via layers) dies to
        // lethal damage / toughness ≤ 0 like any creature, not just cards
        // printed as creatures.
        let cp = computed.iter().find(|cp| cp.id == c.id);
        let is_creature = cp
            .map(|cp| cp.card_types().contains(&crate::card::CardType::Creature))
            .unwrap_or_else(|| self.computed_is_creature(c));
        if !is_creature {
            return false;
        }
        // Indestructible stops destruction by damage but NOT by toughness ≤ 0.
        let computed_toughness = cp.map(|cp| cp.toughness).unwrap_or(c.toughness());
        // Toughness ≤ 0 kills even indestructible creatures.
        if computed_toughness <= 0 {
            return !cp.is_some_and(|cp| cp.keywords().has_kw(&crate::card::Keyword::SurvivesZeroToughness));
        }
        // CR 704.5g: lethal damage = damage >= toughness.
        // CR 704.5h: any damage from a deathtouch source is lethal.
        // Indestructible creatures don't die to either rule. Read the
        // *computed* keyword so a layer-6 grant (Aura / Equipment / anthem —
        // Shielded by Faith) counts, not just the printed keyword +
        // indestructible counter on the instance.
        let indestructible = cp
            .map_or_else(|| c.is_indestructible(), |cp| cp.keywords().has_kw(&crate::card::Keyword::Indestructible))
            || c.counter_count(crate::card::CounterType::Indestructible) > 0;
        if indestructible {
            return false;
        }
        // Zilortha — lethal is measured against power, not toughness, for any
        // creature a LethalDamageByPower static matches. The power threshold
        // can be 0, so gate on actual damage being marked (a 0-power creature
        // dies only once it's been dealt damage; an undamaged one survives —
        // CR 704.5g ruling).
        let lethal_threshold = if scan.lethal_by_power && self.lethal_damage_by_power(c.id) {
            cp.map(|cp| cp.power).unwrap_or(c.power())
        } else {
            computed_toughness
        };
        // Ogre Enforcer — split lethal damage doesn't kill; only a single
        // source's tally reaching the threshold does.
        let needs_single_source = cp
            .map(|cp| cp.keywords().has_kw(&crate::card::Keyword::SurvivesSplitLethalDamage))
            .unwrap_or(false);
        let single_source_lethal = !needs_single_source
            || (c.max_damage_from_single_source() as i32) >= lethal_threshold;
        if c.damage > 0 && (c.damage as i32) >= lethal_threshold && single_source_lethal {
            return true;
        }
        // Shriveling Rot — "whenever a creature is dealt damage, destroy it"
        // for the rest of the turn. Indestructible has already returned above,
        // matching "destroy".
        if self.damaged_creatures_die_this_turn && c.damage > 0 {
            return true;
        }
        c.dealt_deathtouch_damage && c.damage > 0
    }

    /// CR 903.9 — queue `GameEvent::CommanderPutIntoCommandZone` for the next
    /// trigger dispatch. Both routes into the command zone (the 903.9a SBA and
    /// the 903.9b replacement) run where no event list is in hand, so the
    /// event rides the queue every dispatch drains first.
    pub(crate) fn note_commander_to_command_zone(&mut self, card_id: CardId, owner: usize) {
        self.scratch.pending_cost_events.push(GameEvent::CommanderPutIntoCommandZone { card_id, owner });
    }

    /// CR 603.10 — another trigger still on the stack reads `id`'s
    /// leaves-the-battlefield snapshot, as its source or its dead subject
    /// (Grakmaw's own death trigger beside Cleopatra's Betrayal over the
    /// same death): the first to resolve must not tear it down.
    pub(crate) fn lki_still_named(&self, id: CardId) -> bool {
        self.stack.iter().any(|si| match si {
            StackItem::Trigger { source, trigger_source, .. } => {
                *source == id
                    || matches!(trigger_source,
                        Some(crate::game::effects::EntityRef::Card(c) | crate::game::effects::EntityRef::Permanent(c))
                            if *c == id)
            }
            _ => false,
        })
    }

    pub fn check_state_based_actions(&mut self) -> Vec<GameEvent> {
        let mut events = vec![];
        self.check_state_based_actions_into(&mut events);
        events
    }

    /// The sweep proper. Appends to `events`; never reads it, so a caller may
    /// pass a buffer that already holds this action's earlier events.
    pub fn check_state_based_actions_into(&mut self, events: &mut Vec<GameEvent>) {
        // CR 702.145c — "any time": daybound came back, or came to a player at night.
        if self.day_night.is_some() {
            self.settle_day_and_night(events);
        }
        self.check_state_based_actions_inner(events, false);
        self.forget_deathtouch();
        // Mystic Reflection copies one simultaneous batch: the sweep after it
        // closes it, and a turn's end drops an unused one.
        if self.next_entries_copy.as_ref().is_some_and(|n| n.applied || n.turn != self.turn_number) {
            self.next_entries_copy = None;
        }
        // A card put into a covered graveyard since the grant resolved is
        // castable before anyone gets priority.
        if !self.turn.graveyard_cast_eot.is_empty() {
            self.stamp_graveyard_cast_grants();
        }
        if self.pending_decision.is_some() {
            self.resume_past_departed_asker(events);
        }
        // A prompting seat's held death trigger from a resolution that did
        // not end in `resolve_top_of_stack` (a mana ability, a cost) is asked
        // before anyone gets priority (CR 117.5).
        if self.triggers_held() && self.pending_decision.is_none() && self.resolution_depth == 0 {
            self.flush_held_triggers();
        }
        if self.scratch.held_trigger_order.is_some() {
            self.pose_held_trigger_order();
        }
    }

    /// CR 702.16n — `aura` stays on `host` whatever `host` is protected from: a Spectra Ward there says so, or it does
    /// itself.
    fn spared_by_its_ward(&self, aura: &crate::card::CardInstance, host: CardId) -> bool {
        aura.definition.equipped_bonus.as_ref().is_some_and(|b| b.protection_keeps_self)
            || self.battlefield.iter().any(|a| {
                a.attached_to == Some(host)
                    && a.definition.equipped_bonus.as_ref().is_some_and(|b| {
                        b.protection_keeps_auras || (b.protection_keeps_yours && a.controller == aura.controller)
                    })
            })
    }

    /// CR 704.5h — deathtouch damage counts "since the last time state-based actions were checked": what lived through
    /// this check, indestructible, lives when its Darksteel Plate moves on.
    fn forget_deathtouch(&mut self) {
        let dealt = match self.battlefield.sba_fold() {
            Some(packed) => packed & (1 << SBA_DEATHTOUCHED) != 0,
            None => self.battlefield.iter().any(|c| c.dealt_deathtouch_damage),
        };
        if !dealt || self.pending_decision.is_some() {
            return;
        }
        let ids: Vec<CardId> = self.battlefield.iter().filter(|c| c.dealt_deathtouch_damage).map(|c| c.id).collect();
        for id in ids {
            if let Some(c) = self.battlefield_find_mut(id) {
                c.dealt_deathtouch_damage = false;
            }
        }
    }

    /// The sweep an effect runs part-way through its own resolution so a later
    /// step can read the result ("sacrifice, then return a card put into a
    /// graveyard this way"). CR 704.3 checks state-based actions only when a
    /// player would receive priority, so the CR 903.9a commander return waits
    /// for the real sweep after the resolution: Danse Macabre can reanimate a
    /// commander it made someone sacrifice.
    ///
    /// CR 704.4 — in truth nothing is checked until the resolution is over (a
    /// Tarmogoyf survives the Bolt that is about to be the first instant in a
    /// graveyard). A Commander game waits; a duel keeps the sweep its nets
    /// were trained under.
    pub(crate) fn check_state_based_actions_mid_resolution(&mut self, events: &mut Vec<GameEvent>) {
        if self.resolution_depth > 0 && self.commander_game() {
            return;
        }
        // More of the same damage event is coming (`damage_run.rs`).
        if self.scratch.damage_run {
            return;
        }
        self.check_state_based_actions_inner(events, true);
    }

    /// CR 704.3 — "whenever a player would receive priority, the game checks
    /// for any of the listed conditions … then the check is repeated". Repeats
    /// (bounded) while a pass emitted an event, so a death caused by a death
    /// (a 0/0 left when its lords died to Biomass Mutation) happens before
    /// anyone acts. A quiet board takes one pass.
    fn check_state_based_actions_inner(&mut self, events: &mut Vec<GameEvent>, mid_resolution: bool) {
        const REPEAT_CAP: usize = 16;
        for _ in 0..REPEAT_CAP {
            let before = events.len();
            let silent = self.check_state_based_actions_pass(events, mid_resolution);
            if mid_resolution || (events.len() == before && !silent) || self.game_over.is_some() {
                break;
            }
        }
    }

    /// One pass; `true` when an action that emits no event was performed
    /// (CR 704.5d's token removal), which still repeats the check (CR 704.3).
    fn check_state_based_actions_pass(&mut self, events: &mut Vec<GameEvent>, mid_resolution: bool) -> bool {
        if sba_census::on() {
            self.sba_census_tick();
        }
        // CR 704.3 — the loss checks at the end read "can't lose" as the pass
        // found it: a protector destroyed below still covers its seat here.
        let cover = if mid_resolution { Default::default() } else { self.loss_cover_at_pass_start() };

        // A challenge deck's seat has no life of its own (`challenge.rs`).
        if self.challenge.is_some() {
            self.settle_challenge(events);
        }
        // CR 904.10 — a face-up non-ongoing scheme is abandoned once no scheme
        // trigger is left on the stack.
        self.sweep_finished_schemes();
        // CR 704.6f — a face-up phenomenon whose encounter trigger has left the
        // stack makes its controller planeswalk.
        events.extend(self.sweep_finished_phenomena());
        // CR 903.9a — a commander that reached a graveyard or exile may go
        // to the command zone. Checked first, so a commander that dies in
        // this sweep sits in the graveyard until the next one, as the rule
        // has it ("put into that zone since the last time state-based
        // actions were checked").
        // Nor while a resolution waits on a pending answer: no player
        // receives priority until it finishes (CR 704.3).
        if !mid_resolution
            && self.pending_decision.is_none()
            && self.players.iter().any(|p| !p.commanders.is_empty())
        {
            self.commander_zone_return_sba();
        }
        if !self.attacking.is_empty() || !self.block_map.is_empty() {
            self.remove_noncreature_combatants();
        }

        // One pass answering "which of the rare SBAs can fire on this board".
        // Retaken below wherever the sweep can change the answer (a flip swaps
        // a definition; Persist/Undying puts a permanent back).
        let mut scan = self.sba_board_scan();
        let mut flipped = false;

        // CR 613 layer 6 — "[filter] have '[static]'" grants, brought in line
        // before anything below reads a definition's statics.
        if (scan.static_grant || self.static_grants_live) && self.sync_granted_statics() {
            scan = self.sba_board_scan();
        }

        if scan.static_grant || self.graveyards_muted {
            self.sync_graveyard_mute();
        }

        // CR 613.1f — Pin Collection's host, Clandestine Chameleon.
        if !self.sticker_sheets.is_empty() {
            self.sync_borrowed_stickers();
        }

        // CR 613.1b — "You control enchanted creature" (Control Magic).
        if scan.static_grant || self.temporary_control.iter().any(|tc| tc.by_static) {
            self.sync_enchanted_control();
        }

        // CR 613 layer 1 — Volrath's Shapeshifter. Moved *under* the scan and
        // gated on it: the sync's own `filter` was a second whole-battlefield
        // walk on every sweep, asking a question this scan already reads off
        // the same definitions. It rewrites definitions, so the scan is retaken
        // when it actually does — the same shape the flip legs below use.
        if (scan.shapeshifter || self.temporary_copies.iter().any(|tc| tc.shapeshifter))
            && self.sync_graveyard_shapeshifters()
        {
            scan = self.sba_board_scan();
        }

        // CR 704.5u / 702.158c — sector designations. Same device: the scan
        // carries this function's own bail condition, so an ordinary board no
        // longer pays a third whole-battlefield walk (with a keyword scan per
        // permanent) per sweep. Under the shapeshifter sync, so a copied
        // Space Sculptor is read from the layer-1 definition.
        if scan.sculptor || scan.sector_set {
            self.assign_sectors();
        }

        // CR 603.8 — state-triggered flip (Student of Elements: "When this
        // creature has flying, flip it"). Cheap guard so the common board pays
        // nothing; only compute the layer view when an unflipped state-flip
        // card is present, then flip any whose *computed* keywords now satisfy
        // the condition. Flipping clears the condition, so it fires once.
        if scan.flip_keyword {
            let computed = self.compute_battlefield();
            let to_flip: Vec<CardId> = self
                .battlefield
                .iter()
                .filter_map(|c| {
                    let kw = c.definition.flip_when_has_keyword.as_ref()?;
                    let has = computed.iter().find(|p| p.id == c.id)?.keywords().contains(kw);
                    (has && !c.flipped).then_some(c.id)
                })
                .collect();
            for id in to_flip {
                self.flip_permanent(id, events);
                flipped = true;
            }
        }

        // CR 603.8 — state-triggered flip on a board predicate (Rune-Tail's
        // "when you have 30 or more life"). Same once-only shape as the
        // keyword variant above.
        if scan.flip_predicate {
            let flip_when: Vec<(CardId, usize)> = self
                .battlefield
                .iter()
                .filter(|c| c.definition.flip_when_predicate.is_some() && !c.flipped)
                .map(|c| (c.id, c.controller))
                .collect();
            for (id, ctrl) in flip_when {
                let Some(pred) =
                    self.battlefield_find(id).and_then(|c| c.definition.flip_when_predicate.clone())
                else {
                    continue;
                };
                let ctx = crate::game::effects::EffectContext::for_ability(id, ctrl, None);
                if self.evaluate_predicate(&pred, &ctx) {
                    self.flip_permanent(id, events);
                    flipped = true;
                }
            }
        }

        // A flip swaps the permanent's definition, so every flag below is
        // re-read from the post-flip board.
        if flipped {
            scan = self.sba_board_scan();
        }

        // CR 603.8 — the general state trigger: "When [condition], [effect]."
        // Latched per permanent so it goes on the stack once while the
        // condition holds; re-armed once it's false with none waiting, and
        // as one is countered (`rearm_state_triggers`).
        let state_triggers: Vec<(CardId, usize)> = if scan.state_trigger {
            self.battlefield
                .iter()
                .filter(|c| c.definition.state_trigger.is_some() && !self.lost_all_abilities(c.id))
                .map(|c| (c.id, c.controller))
                .collect()
        } else {
            Vec::new()
        };
        // Aretopolis: a face-up plane's, from the command zone.
        let on_planes: Vec<(CardId, usize)> = self
            .command_zone_sources()
            .filter(|c| c.definition.state_trigger.is_some())
            .map(|c| (c.id, c.controller))
            .collect();
        for (id, ctrl) in state_triggers.into_iter().chain(on_planes) {
            let Some(st) = self
                .battlefield_find(id)
                .or_else(|| self.command_card(id))
                .and_then(|c| c.definition.state_trigger.clone())
            else {
                continue;
            };
            let ctx = crate::game::effects::EffectContext::for_ability(id, ctrl, None);
            if !self.evaluate_predicate(&st.condition, &ctx) {
                if self.state_trigger_armed.contains(&id) && !self.state_trigger_waits(id, &st.effect) {
                    self.state_trigger_armed.remove(&id);
                }
                continue;
            }
            if self.state_trigger_armed.insert(id) {
                // CR 603.3d — a prompting controller names the targets.
                if self.trigger_asks_targets(ctrl, &st.effect) {
                    self.queue_trigger_asking(crate::game::types::PendingTriggerPush {
                                source: id,
                                controller: ctrl,
                                effect: st.effect,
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
                    continue;
                }
                let target = self.auto_target_for_trigger_xc(&st.effect, ctrl, &[id], 0, 0, id);
                self.push_trigger_announced(
                    crate::game::types::TriggerPush::new(id, ctrl, st.effect)
                        .target(target)
                        .build(),
                );
            }
        }

        // CR 603.8 — "when a player other than its owner controls it" state
        // trigger (Bronze Bombshell): that player sacrifices it, then it deals
        // N damage to them. Latched in `steal_penalty_armed` so it fires once
        // per control change; the latch clears when control returns to owner.
        let steal_penalties: Vec<(CardId, usize, u32)> = if scan.steal_penalty {
            self.battlefield
                .iter()
                .filter_map(|c| {
                    let dmg = c.definition.sacrifice_and_burn_when_stolen?;
                    (c.controller != c.owner && !self.lost_all_abilities(c.id)).then_some((c.id, c.controller, dmg))
                })
                .collect()
        } else {
            Vec::new()
        };
        // Only an *armed* id can be disarmed, so walk the latch set rather
        // than the whole battlefield — the old loop allocated a Vec of every
        // id and did an O(n) `battlefield_find` per id to reach a `remove`
        // that is a no-op on the empty set every ordinary board carries.
        if !self.steal_penalty_armed.is_empty() {
            let disarm: Vec<CardId> = self
                .steal_penalty_armed
                .iter()
                .copied()
                .filter(|&id| {
                    self.battlefield_find(id).is_some_and(|c| c.controller == c.owner)
                })
                .collect();
            for id in disarm {
                self.steal_penalty_armed.remove(&id);
            }
        }
        for (id, thief, dmg) in steal_penalties {
            if self.steal_penalty_armed.insert(id) {
                self.push_pending_trigger(
                    crate::game::types::PendingTriggerPush {
                        from_mana_ability: false,
                        x_value: 0,
                        converged_value: 0,
                        mana_spent: 0,
                    actor: None,
                        source: id,
                        controller: thief,
                        effect: Effect::Seq(vec![
                            Effect::SacrificeSource,
                            // "If the player does."
                            Effect::If {
                                cond: crate::effect::Predicate::PlayerSacrificedThisResolution(crate::effect::PlayerRef::You),
                                then: Box::new(Effect::DealDamage {
                                    to: crate::effect::Selector::Player(crate::effect::PlayerRef::You),
                                    amount: crate::card::Value::Const(dmg as i32),
                                }),
                                else_: Box::new(Effect::Noop),
                            },
                        ]),
                        subject: None,
                        event_amount: 0,
                        mode: None,
                        intervening_if: None,
                    },
                    None,
                );
            }
        }

        // CR 611.2c — "for as long as this artifact remains tapped" (Vedalken
        // Shackles) / "for as long as that Aura is attached to it" (Eriette)
        // steals end the moment the source stops meeting the clause.
        if self
            .temporary_control
            .iter()
            .any(|tc| {
                tc.while_source_tapped
                    || tc.while_source_attached
                    || tc.while_you_control_source
                    || tc.while_counter.is_some()
                    || tc.while_matches.is_some()
                    || tc.while_monarch.is_some()
            })
        {
            let all = std::mem::take(&mut self.temporary_control);
            let mut ended = Vec::with_capacity(all.len());
            for tc in &all {
                // CR 702.26f — phased out, it ends what tracks it, not what tracks its thief.
                let away = self.phased_out.iter().any(|c| c.id == tc.card);
                let holds = (!tc.while_source_tapped
                    || tc.source.and_then(|s| self.battlefield_find(s)).is_some_and(|c| c.tapped))
                    && (!tc.while_source_attached
                        || tc.source.and_then(|s| self.battlefield_find(s)).is_some_and(|c| {
                            c.attached_to == Some(tc.card)
                        }))
                    && (!tc.while_you_control_source
                        || tc.source.and_then(|s| self.battlefield_find(s)).is_some_and(|src| {
                            away || self.battlefield_find(tc.card).is_some_and(|c| c.controller == src.controller)
                        }))
                    && tc.while_counter.is_none_or(|k| {
                        self.battlefield_find(tc.card).is_some_and(|c| c.counter_count(k) > 0)
                    })
                    && tc.while_monarch.is_none_or(|seat| self.monarch == Some(seat))
                    && tc.while_matches.as_ref().is_none_or(|filter| {
                        self.battlefield_find(tc.card).is_some_and(|c| {
                            self.evaluate_requirement_static(
                                filter,
                                &crate::game::Target::Permanent(tc.card),
                                c.controller,
                                tc.source,
                            )
                        })
                    });
                ended.push(!holds);
            }
            self.temporary_control = self.settle_temporary_control(all, &ended);
        }

        // Same clause on the continuous-effect side (Hisoka's Guard's shroud
        // grant): drop it once the granting source is untapped or gone.
        if self
            .continuous_effects
            .iter()
            .any(|e| e.duration == crate::game::layers::EffectDuration::WhileSourceTapped)
        {
            let still_tapped: crate::fxhash::HashSet<CardId> =
                self.battlefield.iter().filter(|c| c.tapped).map(|c| c.id).collect();
            self.continuous_effects.retain(|e| {
                e.duration != crate::game::layers::EffectDuration::WhileSourceTapped
                    || still_tapped.contains(&e.source)
            });
        }
        // CR 611.2c — "for as long as it has a [kind] counter on it" / "as
        // long as it remains tapped": kept while every affected permanent
        // still carries one / is still tapped.
        if self.continuous_effects.iter().any(|e| {
            matches!(
                e.duration,
                crate::game::layers::EffectDuration::WhileHasCounter(_)
                    | crate::game::layers::EffectDuration::WhileHasKeywordCounter(_)
                    | crate::game::layers::EffectDuration::WhileTapped
            )
        }) {
            let holds = |g: &Self, e: &crate::game::layers::ContinuousEffect| {
                use crate::game::layers::EffectDuration as D;
                let has = |c: &crate::card::CardInstance| match e.duration {
                    D::WhileHasCounter(kind) => c.counter_count(kind) > 0,
                    D::WhileHasKeywordCounter(kind) => c.keyword_counters.get(&kind.keyword()).copied().unwrap_or(0) > 0,
                    D::WhileTapped => c.tapped,
                    _ => true,
                };
                if !matches!(e.duration, D::WhileHasCounter(_) | D::WhileHasKeywordCounter(_) | D::WhileTapped) {
                    return true;
                }
                match &e.affected {
                    crate::game::layers::AffectedPermanents::Specific(ids) => {
                        ids.iter().all(|id| g.battlefield_find(*id).is_some_and(has))
                    }
                    _ => true,
                }
            };
            let keep: Vec<bool> = self.continuous_effects.iter().map(|e| holds(self, e)).collect();
            if keep.iter().any(|k| !k) {
                let mut it = keep.into_iter();
                self.continuous_effects.retain(|_| it.next().unwrap_or(true));
            }
        }
        // A granted trigger under any of the three source clauses ends the
        // same way (no catalog grant carries one yet; the arm accepts them).
        if !self.granted_triggers_timed.is_empty() {
            use crate::game::layers::EffectDuration as D;
            let sources: Vec<(CardId, bool, bool)> =
                self.battlefield.iter().map(|c| (c.id, c.tapped, c.attached_to.is_some())).collect();
            let find = |id: CardId| sources.iter().find(|s| s.0 == id);
            self.expire_granted_triggers(|g| match g.expiry {
                D::WhileSourceTapped => !find(g.source).is_some_and(|s| s.1),
                D::WhileSourceAttached => !find(g.source).is_some_and(|s| s.2),
                D::WhileSourceOnBattlefield => find(g.source).is_none(),
                _ => false,
            });
        }

        // And the same for `WhileSourceOnBattlefield` — an effect a resolution
        // installed for as long as its source is out (Tishana's Tidebinder).
        // A *static* ability with the same clause needs no sweep: it is
        // re-gathered every pass and vanishes with the card.
        if self
            .continuous_effects
            .iter()
            .any(|e| e.duration == crate::game::layers::EffectDuration::WhileSourceOnBattlefield)
        {
            let on_bf: crate::fxhash::HashSet<CardId> =
                self.battlefield.iter().map(|c| c.id).collect();
            self.continuous_effects.retain(|e| {
                e.duration != crate::game::layers::EffectDuration::WhileSourceOnBattlefield
                    || on_bf.contains(&e.source)
            });
        }

        // CR 611.2b — "for as long as you control" ends with the control too.
        if self
            .continuous_effects
            .iter()
            .any(|e| matches!(e.duration, crate::game::layers::EffectDuration::WhileSourceControlledBy { .. }))
        {
            let held = |g: &Self, e: &crate::game::layers::ContinuousEffect| match e.duration {
                crate::game::layers::EffectDuration::WhileSourceControlledBy { player } => {
                    g.battlefield_find(e.source).is_some_and(|c| c.controller == player)
                }
                _ => true,
            };
            let keep: Vec<bool> = self.continuous_effects.iter().map(|e| held(self, e)).collect();
            if keep.iter().any(|k| !k) {
                let mut it = keep.into_iter();
                self.continuous_effects.retain(|_| it.next().unwrap_or(true));
            }
        }

        // The activated-ability grants of the same clause (Kitesail Larcenist).
        if !self.grants_while_source.is_empty()
            && self.grants_while_source.iter().any(|(_, s, _)| self.battlefield_find(*s).is_none())
        {
            let (ended, kept): (Vec<_>, Vec<_>) = std::mem::take(&mut self.grants_while_source)
                .into_iter()
                .partition(|(_, s, _)| self.battlefield_find(*s).is_none());
            self.grants_while_source = kept;
            for (perm, _, ability) in ended {
                self.drop_activated_grant(perm, &ability);
            }
        }

        // The continuous-effect side of the same clause: an effect installed
        // `WhileSourceAttached` lapses once its source stops being attached.
        if self
            .continuous_effects
            .iter()
            .any(|e| e.duration == crate::game::layers::EffectDuration::WhileSourceAttached)
        {
            let attached: crate::fxhash::HashSet<CardId> = self
                .battlefield
                .iter()
                .filter(|c| c.attached_to.is_some())
                .map(|c| c.id)
                .collect();
            self.continuous_effects.retain(|e| {
                e.duration != crate::game::layers::EffectDuration::WhileSourceAttached
                    || attached.contains(&e.source)
            });
        }
        // CR 611.2c — "for as long as this remains attached to it"
        // (Assimilation Aegis): the copy ends the moment the Equipment
        // unattaches or leaves.
        // CR 611.2b — "for as long as that creature remains tapped" (Zygon
        // Infiltrator): `WhileSourceTapped` on a copy watches the copied one.
        if self.temporary_copies.iter().any(|tc| {
            matches!(tc.duration, crate::effect::Duration::WhileSourceAttached | crate::effect::Duration::WhileSourceTapped)
        }) {
            let lapsed: Vec<(CardId, Option<CardId>)> = self
                .temporary_copies
                .iter()
                .filter(|tc| match tc.duration {
                    crate::effect::Duration::WhileSourceAttached => !tc.source.is_some_and(|s| {
                        self.battlefield_find(s).is_some_and(|e| e.attached_to == Some(tc.card))
                    }),
                    crate::effect::Duration::WhileSourceTapped => {
                        !tc.source.is_some_and(|s| self.battlefield_find(s).is_some_and(|e| e.tapped))
                    }
                    _ => false,
                })
                .map(|tc| (tc.card, tc.source))
                .collect();
            // A reverted copy swaps the definition back, so re-read the flags.
            if !lapsed.is_empty() {
                use crate::effect::Duration::{WhileSourceAttached, WhileSourceTapped};
                self.revert_temporary_copies_where(|tc| {
                    matches!(tc.duration, WhileSourceAttached | WhileSourceTapped) && lapsed.contains(&(tc.card, tc.source))
                });
                scan = self.sba_board_scan();
            }
        }

        // CR 603.8 state trigger — "When you control no other [filter],
        // sacrifice this permanent" (Synod Centurion). Latched in
        // `no_other_sacrifice_armed` so it queues once while the condition
        // holds; the latch clears as soon as a match is back.
        let no_other: Vec<(CardId, usize, crate::card::SelectionRequirement)> = if scan.no_other {
            self.battlefield
                .iter()
                .filter_map(|c| {
                    let f = c.definition.sacrifice_when_you_control_no_other.clone()?;
                    (!self.lost_all_abilities(c.id)).then_some((c.id, c.controller, f))
                })
                .collect()
        } else {
            Vec::new()
        };
        for (id, seat, filter) in no_other {
            let alone = !self.battlefield.iter().any(|o| {
                o.id != id
                    && o.controller == seat
                    && self.evaluate_requirement_static(
                        &filter,
                        &crate::game::types::Target::Permanent(o.id),
                        seat,
                        Some(id),
                    )
            });
            if !alone {
                if self.no_other_sacrifice_armed.contains(&id) && !self.state_trigger_waits(id, &Effect::SacrificeSource) {
                    self.no_other_sacrifice_armed.remove(&id);
                }
            } else if self.no_other_sacrifice_armed.insert(id) {
                self.push_pending_trigger(
                    crate::game::types::PendingTriggerPush {
                        from_mana_ability: false,
                        x_value: 0,
                        converged_value: 0,
                        mana_spent: 0,
                    actor: None,
                        source: id,
                        controller: seat,
                        effect: Effect::SacrificeSource,
                        subject: None,
                        event_amount: 0,
                        mode: None,
                        intervening_if: None,
                    },
                    None,
                );
            }
        }

        // CR 704.8 — a permanent leaving during this sweep reports LKI from
        // before the sweep. Snapshot ±1/±1 counts ahead of the 122.3
        // annihilation so Persist/Undying read the pre-sweep pile (a Young
        // Wolf with a +1/+1 counter that takes three -1/-1 counters dies for
        // good). Holds only cards *printing* one of the keywords; a granted
        // one (`has_death_return_keyword`) reads the current pile.
        let pre_sba_pm_counters: crate::fxhash::HashMap<CardId, (u32, u32)> =
            if scan.persist_undying {
                self.battlefield
                    .iter()
                    .filter(|c| {
                        c.definition.keywords.has_kw(&Keyword::Persist)
                            || c.definition.keywords.has_kw(&Keyword::Undying)
                    })
                    .map(|c| {
                        (
                            c.id,
                            (
                                c.counter_count(crate::card::CounterType::MinusOneMinusOne),
                                c.counter_count(crate::card::CounterType::PlusOnePlusOne),
                            ),
                        )
                    })
                    .collect()
            } else {
                crate::fxhash::HashMap::default()
            };

        // +1/+1 and -1/-1 counters cancel each other out (CR 122.3 — the
        // SBA removes `N` of each kind, where `N` is the smaller count).
        // The `&mut` walk unshares the zone, so skip it unless a permanent
        // actually holds both kinds.
        if scan.pm_both {
            // CR 704.3 / 704.8 — one that dies in this same sweep keeps both piles,
            // for its last known information (Grakmaw).
            let dying: Vec<CardId> = self
                .battlefield
                .iter()
                .filter(|c| {
                    c.counter_count(crate::card::CounterType::PlusOnePlusOne) > 0
                        && c.counter_count(crate::card::CounterType::MinusOneMinusOne) > 0
                        && self.computed_is_creature(c)
                        && self.effective_toughness_on(c) <= 0
                })
                .map(|c| c.id)
                .collect();
            for card in self.battlefield.iter_mut() {
                if dying.contains(&card.id) {
                    continue;
                }
                let plus = card
                    .counters
                    .get(&crate::card::CounterType::PlusOnePlusOne)
                    .copied()
                    .unwrap_or(0);
                let minus = card
                    .counters
                    .get(&crate::card::CounterType::MinusOneMinusOne)
                    .copied()
                    .unwrap_or(0);
                if plus > 0 && minus > 0 {
                    let cancel = plus.min(minus);
                    card.counters.insert(crate::card::CounterType::PlusOnePlusOne, plus - cancel);
                    card.counters
                        .insert(crate::card::CounterType::MinusOneMinusOne, minus - cancel);
                }
            }
        }

        // CR 122.4 — "An effect can set the maximum number of counters of a
        // kind that a permanent can have." If a permanent has more than its
        // printed cap, the SBA prunes the excess down to the cap. Uses the
        // new `CardDefinition.max_counters_of_kind: Option<(CounterType,
        // u32)>` field — None ⇒ no cap, the default.
        if scan.max_counters {
            for card in self.battlefield.iter_mut() {
                if let Some((kind, max)) = card.definition.max_counters_of_kind {
                    let current = card.counters.get(&kind).copied().unwrap_or(0);
                    if current > max {
                        // Through the accessor so a cap of 0 drops the entry
                        // rather than storing a zero (CR 122.1).
                        card.remove_counters(kind, current - max);
                        let count = current - max;
                        self.scratch.pending_cost_events.push(GameEvent::CounterRemoved { card_id: card.id, counter_type: kind, count });
                    }
                }
            }
        }

        // Legend rule (CR 704.5j): if two+ legendaries with the same name
        // share a controller, that player chooses one to keep; the rest go to
        // their owners' graveyards. We group tied permanents, then consult the
        // controller's decider per group (AutoDecider keeps the newest).
        let legend_groups = {
            // Insertion-ordered association list, not a `HashMap`: a board
            // has one to four legendaries, so a linear scan beats hashing a
            // name, and it is deterministic by construction. Name clones
            // happen at emission, since almost every group is a singleton.
            let mut groups: LegendGroups<'_> = SmallVec::new();
            // CR 704.5j reads *current* supertypes, so a continuous grant of
            // the Legendary supertype (Leyline of Singularity, the Ring's
            // emblem) counts. Only pay for the layer computation when such a
            // grant is live; otherwise the printed supertype is authoritative.
            let supertype_grant_active = scan.supertype_grant;
            let is_legendary = |c: &CardInstance| -> bool {
                if supertype_grant_active {
                    // Gained or lost ("except it isn't legendary", put on by an effect).
                    self.is_legendary_here(c)
                } else {
                    c.definition.supertypes.contains(&Supertype::Legendary)
                }
            };
            // CR 704.5j — Mirror Gallery turns the legend rule off entirely;
            // Mirror Box / Sakashima only for their controller's permanents,
            // Sliver Gravemother for matching ones. Only this SBA is off. The
            // bit says one is on the board; which and whose is read here.
            let (legend_rule_off, mut exempt_controllers, exempt_matching) = if scan.legend_rule_off {
                use crate::effect::StaticEffect;
                let mut global = false;
                let mut exempt: SmallVec<[usize; 4]> = SmallVec::new();
                let mut matching: SmallVec<[(usize, &crate::card::SelectionRequirement); 2]> =
                    SmallVec::new();
                for c in self.battlefield.iter() {
                    for sa in self.live_statics(c) {
                        // "If you control exactly two …" gates it (Syr Joshua
                        // and Syr Saxon).
                        let Some(effect) = self.active_static(&sa.effect, c) else { continue };
                        match effect {
                            StaticEffect::LegendRuleDoesntApply => global = true,
                            StaticEffect::LegendRuleDoesntApplyToYourPermanents
                                if !exempt.contains(&c.controller) =>
                            {
                                exempt.push(c.controller)
                            }
                            StaticEffect::LegendRuleDoesntApplyToYourMatching(f) => {
                                matching.push((c.controller, f))
                            }
                            _ => {}
                        }
                    }
                }
                (global, exempt, matching)
            } else {
                (false, SmallVec::new(), SmallVec::new())
            };
            for &(seat, turn) in self.legend_rule_off_this_turn.iter() {
                if turn == self.turn_number && !exempt_controllers.contains(&seat) {
                    exempt_controllers.push(seat);
                }
            }
            let mut out = Vec::new();
            // A group needs two members, so a single printed legendary (the
            // common sealed board) can't fire the rule (PERF `(-260)`). A live
            // supertype grant can make anything legendary, so it keeps the
            // full walk.
            // Nor part-way through a resolution (CR 704.3): "create a token that's
            // a copy of [a legend] … it …" has both until it is done.
            if !mid_resolution && !legend_rule_off && (scan.legendary_count >= 2 || supertype_grant_active) {
                // Walk descending by id so each group's vec is newest-first.
                let mut by_id: SmallVec<[&CardInstance; 8]> = self
                    .battlefield
                    .iter()
                    .filter(|c| is_legendary(c))
                    // Aeve — "isn't legendary if it's a token".
                    .filter(|c| !(c.is_token && c.definition.nonlegendary_as_token))
                    .filter(|c| {
                        !exempt_matching.iter().any(|&(p, f)| {
                            p == c.controller && self.evaluate_requirement_static_on(f, c, p, None)
                        })
                    })
                    .collect();
                by_id.sort_by_key(|b| std::cmp::Reverse(b.id));
                for &c in &by_id {
                    let name: &str = c.definition.name;
                    match groups.iter_mut().find(|(p, n, _)| *p == c.controller && *n == name)
                    {
                        Some((.., dups)) => dups.push(c.id),
                        None => {
                            let mut dups = SmallVec::new();
                            dups.push(c.id);
                            groups.push((c.controller, name, dups));
                        }
                    }
                }
                // CR 704.5j exception — a same-name group of exactly two whose
                // members all carry `legend_pair_exempt` (Brothers Yamazaki) is
                // skipped: the legend rule doesn't apply to them.
                let pair_exempt = |dups: &[CardId]| -> bool {
                    dups.len() == 2
                        // "On the battlefield": a third under another player breaks the pair.
                        && self.battlefield.iter().filter(|c| {
                            self.battlefield_find(dups[0]).is_some_and(|d| d.definition.name == c.definition.name)
                        }).count() == 2
                        && dups.iter().all(|id| {
                            self.battlefield_find(*id)
                                .is_some_and(|c| c.definition.legend_pair_exempt && !self.lost_all_abilities(*id))
                        })
                };
                for (player, name, dups) in groups {
                    if dups.len() > 1
                        && !pair_exempt(&dups)
                        && !exempt_controllers.contains(&player)
                    {
                        out.push((
                            player,
                            name.to_string(),
                            dups.into_iter()
                                .map(|id| (id, name.to_string()))
                                .collect::<Vec<_>>(),
                        ));
                    }
                }
            }
            out
        };
        let legend_victims: Vec<CardId> = {
            let mut victims = Vec::new();
            for (player, name, duplicates) in legend_groups {
                // The controller chooses which to keep. A prompting controller
                // answers once the action settles (`legend_rule.rs`; the group
                // stays until then); headless, keep the copy with the most
                // board state (`legend_keep_default`). Scripted deciders steer.
                if self.seat_suspends(player) {
                    self.defer_legend_choice(player, name, duplicates);
                    continue;
                }
                let kept = match self.decider.kind() {
                    crate::decision::DeciderKind::Auto => self.legend_keep_default(&duplicates),
                    _ => match self.decider.decide(&crate::decision::Decision::ChooseLegendToKeep {
                        player,
                        name,
                        duplicates: duplicates.clone(),
                    }) {
                        crate::decision::DecisionAnswer::KeptLegend(id)
                            if duplicates.iter().any(|(d, _)| *d == id) =>
                        {
                            id
                        }
                        // Out-of-set / wrong answer → keep newest (highest id).
                        _ => duplicates.iter().map(|(id, _)| *id).max().unwrap_or(CardId(0)),
                    },
                };
                for (id, _) in &duplicates {
                    if *id != kept {
                        victims.push(*id);
                    }
                }
            }
            victims
        };
        self.put_legend_rule_victims(legend_victims, events);

        // World rule (CR 704.5k): if two or more permanents have the World
        // supertype, all except the one with the newest timestamp go to their
        // owners' graveyards; on a timestamp tie ALL of them go. Unlike the
        // legend rule this is global, not per-controller.
        let world_victims = if scan.world && !mid_resolution { self.world_rule_victims() } else { Vec::new() };
        // CR 704.5k — the world rule's victims go to the graveyard like the
        // legend rule's: a creature among them dies (CR 700.4).
        self.put_legend_rule_victims(world_victims, events);

        // Saga rule (CR 715.4 / 704.5s): a Saga whose lore counters have
        // reached its final chapter number is sacrificed — unless one of its
        // chapter abilities is still a trigger on the stack (so the last
        // chapter resolves before the Saga leaves). CR 715.4 has no creature
        // exemption: FIN's "Legendary Enchantment Creature — Saga" back faces
        // survive by exiling and re-entering front face up on their last
        // chapter, which resets the lore count before the SBA can see it.
        let saga_victims: Vec<CardId> = if !scan.saga {
            Vec::new()
        } else {
            self.battlefield
            .iter()
            .filter(|c| {
                let Some(final_ch) = c.definition.saga_chapters.iter().map(|(n, _)| *n).max() else {
                    return false;
                };
                // CR 715.4 — only a Saga "with one or more chapter abilities".
                if !self.saga_has_chapters(c) {
                    return false;
                }
                if c.counter_count(crate::card::CounterType::Lore) < final_ch {
                    return false;
                }
                // Still the source of a chapter ability on the stack?
                !self.stack.iter().any(|item| {
                    matches!(item, StackItem::Trigger { source, .. } if *source == c.id)
                })
            })
            .map(|c| c.id)
            .collect()
        };
        for id in saga_victims {
            if let Some(c) = self.battlefield.find_by_id(id) {
                self.died_card_snapshots.insert(id, self.lki_clone(c));
            }
            let who = self.battlefield.find_by_id(id).map(|c| c.controller).unwrap_or(0);
            // A creature Saga (Summon: Valefor) dies of its last chapter.
            if self.permanent_is_creature(id) {
                events.push(GameEvent::CreatureSacrificed { card_id: id, who });
                events.push(GameEvent::CreatureDied { card_id: id });
                events.push(GameEvent::PermanentSacrificed { card_id: id, who });
                events.append(&mut self.remove_to_graveyard_with_triggers(id));
                continue;
            }
            events.push(GameEvent::PermanentSacrificed { card_id: id, who });
            self.remove_from_battlefield_to_graveyard_raw(id);
        }

        // Collect dead creatures using layer-computed toughness. Behind
        // `death_sweep_scope` because a board where nothing can die is the
        // common case (86.5 % of `fixed` sweeps when measured); a gated-out
        // sweep leaves `computed` and `dead` empty, which is what the layer
        // pass would have answered. `Only` narrows the pass to the cards the
        // scope named — no other card can die. Under `debug_assertions` the
        // whole-board answer is computed and compared (`robustness_grid.sh`).
        let scope = self.death_sweep_scope(&scan);
        let (computed, dead): (Vec<ComputedPermanent>, Vec<CardId>) =
            if matches!(scope, DeathSweep::Skip) {
                (Vec::new(), Vec::new())
            } else {
                let computed = match &scope {
                    DeathSweep::Only(ids) => self.compute_permanents(ids),
                    _ => self.compute_battlefield_creatures(),
                };
                let dead: Vec<CardId> = self
                    .battlefield
                    .iter()
                    .filter(|c| match &scope {
                        DeathSweep::Only(ids) => ids.contains(&c.id),
                        _ => true,
                    })
                    .filter(|c| self.dies_to_sba(c, &computed, &scan))
                    .map(|c| c.id)
                    .collect();
                #[cfg(debug_assertions)]
                if let DeathSweep::Only(ids) = &scope {
                    let all = self.compute_battlefield_creatures();
                    let full: Vec<CardId> = self
                        .battlefield
                        .iter()
                        .filter(|c| self.dies_to_sba(c, &all, &scan))
                        .map(|c| c.id)
                        .collect();
                    debug_assert_eq!(
                        full, dead,
                        "the SBA death scope {ids:?} missed a permanent the whole-board \
                         sweep kills — `card_death_possible` is not a necessary condition",
                    );
                }
                (computed, dead)
            };

        // The gate's audit, run in the sound direction and only where the
        // layer read already happened: every card the full filter kills has to
        // be one the gate's own disjunction would have flagged. The per-card
        // leg is board-independent, so checking it on the boards that do
        // compute audits the boards that don't.
        #[cfg(debug_assertions)]
        for id in &dead {
            let Some(c) = self.battlefield.iter().find(|c| c.id == *id) else { continue };
            debug_assert!(
                scan.lethal_by_power || self.pt_reduction_in_scope() || self.card_death_possible(c),
                "the SBA death gate would have skipped {}, which died",
                c.definition.name,
            );
        }

        // Hushbringer (CR 614): suppress creature-death triggers while a
        // `SuppressCreatureEtbTriggers { also_dies }` static is in play. Read
        // only inside the death loop, so the whole-battlefield scan is gated
        // on there being one — most SBA sweeps kill nothing.
        let dies_suppressed =
            !dead.is_empty() && crate::game::actions::creature_dies_triggers_suppressed(self);

        // Dr. McCoy reads the board before any of the dead leaves.
        let mut dead = dead;
        if dead.len() > 1 {
            let lethal_toughness = |g: &Self, id: CardId| {
                g.battlefield.find_by_id(id).is_some_and(|c| {
                    computed.iter().find(|cp| cp.id == id).map_or_else(|| c.toughness(), |cp| cp.toughness) <= 0
                })
            };
            dead.retain(|&id| lethal_toughness(self, id) || !self.shed_counters_instead_of_destroyed(id, events));
        }
        self.death_governors_last(&mut dead, |&id| Some(id));
        // This sweep is an event of its own (CR 704.3).
        clear_scratch!(self.departed_doublers);
        // CR 603.10a — one of the dead's own targeted trigger dispatches a batch
        // of its own as it is pushed: what died before it stays on record.
        let hold_snapshots = dead.len() > 1 && !self.scratch.death_snapshot_hold;
        if hold_snapshots {
            self.scratch.death_snapshot_hold = true;
        }
        for id in dead {
            // CR 701.15 — regeneration shields replace destruction by
            // *damage* (lethal damage / deathtouch), but never destruction
            // from toughness ≤ 0 (that's a separate SBA, not a "destroy").
            // A surviving shield taps the creature, removes it from combat,
            // and heals marked damage instead of letting it die.
            let dies_by_lethal_toughness = self
                .battlefield
                .find_by_id(id)
                .map(|c| {
                    let ct = computed
                        .iter()
                        .find(|cp| cp.id == id)
                        .map(|cp| cp.toughness)
                        .unwrap_or_else(|| c.toughness());
                    ct <= 0
                })
                .unwrap_or(false);
            let has_regen = self
                .battlefield
                .find_by_id(id)
                .is_some_and(|c| self.has_regeneration(c));
            if has_regen && !dies_by_lethal_toughness {
                self.apply_regeneration(id, events);
                continue;
            }
            if !dies_by_lethal_toughness && self.shed_counters_instead_of_destroyed(id, events) {
                continue;
            }
            if !dies_by_lethal_toughness && self.heal_instead_of_destroyed(id) {
                continue;
            }
            // CR 702.89 — umbra armor replaces destruction (not the
            // toughness-≤-0 SBA, which isn't destruction).
            if !dies_by_lethal_toughness && self.apply_umbra_armor(id, events) {
                continue;
            }

            self.apply_death_toughness_drain(id);
            events.push(GameEvent::CreatureDied { card_id: id });
            // Cache the dying card's snapshot: CR 111.7 removes a token from
            // every zone in this same sweep, so by dispatch the zone lookup
            // returns None. `event_matches_spec` and
            // `evaluate_requirement_static` read it (AnotherOfYours scopes,
            // printed-type filters). Cleared after `dispatch_triggers_for_events`.
            if let Some(c) = self.dying_snapshot(id) {
                self.died_card_snapshots.insert(id, c);
            }
            // Collect Dies triggers and Persist/Undying info before removing from battlefield.
            let (
                mut die_triggers,
                has_persist,
                has_undying,
                minus_count,
                plus_count,
                owner,
                controller_idx,
            ) = self
                .battlefield
                .find_by_id(id)
                .map(|c| {
                    // CR 603.10a — leaves-the-battlefield triggers look back
                    // at the dying card. Only self-fire scopes (SelfSource,
                    // YourControl, AnyPlayer) fire from the card itself;
                    // AnotherOfYours etc. mean "another". Printed Dies
                    // triggers plus timed grants (Rabid Attack, via
                    // `granted_triggers_timed`). CR 113.10b — a creature that
                    // lost all abilities has no printed triggers (Hellcat).
                    let stripped = self.lost_all_abilities(c.id);
                    let triggers: Vec<DeathTrigger> = c
                        .definition
                        .triggered_abilities
                        .iter()
                        .filter(|_| !stripped)
                        .chain(self.granted_triggers(c.id))
                        // PermanentLeavesBattlefield ("when this leaves the
                        // battlefield") fires on any departure, including a
                        // lethal-damage death (Thought-Knot Seer); CreatureDied
                        // is suppressed by Hushbringer-style statics.
                        // CR 603.10a — "when this is put into a graveyard from
                        // the battlefield" on an animated noncreature (Lembas)
                        // is a death too, as on the destroy / sacrifice path.
                        .filter(|t| match t.event.kind {
                            EventKind::CreatureDied | EventKind::PermanentDied | EventKind::CreatureOrArtifactDied => {
                                !dies_suppressed
                            }
                            // Hushbringer hushes a leaving that is a dying (2019-10-04 ruling).
                            EventKind::PermanentLeavesBattlefield => !dies_suppressed || self.graveyard_exiled_for(c),
                            _ => false,
                        })
                        .filter(|t| matches!(
                            t.event.scope,
                            crate::effect::EventScope::SelfSource
                                | crate::effect::EventScope::YourControl
                                | crate::effect::EventScope::AnyPlayer
                                | crate::effect::EventScope::ActivePlayer,
                        ))
                        // Keep the intervening/subject filter so the self-death
                        // funnel below can re-check it against the dying creature
                        // (CR 603.4/603.10a). SelfSource triggers usually carry
                        // no filter; a filtered "this or another [type] you
                        // control dies" (YourControl) must not fire when the
                        // dying source itself fails the filter.
                        .map(|t| {
                            let dies = t.event.kind != EventKind::PermanentLeavesBattlefield;
                            (c.id, t.effect.clone(), c.controller, t.event.filter.clone(), dies)
                        })
                        .collect();
                    let has_persist = self.has_death_return_keyword(c, &Keyword::Persist);
                    let has_undying = self.has_death_return_keyword(c, &Keyword::Undying);
                    // CR 704.8 — read the pre-sweep pile, not the post-122.3 one.
                    let (minus, plus) = pre_sba_pm_counters.get(&c.id).copied().unwrap_or((
                        c.counter_count(crate::card::CounterType::MinusOneMinusOne),
                        c.counter_count(crate::card::CounterType::PlusOnePlusOne),
                    ));
                    (
                        triggers,
                        has_persist,
                        has_undying,
                        minus,
                        plus,
                        c.owner,
                        c.controller,
                    )
                })
                .unwrap_or_default();
            // CR 702.6e — Equipment-granted "dies" triggers (Skullclamp) fire
            // as though printed on the equipped creature, so collect them
            // while it is still attached. Source is the dying creature (or
            // the attachment under `triggers_on_equipment`); the creature is
            // the subject and its controller controls the trigger. Opens on
            // `attachment_in_scope` (`(-318)`'s fold read; PERF `(-319)`).
            if self.attachment_in_scope() {
                let mut riders: Vec<(CardId, usize)> = Vec::new();
                for eq in &self.battlefield {
                    if eq.attached_to != Some(id) {
                        continue;
                    }
                    riders.push((eq.id, eq.controller));
                    let Some(bonus) = self.host_bonus(eq) else { continue };
                    let (src, ctrl) = bonus.trigger_binding((eq.id, eq.controller), (id, controller_idx));
                    for ta in &bonus.triggered_abilities {
                        if hears_its_bearer_die(&ta.event) && !dies_suppressed {
                            die_triggers.push((
                                src,
                                ta.effect.clone(),
                                ctrl,
                                ta.event.filter.clone(),
                                true,
                            ));
                        }
                    }
                }
                // CR 603.10 — the riders at death, as the destroy path records
                // them: the dispatcher's lethal-damage walk reads an
                // Equipment's "whenever equipped creature is dealt damage"
                // off this (Blazing Sunsteel).
                if !riders.is_empty() {
                    let seen = self.auras_at_death.entry(id).or_default();
                    for r in riders {
                        if !seen.contains(&r) {
                            seen.push(r);
                        }
                    }
                }
            }
            if !dies_suppressed {
                self.push_soulbond_death_triggers(id, controller_idx, &mut die_triggers);
            }
            // The died-creature tally (Essenceknit Scholar, the Zubera
            // cycle) is read off the dying creature now and applied once the
            // removal shows it really died.
            let tally = (controller_idx < self.players.len())
                .then(|| self.creature_death_tally(id))
                .flatten();
            // CR 603.10 — stash an LKI snapshot before the creature leaves
            // so a "deals damage / makes tokens equal to its power" dies
            // body reads its counter-boosted P/T (Goldvein Hydra). Removed
            // when the trigger resolves (`resolve_top_of_stack`).
            if !die_triggers.is_empty()
                && let Some(c) = self.battlefield.find_by_id(id)
            {
                self.leaves_bf_lki.insert(id, self.lki_clone(c));
            }
            let was_land = self
                .battlefield
                .find_by_id(id)
                .is_some_and(|c| c.definition.is_land());
            self.remove_from_battlefield_to_graveyard_raw(id);
            // CR 700.4 / 614.1a — a death replaced away from the graveyard
            // (Kalitas, Rayami, Ravenloft Adventurer, Rest in Peace) never
            // happened: no tally, and only "leaves the battlefield" triggers.
            let replaced = self.death_was_replaced(id);
            if replaced {
                die_triggers.retain(|t| !t.4);
            } else if let Some(t) = tally {
                self.apply_creature_death_tally(controller_idx, t);
            }
            // CR 700 — emit the graveyard-arrival event (only when the card
            // actually landed there; Finality / RIP redirects don't count).
            // Emrakul-style "put into a graveyard from anywhere" triggers
            // listen for this.
            if self.players[owner].graveyard.iter().any(|c| c.id == id) {
                events.push(GameEvent::CardPutIntoGraveyard {
                    player: owner,
                    card_id: id,
                    is_land: was_land,
                });
            }
            // Push Dies triggers to the stack for resolution.
            // CR 603.10a — a self-death "this or another creature you control
            // dies" trigger (YourControl scope) reads the dying creature's own
            // mana value through the event amount, so an event-amount-relative
            // target filter (`ManaValueLessThanEventAmount` — Jackdaw Savior)
            // can find a legal target during enumeration and at resolution.
            let died_ev_amount =
                self.event_amount_for(&GameEvent::CreatureDied { card_id: id });
            self.trigger_event_amount_scratch = died_ev_amount;
            for (source, effect, controller, filter, _) in die_triggers {
                // CR 603.4/603.10a — a filtered self-death trigger ("this or
                // another [type] you control dies") checks its intervening
                // filter against the dying creature, bound as TriggerSource via
                // the cached death snapshot, before firing.
                if let Some(pred) = &filter {
                    let mut ctx = crate::game::effects::EffectContext::for_trigger(
                        source, controller, None, 0,
                    );
                    ctx.trigger_source = crate::game::effects::event_subject(
                        &GameEvent::CreatureDied { card_id: id },
                        &EventKind::CreatureDied,
                    );
                    ctx.event_amount = died_ev_amount;
                    if !self.evaluate_predicate(pred, &ctx) {
                        continue;
                    }
                }
                // Drivnod / Echoes of Eternity: the same extra fires the
                // destroy funnel pays (CR 603.2d).
                let fires = self.self_death_trigger_fires(controller, source, id, true);
                for effect in std::iter::repeat_n(effect, fires) {
                    self.push_self_death_trigger(crate::game::types::PendingTriggerPush {
                        source,
                        controller,
                        effect,
                        subject: Some(crate::game::effects::EntityRef::Permanent(id)),
                        event_amount: died_ev_amount,
                        mode: None,
                        intervening_if: None,
                        actor: None,
                        from_mana_ability: false,
                        x_value: 0,
                        converged_value: 0,
                        mana_spent: 0,
                    });
                }
            }
            // Persist / Undying (CR 702.79 / 702.93), shared with the destroy /
            // sacrifice funnels via `return_persist_undying`: a trigger.
            self.return_persist_undying(id, owner, (has_persist, has_undying, minus_count, plus_count));
            let _ = controller_idx; // used via closure above
        }
        if hold_snapshots {
            self.scratch.death_snapshot_hold = false;
        }
        self.close_death_group();

        // Every flag is an over-approximation and the sweep so far can only
        // have *removed* permanents (a persist / undying return is a trigger),
        // so the scan taken above still covers the post-death board.

        // Planeswalkers with 0 loyalty die (CR 704.5i) — unless their
        // controller has Sanctum Lurker's exemption.
        let pw_dead: Vec<CardId> = if !scan.planeswalker {
            Vec::new()
        } else {
            self.battlefield
                .iter()
                .filter(|c| {
                    self.computed_has_card_type(c, crate::card::CardType::Planeswalker)
                        && c.counter_count(crate::card::CounterType::Loyalty) == 0
                        && !self.planeswalkers_survive_zero_loyalty(c.controller)
                })
                .map(|c| c.id)
                .collect()
        };
        for id in pw_dead {
            events.push(GameEvent::PlaneswalkerDied { card_id: id });
            // CR 700.4 — one that is a creature too (an animated Gideon) dies as one.
            if self.permanent_is_creature(id) {
                if let Some(c) = self.battlefield.find_by_id(id) {
                    self.died_card_snapshots.insert(id, self.lki_clone(c));
                }
                events.push(GameEvent::CreatureDied { card_id: id });
                events.append(&mut self.remove_to_graveyard_with_triggers(id));
                continue;
            }
            self.remove_from_battlefield_to_graveyard_raw(id);
        }

        // CR 310.7 / 704.5v — a battle with no defense counters is defeated.
        let defeated_battles: Vec<CardId> = if !scan.battle {
            Vec::new()
        } else {
            self.battlefield
                .iter()
                .filter(|c| {
                    c.definition.is_battle()
                        && c.definition.defense > 0
                        && c.counter_count(crate::card::CounterType::Defense) == 0
                })
                .map(|c| c.id)
                .collect()
        };
        let any_defeated = !defeated_battles.is_empty();
        for id in defeated_battles {
            if self.battlefield_find(id).is_some_and(|c| c.definition.is_control_point()) {
                self.control_point_taken(id, events);
            } else if self.commander_game() {
                self.siege_defeated(id, events);
            } else {
                self.defeat_battle(id, events);
            }
        }
        // A defeated battle's back face re-enters the battlefield.
        let scan = if any_defeated { self.sba_board_scan() } else { scan };

        // CR 702.103f — a bestowed permanent that is unattached, or attached
        // to an illegal object, ceases to be bestowed: it stays in play and
        // reverts to a creature (the rule's stated exception to 704.5m, so it
        // never hits the graveyard). Run before the orphan-Aura sweep so it
        // isn't swept away.
        let unbestowed: Vec<CardId> = if !scan.bestowed {
            Vec::new()
        } else {
            self.battlefield
            .iter()
            .filter(|c| c.bestowed)
            .filter(|c| match c.attached_to {
                None => true,
                Some(host) => {
                    let Some(h) = self.battlefield.find_by_id(host) else {
                        return true;
                    };
                    // The host must still be legal to enchant: a creature, not
                    // protected from the bestowed Aura, and matching the
                    // printed "enchant ___" filter.
                    !self.spared_by_its_ward(c, host) && self.is_protected_from(c.id, host)
                        || !self
                            .computed_permanent(host)
                            .map(|cp| cp.card_types().contains(&crate::card::CardType::Creature))
                            .unwrap_or_else(|| self.computed_is_creature(h))
                        || c.definition.aura_enchant_filter().is_some_and(|f| {
                            !self.evaluate_requirement(f, &Target::Permanent(host), c.controller)
                        })
                        // "Can't be enchanted by other Auras" (Consecrate Land).
                        || self.battlefield.iter().any(|a| {
                            a.id != c.id
                                && a.attached_to == Some(host)
                                && a.definition.equipped_bonus.as_ref().is_some_and(|b| b.no_other_auras)
                                && !self.lost_all_abilities(a.id)
                        })
                }
            })
            .map(|c| c.id)
            .collect()
        };
        let any_unbestowed = !unbestowed.is_empty();
        for id in unbestowed {
            if let Some(c) = self.battlefield.find_by_id_mut(id) {
                c.bestowed = false;
                c.attached_to = None;
            }
        }
        // The creature it became is checked anew (CR 704.3): a 0-toughness
        // Nighthowler dropped off a host Vraska turned into a Treasure sat at
        // 0/0, since this change emits no event and the repeat loop keys on
        // events (strict audit pod, seed 872026). A pass can't unbestow twice.
        if any_unbestowed {
            return self.check_state_based_actions_pass(events, mid_resolution);
        }

        // Auras with no valid attachment target go to their owner's graveyard (CR 704.5n/5q).
        // CR 704.3 — not part-way through a resolution: an Aura whose host
        // the effect just destroyed may be attached anew by a later step of
        // the same effect (Shifting Shadow); the sweep after it settles.
        let orphaned_auras: Vec<CardId> = if !scan.aura || mid_resolution {
            Vec::new()
        } else {
            self.battlefield
            .iter()
            .filter(|c| c.definition.is_aura() && c.attached_to_player.is_none())
            // CR 704.5m — an unattached Aura whose own enters trigger will
            // attach it (Animate Dead, Necromancy) isn't orphaned while that
            // trigger is on the stack or bound for it; a fizzled one is swept next check. An
            // Aura whose host left is orphaned regardless (Fool's Demise's
            // dies trigger used to keep it, and the returned host re-took it).
            .filter(|c| {
                c.attached_to.is_some()
                    || !(self.scratch.arrival_triggers.iter().any(|t| t.source == c.id)
                        || self.stack.iter().any(|item| {
                            matches!(item, crate::game::types::StackItem::Trigger { source, .. } if *source == c.id)
                        }))
            })
            .filter(|c| {
                match c.attached_to {
                    // Not attached to anything. An Aura the engine can
                    // attach (`Pacifism`, `Animate Dead`) belongs in the
                    // graveyard; one it never attaches is an approximation
                    // of the printed enchant clause (Ossification's "enchant
                    // basic land you control"), and sweeping it on the turn
                    // it enters is strictly worse than leaving it. A token
                    // has no such excuse: an unattached Aura token (Ondu
                    // Spiritdancer's copy of a Role) is binned (CR 303.4g —
                    // it would not have been created; 961 Virtuous Roles
                    // reached a pod's board cap, seed 29761 game 646).
                    None => c.definition.attaches_itself() || c.is_token,
                    // CR 303.4d — an Aura that is also a creature enchants nothing.
                    Some(attached_id) => {
                        (self.battlefield.find_by_id(attached_id).is_none() && !self.follows_its_commander(c, attached_id))
                            || self.computed_is_creature(c)
                    }
                }
            })
            .map(|c| c.id)
            .collect()
        };
        for id in orphaned_auras {
            // Record (aura → host) before the Aura leaves, so "whenever an
            // enchanted creature dies" payoffs can count the Auras that were
            // on the dying host (Hateful Eidolon, Dawn Evangel). Only meaningful
            // when the lost host is gone (the common death case).
            if let Some(aura) = self.battlefield.find_by_id(id)
                && let Some(host) = aura.attached_to
                && self.battlefield.find_by_id(host).is_none()
            {
                let (aura_controller, aura_snapshot) = (aura.controller, aura.clone());
                // The host's own death may already have recorded it.
                let seen = self.auras_at_death.entry(host).or_default();
                if !seen.contains(&(id, aura_controller)) {
                    seen.push((id, aura_controller));
                }
                // Snapshot the leaving Aura so its "when enchanted creature
                // dies" trigger (EnchantedBySource) can fire via LKI even
                // though the Aura itself is gone (Minion's Return).
                self.died_card_snapshots.insert(id, aura_snapshot);
            }
            // Fire any leaves-the-battlefield triggers on the Aura itself
            // (CR 603.6d) — e.g. Rancor's "return it to its owner's hand".
            events.append(&mut self.remove_to_graveyard_with_triggers(id));
        }

        // CR 704.5n / 704.5m / 303.4f — an Aura that can no longer legally
        // enchant its host (lost the required type, a "you control" host
        // changed controllers, host gained protection) goes to the graveyard.
        // Checked only when the "enchant ___" filter is recoverable. Bestowed
        // Auras are exempt (handled earlier, they revert to creatures).
        let illegally_attached: Vec<CardId> = if !scan.aura {
            Vec::new()
        } else {
            // (lock Aura, its host) for each "can't be enchanted by other Auras".
            let lock_auras: Vec<(CardId, CardId)> = self
                .battlefield
                .iter()
                .filter(|a| a.definition.equipped_bonus.as_ref().is_some_and(|b| b.no_other_auras) && !self.lost_all_abilities(a.id))
                .filter_map(|a| Some((a.id, a.attached_to?)))
                .collect();
            self.battlefield
            .iter()
            .filter(|c| c.definition.is_aura() && !c.bestowed)
            .filter_map(|c| {
                // CR 702.16b/704.5m — a Curse on a player who now has
                // protection from it (from everything, its color, or its
                // controller) is shed too, and so is one on a player who
                // has left the game (CR 800.4a: no longer a player; their
                // Curses stayed on the battlefield, pod seed 819008).
                if let Some(p) = c.attached_to_player {
                    let pl = self.players.get(p)?;
                    let shed = !pl.is_alive()
                        // CR 801.8 — nor is one out of range.
                        || !self.player_in_range_of(c.controller, p)
                        || pl.protected_from_everything
                        || pl.protected_from_seat(c.controller)
                        || self.colors_here(c).iter().any(|col| pl.protection_colors_eot.contains(col));
                    return shed.then_some(c.id);
                }
                let host = c.attached_to?;
                // A missing host is the sweep above's, not this pass's.
                let its = self.battlefield.find_by_id(host)?.controller;
                // CR 801.8
                if !self.player_in_range_of(c.controller, its) {
                    return Some(c.id);
                }
                // CR 704.5m — protection ("can't be Enchanted by") sheds an
                // Aura of a protected quality. CR 702.16k — a
                // `protection_keeps_auras` Aura (Spectra Ward) makes the host
                // immune to the shed; Benevolent Blessing's narrower form
                // spares only its own controller's Auras.
                if !self.spared_by_its_ward(c, host) && self.is_protected_from(c.id, host) {
                    return Some(c.id);
                }
                // "Can't be enchanted by other Auras" — a lock Aura on the host
                // sheds every other Aura (CR 704.5m).
                if lock_auras.iter().any(|&(lock, h)| h == host && lock != c.id) {
                    return Some(c.id);
                }
                let filter = c.definition.aura_enchant_filter()?;
                // The Aura is the filter's source ("another Aura" — Daybreak Coronet).
                if !self.evaluate_requirement_static(filter, &Target::Permanent(host), c.controller, Some(c.id)) {
                    Some(c.id)
                } else {
                    None
                }
            })
            .collect()
        };
        for id in illegally_attached {
            events.append(&mut self.remove_to_graveyard_with_triggers(id));
        }

        // CR 704.5z — if a permanent has more than one Role controlled by
        // the same player attached, each but the newest (by battlefield
        // timestamp, CardId tiebreak) goes to its owner's graveyard.
        let stale_roles: Vec<CardId> = if !scan.role {
            Vec::new()
        } else {
            let mut by_host: crate::fxhash::HashMap<(CardId, usize), Vec<(u64, CardId)>> =
                crate::fxhash::HashMap::default();
            for c in self.battlefield.iter().filter(|c| {
                c.definition
                    .subtypes
                    .enchantment_subtypes
                    .contains(&crate::card::EnchantmentSubtype::Role)
            }) {
                if let Some(host) = c.attached_to
                    && !self.battlefield_find(host).is_some_and(|h| {
                        self.live_statics(h).iter().any(|sa| matches!(sa.effect, crate::effect::StaticEffect::KeepsEveryRole))
                    })
                {
                    by_host
                        .entry((host, c.controller))
                        .or_default()
                        .push((c.battlefield_timestamp, c.id));
                }
            }
            by_host
                .into_values()
                .filter(|roles| roles.len() > 1)
                .flat_map(|mut roles| {
                    roles.sort();
                    roles.pop(); // keep the newest
                    roles.into_iter().map(|(_, id)| id)
                })
                .collect()
        };
        for id in stale_roles {
            events.append(&mut self.remove_to_graveyard_with_triggers(id));
        }

        // Actions below that emit no event still repeat the check (CR 704.3).
        let mut silent = false;
        // CR 704.5aa — a player who controls a "Start your engines!" permanent
        // and has no speed gets speed 1. (The self-ETB path also seeds it;
        // this SBA covers blink/control-change/token-copy arrivals.)
        if scan.start_engines {
            for seat in 0..self.players.len() {
                if self.players[seat].speed == 0
                    && self.battlefield.iter().any(|c| {
                        c.controller == seat
                            && c.definition
                                .keywords
                                .has_kw(&crate::card::Keyword::StartYourEngines)
                    })
                {
                    self.players[seat].speed = 1;
                    silent = true;
                }
            }
        }

        // CR 704.5n — an Equipment or Fortification attached to an illegal
        // permanent (gone, or no longer a legal target) or a player becomes
        // unattached and stays on the battlefield. CR 704.5n/q — likewise any
        // other non-Aura attachment whose host is gone (a Treasure a static
        // made an Equipment, after Price of Fame destroyed its creature).
        let stale_equipment_links: Vec<CardId> = if !scan.equipment_attached && !scan.other_attached {
            Vec::new()
        } else {
            self.battlefield
            .iter()
            .filter(|c| !c.definition.is_aura())
            .filter_map(|c| {
                let attached = c.attached_to?;
                // CR 704.5p — a creature is attached to nothing (an Equipment
                // March of the Machines animated); one with reconfigure is no
                // creature while attached.
                if self.computed_is_creature(c) {
                    return Some(c.id);
                }
                if !c.definition.is_equipment() && self.made_equipment(c).is_none() {
                    // CR 704.5p — what isn't an Equipment any more (Bludgeon Brawl gone) is attached to nothing.
                    let was_gear = c.definition.is_artifact() || c.definition.is_land();
                    let stays = c.definition.has_fortify().is_some() || !was_gear;
                    return (!stays || self.battlefield.find_by_id(attached).is_none()).then_some(c.id);
                }
                // Layer-aware: an animated land (Quirion Druid) is a legal
                // host, and a creature that lost the type stops being one.
                let is_still_legal = self.permanent_is_creature(attached)
                    // CR 801.9
                    && self.object_in_range_of(c.controller, attached)
                    // CR 702.16d — protection sheds it.
                    && !self.protection_bars_attaching(c, c.controller, attached)
                    // CR 301.5c — the printed "only to a [filter]" restriction
                    // is checked continuously (Konda's Banner).
                    && c.definition.attach_only_filter.as_ref().is_none_or(|f| {
                        self.evaluate_requirement_static(
                            f,
                            &Target::Permanent(attached),
                            c.controller,
                            Some(c.id),
                        )
                    });
                if !is_still_legal { Some(c.id) } else { None }
            })
            .collect()
        };
        // CR 704.5q — a permanent that is no longer an Aura stops enchanting
        // the player it was on and stays on the battlefield: Mirrorform made
        // a Curse of Opulence an Owlbear that kept a departed seat as its
        // host (4-seat sweep seed 934364).
        if scan.other_attached {
            let off_players: Vec<CardId> = self
                .battlefield
                .iter()
                .filter(|c| c.attached_to_player.is_some() && !c.definition.is_aura())
                .map(|c| c.id)
                .collect();
            for id in off_players {
                if let Some(c) = self.battlefield.find_by_id_mut(id) {
                    c.attached_to_player = None;
                    events.push(GameEvent::AttachmentMoved { attachment: id, attached_to: None });
                }
            }
        }
        for id in stale_equipment_links {
            if let Some(c) = self.battlefield.find_by_id_mut(id)
                && let Some(host) = c.attached_to.take()
            {
                let (def, ctrl) = (std::sync::Arc::clone(&c.definition), c.controller);
                self.note_unattached(id, &def, ctrl, host);
                // Announced, so the sweep repeats (CR 704.3): the host the
                // link pumped may now be a 0/0 (Grip of Phyresis's Germ under
                // Konda's Banner, pod seed 924092).
                events.push(GameEvent::AttachmentMoved { attachment: id, attached_to: None });
            }
        }

        // CR 702.95e — a pair breaks when either creature leaves the
        // battlefield, stops being a creature, or comes under another player's
        // control; once broken it stays broken.
        if scan.soulbond {
            let broken: Vec<CardId> = self
                .battlefield
                .iter()
                .filter(|c| {
                    c.soulbond_partner.is_some_and(|p| {
                        self.battlefield_find(p)
                            .is_none_or(|q| q.controller != c.controller || !self.computed_is_creature(q))
                            || !self.computed_is_creature(c)
                    })
                })
                .map(|c| c.id)
                .collect();
            // The pair's bonus goes with it: a damaged creature it kept alive
            // dies on the repeat.
            for c in self.battlefield.iter_mut() {
                if broken.contains(&c.id) {
                    c.soulbond_partner = None;
                    silent = true;
                }
            }
        }

        // CR 704.5d — a token off the battlefield ceases to exist. Dies /
        // leaves triggers have already queued, so dropping it now matches
        // real timing (otherwise dead tokens count toward graveyard size).
        // `retain` unshares the CoW zone and `PlayerData`, so ask the zone's
        // memo first (PERF `(-152)`). Silent, but an action all the same: a
        // count it changes (Consuming Aberration's graveyard P/T) is re-checked.
        for seat in 0..self.players.len() {
            if self.players[seat].graveyard.has_token() {
                self.players[seat].graveyard.retain(|c| !c.is_token);
                silent = true;
            }
            if self.players[seat].hand.has_token() {
                self.players[seat].hand.retain(|c| !c.is_token);
                silent = true;
            }
            if self.players[seat].library.has_token() {
                self.players[seat].library.retain(|c| !c.is_token);
                silent = true;
            }
        }
        if self.exile.has_token() {
            self.exile.retain(|c| !c.is_token);
            silent = true;
        }

        // Player loss conditions (CR 704.5a/b/c). Eliminated players leave
        // turn/priority rotation; the game ends when ≤ 1 team is alive.
        // `effective_life` / `effective_poison` / `poison_loss_threshold`
        // fold in 2HG's shared life and poison (CR 810.5/810.8d: one pool,
        // threshold fifteen), so both teammates are eliminated together.
        let mut newly_eliminated: Vec<usize> = Vec::new();
        for i in 0..self.players.len() {
            if self.players[i].eliminated {
                // CR 800.4a — an effect that ends a player's game (unpaid
                // Pact, `Effect::LoseGame`, win-the-game) only sets
                // `eliminated`; the leave pass is owed on the flag, not on
                // `newly_eliminated`, or their permanents, stack items and
                // pending asks would linger.
                if !self.players[i].left_game {
                    newly_eliminated.push(i);
                }
                continue;
            }
            // CR 704.3 — the loss CONDITIONS below are state-based actions,
            // checked only when a player would receive priority. Part-way
            // through a resolution (a "then" sweep, or a pain land's damage
            // as the auto-tapper pays a cast) a seat at 0 life may still gain
            // life, and leaving there dropped a spell its own cast then
            // pushed. An effect's "loses the game" (above) leaves at once.
            if mid_resolution {
                continue;
            }
            // Phase M: 21-commander-damage SBA (CR 704.6c). Any
            // single (this-player, commander) entry of ≥ 21 in
            // `commander_damage` loses the game for this player. We
            // collect the check separately from life / poison so
            // the cause is debuggable.
            let lost_to_commander = self
                .commander_damage
                .iter()
                .any(|((victim, _), amt)| *victim == i && *amt >= 21);
            // Phyrexian Unlife — the life half of the loss SBA is skipped
            // (poison / commander losses still apply). The check is a
            // whole-board static walk, so it runs only behind the
            // `effective_life(i) <= 0` test; `&Self` because `self` is `&mut`.
            let unlife = |g: &Self| cover.zero_life_waived(i) || g.player_zero_life_waived(i);
            // CR 104.3c — a player who tried to draw from an empty library
            // loses here, not inside the draw. `lose_to_empty_draw` arms the
            // flag; this is the only place it becomes an elimination, so a
            // decked player leaves through the CR 800.4a leg below like every
            // other loss.
            let decked = self.players[i].pending_deck_loss;
            let lost = (self.effective_life(i) <= 0 && !unlife(self))
                || (self.effective_poison(i) >= 10 && self.effective_poison(i) >= self.poison_loss_threshold(i))
                || lost_to_commander
                || decked;
            // CR 104.3d — a player who can't lose (Angel's Grace, Platinum
            // Angel, an opponent's Abyssal Persecutor) skips the loss SBAs;
            // the qualifying state (life ≤ 0, poison ≥ 10) persists.
            // CR 704.7 — one loss replacement (Lich's Mirror) covers every
            // game-ending SBA at once, and refills the library, so the armed
            // deck-out is spent with it (inside `apply_loss_reset`).
            let spared = lost && (cover.cant_lose(i) || self.player_cant_lose_game(i));
            // CR 704.5b — "since the last time state-based actions were
            // checked": an attempt survived once is not held against them.
            if spared && decked {
                self.players[i].pending_deck_loss = false;
            }
            if lost && !spared {
                if self.apply_loss_reset(i, events) {
                    // ⚠ The armed deck-out is spent INSIDE the reset now,
                    // before its own seven draws — which can arm a fresh one
                    // off a card pool smaller than seven, and clearing the
                    // flag out here would erase that.
                    continue;
                }
                // CR 704.3 — the Golden Throne's exile is a change the sweep
                // must see, so it repeats: commander damage and poison are not
                // reset, and that loss comes back with the shield gone (a
                // fuzzed 2-seat pod left a seat at 25 commander damage).
                if let Some(throne) = self.apply_loss_exile_self(i, events) {
                    events.push(GameEvent::PermanentExiled { card_id: throne });
                    continue;
                }
                if self.apply_loss_emblem(i, events) {
                    continue;
                }
                if self.apply_loss_transform_self(i, events) {
                    continue;
                }
                if !self.loss_reversals_this_turn.is_empty() && self.apply_loss_reversal(i, events) {
                    continue;
                }
                // Stamp the authoritative cause most-specific-first, matching
                // the SBA order that would fire (life, then poison, then
                // commander damage — CR 704.5a/c/v).
                use crate::player::LossCause;
                let cause = if self.effective_life(i) <= 0 && !unlife(self) {
                    LossCause::LifeDepleted
                } else if self.effective_poison(i) >= self.poison_loss_threshold(i) {
                    LossCause::Poison
                } else if lost_to_commander {
                    LossCause::CommanderDamage
                } else {
                    LossCause::Decked
                };
                self.players[i].eliminated = true;
                self.players[i].loss_cause.get_or_insert(cause);
                newly_eliminated.push(i);
            }
        }
        // CR 809.5b, 810.8a — a team loses with its emperor, or with either of
        // two who share a life total; they leave under the same CR 800.4a rules.
        newly_eliminated.extend(self.apply_team_losses());
        if !newly_eliminated.is_empty() {
            self.push_chosen_player_loss_wins(&newly_eliminated);
        }
        // CR 800.4a — when a player leaves the game, every card and token
        // they own leaves with them, the spells and abilities they control
        // cease to exist, and permanents they controlled but didn't own
        // revert to their owners' control.
        self.stamp_departures(&newly_eliminated);
        for &p in &newly_eliminated {
            self.objects_leave_with_player(p, events);
            // A concession announced itself (`PlayerConceded`); every other
            // way out is announced here, so a pod's log says who went out.
            let cause = self.players[p].loss_cause.unwrap_or(crate::player::LossCause::Other);
            if cause != crate::player::LossCause::Conceded {
                events.push(GameEvent::PlayerLost { player: p, cause });
            }
        }
        // CR 704.5x-y — after the departures, so a protector who left in this
        // sweep is replaced in it.
        if scan.battle {
            self.reseat_battle_protectors(events);
        }

        // CR 104.2 / 810.7: the game ends when only one *team* has
        // players remaining (in solo-team formats — 1v1, FFA — a team
        // is one seat, so this reduces to "only one alive player").
        // Pre-Phase-G this checked alive seats directly, which in 2HG
        // would have ended the match as soon as one of the four
        // players died even though their teammate was still in.
        self.settle_game_over_if_decided(events);
        // CR 704.3 — a departure is the pass's last step, and what it leaves
        // (another seat's Aura on a creature that left with its owner) is the
        // next pass's to sweep, mid-resolution included.
        if mid_resolution && !newly_eliminated.is_empty() && self.game_over.is_none() {
            silent |= self.check_state_based_actions_pass(events, mid_resolution);
        }
        silent
    }

    /// An effect that makes a player lose or win (CR 104.3a / 104.2a) settles
    /// the game at once, then sweeps only if it is still going: a survivor at
    /// 0 life mid-resolution has already won when the last opponent is gone.
    pub(crate) fn settle_then_sweep_mid_resolution(&mut self, events: &mut Vec<GameEvent>) {
        self.settle_game_over_if_decided(events);
        if self.game_over.is_none() {
            self.check_state_based_actions_mid_resolution(events);
        }
    }

    /// CR 104.2a / 104.4a — the game ends once no more than one team has a
    /// seat still in it: that team wins, or, if every seat is out, it is a
    /// draw. Run by every state-based sweep and, immediately, by a
    /// concession (a player still in the game wins the moment the last
    /// opponent leaves, whatever else is pending).
    #[inline]
    pub(crate) fn settle_game_over_if_decided(&mut self, events: &mut Vec<GameEvent>) {
        if self.game_over.is_none() {
            // One seat walk, no allocation (this used to build and sort two
            // `Vec`s every sweep): is more than one team still alive?
            // `winner` is the first alive seat in seat order — the literal
            // winner in solo-team formats, a representative member in 2HG.
            let mut winner: Option<usize> = None;
            let mut team: Option<crate::team::TeamId> = None;
            let mut multiple_teams = false;
            for seat in 0..self.players.len() {
                if self.players[seat].eliminated {
                    continue;
                }
                let t = self.team_of(seat);
                match team {
                    None => {
                        team = Some(t);
                        winner = Some(seat);
                    }
                    Some(first) if first != t => {
                        multiple_teams = true;
                        break;
                    }
                    Some(_) => {}
                }
            }
            if !multiple_teams {
                match winner {
                    None => {
                        self.game_over = Some(None);
                        self.drop_pending_choices_if_game_over();
                        events.push(GameEvent::GameOver { winner: None });
                    }
                    Some(winner) => {
                        self.game_over = Some(Some(winner));
                        self.drop_pending_choices_if_game_over();
                        // CR 407.2 — the winner becomes the owner of everything
                        // in the ante zone.
                        if self.playing_for_ante {
                            self.award_ante_to(winner);
                        }
                        events.push(GameEvent::GameOver { winner: Some(winner) });
                    }
                }
            }
        }
    }

    /// Attacking now, or (CR 603.10) an attacker that left the battlefield
    /// during this combat — "whenever an attacking creature dies" (Kardur).
    pub(crate) fn is_or_was_attacking(&self, id: CardId) -> bool {
        self.attacking.iter().any(|a| a.attacker == id)
            // One taken out of combat and still here attacks no longer (CR 506.4).
            || self.left_while_attacking.iter().any(|a| a.attacker == id) && self.battlefield_find(id).is_none()
    }

    /// CR 506.4 — `self.attacking`/`self.block_map` are pruned when a
    /// permanent leaves the battlefield (every removal path does it).
    pub(crate) fn remove_from_combat(&mut self, id: CardId) {
        if let Some(a) = self.attack_for(id).copied() {
            self.left_while_attacking.push(a);
            self.attacking.retain(|a| a.attacker != id);
        } else if self.battlefield_find(id).is_none() && self.left_while_attacking.iter().any(|a| a.attacker == id) {
            // It had left combat before it left the battlefield: no attacker died.
            self.left_while_attacking.retain(|a| a.attacker != id);
        }
        // CR 702.22f — a creature removed from combat leaves its band.
        // Cold-group guard (see `clear_cold!`): `iter_mut` on an empty list is
        // still a `DerefMut`, and banding is rare.
        if !self.attack_bands.is_empty() {
            for band in self.attack_bands.iter_mut() {
                band.retain(|m| *m != id);
            }
            self.attack_bands.retain(|b| b.len() > 1);
        }
        if self.block_map.remove(&id).is_some() {
            self.left_while_blocking.push(id);
        }
        self.release_blockers_of(id);
    }

    /// **Raw** battlefield→graveyard move: zone change + replacements only.
    /// Fires NO dies/LTB triggers, no Persist/Undying, no sacrifice events —
    /// callers must handle those themselves (the SBA paths do). New effect
    /// arms should use `remove_to_graveyard_with_triggers` or
    /// `sacrifice_one` instead (audit P3: death-funnel bypass family).
    pub fn remove_from_battlefield_to_graveyard_raw(&mut self, id: CardId) {
        if self.cant_leave(id) {
            return;
        }
        // CR 614 — Lorcan's "if a Warlock you control would die, exile it
        // instead": read while the permanent is still on the battlefield, so
        // the Warlock type Lorcan's own effect gave it is on its type line.
        let exile_instead = self.death_replacers(id).any(|src| {
            self.live_statics(src).iter().any(|sa| {
                matches!(&sa.effect, crate::effect::StaticEffect::DiesToExileInstead { filter }
                    if self.evaluate_requirement_static(
                        filter,
                        &crate::game::Target::Permanent(id),
                        src.controller,
                        Some(src.id),
                    ))
            })
        });
        // A creature leaving, read before it goes (CR 608.2h last-known
        // information): an animated land counts (Tale of Momo), and so does
        // a Liquimetal Coating'd artifact.
        let (was_creature, was_artifact) = self.battlefield.find_by_id(id).map_or((false, false), |c| {
            (self.computed_is_creature(c), self.computed_has_card_type(c, crate::card::CardType::Artifact))
        });
        // The Doctor's Tomb: exiled, and its controller loses 2 life.
        let plane_exiles = was_creature
            .then(|| {
                self.plane_statics().find_map(|(_, e)| match e {
                    crate::effect::StaticEffect::DyingCreaturesExiledTheirControllersLose { n } => Some(*n),
                    _ => None,
                })
            })
            .flatten();
        // CR 113.10b — its own death replacements, read off the snapshot below,
        // are gone if it had lost all abilities (a frogged Firestorm Phoenix).
        let own_statics_live = self.battlefield.find_by_id(id).is_some_and(|c| self.statics_live(c));
        // The printed self-replacement flags (Darksteel Colossus, Nissa's
        // Chosen) are abilities too, on a card that may have no statics.
        // Read on the board, as its computed self (CR 614.12).
        let exiled_this_turn = !self.turn.dying_creatures_exiled.is_empty()
            && self.battlefield_find(id).is_some_and(|c| {
                self.computed_is_creature(c)
                    && self
                        .turn
                        .dying_creatures_exiled
                        .iter()
                        .any(|(p, f)| self.evaluate_requirement_static_on(f, c, *p, None))
            });
        let own_flags_live = !self.lost_all_abilities(id);
        // "That creature's power" as it last was: anthems, Auras and formulas too (Ravenous Slime).
        let slime_power = if self.board_redirects_deaths() {
            self.battlefield_find(id).map_or(0, |c| self.effective_power(c).max(0) as u32)
        } else {
            0
        };
        self.note_target_lki(id);
        self.note_departing_doubler(id);
        self.forget_host_if_stripped(id);
        if let Some(mut card) = self.battlefield.take_by_id(id) {
            self.remove_effects_from_source(id);
            self.remove_from_combat(id);
            // CR 122.1h — Finality counters (and Wilt in the Heat's
            // `dies_to_exile_eot`) redirect a death to exile; checked here
            // because the card is already off the battlefield before
            // `resolve_zone_change` looks for it.
            // CR 614 — Valentin, Dean of the Vein: an opponent's
            // `ExileDyingOpponentCreatures` static exiles a dying nontoken
            // creature and captures its reflexive "when you do" effect.
            //
            // The three board walks below (this, library-top, hand redirect)
            // run only when the death-redirect lane says some permanent
            // carries such a static; the dying card's own statics are read
            // regardless, since it is already off the battlefield (PERF `(-203)`).
            let redirects = self.board_redirects_deaths();
            let valentin_redirect: Option<(CardId, usize, Option<Effect>)> = if redirects
                && was_creature
            {
                self.death_replacers(id).find_map(|src| {
                    self.live_statics(src).iter().find_map(|sa| {
                        if let crate::effect::StaticEffect::ExileDyingOpponentCreatures { when_you_do, tokens_too } =
                            &sa.effect
                            && self.reaches_foe(src.controller, card.controller)
                            && (*tokens_too || !card.is_token)
                        {
                            Some((src.id, src.controller, when_you_do.as_deref().cloned()))
                        } else {
                            None
                        }
                    })
                })
            } else {
                None
            };
            // Ravenous Slime — the token-inclusive sibling, which grows its
            // source by the creature's power instead of a reflexive trigger.
            let slime_redirect: Option<CardId> = if redirects
                && valentin_redirect.is_none()
                && was_creature
            {
                self.death_replacers(id).find_map(|src| {
                    (src.controller != card.controller
                        && self.reaches_foe(src.controller, card.controller)
                        && self.live_statics(src).iter().any(|sa| {
                            matches!(sa.effect, crate::effect::StaticEffect::ExileDyingOpponentCreaturesGrowingThis)
                        }))
                    .then_some(src.id)
                })
            } else {
                None
            };
            // Void Maw — any other creature, exiled with it.
            let maw_redirect: Option<CardId> = if redirects
                && valentin_redirect.is_none()
                && slime_redirect.is_none()
                && was_creature
            {
                self.death_replacers(id).find_map(|src| {
                    self.live_statics(src)
                        .iter()
                        .any(|sa| {
                            matches!(sa.effect, crate::effect::StaticEffect::ExileOtherDyingCreaturesWithThis)
                        })
                        .then_some(src.id)
                })
            } else {
                None
            };
            // Rayami, First of the Fallen — any player's nontoken creature,
            // exiled with a counter; Draugr Necromancer — an opponent's, and
            // its controller may cast the card (the grant's holder).
            let rayami_counter: Option<(crate::card::CounterType, Option<usize>)> = if redirects
                && valentin_redirect.is_none()
                && slime_redirect.is_none()
                && was_creature
            {
                let opposed = |src: &crate::card::CardInstance| {
                    src.controller != card.controller && self.reaches_foe(src.controller, card.controller)
                };
                self.death_replacers(id).find_map(|src| {
                    self.live_statics(src).iter().find_map(|sa| match sa.effect {
                        crate::effect::StaticEffect::ExileDyingNontokenCreaturesWithCounter { counter }
                            if !card.is_token =>
                        {
                            Some((counter, None))
                        }
                        crate::effect::StaticEffect::ExileDyingOpponentCreaturesWithCounterCastable { counter }
                            if !card.is_token && opposed(src) =>
                        {
                            Some((counter, Some(src.controller)))
                        }
                        // Ravenloft Adventurer — tokens included, no cast grant.
                        crate::effect::StaticEffect::ExileDyingOpponentCreaturesWithCounter { counter }
                            if opposed(src) =>
                        {
                            Some((counter, None))
                        }
                        _ => None,
                    })
                })
            } else {
                None
            };
            // Darigaaz Reincarnated replaces its own death.
            let own_statics: &[crate::effect::StaticAbility] =
                if own_statics_live { &card.definition.static_abilities } else { &[] };
            let self_exile_counters = own_statics.iter().find_map(|sa| match sa.effect {
                crate::effect::StaticEffect::SelfDiesToExileWithCounters { counter, count } => Some((counter, count)),
                _ => None,
            });
            // CR 614 — "If this permanent would be put into a graveyard, put
            // it on top of its owner's library instead" (Pulmonic Sliver's
            // Sliver-wide grant; the "may" is auto-taken).
            // The dying permanent is already off the battlefield here, so a
            // card that replaces its OWN death (Gravebane Zombie) has to be
            // read off its snapshot alongside the battlefield grants.
            let self_statics = std::iter::once((&card.definition, card.controller)).filter(|_| own_statics_live);
            let library_top_redirect = self
                .death_replacers(id)
                .filter(|src| self.statics_live(src))
                .map(|src| (&src.definition, src.controller))
                .chain(self_statics)
                .flat_map(|(def, ctrl)| def.static_abilities.iter().map(move |sa| (sa, ctrl)))
                .filter_map(|(sa, ctrl)| match &sa.effect {
                    crate::effect::StaticEffect::DiesToLibraryTopInstead { filter, may }
                        if crate::game::layers::requirement_matches_card(filter, &card, ctrl) =>
                    {
                        Some(*may)
                    }
                    _ => None,
                })
                .reduce(|a, b| a && b);
            let library_top_redirect = library_top_redirect.is_some_and(|may| {
                !may || {
                    let names = || vec!["On top of its owner's library".to_string(), "Into the graveyard".to_string()];
                    let prompt = format!("{} would be put into a graveyard: where?", card.definition.name);
                    self.person_picks_option(card.controller, Some(id), &prompt, 2, names) != Some(1)
                }
            });
            // Saiba Syphoner — the same, shuffled in.
            let shuffled_in = own_statics
                .iter()
                .any(|sa| matches!(sa.effect, crate::effect::StaticEffect::SelfDiesShuffledIntoLibrary));
            let library_top_redirect = library_top_redirect || shuffled_in;
            // CR 614 — "…would die, return it to its owner's hand instead"
            // (Necromancer's Magemark). Same site as the library-top redirect.
            let hand_redirect = self
                .death_replacers(id)
                .filter_map(|src| {
                    self.live_statics(src).iter().find_map(|sa| match &sa.effect {
                        crate::effect::StaticEffect::DiesToOwnersHandInstead { filter } => {
                            Some((filter.clone(), src.controller))
                        }
                        _ => None,
                    })
                })
                // CR 614 — the dying permanent is already off the battlefield
                // here, so its *own* replacement has to come from its snapshot
                // (Firestorm Phoenix replaces its own death).
                .chain(own_statics.iter().filter_map(|sa| match &sa.effect {
                    crate::effect::StaticEffect::DiesToOwnersHandInstead { filter } => {
                        Some((filter.clone(), card.controller))
                    }
                    _ => None,
                }))
                .collect::<Vec<_>>()
                .iter()
                // The stateful evaluator, not `requirement_matches_card` — the
                // filter is typically `IsEnchanted`, which has to scan the
                // battlefield for the Aura still attached to the dying card.
                .any(|(filter, ctrl)| self.evaluate_requirement_on_card(filter, &card, *ctrl));
            let locked_in_hand =
                own_statics.iter().any(|sa| matches!(sa.effect, crate::effect::StaticEffect::SelfDiesToHandLocked));
            // Cosmic Intervention — every permanent its controller controls.
            let exile_instead_by = self
                .exile_instead_for_controllers_this_turn
                .iter()
                .find(|&&(p, _)| p == card.controller)
                .map(|&(_, src)| src);
            let initial_to = if card.counter_count(crate::card::CounterType::Finality) > 0
                || plane_exiles.is_some()
                || exile_instead_by.is_some()
                || self.turn.dies_to_exile_eot.contains(&id)
                || exiled_this_turn
                || (own_flags_live && card.definition.dies_to_exile)
                || valentin_redirect.is_some()
                || slime_redirect.is_some()
                || maw_redirect.is_some()
                || exile_instead
                || rayami_counter.is_some()
                || self_exile_counters.is_some()
            {
                crate::card::Zone::Exile
            } else if library_top_redirect || (own_flags_live && card.definition.dies_to_library_bottom) {
                crate::card::Zone::Library
            } else if hand_redirect || locked_in_hand {
                crate::card::Zone::Hand
            } else {
                crate::card::Zone::Graveyard
            };
            if let Some(n) = plane_exiles {
                self.lose_life_as_replacement(card.controller, n);
            }
            let resolved = self.resolve_zone_change(
                id,
                crate::card::Zone::Battlefield,
                initial_to,
            );
            if locked_in_hand && resolved == crate::card::Zone::Hand && !card.is_token {
                self.players[card.owner].hand_cards_locked.push(id);
            }
            if let Some(src) = exile_instead_by
                && resolved == crate::card::Zone::Exile
            {
                if matches!(self.step, TurnStep::End | TurnStep::Cleanup) {
                    // This end step's return has gone off: this one waits for the next (Cosmic Intervention).
                    self.delayed_triggers.push(crate::game::types::DelayedTrigger {
                        controller: card.controller,
                        source: src,
                        kind: crate::game::types::DelayedKind::NextEndStep,
                        effect: crate::effect::Effect::Move {
                            what: crate::effect::Selector::ExactObjects(vec![id]),
                            to: crate::effect::ZoneDest::Battlefield {
                                controller: crate::effect::PlayerRef::OwnerOf(std::sync::Arc::new(
                                    crate::effect::Selector::ExactObjects(vec![id]),
                                )),
                                tapped: false,
                            },
                        },
                        target: None,
                        bound_token: None,
                        bound_subject: None,
                        fires_once: true,
                        expires_after_turn: None,
                    });
                } else {
                    self.exiled_instead_by.push((src, id));
                }
            }
            // CR 614.6 — Ugin's Nexus: its own replacement exiles it and the
            // same replacement grants the extra turn (no trigger, no stack).
            if own_flags_live && card.definition.dies_to_exile_extra_turn && resolved == crate::card::Zone::Exile {
                let p = card.controller;
                self.bank_extra_turns(p, 1);
            }
            // CR 702.69 — bump the turn's "permanents put into a graveyard
            // from the battlefield" tally for Gravestorm. Only when the
            // card actually landed in a graveyard (Finality / dies-to-exile
            // redirects don't count; CR 614.6 — nor does a graveyard arrival the
            // placer replaces: Rest in Peace, Darksteel Colossus's shuffle).
            let lands_in_graveyard = resolved == crate::card::Zone::Graveyard
                && !(own_flags_live && card.definition.shuffles_into_library_instead)
                && !self.graveyard_exiled_for(&card)
                && !card.disturb_back_exiles();
            if lands_in_graveyard {
                self.permanents_to_graveyard_this_turn =
                    self.permanents_to_graveyard_this_turn.saturating_add(1);
                self.deaths.graveyard_from_battlefield_this_turn.insert(id);
                // Counted as it goes: a token is nowhere by the time Ichor Shade asks.
                if was_artifact {
                    self.turn.artifacts_to_graveyard_this_turn = self.turn.artifacts_to_graveyard_this_turn.saturating_add(1);
                }
                if card.definition.is_land() {
                    self.turn.land_died_seats |= 1u64.checked_shl(card.controller as u32).unwrap_or(0);
                }
                // Churning Reservoir counts anyone's oiled permanent.
                if card.counter_count(crate::card::CounterType::Oil) > 0 {
                    for p in self.players.iter_mut() {
                        p.oil_activity_this_turn = true;
                    }
                }
            }
            // CR 700.4 — record the death for the batched `PermanentDied`
            // synthesis (dispatch drains this into "creature or artifact you
            // control dies" triggers); one a replacement sent elsewhere has left
            // the battlefield, no more. CreatureDied already covers creatures at
            // every site; this backfills non-creature deaths.
            self.pending_permanent_deaths.push((
                id,
                card.controller,
                was_creature,
                was_artifact,
                self.resolution_causer,
                lands_in_graveyard,
            ));
            // CR 702.139 — Revolt: a permanent left the battlefield under its
            // controller this turn.
            self.note_permanent_left_battlefield(card.controller, was_creature);
            // EOE Void — a nonland permanent left the battlefield this turn.
            if !card.definition.is_land() {
                self.nonland_permanent_left_bf_this_turn = true;
            }
            if resolved == crate::card::Zone::Exile
                && let Some(&(_, src)) = self.turn.dies_exiled_with.iter().find(|(c, _)| *c == id)
            {
                card.exiled_with = Some(src);
            }
            // Stamp `exiled_with` so the static's controller can recur the
            // card later (Gisa, Glorious Resurrector's upkeep mass-reanimate).
            if let (Some((src_id, _, _)), crate::card::Zone::Exile) =
                (&valentin_redirect, resolved)
            {
                card.exiled_with = Some(*src_id);
            }
            if let (Some(src), crate::card::Zone::Exile) = (maw_redirect, resolved) {
                card.exiled_with = Some(src);
            }
            // Vren, the Relentless counts creatures exiled from under each
            // player's control this turn — including via a death replacement.
            if matches!(resolved, crate::card::Zone::Exile)
                && was_creature
                && card.controller < self.players.len()
            {
                let seat = card.controller;
                self.players[seat].creatures_exiled_from_control_this_turn =
                    self.players[seat].creatures_exiled_from_control_this_turn.saturating_add(1);
            }
            // Read only by creature-death replacement checks, so any token is
            // safe to record (no printed type-line read).
            if card.is_token && resolved != crate::card::Zone::Graveyard {
                self.token_deaths_replaced.insert(id);
            }
            let shuffle_seat =
                (shuffled_in && resolved == crate::card::Zone::Library).then_some(card.owner);
            self.place_card_at_resolved_zone_from(card, resolved, own_flags_live);
            if let Some(seat) = shuffle_seat {
                self.shuffle_library(seat, &mut Vec::new());
            }
            // Rayami's blood counter goes on the exiled card, after the zone
            // change has dropped its battlefield counters (CR 122.2).
            if let (Some((kind, holder)), crate::card::Zone::Exile) = (rayami_counter, resolved)
                && let Some(c) = self.exile.iter_mut().find(|c| c.id == id)
            {
                c.add_counters(kind, 1);
                // CR 108.3 — only a card an opponent of the holder owns.
                if let Some(holder) = holder.filter(|&h| h != c.owner) {
                    c.may_play_until = Some(crate::card::MayPlayPermission {
                        player: holder,
                        granted_turn: self.turn_number,
                        duration: crate::card::MayPlayDuration::WhileExiledIfHolderControlsCounterCaster { counter: kind },
                        exile_after: false,
                        miracle: false,
                        pay_life: false,
                        cast_only: true,
                        locks_further_casts: false,
                        one_cast_group: None,
                        bottom_after: false,
                        undaunted: false,
                        affinity_for_artifacts: false,
                        enters_tapped: false,
                    });
                    // Cast paying its own cost (the alt cost shares the grant's lifetime).
                    c.granted_alt_cast_cost_eot = Some(c.definition.cost.clone());
                }
            }
            if let (Some((kind, n)), crate::card::Zone::Exile) = (self_exile_counters, resolved)
                && let Some(c) = self.exile.iter_mut().find(|c| c.id == id)
            {
                c.add_counters(kind, n);
            }
            let mut events = Vec::new();
            self.on_left_battlefield(id, &mut events);
            if !events.is_empty() {
                self.scratch.pending_cost_events.extend(events);
            }
            // Ravenous Slime's counters, when the creature really went to exile.
            if let (Some(src), crate::card::Zone::Exile) = (slime_redirect, resolved)
                && slime_power > 0
            {
                if self.scratch.death_group_open {
                    self.scratch.held_death_growth.push((src, slime_power));
                } else {
                    self.place_counters(src, crate::card::CounterType::PlusOnePlusOne, slime_power);
                }
            }
            // Fire Valentin's reflexive "when you do, …" for the static's
            // controller (CR 603.x reflexive trigger off the replacement).
            if let Some((_src, controller, Some(effect))) = valentin_redirect {
                // CR 603.3d — a prompting controller names the targets.
                if self.trigger_asks_targets(controller, &effect) {
                    let mode = self.pick_trigger_mode(&effect, id, controller);
                    self.queue_trigger_asking(crate::game::types::PendingTriggerPush {
                        source: id,
                        controller,
                        effect,
                        subject: None,
                        event_amount: 0,
                        mode,
                        intervening_if: None,
                        actor: None,
                        from_mana_ability: false,
                        x_value: 0,
                        converged_value: 0,
                        mana_spent: 0,
                    });
                    return;
                }
                let (mode, auto_target) = self.trigger_mode_and_target(&effect, controller, None);
                self.push_trigger_announced(
                    TriggerPush::new(id, controller, effect)
                        .target(auto_target)
                        .mode(mode)
                        .build(),
                );
            }
        }
    }

    /// CR 702.139 — Revolt and its kin: a permanent (`was_creature`, read
    /// last-known) left the battlefield under `controller` this turn. Every
    /// battlefield-leave funnel calls this, so the flags can't drift apart.
    pub(crate) fn note_permanent_left_battlefield(&mut self, controller: usize, was_creature: bool) {
        if let Some(pl) = self.players.get_mut(controller) {
            pl.permanent_left_battlefield_this_turn = true;
            pl.creature_left_battlefield_this_turn |= was_creature;
            pl.creatures_left_battlefield_count += u32::from(was_creature);
        }
    }

    /// Return a permanent to its owner's hand, unwinding combat/attachments and
    /// emitting the leave-the-battlefield events. Used by cost lines that bounce
    /// the source (`ActivatedAbility::bounce_self_cost` — Magosi).
    pub fn remove_from_battlefield_to_hand(&mut self, id: CardId) -> Vec<GameEvent> {
        if self.cant_leave(id) {
            return Vec::new();
        }
        let was = self.dying_snapshot(id);
        let mut events = Vec::new();
        // A creature leaving, read before it goes (CR 608.2h last-known
        // information): an animated land counts (Tale of Momo).
        let was_creature = self.battlefield.find_by_id(id).is_some_and(|c| self.computed_is_creature(c));
        self.note_target_lki(id);
        self.forget_host_if_stripped(id);
        let Some(mut card) = self.battlefield.take_by_id(id) else {
            return events;
        };
        self.remove_effects_from_source(id);
        self.remove_from_combat(id);
        let owner = card.owner;
        let leaver = was_creature.then_some((card.id, card.controller));
        // CR 603.10 — the leaver's snapshot is its last form on the
        // battlefield, counters included (Reyhan's command-zone half).
        if let Some(was) = was {
            self.note_left_without_dying(was, &mut events);
        }
        // CR 122.2 / 702.139 — counters vanish on the zone change, and the
        // "a permanent left the battlefield this turn" watchers latch.
        card.counters.clear();
        card.keyword_counters.clear();
        // CR 400.7 — see `place_card_at_resolved_zone`: the bounced card is
        // a new object in hand (damage is reset where it next enters).
        card.tapped = false;
        if let Some(host) = card.attached_to {
            self.note_unattached(card.id, &card.definition, card.controller, host);
        }
        card.leave_battlefield_state();
        self.note_permanent_left_battlefield(card.controller, was_creature);
        if !card.definition.is_land() {
            self.nonland_permanent_left_bf_this_turn = true;
        }
        // CR 903.9b — a commander bounced this way may go to the command zone
        // instead (the replacement runs in `resolve_zone_change`); the placer
        // also splits a melded or mutated pile (CR 713.5c / 722.3).
        let resolved = self.resolve_zone_change(id, crate::card::Zone::Battlefield, crate::card::Zone::Hand);
        if !card.is_token {
            self.place_card_at_resolved_zone(card, resolved);
        }
        self.on_left_battlefield(id, &mut events);
        if let Some((card_id, controller)) = leaver {
            events.push(GameEvent::CreatureLeftWithoutDying { card_id, controller });
        }
        if resolved == crate::card::Zone::Hand {
            self.players[owner].permanent_to_hand_this_turn = true;
            events.push(GameEvent::PermanentReturnedToHand { card_id: id, player: owner });
        }
        events
    }

    pub fn remove_from_battlefield_to_exile(&mut self, id: CardId) {
        if self.cant_leave(id) {
            return;
        }
        let was = self.dying_snapshot(id);
        // A creature leaving, read before it goes (CR 608.2h last-known
        // information): an animated land counts (Tale of Momo).
        let was_creature = self.battlefield.find_by_id(id).is_some_and(|c| self.computed_is_creature(c));
        self.note_target_lki(id);
        self.forget_host_if_stripped(id);
        if let Some(mut card) = self.battlefield.take_by_id(id) {
            // CR 400.7 / 607 — the permanent's old exile links (a card cast
            // out of an exile pile) are not the new exile's.
            if card.exiled_with.is_some() || card.exiled_by.is_some() {
                card.exiled_with = None;
                card.exiled_by = None;
            }
            if let Some(seat) = self.resolution_causer {
                self.note_exiled_from_hand_or_by(seat);
            }
            self.remove_effects_from_source(id);
            self.remove_from_combat(id);
            let resolved = self.resolve_zone_change(
                id,
                crate::card::Zone::Battlefield,
                crate::card::Zone::Exile,
            );
            // CR 702.139 — Revolt: a permanent left the battlefield this turn.
            self.note_permanent_left_battlefield(card.controller, was_creature);
            // EOE Void — a nonland permanent left the battlefield this turn.
            if !card.definition.is_land() {
                self.nonland_permanent_left_bf_this_turn = true;
            }
            // CR 603.6 — exile is a non-graveyard exit: a creature leaves
            // without dying (Dour Port-Mage / Three Tree Scribe watchers).
            let leaver = was_creature.then_some((card.id, card.controller));
            let mut events = Vec::new();
            if let Some(was) = was {
                self.note_left_without_dying(was, &mut events);
            }
            // Record for `Selector::ExiledThisResolution` ("if you exiled a
            // land card this way"). Library/graveyard exits record in
            // `place_card_in_dest` / `ExilePlayerGraveyard`; this is the
            // battlefield exit. Gated on the resolved zone so a replaced exile
            // (CR 614, Rest in Peace-style) isn't counted.
            if resolved == crate::card::Zone::Exile {
                self.scratch.exiled_card_ids_this_resolution.push(id);
                self.note_exiled_mana_value(self.zone_mana_value(&card));
                // Vren counts it, whatever exiled it.
                if was_creature {
                    let pl = &mut self.players[card.controller];
                    pl.creatures_exiled_from_control_this_turn = pl.creatures_exiled_from_control_this_turn.saturating_add(1);
                }
            }
            self.place_card_at_resolved_zone(card, resolved);
            self.on_left_battlefield(id, &mut events);
            if let Some((card_id, controller)) = leaver {
                events.push(GameEvent::CreatureLeftWithoutDying { card_id, controller });
            }
            // One of several one effect exiles: heard with the rest of them.
            if self.scratch.exile_batch.is_some() && self.commander_game() {
                self.scratch.exile_events.append(&mut events);
                return;
            }
            let snap = if self.scratch.exile_batch.is_some() { self.died_card_snapshots.get(&id).cloned() } else { None };
            self.dispatch_triggers_for_events(&events);
            if let Some(snap) = snap
                && let Some(batch) = self.scratch.exile_batch.as_mut()
            {
                batch.push(snap);
            }
        }
    }

    /// Internal: drop `card` into `zone` (the result of a replacement
    /// resolver walk). Handles the terminal-zone shapes; for
    /// `Zone::Command` falls back to graveyard with a debug-assert
    /// until Phase I adds the per-player command zone storage.
    /// `Zone::Battlefield` / `Zone::Stack` likewise fall back —
    /// those shouldn't appear as legitimate redirect targets.
    pub(crate) fn place_card_at_resolved_zone(
        &mut self,
        card: CardInstance,
        zone: crate::card::Zone,
    ) {
        self.place_card_at_resolved_zone_from(card, zone, true);
    }

    /// `place_card_at_resolved_zone`; `own_live` false drops the card's own
    /// printed self-replacements (CR 113.10b: it left having lost all
    /// abilities — a frogged Darksteel Colossus stays in the graveyard).
    pub(crate) fn place_card_at_resolved_zone_from(
        &mut self,
        card: CardInstance,
        zone: crate::card::Zone,
        own_live: bool,
    ) {
        use crate::card::Zone;
        let owner = card.owner;
        // CR 713.8/712.14 — a melded permanent leaves the battlefield as
        // its two component cards.
        let mut card = card;
        if !card.meld_parts.is_empty() && zone != Zone::Battlefield {
            for mut part in std::mem::take(&mut card.meld_parts) {
                if zone == Zone::Exile {
                    part.pile_left = Some(card.id);
                }
                self.place_card_at_resolved_zone_from(part, zone, own_live);
            }
            return;
        }
        // CR 702.140e — a merged (mutated) permanent leaves as its components.
        if !card.mutate_stack.is_empty() && zone != Zone::Battlefield {
            self.drop_pile_copies(card.id);
            for mut part in std::mem::take(&mut card.mutate_stack) {
                if zone == Zone::Exile {
                    part.pile_left = Some(card.id);
                }
                self.place_card_at_resolved_zone_from(part, zone, own_live);
            }
            return;
        }
        // CR 702.95h — a card leaving the battlefield is no longer Soulbond-
        // paired. Clear its own link so a later re-entry can re-pair cleanly
        // (the SBA in `check_state_based_actions` clears the partner's side).
        // Gated: this is the first write of the reset chain, so an
        // unconditional `= None` is what pays `CardInstance`'s deep copy for
        // every permanent that leaves the battlefield unpaired.
        if card.soulbond_partner.is_some() {
            card.soulbond_partner = None;
        }
        // CR 708.10 — a face-down permanent is turned face up as it leaves
        // the battlefield (no-op unless it carries a stashed real definition).
        card.turn_face_up();
        // CR 122.2 — whatever zone the redirect names; the exile arms used to
        // keep a dead creature's counters on the exiled card.
        if zone != Zone::Battlefield {
            card.drop_counters_for_zone_change(zone);
        }
        // The graveyard→exile redirect (Rest in Peace / Leyline / Disturb back
        // face, CR 614.6 / 702.146) and its void-counter rider read the back
        // face, so capture them *before* the CR 712.6a front-face revert.
        // One walk, not two: `graveyard_exiled_for` *is*
        // `graveyard_exile_redirects(..).0`, and both walked every static
        // ability on the battlefield.
        let (redirects, void_counter_on_exile, exile_stamped_by) =
            self.graveyard_exile_redirects(&card, own_live);
        let exile_on_graveyard = redirects || card.disturb_back_exiles();
        let bottom_on_graveyard = redirects && self.graveyard_bottomed_for(&card);
        // CR 707 — a temporary copy reverts as it leaves, BEFORE the face
        // reverts below: a copy made after a transform saved the back face
        // as its original (Olag), and restoring it last undid the CR 712.6a
        // revert, so the card sat in exile as its back face.
        self.revert_copy_on_leave(&mut card);
        // CR 710.4 / 712.6a — flip cards and transformed DFCs revert to their
        // unflipped / front face off the battlefield.
        card.revert_flip();
        card.revert_transform();
        // CR 702.160a — a prototype permanent has only its printed
        // (full, colorless) characteristics off the battlefield.
        card.revert_prototype();
        // CR 709.5c — Room unlocked designations are battlefield-only.
        card.reset_room_doors();
        // MKM — a Case's solved designation is battlefield-only.
        card.reset_case();
        // CR 400.7 — "until end of turn" effects end with the object; see
        // `move_card_to`'s twin.
        card.clear_effects_on_zone_change();
        // CR 400.7 — the tap and the attachment go with the old object, as in
        // `move_card_to`. `damage` is deliberately NOT reset here: it sits in
        // the CoW `CardData`, and writing it on a death deep-copies a card bot
        // clones share (+0.107 % sealed Ir, measured). Damage is instead reset
        // on battlefield ENTRY (stack push, `move_card_to`, `play_land`) — the
        // death path skipped all three, so a recast Golgari Thug re-entered
        // with its old damage and died every turn (ENGINE_BACKLOG 2026-09-08).
        if zone != Zone::Battlefield {
            if card.is_token && card.definition.is_creature() {
                self.turn.gone_tokens.push(card.clone());
            }
            card.tapped = false;
            if let Some(host) = card.attached_to {
                self.note_unattached(card.id, &card.definition, card.controller, host);
            }
            card.leave_battlefield_state();
        }
        // CR 718.6 — an Astrotorium-backed Attraction card bound for anywhere
        // but the battlefield, exile, or the command zone goes to its owner's
        // face-up junkyard pile instead.
        if !card.definition.attraction_lights.is_empty()
            && !card.is_token
            && matches!(zone, Zone::Hand | Zone::Library | Zone::Graveyard)
        {
            card.counters.clear();
            card.keyword_counters.clear();
            card.controller = owner;
            self.players[owner].attraction_junkyard.push(card);
            return;
        }
        if card.definition.is_contraption_card() && !card.is_token && matches!(zone, Zone::Hand | Zone::Library | Zone::Graveyard) {
            self.scrap(card);
            return;
        }
        // CR 123.5 — stickers are not retained into a hidden zone.
        let shuffles_instead = own_live && card.definition.shuffles_into_library_instead;
        if matches!(zone, Zone::Hand | Zone::Library) || (zone == Zone::Graveyard && shuffles_instead) {
            card.strip_stickers();
        }
        match zone {
            // CR 614.6 — "shuffle into its owner's library instead"
            // (Darksteel Colossus); the card never touches the graveyard.
            Zone::Graveyard if shuffles_instead => {
                self.shuffle_into_library_instead(card);
            }
            // Wheel of Sun and Moon.
            Zone::Graveyard if bottom_on_graveyard => self.bottom_of_library_instead(card),
            // CR 614.6 — Rest in Peace / Leyline of the Void redirect the
            // graveyard arrival to exile; CR 702.146 — so does a Disturb
            // back face.
            Zone::Graveyard if exile_on_graveyard => {
                let mut card = card;
                if void_counter_on_exile {
                    card.add_counters(crate::card::CounterType::Void, 1);
                }
                if let Some(src) = exile_stamped_by {
                    card.exiled_with = Some(src);
                }
                self.exile.push(card)
            }
            Zone::Graveyard => self.players[owner].send_to_graveyard(card),
            Zone::Exile => self.exile.push(card),
            Zone::Hand => self.players[owner].hand.push(card),
            // CR 614.6 — "put it on the bottom of its owner's library
            // instead" (Nissa's Chosen).
            Zone::Library if own_live && card.definition.dies_to_library_bottom => {
                let owner = card.owner;
                self.players[owner].library.push(card);
            }
            // Top of owner's library. Replacement effects don't carry
            // a position field today; if a future replacement needs
            // bottom / shuffled, extend the type.
            Zone::Library => self.players[owner].library.insert(0, card),
            Zone::Command => {
                let id = card.id;
                // CR 408.1 — its owner's zone, so its owner's object; CR
                // 712.4 — front face up.
                card.controller = owner;
                card.revert_transform();
                card.forget_spell_choices();
                self.players[owner].command.push(card);
                self.offboard_keyword_grants = true;
                if self.players[owner].commanders.contains(&id) {
                    self.note_commander_to_command_zone(id, owner);
                }
            }
            Zone::Ante => self.players[owner].ante.push(card),
            Zone::Battlefield | Zone::Stack => {
                // Unsupported as a replacement redirect target — the
                // card has already lost its battlefield identity
                // (cleared damage / counters / continuous effects)
                // by the time we reach here. Fall back to graveyard.
                debug_assert!(
                    false,
                    "replacement redirect to Battlefield/Stack is unsupported"
                );
                self.players[owner].send_to_graveyard(card);
            }
        }
    }

    /// Shriveling Rot mode 2 — while
    /// `creature_deaths_drain_toughness_this_turn` is set, a creature going
    /// from the battlefield to the graveyard drains its controller for its
    /// *computed* toughness. Called from both death funnels (SBA lethal sweep
    /// and destroy/sacrifice) before the card is removed.
    pub(crate) fn apply_death_toughness_drain(&mut self, id: CardId) {
        if !self.creature_deaths_drain_toughness_this_turn {
            return;
        }
        let Some(controller) = self.battlefield.find_by_id(id).map(|c| c.controller)
        else {
            return;
        };
        let toughness = self
            .computed_permanent(id)
            .map(|cp| cp.toughness)
            .or_else(|| self.battlefield.find_by_id(id).map(|c| c.toughness()))
            .unwrap_or(0);
        if toughness > 0 {
            self.adjust_life(controller, -toughness);
        }
    }

    /// CR 701.21a — `who` sacrifices `id` to pay a cost: heard as a sacrifice and, a creature, as a sacrificed creature
    /// and a death, each looking back at the permanent as it was (CR 603.10a).
    pub(crate) fn sacrifice_as_cost(&mut self, id: CardId, who: usize, events: &mut Vec<GameEvent>) {
        let is_creature = self.permanent_is_creature(id);
        if let Some(snap) = self.dying_snapshot(id) {
            self.died_card_snapshots.insert(id, snap);
            self.scratch.death_snapshot_hold = true;
        }
        if is_creature {
            events.push(GameEvent::CreatureSacrificed { card_id: id, who });
            events.push(GameEvent::CreatureDied { card_id: id });
        }
        events.push(GameEvent::PermanentSacrificed { card_id: id, who });
        events.append(&mut self.remove_to_graveyard_as_cost(id));
    }

    /// The death funnel for a permanent leaving as a COST (CR 603.3): its own
    /// dies / leaves triggers are parked on `scratch.pending_cost_triggers`
    /// instead of the stack, so the next dispatch puts them above the spell
    /// or ability being paid for. Horizon Spellbomb's "pay {G}: draw" resolves
    /// before its search, not after.
    pub(crate) fn remove_to_graveyard_as_cost(&mut self, id: CardId) -> Vec<GameEvent> {
        let mark = self.stack.len();
        let events = self.remove_to_graveyard_with_triggers(id);
        if self.stack.len() > mark {
            let parked: Vec<StackItem> = self.stack.drain(mark..).collect();
            self.scratch.pending_cost_triggers.extend(parked);
        }
        events
    }

    /// CR 702.95 + 603.10a — a Soulbond-granted "when this creature dies"
    /// (Breathkeeper Seraph) fires off either paired creature; the pair is
    /// read before the death unpairs it. Both death funnels collect it here;
    /// an unpaired death pays one load.
    fn push_soulbond_death_triggers(&self, id: CardId, controller: usize, out: &mut Vec<DeathTrigger>) {
        let Some(partner) = self.battlefield.find_by_id(id).and_then(|c| c.soulbond_partner) else { return };
        for holder in [id, partner] {
            let Some(bonus) =
                self.battlefield.find_by_id(holder).and_then(|c| self.live_soulbond_bonus(c))
            else {
                continue;
            };
            for ta in &bonus.triggered_abilities {
                if ta.event.kind == EventKind::CreatureDied {
                    out.push((id, ta.effect.clone(), controller, ta.event.filter.clone(), true));
                }
            }
        }
    }

    pub fn remove_to_graveyard_with_triggers(&mut self, id: CardId) -> Vec<GameEvent> {
        // Collect `CreatureDied` (creatures only, e.g. Solitude evoke-sac)
        // and `PermanentLeavesBattlefield` ("when this leaves the
        // battlefield": Chromatic Star etc.) self-source triggers.
        // Hushbringer (CR 614): creature-death triggers are suppressed while
        // a `SuppressCreatureEtbTriggers { also_dies }` static is in play.
        let hushed = crate::game::actions::creature_dies_triggers_suppressed(self);
        // CR 700.4 — "dies" means put into a graveyard from the battlefield.
        // Under a graveyard→exile replacement (Rest in Peace, Leyline of the
        // Void, void counters) the card never dies, so its own dies triggers,
        // equipment-granted dies triggers, and the died tally are suppressed
        // (Persist/Undying already no-op — the card never reaches the
        // graveyard to be returned from).
        let exiled_instead = self
            .battlefield
            .find_by_id(id)
            .is_some_and(|c| self.graveyard_exiled_for(c) || c.disturb_back_exiles());
        let dies_suppressed = hushed || exiled_instead;
        // CR 603.10 — record the Auras riding this permanent before it
        // leaves, so `EventScope::EnchantedBySource` triggers fire off a
        // destroy/sacrifice death too, not only the SBA lethal-damage path
        // (Puppet Master). The orphaned-Aura SBA records the same pair; the
        // dedup below keeps a single entry.
        let riders: Vec<(CardId, usize)> = self
            .battlefield
            .iter()
            .filter(|c| c.attached_to == Some(id))
            .map(|c| (c.id, c.controller))
            .collect();
        if !riders.is_empty() {
            let seen = self.auras_at_death.entry(id).or_default();
            for r in riders {
                if !seen.contains(&r) {
                    seen.push(r);
                }
            }
        }
        let (leave_triggers, dying_creature_controller): (Vec<DeathTrigger>, Option<usize>) = self
            .battlefield
            .find_by_id(id)
            .map(|c| {
                let is_creature = self.computed_is_creature(c);
                // CR 113.10b — no printed triggers on one that lost them all.
                let stripped = self.lost_all_abilities(c.id);
                // Walk printed SelfSource LTB triggers + any transient
                // granted ones (Rabid Attack-style "this creature gains
                // 'when this creature dies, draw a card'" grants ride
                // on `granted_triggers_timed[c.id]`).
                let triggers = c.definition
                    .triggered_abilities
                    .iter()
                    .filter(|_| !stripped)
                    .chain(self.granted_triggers(c.id))
                    // CR 603.10a — the dying creature's own self-fire death
                    // triggers. SelfSource always, plus the self-inclusive
                    // scopes ("this or another … you control dies" —
                    // YourControl) so a destroyed/sacrificed aristocrat drains
                    // for its own death, matching the SBA lethal-damage path.
                    .filter(|t| matches!(
                        t.event.scope,
                        EventScope::SelfSource
                            | EventScope::YourControl
                            | EventScope::AnyPlayer
                            | EventScope::ActivePlayer,
                    ))
                    .filter(|t| match t.event.kind {
                        // Hushbringer hushes a creature's leaving that is a dying.
                        EventKind::PermanentLeavesBattlefield => !(is_creature && hushed) || exiled_instead,
                        EventKind::CreatureDied => is_creature && !dies_suppressed,
                        // CR 700.4 — "when this is put into a graveyard from the
                        // battlefield" for a non-creature (Wicked Role token's
                        // death-drain). Suppressed under a graveyard→exile
                        // replacement just like CreatureDied.
                        EventKind::PermanentDied => !(is_creature && hushed || exiled_instead),
                        EventKind::CreatureOrArtifactDied => {
                            (is_creature || c.definition.is_artifact()) && !(is_creature && hushed || exiled_instead)
                        }
                        _ => false,
                    })
                    .map(|t| {
                        let dies = t.event.kind != EventKind::PermanentLeavesBattlefield;
                        (c.id, t.effect.clone(), c.controller, t.event.filter.clone(), dies)
                    })
                    .collect();
                let creature_controller = if is_creature { Some(c.controller) } else { None };
                (triggers, creature_controller)
            })
            .unwrap_or_default();
        // CR 702.6e — Equipment-granted "dies" triggers fire as though
        // printed on the equipped creature (Skullclamp). The SBA lethal
        // path collects these too; without this the Destroy / sacrifice
        // funnels dropped them.
        let mut leave_triggers = leave_triggers;
        if let Some(controller) = dying_creature_controller
            && !dies_suppressed
        {
            for eq in &self.battlefield {
                if eq.attached_to != Some(id) {
                    continue;
                }
                let Some(bonus) = self.host_bonus(eq) else { continue };
                let (src, ctrl) = bonus.trigger_binding((eq.id, eq.controller), (id, controller));
                for ta in &bonus.triggered_abilities {
                    if hears_its_bearer_die(&ta.event) {
                        leave_triggers.push((src, ta.effect.clone(), ctrl, ta.event.filter.clone(), true));
                    }
                }
            }
        }
        if let Some(controller) = dying_creature_controller
            && !dies_suppressed
        {
            self.push_soulbond_death_triggers(id, controller, &mut leave_triggers);
        }
        if dying_creature_controller.is_some() {
            self.apply_death_toughness_drain(id);
        }
        // Capture Persist/Undying info before the card leaves the battlefield.
        let (persist_has, undying_has, persist_minus, persist_plus, persist_owner) = self
            .battlefield
            .find_by_id(id)
            .map(|c| {
                (
                    self.has_death_return_keyword(c, &Keyword::Persist),
                    self.has_death_return_keyword(c, &Keyword::Undying),
                    c.counter_count(crate::card::CounterType::MinusOneMinusOne),
                    c.counter_count(crate::card::CounterType::PlusOnePlusOne),
                    c.owner,
                )
            })
            .unwrap_or((false, false, 0, 0, 0));
        // Bump the controller's per-turn died-creature tally for
        // Witherbloom payoffs (Essenceknit Scholar). This path is the
        // standard destroy / damage-lethal route that bypasses the SBA
        // dies handler in `apply_state_based_actions`; we duplicate the
        // bump so all destroy paths agree.
        let tally = dying_creature_controller
            .filter(|&p| p < self.players.len() && !exiled_instead)
            .and_then(|p| self.creature_death_tally(id).map(|t| (p, t)));
        // Snapshot the card if it carries a SelfSource `PermanentSacrificed`
        // trigger so the dispatcher can fire it from last-known info after the
        // permanent has left (the sacrifice funnels push a `PermanentSacrificed`
        // event but the source is already gone by dispatch time — Carrot Cake).
        let has_sac_self_trigger = self
            .battlefield
            .find_by_id(id)
            .map(|c| {
                c.definition
                    .triggered_abilities
                    .iter()
                    .chain(self.granted_triggers(c.id))
                    .any(|t| {
                        matches!(t.event.scope, EventScope::SelfSource)
                            && matches!(t.event.kind, EventKind::PermanentSacrificed)
                    })
            })
            .unwrap_or(false);
        // Last-known-info snapshot (CR 603.10): a "when this leaves the
        // battlefield" trigger resolves after the permanent is gone, so cache
        // its pre-removal state for selectors that read it (e.g. an Aura's
        // `AttachedTo(This)` → enchanted creature — Parallax Dementia).
        // CR 400.7 / 603.4 — a `WhenObjectDies` watch with an "if it had a
        // counter" clause reads the counters off this snapshot (a plain watch
        // falls back on the dead card's kept stamp).
        let watched = || {
            self.delayed_triggers
                .iter()
                .any(|d| matches!(d.kind, crate::game::types::DelayedKind::WhenObjectDies(c, ..) if c == id))
        };
        if (!leave_triggers.is_empty() || has_sac_self_trigger)
            && let Some(c) = self.battlefield.find_by_id(id)
        {
            self.died_card_snapshots.insert(id, self.lki_clone(c));
            // CR 603.10 — keep a longer-lived LKI snapshot so a
            // "deals damage / makes tokens equal to its power" body reads
            // the counter-boosted P/T at resolution (Goldvein Hydra,
            // Cacophony Scamp). Removed when the trigger resolves.
            self.leaves_bf_lki.insert(id, self.lki_clone(c));
        } else if !self.died_card_snapshots.contains_key(&id)
            && watched()
            && let Some(c) = self.battlefield.find_by_id(id)
        {
            self.died_card_snapshots.insert(id, self.lki_clone(c));
        }
        // Capture owner + land-ness before removal so we can emit a
        // `CardPutIntoGraveyard` event (CR 700 — "put into a graveyard from
        // the battlefield") once we confirm the card actually landed in the
        // graveyard (Finality / dies-to-exile redirects send it elsewhere).
        let gy_info = self
            .battlefield
            .find_by_id(id)
            .map(|c| (c.owner, c.definition.card_types.contains(&crate::card::CardType::Land)));
        self.remove_from_battlefield_to_graveyard_raw(id);
        // CR 700.4 / 614.1a — as the state-based funnel: a death the removal
        // replaced away from the graveyard keeps only its leaves triggers.
        if self.death_was_replaced(id) {
            leave_triggers.retain(|t| !t.4);
        } else if let Some((p, t)) = tally {
            self.apply_creature_death_tally(p, t);
        }
        let mut out = Vec::new();
        if let Some((owner, is_land)) = gy_info
            && self.players[owner].graveyard.iter().any(|c| c.id == id)
        {
            out.push(GameEvent::CardPutIntoGraveyard { player: owner, card_id: id, is_land });
        }
        // CR 603.10a — the dying creature's mana value is the event amount,
        // for the auto-target pick as for the resolution (Orah's "Cleric card
        // with lesser mana value" when Orah herself is destroyed), as the
        // state-based death funnel already binds it.
        let died_ev_amount = self.event_amount_for(&GameEvent::CreatureDied { card_id: id });
        if !leave_triggers.is_empty() {
            self.trigger_event_amount_scratch = died_ev_amount;
        }
        for (source, effect, controller, filter, _) in leave_triggers {
            // CR 603.4/603.10a — a filtered self-death trigger checks its
            // intervening filter against the dying creature (bound as
            // TriggerSource via the cached death snapshot) before firing.
            if let Some(pred) = &filter {
                let mut ctx = crate::game::effects::EffectContext::for_trigger(
                    source, controller, None, 0,
                );
                ctx.trigger_source = crate::game::effects::event_subject(
                    &GameEvent::CreatureDied { card_id: id },
                    &EventKind::CreatureDied,
                );
                ctx.event_amount = died_ev_amount;
                if !self.evaluate_predicate(pred, &ctx) {
                    continue;
                }
            }
            // Drivnod, Carnage Dominus — a creature dying causes this trigger,
            // so it fires an additional time per Drivnod its controller runs.
            // Echoes of Eternity — a colorless permanent's trigger, read by
            // its death snapshot (CR 603.10a), fires an additional time too.
            let fires = self.self_death_trigger_fires(controller, source, id, dying_creature_controller.is_some());
            // `repeat_n` yields the original last, so the ordinary board — no
            // Drivnod, `fires == 1` — pays no clone at all (PERF `(-361)`).
            // The target is still picked per fire: the stack grows between
            // them, so the two pushes need not agree.
            for effect in std::iter::repeat_n(effect, fires) {
                self.push_self_death_trigger(crate::game::types::PendingTriggerPush {
                    source,
                    controller,
                    effect,
                    subject: Some(crate::game::effects::EntityRef::Permanent(id)),
                    event_amount: died_ev_amount,
                    mode: None,
                    intervening_if: None,
                    actor: None,
                    from_mana_ability: false,
                    x_value: 0,
                    converged_value: 0,
                    mana_spent: 0,
                });
            }
        }
        // CR 702.79 / 702.92 — Persist / Undying apply on *any* death, not
        // just lethal-damage SBA. The destroy / sacrifice funnels route
        // through here, so return the creature now if it qualifies.
        self.return_persist_undying(id, persist_owner, (persist_has, undying_has, persist_minus, persist_plus));
        out // dies triggers, persist / undying among them, are on the stack.
    }

    /// CR 702.79 / 702.93 — does `c` have persist / undying right now: printed,
    /// or granted (Undying Evil, Dusk Legion Sergeant, Haunted One, Mikaeus).
    /// The printed read answers first; only a non-printing dying permanent
    /// pays for the layered one. (The Persist/Undying return itself is shared
    /// by every death funnel; its `info` is captured before removal.)
    pub(crate) fn has_death_return_keyword(&self, c: &CardInstance, kw: &Keyword) -> bool {
        // CR 113.10b — a printed persist / undying is gone once it lost all abilities.
        (c.definition.keywords.has_kw(kw) && !self.lost_all_abilities(c.id))
            || self.computed_permanent(c.id).is_some_and(|cp| cp.keywords().contains(kw))
    }

    pub(crate) fn return_persist_undying(
        &mut self,
        id: CardId,
        owner: usize,
        info: (bool, bool, u32, u32),
    ) {
        use crate::card::CounterType;
        let (has_persist, has_undying, minus_count, plus_count) = info;
        let kind = if has_persist && minus_count == 0 {
            CounterType::MinusOneMinusOne
        } else if has_undying && plus_count == 0 {
            CounterType::PlusOnePlusOne
        } else {
            return;
        };
        // CR 702.79a / 702.93a — persist and undying are "when this creature
        // dies" triggers: the return waits on the stack, so a death loop gives
        // players priority (Butcher Ghoul under Solemnity and an opponent's
        // -1/-1 anthem, seed 931016) and a "dying doesn't trigger" static stops
        // it (Hushbringer). The death is in the owner's graveyard by now.
        if crate::game::actions::creature_dies_triggers_suppressed(self)
            || !self.players[owner].graveyard.iter().any(|c| c.id == id)
        {
            return;
        }
        self.push_stack(TriggerPush::new(id, owner, Effect::PersistUndyingReturn { kind }).build());
    }

    /// The resolution of a persist / undying trigger: `id` returns from its
    /// owner's graveyard under that player's control with one `kind` counter
    /// (CR 400.7 — if it left the graveyard it's a new object and stays put).
    pub(crate) fn persist_undying_return_now(&mut self, id: CardId, kind: crate::card::CounterType, events: &mut Vec<GameEvent>) {
        let Some(owner) = (0..self.players.len()).find(|&p| self.players[p].graveyard.iter().any(|c| c.id == id)) else {
            return;
        };
        // CR 614.17 — Grafdigger's Cage and Soulless Jailer keep it there.
        if self.players[owner].graveyard.iter().any(|c| {
            c.id == id && self.battlefield_entry_from_zone_blocked(&c.definition, crate::card::Zone::Graveyard)
        }) {
            return;
        }
        // CR 603.6a — the return is an entry like any other: its own enters
        // trigger (Kitchen Finks), its replacements (Geralf's Messenger enters
        // tapped) and "enters from a graveyard" all apply. ⚠ A two-player game
        // keeps the bare push below until the next net retrain (TODO's
        // frozen-pool pile; Kitchen Finks and Murderous Redcap are cube cards).
        if self.commander_game() {
            let dest = crate::effect::ZoneDest::Battlefield {
                controller: crate::effect::PlayerRef::Seat(owner),
                tapped: false,
            };
            let ctx = crate::game::effects::EffectContext::for_ability(id, owner, None);
            self.move_card_to(id, &dest, &ctx, events);
            if self.battlefield_find(id).is_some() {
                let n = self.place_counters(id, kind, 1);
                if n > 0 {
                    events.push(GameEvent::CounterAdded { card_id: id, counter_type: kind, count: n, placer: None });
                }
            }
            return;
        }
        if let Some(mut returned) = Self::take_card(&mut self.players[owner].graveyard, id) {
            self.players[owner].cards_left_graveyard_this_turn =
                self.players[owner].cards_left_graveyard_this_turn.saturating_add(1);
            returned.damage = 0;
            returned.summoning_sick = true;
            // CR 702.79a / 702.93a — "under its owner's control": a stolen
            // creature kept its thief as `controller` into the graveyard.
            returned.controller = owner;
            let rid = returned.id;
            events.push(GameEvent::CardLeftGraveyard { player: owner, card_id: rid });
            // CR 613.7d — its timestamp is its entry time; the dispatch restamps it.
            self.part_from_old_object(&returned);
            returned.battlefield_timestamp = self.next_timestamp();
            self.battlefield.push(returned);
            // CR 702.79a / 702.93a — it returns "with" the counter: an
            // enters-with placement, so the CR 614.16 chain (Hardened Scales
            // makes undying's two) and the CR 122.1 lock apply.
            let n = self.place_counters(rid, kind, 1);
            self.tally_permanent_entry(rid);
            events.push(GameEvent::PermanentEntered { card_id: rid });
            events.extend(self.land_entry_event(rid));
            // CR 122.6 / 122.6a — a counter it enters with is a counter put on
            // it, by its controller (Flourishing Defenses sees a persist return).
            if n > 0 {
                events.push(GameEvent::CounterAdded { card_id: rid, counter_type: kind, count: n, placer: None });
            }
        }
    }
}

#[cfg(test)]
mod modal_reachability {
    use crate::effect::Effect;

    /// ⚠ A modal trigger `pick_trigger_mode` can't see resolves at mode 0
    /// forever: `None` becomes `mode.unwrap_or(0)` and the decider is never
    /// asked. Nine cards shipped that way — modal under `If`/`HauntCreature`
    /// (Prophetic Titan, Orzhov Pontiff, ...) and nested modals with a
    /// targeting mode (Merrow Reejerey "tap or untap" only tapped). This gate
    /// requires every `ChooseMode` in a triggered/activated ability to be
    /// reachable, so a new wrapper fails here instead of shipping dead modes.
    #[test]
    fn nested_modals_are_all_reachable() {
        use crate::catalog::all_known_factories;
        let mut seen = std::collections::HashSet::new();
        let mut unreachable: Vec<String> = Vec::new();
        let mut checked = 0usize;
        for f in all_known_factories() {
            let def = f();
            if !seen.insert(def.name) {
                continue;
            }
            for (kind, eff) in def
                .triggered_abilities
                .iter()
                .map(|t| ("trigger", &t.effect))
                .chain(def.activated_abilities.iter().map(|a| ("activated", &a.effect)))
            {
                // Cheap structural pre-filter; the walk below is the real test.
                if !serde_json::to_value(eff).unwrap().to_string().contains("\"ChooseMode\"") {
                    continue;
                }
                checked += 1;
                // CR 603.12 — a reflexive body goes on the stack as its own
                // trigger (`push_reflexive_trigger`), which runs
                // `pick_trigger_mode` on it, so each one is its own scope.
                fn reachable(e: &Effect) -> bool {
                    if super::GameState::governing_modal(e).is_some() {
                        return true;
                    }
                    e.any_nested(&|inner| {
                        matches!(
                            inner,
                            Effect::Reflexive { body } | Effect::ReflexiveTrigger { body }
                                if super::GameState::governing_modal(body).is_some()
                        )
                    })
                }
                if !reachable(eff) {
                    unreachable.push(format!("{} [{kind}]", def.name));
                }
            }
        }
        assert!(checked > 100, "the pre-filter found only {checked} modal abilities — it broke");
        assert!(
            unreachable.is_empty(),
            "{} modal abilities resolve at mode 0 without asking anyone \
             (`governing_modal` cannot reach the `ChooseMode`): {:?}",
            unreachable.len(),
            unreachable,
        );
    }

    /// CR 700.2b — `ChooseModesCast` / `ChooseModesByPoints` / `Spree` /
    /// `Tiered` read modes stamped at cast, which no trigger or activation
    /// has: in an ability they run mode 0 forever (Pollenbright Druid never
    /// proliferated). A modal ability is `ChooseMode` / `ChooseN`.
    #[test]
    fn no_ability_uses_a_cast_time_modal_shape() {
        use crate::catalog::all_known_factories;
        let cast_only = |e: &Effect| {
            matches!(
                e,
                Effect::ChooseModesCast { .. }
                    | Effect::ChooseModesByPoints { .. }
                    | Effect::Spree { .. }
                    | Effect::Tiered { .. }
            )
        };
        let mut seen = std::collections::HashSet::new();
        let mut bad: Vec<&'static str> = Vec::new();
        for f in all_known_factories() {
            let def = f();
            if !seen.insert(def.name) {
                continue;
            }
            let abilities = def
                .triggered_abilities
                .iter()
                .map(|t| &t.effect)
                .chain(def.activated_abilities.iter().map(|a| &a.effect));
            for eff in abilities {
                if cast_only(eff) || eff.any_nested(&cast_only) {
                    bad.push(def.name);
                }
            }
            // `cast_spell_spree` reads the spell's top level only: a nested
            // one is cast plainly and runs mode 0.
            let top = &def.effect;
            if !cast_only(top) && top.any_nested(&cast_only) {
                bad.push(def.name);
            }
        }
        assert!(bad.is_empty(), "abilities / nested spell bodies with a cast-time modal shape: {bad:?}");
    }

    /// `ChooseUpToN` names no target slots (`requires_target` is false), so a
    /// targeted mode in it never gets a target; "choose up to N" with a
    /// targeted mode is `ChooseN { up_to }` (Bumi's earthbend, CR 700.2b).
    #[test]
    fn no_choose_up_to_n_mode_targets() {
        use crate::catalog::all_known_factories;
        let bad_shape = |x: &Effect| matches!(x, Effect::ChooseUpToN { modes, .. } if modes.iter().any(|m| m.requires_target()));
        let mut seen = std::collections::HashSet::new();
        let mut bad: Vec<&'static str> = Vec::new();
        for f in all_known_factories() {
            let def = f();
            if !seen.insert(def.name) {
                continue;
            }
            let all = std::iter::once(&def.effect)
                .chain(def.triggered_abilities.iter().map(|t| &t.effect))
                .chain(def.activated_abilities.iter().map(|a| &a.effect));
            for e in all {
                if bad_shape(e) || e.any_nested(&bad_shape) {
                    bad.push(def.name);
                }
            }
        }
        assert!(bad.is_empty(), "ChooseUpToN with a targeted mode: {bad:?}");
    }

    /// The targeting half of the same bug: a nested modal whose mode targets
    /// cannot defer (target slots are assigned at push time), and used to
    /// fall through to `None` — mode 0. It must reach the synchronous
    /// decider instead, which is what the top-level path always did.
    #[test]
    fn a_nested_targeting_modal_asks_the_decider() {
        use crate::decision::{DecisionAnswer, ScriptedDecider};
        use crate::game::two_player_game;
        let mut g = two_player_game();
        // Merrow Reejerey's shape: MayDo { ChooseMode([Tap(target), Untap(target)]) }.
        let modal = Effect::MayDo {
            description: "Tap or untap target permanent?".to_string(),
            body: Box::new(Effect::ChooseMode(vec![
                Effect::Tap { what: crate::effect::shortcut::target_filtered(
                    crate::card::SelectionRequirement::Any,
                ) },
                Effect::Untap {
                    what: crate::effect::shortcut::target_filtered(
                        crate::card::SelectionRequirement::Any,
                    ),
                    up_to: None,
                },
            ])),
        };
        assert!(
            super::GameState::governing_modal(&modal).is_some(),
            "the MayDo wrapper was always descended",
        );
        g.decider = Box::new(ScriptedDecider::new(vec![DecisionAnswer::Mode(1)]));
        let picked = g.pick_trigger_mode(&modal, crate::card::CardId(1), 0);
        assert_eq!(
            picked,
            Some(1),
            "a targeting nested modal must reach the decider, not fall through to mode 0",
        );
    }
}

#[cfg(test)]
mod cast_mode_range {
    /// `GameAction::CastSpell { mode }` is not range-checked on the cast path
    /// (only activations clamp, via `clamp_activated_mode`). `mode: Some(99)`
    /// used to return `Ok`, then `Err(ModeOutOfBounds)` from the resolution
    /// with the spell already consumed, aborting debug builds on the next
    /// pass. The `ChooseMode` arm clamps now, like its deferred paths.
    #[test]
    fn an_out_of_range_cast_mode_clamps_instead_of_raising() {
        use crate::game::{two_player_game, GameAction};
        let mut g = two_player_game();
        let id = g.add_card_to_hand(0, crate::catalog::healing_salve());
        g.players[0].mana_pool.add(crate::mana::Color::White, 1);
        g.perform_action(GameAction::CastSpell {
            card_id: id,
            target: Some(crate::game::types::Target::Player(0)),
            additional_targets: vec![],
            mode: Some(99),
            x_value: None,
        })
        .expect("the cast itself is accepted — that was never the bug");
        g.resolve_top_of_stack()
            .expect("an out-of-range mode must not raise out of a resolution");
        assert!(g.stack.is_empty(), "the stack drained");
        assert!(g.game_over.is_none(), "the game is still going");
    }
}


/// SplitMix64's finalizer over `acc + v + PHI`. Chaining it makes the digest
/// order-sensitive, which the field stream needs. **Injective in `acc` for a
/// fixed `v`** — the finalizer is a bijection and the add is one too — which
/// is what lets [`GameState::fingerprint_head`] stand in front of the full
/// digest: two states whose heads differ and whose permanent streams agree
/// cannot digest equal.
#[inline]
fn fp_mix(acc: u64, v: u64) -> u64 {
    let mut z = acc.wrapping_add(v).wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// Two 32-bit fields in one word, exactly — every field the digest reads is a
/// `u32` (or an `i32` reinterpreted), so no packing truncates and two states
/// digest equal only when they were equal before the packing halved the mix
/// count (PERF `(-176)`).
#[inline]
fn fp_pair(lo: u32, hi: u32) -> u64 {
    u64::from(lo) | (u64::from(hi) << 32)
}

/// Does an ability an Aura or Equipment lends a creature you control hear that creature die: not "another creature", nor "a creature
/// an opponent controls" (Eternal Thirst)?
fn hears_its_bearer_die(event: &crate::effect::EventSpec) -> bool {
    use crate::effect::{EventKind, EventScope};
    matches!(event.kind, EventKind::CreatureDied | EventKind::CreatureOrArtifactDied | EventKind::PermanentDied)
        && matches!(event.scope, EventScope::SelfSource | EventScope::YourControl | EventScope::AnyPlayer)
}
