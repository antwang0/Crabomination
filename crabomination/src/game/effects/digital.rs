//! Magic: The Gathering Arena's digital-only verbs: seek (CR 701.52 in print),
//! conjure, spellbooks, double team, and "perpetually". A perpetual change is
//! written into the card's definition, so it follows the card through every
//! zone; the definition underneath is what a copy reads (`copiable`).

use std::sync::{Arc, OnceLock};

use rand::seq::{IndexedRandom, SliceRandom};

use crate::card::{CardData, CardDefinition, CardId, CardInstance, CardType, CreatureType, Keyword, SelectionRequirement, StaticAbility};
use crate::cube::CardFactory;
use crate::effect::{
    Conjure, Conjured, Effect, Perpetual, PlayerRef, Predicate, Selector, StaticEffect, Value, ZoneDest,
};
use crate::game::effects::EffectContext;
use crate::game::{GameError, GameEvent, GameState};

/// Draws allowed before "a random [filter] card" is given up on.
const RANDOM_CARD_TRIES: usize = 3000;

/// So few cards are looked through for one that fits, rather than drawn from.
const FEW_CARDS: usize = 500;

/// Every catalog card that could be in a deck.
struct DeckCards {
    all: Vec<CardFactory>,
    /// By mana value, with which of them are creatures and what they are called.
    of_value: Vec<Vec<(CardFactory, bool, &'static str)>>,
}

impl DeckCards {
    fn of_value(&self, value: u32) -> &[(CardFactory, bool, &'static str)] {
        self.of_value.get(value as usize).map_or(&[], Vec::as_slice)
    }
}

/// Whether there is a creature card of that mana value among `cards`.
pub(crate) fn has_creature_of(value: u32, cards: crate::momir::RandomCards) -> bool {
    deck_cards().of_value(value).iter().any(|(_, creature, name)| *creature && cards.has(name))
}

/// The mana value that a card has to have for `filter`.
fn exact_value(filter: &SelectionRequirement) -> Option<u32> {
    match filter {
        SelectionRequirement::ManaValueExactly(value) => Some(*value),
        SelectionRequirement::And(a, b) => exact_value(a).or_else(|| exact_value(b)),
        _ => None,
    }
}

fn deck_cards() -> &'static DeckCards {
    static CARDS: OnceLock<DeckCards> = OnceLock::new();
    CARDS.get_or_init(|| {
        use CardType as T;
        let mut of_value: Vec<Vec<_>> = Vec::new();
        let all = crate::card_registry::all_known_factories()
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
                let fits = playable
                    && !crate::catalog::sets::all_factories::is_playtest(d.name)
                    && !d.ante_only && !d.specialized && d.attraction_lights.is_empty() && (d.is_land() || !d.cost.symbols.is_empty());
                if fits {
                    let value = d.cost.cmc() as usize;
                    if of_value.len() <= value {
                        of_value.resize_with(value + 1, Vec::new);
                    }
                    of_value[value].push((*f, d.is_creature(), d.name));
                }
                fits
            })
            .collect();
        DeckCards { all, of_value }
    })
}

