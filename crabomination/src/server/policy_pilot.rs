//! The policy pilot: every decision made by the net's policy head over the
//! complete move list — phase 2 of "the net makes every decision"
//! (`ML_NOTES` 2026-10-31).
//!
//! A decision is a set of candidate moves from [`decision_menu::menu`], each
//! scored by the policy head over the state it leads to plus the decision's
//! kind row (`PlayNet::forward_policy_kind`). The pilot plays the best (or
//! samples at a temperature). Nothing else is consulted: no heuristic
//! picker, no sims, no search.
//!
//! # Combat, one creature at a time
//!
//! Declaration sets are exponential in the board (the move list caps them
//! at 256), so a declaration is built by steps: from the set so far, the
//! candidates are "declare it as is" and "add one more" (one attacker at one
//! target; one blocker on one attacker, or a pair where only a pair is legal
//! — menace). Each successor is the real engine state of declaring that set,
//! so no hypothetical encoding or new features are needed. A step's kind is
//! the declaration's.
//!
//! # Candidate states
//!
//! Every candidate is scored from one determinized copy of the position
//! per decision (hidden zones redealt — no peeking at the next card), a
//! mulligan as the hand put back, a block settled through combat damage;
//! see [`candidate_state`]. The recorder builds its rows the same way, so
//! training and play read the same states.
//!
//! # Imitation rows
//!
//! [`record`] turns any pilot's move into the rows the policy pilot scores:
//! one over the move list for a plain decision, one per step for a
//! declaration (the pilot's set built a member at a time, each step's target
//! every member still to add — uniform, since the order is ours — and the
//! last step's target "stop"). Rows go through `decision_capture`'s buffer
//! with their kind, so `selfplay_train` takes them like any decision row.
//! Candidate lists are sampled down to [`ROW_CANDIDATES`] with the target
//! kept, which the trainer's window then never cuts.

use rand::SeedableRng;
use rand::rngs::StdRng;
use rand::seq::SliceRandom;

use crate::card::CardId;
use crabomination_nn::ActionRef;
use crate::game::types::TurnStep;
use crate::game::{Attack, AttackTarget, GameAction, GameState};

use super::bot::{Bot, EvalWeights};
use super::decision_capture::{self, Provenance};
use super::decision_menu::{self, Kind};
use super::mcts::is_declaration;

/// Most candidates one recorded row carries (the trainer's
/// `POLICY_MAX_CANDIDATES`).
pub const ROW_CANDIDATES: usize = 8;

impl Kind {
    /// The kind's row in the policy head's kind table (below
    /// `crabomination_nn::POLICY_KINDS`). Stable: a trained table is read
    /// by these numbers.
    pub fn index(self) -> u8 {
        match self {
            Kind::Priority => 0,
            Kind::Attack => 1,
            Kind::Block => 2,
            Kind::Prompt(p) => match p {
                "ChooseTarget" => 3,
                "ChooseMode" => 4,
                "ChooseColor" => 5,
                "Scry" => 6,
                "Discard" => 7,
                "SearchLibrary" => 8,
                "OptionalTrigger" => 9,
                "PutOnLibrary" => 10,
                "Mulligan" => 11,
                "ChooseCreatureType" => 12,
                "ChooseCreatureTypePair" => 13,
                "NameCard" => 14,
                "CoinFlip" => 15,
                "DieRoll" => 16,
                "CommanderRedirect" => 17,
                "CombatDamageOrder" => 18,
                "ChooseModes" => 19,
                "Learn" => 20,
                "OrderTriggers" => 21,
                "DivideDamage" => 22,
                "AssignCombatDamage" => 23,
                "ChooseLegendToKeep" => 24,
                "ChooseAmount" => 25,
                "ChooseOption" => 26,
                "ChooseCards" => 27,
                _ => 31,
            },
        }
    }
}

/// One member of a declaration being built.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Member {
    Attack(Attack),
    Block(CardId, CardId),
}

fn declaration(kind: Kind, set: &[Member]) -> GameAction {
    if kind == Kind::Attack {
        GameAction::DeclareAttackers(
            set.iter().filter_map(|m| if let Member::Attack(a) = m { Some(*a) } else { None }).collect(),
        )
    } else {
        GameAction::DeclareBlockers(
            set.iter().filter_map(|m| if let Member::Block(b, a) = m { Some((*b, *a)) } else { None }).collect(),
        )
    }
}

/// The state a decision's candidates are scored from: `g` with every
/// hidden zone redealt (both libraries, the opponent's hand — the search's
/// `determinize_hidden`) and the engine's random stream reseeded. One base
/// per decision, shared by its candidates, so they differ by the move, not
/// the sample. Without it a successor read the real next card (after "take
/// a mulligan", the next seven).
fn hidden_safe(g: &GameState, seat: usize, salt: u64) -> GameState {
    let mut h = g.clone();
    super::bot::determinize_hidden(&mut h, seat, salt);
    h.rng.reseed(salt ^ 0x9E37_79B9_7F4A_7C15);
    h
}

/// A candidate's successor, from a [`hidden_safe`] base: the engine state
/// after the move, except:
///
/// * **A mulligan** is the base with the hand put back in the library — a
///   fixed stand-in, so the head learns "is this hand worth keeping" rather
///   than scoring one random redraw.
/// * **A block** is settled through combat damage with both players passing
///   (its worth is who dies). Prompts in the settle take the engine's default
///   answer, so the net still makes the seat's choices.
/// * **A cast or an activation** in a priority window is settled until its
///   stack item resolves, the opponent passing: on the stack it has done
///   nothing (an imitation pilot otherwise acted where its teacher passed).
///   The settle stops at any prompt the resolution raises, so the seat's
///   own choices stay the head's.
/// * **An attack** is settled the same way after the defender's blocks from
///   the unscored heuristic (the search playouts' opponent model): an
///   attack's worth is how it is blocked.
fn candidate_state(base: &GameState, seat: usize, kind: Kind, a: &GameAction) -> Option<GameState> {
    use crate::decision::DecisionAnswer;
    if kind == Kind::Prompt("Mulligan")
        && matches!(a, GameAction::SubmitDecision(DecisionAnswer::TakeMulligan | DecisionAnswer::SerumPowder(_)))
    {
        let mut h = base.clone();
        while !h.players[seat].hand.is_empty() {
            let c = h.players[seat].hand.remove(0);
            h.players[seat].library.push(c);
        }
        return Some(h);
    }
    let mut next = base.clone();
    let depth = next.stack.len();
    next.perform_action(a.clone()).ok()?;
    if kind == Kind::Priority && next.stack.len() > depth {
        settle_stack(&mut next, depth);
    }
    if kind == Kind::Block {
        settle_combat(&mut next);
    }
    // Every declaration, the empty one too, so "no attack" is compared at
    // the same point of the turn as the attacks are.
    if kind == Kind::Attack && matches!(a, GameAction::DeclareAttackers(_) | GameAction::PassPriority) {
        settle_attack(&mut next, seat);
    }
    Some(next)
}

/// Through the defender's block declaration (the unscored heuristic's) and
/// then combat damage.
fn settle_attack(g: &mut GameState, seat: usize) {
    let defender = g.next_alive_seat(seat);
    let mut opp = super::bot::HeuristicBot::uniform_baseline();
    opp.note_external_declaration(g, true);
    let mut fuel = 64;
    while fuel > 0 && !g.is_game_over() && g.step == TurnStep::DeclareAttackers {
        fuel -= 1;
        if g.perform_action(GameAction::PassPriority).is_err() {
            return;
        }
    }
    if g.step == TurnStep::DeclareBlockers && !g.blockers_declared() {
        let blocks = opp.next_action(g, defender);
        let declared = blocks.is_some_and(|b| matches!(b, GameAction::DeclareBlockers(_)) && g.perform_action(b).is_ok());
        if !declared {
            let _ = g.perform_action(GameAction::DeclareBlockers(Vec::new()));
        }
    }
    settle_combat(g);
}

/// Pass until the stack is back to `depth` items — what was put on it has
/// resolved — stopping at any prompt, or at game over.
fn settle_stack(g: &mut GameState, depth: usize) {
    let mut fuel = 64;
    while fuel > 0 && !g.is_game_over() && g.pending_decision.is_none() && g.stack.len() > depth {
        fuel -= 1;
        if g.perform_action(GameAction::PassPriority).is_err() {
            return;
        }
    }
}

/// Pass (and default-answer) through the rest of combat damage.
fn settle_combat(g: &mut GameState) {
    use crate::decision::{AutoDecider, Decider};
    let mut fuel = 64;
    while fuel > 0 && !g.is_game_over() {
        fuel -= 1;
        if let Some(p) = &g.pending_decision {
            let ans = AutoDecider.decide(&p.decision);
            if g.perform_action(GameAction::SubmitDecision(ans)).is_err() {
                return;
            }
            continue;
        }
        if !matches!(g.step, TurnStep::DeclareBlockers | TurnStep::FirstStrikeDamage | TurnStep::CombatDamage) {
            return;
        }
        if g.perform_action(GameAction::PassPriority).is_err() {
            return;
        }
    }
}

