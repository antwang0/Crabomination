//! A sacrifice that only renews its own fodder is not a value play.

use crate::card::CardId;
use crate::effect::{ActivatedAbility, Effect};
use crate::game::GameState;

/// The names of the tokens `e` creates, one level through `Seq`.
fn created_token_names(e: &Effect, out: &mut Vec<String>) {
    match e {
        Effect::CreateToken { definition, .. } | Effect::CreateTokenAttacking { definition, .. } => {
            out.push(definition.name.clone())
        }
        Effect::Seq(steps) => steps.iter().for_each(|s| created_token_names(s, out)),
        Effect::Investigate { body } => created_token_names(body, out),
        _ => {}
    }
}

/// True when activating `ab` on `source` would sacrifice nothing but tokens of
/// a kind the ability itself makes — Tooth and Claw feeding on its own
/// Carnivores, which under a token doubler is a net-zero exchange the
/// evaluator can score above passing forever (3,936 activations in one turn,
/// pod seed 10530 game 241). The fodder is the engine's own auto-pick.
pub(super) fn renews_its_own_fodder(state: &GameState, seat: usize, source: CardId, ab: &ActivatedAbility) -> bool {
    let Some((filter, count)) = ab.sac_other_filter.as_ref() else { return false };
    let mut names = Vec::new();
    created_token_names(&ab.effect, &mut names);
    if names.is_empty() {
        return false;
    }
    let candidates: Vec<CardId> = state
        .battlefield
        .iter()
        .filter(|c| c.id != source && c.controller == seat && state.evaluate_requirement_on_card(filter, c, seat))
        .map(|c| c.id)
        .collect();
    let picks = state.auto_pick_lowest_power(&candidates, *count as usize);
    !picks.is_empty()
        && picks.iter().all(|id| {
            state.battlefield_find(*id).is_some_and(|c| c.is_token && names.iter().any(|n| n == c.definition.name))
        })
}

/// Whether `e` draws its controller a card, through `Seq` and the
/// sacrificed-object wrapper a sacrifice-cost ability resolves inside.
fn draws_you_a_card(e: &Effect) -> bool {
    match e {
        Effect::Draw { who: crate::effect::Selector::You, .. } => true,
        Effect::Seq(steps) => steps.iter().any(draws_you_a_card),
        Effect::WithSacrificedPt { body, .. } => draws_you_a_card(body),
        _ => false,
    }
}

/// True when a sacrifice-cost ability draws `seat` a card while its library is
/// empty. That draw is either a loss (CR 704.5b) or a replacement, and the
/// replacement is where it loops: Trazyn the Infinite borrowing Commander's
/// Sphere's "sacrifice this: draw a card" beside Out of the Tombs (draw from
/// an empty library → return a creature card) sacrificed and returned Trazyn
/// 5,736 times in one six-seat pod (seed 10541, game 7).
pub(super) fn sacrifices_to_draw_from_empty_library(state: &GameState, seat: usize, ab: &ActivatedAbility) -> bool {
    state.players[seat].library.is_empty() && draws_you_a_card(&ab.effect)
}

/// Whether `e` makes a token copy of something, through `Seq` and `If`.
pub(super) fn makes_token_copy(e: &Effect) -> bool {
    match e {
        Effect::CreateTokenCopyOf { .. } => true,
        Effect::ChooseOneAmong { chosen, .. } => makes_token_copy(chosen),
        Effect::Seq(steps) => steps.iter().any(makes_token_copy),
        Effect::If { then, else_, .. } => makes_token_copy(then) || makes_token_copy(else_),
        // Lucy MacLean's "target player other than its controller creates a copy".
        Effect::ApplyToTargets { effect, .. } => makes_token_copy(effect),
        _ => false,
    }
}

/// True when `body` copies its slot-0 target or the trigger's subject (Cadric,
/// Soul Kindler under Harmonic Prodigy copying Mondrak twice: 2 then 8, and a
/// populate past 2^10 — pod 31153 / 7 / 76), that object is a token doubler or
/// tripler, and the copies would take its controller to
/// [`TOKEN_DOUBLER_CEILING`](crate::recommend::TOKEN_DOUBLER_CEILING) doublings
/// (CR 614.13): every later mint is then board-bound. The resolving-offer twin
/// of the pod loop's activation gate — Calix, Guided by Fate copying Doubling
/// Season each combat made 980 of them (8 seats, `--pod-decks
/// 734,1810,4922,1825,5120,617,391,5 --seed 29771 --first 422`). The engine's
/// own test, so a copy of a creature tripler is tripled: Cadric's paid copy
/// of Ojer Taq under Mondrak read 2 copies for 6 (4 seats 32194 game 1444).
pub(super) fn token_copy_of_runaway_doubler(state: &GameState, body: &Effect) -> bool {
    every_copy(state, body, runaway_doubler)
}

