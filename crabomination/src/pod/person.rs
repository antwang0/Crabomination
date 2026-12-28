//! `CRAB_POD_PERSON=<n>`: the pod's first `n` seats are flagged as people
//! (`Player::manual_mana`) while their actions run, so every question only a
//! person is asked (`game/rehearsal.rs`) comes up and is answered by a bot. A
//! sweep tool; pair it with `CRAB_POD_FUZZ` for random answers.

use crate::game::types::GameEvent;
use crate::game::{GameAction, GameError, GameState};

pub(super) fn seats() -> usize {
    static SEATS: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    *SEATS.get_or_init(|| std::env::var("CRAB_POD_PERSON").ok().and_then(|s| s.parse().ok()).unwrap_or(0))
}

/// `CRAB_POD_LISTED=1`: of one play in eight a bot makes, is it one the client would have offered a person
/// (`ClientView::offers`), and that way of playing it (`way_listed`)? What isn't goes to stderr as `unlisted`, and a view that took over 100 ms as `slow view`.
fn check_listed(g: &GameState, action: &GameAction) {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if !*ON.get_or_init(|| std::env::var_os("CRAB_POD_LISTED").is_some()) || !g.battlefield.len().wrapping_add(g.stack.len()).is_multiple_of(3) {
        return;
    }
    use GameAction as A;
    let id = match action {
        A::ActivateAbility { card_id, .. } | A::ActivateLoyaltyAbility { card_id, .. } => Some(*card_id),
        A::Equip { equipment, .. } | A::Reconfigure { equipment, .. } => Some(*equipment),
        A::Crew { vehicle, .. } => Some(*vehicle),
        A::Saddle { mount, .. } => Some(*mount),
        A::TurnFaceUp { card_id } => Some(*card_id),
        A::UnlockRoomDoor { card_id, .. } => Some(*card_id),
        other => other.cast_card_id(),
    };
    let Some(id) = id else { return };
    let seat = g.priority.player_with_priority;
    // A mana ability is the client's own to offer.
    if let A::ActivateAbility { ability_index, .. } = action
        && g.find_card_anywhere(id)
            .and_then(|c| c.definition.activated_abilities.get(*ability_index))
            .is_none_or(|a| crate::game::actions::is_mana_ability_public(&a.effect))
    {
        return;
    }
    let before = g;
    let mut g = g.clone();
    (g.players[seat].wants_ui, g.players[seat].manual_mana) = (true, true);
    let begun = std::time::Instant::now();
    let view = crate::server::view::project(&g, seat);
    if begun.elapsed().as_millis() > 100 {
        eprintln!("slow view: {} ms, {} permanents, {} in hand", begun.elapsed().as_millis(), g.battlefield.len(), g.players[seat].hand.len());
    }
    // The client goes by the card's own waterbend and gift (`KnownCard`).
    if !matches!(action, A::CastSpellWaterbend { .. } | A::CastGift { .. }) && (!view.offers(id, matches!(action, A::CastSpell { .. } | A::CastSpellSpree { .. } | A::ActivateAbility { .. })) || !way_listed(&view, id, action, g.find_card_zone(id))) {
        let name = g.find_card_anywhere(id).map_or("?", |c| c.definition.name);
        let kind = format!("{action:?}");
        let kind = kind.split([' ', '(', '{']).next().unwrap_or_default();
        let why = view.hand_refusals.iter().find(|(c, _)| *c == id).map_or("", |(_, why)| why);
        let alone = {
            let mut g = g.clone();
            g.players[seat].let_the_engine_pay();
            let bots = g.perform_action(action.clone()).err();
            let mut g = before.clone();
            g.players[seat].manual_mana = true;
            (bots, g.perform_action(action.clone()).err())
        };
        let tapped = |id| before.battlefield_find(id).is_some_and(|c| c.tapped);
        let mine = before.battlefield.iter().filter(|c| c.controller == seat && !tapped(c.id)).map(|c| c.definition.name);
        eprintln!("unlisted: {kind} {name} in {:?}", g.find_card_zone(id));
        eprintln!("  said {why:?}; the engine paying, by hand: {alone:?}; {:?}", mine.collect::<Vec<_>>());
    }
}

