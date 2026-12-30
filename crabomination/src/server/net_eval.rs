//! Global registry of loaded value nets, keyed by the small slot id that
//! [`EvalWeights::net_slot`](super::bot::EvalWeights::net_slot) carries.
//!
//! A registry, not a field: `EvalWeights` is `Copy` and threads through ~30
//! free evaluation functions, so a one-byte slot id keeps every hot-path
//! signature and the profile system intact and lets two nets coexist in one
//! process (the training gatekeeper's candidate vs best).
//!
//! The hot path pays one atomic load per lookup: each thread caches the
//! slot table and refreshes only when the write generation moves, so
//! evaluation inside simulation loops never touches the `RwLock`.

use std::cell::RefCell;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock, RwLock};

use crabomination_nn::{EncodedState, NetEvaluator, PlayNet};

use super::encode::{Vocab, encode_state};
use crate::game::GameState;

/// The promoted net actors and ladder profiles play with.
pub const SLOT_BEST: u8 = 1;
/// The training loop's un-promoted checkpoint, for gatekeeper matches.
pub const SLOT_CANDIDATE: u8 = 2;
/// The Reality Fracture net: the client's leaf for an FRA game
/// (`fra_mode::is_fra_game`), since the champion is the SOS net and reads
/// FRA's cards off its vocabulary (round 82: +3.75 as the search leaf).
pub const SLOT_FRA: u8 = 3;
/// The files of [`SLOT_BEST`] and of the policy net that a game's own bots
/// play with, unless `CRAB_NET` and `CRAB_POLICY_NET` name others.
pub const CHAMPION_NET: &str = "nets/champion.safetensors";
pub const POLICY_NET: &str = "nets/policy-champion.safetensors";
/// Its files ([`load_slot`]: a comma list is an ensemble), four nets of one
/// recipe on encoder v9 (`menu::bots::local_bot`). The leaf before them, the
/// four hard-row nets `fra-hard-s*.safetensors` (encoder v8), is in git at
/// ed8bb9a41.
pub const FRA_NET: &str = "nets/fra-v9-s43.safetensors,nets/fra-v9-s97.safetensors,\
nets/fra-v9-s151.safetensors,nets/fra-v9-s199.safetensors";
/// A second policy net and a second value net, for a ladder cell that
/// pits two generations of the phase-5 loop against each other
/// (`bot_ladder`'s `-pb` / `-vb` suffixes).
pub const SLOT_POLICY_B: u8 = 4;
pub const SLOT_VALUE_B: u8 = 5;
const NUM_SLOTS: usize = 6;

/// The slot table: one optional evaluator per slot, shared by the global
/// `SLOTS` and each thread's generation-tagged `CACHE`.
type SlotTable = [Option<Arc<dyn NetEvaluator>>; NUM_SLOTS];

static SLOTS: RwLock<SlotTable> =
    RwLock::new([None, None, None, None, None, None]);
static GENERATION: AtomicU64 = AtomicU64::new(0);

/// The encoder vocabulary every net in the registry must match. Built
/// once; the ML scope is SOS sealed (see `encode`).
pub fn vocab() -> &'static Vocab {
    static VOCAB: OnceLock<Vocab> = OnceLock::new();
    VOCAB.get_or_init(Vocab::sos_sealed)
}

/// Install (or clear, with `None`) a slot — a local [`PlayNet`] or any
/// other [`NetEvaluator`] (the training harness installs a batched GPU
/// client here). Running bots pick the change up at their next
/// evaluation via the generation counter.
pub fn set_slot(slot: u8, net: Option<Arc<dyn NetEvaluator>>) {
    assert!((slot as usize) < NUM_SLOTS && slot != 0, "slot {slot} out of range");
    SLOTS.write().unwrap()[slot as usize] = net;
    GENERATION.fetch_add(1, Ordering::Release);
}

/// The net file at `path` as the program itself carries it: the ones above,
/// in a build with the `built-in-nets` feature.
#[cfg(feature = "built-in-nets")]
fn built_in(path: &str) -> Option<&'static [u8]> {
    macro_rules! nets {
        ($($file:literal),* $(,)?) => {
            match path {
                $(concat!("nets/", $file) => Some(include_bytes!(concat!("../../../nets/", $file)).as_slice()),)*
                _ => None,
            }
        };
    }
    nets!(
        "champion.safetensors",
        "policy-champion.safetensors",
        "fra-v9-s43.safetensors",
        "fra-v9-s97.safetensors",
        "fra-v9-s151.safetensors",
        "fra-v9-s199.safetensors",
    )
}

#[cfg(not(feature = "built-in-nets"))]
fn built_in(_path: &str) -> Option<&'static [u8]> {
    None
}

