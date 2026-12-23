//! The members of one run (`selfplay_train --member-seeds`) trained as a single
//! net whose parameters carry a leading member axis: one forward, one backward
//! and one optimizer launch a parameter for the whole set (`--stack-members`),
//! where a learner thread a member runs one of each per member.
//!
//! Each member computes what it computes on its own: its rows only meet its
//! own slice of the parameters, the loss is the sum of the members' losses, and
//! AdamW is elementwise. The numbers are the same up to float rounding, since
//! the batched kernels reduce in another order and every member's rows are
//! padded to the widest row of the whole set.

use candle_core::backend::BackendStorage;
use candle_core::{CpuStorage, CustomOp2, Layout, Result as CResult, Shape, Tensor, Var};
use candle_nn::{AdamW, Optimizer};
use crabomination_nn::TrainRow;

use super::{
    AUX_WEIGHT, Batch, FusedAdam, LossParts, Opt, PackedRows, Trainer, attend_packed, cross_entropy_terms,
    make_packed_batch_with_targets, one_hot, pool_packed,
};

/// A [`candle_nn::Linear`] a member.
struct StackedLinear {
    w: Tensor, // [M, out, in]
    b: Tensor, // [M, out]
}

impl StackedLinear {
    /// `[M, J, in]` to `[M, J, out]`.
    fn forward(&self, x: &Tensor) -> CResult<Tensor> {
        member_matmul(x, &self.w.transpose(1, 2)?)?.broadcast_add(&self.b.unsqueeze(1)?)
    }
}

/// `x [M, J, in]` times `w [M, in, out]`: one batched matmul whose backward
/// takes `w`'s gradient a member at a time ([`MemberMatmul`]).
fn member_matmul(x: &Tensor, w: &Tensor) -> CResult<Tensor> {
    x.contiguous()?.apply_op2(w, MemberMatmul)
}

/// The gradient `x^T g` is `[in, J] x [J, out]`, `J` ~19,500 object slots over
/// an output of 64 x 64. cuBLAS's batched kernel splits only the output, so
/// each ran on four blocks of threads and took 1.4 ms, six times a step; its
/// single matmul splits `J` too and takes ~0.05 ms (CUPTI trace 2026-12-23).
struct MemberMatmul;

/// `(batch, m, n, k)` of a matmul and its output shape, from its inputs'.
fn matmul_dims(x: &Layout, w: &Layout) -> CResult<((usize, usize, usize, usize), Shape)> {
    let ((b, m, k), (_, _, n)) = (x.shape().dims3()?, w.shape().dims3()?);
    Ok(((b, m, n, k), Shape::from((b, m, n))))
}

impl CustomOp2 for MemberMatmul {
    fn name(&self) -> &'static str {
        "member-matmul"
    }

    fn cpu_fwd(&self, x: &CpuStorage, lx: &Layout, w: &CpuStorage, lw: &Layout) -> CResult<(CpuStorage, Shape)> {
        let (dims, shape) = matmul_dims(lx, lw)?;
        Ok((x.matmul(w, dims, lx, lw)?, shape))
    }

    #[cfg(feature = "cuda")]
    fn cuda_fwd(
        &self,
        x: &candle_core::CudaStorage,
        lx: &Layout,
        w: &candle_core::CudaStorage,
        lw: &Layout,
    ) -> CResult<(candle_core::CudaStorage, Shape)> {
        let (dims, shape) = matmul_dims(lx, lw)?;
        Ok((x.matmul(w, dims, lx, lw)?, shape))
    }

    fn bwd(&self, x: &Tensor, w: &Tensor, _y: &Tensor, g: &Tensor) -> CResult<(Option<Tensor>, Option<Tensor>)> {
        let gx = g.matmul(&w.t()?)?;
        let gw = (0..x.dim(0)?)
            .map(|m| x.get(m)?.t()?.matmul(&g.get(m)?))
            .collect::<CResult<Vec<Tensor>>>()?;
        Ok((Some(gx), Some(Tensor::stack(&gw, 0)?)))
    }
}

/// The attention layer ([`super::AttnLayer`]) a member.
struct StackedAttn {
    group: Tensor, // [M, G, D]
    q: StackedLinear,
    k: StackedLinear,
    v: StackedLinear,
    o: StackedLinear,
}