fn runaway_doubler(state: &GameState, controller: usize, id: CardId) -> bool {
    state.battlefield.find_by_id(id).is_some_and(|c| GameState::token_multiplier_weight(c) > 0)
        && state.token_copy_is_runaway_doubler(controller, id)
}

/// `runs_away` holds for whatever `body` could copy: the one permanent it
/// names, or all it leaves to a choice as it resolves
/// ([`trim_runaway_copy_choice`] keeps that choice off the others).
fn every_copy(state: &GameState, body: &Effect, runs_away: fn(&GameState, usize, CardId) -> bool) -> bool {
    copied_objects(state, body)
        .is_some_and(|(controller, ids)| !ids.is_empty() && ids.iter().all(|id| runs_away(state, controller, *id)))
}

/// What `e` copies when it asks for the original as it resolves (CR 608.2d):
/// Calix, Guided by Fate's "a nonlegendary enchantment you control".
fn copy_choice(e: &Effect) -> Option<&crate::effect::Selector> {
    use crate::effect::Selector;
    let (what, chosen) = match e {
        Effect::ChooseOneAmong { what, chosen, .. } => (what, chosen),
        Effect::Seq(steps) => return steps.iter().find_map(copy_choice),
        _ => return None,
    };
    chosen
        .any_nested(&|e| {
            matches!(
                e,
                Effect::CreateTokenCopyOf { source: Selector::SeparatedPile { chosen: true }, .. }
                    | Effect::CreateTokenCopiesHasteSac { source: Selector::SeparatedPile { chosen: true }, .. }
            )
        })
        .then_some(what)
}

/// The pick of such a copy drops the permanents whose copies run away while
/// another remains; the offer itself is declined when none does.
pub(super) fn trim_runaway_copy_choice(
    state: &GameState,
    seat: usize,
    source: CardId,
    candidates: &[(CardId, String)],
) -> Option<Vec<(CardId, String)>> {
    let def = super::bot::optional_trigger_def(state, source)?;
    let chooses = |e: &Effect| e.any_nested(&|e| copy_choice(e).is_some());
    if !chooses(&def.effect) && !def.triggered_abilities.iter().any(|t| chooses(&t.effect)) {
        return None;
    }
    let runs_away = |id| {
        runaway_doubler(state, seat, id) || runaway_minter(state, seat, id) || crowded_entry_listener(state, seat, id)
    };
    let keep: Vec<_> = candidates.iter().filter(|(id, _)| !runs_away(*id)).cloned().collect();
    (!keep.is_empty() && keep.len() < candidates.len()).then_some(keep)
}

/// The controller of the pending trigger and the permanents `body` could copy:
/// its slot-0 target, the trigger's subject (Cadric, Soul Kindler copying an
/// entering Mondrak; Ondu Spiritdancer copying an entering enchantment), or
/// those it chooses among as it resolves.
fn copied_objects(state: &GameState, body: &Effect) -> Option<(usize, Vec<CardId>)> {
    use crate::effect::Selector;
    use crate::game::effects::EntityRef;
    use crate::game::types::{ResumeContext, Target};
    #[derive(PartialEq)]
    enum Copies {
        SlotZero,
        TriggerSubject,
        // The permanent the source is attached to: Springheart Nantuko
        // bestowed on Bard, King of Dale copied it to eighteen doublers
        // (5 seats 32191 game 635).
        Host,
    }
    fn copied(e: &Effect) -> Option<Copies> {
        match e {
            Effect::CreateTokenCopyOf { source, .. } | Effect::CreateTokenCopiesHasteSac { source, .. } => match source {
                Selector::Target(0) | Selector::TargetFiltered { slot: 0, .. } => Some(Copies::SlotZero),
                Selector::TriggerSource => Some(Copies::TriggerSubject),
                Selector::AttachedTo(s) if matches!(**s, Selector::This) => Some(Copies::Host),
                _ => None,
            },
            Effect::Seq(steps) => steps.iter().find_map(copied),
            _ => None,
        }
    }
    let ResumeContext::Trigger { source, controller, target, trigger_source_ent, .. } =
        &state.pending_decision.as_ref()?.resume
    else {
        return None;
    };
    if let Some(what) = copy_choice(body) {
        let ctx = crate::game::effects::EffectContext::for_trigger(*source, *controller, target.clone(), 0);
        let ids = state.resolve_selector(what, &ctx).into_iter().filter_map(|e| e.as_card_id()).collect();
        return Some((*controller, ids));
    }
    let id = match (copied(body)?, target, trigger_source_ent) {
        (Copies::SlotZero, Some(Target::Permanent(id)), _) => *id,
        (Copies::TriggerSubject, _, Some(EntityRef::Permanent(id))) => *id,
        (Copies::Host, _, _) => state.battlefield.find_by_id(*source)?.attached_to?,
        _ => return None,
    };
    Some((*controller, vec![id]))
}

