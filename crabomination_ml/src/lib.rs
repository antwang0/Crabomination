//! Candle-based training for the SOS sealed value net.
//!
//! The inference half (forward pass, encoded-row and shard formats) lives in
//! `crabomination_nn`; this crate mirrors it architecture- and
//! tensor-name-for-name (`emb.weight`, `obj.{weight,bias}`, `trunk1.*`,
//! `trunk2.*`, `head_win.*`, plus training-only `head_life.*` /
//! `head_len.*`). `exported_weights_match_engine_inference` holds the two to
//! the same numbers.
//!
//! Targets: `win` (MSE on the sigmoid output) plus two lightly-weighted
//! auxiliary regressions, final life difference and remaining game length,
//! which exist for credit assignment (a bare win bit can't say which part of
//! a position lost), not play.

use std::collections::{HashMap, VecDeque};
use std::sync::Arc;

pub mod table;
pub mod counterfactual;
pub mod run;

use candle_core::{DType, Device, Result as CResult, Tensor};
use candle_nn::{
    AdamW, Embedding, LayerNorm, LayerNormConfig, Linear, Module, Optimizer, ParamsAdamW,
    VarBuilder, VarMap, embedding, layer_norm, linear,
};
use crabomination_nn::{
    ACTION_MAX_REFS, ACTION_ROLES, ACTION_WIDTH, ATTN_HEADS, AUX_FEATS, ActionRef, DeckRow, EMB_DIM, EncodedState,
    GLOBAL_FEATS, NUM_GROUPS, OBJ_FEATS, OBJ_HIDDEN, POLICY_KINDS, TRUNK_H1, TRUNK_H2, TrainRow,
};
use rand::{Rng, RngExt};

/// Net dimensions. The engine's loader reads sizes from the tensor shapes,
/// so these are free to change between runs — vocab excepted, which must
/// match the encoder's [`crabomination::server::encode::Vocab::size`].
#[derive(Debug, Clone, Copy)]
pub struct NetConfig {
    pub vocab: usize,
    pub emb_dim: usize,
    pub obj_hidden: usize,
    pub h1: usize,
    pub h2: usize,
    /// Build the pre-pool interaction layer. Off reproduces the pure
    /// deep-sets net bit-for-bit, so it stays the control.
    pub attn: bool,
    /// Build the short-horizon auxiliary head (`head_aux.*`, predicting
    /// [`crabomination_nn::AUX_FEATS`] next-snapshot targets). Training-
    /// only — the engine's loader ignores the tensors — and off by
    /// default so the no-aux run stays the control.
    pub aux: bool,
    /// Pre-pool transformer blocks (`tblocks.*`): pre-LN attention + 2×
    /// FFN, stacked this many times, group tag added once at stack entry.
    /// 0 disables. Mutually exclusive with [`Self::attn`] — the single
    /// tagged-attention layer this stack supersedes.
    pub blocks: usize,
    /// Build the separate policy head (`head_policy.*`, h2 → 1). Off by
    /// default so every historical run stays the control.
    ///
    /// Ranking with the win head cost value AUC (round 33); a separate head
    /// gives ranking its own parameters, and since search reads it only as a
    /// prior, distilling into it no longer feeds its own gate's search arm
    /// (round 36). Engine-consumed, so exports carry it.
    pub policy: bool,
    /// Build the policy head's decision-kind table (`head_policy_kind.*`,
    /// [`POLICY_KINDS`] × h2 + [`POLICY_KINDS`], zero-initialised): kind `k`
    /// scores candidates by the shared head plus row `k`, so one head serves
    /// a main-phase play and a discard. Needs [`Self::policy`]; off by default.
    pub policy_kinds: bool,
    /// Build the action head (`head_action.*`): a term on the policy logit
    /// read from the decision state's per-object embeddings at the objects
    /// each move involves — see `crabomination_nn::PlayNet::
    /// forward_action_terms`. Its output layer starts at zero, so a warm
    /// start scores exactly as before. Needs [`Self::policy`].
    pub policy_action: bool,
    /// The action head is the whole policy logit
    /// (`crabomination_nn::ACTION_ROOT_ONLY`, saved as a marker tensor):
    /// each move scored from the decision state and its references alone,
    /// no successor forward — one trunk pass a decision. Needs
    /// [`Self::policy_action`].
    pub policy_root_only: bool,
    /// Build the opponent-hand belief head (`head_opp.*`, h2 → vocab,
    /// round 39): per-name probability the opponent holds each card,
    /// multi-label BCE against `TrainRow::opp_hand`. Engine-consumed
    /// (belief-weighted determinization), so exports carry it. Off by default.
    pub opp: bool,
}

impl NetConfig {
    /// The standard configuration (`crabomination_nn` constants).
    pub fn standard(vocab: usize) -> Self {
        Self {
            vocab,
            emb_dim: EMB_DIM,
            obj_hidden: OBJ_HIDDEN,
            h1: TRUNK_H1,
            h2: TRUNK_H2,
            attn: false,
            aux: false,
            blocks: 0,
            policy: false,
            policy_kinds: false,
            policy_action: false,
            policy_root_only: false,
            opp: false,
        }
    }

    /// [`standard`](Self::standard) plus the attention layer.
    pub fn with_attention(vocab: usize) -> Self {
        Self { attn: true, ..Self::standard(vocab) }
    }

    fn trunk_in(&self) -> usize {
        NUM_GROUPS * 2 * self.obj_hidden + GLOBAL_FEATS
    }
}

/// The candle mirror of `crabomination_nn::PlayNet`, plus auxiliary heads.
pub struct PlayModel {
    emb: Embedding,
    obj: Linear,
    attn: Option<AttnLayer>,
    /// `CRAB_ATTN_LAYERS` - 1 further attention layers (screening only).
    attn_more: Vec<AttnLayer>,
    tstack: Option<TStackLayer>,
    trunk1: Linear,
    trunk2: Linear,
    head_win: Linear,
    head_life: Linear,
    head_len: Linear,
    head_aux: Option<Linear>,
    head_policy: Option<Linear>,
    /// `(weight [POLICY_KINDS, h2], bias [POLICY_KINDS])` — see
    /// [`NetConfig::policy_kinds`].
    head_policy_kind: Option<(Tensor, Tensor)>,
    head_action: Option<ActionModel>,
    /// [`NetConfig::policy_root_only`].
    root_only: bool,
    head_opp: Option<Linear>,
}

/// The candle mirror of `crabomination_nn`'s action head; tensor names
/// `head_action.{obj,role,ctx,kind,out}.*` match the engine's loader.
struct ActionModel {
    obj: Linear,
    role: Embedding,
    ctx: Linear,
    kind: Embedding,
    out_w: Tensor, // [1, A]
    out_b: Tensor, // [1]
}

/// The action head's references for a batch of decisions, flattened for
/// gathers: per reference, the row into the roots' concatenated objects
/// (`[B · N]`, the last row a zero vector for no object), its role, and the
/// candidate slot (`[B · K]`) it adds into.
pub struct ActionGather {
    obj: Tensor,
    role: Tensor,
    slot: Tensor,
    refs: usize,
}

/// Candle mirror of `crabomination_nn`'s `Attn`. Tensor names must match
/// exactly (`attn.group.weight`, `attn.{q,k,v,o}.{weight,bias}`) — the
/// parity test holds both sides to the same numbers.
struct AttnLayer {
    group: Embedding,
    q: Linear,
    k: Linear,
    v: Linear,
    o: Linear,
}

/// Candle mirror of `crabomination_nn`'s `TStack`: a stack of pre-LN
/// transformer blocks under the `tblocks.*` names, group tag added into
/// the residual stream once at stack entry.
struct TStackLayer {
    group: Embedding,
    blocks: Vec<TBlockLayer>,
}

/// One pre-LN block: `x += attn(ln1(x)); x += ffn2(relu(ffn1(ln2(x))))`.
struct TBlockLayer {
    ln1: LayerNorm,
    q: Linear,
    k: Linear,
    v: Linear,
    o: Linear,
    ln2: LayerNorm,
    ffn1: Linear,
    ffn2: Linear,
}

/// Screening-only architecture knobs (2026-12-02 x20 harness), read once
/// from the environment so no config or file format changes until one
/// wins: `CRAB_ATTN_LAYERS=N` stacks N - 1 more tagged-attention layers
/// (`attn{i}.*`) after the first, `CRAB_ATTN_HEADS=N` sets their head count
/// (default the engine's [`ATTN_HEADS`]), `CRAB_ATTN_BF16=1` runs the score
/// and context matmuls in bf16. They act only on the row-packed path, and
/// the engine cannot load a net trained with the first two.
fn screen_knob(name: &str) -> Option<usize> {
    std::env::var(name).ok().and_then(|v| v.parse().ok())
}

fn attn_heads() -> usize {
    static H: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    *H.get_or_init(|| screen_knob("CRAB_ATTN_HEADS").unwrap_or(ATTN_HEADS))
}

fn attn_bf16() -> bool {
    static B: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *B.get_or_init(|| std::env::var_os("CRAB_ATTN_BF16").is_some())
}

pub fn build_model(cfg: &NetConfig, vb: VarBuilder) -> CResult<PlayModel> {
    assert!(
        !(cfg.attn && cfg.blocks > 0),
        "attn and blocks are mutually exclusive architectures"
    );
    Ok(PlayModel {
        emb: embedding(cfg.vocab, cfg.emb_dim, vb.pp("emb"))?,
        obj: linear(cfg.emb_dim + OBJ_FEATS, cfg.obj_hidden, vb.pp("obj"))?,
        attn: if cfg.attn {
            let d = cfg.obj_hidden;
            Some(AttnLayer {
                group: embedding(NUM_GROUPS, d, vb.pp("attn.group"))?,
                q: linear(d, d, vb.pp("attn.q"))?,
                k: linear(d, d, vb.pp("attn.k"))?,
                v: linear(d, d, vb.pp("attn.v"))?,
                o: linear(d, d, vb.pp("attn.o"))?,
            })
        } else {
            None
        },
        attn_more: if cfg.attn {
            let d = cfg.obj_hidden;
            (1..screen_knob("CRAB_ATTN_LAYERS").unwrap_or(1).max(1))
                .map(|i| {
                    let v = vb.pp(format!("attn{i}"));
                    Ok(AttnLayer {
                        group: embedding(NUM_GROUPS, d, v.pp("group"))?,
                        q: linear(d, d, v.pp("q"))?,
                        k: linear(d, d, v.pp("k"))?,
                        v: linear(d, d, v.pp("v"))?,
                        o: linear(d, d, v.pp("o"))?,
                    })
                })
                .collect::<CResult<Vec<_>>>()?
        } else {
            Vec::new()
        },
        tstack: if cfg.blocks > 0 {
            let d = cfg.obj_hidden;
            let vbt = vb.pp("tblocks");
            let mut blocks = Vec::with_capacity(cfg.blocks);
            for i in 0..cfg.blocks {
                blocks.push(TBlockLayer::build(d, vbt.pp(i.to_string()))?);
            }
            Some(TStackLayer { group: embedding(NUM_GROUPS, d, vbt.pp("group"))?, blocks })
        } else {
            None
        },
        trunk1: linear(cfg.trunk_in(), cfg.h1, vb.pp("trunk1"))?,
        trunk2: linear(cfg.h1, cfg.h2, vb.pp("trunk2"))?,
        head_win: linear(cfg.h2, 1, vb.pp("head_win"))?,
        head_life: linear(cfg.h2, 1, vb.pp("head_life"))?,
        head_len: linear(cfg.h2, 1, vb.pp("head_len"))?,
        head_aux: if cfg.aux {
            Some(linear(cfg.h2, crabomination_nn::AUX_FEATS, vb.pp("head_aux"))?)
        } else {
            None
        },
        head_policy: if cfg.policy {
            Some(linear(cfg.h2, 1, vb.pp("head_policy"))?)
        } else {
            None
        },
        head_policy_kind: if cfg.policy_kinds {
            assert!(cfg.policy, "the kind table adds to the policy head");
            let v = vb.pp("head_policy_kind");
            Some((
                v.get_with_hints((POLICY_KINDS, cfg.h2), "weight", candle_nn::Init::Const(0.0))?,
                v.get_with_hints(POLICY_KINDS, "bias", candle_nn::Init::Const(0.0))?,
            ))
        } else {
            None
        },
        head_action: if cfg.policy_action {
            assert!(cfg.policy, "the action head adds to the policy head");
            let v = vb.pp("head_action");
            let o = v.pp("out");
            Some(ActionModel {
                obj: linear(cfg.obj_hidden, ACTION_WIDTH, v.pp("obj"))?,
                role: embedding(ACTION_ROLES, ACTION_WIDTH, v.pp("role"))?,
                ctx: linear(cfg.h2, ACTION_WIDTH, v.pp("ctx"))?,
                kind: embedding(POLICY_KINDS, ACTION_WIDTH, v.pp("kind"))?,
                out_w: o.get_with_hints((1, ACTION_WIDTH), "weight", candle_nn::Init::Const(0.0))?,
                out_b: o.get_with_hints(1, "bias", candle_nn::Init::Const(0.0))?,
            })
        } else {
            None
        },
        head_opp: if cfg.opp {
            Some(linear(cfg.h2, cfg.vocab, vb.pp("head_opp"))?)
        } else {
            None
        },
        root_only: if cfg.policy_root_only {
            assert!(cfg.policy_action, "a root-only policy is the action head");
            // The marker the engine reads; never in a forward, so it never moves.
            vb.get_with_hints(1, crabomination_nn::ACTION_ROOT_ONLY, candle_nn::Init::Const(1.0))?;
            true
        } else {
            false
        },
    })
}

/// One training batch: per-group padded id/feature/mask tensors plus
/// globals and labels. Group tensors are padded to the longest instance in
/// the batch (minimum 1 so shapes stay rank-3) with mask 0 on padding.
pub struct Batch {
    ids: Vec<Tensor>,   // per group: [B, N] u32
    feats: Vec<Tensor>, // per group: [B, N, OBJ_FEATS]
    mask: Vec<Tensor>,  // per group: [B, N, 1]
    global: Tensor,     // [B, GLOBAL_FEATS]
    pub win: Tensor,    // [B, 1]
    pub life: Tensor,   // [B, 1]
    pub len_t: Tensor,  // [B, 1]
    pub aux: Tensor,    // [B, AUX_FEATS]
    /// The row-packed layout ([`PackedRows`]); when set, the per-group
    /// `ids` / `feats` / `mask` are empty.
    packed: Option<PackedRows>,
}

/// One sequence a row (2026-12-01): a row's objects, every group in order,
/// padded once to the batch's widest row total, instead of each group padded
/// to its own widest row. Attention is permutation-equivariant and pooling
/// stays per group through `member`, so the trunk computes the same numbers.
/// On the FRA r88 holdout at batch 256: 72.8 slots a row instead of 111.6, and
/// attention work at 3.3x the real objects' instead of 7.75x
/// (`--bench-learner`'s padding census).
struct PackedRows {
    ids: Tensor,     // [B, L] u32
    feats: Tensor,   // [B, L, OBJ_FEATS]
    mask: Tensor,    // [B, L, 1]
    member: Tensor,  // [B, NUM_GROUPS, L]: 1 where slot l holds group g's object
    tag_hot: Tensor, // [B * L, NUM_GROUPS]: the same membership, slot-major
}

fn pack_rows(states: &[&EncodedState], dev: &Device) -> CResult<(PackedRows, Tensor)> {
    let b = states.len();
    let l = states
        .iter()
        .map(|s| (0..NUM_GROUPS).map(|g| s.group_len(g)).sum::<usize>())
        .max()
        .unwrap_or(0)
        .max(1);
    let mut ids = vec![0u32; b * l];
    let mut feats = vec![0f32; b * l * OBJ_FEATS];
    let mut mask = vec![0f32; b * l];
    let mut member = vec![0f32; b * NUM_GROUPS * l];
    let mut tag_hot = vec![0f32; b * l * NUM_GROUPS];
    let mut global = vec![0f32; b * GLOBAL_FEATS];
    for (ri, s) in states.iter().enumerate() {
        let mut slot = 0;
        for g in 0..NUM_GROUPS {
            for o in s.group(g) {
                let at = ri * l + slot;
                ids[at] = o.card as u32;
                feats[at * OBJ_FEATS..][..OBJ_FEATS].copy_from_slice(&o.feats);
                mask[at] = 1.0;
                member[(ri * NUM_GROUPS + g) * l + slot] = 1.0;
                tag_hot[at * NUM_GROUPS + g] = 1.0;
                slot += 1;
            }
        }
        global[ri * GLOBAL_FEATS..][..GLOBAL_FEATS].copy_from_slice(&s.global);
    }
    Ok((
        PackedRows {
            ids: Tensor::from_vec(ids, (b, l), dev)?,
            feats: Tensor::from_vec(feats, (b, l, OBJ_FEATS), dev)?,
            mask: Tensor::from_vec(mask, (b, l, 1), dev)?,
            member: Tensor::from_vec(member, (b, NUM_GROUPS, l), dev)?,
            tag_hot: Tensor::from_vec(tag_hot, (b * l, NUM_GROUPS), dev)?,
        },
        Tensor::from_vec(global, (b, GLOBAL_FEATS), dev)?,
    ))
}

/// [`make_batch_with_targets`] in the row-packed layout ([`PackedRows`]).
/// Only for a model whose trunk takes it ([`PlayModel::packs`]).
pub fn make_packed_batch_with_targets(rows: &[(&TrainRow, f32)], dev: &Device) -> CResult<Batch> {
    let b = rows.len();
    let states: Vec<&EncodedState> = rows.iter().map(|(r, _)| &r.state).collect();
    let (packed, global) = pack_rows(&states, dev)?;
    let (mut win, mut life, mut len_t) = (vec![0f32; b], vec![0f32; b], vec![0f32; b]);
    let mut aux = vec![0f32; b * AUX_FEATS];
    for (ri, (row, target)) in rows.iter().enumerate() {
        win[ri] = *target;
        life[ri] = row.life_diff;
        len_t[ri] = row.game_len;
        aux[ri * AUX_FEATS..][..AUX_FEATS].copy_from_slice(&row.aux);
    }
    Ok(Batch {
        ids: Vec::new(),
        feats: Vec::new(),
        mask: Vec::new(),
        global,
        win: Tensor::from_vec(win, (b, 1), dev)?,
        life: Tensor::from_vec(life, (b, 1), dev)?,
        len_t: Tensor::from_vec(len_t, (b, 1), dev)?,
        aux: Tensor::from_vec(aux, (b, AUX_FEATS), dev)?,
        packed: Some(packed),
    })
}

/// [`make_batch_with_targets`] fitting each row's own game result — the
/// Monte Carlo target, and what every pre-λ gate round trained on.
pub fn make_batch(rows: &[&TrainRow], dev: &Device) -> CResult<Batch> {
    let with: Vec<(&TrainRow, f32)> = rows.iter().map(|r| (*r, r.win)).collect();
    make_batch_with_targets(&with, dev)
}

/// Pack rows into tensors, fitting the supplied win target rather than the
/// row's raw result — see [`SampleWindow::relabel_lambda`].
pub fn make_batch_with_targets(rows: &[(&TrainRow, f32)], dev: &Device) -> CResult<Batch> {
    let b = rows.len();
    let states: Vec<&EncodedState> = rows.iter().map(|(r, _)| &r.state).collect();
    let (ids, feats, mask, global) = pack_states(&states, dev)?;
    let (mut win, mut life, mut len_t) = (vec![0f32; b], vec![0f32; b], vec![0f32; b]);
    let mut aux = vec![0f32; b * AUX_FEATS];
    for (ri, (row, target)) in rows.iter().enumerate() {
        win[ri] = *target;
        life[ri] = row.life_diff;
        len_t[ri] = row.game_len;
        aux[ri * AUX_FEATS..][..AUX_FEATS].copy_from_slice(&row.aux);
    }
    Ok(Batch {
        ids,
        feats,
        mask,
        global,
        win: Tensor::from_vec(win, (b, 1), dev)?,
        life: Tensor::from_vec(life, (b, 1), dev)?,
        len_t: Tensor::from_vec(len_t, (b, 1), dev)?,
        aux: Tensor::from_vec(aux, (b, AUX_FEATS), dev)?,
        packed: None,
    })
}

/// The host-side buffers [`pack_states`] uploads: one `(n, ids, feats, mask)`
/// per group plus the globals. Built on any thread (the prefetch worker) and
/// uploaded on the learner's with one `Tensor::from_vec` per tensor, the
/// same path as inline packing. (Packing into CPU tensors and moving them
/// cost more than it hid, round 72 arm C.)
pub struct PackedHost {
    b: usize,
    groups: Vec<PackedGroup>,
    global: Vec<f32>,
}

/// One group's `(n, ids, feats, mask)` inside a [`PackedHost`].
type PackedGroup = (usize, Vec<u32>, Vec<f32>, Vec<f32>);

fn pack_states_host(states: &[&EncodedState]) -> PackedHost {
    let b = states.len();
    let mut groups = Vec::with_capacity(NUM_GROUPS);
    for g in 0..NUM_GROUPS {
        let n = states.iter().map(|s| s.group_len(g)).max().unwrap_or(0).max(1);
        let mut id_v = vec![0u32; b * n];
        let mut ft_v = vec![0f32; b * n * OBJ_FEATS];
        let mut mk_v = vec![0f32; b * n];
        for (ri, s) in states.iter().enumerate() {
            for (oi, o) in s.group(g).iter().enumerate() {
                id_v[ri * n + oi] = o.card as u32;
                ft_v[(ri * n + oi) * OBJ_FEATS..][..OBJ_FEATS].copy_from_slice(&o.feats);
                mk_v[ri * n + oi] = 1.0;
            }
        }
        groups.push((n, id_v, ft_v, mk_v));
    }
    let mut gl = vec![0f32; b * GLOBAL_FEATS];
    for (ri, s) in states.iter().enumerate() {
        gl[ri * GLOBAL_FEATS..][..GLOBAL_FEATS].copy_from_slice(&s.global);
    }
    PackedHost { b, groups, global: gl }
}

impl PackedHost {
    #[allow(clippy::type_complexity)]
    fn upload(self, dev: &Device) -> CResult<(Vec<Tensor>, Vec<Tensor>, Vec<Tensor>, Tensor)> {
        let b = self.b;
        let (mut ids, mut feats, mut mask) = (Vec::new(), Vec::new(), Vec::new());
        for (n, id_v, ft_v, mk_v) in self.groups {
            ids.push(Tensor::from_vec(id_v, (b, n), dev)?);
            feats.push(Tensor::from_vec(ft_v, (b, n, OBJ_FEATS), dev)?);
            mask.push(Tensor::from_vec(mk_v, (b, n, 1), dev)?);
        }
        Ok((ids, feats, mask, Tensor::from_vec(self.global, (b, GLOBAL_FEATS), dev)?))
    }

    /// Upload as an inference batch (zero labels) — see [`make_state_batch`].
    fn into_batch(self, dev: &Device) -> CResult<Batch> {
        let b = self.b;
        let (ids, feats, mask, global) = self.upload(dev)?;
        Ok(Batch {
            ids,
            feats,
            mask,
            global,
            win: Tensor::zeros((b, 1), DType::F32, dev)?,
            life: Tensor::zeros((b, 1), DType::F32, dev)?,
            len_t: Tensor::zeros((b, 1), DType::F32, dev)?,
            aux: Tensor::zeros((b, AUX_FEATS), DType::F32, dev)?,
            packed: None,
        })
    }
}

/// The state half of batch packing (padded per-group ids/features/masks
/// plus globals), shared by the labeled training path and the label-free
/// inference paths (`Trainer::predict_win_states`, the batch eval server).
#[allow(clippy::type_complexity)]
fn pack_states(
    states: &[&EncodedState],
    dev: &Device,
) -> CResult<(Vec<Tensor>, Vec<Tensor>, Vec<Tensor>, Tensor)> {
    pack_states_host(states).upload(dev)
}

/// Pack bare states for inference: real ids/features/masks/globals, zero
/// labels (the forward pass never reads them).
pub fn make_state_batch(states: &[&EncodedState], dev: &Device) -> CResult<Batch> {
    let b = states.len();
    let (ids, feats, mask, global) = pack_states(states, dev)?;
    Ok(Batch {
        ids,
        feats,
        mask,
        global,
        win: Tensor::zeros((b, 1), DType::F32, dev)?,
        life: Tensor::zeros((b, 1), DType::F32, dev)?,
        len_t: Tensor::zeros((b, 1), DType::F32, dev)?,
        aux: Tensor::zeros((b, AUX_FEATS), DType::F32, dev)?,
        packed: None,
    })
}

/// An embedding lookup whose backward is a matmul.
///
/// candle 0.11's `Embedding::forward` is `index_select`, whose backward is
/// `index_add`. That CUDA kernel parallelises only over the embedding width
/// and loops over every id serially, so the card table's gradient (width
/// 32) ran on 32 GPU threads, and a learner step was linear in batch size
/// (25.5 / 50.1 / 111.6 ms at batch 256 / 512 / 1024, 2026-12-01,
/// `--bench-learner`). [`LookupBwd`] keeps the lookup and takes the gradient
/// as a one-hot `[V, J] x [J, E]` matmul, which is parallel. Until 2026-12-24
/// the forward was that matmul too (the same numbers), and its autograd also
/// built a `[J, V]` gradient for the one-hot that nothing read. Only inside a
/// [`TrainScope`]: inference has no backward. `CRAB_EMB_INDEX=1` restores
/// `index_select` everywhere for an A/B, `CRAB_EMB_MATMUL=1` the matmul.
fn embed(emb: &Embedding, ids: &Tensor) -> CResult<Tensor> {
    static INDEX: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if !TRAINING.with(std::cell::Cell::get)
        || *INDEX.get_or_init(|| std::env::var_os("CRAB_EMB_INDEX").is_some())
    {
        return emb.forward(ids);
    }
    static MATMUL: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    let w = emb.embeddings(); // [V, E]
    let (v, e) = w.dims2()?;
    let mut shape = ids.dims().to_vec();
    shape.push(e);
    let idx = ids.flatten_all()?.to_dtype(DType::U32)?; // [J]
    if *MATMUL.get_or_init(|| std::env::var_os("CRAB_EMB_MATMUL").is_some()) {
        return one_hot(&idx, v, w.dtype())?.matmul(w)?.reshape(shape);
    }
    let y = w.detach().index_select(&idx, 0)?; // [J, E]
    w.apply_op2(&y, LookupBwd(idx))?.reshape(shape)
}

/// `[J, V]`, a 1 per row at `idx`. A `scatter` into zeros, whose kernel runs in
/// parallel over the ids (a `broadcast_eq` + cast over `[J, V]` cost 17 % of
/// the step).
fn one_hot(idx: &Tensor, v: usize, dtype: DType) -> CResult<Tensor> {
    let idx = idx.unsqueeze(1)?;
    let j = idx.dim(0)?;
    let ones = Tensor::ones((j, 1), dtype, idx.device())?;
    let hot = Tensor::zeros((j, v), dtype, idx.device())?;
    hot.scatter_set(&idx, &ones, 1)?;
    Ok(hot)
}

/// Returns its second argument (rows of the first, looked up by these ids)
/// unchanged, and sends each row's gradient to where it came from.
struct LookupBwd(Tensor);

impl candle_core::CustomOp2 for LookupBwd {
    fn name(&self) -> &'static str {
        "lookup-bwd"
    }

    fn cpu_fwd(
        &self,
        _w: &candle_core::CpuStorage,
        _lw: &candle_core::Layout,
        y: &candle_core::CpuStorage,
        ly: &candle_core::Layout,
    ) -> CResult<(candle_core::CpuStorage, candle_core::Shape)> {
        use candle_core::backend::BackendStorage;
        Ok((y.try_clone(ly)?, ly.shape().clone()))
    }

    #[cfg(feature = "cuda")]
    fn cuda_fwd(
        &self,
        _w: &candle_core::CudaStorage,
        _lw: &candle_core::Layout,
        y: &candle_core::CudaStorage,
        ly: &candle_core::Layout,
    ) -> CResult<(candle_core::CudaStorage, candle_core::Shape)> {
        use candle_core::backend::BackendStorage;
        Ok((y.try_clone(ly)?, ly.shape().clone()))
    }

    fn bwd(&self, w: &Tensor, _y: &Tensor, _res: &Tensor, g: &Tensor) -> CResult<(Option<Tensor>, Option<Tensor>)> {
        let hot = one_hot(&self.0, w.dim(0)?, w.dtype())?;
        Ok((Some(hot.t()?.matmul(g)?), None))
    }
}

thread_local! {
    /// Set while a gradient step runs on this thread (see [`TrainScope`]);
    /// picks the training-shaped forward of [`embed`].
    static TRAINING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Marks a gradient step for [`embed`]'s training-shaped forward. A path
/// left unmarked still trains correctly (through `index_select`), only
/// slower. Never gate a gradient on this flag: see [`softmax_attn`].
struct TrainScope(bool);

impl TrainScope {
    fn enter() -> TrainScope {
        TrainScope(TRAINING.with(|t| t.replace(true)))
    }
}

impl Drop for TrainScope {
    fn drop(&mut self) {
        let prev = self.0;
        TRAINING.with(|t| t.set(prev));
    }
}

/// Attention softmax over the last dim: candle's fused kernel forward, plus
/// the analytic backward `y * (g - sum(g * y))` attached by [`SoftmaxBwd`].
///
/// The composed `candle_nn::ops::softmax` (max, sub, exp, sum, div, each
/// with its own autograd backward) made about a dozen full passes over the
/// `[B, H, N, N]` scores, the step's largest tensor (2026-12-01 CUPTI
/// trace). The fused `softmax_last_dim` has no backward of its own, which is
/// why the composed op was used (attn q/k got no gradient, 2026-11-23).
/// `CRAB_SOFTMAX_COMPOSED=1` restores the composed op.
fn softmax_attn(scores: &Tensor) -> CResult<Tensor> {
    static COMPOSED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if *COMPOSED.get_or_init(|| std::env::var_os("CRAB_SOFTMAX_COMPOSED").is_some()) {
        return candle_nn::ops::softmax(scores, candle_core::D::Minus1);
    }
    // Always attached, inference included: a forward run outside a
    // `TrainScope` (a test, a new training path) must still get the
    // gradient. Skipping the attach there detached q/k once already.
    let scores = scores.contiguous()?;
    let y = candle_nn::ops::softmax_last_dim(&scores)?;
    scores.apply_op2(&y, SoftmaxBwd)
}

/// Returns its second argument (the fused softmax output) unchanged and
/// sends the softmax gradient to its first (the scores).
struct SoftmaxBwd;

impl candle_core::CustomOp2 for SoftmaxBwd {
    fn name(&self) -> &'static str {
        "softmax-bwd"
    }

    fn cpu_fwd(
        &self,
        _s: &candle_core::CpuStorage,
        _ls: &candle_core::Layout,
        y: &candle_core::CpuStorage,
        ly: &candle_core::Layout,
    ) -> CResult<(candle_core::CpuStorage, candle_core::Shape)> {
        use candle_core::backend::BackendStorage;
        Ok((y.try_clone(ly)?, ly.shape().clone()))
    }

    #[cfg(feature = "cuda")]
    fn cuda_fwd(
        &self,
        _s: &candle_core::CudaStorage,
        _ls: &candle_core::Layout,
        y: &candle_core::CudaStorage,
        ly: &candle_core::Layout,
    ) -> CResult<(candle_core::CudaStorage, candle_core::Shape)> {
        use candle_core::backend::BackendStorage;
        Ok((y.try_clone(ly)?, ly.shape().clone()))
    }

    fn bwd(
        &self,
        _s: &Tensor,
        _y: &Tensor,
        res: &Tensor,
        g: &Tensor,
    ) -> CResult<(Option<Tensor>, Option<Tensor>)> {
        let gy = (g * res)?;
        let dot = gy.sum_keepdim(candle_core::D::Minus1)?;
        Ok((Some((gy - res.broadcast_mul(&dot)?)?), None))
    }
}

/// One group's learned tag broadcast over its `[B, N, D]` objects: the
/// same sum as embedding a `[B, N]` tensor full of `g`, without the
/// serial `index_add` backward (see [`embed`]).
fn add_group_tag(h: &Tensor, group: &Embedding, g: usize) -> CResult<Tensor> {
    h.broadcast_add(&group.embeddings().narrow(0, g, 1)?)
}

impl AttnLayer {
    /// [`apply`](Self::apply) over the row-packed layout: one `[B, L, D]`
    /// sequence, the group tag from each slot's membership, padding keys
    /// masked. Padding slots get no tag; their outputs are never pooled.
    fn apply_packed(&self, h: &Tensor, p: &PackedRows) -> CResult<Tensor> {
        let (b, n, d) = h.dims3()?;
        let tag = p.tag_hot.matmul(self.group.embeddings())?.reshape((b, n, d))?;
        let x = (h + tag)?;
        let heads = attn_heads();
        let hd = d / heads;
        let scale = 1.0 / (hd as f64).sqrt();
        let split = |t: Tensor| -> CResult<Tensor> {
            t.reshape((b, n, heads, hd))?.transpose(1, 2)?.contiguous()
        };
        let q = split(self.q.forward(&x)?)?;
        let k = split(self.k.forward(&x)?)?;
        let v = split(self.v.forward(&x)?)?;
        let half = attn_bf16() && h.device().is_cuda();
        let (q, k, v) = if half {
            (q.to_dtype(DType::BF16)?, k.to_dtype(DType::BF16)?, v.to_dtype(DType::BF16)?)
        } else {
            (q, k, v)
        };
        let scores = q.matmul(&k.transpose(2, 3)?)?;
        let scores = if half { scores.to_dtype(DType::F32)? } else { scores };
        let scores = (scores * scale)?;
        let keybias = ((p.mask.reshape((b, 1, 1, n))? - 1.0)? * 1e9)?;
        let attn = softmax_attn(&scores.broadcast_add(&keybias)?)?;
        let ctx = if half {
            attn.to_dtype(DType::BF16)?.matmul(&v)?.to_dtype(DType::F32)?
        } else {
            attn.matmul(&v)?
        };
        let ctx = ctx.transpose(1, 2)?.contiguous()?.reshape((b, n, d))?;
        h.add(&self.o.forward(&ctx)?)?.relu()
    }

    /// Self-attention over every object in every group at once, returned
    /// split back into the same per-group shapes.
    ///
    /// Concatenating the groups is the point: it is the only place my
    /// objects and the opponent's can be compared. A learned per-group tag
    /// is added first so the zone identity the pooled trunk input carries
    /// positionally survives the concatenation.
    fn apply(&self, hs: &[Tensor], mask: &[Tensor]) -> CResult<Vec<Tensor>> {
        let (b, _, d) = hs[0].dims3()?;
        let sizes: Vec<usize> = hs.iter().map(|h| h.dim(1).unwrap()).collect();

        // Tag each group's objects with its learned group embedding, then
        // concatenate along the object axis.
        let mut tagged: Vec<Tensor> = Vec::with_capacity(hs.len());
        for (g, h) in hs.iter().enumerate() {
            tagged.push(add_group_tag(h, &self.group, g)?);
        }
        let refs: Vec<&Tensor> = tagged.iter().collect();
        let x = Tensor::cat(&refs, 1)?; // [B,N,D]
        let mrefs: Vec<&Tensor> = mask.iter().collect();
        let m = Tensor::cat(&mrefs, 1)?; // [B,N,1]
        let n: usize = sizes.iter().sum();
        let hd = d / ATTN_HEADS;
        let scale = 1.0 / (hd as f64).sqrt();

        // [B,N,D] -> [B,H,N,hd]
        let split = |t: Tensor| -> CResult<Tensor> {
            t.reshape((b, n, ATTN_HEADS, hd))?.transpose(1, 2)?.contiguous()
        };
        let q = split(self.q.forward(&x)?)?;
        let k = split(self.k.forward(&x)?)?;
        let v = split(self.v.forward(&x)?)?;

        let scores = (q.matmul(&k.transpose(2, 3)?)? * scale)?; // [B,H,N,N]
        // Padding keys get -1e9, not -inf: an all-padding row would softmax
        // to NaN under -inf. -1e9 underflows to exactly zero weight, matching
        // the engine's attend-over-real-objects-only.
        let keybias = ((m.reshape((b, 1, 1, n))? - 1.0)? * 1e9)?;
        let scores = scores.broadcast_add(&keybias)?;
        // Composed softmax, never `softmax_last_dim`: candle 0.11's fused op
        // is `apply_op1_no_bwd`, so its output is detached and q/k never saw
        // a gradient (the champion's attn.q/k were still at init, 2026-11-23).
        let attn = softmax_attn(&scores)?;
        let ctx = attn
            .matmul(&v)? // [B,H,N,hd]
            .transpose(1, 2)?
            .contiguous()?
            .reshape((b, n, d))?;

        // Residual against the untagged hidden state, then relu, as the
        // engine does: the tag informs the scores and must not leak into
        // the pooled representation.
        let residual = Tensor::cat(&hs.iter().collect::<Vec<_>>(), 1)?;
        let out = residual.add(&self.o.forward(&ctx)?)?.relu()?;

        let mut split_out = Vec::with_capacity(hs.len());
        let mut off = 0;
        for sz in sizes {
            split_out.push(out.narrow(1, off, sz)?);
            off += sz;
        }
        Ok(split_out)
    }
}

