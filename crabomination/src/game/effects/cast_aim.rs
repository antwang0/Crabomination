//! CR 601.2b-c — the choices of a spell cast as an effect resolves: its modes,
//! then a target for every slot they declare. A cast by an effect is a cast, so
//! "without paying its mana cost" (CR 118.9) leaves all of them to the caster.
//!
//! Commander games (and a duel's human seat): a duel's bots keep the older
//! "first target, first mode" cast until the frozen 2-player nets retrain.

use crate::card::{CardId, CardInstance, SelectionRequirement};
use crate::effect::{Effect, SpreeMode};
use crate::game::GameState;
use crate::game::target_hole::{TARGET_HOLE, is_hole};
use crate::game::types::{GameAction, Target};
use crate::mana::ManaCost;

/// What a caster announces: a `ChooseMode` pick or a cast-time mode set, and
/// the targets, positional.
#[derive(Clone, Default)]
pub(crate) struct CastAim {
    pub mode: Option<usize>,
    pub picks: Vec<u8>,
    pub target: Option<Target>,
    pub more: Vec<Target>,
}

/// The optional costs that change what a spell aims at.
#[derive(Clone, Copy, Default)]
pub(crate) struct Paid {
    kicked: bool,
    entwined: bool,
    kicks: Option<u32>,
}

impl Paid {
    fn of(action: &GameAction) -> Self {
        use GameAction as A;
        match action {
            A::CastSpellKicked { .. } | A::CastSpellKickers { .. } => Paid { kicked: true, ..Paid::default() },
            A::CastSpellMultikicked { times, .. } => Paid { kicked: true, kicks: Some(*times), ..Paid::default() },
            A::CastSpellEntwine { .. } => Paid { entwined: true, ..Paid::default() },
            _ => Paid::default(),
        }
    }

    fn aims_as_printed(self) -> bool {
        !self.kicked && !self.entwined
    }
}

impl CastAim {
    pub(crate) fn at(target: Option<Target>) -> Self {
        CastAim { target, ..Default::default() }
    }

    fn with_targets(mode: Option<usize>, picks: Vec<u8>, mut targets: Vec<Target>) -> Self {
        while targets.last().is_some_and(is_hole) {
            targets.pop();
        }
        let mut rest = targets.into_iter();
        CastAim { mode, picks, target: rest.next(), more: rest.collect() }
    }
}

/// How many modes a cast-time modal spell takes: `min..=max` picks, repeats
/// allowed or not, a point budget over `prices`, or an additional mana cost for
/// each (Spree CR 702.172a, Tiered) that even a free cast pays (CR 118.8d).
struct Menu<'a> {
    modes: Vec<&'a Effect>,
    min: usize,
    max: usize,
    repeats: bool,
    prices: Option<(&'a [u8], u32)>,
    costs: &'a [SpreeMode],
}

/// What the chosen `picks` of a Spree or Tiered spell add to its cost.
pub(crate) fn mode_costs(effect: &Effect, picks: &[u8]) -> ManaCost {
    let mut cost = ManaCost::default();
    if let Effect::Spree { modes } | Effect::Tiered { modes } = effect {
        cost.symbols.extend(picks.iter().filter_map(|&i| modes.get(i as usize)).flat_map(|m| m.cost.symbols.iter().cloned()));
    }
    cost
}

/// `None` for a spell with no mode to announce here.
fn menu(effect: &Effect) -> Option<Menu<'_>> {
    match effect {
        Effect::ChooseMode(modes) => {
            Some(Menu { modes: modes.iter().collect(), min: 1, max: 1, repeats: false, prices: None, costs: &[] })
        }
        Effect::Spree { modes } | Effect::Tiered { modes } => Some(Menu {
            modes: modes.iter().map(|m| &m.effect).collect(),
            min: 1,
            max: if matches!(effect, Effect::Tiered { .. }) { 1 } else { modes.len() },
            repeats: false,
            prices: None,
            costs: modes,
        }),
        // "Choose X" is no mode at X = 0.
        Effect::ChooseModesCast { modes, min, max, allow_repeats } if *max > 0 => {
            Some(Menu {
                modes: modes.iter().collect(),
                min: *min as usize,
                max: *max as usize,
                repeats: *allow_repeats,
                prices: None,
                costs: &[],
            })
        }
        Effect::ChooseModesByPoints { modes, points, budget } => Some(Menu {
            modes: modes.iter().collect(),
            min: 0,
            max: *budget as usize,
            repeats: true,
            prices: Some((points, u32::from(*budget))),
            costs: &[],
        }),
        _ => None,
    }
}

