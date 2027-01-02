//! Auto-advance: pass priority for the viewer through steps that need no
//! decision, per the stop settings and fast-forward.

use super::*;

/// Drives End Turn / Next Turn fast-forward: while one is armed,
/// `auto_advance_p0` passes each window the viewer gets until its target is
/// reached.
#[derive(Resource, Default)]
pub struct FastForward {
    /// Pass the rest of this turn (its number), stopping for opponents'
    /// spells.
    pub end_turn: Option<u32>,
    /// Pass until our next first main phase. The turn and step it was armed
    /// in: armed in a first main, that one isn't the next. (Disarming on
    /// any, it was gone by the next frame and N in Main 1 passed once.)
    pub next_turn: Option<(u32, TurnStep)>,
    /// Pass until the game reaches this step (right-click a phase-chart
    /// row — roadmap "click-to-advance"). Cleared on arrival, or once the
    /// game is past it (`pass_until_window`). Set it with
    /// [`FastForward::arm_pass_until`].
    pub pass_until: Option<TurnStep>,
    /// `(armed on turn, due on turn)` for `pass_until`: the target is due
    /// this turn if it is still ahead, else next turn.
    pub pass_until_window: (u32, u32),
    /// Auto-pass disabled (the "hold priority" toggle — H key / toolbar
    /// button): `auto_advance_p0` never passes for the player, every
    /// priority window is stepped through manually. Explicit fast-forwards
    /// (End Turn / Next Turn / click-to-advance) still override.
    pub manual_priority: bool,
}

impl FastForward {
    /// Whether anything is armed that passes for the player.
    pub fn armed(&self) -> bool {
        self.end_turn.is_some() || self.next_turn.is_some() || self.pass_until.is_some()
    }

    /// Whether Next Turn has got where it was going: your first main phase,
    /// and not the one it was pressed in.
    fn next_turn_arrived(&self, turn: u32, step: TurnStep, your_turn: bool) -> bool {
        your_turn && step == TurnStep::PreCombatMain && self.next_turn.is_some_and(|armed_in| armed_in != (turn, step))
    }

    /// Let go of what the game has got to at `cv`. Whether it has just arrived
    /// where it was to go: that window is held.
    pub(crate) fn arrives(&mut self, cv: &crabomination::net::ClientView) -> bool {
        // Click-to-advance: it is there, or went past its step without it
        // coming (skipped, or never a priority window). Then this is the
        // first window after it.
        if self.pass_until == Some(cv.step) || self.pass_until_overshot(cv.turn, cv.step) {
            self.pass_until = None;
            return true;
        }
        if self.end_turn.is_some_and(|turn| turn != cv.turn) {
            self.end_turn = None;
        }
        let arrived = self.next_turn_arrived(cv.turn, cv.step, cv.has_turn(cv.your_seat));
        if arrived {
            self.next_turn = None;
        }
        arrived
    }

    /// End Turn (or, if not, Next Turn) pressed. `can_pass` when it is the
    /// player's to pass now: then it always arms, as a press at a stop on
    /// the way means "go on". Otherwise a second press disarms. Whether it
    /// ended up armed.
    fn press(&mut self, end_turn: bool, turn: u32, step: TurnStep, can_pass: bool) -> bool {
        let was = if end_turn { self.end_turn == Some(turn) } else { self.next_turn.is_some() };
        let on = can_pass || !was;
        if end_turn {
            self.end_turn = on.then_some(turn);
        } else {
            self.next_turn = on.then_some((turn, step));
        }
        on
    }

    /// Pass until `target`, armed at `step` of `turn`.
    pub fn arm_pass_until(&mut self, target: TurnStep, turn: u32, step: TurnStep) {
        self.pass_until = Some(target);
        let due = if target > step { turn } else { turn + 1 };
        self.pass_until_window = (turn, due);
    }

    /// Whether the game is past the step `pass_until` waits for without
    /// stopping on it. Only arrival used to disarm it, and some steps never
    /// arrive with priority: Blockers and both damage steps are skipped
    /// when nobody attacks (and passing on your own Attackers step declares
    /// no attack), so a right-click on one passed every later window —
    /// your own main phases included — until a turn finally reached it. A
    /// turn number going backwards (a rematch, a take-back) is past it too.
    pub fn pass_until_overshot(&self, turn: u32, step: TurnStep) -> bool {
        let Some(target) = self.pass_until else { return false };
        let (armed, due) = self.pass_until_window;
        turn < armed || turn > due || (turn == due && step > target)
    }
}