/// One step of building a declaration from `set`: the additions (each a
/// group of members — one, or a menace pair) whose set the engine accepts,
/// and whether `set` itself may be declared as is.
fn combat_step(g: &GameState, seat: usize, kind: Kind, set: &[Member]) -> (Vec<Vec<Member>>, bool) {
    let ok = |s: &[Member]| g.would_accept(declaration(kind, s));
    let mut adds: Vec<Vec<Member>> = Vec::new();
    if kind == Kind::Attack {
        let used: Vec<CardId> =
            set.iter().filter_map(|m| if let Member::Attack(a) = m { Some(a.attacker) } else { None }).collect();
        let mut targets = vec![AttackTarget::Player(g.next_alive_seat(seat))];
        for c in g.battlefield.iter().filter(|c| c.controller != seat) {
            if c.definition.is_planeswalker() || g.attackable_creature(c) {
                targets.push(AttackTarget::Planeswalker(c.id));
            }
            if c.definition.is_battle() {
                targets.push(AttackTarget::Battle(c.id));
            }
        }
        for c in g.battlefield.iter().filter(|c| c.controller == seat && g.computed_is_creature(c) && !used.contains(&c.id)) {
            for &target in &targets {
                let m = Member::Attack(Attack { attacker: c.id, target });
                let mut s = set.to_vec();
                s.push(m);
                if ok(&s) {
                    adds.push(vec![m]);
                }
            }
        }
    } else {
        let used: Vec<CardId> = set.iter().filter_map(|m| if let Member::Block(b, _) = m { Some(*b) } else { None }).collect();
        let mine: Vec<CardId> = g
            .battlefield
            .iter()
            .filter(|c| c.controller == seat && g.computed_is_creature(c) && !c.tapped && !used.contains(&c.id))
            .map(|c| c.id)
            .collect();
        let attackers: Vec<CardId> = g.attacking().iter().map(|a| a.attacker).collect();
        for (i, &b) in mine.iter().enumerate() {
            for &a in &attackers {
                let mut s = set.to_vec();
                s.push(Member::Block(b, a));
                if ok(&s) {
                    adds.push(vec![Member::Block(b, a)]);
                    continue;
                }
                // Only legal in company (menace): offer the pair, once.
                for &b2 in &mine[i + 1..] {
                    let mut s2 = s.clone();
                    s2.push(Member::Block(b2, a));
                    if ok(&s2) {
                        adds.push(vec![Member::Block(b, a), Member::Block(b2, a)]);
                    }
                }
            }
        }
    }
    let stop = ok(set) || (set.is_empty() && g.would_accept(GameAction::PassPriority));
    (adds, stop)
}

/// Scores successor states for `seat` at decision kind `kind` with the
/// slot's policy head; `None` when the slot has no policy head.
fn policy_scores(states: &[GameState], seat: usize, slot: u8, kind: Kind) -> Option<Vec<f32>> {
    states.iter().map(|s| super::net_eval::policy_logit_kind(s, seat, slot, kind.index())).collect()
}

/// [`policy_scores`] plus the action head's term for each move, read off
/// the decision state `base` (the one the candidate states were settled
/// from). A net without the head scores the successors alone.
fn full_scores(base: &GameState, seat: usize, slot: u8, kind: Kind, moves: &[GameAction], states: &[GameState]) -> Option<Vec<f32>> {
    let mut scores = policy_scores(states, seat, slot, kind)?;
    if super::net_eval::slot_has_action(slot) {
        let (root, refs) = action_inputs(base, seat, moves);
        if let Some(t) = super::net_eval::policy_action_terms(&root, slot, kind.index(), &refs) {
            for (s, t) in scores.iter_mut().zip(t) {
                *s += t;
            }
        }
    }
    Some(scores)
}

// ── The action head's inputs ───────────────────────────────────────────

/// [`ActionRef`] roles: what an object is to a move.
pub mod role {
    /// The card cast, played, activated or otherwise acted with.
    pub const SOURCE: u8 = 0;
    /// A targeted permanent or spell.
    pub const TARGET: u8 = 1;
    /// A targeted player: the decider, or the opponent.
    pub const TARGET_SELF: u8 = 2;
    pub const TARGET_OPP: u8 = 3;
    pub const ATTACKER: u8 = 4;
    /// A planeswalker or battle an attacker attacks.
    pub const ATTACKED: u8 = 5;
    pub const BLOCKER: u8 = 6;
    /// The attacker a blocker blocks.
    pub const BLOCKED: u8 = 7;
    /// A card a prompt's answer names (discard, search, put back).
    pub const CHOSEN: u8 = 8;
    /// A modal choice: mode 0, 1, and 2 or later.
    pub const MODE: u8 = 9;
    /// The move's verb, [`super::verb`]: `VERB + 0..13`.
    pub const VERB: u8 = 12;
    /// The move's X, `X + 0..5` for X 1, 2, 3, 4 and 5 or more (no ref for
    /// no X or X 0). A prompt's amount or die roll reads the same buckets.
    pub const X: u8 = 25;
    /// A prompt answer's variant, `ANSWER + 0..26` ([`super::answer_index`]):
    /// keep and mulligan, yes and no, decline and cancel name no object.
    pub const ANSWER: u8 = 30;
    /// A `Bool(true)` answer (no ref for false).
    pub const YES: u8 = 56;
    /// A colour answer, `COLOR + 0..5` (W U B R G).
    pub const COLOR: u8 = 57;
    /// A card a scry sends to the bottom (the kept ones are [`CHOSEN`]).
    pub const BOTTOM: u8 = 62;
}

/// The variant of a prompt answer, `0..26`, in `DecisionAnswer`'s order.
pub fn answer_index(a: &crate::decision::DecisionAnswer) -> u8 {
    use crate::decision::DecisionAnswer as D;
    match a {
        D::Target(_) => 0,
        D::CancelAction => 1,
        D::DeclineTarget => 2,
        D::Mode(_) => 3,
        D::Color(_) => 4,
        D::ScryOrder { .. } => 5,
        D::Discard(_) => 6,
        D::Search(_) => 7,
        D::Bool(_) => 8,
        D::PutOnLibrary(_) => 9,
        D::Keep => 10,
        D::TakeMulligan => 11,
        D::SerumPowder(_) => 12,
        D::CreatureType(_) => 13,
        D::CreatureTypePair(..) => 14,
        D::NamedCard(_) => 15,
        D::DieRoll(_) => 16,
        D::DamageOrder(_) => 17,
        D::Modes(_) => 18,
        D::Learn(_) => 19,
        D::TriggerOrder(_) | D::TriggerOrderAt(_) => 20,
        D::DamageDivision(_) => 21,
        D::CombatDamageAssignment(_) => 22,
        D::KeptLegend(_) => 23,
        D::Amount(_) => 24,
        D::Cards(_) => 25,
    }
}

/// What kind of move `a` is, `0..13` ([`role::VERB`]).
pub fn verb(a: &GameAction) -> u8 {
    match a {
        GameAction::PassPriority => 0,
        GameAction::PlayLand(_) | GameAction::PlayLandBack(_) | GameAction::PlayLandFromGraveyard(_) => 1,
        GameAction::CastSpell { .. } => 2,
        GameAction::CastFlashback { .. } => 3,
        GameAction::ActivateAbility { .. } => 4,
        GameAction::ActivateLoyaltyAbility { .. } => 5,
        GameAction::DeclareAttackers(_) | GameAction::DeclareAttackersBanded { .. } | GameAction::DeclareAttackersExerting { .. } => 6,
        GameAction::DeclareBlockers(_) => 7,
        GameAction::Cycle { .. } | GameAction::Landcycle { .. } => 8,
        GameAction::SubmitDecision(_) => 9,
        GameAction::CastPrepareSpell { .. } => 10,
        GameAction::Equip { .. } => 11,
        _ => 12,
    }
}

/// The decision state's encoding for `seat` and every move's references
/// into it — the action head's whole input.
pub fn action_inputs(base: &GameState, seat: usize, moves: &[GameAction]) -> (crabomination_nn::EncodedState, Vec<Vec<ActionRef>>) {
    let (root, ids) = super::encode::encode_state_with_ids(base, seat, super::net_eval::vocab());
    let refs = moves.iter().map(|a| action_refs(seat, &ids, a)).collect();
    (root, refs)
}

/// The objects move `a` involves, as references into a state whose
/// objects are the cards `ids` ([`super::encode::encode_state_with_ids`]).
/// A card not among them (an opponent's hidden card, a library card) keeps
/// its role with no object.
pub fn action_refs(seat: usize, ids: &[Option<CardId>], a: &GameAction) -> Vec<ActionRef> {
    use crabomination_nn::NO_OBJECT;
    let obj = |c: CardId| ids.iter().position(|x| *x == Some(c)).map_or(NO_OBJECT, |i| i as u16);
    // The verb first, so a long declaration's truncation never drops it.
    let mut out: Vec<ActionRef> = vec![(role::VERB + verb(a), NO_OBJECT)];
    match a {
        GameAction::DeclareAttackers(v) => {
            for at in v {
                out.push((role::ATTACKER, obj(at.attacker)));
                match at.target {
                    AttackTarget::Player(_) => {}
                    AttackTarget::Planeswalker(c) | AttackTarget::Battle(c) => out.push((role::ATTACKED, obj(c))),
                }
            }
        }
        GameAction::DeclareBlockers(v) => {
            for (b, at) in v {
                out.push((role::BLOCKER, obj(*b)));
                out.push((role::BLOCKED, obj(*at)));
            }
        }
        GameAction::SubmitDecision(ans) => {
            use crate::decision::DecisionAnswer as D;
            out.push((role::ANSWER + answer_index(ans), NO_OBJECT));
            match ans {
                D::Bool(true) => out.push((role::YES, NO_OBJECT)),
                D::Color(c) => out.push((role::COLOR + *c as u8, NO_OBJECT)),
                D::Amount(n) if *n > 0 => out.push((role::X + (*n).min(5) as u8 - 1, NO_OBJECT)),
                D::DieRoll(n) if *n > 0 => out.push((role::X + (*n).min(5) - 1, NO_OBJECT)),
                D::ScryOrder { kept_top, bottom } => {
                    out.extend(kept_top.iter().map(|&c| (role::CHOSEN, obj(c))));
                    out.extend(bottom.iter().map(|&c| (role::BOTTOM, obj(c))));
                }
                _ => {}
            }
            if !matches!(ans, D::ScryOrder { .. })
                && let Ok(v) = serde_json::to_value(a)
            {
                walk_action(&v, None, seat, &obj, &mut out);
            }
        }
        _ => {
            if let Ok(v) = serde_json::to_value(a) {
                let x = v.as_object().and_then(|m| m.values().next()).and_then(|b| b.get("x_value")).and_then(|x| x.as_u64());
                if let Some(x) = x.filter(|&x| x > 0) {
                    out.push((role::X + (x.min(5) - 1) as u8, NO_OBJECT));
                }
                walk_action(&v, None, seat, &obj, &mut out);
            }
        }
    }
    out.truncate(crabomination_nn::ACTION_MAX_REFS);
    out
}

