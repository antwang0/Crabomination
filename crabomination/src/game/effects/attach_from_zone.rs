//! Aura and Equipment cards put onto the battlefield attached to something
//! (CR 303.4f / 301.5c): Mantle of the Ancients, Unfinished Business,
//! Retether, Liberated Livestock, Knickknack Ouphe, Songbirds' Blessing.

use crate::card::{CardId, SelectionRequirement, Zone};
use crate::effect::{Effect, PlayerRef, Selector, Value, ZoneDest};
use crate::game::effects::EffectContext;
use crate::game::types::{GameEvent, Target};
use crate::game::GameState;

impl GameState {
    /// CR 303.4f — the permanent `card` (an Aura or Equipment card not yet on
    /// the battlefield) attaches to: `host` when the effect names one and it
    /// is legal, else the legal object or player (an "enchant player" Aura)
    /// `p` — the player putting it there — chooses (headless:
    /// [`attach_hosts_for`](Self::attach_hosts_for)'s first). Inner `None`
    /// when an Aura has nothing to enchant (CR 303.4i: it stays where it is);
    /// outer `None` is a suspend. An Equipment only ever attaches to a
    /// creature.
    #[allow(clippy::too_many_arguments)]
    fn choose_attach_host(
        &mut self,
        cursor: &mut usize,
        card: CardId,
        host: Option<CardId>,
        creatures_only: bool,
        p: usize,
        effect: &Effect,
        may: bool,
    ) -> Option<Option<Target>> {
        let hosts = self.attach_hosts_for(card, host, creatures_only, p);
        let asks = self.seat_prompts(p) || !matches!(self.decider.kind(), crate::decision::DeciderKind::Auto);
        if hosts.is_empty() || !asks || (hosts.len() == 1 && !may) {
            return Some(hosts.first().cloned());
        }
        let name = self.find_card_anywhere(card).map_or(String::new(), |c| c.definition.name.to_string());
        // `may`: declining keeps the card where it is ("you may put …").
        self.ask_seat_target_maybe_logged(cursor, p, format!("Attach {name} to"), card, hosts, effect, may)
    }

    /// The legal hosts for [`choose_attach_host`](Self::choose_attach_host),
    /// the headless pick first: permanents (yours first, then the greatest
    /// power), then living players an "enchant player" Aura can enchant (CR
    /// 303.4f "the object or player"; a Curse prefers opponents, highest life).
    pub(crate) fn attach_hosts_for(&self, card: CardId, host: Option<CardId>, creatures_only: bool, p: usize) -> Vec<Target> {
        let Some(inst) = self.find_card_anywhere(card) else { return Vec::new() };
        let def = inst.definition.clone();
        let fits = |id: CardId| -> bool {
            let Some(h) = self.battlefield_find(id) else { return false };
            // CR 702.16c / 702.16d — not onto a host protected from it (the
            // SBA would shed it at once, CR 704.5m / 704.5n).
            if self.protection_bars_attaching(inst, p, id) {
                return false;
            }
            if def.is_aura() {
                if def.enchants_a_graveyard_card() || (creatures_only && !self.computed_is_creature(h)) {
                    return false;
                }
                match def.aura_enchant_filter() {
                    Some(f) => self.evaluate_requirement_static(f, &Target::Permanent(id), p, Some(card)),
                    None => self.computed_is_creature(h),
                }
            } else {
                self.computed_is_creature(h)
            }
        };
        if let Some(h) = host {
            return if fits(h) { vec![Target::Permanent(h)] } else { Vec::new() };
        }
        let mut hosts: Vec<&crate::card::CardInstance> =
            self.battlefield.iter().filter(|c| c.id != card && fits(c.id)).collect();
        // Stable over battlefield order, so ties keep the old pick (the last).
        hosts.reverse();
        hosts.sort_by_key(|c| std::cmp::Reverse((c.controller == p, self.computed_is_creature(c), c.power())));
        let mut out: Vec<Target> = hosts.into_iter().map(|c| Target::Permanent(c.id)).collect();
        if def.is_aura()
            && !creatures_only
            && let Some(f) = def.aura_enchant_filter()
        {
            let curse = def.subtypes.enchantment_subtypes.contains(&crate::card::EnchantmentSubtype::Curse);
            let mut seats: Vec<usize> = self
                .seats_in_turn_order_from(p)
                .into_iter()
                .filter(|&s| self.players[s].is_alive())
                // CR 702.16c — the SBA's Curse-shedding test (`stack.rs`).
                .filter(|&s| {
                    let pl = &self.players[s];
                    !(pl.protected_from_everything
                        || pl.protected_from_seat(p)
                        || self.colors_here(inst).iter().any(|c| pl.protection_colors_eot.contains(c)))
                })
                .filter(|&s| self.evaluate_requirement_static(f, &Target::Player(s), p, Some(card)))
                .collect();
            seats.sort_by_key(|&s| (curse == self.same_team(s, p), std::cmp::Reverse(self.players[s].life)));
            out.extend(seats.into_iter().map(Target::Player));
        }
        out
    }

