//! Why a card in hand can't be cast or played right now, in a few words for
//! the player. The engine's own check is asked, by a dry run, and what it
//! answers is looked into before it is put in words: the errors are shared
//! between rules (a silencing effect's is Rule of Law's, `SorcerySpeedOnly`
//! also bars Flash Foliage), so an answer that can't be confirmed is left
//! unsaid.

use super::GameState;
use super::required_target::slot0_required;
use crate::card::{CardDefinition, CardId, Keyword};
use crate::effect::Effect;
use crate::game::affordances::Probe;
use crate::game::{GameAction, GameError, HandAffordances};
use crate::mana::{Color, ManaSymbol};

/// More than any card asks for beyond what is on the table.
const PLENTY: u32 = 30;

impl HandAffordances {
    /// Whether there is some way to cast or play `card` from the hand.
    fn plays(&self, card: CardId) -> bool {
        [
            &self.castable, &self.kickable, &self.buyback, &self.bestowable, &self.dashable, &self.blitzable, &self.warpable,
            &self.adventurable, &self.omenable, &self.splittable_right, &self.bargainable, &self.squadable, &self.spreeable,
            &self.replicatable, &self.conspirable, &self.multikickable, &self.convokable, &self.miracle, &self.free_castable,
            &self.morphable, &self.back_castable, &self.prototypable,
        ]
        .into_iter()
        .any(|ways| ways.contains(&card))
            || self.room_castable.iter().any(|(id, _)| *id == card)
    }
}

/// Whether the card has a second spell castable from the hand (an Adventure,
/// a split card, a Room, a modal double-faced card), and whether that one is
/// an instant.
fn other_half(def: &CardDefinition) -> (bool, bool) {
    let sides = [&def.adventure, &def.omen].into_iter().flatten().map(|a| a.is_instant_speed());
    let split = def.split.iter().filter(|s| !s.aftermath).map(|s| s.right.is_instant_speed());
    let room = def.room.iter().map(|_| false);
    let back =
        def.back_face.iter().filter(|b| !b.is_land() && !b.cost.symbols.is_empty()).map(|b| b.is_instant_speed());
    let mut halves = sides.chain(split).chain(room).chain(back).peekable();
    (halves.peek().is_some(), halves.any(|instant| instant))
}

impl GameState {
    /// Each card in `seat`'s hand that `ways` has no way to cast or play, with
    /// the reason, where one is certain. Empty off priority and while a choice
    /// is pending, when nothing could be played anyway.
    pub fn hand_refusals(&self, seat: usize, ways: &HandAffordances) -> Vec<(CardId, String)> {
        if self.player_with_priority() != seat || self.pending_decision.is_some() {
            return Vec::new();
        }
        let mut template = self.affordance_probe_template();
        // The engine pays: a hand-paying seat is asked for its sources, and
        // that is no refusal.
        template.players[seat].let_the_engine_pay();
        self.players[seat]
            .hand
            .iter()
            .filter(|card| !ways.plays(card.id))
            .filter_map(|card| Some((card.id, self.refusal(&template, seat, card.id)?)))
            .collect()
    }

