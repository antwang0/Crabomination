//! Every way to play a card that is an action of its own (CR 118.8 / 118.9 / 602 / 702) and that
//! no other list of `HandAffordances` names: delve, entwine, casualty, mutate, ninjutsu, suspend X,
//! a card cast later from exile (foretold, plotted, on an adventure), aftermath, a companion.
//!
//! A cost paid with cards the action leaves open is asked of a person here
//! ([`GameState::pose_cost_cards`]): which cards escape or delve exiles, who taps, who exerts.

use super::GameState;
use super::lent_cast::aimed_face;
use super::types::{Attack, GameAction, GameError, GameEvent, PendingDecision, ResumeContext, Target};
use crate::card::{CardId, CardInstance, CreatureType, Keyword, KeywordSlice};
use crate::decision::{Decision, DecisionAnswer, PickValue};
use crate::effect::{Effect, StaticEffect};
use crate::net::{PlayWay, WayZone};

type Aimed = (Option<Target>, Vec<Target>);

impl GameState {
    /// What `seat` may do right now, each dry-run on `template` with the engine's own picks.
    pub(crate) fn play_ways_on(&self, template: &GameState, seat: usize) -> Vec<PlayWay> {
        let mut out = Vec::new();
        let me = &self.players[seat];
        for c in me.hand.iter() {
            self.hand_ways(template, seat, c, &mut out);
        }
        // CR 702.33b — each of "kicker {A} and/or {B}" on its own as well as together.
        for (id, sets) in self.kicker_option_sets_on(template, seat) {
            let Some(c) = me.hand.iter().find(|c| c.id == id).filter(|_| sets.len() > 1) else { continue };
            for kickers in sets {
                let paid = kickers.iter().map(|&i| match i {
                    crate::card::GRANTED_OFFSPRING_OPTION => "offspring".to_string(),
                    crate::card::GRANTED_STICKER_KICKER_OPTION => "sticker kicker".to_string(),
                    i => c.definition.kicker_options.get(i as usize).map(|m| m.summary()).unwrap_or_default(),
                });
                out.push(PlayWay {
                    card: id,
                    name: c.definition.name.to_string(),
                    zone: WayZone::Hand,
                    label: format!("Cast kicked: {}", paid.collect::<Vec<_>>().join(" and ")),
                    needs_target: c.definition.effect.requires_target(),
                    action: GameAction::CastSpellKickers {
                        card_id: id,
                        kickers,
                        target: None,
                        additional_targets: Vec::new(),
                        mode: None,
                        x_value: None,
                    },
                });
            }
        }
        for c in me.command.iter() {
            self.ninjutsu_ways(template, seat, c, WayZone::Command, &mut out);
            self.mutate_ways(template, seat, c, WayZone::Command, &mut out);
            if me.commanders.contains(&c.id) {
                self.payment_ways(template, seat, c, WayZone::Command, &mut out);
            }
        }
        for c in me.graveyard.iter() {
            self.graveyard_ways(template, seat, c, &mut out);
            self.lent_way(template, seat, c, WayZone::Graveyard, "Cast it", &mut out);
            if self.buried_grant(seat, &plainly(c)).is_some() {
                self.payment_ways(template, seat, c, WayZone::Graveyard, &mut out);
            }
        }
        // The client has no zone of its own for the library: the label says it.
        if let Some(c) = me.library.first().filter(|c| self.library_top_face_cast(seat, &plainly(c)).is_some()) {
            let had = out.len();
            self.payment_ways(template, seat, c, WayZone::Battlefield, &mut out);
            out[had..].iter_mut().for_each(|w| w.label.push_str(" · top of your library"));
        }
        for (_, other) in self.players.iter().enumerate().filter(|(i, _)| *i != seat) {
            for c in other.graveyard.iter() {
                self.lent_way(template, seat, c, WayZone::TheirGraveyard, "Cast it", &mut out);
                // Coram, the Undertaker.
                if self.milled_play_owner(seat, c.id).is_some() {
                    self.their_card_way(template, seat, c, WayZone::TheirGraveyard, &mut out);
                }
            }
            // Sen Triplets; Xanathar, Guild Kingpin.
            for c in other.hand.iter().filter(|c| self.foreign_hand_seat(seat, c.id).is_some()) {
                self.their_card_way(template, seat, c, WayZone::TheirHand, &mut out);
            }
            if let Some(c) = other.library.first().filter(|c| self.foreign_library_top_seat(seat, c.id).is_some()) {
                self.their_card_way(template, seat, c, WayZone::TheirLibrary, &mut out);
            }
        }
        for c in self.exile.iter() {
            self.exile_ways(template, seat, c, &mut out);
            if self.exile_hop_permission(seat, c.id).is_some() {
                self.payment_ways(template, seat, c, WayZone::Exile, &mut out);
            }
        }
        for c in me.sideboard.iter().filter(|c| c.definition.keywords.has_kw(&Keyword::Companion)) {
            let act = GameAction::CompanionToHand(c.id);
            self.offer(template, c, WayZone::Outside, "Companion: {3}, put it into your hand".into(), false, act.clone(), act, &mut out);
        }
        self.morph_x_ways(template, seat, &mut out);
        for (action, source, price) in self.pay_now_actions(template, seat) {
            let name = self.find_card_anywhere(source).map_or("", |c| c.definition.name).to_string();
            let zone = if self.battlefield_find(source).is_some() { WayZone::Battlefield } else { WayZone::Graveyard };
            out.push(PlayWay { card: source, name, zone, label: format!("Pay {price}"), needs_target: false, action });
        }
        for (action, source, does) in self.stack_borne_actions(template, seat) {
            let name = self.find_card_anywhere(source).map_or("", |c| c.definition.name).to_string();
            out.push(PlayWay { card: source, name, zone: WayZone::Battlefield, label: format!("Discard a card: {does}"), needs_target: false, action });
        }
        // Hogaak: no mana may pay for it, so the engine names the creatures and the cards that do.
        let places = [(&me.hand[..], WayZone::Hand), (&me.command[..], WayZone::Command), (&me.graveyard[..], WayZone::Graveyard)];
        for (c, zone) in places.iter().flat_map(|(cards, zone)| cards.iter().map(move |c| (c, *zone))) {
            if !c.definition.no_mana_spend || c.definition.effect.requires_target() {
                continue;
            }
            let tax = if zone == WayZone::Command { self.commander_tax_for(c).0 } else { 0 };
            let Some((convoke_creatures, delve_cards)) = crate::server::helper_cast::payment(self, seat, c, tax) else { continue };
            let label = format!("Cast it: tap {}, exile {}", convoke_creatures.len(), delve_cards.len());
            let act = GameAction::CastSpellConvokeDelve {
                card_id: c.id,
                target: None,
                additional_targets: Vec::new(),
                mode: None,
                x_value: None,
                convoke_creatures,
                delve_cards,
            };
            self.offer(template, c, zone, label, false, act.clone(), act, &mut out);
        }
        out
    }

