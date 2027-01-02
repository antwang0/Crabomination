//! CR 602.5 — the activation locks for non-mana abilities activated outside
//! `activate_ability`: equip, crew, saddle, reconfigure and loyalty abilities
//! (battlefield sources), cycling, landcycling, ninjutsu and discard abilities
//! (hand sources). `activate_ability_inner` keeps its own copy of each gate.

use super::{GameError, GameState};
use crate::card::{CardId, CardInstance, CardType, Keyword, KeywordSlice};
use crate::effect::StaticEffect;

impl GameState {
    /// CR 605.1a — does `src`'s live static `e` stop every activated ability of the
    /// permanent `c`, mana abilities too, for its controller? What the mana
    /// walkers leave out (`GrantScan::locked`), so the payer and the bot count
    /// no source `activate_ability` refuses.
    pub(crate) fn static_locks_mana_of(&self, src: &CardInstance, e: &StaticEffect, c: &CardInstance) -> bool {
        let is = |t: CardType| self.computed_has_card_type(c, t);
        let theirs = || self.reaches_foe(src.controller, c.controller);
        match e {
            StaticEffect::NamedSourcesAbilitiesCantBeActivatedInclMana => src
                .cold_any(|k| k.named_card.as_deref().is_some_and(|n| crate::card::name_has(c.battlefield_name(), n))),
            StaticEffect::ArtifactActivatedAbilitiesLockedInclMana => is(CardType::Artifact),
            StaticEffect::CreatureActivatedAbilitiesLockedInclMana => self.computed_is_creature(c),
            StaticEffect::OpponentsCantActivateArtifactAbilities => theirs() && is(CardType::Artifact),
            StaticEffect::OpponentsCreatureAbilitiesLocked => theirs() && self.computed_is_creature(c),
            StaticEffect::OpponentsCantActDuringYourTurn => {
                self.on_active_team(src.controller)
                    && !self.on_active_team(c.controller)
                    && [CardType::Artifact, CardType::Creature, CardType::Enchantment].into_iter().any(is)
            }
            _ => false,
        }
    }

    /// `Err` when seat `p` can't activate a non-mana ability of `source` (on
    /// the battlefield, or a card in `p`'s hand) because of a lock: the
    /// seat's own (Abeyance, Sen Triplets, Overwhelming Splendor, Hand to
    /// Hand), the source's name (Pithing Needle, Phyrexian Revoker), a
    /// per-permanent lock (Interdict, Scheming Fence, detain, Arrest), or a
    /// type lock on permanents (Null Rod, Karn, Cursed Totem, Linvala, Grand
    /// Abolisher). Type locks read permanents only (CR 109.2).
    pub(crate) fn nonmana_activation_lock(&self, p: usize, source: CardId) -> Result<(), GameError> {
        let locked = Err(GameError::AbilitySuppressedByNamedCard);
        if self.players.get(p).is_some_and(|pl| pl.cant_activate_nonmana_abilities_this_turn)
            || self.combat_spell_lock_active()
            || self.abilities_locked_this_turn.contains(&source)
        {
            return locked;
        }
        let perm = self.battlefield.find_by_id(source);
        let name = match perm {
            Some(c) => c.battlefield_name(),
            // In a hand, or (commander ninjutsu, CR 702.49d) the command zone.
            None => match self.players.get(p).and_then(|pl| pl.hand.iter().chain(pl.command.iter()).find(|c| c.id == source)) {
                Some(c) => c.definition.name,
                None => return Ok(()),
            },
        };
        let ace = |c: &crate::card::CardInstance| {
            [CardType::Artifact, CardType::Creature, CardType::Enchantment]
                .into_iter()
                .any(|t| self.computed_has_card_type(c, t))
        };
        for c in self.battlefield.iter() {
            if c.definition.static_abilities.is_empty() {
                continue;
            }
            let hit = self.live_statics(c).iter().any(|sa| match sa.effect {
                StaticEffect::EnchantedPlayerCantActivateNonManaAbilities => c.attached_to_player == Some(p),
                StaticEffect::NamedSourcesAbilitiesCantBeActivated
                | StaticEffect::NamedSourcesAbilitiesCantBeActivatedInclMana => {
                    c.cold_any(|k| k.named_card.as_deref().is_some_and(|n| crate::card::name_has(name, n)))
                }
                StaticEffect::ChosenPermanentAbilitiesCantBeActivated => c.chosen_permanent == Some(source),
                StaticEffect::ArtifactActivatedAbilitiesLocked
                | StaticEffect::ArtifactActivatedAbilitiesLockedInclMana => {
                    perm.is_some_and(|s| self.computed_has_card_type(s, CardType::Artifact))
                }
                StaticEffect::CreatureActivatedAbilitiesLocked
                | StaticEffect::CreatureActivatedAbilitiesLockedInclMana => {
                    perm.is_some_and(|s| self.computed_is_creature(s))
                }
                StaticEffect::OpponentsCantActivateArtifactAbilities => {
                    self.reaches_foe(c.controller, p)
                        && perm.is_some_and(|s| self.computed_has_card_type(s, CardType::Artifact))
                }
                StaticEffect::OpponentsCreatureAbilitiesLocked => perm.is_some_and(|s| {
                    self.reaches_foe(c.controller, s.controller) && self.computed_is_creature(s)
                }),
                StaticEffect::OpponentsCantActDuringYourTurn => {
                    self.on_active_team(c.controller)
                        && !self.on_active_team(p)
                        && perm.is_some_and(ace)
                }
                _ => false,
            });
            if hit {
                return locked;
            }
        }
        if let Some(s) = perm {
            if s.detained_by.is_some() {
                return locked;
            }
            let kw_lock = self.ability_lock_possible_on(s, &Keyword::CantActivateAbilities)
                || self.ability_lock_possible_on(s, &Keyword::CantActivateNonManaAbilities);
            if kw_lock
                && self.computed_permanent(source).is_some_and(|cp| {
                    cp.keywords().has_kw(&Keyword::CantActivateAbilities)
                        || cp.keywords().has_kw(&Keyword::CantActivateNonManaAbilities)
                })
            {
                return locked;
            }
        }
        Ok(())
    }

