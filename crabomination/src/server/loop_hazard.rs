//! CR 104.4b / 733.4 — the bot must not start a mandatory loop of its own.
//! Gremlin Tamer under Secret Arcade: each Gremlin token is an enchantment,
//! so its arrival re-triggers Eerie without end and the engine's growth-loop
//! watch (`game/growth_loop.rs`) draws the game. The static scorer can't see
//! a loop that only resolution makes, so a pod candidate whose settled state
//! leaves a self-feeding token trigger (one whose own token re-triggers it)
//! is probed here and dropped. Commander games only; two-player play is
//! unchanged.

use crate::card::CardInstance;
use crate::card::TokenDefinition;
use crate::effect::{Effect, EventKind, EventScope, PlayerRef, Selector, StaticEffect, ZoneDest};
use crate::game::GameState;
use crate::game::types::{GameAction, StackItem};

/// The mandatory "a permanent enters → create a token for you" triggers on
/// `def`, as `(ability index, token)`. A self-ETB, a `may`, a per-turn cap or
/// a token handed to someone else can't loop on its own.
fn token_triggers(def: &crate::card::CardDefinition) -> Vec<(usize, &TokenDefinition)> {
    def.triggered_abilities
        .iter()
        .enumerate()
        .filter(|(_, t)| {
            t.event.kind == EventKind::EntersBattlefield
                && matches!(t.event.scope, EventScope::YourControl | EventScope::AnotherOfYours | EventScope::AnyPlayer)
                && !t.event.once_per_turn
        })
        .filter_map(|(i, t)| {
            let leaf = match &t.effect {
                Effect::Seq(steps) => steps.iter().find(|e| matches!(e, Effect::CreateToken { .. }))?,
                e => e,
            };
            match leaf {
                Effect::CreateToken { who: PlayerRef::You, definition, .. } => Some((i, &**definition)),
                _ => None,
            }
        })
        .collect()
}

fn seat_permanent_spells(state: &GameState, seat: usize) -> impl Iterator<Item = &CardInstance> {
    state.stack.iter().filter_map(move |item| match item {
        StackItem::Spell { card, caster, .. } if *caster == seat && card.definition.is_permanent() => Some(&**card),
        _ => None,
    })
}

/// Cheap gate: `seat` has (on the battlefield or as a spell) a source a
/// self-feeding loop could start from.
fn has_token_trigger(state: &GameState, seat: usize) -> bool {
    state
        .battlefield
        .iter()
        .chain(state.phased_out.iter())
        .filter(|c| c.controller == seat)
        .chain(seat_permanent_spells(state, seat))
        .any(|c| !token_triggers(&c.definition).is_empty())
}

/// True when one of `seat`'s token triggers would be re-triggered by its own
/// token. Probed on a clone: each permanent spell of `seat`'s on the stack is
/// minted as the permanent it becomes, then each trigger's token is minted
/// and its entry matched against the trigger with the engine's own matcher,
/// so layer-added types (Secret Arcade) are seen exactly as resolution would.
pub(super) fn self_feeding(state: &GameState, seat: usize) -> bool {
    if !has_token_trigger(state, seat) {
        return false;
    }
    let mut h = state.clone();
    // CR 702.26 — a phased-out permanent of the seat's comes back: Visitor
    // cast while Out of Time held Ganax primed the loop (32171 3 seats 1507).
    if h.phased_out.iter().any(|c| c.controller == seat) {
        let mut i = 0;
        while i < h.phased_out.len() {
            if h.phased_out[i].controller == seat {
                let c = h.phased_out.remove(i);
                h.phase_in_card(c);
            } else {
                i += 1;
            }
        }
    }
    let mut events = Vec::new();
    let spells: Vec<_> = seat_permanent_spells(state, seat)
        .map(|c| (c.definition.arc(), c.definition.room.is_some().then_some(c.split_cast == Some(1))))
        .collect();
    for (def, room_door) in spells {
        let id = h.mint_token_onto_battlefield(def, seat, false, &mut events);
        // CR 709.5d — a Room enters with the cast door unlocked.
        if let Some(right) = room_door {
            h.set_room_door_unlocked(id, right, &mut events);
        }
    }
    let sources: Vec<(crate::card::CardId, usize, TokenDefinition)> = h
        .battlefield
        .iter()
        .filter(|c| c.controller == seat)
        .flat_map(|c| token_triggers(&c.definition).into_iter().map(move |(i, t)| (c.id, i, t.clone())))
        .collect();
    for (src, idx, token) in sources {
        events.clear();
        let def = crate::game::effects::token_to_card_definition(&token);
        h.mint_token_onto_battlefield(def, seat, false, &mut events);
        let Some(source) = h.battlefield_find(src) else { continue };
        let spec = &source.definition.triggered_abilities[idx].event;
        let token_id = events.iter().find_map(|ev| match ev {
            crate::game::GameEvent::PermanentEntered { card_id } => Some(*card_id),
            _ => None,
        });
        let fires = |ev: &crate::game::GameEvent| {
            crate::game::effects::events::event_matches_spec(&h, ev, spec, source)
                && spec.filter.as_ref().is_none_or(|f| {
                    let mut c = crate::game::effects::EffectContext::for_trigger(source.id, seat, None, 0);
                    c.trigger_source = token_id.map(crate::game::effects::EntityRef::Card);
                    h.evaluate_predicate(f, &c)
                })
        };
        if events.iter().any(fires) {
            return true;
        }
    }
    false
}

/// A token-making trigger that isn't a one-shot self-ETB: the piece every
/// growing loop needs (Polyraptor's damage copy, an Eerie mint).
fn makes_tokens_repeatably(def: &crate::card::CardDefinition) -> bool {
    def.triggered_abilities.iter().any(|t| {
        let self_etb = t.event.kind == EventKind::EntersBattlefield && t.event.scope == EventScope::SelfSource;
        !(self_etb || t.event.once_per_turn)
            && t.effect.any_nested(&|e| matches!(e, Effect::CreateToken { .. } | Effect::CreateTokenCopyOf { .. }))
    })
}

/// Per-tick gate for the probes: a Commander seat with a repeatable token
/// trigger anywhere it could come from (battlefield, hand, graveyard, command
/// zone), a face-down permanent's real face included — turning a manifested
/// Ghostly Dancers up under Secret Arcade started the loop (pod sweep 182001,
/// four seats, decks 271/233/285/18, game 3). Off, the probes cost nothing.
/// Off past [`PROBE_BOARD_MAX`] too.
pub(super) fn watch(state: &GameState, seat: usize) -> bool {
    let p = &state.players[seat];
    !p.commanders.is_empty()
        && state.battlefield.len() < PROBE_BOARD_MAX
        && (state
            .battlefield
            .iter()
            .chain(state.phased_out.iter())
            .filter(|c| c.controller == seat)
            .chain(p.hand.iter())
            .chain(p.graveyard.iter())
            .chain(p.command.iter())
            .any(|c| {
                makes_tokens_repeatably(&c.definition)
                    || c.face_up_def.as_deref().is_some_and(makes_tokens_repeatably)
            })
            || exile_loop_piece_in_reach(state, seat)
            || spell_copy_loop_in_reach(state, seat)
            || self_return_loop_in_reach(state, seat))
}

/// An entering "return a creature card from your graveyard to the
/// battlefield" (Karmic Guide) in `seat`'s reach while a static shrinks
/// creatures: dead on arrival (Elesh Norn, Grand Cenobite), it is its own
/// legal target, and with no other creature card the loop is mandatory
/// (6 seats 32774 game 1333).
fn self_return_loop_in_reach(state: &GameState, seat: usize) -> bool {
    let p = &state.players[seat];
    let returns = |c: &CardInstance| {
        c.definition.is_creature()
            && c.definition.triggered_abilities.iter().any(|t| {
                t.event.kind == EventKind::EntersBattlefield
                    && t.event.scope == EventScope::SelfSource
                    && t.effect.any_nested(&|e| {
                        matches!(e, Effect::Move { what: Selector::TargetFiltered { filter, .. }, to: ZoneDest::Battlefield { .. } }
                            if filter.mentions_offboard_zone())
                    })
            })
    };
    p.hand.iter().chain(p.graveyard.iter()).chain(p.command.iter()).any(returns)
        && state.battlefield.iter().any(|c| {
            state.live_statics(c).iter().any(|s| matches!(s.effect.ungated(), StaticEffect::PumpPT { toughness, .. } if *toughness < 0))
        })
}

/// An entering "copy target instant or sorcery spell you control" beside a
/// spell that copies a permanent: Replication Technique demonstrated on Naru
/// Meha — each Naru token's entry copies the Technique still on the stack,
/// and under Twinning Staff 512 copies stacked (8 seats 32232 game 938).
fn spell_copy_loop_in_reach(state: &GameState, seat: usize) -> bool {
    let p = &state.players[seat];
    let copies_spells = |c: &CardInstance| {
        c.definition.triggered_abilities.iter().any(|t| {
            t.event.kind == EventKind::EntersBattlefield
                && t.event.scope == EventScope::SelfSource
                && t.effect.any_nested(&|e| {
                    matches!(e, Effect::CopySpell { .. } | Effect::CopySpellMayChooseTargets { .. } | Effect::CopySpellWithRiders { .. })
                })
        })
    };
    let copies_permanents = |c: &CardInstance| c.definition.effect.any_nested(&|e| matches!(e, Effect::CreateTokenCopyOf { .. }));
    state.battlefield.iter().filter(|c| c.controller == seat).chain(p.hand.iter()).chain(p.command.iter()).any(copies_spells)
        && p.hand.iter().chain(seat_permanent_spells(state, seat)).chain(state.stack.iter().filter_map(|item| match item {
            StackItem::Spell { card, caster, .. } if *caster == seat => Some(&**card),
            _ => None,
        })).any(copies_permanents)
}