/// True when `body`'s token copies of a permanent whose triggers mint would,
/// with those triggers' own doublers (CR 614.13), mint a quarter of
/// [`BOARD_GATE`](crate::recommend::BOARD_GATE) a round: an "each opponent's"
/// trigger fires once per living opponent. Ondu Spiritdancer copying Smothering
/// Tithe under three Doubling Seasons made eight Tithes, 64 Treasures a draw
/// and a 945-Treasure board cap (7 seats 32139 game 246, `--a dflt`).
pub(super) fn token_copy_of_runaway_minter(state: &GameState, body: &Effect) -> bool {
    every_copy(state, body, runaway_minter)
}

fn runaway_minter(state: &GameState, controller: usize, id: CardId) -> bool {
    use crate::card::EventScope;
    use crate::game::effects::EffectContext;
    let Some(c) = state.battlefield.find_by_id(id) else { return false };
    let opponents = state.opponents_of(controller).len() as i64;
    let per_round: i64 = c
        .definition
        .triggered_abilities
        .iter()
        .map(|t| {
            let mut ctx = EffectContext::for_trigger(id, controller, None, 0);
            ctx.source = Some(id);
            let fires = if t.event.scope == EventScope::OpponentControl { opponents } else { 1 };
            state.effect_token_estimate(&t.effect, &ctx).saturating_mul(fires)
        })
        .fold(0i64, i64::saturating_add);
    if per_round == 0 {
        return false;
    }
    let copies = i64::from(state.scaled_token_count(controller, 1, state.computed_is_creature(c)));
    copies.saturating_mul(per_round) >= (crate::recommend::BOARD_GATE / 4) as i64
}

/// True when `body` token-copies a permanent that hears its controller's
/// entries (CR 603.6a) and [`SELF_COPY_CAP`] permanents of that name are already
/// out: each further copy adds a trigger to every later entry. Springheart
/// Nantuko bestowed on Kodama of the East Tree paid "copy the host" on each
/// landfall — 14 Kodamas over 718 Scute Swarms, 6,703 Kodama asks and an action
/// cap (8 seats 32271 game 926). Commander games only (the frozen duel pools).
pub(super) fn token_copy_of_crowded_entry_listener(state: &GameState, body: &Effect) -> bool {
    every_copy(state, body, crowded_entry_listener)
}

fn crowded_entry_listener(state: &GameState, controller: usize, id: CardId) -> bool {
    if !state.commander_game() {
        return false;
    }
    let Some(c) = state.battlefield.find_by_id(id) else { return false };
    GameState::entry_listeners_on(c, controller, controller) > 0
        && state.battlefield.iter().filter(|o| o.definition.name == c.definition.name).count() >= SELF_COPY_CAP
}

/// How many same-named permanents a token copier may reach before the bot
/// stops copying: past it, the copier is copying itself.
const SELF_COPY_CAP: usize = 4;