/// Is this kind of cast of `id` in the list the client offers it from, or one of the engine's play ways? A kind with no
/// list of its own passes.
fn way_listed(v: &crate::net::ClientView, id: crate::card::CardId, action: &GameAction, zone: Option<crate::card::Zone>) -> bool {
    use GameAction as A;
    use crate::card::Zone;
    let same = |w: &crate::net::PlayWay| w.card == id && std::mem::discriminant(&w.action) == std::mem::discriminant(action);
    if v.play_ways.iter().any(same) {
        return true;
    }
    let list = match action {
        A::CastSpell { .. } | A::CastFromZoneWithoutPaying { .. } => {
            let lent = |w: &crate::net::PlayWay| {
                w.card == id && matches!(w.action, A::CastSpell { .. } | A::CastFromZoneWithoutPaying { .. })
            };
            return v.play_ways.iter().any(lent)
                || v.zone_plays.iter().any(|z| z.card == id)
                || match zone {
                    Some(Zone::Hand) => v.castable_hand.contains(&id) || v.free_castable_hand.contains(&id) || v.miracle_hand.contains(&id),
                    Some(Zone::Graveyard) => v.castable_graveyard.contains(&id) || v.may_play_castable.contains(&id),
                    Some(Zone::Exile) => v.may_play_castable.contains(&id) || v.castable_plotted.contains(&id),
                    _ => false,
                };
        }
        A::CastFromCommandZone { .. } => &v.castable_command,
        A::CastSpellKicked { .. } => &v.kickable_hand,
        A::CastSpellKickers { .. } => return v.kicker_option_sets.iter().any(|(c, _)| *c == id),
        A::CastSpellMultikicked { .. } => &v.multikickable_hand,
        A::CastSpellSquad { .. } => &v.squadable_hand,
        A::CastSpellReplicate { .. } => &v.replicatable_hand,
        A::CastSpellBuyback { .. } => &v.buyback_hand,
        A::CastBestow { .. } => &v.bestowable_hand,
        A::CastAdventure { .. } => &v.adventurable_hand,
        A::CastAdventureCreature { .. } => &v.adventure_exile,
        A::CastOmen { .. } => &v.omenable_hand,
        A::CastPrototype { .. } => &v.prototypable_hand,
        A::CastSplitRight { .. } => &v.splittable_right_hand,
        A::CastRoomDoor { .. } => return v.room_castable_hand.iter().any(|(c, _)| *c == id),
        // "Choose two" is a plain cast, whose modes are asked.
        A::CastSpellSpree { .. } => return v.spreeable_hand.contains(&id) || v.castable_hand.contains(&id),
        A::CastSpellBargain { .. } => &v.bargainable_hand,
        A::CastSpellConspire { .. } => &v.conspirable_hand,
        A::CastSpellSpliced { .. } => return v.spliceable_hand.iter().any(|(c, _)| *c == id),
        A::CastSpellConvoke { .. } | A::CastSpellWaterbend { .. } => &v.convokable_hand,
        A::CastSpellBack { .. } => &v.back_castable_hand,
        A::CastSpellAlternative { .. } => {
            return [&v.alt_castable_hand, &v.dashable_hand, &v.blitzable_hand, &v.warpable_hand].iter().any(|l| l.contains(&id));
        }
        A::CastFaceDown { .. } => &v.morphable_hand,
        A::CastPlotted { .. } => &v.castable_plotted,
        A::CastSplitFused { .. }
        | A::CastSpellEntwine { .. }
        | A::CastSpellCasualty { .. }
        | A::CastSpellSacrificeReduce { .. }
        | A::CastSpellDelve { .. }
        | A::CastMutate { .. }
        | A::CastForetold { .. }
        | A::CastAftermath { .. } => return false,
        _ => return true,
    };
    list.contains(&id)
}

fn flag(g: &mut GameState, people: usize, on: bool) {
    for p in g.players.iter_mut().take(people) {
        p.manual_mana = on;
    }
}

/// `CRAB_POD_BARE=1`: a cast a person's seat makes is also tried, on a copy, the way the client sends it: one target at most,
/// none for a kind whose aim the client leaves to the engine (`game/next_target.rs`). One that is refused where the whole
/// cast isn't goes to stderr as `bare`, and so does how many were tried.
fn check_bare(g: &GameState, action: &GameAction, people: usize) {
    use GameAction as A;
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    let seat = g.priority.player_with_priority;
    if !*ON.get_or_init(|| std::env::var_os("CRAB_POD_BARE").is_some()) || seat >= people || !action.is_cast() {
        return;
    }
    let (Some(first), more) = action.targets() else { return };
    let aimless = matches!(
        action,
        A::CastAdventure { .. } | A::CastSpellAlternative { .. } | A::CastSpellGrantedAlternative { .. } | A::CastSpellSpree { .. }
    );
    if more.is_empty() && !aimless {
        return;
    }
    static TRIED: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let tried = TRIED.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
    if tried.is_multiple_of(25) {
        eprintln!("bare casts tried: {tried}");
    }
    let mut bare = action.clone();
    bare.clear_targets();
    if !aimless {
        bare.add_target(first.clone());
    }
    let paid = |e: &GameError| matches!(e, GameError::ManualTapRequired { .. } | GameError::Mana(_));
    let run = |action: GameAction| {
        let mut g = g.clone();
        flag(&mut g, people, true);
        g.perform_action(action).and_then(|_| g.settle_target_asks()).err().filter(|e| !paid(e))
    };
    if let Some(e) = run(bare.clone())
        && run(action.clone()).is_none()
    {
        let name = action.cast_card_id().and_then(|id| g.find_card_anywhere(id)).map_or("?", |c| c.definition.name);
        eprintln!("bare: {name}: {e:?} for {bare:?}, whole {:?}", action.targets());
    }
}

/// Run `action` with the first `people` seats asked everything. A person taps
/// their own lands and a bot doesn't, so a refused one is retried as a bot's, from
/// the state before it (a refused answer spends its question). Between actions the
/// flag stays on only while a question is open: the bots probe their own plays
/// without it, and the answers to a person's question with it.
pub(super) fn perform(g: &mut GameState, action: GameAction, people: usize) -> Result<Vec<GameEvent>, GameError> {
    check_listed(g, &action);
    check_bare(g, &action, people);
    if people == 0 {
        return g.perform_action(action);
    }
    let before = g.clone();
    flag(g, people, true);
    let out = g.perform_action(action.clone()).or_else(|_| {
        *g = before;
        flag(g, people, false);
        g.perform_action(action)
    });
    let open = g.pending_decision.is_some();
    flag(g, people, open);
    out
}
