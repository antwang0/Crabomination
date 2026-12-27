//! Per-seat projection of [`GameState`] into a [`ClientView`].
//!
//! Hides what the viewer isn't entitled to see: opponent hands are `Hidden`,
//! libraries show only their size (no reveal tracking yet), stack items are
//! fully visible (no face-down spells yet). Reveal-to-seat metadata, when the
//! engine gains it, plugs in here.

use crate::card::{CardId, CardInstance};
use crate::effect::Effect;
use crate::game::{GameState, StackItem};
use crate::mana::ManaSymbol;
use crate::net::{
    AbilityView, ClientView, ExileCardView, GraveyardCardView, HandCardView, KnownCard,
    KnownStackItem, LibraryView, PendingDecisionView, PermanentView, PlayerView, StackItemKind,
    StackItemView,
};
use crate::player::Player;

/// Project the authoritative `state` into the view visible to `seat`.
pub fn project(state: &GameState, seat: usize) -> ClientView {
    project_for(state, Some(seat), true)
}

/// Project `state` as `seat` saw it, or someone watching, for looking back at:
/// nothing in it to do ([`ClientView::to_look_back_at`]). `hands`: everyone's
/// lie open.
pub fn project_look_back(state: &GameState, seat: Option<usize>, hands: bool) -> ClientView {
    let mut view = project_for(state, seat, false).to_look_back_at();
    if hands {
        for (player, seen) in state.players.iter().zip(&mut view.players) {
            seen.hand = player.hand.iter().map(|c| HandCardView::Known(known_card_in(c, Some(state)))).collect();
        }
    }
    view
}

/// Project `state` for a read-only spectator (no seat): every hand and
/// library hidden, no pending-decision contents, no affordances.
/// `your_seat` is [`crate::net::SPECTATOR_SEAT`] so the client renders
/// read-only.
pub fn project_spectator(state: &GameState) -> ClientView {
    project_for(state, None, false)
}

/// Shared projection core. `viewer` is `Some(seat)` for a seated player or
/// `None` for a spectator (no seat, sees only public information). `plays`:
/// they may act, so work out what they can do.
fn project_for(state: &GameState, viewer: Option<usize>, plays: bool) -> ClientView {
    // The projection reads the layer system many times (battlefield rows,
    // legal attackers/blockers, combat preview) — share one gather. Dry-run
    // affordance probes mutate *clones*, which start unfrozen.
    state.with_frozen_layers(|state| project_for_inner(state, viewer, plays))
}

fn project_for_inner(state: &GameState, viewer: Option<usize>, plays: bool) -> ClientView {
    let computed = state.compute_battlefield();
    // A spectator can't act, so skip the affordance dry-runs entirely (they
    // index `state.players[seat]` and would panic on the sentinel anyway).
    // CR 724.5: whoever controls the player to act has that player's choices,
    // and the player has none.
    let actor = super::expected_actor(state, &crate::game::GameAction::PassPriority);
    let awaited = state.acting_seat_for(actor);
    let moves_for = if awaited == actor || viewer != Some(awaited) { viewer } else { Some(actor) };
    let plays = plays && (awaited == actor || viewer != Some(actor));
    let affordances = match moves_for.filter(|_| plays) {
        Some(seat) => state.compute_hand_affordances(seat),
        None => crate::game::HandAffordances::default(),
    };
    // Sentinel viewer seat for hand-visibility checks: no owner seat equals
    // it, so `project_hand_card` hides every hand for a spectator.
    let viewer_seat = viewer.unwrap_or(crate::net::SPECTATOR_SEAT);

    ClientView {
        your_seat: viewer_seat,
        read_only: false,
        active_player: state.active_player_idx,
        starting_player: state.starting_player,
        priority: state.player_with_priority(),
        step: state.step,
        turn: state.turn_number,
        extra_phase: is_extra_phase(state),
        attackable_players: moves_for.map(|s| state.attackable_players_for(s)).unwrap_or_default(),
        players: state
            .players
            .iter()
            .enumerate()
            .map(|(i, p)| {
                use crate::mana::Color;
                let devotion = [Color::White, Color::Blue, Color::Black, Color::Red, Color::Green]
                    .map(|c| state.devotion_to(i, &[c]).max(0) as u32);
                // Hexproof from the viewer's perspective: under a broad
                // "ignore opponents' hexproof" static (Kaya, Bane of the Dead)
                // an opponent's hexproof reads false, so the client doesn't
                // grey them out as a target.
                let hexproof = state.player_has_static_shroud(i)
                    || (state.player_has_static_hexproof(i)
                        && !(i != viewer_seat
                            && (state.player_ignores_hexproof(viewer_seat)
                                || state.ignores_opponent_hexproof_this_turn(viewer_seat))));
                project_player(
                    state,
                    p,
                    i,
                    viewer_seat,
                    &state.turn.prevention_shields,
                    SeatFacts {
                        devotion,
                        draw_cap: state.draw_cap_for(i),
                        is_monarch: state.monarch == Some(i),
                        has_initiative: state.initiative == Some(i),
                        commander_damage_taken: commander_damage_taken(state, i),
                        team: state.team_of(i).0,
                        emperor: p.is_emperor,
                        cannot_gain_life: state.player_cannot_gain_life_now(i),
                        has_hexproof: hexproof,
                        known_top: known_library_top(state, i, viewer_seat),
                        in_viewer_range: viewer
                            .is_none_or(|v| state.player_in_range_of(v, i)),
                    },
                )
            })
            .collect(),
        battlefield: {
            let attacker_ids = state.attacking_ids();
            let block_map = state.block_map_snapshot();
            // One gather for every creature's P/T breakdown, and only if
            // some creature has one to give.
            let pt_effects = std::cell::OnceCell::new();
            state
                .battlefield
                .iter()
                .map(|c| {
                    let mut pv = project_permanent(
                        c,
                        &computed,
                        &attacker_ids,
                        &block_map,
                        viewer_seat,
                        state,
                    );
                    if pv.is_creature() && (pv.power, pv.toughness) != counted_pt(c) {
                        pv.pt_shares = state.pt_shares_with(c, pt_effects.get_or_init(|| state.pt_share_effects()));
                    }
                    pv
                })
                .collect()
        },
        stack: state
            .stack
            .iter()
            .map(|item| project_stack(item, state, viewer_seat))
            .collect(),
        pending_decision: state.pending_decision.as_ref().map(|pd| {
            let acting = state.acting_seat_for(pd.acting_player());
            PendingDecisionView {
                acting_player: acting,
                // Only the acting player sees decision specifics; spectators
                // see that someone is deciding but not the private contents.
                decision: (viewer == Some(acting)).then(|| decision_wire(state, pd)),
                cancellable: pd.resume.is_action_replay(),
                source_name: (viewer == Some(acting)).then(|| pd.source_card_name(state)).flatten(),
            }
        }),
        exile: state
            .exile
            .iter()
            .map(|c| exile_entry(state, c, viewer, state.plotted_cards.contains(&c.id)))
            .collect(),
        game_over: state.game_over,
        damage_cant_be_prevented_this_turn: state.damage_cant_be_prevented_this_turn,
        spend_mana_as_any_color: state.spend_mana_as_any_color_active(),
        combat_damage_prevented_this_turn: state.prevent_combat_damage_this_turn,
        permanents_enter_tapped_this_turn: state.permanents_enter_tapped_this_turn,
        shared_team_turns: state.shared_team_turns,
        turn_order_reversed: state.turn_order_reversed,
        damage_rewritten_this_turn: state.damage_rewritten_this_turn(),
        vote_controller: state.vote_controller_this_turn,
        attack_tax_this_turn: state.attack_tax_this_turn,
        turn_effects: state.turn_effect_notes(),
        block_tax_this_turn: state.block_tax_this_turn,
        combat_chooser: state.combat_chooser,
        block_chooser: state.block_chooser(),
        planar: viewer.and_then(|seat| planar_view(state, seat)),
        archenemy: archenemy_view(state),
        max_attackers_per_combat: state.combat_participation_cap(false),
        max_blockers_per_combat: state.combat_participation_cap(true),
        day_night: state.day_night.map(|dn| dn == crate::game::types::DayNight::Day),
        truce_active: state.truce_active(),
        combat_preview: combat_preview(state),
        // One probe template built in a single pass over the hand and reused
        // for every affordance category, instead of a `GameState` clone per
        // candidate per category. Runs on every accepted action for the
        // priority seat: the projection's hot path.
        hand_refusals: moves_for.filter(|_| plays).map(|s| state.hand_refusals(s, &affordances)).unwrap_or_default(),
        castable_hand: affordances.castable,
        auto_tap_preview: affordances.auto_tap_sources,
        win_estimate: viewer.and_then(|v| crate::server::net_eval::viewer_win_prob(state, v)),
        back_castable_hand: affordances.back_castable,
        prepare_castable: affordances.prepare_castable,
        spliceable_hand: affordances.spliceable,
        pitchable_hand: affordances.pitchable,
        kickable_hand: affordances.kickable,
        kicker_option_sets: affordances.kicker_option_sets,
        buyback_hand: affordances.buyback,
        bestowable_hand: affordances.bestowable,
        miracle_hand: affordances.miracle,
        free_castable_hand: affordances.free_castable,
        may_play_castable: affordances.may_play_castable,
        may_play_lands: affordances.may_play_lands,
        bargainable_hand: affordances.bargainable,
        squadable_hand: affordances.squadable,
        spreeable_hand: affordances.spreeable,
        replicatable_hand: affordances.replicatable,
        conspirable_hand: affordances.conspirable,
        multikickable_hand: affordances.multikickable,
        convokable_hand: affordances.convokable,
        dashable_hand: affordances.dashable,
        blitzable_hand: affordances.blitzable,
        warpable_hand: affordances.warpable,
        suspendable_hand: affordances.suspendable,
        foretellable_hand: affordances.foretellable,
        plottable_hand: affordances.plottable,
        castable_plotted: affordances.castable_plotted,
        adventurable_hand: affordances.adventurable,
        adventure_exile: affordances.adventure_exile,
        omenable_hand: affordances.omenable,
        prototypable_hand: affordances.prototypable,
        splittable_right_hand: affordances.splittable_right,
        activatable_permanents: affordances.activatable_permanents,
        activatable_abilities: affordances.activatable_abilities,
        activatable_loyalty: affordances.activatable_loyalty,
        activatable_graveyard: affordances.activatable_graveyard,
        hand_activatable: affordances.hand_activatable,
        morphable_hand: affordances.morphable,
        face_down_cast_cost: state.face_down_cast_cost(moves_for.unwrap_or(viewer_seat)),
        turn_up_able: affordances.turn_up_able,
        equip_ready: affordances.equip_ready,
        crew_ready: affordances.crew_ready,
        aims: affordances.aims,
        reinforceable_hand: affordances.reinforceable,
        discard_activatable_hand: affordances.discard_activatable,
        room_castable_hand: affordances.room_castable,
        room_unlockable: affordances.room_unlockable,
        legal_attackers: moves_for.map(|s| state.legal_attackers(s)).unwrap_or_default(),
        legal_blockers: moves_for.map(|s| state.legal_blockers(s)).unwrap_or_default(),
        legal_block_targets: moves_for.map(|s| state.legal_block_targets(s)).unwrap_or_default(),
        block_limits: moves_for.map(|s| state.block_limits(s)).unwrap_or_default(),
        permanents_to_graveyard_this_turn: state.permanents_to_graveyard_this_turn,
        // CR 702.22h — the bands, so a defender sees which attackers a single
        // block would drag in.
        attack_bands: state.attack_bands_view(),
        castable_command: affordances.castable_command,
        castable_graveyard: affordances.castable_graveyard,
        zone_plays: affordances.zone_plays,
        play_ways: affordances.play_ways,
        alt_castable_hand: affordances.alt_castable,
    }
}

/// CR 500.7 — true when the current step is a *repeated* phase this turn: the
/// active player is in an additional combat phase (any combat step while more
/// than one combat has begun) or an additional end step. Drives the phase-bar
/// "extra" marker so a looped combat/end step reads clearly.
pub(crate) fn is_extra_phase(state: &GameState) -> bool {
    use crate::game::types::TurnStep::*;
    let in_combat = matches!(
        state.step,
        BeginCombat | DeclareAttackers | DeclareBlockers | FirstStrikeDamage | CombatDamage | EndCombat
    );
    (in_combat && state.combat_phases_this_turn > 1)
        || (state.step == crate::game::types::TurnStep::End && state.end_steps_this_turn > 1)
}

/// Total Afflict N across a card's triggered abilities (CR 702.131) — a
/// self-source "becomes blocked" trigger that drains the defending player.
/// Returns 0 for cards without Afflict. Used by the combat preview so the
/// HUD reflects the on-block life loss.
fn afflict_amount(def: &crate::card::CardDefinition) -> i32 {
    use crate::card::{EventKind, EventScope};
    use crate::effect::{Effect, PlayerRef, Selector, Value};
    def.triggered_abilities
        .iter()
        .filter(|ta| {
            ta.event.kind == EventKind::BecomesBlocked
                && matches!(ta.event.scope, EventScope::SelfSource)
        })
        .filter_map(|ta| match &ta.effect {
            Effect::LoseLife { who: Selector::Player(PlayerRef::DefendingPlayer), amount: Value::Const(n) } => Some(*n),
            _ => None,
        })
        .sum()
}

/// Whether `pd` shows cards off the top of a library ("look at the top N"),
/// asked as a search of them.
pub(crate) fn looks_from_top(pd: &crate::game::types::PendingDecision) -> bool {
    use crate::game::types::{PendingEffectState, ResumeContext};
    match &pd.resume {
        ResumeContext::Spell { in_progress, .. }
        | ResumeContext::Trigger { in_progress, .. }
        | ResumeContext::Ability { in_progress, .. } => matches!(
            in_progress,
            PendingEffectState::ImpulsePending { .. } | PendingEffectState::PayLifeLookPending { .. }
        ),
        _ => false,
    }
}

/// The decision as its player is asked it, with what only the state knows:
/// where the cards it shows are, or are going.
fn decision_wire(state: &GameState, pd: &crate::game::types::PendingDecision) -> crate::net::DecisionWire {
    use crate::game::types::ResumeContext;
    use crate::net::DecisionWire;
    let mut wire = DecisionWire::from(&pd.decision);
    match &mut wire {
        DecisionWire::PutOnLibrary { bottom, .. } => {
            *bottom = matches!(pd.resume, ResumeContext::Mulligan { .. });
        }
        DecisionWire::SearchLibrary { candidates, library_of, from_top, .. } => {
            if let Some((first, _)) = candidates.first() {
                *library_of = state.players.iter().position(|p| p.library.iter().any(|c| c.id == *first));
            }
            *from_top = looks_from_top(pd);
        }
        DecisionWire::OrderTriggers { kinds, .. } => *kinds = state.trigger_kinds(&pd.resume),
        _ => {}
    }
    wire
}

/// Compute a [`CombatPreview`] from the current attacker/blocker
/// assignment. Returns `None` when no attackers are declared. See the
/// struct doc for the modeling caveats.
fn combat_preview(state: &GameState) -> Option<crate::net::CombatPreview> {
    use crate::card::Keyword;
    use crate::game::types::AttackTarget;
    use crate::game::TurnStep;
    let attackers = state.attacking();
    // It is a forecast. Combatants stay in combat until it ends (CR 511.3),
    // so once their damage is dealt it was forecast a second time: "LETHAL"
    // over a player who had just taken the hit and lived.
    if attackers.is_empty() || state.combat_damage_dealt() || state.step == TurnStep::EndCombat {
        return None;
    }
    let block_map = state.block_map_snapshot(); // (blocker, attacker)
    let mut dmg: crate::fxhash::HashMap<usize, i32> = crate::fxhash::HashMap::default();
    let mut pw_dmg: crate::fxhash::HashMap<CardId, i32> = crate::fxhash::HashMap::default();
    let mut lifegain: crate::fxhash::HashMap<usize, i32> = crate::fxhash::HashMap::default();
    let mut dying: Vec<CardId> = Vec::new();

    // Use layer-computed P/T + keywords so the preview honors anthems,
    // granted/stripped evasion (e.g. a granted Trample or Deathtouch), and
    // keyword loss — not just the printed/counter values on the instance.
    type CP = crate::game::layers::ComputedPermanent;
    let computed = state.compute_battlefield();
    let cp = |id: CardId| computed.iter().find(|c| c.id == id);
    let kw = |c: &CP, k: &Keyword| c.keywords().contains(k);
    let mut incoming = crate::fxhash::HashMap::<CardId, i32>::default();
    let left = |c: &CP| c.toughness.saturating_sub(state.battlefield_find(c.id).map_or(0, |p| p.damage as i32));
    // In the first-strike damage step that damage is done, unless a player is
    // still dividing it (CR 510.4).
    let after_first = state.step == TurnStep::FirstStrikeDamage && state.pending_decision.is_none();
    // CR 510.1: assign the two steps separately, then apply each step's
    // hits simultaneously. A first-strike casualty cannot hit back later.
    for first in [true, false] {
        if first && after_first { continue; }
        let strikes = |c: &CP| {
            (kw(c, &Keyword::DoubleStrike) || first == kw(c, &Keyword::FirstStrike))
                && !state.assigns_no_combat_damage(c.id)
                && !state.combat_damage_prevented_for_dealer(c.id)
        };
        let mut hits = Vec::new();
        // Use the same lethal-in-order default for a gang block and a
        // single creature blocking multiple attackers. Keep excess for
        // trample, otherwise it all lands on the final recipient.
        let mut assign = |source: &CP, targets: &[&CP], trample: bool| {
            let mut remaining = crate::game::combat::combat_damage_value(source).max(0);
            for (i, target) in targets.iter().enumerate() {
                if remaining == 0 { break; }
                let needed = if kw(source, &Keyword::Deathtouch) { 1 } else {
                    left(target).saturating_sub(*incoming.get(&target.id).unwrap_or(&0)).max(0)
                };
                let amount = if !trample && i + 1 == targets.len() { remaining } else { remaining.min(needed) };
                remaining -= amount;
                if amount > 0 && (!state.damage_prevented_by_protection(source.id, target.id)
                    || state.damage_is_unpreventable_now_for(Some(source.id), true))
                {
                    hits.push((source.id, target.id, amount));
                }
            }
            remaining
        };
        for atk in attackers {
            let Some(a) = cp(atk.attacker).filter(|a| !dying.contains(&a.id)) else { continue };
            let blockers: Vec<_> = block_map.iter()
                .filter(|(bid, aid)| *aid == a.id && !dying.contains(bid))
                .filter_map(|(bid, _)| cp(*bid)).collect();
            if first && !blockers.is_empty() && let AttackTarget::Player(p) = atk.target {
                let afflict = afflict_amount(&a.def);
                if afflict > 0 { *dmg.entry(p).or_default() += afflict; }
            }
            if !strikes(a) { continue; }
            let trample = kw(a, &Keyword::Trample);
            if !trample && blockers.is_empty() && (state.blocked_attackers().contains(&a.id)
                || block_map.iter().any(|(_, aid)| *aid == a.id))
            {
                continue;
            }
            let face = assign(a, &blockers, trample);
            if face <= 0 { continue; }
            match atk.target {
                AttackTarget::Player(p) => *dmg.entry(p).or_default() += face,
                AttackTarget::Planeswalker(pw) => *pw_dmg.entry(pw).or_default() += face,
                AttackTarget::Battle(_) => {}
            }
            if kw(a, &Keyword::Lifelink) {
                *lifegain.entry(a.controller).or_default() += face;
            }
        }
        // block_map_snapshot is sorted by blocker then attacker.
        for group in block_map.chunk_by(|a, b| a.0 == b.0) {
            let Some(b) = cp(group[0].0) else { continue };
            if dying.contains(&b.id) || !strikes(b) { continue; }
            let targets: Vec<_> = group.iter().filter(|(_, aid)| !dying.contains(aid))
                .filter_map(|(_, aid)| cp(*aid)).collect();
            assign(b, &targets, false);
        }
        for (source, target, amount) in hits {
            let (Some(a), Some(b)) = (cp(source), cp(target)) else { continue };
            let total = incoming.entry(target).or_default();
            *total = total.saturating_add(amount);
            if kw(a, &Keyword::Lifelink) {
                let gain = lifegain.entry(a.controller).or_default();
                *gain = gain.saturating_add(amount);
            }
            if !kw(b, &Keyword::Indestructible) && (*total >= left(b) || kw(a, &Keyword::Deathtouch)) {
                dying.push(target);
            }
        }
    }

    dying.sort();
    dying.dedup();
    let mut damage_to_players: Vec<(usize, i32)> = dmg.into_iter().filter(|(_, d)| *d != 0).collect();
    damage_to_players.sort();
    let mut lifegain_to_players: Vec<(usize, i32)> = lifegain.into_iter().filter(|(_, d)| *d != 0).collect();
    lifegain_to_players.sort();
    let mut damage_to_planeswalkers: Vec<(CardId, i32)> =
        pw_dmg.into_iter().filter(|(_, d)| *d != 0).collect();
    damage_to_planeswalkers.sort();
    let mut damage_to_creatures: Vec<_> = incoming.into_iter().filter(|(_, n)| *n > 0).collect();
    damage_to_creatures.sort();
    Some(crate::net::CombatPreview {
        damage_to_creatures,
        damage_to_players,
        lifegain_to_players,
        dying_creatures: dying,
        damage_to_planeswalkers,
    })
}

fn exile_entry(
    state: &GameState,
    card: &CardInstance,
    viewer: Option<usize>,
    plotted: bool,
) -> ExileCardView {
    // CR 406.3 — a face-down exiled card is hidden from everyone but whoever may
    // look: the holder of a may-play grant on it (Gonti, Intet), else its owner,
    // if they saw it go (hideaway, foretell; not Necropotence's top card).
    let looker = match card.may_play_until.as_ref().map(|p| p.player).filter(|&p| p < state.players.len()) {
        Some(holder) => Some(holder),
        None => Some(card.controller).filter(|&p| card.known_to & crate::card::seat_bit(p) != 0),
    };
    let hidden = card.face_down
        && (looker.is_none() || viewer != looker)
        && !viewer.is_some_and(|v| state.face_down_revealed_to.contains(&(card.id, v)));
    ExileCardView {
        id: card.id,
        name: if hidden { "Face-down card".to_string() } else { card.definition.name.to_string() },
        owner: card.owner,
        may_play_recipient: card.may_play_until.as_ref().map(|p| p.player),
        // Surface the alt-cast cost only while a may-play grant is live, so
        // "play for {2}" can't leak from a stale cost on a plain exile card.
        may_play_alt_cost: card
            .may_play_until
            .as_ref()
            .and(card.granted_alt_cast_cost_eot.as_ref())
            // It names a hidden card's mana value.
            .filter(|_| !hidden)
            .map(|c| c.cmc()),
        mana_value: if hidden { 0 } else { card.definition.cost.cmc() },
        // Valgavoth — the card is playable from exile for life equal to its
        // mana value while its claiming source is on the battlefield.
        play_for_life: (!hidden)
            .then_some(card.exiled_with)
            .flatten()
            .filter(|src| {
                state.battlefield_find(*src).is_some_and(|c| {
                    c.definition.static_abilities.iter().any(|sa| {
                        matches!(
                            sa.effect,
                            crate::effect::StaticEffect::PlayExiledWithSourceForLife
                        )
                    })
                })
            })
            .map(|_| card.definition.cost.cmc()),
        is_token: card.is_token,
        exiled_by: card.exiled_by.map(|l| l.source),
        encoded_on: card.encoded_on,
        face_down: card.face_down,
        plotted,
        on_adventure: card.on_adventure,
    }
}

/// CR 901 — the viewer's Planechase state, or `None` when no seat brought a
/// planar deck and nothing is face up.
fn planar_view(state: &GameState, seat: usize) -> Option<crate::net::PlanarView> {
    let face_up: Vec<_> = state
        .players
        .iter()
        .flat_map(|p| p.command.iter())
        .filter(|c| c.definition.is_plane() || c.definition.is_phenomenon())
        .map(face_up_card)
        .collect();
    let deck_size = state.players[seat].planar_deck.len();
    if deck_size == 0 && face_up.is_empty() {
        return None;
    }
    let roll_cost = state.players[seat].planar_die_rolls_this_turn;
    Some(crate::net::PlanarView {
        deck_size,
        roll_cost,
        can_roll: state.on_active_team(seat)
            && state.player_with_priority() == seat
            && state.stack.is_empty()
            && matches!(
                state.step,
                crate::TurnStep::PreCombatMain | crate::TurnStep::PostCombatMain
            ),
        face_up,
    })
}

fn face_up_card(card: &CardInstance) -> crate::net::FaceUp {
    let counters = card.counters.iter().filter(|(_, n)| **n > 0).map(|(kind, n)| (*kind, *n)).collect();
    crate::net::FaceUp { id: card.id, name: card.definition.name.to_string(), counters }
}

/// CR 904 — the archenemy and their schemes, in a game that has one.
fn archenemy_view(state: &GameState) -> Option<crate::net::ArchenemyView> {
    let seat = state.archenemy?;
    let schemes = state.players[seat].command.iter().filter(|c| c.definition.is_scheme());
    Some(crate::net::ArchenemyView {
        seat,
        schemes: schemes.map(face_up_card).collect(),
        deck_size: state.players[seat].scheme_deck.len(),
    })
}

/// Collect the commander-damage tally dealt to `victim` (CR 903.10a), one
/// entry per source commander, resolving each source `CardId` to its current
/// name + owning seat. Sorted by descending damage so the closest-to-lethal
/// source leads. Empty outside Commander games.
fn commander_damage_taken(
    state: &GameState,
    victim: usize,
) -> Vec<crate::net::CommanderDamageEntry> {
    let mut entries: Vec<crate::net::CommanderDamageEntry> = state
        .commander_damage
        .iter()
        .filter(|((v, _), amount)| *v == victim && **amount > 0)
        .map(|((_, source_id), amount)| {
            // A commander source is usually on the battlefield or back in a
            // command zone. `find_card_anywhere` covers the former (+ other
            // zones) but deliberately skips the command zone, so fall back to
            // scanning each player's command zone for the name/owner.
            let source = state.find_card_anywhere(*source_id).or_else(|| {
                state
                    .players
                    .iter()
                    .find_map(|p| p.command.iter().find(|c| c.id == *source_id))
            });
            crate::net::CommanderDamageEntry {
                source_name: source
                    .map(|c| c.definition.name.to_string())
                    .unwrap_or_else(|| "Commander".to_string()),
                source_seat: source.map(|c| c.owner).unwrap_or(0),
                amount: *amount,
                source_id: Some(*source_id),
            }
        })
        .collect();
    // Closest-to-lethal first; tie-break on name for a stable order across
    // frames (HashMap iteration order is otherwise nondeterministic).
    entries.sort_by(|a, b| {
        b.amount
            .cmp(&a.amount)
            .then_with(|| a.source_name.cmp(&b.source_name))
    });
    entries
}

/// CR 708.5 — `viewer_seat` controls a Lens of Clarity.
fn sees_their_face_down(state: &GameState, viewer_seat: usize) -> bool {
    state.battlefield.iter().any(|c| {
        c.controller == viewer_seat
            && state
                .live_statics(c)
                .iter()
                .any(|sa| matches!(sa.effect, crate::effect::StaticEffect::MayLookAtTheirFaceDownCreatures))
    })
}

/// CR 401.5/401.6 — the top library card is public while a
/// `TopOfLibraryRevealed` static is active (Courser of Kruphix), and
/// owner-visible under a `PlayFromLibraryTop` permission (Mystic Forge) or a
/// bare `MayLookAtOwnLibraryTop` (Sphinx of Jwar Isle).
fn known_library_top(
    state: &GameState,
    player_seat: usize,
    viewer_seat: usize,
) -> Vec<crate::net::KnownCard> {
    let library = &state.players[player_seat].library;
    // CR 701.20e — what the viewer looked at, or put there, stays known until a
    // shuffle (`CardInstance::known_to`): the run off the top they can name.
    let bit = crate::card::seat_bit(viewer_seat);
    let seen = library.iter().take(MOST_KNOWN_TOP).take_while(|c| c.known_to & bit != 0).count();
    let shown = seen.max(usize::from(library_top_known_to(state, player_seat, viewer_seat)));
    library.iter().take(shown).map(known_card).collect()
}

/// The most cards off the top of a library a view names.
const MOST_KNOWN_TOP: usize = 10;

/// [`known_library_top`]'s question alone: may `viewer_seat` see the top
/// of `player_seat`'s library right now (a live static or a one-shot
/// reveal)? The bots' known-card redeal pins that card (`server::known`).
pub(crate) fn library_top_known_to(state: &GameState, player_seat: usize, viewer_seat: usize) -> bool {
    use crate::effect::StaticEffect;
    // A Class's level-gated static counts once the Class reaches that level
    // (Ranger Class's level 3).
    let has_static = |pred: &dyn Fn(&StaticEffect) -> bool| {
        state.battlefield.iter().any(|c| {
            c.controller == player_seat
                && c.definition.static_abilities.iter().any(|sa| state.static_active_is(&sa.effect, c, pred))
        })
    };
    // Lantern of Insight — any permanent with the all-players static
    // reveals every library top, regardless of controller.
    let lantern = state.battlefield.iter().any(|c| {
        c.definition
            .static_abilities
            .iter()
            .any(|sa| matches!(sa.effect, StaticEffect::AllLibraryTopsRevealed))
    });
    let revealed_to_all = lantern
        || has_static(&|e| matches!(e, StaticEffect::TopOfLibraryRevealed))
        // Aven Windreader's one-shot reveal.
        || state.library_top_revealed_by_effect(player_seat);
    let owner_may_look = viewer_seat == player_seat
        && (has_static(&|e| matches!(e, StaticEffect::PlayFromLibraryTop { .. }
                | StaticEffect::PlayFromLibraryTopOncePerTurn { .. }
                | StaticEffect::PlayFromLibraryTopPayLife { .. }
                | StaticEffect::PlayFromLibraryTopBySacrificing { .. }
                | StaticEffect::PlayFromLibraryTopByRemovingCounter { .. }
                | StaticEffect::MayLookAtOwnLibraryTop))
            || state.players[player_seat].play_from_top_this_turn
            || state.players[player_seat].library.first().is_some_and(|c| {
                c.definition.static_abilities.iter().any(|sa| matches!(sa.effect, StaticEffect::CastSelfFromLibraryTop))
            })
            // Glowcap Lantern — the equipped creature's controller may look.
            || state.battlefield.iter().any(|c| {
                c.definition.equipped_bonus.as_ref().is_some_and(|b| b.library_top_look)
                    && c.attached_to.and_then(|h| state.battlefield_find(h)).is_some_and(|h| h.controller == player_seat)
            }));
    // Xanathar — "you may look at the top card of their library any time".
    let granted_look = state.players.get(viewer_seat).is_some_and(|v| v.may_play_library_top_of.contains(&player_seat));
    revealed_to_all || owner_may_look || granted_look
}

#[allow(clippy::too_many_arguments)]
/// The per-seat facts the caller derives once (some need viewer context, some
/// need whole-board walks) and hands to `project_player`. Bundled so the
/// projection keeps one argument per *kind* of input rather than a dozen
/// positional flags.
struct SeatFacts {
    devotion: [u32; 5],
    draw_cap: Option<u32>,
    is_monarch: bool,
    has_initiative: bool,
    commander_damage_taken: Vec<crate::net::CommanderDamageEntry>,
    team: usize,
    emperor: bool,
    cannot_gain_life: bool,
    has_hexproof: bool,
    known_top: Vec<crate::net::KnownCard>,
    /// CR 801.2 — is this seat inside the viewer's range of influence? Always
    /// true outside a limited-range game.
    in_viewer_range: bool,
}

/// `player`'s look, their commander's art standing in for a portrait they haven't picked.
fn look_of(state: &GameState, player: &crate::player::Player) -> crate::look::Look {
    let mut look = player.look.clone();
    if look.portrait.is_empty()
        && let Some(commander) = player.commanders.first().and_then(|id| state.find_card_anywhere(*id))
        && !commander.face_down
    {
        look.portrait = commander.definition.name.to_string();
    }
    look
}