/// True when `body` makes a token copy and the battlefield already holds
/// [`SELF_COPY_CAP`] permanents named like `source`, whoever controls them.
/// Ondu Spiritdancer under Secret Arcade is an enchantment, so each token copy
/// of it copies itself on its own "once each turn": 65 Ondus by the
/// optional-loop cap, and every enchantment after that triggered each of them
/// (seed 1515035 game 38, an action cap with 1,649 items on the stack). Lucy
/// MacLean hands the copy to *another* player, whose Lucy copies back: counted
/// per controller, the guard never tripped (147 Lucies, 3,737 stacked
/// triggers; 2-seat pod seed 30200 game 538).
pub(super) fn copier_has_copied_itself(state: &GameState, source: CardId, body: &Effect) -> bool {
    let Some(src) = state.battlefield.find_by_id(source) else { return false };
    makes_token_copy(body)
        && state.battlefield.iter().filter(|c| c.definition.name == src.definition.name).count() >= SELF_COPY_CAP
}

/// True when `seat`'s board is already overkill: at least
/// [`SATURATED_CREATURES`] creatures whose total power is three times the
/// life every live opponent has left. Another token then changes nothing but
/// the board size, and a sink that nets its own resource back loops until
/// the pod's board cap — Whirler Virtuoso under Decoction Module,
/// Panharmonicon and Stridehangar Automaton (3 energy in, 4 back) made 980
/// Thopters in one game (seat 138 pod, seed 138 game 561).
pub(super) fn board_is_saturated(state: &GameState, seat: usize) -> bool {
    let mut count = 0usize;
    let mut power = 0i64;
    for c in state.battlefield.iter().filter(|c| c.controller == seat) {
        if let Some(cp) = state.computed_permanent(c.id).filter(|cp| cp.card_types().contains(&crate::card::CardType::Creature)) {
            count += 1;
            power += i64::from(cp.power.max(0));
        }
    }
    if count < SATURATED_CREATURES {
        return false;
    }
    let life: i64 = state.opponents_of(seat).iter().map(|&o| i64::from(state.players[o].life.max(0))).sum();
    power >= 3 * life
}

/// True when `seat` already controls [`CLUTTERED_PERMANENTS`] permanents. A
/// sacrifice outlet whose value is paid back by triggers — Woe Strider
/// feeding Squirrels to Eloise, Nephalia Sleuth under Chatterfang, a Clue and
/// a new Squirrel per scry — scores above passing every time and loops until
/// the pod's board cap (968 Clues, decks 73-78, seed 20073 game 184). Past
/// this many permanents one more trade changes nothing but the board size.
pub(super) fn board_is_cluttered(state: &GameState, seat: usize) -> bool {
    state.battlefield.iter().filter(|c| c.controller == seat).count() >= CLUTTERED_PERMANENTS
}

/// The permanent count at which [`board_is_cluttered`] fires — far past any
/// duel board, so the 2-player pool never reaches it.
const CLUTTERED_PERMANENTS: usize = 150;

/// The creature count below which [`board_is_saturated`] never fires — far
/// past any duel board, so the 2-player pool never reaches it.
const SATURATED_CREATURES: usize = 60;

#[cfg(test)]
mod tests {
    use crate::catalog;
    use crate::game::types::{GameAction, TurnStep};
    use crate::game::*;
    use crate::server::bot::{EvalWeights, pick_sacrifice_value, pick_token_maker};

    /// Tooth and Claw under Primal Vigor: two Carnivores in, two out — the
    /// pod ran it 3,936 times in one turn (seed 10530, game 241). Bears are
    /// fodder worth trading; the Carnivores it made are not.
    #[test]
    fn a_sacrifice_that_only_renews_its_fodder_is_not_taken() {
        let mut g = multi_player_game(4);
        let me = 1;
        g.add_card_to_battlefield(me, catalog::tooth_and_claw());
        g.add_card_to_battlefield(me, catalog::primal_vigor());
        for _ in 0..2 {
            let id = g.add_card_to_battlefield(me, catalog::grizzly_bears());
            g.clear_sickness(id);
        }
        let tac = g.battlefield.iter().find(|c| c.definition.name == "Tooth and Claw").unwrap().id;
        let ab = g.battlefield_find(tac).unwrap().definition.activated_abilities[0].clone();
        assert!(!super::renews_its_own_fodder(&g, me, tac, &ab), "Bears are not Carnivores");
        g.active_player_idx = me;
        g.step = TurnStep::PreCombatMain;
        g.priority.player_with_priority = me;
        g.perform_action(GameAction::ActivateAbility {
            card_id: tac,
            ability_index: 0,
            target: None,
            additional_targets: vec![],
            x_value: None,
            mode: None,
        })
        .expect("activate");
        drain_stack(&mut g);
        assert!(super::renews_its_own_fodder(&g, me, tac, &ab), "two Carnivores for two Carnivores");
        g.step = TurnStep::PostCombatMain;
        for w in [EvalWeights::default(), EvalWeights::baseline()] {
            assert!(pick_sacrifice_value(&g, me, &w).is_none());
            assert!(pick_token_maker(&g, me, &w).is_none());
        }
    }