    /// Aura Graft — gain control of the targeted Aura, then attach it to another permanent it
    /// can enchant, chosen by its new controller (asked before anything changes, so a re-run
    /// replays). Control goes through the CR 613.7 stack; with no other host it stays put.
    pub(crate) fn reattach_aura(&mut self, what: &Selector, steal: bool, (same_controller, lands_too): (bool, bool), ctx: &EffectContext, events: &mut Vec<GameEvent>, effect: &Effect) {
        let me = ctx.controller;
        let Some(aura) = self.resolve_selector(what, ctx).into_iter().find_map(|e| e.as_permanent_id()) else { return };
        let Some(old_host) = self.battlefield_find(aura).map(|c| c.attached_to) else { return };
        let seat_of = |h: CardId| self.battlefield_find(h).map(|c| c.controller);
        let old_seat = old_host.and_then(seat_of);
        let kinds = |h: CardId| self.battlefield_find(h).map_or((false, false), |c| (self.computed_is_creature(c), lands_too && self.is_land_now(c)));
        let was = old_host.map_or((true, false), kinds);
        // "To another permanent of that type."
        let same_kind = |h: CardId| {
            let is = kinds(h);
            (is.0 && was.0) || (is.1 && was.1)
        };
        // CR 303.4d — whose Aura it is decides what it can enchant.
        let mine = if steal { me } else { self.battlefield_find(aura).map_or(me, |c| c.controller) };
        let hosts: Vec<Target> = self
            .attach_hosts_for(aura, None, false, mine)
            .into_iter()
            .filter(|t| matches!(t, Target::Permanent(h) if Some(*h) != old_host
                && if same_controller { seat_of(*h) == old_seat } else { steal || same_kind(*h) }))
            .collect();
        let asks = self.seat_prompts(me) || !matches!(self.decider.kind(), crate::decision::DeciderKind::Auto);
        let host = if asks && hosts.len() > 1 {
            let mut cursor = 0;
            match self.ask_seat_target_logged(&mut cursor, me, "Attach the Aura to".into(), aura, hosts, effect) {
                None => return,
                Some(t) => Some(t),
            }
        } else {
            hosts.into_iter().next()
        };
        self.clear_answer_log();
        if steal {
            self.layer_control(aura, me, None);
        }
        if let Some(h) = host {
            self.attach_moved_aura(aura, h, events);
        }
        self.check_state_based_actions_mid_resolution(events);
    }

    /// CR 303.4f — an Aura token minted unattached (a token copy of an Aura:
    /// Ondu Spiritdancer), or a permanent that entered as a copy of one, enters attached to something it can enchant, the
    /// headless pick of [`attach_hosts_for`](Self::attach_hosts_for); a Role
    /// prefers a host without one of `p`'s Roles (CR 704.5z would bin the
    /// older). With no host the orphan sweep bins it (CR 303.4g).
    pub(crate) fn attach_entering_aura_token(&mut self, token: CardId, p: usize, events: &mut Vec<GameEvent>) {
        use crate::card::EnchantmentSubtype;
        let is_role = |c: &crate::card::CardInstance| c.definition.subtypes.enchantment_subtypes.contains(&EnchantmentSubtype::Role);
        let Some(t) = self.battlefield_find(token) else { return };
        if !t.definition.is_aura() || t.attached_to.is_some() || t.attached_to_player.is_some() {
            return;
        }
        let role = is_role(t);
        let hosts = self.attach_hosts_for(token, None, false, p);
        let ids: Vec<CardId> = hosts
            .iter()
            .filter_map(|h| if let Target::Permanent(id) = h { Some(*id) } else { None })
            .collect();
        let asked = (ids.len() == hosts.len())
            .then(|| self.person_picks(p, Some(token), "Enters attached to what?", &ids, (1, 1), crate::decision::PickValue::Gain))
            .flatten();
        let wears_role = |h: &Target| {
            let &Target::Permanent(h) = h else { return false };
            self.battlefield.iter().any(|a| a.id != token && a.attached_to == Some(h) && a.controller == p && is_role(a))
        };
        let pick = if let Some(&id) = asked.as_ref().and_then(|v| v.first()) {
            Some(Target::Permanent(id))
        } else if role { hosts.iter().find(|h| !wears_role(h)).or(hosts.first()).cloned() } else { hosts.first().cloned() };
        if let Some(h) = pick {
            self.attach_moved_aura(token, h, events);
        }
    }