    #[allow(clippy::too_many_arguments)]
    fn offer(
        &self,
        template: &GameState,
        c: &CardInstance,
        zone: WayZone,
        label: String,
        needs_target: bool,
        action: GameAction,
        probe: GameAction,
        out: &mut Vec<PlayWay>,
    ) {
        if Self::would_accept_on(template, probe) {
            out.push(PlayWay { card: c.id, name: c.definition.name.to_string(), zone, label, needs_target, action });
        }
    }

    /// `make` offered with the aim left to the player, and dry-run with the engine's.
    #[allow(clippy::too_many_arguments)]
    fn offer_cast(
        &self,
        template: &GameState,
        seat: usize,
        c: &CardInstance,
        zone: WayZone,
        label: String,
        effect: &Effect,
        make: impl Fn(Aimed, bool) -> GameAction,
        out: &mut Vec<PlayWay>,
    ) {
        // CR 601.2b — a mode is named as the spell is cast: a row for each.
        if let Some(modes) = crate::server::view::modal_modes_of(effect) {
            for (i, mode) in modes.iter().enumerate() {
                let moded = |aim: Aimed, probe: bool| {
                    let mut action = make(aim, probe);
                    if let Some(slot) = action.mode_slot() {
                        *slot = Some(i);
                    }
                    action
                };
                let needs = mode.requires_target();
                let aim = if needs { self.buried_probe_targets(c, effect, seat, Some(i)) } else { (None, Vec::new()) };
                if !needs || aim.0.is_some() {
                    let label = format!("{label} — {}", crate::server::view::mode_description(mode));
                    self.offer(template, c, zone, label, needs, moded((None, Vec::new()), false), moded(aim, true), out);
                }
            }
            return;
        }
        let needs = effect.requires_target();
        let aim = if needs { self.buried_probe_targets(c, effect, seat, None) } else { (None, Vec::new()) };
        if needs && aim.0.is_none() {
            return;
        }
        self.offer(template, c, zone, label, needs, make((None, Vec::new()), false), make(aim, true), out);
    }

    fn hand_ways(&self, template: &GameState, seat: usize, c: &CardInstance, out: &mut Vec<PlayWay>) {
        let (card_id, def) = (c.id, &c.definition);
        // A spell with a land on its back (Malakir Rebirth).
        if let Some(back) = def.back_face.as_ref().filter(|b| b.is_land() && !def.is_land()) {
            let act = GameAction::PlayLandBack(card_id);
            self.offer(template, c, WayZone::Hand, format!("Play {} as a land", back.name), false, act.clone(), act, out);
        }
        self.ninjutsu_ways(template, seat, c, WayZone::Hand, out);
        self.mutate_ways(template, seat, c, WayZone::Hand, out);
        if let Some(cost) = def.has_entwine() {
            let label = format!("Cast with entwine {}", cost.summary());
            let both = def.effect.entwined().unwrap_or_else(|| def.effect.clone());
            self.offer_cast(template, seat, c, WayZone::Hand, label, &both, |(target, additional_targets), _| {
                GameAction::CastSpellEntwine { card_id, target, additional_targets, mode: None, x_value: None }
            }, out);
        }
        self.delve_way(template, seat, c, WayZone::Hand, out);
        self.casualty_ways(template, seat, c, WayZone::Hand, out);
        self.fused_way(template, seat, c, out);
        let fodder = self.reduction_fodder(seat, c);
        if let Some(first) = fodder.first() {
            let from_hand = self.players[seat].has_in_hand(*first);
            let label = if from_hand { "Cast, exiling cards from your hand to pay" } else { "Cast, sacrificing creatures to pay" };
            self.offer_cast(template, seat, c, WayZone::Hand, label.into(), &def.effect, |(target, additional_targets), probe| {
                let sacrifices = if probe { fodder.clone() } else { Vec::new() };
                GameAction::CastSpellSacrificeReduce { card_id, sacrifices, target, additional_targets, mode: None, x_value: None }
            }, out);
        }
        let price = |m: &crate::mana::ManaCost| self.cycling_price(seat, card_id, m).summary();
        // CR 702.29 — printed or granted. The probe says whether the mana is there.
        let cycles = self.cycling_cost_of(seat, c).map(|cost| match cost.mana {
            Some(m) => price(&m),
            None if cost.life > 0 => format!("pay {} life", cost.life),
            None => "sacrifice".into(),
        });
        if let Some(cost) = cycles {
            let act = GameAction::Cycle { card_id, x_value: None };
            self.offer(template, c, WayZone::Hand, format!("Cycle: {cost}"), false, act.clone(), act, out);
        }
        let types = def.keywords.iter().find_map(|k| match k {
            Keyword::Landcycling(m, _) => Some(price(m)),
            Keyword::Typecycling(spec) => Some(price(&spec.0)),
            _ => None,
        });
        if let Some(cost) = types.or_else(|| self.granted_typecycling_for(c).map(|(m, _)| price(&m))) {
            let act = GameAction::Landcycle { card_id };
            self.offer(template, c, WayZone::Hand, format!("Cycle for a card of its type: {cost}"), false, act.clone(), act, out);
        }
        // CR 702.62a — suspend X: what it costs is what it waits.
        if def.keywords.iter().any(|k| matches!(k, Keyword::Suspend(0, cost) if cost.has_x())) {
            for x_value in 1..=12 {
                let act = GameAction::SuspendX { card_id, x_value };
                let had = out.len();
                self.offer(template, c, WayZone::Hand, format!("Suspend, X = {x_value}"), false, act.clone(), act, out);
                if out.len() == had {
                    break;
                }
            }
        }
    }

    /// [`GameState::cast_price`] as a label has it.
    fn price(&self, seat: usize, spell: &CardInstance, zone: WayZone, cost: &crate::mana::ManaCost) -> String {
        use crate::card::Zone;
        let zone = match zone {
            WayZone::Graveyard => Zone::Graveyard,
            WayZone::Exile => Zone::Exile,
            WayZone::Command => Zone::Command,
            _ => Zone::Hand,
        };
        self.cast_price(seat, spell, zone, cost).summary()
    }

    /// CR 702.102a — both halves at once, from the hand only: the left's targets, then the right's.
    fn fused_way(&self, template: &GameState, seat: usize, c: &CardInstance, out: &mut Vec<PlayWay>) {
        let (card_id, def) = (c.id, &c.definition);
        let Some(right) = def.split.as_ref().filter(|s| s.fuse).map(|s| &s.right) else { return };
        let both = Effect::SlotGroups(vec![def.effect.clone(), right.effect.clone()]);
        let label = format!("Cast fused {}{}", def.cost.summary(), right.cost.summary());
        self.offer_cast(template, seat, c, WayZone::Hand, label, &both, |(target, additional_targets), _| {
            GameAction::CastSplitFused { card_id, target, additional_targets, mode: None, x_value: None }
        }, out);
    }

