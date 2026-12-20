//! Exhaustive first ply over the concrete FRA simulator menu. All further
//! decisions in each branch use the same frozen evidence policy.
pub mod lab;
use super::stop_reason;
use crate::game::{GameAction, GameState, TurnStep};
use crate::server::{Bot, HeuristicBot};
use crate::server::{
    bot::{BotStep, EvalWeights},
    decision_menu::{self, Kind},
    mcts::PinnedStreams,
    net_eval, posterior,
};
use crate::table_selfplay::Mode;
use std::sync::{
    OnceLock,
    atomic::{AtomicU64, Ordering::Relaxed},
};

#[derive(Clone, Copy, PartialEq, Eq)]
struct Config {
    samples: usize,
    audit: bool,
    mask: u16,
    trace: bool,
}
static CONFIG: OnceLock<Config> = OnceLock::new();
const KINDS: [&str; 5] = ["priority", "stack", "attack", "block", "prompt"];
static COUNTS: [[AtomicU64; 9]; 5] = [const { [const { AtomicU64::new(0) }; 9] }; 5];

// Disjoint attribution of *changes*. Evaluate both actions before classifying
// a change involving a land or instant, so the shortlist never changes.
const GROUPS: [&str; 8] = [
    "land", "stack", "attack", "block", "prompt", "instant", "main", "other",
];
const ALL: u16 = (1 << GROUPS.len()) - 1;

fn mask(spec: Option<&str>) -> u16 {
    let Some(spec) = spec else { return ALL };
    let (invert, list) = spec.strip_prefix('!').map_or((false, spec), |v| (true, v));
    let mut bits = 0;
    for name in list.split(',') {
        let i = GROUPS
            .iter()
            .position(|k| *k == name)
            .unwrap_or_else(|| panic!("unknown one-ply group {name}"));
        bits |= 1 << i;
    }
    if invert { ALL ^ bits } else { bits }
}
fn group(k: usize, g: &GameState, s: usize, a: &GameAction, b: &GameAction) -> usize {
    if k != 0 {
        return k;
    }
    let actions = [a, b];
    if actions
        .iter()
        .any(|x| matches!(x, GameAction::PlayLand(_) | GameAction::PlayLandBack(_)))
    {
        return 0;
    }
    if actions.iter().any(|x| {
        matches!(x,GameAction::CastSpell{card_id,..}
        if g.players[s].hand.iter().any(|c|c.id==*card_id && c.definition.is_instant()))
    }) {
        return 5;
    }
    if g.active_player_idx == s && g.step.is_main_phase() {
        6
    } else {
        7
    }
}
pub fn install(samples: usize, audit: bool, groups: Option<&str>, trace: bool) {
    assert!(samples > 0);
    let cfg = Config {
        samples,
        audit,
        mask: mask(groups),
        trace,
    };
    assert!(*CONFIG.get_or_init(|| cfg) == cfg);
}
pub fn report() {
    if CONFIG.get().is_none() {
        return;
    }
    eprintln!(
        "one-ply: decisions multi actions evaluated limited missing_base failed would_change changed"
    );
    for (kind, counts) in KINDS.iter().zip(&COUNTS) {
        eprintln!(
            "one-ply {kind} {:?}",
            counts.each_ref().map(|n| n.load(Relaxed))
        );
    }
    lab::report();
    eprintln!("posterior {:?}", posterior::stats());
}

#[derive(Clone, Copy)]
enum Horizon {
    Forced,
    Turn,
    Reply,
    NextMain(Option<crate::card::CardId>),
}

impl Horizon {
    fn ongoing(self, g: &GameState, turn: u32, seat: usize) -> bool {
        if g.is_game_over() {
            return false;
        }
        g.turn_number == turn
            || (matches!(self, Self::NextMain(_))
                && g.turn_number == turn.saturating_add(1)
                && g.active_player_idx != seat
                && g.step <= TurnStep::PreCombatMain)
    }
}