/// Layer norm that backpropagates. `LayerNorm::forward` takes candle 0.11's
/// fused `ops::layer_norm` whenever the input is contiguous and the norm has
/// a bias, and that op is `apply_op3_no_bwd`: the output is detached, so the
/// block's ln weights, everything upstream through the branch, and (with
/// the detached softmax) q/k got no gradient. That was TableNet runs 3-4's
/// "blocks collapse" (2026-11-23 audit). Same numbers, eps 1e-5 as
/// `LayerNormConfig::default()`.
fn ln_with_grad(ln: &LayerNorm, x: &Tensor) -> CResult<Tensor> {
    let bias = ln.bias().expect("TBlockLayer norms are built with a bias");
    candle_nn::ops::layer_norm_slow(x, ln.weight(), bias, 1e-5)
}

impl TBlockLayer {
    /// One block's tensors under `vb` (`tblocks.{i}`), for a residual
    /// stream of width `d`.
    fn build(d: usize, vb: VarBuilder) -> CResult<TBlockLayer> {
        Ok(TBlockLayer {
            ln1: layer_norm(d, LayerNormConfig::default(), vb.pp("ln1"))?,
            q: linear(d, d, vb.pp("attn.q"))?,
            k: linear(d, d, vb.pp("attn.k"))?,
            v: linear(d, d, vb.pp("attn.v"))?,
            o: linear(d, d, vb.pp("attn.o"))?,
            ln2: layer_norm(d, LayerNormConfig::default(), vb.pp("ln2"))?,
            ffn1: linear(d, 2 * d, vb.pp("ffn1"))?,
            ffn2: linear(2 * d, d, vb.pp("ffn2"))?,
        })
    }

    /// `x += attn(ln1(x)); x += ffn2(relu(ffn1(ln2(x))))` over `[B, N, D]`,
    /// padding keys excluded by `keybias` (`[B, 1, 1, N]`, 0 real / -1e9
    /// padding — see [`AttnLayer::apply`] for why not -inf).
    fn forward(&self, x: &Tensor, keybias: &Tensor) -> CResult<Tensor> {
        let (b, n, d) = x.dims3()?;
        let hd = d / ATTN_HEADS;
        let scale = 1.0 / (hd as f64).sqrt();
        let xn = ln_with_grad(&self.ln1, x)?;
        let split = |t: Tensor| -> CResult<Tensor> {
            t.reshape((b, n, ATTN_HEADS, hd))?.transpose(1, 2)?.contiguous()
        };
        let q = split(self.q.forward(&xn)?)?;
        let k = split(self.k.forward(&xn)?)?;
        let v = split(self.v.forward(&xn)?)?;
        let scores = (q.matmul(&k.transpose(2, 3)?)? * scale)?.broadcast_add(keybias)?;
        let attn = softmax_attn(&scores)?;
        let ctx = attn.matmul(&v)?.transpose(1, 2)?.contiguous()?.reshape((b, n, d))?;
        let x = x.add(&self.o.forward(&ctx)?)?;
        let xn = ln_with_grad(&self.ln2, &x)?;
        x.add(&self.ffn2.forward(&self.ffn1.forward(&xn)?.relu()?)?)
    }
}

impl TStackLayer {
    /// The transformer stack over all groups concatenated, mirroring the
    /// engine's `PlayNet::transform`. Same masking contract as
    /// [`AttnLayer::apply`]: padding keys get a -1e9 bias so their weight
    /// underflows to exactly zero; padding *rows* accumulate garbage that
    /// pooling masks out, which the engine (no padding at all) never sees.
    fn apply(&self, hs: &[Tensor], mask: &[Tensor]) -> CResult<Vec<Tensor>> {
        let b = hs[0].dim(0)?;
        let sizes: Vec<usize> = hs.iter().map(|h| h.dim(1).unwrap()).collect();

        // Group tag into the residual stream, once, at stack entry.
        let mut tagged: Vec<Tensor> = Vec::with_capacity(hs.len());
        for (g, h) in hs.iter().enumerate() {
            tagged.push(add_group_tag(h, &self.group, g)?);
        }
        let refs: Vec<&Tensor> = tagged.iter().collect();
        let mut x = Tensor::cat(&refs, 1)?; // [B,N,D]
        let mrefs: Vec<&Tensor> = mask.iter().collect();
        let m = Tensor::cat(&mrefs, 1)?; // [B,N,1]
        let n: usize = sizes.iter().sum();
        let keybias = ((m.reshape((b, 1, 1, n))? - 1.0)? * 1e9)?;

        for blk in &self.blocks {
            x = blk.forward(&x, &keybias)?;
        }

        let mut split_out = Vec::with_capacity(hs.len());
        let mut off = 0;
        for sz in sizes {
            split_out.push(x.narrow(1, off, sz)?);
            off += sz;
        }
        Ok(split_out)
    }
}

impl PlayModel {
    /// Returns `(win probability, life-diff, game-len, aux)` predictions
    /// — the first three `[B, 1]`, aux `[B, AUX_FEATS]` and present only
    /// when the model was built with the aux head.
    pub fn forward(&self, batch: &Batch) -> CResult<(Tensor, Tensor, Tensor, Option<Tensor>)> {
        let t2 = self.trunk_out(batch)?;
        let win = candle_nn::ops::sigmoid(&self.head_win.forward(&t2)?)?;
        let life = self.head_life.forward(&t2)?;
        let len_p = self.head_len.forward(&t2)?;
        let aux = match &self.head_aux {
            Some(h) => Some(h.forward(&t2)?),
            None => None,
        };
        Ok((win, life, len_p, aux))
    }

    /// Policy-head logits `[B, 1]`, `None` when the model was built
    /// without the head — callers fall back to ranking with the win head,
    /// which is the pre-round-37 behaviour and the control arm.
    pub fn forward_policy(&self, batch: &Batch) -> CResult<Option<Tensor>> {
        let Some(h) = &self.head_policy else { return Ok(None) };
        let t2 = self.trunk_out(batch)?;
        Ok(Some(h.forward(&t2)?))
    }

    /// Win probability and policy logits from one trunk pass — the batch
    /// eval server's shape: every actor request gets both numbers for the
    /// cost of one extra `[B, h2] × [h2, 1]` matmul.
    pub fn forward_win_policy(&self, batch: &Batch) -> CResult<(Tensor, Option<Tensor>)> {
        self.forward_win_policy_opt(batch, false)
    }

    /// [`forward_win_policy`](Self::forward_win_policy), optionally with
    /// the trunk detached so a step trains the heads alone. Round 72's
    /// head-only policy gradient uses this: trunk and win head stay
    /// bit-identical to the loaded pilot, so its gate controls the same net.
    pub fn forward_win_policy_opt(
        &self,
        batch: &Batch,
        detach_trunk: bool,
    ) -> CResult<(Tensor, Option<Tensor>)> {
        self.forward_win_policy_kinds(batch, None, detach_trunk)
    }

    /// [`forward_win_policy_opt`](Self::forward_win_policy_opt) with each
    /// row's decision kind (`[B]` u32, below [`POLICY_KINDS`]): the policy
    /// logit adds the kind table's row when the model has the table.
    /// `None`, or no table, is the kind-free logit.
    pub fn forward_win_policy_kinds(
        &self,
        batch: &Batch,
        kinds: Option<&Tensor>,
        detach_trunk: bool,
    ) -> CResult<(Tensor, Option<Tensor>)> {
        let t2 = self.trunk_out(batch)?;
        let t2 = if detach_trunk { t2.detach() } else { t2 };
        let win = candle_nn::ops::sigmoid(&self.head_win.forward(&t2)?)?;
        let policy = match &self.head_policy {
            Some(h) => {
                let base = h.forward(&t2)?;
                match (&self.head_policy_kind, kinds) {
                    (Some((w, b)), Some(k)) => {
                        let rows = w.index_select(k, 0)?;
                        let dot = t2.mul(&rows)?.sum_keepdim(1)?;
                        let bias = b.index_select(k, 0)?.unsqueeze(1)?;
                        Some(base.add(&dot)?.add(&bias)?)
                    }
                    _ => Some(base),
                }
            }
            None => None,
        };
        Ok((win, policy))
    }

    pub fn has_policy_head(&self) -> bool {
        self.head_policy.is_some()
    }

    pub fn has_policy_kinds(&self) -> bool {
        self.head_policy_kind.is_some()
    }

    pub fn has_opp_head(&self) -> bool {
        self.head_opp.is_some()
    }

    /// Belief-head probabilities `[B, vocab]`, `None` without the head —
    /// the parity test's counterpart of `PlayNet::forward_opp_hand`.
    pub fn forward_opp(&self, batch: &Batch) -> CResult<Option<Tensor>> {
        let Some(h) = &self.head_opp else { return Ok(None) };
        let t2 = self.trunk_out(batch)?;
        Ok(Some(candle_nn::ops::sigmoid(&h.forward(&t2)?)?))
    }

    /// The training forward: every head in one trunk pass, the belief
    /// head's output raw (pre-sigmoid — BCE wants the clamp on the
    /// probability, which [`binary_cross_entropy`] applies itself).
    #[allow(clippy::type_complexity)]
    fn forward_train(
        &self,
        batch: &Batch,
    ) -> CResult<(Tensor, Tensor, Tensor, Option<Tensor>, Option<Tensor>)> {
        let t2 = self.trunk_out(batch)?;
        let win = candle_nn::ops::sigmoid(&self.head_win.forward(&t2)?)?;
        let life = self.head_life.forward(&t2)?;
        let len_p = self.head_len.forward(&t2)?;
        let aux = match &self.head_aux {
            Some(h) => Some(h.forward(&t2)?),
            None => None,
        };
        let opp = match &self.head_opp {
            Some(h) => Some(candle_nn::ops::sigmoid(&h.forward(&t2)?)?),
            None => None,
        };
        Ok((win, life, len_p, aux, opp))
    }

    /// The shared trunk: per-object encode, optional interaction, pool,
    /// two relu layers. Every head reads the returned `[B, h2]`.
    fn trunk_out(&self, batch: &Batch) -> CResult<Tensor> {
        if let Some(p) = &batch.packed {
            return self.trunk_packed(p, &batch.global);
        }
        Ok(self.trunk_parts(batch)?.0)
    }

    /// Whether this trunk takes the row-packed layout ([`PackedRows`]):
    /// everything but the transformer stack. `CRAB_PACKED_OFF=1` turns it
    /// off for an A/B.
    pub fn packs(&self) -> bool {
        static OFF: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        self.tstack.is_none() && !*OFF.get_or_init(|| std::env::var_os("CRAB_PACKED_OFF").is_some())
    }

    /// [`trunk_parts`](Self::trunk_parts)' value on the row-packed layout.
    /// Pooling is per group through the membership matrix: the means are
    /// one batched matmul, the maxima a masked max over the slots.
    fn trunk_packed(&self, p: &PackedRows, global: &Tensor) -> CResult<Tensor> {
        assert!(self.tstack.is_none(), "the transformer stack takes the per-group layout");
        let e = embed(&self.emb, &p.ids)?; // [B,L,E]
        let x = Tensor::cat(&[&e, &p.feats], 2)?;
        let mut h = self.obj.forward(&x)?.relu()?; // [B,L,H]
        if let Some(a) = &self.attn {
            h = a.apply_packed(&h, p)?;
            for more in &self.attn_more {
                h = more.apply_packed(&h, p)?;
            }
        }
        let hm = h.broadcast_mul(&p.mask)?;
        let count = p.member.sum_keepdim(2)?; // [B,G,1]
        let mean = p.member.matmul(&hm)?.broadcast_div(&count.maximum(1f64)?)?; // [B,G,H]
        let sink = p.member.affine(1e9, -1e9)?.unsqueeze(3)?; // [B,G,L,1]
        let mx = hm.unsqueeze(1)?.broadcast_add(&sink)?.max(2)?; // [B,G,H]
        let mx = mx.broadcast_mul(&count.minimum(1f64)?)?;
        let mut pooled: Vec<Tensor> = Vec::with_capacity(2 * NUM_GROUPS + 1);
        for g in 0..NUM_GROUPS {
            pooled.push(mean.narrow(1, g, 1)?.squeeze(1)?);
            pooled.push(mx.narrow(1, g, 1)?.squeeze(1)?);
        }
        pooled.push(global.clone());
        let refs: Vec<&Tensor> = pooled.iter().collect();
        let t = Tensor::cat(&refs, 1)?;
        let t1 = self.trunk1.forward(&t)?.relu()?;
        self.trunk2.forward(&t1)?.relu()
    }

    /// The trunk's output and the per-group object embeddings it pooled
    /// (`[B, N_g, H]` each, padding rows included) — the action head's
    /// input.
    fn trunk_parts(&self, batch: &Batch) -> CResult<(Tensor, Vec<Tensor>)> {
        assert!(batch.packed.is_none(), "a row-packed batch has no per-group layout");
        // Per-object hidden states, one tensor per group.
        let mut hs: Vec<Tensor> = Vec::with_capacity(NUM_GROUPS);
        for g in 0..NUM_GROUPS {
            let e = embed(&self.emb, &batch.ids[g])?; // [B,N,E]
            let x = Tensor::cat(&[&e, &batch.feats[g]], 2)?;
            hs.push(self.obj.forward(&x)?.relu()?); // [B,N,H]
        }
        if let Some(a) = &self.attn {
            hs = a.apply(&hs, &batch.mask)?;
        }
        if let Some(ts) = &self.tstack {
            hs = ts.apply(&hs, &batch.mask)?;
        }

        let mut pooled: Vec<Tensor> = Vec::with_capacity(2 * NUM_GROUPS + 1);
        for (h, m) in hs.iter().zip(&batch.mask) {
            let hm = h.broadcast_mul(m)?;
            let count = m.sum(1)?; // [B,1]
            // Mean over the real (unmasked) objects; zero for empty groups,
            // matching the engine forward's "empty slot stays zero".
            let mean = hm.sum(1)?.broadcast_div(&count.maximum(1f64)?)?;
            // Max over real objects: padding is pushed to -1e9 before the
            // reduction, then empty groups are zeroed via the 0/1 presence.
            let sink = m.affine(1e9, -1e9)?;
            let mx = hm.broadcast_add(&sink)?.max(1)?;
            let mx = mx.broadcast_mul(&count.minimum(1f64)?)?;
            pooled.push(mean);
            pooled.push(mx);
        }
        pooled.push(batch.global.clone());
        let refs: Vec<&Tensor> = pooled.iter().collect();
        let t = Tensor::cat(&refs, 1)?;
        let t1 = self.trunk1.forward(&t)?.relu()?;
        Ok((self.trunk2.forward(&t1)?.relu()?, hs))
    }

    pub fn has_action_head(&self) -> bool {
        self.head_action.is_some()
    }

    /// [`NetConfig::policy_root_only`].
    pub fn root_only(&self) -> bool {
        self.root_only
    }

    /// The action head's term for every candidate slot of a decision batch,
    /// `[B, K]`: `roots` the decision states (one per row), `kinds` `[B]`,
    /// `g` the references (see [`ActionGather`]). `None` without the head.
    pub fn forward_action_terms(&self, roots: &Batch, kinds: &Tensor, g: &ActionGather, k: usize) -> CResult<Option<Tensor>> {
        let Some(a) = &self.head_action else { return Ok(None) };
        let (t2, hs) = self.trunk_parts(roots)?;
        let b = t2.dim(0)?;
        let base = self.ctx_base(a, &t2, kinds)?; // [B, A]
        let base = base.unsqueeze(1)?.broadcast_as((b, k, ACTION_WIDTH))?.reshape((b * k, ACTION_WIDTH))?;
        let z = if g.refs > 0 {
            let refs: Vec<&Tensor> = hs.iter().collect();
            let cat = Tensor::cat(&refs, 1)?; // [B, N, H]
            let (_, n, h) = cat.dims3()?;
            let flat = cat.reshape((b * n, h))?;
            let flat = Tensor::cat(&[&flat, &Tensor::zeros((1, h), flat.dtype(), flat.device())?], 0)?;
            let x = flat.index_select(&g.obj, 0)?; // [M, H]
            let p = a.obj.forward(&x)?.add(&embed(&a.role, &g.role)?)?.relu()?; // [M, A]
            let acc = Tensor::zeros((b * k, ACTION_WIDTH), p.dtype(), p.device())?.index_add(&g.slot, &p, 0)?;
            base.add(&acc)?.relu()?
        } else {
            base.relu()?
        };
        let term = z.matmul(&a.out_w.t()?)?.broadcast_add(&a.out_b)?; // [B·K, 1]
        Ok(Some(term.reshape((b, k))?))
    }

    fn ctx_base(&self, a: &ActionModel, t2: &Tensor, kinds: &Tensor) -> CResult<Tensor> {
        a.ctx.forward(t2)?.add(&embed(&a.kind, kinds)?)
    }
}

/// [`ActionGather`] for `rows` laid out as the padded batch `pad` (each
/// row's refs sliced by its window, like every per-candidate slice), over
/// the roots' batch whose per-group padded widths are `widths`. A row
/// without refs contributes none.
fn action_gather(rows: &[&DecisionRow], pad: &PaddedDecisions, roots: &[&EncodedState], widths: &[usize], dev: &Device) -> CResult<ActionGather> {
    let n_tot: usize = widths.iter().sum();
    let zero_row = (rows.len() * n_tot) as u32;
    let (mut obj, mut role, mut slot) = (Vec::new(), Vec::new(), Vec::new());
    for (i, r) in rows.iter().enumerate() {
        let Some(refs) = r.refs.as_ref() else { continue };
        let root = roots[i];
        // Engine flat index -> (group, within) -> padded concat offset.
        let mut starts = [0usize; NUM_GROUPS];
        let mut lens = [0usize; NUM_GROUPS];
        let mut acc = 0;
        for gi in 0..NUM_GROUPS {
            starts[gi] = acc;
            lens[gi] = root.group(gi).len();
            acc += lens[gi];
        }
        let mut pstart = [0usize; NUM_GROUPS];
        let mut pacc = 0;
        for gi in 0..NUM_GROUPS {
            pstart[gi] = pacc;
            pacc += widths[gi];
        }
        let (off, n) = (pad.offset[i], pad.n[i]);
        for j in 0..n {
            let Some(cand) = refs.get(off + j) else { continue };
            for &(rl, o) in cand.iter().take(ACTION_MAX_REFS) {
                let row = (0..NUM_GROUPS)
                    .find(|&gi| (o as usize) >= starts[gi] && (o as usize) < starts[gi] + lens[gi])
                    .map(|gi| (i * n_tot + pstart[gi] + (o as usize - starts[gi])) as u32)
                    .unwrap_or(zero_row);
                obj.push(row);
                role.push((rl as u32).min(ACTION_ROLES as u32 - 1));
                slot.push((i * pad.k + j) as u32);
            }
        }
    }
    let m = obj.len();
    Ok(ActionGather {
        obj: Tensor::from_vec(obj, m, dev)?,
        role: Tensor::from_vec(role, m, dev)?,
        slot: Tensor::from_vec(slot, m, dev)?,
        refs: m,
    })
}


/// One recorded decision: the states each candidate led to, and which one
/// the pilot played. See `crabomination::server::decision_capture`.
#[derive(Debug, Clone, PartialEq)]
pub struct DecisionRow {
    pub successors: Vec<EncodedState>,
    pub chosen: usize,
    /// Per-candidate search value, when the decision came from a search.
    /// Present for MCTS roots, absent for heuristic picks — the raw
    /// material for distillation as opposed to imitation.
    pub values: Option<Vec<f32>>,
    /// How to read `values`. False (UCB1 roots): mean rewards in
    /// win-probability units, softmaxed at `--policy-temp`. True (Gumbel
    /// roots): improved-policy logits (`logit + σ(q̂)`, Danihelka et al.)
    /// already in log space, softmaxed at temperature 1 — the σ transform
    /// bakes in the scale, so a second temperature would fight it.
    pub values_are_logits: bool,
    /// Rollouts behind each value, aligned with `successors` — the
    /// evidence weight for the search-value regression.
    pub visits: Option<Vec<u32>>,
    /// The behaviour policy's record (round 72): the picker's i32 scores,
    /// aligned with `successors`, and the sampling temperature (0 = argmax),
    /// so `softmax(scores / temp)[chosen]` recovers the importance ratio's
    /// denominator exactly. `None` for search roots.
    pub scores: Option<Vec<i32>>,
    pub temp: i32,
    /// Whether `scores` are net units (win probability × 10 000) rather
    /// than material units. Analysis tag only.
    pub net_scored: bool,
    /// The deciding seat and the turn it decided on.
    pub seat: u8,
    pub turn: u32,
    /// `TrainRow::ply` of the seat's latest snapshot at the decision.
    pub ply: u16,
    /// Whether `successors` are settled states (round 73) or one-action
    /// successors. Analysis tag only.
    pub settled: bool,
    /// The game result for `seat` (1.0 won, 0.0 lost), stamped when the
    /// game decides; NaN until then, and a NaN row takes no part in a
    /// policy-gradient step.
    pub ret: f32,
    /// The decision's kind (`server::decision_menu::Kind::index`, below
    /// [`POLICY_KINDS`]) — the kind table's row its candidates are scored
    /// with. 0 (priority) for every capture site before the move list.
    pub kind: u8,
    /// The action head's input: the decision state, and each candidate's
    /// references into it, aligned with `successors` — see
    /// `crabomination::server::decision_capture::CapturedDecision::root`.
    pub root: Option<EncodedState>,
    pub refs: Option<Vec<Vec<ActionRef>>>,
}

impl Default for DecisionRow {
    fn default() -> Self {
        Self {
            successors: Vec::new(),
            chosen: 0,
            values: None,
            values_are_logits: false,
            visits: None,
            scores: None,
            temp: 0,
            net_scored: false,
            seat: 0,
            turn: 0,
            ply: 0,
            settled: false,
            ret: f32::NAN,
            kind: 0,
            root: None,
            refs: None,
        }
    }
}

/// Widest candidate set a policy batch will consider. The recorder hooks
/// the bot's finalist shortlist (`EVAL_TOP` = 3 today), so this is
/// headroom rather than a binding cap; a wider set is truncated, keeping
/// the chosen candidate.
pub const POLICY_MAX_CANDIDATES: usize = 8;

/// Model + optimizer + the varmap that owns the weights.
pub struct Trainer {
    pub varmap: VarMap,
    pub model: PlayModel,
    /// Fit the win head with cross-entropy instead of MSE. Off by
    /// default so every historical run stays bit-reachable; note that
    /// with it on, `LossParts::win` is a log-loss and is not comparable
    /// to an MSE run's number.
    bce: bool,
    opt: Opt,
    dev: Device,
    /// Card ids seen in a trained row (`track_seen_cards`); at save every
    /// other `emb.weight` row is written as a copy of row 0, the unknown
    /// slot, instead of its untouched N(0, 1) init (2026-11-23 audit: the
    /// SOS champion's 2,109 cube rows were confident random pseudo-cards).
    seen_cards: Option<Vec<bool>>,
    /// `(decay, [(param, average)])`: an exponential moving average of the
    /// weights, updated after every value step (`enable_ema`). Swapped in
    /// for evaluation and export with [`Trainer::swap_ema`].
    ema: Option<(f64, Vec<(candle_core::Var, candle_core::Var)>)>,
    /// Win-target label smoothing ε: targets become `t (1 - ε) + ε / 2`.
    label_smooth: f32,
}

/// The seed every trainer device is initialised under (`set_init_seed`);
/// `u64::MAX` = unset. candle's CUDA device otherwise starts curand at a
/// fixed default (299792458), so every same-shape CUDA run began from
/// identical weights and "training seeds" varied only the data (2026-11-23
/// audit). The CPU backend refuses `set_seed` and keeps per-process entropy.
static INIT_SEED: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(u64::MAX);

/// Seed the initialisation of every trainer built after this call.
pub fn set_init_seed(seed: u64) {
    INIT_SEED.store(seed, std::sync::atomic::Ordering::Relaxed);
}

/// The training device: CUDA when built with the feature and present,
/// seeded from [`set_init_seed`].
fn train_device() -> CResult<Device> {
    train_device_seeded(INIT_SEED.load(std::sync::atomic::Ordering::Relaxed))
}

/// [`train_device`] under `seed` (`u64::MAX` = unseeded).
fn train_device_seeded(seed: u64) -> CResult<Device> {
    let dev = Device::cuda_if_available(0)?;
    // cudarc makes two CUDA events per allocation to order streams it created
    // itself; every device here is on candle's per-thread stream, where they
    // are never recorded or waited on. Making them takes the context's lock,
    // which nets training side by side contend for: four at once 14.4 -> 13.1
    // ms a step, same losses (x58, 2026-12-22).
    // `CRAB_CUDA_EVENTS=1` keeps them (the A/B arm).
    #[cfg(feature = "cuda")]
    if let Device::Cuda(d) = &dev
        && std::env::var_os("CRAB_CUDA_EVENTS").is_none()
    {
        // SAFETY: no stream synchronisation is lost, as none was managed: that
        // needs `CudaContext::new_stream`, which nothing here calls. Tensors
        // stay on the thread that made them, bar the frozen teachers, which
        // are read back on the building thread before another thread uses them.
        unsafe { d.cuda_stream().context().disable_event_tracking() };
    }
    // `CRAB_TF32=1`: f32 matmuls on the tensor cores (TF32, 10-bit
    // mantissa). Off by default; a speed lever under measurement
    // (2026-12-01), not an adopted recipe.
    if dev.is_cuda() && std::env::var_os("CRAB_TF32").is_some() {
        candle_core::cuda::set_gemm_reduced_precision_f32(true);
    }
    if seed != u64::MAX && dev.is_cuda() {
        dev.set_seed(seed)?;
    }
    Ok(dev)
}

/// The trainer's optimizer: plain AdamW (the historical default) or the
/// Muon hybrid. Each variant remembers its construction-time base lr so
/// a schedule can scale it multiplicatively.
/// AdamW as one CUDA kernel per parameter tensor (2026-12-02, x20 item 15):
/// candle's step is ~13 tensor ops per parameter (each a launch and a
/// temporary), ~1,400 launches a learner step on the value net. Same update
/// as `candle_nn::AdamW::step`, computed in f32 per element. The moments
/// live here, so the candle optimizer it sits beside only supplies
/// hyper-parameters. CUDA only; `CRAB_FUSED_ADAMW_OFF=1` keeps candle's.
#[cfg_attr(not(feature = "cuda"), allow(dead_code))]
struct FusedAdam {
    vars: Vec<(candle_core::Var, Tensor, Tensor)>,
    t: i32,
}

#[cfg(feature = "cuda")]
const FUSED_ADAMW_SRC: &str = r#"
extern "C" __global__ void crab_adamw(float* p, float* m, float* v, const float* g,
        unsigned int n, float lr, float b1, float b2, float eps, float decay,
        float scale_m, float scale_v) {
    for (unsigned int i = blockIdx.x * blockDim.x + threadIdx.x; i < n; i += blockDim.x * gridDim.x) {
        float gi = g[i];
        float mi = m[i] * b1 + gi * (1.0f - b1);
        float vi = v[i] * b2 + (gi * gi) * (1.0f - b2);
        m[i] = mi;
        v[i] = vi;
        float adj = (mi * scale_m) / (sqrtf(vi * scale_v) + eps);
        p[i] = p[i] * decay - adj * lr;
    }
}
"#;

impl FusedAdam {
    fn new(vars: Vec<candle_core::Var>) -> Option<FusedAdam> {
        if std::env::var_os("CRAB_FUSED_ADAMW_OFF").is_some() {
            return None;
        }
        if !cfg!(feature = "cuda") || vars.first().is_none_or(|v| !v.device().is_cuda()) {
            return None;
        }
        if vars.iter().any(|v| v.dtype() != DType::F32 || !v.is_contiguous()) {
            return None;
        }
        let vars = vars
            .into_iter()
            .map(|v| {
                let m = v.zeros_like().ok()?;
                let z = v.zeros_like().ok()?;
                Some((v, m, z))
            })
            .collect::<Option<Vec<_>>>()?;
        Some(FusedAdam { vars, t: 0 })
    }

    #[cfg(feature = "cuda")]
    fn step(&mut self, grads: &candle_core::backprop::GradStore, p: &ParamsAdamW) -> CResult<()> {
        use candle_core::Storage;
        use candle_core::cuda_backend::cudarc::driver::{LaunchConfig, PushKernelArg};
        use candle_core::cuda_backend::cudarc::nvrtc;
        static PTX: std::sync::OnceLock<String> = std::sync::OnceLock::new();
        let ptx = PTX.get_or_init(|| nvrtc::compile_ptx(FUSED_ADAMW_SRC).expect("compile crab_adamw").to_src());
        self.t += 1;
        let scale_m = (1.0 / (1.0 - p.beta1.powi(self.t))) as f32;
        let scale_v = (1.0 / (1.0 - p.beta2.powi(self.t))) as f32;
        let decay = (1.0 - p.lr * p.weight_decay) as f32;
        for (theta, m, v) in &self.vars {
            let Some(g) = grads.get(theta) else { continue };
            let g = g.contiguous()?;
            let Device::Cuda(dev) = theta.device() else { unreachable!("FusedAdam is CUDA-only") };
            let func = dev.get_or_load_custom_func("crab_adamw", "crab_adamw", ptx)?;
            let n = theta.elem_count();
            let (ps, pl) = theta.storage_and_layout();
            let (ms, ml) = m.storage_and_layout();
            let (vs, vl) = v.storage_and_layout();
            let (gs, gl) = g.storage_and_layout();
            let (Storage::Cuda(ps), Storage::Cuda(ms), Storage::Cuda(vs), Storage::Cuda(gs)) = (&*ps, &*ms, &*vs, &*gs) else {
                unreachable!("FusedAdam holds CUDA tensors")
            };
            fn at<'a>(
                s: &'a candle_core::CudaStorage,
                l: &candle_core::Layout,
                n: usize,
            ) -> CResult<candle_core::cuda_backend::cudarc::driver::CudaView<'a, f32>> {
                let sl = s.as_cuda_slice::<f32>()?;
                Ok(sl.slice(l.start_offset()..l.start_offset() + n))
            }
            let (pv, mv, vv, gv) = (at(ps, pl, n)?, at(ms, ml, n)?, at(vs, vl, n)?, at(gs, gl, n)?);
            let n32 = n as u32;
            let (lr, b1, b2, eps) = (p.lr as f32, p.beta1 as f32, p.beta2 as f32, p.eps as f32);
            let mut b = func.builder();
            b.arg(&pv).arg(&mv).arg(&vv).arg(&gv).arg(&n32).arg(&lr).arg(&b1).arg(&b2).arg(&eps).arg(&decay).arg(&scale_m).arg(&scale_v);
            // SAFETY: the kernel's signature matches the 12 arguments above, and
            // each buffer holds at least `n` f32s from its layout's offset.
            unsafe { b.launch(LaunchConfig::for_num_elems(n32)) }.map_err(|e| candle_core::Error::Msg(format!("crab_adamw: {e}")))?;
        }
        Ok(())
    }

    #[cfg(not(feature = "cuda"))]
    fn step(&mut self, _grads: &candle_core::backprop::GradStore, _p: &ParamsAdamW) -> CResult<()> {
        unreachable!("FusedAdam is only built with the cuda feature")
    }
}

enum Opt {
    AdamW { o: AdamW, base_lr: f64, fused: Option<FusedAdam> },
    Muon(MuonOpt),
}

impl Opt {
    fn backward_step(&mut self, loss: &Tensor) -> CResult<()> {
        match self {
            Opt::AdamW { o, fused: Some(f), .. } => {
                let grads = loss.backward()?;
                f.step(&grads, o.params())
            }
            Opt::AdamW { o, .. } => o.backward_step(loss),
            Opt::Muon(o) => {
                let grads = loss.backward()?;
                o.step(&grads)
            }
        }
    }

    /// Scale every learning rate to `factor` × its construction-time
    /// base — the seam an lr schedule drives. Factor semantics (not
    /// absolute lr) so one call scales both halves of the Muon hybrid
    /// coherently.
    fn set_lr_factor(&mut self, factor: f64) {
        match self {
            Opt::AdamW { o, base_lr, .. } => o.set_learning_rate(*base_lr * factor),
            Opt::Muon(m) => {
                m.lr = m.base_lr * factor;
                m.adamw.set_learning_rate(m.base_adamw_lr * factor);
            }
        }
    }
}

/// Cosine decay factor for step `t` over horizon `h`: 1.0 at t = 0, a
/// half-cosine down to a 0.1 floor at t ≥ h. The horizon is a flag rather
/// than the step cap because early stop means the cap is never the run length.
pub fn cosine_lr_factor(t: u64, horizon: u64) -> f64 {
    const FLOOR: f64 = 0.1;
    if horizon == 0 {
        return 1.0;
    }
    let x = (t.min(horizon) as f64) / (horizon as f64);
    FLOOR + (1.0 - FLOOR) * 0.5 * (1.0 + (std::f64::consts::PI * x).cos())
}

/// Muon hyperparameters. `lr` is the orthogonalized update's step size —
/// note its scale is unrelated to AdamW's: the update has RMS ≈ 1 by
/// construction, so typical values are ~100× an AdamW lr.
#[derive(Debug, Clone, Copy)]
pub struct MuonParams {
    pub lr: f64,
    pub momentum: f64,
    /// AdamW lr for everything Muon doesn't cover (embeddings, heads,
    /// biases, layer norms, the group-tag tables).
    pub adamw_lr: f64,
}

impl Default for MuonParams {
    fn default() -> Self {
        Self { lr: 0.02, momentum: 0.95, adamw_lr: 1e-4 }
    }
}

/// Muon (momentum + Newton-Schulz orthogonalized update) over the 2-D
/// hidden weight matrices, AdamW for the rest (embeddings and 1-row heads
/// gain nothing from orthogonalization).
struct MuonOpt {
    /// (tensor name, parameter, momentum buffer). Names are kept for the
    /// routing test and debugability.
    muon: Vec<(String, candle_core::Var, Tensor)>,
    adamw: AdamW,
    lr: f64,
    momentum: f64,
    /// Construction-time lrs, the bases a schedule factor multiplies.
    base_lr: f64,
    base_adamw_lr: f64,
}

impl MuonOpt {
    /// Nesterov-momentum Muon step on the routed matrices, AdamW on the
    /// rest, from one shared backward pass.
    fn step(&mut self, grads: &candle_core::backprop::GradStore) -> CResult<()> {
        for (_, var, buf) in &mut self.muon {
            let Some(g) = grads.get(var.as_tensor()) else { continue };
            *buf = ((&*buf * self.momentum)? + g)?;
            let u = (g + (&*buf * self.momentum)?)?;
            let o = newton_schulz5(&u, 5)?;
            // Keller Jordan's aspect-ratio compensation: tall matrices
            // get sqrt(rows/cols) more step, so per-output-neuron update
            // scale is width-independent.
            let (m, n) = o.dims2()?;
            let scale = self.lr * ((m as f64 / n as f64).max(1.0)).sqrt();
            var.set(&(var.as_tensor() - (o * scale)?)?)?;
        }
        self.adamw.step(grads)
    }
}

