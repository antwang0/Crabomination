//! Optional diagnostic for CRAB_DUMP_TRACES. Record opportunities before
//! taking the bot's action, using the engine's dry runs on the actual board.
use super::{Pilot, stop_reason};
use crate::card::CardId;
use crate::game::{GameAction, GameState, Target, TurnStep};
use crate::server::{bot, known, mcts::PinnedStreams, posterior};

pub(super) fn record(
    g: &GameState,
    seat: usize,
    action: &GameAction,
    lines: &mut Vec<String>,
    mut branches: Option<&mut Branches>,
) {
    if let Some(b) = branches
        .as_deref_mut()
        .filter(|b| b.land_mode && b.seat == seat)
    {
        if g.active_player_idx == seat
            && g.stack.is_empty()
            && g.pending_decision.is_none()
            && g.player_with_priority() == seat
            && matches!(g.step, TurnStep::PreCombatMain | TurnStep::PostCombatMain)
        {
            let mut lands = Vec::new();
            let mut names = Vec::new();
            // Keep the actual copy when multiple basic lands have the same name.
            for c in g.players[seat]
                .hand
                .iter()
                .filter(|c| c.definition.is_land())
            {
                if !names.contains(&c.definition.name) && g.would_accept(GameAction::PlayLand(c.id))
                {
                    names.push(c.definition.name);
                    lands.push(c.id);
                }
            }
            if lands.len() >= 2 {
                if let GameAction::PlayLand(id) = action {
                    lands.retain(|other| {
                        g.find_card_anywhere(*other).unwrap().definition.name
                            != g.find_card_anywhere(*id).unwrap().definition.name
                    });
                }
                b.roots.push(Root {
                    g: g.clone(),
                    action: action.clone(),
                    index: lines.len(),
                    priority: 0,
                    lands,
                    casts: vec![],
                    activations: vec![],
                });
            }
        }
    }
    // Follow-up experiment at the actual prepared spell decision. Observe
    // separately from the yard probe so its baseline trace stays identical.
    if let Some(b) = branches.as_deref_mut()
        && b.seat == seat
        && let Some(limit) = b.prepare_limit
        && g.players[seat].library.len() <= limit
        && let GameAction::CastPrepareSpell { creature_id, .. } = action
        && g.find_card_anywhere(*creature_id)
            .is_some_and(|c| c.definition.name == "Theorix Metamage")
    {
        b.observe(g, action, lines.len(), true, Vec::new(), Vec::new());
    }
    if g.active_player_idx != seat
        || !matches!(g.step, TurnStep::PreCombatMain | TurnStep::PostCombatMain)
        || !g.stack.is_empty()
        || g.pending_decision.is_some()
        || g.player_with_priority() != seat
        || g.players[seat].graveyard.is_empty()
    {
        return;
    }
    let gy = &g.players[seat].graveyard;
    let template = g.affordance_probe_template();
    let casts = g.castable_graveyard_on(&template, seat);
    let activations = g.activatable_graveyard_on(&template, seat);
    if casts.is_empty() && activations.is_empty() {
        return;
    }
    let (source, target) = match action {
        GameAction::ActivateAbility {
            card_id, target, ..
        }
        | GameAction::CastFlashback {
            card_id, target, ..
        }
        | GameAction::CastEscape {
            card_id, target, ..
        }
        | GameAction::CastRetrace {
            card_id, target, ..
        }
        | GameAction::CastMayhem {
            card_id, target, ..
        }
        | GameAction::CastHarmonize {
            card_id, target, ..
        }
        | GameAction::CastDisturb {
            card_id, target, ..
        } => (Some(*card_id), target.as_ref()),
        _ => (None, None),
    };
    let target_name = gy
        .iter()
        .find(|c| matches!(target, Some(crate::game::Target::Permanent(id)) if *id == c.id))
        .map(|c| c.definition.name);
    let names = |id| gy.iter().find(|c| c.id == id).map(|c| c.definition.name);
    if let Some(b) =
        branches.filter(|b| b.seat == seat && !b.land_mode && b.prepare_limit.is_none())
    {
        let ids: Vec<_> = casts
            .iter()
            .copied()
            .chain(activations.iter().map(|a| a.0))
            .collect();
        if let Some(first) = ids.first()
            && ids.iter().any(|id| names(*id) != names(*first))
        {
            b.observe(
                g,
                action,
                lines.len(),
                source.is_some_and(|id| ids.contains(&id)),
                casts.clone(),
                activations.clone(),
            );
        }
    }
    let row = serde_json::json!({
        "turn": g.turn_number, "seat": seat,
        "post": g.step == TurnStep::PostCombatMain,
        "pass": matches!(action, GameAction::PassPriority),
        "casts": casts.into_iter().filter_map(names).collect::<Vec<_>>(),
        "activations": activations.into_iter().filter_map(|(id, _)| names(id)).collect::<Vec<_>>(),
        "chosen": source.and_then(names), "target": target_name,
        "yard": gy.iter().map(|c| c.definition.name).collect::<Vec<_>>(),
    });
    lines.push(format!("# gy {row}"));
}

