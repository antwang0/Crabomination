//! The local bots' pilot and the nets under it: which bot a local seat
//! gets ([`local_bot`]), the Hint's bot ([`hint_bot`]), the honest redeal
//! switch ([`honest_for`]), and the once-per-process net loads. Split out
//! of `menu.rs` (2,900 lines), which keeps the menu and the match spawners.

use super::*;

/// How strong the bots of a local game play: the menu's Bots row
/// (`GameplayConfig::bot_strength`). The names are an order, not a measured
/// gap.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BotStrength {
    /// The rule-based bot on its first evaluation: it counts mana value,
    /// power and toughness, and doesn't look ahead in combat.
    Easy,
    /// The rule-based bot with the play fixes Hard's search has
    /// (`EvalWeights::with_play_fixes`), but no search.
    Medium,
    /// The search on the value net ([`local_bot`]'s full pilot).
    #[default]
    Hard,
}

impl BotStrength {
    pub fn label(self) -> &'static str {
        match self {
            BotStrength::Easy => "Easy",
            BotStrength::Medium => "Medium",
            BotStrength::Hard => "Hard",
        }
    }

    pub const ALL: [BotStrength; 3] = [BotStrength::Easy, BotStrength::Medium, BotStrength::Hard];

    /// A word beside the menu's choice at a table of `seats`. In a browser no
    /// bot searches in a pod (see [`local_bot`]), so there Medium and Hard are
    /// one bot.
    pub fn note(self, seats: usize) -> &'static str {
        match self {
            BotStrength::Easy => "",
            _ if seats > 2 && !SEARCHES_PODS => "In the browser, Medium and Hard play alike with three or more.",
            _ => "",
        }
    }

    /// The evaluation of the rule-based bot this strength plays at a table
    /// of `n_seats`; `None` for the search.
    fn rule_based(self, n_seats: usize) -> Option<crabomination::server::EvalWeights> {
        use crabomination::server::EvalWeights;
        match self {
            BotStrength::Easy => Some(EvalWeights::baseline()),
            BotStrength::Medium if n_seats > 2 => Some(EvalWeights::commander()),
            BotStrength::Hard if n_seats > 2 && !SEARCHES_PODS => Some(EvalWeights::commander()),
            // The play fixes on their own, 2026-12-23 (ML_NOTES "x63"): SOS
            // sealed +1.9 and FRA +0.5 over the same bot without them.
            BotStrength::Medium => {
                let adopted = crabomination::server::bot::play_fixes::ADOPTED;
                Some(EvalWeights::default().with_fra_fixes().with_play_fixes(adopted))
            }
            BotStrength::Hard => None,
        }
    }
}

/// A browser's one thread gets through too few games of three or more in
/// [`BOT_DEADLINE_MS`].
const SEARCHES_PODS: bool = cfg!(not(target_arch = "wasm32"));

