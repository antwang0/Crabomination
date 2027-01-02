//! Every legal move at a decision: the move list a net that makes every
//! decision chooses from (phase 1 of that plan, `ML_NOTES` 2026-10-31).
//!
//! Three kinds of decision, one list shape:
//!
//! * **Priority** — one untargeted base move per thing the seat could do
//!   (a land, a cast from hand, a flashback cast, each activated and
//!   loyalty ability, a prepared spell), plus the bot's own cast generator,
//!   which knows the alternative casts (kicker, adventure, bestow, ...),
//!   the main-phase sink, and the hand / other-zone activations. Every cast
//!   and activation is then fanned out over its targets slot by slot
//!   (second targets included), its X values and its modes — no mode
//!   included — each kept only if the engine accepts it (`would_accept`,
//!   or a cost prompt some answer completes).
//! * **Combat** — every attack set (the player, planeswalkers and battles
//!   as targets) and block set (a blocker may join a block that is only
//!   legal in company — menace), engine-validated, capped at eight
//!   creatures and 256 sets. The policy pilot builds declarations a member
//!   at a time instead (`policy_pilot`), so the cap is the list's only.
//! * **Prompts** — the pending [`Decision`]'s answers, built from its own
//!   fields (its legal targets, its cards, its count). An answer space that
//!   is a permutation or a subset is enumerated up to [`MAX_MOVES`] and the
//!   list says so when the cap binds; free-text answers (name a card, a
//!   creature type) are the decision's suggestions, also marked truncated.
//!
//! Two moves are the same move when their [`key`]s match: the action's
//! debug text with every card id replaced by the card's name (two Swamps
//! are one land drop), and the target dropped from a spell or ability that
//! takes none (the engine accepts and ignores one, so "cast X" otherwise
//! came back once per permanent).
//!
//! `bot_puzzles --menu-census` measures coverage: at every decision the
//! client's pilot makes, is its move on the list?

use crate::card::CardId;
use crate::decision::{Decision, DecisionAnswer, LearnChoice, ScryMode};
use crate::effect::Effect;
use crate::game::types::TurnStep;
use crate::game::{GameAction, GameState, Target};

use super::bot::{EvalWeights, play_fixes};

/// Most moves one list carries; a list cut here is marked truncated.
pub const MAX_MOVES: usize = 256;
/// Most target combinations one cast or activation fans out to.
const MAX_TARGET_COMBOS: usize = 64;
/// Highest X a fan-out tries (the engine rejects what can't be paid).
const MAX_X: u32 = 12;

/// What a decision is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Kind {
    Priority,
    Attack,
    Block,
    /// A pending prompt, by its `Decision` variant name.
    Prompt(&'static str),
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Kind::Priority => "priority",
            Kind::Attack => "attack",
            Kind::Block => "block",
            Kind::Prompt(p) => p,
        }
    }
}

/// The moves at one decision.
#[derive(Debug, Clone)]
pub struct Menu {
    pub kind: Kind,
    pub moves: Vec<GameAction>,
    /// A cap bound, or the answer space is open (free text): the list is
    /// not every legal move.
    pub truncated: bool,
}

/// The `Decision` variant's name.
pub fn prompt_name(d: &Decision) -> &'static str {
    match d {
        Decision::ChooseTarget { .. } => "ChooseTarget",
        Decision::ChooseMode { .. } => "ChooseMode",
        Decision::ChooseColor { .. } => "ChooseColor",
        Decision::Scry { .. } => "Scry",
        Decision::Discard { .. } => "Discard",
        Decision::SearchLibrary { .. } => "SearchLibrary",
        Decision::OptionalTrigger { .. } => "OptionalTrigger",
        Decision::PutOnLibrary { .. } => "PutOnLibrary",
        Decision::Mulligan { .. } => "Mulligan",
        Decision::ChooseCreatureType { .. } => "ChooseCreatureType",
        Decision::ChooseCreatureTypePair { .. } => "ChooseCreatureTypePair",
        Decision::NameCard { .. } => "NameCard",
        Decision::CoinFlip { .. } => "CoinFlip",
        Decision::DieRoll { .. } => "DieRoll",
        Decision::CommanderRedirect { .. } => "CommanderRedirect",
        Decision::CombatDamageOrder { .. } => "CombatDamageOrder",
        Decision::ChooseModes { .. } => "ChooseModes",
        Decision::Learn { .. } => "Learn",
        Decision::OrderTriggers { .. } => "OrderTriggers",
        Decision::DivideDamage { .. } => "DivideDamage",
        Decision::AssignCombatDamage { .. } => "AssignCombatDamage",
        Decision::ChooseLegendToKeep { .. } => "ChooseLegendToKeep",
        Decision::ChooseAmount { .. } => "ChooseAmount",
        Decision::ChooseOption { .. } => "ChooseOption",
        Decision::ChooseCards { .. } => "ChooseCards",
    }
}

/// The moves `seat` has right now, or `None` when it has nothing to decide
/// (not its priority, no prompt of its own, no declaration due).
pub fn menu(g: &GameState, seat: usize, w: &EvalWeights) -> Option<Menu> {
    menu_with(g, seat, w, Keying::PLAIN)
}

/// How [`key_with`] tells two moves apart beyond their names.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Keying {
    /// A block declaration keeps which blockers share an attacker.
    pub structural: bool,
    /// A permanent named in a move carries its state (power / toughness,
    /// damage, tapped) when another permanent of the same name differs
    /// from it in one of them.
    pub state: bool,
    /// A permanent named in a move carries whose it is (`@me` / `@opp`, from
    /// the deciding seat) when a same-named permanent has another
    /// controller. By name and state alone "Murder my Soldier token" and
    /// "Murder theirs" were one move, and the list kept whichever the
    /// generator made first (2026-11-23 audit).
    pub side: bool,
}

impl Keying {
    /// Names alone.
    pub const PLAIN: Keying = Keying { structural: false, state: false, side: false };
}

/// The [`Kind`] class [`menu_with`] would give this decision, from the state
/// alone and without building the list: `None` exactly when `menu_with`
/// returns `None`. `true` = a prompt, else (attack, block) flags as
/// `menu_with` computes them. A caller that searches only some windows
/// (`MctsBot::menu_window`) skips the list for the rest.
pub fn menu_class(g: &GameState, seat: usize) -> Option<MenuClass> {
    if g.is_game_over() {
        return None;
    }
    if let Some(p) = &g.pending_decision {
        return (p.acting_player() == seat).then_some(MenuClass::Prompt);
    }
    let attack = g.step == TurnStep::DeclareAttackers
        && g.attack_declarer() == seat
        && g.attacking().is_empty();
    let block = g.block_declaration_due(seat);
    if !attack && !block && g.player_with_priority() != seat {
        return None;
    }
    Some(if attack || block { MenuClass::Declare } else { MenuClass::Priority })
}

/// [`menu_class`]'s answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuClass {
    Prompt,
    /// An attack or block declaration is open ([`Kind::Attack`] / [`Kind::Block`]).
    Declare,
    Priority,
}

/// [`menu`], its moves deduplicated by [`key_with`] at `keying`.
pub fn menu_with(g: &GameState, seat: usize, w: &EvalWeights, keying: Keying) -> Option<Menu> {
    generate(g, seat, w, Some(keying))
}

/// Preserve exact identities for one-ply evaluation, including same-name
/// permanents with different attachments, combat roles or controllers.
pub(crate) fn concrete(g: &GameState, seat: usize, w: &EvalWeights) -> Option<Menu> {
    generate(g, seat, w, None)
}

fn generate(g: &GameState, seat: usize, w: &EvalWeights, keying: Option<Keying>) -> Option<Menu> {
    if g.is_game_over() {
        return None;
    }
    if let Some(p) = &g.pending_decision {
        if p.acting_player() != seat {
            return None;
        }
        let (moves, truncated) = prompt_moves(g, &p.decision);
        return Some(Menu { kind: Kind::Prompt(prompt_name(&p.decision)), moves, truncated });
    }
    let attack = g.step == TurnStep::DeclareAttackers
        && g.attack_declarer() == seat
        && g.attacking().is_empty();
    let block = g.block_declaration_due(seat);
    if !attack && !block && g.player_with_priority() != seat {
        return None;
    }
    let mut truncated = false;
    let mut moves: Vec<GameAction> = Vec::new();
    let mut keys: Vec<String> = Vec::new();
    let push = |a: GameAction, moves: &mut Vec<GameAction>, keys: &mut Vec<String>| {
        let Some(keying) = keying else {
            if !moves.contains(&a) {
                moves.push(a);
            }
            return;
        };
        let k = key_with(g, seat, &a, keying);
        if !keys.contains(&k) {
            keys.push(k);
            moves.push(a);
        }
    };
    let named_only = keying.is_some() && w.rating_fixes & super::bot::RF_NAMED_ONLY != 0;
    // Pass first: a list cut at the cap must still carry it.
    let mut seeds: Vec<GameAction> = Vec::new();
    // CR 508.1 / 509.1: until the declaration is made the engine refuses
    // everything else but a mana ability, so nothing else is tried.
    let acts = g.player_with_priority() == seat && !g.block_declaration_due(seat) && !g.attack_owed_by(seat);
    if acts {
        seeds.push(GameAction::PassPriority);
        seeds.extend(base_moves(g, seat, w));
    }
    if attack {
        let (decls, cut) = attack_declarations(g, seat, w);
        truncated |= cut;
        seeds.extend(decls);
    }
    if block {
        let (decls, cut) = block_declarations(g, seat, w);
        truncated |= cut;
        seeds.extend(decls);
    }
    if acts {
        seeds.extend(super::bot::cast_candidates(g, seat, w, None).into_iter().map(|(a, _)| a));
        seeds.extend(super::bot::main_phase_sink_action(g, seat, w));
    }
    if acts {
        seeds.extend(other_moves(g, seat, w));
        // The search's own arms in the window it runs (its alternative
        // targetings and X sizes are built there, not in the generators).
        // Behind `CRAB_MENU_SEARCH_ARMS` while their price is measured.
        if std::env::var_os("CRAB_MENU_SEARCH_ARMS").is_some()
            && g.on_active_team(seat)
            && g.stack.is_empty()
            && matches!(g.step, TurnStep::PreCombatMain | TurnStep::PostCombatMain)
        {
            seeds.extend(super::bot::main_phase_candidates_for_mcts(g, seat, w).into_iter().map(|(a, _)| a));
        }
    }
    // A combat step's declaration can also be made by passing priority (the
    // engine reads it as "none").
    if (attack || block) && g.would_accept(GameAction::PassPriority) {
        seeds.insert(0, GameAction::PassPriority);
    }
    for a in seeds {
        // The move as generated and every target / X / mode variant of it:
        // a generator's own pick stays even where the fan-out's filters
        // would not reach it.
        let mut cut = false;
        let mut fanned = fan_out(g, seat, &a, keying.is_none(), &mut cut);
        truncated |= keying.is_none() && cut;
        let open = named_only && drop_open_copies(&a, &mut fanned);
        // `play_fixes::GRAVE_PICK`: beside its aimed copies, a cast that only
        // puts off naming its graveyard card is the same move with the card
        // left to a rule.
        let put_off = w.fixes(play_fixes::GRAVE_PICK) && fanned.iter().any(names_a_target) && asks_its_first_target(g, &a);
        if !open && !put_off && accepts(g, seat, &a) {
            push(a, &mut moves, &mut keys);
        }
        for f in fanned.into_iter().filter(|f| !put_off || names_a_target(f)) {
            push(f, &mut moves, &mut keys);
        }
    }
    if moves.len() > MAX_MOVES {
        moves.truncate(MAX_MOVES);
        truncated = true;
    }
    let kind = if attack {
        Kind::Attack
    } else if block {
        Kind::Block
    } else {
        Kind::Priority
    };
    Some(Menu { kind, moves, truncated })
}