// Play through the end of this turn, optionally through the next opposing
// first main. Only the bounded Reply path can launch another search.
fn score(
    mut g: GameState,
    s: usize,
    action: &GameAction,
    w: EvalWeights,
    salt: u64,
    horizon: Horizon,
    cache: &mut lab::Cache,
) -> Option<f64> {
    let _guard = PinnedStreams::install(salt);
    let turn = g.turn_number;
    let step = g.step;
    let declarer = g.attack_declarer();
    g.perform_action(action.clone()).ok()?;
    if !matches!(horizon, Horizon::Forced) {
        let mut deep = matches!(horizon, Horizon::Reply);
        let mut bots = [w; 2].map(HeuristicBot::with_weights);
        // A fresh continuation bot has no memory of a declaration. Once the
        // attack step has priority, even an empty declaration is final.
        if step == TurnStep::DeclareAttackers && g.step == step {
            bots[declarer].note_external_declaration(&g, true);
        }
        if step == TurnStep::DeclareBlockers && g.step == step && g.blockers_declared() {
            for bot in &mut bots {
                bot.note_external_declaration(&g, false);
            }
        }
        let mut n = 1;
        let cap = if matches!(horizon, Horizon::NextMain(_)) {
            160
        } else {
            96
        };
        while horizon.ongoing(&g, turn, s) {
            stop_reason(&g, n, cap, 0).is_none().then_some(())?;
            let before = n;
            for (seat, b) in bots.iter_mut().enumerate() {
                let Some(step) = b.next_action_settled(&g, seat) else {
                    continue;
                };
                let step = match horizon {
                    Horizon::NextMain(Some(id)) if seat == s => {
                        super::instant::protect(&g, s, &w, Some((turn, id)), step)
                    }
                    _ => step,
                };
                if deep
                    && seat != s
                    && (!g.stack.is_empty() || g.step.is_combat_phase())
                    && let Some(reply) =
                        lab::reply(&g, seat, &step.action, w, salt ^ n as u64, cache)
                {
                    deep = false;
                    if reply != step.action {
                        g.perform_action(reply).ok()?;
                        n += 1;
                        break;
                    }
                }
                if let Some(next) = step.settled {
                    g = *next;
                } else {
                    g.perform_action(step.action).ok()?;
                }
                n += 1;
                if !horizon.ongoing(&g, turn, s) {
                    break;
                }
            }
            if n == before {
                return None;
            }
        }
    }
    match g.game_over {
        Some(winner) => Some(winner.map_or(0.5, |p| if p == s { 1. } else { 0. })),
        None => cache.eval(&g, s),
    }
}

// Baseline comes first, so ties keep the original action. A partial
// comparison cannot win by dropping worlds or failing competitors.
fn winner(values: &[Option<f64>]) -> Option<usize> {
    let mut best = 0;
    for (i, v) in values.iter().enumerate() {
        if (*v)? > values[best]? {
            best = i
        }
    }
    (!values.is_empty()).then_some(best)
}

// Empty declarations leave the board empty. Use the scored pilot's
// declaration latch to distinguish priority from a declaration decision.
fn honor_declaration(menu: &mut decision_menu::Menu, action: &GameAction) {
    if menu.kind == Kind::Attack
        && !matches!(
            action,
            GameAction::DeclareAttackers(_) | GameAction::DeclareBlockers(_)
        )
    {
        menu.moves.retain(|m| {
            !matches!(
                m,
                GameAction::DeclareAttackers(_) | GameAction::DeclareBlockers(_)
            )
        });
        menu.kind = Kind::Priority;
    }
}