/// A card whose exile returns by its own leave trigger (Worldgorger Dragon)
/// on `seat`'s side or in any graveyard: an Aura reanimating it loops with no
/// token at all — Animate Dead on Worldgorger drew a 6-seat pod on turn 23
/// (32231 6 seats game 1869).
fn exile_loop_piece_in_reach(state: &GameState, seat: usize) -> bool {
    let piece = |c: &CardInstance| {
        state.live_statics(c).iter().any(|s| matches!(s.effect, crate::effect::StaticEffect::ExileReturnIsLeaveTrigger))
    };
    state.battlefield.iter().filter(|c| c.controller == seat).chain(state.players[seat].hand.iter()).any(piece)
        || state.players.iter().flat_map(|p| p.graveyard.iter()).any(piece)
}

/// The board past which the probes stand down. One probe resolution re-reads
/// the layers over every permanent and a token trigger fired on a doubled board
/// mints hundreds more, so on a Food deck's ~900-permanent board one
/// main-phase decision took 100-150 s and the game 42 minutes (4-seat sweep
/// seed 925292). A loop started past this meets the board cap within a few
/// cycles anyway.
const PROBE_BOARD_MAX: usize = crate::recommend::MAX_BATTLEFIELD / 4;

/// Returns to one state (after a resolution) that read as a loop.
const PROBE_REPEATS: usize = 2;
/// Returns to one board under an ever deeper stack that read as a loop: each
/// Karmic Guide re-entry under Preston, the Vanisher leaves a copy trigger
/// waiting, so the whole state never repeats.
const PROBE_DEEPENINGS: usize = 12;
/// Passes per seat the resolution probe may spend.
const PROBE_PASSES_PER_SEAT: usize = 72;
/// Board growth that, with the stack never draining, reads as a loop.
const PROBE_GROWTH: usize = 24;
/// A grown probe whose stack reaches this depth is a loop at once: a copy
/// chain doubled per entry (Dualcaster Mage copies under Harmonic Prodigy)
/// quadruples its trigger batch each pass, and the 216 passes a 3-seat probe
/// may spend held one pod decision past 30 minutes (sweep seed 29741 game 52).
const PROBE_STACK_MAX: usize = 128;

/// A stack already this deep before the action is a running chain: probing
/// each candidate re-resolves the chain, and its verdict is the chain's, not
/// the action's. Displacer Kitten blinking Etali per free cast stood at
/// 115-206 items; each pass of the deciding seat probed it at ~1 s and the
/// game took 1,388 s (pod 31133 / 6 / 572).
const PRE_STACK_MAX: usize = PROBE_STACK_MAX / 4;

/// What resolving a stack to empty showed.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Probe {
    /// A CR 104.4b draw, or a stack that never drained while the board grew
    /// by [`PROBE_GROWTH`].
    Loop,
    /// The stack emptied (or the game ended decided).
    Drained,
    /// Out of budget without growth, or the engine refused a step.
    Unknown,
}

/// Resolve `g` in place with every seat passing and each ask answered by the
/// asked seat's policy.
fn resolve_probe(g: &mut GameState, w: &super::bot::EvalWeights) -> Probe {
    in_lookahead(|| resolve_probe_inner(g, w))
}