/// One untargeted base move per thing the seat could do — a land from
/// hand, a cast from hand, a flashback cast, each non-mana activated and
/// loyalty ability, a prepared creature's spell — for [`fan_out`] to aim
/// over the targets its effect can take. (`puzzle::legal_actions` tries
/// every card at every permanent instead, one engine probe each: most of a
/// list's build time, census 2026-10-31.)
fn base_moves(g: &GameState, seat: usize, w: &EvalWeights) -> Vec<GameAction> {
    let p = &g.players[seat];
    let mut out: Vec<GameAction> = Vec::new();
    for c in p.hand.iter() {
        if c.definition.is_land() {
            out.push(GameAction::PlayLand(c.id));
        } else {
            out.push(GameAction::CastSpell { card_id: c.id, target: None, additional_targets: Vec::new(), mode: None, x_value: None });
        }
    }
    // Mystic Forge: the library's top card, where a permission covers it.
    if let Some(top) = p.library.first().filter(|c| !c.definition.is_land() && g.library_top_playable(seat, c.id)) {
        out.push(GameAction::CastSpell { card_id: top.id, target: None, additional_targets: Vec::new(), mode: None, x_value: None });
    }
    for c in p.graveyard.iter() {
        out.push(GameAction::CastFlashback { card_id: c.id, target: None, additional_targets: Vec::new(), mode: None, x_value: None });
    }
    for c in g.battlefield.iter().filter(|c| c.controller == seat) {
        for (idx, ab) in c.definition.activated_abilities.iter().enumerate() {
            if !crate::game::actions::is_mana_ability(&ab.effect) {
                out.push(GameAction::ActivateAbility {
                    card_id: c.id,
                    ability_index: idx,
                    target: None,
                    additional_targets: Vec::new(),
                    x_value: None,
                    mode: None,
                });
            }
        }
        let loyalty = crate::game::effective_loyalty_abilities(g, c);
        let max_x = c.counter_count(crate::card::CounterType::Loyalty).min(8);
        for (idx, ab) in loyalty.iter().enumerate() {
            let sizes = if ab.x_cost || !w.fixes(play_fixes::LOYALTY_X) { max_x } else { 0 };
            for x in std::iter::once(None).chain((1..=sizes).map(Some)) {
                out.push(GameAction::ActivateLoyaltyAbility { card_id: c.id, ability_index: idx, target: None, x_value: x });
            }
        }
        if c.counter_count(crate::card::CounterType::Prepared) > 0 {
            // The prepared spell's effect isn't on this card, so its targets
            // are tried directly (players and permanents).
            let pool = std::iter::once(None)
                .chain((0..g.players.len()).map(|p| Some(Target::Player(p))))
                .chain(g.battlefield.iter().map(|b| Some(Target::Permanent(b.id))));
            for target in pool {
                out.push(GameAction::CastPrepareSpell {
                    creature_id: c.id,
                    target,
                    additional_targets: Vec::new(),
                    mode: None,
                    x_value: None,
                });
            }
        }
    }
    out
}

/// Moves no other generator offers: hand activations (cycling,
/// landcycling, discard abilities, foretell, plot, a face-down cast, an
/// MDFC's land back), lands from the graveyard, the library's top and exile,
/// equip on each creature, turning a face-down permanent up. Each kept only
/// if the engine accepts it.
fn other_moves(g: &GameState, seat: usize, w: &EvalWeights) -> Vec<GameAction> {
    let p = &g.players[seat];
    let mut cands: Vec<GameAction> = Vec::new();
    for c in p.hand.iter() {
        let kept = w.fixes(play_fixes::KEEP_CYCLER) && super::cycling::landcycles_a_castable_card(g, seat, c);
        let offered = |a: &GameAction| !(kept && matches!(a, GameAction::Landcycle { .. })) && may_offer(g, seat, c, a);
        cands.extend(hand_actions(c.id).into_iter().filter(offered));
    }
    for c in p.graveyard.iter().filter(|c| c.definition.is_land()) {
        cands.push(GameAction::PlayLandFromGraveyard(c.id));
    }
    let land_back = |c: &&crate::card::CardInstance| c.definition.has_modal_land_back();
    for c in p.graveyard.iter().chain(p.library.first()).chain(g.exile.iter()).filter(land_back) {
        cands.push(GameAction::PlayLandBack(c.id));
    }
    for c in p.library.first().into_iter().chain(g.exile.iter()).filter(|c| c.definition.is_land()) {
        cands.push(GameAction::PlayLand(c.id));
    }
    let creatures: Vec<CardId> =
        g.battlefield.iter().filter(|c| c.controller == seat && g.computed_is_creature(c)).map(|c| c.id).collect();
    for c in g.battlefield.iter().filter(|c| c.controller == seat) {
        if c.definition.card_types.contains(&crate::card::CardType::Artifact) && !c.definition.is_creature() {
            cands.extend(creatures.iter().map(|&t| GameAction::Equip { equipment: c.id, target: t }));
        }
        if c.face_down {
            cands.push(GameAction::TurnFaceUp { card_id: c.id });
        }
    }
    // Before the list is cut to one move a name: the wearer must not stand in
    // for its namesakes.
    if w.fixes(play_fixes::REPEATS) {
        cands.retain(|a| !play_fixes::repeats_itself(g, seat, a));
    }
    cands.into_iter().filter(|a| accepts(g, seat, a)).collect()
}

/// Whether the engine takes `a` from `seat`: [`GameState::would_accept`],
/// or — for a move that pauses on a cost prompt of its own (a landcycling
/// pick, a sacrifice to pay) — whether some answer to that prompt completes
/// it. `would_accept` refuses those for a bot seat (a paused cast the bot
/// can't finish deadlocked cube games), but they are legal moves and the
/// client's pilot makes them.
///
/// One engine run per move: a refusal is final, and a suspension is read
/// off the same probe ([`GameState::probe_on`]).
fn accepts(g: &GameState, seat: usize, a: &GameAction) -> bool {
    use crate::game::affordances::Probe;
    match GameState::probe_on(g, a.clone()) {
        Probe::Accepted(_) => true,
        Probe::Rejected => false,
        Probe::Suspended(probe) => some_answer_completes(&probe, seat),
    }
}

/// Whether `probe` is suspended on `seat`'s own cost prompt and one of its
/// first 16 answers completes the move.
fn some_answer_completes(probe: &GameState, seat: usize) -> bool {
    let Some(p) = probe.pending_decision.as_ref().filter(|p| p.resume.is_action_replay() && p.acting_player() == seat) else {
        return false;
    };
    let (answers, _) = prompt_moves(probe, &p.decision);
    answers.into_iter().take(16).any(|ans| {
        let mut t = probe.clone();
        t.perform_action(ans).is_ok() && !t.pending_decision.as_ref().is_some_and(|p| p.resume.is_action_replay())
    })
}

/// [`accepts`] as it was before the one-probe form: a `would_accept`, then
/// the action re-run on a clone. The parity test's reference.
#[cfg(test)]
fn accepts_reference(g: &GameState, seat: usize, a: &GameAction) -> bool {
    if g.would_accept(a.clone()) {
        return true;
    }
    let mut probe = g.clone();
    if probe.perform_action(a.clone()).is_err() {
        return false;
    }
    some_answer_completes(&probe, seat)
}

/// The actions [`other_moves`] tries for each hand card.
fn hand_actions(id: CardId) -> [GameAction; 7] {
    [
        GameAction::Cycle { card_id: id, x_value: None },
        GameAction::Landcycle { card_id: id },
        GameAction::ActivateDiscardAbility { card_id: id },
        GameAction::Foretell { card_id: id },
        GameAction::Plot { card_id: id },
        GameAction::CastFaceDown { card_id: id },
        GameAction::PlayLandBack(id),
    ]
}

/// Whether a hand card could take one of [`other_moves`]' actions at all:
/// the definition (or a grant) has what the engine's handler asks for
/// first. `false` means the engine rejects it before anything else, so the
/// probe is skipped; `true` leaves it to the probe. Seven doomed probes a
/// hand card were 61 % of a game's legality trials (2026-11-25).
fn may_offer(g: &GameState, seat: usize, c: &crate::card::CardInstance, a: &GameAction) -> bool {
    use crate::card::Keyword;
    let d = &c.definition;
    match a {
        GameAction::Cycle { .. } => {
            d.keywords.iter().any(|k| matches!(k, Keyword::Cycling(_) | Keyword::CyclingLife(_) | Keyword::CyclingSacrifice(_)))
                || g.granted_cycling_for(seat, c).is_some()
        }
        GameAction::Landcycle { .. } => {
            d.keywords.iter().any(|k| matches!(k, Keyword::Landcycling(..) | Keyword::Typecycling(_)))
                || g.granted_typecycling_for(c).is_some()
        }
        GameAction::ActivateDiscardAbility { .. } => d.discard_activated.is_some(),
        GameAction::Foretell { .. } => d.foretell_cost.is_some() || g.hand_foretell_grant(seat, c).is_some(),
        GameAction::Plot { .. } => d.plot_cost.is_some(),
        GameAction::CastFaceDown { .. } => d.has_morph_ability(),
        GameAction::PlayLandBack(_) => d.back_face.is_some() && !d.is_transforming_dfc(),
        _ => true,
    }
}

/// A combat list with more plans than this is built plan by plan under
/// [`RF_WIDE_LISTS`](super::bot::RF_WIDE_LISTS): under it nothing is cut (the
/// rest of [`MAX_MOVES`] is for the window's other moves).
const WIDE_FROM: usize = MAX_MOVES / 2;
/// The most blockers a wide list reads.
const WIDE_CREATURES: usize = 12;

/// How many plans give each creature nothing or one of its `options`.
fn plans<T>(options: &[Vec<T>]) -> usize {
    options.iter().fold(1usize, |n, o| n.saturating_mul(o.len() + 1))
}

/// `first`, then the plans that use one creature, then two, ..., up to
/// [`MAX_MOVES`] different ones in all (their order inside does not matter).
fn plans_by_size<T: Copy + Ord + std::hash::Hash>(first: Vec<Vec<T>>, options: &[Vec<T>]) -> Vec<Vec<T>> {
    let mut seen = std::collections::HashSet::new();
    let mut out: Vec<Vec<T>> = Vec::new();
    let mut add = |mut plan: Vec<T>| {
        plan.sort_unstable();
        if out.len() < MAX_MOVES && seen.insert(plan.clone()) {
            out.push(plan);
        }
        out.len() < MAX_MOVES
    };
    for plan in first {
        add(plan);
    }
    // Each plan with the index its next creature starts from.
    let mut level: Vec<(usize, Vec<T>)> = vec![(0, Vec::new())];
    while !level.is_empty() {
        let mut next = Vec::new();
        for (from, plan) in &level {
            for (i, opts) in options.iter().enumerate().skip(*from) {
                for &o in opts {
                    let mut p = plan.clone();
                    p.push(o);
                    if !add(p.clone()) {
                        return out;
                    }
                    next.push((i + 1, p));
                }
            }
        }
        level = next;
    }
    out
}