/// [`super::PlayModel`]'s value half, a member, on the row-packed layout.
struct StackedModel {
    members: usize,
    emb: Tensor, // [M, V, E]
    obj: StackedLinear,
    attn: Option<StackedAttn>,
    trunk1: StackedLinear,
    trunk2: StackedLinear,
    head_win: StackedLinear,
    head_life: StackedLinear,
    head_len: StackedLinear,
}

impl StackedModel {
    /// `(win probability, life-diff, game-len)`, `[M, B, 1]` each, for a batch
    /// of `M * B` rows, member 0's first.
    fn forward(&self, p: &PackedRows, global: &Tensor) -> CResult<(Tensor, Tensor, Tensor)> {
        let m = self.members;
        let (rows, l, feats) = p.feats.dims3()?;
        let slots = rows / m * l;
        let v = self.emb.dim(1)?;
        // `embed`'s one-hot matmuls, a member at a time: one batched matmul was
        // no faster (24.6 against 24.0 ms of GPU time a step, 2026-12-23).
        let emb = (0..m)
            .map(|k| {
                let ids = p.ids.narrow(0, k * (rows / m), rows / m)?;
                one_hot(&ids, v, self.emb.dtype())?.matmul(&self.emb.narrow(0, k, 1)?.squeeze(0)?)
            })
            .collect::<CResult<Vec<Tensor>>>()?;
        let emb = Tensor::stack(&emb, 0)?; // [M, B * L, E]
        let x = Tensor::cat(&[&emb, &p.feats.reshape((m, slots, feats))?], 2)?;
        let mut h = self.obj.forward(&x)?.relu()?; // [M, B * L, H]
        let d = h.dim(2)?;
        if let Some(a) = &self.attn {
            let tag = member_matmul(&p.tag_hot.reshape((m, slots, ()))?, &a.group)?;
            let x = (&h + tag)?;
            let split = |t: Tensor| t.reshape((rows, l, d));
            let ctx = attend_packed(
                split(a.q.forward(&x)?)?,
                split(a.k.forward(&x)?)?,
                split(a.v.forward(&x)?)?,
                p,
            )?;
            h = h.add(&a.o.forward(&ctx.reshape((m, slots, d))?)?)?.relu()?;
        }
        let t = pool_packed(&h.reshape((rows, l, d))?, p, global)?.reshape((m, rows / m, ()))?;
        let t1 = self.trunk1.forward(&t)?.relu()?;
        let t2 = self.trunk2.forward(&t1)?.relu()?;
        Ok((
            candle_nn::ops::sigmoid(&self.head_win.forward(&t2)?)?,
            self.head_life.forward(&t2)?,
            self.head_len.forward(&t2)?,
        ))
    }
}

/// Several value nets of one shape, stepped together. Built from the nets
/// ([`new`](Self::new)), which stay behind it for everything but the step:
/// [`nets`](Self::nets) hands them out at their current weights to predict
/// with and to save.
pub struct StackedTrainer {
    nets: Vec<Trainer>,
    vars: Vec<(String, Var)>,
    model: StackedModel,
    opt: Opt,
    /// The stacked weights have moved since they were last copied into `nets`.
    ahead: bool,
}