/// `filter` as a list of card names, when that is all it is.
fn listed_names<'a>(filter: &'a SelectionRequirement, names: &mut Vec<&'a str>) -> bool {
    match filter {
        SelectionRequirement::HasName(n) => {
            names.push(n);
            true
        }
        SelectionRequirement::Or(a, b) => listed_names(a, names) && listed_names(b, names),
        _ => false,
    }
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
        // A second equip ability: the cheaper one is the one paid.
        if let Keyword::Equip(cost) = k
            && let Some(i) = def.keywords.iter().position(|k| matches!(k, Keyword::Equip(_)))
        {
            if matches!(&def.keywords[i], Keyword::Equip(old) if old.cmc() > cost.cmc() || def.equip_life_cost > 0) {
                def.keywords[i] = k.clone();
                def.equip_life_cost = 0;
            }
            continue;
        }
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
    def.dies_to_exile |= of.dies_to_exile;
    if let Some((kind, n)) = of.enters_with {
        let amount = Value::Const(n as i32);
        match &mut def.enters_with_counters {
            spec @ None => *spec = Some((kind, amount)),
            Some((k, v)) if *k == kind => *v = Value::Sum(vec![v.clone(), amount]),
            Some(_) => {
                let more = Effect::AddCounter { what: Selector::This, kind, amount };
                def.as_enters_effect = Some(match def.as_enters_effect.take() {
                    Some(e) => Effect::Seq(vec![e, more]),
                    None => more,
                });
            }
        }
    }
    if of.unearth_for_own_cost {
        def.activated_abilities.push(crate::effect::shortcut::unearth(def.cost.clone()));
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
            events.push(GameEvent::Acted { act: crate::effect::KeywordAct::SoughtCard, player: p, card_id: pick });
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
        // One choice, then a duplicate for each.
        if let Conjured::FromOutsideTheGame(filter) = &c.what {
            let Some(&p) = seats.first() else { return Ok(()) };
            let mut own: Vec<_> = self.players[p]
                .sideboard
                .iter()
                .filter(|c| self.evaluate_requirement_on_card(filter, c, p))
                .map(|c| (std::cmp::Reverse(c.definition.cost.cmc()), c.definition.name.to_string()))
                .collect();
            own.sort();
            own.dedup();
            let ballot: Vec<String> = own.into_iter().map(|(_, n)| n).collect();
            if ballot.is_empty() {
                return Ok(());
            }
            let (mut cursor, source) = (0, ctx.source.unwrap_or(CardId(0)));
            let Some(i) = self.ask_seat_option(&mut cursor, p, "Choose a card".into(), source, ballot.clone(), effect) else {
                return Ok(());
            };
            self.clear_answer_log();
            let what = Conjured::Named(vec![ballot[i].clone()]);
            return self.run_effect(&Effect::Conjure(Box::new(Conjure { what, ..c.clone() })), ctx, events);
        }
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
                    Conjured::RandomFromMatching(names, filter) => {
                        let filter = filter.resolve_x(ctx.x_value);
                        let fits: Vec<_> = names
                            .iter()
                            .filter_map(named)
                            .filter(|d| {
                                self.evaluate_requirement_on_card(&filter, &CardInstance::new(CardId(0), d.clone(), p), p)
                            })
                            .collect();
                        made.extend(fits.choose(&mut self.rng.draw()).map(|d| (p, d.clone())));
                    }
                    Conjured::Draft(_) | Conjured::FromOutsideTheGame(_) => {}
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
            // "Conjure a card named … onto the battlefield attached to …": with
            // nothing it can legally sit on, none is conjured (CR 303.4i).
            let host = if let ZoneDest::BattlefieldAttached { host } = &to {
                let onto = self.resolve_selector(host, ctx).into_iter().find_map(|e| e.as_permanent_id());
                self.exile.push(card);
                let hosts = onto.map_or_else(Vec::new, |h| self.attach_hosts_for(id, Some(h), false, p));
                card = self.exile.pop().expect("just pushed");
                let Some(host) = hosts.into_iter().next() else { continue };
                Some(host)
            } else {
                None
            };
            self.place_card_in_dest(card, p, &to, events);
            if let Some(host) = host {
                self.attach_moved_aura(id, host, events);
            }
            self.scratch.last_moved_cards.push(id);
            match tally.iter_mut().find(|(s, ..)| *s == p) {
                Some((_, n, _)) => *n += 1,
                None => tally.push((p, 1, id)),
            }
        }
        events.extend(tally.into_iter().map(|(player, count, card_id)| GameEvent::Conjured { player, count, card_id }));
        Ok(())
    }

    pub(crate) fn random_card(&self, filter: &SelectionRequirement, p: usize) -> Option<Arc<CardDefinition>> {
        // "Choose one at random" of a printed list: rejection sampling would not find it.
        let mut names = Vec::new();
        if listed_names(filter, &mut names) {
            return crate::card_registry::lookup_arc_by_name(names.choose(&mut self.rng.draw())?);
        }
        let fits = |f: &CardFactory| {
            let card = CardInstance::new(CardId(0), f(), p);
            (self.random_cards.has(card.definition.name) && self.evaluate_requirement_on_card(filter, &card, p))
                .then(|| card.definition.arc())
        };
        if let Some(value) = exact_value(filter) {
            let all = deck_cards().of_value(value);
            if all.len() <= FEW_CARDS {
                let left: Vec<_> = all.iter().filter_map(|(f, ..)| fits(f)).collect();
                return left.choose(&mut self.rng.draw()).cloned();
            }
            return (0..RANDOM_CARD_TRIES).find_map(|_| fits(&all.choose(&mut self.rng.draw())?.0));
        }
        let all = &deck_cards().all;
        (0..RANDOM_CARD_TRIES).find_map(|_| fits(all.choose(&mut self.rng.draw())?))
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
        // "Cards … that share a card type with that spell" (Absorb Energy).
        let shared;
        let what = match what {
            Selector::CardsInZone { who, zone, filter } if filter.mentions_target_card_types() => {
                let types = match ctx.targets.first() {
                    Some(crate::game::Target::Permanent(id)) => {
                        self.find_card_anywhere(*id).map(|c| c.definition.card_types.clone()).unwrap_or_default()
                    }
                    _ => Vec::new(),
                };
                shared = Selector::CardsInZone {
                    who: who.clone(),
                    zone: *zone,
                    filter: filter.resolve_target_card_types(&types),
                };
                &shared
            }
            _ => what,
        };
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
        if std::mem::take(&mut of.this_ability)
            && let Some(def) = ctx.source.and_then(|id| self.definition_of(id))
        {
            let says_so = |e: &Effect| {
                fn walk(e: &Effect) -> bool {
                    match e {
                        Effect::Perpetually { change, .. } => change.this_ability,
                        Effect::Seq(v) => v.iter().any(walk),
                        Effect::If { then, else_, .. } => walk(then) || walk(else_),
                        _ => false,
                    }
                }
                walk(e)
            };
            of.triggered.extend(def.triggered_abilities.iter().find(|t| says_so(&t.effect)).cloned());
            of.activated.extend(def.activated_abilities.iter().find(|a| says_so(&a.effect)).cloned());
        }
        of
    }

    /// `id`'s definition, wherever it is or as it last was.
    fn definition_of(&self, id: CardId) -> Option<Arc<CardDefinition>> {
        self.find_card_anywhere(id)
            .or_else(|| self.died_card_snapshots.get(&id))
            .or_else(|| self.leaves_bf_lki.get(&id))
            .map(|c| c.definition.arc())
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
        c.set_face_under_grants(face);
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
        for c in self.players[seat].library.iter().filter(|c| self.computed_is_creature(c)) {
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
                    keyword: Keyword::ProtectionFromCreatureType(t),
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

    /// `Effect::WhenWinsFight`: the check waits for state-based actions, which
    /// put the trigger on the stack after the fight's dead are gone.
    pub(crate) fn when_wins_fight(&mut self, winner: &Selector, loser: &Selector, body: &Effect, ctx: &EffectContext) {
        let (Some(&w), Some(&l)) = (self.selected_cards(winner, ctx).first(), self.selected_cards(loser, ctx).first())
        else {
            return;
        };
        let stands = |id| Predicate::EntityMatches {
            what: Selector::ExactObjects(vec![id]),
            filter: SelectionRequirement::OnBattlefield,
        };
        let won = Effect::If {
            cond: Predicate::All(vec![stands(w), Predicate::Not(Box::new(stands(l)))]),
            then: Box::new(body.clone()),
            else_: Box::new(Effect::Noop),
        };
        let subject = crate::game::effects::EntityRef::Permanent(w);
        self.push_reflexive_trigger(&won, ctx, subject, 0);
    }

    /// `Effect::ExchangeBasePowerPerpetually`.
    pub(crate) fn exchange_base_power_perpetually(&mut self, a: &Selector, b: &Selector, ctx: &EffectContext) {
        let one = |s: &Selector| {
            let id = *self.selected_cards(s, ctx).first()?;
            let base = Value::BasePowerOf(Arc::new(Selector::ExactObjects(vec![id])));
            Some((id, self.evaluate_value(&base, ctx)))
        };
        let (Some((x, px)), Some((y, py))) = (one(a), one(b)) else { return };
        if x == y {
            return;
        }
        for (id, power) in [(x, py), (y, px)] {
            self.perpetuate(id, &Perpetual { base_power: Some(Value::Const(power)), ..Default::default() });
        }
    }

    /// `Effect::GainRandomMissingColor`.
    pub(crate) fn gain_random_missing_color(
        &mut self,
        what: &Selector,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
    ) -> Result<(), GameError> {
        for id in self.selected_cards(what, ctx) {
            let Some(cp) = self.computed_permanent(id) else { continue };
            let missing: Vec<_> =
                crate::mana::Color::ALL.into_iter().filter(|c| !cp.colors.contains(*c)).collect();
            let Some(&color) = missing.choose(&mut self.rng.draw()) else { continue };
            let paint = Effect::BecomeColor {
                what: Selector::ExactObjects(vec![id]),
                colors: vec![color],
                duration: crate::effect::Duration::Permanent,
                additive: true,
            };
            self.run_effect(&paint, ctx, events)?;
        }
        Ok(())
    }

    /// The name of the first object among `ctx`'s targets, last known.
    pub(crate) fn first_target_name(&self, ctx: &EffectContext) -> Option<&'static str> {
        ctx.targets.iter().find_map(|t| match t {
            crate::game::Target::Permanent(id) => {
                self.find_card_anywhere(*id).or_else(|| self.lki_snapshot(*id)).map(|c| c.definition.name)
            }
            crate::game::Target::Player(_) => None,
        })
    }
}

