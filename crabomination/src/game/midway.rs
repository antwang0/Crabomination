//! CR 118.8 / 118.9d — a spell cast as an effect resolves is a spell: whoever casts it may still kick it, buy it back, entwine
//! it, replicate it, give a creature to its casualty. The card hops into the hand for the ordinary pipeline, as a lent one does
//! (`lent_cast.rs`), with what the effect leaves to pay in place of its mana cost and no question of timing.

use super::effects::cast_aim::CastAim;
use super::types::{GameAction, GameError, GameEvent, StackItem, Target};
use super::{GameState, HopFrom};
use crate::card::{AdditionalCastCost, CardId, CardInstance, Keyword, KeywordSlice, Zone};
use crate::decision::PickValue;
use crate::effect::Effect;
use crate::mana::ManaCost;

/// A cast with an optional additional cost, not yet aimed.
pub(crate) struct Extra {
    label: String,
    pub action: GameAction,
    /// What "Kicker—Sacrifice a land" gives up, where its caster chose.
    gives: Option<Vec<CardId>>,
}

/// What an effect's cast costs, and where the card is.
#[derive(Clone)]
pub(crate) struct Midway {
    pub player: usize,
    pub zone: Zone,
    /// A copy of the card is cast (CR 707.12), from where the card is; the card stays.
    pub copy: bool,
    /// In place of the mana cost, X still in it.
    pub cost: ManaCost,
    pub x: Option<u32>,
    /// Life paid besides.
    pub life: u32,
    pub exile_after: bool,
}

impl Midway {
    /// "Without paying its mana cost".
    pub(crate) fn free(player: usize, zone: Zone, exile_after: bool) -> Self {
        Midway { player, zone, copy: false, cost: ManaCost::default(), x: None, life: 0, exile_after }
    }
}

impl GameState {
    /// The optional additional costs of `card`, the mana ones first, the dearest leading.
    fn extras_of(&self, card: &CardInstance, player: usize) -> (Vec<Extra>, Vec<Extra>) {
        use GameAction as A;
        let (card_id, def) = (card.id, &card.definition);
        let (mode, x_value) = (None, None);
        let more = Vec::new;
        let (mut paid, mut given) = (Vec::new(), Vec::new());
        let mut pay = |label: String, action: GameAction| paid.push(Extra { label, action, gives: None });
        let times = |n: u32, cost: &ManaCost| if n == 1 { cost.summary() } else { format!("{} × {n}", cost.summary()) };
        if let Some(cost) = def.has_multikicker() {
            for n in (1..=10).rev() {
                pay(format!("Kicked {}", times(n, cost)), A::CastSpellMultikicked { card_id, times: n, target: None, additional_targets: more(), mode, x_value });
            }
        }
        if let Some(cost) = self.squad_cost_for(player, card) {
            for n in (1..=6).rev() {
                pay(format!("Squad {}", times(n, &cost)), A::CastSpellSquad { card_id, times: n, target: None, additional_targets: more(), mode, x_value });
            }
        }
        if let Some(cost) = def.replicate_cost() {
            for n in (1..=6).rev() {
                pay(format!("Replicate {}", times(n, cost)), A::CastSpellReplicate { card_id, times: n, target: None, additional_targets: more(), mode, x_value });
            }
        }
        let options = def.kicker_options.len();
        let mut sets: Vec<Vec<u8>> = (1u32..1 << options.min(8)).map(|m| (0..options as u8).filter(|i| m & (1 << i) != 0).collect()).collect();
        sets.sort_by_key(|s| std::cmp::Reverse(s.len()));
        for kickers in sets {
            let costs: Vec<String> = kickers.iter().map(|&i| def.kicker_options[i as usize].summary()).collect();
            pay(format!("Kicked {}", costs.join(" and ")), A::CastSpellKickers { card_id, kickers, target: None, additional_targets: more(), mode, x_value });
        }
        let offspring = def.keywords.iter().any(|k| matches!(k, Keyword::Offspring(_)));
        let granted = self.granted_offspring_cost(player, card);
        if let Some(cost) = def.has_kicker().or(granted.as_ref()).filter(|c| !c.has_x()) {
            let word = if offspring || def.has_kicker().is_none() { "Offspring" } else { "Kicked" };
            pay(format!("{word} {}", cost.summary()), A::CastSpellKicked { card_id, target: None, additional_targets: more(), mode, x_value });
        }
        if let Some(cost) = def.has_buyback() {
            pay(format!("Buyback {}", cost.summary()), A::CastSpellBuyback { card_id, target: None, additional_targets: more(), mode, x_value });
        }
        if let Some(cost) = def.has_entwine() {
            pay(format!("Entwine {}", cost.summary()), A::CastSpellEntwine { card_id, target: None, additional_targets: more(), mode, x_value });
        }
        let mut give = |label: String, action: GameAction| given.push(Extra { label, action, gives: None });
        if def.kicker_action_cost.is_some() {
            give("Kicked".into(), A::CastSpellKicked { card_id, target: None, additional_targets: more(), mode, x_value });
        }
        let casualty = self.casualty_for(player, def);
        let bargain = def.keywords.has_kw(&Keyword::Bargain);
        if casualty.is_some() || bargain {
            let mut named: Vec<(&str, i32)> = Vec::new();
            for b in self.battlefield.iter().filter(|b| b.controller == player) {
                let power = self.computed_permanent(b.id).map_or(0, |c| c.power);
                if named.contains(&(b.definition.name, power)) {
                    continue;
                }
                named.push((b.definition.name, power));
                if casualty.is_some_and(|n| self.computed_is_creature(b) && power >= n as i32) {
                    give(format!("Casualty: sacrifice {}", b.definition.name), A::CastSpellCasualty {
                        card_id, sacrifice: b.id, target: None, additional_targets: more(), mode, x_value,
                    });
                }
                if bargain {
                    give(format!("Bargain: sacrifice {}", b.definition.name), A::CastSpellBargain {
                        card_id, sacrifice: Some(b.id), target: None, additional_targets: more(), mode, x_value,
                    });
                }
            }
        }
        (paid, given)
    }