impl StackedTrainer {
    /// Stack `nets`: same shape, one device, plain AdamW, value heads only
    /// (no policy, belief or auxiliary head, no transformer blocks, no weight
    /// average). The first net's hyper-parameters are everyone's.
    pub fn new(nets: Vec<Trainer>) -> CResult<StackedTrainer> {
        let refuse = |why: &str| candle_core::Error::Msg(format!("cannot stack these nets: {why}"));
        let first = nets.first().ok_or_else(|| refuse("there are none"))?;
        let Opt::AdamW { o, base_lr, .. } = &first.opt else { return Err(refuse("not plain AdamW")) };
        let (params, base_lr) = (o.params().clone(), *base_lr);
        if nets.iter().any(|t| !t.dev.same_device(&first.dev)) {
            return Err(refuse("they are on different devices"));
        }
        if nets.iter().any(|t| {
            let n = &t.model;
            !n.packs()
                || !n.attn_more.is_empty()
                || n.head_aux.is_some()
                || n.head_policy.is_some()
                || n.head_opp.is_some()
                || t.ema.is_some()
        }) {
            return Err(refuse("only the row-packed value net is supported"));
        }
        let mut names: Vec<String> = first.varmap.data().lock().unwrap().keys().cloned().collect();
        names.sort();
        let vars = names
            .into_iter()
            .map(|name| {
                let slices = nets
                    .iter()
                    .map(|t| {
                        let data = t.varmap.data().lock().unwrap();
                        let var = data.get(&name).ok_or_else(|| refuse(&format!("one has no {name}")))?;
                        Ok(var.as_tensor().clone())
                    })
                    .collect::<CResult<Vec<Tensor>>>()?;
                let var = Var::from_tensor(&Tensor::stack(&slices, 0)?)?;
                Ok((name, var))
            })
            .collect::<CResult<Vec<(String, Var)>>>()?;
        let get = |name: &str| -> CResult<Tensor> {
            let (_, var) = vars.iter().find(|(n, _)| n == name).ok_or_else(|| refuse(&format!("no tensor {name}")))?;
            Ok(var.as_tensor().clone())
        };
        let linear = |name: &str| -> CResult<StackedLinear> {
            Ok(StackedLinear { w: get(&format!("{name}.weight"))?, b: get(&format!("{name}.bias"))? })
        };
        let model = StackedModel {
            members: nets.len(),
            emb: get("emb.weight")?,
            obj: linear("obj")?,
            attn: match first.model.attn {
                Some(_) => Some(StackedAttn {
                    group: get("attn.group.weight")?,
                    q: linear("attn.q")?,
                    k: linear("attn.k")?,
                    v: linear("attn.v")?,
                    o: linear("attn.o")?,
                }),
                None => None,
            },
            trunk1: linear("trunk1")?,
            trunk2: linear("trunk2")?,
            head_win: linear("head_win")?,
            head_life: linear("head_life")?,
            head_len: linear("head_len")?,
        };
        let all: Vec<Var> = vars.iter().map(|(_, v)| v.clone()).collect();
        let fused = FusedAdam::new(all.clone());
        let opt = Opt::AdamW { o: AdamW::new(all, params)?, base_lr, fused };
        Ok(StackedTrainer { nets, vars, model, opt, ahead: false })
    }

    /// The members as nets of their own, at their current weights.
    pub fn nets(&mut self) -> CResult<&[Trainer]> {
        if self.ahead {
            for (name, var) in &self.vars {
                for (m, net) in self.nets.iter().enumerate() {
                    let data = net.varmap.data().lock().unwrap();
                    data[name].set(&var.as_tensor().narrow(0, m, 1)?.squeeze(0)?)?;
                }
            }
            self.ahead = false;
        }
        Ok(&self.nets)
    }

    /// [`Trainer::set_lr_factor`] for every member.
    pub fn set_lr_factor(&mut self, factor: f64) {
        self.opt.set_lr_factor(factor);
    }

    /// [`Trainer::train_step_with_targets`] for every member, `batches[m]`
    /// being member `m`'s rows; the batches are of one size. Returns each
    /// member's loss before the step.
    pub fn train_step_with_targets(&mut self, batches: &[Vec<(&TrainRow, f32)>]) -> CResult<Vec<LossParts>> {
        for (net, rows) in self.nets.iter_mut().zip(batches) {
            net.mark_seen(rows.iter().map(|(r, _)| *r));
        }
        let batch = self.pack(batches)?;
        self.step(&batch)
    }

    /// The members' rows on the device, in the layout [`step`](Self::step) takes.
    pub fn pack(&self, batches: &[Vec<(&TrainRow, f32)>]) -> CResult<Batch> {
        let size = batches.first().map_or(0, Vec::len);
        assert!(
            batches.len() == self.nets.len() && batches.iter().all(|b| b.len() == size),
            "a batch of one size for each member"
        );
        let e = self.nets[0].label_smooth;
        let rows: Vec<(&TrainRow, f32)> = batches
            .iter()
            .flatten()
            .map(|(r, t)| (*r, if e > 0.0 { t * (1.0 - e) + 0.5 * e } else { *t }))
            .collect();
        make_packed_batch_with_targets(&rows, &self.nets[0].dev)
    }