/// Quintic Newton-Schulz iteration approximately orthogonalizing `g`
/// (singular values pushed toward 1; with these coefficients they land
/// in roughly [0.7, 1.2] after 5 steps, which is all Muon needs).
fn newton_schulz5(g: &Tensor, steps: usize) -> CResult<Tensor> {
    const A: f64 = 3.4445;
    const B: f64 = -4.7750;
    const C: f64 = 2.0315;
    let (m, n) = g.dims2()?;
    // Work on the wide orientation: the m×m gram matrix is the small one.
    let t = m > n;
    let mut x = if t { g.t()?.contiguous()? } else { g.clone() };
    let norm = x.sqr()?.sum_all()?.sqrt()?.to_scalar::<f32>()? as f64 + 1e-7;
    x = (x / norm)?;
    for _ in 0..steps {
        let a = x.matmul(&x.t()?)?;
        let b = ((&a * B)? + (a.matmul(&a)? * C)?)?;
        x = ((&x * A)? + b.matmul(&x)?)?;
    }
    if t { Ok(x.t()?.contiguous()?) } else { Ok(x) }
}

/// Loss weights: the auxiliary targets regularize, they don't compete.
const AUX_WEIGHT: f64 = 0.25;

/// One training step's loss, whole and by head. `total` is what the
/// gradient descends (`win + 0.25·(life + len)`); the parts are raw MSEs.
#[derive(Debug, Clone, Copy)]
pub struct LossParts {
    pub total: f32,
    pub win: f32,
    pub life: f32,
    pub len: f32,
    /// Raw MSE of the short-horizon aux head; 0.0 when the head is off.
    pub aux: f32,
    /// Raw multi-label BCE of the opponent-hand belief head; 0.0 when
    /// the head is off.
    pub opp: f32,
}

/// Recover the pre-sigmoid logit from the model's probability output.
///
/// The policy softmax wants logits: softmaxing probabilities compresses the
/// region where winning and losing lines differ. The clamp keeps the inverse
/// finite in saturation.
fn logit_of(p: &Tensor) -> CResult<Tensor> {
    const EPS: f64 = 1e-6;
    let p = p.clamp(EPS, 1.0 - EPS)?;
    let ones = p.ones_like()?;
    p.log()?.sub(&ones.sub(&p)?.log()?)
}

/// The soft target over one decision's `n` surviving candidates.
///
/// Distillation when the decision carries search values, imitation (one-hot
/// on `chosen`) when it does not: a one-hot target can at best copy the
/// pilot, while per-arm values say how much better each option looked
/// (round 34: the value net's ranking agrees with MCTS's pick below chance).
///
/// `values` must be aligned with the candidate window being trained (the
/// caller slices both by the same offsets). Non-finite entries (arms the
/// search parked) get no mass. `logits` = improved-policy logits, softmaxed
/// as-is; otherwise win-probability means at `temp`. One-hot fallback when
/// no value is finite.
fn distill_weights(
    values: Option<&[f32]>,
    chosen: usize,
    n: usize,
    logits: bool,
    temp: f32,
) -> Vec<f32> {
    let mut w = vec![0f32; n];
    if let Some(v) = values {
        let t = if logits { 1.0 } else { temp };
        let max = v.iter().copied().filter(|x| x.is_finite()).fold(f32::NEG_INFINITY, f32::max);
        if max.is_finite() {
            let mut acc = 0.0f32;
            for (j, x) in v.iter().enumerate() {
                if x.is_finite() {
                    w[j] = ((x - max) / t).exp();
                    acc += w[j];
                }
            }
            if acc > 0.0 {
                for wj in w.iter_mut() {
                    *wj /= acc;
                }
                return w;
            }
        }
    }
    w[chosen] = 1.0;
    w
}

/// What one policy step reports.
#[derive(Debug, Clone, Copy)]
pub struct PolicyStats {
    pub loss: f32,
    /// Fraction of decisions where the net's top-scoring candidate is the
    /// one the pilot played.
    pub top1: f32,
    pub n: usize,
    /// The search-value regression's weighted MSE — the win head against
    /// the search's per-arm mean rewards. 0.0 when the term is off or no
    /// row qualified.
    pub sv: f32,
}

/// The off-policy policy-gradient step's knobs (round 72).
#[derive(Debug, Clone, Copy)]
pub struct PgConfig {
    /// Truncated importance-sampling cap: ρ = π_θ(chosen) / π_b(chosen)
    /// is clipped to `[0, rho_max]` (V-trace's truncation, one step).
    pub rho_max: f32,
    /// Entropy bonus β: `loss −= β · H(π_θ)`, so the policy does not
    /// collapse onto one arm before the return has had its say.
    pub entropy: f32,
    /// The return blend: `G = λ · ret + (1 − λ) · V(succ_chosen)`. 1.0 is
    /// the pure game result; 0.0 distils the win head's own ranking into
    /// the policy head — the built-in sanity arm.
    pub lambda: f32,
    /// Let the gradient reach the shared trunk. Off (the default arm)
    /// trains the policy head alone over a detached trunk, so the trunk
    /// and the win head stay bit-identical to the loaded pilot's.
    pub trunk: bool,
}

impl Default for PgConfig {
    fn default() -> Self {
        Self { rho_max: 2.0, entropy: 0.01, lambda: 1.0, trunk: false }
    }
}

/// What one policy-gradient step reports. Every field is over the rows
/// that took part (`n`); `wide_skipped` counts the rows that did not.
#[derive(Debug, Clone, Copy)]
pub struct PgStats {
    /// The surrogate loss the gradient descended (advantage term plus the
    /// entropy bonus).
    pub loss: f32,
    /// Advantage `G − b` before the ratio, mean and standard deviation.
    pub adv_mean: f32,
    pub adv_std: f32,
    /// Mean policy entropy over the live candidates, in nats.
    pub entropy: f32,
    /// Mean *clipped* ratio, and the share of rows whose raw ratio
    /// exceeded `rho_max`.
    pub rho_mean: f32,
    pub clip_frac: f32,
    /// Share of rows with deterministic behaviour (`temp == 0`), which get
    /// unit weight rather than a ratio.
    pub det_frac: f32,
    /// Rows wider than [`POLICY_MAX_CANDIDATES`], skipped rather than
    /// truncated: a truncated window would put π_θ and π_b over different
    /// candidate sets and bias the ratio.
    pub wide_skipped: usize,
    pub n: usize,
}

impl PgStats {
    fn empty(wide_skipped: usize) -> Self {
        Self {
            loss: 0.0,
            adv_mean: f32::NAN,
            adv_std: f32::NAN,
            entropy: f32::NAN,
            rho_mean: f32::NAN,
            clip_frac: f32::NAN,
            det_frac: f32::NAN,
            wide_skipped,
            n: 0,
        }
    }
}

/// The behaviour policy over one decision's live candidates:
/// `softmax(scores / temp)`, or first-wins-ties argmax at `temp == 0`
/// — exactly `bot::choose_scored`'s two branches.
fn behaviour_policy(scores: &[i32], temp: i32) -> Vec<f32> {
    let n = scores.len();
    let mut out = vec![0f32; n];
    if n == 0 {
        return out;
    }
    if temp <= 0 {
        let mut best = 0usize;
        for (i, &s) in scores.iter().enumerate() {
            if s > scores[best] {
                best = i;
            }
        }
        out[best] = 1.0;
        return out;
    }
    let max = *scores.iter().max().unwrap();
    let mut acc = 0f64;
    for (i, &s) in scores.iter().enumerate() {
        let w = (((s - max) as f64) / temp as f64).exp();
        out[i] = w as f32;
        acc += w;
    }
    for w in out.iter_mut() {
        *w = (*w as f64 / acc) as f32;
    }
    out
}

/// The probability the behaviour policy assigned to `chosen`, from a
/// recorded decision's scores and temperature — the learner's startup
/// sanity on the sampling temperature reads this without a net.
pub fn behaviour_prob(scores: &[i32], temp: i32, chosen: usize) -> f32 {
    behaviour_policy(scores, temp).get(chosen).copied().unwrap_or(0.0)
}

/// A decision batch padded to one width, the shared front half of the
/// distillation and policy-gradient steps.
struct PaddedDecisions<'a> {
    b: usize,
    k: usize,
    /// `b × k` successor states, row-major; padding repeats the row's
    /// first successor (masked out below, but it has to be a valid state
    /// or the encoder packing would ragged out).
    flat: Vec<&'a EncodedState>,
    /// 1.0 on live slots, 0.0 on padding, `[b·k]`.
    mask: Vec<f32>,
    /// Per row: the window start (the truncation rule keeps the chosen
    /// candidate), the chosen index within the window, and the live count.
    offset: Vec<usize>,
    chosen: Vec<usize>,
    n: Vec<usize>,
}

/// Pad `rows` (already filtered to usable ones) to the batch's widest
/// candidate set, at most [`POLICY_MAX_CANDIDATES`]. A wider set is
/// truncated to a window that keeps the chosen candidate — the caller
/// slices every per-candidate slice by the same `offset`, or the states
/// and their values disagree (the bug round 37 found).
fn pad_decisions<'a>(rows: &[&'a DecisionRow]) -> Option<PaddedDecisions<'a>> {
    if rows.is_empty() {
        return None;
    }
    let k = rows
        .iter()
        .map(|r| r.successors.len().min(POLICY_MAX_CANDIDATES))
        .max()
        .unwrap_or(2);
    let b = rows.len();
    let mut flat: Vec<&EncodedState> = Vec::with_capacity(b * k);
    let mut mask = vec![0f32; b * k];
    let mut offset = Vec::with_capacity(b);
    let mut chosen = Vec::with_capacity(b);
    let mut n_live = Vec::with_capacity(b);
    for (i, r) in rows.iter().enumerate() {
        let n = r.successors.len().min(k);
        let off = if r.chosen < n { 0 } else { r.chosen + 1 - n };
        for (j, s) in r.successors[off..off + n].iter().enumerate() {
            flat.push(s);
            mask[i * k + j] = 1.0;
        }
        for _ in n..k {
            flat.push(&r.successors[0]);
        }
        offset.push(off);
        chosen.push(r.chosen - off);
        n_live.push(n);
    }
    Some(PaddedDecisions { b, k, flat, mask, offset, chosen, n: n_live })
}

/// A packed policy-gradient batch: padded successor tensors plus the
/// per-row step inputs. Built by [`prepare_pg_batch`] (on another thread,
/// so the next batch packs on the CPU while the GPU runs the current step)
/// and consumed by `Trainer::train_pg_step_prepared`.
pub struct PgBatch {
    host: PackedHost,
    b: usize,
    k: usize,
    mask: Vec<f32>,
    chosen: Vec<usize>,
    n: Vec<usize>,
    /// Behaviour scores over each row's live window, with the temperature.
    scores: Vec<Vec<i32>>,
    temps: Vec<i32>,
    net_scored: Vec<bool>,
    rets: Vec<f32>,
    wide_skipped: usize,
}

impl PgBatch {
    /// Rows that will take part.
    pub fn len(&self) -> usize {
        self.b
    }

    pub fn is_empty(&self) -> bool {
        self.b == 0
    }

    pub fn wide_skipped(&self) -> usize {
        self.wide_skipped
    }

    /// `(mean π_b(chosen), share of net-scored rows)` — the learner's
    /// startup sanity on the sampling temperature.
    pub fn behaviour_summary(&self) -> (f32, f32) {
        if self.b == 0 {
            return (f32::NAN, f32::NAN);
        }
        let mean = (0..self.b)
            .map(|i| behaviour_prob(&self.scores[i], self.temps[i], self.chosen[i]))
            .sum::<f32>()
            / self.b as f32;
        let net = self.net_scored.iter().filter(|x| **x).count() as f32 / self.b as f32;
        (mean, net)
    }
}

/// Filter, pad and pack `rows` for a policy-gradient step, on `dev`.
///
/// Rows without a finite `ret`, without an aligned behaviour record, or
/// wider than [`POLICY_MAX_CANDIDATES`] take no part (the last counted in
/// `wide_skipped`; a truncated window would put π_θ and π_b over
/// different candidate sets and bias the ratio).
pub fn prepare_pg_batch(rows: &[&DecisionRow]) -> PgBatch {
    let mut wide_skipped = 0usize;
    let usable: Vec<&DecisionRow> = rows
        .iter()
        .copied()
        .filter(|r| {
            if r.successors.len() > POLICY_MAX_CANDIDATES {
                wide_skipped += 1;
                return false;
            }
            r.successors.len() >= 2
                && r.chosen < r.successors.len()
                && r.ret.is_finite()
                && r.scores.as_ref().is_some_and(|s| s.len() == r.successors.len())
        })
        .collect();
    let Some(pad) = pad_decisions(&usable) else {
        return PgBatch {
            host: pack_states_host(&[]),
            b: 0,
            k: 0,
            mask: Vec::new(),
            chosen: Vec::new(),
            n: Vec::new(),
            scores: Vec::new(),
            temps: Vec::new(),
            net_scored: Vec::new(),
            rets: Vec::new(),
            wide_skipped,
        };
    };
    let host = pack_states_host(&pad.flat);
    let scores = usable
        .iter()
        .enumerate()
        .map(|(i, r)| {
            let (n, off) = (pad.n[i], pad.offset[i]);
            r.scores.as_ref().expect("filtered")[off..off + n].to_vec()
        })
        .collect();
    PgBatch {
        host,
        b: pad.b,
        k: pad.k,
        mask: pad.mask,
        chosen: pad.chosen,
        n: pad.n,
        scores,
        temps: usable.iter().map(|r| r.temp).collect(),
        net_scored: usable.iter().map(|r| r.net_scored).collect(),
        rets: usable.iter().map(|r| r.ret).collect(),
        wide_skipped,
    }
}