    /// Move `card` onto the battlefield under `p` attached to `host`.
    fn put_attached(&mut self, card: CardId, host: Target, ctx: &EffectContext, events: &mut Vec<GameEvent>) {
        self.move_card_to(card, &ZoneDest::Battlefield { controller: PlayerRef::You, tapped: false }, ctx, events);
        self.attach_moved_aura(card, host, events);
    }

    /// CR 303.4f — an Aura card a plain `Move` puts onto the battlefield
    /// (Rise to Glory, Brotherhood Outcast) enters attached to something it
    /// can enchant, chosen by the player who will control it; with nothing
    /// to enchant it stays where it is (CR 303.4i). Every host is chosen
    /// before anything moves (a re-run replays). `None` is a suspend; a card
    /// with an inner `None` stays put. Off-battlefield Auras only.
    pub(super) fn aura_hosts_for_move(
        &mut self,
        ids: &[CardId],
        to: &ZoneDest,
        ctx: &EffectContext,
        effect: &Effect,
    ) -> Option<Vec<(CardId, Option<Target>)>> {
        let ZoneDest::Battlefield { controller, .. } = to else { return Some(Vec::new()) };
        let auras: Vec<CardId> = ids
            .iter()
            .copied()
            .filter(|&id| self.battlefield_find(id).is_none())
            .filter(|&id| self.find_card_anywhere(id).is_some_and(|c| !c.face_down && c.definition.is_aura()))
            .collect();
        if auras.is_empty() {
            return Some(Vec::new());
        }
        let p = self.resolve_player(controller, ctx).unwrap_or(ctx.controller);
        let mut cursor = 0;
        let mut out = Vec::with_capacity(auras.len());
        for id in auras {
            out.push((id, self.choose_attach_host(&mut cursor, id, None, false, p, effect, false)?));
        }
        self.clear_answer_log();
        Some(out)
    }

    /// A permanent that enters attached to `host` (CR 303.4f / 701.3).
    pub(crate) fn enter_attached(&mut self, id: CardId, host: CardId, events: &mut Vec<GameEvent>) {
        if let Some(c) = self.battlefield_find_mut(id) {
            c.attached_to = Some(host);
            events.push(GameEvent::AttachmentMoved { attachment: id, attached_to: Some(host) });
        }
    }

    /// [`move_card_to`](Self::move_card_to), an Aura onto the battlefield attached to what `chooser`
    /// picks for it; with nothing to enchant it stays put (CR 303.4f, 303.4i).
    pub(super) fn move_card_enchanting(
        &mut self,
        id: CardId,
        to: &ZoneDest,
        chooser: usize,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
    ) {
        let aura = matches!(to, ZoneDest::Battlefield { .. }) && self.find_card_anywhere(id).is_some_and(|c| c.definition.is_aura());
        if !aura {
            self.move_card_to(id, to, ctx, events);
            return;
        }
        let hosts = self.attach_hosts_for(id, None, false, chooser);
        let ids: Vec<CardId> =
            hosts.iter().filter_map(|t| if let Target::Permanent(h) = t { Some(*h) } else { None }).collect();
        let picked = self
            .person_picks(chooser, Some(id), "Choose what it enchants", &ids, (1, 1), crate::decision::PickValue::Gain)
            .and_then(|v| v.first().map(|&h| Target::Permanent(h)));
        if let Some(host) = picked.or_else(|| hosts.first().cloned()) {
            self.move_card_to(id, to, ctx, events);
            self.attach_moved_aura(id, host, events);
        }
    }