/// A cast or activation with its first target named.
fn names_a_target(a: &GameAction) -> bool {
    matches!(
        a,
        GameAction::CastSpell { target: Some(_), .. }
            | GameAction::CastFlashback { target: Some(_), .. }
            | GameAction::ActivateAbility { target: Some(_), .. }
    )
}

/// Taken as it stands, `a` stops to ask what its first target is.
fn asks_its_first_target(g: &GameState, a: &GameAction) -> bool {
    use crate::game::{affordances::Probe, types::ResumeContext};
    matches!(GameState::probe_on(g, a.clone()), Probe::Suspended(p)
        if p.pending_decision.as_ref().is_some_and(|d| matches!(d.resume, ResumeContext::CastSlot0TargetPick { .. })))
}

/// `cap` of `v`, spread evenly over it and in its order, the first always
/// kept. (Cutting the tail of a list built creature by creature drops every
/// set the oldest creatures are in.)
fn thin<T>(v: Vec<T>, cap: usize) -> Vec<T> {
    if v.len() <= cap {
        return v;
    }
    let mut order: Vec<usize> = (1..v.len()).collect();
    order.sort_unstable_by_key(|&i| (i as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15));
    let mut keep = vec![false; v.len()];
    for i in std::iter::once(0).chain(order).take(cap) {
        keep[i] = true;
    }
    v.into_iter().zip(keep).filter_map(|(x, k)| k.then_some(x)).collect()
}

/// `play_fixes::MENU_SLOTS`: the attacks a cut list must still hold:
/// everybody, everybody but one, and for each planeswalker enough to finish
/// it with the rest at the player.
fn wide_attacks(g: &GameState, options: &[Vec<crate::game::Attack>]) -> Vec<Vec<crate::game::Attack>> {
    use crate::game::AttackTarget;
    let at_player = |o: &Vec<crate::game::Attack>| *o.iter().find(|a| matches!(a.target, AttackTarget::Player(_))).unwrap_or(&o[0]);
    let all: Vec<_> = options.iter().map(at_player).collect();
    let mut out = vec![all.clone()];
    let mut walkers: Vec<AttackTarget> =
        options.iter().flatten().map(|a| a.target).filter(|t| matches!(t, AttackTarget::Planeswalker(_))).collect();
    walkers.sort_unstable_by_key(|t| format!("{t:?}"));
    walkers.dedup();
    for w in walkers {
        let AttackTarget::Planeswalker(id) = w else { continue };
        let mut left = g.battlefield_find(id).map_or(0, |c| c.counter_count(crate::card::CounterType::Loyalty)) as i32;
        let mut set = all.clone();
        for (a, o) in set.iter_mut().zip(options) {
            if left > 0 && o.iter().any(|x| x.target == w) {
                a.target = w;
                left -= g.computed_permanent(a.attacker).map_or(0, |cp| cp.power.max(0));
            }
        }
        out.push(set.iter().copied().filter(|a| a.target == w).collect());
        out.push(set);
    }
    if all.len() > 2 {
        out.extend((0..all.len()).map(|i| all.iter().enumerate().filter(|&(j, _)| j != i).map(|(_, a)| *a).collect()));
    }
    out
}

/// The attacks a wide board is offered: nobody, everyone at one target,
/// everyone but one, then by the number of attackers.
fn attacks_by_size(options: &[Vec<crate::game::Attack>]) -> Vec<Vec<crate::game::Attack>> {
    let most = options.iter().map(Vec::len).max().unwrap_or(0);
    let all = |t: usize, out: Option<usize>| -> Vec<crate::game::Attack> {
        options.iter().enumerate().filter(|(i, _)| Some(*i) != out).map(|(_, o)| o[t.min(o.len() - 1)]).collect()
    };
    let mut first = vec![Vec::new()];
    first.extend((0..most).map(|t| all(t, None)));
    first.extend((0..most).flat_map(|t| (0..options.len()).map(move |i| (t, i))).map(|(t, i)| all(t, Some(i))));
    let key = |a: &crate::game::Attack| (a.attacker, format!("{:?}", a.target));
    // `Attack` has no order: number the pairs, build on the numbers.
    let mut flat: Vec<crate::game::Attack> = options.iter().flatten().copied().collect();
    flat.sort_by_cached_key(key);
    let id = |a: &crate::game::Attack| flat.iter().position(|x| x == a).expect("one of the options");
    let ids = |v: &[crate::game::Attack]| v.iter().map(id).collect::<Vec<usize>>();
    let numbered: Vec<Vec<usize>> = options.iter().map(|o| ids(o)).collect();
    plans_by_size(first.iter().map(|v| ids(v)).collect(), &numbered)
        .into_iter()
        .map(|plan| plan.into_iter().map(|i| flat[i]).collect())
        .collect()
}

/// The blocks a wide board is offered: nobody, the rule's block, that block
/// with one creature moved or added, then by the number of blockers.
fn wide_blocks(options: &[Vec<(CardId, CardId)>], rule: Vec<(CardId, CardId)>) -> Vec<Vec<(CardId, CardId)>> {
    let mut first = vec![Vec::new(), rule.clone()];
    for opts in options {
        let Some(&(blocker, _)) = opts.first() else { continue };
        let rest: Vec<(CardId, CardId)> = rule.iter().copied().filter(|&(b, _)| b != blocker).collect();
        first.push(rest.clone());
        first.extend(opts.iter().map(|&o| rest.iter().copied().chain([o]).collect()));
    }
    plans_by_size(first, options)
}

/// Every attack declaration: each eligible creature at no target or at any
/// target it may attack (the player, an opposing planeswalker or battle),
/// the whole set engine-validated. Capped at eight creatures and
/// [`MAX_MOVES`] sets; under [`RF_WIDE_LISTS`](super::bot::RF_WIDE_LISTS) a
/// list over that is [`attacks_by_size`].
fn attack_declarations(g: &GameState, seat: usize, w: &EvalWeights) -> (Vec<GameAction>, bool) {
    use crate::game::{Attack, AttackTarget};
    let mut targets = vec![AttackTarget::Player(g.next_alive_seat(seat))];
    for c in g.battlefield.iter().filter(|c| c.controller != seat) {
        if c.definition.is_planeswalker() || g.attackable_creature(c) {
            targets.push(AttackTarget::Planeswalker(c.id));
        }
        if c.definition.is_battle() {
            targets.push(AttackTarget::Battle(c.id));
        }
    }
    let mut truncated = false;
    let mut options: Vec<Vec<Attack>> = Vec::new();
    for c in g.battlefield.iter().filter(|c| c.controller == seat && g.computed_is_creature(c)) {
        let mine: Vec<Attack> = targets
            .iter()
            .map(|&target| Attack { attacker: c.id, target })
            .filter(|a| g.would_accept(GameAction::DeclareAttackers(vec![*a])))
            .collect();
        if !mine.is_empty() {
            options.push(mine);
        }
    }
    if w.rating_fixes & super::bot::RF_WIDE_LISTS != 0 && plans(&options) > WIDE_FROM {
        let decls = attacks_by_size(&options).into_iter().map(GameAction::DeclareAttackers);
        return (decls.filter(|a| g.would_accept(a.clone())).collect(), true);
    }
    let slots = w.fixes(play_fixes::MENU_SLOTS);
    let wide = if slots && options.len() > 2 { wide_attacks(g, &options) } else { Vec::new() };
    if options.len() > 8 {
        if slots {
            options.sort_by_cached_key(|o| std::cmp::Reverse(g.computed_permanent(o[0].attacker).map_or(0, |cp| cp.power)));
        }
        options.truncate(8);
        truncated = true;
    }
    let mut sets: Vec<Vec<Attack>> = vec![Vec::new()];
    for opts in &options {
        let mut next = Vec::new();
        for base in &sets {
            next.push(base.clone());
            for a in opts {
                let mut b = base.clone();
                b.push(*a);
                next.push(b);
            }
        }
        if next.len() > MAX_MOVES * 4 {
            next = if slots { thin(next, MAX_MOVES * 4) } else { next.into_iter().take(MAX_MOVES * 4).collect() };
            truncated = true;
        }
        sets = next;
    }
    let ok = |v: Vec<Vec<Attack>>| -> Vec<GameAction> {
        v.into_iter().map(GameAction::DeclareAttackers).filter(|a| g.would_accept(a.clone())).collect()
    };
    let mut decls = ok(sets);
    if slots {
        let wide = ok(wide);
        let room = MAX_MOVES.saturating_sub(wide.len() + 2);
        decls = wide.into_iter().chain(thin(decls, room)).collect();
    }
    (decls, truncated)
}

/// Every block declaration: each untapped creature on no attacker or on
/// any attacker it can block — alone, or with one other blocker (menace) —
/// the whole set engine-validated. Capped at eight blockers and
/// [`MAX_MOVES`] sets; under [`RF_WIDE_LISTS`](super::bot::RF_WIDE_LISTS) at
/// [`WIDE_CREATURES`], and a list over [`WIDE_FROM`] starts from the rule's
/// block ([`wide_blocks`]).
fn block_declarations(g: &GameState, seat: usize, w: &EvalWeights) -> (Vec<GameAction>, bool) {
    let mut truncated = false;
    let mut mine: Vec<CardId> = g
        .battlefield
        .iter()
        .filter(|c| c.controller == seat && g.computed_is_creature(c) && !c.tapped)
        .map(|c| c.id)
        .collect();
    let by_size = w.rating_fixes & super::bot::RF_WIDE_LISTS != 0;
    let slots = w.fixes(play_fixes::MENU_SLOTS);
    // Twelve: past eight the sets are thinned, so no blocker is left out.
    let most = if by_size || slots { WIDE_CREATURES } else { 8 };
    if mine.len() > most {
        mine.truncate(most);
        truncated = true;
    }
    let attackers: Vec<CardId> = g.attacking().iter().map(|a| a.attacker).collect();
    let ok = |v: Vec<(CardId, CardId)>| g.would_accept(GameAction::DeclareBlockers(v));
    let options: Vec<Vec<Option<CardId>>> = mine
        .iter()
        .map(|&b| {
            let mut v = vec![None];
            for &a in &attackers {
                if ok(vec![(b, a)]) || mine.iter().any(|&b2| b2 != b && ok(vec![(b, a), (b2, a)])) {
                    v.push(Some(a));
                }
            }
            v
        })
        .collect();
    if by_size {
        let pairs: Vec<Vec<(CardId, CardId)>> =
            options.iter().zip(&mine).map(|(o, &b)| o.iter().flatten().map(|&a| (b, a)).collect()).collect();
        if plans(&pairs) > WIDE_FROM {
            let rule = match super::bot::heuristic_block_declaration(g, seat, w) {
                GameAction::DeclareBlockers(v) => v,
                _ => Vec::new(),
            };
            let decls = wide_blocks(&pairs, rule).into_iter().filter(|v| ok(v.clone())).map(GameAction::DeclareBlockers);
            return (decls.collect(), true);
        }
    }
    let mut sets: Vec<Vec<(CardId, CardId)>> = vec![Vec::new()];
    for (i, opts) in options.iter().enumerate() {
        let mut next = Vec::new();
        for base in &sets {
            for o in opts {
                let mut b = base.clone();
                if let Some(a) = o {
                    b.push((mine[i], *a));
                }
                next.push(b);
            }
        }
        if next.len() > MAX_MOVES * 4 {
            next = if slots { thin(next, MAX_MOVES * 4) } else { next.into_iter().take(MAX_MOVES * 4).collect() };
            truncated = true;
        }
        sets = next;
    }
    // Thinned: the rule's own plan and every one-creature change of it.
    if slots && truncated {
        let plan = super::bot::greedy_blocks(g, seat, w);
        let mut near = vec![plan.clone()];
        near.extend((0..plan.len()).map(|i| plan.iter().enumerate().filter(|&(j, _)| j != i).map(|(_, p)| *p).collect()));
        for (i, opts) in options.iter().enumerate().filter(|(i, _)| !plan.iter().any(|(b, _)| *b == mine[*i])) {
            near.extend(opts.iter().flatten().map(|a| plan.iter().copied().chain([(mine[i], *a)]).collect()));
        }
        near.retain(|v| ok(v.clone()));
        sets.retain(|v| ok(v.clone()));
        let room = MAX_MOVES.saturating_sub(near.len() + 2);
        let decls = near.into_iter().chain(thin(sets, room)).map(GameAction::DeclareBlockers).collect();
        return (decls, truncated);
    }
    let decls = sets.into_iter().filter(|v| ok(v.clone())).map(GameAction::DeclareBlockers).collect();
    (decls, truncated)
}