/// The bot a local seat gets, at Hard: the lobby's pilot — the 256-iteration
/// search on the adopted default with the champion value net as its leaf
/// (round 74, 2026-09-15: 53.3 / 55.2 over the material leaf inside the
/// search, `server::lobby::default_bot` has the record) — so single-player
/// and hosted games face the same opponent. The net is loaded here on
/// first use from `CRAB_NET` or `nets/champion.safetensors`; a checkout
/// without the file plays the material leaf (the round-64 pilot, 55.25
/// over the heuristic default) and says so once on stderr, the same
/// fallback the server has. Before round 65 the client built its own
/// pilot — `net_eval_det1` at 64 iterations without the combat chains —
/// and forty September replays showed its attack judgment two generations
/// behind the lobby's (ML_NOTES "Round 65").
///
/// A pod (more than two seats) gets a search of its own
/// ([`MctsConfig::for_pod`]), since the nets read only two-seat games: at 64
/// rollouts it wins 1.29x its share [1.20x, 1.37x] among three of Medium, the
/// rule bot with the duel bots' fixes ([`EvalWeights::commander`]) that the
/// lobby has too (1,200 pods; ML_NOTES "x79c").
///
/// [`EvalWeights::commander`]: crabomination::server::EvalWeights::commander
/// [`MctsConfig::for_pod`]: crabomination::server::MctsConfig::for_pod
///
/// An FRA game plays with the FRA bot fixes ([`EvalWeights::with_fra_fixes`]:
/// burn at creatures and for lethal, no X=0 Hydra, trades and free attacks,
/// tricks with riders, counters in their counter mode, ...): this pilot with
/// them beat it without them 56.0 [54.4, 57.5] / 55.9 [54.3, 57.4] (FRA sealed, 200 x 12,
/// ladder seeds 43 / 97, `.ladder/fra_next`). A Sealed or Cube match
/// (`limited`) plays with them too, on the champion leaf (round 85,
/// `.ladder/r85`): SOS sealed 53.5 [52.2, 54.9] / 53.9 [52.6, 55.2], cube
/// 54.1 [52.6, 55.7] / 53.3 [51.7, 54.9] (seeds 43 / 97). Modern and the
/// college decks are unmeasured and stay off. `CRAB_FRA_FIXES=0` turns them
/// off; `CRAB_FRA_FIXES=1` turns them on in every game.
///
/// An FRA game (`fra`, from `fra_mode::is_fra_game`) puts the Reality
/// Fracture net under the search instead — `CRAB_FRA_NET` or
/// `nets/fra-champion.safetensors`, loaded into its own slot. The champion
/// is the SOS net: on FRA it adds nothing over the material leaf, and the
/// FRA net makes the same search +3.75 (round 82, `ML_NOTES`). Since round
/// 86 the file is that round's rated-deck seed-43 net (pinned 0.274 learner
/// steps a game): +1.8 scored and +0.9 under this search over round 82's,
/// on ladder seeds neither was chosen on.
///
/// Since 2026-12-04 the FRA leaf is an ensemble ([`FRA_NET`]): the four
/// round-88 F seed nets (`nets/fra-champion.safetensors` is the s199 one)
/// averaged, `net_eval::Ensemble`. Against this search on fra-champion
/// alone, FRA sealed 120 x 12 paired: 51.5 / 50.7 / 51.4 (seeds 43 / 97 /
/// 401, pooled 51.2), the blunder set 70.8 / 75 from 65.7, at 1.21x the
/// CPU per game (`.ladder/x20`, `x21`, `x22`; ML_NOTES "x22 part 1").
///
/// Since 2026-12-06 [`FRA_NET`] is one net distilled from that ensemble
/// (`fra-distill.safetensors`, removed from `nets/` 2026-12-15, in git at
/// 611891024: the F recipe fitting the four nets'
/// mean, `selfplay_train --teacher .. --teacher-alpha 1`, seed 43). Against
/// this search on the four-net ensemble, FRA sealed 120 x 12 paired: 50.5 /
/// 50.1 (seeds 1511 / 1409), blunders 70.8 / 75 vs 71.0, at one leaf
/// forward instead of four (`.ladder/x28`; ML_NOTES "x28"). The ensemble's
/// files stay in `nets/` for `CRAB_FRA_NET`.
///
/// Since 2026-12-08 [`FRA_NET`] is an ensemble again: four hard-row nets
/// (`fra-hard-s*.safetensors`, removed from `nets/` 2026-12-15, in git at
/// ed8bb9a41: the F recipe on the round-88 ensemble's
/// labels, rows sampled by its disagreement, `--teacher-alpha 0
/// --hard-beta 2`). Against this search on fra-distill, FRA sealed 120 x 12
/// paired: 51.7 / 51.2 (seeds 2003 / 2111, pooled 51.45), blunders 71.2 /
/// 75 vs 70.8, at 1.22x the CPU per game (`.ladder/x31`, `x32`; ML_NOTES
/// "x31"). One net distilled from it tied fra-distill (49.85).
///
/// Since 2026-12-09 [`FRA_NET`] is four nets of the same recipe on encoder
/// v9 (`nets/fra-v9-s*.safetensors`: poison and deck-out globals). Against
/// this search on the hard-row nets, FRA sealed 120 x 12 paired: 50.1 /
/// 51.2 (seeds 3801 / 3907, pooled 50.65), blunders 80.7 vs 80.8 / 89; the
/// raw leaf reads an empty own library at 0.02-0.03 (was 0.12-0.14)
/// (`.ladder/x36`; ML_NOTES "x36").
///
/// Since 2026-11-02 the same games (`fra || limited`) search their main
/// phases and combat over the complete move list (`MctsConfig::
/// menu_windows`) on the priors of the phase-5 policy net
/// (`nets/policy-champion.safetensors`, gen 3 of the expert-iteration loop;
/// `CRAB_POLICY_NET` overrides it, `CRAB_MENU_SEARCH=0/1` turns the search
/// off / on everywhere). Against this pilot without it, paired 120 x 12:
/// SOS sealed 58.0 [56.0, 59.9] / 55.8 [53.9, 57.8], FRA sealed (FRA leaf)
/// 57.5 [55.3, 59.7] / 57.6 [55.5, 59.7], cube 54.0 [51.7, 56.2] / 54.1 [51.7, 56.5]
/// (seeds 43 / 97, `.ladder/p5`, `.ladder/adopt`). The rollout budget is
/// the same 256, split across the same worker threads. Since 2026-11-10 that
/// search plays combat with its fix (`MctsConfig::with_combat_fix`: FRA
/// sealed +2.45, the blunder set 35 / 35 from 23.6), and since 2026-11-12
/// with the search fixes (`MctsConfig::with_search_fixes`: NO LOSS on SOS
/// sealed, the 60-item blunder set 60 / 60 from 57.0), and since 2026-11-21
/// with the hold arm (`MctsConfig::with_hold_arm`: NO LOSS on SOS sealed
/// 50.4 / 50.1, FRA sealed 49.7 / 50.8 and cube 52.0 / 50.5, fresh seeds
/// 5 / 61; the real-board counter items 10 / 10, `.ladder/ho2`).
///
/// `strength` is the menu's setting: below Hard a rule-based bot plays
/// instead ([`BotStrength::rule_based`]).
pub(crate) fn local_bot(n_seats: usize, fra: bool, limited: bool, strength: BotStrength) -> Box<dyn crabomination::server::Bot> {
    // A duel's nets are loaded whoever plays: the win-chance meter reads them.
    let fra_net = n_seats <= 2 && {
        load_champion_once();
        fra && load_fra_net_once()
    };
    if let Some(weights) = strength.rule_based(n_seats) {
        return Box::new(HeuristicBot::with_weights(weights));
    }
    if n_seats > 2 {
        return Box::new(crabomination::server::MctsBot::new(crabomination::server::MctsConfig {
            search_threads: bot_search_threads(),
            deadline_ms: bot_deadline_ms(),
            ..crabomination::server::MctsConfig::for_pod(256)
        }));
    }
    Box::new(crabomination::server::MctsBot::new(pilot(fra, fra_net, limited)))
}

