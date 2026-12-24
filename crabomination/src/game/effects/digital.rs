//! Magic: The Gathering Arena's digital-only verbs: seek (CR 701.52 in print),
//! conjure, spellbooks, double team, and "perpetually". A perpetual change is
//! written into the card's definition, so it follows the card through every
//! zone; the definition underneath is what a copy reads (`copiable`).

use std::sync::{Arc, OnceLock};

use rand::seq::{IndexedRandom, SliceRandom};

use crate::card::{CardData, CardDefinition, CardId, CardInstance, CardType, SelectionRequirement, StaticAbility};
use crate::cube::CardFactory;
use crate::effect::{
    Conjure, Conjured, Effect, Perpetual, PlayerRef, Predicate, Selector, StaticEffect, Value, ZoneDest,
};
use crate::game::effects::EffectContext;
use crate::game::{GameError, GameEvent, GameState};

/// Draws allowed before "a random [filter] card" is given up on.
const RANDOM_CARD_TRIES: usize = 3000;

/// Every catalog card that could be in a deck.
fn deck_cards() -> &'static [CardFactory] {
    static CARDS: OnceLock<Vec<CardFactory>> = OnceLock::new();
    CARDS.get_or_init(|| {
        use CardType as T;
        crate::card_registry::all_known_factories()
            .into_iter()
            .filter(|f| {
                let d = f();
                let playable = d.card_types.iter().all(|t| {
                    matches!(
                        t,
                        T::Creature
                            | T::Artifact
                            | T::Enchantment
                            | T::Instant
                            | T::Sorcery
                            | T::Planeswalker
                            | T::Battle
                            | T::Kindred
                            | T::Land
                    )
                });
                playable && !d.ante_only && d.attraction_lights.is_empty() && (d.is_land() || !d.cost.symbols.is_empty())
            })
            .collect()
    })
}

/// What `change` amounts to, its values read.
struct Change<'a> {
    of: &'a Perpetual,
    pump: Option<(i32, i32)>,
    base_pt: Option<(i32, i32)>,
    cost_less: i32,
    intensify: u32,
    base_power: Option<i32>,
}

impl Change<'_> {
    fn write(&self, def: &mut CardDefinition) {
        let of = self.of;
        if of.loses_abilities {
            def.keywords.clear();
            def.static_abilities.clear();
            def.triggered_abilities.clear();
            def.activated_abilities.clear();
            def.loyalty_abilities.clear();
            def.dynamic_pt = None;
        }
        if of.loses_double_team {
            def.triggered_abilities.retain(|t| t.effect != Effect::DoubleTeam);
        }
        if let Some(kind) = &of.loses_trigger
            && let Some(i) = def
                .triggered_abilities
                .iter()
                .rposition(|t| t.event.kind == *kind && t.event.scope == crate::effect::EventScope::SelfSource)
        {
            def.triggered_abilities.remove(i);
        }
        if let Some(p) = self.base_power {
            def.power = p;
        }
        if let Some(cost) = &of.castable_for {
            def.alternative_cost =
                Some(crate::card::AlternativeCost { mana_cost: cost.clone(), ..Default::default() });
        }
        if let Some((p, t)) = self.base_pt {
            (def.power, def.toughness) = (p, t);
            def.dynamic_pt = None;
        }
        let mut riders: Vec<(&'static str, StaticEffect)> = Vec::new();
        if let Some((power, toughness)) = self.pump {
            // A characteristic-defining P/T is set over the definition's.
            if def.dynamic_pt.is_some() {
                riders.push((
                    "Perpetual power and toughness change.",
                    StaticEffect::PumpSelfIf { condition: Predicate::True, power, toughness, keywords: vec![] },
                ));
            } else {
                def.power += power;
                def.toughness += toughness;
            }
        }
        if self.cost_less > 0 {
            riders.push((
                "This spell costs less to cast.",
                StaticEffect::SelfCostReducedByValue { amount: Value::Const(self.cost_less) },
            ));
        } else if self.cost_less < 0 {
            riders.push((
                "This spell costs more to cast.",
                StaticEffect::SelfCostIncreasedIf {
                    condition: Predicate::True,
                    amount: self.cost_less.unsigned_abs(),
                },
            ));
        }
        def.static_abilities
            .extend(riders.into_iter().map(|(description, effect)| StaticAbility { description, effect }));
        def.intensity += self.intensify;
        for k in &of.keywords {
            if !def.keywords.contains(k) {
                def.keywords.push(k.clone());
            }
        }
        for t in &of.creature_types {
            if !def.subtypes.creature_types.contains(t) {
                def.subtypes.creature_types.push(*t);
            }
        }
        for t in &of.card_types {
            if !def.card_types.contains(t) {
                def.card_types.push(t.clone());
            }
        }
        for t in &of.artifact_subtypes {
            if !def.subtypes.artifact_subtypes.contains(t) {
                def.subtypes.artifact_subtypes.push(*t);
            }
        }
        if let Some(colors) = &of.colors {
            def.color_override = Some(colors.clone());
        }
        def.triggered_abilities.extend(of.triggered.iter().cloned());
        def.activated_abilities.extend(of.activated.iter().cloned());
        def.static_abilities.extend(of.statics.iter().cloned());
    }

    /// `def` with the change in it, and what it was under the first one.
    fn over(&self, def: &Arc<CardDefinition>) -> Arc<CardDefinition> {
        let mut new = (**def).clone();
        self.write(&mut new);
        if let Some(back) = new.back_face.as_deref_mut()
            && back.is_creature()
        {
            self.write(back);
        }
        if new.unmodified.is_none() {
            new.unmodified = Some(def.copiable());
        }
        Arc::new(new)
    }

    /// Into the card, and into every definition it can turn back into.
    fn apply(&self, c: &mut CardData) {
        let under = c.pre_grant_definition.as_ref().map(|d| self.over(d));
        let def = self.over(&c.definition);
        c.set_definition(def);
        if under.is_some() {
            c.pre_grant_definition = under;
        }
        if let Some(d) = c.front_face.as_ref().map(|d| self.over(d)) {
            c.front_face = Some(d);
        }
        if let Some(d) = c.face_up_def.as_ref().map(|d| self.over(d)) {
            c.face_up_def = Some(d);
        }
    }
}

