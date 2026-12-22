//! `CRAB_POD_VIEW=<n>`: after every `n`th pod action each seat's
//! [`ClientView`](crate::net::ClientView) and the spectator's are built and
//! read back from their JSON. A human's table does this after every action; a
//! bot pod never did, so a projection panic or an unreadable view only showed
//! in someone's game. Checked too: no view names a card only hidden zones hold
//! (CR 401.2, 402.3) — decks are singleton, so such a name can only be a leak.

use std::collections::HashSet;

use crate::card::CardInstance;
use crate::game::GameState;
use crate::game::types::StackItem;
use crate::net::ClientView;
use crate::server::view;

/// The probe's stride, read once (`None`: off).
pub(crate) fn rate() -> Option<usize> {
    static RATE: std::sync::OnceLock<Option<usize>> = std::sync::OnceLock::new();
    *RATE.get_or_init(|| std::env::var("CRAB_POD_VIEW").ok().and_then(|s| s.parse().ok()).filter(|&n| n > 0))
}

/// What is wrong with any viewer's projection of `g`.
pub(crate) fn faults(g: &GameState) -> Vec<String> {
    let mut out = Vec::new();
    let public = public_names(g);
    for viewer in (0..g.players.len()).map(Some).chain([None]) {
        let v = match viewer {
            Some(seat) => view::project(g, seat),
            None => view::project_spectator(g),
        };
        let who = viewer.map_or("spectator".to_string(), |s| format!("p{s}"));
        let json = match serde_json::to_string(&v) {
            Ok(j) => j,
            Err(e) => {
                out.push(format!("{who}'s view does not serialize: {e}"));
                continue;
            }
        };
        match serde_json::from_str::<ClientView>(&json) {
            Err(e) => out.push(format!("{who}'s view does not read back: {e}")),
            Ok(back) if serde_json::to_string(&back).ok().as_deref() != Some(&json) => {
                out.push(format!("{who}'s view reads back differently"));
            }
            Ok(_) => {}
        }
        // An ask shows its own player what it reveals (a search, a scry).
        if g.pending_decision.as_ref().is_some_and(|d| Some(d.acting_player()) == viewer) {
            continue;
        }
        let named: HashSet<&str> =
            json.split("\"name\":\"").skip(1).filter_map(|t| t.split('"').next()).collect();
        for (card, zone) in hidden_from(g, viewer) {
            if named.contains(card.definition.name) && !public.contains(card.definition.name) {
                out.push(format!("{who} reads {} in {zone}", card.definition.name));
            }
        }
    }
    out
}

/// Names a card in a public zone carries, whoever may be looking.
fn public_names(g: &GameState) -> HashSet<&'static str> {
    let mut out: HashSet<&'static str> = HashSet::new();
    let mut add = |c: &CardInstance| {
        // Both faces: a view shows the other one too.
        let d = &c.definition;
        out.insert(d.name);
        out.extend(d.back_face.as_ref().map(|b| b.name));
        out.extend(c.front_face.as_ref().map(|f| f.name));
        for part in c.meld_parts.iter().chain(c.mutate_stack.iter()) {
            out.insert(part.definition.name);
        }
    };
    g.battlefield.iter().chain(g.phased_out.iter()).chain(g.exile.iter()).for_each(&mut add);
    for si in g.stack.iter() {
        if let StackItem::Spell { card, .. } = si {
            add(card);
        }
    }
    for p in &g.players {
        p.graveyard.iter().chain(p.command.iter()).for_each(&mut add);
    }
    out
}

/// The hand and library cards `viewer` has no way to know.
fn hidden_from(g: &GameState, viewer: Option<usize>) -> Vec<(&CardInstance, String)> {
    let me = viewer.unwrap_or(crate::net::SPECTATOR_SEAT);
    let bit = viewer.map_or(0, crate::card::seat_bit);
    let mut out = Vec::new();
    for (q, p) in g.players.iter().enumerate() {
        if !g.hand_visible_to(me, q) {
            out.extend(p.hand.iter().filter(|c| c.known_to & bit == 0).map(|c| (c, format!("p{q}'s hand"))));
        }
        let top = view::library_top_known_to(g, q, me);
        let library = p.library.iter().enumerate().filter(|&(i, c)| !(top && i == 0) && c.known_to & bit == 0);
        out.extend(library.map(|(_, c)| (c, format!("p{q}'s library"))));
    }
    // A name the viewer legitimately has elsewhere is no evidence.
    let seats = || g.players.iter().enumerate();
    let own: HashSet<&str> = seats()
        .filter(|&(q, _)| g.hand_visible_to(me, q))
        .flat_map(|(_, p)| p.hand.iter())
        .chain(seats().flat_map(|(_, p)| p.hand.iter().chain(p.library.iter())).filter(|c| c.known_to & bit != 0))
        .chain(seats().filter(|&(q, _)| view::library_top_known_to(g, q, me)).filter_map(|(_, p)| p.library.first()))
        .map(|c| c.definition.name)
        .collect();
    out.retain(|(c, _)| !own.contains(c.definition.name));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pod::{Pilot, build_pod_template, play_pod_game_observed, pod_field};

    /// Every seat's view of a pod's opening turns builds, reads back and
    /// hides the other hands.
    #[test]
    fn a_pods_views_read_back_and_hide_the_other_hands() {
        let t = build_pod_template(&pod_field(3));
        let mut round = 0usize;
        let mut check = |g: &GameState| {
            round += 1;
            if round.is_multiple_of(40) {
                assert_eq!(faults(g), Vec::<String>::new(), "turn {} {:?}", g.turn_number, g.step);
            }
        };
        play_pod_game_observed(&t, &vec![Pilot::default(); 3], 120, 9, None, None, Some(&mut check));
        assert!(round > 200, "a few boards were read: {round}");
    }
}