    /// Attach the Aura a `Move` just put onto the battlefield (see
    /// [`aura_hosts_for_move`](Self::aura_hosts_for_move)) to a permanent or,
    /// enchanting a player, to a seat (CR 303.4f).
    pub(crate) fn attach_moved_aura(&mut self, card: CardId, host: Target, events: &mut Vec<GameEvent>) {
        let Some(c) = self.battlefield_find_mut(card) else { return };
        match host {
            Target::Permanent(h) => {
                c.attached_to = Some(h);
                events.push(GameEvent::AttachmentMoved { attachment: card, attached_to: Some(h) });
            }
            Target::Player(seat) => {
                c.attached_to = None;
                c.attached_to_player = Some(seat);
                events.push(GameEvent::AttachmentMoved { attachment: card, attached_to: None });
            }
        }
    }

    /// `Move { to: ZoneDest::BattlefieldAttached }` — each moved card enters
    /// attached to `host` if it legally can (CR 303.4f); one that can't stays
    /// where it is (CR 303.4i), as does every card once the host is gone.
    pub(super) fn move_onto_battlefield_attached(
        &mut self,
        what: &Selector,
        host: &Selector,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
    ) {
        let Some(h) = self.resolve_selector(host, ctx).into_iter().find_map(|e| e.as_permanent_id()) else { return };
        if self.battlefield_find(h).is_none() {
            return;
        }
        for id in self.resolve_selector(what, ctx).into_iter().filter_map(|e| e.as_card_id()) {
            if !self.attach_hosts_for(id, Some(h), false, ctx.controller).is_empty() {
                self.put_attached(id, Target::Permanent(h), ctx, events);
                self.scratch.last_moved_cards.push(id);
            } else if self.find_card_anywhere(id).is_some_and(|c| c.definition.is_equipment()) {
                // An Equipment that can't be attached to it enters all the same.
                let to = ZoneDest::Battlefield { controller: crate::effect::PlayerRef::You, tapped: false };
                self.move_card_to(id, &to, ctx, events);
                self.scratch.last_moved_cards.push(id);
            }
        }
    }