impl GameState {
    /// CR 701.52 — `count` random `filter` cards of `who`'s library, not
    /// revealed and with no shuffle.
    pub(crate) fn seek(
        &mut self,
        who: &PlayerRef,
        filter: &SelectionRequirement,
        count: &Value,
        to: &ZoneDest,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
    ) {
        let Some(p) = self.resolve_player(who, ctx) else { return };
        let n = self.evaluate_value(count, ctx).max(0) as usize;
        let filter = filter.resolve_x(ctx.x_value).resolve_converge(ctx.converged_value);
        let mut sought = 0;
        for _ in 0..n {
            let ids: Vec<CardId> = self.players[p]
                .library
                .iter()
                .filter(|c| self.evaluate_requirement_on_card(&filter, c, p))
                .map(|c| c.id)
                .collect();
            let Some(&pick) = ids.choose(&mut self.rng.draw()) else { break };
            let Some(mut card) = Self::take_card(&mut self.players[p].library, pick) else { break };
            if matches!(to, ZoneDest::ExileWithSourceStamp) {
                card.exiled_with = ctx.source;
            }
            self.place_card_in_dest(card, p, to, events);
            self.scratch.last_moved_cards.push(pick);
            sought += 1;
        }
        if sought > 0 {
            events.push(GameEvent::Sought { player: p, count: sought });
        }
    }

    /// `Effect::SeekByCardType`.
    pub(crate) fn seek_by_card_type(
        &mut self,
        with: &Selector,
        count: &Value,
        shares: bool,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
    ) {
        let Some(&id) = self.selected_cards(with, ctx).first() else { return };
        let Some(c) = self.find_card_anywhere(id) else { return };
        let (owner, types) = (c.owner, c.definition.card_types.clone());
        let any = types.into_iter().map(SelectionRequirement::HasCardType).reduce(|a, b| a.or(b));
        let Some(any) = any else { return };
        let filter = if shares { any } else { any.negate() };
        let who = PlayerRef::Seat(owner);
        self.seek(&who, &filter, count, &ZoneDest::Hand(who.clone()), ctx, events);
    }