// ── Auto-advance non-interactive steps ───────────────────────────────────────

/// How long an action may go unanswered before auto-pass takes it for lost
/// (a rejected one brings no new view).
const ANSWER_SECS: f32 = 1.5;

/// Holds auto-pass to one action per position. It runs every frame, and until
/// the answer to a pass arrives the view still shows the same window: on a
/// server every frame of that wait sent another, and those that arrived late
/// passed the windows after it, unseen.
#[derive(Default)]
pub struct PassGate {
    view: Option<bevy::ecs::change_detection::Tick>,
    deliberate: u64,
    sent_at: Option<f32>,
}

impl PassGate {
    /// Whether nothing is in flight for this view: no auto-pass, and no
    /// action of the player's (`deliberate` counts them).
    fn open(&mut self, view: bevy::ecs::change_detection::Tick, deliberate: u64, now: f32) -> bool {
        if self.view != Some(view) {
            *self = Self { view: Some(view), deliberate, sent_at: None };
        } else if self.deliberate != deliberate {
            self.deliberate = deliberate;
            self.sent_at = Some(now);
        }
        self.sent_at.is_none_or(|at| now - at >= ANSWER_SECS)
    }
}

#[allow(clippy::too_many_arguments)]
pub fn auto_advance_p0(
    outbox: Option<Res<NetOutbox>>,
    view: Res<CurrentView>,
    mut ff: ResMut<FastForward>,
    stops: Option<Res<crate::systems::phase_bar::StopConfig>>,
    lesson: Option<Res<crate::lesson::Lesson>>,
    blocking: Res<BlockingState>,
    hold: Res<crate::systems::takeback::RewindHold>,
    takeback: Res<crate::systems::takeback::Takeback>,
    loops: Res<crate::systems::loops::Loops>,
    time: Res<Time>,
    mut gate: Local<PassGate>,
) {
    let Some(cv) = &view.0 else { return };
    let Some(outbox) = outbox else { return };
    let now = time.elapsed_secs();
    if !gate.open(view.last_changed(), outbox.deliberate_count(), now) { return; }
    if cv.game_over.is_some() { return; }
    // A take-back put the player back in a window they had acted in: leave
    // it to them, or it is passed straight away.
    if hold.holds(outbox.deliberate_count()) { return; }
    // Paused while the table decides a take-back: the server refuses actions.
    if takeback.asked.is_some() || loops.is_going() { return; }
    // Any pending decision suspends normal step advancement. If it's our
    // decision, the dedicated decision UI submits the answer; if it's an
    // opponent's, we just wait. Spamming `PassPriority` every frame here
    // floods the server with `DecisionPending` rejections (most visibly
    // during mulligan).
    if cv.pending_decision.is_some() { return; }
    if !cv.you_act() { return; }
    // "Hold priority" toggle: step through every window manually. Explicit
    // fast-forwards still win (the player asked for them after toggling).
    if ff.manual_priority && !ff.armed() {
        return;
    }

    let your_seat = cv.your_seat;
    if ff.arrives(cv) {
        return;
    }

    // Phase-bar per-step stop override for this kind of turn (yours vs.
    // an opponent's). `Always` holds priority outright (an explicit
    // fast-forward still wins); `Skip` is folded into `should_advance`
    // below and also bypasses the combat view-holds.
    use crate::systems::phase_bar::StopMode;
    let guided = lesson.as_ref().and_then(|lesson| lesson.stop_mode(cv.step, cv.active_player == cv.your_seat));
    let stop_mode = guided
        .or_else(|| Some(stops.as_ref()?.mode(cv.has_turn(your_seat), cv.step)))
        .unwrap_or_default();
    if stop_mode == StopMode::Always && !ff.armed() {
        return;
    }

    let passing_until = ff.pass_until.is_some();

    // Hold priority on opp's DeclareAttackers when they declared
    // attackers — without this, the auto-pass fires before the viewer
    // sees who's swinging in, which makes the attacker lurch look like
    // it appears for the first time during DeclareBlockers. Skipped
    // when the opponent declined to attack (no `attacking`) so we
    // don't add dead-air to attack-less turns. End Turn / Next Turn
    // override the hold so the player can still skip the response
    // window when they don't care.
    if cv.step == TurnStep::DeclareAttackers
        && !cv.has_turn(your_seat)
        && cv.battlefield.iter().any(|c| c.attacking)
        && !ff.armed()
        && stop_mode != StopMode::Skip
    {
        return;
    }

    // Don't auto-advance during interactive blocking when the viewer is
    // defending against any opponent's attack — *unless* there's nothing
    // to block: with Next Turn pressed, also skip blocker declaration when
    // either no attacker is targeting the viewer or the viewer has no
    // creature able to block (untapped, no Defender restriction —
    // summoning-sick creatures CAN block).
    // …but only until this seat's blocks are in. After that the step's
    // remaining priority windows are ordinary instant-speed windows (the
    // combat-trick slot), so fall through to the normal rules below: hold
    // when the viewer actually has a play, auto-pass when they don't —
    // rather than making them press P again on every attack.
    if cv.step == TurnStep::DeclareBlockers
        && cv.declares_blocks(your_seat)
        && !blocking.declared
    {
        use crabomination::card::Keyword;
        // We only get to DeclareBlockers if at least one attacker was
        // declared — but we still gate the *skip* on having a viable
        // blocker too. An untapped, non-Defender creature you control
        // is a candidate; summoning-sick creatures CAN block, only
        // attacking is restricted.
        let any_attacker = cv.battlefield.iter().any(|c| c.attacking);
        let any_blocker = cv.battlefield.iter().any(|c| {
            cv.may_declare_blocker(your_seat, c.controller)
                && c.is_creature()
                && !c.tapped
                && !c.keywords.contains(&Keyword::Defender)
        });
        let nothing_to_block = !any_attacker || !any_blocker;
        // An explicit per-step Skip means "never stop here" — the player
        // opted out of blocking; everything else holds the window open.
        if !((ff.next_turn.is_some() || passing_until) && nothing_to_block) && stop_mode != StopMode::Skip {
            return;
        }
    }

    // Auto-pass on bookkeeping windows: non-main steps, the opponent's
    // turn (when no response is needed), and fast-forward frames.
    // On your own main phase, also auto-pass when the only things on
    // the stack are your own triggered/activated abilities (ETBs,
    // investigate, attack triggers, etc.) — those are pure bookkeeping.
    //
    // Crucially: if an opponent has a SPELL on the stack (e.g. they just
    // cast Birds of Paradise), we must NOT auto-pass — the viewer may
    // want to cast a counterspell or other response before it resolves.
    use crabomination::net::{StackItemKind, StackItemView};

    // Opponent stack items the viewer might want to respond to. Spells
    // are obvious; triggers are also responsive windows (CR 116.5 — the
    // active player passes priority first, the non-active player can
    // cast instants in response to a trigger before it resolves). Without
    // including triggers, an ETB / attack trigger on the bot's side
    // resolves before the viewer ever sees a stack pop, which the user
    // experiences as "the engine isn't pausing for priority at each
    // phase."
    let stack_has_opp_spell = cv.stack.iter().any(|item| matches!(
        item,
        StackItemView::Known(k)
            if k.controller != your_seat
                && matches!(k.kind, StackItemKind::Spell | StackItemKind::Trigger)
    ));

    let stack_is_own_triggers_only = !cv.stack.is_empty()
        && cv.stack.iter().all(|item| matches!(
            item,
            StackItemView::Known(k)
                if k.controller == your_seat && k.kind == StackItemKind::Trigger
        ));

    // End Turn (E) stops at opponent spells so the player can respond.
    // Next Turn (N) means "skip everything until my next main phase" —
    // it intentionally passes through opponent spells too.
    if stack_has_opp_spell && ff.next_turn.is_none() {
        return;
    }

    // Bookkeeping windows the viewer normally has no reason to act in.
    // (Untap has no priority window at all; the rest are pass-through steps
    // outside the main phases.)
    let bookkeeping_step = matches!(
        cv.step,
        TurnStep::Untap | TurnStep::Upkeep | TurnStep::Draw
            | TurnStep::BeginCombat | TurnStep::CombatDamage
            | TurnStep::EndCombat | TurnStep::End | TurnStep::Cleanup
    );

    let has_instant_play = has_play(cv);

    // Auto-pass a window only when the viewer has nothing to do there —
    // unless they've explicitly asked to fast-forward. End Turn (E) skips
    // the rest of the viewer's own turn; Next Turn (N) skips the whole turn
    // cycle up to the viewer's next main phase. The stack-of-own-triggers
    // case is pure bookkeeping (ETBs, investigate, attack triggers) and
    // always advances so those don't strand the player.
    //
    // On an opponent's turn a play in hand isn't reason enough on its own:
    // only the windows [`opponent_window_worth_a_stop`] keeps hold (the
    // phase chart's Always still stops anywhere; it returned above).
    let opponent_turn_pass = !cv.has_turn(your_seat)
        && stop_mode == StopMode::Auto
        && !opponent_window_worth_a_stop(cv.step, cv.battlefield.iter().any(|c| c.attacking), cv.stack.is_empty());
    let should_advance = ff.armed()
        || cv.step == TurnStep::Untap
        || stack_is_own_triggers_only
        || stop_mode == StopMode::Skip
        || opponent_turn_pass
        || ((bookkeeping_step || !cv.has_turn(your_seat)) && !has_instant_play);

    if should_advance {
        outbox.submit_auto(GameAction::PassPriority);
        gate.sent_at = Some(now);
    }
}

