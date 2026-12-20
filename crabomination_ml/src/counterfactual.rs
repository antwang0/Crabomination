//! FRA counterfactual roots. Each root owns a variable-length list of
//! actions. Targets are paired win shares, never V9 trajectory outcomes.
use candle_core::{Device, Result, Tensor};
use crabomination_nn::{EncodedState, NUM_GROUPS, OBJ_FEATS};
use serde::Deserialize;

pub const WIDTH: usize = 45;
/// One group row: a kind and its (feature index, value) pairs.
type GroupRow = (u16, Vec<(usize, f32)>);

#[derive(Deserialize)]
struct State {
    global: Vec<f32>,
    groups: Vec<Vec<GroupRow>>,
    width: usize,
}
#[derive(Deserialize)]
struct Record {
    version: u32,
    state: State,
    actions: Vec<Action>,
    weight: f32,
}
#[derive(Deserialize)]
pub struct Action {
    pub cards: [u32; 3],
    pub enabled: [Vec<String>; 2],
    pub features: Vec<f32>,
    pub value: f32,
    pub visits: u32,
}
pub struct Decision {
    pub root: EncodedState,
    pub actions: Vec<Action>,
    pub weight: f32,
}

impl Decision {
    pub fn parse(line: &str, vocab: usize) -> std::result::Result<Self, String> {
        let Record {
            version,
            state,
            actions,
            weight,
        } = serde_json::from_str(line).map_err(|e| e.to_string())?;
        let mut root = EncodedState::default();
        if version != 1
            || state.width != OBJ_FEATS
            || state.groups.len() != NUM_GROUPS
            || state.global.len() != root.global.len()
            || !state.global.iter().all(|x| x.is_finite())
        {
            return Err("incompatible counterfactual state".into());
        }
        root.global.copy_from_slice(&state.global);
        for (i, group) in state.groups.into_iter().enumerate() {
            for (card, values) in group {
                if card as usize >= vocab {
                    return Err("invalid card".into());
                }
                let o = root.push_default(i);
                o.card = card;
                for (j, v) in values {
                    if j >= OBJ_FEATS || !v.is_finite() {
                        return Err("invalid object".into());
                    }
                    o.feats[j] = v;
                }
            }
        }
        if actions.len() < 2
            || !weight.is_finite()
            || weight <= 0.
            || actions.iter().any(|a| {
                a.features.len() != WIDTH
                    || !a.features.iter().all(|x| x.is_finite())
                    || a.cards.iter().any(|c| *c as usize >= vocab)
                    || !(0.0..=1.0).contains(&a.value)
                    || a.visits == 0
                    || a.visits != actions[0].visits
            })
        {
            return Err("invalid counterfactual actions".into());
        }
        Ok(Self {
            root,
            actions,
            weight,
        })
    }
}

/// Action rows for decision i occupy offsets[i]..offsets[i+1]. Group
/// losses by root before applying its weight so wide menus do not dominate.
pub struct ActionBatch {
    pub roots: super::Batch,
    pub offsets: Vec<usize>,
    pub cards: Tensor,
    /// [action, now or after untapping lands, spell]. Zero-padded vocabulary IDs.
    pub enabled: Tensor,
    pub features: Tensor,
    pub values: Tensor,
    pub visits: Tensor,
    pub weights: Tensor,
}
pub fn batch(rows: &[Decision], dev: &Device) -> Result<ActionBatch> {
    if rows.is_empty() {
        candle_core::bail!("empty counterfactual batch")
    }
    let mut offsets = vec![0];
    let width = rows
        .iter()
        .flat_map(|r| &r.actions)
        .flat_map(|a| &a.enabled)
        .map(Vec::len)
        .max()
        .unwrap_or(0)
        .max(1);
    let vocab = crabomination::server::net_eval::vocab();
    let mut enabled = vec![];
    let mut cards = vec![];
    let mut features = vec![];
    let mut values = vec![];
    let mut visits = vec![];
    for row in rows {
        for a in &row.actions {
            cards.extend_from_slice(&a.cards);
            for names in &a.enabled {
                let end = enabled.len() + width;
                enabled.extend(names.iter().map(|s| u32::from(vocab.index_of(s))));
                enabled.resize(end, 0);
            }
            features.extend_from_slice(&a.features);
            values.push(a.value);
            visits.push(a.visits);
        }
        offsets.push(values.len());
    }
    let n = values.len();
    Ok(ActionBatch {
        roots: super::make_state_batch(&rows.iter().map(|r| &r.root).collect::<Vec<_>>(), dev)?,
        offsets,
        enabled: Tensor::from_vec(enabled, (n, 2, width), dev)?,
        cards: Tensor::from_vec(cards, (n, 3), dev)?,
        features: Tensor::from_vec(features, (n, WIDTH), dev)?,
        values: Tensor::from_vec(values, n, dev)?,
        visits: Tensor::from_vec(visits, n, dev)?,
        weights: Tensor::from_vec(
            rows.iter().map(|r| r.weight).collect::<Vec<_>>(),
            rows.len(),
            dev,
        )?,
    })
}
