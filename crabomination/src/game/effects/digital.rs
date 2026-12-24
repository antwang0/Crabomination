//! Magic: The Gathering Arena's digital-only verbs: seek (CR 701.52 in print),
//! conjure, spellbooks, double team, and "perpetually". A perpetual change is
//! written into the card's definition, so it follows the card through every
//! zone; the definition underneath is what a copy reads (`copiable`).

use std::sync::{Arc, OnceLock};

use rand::seq::{IndexedRandom, SliceRandom};

use crate::card::{CardData, CardDefinition, CardId, CardInstance, CardType, CreatureType, SelectionRequirement, StaticAbility};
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
                playable && !d.ante_only && !d.specialized && d.attraction_lights.is_empty() && (d.is_land() || !d.cost.symbols.is_empty())
            })
            .collect()
    })
}

/// What a value fixed by [`GameState::fixed_change`] is.
fn fixed(v: &Value) -> i32 {
    if let Value::Const(n) = v { *n } else { 0 }
}

/// Write `of`, its values fixed, into `def`.
fn write_change(of: &Perpetual, def: &mut CardDefinition) {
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
    if let Some(cost) = &of.mana_cost {
        def.cost = cost.clone();
    }
    if let Some(more) = &of.incorporate {
        def.cost = def.cost.plus(more);
    }
    // Read off the mana cost as it now is.
    let own_cost = if of.blitz_for_own_cost {
        Some(crate::effect::shortcut::blitz(def.cost.clone()))
    } else if of.castable_for_mana_value {
        let mana_cost = crate::mana::ManaCost::new(vec![crate::mana::generic(def.cost.cmc())]);
        Some(crate::card::AlternativeCost { mana_cost, ..Default::default() })
    } else if let Some(cost) = &of.castable_for {
        Some(crate::card::AlternativeCost { mana_cost: cost.clone(), ..Default::default() })
    } else {
        of.evoke_exiling.map(|c| crate::card::AlternativeCost {
            exile_filter: Some(SelectionRequirement::HasColor(c)),
            evoke_sacrifice: true,
            ..Default::default()
        })
    };
    if own_cost.is_some() {
        def.alternative_cost = own_cost;
    }
    if let Some(p) = &of.base_power {
        def.power = fixed(p);
    }
    if let Some((p, t)) = &of.base_pt {
        (def.power, def.toughness) = (fixed(p), fixed(t));
        def.dynamic_pt = None;
    }
    let mut riders: Vec<(&'static str, StaticEffect)> = Vec::new();
    if let Some((p, t)) = &of.pump {
        let (power, toughness) = (fixed(p), fixed(t));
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
    let cost_less = of.cost_less.as_ref().map_or(0, fixed);
    if cost_less > 0 {
        riders.push((
            "This spell costs less to cast.",
            StaticEffect::SelfCostReducedByValue { amount: Value::Const(cost_less) },
        ));
    } else if cost_less < 0 {
        riders.push((
            "This spell costs more to cast.",
            StaticEffect::SelfCostIncreasedIf { condition: Predicate::True, amount: cost_less.unsigned_abs() },
        ));
    }
    def.static_abilities
        .extend(riders.into_iter().map(|(description, effect)| StaticAbility { description, effect }));
    def.intensity += of.intensify.as_ref().map_or(0, |v| fixed(v).max(0) as u32);
    for a in &mut def.loyalty_abilities {
        a.loyalty_cost += of.loyalty_shift;
    }
    if !of.only_card_types.is_empty() {
        def.card_types = of.only_card_types.clone();
        // CR 205.1a — the subtypes of the types it lost go with them.
        let t = &mut def.subtypes;
        if !of.only_card_types.contains(&CardType::Creature) {
            t.creature_types.clear();
        }
        if !of.only_card_types.contains(&CardType::Artifact) {
            t.artifact_subtypes.clear();
        }
    }
    fn add<T: Clone + PartialEq>(to: &mut Vec<T>, new: &[T]) {
        for x in new {
            if !to.contains(x) {
                to.push(x.clone());
            }
        }
    }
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
    add(&mut def.card_types, &of.card_types);
    add(&mut def.supertypes, &of.supertypes);
    add(&mut def.subtypes.artifact_subtypes, &of.artifact_subtypes);
    for t in &of.land_types {
        if !def.subtypes.land_types.contains(t) {
            def.subtypes.land_types.push(*t);
        }
    }
    if let Some(colors) = &of.colors {
        def.color_override = Some(colors.clone());
    }
    if !of.added_colors.is_empty() {
        let mut colors = def.printed_colors();
        add(&mut colors, &of.added_colors);
        def.color_override = Some(colors);
    }
    def.triggered_abilities.extend(of.triggered.iter().cloned());
    def.activated_abilities.extend(of.activated.iter().cloned());
    def.static_abilities.extend(of.statics.iter().cloned());
}

/// `def` with `of` in it, and what it was under the first change.
fn changed_over(of: &Perpetual, def: &Arc<CardDefinition>) -> Arc<CardDefinition> {
    let mut new = (**def).clone();
    write_change(of, &mut new);
    if let Some(back) = new.back_face.as_deref_mut()
        && back.is_creature()
    {
        write_change(of, back);
    }
    if new.unmodified.is_none() {
        new.unmodified = Some(def.copiable());
    }
    new.perpetual_changes.push(of.clone());
    Arc::new(new)
}

/// `of` into the card, and into every definition it can turn back into.
fn apply_change(of: &Perpetual, c: &mut CardData) {
    let under = c.pre_grant_definition.as_ref().map(|d| changed_over(of, d));
    let def = changed_over(of, &c.definition);
    c.set_definition(def);
    if under.is_some() {
        c.pre_grant_definition = under;
    }
    if let Some(d) = c.front_face.as_ref().map(|d| changed_over(of, d)) {
        c.front_face = Some(d);
    }
    if let Some(d) = c.face_up_def.as_ref().map(|d| changed_over(of, d)) {
        c.face_up_def = Some(d);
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
        // "A card of the chosen type": the source's own choice, which the
        // off-battlefield filter reads off the resolution.
        let chosen = match self.chosen_creature_type_scratch {
            None => ctx.source.and_then(|id| self.battlefield_find(id)).and_then(|c| c.chosen_creature_type),
            Some(_) => None,
        };
        if chosen.is_some() {
            self.chosen_creature_type_scratch = chosen;
        }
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
        if chosen.is_some() {
            self.chosen_creature_type_scratch = None;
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
        let change = self.fixed_change(of, ctx);
        for id in self.selected_cards(what, ctx) {
            self.perpetuate(id, &change);
        }
    }

    /// `of` with its values as they are now.
    fn fixed_change(&self, of: &Perpetual, ctx: &EffectContext) -> Perpetual {
        let mut of = of.clone();
        let fix = |v: &mut Value| *v = Value::Const(self.evaluate_value(v, ctx));
        for (p, t) in [&mut of.pump, &mut of.base_pt].into_iter().flatten() {
            fix(p);
            fix(t);
        }
        [&mut of.cost_less, &mut of.base_power, &mut of.intensify].into_iter().flatten().for_each(fix);
        of
    }

    fn perpetuate(&mut self, id: CardId, change: &Perpetual) {
        if let Some(c) = self.find_card_anywhere_mut(id) {
            apply_change(change, c);
        } else if let Some((p, i)) = self
            .players
            .iter()
            .enumerate()
            .find_map(|(p, pl)| pl.library.iter().position(|c| c.id == id).map(|i| (p, i)))
        {
            apply_change(change, &mut self.players[p].library[i]);
        } else if let Some(def) = self.resolving_spell(id).map(|s| changed_over(change, &s.definition))
            && let Some(snap) = self.scratch.resolving_spell_snapshot.as_mut()
        {
            // Written onto the card once it has resolved.
            Arc::make_mut(snap).definition = def;
        }
        // What it is a temporary copy over changes too: the card is what lasts.
        if self.temporary_copies.iter().any(|tc| tc.card == id) {
            for tc in self.temporary_copies.iter_mut().filter(|tc| tc.card == id) {
                if let Some(d) = tc.original.as_ref().map(|d| changed_over(change, d)) {
                    tc.original = Some(d);
                }
            }
        }
    }

    /// `Effect::Specialize`: the face takes the card's place where it lies,
    /// under what had changed the card perpetually.
    pub(crate) fn specialize(&mut self, into: &str, quiet: bool, ctx: &EffectContext, events: &mut Vec<GameEvent>) {
        let Some(id) = ctx.source else { return };
        let Some(mut face) = crate::card_registry::lookup_arc_by_name(into) else { return };
        let on_battlefield = self.battlefield_find(id).is_some();
        let from_graveyard = self.players.iter().any(|p| p.graveyard.iter().any(|c| c.id == id));
        if !on_battlefield && !from_graveyard {
            return;
        }
        let Some(c) = self.find_card_anywhere_mut(id) else { return };
        for change in &c.definition.arc().perpetual_changes {
            face = changed_over(change, &face);
        }
        // An ability it had gained is an effect on the object, and stays.
        if let Some(under) = c.pre_grant_definition.take() {
            let had = c.definition.arc();
            fn gained<T: Clone>(now: &[T], under: &[T]) -> Vec<T> {
                now.get(under.len()..).unwrap_or_default().to_vec()
            }
            let triggered = gained(&had.triggered_abilities, &under.triggered_abilities);
            let activated = gained(&had.activated_abilities, &under.activated_abilities);
            let statics = gained(&had.static_abilities, &under.static_abilities);
            c.set_definition(face);
            let def = c.bake_grant();
            def.triggered_abilities.extend(triggered);
            def.activated_abilities.extend(activated);
            def.static_abilities.extend(statics);
        } else {
            c.set_definition(face);
        }
        let controller = if on_battlefield { c.controller } else { c.owner };
        if !quiet {
            events.push(GameEvent::Specialized { card_id: id, controller, from_graveyard });
        }
    }

    /// `Effect::Heist`: the three are drawn here and the pick asked over them,
    /// so a parked ask comes back to the same cards.
    pub(crate) fn heist(
        &mut self,
        who: &PlayerRef,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
    ) -> Result<(), GameError> {
        let Some(p) = self.resolve_player(who, ctx) else { return Ok(()) };
        let nonland: Vec<CardId> =
            self.players[p].library.iter().filter(|c| !c.definition.is_land()).map(|c| c.id).collect();
        let three: Vec<CardId> = nonland.sample(&mut self.rng.draw(), 3).copied().collect();
        if three.is_empty() {
            return Ok(());
        }
        let pick = crate::effect::shortcut::choose_one_then(
            Selector::ExactObjects(three),
            PlayerRef::You,
            Effect::HeistTake { what: crate::effect::shortcut::chosen_one() },
        );
        self.run_effect(&pick, ctx, events)
    }

    /// Exile what was picked face down, castable while it stays there.
    pub(crate) fn heist_take(&mut self, what: &Selector, ctx: &EffectContext, events: &mut Vec<GameEvent>) {
        for id in self.selected_cards(what, ctx) {
            let Some(lib) = self.players.iter().position(|p| p.library.iter().any(|c| c.id == id)) else { continue };
            self.exile_face_down_granting(
                id,
                lib,
                ctx.controller,
                crate::effect::ExiledPlaySpend::AnyType,
                true,
                crate::card::MayPlayDuration::WhileExiled,
                ctx,
                events,
            );
        }
    }

    /// The creature type the most creature cards in `seat`'s library have; the
    /// first in the library on a tie.
    pub(crate) fn most_prevalent_type(&self, seat: usize) -> Option<CreatureType> {
        let mut tally: Vec<(CreatureType, u32)> = Vec::new();
        for c in self.players[seat].library.iter().filter(|c| c.definition.is_creature()) {
            for &t in &c.definition.subtypes.creature_types {
                match tally.iter_mut().find(|(k, _)| *k == t) {
                    Some((_, n)) => *n += 1,
                    None => tally.push((t, 1)),
                }
            }
        }
        let most = tally.iter().map(|(_, n)| *n).max()?;
        tally.into_iter().find(|(_, n)| *n == most).map(|(t, _)| t)
    }

    /// `Effect::NotePrevalentTypes`.
    pub(crate) fn note_prevalent_types(&mut self, who: &PlayerRef, protect: bool, ctx: &EffectContext) {
        let types: Vec<CreatureType> =
            self.resolve_players(who, ctx).into_iter().filter_map(|p| self.most_prevalent_type(p)).collect();
        let Some(c) = ctx.source.and_then(|id| self.find_card_anywhere_mut(id)) else { return };
        if let Some(&t) = types.first() {
            c.chosen_creature_type = Some(t);
        }
        if protect {
            let guards = types.iter().map(|&t| StaticAbility {
                description: "Protection from a noted creature type.",
                effect: StaticEffect::SelfHasKeywordWhilePredicate {
                    keyword: crate::card::Keyword::ProtectionFromCreatureType(t),
                    condition: Predicate::True,
                },
            });
            let guards: Vec<_> = guards.collect();
            c.bake_grant().static_abilities.extend(guards);
        }
    }

    /// `Effect::SeekAmongTop`.
    pub(crate) fn seek_among_top(
        &mut self,
        filter: &SelectionRequirement,
        count: &Value,
        depth: usize,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
    ) {
        let p = ctx.controller;
        let n = self.evaluate_value(count, ctx).max(0) as usize;
        let ids: Vec<CardId> = self.players[p]
            .library
            .iter()
            .take(depth)
            .filter(|c| self.evaluate_requirement_on_card(filter, c, p))
            .map(|c| c.id)
            .collect();
        let picks: Vec<CardId> = ids.sample(&mut self.rng.draw(), n).copied().collect();
        for &id in &picks {
            if let Some(card) = Self::take_card(&mut self.players[p].library, id) {
                self.place_card_in_dest(card, p, &ZoneDest::Hand(PlayerRef::Seat(p)), events);
                self.scratch.last_moved_cards.push(id);
            }
        }
        if !picks.is_empty() {
            events.push(GameEvent::Sought { player: p, count: picks.len() as u32 });
        }
        self.shuffle_library(p, events);
    }

    /// Whether `card`, cast by `caster`, is from outside their starting deck.
    pub(crate) fn is_from_outside_deck(&self, card: &CardInstance, caster: usize) -> bool {
        card.owner != caster || self.is_conjured(card.id)
    }

    /// `Effect::GetBoonNoting`: the noted number is the trigger's X.
    pub(crate) fn get_boon_noting(
        &mut self,
        noted: &Value,
        trigger: &crate::effect::TriggeredAbility,
        ctx: &EffectContext,
    ) {
        let x = Value::Const(self.evaluate_value(noted, ctx));
        let mut trigger = trigger.clone();
        trigger.effect = Effect::WithX { x, body: Box::new(trigger.effect) };
        self.get_boon(1, &trigger, ctx);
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
        let p = ctx.controller;
        let new = self.next_id();
        self.conjured_cards.push(new);
        let mut card = CardInstance::new(new, def.clone(), p);
        card.set_definition(def);
        apply_change(&of, &mut card);
        self.place_card_in_dest(card, p, &ZoneDest::Hand(PlayerRef::Seat(p)), events);
        self.perpetuate(id, &of);
        self.scratch.last_moved_cards.push(new);
        events.push(GameEvent::Conjured { player: p, count: 1, card_id: new });
    }
}