/// Only active for a paired trace with CRAB_GY_BRANCHES set. Save positions
/// until the game's over so the experiment cannot affect the recorded moves.
pub(super) struct Branches {
    seat: usize,
    seed: u64,
    samples: usize,
    roots: Vec<Root>,
    prepare_limit: Option<usize>,
    land_mode: bool,
    features: bool,
}

struct Root {
    g: GameState,
    action: GameAction,
    index: usize,
    priority: u8,
    lands: Vec<CardId>,
    casts: Vec<CardId>,
    activations: Vec<(CardId, usize)>,
}

impl Branches {
    pub(super) fn new(seat: Option<usize>, seed: Option<u64>) -> Option<Self> {
        let samples = std::env::var("CRAB_GY_BRANCHES")
            .ok()?
            .parse::<usize>()
            .expect("CRAB_GY_BRANCHES needs a rollout count");
        if samples == 0 {
            return None;
        }
        let land_mode = std::env::var_os("CRAB_LAND_AUDIT").is_some();
        assert!(!land_mode || std::env::var_os("CRAB_GY_THEORIX_MAX").is_none());
        Some(Self {
            land_mode,
            features: land_mode || std::env::var_os("CRAB_DECISION_FEATURES").is_some(),
            seat: seat?,
            seed: seed?,
            samples,
            roots: Vec::new(),
            prepare_limit: std::env::var("CRAB_GY_THEORIX_MAX")
                .ok()
                .map(|s| s.parse().expect("CRAB_GY_THEORIX_MAX needs a library size")),
        })
    }

    fn observe(
        &mut self,
        g: &GameState,
        action: &GameAction,
        index: usize,
        chosen: bool,
        casts: Vec<CardId>,
        activations: Vec<(CardId, usize)>,
    ) {
        // Prefer the first actual graveyard play, then the first non-land move.
        let priority = if chosen {
            2
        } else {
            u8::from(!matches!(action, GameAction::PlayLand(_)))
        };
        if let Some(last) = self
            .roots
            .last()
            .filter(|r| r.g.turn_number == g.turn_number)
        {
            if last.priority >= priority {
                return;
            }
            self.roots.pop();
        }
        self.roots.push(Root {
            g: g.clone(),
            action: action.clone(),
            index,
            priority,
            lands: vec![],
            casts,
            activations,
        });
    }