impl GameState {
    /// `id` intensifies by `by`, wherever it is.
    pub(crate) fn intensify(&mut self, id: CardId, by: i32) {
        self.perpetuate(id, &Perpetual { intensify: Some(Value::Const(by)), ..Default::default() });
    }

    /// Covercast: `spell`, an instant or sorcery `seat` cast with five or more
    /// mana, intensifies their other cards that say so.
    pub(crate) fn note_covercast(&mut self, seat: usize, spell: CardId) {
        let covers = |c: &&CardInstance| {
            c.id != spell
                && c.definition
                    .static_abilities
                    .iter()
                    .any(|sa| matches!(sa.effect, crate::effect::StaticEffect::Covercast))
        };
        let on_stack = self.stack.iter().filter_map(|si| match si {
            crate::game::types::StackItem::Spell { card, caster, .. } if *caster == seat => Some(&**card),
            _ => None,
        });
        let pl = &self.players[seat];
        let ids: Vec<CardId> =
            pl.hand.iter().chain(pl.graveyard.iter()).chain(on_stack).filter(covers).map(|c| c.id).collect();
        for id in ids {
            self.intensify(id, 1);
        }
    }

    /// `GraveyardPlayRider::PerpetualRat`, on the spell just cast.
    pub(crate) fn make_perpetual_rat(&mut self, id: CardId) {
        let rat = Perpetual {
            card_types: vec![crate::card::CardType::Creature],
            creature_types: vec![CreatureType::Rat],
            base_pt: Some((Value::Const(2), Value::Const(1))),
            ..Default::default()
        };
        self.perpetuate(id, &rat);
    }