/// The net files this program was handed, where it has no disk to read them
/// from (a browser): see [`provide`].
static PROVIDED: RwLock<Vec<(String, &'static [u8])>> = RwLock::new(Vec::new());

/// `path` is this file, from here to the end of the program.
pub fn provide(path: String, file: Vec<u8>) {
    PROVIDED.write().unwrap().push((path, file.leak()));
}

/// The file at `path`, if it needn't be read from disk.
fn at_hand(path: &str) -> Option<&'static [u8]> {
    let provided = || PROVIDED.read().unwrap().iter().find(|(name, _)| name == path).map(|(_, file)| *file);
    built_in(path).or_else(provided)
}

/// Whether [`load_slot`] would find every net of `path`, which may be a list.
pub fn net_exists(path: &str) -> bool {
    path.split(',')
        .filter(|p| !p.is_empty() && !p.starts_with("kappa="))
        .all(|p| at_hand(p).is_some() || std::path::Path::new(p).exists())
}

/// Read a safetensors weights file into a slot, checking it against the
/// encoder vocabulary first — a size mismatch means the net was trained
/// against a different card list and its indices would silently mean the
/// wrong cards.
///
/// A path holding commas (`a.safetensors,b.safetensors,..`) loads every file
/// and installs their [`Ensemble`] (2026-12-02 x20 item 10). An item
/// `kappa=K` sets the ensemble's uncertainty weight (x28; default 0).
pub fn load_slot(slot: u8, path: &std::path::Path) -> Result<(), String> {
    let text = path.to_string_lossy();
    if text.contains(',') {
        let mut kappa = 0.0f32;
        let mut nets = Vec::new();
        for p in text.split(',').filter(|p| !p.is_empty()) {
            if let Some(k) = p.strip_prefix("kappa=") {
                kappa = k.parse().map_err(|e| format!("{p}: {e}"))?;
            } else {
                nets.push(load_play_net(std::path::Path::new(p))?);
            }
        }
        set_slot(slot, Some(Arc::new(Ensemble(nets, kappa))));
        return Ok(());
    }
    set_slot(slot, Some(Arc::new(load_play_net(path)?)));
    Ok(())
}

/// Several value nets read as one: the mean of their win probabilities.
/// Every other head (policy, action, belief) answers from the first net, so
/// an ensemble of value nets changes only the leaf value. Seed-averaged
/// nets are usually better calibrated than any one of them, and the net's
/// forward is a small share of a searched decision (6.7 % at the 2026-12-01
/// client-pilot breakdown), so n nets cost far less than n times the time.
///
/// The second field, κ, prices the members' disagreement: the value is
/// `mean − κ · std` (population std of the member probabilities), clamped
/// to [0, 1]. κ > 0 is pessimistic about positions the nets disagree on,
/// κ < 0 optimistic; 0 is the plain mean (x28, 2026-12-05).
pub struct Ensemble(pub Vec<PlayNet>, pub f32);

/// `CRAB_ENSEMBLE_CENSUS=1` (2026-12-20, PERF "(V9)" step 0): would one
/// ensemble member per rollout pick the same move? The ensemble keeps each
/// leaf's member values on the thread; the menu search scores every rollout
/// a second way (the mean, shifted to member `k mod n`, k = the rollout's
/// ordinal in its arm's round) and compares the two picks over the same
/// rollouts at each decision. An approximation of the real lever (the
/// halving schedule would follow the cheaper values too), enough to size it.
pub mod ensemble_census {
    use std::cell::RefCell;
    use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

    thread_local! {
        static LAST: RefCell<Vec<f32>> = const { RefCell::new(Vec::new()) };
    }
    /// `[0 decisions compared, 1 picks differ, 2 leaves seen]`.
    pub static N: [AtomicU64; 3] = [const { AtomicU64::new(0) }; 3];

    pub fn on() -> bool {
        static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        *ON.get_or_init(|| std::env::var("CRAB_ENSEMBLE_CENSUS").is_ok_and(|v| !v.is_empty() && v != "0"))
    }

    pub(crate) fn store(members: &[f32]) {
        N[2].fetch_add(1, Relaxed);
        LAST.with(|l| {
            let mut l = l.borrow_mut();
            l.clear();
            l.extend_from_slice(members);
        });
    }

    /// The last leaf's member values on this thread, cleared.
    pub(crate) fn take() -> Vec<f32> {
        LAST.with(|l| std::mem::take(&mut *l.borrow_mut()))
    }

    pub(crate) fn decision(differs: bool) {
        N[0].fetch_add(1, Relaxed);
        N[1].fetch_add(differs as u64, Relaxed);
    }

    pub fn report() -> Option<String> {
        if !on() {
            return None;
        }
        let n: Vec<u64> = N.iter().map(|x| x.load(Relaxed)).collect();
        Some(format!(
            "  ensemble_census {} menu decisions, one-member-per-rollout pick differs {:.2} % ({}); {} ensemble leaves",
            n[0],
            if n[0] == 0 { 0.0 } else { 100.0 * n[1] as f64 / n[0] as f64 },
            n[1],
            n[2],
        ))
    }
}