    /// CR 601.2f — what Skyseer's Chariot adds to a mana ability of `source`, as a
    /// chosen name.
    pub(crate) fn mana_source_tax(&self, source: CardId) -> u32 {
        if !self.board_has_mana_static() {
            return 0;
        }
        let Some(name) = self.battlefield_find(source).map(|c| c.battlefield_name()) else { return 0 };
        self.battlefield
            .iter()
            .filter(|c| c.cold_any(|k| k.named_card.as_deref().is_some_and(|n| crate::card::name_has(name, n))))
            .flat_map(|c| self.live_statics(c).iter())
            .map(|sa| match sa.effect {
                StaticEffect::NamedSourcesActivationTax { amount } => amount,
                _ => 0,
            })
            .sum()
    }

    /// CR 602.2b — the generic {N} a non-mana activation of `source` by `p`
    /// costs more: Suppression Field, a filtered or attached tax, Tithe Taker
    /// on its controller's turn, Skyseer's Chariot's chosen name. One walker
    /// for `activate_ability` and the keyword actions (equip, crew, loyalty,
    /// cycling, ninjutsu, ...).
    pub(crate) fn nonmana_activation_tax(&self, p: usize, source: CardId) -> u32 {
        let name = std::cell::OnceCell::new();
        let named = |n: &str| {
            name.get_or_init(|| match self.battlefield.find_by_id(source) {
                Some(c) => Some(c.battlefield_name()),
                None => self.find_card_anywhere(source).map(|c| c.definition.name),
            })
            .is_some_and(|name| crate::card::name_has(name, n))
        };
        self.battlefield
            .iter()
            .filter(|c| !c.definition.static_abilities.is_empty())
            .flat_map(|c| {
                let near = self.reaches(c.controller, p);
                let opp_your_turn = self.on_active_team(c.controller) && self.reaches_foe(c.controller, p);
                let attached_here = c.attached_to == Some(source);
                self.live_statics(c).iter().map(move |sa| match &sa.effect {
                    StaticEffect::ActivationTax { amount } if near => *amount,
                    StaticEffect::FilteredActivationTax { filter, amount }
                        if self.evaluate_requirement_static(
                            filter,
                            &crate::game::Target::Permanent(source),
                            c.controller,
                            Some(c.id),
                        ) =>
                    {
                        *amount
                    }
                    StaticEffect::AttachedActivationTax { amount } if attached_here => *amount,
                    StaticEffect::NamedSourcesActivationTax { amount }
                        if c.cold_any(|k| k.named_card.as_deref().is_some_and(named)) =>
                    {
                        *amount
                    }
                    StaticEffect::OpponentActivityCostsMoreOnYourTurn { amount } if opp_your_turn => *amount,
                    _ => 0,
                })
            })
            .sum()
    }

