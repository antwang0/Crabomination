//! CR 614 — "it produces [mana] instead of any other type": a land tapped for
//! mana makes as much as it would, of another type (Infernal Darkness, Naked
//! Singularity, Pulse of Llanowar, Deep Water, Pale Moon, Hall of Gemstone,
//! Quarum Trench Gnomes). "Instead of any other type *and amount*"
//! (Contamination, Harvest Mage) is the `AddMana` arm's own.

use super::effects::EffectContext;
use super::types::{GameError, GameEvent, LandManaOutput, Target};
use super::GameState;
use crate::card::{CardId, CardInstance, LandType, SelectionRequirement};
use crate::effect::{Effect, ManaPayload, PlayerRef, StaticEffect};
use crate::mana::{Color, ColorSet};

/// Which of the land's mana changes.
#[derive(Clone, Copy, PartialEq)]
enum Takes {
    Any,
    Colored,
    Only(Color),
}

/// What it becomes: one of these colors, whichever its player chooses.
#[derive(Clone, Copy, PartialEq)]
enum Makes {
    Color(ColorSet),
    Colorless,
}

fn one(c: Color) -> Makes {
    Makes::Color(ColorSet::single(c))
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) struct LandManaSwap(Takes, Makes);

impl GameState {
    /// The replacement `player`'s tap of `land` meets. Of several, any (CR 616.1:
    /// the player orders them, and the last wins; a Plains Swamp under Naked
    /// Singularity makes either color, ruling 2004-10-04).
    pub(crate) fn land_mana_swap(&self, land: &CardInstance, player: usize) -> Option<LandManaSwap> {
        let statics = self.board_has_mana_static() || self.command_zone_sources().next().is_some();
        let turn = self.players[player].lands_produce_color_this_turn;
        if !statics && turn.is_none() && self.land_mana_replacements_this_turn.is_empty() {
            return None;
        }
        let is = |t: LandType| {
            self.evaluate_requirement_static(
                &SelectionRequirement::HasLandType(t),
                &Target::Permanent(land.id),
                player,
                None,
            )
        };
        let mut found: Vec<LandManaSwap> = Vec::new();
        if let Some(c) = turn {
            let spares = self.players[player].lands_produce_color_spares_colorless;
            found.push(LandManaSwap(if spares { Takes::Colored } else { Takes::Any }, one(c)));
        }
        if statics {
            for c in self.rule_sources() {
                for sa in self.live_statics(c) {
                    match &sa.effect {
                        StaticEffect::LandsProduceTypeInstead(rows) => {
                            for (_, to) in rows.iter().filter(|(t, _)| t.is_none_or(is)) {
                                found.push(LandManaSwap(Takes::Any, to.map_or(Makes::Colorless, one)));
                            }
                        }
                        StaticEffect::YourBasicLandsProduceAnyColorInstead
                            if c.controller == player && land.definition.is_basic() =>
                        {
                            found.push(LandManaSwap(Takes::Any, Makes::Color(ColorSet::all())));
                        }
                        _ => {}
                    }
                }
            }
        }
        for r in &self.land_mana_replacements_this_turn {
            let takes = match r.output {
                LandManaOutput::Colorless => Takes::Any,
                LandManaOutput::ColorlessForColor(c) => Takes::Only(c),
                LandManaOutput::ColorOfChoice => continue,
            };
            if r.applies_to(land, player) && r.land_type.is_none_or(is) {
                found.push(LandManaSwap(takes, Makes::Colorless));
            }
        }
        let colors: Vec<Color> = Color::ALL
            .into_iter()
            .filter(|c| found.iter().any(|s| s.0 == Takes::Any && matches!(s.1, Makes::Color(set) if set.contains(c))))
            .collect();
        if found.len() > 1 && !colors.is_empty() {
            return Some(LandManaSwap(Takes::Any, Makes::Color(ColorSet::from_iter(colors))));
        }
        found.first().copied()
    }