    fn refusal(&self, template: &GameState, seat: usize, id: CardId) -> Option<String> {
        let card = self.players[seat].hand.iter().find(|c| c.id == id)?;
        let def = &card.definition;
        // Never cast from the hand (Ancestral Vision).
        if def.no_mana_cost && !def.is_land() {
            return None;
        }
        let land = def.is_land();
        // A land on its other side is a way to play it.
        if !land
            && def.back_face.as_ref().is_some_and(|back| back.is_land())
            && Self::would_accept_on(template, GameAction::PlayLandBack(id))
        {
            return None;
        }
        // CR 305.1, 307.1 — the timing, asked as the play itself asks it.
        let (other_spell, other_at_any_time) = other_half(def);
        let barred =
            if land { !self.can_cast_sorcery_speed(seat) } else { self.sorcery_timing_bars(seat, card, u32::MAX) };
        if barred && (land || !def.is_instant_speed()) {
            return if other_at_any_time { None } else { self.not_now(seat).map(Into::into) };
        }
        if def.cast_only_during_combat && !self.step.is_combat_phase() {
            return Some("Only during combat".into());
        }
        // What one half lacks is no word on the card.
        if other_spell {
            return None;
        }
        if land {
            // CR 305.2.
            let (played, may) = (self.players[seat].lands_played_this_turn, self.max_lands_per_turn(seat));
            if played > 0 && played >= may {
                return Some(match played {
                    1 => "You already played a land this turn".into(),
                    _ => format!("You already played {played} lands this turn"),
                });
            }
            let action = GameAction::PlayLand(id);
            let error = Self::refused(template, &action)?;
            return matches!(error, GameError::AlreadyPlayedLand | GameError::SpellNameLocked)
                .then(|| self.stopped_by(template, &action, &error));
        }
        // Each mode has its own targets; the last thing asked is the mana, so
        // a mode that fails there is the nearest to working.
        let effect = &def.effect;
        let modes: Vec<Option<usize>> = match effect {
            Effect::ChooseMode(modes) => (0..modes.len()).map(Some).collect(),
            _ => vec![None],
        };
        let mut untargeted = 0;
        let mut other = None;
        for mode in &modes {
            let (mut target, additional_targets) = if effect.requires_target() {
                self.auto_targets_for_effect_all_slots(effect, seat, *mode)
            } else {
                (None, Vec::new())
            };
            // CR 601.2c. The pick above passes over a target no one would
            // want (your own creature for a Murder); it is a target.
            let needs_target = slot0_required(effect, *mode, false, 0);
            if needs_target && target.is_none() {
                let body = match (effect, mode) {
                    (Effect::ChooseMode(modes), Some(m)) => &modes[*m],
                    _ => effect,
                };
                target = self.enumerate_legal_targets_with_source(body, seat, Some(id)).into_iter().next();
            }
            if needs_target && target.is_none() {
                untargeted += 1;
                continue;
            }
            let action =
                GameAction::CastSpell { card_id: id, target, additional_targets, mode: *mode, x_value: None };
            match Self::refused(template, &action)? {
                GameError::Mana(_) => return Some(self.short_of_mana(template, seat, id, &action)),
                error => other = other.or(Some((action, error))),
            }
        }
        if untargeted == modes.len() {
            return Some("No legal target".into());
        }
        let (action, error) = other?;
        match error {
            // CR 702.61.
            GameError::SplitSecondLock => Some("A spell with split second is on the stack".into()),
            GameError::CantCastNoncreature
            | GameError::CantCastPermanentSpells
            | GameError::SilencedThisTurn
            | GameError::SpellNameLocked
            | GameError::SpellLimitReached => Some(self.stopped_by(template, &action, &error)),
            // An instant held to sorcery timing (Teferi, Time Raveler).
            GameError::SorcerySpeedOnly if barred => Some(self.stopped_by(template, &action, &error)),
            _ => None,
        }
    }

    /// The error `action` meets; none when it goes through or asks something.
    fn refused(template: &GameState, action: &GameAction) -> Option<GameError> {
        crate::game::pay_census::in_probe(|| template.clone().perform_action_inner(action.clone()).err())
    }