    /// `Effect::PutOntoBattlefieldAttached` — every `filter` card in the
    /// controller's `zones` (greatest mana value first, at most `max`; a
    /// searched library is shuffled after) goes
    /// onto the battlefield attached to `host`, or to its own best legal host
    /// when `host` is `None`. A card with no legal host stays put.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn put_onto_battlefield_attached(
        &mut self,
        zones: &[Zone],
        filter: &SelectionRequirement,
        host: Option<&Selector>,
        max: Option<&Value>,
        (creatures_only, equipment_unattached): (bool, bool),
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
        effect: &Effect,
    ) {
        let p = ctx.controller;
        let free_equipment = |g: &Self, id: CardId| {
            equipment_unattached && g.find_card_anywhere(id).is_some_and(|c| c.definition.is_equipment())
        };
        let host_id = match host {
            Some(sel) => match self.resolve_selector(sel, ctx).into_iter().find_map(|e| e.as_permanent_id()) {
                Some(h) => Some(h),
                None => return,
            },
            None => None,
        };
        let filter = &filter.resolve_x(ctx.x_value);
        let cap = max.map(|v| self.evaluate_value(v, ctx).max(0) as usize).unwrap_or(usize::MAX);
        // The candidates in the headless order: zone by zone, greatest mana
        // value first.
        let mut cands: Vec<CardId> = Vec::new();
        for zone in zones {
            let pick = |c: &crate::card::CardInstance| {
                self.evaluate_requirement_on_card(filter, c, p).then(|| (c.id, c.definition.cost.cmc()))
            };
            let mut ids: Vec<(CardId, u32)> = match zone {
                Zone::Graveyard => self.players[p].graveyard.iter().filter_map(pick).collect(),
                Zone::Hand => self.players[p].hand.iter().filter_map(pick).collect(),
                Zone::Library => self.players[p].library.iter().filter_map(pick).collect(),
                _ => continue,
            };
            ids.sort_by_key(|(_, mv)| std::cmp::Reverse(*mv));
            cands.extend(ids.into_iter().map(|(id, _)| id));
        }
        // Every choice is made first, then the cards move (a re-run replays):
        // which cards when the cap binds (Liberated Livestock's "an Aura
        // card"), then each one's host (CR 303.4f).
        let mut cursor = 0;
        if cap < cands.len()
            && (self.seat_prompts(p) || !matches!(self.decider.kind(), crate::decision::DeciderKind::Auto))
        {
            let hosted: Vec<CardId> = cands
                .iter()
                .copied()
                .filter(|&id| free_equipment(self, id) || !self.attach_hosts_for(id, host_id, creatures_only, p).is_empty())
                .collect();
            let named: Vec<(CardId, String)> = hosted
                .iter()
                .filter_map(|&id| self.find_card_anywhere(id).map(|c| (id, c.definition.name.to_string())))
                .collect();
            let auto: Vec<CardId> = hosted.iter().copied().take(cap).collect();
            let Some(chosen) = self.ask_seat_cards_logged(
                &mut cursor,
                p,
                format!("Choose up to {cap} to put onto the battlefield attached"),
                ctx.source.unwrap_or(CardId(0)),
                named,
                0,
                cap as u32,
                crate::decision::PickValue::Gain,
                effect,
                auto,
            ) else {
                return;
            };
            cands = chosen;
        }
        let mut cap = cap;
        let mut picks: Vec<(CardId, Option<Target>)> = Vec::new();
        for id in cands {
            if cap == 0 {
                break;
            }
            if free_equipment(self, id) {
                picks.push((id, None));
                cap -= 1;
                continue;
            }
            let Some(h) = self.choose_attach_host(&mut cursor, id, host_id, creatures_only, p, effect, false) else {
                return;
            };
            if let Some(h) = h {
                picks.push((id, Some(h)));
                cap -= 1;
            }
        }
        self.clear_answer_log();
        for (id, h) in picks {
            match h {
                Some(h) => self.put_attached(id, h, ctx, events),
                None => self.move_card_to(
                    id,
                    &ZoneDest::Battlefield { controller: PlayerRef::You, tapped: false },
                    ctx,
                    events,
                ),
            }
            self.scratch.last_moved_cards.push(id);
        }
        // A searched library is shuffled (CR 701.23a).
        if zones.contains(&Zone::Library) {
            self.shuffle_library(p, events);
        }
    }

    /// `Effect::RevealTopPutAttached` — reveal the top `count` cards; each
    /// `filter` card among them goes onto the battlefield attached to its best
    /// legal host; the rest go to the bottom in a random order (Knickknack
    /// Ouphe).
    pub(super) fn reveal_top_put_attached(
        &mut self,
        count: &Value,
        filter: &SelectionRequirement,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
        effect: &Effect,
    ) {
        let p = ctx.controller;
        let n = self.evaluate_value(count, ctx).max(0) as usize;
        let filter = &filter.resolve_x(ctx.x_value);
        let revealed: Vec<CardId> = self.players[p].library.iter().take(n).map(|c| c.id).collect();
        let mut cursor = 0;
        // "You may put any number of" them: which ones first (headless: all
        // that have a host), then each one's host.
        let eligible: Vec<(CardId, String)> = revealed
            .iter()
            .filter_map(|&id| self.players[p].library.iter().find(|c| c.id == id))
            .filter(|c| self.evaluate_requirement_on_card(filter, c, p))
            .filter(|c| !self.attach_hosts_for(c.id, None, false, p).is_empty())
            .map(|c| (c.id, c.definition.name.to_string()))
            .collect();
        let auto: Vec<CardId> = eligible.iter().map(|e| e.0).collect();
        let max = eligible.len() as u32;
        let chosen = if eligible.is_empty() {
            Vec::new()
        } else if let Some(chosen) = self.ask_seat_cards_logged(
            &mut cursor,
            p,
            "Put any number of these onto the battlefield".into(),
            ctx.source.unwrap_or(CardId(0)),
            eligible,
            0,
            max,
            crate::decision::PickValue::Gain,
            effect,
            auto,
        ) {
            chosen
        } else {
            return;
        };
        let mut picks: Vec<(CardId, Target)> = Vec::new();
        for id in chosen {
            let Some(h) = self.choose_attach_host(&mut cursor, id, None, false, p, effect, false) else { return };
            if let Some(h) = h {
                picks.push((id, h));
            }
        }
        self.clear_answer_log();
        for (id, h) in picks {
            self.put_attached(id, h, ctx, events);
        }
        self.bottom_in_random_order(p, &revealed);
    }

    /// `Effect::RevealUntilPutAttachedElseHand` — reveal until a `filter`
    /// card; it goes onto the battlefield attached to its best legal host, or
    /// into the hand with none; the rest go to the bottom in a random order
    /// (Songbirds' Blessing). `onto` names the host: a gone or illegal one
    /// means the card enters unattached (CR 301.5e), never the hand.
    pub(super) fn reveal_until_put_attached_else_hand(
        &mut self,
        filter: &SelectionRequirement,
        onto: Option<&Selector>,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
        effect: &Effect,
    ) {
        let p = ctx.controller;
        let Some(pos) = self.players[p]
            .library
            .iter()
            .position(|c| self.evaluate_requirement_on_card(filter, c, p))
        else {
            let all: Vec<CardId> = self.players[p].library.iter().map(|c| c.id).collect();
            self.bottom_in_random_order(p, &all);
            return;
        };
        let rest: Vec<CardId> = self.players[p].library.iter().take(pos).map(|c| c.id).collect();
        let hit = self.players[p].library[pos].id;
        if let Some(onto) = onto {
            let named = self.resolve_selector(onto, ctx).into_iter().find_map(|e| e.as_permanent_id());
            let host = named.and_then(|h| self.attach_hosts_for(hit, Some(h), true, p).into_iter().next());
            match host {
                Some(h) => self.put_attached(hit, h, ctx, events),
                None => {
                    let dest = ZoneDest::Battlefield { controller: PlayerRef::You, tapped: false };
                    self.move_card_to(hit, &dest, ctx, events);
                }
            }
            self.bottom_in_random_order(p, &rest);
            return;
        }
        let mut cursor = 0;
        let Some(host) = self.choose_attach_host(&mut cursor, hit, None, false, p, effect, true) else { return };
        self.clear_answer_log();
        match host {
            Some(h) => self.put_attached(hit, h, ctx, events),
            None => {
                self.move_card_to(hit, &ZoneDest::Hand(PlayerRef::You), ctx, events);
            }
        }
        self.bottom_in_random_order(p, &rest);
    }

    /// CR 401.4 — the `ids` still in `p`'s library go to its bottom in a
    /// random order.
    pub(super) fn bottom_in_random_order(&mut self, p: usize, ids: &[CardId]) {
        use rand::seq::SliceRandom;
        let mut rest: Vec<CardId> =
            ids.iter().copied().filter(|id| self.players[p].library.iter().any(|c| c.id == *id)).collect();
        rest.shuffle(&mut self.rng.draw());
        for id in rest {
            if let Some(card) = Self::take_card(&mut self.players[p].library, id) {
                self.players[p].library.push(card);
            }
        }
    }

    /// `Effect::AttachSourcesFormerEquipmentTo` — Zack Fair: one Equipment that
    /// rode the source as it left (CR 603.10a, `auras_at_death`) moves onto
    /// `host`.
    pub(super) fn attach_sources_former_equipment(
        &mut self,
        host: &crate::effect::Selector,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
    ) {
        let Some(src) = ctx.source else { return };
        let Some(host_id) = self.resolve_selector(host, ctx).iter().find_map(|e| e.as_permanent_id()) else {
            return;
        };
        let me = ctx.controller;
        let mut riders: Vec<CardId> =
            self.auras_at_death.get(&src).map(|r| r.iter().map(|(id, _)| *id).collect()).unwrap_or_default();
        riders.retain(|&id| {
            self.battlefield_find(id).is_some_and(|c| c.controller == me && c.definition.is_equipment())
                && self.can_become_attached(id, &crate::game::types::Target::Permanent(host_id))
        });
        let value = crate::decision::PickValue::Gain;
        let said = self.person_picks(me, ctx.source, "Attach which Equipment?", &riders, (1, 1), value);
        let rider = said.unwrap_or(riders).first().copied();
        if let Some(eq) = rider
            && let Some(c) = self.battlefield_find_mut(eq)
        {
            c.attached_to = Some(host_id);
            events.push(GameEvent::AttachmentMoved { attachment: eq, attached_to: Some(host_id) });
        }
    }
}
