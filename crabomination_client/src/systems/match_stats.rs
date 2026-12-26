//! Per-match stat tracking from the server event stream — turns played and
//! per-seat cards drawn / spells cast / damage taken — surfaced as a summary
//! block on the game-over modal.

use std::collections::HashMap;

use bevy::prelude::*;

use crabomination::card::CardId;
use crabomination::net::GameEventWire;

use crate::net_plugin::LatestServerEvents;

#[derive(Resource, Default, Clone, Debug, PartialEq)]
pub struct MatchStats {
    pub turns: u32,
    pub drawn: HashMap<usize, u32>,
    pub spells: HashMap<usize, u32>,
    pub damage_taken: HashMap<usize, u32>,
    /// Total life *lost* per seat — a superset of `damage_taken` that also
    /// counts drains, life payments (Phyrexian mana, painlands, fetches), and
    /// "lose N life" effects. Surfaced only when it exceeds damage taken so the
    /// summary highlights self-inflicted life loss.
    pub life_lost: HashMap<usize, u32>,
    pub life_gained: HashMap<usize, u32>,
    pub lands_played: HashMap<usize, u32>,
    pub discarded: HashMap<usize, u32>,
    pub milled: HashMap<usize, u32>,
    pub sacrificed: HashMap<usize, u32>,
    pub poison: HashMap<usize, u32>,
    /// Promised gifts given (CR 702.165) — a Bloomburrow-flavored situational
    /// counter surfaced only when nonzero.
    pub gifts: HashMap<usize, u32>,
    /// Damage each card dealt to players.
    pub hits: HashMap<CardId, u32>,
}

impl MatchStats {
    /// One compact line per seat, e.g.
    /// "Alice — 12 drawn · 9 spells · 6 lands · 15 dmg taken · 4 life gained".
    /// The five core counters always render; situational ones (discards,
    /// mills, sacrifices, poison) are appended only when nonzero so the
    /// common case stays one readable line.
    pub fn seat_line(&self, seat: usize, label: &str) -> String {
        let get = |m: &HashMap<usize, u32>| m.get(&seat).copied().unwrap_or(0);
        let mut line = format!(
            "{label} — {} drawn · {} · {} · {} dmg taken · {} life gained",
            get(&self.drawn),
            crate::ui_kit::count(get(&self.spells) as usize, "spell"),
            crate::ui_kit::count(get(&self.lands_played) as usize, "land"),
            get(&self.damage_taken),
            get(&self.life_gained),
        );
        for (map, noun) in [
            (&self.discarded, "discarded"),
            (&self.milled, "milled"),
            (&self.sacrificed, "sacrificed"),
            (&self.poison, "poison"),
            (&self.gifts, "gifts given"),
        ] {
            let n = get(map);
            if n > 0 {
                let noun = if n == 1 && noun == "gifts given" { "gift given" } else { noun };
                line.push_str(&format!(" · {n} {noun}"));
            }
        }
        // Only call out life lost beyond combat/burn — pure damage already
        // shows as "dmg taken", so non-damage life loss is the news here.
        let lost = get(&self.life_lost);
        if lost > get(&self.damage_taken) {
            line.push_str(&format!(" · {lost} life lost"));
        }
        line
    }
}

impl MatchStats {
    /// The card that dealt the players the most damage, and how much.
    pub fn hardest_hitter(&self) -> Option<(CardId, u32)> {
        self.hits.iter().map(|(id, n)| (*id, *n)).max_by_key(|(id, n)| (*n, std::cmp::Reverse(*id)))
    }
}

/// Fold the latest event batch into the running stats. `LatestServerEvents`
/// holds each batch for exactly one tick (cleared by `poll_net`), so a
/// per-frame reader never double-counts.
pub fn track_match_stats(events: Res<LatestServerEvents>, mut stats: ResMut<MatchStats>) {
    for ev in &events.0 {
        stats.fold(ev);
    }
}