/// The canonical key of a move: its debug text, card ids named, the
/// target dropped where the spell or ability takes none, and a prompt's
/// "engine default" answers spelled out.
pub fn key(g: &GameState, seat: usize, a: &GameAction) -> String {
    key_with(g, seat, a, Keying::PLAIN)
}

/// [`key`]; at `keying.structural` a block declaration keeps which blockers
/// share an attacker, and at `keying.state` a named permanent carries its
/// state where a same-named one differs. By names alone "the 1/4 and the
/// 2/2 each block a different Raider" and "both block one Raider" are one
/// move, so against same-named attackers (tokens) the double block could
/// go missing (blunder item `control_keeps_its_blockers_home`). Same-named
/// attackers stay interchangeable.
pub fn key_with(g: &GameState, seat: usize, a: &GameAction, keying: Keying) -> String {
    if keying.structural && let GameAction::DeclareBlockers(v) = a {
        let name = |id: CardId| -> String {
            let n = g.find_card_anywhere(id).map_or("?", |c| c.definition.name);
            if keying.state { format!("{n}{}", state_tag(g, id)) } else { n.to_string() }
        };
        let mut groups: Vec<(CardId, Vec<String>)> = Vec::new();
        for &(blocker, attacker) in v {
            match groups.iter_mut().find(|(x, _)| *x == attacker) {
                Some((_, bl)) => bl.push(name(blocker)),
                None => groups.push((attacker, vec![name(blocker)])),
            }
        }
        let mut out: Vec<(String, Vec<String>)> = groups
            .into_iter()
            .map(|(attacker, mut bl)| {
                bl.sort_unstable();
                (name(attacker), bl)
            })
            .collect();
        out.sort();
        return format!("DeclareBlockers({out:?})");
    }
    let mut a = a.clone();
    // Unordered answers compare as sets.
    match &mut a {
        GameAction::DeclareAttackers(v) => v.sort_by_key(|x| x.attacker),
        GameAction::DeclareBlockers(v) => v.sort(),
        GameAction::SubmitDecision(DecisionAnswer::Discard(v) | DecisionAnswer::Cards(v)) => v.sort(),
        GameAction::SubmitDecision(DecisionAnswer::Modes(v)) => v.sort(),
        _ => {}
    }
    if let Some(eff) = effect_of(g, seat, &a)
        && !eff.requires_target()
    {
        clear_targets(&mut a);
    }
    name_ids(g, &format!("{a:?}"), keying.state, keying.side.then_some(seat))
}

/// A battlefield permanent's state, `[p/t dmg T]`, when another permanent
/// of its name differs from it in power, toughness, damage or tapped;
/// empty otherwise, so identical twins (and every unique name) key as
/// before.
fn state_tag(g: &GameState, id: CardId) -> String {
    let Some(c) = g.battlefield_find(id) else { return String::new() };
    let sig = |x: &crate::card::CardInstance| (x.power(), x.toughness(), x.damage, x.tapped);
    let mine = sig(c);
    let differs = g.battlefield.iter().any(|o| o.id != id && o.definition.name == c.definition.name && sig(o) != mine);
    if !differs {
        return String::new();
    }
    format!("[{}/{} d{}{}]", mine.0, mine.1, mine.2, if mine.3 { " T" } else { "" })
}

/// A battlefield permanent's controller relative to `seat`, `@me` / `@opp`,
/// when a same-named permanent has another controller; empty otherwise.
fn side_tag(g: &GameState, id: CardId, seat: usize) -> &'static str {
    let Some(c) = g.battlefield_find(id) else { return "" };
    let twin = g.battlefield.iter().any(|o| o.id != id && o.definition.name == c.definition.name && o.controller != c.controller);
    match (twin, c.controller == seat) {
        (false, _) => "",
        (true, true) => "@me",
        (true, false) => "@opp",
    }
}

/// `CardId(n)` → the card's name wherever it is (with its [`state_tag`] at
/// `state`, and its [`side_tag`] from `side`'s seat).
fn name_ids(g: &GameState, text: &str, state: bool, side: Option<usize>) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(i) = rest.find("CardId(") {
        out.push_str(&rest[..i]);
        let tail = &rest[i + 7..];
        let Some(j) = tail.find(')') else {
            out.push_str(&rest[i..]);
            return out;
        };
        match tail[..j].parse::<u32>() {
            Ok(n) => {
                out.push_str(card_name(g, CardId(n)));
                if state {
                    out.push_str(&state_tag(g, CardId(n)));
                }
                if let Some(seat) = side {
                    out.push_str(side_tag(g, CardId(n), seat));
                }
            }
            Err(_) => out.push_str(&rest[i..i + 7 + j + 1]),
        }
        rest = &tail[j + 1..];
    }
    out.push_str(rest);
    out
}

fn card_name(g: &GameState, id: CardId) -> &'static str {
    if let Some(c) = g.battlefield_find(id) {
        return c.definition.name;
    }
    g.players
        .iter()
        .flat_map(|p| p.hand.iter().chain(p.graveyard.iter()).chain(p.library.iter()))
        .chain(g.exile.iter())
        .find(|c| c.id == id)
        .map(|c| c.definition.name)
        .unwrap_or("?")
}

/// The effect whose targets a cast or an activation chooses: the card's
/// spell effect wherever the card is, an activated or loyalty ability's
/// effect on the battlefield. `None` for anything else.
fn effect_of(g: &GameState, seat: usize, a: &GameAction) -> Option<Effect> {
    let find_card = |id: CardId| {
        let p = &g.players[seat];
        p.hand
            .iter()
            .chain(p.graveyard.iter())
            .chain(g.exile.iter())
            .find(|c| c.id == id)
            .map(|c| c.definition.effect.clone())
    };
    match a {
        GameAction::ActivateAbility { card_id, ability_index, .. } => g
            .battlefield_find(*card_id)
            .and_then(|c| c.definition.activated_abilities.get(*ability_index))
            .map(|ab| ab.effect.clone()),
        GameAction::ActivateLoyaltyAbility { card_id, ability_index, .. } => g.battlefield_find(*card_id).and_then(|c| {
            crate::game::effective_loyalty_abilities(g, c).get(*ability_index).map(|ab| ab.effect.clone())
        }),
        GameAction::SubmitDecision(_) | GameAction::PassPriority => None,
        _ => {
            let v = serde_json::to_value(a).ok()?;
            let obj = v.as_object()?.values().next()?.as_object()?;
            let id = obj.get("card_id")?.as_u64()?;
            find_card(CardId(id as u32))
        }
    }
}

fn clear_targets(a: &mut GameAction) {
    let Ok(mut v) = serde_json::to_value(&*a) else { return };
    let Some(obj) = v.as_object_mut().and_then(|m| m.values_mut().next()).and_then(|x| x.as_object_mut()) else { return };
    let mut changed = false;
    if obj.get("target").is_some_and(|t| !t.is_null()) {
        obj.insert("target".into(), serde_json::Value::Null);
        changed = true;
    }
    if obj.get("additional_targets").is_some_and(|t| t.as_array().is_some_and(|x| !x.is_empty())) {
        obj.insert("additional_targets".into(), serde_json::Value::Array(Vec::new()));
        changed = true;
    }
    if changed && let Ok(b) = serde_json::from_value(v) {
        *a = b;
    }
}

/// Whether a cast or activation names its first target and its mode.
fn names(a: &GameAction) -> Option<(bool, bool)> {
    match a {
        GameAction::CastSpell { target, mode, .. }
        | GameAction::CastFlashback { target, mode, .. }
        | GameAction::ActivateAbility { target, mode, .. } => Some((target.is_some(), mode.is_some())),
        GameAction::ActivateLoyaltyAbility { target, .. } => Some((target.is_some(), true)),
        _ => None,
    }
}

/// [`RF_NAMED_ONLY`](super::bot::RF_NAMED_ONLY): drop from `fanned` the moves
/// with an open mode when another names one, and say whether `a` itself is a
/// copy that leaves open what every (legal) move in `fanned` names. An
/// optional target left empty is in `fanned` too, so it stays.
fn drop_open_copies(a: &GameAction, fanned: &mut Vec<GameAction>) -> bool {
    let Some((aimed, moded)) = names(a) else { return false };
    if fanned.iter().any(|f| names(f).is_some_and(|n| n.1)) {
        fanned.retain(|f| names(f).is_some_and(|n| n.1));
    }
    let all = |by: fn((bool, bool)) -> bool| !fanned.is_empty() && fanned.iter().all(|f| names(f).is_some_and(by));
    (!aimed && all(|n| n.0)) || (!moded && all(|n| n.1))
}