    pub(super) fn finish(self, pilots: [Pilot; 2], lines: &mut Vec<String>) {
        let sampler = match std::env::var("CRAB_BRANCH_HIDDEN").as_deref() {
            Err(_) | Ok("list") => None,
            Ok("posterior") => Some(posterior::Sampler::Posterior),
            Ok("evidence") => Some(posterior::Sampler::Evidence),
            _ => panic!("CRAB_BRANCH_HIDDEN expects list, posterior or evidence"),
        };
        for root in self.roots {
            let arms = root.arms(self.seat);
            let mut outcomes = vec![String::new(); arms.len()];
            for k in 0..self.samples {
                let seed = self.seed
                    ^ if self.land_mode {
                        (root.index as u64).wrapping_mul(0x9E3779B97F4A7C15)
                    } else if self.prepare_limit.is_some() {
                        0x5250_4C59
                    } else {
                        0
                    }
                    ^ ((root.g.turn_number as u64) << 32)
                    ^ (k as u64).wrapping_mul(0xD1342543DE82EF95);
                let mut dealt = root.g.clone();
                if let Some(sampler) = sampler {
                    sampler.redeal(
                        &mut dealt,
                        self.seat,
                        seed,
                        posterior::universe(crate::table_selfplay::Mode::SealedFra),
                    );
                } else {
                    let pinned = known::pin(&mut dealt, self.seat);
                    bot::determinize_hidden(&mut dealt, self.seat, seed);
                    known::unpin(&mut dealt, self.seat, pinned);
                }
                dealt.rng.reseed(seed ^ 0xB102_F12A);
                for (a, scores) in arms.iter().zip(&mut outcomes) {
                    let _streams = PinnedStreams::install(seed);
                    scores.push(a.play(dealt.clone(), self.seat, pilots));
                }
            }
            let mut rows: Vec<_> = arms.iter().zip(outcomes).map(|(a, o)| serde_json::json!({
                "action": super::named_ids(&root.g, &format!("{:?}", a.action)),
                "cost": a.exile.map(|id| root.g.find_card_anywhere(id).unwrap().definition.name),
                "results": o,
            })).collect();
            let state = if self.features {
                use crate::server::decision;
                for (row, arm) in rows.iter_mut().zip(&arms) {
                    row["features"] =
                        decision::action_features(&root.g, self.seat, &arm.action, arm.exile);
                }
                decision::position(&root.g, self.seat)
            } else {
                serde_json::Value::Null
            };
            let row = serde_json::json!({"state":state,"turn":root.g.turn_number, "seat":self.seat, "index":root.index, "library":root.g.players[self.seat].library.len(), "arms":rows});
            lines.push(format!("# branches {row}"));
        }
    }
}

pub(super) struct Arm {
    pub(super) action: GameAction,
    pub(super) exile: Option<CardId>,
}

impl Root {
    fn arms(&self, seat: usize) -> Vec<Arm> {
        let g = &self.g;
        let mut arms = vec![Arm {
            action: self.action.clone(),
            exile: None,
        }];
        let mut add = |action: GameAction, exile: Option<CardId>| {
            if (action != self.action || exile.is_some()) && g.would_accept(action.clone()) {
                arms.push(Arm { action, exile });
            }
        };
        if !self.lands.is_empty() {
            for &id in &self.lands {
                add(GameAction::PlayLand(id), None);
            }
            return arms;
        }
        add(GameAction::PassPriority, None);
        // The FRA test lists have only untargeted and single-target abilities.
        let targets = |id, eff: &crate::effect::Effect| -> Vec<Option<Target>> {
            if eff.requires_target() {
                g.enumerate_legal_targets_with_source(eff, seat, Some(id))
                    .into_iter()
                    .map(Some)
                    .collect()
            } else {
                vec![None]
            }
        };
        let yard = &g.players[seat].graveyard;
        for &id in &self.casts {
            let def = &g.find_card_anywhere(id).unwrap().definition;
            if def.has_flashback().is_none() {
                continue;
            }
            for target in targets(id, &def.effect) {
                add(
                    GameAction::CastFlashback {
                        card_id: id,
                        target,
                        additional_targets: vec![],
                        mode: None,
                        x_value: None,
                    },
                    None,
                );
            }
        }
        for &(id, i) in &self.activations {
            let def = &g.find_card_anywhere(id).unwrap().definition;
            let Some(ab) = def.activated_abilities.get(i) else {
                continue;
            };
            for target in targets(id, &ab.effect) {
                let action = GameAction::ActivateAbility {
                    card_id: id,
                    ability_index: i,
                    target,
                    additional_targets: vec![],
                    mode: None,
                    x_value: None,
                };
                add(action.clone(), None);
                // Gallia: the normal action includes the automatic cost pick.
                // Branch only on other legal payments for the same activation.
                if let Some((filter, 1)) = &ab.exile_other_filter {
                    let candidates: Vec<_> = yard
                        .iter()
                        .filter(|c| c.id != id && g.evaluate_requirement_on_card(filter, c, seat))
                        .map(|c| c.id)
                        .collect();
                    let auto = g.auto_pick_lowest_cmc_gy(seat, &candidates, 1);
                    for other in candidates {
                        if !auto.contains(&other) {
                            add(action.clone(), Some(other));
                        }
                    }
                }
            }
        }
        arms
    }
}

