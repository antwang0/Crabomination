//! Positions from recorded games with the move a reader called wrong, asked
//! of any bot again (`bot_puzzles --positions corpora/NAME/positions`).
//!
//! Unlike the blunder set ([`super::blunder`]) nothing is built by hand and
//! only the next action is judged: `checks.tsv` names what it must not be
//! and what it must be, as text looked for in the action's description and
//! its debug form. Two checks play the action out instead: `survives` (the
//! seat lives through this combat) and `leaves CARD` (that card can still be
//! cast once this action has resolved).

use std::path::Path;

use super::bot::{Bot, EvalWeights};
use super::decision_menu::{MenuClass, menu, menu_class};
use crate::game::types::TurnStep;
use crate::game::{GameAction, GameState};

/// One line of `checks.tsv`.
pub struct Check {
    pub id: String,
    /// The finding it comes from ("07.1").
    pub finding: String,
    avoid: Vec<String>,
    want: Vec<String>,
    /// What is being asked, for the report.
    pub prompt: String,
    pub state: GameState,
}

/// Every check of `dir/checks.tsv`, with its state from
/// `target/corpus/NAME/positions` (`scripts/corpus.py unpack` puts it there).
pub fn load(dir: &Path) -> Result<Vec<Check>, String> {
    let name = dir.parent().and_then(Path::file_name).ok_or("--positions wants corpora/NAME/positions")?;
    let states = Path::new("target/corpus").join(name).join("positions");
    let list = dir.join("checks.tsv");
    let text = std::fs::read_to_string(&list).map_err(|e| format!("{}: {e}", list.display()))?;
    let any_of = |s: &str| if s == "-" { Vec::new() } else { s.split(" | ").map(str::to_string).collect() };
    text.lines()
        .filter(|l| !l.starts_with('#') && !l.trim().is_empty())
        .map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            let [id, finding, avoid, want, prompt] = f[..] else { return Err(format!("not five columns: {l}")) };
            let file = states.join(format!("{id}.json"));
            let json = std::fs::read_to_string(&file)
                .map_err(|e| format!("{}: {e} (run `scripts/corpus.py -c {} unpack`)", file.display(), dir.parent().unwrap_or(dir).display()))?;
            let mut state: GameState = serde_json::from_str(&json).map_err(|e| format!("{}: {e}", file.display()))?;
            // Recorded before a duel's declarations came first (CR 508.1).
            if state.step == TurnStep::DeclareAttackers && state.attacking().is_empty() && state.stack.is_empty() {
                state.open_attack_declaration();
            }
            Ok(Check {
                id: id.into(),
                finding: finding.into(),
                avoid: any_of(avoid),
                want: any_of(want),
                prompt: prompt.into(),
                state,
            })
        })
        .collect()
}

impl Check {
    /// The seat whose decision this is.
    pub fn seat(&self) -> usize {
        let g = &self.state;
        (0..g.players.len())
            .find(|&s| matches!(menu_class(g, s), Some(MenuClass::Prompt | MenuClass::Declare)))
            .unwrap_or_else(|| g.player_with_priority())
    }

    /// `bot`'s next action here, as text, and whether it holds.
    pub fn ask(&self, bot: &mut dyn Bot) -> (bool, String) {
        let (seat, mut g) = (self.seat(), self.state.clone());
        bot.push_seat_flags(&mut g.players[seat]);
        let mut a = bot.next_action(&g, seat);
        // A bot met mid-step doesn't know the declaration has been made, and
        // makes one; asked again it goes on.
        for _ in 0..2 {
            let declares = matches!(a, Some(GameAction::DeclareAttackers(_) | GameAction::DeclareBlockers(_)));
            if !declares || menu_class(&g, seat) == Some(MenuClass::Declare) {
                break;
            }
            a = bot.next_action(&g, seat);
        }
        let a = a.unwrap_or(GameAction::PassPriority);
        let shown = super::game_record::describe(&g, &a);
        let text = format!("{shown} {a:?}");
        let ok = !self.avoid.iter().any(|x| text.contains(x.as_str()))
            && (self.want.is_empty() || self.want.iter().any(|x| holds(x, &g, seat, &a, &text)));
        (ok, shown)
    }
}

fn holds(want: &str, g: &GameState, seat: usize, a: &GameAction, text: &str) -> bool {
    let after = |done: &dyn Fn(&GameState) -> bool| {
        let mut g = g.clone();
        if g.perform_action(a.clone()).is_err() {
            return None;
        }
        for _ in 0..60 {
            if g.is_game_over() || done(&g) {
                break;
            }
            let _ = g.perform_action(GameAction::PassPriority);
        }
        Some(g)
    };
    if want == "survives" {
        let past = |g: &GameState| !matches!(g.step, TurnStep::DeclareBlockers | TurnStep::FirstStrikeDamage | TurnStep::CombatDamage);
        return after(&past).is_some_and(|g| g.players[seat].is_alive() && g.players[seat].life > 0);
    }
    if let Some(card) = want.strip_prefix("leaves ") {
        return text.contains(card)
            || after(&|g| g.stack.is_empty()).is_some_and(|g| {
                menu(&g, seat, &EvalWeights::default())
                    .is_some_and(|m| m.moves.iter().any(|m| super::game_record::describe(&g, m).contains(card)))
            });
    }
    text.contains(want)
}