fn project_player(
    state: &GameState,
    player: &Player,
    player_seat: usize,
    viewer_seat: usize,
    prevention_shields: &[crate::game::types::PreventionShield],
    facts: SeatFacts,
) -> PlayerView {
    let SeatFacts {
        devotion,
        draw_cap,
        is_monarch,
        has_initiative,
        commander_damage_taken,
        team,
        emperor,
        cannot_gain_life,
        has_hexproof,
        known_top,
        in_viewer_range,
    } = facts;
    use crate::game::types::PreventionTarget;
    let has_prevention_shield = prevention_shields
        .iter()
        .any(|s| s.target == PreventionTarget::Player(player_seat));
    let prevention = summarize_prevention(state, PreventionTarget::Player(player_seat));
    let damage_fully_prevented = state.all_damage_to_player_prevented(player_seat);
    // CR 614.9 — Palisade Giant / Turn the Tables: where this seat's incoming
    // damage lands instead.
    let damage_redirect_to = state
        .combat_damage_redirect_for(player_seat)
        .or_else(|| {
            state.damage_redirect_target(crate::game::effects::EntityRef::Player(player_seat))
        })
        .and_then(|id| {
            state.battlefield_find(id).map(|c| (id, c.definition.name.to_string()))
        });
    // Coven — three or more controlled creatures with different (computed) powers.
    let coven_active = state.distinct_creature_powers(player_seat, 3) >= 3;
    // Ability-word conditions (mirror `crate::game::effects::eval`).
    let threshold_active = player.graveyard.len() >= 7;
    let metalcraft_active = state
        .battlefield
        .iter()
        .filter(|c| c.controller == player_seat && c.definition.is_artifact())
        .count()
        >= 3;
    let controlled_creature_powers = || {
        state
            .battlefield
            .iter()
            .filter(|c| c.controller == player_seat && c.definition.is_creature())
            .filter_map(|c| state.computed_permanent(c.id).map(|cp| cp.power))
    };
    let ferocious_active = controlled_creature_powers().any(|p| p >= 4);
    let formidable_active = controlled_creature_powers().fold(0, i32::saturating_add) >= 8;
    let hellbent_active = player.hand.is_empty();
    // CR 611.2 — per-turn spell-cast locks in play, and whether this player has
    // already cast a spell of each locked category this turn.
    let spell_cast_lock = {
        use crate::effect::StaticEffect;
        let any_static = |pred: &dyn Fn(&StaticEffect) -> bool| {
            state
                .battlefield
                .iter()
                .any(|c| c.definition.static_abilities.iter().any(|sa| pred(&sa.effect)))
        };
        let opponent_act_lock = |pred: &dyn Fn(&StaticEffect) -> bool| {
            state.battlefield.iter().any(|c| {
                state.on_active_team(c.controller)
                    && !state.same_team(player_seat, state.active_player_idx)
                    && c.definition.static_abilities.iter().any(|sa| pred(&sa.effect))
            })
        };
        crate::net::SpellCastLock {
            any_reached: player.spells_cast_this_game_turn >= 1
                && any_static(&|e| matches!(e, StaticEffect::OneSpellPerTurn)),
            noncreature_reached: player.noncreature_spells_cast_this_game_turn >= 1
                && any_static(&|e| matches!(e, StaticEffect::OneNoncreatureSpellPerTurn)),
            nonartifact_reached: player.nonartifact_spells_cast_this_game_turn >= 1
                && any_static(&|e| matches!(e, StaticEffect::OneNonartifactSpellPerTurn)),
            creature_pw_locked: !state.creature_pw_cast_locks.is_empty(),
            off_turn_locked: !state.on_active_team(player_seat)
                && (any_static(&|e| {
                    matches!(
                        e,
                        StaticEffect::PlayersCastOnlyOnOwnTurn
                            | StaticEffect::PlayersActOnlyOnTheirOwnTurn
                    )
                }) || opponent_act_lock(&|e| {
                    matches!(
                        e,
                        StaticEffect::OpponentsCantCastDuringYourTurn
                            | StaticEffect::OpponentsCantActDuringYourTurn
                    )
                })),
            off_turn_abilities_locked: !state.on_active_team(player_seat)
                && (any_static(&|e| matches!(e, StaticEffect::PlayersActOnlyOnTheirOwnTurn))
                    || opponent_act_lock(&|e| {
                        matches!(e, StaticEffect::OpponentsCantActDuringYourTurn)
                    })),
        }
    };
    // CR 601.3e — an opponent's Void Winnower locks this player's even-MV casts.
    let even_mv_cast_locked = state.battlefield.iter().any(|c| {
        !state.same_team(c.controller, player_seat)
            && c.definition
                .static_abilities
                .iter()
                .any(|sa| matches!(sa.effect, crate::effect::StaticEffect::OpponentsCantCastEvenMv))
    });
    PlayerView {
        seat: player_seat,
        name: player.name.clone(),
        look: look_of(state, player),
        // CR 810.4/810.5 — under a shared team pool both members read the
        // team's totals, not their untouched per-player fields.
        life: state.effective_life(player_seat),
        starting_life: player.starting_life,
        poison_counters: state.effective_poison(player_seat),
        poison_loss_threshold: state.poison_loss_threshold(player_seat),
        energy: player.energy,
        experience: player.experience,
        tickets: player.tickets,
        speed: player.speed,
        at_max_speed: player.speed >= 4,
        noncombat_damage_bonus: state.noncombat_damage_bonus_of_seat(player_seat),
        rad_counters: player.rad_counters,
        mana_pool: player.mana_pool.clone(),
        restricted_mana: player
            .mana_pool
            .restricted_breakdown()
            .into_iter()
            .filter_map(|(pip, n, r)| r.label().map(|l| (pip, n, l.to_string())))
            .collect(),
        kept_mana: player.kept_mana_this_turn.total(),
        library: LibraryView {
            size: player.library.len(),
            known_top,
        },
        graveyard: player
            .graveyard
            .iter()
            .map(|c| graveyard_entry(c, state, player_seat))
            .collect(),
        // CR 407.2 — the ante zone is open information.
        ante: player.ante.iter().map(|c| graveyard_entry(c, state, player_seat)).collect(),
        may_spend_any_color: player.may_spend_any_color(),
        phased_out: state
            .phased_out
            .iter()
            .filter(|c| c.controller == player_seat)
            .map(|c| (c.id, c.definition.name.to_string()))
            .collect(),
        hand: player
            .hand
            .iter()
            .map(|c| project_hand_card(c, state, player_seat, viewer_seat))
            .collect(),
        lands_played_this_turn: player.lands_played_this_turn,
        land_plays_remaining: if state.can_player_play_land(player_seat) {
            state.max_lands_per_turn(player_seat).saturating_sub(player.lands_played_this_turn)
        } else {
            0
        },
        extra_loyalty_activations: player.extra_loyalty_activations,
        life_gained_this_turn: player.life_gained_this_turn,
        cards_drawn_this_turn: player.cards_drawn_this_turn,
        draw_cap,
        cards_left_graveyard_this_turn: player.cards_left_graveyard_this_turn,
        creatures_died_this_turn: player.creatures_died_this_turn,
        next_creature_bonus_counters: player
            .pending_creature_etb_counters
            .iter()
            .filter(|(k, _)| *k == crate::card::CounterType::PlusOnePlusOne)
            .map(|(_, n)| *n)
            .sum(),
        next_creature_gains_haste: player
            .pending_creature_etb_keywords
            .contains(&crate::card::Keyword::Haste),
        cards_exiled_this_turn: player.cards_exiled_this_turn,
        instants_or_sorceries_cast_this_turn: player.instants_or_sorceries_cast_this_turn,
        creatures_cast_this_turn: player.creatures_cast_this_turn,
        spells_cast_this_turn: player.spells_cast_this_game_turn,
        spell_cast_lock,
        even_mv_cast_locked,
        development_locked: state.damping_engine_locks(player_seat),
        skip_next_combat: player.skip_next_combat,
        // Shroud binds every seat; hexproof only binds opponents, so read the
        // gate the way the viewer would experience it.
        untargetable: state.player_has_static_shroud(player_seat)
            || state
                .check_target_legality(
                    &crate::game::types::Target::Player(player_seat),
                    viewer_seat,
                )
                .is_err(),
        skip_turns: player.skip_turns,
        controlled_by: state.controlled_by.get(player_seat).copied().flatten(),
        // The *effective* cap, folding in Locust Miser / Minamo Scrollkeeper /
        // Reliquary Tower statics — the raw `Player.max_hand_size` ignores them
        // and made the client's cleanup-discard hint wrong.
        max_hand_size: state.effective_max_hand_size(player_seat),
        // The command zone is public: every viewer sees `Known` cards
        // (reusing `HandCardView` for name / cost / types / target hints).
        // CR 315.7 exception: a face-down hidden-agenda conspiracy is
        // visible only to its controller.
        command: player
            .command
            .iter()
            .map(|c| {
                if c.face_down && c.definition.is_conspiracy() && player_seat != viewer_seat {
                    HandCardView::Hidden { id: c.id }
                } else {
                    HandCardView::Known(known_card(c))
                }
            })
            .collect(),
        draft_notes: player.draft_notes.lines(),
        // CR 116.2j — only the controller learns which of their command-zone
        // cards are still face down, so this stays empty for other viewers.
        revealable_conspiracies: if player_seat == viewer_seat {
            player
                .command
                .iter()
                .filter(|c| c.face_down && c.definition.is_conspiracy())
                .map(|c| c.id)
                .collect()
        } else {
            Vec::new()
        },
        commanders: player.commanders.clone(),
        // Tax tally per commander (CR 903.8). Resolve each id to a name the
        // same way `commander_damage_taken` does: any tracked zone first,
        // then the command zones (which `find_card_anywhere` skips).
        commander_casts: player
            .commanders
            .iter()
            .map(|id| {
                let name = state
                    .find_card_anywhere(*id)
                    .or_else(|| {
                        state
                            .players
                            .iter()
                            .find_map(|p| p.command.iter().find(|c| c.id == *id))
                    })
                    .map(|c| c.definition.name.to_string())
                    .unwrap_or_else(|| "Commander".to_string());
                (name, state.commander_cast_count.get(id).copied().unwrap_or(0))
            })
            .collect(),
        attraction_deck_size: player.attraction_deck.len(),
        contraption_deck_size: player.contraption_deck.len(),
        scrapyard: player.scrapyard.iter().map(|c| c.definition.name.to_string()).collect(),
        crank_sprocket: player.crank_sprocket,
        attraction_junkyard: player
            .attraction_junkyard
            .iter()
            .map(|c| c.definition.name.to_string())
            .collect(),
        eliminated: player.eliminated,
        placement: state.placement(player_seat),
        out_on_turn: player.departure.map(|d| d.turn),
        loss_reason: player.loss_cause.map(|c| {
            match c {
                crate::player::LossCause::LifeDepleted => "life",
                crate::player::LossCause::Poison => "poison",
                crate::player::LossCause::Decked => "decked",
                crate::player::LossCause::CommanderDamage => "commander",
                crate::player::LossCause::Conceded => "conceded",
                crate::player::LossCause::Other => "lose effect",
            }
            .to_string()
        }),
        // Emblem label = source name plus any static-ability text, so the UI
        // can show what an anthem emblem (Vivien Reid's −8) actually does
        // rather than just its name. Triggered-only emblems keep the bare name.
        emblems: player
            .emblems
            .iter()
            .map(|e| {
                if e.statics.is_empty() {
                    e.name.clone()
                } else {
                    let text = e
                        .statics
                        .iter()
                        .map(|s| s.description)
                        .collect::<Vec<_>>()
                        .join(" ");
                    format!("{} — {}", e.name, text)
                }
            })
            .collect(),
        has_prevention_shield,
        prevention_remaining: prevention.remaining,
        prevention_source_colors: prevention.colors.clone(),
        prevention_next_instances: prevention.next_instances,
        prevention_source_names: prevention.source_names.clone(),
        damage_fully_prevented,
        damage_redirect_to,
        devotion,
        hand_revealed_to_viewer: player_seat != viewer_seat
            && (whole_hand_shown(state, player_seat, viewer_seat)
                || state.hands_revealed_to.contains(&(viewer_seat, player_seat))
                    && player.hand.iter().all(|c| hand_card_visible(state, c, player_seat, viewer_seat))),
        is_monarch,
        has_initiative,
        // CR 303.4a — Auras enchanting this player (Curses, Psychic Possession).
        enchanted_by: state
            .battlefield
            .iter()
            .filter(|c| c.attached_to_player == Some(player_seat))
            .map(|c| c.definition.name.to_string())
            .collect(),
        has_city_blessing: player.city_blessing,
        cannot_gain_life,
        cant_cast_noncreature: player.cant_cast_noncreature_this_turn,
        arbiter_cant_cast: player.attacked_this_turn
            && (state.opponent_has_static(player_seat, |e| {
                matches!(e, crate::effect::StaticEffect::OpponentsWhoAttackedCantCast)
            }) || state.attacked_you_lock(player_seat)),
        arbiter_cant_attack: player.spells_cast_this_game_turn > 0
            && state.opponent_has_static(player_seat, |e| {
                matches!(e, crate::effect::StaticEffect::OpponentsWhoCastCantAttack)
            }),
        // Mana Maze — the turn's last-cast colours, but only while a lock is
        // actually on the battlefield (otherwise the list means nothing).
        locked_cast_colors: if state.battlefield.iter().any(|c| {
            c.definition.static_abilities.iter().any(|sa| {
                matches!(
                    sa.effect,
                    crate::effect::StaticEffect::CantCastSharingColorWithLastCastSpell
                )
            })
        }) {
            state.locked_cast_colors()
        } else {
            Vec::new()
        },
        // Cease-Fire — the turn's filtered cast locks, labelled for the HUD.
        locked_cast_kinds: player
            .cant_cast_matching_this_turn
            .iter()
            .map(|r| requirement_noun(r).to_string())
            .collect(),
        nonmana_abilities_locked: player.cant_activate_nonmana_abilities_this_turn,
        creature_flash_this_turn: player.creature_spells_as_flash_this_turn || player.creature_flash_until_your_turn,
        graveyard_top_castable: player.cast_from_graveyard_top_this_turn,
        // Insist / Overmaster — "your next [kind] spell can't be countered".
        uncounterable_next: player
            .next_spell_uncounterable
            .iter()
            .map(|r| requirement_noun(r).to_string())
            .collect(),
        draws_stolen_by: state.draws_stolen_from(player_seat),
        life_locked: player.life_locked_this_turn,
        has_hexproof,
        in_your_range: in_viewer_range,
        commander_damage_taken,
        team,
        emperor,
        dungeon: state.players[player_seat].dungeon.as_ref().and_then(|(name, room)| {
            let def = crabomination_base::dungeons::dungeon_by_name(name)?;
            Some((name.clone(), def.rooms.get(*room as usize)?.name.to_string()))
        }),
        dungeons_completed: state.players[player_seat].dungeons_completed,
        coven_active,
        descend_count: state.players[player_seat]
            .graveyard
            .iter()
            .filter(|c| c.definition.is_permanent())
            .count() as u32,
        descended_this_turn_count: state.players[player_seat].descend_count_this_turn,
        committed_crime_this_turn: state.players[player_seat].committed_crime_this_turn,
        ring_temptations: player.ring_temptations,
        ring_bearer: state.effective_ring_bearer(player_seat),
        void_active: state.nonland_permanent_left_bf_this_turn
            || state.players[player_seat].warped_spell_this_turn,
        threshold_active,
        metalcraft_active,
        ferocious_active,
        hellbent_active,
        formidable_active,
        mazes_end_gate_progress: state
            .battlefield
            .iter()
            .any(|c| c.controller == player_seat && c.definition.name == "Maze's End")
            .then(|| {
                let mut names: Vec<&str> = state
                    .battlefield
                    .iter()
                    .filter(|c| {
                        c.controller == player_seat
                            && c.definition.has_land_type(crate::card::LandType::Gate)
                    })
                    .map(|c| c.definition.name)
                    .collect();
                names.sort_unstable();
                names.dedup();
                names.len() as u32
            }),
    }
}

/// Whether `viewer_seat` may see `card` in `owner_seat`'s hand: it is one they
/// have seen (CR 701.20: a look or a reveal shows the cards there then, not
/// the ones drawn after it), a live effect shows the whole hand (Telepathy),
/// or they control its owner (CR 724.4).
pub(crate) fn hand_card_visible(
    state: &GameState,
    card: &CardInstance,
    owner_seat: usize,
    viewer_seat: usize,
) -> bool {
    viewer_seat == owner_seat
        || card.known_to & crate::card::seat_bit(viewer_seat) != 0
        || whole_hand_shown(state, owner_seat, viewer_seat)
}

/// `owner_seat`'s hand lies open to `viewer_seat`, cards still to be drawn
/// included.
fn whole_hand_shown(state: &GameState, owner_seat: usize, viewer_seat: usize) -> bool {
    state.hand_revealed_by_effect(viewer_seat, owner_seat) || state.acting_seat_for(owner_seat) == viewer_seat
}

fn project_hand_card(
    card: &CardInstance,
    state: &crate::game::GameState,
    owner_seat: usize,
    viewer_seat: usize,
) -> HandCardView {
    if hand_card_visible(state, card, owner_seat, viewer_seat) {
        HandCardView::Known(known_card_in(card, Some(state)))
    } else {
        HandCardView::Hidden { id: card.id }
    }
}

fn known_card(card: &CardInstance) -> KnownCard {
    known_card_in(card, None)
}

fn known_card_in(card: &CardInstance, state: Option<&crate::game::GameState>) -> KnownCard {
    let cycling_cost = card
        .definition
        .keywords
        .iter()
        .find_map(|kw| {
            if let crate::card::Keyword::Cycling(c) = kw { Some(c.clone()) } else { None }
        })
        // Rhet-Tomb Mystic — a granted cycling cost shows too.
        .or_else(|| state.and_then(|st| st.granted_cycling_for(card.owner, card)))
        // Fluctuator — the label must show what the player will actually pay.
        .map(|mut c| {
            if let Some(st) = state {
                let discount = st.cycling_cost_reduction(card.controller);
                if discount > 0 {
                    c.reduce_generic(discount);
                }
            }
            c
        });
    let cycling_life = card.definition.keywords.iter().find_map(|kw| {
        if let crate::card::Keyword::CyclingLife(n) = kw { Some(*n) } else { None }
    });
    let landcycling_cost = card
        .definition
        .keywords
        .iter()
        .find_map(|kw| {
            // Typecycling rides the same client affordance (CR 702.29e).
            match kw {
                crate::card::Keyword::Landcycling(c, _) => Some(c.clone()),
                crate::card::Keyword::Typecycling(spec) => Some(spec.0.clone()),
                _ => None,
            }
        })
        // Battlefield-granted typecycling (Homing Sliver's slivercycling).
        .or_else(|| state.and_then(|st| st.granted_typecycling_for(card)).map(|(c, _)| c));
    let (modal_descriptions, modal_needs_target, modal_target_optional) =
        match modal_modes_of(&card.definition.effect) {
            Some(modes) => (
                modes.iter().map(mode_description).collect(),
                modes.iter().map(cursor_needs_target).collect(),
                modes.iter().map(|m| m.target_slot_optional(0, None)).collect(),
            ),
            None => (Vec::new(), Vec::new(), Vec::new()),
        };
    // The effective alt cost includes Fist of Suns' granted WUBRG (CR 118.9),
    // so the client offers the alt-cast affordance on every hand card.
    let alt_cost = state
        .and_then(|st| st.effective_alternative_cost(card.owner, card.id))
        .or_else(|| card.definition.alternative_cost.clone());
    // CR 902.5 / 315.5 — command-zone abilities (a Vanguard avatar's, a
    // face-up conspiracy's such as Sovereign's Realm) travel with the card
    // view so the client can activate them where they live. A hand card's
    // `from_hand` abilities (Sureshot Sower, channel, forecast) ride along
    // too; without them the client has no ability index or target flag.
    let in_hand = state.is_some_and(|st| {
        st.players.get(card.owner).is_some_and(|p| p.hand.iter().any(|c| c.id == card.id))
    });
    let zone_abilities: Vec<AbilityView> = if card.face_down {
        Vec::new()
    } else {
        project_abilities(card)
            .into_iter()
            .filter(|a| {
                card.definition
                    .activated_abilities
                    .get(a.index)
                    .is_some_and(|ab| ab.from_command_zone || (in_hand && ab.from_hand))
            })
            .collect()
    };
    KnownCard {
        zone_abilities,
        // Visibility is the caller's job — a face-down conspiracy is already
        // projected as `Hidden` to everyone but its controller (CR 315.7).
        agenda_names: [card.named_card.as_deref(), card.named_card_2.as_deref()]
            .into_iter()
            .flatten()
            .map(str::to_string)
            .collect(),
        id: card.id,
        name: card.definition.name.to_string(),
        cost: card.definition.cost.clone(),
        card_types: card.definition.card_types.clone(),
        needs_target: cursor_needs_target(&card.definition.effect),
        target_optional: card.definition.effect.target_slot_optional(0, None),
        has_alternative_cost: alt_cost.is_some(),
        alt_cost_needs_pitch: alt_cost.as_ref().is_some_and(|a| a.exile_filter.is_some()),
        alt_cost_label: alt_cost.as_ref().map(format_alt_cost_label).unwrap_or_default(),
        alt_cost_choice: state.filter(|_| in_hand).and_then(|st| {
            // Only a card with a printed alternative cost has a choice (CR
            // 118.9a); otherwise the granted cost *is* the effective one. A
            // granted cost the effective one already took (a cheaper Henzie
            // blitz over a printed blitz) is no second choice either.
            let effective = alt_cost.as_ref()?;
            card.definition.alternative_cost.as_ref()?;
            let granted = st.granted_alternative_cost_in(
                card.owner,
                crate::game::actions::AltCastZone::Hand,
                card.id,
            )?;
            let (printed, granted) = (named_alt_cost_label(effective), named_alt_cost_label(&granted));
            (printed != granted).then_some([printed, granted])
        }),
        alt_cost_available: alt_cost.as_ref().is_none_or(|a| {
            // Condition-gated alt costs (Prowl, Archive Trap) and
            // not-your-turn pitches grey out when unavailable; without a
            // GameState handle (command-zone views) report available.
            let Some(st) = state else { return true };
            let cond_ok = a.condition.as_ref().is_none_or(|c| {
                let ctx = crate::game::effects::EffectContext::for_ability(
                    crate::card::CardId(0),
                    card.owner,
                    None,
                );
                st.evaluate_predicate(c, &ctx)
            });
            // CR 702.48 — Offering greys out unless the caster controls a
            // creature of the offered type to sacrifice.
            let offering_ok = a.offering.as_ref().is_none_or(|filter| {
                st.battlefield.iter().any(|c| {
                    c.controller == card.owner
                        && c.definition.is_creature()
                        && st.evaluate_requirement_static(
                            filter,
                            &crate::game::types::Target::Permanent(c.id),
                            card.owner,
                            None,
                        )
                })
            });
            // A return-to-hand / sacrifice additional cost greys out unless the
            // caster controls enough matching permanents to pay it (Sneak needs
            // an unblocked attacker, Web-slinging a tapped creature, Fireblast
            // two Mountains).
            let controls_at_least = |filter: &crate::card::SelectionRequirement, n: u32| {
                st.battlefield
                    .iter()
                    .filter(|c| {
                        c.controller == card.owner
                            && st.evaluate_requirement_static(
                                filter,
                                &crate::game::types::Target::Permanent(c.id),
                                card.owner,
                                None,
                            )
                    })
                    .count() as u32
                    >= n
            };
            let return_ok = a
                .return_to_hand
                .as_ref()
                .is_none_or(|(f, n)| controls_at_least(f, *n));
            let sac_ok = a
                .sacrifice_permanents
                .as_ref()
                .is_none_or(|(f, n)| controls_at_least(f, *n));
            // Orim's Cure — the tapped creatures must actually be untapped.
            let tap_ok = a.tap_creatures.as_ref().is_none_or(|(filter, n)| {
                st.battlefield
                    .iter()
                    .filter(|c| {
                        c.controller == card.owner
                            && !c.tapped
                            && st.evaluate_requirement_static(
                                filter,
                                &crate::game::types::Target::Permanent(c.id),
                                card.owner,
                                None,
                            )
                    })
                    .count() as u32
                    >= *n
            });
            cond_ok
                && offering_ok
                && return_ok
                && sac_ok
                && tap_ok
                && !(a.not_your_turn_only && st.on_active_team(card.owner))
                && !(a.your_turn_only && !st.on_active_team(card.owner))
        }),
        back_face_name: card
            .definition
            .back_face
            .as_ref()
            .map(|b| b.name.to_string()),
        back_needs_target: card
            .definition
            .back_face
            .as_ref()
            .is_some_and(|b| b.effect.requires_target()),
        has_cycling: cycling_cost.is_some() || cycling_life.is_some(),
        cycling_cost_label: cycling_cost
            .as_ref()
            .map(format_mana_cost_for_label)
            .or_else(|| cycling_life.map(|n| format!("Pay {n} life")))
            .unwrap_or_default(),
        has_landcycling: landcycling_cost.is_some(),
        landcycling_cost_label: landcycling_cost
            .as_ref()
            .map(format_mana_cost_for_label)
            .unwrap_or_default(),
        modal_descriptions,
        modal_needs_target,
        modal_target_optional,
        saga_final_chapter: card
            .definition
            .saga_chapters
            .iter()
            .map(|(n, _)| *n)
            .max(),
        split_right_cost_label: card
            .definition
            .split
            .as_ref()
            .map(|sp| format_mana_cost_for_label(&sp.right.cost))
            .unwrap_or_default(),
        split_right_needs_target: card
            .definition
            .split
            .as_ref()
            .is_some_and(|sp| sp.right.effect.requires_target()),
        split_fusable: card.definition.split.as_ref().is_some_and(|sp| sp.fuse),
        split_fused_needs_target: card.definition.split.as_ref().is_some_and(|sp| {
            sp.fuse
                && (card.definition.effect.requires_target()
                    || sp.right.effect.requires_target())
        }),
        has_gift: card.definition.gift.is_some(),
        gift_label: card
            .definition
            .gift
            .as_ref()
            .map(|g| g.label.to_string())
            .unwrap_or_default(),
        gift_needs_target: card
            .definition
            .gift
            .as_ref()
            .is_some_and(|g| g.gifted_effect.requires_target()),
        has_convoke: card.definition.keywords.contains(&crate::card::Keyword::Convoke)
            || state.is_some_and(|st| st.spell_granted_convoke(card.owner, card)),
        has_improvise: card.definition.keywords.contains(&crate::card::Keyword::Improvise)
            || state.is_some_and(|st| st.spell_granted_improvise(card.owner, card)),
        has_waterbend: card.definition.waterbend.is_some(),
        waterbend_amount: card.definition.waterbend.as_ref().and_then(|wb| match wb.amount {
            crate::effect::Value::Const(n) => Some(n.max(0) as u32),
            _ => None, // waterbend {X}: amount is the chosen X
        }),
        has_omen: card.definition.omen.is_some(),
        omen_label: card
            .definition
            .omen
            .as_ref()
            .map(|o| o.name.to_string())
            .unwrap_or_default(),
        omen_needs_target: card
            .definition
            .omen
            .as_ref()
            .is_some_and(|o| o.effect.requires_target()),
        spree_mode_labels: match &card.definition.effect {
            crate::effect::Effect::Spree { modes } | crate::effect::Effect::Tiered { modes } => {
                modes
                    .iter()
                    .map(|m| format!("{} — {}", m.cost.summary(), mode_description(&m.effect)))
                    .collect()
            }
            _ => Vec::new(),
        },
        spree_single_mode: matches!(&card.definition.effect, crate::effect::Effect::Tiered { .. }),
        station_next_threshold: {
            let charges = card.counter_count(crate::card::CounterType::Charge);
            card.definition
                .station
                .iter()
                .map(|b| b.min)
                .filter(|&m| m > charges)
                .min()
        },
        station_charges: (!card.definition.station.is_empty())
            .then(|| card.counter_count(crate::card::CounterType::Charge)),
    }
}

/// Render a ManaCost as its `{2}{W}{B}` Oracle form for client labels, via
/// `ManaCost::summary`, except that an empty cost renders as "" rather than
/// `{0}` (callers such as the cycling label want a blank slot).
fn format_mana_cost_for_label(c: &crate::mana::ManaCost) -> String {
    if c.symbols.is_empty() {
        return String::new();
    }
    c.summary()
}

/// `format_alt_cost_label` led by the mechanic the cost belongs to, where
/// the cost says ("Dash {2}{R}", "Blitz {3}{R}"): what tells two alternative
/// costs of one card apart (`KnownCard::alt_cost_choice`).
fn named_alt_cost_label(a: &crate::card::AlternativeCost) -> String {
    let mechanic = if a.dash {
        "Dash"
    } else if a.blitz {
        "Blitz"
    } else if a.evoke_sacrifice {
        "Evoke"
    } else if a.sneak {
        "Sneak"
    } else if a.warp {
        "Warp"
    } else if a.freerunning {
        "Freerunning"
    } else if a.awaken {
        "Awaken"
    } else if a.emerge.is_some() {
        "Emerge"
    } else if a.offering.is_some() {
        "Offering"
    } else if a.impending > 0 {
        "Impending"
    } else {
        ""
    };
    let cost = format_alt_cost_label(a);
    match (mechanic, cost.is_empty()) {
        ("", _) => cost,
        (m, true) => m.to_string(),
        (m, false) => format!("{m} {cost}"),
    }
}

/// A player-facing label for an alternative cost: the mana plus any non-mana
/// riders (return-to-hand / sacrifice / pitch / life), so a {0}-mana cost like
/// Escape Detection's "return a blue creature" still reads in the cast prompt.
fn format_alt_cost_label(a: &crate::card::AlternativeCost) -> String {
    let mut parts: Vec<String> = Vec::new();
    let mana = format_mana_cost_for_label(&a.mana_cost);
    if !mana.is_empty() {
        parts.push(mana);
    }
    if let Some((_, n)) = &a.return_to_hand {
        parts.push(format!("Return {n}"));
    }
    if let Some((_, n)) = &a.sacrifice_permanents {
        parts.push(format!("Sacrifice {n}"));
    }
    if a.exile_from_graveyard_count > 0 {
        parts.push(format!("Exile {} from graveyard", a.exile_from_graveyard_count));
    }
    if a.exile_filter.is_some() {
        parts.push("Exile a card from hand".to_string());
    }
    if let Some((_, n)) = &a.tap_creatures {
        parts.push(format!("Tap {n} creature{}", if *n == 1 { "" } else { "s" }));
    }
    if a.life_cost > 0 {
        parts.push(format!("Pay {} life", a.life_cost));
    }
    if a.opponent_gains_life > 0 {
        parts.push(format!("Opponent gains {} life", a.opponent_gains_life));
    }
    if a.each_other_player_gains_life > 0 {
        parts.push(format!("Each other player gains {} life", a.each_other_player_gains_life));
    }
    parts.join(" + ")
}

fn graveyard_entry(
    card: &CardInstance,
    state: &GameState,
    seat: usize,
) -> GraveyardCardView {
    GraveyardCardView {
        id: card.id,
        name: card.definition.name.to_string(),
        card_types: card.definition.card_types.clone(),
        mana_cost: card.definition.cost.clone(),
        power: card.definition.base_power(),
        toughness: card.definition.base_toughness(),
        // Jump-start (CR 702.103) rides the flashback cast path at the card's
        // own cost (+ discard at cast time); Lier grants flashback (= mana
        // cost) to instants/sorceries in the graveyard. Catalyst Stone shifts
        // what is paid, so surface the adjusted cost.
        flashback_cost: card
            .definition
            .has_flashback()
            .cloned()
            .or_else(|| {
                (state.effective_jump_start(card, seat)
                    || card.definition.keywords.contains(&crate::card::Keyword::GraveyardCast))
                .then(|| card.definition.cost.clone())
            })
            .or_else(|| state.graveyard_flashback_grant(seat, card))
            .map(|mut c| {
                let (less, more) = state.flashback_cost_shift(seat, card);
                if more > 0 {
                    c.symbols.push(crate::mana::ManaSymbol::Generic(more));
                }
                if less > 0 {
                    c.reduce_generic(less);
                }
                c
            }),
        needs_target: cursor_needs_target(&card.definition.effect),
        retrace: state.effective_retrace(card, seat),
        escape: state.effective_escape(card, seat),
        bestow_cost: card.definition.has_bestow().cloned(),
        buyback_cost: card.definition.has_buyback().cloned(),
        disturb_cost: card.definition.keywords.iter().find_map(|k| match k {
            crate::card::Keyword::Disturb(c) => Some(c.clone()),
            _ => None,
        }),
        // CR 702.187 — Mayhem is castable only if this seat discarded the card
        // this turn (the same gate `cast_flashback` enforces).
        mayhem_cost: state.effective_mayhem_cost(seat, card).filter(|_| {
            state.players[seat].discarded_this_turn.contains(&card.id)
        }),
        harmonize_cost: card.definition.harmonize_cost().cloned(),
        scavenge_cost: state.effective_scavenge_cost(seat, card),
        // Printed then granted, so `index` is what `ActivateAbility` takes;
        // only the ones usable from here.
        abilities: {
            let granted = state.graveyard_granted_abilities(card.owner, card);
            let from_gy: Vec<bool> = card
                .definition
                .activated_abilities
                .iter()
                .chain(granted.iter())
                .map(|a| a.from_graveyard)
                .collect();
            project_abilities_with_granted(card, &granted, Some(state))
                .into_iter()
                .filter(|a| from_gy.get(a.index).copied().unwrap_or(false))
                .collect()
        },
    }
}

/// CR 702.122b/702.171c — sum of "crews/saddles as though its power were N
/// greater" bonuses applying to `cid`, computed from a battlefield slice (the
/// view layer has no `GameState`). Mirrors `GameState::crew_saddle_power_bonus`.
fn crew_saddle_power_bonus_in(cid: CardId, battlefield: &[CardInstance]) -> i32 {
    use crate::effect::StaticEffect;
    let Some(target) = battlefield.iter().find(|c| c.id == cid) else { return 0 };
    let mut bonus = 0;
    for src in battlefield {
        for sa in &src.definition.static_abilities {
            if let StaticEffect::CrewSaddlePowerBonus { applies_to, amount }
            | StaticEffect::CrewPowerBonus { applies_to, amount } = &sa.effect
                && let Some(affected) =
                    crate::game::selector_to_affected(applies_to, src)
                && crate::game::layers::affected_includes(&affected, src.id, target)
            {
                bonus += amount;
            }
        }
    }
    bonus
}


/// CR 615.7/615.8/615.9 — summarize the *protective* shields aimed at `who`:
/// the point budget they still soak (`None` only for a genuine blanket
/// "prevent all damage this turn"; `Some(0)` when there is no budget), how
/// many one-whole-instance shields are up, and which source colours/names
/// they're restricted to.
#[derive(Default)]
struct PreventionSummary {
    remaining: Option<u32>,
    colors: Vec<crate::mana::Color>,
    next_instances: u32,
    source_names: Vec<String>,
}

fn summarize_prevention(
    state: &crate::game::GameState,
    who: crate::game::types::PreventionTarget,
) -> PreventionSummary {
    let mut out = PreventionSummary { remaining: Some(0), ..Default::default() };
    for s in state.turn.prevention_shields.iter().filter(|s| s.target == who && !s.destroy) {
        match (s.remaining, s.one_event) {
            // CR 615.8 — a "next instance" shield has no point budget; it is
            // not the blanket "prevent all damage this turn" that `None` alone
            // would otherwise read as.
            (None, true) => out.next_instances = out.next_instances.saturating_add(1),
            (None, false) => out.remaining = None,
            (Some(n), _) => out.remaining = out.remaining.map(|acc| acc.saturating_add(n)),
        }
        if let Some(c) = s.source_color
            && !out.colors.contains(&c)
        {
            out.colors.push(c);
        }
        if let Some(name) = s
            .source
            .and_then(|id| state.find_card_anywhere(id))
            .map(|c| c.definition.name.to_string())
            && !out.source_names.contains(&name)
        {
            out.source_names.push(name);
        }
    }
    out
}

/// A permanent's printed P/T plus its counters: what it would be with no
/// continuous effect and no pump.
fn counted_pt(card: &CardInstance) -> (i32, i32) {
    (
        card.power().saturating_sub(card.power_bonus).saturating_sub(card.perm_power_bonus),
        card.toughness().saturating_sub(card.toughness_bonus).saturating_sub(card.perm_toughness_bonus),
    )
}

/// "Equip {2}", "Fortify {3}": what `card` offers to be moved for.
fn equip_label_of(card: &CardInstance, state: &GameState) -> Option<String> {
    let d = &card.definition;
    if let Some(c) = d.has_fortify() {
        return Some(format!("Fortify {}", c.summary()));
    }
    let printed = d.has_equip().or(d.equip_filtered_cost.as_ref().map(|(_, c)| c)).filter(|_| d.is_equipment()).cloned();
    printed.or_else(|| state.granted_equipment(card).map(|(c, _)| c)).map(|c| format!("Equip {}", c.summary()))
}