    /// CR 704.5b — a "sacrifice this: draw a card" ability with an empty
    /// library is a loss or a replacement loop (Trazyn + Commander's Sphere +
    /// Out of the Tombs: 5,736 activations, six-seat pod seed 10541 game 7),
    /// never a value play; with cards left it is judged as before.
    #[test]
    fn a_sacrifice_to_draw_from_an_empty_library_is_not_taken() {
        let mut g = multi_player_game(4);
        let me = 1;
        let sphere = g.add_card_to_battlefield(me, catalog::commanders_sphere());
        let ab = g.battlefield_find(sphere).unwrap().definition.activated_abilities.iter().find(|a| a.sac_cost).unwrap().clone();
        g.players[me].library.clear();
        assert!(super::sacrifices_to_draw_from_empty_library(&g, me, &ab));
        g.active_player_idx = me;
        g.step = TurnStep::PostCombatMain;
        g.priority.player_with_priority = me;
        for w in [EvalWeights::default(), EvalWeights::baseline()] {
            assert!(pick_sacrifice_value(&g, me, &w).is_none());
        }
        g.add_card_to_library(me, catalog::forest());
        assert!(!super::sacrifices_to_draw_from_empty_library(&g, me, &ab), "a card left to draw");
    }

    /// Sixty Bears against two opponents at 20 life: 120 power is three
    /// times 40, so the token sink stops (the 980-Thopter pod game, seed 138
    /// game 561); at 59 creatures it does not.
    #[test]
    fn an_overkill_board_stops_minting_tokens() {
        let mut g = multi_player_game(3);
        let me = 0;
        for player in g.players.iter_mut().take(3).skip(1) {
            player.life = 20;
        }
        for _ in 0..59 {
            g.add_card_to_battlefield(me, catalog::grizzly_bears());
        }
        assert!(!super::board_is_saturated(&g, me), "59 creatures");
        g.add_card_to_battlefield(me, catalog::grizzly_bears());
        assert!(super::board_is_saturated(&g, me));
        g.players[1].life = 21;
        assert!(!super::board_is_saturated(&g, me), "120 power < 3 x 41");
    }

    /// Woe Strider beside Eloise, Nephalia Sleuth and Chatterfang: every
    /// token it eats pays a Clue and a Squirrel back, so the trade scores above
    /// passing forever — 968 Clues at the pod's board cap (decks 73-78,
    /// seed 20073 game 184). At 150 permanents the outlet is left alone.
    #[test]
    fn a_cluttered_board_stops_feeding_a_sacrifice_outlet() {
        let mut g = multi_player_game(4);
        let me = 1;
        let ws = g.add_card_to_battlefield(me, catalog::woe_strider());
        g.add_card_to_battlefield(me, catalog::eloise_nephalia_sleuth());
        g.add_card_to_battlefield(me, catalog::chatterfang_squirrel_general());
        for _ in 0..3 {
            g.add_token_to_battlefield(me, &crabomination_base::tokens::eldrazi_spawn_token());
        }
        g.clear_sickness(ws);
        g.active_player_idx = me;
        g.step = TurnStep::PostCombatMain;
        g.priority.player_with_priority = me;
        let w = EvalWeights::default();
        let open = pick_sacrifice_value(&g, me, &w);
        assert!(
            matches!(open, Some(GameAction::ActivateAbility { card_id, .. }) if card_id == ws),
            "an ordinary board takes the Clue: {open:?}"
        );
        while g.battlefield.iter().filter(|c| c.controller == me).count() < 150 {
            g.add_card_to_battlefield(me, catalog::forest());
        }
        assert!(super::board_is_cluttered(&g, me));
        assert!(pick_sacrifice_value(&g, me, &w).is_none(), "150 permanents: enough");
    }