    /// Run a land's mana `pool` for `player`, then retype what it added.
    pub(crate) fn add_land_mana_retyped(
        &mut self,
        pool: &ManaPayload,
        player: usize,
        swap: LandManaSwap,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
    ) -> Result<(), GameError> {
        let before = self.players[player].mana_pool.clone();
        let mark = events.len();
        let LandManaSwap(takes, makes) = swap;
        self.scratch.land_mana_retyping = true;
        // Every type gives way: a question about which is moot.
        let plain = match pool {
            ManaPayload::AnyOneColor(v) if takes == Takes::Any => Some(ManaPayload::Colorless(v.clone())),
            _ => None,
        };
        let add = Effect::AddMana { who: PlayerRef::Seat(player), pool: plain.unwrap_or_else(|| pool.clone()) };
        let out = self.run_effect(&add, ctx, events);
        self.scratch.land_mana_retyping = false;
        out?;
        let to = match makes {
            Makes::Colorless => None,
            Makes::Color(set) => {
                let legal: Vec<Color> = Color::ALL.into_iter().filter(|c| set.contains(c)).collect();
                match legal[..] {
                    [only] => Some(only),
                    _ => Some(self.chosen_mana_color(player, &legal, ctx.source)),
                }
            }
        };
        let taken = |c: Option<Color>| match takes {
            Takes::Any => true,
            Takes::Colored => c.is_some(),
            Takes::Only(only) => c == Some(only),
        };
        self.players[player].mana_pool.retype_since(&before, taken, to);
        for e in &mut events[mark..] {
            let (c, source) = match e {
                GameEvent::ManaAdded { player: p, color, source } if *p == player => (Some(*color), *source),
                GameEvent::ColorlessManaAdded { player: p, source } if *p == player => (None, *source),
                _ => continue,
            };
            if taken(c) {
                *e = match to {
                    Some(color) => GameEvent::ManaAdded { player, color, source },
                    None => GameEvent::ColorlessManaAdded { player, source },
                };
            }
        }
        Ok(())
    }

    /// Is a "tapped for two or more mana" damper out (Damping Sphere)?
    pub(crate) fn multi_mana_lands_damped(&self) -> bool {
        self.board_has_mana_static()
            && self.battlefield.iter().any(|c| {
                self.live_statics(c)
                    .iter()
                    .any(|sa| matches!(sa.effect, StaticEffect::LandsTappedForTwoOrMoreMakeOneColorless))
            })
    }

    /// Run a land's mana `pool` for `player`; two or more become one {C}.
    pub(crate) fn add_land_mana_damped(
        &mut self,
        pool: &ManaPayload,
        player: usize,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
    ) -> Result<(), GameError> {
        let before = self.players[player].mana_pool.clone();
        let mark = events.len();
        self.scratch.land_mana_retyping = true;
        let add = Effect::AddMana { who: PlayerRef::Seat(player), pool: pool.clone() };
        let out = self.run_effect(&add, ctx, events);
        self.scratch.land_mana_retyping = false;
        out?;
        if self.players[player].mana_pool.total() >= before.total() + 2 {
            self.players[player].mana_pool = before;
            self.players[player].mana_pool.add_colorless(1);
            events.truncate(mark);
            events.push(GameEvent::ColorlessManaAdded { player, source: ctx.source });
        }
        Ok(())
    }