/// Whether the viewer actually has a legal instant-speed play in *this*
/// priority window. Every one of these lists is produced by the engine's
/// `would_accept` dry-run, so it's already priority- and timing-gated:
/// empty off-priority, and empty when the action isn't legal at the
/// current step (a sorcery in hand won't appear on the opponent's turn).
/// A non-empty list therefore means "you could legally act right now" —
/// e.g. crack a fetch land (an activatable ability) or hold up a
/// counterspell on the opponent's end step. When that's the case we stop
/// auto-passing and surface the window so the player gets priority.
///
/// ⚠ Every list here must be checked, and for a long time only the
/// *hand*-resident ones were. A play the viewer could legally make from
/// some other zone — a card exiled by Suspend Aggression, an impulse
/// land, a plotted card, an adventure half, a Spirit Guide's pitch
/// ability in hand — left `has_instant_play` false, so this function
/// passed priority for the player and the window closed under them.
/// Reported as "sometimes I don't get the chance to play instants before
/// damage is applied": the "sometimes" was whether the only playable
/// thing happened to be in hand.
pub(crate) fn has_play(cv: &crabomination::net::ClientView) -> bool {
    !cv.castable_hand.is_empty()
        || !cv.back_castable_hand.is_empty()
        || !cv.prototypable_hand.is_empty()
        || !cv.prepare_castable.is_empty()
        || !cv.spliceable_hand.is_empty()
        || !cv.activatable_permanents.is_empty()
        || !cv.activatable_loyalty.is_empty()
        || !cv.kickable_hand.is_empty()
        || !cv.kicker_option_sets.is_empty()
        || !cv.buyback_hand.is_empty()
        // Non-hand zones, same `would_accept` validation as the rest.
        || !cv.may_play_castable.is_empty()
        || !cv.may_play_lands.is_empty()
        || !cv.castable_plotted.is_empty()
        || !cv.adventure_exile.is_empty()
        || !cv.hand_activatable.is_empty()
        // CR 903.8 — a flash commander castable from the command zone.
        || !cv.castable_command.is_empty()
        // CR 702.34 — an instant with flashback (or another graveyard cast)
        // castable right now. Without it the window closed on a Think Twice
        // in the graveyard.
        || !cv.castable_graveyard.is_empty()
}