    /// Whirler Virtuoso's energy Thopters stop at 150 permanents even while
    /// their power is short of three times the table's life: Legion
    /// Loyalty's myriad tripled ~300 of them to the board cap (seed 21139,
    /// game 100).
    #[test]
    fn a_cluttered_board_stops_minting_energy_tokens() {
        use crate::server::bot::pick_energy_payoff;
        let mut g = multi_player_game(4);
        let me = 1;
        g.add_card_to_battlefield(me, catalog::whirler_virtuoso());
        g.players[me].energy = 9;
        g.active_player_idx = me;
        g.step = TurnStep::PostCombatMain;
        g.priority.player_with_priority = me;
        assert!(pick_energy_payoff(&g, me).is_some(), "an ordinary board makes a Thopter");
        while !super::board_is_cluttered(&g, me) {
            g.add_card_to_battlefield(me, catalog::forest());
        }
        assert!(!super::board_is_saturated(&g, me), "no creature army, so not saturated");
        assert!(pick_energy_payoff(&g, me).is_none(), "150 permanents: enough");
    }

    /// A "you may create a token" trigger is declined on an overkill board:
    /// Flourishing Defenses took every Elf Warrior it was offered under
    /// Everlasting Torment until the pod's board cap (seed 17302, game 37).
    #[test]
    fn an_overkill_board_declines_optional_tokens() {
        use crate::server::bot::optional_trigger_beneficial;
        let mut g = multi_player_game(3);
        let me = 0;
        let fd = g.add_card_to_battlefield(me, catalog::flourishing_defenses());
        let ask = "Create an Elf Warrior?";
        assert!(optional_trigger_beneficial(&g, fd, ask), "an ordinary board takes the Elves");
        for _ in 0..60 {
            g.add_card_to_battlefield(me, catalog::grizzly_bears());
        }
        assert!(!optional_trigger_beneficial(&g, fd, ask), "sixty Bears against 40 life: enough");
    }

    /// CR 614.13 — Calix, Guided by Fate's "you may create a token copy" of a
    /// Doubling Season is taken while the copies stay short of the doubling
    /// ceiling and declined once they reach it (two Seasons: 2 + 4 doublings;
    /// three: 3 + 8). It made 980 Seasons in an 8-seat pod (seed 29771, game 422).
    #[test]
    fn a_token_copy_of_a_doubler_stops_at_the_doubling_ceiling() {
        use crate::decision::{Decision, OptionalKind};
        use crate::effect::Effect;
        use crate::game::types::{PendingDecision, PendingEffectState, ResumeContext, Target};
        use crate::server::bot::decide_optional_trigger;
        let mut g = multi_player_game(4);
        let calix = g.add_card_to_battlefield(0, catalog::calix_guided_by_fate());
        let season = g.add_card_to_battlefield(0, catalog::doubling_season());
        let ask = "Create a token copy of a nonlegendary enchantment you control?";
        let offer = |g: &mut GameState| {
            g.pending_decision = Some(Box::new(PendingDecision {
                decision: Decision::OptionalTrigger { source: calix, description: ask.into(), kind: OptionalKind::MayBody },
                resume: ResumeContext::Trigger {
                    source: calix,
                    controller: 0,
                    target: Some(Target::Permanent(season)),
                    mode: 0,
                    in_progress: PendingEffectState::ScryPeeked { count: 0, player: 0 },
                    remaining: Effect::Noop,
                    x_value: 0,
                    converged_value: 0,
                    mana_spent: 0,
                    trigger_source_ent: None,
                    event_amount: 0,
                    trigger_player: None,
                    additional_targets: vec![],
                    gone: 0,
                    mana_spent_by_color: vec![],
                },
            }));
            decide_optional_trigger(g, 0, calix, &OptionalKind::MayBody, ask, &EvalWeights::default(), true)
        };
        g.add_card_to_battlefield(0, catalog::doubling_season());
        assert!(offer(&mut g), "two Seasons: the copies reach 6 doublings");
        g.add_card_to_battlefield(0, catalog::doubling_season());
        assert!(!offer(&mut g), "three Seasons: the copies reach 11 doublings");
        // The original is chosen as the ability resolves: with something else
        // to copy the offer is good, and the pick leaves the Seasons alone.
        let pacifism = g.add_card_to_battlefield(0, catalog::pacifism());
        assert!(offer(&mut g), "a Pacifism to copy");
        let named = |id| (id, String::new());
        let kept = super::trim_runaway_copy_choice(&g, 0, calix, &[named(season), named(pacifism)]);
        assert_eq!(kept, Some(vec![named(pacifism)]));
        assert_eq!(super::trim_runaway_copy_choice(&g, 0, calix, &[named(season)]), None, "never down to nothing");
    }