/// Whether every variable of `varmap` is finite throughout.
pub(crate) fn vars_finite(varmap: &VarMap) -> CResult<bool> {
    for v in varmap.all_vars() {
        if !v.as_tensor().abs()?.sum_all()?.to_dtype(DType::F32)?.to_scalar::<f32>()?.is_finite() {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Binary cross-entropy against a soft target in [0, 1].
///
/// MSE through a sigmoid has gradient `(p − y)·p·(1 − p)`, which vanishes
/// when the net is confidently wrong; BCE's logit gradient is plain `p − y`.
/// Computed from the probability (the model already applies the sigmoid;
/// the gradient is the same), with a clamp that keeps `ln 0` out in
/// saturation. Soft targets matter: at λ < 1 the target is a λ-return in
/// [0, 1], for which BCE is still a proper scoring rule.
fn binary_cross_entropy(p: &Tensor, t: &Tensor) -> CResult<Tensor> {
    const EPS: f64 = 1e-7;
    let p = p.clamp(EPS, 1.0 - EPS)?;
    let ones = p.ones_like()?;
    let pos = t.mul(&p.log()?)?;
    let neg = ones.sub(t)?.mul(&ones.sub(&p)?.log()?)?;
    pos.add(&neg)?.neg()?.mean_all()
}

impl Trainer {
    pub fn new(cfg: &NetConfig, lr: f64) -> CResult<Trainer> {
        // CPU unless the crate was built with the `cuda` feature AND a
        // device is present — then this silently returns the GPU.
        Self::new_on(cfg, lr, train_device()?)
    }

    /// A fresh training device, the one [`new`](Self::new) would make, alone: one
    /// handle several [`new_on`](Self::new_on) nets can share (the teacher
    /// ensemble, so a packed batch feeds all of them).
    pub fn new_device() -> CResult<Device> {
        train_device()
    }

    /// [`new_device`](Self::new_device) under a seed of its own, for runs
    /// that train several nets (`--member-seeds`). candle gives each OS
    /// thread its own CUDA stream and orders nothing between them, so a net
    /// must be built, trained and saved on one thread.
    pub fn new_device_seeded(seed: u64) -> CResult<Device> {
        train_device_seeded(seed)
    }

    /// [`new`](Self::new) on `dev`. Nets on one device take the same
    /// [`Batch`] ([`predict_win_shared`]).
    pub fn new_on(cfg: &NetConfig, lr: f64, dev: Device) -> CResult<Trainer> {
        let varmap = VarMap::new();
        let vb = VarBuilder::from_varmap(&varmap, DType::F32, &dev);
        let model = build_model(cfg, vb)?;
        let opt = AdamW::new(varmap.all_vars(), ParamsAdamW { lr, ..Default::default() })?;
        let fused = FusedAdam::new(varmap.all_vars());
        Ok(Trainer { varmap, model, bce: false, opt: Opt::AdamW { o: opt, base_lr: lr, fused }, dev, seen_cards: None, ema: None, label_smooth: 0.0 })
    }

    /// [`new`](Self::new) with the Muon hybrid optimizer. Routing: a 2-D
    /// `.weight` matrix goes to Muon unless it is an embedding table
    /// (`emb`, `attn.group`, `tblocks.group`), a prediction head, or a
    /// layer norm; everything else — and all 1-D tensors — goes to AdamW.
    pub fn new_muon(cfg: &NetConfig, p: MuonParams) -> CResult<Trainer> {
        let dev = train_device()?;
        let varmap = VarMap::new();
        let vb = VarBuilder::from_varmap(&varmap, DType::F32, &dev);
        let model = build_model(cfg, vb)?;
        let (mut muon, mut rest) = (Vec::new(), Vec::new());
        for (name, var) in varmap.data().lock().unwrap().iter() {
            let hidden_matrix = name.ends_with(".weight")
                && var.dims().len() == 2
                && !name.starts_with("emb")
                && !name.starts_with("head_")
                && !name.contains("group")
                && !name.contains("ln");
            if hidden_matrix {
                let buf = Tensor::zeros(var.dims(), DType::F32, &dev)?;
                muon.push((name.clone(), var.clone(), buf));
            } else {
                rest.push(var.clone());
            }
        }
        muon.sort_by(|a, b| a.0.cmp(&b.0)); // HashMap order is not a schedule
        let adamw =
            AdamW::new(rest, ParamsAdamW { lr: p.adamw_lr, ..Default::default() })?;
        let opt = MuonOpt {
            muon,
            adamw,
            lr: p.lr,
            momentum: p.momentum,
            base_lr: p.lr,
            base_adamw_lr: p.adamw_lr,
        };
        Ok(Trainer { varmap, model, bce: false, opt: Opt::Muon(opt), dev, seen_cards: None, ema: None, label_smooth: 0.0 })
    }

    /// Keep an exponential moving average of every weight (decay `d` a
    /// step) for evaluation and export (2026-12-02 x20).
    pub fn enable_ema(&mut self, d: f64) -> CResult<()> {
        let pairs = self
            .varmap
            .all_vars()
            .into_iter()
            .map(|v| {
                let avg = candle_core::Var::from_tensor(&v.as_tensor().copy()?)?;
                Ok((v, avg))
            })
            .collect::<CResult<Vec<_>>>()?;
        self.ema = Some((d, pairs));
        Ok(())
    }

    fn update_ema(&self) -> CResult<()> {
        if let Some((d, pairs)) = &self.ema {
            for (w, avg) in pairs {
                let next = (avg.as_tensor().affine(*d, 0.0)? + w.as_tensor().affine(1.0 - *d, 0.0)?)?;
                avg.set(&next)?;
            }
        }
        Ok(())
    }

    /// Exchange the live weights with their moving average (a no-op
    /// without `enable_ema`); call twice to restore.
    pub fn swap_ema(&self) -> CResult<()> {
        if let Some((_, pairs)) = &self.ema {
            for (w, avg) in pairs {
                let live = w.as_tensor().copy()?;
                w.set(avg.as_tensor())?;
                avg.set(&live)?;
            }
        }
        Ok(())
    }

    /// AdamW weight decay (candle's default 0.01); AdamW runs only.
    pub fn set_weight_decay(&mut self, wd: f64) {
        if let Opt::AdamW { o, .. } = &mut self.opt {
            let mut p = o.params().clone();
            p.weight_decay = wd;
            o.set_params(p);
        }
    }

    /// See the `label_smooth` field.
    pub fn set_label_smooth(&mut self, eps: f32) {
        self.label_smooth = eps;
    }

    /// Drive an lr schedule: scale all optimizer lrs to `factor` × base.
    pub fn set_lr_factor(&mut self, factor: f64) {
        self.opt.set_lr_factor(factor);
    }

    /// Names of the matrices routed to Muon (empty under AdamW) — the
    /// routing is part of the optimizer's contract, so it's testable.
    pub fn muon_routed(&self) -> Vec<&str> {
        match &self.opt {
            Opt::AdamW { .. } => Vec::new(),
            Opt::Muon(m) => m.muon.iter().map(|(n, _, _)| n.as_str()).collect(),
        }
    }

    /// The current AdamW-side learning rate (post-schedule), for logging
    /// and the schedule test.
    pub fn current_lr(&self) -> f64 {
        match &self.opt {
            Opt::AdamW { o, .. } => o.learning_rate(),
            Opt::Muon(m) => m.adamw.learning_rate(),
        }
    }

    /// The trainer's device, for callers that pack their own batches
    /// (tests, mostly).
    pub fn device(&self) -> &Device {
        &self.dev
    }

    /// Which device the learner actually got.
    ///
    /// `Device::cuda_if_available` falls back to CPU silently, so the
    /// device is reported at startup rather than assumed.
    pub fn device_label(&self) -> &'static str {
        if self.dev.is_cuda() { "cuda" } else { "cpu" }
    }

    /// One SGD step over `rows`; returns the (pre-step) loss, decomposed by
    /// head (a single number once hid which head moved, rounds 1-2).
    pub fn train_step(&mut self, rows: &[&TrainRow]) -> CResult<LossParts> {
        let with: Vec<(&TrainRow, f32)> = rows.iter().map(|r| (*r, r.win)).collect();
        self.train_step_with_targets(&with)
    }

    /// Fit the win head with cross-entropy rather than MSE (see
    /// [`binary_cross_entropy`]). Off by default: MSE stays the control.
    pub fn set_bce(&mut self, on: bool) {
        self.bce = on;
    }

    /// [`train_step`](Self::train_step) fitting supplied win targets — the
    /// λ-return path (see [`SampleWindow::relabel_lambda`]).
    pub fn train_step_with_targets(&mut self, rows: &[(&TrainRow, f32)]) -> CResult<LossParts> {
        let _training = TrainScope::enter();
        self.mark_seen(rows.iter().map(|(r, _)| *r));
        let smoothed: Vec<(&TrainRow, f32)>;
        let rows = if self.label_smooth > 0.0 {
            let e = self.label_smooth;
            smoothed = rows.iter().map(|(r, t)| (*r, t * (1.0 - e) + 0.5 * e)).collect();
            &smoothed[..]
        } else {
            rows
        };
        let batch = if self.model.packs() {
            make_packed_batch_with_targets(rows, &self.dev)?
        } else {
            make_batch_with_targets(rows, &self.dev)?
        };
        let (win, life, len_p, aux_p, opp_p) = self.model.forward_train(&batch)?;
        let loss_win = if self.bce {
            binary_cross_entropy(&win, &batch.win)?
        } else {
            candle_nn::loss::mse(&win, &batch.win)?
        };
        let loss_life = candle_nn::loss::mse(&life, &batch.life)?;
        let loss_len = candle_nn::loss::mse(&len_p, &batch.len_t)?;
        let mut loss = loss_win
            .add(&loss_life.affine(AUX_WEIGHT, 0.0)?)?
            .add(&loss_len.affine(AUX_WEIGHT, 0.0)?)?;
        // Every loss is read back in one transfer after the step: each
        // `to_scalar` is a device sync, and two of them sat mid-graph.
        let zero = loss_win.zeros_like()?;
        let mut aux_t = zero.clone();
        if let Some(p) = aux_p {
            let loss_aux = candle_nn::loss::mse(&p, &batch.aux)?;
            loss = loss.add(&loss_aux.affine(AUX_WEIGHT, 0.0)?)?;
            aux_t = loss_aux;
        }
        // The belief head fits presence, not count (at least one copy in
        // hand); multi-label BCE weighted like the other auxiliaries.
        let mut opp_t = zero;
        if let Some(p) = opp_p {
            let (bsz, vocab) = p.dims2()?;
            let mut hot = vec![0f32; bsz * vocab];
            for (ri, (row, _)) in rows.iter().enumerate() {
                for &c in &row.opp_hand {
                    if (c as usize) < vocab {
                        hot[ri * vocab + c as usize] = 1.0;
                    }
                }
            }
            let t = Tensor::from_vec(hot, (bsz, vocab), &self.dev)?;
            let loss_opp = binary_cross_entropy(&p, &t)?;
            loss = loss.add(&loss_opp.affine(AUX_WEIGHT, 0.0)?)?;
            opp_t = loss_opp;
        }
        self.opt.backward_step(&loss)?;
        self.update_ema()?;
        let parts = Tensor::stack(
            &[&loss, &loss_win, &loss_life, &loss_len, &aux_t, &opp_t].map(|t| t.detach()),
            0,
        )?
        .to_vec1::<f32>()?;
        Ok(LossParts {
            total: parts[0],
            win: parts[1],
            life: parts[2],
            len: parts[3],
            aux: parts[4],
            opp: parts[5],
        })
    }


    /// One policy step: teach the net to rank a decision's candidate
    /// successors the way the pilot (or its search) did — a softmax over
    /// the policy head's logits, or the win head's recovered logits when
    /// the model has no policy head (see [`logit_of`]).
    ///
    /// Ragged candidate counts are padded to the batch's widest set and
    /// masked out of the softmax.
    pub fn train_policy_step(&mut self, rows: &[&DecisionRow]) -> CResult<PolicyStats> {
        self.train_policy_step_temp(rows, 1.0)
    }

    /// [`train_policy_step`](Self::train_policy_step) with an explicit
    /// softmax temperature for the distilled target; arm values are win
    /// probabilities with a small spread, so it sets how sharp the target is.
    pub fn train_policy_step_temp(
        &mut self,
        rows: &[&DecisionRow],
        temp: f32,
    ) -> CResult<PolicyStats> {
        self.train_policy_step_full(rows, temp, 0.0)
    }

    /// The full policy step: the ranking loss, plus (at `sv_weight` > 0)
    /// the search-value regression (round 39, Reanalyze-lite): the win head
    /// pulled toward the search's per-arm mean rewards on the same
    /// successors, MSE weighted by rollout count. An arm's mean is a far
    /// lower-variance value estimate than a game outcome. UCB1 captures
    /// only: a Gumbel capture's values are logits, not win probabilities.
    pub fn train_policy_step_full(
        &mut self,
        rows: &[&DecisionRow],
        temp: f32,
        sv_weight: f32,
    ) -> CResult<PolicyStats> {
        let _training = TrainScope::enter();
        let usable: Vec<&DecisionRow> = rows
            .iter()
            .copied()
            .filter(|r| r.successors.len() >= 2 && r.chosen < r.successors.len())
            .collect();
        if usable.is_empty() {
            return Ok(PolicyStats { loss: 0.0, top1: f32::NAN, n: 0, sv: 0.0 });
        }
        let pad = pad_decisions(&usable).expect("non-empty");
        let (b, k) = (pad.b, pad.k);
        
        let mask = pad.mask.clone();
        let mut onehot = vec![0f32; b * k];
        // Search-value regression targets and evidence weights, flat
        // over the same [b, k] layout; weight 0 = slot excluded.
        let mut sv_target = vec![0f32; b * k];
        let mut sv_w = vec![0f32; b * k];
        for (i, r) in usable.iter().enumerate() {
            let (n, offset) = (pad.n[i], pad.offset[i]);
            // Values must be sliced by the SAME window as the states, or a
            // truncated menu pairs each state with another arm's value
            // (the round-37 bug).
            let vals = r
                .values
                .as_ref()
                .filter(|v| v.len() >= offset + n)
                .map(|v| &v[offset..offset + n]);
            let w = distill_weights(vals, pad.chosen[i], n, r.values_are_logits, temp);
            onehot[i * k..i * k + n].copy_from_slice(&w);
            if sv_weight > 0.0
                && !r.values_are_logits
                && let Some(v) = vals
                && let Some(nv) = r
                    .visits
                    .as_ref()
                    .filter(|x| x.len() >= offset + n)
                    .map(|x| &x[offset..offset + n])
            {
                for j in 0..n {
                    if v[j].is_finite() && nv[j] > 0 {
                        sv_target[i * k + j] = v[j].clamp(0.0, 1.0);
                        sv_w[i * k + j] = nv[j] as f32;
                    }
                }
            }
        }

        let (win, logits) = self.policy_logits(&usable, &pad)?;
        let mask_t = Tensor::from_vec(mask, (b, k), &self.dev)?;
        let onehot_t = Tensor::from_vec(onehot.clone(), (b, k), &self.dev)?;
        // Padding is pushed to -inf-ish so it takes no probability mass.
        let neg_inf = mask_t.affine(-1.0, 1.0)?.affine(-1e9, 0.0)?;
        let masked = logits.add(&neg_inf)?;
        let logp = candle_nn::ops::log_softmax(&masked, 1)?;
        let picked = logp.mul(&onehot_t)?.sum(1)?;
        let ce = picked.neg()?.mean_all()?;
        // Search-value term: weighted MSE, weights ∝ rollout counts and
        // normalized to sum 1 so `sv` stays on MSE scale.
        let mut sv_val = 0.0f32;
        let wsum: f32 = sv_w.iter().sum();
        let loss = if sv_weight > 0.0 && wsum > 0.0 {
            for w in sv_w.iter_mut() {
                *w /= wsum;
            }
            let t = Tensor::from_vec(sv_target, (b * k, 1), &self.dev)?;
            let w = Tensor::from_vec(sv_w, (b * k, 1), &self.dev)?;
            let sv = win.sub(&t)?.sqr()?.mul(&w)?.sum_all()?;
            sv_val = sv.to_scalar::<f32>()?;
            ce.add(&sv.affine(sv_weight as f64, 0.0)?)?
        } else {
            ce.clone()
        };
        self.opt.backward_step(&loss)?;

        // Top-1 agreement: how often the net's favourite is the target's.
        let scores = masked.to_vec2::<f32>()?;
        let mut hit = 0usize;
        for (i, row) in scores.iter().enumerate() {
            let best = row
                .iter()
                .enumerate()
                .max_by(|a, b| a.1.partial_cmp(b.1).unwrap_or(std::cmp::Ordering::Equal))
                .map(|(j, _)| j)
                .unwrap_or(0);
            // The target may be soft now, so "did we pick the target's
            // favourite" is an argmax comparison rather than a threshold.
            let tgt_best = (0..k)
                .max_by(|&a, &b| {
                    onehot[i * k + a]
                        .partial_cmp(&onehot[i * k + b])
                        .unwrap_or(std::cmp::Ordering::Equal)
                })
                .unwrap_or(0);
            if best == tgt_best {
                hit += 1;
            }
        }
        Ok(PolicyStats {
            loss: ce.to_scalar::<f32>()?,
            top1: hit as f32 / b as f32,
            n: b,
            sv: sv_val,
        })
    }

    /// One off-policy, advantage-weighted policy-gradient step on the
    /// decision stream (round 72).
    ///
    /// π_θ is the softmax over the candidates' policy-head logits (the
    /// model must carry the head). Per row: π_b is rebuilt from the recorded
    /// scores and temperature; ρ = π_θ(chosen) / π_b(chosen) is truncated
    /// at `rho_max` (1 when the behaviour was argmax); the baseline is the
    /// menu's counterfactual value `b = Σ_j π_θ(j) · V(succ_j)` from the
    /// detached win head (unbiased: independent of the chosen index); the
    /// return is `G = λ · ret + (1 − λ) · V(succ_chosen)`. Then
    /// `loss = −mean(ρ̄ · (G − b) · log π_θ(chosen)) − β · H(π_θ)`.
    ///
    /// Rows without a finite `ret`, without aligned scores, or wider than
    /// [`POLICY_MAX_CANDIDATES`] take no part (the last counted in
    /// `wide_skipped`). With `cfg.trunk` off only `head_policy.*` moves.
    pub fn train_pg_step(&mut self, rows: &[&DecisionRow], cfg: PgConfig) -> CResult<PgStats> {
        let (loss, stats) = self.pg_forward(rows, cfg)?;
        if let Some(loss) = loss {
            self.opt.backward_step(&loss)?;
        }
        Ok(stats)
    }

    /// [`train_pg_step`](Self::train_pg_step) without the update — the
    /// same statistics on a holdout.
    pub fn pg_eval(&self, rows: &[&DecisionRow], cfg: PgConfig) -> CResult<PgStats> {
        self.pg_forward(rows, cfg).map(|(_, st)| st)
    }

    /// [`train_pg_step`](Self::train_pg_step) on a batch packed ahead of
    /// time — the prefetch pipeline's consumer.
    pub fn train_pg_step_prepared(&mut self, pb: PgBatch, cfg: PgConfig) -> CResult<PgStats> {
        let _training = TrainScope::enter();
        let (loss, stats) = self.pg_forward_prepared(pb, cfg)?;
        if let Some(loss) = loss {
            self.opt.backward_step(&loss)?;
        }
        Ok(stats)
    }

    /// The step's forward half: the surrogate loss (None when no row
    /// qualified) and its statistics.
    fn pg_forward(&self, rows: &[&DecisionRow], cfg: PgConfig) -> CResult<(Option<Tensor>, PgStats)> {
        self.pg_forward_prepared(prepare_pg_batch(rows), cfg)
    }

    fn pg_forward_prepared(&self, pb: PgBatch, cfg: PgConfig) -> CResult<(Option<Tensor>, PgStats)> {
        if !self.model.has_policy_head() {
            return Err(candle_core::Error::Msg(
                "a policy-gradient step needs the policy head (NetConfig.policy)".into(),
            ));
        }
        if pb.b == 0 {
            return Ok((None, PgStats::empty(pb.wide_skipped)));
        }
        let (b, k) = (pb.b, pb.k);
        // One direct upload per tensor from the host buffers — the same
        // path the inline packer takes, whichever thread built them.
        let PgBatch { host, mask, chosen, n: n_live, scores, temps, rets, wide_skipped, .. } = pb;
        let batch = host.into_batch(&self.dev)?;
        let (win, pol) = self.model.forward_win_policy_opt(&batch, !cfg.trunk)?;
        let logits = pol.expect("checked above").reshape((b, k))?;
        let mask_t = Tensor::from_vec(mask, (b, k), &self.dev)?;
        let neg_inf = mask_t.affine(-1.0, 1.0)?.affine(-1e9, 0.0)?;
        let logp = candle_nn::ops::log_softmax(&logits.add(&neg_inf)?, 1)?;
        let p = logp.exp()?;
        // The per-row scalars are cheap on the CPU (b·k ≤ 8192) and the
        // win head is consumed detached — a baseline must not be trained.
        let p_cpu = p.detach().to_vec2::<f32>()?;
        let v_cpu = win.detach().reshape((b, k))?.to_vec2::<f32>()?;
        let mut coef = vec![0f32; b];
        let mut onehot = vec![0f32; b * k];
        let mut advs = Vec::with_capacity(b);
        let (mut rho_sum, mut clipped, mut det) = (0f64, 0usize, 0usize);
        for i in 0..b {
            let (n, ch) = (n_live[i], chosen[i]);
            onehot[i * k + ch] = 1.0;
            let pbh = behaviour_policy(&scores[i], temps[i]);
            let pt = &p_cpu[i][..n];
            let rho = if temps[i] <= 0 {
                det += 1;
                1.0
            } else {
                let raw = pt[ch] / pbh[ch].max(1e-6);
                if raw > cfg.rho_max {
                    clipped += 1;
                }
                raw.min(cfg.rho_max)
            };
            rho_sum += rho as f64;
            let v = &v_cpu[i][..n];
            let baseline: f32 = pt.iter().zip(v).map(|(p, v)| p * v).sum();
            let g = cfg.lambda * rets[i] + (1.0 - cfg.lambda) * v[ch];
            let adv = g - baseline;
            advs.push(adv);
            coef[i] = rho * adv;
        }
        let onehot_t = Tensor::from_vec(onehot, (b, k), &self.dev)?;
        let coef_t = Tensor::from_vec(coef, b, &self.dev)?;
        let picked = logp.mul(&onehot_t)?.sum(1)?; // log π_θ(chosen), [b]
        let pg = picked.mul(&coef_t)?.mean_all()?.neg()?;
        // Entropy over the live slots; padding is masked explicitly so a
        // `0 · (−1e9)` never enters the sum.
        let ent = p.mul(&logp)?.mul(&mask_t)?.sum(1)?.neg()?; // [b]
        let ent_mean = ent.mean_all()?;
        let loss = pg.sub(&ent_mean.affine(cfg.entropy as f64, 0.0)?)?;
        let nf = b as f32;
        let adv_mean = advs.iter().sum::<f32>() / nf;
        let adv_var = advs.iter().map(|a| (a - adv_mean).powi(2)).sum::<f32>() / nf;
        let stats = PgStats {
            loss: loss.to_scalar::<f32>()?,
            adv_mean,
            adv_std: adv_var.sqrt(),
            entropy: ent_mean.to_scalar::<f32>()?,
            rho_mean: (rho_sum / b as f64) as f32,
            clip_frac: clipped as f32 / nf,
            det_frac: det as f32 / nf,
            wide_skipped,
            n: b,
        };
        Ok((Some(loss), stats))
    }

    /// Start the policy head as a copy of the win head (round 72's warm
    /// start; same `[1, h2] + [1]` shape), so the initial ranking is the
    /// pilot's own.
    pub fn init_policy_head_from_win(&mut self) -> CResult<()> {
        let data = self.varmap.data().lock().unwrap();
        for suffix in ["weight", "bias"] {
            let src = data.get(&format!("head_win.{suffix}")).ok_or_else(|| {
                candle_core::Error::Msg(format!("no head_win.{suffix}"))
            })?;
            let dst = data.get(&format!("head_policy.{suffix}")).ok_or_else(|| {
                candle_core::Error::Msg("the model carries no policy head".into())
            })?;
            dst.set(src.as_tensor())?;
        }
        Ok(())
    }

    /// [`load`](Self::load), tolerating the absence of the named tensors
    /// — they keep their initial values. Exists so a headless pilot can be
    /// loaded into a policy-headed config (`load` refuses: "has no tensor
    /// head_policy.weight"); pair with [`init_policy_head_from_win`].
    pub fn load_missing_ok(&mut self, path: &std::path::Path, allow_missing: &[&str]) -> CResult<()> {
        let loaded = candle_core::safetensors::load(path, &self.dev)?;
        let data = self.varmap.data().lock().unwrap();
        for (name, var) in data.iter() {
            let Some(src) = loaded.get(name) else {
                if allow_missing.contains(&name.as_str()) {
                    continue;
                }
                return Err(candle_core::Error::Msg(format!(
                    "{} has no tensor {name}",
                    path.display()
                )));
            };
            Self::set_padded(name, var, src, &self.dev)?;
        }
        drop(data);
        self.mark_loaded_seen()
    }

    /// The chance rate a `policy_top1` number has to be read against:
    /// mean 1/candidates over the same decisions.
    ///
    /// Top-1 is meaningless without it (0.25 of seven-way is not 0.25 of
    /// three-way). Computed from the rows, not assumed from `EVAL_TOP` or
    /// `MAX_ARMS`, since which decisions get recorded varies.
    pub fn policy_chance(rows: &[&DecisionRow]) -> f32 {
        let mut acc = 0.0f64;
        let mut n = 0usize;
        for r in rows {
            if r.successors.len() < 2 || r.chosen >= r.successors.len() {
                continue;
            }
            acc += 1.0 / r.successors.len() as f64;
            n += 1;
        }
        if n == 0 { f32::NAN } else { (acc / n as f64) as f32 }
    }

    /// Top-1 agreement without training — the holdout counterpart.
    ///
    /// Scored exactly as the training step scores (policy head, else win
    /// head; kind table and action head; same window) and judged the same
    /// way: a hit is the net's favourite equalling the target's (the
    /// search's top value where the row has values, else the played move).
    /// Before 2026-11-02 held-out and training top-1 measured different things.
    pub fn policy_top1(&self, rows: &[&DecisionRow]) -> CResult<f32> {
        let usable: Vec<&DecisionRow> =
            rows.iter().copied().filter(|r| r.successors.len() >= 2 && r.chosen < r.successors.len()).collect();
        let (mut hit, mut n) = (0usize, 0usize);
        for part in usable.chunks(64) {
            let Some(pad) = pad_decisions(part) else { continue };
            let (_, logits) = self.policy_logits(part, &pad)?;
            let scores = logits.to_vec2::<f32>()?;
            for (i, r) in part.iter().enumerate() {
                let (off, live) = (pad.offset[i], pad.n[i]);
                let argmax = |xs: &[f32]| {
                    (0..xs.len()).max_by(|&a, &b| xs[a].partial_cmp(&xs[b]).unwrap_or(std::cmp::Ordering::Equal)).unwrap_or(0)
                };
                let best = argmax(&scores[i][..live]);
                let target = match r.values.as_ref().filter(|v| v.len() >= off + live) {
                    Some(v) => argmax(&v[off..off + live]),
                    None => pad.chosen[i],
                };
                n += 1;
                hit += usize::from(best == target);
            }
        }
        Ok(if n == 0 { f32::NAN } else { hit as f32 / n as f32 })
    }

    /// The action head's term for each of `cands` over the decision state
    /// `root` — the trainer-side twin of `PlayNet::forward_action_terms`,
    /// through the training step's own gather. `None` without the head.
    pub fn predict_action_terms(&self, root: &EncodedState, kind: u8, cands: &[Vec<ActionRef>]) -> CResult<Option<Vec<f32>>> {
        if !self.model.has_action_head() || cands.len() < 2 {
            return Ok(None);
        }
        let row = DecisionRow {
            successors: vec![root.clone(); cands.len()],
            kind,
            root: Some(root.clone()),
            refs: Some(cands.to_vec()),
            ..Default::default()
        };
        let rows = [&row];
        let pad = pad_decisions(&rows).expect("one row");
        let rb = make_state_batch(&[root], &self.dev)?;
        let widths: Vec<usize> = rb.ids.iter().map(|t| t.dim(1).unwrap_or(0)).collect();
        let g = action_gather(&rows, &pad, &[root], &widths, &self.dev)?;
        let k = if (kind as usize) < POLICY_KINDS { kind as u32 } else { 0 };
        let rk = Tensor::from_vec(vec![k], 1, &self.dev)?;
        let t = self.model.forward_action_terms(&rb, &rk, &g, pad.k)?.expect("head");
        Ok(Some(t.to_vec2::<f32>()?[0][..pad.n[0]].to_vec()))
    }

    /// Per-candidate policy logits for a padded decision batch, `[b, k]`
    /// (padding slots unmasked), beside the win head's `[b·k, 1]` — the one
    /// scoring path the training step and the holdout share: the policy
    /// head (or the win head's logit without one), the kind table, and the
    /// action head's term for rows that carry its input.
    fn policy_logits(&self, rows: &[&DecisionRow], pad: &PaddedDecisions) -> CResult<(Tensor, Tensor)> {
        let (b, k) = (pad.b, pad.k);
        if self.model.root_only() {
            return self.root_only_logits(rows, pad);
        }
        let batch = make_state_batch(&pad.flat, &self.dev)?;
        // Each candidate carries its row's decision kind; read only when the
        // model has the kind table, so every run without it is unchanged.
        let kinds = if self.model.has_policy_kinds() {
            let ks: Vec<u32> = rows.iter().flat_map(|r| std::iter::repeat_n(r.kind as u32, k)).collect();
            Some(Tensor::from_vec(ks, b * k, &self.dev)?)
        } else {
            None
        };
        // One trunk pass serves both objectives. Without a policy head the
        // win head's recovered logit ranks (the historical control path).
        let (win, pol) = self.model.forward_win_policy_kinds(&batch, kinds.as_ref(), false)?;
        let mut logits = match pol {
            Some(l) => l.reshape((b, k))?,
            None => logit_of(&win)?.reshape((b, k))?,
        };
        if self.model.has_action_head() && rows.iter().any(|r| r.root.is_some() && r.refs.is_some()) {
            let roots: Vec<&EncodedState> = rows
                .iter()
                .map(|r| r.root.as_ref().filter(|_| r.refs.is_some()).unwrap_or(&r.successors[0]))
                .collect();
            let rb = make_state_batch(&roots, &self.dev)?;
            let widths: Vec<usize> = rb.ids.iter().map(|t| t.dim(1).unwrap_or(0)).collect();
            let g = action_gather(rows, pad, &roots, &widths, &self.dev)?;
            // Out of range reads row 0, as the engine's forward does.
            let row_kinds: Vec<u32> =
                rows.iter().map(|r| if (r.kind as usize) < POLICY_KINDS { r.kind as u32 } else { 0 }).collect();
            let rk = Tensor::from_vec(row_kinds, b, &self.dev)?;
            if let Some(t) = self.model.forward_action_terms(&rb, &rk, &g, k)? {
                let has: Vec<f32> = rows.iter().map(|r| f32::from(u8::from(r.root.is_some() && r.refs.is_some()))).collect();
                let has = Tensor::from_vec(has, (b, 1), &self.dev)?;
                logits = logits.add(&t.broadcast_mul(&has)?)?;
            }
        }
        Ok((win, logits))
    }

    /// [`policy_logits`](Self::policy_logits) for a root-only policy: the
    /// action head's terms off each row's decision state, no successor
    /// pass. The win output is zeros (the search-value term needs the
    /// successors, so a root-only run refuses `--sv`). A row without a root
    /// and references scores every candidate 0.
    fn root_only_logits(&self, rows: &[&DecisionRow], pad: &PaddedDecisions) -> CResult<(Tensor, Tensor)> {
        let (b, k) = (pad.b, pad.k);
        let roots: Vec<&EncodedState> = rows
            .iter()
            .map(|r| r.root.as_ref().filter(|_| r.refs.is_some()).unwrap_or(&r.successors[0]))
            .collect();
        let rb = make_state_batch(&roots, &self.dev)?;
        let widths: Vec<usize> = rb.ids.iter().map(|t| t.dim(1).unwrap_or(0)).collect();
        let g = action_gather(rows, pad, &roots, &widths, &self.dev)?;
        let row_kinds: Vec<u32> =
            rows.iter().map(|r| if (r.kind as usize) < POLICY_KINDS { r.kind as u32 } else { 0 }).collect();
        let rk = Tensor::from_vec(row_kinds, b, &self.dev)?;
        let t = self.model.forward_action_terms(&rb, &rk, &g, k)?.expect("a root-only model has the action head");
        let has: Vec<f32> = rows.iter().map(|r| f32::from(u8::from(r.root.is_some() && r.refs.is_some()))).collect();
        let has = Tensor::from_vec(has, (b, 1), &self.dev)?;
        let win = Tensor::zeros((b * k, 1), t.dtype(), &self.dev)?;
        Ok((win, t.broadcast_mul(&has)?))
    }

    /// Win probability for a batch of rows in one forward pass — what
    /// [`SampleWindow::relabel_lambda`] bootstraps through (relabelling
    /// touches the whole window, so per-row would dominate the step).
    ///
    /// Rows are forwarded in order of size, not in the order given: a
    /// packed batch pads every row to its widest (`pack_rows`), and relabel
    /// chunks are game-contiguous, so each 512-row forward mixed every size.
    /// A prediction is per row, so the order changes no value (up to float
    /// reduction order); results come back in the caller's order.
    pub fn predict_win_batch(&self, rows: &[&TrainRow], chunk: usize) -> CResult<Vec<f32>> {
        Ok(predict_win_shared(&[self], rows, chunk)?.pop().unwrap_or_default())
    }

    /// Win probability for one encoded state — the trainer-side twin of
    /// `crabomination_nn::PlayNet::forward`, for the parity test and quick
    /// evaluation.
    pub fn predict_win(&self, s: &EncodedState) -> CResult<f32> {
        self.predict_win_states(&[s], 1).map(|v| v[0])
    }

    /// Win probabilities for bare states — the batch eval server's scoring
    /// path (no labels involved, unlike [`Self::predict_win_batch`]).
    pub fn predict_win_states(&self, states: &[&EncodedState], chunk: usize) -> CResult<Vec<f32>> {
        let mut out = Vec::with_capacity(states.len());
        for part in states.chunks(chunk.max(1)) {
            let batch = make_state_batch(part, &self.dev)?;
            let (win, _, _, _) = self.model.forward(&batch)?;
            out.extend(win.flatten_all()?.to_vec1::<f32>()?);
        }
        Ok(out)
    }

    /// The ranking scores a search would consume: policy-head logits when
    /// the model has the head, win probabilities otherwise. The two are
    /// on different scales, but every consumer only ever argmaxes within
    /// one candidate set, where scale cancels.
    pub fn predict_policy_states(
        &self,
        states: &[&EncodedState],
        chunk: usize,
    ) -> CResult<Vec<f32>> {
        let mut out = Vec::with_capacity(states.len());
        for part in states.chunks(chunk.max(1)) {
            let batch = make_state_batch(part, &self.dev)?;
            match self.model.forward_policy(&batch)? {
                Some(p) => out.extend(p.flatten_all()?.to_vec1::<f32>()?),
                None => {
                    let (win, _, _, _) = self.model.forward(&batch)?;
                    out.extend(win.flatten_all()?.to_vec1::<f32>()?);
                }
            }
        }
        Ok(out)
    }

    /// [`predict_policy_states`](Self::predict_policy_states) with each
    /// state's decision kind — the trainer-side twin of
    /// `PlayNet::forward_policy_kind`. `None` without a policy head.
    pub fn predict_policy_kinds(&self, states: &[&EncodedState], kinds: &[u8]) -> CResult<Option<Vec<f32>>> {
        let batch = make_state_batch(states, &self.dev)?;
        let k = Tensor::from_vec(kinds.iter().map(|&x| x as u32).collect::<Vec<u32>>(), kinds.len(), &self.dev)?;
        let (_, pol) = self.model.forward_win_policy_kinds(&batch, Some(&k), false)?;
        pol.map(|p| p.flatten_all()?.to_vec1::<f32>()).transpose()
    }

    /// Win probability and (when the head exists) policy logits in one
    /// pass per chunk — the batch eval server's combined path.
    pub fn predict_win_policy_states(
        &self,
        states: &[&EncodedState],
        chunk: usize,
    ) -> CResult<(Vec<f32>, Option<Vec<f32>>)> {
        let mut wins = Vec::with_capacity(states.len());
        let mut pols: Option<Vec<f32>> = self.model.has_policy_head().then(Vec::new);
        for part in states.chunks(chunk.max(1)) {
            let batch = make_state_batch(part, &self.dev)?;
            let (win, pol) = self.model.forward_win_policy(&batch)?;
            wins.extend(win.flatten_all()?.to_vec1::<f32>()?);
            if let (Some(acc), Some(p)) = (pols.as_mut(), pol) {
                acc.extend(p.flatten_all()?.to_vec1::<f32>()?);
            }
        }
        Ok((wins, pols))
    }

    /// Whether every weight is a finite number. A diverged run's aren't, and
    /// must not be saved over its last good checkpoint.
    pub fn weights_finite(&self) -> CResult<bool> {
        vars_finite(&self.varmap)
    }

    /// Export weights as safetensors — the file `PlayNet::load` reads.
    pub fn save(&self, path: &std::path::Path) -> CResult<()> {
        let Some(seen) = &self.seen_cards else { return self.varmap.save(path) };
        let data = self.varmap.data().lock().unwrap();
        let mut out: std::collections::HashMap<String, Tensor> =
            data.iter().map(|(k, v)| (k.clone(), v.as_tensor().clone())).collect();
        drop(data);
        if let Some(emb) = out.get("emb.weight") {
            let rows: Vec<Vec<f32>> = emb.to_vec2()?;
            let row0 = rows[0].clone();
            let fixed: Vec<f32> = rows
                .iter()
                .enumerate()
                .flat_map(|(i, r)| if i == 0 || seen.get(i).copied().unwrap_or(false) { r.clone() } else { row0.clone() })
                .collect();
            let t = Tensor::from_vec(fixed, emb.dims(), emb.device())?;
            out.insert("emb.weight".into(), t);
        }
        candle_core::safetensors::save(&out, path)
    }

    /// Track which card ids reach a trained row, so [`save`](Self::save)
    /// writes every unseen embedding row as the unknown row (`--reset-unseen`).
    pub fn track_seen_cards(&mut self, vocab: usize) {
        self.seen_cards = Some(vec![false; vocab]);
    }

    /// After a load: every card whose row isn't the unknown one counts as seen.
    /// A `--reset-unseen` file has its untrained rows equal to row 0, so this
    /// is what that run had seen; without it the first save after a resume or
    /// `--init-from` wrote trained rows over with the unknown row.
    fn mark_loaded_seen(&mut self) -> CResult<()> {
        let Some(seen) = &mut self.seen_cards else { return Ok(()) };
        let data = self.varmap.data().lock().unwrap();
        let Some(emb) = data.get("emb.weight") else { return Ok(()) };
        let rows: Vec<Vec<f32>> = emb.to_vec2()?;
        for (s, row) in seen.iter_mut().zip(&rows) {
            *s |= *row != rows[0];
        }
        Ok(())
    }

    fn mark_seen<'a>(&mut self, rows: impl Iterator<Item = &'a TrainRow>) {
        if let Some(seen) = &mut self.seen_cards {
            for r in rows {
                for o in r.state.objects() {
                    if let Some(s) = seen.get_mut(o.card as usize) {
                        *s = true;
                    }
                }
            }
        }
    }

    /// Re-draw the card embedding and the group tags at N(0, `std`): candle's
    /// `embedding()` starts them at N(0, 1), where AdamW's ~lr-sized steps
    /// moved the champion's trained rows to cosine 0.993-0.996 of their init
    /// (a frozen random code) and the tags outweighed object content in the
    /// attention scores (`--emb-init-std`, round 88).
    pub fn set_embedding_init_std(&mut self, std: f64) -> CResult<()> {
        let data = self.varmap.data().lock().unwrap();
        for name in ["emb.weight", "attn.group.weight", "tblocks.group.weight"] {
            if let Some(v) = data.get(name) {
                let t = Tensor::randn(0f32, std as f32, v.dims(), &self.dev)?;
                v.set(&t)?;
            }
        }
        Ok(())
    }

    /// Resume from a previous export.
    ///
    /// Shapes must match the config with the same two exceptions the
    /// engine's loader makes (the two loaders must never disagree):
    ///
    /// - **Feature axis.** An earlier encoder generation's narrower
    ///   `obj.weight` / `trunk1.weight` is widened with zero columns (see
    ///   [`crabomination_nn::LEGACY_FEATS`]), which computes exactly what
    ///   the old net did.
    /// - **Vocabulary axis.** A shorter `emb.weight` (and belief head) from
    ///   before cards were appended to the frozen vocabulary snapshot gets
    ///   copies of row 0, the unknown slot (the belief head gets zero
    ///   rows); sound only because the snapshot freezes each index.
    ///   `PlayNet::pad_vocab` is the inference-side twin.
    ///
    /// Rejecting a pre-freeze net is the caller's job
    /// (`vocab_snapshot::vocab_fit`, run by `file_net_config`); here a short
    /// table is padded on trust.
    pub fn load(&mut self, path: &std::path::Path) -> CResult<()> {
        let loaded = candle_core::safetensors::load(path, &self.dev)?;
        let data = self.varmap.data().lock().unwrap();
        for (name, var) in data.iter() {
            let src = loaded.get(name).ok_or_else(|| {
                candle_core::Error::Msg(format!("{} has no tensor {name}", path.display()))
            })?;
            Self::set_padded(name, var, src, &self.dev)?;
        }
        drop(data);
        self.mark_loaded_seen()
    }

    /// Set `var` from `src`, zero-padding the one axis a legacy tensor is
    /// allowed to be short on (the rules in [`load`](Self::load)).
    fn set_padded(name: &str, var: &candle_core::Var, src: &Tensor, dev: &Device) -> CResult<()> {
        {
            let want = var.dims();
            let have = src.dims();
            // Which axis, if any, this tensor is allowed to grow on.
            // Anything else is a mismatch `set` should report as one.
            let feature_pad = (want.len() == 2 && have.len() == 2 && want[0] == have[0])
                .then(|| want[1].checked_sub(have[1]))
                .flatten()
                .filter(|n| *n > 0 && matches!(name, "obj.weight" | "trunk1.weight"));
            let vocab_pad = matches!(name, "emb.weight" | "head_opp.weight" | "head_opp.bias")
                .then(|| want[0].checked_sub(have[0]))
                .flatten()
                .filter(|n| *n > 0 && want[1..] == have[1..]);
            match (feature_pad, vocab_pad) {
                (Some(n), _) => {
                    let zeros = Tensor::zeros((want[0], n), src.dtype(), dev)?;
                    var.set(&Tensor::cat(&[src, &zeros], 1)?)?;
                }
                // The embedding pads with copies of row 0 (the trained
                // unknown slot, as `PlayNet::pad_vocab` does); the belief
                // head with zeros (no logit for a card it never saw).
                (None, Some(n)) if name == "emb.weight" => {
                    let row0 = src.narrow(0, 0, 1)?.broadcast_as((n, want[1]))?.contiguous()?;
                    var.set(&Tensor::cat(&[src, &row0], 0)?)?;
                }
                (None, Some(n)) => {
                    let mut shape = want.to_vec();
                    shape[0] = n;
                    let zeros = Tensor::zeros(shape, src.dtype(), dev)?;
                    var.set(&Tensor::cat(&[src, &zeros], 0)?)?;
                }
                _ => var.set(src)?,
            }
        }
        Ok(())
    }

    /// Start the card-embedding table from a trained deck net's, instead
    /// of from noise.
    ///
    /// Both nets index the same vocabulary at the same width. The deck net
    /// learned card value from a signal the play net never sees (one label
    /// per decklist, no board state), and when this was written it was the
    /// only learned component to have cleared the ladder bar (61.7 %,
    /// 60.7 %). Nothing is frozen: these are initial values only, tested
    /// against the same run without the flag.
    pub fn seed_embeddings_from_deck_net(&mut self, deck_weights: &std::path::Path) -> CResult<()> {
        let loaded = candle_core::safetensors::load(deck_weights, &self.dev)?;
        let src = loaded.get("emb.weight").ok_or_else(|| {
            candle_core::Error::Msg(format!(
                "{} has no emb.weight — is that a deck-net export?",
                deck_weights.display()
            ))
        })?;
        let data = self.varmap.data().lock().unwrap();
        let dst = data.get("emb.weight").expect("play model always has emb.weight");
        let (want, have) = (dst.dims(), src.dims());
        // A short frozen-snapshot-era table seeds the rows it has and leaves
        // the rest at init. A pre-freeze table (indices name different
        // cards) or a different width is refused: seeding a misaligned
        // table would scramble card identity.
        let seedable = have[1..] == want[1..]
            && crabomination::server::vocab_snapshot::vocab_fit(have[0], want[0]).is_ok();
        if !seedable {
            return Err(candle_core::Error::Msg(format!(
                "embedding shape mismatch: deck net {have:?} vs play net {want:?} — retrain the \
                 deck net against the current vocabulary"
            )));
        }
        if have[0] == want[0] {
            return dst.set(src);
        }
        let tail = dst.as_tensor().narrow(0, have[0], want[0] - have[0])?;
        dst.set(&Tensor::cat(&[src, &tail], 0)?)
    }
}

// ─────────────────────────────── deck net ───────────────────────────────

/// Build-net dimensions. Small on purpose: the target is a 40-card
/// multiset, not a game state.
#[derive(Debug, Clone, Copy)]
pub struct DeckNetConfig {
    pub vocab: usize,
    pub emb_dim: usize,
    pub h1: usize,
    pub h2: usize,
}

impl DeckNetConfig {
    pub fn standard(vocab: usize) -> Self {
        Self { vocab, emb_dim: 32, h1: 128, h2: 64 }
    }
}

/// Candle mirror of `crabomination_nn::DeckNet` — pooled card embeddings
/// (sum ×0.1, mean, max) ⊕ deck features → two relu layers → sigmoid.
pub struct DeckModel {
    emb: Embedding,
    trunk1: Linear,
    trunk2: Linear,
    head: Linear,
}

pub fn build_deck_model(cfg: &DeckNetConfig, vb: VarBuilder) -> CResult<DeckModel> {
    Ok(DeckModel {
        emb: embedding(cfg.vocab, cfg.emb_dim, vb.pp("emb"))?,
        trunk1: linear(3 * cfg.emb_dim + crabomination_nn::DECK_FEATS, cfg.h1, vb.pp("trunk1"))?,
        trunk2: linear(cfg.h1, cfg.h2, vb.pp("trunk2"))?,
        head: linear(cfg.h2, 1, vb.pp("head_win"))?,
    })
}

impl DeckModel {
    /// `ids` [B,N] u32 (padded), `mask` [B,N,1], `feats` [B,DECK_FEATS] →
    /// win probability [B,1].
    fn forward(&self, ids: &Tensor, mask: &Tensor, feats: &Tensor) -> CResult<Tensor> {
        let e = embed(&self.emb, ids)?; // [B,N,D]
        let em = e.broadcast_mul(mask)?;
        let count = mask.sum(1)?; // [B,1]
        let raw_sum = em.sum(1)?; // [B,D]
        let sum = raw_sum.affine(0.1, 0.0)?;
        let mean = raw_sum.broadcast_div(&count.maximum(1f64)?)?;
        let sink = mask.affine(1e9, -1e9)?;
        let mx = em.broadcast_add(&sink)?.max(1)?.broadcast_mul(&count.minimum(1f64)?)?;
        let t = Tensor::cat(&[&sum, &mean, &mx, feats], 1)?;
        let t1 = self.trunk1.forward(&t)?.relu()?;
        let t2 = self.trunk2.forward(&t1)?.relu()?;
        candle_nn::ops::sigmoid(&self.head.forward(&t2)?)
    }
}

/// Model + optimizer for the build net, mirroring [`Trainer`].
pub struct DeckTrainer {
    pub varmap: VarMap,
    pub model: DeckModel,
    opt: AdamW,
    dev: Device,
}

impl DeckTrainer {
    pub fn new(cfg: &DeckNetConfig, lr: f64) -> CResult<DeckTrainer> {
        let dev = train_device()?;
        let varmap = VarMap::new();
        let vb = VarBuilder::from_varmap(&varmap, DType::F32, &dev);
        let model = build_deck_model(cfg, vb)?;
        let opt = AdamW::new(varmap.all_vars(), ParamsAdamW { lr, ..Default::default() })?;
        Ok(DeckTrainer { varmap, model, opt, dev })
    }

    fn batch(&self, rows: &[&DeckRow]) -> CResult<(Tensor, Tensor, Tensor, Tensor)> {
        let b = rows.len();
        let n = rows.iter().map(|r| r.cards.len()).max().unwrap_or(0).max(1);
        let mut ids = vec![0u32; b * n];
        let mut mask = vec![0f32; b * n];
        let mut feats = vec![0f32; b * crabomination_nn::DECK_FEATS];
        let mut win = vec![0f32; b];
        for (ri, row) in rows.iter().enumerate() {
            for (ci, &c) in row.cards.iter().enumerate() {
                ids[ri * n + ci] = c as u32;
                mask[ri * n + ci] = 1.0;
            }
            feats[ri * crabomination_nn::DECK_FEATS..][..crabomination_nn::DECK_FEATS]
                .copy_from_slice(&row.feats);
            win[ri] = row.win;
        }
        Ok((
            Tensor::from_vec(ids, (b, n), &self.dev)?,
            Tensor::from_vec(mask, (b, n, 1), &self.dev)?,
            Tensor::from_vec(feats, (b, crabomination_nn::DECK_FEATS), &self.dev)?,
            Tensor::from_vec(win, (b, 1), &self.dev)?,
        ))
    }

    /// One SGD step; returns the win MSE.
    pub fn train_step(&mut self, rows: &[&DeckRow]) -> CResult<f32> {
        let _training = TrainScope::enter();
        let (ids, mask, feats, win) = self.batch(rows)?;
        let pred = self.model.forward(&ids, &mask, &feats)?;
        let loss = candle_nn::loss::mse(&pred, &win)?;
        self.opt.backward_step(&loss)?;
        loss.to_scalar::<f32>()
    }

    pub fn predict(&self, row: &DeckRow) -> CResult<f32> {
        let (ids, mask, feats, _) = self.batch(&[row])?;
        let pred = self.model.forward(&ids, &mask, &feats)?;
        pred.flatten_all()?.to_vec1::<f32>().map(|v| v[0])
    }

    pub fn save(&self, path: &std::path::Path) -> CResult<()> {
        self.varmap.save(path)
    }

    pub fn load(&mut self, path: &std::path::Path) -> CResult<()> {
        self.varmap.load(path)
    }
}

/// Win predictions for `rows` from every net in `nets`, one `Vec` per net,
/// in the caller's row order. The nets must share a device and a layout
/// (`packs`): each sub-batch is packed and uploaded once and every net
/// forwards it, where per-net calls packed it once per net (the ENS4
/// teacher relabel packed every chunk five times, 2026-12-12 audit).
/// Rows go in order of size, as [`Trainer::predict_win_batch`] documents.
pub fn predict_win_shared(nets: &[&Trainer], rows: &[&TrainRow], chunk: usize) -> CResult<Vec<Vec<f32>>> {
    let Some(first) = nets.first() else { return Ok(Vec::new()) };
    debug_assert!(nets.iter().all(|t| t.dev.same_device(&first.dev) && t.model.packs() == first.model.packs()));
    let mut order: Vec<usize> = (0..rows.len()).collect();
    order.sort_by_key(|&i| rows[i].state.len());
    let mut out = vec![vec![0f32; rows.len()]; nets.len()];
    for idx in order.chunks(chunk.max(1)) {
        let part: Vec<&TrainRow> = idx.iter().map(|&i| rows[i]).collect();
        let batch = if first.model.packs() {
            let with: Vec<(&TrainRow, f32)> = part.iter().map(|r| (*r, r.win)).collect();
            make_packed_batch_with_targets(&with, &first.dev)?
        } else {
            make_batch(&part, &first.dev)?
        };
        for (t, o) in nets.iter().zip(out.iter_mut()) {
            let (win, _, _, _) = t.model.forward(&batch)?;
            for (&i, p) in idx.iter().zip(win.flatten_all()?.to_vec1::<f32>()?) {
                o[i] = p;
            }
        }
    }
    Ok(out)
}

/// Sliding window over recent training rows — the replay buffer. Uniform
/// sampling, FIFO eviction; the caller grows `cap` over the run (the
/// KataGo schedule) and throttles reads to cap sample reuse.
///
/// Several learners can train from one window (x58, `--member-seeds`): the
/// rows and the teachers' reads are shared, and each learner ("member") has
/// its own [`Labels`]. The methods that take a `member` act on that member's
/// labels; the single-learner relabels (`relabel_lambda`,
/// `relabel_lambda_new_rows`, `relabel_teacher_new_rows_chunked`) are member 0's.
pub struct SampleWindow {
    /// `Arc`ed so a sampled batch or a relabel chunk leaves the lock as
    /// refcount bumps, not row copies.
    rows: VecDeque<Arc<TrainRow>>,
    labels: Vec<Labels>,
    cap: usize,
    /// Rows ever pushed / ever evicted, in "all time" coordinates: the
    /// deque currently holds indices `[evicted_total, pushed_total)`.
    pushed_total: u64,
    evicted_total: u64,
    /// Per-row teacher (mean, spread), parallel to `rows`, filled ahead of
    /// the relabel by a teacher thread ([`teach_new_rows_chunked`](Self::teach_new_rows_chunked));
    /// valid for indices below `teacher_mark`.
    taught: VecDeque<(f32, f32)>,
    teacher_mark: u64,
}

/// One member's labels over a [`SampleWindow`]'s rows.
struct Labels {
    /// Fit target per row, parallel to `rows`. Starts as the game result
    /// and is replaced by a λ-return whenever a relabel pass reaches it.
    targets: VecDeque<f32>,
    /// Everything before this (all-time coordinate) has had its λ-target
    /// computed at least once — the incremental-relabel high-water mark.
    relabel_mark: u64,
    /// Per-row hardness, parallel to `rows`: the teacher ensemble's spread
    /// (std of member win probabilities), copied in by the relabel pass;
    /// 0 until one reaches the row.
    hardness: VecDeque<f32>,
    /// Running mean of `hardness` over teacher-labelled rows (EMA), the scale
    /// [`SampleWindow::sample_weighted_with_targets`] normalizes by.
    hardness_mean: f32,
}

impl Labels {
    fn new(cap: usize) -> Self {
        Self {
            targets: VecDeque::with_capacity(cap),
            relabel_mark: 0,
            hardness: VecDeque::with_capacity(cap),
            hardness_mean: 0.0,
        }
    }

    /// Write a pass's hardness reads (window indices `[a, b)`) and fold
    /// their mean into the running scale.
    fn set_hardness(&mut self, a: usize, b: usize, sd: impl ExactSizeIterator<Item = f32>) {
        let (n, mut sum) = (sd.len() as f32, 0.0f32);
        for (slot, h) in self.hardness.range_mut(a..b).zip(sd) {
            *slot = h;
            sum += h;
        }
        let m = sum / n.max(1.0);
        self.hardness_mean = if self.hardness_mean == 0.0 { m } else { 0.9 * self.hardness_mean + 0.1 * m };
    }
}

impl SampleWindow {
    pub fn new(cap: usize) -> Self {
        Self::with_members(cap, 1)
    }

    /// A window `members` learners share, each with labels of its own.
    pub fn with_members(cap: usize, members: usize) -> Self {
        Self {
            rows: VecDeque::with_capacity(cap.min(1 << 20)),
            labels: (0..members.max(1)).map(|_| Labels::new(cap.min(1 << 20))).collect(),
            cap,
            pushed_total: 0,
            evicted_total: 0,
            taught: VecDeque::with_capacity(cap.min(1 << 20)),
            teacher_mark: 0,
        }
    }

    pub fn len(&self) -> usize {
        self.rows.len()
    }

    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// Grow (or shrink) the window; excess oldest rows fall out.
    pub fn set_cap(&mut self, cap: usize) {
        self.cap = cap;
        while self.rows.len() > self.cap {
            self.evict_oldest();
        }
    }

    fn evict_oldest(&mut self) {
        self.rows.pop_front();
        for l in &mut self.labels {
            l.targets.pop_front();
            l.hardness.pop_front();
        }
        self.taught.pop_front();
        self.evicted_total += 1;
    }

    pub fn push(&mut self, row: impl Into<Arc<TrainRow>>) {
        let row = row.into();
        if self.rows.len() == self.cap {
            self.evict_oldest();
        }
        self.pushed_total += 1;
        for l in &mut self.labels {
            l.targets.push_back(row.win);
            l.hardness.push_back(0.0);
        }
        self.taught.push_back((0.5, 0.0));
        self.rows.push_back(row);
    }

    /// How many leading rows `member`'s relabel passes have reached. At 0 the
    /// labelled samplers draw raw results.
    pub fn labelled(&self, member: usize) -> usize {
        (self.labels[member].relabel_mark.saturating_sub(self.evicted_total) as usize).min(self.rows.len())
    }

    /// `n` rows sampled uniformly with replacement.
    pub fn sample<'a, R: Rng>(&'a self, n: usize, rng: &mut R) -> Vec<&'a TrainRow> {
        (0..n).map(|_| &*self.rows[rng.random_range(0..self.rows.len())]).collect()
    }

    /// `n` (row, fit target) pairs sampled uniformly with replacement.
    pub fn sample_with_targets<'a, R: Rng>(
        &'a self,
        member: usize,
        n: usize,
        rng: &mut R,
    ) -> Vec<(&'a Arc<TrainRow>, f32)> {
        (0..n)
            .map(|_| {
                let i = rng.random_range(0..self.rows.len());
                (&self.rows[i], self.labels[member].targets[i])
            })
            .collect()
    }

    /// [`sample_with_targets`](Self::sample_with_targets) over the rows a
    /// relabel pass has reached only. A row enters with the raw game result
    /// as its target and waits up to `relabel_every` steps for its λ-return,
    /// so plain sampling trained 7-25 % of draws on raw results — a hidden
    /// Monte Carlo share that moved with actor/learner throughput (2026-11-23
    /// audit, from the r81-r87 `loss_win` traces). Falls back to every row
    /// before the first pass.
    pub fn sample_labelled_with_targets<'a, R: Rng>(
        &'a self,
        member: usize,
        n: usize,
        rng: &mut R,
    ) -> Vec<(&'a Arc<TrainRow>, f32)> {
        let labelled = self.labelled(member);
        if labelled == 0 {
            return self.sample_with_targets(member, n, rng);
        }
        (0..n)
            .map(|_| {
                let i = rng.random_range(0..labelled);
                (&self.rows[i], self.labels[member].targets[i])
            })
            .collect()
    }

    /// Replace every row's fit target with its **λ-return**, bootstrapped
    /// through `value` (the current net's win probability).
    ///
    /// Labelling a turn-2 state with a twenty-turn game's winner (the Monte
    /// Carlo target) is mostly noise. With a terminal-only reward the
    /// forward view collapses to a backward recursion per trajectory:
    ///
    /// ```text
    /// G_T = z                                  (the actual result)
    /// G_t = (1 − λ)·V(s_{t+1}) + λ·G_{t+1}
    /// ```
    ///
    /// λ = 1 is exactly Monte Carlo (the control), λ = 0 one-step TD.
    ///
    /// Trajectories are reassembled by [`TrainRow::traj`] and ordered by
    /// [`TrainRow::ply`]; one whose tail was evicted bootstraps from its last
    /// surviving row.
    pub fn relabel_lambda(&mut self, lambda: f32, value: impl Fn(&[&TrainRow]) -> Vec<f32>) {
        if self.rows.is_empty() {
            return;
        }
        let rows: Vec<&TrainRow> = self.rows.iter().map(|r| &**r).collect();
        let preds = value(&rows);
        if preds.len() != rows.len() {
            return; // a failed forward pass leaves the targets alone
        }
        let fresh = lambda_targets(&rows, &preds, lambda);
        drop(rows);
        // A full pass covers everything, so the incremental mark advances.
        self.labels[0].relabel_mark = self.pushed_total;
        for (slot, t) in self.labels[0].targets.iter_mut().zip(fresh) {
            *slot = t;
        }
    }

    /// [`relabel_lambda`](Self::relabel_lambda), restricted to rows pushed
    /// since the last relabel pass (full or incremental).
    ///
    /// The full pass dominated the learner at the default cadence (round 11:
    /// 66 M relabel forward-rows against 13.5 M trained), and the window
    /// turns over too fast to use the freshness. Each row's target is now
    /// computed once and ages at most its lifetime in the window; λ = 1 is
    /// unaffected, and the full pass stays the control.
    ///
    /// Invariants: rows are pushed a whole game at a time (the actor holds
    /// the window lock), so the mark lands on a game boundary and no
    /// trajectory straddles it; if eviction overtakes the mark, the suffix
    /// is the whole window (degrades to the full pass, skips nothing).
    pub fn relabel_lambda_new_rows(
        &mut self,
        lambda: f32,
        value: impl Fn(&[&TrainRow]) -> Vec<f32>,
    ) {
        let start = self.labels[0].relabel_mark.saturating_sub(self.evicted_total) as usize;
        if start >= self.rows.len() {
            return;
        }
        let suffix: Vec<&TrainRow> = self.rows.iter().skip(start).map(|r| &**r).collect();
        let preds = value(&suffix);
        if preds.len() != suffix.len() {
            return; // failed forward pass: keep the mark so these rows retry
        }
        // Same backward recursion as the full pass, over suffix-relative
        // indices; targets are written at `start +` the suffix index.
        let fresh = lambda_targets(&suffix, &preds, lambda);
        drop(suffix);
        self.labels[0].relabel_mark = self.pushed_total;
        for (slot, t) in self.labels[0].targets.iter_mut().skip(start).zip(fresh) {
            *slot = t;
        }
    }

    /// Rows `[at, hi)` (global indices) still in `window`, taken under one
    /// short lock, and the first global index actually copied (`>= hi` when
    /// the whole range was evicted). The chunked relabels forward the copy
    /// with the lock released.
    fn copy_chunk(window: &std::sync::Mutex<SampleWindow>, at: u64, hi: u64) -> (u64, Vec<Arc<TrainRow>>) {
        let w = window.lock().unwrap();
        let lo = at.max(w.evicted_total);
        if lo >= hi {
            return (lo, Vec::new());
        }
        let (a, b) = ((lo - w.evicted_total) as usize, (hi - w.evicted_total) as usize);
        (lo, w.rows.range(a..b).cloned().collect())
    }

    /// [`relabel_lambda_new_rows`](Self::relabel_lambda_new_rows) without
    /// holding `window` across the forward pass (2026-12-02, x20 item 16;
    /// since 2026-12-12 the lock is held only to copy each chunk out, not
    /// across its forward): the lock is taken per `chunk` rows, then once to write
    /// the targets, so actors can push games in between. The rows to relabel
    /// are fixed when the pass starts (`[mark, pushed_total)`); rows evicted
    /// meanwhile are skipped, and rows pushed meanwhile wait for the next
    /// pass. With no eviction the targets equal the one-lock pass's.
    pub fn relabel_lambda_new_rows_chunked(
        window: &std::sync::Mutex<SampleWindow>,
        member: usize,
        lambda: f32,
        chunk: usize,
        value: impl Fn(&[&TrainRow]) -> Vec<f32>,
    ) {
        let (start, end) = {
            let w = window.lock().unwrap();
            (w.labels[member].relabel_mark.max(w.evicted_total), w.pushed_total)
        };
        if start >= end {
            return;
        }
        let mut preds: Vec<Option<f32>> = vec![None; (end - start) as usize];
        let mut at = start;
        while at < end {
            let hi = (at + chunk.max(1) as u64).min(end);
            // Copy the chunk out and release the lock before the forward
            // (2026-12-12): holding it across the forward stalled every actor
            // for the whole pass. Same rows, same order, same labels.
            let (lo, owned) = Self::copy_chunk(window, at, hi);
            if lo < hi {
                let refs: Vec<&TrainRow> = owned.iter().map(|r| &**r).collect();
                let p = value(&refs);
                if p.len() != refs.len() {
                    return; // failed forward: keep the mark, retry next pass
                }
                for (k, v) in p.into_iter().enumerate() {
                    preds[(lo - start) as usize + k] = Some(v);
                }
            }
            at = hi;
        }
        let mut w = window.lock().unwrap();
        let lo = start.max(w.evicted_total);
        if lo < end {
            let (a, b) = ((lo - w.evicted_total) as usize, (end - w.evicted_total) as usize);
            let rows: Vec<&TrainRow> = w.rows.range(a..b).map(|r| &**r).collect();
            let p: Vec<f32> = (lo..end).map(|g| preds[(g - start) as usize].unwrap_or(0.5)).collect();
            let fresh = lambda_targets(&rows, &p, lambda);
            drop(rows);
            for (slot, t) in w.labels[member].targets.range_mut(a..b).zip(fresh) {
                *slot = t;
            }
        }
        w.labels[member].relabel_mark = end;
    }

    /// [`relabel_lambda_new_rows_chunked`](Self::relabel_lambda_new_rows_chunked)
    /// with a fixed teacher (x28, 2026-12-05). `teach` returns, per row,
    /// `(bootstrap, direct, hardness)`: the λ-return bootstraps through
    /// `bootstrap`, and the fit target is `alpha · direct + (1 − alpha) ·
    /// λ-return`. Distillation is `alpha = 1` with `direct` the teacher
    /// ensemble's mean; `alpha = 0` with the student as `bootstrap` is the
    /// plain recipe plus a hardness read. Each row is labelled once: a fixed
    /// teacher does not go stale.
    pub fn relabel_teacher_new_rows_chunked(
        window: &std::sync::Mutex<SampleWindow>,
        lambda: f32,
        alpha: f32,
        chunk: usize,
        teach: impl Fn(&[&TrainRow]) -> Vec<(f32, f32, f32)>,
    ) {
        let (start, end) = {
            let w = window.lock().unwrap();
            (w.labels[0].relabel_mark.max(w.evicted_total), w.pushed_total)
        };
        if start >= end {
            return;
        }
        let mut evals: Vec<Option<(f32, f32, f32)>> = vec![None; (end - start) as usize];
        let mut at = start;
        while at < end {
            let hi = (at + chunk.max(1) as u64).min(end);
            let (lo, owned) = Self::copy_chunk(window, at, hi);
            if lo < hi {
                let refs: Vec<&TrainRow> = owned.iter().map(|r| &**r).collect();
                let e = teach(&refs);
                if e.len() != refs.len() {
                    return; // failed forward: keep the mark, retry next pass
                }
                for (k, v) in e.into_iter().enumerate() {
                    evals[(lo - start) as usize + k] = Some(v);
                }
            }
            at = hi;
        }
        let mut w = window.lock().unwrap();
        let lo = start.max(w.evicted_total);
        if lo < end {
            let (a, b) = ((lo - w.evicted_total) as usize, (end - w.evicted_total) as usize);
            let ev: Vec<(f32, f32, f32)> =
                (lo..end).map(|g| evals[(g - start) as usize].unwrap_or((0.5, 0.5, 0.0))).collect();
            let rows: Vec<&TrainRow> = w.rows.range(a..b).map(|r| &**r).collect();
            let boot: Vec<f32> = ev.iter().map(|e| e.0).collect();
            let fresh = lambda_targets(&rows, &boot, lambda);
            drop(rows);
            for ((slot, t), e) in w.labels[0].targets.range_mut(a..b).zip(fresh).zip(&ev) {
                *slot = (alpha * e.1 + (1.0 - alpha) * t).clamp(0.0, 1.0);
            }
            w.labels[0].set_hardness(a, b, ev.iter().map(|e| e.2));
        }
        w.labels[0].relabel_mark = end;
    }

    /// The teacher half of
    /// [`relabel_teacher_new_rows_chunked`](Self::relabel_teacher_new_rows_chunked),
    /// for a thread of its own: `teach` (mean, spread) over every row pushed
    /// since the last call, stored in `taught`, chunk by chunk with the lock
    /// released for each forward. Returns the rows taught. The teachers are
    /// fixed nets, so a row's values do not depend on when they are read.
    pub fn teach_new_rows_chunked(
        window: &std::sync::Mutex<SampleWindow>,
        chunk: usize,
        teach: impl Fn(&[&TrainRow]) -> Vec<(f32, f32)>,
    ) -> u64 {
        let (start, end) = {
            let w = window.lock().unwrap();
            (w.teacher_mark.max(w.evicted_total), w.pushed_total)
        };
        let mut at = start;
        while at < end {
            let hi = (at + chunk.max(1) as u64).min(end);
            let (lo, owned) = Self::copy_chunk(window, at, hi);
            if lo < hi {
                let refs: Vec<&TrainRow> = owned.iter().map(|r| &**r).collect();
                let e = teach(&refs);
                if e.len() != refs.len() {
                    return 0; // failed forward: the mark stays, retry next call
                }
                let mut w = window.lock().unwrap();
                let from = lo.max(w.evicted_total);
                for g in from..hi {
                    let i = (g - w.evicted_total) as usize;
                    w.taught[i] = e[(g - lo) as usize];
                }
            }
            at = hi;
        }
        // The mark moves only to a `pushed_total` read, never to a chunk
        // edge: an actor pushes a game's rows under one lock, so the mark
        // sits on a game boundary and the relabel's λ-returns
        // (`lambda_targets`) never see half a game as ended.
        let mut w = window.lock().unwrap();
        w.teacher_mark = w.teacher_mark.max(end);
        end - start
    }

    /// [`relabel_teacher_new_rows_chunked`](Self::relabel_teacher_new_rows_chunked)
    /// over the rows a teacher thread has reached
    /// ([`teach_new_rows_chunked`](Self::teach_new_rows_chunked)): only
    /// `value` (the student's bootstrap) runs here; the teacher mean and
    /// spread are read from `taught`. Same targets and hardness per row.
    /// Members of a shared window each run this with their own net; the
    /// teachers' read of a row is made once for all of them.
    pub fn relabel_taught_new_rows_chunked(
        window: &std::sync::Mutex<SampleWindow>,
        member: usize,
        lambda: f32,
        alpha: f32,
        chunk: usize,
        value: impl Fn(&[&TrainRow]) -> Vec<f32>,
    ) {
        let (start, end) = {
            let w = window.lock().unwrap();
            (w.labels[member].relabel_mark.max(w.evicted_total), w.teacher_mark.min(w.pushed_total))
        };
        if start >= end {
            return;
        }
        let mut boot: Vec<Option<f32>> = vec![None; (end - start) as usize];
        if alpha < 1.0 {
            let mut at = start;
            while at < end {
                let hi = (at + chunk.max(1) as u64).min(end);
                let (lo, owned) = Self::copy_chunk(window, at, hi);
                if lo < hi {
                    let refs: Vec<&TrainRow> = owned.iter().map(|r| &**r).collect();
                    let v = value(&refs);
                    if v.len() != refs.len() {
                        return; // failed forward: keep the mark, retry next pass
                    }
                    for (k, b) in v.into_iter().enumerate() {
                        boot[(lo - start) as usize + k] = Some(b);
                    }
                }
                at = hi;
            }
        }
        let mut w = window.lock().unwrap();
        let lo = start.max(w.evicted_total);
        if lo < end {
            let (a, b) = ((lo - w.evicted_total) as usize, (end - w.evicted_total) as usize);
            let ev: Vec<(f32, f32, f32)> = (lo..end)
                .map(|g| {
                    let (mean, sd) = w.taught[(g - w.evicted_total) as usize];
                    (if alpha >= 1.0 { mean } else { boot[(g - start) as usize].unwrap_or(0.5) }, mean, sd)
                })
                .collect();
            let rows: Vec<&TrainRow> = w.rows.range(a..b).map(|r| &**r).collect();
            let boots: Vec<f32> = ev.iter().map(|e| e.0).collect();
            let fresh = lambda_targets(&rows, &boots, lambda);
            drop(rows);
            for ((slot, t), e) in w.labels[member].targets.range_mut(a..b).zip(fresh).zip(&ev) {
                *slot = (alpha * e.1 + (1.0 - alpha) * t).clamp(0.0, 1.0);
            }
            w.labels[member].set_hardness(a, b, ev.iter().map(|e| e.2));
        }
        w.labels[member].relabel_mark = end;
    }

    /// Rows pushed but not yet taught ([`teach_new_rows_chunked`](Self::teach_new_rows_chunked)).
    pub fn untaught(&self) -> u64 {
        self.pushed_total.saturating_sub(self.teacher_mark.max(self.evicted_total))
    }

    /// Whether the teacher thread is an eighth of the window behind, which is
    /// where the actors must wait for it. Its mark moves once a pass, over
    /// everything pushed since the last: with no bound, a pass long enough
    /// for the window to turn over labels only rows already gone, the next
    /// one starts a whole window behind, and it never recovers (x59: most of
    /// a 23,000-step run drew raw results).
    pub fn teacher_behind(&self) -> bool {
        self.untaught() > self.cap as u64 / 8
    }

    /// [`sample_labelled_with_targets`](Self::sample_labelled_with_targets)
    /// with rows drawn in proportion to `1 + beta · min(h / mean h, 4)` (h =
    /// the row's [`hardness`](Self::relabel_teacher_new_rows_chunked)), by
    /// rejection. `beta = 0` is uniform.
    pub fn sample_weighted_with_targets<'a, R: Rng>(
        &'a self,
        member: usize,
        n: usize,
        beta: f32,
        rng: &mut R,
    ) -> Vec<(&'a Arc<TrainRow>, f32)> {
        let (labelled, l) = (self.labelled(member), &self.labels[member]);
        if labelled == 0 || beta <= 0.0 || l.hardness_mean <= 0.0 {
            return self.sample_labelled_with_targets(member, n, rng);
        }
        let top = 1.0 + 4.0 * beta;
        let mut out = Vec::with_capacity(n);
        while out.len() < n {
            let i = rng.random_range(0..labelled);
            let q = 1.0 + beta * (l.hardness[i] / l.hardness_mean).min(4.0);
            if rng.random::<f32>() * top < q {
                out.push((&self.rows[i], l.targets[i]));
            }
        }
        out
    }

    /// Read-only view of member 0's current fit targets, for tests and logging.
    pub fn targets(&self) -> &VecDeque<f32> {
        &self.labels[0].targets
    }

    /// [`sample_with_targets`](Self::sample_with_targets) as owned handles —
    /// for diagnostics that need to score the *training* distribution
    /// without holding the window lock across a forward pass.
    pub fn sample_pairs_owned<R: Rng>(&self, member: usize, n: usize, rng: &mut R) -> Vec<(Arc<TrainRow>, f32)> {
        self.sample_with_targets(member, n, rng).into_iter().map(|(r, t)| (r.clone(), t)).collect()
    }
}

