//! The **table net**: one value net for every seat count (ML_NOTES "One net
//! for every mode", step 1).
//!
//! [`PlayNet`](crate::PlayNet) is two-seat by type (self/opp groups, scalar
//! win head). This net reads a table instead:
//!
//! * **Slots.** Slot 0 is the encoded seat; slots 1.. are the other living
//!   seats in turn order (slot 1 plays next). Each slot has a row of
//!   [`SEAT_FEATS`] and objects grouped by [`TABLE_ZONES`] zones; only slot
//!   0 has hand or library objects — the encoder never sees another seat's
//!   hidden cards.
//! * **Objects.** `relu(W_obj · [name ⊕ description ⊕ feats])`, one matrix
//!   for every slot and zone. *Name* is a learned row per card (frozen
//!   vocabulary, index 0 unknown). *Description* is the mean of learned
//!   rows for the card's hashed descriptor tokens, so an unseen card still
//!   says what it does. Descriptors are stored once per distinct card
//!   ([`TableState::add_desc`]) and objects point at them.
//! * **Interaction** (optional, `tblocks.*`): the play net's pre-LN
//!   transformer blocks over every object, with zone and slot tags added
//!   into the stream at entry.
//! * **Seats.** Each (slot, zone) group is mean- and max-pooled; a slot's
//!   pools plus its seat features go through one shared seat layer, plus a
//!   learned per-slot row (turn-order distance, capped at [`SLOT_TAGS`]).
//! * **Trunk.** `[me ⊕ mean(opponents) ⊕ max(opponents) ⊕ globals]` through
//!   two relu layers. Any number of opponents pools to the same width.
//! * **Value.** One logit per slot, `value2 · relu(value1 · [trunk ⊕ seat])`,
//!   softmaxed over the living slots. At two slots that is
//!   `sigmoid(l0 − l1)`: the duel is the N = 2 case, not a separate head.
//!
//! Tensor names are disjoint from the play net's where shapes differ
//! (`name_emb`, not `emb`), so neither loader accepts the other's file. The
//! trainer mirrors this module in `crabomination_ml::table`, held to the
//! same numbers by parity tests.

use super::{
    NnError, Reader, TBlock, Tensor2, count_tblocks, get_tensor, load_tblocks, run_tblocks,
};

/// Zones per slot, in group order. Group `g = slot * TABLE_ZONES + zone`.
pub const TABLE_ZONES: usize = 6;
pub const Z_BF: usize = 0;
pub const Z_GY: usize = 1;
/// Stack items the slot's seat controls, depth from the top in feature 36.
pub const Z_STACK: usize = 2;
/// The command zone (CR 408): public, so every slot has one.
pub const Z_COMMAND: usize = 3;
/// Slot 0 only.
pub const Z_HAND: usize = 4;
/// Slot 0 only: the seat's own library as a multiset, one object per name,
/// remaining count in feature 27 (as the play net's library group).
pub const Z_LIB: usize = 5;

/// Per-object features: the play net's [`OBJ_FEATS`](crate::OBJ_FEATS)
/// block, same indices and scales, then four table-only ones:
///
/// * 59 is a commander (CR 903.3).
/// * 60 commander tax while in the command zone: `{2}` per earlier cast
///   (CR 903.8), / 6.
/// * 61 attacking the encoded seat, or a planeswalker it controls. Feature 10
///   says "attacking"; in a pod *whom* is the whole question.
/// * 62 goaded (CR 701.15): must attack, and not its goader.
pub const TABLE_OBJ_FEATS: usize = crate::OBJ_FEATS + 4;

/// Per-seat features. Indices are the encoder's (`server::encode_table`);
/// the count is what the weights are shaped by.
pub const SEAT_FEATS: usize = 38;

/// Game-wide features (turn, step, stack, seats alive, format bits).
pub const TABLE_GLOBAL_FEATS: usize = 16;

/// Distinct slot tags. Slots past the last share its tag — a nine-seat pod
/// still encodes, its farthest seats just read as "far".
pub const SLOT_TAGS: usize = 8;

/// Descriptor token buckets: the rows of `tok_emb`. The engine hashes each
/// token into `1..DESC_BUCKETS`; 0 is never emitted.
pub const DESC_BUCKETS: usize = 16384;

/// [`TableObject::desc`] for an object with no descriptor (a face-down
/// card, or an unknown stack source).
pub const NO_DESC: u16 = u16::MAX;

/// Standard trainer sizes (a file's shapes win at load time).
pub const SEAT_HIDDEN: usize = 128;
pub const VALUE_HIDDEN: usize = 64;
/// The belief head's query/key width (`belief.*`).
pub const BELIEF_HIDDEN: usize = 64;

/// The tag row slot `slot` reads.
#[inline]
pub fn slot_tag(slot: usize) -> usize {
    slot.min(SLOT_TAGS - 1)
}

#[derive(Debug, Clone, PartialEq)]
pub struct TableObject {
    /// Name-embedding index; 0 is unknown.
    pub card: u16,
    /// Index into the state's descriptor table, or [`NO_DESC`].
    pub desc: u16,
    pub feats: [f32; TABLE_OBJ_FEATS],
}

impl Default for TableObject {
    fn default() -> Self {
        Self { card: 0, desc: NO_DESC, feats: [0.0; TABLE_OBJ_FEATS] }
    }
}

/// A game's card pool (the sealed set, the cube list, or the decklists'
/// union), each card as its name index and descriptor tokens. One per game,
/// shared by its rows (`Arc`) and encoded once; the belief head scores its
/// cards (ML_NOTES "One model for every mode — the user's 2026-11-02
/// additions").
#[derive(Debug, Clone, Default)]
pub struct TablePool {
    cards: Vec<u16>,
    desc_tokens: Vec<u16>,
    desc_ends: Vec<u32>,
    /// [`id`](Self::id), once asked for: every forward of a game does.
    id: std::sync::OnceLock<u64>,
}

/// By its cards, whether or not either's id has been asked for.
impl PartialEq for TablePool {
    fn eq(&self, other: &Self) -> bool {
        self.cards == other.cards && self.desc_tokens == other.desc_tokens && self.desc_ends == other.desc_ends
    }
}

impl TablePool {
    /// Append a card: its name index and descriptor tokens.
    pub fn push(&mut self, card: u16, tokens: &[u16]) {
        self.cards.push(card);
        self.desc_tokens.extend_from_slice(tokens);
        self.desc_ends.push(self.desc_tokens.len() as u32);
        self.id = std::sync::OnceLock::new();
    }

    pub fn len(&self) -> usize {
        self.cards.len()
    }

    pub fn is_empty(&self) -> bool {
        self.cards.is_empty()
    }

    /// Card `i`'s name index.
    pub fn card(&self, i: usize) -> u16 {
        self.cards[i]
    }

    /// Card `i`'s descriptor tokens.
    pub fn desc(&self, i: usize) -> &[u16] {
        let start = if i == 0 { 0 } else { self.desc_ends[i - 1] as usize };
        &self.desc_tokens[start..self.desc_ends[i] as usize]
    }

    /// A content hash (FNV-1a over the cards and tokens): the engine's
    /// per-game embedding cache and the shard writer's dedup key.
    pub fn id(&self) -> u64 {
        *self.id.get_or_init(|| self.hash())
    }