    /// The type every tap of `land` makes under what replaces it now, for the
    /// auto-payer: `None` when nothing does, or only for some of its mana.
    fn retyped_land_output(&self, land: &CardInstance, player: usize, all: Option<Color>) -> Option<Makes> {
        if let Some(c) = all {
            return Some(one(c));
        }
        if self.multi_mana_lands_damped()
            && land.definition.activated_abilities.iter().find(|a| super::actions::is_free_mana_tap(a)).is_some_and(|a| {
                match &a.effect {
                    Effect::AddMana { pool: ManaPayload::Colors(c), .. } => c.len() > 1,
                    Effect::AddMana {
                        pool: ManaPayload::Colorless(v) | ManaPayload::AnyOneColor(v) | ManaPayload::OfColor(_, v), ..
                    } => self.evaluate_value(v, &EffectContext::for_ability(land.id, player, None)) > 1,
                    _ => false,
                }
            })
        {
            return Some(Makes::Colorless);
        }
        let LandManaSwap(takes, makes) = self.land_mana_swap(land, player)?;
        let colorless_only = || {
            land.definition.activated_abilities.iter().all(|a| {
                !matches!(&a.effect, Effect::AddMana { pool, .. } if !matches!(pool, ManaPayload::Colorless(_)))
            })
        };
        (takes == Takes::Any || takes == Takes::Colored && !colorless_only()).then_some(makes)
    }

    /// CR 106.12b / 614 — with lands' mana replaced, tap them for the pips they
    /// now pay and then the generic: the source picks after this read printed
    /// colors, so {B} off an Island under Contamination went unpaid.
    pub(super) fn auto_tap_retyped_lands(
        &mut self,
        player: usize,
        cost: &crate::mana::ManaCost,
        only: Option<&crate::fxhash::HashSet<CardId>>,
        events: &mut Vec<GameEvent>,
    ) {
        if !self.board_has_mana_static()
            && self.players[player].lands_produce_color_this_turn.is_none()
            && self.land_mana_replacements_this_turn.is_empty()
        {
            return;
        }
        let all = self.contaminated_land_color();
        let mut lands: Vec<(CardId, usize, Makes)> = self
            .battlefield
            .iter()
            .filter(|c| {
                c.controller == player
                    && !c.tapped
                    && c.definition.is_land()
                    && only.is_none_or(|o| o.contains(&c.id))
            })
            .filter_map(|c| {
                let i = c.definition.activated_abilities.iter().position(super::actions::is_free_mana_tap)?;
                Some((c.id, i, self.retyped_land_output(c, player, all)?))
            })
            .collect();
        while !lands.is_empty() {
            let (need, generic) = super::actions::mana_deficit(&self.players[player].mana_pool, cost);
            let pays = |m: Makes| match m {
                Makes::Color(set) => {
                    Color::ALL.into_iter().find(|c| set.contains(c) && need[super::actions::color_index(*c)] > 0)
                }
                Makes::Colorless => None,
            };
            let choices = |m: Makes| match m {
                Makes::Color(set) => Color::ALL.into_iter().filter(|c| set.contains(c)).count(),
                Makes::Colorless => 0,
            };
            // The land with the fewest choices first; a flexible one is no
            // reason to skip the ordinary pick for the generic.
            let pick = (0..lands.len())
                .filter(|&i| pays(lands[i].2).is_some())
                .min_by_key(|&i| choices(lands[i].2))
                .or_else(|| lands.iter().position(|l| generic > 0 && choices(l.2) < 2));
            let Some(at) = pick else { return };
            let (id, i, makes) = lands.remove(at);
            let named = pays(makes).filter(|_| choices(makes) > 1);
            if let Some(c) = named {
                let answer = crate::decision::ScriptedDecider::new([crate::decision::DecisionAnswer::Color(c)]);
                let prev = std::mem::replace(&mut self.decider, Box::new(answer));
                let _ = self.activate_mana_source_into(id, i, None, events);
                self.decider = prev;
            } else {
                let _ = self.activate_mana_source_into(id, i, None, events);
            }
        }
    }

    /// The color every land's mana becomes, "any other type and amount" (Contamination).
    pub(crate) fn contaminated_land_color(&self) -> Option<Color> {
        if !self.board_has_mana_static() {
            return None;
        }
        self.battlefield.iter().flat_map(|c| self.live_statics(c)).find_map(|sa| match sa.effect {
            StaticEffect::LandsProduceColorInstead(color) => Some(color),
            _ => None,
        })
    }
}
