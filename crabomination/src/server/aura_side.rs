//! Which side of the table an Aura is for, read off all it gives its host. The older test
//! ([`super::bot::is_beneficial_aura`], which the duel bots keep) knows a net bonus and a few keywords, so a pod's
//! bots put Presence of Gond, Commander's Authority and Spawning Grounds on an opponent's permanents.

use super::bot::EvalWeights;
use crate::card::{CardDefinition, CardInstance, ConditionalEquipBonus, CounterType, EnchantmentSubtype, EquipBonus, Keyword, SelectionRequirement as R};
use crate::effect::{ActivatedAbility, Effect, PlayerRef, Selector, StaticEffect as S, TriggeredAbility};
use crate::game::{GameState, Target};

/// "Base power and toughness 8/8" (Gigantiform) is for one's own creature; 0/2 is for theirs.
const BIG: i32 = 10;

/// What it does for its host, summed over its parts.
#[derive(Default)]
struct Side {
    helps: bool,
    hurts: bool,
    net: i32,
}

impl Side {
    fn is(&mut self, good: bool) {
        self.helps |= good;
        self.hurts |= !good;
    }

    /// A toughness down kills or cripples whatever the power does (Boon of Emrakul, Immolation).
    fn stats(&mut self, power: i32, toughness: i32) {
        self.net += power + toughness;
        if (power, toughness) != (0, 0) {
            self.is(toughness >= 0 && power + toughness > 0);
        }
    }

    fn keywords(&mut self, keywords: &[Keyword]) {
        for k in keywords {
            let theirs = matches!(
                k,
                Keyword::Phasing
                    | Keyword::CantBlockCreatureType(_)
                    | Keyword::CantBlockAuraControllers
                    | Keyword::CantAttackAuraController
                    | Keyword::CantAttackOrBlockUnlessPayPerCardInEnchanterHand
            );
            self.is(!theirs && Effect::keyword_is_friendly(k));
        }
    }

    /// An ability the host has: its controller's to use, and to suffer.
    fn granted(&mut self, trigger: &Effect) {
        self.is(!costs_its_controller(trigger));
    }

    fn bonus(&mut self, b: &EquipBonus) {
        self.stats(b.power, b.toughness);
        self.stats(b.during_your_turn_pt.0, b.during_your_turn_pt.1);
        if let Some((p, t, _)) = &b.conditional_pt {
            self.stats(*p, *t);
        }
        if let Some(s) = &b.scale {
            self.stats(s.per_power, s.per_toughness);
        }
        self.keywords(&b.keywords);
        self.keywords(&b.during_your_turn_keywords);
        self.hurts |= b.remove_abilities
            || !b.remove_keywords.is_empty()
            || !b.remove_card_types.is_empty()
            || b.set_base_pt.is_some_and(|(p, t)| p + t < BIG)
            || b.set_card_types.is_some()
            || b.set_land_types.is_some();
        self.helps |= b.untargetable_by_opponents || !b.activated_abilities.is_empty() || b.set_base_pt.is_some_and(|(p, t)| p + t >= BIG);
        for t in &b.triggered_abilities {
            self.granted(&t.effect);
        }
        for c in &b.conditional {
            self.stats(c.power, c.toughness);
            self.keywords(&c.keywords);
            self.hurts |= c.set_base_pt.is_some();
            self.helps |= !c.activated_abilities.is_empty();
        }
    }

    fn of_static(&mut self, s: &S) {
        match s {
            S::WhileCondition { inner, .. } | S::WhileYourTurn { inner } | S::WhileNotYourTurn { inner } => self.of_static(inner),
            S::PumpPT { applies_to, power, toughness } if on_host(applies_to) => self.stats(*power, *toughness),
            S::GrantKeyword { applies_to, keyword } if on_host(applies_to) => self.keywords(std::slice::from_ref(keyword)),
            S::GrantActivatedAbility { applies_to, .. } if on_host(applies_to) => self.helps = true,
            S::GrantTriggeredAbility { filter: R::IsHostOfSource, ability } => self.granted(&ability.effect),
            S::GrantProtectionFromChosenColor { applies_to } if on_host(applies_to) => self.helps = true,
            S::AnthemForFilterIf { filter, power, toughness, keywords, .. } if of_host(filter) => {
                self.stats(*power, *toughness);
                self.keywords(keywords);
            }
            S::UntapAttachedEachUntapStep
            | S::PreventAllDamageToEnchanted
            | S::PreventDamageToAttached { .. }
            | S::HostControllerNoMaximumHandSize => self.helps = true,
            S::ControlEnchanted
            | S::AttachedIsGoaded
            | S::PreventUntap { .. }
            | S::SetBasePowerForMatching { .. }
            | S::PreventAllDamageByEnchanted
            | S::PreventAllDamageToAndFromEnchanted
            | S::PreventAllCombatDamageToAndFromEnchanted => self.hurts = true,
            _ => {}
        }
    }

    /// The Aura's own trigger: Mantle of Leadership pumps its host, Invocation of Saint Traft arms its attack, and
    /// Nettlevine Blight does it in.
    fn own(&mut self, t: &TriggeredAbility) {
        self.hurts |= t.effect.any_nested(&|e| match e {
            Effect::SacrificeSelected { what } | Effect::Destroy { what } | Effect::Exile { what } | Effect::Tap { what } => on_host(what),
            Effect::PumpPT { what, power, toughness, .. } => {
                on_host(what) && !(Effect::value_is_non_negative(power) && Effect::value_is_non_negative(toughness))
            }
            Effect::AddCounter { what, kind: CounterType::MinusOneMinusOne | CounterType::Stun, .. } => on_host(what),
            Effect::LoseLife { who: Selector::Player(PlayerRef::ControllerOf(of)), .. }
            | Effect::DealDamage { to: Selector::Player(PlayerRef::ControllerOf(of)), .. } => on_host(of),
            _ => false,
        });
        self.helps |= gives_the_host(&t.effect);
    }