    fn casualty_ways(&self, template: &GameState, seat: usize, c: &CardInstance, zone: WayZone, out: &mut Vec<PlayWay>) {
        let (card_id, def) = (c.id, &c.definition);
        if let Some(n) = self.casualty_for(seat, def) {
            let mut named: Vec<(&str, i32)> = Vec::new();
            for b in self.battlefield.iter().filter(|b| b.controller == seat && self.computed_is_creature(b)) {
                let power = self.computed_permanent(b.id).map_or(0, |cp| cp.power);
                if power < n as i32 || named.contains(&(b.definition.name, power)) {
                    continue;
                }
                named.push((b.definition.name, power));
                let label = format!("Casualty {n}: sacrifice {} ({power} power)", b.definition.name);
                self.offer_cast(template, seat, c, zone, label, &def.effect, |(target, additional_targets), _| {
                    GameAction::CastSpellCasualty { card_id, sacrifice: b.id, target, additional_targets, mode: None, x_value: None }
                }, out);
            }
        }
    }

    /// The ways to cast a card out of the hand that aren't its plain cost: another face, kicked, bestowed, face down, with
    /// convoke or delve; for a commander (CR 903.8), and for a card
    /// a permission lets `seat` cast (`lent_cast.rs`).
    fn payment_ways(&self, template: &GameState, seat: usize, c: &CardInstance, zone: WayZone, out: &mut Vec<PlayWay>) {
        let (card_id, def) = (c.id, &c.definition);
        // `buried_face_ways` has the graveyard's.
        for (face, effect, action) in Self::other_faces(c).into_iter().filter(|_| zone != WayZone::Graveyard) {
            let label = format!("Cast {} {}", face.definition.name, self.price(seat, &face, zone, &face.definition.cost));
            let aim = |(at, more): Aimed, _: bool| aimed_face(action.clone(), at, more);
            self.offer_cast(template, seat, c, zone, label, effect, aim, out);
        }
        if zone != WayZone::Command {
            self.lent_payment_ways(template, seat, c, zone, out);
        } else {
            self.commander_alternative(template, seat, c, out);
        }
        if let Some(cost) = def.has_kicker() {
            let label = format!("Cast kicked {}", cost.summary());
            self.offer_cast(template, seat, c, zone, label, &def.effect, |(target, additional_targets), _| {
                GameAction::CastSpellKicked { card_id, target, additional_targets, mode: None, x_value: None }
            }, out);
        }
        if let Some(cost) = def.has_multikicker() {
            for times in 1..=10 {
                let had = out.len();
                let label = format!("Cast kicked {times} × {}", cost.summary());
                self.offer_cast(template, seat, c, zone, label, &def.effect, |(target, additional_targets), _| {
                    GameAction::CastSpellMultikicked { card_id, times, target, additional_targets, mode: None, x_value: None }
                }, out);
                if out.len() == had {
                    break;
                }
            }
        }
        self.bestow_ways(template, c, zone, out);
        if def.has_morph_ability() {
            let act = GameAction::CastFaceDown { card_id };
            self.offer(template, c, zone, format!("Cast it face down {}", self.face_down_total_cost(seat, c, 0).summary()), false, act.clone(), act, out);
        }
        self.delve_way(template, seat, c, zone, out);
        let helpers = self.convoke_helpers(seat, c);
        if !helpers.is_empty() {
            let tax = if zone == WayZone::Command { self.commander_tax_for(c).0 } else { 0 };
            let most = helpers.len().min((def.cost.cmc() + tax) as usize);
            self.offer_cast(template, seat, c, zone, "Cast with convoke".into(), &def.effect, |(target, additional_targets), probe| {
                let convoke_creatures = if probe { helpers[..most].to_vec() } else { Vec::new() };
                GameAction::CastSpellConvoke { card_id, target, additional_targets, mode: None, x_value: None, convoke_creatures }
            }, out);
        }
    }

    /// The payments only a lent card's owner is offered here: the client has the hand's.
    fn lent_payment_ways(&self, template: &GameState, seat: usize, c: &CardInstance, zone: WayZone, out: &mut Vec<PlayWay>) {
        use GameAction as A;
        let (card_id, def, mode, x_value) = (c.id, &c.definition, None, None);
        let mut cast = |label: String, make: &dyn Fn(Aimed) -> GameAction| {
            self.offer_cast(template, seat, c, zone, label, &def.effect, |aim, _| make(aim), out);
        };
        if let Some(cost) = def.has_buyback() {
            cast(format!("Cast with buyback {}", cost.summary()), &|(target, additional_targets)| A::CastSpellBuyback { card_id, target, additional_targets, mode, x_value });
        }
        if let Some(cost) = def.replicate_cost() {
            for times in 1..=3 {
                cast(format!("Replicate {times} × {}", cost.summary()), &|(target, additional_targets)| A::CastSpellReplicate { card_id, times, target, additional_targets, mode, x_value });
            }
        }
        if def.keywords.has_kw(&Keyword::Bargain) {
            cast("Cast bargained".into(), &|(target, additional_targets)| A::CastSpellBargain { card_id, sacrifice: None, target, additional_targets, mode, x_value });
        }
        self.casualty_ways(template, seat, c, zone, out);
        if let Some(cost) = def.has_entwine() {
            let all = def.effect.entwined().unwrap_or_else(|| def.effect.clone());
            let label = format!("Cast with entwine {}", cost.summary());
            let make = |(target, additional_targets): Aimed, _: bool| A::CastSpellEntwine { card_id, target, additional_targets, mode, x_value };
            self.offer_cast(template, seat, c, zone, label, &all, make, out);
        }
        let mut plain = |label: String, act: GameAction| self.offer(template, c, zone, label, false, act.clone(), act, out);
        if let Some(room) = def.room.as_deref() {
            plain(format!("Cast {} {}", room.right.name, self.price(seat, c, zone, &room.right.cost)), A::CastRoomDoor { card_id, right: true });
        }
        if let Some(small) = def.prototype.as_deref() {
            plain(format!("Cast prototyped {}", self.price(seat, c, zone, &small.cost)), A::CastPrototype { card_id, target: None, additional_targets: vec![], mode, x_value });
        }
        // An alternative cost with an aim of its own (overload has none) is left to the hand.
        if let Some(alt) = def.alternative_cost.as_ref().filter(|a| !a.from_graveyard && !a.mana_cost.symbols.is_empty()) {
            let act = A::CastSpellAlternative { card_id, pitch_card: None, target: None, additional_targets: vec![], mode, x_value };
            plain(format!("Cast for {} instead", self.price(seat, c, zone, &alt.mana_cost)), act);
        }
        self.mutate_ways(template, seat, c, zone, out);
    }

    /// CR 903.8, 118.9 — a commander for its own alternative cost (More Than Meets the Eye) or one something gives it (Fist of Suns,
    /// Dream Halls), for each card of the hand that pays it where one is exiled.
    fn commander_alternative(&self, template: &GameState, seat: usize, c: &CardInstance, out: &mut Vec<PlayWay>) {
        let Some(alt) = self.effective_alternative_cost_in(seat, super::actions::AltCastZone::Command, c.id) else { return };
        let act = |pitch_card| GameAction::CastFromCommandZone {
            card_id: c.id,
            target: None,
            additional_targets: vec![],
            mode: None,
            x_value: None,
            alternative: true,
            pitch_card,
        };
        if alt.exile_filter.is_some() {
            for pitch in self.players[seat].hand.iter() {
                let act = act(Some(pitch.id));
                self.offer(template, c, WayZone::Command, format!("Cast by exiling {}", pitch.definition.name), false, act.clone(), act, out);
            }
        } else {
            let mana = self.price(seat, c, WayZone::Command, &alt.mana_cost);
            let label = match crate::server::view::format_alt_cost_label(&crate::card::AlternativeCost { mana_cost: Default::default(), ..alt.clone() }) {
                beside if beside.is_empty() => format!("Cast for {mana} instead"),
                beside if alt.mana_cost.symbols.is_empty() => format!("Cast it: {beside}"),
                beside => format!("Cast for {mana} + {beside} instead"),
            };
            self.offer(template, c, WayZone::Command, label, false, act(None), act(None), out);
        }
    }