/// A cast or activation over every target combination, X value and mode
/// its effect allows, each one the engine accepts. Empty when `a` has none
/// of those fields to vary (the caller keeps `a` itself).
fn fan_out(g: &GameState, seat: usize, a: &GameAction, concrete: bool, cut: &mut bool) -> Vec<GameAction> {
    let Ok(v) = serde_json::to_value(a) else { return Vec::new() };
    let Some((variant, body)) = v.as_object().and_then(|m| m.iter().next()) else { return Vec::new() };
    let Some(body) = body.as_object() else { return Vec::new() };
    let has = |f: &str| body.contains_key(f);
    if !has("target") && !has("x_value") && !has("mode") {
        return Vec::new();
    }
    let Some(eff) = effect_of(g, seat, a) else { return Vec::new() };
    let card_id = body.get("card_id").and_then(|x| x.as_u64()).map(|n| CardId(n as u32));

    let xs: Vec<Option<u32>> = if has("x_value") && x_cost(g, seat, a) {
        *cut = true; // bounded X enumeration, conservatively count as limited
        (0..=MAX_X).map(Some).collect()
    } else {
        vec![body.get("x_value").and_then(|x| x.as_u64()).map(|x| x as u32)]
    };
    let modes: Vec<Option<usize>> = match (&eff, has("mode")) {
        // No mode is a move too: the engine asks for it on resolution.
        (Effect::ChooseMode(v), true) => std::iter::once(None).chain((0..v.len()).map(Some)).collect(),
        _ => vec![body.get("mode").and_then(|x| x.as_u64()).map(|x| x as usize)],
    };
    let mut out = Vec::new();
    // An explicit mode has its own target filters, optionality and slot count.
    // Keep the deferred-mode path for spells that prompt on resolution.
    for &m in &modes {
        let branch = match (&eff, m) {
            (Effect::ChooseMode(v), Some(i)) => &v[i],
            _ => &eff,
        };
        let combos = target_combinations(g, seat, card_id, branch, has("target"), concrete, cut);
        for c in &combos {
            for &x in &xs {
                let mut b = body.clone();
                if has("target") && (!c.is_empty() || matches!(eff, Effect::ChooseMode(_))) {
                    b.insert("target".into(), serde_json::to_value(c.first().cloned().flatten()).unwrap_or_default());
                    if has("additional_targets") {
                        let rest: Vec<Target> = c.iter().skip(1).flatten().cloned().collect();
                        b.insert("additional_targets".into(), serde_json::to_value(rest).unwrap_or_default());
                    }
                }
                if has("x_value") {
                    b.insert("x_value".into(), serde_json::to_value(x).unwrap_or_default());
                }
                if has("mode") {
                    b.insert("mode".into(), serde_json::to_value(m).unwrap_or_default());
                }
                let mut wrapped = serde_json::Map::new();
                wrapped.insert(variant.clone(), serde_json::Value::Object(b));
                if let Ok(act) = serde_json::from_value::<GameAction>(serde_json::Value::Object(wrapped))
                    && accepts(g, seat, &act)
                {
                    out.push(act);
                }
            }
        }
    }
    out
}

fn target_combinations(
    g: &GameState, seat: usize, card_id: Option<CardId>, eff: &Effect,
    has_target: bool, concrete: bool, cut: &mut bool,
) -> Vec<Vec<Option<Target>>> {
    // Target combinations, slot 0 in `target` and the rest in
    // `additional_targets`; an optional slot may stay empty.
    let mut combos: Vec<Vec<Option<Target>>> = vec![Vec::new()];
    if has_target && eff.requires_target() {
        let slots = eff.target_slot_count().max(1);
        // CR 115.3 — "one or two target creatures" are two creatures.
        let distinct = eff.distinct_target_range(None);
        for s in 0..slots as u8 {
            let one_word = distinct.filter(|&(first, n)| s >= first && s - first < n).map(|(first, _)| usize::from(first));
            let Some(filter) = eff.target_filter_for_slot(s) else { break };
            let mut opts: Vec<Option<Target>> =
                g.legal_targets_for_filter(filter, eff.accepts_player_target(), seat, card_id).into_iter().map(Some).collect();
            if eff.target_slot_optional(s, None) || opts.is_empty() {
                opts.push(None);
            }
            let mut next = Vec::new();
            for base in &combos {
                for o in &opts {
                    // A later slot can't be filled once an earlier one is empty.
                    if o.is_some() && base.last().is_some_and(|b: &Option<Target>| b.is_none()) {
                        continue;
                    }
                    if o.is_some() && one_word.is_some_and(|first| base[first..].contains(o)) {
                        continue;
                    }
                    let mut c = base.clone();
                    c.push(o.clone());
                    next.push(c);
                }
            }
            *cut |= next.len() > MAX_TARGET_COMBOS;
            next.truncate(MAX_TARGET_COMBOS);
            combos = next;
        }
    }
    // Spell IDs live on the stack, outside the permanent target pool.
    if concrete && has_target && eff.any_nested(&|e| matches!(e,
        Effect::CounterSpell { .. } | Effect::CounterSpellToZone { .. }
            | Effect::CounterSpellExileSameNamed { .. } | Effect::CounterUnlessPaid { .. } | Effect::CounterUnless { .. }))
    {
        for item in &g.stack {
            if let crate::game::types::StackItem::Spell { card, .. } = item {
                combos.push(vec![Some(Target::Permanent(card.id))]);
            }
        }
    }
    combos
}

/// Whether the card a cast names has {X} in its cost.
fn x_cost(g: &GameState, seat: usize, a: &GameAction) -> bool {
    let Ok(v) = serde_json::to_value(a) else { return false };
    let Some(id) = v.as_object().and_then(|m| m.values().next()).and_then(|b| b.get("card_id")).and_then(|x| x.as_u64())
    else {
        return false;
    };
    let id = CardId(id as u32);
    let p = &g.players[seat];
    p.hand
        .iter()
        .chain(p.graveyard.iter())
        .chain(g.exile.iter())
        .find(|c| c.id == id)
        .is_some_and(|c| c.definition.cost.has_x())
}

// ── Prompts ────────────────────────────────────────────────────────────

/// Every answer to `d` (up to [`MAX_MOVES`]), and whether the list is cut.
fn prompt_moves(g: &GameState, d: &Decision) -> (Vec<GameAction>, bool) {
    let mut truncated = false;
    let ids = |v: &[(CardId, String)]| v.iter().map(|(id, _)| *id).collect::<Vec<_>>();
    let answers: Vec<DecisionAnswer> = match d {
        Decision::ChooseTarget { legal, optional, .. } => {
            let mut v: Vec<DecisionAnswer> = legal.iter().cloned().map(DecisionAnswer::Target).collect();
            if *optional || legal.is_empty() {
                v.push(DecisionAnswer::DeclineTarget);
            }
            v
        }
        Decision::ChooseMode { num_modes, .. } => (0..*num_modes).map(DecisionAnswer::Mode).collect(),
        Decision::ChooseColor { legal, .. } => legal.iter().map(|c| DecisionAnswer::Color(*c)).collect(),
        Decision::Scry { cards, mode, .. } => {
            let c = ids(cards);
            match mode {
                ScryMode::Rearrange => perms(&c, c.len(), &mut truncated)
                    .into_iter()
                    .map(|p| DecisionAnswer::ScryOrder { kept_top: p, bottom: vec![] })
                    .collect(),
                ScryMode::OrderBottom => perms(&c, c.len(), &mut truncated)
                    .into_iter()
                    .map(|p| DecisionAnswer::ScryOrder { kept_top: vec![], bottom: p })
                    .collect(),
                // Scry and surveil: which cards stay on top, in what order;
                // the rest go down (or to the graveyard) in the given order.
                ScryMode::Scry | ScryMode::Surveil => {
                    let mut v = Vec::new();
                    for k in 0..=c.len() {
                        for top in perms(&c, k, &mut truncated) {
                            let bottom = c.iter().copied().filter(|x| !top.contains(x)).collect();
                            v.push(DecisionAnswer::ScryOrder { kept_top: top, bottom });
                        }
                    }
                    v
                }
            }
        }
        Decision::Discard { count, hand, .. } => {
            subsets(&ids(hand), *count as usize, *count as usize, &mut truncated).into_iter().map(DecisionAnswer::Discard).collect()
        }
        Decision::SearchLibrary { candidates, eligible, .. } => {
            let pool = eligible.clone().unwrap_or_else(|| ids(candidates));
            let mut v: Vec<DecisionAnswer> = pool.into_iter().map(|id| DecisionAnswer::Search(Some(id))).collect();
            v.push(DecisionAnswer::Search(None));
            v
        }
        Decision::OptionalTrigger { .. } | Decision::CommanderRedirect { .. } => {
            vec![DecisionAnswer::Bool(true), DecisionAnswer::Bool(false)]
        }
        Decision::CoinFlip { .. } => vec![DecisionAnswer::Bool(true), DecisionAnswer::Bool(false)],
        Decision::PutOnLibrary { count, hand, .. } => {
            perms(&ids(hand), *count, &mut truncated).into_iter().map(DecisionAnswer::PutOnLibrary).collect()
        }
        Decision::Mulligan { serum_powders, mulligans_taken, .. } => {
            // CR 103.5 puts no cap on mulligans, but past the seventh (eighth
            // with a multiplayer free one) the kept hand is empty either way,
            // so another is only a loop: a policy that prefers it never
            // keeps (a root-only test pilot did, 8,000 times, 2026-11-25).
            let mut v = vec![DecisionAnswer::Keep];
            if *mulligans_taken < 8 {
                v.push(DecisionAnswer::TakeMulligan);
            }
            v.extend(serum_powders.iter().map(|id| DecisionAnswer::SerumPowder(*id)));
            v
        }
        Decision::ChooseCreatureType { suggestions, excluded, .. } => {
            // Any creature type is legal; the suggestions are the ones that
            // matter on this board.
            truncated = true;
            suggestions.iter().filter(|t| !excluded.contains(t)).map(|t| DecisionAnswer::CreatureType(*t)).collect()
        }
        Decision::ChooseCreatureTypePair { suggestions, excluded, .. } => {
            truncated = true;
            let s: Vec<_> = suggestions.iter().filter(|t| !excluded.contains(t)).copied().collect();
            let mut v = Vec::new();
            for a in &s {
                for b in &s {
                    if a != b {
                        v.push(DecisionAnswer::CreatureTypePair(*a, *b));
                    }
                }
            }
            v
        }
        Decision::NameCard { suggestions, .. } => {
            truncated = true;
            suggestions.iter().cloned().map(DecisionAnswer::NamedCard).collect()
        }
        Decision::DieRoll { sides, rolled, .. } => {
            if (1..=*sides).contains(rolled) {
                vec![DecisionAnswer::DieRoll(*rolled)]
            } else {
                (1..=*sides).map(DecisionAnswer::DieRoll).collect()
            }
        }
        Decision::CombatDamageOrder { blockers, .. } => {
            let mut v = vec![DecisionAnswer::DamageOrder(Vec::new())];
            v.extend(perms(&ids(blockers), blockers.len(), &mut truncated).into_iter().map(DecisionAnswer::DamageOrder));
            v
        }
        Decision::ChooseModes { num_modes, count, default, .. } => {
            let all: Vec<u8> = (0..*num_modes as u8).collect();
            let mut v: Vec<DecisionAnswer> =
                subsets(&all, 1, *count, &mut truncated).into_iter().map(DecisionAnswer::Modes).collect();
            if !v.contains(&DecisionAnswer::Modes(default.clone())) {
                v.push(DecisionAnswer::Modes(default.clone()));
            }
            v
        }
        Decision::Learn { lessons, hand, .. } => {
            let mut v: Vec<DecisionAnswer> =
                lessons.iter().map(|(id, _)| DecisionAnswer::Learn(LearnChoice::FetchLesson(*id))).collect();
            v.extend(hand.iter().map(|(id, _)| DecisionAnswer::Learn(LearnChoice::Rummage { discard: *id })));
            v.push(DecisionAnswer::Learn(LearnChoice::Decline));
            v
        }
        Decision::OrderTriggers { triggers, .. } => {
            let mut v = vec![DecisionAnswer::TriggerOrder(Vec::new())];
            v.extend(perms(&ids(triggers), triggers.len(), &mut truncated).into_iter().map(DecisionAnswer::TriggerOrder));
            v
        }
        Decision::DivideDamage { total, targets, .. } => {
            compositions(*total, targets.len(), &mut truncated).into_iter().map(DecisionAnswer::DamageDivision).collect()
        }
        Decision::AssignCombatDamage { attacker_power, blockers, .. } => {
            // The engine's default (lethal down the order) plus every split
            // of the power over the blockers.
            let mut v = vec![DecisionAnswer::CombatDamageAssignment(Vec::new())];
            let parts = compositions_with_zero(*attacker_power, blockers.len(), &mut truncated);
            v.extend(parts.into_iter().map(|p| {
                DecisionAnswer::CombatDamageAssignment(blockers.iter().map(|(id, _, _)| *id).zip(p).collect())
            }));
            v
        }
        Decision::ChooseLegendToKeep { duplicates, .. } => {
            duplicates.iter().map(|(id, _)| DecisionAnswer::KeptLegend(*id)).collect()
        }
        Decision::ChooseAmount { max, .. } => (0..=*max).map(DecisionAnswer::Amount).collect(),
        Decision::ChooseOption { options, .. } => (0..options.len() as u32).map(DecisionAnswer::Amount).collect(),
        Decision::ChooseCards { candidates, min, max, eligible, .. } => {
            let pool = eligible.clone().unwrap_or_else(|| ids(candidates));
            subsets(&pool, *min as usize, *max as usize, &mut truncated).into_iter().map(DecisionAnswer::Cards).collect()
        }
    };
    let mut moves: Vec<GameAction> = answers.into_iter().map(GameAction::SubmitDecision).collect();
    if moves.len() > MAX_MOVES {
        moves.truncate(MAX_MOVES);
        truncated = true;
    }
    let _ = g;
    (moves, truncated)
}