impl NetEvaluator for Ensemble {
    fn eval(&self, s: EncodedState) -> f32 {
        let n = self.0.len() as f32;
        if ensemble_census::on() {
            let ps: Vec<f32> = self.0.iter().map(|net| net.eval(s.clone())).collect();
            ensemble_census::store(&ps);
            let mean = ps.iter().sum::<f32>() / n;
            if self.1 == 0.0 {
                return mean;
            }
            let sd = (ps.iter().map(|p| (p - mean).powi(2)).sum::<f32>() / n).sqrt();
            return (mean - self.1 * sd).clamp(0.0, 1.0);
        }
        if self.1 == 0.0 {
            return self.0.iter().map(|net| net.eval(s.clone())).sum::<f32>() / n;
        }
        let ps: Vec<f32> = self.0.iter().map(|net| net.eval(s.clone())).collect();
        let mean = ps.iter().sum::<f32>() / n;
        let sd = (ps.iter().map(|p| (p - mean).powi(2)).sum::<f32>() / n).sqrt();
        (mean - self.1 * sd).clamp(0.0, 1.0)
    }
    fn eval_policy(&self, s: EncodedState) -> Option<f32> {
        self.0[0].eval_policy(s)
    }
    fn eval_policy_kind(&self, s: EncodedState, kind: u8) -> Option<f32> {
        self.0[0].eval_policy_kind(s, kind)
    }
    fn eval_action_terms(&self, root: EncodedState, kind: u8, cands: &[Vec<crabomination_nn::ActionRef>]) -> Option<Vec<f32>> {
        self.0[0].eval_action_terms(root, kind, cands)
    }
    fn has_action(&self) -> bool {
        self.0[0].has_action()
    }
    fn action_root_only(&self) -> bool {
        self.0[0].action_root_only()
    }
    fn has_policy(&self) -> bool {
        self.0[0].has_policy()
    }
    fn eval_opp_hand(&self, s: EncodedState) -> Option<Vec<f32>> {
        self.0[0].eval_opp_hand(s)
    }
    fn has_opp(&self) -> bool {
        self.0[0].has_opp()
    }
}

fn load_play_net(path: &std::path::Path) -> Result<PlayNet, String> {
    let mut net = match path.to_str().and_then(at_hand) {
        Some(bytes) => PlayNet::load(bytes),
        None => PlayNet::load(&std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?),
    }.map_err(|e| format!("{}: {e}", path.display()))?;
    // A net trained against a shorter, post-freeze vocabulary is loadable:
    // card names own a frozen embedding index (`server::vocab_snapshot`),
    // so the table only grows at the end and a card this net never saw
    // embeds as zeros. Anything older, or longer, is refused.
    crate::server::vocab_snapshot::vocab_fit(net.vocab_size(), vocab().size())
        .map_err(|e| format!("{}: {e}", path.display()))?;
    net.pad_vocab(vocab().size())
        .map_err(|e| format!("{}: {e:?}", path.display()))?;
    Ok(net)
}

thread_local! {
    static CACHE: RefCell<(u64, SlotTable)> =
        const { RefCell::new((u64::MAX, [None, None, None, None, None, None])) };
}

fn net_for(slot: u8) -> Option<Arc<dyn NetEvaluator>> {
    let generation = GENERATION.load(Ordering::Acquire);
    CACHE.with(|c| {
        let mut c = c.borrow_mut();
        if c.0 != generation {
            *c = (generation, SLOTS.read().unwrap().clone());
        }
        c.1.get(slot as usize)?.clone()
    })
}

/// The slot's net for `state`, or `None` when the slot is empty *or* the
/// state is not [`super::encode::encodable`] (a Commander pod). Every caller
/// already treats `None` as "use the heuristic", so a pod bot built on a net
/// profile plays on the material leaf instead of crashing.
pub(crate) fn net_for_state(state: &GameState, slot: u8) -> Option<Arc<dyn NetEvaluator>> {
    if !super::encode::encodable(state) {
        return None;
    }
    net_for(slot)
}

/// The table net (ML_NOTES "One model for every mode"): not a
/// [`NetEvaluator`] — it reads a whole table ([`super::encode_table`]), any
/// seat count — so it lives beside the slot table, addressed by this slot
/// number in `EvalWeights::net_slot`.
pub const SLOT_TABLE: u8 = 200;

struct TableSlot {
    net: crabomination_nn::table::TableNet,
}

static TABLE: RwLock<Option<Arc<TableSlot>>> = RwLock::new(None);

/// The card pool the table net's states carry and the honest redeal deals
/// from: `None` reads each game's own (`table_selfplay::pool_for`, which
/// cannot tell a cube duel from a sealed one).
static TABLE_POOL: RwLock<Option<&'static crate::table_selfplay::PoolIx>> = RwLock::new(None);