    fn bestow_ways(&self, template: &GameState, c: &CardInstance, zone: WayZone, out: &mut Vec<PlayWay>) {
        let Some(cost) = c.definition.has_bestow() else { return };
        let mut aura = c.clone();
        aura.bestowed = true;
        let price = self.price(c.owner, &aura, zone, cost);
        for b in self.battlefield.iter().filter(|b| self.computed_is_creature(b)) {
            let label = format!("Bestow {price}: {}", b.definition.name);
            let act = GameAction::CastBestow {
                card_id: c.id,
                target: Some(Target::Permanent(b.id)),
                additional_targets: Vec::new(),
                mode: None,
                x_value: None,
            };
            self.offer(template, c, zone, label, false, act.clone(), act, out);
        }
    }

    fn delve_way(&self, template: &GameState, seat: usize, c: &CardInstance, zone: WayZone, out: &mut Vec<PlayWay>) {
        let Some((fodder, max)) = self.delve_fodder(seat, c).filter(|(f, _)| !f.is_empty()) else { return };
        let (card_id, def) = (c.id, &c.definition);
        let pays = fodder[..max.min(fodder.len())].to_vec();
        let label = if def.graveyard_exile_cost.is_some() { "Cast, exiling cards from your graveyard" } else { "Cast with delve" };
        self.offer_cast(template, seat, c, zone, label.into(), &def.effect, |(target, additional_targets), probe| {
            let delve_cards = if probe { pays.clone() } else { Vec::new() };
            GameAction::CastSpellDelve { card_id, target, additional_targets, mode: None, x_value: None, delve_cards }
        }, out);
    }

    /// The untapped creatures (CR 702.51), or artifacts for improvise (702.126), that can help pay for `card`.
    fn convoke_helpers(&self, seat: usize, card: &CardInstance) -> Vec<CardId> {
        let kw = &card.definition.keywords;
        let convoke = kw.has_kw(&Keyword::Convoke) || self.spell_granted_convoke(seat, card);
        let improvise = kw.has_kw(&Keyword::Improvise);
        let needs: Vec<crate::mana::Color> =
            crate::mana::Color::ALL.into_iter().filter(|&k| card.definition.cost.pips_of(k) > 0).collect();
        let mut out: Vec<CardId> = self.battlefield
            .iter()
            .filter(|b| (convoke || improvise) && b.controller == seat && !b.tapped)
            .filter(|b| {
                convoke && self.computed_is_creature(b)
                    || improvise && self.computed_has_card_type(b, crate::card::CardType::Artifact)
            })
            .map(|b| b.id)
            .collect();
        // Those that pay a colored pip first, so that the fewest that pay is not too many.
        out.sort_by_key(|&id| !self.computed_permanent(id).is_some_and(|cp| needs.iter().any(|&k| cp.colors.contains(k))));
        out
    }

    /// CR 702.49 — one way for each unblocked attacker it can come in for.
    fn ninjutsu_ways(&self, template: &GameState, seat: usize, c: &CardInstance, zone: WayZone, out: &mut Vec<PlayWay>) {
        let commander = || {
            c.definition.keywords.iter().find_map(|k| match k {
                Keyword::CommanderNinjutsu(cost) => Some(cost.clone()),
                _ => None,
            })
        };
        let cost = if zone == WayZone::Command { commander() } else { self.hand_ninjutsu_cost(seat, c).or_else(commander) };
        let Some(cost) = cost.filter(|_| !self.attacking().is_empty()) else { return };
        let mut cost = self.ninjutsu_total(seat, c.id).unwrap_or(cost);
        cost.gather_generic();
        for a in self.attacking() {
            let Some(b) = self.battlefield_find(a.attacker).filter(|b| b.controller == seat) else { continue };
            let act = GameAction::Ninjutsu { ninja: c.id, returning: b.id };
            let label = format!("Ninjutsu {}: return {}", cost.summary(), b.definition.name);
            self.offer(template, c, zone, label, false, act.clone(), act, out);
        }
    }

    /// CR 702.140 — over the host or under it, each host of its own.
    fn mutate_ways(&self, template: &GameState, seat: usize, c: &CardInstance, zone: WayZone, out: &mut Vec<PlayWay>) {
        let Some(cost) = c.definition.mutate.as_ref() else { return };
        for b in self.battlefield.iter().filter(|b| {
            b.owner == seat
                && self.computed_is_creature(b)
                && !self.permanent_has_creature_type(b.id, CreatureType::Human)
                && self.spell_target_legal(c, seat, &Target::Permanent(b.id)).is_ok()
        }) {
            for on_top in [true, false] {
                let act = GameAction::CastMutate { card_id: c.id, target: b.id, on_top, x_value: None };
                let side = if on_top { "over" } else { "under" };
                let label = format!("Mutate {} {side} {}", self.price(seat, c, zone, cost), b.definition.name);
                self.offer(template, c, zone, label, false, act.clone(), act, out);
            }
        }
    }

    fn graveyard_ways(&self, template: &GameState, seat: usize, c: &CardInstance, out: &mut Vec<PlayWay>) {
        let (card_id, def) = (c.id, &c.definition);
        let before = out.len();
        if self.bestows_from_graveyard(seat, card_id) {
            self.bestow_ways(template, c, WayZone::Graveyard, out);
        }
        if def.mutate_from_graveyard {
            self.mutate_ways(template, seat, c, WayZone::Graveyard, out);
        }
        if let Some(split) = def.has_split().filter(|s| s.aftermath) {
            let label = format!("Aftermath {}", self.price(seat, c, WayZone::Graveyard, &split.right.cost));
            self.offer_cast(template, seat, c, WayZone::Graveyard, label, &split.right.effect, |(target, additional_targets), _| {
                GameAction::CastAftermath { card_id, target, additional_targets, mode: None, x_value: None }
            }, out);
        }
        self.buried_face_ways(template, seat, c, out);
        // A modal flashback's mode is named as it is cast; the plain ones the client casts itself.
        let flashes = c.effective_flashback().is_some() || self.effective_jump_start(c, seat) || self.graveyard_flashback_grant(seat, c).is_some();
        if flashes && crate::server::view::modal_modes_of(&def.effect).is_some() {
            self.offer_cast(template, seat, c, WayZone::Graveyard, "Flashback".into(), &def.effect, |(target, additional_targets), _| {
                GameAction::CastFlashback { card_id, target, additional_targets, mode: None, x_value: None }
            }, out);
        }
        if let Some(n) = def.has_flashback_tap() {
            let tappers = self.flashback_tappers(seat, c);
            if tappers.len() >= n as usize {
                let label = format!("Flashback: tap {n}");
                self.offer_cast(template, seat, c, WayZone::Graveyard, label, &def.effect, |(target, additional_targets), probe| {
                    let tap_creatures = if probe { tappers[..n as usize].to_vec() } else { Vec::new() };
                    GameAction::CastFlashbackTap { card_id, tap_creatures, target, additional_targets, mode: None, x_value: None }
                }, out);
            }
        }
        self.keyword_ways(template, seat, c, out.len() > before, out);
    }