    /// `Effect::Conjure`. A random spellbook draw is made first and the choice
    /// asked over what was drawn, so a parked ask comes back to the same cards.
    pub(crate) fn conjure(
        &mut self,
        c: &Conjure,
        effect: &Effect,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
    ) -> Result<(), GameError> {
        let seats = self.resolve_players(&c.who, ctx);
        let n = self.evaluate_value(&c.count, ctx).max(0) as usize;
        if n == 0 || seats.is_empty() {
            return Ok(());
        }
        if let Conjured::Draft(book) = &c.what {
            if n > 1 {
                let one = Effect::Conjure(Box::new(Conjure { count: Value::ONE, ..c.clone() }));
                return self.run_effect(&Effect::Seq(vec![one; n]), ctx, events);
            }
            {
                let mut three = book.clone();
                three.shuffle(&mut self.rng.draw());
                three.truncate(3);
                let one = Conjure { what: Conjured::ChosenFrom(three), count: Value::ONE, ..c.clone() };
                self.run_effect(&Effect::Conjure(Box::new(one)), ctx, events)?;
            }
            return Ok(());
        }
        let named = |n: &String| crate::card_registry::lookup_arc_by_name(n);
        let mut made: Vec<(usize, Arc<CardDefinition>)> = Vec::new();
        let mut cursor = 0;
        for &p in &seats {
            for _ in 0..n {
                match &c.what {
                    Conjured::Named(names) => made.extend(names.iter().filter_map(named).map(|d| (p, d))),
                    Conjured::RandomFrom(names) => {
                        let pick = names.choose(&mut self.rng.draw()).cloned();
                        made.extend(pick.as_ref().and_then(named).map(|d| (p, d)));
                    }
                    Conjured::ChosenFrom(names) => {
                        // The dearest first: a first-option decider takes it.
                        let mut defs: Vec<_> = names.iter().filter_map(named).collect();
                        defs.sort_by_key(|d| std::cmp::Reverse(d.cost.cmc()));
                        if defs.is_empty() {
                            continue;
                        }
                        let ballot = defs.iter().map(|d| d.name.to_string()).collect();
                        let source = ctx.source.unwrap_or(CardId(0));
                        let Some(i) = self.ask_seat_option(
                            &mut cursor,
                            p,
                            "Conjure which card?".to_string(),
                            source,
                            ballot,
                            effect,
                        ) else {
                            return Ok(());
                        };
                        made.extend(defs.get(i).map(|d| (p, d.clone())));
                    }
                    Conjured::RandomMatching(filter) => {
                        let filter = filter.resolve_x(ctx.x_value);
                        made.extend(self.random_card(&filter, p).map(|d| (p, d)));
                    }
                    Conjured::RandomPerManaValueUpToX(filter) => {
                        for mv in 1..=ctx.x_value {
                            let filter = filter.clone().and(SelectionRequirement::ManaValueExactly(mv));
                            made.extend(self.random_card(&filter, p).map(|d| (p, d)));
                        }
                    }
                    Conjured::DuplicateOf(what) => {
                        let of = self.selected_cards(what, ctx);
                        made.extend(of.into_iter().filter_map(|id| Some((p, self.duplicate_definition(id)?))));
                    }
                    Conjured::Draft(_) => {}
                }
            }
        }
        if cursor > 0 {
            self.clear_answer_log();
        }
        let mut tally: Vec<(usize, u32, CardId)> = Vec::new();
        // The destination's own player refs are read off the effect's context.
        for (p, def) in made {
            let to = match &c.to {
                ZoneDest::Hand(_) => ZoneDest::Hand(PlayerRef::Seat(p)),
                ZoneDest::Library { pos, .. } => ZoneDest::Library { who: PlayerRef::Seat(p), pos: *pos },
                ZoneDest::Battlefield { tapped, .. } => {
                    ZoneDest::Battlefield { controller: PlayerRef::Seat(p), tapped: *tapped }
                }
                other => other.clone(),
            };
            let id = self.next_id();
            self.conjured_cards.push(id);
            let modified = def.unmodified.is_some();
            let mut card = CardInstance::new(id, def.clone(), p);
            if modified {
                card.set_definition(def);
            }
            if matches!(to, ZoneDest::ExileWithSourceStamp) {
                card.exiled_with = ctx.source;
            }
            self.place_card_in_dest(card, p, &to, events);
            self.scratch.last_moved_cards.push(id);
            match tally.iter_mut().find(|(s, ..)| *s == p) {
                Some((_, n, _)) => *n += 1,
                None => tally.push((p, 1, id)),
            }
        }
        events.extend(tally.into_iter().map(|(player, count, card_id)| GameEvent::Conjured { player, count, card_id }));
        Ok(())
    }