/// End Turn (E) and Next Turn (N), by key or button. Pressed while it is the
/// viewer's to act, they pass straight away; pressed any other time (waiting
/// for an opponent, or with blocks still to declare) they arm for the
/// viewer's next window, and a second press takes that back. They used to do
/// nothing then, without a word.
pub fn press_turn_buttons(
    outbox: Option<Res<NetOutbox>>,
    view: Res<CurrentView>,
    keyboard: Res<ButtonInput<KeyCode>>,
    binds: Res<crate::keybinds::Keybinds>,
    btns: Res<ButtonState>,
    text_input: crate::systems::input_guard::TextInputGuard,
    pickers: Pickers,
    targeting: Res<TargetingState>,
    blocking: Res<BlockingState>,
    mut ff: ResMut<FastForward>,
) {
    use crate::keybinds::Action;
    let keys = !text_input.typing() && !pickers.menu_has_keys();
    let end_turn = btns.end_turn
        || (keys && !btns.equip_took_key && binds.just_pressed(&keyboard, Action::EndTurn));
    let next_turn = btns.next_turn || (keys && binds.just_pressed(&keyboard, Action::NextTurn));
    if !end_turn && !next_turn {
        return;
    }
    let (Some(cv), Some(outbox)) = (&view.0, outbox) else { return };
    let me = cv.your_seat;
    let choosing = cv.pending_decision.as_ref().is_some_and(|pd| pd.acting_player == me);
    // Kept through somebody's mulligan, it would skip the first turn.
    let mulligan = cv
        .pending_decision
        .as_ref()
        .is_some_and(|pd| matches!(pd.decision, Some(crabomination::net::DecisionWire::Mulligan { .. })));
    if me >= cv.players.len()
        || cv.game_over.is_some()
        || choosing
        || mulligan
        || targeting.active
        || pickers.covers_table()
    {
        return;
    }
    let blocks_due = cv.step == TurnStep::DeclareBlockers && cv.declares_blocks(me) && !blocking.declared;
    let can_pass = cv.priority == me && cv.pending_decision.is_none() && !blocks_due;
    if ff.press(end_turn, cv.turn, cv.step, can_pass) && can_pass {
        outbox.submit(GameAction::PassPriority);
    }
}