/// [`action_refs`]' walk over a serialized action: `card_id`s and a tuple
/// variant's bare id are the source, `Permanent` / `Player` tags targets
/// (players by side), a prompt answer's card lists the chosen, a `mode`
/// the mode role.
fn walk_action(v: &serde_json::Value, key: Option<&str>, seat: usize, obj: &dyn Fn(CardId) -> u16, out: &mut Vec<ActionRef>) {
    use serde_json::Value;
    let id = |v: &Value| v.as_u64().map(|n| CardId(n as u32));
    match v {
        Value::Object(m) => {
            for (k, x) in m {
                match (k.as_str(), x) {
                    ("Permanent", _) => {
                        if let Some(c) = id(x) {
                            out.push((role::TARGET, obj(c)));
                        }
                    }
                    ("Player", _) => {
                        if let Some(p) = x.as_u64() {
                            out.push((if p as usize == seat { role::TARGET_SELF } else { role::TARGET_OPP }, crabomination_nn::NO_OBJECT));
                        }
                    }
                    ("card_id", _) => {
                        if let Some(c) = id(x) {
                            out.push((role::SOURCE, obj(c)));
                        }
                    }
                    ("mode" | "Mode", Value::Number(n)) => {
                        let m = n.as_u64().unwrap_or(0).min(2) as u8;
                        out.push((role::MODE + m, crabomination_nn::NO_OBJECT));
                    }
                    ("Discard" | "PutOnLibrary" | "Search" | "SerumPowder" | "KeptLegend" | "Cards" | "TriggerOrder" | "DamageOrder", _) => {
                        let mut each = |x: &Value| {
                            if let Some(c) = id(x) {
                                out.push((role::CHOSEN, obj(c)));
                            }
                        };
                        match x {
                            Value::Array(xs) => xs.iter().for_each(&mut each),
                            x => each(x),
                        }
                    }
                    (_, Value::Number(_)) if key.is_none() => {
                        // A top-level tuple variant over one card: `PlayLand(id)`.
                        if let Some(c) = id(x) {
                            out.push((role::SOURCE, obj(c)));
                        }
                    }
                    _ => walk_action(x, Some(k), seat, obj, out),
                }
            }
        }
        Value::Array(xs) => xs.iter().for_each(|x| walk_action(x, key, seat, obj, out)),
        _ => {}
    }
}

/// Index of the pick: the best score at `temp` 0, else a softmax sample.
fn pick(scores: &[f32], temp: f32, rng: &mut StdRng) -> usize {
    use rand::RngExt;
    if temp <= 0.0 {
        return (0..scores.len()).max_by(|&a, &b| scores[a].partial_cmp(&scores[b]).unwrap_or(std::cmp::Ordering::Equal)).unwrap_or(0);
    }
    let m = scores.iter().cloned().fold(f32::NEG_INFINITY, f32::max);
    let w: Vec<f32> = scores.iter().map(|s| ((s - m) / temp).exp()).collect();
    let total: f32 = w.iter().sum();
    let mut r = rng.random::<f32>() * total;
    for (i, x) in w.iter().enumerate() {
        r -= x;
        if r <= 0.0 {
            return i;
        }
    }
    scores.len() - 1
}

/// One combat step of the game: its turn, the step, and which of the turn's
/// combats it is in (CR 506.1: an extra one has declarations of its own).
pub(super) type CombatStep = (u32, TurnStep, u32);

/// The [`CombatStep`] `g` is in, for a pilot to remember where it declared.
pub(super) fn combat_step_of(g: &GameState) -> CombatStep {
    (g.turn_number, g.step, g.combat_phases_this_turn)
}

/// The policy pilot. Makes every decision with the policy head of the
/// net in `weights.net_slot`; a slot without a policy head is a
/// configuration error the constructor reports.
pub struct PolicyBot {
    weights: EvalWeights,
    /// Softmax temperature over a decision's logits; 0 plays the best.
    pub temp: f32,
    rng: StdRng,
    /// The combat step this pilot last declared in: a declaration —
    /// above all an empty one — leaves the step where it was, and without
    /// the latch the same declaration would be offered again forever.
    declared: Option<CombatStep>,
    /// Decisions made, and how many fell to the forced-move shortcut.
    pub decisions: u64,
    pub forced: u64,
    /// The ablation control (`CRAB_POLICY_DELEGATE=Mulligan,block,...`,
    /// kind names as `Kind::name`): these kinds go to the heuristic instead
    /// of the head — how much each kind costs the pilot, read off the
    /// ladder. Empty by default.
    delegate: Vec<String>,
    fallback: super::bot::HeuristicBot,
    /// Score each decision from a determinized copy (`hidden_safe`). Off
    /// inside a search rollout, whose state the search has already redealt.
    redeal: bool,
}

impl PolicyBot {
    pub fn new(weights: EvalWeights, temp: f32, seed: u64) -> Self {
        assert!(
            super::net_eval::slot_has_policy(weights.net_slot),
            "the policy pilot needs a net with a policy head in slot {}",
            weights.net_slot
        );
        let delegate = std::env::var("CRAB_POLICY_DELEGATE")
            .map(|v| v.split(',').map(|k| k.trim().to_string()).filter(|k| !k.is_empty()).collect())
            .unwrap_or_default();
        Self {
            weights,
            temp,
            rng: StdRng::seed_from_u64(seed),
            declared: None,
            decisions: 0,
            forced: 0,
            delegate,
            fallback: super::bot::HeuristicBot::with_weights(weights),
            redeal: true,
        }
    }

    /// The pilot as a search rollout's policy: no per-decision redeal (the
    /// rollout's state is already determinized), no delegation.
    pub fn for_rollout(weights: EvalWeights, temp: f32, seed: u64) -> Self {
        Self { redeal: false, delegate: Vec::new(), ..Self::new(weights, temp, seed) }
    }

    fn base(&mut self, g: &GameState, seat: usize) -> GameState {
        use rand::RngExt;
        if self.redeal { hidden_safe(g, seat, self.rng.random()) } else { g.clone() }
    }

    fn decide(&mut self, g: &GameState, seat: usize) -> Option<GameAction> {
        let mut m = decision_menu::menu(g, seat, &self.weights)?;
        if !self.delegate.is_empty() && self.delegate.iter().any(|k| k == m.kind.name()) {
            return self.fallback.next_action(g, seat);
        }
        let here = combat_step_of(g);
        let latched = self.declared == Some(here);
        if latched && matches!(m.kind, Kind::Attack | Kind::Block) {
            m.moves.retain(|a| !matches!(a, GameAction::DeclareAttackers(_) | GameAction::DeclareBlockers(_)));
            m.kind = Kind::Priority;
        }
        self.decisions += 1;
        let pick = self.choose_from(g, seat, m);
        // Only a declaration: a spell cast first leaves it still to make.
        if pick.as_ref().is_some_and(is_declaration) {
            self.declared = Some(here);
        }
        pick
    }

    /// The pilot's pick from the list `m` (built for `seat` in `g`), with
    /// no latch bookkeeping — what [`agreement_game`] asks at a decision
    /// another pilot is making.
    pub fn choose_from(&mut self, g: &GameState, seat: usize, m: decision_menu::Menu) -> Option<GameAction> {
        if m.moves.len() > 1 && super::net_eval::slot_root_only(self.weights.net_slot) {
            // One forward scores the whole list — declarations included, as
            // whole sets — off the decision state.
            let base = self.base(g, seat);
            let (root, refs) = action_inputs(&base, seat, &m.moves);
            let scores = super::net_eval::policy_action_terms(&root, self.weights.net_slot, m.kind.index(), &refs)?;
            return Some(m.moves[pick(&scores, self.temp, &mut self.rng)].clone());
        }
        if matches!(m.kind, Kind::Attack | Kind::Block) {
            return self.build_declaration(g, seat, m.kind).or_else(|| m.moves.first().cloned());
        }
        if m.moves.len() <= 1 {
            self.forced += 1;
            return m.moves.into_iter().next();
        }
        let base = self.base(g, seat);
        let kind = m.kind;
        let (moves, states): (Vec<GameAction>, Vec<GameState>) =
            m.moves.into_iter().filter_map(|a| candidate_state(&base, seat, kind, &a).map(|s| (a, s))).unzip();
        if moves.is_empty() {
            return None;
        }
        let scores = full_scores(&base, seat, self.weights.net_slot, m.kind, &moves, &states)?;
        Some(moves[pick(&scores, self.temp, &mut self.rng)].clone())
    }

    /// Build an attack or block declaration one member at a time.
    fn build_declaration(&mut self, g: &GameState, seat: usize, kind: Kind) -> Option<GameAction> {
        let base = self.base(g, seat);
        let mut set: Vec<Member> = Vec::new();
        loop {
            let (adds, stop) = combat_step(g, seat, kind, &set);
            if adds.is_empty() {
                return stop.then(|| declaration(kind, &set));
            }
            let mut options: Vec<Option<Vec<Member>>> = Vec::with_capacity(adds.len() + 1);
            if stop {
                options.push(None);
            }
            options.extend(adds.into_iter().map(Some));
            let decls: Vec<GameAction> = options
                .iter()
                .map(|o| {
                    let mut s = set.clone();
                    s.extend(o.iter().flatten().copied());
                    declaration(kind, &s)
                })
                .collect();
            let states: Vec<GameState> = decls.iter().filter_map(|d| candidate_state(&base, seat, kind, d)).collect();
            if states.len() != options.len() {
                return stop.then(|| declaration(kind, &set));
            }
            let scores = full_scores(&base, seat, self.weights.net_slot, kind, &decls, &states)?;
            match &options[pick(&scores, self.temp, &mut self.rng)] {
                None => return Some(declaration(kind, &set)),
                Some(add) => set.extend(add.iter().copied()),
            }
        }
    }
}

impl Bot for PolicyBot {
    fn next_action(&mut self, state: &GameState, seat: usize) -> Option<GameAction> {
        self.decide(state, seat)
    }
}

// ── The search's arms (phase 4) ────────────────────────────────────────