    /// The optional additional cost `cast.player` adds to `spell`; inner `None`, none. The dearest the mana allows leads, what
    /// takes more than mana comes last. Outer `None` is a suspend.
    pub(crate) fn ask_extra(&mut self, cursor: &mut usize, spell: &CardInstance, cast: &Midway, rerun: &Effect) -> Option<Option<Extra>> {
        if !self.asks_immediate_cast(cast.player) {
            return Some(None);
        }
        let (mut paid, mut given) = self.extras_of(spell, cast.player);
        let can = |e: &Extra| {
            self.auto_cast_aim_paid(spell, cast.player, cast.x.unwrap_or(0), &e.action)
                .is_some_and(|aim| self.clone().cast_midway(spell.id, cast, e, aim).is_ok())
        };
        paid.retain(can);
        given.retain(can);
        if paid.is_empty() && given.is_empty() {
            return Some(None);
        }
        let plain = paid.len();
        let mut options: Vec<String> = paid.iter().map(|e| e.label.clone()).collect();
        options.push("No additional cost".into());
        options.extend(given.iter().map(|e| e.label.clone()));
        let prompt = format!("Pay an additional cost for {}?", spell.definition.name);
        let at = self.ask_seat_option(cursor, cast.player, prompt, spell.id, options, rerun)?;
        let mut extra = match at.cmp(&plain) {
            std::cmp::Ordering::Less => paid.swap_remove(at),
            std::cmp::Ordering::Equal => return Some(None),
            std::cmp::Ordering::Greater => given.swap_remove(at - plain - 1),
        };
        // CR 601.2b — which land the kicker takes is its payer's to say.
        if let (GameAction::CastSpellKicked { .. }, Some(AdditionalCastCost::SacrificePermanent { filter, count })) =
            (&extra.action, &spell.definition.kicker_action_cost)
        {
            let mine: Vec<(CardId, String)> = self
                .battlefield
                .iter()
                .filter(|c| c.controller == cast.player && self.sacrificeable_for_cost(c))
                .filter(|c| self.evaluate_requirement_static(filter, &Target::Permanent(c.id), cast.player, Some(spell.id)))
                .map(|c| (c.id, c.definition.name.to_string()))
                .collect();
            if mine.len() > *count as usize && self.poses_to_person(cast.player) {
                let prompt = format!("Sacrifice for {}'s kicker", spell.definition.name);
                let first = mine.iter().take(*count as usize).map(|c| c.0).collect();
                extra.gives = Some(self.ask_seat_cards_logged(
                    cursor, cast.player, prompt, spell.id, mine, *count, *count, PickValue::Cost, rerun, first,
                )?);
            }
        }
        Some(Some(extra))
    }

    /// Offer `spell`'s optional costs and, one taken, aim and cast it so. `Some(false)`: cast it plainly. `None` is a suspend.
    pub(crate) fn offer_extra(
        &mut self,
        cursor: &mut usize,
        spell: &CardInstance,
        cast: &Midway,
        rerun: &Effect,
        events: &mut Vec<GameEvent>,
    ) -> Option<bool> {
        let Some(extra) = self.ask_extra(cursor, spell, cast, rerun)? else { return Some(false) };
        let aim = self.ask_cast_aim_paid(cursor, spell, cast.player, cast.x.unwrap_or(0), Some(&extra.action), rerun)?;
        self.clear_answer_log();
        if let Some(aim) = aim
            && self.clone().cast_midway(spell.id, cast, &extra, aim.clone()).is_ok()
            && let Ok(cast) = self.cast_midway(spell.id, cast, &extra, aim)
        {
            events.extend(cast);
        }
        Some(true)
    }