/// CR 700.2a — does `effect` ask, as it is cast, for modes a plain cast can't name?
pub(crate) fn names_modes_as_cast(effect: &Effect) -> bool {
    !matches!(effect, Effect::ChooseMode(_)) && menu(effect).is_some()
}

/// Is there more to announce for `effect` than slot 0's target?
pub(crate) fn has_later_choices(effect: &Effect) -> bool {
    menu(effect).is_some() || effect.target_slot_count() > 1
}

impl GameState {
    /// The engine's own aim for `spell` cast by `player` with X = `x`; `None`
    /// when a required choice can't be made, so the cast can't happen.
    pub(crate) fn auto_cast_aim(&self, spell: &CardInstance, player: usize, x: u32) -> Option<CastAim> {
        self.auto_aim(spell, player, x, Paid::default())
    }

    /// [`Self::auto_cast_aim`] for a cast with the optional cost `action` names.
    pub(crate) fn auto_cast_aim_paid(&self, spell: &CardInstance, player: usize, x: u32, action: &GameAction) -> Option<CastAim> {
        self.auto_aim(spell, player, x, Paid::of(action))
    }

    /// `aim` with its last mode dropped and its targets named anew; `None` when no fewer will do.
    pub(crate) fn with_a_mode_less(&self, spell: &CardInstance, player: usize, x: u32, aim: &CastAim) -> Option<CastAim> {
        let least = menu(&spell.definition.effect)?.min.max(1);
        let (_, rest) = aim.picks.split_last().filter(|(_, rest)| rest.len() >= least)?;
        self.fill_targets(spell, player, x, rest.to_vec(), Paid::default())
    }

    fn auto_aim(&self, spell: &CardInstance, player: usize, x: u32, paid: Paid) -> Option<CastAim> {
        let def = spell.definition.arc();
        let effect = &def.effect;
        let picks = match menu(effect).filter(|_| !paid.entwined) {
            Some(m) => {
                let mut picks = Vec::new();
                while let Some(i) = self.modes_left(spell, player, &m, &picks, true).first().copied() {
                    picks.push(i);
                }
                if picks.len() < m.min {
                    return None;
                }
                picks
            }
            None => Vec::new(),
        };
        self.fill_targets(spell, player, x, picks, paid)
    }

    /// [`Self::auto_cast_aim`] for a seat that chooses: every mode and target is
    /// asked, the engine's pick leading. Outer `None` is a suspend; inner, a
    /// cast that can't happen.
    pub(crate) fn ask_cast_aim(
        &mut self,
        cursor: &mut usize,
        spell: &CardInstance,
        player: usize,
        x: u32,
        rerun: &Effect,
    ) -> Option<Option<CastAim>> {
        self.ask_cast_aim_paid(cursor, spell, player, x, None, rerun)
    }