/// Pin (or unpin) [`TABLE_POOL`] without reloading the net — a client
/// starting a match of a known format.
pub fn pin_table_pool(pool: Option<&'static crate::table_selfplay::PoolIx>) {
    *TABLE_POOL.write().unwrap() = pool;
}

fn table_pool(state: &GameState) -> &'static crate::table_selfplay::PoolIx {
    (*TABLE_POOL.read().unwrap()).unwrap_or_else(|| crate::table_selfplay::pool_for(state, vocab()))
}

/// Load a table net (`table_train`'s export) for [`SLOT_TABLE`]; `pool`
/// pins the card pool, else each game's own is used.
pub fn load_table(path: &std::path::Path, pool: Option<&'static crate::table_selfplay::PoolIx>) -> Result<(), String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut net = crabomination_nn::table::TableNet::load(&bytes).map_err(|e| format!("{}: {e}", path.display()))?;
    net.pad_vocab(vocab().size()).map_err(|e| format!("{}: {e}", path.display()))?;
    *TABLE.write().unwrap() = Some(Arc::new(TableSlot { net }));
    pin_table_pool(pool);
    Ok(())
}

/// The table net's chance that `seat` wins, any seat count.
fn table_win_prob(state: &GameState, seat: usize) -> Option<f32> {
    let slot = TABLE.read().unwrap().clone()?;
    let mut t = super::encode_table::encode_table(state, seat, vocab());
    if slot.net.has_pool() {
        let pool = table_pool(state);
        t.pool = Some(pool.pool.clone());
    }
    Some(slot.net.win_prob(&t))
}

/// The pool the honest redeal deals `state`'s hidden cards from: the table
/// slot's pinned pool, else the game's own (`table_selfplay::pool_for`).
/// `None` without a table net.
pub fn redeal_pool(state: &GameState) -> Option<&'static crate::table_selfplay::PoolIx> {
    TABLE.read().unwrap().as_ref()?;
    Some(table_pool(state))
}

/// Whether the loaded table net carries the belief head (the honest
/// redeal's input).
pub fn table_has_belief() -> bool {
    TABLE.read().unwrap().as_ref().is_some_and(|s| s.net.has_belief() && s.net.has_pool())
}

/// The table net's belief from `seat`'s view over `pool`: per slot from 1
/// (`encode_table::table_slots` order), the `(hand, library)` logits over
/// the pool. `None` without a table net or its belief head. The second
/// value identifies the net, for a caller caching by state.
pub fn table_belief(
    state: &GameState,
    seat: usize,
    pool: &crate::table_selfplay::PoolIx,
) -> Option<(crabomination_nn::table::TableState, usize)> {
    let slot = TABLE.read().unwrap().clone()?;
    if !slot.net.has_belief() || !slot.net.has_pool() {
        return None;
    }
    let mut t = super::encode_table::encode_table(state, seat, vocab());
    t.pool = Some(pool.pool.clone());
    Some((t, Arc::as_ptr(&slot) as usize))
}

/// [`table_belief`]'s forward pass over an encoded state.
pub fn table_belief_logits(t: &crabomination_nn::table::TableState) -> Option<Vec<(Vec<f32>, Vec<f32>)>> {
    let slot = TABLE.read().unwrap().clone()?;
    slot.net.belief(t)
}

/// The net's win probability for `seat`, or `None` when the slot is empty
/// or the state is not a two-seat game (callers fall back to the heuristic).
/// [`SLOT_TABLE`] reads the table net, at any seat count.
pub fn win_prob(state: &GameState, seat: usize, slot: u8) -> Option<f32> {
    if slot == SLOT_TABLE {
        return table_win_prob(state, seat);
    }
    let net = net_for_state(state, slot)?;
    let enc = {
        let _t = super::mcts::timing::lap(&super::mcts::timing::ENC_NS);
        encode_state(state, seat, vocab())
    };
    let _t = super::mcts::timing::lap(&super::mcts::timing::FWD_NS);
    let p = net.eval(enc);
    Some(if slot == SLOT_CANDIDATE {
        super::posterior::value::adjust(state, seat, p)
    } else {
        p
    })
}

/// The policy head's logit for `seat` — the Gumbel search's prior score
/// over a candidate's successor state. `None` when the slot is empty *or*
/// its net carries no policy head; the search falls back to its heuristic
/// priors either way.
pub fn policy_logit(state: &GameState, seat: usize, slot: u8) -> Option<f32> {
    let net = net_for_state(state, slot)?;
    net.eval_policy(encode_state(state, seat, vocab()))
}

/// [`policy_logit`] for a decision of kind `kind` (`decision_menu::Kind::
/// index`): the shared head plus the kind table's row when the net has one.
pub fn policy_logit_kind(state: &GameState, seat: usize, slot: u8, kind: u8) -> Option<f32> {
    let net = net_for_state(state, slot)?;
    net.eval_policy_kind(encode_state(state, seat, vocab()), kind)
}