thread_local! {
    /// Set while a probe or a bot lookahead plays a cloned game forward. Its
    /// asks are answered by the bot policy, which would probe again for every
    /// gain pick it meets: a probe per candidate per pass, nested, held one
    /// 3-seat pod decision past 25 minutes (sweep seed 2942155).
    static LOOKAHEAD: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// A bot's "this action loops" verdicts for the current turn, as
/// `(turn, seat, action)`. A dropped candidate is offered again at every
/// priority: a Second Harvest over ~240 Equipment tokens (Hammer of Nazahn)
/// resolved into 480 triggers per probe, ~3.9 s, 131 times in one game (pod
/// seed 30311, 6 seats, game 824 — 250 of its 570 s).
#[derive(Clone, Debug, Default)]
pub struct LoopMemo(Vec<(u32, usize, GameAction)>);

impl LoopMemo {
    #[cfg(test)]
    pub(super) fn len(&self) -> usize {
        self.0.len()
    }
}

thread_local! {
    /// The deciding bot's [`LoopMemo`], lent for one decision by [`with_memo`].
    static MEMO: std::cell::RefCell<Option<LoopMemo>> = const { std::cell::RefCell::new(None) };
}

/// Lend `memo` to the probes for one decision (the bot's own, so a verdict
/// never crosses games or seats' bots); entries from an earlier turn drop.
pub(super) fn with_memo<T>(memo: &mut LoopMemo, turn: u32, f: impl FnOnce() -> T) -> T {
    memo.0.retain(|(t, _, _)| *t == turn);
    let lent = MEMO.with(|m| m.replace(Some(std::mem::take(memo))));
    let out = f();
    *memo = MEMO.with(|m| std::mem::replace(&mut *m.borrow_mut(), lent)).unwrap_or_default();
    out
}

/// Whether `seat`'s `action` was already judged a loop this turn. Not inside
/// a lookahead: a hypothetical board's verdict is not the real one's.
pub(super) fn known_loop(state: &GameState, seat: usize, action: &GameAction) -> bool {
    !LOOKAHEAD.get()
        && MEMO.with(|m| {
            m.borrow()
                .as_ref()
                .is_some_and(|m| m.0.iter().any(|(t, s, a)| *t == state.turn_number && *s == seat && a == action))
        })
}

/// Record that `seat`'s `action` loops this turn (outside lookaheads).
pub(super) fn note_loop(state: &GameState, seat: usize, action: &GameAction) {
    if !LOOKAHEAD.get() {
        MEMO.with(|m| {
            if let Some(m) = m.borrow_mut().as_mut() {
                m.0.push((state.turn_number, seat, action.clone()));
            }
        });
    }
}

/// Run `f` as a lookahead: [`entry_starts_loop`] stands down inside it.
pub(super) fn in_lookahead<T>(f: impl FnOnce() -> T) -> T {
    let was = LOOKAHEAD.replace(true);
    let out = f();
    LOOKAHEAD.set(was);
    out
}

fn resolve_probe_inner(g: &mut GameState, w: &super::bot::EvalWeights) -> Probe {
    let board0 = g.battlefield.len();
    // Tokens minted, not board size: Eloise under March of the Machines
    // investigates into a 0/0 Clue that dies and investigates again, so the
    // board never grows while the loop runs (sweep seed 11232, game 28).
    let minted = |g: &GameState| g.players.iter().map(|p| p.tokens_created_this_turn as usize).sum::<usize>();
    let minted0 = minted(g);
    let grew = |g: &GameState| g.battlefield.len() >= board0 + PROBE_GROWTH || minted(g) >= minted0 + PROBE_GROWTH;
    // CR 104.4b — a mandatory loop that neither grows nor drains comes back
    // to the same state: Worldgorger Dragon under Animate Dead. Sampled after
    // each resolution; a finite chain changes a count every time.
    let board_key = |g: &GameState| {
        let mut h = std::hash::DefaultHasher::new();
        std::hash::Hash::hash(&(g.battlefield.len(), g.exile.len(), minted(g)), &mut h);
        for p in g.players.iter() {
            std::hash::Hash::hash(&(p.life, p.hand.len(), p.graveyard.len(), p.library.len()), &mut h);
        }
        std::hash::Hasher::finish(&h)
    };
    let mut seen: Vec<(u64, usize)> = Vec::new();
    for _ in 0..PROBE_PASSES_PER_SEAT * g.players.len() {
        if g.is_game_over() {
            return if matches!(g.game_over, Some(None)) { Probe::Loop } else { Probe::Drained };
        }
        if g.stack.is_empty() && g.pending_decision.is_none() {
            return Probe::Drained;
        }
        if (g.stack.len() >= PROBE_STACK_MAX || g.battlefield.len() >= PROBE_BOARD_MAX) && grew(g) {
            return Probe::Loop;
        }
        let action = match g.pending_decision.as_ref() {
            Some(p) => {
                let who = p.acting_player();
                GameAction::SubmitDecision(super::bot::decide_pending_policy(g, who, w, &p.decision, false))
            }
            None => GameAction::PassPriority,
        };
        let shape = (g.stack.len(), g.battlefield.len());
        if g.perform_action_inner(action).is_err() {
            return Probe::Unknown;
        }
        if shape != (g.stack.len(), g.battlefield.len()) {
            let now = (board_key(g), g.stack.len());
            if seen.iter().filter(|&&k| k == now).count() >= PROBE_REPEATS {
                return Probe::Loop;
            }
            let depths = || seen.iter().filter(|(k, _)| *k == now.0).map(|(_, d)| *d).chain([now.1]);
            if depths().count() > PROBE_DEEPENINGS && depths().zip(depths().skip(1)).all(|(a, b)| a < b) {
                return Probe::Loop;
            }
            seen.push(now);
        }
    }
    // Not "no shallower than it began": a loop under a Room spell and two
    // cast triggers settles at depth 2 below their 3 (seed 4600500 game 4).
    if !g.stack.is_empty() && grew(g) { Probe::Loop } else { Probe::Unknown }
}

/// Resolve `g` toward an empty stack as [`resolve_probe`] does (every seat
/// passing, each ask answered by policy), for a caller that reads the result.
pub(super) fn drain(g: &mut GameState, w: &super::bot::EvalWeights) {
    resolve_probe(g, w);
}

/// Resolve `post` (an action's settled state): a loop already running — Polyraptor cast beside Marauding Raptor, a Room door
/// returning Ghostly Dancers under Secret Arcade. A finite cascade drains.
#[cfg(test)]
fn resolution_loops(post: &GameState, w: &super::bot::EvalWeights) -> bool {
    !post.stack.is_empty() && resolve_probe(&mut post.clone(), w) == Probe::Loop
}

/// Whether firing one of `seat`'s repeatable token triggers on the quiet
/// board `g` (stack empty) loops: Marauding Raptor beside Polyraptor waits
/// for the first damage, Secret Arcade beside Gremlin Tamer for the next
/// enchantment. One probe per distinct trigger; a targeted one is skipped.
fn primed(g: &GameState, seat: usize, w: &super::bot::EvalWeights) -> bool {
    let mut seen: Vec<(&str, usize)> = Vec::new();
    // A death-fed table ping (Last Laugh) beside a damage-fed copier
    // (Polyraptor): each ping copies every copier and the last one a copier
    // survives kills the originals, whose deaths ping again — 565 Polyraptors
    // and 3,223 pending pings board-capped a 6-seat pod (32261 game 53). The
    // ping is probed as many times as the frailest copier takes to die (<= 6).
    let pings = g
        .battlefield
        .iter()
        .filter(|c| c.controller == seat && makes_tokens_repeatably(&c.definition) && g.computed_is_creature(c))
        .filter_map(|c| g.computed_permanent(c.id).map(|cp| cp.toughness.clamp(1, 6) as usize))
        .min()
        .unwrap_or(0);
    for c in g.battlefield.iter().filter(|c| c.controller == seat) {
        for (i, t) in c.definition.triggered_abilities.iter().enumerate() {
            let self_etb = t.event.kind == EventKind::EntersBattlefield && t.event.scope == EventScope::SelfSource;
            // A step / turn trigger fires once at its step, never off its own
            // result; a loop it feeds runs through a listener probed here on its
            // own. Iridescent Hornbeetle under Doubling Season minted to the cap
            // in every candidate's probe (pod 32240 6 seats 632: 244 s).
            let turn_based = matches!(t.event.kind, EventKind::StepBegins(_) | EventKind::TurnBegins);
            let mints = t.effect.any_nested(&|e| matches!(e, Effect::CreateToken { .. } | Effect::CreateTokenCopyOf { .. }));
            let ping = pings > 0
                && matches!(t.event.kind, EventKind::PermanentDied | EventKind::CreatureDied)
                && t.effect.any_nested(&|e| matches!(e, Effect::DealDamage { .. }));
            if self_etb
                || turn_based
                || t.event.once_per_turn
                || t.effect.requires_target()
                || !(mints || ping)
                || seen.contains(&(c.definition.name, i))
            {
                continue;
            }
            seen.push((c.definition.name, i));
            let mut h = g.clone();
            for _ in 0..if mints { 1 } else { pings } {
                h.push_stack(
                    crate::game::types::TriggerPush::new(c.id, seat, t.effect.clone())
                        .trigger_source(Some(crate::game::effects::EntityRef::Permanent(c.id)))
                        .build(),
                );
            }
            if resolve_probe(&mut h, w) == Probe::Loop {
                return true;
            }
        }
    }
    false
}

/// The action that settled `pre` into `post` leaves a loop running or primed
/// that `pre` didn't have.
pub(super) fn sets_up_loop(pre: &GameState, post: &GameState, seat: usize, w: &super::bot::EvalWeights) -> bool {
    if pre.stack.len() >= PRE_STACK_MAX {
        return false;
    }
    let mut g = post.clone();
    match resolve_probe(&mut g, w) {
        Probe::Loop => true,
        Probe::Unknown => false,
        Probe::Drained => {
            if g.is_game_over() || !g.stack.is_empty() || !primed(&g, seat, w) {
                false
            } else {
                !(pre.stack.is_empty() && primed(pre, seat, w))
            }
        }
    }
}

/// Whether putting `def` onto the battlefield under `seat` (a "put any
/// number of them onto the battlefield" pick — Gishath's reveal) starts or
/// primes a mandatory loop: Polyraptor beside Marauding Raptor. Commander
/// seats only; the probe runs only when the card or the seat could feed one.
pub(crate) fn entry_starts_loop(
    state: &GameState,
    seat: usize,
    def: &std::sync::Arc<crate::card::CardDefinition>,
    w: &super::bot::EvalWeights,
) -> bool {
    if LOOKAHEAD.get()
        || state.players[seat].commanders.is_empty()
        || !(makes_tokens_repeatably(def) || watch(state, seat))
    {
        return false;
    }
    let mut h = state.clone();
    let mut events = Vec::new();
    h.mint_token_onto_battlefield(def.clone(), seat, false, &mut events);
    h.dispatch_triggers_for_events(&events);
    sets_up_loop(state, &h, seat, w)
}

/// The last gate on any pod action but a pass, an answer or a combat
/// declaration: one that starts or primes a mandatory loop is declined. The
/// finalist and Room pickers ask first; this catches the rest — Marina's
/// door flip or a sink's activation priming Secret Arcade under Ghostly
/// Dancers (seed 4600500).
pub(super) fn action_starts_loop(
    state: &GameState,
    seat: usize,
    step: &super::bot::BotStep,
    w: &super::bot::EvalWeights,
) -> bool {
    if matches!(
        step.action,
        GameAction::PassPriority
            | GameAction::SubmitDecision(_)
            | GameAction::DeclareAttackers(_)
            | GameAction::DeclareBlockers(_)
    ) {
        return false;
    }
    // Past `PROBE_BOARD_MAX` only the resolution probe stands down; the static
    // self-feeding check is one clone. Archon of Sun's Grace cast under
    // Enchanted Evening beside a 468-Swarm seat drew an 8-seat pod (each
    // Pegasus an enchantment; 32101 game 334) — the loop met the CR 104.4b
    // draw, not the board cap.
    if arms_drain_loop(state, seat, step) {
        return true;
    }
    let probe = watch(state, seat) || targets_repeat_minter(state, seat, &step.action);
    if !probe && !static_watch(state, seat, &step.action) {
        return false;
    }
    let owned;
    let post = match step.settled.as_deref() {
        Some(g) => g,
        None => match GameState::accept_on(state, step.action.clone()) {
            Some(g) => {
                owned = g;
                &owned
            }
            None => return false,
        },
    };
    starts_loop(state, post, seat) || probe && sets_up_loop(state, post, seat, w)
}

/// CR 104.4b / 303.4f — whether `seat`'s trigger `eff` from `source`, aimed
/// at the graveyard card `target`, resolves into a mandatory loop: Animate
/// Dead returned by Worldgorger Dragon's leave re-took the Dragon with
/// another creature card in a graveyard, and its controller may choose that
/// one (the 165th's 32231 6 seats 1869 shape). Commander seats with a loop
/// piece in reach; not inside a probe.
pub(crate) fn trigger_target_loops(
    state: &GameState,
    seat: usize,
    source: crate::card::CardId,
    eff: &Effect,
    target: &crate::game::Target,
) -> bool {
    let &crate::game::Target::Permanent(id) = target else { return false };
    if LOOKAHEAD.get()
        || state.stack.len() >= PRE_STACK_MAX
        || !state.players.iter().any(|p| p.graveyard.iter().any(|c| c.id == id))
        || !watch(state, seat)
    {
        return false;
    }
    let mut h = state.clone();
    h.push_stack(
        crate::game::types::TriggerPush::new(source, seat, eff.clone())
            .target(Some(target.clone()))
            .trigger_source(Some(crate::game::effects::EntityRef::Permanent(source)))
            .build(),
    );
    resolve_probe(&mut h, &super::bot::EvalWeights::default()) == Probe::Loop
}

/// CR 104.4b — a drain pair: a mandatory "whenever you gain life, an opponent
/// loses life" trigger (Vito, Sanguine Bond) beside a mandatory "whenever an
/// opponent loses life, you gain life" one (Exquisite Blood) on `seat`'s side,
/// a spell of `seat`'s on its way counting.
fn drain_pair(state: &GameState, seat: usize) -> bool {
    let (mut gain, mut loss) = (false, false);
    let sources = state.battlefield.iter().filter(|c| c.controller == seat).chain(seat_permanent_spells(state, seat));
    for t in sources.flat_map(|c| c.definition.triggered_abilities.iter()) {
        if t.event.once_per_turn || matches!(t.effect, Effect::MayDo { .. }) {
            continue;
        }
        gain |= drain_gain_side(t);
        loss |= t.event.kind == EventKind::LifeLost
            && t.event.scope == EventScope::OpponentControl
            && t.effect.any_nested(&|e| matches!(e, Effect::GainLife { who, .. } if is_you(who)));
    }
    gain && loss
}

fn drain_gain_side(t: &crate::effect::TriggeredAbility) -> bool {
    t.event.kind == EventKind::LifeGained
        && t.event.scope == EventScope::YourControl
        && t.effect.any_nested(&|e| matches!(e, Effect::LoseLife { who, .. } if !is_you(who)))
}

fn is_you(who: &Selector) -> bool {
    matches!(who, Selector::You | Selector::Player(PlayerRef::You))
}

/// A drain pair whose loop no death can end: a live opponent can't lose
/// (Platinum Angel) or gains back what `seat` gains (Wedding Ring), so the
/// first life gained or lost draws the game.
fn drain_loop_armed(state: &GameState, seat: usize) -> bool {
    drain_pair(state, seat)
        && state.opponents_of(seat).into_iter().any(|o| state.player_cant_lose_game(o) || mirrors_gains(state, o))
}

/// `o` controls a mandatory "whenever an opponent gains life, you gain that
/// much" (Wedding Ring): Vito's drain on `o` is repaid each cycle — 2,199 life
/// against 68 drew a 7-seat pod (32350 game 77). Its filter is not read.
fn mirrors_gains(state: &GameState, o: usize) -> bool {
    state.battlefield.iter().filter(|c| c.controller == o).flat_map(|c| c.definition.triggered_abilities.iter()).any(|t| {
        t.event.kind == EventKind::LifeGained
            && t.event.scope == EventScope::OpponentControl
            && !t.event.once_per_turn
            && !matches!(t.effect, Effect::MayDo { .. })
            && t.effect.any_nested(&|e| matches!(e, Effect::GainLife { who, .. } if is_you(who)))
    })
}

/// Whether casting `action`'s card arms a drain loop `state` didn't have:
/// Vito cast beside Exquisite Blood against a Platinum Angel seat drew a
/// 6-seat pod at 639 life (pod sweep 32315, seed 3237410), Sanguine Bond with
/// Bloodthirsty Conqueror against Darksteel Angel an 8-seat one (32312 game
/// 1701). Commander seats only.
fn arms_drain_loop(state: &GameState, seat: usize, step: &super::bot::BotStep) -> bool {
    let piece = |d: &crate::card::CardDefinition| {
        d.triggered_abilities.iter().any(|t| drain_gain_side(t) || t.event.kind == EventKind::LifeLost)
    };
    if state.players[seat].commanders.is_empty()
        || !step.action.cast_card_id().and_then(|id| state.find_card_anywhere(id)).is_some_and(|c| piece(&c.definition))
        || drain_loop_armed(state, seat)
    {
        return false;
    }
    match step.settled.as_deref() {
        Some(g) => drain_loop_armed(g, seat),
        None => GameState::accept_on(state, step.action.clone()).is_some_and(|g| drain_loop_armed(&g, seat)),
    }
}

/// [`watch`] for a card the action reaches outside `seat`'s zones: Reanimate
/// on another seat's Polyraptor beside that seat's Aether Flash (each entering
/// copy is dealt 2) drew an 8-seat pod (32244 game 1783).
fn targets_repeat_minter(state: &GameState, seat: usize, action: &GameAction) -> bool {
    let (target, more) = action.targets();
    !state.players[seat].commanders.is_empty()
        && state.battlefield.len() < PROBE_BOARD_MAX
        && target.into_iter().chain(more).any(|t| match t {
            crate::game::Target::Permanent(id) => {
                state.find_card_anywhere(*id).is_some_and(|c| makes_tokens_repeatably(&c.definition))
            }
            _ => false,
        })
}

/// [`action_starts_loop`]'s gate past [`PROBE_BOARD_MAX`]: a Commander seat
/// with a mandatory token trigger in play, or casting one.
fn static_watch(state: &GameState, seat: usize, action: &GameAction) -> bool {
    !state.players[seat].commanders.is_empty()
        && (has_token_trigger(state, seat)
            || action
                .cast_card_id()
                .and_then(|id| state.find_card_anywhere(id))
                .is_some_and(|c| !token_triggers(&c.definition).is_empty()))
}

/// Whether answering `seat`'s pending pick with `answer` starts or primes a
/// mandatory loop (the pick submitted on a clone, then resolved by policy).
/// Commander seats with a loop piece in reach; not inside a probe.
pub(super) fn pick_starts_loop(
    state: &GameState,
    seat: usize,
    answer: crate::decision::DecisionAnswer,
    w: &super::bot::EvalWeights,
) -> bool {
    !LOOKAHEAD.get()
        && state.stack.len() < PRE_STACK_MAX
        && watch(state, seat)
        && GameState::accept_on(state, GameAction::SubmitDecision(answer)).is_some_and(|post| sets_up_loop(state, &post, seat, w))
}

/// Whether answering an optional target ask with `answer` starts a mandatory
/// loop that declining it doesn't: Brago's blink returning Ganax beside
/// Draconic Visitor (each Treasure a Dragon) drew an 8-seat pod (release sweep
/// 31574, game 513). [`action_starts_loop`] passes every answer through.
pub(super) fn answer_starts_loop(
    state: &GameState,
    seat: usize,
    answer: &crate::decision::DecisionAnswer,
    decline: crate::decision::DecisionAnswer,
    w: &super::bot::EvalWeights,
) -> bool {
    if LOOKAHEAD.get() || state.stack.len() >= PRE_STACK_MAX || !watch(state, seat) {
        return false;
    }
    let loops = |a: crate::decision::DecisionAnswer| {
        GameState::accept_on(state, GameAction::SubmitDecision(a)).is_some_and(|post| sets_up_loop(state, &post, seat, w))
    };
    // The decline world declines the same source's later asks too: a second
    // Descendants' Fury trigger below answered yes inside the probe, so the
    // decline read as a loop as well and the yes went through (32264 7 seats
    // game 32: Draconic Visitor revealed beside Ganax).
    let source = state.pending_decision.as_ref().and_then(|p| match &p.decision {
        crate::decision::Decision::OptionalTrigger { source, .. }
        | crate::decision::Decision::ChooseTarget { source, .. } => Some(*source),
        _ => None,
    });
    loops(answer.clone()) && !{
        let was = DECLINED.replace(source);
        let out = loops(decline);
        DECLINED.set(was);
        out
    }
}

thread_local! {
    /// The source whose optional asks [`answer_starts_loop`]'s decline world
    /// declines throughout its probe.
    static DECLINED: std::cell::Cell<Option<crate::card::CardId>> = const { std::cell::Cell::new(None) };
}

/// Inside [`answer_starts_loop`]'s decline probe, the decline for a later
/// optional ask from the declined source.
pub(super) fn declined_in_probe(decision: &crate::decision::Decision) -> Option<crate::decision::DecisionAnswer> {
    use crate::decision::{Decision, DecisionAnswer};
    let declined = DECLINED.get()?;
    match decision {
        Decision::OptionalTrigger { source, .. } if *source == declined => Some(DecisionAnswer::Bool(false)),
        Decision::ChooseTarget { source, optional: true, .. } if *source == declined => Some(DecisionAnswer::DeclineTarget),
        _ => None,
    }
}

/// Whether taking the action that settled `pre` into `post` starts (or sets
/// up) a loop `seat` can't stop: the board becomes self-feeding, or already
/// was and the action brings in another permanent.
pub(super) fn starts_loop(pre: &GameState, post: &GameState, seat: usize) -> bool {
    if pre.players[seat].commanders.is_empty() || !has_token_trigger(post, seat) || !self_feeding(post, seat) {
        return false;
    }
    !self_feeding(pre, seat) || seat_permanent_spells(post, seat).count() > seat_permanent_spells(pre, seat).count()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::types::{GameAction, TurnStep};
    use crate::mana::Color;

    fn arcade_game() -> (GameState, crate::card::CardId) {
        let mut g = crate::game::multi_player_game(3);
        g.seat_commanders(0, vec![crate::catalog::grizzly_bears()]);
        g.active_player_idx = 0;
        g.step = TurnStep::PreCombatMain;
        g.priority.player_with_priority = 0;
        let room = g.add_card_to_battlefield(0, crate::catalog::secret_arcade_dusty_parlor());
        (g, room)
    }

    /// CR 104.4b — Vito cast beside Exquisite Blood while a live opponent
    /// can't lose (Platinum Angel) arms a drain loop no death ends: the first
    /// life gained draws the game. Declined; without the Angel it's the combo.
    #[test]
    fn vito_beside_exquisite_blood_against_platinum_angel_is_a_loop() {
        let mut g = crate::game::multi_player_game(3);
        g.seat_commanders(0, vec![crate::catalog::grizzly_bears()]);
        g.active_player_idx = 0;
        g.step = TurnStep::PreCombatMain;
        g.priority.player_with_priority = 0;
        g.add_card_to_battlefield(0, crate::catalog::exquisite_blood());
        let vito = g.add_card_to_hand(0, crate::catalog::vito_thorn_of_the_dusk_rose());
        g.players[0].mana_pool.add(Color::Black, 3);
        let cast = super::super::bot::BotStep::plain(GameAction::CastSpell {
            card_id: vito,
            target: None,
            additional_targets: Vec::new(),
            mode: None,
            x_value: None,
        });
        let w = super::super::bot::EvalWeights::default();
        assert!(!action_starts_loop(&g, 0, &cast, &w), "every opponent can lose: the loop ends in a win");
        g.add_card_to_battlefield(2, crate::catalog::platinum_angel());
        assert!(action_starts_loop(&g, 0, &cast, &w), "seat 2 can't lose: the loop never ends");
    }

    /// CR 104.4b — an opponent whose Wedding Ring gains back each drain is as
    /// unkillable as a Platinum Angel seat (32350 7 seats game 77).
    #[test]
    fn vito_beside_exquisite_blood_against_a_wedding_ring_is_a_loop() {
        let mut g = crate::game::multi_player_game(3);
        g.seat_commanders(0, vec![crate::catalog::grizzly_bears()]);
        g.active_player_idx = 0;
        g.step = TurnStep::PreCombatMain;
        g.priority.player_with_priority = 0;
        g.add_card_to_battlefield(0, crate::catalog::exquisite_blood());
        let vito = g.add_card_to_hand(0, crate::catalog::vito_thorn_of_the_dusk_rose());
        g.players[0].mana_pool.add(Color::Black, 3);
        let cast = super::super::bot::BotStep::plain(GameAction::CastSpell {
            card_id: vito,
            target: None,
            additional_targets: Vec::new(),
            mode: None,
            x_value: None,
        });
        let w = super::super::bot::EvalWeights::default();
        assert!(!action_starts_loop(&g, 0, &cast, &w));
        g.add_card_to_battlefield(1, crate::catalog::wedding_ring());
        assert!(action_starts_loop(&g, 0, &cast, &w), "seat 1 gains back every drain");
    }

    /// CR 104.4b — Gremlin Tamer cast under an unlocked Secret Arcade enters
    /// as an enchantment, and every Gremlin after it does too: the bot sees
    /// the loop before casting. Without the Arcade the same cast is fine.
    #[test]
    fn casting_gremlin_tamer_under_secret_arcade_is_a_loop() {
        let (mut g, room) = arcade_game();
        let tamer = g.add_card_to_hand(0, crate::catalog::gremlin_tamer());
        g.players[0].mana_pool.add(Color::White, 1);
        g.players[0].mana_pool.add(Color::Blue, 1);
        let cast = GameAction::CastSpell {
            card_id: tamer,
            target: None,
            additional_targets: Vec::new(),
            mode: None,
            x_value: None,
        };
        let locked = GameState::accept_on(&g, cast.clone()).expect("castable");
        assert!(!starts_loop(&g, &locked, 0), "a locked Arcade adds no type");
        g.set_room_door_unlocked(room, false, &mut Vec::new());
        let post = GameState::accept_on(&g, cast).expect("castable");
        assert!(starts_loop(&g, &post, 0));
    }

    /// CR 104.4b — Animate Dead on Worldgorger Dragon with no other creature
    /// card in a graveyard: the Dragon's entry exiles the Aura, its leave
    /// returns it, and the Aura must take the Dragon again — no token, no
    /// growth (32231 6 seats game 1869 drew on turn 23). Bug fix. A duel
    /// seat isn't probed (two-player play is unchanged).
    #[test]
    fn animate_dead_on_a_lone_worldgorger_dragon_is_a_loop() {
        let cast_loops = |commander: bool| {
            let mut g = crate::game::multi_player_game(4);
            if commander {
                g.seat_commanders(0, vec![crate::catalog::grizzly_bears()]);
            }
            g.active_player_idx = 0;
            g.step = TurnStep::PreCombatMain;
            g.priority.player_with_priority = 0;
            g.add_card_to_graveyard(0, crate::catalog::worldgorger_dragon());
            let aura = g.add_card_to_hand(0, crate::catalog::animate_dead());
            g.players[0].mana_pool.add(Color::Black, 2);
            let cast = GameAction::CastSpell {
                card_id: aura,
                target: None,
                additional_targets: Vec::new(),
                mode: None,
                x_value: None,
            };
            let step = crate::server::bot::BotStep::plain(cast);
            action_starts_loop(&g, 0, &step, &crate::server::bot::EvalWeights::default())
        };
        assert!(cast_loops(true));
        assert!(!cast_loops(false));
    }

    /// CR 104.4b — Karmic Guide against an opposing Elesh Norn, no other
    /// creature card in its graveyard: dead on arrival, it must return itself
    /// without end — cast or reanimated, and with Preston's copy triggers
    /// deepening the stack (6 seats 32774 game 1333 drew at 1,424). Another
    /// creature card breaks the chain.
    #[test]
    fn karmic_guide_under_an_opposing_elesh_norn_is_a_loop() {
        let loops = |norn: bool, preston: bool, bear: bool, reanimated: bool| {
            let mut g = crate::game::multi_player_game(4);
            for seat in 0..4 {
                g.seat_commanders(seat, vec![crate::catalog::serra_angel()]);
                g.players[seat].wants_ui = true;
            }
            g.active_player_idx = 0;
            g.step = TurnStep::PreCombatMain;
            g.priority.player_with_priority = 0;
            if norn {
                g.add_card_to_battlefield(1, crate::catalog::elesh_norn_grand_cenobite());
            }
            if preston {
                g.add_card_to_battlefield(0, crate::catalog::preston_the_vanisher());
            }
            if bear {
                g.add_card_to_graveyard(0, crate::catalog::grizzly_bears());
            }
            let guide = crate::catalog::karmic_guide();
            let (card_id, target) = if reanimated {
                let guide = g.add_card_to_graveyard(0, guide);
                (g.add_card_to_hand(0, crate::catalog::reanimate()), Some(crate::game::Target::Permanent(guide)))
            } else {
                (g.add_card_to_hand(0, guide), None)
            };
            for c in Color::ALL {
                g.players[0].mana_pool.add(c, 5);
            }
            let cast = GameAction::CastSpell { card_id, target, additional_targets: Vec::new(), mode: None, x_value: None };
            let step = crate::server::bot::BotStep::plain(cast);
            action_starts_loop(&g, 0, &step, &crate::server::bot::EvalWeights::default())
        };
        assert!(loops(true, false, false, false));
        assert!(loops(true, true, false, false));
        assert!(loops(true, false, false, true));
        assert!(!loops(false, true, false, false), "alive on arrival");
        assert!(!loops(true, false, true, false), "a Bear to return instead");
    }

    /// CR 104.4b — Replication Technique demonstrated on Naru Meha: the copy's
    /// token enters and copies the Technique still on the stack, whose copy
    /// makes two more Naru under Twinning Staff (8 seats 32232 game 938, 512
    /// copies stacked). Bug fix. The same demonstrate on a vanilla is fine.
    #[test]
    fn demonstrating_replication_technique_on_naru_meha_is_a_loop() {
        let yes_loops = |naru: bool| {
            let mut g = crate::game::multi_player_game(4);
            g.seat_commanders(0, vec![crate::catalog::grizzly_bears()]);
            g.players[0].wants_ui = true;
            g.active_player_idx = 0;
            g.step = TurnStep::PreCombatMain;
            g.priority.player_with_priority = 0;
            let def = if naru { crate::catalog::naru_meha_master_wizard() } else { crate::catalog::grizzly_bears() };
            let host = g.add_card_to_battlefield(0, def);
            g.add_card_to_battlefield(0, crate::catalog::twinning_staff());
            let spell = g.add_card_to_hand(0, crate::catalog::replication_technique());
            g.players[0].mana_pool.add(Color::Blue, 5);
            g.perform_action(GameAction::CastSpell {
                card_id: spell,
                target: Some(crate::game::Target::Permanent(host)),
                additional_targets: Vec::new(),
                mode: None,
                x_value: None,
            })
            .expect("castable");
            for _ in 0..12 {
                if g.pending_decision.as_ref().is_some_and(|pd| pd.acting_player() == 0) {
                    let yes = crate::decision::DecisionAnswer::Bool(true);
                    let no = crate::decision::DecisionAnswer::Bool(false);
                    let loops = answer_starts_loop(&g, 0, &yes, no.clone(), &crate::server::bot::EvalWeights::default());
                    use crate::server::bot::Bot;
                    let pick = crate::server::bot::HeuristicBot::new().next_action(&g, 0);
                    assert_eq!(loops, pick == Some(GameAction::SubmitDecision(no)), "the bot declines exactly the loop");
                    return loops;
                }
                g.perform_action(GameAction::PassPriority).expect("pass");
            }
            panic!("never asked to demonstrate");
        };
        assert!(yes_loops(true));
        assert!(!yes_loops(false));
    }

    /// CR 601.2c — the repeat-minter watch reads the targets of every cast
    /// variant: a flashback cast naming another seat's Polyraptor is the
    /// Reanimate shape (32244 8 seats game 1783), and it read only `CastSpell`.
    #[test]
    fn a_flashback_cast_at_a_repeat_minter_is_watched() {
        let mut g = crate::game::multi_player_game(4);
        g.seat_commanders(0, vec![crate::catalog::grizzly_bears()]);
        let raptor = g.add_card_to_graveyard(1, crate::catalog::polyraptor());
        let at = Some(crate::game::Target::Permanent(raptor));
        let plain = GameAction::CastSpell { card_id: crate::card::CardId(9_999), target: at.clone(), additional_targets: vec![], mode: None, x_value: None };
        let flashback = GameAction::CastFlashback { card_id: crate::card::CardId(9_999), target: at, additional_targets: vec![], mode: None, x_value: None };
        assert!(targets_repeat_minter(&g, 0, &plain));
        assert!(targets_repeat_minter(&g, 0, &flashback));
    }

    /// CR 104.4b / 603.2c — two Descendants' Fury triggers (two damaged
    /// players): the first's yes reveals Draconic Visitor beside Ganax (each
    /// Treasure a Dragon). The decline world declines the second as well, so
    /// the bot declines; the second's in-probe yes made both answers loop
    /// (32264 7 seats game 32 drew). Bug fix.
    #[test]
    fn a_second_fury_trigger_does_not_mask_the_first_ones_loop() {
        use crate::game::types::{Attack, AttackTarget};
        use crate::server::bot::Bot;
        let mut g = crate::game::multi_player_game(3);
        g.seat_commanders(0, vec![crate::catalog::grizzly_bears()]);
        g.players[0].wants_ui = true;
        g.players[0].library.clear();
        g.add_card_to_library(0, crate::catalog::draconic_visitor());
        g.add_card_to_battlefield(0, crate::catalog::ganax_astral_hunter());
        g.add_card_to_battlefield(0, crate::catalog::descendants_fury());
        let a = g.add_card_to_battlefield(0, crate::catalog::shivan_dragon());
        let b = g.add_card_to_battlefield(0, crate::catalog::shivan_dragon());
        g.clear_sickness(a);
        g.clear_sickness(b);
        g.active_player_idx = 0;
        g.priority.player_with_priority = 0;
        g.step = TurnStep::DeclareAttackers;
        g.perform_action(GameAction::DeclareAttackers(vec![
            Attack { attacker: a, target: AttackTarget::Player(1) },
            Attack { attacker: b, target: AttackTarget::Player(2) },
        ]))
        .expect("attack");
        let mut bot = crate::server::bot::HeuristicBot::new();
        for _ in 0..200 {
            if let Some(pd) = g.pending_decision.as_ref()
                && pd.acting_player() == 0
                && matches!(pd.decision, crate::decision::Decision::OptionalTrigger { .. })
            {
                let (yes, no) = (crate::decision::DecisionAnswer::Bool(true), crate::decision::DecisionAnswer::Bool(false));
                assert_eq!(g.stack.len(), 1, "the other Fury trigger waits below");
                assert!(answer_starts_loop(&g, 0, &yes, no.clone(), &crate::server::bot::EvalWeights::default()));
                assert_eq!(bot.next_action(&g, 0), Some(GameAction::SubmitDecision(no)));
                return;
            }
            let who = g.pending_decision.as_ref().map_or(g.priority.player_with_priority, |p| p.acting_player());
            let step = bot.next_action(&g, who).expect("an action");
            g.perform_action(step).expect("legal");
        }
        panic!("never asked to sacrifice");
    }

    /// CR 104.4b / 702.26 — Draconic Visitor cast while Out of Time holds
    /// Ganax phased out loops once Ganax phases in (each Treasure a Dragon):
    /// 32171 3 seats game 1507 drew at 400 Dragons.
    #[test]
    fn a_draconic_visitor_beside_a_phased_out_ganax_is_a_loop() {
        let mut g = crate::game::multi_player_game(3);
        g.seat_commanders(0, vec![crate::catalog::grizzly_bears()]);
        g.active_player_idx = 0;
        g.step = TurnStep::PreCombatMain;
        g.priority.player_with_priority = 0;
        let ganax = g.add_card_to_battlefield(0, crate::catalog::ganax_astral_hunter());
        let pos = g.battlefield.iter().position(|c| c.id == ganax).unwrap();
        let c = g.battlefield.remove(pos);
        g.phased_out.push(c);
        let visitor = g.add_card_to_hand(0, crate::catalog::draconic_visitor());
        g.players[0].mana_pool.add(Color::Red, 5);
        let cast = GameAction::CastSpell { card_id: visitor, target: None, additional_targets: Vec::new(), mode: None, x_value: None };
        let post = GameState::accept_on(&g, cast).expect("castable");
        assert!(starts_loop(&g, &post, 0));
    }

    /// CR 104.4b — Reanimate on an opponent's Polyraptor beside their Aether
    /// Flash: each entering copy is dealt 2 and copies again (8 seats 32244
    /// game 1783). The card is in no zone of the caster's, so `watch` was off.
    #[test]
    fn reanimating_a_polyraptor_into_aether_flash_is_a_loop() {
        let mut g = crate::game::multi_player_game(3);
        g.seat_commanders(0, vec![crate::catalog::grizzly_bears()]);
        g.active_player_idx = 0;
        g.step = TurnStep::PreCombatMain;
        g.priority.player_with_priority = 0;
        g.add_card_to_battlefield(1, crate::catalog::aether_flash());
        let raptor = g.add_card_to_graveyard(1, crate::catalog::polyraptor());
        let reanimate = g.add_card_to_hand(0, crate::catalog::reanimate());
        g.players[0].mana_pool.add(Color::Black, 1);
        let step = crate::server::bot::BotStep {
            action: GameAction::CastSpell {
                card_id: reanimate,
                target: Some(crate::game::Target::Permanent(raptor)),
                additional_targets: Vec::new(),
                mode: None,
                x_value: None,
            },
            settled: None,
        };
        assert!(!watch(&g, 0));
        assert!(action_starts_loop(&g, 0, &step, &crate::server::bot::EvalWeights::default()));
    }

    /// CR 104.4b — Archon of Sun's Grace cast under Enchanted Evening (each
    /// Pegasus an enchantment) is declined past `PROBE_BOARD_MAX` too: beside
    /// a 468-Swarm seat the static check was off and the loop drew an 8-seat
    /// pod (32101 game 334).
    #[test]
    fn archon_under_enchanted_evening_is_a_loop_on_a_big_board() {
        let mut g = crate::game::multi_player_game(3);
        g.seat_commanders(0, vec![crate::catalog::grizzly_bears()]);
        g.active_player_idx = 0;
        g.step = TurnStep::PreCombatMain;
        g.priority.player_with_priority = 0;
        g.add_card_to_battlefield(0, crate::catalog::enchanted_evening());
        for _ in 0..PROBE_BOARD_MAX {
            g.add_card_to_battlefield(1, crate::catalog::forest());
        }
        let archon = g.add_card_to_hand(0, crate::catalog::archon_of_suns_grace());
        g.players[0].mana_pool.add(Color::White, 4);
        let step = crate::server::bot::BotStep {
            action: GameAction::CastSpell { card_id: archon, target: None, additional_targets: Vec::new(), mode: None, x_value: None },
            settled: None,
        };
        assert!(!watch(&g, 0), "past the probe bound");
        assert!(action_starts_loop(&g, 0, &step, &crate::server::bot::EvalWeights::default()));
    }

    /// CR 709.5d / 104.4b — casting Secret Arcade (it enters with that door
    /// unlocked) under Ghostly Dancers sets the loop up too.
    #[test]
    fn casting_secret_arcade_under_ghostly_dancers_is_a_loop() {
        let mut g = crate::game::multi_player_game(3);
        g.seat_commanders(0, vec![crate::catalog::grizzly_bears()]);
        g.active_player_idx = 0;
        g.step = TurnStep::PreCombatMain;
        g.priority.player_with_priority = 0;
        g.add_card_to_battlefield(0, crate::catalog::ghostly_dancers());
        let room = g.add_card_to_hand(0, crate::catalog::secret_arcade_dusty_parlor());
        g.players[0].mana_pool.add(Color::White, 5);
        let cast = GameAction::CastSpell {
            card_id: room,
            target: None,
            additional_targets: Vec::new(),
            mode: None,
            x_value: None,
        };
        let post = GameState::accept_on(&g, cast).expect("castable");
        assert!(starts_loop(&g, &post, 0));
    }

    /// CR 104.4b — Polyraptor cast beside Marauding Raptor: each copy enters,
    /// is dealt 2, and copies itself. Only resolution shows it; the probe
    /// does, and a plain creature cast is no loop.
    #[test]
    fn polyraptor_beside_marauding_raptor_resolves_into_a_loop() {
        let (mut g, _) = arcade_game();
        g.add_card_to_battlefield(0, crate::catalog::marauding_raptor());
        let poly = g.add_card_to_hand(0, crate::catalog::polyraptor());
        let bear = g.add_card_to_hand(0, crate::catalog::grizzly_bears());
        g.players[0].mana_pool.add(Color::Green, 8);
        let w = crate::server::bot::EvalWeights::default();
        let cast = |id| GameAction::CastSpell { card_id: id, target: None, additional_targets: Vec::new(), mode: None, x_value: None };
        let post = GameState::accept_on(&g, cast(poly)).expect("castable");
        assert!(resolution_loops(&post, &w));
        let post = GameState::accept_on(&g, cast(bear)).expect("castable");
        assert!(!resolution_loops(&post, &w));
    }

    /// CR 104.4b — Dualcaster Mage flashed in over Face Yourself (copy each of
    /// your creatures) under Harmonic Prodigy: every copy of the spell copies
    /// every Mage, and each Mage's doubled ETB copies the spell again. The
    /// probe calls it a loop as soon as the grown stack is deep; spending its
    /// whole pass budget held one decision past 30 minutes (sweep seed 29741,
    /// game 52).
    #[test]
    fn a_doubling_copy_chain_reads_as_a_loop_while_the_stack_is_shallow() {
        let (mut g, _) = arcade_game();
        g.add_card_to_battlefield(0, crate::catalog::harmonic_prodigy());
        let face = g.add_card_to_hand(0, crate::catalog::face_yourself());
        let mage = g.add_card_to_hand(0, crate::catalog::dualcaster_mage());
        g.players[0].mana_pool.add(Color::Red, 10);
        let w = crate::server::bot::EvalWeights::default();
        let cast = |id, target| GameAction::CastSpell { card_id: id, target, additional_targets: Vec::new(), mode: None, x_value: None };
        let post = GameState::accept_on(&g, cast(face, Some(crate::game::Target::Player(0)))).expect("castable");
        let mut post = GameState::accept_on(&post, cast(mage, None)).expect("flash");
        assert_eq!(resolve_probe(&mut post, &w), Probe::Loop);
        assert!(post.stack.len() < 8 * PROBE_STACK_MAX, "stopped early: stack {}", post.stack.len());
    }

    /// CR 104.4b — Marauding Raptor cast beside Polyraptor starts nothing yet,
    /// but primes the loop for Polyraptor's first damage; a plain creature
    /// primes nothing.
    #[test]
    fn marauding_raptor_beside_polyraptor_sets_up_a_loop() {
        let (mut g, _) = arcade_game();
        g.add_card_to_battlefield(0, crate::catalog::polyraptor());
        let raptor = g.add_card_to_hand(0, crate::catalog::marauding_raptor());
        let bear = g.add_card_to_hand(0, crate::catalog::grizzly_bears());
        g.players[0].mana_pool.add(Color::Red, 2);
        g.players[0].mana_pool.add(Color::Green, 2);
        let w = crate::server::bot::EvalWeights::default();
        let cast = |id| GameAction::CastSpell { card_id: id, target: None, additional_targets: Vec::new(), mode: None, x_value: None };
        let post = GameState::accept_on(&g, cast(raptor)).expect("castable");
        assert!(!resolution_loops(&post, &w), "nothing loops yet");
        assert!(sets_up_loop(&g, &post, 0, &w));
        let post = GameState::accept_on(&g, cast(bear)).expect("castable");
        assert!(!sets_up_loop(&g, &post, 0, &w));
    }

    /// PERF guard — a chain already `PRE_STACK_MAX` deep is not re-probed per
    /// candidate (pod 31133 / 6 / 572: 1,388 s → 17 s, the game unchanged).
    #[test]
    fn a_deep_running_chain_is_not_re_probed() {
        let (mut g, _) = arcade_game();
        let poly = g.add_card_to_battlefield(0, crate::catalog::polyraptor());
        let raptor = g.add_card_to_hand(0, crate::catalog::marauding_raptor());
        g.players[0].mana_pool.add(Color::Red, 2);
        g.players[0].mana_pool.add(Color::Green, 2);
        let w = crate::server::bot::EvalWeights::default();
        let cast = GameAction::CastSpell { card_id: raptor, target: None, additional_targets: Vec::new(), mode: None, x_value: None };
        let post = GameState::accept_on(&g, cast).expect("castable");
        let mut deep = g.clone();
        for _ in 0..PRE_STACK_MAX {
            deep.push_stack(crate::game::types::TriggerPush::new(poly, 0, Effect::Noop).build());
        }
        assert!(sets_up_loop(&g, &post, 0, &w), "probed from a quiet stack");
        assert!(!sets_up_loop(&deep, &post, 0, &w), "not from a deep one");
    }

    /// CR 104.4b — turning a manifested Ghostly Dancers face up under an
    /// unlocked Secret Arcade, with a creature spell of yours on the stack,
    /// starts the loop: the gate read only the face-down 2/2 and let it through
    /// (pod sweep 182001, decks 271/233/285/18, game 3).
    #[test]
    fn turning_ghostly_dancers_face_up_under_secret_arcade_is_a_loop() {
        let (mut g, room) = arcade_game();
        g.set_room_door_unlocked(room, false, &mut Vec::new());
        let dancers = g.add_card_to_graveyard(0, crate::catalog::ghostly_dancers());
        let manifest = Effect::ManifestFromGraveyard {
            who: PlayerRef::Seat(0),
            filter: crate::card::SelectionRequirement::Creature,
        };
        let ctx = crate::game::effects::EffectContext::for_ability(room, 0, None);
        g.resolve_effect(&manifest, &ctx).expect("manifest");
        assert!(g.battlefield_find(dancers).is_some_and(|c| c.face_down));
        let bear = g.add_card_to_hand(0, crate::catalog::grizzly_bears());
        g.players[0].mana_pool.add(Color::Green, 2);
        g.perform_action(GameAction::CastSpell { card_id: bear, target: None, additional_targets: Vec::new(), mode: None, x_value: None })
            .expect("bear on the stack");
        g.priority.player_with_priority = 0;
        g.players[0].mana_pool.add(Color::White, 5);
        let w = crate::server::bot::EvalWeights::default();
        let up = crate::server::bot::BotStep::plain(GameAction::TurnFaceUp { card_id: dancers });
        assert!(action_starts_loop(&g, 0, &up, &w));
    }

    /// CR 104.4b — a Polyraptor put onto the battlefield beside Marauding
    /// Raptor (Gishath's "any number of Dinosaur cards" reveal) loops; the
    /// bot's library pick leaves it out, a plain Dinosaur goes in.
    #[test]
    fn a_revealed_polyraptor_beside_marauding_raptor_stays_in_the_library() {
        let (mut g, _) = arcade_game();
        g.add_card_to_battlefield(0, crate::catalog::marauding_raptor());
        let w = crate::server::bot::EvalWeights::default();
        let poly = std::sync::Arc::new(crate::catalog::polyraptor());
        let bear = std::sync::Arc::new(crate::catalog::grizzly_bears());
        assert!(entry_starts_loop(&g, 0, &poly, &w));
        assert!(!entry_starts_loop(&g, 0, &bear, &w));
        // Inside a probe or a lookahead the gate stands down: a nested probe
        // per candidate per pass hung a pod decision (sweep seed 2942155).
        assert!(!in_lookahead(|| entry_starts_loop(&g, 0, &poly, &w)));
        assert!(entry_starts_loop(&g, 0, &poly, &w), "the flag is restored");
        let p = g.add_card_to_library(0, crate::catalog::polyraptor());
        let b = g.add_card_to_library(0, crate::catalog::grizzly_bears());
        let cands = vec![(p, "Polyraptor".to_string()), (b, "Grizzly Bears".to_string())];
        let answer = crate::server::bot::decide_choose_cards_for_test(&w, &g, 0, crate::decision::PickValue::Gain, &cands, 0, 2);
        assert_eq!(answer, crate::decision::DecisionAnswer::Cards(vec![b]));
        // The in-sim policy (`eval_modes: false`) is a lookahead too: an
        // attack sim's gain pick probed every candidate and held a 6-seat
        // sweep block past 20 minutes (seed 2943032).
        let ask = crate::decision::Decision::ChooseCards {
            source: crate::card::CardId(0),
            prompt: String::new(),
            candidates: cands,
            min: 0,
            max: 2,
            eligible: None,
            value: crate::decision::PickValue::Gain,
        };
        let pick = |eval| crate::server::bot::decide_pending_policy(&g, 0, &w, &ask, eval);
        assert_eq!(pick(true), crate::decision::DecisionAnswer::Cards(vec![b]));
        assert!(matches!(pick(false), crate::decision::DecisionAnswer::Cards(c) if c.contains(&p)), "no probe in a sim");
    }

    /// CR 104.4b — a Draconic Visitor put from hand beside Ganax (Minion of
    /// the Mighty's pack tactics) loops: each Dragon's Treasure becomes a
    /// Dragon. The hand pick takes the plain Dragon (pod seed 10893).
    #[test]
    fn a_draconic_visitor_beside_ganax_stays_in_hand() {
        let (mut g, _) = arcade_game();
        g.add_card_to_battlefield(0, crate::catalog::ganax_astral_hunter());
        let w = crate::server::bot::EvalWeights::default();
        let v = g.add_card_to_hand(0, crate::catalog::draconic_visitor());
        let d = g.add_card_to_hand(0, crate::catalog::shivan_dragon());
        let cands = vec![(v, "Draconic Visitor".to_string()), (d, "Shivan Dragon".to_string())];
        let answer = crate::server::bot::decide_choose_cards_for_test(&w, &g, 0, crate::decision::PickValue::Gain, &cands, 0, 2);
        assert_eq!(answer, crate::decision::DecisionAnswer::Cards(vec![d]));
    }

    /// CR 104.4b — Brago's "exile any number of target nonland permanents you
    /// control, then return them" beside Ganax and Draconic Visitor: a
    /// returning Dragon makes a Treasure that is a Dragon, which makes another.
    /// The bot leaves the optional slots empty rather than draw the game
    /// (release sweep 31574, 8 seats, game 513).
    #[test]
    fn a_blink_that_restarts_a_dragon_loop_takes_no_targets() {
        let (mut g, _) = arcade_game();
        let w = crate::server::bot::EvalWeights::default();
        g.players[0].wants_ui = true;
        g.add_card_to_battlefield(0, crate::catalog::ganax_astral_hunter());
        g.add_card_to_battlefield(0, crate::catalog::draconic_visitor());
        let brago = g.add_card_to_battlefield(0, crate::catalog::brago_king_eternal());
        g.clear_sickness(brago);
        g.step = TurnStep::DeclareAttackers;
        let attack = crate::game::types::Attack { attacker: brago, target: crate::game::types::AttackTarget::Player(1) };
        g.declare_attackers(vec![attack]).expect("attack");
        let mut asked = false;
        for _ in 0..400 {
            if g.is_game_over() || g.step == TurnStep::EndCombat {
                break;
            }
            if let Some(p) = g.pending_decision.as_ref() {
                let who = p.acting_player();
                asked |= matches!(p.decision, crate::decision::Decision::ChooseTarget { optional: true, .. });
                let answer = crate::server::bot::decide_pending_policy(&g, who, &w, &p.decision, true);
                g.perform_action(GameAction::SubmitDecision(answer)).expect("answer");
            } else if !g.stack.is_empty() {
                g.perform_action(GameAction::PassPriority).expect("pass");
            } else {
                g.advance_step(Vec::new()).expect("advance");
            }
        }
        assert!(asked, "Brago's slots were offered");
        assert!(!g.is_game_over(), "no CR 104.4b draw");
        assert_eq!(g.step, TurnStep::EndCombat, "the trigger resolved without starting the loop");
    }

    /// CR 104.4b — unlocking Secret Arcade under a Gremlin Tamer sets the loop
    /// up (any later permanent starts it); once set up, a permanent spell
    /// starts it and an instant doesn't.
    #[test]
    fn unlocking_secret_arcade_under_gremlin_tamer_is_a_loop() {
        let (mut g, room) = arcade_game();
        g.add_card_to_battlefield(0, crate::catalog::gremlin_tamer());
        g.players[0].mana_pool.add(Color::White, 5);
        let unlock = GameAction::UnlockRoomDoor { card_id: room, right: false };
        let post = GameState::accept_on(&g, unlock).expect("unlockable");
        assert!(starts_loop(&g, &post, 0));
        assert!(!self_feeding(&g, 0));
        assert!(self_feeding(&post, 0));
    }

    /// CR 104.4b — Godo + Helm of the Host banks a combat for every fresh
    /// token's first attack, so a Commander bot that keeps swinging into a
    /// wall never ends its turn. Past the per-turn cap it attacks only when
    /// forced; under the cap the same board attacks.
    #[test]
    fn a_commander_bot_stops_attacking_after_a_dozen_combats() {
        use crate::server::bot::HeuristicBot;
        use crate::server::bot::Bot as _;
        let mut g = crate::game::multi_player_game(3);
        g.seat_commanders(0, vec![crate::catalog::grizzly_bears()]);
        g.active_player_idx = 0;
        g.step = TurnStep::DeclareAttackers;
        g.priority.player_with_priority = 0;
        let angel = g.add_card_to_battlefield(0, crate::catalog::serra_angel());
        g.clear_sickness(angel);
        let attacks = |g: &GameState| match HeuristicBot::new().next_action(g, 0).expect("bot acts") {
            GameAction::DeclareAttackers(a) => a.len(),
            other => panic!("expected DeclareAttackers, got {other:?}"),
        };
        g.combat_phases_this_turn = 2;
        assert_eq!(attacks(&g), 1, "an open board is attacked");
        g.combat_phases_this_turn = 13;
        assert_eq!(attacks(&g), 0, "the thirteenth combat is skipped");
    }

    /// CR 104.4b — a cast judged a loop is remembered for the turn, so the
    /// next priority skips its probe (a Second Harvest cascade re-probed 131
    /// times, 250 s of one pod game); a new turn probes again.
    #[test]
    fn a_loop_verdict_is_remembered_for_the_turn() {
        use crate::server::bot::Bot as _;
        use crate::server::bot::HeuristicBot;
        let (mut g, room) = arcade_game();
        g.set_room_door_unlocked(room, false, &mut Vec::new());
        let tamer = g.add_card_to_hand(0, crate::catalog::gremlin_tamer());
        g.players[0].mana_pool.add(Color::White, 1);
        g.players[0].mana_pool.add(Color::Blue, 1);
        let mut bot = HeuristicBot::new();
        let casts_tamer = |a: Option<GameAction>| matches!(a, Some(GameAction::CastSpell { card_id, .. }) if card_id == tamer);
        assert!(!casts_tamer(bot.next_action(&g, 0)));
        assert_eq!(bot.loop_memo().len(), 1);
        assert!(!casts_tamer(bot.next_action(&g, 0)), "the remembered verdict still drops the cast");
        assert_eq!(bot.loop_memo().len(), 1, "no second probe, no second entry");
        g.turn_number += 1;
        bot.next_action(&g, 0);
        assert_eq!(bot.loop_memo().len(), 1, "last turn's verdict is dropped, this turn's recorded");
    }

    /// CR 104.4b — March of the Machines beside Eloise, Nephalia Sleuth: every
    /// Clue is a 0/0 that dies and investigates again. The board never grows,
    /// so the probe counts minted tokens (sweep seed 11232, game 28).
    #[test]
    fn casting_march_of_the_machines_beside_eloise_primes_a_loop() {
        let mut g = crate::game::multi_player_game(3);
        g.seat_commanders(0, vec![crate::catalog::grizzly_bears()]);
        g.active_player_idx = 0;
        g.step = TurnStep::PreCombatMain;
        g.priority.player_with_priority = 0;
        g.add_card_to_battlefield(0, crate::catalog::eloise_nephalia_sleuth());
        g.add_card_to_battlefield(0, crate::catalog::grizzly_bears());
        let march = g.add_card_to_hand(0, crate::catalog::march_of_the_machines());
        g.players[0].mana_pool.add(Color::Blue, 4);
        let w = crate::server::bot::EvalWeights::default();
        let cast = GameAction::CastSpell { card_id: march, target: None, additional_targets: Vec::new(), mode: None, x_value: None };
        let post = GameState::accept_on(&g, cast).expect("castable");
        assert!(sets_up_loop(&g, &post, 0, &w));
    }
    /// CR 104.4b — an end-step mint is not a primed loop: Iridescent
    /// Hornbeetle's Insects for 300 counters, each heard by Soul Warden, read
    /// as a loop in every candidate's probe (pod 32240 6 seats 632: 244 s), so
    /// the action that put the counters there read as setting one up.
    #[test]
    fn an_end_step_mint_is_not_primed() {
        let mut g = crate::game::multi_player_game(3);
        g.seat_commanders(0, vec![crate::catalog::grizzly_bears()]);
        g.active_player_idx = 0;
        g.step = TurnStep::PreCombatMain;
        g.priority.player_with_priority = 0;
        g.add_card_to_battlefield(0, crate::catalog::iridescent_hornbeetle());
        g.add_card_to_battlefield(0, crate::catalog::soul_warden());
        let turn = g.turn_number;
        g.own_p1p1_counters.push((turn, 0, 300));
        assert!(!primed(&g, 0, &crate::server::bot::EvalWeights::default()));
    }

    /// CR 104.4b — Etali, Primal Storm's headless free cast put Marauding
    /// Raptor beside its controller's Polyraptor: the first damage to it drew
    /// a 6-seat pod (32260 game 944). The Raptor stays exiled; with no
    /// Polyraptor it is cast.
    #[test]
    fn an_etali_free_cast_declines_a_raptor_that_primes_polyraptor() {
        use crate::card::SelectionRequirement;
        use crate::effect::{Effect, PlayerRef, Selector, Value};
        let cast = |poly: bool| {
            let mut g = crate::game::multi_player_game(3);
            g.seat_commanders(0, vec![crate::catalog::grizzly_bears()]);
            g.active_player_idx = 0;
            g.step = TurnStep::PreCombatMain;
            if poly {
                g.add_card_to_battlefield(0, crate::catalog::polyraptor());
            }
            g.players[0].library.clear();
            let raptor = g.add_card_to_library(0, crate::catalog::marauding_raptor());
            let etali = g.add_card_to_battlefield(0, crate::catalog::etali_primal_storm());
            let body = Effect::Seq(vec![
                Effect::ExileTopOfLibrary {
                    who: Selector::Player(PlayerRef::You),
                    amount: Value::Const(1),
                    link_to_source: false,
                    face_down: false,
                },
                Effect::CastExiledFree { what: Selector::ExiledThisResolution { filter: SelectionRequirement::Any } },
            ]);
            let ctx = crate::game::effects::EffectContext::for_trigger(etali, 0, None, 0);
            let mut events = Vec::new();
            g.run_effect(&body, &ctx, &mut events).expect("resolves");
            !g.exile.iter().any(|c| c.id == raptor)
        };
        assert!(!cast(true), "Polyraptor beside it: declined");
        assert!(cast(false), "no loop: cast");
    }

    /// CR 104.4b — Last Laugh cast beside Polyraptor: every death pings each
    /// creature, each ping copies every Polyraptor, and the fifth kills the
    /// originals, whose deaths ping again (32261 6 seats game 53: 565
    /// Polyraptors, 3,223 pending pings). Bug fix. Beside a Bear it's fine.
    #[test]
    fn last_laugh_beside_polyraptor_primes_a_loop() {
        let cast_loops = |poly: bool| {
            let mut g = crate::game::multi_player_game(3);
            g.seat_commanders(0, vec![crate::catalog::grizzly_bears()]);
            g.active_player_idx = 0;
            g.step = TurnStep::PreCombatMain;
            g.priority.player_with_priority = 0;
            for player in g.players.iter_mut().take(3) {
                player.life = 200;
            }
            let def = if poly { crate::catalog::polyraptor() } else { crate::catalog::grizzly_bears() };
            g.add_card_to_battlefield(0, def);
            let laugh = g.add_card_to_hand(0, crate::catalog::last_laugh());
            g.players[0].mana_pool.add(Color::Black, 4);
            let cast = GameAction::CastSpell { card_id: laugh, target: None, additional_targets: Vec::new(), mode: None, x_value: None };
            let step = crate::server::bot::BotStep::plain(cast);
            action_starts_loop(&g, 0, &step, &crate::server::bot::EvalWeights::default())
        };
        assert!(cast_loops(true));
        assert!(!cast_loops(false));
    }

    /// CR 104.4b — a trigger's graveyard target picked through the off-board
    /// modal skips a card that resolves into a mandatory loop: Guardian
    /// Scalelord's attack return took Draconic Visitor beside Ganax (each
    /// Treasure a Dragon, each Dragon a Treasure) and drew a game the seat led
    /// 20-10 (2 seats 32366 game 1267). Bug fix.
    #[test]
    fn a_trigger_graveyard_pick_skips_a_loop_piece() {
        use crate::server::bot::Bot;
        let mut g = crate::game::multi_player_game(3);
        g.seat_commanders(0, vec![crate::catalog::grizzly_bears()]);
        g.players[0].wants_ui = true;
        g.active_player_idx = 0;
        g.priority.player_with_priority = 0;
        g.add_card_to_battlefield(0, crate::catalog::ganax_astral_hunter());
        let lord = g.add_card_to_battlefield(0, crate::catalog::guardian_scalelord());
        g.clear_sickness(lord);
        g.battlefield_find_mut(lord).unwrap().add_counters(crate::card::CounterType::PlusOnePlusOne, 3);
        let visitor = g.add_card_to_graveyard(0, crate::catalog::draconic_visitor());
        let shivan = g.add_card_to_graveyard(0, crate::catalog::shivan_dragon());
        g.step = TurnStep::DeclareAttackers;
        g.perform_action(GameAction::DeclareAttackers(vec![crate::game::Attack {
            attacker: lord,
            target: crate::game::AttackTarget::Player(1),
        }]))
        .expect("attack");
        let Some(crate::decision::Decision::ChooseCards { candidates, .. }) = g.pending_decision.as_ref().map(|pd| &pd.decision)
        else {
            panic!("the off-board modal: {:?}", g.pending_decision.as_ref().map(|pd| &pd.decision))
        };
        assert!(candidates.iter().any(|(id, _)| *id == visitor), "Draconic Visitor is a legal target");
        let pick = crate::server::bot::HeuristicBot::new().next_action(&g, 0);
        assert_eq!(pick, Some(GameAction::SubmitDecision(crate::decision::DecisionAnswer::Cards(vec![shivan]))));
    }

    /// CR 104.4b / 303.4f — Animate Dead beside Worldgorger Dragon and another
    /// creature card: its entry pick (cast, or returned from the Dragon's
    /// exile) may take the other card, and a Commander seat does, so the game
    /// goes on (the auto pick took the Dragon every time: a loop). Bug fix.
    #[test]
    fn a_returning_animate_dead_takes_another_card_over_worldgorger() {
        let mut g = crate::game::multi_player_game(3);
        g.seat_commanders(0, vec![crate::catalog::grizzly_bears()]);
        g.active_player_idx = 0;
        g.step = TurnStep::PreCombatMain;
        g.priority.player_with_priority = 0;
        g.add_card_to_graveyard(0, crate::catalog::worldgorger_dragon());
        let bears = g.add_card_to_graveyard(0, crate::catalog::grizzly_bears());
        let aura = g.add_card_to_hand(0, crate::catalog::animate_dead());
        g.players[0].mana_pool.add(Color::Black, 2);
        g.perform_action(GameAction::CastSpell {
            card_id: aura,
            target: None,
            additional_targets: Vec::new(),
            mode: None,
            x_value: None,
        })
        .expect("castable");
        for _ in 0..60 {
            if g.stack.is_empty() || g.is_game_over() {
                break;
            }
            g.perform_action(GameAction::PassPriority).expect("pass");
        }
        assert!(!g.is_game_over(), "no CR 104.4b draw");
        assert!(g.battlefield.iter().any(|c| c.id == bears), "the Aura took the Bears");
    }
}