    /// The Aura's own button, which its controller pays for: "{W}: Enchanted creature gets +1/+1" (Blessing).
    fn button(&mut self, a: &ActivatedAbility) {
        self.helps |= gives_the_host(&a.effect);
    }
}

/// "Enchanted creature gets +1/+1", regenerates, gains flying or landwalk; or its attack brings an attacker along.
fn gives_the_host(e: &Effect) -> bool {
    e.any_nested(&|e| match e {
        Effect::PumpPT { what, power, toughness, .. } => {
            on_host(what) && Effect::value_is_non_negative(power) && Effect::value_is_non_negative(toughness)
        }
        Effect::Regenerate { what } => on_host(what),
        Effect::GrantKeyword { what, keyword, .. } => on_host(what) && Effect::keyword_is_friendly(keyword),
        Effect::GrantChosenTypeLandwalk { what, .. } => on_host(what),
        Effect::CreateTokenAttacking { .. } => true,
        _ => false,
    })
}

/// "Enchanted creature", or "enchanted creature, if it's white".
fn of_host(f: &R) -> bool {
    match f {
        R::IsHostOfSource => true,
        R::And(a, b) => of_host(a) || of_host(b),
        _ => false,
    }
}

fn on_host(s: &Selector) -> bool {
    matches!(s, Selector::AttachedTo(h) if matches!(**h, Selector::This))
}

/// "You lose 1 life", "sacrifice this creature", "target opponent gains control of this creature".
fn costs_its_controller(e: &Effect) -> bool {
    let you = |s: &Selector| match s {
        Selector::You | Selector::Player(PlayerRef::You) => true,
        Selector::Player(PlayerRef::ControllerOf(of)) => matches!(**of, Selector::This | Selector::TriggerSource) || on_host(of),
        _ => false,
    };
    e.any_nested(&|e| match e {
        Effect::LoseLife { who, .. } => you(who),
        Effect::DealDamage { to, .. } | Effect::DealDamageFrom { to, .. } => you(to),
        Effect::Destroy { what } => matches!(what, Selector::This),
        Effect::SacrificeSource | Effect::SacrificeSelected { .. } | Effect::GainControl { to: Some(_), .. } => true,
        _ => false,
    })
}

/// Nothing here but harm, or an ability that doesn't make up for it (Hold for Ransom's {7} under "can't attack or block").
/// A bonus with a catch is still a bonus (Gnarled Scarhide's +2/+1 and "can't block").
pub(crate) fn is_a_curse(def: &CardDefinition) -> bool {
    let side = side_of(def);
    side.hurts && side.net <= 0 || def.static_abilities.iter().any(|s| matches!(s.effect, S::ControlEnchanted))
}

fn side_of(def: &CardDefinition) -> Side {
    let mut side = Side::default();
    if let Some(b) = &def.equipped_bonus {
        side.bonus(b);
    }
    for s in def.static_abilities.iter() {
        side.of_static(&s.effect);
    }
    for a in def.activated_abilities.iter() {
        side.button(a);
    }
    for t in def.triggered_abilities.iter() {
        side.own(t);
    }
    side
}

/// An Aura its host's controller is glad of, with nothing in it they aren't: one that is both (Phyrexian Boon) turns
/// on the host: [`split_host`].
pub(crate) fn is_a_boon(def: &CardDefinition) -> bool {
    if !def.subtypes.enchantment_subtypes.contains(&EnchantmentSubtype::Aura)
        || def.effect.primary_target_filter().is_some_and(|f| f.mentions_controlled_by_opponent())
    {
        return false;
    }
    let side = side_of(def);
    side.helps && !side.hurts
}

/// An Aura that helps some hosts and cripples the rest (Bonds of Faith, Serra's Boon, Clutch of Undeath): what each legal
/// creature would gain or lose, ours counted for us and theirs against them. `None` for any other Aura; `Some(None)` when
/// no host is worth it.
pub(super) fn split_host(state: &GameState, seat: usize, aura: &CardInstance, w: &EvalWeights) -> Option<Option<Target>> {
    let def = &aura.definition;
    let parts = &def.equipped_bonus.as_ref()?.conditional;
    let good = |c: &ConditionalEquipBonus| {
        let mut side = Side::default();
        side.stats(c.power, c.toughness);
        side.keywords(&c.keywords);
        side.hurts |= c.set_base_pt.is_some();
        side.helps && !side.hurts
    };
    if !def.subtypes.enchantment_subtypes.contains(&EnchantmentSubtype::Aura)
        || !parts.iter().any(good)
        || parts.iter().all(good)
    {
        return None;
    }
    let filter = def.effect.primary_target_filter();
    let matches = |f: &R, c: &CardInstance| state.evaluate_requirement_static(f, &Target::Permanent(c.id), seat, Some(aura.id));
    let best = state
        .battlefield
        .iter()
        .filter(|c| state.computed_is_creature(c) && filter.is_none_or(|f| matches(f, c)))
        .filter_map(|c| {
            let ours = state.same_team(c.controller, seat);
            let on = |g: bool| parts.iter().any(|p| good(p) == g && matches(&p.host_filter, c));
            (on(ours) && !on(!ours)).then(|| (super::bot::permanent_value(state, c.id, w), c.id))
        })
        .max_by_key(|&(value, id)| (value, std::cmp::Reverse(id)));
    Some(best.map(|(_, id)| Target::Permanent(id)))
}