    fn hash(&self) -> u64 {
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        let mut eat = |x: u32| {
            for b in x.to_le_bytes() {
                h ^= b as u64;
                h = h.wrapping_mul(0x100_0000_01b3);
            }
        };
        eat(self.cards.len() as u32);
        for &c in &self.cards {
            eat(c as u32);
        }
        for &t in &self.desc_tokens {
            eat(t as u32);
        }
        for &e in &self.desc_ends {
            eat(e);
        }
        h
    }
}

/// A whole table from one seat's point of view. Seats first
/// ([`TableState::with_seats`]), then objects in group order — slot-major,
/// zone-minor — in one buffer, like [`EncodedState`](crate::EncodedState).
#[derive(Debug, Clone, PartialEq)]
pub struct TableState {
    pub global: [f32; TABLE_GLOBAL_FEATS],
    seats: Vec<[f32; SEAT_FEATS]>,
    objs: Vec<TableObject>,
    /// Objects per group, `seats.len() * TABLE_ZONES` entries.
    counts: Vec<u32>,
    /// Every descriptor's tokens, back to back.
    desc_tokens: Vec<u16>,
    /// End offset of each descriptor in `desc_tokens`.
    desc_ends: Vec<u32>,
    /// The game's card pool, when the recorder supplied one.
    pub pool: Option<std::sync::Arc<TablePool>>,
}

impl Default for TableState {
    fn default() -> Self {
        Self::with_seats(0)
    }
}

impl TableState {
    /// An empty table with `n` zeroed seat rows.
    pub fn with_seats(n: usize) -> Self {
        Self {
            global: [0.0; TABLE_GLOBAL_FEATS],
            seats: vec![[0.0; SEAT_FEATS]; n],
            objs: Vec::new(),
            counts: vec![0; n * TABLE_ZONES],
            desc_tokens: Vec::new(),
            desc_ends: Vec::new(),
            pool: None,
        }
    }

    pub fn seat_count(&self) -> usize {
        self.seats.len()
    }

    /// A hash of everything the state encodes but its pool (FNV-1a over the
    /// features' bits): equal states hash equal, so a caller can cache a
    /// forward pass by it.
    pub fn fingerprint(&self) -> u64 {
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        let mut eat = |x: u32| {
            h ^= x as u64;
            h = h.wrapping_mul(0x100_0000_01b3);
        };
        self.global.iter().for_each(|v| eat(v.to_bits()));
        eat(self.seats.len() as u32);
        self.seats.iter().flatten().for_each(|v| eat(v.to_bits()));
        for o in &self.objs {
            eat(o.card as u32 | (o.desc as u32) << 16);
            o.feats.iter().for_each(|v| eat(v.to_bits()));
        }
        self.counts.iter().for_each(|&c| eat(c));
        self.desc_tokens.iter().for_each(|&t| eat(t as u32));
        self.desc_ends.iter().for_each(|&e| eat(e));
        h
    }

    pub fn seat(&self, slot: usize) -> &[f32; SEAT_FEATS] {
        &self.seats[slot]
    }

    pub fn seat_mut(&mut self, slot: usize) -> &mut [f32; SEAT_FEATS] {
        &mut self.seats[slot]
    }

    pub fn reserve(&mut self, n: usize) {
        self.objs.reserve(n);
    }

    /// Every object, in group order.
    pub fn objects(&self) -> &[TableObject] {
        &self.objs
    }

    pub fn len(&self) -> usize {
        self.objs.len()
    }

    pub fn is_empty(&self) -> bool {
        self.objs.is_empty()
    }

    pub fn group_len(&self, slot: usize, zone: usize) -> usize {
        self.counts[slot * TABLE_ZONES + zone] as usize
    }

    pub fn group(&self, slot: usize, zone: usize) -> &[TableObject] {
        let g = slot * TABLE_ZONES + zone;
        let start: usize = self.counts[..g].iter().map(|&c| c as usize).sum();
        &self.objs[start..start + self.counts[g] as usize]
    }

    /// `(slot, zone, objects)` for every group, walking the buffer once.
    pub fn groups(&self) -> impl Iterator<Item = (usize, usize, &[TableObject])> {
        let mut start = 0usize;
        self.counts.iter().enumerate().map(move |(g, &c)| {
            let s = start;
            start += c as usize;
            (g / TABLE_ZONES, g % TABLE_ZONES, &self.objs[s..start])
        })
    }

    /// Append to group (`slot`, `zone`). Groups fill in order.
    pub fn push(&mut self, slot: usize, zone: usize, o: TableObject) {
        let g = slot * TABLE_ZONES + zone;
        debug_assert!(
            self.counts[g + 1..].iter().all(|&c| c == 0),
            "TableState groups must be filled in order (pushing slot {slot} zone {zone})"
        );
        debug_assert!(
            o.desc == NO_DESC || (o.desc as usize) < self.desc_ends.len(),
            "object names descriptor {} of {}",
            o.desc,
            self.desc_ends.len()
        );
        self.objs.push(o);
        self.counts[g] += 1;
    }

    /// Append a zeroed object (no descriptor) and hand back a handle to
    /// fill in place.
    pub fn push_default(&mut self, slot: usize, zone: usize) -> &mut TableObject {
        self.push(slot, zone, TableObject::default());
        self.objs.last_mut().expect("just pushed")
    }

    /// Register a descriptor and return its index. The caller deduplicates
    /// (one descriptor per distinct card is the point of the table).
    pub fn add_desc(&mut self, tokens: &[u16]) -> u16 {
        let i = self.desc_ends.len();
        assert!(i < NO_DESC as usize, "more than {} descriptors in one state", NO_DESC);
        self.desc_tokens.extend_from_slice(tokens);
        self.desc_ends.push(self.desc_tokens.len() as u32);
        i as u16
    }

    pub fn desc_count(&self) -> usize {
        self.desc_ends.len()
    }

    pub fn desc(&self, d: usize) -> &[u16] {
        let start = if d == 0 { 0 } else { self.desc_ends[d - 1] as usize };
        &self.desc_tokens[start..self.desc_ends[d] as usize]
    }
}

/// A labelled table position. Per-slot vectors are in the state's slot
/// order.
#[derive(Debug, Clone, PartialEq)]
pub struct TableRow {
    pub state: TableState,
    /// Each slot's share of the result: one-hot on the winner, split evenly
    /// across the seats a draw leaves standing. The value head's
    /// cross-entropy target.
    pub win: Vec<f32>,
    /// Each slot's final life over its starting life, clamped by the
    /// recorder — a training-only auxiliary target (the KataGo "why", per
    /// seat).
    pub life: Vec<f32>,
    /// Turns the game still ran from this snapshot, scaled — auxiliary.
    pub game_len: f32,
    /// One trajectory per (game, encoded seat), as [`crate::TrainRow::traj`].
    pub traj: u32,
    pub ply: u16,
    /// The absolute seat behind each slot: a successor row can have
    /// different slots (a seat left), so the λ-bootstrap maps by seat.
    pub seat_ids: Vec<u8>,
    /// The hidden truth, per slot, as indices into the state's pool (empty
    /// for slot 0, whose own cards the state shows, and without a pool):
    /// the cards in that seat's hand — the belief head's target...
    pub hand: Vec<Vec<u16>>,
    /// ...and its library, `(pool index, copies)`.
    pub library: Vec<Vec<(u16, u16)>>,
}

// ───────────────────────────── shard format ─────────────────────────────