/// How a duel is searched at Hard ([`local_bot`]). `fra_net`: that net is there.
fn pilot(fra: bool, fra_net: bool, limited: bool) -> crabomination::server::MctsConfig {
    let mut weights = crabomination::server::EvalWeights::net_on_default();
    // Playing a land ties with passing, since whoever passes plays it later, so
    // that a Hint said to pass with lands in hand. In every format now, and not
    // only with the fixes below: it cost nothing in FRA (its own comment).
    weights.mcts_land_first = true;
    if fra_net {
        weights.net_slot = crabomination::server::net_eval::SLOT_FRA;
    }
    let fixes = match std::env::var_os("CRAB_FRA_FIXES") {
        Some(v) => v != "0",
        None => fra || limited,
    };
    if fixes {
        weights = weights.with_fra_fixes();
        static SAID: std::sync::Once = std::sync::Once::new();
        SAID.call_once(|| eprintln!("the local bot plays with the FRA fixes bundle (CRAB_FRA_FIXES=0 turns it off)"));
    }
    if limited && HONEST.load(std::sync::atomic::Ordering::Relaxed) {
        weights = weights.honest();
    }
    let menu = match std::env::var_os("CRAB_MENU_SEARCH") {
        Some(v) => v != "0",
        None => fra || limited,
    } && load_policy_net_once();
    let (menu_windows, policy_slot) = if menu {
        use crabomination::server::mcts::{MENU_COMBAT, MENU_MAIN};
        (MENU_MAIN | MENU_COMBAT, crabomination::server::net_eval::SLOT_CANDIDATE)
    } else {
        (0, 0)
    };
    let cfg = crabomination::server::MctsConfig {
        iterations: 256,
        horizon_turns: env_num("CRAB_BOT_HORIZON").unwrap_or(3),
        weights,
        search_threads: bot_search_threads(),
        menu_threads: bot_menu_threads(),
        deadline_ms: bot_deadline_ms(),
        stop_margin: std::env::var("CRAB_BOT_STOP_MARGIN").ok().and_then(|v| v.parse().ok()).unwrap_or(BOT_STOP_MARGIN),
        menu_windows,
        policy_slot,
        ..crabomination::server::MctsConfig::default()
    };
    // 2026-12-13 (ML_NOTES x43, the user's call): the review's face pump and
    // evader aim, and the honest redeal: the bot deals your hidden cards from
    // what it has seen, not from your real hand and library
    // (`CRAB_BOT_EVID=0` turns that off; the table-net `CRAB_HONEST` redeal,
    // when on, keeps its place).
    let evid = std::env::var_os("CRAB_BOT_EVID").is_none_or(|v| v != "0") && !(limited && HONEST.load(std::sync::atomic::Ordering::Relaxed));
    let cfg = if menu {
        let cfg = cfg.with_combat_fix().with_search_fixes().with_hold_arm().with_audit_fixes().with_review_fixes();
        // 2026-12-23 (ML_NOTES x62): rollouts fill a cast's leftover target
        // slot as the bot does at the table.
        let cfg = cfg.with_extra_slots();
        // 2026-12-23 (ML_NOTES "x63 gate"): the FRA corpus reading's play
        // fixes, and in FRA playing on in a lost position.
        let cfg = cfg.with_play_fixes();
        let cfg = if fra { cfg.with_wins_only_discount() } else { cfg };
        // 2026-12-23 (ML_NOTES x64): the search overrules the rules at 0.05.
        let cfg = cfg.with_small_margin();
        // 2026-12-25 (ML_NOTES x76): it plays both moves out again before it
        // does. 2026-12-28 (ML_NOTES x86, x87): in Sealed and Cube, its four
        // best and the rules' at every decision, by two kinds of player.
        let cfg = if limited { cfg.with_two_bot_check() } else { cfg.with_overrule_check() };
        // 2026-12-25 (ML_NOTES x74b): searched replies and three more fixes,
        // played in FRA only.
        let cfg = if fra { cfg.with_reply_fixes() } else { cfg };
        if evid { cfg.with_evidence_redeal() } else { cfg }
    } else {
        cfg
    };
    // 2027-01-02: in no format does it put a free Equipment back on its wearer
    // until the turn never ends.
    cfg.with_repeat_guard()
}