fn project_permanent(
    card: &CardInstance,
    computed: &[crate::game::layers::ComputedPermanent],
    attacking: &[CardId],
    block_map: &[(CardId, CardId)],
    viewer_seat: usize,
    state: &crate::game::GameState,
) -> PermanentView {
    use crate::game::types::PreventionTarget;
    let battlefield = &state.battlefield;
    let cp = computed.iter().find(|c| c.id == card.id);
    let has_prevention_shield = state
        .turn
        .prevention_shields
        .iter()
        .any(|s| s.target == PreventionTarget::Permanent(card.id) && !s.destroy);
    let prevention = summarize_prevention(state, PreventionTarget::Permanent(card.id));
    let doomed_next_damage = state
        .turn
        .prevention_shields
        .iter()
        .any(|s| s.target == PreventionTarget::Permanent(card.id) && s.destroy);
    PermanentView {
        stored_die_results: card.stored_die_results.clone(),
        id: card.id,
        name: card.definition.name.to_string(),
        controller: card.controller,
        owner: card.owner,
        card_types: cp
            .map(|c| c.card_types().to_vec())
            .unwrap_or_else(|| card.definition.card_types.clone()),
        tapped: card.tapped,
        damage: card.damage,
        dealt_damage_this_turn: card.dealt_damage_this_turn,
        summoning_sick: card.summoning_sick,
        power: cp.map(|c| c.power).unwrap_or_else(|| card.power()),
        toughness: cp.map(|c| c.toughness).unwrap_or_else(|| card.toughness()),
        base_power: card.definition.base_power(),
        base_toughness: card.definition.base_toughness(),
        pt_shares: Vec::new(),
        stickers: card
            .stickers
            .iter()
            .map(|(id, _)| *id)
            .chain(card.borrowed_stickers.iter().copied())
            .map(crate::sticker::sticker_label)
            .collect(),
        unstickered_name: card
            .definition
            .unstickered
            .as_ref()
            .filter(|(under, _)| under.name != card.definition.name)
            .map(|(under, _)| under.name.to_string()),
        keywords: cp
            .map(|c| c.keywords().to_vec())
            .unwrap_or_else(|| card.definition.keywords.clone()),
        counters: card.counters.iter().map(|(k, v)| (*k, *v)).collect(),
        attached_to: card.attached_to,
        is_token: card.is_token,
        station_next_threshold: {
            let charges = card.counter_count(crate::card::CounterType::Charge);
            card.definition
                .station
                .iter()
                .map(|b| b.min)
                .filter(|&m| m > charges)
                .min()
        },
        sector: card.sector.map(|s| s.label().to_string()),
        sprocket: (card.sprocket != 0).then_some(card.sprocket),
        station_charges: (!card.definition.station.is_empty())
            .then(|| card.counter_count(crate::card::CounterType::Charge)),
        attacking: attacking.contains(&card.id),
        blocking_attackers: block_map
            .iter()
            .filter_map(|(b, a)| (*b == card.id).then_some(*a))
            .collect(),
        abilities: project_abilities_with_granted(
            card,
            &state.granted_abilities_for(card.id),
            Some(state),
        ),
        loyalty_abilities: project_loyalty_abilities(state, card),
        loyalty_uses_remaining: card.definition.is_planeswalker().then(|| {
            state.loyalty_uses_allowed(card).saturating_sub(u32::from(card.loyalty_uses_this_turn)).min(255) as u8
        }),
        triggered_ability_labels: project_triggered_ability_labels(card),
        static_ability_labels: project_static_ability_labels(card),
        activated_ability_labels: project_activated_ability_labels(card),
        has_stun_counters: card.counter_count(crate::card::CounterType::Stun) > 0,
        wont_untap: state.untap_prevented_by_static(card.id),
        cant_attack_this_turn: card.attack_ban == crate::card::AttackBan::Active
            || (card.attacked_last_turn
                && state
                    .computed_permanent(card.id)
                    .is_some_and(|cp| {
                        cp.keywords().contains(&crate::card::Keyword::CantAttackIfAttackedLastTurn)
                    })),
        attack_toll: state
            .computed_permanent(card.id)
            .map(|cp| state.attack_block_keyword_tax(card.id, cp.keywords(), true))
            .unwrap_or(0),
        has_finality_counters: card.counter_count(crate::card::CounterType::Finality) > 0,
        dies_to_exile: card.definition.dies_to_exile,
        has_shield_counters: card.counter_count(crate::card::CounterType::Shield) > 0,
        has_prevention_shield,
        prevention_remaining: prevention.remaining,
        prevention_source_colors: prevention.colors.clone(),
        prevention_next_instances: prevention.next_instances,
        prevention_source_names: prevention.source_names.clone(),
        damage_prevented_as_source: state.source_damage_fully_prevented(card.id),
        doomed_next_damage,
        goaded: state.is_goaded(card),
        assigns_no_combat_damage: state.assigns_no_combat_damage(card.id),
        pinned_in_phase: state
            .computed_permanent(card.id)
            .is_some_and(|cp| {
                cp.keywords().contains(&crate::card::Keyword::Phasing)
                    && cp.keywords().contains(&crate::card::Keyword::CantPhaseOut)
            }),
        must_block: card.must_block.is_some(),
        attack_mandated: state
            .attack_mandate_for(card.controller)
            .is_some_and(|chosen| chosen.contains(&card.id)),
        attack_benched: state
            .attack_mandate_for(card.controller)
            .is_some_and(|chosen| !chosen.contains(&card.id) && card.definition.is_creature()),
        monstrous: card.monstrous,
        suspected: card.suspected,
        renowned: card.renowned,
        case_solved: card.definition.case.is_some().then_some(card.case_solved),
        class_level: card.definition.is_class().then_some(card.class_level),
        room_doors: card
            .definition
            .room
            .as_deref()
            .map(|r| {
                vec![
                    (r.left.name.clone(), card.unlocked_doors & 0b01 != 0),
                    (r.right.name.clone(), card.unlocked_doors & 0b10 != 0),
                ]
            })
            .unwrap_or_default(),
        detained: card.detained_by.is_some(),
        untap_locked: card.untap_locked_by.is_some(),
        impending_counters: {
            let n = card.counter_count(crate::card::CounterType::Time);
            let is_impending = card
                .definition
                .keywords
                .iter()
                .any(|k| matches!(k, crate::card::Keyword::Impending(_)));
            (is_impending && n > 0).then_some(n)
        },
        squad_count: (card.squad_count > 0).then_some(card.squad_count),
        pt_modified: {
            let cp_power = cp.map(|c| c.power).unwrap_or_else(|| card.power());
            let cp_toughness = cp.map(|c| c.toughness).unwrap_or_else(|| card.toughness());
            // Creatures and Vehicles (CR 208.3; a `*`-power Vehicle like
            // Lumbering Worldwagon shifts with the board) carry a P/T box,
            // flagged when live differs from base. Uses the *computed* type so
            // an animated permanent (Gideon Blackblade, manlands) shows one.
            let live_creature = cp
                .map(|c| c.card_types().contains(&crate::card::CardType::Creature))
                .unwrap_or_else(|| card.definition.is_creature());
            let has_pt_box = live_creature
                || card.definition.subtypes.artifact_subtypes
                    .contains(&crate::card::ArtifactSubtype::Vehicle);
            has_pt_box
                && (cp_power != card.definition.base_power()
                    || cp_toughness != card.definition.base_toughness())
        },
        mana_cost_display: format_mana_cost(&card.definition.cost),
        creature_types: card
            .definition
            .subtypes
            .creature_types
            .iter()
            .map(|ct| ct.label())
            .collect(),
        // Generic-mana Ward cost for the client UI; non-mana Ward variants
        // (life / discard / sacrifice) read 0.
        ward_cost: card.definition.keywords.iter().find_map(|kw| {
            match kw {
                crate::card::Keyword::Ward(crate::card::WardCost::Mana(c))
                | crate::card::Keyword::Ward(crate::card::WardCost::ManaAndLife(c, _)) => {
                    Some(c.cmc())
                }
                _ => None,
            }
        }).unwrap_or(0),
        ward_label: card.definition.keywords.iter().find_map(|kw| {
            let crate::card::Keyword::Ward(w) = kw else { return None };
            // Plain generic-mana Ward is already carried by `ward_cost`.
            if matches!(w, crate::card::WardCost::Mana(_)) {
                return None;
            }
            Some(w.label())
        }).unwrap_or_default(),
        mana_value: card.definition.cost.cmc(),
        // Computed supertypes so a continuous Legendary grant (Leyline of
        // Singularity, the Ring's emblem) surfaces in the client, matching the
        // legend-rule SBA (CR 704.5j / 613.1c).
        is_legendary: cp
            .map(|c| c.supertypes().contains(&crate::card::Supertype::Legendary))
            .unwrap_or_else(|| {
                card.definition.supertypes.contains(&crate::card::Supertype::Legendary)
            }),
        has_plus_one_counters: card.counter_count(crate::card::CounterType::PlusOnePlusOne) > 0,
        has_minus_one_counters: card.counter_count(crate::card::CounterType::MinusOneMinusOne) > 0,
        total_counter_count: card.counter_sum(),
        keyword_counters: card.keyword_counters
            .iter()
            .filter(|(_, n)| **n > 0)
            .map(|(k, n)| (k.clone(), *n))
            .collect(),
        shield_counter_count: card.counter_count(crate::card::CounterType::Shield),
        stun_counter_count: card.counter_count(crate::card::CounterType::Stun),
        finality_counter_count: card.counter_count(crate::card::CounterType::Finality),
        regeneration_shields: card.regeneration_shields,
        abilities_locked: state.abilities_locked_this_turn.contains(&card.id)
            || (state.combat_spell_lock_active()
                && card.definition.activated_abilities.iter().any(|a| {
                    !crate::game::actions::is_mana_ability(&a.effect)
                })),
        cant_regenerate: card.cant_regenerate_this_turn,
        is_flagbearer: cp
            .map(|c| c.subtypes().creature_types.as_slice())
            .unwrap_or(&card.definition.subtypes.creature_types)
            .contains(&crate::card::CreatureType::Flagbearer),
        equippable: equip_label_of(card, state).is_some(),
        equip_label: equip_label_of(card, state).unwrap_or_default(),
        equip_token_cost: card.definition.equip_token_cost.clone(),
        // Kotori's "Vehicles you control have crew 2" too.
        crew_value: state.effective_crew_cost(card.id).unwrap_or(0),
        saddle_value: state.effective_saddle_cost(card.id).unwrap_or(0),
        reconfigurable: card.definition.has_reconfigure().is_some(),
        crew_power_bonus: crew_saddle_power_bonus_in(card.id, battlefield),
        saddled: card.saddled,
        crewed_count: card.crewed_by.len() as u32,
        marked_lethal: {
            let tough = cp.map(|c| c.toughness).unwrap_or_else(|| card.toughness());
            let indestructible = cp
                .map(|c| c.keywords().contains(&crate::card::Keyword::Indestructible))
                .unwrap_or_else(|| card.has_keyword(&crate::card::Keyword::Indestructible));
            card.definition.is_creature()
                && !indestructible
                && tough > 0
                && card.damage as i32 >= tough
        },
        named_card: card.named_card.clone(),
        chosen_color: card.chosen_color,
        // "Secretly choose …" stays hidden from everyone but its controller
        // until the card's own reveal cost is paid.
        chosen_creature_type: card
            .chosen_creature_type
            .filter(|_| !card.definition.secret_chosen_type || card.controller == viewer_seat)
            .map(|ct| format!("{ct:?}")),
        // CR 614 — the Siege-cycle mode label, read from the definition's
        // `enter_modes` by the recorded index.
        chosen_mode_label: card.chosen_mode.and_then(|i| {
            card.definition
                .enter_modes
                .as_ref()
                .and_then(|m| m.get(i as usize))
                .map(|m| m.label.to_string())
        }),
        // Auras / Equipment / Fortifications attached to this permanent.
        attachments: battlefield
            .iter()
            .filter(|o| o.attached_to == Some(card.id))
            .map(|o| o.definition.name.to_string())
            .collect(),
        // CR 301.5 / 303 — the host this permanent is attached to, by name.
        attached_to_name: card.attached_to.and_then(|host| {
            battlefield
                .iter()
                .find(|o| o.id == host)
                .map(|o| o.definition.name.to_string())
        }),
        // CR 303.4a — an "enchant player" Aura anchors to a seat instead.
        attached_to_player: card.attached_to_player,
        // The permanent whose ability minted this token, by name.
        created_by_name: card.created_by.and_then(|src| {
            battlefield.iter().find(|o| o.id == src).map(|o| o.definition.name.to_string())
        }),
        // CR 702.95 — Soulbond partner (only while still on the battlefield).
        soulbond_partner: card
            .soulbond_partner
            .filter(|p| battlefield.find_by_id(*p).is_some()),
        saga_final_chapter: card
            .definition
            .saga_chapters
            .iter()
            .map(|(n, _)| *n)
            .max(),
        // CR 712 — DFC / transform UI hints. A transformed permanent's active
        // definition is the back face, so it always carries a `front_face`.
        has_other_face: card.definition.back_face.is_some() || card.front_face.is_some(),
        transformed: card.transformed,
        // CR 708 — face-down permanents render as a 2/2 card back; only the
        // controller may peek at the real card's identity (708.2).
        face_down: card.face_down && card.face_up_def.is_some(),
        // CR 708.2 — the controller always knows; another seat only after a
        // "look at target face-down creature" effect (Aven Soulgazer).
        face_down_name: (card.face_down
            && (card.controller == viewer_seat
                || state.face_down_revealed_to.contains(&(card.id, viewer_seat))
                || sees_their_face_down(state, viewer_seat)))
        .then(|| card.face_up_def.as_ref().map(|d| d.name.to_string()))
        .flatten(),
        // SOS Prepare — surface the inset spell so the client can offer
        // "Cast <name> {cost}" on a prepared creature.
        prepare_spell_name: card
            .definition
            .prepare_spell
            .as_ref()
            .map(|p| p.name.to_string()),
        prepare_cost_label: card
            .definition
            .prepare_spell
            .as_ref()
            .map(|p| format_mana_cost_for_label(&p.cost))
            .unwrap_or_default(),
        prepare_needs_target: card
            .definition
            .prepare_spell
            .as_ref()
            .is_some_and(|p| cursor_needs_target(&p.effect)),
        // SOS Prepare — a modal inset spell (Rejoinder's "tap / untap /
        // neither") needs the same mode picker a modal hand card gets.
        prepare_modes: card
            .definition
            .prepare_spell
            .as_ref()
            .and_then(|p| modal_modes_of(&p.effect))
            .map(|modes| modes.iter().map(mode_description).collect())
            .unwrap_or_default(),
        prepare_mode_needs_target: card
            .definition
            .prepare_spell
            .as_ref()
            .and_then(|p| modal_modes_of(&p.effect))
            .map(|modes| modes.iter().map(cursor_needs_target).collect())
            .unwrap_or_default(),
        // CR 708.7 — what it costs the viewer to unmask this permanent.
        turn_up_cost_label: (card.face_down && card.controller == viewer_seat)
            .then(|| state.turn_up_mana_cost(viewer_seat, card.id, 0))
            .flatten()
            .map(|c| {
                let label = format_mana_cost_for_label(&c);
                if label.is_empty() { "{0}".to_string() } else { label }
            }),
        creature_subtypes: cp
            .map(|c| c.subtypes().creature_types.clone())
            .unwrap_or_else(|| card.definition.subtypes.creature_types.clone()),
        lost_all_abilities: cp.is_some_and(|c| c.lost_all_abilities),
        // CR 105.2: off the battlefield the printed colour — `printed_color_set`
        // also honours devoid and "is all colors" (pips + indicator alone did not).
        colors: cp
            .map(|c| c.colors.to_vec())
            .unwrap_or_else(|| card.printed_color_set().to_vec()),
        // CR 700.9 — mirrors the engine's `R::IsModified` (eval.rs): counters,
        // an attached Equipment, or an Aura the controller controls.
        modified: card.counters.values().any(|&n| n > 0)
            || battlefield.iter().any(|o| {
                o.attached_to == Some(card.id)
                    && (o.definition.is_artifact()
                        || (o.definition.is_enchantment() && o.controller == card.controller))
            }),
        can_attack_despite_defender: state.ignores_defender_for_attack(card),
        goaded_by: state.goaders(card).to_vec(),
        attack_target: state.attack_for(card.id).map(|a| a.target),
        defending_player: state
            .attack_for(card.id)
            .and_then(|a| state.defender_for(a.target)),
        protected_by: card.protected_by,
    }
}

/// The printed `StaticAbility.description` strings (Oracle wording) for the
/// client tooltip; empty for cards without statics.
fn project_static_ability_labels(card: &CardInstance) -> Vec<String> {
    let mut out: Vec<String> = card
        .definition
        .static_abilities
        .iter()
        .map(|s| s.description.to_string())
        .filter(|d| !d.is_empty())
        .collect();
    // Activated abilities an Equipment grants to the creature it's attached to
    // (CR 702.6e — `EquipBonus.activated_abilities`, Wrench's "{3}, {T}: Tap
    // target creature"). Surface them on the Equipment's own tooltip so the
    // grant is visible; they activate off the equipped creature by index.
    if let Some(bonus) = &card.definition.equipped_bonus {
        for a in &bonus.activated_abilities {
            out.push(format!(
                "Equipped: {}: {}",
                ability_cost_label(a),
                ability_effect_label(&a.effect)
            ));
        }
    }
    // CR 603.8 steal-penalty (Bronze Bombshell) lives on a top-level field, not
    // a static ability, so surface it explicitly for the tooltip.
    if let Some(dmg) = card.definition.sacrifice_and_burn_when_stolen {
        out.push(format!(
            "If a player other than its owner controls this, they sacrifice it and it deals {dmg} damage to them"
        ));
    }
    out
}

/// Generate one-line "cost: effect" summaries per activated ability for the
/// client tooltip (the activated analogue of `project_triggered_ability_labels`),
/// so a hover shows "{2}{T}: Draw a card" without opening the detail panel.
/// Skips plain mana abilities (their effect is already the mana line).
fn project_activated_ability_labels(card: &CardInstance) -> Vec<String> {
    card.definition
        .activated_abilities
        .iter()
        .filter(|a| !matches!(a.effect, Effect::AddMana { .. }))
        .map(|a| {
            let cost = ability_cost_label(a);
            let eff = ability_effect_label(&a.effect);
            if cost.is_empty() {
                eff.to_string()
            } else {
                format!("{cost}: {eff}")
            }
        })
        .collect()
}

/// One-line summary per triggered ability for the client tooltip, "Event:
/// Effect" ("ETB: Draw a card", "Magecraft: Drain 1"): the prefix from
/// `trigger_event_label`, the body from `ability_effect_label`.
fn project_triggered_ability_labels(card: &CardInstance) -> Vec<String> {
    // Printed triggers plus any an Equipment grants to the creature it's
    // attached to (CR 702.6e — `EquipBonus.triggered_abilities`, the Sword
    // cycle's combat-damage riders), so the tooltip shows the full set.
    let granted = card
        .definition
        .equipped_bonus
        .as_ref()
        .map(|b| b.triggered_abilities.as_slice())
        .unwrap_or(&[]);
    card.definition
        .triggered_abilities
        .iter()
        .chain(granted)
        .map(|t| {
            let evt = trigger_event_label(&t.event);
            let eff = ability_effect_label(&t.effect);
            if evt.is_empty() {
                eff.to_string()
            } else {
                format!("{evt}: {eff}")
            }
        })
        .collect()
}

/// Short label for a trigger event-spec, the prefix in
/// `project_triggered_ability_labels`. "" for unrecognized kinds, so the
/// caller falls back to the bare effect label.
enum SpellCastKind {
    InstantOrSorcery,
    Creature,
    Other,
}

/// Classify a "whenever you cast a spell" trigger by the card-type gate in its
/// filter, so the client chip reads "Magecraft" only for the instant/sorcery
/// gate and "Creature cast" for a creature gate (Halcyon Glaze).
fn spellcast_filter_kind(filter: Option<&crate::card::Predicate>) -> SpellCastKind {
    use crate::card::{CardType, Predicate, SelectionRequirement as R};
    fn req_mentions(r: &R, ct: &CardType) -> bool {
        match r {
            R::HasCardType(c) => c == ct,
            R::Creature if matches!(ct, CardType::Creature) => true,
            R::And(a, b) | R::Or(a, b) => req_mentions(a, ct) || req_mentions(b, ct),
            _ => false,
        }
    }
    fn pred_kind(p: &Predicate) -> SpellCastKind {
        match p {
            Predicate::EntityMatches { filter, .. } => {
                if req_mentions(filter, &CardType::Instant)
                    || req_mentions(filter, &CardType::Sorcery)
                {
                    SpellCastKind::InstantOrSorcery
                } else if req_mentions(filter, &CardType::Creature) {
                    SpellCastKind::Creature
                } else {
                    SpellCastKind::Other
                }
            }
            Predicate::All(parts) => parts
                .iter()
                .map(pred_kind)
                .find(|k| !matches!(k, SpellCastKind::Other))
                .unwrap_or(SpellCastKind::Other),
            _ => SpellCastKind::Other,
        }
    }
    filter.map(pred_kind).unwrap_or(SpellCastKind::Other)
}

fn trigger_event_label(event: &crate::card::EventSpec) -> &'static str {
    use crate::card::{EventKind, EventScope};
    // "Whenever you cast a [kind] spell" — distinguish magecraft (instant or
    // sorcery) from a creature-cast trigger (Halcyon Glaze) by inspecting the
    // filter's card-type gate instead of assuming any filter means magecraft.
    if matches!(event.kind, EventKind::SpellCast)
        && matches!(event.scope, EventScope::YourControl)
    {
        return match spellcast_filter_kind(event.filter.as_ref()) {
            SpellCastKind::InstantOrSorcery => "Magecraft",
            SpellCastKind::Creature => "Creature cast",
            SpellCastKind::Other => "Spell cast",
        };
    }
    // "Whenever this becomes the target of a [filter] spell or ability" — the
    // plain "Becomes target" label hides the restriction that decides whether
    // the trigger fires at all (Fugitive Druid's Aura spells).
    if matches!(event.kind, EventKind::BecameTarget)
        && let Some(causer) = event.causer_filter.as_ref()
    {
        use crate::card::{EnchantmentSubtype, SelectionRequirement as R};
        return match causer {
            R::HasEnchantmentSubtype(EnchantmentSubtype::Aura) => "Targeted by Aura",
            R::Creature => "Targeted by creature",
            R::Artifact => "Targeted by artifact",
            R::Enchantment => "Targeted by enchantment",
            _ => "Targeted (filtered)",
        };
    }
    match (&event.kind, event.scope) {
        (EventKind::EntersBattlefield, EventScope::SelfSource) => "ETB",
        (EventKind::EntersBattlefield, EventScope::AnotherOfYours) => "Another ETB",
        (EventKind::EntersBattlefield, EventScope::AnyPlayer) => "Any ETB",
        (EventKind::CreatureDied, EventScope::SelfSource) => "Dies",
        (EventKind::CreatureDied, EventScope::AnotherOfYours) => "Other dies",
        (EventKind::CreatureDied, EventScope::YourControl) => "Your creature dies",
        (EventKind::CreatureDied, EventScope::AnyPlayer) => "Creature dies",
        (EventKind::CreatureSacrificed, EventScope::SelfSource) => "Sacrificed",
        (EventKind::CreatureSacrificed, EventScope::YourControl) => "You sacrifice",
        (EventKind::PermanentSacrificed, EventScope::YourControl) => "You sacrifice",
        (EventKind::PermanentLeavesBattlefield, _) => "Leaves bf",
        (EventKind::Attacks, EventScope::SelfSource) => "Attacks",
        (EventKind::Attacks, EventScope::YourControl) => "You attack",
        (EventKind::Attacks, EventScope::AnotherOfYours) => "Another attacks",
        (EventKind::Blocks, EventScope::SelfSource) => "Blocks",
        (EventKind::BlocksNOrMore(_), EventScope::SelfSource) => "Blocks 2+",
        (EventKind::BecomesBlockedByNOrMore(_), EventScope::SelfSource) => "Blocked by 2+",
        (EventKind::BecomesBlocked, EventScope::SelfSource) => "Becomes blocked",
        (EventKind::AttacksAndIsntBlocked, EventScope::SelfSource) => "Unblocked",
        (EventKind::CardCycled, EventScope::SelfSource) => "Cycle",
        (EventKind::CardCycled, EventScope::YourControl) => "You cycle",
        (EventKind::CardDrawn, EventScope::YourControl) => "On draw",
        (EventKind::CardDrawn, EventScope::SelfSource) => "On self-draw",
        (EventKind::CardDiscarded, EventScope::YourControl) => "On discard",
        (EventKind::LifeGained, EventScope::YourControl) => "On lifegain",
        (EventKind::LifeGained, EventScope::AnyPlayer) => "Any lifegain",
        (EventKind::LifeLost, EventScope::YourControl) => "On life loss",
        (EventKind::LifeLost, EventScope::OpponentControl) => "Opp life loss",
        (EventKind::DealsCombatDamageToPlayer, EventScope::SelfSource) => "Combat dmg",
        (EventKind::DealsCombatDamageToPlayer, EventScope::YourControl) => "Your combat dmg",
        (EventKind::DealsCombatDamageToPlaneswalker, EventScope::SelfSource) => "Combat dmg to PW",
        (EventKind::DealsCombatDamageToPlaneswalker, EventScope::YourControl) => "Your combat dmg to PW",
        (EventKind::Performed(crate::effect::KeywordAct::DamagedNoncreature), _) => "Dmg to PW or battle",
        (EventKind::ControllerDealtCombatDamage, EventScope::SelfSource) => "You're hit",
        (EventKind::DealsCombatDamageToCreature, EventScope::SelfSource) => "Combat dmg to crea",
        (EventKind::YourInstantOrSorceryDealtDamage, _) => "Your spell deals dmg",
        (EventKind::YourInstantOrSorceryDealtDamageToPlayer, _) => "Your spell hits a player",
        (EventKind::LandPlayed, EventScope::YourControl) => "Landfall",
        (EventKind::LandPlayed, EventScope::AnyPlayer) => "Any landfall",
        (EventKind::SpellCast, EventScope::OpponentControl) => "Opp casts",
        (EventKind::SpellCast, EventScope::AnyPlayer) => "Any cast",
        (EventKind::TurnBegins, _) => "Turn begins",
        (EventKind::CardLeftGraveyard, EventScope::YourControl) => "GY leaves",
        (EventKind::CardLeftGraveyard, EventScope::AnyPlayer) => "Any GY leave",
        (EventKind::CounterAdded(_), EventScope::SelfSource) => "On counter",
        (EventKind::CounterAdded(_), EventScope::YourControl) => "On any counter",
        (EventKind::AbilityActivated, _) => "Ability activated",
        (EventKind::AbilityActivatedWith(crate::effect::ActivationTrait::Exhaust), _) => "Exhaust activated",
        (EventKind::AbilityActivatedWith(crate::effect::ActivationTrait::Adapt), _) => "Adapt activated",
        (EventKind::BecameTarget, EventScope::SelfSource) => "Becomes target",
        (EventKind::Blocks, EventScope::AnotherOfYours) => "Another blocks",
        // CR 509 — a creature *you control* becomes blocked (the attacker side,
        // e.g. Tattered Ratter's "whenever a Rat you control becomes blocked").
        (EventKind::BecomesBlocked, EventScope::YourControl) => "Yours blocked",
        (EventKind::PermanentSacrificed, EventScope::SelfSource) => "Self sac",
        (EventKind::PermanentSacrificed, EventScope::AnyPlayer) => "Any sac",
        (EventKind::CreatureSacrificed, EventScope::AnyPlayer) => "Any creature sac",
        (EventKind::CardDrawn, EventScope::AnyPlayer) => "Any draw",
        (EventKind::CardDiscarded, EventScope::AnyPlayer) => "Any discard",
        (EventKind::CardDiscarded, EventScope::SelfSource) => "Self discard",
        (EventKind::LifeGained, EventScope::SelfSource) => "Self gains life",
        (EventKind::LifeLost, EventScope::SelfSource) => "Self loses life",
        (EventKind::LifeLost, EventScope::AnyPlayer) => "Any life loss",
        (EventKind::Attacks, EventScope::AnyPlayer) => "Any attacks",
        (EventKind::Attacks, EventScope::OpponentControl) => "Opp attacks",
        (EventKind::AttacksAndIsntBlocked, EventScope::YourControl) => "Your unblocked",
        (EventKind::StepBegins(crate::game::types::TurnStep::Untap), _) => "Untap step",
        (EventKind::StepBegins(crate::game::types::TurnStep::Upkeep), _) => "Upkeep",
        (EventKind::StepBegins(crate::game::types::TurnStep::Draw), _) => "Draw step",
        (EventKind::StepBegins(crate::game::types::TurnStep::PreCombatMain), _) => "Main 1",
        (EventKind::StepBegins(crate::game::types::TurnStep::BeginCombat), _) => "Begin combat",
        (EventKind::StepBegins(crate::game::types::TurnStep::PostCombatMain), _) => "Main 2",
        (EventKind::StepBegins(crate::game::types::TurnStep::End), _) => "End step",
        (EventKind::StepBegins(_), _) => "Step",
        (EventKind::SpellCast, EventScope::SelfSource) => "On cast",
        (EventKind::SpellCountered, EventScope::YourControl) => "You counter",
        (EventKind::SpellCountered, EventScope::OpponentControl) => "Opp counters",
        (EventKind::SpellCountered, EventScope::AnyPlayer) => "Any counter",
        (EventKind::LifeGained, EventScope::FromYourGraveyard) => "Lifegain (gy)",
        (EventKind::LandPlayed, EventScope::FromYourGraveyard) => "Landfall (gy)",
        (EventKind::LandPlayed, EventScope::OpponentControl) => "Opp landfall",
        (EventKind::CreatureDied, EventScope::OpponentControl) => "Opp creature dies",
        (EventKind::EntersBattlefield, EventScope::YourControl) => "Your ETB",
        (EventKind::EntersBattlefield, EventScope::OpponentControl) => "Opp ETB",
        // Batch 167: EventKind × EventScope pairs that used to hit the `""`
        // catch-all and render as an empty tooltip.
        (EventKind::Blocks, EventScope::AnyPlayer) => "Any blocks",
        (EventKind::Blocks, EventScope::YourControl) => "You block",
        (EventKind::Blocks, EventScope::OpponentControl) => "Opp blocks",
        (EventKind::BecomesBlocked, EventScope::OpponentControl) => "Opp blocked",
        (EventKind::BecomesBlocked, EventScope::AnyPlayer) => "Any blocked",
        (EventKind::DealsCombatDamageToPlayer, EventScope::OpponentControl) => "Opp combat dmg",
        (EventKind::DealsCombatDamageToPlayer, EventScope::AnyPlayer) => "Any combat dmg",
        (EventKind::DealsCombatDamageToCreature, EventScope::YourControl) => "Your combat dmg crea",
        (EventKind::DealsCombatDamageToCreature, EventScope::AnyPlayer) => "Any combat dmg crea",
        (EventKind::CardCycled, EventScope::AnyPlayer) => "Any cycle",
        (EventKind::CardCycled, EventScope::OpponentControl) => "Opp cycle",
        (EventKind::CardLeftGraveyard, EventScope::SelfSource) => "Self GY leave",
        (EventKind::CardLeftGraveyard, EventScope::OpponentControl) => "Opp GY leave",
        (EventKind::CounterAdded(_), EventScope::AnyPlayer) => "Any counter",
        (EventKind::CounterAdded(_), EventScope::OpponentControl) => "Opp counter",
        (EventKind::BecameTarget, EventScope::YourControl) => "You target",
        (EventKind::BecameTarget, EventScope::OpponentControl) => "Opp targets",
        (EventKind::BecameTarget, EventScope::AnyPlayer) => "Any targets",
        (EventKind::CreatureSacrificed, EventScope::OpponentControl) => "Opp creature sac",
        (EventKind::PermanentSacrificed, EventScope::OpponentControl) => "Opp permanent sac",
        // "Put into a graveyard from the battlefield" observers (CR 700.4) —
        // used by equip-granted death watchers (Tarrian's Soulcleaver) and
        // graveyard-matters payoffs.
        (EventKind::PutIntoGraveyard, EventScope::SelfSource) => "Put into GY",
        (EventKind::PutIntoGraveyard, EventScope::YourControl) => "Yours to GY",
        (EventKind::PutIntoGraveyard, EventScope::OpponentControl) => "Opp to GY",
        (EventKind::PutIntoGraveyard, EventScope::AnyPlayer) => "Any to GY",
        (EventKind::LandPutIntoGraveyard, _) => "Land to GY",
        // Enrage (CR 702.130) — "Whenever this creature is dealt damage."
        (EventKind::DealsDamageToCreature, _) => "Damages a creature",
        (EventKind::DealsDamageToPlayer, _) => "Damages a player",
        (EventKind::DealsCombatDamage, _) => "Deals combat damage",
        (EventKind::DealsDamage, _) => "Deals damage",
        (EventKind::DealtDamage, EventScope::SelfSource) => "Enrage",
        (EventKind::DealtDamage, EventScope::YourControl) => "Your crea dealt dmg",
        (EventKind::DealtDamage, EventScope::AnyPlayer) => "Any crea dealt dmg",
        // Tap-matters triggers. `YouTapped` is the "whenever you tap …" scope
        // (Sharae, Solitary Sanctuary); the others key off the tapped
        // permanent's controller (Magda-style).
        (EventKind::Tapped, EventScope::YouTapped) => "You tap",
        (EventKind::CounterAdded(_) | EventKind::AnyCounterAdded, EventScope::YouPutCounters) => "You put counters",
        (EventKind::Tapped, EventScope::SelfSource) => "When tapped",
        (EventKind::Tapped, EventScope::YourControl) => "Yours tapped",
        (EventKind::Tapped, EventScope::OpponentControl) => "Enemy tapped",
        // Scope-aware fallback for every other pair, so a trigger chip is
        // never blank.
        (_, EventScope::OpponentControl) => "Opp trigger",
        (_, EventScope::YourControl | EventScope::AnotherOfYours) => "Your trigger",
        (_, _) => "Triggered",
    }
}

/// A mode's row text in the "choose one" picker. `effect_short_text`
/// returns "" for shapes it doesn't phrase, which the client renders as
/// "Mode 1", "Mode 2"; fall back to the ability label, which is never
/// contentless.
#[doc(hidden)]
pub fn mode_description(effect: &Effect) -> String {
    // Each step in its own words: `effect_short_text` leaves out one it has none for.
    if let Effect::Seq(steps) = effect {
        let mut parts: Vec<String> = Vec::new();
        for step in steps.iter().filter(|s| !does_nothing(s)) {
            let said = mode_description(step);
            if !said.is_empty() && !parts.contains(&said) {
                parts.push(said);
            }
        }
        return parts.join(", then ");
    }
    let short = effect.effect_short_text();
    if !short.trim().is_empty() {
        return short;
    }
    // In the middle of a sentence, like the words above.
    let label = ability_effect_text(effect);
    let mut chars = label.chars();
    chars.next().map_or_else(String::new, |first| first.to_lowercase().chain(chars).collect())
}