    /// `cost` plus [`nonmana_activation_tax`](Self::nonmana_activation_tax),
    /// then (CR 601.2f: increases before reductions) the cuts `activate_ability`
    /// takes from other objects — Zirda (its ruling: cycling {2} becomes {1}),
    /// Forensic Gadgeteer and Power Artifact on equip, Training Grounds on a
    /// creature's reconfigure.
    pub(crate) fn with_nonmana_activation_tax(
        &self,
        p: usize,
        source: CardId,
        cost: &crate::mana::ManaCost,
    ) -> crate::mana::ManaCost {
        let mut cost = cost.clone();
        let tax = self.nonmana_activation_tax(p, source);
        if tax > 0 {
            cost.symbols.push(crate::mana::ManaSymbol::Generic(tax));
        }
        self.activation_cost_cuts(p, source, true, &mut cost);
        self.attached_activation_cut(source, &mut cost);
        // Tezzeret, Betrayer of Flesh — "the first activated ability of an
        // artifact you activate each turn costs {2} less" (no floor): equip
        // and crew are artifacts' abilities.
        if !cost.symbols.is_empty()
            && self.players.get(p).is_some_and(|pl| !pl.artifact_ability_activated_this_turn)
            && self.is_your_artifact(p, source)
        {
            let cut: u32 = self
                .battlefield
                .iter()
                .filter(|c| c.controller == p && !c.definition.static_abilities.is_empty())
                .flat_map(|c| self.live_statics(c).iter())
                .map(|sa| match sa.effect {
                    StaticEffect::FirstArtifactAbilityEachTurnCostsLess { amount } => amount,
                    _ => 0,
                })
                .sum();
            cost.reduce_generic(cut);
        }
        cost
    }

    /// Pays [`with_nonmana_activation_tax`](Self::with_nonmana_activation_tax)
    /// of an empty cost for an action whose own cost isn't mana (crew, saddle,
    /// life cycling); no tax, no payment.
    pub(crate) fn pay_nonmana_activation_tax(
        &mut self,
        p: usize,
        source: CardId,
    ) -> Result<Vec<super::GameEvent>, GameError> {
        let cost = self.with_nonmana_activation_tax(p, source, &crate::mana::ManaCost::default());
        if cost.symbols.is_empty() {
            return Ok(Vec::new());
        }
        self.pay_action_mana(p, source, &cost)
    }