/// Whether a window on an opponent's turn is worth stopping in when the
/// viewer holds an instant-speed play and nothing of the opponent's is on
/// the stack (their spells and triggers always stop: `stack_has_opp_spell`
/// in [`auto_advance_p0`]). One castable instant or a fetch land on the
/// table used to stop the game at every window of their turn — upkeep,
/// draw, both main phases, the edges of combat — up to ten presses of Space
/// a turn (2026-11-27 backlog read). Kept: their attack (the combat-trick
/// windows), their end step, and any window with the viewer's own spell on
/// the stack. The phase chart overrides per step (Always / Skip).
pub(crate) fn opponent_window_worth_a_stop(step: TurnStep, attacking: bool, stack_empty: bool) -> bool {
    !stack_empty
        || step == TurnStep::End
        || (attacking && matches!(step, TurnStep::DeclareAttackers | TurnStep::DeclareBlockers | TurnStep::FirstStrikeDamage))
}

#[cfg(test)]
mod turn_button_tests {
    use super::*;

    #[test]
    fn a_turn_button_arms_and_a_second_press_takes_it_back() {
        let mut ff = FastForward::default();
        assert!(ff.press(false, 4, TurnStep::DeclareBlockers, false), "armed while blocking");
        assert!(ff.armed());
        assert!(!ff.press(false, 4, TurnStep::DeclareBlockers, false), "and off again");
        assert!(!ff.armed());
        assert!(ff.press(true, 5, TurnStep::PreCombatMain, true));
        // Stopped on the way by an opponent's spell: pressing again goes on.
        assert!(ff.press(true, 5, TurnStep::PostCombatMain, true));
        assert_eq!(ff.end_turn, Some(5));
    }