impl Arm {
    fn play(&self, mut g: GameState, seat: usize, pilots: [Pilot; 2]) -> char {
        if let Some(id) = self.exile {
            // Same payment scratch used by ResumeContext::ActivateAbilityChoice.
            g.scratch.pending_ability_exile_other = Some(vec![id]);
        }
        if g.perform_action(self.action.clone()).is_err()
            || self
                .exile
                .is_some_and(|id| g.players[seat].graveyard.iter().any(|c| c.id == id))
        {
            return 'X';
        }
        let mut bots = pilots.map(Pilot::build);
        let (mut actions, mut stale) = (1, 0);
        while stop_reason(&g, actions, 50_000, stale).is_none() {
            let before = actions;
            for (s, bot) in bots.iter_mut().enumerate() {
                let Some(step) = bot.next_action_settled(&g, s) else {
                    continue;
                };
                if let Some(next) = step.settled {
                    g = *next;
                } else if g.perform_action(step.action).is_err() {
                    continue;
                }
                actions += 1;
                if g.is_game_over() {
                    break;
                }
            }
            stale = if actions == before { stale + 1 } else { 0 };
        }
        match g.game_over {
            Some(Some(winner)) if winner == seat => 'W',
            Some(Some(_)) => 'L',
            Some(None) => 'D',
            None => 'X',
        }
    }
}

/// Same legal menu as the replay, restricted to the decision types sampled
/// for the challenger. Leave unrelated hand plays and priority windows alone.
pub(super) fn menu(
    g: &GameState,
    seat: usize,
    action: &GameAction,
    mana: bool,
    yard: bool,
) -> Option<Vec<Arm>> {
    if let GameAction::CastPrepareSpell { creature_id, .. } = action {
        if yard
            && g.players[seat].library.len() <= 8
            && g.battlefield_find(*creature_id)
                .is_some_and(|c| c.definition.name == "Theorix Metamage")
            && g.would_accept(GameAction::PassPriority)
        {
            return Some(vec![
                Arm {
                    action: action.clone(),
                    exile: None,
                },
                Arm {
                    action: GameAction::PassPriority,
                    exile: None,
                },
            ]);
        }
        return None;
    }
    if g.active_player_idx != seat
        || !matches!(g.step, TurnStep::PreCombatMain | TurnStep::PostCombatMain)
        || !g.stack.is_empty()
        || g.pending_decision.is_some()
        || g.player_with_priority() != seat
    {
        return None;
    }
    if let GameAction::PlayLand(id) = action {
        if !mana {
            return None;
        }
        let mut names = vec![
            g.players[seat]
                .hand
                .iter()
                .find(|c| c.id == *id)?
                .definition
                .name,
        ];
        let mut arms = vec![Arm {
            action: action.clone(),
            exile: None,
        }];
        for c in &g.players[seat].hand {
            if c.definition.is_land()
                && !names.contains(&c.definition.name)
                && g.would_accept(GameAction::PlayLand(c.id))
            {
                names.push(c.definition.name);
                arms.push(Arm {
                    action: GameAction::PlayLand(c.id),
                    exile: None,
                });
            }
        }
        return (arms.len() > 1).then_some(arms);
    }
    if !yard || g.players[seat].graveyard.len() < 2 {
        return None;
    }
    match action {
        GameAction::PassPriority => {}
        GameAction::ActivateAbility { card_id, .. } | GameAction::CastFlashback { card_id, .. }
            if g.players[seat].graveyard.iter().any(|c| c.id == *card_id) => {}
        _ => return None,
    }
    let template = g.affordance_probe_template();
    let casts = g.castable_graveyard_on(&template, seat);
    let activations = g.activatable_graveyard_on(&template, seat);
    let mut names = casts
        .iter()
        .chain(activations.iter().map(|a| &a.0))
        .filter_map(|id| g.find_card_anywhere(*id).map(|c| c.definition.name));
    let first = names.next()?;
    if !names.any(|n| n != first) {
        return None;
    }
    let arms = Root {
        g: g.clone(),
        action: action.clone(),
        index: 0,
        priority: 0,
        lands: vec![],
        casts,
        activations,
    }
    .arms(seat);
    (arms.len() > 1).then_some(arms)
}