/// A [`hint_bot`] for many boards side by side (`crate::mistakes`): it looks half as
/// long, on one thread.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn adviser(state: &GameState) -> Box<dyn crabomination::server::Bot> {
    load_champion_once();
    let fra = crabomination::fra_mode::is_fra_game(state);
    let cfg = pilot(fra, fra && load_fra_net_once(), fra);
    Box::new(crabomination::server::MctsBot::new(crabomination::server::MctsConfig {
        iterations: 128,
        search_threads: 1,
        menu_threads: 1,
        ..cfg
    }))
}

/// What plays on from a board to tell what somebody's chances are there
/// (`MctsBot::chance_after`).
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn reader(fra: bool) -> crabomination::server::MctsBot {
    load_champion_once();
    let cfg = pilot(fra, fra && load_fra_net_once(), fra);
    crabomination::server::MctsBot::new(crabomination::server::MctsConfig { search_threads: 1, menu_threads: 1, ..cfg })
}

/// The bot a Hint asks (`server::hint`): the local pilot for the state's
/// table, at Hard whatever bots you are playing.
pub(crate) fn hint_bot(state: &GameState) -> Box<dyn crabomination::server::Bot> {
    let fra = crabomination::fra_mode::is_fra_game(state);
    local_bot(state.players.len(), fra, fra, BotStrength::Hard)
}

/// Whether this match's local bots redeal honestly; set by [`honest_for`].
pub(super) static HONEST: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// `CRAB_HONEST=1`, off by default: in Sealed and Cube the local bot's
/// search stops reading your real decklist — it deals your hidden cards
/// from the format's card pool by the table net's belief head
/// (`CRAB_TABLE_NET`; `server::honest`) instead of reshuffling your actual
/// hand and library. Unmeasured, so not the default. Call before the
/// match starts: it pins the pool to `format`'s (cube's, or
/// the sealed set the game is in) and arms [`local_bot`].
pub(crate) fn honest_for(format: MatchFormat, state: &GameState) {
    use crabomination::server::net_eval;
    use crabomination::table_selfplay::{Mode, mode_pool, pool_for};
    let on = format.is_limited() && std::env::var_os("CRAB_HONEST").is_some_and(|v| v != "0") && load_table_net_once();
    if on {
        let vocab = net_eval::vocab();
        net_eval::pin_table_pool(Some(if format == MatchFormat::Cube { mode_pool(Mode::Cube, vocab) } else { pool_for(state, vocab) }));
    }
    HONEST.store(on, std::sync::atomic::Ordering::Relaxed);
}