/// The action head's term for each move of a decision (`refs[c]` move
/// `c`'s objects in `root`'s encoding), from the net in `slot` — `None`
/// when the slot is empty or its net has no action head.
pub fn policy_action_terms(
    root: &crabomination_nn::EncodedState,
    slot: u8,
    kind: u8,
    refs: &[Vec<crabomination_nn::ActionRef>],
) -> Option<Vec<f32>> {
    net_for(slot)?.eval_action_terms(root.clone(), kind, refs)
}

/// Whether the slot's net can answer [`policy_logit`] at all — checked at
/// startup so "learned priors" vs "heuristic fallback" is reported once, not
/// discovered mid-game.
pub fn slot_has_policy(slot: u8) -> bool {
    net_for(slot).is_some_and(|n| n.has_policy())
}

/// Whether there is a net in `slot`.
pub fn slot_loaded(slot: u8) -> bool {
    net_for(slot).is_some()
}

/// Whether the net in `slot` carries the action head.
pub fn slot_has_action(slot: u8) -> bool {
    net_for(slot).is_some_and(|n| n.has_action())
}

/// Whether the net in `slot` scores a decision's moves from the decision
/// state alone ([`crabomination_nn::ACTION_ROOT_ONLY`]): one forward, no
/// successor states.
pub fn slot_root_only(slot: u8) -> bool {
    net_for(slot).is_some_and(|n| n.has_action() && n.action_root_only())
}

/// Per-name probabilities that the opponent holds each vocabulary card,
/// from the slot net's belief head — the weighted redeal's input. `None`
/// when the slot is empty or its net carries no belief head.
pub fn opp_hand_probs(state: &GameState, seat: usize, slot: u8) -> Option<Vec<f32>> {
    let net = net_for_state(state, slot)?;
    net.eval_opp_hand(encode_state(state, seat, vocab()))
}

/// The viewer's win chance for the client's meter: the FRA net in an FRA
/// game when one is loaded, else the champion ([`SLOT_BEST`]); `None` with
/// no net loaded (a network server) or at more than two seats. The encoder
/// reads the viewer's own cards and only the opponent's *counts*, so the
/// number tells the viewer nothing their seat can't see.
pub fn viewer_win_prob(state: &GameState, seat: usize) -> Option<f32> {
    let fra = crate::fra_mode::is_fra_game(state) && net_for(SLOT_FRA).is_some();
    let p = win_prob(state, seat, if fra { SLOT_FRA } else { SLOT_BEST })?;
    // CR 104.3c's exceptions: a "win instead" static (Laboratory Maniac)
    // or a can't-lose seat (Platinum Angel) turns the race off.
    let exempt = |s: usize| {
        state.player_cant_lose_game(s)
            || state.battlefield.iter().any(|c| {
                c.controller == s
                    && c.definition
                        .static_abilities
                        .iter()
                        .any(|sa| matches!(sa.effect, crate::effect::StaticEffect::WinInsteadOfDrawFromEmpty))
            })
    };
    if exempt(0) || exempt(1) {
        return Some(p);
    }
    // Lethal on board against a defender who can do nothing about it.
    let active = state.active_player_idx;
    if forced_lethal(state, active) {
        return Some(if active == seat { 1.0 } else { 0.0 });
    }
    let me_active = state.on_active_team(seat);
    let drawn = state.step >= crate::game::TurnStep::Draw;
    // The doomed player's current turn is their last; whether it can still
    // win decides it (the race is otherwise lost already).
    let last_turn_live = could_win_this_turn(state, state.active_player_idx, seat);
    Some(deck_out_adjust(
        p,
        state.players[seat].library.len(),
        state.players[1 - seat].library.len(),
        me_active,
        drawn,
        last_turn_live,
    ))
}

/// An upper bound on whether the active seat `d` can still win this turn:
/// its attack-capable (or attacking) creatures' power, doubled for double
/// strike and with blockers ignored, reaches the other seat's life; or it
/// holds a card it might cast or an ability it might activate (the hidden
/// hand of a seat other than `viewer` counts by size: the meter reads only
/// what the viewer sees); or something is on the stack, or a poison source
/// is in play. `false` means the turn cannot be won.
fn could_win_this_turn(state: &GameState, d: usize, viewer: usize) -> bool {
    use crate::card::Keyword;
    use crate::game::TurnStep;
    if !state.stack.is_empty() {
        return true;
    }
    let mana = super::bot::mana_upper_bound(state, d);
    let hand = &state.players[d].hand;
    let castable = if d == viewer {
        hand.iter().any(|c| !c.definition.is_land() && c.definition.cost.cmc() <= mana)
    } else {
        !hand.is_empty() && mana > 0
    };
    if castable {
        return true;
    }
    let mine = || state.battlefield.iter().filter(|c| c.controller == d);
    let activatable = mine().any(|c| {
        c.definition.activated_abilities.iter().any(|ab| {
            !crate::game::actions::is_mana_ability_public(&ab.effect)
                && ab.mana_cost.cmc() <= mana
                && (!ab.tap_cost || !c.tapped)
        })
    });
    if activatable || mine().any(|c| c.has_keyword(&Keyword::Infect)) {
        return true;
    }
    let declared = !state.attacking().is_empty();
    let reach: i32 = match state.step {
        TurnStep::CombatDamage | TurnStep::EndCombat | TurnStep::PostCombatMain | TurnStep::End | TurnStep::Cleanup => 0,
        _ if declared => state
            .attacking()
            .iter()
            .filter_map(|a| state.battlefield.find_by_id(a.attacker))
            .map(|c| strike(state, c))
            .fold(0, i32::saturating_add),
        _ => mine().filter(|c| state.computed_is_creature(c) && c.can_attack()).map(|c| strike(state, c)).fold(0, i32::saturating_add),
    };
    reach >= state.effective_life(1 - d)
}