    /// A buried card with more than one thing to do has a row for each: a flashback and Underworld Breach's escape, an escape
    /// and Muldrotha's leave, embalm and Varolz's scavenge. With one, the client's own click is it (`more`: there are others).
    fn keyword_ways(&self, template: &GameState, seat: usize, c: &CardInstance, more: bool, out: &mut Vec<PlayWay>) {
        #[derive(Clone, Copy)]
        enum Way { Flashback, Mayhem, Harmonize, Disturb, Escape, Retrace, Lent }
        let (card_id, def) = (c.id, &c.definition);
        let price = |m: &crate::mana::ManaCost| self.price(seat, c, WayZone::Graveyard, m);
        let mut ways: Vec<(Way, String)> = Vec::new();
        let flashback = self
            .flashback_as_given(seat, c)
            .or_else(|| c.effective_flashback().cloned())
            .or_else(|| self.graveyard_flashback_grant(seat, c));
        // A modal one's rows are out already.
        if crate::server::view::modal_modes_of(&def.effect).is_none() {
            if let Some(m) = &flashback {
                ways.push((Way::Flashback, format!("Flashback {}", price(m))));
            } else if self.effective_jump_start(c, seat) {
                ways.push((Way::Flashback, format!("Jump-start {}", price(&def.cost))));
            }
        }
        if let Some(m) = self.effective_mayhem_cost(seat, c).filter(|_| flashback.is_none() && self.players[seat].discarded_this_turn.contains(&card_id)) {
            ways.push((Way::Mayhem, format!("Mayhem {}", price(&m))));
        }
        if let Some(m) = c.effective_harmonize() {
            ways.push((Way::Harmonize, format!("Harmonize {}", price(m))));
        }
        if def.has_disturb() {
            ways.push((Way::Disturb, "Disturb".into()));
        }
        if let Some((m, n)) = self.effective_escape(c, seat) {
            ways.push((Way::Escape, format!("Escape {}, exile {n}", price(&m))));
        }
        if self.effective_retrace(c, seat) {
            ways.push((Way::Retrace, format!("Retrace {}", price(&def.cost))));
        }
        if !def.is_land() && self.buried_leave(seat, c) {
            ways.push((Way::Lent, format!("Cast it {}", price(&def.cost))));
        }
        let granted = self.graveyard_granted_abilities(seat, c);
        let abilities: Vec<_> = def.activated_abilities.iter().chain(&granted).enumerate().filter(|(_, a)| {
            a.from_graveyard && !super::affordances::is_mana_ability_effect(&a.effect)
        }).collect();
        if usize::from(more) + ways.len() + abilities.len() < 2 {
            return;
        }
        for (way, label) in ways {
            let effect = match way {
                Way::Disturb => def.back_face.as_ref().map_or(&def.effect, |b| &b.effect),
                _ => &def.effect,
            };
            self.offer_cast(template, seat, c, WayZone::Graveyard, label, effect, |(target, additional_targets), probe| {
                let (mode, x_value) = (None, None);
                match way {
                    Way::Flashback => GameAction::CastFlashback { card_id, target, additional_targets, mode, x_value },
                    Way::Mayhem => GameAction::CastMayhem { card_id, target, additional_targets, mode, x_value },
                    Way::Harmonize => GameAction::CastHarmonize { card_id, tap_creature: None, target, additional_targets, mode, x_value },
                    Way::Disturb => GameAction::CastDisturb { card_id, target, additional_targets },
                    Way::Escape => {
                        let auto = || {
                            let own = self.effective_escape(c, seat).and_then(|(_, n)| self.auto_escape_cards(seat, c, n));
                            own.or_else(|| self.lent_escape_cards(seat, c)).unwrap_or_default()
                        };
                        GameAction::CastEscape { card_id, exile_cards: if probe { auto() } else { vec![] }, target, additional_targets, mode, x_value }
                    }
                    Way::Retrace => GameAction::CastRetrace { card_id, target, additional_targets, mode, x_value },
                    Way::Lent => GameAction::CastSpell { card_id, target, additional_targets, mode, x_value },
                }
            }, out);
        }
        for (ability_index, a) in abilities {
            let [cost, _, effect] = crate::server::view::ability_words(a, def);
            let needs = a.effect.requires_target();
            let act = |target, additional_targets| GameAction::ActivateAbility { card_id, ability_index, target, additional_targets, x_value: None, mode: None };
            let (target, additional_targets) = if needs { self.auto_targets_for_effect_all_slots(&a.effect, seat, None) } else { (None, Vec::new()) };
            self.offer(template, c, WayZone::Graveyard, format!("{cost}: {effect}"), needs, act(None, Vec::new()), act(target, additional_targets), out);
        }
    }

    /// The other faces of a buried card something lets `seat` cast (`lent_cast.rs`).
    fn buried_face_ways(&self, template: &GameState, seat: usize, c: &CardInstance, out: &mut Vec<PlayWay>) {
        for (face, effect, action) in Self::other_faces(c) {
            let Some((_, grant)) = self.buried_grant(seat, &action) else { continue };
            let cost = self.price(seat, &face, WayZone::Graveyard, &face.definition.cost);
            let label = match grant {
                super::lent_cast::FaceGrant::Escape { cards, .. } => format!("Escape {}: {cost}, exile {cards}", face.definition.name),
                _ => format!("Cast {} {cost}", face.definition.name),
            };
            let aim = |(at, more): Aimed, _: bool| aimed_face(action.clone(), at, more);
            self.offer_cast(template, seat, c, WayZone::Graveyard, label, effect, aim, out);
        }
    }