/// Table shards carry their own magic: a play-net shard must never decode
/// as one of these, or the reverse.
pub const TABLE_SHARD_MAGIC: [u8; 4] = *b"CRTB";
/// Version 2 (2026-11-03): the game's card pool (each distinct one once per
/// shard), seat ids per slot, and each slot's hidden hand and library.
pub const TABLE_SHARD_VERSION: u32 = 2;

pub fn write_table_shard(rows: &[TableRow]) -> Vec<u8> {
    let mut out = Vec::with_capacity(16 + rows.len() * 1024);
    out.extend_from_slice(&TABLE_SHARD_MAGIC);
    out.extend_from_slice(&TABLE_SHARD_VERSION.to_le_bytes());
    // Every distinct pool once, rows pointing at it by index.
    let mut pools: Vec<(u64, &TablePool)> = Vec::new();
    let pool_index: Vec<u32> = rows
        .iter()
        .map(|r| match &r.state.pool {
            None => u32::MAX,
            Some(p) => {
                let id = p.id();
                match pools.iter().position(|(i, q)| *i == id && **q == **p) {
                    Some(i) => i as u32,
                    None => {
                        pools.push((id, p));
                        (pools.len() - 1) as u32
                    }
                }
            }
        })
        .collect();
    out.extend_from_slice(&(pools.len() as u32).to_le_bytes());
    for (_, p) in &pools {
        out.extend_from_slice(&(p.len() as u32).to_le_bytes());
        for i in 0..p.len() {
            out.extend_from_slice(&p.card(i).to_le_bytes());
            let toks = p.desc(i);
            out.extend_from_slice(&(toks.len() as u16).to_le_bytes());
            for t in toks {
                out.extend_from_slice(&t.to_le_bytes());
            }
        }
    }
    out.extend_from_slice(&(rows.len() as u32).to_le_bytes());
    let f32s = |out: &mut Vec<u8>, xs: &[f32]| {
        for v in xs {
            out.extend_from_slice(&v.to_le_bytes());
        }
    };
    for (row, &pi) in rows.iter().zip(&pool_index) {
        let s = &row.state;
        debug_assert_eq!(row.win.len(), s.seat_count());
        debug_assert_eq!(row.life.len(), s.seat_count());
        f32s(&mut out, &s.global);
        out.extend_from_slice(&(s.seat_count() as u16).to_le_bytes());
        for seat in &s.seats {
            f32s(&mut out, seat);
        }
        out.extend_from_slice(&(s.desc_count() as u16).to_le_bytes());
        for d in 0..s.desc_count() {
            let toks = s.desc(d);
            out.extend_from_slice(&(toks.len() as u16).to_le_bytes());
            for t in toks {
                out.extend_from_slice(&t.to_le_bytes());
            }
        }
        for (_, _, objs) in s.groups() {
            out.extend_from_slice(&(objs.len() as u16).to_le_bytes());
            for o in objs {
                out.extend_from_slice(&o.card.to_le_bytes());
                out.extend_from_slice(&o.desc.to_le_bytes());
                f32s(&mut out, &o.feats);
            }
        }
        f32s(&mut out, &row.win);
        f32s(&mut out, &row.life);
        f32s(&mut out, &[row.game_len]);
        out.extend_from_slice(&row.traj.to_le_bytes());
        out.extend_from_slice(&row.ply.to_le_bytes());
        out.extend_from_slice(&pi.to_le_bytes());
        debug_assert_eq!(row.seat_ids.len(), s.seat_count());
        out.extend_from_slice(&row.seat_ids[..s.seat_count()]);
        for slot in 0..s.seat_count() {
            let hand = row.hand.get(slot).map_or(&[][..], |h| &h[..]);
            out.extend_from_slice(&(hand.len() as u16).to_le_bytes());
            for i in hand {
                out.extend_from_slice(&i.to_le_bytes());
            }
            let lib = row.library.get(slot).map_or(&[][..], |l| &l[..]);
            out.extend_from_slice(&(lib.len() as u16).to_le_bytes());
            for (i, n) in lib {
                out.extend_from_slice(&i.to_le_bytes());
                out.extend_from_slice(&n.to_le_bytes());
            }
        }
    }
    out
}

/// `None` on any magic / version / length mismatch — a stale or torn shard
/// is dropped whole.
pub fn read_table_shard(bytes: &[u8]) -> Option<Vec<TableRow>> {
    let mut r = Reader { b: bytes, pos: 0 };
    if r.take(4)? != TABLE_SHARD_MAGIC || r.u32()? != TABLE_SHARD_VERSION {
        return None;
    }
    let n_pools = r.u32()? as usize;
    let mut pools: Vec<std::sync::Arc<TablePool>> = Vec::with_capacity(n_pools);
    let mut toks: Vec<u16> = Vec::new();
    for _ in 0..n_pools {
        let len = r.u32()? as usize;
        let mut p = TablePool::default();
        for _ in 0..len {
            let card = r.u16()?;
            let nt = r.u16()? as usize;
            toks.clear();
            for _ in 0..nt {
                toks.push(r.u16()?);
            }
            p.push(card, &toks);
        }
        pools.push(std::sync::Arc::new(p));
    }
    let n = r.u32()? as usize;
    let mut rows = Vec::with_capacity(n);
    for _ in 0..n {
        let mut global = [0.0f32; TABLE_GLOBAL_FEATS];
        for g in global.iter_mut() {
            *g = r.f32()?;
        }
        let seats = r.u16()? as usize;
        let mut s = TableState::with_seats(seats);
        s.global = global;
        for slot in 0..seats {
            for f in s.seat_mut(slot).iter_mut() {
                *f = r.f32()?;
            }
        }
        let descs = r.u16()? as usize;
        let mut toks = Vec::new();
        for _ in 0..descs {
            let len = r.u16()? as usize;
            toks.clear();
            for _ in 0..len {
                toks.push(r.u16()?);
            }
            s.add_desc(&toks);
        }
        for g in 0..seats * TABLE_ZONES {
            let len = r.u16()? as usize;
            for _ in 0..len {
                let card = r.u16()?;
                let desc = r.u16()?;
                if desc != NO_DESC && desc as usize >= descs {
                    return None;
                }
                let mut feats = [0.0f32; TABLE_OBJ_FEATS];
                for f in feats.iter_mut() {
                    *f = r.f32()?;
                }
                s.push(g / TABLE_ZONES, g % TABLE_ZONES, TableObject { card, desc, feats });
            }
        }
        let mut win = vec![0.0f32; seats];
        for w in win.iter_mut() {
            *w = r.f32()?;
        }
        let mut life = vec![0.0f32; seats];
        for l in life.iter_mut() {
            *l = r.f32()?;
        }
        let game_len = r.f32()?;
        let traj = r.u32()?;
        let ply = r.u16()?;
        let pi = r.u32()?;
        if pi != u32::MAX {
            s.pool = Some(pools.get(pi as usize)?.clone());
        }
        let seat_ids = r.take(seats)?.to_vec();
        let (mut hand, mut library) = (Vec::with_capacity(seats), Vec::with_capacity(seats));
        for _ in 0..seats {
            let nh = r.u16()? as usize;
            let mut h = Vec::with_capacity(nh);
            for _ in 0..nh {
                h.push(r.u16()?);
            }
            hand.push(h);
            let nl = r.u16()? as usize;
            let mut l = Vec::with_capacity(nl);
            for _ in 0..nl {
                l.push((r.u16()?, r.u16()?));
            }
            library.push(l);
        }
        rows.push(TableRow { state: s, win, life, game_len, traj, ply, seat_ids, hand, library });
    }
    (r.pos == bytes.len()).then_some(rows)
}