    /// `Effect::ChooseHandColorsForSource`: the color most cards in hand have
    /// first; a "{T}: Add" ability for each one chosen.
    pub(crate) fn choose_hand_colors_for_source(&mut self, max: u8, effect: &Effect, ctx: &EffectContext) {
        let Some(id) = ctx.source else { return };
        let p = ctx.controller;
        let mut have: Vec<(usize, crate::mana::Color)> = crate::mana::Color::ALL
            .iter()
            .map(|&c| (self.players[p].hand.iter().filter(|h| self.colors_here(h).contains(&c)).count(), c))
            .filter(|(n, _)| *n > 0)
            .collect();
        have.sort_by_key(|(n, _)| std::cmp::Reverse(*n));
        let mut cursor = 0;
        let mut picks = Vec::new();
        for _ in 0..max {
            if have.is_empty() {
                break;
            }
            let mut ballot: Vec<String> = have.iter().map(|(_, c)| format!("{c:?}")).collect();
            ballot.push("No more".into());
            let Some(i) = self.ask_seat_option(&mut cursor, p, "Choose a color".into(), id, ballot, effect) else { return };
            if i >= have.len() {
                break;
            }
            picks.push(have.remove(i).1);
        }
        if cursor > 0 {
            self.clear_answer_log();
        }
        let Some(c) = self.battlefield_find_mut(id).filter(|_| !picks.is_empty()) else { return };
        let def = c.bake_grant();
        def.activated_abilities.extend(picks.into_iter().map(|color| crate::effect::ActivatedAbility {
            tap_cost: true,
            effect: Effect::AddMana { who: PlayerRef::You, pool: crate::effect::ManaPayload::Colors(vec![color]) },
            ..Default::default()
        }));
    }