    /// [`Self::ask_cast_aim`] with the optional cost `action` paid.
    pub(crate) fn ask_cast_aim_paid(
        &mut self,
        cursor: &mut usize,
        spell: &CardInstance,
        player: usize,
        x: u32,
        action: Option<&GameAction>,
        rerun: &Effect,
    ) -> Option<Option<CastAim>> {
        let paid = action.map(Paid::of).unwrap_or_default();
        let def = spell.definition.arc();
        let effect = &def.effect;
        if !self.asks_immediate_cast(player) || (!has_later_choices(effect) && paid.aims_as_printed()) {
            return self.ask_free_cast_target(cursor, spell, player, rerun).map(|t| Some(CastAim::at(t)));
        }
        let mut picks: Vec<u8> = Vec::new();
        if let Some(m) = menu(effect).filter(|_| !paid.entwined) {
            loop {
                let left = self.modes_left(spell, player, &m, &picks, false);
                if left.is_empty() {
                    if picks.len() < m.min {
                        return Some(None);
                    }
                    break;
                }
                let may_stop = picks.len() >= m.min;
                let pick = if left.len() == 1 && !may_stop {
                    0
                } else {
                    let mut texts: Vec<String> = left.iter().map(|&i| crate::server::view::mode_description(&m.modes[i as usize])).collect();
                    if may_stop {
                        // The engine stops where every mode left would hurt its caster.
                        let at = if self.modes_left(spell, player, &m, &picks, true).is_empty() { 0 } else { texts.len() };
                        texts.insert(at, "No more modes".into());
                        let prompt = format!("Choose another mode for {}?", def.name);
                        let i = self.ask_seat_option(cursor, player, prompt, spell.id, texts, rerun)?;
                        if i == at {
                            break;
                        }
                        i - usize::from(i > at)
                    } else {
                        let prompt = format!("Choose a mode for {}", def.name);
                        self.ask_seat_option(cursor, player, prompt, spell.id, texts, rerun)?
                    }
                };
                picks.push(left[pick]);
            }
        }
        let Some(auto) = self.fill_targets(spell, player, x, picks, paid) else { return Some(None) };
        let suggested: Vec<Target> = auto.target.iter().cloned().chain(auto.more.iter().cloned()).collect();
        let (mut targets, mut at): (Vec<Target>, usize) = (Vec::new(), 0);
        for group in groups(effect, auto.mode, &auto.picks, paid) {
            let slots = slots_of(group, paid);
            let lead = suggested.get(at..).unwrap_or_default();
            let mut named: Vec<Target> = Vec::new();
            let mut declined: Option<SelectionRequirement> = None;
            let slots = paid.kicks.filter(|_| group.targets_one_plus_kicks()).map_or(slots, |n| slots.min(n as usize + 1));
            while named.len() < slots && !self.past_cap(group, named.len(), x, spell.id, player) {
                let slot = named.len();
                let filter = group.target_filter_for_slot_in_mode_kicked(slot as u8, None, paid.kicked).cloned();
                if slot > 0 && filter.is_none() {
                    break;
                }
                // "Up to three target creatures": one no ends the run.
                if filter.is_some() && filter == declined {
                    named.push(TARGET_HOLE);
                    continue;
                }
                let optional = group.target_slot_optional_x(slot as u8, None, x);
                let auto = lead.get(slot).filter(|t| !is_hole(t));
                let mut legal = self.slot_candidates(spell, group, slot, player, x, &named, paid.kicked);
                // A headless-minded seat stops where the engine's fill does.
                if legal.is_empty() || (optional && auto.is_none() && !self.players[player].manual_mana) {
                    if !optional && slot > 0 {
                        return Some(None);
                    }
                    declined = filter;
                    named.push(TARGET_HOLE);
                    continue;
                }
                if let Some(i) = auto.and_then(|a| legal.iter().position(|t| t == a)) {
                    legal[..=i].rotate_right(1);
                }
                let prompt = if at + slot == 0 {
                    format!("Choose a target for {}", def.name)
                } else {
                    format!("Choose another target for {}", def.name)
                };
                match self.ask_seat_target_maybe_logged(cursor, player, prompt, spell.id, legal, rerun, optional)? {
                    Some(t) => named.push(t),
                    None => {
                        declined = filter;
                        named.push(TARGET_HOLE);
                    }
                }
            }
            named.resize(slots, TARGET_HOLE);
            targets.append(&mut named);
            at += slots;
        }
        Some(Some(CastAim::with_targets(auto.mode, auto.picks, targets)))
    }