/// The λ-return backward recursion, shared by the window's two relabel
/// paths and by the holdout diagnostic in `selfplay_train`.
///
/// `preds[i]` is the current net's win probability for `rows[i]`. Per
/// trajectory ([`TrainRow::traj`], ordered by [`TrainRow::ply`]) the last
/// surviving row keeps the actual result and earlier rows carry
/// `G_t = (1 − λ)·V(s_{t+1}) + λ·G_{t+1}`. One target per row, input order.
pub fn lambda_targets(rows: &[&TrainRow], preds: &[f32], lambda: f32) -> Vec<f32> {
    let mut out: Vec<f32> = rows.iter().map(|r| r.win).collect();
    let mut by_traj: HashMap<u32, Vec<usize>> = HashMap::new();
    for (i, r) in rows.iter().enumerate() {
        by_traj.entry(r.traj).or_default().push(i);
    }
    for idxs in by_traj.values_mut() {
        idxs.sort_by_key(|&i| rows[i].ply);
        let mut carried = rows[*idxs.last().unwrap()].win;
        out[*idxs.last().unwrap()] = carried;
        for w in idxs.windows(2).rev() {
            let (t, next) = (w[0], w[1]);
            carried = (1.0 - lambda) * preds[next] + lambda * carried;
            out[t] = carried.clamp(0.0, 1.0);
        }
    }
    out
}

/// One in-flight request to the batch eval server.
struct EvalRequest {
    state: EncodedState,
    /// Rendezvous channel the requester blocks on; capacity 1 so the
    /// server's send never blocks. Every reply carries both heads (policy
    /// `None` without the head): one extra matmul is cheaper than routing
    /// two request kinds.
    reply: std::sync::mpsc::SyncSender<(f32, Option<f32>)>,
}

/// Client half of the batched evaluator: implements the engine's
/// [`NetEvaluator`] seam by shipping the encoded state to the collator
/// and blocking until the batch it lands in has been scored. Install it
/// with `net_eval::set_slot`; clone-cheap (`Arc` it once).
pub struct BatchEvalClient {
    tx: std::sync::mpsc::Sender<EvalRequest>,
    /// Whether the served net carries a policy head, fixed at start —
    /// the profile-report counterpart of `PlayNet::has_policy_head`.
    has_policy: bool,
}

impl BatchEvalClient {
    fn request(&self, s: EncodedState) -> (f32, Option<f32>) {
        let (rtx, rrx) = std::sync::mpsc::sync_channel(1);
        self.tx.send(EvalRequest { state: s, reply: rtx }).expect("batch eval server alive");
        rrx.recv().expect("batch eval server replied")
    }
}

impl crabomination_nn::NetEvaluator for BatchEvalClient {
    fn eval(&self, s: EncodedState) -> f32 {
        self.request(s).0
    }

    fn eval_policy(&self, s: EncodedState) -> Option<f32> {
        if !self.has_policy {
            return None;
        }
        self.request(s).1
    }

    fn has_policy(&self) -> bool {
        self.has_policy
    }
}

/// Batched inference for actor evaluations — the thread-per-game design:
/// a few hundred game threads play synchronously and block inside
/// [`BatchEvalClient::eval`]; this server collates their requests into
/// batches of up to `max_batch` (flushing after `flush` if demand is
/// thin) and scores each batch in one forward pass on the trainer's
/// device (the GPU in a `--features cuda` build).
///
/// It beats per-thread CPU inference only in aggregate: one GPU round trip
/// costs more than the CPU forward, but a batch amortizes it, and batch
/// throughput is nearly flat in model size.
///
/// The server thread exits when every client clone has been dropped.
pub struct BatchEvalServer;