    fn random_card(&self, filter: &SelectionRequirement, p: usize) -> Option<Arc<CardDefinition>> {
        let all = deck_cards();
        (0..RANDOM_CARD_TRIES).find_map(|_| {
            let def = all.choose(&mut self.rng.draw())?();
            let card = CardInstance::new(CardId(0), def, p);
            self.evaluate_requirement_on_card(filter, &card, p).then(|| card.definition.arc())
        })
    }

    /// What a duplicate of `id` is: its copiable values with the perpetual
    /// changes to the card.
    fn duplicate_definition(&self, id: CardId) -> Option<Arc<CardDefinition>> {
        let c = self
            .find_card_anywhere(id)
            .or_else(|| self.died_card_snapshots.get(&id))
            .or_else(|| self.leaves_bf_lki.get(&id))?;
        let def = c.pre_grant_definition.clone().unwrap_or_else(|| c.definition.arc());
        Some(if c.has_stickers() { def.copiable() } else { def })
    }

    pub(crate) fn selected_cards(&self, what: &Selector, ctx: &EffectContext) -> Vec<CardId> {
        self.resolve_selector(what, ctx)
            .into_iter()
            .filter_map(|e| e.as_permanent_id().or_else(|| e.as_card_id()))
            .collect()
    }

    /// `Effect::Perpetually`.
    pub(crate) fn change_perpetually(&mut self, what: &Selector, of: &Perpetual, ctx: &EffectContext) {
        let ids = self.selected_cards(what, ctx);
        let pair = |g: &Self, v: &Option<(Value, Value)>| {
            v.as_ref().map(|(p, t)| (g.evaluate_value(p, ctx), g.evaluate_value(t, ctx)))
        };
        let change = Change {
            of,
            pump: pair(self, &of.pump),
            base_pt: pair(self, &of.base_pt),
            cost_less: of.cost_less.as_ref().map_or(0, |v| self.evaluate_value(v, ctx)),
            base_power: of.base_power.as_ref().map(|v| self.evaluate_value(v, ctx)),
            intensify: of.intensify.as_ref().map_or(0, |v| self.evaluate_value(v, ctx).max(0) as u32),
        };
        for id in ids {
            self.perpetuate(id, &change);
        }
    }

    fn perpetuate(&mut self, id: CardId, change: &Change<'_>) {
        if let Some(c) = self.find_card_anywhere_mut(id) {
            change.apply(c);
        } else if let Some((p, i)) = self
            .players
            .iter()
            .enumerate()
            .find_map(|(p, pl)| pl.library.iter().position(|c| c.id == id).map(|i| (p, i)))
        {
            change.apply(&mut self.players[p].library[i]);
        } else if let Some(def) = self.resolving_spell(id).map(|s| change.over(&s.definition))
            && let Some(snap) = self.scratch.resolving_spell_snapshot.as_mut()
        {
            // Written onto the card once it has resolved.
            Arc::make_mut(snap).definition = def;
        }
        // What it is a temporary copy over changes too: the card is what lasts.
        if self.temporary_copies.iter().any(|tc| tc.card == id) {
            for tc in self.temporary_copies.iter_mut().filter(|tc| tc.card == id) {
                if let Some(d) = tc.original.as_ref().map(|d| change.over(d)) {
                    tc.original = Some(d);
                }
            }
        }
    }

    /// What `id` has intensified to, last known if it is gone.
    pub(crate) fn intensity_of(&self, id: CardId) -> u32 {
        self.find_card_anywhere(id)
            .map(|c| c.definition.intensity)
            .or_else(|| self.resolving_spell_def(id).map(|d| d.intensity))
            .or_else(|| self.died_card_snapshots.get(&id).map(|c| c.definition.intensity))
            .unwrap_or(0)
    }

    /// Every card `seat` owns, tokens and the spell now resolving aside.
    pub(crate) fn cards_owned_by(&self, seat: usize) -> Vec<&CardInstance> {
        let stack = self.stack.iter().filter_map(|si| match si {
            crate::game::types::StackItem::Spell { card, .. } => Some(&**card),
            _ => None,
        });
        let own = &self.players[seat];
        self.battlefield
            .iter()
            .chain(self.exile.iter())
            .chain(stack)
            .filter(|c| c.owner == seat && !c.is_token)
            .chain(own.hand.iter())
            .chain(own.library.iter())
            .chain(own.graveyard.iter())
            .chain(own.command.iter())
            .collect()
    }