    /// The modes `spell` may still take after `picks`, the better ones first: a
    /// mode with no legal target can't be chosen (CR 700.2a), one that could only
    /// hit the caster's own permanent comes last — and not at all in `keen`,
    /// once the minimum is met.
    fn modes_left(&self, spell: &CardInstance, player: usize, m: &Menu, picks: &[u8], keen: bool) -> Vec<u8> {
        if picks.len() >= m.max {
            return Vec::new();
        }
        let price = |i: u8| m.prices.map_or(0, |(p, _)| p.get(i as usize).copied().map_or(0, u32::from));
        let spent: u32 = picks.iter().map(|&i| price(i)).sum();
        let mut left: Vec<(bool, u32, u8)> = Vec::new();
        for (i, mode) in m.modes.iter().enumerate() {
            let i = i as u8;
            if (!m.repeats && picks.contains(&i))
                || m.prices.is_some_and(|(_, budget)| price(i) == 0 || spent + price(i) > budget)
            {
                continue;
            }
            let mut sour = false;
            if mode.requires_target() && !mode.target_slot_optional(0, None) {
                let Some(t) = self.auto_target_for_spell_effect(spell, mode, player) else { continue };
                sour = !mode.prefers_friendly_target()
                    && matches!(t, Target::Permanent(id) if self.battlefield_find(id).is_some_and(|c| c.controller == player));
            }
            // A mode already taken comes after the fresh ones.
            left.push((sour || picks.contains(&i), u32::MAX - price(i), i));
        }
        // An additional cost is one the caster can pay beside those already taken.
        if !m.costs.is_empty() {
            left.retain(|&(.., i)| {
                let mut owed = ManaCost::default();
                for &i in picks.iter().chain([&i]) {
                    owed.symbols.extend(m.costs[i as usize].cost.symbols.iter().cloned());
                }
                self.could_pay_cost(player, &owed)
            });
        }
        left.sort_unstable();
        if keen && picks.len() >= m.min.max(1) {
            left.retain(|&(late, ..)| !late);
        }
        left.into_iter().map(|(.., i)| i).collect()
    }

    /// Targets for every slot `picks` (or a non-modal body) declares.
    fn fill_targets(&self, spell: &CardInstance, player: usize, x: u32, mut picks: Vec<u8>, paid: Paid) -> Option<CastAim> {
        let def = spell.definition.arc();
        let effect = &def.effect;
        // Printed order, as the modes resolve and take their slots.
        picks.sort_unstable();
        let mode = match effect {
            Effect::ChooseMode(_) if !paid.entwined => picks.pop().map(usize::from),
            _ => None,
        };
        let mut targets: Vec<Target> = Vec::new();
        for group in groups(effect, mode, &picks, paid) {
            let mut named = self.fill_group(spell, group, player, x, paid)?;
            named.resize(named.len().max(slots_of(group, paid)), TARGET_HOLE);
            targets.append(&mut named);
        }
        Some(CastAim::with_targets(mode, picks, targets))
    }

    fn fill_group(&self, spell: &CardInstance, group: &Effect, player: usize, x: u32, paid: Paid) -> Option<Vec<Target>> {
        if group.target_slot_count() <= 1 && !paid.kicked {
            let t = self.auto_target_for_spell_effect(spell, group, player);
            return match t {
                None if !group.target_slot_optional_x(0, None, x) => None,
                t => Some(t.into_iter().collect()),
            };
        }
        let (first, rest) =
            self.auto_targets_for_effect_all_slots_x(group, player, None, paid.kicked, Some(spell.id), Some(x));
        let mut named: Vec<Target> = match first {
            None if rest.is_empty() => Vec::new(),
            first => std::iter::once(first.unwrap_or(TARGET_HOLE)).chain(rest).collect(),
        };
        let required = group.required_target_slots(None, x, paid.kicked).map_or(0, usize::from);
        if let Some(n) = paid.kicks.filter(|_| group.targets_one_plus_kicks()) {
            named.truncate(n as usize + 1);
        }
        for slot in 0..named.len().max(required) {
            let fine = named
                .get(slot)
                .is_some_and(|t| if is_hole(t) { slot >= required } else { self.spell_target_legal(spell, player, t).is_ok() });
            if fine {
                continue;
            }
            // A pick the spell's own colour or type can't reach, or none at all.
            let taken: Vec<Target> = named.iter().enumerate().filter(|&(i, _)| i != slot).map(|(_, t)| t.clone()).collect();
            let other = self
                .slot_candidates(spell, group, slot, player, x, &named[..slot.min(named.len())], paid.kicked)
                .into_iter()
                .find(|t| !taken.contains(t));
            let t = match other {
                Some(t) => t,
                None if slot >= required => TARGET_HOLE,
                None => return None,
            };
            if slot < named.len() {
                named[slot] = t;
            } else {
                named.push(t);
            }
        }
        Some(named)
    }