    /// `Effect::ForgePlaneswalker`. Three of each pool are drawn first and the
    /// picks asked over them, so a parked ask comes back to the same ones.
    pub(crate) fn forge_planeswalker(
        &mut self,
        from: &Selector,
        pools: &[Vec<crate::effect::LoyaltyAbility>],
        effect: &Effect,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
    ) -> Result<(), GameError> {
        use crate::card::{CardType, CounterType, Supertype};
        if pools.iter().any(|p| p.len() > 3) {
            let pools = pools.iter().map(|p| p.sample(&mut self.rng.draw(), 3).cloned().collect()).collect();
            return self.run_effect(&Effect::ForgePlaneswalker { from: from.clone(), pools }, ctx, events);
        }
        let Some(&id) = self.selected_cards(from, ctx).first() else { return Ok(()) };
        let Some(cp) = self.computed_permanent(id) else { return Ok(()) };
        let (power, colors) = (cp.power.max(0) as u32, cp.colors.to_vec());
        let Some(name) = self.battlefield_find(id).map(|c| c.definition.name) else { return Ok(()) };
        let mut cursor = 0;
        let mut loyalty_abilities = Vec::new();
        for pool in pools {
            let ballot =
                pool.iter().map(|a| format!("[{:+}]: {}", a.loyalty_cost, a.effect.effect_short_text())).collect();
            let source = ctx.source.unwrap_or(CardId(0));
            let Some(i) =
                self.ask_seat_option(&mut cursor, ctx.controller, "Draft an ability".into(), source, ballot, effect)
            else {
                return Ok(());
            };
            loyalty_abilities.extend(pool.get(i).cloned());
        }
        self.clear_answer_log();
        self.move_card_to(id, &ZoneDest::Exile, ctx, events);
        let def = CardDefinition {
            name,
            card_types: vec![CardType::Planeswalker],
            supertypes: vec![Supertype::Legendary],
            color_indicator: colors,
            loyalty_abilities,
            ..Default::default()
        };
        for walker in self.mint_tokens_scaled(Arc::new(def), ctx.controller, 1, false, events) {
            let n = self.scaled_counter_count_on(walker, CounterType::Loyalty, power);
            if let Some(c) = self.battlefield_find_mut(walker).filter(|_| n > 0) {
                c.add_counters(CounterType::Loyalty, n);
                events.push(GameEvent::CounterAdded {
                    card_id: walker, counter_type: CounterType::Loyalty, count: n, placer: self.resolution_causer,
                });
            }
        }
        Ok(())
    }
}