/// A step that only holds a target slot ("choose target creature").
fn does_nothing(step: &Effect) -> bool {
    use crate::effect::Value;
    matches!(
        step,
        Effect::Noop | Effect::AddCounter { amount: Value::Const(0), .. } | Effect::GainLife { amount: Value::Const(0), .. }
    )
}

/// The "Choose one —" modes of a spell, if it has any. The mode block is
/// often the head of a `Seq` with an unconditional rider (Rejoinder is
/// `Seq([ChooseMode([tap, untap, neither]), Draw 1])`), not a bare
/// `Effect::ChooseMode`; missing that left the client no choice to offer
/// and the engine resolved mode 0.
pub(crate) fn modal_modes_of(effect: &crate::effect::Effect) -> Option<&[crate::effect::Effect]> {
    match effect {
        crate::effect::Effect::ChooseMode(modes) => Some(modes),
        crate::effect::Effect::Seq(steps) => steps.iter().find_map(|s| match s {
            crate::effect::Effect::ChooseMode(modes) => Some(modes.as_slice()),
            _ => None,
        }),
        _ => None,
    }
}

fn cursor_needs_target(effect: &crate::effect::Effect) -> bool {
    effect.requires_target()
        && !effect
            .target_filter_for_slot(0)
            .is_some_and(|f| f.mentions_offboard_zone())
}

fn project_loyalty_abilities(
    state: &GameState,
    card: &CardInstance,
) -> Vec<crate::net::LoyaltyAbilityView> {
    // Printed + statics-granted (Kasmina / Ichormoon) — the same list the
    // activation path accepts, so granted indices are clickable.
    crate::game::effective_loyalty_abilities(state, card)
        .iter()
        .enumerate()
        .map(|(i, a)| crate::net::LoyaltyAbilityView {
            index: i,
            loyalty_cost: a.loyalty_cost,
            x_cost: a.x_cost,
            effect_label: ability_row_text(&a.effect),
            needs_target: cursor_needs_target(&a.effect),
            target_optional: a.effect.target_slot_optional(0, None),
        })
        .collect()
}

/// Printed abilities only — for zones where no battlefield context applies
/// (a Vanguard's command-zone abilities).
fn project_abilities(card: &CardInstance) -> Vec<AbilityView> {
    project_abilities_with_granted(card, &[], None)
}

/// The full clickable list: printed abilities, then everything
/// `GameState::granted_abilities_for` reports (Urza's Saga chapters,
/// Cryptolith Rite / Magma Sliver statics). `activate_ability` resolves
/// index `printed_count + n` to `granted[n]`, so the order must match.
fn project_abilities_with_granted(
    card: &CardInstance,
    granted: &[crate::effect::ActivatedAbility],
    state: Option<&crate::game::GameState>,
) -> Vec<AbilityView> {
    card.definition
        .activated_abilities
        .iter()
        .chain(granted.iter())
        .enumerate()
        .map(|(i, a)| {
            // The "activate only if …" gate, described for the tooltip and
            // evaluated live so the client can grey the row out.
            let (mut gate_label, mut gate_blocked) = match &a.condition {
                Some(p) => {
                    let blocked = state.is_some_and(|st| {
                        let ctx = crate::game::effects::EffectContext::for_ability(
                            card.id,
                            card.controller,
                            None,
                        );
                        !st.evaluate_predicate(p, &ctx)
                    });
                    (predicate_short_label(p), blocked)
                }
                None => (String::new(), false),
            };
            // A source-level lock (Interdict, Hand to Hand, Pithing Needle)
            // rejects every non-mana activation, so grey the row the same way
            // a failed printed gate does — clicking it would only bounce.
            if !crate::game::actions::is_mana_ability(&a.effect)
                && let Some(st) = state
                && (st.abilities_locked_this_turn.contains(&card.id)
                    || st.combat_spell_lock_active())
            {
                gate_blocked = true;
                if gate_label.is_empty() {
                    gate_label = "abilities locked".to_string();
                }
            }
            // An ability whose slot-0 target is off-board (Sundering Archaic's
            // "target card in a graveyard") is rejected by `activate_ability`
            // when no card matches; grey it out on the picker's enumeration.
            if let Some(st) = state
                && let Some(filter) = a
                    .effect
                    .target_filter_for_slot(0)
                    .filter(|f| f.mentions_offboard_zone())
                && !a.effect.target_slot_optional(0, None)
                && st.offboard_target_candidates(filter, card.controller, card.id).is_empty()
            {
                gate_blocked = true;
                if gate_label.is_empty() {
                    gate_label = "a legal target".to_string();
                }
            }
            AbilityView {
                index: i,
                cost_label: ability_cost_label(a),
                effect_label: ability_row_text(&a.effect),
                needs_target: cursor_needs_target(&a.effect),
                target_optional: a.effect.target_slot_optional(0, None),
                is_mana: is_auto_handled_mana_ability(&a.effect),
                // Birgi's twice-a-turn boast reads the live state.
                once_per_turn_used: a.once_per_turn && {
                    let cap = state.and_then(|g| g.activations_per_turn_cap(card, a)).unwrap_or(1);
                    card.once_per_turn_used.iter().filter(|u| **u == i).count() as u32 >= cap
                },
                spent: (a.exhaust && card.exhausted_abilities.contains(&i))
                    || a.max_activations_per_turn.is_some_and(|cap| {
                        card.once_per_turn_used.iter().filter(|u| **u == i).count() as u32 >= cap
                    }),
                gate_label,
                gate_blocked,
                opponents_only: a.opponents_only,
                any_player: a.any_player,
                modes: ability_mode_labels(&a.effect),
            }
        })
        .collect()
}

/// CR 601.2b — the short text of each mode of a modal activated ability, in
/// mode order. Empty when the body isn't modal. Drives the client's mode
/// picker and, through it, `GameAction::ActivateAbility.mode`.
fn ability_mode_labels(effect: &crate::effect::Effect) -> Vec<String> {
    crate::game::aims::ability_modes(effect)
        .map(|modes| modes.iter().map(mode_description).collect())
        .unwrap_or_default()
}

/// An `ActivatedAbility.condition` as a short Oracle-style hint for
/// `AbilityView.gate_label` ("≥7 in hand", "spell cast this turn").
fn predicate_short_label(p: &crate::card::Predicate) -> String {
    use crate::card::Predicate;
    use crate::effect::Value;
    match p {
        Predicate::ValueAtLeast(Value::HandSizeOf(_), Value::Const(n)) => {
            format!("≥{n} in hand")
        }
        Predicate::ValueAtMost(Value::HandSizeOf(_), Value::Const(n)) => {
            format!("≤{n} in hand")
        }
        Predicate::ValueAtLeast(Value::LifeOf(_), Value::Const(n)) => {
            format!("≥{n} life")
        }
        Predicate::ValueAtMost(Value::LifeOf(_), Value::Const(n)) => {
            format!("≤{n} life")
        }
        Predicate::SpellsCastThisTurnAtLeast { at_least: Value::Const(1), .. } => {
            "after spell cast".into()
        }
        Predicate::SpellsCastThisTurnAtLeast { at_least: Value::Const(n), .. } => {
            format!("after {n} spell casts")
        }
        Predicate::InstantsOrSorceriesCastThisTurnAtLeast {
            at_least: Value::Const(1), ..
        } => "after instant/sorcery cast".into(),
        Predicate::InstantsOrSorceriesCastThisTurnAtLeast {
            at_least: Value::Const(n), ..
        } => format!("after {n} instant/sorcery casts"),
        Predicate::CreaturesCastThisTurnAtLeast {
            at_least: Value::Const(1), ..
        } => "after creature cast".into(),
        Predicate::CreaturesCastThisTurnAtLeast {
            at_least: Value::Const(n), ..
        } => format!("after {n} creature casts"),
        Predicate::CardsLeftGraveyardThisTurnAtLeast {
            at_least: Value::Const(1), ..
        } => "after gy-leave".into(),
        Predicate::LifeGainedThisTurnAtLeast { at_least: Value::Const(1), .. } => {
            "after lifegain".into()
        }
        Predicate::CardsExiledThisTurnAtLeast {
            at_least: Value::Const(1), ..
        } => "after exile".into(),
        Predicate::CreaturesDiedThisTurnAtLeast {
            at_least: Value::Const(1), ..
        } => "after creature death".into(),
        Predicate::CreaturesDiedThisTurnTotalAtLeast { at_least: Value::Const(1) } => {
            "morbid".into()
        }
        Predicate::CastSpellHasX => "cast spell w/ {X}".into(),
        Predicate::ActivationCostHasX => "activated w/ {X}".into(),
        Predicate::CastSpellSharesChosenColorOfSource => "cast spell of chosen color".into(),
        Predicate::CastSpellTargetsMatch(_) => "cast spell targets match".into(),
        Predicate::CastSpellIsAdventure => "after Adventure cast".into(),
        Predicate::CastSpellMatches(_) => "cast spell matches".into(),
        Predicate::CastSpellManaSpentAtLeast(n) => format!("if ≥{n} mana spent"),
        Predicate::IncrementSatisfied => "Increment (mana > P or T)".into(),
        Predicate::CommittedCrimeThisTurn { .. } => "if you committed a crime".into(),
        Predicate::ControlsOutlaw { .. } => "if you control an outlaw".into(),
        Predicate::SacrificedWasOutlaw => "if an outlaw was sacrificed".into(),
        Predicate::SacrificedWasArtifact => "if an artifact was sacrificed".into(),
        Predicate::SacrificedWasModified => "if a modified creature was sacrificed".into(),
        Predicate::SacrificedWasVehicle => "if a Vehicle was sacrificed".into(),
        Predicate::SourceSaddled => "while saddled".into(),
        Predicate::OpponentControlsMoreLandsThanYou => "if behind on lands".into(),
        // Catch-all: no human-readable form yet.
        _ => "conditional".into(),
    }
}

fn ability_cost_label(ability: &crate::effect::ActivatedAbility) -> String {
    let mut parts: Vec<String> = Vec::new();
    for sym in &ability.mana_cost.symbols {
        // Use the Color::short_name() abbreviations so `{R}` renders
        // as `{R}` (not `{Red}`) — matches the MTG card-text format
        // the UI displays elsewhere.
        let tok = match sym {
            ManaSymbol::Colored(c) => format!("{{{c}}}"),
            ManaSymbol::Generic(n) => format!("{{{n}}}"),
            ManaSymbol::Colorless(n) => format!("{{{n}}}"),
            ManaSymbol::Hybrid(a, b) => format!("{{{a}/{b}}}"),
            ManaSymbol::Phyrexian(c) => format!("{{{c}/P}}"),
            ManaSymbol::PhyrexianHybrid(a, b) => format!("{{{a}/{b}/P}}"),
            ManaSymbol::MonoHybrid(n, c) => format!("{{{n}/{c}}}"),
            ManaSymbol::ColorlessHybrid(c) => format!("{{C/{c}}}"),
            ManaSymbol::Snow => "{S}".into(),
            ManaSymbol::X => "{X}".into(),
        };
        parts.push(tok);
    }
    if ability.tap_cost {
        parts.push("{T}".into());
    }
    // {E} (energy) cost — Aether Hub's `{T}, Pay {E}`, Servant of the Conduit.
    // Rendered as one `{E}` per energy so the tooltip mirrors card text.
    if ability.energy_cost > 0 {
        parts.push("{E}".repeat(ability.energy_cost as usize));
    }
    // Sacrifice-cost activations (Lotus Petal, Wasteland, Tormod's Crypt)
    // show the rider, or the ability looks free for tap+mana alone.
    if ability.sac_cost {
        parts.push("Sac".into());
    }
    // Life-cost activations (Great Hall of the Biblioplex, City of
    // Brass-style tap-for-damage).
    if ability.half_life_cost {
        parts.push("Pay half your life, rounded up".to_string());
    }
    if ability.life_cost_value.is_some() {
        parts.push("Pay life equal to the printed value".to_string());
    }
    if ability.mill_cost > 0 {
        parts.push(if ability.mill_cost == 1 { "Mill a card".to_string() } else { format!("Mill {}", ability.mill_cost) });
    }
    if ability.life_cost > 0 {
        parts.push(format!("Pay {} life", ability.life_cost));
    }
    // Graveyard-source activations: "Exile this from gy" for the
    // exile-self-as-cost variant (Stone Docent). Plain `from_graveyard`
    // without it (Summoned Dromedary) is said by the effect label.
    if ability.exile_self_cost {
        parts.push("Exile this from gy".into());
    }
    // "Exile N cards from your graveyard" as an additional cost (Lorehold
    // Pledgemage: 1, Grim Lavamancer: 2); the label pluralises off N.
    if let Some(total) = ability.exile_other_total_mv {
        parts.push(format!("Exile cards with total mana value {total}+ from gy"));
    } else if let Some((color, total)) = ability.exile_other_total_pips {
        parts.push(format!("Exile cards with {total}+ {{{}}} symbols from gy", crate::mana::color_pip_letter(color)));
    } else if let Some((_, n)) = ability.exile_other_filter.as_ref() {
        if *n == 1 {
            parts.push("Exile a card from gy".into());
        } else {
            parts.push(format!("Exile {n} cards from gy"));
        }
    }
    // Sacrifice-another-permanent activations (Phyrexian Tower, Witherbloom
    // sac-outlets, Carrion Feeder, etc.) — `sac_other_filter: Some((req, n))`.
    // Without this the ability looks free for its tap+mana alone.
    if let Some((req, n)) = ability.sac_other_filter.as_ref() {
        let noun = requirement_noun(req);
        if *n == 1 {
            parts.push(format!("Sacrifice a {noun}"));
        } else {
            parts.push(format!("Sacrifice {n} {noun}s"));
        }
    }
    // The second half of a two-filter sacrifice ("Sacrifice a Swamp and a
    // Forest" — Jarad). Shown on its own so the cost line names both.
    if let Some((req, n)) = ability.sac_other_second.as_ref() {
        let noun = requirement_noun(req);
        if *n == 1 {
            parts.push(format!("Sacrifice a {noun}"));
        } else {
            parts.push(format!("Sacrifice {n} {noun}s"));
        }
    }
    for req in &ability.sac_other_each {
        parts.push(format!("Sacrifice a {}", requirement_noun(req)));
    }
    // Tap-another-creature activations (Convoke-style outlets, "Tap an
    // untapped creature you control" costs) — `tap_other_filter`.
    if let Some(req) = ability.tap_other_filter.as_ref() {
        parts.push(format!("Tap a {}", requirement_noun(req)));
    }
    // Tap-N-permanents activations (Heritage Druid's "Tap three untapped Elves
    // you control") — `tap_n_filter`.
    if let Some((req, n)) = ability.tap_n_filter.as_ref() {
        parts.push(format!("Tap {n} {}s", requirement_noun(req)));
    }
    // Return-another-to-hand activations (Quirion Ranger, Wirewood Symbiote)
    // — `bounce_other_filter`.
    if let Some((req, n)) = ability.bounce_other_filter.as_ref() {
        let noun = requirement_noun(req);
        if *n == 1 {
            parts.push(format!("Return a {noun}"));
        } else {
            parts.push(format!("Return {n} {noun}s"));
        }
    }
    // Discard-as-cost (Fauna Shaman, Survival of the Fittest) — `discard_cost`.
    // The filter is over cards in hand, not permanents: Hallway Heckler's
    // `R::Any` read "Discard a permanent".
    if let Some((req, n)) = ability.discard_cost.as_ref() {
        let noun = discard_noun(req);
        if *n == 1 {
            let article = if noun.starts_with(['a', 'e', 'i', 'o', 'u']) { "an" } else { "a" };
            parts.push(format!("Discard {article} {noun}"));
        } else {
            parts.push(format!("Discard {n} {noun}s"));
        }
    }
    // Remove-counter-as-cost (Walking Ballista, Triskelion, Hangarback Walker)
    // — `remove_counter_cost`. The counter kind is rendered with a short label.
    if let Some((kind, n)) = ability.remove_counter_cost.as_ref() {
        let label = counter_kind_label(kind);
        let sep = if label.is_empty() { "" } else { " " };
        if *n == 1 {
            parts.push(format!("Remove a{sep}{label} counter"));
        } else {
            parts.push(format!("Remove {n}{sep}{label} counters"));
        }
    }
    // Remove-ALL-counters-as-cost (Essence Bottle, Torture Chamber) — the
    // payoff scales off the tally, so the cost line has to say it's the pile.
    if let Some(kind) = ability.remove_all_counters_cost.as_ref() {
        let label = counter_kind_label(kind);
        let sep = if label.is_empty() { "" } else { " " };
        parts.push(format!("Remove all{sep}{label} counters"));
    }
    // Return-self-as-cost (Grinning Ignus, Rootha) — "Return this to hand"
    // so the tooltip shows the bounce rider rather than looking free for
    // mana alone.
    if ability.return_self_cost {
        parts.push("Return this to hand".into());
    }
    if ability.bottom_self_cost {
        parts.push("Put this on the bottom of its library".into());
    }
    // Discard-this-as-cost (Elemental Masterpiece) — the from-hand
    // "Discard this card:" cost line.
    if ability.discard_self_cost {
        parts.push("Discard this".into());
    }
    // Collect-evidence-as-cost (Forensic Researcher) — CR 701.59.
    if let Some(n) = ability.collect_evidence_cost {
        parts.push(format!("Collect evidence {n}"));
    }
    if ability.forage_cost {
        parts.push("Forage".into());
    }
    // The remaining cost riders. Without these the tooltip reads as though the
    // ability were free for its tap+mana alone.
    if ability.untap_self_cost {
        parts.push("Untap this".into());
    }
    if ability.bounce_self_cost {
        parts.push("Return this to hand".into());
    }
    if ability.unattach_cost {
        parts.push("Unattach this".into());
    }
    if ability.discard_hand_cost {
        parts.push("Discard your hand".into());
    }
    if ability.discard_cost_random {
        parts.push("Discard at random".into());
    }
    if ability.discard_cost_same_name {
        parts.push("Discard a card with the same name".into());
    }
    if ability.discard_cost_distinct_names {
        parts.push("Discard cards with different names".into());
    }
    if ability.x_life_cost {
        parts.push("Pay X life".into());
    }
    if ability.energy_x_cost {
        parts.push("Pay X {E}".into());
    }
    if ability.exile_top_cost > 0 {
        parts.push(format!("Exile {} from the top of your library", ability.exile_top_cost));
    }
    if let Some((req, n)) = ability.return_permanent_cost.as_ref() {
        parts.push(format!("Return {n} {} you control to hand", requirement_noun(req)));
    }
    if let Some(req) = ability.sac_all_matching_cost.as_ref() {
        parts.push(format!("Sacrifice all {}s you control", requirement_noun(req)));
    }
    if let Some(req) = ability.exile_spell_cost.as_ref() {
        parts.push(format!("Exile a {} card", requirement_noun(req)));
    }
    if let Some((req, n)) = ability.tap_permanents_cost.as_ref() {
        parts.push(format!("Tap {n} {}s", requirement_noun(req)));
    }
    if let Some((req, n)) = ability.craft_exile_cost.as_ref() {
        if *n == 0 {
            parts.push(format!("Exile one or more {}(s)", requirement_noun(req)));
        } else {
            parts.push(format!("Exile {n} {}(s)", requirement_noun(req)));
        }
    }
    if let Some(n) = ability.craft_exile_sharing_type {
        parts.push(format!("Exile {n} that share a card type"));
    }
    if !ability.craft_exile_each.is_empty() {
        let each: Vec<&str> = ability.craft_exile_each.iter().map(requirement_noun).collect();
        parts.push(format!("Exile a {}", each.join(", a ")));
    }
    if let Some((kind, n)) = ability.add_counter_cost.as_ref() {
        parts.push(format!("Put {n} {} counter(s) on this", counter_kind_label(kind)));
    }
    if ability.blight_cost > 0 {
        parts.push(format!("Blight {}", ability.blight_cost));
    }
    if let Some(n) = ability.process_cost {
        parts.push(format!("Put {n} card(s) an opponent owns from exile into their graveyard"));
    }
    if let Some(req) = ability.exiled_with_self_to_graveyard_cost.as_ref() {
        parts.push(format!("Put a {} exiled with this into its owner's graveyard", requirement_noun(req)));
    }
    let mut label = if parts.is_empty() { "0".into() } else { parts.join(", ") };
    // Zone and once-per-game riders.
    if ability.from_graveyard {
        label.push_str(" (from your graveyard)");
    }
    if ability.from_hand {
        label.push_str(" (from your hand)");
    }
    if ability.from_exile {
        label.push_str(" (from exile)");
    }
    if ability.exhaust {
        label.push_str(" (Exhaust — once only)");
    }
    // Opponent-only escape clauses (Detention Vortex) — flag who may activate
    // so the tooltip doesn't read as a self-usable ability.
    if ability.opponents_only {
        label.push_str(" (opponents only)");
    }
    // CR 113.3d — flag the shared abilities so a seat that doesn't control the
    // permanent knows the row in their menu is real (Damping Engine).
    if ability.any_player {
        label.push_str(" (any player)");
    }
    label
}

/// `requirement_noun` for the engine side (`GameState::turn_effect_notes`).
pub(crate) fn requirement_noun_public(req: &crate::card::SelectionRequirement) -> &'static str {
    requirement_noun(req)
}

/// A one-line "<event> → <effect>" label for a floating turn-scoped watcher.
pub(crate) fn trigger_label_public(t: &crate::card::TriggeredAbility) -> String {
    format!("{} → {}", trigger_event_label(&t.event), ability_effect_label(&t.effect))
}

/// Short noun for the common `SelectionRequirement` shapes in cost riders
/// ("Sacrifice a [noun]"); "permanent" for filters without a crisp one.
fn requirement_noun(req: &crate::card::SelectionRequirement) -> &'static str {
    use crate::card::SelectionRequirement as R;
    match req {
        R::Creature => "creature",
        R::Artifact => "artifact",
        R::Enchantment => "enchantment",
        R::Land => "land",
        R::Planeswalker => "planeswalker",
        R::HasEnchantmentSubtype(_) => "enchantment",
        // Peel a leading And/Or to read the primary type (e.g. Creature ∧
        // ControlledByYou → "creature").
        R::And(a, _) | R::Or(a, _) => requirement_noun(a),
        _ => "permanent",
    }
}

/// The card a discard cost asks for: "card", "creature card", "legendary
/// card". A filter with no short type reading is just "card".
fn discard_noun(req: &crate::card::SelectionRequirement) -> String {
    use crate::card::{SelectionRequirement as R, Supertype};
    match req {
        R::Nonland => "nonland card".into(),
        R::HasSupertype(Supertype::Legendary) => "legendary card".into(),
        R::HasName(name) => format!("card named {name}"),
        _ => match requirement_noun(req) {
            "permanent" => "card".into(),
            noun => format!("{noun} card"),
        },
    }
}

/// Short label for a counter kind used in "Remove a [label] counter" cost
/// riders. Falls back to a generic "counter" wording for rarer kinds.
fn counter_kind_label(kind: &crate::card::CounterType) -> &'static str {
    use crate::card::CounterType as C;
    match kind {
        C::PlusOnePlusOne => "+1/+1",
        C::MinusOneMinusOne => "-1/-1",
        C::Charge => "charge",
        C::Loyalty => "loyalty",
        C::Blood => "blood",
        C::Oil => "oil",
        C::Time => "time",
        C::Fade => "fade",
        C::Fuse => "fuse",
        C::Funk => "funk",
        C::Cube => "cube",
        C::Stun => "stun",
        C::Elixir => "elixir",
        C::Pain => "pain",
        _ => "",
    }
}

/// The mana an `AddMana` ability produces, in symbol notation ("Add {W}",
/// "Add {B} or {G}", "Add {C}{C}"). [`ability_effect_label`]'s bare "Add
/// mana" makes a dual land's two right-click rows indistinguishable, and
/// picking the colour is the only reason to open that menu. `None` when the
/// colour is chosen on activation, so the caller keeps the generic wording.
fn mana_payload_label(pool: &crate::effect::ManaPayload) -> Option<String> {
    use crate::effect::{ManaPayload as P, Value};
    // A constant count renders as repeated pips ("{C}{C}"); a computed one
    // ("add {G} equal to this creature's power") can't, so it renders as
    // "Add {G}" — the colour, which is the part the menu needs to convey.
    let repeat = |sym: String, amount: &Value| match amount {
        Value::Const(n) if *n >= 0 => sym.repeat((*n).min(6) as usize),
        _ => sym,
    };
    let label = match pool {
        P::Colors(colors) if !colors.is_empty() => {
            colors.iter().map(|c| format!("{{{c}}}")).collect::<String>()
        }
        P::OfColor(c, amount) => repeat(format!("{{{c}}}"), amount),
        P::OfColors(colors, _) if !colors.is_empty() => colors
            .iter()
            .map(|c| format!("{{{c}}}"))
            .collect::<Vec<_>>()
            .join(" or "),
        P::Colorless(amount) => repeat("{C}".to_string(), amount),
        _ => return None,
    };
    (!label.is_empty()).then(|| format!("Add {label}"))
}

/// True for a label that describes nothing — the catch-all, and the
/// explicit "this activation's payoff is its cost" marker. Structural
/// combinators skip past these when picking a representative child.
fn label_is_contentless(label: &str) -> bool {
    label == "Activate" || label == "No effect"
}

/// The `Effect` variant name as a sentence (`PreventNextDamageFromChosenSource`
/// → "Prevent next damage from chosen source"): the last-resort label. The
/// effect vocabulary is long-tailed, and `ability_effect_label`'s
/// `_ => "Activate"` once said nothing about 11.6 % of activated abilities;
/// a de-camel-cased name always says what the ability is and never falls
/// behind a new variant.
fn humanised_variant_name(effect: &Effect) -> String {
    let debug = format!("{effect:?}");
    let name = debug
        .split([' ', '(', '{'])
        .next()
        .unwrap_or_default();
    let mut out = String::with_capacity(name.len() + 8);
    for (i, ch) in name.char_indices() {
        if ch.is_ascii_uppercase() && i > 0 {
            out.push(' ');
            out.push(ch.to_ascii_lowercase());
        } else {
            out.push(ch);
        }
    }
    if out.is_empty() { "Activate".to_string() } else { out }
}

/// The children of a structural combinator, whose own labels describe the
/// ability far better than the wrapper's name does ("Seq" tells nobody
/// anything). Mirrors the recursion `ability_effect_label` already does,
/// but at the `String` level so a child's *humanised* label can win too.
fn structural_children(effect: &Effect) -> Vec<&Effect> {
    match effect {
        Effect::Seq(steps) => steps.iter().collect(),
        Effect::ChooseMode(modes) | Effect::ChooseN { modes, .. } => modes.iter().collect(),
        Effect::If { then, else_, .. } => vec![then, else_],
        Effect::MayDoElse { body, else_, .. } => vec![body, else_],
        Effect::MayDo { body, .. }
        | Effect::MayDoBy { body, .. }
        | Effect::MayPay { body, .. } | Effect::MayPayValue { body, .. }
        | Effect::MayPayX { body, .. } | Effect::MayPayXTimes { body, .. } | Effect::MayPayXPlus { body, .. } | Effect::MayPayXOfColor { body, .. } | Effect::MayPayXUpTo { body, .. }
        | Effect::CapTargetsAt { body, .. }
        | Effect::DamageThisWayExiles { body }
        | Effect::CapTargetsAtX { body }
        | Effect::TargetsExactlyX { body }
        | Effect::OneSearch { body, .. }
        | Effect::OptionalTargets { body, .. }
        | Effect::WithX { body, .. }
        | Effect::ForEach { body, .. }
        | Effect::Repeat { body, .. }
        | Effect::Reflexive { body } => vec![body],
        Effect::UnlessPlayerPays { then, .. } | Effect::Process { then, .. } => vec![then],
        _ => Vec::new(),
    }
}

/// Replace a curated label's generic "permanent" with the noun the
/// effect's own target filter names: Professor Dellian Fel's −3 is
/// `Destroy { TargetFiltered(Creature) }`, and reading "Destroy permanent"
/// under a card that says "destroy target creature" is simply wrong.
fn specialise_target_noun(label: &'static str, effect: &Effect) -> Option<String> {
    let stem = label.strip_suffix("permanent")?;
    let noun = effect.primary_target_filter()?.target_noun()?;
    (noun != "permanent").then(|| format!("{stem}{noun}"))
}

/// What an ability does, on its row in the menu: mana by its symbols, anything else as a mode is said.
#[doc(hidden)]
pub fn ability_row_text(effect: &Effect) -> String {
    if crate::game::actions::is_mana_ability(effect) {
        return ability_effect_text(effect);
    }
    let said = mode_description(effect);
    let mut chars = said.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => ability_effect_text(effect),
    }
}

/// [`ability_effect_label`], plus: an `AddMana`'s mana spelled out, a
/// generic target noun narrowed, structural wrappers seen through, and a
/// de-camel-cased variant name instead of "Activate". Used for the
/// client-facing `effect_label`.
fn ability_effect_text(effect: &Effect) -> String {
    if let Effect::AddMana { pool, .. } = effect
        && let Some(label) = mana_payload_label(pool)
    {
        return label;
    }
    // Five abilities that differ only in the face.
    if let Effect::Specialize { into, .. } = effect {
        return format!("Specialize: {into}");
    }
    let curated = ability_effect_label(effect);
    if !label_is_contentless(curated) {
        return specialise_target_noun(curated, effect)
            .unwrap_or_else(|| curated.to_string());
    }
    // A wrapper the curated pass couldn't name: describe what it wraps.
    for child in structural_children(effect) {
        let inner = ability_effect_text(child);
        if !label_is_contentless(&inner) {
            return inner;
        }
    }
    if matches!(effect, Effect::Noop) {
        return curated.to_string();
    }
    humanised_variant_name(effect)
}