// ───────────────────────────── inference net ────────────────────────────

/// The optional interaction stack: zone and slot tags, then blocks.
#[derive(Debug, Clone)]
struct TableStack {
    tag_zone: Tensor2, // [TABLE_ZONES, h]
    tag_slot: Tensor2, // [SLOT_TAGS, h]
    blocks: Vec<TBlock>,
}

/// The table value net, loaded from a trainer-exported safetensors file.
#[derive(Debug, Clone)]
pub struct TableNet {
    name_emb: Tensor2, // [vocab, E]
    tok_emb: Tensor2,  // [DESC_BUCKETS, E]
    obj_w: Tensor2,    // [h, 2E + TABLE_OBJ_FEATS]
    obj_b: Vec<f32>,
    stack: Option<TableStack>,
    seat_w: Tensor2, // [SH, TABLE_ZONES * 2h + SEAT_FEATS]
    seat_b: Vec<f32>,
    seat_slot: Tensor2, // [SLOT_TAGS, SH]
    trunk1_w: Tensor2,  // [h1, 3 SH + TABLE_GLOBAL_FEATS]
    trunk1_b: Vec<f32>,
    trunk2_w: Tensor2, // [h2, h1]
    trunk2_b: Vec<f32>,
    value1_w: Tensor2, // [VH, h2 + SH]
    value1_b: Vec<f32>,
    value2_w: Tensor2, // [1, VH]
    value2_b: Vec<f32>,
    /// The trunk reads the game's card pool (`trunk1` is `2h` wider): see
    /// [`TablePool`].
    pool: bool,
    belief: Option<TableBelief>,
    /// Process-unique, so the pool-encoding cache can tell nets apart.
    uid: u64,
}

/// `belief.*` — see the trainer's `BeliefModel`.
#[derive(Debug, Clone)]
struct TableBelief {
    b1_w: Tensor2, // [BH, h2 + SH]
    b1_b: Vec<f32>,
    qh_w: Tensor2, // [BH, BH]
    qh_b: Vec<f32>,
    ql_w: Tensor2,
    ql_b: Vec<f32>,
    key_w: Tensor2, // [BH, h]
    key_b: Vec<f32>,
}

/// A pool through one net's object layer: every card's embedding `[P, h]`
/// and the mean ⊕ max summary the trunk reads.
struct PoolEnc {
    h: Vec<f32>,
    summary: Vec<f32>,
    /// The belief head's key per pool card, built on the first belief read.
    keys: std::cell::OnceCell<Vec<f32>>,
}

thread_local! {
    /// `(net uid, pool id) -> encoding`. A game's pool is encoded once per
    /// net per thread; a leaf reads the summary for free. Small, cleared
    /// when it grows past a handful of games' worth.
    static POOL_CACHE: std::cell::RefCell<std::collections::HashMap<(u64, u64), std::rc::Rc<PoolEnc>>> =
        std::cell::RefCell::new(std::collections::HashMap::new());
}

impl TableNet {
    pub fn vocab_size(&self) -> usize {
        self.name_emb.rows
    }

    /// Grow the name table to `new_vocab` rows — see
    /// [`PlayNet::pad_vocab`](crate::PlayNet::pad_vocab).
    pub fn pad_vocab(&mut self, new_vocab: usize) -> Result<(), NnError> {
        if new_vocab < self.name_emb.rows {
            return Err(NnError::BadTensor(
                "name_emb.weight",
                format!(
                    "net vocab {} is larger than the encoder's {new_vocab}",
                    self.name_emb.rows
                ),
            ));
        }
        self.name_emb.pad_rows_with_row0(new_vocab);
        Ok(())
    }

    /// `(emb_dim, obj_hidden, seat_hidden, h1, h2, value_hidden, blocks)`
    /// as the file carries them.
    pub fn arch(&self) -> (usize, usize, usize, usize, usize, usize, usize) {
        (
            self.name_emb.cols,
            self.obj_w.rows,
            self.seat_w.rows,
            self.trunk1_w.rows,
            self.trunk2_w.rows,
            self.value1_w.rows,
            self.stack.as_ref().map_or(0, |s| s.blocks.len()),
        )
    }