    /// What keeps `seat` from playing at sorcery speed (CR 117.1a).
    fn not_now(&self, seat: usize) -> Option<&'static str> {
        if !self.on_active_team(seat) {
            Some("Only on your turn")
        } else if !self.step.is_main_phase() {
            Some("Only in your main phase")
        } else if !self.stack.is_empty() {
            Some("Only with nothing on the stack")
        } else {
            None
        }
    }

    /// The permanent that forbids `action`, by name: the one without whose
    /// static abilities the refusal is another or none.
    fn stopped_by(&self, template: &GameState, action: &GameAction, error: &GameError) -> String {
        let mut asked: Vec<&str> = Vec::new();
        for card in self.battlefield.iter().filter(|c| !c.definition.static_abilities.is_empty()) {
            let name = card.definition.name;
            if asked.contains(&name) {
                continue;
            }
            asked.push(name);
            let mut without = template.clone();
            let same: Vec<CardId> = self.battlefield.iter().filter(|c| c.definition.name == name).map(|c| c.id).collect();
            for id in same {
                if let Some(c) = without.battlefield_find_mut(id) {
                    std::sync::Arc::make_mut(c.definition_mut()).static_abilities.clear();
                }
            }
            if Self::refused(&without, action).as_ref() != Some(error) {
                return format!("Stopped by {name}");
            }
        }
        let verb = if matches!(action, GameAction::PlayLand(_)) { "playing" } else { "casting" };
        format!("An effect stops you from {verb} it")
    }

    /// What mana `action` lacks: the least that, added to the pool, pays for
    /// it with what is on the table.
    fn short_of_mana(&self, template: &GameState, seat: usize, id: CardId, action: &GameAction) -> String {
        let vague = || "Not enough mana".to_string();
        let Some(card) = self.players[seat].hand.iter().find(|c| c.id == id) else { return vague() };
        let def = &card.definition;
        // Creatures, artifacts or a graveyard could pay part of these.
        if def.keywords.iter().any(|k| matches!(k, Keyword::Convoke | Keyword::Improvise | Keyword::Delve | Keyword::Assist)) {
            return vague();
        }
        let symbols = &def.cost.symbols;
        // {C} and {S} are paid with their own kind, which colorless mana added
        // here would pass for; a hybrid has more than one answer.
        let plain = |s: &ManaSymbol| matches!(s, ManaSymbol::Colored(_) | ManaSymbol::Generic(_) | ManaSymbol::X);
        if !symbols.iter().all(plain) {
            return vague();
        }
        let pays = |colored: &[(Color, u32)], any: u32| {
            let mut rich = template.clone();
            let pool = &mut rich.players[seat].mana_pool;
            colored.iter().for_each(|(color, n)| pool.add(*color, *n));
            pool.add_colorless(any);
            matches!(Self::probe_on(&rich, action.clone()), Probe::Accepted(_))
        };
        // Each `pays` is a whole cast on a clone, so the likely answer is tried
        // first: a color is lacking not at all, the rest by what the table's
        // sources leave of the cost.
        let mut lacks: Vec<(Color, u32)> =
            Color::ALL.into_iter().map(|c| (c, def.cost.pips_of(c))).filter(|(_, n)| *n > 0).collect();
        for i in 0..lacks.len() {
            let pips = lacks[i].1;
            for n in 0..=pips {
                lacks[i].1 = n;
                if n < pips && pays(&lacks, PLENTY) {
                    break;
                }
            }
        }
        let colored: u32 = lacks.iter().map(|(_, n)| n).sum();
        let sources = self.battlefield.iter().filter(|c| c.controller == seat && !c.tapped && c.definition.is_land()).count();
        let mut any = def.cost.cmc().saturating_sub(colored + sources as u32 + self.players[seat].mana_pool.total());
        if pays(&lacks, any) {
            while any > 0 && pays(&lacks, any - 1) {
                any -= 1;
            }
        } else if pays(&lacks, PLENTY) {
            while any < PLENTY && !pays(&lacks, any + 1) {
                any += 1;
            }
            any += 1;
        } else {
            return vague();
        }
        // A land that makes either color leaves it open which one is missing.
        let either = (0..lacks.len()).any(|i| {
            lacks[i].1 > 0
                && (0..lacks.len()).filter(|j| *j != i).any(|j| {
                    let mut swapped = lacks.clone();
                    swapped[i].1 -= 1;
                    swapped[j].1 += 1;
                    pays(&swapped, any)
                })
        });
        let total = any + colored;
        match total {
            0 => vague(),
            _ if either => format!("Needs {total} more mana"),
            _ => {
                let generic = if any > 0 { format!("{{{any}}}") } else { String::new() };
                let colored: String = lacks.iter().map(|(c, n)| format!("{{{}}}", c.short_name()).repeat(*n as usize)).collect();
                format!("Needs {generic}{colored} more")
            }
        }
    }
}