#[doc(hidden)]
pub fn ability_effect_label(effect: &Effect) -> &'static str {
    match effect {
        Effect::AddMana { .. } => "Add mana",
        // Walk into structural combinators: pick the most representative
        // child for the label rather than degenerating to "Activate".
        Effect::Seq(steps) => {
            // Most representative child: skip contentless placeholders, and
            // a leading "Sacrifice" with a meaningful follow-up (Goblin
            // Bombardment, Thud: sac is the cost, the payoff is the action);
            // a lone Sacrifice falls through to itself.
            let labels: Vec<&'static str> =
                steps.iter().map(ability_effect_label).collect();
            labels
                .iter()
                .copied()
                .find(|l| !label_is_contentless(l) && *l != "Sacrifice")
                .or_else(|| labels.iter().copied().find(|l| !label_is_contentless(l)))
                .unwrap_or("Activate")
        }
        Effect::If { then, else_, .. } => {
            // Prefer the `then` branch's label — that's the active outcome
            // when the gate passes (Gemstone Caverns luck-removal etc.).
            let lt = ability_effect_label(then);
            if !label_is_contentless(lt) { lt } else { ability_effect_label(else_) }
        }
        Effect::ChooseMode(modes) => modes
            .iter()
            .map(ability_effect_label)
            .find(|l| !label_is_contentless(l))
            .unwrap_or("Activate"),
        Effect::ChooseN { modes, .. } => modes
            .iter()
            .map(ability_effect_label)
            .find(|l| !label_is_contentless(l))
            .unwrap_or("Activate"),
        Effect::ForEach { body, .. } | Effect::Repeat { body, .. } => ability_effect_label(body),
        // MayDo / MayPay wrap an inner effect — surface the inner label
        // so the UI shows what the player gets to do (the "may"
        // prompting goes through the decision panel separately).
        Effect::MayDo { body, .. } | Effect::MayPay { body, .. } | Effect::MayPayValue { body, .. } => ability_effect_label(body),
        // "You may pay {X}" (Well of Lost Dreams) — surface the paid-for body.
        Effect::MayPayGenericUpTo { body, .. } => ability_effect_label(body),
        // Reflexive / optional-cost wrappers surface the payoff they gate.
        // `OptionalTargets` is a targeting-walk wrapper only (its evaluation
        // just runs `body`), so it must be transparent here too or a card
        // whose whole effect sits under one reads "Activate".
        Effect::Reflexive { body }
        | Effect::MayPayX { body, .. } | Effect::MayPayXTimes { body, .. } | Effect::MayPayXPlus { body, .. } | Effect::MayPayXOfColor { body, .. } | Effect::MayPayXUpTo { body, .. }
        | Effect::OptionalTargets { body, .. }
        | Effect::WithX { body, .. } => ability_effect_label(body),
        Effect::MayDiscard { then, .. }
        | Effect::MayTap { then, .. }
        | Effect::MaySacrifice { then, .. }
        | Effect::MaySacrificeSource { then, .. } => ability_effect_label(then),
        Effect::Learn { .. } => "Learn",
        Effect::Venture => "Venture into the dungeon",
        Effect::VentureInto { dungeon } => match dungeon.as_str() {
            "Undercity" => "Venture into Undercity",
            _ => "Venture into the dungeon",
        },
        Effect::TakeInitiative { .. } => "Take the initiative",
        Effect::BecomeMonarch { .. } => "Become the monarch",
        Effect::Vote { .. } => "Vote",
        Effect::ControlVotesThisTurn { .. } => "Choose how each player votes",
        Effect::AddCountersUpTo { .. } => "Put up to N counters",

        Effect::WaiveShroudForPlayerThisTurn { .. } => "Waive shroud for a player",
        Effect::WillOfTheCouncilOnCards { .. } => "Will of the council",
        Effect::DestroyEachUnlessPaysLife { .. } => "Destroy unless they pay life",
        Effect::BottomCardToGraveyardThenDeploy { .. } => "Bottom card: mill, maybe deploy",
        Effect::EachPlayerDestroysChosenFromLeftNeighbor { .. } => {
            "Each player strips their left neighbour"
        }
        Effect::EachPlayerChoosesToDestroy { .. } => "Each player picks a creature to destroy",
        Effect::Populate { .. } => "Populate",
        Effect::LoseLife { .. } => "Pay life / fetch land",
        Effect::Search { .. } => "Search library",
        Effect::Move { .. } => "Move permanent",
        Effect::DealDamage { .. } => "Deal damage",
        Effect::Fight { .. } => "Fight",
        Effect::DealDamageToEachOther { .. } => "Deal damage",
        Effect::Draw { .. } => "Draw cards",
        Effect::Discard { .. } => "Discard",
        Effect::Destroy { .. } => "Destroy permanent",
        Effect::Exile { .. } => "Exile permanent",
        Effect::GainLife { .. } => "Gain life",
        Effect::DoubleLife { .. } => "Double life total",
        Effect::ShuffleSelfIntoLibrary => "Shuffle into library",
        Effect::ShuffleSelfRevealUntilSameNameToBattlefield => "Shuffle in, dig for its namesake",
        Effect::Mill { .. } => "Mill",
        Effect::Scry { .. } => "Scry",
        Effect::Surveil { .. } => "Surveil",
        Effect::AddCounter { .. } => "Add counter",
        Effect::RemoveCounter { .. } => "Remove counter",
        Effect::RemoveAnyCounter { .. } => "Remove a counter",
        Effect::RemoveCountersUpTo { .. } | Effect::RemoveAnyNumberOfCounters { .. } => "Remove counters",
        Effect::ExileReturnNextEndStep { .. }
        | Effect::ExileReturnToOwnerNextEndStep { .. }
        | Effect::ExileReturnAtOwnersNextEndStep { .. } => {
            "Flicker until end of turn"
        }
        Effect::CreateToken { .. } => "Create token",
        Effect::CreateTokenAttachedTo { .. } | Effect::CreateTokenAttachedToEach { .. } => {
            "Create attached token"
        }
        Effect::CounterSpell { .. } => "Counter spell",
        Effect::CounterSpellToZone { .. } => "Counter spell (alt zone)",
        Effect::MoveSpellToZone { .. } => "Move spell",
        Effect::CounterAbility { .. } | Effect::CounterAbilityAndLockSource { .. } => "Counter ability",
        Effect::CounterUnlessPaid { .. } => "Counter unless paid",
        Effect::CounterUnless { .. } => "Ward (counter unless cost paid)",
        Effect::Sacrifice { .. } | Effect::SacrificeAndRemember { .. } => "Sacrifice",
        Effect::SacrificeAnyNumber { .. } => "Sacrifice any number",
        Effect::PayLifeLookTake { .. } => "Pay life, dig, take one",
        Effect::DiscardChosen { .. } => "Discard chosen",
        Effect::ExileChosenFromHand { .. } => "Exile chosen from hand",
        Effect::PayOrLoseGame { .. } => "Pay or lose",
        Effect::DelayUntil { .. } => "Delayed trigger",
        Effect::Tap { .. } => "Tap",
        Effect::SetSaddled { .. } => "Saddle",
        Effect::Untap { .. } => "Untap",
        Effect::PumpPT { .. } => "Pump",
        Effect::SetBasePT { .. } | Effect::SetBasePtLive { .. } => "Set base P/T",
        Effect::SwitchPT { .. } => "Switch P/T",
        Effect::Process { then, .. } => {
            // Surface the rider's label — the "process from exile" step
            // resolves through the decision panel.
            let inner = ability_effect_label(then);
            if inner == "Activate" { "Process" } else { inner }
        }
        Effect::GrantKeyword { .. } => "Grant keyword",
        Effect::GrantKeywords { .. } => "Grant keywords",
        Effect::AddPoison { .. } => "Add poison",
        Effect::RevealUntilFind { .. } => "Reveal until find",
        Effect::Drain { .. } | Effect::DrainLifeLost { .. } => "Drain",
        Effect::SetNoMaxHandSize { .. } | Effect::NoMaxHandSizeUntilNextTurn { .. } => "No max hand size",
        Effect::FlipCoin { .. } => "Flip coin",
        Effect::Proliferate => "Proliferate",
        Effect::LookAtTop { .. } => "Look at top",
        Effect::LookTopMayRevealMatchToHandElseBottom { .. } => "Look at top (draw or bottom)",
        Effect::RearrangeTop { .. } => "Rearrange top",
        Effect::LookTopArrangeTopOrBottom { .. } => "Arrange top or bottom",
        Effect::ShuffleGraveyardIntoLibrary { .. } => "Shuffle into library",
        Effect::PutOnLibraryFromHand { .. } => "Put on library",
        Effect::RevealTopAndDrawIf { .. } => "Reveal top",
        Effect::CopySpell { .. } => "Copy spell",
        Effect::CopySpellWithRiders { .. } => "Copy spell (haste, sac at end step)",
        Effect::CopySpellMayChooseTargets { .. } => "Copy spell (new targets)",
        Effect::ChooseNewTargetsForSpell { .. } | Effect::ChooseNewTargetsForAnyNumber => "Choose new targets",
        Effect::GainControlOfSpell { .. } => "Gain control of spell",
        Effect::GainControl { .. } => "Gain control",
        Effect::ExileIfWouldDieThisTurn { .. } | Effect::ExileIfWouldDieThisTurnLinked { .. } => "Exile if it would die",
        Effect::ExileIfLeavesBattlefield { .. } | Effect::ExileIfLeavesBattlefieldThisTurn { .. } => "Exile if it would leave",
        Effect::ExileLinkedTo { .. } => "Exile, linked",
        Effect::ChooseModesCast { .. } | Effect::ChooseModesByPoints { .. } => "Choose modes",
        Effect::ResetCreature { .. } => "Reset creature",
        Effect::BecomeBasicLand { .. } => "Become basic land",
        Effect::Attach { .. } | Effect::KeywordAttach { .. } => "Attach",
        Effect::GrantSorceriesAsFlash { .. } => "Sorceries as flash",
        Effect::NameCreatureType { .. }
        | Effect::NameCreatureTypeBy { .. }
        | Effect::NameCreatureTypeAmong { .. } => {
            "Name creature type"
        }
        Effect::GrantTriggeredAbility { .. } | Effect::GrantStateTrigger { .. } | Effect::GainStaticAbility { .. } => "Grant ability",
        Effect::LoseAllAbilities { .. } => "Remove abilities",
        Effect::DiscardAnyNumber { .. } => "Discard any number",
        Effect::SacrificeGreatestMV { .. } => "Sacrifice (highest MV)",
        Effect::CopySpellUnlessPaid { .. } => "Copy unless paid",
        Effect::GrantMayPlay { .. } => "Grant may play",
        Effect::CastWithoutPayingImmediate { reduce_generic: 0,
                                pay_own_cost: false, .. } => "Cast free",
        Effect::CastWithoutPayingImmediate { .. } => "Cast at a discount",
        Effect::RegisterParadigm => "Paradigm",
        Effect::CastFreeParadigmCopy => "Cast paradigm copy",
        Effect::WinGame { .. } => "Win the game",
        Effect::PreventAllCombatDamageThisTurn => "Prevent combat damage",
        Effect::PreventAllCombatDamageInvolving { .. } => "Prevent combat damage to/from target",
        Effect::PreventCombatDamageByTargetThisTurn { .. } => "Prevent combat damage by target",
        Effect::CantBlockSourceThisTurn { .. } => "Target can't block this",
        Effect::SkipTurns { .. } => "Skip turns",
        Effect::SetLifeTotal { .. } => "Set life total",
        Effect::ExchangeLifeTotals { .. } => "Exchange life totals",
        Effect::RedistributeLifeTotals => "Redistribute life totals",
        Effect::PreventNextDamage { .. } | Effect::PreventNextCombatDamage { .. } => "Prevent damage",
        Effect::RevealHandDiscardAllMatching { .. } => "Reveal hand, discard matching",
        Effect::PreventNextDamageAndGainLife { .. } => "Prevent damage, gain life",
        Effect::PreventAllDamageThisTurn { redirect_to: Some(_), .. } => "Redirect all damage",
        Effect::PreventAllDamageThisTurn { .. } => "Prevent all damage",
        Effect::ReplaceLandManaThisTurn { .. } => "Rewrite land mana",
        Effect::ExileTopThenRevealUntilNamed { .. } => "Dig for a named card",
        Effect::RevealChosenCardsLowestCreaturesEnter => "Reveal, cheapest creature enters",
        Effect::AttackingCreaturesBecomeBlocked => "Attackers become blocked",
        Effect::GrantTriggeredAbilityThisTurnToMatching { .. } => "Grant a trigger this turn",
        Effect::ReplaceNextDamageWithDestroy { .. } => "Destroy on next damage",
        Effect::DamageCantBePreventedThisTurn => "Damage can't be prevented",
        Effect::LifeGainLockThisTurn { .. } => "Lock lifegain",
        Effect::GrantSpellsUncounterableThisTurn { .. } => "Spells can't be countered",
        Effect::GrantHexproofFromColorThisTurn { .. } => "Hexproof from color",
        Effect::Explore { .. } | Effect::ExploreAfterScry { .. } => "Explore",
        Effect::Investigate { .. } => "Investigate",
        Effect::Goad { .. } | Effect::GoadForTheGame { .. } | Effect::GoadWhile { .. } => "Goad",
        Effect::Provoke { .. } => "Provoke",
        Effect::Monstrosity { .. } => "Monstrosity",
        Effect::MoveCounter { .. } => "Move counters",
        Effect::RevealTopCard { .. } => "Reveal top card",
        Effect::RevealTopLandToBattlefieldElseHand { .. } => "Reveal top; land to play else hand",
        Effect::ManaClash { .. } => "Mana Clash (flip-off)",
        Effect::RollDie { .. } => "Roll die",
        Effect::IfRevealFromHand { .. } => "Reveal from hand",
        Effect::DiminishCreaturesExceptChosenType { .. } => "Diminish creatures",
        Effect::CreateTokenCopyOf { .. } => "Copy permanent",
        Effect::CreateEmblem { .. } => "Get an emblem",
        Effect::TakeExtraTurn { .. } => "Take an extra turn",
        Effect::ExileAnyNumberFromGraveyards { .. } => "Exile cards from graveyards",
        Effect::MayExileFromYourGraveyard { .. } => "Exile from your graveyard",
        Effect::ExileAllGraveyards { .. } => "Exile all graveyards",
        Effect::CreateTokenAttacking { .. } => "Create attacking tokens",
        Effect::Amass { .. } => "Amass",
        Effect::EmpowerJace { .. } => "Empower Jace",
        Effect::Myriad => "Myriad",
        Effect::CopiesAttackEachOtherOpponent { .. } => "Copies attack each other opponent",
        Effect::Enlist | Effect::EnlistThen { .. } => "Enlist",
        Effect::GrantNextInstantOrSorceryDiscountThisTurn { .. } | Effect::GrantNextSpellDiscountThisTurn { .. } => {
            "Discount next spell"
        }
        Effect::SupportCounters { .. } => "Support",
        Effect::Detain { .. } => "Detain",
        Effect::Fateseal { .. } => "Fateseal",
        Effect::Discover { .. } => "Discover",
        Effect::Cascade { .. } => "Cascade",
        Effect::CollectEvidence { .. } => "Collect evidence",
        Effect::CollectEvidenceX { .. } => "Collect evidence X",
        Effect::Forage { .. } => "Forage",
        Effect::Endure { .. } => "Endure",
        Effect::DigToHandLoseLife { .. } => "Dig, lose life per card kept",
        Effect::Suspect { .. } => "Suspect",
        Effect::Ascend { .. } => "Ascend",
        Effect::ReturnSelfTappedWithCounters { .. } => "Return tapped with counters",
        Effect::ReturnTopCreatureFromGraveyard { .. } => "Reanimate top creature",
        Effect::RandomGraveyardCardToBattlefieldElse { miss, .. } => match miss {
            crate::effect::ZoneDest::Exile => "Random GY card: creature to play, else exile",
            _ => "Random GY card: creature to play, else hand",
        },
        Effect::ExileTokensSharingNameWith { .. } => "Exile same-named tokens",
        Effect::RedirectNextDamageBackAtSource { .. } => "Reflect its next combat damage",
        Effect::HighestLifeWinsElseDraw => "Highest life wins (tie = draw)",
        Effect::Regenerate { .. } => "Regenerate",
        Effect::SacrificePermanent { .. } => "Sacrifice",
        Effect::LoseKeyword { .. } => "Remove keyword",
        Effect::AddManaEqualToPermanentCost { .. } => "Add mana of cost",
        Effect::NameCardExileMatchingAllZones => "Name & exile all copies",
        Effect::EachPlayerNamesCard { .. } => "Each player names a card",
        Effect::EachPlayerRevealTopKeepIfNamed { .. } => "Reveal top; keep if named",
        Effect::RevealTopNamedToHandElse { .. } => "Reveal top; named to hand",
        Effect::ReturnSelfAttachedToChoiceOf { .. } => "Return attached to their choice",
        Effect::ChooseTypeRevealTopPartition { .. } => "Reveal & sort by type",
        Effect::FertileImagination { .. } => "Saprolings per type",
        Effect::GuildFeud => "Duel top creatures",
        Effect::AethermagesTouch { .. } => "Flash in a creature",
        Effect::IgnorantBliss => "Blink your hand",
        Effect::Dovescape => "Counter → Birds",
        Effect::IsperiaReveal => "Name → tutor flyer",
        Effect::GraveBetrayalRegister | Effect::GraveBetrayalReanimate => "Steal the dead",
        Effect::KindleTheCarnage => "Discard → board burn",
        Effect::ChooseTwoColorsForSource => "Choose two colors",
        Effect::GainLifePerChosenColorOfCast => "Guild lifegain",
        // ── Curated labels for the busiest previously-unlabelled shapes ──
        // These 20-odd variants accounted for roughly half of the 696
        // activated abilities that used to render as a bare "Activate".
        Effect::BecomeCreature { .. }
        | Effect::BecomeCreatureLosingTypes { .. }
        | Effect::AnimateAsCreature { .. } => "Animate as a creature",
        Effect::PreventNextDamageFromChosenSource { .. }
        | Effect::PreventNextDamageFromSourceThisTurn { .. }
        | Effect::PreventNextEventFromChosenSourceAnywhere { .. }
        | Effect::PreventNextFromChosenSourceTo { .. }
        | Effect::PreventNextFromChosenSourceToTeam { .. } => "Prevent damage from a source",
        Effect::PreventAllDamageFromChosenSourceThisTurn { .. }
        | Effect::PreventAllDamageFromChosenColorThisTurn { .. }
        | Effect::PreventAllDamageByTargetThisTurn { .. }
        | Effect::PreventAllDamageBetweenThisTurn { .. }
        | Effect::RedirectAllDamageBetweenThisTurn { .. }
        | Effect::PreventAllCombatDamageByMatchingThisTurn { .. }
        | Effect::PreventAllDamageByMatchingThisTurn { .. }
        | Effect::PreventAllDamageByCreaturesThisTurn { .. }
        | Effect::PreventCombatDamageToMatchingThisTurn { .. } => "Prevent all damage",
        Effect::AdvanceClassLevel => "Level up",
        Effect::PutFromHandOntoBattlefield { .. } => "Put a card onto the battlefield",
        Effect::ExileSelfReturnTransformed | Effect::ExileSelfReturnTransformedToOwner => "Exile, return transformed",
        Effect::ReturnSelfTransformedTappedToOwner | Effect::ReturnSelfTransformedTapped => "Return transformed",
        Effect::LookPickToHand { .. } => "Look and take a card",
        Effect::GrantProtectionFromChosenColor { .. }
        | Effect::GrantProtectionFromChosenColorOrColorless { .. }
        | Effect::GrantProtectionFromChosenCardType { .. }
        | Effect::GrantHexproofAndEvasionFromChosenColor { .. }
        | Effect::BecomeChosenColorWithHexproof { .. }
        | Effect::GrantProtectionFromColorsOf { .. } => "Grant protection",
        Effect::BecomeChosenCreatureType { .. } | Effect::GainChosenCreatureType { .. } => "Change creature type",
        Effect::BecomeChosenColor { .. } | Effect::BecomeChosenColors { .. } | Effect::BecomeColor { .. } => {
            "Change colour"
        }
        Effect::RedirectNextDamage { .. } | Effect::RedirectNextDamageTo { .. } => {
            "Redirect damage"
        }
        Effect::LicidAttach { .. } => "Attach as an Aura",
        Effect::DestroyNoRegen { .. } => "Destroy (no regeneration)",
        Effect::ExileTopAndGrantMayPlay { .. } => "Exile top card, may play it",
        Effect::GainControlWhileSourceTapped { .. }
        | Effect::GainControlWhileSourceTappedAndMatches { .. }
        | Effect::GainControlWhileYouControlSourceTapped { .. }
        | Effect::GainControlWhileSourceRemains { .. }
        | Effect::GainControlWhileYouControlSource { .. }
        | Effect::GainControlWhileCounter { .. }
        | Effect::GainControlWhileMatches { .. }
        | Effect::GainControlWhileMonarch { .. } => "Gain control",
        Effect::BecomeCopyOf { .. }
        | Effect::BecomeCopyOfFor { .. }
        | Effect::BecomeCopyOfExiledCard { .. } => "Become a copy",
        Effect::LandsBecomeChosenBasicType { .. }
        | Effect::GainLandType { .. }
        | Effect::GainChosenBasicLandType { .. } => {
            "Change land type"
        }
        Effect::MustBlockSource { .. } => "Force a block",
        Effect::PayEnergy { .. } => "Pay energy",
        Effect::ReplaceYourNextDrawThisTurn { .. } => "Replace your next draw",
        Effect::RevealAnyNumberFromHand { .. } => "Reveal cards from hand",
        Effect::TapOrUntap { .. } => "Tap or untap",
        Effect::AddCardTypeIndefinitely { .. }
        | Effect::SetCardTypesTo { .. }
        | Effect::SetCardTypesFor { .. } => {
            "Change card types"
        }
        Effect::DealDamageEqualToPower { .. } => "Deal damage equal to power",
        Effect::DealDamageFrom { .. } => "Deal damage",
        Effect::ExileTaggedWithSource { .. } | Effect::ExileWithSource { .. } => "Exile",
        Effect::PhaseOut { .. } | Effect::PhaseOutUntilYourNextTurnEnds { .. } => "Phase out",
        Effect::TapAndUntapLock { .. } => "Tap and lock down",
        Effect::Transform { .. } => "Transform",
        Effect::AddKeywordCounter { .. } => "Add a keyword counter",
        // An activation whose whole point is its *cost* (Hopeful Vigil's
        // "{2}{W}, Sacrifice this:" — the payoff rides the
        // leaves-the-battlefield trigger). The cost label carries the story.
        Effect::Noop => "No effect",
        _ => "Activate",
    }
}

/// "Auto-handled" mana abilities: a fixed payload, no player choice. The
/// client hides these from the right-click menu (auto-tap activates them);
/// choice-bearing ones like Black Lotus (`AnyOneColor`) are shown so the
/// player can pick a colour.
///
/// Not the engine's `is_mana_ability` (CR 605.1a says Black Lotus IS a mana
/// ability). While the two shared a name, the ability-lock gate below read
/// the wrong one and greyed out a Black Lotus under Pithing Needle.
fn is_auto_handled_mana_ability(effect: &Effect) -> bool {
    use crate::effect::ManaPayload;
    fn no_choice_payload(pool: &ManaPayload) -> bool {
        match pool {
            // No-choice payloads — auto-tap activates them on the user's
            // behalf without surfacing a menu entry.
            ManaPayload::Colors(_) | ManaPayload::Colorless(_) | ManaPayload::OfColor(_, _) => true,
            // Spend-restricted mana (Omen Hawker, the Strixhaven school
            // dorks) is still a fixed-output mana ability — recurse past the
            // restriction wrapper.
            ManaPayload::Restricted(inner, _)
            | ManaPayload::RestrictedToChosenType(inner)
            | ManaPayload::RestrictedToChosenTypePlain(inner)
            | ManaPayload::RestrictedToChosenTypeOrAbility(inner)
            | ManaPayload::RestrictedToChosenTypeSpellOrAbility(inner)
            | ManaPayload::RestrictedToChosenTypeOrLegendary(inner)
            | ManaPayload::RestrictedToChosenColorMono(inner) => no_choice_payload(inner),
            _ => false,
        }
    }
    match effect {
        Effect::AddMana { pool, .. } => no_choice_payload(pool),
        Effect::Seq(steps) => !steps.is_empty() && steps.iter().all(is_auto_handled_mana_ability),
        // Conditional fixed-output mana (Ilysian Caryatid, Raucous Audience):
        // a mana source whenever both branches are no-choice mana abilities.
        Effect::If { then, else_, .. } => {
            is_auto_handled_mana_ability(then) && is_auto_handled_mana_ability(else_)
        }
        _ => false,
    }
}

/// Only label direct, fixed effects. Modal, conditional and divided
/// effects need more information than the first target alone conveys.
fn target_label(effect: &Effect) -> Option<String> {
    use crate::effect::{Selector, Value::Const};
    let primary = |s: &Selector| matches!(s, Selector::Target(0) | Selector::TargetFiltered { slot: 0, .. });
    Some(match effect {
        Effect::DealDamage { to, amount: Const(n) } if primary(to) => format!("{n} damage"),
        Effect::PumpPT { what, power: Const(p), toughness: Const(t), .. } if primary(what) => format!("{p:+}/{t:+}"),
        Effect::Destroy { what } if primary(what) => "Destroy".into(),
        Effect::Exile { what } if primary(what) => "Exile".into(),
        Effect::Tap { what } if primary(what) => "Tap".into(),
        Effect::Untap { what, .. } if primary(what) => "Untap".into(),
        Effect::CounterSpell { what } | Effect::CounterSpellOrAbility { what } if primary(what) => "Counter".into(),
        Effect::AddCounter { what, amount: Const(n), .. } if primary(what) =>
            format!("{n} counter{}", if *n == 1 { "" } else { "s" }),
        _ => return None,
    })
}

fn project_stack(item: &StackItem, state: &GameState, viewer_seat: usize) -> StackItemView {
    match item {
        StackItem::Spell { card, caster, target, additional_targets, .. } => {
            // CR 708.1 — a face-down spell reveals only to its caster.
            // Opponents and spectators get the `Hidden` view; the caster sees
            // the real name stashed in `face_up_def` (the live definition is
            // already the nameless 2/2 for Morph casts).
            if card.face_down && *caster != viewer_seat {
                return StackItemView::Hidden { source: card.id, controller: *caster };
            }
            let name = if card.face_down {
                card.face_up_def
                    .as_ref()
                    .map(|d| d.name.to_string())
                    .unwrap_or_else(|| card.definition.name.to_string())
            } else {
                card.definition.name.to_string()
            };
            StackItemView::Known(KnownStackItem {
                source: card.id,
                controller: *caster,
                name,
                target: target.clone(),
                additional_targets: additional_targets.clone(),
                target_label: target.as_ref().and_then(|_| target_label(&card.definition.effect)),
                kind: StackItemKind::Spell,
            })
        }
        StackItem::Trigger { source, controller, effect, target, additional_targets, mode, target_bound, .. } => {
            let name = ability_source(state, *source)
                .map(|c| c.definition.name.to_string())
                .unwrap_or_else(|| "Triggered ability".to_string());
            let (target, additional_targets) = trigger_view_targets(
                effect,
                *mode,
                target.as_ref(),
                additional_targets,
                *target_bound,
            );
            StackItemView::Known(KnownStackItem {
                source: *source,
                controller: *controller,
                name,
                target_label: target.as_ref().and_then(|_| target_label(effect)),
                target,
                additional_targets,
                kind: StackItemKind::Trigger,
            })
        }
    }
}

/// The source of an ability on the stack, wherever everyone can see it: a
/// fetchland is in the graveyard by the time its ability is, as is a creature
/// whose dying triggered.
fn ability_source(state: &GameState, id: CardId) -> Option<&CardInstance> {
    let there = |c: &&CardInstance| c.id == id;
    let on_stack = || {
        state.stack.iter().find_map(|item| match item {
            StackItem::Spell { card, .. } if card.id == id => Some(&**card),
            _ => None,
        })
    };
    state.battlefield.iter().find(there).or_else(|| {
        on_stack()
            .or_else(|| state.players.iter().find_map(|p| p.graveyard.iter().rev().find(there)))
            .or_else(|| state.players.iter().find_map(|p| p.command.iter().find(there)))
            .or_else(|| state.exile.iter().rev().find(there))
            .filter(|c| !c.face_down)
    })
}

/// The targets (CR 115.1) a trigger's view surfaces: slot 0 and slots 1+,
/// only where the ability targets them.
///
/// A trigger's slots double as bindings for things it names without
/// targeting, read at resolution through `Selector::Target(n)` /
/// `PlayerRef::Target(n)` just as targets are. Two filters tell them apart,
/// so the client draws no arrow to a binding:
/// - an effect that declares no target slot (`Effect::requires_target`)
///   targets nothing, whatever rides its slots (Isperia, Supreme Judge's
///   "you may draw a card" carrying the attacking player);
/// - `target_bound` marks a slot 0 the push site bound itself (Ward's "that
///   spell", Coveted Jewel's attacking player, a delayed trigger's captured
///   object) — the effect alone can't, since a bare `Target(0)` is also how
///   "any target" is written.
///
/// A declined slot's placeholder (`target_hole::TARGET_HOLE`) is no target.
fn trigger_view_targets(
    effect: &Effect,
    mode: Option<usize>,
    target: Option<&crate::game::types::Target>,
    additional: &[crate::game::types::Target],
    target_bound: bool,
) -> (Option<crate::game::types::Target>, Vec<crate::game::types::Target>) {
    use crate::game::target_hole::is_hole;
    if !effect.targeting_view(mode).requires_target() {
        return (None, Vec::new());
    }
    let slot0 = target.filter(|t| !target_bound && !is_hole(t)).cloned();
    (slot0, additional.iter().filter(|t| !is_hole(t)).cloned().collect())
}

