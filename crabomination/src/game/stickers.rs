//! CR 123 — stickers in a game: whose sheets, what a sticker costs, putting one
//! on, and the permanents that have the abilities of stickers elsewhere. The
//! stickers themselves are `crabomination_base::{sticker, sticker_abilities}`.

use super::effects::EffectContext;
use super::types::{GameEvent, StackItem, TriggerPush};
use super::{GameError, GameState};
use crate::card::{CardId, CardInstance, GRANTED_STICKER_KICKER_OPTION};
use crate::decision::PickValue;
use crate::effect::{Effect, PlayerRef, Selector, StaticEffect, StickerMeasure, StickerPut};
use crate::sticker::{
    self, SHEETS_PER_PLAYER, StickerId, StickerKinds, default_name_sticker_position, name_sticker_text, sticker_kind,
    sticker_label, sticker_pt, ticket_cost, unique_vowels,
};

/// What `measure` reads on one sticker.
pub(crate) fn measure_sticker(id: StickerId, measure: StickerMeasure) -> i32 {
    use StickerMeasure as M;
    let word = name_sticker_text(id);
    let letters = word.chars().filter(|c| c.is_alphabetic()).count();
    let named = !word.is_empty();
    match measure {
        M::Names => named as i32,
        M::NamesLongerThan(n) => (named && letters >= n as usize) as i32,
        M::NamesUpTo(n) => (named && letters <= n as usize) as i32,
        M::Letter(l) => word.chars().filter(|c| c.eq_ignore_ascii_case(&l)).count() as i32,
        M::UniqueVowels => unique_vowels(word) as i32,
        M::Power => sticker_pt(id).map_or(0, |(p, _)| p),
        M::Toughness => sticker_pt(id).map_or(0, |(_, t)| t),
    }
}

impl GameState {
    /// CR 123.2a/c — the three sticker sheets `seat` has this game, chosen at
    /// random from `sticker::DEFAULT_STICKER_SHEETS`. Drawn lazily on first need,
    /// not at game start, so a game without sticker cards stores nothing and
    /// spends no RNG draw (same distribution; only the reveal moves).
    pub fn sticker_sheets_of(&mut self, seat: usize) -> [u8; SHEETS_PER_PLAYER] {
        if let Some((_, sheets)) = self.sticker_sheets.iter().find(|(s, _)| *s == seat) {
            return *sheets;
        }
        use rand::seq::SliceRandom;
        let mut all: Vec<u8> = (0..sticker::DEFAULT_STICKER_SHEETS.len() as u8).collect();
        all.shuffle(&mut self.rng.draw());
        let mut sheets = [0u8; SHEETS_PER_PLAYER];
        sheets.copy_from_slice(&all[..SHEETS_PER_PLAYER]);
        self.sticker_sheets.push((seat, sheets));
        sheets
    }

    /// Fix `seat`'s sticker sheets (CR 123.2b's limited-play choice; tests
    /// and scripted setups). Replaces any earlier draw.
    pub fn set_sticker_sheets(&mut self, seat: usize, sheets: [u8; SHEETS_PER_PLAYER]) {
        self.sticker_sheets.retain(|(s, _)| *s != seat);
        self.sticker_sheets.push((seat, sheets));
    }

    /// CR 123.3 — the stickers of `kinds` `seat` could put on an object now:
    /// those on their sheets that aren't currently on any object they own. Only
    /// public zones can hold a stickered object (CR 123.5 strips stickers
    /// on the way into a hidden one), so those are the zones scanned.
    pub fn available_stickers(&mut self, seat: usize, kinds: StickerKinds) -> Vec<StickerId> {
        let sheets = self.sticker_sheets_of(seat);
        let mut in_use: Vec<StickerId> = Vec::new();
        {
            let mut note = |c: &CardInstance| {
                if c.owner == seat && c.has_stickers() {
                    in_use.extend(c.stickers.iter().map(|(id, _)| *id));
                }
            };
            self.battlefield.iter().for_each(&mut note);
            self.exile.iter().for_each(&mut note);
            for si in &self.stack {
                if let StackItem::Spell { card, .. } = si {
                    note(card);
                }
            }
            for p in &self.players {
                p.graveyard.iter().for_each(&mut note);
                p.command.iter().for_each(&mut note);
            }
        }
        sheets
            .iter()
            .flat_map(|&s| sticker::stickers_on_sheet(s, kinds))
            .filter(|id| !in_use.contains(id))
            .collect()
    }