    /// Kopala, Warden of Waves — "abilities your opponents activate that
    /// target a Merfolk you control cost {2} more": `p`'s ability with these
    /// targets pays each such static once, however many it names (ruling).
    pub(crate) fn targeted_ability_tax<'a>(
        &self,
        p: usize,
        targets: impl Iterator<Item = &'a super::Target> + Clone,
    ) -> u32 {
        let aimed = |ctrl: usize, filter: &crate::card::SelectionRequirement| {
            targets.clone().any(|t| match t {
                super::Target::Permanent(id) => self
                    .battlefield
                    .find_by_id(*id)
                    .is_some_and(|tc| tc.controller == ctrl && self.evaluate_requirement_on_card(filter, tc, ctrl)),
                _ => false,
            })
        };
        if !targets.clone().any(|t| matches!(t, super::Target::Permanent(_))) {
            return 0;
        }
        self.battlefield
            .iter()
            .filter(|c| !c.definition.static_abilities.is_empty() && self.reaches_foe(c.controller, p))
            .flat_map(|c| self.live_statics(c).iter().map(move |sa| (c.controller, sa)))
            .map(|(ctrl, sa)| match &sa.effect {
                StaticEffect::TaxOpponentAbilitiesTargeting { target_filter, amount } if aimed(ctrl, target_filter) => {
                    *amount
                }
                _ => 0,
            })
            .sum()
    }

    /// CR 602.1 — a keyword activation (equip, reconfigure, crew, saddle,
    /// cycling, landcycling, reinforce, ninjutsu, a discard ability) is an
    /// activation:
    /// "whenever a player activates an ability" hears it (Harsh Mentor). The
    /// actor is the event's source's controller (or the seat holding the
    /// card, off the battlefield). An artifact source spends `p`'s first
    /// artifact ability of the turn (Tezzeret).
    pub(crate) fn note_keyword_activation(
        &mut self,
        p: usize,
        source: CardId,
        sacrificed: bool,
        paid: u32,
        events: &mut Vec<super::GameEvent>,
    ) {
        if self.players.get(p).is_some_and(|pl| !pl.artifact_ability_activated_this_turn)
            && self.is_your_artifact(p, source)
        {
            self.players[p].artifact_ability_activated_this_turn = true;
        }
        events.push(super::GameEvent::AbilityActivated {
            source,
            player: Some(p),
            exhaust: false,
            adapt: false,
            tap_cost: false,
            sacrificed,
            paid,
            ninjutsu: false,
            mana: false,
            loyalty: false,
            power_up: false,
            embalm: false,
            treasure: false,
            from_graveyard: false,
            boast: false,
            outlast: false,
        });
    }

    /// Activation cost reductions from other objects, in `activate_ability`'s
    /// order: Zirda (non-mana abilities only, floored at one mana), Biomancer's
    /// Familiar / Training Grounds / Heartstone (a creature source), Sam /
    /// Forensic Gadgeteer (a matching source you control).
    pub(crate) fn activation_cost_cuts(&self, p: usize, source: CardId, nonmana: bool, cost: &mut crate::mana::ManaCost) {
        // Zirda — non-mana activated abilities cost {N} less (generic only),
        // floored at one mana of the printed cost.
        if nonmana && !cost.symbols.is_empty() {
            let total: u32 = self
                .battlefield
                .iter()
                .filter(|c| c.controller == p)
                .flat_map(|c| self.live_statics(c).iter())
                .map(|sa| match sa.effect {
                    StaticEffect::ActivationCostReduction { amount } => amount,
                    _ => 0,
                })
                .sum();
            if total > 0 {
                let max_cut = cost.cmc().saturating_sub(1);
                cost.reduce_generic(total.min(max_cut));
            }
        }
        // Biomancer's Familiar / Training Grounds — activated abilities of
        // creatures you control cost {N} less; Heartstone — of any creature
        // (generic-only, floored at one mana of the printed cost).
        let source_is_your_creature = self
            .battlefield_find(source)
            .is_some_and(|c| c.controller == p && self.computed_is_creature(c));
        if source_is_your_creature && !cost.symbols.is_empty() {
            let total: u32 = self
                .battlefield
                .iter()
                .flat_map(|c| self.live_statics(c).iter().map(move |sa| (c.id, c.controller, sa)))
                .map(|(id, ctl, sa)| match sa.effect {
                    StaticEffect::YourCreatureActivatedAbilitiesCostLess { amount } if ctl == p => amount,
                    StaticEffect::YourCreatureActivatedAbilitiesCostLessBySourcePower if ctl == p => {
                        self.computed_permanent(id).map_or(0, |cp| cp.power.max(0) as u32)
                    }
                    StaticEffect::CreatureActivatedAbilitiesCostLess { amount } => amount,
                    _ => 0,
                })
                .sum();
            if total > 0 {
                let max_cut = cost.cmc().saturating_sub(1);
                cost.reduce_generic(total.min(max_cut));
            }
        }
        // Sam, Loyal Attendant — activated abilities of [filter] you control
        // cost {N} less (generic only, no floor); Forensic Gadgeteer's
        // floored at one mana.
        if !cost.symbols.is_empty()
            && let Some(src) = self.battlefield_find(source).filter(|c| c.controller == p)
        {
            let (mut total, mut floored) = (0u32, 0u32);
            let emblems = self.players[p].emblems.iter().flat_map(|e| e.statics.iter());
            let board = self.battlefield.iter().filter(|c| c.controller == p).flat_map(|c| self.live_statics(c).iter());
            for sa in board.chain(emblems) {
                match &sa.effect {
                    StaticEffect::MatchingActivatedAbilitiesCostLess { filter, amount }
                        if self.evaluate_requirement_on_card(filter, src, p) => total += *amount,
                    StaticEffect::MatchingActivatedAbilitiesCostLessFloored { filter, amount }
                        if self.evaluate_requirement_on_card(filter, src, p) => floored += *amount,
                    _ => {}
                }
            }
            if total > 0 {
                cost.reduce_generic(total);
            }
            if floored > 0 {
                let max_cut = cost.cmc().saturating_sub(1);
                cost.reduce_generic(floored.min(max_cut));
            }
        }
    }

    /// Power Artifact — the enchanted permanent's activated abilities cost
    /// {N} less, floored at one mana.
    pub(crate) fn attached_activation_cut(&self, source: CardId, cost: &mut crate::mana::ManaCost) {
        if !cost.symbols.is_empty() {
            let total: u32 = self
                .battlefield
                .iter()
                .filter(|c| c.attached_to == Some(source))
                .flat_map(|c| self.live_statics(c).iter())
                .map(|sa| match sa.effect {
                    StaticEffect::AttachedActivatedAbilitiesCostLess { amount } => amount,
                    _ => 0,
                })
                .sum();
            if total > 0 {
                let max_cut = cost.cmc().saturating_sub(1);
                cost.reduce_generic(total.min(max_cut));
            }
        }
    }

    /// `source` is an artifact permanent `p` controls (computed types).
    fn is_your_artifact(&self, p: usize, source: CardId) -> bool {
        self.battlefield
            .find_by_id(source)
            .is_some_and(|c| c.controller == p && self.computed_has_card_type(c, CardType::Artifact))
    }
}