    /// Parse a safetensors byte buffer. Training-only heads (`head_life.*`,
    /// `head_len.*`) are ignored; anything the forward pass reads is checked
    /// against the rest of the net here, so [`Self::forward`] can trust it.
    pub fn load(bytes: &[u8]) -> Result<TableNet, NnError> {
        let st = safetensors::SafeTensors::deserialize(bytes)
            .map_err(|e| NnError::BadFile(e.to_string()))?;
        let get = |name: &'static str| get_tensor(&st, name);
        let bias = |name: &'static str| get(name).map(|t| t.data);

        // The stack is all-or-nothing: both tags and at least one block, or
        // none (a partial set would run the wrong architecture).
        let n_blocks = count_tblocks(&st);
        let tags =
            ["tag_zone.weight", "tag_slot.weight"].iter().filter(|n| st.tensor(n).is_ok()).count();
        let stack = match (tags, n_blocks) {
            (0, 0) => None,
            (2, n) if n > 0 => Some(TableStack {
                tag_zone: get("tag_zone.weight")?,
                tag_slot: get("tag_slot.weight")?,
                blocks: load_tblocks(&st, n)?,
            }),
            _ => {
                return Err(NnError::BadTensor(
                    "tag_*/tblocks.*",
                    format!(
                        "{tags} of 2 tags with {n_blocks} blocks — the stack is all or nothing"
                    ),
                ));
            }
        };

        let net = TableNet {
            name_emb: get("name_emb.weight")?,
            tok_emb: get("tok_emb.weight")?,
            obj_w: get("obj.weight")?,
            obj_b: bias("obj.bias")?,
            stack,
            seat_w: get("seat.weight")?,
            seat_b: bias("seat.bias")?,
            seat_slot: get("seat_slot.weight")?,
            trunk1_w: get("trunk1.weight")?,
            trunk1_b: bias("trunk1.bias")?,
            trunk2_w: get("trunk2.weight")?,
            trunk2_b: bias("trunk2.bias")?,
            value1_w: get("value1.weight")?,
            value1_b: bias("value1.bias")?,
            value2_w: get("value2.weight")?,
            value2_b: bias("value2.bias")?,
            pool: false,
            belief: None,
            uid: {
                static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
                NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
            },
        };
        const BELIEF: [&str; 8] = [
            "belief.b1.weight",
            "belief.b1.bias",
            "belief.q_hand.weight",
            "belief.q_hand.bias",
            "belief.q_lib.weight",
            "belief.q_lib.bias",
            "belief.key.weight",
            "belief.key.bias",
        ];
        let belief_present = BELIEF.iter().filter(|n| st.tensor(n).is_ok()).count();
        let belief = match belief_present {
            0 => None,
            8 => Some(TableBelief {
                b1_w: get("belief.b1.weight")?,
                b1_b: bias("belief.b1.bias")?,
                qh_w: get("belief.q_hand.weight")?,
                qh_b: bias("belief.q_hand.bias")?,
                ql_w: get("belief.q_lib.weight")?,
                ql_b: bias("belief.q_lib.bias")?,
                key_w: get("belief.key.weight")?,
                key_b: bias("belief.key.bias")?,
            }),
            _ => return Err(NnError::BadTensor("belief.*", "some of its tensors present without the rest".into())),
        };
        let mut net = net;
        let (sh0, g0, h0) = (net.seat_w.rows, TABLE_GLOBAL_FEATS, net.obj_w.rows);
        net.pool = net.trunk1_w.cols == 3 * sh0 + g0 + 2 * h0;
        if belief.is_some() && !net.pool {
            return Err(NnError::BadTensor("belief.*", "present without the pool input".into()));
        }
        net.belief = belief;

        let e = net.name_emb.cols;
        let h = net.obj_w.rows;
        let sh = net.seat_w.rows;
        let h1 = net.trunk1_w.rows;
        let h2 = net.trunk2_w.rows;
        let vh = net.value1_w.rows;
        for (name, ok) in [
            ("tok_emb.weight", net.tok_emb.rows == DESC_BUCKETS && net.tok_emb.cols == e),
            ("obj.weight", net.obj_w.cols == 2 * e + TABLE_OBJ_FEATS),
            ("obj.bias", net.obj_b.len() == h),
            ("seat.weight", net.seat_w.cols == TABLE_ZONES * 2 * h + SEAT_FEATS),
            ("seat.bias", net.seat_b.len() == sh),
            ("seat_slot.weight", net.seat_slot.rows == SLOT_TAGS && net.seat_slot.cols == sh),
            ("trunk1.weight", net.trunk1_w.cols == 3 * sh + TABLE_GLOBAL_FEATS + if net.pool { 2 * h } else { 0 }),
            ("trunk1.bias", net.trunk1_b.len() == h1),
            ("trunk2.weight", net.trunk2_w.cols == h1),
            ("trunk2.bias", net.trunk2_b.len() == h2),
            ("value1.weight", net.value1_w.cols == h2 + sh),
            ("value1.bias", net.value1_b.len() == vh),
            ("value2.weight", net.value2_w.rows == 1 && net.value2_w.cols == vh),
            ("value2.bias", net.value2_b.len() == 1),
        ] {
            if !ok {
                return Err(NnError::BadTensor(
                    name,
                    "shape inconsistent with the rest of the net".into(),
                ));
            }
        }
        if let Some(b) = &net.belief {
            let bh = b.b1_w.rows;
            let ok = b.b1_w.cols == h2 + sh
                && b.b1_b.len() == bh
                && (b.qh_w.rows, b.qh_w.cols, b.qh_b.len()) == (bh, bh, bh)
                && (b.ql_w.rows, b.ql_w.cols, b.ql_b.len()) == (bh, bh, bh)
                && (b.key_w.rows, b.key_w.cols, b.key_b.len()) == (bh, h, bh);
            if !ok {
                return Err(NnError::BadTensor("belief.*", "shapes inconsistent with the rest of the net".into()));
            }
        }
        if let Some(stk) = &net.stack {
            if !h.is_multiple_of(crate::ATTN_HEADS) {
                return Err(NnError::BadTensor(
                    "tblocks.*",
                    format!("obj_hidden {h} not divisible by {} heads", crate::ATTN_HEADS),
                ));
            }
            if stk.tag_zone.rows != TABLE_ZONES || stk.tag_zone.cols != h {
                return Err(NnError::BadTensor(
                    "tag_zone.weight",
                    format!("want {TABLE_ZONES}x{h}"),
                ));
            }
            if stk.tag_slot.rows != SLOT_TAGS || stk.tag_slot.cols != h {
                return Err(NnError::BadTensor("tag_slot.weight", format!("want {SLOT_TAGS}x{h}")));
            }
            for (i, blk) in stk.blocks.iter().enumerate() {
                if !blk.shapes_fit(h) {
                    return Err(NnError::BadTensor(
                        "tblocks.*",
                        format!("block {i} shapes inconsistent with obj_hidden {h}"),
                    ));
                }
            }
        }
        Ok(net)
    }

    /// Each slot's chance to win, in the state's slot order, summing to 1.
    /// Empty for a state with no seats.
    pub fn forward(&self, s: &TableState) -> Vec<f32> {
        let logits = self.logits(s);
        if logits.is_empty() {
            return logits;
        }
        let max = logits.iter().copied().fold(f32::NEG_INFINITY, f32::max);
        let exps: Vec<f32> = logits.iter().map(|l| (l - max).exp()).collect();
        let sum: f32 = exps.iter().sum();
        exps.into_iter().map(|e| e / sum).collect()
    }

    /// The encoded seat's (slot 0's) chance to win — the number a search
    /// leaf or a scored pilot reads.
    pub fn win_prob(&self, s: &TableState) -> f32 {
        self.forward(s).first().copied().unwrap_or(0.0)
    }

    /// Whether the net reads the card pool, and carries the belief head.
    pub fn has_pool(&self) -> bool {
        self.pool
    }

    pub fn has_belief(&self) -> bool {
        self.belief.is_some()
    }

    /// The value head's raw per-slot logits.
    pub fn logits(&self, s: &TableState) -> Vec<f32> {
        let Some((t2, z)) = self.core(s) else { return Vec::new() };
        let (seats, sh, h2) = (s.seat_count(), self.seat_w.rows, t2.len());
        // One logit per slot off [trunk ⊕ that slot's seat vector].
        let vin_w = self.value1_w.cols;
        let mut vin = vec![0.0f32; seats * vin_w];
        for slot in 0..seats {
            let row = &mut vin[slot * vin_w..(slot + 1) * vin_w];
            row[..h2].copy_from_slice(&t2);
            row[h2..].copy_from_slice(&z[slot * sh..(slot + 1) * sh]);
        }
        let vh = self.value1_w.rows;
        let mut u = vec![0.0f32; seats * vh];
        self.value1_w.matmul_t(&vin, seats, &mut u);
        for row in u.chunks_exact_mut(vh) {
            for (v, b) in row.iter_mut().zip(&self.value1_b) {
                *v = (*v + b).max(0.0);
            }
        }
        let mut logits = vec![0.0f32; seats];
        self.value2_w.matmul_t(&u, seats, &mut logits);
        for l in logits.iter_mut() {
            *l += self.value2_b[0];
        }
        logits
    }