/// The search's arms at a menu decision: up to `k` moves from `m`, ranked
/// best-first by the policy head in `slot` over their candidate states
/// (the same states the policy pilot scores), with their logits. A
/// declaration list is ranked as whole sets — every set on the list scored
/// once, settled. With no policy (`slot` 0 or a headless net) the arms are
/// the list's first `k` at equal logits.
pub fn ranked_arms(g: &GameState, seat: usize, m: &decision_menu::Menu, slot: u8, k: usize) -> (Vec<GameAction>, Vec<f64>) {
    let k = k.max(1);
    if slot == 0 || !super::net_eval::slot_has_policy(slot) {
        let arms: Vec<GameAction> = m.moves.iter().take(k).cloned().collect();
        let n = arms.len();
        return (arms, vec![0.0; n]);
    }
    let mut scored = scored_moves(g, seat, m, slot);
    scored.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    scored.truncate(k);
    scored.into_iter().map(|(a, l, _)| (a, l)).unzip()
}

/// Every move on `m` the policy in `slot` can score, in list order, with
/// its logit and the candidate state the logit was read from — the
/// unranked form of [`ranked_arms`], for a caller that samples its arms
/// or records the states (phase 5's search targets). Empty with no policy.
pub fn scored_moves(g: &GameState, seat: usize, m: &decision_menu::Menu, slot: u8) -> Vec<(GameAction, f64, GameState)> {
    scored_moves_on(g, seat, m, slot, 1)
}

/// [`scored_moves`] with the successors built and scored on up to `threads`
/// workers (the menu search's, `MctsConfig::menu_threads`): the list was
/// scored on one thread ahead of rollouts split twelve ways (2026-12-12
/// audit). Each move's successor reads only the shared decision base and
/// draws from no pinned stream (`scoring_draws_from_no_pinned_stream`), so
/// the result is the serial one, in list order.
pub fn scored_moves_on(g: &GameState, seat: usize, m: &decision_menu::Menu, slot: u8, threads: usize) -> Vec<(GameAction, f64, GameState)> {
    if slot == 0 || !super::net_eval::slot_has_policy(slot) {
        return Vec::new();
    }
    let base = decision_base(g, seat);
    if super::net_eval::slot_root_only(slot) {
        // One forward over the decision state scores every move; the state
        // handed back is the decision base (no successor was built).
        let (root, refs) = action_inputs(&base, seat, &m.moves);
        let Some(t) = super::net_eval::policy_action_terms(&root, slot, m.kind.index(), &refs) else { return Vec::new() };
        return m.moves.iter().zip(t).map(|(a, l)| (a.clone(), l as f64, base.clone())).collect();
    }
    let score = |a: &GameAction| {
        let st = candidate_state(&base, seat, m.kind, a)?;
        let l = super::net_eval::policy_logit_kind(&st, seat, slot, m.kind.index())?;
        Some((a.clone(), l as f64, st))
    };
    let workers = threads.min(m.moves.len() / 2).max(1);
    let mut out: Vec<(GameAction, f64, GameState)> = if workers == 1 {
        m.moves.iter().filter_map(score).collect()
    } else {
        let chunk = m.moves.len().div_ceil(workers);
        std::thread::scope(|scope| {
            let score = &score;
            let parts: Vec<_> = m
                .moves
                .chunks(chunk)
                .map(|part| {
                    let run = move || part.iter().filter_map(score).collect::<Vec<_>>();
                    std::thread::Builder::new()
                        .stack_size(crate::server::ENGINE_STACK_BYTES)
                        .spawn_scoped(scope, run)
                        .map_err(|_| part)
                })
                .collect();
            parts
                .into_iter()
                .flat_map(|h| match h {
                    Ok(h) => h.join().unwrap_or_else(|e| std::panic::resume_unwind(e)),
                    Err(part) => part.iter().filter_map(score).collect(),
                })
                .collect()
        })
    };
    if super::net_eval::slot_has_action(slot) {
        let moves: Vec<GameAction> = out.iter().map(|x| x.0.clone()).collect();
        let (root, refs) = action_inputs(&base, seat, &moves);
        if let Some(t) = super::net_eval::policy_action_terms(&root, slot, m.kind.index(), &refs) {
            for (x, t) in out.iter_mut().zip(t) {
                x.1 += t as f64;
            }
        }
    }
    out
}

/// The hybrid's list cut ([`crate::server::MctsConfig::menu_cut`]): `m`
/// reduced to the `k` moves the root-only net in `slot` scores highest (one
/// forward off the decision state), in list order, plus move `keep` (the
/// search's anchor). `None` when `slot` holds no root-only net — the caller
/// then scores the whole list.
pub fn cut_menu(g: &GameState, seat: usize, m: &decision_menu::Menu, slot: u8, k: usize, keep: Option<usize>) -> Option<decision_menu::Menu> {
    if !super::net_eval::slot_root_only(slot) {
        return None;
    }
    let base = decision_base(g, seat);
    let (root, refs) = action_inputs(&base, seat, &m.moves);
    let t = super::net_eval::policy_action_terms(&root, slot, m.kind.index(), &refs)?;
    let mut order: Vec<usize> = (0..m.moves.len()).collect();
    order.sort_by(|&a, &b| t[b].partial_cmp(&t[a]).unwrap_or(std::cmp::Ordering::Equal));
    order.truncate(k.max(1));
    if let Some(i) = keep
        && !order.contains(&i)
    {
        order.push(i);
    }
    order.sort_unstable();
    Some(decision_menu::Menu { kind: m.kind, moves: order.into_iter().map(|i| m.moves[i].clone()).collect(), truncated: m.truncated })
}

/// The determinized copy a search decision's candidates are settled from —
/// a fixed function of the decision, so the arms' states and the action
/// head's root can be rebuilt to match.
pub fn decision_base(g: &GameState, seat: usize) -> GameState {
    let salt = (g.turn_number as u64) << 20 ^ (seat as u64) << 8 ^ g.step as u64;
    match HONEST.with(|h| h.get()) {
        Some(w) => honest_base(g, seat, salt, &w),
        None => hidden_safe(g, seat, salt),
    }
}

thread_local! {
    /// The honest redeal of the search running on this thread, if its
    /// profile has one ([`HonestScope`]).
    static HONEST: std::cell::Cell<Option<EvalWeights>> = const { std::cell::Cell::new(None) };
}

/// Is `w` an honest-redeal profile (`+pop`, `+post`/`+evid`, `CRAB_HONEST`)?
fn is_honest(w: &EvalWeights) -> bool {
    w.determinize > 0 && (w.deck_posterior || w.popularity_redeal || w.honest_redeal)
}

/// While alive, [`decision_base`] on this thread redeals the way `w`'s
/// search does (`MctsBot::determinise`) instead of from the opponent's real
/// unseen cards. 2026-12-12 review: the menu search's arm priors, cut and
/// confident skip read successors settled from the true deck even under
/// `+evid`/`+pop`, so those profiles were only mostly honest. A no-op for a
/// non-honest `w`; restores the previous scope on drop.
pub(crate) struct HonestScope(Option<EvalWeights>);

impl HonestScope {
    pub(crate) fn new(w: &EvalWeights) -> Self {
        let prev = HONEST.with(|h| h.replace(is_honest(w).then_some(*w)));
        HonestScope(prev)
    }
}

impl Drop for HonestScope {
    fn drop(&mut self) {
        HONEST.with(|h| h.set(self.0));
    }
}

/// [`hidden_safe`] under an honest profile: known cards pinned, libraries
/// shuffled, the opponent's hidden cards dealt by `w`'s redeal, the engine's
/// stream reseeded. The steps of `MctsBot::determinise`, on a fixed salt.
fn honest_base(g: &GameState, seat: usize, salt: u64, w: &EvalWeights) -> GameState {
    let mut h = g.clone();
    let obs = w.deck_posterior.then(|| super::posterior::observe(&h, seat)).flatten();
    let pinned = (w.known_cards || w.deck_posterior).then(|| super::known::pin(&mut h, seat));
    let mut r = StdRng::seed_from_u64(salt ^ 0xB4_5E00_0000);
    for p in &mut h.players {
        let mut lib = std::mem::take(&mut p.library);
        lib.shuffle(&mut r);
        p.library = lib;
    }
    super::bot::redeal_hidden_unpinned(&mut h, seat, 0x3C75_0000 ^ salt, w, obs.as_ref());
    if let Some(pinned) = pinned {
        super::known::unpin(&mut h, seat, pinned);
    }
    h.rng.reseed(salt ^ 0x9E37_79B9_7F4A_7C15);
    h
}

// ── Agreement with a teacher ───────────────────────────────────────────

/// One decision of a teacher's game, against the policy pilot's pick.
#[derive(Debug, Clone)]
pub struct AgreeRow {
    pub kind: Kind,
    pub moves: usize,
    /// The teacher passed (or declared nothing).
    pub teacher_passed: bool,
    pub policy_passed: bool,
    pub agree: bool,
}