/// Ordered selections of `k` from `items`, up to [`MAX_MOVES`].
fn perms<T: Copy + PartialEq>(items: &[T], k: usize, truncated: &mut bool) -> Vec<Vec<T>> {
    let mut out = Vec::new();
    let mut cur = Vec::with_capacity(k);
    fn rec<T: Copy + PartialEq>(items: &[T], k: usize, cur: &mut Vec<T>, out: &mut Vec<Vec<T>>, truncated: &mut bool) {
        if out.len() >= MAX_MOVES {
            *truncated = true;
            return;
        }
        if cur.len() == k {
            out.push(cur.clone());
            return;
        }
        for &x in items {
            if !cur.contains(&x) {
                cur.push(x);
                rec(items, k, cur, out, truncated);
                cur.pop();
            }
        }
    }
    if k <= items.len() {
        rec(items, k, &mut cur, &mut out, truncated);
    }
    out
}

/// Unordered subsets of `items` of size `lo..=hi`, up to [`MAX_MOVES`].
fn subsets<T: Copy>(items: &[T], lo: usize, hi: usize, truncated: &mut bool) -> Vec<Vec<T>> {
    let mut out = Vec::new();
    fn rec<T: Copy>(items: &[T], start: usize, lo: usize, hi: usize, cur: &mut Vec<T>, out: &mut Vec<Vec<T>>, truncated: &mut bool) {
        if out.len() >= MAX_MOVES {
            *truncated = true;
            return;
        }
        if cur.len() >= lo {
            out.push(cur.clone());
        }
        if cur.len() == hi {
            return;
        }
        for i in start..items.len() {
            cur.push(items[i]);
            rec(items, i + 1, lo, hi, cur, out, truncated);
            cur.pop();
        }
    }
    rec(items, 0, lo, hi.min(items.len()), &mut Vec::new(), &mut out, truncated);
    out
}

/// Splits of `total` into `n` parts of at least one each.
fn compositions(total: u32, n: usize, truncated: &mut bool) -> Vec<Vec<u32>> {
    if n == 0 || (total as usize) < n {
        return vec![Vec::new()];
    }
    compositions_with_zero(total - n as u32, n, truncated).into_iter().map(|v| v.into_iter().map(|x| x + 1).collect()).collect()
}

/// Splits of `total` into `n` parts of zero or more.
fn compositions_with_zero(total: u32, n: usize, truncated: &mut bool) -> Vec<Vec<u32>> {
    let mut out = Vec::new();
    fn rec(left: u32, n: usize, cur: &mut Vec<u32>, out: &mut Vec<Vec<u32>>, truncated: &mut bool) {
        if out.len() >= MAX_MOVES {
            *truncated = true;
            return;
        }
        if cur.len() + 1 == n {
            cur.push(left);
            out.push(cur.clone());
            cur.pop();
            return;
        }
        for x in 0..=left {
            cur.push(x);
            rec(left - x, n, cur, out, truncated);
            cur.pop();
        }
    }
    if n == 0 {
        return vec![Vec::new()];
    }
    rec(total, n, &mut Vec::new(), &mut out, truncated);
    out
}

// ── The coverage census ────────────────────────────────────────────────

/// One decision the pilot made, against the list.
#[derive(Debug, Clone)]
pub struct CensusRow {
    pub kind: Kind,
    pub moves: usize,
    pub truncated: bool,
    /// The pilot's move is on the list (by [`key`]).
    pub covered: bool,
    /// The pilot's move: its variant and key, for the misses list.
    pub variant: String,
    pub chosen: String,
    /// Prompt answers on the list that the engine refused on a clone.
    pub rejected: usize,
    /// Microseconds to build the list, and to build and encode every
    /// move's successor state (what a policy decision costs before the
    /// net's forward passes).
    pub menu_us: f64,
    pub succ_us: f64,
}