impl BatchEvalServer {
    /// Load `weights` under `cfg` and start the collator thread.
    /// Fails fast (before spawning) if the weights don't load or the
    /// device can't score a probe batch.
    pub fn start(
        cfg: &NetConfig,
        weights: &std::path::Path,
        max_batch: usize,
        flush: std::time::Duration,
    ) -> CResult<std::sync::Arc<BatchEvalClient>> {
        let mut trainer = Trainer::new(cfg, 0.0)?;
        trainer.load(weights)?;
        let probe = EncodedState::default();
        trainer.predict_win(&probe)?; // surface device/shape errors here, not mid-run
        let has_policy = trainer.model.has_policy_head();

        let (tx, rx) = std::sync::mpsc::channel::<EvalRequest>();
        let max_batch = max_batch.max(1);
        std::thread::Builder::new()
            .name("batch-eval".into())
            .spawn(move || {
                let mut pending: Vec<EvalRequest> = Vec::with_capacity(max_batch);
                // Block for the first request of each batch, then collect
                // until the batch is full or the flush window closes.
                while let Ok(first) = rx.recv() {
                    pending.push(first);
                    let deadline = std::time::Instant::now() + flush;
                    while pending.len() < max_batch {
                        let left = deadline.saturating_duration_since(std::time::Instant::now());
                        match rx.recv_timeout(left) {
                            Ok(r) => pending.push(r),
                            Err(_) => break, // timeout or all senders gone: flush what we have
                        }
                    }
                    let states: Vec<&EncodedState> = pending.iter().map(|r| &r.state).collect();
                    match trainer.predict_win_policy_states(&states, max_batch) {
                        Ok((probs, pols)) => {
                            for (i, (r, p)) in pending.drain(..).zip(probs).enumerate() {
                                // Requester may have died; fine.
                                let _ = r.reply.send((p, pols.as_ref().map(|v| v[i])));
                            }
                        }
                        Err(e) => {
                            // Dropping the replies panics the requesters'
                            // expect(): a mid-run scoring error is a bug,
                            // not something to play through.
                            eprintln!("batch eval: forward failed: {e}");
                            pending.clear();
                        }
                    }
                }
            })
            .expect("spawn batch-eval thread");
        Ok(std::sync::Arc::new(BatchEvalClient { tx, has_policy }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crabomination_nn::{EncodedObject, NO_OBJECT, PlayNet};
    use rand::SeedableRng;
    use rand::rngs::StdRng;

    /// Serialises the tests that train: concurrent trainers sharing a CUDA
    /// device made numerics irreproducible (don't loosen thresholds
    /// instead). Under nextest (one process per test) it is never
    /// contended; the remaining nondeterminism is fixed by [`reseed_params`].
    pub(crate) static TRAIN_SERIAL: std::sync::Mutex<()> = std::sync::Mutex::new(());

    /// The training fast paths (2026-12-01) are the old ops with a cheaper
    /// backward: the fused softmax + `SoftmaxBwd` and the scatter one-hot
    /// embedding must give the composed softmax's and `index_select`'s
    /// values and gradients.
    /// The fused AdamW kernel takes candle's AdamW step: three steps on the
    /// same parameters and gradients, with weight decay, agree to f32
    /// rounding. CUDA only (`cargo test --features cuda`).
    #[cfg(feature = "cuda")]
    #[test]
    fn fused_adamw_matches_candle_adamw() {
        use candle_nn::Optimizer;
        let dev = Device::cuda_if_available(0).unwrap();
        if !dev.is_cuda() {
            return;
        }
        let init = Tensor::randn(0f32, 1.0, (37, 5), &dev).unwrap();
        let a = candle_core::Var::from_tensor(&init.copy().unwrap()).unwrap();
        let b = candle_core::Var::from_tensor(&init.copy().unwrap()).unwrap();
        let params = ParamsAdamW { lr: 1e-2, weight_decay: 0.1, ..Default::default() };
        let mut reference = AdamW::new(vec![a.clone()], params.clone()).unwrap();
        let mut fused = FusedAdam::new(vec![b.clone()]).expect("fused on cuda");
        for k in 0..3 {
            let w = Tensor::randn(0f32, 1.0, (37, 5), &dev).unwrap();
            let ga = a.as_tensor().mul(&w).unwrap().sqr().unwrap().sum_all().unwrap().backward().unwrap();
            reference.step(&ga).unwrap();
            let gb = b.as_tensor().mul(&w).unwrap().sqr().unwrap().sum_all().unwrap().backward().unwrap();
            fused.step(&gb, &params).unwrap();
            let d = (a.as_tensor() - b.as_tensor()).unwrap().abs().unwrap().max_all().unwrap().to_scalar::<f32>().unwrap();
            assert!(d < 1e-5, "step {k}: max abs diff {d}");
        }
    }

    /// The row-packed layout computes the per-group layout's numbers:
    /// predictions and every parameter's gradient, with and without
    /// attention, on rows whose group sizes differ (so the two paddings
    /// differ).
    /// `predict_win_batch` forwards rows sorted by size (less padding per
    /// batch) and returns them in the caller's order: each row's prediction
    /// equals the one it gets alone.
    #[test]
    fn a_size_sorted_prediction_comes_back_in_order() {
        let mut rng = StdRng::seed_from_u64(91);
        for cfg in [small_attn_cfg(), small_cfg()] {
            let trainer = Trainer::new(&cfg, 1e-3).expect("trainer");
            let rows: Vec<TrainRow> = (0..9)
                .map(|i| TrainRow {
                    state: random_state(&mut rng, cfg.vocab),
                    win: (i % 2) as f32,
                    life_diff: 0.0,
                    game_len: 0.5,
                    traj: i,
                    ply: 0,
                    aux: [0.0; AUX_FEATS],
                    opp_hand: Vec::new(),
                })
                .collect();
            let refs: Vec<&TrainRow> = rows.iter().collect();
            let alone: Vec<f32> = refs.iter().map(|r| trainer.predict_win_batch(&[*r], 1).unwrap()[0]).collect();
            for chunk in [2, 4, 512] {
                let got = trainer.predict_win_batch(&refs, chunk).unwrap();
                for (a, b) in alone.iter().zip(&got) {
                    assert!((a - b).abs() < 1e-5, "chunk {chunk}: {a} vs {b}");
                }
            }
            // Two nets on one device read one packed batch
            // (`predict_win_shared`, the teacher ensemble): each net's
            // predictions are its own.
            let other = Trainer::new_on(&cfg, 1e-3, Trainer::new_device().unwrap()).expect("trainer");
            let other_alone: Vec<f32> = refs.iter().map(|r| other.predict_win_batch(&[*r], 1).unwrap()[0]).collect();
            let other2 = Trainer::new_on(&cfg, 1e-3, other.dev.clone()).expect("trainer");
            let shared = predict_win_shared(&[&other, &other2, &other], &refs, 4).unwrap();
            assert_eq!(shared.len(), 3);
            for (a, b) in other_alone.iter().zip(&shared[0]) {
                assert!((a - b).abs() < 1e-5, "shared: {a} vs {b}");
            }
            assert_eq!(shared[0], shared[2], "the same net twice reads the same batch alike");
        }
    }

    #[test]
    fn the_row_packed_batch_matches_the_per_group_batch() {
        let mut rng = StdRng::seed_from_u64(77);
        for cfg in [small_attn_cfg(), small_cfg()] {
            let trainer = Trainer::new(&cfg, 1e-3).expect("trainer");
            let rows: Vec<TrainRow> = (0..6)
                .map(|i| TrainRow {
                    state: random_state(&mut rng, cfg.vocab),
                    win: (i % 2) as f32,
                    life_diff: 0.1 * i as f32,
                    game_len: 0.5,
                    traj: i,
                    ply: 0,
                    aux: [0.0; AUX_FEATS],
                    opp_hand: Vec::new(),
                })
                .collect();
            let with: Vec<(&TrainRow, f32)> = rows.iter().map(|r| (r, r.win)).collect();
            let run = |batch: &Batch| {
                let _t = TrainScope::enter();
                let (win, life, ..) = trainer.model.forward_train(batch).expect("forward");
                let loss = candle_nn::loss::mse(&win, &batch.win).unwrap().add(&life.sum_all().unwrap()).unwrap();
                (win, loss.backward().expect("backward"))
            };
            let (w_ref, g_ref) = run(&make_batch_with_targets(&with, &trainer.dev).unwrap());
            let (w_pack, g_pack) = run(&make_packed_batch_with_targets(&with, &trainer.dev).unwrap());
            let diff = |a: &Tensor, b: &Tensor| {
                (a - b).unwrap().abs().unwrap().max_all().unwrap().to_scalar::<f32>().unwrap()
            };
            assert!(diff(&w_ref, &w_pack) < 1e-5, "predictions differ: {}", diff(&w_ref, &w_pack));
            let data = trainer.varmap.data().lock().unwrap();
            let mut checked = 0;
            for (name, var) in data.iter() {
                match (g_ref.get(var.as_tensor()), g_pack.get(var.as_tensor())) {
                    (Some(a), Some(b)) => {
                        let scale = a.abs().unwrap().max_all().unwrap().to_scalar::<f32>().unwrap().max(1e-3);
                        let d = diff(a, b);
                        // An absolute floor too: `attn.k.bias`'s gradient is
                        // zero analytically (softmax ignores a per-query
                        // shift), so both sides are float noise.
                        assert!(d / scale < 1e-4 || d < 1e-5, "{name}: gradient differs by {d} (scale {scale})");
                        checked += 1;
                    }
                    (None, None) => {}
                    (a, b) => panic!("{name}: gradient on one layout only ({} / {})", a.is_some(), b.is_some()),
                }
            }
            assert!(checked >= 6, "too few gradients compared: {checked}");
        }
    }

    #[test]
    fn training_fast_paths_match_the_reference_ops() {
        let dev = Device::Cpu;
        let close = |a: &Tensor, b: &Tensor| {
            let d = (a - b).unwrap().abs().unwrap().max_all().unwrap().to_scalar::<f32>().unwrap();
            assert!(d < 1e-5, "max abs diff {d}");
        };
        // Softmax over the last dim of a [2, 3, 5] tensor, weighted so the
        // upstream gradient is not uniform.
        let s = candle_core::Var::from_tensor(&Tensor::randn(0f32, 2.0, (2, 3, 5), &dev).unwrap()).unwrap();
        let w = Tensor::randn(0f32, 1.0, (2, 3, 5), &dev).unwrap();
        let reference = candle_nn::ops::softmax(s.as_tensor(), candle_core::D::Minus1).unwrap();
        let g_ref = reference.mul(&w).unwrap().sum_all().unwrap().backward().unwrap();
        let fast = {
            let _t = TrainScope::enter();
            softmax_attn(s.as_tensor()).unwrap()
        };
        close(&fast, &reference);
        let g_fast = fast.mul(&w).unwrap().sum_all().unwrap().backward().unwrap();
        close(g_fast.get(s.as_tensor()).unwrap(), g_ref.get(s.as_tensor()).unwrap());

        // Embedding: repeated ids, so the gradient accumulates per row.
        let emb = Embedding::new(Tensor::randn(0f32, 1.0, (7, 4), &dev).unwrap(), 4);
        let table = candle_core::Var::from_tensor(emb.embeddings()).unwrap();
        let emb = Embedding::new(table.as_tensor().clone(), 4);
        let ids = Tensor::new(&[[1u32, 3, 3], [0, 6, 1]], &dev).unwrap();
        let w = Tensor::randn(0f32, 1.0, (2, 3, 4), &dev).unwrap();
        let reference = emb.forward(&ids).unwrap();
        let g_ref = reference.mul(&w).unwrap().sum_all().unwrap().backward().unwrap();
        let fast = {
            let _t = TrainScope::enter();
            embed(&emb, &ids).unwrap()
        };
        close(&fast, &reference);
        let g_fast = fast.mul(&w).unwrap().sum_all().unwrap().backward().unwrap();
        close(g_fast.get(table.as_tensor()).unwrap(), g_ref.get(table.as_tensor()).unwrap());
    }

    /// Replace every trained parameter with a deterministic draw from `seed`.
    ///
    /// candle's CPU backend draws init from per-process entropy and
    /// `Device::set_seed` bails on CPU, so every `*_learns_*` threshold was a
    /// coin flip per run. This is the class fix.
    ///
    /// Kaiming-normal weights (`sqrt(2 / fan_in)`, candle's `linear`
    /// default) and zero biases, scaled from the shape, not from the values
    /// replaced (a sample sd is itself random). Constant-initialized
    /// parameters (layer-norm scale/shift) are left alone. Names are sorted
    /// so `HashMap` order cannot reach the draw.
    pub(crate) fn reseed_params(varmap: &VarMap, dev: &Device, seed: u64) {
        let mut rng = StdRng::seed_from_u64(seed);
        let data = varmap.data().lock().unwrap();
        let mut names: Vec<&String> = data.keys().collect();
        names.sort();
        for name in names {
            let var = &data[name];
            let dims = var.dims().to_vec();
            let n: usize = dims.iter().product();
            // `Init::Const` (layer-norm ones/zeros) is already deterministic;
            // a draw is all-0.0 or all-1.0 with probability zero. (A spread
            // test would miss a single-element bias, which is still a draw.)
            let vals: Vec<f32> = var.as_tensor().flatten_all().unwrap().to_vec1().unwrap();
            if vals.iter().all(|v| *v == 0.0) || vals.iter().all(|v| *v == 1.0) {
                continue;
            }
            let sd = match dims.len() {
                0 | 1 => 0.0,
                _ => (2.0f32 / dims[1] as f32).sqrt(),
            };
            let fresh: Vec<f32> = (0..n)
                .map(|_| {
                    if sd == 0.0 {
                        return 0.0;
                    }
                    // Box-Muller off the seeded stream (no `rand_distr` dep).
                    let u1: f32 = rng.random_range(1e-7f32..1.0);
                    let u2: f32 = rng.random_range(0.0f32..1.0);
                    sd * (-2.0 * u1.ln()).sqrt() * (std::f32::consts::TAU * u2).cos()
                })
                .collect();
            var.set(&Tensor::from_vec(fresh, dims, dev).unwrap()).unwrap();
        }
    }

    /// The property the seven `*_learns_*` tests rely on: same seed, same
    /// weights, whatever candle's entropy handed each trainer. Without it
    /// those tests are thresholds on a coin flip — see [`reseed_params`].
    #[test]
    fn reseeding_makes_two_trainers_identical() {
        let _guard = TRAIN_SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let cfg = small_policy_cfg();
        let dump = |t: &Trainer| -> Vec<(String, Vec<f32>)> {
            let data = t.varmap.data().lock().unwrap();
            let mut names: Vec<&String> = data.keys().collect();
            names.sort();
            names
                .iter()
                .map(|n| {
                    let v: Vec<f32> =
                        data[*n].as_tensor().flatten_all().unwrap().to_vec1().unwrap();
                    ((*n).clone(), v)
                })
                .collect()
        };
        let a = Trainer::new(&cfg, 3e-3).expect("trainer a");
        let b = Trainer::new(&cfg, 3e-3).expect("trainer b");
        assert_ne!(dump(&a), dump(&b), "candle stopped drawing init from entropy");
        reseed_params(&a.varmap, &a.dev, 47);
        reseed_params(&b.varmap, &b.dev, 47);
        assert_eq!(dump(&a), dump(&b), "reseeded trainers still differ");
        reseed_params(&b.varmap, &b.dev, 48);
        assert_ne!(dump(&a), dump(&b), "a different seed drew the same weights");
    }

    fn small_cfg() -> NetConfig {
        NetConfig {
            vocab: 12,
            emb_dim: 4,
            obj_hidden: 8,
            h1: 32,
            h2: 16,
            attn: false,
            aux: false,
            blocks: 0,
            policy: false,
            policy_kinds: false,
            policy_action: false,
            policy_root_only: false,
            opp: false,
        }
    }

    fn small_policy_cfg() -> NetConfig {
        NetConfig { policy: true, ..small_cfg() }
    }

    fn small_attn_cfg() -> NetConfig {
        NetConfig { attn: true, ..small_cfg() }
    }

    fn random_state<R: Rng>(rng: &mut R, vocab: usize) -> EncodedState {
        let mut s = EncodedState::default();
        for g in s.global.iter_mut() {
            *g = rng.random_range(-1.0..1.0);
        }
        for g in 0..NUM_GROUPS {
            let n = rng.random_range(0..5);
            for _ in 0..n {
                let mut feats = [0.0f32; OBJ_FEATS];
                for f in feats.iter_mut() {
                    *f = rng.random_range(0.0..1.0);
                }
                s.push(g, EncodedObject { card: rng.random_range(0..vocab as u16), feats });
            }
        }
        s
    }

    /// The candle model and the engine's dependency-free forward pass must
    /// produce the same numbers from the same weights — this is the
    /// trainer/inference contract.
    #[test]
    fn exported_weights_match_engine_inference() {
        let cfg = small_cfg();
        let trainer = Trainer::new(&cfg, 1e-3).expect("trainer");
        let path = std::env::temp_dir().join(format!("crab_parity_{}.safetensors", std::process::id()));
        trainer.save(&path).expect("save");
        let bytes = std::fs::read(&path).expect("read");
        let _ = std::fs::remove_file(&path);
        let net = PlayNet::load(&bytes).expect("engine loads trainer export");
        assert_eq!(net.vocab_size(), cfg.vocab);

        let mut rng = StdRng::seed_from_u64(7);
        for i in 0..8 {
            let s = random_state(&mut rng, cfg.vocab);
            let want = trainer.predict_win(&s).expect("candle forward");
            let got = net.forward(&s);
            assert!(
                (got - want).abs() < 1e-4,
                "state {i}: engine {got} vs candle {want}"
            );
        }
    }

    /// Attention parity across the safetensors round trip. Candle attends
    /// over a padded, masked `[B,N,N]` batch and the engine over exactly the
    /// real objects, so they agree only if the -1e9 mask underflows to
    /// precisely zero weight.
    #[test]
    fn attention_weights_match_engine_inference() {
        let cfg = small_attn_cfg();
        let trainer = Trainer::new(&cfg, 1e-3).expect("trainer");
        let path = std::env::temp_dir()
            .join(format!("crab_attn_parity_{}.safetensors", std::process::id()));
        trainer.save(&path).expect("save");
        let bytes = std::fs::read(&path).expect("read");
        let _ = std::fs::remove_file(&path);
        let net = PlayNet::load(&bytes).expect("engine loads attention export");

        let mut rng = StdRng::seed_from_u64(23);
        for i in 0..8 {
            let s = random_state(&mut rng, cfg.vocab);
            let want = trainer.predict_win(&s).expect("candle forward");
            let got = net.forward(&s);
            assert!(
                (got - want).abs() < 1e-4,
                "state {i}: engine {got} vs candle {want}"
            );
        }
    }

    /// Policy-head parity: the engine's `forward_policy` reproduces the
    /// candle logit (the Gumbel search's prior), and the win head is
    /// unaffected by the extra tensors.
    #[test]
    fn policy_head_matches_engine_inference() {
        let cfg = small_policy_cfg();
        let trainer = Trainer::new(&cfg, 1e-3).expect("trainer");
        let path = std::env::temp_dir()
            .join(format!("crab_policy_parity_{}.safetensors", std::process::id()));
        trainer.save(&path).expect("save");
        let bytes = std::fs::read(&path).expect("read");
        let _ = std::fs::remove_file(&path);
        let net = PlayNet::load(&bytes).expect("engine loads policy export");
        assert!(net.has_policy_head(), "exported head must reach the engine");

        let mut rng = StdRng::seed_from_u64(41);
        for i in 0..8 {
            let s = random_state(&mut rng, cfg.vocab);
            let want_win = trainer.predict_win(&s).expect("candle win");
            let got_win = net.forward(&s);
            assert!(
                (got_win - want_win).abs() < 1e-4,
                "state {i} win: engine {got_win} vs candle {want_win}"
            );
            let want_pol = trainer.predict_policy_states(&[&s], 1).expect("candle policy")[0];
            let got_pol = net.forward_policy(&s).expect("engine policy");
            assert!(
                (got_pol - want_pol).abs() < 1e-4,
                "state {i} policy: engine {got_pol} vs candle {want_pol}"
            );
        }
    }

    /// The kind table's parity surface: trained in candle (here, set to
    /// random values so a zero table can't pass by accident), exported, and
    /// the engine's `forward_policy_kind` reproduces every kind's logit.
    #[test]
    fn policy_kind_table_matches_engine_inference() {
        let cfg = NetConfig { policy: true, policy_kinds: true, ..small_cfg() };
        let trainer = Trainer::new(&cfg, 1e-3).expect("trainer");
        {
            let data = trainer.varmap.data().lock().unwrap();
            let mut rng = StdRng::seed_from_u64(7);
            for name in ["head_policy_kind.weight", "head_policy_kind.bias"] {
                let v = data.get(name).expect(name);
                let n = v.elem_count();
                let vals: Vec<f32> = (0..n).map(|_| rng.random_range(-1.0f32..1.0)).collect();
                v.set(&Tensor::from_vec(vals, v.shape(), v.device()).unwrap()).unwrap();
            }
        }
        let path = std::env::temp_dir().join(format!("crab_kind_parity_{}.safetensors", std::process::id()));
        trainer.save(&path).expect("save");
        let bytes = std::fs::read(&path).expect("read");
        let _ = std::fs::remove_file(&path);
        let net = PlayNet::load(&bytes).expect("engine loads the kind table");
        assert!(net.has_policy_kinds());
        let mut rng = StdRng::seed_from_u64(43);
        let states: Vec<EncodedState> = (0..6).map(|_| random_state(&mut rng, cfg.vocab)).collect();
        let kinds: Vec<u8> = vec![0, 1, 2, 7, 19, 31];
        let refs: Vec<&EncodedState> = states.iter().collect();
        let want = trainer.predict_policy_kinds(&refs, &kinds).expect("candle").expect("head");
        for (i, s) in states.iter().enumerate() {
            let got = net.forward_policy_kind(s, kinds[i] as usize).expect("engine");
            assert!((got - want[i]).abs() < 1e-4, "state {i} kind {}: engine {got} vs candle {}", kinds[i], want[i]);
        }
        // And the kind rows actually move the logit (of some state: the trunk's own weights aren't seeded).
        let moved = |(s, &k): (&EncodedState, &u8)| {
            (net.forward_policy_kind(s, k as usize).unwrap() - net.forward_policy(s).unwrap()).abs() > 1e-3
        };
        assert!(states.iter().zip(&kinds).any(moved));
    }

    /// The action head's parity surface: random weights in candle,
    /// exported, and the engine's `forward_action_terms` reproduces every
    /// candidate's term — references into every group, players (no object),
    /// a reference past the state's objects, an out-of-range kind.
    #[test]
    fn action_head_matches_engine_inference() {
        for root_only in [false, true] {
            action_head_parity(root_only);
        }
    }

    /// [`action_head_matches_engine_inference`] for one head mode; a
    /// root-only file also carries the marker the engine reads.
    fn action_head_parity(root_only: bool) {
        let cfg = NetConfig { policy: true, policy_kinds: true, policy_action: true, policy_root_only: root_only, ..small_cfg() };
        let trainer = Trainer::new(&cfg, 1e-3).expect("trainer");
        {
            let data = trainer.varmap.data().lock().unwrap();
            let mut rng = StdRng::seed_from_u64(9);
            for (name, v) in data.iter() {
                if !name.starts_with("head_action") {
                    continue;
                }
                let n = v.elem_count();
                let vals: Vec<f32> = (0..n).map(|_| rng.random_range(-1.0f32..1.0)).collect();
                v.set(&Tensor::from_vec(vals, v.shape(), v.device()).unwrap()).unwrap();
            }
        }
        let path = std::env::temp_dir().join(format!("crab_action_parity_{}.safetensors", std::process::id()));
        trainer.save(&path).expect("save");
        let bytes = std::fs::read(&path).expect("read");
        let _ = std::fs::remove_file(&path);
        let net = PlayNet::load(&bytes).expect("engine loads the action head");
        assert!(net.has_action_head());
        assert_eq!(net.action_root_only(), root_only, "the engine reads the root-only marker");
        let mut rng = StdRng::seed_from_u64(44);
        for (case, kind) in [0u8, 1, 2, 9, 31, 200].into_iter().enumerate() {
            let root = random_state(&mut rng, cfg.vocab);
            let n = root.len() as u16;
            let cands: Vec<Vec<ActionRef>> = (0..5)
                .map(|c| {
                    let mut v: Vec<ActionRef> = (0..c)
                        .map(|_| (rng.random_range(0..ACTION_ROLES as u8), rng.random_range(0..n.max(1))))
                        .collect();
                    if c == 3 {
                        v.push((2, NO_OBJECT));
                        v.push((4, n + 3));
                    }
                    v
                })
                .collect();
            let want = trainer.predict_action_terms(&root, kind, &cands).expect("candle").expect("head");
            let got = net.forward_action_terms(&root, kind as usize, &cands).expect("engine");
            for (c, (g, w)) in got.iter().zip(&want).enumerate() {
                assert!((g - w).abs() < 1e-4, "case {case} cand {c}: engine {g} vs candle {w}");
            }
        }
    }

    /// What the action head is for: two moves whose successors are the same
    /// state differ only in which object they act with. The successor
    /// policy cannot tell them apart; the action head learns which object's
    /// card is the right one.
    #[test]
    fn the_action_head_separates_moves_the_successors_cannot() {
        let mut rng = StdRng::seed_from_u64(6);
        let rows: Vec<DecisionRow> = (0..32)
            .map(|_| {
                let mut s = random_state(&mut rng, 12);
                let mut feats = [0.0f32; OBJ_FEATS];
                feats[0] = 0.5;
                // Two more objects (in the last group, the only one still
                // open): card 3 is the right one to act with.
                let base = s.len() as u16;
                s.push(NUM_GROUPS - 1, EncodedObject { card: 3, feats });
                s.push(NUM_GROUPS - 1, EncodedObject { card: 4, feats });
                let (good, bad) = (base, base + 1);
                let flip = rng.random_range(0..2) == 1;
                let refs = if flip { vec![vec![(0, bad)], vec![(0, good)]] } else { vec![vec![(0, good)], vec![(0, bad)]] };
                DecisionRow {
                    successors: vec![s.clone(), s.clone()],
                    chosen: usize::from(flip),
                    root: Some(s),
                    refs: Some(refs),
                    ..Default::default()
                }
            })
            .collect();
        let refs: Vec<&DecisionRow> = rows.iter().collect();
        let fit = |action: bool| {
            let cfg = NetConfig { policy: true, policy_kinds: true, policy_action: action, ..small_cfg() };
            let mut t = Trainer::new(&cfg, 1e-2).expect("trainer");
            for _ in 0..300 {
                t.train_policy_step(&refs).expect("step");
            }
            t.policy_top1(&refs).expect("top1")
        };
        let (with, without) = (fit(true), fit(false));
        assert!(with > 0.95, "with the action head: {with}");
        assert!(without < 0.7, "identical successors can't be told apart: {without}");
    }

    /// A root-only policy scores moves off the decision state alone, so the
    /// verb is what tells a card's cast from its cycle: both moves name the
    /// same object, and their successors here are noise (one pair of states
    /// for every row, in random order). The root-only head fits it; the
    /// successor policy can't.
    #[test]
    fn a_root_only_policy_tells_moves_apart_by_their_verb() {
        let (cast, cycle) = (12 + 2, 12 + 8);
        let mut rng = StdRng::seed_from_u64(8);
        let (a, b) = (random_state(&mut rng, 12), random_state(&mut rng, 12));
        let rows: Vec<DecisionRow> = (0..32)
            .map(|_| {
                let s = random_state(&mut rng, 12);
                let (a, b) = (a.clone(), b.clone());
                let o = 0u16;
                let flip = rng.random_range(0..2) == 1;
                // Always cycle; the list order flips.
                let refs = if flip { vec![vec![(cast, NO_OBJECT), (0, o)], vec![(cycle, NO_OBJECT), (0, o)]] } else { vec![vec![(cycle, NO_OBJECT), (0, o)], vec![(cast, NO_OBJECT), (0, o)]] };
                let succ = if rng.random_range(0..2) == 1 { vec![a, b] } else { vec![b, a] };
                DecisionRow { successors: succ, chosen: usize::from(flip), root: Some(s), refs: Some(refs), ..Default::default() }
            })
            .collect();
        let refs: Vec<&DecisionRow> = rows.iter().collect();
        let fit = |root_only: bool| {
            let cfg = NetConfig { policy: true, policy_kinds: true, policy_action: root_only, policy_root_only: root_only, ..small_cfg() };
            let mut t = Trainer::new(&cfg, 1e-2).expect("trainer");
            for _ in 0..300 {
                t.train_policy_step(&refs).expect("step");
            }
            t.policy_top1(&refs).expect("top1")
        };
        let (root, succ) = (fit(true), fit(false));
        assert!(root > 0.95, "root-only: {root}");
        assert!(succ < 0.8, "successor noise can't carry the verb: {succ}");
    }

    /// Only the kind table can learn this: the same two successors, kind 3
    /// always picks the first and kind 9 the second. A kind-free head is
    /// stuck at a coin flip on one of them; with the table both are fit.
    #[test]
    fn the_kind_table_separates_kinds_over_the_same_candidates() {
        let mut rng = StdRng::seed_from_u64(5);
        let (a, b) = (random_state(&mut rng, 12), random_state(&mut rng, 12));
        let row = |kind: u8, chosen: usize| DecisionRow { successors: vec![a.clone(), b.clone()], chosen, kind, ..Default::default() };
        let rows: Vec<DecisionRow> = (0..16).map(|i| if i % 2 == 0 { row(3, 0) } else { row(9, 1) }).collect();
        let refs: Vec<&DecisionRow> = rows.iter().collect();
        let fit = |kinds: bool| {
            let cfg = NetConfig { policy: true, policy_kinds: kinds, ..small_cfg() };
            let mut t = Trainer::new(&cfg, 1e-2).expect("trainer");
            let mut last = PolicyStats { loss: 0.0, top1: 0.0, n: 0, sv: 0.0 };
            for _ in 0..300 {
                last = t.train_policy_step(&refs).expect("step");
            }
            last
        };
        let with = fit(true);
        let without = fit(false);
        assert!(with.top1 > 0.99, "with the table: {with:?}");
        assert!(without.top1 < 0.75, "without it the two kinds collide: {without:?}");
        assert!(with.loss < 0.1 && without.loss > 0.6, "{with:?} vs {without:?}");
    }

    /// An earlier encoder generation's checkpoint loads zero-padded into
    /// the trainer and scores identically to the engine's padded model with
    /// the newer slots lit; `--use-best` hands the same file to both. Built
    /// by hand, since this build cannot export a narrower feature axis.
    #[test]
    fn legacy_checkpoints_load_zero_padded_in_the_trainer() {
        use crabomination_nn::{LEGACY_FEATS, to_safetensors};
        for (legacy_obj, legacy_global) in LEGACY_FEATS {
            let cfg = small_cfg();
            // Same shapes the trainer expects, minus the features that
            // generation never had.
            let (v, e, d) = (cfg.vocab, cfg.emb_dim, cfg.obj_hidden);
            let trunk_in = NUM_GROUPS * 2 * d + legacy_global;
            let t = |n: usize, k: u64| -> Vec<f32> {
                (0..n).map(|i| ((i as u64 * 2654435761 + k) % 97) as f32 / 97.0 - 0.5).collect()
            };
            let bytes = to_safetensors(&[
                ("emb.weight", vec![v, e], t(v * e, 1)),
                ("obj.weight", vec![d, e + legacy_obj], t(d * (e + legacy_obj), 2)),
                ("obj.bias", vec![d], t(d, 3)),
                ("trunk1.weight", vec![cfg.h1, trunk_in], t(cfg.h1 * trunk_in, 4)),
                ("trunk1.bias", vec![cfg.h1], t(cfg.h1, 5)),
                ("trunk2.weight", vec![cfg.h2, cfg.h1], t(cfg.h2 * cfg.h1, 6)),
                ("trunk2.bias", vec![cfg.h2], t(cfg.h2, 7)),
                ("head_win.weight", vec![1, cfg.h2], t(cfg.h2, 8)),
                ("head_win.bias", vec![1], vec![0.1]),
                ("head_life.weight", vec![1, cfg.h2], t(cfg.h2, 9)),
                ("head_life.bias", vec![1], vec![0.0]),
                ("head_len.weight", vec![1, cfg.h2], t(cfg.h2, 10)),
                ("head_len.bias", vec![1], vec![0.0]),
                ("head_aux.weight", vec![AUX_FEATS, cfg.h2], t(AUX_FEATS * cfg.h2, 11)),
                ("head_aux.bias", vec![AUX_FEATS], vec![0.0; AUX_FEATS]),
            ]);
            let path = std::env::temp_dir().join(format!(
                "crab_legacy_{legacy_obj}_{}.safetensors",
                std::process::id()
            ));
            std::fs::write(&path, &bytes).expect("write");
            let mut trainer = Trainer::new(&cfg, 1e-3).expect("trainer");
            trainer.load(&path).expect("legacy checkpoint loads into the trainer");
            let _ = std::fs::remove_file(&path);
            let net = PlayNet::load(&bytes).expect("engine loads it too");

            let mut rng = StdRng::seed_from_u64(legacy_obj as u64);
            for i in 0..6 {
                let mut s = random_state(&mut rng, cfg.vocab);
                // Light up exactly the slots this generation never saw.
                for gl in s.global.iter_mut().skip(legacy_global) {
                    *gl = 3.0;
                }
                for o in s.objects_mut() {
                    for f in o.feats.iter_mut().skip(legacy_obj) {
                        *f = 3.0;
                    }
                }
                let want = trainer.predict_win(&s).expect("candle win");
                let got = net.forward(&s);
                assert!(
                    (got - want).abs() < 1e-4,
                    "gen {legacy_obj} state {i}: engine {got} vs candle {want}"
                );
            }
        }
    }

    /// The vocabulary-axis twin of the test above: a short-vocab checkpoint
    /// padded in the trainer agrees with the engine's `pad_vocab`ed one.
    #[test]
    fn short_vocab_checkpoints_load_padded_in_the_trainer() {
        use crabomination_nn::to_safetensors;
        let cfg = NetConfig { opp: true, ..small_cfg() };
        // The file is four cards short of the live vocabulary.
        let (old_v, e, d) = (cfg.vocab - 4, cfg.emb_dim, cfg.obj_hidden);
        let trunk_in = NUM_GROUPS * 2 * d + GLOBAL_FEATS;
        let t = |n: usize, k: u64| -> Vec<f32> {
            (0..n).map(|i| ((i as u64 * 2654435761 + k) % 97) as f32 / 97.0 - 0.5).collect()
        };
        let bytes = to_safetensors(&[
            ("emb.weight", vec![old_v, e], t(old_v * e, 1)),
            ("obj.weight", vec![d, e + OBJ_FEATS], t(d * (e + OBJ_FEATS), 2)),
            ("obj.bias", vec![d], t(d, 3)),
            ("trunk1.weight", vec![cfg.h1, trunk_in], t(cfg.h1 * trunk_in, 4)),
            ("trunk1.bias", vec![cfg.h1], t(cfg.h1, 5)),
            ("trunk2.weight", vec![cfg.h2, cfg.h1], t(cfg.h2 * cfg.h1, 6)),
            ("trunk2.bias", vec![cfg.h2], t(cfg.h2, 7)),
            ("head_win.weight", vec![1, cfg.h2], t(cfg.h2, 8)),
            ("head_win.bias", vec![1], vec![0.1]),
            ("head_life.weight", vec![1, cfg.h2], t(cfg.h2, 9)),
            ("head_life.bias", vec![1], vec![0.0]),
            ("head_len.weight", vec![1, cfg.h2], t(cfg.h2, 10)),
            ("head_len.bias", vec![1], vec![0.0]),
            ("head_opp.weight", vec![old_v, cfg.h2], t(old_v * cfg.h2, 12)),
            ("head_opp.bias", vec![old_v], t(old_v, 13)),
        ]);
        let path = std::env::temp_dir()
            .join(format!("crab_shortvocab_{}.safetensors", std::process::id()));
        std::fs::write(&path, &bytes).expect("write");
        let mut trainer = Trainer::new(&cfg, 1e-3).expect("trainer");
        trainer.load(&path).expect("short-vocab checkpoint loads into the trainer");
        let _ = std::fs::remove_file(&path);
        let mut net = PlayNet::load(&bytes).expect("engine loads it too");
        assert_eq!(net.vocab_size(), old_v);
        net.pad_vocab(cfg.vocab).expect("post-freeze table pads");
        assert_eq!(net.vocab_size(), cfg.vocab);

        let mut rng = StdRng::seed_from_u64(97);
        for i in 0..6 {
            // Indices span the padded range: the cards the file never saw
            // must read as row 0 (unknown) on both sides, not as garbage.
            let s = random_state(&mut rng, cfg.vocab);
            let want = trainer.predict_win(&s).expect("candle win");
            let got = net.forward(&s);
            assert!((got - want).abs() < 1e-4, "state {i}: engine {got} vs candle {want}");
        }
    }

    /// With a separate policy head, `head_win.*` gets no gradient from the
    /// ranking loss — what breaks the round-33 trade (ranking bought at
    /// value AUC) and the round-36 coupling.
    #[test]
    fn policy_steps_do_not_touch_the_win_head() {
        let _guard = TRAIN_SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let cfg = small_policy_cfg();
        let mut trainer = Trainer::new(&cfg, 3e-3).expect("trainer");
        reseed_params(&trainer.varmap, &trainer.dev, 11);
        let mut rng = StdRng::seed_from_u64(43);

        let snapshot = |t: &Trainer, name: &str| -> Vec<f32> {
            let data = t.varmap.data().lock().unwrap();
            data.get(name).expect(name).as_tensor().flatten_all().unwrap().to_vec1().unwrap()
        };
        let win_before = snapshot(&trainer, "head_win.weight");
        let pol_before = snapshot(&trainer, "head_policy.weight");

        let rows: Vec<DecisionRow> = (0..8)
            .map(|_| DecisionRow {
                successors: (0..3).map(|_| random_state(&mut rng, cfg.vocab)).collect(),
                chosen: 1,
                values: None,
                values_are_logits: false,
                visits: None, ..Default::default()
            })
            .collect();
        let refs: Vec<&DecisionRow> = rows.iter().collect();
        for _ in 0..5 {
            trainer.train_policy_step(&refs).expect("policy step");
        }

        assert_eq!(
            win_before,
            snapshot(&trainer, "head_win.weight"),
            "policy gradients leaked into the win head"
        );
        assert_ne!(
            pol_before,
            snapshot(&trainer, "head_policy.weight"),
            "the policy head never trained"
        );
    }

    /// With the head present, the ranking is learned *by the head* — the
    /// separate-parameters twin of `policy_step_learns_to_rank_candidates`.
    #[test]
    fn policy_head_learns_to_rank_candidates() {
        let _guard = TRAIN_SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let cfg = small_policy_cfg();
        let mut trainer = Trainer::new(&cfg, 3e-3).expect("trainer");
        reseed_params(&trainer.varmap, &trainer.dev, 47);
        let mut rng = StdRng::seed_from_u64(47);

        let make = |rng: &mut StdRng| -> DecisionRow {
            let successors: Vec<EncodedState> =
                (0..3).map(|_| random_state(rng, cfg.vocab)).collect();
            let chosen = successors
                .iter()
                .enumerate()
                .max_by(|a, b| {
                    a.1.global[0].partial_cmp(&b.1.global[0]).unwrap_or(std::cmp::Ordering::Equal)
                })
                .map(|(i, _)| i)
                .unwrap_or(0);
            DecisionRow { successors, chosen, values: None, values_are_logits: false, visits: None, ..Default::default() }
        };
        let rows: Vec<DecisionRow> = (0..256).map(|_| make(&mut rng)).collect();
        let held: Vec<DecisionRow> = (0..128).map(|_| make(&mut rng)).collect();
        let refs: Vec<&DecisionRow> = held.iter().collect();

        let before = trainer.policy_top1(&refs).expect("before");
        for _ in 0..300 {
            let batch: Vec<&DecisionRow> =
                (0..32).map(|_| &rows[rng.random_range(0..rows.len())]).collect();
            trainer.train_policy_step(&batch).expect("policy step");
        }
        let after = trainer.policy_top1(&refs).expect("after");
        assert!(
            after > 0.60 && after > before + 0.20,
            "policy head failed to learn the ranking: {before} -> {after} (chance is 0.33)"
        );
    }

    /// Improved-policy logits are softmaxed as-is: a Gumbel row that
    /// overwhelmingly favours a non-played candidate yields, at any
    /// `--policy-temp`, the same target as a one-hot on that candidate.
    #[test]
    fn gumbel_logit_values_ignore_the_probability_temperature() {
        let _guard = TRAIN_SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let cfg = small_cfg();
        let mut rng = StdRng::seed_from_u64(53);
        let successors: Vec<EncodedState> =
            (0..3).map(|_| random_state(&mut rng, cfg.vocab)).collect();
        let mut t = Trainer::new(&cfg, 0.0).expect("trainer");
        reseed_params(&t.varmap, &t.dev, 11);

        let played_2 = DecisionRow {
            successors: successors.clone(),
            chosen: 2,
            values: None,
            values_are_logits: false,
            visits: None, ..Default::default()
        };
        let gumbel = DecisionRow {
            successors: successors.clone(),
            chosen: 0,
            values: Some(vec![0.0, 0.5, 20.0]),
            values_are_logits: true,
            visits: None, ..Default::default()
        };
        let l_onehot = t.train_policy_step_temp(&[&played_2], 0.1).expect("onehot").loss;
        let l_gumbel = t.train_policy_step_temp(&[&gumbel], 0.1).expect("gumbel").loss;
        assert!(
            (l_gumbel - l_onehot).abs() < 1e-3,
            "logit-scale values must not be re-tempered: {l_gumbel} vs {l_onehot}"
        );
    }

    /// The truncation regression (round 37): a set wider than
    /// `POLICY_MAX_CANDIDATES` with a late `chosen` trains on the tail
    /// window, and the values must be sliced by that same window, not
    /// `values[0..n]`.
    #[test]
    fn truncated_candidate_sets_keep_values_aligned() {
        let _guard = TRAIN_SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let cfg = small_cfg();
        let mut rng = StdRng::seed_from_u64(59);
        let wide: Vec<EncodedState> =
            (0..12).map(|_| random_state(&mut rng, cfg.vocab)).collect();
        let mut t = Trainer::new(&cfg, 0.0).expect("trainer");
        reseed_params(&t.varmap, &t.dev, 11);

        // 12 candidates, chosen = 11 → trained window [4..=11]; a sharp
        // favourite at absolute index 10. Aligned, the target is a one-hot
        // on it; the old bug (values[0..8]) points elsewhere and the losses
        // diverge.
        let mut values = vec![0.01f32; 12];
        values[10] = 0.99;
        let truncated = DecisionRow {
            successors: wide.clone(),
            chosen: 11,
            values: Some(values),
            values_are_logits: false,
            visits: None, ..Default::default()
        };
        // The reference: the same window handed over explicitly, no
        // truncation involved.
        let mut ref_values = vec![0.01f32; 8];
        ref_values[6] = 0.99; // absolute index 10 in the window [4..=11]
        let reference = DecisionRow {
            successors: wide[4..12].to_vec(),
            chosen: 7,
            values: Some(ref_values),
            values_are_logits: false,
            visits: None, ..Default::default()
        };
        let lt = t.train_policy_step_temp(&[&truncated], 0.01).expect("truncated").loss;
        let lr = t.train_policy_step_temp(&[&reference], 0.01).expect("reference").loss;
        assert!(
            (lt - lr).abs() < 1e-3,
            "truncated values misaligned with their successors: {lt} vs {lr}"
        );
    }

    /// Belief-head parity: the engine's `forward_opp_hand` reproduces the
    /// candle per-name probabilities the weighted redeal consumes.
    #[test]
    fn opp_head_matches_engine_inference() {
        let cfg = NetConfig { opp: true, ..small_cfg() };
        let trainer = Trainer::new(&cfg, 1e-3).expect("trainer");
        let path = std::env::temp_dir()
            .join(format!("crab_opp_parity_{}.safetensors", std::process::id()));
        trainer.save(&path).expect("save");
        let bytes = std::fs::read(&path).expect("read");
        let _ = std::fs::remove_file(&path);
        let net = PlayNet::load(&bytes).expect("engine loads opp export");
        assert!(net.has_opp_head(), "exported belief head must reach the engine");

        let mut rng = StdRng::seed_from_u64(71);
        for i in 0..6 {
            let s = random_state(&mut rng, cfg.vocab);
            let batch = make_state_batch(&[&s], trainer.device()).expect("batch");
            let want = trainer
                .model
                .forward_opp(&batch)
                .expect("candle opp")
                .expect("head present")
                .flatten_all()
                .expect("flat")
                .to_vec1::<f32>()
                .expect("vec");
            let got = net.forward_opp_hand(&s).expect("engine opp");
            assert_eq!(got.len(), want.len());
            for (j, (g, w)) in got.iter().zip(&want).enumerate() {
                assert!((g - w).abs() < 1e-4, "state {i} name {j}: engine {g} vs candle {w}");
            }
        }
    }

    /// The belief head learns presence from the recorded truth: after
    /// fitting rows whose opponent always holds card 3 and never card 5,
    /// the head separates the two.
    #[test]
    fn opp_head_learns_held_names() {
        let _guard = TRAIN_SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let cfg = NetConfig { opp: true, ..small_cfg() };
        let mut trainer = Trainer::new(&cfg, 3e-3).expect("trainer");
        reseed_params(&trainer.varmap, &trainer.dev, 73);
        let mut rng = StdRng::seed_from_u64(73);
        let rows: Vec<TrainRow> = (0..32)
            .map(|_| TrainRow {
                state: random_state(&mut rng, cfg.vocab),
                win: 1.0,
                life_diff: 0.0,
                game_len: 0.0,
                traj: 0,
                ply: 0,
                aux: [0.0; AUX_FEATS],
                opp_hand: vec![3, 3, 7],
            })
            .collect();
        let refs: Vec<&TrainRow> = rows.iter().collect();
        let mut last = LossParts { total: 0.0, win: 0.0, life: 0.0, len: 0.0, aux: 0.0, opp: 0.0 };
        for _ in 0..150 {
            last = trainer.train_step(&refs).expect("step");
        }
        assert!(last.opp > 0.0 && last.opp.is_finite());
        let s = &rows[0].state;
        let batch = make_state_batch(&[s], trainer.device()).expect("batch");
        let p = trainer
            .model
            .forward_opp(&batch)
            .expect("opp")
            .expect("head")
            .flatten_all()
            .expect("flat")
            .to_vec1::<f32>()
            .expect("vec");
        assert!(
            p[3] > 0.8 && p[7] > 0.8 && p[5] < 0.2,
            "held names must separate from unheld: p3 {} p7 {} p5 {}",
            p[3],
            p[7],
            p[5]
        );
    }

    /// The search-value regression pulls the win head toward the
    /// recorded arm rewards on the successor states — the direct check
    /// that the term reaches the right head with the right targets.
    #[test]
    fn search_value_term_pulls_win_head_toward_arm_rewards() {
        let _guard = TRAIN_SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let cfg = small_policy_cfg();
        let mut trainer = Trainer::new(&cfg, 3e-3).expect("trainer");
        reseed_params(&trainer.varmap, &trainer.dev, 11);
        let mut rng = StdRng::seed_from_u64(61);

        let rows: Vec<DecisionRow> = (0..16)
            .map(|_| {
                let successors: Vec<EncodedState> =
                    (0..3).map(|_| random_state(&mut rng, cfg.vocab)).collect();
                DecisionRow {
                    successors,
                    chosen: 0,
                    values: Some(vec![0.9, 0.5, 0.1]),
                    values_are_logits: false,
                    visits: Some(vec![20, 10, 5]), ..Default::default()
                }
            })
            .collect();
        let refs: Vec<&DecisionRow> = rows.iter().collect();

        let fit = |t: &Trainer| -> f32 {
            let mut acc = 0.0;
            let mut n = 0;
            for r in &rows {
                let states: Vec<&EncodedState> = r.successors.iter().collect();
                let p = t.predict_win_states(&states, 8).expect("predict");
                for (q, v) in p.iter().zip(r.values.as_ref().expect("values")) {
                    acc += (q - v).abs();
                    n += 1;
                }
            }
            acc / n as f32
        };
        let before = fit(&trainer);
        for _ in 0..200 {
            trainer.train_policy_step_full(&refs, 0.1, 1.0).expect("step");
        }
        let after = fit(&trainer);
        assert!(
            after < before * 0.5,
            "win head did not move toward the search values: {before} -> {after}"
        );
    }

    /// Weight 0 is the exact historical policy step, and Gumbel rows
    /// (logits, not win probabilities) never feed the regression.
    #[test]
    fn search_value_term_off_is_the_control_and_gumbel_rows_are_excluded() {
        let _guard = TRAIN_SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let cfg = small_cfg();
        let mut rng = StdRng::seed_from_u64(67);
        let mut t = Trainer::new(&cfg, 0.0).expect("trainer");
        reseed_params(&t.varmap, &t.dev, 11);

        let ucb1 = DecisionRow {
            successors: (0..3).map(|_| random_state(&mut rng, cfg.vocab)).collect(),
            chosen: 1,
            values: Some(vec![0.4, 0.6, 0.5]),
            values_are_logits: false,
            visits: Some(vec![8, 30, 12]), ..Default::default()
        };
        let gumbel = DecisionRow {
            values_are_logits: true,
            values: Some(vec![1.0, 4.0, -2.0]),
            ..ucb1.clone()
        };

        let plain = t.train_policy_step_temp(&[&ucb1], 0.1).expect("plain");
        let off = t.train_policy_step_full(&[&ucb1], 0.1, 0.0).expect("off");
        assert_eq!(plain.loss, off.loss, "weight 0 must be the historical step");
        assert_eq!(off.sv, 0.0);

        let on = t.train_policy_step_full(&[&ucb1], 0.1, 1.0).expect("on");
        assert!(on.sv > 0.0, "a UCB1 row with visits must feed the regression");
        let gm = t.train_policy_step_full(&[&gumbel], 0.1, 1.0).expect("gumbel");
        assert_eq!(gm.sv, 0.0, "gumbel rows must never feed the regression");
    }

    /// Transformer-stack parity: layer norms (eps must agree), FFNs,
    /// residual streams that go negative, plus the padded-vs-unpadded
    /// masking the attention test polices.
    #[test]
    fn transformer_blocks_match_engine_inference() {
        let cfg = NetConfig { blocks: 2, ..small_cfg() };
        let trainer = Trainer::new(&cfg, 1e-3).expect("trainer");
        let path = std::env::temp_dir()
            .join(format!("crab_tblock_parity_{}.safetensors", std::process::id()));
        trainer.save(&path).expect("save");
        let bytes = std::fs::read(&path).expect("read");
        let _ = std::fs::remove_file(&path);
        let net = PlayNet::load(&bytes).expect("engine loads transformer export");

        let mut rng = StdRng::seed_from_u64(29);
        for i in 0..8 {
            let s = random_state(&mut rng, cfg.vocab);
            let want = trainer.predict_win(&s).expect("candle forward");
            let got = net.forward(&s);
            assert!(
                (got - want).abs() < 1e-4,
                "state {i}: engine {got} vs candle {want}"
            );
        }
    }

    /// Every attention / transformer-block parameter must receive a nonzero
    /// gradient from the value loss. candle 0.11's `softmax_last_dim` and
    /// fused `layer_norm` are `no_bwd` ops whose outputs are detached, and
    /// the forward-only parity tests above could not see it: the shipped
    /// champion's `attn.q`/`attn.k` were bit-identical to the policy net's
    /// (same init, no gradient) and TableNet's ln1/ln2 sat at exactly 1/0
    /// at step 80k (2026-11-23 audit).
    #[test]
    fn attention_and_block_params_receive_gradients() {
        let mut rng = StdRng::seed_from_u64(31);
        for cfg in [small_attn_cfg(), NetConfig { blocks: 2, ..small_cfg() }] {
            let trainer = Trainer::new(&cfg, 1e-3).expect("trainer");
            let rows: Vec<TrainRow> = (0..8)
                .map(|i| TrainRow {
                    state: random_state(&mut rng, cfg.vocab),
                    win: (i % 2) as f32,
                    life_diff: 0.0,
                    game_len: 0.5,
                    traj: i,
                    ply: 0,
                    aux: [0.0; AUX_FEATS],
                    opp_hand: Vec::new(),
                })
                .collect();
            let refs: Vec<&TrainRow> = rows.iter().collect();
            let batch = make_batch(&refs, &trainer.dev).expect("batch");
            let (win, ..) = trainer.model.forward_train(&batch).expect("forward");
            let loss = candle_nn::loss::mse(&win, &batch.win).expect("loss");
            let grads = loss.backward().expect("backward");
            let data = trainer.varmap.data().lock().unwrap();
            let mut checked = 0;
            for (name, var) in data.iter() {
                if !(name.starts_with("attn.") || name.starts_with("tblocks.")) {
                    continue;
                }
                let g = grads
                    .get(var.as_tensor())
                    .unwrap_or_else(|| panic!("{name}: no gradient (detached op upstream?)"));
                let mag = g.abs().unwrap().sum_all().unwrap().to_scalar::<f32>().unwrap();
                assert!(mag > 0.0, "{name}: all-zero gradient");
                checked += 1;
            }
            assert!(checked >= 9, "expected the attention/block tensors, saw {checked}");
        }
    }

    /// The schedule's shape (1.0 at step 0, half-decayed at the midpoint,
    /// the 10 % floor from the horizon on, monotone) and that the factor
    /// reaches the optimizer.
    #[test]
    fn cosine_schedule_shape_and_application() {
        assert!((cosine_lr_factor(0, 1000) - 1.0).abs() < 1e-9);
        assert!((cosine_lr_factor(500, 1000) - 0.55).abs() < 1e-9);
        assert!((cosine_lr_factor(1000, 1000) - 0.1).abs() < 1e-9);
        assert!((cosine_lr_factor(5000, 1000) - 0.1).abs() < 1e-9);
        assert!((cosine_lr_factor(123, 0) - 1.0).abs() < 1e-9, "horizon 0 = schedule off");
        let mut prev = f64::MAX;
        for t in (0..=1000).step_by(50) {
            let f = cosine_lr_factor(t, 1000);
            assert!(f <= prev, "not monotone at t={t}");
            prev = f;
        }

        let mut tr = Trainer::new(&small_cfg(), 1e-3).expect("trainer");
        tr.set_lr_factor(cosine_lr_factor(500, 1000));
        assert!((tr.current_lr() - 5.5e-4).abs() < 1e-12, "factor must reach AdamW");
        let mut tm = Trainer::new_muon(&small_cfg(), MuonParams::default()).expect("muon");
        tm.set_lr_factor(0.5);
        assert!((tm.current_lr() - 0.5e-4).abs() < 1e-12, "factor must reach the muon hybrid");
    }

    /// Newton-Schulz keeps a diagonal matrix diagonal, so the diagonal is
    /// the singular values: inputs spanning 100:1 must come out near 1.
    #[test]
    fn newton_schulz_flattens_singular_values() {
        let dev = Device::Cpu;
        let svs = [5.0f32, 1.0, 0.2, 0.05];
        let mut m = vec![0.0f32; svs.len() * svs.len()];
        for (i, s) in svs.iter().enumerate() {
            m[i * svs.len() + i] = *s;
        }
        let g = Tensor::from_vec(m, (svs.len(), svs.len()), &dev).unwrap();
        let o = newton_schulz5(&g, 5).unwrap();
        let flat = o.flatten_all().unwrap().to_vec1::<f32>().unwrap();
        let out: Vec<f32> = (0..svs.len()).map(|i| flat[i * svs.len() + i]).collect();
        let (mn, mx) = out.iter().fold((f32::MAX, f32::MIN), |(a, b), v| (a.min(*v), b.max(*v)));
        assert!(
            mn > 0.3 && mx < 1.3 && mx / mn < 3.0,
            "singular values {out:?} not flattened (input ratio 100:1)"
        );
    }

    /// The routing is the optimizer's contract: hidden matrices to Muon,
    /// embeddings/heads/biases/norms to AdamW.
    #[test]
    fn muon_routes_hidden_matrices_only() {
        let cfg = NetConfig { attn: true, aux: true, ..small_cfg() };
        let t = Trainer::new_muon(&cfg, MuonParams::default()).expect("muon trainer");
        let routed = t.muon_routed();
        for want in ["obj.weight", "trunk1.weight", "trunk2.weight", "attn.q.weight", "attn.o.weight"] {
            assert!(routed.contains(&want), "{want} should be Muon-routed, got {routed:?}");
        }
        for banned in ["emb.weight", "head_win.weight", "head_aux.weight", "attn.group.weight", "obj.bias"] {
            assert!(!routed.contains(&banned), "{banned} must stay on AdamW");
        }
        // And the AdamW-only construction routes nothing.
        assert!(Trainer::new(&cfg, 1e-3).unwrap().muon_routed().is_empty());
    }

    /// Muon fits the same synthetic signal the AdamW test fits — the
    /// end-to-end proof the hybrid step actually descends.
    #[test]
    fn muon_learns_the_synthetic_signal() {
        let _guard = TRAIN_SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let cfg = small_cfg();
        let mut trainer = Trainer::new_muon(
            &cfg,
            MuonParams { lr: 0.02, momentum: 0.95, adamw_lr: 3e-3 },
        )
        .expect("muon trainer");
        reseed_params(&trainer.varmap, &trainer.dev, 11);
        let mut rng = StdRng::seed_from_u64(11);
        let rows: Vec<TrainRow> = (0..512)
            .map(|_| {
                let s = random_state(&mut rng, cfg.vocab);
                let win = if s.global[0] > s.global[1] { 1.0 } else { 0.0 };
                let life_diff = (s.global[0] - s.global[1]).clamp(-1.0, 1.0);
                TrainRow { state: s, win, life_diff, game_len: 0.5, traj: 0, ply: 0, aux: [0.0; AUX_FEATS], opp_hand: Vec::new() }
            })
            .collect();
        // Wider margins than the AdamW twin: candle's CPU matmul reduces in
        // nondeterministic order, and at 400 steps this config sat on the
        // pass/fail boundary. The claim is "descends and generalizes".
        let mut last = f32::MAX;
        for _ in 0..800 {
            let batch: Vec<&TrainRow> =
                (0..64).map(|_| &rows[rng.random_range(0..rows.len())]).collect();
            last = trainer.train_step(&batch).expect("step").total;
            if last < 0.02 {
                break;
            }
        }
        assert!(last < 0.10, "muon failed to fit: last loss {last}");
        // 400 fresh states and a 70 % bar: at n = 100 the old `>= 78` bar
        // failed 3 in 24 runs (and a full-workspace run on 2026-08-11). At
        // n = 400 the measured spread was 81.5-89.5 % over 20 runs, so 70 %
        // sits well below the worst run and 20 points above chance.
        let mut correct = 0;
        for _ in 0..400 {
            let s = random_state(&mut rng, cfg.vocab);
            let p = trainer.predict_win(&s).expect("predict");
            if (p > 0.5) == (s.global[0] > s.global[1]) {
                correct += 1;
            }
        }
        assert!(correct >= 280, "only {correct}/400 fresh states classified");
    }

    /// The batched evaluator is transparent: concurrent threads (small,
    /// flush-timeout and full batches interleaved) get exactly the engine's
    /// single-state forward numbers from the same weights.
    #[test]
    fn batch_eval_server_matches_engine_forward() {
        let cfg = NetConfig { blocks: 2, ..small_cfg() };
        let trainer = Trainer::new(&cfg, 1e-3).expect("trainer");
        let path = std::env::temp_dir()
            .join(format!("crab_batch_eval_{}.safetensors", std::process::id()));
        trainer.save(&path).expect("save");
        let bytes = std::fs::read(&path).expect("read");
        let net = PlayNet::load(&bytes).expect("engine loads export");
        let client = BatchEvalServer::start(&cfg, &path, 32, std::time::Duration::from_millis(2))
            .expect("server starts");
        let _ = std::fs::remove_file(&path);

        std::thread::scope(|s| {
            for t in 0..8u64 {
                let (client, net) = (&client, &net);
                s.spawn(move || {
                    let mut rng = StdRng::seed_from_u64(100 + t);
                    for i in 0..50 {
                        let st = random_state(&mut rng, cfg.vocab);
                        let want = net.forward(&st);
                        let got = crabomination_nn::NetEvaluator::eval(&**client, st);
                        assert!(
                            (got - want).abs() < 1e-4,
                            "thread {t} state {i}: batched {got} vs engine {want}"
                        );
                    }
                });
            }
        });
    }

    /// Distillation must differ from imitation: search values that rank a
    /// non-played candidate highly build the target, not the recorded pick.
    ///
    /// Asserted on the target, not on what a net converges to (that first
    /// version was flaky in the full suite): at a sharp temperature the
    /// target collapses onto the search's favourite, so comparing losses
    /// against known one-hots at lr 0 pins it down exactly.
    #[test]
    fn search_values_build_the_target_not_the_pick() {
        let _guard = TRAIN_SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let cfg = small_cfg();
        let mut rng = StdRng::seed_from_u64(17);
        let successors: Vec<EncodedState> =
            (0..3).map(|_| random_state(&mut rng, cfg.vocab)).collect();

        // lr 0: the net never moves, so every loss below is a pure
        // readout of the target against one fixed set of predictions.
        let mut t = Trainer::new(&cfg, 0.0).expect("trainer");
        reseed_params(&t.varmap, &t.dev, 11);
        let loss = |t: &mut Trainer, row: &DecisionRow, temp: f32| {
            t.train_policy_step_temp(&[row], temp).expect("step").loss
        };

        let played_0 = DecisionRow { successors: successors.clone(), chosen: 0, values: None, values_are_logits: false, visits: None, ..Default::default() };
        let played_2 = DecisionRow { successors: successors.clone(), chosen: 2, values: None, values_are_logits: false, visits: None, ..Default::default() };
        // The pilot played 0; the search rated 2 far higher.
        let distil = DecisionRow {
            successors: successors.clone(),
            chosen: 0,
            values: Some(vec![0.10, 0.15, 0.90]),
            values_are_logits: false,
            visits: None, ..Default::default()
        };

        let l0 = loss(&mut t, &played_0, 1.0);
        let l2 = loss(&mut t, &played_2, 1.0);
        let ld = loss(&mut t, &distil, 0.01);

        assert!(
            (ld - l2).abs() < 1e-3,
            "a sharp distilled target should match the search's favourite: {ld} vs {l2}"
        );
        assert!(
            (ld - l0).abs() > 1e-3,
            "the distilled target followed the recorded pick instead of the values: \
             {ld} vs {l0}"
        );
    }

    /// Temperature decides sharp pick vs soft ranking over small-spread
    /// win-probability values; it must change the target.
    #[test]
    fn temperature_controls_how_sharp_the_distilled_target_is() {
        let cfg = small_cfg();
        let mut rng = StdRng::seed_from_u64(23);
        let row = DecisionRow {
            successors: (0..3).map(|_| random_state(&mut rng, cfg.vocab)).collect(),
            chosen: 0,
            values: Some(vec![0.2, 0.3, 0.5]),
            values_are_logits: false,
            visits: None, ..Default::default()
        };
        let mut t = Trainer::new(&cfg, 0.0).expect("trainer");
        reseed_params(&t.varmap, &t.dev, 11);
        let sharp = t.train_policy_step_temp(&[&row], 0.05).expect("sharp").loss;
        let soft = t.train_policy_step_temp(&[&row], 5.0).expect("soft").loss;
        assert!(sharp.is_finite() && soft.is_finite());
        assert!(
            (sharp - soft).abs() > 1e-4,
            "temperature had no effect on the target: {sharp} vs {soft}"
        );
    }

    /// The policy loss must teach a ranking, not just go down (a net can
    /// lower it by sharpening a ranking it already had): top-1 against a
    /// synthetic rule must rise well clear of chance.
    #[test]
    fn policy_step_learns_to_rank_candidates() {
        let _guard = TRAIN_SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let cfg = small_cfg();
        let mut trainer = Trainer::new(&cfg, 3e-3).expect("trainer");
        reseed_params(&trainer.varmap, &trainer.dev, 31);
        let mut rng = StdRng::seed_from_u64(31);

        // The rule: prefer the successor with the larger global[0]. Each
        // decision offers three candidates, so chance is 1/3.
        let make = |rng: &mut StdRng| -> DecisionRow {
            let successors: Vec<EncodedState> =
                (0..3).map(|_| random_state(rng, cfg.vocab)).collect();
            let chosen = successors
                .iter()
                .enumerate()
                .max_by(|a, b| {
                    a.1.global[0].partial_cmp(&b.1.global[0]).unwrap_or(std::cmp::Ordering::Equal)
                })
                .map(|(i, _)| i)
                .unwrap_or(0);
            DecisionRow { successors, chosen, values: None, values_are_logits: false, visits: None, ..Default::default() }
        };
        let rows: Vec<DecisionRow> = (0..256).map(|_| make(&mut rng)).collect();
        let held: Vec<DecisionRow> = (0..128).map(|_| make(&mut rng)).collect();

        let refs: Vec<&DecisionRow> = held.iter().collect();
        let before = trainer.policy_top1(&refs).expect("before");

        for _ in 0..300 {
            let batch: Vec<&DecisionRow> =
                (0..32).map(|_| &rows[rng.random_range(0..rows.len())]).collect();
            trainer.train_policy_step(&batch).expect("policy step");
        }
        let after = trainer.policy_top1(&refs).expect("after");

        // Deliberately loose (a > 0.75 bar was flaky at 0.734): the claim
        // is that the ranking is learned, clear of 0.33 chance and a large
        // rise from the start.
        assert!(
            after > 0.60 && after > before + 0.20,
            "policy failed to learn the ranking: {before} -> {after} (chance is 0.33)"
        );
    }

    /// Ragged candidate counts share a batch without padding taking
    /// probability mass.
    #[test]
    fn padding_does_not_compete_for_probability_mass() {
        let cfg = small_cfg();
        let mut trainer = Trainer::new(&cfg, 0.0).expect("trainer");
        reseed_params(&trainer.varmap, &trainer.dev, 11);
        let mut rng = StdRng::seed_from_u64(3);
        let narrow = DecisionRow {
            successors: (0..2).map(|_| random_state(&mut rng, cfg.vocab)).collect(),
            chosen: 1,
            values: None,
            values_are_logits: false,
            visits: None, ..Default::default()
        };
        let wide = DecisionRow {
            successors: (0..5).map(|_| random_state(&mut rng, cfg.vocab)).collect(),
            chosen: 3,
            values: None,
            values_are_logits: false,
            visits: None, ..Default::default()
        };

        // Alone, the narrow decision is a 2-way softmax.
        let alone = trainer.train_policy_step(&[&narrow]).expect("alone").loss;
        // Batched with a wider one it is padded to 5 — and must score the
        // same, because the padding is masked out.
        let mixed = trainer.train_policy_step(&[&narrow, &wide]).expect("mixed");
        let narrow_again = trainer.train_policy_step(&[&narrow]).expect("again").loss;
        assert!(
            (alone - narrow_again).abs() < 1e-4,
            "lr 0 should make these identical: {alone} vs {narrow_again}"
        );
        assert_eq!(mixed.n, 2);
        assert!(mixed.loss.is_finite(), "masked padding produced a non-finite loss");
    }

    /// A decision with one candidate is not a decision; it must not
    /// contribute a (trivially satisfied) target that inflates top-1.
    #[test]
    fn degenerate_decisions_are_skipped() {
        let cfg = small_cfg();
        let mut trainer = Trainer::new(&cfg, 1e-3).expect("trainer");
        reseed_params(&trainer.varmap, &trainer.dev, 11);
        let mut rng = StdRng::seed_from_u64(5);
        let single = DecisionRow {
            successors: vec![random_state(&mut rng, cfg.vocab)],
            chosen: 0,
            values: None,
            values_are_logits: false,
            visits: None, ..Default::default()
        };
        let stats = trainer.train_policy_step(&[&single]).expect("step");
        assert_eq!(stats.n, 0, "a forced move is not a policy example");
        assert!(trainer.policy_top1(&[&single]).expect("top1").is_nan());
    }

    /// A file with only some attention tensors is a trainer/inference
    /// mismatch and must be an error, not a silent pooled-net fallback.
    #[test]
    fn partial_attention_tensors_are_rejected() {
        let (vocab, e, d, h1, h2) = (12usize, 4usize, 8usize, 32usize, 16usize);
        let trunk_in = NUM_GROUPS * 2 * d + GLOBAL_FEATS;
        let t = |n: usize| vec![0.01f32; n];
        let mut tensors: Vec<(&str, Vec<usize>, Vec<f32>)> = vec![
            ("emb.weight", vec![vocab, e], t(vocab * e)),
            ("obj.weight", vec![d, e + OBJ_FEATS], t(d * (e + OBJ_FEATS))),
            ("obj.bias", vec![d], t(d)),
            ("trunk1.weight", vec![h1, trunk_in], t(h1 * trunk_in)),
            ("trunk1.bias", vec![h1], t(h1)),
            ("trunk2.weight", vec![h2, h1], t(h2 * h1)),
            ("trunk2.bias", vec![h2], t(h2)),
            ("head_win.weight", vec![1, h2], t(h2)),
            ("head_win.bias", vec![1], t(1)),
        ];
        // Complete: loads as the pooled net.
        assert!(PlayNet::load(&crabomination_nn::to_safetensors(&tensors)).is_ok());

        // Add one lone attention tensor — neither architecture.
        tensors.push(("attn.q.weight", vec![d, d], t(d * d)));
        assert!(
            PlayNet::load(&crabomination_nn::to_safetensors(&tensors)).is_err(),
            "a half-present attention layer must not load as the pooled net"
        );

        // Same rule for the transformer stack: a group tag with no blocks
        // (or any other partial set) is a mismatch, not a fallback.
        tensors.pop();
        tensors.push(("tblocks.group.weight", vec![NUM_GROUPS, d], t(NUM_GROUPS * d)));
        assert!(
            PlayNet::load(&crabomination_nn::to_safetensors(&tensors)).is_err(),
            "a half-present transformer stack must not load as the pooled net"
        );
    }

    /// The closed form, checked against hand arithmetic (a plausible loss
    /// is easy to get subtly wrong).
    #[test]
    fn bce_matches_the_closed_form() {
        let dev = Device::Cpu;
        let p = Tensor::from_vec(vec![0.25f32, 0.9], (2, 1), &dev).expect("p");
        let t = Tensor::from_vec(vec![1.0f32, 0.0], (2, 1), &dev).expect("t");
        let got = binary_cross_entropy(&p, &t).expect("bce").to_scalar::<f32>().expect("scalar");
        let want = (-(0.25f32.ln()) - (1.0f32 - 0.9).ln()) / 2.0;
        assert!((got - want).abs() < 1e-5, "got {got}, want {want}");
    }

    /// At λ < 1 the target is a soft λ-return; BCE must be minimised at
    /// the target (a proper scoring rule).
    #[test]
    fn bce_on_a_soft_target_is_minimised_at_the_target() {
        let dev = Device::Cpu;
        let t = Tensor::from_vec(vec![0.7f32], (1, 1), &dev).expect("t");
        let at = |v: f32| {
            let p = Tensor::from_vec(vec![v], (1, 1), &dev).expect("p");
            binary_cross_entropy(&p, &t).expect("bce").to_scalar::<f32>().expect("s")
        };
        let exact = at(0.7);
        assert!(exact < at(0.6), "0.6 scored better than the target");
        assert!(exact < at(0.8), "0.8 scored better than the target");
    }

    /// Where the net is confidently wrong, BCE moves the prediction further
    /// than MSE in one step from identical weights (MSE's `p(1 − p)` factor
    /// vanishes in saturation).
    #[test]
    fn bce_updates_harder_than_mse_when_confidently_wrong() {
        let _guard = TRAIN_SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let cfg = small_cfg();
        let mut rng = StdRng::seed_from_u64(7);
        // One row, labelled the opposite of what an untrained net will
        // say once we have driven it to a confident opinion.
        let row = TrainRow {
            state: random_state(&mut rng, cfg.vocab),
            win: 1.0,
            life_diff: 0.0,
            game_len: 0.5,
            traj: 0,
            ply: 0,
            aux: [0.0; AUX_FEATS],
            opp_hand: Vec::new(),
        };
        // Drive both copies to the same confidently-wrong place by
        // fitting the opposite label hard, then measure one step back.
        let train_to_wrong = |bce: bool| -> (f32, f32) {
            let mut t = Trainer::new(&cfg, 5e-2).expect("trainer");
            // Identical weights are the whole measurement; without the
            // reseed the two copies reach different confidently-wrong points
            // and the comparison is a coin flip (see `reseed_params`).
            reseed_params(&t.varmap, &t.dev, 11);
            let wrong = TrainRow { win: 0.0, ..row.clone() };
            for _ in 0..300 {
                let b: Vec<&TrainRow> = vec![&wrong; 8];
                t.train_step(&b).expect("drive");
            }
            let before = t.predict_win(&row.state).expect("before");
            t.set_bce(bce);
            let b: Vec<&TrainRow> = vec![&row; 8];
            t.train_step(&b).expect("one step");
            let after = t.predict_win(&row.state).expect("after");
            (before, after)
        };
        let (mse_before, mse_after) = train_to_wrong(false);
        let (bce_before, bce_after) = train_to_wrong(true);
        assert!(
            mse_before < 0.1 && bce_before < 0.1,
            "the setup failed to reach a confident wrong opinion: {mse_before} / {bce_before}"
        );
        // If this fires, the drive is no longer deterministic and the
        // comparison below is meaningless.
        assert!(
            (mse_before - bce_before).abs() < 1e-6,
            "the two copies started from different weights: {mse_before} vs {bce_before}"
        );
        assert!(
            (bce_after - bce_before) > (mse_after - mse_before),
            "bce should move further from a saturated wrong prediction: \
             mse {mse_before}->{mse_after}, bce {bce_before}->{bce_after}"
        );
    }

    /// BCE learns the same synthetic signal the MSE path does.
    #[test]
    fn bce_learns_the_synthetic_signal() {
        let _guard = TRAIN_SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let cfg = small_cfg();
        let mut trainer = Trainer::new(&cfg, 3e-3).expect("trainer");
        trainer.set_bce(true);
        reseed_params(&trainer.varmap, &trainer.dev, 11);
        let mut rng = StdRng::seed_from_u64(11);
        let rows: Vec<TrainRow> = (0..512)
            .map(|_| {
                let s = random_state(&mut rng, cfg.vocab);
                let win = if s.global[0] > s.global[1] { 1.0 } else { 0.0 };
                TrainRow {
                    state: s,
                    win,
                    life_diff: 0.0,
                    game_len: 0.5,
                    traj: 0,
                    ply: 0,
                    aux: [0.0; AUX_FEATS],
                    opp_hand: Vec::new(),
                }
            })
            .collect();
        for _ in 0..400 {
            let batch: Vec<&TrainRow> =
                (0..64).map(|_| &rows[rng.random_range(0..rows.len())]).collect();
            trainer.train_step(&batch).expect("step");
        }
        let correct = rows
            .iter()
            .filter(|r| {
                let p = trainer.predict_win(&r.state).expect("predict");
                (p > 0.5) == (r.win > 0.5)
            })
            .count();
        assert!(correct * 10 >= rows.len() * 8, "only {correct}/{} correct", rows.len());
    }

    /// End-to-end learning sanity: a synthetic signal (life lead wins)
    /// must be learnable to well under coin-flip loss in a few hundred steps.
    #[test]
    fn learns_a_synthetic_signal() {
        let _guard = TRAIN_SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let cfg = small_cfg();
        let mut trainer = Trainer::new(&cfg, 3e-3).expect("trainer");
        reseed_params(&trainer.varmap, &trainer.dev, 11);
        let mut rng = StdRng::seed_from_u64(11);
        let rows: Vec<TrainRow> = (0..512)
            .map(|_| {
                let s = random_state(&mut rng, cfg.vocab);
                let win = if s.global[0] > s.global[1] { 1.0 } else { 0.0 };
                let life_diff = (s.global[0] - s.global[1]).clamp(-1.0, 1.0);
                TrainRow { state: s, win, life_diff, game_len: 0.5, traj: 0, ply: 0, aux: [0.0; AUX_FEATS], opp_hand: Vec::new() }
            })
            .collect();

        let first = {
            let batch: Vec<&TrainRow> = rows[..64].iter().collect();
            let mut t2 = Trainer::new(&cfg, 0.0).expect("probe trainer");
            // Same seed as `trainer`: `first` must be this net's untrained
            // loss, not a different draw's.
            reseed_params(&t2.varmap, &t2.dev, 11);
            t2.train_step(&batch).expect("loss probe").total
        };
        let mut last = f32::MAX;
        for step in 0..400 {
            let batch: Vec<&TrainRow> =
                (0..64).map(|_| &rows[rng.random_range(0..rows.len())]).collect();
            last = trainer.train_step(&batch).expect("step").total;
            if step % 100 == 0 && last < 0.02 {
                break;
            }
        }
        assert!(
            last < first * 0.5 && last < 0.08,
            "loss failed to fall: first {first}, last {last}"
        );

        // Generalizes to fresh states. 1000 samples, not 100: trained
        // accuracy was ~90.9 % (893-920 per 1000 over ten runs), and at 100
        // samples measurement noise alone failed the old `>= 85` bar about
        // one run in eight. At 1000 the floor is ~7 sigma out.
        let mut correct = 0;
        for _ in 0..1000 {
            let s = random_state(&mut rng, cfg.vocab);
            let p = trainer.predict_win(&s).expect("predict");
            if (p > 0.5) == (s.global[0] > s.global[1]) {
                correct += 1;
            }
        }
        assert!(correct >= 850, "only {correct}/1000 fresh states classified");
    }

    /// The aux head fits its targets, and its tensors are invisible to
    /// the engine: an aux-trained export loads as a plain value net and
    /// produces identical win probabilities.
    #[test]
    fn aux_head_trains_and_the_engine_ignores_it() {
        let cfg = NetConfig { aux: true, ..small_cfg() };
        let mut trainer = Trainer::new(&cfg, 1e-3).expect("trainer");
        reseed_params(&trainer.varmap, &trainer.dev, 11);
        let mut rng = StdRng::seed_from_u64(3);
        let rows: Vec<TrainRow> = (0..8)
            .map(|_| TrainRow {
                state: random_state(&mut rng, cfg.vocab),
                win: 1.0,
                life_diff: 0.0,
                game_len: 0.0,
                traj: 0,
                ply: 0,
                aux: [0.25, -0.5, 0.1, 0.6],
                opp_hand: Vec::new(),
            })
            .collect();
        let refs: Vec<&TrainRow> = rows.iter().collect();
        let loss = trainer.train_step(&refs).expect("step");
        assert!(loss.aux > 0.0 && loss.aux.is_finite(), "aux mse {}", loss.aux);

        let path =
            std::env::temp_dir().join(format!("crab_aux_{}.safetensors", std::process::id()));
        trainer.save(&path).expect("save");
        let net = PlayNet::load(&std::fs::read(&path).expect("read"))
            .expect("engine loads an aux-trained export");
        let _ = std::fs::remove_file(&path);
        let s = random_state(&mut rng, cfg.vocab);
        let want = trainer.predict_win(&s).expect("candle forward");
        let got = net.forward(&s);
        assert!((got - want).abs() < 1e-4, "engine {got} vs candle {want}");
    }

    fn random_deck_row<R: Rng>(rng: &mut R, vocab: usize) -> DeckRow {
        let cards = (0..40).map(|_| rng.random_range(0..vocab as u16)).collect();
        let mut feats = [0.0f32; crabomination_nn::DECK_FEATS];
        for f in feats.iter_mut() {
            *f = rng.random_range(0.0..1.0);
        }
        DeckRow { cards, feats, win: 0.0 }
    }

    /// Deck-net parity: candle export loads into the engine DeckNet and
    /// the two agree on random decklists.
    #[test]
    fn deck_export_matches_engine_inference() {
        let cfg = DeckNetConfig { vocab: 20, emb_dim: 8, h1: 32, h2: 16 };
        let trainer = DeckTrainer::new(&cfg, 1e-3).expect("deck trainer");
        let path =
            std::env::temp_dir().join(format!("crab_deck_parity_{}.safetensors", std::process::id()));
        trainer.save(&path).expect("save");
        let bytes = std::fs::read(&path).expect("read");
        let _ = std::fs::remove_file(&path);
        let net = crabomination_nn::DeckNet::load(&bytes).expect("engine loads deck export");

        let mut rng = StdRng::seed_from_u64(23);
        for i in 0..8 {
            let row = random_deck_row(&mut rng, cfg.vocab);
            let want = trainer.predict(&row).expect("candle forward");
            let got = net.forward(&row.cards, &row.feats);
            assert!((got - want).abs() < 1e-4, "deck {i}: engine {got} vs candle {want}");
        }
    }

    /// Embedding transfer moves the deck net's table into the play net
    /// row for row, and touches nothing else.
    #[test]
    fn deck_net_embeddings_transfer_into_the_play_net() {
        let (vocab, emb_dim) = (20, 8);
        let deck = DeckTrainer::new(&DeckNetConfig { vocab, emb_dim, h1: 32, h2: 16 }, 1e-3)
            .expect("deck trainer");
        let path = std::env::temp_dir()
            .join(format!("crab_seed_emb_{}.safetensors", std::process::id()));
        deck.save(&path).expect("save deck net");

        let cfg =
            NetConfig {
                vocab,
                emb_dim,
                obj_hidden: 16,
                h1: 32,
                h2: 16,
                attn: false,
                aux: false,
                blocks: 0,
                policy: false,
                policy_kinds: false,
                policy_action: false,
                policy_root_only: false,
                opp: false,
            };
        let mut play = Trainer::new(&cfg, 1e-3).expect("play trainer");
        let before = {
            let d = play.varmap.data().lock().unwrap();
            d.get("trunk1.weight").unwrap().as_tensor().flatten_all().unwrap().to_vec1::<f32>().unwrap()
        };
        play.seed_embeddings_from_deck_net(&path).expect("seed");

        let want = {
            let d = deck.varmap.data().lock().unwrap();
            d.get("emb.weight").unwrap().as_tensor().flatten_all().unwrap().to_vec1::<f32>().unwrap()
        };
        let got = {
            let d = play.varmap.data().lock().unwrap();
            d.get("emb.weight").unwrap().as_tensor().flatten_all().unwrap().to_vec1::<f32>().unwrap()
        };
        assert_eq!(got.len(), vocab * emb_dim);
        for (i, (a, b)) in got.iter().zip(&want).enumerate() {
            assert!((a - b).abs() < 1e-6, "row-major slot {i}: {a} != {b}");
        }
        let after = {
            let d = play.varmap.data().lock().unwrap();
            d.get("trunk1.weight").unwrap().as_tensor().flatten_all().unwrap().to_vec1::<f32>().unwrap()
        };
        assert_eq!(before, after, "seeding must not disturb the rest of the net");

        // A vocabulary that has moved under one of the two nets would
        // scramble card identity silently; it has to be an error.
        let wrong = NetConfig { vocab: vocab + 1, ..cfg };
        let mut mismatched = Trainer::new(&wrong, 1e-3).expect("play trainer");
        assert!(mismatched.seed_embeddings_from_deck_net(&path).is_err());
        let _ = std::fs::remove_file(&path);
    }

    /// The deck net learns a synthetic build rule (low curve wins).
    #[test]
    fn deck_net_learns_a_synthetic_signal() {
        let _guard = TRAIN_SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let cfg = DeckNetConfig { vocab: 20, emb_dim: 8, h1: 32, h2: 16 };
        let mut trainer = DeckTrainer::new(&cfg, 3e-3).expect("deck trainer");
        reseed_params(&trainer.varmap, &trainer.dev, 29);
        let mut rng = StdRng::seed_from_u64(29);
        let rows: Vec<DeckRow> = (0..512)
            .map(|_| {
                let mut r = random_deck_row(&mut rng, cfg.vocab);
                r.win = if r.feats[0] + r.feats[1] > r.feats[5] + r.feats[6] { 1.0 } else { 0.0 };
                r
            })
            .collect();
        let mut last = f32::MAX;
        for _ in 0..400 {
            let batch: Vec<&DeckRow> =
                (0..64).map(|_| &rows[rng.random_range(0..rows.len())]).collect();
            last = trainer.train_step(&batch).expect("step");
        }
        assert!(last < 0.08, "deck loss failed to fall: {last}");
        let mut correct = 0;
        for _ in 0..100 {
            let mut r = random_deck_row(&mut rng, cfg.vocab);
            r.win = if r.feats[0] + r.feats[1] > r.feats[5] + r.feats[6] { 1.0 } else { 0.0 };
            let p = trainer.predict(&r).expect("predict");
            if (p > 0.5) == (r.win > 0.5) {
                correct += 1;
            }
        }
        assert!(correct >= 85, "only {correct}/100 fresh decks classified");
    }

    /// A resume under `--reset-unseen` keeps what was trained: the rows of a
    /// loaded file that aren't its unknown row were seen, and saved as they are
    /// before a single step.
    #[test]
    fn a_resumed_reset_unseen_run_keeps_its_trained_rows() {
        let cfg = small_cfg();
        let dir = std::env::temp_dir().join(format!("crab-seen-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (first, second) = (dir.join("first.safetensors"), dir.join("second.safetensors"));
        let table = |path: &std::path::Path| -> Vec<Vec<f32>> {
            candle_core::safetensors::load(path, &Device::Cpu).unwrap()["emb.weight"].to_vec2().unwrap()
        };
        let mut t = Trainer::new(&cfg, 1e-3).unwrap();
        t.track_seen_cards(cfg.vocab);
        t.seen_cards.as_mut().unwrap()[5] = true;
        t.save(&first).unwrap();
        let mut t = Trainer::new(&cfg, 1e-3).unwrap();
        t.track_seen_cards(cfg.vocab);
        t.load(&first).unwrap();
        t.save(&second).unwrap();
        assert_ne!(table(&first)[5], table(&first)[0]);
        assert_eq!(table(&first), table(&second));
        assert_eq!(t.seen_cards.as_ref().unwrap().iter().filter(|s| **s).count(), 1);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_diverged_nets_weights_are_told_apart() {
        let t = Trainer::new(&small_cfg(), 1e-3).unwrap();
        assert!(t.weights_finite().unwrap());
        let vars = t.varmap.all_vars();
        vars[0].set(&vars[0].as_tensor().affine(f64::NAN, 0.0).unwrap()).unwrap();
        assert!(!t.weights_finite().unwrap());
    }

    #[test]
    fn window_evicts_oldest_and_respects_cap() {
        let mut w = SampleWindow::new(3);
        for i in 0..5 {
            let mut row = TrainRow {
                state: EncodedState::default(),
                win: i as f32,
                life_diff: 0.0,
                game_len: 0.0,
                traj: 0,
                ply: i as u16,
                aux: [0.0; AUX_FEATS],
                opp_hand: Vec::new(),
            };
            row.state.global[0] = i as f32;
            w.push(row);
        }
        assert_eq!(w.len(), 3);
        let mut rng = StdRng::seed_from_u64(1);
        assert!(w.sample(10, &mut rng).iter().all(|r| r.win >= 2.0));
        w.set_cap(1);
        assert_eq!(w.len(), 1);
        assert_eq!(w.targets().len(), 1, "targets must track evictions");
    }

    fn traj_row(traj: u32, ply: u16, win: f32) -> TrainRow {
        TrainRow {
            state: EncodedState::default(),
            win,
            life_diff: 0.0,
            game_len: 0.0,
            traj,
            ply,
            aux: [0.0; AUX_FEATS],
            opp_hand: Vec::new(),
        }
    }

    /// lambda = 1 is pure Monte Carlo: every row keeps the game result,
    /// whatever the net thinks (the pre-λ control, must stay bit-reachable).
    #[test]
    fn lambda_one_is_the_monte_carlo_target() {
        let mut w = SampleWindow::new(16);
        for ply in 0..4 {
            w.push(traj_row(7, ply, 1.0));
        }
        // A net that is confidently wrong at every step.
        w.relabel_lambda(1.0, |rows| vec![0.0; rows.len()]);
        assert!(w.targets().iter().all(|&t| t == 1.0), "{:?}", w.targets());
    }

    /// lambda = 0 is one-step TD: each row takes the net's estimate of the
    /// *next* state, and only the terminal row keeps the result.
    #[test]
    fn lambda_zero_is_one_step_bootstrapping() {
        let mut w = SampleWindow::new(16);
        for ply in 0..4 {
            w.push(traj_row(7, ply, 1.0));
        }
        // V(s_t) = 0.25 * t, so row t should take 0.25 * (t + 1).
        w.relabel_lambda(0.0, |rows| rows.iter().map(|r| 0.25 * r.ply as f32).collect());
        let got: Vec<f32> = w.targets().iter().copied().collect();
        assert!((got[0] - 0.25).abs() < 1e-6, "{got:?}");
        assert!((got[1] - 0.50).abs() < 1e-6, "{got:?}");
        assert!((got[2] - 0.75).abs() < 1e-6, "{got:?}");
        assert!((got[3] - 1.00).abs() < 1e-6, "terminal keeps the result: {got:?}");
    }

    /// `selfplay_train`'s checkpoint scores the (never relabelled) holdout
    /// with [`lambda_targets`], which must match the window's relabel pass.
    /// x28: with `alpha = 1` a teacher pass fits the teacher's own value of
    /// each row (distillation); with `alpha = 0` it is the λ-return through
    /// the bootstrap, as the plain relabel. Hardness rows are drawn more often.
    #[test]
    fn teacher_relabel_distills_and_weights_hard_rows() {
        let rows: Vec<TrainRow> = (0..2).flat_map(|t| (0..5).map(move |ply| traj_row(t, ply, 1.0))).collect();
        let fill = |w: &std::sync::Mutex<SampleWindow>| {
            for r in &rows {
                w.lock().unwrap().push(r.clone());
            }
        };
        let teach = |rs: &[&TrainRow]| -> Vec<(f32, f32, f32)> {
            rs.iter().map(|r| (0.1 * r.ply as f32, 0.2, if r.traj == 0 { 1.0 } else { 0.0 })).collect()
        };
        let w = std::sync::Mutex::new(SampleWindow::new(64));
        fill(&w);
        SampleWindow::relabel_teacher_new_rows_chunked(&w, 0.7, 1.0, 3, teach);
        assert!(w.lock().unwrap().targets().iter().all(|&t| (t - 0.2).abs() < 1e-6));

        let w0 = std::sync::Mutex::new(SampleWindow::new(64));
        fill(&w0);
        SampleWindow::relabel_teacher_new_rows_chunked(&w0, 0.7, 0.0, 3, teach);
        let refs: Vec<&TrainRow> = rows.iter().collect();
        let preds: Vec<f32> = rows.iter().map(|r| 0.1 * r.ply as f32).collect();
        let direct = lambda_targets(&refs, &preds, 0.7);
        assert_eq!(w0.lock().unwrap().targets().iter().copied().collect::<Vec<_>>(), direct);

        let g = w.lock().unwrap();
        let mut rng = <rand::rngs::StdRng as rand::SeedableRng>::seed_from_u64(7);
        let draws = g.sample_weighted_with_targets(0, 4000, 2.0, &mut rng);
        let hard = draws.iter().filter(|(r, _)| r.traj == 0).count() as f64 / 4000.0;
        // Hardness 1 vs 0 at mean 0.5: weights 1 + 2·2 = 5 vs 1, so 5/6.
        assert!((hard - 5.0 / 6.0).abs() < 0.03, "{hard}");
    }

    /// The teacher thread's split (`teach_new_rows_chunked`, then the
    /// student-only `relabel_taught_new_rows_chunked`) writes the targets and
    /// hardness the inline teacher relabel does, including when a game lands
    /// between the teaching and the relabel (that game waits for the next
    /// teaching pass) and across an eviction.
    #[test]
    fn a_taught_relabel_matches_the_inline_teacher_relabel() {
        let rows: Vec<TrainRow> =
            (0..4).flat_map(|t| (0..5).map(move |ply| traj_row(t, ply, (t % 2) as f32))).collect();
        let mean = |r: &TrainRow| 0.05 * r.ply as f32 + 0.1 * r.traj as f32;
        let sd = |r: &TrainRow| 0.1 + 0.01 * r.ply as f32;
        let value = |rs: &[&TrainRow]| -> Vec<f32> { rs.iter().map(|r| 0.9 - 0.1 * r.ply as f32).collect() };
        let inline = |rs: &[&TrainRow]| -> Vec<(f32, f32, f32)> { rs.iter().map(|r| (value(&[r])[0], mean(r), sd(r))).collect() };
        let teach = |rs: &[&TrainRow]| -> Vec<(f32, f32)> { rs.iter().map(|r| (mean(r), sd(r))).collect() };
        for alpha in [0.0f32, 0.4, 1.0] {
            let (a, b) = (std::sync::Mutex::new(SampleWindow::new(15)), std::sync::Mutex::new(SampleWindow::new(15)));
            let push = |w: &std::sync::Mutex<SampleWindow>, t: std::ops::Range<usize>| {
                for r in &rows[t] {
                    w.lock().unwrap().push(r.clone());
                }
            };
            push(&a, 0..10);
            SampleWindow::relabel_teacher_new_rows_chunked(&a, 0.7, alpha, 3, inline);
            push(&a, 10..20);
            SampleWindow::relabel_teacher_new_rows_chunked(&a, 0.7, alpha, 3, inline);

            push(&b, 0..10);
            assert_eq!(SampleWindow::teach_new_rows_chunked(&b, 3, teach), 10);
            push(&b, 10..15);
            SampleWindow::relabel_taught_new_rows_chunked(&b, 0, 0.7, alpha, 4, value);
            assert_eq!(b.lock().unwrap().untaught(), 5);
            push(&b, 15..20); // evicts the first game
            SampleWindow::teach_new_rows_chunked(&b, 3, teach);
            SampleWindow::relabel_taught_new_rows_chunked(&b, 0, 0.7, alpha, 4, value);

            let (a, b) = (a.lock().unwrap(), b.lock().unwrap());
            assert_eq!(a.targets(), b.targets(), "alpha {alpha}");
            assert_eq!(a.labels[0].hardness, b.labels[0].hardness, "alpha {alpha}");
            assert_eq!((a.labels[0].relabel_mark, b.untaught()), (b.labels[0].relabel_mark, 0));
        }
    }

    /// x58: members sharing one window get exactly what each would get alone:
    /// labels, hardness, marks and weighted draws, whatever order the members
    /// relabel in, with the teachers reading each row once, across eviction.
    #[test]
    fn members_of_a_shared_window_match_windows_of_their_own() {
        let rows: Vec<TrainRow> =
            (0..6).flat_map(|t| (0..5).map(move |ply| traj_row(t, ply, (t % 2) as f32))).collect();
        let read = std::cell::Cell::new(0usize);
        let teach = |rs: &[&TrainRow]| -> Vec<(f32, f32)> {
            read.set(read.get() + rs.len());
            rs.iter().map(|r| (0.5, 0.1 + 0.02 * r.ply as f32 + 0.05 * r.traj as f32)).collect()
        };
        // Each member's bootstrap is its own net.
        let value = |m: usize| move |rs: &[&TrainRow]| -> Vec<f32> { rs.iter().map(|r| (0.2 * m as f32 + 0.07 * r.ply as f32).min(1.0)).collect() };
        const MEMBERS: usize = 3;
        let shared = std::sync::Mutex::new(SampleWindow::with_members(20, MEMBERS));
        let alone: Vec<_> = (0..MEMBERS).map(|_| std::sync::Mutex::new(SampleWindow::new(20))).collect();
        // Rounds of two games; in round `r` the members relabel in a rotated
        // order, and member 2 skips the middle round.
        for (r, game_rows) in rows.chunks(10).enumerate() {
            for row in game_rows {
                shared.lock().unwrap().push(row.clone());
                alone.iter().for_each(|w| w.lock().unwrap().push(row.clone()));
            }
            read.set(0);
            SampleWindow::teach_new_rows_chunked(&shared, 4, teach);
            assert_eq!(read.get(), 10, "the teachers read each row once for all members");
            for w in &alone {
                SampleWindow::teach_new_rows_chunked(w, 4, teach);
            }
            for k in 0..MEMBERS {
                let m = (k + r) % MEMBERS;
                if m == 2 && r == 1 {
                    continue;
                }
                SampleWindow::relabel_taught_new_rows_chunked(&shared, m, 0.7, 0.0, 3, value(m));
                SampleWindow::relabel_taught_new_rows_chunked(&alone[m], 0, 0.7, 0.0, 3, value(m));
            }
        }
        let s = shared.lock().unwrap();
        for (m, w) in alone.iter().enumerate() {
            let w = w.lock().unwrap();
            let (a, b) = (&s.labels[m], &w.labels[0]);
            assert_eq!((&a.targets, &a.hardness), (&b.targets, &b.hardness), "member {m}");
            assert_eq!((a.relabel_mark, a.hardness_mean), (b.relabel_mark, b.hardness_mean), "member {m}");
            let draw = |w: &SampleWindow, m: usize| -> Vec<(u32, u16, f32)> {
                let mut rng = StdRng::seed_from_u64(5);
                w.sample_weighted_with_targets(m, 200, 2.0, &mut rng).iter().map(|(r, t)| (r.traj, r.ply, *t)).collect()
            };
            assert_eq!(draw(&s, m), draw(&w, 0), "member {m}");
        }
        assert_ne!(s.labels[0].targets, s.labels[1].targets, "each member bootstraps through its own net");
    }

    /// x59 (2026-12-22): two rows pushed for each one the teachers score. The
    /// actors must wait (`teacher_behind`), or no surviving row is ever
    /// labelled and the samplers fall back to raw results.
    #[test]
    fn actors_that_wait_for_a_slow_teacher_keep_the_window_labelled() {
        let least_labelled = |wait: bool| {
            let w = std::sync::Mutex::new(SampleWindow::new(400));
            let game = std::cell::Cell::new(0u32);
            let play = |games: usize| {
                for _ in 0..games {
                    let mut w = w.lock().unwrap();
                    if wait && w.teacher_behind() {
                        return;
                    }
                    let t = game.replace(game.get() + 1);
                    (0..5).for_each(|ply| w.push(traj_row(t, ply, (t % 2) as f32)));
                }
            };
            play(80);
            (0..12)
                .map(|_| {
                    SampleWindow::teach_new_rows_chunked(&w, 50, |rows| {
                        play(2 * rows.len() / 5);
                        vec![(0.5, 0.1); rows.len()]
                    });
                    SampleWindow::relabel_taught_new_rows_chunked(&w, 0, 0.7, 0.0, 50, |rows| vec![0.5; rows.len()]);
                    w.lock().unwrap().labelled(0)
                })
                .min()
                .unwrap()
        };
        assert_eq!(least_labelled(false), 0, "the fault this guards against");
        assert!(least_labelled(true) >= 50);
    }

    #[test]
    fn lambda_targets_matches_what_the_window_relabels_to() {
        for lambda in [0.0f32, 0.3, 0.7, 1.0] {
            let rows: Vec<TrainRow> = (0..4)
                .flat_map(|t| (0..5).map(move |ply| traj_row(t, ply, (t % 2) as f32)))
                .collect();
            let preds: Vec<f32> = rows.iter().map(|r| 0.1 * r.ply as f32).collect();

            let mut w = SampleWindow::new(64);
            for r in &rows {
                w.push(r.clone());
            }
            let by_ply = |rs: &[&TrainRow]| rs.iter().map(|r| 0.1 * r.ply as f32).collect();
            w.relabel_lambda(lambda, by_ply);

            let refs: Vec<&TrainRow> = rows.iter().collect();
            let direct = lambda_targets(&refs, &preds, lambda);
            let via_window: Vec<f32> = w.targets().iter().copied().collect();
            assert_eq!(direct, via_window, "lambda {lambda}");
        }
    }

    /// At λ = 1 the λ-target *is* the game result, so the checkpoint's
    /// `train_tgt` and `train_raw` must coincide — the property that makes
    /// their difference readable as bootstrap divergence at λ < 1.
    #[test]
    fn lambda_one_collapses_the_two_diagnostic_labels() {
        let rows: Vec<TrainRow> = (0..6).map(|ply| traj_row(3, ply, 1.0)).collect();
        let refs: Vec<&TrainRow> = rows.iter().collect();
        // A net that is confidently wrong everywhere: if the targets were
        // bootstrapped at all, they would move off the result.
        let preds = vec![0.0f32; rows.len()];
        let tgt = lambda_targets(&refs, &preds, 1.0);
        assert!(tgt.iter().zip(&refs).all(|(t, r)| *t == r.win), "{tgt:?}");
    }

    /// The window sampler the diagnostic uses pairs each row with *its own*
    /// stored target — an off-by-one here would silently report a different
    /// row's target and make the gap meaningless.
    #[test]
    fn sampled_pairs_carry_their_own_targets() {
        let mut w = SampleWindow::new(16);
        for ply in 0..8 {
            w.push(traj_row(2, ply, 1.0));
        }
        // Distinct target per row, so a mismatched pairing cannot pass.
        w.relabel_lambda(0.0, |rows| rows.iter().map(|r| 0.1 * r.ply as f32).collect());
        let mut rng = StdRng::seed_from_u64(11);
        for (row, target) in w.sample_pairs_owned(0, 64, &mut rng) {
            let i = w.targets().iter().count() - w.len() + row.ply as usize;
            assert_eq!(target, w.targets()[i], "ply {}", row.ply);
        }
    }

    /// The incremental pass predicts and relabels only rows pushed since
    /// the last pass; earlier rows keep the targets they already have.
    /// The chunked pass (lock per chunk) writes the one-lock pass's targets
    /// when nothing is evicted, chunk boundaries cutting trajectories
    /// included, and advances the mark the same way.
    #[test]
    fn chunked_relabel_matches_the_one_lock_pass() {
        let fill = |w: &mut SampleWindow| {
            for t in 0..5u32 {
                for ply in 0..7u16 {
                    w.push(traj_row(t, ply, (t % 2) as f32));
                }
            }
        };
        let value = |rows: &[&TrainRow]| rows.iter().map(|r| 0.1 + 0.01 * r.ply as f32 + 0.05 * r.traj as f32).collect::<Vec<f32>>();
        let mut one = SampleWindow::new(64);
        fill(&mut one);
        one.relabel_lambda_new_rows(0.7, value);
        let mut w = SampleWindow::new(64);
        fill(&mut w);
        let chunked = std::sync::Mutex::new(w);
        SampleWindow::relabel_lambda_new_rows_chunked(&chunked, 0, 0.7, 4, value);
        let w = chunked.into_inner().unwrap();
        let (a, b): (Vec<f32>, Vec<f32>) = (one.targets().iter().copied().collect(), w.targets().iter().copied().collect());
        assert_eq!(a, b);
        assert_eq!(one.labels[0].relabel_mark, w.labels[0].relabel_mark);
    }

    #[test]
    fn incremental_relabel_touches_only_rows_pushed_since_the_last_pass() {
        let mut w = SampleWindow::new(16);
        for ply in 0..3 {
            w.push(traj_row(1, ply, 1.0));
        }
        w.relabel_lambda(0.0, |rows| vec![0.5; rows.len()]);
        let before: Vec<f32> = w.targets().iter().copied().collect();

        for ply in 0..3 {
            w.push(traj_row(2, ply, 0.0));
        }
        // A value function that would move trajectory 1 if consulted —
        // seeing it untouched proves the pass never looked at it.
        let seen = std::cell::Cell::new(0usize);
        w.relabel_lambda_new_rows(0.0, |rows| {
            seen.set(rows.len());
            vec![0.9; rows.len()]
        });
        assert_eq!(seen.get(), 3, "only the new trajectory is re-predicted");
        let after: Vec<f32> = w.targets().iter().copied().collect();
        assert_eq!(after[..3], before[..3], "old targets untouched");
        // Trajectory 2 at λ=0: rows take V(next) = 0.9; terminal keeps 0.
        assert!((after[3] - 0.9).abs() < 1e-6, "{after:?}");
        assert!((after[4] - 0.9).abs() < 1e-6, "{after:?}");
        assert!((after[5] - 0.0).abs() < 1e-6, "{after:?}");
    }

    /// The mark is kept in all-time coordinates, so eviction under it
    /// degrades to "the whole surviving window is new" — never a skip,
    /// never an out-of-bounds index. And a pass with nothing new predicts
    /// nothing at all.
    /// `sample_labelled_with_targets` never draws a row the relabel pass
    /// has not reached (its target would still be the raw result).
    #[test]
    fn labelled_sampling_skips_unrelabelled_rows() {
        let mut w = SampleWindow::new(100);
        for p in 0..10u16 {
            w.push(traj_row(1, p, 1.0));
        }
        w.relabel_lambda_new_rows(0.5, |rows| vec![0.25; rows.len()]);
        for p in 0..10u16 {
            w.push(traj_row(2, p, 1.0));
        }
        let mut rng = StdRng::seed_from_u64(3);
        let draws = w.sample_labelled_with_targets(0, 500, &mut rng);
        assert!(draws.iter().all(|(r, _)| r.traj == 1), "drew a row with a raw target");
        let fresh = SampleWindow::new(10);
        assert!(fresh.sample_labelled_with_targets(0, 0, &mut rng).is_empty());
    }

    #[test]
    fn incremental_relabel_mark_survives_eviction() {
        let mut w = SampleWindow::new(4);
        for ply in 0..2 {
            w.push(traj_row(1, ply, 1.0));
        }
        w.relabel_lambda_new_rows(1.0, |rows| vec![0.0; rows.len()]); // mark = 2
        for ply in 0..2 {
            w.push(traj_row(2, ply, 0.0));
        }
        for ply in 0..2 {
            w.push(traj_row(3, ply, 1.0)); // evicts trajectory 1 entirely
        }
        let seen = std::cell::Cell::new(0usize);
        w.relabel_lambda_new_rows(1.0, |rows| {
            seen.set(rows.len());
            vec![0.0; rows.len()]
        });
        assert_eq!(seen.get(), 4, "mark (2) == evicted (2): everything left is new");
        // λ = 1 keeps every game result whatever the net says.
        let t: Vec<f32> = w.targets().iter().copied().collect();
        assert_eq!(t, vec![0.0, 0.0, 1.0, 1.0]);
        // Nothing new since: the value function must not be called.
        seen.set(0);
        w.relabel_lambda_new_rows(1.0, |rows| {
            seen.set(rows.len());
            vec![0.0; rows.len()]
        });
        assert_eq!(seen.get(), 0);
    }

    /// A full pass advances the incremental mark: rows it covered are not
    /// "new" to a subsequent incremental pass.
    #[test]
    fn full_relabel_advances_the_incremental_mark() {
        let mut w = SampleWindow::new(16);
        for ply in 0..3 {
            w.push(traj_row(7, ply, 1.0));
        }
        w.relabel_lambda(0.5, |rows| vec![0.5; rows.len()]);
        let seen = std::cell::Cell::new(usize::MAX);
        w.relabel_lambda_new_rows(0.5, |rows| {
            seen.set(rows.len());
            vec![0.5; rows.len()]
        });
        assert_eq!(seen.get(), usize::MAX, "nothing new after a full pass");
    }

    /// Intermediate lambda interpolates, and the recursion must run along
    /// each trajectory separately — a row can only bootstrap through its
    /// own successors, never the other seat's.
    #[test]
    fn lambda_returns_do_not_cross_trajectories() {
        let mut w = SampleWindow::new(16);
        // Trajectory 1 won; trajectory 2 lost. Interleaved on push, as the
        // recorder emits them.
        for ply in 0..3 {
            w.push(traj_row(1, ply, 1.0));
            w.push(traj_row(2, ply, 0.0));
        }
        w.relabel_lambda(0.5, |rows| vec![0.5; rows.len()]);
        let t: Vec<f32> = w.targets().iter().copied().collect();
        // Winner's trajectory: terminal 1.0, then 0.5*0.5 + 0.5*1.0 = 0.75,
        // then 0.5*0.5 + 0.5*0.75 = 0.625.
        assert!((t[4] - 1.0).abs() < 1e-6, "{t:?}");
        assert!((t[2] - 0.75).abs() < 1e-6, "{t:?}");
        assert!((t[0] - 0.625).abs() < 1e-6, "{t:?}");
        // Loser's: terminal 0.0, then 0.25, then 0.375 — never pulled
        // toward the winner's 1.0.
        assert!((t[5] - 0.0).abs() < 1e-6, "{t:?}");
        assert!((t[3] - 0.25).abs() < 1e-6, "{t:?}");
        assert!((t[1] - 0.375).abs() < 1e-6, "{t:?}");
    }

    // ────────────────────────── round 72: policy gradient ──────────────────────────

    /// Uniform behaviour over three candidates, result 1 exactly when the
    /// played one had the largest `global[0]`: the policy must learn to
    /// prefer it (the PG twin of `policy_head_learns_to_rank_candidates`).
    #[test]
    fn pg_step_moves_probability_toward_positive_advantage() {
        let _guard = TRAIN_SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let cfg = small_policy_cfg();
        let mut trainer = Trainer::new(&cfg, 3e-3).expect("trainer");
        reseed_params(&trainer.varmap, &trainer.dev, 72);
        let mut rng = StdRng::seed_from_u64(72);
        let argmax0 = |s: &[EncodedState]| {
            s.iter()
                .enumerate()
                .max_by(|a, b| {
                    a.1.global[0].partial_cmp(&b.1.global[0]).unwrap_or(std::cmp::Ordering::Equal)
                })
                .map(|(i, _)| i)
                .unwrap_or(0)
        };
        let make = |rng: &mut StdRng| -> DecisionRow {
            let successors: Vec<EncodedState> =
                (0..3).map(|_| random_state(rng, cfg.vocab)).collect();
            let best = argmax0(&successors);
            let chosen = rng.random_range(0..3);
            DecisionRow {
                successors,
                chosen,
                scores: Some(vec![0, 0, 0]),
                temp: 300,
                ret: if chosen == best { 1.0 } else { 0.0 },
                ..Default::default()
            }
        };
        let rows: Vec<DecisionRow> = (0..512).map(|_| make(&mut rng)).collect();
        // The holdout asks the ranking question directly: is the head's
        // favourite the largest `global[0]`?
        let held: Vec<DecisionRow> = (0..128)
            .map(|_| {
                let mut r = make(&mut rng);
                r.chosen = argmax0(&r.successors);
                r
            })
            .collect();
        let refs: Vec<&DecisionRow> = held.iter().collect();
        let before = trainer.policy_top1(&refs).expect("before");
        let pg = PgConfig { trunk: true, entropy: 0.0, ..Default::default() };
        for _ in 0..300 {
            let batch: Vec<&DecisionRow> =
                (0..32).map(|_| &rows[rng.random_range(0..rows.len())]).collect();
            let st = trainer.train_pg_step(&batch, pg).expect("pg step");
            assert_eq!(st.n, 32);
            assert!(st.loss.is_finite());
        }
        let after = trainer.policy_top1(&refs).expect("after");
        assert!(
            after > 0.60 && after > before + 0.20,
            "the policy gradient failed to learn the ranking: {before} -> {after} (chance 0.33)"
        );
    }

    /// The head-only arm's gate design rests on this: with `trunk: false`
    /// only `head_policy.*` moves; with `trunk: true` the trunk moves too.
    #[test]
    fn pg_head_only_leaves_trunk_and_win_head_untouched() {
        let _guard = TRAIN_SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let cfg = small_policy_cfg();
        let mut rng = StdRng::seed_from_u64(9);
        let rows: Vec<DecisionRow> = (0..16)
            .map(|_| DecisionRow {
                successors: (0..3).map(|_| random_state(&mut rng, cfg.vocab)).collect(),
                chosen: 1,
                scores: Some(vec![5, 0, -5]),
                temp: 100,
                ret: 1.0,
                ..Default::default()
            })
            .collect();
        let refs: Vec<&DecisionRow> = rows.iter().collect();
        let snapshot = |t: &Trainer, name: &str| -> Vec<f32> {
            let data = t.varmap.data().lock().unwrap();
            data.get(name).expect(name).as_tensor().flatten_all().unwrap().to_vec1().unwrap()
        };
        let frozen = ["head_win.weight", "head_win.bias", "trunk1.weight", "emb.weight"];

        let mut head_only = Trainer::new(&cfg, 3e-3).expect("trainer");
        reseed_params(&head_only.varmap, &head_only.dev, 9);
        let before: Vec<Vec<f32>> = frozen.iter().map(|n| snapshot(&head_only, n)).collect();
        let pol_before = snapshot(&head_only, "head_policy.weight");
        for _ in 0..5 {
            head_only.train_pg_step(&refs, PgConfig::default()).expect("pg step");
        }
        for (name, b) in frozen.iter().zip(&before) {
            assert_eq!(b, &snapshot(&head_only, name), "{name} moved under the head-only arm");
        }
        assert_ne!(pol_before, snapshot(&head_only, "head_policy.weight"), "the head never trained");

        let mut with_trunk = Trainer::new(&cfg, 3e-3).expect("trainer");
        reseed_params(&with_trunk.varmap, &with_trunk.dev, 9);
        let trunk_before = snapshot(&with_trunk, "trunk1.weight");
        let win_before = snapshot(&with_trunk, "head_win.weight");
        for _ in 0..5 {
            with_trunk
                .train_pg_step(&refs, PgConfig { trunk: true, ..Default::default() })
                .expect("pg step");
        }
        assert_ne!(trunk_before, snapshot(&with_trunk, "trunk1.weight"), "trunk arm: trunk unchanged");
        assert_eq!(
            win_before,
            snapshot(&with_trunk, "head_win.weight"),
            "the win head is never a policy-gradient target"
        );
    }

    /// The ratio is truncated at `rho_max` and counted; argmax behaviour
    /// gets unit weight and is counted separately.
    #[test]
    fn pg_rho_is_clipped_and_deterministic_rows_get_unit_weight() {
        let _guard = TRAIN_SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let cfg = small_policy_cfg();
        let trainer = Trainer::new(&cfg, 1e-3).expect("trainer");
        reseed_params(&trainer.varmap, &trainer.dev, 5);
        let mut rng = StdRng::seed_from_u64(5);
        let succ = |rng: &mut StdRng| -> Vec<EncodedState> {
            (0..2).map(|_| random_state(rng, cfg.vocab)).collect()
        };
        // The behaviour gave the played candidate ~e^-1000 of the mass.
        let unlikely = DecisionRow {
            successors: succ(&mut rng),
            chosen: 1,
            scores: Some(vec![0, -1000]),
            temp: 1,
            ret: 1.0,
            ..Default::default()
        };
        let cfgpg = PgConfig { rho_max: 2.0, ..Default::default() };
        let st = trainer.pg_eval(&[&unlikely], cfgpg).expect("eval");
        assert_eq!(st.n, 1);
        assert_eq!(st.clip_frac, 1.0, "an unlikely behaviour pick is clipped");
        assert_eq!(st.rho_mean, 2.0, "the clipped ratio is rho_max");
        assert_eq!(st.det_frac, 0.0);

        let argmax = DecisionRow {
            successors: succ(&mut rng),
            chosen: 0,
            scores: Some(vec![10, 0]),
            temp: 0,
            ret: 0.0,
            ..Default::default()
        };
        let st = trainer.pg_eval(&[&argmax], cfgpg).expect("eval");
        assert_eq!(st.det_frac, 1.0, "temp 0 is deterministic behaviour");
        assert_eq!(st.rho_mean, 1.0, "and gets unit weight");
        assert_eq!(st.clip_frac, 0.0);
    }

    /// The behaviour policy is rebuilt exactly as `choose_scored` picks:
    /// softmax at a temperature, first-wins-ties argmax at 0.
    #[test]
    fn behaviour_policy_matches_the_pickers_two_branches() {
        let p = behaviour_policy(&[0, 0, 0], 100);
        assert!(p.iter().all(|x| (x - 1.0 / 3.0).abs() < 1e-6), "flat scores are uniform: {p:?}");
        let p = behaviour_policy(&[300, 0], 300);
        let want = 1.0 / (1.0 + (-1.0f32).exp());
        assert!((p[0] - want).abs() < 1e-5, "one temperature behind is e^-1: {p:?}");
        let p = behaviour_policy(&[7, 7, 3], 0);
        assert_eq!(p, vec![1.0, 0.0, 0.0], "argmax keeps the first of a tie");
        assert_eq!(behaviour_prob(&[7, 7, 3], 0, 1), 0.0);
    }

    /// With a large entropy bonus and no advantage to speak of, the
    /// policy flattens: entropy rises over the steps.
    #[test]
    fn pg_entropy_bonus_flattens_the_policy() {
        let _guard = TRAIN_SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let cfg = small_policy_cfg();
        let mut trainer = Trainer::new(&cfg, 3e-3).expect("trainer");
        reseed_params(&trainer.varmap, &trainer.dev, 21);
        let mut rng = StdRng::seed_from_u64(21);
        let rows: Vec<DecisionRow> = (0..64)
            .map(|_| DecisionRow {
                successors: (0..4).map(|_| random_state(&mut rng, cfg.vocab)).collect(),
                chosen: rng.random_range(0..4),
                scores: Some(vec![0; 4]),
                temp: 100,
                // λ = 0 below makes G = V(succ_chosen), so the advantage is
                // only the menu's own spread — small — and the bonus rules.
                ret: 0.5,
                ..Default::default()
            })
            .collect();
        let refs: Vec<&DecisionRow> = rows.iter().collect();
        // A fresh head is near-uniform; sharpen it first by imitation so the
        // bonus has something to undo.
        for _ in 0..150 {
            trainer.train_policy_step(&refs).expect("sharpen");
        }
        let pg = PgConfig { entropy: 1.0, lambda: 0.0, trunk: true, ..Default::default() };
        let before = trainer.pg_eval(&refs, pg).expect("eval").entropy;
        assert!(before < (4.0f32).ln() - 0.1, "fixture: the sharpened policy is not flat ({before})");
        for _ in 0..100 {
            trainer.train_pg_step(&refs, pg).expect("pg step");
        }
        let after = trainer.pg_eval(&refs, pg).expect("eval").entropy;
        assert!(after > before + 0.05, "entropy did not rise: {before} -> {after}");
        assert!(after <= (4.0f32).ln() + 1e-3, "entropy is bounded by ln 4: {after}");
    }

    /// Unlabelled rows, rows without an aligned behaviour record, and
    /// rows wider than the candidate cap take no part.
    #[test]
    fn pg_skips_unlabelled_and_wide_rows() {
        let _guard = TRAIN_SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let cfg = small_policy_cfg();
        let trainer = Trainer::new(&cfg, 1e-3).expect("trainer");
        let mut rng = StdRng::seed_from_u64(3);
        let unlabelled = DecisionRow {
            successors: (0..2).map(|_| random_state(&mut rng, cfg.vocab)).collect(),
            chosen: 0,
            scores: Some(vec![0, 0]),
            temp: 1,
            ..Default::default() // ret stays NaN
        };
        let no_record = DecisionRow {
            successors: (0..2).map(|_| random_state(&mut rng, cfg.vocab)).collect(),
            chosen: 0,
            ret: 1.0,
            ..Default::default()
        };
        let wide = DecisionRow {
            successors: (0..POLICY_MAX_CANDIDATES + 1)
                .map(|_| random_state(&mut rng, cfg.vocab))
                .collect(),
            chosen: 0,
            scores: Some(vec![0; POLICY_MAX_CANDIDATES + 1]),
            temp: 1,
            ret: 1.0,
            ..Default::default()
        };
        let st = trainer
            .pg_eval(&[&unlabelled, &no_record, &wide], PgConfig::default())
            .expect("eval");
        assert_eq!(st.n, 0);
        assert_eq!(st.wide_skipped, 1);
    }

    /// The warm start: after the copy, the policy head's favourite is the
    /// win head's favourite on every menu.
    #[test]
    fn init_policy_head_from_win_reproduces_the_win_ranking() {
        let _guard = TRAIN_SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let cfg = small_policy_cfg();
        let mut trainer = Trainer::new(&cfg, 1e-3).expect("trainer");
        reseed_params(&trainer.varmap, &trainer.dev, 8);
        trainer.init_policy_head_from_win().expect("init");
        let mut rng = StdRng::seed_from_u64(8);
        for _ in 0..32 {
            let menu: Vec<EncodedState> = (0..4).map(|_| random_state(&mut rng, cfg.vocab)).collect();
            let refs: Vec<&EncodedState> = menu.iter().collect();
            let argmax = |v: Vec<f32>| {
                v.iter()
                    .enumerate()
                    .max_by(|a, b| a.1.partial_cmp(b.1).unwrap())
                    .map(|(i, _)| i)
                    .unwrap()
            };
            let by_win = argmax(trainer.predict_win_states(&refs, 8).unwrap());
            let by_pol = argmax(trainer.predict_policy_states(&refs, 8).unwrap());
            assert_eq!(by_win, by_pol, "the copied head must rank as the win head does");
        }
    }

    /// A headless pilot loads into a headed config when the head is
    /// allowed missing — and `load` itself still refuses, so the
    /// tolerance is opt-in.
    #[test]
    fn load_missing_ok_tolerates_an_absent_policy_head() {
        let _guard = TRAIN_SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let headless = Trainer::new(&small_cfg(), 1e-3).expect("trainer");
        reseed_params(&headless.varmap, &headless.dev, 13);
        let path = std::env::temp_dir().join(format!("crab_r72_headless_{}.safetensors", std::process::id()));
        headless.save(&path).expect("save");

        let mut headed = Trainer::new(&small_policy_cfg(), 1e-3).expect("trainer");
        assert!(headed.load(&path).is_err(), "`load` must still refuse a headless file");
        headed
            .load_missing_ok(&path, &["head_policy.weight", "head_policy.bias"])
            .expect("tolerant load");
        let read = |t: &Trainer, name: &str| -> Vec<f32> {
            let data = t.varmap.data().lock().unwrap();
            data.get(name).expect(name).as_tensor().flatten_all().unwrap().to_vec1().unwrap()
        };
        assert_eq!(read(&headless, "head_win.weight"), read(&headed, "head_win.weight"));
        assert_eq!(read(&headless, "trunk1.weight"), read(&headed, "trunk1.weight"));
        assert!(
            headed.load_missing_ok(&path, &[]).is_err(),
            "with nothing allowed missing the tolerant load is the strict one"
        );
        let _ = std::fs::remove_file(&path);
    }

    /// A prefetched (prepared) batch gives the same step as inline packing.
    #[test]
    fn a_prepared_batch_gives_the_same_step_as_the_direct_path() {
        let _guard = TRAIN_SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let cfg = small_policy_cfg();
        let trainer = Trainer::new(&cfg, 1e-3).expect("trainer");
        reseed_params(&trainer.varmap, &trainer.dev, 31);
        let mut rng = StdRng::seed_from_u64(31);
        let rows: Vec<DecisionRow> = (0..24)
            .map(|_| DecisionRow {
                successors: (0..rng.random_range(2..=4)).map(|_| random_state(&mut rng, cfg.vocab)).collect(),
                chosen: 0,
                scores: Some(vec![3, 0, -3, 1]),
                temp: 200,
                net_scored: true,
                ret: if rng.random_bool(0.5) { 1.0 } else { 0.0 },
                ..Default::default()
            })
            .map(|mut r| {
                r.scores.as_mut().unwrap().truncate(r.successors.len());
                r
            })
            .collect();
        let refs: Vec<&DecisionRow> = rows.iter().collect();
        let pg = PgConfig::default();
        let direct = trainer.pg_eval(&refs, pg).expect("direct");
        let prepared = prepare_pg_batch(&refs);
        assert_eq!(prepared.len(), 24);
        let (mean_pb, net_share) = prepared.behaviour_summary();
        assert!(mean_pb > 0.0 && mean_pb < 1.0 && net_share == 1.0);
        let (_, via) = trainer.pg_forward_prepared(prepared, pg).expect("prepared");
        assert_eq!(via.n, direct.n);
        for (a, b, what) in [
            (via.loss, direct.loss, "loss"),
            (via.adv_mean, direct.adv_mean, "adv_mean"),
            (via.entropy, direct.entropy, "entropy"),
            (via.rho_mean, direct.rho_mean, "rho_mean"),
        ] {
            assert!((a - b).abs() < 1e-5, "{what}: prepared {a} vs direct {b}");
        }
    }

    /// The padding helper keeps the chosen candidate inside the window
    /// and reports the offset every per-candidate slice has to be cut by.
    #[test]
    fn pad_decisions_keeps_the_chosen_candidate_in_the_window() {
        let mut rng = StdRng::seed_from_u64(1);
        let mut wide = |chosen: usize| DecisionRow {
            successors: (0..10).map(|_| random_state(&mut rng, 8)).collect(),
            chosen,
            ..Default::default()
        };
        let tail = wide(9);
        let head = wide(3);
        let pad = pad_decisions(&[&tail, &head]).expect("padded");
        assert_eq!((pad.b, pad.k), (2, POLICY_MAX_CANDIDATES));
        assert_eq!(pad.offset, vec![2, 0]);
        assert_eq!(pad.chosen, vec![7, 3]);
        assert_eq!(pad.n, vec![8, 8]);
        assert_eq!(pad.flat.len(), 16);
        assert!(std::ptr::eq(pad.flat[0], &tail.successors[2]), "the window starts at the offset");
        assert!(pad.mask.iter().all(|m| *m == 1.0), "full-width rows carry no padding");
    }
}