    /// Cast `id` from where it is as `extra` says, aimed at `aim`. An `Err` leaves the state half-paid: dry-run it first.
    pub(crate) fn cast_midway(&mut self, mut id: CardId, cast: &Midway, extra: &Extra, aim: CastAim) -> Result<Vec<GameEvent>, GameError> {
        use GameAction as A;
        let missing = GameError::CardNotInHand(id);
        let p = cast.player;
        self.pay_life_cost(p, cast.life);
        let zone = if cast.copy { super::effects::immediate_cast::copy_zone(cast.zone) } else { cast.zone };
        if cast.copy {
            let def = self.find_card_anywhere(id).ok_or(missing.clone())?.definition.arc();
            id = self.stage_copy(def, p, zone);
        }
        let mut card = match zone {
            Zone::Exile => self.take_from_exile(id),
            Zone::Graveyard => self.players.iter_mut().find_map(|pl| Self::take_card(&mut pl.graveyard, id)),
            Zone::Library => self.players.iter_mut().find_map(|pl| Self::take_card(&mut pl.library, id)),
            Zone::Hand => self.players.iter_mut().find_map(|pl| Self::take_card(&mut pl.hand, id)),
            _ => None,
        }
        .ok_or(missing)?;
        let from = match zone {
            Zone::Exile => HopFrom::Exile,
            Zone::Graveyard => HopFrom::Graveyard,
            Zone::Library => HopFrom::LibraryTop,
            _ => HopFrom::Hand,
        };
        card.may_play_until = None;
        card.granted_alt_cast_cost_eot = Some(cast.cost.clone());
        let tag = card.clone();
        self.players[p].hand.push(card);
        // CR 608.2g — no one gets priority; the caster's payment is tapped for, as every cast made here is.
        let held = (self.priority.player_with_priority, self.players[p].wants_ui, self.players[p].manual_mana);
        self.priority.player_with_priority = p;
        (self.players[p].wants_ui, self.players[p].manual_mana) = (false, false);
        self.scratch.cast_midway = true;
        if !aim.picks.is_empty() {
            self.scratch.pending_spree_modes = Some(aim.picks);
        }
        let (target, more, mode, x) = (aim.target, aim.more, aim.mode, cast.x);
        if extra.gives.is_some() {
            self.scratch.pending_cast_sacrifices = extra.gives.clone();
        }
        let done = self.on_a_hop(&tag, from, true, |g| match extra.action.clone() {
            A::CastSpellKicked { .. } => g.cast_spell_kicked(id, target, more, mode, x),
            A::CastSpellKickers { kickers, .. } => g.cast_spell_kickers(id, kickers, target, more, mode, x),
            A::CastSpellMultikicked { times, .. } => g.cast_spell_multikicked(id, times, target, more, mode, x),
            A::CastSpellSquad { times, .. } => g.cast_spell_squad(id, times, target, more, mode, x),
            A::CastSpellReplicate { times, .. } => g.cast_spell_replicate(id, times, target, more, mode, x),
            A::CastSpellBuyback { .. } => g.cast_spell_buyback(id, target, more, mode, x),
            A::CastSpellEntwine { .. } => g.cast_spell_entwine(id, target, more, mode, x),
            A::CastSpellCasualty { sacrifice, .. } => g.cast_spell_casualty(id, sacrifice, target, more, mode, x),
            A::CastSpellBargain { sacrifice, .. } => g.cast_spell_bargain(id, sacrifice, target, more, mode, x),
            _ => Err(GameError::InvalidTarget),
        });
        self.scratch.cast_midway = false;
        (self.priority.player_with_priority, self.players[p].wants_ui, self.players[p].manual_mana) = held;
        let mut events = done?;
        let mut on_stack = false;
        for item in self.stack.iter_mut() {
            if let StackItem::Spell { card, .. } = item
                && card.id == id
            {
                on_stack = true;
                card.cast_from_hand = zone == Zone::Hand;
                card.may_play_until = None;
                card.granted_alt_cast_cost_eot = None;
            }
        }
        if !on_stack {
            return Err(GameError::CardNotInHand(id));
        }
        if cast.exile_after {
            self.mark_spell_exiles_on_resolve(id);
        }
        if zone == Zone::Graveyard && !cast.copy {
            self.note_left_graveyard(tag.owner, id, &mut events);
        }
        self.scratch.cast_immediately_this_resolution = true;
        Ok(events)
    }
}