    /// `Effect::PutSticker` — CR 123.3. Every question is asked before anything
    /// is paid or put, so a parked ask reruns the arm from its answers.
    #[inline(never)]
    pub(crate) fn put_stickers(
        &mut self,
        put: &StickerPut,
        effect: &Effect,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
    ) -> Result<(), GameError> {
        if self.last_name_sticker_vowels != 0 {
            self.last_name_sticker_vowels = 0;
        }
        let seat = ctx.controller;
        // CR 123.3b — only on an object the player owns.
        let mut on: Vec<CardId> = Vec::new();
        for e in self.resolve_selector(&put.on, ctx) {
            if let Some(id) = e.as_permanent_id().or_else(|| e.as_card_id())
                && !on.contains(&id)
                && self.find_card_anywhere(id).is_some_and(|c| c.owner == seat)
            {
                on.push(id);
            }
        }
        if on.is_empty() {
            return Ok(());
        }
        // CR 123.3c — a sticker's tickets are paid as it goes on, or, "without
        // paying", capped.
        let free = put.free_up_to.as_ref().map(|v| self.evaluate_value(v, ctx).max(0) as u32);
        let mut tickets = self.players[seat].tickets;
        let mut stock = self.available_stickers(seat, put.kinds);
        let source = ctx.source.unwrap_or(on[0]);
        let mut cursor = 0;
        let mut picks: Vec<(CardId, StickerId, u8)> = Vec::new();
        for _ in 0..put.count {
            stock.retain(|id| ticket_cost(*id) <= free.unwrap_or(tickets));
            if stock.is_empty() {
                break;
            }
            let obj = if let [only] = on[..] {
                only
            } else {
                let best = self.best_sticker_host(&on, &stock, put);
                let candidates = on
                    .iter()
                    .map(|&id| (id, self.find_card_anywhere(id).map_or(String::new(), |c| c.definition.name.to_string())))
                    .collect();
                let Some(picked) = self.ask_seat_cards_logged(
                    &mut cursor,
                    seat,
                    "Put a sticker on which?".to_string(),
                    source,
                    candidates,
                    if put.optional { 0 } else { 1 },
                    1,
                    PickValue::Gain,
                    effect,
                    vec![best],
                ) else {
                    return Ok(());
                };
                match picked.first() {
                    Some(&id) => id,
                    None if put.optional => break,
                    None => best,
                }
            };
            stock.sort_by_key(|id| std::cmp::Reverse(self.sticker_worth(obj, *id, put)));
            let mut ballot: Vec<String> = stock.iter().map(|id| sticker_label(*id)).collect();
            if put.optional {
                ballot.push("No sticker".to_string());
            }
            let Some(idx) =
                self.ask_seat_option(&mut cursor, seat, "Put which sticker on it?".to_string(), source, ballot, effect)
            else {
                return Ok(());
            };
            let Some(&sticker) = stock.get(idx) else { break };
            let mut spot = 0;
            if sticker_kind(sticker) == StickerKinds::NAME {
                let Some(at) = self.ask_name_sticker_spot(&mut cursor, seat, obj, sticker, &picks, source, effect) else {
                    return Ok(());
                };
                spot = at;
            }
            if free.is_none() {
                tickets -= ticket_cost(sticker);
            }
            stock.retain(|id| *id != sticker);
            picks.push((obj, sticker, spot));
        }
        self.clear_answer_log();
        for (obj, sticker, spot) in picks {
            self.put_one_sticker(seat, obj, sticker, spot, free.is_none(), events);
        }
        Ok(())
    }

    /// CR 123.6b — the word goes at the start of the name or after any number of
    /// its words. The blank (or the end) is offered first, so a first-option
    /// decider fills it. `None` while the ask is parked.
    #[allow(clippy::too_many_arguments)]
    fn ask_name_sticker_spot(
        &mut self,
        cursor: &mut usize,
        seat: usize,
        obj: CardId,
        sticker: StickerId,
        picks: &[(CardId, StickerId, u8)],
        source: CardId,
        effect: &Effect,
    ) -> Option<u8> {
        let Some(card) = self.find_card_anywhere(obj) else { return Some(0) };
        let base = card.copiable_definition().name;
        let mut before: Vec<(StickerId, u8)> = card.stickers.clone();
        before.extend(picks.iter().filter(|(o, ..)| *o == obj).map(|(_, id, at)| (*id, *at)));
        before.retain(|(id, _)| sticker_kind(*id) == StickerKinds::NAME);
        let name = sticker::stickered_name(base, &before);
        let default = default_name_sticker_position(&name);
        let words = name.split_whitespace().filter(|w| !w.chars().all(|c| c == '_')).count() as u8;
        let spots: Vec<u8> = std::iter::once(default).chain((0..=words).filter(|&p| p != default)).collect();
        if spots.len() == 1 {
            return Some(default);
        }
        let labels = spots
            .iter()
            .map(|&p| {
                let mut all = before.clone();
                all.push((sticker, p));
                sticker::stickered_name(base, &all)
            })
            .collect();
        let pick = self.ask_seat_option(cursor, seat, "Where does the sticker go?".to_string(), source, labels, effect)?;
        Some(spots.get(pick).copied().unwrap_or(default))
    }