    /// One step on a [`pack`](Self::pack)ed batch.
    pub fn step(&mut self, batch: &Batch) -> CResult<Vec<LossParts>> {
        let packed = batch.packed.as_ref().expect("a row-packed batch");
        let (win, life, len) = self.model.forward(packed, &batch.global)?;
        let Batch { win: t_win, life: t_life, len_t, .. } = batch;
        let shape = (self.nets.len(), t_win.dim(0)? / self.nets.len());
        let mse = |p: &Tensor, t: &Tensor| (p.reshape(shape)? - t.reshape(shape)?)?.sqr()?.mean(1);
        // [M] each: a member's losses are its own rows' means.
        let loss_win = if self.nets[0].bce {
            cross_entropy_terms(&win.reshape(shape)?, &t_win.reshape(shape)?)?.mean(1)?
        } else {
            mse(&win, t_win)?
        };
        let loss_life = mse(&life, t_life)?;
        let loss_len = mse(&len, len_t)?;
        let total = loss_win
            .add(&loss_life.affine(AUX_WEIGHT, 0.0)?)?
            .add(&loss_len.affine(AUX_WEIGHT, 0.0)?)?;
        // Summed, so each member's gradient is its own loss's.
        self.opt.backward_step(&total.sum_all()?)?;
        self.ahead = true;
        let parts = Tensor::stack(&[&total, &loss_win, &loss_life, &loss_len].map(|t| t.detach()), 1)?
            .to_vec2::<f32>()?;
        Ok(parts
            .into_iter()
            .map(|p| LossParts { total: p[0], win: p[1], life: p[2], len: p[3], aux: 0.0, opp: 0.0 })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{TRAIN_SERIAL, random_state, reseed_params, small_attn_cfg, small_cfg};
    use super::*;
    use crate::NetConfig;
    use rand::rngs::StdRng;
    use rand::{Rng, RngExt, SeedableRng};

    fn weights(net: &Trainer) -> Vec<(String, Vec<f32>)> {
        let data = net.varmap.data().lock().unwrap();
        let mut out: Vec<(String, Vec<f32>)> =
            data.iter().map(|(n, v)| (n.clone(), v.flatten_all().unwrap().to_vec1().unwrap())).collect();
        out.sort_by(|a, b| a.0.cmp(&b.0));
        out
    }

    fn random_row<R: Rng>(rng: &mut R, vocab: usize) -> TrainRow {
        TrainRow {
            state: random_state(rng, vocab),
            win: rng.random_range(0.0..1.0),
            life_diff: rng.random_range(-1.0..1.0),
            game_len: rng.random_range(0.0..1.0),
            traj: 0,
            ply: 0,
            aux: Default::default(),
            opp_hand: Vec::new(),
        }
    }

    /// Three members on one device, and their twins: same weights.
    fn sets(cfg: &NetConfig, build: impl Fn(&Trainer) -> Trainer) -> (Vec<Trainer>, Vec<Trainer>) {
        let alone: Vec<Trainer> = (0..3)
            .map(|s| {
                let t = Trainer::new(cfg, 1e-3).unwrap();
                reseed_params(&t.varmap, &t.dev, 40 + s);
                t
            })
            .collect();
        let twins = alone.iter().map(build).collect();
        (alone, twins)
    }

    /// A stacked step is each member's own step: over ten steps on batches of
    /// their own, every member's losses and weights track a twin trained
    /// alone, with and without attention, under both win losses, label
    /// smoothing, weight decay and an lr schedule.
    #[test]
    fn a_stacked_step_matches_a_step_a_member() {
        let _guard = TRAIN_SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        for (cfg, bce) in [(small_attn_cfg(), false), (small_attn_cfg(), true), (small_cfg(), false)] {
            let dev = Trainer::new_device().unwrap();
            let tune = |t: &mut Trainer| {
                t.set_bce(bce);
                t.set_label_smooth(0.05);
                t.set_weight_decay(0.1);
            };
            let (mut alone, twins) = sets(&cfg, |t| {
                let mut twin = Trainer::new_on(&cfg, 1e-3, dev.clone()).unwrap();
                for (name, v) in t.varmap.data().lock().unwrap().iter() {
                    let host = v.to_device(&candle_core::Device::Cpu).unwrap().to_device(&dev).unwrap();
                    twin.varmap.data().lock().unwrap()[name].set(&host).unwrap();
                }
                tune(&mut twin);
                twin
            });
            alone.iter_mut().for_each(tune);
            let mut stack = StackedTrainer::new(twins).unwrap();
            for (net, twin) in alone.iter().zip(stack.nets().unwrap()) {
                assert_eq!(weights(net), weights(twin), "stacking moved the weights");
            }
            let mut rng = StdRng::seed_from_u64(5);
            for step in 0..10u64 {
                let rows: Vec<Vec<TrainRow>> =
                    (0..3).map(|_| (0..8).map(|_| random_row(&mut rng, cfg.vocab)).collect()).collect();
                let batches: Vec<Vec<(&TrainRow, f32)>> =
                    rows.iter().map(|b| b.iter().map(|r| (r, r.win)).collect()).collect();
                let factor = crate::cosine_lr_factor(step, 10);
                stack.set_lr_factor(factor);
                let got = stack.train_step_with_targets(&batches).unwrap();
                for ((net, batch), got) in alone.iter_mut().zip(&batches).zip(got) {
                    net.set_lr_factor(factor);
                    let want = net.train_step_with_targets(batch).unwrap();
                    for (g, w) in
                        [(got.total, want.total), (got.win, want.win), (got.life, want.life), (got.len, want.len)]
                    {
                        assert!((g - w).abs() < 2e-6, "step {step}: loss {g} vs {w}");
                    }
                }
            }
            for (m, (net, twin)) in alone.iter().zip(stack.nets().unwrap()).enumerate() {
                for ((name, a), (_, b)) in weights(net).iter().zip(&weights(twin)) {
                    // The softmax ignores a shift shared by a query's scores, so
                    // this gradient is zero but for rounding, which Adam scales
                    // up to a full step. It moves no output.
                    if name == "attn.k.bias" {
                        continue;
                    }
                    let d = a.iter().zip(b).map(|(x, y)| (x - y).abs()).fold(0f32, f32::max);
                    assert!(d < 1e-5, "member {m} {name}: weights differ by {d}");
                }
            }
        }
    }

    /// A member leaves the stack in the per-member file format, unseen
    /// embedding rows reset as `--reset-unseen` asks, for its own rows only.
    #[test]
    fn a_stacked_member_saves_like_a_net_of_its_own() {
        let _guard = TRAIN_SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let cfg = small_attn_cfg();
        let dev = Trainer::new_device().unwrap();
        let nets = (0..2)
            .map(|s| {
                let mut t = Trainer::new_on(&cfg, 1e-3, dev.clone()).unwrap();
                reseed_params(&t.varmap, &t.dev, s);
                t.track_seen_cards(cfg.vocab);
                t
            })
            .collect();
        let mut stack = StackedTrainer::new(nets).unwrap();
        let mut rng = StdRng::seed_from_u64(9);
        // Member 0 sees card 3 only, member 1 card 7 only.
        let rows = [3u16, 7].map(|card| {
            let mut state = crabomination_nn::EncodedState::default();
            state.push(0, crabomination_nn::EncodedObject { card, feats: [0.5; crabomination_nn::OBJ_FEATS] });
            TrainRow { state, ..random_row(&mut rng, cfg.vocab) }
        });
        let batches: Vec<Vec<(&TrainRow, f32)>> = rows.iter().map(|r| vec![(r, r.win); 4]).collect();
        stack.train_step_with_targets(&batches).unwrap();
        for (m, net) in stack.nets().unwrap().iter().enumerate() {
            let path = std::env::temp_dir().join(format!("crab_stack_{}_{m}.safetensors", std::process::id()));
            net.save(&path).unwrap();
            let bytes = std::fs::read(&path).unwrap();
            let saved = candle_core::safetensors::load(&path, &candle_core::Device::Cpu).unwrap();
            let _ = std::fs::remove_file(&path);
            let engine = crabomination_nn::PlayNet::load(&bytes).expect("the engine loads a member");
            let (got, want) = (engine.forward(&rows[m].state), net.predict_win(&rows[m].state).unwrap());
            assert!((got - want).abs() < 1e-4, "engine {got} vs candle {want}");
            let live = weights(net);
            assert_eq!(saved.len(), live.len(), "one tensor a parameter");
            let emb: Vec<Vec<f32>> = saved["emb.weight"].to_vec2().unwrap();
            let seen = [3usize, 7][m];
            for (i, row) in emb.iter().enumerate() {
                assert_eq!(*row == emb[0], i != seen, "member {m} card {i}");
            }
        }
    }
}