    /// The belief head, per slot from 1: the logits over the state's pool of
    /// that seat's hand and of its library (`(hand, library)`, each `[P]`,
    /// softmaxed by the reader). `None` without the head or a pool.
    pub fn belief(&self, s: &TableState) -> Option<Vec<(Vec<f32>, Vec<f32>)>> {
        let b = self.belief.as_ref()?;
        let pool = s.pool.as_ref()?;
        let (t2, z) = self.core(s)?;
        let enc = self.pool_enc(pool);
        let (sh, bh) = (self.seat_w.rows, b.b1_w.rows);
        let p = pool.len();
        // The keys read the pool alone, so they ride the pool's cache entry:
        // a Commander pool's are 22,907 x BH, the bulk of a call's work.
        let keys = enc.keys.get_or_init(|| {
            let mut keys = vec![0.0f32; p * bh];
            b.key_w.matmul_t(&enc.h, p, &mut keys);
            for row in keys.chunks_exact_mut(bh) {
                for (v, bb) in row.iter_mut().zip(&b.key_b) {
                    *v += bb;
                }
            }
            keys
        });
        let mut out = Vec::new();
        let mut bin = vec![0.0f32; t2.len() + sh];
        bin[..t2.len()].copy_from_slice(&t2);
        for slot in 1..s.seat_count() {
            bin[t2.len()..].copy_from_slice(&z[slot * sh..(slot + 1) * sh]);
            let mut u = vec![0.0f32; bh];
            b.b1_w.matvec_t(&bin, &mut u);
            for (v, bb) in u.iter_mut().zip(&b.b1_b) {
                *v = (*v + bb).max(0.0);
            }
            let q = |w: &Tensor2, bias: &[f32]| {
                let mut q = vec![0.0f32; bh];
                w.matvec_t(&u, &mut q);
                for (v, bb) in q.iter_mut().zip(bias) {
                    *v += bb;
                }
                q
            };
            let (qh, ql) = (q(&b.qh_w, &b.qh_b), q(&b.ql_w, &b.ql_b));
            let dots = |q: &[f32]| -> Vec<f32> { keys.chunks_exact(bh).map(|k| k.iter().zip(q).map(|(a, b)| a * b).sum()).collect() };
            out.push((dots(&qh), dots(&ql)));
        }
        Some(out)
    }

    /// `pool` through this net's object layer, cached per thread.
    fn pool_enc(&self, pool: &TablePool) -> std::rc::Rc<PoolEnc> {
        let key = (self.uid, pool.id());
        if let Some(e) = POOL_CACHE.with(|c| c.borrow().get(&key).cloned()) {
            return e;
        }
        let (e, h, k) = (self.name_emb.cols, self.obj_w.rows, self.obj_w.cols);
        let p = pool.len();
        let mut x = vec![0.0f32; p * k];
        for i in 0..p {
            let row = &mut x[i * k..(i + 1) * k];
            let c = if (pool.card(i) as usize) < self.name_emb.rows { pool.card(i) as usize } else { 0 };
            row[..e].copy_from_slice(&self.name_emb.data[c * e..(c + 1) * e]);
            let toks = pool.desc(i);
            if !toks.is_empty() {
                for &t in toks {
                    let t = if (t as usize) < self.tok_emb.rows { t as usize } else { 0 };
                    for (acc, v) in row[e..2 * e].iter_mut().zip(&self.tok_emb.data[t * e..(t + 1) * e]) {
                        *acc += v;
                    }
                }
                let inv = 1.0 / toks.len() as f32;
                for v in row[e..2 * e].iter_mut() {
                    *v *= inv;
                }
            }
        }
        let mut hs = vec![0.0f32; p * h];
        if p > 0 {
            self.obj_w.matmul_t(&x, p, &mut hs);
        }
        for row in hs.chunks_exact_mut(h) {
            for (v, b) in row.iter_mut().zip(&self.obj_b) {
                *v = (*v + b).max(0.0);
            }
        }
        let mut summary = vec![0.0f32; 2 * h];
        if p > 0 {
            summary[h..].fill(f32::NEG_INFINITY);
            for row in hs.chunks_exact(h) {
                for j in 0..h {
                    summary[j] += row[j];
                    summary[h + j] = summary[h + j].max(row[j]);
                }
            }
            for v in summary[..h].iter_mut() {
                *v /= p as f32;
            }
        }
        let enc = std::rc::Rc::new(PoolEnc { h: hs, summary, keys: std::cell::OnceCell::new() });
        POOL_CACHE.with(|c| {
            let mut c = c.borrow_mut();
            if c.len() >= 16 {
                c.clear();
            }
            c.insert(key, enc.clone());
        });
        enc
    }