fn format_mana_cost(cost: &crate::mana::ManaCost) -> String {
    // `ManaCost::summary()` renders every pip kind (hybrid, Phyrexian, {C},
    // {S}, ...) in Oracle letters; the old hand-rolled match printed
    // `{White/Black}` and {C} as generic. An empty cost stays "" (the card
    // view shows nothing for a 0-symbol cost, where summary() says "{0}").
    if cost.symbols.is_empty() {
        return String::new();
    }
    cost.summary()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog;
    use crate::game::GameState;
    use crate::game::TriggerPush;
    use crate::net::HandCardView;
    use crate::player::Player;

    fn two_player_game() -> GameState {
        GameState::new(vec![
            Player::new(0, "P0"),
            Player::new(1, "P1"),
        ])
    }

    /// An ability is named after its source once that has left the table, but
    /// not after one only its owner can see.
    /// A bot, or a person who picked no portrait, shows their commander's.
    #[test]
    fn a_commander_is_the_portrait_nobody_picked() {
        let mut state = crate::demo::build_demo_state();
        assert!(super::project(&state, 0).players[1].look.is_plain());
        state.seat_commanders(1, vec![crate::catalog::isamaru_hound_of_konda()]);
        assert_eq!(super::project(&state, 0).players[1].look.portrait, "Isamaru, Hound of Konda");
        state.players[1].look.portrait = "Forest".into();
        assert_eq!(super::project(&state, 0).players[1].look.portrait, "Forest");
    }

    #[test]
    fn an_ability_keeps_the_name_of_a_source_that_is_gone() {
        let mut g = two_player_game();
        g.step = crate::game::TurnStep::PreCombatMain;
        g.priority.player_with_priority = 0;
        let wilds = g.add_card_to_battlefield(0, catalog::evolving_wilds());
        let fetch = crate::game::GameAction::ActivateAbility {
            card_id: wilds,
            ability_index: 0,
            target: None,
            additional_targets: vec![],
            x_value: None,
            mode: None,
        };
        g.perform_action(fetch).unwrap();
        assert!(g.players[0].graveyard.iter().any(|c| c.id == wilds));
        let named = |g: &GameState| match &project(g, 1).stack[0] {
            StackItemView::Known(k) => k.name.clone(),
            hidden => panic!("{hidden:?}"),
        };
        assert_eq!(named(&g), "Evolving Wilds");
        let card = g.players[0].graveyard.remove(0);
        g.players[0].hand.push(card);
        assert_eq!(named(&g), "Triggered ability");
    }

    #[test]
    fn project_surfaces_gravestorm_count() {
        // CR 702.69 — the view exposes the turn's permanents-to-graveyard
        // tally so the client can badge a Gravestorm count.
        let mut g = two_player_game();
        let a = g.add_card_to_battlefield(0, catalog::grizzly_bears());
        let b = g.add_card_to_battlefield(0, catalog::grizzly_bears());
        g.remove_from_battlefield_to_graveyard_raw(a);
        g.remove_from_battlefield_to_graveyard_raw(b);
        let view = project(&g, 0);
        assert_eq!(view.permanents_to_graveyard_this_turn, 2);
    }

    #[test]
    fn project_surfaces_the_mana_maze_colour_lock() {
        // The lock is only meaningful while a Mana Maze is on the battlefield,
        // and it must vanish with it.
        let mut g = two_player_game();
        g.step = crate::game::TurnStep::PreCombatMain;
        g.priority.player_with_priority = 0;
        let maze = g.add_card_to_battlefield(0, catalog::mana_maze());
        let bolt = g.add_card_to_hand(0, catalog::lightning_bolt());
        g.players[0].mana_pool.add(crate::mana::Color::Red, 5);
        g.perform_action(crate::game::types::GameAction::CastSpell {
            card_id: bolt,
            target: Some(crate::game::types::Target::Player(1)),
            additional_targets: vec![],
            mode: None,
            x_value: None,
        })
        .expect("cast");
        assert_eq!(
            project(&g, 0).players[0].locked_cast_colors,
            vec![crate::mana::Color::Red]
        );
        g.remove_from_battlefield_to_graveyard_raw(maze);
        assert!(project(&g, 0).players[0].locked_cast_colors.is_empty());
    }

    /// Cease-Fire's filtered cast lock is labelled for the HUD.
    #[test]
    fn filtered_cast_lock_surfaces_its_noun() {
        let mut g = two_player_game();
        assert!(project(&g, 0).players[1].locked_cast_kinds.is_empty());
        g.players[1]
            .cant_cast_matching_this_turn
            .push(crate::card::SelectionRequirement::Creature);
        assert_eq!(project(&g, 0).players[1].locked_cast_kinds, vec!["creature".to_string()]);
    }

    /// The three turn-scoped seat permissions/locks reach the client.
    #[test]
    fn turn_scoped_seat_flags_surface() {
        let mut g = two_player_game();
        let before = &project(&g, 0).players[0];
        assert!(!before.nonmana_abilities_locked);
        assert!(!before.creature_flash_this_turn);
        assert!(!before.graveyard_top_castable);
        g.players[0].cant_activate_nonmana_abilities_this_turn = true;
        g.players[0].creature_spells_as_flash_this_turn = true;
        g.players[0].cast_from_graveyard_top_this_turn = true;
        let after = &project(&g, 0).players[0];
        assert!(after.nonmana_abilities_locked);
        assert!(after.creature_flash_this_turn);
        assert!(after.graveyard_top_castable);
    }

    #[test]
    fn project_flags_plotted_exile_and_its_castability() {
        // CR 702.170d — a card plotted this turn is badged but not yet
        // castable; on a later turn it joins `castable_plotted`.
        let mut g = two_player_game();
        g.step = crate::game::TurnStep::PreCombatMain;
        let bolt = g.add_card_to_hand(0, catalog::lightning_bolt());
        let ctx = crate::game::effects::EffectContext::for_spell(
            0,
            Some(crate::game::types::Target::Permanent(bolt)),
            0,
            0,
        );
        g.resolve_effect(
            &crate::effect::Effect::Move {
                what: crate::effect::Selector::Target(0),
                to: crate::effect::ZoneDest::ExilePlotted,
            },
            &ctx,
        )
        .expect("plot it");
        let view = project(&g, 0);
        assert!(view.exile.iter().any(|c| c.id == bolt && c.plotted));
        assert!(view.castable_plotted.is_empty(), "not the turn it was plotted");
        g.plotted_this_turn.clear();
        assert_eq!(project(&g, 0).castable_plotted, vec![bolt]);
    }

    #[test]
    fn project_surfaces_no_combat_damage_and_phase_pin() {
        let mut g = two_player_game();
        let pirates = g.add_card_to_battlefield(0, catalog::kukemssa_pirates());
        let plain = g.add_card_to_battlefield(0, catalog::grizzly_bears());
        g.assigns_no_combat_damage_this_turn.push(pirates);
        let phaser = |extra: Vec<crate::card::Keyword>| crate::card::CardDefinition {
            keywords: [vec![crate::card::Keyword::Phasing], extra].concat(),
            ..catalog::grizzly_bears()
        };
        let ghost = g.add_card_to_battlefield(0, phaser(vec![]));
        let pinned =
            g.add_card_to_battlefield(0, phaser(vec![crate::card::Keyword::CantPhaseOut]));
        let v = project(&g, 0);
        let at = |id| v.battlefield.iter().find(|p| p.id == id).unwrap();
        assert!(at(pirates).assigns_no_combat_damage, "traded its damage away");
        assert!(!at(plain).assigns_no_combat_damage);
        assert!(at(pinned).pinned_in_phase, "phasing that can't fire");
        assert!(!at(ghost).pinned_in_phase, "plain phasing still ducks out");
    }

    #[test]
    fn project_surfaces_wont_untap() {
        // A creature enchanted by Plumes of Peace (a `PreventUntap` static)
        // reads as `wont_untap`; an unencumbered one does not.
        let mut g = two_player_game();
        let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
        let free = g.add_card_to_battlefield(0, catalog::grizzly_bears());
        let aura = g.add_card_to_battlefield(0, catalog::plumes_of_peace());
        g.battlefield_find_mut(aura).unwrap().attached_to = Some(bear);
        let v = project(&g, 0);
        assert!(v.battlefield.iter().find(|p| p.id == bear).unwrap().wont_untap, "locked");
        assert!(!v.battlefield.iter().find(|p| p.id == free).unwrap().wont_untap, "free");
    }

    #[test]
    fn project_surfaces_void_active() {
        // EOE Void — the view flags a seat whose Void condition is met so the
        // client can show a "✦ Void" chip.
        let mut g = two_player_game();
        assert!(!project(&g, 0).players[0].void_active, "dormant by default");
        let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
        g.remove_from_battlefield_to_graveyard_raw(bear); // a nonland permanent left
        assert!(project(&g, 0).players[0].void_active, "nonland leaving the battlefield → Void");
    }

    #[test]
    fn project_surfaces_experience() {
        // The view exposes each seat's experience-counter count so the client
        // can badge an experience chip (Mizzix/Ezuri decks).
        let mut g = two_player_game();
        assert_eq!(project(&g, 0).players[0].experience, 0, "none by default");
        g.players[0].experience = 3;
        assert_eq!(project(&g, 0).players[0].experience, 3, "surfaced to the view");
    }

    #[test]
    fn project_surfaces_at_max_speed() {
        // CR 702.179c — the view pre-derives the max-speed flag so the client
        // can highlight live "Max speed —" abilities.
        let mut g = two_player_game();
        g.players[0].speed = 3;
        assert!(!project(&g, 0).players[0].at_max_speed, "speed 3 is not max");
        g.players[0].speed = 4;
        assert!(project(&g, 0).players[0].at_max_speed, "speed 4 is max speed");
    }

    #[test]
    fn spectator_view_hides_every_hand_and_marks_sentinel_seat() {
        let mut g = two_player_game();
        g.add_card_to_hand(0, catalog::plains());
        g.add_card_to_hand(1, catalog::plains());

        // A seated player sees their own hand as Known.
        let seat0 = project(&g, 0);
        assert!(matches!(seat0.players[0].hand[0], HandCardView::Known(_)));
        assert!(matches!(seat0.players[1].hand[0], HandCardView::Hidden { .. }));

        // A spectator sees no seat and every hand hidden.
        let spec = project_spectator(&g);
        assert_eq!(spec.your_seat, crate::net::SPECTATOR_SEAT);
        assert!(
            spec.players.iter().all(|p| p
                .hand
                .iter()
                .all(|c| matches!(c, HandCardView::Hidden { .. }))),
            "spectator must not see any player's hand contents",
        );
        // Public board state is still visible (life totals project through).
        assert_eq!(spec.players.len(), 2);
        // No cast/attack/block affordances for a non-seated viewer.
        assert!(spec.castable_hand.is_empty());
        assert!(spec.legal_attackers.is_empty());
        assert!(spec.legal_blockers.is_empty());
    }

    #[test]
    fn spectator_sees_a_decision_is_pending_but_not_its_contents() {
        use crate::decision::Decision;
        let mut g = two_player_game();
        g.add_card_to_hand(0, catalog::plains());
        // Install a discard decision for seat 0.
        let hand: Vec<(crate::card::CardId, String)> = g.players[0]
            .hand
            .iter()
            .map(|c| (c.id, c.definition.name.to_string()))
            .collect();
        g.pending_decision = Some(Box::new(crate::game::types::PendingDecision {
            decision: Decision::Discard { player: 0, count: 1, hand },
            resume: crate::game::types::ResumeContext::CleanupDiscard { player: 0 },
        }));

        let spec = project_spectator(&g);
        let pd = spec.pending_decision.expect("spectator sees a decision is pending");
        assert_eq!(pd.acting_player, 0);
        assert!(pd.decision.is_none(), "spectator must not see decision contents");
    }

    #[test]
    fn format_mana_cost_renders_pip_letters_not_debug_names() {
        use crate::mana::{cost, generic, hybrid, mono_hybrid, phyrexian, w, b, Color, ManaCost};
        // Two-color hybrid renders as {W/B}, not the Debug {White/Black}.
        assert_eq!(
            format_mana_cost(&cost(&[generic(1), hybrid(Color::White, Color::Black)])),
            "{1}{W/B}",
        );
        // Phyrexian renders {B/P}.
        assert_eq!(format_mana_cost(&cost(&[phyrexian(Color::Black)])), "{B/P}");
        // Mono-hybrid renders {2/R}.
        assert_eq!(format_mana_cost(&cost(&[mono_hybrid(2, Color::Red)])), "{2/R}");
        // Plain colored + generic.
        assert_eq!(format_mana_cost(&cost(&[generic(2), w(), b()])), "{2}{W}{B}");
        // Empty cost stays the empty string (not "{0}").
        assert_eq!(format_mana_cost(&ManaCost::new(vec![])), "");
    }

    #[test]
    fn prevention_shields_surface_in_the_view() {
        use crate::game::types::{PreventionShield, PreventionTarget};
        let mut state = two_player_game();
        let bear = state.add_card_to_battlefield(1, catalog::grizzly_bears());
        state.turn.prevention_shields.push(PreventionShield {
            target: PreventionTarget::Player(0),
            ..Default::default()
        });
        state.turn.prevention_shields.push(PreventionShield {
            target: PreventionTarget::Permanent(bear),
            remaining: Some(2),
            ..Default::default()
        });
        // A Kill-Suit Cultist "destroy on next damage" shield on a second
        // creature reads as `doomed_next_damage`, NOT as protection.
        let doomed = state.add_card_to_battlefield(1, catalog::grizzly_bears());
        state.turn.prevention_shields.push(PreventionShield {
            target: PreventionTarget::Permanent(doomed),
            destroy: true,
            one_event: true,
            ..Default::default()
        });
        state.damage_cant_be_prevented_this_turn = true;
        let v = project(&state, 0);
        assert!(v.players[0].has_prevention_shield, "P0 is shielded");
        assert!(!v.players[1].has_prevention_shield, "P1 is not");
        let bear_v = v.battlefield.iter().find(|p| p.id == bear).unwrap();
        assert!(bear_v.has_prevention_shield, "protective shield surfaces");
        assert!(!bear_v.doomed_next_damage);
        let doomed_v = v.battlefield.iter().find(|p| p.id == doomed).unwrap();
        assert!(doomed_v.doomed_next_damage, "destroy shield reads as doomed");
        assert!(!doomed_v.has_prevention_shield, "a destroy shield is not protection");
        assert_eq!(bear_v.prevention_remaining, Some(2), "the next-2 shield's points");
        assert_eq!(v.players[0].prevention_remaining, None, "a blanket player fog");
        assert!(v.damage_cant_be_prevented_this_turn);
    }

    /// CR 615.8/615.9 — a one-instance shield reports as a whole-hit shield
    /// with its named source, not as a blanket "all damage this turn".
    #[test]
    fn next_instance_shield_reports_its_source_not_a_blanket_fog() {
        use crate::game::types::{PreventionShield, PreventionTarget};
        let mut state = two_player_game();
        let dragon = state.add_card_to_battlefield(1, catalog::shivan_dragon());
        state.turn.prevention_shields.push(PreventionShield {
            target: PreventionTarget::Player(0),
            source: Some(dragon),
            source_color: Some(crate::mana::Color::Red),
            one_event: true,
            ..Default::default()
        });
        let v = project(&state, 0);
        let p0 = &v.players[0];
        assert!(p0.has_prevention_shield);
        assert_eq!(p0.prevention_remaining, Some(0), "no point budget");
        assert_eq!(p0.prevention_next_instances, 1);
        assert_eq!(p0.prevention_source_names, vec!["Shivan Dragon".to_string()]);
        assert_eq!(p0.prevention_source_colors, vec![crate::mana::Color::Red]);
    }

    /// CR 701.20: a look at a hand shows the cards in it then, not the ones
    /// drawn after it.
    #[test]
    fn a_look_at_a_hand_does_not_show_later_draws() {
        let mut state = two_player_game();
        state.add_card_to_hand(1, catalog::grizzly_bears());
        state.note_hand_seen(0, 1);
        assert!(project(&state, 0).players[1].hand_revealed_to_viewer);
        state.add_card_to_library(1, catalog::forest());
        state.draw_one(1, &mut vec![]);
        let theirs = &project(&state, 0).players[1];
        assert!(matches!(&theirs.hand[0], HandCardView::Known(k) if k.name == "Grizzly Bears"));
        assert!(matches!(theirs.hand[1], HandCardView::Hidden { .. }), "the draw is hidden");
        assert!(!theirs.hand_revealed_to_viewer);
    }

    /// A one-shot reveal of a library's top (Aven Windreader) shows that card
    /// and, once it has gone, not the one under it.
    #[test]
    fn a_revealed_top_card_takes_the_reveal_with_it() {
        let mut state = two_player_game();
        state.add_card_to_library(1, catalog::forest());
        state.add_card_to_library(1, catalog::island());
        // Cards nobody has looked at.
        state.players[1].library.iter_mut().for_each(|c| c.known_to = 0);
        state.note_library_top_revealed(1);
        for viewer in [0, 1] {
            assert_eq!(project(&state, viewer).players[1].library.known_top.len(), 1);
        }
        state.players[1].library.remove(0);
        for viewer in [0, 1] {
            assert!(project(&state, viewer).players[1].library.known_top.is_empty());
        }
    }

    /// CR 724.4 / 724.5: whoever controls the player to act sees their hand
    /// and gets their choices; the player gets none.
    #[test]
    fn a_controlled_players_choices_go_to_their_controller() {
        use crate::decision::Decision;
        let mut state = two_player_game();
        state.step = crate::game::TurnStep::PreCombatMain;
        state.active_player_idx = 1;
        state.priority.player_with_priority = 1;
        let land = state.add_card_to_hand(1, catalog::forest());
        let free = state.add_card_to_hand(1, catalog::memnite());
        assert!(project(&state, 1).castable_hand.contains(&free));
        state.set_player_controller(1, Some(0));
        let (boss, player) = (project(&state, 0), project(&state, 1));
        assert!(boss.castable_hand.contains(&free) && !player.castable_hand.contains(&free));
        assert!(boss.you_act() && !player.you_act(), "the client passes their priority");
        assert!(boss.declares_attacks(0) && !player.declares_blocks(1));
        assert!(boss.players[1].hand.iter().any(|c| matches!(c, HandCardView::Known(k) if k.id == land)));
        // Drawn while controlled: shown too.
        state.add_card_to_library(1, catalog::island());
        state.draw_one(1, &mut vec![]);
        assert!(project(&state, 0).players[1].hand.iter().all(|c| matches!(c, HandCardView::Known(_))));

        state.add_card_to_library(1, catalog::island());
        let opt = state.add_card_to_hand(1, catalog::opt());
        state.players[1].mana_pool.add(crate::mana::Color::Blue, 1);
        state.players[1].wants_ui = true;
        state
            .perform_action(crate::game::GameAction::CastSpell {
                card_id: opt,
                target: None,
                additional_targets: vec![],
                mode: None,
                x_value: None,
            })
            .expect("cast Opt");
        crate::game::drain_stack(&mut state);
        assert!(matches!(state.pending_decision.as_ref().map(|p| &p.decision), Some(Decision::Scry { .. })));
        let asked = project(&state, 0).pending_decision.expect("asked");
        assert!(asked.acting_player == 0 && asked.decision.is_some());
        assert!(project(&state, 1).pending_decision.expect("someone is").decision.is_none());
    }

    /// Telepathy publishes opponents' hands one-way, and the view says so.
    #[test]
    fn telepathy_reveals_opponent_hands_one_way() {
        let mut state = two_player_game();
        state.add_card_to_hand(1, catalog::grizzly_bears());
        state.add_card_to_hand(0, catalog::grizzly_bears());
        let v = project(&state, 0);
        assert!(!v.players[1].hand_revealed_to_viewer);
        assert!(matches!(v.players[1].hand[0], crate::net::HandCardView::Hidden { .. }));
        state.add_card_to_battlefield(0, catalog::telepathy());
        let v = project(&state, 0);
        assert!(v.players[1].hand_revealed_to_viewer);
        assert!(matches!(v.players[1].hand[0], crate::net::HandCardView::Known(_)));
        // Your own hand isn't "revealed to you"; the opponent still can't see it.
        assert!(!v.players[0].hand_revealed_to_viewer);
        let their_view = project(&state, 1);
        assert!(!their_view.players[0].hand_revealed_to_viewer);
        assert!(matches!(their_view.players[0].hand[0], crate::net::HandCardView::Hidden { .. }));
    }

    /// Energy Field's blanket shield reads as full immunity in the view.
    #[test]
    fn energy_field_reads_as_full_damage_prevention() {
        let mut state = two_player_game();
        assert!(!project(&state, 0).players[0].damage_fully_prevented);
        state.add_card_to_battlefield(0, catalog::energy_field());
        assert!(project(&state, 0).players[0].damage_fully_prevented);
    }

    /// The Lattice permission and the combat-damage redirect surface per-view.
    #[test]
    fn lattice_permission_and_damage_redirect_surface() {
        let mut state = two_player_game();
        let v = project(&state, 0);
        assert!(!v.spend_mana_as_any_color);
        assert!(v.players[0].damage_redirect_to.is_none());
        state.add_card_to_battlefield(1, catalog::mycosynth_lattice());
        let wall = state.add_card_to_battlefield(1, catalog::grizzly_bears());
        state.combat_damage_redirect_this_turn.push((0, wall));
        let v = project(&state, 0);
        assert!(v.spend_mana_as_any_color, "the Lattice is a global permission");
        assert_eq!(
            v.players[0].damage_redirect_to.as_ref().map(|(_, n)| n.as_str()),
            Some("Grizzly Bears"),
        );
    }

    /// A source whose damage is prevented for the turn reads as defanged.
    #[test]
    fn source_side_prevention_surfaces_on_the_permanent() {
        let mut state = two_player_game();
        let bear = state.add_card_to_battlefield(1, catalog::grizzly_bears());
        state.damage_prevented_sources.push(crate::game::types::PreventedSource::new(bear));
        let v = project(&state, 0);
        assert!(v.battlefield.iter().find(|p| p.id == bear).unwrap().damage_prevented_as_source);
        // CR 615.12 — with prevention off, the shield reports as inert.
        state.damage_cant_be_prevented_this_turn = true;
        let v = project(&state, 0);
        assert!(!v.battlefield.iter().find(|p| p.id == bear).unwrap().damage_prevented_as_source);
    }

    /// A color-scoped shield (Avacyn) surfaces its restriction, and stacked
    /// next-N shields sum.
    #[test]
    fn prevention_detail_reports_points_and_source_colors() {
        use crate::game::types::{PreventionShield, PreventionTarget};
        let mut state = two_player_game();
        let bear = state.add_card_to_battlefield(0, catalog::grizzly_bears());
        for n in [2, 3] {
            state.turn.prevention_shields.push(PreventionShield {
                target: PreventionTarget::Permanent(bear),
                remaining: Some(n),
                ..Default::default()
            });
        }
        state.turn.prevention_shields.push(PreventionShield {
            target: PreventionTarget::Player(0),
            source_color: Some(crate::mana::Color::Red),
            ..Default::default()
        });
        let v = project(&state, 0);
        let bear_v = v.battlefield.iter().find(|p| p.id == bear).unwrap();
        assert_eq!(bear_v.prevention_remaining, Some(5), "stacked shields sum");
        assert!(bear_v.prevention_source_colors.is_empty());
        assert_eq!(v.players[0].prevention_source_colors, vec![crate::mana::Color::Red]);
    }

    #[test]
    fn goaded_and_monstrous_surface_in_the_view() {
        let mut state = two_player_game();
        let a = state.add_card_to_battlefield(1, catalog::grizzly_bears());
        let b = state.add_card_to_battlefield(0, catalog::grizzly_bears());
        state.battlefield_find_mut(a).unwrap().goaded_by = vec![0];
        state.battlefield_find_mut(b).unwrap().monstrous = true;
        let v = project(&state, 0);
        assert!(v.battlefield.iter().find(|p| p.id == a).unwrap().goaded);
        assert!(v.battlefield.iter().find(|p| p.id == b).unwrap().monstrous);
        assert!(!v.battlefield.iter().find(|p| p.id == a).unwrap().monstrous);
    }

    #[test]
    fn continuous_legendary_grant_surfaces_in_the_view() {
        let mut state = two_player_game();
        let bear = state.add_card_to_battlefield(0, catalog::grizzly_bears());
        // A vanilla creature isn't legendary...
        assert!(!project(&state, 0).battlefield.iter().find(|p| p.id == bear).unwrap().is_legendary);
        // ...until Leyline of Singularity grants the supertype (CR 704.5j).
        state.add_card_to_battlefield(0, catalog::leyline_of_singularity());
        assert!(project(&state, 0).battlefield.iter().find(|p| p.id == bear).unwrap().is_legendary);
    }

    #[test]
    fn suspected_surfaces_in_the_view() {
        let mut state = two_player_game();
        let a = state.add_card_to_battlefield(0, catalog::grizzly_bears());
        let b = state.add_card_to_battlefield(0, catalog::grizzly_bears());
        state.battlefield_find_mut(a).unwrap().suspected = true;
        let v = project(&state, 0);
        assert!(v.battlefield.iter().find(|p| p.id == a).unwrap().suspected);
        assert!(!v.battlefield.iter().find(|p| p.id == b).unwrap().suspected);
    }

    #[test]
    fn lifegain_lock_surfaces_in_the_view() {
        let mut state = two_player_game();
        // Sunspine Lynx locks lifegain for every player (CR 119.7).
        state.add_card_to_battlefield(0, catalog::sunspine_lynx());
        let v = project(&state, 0);
        assert!(v.players[0].cannot_gain_life, "controller's lifegain is locked");
        assert!(v.players[1].cannot_gain_life, "opponent's lifegain is locked too");
    }

    #[test]
    fn life_lock_surfaces_in_the_view() {
        let mut state = two_player_game();
        assert!(!project(&state, 0).players[0].life_locked, "not locked by default");
        state.players[0].life_locked_this_turn = true;
        let v = project(&state, 0);
        assert!(v.players[0].life_locked, "controller's frozen life total surfaces");
        assert!(!v.players[1].life_locked, "opponent's life total is not frozen");
    }

    #[test]
    fn player_hexproof_surfaces_in_the_view() {
        let mut state = two_player_game();
        // Aegis of the Gods grants its controller hexproof (CR 702.11).
        state.add_card_to_battlefield(0, catalog::aegis_of_the_gods());
        let v = project(&state, 0);
        assert!(v.players[0].has_hexproof, "controller's hexproof is surfaced");
        assert!(!v.players[1].has_hexproof, "the opponent has no hexproof");
    }

    #[test]
    fn kaya_static_hides_opponent_hexproof_from_that_viewer() {
        let mut state = two_player_game();
        // Player 1 has hexproof (Aegis); player 0 controls Kaya's ignore-static.
        state.add_card_to_battlefield(1, catalog::aegis_of_the_gods());
        state.add_card_to_battlefield(0, catalog::kaya_bane_of_the_dead());
        // From Kaya's controller (seat 0), the opponent no longer reads hexproof.
        assert!(!project(&state, 0).players[1].has_hexproof, "Kaya's controller ignores it");
        // From the opponent's own seat (seat 1), their hexproof still shows.
        assert!(project(&state, 1).players[1].has_hexproof, "self-view keeps hexproof");
    }

    #[test]
    fn detained_surfaces_in_the_view() {
        let mut state = two_player_game();
        let a = state.add_card_to_battlefield(0, catalog::grizzly_bears());
        let b = state.add_card_to_battlefield(0, catalog::grizzly_bears());
        state.battlefield_find_mut(a).unwrap().detained_by = Some(1);
        let v = project(&state, 0);
        assert!(v.battlefield.iter().find(|p| p.id == a).unwrap().detained);
        assert!(!v.battlefield.iter().find(|p| p.id == b).unwrap().detained);
    }

    #[test]
    fn devotion_surfaces_per_color_in_the_view() {
        let mut state = two_player_game();
        // P0: Erebos ({3}{B}) + Gray Merchant ({3}{B}{B}) → 3 black pips.
        state.add_card_to_battlefield(0, catalog::erebos_god_of_the_dead());
        state.add_card_to_battlefield(0, catalog::gray_merchant_of_asphodel());
        let v = project(&state, 0);
        // Index 2 = Black (W,U,B,R,G).
        assert_eq!(v.players[0].devotion[2], 3, "devotion to black = 3");
        assert_eq!(v.players[0].devotion[0], 0, "no white devotion");
        assert_eq!(v.players[1].devotion[2], 0, "opponent has no devotion");
    }

    /// CR 702.36b — the view reports the real morph price, discounted by a
    /// `FaceDownSpellsCostLess` static the viewer controls (Dream Chisel).
    #[test]
    fn face_down_cast_cost_reflects_a_morph_discount() {
        let mut state = two_player_game();
        assert_eq!(project(&state, 0).face_down_cast_cost, 3, "the flat morph cast");
        state.add_card_to_battlefield(0, catalog::dream_chisel());
        assert_eq!(project(&state, 0).face_down_cast_cost, 2, "Dream Chisel shaves one generic");
        assert_eq!(project(&state, 1).face_down_cast_cost, 3, "the opponent pays full");
    }

    /// CR 106.6 — restricted floating mana is projected with the clause that
    /// limits it, since `mana_pool.total()` leaves it out.
    #[test]
    fn restricted_mana_is_projected_with_its_clause() {
        let mut state = two_player_game();
        state.players[0].mana_pool.add_restricted(
            crate::mana::Color::Red,
            2,
            crate::mana::SpendRestriction::CreatureOnly,
        );
        let v = project(&state, 0);
        assert_eq!(v.players[0].mana_pool.total(), 0, "restricted mana isn't freely spendable");
        assert_eq!(
            v.players[0].restricted_mana,
            vec![("{R}".to_string(), 2, "only creature spells".to_string())],
        );
    }

    /// CR 708.7 — the turn-up price rides the controller's own view (with the
    /// per-graveyard disguise discount folded in) and never the opponent's.
    #[test]
    fn turn_up_cost_label_is_controller_only_and_discounted() {
        let mut state = two_player_game();
        state.step = crate::TurnStep::PreCombatMain;
        let hidden = state.add_card_to_hand(0, catalog::fugitive_codebreaker());
        state.players[0].mana_pool.add_colorless(3);
        state
            .perform_action(crate::game::types::GameAction::CastFaceDown { card_id: hidden })
            .expect("cast face down");
        crate::game::drain_stack(&mut state);
        let label = |s: &GameState, seat: usize| {
            project(s, seat)
                .battlefield
                .iter()
                .find(|p| p.id == hidden)
                .and_then(|p| p.turn_up_cost_label.clone())
        };
        assert_eq!(label(&state, 0).as_deref(), Some("{5}{R}"), "printed disguise cost");
        assert_eq!(label(&state, 1), None, "the opponent isn't told");
        for _ in 0..4 {
            state.add_card_to_graveyard(0, catalog::lightning_bolt());
        }
        assert_eq!(label(&state, 0).as_deref(), Some("{1}{R}"), "four instants shave four");
    }

    #[test]
    fn face_down_permanent_hidden_from_opponent_visible_to_controller() {
        let mut state = two_player_game();
        let top = state.next_id();
        state.players[0].library.insert(
            0,
            crate::card::CardInstance::new(top, catalog::grizzly_bears(), 0),
        );
        let ctx = crate::game::effects::EffectContext::for_ability(top, 0, None);
        let mut events = vec![];
        state.manifest_card(top, 0, &ctx, &mut events);

        // Controller (seat 0) sees the face-down flag and the real name.
        let own = project(&state, 0);
        let mine = own.battlefield.iter().find(|p| p.id == top).unwrap();
        assert!(mine.face_down);
        assert_eq!(mine.name, "", "the public name stays blank");
        assert_eq!(mine.face_down_name.as_deref(), Some("Grizzly Bears"));

        // Opponent (seat 1) sees a nameless 2/2 with no peek.
        let opp = project(&state, 1);
        let theirs = opp.battlefield.iter().find(|p| p.id == top).unwrap();
        assert!(theirs.face_down);
        assert_eq!(theirs.name, "");
        assert!(theirs.face_down_name.is_none(), "opponent can't peek");
    }

    #[test]
    fn face_down_spell_on_stack_hidden_from_opponent_named_for_caster() {
        let mut state = two_player_game();
        let id = state.next_id();
        let mut card = crate::card::CardInstance::new(id, catalog::grizzly_bears(), 0);
        card.turn_face_down();
        state.stack.push(crate::game::StackItem::Spell {
            card: Box::new(card),
            caster: 0,
            target: None,
            additional_targets: vec![],
            mode: None,
            x_value: 0,
            converged_value: 0,
            mana_spent: 0,
            uncounterable: false,
        });

        // Caster (seat 0) sees the real name of their own face-down spell.
        let own = project(&state, 0);
        match &own.stack[0] {
            StackItemView::Known(k) => assert_eq!(k.name, "Grizzly Bears"),
            other => panic!("caster should see a Known item, got {other:?}"),
        }

        // Opponent (seat 1) and spectators get the Hidden view.
        let opp = project(&state, 1);
        assert!(
            matches!(opp.stack[0], StackItemView::Hidden { source, controller } if source == id && controller == 0),
            "opponent must not see face-down spell identity"
        );
        let spec = super::project_spectator(&state);
        assert!(matches!(spec.stack[0], StackItemView::Hidden { .. }));
    }

    #[test]
    fn own_hand_is_known_opponent_hidden() {
        let mut state = two_player_game();
        state.add_card_to_hand(0, catalog::plains());
        state.add_card_to_hand(1, catalog::swamp());

        let view_p0 = project(&state, 0);
        assert!(matches!(view_p0.players[0].hand[0], HandCardView::Known(_)));
        assert!(matches!(view_p0.players[1].hand[0], HandCardView::Hidden { .. }));

        let view_p1 = project(&state, 1);
        assert!(matches!(view_p1.players[0].hand[0], HandCardView::Hidden { .. }));
        assert!(matches!(view_p1.players[1].hand[0], HandCardView::Known(_)));
    }

    #[test]
    fn library_size_public_contents_hidden() {
        let mut state = two_player_game();
        state.add_card_to_library(0, catalog::plains());
        state.add_card_to_library(0, catalog::plains());

        let view = project(&state, 1);
        assert_eq!(view.players[0].library.size, 2);
        assert!(view.players[0].library.known_top.is_empty());
    }

    #[test]
    fn stack_item_kind_distinguishes_spell_from_trigger() {
        use crate::effect::Effect;
        use crate::game::StackItem;
        let mut g = two_player_game();
        let bolt_id = g.add_card_to_battlefield(0, catalog::lightning_bolt());
        let bolt = g.battlefield_find(bolt_id).cloned().unwrap();
        g.battlefield.retain(|c| c.id != bolt_id);
        // Push one Spell and one Trigger sourced from the same card.
        g.stack.push(StackItem::Spell {
            card: Box::new(bolt),
            caster: 0,
            target: None,
            additional_targets: vec![],
            mode: None,
            x_value: 0,
            converged_value: 0,
            mana_spent: 0,
            uncounterable: false,
        });
        g.stack.push(TriggerPush::new(bolt_id, 0, Effect::Noop).build());
        let v = project(&g, 0);
        assert_eq!(v.stack.len(), 2);
        match &v.stack[0] {
            StackItemView::Known(k) => assert_eq!(k.kind, StackItemKind::Spell),
            _ => panic!("expected Known"),
        }
        match &v.stack[1] {
            StackItemView::Known(k) => assert_eq!(k.kind, StackItemKind::Trigger),
            _ => panic!("expected Known"),
        }
    }

    #[test]
    fn stack_view_surfaces_all_targets_for_multi_target_spell() {
        use crate::game::StackItem;
        use crate::game::types::Target;
        let mut g = two_player_game();
        let bolt_id = g.add_card_to_battlefield(0, catalog::lightning_bolt());
        let bolt = g.battlefield_find(bolt_id).cloned().unwrap();
        g.battlefield.retain(|c| c.id != bolt_id);
        g.stack.push(StackItem::Spell {
            card: Box::new(bolt),
            caster: 0,
            target: Some(Target::Player(1)),
            additional_targets: vec![Target::Player(0)],
            mode: None,
            x_value: 0,
            converged_value: 0,
            mana_spent: 0,
            uncounterable: false,
        });
        let v = project(&g, 0);
        match &v.stack[0] {
            StackItemView::Known(k) => {
                assert_eq!(k.target, Some(Target::Player(1)));
                assert_eq!(k.additional_targets, vec![Target::Player(0)],
                    "view must surface slots 1+ so the UI can arrow every target");
            }
            _ => panic!("expected Known"),
        }
    }

    /// The (target, additional targets) seat `seat` sees on the stack item at
    /// `idx`.
    fn stack_targets(
        g: &GameState,
        seat: usize,
        idx: usize,
    ) -> (Option<crate::game::types::Target>, Vec<crate::game::types::Target>) {
        match &project(g, seat).stack[idx] {
            StackItemView::Known(k) => (k.target.clone(), k.additional_targets.clone()),
            other => panic!("expected Known, got {other:?}"),
        }
    }

    /// Regression (client arrows from triggers that don't target): a trigger's
    /// slot 0 binding is not a target. Kazuul, Tyrant of the Cliffs' "create
    /// an Ogre unless that creature's controller pays {3}" binds the attacking
    /// player in slot 0 (`PlayerRef::Target(0)`); the engine still resolves
    /// through it, the view shows no target, so the client draws no arrow.
    #[test]
    fn attack_trigger_binding_projects_no_target() {
        use crate::game::GameAction;
        use crate::game::types::{Attack, AttackTarget, Target};
        let mut g = crate::game::two_player_game();
        let kazuul = g.add_card_to_battlefield(0, catalog::kazuul_tyrant_of_the_cliffs());
        let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
        g.clear_sickness(bear);
        g.active_player_idx = 1;
        g.step = crate::game::types::TurnStep::DeclareAttackers;
        g.priority.player_with_priority = 1;
        g.perform_action(GameAction::DeclareAttackers(vec![Attack {
            attacker: bear,
            target: AttackTarget::Player(0),
        }]))
        .expect("attack");
        let Some(StackItem::Trigger { source, target, .. }) = g.stack.last() else {
            panic!("Kazuul's attack trigger is on the stack");
        };
        assert_eq!(*source, kazuul);
        assert_eq!(*target, Some(Target::Player(1)), "the engine still binds the attacking player");
        for seat in 0..2 {
            assert_eq!(stack_targets(&g, seat, 0), (None, vec![]), "seat {seat}");
        }
    }

    /// CR 702.21a — Ward's "counter that spell or ability" doesn't target:
    /// the Ward trigger projects no target, while the spell it answers still
    /// shows its own.
    #[test]
    fn ward_trigger_projects_no_target() {
        use crate::game::GameAction;
        use crate::game::types::Target;
        let mut g = crate::game::two_player_game();
        // Sedgemoor Witch: Ward—Pay 3 life.
        let witch = g.add_card_to_battlefield(0, catalog::sedgemoor_witch());
        let bolt = g.add_card_to_hand(1, catalog::lightning_bolt());
        g.players[1].mana_pool.add(crate::mana::Color::Red, 1);
        g.priority.player_with_priority = 1;
        g.perform_action(GameAction::CastSpell {
            card_id: bolt,
            target: Some(Target::Permanent(witch)),
            additional_targets: vec![],
            mode: None,
            x_value: None,
        })
        .expect("Bolt the Witch");
        assert_eq!(g.stack.len(), 2, "Bolt, then the Ward trigger");
        let Some(StackItem::Trigger { source, target, .. }) = g.stack.last() else {
            panic!("the Ward trigger is on top");
        };
        assert_eq!(*source, witch);
        assert_eq!(*target, Some(Target::Permanent(bolt)), "the engine still binds the spell");
        assert_eq!(stack_targets(&g, 0, 0), (Some(Target::Permanent(witch)), vec![]), "Bolt's arrow");
        assert_eq!(stack_targets(&g, 0, 1), (None, vec![]), "no arrow from Ward");
    }

    /// A trigger that targets keeps every target in the view: Flametongue
    /// Kavu's "4 damage to target creature" (slot 0) and Gavony Silversmith's
    /// "each of up to two target creatures" (slots 0 and 1).
    #[test]
    fn targeted_etb_trigger_projects_its_targets() {
        use crate::game::types::Target;
        for (card, n_targets) in [
            (catalog::flametongue_kavu as fn() -> crate::card::CardDefinition, 1),
            (catalog::gavony_silversmith, 2),
        ] {
            let mut g = crate::game::two_player_game();
            let name = card().name;
            let a = g.add_card_to_battlefield(1, catalog::grizzly_bears());
            let b = g.add_card_to_battlefield(1, catalog::grizzly_bears());
            let id = g.add_card_to_hand(0, card());
            g.players[0].mana_pool.add(crate::mana::Color::Red, 1);
            g.players[0].mana_pool.add(crate::mana::Color::White, 1);
            g.players[0].mana_pool.add_colorless(3);
            g.perform_action(crate::game::GameAction::CastSpell {
                card_id: id,
                target: None,
                additional_targets: vec![],
                mode: None,
                x_value: None,
            })
            .expect(name);
            g.resolve_top_of_stack().expect(name);
            let [StackItem::Trigger { target, additional_targets, .. }] = g.stack.as_slice() else {
                panic!("{name}: its ETB trigger is on the stack");
            };
            let chosen: Vec<&Target> = target.iter().chain(additional_targets).collect();
            assert_eq!(chosen.len(), n_targets, "{name}: {chosen:?}");
            assert!(
                chosen.iter().all(|t| [Target::Permanent(a), Target::Permanent(b)].contains(t)),
                "{name}: {chosen:?}",
            );
            assert_eq!(
                stack_targets(&g, 1, 0),
                (target.clone(), additional_targets.clone()),
                "{name}: every target surfaces",
            );
        }
    }

    #[test]
    fn marked_lethal_flags_doomed_creatures_in_view() {
        let mut state = two_player_game();
        let bear = state.add_card_to_battlefield(0, catalog::grizzly_bears()); // 2/2
        // No damage → not lethal.
        assert!(!project(&state, 0).battlefield.iter()
            .find(|p| p.id == bear).unwrap().marked_lethal);
        // 2 damage on a 2-toughness creature → marked lethal.
        state.battlefield.iter_mut().find(|c| c.id == bear).unwrap().damage = 2;
        assert!(project(&state, 0).battlefield.iter()
            .find(|p| p.id == bear).unwrap().marked_lethal);
    }

    #[test]
    fn named_card_is_surfaced_in_permanent_view() {
        let mut state = two_player_game();
        let needle = state.add_card_to_battlefield(0, catalog::pithing_needle());
        assert_eq!(project(&state, 0).battlefield.iter()
            .find(|p| p.id == needle).unwrap().named_card, None);
        state.battlefield.iter_mut().find(|c| c.id == needle).unwrap()
            .named_card = Some("Tormod's Crypt".into());
        assert_eq!(project(&state, 0).battlefield.iter()
            .find(|p| p.id == needle).unwrap().named_card.as_deref(),
            Some("Tormod's Crypt"));
    }

    #[test]
    fn chosen_color_is_surfaced_in_permanent_view() {
        let mut state = two_player_game();
        let heart = state.add_card_to_battlefield(0, catalog::coldsteel_heart());
        assert_eq!(project(&state, 0).battlefield.iter()
            .find(|p| p.id == heart).unwrap().chosen_color, None);
        state.battlefield_find_mut(heart).unwrap().chosen_color = Some(crate::mana::Color::Blue);
        assert_eq!(project(&state, 0).battlefield.iter()
            .find(|p| p.id == heart).unwrap().chosen_color, Some(crate::mana::Color::Blue));
    }

    #[test]
    fn soulbond_partner_is_surfaced_in_permanent_view() {
        let mut state = two_player_game();
        let a = state.add_card_to_battlefield(0, catalog::grizzly_bears());
        let b = state.add_card_to_battlefield(0, catalog::wolfir_silverheart());
        assert_eq!(project(&state, 0).battlefield.iter()
            .find(|p| p.id == a).unwrap().soulbond_partner, None);
        state.battlefield_find_mut(a).unwrap().soulbond_partner = Some(b);
        state.battlefield_find_mut(b).unwrap().soulbond_partner = Some(a);
        assert_eq!(project(&state, 0).battlefield.iter()
            .find(|p| p.id == a).unwrap().soulbond_partner, Some(b));
        // A stale link to an off-battlefield card is suppressed.
        state.remove_from_battlefield_to_graveyard_raw(b);
        assert_eq!(project(&state, 0).battlefield.iter()
            .find(|p| p.id == a).unwrap().soulbond_partner, None);
    }

    #[test]
    fn exile_zone_is_public_and_includes_owner() {
        let mut state = two_player_game();
        let id = state.add_card_to_battlefield(0, catalog::grizzly_bears());
        // Move it to exile directly.
        let idx = state.battlefield.iter().position(|c| c.id == id).unwrap();
        let card = state.battlefield.remove(idx);
        state.exile.push(card);

        // Both seats see the exile zone identically.
        let view0 = project(&state, 0);
        let view1 = project(&state, 1);
        assert_eq!(view0.exile.len(), 1);
        assert_eq!(view0.exile[0].name, "Grizzly Bears");
        assert_eq!(view0.exile[0].owner, 0);
        assert_eq!(view1.exile.len(), 1);
        assert_eq!(view1.exile[0].name, view0.exile[0].name);
    }

    #[test]
    fn face_down_exiled_card_is_masked_from_opponents() {
        let mut state = two_player_game();
        let id = state.add_card_to_battlefield(0, catalog::grizzly_bears());
        let idx = state.battlefield.iter().position(|c| c.id == id).unwrap();
        let mut card = state.battlefield.remove(idx);
        card.face_down = true;
        // CR 406.3 — exiled off the top unseen (Necropotence), nobody may look.
        card.known_to = 0;
        state.exile.push(card.clone());
        assert_eq!(project(&state, 0).exile[0].name, "Face-down card", "nor its owner");
        state.exile[0].known_to |= crate::card::seat_bit(0);

        let owner_view = project(&state, 0);
        assert_eq!(owner_view.exile[0].name, "Grizzly Bears", "controller sees the card");
        assert!(owner_view.exile[0].face_down);
        let opp_view = project(&state, 1);
        assert_eq!(opp_view.exile[0].name, "Face-down card", "opponent sees a mask");
        assert_eq!(opp_view.exile[0].mana_value, 0);
    }

    #[test]
    fn trigger_event_label_is_never_blank() {
        use crate::card::{EventKind, EventScope, EventSpec};
        // Every EventKind x EventScope pair must produce a non-empty label
        // (e.g. LifeGained/OpponentControl used to fall through to "").
        let kinds = [
            EventKind::EntersBattlefield,
            EventKind::CreatureDied,
            EventKind::LifeGained,
            EventKind::LifeLost,
            EventKind::DealtDamage,
            EventKind::CardDrawn,
            EventKind::SpellCast,
            EventKind::Attacks,
        ];
        let scopes = [
            EventScope::SelfSource,
            EventScope::YourControl,
            EventScope::OpponentControl,
            EventScope::AnotherOfYours,
            EventScope::AnyPlayer,
        ];
        for k in &kinds {
            for s in &scopes {
                let spec = EventSpec::new(k.clone(), *s);
                let label = trigger_event_label(&spec);
                assert!(!label.is_empty(),
                    "label for {:?}/{:?} must not be blank", k, s);
            }
        }
    }

    #[test]
    fn trigger_event_label_fallback_is_scope_aware() {
        use crate::card::{EventKind, EventScope, EventSpec};
        // A pair with no explicit arm uses the scope-aware fallback.
        let opp = EventSpec::new(EventKind::LifeGained, EventScope::OpponentControl);
        assert_eq!(trigger_event_label(&opp), "Opp trigger");
    }

    #[test]
    fn graveyard_is_public() {
        let mut state = two_player_game();
        let id = state.add_card_to_battlefield(0, catalog::grizzly_bears());
        // Move it to graveyard directly for test purposes.
        let idx = state.battlefield.iter().position(|c| c.id == id).unwrap();
        let card = state.battlefield.remove(idx);
        state.players[0].graveyard.push(card);

        let view = project(&state, 1);
        assert_eq!(view.players[0].graveyard.len(), 1);
        assert_eq!(view.players[0].graveyard[0].name, "Grizzly Bears");
    }

    /// CR 702.34a — flashback is a cast, so Catalyst Stone's cost shifts apply
    /// and the view advertises the price each seat will actually pay.
    #[test]
    fn cr_702_34a_graveyard_view_shows_shifted_flashback_costs() {
        let mut state = two_player_game();
        state.add_card_to_battlefield(0, catalog::catalyst_stone());
        let mine = state.add_card_to_graveyard(0, catalog::seize_the_day());
        let theirs = state.add_card_to_graveyard(1, catalog::seize_the_day());
        let mine_cost = project(&state, 0).players[0]
            .graveyard
            .iter()
            .find(|c| c.id == mine)
            .unwrap()
            .flashback_cost
            .clone()
            .expect("flashback");
        let theirs_cost = project(&state, 1).players[1]
            .graveyard
            .iter()
            .find(|c| c.id == theirs)
            .unwrap()
            .flashback_cost
            .clone()
            .expect("flashback");
        assert_eq!(mine_cost.cmc(), 1, "2R minus 2 generic");
        assert_eq!(theirs_cost.cmc(), 5, "2R plus 2 generic");
    }

    /// CR 702.34 — a graveyard tile says whether its flashback needs a
    /// target: the cursor arms for Predictive Preparations, Bestial
    /// Incursion (a token) casts straight away (2026-10-24 client report).
    #[test]
    fn cr_702_34_graveyard_view_says_whether_flashback_needs_a_target() {
        let mut state = two_player_game();
        let prep = state.add_card_to_graveyard(0, catalog::predictive_preparations());
        let beast = state.add_card_to_graveyard(0, catalog::bestial_incursion());
        let view = project(&state, 0);
        let entry = |id| view.players[0].graveyard.iter().find(|c| c.id == id).unwrap();
        assert!(entry(prep).flashback_cost.is_some() && entry(prep).needs_target, "Predictive Preparations targets");
        assert!(entry(beast).flashback_cost.is_some() && !entry(beast).needs_target, "Bestial Incursion does not");
    }

    #[test]
    fn graveyard_view_surfaces_recast_options() {
        let mut state = two_player_game();
        // Raven's Crime carries Retrace; the view should advertise it.
        let crime = state.add_card_to_graveyard(0, catalog::ravens_crime());
        let view = project(&state, 0);
        let entry = view.players[0].graveyard.iter().find(|c| c.id == crime).unwrap();
        assert!(entry.retrace, "Retrace flagged on graveyard view");
        assert!(entry.flashback_cost.is_none(), "no flashback cost for Raven's Crime");
    }

    #[test]
    fn graveyard_view_surfaces_scavenge_grant() {
        // Varolz grants scavenge to the controller's graveyard creatures; the
        // view advertises the cost only while a granting source is in play.
        let mut state = two_player_game();
        let dead = state.add_card_to_graveyard(0, catalog::grizzly_bears());
        let before = project(&state, 0);
        assert!(
            before.players[0].graveyard.iter().find(|c| c.id == dead).unwrap().scavenge_cost.is_none(),
            "no scavenge without Varolz",
        );
        state.add_card_to_battlefield(0, catalog::varolz_the_scar_striped());
        let after = project(&state, 0);
        assert!(
            after.players[0].graveyard.iter().find(|c| c.id == dead).unwrap().scavenge_cost.is_some(),
            "scavenge cost surfaced under Varolz",
        );
    }

    #[test]
    fn permanent_view_surfaces_squad_count() {
        // A creature cast paying Squad twice reports squad_count = 2; its token
        // copies (and plain casts) report None.
        let mut state = two_player_game();
        let id = state.add_card_to_battlefield(0, catalog::vanguard_suppressor());
        state.battlefield_find_mut(id).unwrap().squad_count = 2;
        let perm = project(&state, 0).battlefield.into_iter().find(|p| p.id == id).unwrap();
        assert_eq!(perm.squad_count, Some(2));
        let plain = state.add_card_to_battlefield(0, catalog::grizzly_bears());
        let pv = project(&state, 0).battlefield.into_iter().find(|p| p.id == plain).unwrap();
        assert_eq!(pv.squad_count, None);
    }

    #[test]
    fn permanent_view_surfaces_impending_countdown() {
        // An Overlord with time counters reports its impending countdown and
        // is projected as a non-creature; once the counters are gone it's a
        // creature with no countdown.
        let mut state = two_player_game();
        let id = state.add_card_to_battlefield(0, catalog::overlord_of_the_boilerbilges());
        state.battlefield_find_mut(id).unwrap()
            .add_counters(crate::card::CounterType::Time, 4);
        let perm = project(&state, 0).battlefield.into_iter().find(|p| p.id == id).unwrap();
        assert_eq!(perm.impending_counters, Some(4));
        assert!(!perm.card_types.contains(&crate::card::CardType::Creature), "non-creature while counting down");
        state.battlefield_find_mut(id).unwrap()
            .remove_counters(crate::card::CounterType::Time, 4);
        let perm = project(&state, 0).battlefield.into_iter().find(|p| p.id == id).unwrap();
        assert_eq!(perm.impending_counters, None);
        assert!(perm.card_types.contains(&crate::card::CardType::Creature), "creature once counters are gone");
    }

    #[test]
    fn permanent_view_includes_static_ability_labels() {
        // Top of the Class's printed statics ("Prepared creatures you control
        // get +1/+1 / have flying") surface in `static_ability_labels`.
        let mut state = two_player_game();
        let id = state.add_card_to_battlefield(0, catalog::top_of_the_class());
        let view = project(&state, 0);
        let perm = view.battlefield.iter().find(|p| p.id == id).unwrap();
        assert!(!perm.static_ability_labels.is_empty(),
            "Top of the Class has printed statics — view must surface them");
        assert!(
            perm.static_ability_labels.iter().any(|s| s.contains("Prepared")),
            "static_ability_labels should mention Prepared: {:?}",
            perm.static_ability_labels,
        );
    }

    #[test]
    fn permanent_view_labels_your_control_death_and_etb_triggers() {
        // Vindictive Xborg fires on "another creature you control dies"
        // (CreatureDied/YourControl) and Griffin Protector on "another creature
        // you control enters" (EntersBattlefield/YourControl). Both scopes now
        // carry a human event label rather than a bare effect string.
        let mut state = two_player_game();
        let vamp = state.add_card_to_battlefield(0, catalog::vindictive_vampire());
        let griffin = state.add_card_to_battlefield(0, catalog::griffin_protector());
        let view = project(&state, 0);
        let vp = view.battlefield.iter().find(|p| p.id == vamp).unwrap();
        assert!(vp.triggered_ability_labels.iter().any(|s| s.starts_with("Your creature dies:")),
            "death-of-ally trigger labelled: {:?}", vp.triggered_ability_labels);
        let gp = view.battlefield.iter().find(|p| p.id == griffin).unwrap();
        assert!(gp.triggered_ability_labels.iter().any(|s| s.starts_with("Your ETB:")),
            "ally-ETB trigger labelled: {:?}", gp.triggered_ability_labels);
    }

    #[test]
    fn permanent_view_surfaces_equipment_granted_triggers() {
        // Sword of Body and Mind grants a combat-damage trigger via
        // EquipBonus.triggered_abilities — the view must surface it.
        let mut state = two_player_game();
        let id = state.add_card_to_battlefield(0, catalog::sword_of_body_and_mind());
        let view = project(&state, 0);
        let perm = view.battlefield.iter().find(|p| p.id == id).unwrap();
        assert!(perm.triggered_ability_labels.iter().any(|s| s.starts_with("Combat dmg")),
            "equipment-granted combat trigger should appear: {:?}",
            perm.triggered_ability_labels);
    }

    #[test]
    fn permanent_view_static_ability_labels_empty_for_vanilla_creature() {
        // Grizzly Bears has no static abilities — the view's
        // static_ability_labels should be empty.
        let mut state = two_player_game();
        let id = state.add_card_to_battlefield(0, catalog::grizzly_bears());
        let view = project(&state, 0);
        let perm = view.battlefield.iter().find(|p| p.id == id).unwrap();
        assert!(perm.static_ability_labels.is_empty(),
            "vanilla creature has no statics");
    }

    /// The client words a card prompt by where the cards are or go, which the
    /// decision alone doesn't say: a mulligan's go to the bottom,
    /// Brainstorm's on top.
    #[test]
    fn a_card_prompt_says_where_the_cards_go() {
        use crate::game::types::{PendingDecision, PendingEffectState, ResumeContext};
        let mut g = crate::game::two_player_game();
        let card = g.add_card_to_hand(0, crate::catalog::grizzly_bears());
        let put = crate::decision::Decision::PutOnLibrary { player: 0, count: 1, hand: vec![(card, "Grizzly Bears".into())] };
        let trigger = |in_progress| ResumeContext::Trigger {
            source: card,
            controller: 0,
            target: None,
            mode: 0,
            in_progress,
            remaining: Effect::Noop,
            x_value: 0,
            converged_value: 0,
            mana_spent: 0,
            trigger_source_ent: None,
            event_amount: 0,
            trigger_player: None,
            additional_targets: vec![],
            gone: 0,
        };
        for (resume, want) in [
            (ResumeContext::Mulligan { player: 0, mulligans_taken: 1, next_player: None }, true),
            (trigger(PendingEffectState::PutOnLibraryPending { player: 0, count: 1 }), false),
        ] {
            let pd = PendingDecision { decision: put.clone(), resume };
            let crate::net::DecisionWire::PutOnLibrary { bottom, .. } = decision_wire(&g, &pd) else { panic!() };
            assert_eq!(bottom, want);
        }
        // A look at the top of a library is not a search of it, and a card
        // from the hand is in no library.
        let top = g.add_card_to_library(1, crate::catalog::grizzly_bears());
        for (id, whose, from_top) in [(top, Some(1), true), (card, None, true)] {
            let decision = crate::decision::Decision::SearchLibrary { player: 0, candidates: vec![(id, String::new())], eligible: None };
            let resume = trigger(PendingEffectState::PayLifeLookPending { player: 0, revealed: vec![id] });
            let wire = decision_wire(&g, &PendingDecision { decision, resume });
            let crate::net::DecisionWire::SearchLibrary { library_of, from_top: top, .. } = wire else { panic!() };
            assert_eq!((library_of, top), (whose, from_top));
        }
    }

    #[test]
    fn permanent_view_surfaces_activated_ability_labels() {
        // Ral Zarek is a planeswalker (loyalty abilities, not activated) — use a
        // creature with a real activated ability. Zhur-Taa Druid's mana ability is
        // filtered out, but Prodigal Sorcerer's "{T}: 1 damage" should surface.
        let mut state = two_player_game();
        let id = state.add_card_to_battlefield(0, catalog::prodigal_sorcerer());
        let view = project(&state, 0);
        let perm = view.battlefield.iter().find(|p| p.id == id).unwrap();
        assert!(
            perm.activated_ability_labels.iter().any(|s| s.contains("Deal damage")),
            "activated ability should surface: {:?}",
            perm.activated_ability_labels
        );
    }

    #[test]
    fn permanent_view_surfaces_equipment_granted_activated_ability() {
        // Wrench grants "{3}, {T}: Tap target creature" via
        // EquipBonus.activated_abilities — the Equipment's tooltip must show it.
        let mut state = two_player_game();
        let id = state.add_card_to_battlefield(0, catalog::wrench());
        let view = project(&state, 0);
        let perm = view.battlefield.iter().find(|p| p.id == id).unwrap();
        assert!(
            perm.static_ability_labels.iter().any(|s| s.starts_with("Equipped:")),
            "granted activated ability should appear: {:?}",
            perm.static_ability_labels
        );
    }

    #[test]
    fn battlefield_uses_computed_power_toughness() {
        let mut state = two_player_game();
        let id = state.add_card_to_battlefield(0, catalog::grizzly_bears());
        let view = project(&state, 0);
        let perm = view.battlefield.iter().find(|p| p.id == id).unwrap();
        assert_eq!(perm.power, 2);
        assert_eq!(perm.toughness, 2);
    }

    /// Sac+payoff abilities (Goblin Bombardment, Greater Good, Thud) are
    /// `Seq([Sacrifice…, Payoff…])`; the label surfaces the payoff, not the
    /// cost step.
    #[test]
    fn ability_label_skips_sacrifice_cost_for_payoff() {
        let bomb = catalog::goblin_bombardment();
        let label = ability_effect_label(&bomb.activated_abilities[0].effect);
        assert_eq!(label, "Deal damage",
            "Goblin Bombardment's payoff is the user-facing action, not the sac cost");

        let good = catalog::greater_good();
        let label = ability_effect_label(&good.activated_abilities[0].effect);
        assert_eq!(label, "Draw cards",
            "Greater Good's payoff label should be Draw cards");
    }

    #[test]
    fn life_exchange_and_prevention_effects_have_labels() {
        // Magus of the Mirror's activated ability should label as the
        // exchange, not the generic "Activate" fallback.
        let magus = catalog::magus_of_the_mirror();
        assert_eq!(
            ability_effect_label(&magus.activated_abilities[0].effect),
            "Exchange life totals",
        );
        // Mending Hands's prevention effect.
        let mh = catalog::mending_hands();
        assert_eq!(ability_effect_label(&mh.effect), "Prevent damage");
    }

    #[test]
    fn woe_adventure_and_role_labels_are_specific() {
        use crate::card::Predicate;
        // Chancellor of Tales' "after Adventure cast" trigger predicate.
        assert_eq!(predicate_short_label(&Predicate::CastSpellIsAdventure), "after Adventure cast");
        // Asinine Antics / Curse of the Werefox mint an attached Role token —
        // not the generic "Create token" label.
        assert_eq!(
            ability_effect_label(&catalog::curse_of_the_werefox().effect),
            "Create attached token",
        );
    }

    #[test]
    fn dual_land_mana_abilities_name_their_colors() {
        use crate::effect::Value;
        // Regression: both of Tundra's rows in the right-click menu read
        // "{T}: Add mana", so there was no way to tell which one made {W}.
        let tundra = catalog::tundra();
        let labels: Vec<String> = tundra
            .activated_abilities
            .iter()
            .map(|a| ability_effect_text(&a.effect))
            .collect();
        assert_eq!(labels, vec!["Add {W}".to_string(), "Add {U}".to_string()]);
        // A payload whose colour is chosen at activation keeps the generic
        // wording — there is nothing specific to promise yet.
        let any = Effect::AddMana {
            who: crate::effect::PlayerRef::You,
            pool: crate::effect::ManaPayload::AnyOneColor(Value::Const(1)),
        };
        assert_eq!(ability_effect_text(&any), "Add mana");
        // A fixed count renders as repeated pips (Sol Ring's "{T}: Add {C}{C}").
        let two_c = Effect::AddMana {
            who: crate::effect::PlayerRef::You,
            pool: crate::effect::ManaPayload::Colorless(Value::Const(2)),
        };
        assert_eq!(ability_effect_text(&two_c), "Add {C}{C}");
    }

    #[test]
    fn humanised_variant_name_reads_as_a_sentence() {
        use crate::effect::{PlayerRef, Value};
        assert_eq!(humanised_variant_name(&Effect::Proliferate), "Proliferate");
        assert_eq!(
            humanised_variant_name(&Effect::Incubate {
                who: PlayerRef::You,
                amount: Value::Const(1),
            }),
            "Incubate",
        );
        assert_eq!(humanised_variant_name(&Effect::EndTheTurn), "End the turn");
    }

    #[test]
    fn no_activated_ability_renders_as_the_bare_catch_all() {
        // Regression: `_ => "Activate"` once left 11.6 % of the catalog's
        // activated abilities with a menu row that said nothing. Curated arms
        // cover the busy shapes; the de-camel-cased variant name catches the
        // long tail, including variants added after this test.
        let mut unlabelled: Vec<&str> = Vec::new();
        for f in crate::catalog::sets::all_factories::all_catalog_card_factories() {
            let def = f();
            for a in &def.activated_abilities {
                let label = ability_effect_text(&a.effect);
                if label == "Activate" || label.trim().is_empty() {
                    unlabelled.push(def.name);
                }
            }
        }
        unlabelled.dedup();
        assert!(
            unlabelled.is_empty(),
            "{} cards still show a contentless ability label, e.g. {:?}",
            unlabelled.len(),
            &unlabelled[..unlabelled.len().min(10)],
        );
    }

    #[test]
    fn structural_wrappers_describe_what_they_wrap() {
        use crate::effect::Value;
        // A `Seq` labelled "Seq" would be no better than "Activate" — the
        // wrapper has to report its most representative child.
        let inner = Effect::Draw { who: crate::effect::Selector::You, amount: Value::Const(1) };
        let seq = Effect::Seq(vec![Effect::Noop, inner.clone()]);
        assert_eq!(ability_effect_text(&seq), "Draw cards");
        let may = Effect::MayDo { body: Box::new(inner), description: String::new() };
        assert_eq!(ability_effect_text(&may), "Draw cards");
    }

    #[test]
    fn amass_and_myriad_effects_have_labels() {
        use crate::effect::{PlayerRef, Value};
        let amass = Effect::Amass { who: PlayerRef::You, count: Value::Const(2), extra_type: None };
        assert_eq!(ability_effect_label(&amass), "Amass");
        assert_eq!(ability_effect_label(&Effect::Myriad), "Myriad");
    }

    #[test]
    fn devious_cover_up_exile_rider_has_graveyard_label() {
        use crate::card::SelectionRequirement;
        let eff = Effect::ExileAnyNumberFromGraveyards {
            filter: SelectionRequirement::Any,
        };
        assert_eq!(ability_effect_label(&eff), "Exile cards from graveyards");
    }

    /// Pure-sacrifice abilities (Cankerbloom-style sac to do X) still
    /// surface "Sacrifice" — the fallback path kicks in when no
    /// non-Sacrifice non-Activate label exists.
    #[test]
    fn ability_label_falls_back_to_sacrifice_when_only_label() {
        // Build a synthetic Seq([Sacrifice]) effect — same shape as a
        // creature whose only non-mana action is to sacrifice itself.
        use crate::card::SelectionRequirement;
        use crate::effect::{Selector, Value};
        let eff = Effect::Seq(vec![Effect::Sacrifice {
            who: Selector::You,
            count: Value::Const(1),
            filter: SelectionRequirement::Creature,
        }]);
        assert_eq!(ability_effect_label(&eff), "Sacrifice");
    }

    #[test]
    fn ability_cost_label_uses_mtg_color_abbreviations() {
        use crate::effect::{ActivatedAbility, Effect};
        use crate::mana::{cost, b, generic, r, w, u, x};
        let ab = ActivatedAbility {
            energy_cost: 0,
            discard_cost: None,
            tap_cost: true,
            mana_cost: cost(&[generic(2), w(), u(), b(), r()]),
            effect: Effect::Noop,
            once_per_turn: false,
            sorcery_speed: false,
            sac_cost: false,
            condition: None,
            life_cost: 0,
            from_graveyard: false,
            exile_self_cost: false, exile_other_filter: None,
            self_counter_cost_reduction: None, sac_other_filter: None,
            tap_other_filter: None, from_hand: false,
            ..Default::default()
        };
        let label = ability_cost_label(&ab);
        assert!(label.contains("{W}"), "{label} should contain {{W}}");
        assert!(label.contains("{U}"), "{label} should contain {{U}}");
        assert!(label.contains("{B}"), "{label} should contain {{B}}");
        assert!(label.contains("{R}"), "{label} should contain {{R}}");
        assert!(label.contains("{T}"), "{label} should contain the tap symbol");
        assert!(!label.contains("White") && !label.contains("Blue"),
            "label uses single-letter MTG abbreviations, not Debug names: {label}");

        let ab_x = ActivatedAbility {
            energy_cost: 0,
            discard_cost: None,
            tap_cost: false,
            mana_cost: cost(&[x()]),
            effect: Effect::Noop,
            once_per_turn: false,
            sorcery_speed: false,
            sac_cost: false,
            condition: None,
            life_cost: 0,
            from_graveyard: false,
            exile_self_cost: false, exile_other_filter: None,
            self_counter_cost_reduction: None, sac_other_filter: None,
            tap_other_filter: None, from_hand: false,
            ..Default::default()
        };
        assert_eq!(ability_cost_label(&ab_x), "{X}",
            "X-cost ability renders as {{X}}");
    }

    #[test]
    fn effect_labels_cover_new_war_effects() {
        use crate::effect::Effect;
        assert_eq!(
            ability_effect_label(&Effect::LookTopMayRevealMatchToHandElseBottom {
                filter: crate::card::SelectionRequirement::Creature,
            }),
            "Look at top (draw or bottom)",
        );
    }

    /// Sacrifice-cost abilities (Lotus Petal, Wasteland, Tormod's Crypt)
    /// render the "Sac" rider so the tooltip doesn't make them look free.
    #[test]
    fn ability_cost_label_includes_sacrifice_marker() {
        use crate::effect::{ActivatedAbility, Effect};
        use crate::mana::{cost, generic};
        // Mind Stone's draw ability: {1}, {T}, sac → Draw 1.
        let ab = ActivatedAbility {
            energy_cost: 0,
            discard_cost: None,
            tap_cost: true,
            mana_cost: cost(&[generic(1)]),
            effect: Effect::Noop,
            once_per_turn: false,
            sorcery_speed: false,
            sac_cost: true,
            condition: None,
            life_cost: 0,
            from_graveyard: false,
            exile_self_cost: false, exile_other_filter: None,
            self_counter_cost_reduction: None, sac_other_filter: None,
            tap_other_filter: None, from_hand: false,
            ..Default::default()
        };
        let label = ability_cost_label(&ab);
        assert!(label.contains("{1}"), "{label} must include the {{1}} cost");
        assert!(label.contains("{T}"), "{label} must include the tap cost");
        assert!(label.contains("Sac"),
            "{label} should advertise the sacrifice cost");

        // Lotus Petal: {T}, sac → add any one color. No mana cost.
        let petal = ActivatedAbility {
            energy_cost: 0,
            discard_cost: None,
            tap_cost: true,
            mana_cost: cost(&[]),
            effect: Effect::Noop,
            once_per_turn: false,
            sorcery_speed: false,
            sac_cost: true,
            condition: None,
            life_cost: 0,
            from_graveyard: false,
            exile_self_cost: false, exile_other_filter: None,
            self_counter_cost_reduction: None, sac_other_filter: None,
            tap_other_filter: None, from_hand: false,
            ..Default::default()
        };
        let label = ability_cost_label(&petal);
        assert!(label.contains("{T}") && label.contains("Sac"),
            "{label} = `{{T}}, Sac`-style for Lotus Petal");
    }

    /// Energy, discard, and remove-counter costs must surface in the tooltip
    /// so abilities like Aether Hub, Fauna Shaman, and Walking Ballista don't
    /// look free for their mana/tap alone.
    #[test]
    fn ability_cost_label_renders_energy_discard_and_counter_riders() {
        use crate::card::{CounterType, SelectionRequirement as R};
        use crate::effect::ActivatedAbility;
        use crate::mana::{cost, generic};
        // Aether Hub: {T}, Pay {E}: Add any color.
        let hub = ActivatedAbility { tap_cost: true, energy_cost: 1, ..Default::default() };
        assert!(ability_cost_label(&hub).contains("{E}"), "energy cost shown");
        // Fauna Shaman: {G}, {T}, Discard a creature card.
        let shaman = ActivatedAbility {
            tap_cost: true,
            mana_cost: cost(&[generic(1)]),
            discard_cost: Some((R::Creature, 1)),
            ..Default::default()
        };
        assert!(ability_cost_label(&shaman).contains("Discard a creature card"), "discard cost shown");
        // Hallway Heckler: {T}, Discard a card — any card, not a "permanent".
        let heckler = ActivatedAbility { tap_cost: true, discard_cost: Some((R::Any, 1)), ..Default::default() };
        assert_eq!(ability_cost_label(&heckler), "{T}, Discard a card");
        let two_artifacts = ActivatedAbility { discard_cost: Some((R::Artifact, 2)), ..Default::default() };
        assert_eq!(ability_cost_label(&two_artifacts), "Discard 2 artifact cards");
        // Walking Ballista: Remove a +1/+1 counter.
        let ballista = ActivatedAbility {
            remove_counter_cost: Some((CounterType::PlusOnePlusOne, 1)),
            ..Default::default()
        };
        assert_eq!(ability_cost_label(&ballista), "Remove a +1/+1 counter");
        // Forensic Researcher: {T}, Collect evidence 3: ...
        let researcher = ActivatedAbility {
            tap_cost: true,
            collect_evidence_cost: Some(3),
            ..Default::default()
        };
        assert!(
            ability_cost_label(&researcher).contains("Collect evidence 3"),
            "collect-evidence cost shown in the tooltip",
        );
    }

    /// `sac_other_filter` / `tap_other_filter` additional costs must show
    /// in the tooltip so the ability doesn't look free for tap+mana alone.
    #[test]
    fn ability_cost_label_renders_sac_other_and_tap_other_riders() {
        use crate::card::SelectionRequirement as R;
        use crate::effect::{ActivatedAbility, Effect};
        // "{T}, Sacrifice a creature: ..." (a sac-outlet).
        let sac_outlet = ActivatedAbility {
            energy_cost: 0,
            discard_cost: None,
            tap_cost: true,
            sac_other_filter: Some((R::Creature.and(R::ControlledByYou), 1)),
            ..Default::default()
        };
        let label = ability_cost_label(&sac_outlet);
        assert!(label.contains("Sacrifice a creature"), "got: {label}");

        // "Tap an untapped creature you control: ..." (a tap-outlet).
        let tap_outlet = ActivatedAbility {
            energy_cost: 0,
            discard_cost: None,
            tap_other_filter: Some(R::Creature.and(R::Untapped)),
            effect: Effect::Noop,
            ..Default::default()
        };
        assert!(
            ability_cost_label(&tap_outlet).contains("Tap a creature"),
            "tap-other rider should render"
        );

        // Plural sac count.
        let sac_two = ActivatedAbility {
            energy_cost: 0,
            discard_cost: None,
            sac_other_filter: Some((R::Artifact, 2)),
            ..Default::default()
        };
        assert!(ability_cost_label(&sac_two).contains("Sacrifice 2 artifacts"));

        // Heritage Druid: "Tap three untapped Elves you control".
        let heritage = ActivatedAbility {
            tap_n_filter: Some((R::HasCreatureType(crate::card::CreatureType::Elf), 3)),
            ..Default::default()
        };
        assert!(ability_cost_label(&heritage).contains("Tap 3"), "tap-N rider shown");

        // Quirion Ranger / Wirewood Symbiote: "Return a [permanent] you control".
        let quirion = ActivatedAbility {
            bounce_other_filter: Some((R::HasLandType(crate::card::LandType::Forest), 1)),
            ..Default::default()
        };
        assert!(ability_cost_label(&quirion).contains("Return a"), "bounce rider shown");
    }

    /// `return_self_cost` activations (Grinning Ignus, Rootha) must show the
    /// bounce rider so the tooltip doesn't look free for tap+mana alone.
    #[test]
    fn ability_cost_label_renders_return_self_rider() {
        use crate::effect::ActivatedAbility;
        use crate::mana::{cost, r};
        let ignus = ActivatedAbility {
            mana_cost: cost(&[r()]),
            return_self_cost: true,
            ..Default::default()
        };
        let label = ability_cost_label(&ignus);
        assert!(label.contains("{R}"), "got: {label}");
        assert!(label.contains("Return this to hand"), "bounce rider shown: {label}");
    }

    /// `AbilityView.once_per_turn_used` reflects the engine's per-turn
    /// budget so the client can grey out the button (flag set by hand to
    /// test the projection alone).
    #[test]
    fn ability_view_surfaces_once_per_turn_used_state() {
        let mut state = two_player_game();
        let bio = state.add_card_to_battlefield(0, catalog::mindful_biomancer());
        // Prime the engine to "ability 0 has been used".
        state
            .battlefield
            .iter_mut()
            .find(|c| c.id == bio)
            .unwrap()
            .once_per_turn_used
            .push(0);

        let view = project(&state, 0);
        let perm = view.battlefield.iter().find(|p| p.id == bio).unwrap();
        let pump = perm
            .abilities
            .iter()
            .find(|a| !a.is_mana)
            .expect("Mindful Biomancer projects a non-mana pump ability");
        assert!(pump.once_per_turn_used,
            "the pump ability is once-per-turn and the engine flagged it as used");
    }

    /// A source-level lock (Interdict) greys every non-mana ability on the
    /// locked permanent and surfaces `abilities_locked` on the permanent.
    #[test]
    fn interdict_lock_greys_the_ability_row() {
        let mut state = two_player_game();
        let scroll = state.add_card_to_battlefield(0, catalog::cursed_scroll());
        let before = project(&state, 0);
        let row = |v: &crate::net::ClientView| {
            let p = v.battlefield.iter().find(|p| p.id == scroll).unwrap();
            (p.abilities_locked, p.abilities.iter().find(|a| !a.is_mana).unwrap().gate_blocked)
        };
        assert_eq!(row(&before), (false, false));

        state.abilities_locked_this_turn.push(scroll);
        let after = project(&state, 0);
        assert_eq!(row(&after), (true, true));
    }

    /// Resonating Lute's "Activate only if you have seven or more cards in
    /// your hand" surfaces as `AbilityView.gate_label`.
    #[test]
    fn resonating_lute_gate_label_in_view() {
        let mut state = two_player_game();
        let lute = state.add_card_to_battlefield(0, catalog::resonating_lute());
        let view = project(&state, 0);
        let perm = view.battlefield.iter().find(|p| p.id == lute).unwrap();
        let draw_ability = perm.abilities.iter().find(|a| !a.is_mana)
            .expect("Resonating Lute should have a non-mana draw ability");
        assert!(!draw_ability.gate_label.is_empty(),
            "gate_label should describe the printed condition");
        assert!(draw_ability.gate_label.contains("hand"),
            "gate_label should mention 'hand' (got {:?})", draw_ability.gate_label);
        // An empty hand doesn't meet "seven or more cards in hand", so the
        // client can grey the row out instead of offering a doomed click.
        assert!(draw_ability.gate_blocked, "gate_blocked reads the live board");
    }

    /// A statics-granted activation (Cryptolith Rite's "creatures you control
    /// have '{T}: Add one mana of any color'") is live in the engine, so it
    /// must appear in the view at the index `activate_ability` resolves.
    #[test]
    fn statics_granted_ability_is_surfaced_at_its_activation_index() {
        let mut state = two_player_game();
        state.add_card_to_battlefield(0, catalog::cryptolith_rite());
        let bear = state.add_card_to_battlefield(0, catalog::grizzly_bears());
        let view = project(&state, 0);
        let perm = view.battlefield.iter().find(|p| p.id == bear).unwrap();
        let printed = catalog::grizzly_bears().activated_abilities.len();
        let granted = perm.abilities.iter().find(|a| a.index == printed);
        let granted = granted.expect("the granted ability is in the view");
        assert_eq!(granted.cost_label, "{T}");
        assert!(granted.effect_label.contains("mana"));
    }

    /// Omen Hawker taps for spend-restricted `{C}{U}` (`ManaPayload::Restricted`).
    /// The projection should still classify it as a mana ability so the client
    /// auto-taps it rather than surfacing a spurious menu entry.
    #[test]
    fn omen_hawker_restricted_mana_is_a_mana_ability() {
        let mut state = two_player_game();
        let hawker = state.add_card_to_battlefield(0, catalog::omen_hawker());
        let view = project(&state, 0);
        let perm = view.battlefield.iter().find(|p| p.id == hawker).unwrap();
        assert!(perm.abilities.iter().all(|a| a.is_mana),
            "Omen Hawker's restricted {{C}}{{U}} ability is a mana ability");
    }

    /// Potioner's Trove's lifegain ability picked up a printed gate
    /// in push VIII (`SpellsCastThisTurnAtLeast(You, 1)`); the
    /// projection should expose it through `AbilityView.gate_label`.
    #[test]
    fn potioners_trove_gate_label_in_view() {
        let mut state = two_player_game();
        let trove = state.add_card_to_battlefield(0, catalog::potioners_trove());
        let view = project(&state, 0);
        let perm = view.battlefield.iter().find(|p| p.id == trove).unwrap();
        // Index 0 is mana ability; index 1 is the gated lifegain.
        let lifegain = &perm.abilities[1];
        assert!(lifegain.effect_label.starts_with("Gain "));
        assert!(!lifegain.gate_label.is_empty(),
            "gate_label should describe the printed condition");
        // Accept either "instant/sorcery" or "spell" wording so the label
        // can evolve without breaking the test.
        let lab = &lifegain.gate_label;
        assert!(lab.contains("instant/sorcery") || lab.contains("spell"),
            "gate_label should describe the predicate (got {:?})", lab);
    }

    /// Planeswalker loyalty abilities surface in the wire view so the
    /// client can render the "+1 / -3 / -8" buttons.
    #[test]
    fn planeswalker_loyalty_abilities_appear_in_view() {
        let mut state = two_player_game();
        let karn = state.add_card_to_battlefield(0, catalog::karn_scion_of_urza());
        let view = project(&state, 0);
        let perm = view.battlefield.iter().find(|p| p.id == karn).unwrap();
        assert_eq!(perm.loyalty_abilities.len(), 3, "Karn has +1, -1, -2");
        let costs: Vec<i32> = perm.loyalty_abilities.iter().map(|l| l.loyalty_cost).collect();
        assert_eq!(costs, vec![1, -1, -2]);
        // The -2 ability creates a token; pre-rendered label should reflect that.
        assert!(perm.loyalty_abilities[2].effect_label.starts_with("Create "));
    }

    /// Recently-added keyword-action effects surface descriptive ability
    /// labels (not the generic "Activate" catch-all) so the client tooltip is
    /// informative.
    #[test]
    fn keyword_action_effects_have_descriptive_labels() {
        use crate::effect::{Effect, PlayerRef, Value};
        assert_eq!(ability_effect_label(&Effect::Fateseal {
            who: PlayerRef::EachOpponent, amount: Value::Const(2) }), "Fateseal");
        assert_eq!(ability_effect_label(&Effect::Discover { n: Value::Const(3), filter: None }), "Discover");
    }

    /// An ability whose only target lives in a graveyard greys out while no
    /// card is there to pick. `activate_ability` refuses the activation
    /// outright in that state, so a live-looking row was a dead button
    /// (Sundering Archaic's `{2}` — the client bug report, Aug 2026).
    #[test]
    fn offboard_target_ability_greys_out_with_nothing_to_pick() {
        let mut state = two_player_game();
        let arch = state.add_card_to_battlefield(0, catalog::sundering_archaic());

        let row = |st: &crate::game::GameState| {
            project(st, 0)
                .battlefield
                .iter()
                .find(|p| p.id == arch)
                .expect("Sundering Archaic is on the battlefield")
                .abilities[0]
                .clone()
        };
        let empty = row(&state);
        assert!(empty.gate_blocked, "every graveyard is empty — nothing to target");
        assert_eq!(empty.gate_label, "a legal target", "and the row says why");

        state.add_card_to_graveyard(1, catalog::grizzly_bears());
        assert!(!row(&state).gate_blocked, "a card in a graveyard makes it live again");
    }

    /// A variable `-X` loyalty ability surfaces with `x_cost: true` so the
    /// client renders it as "-X" rather than the (zero) `loyalty_cost`.
    #[test]
    fn variable_x_loyalty_ability_flagged_in_view() {
        let mut state = two_player_game();
        let kasmina = state.add_card_to_battlefield(0, catalog::kasmina_enigma_sage());
        let view = project(&state, 0);
        let perm = view.battlefield.iter().find(|p| p.id == kasmina).unwrap();
        // +2 Scry, -X Fractal, -8 tutor.
        assert!(!perm.loyalty_abilities[0].x_cost, "+2 is a fixed-cost ability");
        assert!(perm.loyalty_abilities[1].x_cost, "the Fractal ability is -X");
    }

    /// WAR planeswalkers surface their loyalty abilities with the right
    /// targeting flags: The Wanderer's −2 exile and Ob Nixilis's −2 destroy
    /// arm the cursor; Tibalt's token-making −2 does not.
    #[test]
    fn modal_prepare_spell_publishes_its_modes() {
        // Regression: Elite Interceptor's Rejoinder is `Seq([ChooseMode([tap,
        // untap, neither]), Draw 1])`; matching only a bare `ChooseMode` left
        // the untap and decline modes unreachable from the UI.
        let mut state = two_player_game();
        let id = state.add_card_to_battlefield(0, catalog::elite_interceptor());
        if let Some(c) = state.battlefield.iter_mut().find(|c| c.id == id) {
            c.add_counters(crate::card::CounterType::Prepared, 1);
        }
        let view = project(&state, 0);
        let pv = view.battlefield.iter().find(|p| p.id == id).expect("interceptor in view");
        assert_eq!(pv.prepare_spell_name.as_deref(), Some("Rejoinder"));
        assert_eq!(pv.prepare_modes.len(), 3, "tap / untap / neither");
        assert_eq!(
            pv.prepare_mode_needs_target,
            vec![true, true, false],
            "both action modes take a creature; declining takes nothing",
        );
        assert!(pv.prepare_needs_target, "the cursor still arms for the targeted modes");
    }

    #[test]
    fn modal_modes_are_found_under_a_seq_rider() {
        use crate::effect::{Effect, PlayerRef, Selector, Value};
        let bare = Effect::ChooseMode(vec![Effect::Noop, Effect::Noop]);
        assert_eq!(modal_modes_of(&bare).map(<[_]>::len), Some(2));
        // The real-card shape: modes first, an unconditional rider after.
        let wrapped = Effect::Seq(vec![
            bare.clone(),
            Effect::Draw { who: Selector::You, amount: Value::Const(1) },
        ]);
        assert_eq!(modal_modes_of(&wrapped).map(<[_]>::len), Some(2));
        // Not modal at all.
        let plain = Effect::GainLife {
            who: Selector::Player(PlayerRef::You),
            amount: Value::Const(1),
        };
        assert!(modal_modes_of(&plain).is_none());
    }

    #[test]
    fn ability_labels_name_what_they_target() {
        // Regression: Professor Dellian Fel's −3 is "destroy target
        // creature", but the loyalty row read "Destroy permanent" — the
        // curated label's generic noun ignored the effect's own filter.
        let mut state = two_player_game();
        let fel = state.add_card_to_battlefield(0, catalog::professor_dellian_fel());
        let view = project(&state, 0);
        let pv = view.battlefield.iter().find(|p| p.id == fel).unwrap();
        let minus_three = pv
            .loyalty_abilities
            .iter()
            .find(|a| a.loyalty_cost == -3)
            .expect("Dellian Fel has a −3");
        assert_eq!(minus_three.effect_label, "Destroy target creature");
    }

    #[test]
    fn charm_modes_read_as_text_not_an_index() {
        // Regression: `effect_short_text` had no arm for the counter
        // family, so Quandrix Charm's first mode came across the wire
        // blank and the client's picker rendered its 1-indexed position
        // ("Mode 1") instead of what the mode does.
        let charm = catalog::quandrix_charm();
        let modes = modal_modes_of(&charm.effect).expect("modal charm");
        let rendered: Vec<String> = modes.iter().map(mode_description).collect();
        assert_eq!(rendered[0], "counter target spell unless its controller pays {2}");
        assert_eq!(rendered[1], "destroy target enchantment");
        assert!(rendered.iter().all(|d| !d.trim().is_empty()), "no mode may be blank");
    }

    #[test]
    fn war_planeswalker_loyalty_targeting_flags() {
        let mut state = two_player_game();
        let wanderer = state.add_card_to_battlefield(0, catalog::the_wanderer());
        let tibalt = state.add_card_to_battlefield(0, catalog::tibalt_rakish_instigator());
        let view = project(&state, 0);
        let w = view.battlefield.iter().find(|p| p.id == wanderer).unwrap();
        // The label names what the ability actually targets — the printed
        // −2 is "exile target creature with power 4 or greater", so "Exile permanent" was wrong.
        assert_eq!(w.loyalty_abilities[0].effect_label, "Exile target creature with power 4 or greater");
        assert!(w.loyalty_abilities[0].needs_target, "−2 exile targets a creature");
        let t = view.battlefield.iter().find(|p| p.id == tibalt).unwrap();
        assert!(t.loyalty_abilities[0].effect_label.starts_with("Create a 1/1 Devil"));
        assert!(!t.loyalty_abilities[0].needs_target, "the Devil-making −2 is untargeted");
    }

    /// The command zone is a public zone — every viewer sees every
    /// seat's commanders as `Known`, including opponents'. Surfaces
    /// the Phase J seating + Phase L cast-tax UI requirements.
    #[test]
    fn command_zone_is_publicly_visible_to_all_viewers() {
        let mut state = two_player_game();
        let cmd_ids = state.seat_commanders(0, vec![catalog::atraxa_grand_unifier()]);
        let atraxa = cmd_ids[0];

        // Viewer is the commander owner.
        let view_p0 = project(&state, 0);
        assert_eq!(view_p0.players[0].command.len(), 1);
        match &view_p0.players[0].command[0] {
            HandCardView::Known(k) => assert_eq!(k.id, atraxa),
            HandCardView::Hidden { .. } => panic!("own command zone must be Known"),
        }
        assert!(view_p0.players[0].commanders.contains(&atraxa));

        // Opponent viewer — still Known, because the command zone is
        // public.
        let view_p1 = project(&state, 1);
        assert_eq!(view_p1.players[0].command.len(), 1);
        match &view_p1.players[0].command[0] {
            HandCardView::Known(k) => assert_eq!(k.id, atraxa),
            HandCardView::Hidden { .. } => panic!("opponent's command zone is also public"),
        }
        // Commanders list also visible to opponents — needed so the
        // UI can flag opponents' commanders on the battlefield for
        // damage-tally tooltips.
        assert!(view_p1.players[0].commanders.contains(&atraxa));
    }

    /// Commander damage recorded in the engine surfaces in the victim's
    /// `PlayerView`, resolved to the source commander's name + owning seat
    /// (CR 903.10a). The non-victim seat shows none.
    #[test]
    fn commander_damage_taken_surfaces_in_view() {
        let mut state = two_player_game();
        let cmd_ids = state.seat_commanders(0, vec![catalog::atraxa_grand_unifier()]);
        let atraxa = cmd_ids[0];
        // Seat 0's commander has dealt 14 combat damage to seat 1.
        state.commander_damage.insert((1, atraxa), 14);

        let view = project(&state, 1);
        let victim = &view.players[1];
        assert_eq!(victim.commander_damage_taken.len(), 1);
        let entry = &victim.commander_damage_taken[0];
        assert_eq!(entry.amount, 14);
        assert_eq!(entry.source_seat, 0, "Atraxa is owned by seat 0");
        assert!(
            entry.source_name.contains("Atraxa"),
            "expected resolved commander name, got {}",
            entry.source_name
        );

        // The seat that dealt the damage has taken none itself.
        assert!(view.players[0].commander_damage_taken.is_empty());
    }

    /// Multiple source commanders are listed separately and sorted with the
    /// closest-to-lethal first (each is its own CR 903.10a clock).
    #[test]
    fn commander_damage_lists_each_source_highest_first() {
        let mut state = two_player_game();
        let a = state.seat_commanders(0, vec![catalog::atraxa_grand_unifier()])[0];
        let b = state.seat_commanders(1, vec![catalog::atraxa_grand_unifier()])[0];
        // Two different commanders have hit seat 0 for different totals.
        state.commander_damage.insert((0, a), 6);
        state.commander_damage.insert((0, b), 17);

        let view = project(&state, 0);
        let taken = &view.players[0].commander_damage_taken;
        assert_eq!(taken.len(), 2);
        assert_eq!(taken[0].amount, 17, "highest tally must lead");
        assert_eq!(taken[1].amount, 6);
    }

    #[test]
    fn trigger_event_label_covers_another_attacks() {
        // Slaughter Singer's `AnotherOfYours` `Attacks` trigger surfaces as
        // "Another attacks: …".
        let mut state = two_player_game();
        let id = state.add_card_to_battlefield(0, catalog::slaughter_singer());
        let view = project(&state, 0);
        let perm = view.battlefield.iter().find(|p| p.id == id).unwrap();
        assert!(
            perm.triggered_ability_labels.iter().any(|s| s.starts_with("Another attacks")),
            "expected 'Another attacks' label for Slaughter Singer's Attacks/AnotherOfYours trigger; got {:?}",
            perm.triggered_ability_labels,
        );
    }

    #[test]
    fn spellcast_trigger_label_distinguishes_creature_cast_from_magecraft() {
        // Halcyon Glaze's "whenever you cast a creature spell" trigger reads
        // "Creature cast", not "Magecraft" (the instant/sorcery gate).
        let mut state = two_player_game();
        let glaze = state.add_card_to_battlefield(0, catalog::halcyon_glaze());
        let view = project(&state, 0);
        let perm = view.battlefield.iter().find(|p| p.id == glaze).unwrap();
        assert!(
            perm.triggered_ability_labels.iter().any(|s| s.starts_with("Creature cast")),
            "expected 'Creature cast'; got {:?}",
            perm.triggered_ability_labels,
        );
        // A real magecraft card still reads "Magecraft".
        let mut s2 = two_player_game();
        let mage = s2.add_card_to_battlefield(0, catalog::leonin_lightscribe());
        let v2 = project(&s2, 0);
        let mp = v2.battlefield.iter().find(|p| p.id == mage).unwrap();
        assert!(
            mp.triggered_ability_labels.iter().any(|s| s.starts_with("Magecraft")),
            "expected 'Magecraft'; got {:?}",
            mp.triggered_ability_labels,
        );
    }

    #[test]
    fn permanent_view_has_mana_cost_and_creature_types() {
        let mut state = two_player_game();
        let id = state.add_card_to_battlefield(0, catalog::grizzly_bears());
        let view = project(&state, 0);
        let perm = view.battlefield.iter().find(|p| p.id == id).unwrap();
        assert_eq!(perm.mana_cost_display, "{1}{G}");
        assert!(perm.creature_types.iter().any(|t| t == "Bear"));
    }

    #[test]
    fn trigger_event_label_covers_gy_leaves_your_control() {
        // Spirit Mascot-style "whenever one or more cards leave your
        // graveyard" should render as "GY leaves" in the view label.
        let mut state = two_player_game();
        let id = state.add_card_to_battlefield(0, catalog::spirit_mascot());
        let view = project(&state, 0);
        let perm = view.battlefield.iter().find(|p| p.id == id).unwrap();
        assert!(
            perm.triggered_ability_labels.iter().any(|s| s.starts_with("GY leaves")),
            "expected 'GY leaves' label for Spirit Mascot's CardLeftGraveyard trigger; got {:?}",
            perm.triggered_ability_labels,
        );
    }

    #[test]
    fn exile_card_view_surfaces_mana_value_and_token_flag() {
        // Push (modern_decks): the ExileCardView now carries mana_value,
        // is_token, and may_play_recipient so the client can render an
        // exile browser tooltip without re-fetching CardDefinition.
        let mut state = two_player_game();
        // Stash a Lightning Bolt directly in exile (no may-play grant).
        let bolt_def = catalog::lightning_bolt();
        let bolt_id = state.next_id();
        let mut bolt = crate::card::CardInstance::new(bolt_id, bolt_def, 0);
        bolt.controller = 0;
        state.exile.push(bolt);

        let view = project(&state, 0);
        let entry = view.exile.iter().find(|c| c.id == bolt_id).expect("bolt in exile");
        // Lightning Bolt costs {R}, so CMC = 1.
        assert_eq!(entry.mana_value, 1);
        // Plain CardInstance, not a token.
        assert!(!entry.is_token);
        // No may-play grant — recipient is None.
        assert_eq!(entry.may_play_recipient, None);
        // Not a linked exile.
        assert_eq!(entry.exiled_by, None);
    }

    #[test]
    fn exile_card_view_surfaces_linked_exile_source() {
        // A card exiled "until ~ leaves the battlefield" carries the
        // linking source's CardId so the client can tether it.
        let mut state = two_player_game();
        let src = crate::card::CardId(4242);
        let bolt_id = state.next_id();
        let mut bolt = crate::card::CardInstance::new(bolt_id, catalog::lightning_bolt(), 0);
        bolt.exiled_by = Some(crate::card::ExileLink {
            source: src,
            return_to: crate::card::ExileReturnZone::Hand,
            monarch_guard: None,
        });
        state.exile.push(bolt);
        let view = project(&state, 0);
        let entry = view.exile.iter().find(|c| c.id == bolt_id).expect("bolt in exile");
        assert_eq!(entry.exiled_by, Some(src));
    }

    #[test]
    fn exile_card_view_surfaces_may_play_recipient() {
        // When an exile card carries a may_play_until permission (e.g.
        // Conspiracy Theorist's exile-top), the recipient seat surfaces
        // through the view so the client can paint a "may play" badge.
        let mut state = two_player_game();
        let bolt_def = catalog::lightning_bolt();
        let bolt_id = state.next_id();
        let mut bolt = crate::card::CardInstance::new(bolt_id, bolt_def, 0);
        bolt.controller = 0;
        bolt.may_play_until = Some(crate::card::MayPlayPermission { cast_only: false, locks_further_casts: false, one_cast_group: None,
            player: 0,
            granted_turn: 1,
            duration: crate::card::MayPlayDuration::EndOfControllersNextTurn,
            exile_after: false,
            miracle: false,
            pay_life: false,
            bottom_after: false,
            undaunted: false,
            affinity_for_artifacts: false,
            enters_tapped: false,
        });
        state.exile.push(bolt);

        let view = project(&state, 0);
        let entry = view.exile.iter().find(|c| c.id == bolt_id).expect("bolt in exile");
        assert_eq!(entry.may_play_recipient, Some(0));
    }

    #[test]
    fn project_surfaces_emblem_names() {
        let mut state = two_player_game();
        state.players[0].emblems.push(crate::player::Emblem {
            name: "Professor Dellian Fel".into(),
            triggered: vec![],
            statics: vec![],
            this_turn: false,
            until_your_next_turn: false,
            source: None, boon: None });
        let view = project(&state, 0);
        assert_eq!(view.players[0].emblems, vec!["Professor Dellian Fel".to_string()]);
    }

    #[test]
    fn project_surfaces_static_emblem_ability_text() {
        use crate::card::StaticAbility;
        use crate::effect::{Selector, StaticEffect};
        let mut state = two_player_game();
        state.players[0].emblems.push(crate::player::Emblem {
            name: "Vivien Reid".into(),
            triggered: vec![],
            statics: vec![StaticAbility {
                description: "Creatures you control get +2/+2.",
                effect: StaticEffect::PumpPT {
                    applies_to: Selector::This,
                    power: 2,
                    toughness: 2,
                },
            }],
            this_turn: false,
            until_your_next_turn: false,
            source: None, boon: None });
        let view = project(&state, 0);
        assert_eq!(
            view.players[0].emblems,
            vec!["Vivien Reid — Creatures you control get +2/+2.".to_string()]
        );
    }

    #[test]
    fn spell_cast_lock_surfaces_after_casting_the_locked_category() {
        // Deafening Silence in play, no spell cast yet → not reached.
        let mut g = two_player_game();
        g.add_card_to_battlefield(0, catalog::deafening_silence());
        let before = project(&g, 0).players[0].spell_cast_lock.clone();
        assert!(!before.noncreature_reached, "lock not reached before any cast");
        // Cast a noncreature spell; the lock is now reached for player 0.
        let bolt = g.add_card_to_hand(0, catalog::lightning_bolt());
        g.players[0].mana_pool.add(crate::mana::Color::Red, 1);
        g.perform_action(crate::game::GameAction::CastSpell {
            card_id: bolt, target: Some(crate::game::Target::Player(1)),
            additional_targets: vec![], mode: None, x_value: None,
        }).expect("cast bolt");
        crate::game::drain_stack(&mut g);
        let after = project(&g, 0).players[0].spell_cast_lock.clone();
        assert!(after.noncreature_reached, "noncreature lock reached after a noncreature cast");
        assert!(!after.any_reached, "no Rule of Law in play → the any-spell lock stays clear");
    }

    #[test]
    fn off_turn_cast_lock_surfaces_for_the_nonactive_seat() {
        let mut g = two_player_game();
        assert!(!project(&g, 1).players[1].spell_cast_lock.off_turn_locked);
        g.add_card_to_battlefield(0, catalog::dosan_the_falling_leaf());
        // Dosan is symmetric: the non-active seat is locked, its controller
        // (the active player) is not.
        assert!(project(&g, 1).players[1].spell_cast_lock.off_turn_locked);
        assert!(!project(&g, 0).players[0].spell_cast_lock.off_turn_locked);
    }

    #[test]
    fn single_combat_creature_pw_lock_surfaces_in_view() {
        let mut g = two_player_game();
        assert!(!project(&g, 0).players[0].spell_cast_lock.creature_pw_locked);
        let sc = g.add_card_to_hand(0, catalog::single_combat());
        g.step = crate::game::TurnStep::PreCombatMain;
        g.priority.player_with_priority = 0;
        g.players[0].mana_pool.add(crate::mana::Color::White, 2);
        g.players[0].mana_pool.add_colorless(3);
        g.perform_action(crate::game::GameAction::CastSpell {
            card_id: sc, target: None, additional_targets: vec![], mode: None, x_value: None,
        }).expect("cast Single Combat");
        crate::game::drain_stack(&mut g);
        assert!(project(&g, 0).players[0].spell_cast_lock.creature_pw_locked, "lock surfaces for every seat");
        assert!(project(&g, 1).players[1].spell_cast_lock.creature_pw_locked);
    }

    #[test]
    fn void_winnower_surfaces_even_mv_cast_lock() {
        // No Void Winnower → not locked; the opponent's Void Winnower locks
        // player 0's even-mv casts (CR 601.3e).
        let mut g = two_player_game();
        assert!(!project(&g, 0).players[0].even_mv_cast_locked, "unlocked without the source");
        g.add_card_to_battlefield(1, catalog::void_winnower());
        assert!(project(&g, 0).players[0].even_mv_cast_locked, "opponent's Void Winnower locks");
        // The Void Winnower controller is unaffected by their own static.
        assert!(!project(&g, 1).players[1].even_mv_cast_locked, "the controller isn't locked");
    }

    #[test]
    fn damping_engine_surfaces_the_development_lock_and_its_shared_ability() {
        let mut g = two_player_game();
        let engine = g.add_card_to_battlefield(1, catalog::damping_engine());
        g.add_card_to_battlefield(0, catalog::grizzly_bears());
        g.add_card_to_battlefield(0, catalog::grizzly_bears());
        let view = project(&g, 0);
        assert!(view.players[0].development_locked, "seat 0 is ahead on permanents");
        assert!(!view.players[1].development_locked);
        // CR 113.3d — the escape ability is surfaced to the seat that doesn't
        // control the Engine, flagged so the client keeps the row live.
        let ability = view
            .battlefield
            .iter()
            .find(|p| p.id == engine)
            .and_then(|p| p.abilities.first())
            .expect("Damping Engine has an ability");
        assert!(ability.any_player);
        assert!(ability.cost_label.contains("any player"));
    }

    /// Bug fix: a hand card's targeted `from_hand` ability (Sureshot Sower's
    /// "{3}{G}, discard it: destroy target creature with flying") reached the
    /// client with no ability index or target flag, so it could not be
    /// activated. It now rides in `zone_abilities`, flagged as targeted.
    #[test]
    fn hand_card_view_carries_its_from_hand_abilities() {
        let mut g = two_player_game();
        let ss = g.add_card_to_hand(0, catalog::sureshot_sower());
        let view = project(&g, 0);
        let k = view.players[0]
            .hand
            .iter()
            .find_map(|h| match h {
                HandCardView::Known(k) if k.id == ss => Some(k.clone()),
                _ => None,
            })
            .expect("own hand is visible");
        assert_eq!(k.zone_abilities.len(), 1);
        assert_eq!(k.zone_abilities[0].index, 0);
        assert!(k.zone_abilities[0].needs_target);
        assert!(!k.zone_abilities[0].is_mana);
    }

    #[test]
    fn known_card_distinguishes_pitch_from_plain_alt_cost() {
        // Pyrokinesis exiles a red card (pitch) → needs_pitch = true.
        let pitch = crate::card::CardInstance::new(
            crate::card::CardId(1), catalog::pyrokinesis(), 0);
        let k = known_card(&pitch);
        assert!(k.has_alternative_cost);
        assert!(k.alt_cost_needs_pitch, "Pyrokinesis pitches a card");

        // Boulder Salvo's Surge is a plain alt cost (no exile) with a label.
        let surge = crate::card::CardInstance::new(
            crate::card::CardId(2), catalog::boulder_salvo(), 0);
        let k2 = known_card(&surge);
        assert!(k2.has_alternative_cost);
        assert!(!k2.alt_cost_needs_pitch, "Surge needs no pitch");
        assert_eq!(k2.alt_cost_label, "{1}{R}", "surge cost label rendered");

        // Warp (Haliya) is a plain alt cost surfaced with its {W} label.
        let haliya = crate::card::CardInstance::new(
            crate::card::CardId(3), catalog::haliya_guided_by_light(), 0);
        let k3 = known_card(&haliya);
        assert!(k3.has_alternative_cost && !k3.alt_cost_needs_pitch);
        assert_eq!(k3.alt_cost_label, "{W}", "warp cost label rendered");
    }

    #[test]
    fn alt_cost_availability_tracks_the_condition_gate() {
        // Prowl is unavailable before tribal combat damage, available after.
        let mut g = two_player_game();
        let id = g.add_card_to_hand(0, catalog::latchkey_faerie());
        let hand_view = |g: &crate::game::GameState| {
            let v = project(g, 0);
            match v.players[0].hand.iter().find(|h| matches!(h,
                crate::net::HandCardView::Known(k) if k.id == id)).unwrap()
            {
                crate::net::HandCardView::Known(k) => k.clone(),
                _ => unreachable!(),
            }
        };
        let k = hand_view(&g);
        assert!(k.has_alternative_cost && !k.alt_cost_available, "prowl gated off");
        g.players[0].prowl_types_this_turn.push(crate::card::CreatureType::Rogue);
        let k = hand_view(&g);
        assert!(k.alt_cost_available, "prowl available after a Rogue connected");
    }

    #[test]
    fn exile_view_surfaces_cipher_encoding() {
        // CR 702.46 — an exiled card encoded on a creature surfaces its carrier.
        let mut g = two_player_game();
        let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
        let mut card =
            crate::card::CardInstance::new(crate::card::CardId(999), catalog::shadow_slice(), 0);
        card.encoded_on = Some(bear);
        g.exile.push(card);
        let view = project(&g, 0);
        assert!(
            view.exile.iter().any(|e| e.encoded_on == Some(bear)),
            "exile view surfaces the cipher carrier"
        );
    }

    /// CR 702.187 — the graveyard view only flags a Mayhem cost once the owner
    /// has discarded that card this turn.
    #[test]
    fn graveyard_view_surfaces_mayhem_only_after_discard() {
        let mut g = two_player_game();
        let bolt = g.add_card_to_graveyard(0, catalog::electros_bolt());
        // In the graveyard but not discarded this turn → no affordance.
        let v0 = project(&g, 0);
        let e0 = v0.players[0].graveyard.iter().find(|c| c.id == bolt).expect("bolt in graveyard view");
        assert!(e0.mayhem_cost.is_none(), "no Mayhem affordance before a discard");
        // Mark it discarded this turn → the affordance surfaces.
        g.players[0].discarded_this_turn.insert(bolt);
        let v1 = project(&g, 0);
        let e1 = v1.players[0].graveyard.iter().find(|c| c.id == bolt).expect("bolt in graveyard view");
        assert_eq!(e1.mayhem_cost.as_ref().map(|c| c.cmc()), Some(2), "the mayhem cost surfaced");
    }

    /// CR 208.3 — a noncreature `*`-power Vehicle surfaces its live power and is
    /// flagged `pt_modified` once the board pushes it off its printed base.
    #[test]
    fn vehicle_dynamic_power_surfaces_in_view() {
        let mut g = two_player_game();
        let wagon = g.add_card_to_battlefield(0, catalog::lumbering_worldwagon());
        for _ in 0..3 { g.add_card_to_battlefield(0, catalog::forest()); }
        let view = project(&g, 0);
        let pv = view.battlefield.iter().find(|p| p.id == wagon).expect("wagon in view");
        assert_eq!(pv.power, 3, "power = lands controlled");
        assert!(pv.pt_modified, "noncreature Vehicle flagged as P/T-modified");
    }

    /// CR 702.122b/702.171c — Deathless Pilot's crew-power rider surfaces in the
    /// view so the client can badge "crews as +2".
    #[test]
    fn crew_power_bonus_surfaces_in_view() {
        let mut g = two_player_game();
        let pilot = g.add_card_to_battlefield(0, catalog::deathless_pilot());
        let plain = g.add_card_to_battlefield(0, catalog::grizzly_bears());
        let view = project(&g, 0);
        let pv = view.battlefield.iter().find(|p| p.id == pilot).expect("pilot in view");
        assert_eq!(pv.crew_power_bonus, 2, "rider surfaces");
        let bv = view.battlefield.iter().find(|p| p.id == plain).expect("bears in view");
        assert_eq!(bv.crew_power_bonus, 0, "no rider on a plain creature");
    }

    /// PlayerView surfaces the elimination cause so the HUD can annotate an
    /// eliminated portrait with why the player lost (CR 104.3).
    #[test]
    fn loss_reason_surfaces_in_player_view() {
        let mut g = two_player_game();
        assert_eq!(project(&g, 0).players[1].loss_reason, None, "still in the game");
        g.concede(1);
        assert_eq!(
            project(&g, 0).players[1].loss_reason.as_deref(),
            Some("conceded"),
            "concession is surfaced as its own cause",
        );
    }

    /// PlayerView surfaces the starting-life total so the HUD can render
    /// "N above starting" gates (CR 103.4 — Speaker of the Heavens).
    #[test]
    fn starting_life_surfaces_in_player_view() {
        let mut g = two_player_game();
        g.players[0].starting_life = 40;
        g.players[0].life = 47;
        let pv = &project(&g, 0).players[0];
        assert_eq!(pv.starting_life, 40);
        assert_eq!(pv.life - pv.starting_life, 7, "HUD can show +7 above start");
    }

    /// A non-mana alternative cost surfaces a descriptive label (Escape
    /// Detection's freerunning is "return a creature", not blank).
    #[test]
    fn alt_cost_label_describes_non_mana_riders() {
        let card = crate::card::CardInstance::new(
            crate::card::CardId(1), catalog::escape_detection(), 0);
        let k = known_card(&card);
        assert!(k.has_alternative_cost);
        assert!(k.alt_cost_label.contains("Return"),
            "alt-cost label describes the return rider, got {:?}", k.alt_cost_label);
    }

    /// The view labels a "deals combat damage to a planeswalker" trigger
    /// (Vraska, Swarm's Eminence) rather than leaving it blank.
    #[test]
    fn trigger_label_covers_combat_damage_to_planeswalker() {
        let mut g = two_player_game();
        // Vraska hears any damage to a planeswalker, the Apparition its own combat damage.
        for (def, label) in [
            (catalog::vraska_swarms_eminence(), "Dmg to PW or battle"),
            (catalog::grateful_apparition(), "Combat dmg to PW"),
        ] {
            let id = g.add_card_to_battlefield(0, def);
            let view = project(&g, 0);
            let perm = view.battlefield.iter().find(|p| p.id == id).unwrap();
            assert!(
                perm.triggered_ability_labels.iter().any(|s| s.contains(label)),
                "expected {label}; got {:?}",
                perm.triggered_ability_labels,
            );
        }
    }

    /// A permanent animated into a creature (Awakening of Vitu-Ghazi's land)
    /// surfaces `pt_modified` so the client draws its P/T box — even though its
    /// printed type isn't a creature.
    #[test]
    fn animated_noncreature_shows_pt_box() {
        use crate::card::{CounterType, CreatureType};
        use crate::effect::{Duration, Selector, Value};
        use crate::game::effects::EffectContext;
        use crate::game::types::Target;
        let mut g = two_player_game();
        let land = g.add_card_to_battlefield(0, catalog::forest());
        g.battlefield_find_mut(land).unwrap().add_counters(CounterType::PlusOnePlusOne, 9);
        let ctx = EffectContext::for_spell(0, Some(Target::Permanent(land)), 0, 0);
        g.resolve_effect(&Effect::BecomeCreature {
            what: Selector::Target(0),
            power: Value::ZERO,
            toughness: Value::ZERO,
            creature_types: vec![CreatureType::Elemental],
            keywords: vec![],
            duration: Duration::Permanent,
        }, &ctx).unwrap();
        let view = project(&g, 0);
        let pv = view.battlefield.iter().find(|p| p.id == land).unwrap();
        assert!(pv.pt_modified, "animated 9/9 land flags its P/T box");
    }
}