impl MatchStats {
    /// Count one event. A `TurnStarted { turn: 1 }` after a running match
    /// resets the counters for the rematch.
    pub fn fold(&mut self, ev: &GameEventWire) {
        let stats = self;
        match ev {
            GameEventWire::TurnStarted { turn, .. } => {
                if *turn <= 1 && stats.turns > 1 {
                    *stats = MatchStats::default();
                }
                stats.turns = stats.turns.max(*turn);
            }
            GameEventWire::CardDrawn { player, .. } => {
                *stats.drawn.entry(*player).or_default() += 1;
            }
            GameEventWire::SpellCast { player, .. } => {
                *stats.spells.entry(*player).or_default() += 1;
            }
            GameEventWire::DamageDealt { amount, to_player: Some(p), from, .. } => {
                *stats.damage_taken.entry(*p).or_default() += amount;
                if let Some(from) = from {
                    *stats.hits.entry(*from).or_default() += amount;
                }
            }
            GameEventWire::LifeGained { player, amount } => {
                *stats.life_gained.entry(*player).or_default() += amount;
            }
            GameEventWire::LifeLost { player, amount } => {
                *stats.life_lost.entry(*player).or_default() += amount;
            }
            GameEventWire::LandPlayed { player, played: true, .. } => {
                *stats.lands_played.entry(*player).or_default() += 1;
            }
            GameEventWire::CardDiscarded { player, .. } => {
                *stats.discarded.entry(*player).or_default() += 1;
            }
            GameEventWire::CardMilled { player, .. } => {
                *stats.milled.entry(*player).or_default() += 1;
            }
            GameEventWire::CreatureSacrificed { who, .. }
            | GameEventWire::PermanentSacrificed { who, .. } => {
                *stats.sacrificed.entry(*who).or_default() += 1;
            }
            GameEventWire::PoisonAdded { player, amount } => {
                *stats.poison.entry(*player).or_default() += amount;
            }
            GameEventWire::GiftGiven { player } => {
                *stats.gifts.entry(*player).or_default() += 1;
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seat_line_folds_life_and_lands() {
        let mut s = MatchStats::default();
        *s.drawn.entry(0).or_default() += 3;
        *s.spells.entry(0).or_default() += 2;
        *s.lands_played.entry(0).or_default() += 4;
        *s.damage_taken.entry(0).or_default() += 5;
        *s.life_gained.entry(0).or_default() += 6;
        assert_eq!(
            s.seat_line(0, "P0"),
            "P0 — 3 drawn · 2 spells · 4 lands · 5 dmg taken · 6 life gained",
        );
    }

    #[test]
    fn life_lost_shown_only_beyond_damage_taken() {
        let mut s = MatchStats::default();
        *s.damage_taken.entry(0).or_default() += 4;
        // 4 lost = 4 damage → nothing extra to report.
        *s.life_lost.entry(0).or_default() += 4;
        assert!(!s.seat_line(0, "P0").contains("life lost"));
        // Two more lost to a drain (non-damage) → surfaced.
        *s.life_lost.entry(0).or_default() += 2;
        assert!(s.seat_line(0, "P0").contains("6 life lost"));
    }

    #[test]
    fn situational_counters_append_only_when_nonzero() {
        let mut s = MatchStats::default();
        *s.discarded.entry(1).or_default() += 2;
        *s.poison.entry(1).or_default() += 3;
        assert_eq!(
            s.seat_line(1, "P1"),
            "P1 — 0 drawn · 0 spells · 0 lands · 0 dmg taken · 0 life gained · 2 discarded · 3 poison",
        );
    }

    #[test]
    fn gifts_given_surfaced_only_when_nonzero() {
        let mut s = MatchStats::default();
        *s.gifts.entry(0).or_default() += 2;
        assert!(s.seat_line(0, "P0").contains("2 gifts given"));
        assert!(!s.seat_line(1, "P1").contains("gifts given"), "no gifts → omitted");
    }

    #[test]
    fn the_hardest_hitter_is_summed_by_card() {
        let mut s = MatchStats::default();
        let hit = |from, amount, to_player| GameEventWire::DamageDealt { amount, to_player, to_card: None, from: Some(CardId(from)) };
        for ev in [hit(1, 3, Some(0)), hit(2, 2, Some(1)), hit(2, 2, Some(0)), hit(3, 9, None)] {
            s.fold(&ev);
        }
        assert_eq!(s.hardest_hitter(), Some((CardId(2), 4)));
        assert_eq!(MatchStats::default().hardest_hitter(), None);
    }
}