/// The active seat `a` wins this turn by attacking, whatever the other seat
/// does: the defender has no untapped creature, no card in hand, no mana,
/// no non-mana ability and nothing on the stack, and can lose; and `a`'s
/// attack-capable (or declared) creatures deal its life in damage or its
/// remaining poison in infect. Blocks, tricks and fogs need a card, mana or
/// a creature, so none is possible. (An unblockable lethal attacker at a
/// defenceless opponent read 0.93 on the meter, 2026-12-08.)
fn forced_lethal(state: &GameState, a: usize) -> bool {
    use crate::card::Keyword;
    use crate::game::TurnStep;
    let d = 1 - a;
    if !state.stack.is_empty()
        || !matches!(
            state.step,
            TurnStep::Upkeep | TurnStep::Draw | TurnStep::PreCombatMain | TurnStep::BeginCombat | TurnStep::DeclareAttackers | TurnStep::DeclareBlockers
        )
        || !state.players[d].hand.is_empty()
        || super::bot::mana_upper_bound(state, d) > 0
        || state.player_cant_lose_game(d)
    {
        return false;
    }
    let theirs = || state.battlefield.iter().filter(|c| c.controller == d);
    if theirs().any(|c| state.computed_is_creature(c) && !c.tapped)
        || theirs().any(|c| c.definition.activated_abilities.iter().any(|ab| !crate::game::actions::is_mana_ability_public(&ab.effect)))
    {
        return false;
    }
    let declared = !state.attacking().is_empty();
    let hitters: Vec<&crate::card::CardInstance> = if declared {
        // One aimed at a planeswalker or battle leaves the player's life alone.
        state
            .attacking()
            .iter()
            .filter(|x| x.target == crate::game::types::AttackTarget::Player(d))
            .filter_map(|x| state.battlefield.find_by_id(x.attacker))
            .collect()
    } else if state.step <= TurnStep::DeclareAttackers {
        state
            .battlefield
            .iter()
            .filter(|c| c.controller == a && state.computed_is_creature(c) && c.can_attack())
            .collect()
    } else {
        Vec::new()
    };
    let (mut damage, mut poison) = (0i32, 0i32);
    for c in hitters {
        let n = strike(state, c);
        if c.has_keyword(&Keyword::Infect) {
            poison = poison.saturating_add(n);
        } else {
            damage = damage.saturating_add(n);
        }
    }
    (damage > 0 && damage >= state.effective_life(d)) || (poison > 0 && poison >= 10 - state.players[d].poison_counters as i32)
}

/// `c`'s combat damage this turn, at most: power, twice with double strike.
fn strike(state: &GameState, c: &crate::card::CardInstance) -> i32 {
    let power = state.computed_permanent(c.id).map_or(0, |cp| cp.power).max(0);
    if c.has_keyword(&crate::card::Keyword::DoubleStrike) { power.saturating_mul(2) } else { power }
}

/// The meter's deck-out correction. The value net sees library sizes but
/// learned little from them (decking ends few self-play games), so it read
/// a stalled board as even when the viewer was certain to deck first (a
/// client game, 2026-12-08). At one draw a turn, whoever decks first loses
/// unless they win before; the estimate is pulled toward that outcome by
/// half per turn the doomed player has left to act (0 turns: all the way).
/// `me_active`/`drawn`: whose turn it is and whether its draw is past.
/// Extra draws and mill only make the real clock shorter.
fn deck_out_adjust(p: f32, my_lib: usize, opp_lib: usize, me_active: bool, drawn: bool, last_turn_live: bool) -> f32 {
    // Who draws next: the active player before their draw step, else the
    // other. A player with L cards dies on their (L+1)-th draw, at global
    // draw index 2L (if they draw next) or 2L+1.
    let me_next = me_active != drawn;
    let my_death = 2 * my_lib + usize::from(!me_next);
    let opp_death = 2 * opp_lib + usize::from(me_next);
    // Turns the doomed player can still act in: one per surviving draw,
    // plus the current turn if it is theirs and its draw is past — unless
    // that current turn is the last and cannot be won (a stall with an
    // empty library read only halved, 2026-12-08).
    let turns_left = |lib: usize, active: bool| {
        let now = active && drawn;
        if lib == 0 && now && !last_turn_live { 0 } else { lib + usize::from(now) }
    };
    if my_death < opp_death {
        let t = turns_left(my_lib, me_active);
        p * (1.0 - 0.5f32.powi(t.min(30) as i32))
    } else {
        let t = turns_left(opp_lib, !me_active);
        1.0 - (1.0 - p) * (1.0 - 0.5f32.powi(t.min(30) as i32))
    }
}