    /// CR 601.2d — a divided amount known now, and a paid X, cap the slots.
    pub(crate) fn past_cap(&self, group: &Effect, slot: usize, x: u32, spell: CardId, player: usize) -> bool {
        group.slot_past_x_cap(slot as u8, x)
            || group.divided_total().is_some_and(|v| {
                let ctx = crate::game::EffectContext::for_ability(spell, player, None);
                let n = self.evaluate_value(v, &ctx);
                n > 0 && slot >= n as usize
            })
    }

    /// Every legal target for `slot` of `group` after `named`, the slots before it.
    #[allow(clippy::too_many_arguments)]
    fn slot_candidates(
        &self,
        spell: &CardInstance,
        group: &Effect,
        slot: usize,
        player: usize,
        x: u32,
        named: &[Target],
        kicked: bool,
    ) -> Vec<Target> {
        let filter = group.target_filter_for_slot_in_mode_kicked(slot as u8, None, kicked);
        let mut out = match filter {
            None if slot > 0 => return Vec::new(),
            None => self.enumerate_legal_targets_with_source(group, player, Some(spell.id)),
            Some(f) => {
                let f = f.resolve_x(x);
                let offboard = group.offboard_target_scope(&f);
                let mut out = self.legal_targets_for_filter_scoped(&f, true, player, Some(spell.id), offboard);
                let filled: Vec<Option<Target>> = named.iter().map(|t| (!is_hole(t)).then(|| t.clone())).collect();
                out.retain(|t| self.cross_slot_targets_ok(&f, t, &filled));
                out
            }
        };
        // CR 601.2c — one "target" word names different objects.
        let one_word = |j: usize| {
            group.target_filter_for_slot_in_mode_kicked(j as u8, None, kicked) == filter
                || group.distinct_target_range(None).is_some_and(|(first, n)| {
                    let within = |s: usize| s >= usize::from(first) && s < usize::from(first) + usize::from(n);
                    within(j) && within(slot)
                })
        };
        let side = |t: &Target| match t {
            Target::Player(p) => Some(*p),
            Target::Permanent(id) => self.battlefield_find(*id).map(|c| c.controller),
        };
        let per_seat = group.per_opponent_targets(None);
        out.retain(|t| {
            *t != Target::Permanent(spell.id)
                && self.spell_target_legal(spell, player, t).is_ok()
                && !named
                    .iter()
                    .enumerate()
                    .any(|(j, n)| !is_hole(n) && ((n == t && one_word(j)) || (per_seat && side(n) == side(t))))
        });
        out
    }
}

/// How many slots `group` declares, one at least: kicked, it may have more.
fn slots_of(group: &Effect, paid: Paid) -> usize {
    let kicked = paid.kicked.then(|| (0..32u8).rev().find(|&s| group.target_filter_for_slot_in_mode_kicked(s, None, true).is_some()));
    kicked.flatten().map_or(0, |s| usize::from(s) + 1).max(group.target_slot_count()).max(1)
}

/// The effects that own the spell's target slots, in slot order.
fn groups<'a>(effect: &'a Effect, mode: Option<usize>, picks: &[u8], paid: Paid) -> Vec<&'a Effect> {
    let all: Vec<&Effect> = if let (true, Effect::ChooseMode(modes) | Effect::ChooseModesCast { modes, .. } | Effect::ChooseN { modes, .. }) =
        (paid.entwined, effect)
    {
        modes.iter().collect()
    } else if picks.is_empty() {
        vec![effect.targeting_view(mode)]
    } else {
        picks.iter().filter_map(|&i| crate::game::spree_targets::cast_mode(effect, i)).collect()
    };
    all.into_iter().filter(|e| e.requires_target()).collect()
}