    /// A paid token offer is declined on a cluttered board, and finally (the
    /// outcome sims never overturn it): Animation Module's "pay {1} for a
    /// Servo" ran a pod to its action cap (seed 29761, 8 seats, game 748).
    #[test]
    fn a_cluttered_board_declines_a_paid_token_offer() {
        use crate::decision::{OptionalKind, PayFor};
        use crate::server::bot::decide_optional_trigger;
        let mut g = multi_player_game(4);
        let me = 0;
        let module = g.add_card_to_battlefield(me, catalog::animation_module());
        g.players[me].mana_pool.add_colorless(3);
        let kind = OptionalKind::PayMana { cost: Some(crate::mana::cost(&[crate::mana::generic(1)])), purpose: PayFor::Payoff };
        let ask = "Pay {1} for a Servo?";
        let w = EvalWeights::default();
        assert!(decide_optional_trigger(&g, me, module, &kind, ask, &w, true), "an ordinary board takes the Servo");
        while !super::board_is_cluttered(&g, me) {
            g.add_card_to_battlefield(me, catalog::forest());
        }
        assert!(!decide_optional_trigger(&g, me, module, &kind, ask, &w, true), "150 permanents: enough");
    }

    /// Ondu Spiritdancer copying itself under Secret Arcade: the ask is taken
    /// while there are few Ondus and declined at four, and a cluttered board
    /// declines a token copy as it does a token (seed 1515035, game 38).
    #[test]
    fn a_token_copier_stops_copying_itself() {
        use crate::server::bot::optional_trigger_beneficial;
        let mut g = multi_player_game(4);
        let me = 0;
        let ask = "Create a token copy of the entering enchantment?";
        let ondu = g.add_card_to_battlefield(me, catalog::ondu_spiritdancer());
        assert!(optional_trigger_beneficial(&g, ondu, ask), "one Ondu copies");
        for _ in 0..3 {
            g.add_card_to_battlefield(me, catalog::ondu_spiritdancer());
        }
        assert!(!optional_trigger_beneficial(&g, ondu, ask), "four Ondus: it is copying itself");
        let mut g = multi_player_game(4);
        let ondu = g.add_card_to_battlefield(me, catalog::ondu_spiritdancer());
        while !super::board_is_cluttered(&g, me) {
            g.add_card_to_battlefield(me, catalog::forest());
        }
        assert!(!optional_trigger_beneficial(&g, ondu, ask), "150 permanents: no more copies");
    }

    /// CR 614.13 — Springheart Nantuko's paid copy of its host is a copy of a
    /// doubler: bestowed on Bard, King of Dale it made eighteen Bards, then
    /// 957 Trostanis (5 seats 32191 game 635). Declined under three doublers
    /// (3 + 8 doublings), taken under one.
    #[test]
    fn a_paid_copy_of_a_doubler_host_stops_at_the_ceiling() {
        use crate::decision::Decision;
        use crate::server::bot::{Bot, HeuristicBot, decide_optional_trigger};
        let ask = |bards: usize| {
            let mut g = multi_player_game(3);
            let me = 0;
            g.players[me].wants_ui = true;
            let bard = g.add_card_to_battlefield(me, catalog::bard_king_of_dale());
            // Bard is legendary: the other doublers are Doubling Seasons.
            for _ in 1..bards {
                g.add_card_to_battlefield(me, catalog::doubling_season());
            }
            let nantuko = g.add_card_to_battlefield(me, catalog::springheart_nantuko());
            let aura = g.battlefield_find_mut(nantuko).unwrap();
            (aura.attached_to, aura.bestowed) = (Some(bard), true);
            for _ in 0..4 {
                g.add_card_to_battlefield(me, catalog::forest());
            }
            let land = g.add_card_to_hand(me, catalog::forest());
            g.active_player_idx = me;
            g.step = TurnStep::PreCombatMain;
            g.priority.player_with_priority = me;
            g.perform_action(GameAction::PlayLand(land)).expect("land");
            for _ in 0..12 {
                if let Some(pd) = g.pending_decision.as_ref()
                    && let Decision::OptionalTrigger { description, kind, .. } = &pd.decision
                    && description == "Pay {1}{G}: copy the host?"
                {
                    return decide_optional_trigger(&g, me, nantuko, kind, description, &EvalWeights::default(), true);
                }
                let a = match g.pending_decision.as_ref() {
                    Some(pd) => HeuristicBot::new().next_action(&g, pd.acting_player()).expect("an answer"),
                    None => GameAction::PassPriority,
                };
                g.perform_action(a).expect("legal");
            }
            panic!("never asked to copy the host");
        };
        assert!(ask(1), "Bard alone: two more doublers");
        assert!(!ask(3), "Bard and two Doubling Seasons: eight more");
    }