/// Whether the slot's net can answer [`opp_hand_probs`] at all.
pub fn slot_has_opp(slot: u8) -> bool {
    net_for(slot).is_some_and(|n| n.has_opp())
}

/// Tests that install a net into [`SLOT_FRA`] hold this: the slots are
/// process-global, and no test installs into the FRA slot without it.
#[cfg(test)]
pub(crate) static FRA_SLOT_TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[cfg(test)]
mod tests {
    use super::*;
    use crabomination_nn::{GLOBAL_FEATS, NUM_GROUPS, OBJ_FEATS, to_safetensors};

    /// A minimal valid net whose output depends only on the bias, so the
    /// probability is predictable without arithmetic.
    fn constant_net(logit: f32) -> PlayNet {
        constant_net_with(logit, Vec::new())
    }

    fn constant_net_with(logit: f32, heads: Vec<(&str, Vec<usize>, Vec<f32>)>) -> PlayNet {
        let h = 1usize;
        let trunk_in = NUM_GROUPS * 2 * h + GLOBAL_FEATS;
        let mut tensors = vec![
            ("emb.weight", vec![vocab().size(), 1], vec![0.0; vocab().size()]),
            ("obj.weight", vec![1, 1 + OBJ_FEATS], vec![0.0; 1 + OBJ_FEATS]),
            ("obj.bias", vec![1], vec![0.0]),
            ("trunk1.weight", vec![1, trunk_in], vec![0.0; trunk_in]),
            ("trunk1.bias", vec![1], vec![0.0]),
            ("trunk2.weight", vec![1, 1], vec![0.0]),
            ("trunk2.bias", vec![1], vec![0.0]),
            ("head_win.weight", vec![1, 1], vec![0.0]),
            ("head_win.bias", vec![1], vec![logit]),
        ];
        tensors.extend(heads);
        PlayNet::load(&to_safetensors(&tensors)).expect("constant net loads")
    }

    /// An ensemble's value is the mean of its members' probabilities
    /// (logits 0 and ln 3: 0.5 and 0.75, mean 0.625), not of their logits.
    #[test]
    fn an_ensemble_averages_member_probabilities() {
        let e = Ensemble(vec![constant_net(0.0), constant_net(3f32.ln())], 0.0);
        let p = e.eval(EncodedState::default());
        assert!((p - 0.625).abs() < 1e-5, "{p}");
        // x28: κ = 1 subtracts the members' std (0.125 here).
        let e = Ensemble(vec![constant_net(0.0), constant_net(3f32.ln())], 1.0);
        let p = e.eval(EncodedState::default());
        assert!((p - 0.5).abs() < 1e-5, "{p}");
    }

    /// An ensemble has the belief head its first net has.
    #[test]
    fn an_ensemble_reports_its_opponent_head() {
        let n = vocab().size();
        let net = constant_net_with(
            0.0,
            vec![("head_opp.weight", vec![n, 1], vec![0.0; n]), ("head_opp.bias", vec![n], vec![0.0; n])],
        );
        assert!(Ensemble(vec![net], 0.0).has_opp());
        assert!(!Ensemble(vec![constant_net(0.0)], 0.0).has_opp());
    }