    fn exile_ways(&self, template: &GameState, seat: usize, c: &CardInstance, out: &mut Vec<PlayWay>) {
        let (card_id, effect) = (c.id, &c.definition.effect);
        self.lent_way(template, seat, c, WayZone::Exile, "Cast it", out);
        if c.owner == seat && self.is_foretold(c) && !c.definition.is_land() {
            let label = c.definition.foretell_cost.as_ref().map_or("Cast it foretold".into(), |m| format!("Cast it foretold {}", self.price(seat, c, WayZone::Exile, m)));
            self.offer_cast(template, seat, c, WayZone::Exile, label, effect, |(target, additional_targets), _| {
                GameAction::CastForetold { card_id, target, additional_targets, mode: None, x_value: None }
            }, out);
        } else if c.owner == seat && self.plotted_cards.contains(&card_id) {
            self.offer_cast(template, seat, c, WayZone::Exile, "Cast it plotted, for free".into(), effect, |(target, additional_targets), _| {
                GameAction::CastPlotted { card_id, target, additional_targets, mode: None, x_value: None }
            }, out);
        } else if c.adventure_of(seat) || c.owner == seat && c.self_exile_castable() {
            if c.definition.is_land() {
                let act = GameAction::PlayLand(card_id);
                self.offer(template, c, WayZone::Exile, "Play it".into(), false, act.clone(), act, out);
                return;
            }
            let label = format!("Cast it {}", self.price(seat, c, WayZone::Exile, &c.definition.cost));
            self.offer_cast(template, seat, c, WayZone::Exile, label, effect, |(target, additional_targets), _| {
                GameAction::CastAdventureCreature { card_id, target, additional_targets, mode: None, x_value: None }
            }, out);
        }
    }

    /// A card an effect lets `seat` cast or play for a while, aimed like any other.
    fn lent_way(&self, template: &GameState, seat: usize, c: &CardInstance, zone: WayZone, says: &str, out: &mut Vec<PlayWay>) {
        if !c.cold_any(|k| k.may_play_until.is_some_and(|perm| perm.player == seat)) {
            return;
        }
        let card_id = c.id;
        if c.definition.is_land() {
            let act = GameAction::PlayLand(card_id);
            self.offer(template, c, zone, says.replace("Cast", "Play"), false, act.clone(), act, out);
            return;
        }
        self.offer_cast(template, seat, c, zone, says.into(), &c.definition.effect, |(target, additional_targets), _| {
            GameAction::CastFromZoneWithoutPaying { card_id, target, additional_targets, mode: None, x_value: None }
        }, out);
    }

    /// A card in another player's hand or graveyard, or on their library, that `seat` may play as if it were in their own hand.
    fn their_card_way(&self, template: &GameState, seat: usize, c: &CardInstance, zone: WayZone, out: &mut Vec<PlayWay>) {
        let card_id = c.id;
        if c.definition.is_land() {
            let buried = zone == WayZone::TheirGraveyard;
            let act = if buried { GameAction::PlayLandFromGraveyard(card_id) } else { GameAction::PlayLand(card_id) };
            return self.offer(template, c, zone, "Play it".into(), false, act.clone(), act, out);
        }
        self.offer_cast(template, seat, c, zone, "Cast it".into(), &c.definition.effect, |(target, additional_targets), _| {
            GameAction::CastSpell { card_id, target, additional_targets, mode: None, x_value: None }
        }, out);
    }

    /// CR 702.37e — a face-down permanent whose morph cost holds an {X}, for each X it can pay.
    fn morph_x_ways(&self, template: &GameState, seat: usize, out: &mut Vec<PlayWay>) {
        for c in self.battlefield.iter().filter(|c| c.controller == seat && c.face_down) {
            let has_x = |k: &Keyword| matches!(k, Keyword::Morph(m) | Keyword::Megamorph(m) | Keyword::Disguise(m) if m.has_x());
            if !c.face_up_def.as_ref().is_some_and(|d| d.keywords.iter().any(has_x)) {
                continue;
            }
            for x_value in 1..=12 {
                let act = GameAction::TurnFaceUpForX { card_id: c.id, x_value };
                let had = out.len();
                self.offer(template, c, WayZone::Battlefield, format!("Turn face up, X = {x_value}"), false, act.clone(), act, out);
                if out.len() == had {
                    break;
                }
            }
        }
    }

    /// The graveyard cards that can pay for `card` (CR 702.66, or its own "exile any number of …"),
    /// and how many of them at most.
    fn delve_fodder(&self, seat: usize, card: &CardInstance) -> Option<(Vec<CardId>, usize)> {
        let def = &card.definition;
        let own = def.graveyard_exile_cost.as_ref();
        if own.is_none() && !def.keywords.has_kw(&Keyword::Delve) && !self.controller_grants_spells_delve(seat) {
            return None;
        }
        let ids = self.players[seat]
            .graveyard
            .iter()
            .filter(|c| c.id != card.id && own.is_none_or(|x| self.evaluate_requirement_on_card(&x.filter, c, seat)))
            .map(|c| c.id)
            .collect();
        // CR 702.66b — a card pays for {1}, so no more of them than the cost has generic mana.
        let tax = if self.players[seat].command.iter().any(|k| k.id == card.id) { self.commander_tax_for(card).0 } else { 0 };
        let generic = (def.cost.generic_total() + tax + def.cost.has_x() as u32 * 20) as usize;
        Some((ids, own.map_or(generic, |x| x.max.map_or(usize::MAX, |m| m as usize))))
    }

    /// The creatures, or the cards in hand, that each take something off `card`'s cost.
    fn reduction_fodder(&self, seat: usize, card: &CardInstance) -> Vec<CardId> {
        let Some(pitch) = card.definition.static_abilities.iter().find_map(|sa| match &sa.effect {
            StaticEffect::SacrificeCostReduction { .. } => Some(None),
            StaticEffect::ExileFromHandCostReduction { filter, .. } => Some(Some(filter)),
            _ => None,
        }) else {
            return Vec::new();
        };
        match pitch {
            Some(f) => {
                let fits = |h: &&CardInstance| h.id != card.id && self.evaluate_requirement_on_card(f, h, seat);
                self.players[seat].hand.iter().filter(fits).map(|h| h.id).collect()
            }
            None => self
                .battlefield
                .iter()
                .filter(|b| b.controller == seat && self.computed_is_creature(b) && self.sacrificeable_for_cost(b))
                .map(|b| b.id)
                .collect(),
        }
    }

    fn flashback_tappers(&self, seat: usize, card: &CardInstance) -> Vec<CardId> {
        let filter = card.definition.flashback_tap_filter();
        self.battlefield
            .iter()
            .filter(|b| b.controller == seat && !b.tapped && self.computed_is_creature(b))
            .filter(|b| filter.is_none_or(|f| self.evaluate_requirement_static(f, &Target::Permanent(b.id), seat, Some(card.id))))
            .map(|b| b.id)
            .collect()
    }

    /// CR 702.138 — the other graveyard cards an escape can exile.
    pub(crate) fn escape_fodder(&self, seat: usize, card: &CardInstance) -> Vec<CardId> {
        let filter = card.definition.escape_exile_filter.as_ref();
        self.players[seat]
            .graveyard
            .iter()
            .filter(|c| c.id != card.id)
            .filter(|c| filter.is_none_or(|f| self.requirement_on_graveyard_card(f, c, seat, Some(card.id))))
            .map(|c| c.id)
            .collect()
    }