    /// CR 603.6a — Springheart Nantuko bestowed on Kodama of the East Tree pays
    /// "copy the host" each landfall; every Kodama hears every later entry
    /// (14 Kodamas, 6,703 asks: 8 seats 32271 game 926). In a Commander game
    /// the fifth copy is declined; a duel keeps the legacy answer.
    #[test]
    fn a_paid_copy_of_a_fourth_entry_listener_host_is_declined() {
        use crate::decision::Decision;
        use crate::server::bot::{Bot, HeuristicBot, decide_optional_trigger};
        let ask = |kodamas: usize, commander: bool| {
            let mut g = multi_player_game(3);
            let me = 0;
            g.players[me].wants_ui = true;
            if commander {
                let cmd = g.add_card_to_battlefield(me, catalog::grizzly_bears());
                g.players[me].commanders.push(cmd);
            }
            // Kodama is legendary: Sakashima keeps the legend rule off, as in the pod.
            g.add_card_to_battlefield(me, catalog::sakashima_of_a_thousand_faces());
            let host = g.add_card_to_battlefield(me, catalog::kodama_of_the_east_tree());
            for _ in 1..kodamas {
                let k = g.add_card_to_battlefield(me, catalog::kodama_of_the_east_tree());
                g.battlefield_find_mut(k).unwrap().is_token = true;
            }
            let nantuko = g.add_card_to_battlefield(me, catalog::springheart_nantuko());
            let aura = g.battlefield_find_mut(nantuko).unwrap();
            (aura.attached_to, aura.bestowed) = (Some(host), true);
            for _ in 0..4 {
                g.add_card_to_battlefield(me, catalog::forest());
            }
            g.players[me].hand.clear();
            let land = g.add_card_to_hand(me, catalog::forest());
            g.active_player_idx = me;
            g.step = TurnStep::PreCombatMain;
            g.priority.player_with_priority = me;
            g.perform_action(GameAction::PlayLand(land)).expect("land");
            for _ in 0..40 {
                if let Some(pd) = g.pending_decision.as_ref()
                    && let Decision::OptionalTrigger { description, kind, .. } = &pd.decision
                    && description == "Pay {1}{G}: copy the host?"
                {
                    return decide_optional_trigger(&g, me, nantuko, kind, description, &EvalWeights::default(), true);
                }
                let a = match g.pending_decision.as_ref() {
                    Some(pd) => HeuristicBot::new().next_action(&g, pd.acting_player()).expect("an answer"),
                    None => GameAction::PassPriority,
                };
                g.perform_action(a).expect("legal");
            }
            panic!("never asked to copy the host");
        };
        assert!(ask(3, true), "three Kodamas: a fourth is taken");
        assert!(!ask(4, true), "four Kodamas: the fifth is declined");
        assert!(ask(4, false), "no commander: the duel pools' answer");
    }

    /// Lucy MacLean hands each copy to another player, whose Lucy copies back:
    /// the guard counts Lucies on both sides (2-seat pod seed 30200 game 538,
    /// an action cap with 3,737 stacked triggers).
    #[test]
    fn a_copier_that_gives_copies_away_stops_at_the_cap() {
        use crate::server::bot::optional_trigger_beneficial;
        let mut g = multi_player_game(2);
        let ask = "Have another player copy that token?";
        let lucy = g.add_card_to_battlefield(0, catalog::lucy_maclean_positively_armed());
        assert!(optional_trigger_beneficial(&g, lucy, ask), "one Lucy copies");
        for seat in [1, 1, 0] {
            g.add_card_to_battlefield(seat, catalog::lucy_maclean_positively_armed());
        }
        assert!(!optional_trigger_beneficial(&g, lucy, ask), "two each: the loop is running");
    }
}