    /// Next Turn pressed while the bot is acting is kept, and stops at your
    /// next main phase — also when pressed in your own, where the frame
    /// after the press used to disarm it before the pass came back.
    #[test]
    fn next_turn_waits_for_your_next_main_phase() {
        let mut ff = FastForward::default();
        ff.press(false, 4, TurnStep::PreCombatMain, false);
        assert!(!ff.next_turn_arrived(4, TurnStep::PreCombatMain, false), "their main phase");
        assert!(!ff.next_turn_arrived(5, TurnStep::Upkeep, true));
        assert!(ff.next_turn_arrived(5, TurnStep::PreCombatMain, true));

        let mut ff = FastForward::default();
        ff.press(false, 5, TurnStep::PreCombatMain, true);
        assert!(!ff.next_turn_arrived(5, TurnStep::PreCombatMain, true), "the main phase it was pressed in");
        assert!(ff.next_turn_arrived(7, TurnStep::PreCombatMain, true));
    }

    /// End Turn is about the turn it was pressed in: held over from the
    /// opponent's, it would skip your next one.
    #[test]
    fn end_turn_is_kept_only_for_the_turn_it_was_pressed_in() {
        let mut ff = FastForward::default();
        ff.press(true, 4, TurnStep::PreCombatMain, false);
        assert_eq!(ff.end_turn, Some(4), "turn 4's: `auto_advance_p0` drops it on turn 5");
        assert!(ff.press(true, 5, TurnStep::PreCombatMain, false), "a press on turn 5 arms anew, not off");
        assert_eq!(ff.end_turn, Some(5));
    }

    /// Every frame of the wait for an answer used to send another pass.
    #[test]
    fn auto_pass_sends_one_pass_per_view() {
        use bevy::ecs::change_detection::Tick;
        let mut gate = PassGate::default();
        let (first, second) = (Tick::new(1), Tick::new(2));
        assert!(gate.open(first, 0, 0.0));
        gate.sent_at = Some(0.0);
        assert!(!gate.open(first, 0, 0.1), "its answer is on the way");
        assert!(gate.open(second, 0, 0.2), "a new view: a new window");
        assert!(!gate.open(second, 1, 0.3), "the player's own action is on the way");
        assert!(gate.open(second, 1, 2.0), "no answer came");
    }
}

#[cfg(test)]
mod opponent_stop_tests {
    use super::*;

    #[test]
    fn an_opponents_turn_stops_for_their_attack_and_end_step_only() {
        let stops: Vec<TurnStep> = [
            TurnStep::Upkeep,
            TurnStep::Draw,
            TurnStep::PreCombatMain,
            TurnStep::BeginCombat,
            TurnStep::DeclareAttackers,
            TurnStep::EndCombat,
            TurnStep::PostCombatMain,
            TurnStep::End,
            TurnStep::Cleanup,
        ]
        .into_iter()
        .filter(|s| opponent_window_worth_a_stop(*s, false, true))
        .collect();
        assert_eq!(stops, [TurnStep::End], "no attack, empty stack");
        assert!(opponent_window_worth_a_stop(TurnStep::DeclareBlockers, true, true), "a combat trick");
        assert!(opponent_window_worth_a_stop(TurnStep::Upkeep, false, false), "the viewer's spell on the stack");
    }
}

#[cfg(test)]
mod pass_until_tests {
    use super::*;

    /// A pass-until armed on a step still ahead is due this turn, on one
    /// already behind next turn; past the due step (skipped) it has
    /// overshot, and so has a turn number that went backwards.
    #[test]
    fn pass_until_disarms_once_past_its_step() {
        let mut ff = FastForward::default();
        // Opponent's Main 1, turn 4: right-click Blockers. They don't attack.
        ff.arm_pass_until(TurnStep::DeclareBlockers, 4, TurnStep::PreCombatMain);
        assert!(!ff.pass_until_overshot(4, TurnStep::DeclareAttackers));
        assert!(ff.pass_until_overshot(4, TurnStep::EndCombat), "Blockers skipped");
        assert!(ff.pass_until_overshot(5, TurnStep::Upkeep), "certainly by the next turn");
        // Your Main 2, turn 4: right-click Upkeep — next turn's.
        ff.arm_pass_until(TurnStep::Upkeep, 4, TurnStep::PostCombatMain);
        assert!(!ff.pass_until_overshot(4, TurnStep::End));
        assert!(!ff.pass_until_overshot(5, TurnStep::Untap));
        assert!(ff.pass_until_overshot(5, TurnStep::Draw));
        assert!(ff.pass_until_overshot(1, TurnStep::Upkeep), "a rematch");
    }
}