    /// The shared trunk: `(t2, z)` — the trunk's output and every slot's seat
    /// vector (`[seats · SH]`). `None` for a state with no seats.
    fn core(&self, s: &TableState) -> Option<(Vec<f32>, Vec<f32>)> {
        let seats = s.seat_count();
        if seats == 0 {
            return None;
        }
        let e = self.name_emb.cols;
        let h = self.obj_w.rows;
        let sh = self.seat_w.rows;

        // Descriptor embeddings, once per distinct card in the state: the
        // mean of the token rows. An empty descriptor embeds as zeros.
        let nd = s.desc_count();
        let mut demb = vec![0.0f32; nd * e];
        for d in 0..nd {
            let toks = s.desc(d);
            if toks.is_empty() {
                continue;
            }
            let row = &mut demb[d * e..(d + 1) * e];
            for &t in toks {
                let t = if (t as usize) < self.tok_emb.rows { t as usize } else { 0 };
                for (acc, v) in row.iter_mut().zip(&self.tok_emb.data[t * e..(t + 1) * e]) {
                    *acc += v;
                }
            }
            let inv = 1.0 / toks.len() as f32;
            for v in row.iter_mut() {
                *v *= inv;
            }
        }

        // Every object's input row, then the object layer as one product.
        let n = s.len();
        let k = self.obj_w.cols;
        let mut x = vec![0.0f32; n * k];
        let mut group = Vec::with_capacity(n);
        let mut i = 0;
        for (slot, zone, objs) in s.groups() {
            for o in objs {
                let row = &mut x[i * k..(i + 1) * k];
                let c = if (o.card as usize) < self.name_emb.rows { o.card as usize } else { 0 };
                row[..e].copy_from_slice(&self.name_emb.data[c * e..(c + 1) * e]);
                if o.desc != NO_DESC && (o.desc as usize) < nd {
                    let d = o.desc as usize;
                    row[e..2 * e].copy_from_slice(&demb[d * e..(d + 1) * e]);
                }
                row[2 * e..].copy_from_slice(&o.feats);
                group.push((slot, zone));
                i += 1;
            }
        }
        let mut hs = vec![0.0f32; n * h];
        self.obj_w.matmul_t(&x, n, &mut hs);
        for row in hs.chunks_exact_mut(h) {
            for (v, b) in row.iter_mut().zip(&self.obj_b) {
                *v = (*v + b).max(0.0);
            }
        }

        if let Some(stk) = &self.stack
            && n > 0
        {
            for (i, &(slot, zone)) in group.iter().enumerate() {
                let tz = &stk.tag_zone.data[zone * h..(zone + 1) * h];
                let ts = &stk.tag_slot.data[slot_tag(slot) * h..(slot_tag(slot) + 1) * h];
                for j in 0..h {
                    hs[i * h + j] += tz[j] + ts[j];
                }
            }
            run_tblocks(&stk.blocks, &mut hs, n, h);
        }

        // Mean and max per (slot, zone), laid out as each slot's seat-layer
        // input: its zones' pools, then its seat features.
        let seat_in_w = self.seat_w.cols;
        let mut seat_in = vec![0.0f32; seats * seat_in_w];
        let mut counts = vec![0usize; seats * TABLE_ZONES];
        for slot in 0..seats {
            for zone in 0..TABLE_ZONES {
                let base = slot * seat_in_w + zone * 2 * h;
                seat_in[base + h..base + 2 * h].fill(f32::NEG_INFINITY);
            }
        }
        for (i, &(slot, zone)) in group.iter().enumerate() {
            counts[slot * TABLE_ZONES + zone] += 1;
            let base = slot * seat_in_w + zone * 2 * h;
            for j in 0..h {
                let v = hs[i * h + j];
                seat_in[base + j] += v;
                let mx = &mut seat_in[base + h + j];
                *mx = mx.max(v);
            }
        }
        for slot in 0..seats {
            for zone in 0..TABLE_ZONES {
                let base = slot * seat_in_w + zone * 2 * h;
                let c = counts[slot * TABLE_ZONES + zone];
                if c == 0 {
                    seat_in[base..base + 2 * h].fill(0.0);
                    continue;
                }
                let inv = 1.0 / c as f32;
                for m in seat_in[base..base + h].iter_mut() {
                    *m *= inv;
                }
            }
            let fbase = slot * seat_in_w + TABLE_ZONES * 2 * h;
            seat_in[fbase..fbase + SEAT_FEATS].copy_from_slice(s.seat(slot));
        }

        // The seat layer, shared by every slot, plus the slot's own row.
        let mut z = vec![0.0f32; seats * sh];
        self.seat_w.matmul_t(&seat_in, seats, &mut z);
        for (slot, row) in z.chunks_exact_mut(sh).enumerate() {
            let tag = &self.seat_slot.data[slot_tag(slot) * sh..(slot_tag(slot) + 1) * sh];
            for ((v, b), t) in row.iter_mut().zip(&self.seat_b).zip(tag) {
                *v = (*v + b + t).max(0.0);
            }
        }

        // Trunk: me, the opponents' mean and max, the globals.
        let mut trunk_in = vec![0.0f32; self.trunk1_w.cols];
        trunk_in[..sh].copy_from_slice(&z[..sh]);
        if seats > 1 {
            let (mean, rest) = trunk_in[sh..3 * sh].split_at_mut(sh);
            rest.fill(f32::NEG_INFINITY);
            for row in z[sh..].chunks_exact(sh) {
                for j in 0..sh {
                    mean[j] += row[j];
                    rest[j] = rest[j].max(row[j]);
                }
            }
            let inv = 1.0 / (seats - 1) as f32;
            for m in mean.iter_mut() {
                *m *= inv;
            }
        }
        trunk_in[3 * sh..3 * sh + TABLE_GLOBAL_FEATS].copy_from_slice(&s.global);
        if self.pool
            && let Some(p) = &s.pool
        {
            let enc = self.pool_enc(p);
            trunk_in[3 * sh + TABLE_GLOBAL_FEATS..].copy_from_slice(&enc.summary);
        }
        let mut t1 = vec![0.0f32; self.trunk1_w.rows];
        self.trunk1_w.matvec_t(&trunk_in, &mut t1);
        for (v, b) in t1.iter_mut().zip(&self.trunk1_b) {
            *v = (*v + b).max(0.0);
        }
        let h2 = self.trunk2_w.rows;
        let mut t2 = vec![0.0f32; h2];
        self.trunk2_w.matvec_t(&t1, &mut t2);
        for (v, b) in t2.iter_mut().zip(&self.trunk2_b) {
            *v = (*v + b).max(0.0);
        }

        Some((t2, z))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::to_safetensors;

    /// The id is kept, but it is the content's: a card more is another pool,
    /// and having been asked for it makes no two pools differ.
    #[test]
    fn a_pools_kept_id_follows_its_cards() {
        let mut pool = TablePool::default();
        pool.push(3, &[1, 2]);
        let same = pool.clone();
        let id = pool.id();
        assert_eq!(pool, same);
        assert_eq!(same.id(), id);
        pool.push(4, &[]);
        assert_ne!(pool.id(), id);
        assert_ne!(pool, same);
    }

    fn row(seats: usize) -> TableRow {
        let mut s = TableState::with_seats(seats);
        s.global[0] = 0.5;
        s.global[TABLE_GLOBAL_FEATS - 1] = 1.0;
        for slot in 0..seats {
            s.seat_mut(slot)[0] = slot as f32 * 0.25;
        }
        let d0 = s.add_desc(&[3, 9, 16_000]);
        let d1 = s.add_desc(&[]);
        let mut feats = [0.0; TABLE_OBJ_FEATS];
        feats[0] = 0.375;
        feats[TABLE_OBJ_FEATS - 1] = 1.0;
        s.push(0, Z_BF, TableObject { card: 7, desc: d0, feats });
        s.push(0, Z_HAND, TableObject { card: 2, desc: d1, feats: [0.5; TABLE_OBJ_FEATS] });
        s.push(
            seats - 1,
            Z_COMMAND,
            TableObject { card: 0, desc: NO_DESC, feats: [0.25; TABLE_OBJ_FEATS] },
        );
        let mut win = vec![0.0; seats];
        win[1] = 1.0;
        let mut pool = TablePool::default();
        pool.push(3, &[7, 8]);
        pool.push(0, &[]);
        pool.push(5, &[9]);
        s.pool = Some(std::sync::Arc::new(pool));
        let hand = (0..seats).map(|k| if k == 0 { vec![] } else { vec![0, 2] }).collect();
        let library = (0..seats).map(|k| if k == 0 { vec![] } else { vec![(1, 3), (2, 1)] }).collect();
        TableRow {
            state: s,
            win,
            life: vec![0.75; seats],
            game_len: 0.4,
            traj: 9,
            ply: 2,
            seat_ids: (0..seats as u8).rev().collect(),
            hand,
            library,
        }
    }

    #[test]
    fn table_shard_roundtrip_is_exact() {
        let rows = vec![row(2), row(4), row(6)];
        let bytes = write_table_shard(&rows);
        assert_eq!(read_table_shard(&bytes).expect("decodes"), rows);
        assert!(read_table_shard(&bytes[..bytes.len() - 1]).is_none(), "torn shard");
        let mut stale = bytes.clone();
        stale[4] ^= 0xFF;
        assert!(read_table_shard(&stale).is_none(), "version bump");
        // A play-net shard is not a table shard, whatever its length.
        assert!(read_table_shard(&crate::write_shard(&[])).is_none());
    }

    #[test]
    fn groups_walk_slot_major_and_descriptors_read_back() {
        let r = row(3);
        let s = &r.state;
        assert_eq!(s.seat_count(), 3);
        assert_eq!(s.desc(0), &[3, 9, 16_000]);
        assert!(s.desc(1).is_empty());
        let got: Vec<(usize, usize, usize)> = s
            .groups()
            .filter(|(_, _, o)| !o.is_empty())
            .map(|(sl, z, o)| (sl, z, o.len()))
            .collect();
        assert_eq!(got, vec![(0, Z_BF, 1), (0, Z_HAND, 1), (2, Z_COMMAND, 1)]);
        assert_eq!(s.group(2, Z_COMMAND)[0].feats[0], 0.25);
    }

    /// A net small enough to check by hand, as `(name, shape, data)`:
    /// E = 1, h = 1, SH = 1, h1 = h2 = VH = 1. Every weight that could hide
    /// a layout mistake is non-zero somewhere.
    fn tiny() -> Vec<(&'static str, Vec<usize>, Vec<f32>)> {
        let mut tok = vec![0.0f32; DESC_BUCKETS];
        tok[3] = 1.0;
        tok[5] = 3.0;
        // obj input [name, desc, feats...]: 1 on name, 1 on desc, 1 on feat 0.
        let mut obj = vec![0.0f32; 2 + TABLE_OBJ_FEATS];
        obj[0] = 1.0;
        obj[1] = 1.0;
        obj[2] = 1.0;
        // seat input [zone pools (mean, max) x 6, seat feats]: 1 on the
        // battlefield mean, 1 on seat feat 0.
        let seat_in = TABLE_ZONES * 2 + SEAT_FEATS;
        let mut seat = vec![0.0f32; seat_in];
        seat[0] = 1.0;
        seat[TABLE_ZONES * 2] = 1.0;
        // trunk [me, opp mean, opp max, globals]: me − opp mean.
        let mut trunk1 = vec![0.0f32; 3 + TABLE_GLOBAL_FEATS];
        trunk1[0] = 1.0;
        trunk1[1] = -1.0;
        vec![
            ("name_emb.weight", vec![3, 1], vec![0.0, 2.0, 0.5]),
            ("tok_emb.weight", vec![DESC_BUCKETS, 1], tok),
            ("obj.weight", vec![1, 2 + TABLE_OBJ_FEATS], obj),
            ("obj.bias", vec![1], vec![0.0]),
            ("seat.weight", vec![1, seat_in], seat),
            ("seat.bias", vec![1], vec![0.0]),
            ("seat_slot.weight", vec![SLOT_TAGS, 1], vec![0.0; SLOT_TAGS]),
            ("trunk1.weight", vec![1, 3 + TABLE_GLOBAL_FEATS], trunk1),
            ("trunk1.bias", vec![1], vec![0.0]),
            ("trunk2.weight", vec![1, 1], vec![1.0]),
            ("trunk2.bias", vec![1], vec![0.0]),
            // value input [t2, seat]: the trunk shifts every slot alike, the
            // seat vector separates them.
            ("value1.weight", vec![1, 2], vec![0.5, 1.0]),
            ("value1.bias", vec![1], vec![0.0]),
            ("value2.weight", vec![1, 1], vec![1.0]),
            ("value2.bias", vec![1], vec![0.0]),
        ]
    }

    /// The forward pass against arithmetic done on paper, including the
    /// descriptor mean and the softmax over slots.
    #[test]
    fn forward_matches_hand_computation() {
        let net = TableNet::load(&to_safetensors(&tiny())).expect("loads");
        let mut s = TableState::with_seats(3);
        let d = s.add_desc(&[3, 5]); // mean of 1.0 and 3.0 = 2.0
        let mut feats = [0.0; TABLE_OBJ_FEATS];
        feats[0] = 0.5;
        // Slot 0: card 1 (2.0) + desc 2.0 + 0.5 = 4.5 → seat 4.5 + feat.
        s.push(0, Z_BF, TableObject { card: 1, desc: d, feats });
        // Slot 2: card 2 (0.5), no desc, feat 0 → 0.5; a second object with
        // card 0 and feat 1.5 → 1.5; mean 1.0.
        s.push(2, Z_BF, TableObject { card: 2, desc: NO_DESC, feats: [0.0; TABLE_OBJ_FEATS] });
        let mut f2 = [0.0; TABLE_OBJ_FEATS];
        f2[0] = 1.5;
        s.push(2, Z_BF, TableObject { card: 0, desc: NO_DESC, feats: f2 });
        s.seat_mut(1)[0] = 0.25;
        // z = [4.5, 0.25, 1.0]; trunk = relu(me − mean(opp)) = 4.5 − 0.625 =
        // 3.875; each logit is 0.5 · 3.875 + z (relu of positives).
        let want_logits = [4.5f32 + 1.9375, 0.25 + 1.9375, 1.0 + 1.9375];
        let got = net.logits(&s);
        for (g, w) in got.iter().zip(want_logits) {
            assert!((g - w).abs() < 1e-5, "logits {got:?} want {want_logits:?}");
        }
        let probs = net.forward(&s);
        let sum: f32 = want_logits.iter().map(|l| l.exp()).sum();
        for (p, l) in probs.iter().zip(want_logits) {
            assert!((p - l.exp() / sum).abs() < 1e-6, "{probs:?}");
        }
        assert!((probs.iter().sum::<f32>() - 1.0).abs() < 1e-6);
        assert!((net.win_prob(&s) - probs[0]).abs() < 1e-9);
    }

    /// At two slots the per-seat softmax is the play net's scalar head:
    /// `p0 = sigmoid(l0 − l1)`.
    #[test]
    fn two_slots_are_a_sigmoid_of_the_logit_gap() {
        let net = TableNet::load(&to_safetensors(&tiny())).expect("loads");
        let mut s = TableState::with_seats(2);
        s.seat_mut(0)[0] = 1.25;
        s.seat_mut(1)[0] = 0.5;
        let l = net.logits(&s);
        let want = 1.0 / (1.0 + (-(l[0] - l[1])).exp());
        assert!((net.win_prob(&s) - want).abs() < 1e-6);
    }

    /// With the slot tags zeroed, opponents are a set: swapping two
    /// opponents' seats swaps their probabilities and leaves slot 0's alone.
    #[test]
    fn opponents_are_a_set_under_equal_slot_tags() {
        let net = TableNet::load(&to_safetensors(&tiny())).expect("loads");
        let mut a = TableState::with_seats(3);
        a.seat_mut(1)[0] = 0.75;
        a.seat_mut(2)[0] = 2.0;
        let mut b = TableState::with_seats(3);
        b.seat_mut(1)[0] = 2.0;
        b.seat_mut(2)[0] = 0.75;
        let (pa, pb) = (net.forward(&a), net.forward(&b));
        assert!((pa[0] - pb[0]).abs() < 1e-6);
        assert!((pa[1] - pb[2]).abs() < 1e-6 && (pa[2] - pb[1]).abs() < 1e-6);
    }

    #[test]
    fn load_rejects_partial_stacks_and_play_net_files() {
        let mut half = tiny();
        half.push(("tag_zone.weight", vec![TABLE_ZONES, 1], vec![0.0; TABLE_ZONES]));
        assert!(TableNet::load(&to_safetensors(&half)).is_err(), "a tag without blocks");
        let mut short = tiny();
        short.retain(|(n, _, _)| *n != "tok_emb.weight");
        short.push(("tok_emb.weight", vec![10, 1], vec![0.0; 10]));
        assert!(TableNet::load(&to_safetensors(&short)).is_err(), "a short token table");
        // A play-net file carries none of the table names.
        let play = to_safetensors(&[
            ("emb.weight", vec![2, 1], vec![0.0, 2.0]),
            ("obj.weight", vec![1, 1 + crate::OBJ_FEATS], vec![0.0; 1 + crate::OBJ_FEATS]),
            ("obj.bias", vec![1], vec![0.0]),
        ]);
        assert!(TableNet::load(&play).is_err());
        // And the reverse: a table file is not a play net.
        assert!(crate::PlayNet::load(&to_safetensors(&tiny())).is_err());
    }

    #[test]
    fn padding_the_name_table_leaves_known_rows_alone() {
        let mut net = TableNet::load(&to_safetensors(&tiny())).expect("loads");
        let mut s = TableState::with_seats(2);
        s.push(0, Z_BF, TableObject { card: 1, desc: NO_DESC, feats: [0.0; TABLE_OBJ_FEATS] });
        let before = net.forward(&s);
        net.pad_vocab(10).expect("grows");
        assert_eq!(net.vocab_size(), 10);
        assert_eq!(net.forward(&s), before);
        assert!(net.pad_vocab(5).is_err());
    }
}