    /// The resolving spell, when it is the source's own card and a `filter` one.
    pub(crate) fn resolving_spell_matching(&self, filter: &SelectionRequirement, ctx: &EffectContext) -> Option<CardId> {
        let id = ctx.source?;
        let card = CardInstance::new(id, self.resolving_spell(id)?.definition.clone(), ctx.controller);
        self.evaluate_requirement_on_card(filter, &card, ctx.controller).then_some(id)
    }

    /// `Effect::GetBoon`: an emblem whose trigger spends one of its uses.
    pub(crate) fn get_boon(&mut self, uses: u32, trigger: &crate::effect::TriggeredAbility, ctx: &EffectContext) {
        let id = self.next_id().0;
        let name = ctx.source_name.map_or_else(String::new, |n| n.to_string());
        let mut trigger = trigger.clone();
        trigger.effect = Effect::If {
            cond: Predicate::BoonReady(id),
            then: Box::new(Effect::Seq(vec![Effect::SpendBoon { id }, trigger.effect])),
            else_: Box::new(Effect::Noop),
        };
        self.players[ctx.controller].emblems.push(crate::player::Emblem {
            name,
            triggered: vec![trigger],
            statics: Vec::new(),
            this_turn: false,
            until_your_next_turn: false,
            source: None,
            boon: Some((id, uses)),
        });
    }

    pub(crate) fn spend_boon(&mut self, id: u32) {
        for p in 0..self.players.len() {
            if self.players[p].emblems.iter().any(|e| e.boon.is_some_and(|(b, _)| b == id)) {
                let emblems = &mut self.players[p].emblems;
                for e in emblems.iter_mut() {
                    if let Some((b, n)) = e.boon.as_mut()
                        && *b == id
                    {
                        *n = n.saturating_sub(1);
                    }
                }
                emblems.retain(|e| e.boon.is_none_or(|(b, n)| b != id || n > 0));
            }
        }
    }

    /// `Effect::SpellEntersWithKeywordCounter`: the static goes where a granted
    /// trigger does, on the spell and the permanent it becomes.
    pub(crate) fn spell_enters_with_keyword_counter(
        &mut self,
        what: &Selector,
        keyword: &crate::card::Keyword,
        ctx: &EffectContext,
    ) {
        let effect = StaticEffect::SelfEntersWithKeywordCounter { keyword: keyword.clone(), if_cast_from_hand: false };
        let rider = StaticAbility { description: "Enters with an additional keyword counter.", effect };
        for id in self.selected_cards(what, ctx) {
            for si in self.stack.iter_mut() {
                if let crate::game::types::StackItem::Spell { card, .. } = si
                    && card.id == id
                {
                    card.bake_grant().static_abilities.push(rider.clone());
                }
            }
        }
    }

    /// Whether `id` was conjured, so is from no player's starting deck.
    pub fn is_conjured(&self, id: CardId) -> bool {
        self.conjured_cards.contains(&id)
    }

    /// `Effect::DoubleTeam`.
    pub(crate) fn double_team(&mut self, ctx: &EffectContext, events: &mut Vec<GameEvent>) {
        let Some(id) = ctx.source else { return };
        let Some(c) = self.battlefield_find(id) else { return };
        if c.is_token {
            return;
        }
        let Some(def) = self.duplicate_definition(id) else { return };
        let of = Perpetual { loses_double_team: true, ..Default::default() };
        let change = Change { of: &of, pump: None, base_pt: None, cost_less: 0, intensify: 0, base_power: None };
        let p = ctx.controller;
        let new = self.next_id();
        self.conjured_cards.push(new);
        let mut card = CardInstance::new(new, def.clone(), p);
        card.set_definition(def);
        change.apply(&mut card);
        self.place_card_in_dest(card, p, &ZoneDest::Hand(PlayerRef::Seat(p)), events);
        self.perpetuate(id, &change);
        self.scratch.last_moved_cards.push(new);
        events.push(GameEvent::Conjured { player: p, count: 1, card_id: new });
    }
}