/// Play a game with `teachers` on both seats and ask `policy`, at every
/// decision with two or more moves, what it would have played — the
/// imitation run's on-policy read, split the way its failures are: by kind,
/// and by whether the teacher acted or passed.
pub fn agreement_game(
    template: &GameState,
    teachers: &mut [Box<dyn Bot>; 2],
    policy: &mut PolicyBot,
    w: &EvalWeights,
    seed: u64,
) -> Vec<AgreeRow> {
    let mut g = super::action_gap::start_game(template, w, seed);
    let mut out = Vec::new();
    let mut declared: [Option<CombatStep>; 2] = [None, None];
    let passed = |a: &GameAction| match a {
        GameAction::PassPriority => true,
        GameAction::DeclareAttackers(v) => v.is_empty(),
        GameAction::DeclareBlockers(v) => v.is_empty(),
        _ => false,
    };
    let mut fuel = 6000u32;
    while fuel > 0 && !g.is_game_over() && g.turn_number <= 30 {
        fuel -= 1;
        let mut acted = false;
        for seat in 0..2 {
            let mut m = decision_menu::menu(&g, seat, w);
            if let Some(mm) = m.as_mut()
                && declared[seat] == Some(combat_step_of(&g))
                && matches!(mm.kind, Kind::Attack | Kind::Block)
            {
                mm.moves.retain(|a| !matches!(a, GameAction::DeclareAttackers(_) | GameAction::DeclareBlockers(_)));
                mm.kind = Kind::Priority;
            }
            let Some(a) = teachers[seat].next_action(&g, seat) else { continue };
            let before = g.clone();
            if g.perform_action(a.clone()).is_err() {
                continue;
            }
            acted = true;
            if let Some(m) = m
                && m.moves.len() >= 2
            {
                let (kind, moves) = (m.kind, m.moves.len());
                if matches!(kind, Kind::Attack | Kind::Block) && is_declaration(&a) {
                    declared[seat] = Some(combat_step_of(&before));
                }
                if let Some(p) = policy.choose_from(&before, seat, m) {
                    let canon = |x: &GameAction| match x {
                        // Passing at a declaration is declaring nothing.
                        GameAction::PassPriority if kind == Kind::Attack => GameAction::DeclareAttackers(Vec::new()),
                        GameAction::PassPriority if kind == Kind::Block => GameAction::DeclareBlockers(Vec::new()),
                        _ => x.clone(),
                    };
                    out.push(AgreeRow {
                        kind,
                        moves,
                        teacher_passed: passed(&a),
                        policy_passed: passed(&p),
                        agree: decision_menu::key(&before, seat, &canon(&a)) == decision_menu::key(&before, seat, &canon(&p)),
                    });
                }
            }
            break;
        }
        if !acted && g.perform_action(GameAction::PassPriority).is_err() {
            break;
        }
    }
    out
}

// ── Imitation rows ─────────────────────────────────────────────────────

/// Record `chosen` — any pilot's move at `seat`'s decision in `g` — as the
/// policy rows the policy pilot would score (see the module docs). A no-op
/// unless decision capture is on, when `seat` has nothing to decide, or
/// when `chosen` is not on the move list (0.01 % of the client pilot's
/// moves, census 2026-10-31).
pub fn record(g: &GameState, seat: usize, chosen: &GameAction, w: &EvalWeights, rng: &mut StdRng) {
    if !decision_capture::enabled() {
        return;
    }
    let Some(m) = decision_menu::menu(g, seat, w) else { return };
    if matches!(m.kind, Kind::Attack | Kind::Block)
        && let Some(target) = members_of(chosen)
    {
        record_declaration(g, seat, m.kind, &target, rng);
        return;
    }
    let key = decision_menu::key(g, seat, chosen);
    let Some(ci) = m.moves.iter().position(|a| decision_menu::key(g, seat, a) == key) else { return };
    let mut idx: Vec<usize> = (0..m.moves.len()).filter(|&i| i != ci).collect();
    idx.shuffle(rng);
    idx.truncate(ROW_CANDIDATES - 1);
    idx.push(ci);
    idx.shuffle(rng);
    let chosen_at = idx.iter().position(|&i| i == ci).expect("kept");
    let base = hidden_safe(g, seat, rand::RngExt::random(rng));
    let successors: Vec<Option<GameState>> = idx.iter().map(|&i| candidate_state(&base, seat, m.kind, &m.moves[i])).collect();
    let moves: Vec<GameAction> = idx.iter().map(|&i| m.moves[i].clone()).collect();
    let (root, refs) = action_inputs(&base, seat, &moves);
    decision_capture::maybe_successors(
        g,
        seat,
        successors,
        chosen_at,
        Provenance { kind: m.kind.index(), root: Some(&root), refs: Some(&refs), ..Default::default() },
    );
}

fn members_of(a: &GameAction) -> Option<Vec<Member>> {
    match a {
        GameAction::DeclareAttackers(v) => Some(v.iter().map(|x| Member::Attack(*x)).collect()),
        GameAction::DeclareBlockers(v) => Some(v.iter().map(|(b, a)| Member::Block(*b, *a)).collect()),
        // Passing at a declaration is declaring nothing.
        GameAction::PassPriority => Some(Vec::new()),
        _ => None,
    }
}