/// Play a game with `pilot` on both seats and check every decision either
/// seat makes against its list.
pub fn census_game(template: &GameState, pilot: super::MctsConfig, seed: u64) -> Vec<CensusRow> {
    use super::bot::Bot;
    let w = pilot.weights;
    let mut g = super::action_gap::start_game(template, &w, seed);
    let mut bots = [super::MctsBot::new(pilot), super::MctsBot::new(pilot)];
    let mut out = Vec::new();
    let mut fuel = 6000u32;
    while fuel > 0 && !g.is_game_over() && g.turn_number <= 30 {
        fuel -= 1;
        let mut acted = false;
        for (seat, bot) in bots.iter_mut().enumerate() {
            let t0 = web_time::Instant::now();
            let m = menu(&g, seat, &w);
            let menu_us = t0.elapsed().as_secs_f64() * 1e6;
            let succ_us = m.as_ref().map_or(0.0, |m| {
                let t1 = web_time::Instant::now();
                for x in &m.moves {
                    let mut next = g.clone();
                    if next.perform_action(x.clone()).is_ok() {
                        std::hint::black_box(super::encode::encode_state(&next, seat, super::net_eval::vocab()));
                    }
                }
                t1.elapsed().as_secs_f64() * 1e6
            });
            let Some(a) = bot.next_action(&g, seat) else { continue };
            let before = g.clone();
            if g.perform_action(a.clone()).is_err() {
                continue;
            }
            acted = true;
            if let Some(m) = m {
                let chosen = key(&before, seat, &a);
                let covered = m.moves.iter().any(|x| key(&before, seat, x) == chosen);
                let rejected = if matches!(m.kind, Kind::Prompt(_)) {
                    m.moves.iter().take(32).filter(|x| before.clone().perform_action((*x).clone()).is_err()).count()
                } else {
                    0
                };
                let variant = format!("{a:?}").split([' ', '(', '{']).next().unwrap_or("").to_string();
                let variant = match &a {
                    GameAction::SubmitDecision(d) => {
                        format!("SubmitDecision::{}", format!("{d:?}").split([' ', '(', '{']).next().unwrap_or(""))
                    }
                    _ => variant,
                };
                out.push(CensusRow {
                    kind: m.kind,
                    moves: m.moves.len(),
                    truncated: m.truncated,
                    covered,
                    variant,
                    chosen,
                    rejected,
                    menu_us,
                    succ_us,
                });
            }
            break;
        }
        if !acted && g.perform_action(GameAction::PassPriority).is_err() {
            break;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The one-probe [`accepts`] answers as the two-probe reference did, and
    /// [`may_offer`] never drops a move the engine would take. Every
    /// candidate the generators try (base moves, the bot's casts, each hand
    /// card's seven actions), at every priority stop of whole heuristic
    /// games on cube decks (cycling, foretell, morph, MDFCs) and SOS sealed.
    #[test]
    fn the_cheap_legality_checks_answer_as_the_full_probe() {
        let w = EvalWeights::default();
        let mut states = 0;
        let mut trials = 0;
        let mut accepted = 0;
        let templates: Vec<GameState> = (0..4u64)
            .map(crate::cube::build_cube_state_seeded)
            .chain((0..2u64).map(|s| {
                let build = |k: u64| crate::selfplay::heuristic_sealed_build(&crate::selfplay::sealed_pool(s ^ k), s ^ (k << 4));
                crate::selfplay::sealed_game_template(&build(1), &build(2))
            }))
            .collect();
        for (i, t) in templates.iter().enumerate() {
            let mut g = super::super::action_gap::start_game(t, &w, i as u64);
            let mut bots = [super::super::bot::HeuristicBot::with_weights(w), super::super::bot::HeuristicBot::with_weights(w)];
            let mut fuel = 3000;
            while fuel > 0 && !g.is_game_over() && g.turn_number <= 12 {
                fuel -= 1;
                let seat = g.player_with_priority();
                if g.pending_decision.is_none() {
                    states += 1;
                    let mut cands: Vec<(GameAction, Option<crate::card::CardInstance>)> =
                        base_moves(&g, seat, &w).into_iter().map(|a| (a, None)).collect();
                    cands.extend(super::super::bot::cast_candidates(&g, seat, &w, None).into_iter().map(|(a, _)| (a, None)));
                    for c in g.players[seat].hand.iter() {
                        cands.extend(hand_actions(c.id).into_iter().map(|a| (a, Some(c.clone()))));
                    }
                    for (a, card) in cands {
                        let full = accepts_reference(&g, seat, &a);
                        trials += 1;
                        accepted += full as u32;
                        assert_eq!(accepts(&g, seat, &a), full, "turn {} {:?}: {a:?}", g.turn_number, g.step);
                        if let Some(c) = card {
                            assert!(full <= may_offer(&g, seat, &c, &a), "may_offer dropped a legal {a:?} ({})", c.definition.name);
                        }
                    }
                }
                use super::super::bot::Bot;
                let a = bots[g.pending_decision.as_ref().map_or(seat, |p| p.acting_player())]
                    .next_action(&g, g.pending_decision.as_ref().map_or(seat, |p| p.acting_player()));
                if a.and_then(|a| g.perform_action(a).ok()).is_none() && g.perform_action(GameAction::PassPriority).is_err() {
                    break;
                }
            }
        }
        assert!(states > 300 && accepted > 200, "too little coverage: {states} states, {trials} trials, {accepted} accepted");
    }

    /// The library's top card is offered where a permission covers it: a land
    /// off Courser of Kruphix, an artifact off Mystic Forge. (It read the
    /// bottom card, and never a spell.)
    #[test]
    fn the_playable_library_top_is_on_the_menu() {
        use crate::catalog;
        let w = EvalWeights::default();
        for (permission, top) in [
            (catalog::courser_of_kruphix(), catalog::forest()),
            (catalog::mystic_forge(), catalog::memnite()),
        ] {
            let name = permission.name;
            let mut g = crate::game::two_player_game();
            g.step = TurnStep::PreCombatMain;
            g.priority.player_with_priority = 0;
            let land = top.is_land();
            let top = g.add_card_to_library(0, top);
            for _ in 0..3 {
                g.add_card_to_library(0, catalog::island());
            }
            g.add_card_to_battlefield(0, permission);
            let m = menu(&g, 0, &w).expect("a menu");
            let offered = m.moves.iter().any(|a| match a {
                GameAction::PlayLand(id) => land && *id == top,
                GameAction::CastSpell { card_id, .. } => !land && *card_id == top,
                _ => false,
            });
            assert!(offered, "{name}: {:?}", m.moves);
        }
    }

    /// An animated permanent is on the combat lists like any other creature.
    #[test]
    fn a_crewed_vehicle_is_on_the_combat_menus() {
        use crate::catalog;
        use crate::game::AttackTarget;
        let w = EvalWeights::default();
        let mut g = crate::game::two_player_game();
        g.step = TurnStep::PreCombatMain;
        g.priority.player_with_priority = 0;
        let copter = g.add_card_to_battlefield(0, catalog::smugglers_copter());
        let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
        g.clear_sickness(copter);
        g.perform_action(GameAction::Crew { vehicle: copter, crew_creatures: vec![bear] }).expect("crew");
        crate::game::drain_stack(&mut g);
        assert!(g.computed_is_creature(g.battlefield_find(copter).unwrap()));
        g.step = TurnStep::DeclareAttackers;
        g.priority.player_with_priority = 0;
        let (attacks, _) = attack_declarations(&g, 0, &w);
        let swing = crate::game::Attack { attacker: copter, target: AttackTarget::Player(1) };
        assert!(attacks.contains(&GameAction::DeclareAttackers(vec![swing])), "{attacks:?}");
    }

    #[test]
    fn combinatorics_count_what_they_should() {
        let mut t = false;
        assert_eq!(perms(&[1, 2, 3], 2, &mut t).len(), 6);
        assert_eq!(subsets(&[1, 2, 3, 4], 2, 2, &mut t).len(), 6);
        assert_eq!(subsets(&[1, 2, 3], 0, 3, &mut t).len(), 8);
        assert_eq!(compositions(5, 2, &mut t), vec![vec![1, 4], vec![2, 3], vec![3, 2], vec![4, 1]]);
        assert_eq!(compositions_with_zero(2, 2, &mut t).len(), 3);
        assert!(!t);
    }

    /// [`may_offer`] over every cube card: in hand at a main phase with ten
    /// untapped basics, any of the seven hand actions the full probe takes
    /// is one `may_offer` keeps. The games above only ever cycle; this
    /// reaches plot, morph / disguise, landcycling and MDFC lands, plus a
    /// foretell card and a hand-discard ability from outside the cube.
    #[test]
    fn may_offer_keeps_every_hand_action_any_cube_card_can_take() {
        let mut taken = std::collections::BTreeMap::<String, u32>::new();
        let mut seen = std::collections::HashSet::new();
        // Foretell and a hand-discard ability aren't in the cube.
        let extra: [crate::cube::CardFactory; 2] = [crate::catalog::delayed_blast_fireball, crate::catalog::magma_opus];
        for f in crate::cube::all_cube_cards().into_iter().chain(extra) {
            let def = f();
            if !seen.insert(def.name) {
                continue;
            }
            let mut g = crate::game::two_player_game();
            g.step = TurnStep::PreCombatMain;
            g.priority.player_with_priority = 0;
            for land in [crate::catalog::plains, crate::catalog::island, crate::catalog::swamp, crate::catalog::mountain, crate::catalog::forest] {
                for _ in 0..2 {
                    let id = g.add_card_to_battlefield(0, land());
                    g.clear_sickness(id);
                }
            }
            let id = g.add_card_to_hand(0, def);
            let card = g.players[0].hand.iter().find(|c| c.id == id).cloned().expect("in hand");
            for a in hand_actions(id) {
                if accepts_reference(&g, 0, &a) {
                    *taken.entry(format!("{a:?}").split([' ', '(', '{']).next().unwrap_or("").to_string()).or_default() += 1;
                    assert!(may_offer(&g, 0, &card, &a), "may_offer dropped {}'s legal {a:?}", card.definition.name);
                }
            }
        }
        for v in ["Cycle", "Landcycle", "ActivateDiscardAbility", "Foretell", "Plot", "CastFaceDown", "PlayLandBack"] {
            assert!(taken.get(v).copied().unwrap_or(0) > 0, "no cube card took {v}: {taken:?}");
        }
    }

    /// `RF_NAMED_ONLY`: one move per target and mode, none that leaves them
    /// to the engine. The Regrowth without a target (the engine asks for one
    /// off the battlefield) and the modeless Charm go; a spell with nothing
    /// to name stays.
    #[test]
    fn a_named_list_has_no_open_copies() {
        let mut g = crate::game::two_player_game();
        g.step = TurnStep::PreCombatMain;
        g.priority.player_with_priority = 0;
        for land in [crate::catalog::swamp, crate::catalog::plains, crate::catalog::forest] {
            for _ in 0..3 {
                g.add_card_to_battlefield(0, land());
            }
        }
        g.add_card_to_battlefield(1, crate::catalog::grizzly_bears());
        g.add_card_to_battlefield(1, crate::catalog::serra_angel());
        for def in [crate::catalog::grizzly_bears(), crate::catalog::serra_angel()] {
            g.add_card_to_graveyard(0, def);
        }
        let regrowth = g.add_card_to_hand(0, crate::catalog::regrowth());
        g.players[0].wants_ui = true; // the app's seats are asked
        let charm = g.add_card_to_hand(0, crate::catalog::vigorbloom_charm());
        let elves = g.add_card_to_hand(0, crate::catalog::llanowar_elves());
        let keying = Keying { structural: false, state: true, side: true };
        let list = |fixes: u64| {
            let w = EvalWeights { rating_fixes: fixes, ..EvalWeights::default() };
            menu_with(&g, 0, &w, keying).expect("a menu").moves
        };
        let of = |moves: &[GameAction], id: CardId| -> Vec<(bool, bool)> {
            moves
                .iter()
                .filter(|a| matches!(a, GameAction::CastSpell { card_id, .. } if *card_id == id))
                .filter_map(names)
                .collect()
        };
        let (old, new) = (list(0), list(super::super::bot::RF_NAMED_ONLY));
        assert!(of(&old, regrowth).contains(&(false, false)), "the open Regrowth: {old:?}");
        assert_eq!(of(&new, regrowth), vec![(true, false); 2], "one a card");
        assert!(of(&old, charm).iter().any(|n| !n.1) && of(&new, charm).iter().all(|n| n.1), "{new:?}");
        assert!(!of(&new, charm).is_empty());
        assert_eq!(of(&old, elves), of(&new, elves));
        assert!(new.len() < old.len() && new.contains(&GameAction::PassPriority));
    }

    /// A two-slot spell fans out over its second slot: Burrog Barrage
    /// ("target creature you control … deals damage … to up to one target
    /// creature an opponent controls") reaches the opposing creature only
    /// through `additional_targets`, which the brute force never fills.
    #[test]
    fn a_two_target_bite_fans_out_over_its_second_slot() {
        let mut g = crate::game::two_player_game();
        g.step = TurnStep::PreCombatMain;
        g.priority.player_with_priority = 0;
        for _ in 0..2 {
            let id = g.add_card_to_battlefield(0, crate::catalog::forest());
            g.clear_sickness(id);
        }
        let barrage = g.add_card_to_hand(0, crate::catalog::burrog_barrage());
        let bear = g.add_card_to_battlefield(0, crate::catalog::grizzly_bears());
        let them = g.add_card_to_battlefield(1, crate::catalog::grizzly_bears());
        let m = menu(&g, 0, &EvalWeights::default()).expect("priority");
        let bite = m.moves.iter().any(|a| {
            matches!(a, GameAction::CastSpell { card_id, target: Some(Target::Permanent(t)), additional_targets, .. }
                if *card_id == barrage && *t == bear && additional_targets == &vec![Target::Permanent(them)])
        });
        assert!(bite, "no bite in {:#?}", m.moves);
    }

    /// An opposing planeswalker is an attack target: the brute force only
    /// ever swung at the player, so the client's attacks on Ral Zarek were
    /// off the list (the census's first misses).
    #[test]
    fn attacks_on_a_planeswalker_are_on_the_list() {
        use crate::card::{CardDefinition, CardType, CounterType};
        use crate::game::{Attack, AttackTarget};
        let mut g = crate::game::two_player_game();
        for seat in 0..2 {
            for _ in 0..5 {
                g.add_card_to_library(seat, crate::catalog::island());
            }
        }
        let bear = g.add_card_to_battlefield(0, crate::catalog::grizzly_bears());
        g.clear_sickness(bear);
        let walker = g.add_card_to_battlefield(
            1,
            CardDefinition { name: "Walker", card_types: vec![CardType::Planeswalker], ..Default::default() },
        );
        if let Some(c) = g.battlefield_find_mut(walker) {
            c.add_counters(CounterType::Loyalty, 3);
        }
        while g.step != TurnStep::DeclareAttackers {
            g.perform_action(GameAction::PassPriority).expect("pass");
        }
        let m = menu(&g, 0, &EvalWeights::default()).expect("attack");
        assert_eq!(m.kind, Kind::Attack);
        let at_walker = GameAction::DeclareAttackers(vec![Attack { attacker: bear, target: AttackTarget::Planeswalker(walker) }]);
        let at_player = GameAction::DeclareAttackers(vec![Attack { attacker: bear, target: AttackTarget::Player(1) }]);
        assert!(m.moves.contains(&at_walker) && m.moves.contains(&at_player), "{:#?}", m.moves);
        assert!(m.moves.contains(&GameAction::DeclareAttackers(Vec::new())));
    }

    /// Two same-named attackers: "each blocker takes one" and "both block
    /// the first" read the same by names, so the list kept only one of
    /// them. The structural key tells them apart and still merges the two
    /// ways of pairing interchangeable attackers.
    const STRUCT: Keying = Keying { structural: true, state: false, side: false };

    #[test]
    fn structural_block_keys_keep_which_blockers_share_an_attacker() {
        use crate::card::{CardDefinition, CardType};
        use crate::game::{Attack, AttackTarget};
        let mut g = crate::game::two_player_game();
        for seat in 0..2 {
            for _ in 0..5 {
                g.add_card_to_library(seat, crate::catalog::island());
            }
        }
        let body = |name: &'static str, p: i32, t: i32| CardDefinition {
            name,
            card_types: vec![CardType::Creature],
            power: p,
            toughness: t,
            ..Default::default()
        };
        let warden = g.add_card_to_battlefield(0, body("Warden", 1, 4));
        let guard = g.add_card_to_battlefield(0, body("Guard", 2, 2));
        let r1 = g.add_card_to_battlefield(1, body("Raider", 2, 2));
        let r2 = g.add_card_to_battlefield(1, body("Raider", 2, 2));
        g.active_player_idx = 1;
        g.priority.player_with_priority = 1;
        g.clear_sickness(r1);
        g.clear_sickness(r2);
        while g.step != TurnStep::DeclareAttackers {
            g.perform_action(GameAction::PassPriority).expect("pass");
        }
        g.perform_action(GameAction::DeclareAttackers(vec![
            Attack { attacker: r1, target: AttackTarget::Player(0) },
            Attack { attacker: r2, target: AttackTarget::Player(0) },
        ]))
        .expect("attack");
        while g.step != TurnStep::DeclareBlockers {
            g.perform_action(GameAction::PassPriority).expect("pass");
        }
        let split = GameAction::DeclareBlockers(vec![(warden, r1), (guard, r2)]);
        let crossed = GameAction::DeclareBlockers(vec![(warden, r2), (guard, r1)]);
        let double = GameAction::DeclareBlockers(vec![(warden, r1), (guard, r1)]);
        assert_eq!(key(&g, 0, &split), key(&g, 0, &double), "by names the two are one move");
        assert_ne!(key_with(&g, 0, &split, STRUCT), key_with(&g, 0, &double, STRUCT));
        assert_eq!(key_with(&g, 0, &split, STRUCT), key_with(&g, 0, &crossed, STRUCT), "same-named attackers stay interchangeable");
        let w = EvalWeights::default();
        let has = |m: &Menu, a: &GameAction| m.moves.iter().any(|x| key_with(&g, 0, x, STRUCT) == key_with(&g, 0, a, STRUCT));
        let flat = menu(&g, 0, &w).expect("block");
        let full = menu_with(&g, 0, &w, STRUCT).expect("block");
        assert!(has(&full, &split) && has(&full, &double), "{:#?}", full.moves);
        assert!(!(has(&flat, &split) && has(&flat, &double)), "the name key drops one of them");
        assert!(full.moves.len() > flat.moves.len());
    }

    /// `RF_WIDE_LISTS`: past the cap the list dropped the oldest creatures
    /// from every plan (04.3). With the bit every creature is in one, and
    /// so are the rule's block and "everyone attacks".
    #[test]
    fn a_wide_board_keeps_every_creature_on_the_list() {
        use crate::game::{Attack, AttackTarget};
        let on = EvalWeights { rating_fixes: super::super::bot::RF_WIDE_LISTS, ..EvalWeights::default() };
        let (off, body) = (EvalWeights::default(), |p, t| crate::card::CardDefinition {
            name: ["One", "Two", "Three", "Four", "Five", "Six", "Seven", "Eight", "Nine", "Ten"][(p * 3 + t) as usize % 10],
            card_types: vec![crate::card::CardType::Creature],
            power: p,
            toughness: t,
            ..Default::default()
        });
        // Nine blockers against three attackers.
        let mut g = crate::game::two_player_game();
        g.active_player_idx = 1;
        g.step = TurnStep::DeclareAttackers;
        g.priority.player_with_priority = 1;
        let mine: Vec<CardId> = (0..9).map(|i| g.add_card_to_battlefield(0, body(1 + i % 3, 1 + i / 3))).collect();
        let theirs: Vec<CardId> = (0..3).map(|_| g.add_card_to_battlefield(1, crate::catalog::grizzly_bears())).collect();
        for &c in &theirs {
            g.clear_sickness(c);
        }
        let at = |c: &CardId, target| Attack { attacker: *c, target };
        let swing = theirs.iter().map(|c| at(c, AttackTarget::Player(0))).collect();
        g.perform_action(GameAction::DeclareAttackers(swing)).expect("three Bears attack");
        while g.step != TurnStep::DeclareBlockers {
            g.perform_action(GameAction::PassPriority).expect("on to blocks");
        }
        let blocks = |w: &EvalWeights| -> Vec<Vec<(CardId, CardId)>> {
            let m = menu_with(&g, 0, w, Keying::PLAIN).expect("a block window");
            let of = |a| if let GameAction::DeclareBlockers(v) = a { Some(v) } else { None };
            m.moves.into_iter().filter_map(of).collect()
        };
        let in_a_plan = |plans: &[Vec<(CardId, CardId)>]| {
            mine.iter().filter(|b| plans.iter().any(|v| v.iter().any(|(x, _)| x == *b))).count()
        };
        assert!(in_a_plan(&blocks(&off)) < 9, "the cut list leaves creatures out");
        let wide = blocks(&on);
        assert_eq!(in_a_plan(&wide), 9);
        let GameAction::DeclareBlockers(mut rule) = super::super::bot::heuristic_block_declaration(&g, 0, &on) else {
            panic!("a block")
        };
        rule.sort_unstable();
        let sorted = |v: &Vec<(CardId, CardId)>| {
            let mut v = v.clone();
            v.sort_unstable();
            v
        };
        assert!(wide.iter().any(|v| sorted(v) == rule), "the rule's block is on the list: {rule:?}");
        assert!(wide.iter().any(Vec::is_empty));

        // Seven attackers, the player and a planeswalker to attack.
        let mut g = crate::game::two_player_game();
        g.step = TurnStep::DeclareAttackers;
        g.priority.player_with_priority = 0;
        let mine: Vec<CardId> = (0..7).map(|i| g.add_card_to_battlefield(0, body(1 + i % 3, 1 + i / 3))).collect();
        for &c in &mine {
            g.clear_sickness(c);
        }
        let walker = g.add_card_to_battlefield(1, crate::catalog::jace_beleren());
        let everyone = |w: &EvalWeights, t: AttackTarget| {
            let m = menu_with(&g, 0, w, Keying::PLAIN).expect("an attack window");
            m.moves.iter().any(|a| matches!(a, GameAction::DeclareAttackers(v) if v.len() == 7 && v.iter().all(|x| x.target == t)))
        };
        for target in [AttackTarget::Player(1), AttackTarget::Planeswalker(walker)] {
            assert!(!everyone(&off, target), "cut off the end of the list");
            assert!(everyone(&on, target));
        }
    }

    /// A menace attacker can be blocked by two: the brute force tried each
    /// blocker alone and so never offered blocking it at all.
    #[test]
    fn a_double_block_on_a_menace_attacker_is_on_the_list() {
        use crate::card::{CardDefinition, CardType, Keyword};
        use crate::game::{Attack, AttackTarget};
        let mut g = crate::game::two_player_game();
        for seat in 0..2 {
            for _ in 0..5 {
                g.add_card_to_library(seat, crate::catalog::island());
            }
        }
        let body = |name: &'static str, kw: Vec<Keyword>| CardDefinition {
            name,
            card_types: vec![CardType::Creature],
            power: 2,
            toughness: 2,
            keywords: kw,
            ..Default::default()
        };
        let b1 = g.add_card_to_battlefield(0, body("Guard A", vec![]));
        let b2 = g.add_card_to_battlefield(0, body("Guard B", vec![]));
        let brute = g.add_card_to_battlefield(1, body("Brute", vec![Keyword::Menace]));
        g.active_player_idx = 1;
        g.priority.player_with_priority = 1;
        g.clear_sickness(brute);
        while g.step != TurnStep::DeclareAttackers {
            g.perform_action(GameAction::PassPriority).expect("pass");
        }
        g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker: brute, target: AttackTarget::Player(0) }]))
            .expect("attack");
        while g.step != TurnStep::DeclareBlockers {
            g.perform_action(GameAction::PassPriority).expect("pass");
        }
        let m = menu(&g, 0, &EvalWeights::default()).expect("block");
        assert_eq!(m.kind, Kind::Block);
        let double = key(&g, 0, &GameAction::DeclareBlockers(vec![(b1, brute), (b2, brute)]));
        assert!(m.moves.iter().any(|a| key(&g, 0, a) == double), "{:#?}", m.moves);
        assert!(!m.moves.contains(&GameAction::DeclareBlockers(vec![(b1, brute)])), "a lone block on menace is illegal");
    }

    /// At `Keying::state` a Murder on the grown one of two same-named
    /// Raiders is a different move from one on the plain Raider; identical
    /// twins still merge, and without the flag the key is as before.
    #[test]
    fn state_keys_tell_a_grown_twin_from_a_plain_one() {
        use crate::card::{CardDefinition, CardType, CounterType};
        let mut g = crate::game::two_player_game();
        let body = || CardDefinition {
            name: "Raider",
            card_types: vec![CardType::Creature],
            power: 2,
            toughness: 2,
            ..Default::default()
        };
        let plain = g.add_card_to_battlefield(1, body());
        let twin = g.add_card_to_battlefield(1, body());
        let grown = g.add_card_to_battlefield(1, body());
        g.battlefield_find_mut(grown).unwrap().add_counters(CounterType::PlusOnePlusOne, 3);
        let murder = g.add_card_to_hand(0, crate::catalog::murder());
        let on = |t| GameAction::CastSpell {
            card_id: murder,
            target: Some(Target::Permanent(t)),
            additional_targets: Vec::new(),
            mode: None,
            x_value: None,
        };
        let st = Keying { structural: true, state: true, side: false };
        assert_eq!(key(&g, 0, &on(plain)), key(&g, 0, &on(grown)), "by names the two are one move");
        assert_eq!(key_with(&g, 0, &on(plain), STRUCT), key(&g, 0, &on(plain)));
        assert_ne!(key_with(&g, 0, &on(plain), st), key_with(&g, 0, &on(grown), st));
        assert_eq!(key_with(&g, 0, &on(plain), st), key_with(&g, 0, &on(twin), st), "identical twins merge");
        assert!(key_with(&g, 0, &on(grown), st).contains("Raider[5/5 d0]"), "{}", key_with(&g, 0, &on(grown), st));
    }

    /// At `Keying::side` a Murder on my Raider and one on theirs are two
    /// moves (by name and state they were one, and the list kept whichever
    /// came first); a name with one controller keys as before.
    #[test]
    fn side_keys_tell_my_twin_from_theirs() {
        use crate::card::{CardDefinition, CardType};
        let mut g = crate::game::two_player_game();
        let body = |name| CardDefinition {
            name,
            card_types: vec![CardType::Creature],
            power: 2,
            toughness: 2,
            ..Default::default()
        };
        let mine = g.add_card_to_battlefield(0, body("Raider"));
        let theirs = g.add_card_to_battlefield(1, body("Raider"));
        let lone = g.add_card_to_battlefield(1, body("Ogre"));
        let murder = g.add_card_to_hand(0, crate::catalog::murder());
        let on = |t| GameAction::CastSpell {
            card_id: murder,
            target: Some(Target::Permanent(t)),
            additional_targets: Vec::new(),
            mode: None,
            x_value: None,
        };
        let sk = Keying { structural: true, state: true, side: true };
        assert_eq!(key(&g, 0, &on(mine)), key(&g, 0, &on(theirs)), "by names the two are one move");
        assert_ne!(key_with(&g, 0, &on(mine), sk), key_with(&g, 0, &on(theirs), sk));
        assert!(key_with(&g, 0, &on(theirs), sk).contains("Raider@opp"), "{}", key_with(&g, 0, &on(theirs), sk));
        assert_eq!(key_with(&g, 0, &on(lone), sk), key(&g, 0, &on(lone)), "one controller: no tag");
    }
}