/// Load `CRAB_TABLE_NET` into the table slot, once per process; whether it
/// is there with the belief head the honest redeal reads.
pub(super) fn load_table_net_once() -> bool {
    use crabomination::server::net_eval;
    static LOADED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *LOADED.get_or_init(|| {
        let Ok(path) = std::env::var("CRAB_TABLE_NET") else {
            eprintln!("CRAB_HONEST needs CRAB_TABLE_NET=<table net>; the local bot keeps the old redeal");
            return false;
        };
        match net_eval::load_table(std::path::Path::new(&path), None) {
            Ok(()) if net_eval::table_has_belief() => {
                eprintln!("table net loaded from {path}; the local bot deals your hidden cards from the pool");
                true
            }
            Ok(()) => {
                eprintln!("table net {path} carries no belief head; the local bot keeps the old redeal");
                false
            }
            Err(e) => {
                eprintln!("table net {path}: {e}; the local bot keeps the old redeal");
                false
            }
        }
    })
}

/// Load the policy net — the menu search's priors — into the candidate
/// slot, once per process; whether it is there. Missing or bad: announced,
/// and the bot keeps the six-cast search.
pub(crate) fn load_policy_net_once() -> bool {
    use crabomination::server::net_eval;
    static LOADED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *LOADED.get_or_init(|| {
        let path = std::env::var("CRAB_POLICY_NET").unwrap_or_else(|_| net_eval::POLICY_NET.to_string());
        match net_eval::load_slot(net_eval::SLOT_CANDIDATE, std::path::Path::new(&path)) {
            Ok(()) if net_eval::slot_has_policy(net_eval::SLOT_CANDIDATE) => {
                eprintln!("policy net loaded from {path}; the local bot searches main phases and combat over every legal move");
                true
            }
            Ok(()) => {
                eprintln!("policy net {path} carries no policy head; the local bot keeps the six-cast search");
                false
            }
            Err(e) => {
                eprintln!("policy net {path}: {e}; the local bot keeps the six-cast search");
                false
            }
        }
    })
}

/// Load the champion value net into the bot's slot, once per process.
/// Missing file: the material leaf, announced. Bad file: announced and
/// the material leaf — a game must still start, unlike the server, whose
/// boot refuses a bad net because it advertises the bot's strength.
pub(crate) fn load_champion_once() {
    use crabomination::server::net_eval;
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let path = std::env::var("CRAB_NET").unwrap_or_else(|_| net_eval::CHAMPION_NET.to_string());
        if !net_eval::net_exists(&path) {
            eprintln!("value net {path} not found; the local bot searches on the material leaf");
            return;
        }
        match net_eval::load_slot(net_eval::SLOT_BEST, std::path::Path::new(&path)) {
            Ok(()) => eprintln!("value net loaded from {path}; the local bot searches on its leaf"),
            Err(e) => eprintln!("value net {path}: {e}; the local bot searches on the material leaf"),
        }
    });
}

/// Load the FRA value net into its slot, once per process; whether it is
/// there. Missing or bad: announced, and the FRA game keeps the champion.
/// `CRAB_FRA_NET` overrides it (one path, or a comma list for an ensemble).
pub(crate) fn load_fra_net_once() -> bool {
    use crabomination::server::net_eval;
    static LOADED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *LOADED.get_or_init(|| {
        let path = std::env::var("CRAB_FRA_NET").unwrap_or_else(|_| net_eval::FRA_NET.to_string());
        match net_eval::load_slot(net_eval::SLOT_FRA, std::path::Path::new(&path)) {
            Ok(()) => {
                eprintln!("FRA value net loaded from {path}; the local bot searches FRA games on its leaf");
                true
            }
            Err(e) => {
                eprintln!("FRA value net {path}: {e}; FRA games keep the champion leaf");
                false
            }
        }
    })
}

/// Worker threads for the bot's root search.
///
/// The ladder and the training actors run one game per core and leave the
/// search serial; this program runs *one* game and a human waits on every
/// decision of it, so the cores are sitting there. The budget is split
/// rather than multiplied (`MctsConfig::search_threads`), so this is
/// latency, not strength — see that field for the trade and the gate.
///
/// Half the machine, capped at 4. Half because Bevy has its own task and
/// render pools on this box and a search that takes every core stutters the
/// frame the human is looking at; capped at 4 because the budget is 256
/// rollouts and splitting it further leaves each worker's UCB1 allocating on
/// too few samples of its own.
/// A numeric environment override.
fn env_num<T: std::str::FromStr>(name: &str) -> Option<T> {
    std::env::var(name).ok().and_then(|v| v.parse().ok())
}