/// The declaration `target` as policy steps: from the empty set, each
/// step's candidates are the additions (and "stop" when legal), the target
/// every addition still inside `target` (uniform, as logits 0 vs −30), and
/// "stop" once `target` is reached.
fn record_declaration(g: &GameState, seat: usize, kind: Kind, target: &[Member], rng: &mut StdRng) {
    let base = hidden_safe(g, seat, rand::RngExt::random(rng));
    let (root, ids) = super::encode::encode_state_with_ids(&base, seat, super::net_eval::vocab());
    let mut set: Vec<Member> = Vec::new();
    for _ in 0..=target.len() {
        let (adds, stop) = combat_step(g, seat, kind, &set);
        let done = target.iter().all(|m| set.contains(m));
        let good = |o: &Option<Vec<Member>>| match o {
            None => done,
            Some(add) => add.iter().all(|m| target.contains(m)),
        };
        let mut options: Vec<Option<Vec<Member>>> = Vec::new();
        if stop {
            options.push(None);
        }
        options.extend(adds.into_iter().map(Some));
        let goods: Vec<usize> = (0..options.len()).filter(|&i| good(&options[i])).collect();
        let Some(&first_good) = goods.first() else { return };
        // Keep every good option, fill with the rest up to the cap.
        let mut idx: Vec<usize> = goods.clone();
        let mut rest: Vec<usize> = (0..options.len()).filter(|i| !goods.contains(i)).collect();
        rest.shuffle(rng);
        idx.extend(rest.into_iter().take(ROW_CANDIDATES.saturating_sub(goods.len())));
        idx.truncate(ROW_CANDIDATES.max(1));
        if idx.len() >= 2 {
            let decls: Vec<GameAction> = idx
                .iter()
                .map(|&i| {
                    let mut s = set.clone();
                    s.extend(options[i].iter().flatten().copied());
                    declaration(kind, &s)
                })
                .collect();
            let successors: Vec<Option<GameState>> = decls.iter().map(|d| candidate_state(&base, seat, kind, d)).collect();
            let refs: Vec<Vec<ActionRef>> = decls.iter().map(|d| action_refs(seat, &ids, d)).collect();
            let logits: Vec<f32> = idx.iter().map(|i| if goods.contains(i) { 0.0 } else { -30.0 }).collect();
            let chosen_at = idx.iter().position(|&i| i == first_good).expect("kept");
            decision_capture::maybe_successors(
                g,
                seat,
                successors,
                chosen_at,
                Provenance {
                    kind: kind.index(),
                    values: Some(&logits),
                    values_are_logits: true,
                    root: Some(&root),
                    refs: Some(&refs),
                    ..Default::default()
                },
            );
        }
        if done {
            return;
        }
        // Advance by the next addition inside the target, in our order.
        match options.into_iter().flatten().find(|add| add.iter().all(|m| target.contains(m))) {
            Some(add) => set.extend(add),
            None => return,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `scored_moves_on` builds successors on worker threads; that matches
    /// the serial scoring only if building one (`candidate_state`: the move,
    /// the settled stack, the defender's blocks, combat) draws nothing from
    /// the pinned jitter and search streams. Checked at every decision of two
    /// heuristic sealed games, under the client pilot's weights.
    #[test]
    fn scoring_draws_from_no_pinned_stream() {
        use super::super::mcts::{PinnedStreams, menu_profile, search_draw};
        let w = menu_profile("mcts-net67-menu-mc-df-anm10-wd2-nn-ks-hr-ho-hc-sv-rs-kx").expect("parses").weights;
        let firsts = |seed: u64| {
            let _pin = PinnedStreams::install(seed);
            (super::super::bot::jitter_below(1 << 30), search_draw())
        };
        let mut built = 0;
        for seed in [5u64, 21] {
            let template = sealed_template(seed);
            let mut g = super::super::action_gap::start_game(&template, &w, seed);
            let mut bots = [super::super::HeuristicBot::new(), super::super::HeuristicBot::new()];
            for _ in 0..1500 {
                if g.is_game_over() {
                    break;
                }
                for seat in 0..2 {
                    let Some(m) = decision_menu::menu_with(&g, seat, &w, decision_menu::Keying::PLAIN) else { continue };
                    let _pin = PinnedStreams::install(seed ^ 0x5C0);
                    for a in &m.moves {
                        built += usize::from(candidate_state(&g, seat, m.kind, a).is_some());
                    }
                    let after = (super::super::bot::jitter_below(1 << 30), search_draw());
                    drop(_pin);
                    assert_eq!(after, firsts(seed ^ 0x5C0), "building a successor drew from a pinned stream ({:?})", m.kind);
                }
                let mut acted = false;
                for (seat, bot) in bots.iter_mut().enumerate() {
                    if let Some(a) = super::super::Bot::next_action(bot, &g, seat)
                        && g.perform_action(a).is_ok()
                    {
                        acted = true;
                        break;
                    }
                }
                if !acted && g.perform_action(GameAction::PassPriority).is_err() {
                    break;
                }
            }
        }
        assert!(built > 200, "only {built} successors built");
    }

    #[test]
    fn kind_indices_are_distinct_and_in_range() {
        let names = [
            "ChooseTarget", "ChooseMode", "ChooseColor", "Scry", "Discard", "SearchLibrary", "OptionalTrigger",
            "PutOnLibrary", "Mulligan", "ChooseCreatureType", "ChooseCreatureTypePair", "NameCard", "CoinFlip",
            "DieRoll", "CommanderRedirect", "CombatDamageOrder", "ChooseModes", "Learn", "OrderTriggers",
            "DivideDamage", "AssignCombatDamage", "ChooseLegendToKeep", "ChooseAmount", "ChooseOption", "ChooseCards",
        ];
        let mut seen: Vec<u8> = vec![Kind::Priority.index(), Kind::Attack.index(), Kind::Block.index()];
        seen.extend(names.iter().map(|n| Kind::Prompt(n).index()));
        let mut sorted = seen.clone();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted.len(), seen.len(), "two kinds share a row");
        assert!(seen.iter().all(|&k| (k as usize) < crabomination_nn::POLICY_KINDS));
    }

    /// An arbitrary but deterministic policy: a hash of the encoded state,
    /// shifted by the kind — enough to drive every code path without a
    /// trained net.
    struct HashPolicy;
    impl crabomination_nn::NetEvaluator for HashPolicy {
        fn eval(&self, _s: crabomination_nn::EncodedState) -> f32 {
            0.5
        }
        fn eval_policy(&self, s: crabomination_nn::EncodedState) -> Option<f32> {
            self.eval_policy_kind(s, 0)
        }
        fn eval_policy_kind(&self, s: crabomination_nn::EncodedState, kind: u8) -> Option<f32> {
            let g: f32 = s.global.iter().enumerate().map(|(i, x)| x * (i as f32 + 1.3)).sum();
            let o: f32 = s.objects().iter().map(|o| o.card as f32 * 0.37 + o.feats[0]).sum();
            Some((g * 0.71 + o * 0.13 + kind as f32).sin())
        }
        fn has_policy(&self) -> bool {
            true
        }
    }

    /// The moves a head reading the decision state alone must tell apart
    /// have different references: a card's cast and its cycle, X 2 and X 5,
    /// keep and mulligan, yes and no, a scry's top and bottom, two colours.
    #[test]
    fn action_refs_tell_apart_moves_with_the_same_objects() {
        use crate::decision::DecisionAnswer as D;
        let c = CardId(7);
        let ids = vec![Some(c)];
        let refs = |a: GameAction| action_refs(0, &ids, &a);
        let cast = |x| GameAction::CastSpell { card_id: c, target: None, additional_targets: Vec::new(), mode: None, x_value: x };
        let pairs = [
            (cast(None), GameAction::Cycle { card_id: c, x_value: None }),
            (cast(Some(2)), cast(Some(5))),
            (GameAction::SubmitDecision(D::Keep), GameAction::SubmitDecision(D::TakeMulligan)),
            (GameAction::SubmitDecision(D::Bool(true)), GameAction::SubmitDecision(D::Bool(false))),
            (
                GameAction::SubmitDecision(D::ScryOrder { kept_top: vec![c], bottom: vec![] }),
                GameAction::SubmitDecision(D::ScryOrder { kept_top: vec![], bottom: vec![c] }),
            ),
            (
                GameAction::SubmitDecision(D::Color(crate::mana::Color::Red)),
                GameAction::SubmitDecision(D::Color(crate::mana::Color::Green)),
            ),
        ];
        for (a, b) in pairs {
            let (ra, rb) = (refs(a.clone()), refs(b.clone()));
            assert_ne!(ra, rb, "{a:?} and {b:?} read the same");
            assert!(ra.iter().chain(&rb).all(|&(r, _)| (r as usize) < crabomination_nn::ACTION_ROLES), "{ra:?} {rb:?}");
        }
    }

    /// A root-only policy: the action terms are a hash of each move's
    /// references, and the successor logit panics — so a game it plays
    /// proves the root-only path never builds a successor.
    struct RootPolicy;
    impl crabomination_nn::NetEvaluator for RootPolicy {
        fn eval(&self, _s: crabomination_nn::EncodedState) -> f32 {
            0.5
        }
        fn eval_policy(&self, _s: crabomination_nn::EncodedState) -> Option<f32> {
            panic!("a root-only policy never scores a successor")
        }
        fn eval_policy_kind(&self, _s: crabomination_nn::EncodedState, _kind: u8) -> Option<f32> {
            panic!("a root-only policy never scores a successor")
        }
        fn eval_action_terms(&self, _root: crabomination_nn::EncodedState, kind: u8, cands: &[Vec<ActionRef>]) -> Option<Vec<f32>> {
            // Keeps its hand, else a hash of the references.
            let keep = role::ANSWER + 10;
            Some(
                cands
                    .iter()
                    .map(|c| c.iter().map(|&(r, o)| if r == keep { 9.0 } else { (r as f32 * 1.7 + o as f32 * 0.31 + kind as f32).sin() }).sum())
                    .collect(),
            )
        }
        fn has_action(&self) -> bool {
            true
        }
        fn action_root_only(&self) -> bool {
            true
        }
        fn has_policy(&self) -> bool {
            true
        }
    }

    /// The root-only pilot plays a whole sealed game, combat included, from
    /// one action-head read per decision; the engine takes every move.
    #[test]
    fn a_root_only_policy_plays_whole_games_without_successors() {
        let _g = SLOT.lock().unwrap_or_else(|e| e.into_inner());
        let slot = super::super::net_eval::SLOT_FRA;
        super::super::net_eval::set_slot(slot, Some(std::sync::Arc::new(RootPolicy)));
        let w = EvalWeights { net_slot: slot, ..EvalWeights::default() };
        let mut g = super::super::action_gap::start_game(&sealed_template(5), &w, 5);
        let mut bots = [PolicyBot::new(w, 0.0, 5), PolicyBot::new(w, 0.5, 6)];
        let (mut fuel, mut combat) = (8000, 0);
        while fuel > 0 && !g.is_game_over() && g.turn_number <= 14 {
            fuel -= 1;
            let mut acted = false;
            for (seat, bot) in bots.iter_mut().enumerate() {
                let Some(a) = bot.next_action(&g, seat) else { continue };
                combat += u32::from(matches!(&a, GameAction::DeclareAttackers(_) | GameAction::DeclareBlockers(_)));
                let r = g.perform_action(a.clone());
                assert!(r.is_ok(), "the engine refused the root-only pilot's {a:?}: {r:?}");
                acted = true;
                break;
            }
            if !acted {
                let _ = g.perform_action(GameAction::PassPriority);
            }
        }
        // Scored moves come back for the whole list, each at the decision base.
        let seat = g.player_with_priority();
        if let Some(m) = decision_menu::menu(&g, seat, &w) {
            assert_eq!(scored_moves(&g, seat, &m, slot).len(), m.moves.len());
        }
        super::super::net_eval::set_slot(slot, None);
        assert!(bots.iter().map(|b| b.decisions).sum::<u64>() > 100 && combat > 0, "too little play: {combat} declarations");
    }

    /// The net slots are process-global; these tests use the FRA slot and
    /// serialize with every other test that installs into it.
    use super::super::net_eval::FRA_SLOT_TEST_LOCK as SLOT;

    /// The hybrid's cut keeps the root-only net's top moves in list order,
    /// always carries the anchor, and is off without a root-only net.
    #[test]
    fn the_hybrid_cut_keeps_the_top_moves_and_the_anchor() {
        let _g = SLOT.lock().unwrap_or_else(|e| e.into_inner());
        let slot = super::super::net_eval::SLOT_FRA;
        let w = EvalWeights::default();
        let mut g = super::super::action_gap::start_game(&sealed_template(5), &w, 5);
        let mut bots = [super::super::bot::HeuristicBot::with_weights(w), super::super::bot::HeuristicBot::with_weights(w)];
        let mut seen = 0;
        for _ in 0..4000 {
            if g.is_game_over() || seen >= 5 {
                break;
            }
            for seat in 0..2 {
                let Some(m) = decision_menu::menu(&g, seat, &w) else { continue };
                if m.moves.len() < 4 {
                    continue;
                }
                assert!(cut_menu(&g, seat, &m, slot, 2, None).is_none(), "no root-only net, no cut");
                super::super::net_eval::set_slot(slot, Some(std::sync::Arc::new(RootPolicy)));
                let keep = m.moves.len() - 1;
                let c = cut_menu(&g, seat, &m, slot, 2, Some(keep)).expect("a cut");
                let plain = cut_menu(&g, seat, &m, slot, 2, None).expect("a cut");
                super::super::net_eval::set_slot(slot, None);
                assert_eq!(plain.moves.len(), 2);
                assert!(c.moves.len() == 2 || c.moves.len() == 3, "{}", c.moves.len());
                let pos = |a: &GameAction| m.moves.iter().position(|x| format!("{x:?}") == format!("{a:?}")).expect("from the list");
                let idx: Vec<usize> = c.moves.iter().map(pos).collect();
                assert!(idx.windows(2).all(|p| p[0] < p[1]), "list order: {idx:?}");
                assert!(idx.contains(&keep), "the anchor is carried: {idx:?}");
                assert_eq!(c.kind, m.kind);
                seen += 1;
            }
            let mut acted = false;
            for (seat, bot) in bots.iter_mut().enumerate() {
                let Some(a) = bot.next_action(&g, seat) else { continue };
                acted = g.perform_action(a).is_ok();
                break;
            }
            if !acted {
                let _ = g.perform_action(GameAction::PassPriority);
            }
        }
        assert!(seen >= 3, "only {seen} lists of four or more");
    }

    fn sealed_template(seed: u64) -> GameState {
        let build = |k: u64| crate::selfplay::heuristic_sealed_build(&crate::selfplay::sealed_pool(seed ^ k), seed ^ (k << 4));
        crate::selfplay::sealed_game_template(&build(1), &build(2))
    }

    /// The pilot plays whole sealed games on its own — every decision from
    /// the move list, combat built a member at a time — and the engine
    /// accepts every move it makes.
    #[test]
    fn the_policy_pilot_plays_whole_games_on_its_own() {
        let _g = SLOT.lock().unwrap_or_else(|e| e.into_inner());
        let slot = super::super::net_eval::SLOT_FRA;
        super::super::net_eval::set_slot(slot, Some(std::sync::Arc::new(HashPolicy)));
        let w = EvalWeights { net_slot: slot, ..EvalWeights::default() };
        let mut combat = 0u64;
        let mut finished = 0;
        for seed in [3u64] {
            let mut g = super::super::action_gap::start_game(&sealed_template(seed), &w, seed);
            let mut bots = [PolicyBot::new(w, 0.0, seed), PolicyBot::new(w, 0.5, seed + 1)];
            let mut stalled = 0;
            let mut fuel = 8000;
            while fuel > 0 && !g.is_game_over() && g.turn_number <= 16 && stalled < 50 {
                fuel -= 1;
                let mut acted = false;
                for (seat, bot) in bots.iter_mut().enumerate() {
                    let Some(a) = bot.next_action(&g, seat) else { continue };
                    if matches!(a, GameAction::DeclareAttackers(ref v) if !v.is_empty())
                        || matches!(a, GameAction::DeclareBlockers(ref v) if !v.is_empty())
                    {
                        combat += 1;
                    }
                    let r = g.perform_action(a.clone());
                    assert!(r.is_ok(), "seed {seed}: the engine refused the pilot's {a:?}: {r:?}");
                    acted = true;
                    break;
                }
                if acted {
                    stalled = 0;
                } else {
                    stalled += 1;
                    let _ = g.perform_action(GameAction::PassPriority);
                }
            }
            assert!(stalled < 50, "seed {seed}: no seat had a move for 50 ticks at {:?}", g.step);
            assert!(g.is_game_over() || g.turn_number > 16, "seed {seed}: ran out of fuel on turn {}", g.turn_number);
            finished += 1;
            assert!(bots.iter().map(|b| b.decisions).sum::<u64>() > 100, "seed {seed}: too few decisions");
        }
        super::super::net_eval::set_slot(slot, None);
        assert_eq!(finished, 1);
        assert!(combat > 0, "never declared a combat");
    }

    /// The recorder turns a heuristic game into kind-tagged rows: plain
    /// decisions over the move list with a one-hot pick, and combat steps
    /// with a soft target over the members still to add.
    #[test]
    fn the_recorder_turns_a_game_into_kind_tagged_rows() {
        let _serial = decision_capture::TEST_SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        decision_capture::set_enabled(true);
        decision_capture::set_menu_only(true);
        let _ = decision_capture::drain();
        let vocab = super::super::net_eval::vocab();
        let _ = crate::selfplay::play_recorded_game(&sealed_template(5), [EvalWeights::default(); 2], 5, 300, vocab);
        let rows = decision_capture::drain();
        decision_capture::set_menu_only(false);
        decision_capture::set_enabled(false);
        assert!(rows.len() > 20, "only {} rows", rows.len());
        for r in &rows {
            assert!(r.successors.len() >= 2 && r.successors.len() <= ROW_CANDIDATES);
            assert!(r.chosen < r.successors.len());
        }
        let kinds = |k: Kind| rows.iter().filter(|r| r.kind == k.index()).count();
        assert!(kinds(Kind::Priority) > 0 && kinds(Kind::Attack) > 0, "kinds: {:?}", rows.iter().map(|r| r.kind).collect::<Vec<_>>());
        let steps: Vec<_> = rows.iter().filter(|r| r.kind == Kind::Attack.index() || r.kind == Kind::Block.index()).collect();
        assert!(steps.iter().all(|r| r.values_are_logits && r.values.as_ref().is_some_and(|v| v[r.chosen] == 0.0)));
        assert!(rows.iter().filter(|r| r.kind == Kind::Priority.index()).all(|r| r.values.is_none()));
    }

    /// "Take a mulligan" is the hand put back — never the real next seven
    /// — and a block is read after the damage it leads to.
    #[test]
    fn a_mulligan_is_the_hand_put_back_and_a_block_is_read_after_damage() {
        use crate::card::{CardDefinition, CardType};
        use crate::decision::DecisionAnswer;
        let mut g = crate::game::two_player_game();
        for seat in 0..2 {
            for _ in 0..10 {
                g.add_card_to_library(seat, crate::catalog::island());
            }
        }
        for _ in 0..7 {
            g.add_card_to_hand(0, crate::catalog::forest());
        }
        let base = hidden_safe(&g, 0, 9);
        let mull = candidate_state(&base, 0, Kind::Prompt("Mulligan"), &GameAction::SubmitDecision(DecisionAnswer::TakeMulligan))
            .expect("stand-in");
        assert!(mull.players[0].hand.is_empty());
        assert_eq!(mull.players[0].library.len(), base.players[0].library.len() + 7);

        // A 1/1 blocks a 3/3: read after damage, the 1/1 is gone.
        let body = |name: &'static str, p: i32, t: i32| CardDefinition {
            name,
            card_types: vec![CardType::Creature],
            power: p,
            toughness: t,
            ..Default::default()
        };
        let chump = g.add_card_to_battlefield(0, body("Chump", 1, 1));
        let ogre = g.add_card_to_battlefield(1, body("Ogre", 3, 3));
        g.active_player_idx = 1;
        g.priority.player_with_priority = 1;
        g.clear_sickness(ogre);
        while g.step != TurnStep::DeclareAttackers {
            g.perform_action(GameAction::PassPriority).expect("pass");
        }
        g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker: ogre, target: AttackTarget::Player(0) }]))
            .expect("attack");
        while g.step != TurnStep::DeclareBlockers {
            g.perform_action(GameAction::PassPriority).expect("pass");
        }
        let base = hidden_safe(&g, 0, 9);
        let blocked = candidate_state(&base, 0, Kind::Block, &GameAction::DeclareBlockers(vec![(chump, ogre)])).expect("block");
        assert!(blocked.battlefield_find(chump).is_none(), "the chump died in the settle");
        let open = candidate_state(&base, 0, Kind::Block, &GameAction::DeclareBlockers(Vec::new())).expect("no block");
        assert_eq!(open.players[0].life, base.players[0].life - 3, "unblocked, the 3 went through");
    }

    /// A cast is read after it resolves: a Lightning Bolt's successor has the
    /// creature dead and the Bolt in the graveyard, not the Bolt on the stack.
    #[test]
    fn a_cast_is_read_after_it_resolves() {
        use crate::card::{CardDefinition, CardType};
        let mut g = crate::game::two_player_game();
        for seat in 0..2 {
            for _ in 0..5 {
                g.add_card_to_library(seat, crate::catalog::island());
            }
        }
        g.step = TurnStep::PreCombatMain;
        g.priority.player_with_priority = 0;
        let m = g.add_card_to_battlefield(0, crate::catalog::mountain());
        g.clear_sickness(m);
        let bolt = g.add_card_to_hand(0, crate::catalog::lightning_bolt());
        let bear = g.add_card_to_battlefield(
            1,
            CardDefinition { name: "Bear", card_types: vec![CardType::Creature], power: 2, toughness: 2, ..Default::default() },
        );
        let cast = GameAction::CastSpell {
            card_id: bolt,
            target: Some(crate::game::Target::Permanent(bear)),
            additional_targets: Vec::new(),
            mode: None,
            x_value: None,
        };
        let base = hidden_safe(&g, 0, 3);
        let after = candidate_state(&base, 0, Kind::Priority, &cast).expect("cast");
        assert!(after.stack.is_empty(), "resolved");
        assert!(after.battlefield_find(bear).is_none(), "the bear died");
        assert_eq!(after.player_with_priority(), 0, "and it's our priority again");
    }

    /// An extra combat in the same turn has a declaration of its own; one
    /// already made isn't offered again in its step.
    #[test]
    fn the_policy_pilot_declares_in_each_combat() {
        let _g = SLOT.lock().unwrap_or_else(|e| e.into_inner());
        let slot = super::super::net_eval::SLOT_FRA;
        super::super::net_eval::set_slot(slot, Some(std::sync::Arc::new(HashPolicy)));
        let mut g = crate::game::two_player_game();
        g.step = TurnStep::DeclareAttackers;
        g.priority.player_with_priority = 0;
        g.combat_phases_this_turn = 1;
        let bear = g.add_card_to_battlefield(0, crate::catalog::grizzly_bears());
        g.clear_sickness(bear);
        let mut bot = PolicyBot::new(EvalWeights { net_slot: slot, ..EvalWeights::default() }, 0.0, 1);
        let first = bot.next_action(&g, 0);
        let again = bot.next_action(&g, 0);
        g.combat_phases_this_turn = 2;
        let second = bot.next_action(&g, 0);
        super::super::net_eval::set_slot(slot, None);
        assert!(first.as_ref().is_some_and(is_declaration), "{first:?}");
        assert!(!again.as_ref().is_some_and(is_declaration), "{again:?}");
        assert!(second.as_ref().is_some_and(is_declaration), "{second:?}");
    }

    /// Round 88: under `-ia` the instant window's anchor (a fresh heuristic
    /// bot, blind to the declaration already made) re-offered
    /// `DeclareAttackers([])` after an empty declaration; `attacking` stays
    /// empty, the engine takes it again, and the search looped in the
    /// declare-attackers step (7,500 searches in one turn of a ladder game).
    #[test]
    fn the_instant_anchor_never_redeclares() {
        use crate::server::mcts::{MENU_COMBAT, MENU_INSTANT, MENU_MAIN, MctsBot, MctsConfig};
        let _g = SLOT.lock().unwrap_or_else(|e| e.into_inner());
        let slot = super::super::net_eval::SLOT_FRA;
        super::super::net_eval::set_slot(slot, Some(std::sync::Arc::new(HashPolicy)));
        let mut g = crate::game::two_player_game();
        for seat in 0..2 {
            for _ in 0..5 {
                g.add_card_to_library(seat, crate::catalog::island());
            }
        }
        g.step = TurnStep::DeclareAttackers;
        g.priority.player_with_priority = 0;
        let m = g.add_card_to_battlefield(0, crate::catalog::mountain());
        g.clear_sickness(m);
        g.add_card_to_hand(0, crate::catalog::lightning_bolt());
        let cfg = MctsConfig {
            iterations: 6,
            horizon_turns: 1,
            weights: EvalWeights::default(),
            menu_windows: MENU_MAIN | MENU_INSTANT | MENU_COMBAT,
            policy_slot: slot,
            menu_arms: 4,
            menu_instant_anchor: true,
            ..MctsConfig::default()
        }
        .with_combat_fix();
        let mut bot = MctsBot::new(cfg);
        let mut declared = 0;
        for _ in 0..6 {
            if g.step != TurnStep::DeclareAttackers {
                break;
            }
            let Some(a) = bot.next_action(&g, 0) else { break };
            declared += usize::from(matches!(a, GameAction::DeclareAttackers(_)));
            assert!(g.perform_action(a.clone()).is_ok(), "{a:?}");
        }
        super::super::net_eval::set_slot(slot, None);
        assert!(declared <= 1, "declared {declared} times in one step");
    }

    /// Phase 4's search over every window plays a legal game: every move
    /// it makes, in every window, is one the engine takes.
    #[test]
    fn the_search_over_every_window_plays_a_legal_game() {
        search_plays_a_legal_game(false);
    }

    /// ...and with the combat window's fix on: a spell before a declaration,
    /// the pass kept only to resolve it, the heuristic's declaration as an
    /// arm — every move still one the engine takes, and no window that
    /// never closes.
    #[test]
    fn the_search_with_the_combat_fix_plays_a_legal_game() {
        search_game_with(false, false, 10, true);
    }

    /// ...and with the policy pilot playing its rollouts.
    #[test]
    fn the_search_with_policy_rollouts_plays_a_legal_game() {
        search_plays_a_legal_game(true);
    }

    /// Phase 5: with capture on, a searched menu decision records the
    /// search's improved policy over its arms — logits, the rollouts behind
    /// each, the decision's kind — and the arms are drawn by Gumbel-top-k.
    #[test]
    fn the_sampled_search_records_its_improved_policy() {
        let _serial = decision_capture::TEST_SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        decision_capture::set_enabled(true);
        decision_capture::set_menu_only(true);
        let _ = decision_capture::drain();
        let before = decision_capture::pushed();
        search_game(false, true, 4);
        let rows = decision_capture::drain();
        decision_capture::set_menu_only(false);
        decision_capture::set_enabled(false);
        assert!(!rows.is_empty(), "no searched decision recorded");
        assert_eq!(decision_capture::pushed() - before, rows.len() as u64);
        for r in &rows {
            let v = r.values.as_ref().expect("a target");
            assert!(r.values_are_logits);
            assert_eq!(v.len(), r.successors.len());
            assert!(r.visits.as_ref().is_some_and(|n| n.len() == v.len() && n.iter().any(|&x| x > 0)));
            assert!(r.chosen < v.len() && v.iter().all(|x| x.is_finite()));
            assert!(r.successors.len() <= 4, "at most menu_arms arms");
        }
        assert!(rows.iter().any(|r| r.kind == Kind::Priority.index()), "a main-phase row");
    }

    /// A pinned decision (the live server's take-back guarantee) gets the
    /// same reply from the menu search every time, serial or split across
    /// workers.
    #[test]
    fn a_pinned_menu_search_replays_its_pick_serial_and_split() {
        use crate::server::mcts::{MENU_COMBAT, MENU_MAIN, MctsBot, MctsConfig, PinnedStreams};
        let _g = SLOT.lock().unwrap_or_else(|e| e.into_inner());
        let slot = super::super::net_eval::SLOT_FRA;
        super::super::net_eval::set_slot(slot, Some(std::sync::Arc::new(HashPolicy)));
        let w = EvalWeights::default();
        let seed = 11u64;
        let mut g = super::super::action_gap::start_game(&sealed_template(seed), &w, seed);
        let mut bots = [crate::server::HeuristicBot::with_weights(w), crate::server::HeuristicBot::with_weights(w)];
        let mut fuel = 3000;
        let seat = loop {
            fuel -= 1;
            assert!(fuel > 0 && !g.is_game_over(), "no searched main-phase decision reached");
            let s = g.active_player_idx;
            if g.turn_number >= 3
                && g.stack.is_empty()
                && g.pending_decision.is_none()
                && g.player_with_priority() == s
                && g.step == crate::game::TurnStep::PreCombatMain
                && decision_menu::menu(&g, s, &w).is_some_and(|m| m.moves.len() >= 3)
            {
                break s;
            }
            let mut acted = false;
            for (i, b) in bots.iter_mut().enumerate() {
                if let Some(a) = b.next_action(&g, i) {
                    acted = g.perform_action(a).is_ok();
                    break;
                }
            }
            if !acted {
                let _ = g.perform_action(GameAction::PassPriority);
            }
        };
        let mut picks = Vec::new();
        for threads in [1, 2] {
            let cfg = MctsConfig {
                iterations: 12,
                horizon_turns: 1,
                weights: w,
                menu_windows: MENU_MAIN | MENU_COMBAT,
                policy_slot: slot,
                menu_arms: 4,
                search_threads: threads,
                ..MctsConfig::default()
            };
            let pick = || {
                let _pin = PinnedStreams::install(99);
                MctsBot::new(cfg).next_action(&g, seat)
            };
            let first = pick();
            assert!(first.is_some());
            assert_eq!(first, pick(), "threads {threads}");
            picks.push(first);
        }
        // Since 2026-12-13 each rollout is seeded per job, not per worker
        // chunk: the pinned reply is the machine's core count's no longer.
        assert_eq!(picks[0], picks[1], "serial and split pick alike");
        super::super::net_eval::set_slot(slot, None);
    }

    /// The action head's references point at the right objects: through a
    /// heuristic game, every move on the list maps its card, targets,
    /// attackers and blockers to the encoded objects that are those cards,
    /// and the id list lines up with the encoding object for object.
    #[test]
    fn action_refs_name_the_objects_each_move_involves() {
        use crabomination_nn::NO_OBJECT;
        let w = EvalWeights::default();
        let seed = 13u64;
        let mut g = super::super::action_gap::start_game(&sealed_template(seed), &w, seed);
        let mut bots = [crate::server::HeuristicBot::with_weights(w), crate::server::HeuristicBot::with_weights(w)];
        let (mut checked, mut sourced, mut combat) = (0usize, 0usize, 0usize);
        for _ in 0..1500 {
            if g.is_game_over() || g.turn_number > 9 {
                break;
            }
            for seat in 0..2 {
                let Some(m) = decision_menu::menu(&g, seat, &w) else { continue };
                let (root, ids) = super::super::encode::encode_state_with_ids(&g, seat, super::super::net_eval::vocab());
                assert_eq!(ids.len(), root.len());
                for a in &m.moves {
                    for (r, o) in action_refs(seat, &ids, a) {
                        checked += 1;
                        if o == NO_OBJECT {
                            continue;
                        }
                        let id = ids[o as usize].expect("a reference names a card");
                        let named = match a {
                            GameAction::DeclareAttackers(v) => v.iter().any(|x| x.attacker == id),
                            GameAction::DeclareBlockers(v) => v.iter().any(|(b, at)| *b == id || *at == id),
                            _ => format!("{a:?}").contains(&format!("CardId({})", id.0)),
                        };
                        assert!(named, "{a:?}: role {r} -> {id:?}");
                        sourced += usize::from(r == role::SOURCE);
                        combat += usize::from(r == role::ATTACKER || r == role::BLOCKER);
                    }
                }
            }
            let mut acted = false;
            for (i, b) in bots.iter_mut().enumerate() {
                if let Some(a) = b.next_action(&g, i) {
                    acted = g.perform_action(a).is_ok();
                    break;
                }
            }
            if !acted {
                let _ = g.perform_action(GameAction::PassPriority);
            }
        }
        assert!(sourced > 20 && combat > 5, "checked {checked}, sourced {sourced}, combat {combat}");
    }

    fn search_plays_a_legal_game(policy_rollouts: bool) {
        search_game(policy_rollouts, false, if policy_rollouts { 5 } else { 8 });
    }

    fn search_game(policy_rollouts: bool, menu_sample: bool, last_turn: u32) {
        search_game_with(policy_rollouts, menu_sample, last_turn, false);
    }

    /// `combat_fix`: the search as adopted (`MctsConfig::with_combat_fix`).
    fn search_game_with(policy_rollouts: bool, menu_sample: bool, last_turn: u32, combat_fix: bool) {
        use crate::server::mcts::{MENU_COMBAT, MENU_INSTANT, MENU_MAIN, MENU_PROMPT, MctsBot, MctsConfig};
        let _g = SLOT.lock().unwrap_or_else(|e| e.into_inner());
        let slot = super::super::net_eval::SLOT_FRA;
        super::super::net_eval::set_slot(slot, Some(std::sync::Arc::new(HashPolicy)));
        let cfg = MctsConfig {
            iterations: if policy_rollouts { 3 } else { 6 },
            horizon_turns: 1,
            weights: EvalWeights::default(),
            menu_windows: MENU_MAIN | MENU_INSTANT | MENU_COMBAT | MENU_PROMPT,
            policy_slot: slot,
            menu_arms: 4,
            policy_rollouts,
            menu_sample,
            ..MctsConfig::default()
        };
        let cfg = if combat_fix { cfg.with_combat_fix() } else { cfg };
        let seed = 7u64;
        let mut g = super::super::action_gap::start_game(&sealed_template(seed), &cfg.weights, seed);
        let mut bots = [MctsBot::new(cfg), MctsBot::new(cfg)];
        let (mut fuel, mut stalled, mut declared) = (4000, 0, 0);
        let mut last_decl: Option<(u32, crate::game::types::TurnStep, usize)> = None;
        while fuel > 0 && !g.is_game_over() && g.turn_number <= last_turn && stalled < 50 {
            fuel -= 1;
            let mut acted = false;
            for (seat, bot) in bots.iter_mut().enumerate() {
                let Some(a) = bot.next_action(&g, seat) else { continue };
                if matches!(a, GameAction::DeclareAttackers(ref v) if !v.is_empty()) {
                    declared += 1;
                }
                if matches!(a, GameAction::DeclareAttackers(_) | GameAction::DeclareBlockers(_)) {
                    let here = (g.turn_number, g.step, seat);
                    assert_ne!(last_decl, Some(here), "declared twice in one step: {a:?}");
                    last_decl = Some(here);
                }
                let r = g.perform_action(a.clone());
                assert!(r.is_ok(), "the engine refused the search's {a:?}: {r:?}");
                acted = true;
                break;
            }
            if acted {
                stalled = 0;
            } else {
                stalled += 1;
                let _ = g.perform_action(GameAction::PassPriority);
            }
        }
        super::super::net_eval::set_slot(slot, None);
        assert!(stalled < 50, "stalled at {:?}", g.step);
        assert!(g.turn_number > 3, "the game advanced");
        let _ = declared;
    }
}