    fn put_one_sticker(
        &mut self,
        seat: usize,
        obj: CardId,
        sticker: StickerId,
        spot: u8,
        paid: bool,
        events: &mut Vec<GameEvent>,
    ) {
        let cost = ticket_cost(sticker);
        if paid && cost > self.players[seat].tickets {
            return;
        }
        let Some(card) = self.find_card_anywhere_mut(obj) else { return };
        card.put_sticker(sticker, spot);
        if paid && cost > 0 {
            self.players[seat].tickets -= cost;
        }
        let kind = sticker_kind(sticker);
        // CR 123.8 / 613.4b — over the effects already on the permanent. In
        // any other zone the definition carries the numbers.
        if let Some((p, t)) = sticker_pt(sticker)
            && self.battlefield_find(obj).is_some()
        {
            use super::layers::{AffectedPermanents, ContinuousEffect, Layer, Modification, PtSublayer};
            let timestamp = self.next_timestamp();
            let duration = self.effect_duration_for(crate::effect::Duration::Permanent, seat);
            self.add_continuous_effect(ContinuousEffect {
                timestamp,
                source: obj,
                affected: AffectedPermanents::just(obj),
                layer: Layer::L7PowerTough,
                sublayer: Some(PtSublayer::SetValue),
                duration,
                modification: Modification::SetPowerToughness(p, t),
            });
        }
        if kind == StickerKinds::NAME {
            self.last_name_sticker_vowels = unique_vowels(name_sticker_text(sticker)) as u8;
        }
        events.push(GameEvent::StickerPlaced { card_id: obj, player: seat, kind });
        self.sync_borrowed_stickers();
    }

    fn best_sticker_host(&self, on: &[CardId], stock: &[StickerId], put: &StickerPut) -> CardId {
        // `max_by_key` keeps the last of equals; walk back to front for the first.
        on.iter()
            .rev()
            .copied()
            .max_by_key(|&id| stock.iter().map(|s| self.sticker_worth(id, *s, put)).max().unwrap_or(0))
            .unwrap_or(on[0])
    }

    /// What `sticker` is worth on `obj` to its owner: the headless pick, and the
    /// order a person sees the ballot in.
    fn sticker_worth(&self, obj: CardId, sticker: StickerId, put: &StickerPut) -> i32 {
        let kind = sticker_kind(sticker);
        if kind == StickerKinds::NAME {
            return measure_sticker(sticker, put.names_by);
        }
        if kind == StickerKinds::ART {
            // Worth a little more than a word: what art stickers pay for is
            // that they are there (Goblin Airbrusher, Roxi).
            return 5;
        }
        let Some(card) = self.find_card_anywhere(obj) else { return 0 };
        let bf = self.battlefield_find(obj);
        if bf.is_some_and(|c| c.controller != c.owner) {
            return -50;
        }
        let creature = self.computed_is_creature(card);
        if let Some((p, t)) = sticker_pt(sticker) {
            if !creature {
                return -10;
            }
            let (cp, ct) = bf.map_or((card.power(), card.toughness()), |c| (self.effective_power(c), self.effective_toughness(c)));
            return (p + t).saturating_sub(cp.saturating_add(ct)).saturating_mul(10);
        }
        // An ability sticker: what it costs, on the creature that carries it best.
        if creature { 10 * ticket_cost(sticker) as i32 + card.power().clamp(0, 9) } else { ticket_cost(sticker) as i32 }
    }

    /// `Effect::PumpPerStickerLetter` — the letter that begins the most of its
    /// name stickers is offered first.
    #[inline(never)]
    pub(crate) fn pump_per_sticker_letter(
        &mut self,
        what: &Selector,
        effect: &Effect,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
    ) -> Result<(), GameError> {
        let Some(obj) = self.resolve_selector(what, ctx).into_iter().find_map(|e| e.as_permanent_id()) else {
            return Ok(());
        };
        let begins = |g: &Self, l: char| {
            g.find_card_anywhere(obj).map_or(0, |c| {
                c.stickers
                    .iter()
                    .filter(|(id, _)| name_sticker_text(*id).chars().next().is_some_and(|c| c.eq_ignore_ascii_case(&l)))
                    .count() as i32
            })
        };
        let mut letters: Vec<char> = ('A'..='Z').collect();
        letters.sort_by_key(|l| std::cmp::Reverse(begins(self, *l)));
        let mut cursor = 0;
        let ballot = letters.iter().map(|l| l.to_string()).collect();
        let source = ctx.source.unwrap_or(obj);
        let Some(pick) = self.ask_seat_option(&mut cursor, ctx.controller, "Choose a letter".to_string(), source, ballot, effect)
        else {
            return Ok(());
        };
        self.clear_answer_log();
        let n = begins(self, letters[pick]);
        let pump = Effect::PumpPT {
            what: Selector::ExactObjects(vec![obj]),
            power: crate::effect::Value::Const(n),
            toughness: crate::effect::Value::Const(n),
            duration: crate::effect::Duration::EndOfTurn,
        };
        self.run_effect(&pump, ctx, events)
    }