    /// The engine's pick of an escape's cards: the first that fit, or the fewest that show the card
    /// types the cost asks for (Nethergoyf). `None` when the graveyard can't pay.
    pub(crate) fn auto_escape_cards(&self, seat: usize, card: &CardInstance, n: u32) -> Option<Vec<CardId>> {
        let fodder = self.escape_fodder(seat, card);
        let Some(types) = card.definition.escape_card_types() else {
            return (fodder.len() >= n as usize).then(|| fodder[..n as usize].to_vec());
        };
        let mut picked = Vec::new();
        while self.buried_types_among(seat, &picked) < types {
            let have = self.buried_types_among(seat, &picked);
            let next = fodder
                .iter()
                .filter(|id| !picked.contains(*id))
                .max_by_key(|id| self.buried_types_among(seat, &[&picked[..], &[**id]].concat()))?;
            picked.push(*next);
            if self.buried_types_among(seat, &picked) == have {
                return None;
            }
        }
        Some(picked)
    }

    /// How many card types `seat`'s graveyard cards `ids` have among them.
    pub(crate) fn buried_types_among(&self, seat: usize, ids: &[CardId]) -> usize {
        let mut types: Vec<&crate::card::CardType> = Vec::new();
        for c in self.players[seat].graveyard.iter().filter(|c| ids.contains(&c.id)) {
            types.extend(c.definition.card_types.iter());
        }
        types.sort_unstable_by_key(|t| format!("{t:?}"));
        types.dedup();
        types.len()
    }

    /// Asks a person which cards pay for `action` when it leaves them open. True: it asked, and the
    /// answer plays the action ([`Self::resume_cost_cards`]).
    pub(crate) fn pose_cost_cards(&mut self, action: &GameAction) -> Result<bool, GameError> {
        use GameAction as A;
        let p = self.priority.player_with_priority;
        if !self.poses_to_person(p) {
            return Ok(false);
        }
        let me = &self.players[p];
        let held = |id: &CardId| me.hand.iter().chain(me.command.iter()).chain(me.graveyard.iter()).find(|c| c.id == *id);
        // (source, question, candidates, fewest, most)
        let ask = match action {
            A::CastEscape { card_id, exile_cards, .. } if exile_cards.is_empty() => {
                let Some(c) = held(card_id) else { return Ok(false) };
                let Some((_, n)) = self.effective_escape(c, p) else { return Ok(false) };
                let fodder = self.escape_fodder(p, c);
                let lent = c.definition.has_escape().and_then(|(cost, _)| Some((cost, self.lent_escape(c, p)?)));
                match c.definition.escape_card_types() {
                    // Two escapes: how many it exiles says which.
                    _ if let Some((own, (cost, m, _))) = &lent => {
                        let all: Vec<CardId> = self.players[p].graveyard.iter().filter(|o| o.id != c.id).map(|o| o.id).collect();
                        let own = match c.definition.escape_card_types() {
                            Some(t) => format!("cards with {t} card types among them for {}", own.summary()),
                            None => format!("{n} others for {}", own.summary()),
                        };
                        let (few, most) = if c.definition.escape_card_types().is_some() { (1, all.len() as u32) } else { (n.min(*m), n.max(*m)) };
                        (*card_id, format!("Escape: exile {own}, or {m} others for {}", cost.summary()), all, few as usize, most as usize)
                    }
                    Some(t) => (*card_id, format!("Exile cards with {t} or more card types among them"), fodder.clone(), 1, fodder.len()),
                    None => (*card_id, format!("Exile {n} other cards from your graveyard"), fodder, n as usize, n as usize),
                }
            }
            A::CastSplitRight { .. } | A::CastAdventure { .. } | A::CastOmen { .. } | A::CastSpellBack { .. }
                if self.scratch.pending_escape_cards.is_none() =>
            {
                let Some((c, super::lent_cast::FaceGrant::Escape { cards: n, .. })) = self.buried_grant(p, action) else {
                    return Ok(false);
                };
                (c.id, format!("Exile {n} other cards from your graveyard"), self.escape_fodder(p, c), n as usize, n as usize)
            }
            A::CastSpellDelve { card_id, delve_cards, .. } if delve_cards.is_empty() => {
                let Some(c) = held(card_id) else { return Ok(false) };
                let Some((fodder, max)) = self.delve_fodder(p, c) else { return Ok(false) };
                let max = max.min(fodder.len());
                let fewest = self.fewest_that_pay(action, &fodder[..max]);
                (*card_id, "Exile cards from your graveyard to pay".into(), fodder, fewest, max)
            }
            A::CastSpellConvoke { card_id, convoke_creatures, .. } if convoke_creatures.is_empty() => {
                let Some(c) = held(card_id) else { return Ok(false) };
                let helpers = self.convoke_helpers(p, c);
                let tax = if me.command.iter().any(|k| k.id == *card_id) { self.commander_tax_for(c).0 } else { 0 };
                let most = helpers.len().min((c.definition.cost.cmc() + tax) as usize);
                let fewest = self.fewest_that_pay(action, &helpers[..most]);
                (*card_id, "Tap permanents to help pay".into(), helpers, fewest, most)
            }
            A::CastSpellSacrificeReduce { card_id, sacrifices, .. } if sacrifices.is_empty() => {
                let Some(c) = held(card_id) else { return Ok(false) };
                let fodder = self.reduction_fodder(p, c);
                let fewest = self.fewest_that_pay(action, &fodder);
                let how = if fodder.first().is_some_and(|f| me.has_in_hand(*f)) { "Exile cards from your hand" } else { "Sacrifice creatures" };
                (*card_id, format!("{how} to pay less"), fodder.clone(), fewest, fodder.len())
            }
            A::CastFlashbackTap { card_id, tap_creatures, .. } if tap_creatures.is_empty() => {
                let Some(c) = held(card_id) else { return Ok(false) };
                let n = c.definition.has_flashback_tap().unwrap_or(0) as usize;
                (*card_id, format!("Tap {n} to cast it"), self.flashback_tappers(p, c), n, n)
            }
            A::CastSpellBargain { card_id, sacrifice: None, .. } => {
                let spares = self.battlefield.iter().filter(|b| self.bargains_away(p, b)).map(|b| b.id).collect();
                (*card_id, "Bargain: sacrifice an artifact, enchantment or token".into(), spares, 1, 1)
            }
            A::CastHarmonize { card_id, tap_creature: None, .. } => {
                let ready = |b: &&CardInstance| b.controller == p && !b.tapped && self.computed_is_creature(b);
                let tappers = self.battlefield.iter().filter(ready).map(|b| b.id).collect();
                (*card_id, "Harmonize: tap a creature to pay its power less?".into(), tappers, 0, 1)
            }
            A::ActivateAbility { card_id, ability_index, x_value, .. } => {
                let Some(ab) = self.battlefield_find(*card_id).and_then(|c| c.definition.activated_abilities.get(*ability_index)) else {
                    return Ok(false);
                };
                if !(ab.waterbend || ab.convoke) || ab.mana_cost.has_x() && x_value.is_none() {
                    return Ok(false);
                }
                let cost = ab.mana_cost.with_x_value(x_value.unwrap_or(0));
                let most = if ab.convoke { cost.cmc() } else { cost.generic_total() } as usize;
                let artifacts_too = !ab.convoke;
                let taps = ab.tap_cost;
                let helpers: Vec<CardId> = self
                    .battlefield
                    .iter()
                    .filter(|b| b.controller == p && !b.tapped && !(taps && b.id == *card_id))
                    .filter(|b| {
                        self.computed_is_creature(b)
                            || artifacts_too && self.computed_has_card_type(b, crate::card::CardType::Artifact)
                    })
                    .map(|b| b.id)
                    .collect();
                let most = most.min(helpers.len());
                (*card_id, "Tap permanents to help pay, {1} each".into(), helpers, 0, most)
            }
            A::DeclareAttackers(attacks) => return Ok(self.pose_attack_options(p, attacks)),
            _ => return Ok(false),
        };
        let (source, prompt, candidates, min, max) = ask;
        if candidates.len() < min || max == 0 {
            // Nothing to choose: the action says itself what is wrong, or goes on without.
            return Ok(false);
        }
        self.pose_cards_for(p, source, prompt, candidates, min, max, action.clone());
        Ok(true)
    }