pub(super) fn enabled(w: EvalWeights) -> bool {
    CONFIG.get().is_some()
        && (w.net_slot == net_eval::SLOT_CANDIDATE
            || (lab::rival().is_some() && w.net_slot == net_eval::SLOT_POLICY_B))
}
pub(super) fn build(w: EvalWeights) -> Box<dyn Bot> {
    let rival = w.net_slot == net_eval::SLOT_POLICY_B;
    let w = if rival {
        EvalWeights {
            net_slot: net_eval::SLOT_BEST,
            ..w
        }
    } else {
        w
    };
    Box::new(SearchBot {
        rival,
        base: HeuristicBot::with_weights(w),
        w,
        decision: 0,
        step: None,
        changes: 0,
    })
}
struct SearchBot {
    rival: bool,
    base: HeuristicBot,
    w: EvalWeights,
    decision: u64,
    step: Option<(u32, TurnStep, usize)>,
    changes: usize,
}
impl Bot for SearchBot {
    fn next_action(&mut self, g: &GameState, s: usize) -> Option<GameAction> {
        self.next_action_settled(g, s).map(|b| b.action)
    }
    fn push_seat_flags(&self, p: &mut crate::player::Player) {
        self.base.push_seat_flags(p);
    }
    fn rewound(&mut self) {
        self.base.rewound();
        self.step = None;
        self.decision = 0;
    }
    fn next_action_settled(&mut self, g: &GameState, s: usize) -> Option<BotStep> {
        let base = self.base.next_action_settled(g, s)?;
        let key = (g.turn_number, g.step, g.active_player_idx);
        if self.step != Some(key) {
            self.step = Some(key);
            self.changes = 0;
        }
        Some(self.choose(g, s, base))
    }
}
impl SearchBot {
    fn choose(&mut self, g: &GameState, s: usize, base: BotStep) -> BotStep {
        let cfg = CONFIG.get().unwrap();
        let w = self.w;
        self.decision += 1;
        // Independent of the real shuffle stream. Pin menu probes as well
        // so a shadow evaluation never consumes the live bot's randomness.
        let seed =
            0x17b9_83a4 ^ ((s as u64) << 48) ^ ((g.turn_number as u64) << 24) ^ self.decision;
        let _guard = PinnedStreams::install(seed);
        let mut menu = decision_menu::concrete(g, s, &w);
        if let Some(menu) = &mut menu {
            honor_declaration(menu, &base.action);
        }
        let k = match menu.as_ref().map(|m| m.kind) {
            Some(Kind::Attack) => 2,
            Some(Kind::Block) => 3,
            Some(Kind::Prompt(_)) => 4,
            _ if !g.stack.is_empty() => 1,
            _ => 0,
        };
        // The four non-priority classes are known without simulating.
        let eligible = if k == 0 { 0b1110_0001 } else { 1 << k };
        if cfg.mask & eligible == 0 {
            return base;
        }
        let stats = &COUNTS[k];
        stats[0].fetch_add(1, Relaxed);
        if menu.as_ref().is_none_or(|m| m.truncated) {
            stats[4].fetch_add(1, Relaxed);
        }
        let mut moves = menu.map_or_else(Vec::new, |m| m.moves);
        if !moves.contains(&base.action) {
            stats[5].fetch_add(1, Relaxed);
        }
        moves.retain(|a| a != &base.action);
        moves.insert(0, base.action.clone());
        let forced = moves.len() == 1;
        stats[1].fetch_add((!forced) as u64, Relaxed);
        stats[2].fetch_add(moves.len() as u64, Relaxed);
        let Some(i) = lab::choose(g, s, k, &moves, w, seed, cfg, self.rival) else {
            stats[6].fetch_add(1, Relaxed);
            return base;
        };
        stats[3].fetch_add(moves.len() as u64, Relaxed);
        if i == 0 {
            return base;
        }
        stats[7].fetch_add(1, Relaxed);
        // Preserve the underlying bot's loop escape on long optional chains.
        // Still score every candidate and count the unexecuted preference.
        if cfg.audit || self.changes >= 16 {
            return base;
        }
        let class = group(k, g, s, &base.action, &moves[i]);
        if cfg.mask & (1 << class) == 0 {
            return base;
        }
        // Apply only the first action to the real state, never the sampled deal.
        let action = moves.swap_remove(i);
        let mut next = g.clone();
        if next.perform_action(action.clone()).is_err() {
            stats[6].fetch_add(1, Relaxed);
            return base;
        }
        // The baseline may have proposed blocking while search chose
        // removal first, or vice versa. Keep its latch in sync with reality.
        if matches!(
            base.action,
            GameAction::DeclareBlockers(_) | GameAction::DeclareAttackers(_)
        ) && !matches!(
            action,
            GameAction::DeclareBlockers(_)
                | GameAction::DeclareAttackers(_)
                | GameAction::PassPriority
        ) {
            self.base.rewound();
        } else if matches!(action, GameAction::DeclareBlockers(_)) {
            self.base.note_external_declaration(g, false);
        }
        if cfg.trace {
            eprintln!(
                "ply-change {}",
                serde_json::json!({
                    "class":GROUPS[class],"turn":g.turn_number,"step":format!("{:?}",g.step),
                    "before":super::named_ids(g,&format!("{:?}",base.action)),
                    "after":super::named_ids(g,&format!("{action:?}")),
                })
            );
        }
        self.changes += 1;
        stats[8].fetch_add(1, Relaxed);
        BotStep {
            action,
            settled: Some(Box::new(next)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn group_filters_partition_the_choices() {
        let a = mask(Some("attack,block"));
        assert_eq!(a, 12);
        assert_eq!(a ^ mask(Some("!attack,block")), mask(None));
        let mut g = crate::game::two_player_game();
        let land = GameAction::PlayLand(g.add_card_to_hand(0, crate::catalog::island()));
        assert_eq!(group(0, &g, 0, &land, &GameAction::PassPriority), 0);
        assert_eq!(group(4, &g, 0, &land, &GameAction::PassPriority), 4);
        let spell = GameAction::CastSpell {
            card_id: g.add_card_to_hand(0, crate::catalog::counterspell()),
            target: None,
            additional_targets: vec![],
            mode: None,
            x_value: None,
        };
        assert_eq!(group(0, &g, 0, &spell, &GameAction::PassPriority), 5);
        assert_eq!(group(1, &g, 0, &spell, &GameAction::PassPriority), 1);
    }

    #[test]
    fn cannot_declare_twice_after_an_empty_attack() {
        let attack = GameAction::DeclareAttackers(vec![]);
        let mut menu = decision_menu::Menu {
            kind: Kind::Attack,
            moves: vec![attack.clone(), GameAction::PassPriority],
            truncated: false,
        };
        honor_declaration(&mut menu, &attack);
        assert_eq!(menu.moves.len(), 2);
        honor_declaration(&mut menu, &GameAction::PassPriority);
        assert_eq!(menu.moves, vec![GameAction::PassPriority]);
        assert_eq!(menu.kind, Kind::Priority);
    }

    #[test]
    fn considers_last_action_and_keeps_ties() {
        assert_eq!(winner(&[Some(0.5); 8]), Some(0));
        let mut v = [Some(0.1); 12];
        v[11] = Some(0.7);
        assert_eq!(winner(&v), Some(11));
        v[9] = None;
        assert_eq!(winner(&v), None);
    }

    #[test]
    fn concrete_menu_keeps_same_named_targets_and_pass() {
        use crate::{
            catalog,
            game::{Target, TurnStep},
        };
        let mut g = crate::game::two_player_game();
        g.step = TurnStep::PreCombatMain;
        g.priority.player_with_priority = 0;
        for _ in 0..2 {
            let id = g.add_card_to_battlefield(0, catalog::forest());
            g.clear_sickness(id);
        }
        let spell = g.add_card_to_hand(0, catalog::burrog_barrage());
        let mine = g.add_card_to_battlefield(0, catalog::grizzly_bears());
        let a = g.add_card_to_battlefield(1, catalog::grizzly_bears());
        let b = g.add_card_to_battlefield(1, catalog::grizzly_bears());
        let menu = decision_menu::concrete(&g, 0, &EvalWeights::default()).unwrap();
        assert!(menu.moves.contains(&GameAction::PassPriority));
        for target in [a, b] {
            assert!(menu.moves.iter().any(|m|matches!(m,GameAction::CastSpell{
                card_id,target:Some(Target::Permanent(id)),additional_targets,..}
                if *card_id==spell && *id==mine && additional_targets==&vec![Target::Permanent(target)])));
        }
    }

    #[test]
    fn concrete_menu_has_stack_targets() {
        use crate::{catalog, game::Target, mana::Color};
        let mut g = crate::game::two_player_game();
        g.active_player_idx = 0;
        g.priority.player_with_priority = 0;
        let bear = g.add_card_to_hand(0, catalog::grizzly_bears());
        g.players[0].mana_pool.add(Color::Green, 1);
        g.players[0].mana_pool.add_colorless(1);
        g.perform_action(GameAction::CastSpell {
            card_id: bear,
            target: None,
            additional_targets: vec![],
            mode: None,
            x_value: None,
        })
        .unwrap();
        let spell = g.add_card_to_hand(1, catalog::counterspell());
        g.players[1].mana_pool.add(Color::Blue, 2);
        g.priority.player_with_priority = 1;
        let menu = decision_menu::concrete(&g, 1, &EvalWeights::default()).unwrap();
        assert!(menu.moves.contains(&GameAction::PassPriority));
        assert!(menu.moves.iter().any(|m| matches!(m,GameAction::CastSpell{
            card_id,target:Some(Target::Permanent(id)),..}
            if *card_id==spell && *id==bear)));
    }
}

#[cfg(test)]
mod instant_coverage;