    /// CR 123.7 — bring `borrowed_stickers` in line with the
    /// `BorrowsAbilityStickers` statics out. Asked only once a sheet was drawn.
    pub(crate) fn sync_borrowed_stickers(&mut self) {
        let abilities = |c: &CardInstance| -> Vec<StickerId> {
            c.stickers.iter().map(|(id, _)| *id).filter(|id| sticker_kind(*id) == StickerKinds::ABILITY).collect()
        };
        let mut want: Vec<(CardId, Vec<StickerId>)> = Vec::new();
        for c in self.battlefield.iter() {
            for sa in self.live_statics(c).iter() {
                match sa.effect {
                    StaticEffect::BorrowsAbilityStickers { equipped: true } => {
                        if let Some(host) = c.attached_to {
                            want.push((host, abilities(c)));
                        }
                    }
                    StaticEffect::BorrowsAbilityStickers { equipped: false } => {
                        let you = c.controller;
                        let owned = self.battlefield.iter().filter(|o| o.id != c.id && o.owner == you);
                        let buried = self.players[you].graveyard.iter();
                        want.push((c.id, owned.chain(buried).filter(|o| o.has_stickers()).flat_map(abilities).collect()));
                    }
                    _ => {}
                }
            }
        }
        let mut change: Vec<(CardId, Vec<StickerId>)> = Vec::new();
        for c in self.battlefield.iter() {
            let ids: Vec<StickerId> = want.iter().filter(|(h, _)| *h == c.id).flat_map(|(_, v)| v.iter().copied()).collect();
            if ids != c.borrowed_stickers {
                change.push((c.id, ids));
            }
        }
        for (id, ids) in change {
            if let Some(c) = self.battlefield_find_mut(id) {
                c.borrow_stickers(ids);
            }
        }
    }

    /// CR 702.33h — the sticker kicker a `CreatureSpellsHaveStickerKicker`
    /// static gives `p`'s spell `def` (Wicker Picker).
    pub fn granted_sticker_kicker(&self, p: usize, def: &crate::card::CardDefinition) -> Option<crate::mana::ManaCost> {
        if !def.is_creature() {
            return None;
        }
        self.battlefield.iter().filter(|c| c.controller == p).find_map(|c| {
            self.live_statics(c).iter().find_map(|sa| match sa.effect {
                StaticEffect::CreatureSpellsHaveStickerKicker { generic } => {
                    Some(crate::mana::cost(&[crate::mana::generic(generic)]))
                }
                _ => None,
            })
        })
    }

    /// CR 702.33h — "as an additional cost … if it's kicked, you get a ticket
    /// counter and you may put a sticker on this spell", asked just after the
    /// cast, over the spell.
    pub(crate) fn fire_sticker_kickers(&mut self, events: &[GameEvent]) {
        for ev in events {
            let GameEvent::SpellCast { player, card_id, .. } = *ev else { continue };
            let kicked = self.stack.iter().any(|si| {
                matches!(si, StackItem::Spell { card, .. } if card.id == card_id
                    && card.kicked_options.contains(&GRANTED_STICKER_KICKER_OPTION))
            });
            if kicked {
                let body = Effect::Seq(vec![
                    Effect::GainTickets { who: PlayerRef::You, amount: 1 },
                    Effect::PutSticker(Box::new(StickerPut {
                        on: Selector::ExactObjects(vec![card_id]),
                        kinds: StickerKinds::ANY,
                        ..StickerPut::default()
                    })),
                ]);
                self.push_stack(TriggerPush::new(card_id, player, body).build());
            }
        }
    }
}

impl GameState {
    /// How many supertypes, card types and subtypes permanent `id` has. The one asker
    /// excludes changelings (every one is a Brushwagg).
    pub(crate) fn type_line_words(&self, id: CardId) -> i32 {
        let Some(c) = self.computed_permanent(id) else { return 0 };
        let s = c.subtypes();
        (c.supertypes().len()
            + c.card_types().len()
            + s.creature_types.len()
            + s.land_types.len()
            + s.artifact_subtypes.len()
            + s.enchantment_subtypes.len()
            + s.planeswalker_subtypes.len()
            + s.battle_subtypes.len()) as i32
    }
}