    /// Lethal power aimed at a planeswalker takes no player's life.
    #[test]
    fn attackers_at_a_planeswalker_are_no_certain_win() {
        use crate::game::{Attack, AttackTarget, GameAction, TurnStep};
        let mut g = crate::game::two_player_game();
        g.players[1].life = 2;
        let bear = g.add_card_to_battlefield(0, crate::catalog::grizzly_bears());
        g.clear_sickness(bear);
        let walker = g.add_card_to_battlefield(1, crate::catalog::jace_beleren());
        g.battlefield_find_mut(walker).unwrap().add_counters(crate::card::CounterType::Loyalty, 3);
        g.step = TurnStep::DeclareAttackers;
        g.priority.player_with_priority = 0;
        for (target, certain) in [(AttackTarget::Player(1), true), (AttackTarget::Planeswalker(walker), false)] {
            let mut g = g.clone();
            g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker: bear, target }])).expect("attack");
            assert_eq!(forced_lethal(&g, 0), certain, "{target:?}");
        }
    }

    /// The meter in a decking race (a client game, 2026-12-08: the viewer
    /// was certain to deck first and the meter read the board as even).
    #[test]
    fn deck_out_adjust_reads_the_decking_race() {
        // Viewer's library empty, opponent's turn: the next draw kills.
        assert_eq!(deck_out_adjust(0.6, 0, 10, false, true, true), 0.0);
        // Viewer's own upkeep, library empty: dies in this draw step.
        assert_eq!(deck_out_adjust(0.6, 0, 10, true, false, true), 0.0);
        // Viewer's main phase, library empty: this turn left to act, if it
        // can still be won; a dead last turn is a certain loss.
        assert!((deck_out_adjust(0.6, 0, 10, true, true, true) - 0.3).abs() < 1e-6);
        assert_eq!(deck_out_adjust(0.6, 0, 10, true, true, false), 0.0);
        // Mirror: the opponent's dead last turn is a certain win.
        assert_eq!(deck_out_adjust(0.4, 10, 0, false, true, false), 1.0);
        // Mirror: the opponent decks first, so the viewer's chance rises.
        assert_eq!(deck_out_adjust(0.4, 10, 0, true, true, true), 1.0);
        // Equal libraries: whoever draws next decks first.
        assert!(deck_out_adjust(0.5, 3, 3, true, false, true) < 0.5);
        assert!(deck_out_adjust(0.5, 3, 3, false, false, true) > 0.5);
        // Full libraries move the estimate by nothing visible.
        assert!((deck_out_adjust(0.6, 25, 26, true, true, true) - 0.6).abs() < 1e-4);
    }

    /// The meter on `blunder::certain_items`' decking positions, over a
    /// coin-flip net (so the number is the meter's correction alone), in
    /// the FRA palette (an FRA game: the meter reads `SLOT_FRA`, which only
    /// lock holders install into). `KNOWN_GAPS` are the items the meter
    /// misses today, measured 2026-12-08: an empty library on the doomed
    /// player's own turn with the draw past counts that turn as one left to
    /// act and only halves the estimate (0.25 / 0.75 here), though no
    /// stalled board can be won in it. Fixing the meter empties the list.
    #[test]
    fn the_meter_on_certain_decking_positions() {
        use super::super::blunder::{Cards, certain_items};
        const KNOWN_GAPS: [&str; 0] = [];
        let _g = FRA_SLOT_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        set_slot(SLOT_FRA, Some(Arc::new(constant_net(0.0))));
        let mut missed = Vec::new();
        for it in certain_items().iter().filter(|it| it.id.contains("library_empty")) {
            let g = (it.build)(Cards::Fra);
            let p = viewer_win_prob(&g, 0).expect("a net is loaded");
            if !it.holds(p) {
                missed.push((it.id, p));
            }
        }
        // CR 104.3c's exceptions turn the race off: Laboratory Maniac on
        // the doomed seat leaves the net's own number (a coin flip here).
        let items = certain_items();
        let doomed = items.iter().find(|it| it.id == "my_library_empty_my_main").expect("item");
        let mut g = (doomed.build)(Cards::Fra);
        g.add_card_to_battlefield(0, crate::catalog::laboratory_maniac());
        assert!((viewer_win_prob(&g, 0).expect("net") - 0.5).abs() < 1e-6, "the Maniac wins instead");
        set_slot(SLOT_FRA, None);
        let ids: Vec<&str> = missed.iter().map(|m| m.0).collect();
        assert_eq!(ids, KNOWN_GAPS, "{missed:?}");
        for (_, p) in missed {
            assert!((p - 0.25).abs() < 1e-6 || (p - 0.75).abs() < 1e-6, "{p}");
        }
    }

    #[test]
    fn slots_swap_and_thread_cache_follows() {
        let g = GameState::new(vec![
            crate::player::Player::new(0, "A"),
            crate::player::Player::new(1, "B"),
        ]);
        // Empty slot: no answer, callers keep the heuristic.
        assert!(win_prob(&g, 0, SLOT_CANDIDATE).is_none());

        set_slot(SLOT_CANDIDATE, Some(Arc::new(constant_net(0.0))));
        let p = win_prob(&g, 0, SLOT_CANDIDATE).expect("net answers");
        assert!((p - 0.5).abs() < 1e-6, "zero logit is a coin flip, got {p}");

        // Swapping the slot is visible without thread churn.
        set_slot(SLOT_CANDIDATE, Some(Arc::new(constant_net(2.0))));
        let p2 = win_prob(&g, 0, SLOT_CANDIDATE).expect("swapped net answers");
        assert!(p2 > 0.85, "logit 2 ≈ 0.88, got {p2}");

        set_slot(SLOT_CANDIDATE, None);
        assert!(win_prob(&g, 0, SLOT_CANDIDATE).is_none());
    }
}