/// The bot's per-decision time cap, `CRAB_BOT_DEADLINE_MS` (0 = none). The
/// search stops at its next halving-round or rollout boundary past it, so a
/// busy board can't stall a move for seconds (2026-12-01).
const BOT_DEADLINE_MS: u32 = 2_000;

/// [`BOT_DEADLINE_MS`] under its `CRAB_BOT_DEADLINE_MS` override.
pub(crate) fn bot_deadline_ms() -> u32 {
    env_num("CRAB_BOT_DEADLINE_MS").unwrap_or(BOT_DEADLINE_MS)
}

/// `MctsConfig::stop_margin` for the client (`CRAB_BOT_STOP_MARGIN`, 0 =
/// off): a lopsided decision stops early. Gated value: see the 2026-12-01
/// speed notes in TODO.md.
const BOT_STOP_MARGIN: f64 = 0.0;

/// Workers for the menu search's halving rounds: the machine less two
/// (Bevy's task and render pools), up to 12. Splitting a round's
/// independent rollouts changes nothing about the search, so the cap below
/// (which is about root-parallel UCB1's allocation) does not apply.
pub(crate) fn bot_menu_threads() -> usize {
    env_num("CRAB_BOT_MENU_THREADS")
        .unwrap_or_else(|| std::thread::available_parallelism().map(|n| n.get().saturating_sub(2).clamp(1, 12)).unwrap_or(1))
}

pub(crate) fn bot_search_threads() -> usize {
    std::thread::available_parallelism().map(|n| (n.get() / 2).clamp(1, 4)).unwrap_or(1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crabomination::server::EvalWeights;

    /// Hard is the default and the only one that searches; each step down is
    /// a different bot, but in a pod nobody searches.
    #[test]
    fn each_strength_is_its_own_bot() {
        assert_eq!(BotStrength::default(), BotStrength::Hard);
        assert_eq!([2, 4].map(|seats| BotStrength::Hard.rule_based(seats)), [None, None]);
        let [easy, medium] = [BotStrength::Easy, BotStrength::Medium].map(|s| s.rule_based(2).unwrap());
        assert_eq!(easy, EvalWeights::baseline());
        assert_ne!(easy, medium);
        assert_ne!(medium.play_fixes, 0, "Medium has Hard's play fixes");
        assert_eq!(BotStrength::Medium.rule_based(4), Some(EvalWeights::commander()));
        assert_ne!(BotStrength::Easy.rule_based(4), BotStrength::Medium.rule_based(4));
    }

    /// With a land to play, a Hint in a Modern game says to play it.
    #[test]
    fn a_hint_plays_the_land() {
        use crabomination::catalog::{forest, grizzly_bears};
        use crabomination::game::GameAction;
        let mut g = crabomination::game::two_player_game();
        for seat in 0..2 {
            for _ in 0..10 {
                g.add_card_to_library(seat, forest());
            }
        }
        let land = g.add_card_to_hand(0, forest());
        g.add_card_to_hand(0, grizzly_bears());
        g.step = crabomination::TurnStep::PreCombatMain;
        g.priority.player_with_priority = 0;
        assert_eq!(hint_bot(&g).next_action(&g, 0), Some(GameAction::PlayLand(land)));
    }

    /// The pilot has the repeat guard in every format, with the nets and
    /// without: adding it again changes nothing.
    #[test]
    fn no_format_lets_the_pilot_repeat_itself() {
        for (fra, fra_net, limited) in [(true, true, true), (true, false, true), (false, false, true), (false, false, false)] {
            let cfg = pilot(fra, fra_net, limited);
            assert_eq!(format!("{cfg:?}"), format!("{:?}", pilot(fra, fra_net, limited).with_repeat_guard()), "{fra} {limited}");
            assert_ne!(cfg.weights.play_fixes, 0);
        }
    }

    /// The setting is saved by name, and a config without it reads Hard.
    #[test]
    fn the_strength_is_kept_in_the_config() {
        let mut config = crate::config::Config::default();
        config.gameplay.bot_strength = BotStrength::Easy;
        let text = toml::to_string_pretty(&config).unwrap();
        assert!(text.contains("bot_strength = \"easy\""), "{text}");
        let back: crate::config::Config = toml::from_str(&text).unwrap();
        assert_eq!(back.gameplay.bot_strength, BotStrength::Easy);
        let old: crate::config::Config = toml::from_str("[gameplay]\nsort_hand = false\n").unwrap();
        assert_eq!(old.gameplay.bot_strength, BotStrength::Hard);
    }
}