    #[allow(clippy::too_many_arguments)]
    fn pose_cards_for(&mut self, p: usize, source: CardId, prompt: String, ids: Vec<CardId>, min: usize, max: usize, action: GameAction) {
        let name = |id: CardId| self.find_card_anywhere(id).map_or(String::new(), |c| c.definition.name.to_string());
        let candidates = ids.into_iter().map(|id| (id, name(id))).collect();
        self.pending_decision = Some(Box::new(PendingDecision {
            decision: Decision::ChooseCards {
                source,
                prompt,
                candidates,
                min: min as u32,
                max: max as u32,
                eligible: None,
                value: PickValue::Cost,
            },
            resume: ResumeContext::CostCards { actor: p, action: Box::new(action) },
        }));
    }

    /// CR 508.1g — which attackers exert, then (CR 702.22c) which of them band.
    fn pose_attack_options(&mut self, p: usize, attacks: &[Attack]) -> bool {
        let with = |f: fn(&Keyword) -> bool| -> Vec<CardId> {
            attacks
                .iter()
                .map(|a| a.attacker)
                .filter(|id| self.computed_permanent(*id).is_some_and(|cp| cp.keywords().iter().any(f)))
                .collect()
        };
        let exerts = with(|k| matches!(k, Keyword::Exert | Keyword::ExertOncePerTurn));
        let again = |id: &CardId| {
            self.exerted_this_turn.contains(id)
                && self.computed_permanent(*id).is_some_and(|cp| cp.keywords().has_kw(&Keyword::ExertOncePerTurn))
        };
        let exerts: Vec<CardId> = exerts.into_iter().filter(|id| !again(id)).collect();
        if let Some(first) = exerts.first().copied() {
            let most = exerts.len();
            let action = GameAction::DeclareAttackersExerting { attacks: attacks.to_vec(), exert: Vec::new() };
            self.pose_cards_for(p, first, "Exert which attackers? (They won't untap during your next untap step.)".into(), exerts, 0, most, action);
            return true;
        }
        let banders = with(|k| matches!(k, Keyword::Banding));
        let Some(lead) = banders.first().copied() else { return false };
        let at = attacks.iter().find(|a| a.attacker == lead).map(|a| a.target);
        let beside: Vec<CardId> = attacks.iter().filter(|a| Some(a.target) == at).map(|a| a.attacker).collect();
        if beside.len() < 2 {
            return false;
        }
        let most = beside.len();
        let action = GameAction::DeclareAttackersBanded { attacks: attacks.to_vec(), bands: Vec::new() };
        self.pose_cards_for(p, lead, "Attack as a band? (At most one of them without banding.)".into(), beside, 0, most, action);
        true
    }

    /// The fewest of `fodder` that make `action` payable, 0 if none is needed or none helps.
    fn fewest_that_pay(&self, action: &GameAction, fodder: &[CardId]) -> usize {
        let template = self.affordance_probe_template();
        let plain = plain_cast(action);
        if plain.is_some_and(|a| Self::would_accept_on(&template, a)) {
            return 0;
        }
        (1..=fodder.len())
            .find(|n| {
                let mut a = action.clone();
                set_cost_cards(&mut a, fodder[..*n].to_vec());
                Self::would_accept_on(&template, a)
            })
            .unwrap_or(0)
    }

    pub(crate) fn resume_cost_cards(&mut self, mut action: GameAction, answer: &DecisionAnswer) -> Result<Vec<GameEvent>, GameError> {
        let DecisionAnswer::Cards(ids) = answer else { return Err(GameError::DecisionAnswerMismatch) };
        if ids.is_empty()
            && let Some(plain) = plain_cast(&action)
        {
            action = plain;
        } else if matches!(
            action,
            GameAction::CastSplitRight { .. } | GameAction::CastAdventure { .. } | GameAction::CastOmen { .. } | GameAction::CastSpellBack { .. }
        ) {
            self.scratch.pending_escape_cards = Some(ids.clone());
        } else {
            set_cost_cards(&mut action, ids.clone());
        }
        self.replay_is_whole();
        let result = self.replay_action(action);
        if self.pending_decision.is_none() {
            clear_opt_scratch!(self.pending_escape_cards);
        }
        result
    }
}

/// A cast of `c` with something added to its cost: what a permission for the card itself covers.
pub(crate) fn plainly(c: &CardInstance) -> GameAction {
    GameAction::CastSpellBuyback { card_id: c.id, target: None, additional_targets: Vec::new(), mode: None, x_value: None }
}

/// `action` with nothing exiled, sacrificed or tapped for it.
fn plain_cast(action: &GameAction) -> Option<GameAction> {
    use GameAction as A;
    Some(match action.clone() {
        A::CastSpellDelve { card_id, target, additional_targets, mode, x_value, .. }
        | A::CastSpellSacrificeReduce { card_id, target, additional_targets, mode, x_value, .. } => {
            A::CastSpell { card_id, target, additional_targets, mode, x_value }
        }
        _ => return None,
    })
}

fn set_cost_cards(action: &mut GameAction, ids: Vec<CardId>) {
    use GameAction as A;
    match action {
        A::CastEscape { exile_cards: slot, .. }
        | A::CastSpellDelve { delve_cards: slot, .. }
        | A::CastSpellSacrificeReduce { sacrifices: slot, .. }
        | A::CastSpellConvoke { convoke_creatures: slot, .. }
        | A::CastFlashbackTap { tap_creatures: slot, .. }
        | A::DeclareAttackersExerting { exert: slot, .. } => *slot = ids,
        A::DeclareAttackersBanded { bands, .. } => *bands = if ids.len() > 1 { vec![ids] } else { Vec::new() },
        A::CastSpellBargain { sacrifice, .. } => *sacrifice = ids.first().copied(),
        // The card itself says "none" (it isn't on the battlefield), so the question isn't asked again.
        A::CastHarmonize { tap_creature, card_id, .. } => *tap_creature = Some(ids.first().copied().unwrap_or(*card_id)),
        A::ActivateAbility { card_id, ability_index, target, additional_targets, x_value, .. } => {
            *action = A::ActivateAbilityWaterbend {
                card_id: *card_id,
                ability_index: *ability_index,
                target: target.take(),
                additional_targets: std::mem::take(additional_targets),
                x_value: *x_value,
                helpers: ids,
            };
        }
        _ => {}
    }
}
