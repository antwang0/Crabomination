//! CR 604.3 — `CardDefinition.dynamic_pt`, the characteristic-defining P/T
//! formulas (Tarmogoyf and kin): one evaluator for the layer gather and for a
//! card read off the battlefield.

use crate::card::{CardId, CardInstance};
use crate::game::{GameState, is_colorless_by_cost};

impl GameState {
    /// `c` counts as a `ct` for a size: its live types on the battlefield, as far
    /// as the gather has them.
    fn counts_as_type(&self, c: &CardInstance, ct: crate::card::CreatureType) -> bool {
        if self.layer_reads_are_printed() {
            c.definition.subtypes.creature_types.contains(&ct) || c.has_keyword(&crate::card::Keyword::Changeling)
        } else if self.battlefield.find_by_id(c.id).is_some() {
            self.permanent_has_creature_type(c.id, ct)
        } else {
            self.card_off_battlefield_has_creature_type(c, ct)
        }
    }

    /// "The last creature card exiled with" `source` (Duplicant).
    pub(super) fn last_creature_exiled_with(&self, source: CardId) -> Option<&CardInstance> {
        self.exile.iter().rev().find(|c| c.exiled_with == Some(source) && self.computed_is_creature(c))
    }

    /// `card`'s `formula` value, read for `card.controller`. `tallies` are the
    /// graveyard counts the gather hoists: (distinct card types, lands,
    /// creatures) across all graveyards.
    pub(crate) fn dynamic_pt_value(
        &self,
        card: &CardInstance,
        formula: crate::card::DynamicPt,
        tallies: (i32, i32, i32),
    ) -> (i32, i32) {
        let (goyf_n, lands_in_gys, creatures_in_gys) = tallies;
        // Angry Mob — the board-reading formula applies only on its
        // controller's turn; every other turn it's the printed base.
        let formula = match formula {
            crate::card::DynamicPt::OnlyDuringYourTurn { inner, base_p, base_t } => {
                if !self.on_active_team(card.controller) {
                    return (base_p, base_t);
                }
                *inner
            }
            crate::card::DynamicPt::Gets(inner) => *inner,
            other => other,
        };
        match formula {
            crate::card::DynamicPt::DistinctTypesInAllGraveyards => {
                (goyf_n, goyf_n + 1)
            }
            crate::card::DynamicPt::DevotionTo { color, base_t } => {
                let mut ctx = crate::game::effects::EffectContext::for_spell(
                    card.controller, None, 0, 0,
                );
                ctx.source = Some(card.id);
                let n = self.evaluate_value(
                    &crate::effect::Value::DevotionTo(vec![color]),
                    &ctx,
                );
                (n, base_t)
            }
            crate::card::DynamicPt::DevotionToToughness { color, base_p } => {
                let mut ctx = crate::game::effects::EffectContext::for_spell(
                    card.controller, None, 0, 0,
                );
                ctx.source = Some(card.id);
                let n = self.evaluate_value(
                    &crate::effect::Value::DevotionTo(vec![color]),
                    &ctx,
                );
                (base_p, n)
            }
            crate::card::DynamicPt::ControllerGraveyardSize => {
                let n = self.players[card.controller].graveyard_card_count() as i32;
                (n, n)
            }
            crate::card::DynamicPt::DomainCount => {
                let mut ctx = crate::game::effects::EffectContext::for_spell(
                    card.controller, None, 0, 0,
                );
                ctx.source = Some(card.id);
                let n = self.evaluate_value(
                    &crate::effect::Value::DomainCount(crate::effect::PlayerRef::You),
                    &ctx,
                );
                (n, n)
            }
            crate::card::DynamicPt::BasePlusUnspentColorMana { base_p, base_t, color } => {
                let n = self.players[card.controller].mana_pool.floating_of(color) as i32;
                (base_p + n, base_t + n)
            }
            crate::card::DynamicPt::BasePlusUnspentMana { base_p, base_t } => {
                let n = self.players[card.controller].mana_pool.floating() as i32;
                (base_p + n, base_t + n)
            }
            crate::card::DynamicPt::BasePlusCreaturesInControllerGraveyard { base } => {
                let n = self.players[card.controller].graveyard.iter()
                    .filter(|c| self.computed_is_creature(c)).count() as i32;
                (base + n, base + n)
            }
            crate::card::DynamicPt::PermanentCardsInControllerGraveyard { base_p, base_t } => {
                let n = self.players[card.controller].graveyard.iter()
                    .filter(|c| c.definition.is_permanent()).count() as i32;
                (base_p + n, base_t + n)
            }
            crate::card::DynamicPt::CardsYouOwnInExile { base_t } => {
                let n = self.exile.iter()
                    .filter(|c| c.owner == card.controller).count() as i32;
                (n, n + base_t)
            }
            crate::card::DynamicPt::CreaturesYouControlWithTypes { types } => {
                let n = self.battlefield.iter().filter(|c| {
                    c.controller == card.controller
                        && self.computed_is_creature(c)
                        && types.iter().any(|t| self.counts_as_type(c, *t))
                }).count() as i32;
                (n, n)
            }
            crate::card::DynamicPt::Stickered { kinds, base_t } => {
                let mine = self.battlefield.iter().filter(|c| c.controller == card.controller);
                let buried = self.players[card.controller].graveyard.iter();
                let n = mine.chain(buried).filter(|c| c.has_sticker_of(kinds)).count() as i32;
                (n, base_t)
            }
            crate::card::DynamicPt::CreaturesYouControl { base_t } => {
                let n = self.battlefield.iter().filter(|c| {
                    c.controller == card.controller && self.computed_is_creature(c)
                }).count() as i32;
                (n, base_t)
            }
            crate::card::DynamicPt::TotalManaValueOfOtherControlledCreatures => {
                let n: i32 = self
                    .battlefield
                    .iter()
                    .filter(|c| {
                        c.id != card.id
                            && c.controller == card.controller
                            && self.computed_is_creature(c)
                    })
                    .map(|c| c.definition.cost.cmc() as i32)
                    .sum();
                (n, n)
            }
            crate::card::DynamicPt::AllCreaturesOnBattlefield => {
                let n = self.battlefield.iter()
                    .filter(|c| self.computed_is_creature(c)).count() as i32;
                (n, n)
            }
            crate::card::DynamicPt::AllPlayersHandTotal => {
                let n: i32 = self.players.iter().map(|p| p.hand.len() as i32).sum();
                (n, n)
            }
            crate::card::DynamicPt::BasePlusOtherFlyersOnBattlefield { base } => {
                let n = self.battlefield.iter().filter(|c| {
                    c.id != card.id
                        && self.computed_is_creature(c)
                        && self.computed_has_flying(c)
                }).count() as i32;
                (base + n, base + n)
            }
            crate::card::DynamicPt::BasePlusOtherFlyersControlled { base } => {
                let n = self.battlefield.iter().filter(|c| {
                    c.id != card.id
                        && c.controller == card.controller
                        && self.computed_is_creature(c)
                        && self.computed_has_flying(c)
                }).count() as i32;
                (base + n, base + n)
            }
            crate::card::DynamicPt::BasePlusOpponentGraveyards { base, creatures_only } => {
                let n: i32 = self
                    .opponents_of(card.controller)
                    .iter()
                    .map(|&o| {
                        self.players[o]
                            .graveyard
                            .iter()
                            .filter(|c| !creatures_only || self.computed_is_creature(c))
                            .count() as i32
                    })
                    .sum();
                (base + n, base + n)
            }
            crate::card::DynamicPt::BasePlusLandsInAllGraveyards { base_p, base_t } => {
                (base_p + lands_in_gys, base_t + lands_in_gys)
            }
            crate::card::DynamicPt::CreatureCardsInAllGraveyards { base_p, base_t } => {
                (base_p + creatures_in_gys, base_t + creatures_in_gys)
            }
            crate::card::DynamicPt::CreatureCardsInAllGraveyardsPower { base_t } => {
                (creatures_in_gys, base_t)
            }
            crate::card::DynamicPt::CardTypeInAllGraveyards(ty) => {
                let n = self
                    .players
                    .iter()
                    .flat_map(|p| p.graveyard.iter())
                    .filter(|c| c.definition.card_types.contains(&ty) || self.card_off_battlefield_gains_card_type(c, ty.clone()))
                    .count() as i32;
                (n, n)
            }
            crate::card::DynamicPt::BasePlusLandsInControllerGraveyard { base_p, base_t } => {
                let n = self.players[card.controller].graveyard.iter()
                    .filter(|c| c.definition.is_land()).count() as i32;
                (base_p + n, base_t + n)
            }
            crate::card::DynamicPt::BaseMinusControllerLife { base_p, base_t } => {
                let life = self.players[card.controller].life;
                (base_p - life, base_t - life)
            }
            crate::card::DynamicPt::ColorlessCreaturesControlled { base_t } => {
                let n = self.battlefield.iter().filter(|c| {
                    c.controller == card.controller
                        && self.computed_is_creature(c)
                        && is_colorless_by_cost(&c.definition)
                }).count() as i32;
                (n, base_t)
            }
            crate::card::DynamicPt::CreaturesControlled { base } => {
                let n = self.battlefield.iter().filter(|c| {
                    c.controller == card.controller && self.computed_is_creature(c)
                }).count() as i32;
                (base + n, base + n)
            }
            crate::card::DynamicPt::PermanentsOfChosenColorOpponentsControl => {
                let n = match card.chosen_color {
                    Some(color) => self
                        .battlefield
                        .iter()
                        .filter(|c| {
                            !self.same_team(c.controller, card.controller)
                                && self.color_set_here(c).contains(color)
                        })
                        .count() as i32,
                    None => 0,
                };
                (n, n)
            }
            crate::card::DynamicPt::GreatestNoncreatureManaValueYoursAndGraveyard { toughness } => {
                let seat = card.controller;
                let on_board = self
                    .battlefield
                    .iter()
                    .filter(|c| c.controller == seat && !self.computed_is_creature(c))
                    .map(|c| self.zone_mana_value(c) as i32);
                let in_yard = self.players[seat]
                    .graveyard
                    .iter()
                    .filter(|c| !self.computed_is_creature(c))
                    .map(|c| self.zone_mana_value(c) as i32);
                (on_board.chain(in_yard).max().unwrap_or(0), toughness)
            }
            crate::card::DynamicPt::CreaturesControlledPower { base_p, base_t } => {
                let n = self.battlefield.iter().filter(|c| {
                    c.controller == card.controller && self.computed_is_creature(c)
                }).count() as i32;
                (base_p + n, base_t)
            }
            crate::card::DynamicPt::PlusCountersOnLandsControlledPower { base_p, base_t } => {
                let n: i32 = self.battlefield.iter().filter(|c| {
                    c.controller == card.controller && self.is_land_now(c)
                }).map(|c| c.counter_count(crate::card::CounterType::PlusOnePlusOne) as i32).sum();
                (base_p + n, base_t)
            }
            crate::card::DynamicPt::ControllerExperience { base_p, base_t } => {
                let n = self.players[card.controller].experience as i32;
                (base_p + n, base_t + n)
            }
            crate::card::DynamicPt::CreaturesOfTypeControlledAndInGraveyard { creature_type } => {
                let is_type = |c: &crate::card::CardInstance| self.counts_as_type(c, creature_type);
                let n = self
                    .battlefield
                    .iter()
                    .filter(|c| c.controller == card.controller && self.computed_is_creature(c) && is_type(c))
                    .count()
                    + self.players[card.controller].graveyard.iter().filter(|c| is_type(c)).count();
                (n as i32, n as i32)
            }
            crate::card::DynamicPt::CreaturesOfTypeControlled { creature_type } => {
                let n = self.battlefield.iter().filter(|c| {
                    c.controller == card.controller
                        && self.computed_is_creature(c)
                        && self.counts_as_type(c, creature_type)
                }).count() as i32;
                (n, n)
            }
            crate::card::DynamicPt::CreaturesOfTypeOnBattlefield {
                creature_type,
                also_graveyards,
            } => {
                let is_type = |c: &crate::card::CardInstance| self.counts_as_type(c, creature_type);
                let mut n = self
                    .battlefield
                    .iter()
                    .filter(|c| self.computed_is_creature(c) && is_type(c))
                    .count() as i32;
                if also_graveyards {
                    n += self
                        .players
                        .iter()
                        .flat_map(|p| p.graveyard.iter())
                        .filter(|c| self.computed_is_creature(c) && is_type(c))
                        .count() as i32;
                }
                (n, n)
            }
            crate::card::DynamicPt::CreaturesOfSourceChosenType => {
                let n = card.chosen_creature_type.map_or(0, |ct| {
                    self.battlefield.iter().filter(|c| {
                        self.computed_is_creature(c)
                            && self.counts_as_type(c, ct)
                    }).count() as i32
                });
                (n, n)
            }
            crate::card::DynamicPt::PermanentsControlledMatching { base_p, base_t, ref filter } => {
                let gates = crate::game::effects::PrintedGates::default();
                let n = self.battlefield.iter().filter(|c| {
                    c.controller == card.controller
                        && self.requirement_on_permanent(
                            filter, c, card.controller, None, &gates,
                        )
                }).count() as i32;
                (base_p + n, base_t + n)
            }
            crate::card::DynamicPt::PermanentsControlledMatchingToughness {
                base_p,
                base_t,
                ref filter,
            } => {
                let gates = crate::game::effects::PrintedGates::default();
                let n = self.battlefield.iter().filter(|c| {
                    c.controller == card.controller
                        && self.requirement_on_permanent(
                            filter, c, card.controller, None, &gates,
                        )
                }).count() as i32;
                (base_p, base_t + n)
            }
            crate::card::DynamicPt::PermanentsControlledMatchingPower { base_p, base_t, ref filter } => {
                let gates = crate::game::effects::PrintedGates::default();
                let n = self.battlefield.iter().filter(|c| {
                    c.controller == card.controller
                        && self.requirement_on_permanent(
                            filter, c, card.controller, None, &gates,
                        )
                }).count() as i32;
                (base_p + n, base_t)
            }
            crate::card::DynamicPt::PermanentsOnBattlefieldMatchingToughness {
                base_p,
                base_t,
                ref filter,
            } => {
                let gates = crate::game::effects::PrintedGates::default();
                let n = self
                    .battlefield
                    .iter()
                    .filter(|c| {
                        self.requirement_on_permanent(
                            filter, c, card.controller, None, &gates,
                        )
                    })
                    .count() as i32;
                (base_p, base_t + n)
            }
            crate::card::DynamicPt::PermanentsOnBattlefieldMatching {
                base_p,
                base_t,
                ref filter,
            } => {
                let gates = crate::game::effects::PrintedGates::default();
                let n = self
                    .battlefield
                    .iter()
                    .filter(|c| {
                        self.requirement_on_permanent(
                            filter, c, card.controller, Some(card.id), &gates,
                        )
                    })
                    .count() as i32;
                (base_p + n, base_t)
            }
            crate::card::DynamicPt::LandsOfTypeOnBattlefield { land_type } => {
                let n = (0..self.players.len()).map(|p| self.lands_of_computed_type(p, land_type)).sum();
                (n, n)
            }
            crate::card::DynamicPt::ControllerLife => {
                let n = self.players[card.controller].life;
                (n, n)
            }
            crate::card::DynamicPt::ChosenNumberAsEntered => {
                let n = card.chosen_number.unwrap_or(0) as i32;
                (n, n)
            }
            crate::card::DynamicPt::EnteredTotals => (
                card.chosen_number.unwrap_or(0) as i32,
                card.remembered_amount.unwrap_or(0),
            ),
            crate::card::DynamicPt::ChosenPlayerTally { base_p, base_t, what, power_only } => {
                let n =
                    card.chosen_player.map(|seat| self.player_tally(seat, what) as i32).unwrap_or(0);
                if power_only { (base_p + n, base_t) } else { (base_p + n, base_t + n) }
            }
            crate::card::DynamicPt::ChosenPlayerGraveyardMatching {
                base_p,
                base_t,
                filter,
                scales_toughness,
            } => {
                let n = card
                    .chosen_player
                    .map(|seat| {
                        self.players[seat]
                            .graveyard
                            .iter()
                            .filter(|c| self.evaluate_requirement_on_card(&filter, c, seat))
                            .count() as i32
                    })
                    .unwrap_or(0);
                (base_p + n, if scales_toughness { base_t + n } else { base_t })
            }
            crate::card::DynamicPt::TappedLandsChosenPlayerControls { base_t } => {
                let n = card
                    .chosen_player
                    .map(|seat| {
                        self.battlefield
                            .iter()
                            .filter(|c| {
                                c.controller == seat && c.tapped && self.is_land_now(c)
                            })
                            .count() as i32
                    })
                    .unwrap_or(0);
                (n, base_t)
            }
            crate::card::DynamicPt::BasePlusOpponentsMatching { base_p, base_t, filter } => {
                let gates = crate::game::effects::PrintedGates::default();
                let n = self
                    .battlefield
                    .iter()
                    .filter(|c| {
                        !self.same_team(c.controller, card.controller)
                            && self.requirement_on_permanent(
                                &filter, c, c.controller, None, &gates,
                            )
                    })
                    .count() as i32;
                (base_p + n, base_t + n)
            }
            crate::card::DynamicPt::BasePlusOpponentsUntappedPermanents { base_p, base_t } => {
                let n = self
                    .battlefield
                    .iter()
                    .filter(|c| !self.same_team(c.controller, card.controller) && !c.tapped)
                    .count() as i32;
                (base_p + n, base_t + n)
            }
            crate::card::DynamicPt::LandsControlled { base } => {
                let n = self.battlefield.iter().filter(|c| {
                    c.controller == card.controller && self.is_land_now(c)
                }).count() as i32;
                (base + n, base + n)
            }
            crate::card::DynamicPt::DistinctLandNamesControlled => {
                let n = self.distinct_land_names(card.controller);
                (n, n)
            }
            crate::card::DynamicPt::DistinctLandNamesPower { base_t } => {
                (self.distinct_land_names(card.controller), base_t)
            }
            crate::card::DynamicPt::LandsControlledPower { base_p, base_t } => {
                let n = self.battlefield.iter().filter(|c| {
                    c.controller == card.controller && self.is_land_now(c)
                }).count() as i32;
                (base_p + n, base_t)
            }
            crate::card::DynamicPt::LandsControlledPlusLandsInControllerGraveyard { base } => {
                let bf = self.battlefield.iter().filter(|c| {
                    c.controller == card.controller && self.is_land_now(c)
                }).count() as i32;
                let gy = self.players[card.controller].graveyard.iter()
                    .filter(|c| c.definition.is_land()).count() as i32;
                (base + bf + gy, base + bf + gy)
            }
            crate::card::DynamicPt::CardTypesInOpponentsGraveyards { base_p, base_t } => {
                let mut seen: crate::fxhash::HashSet<crate::card::CardType> =
                    crate::fxhash::HashSet::default();
                for (i, player) in self.players.iter().enumerate() {
                    if self.same_team(i, card.controller) { continue; }
                    for c in &player.graveyard {
                        for ct in &c.definition.card_types { seen.insert(ct.clone()); }
                    }
                }
                (base_p + seen.len() as i32, base_t)
            }
            crate::card::DynamicPt::CardTypesInControllerGraveyard { base_p, base_t } => {
                let mut seen: crate::fxhash::HashSet<crate::card::CardType> =
                    crate::fxhash::HashSet::default();
                for c in &self.players[card.controller].graveyard {
                    for ct in &c.definition.card_types { seen.insert(ct.clone()); }
                }
                let n = seen.len() as i32;
                (base_p + n, base_t + n)
            }
            // CR 613.2 — count the *computed* land types, so a granted
            // type (Urborg, Eluge's flood counters) counts.
            crate::card::DynamicPt::BasePlusLandsOfTypeControlled { land_type, base_p, base_t } => {
                let n = self.lands_of_computed_type(card.controller, land_type);
                (base_p + n, base_t + n)
            }
            crate::card::DynamicPt::PowerPlusLandsOfTypeControlled { land_type, base_p, base_t } => {
                let n = self.lands_of_computed_type(card.controller, land_type);
                (base_p + n, base_t)
            }
            crate::card::DynamicPt::BasePlusGreatestOtherArtifactMv { base_p, base_t } => {
                let greatest = self.battlefield.iter().filter(|c| {
                    c.id != card.id
                        && c.controller == card.controller
                        && self.computed_has_card_type(c, crate::card::CardType::Artifact)
                }).map(|c| c.definition.cost.cmc() as i32).max().unwrap_or(0);
                (base_p + greatest, base_t)
            }
            crate::card::DynamicPt::BasePlusCountersOnSelf { counter_type, base_p, base_t, per_p, per_t } => {
                let n = card.counter_count(counter_type) as i32;
                (base_p + n * per_p, base_t + n * per_t)
            }
            crate::card::DynamicPt::ControllerHandSize => {
                let n = self.players[card.controller].hand.len() as i32;
                (n, n)
            }
            crate::card::DynamicPt::ControllerHandSizePower { base_t } => {
                (self.players[card.controller].hand.len() as i32, base_t)
            }
            crate::card::DynamicPt::ControllerHandSizeTimes { factor } => {
                let n = self.players[card.controller].hand.len() as i32 * factor;
                (n, n)
            }
            crate::card::DynamicPt::BaseMinusPerCardInHand { base_p, base_t, per } => {
                let n = self.players[card.controller].hand.len() as i32 * per;
                (base_p - n, base_t - n)
            }
            crate::card::DynamicPt::MaxOpponentHandSize => {
                let n = self
                    .players
                    .iter()
                    .enumerate()
                    .filter(|(i, _)| !self.same_team(*i, card.controller))
                    .map(|(_, p)| p.hand.len())
                    .max()
                    .unwrap_or(0) as i32;
                (n, n)
            }
            crate::card::DynamicPt::BaseMinusOpponentsHandTotal { base_p, base_t } => {
                let n = self
                    .players
                    .iter()
                    .enumerate()
                    .filter(|(i, _)| *i != card.controller && !self.same_team(*i, card.controller))
                    .map(|(_, p)| p.hand.len() as i32)
                    .sum::<i32>();
                (base_p - n, base_t - n)
            }
            crate::card::DynamicPt::ArtifactsControlled { base } => {
                let n = self.battlefield.iter().filter(|c| {
                    c.controller == card.controller && self.computed_has_card_type(c, crate::card::CardType::Artifact)
                }).count() as i32;
                (base + n, base + n)
            }
            crate::card::DynamicPt::ArtifactsControlledPower { base_p, base_t } => {
                let n = self.battlefield.iter().filter(|c| {
                    c.controller == card.controller && self.computed_has_card_type(c, crate::card::CardType::Artifact)
                }).count() as i32;
                (base_p + n, base_t)
            }
            crate::card::DynamicPt::EnchantmentsInPlay { base_p, base_t } => {
                let n = self.battlefield.iter()
                    .filter(|c| self.computed_has_card_type(c, crate::card::CardType::Enchantment))
                    .count() as i32;
                (base_p + n, base_t + n)
            }
            crate::card::DynamicPt::NonlandPermanentsControlled { base } => {
                let n = self.battlefield.iter().filter(|c| {
                    c.controller == card.controller && !self.is_land_now(c)
                }).count() as i32;
                (base + n, base + n)
            }
            // CR 613.1d / 604.3 — a CDA sees layer 4: an Urborg-made Swamp
            // or Yavimaya-made Forest counts (`lands_of_computed_type`).
            crate::card::DynamicPt::LandsOfTypeInPlayPower { land_type, base_t } => {
                let n = (0..self.players.len()).map(|p| self.lands_of_computed_type(p, land_type)).sum();
                (n, base_t)
            }
            crate::card::DynamicPt::ForestsInPlay { base_p } => {
                let n = (0..self.players.len())
                    .map(|p| self.lands_of_computed_type(p, crate::card::LandType::Forest))
                    .sum();
                (base_p, n)
            }
            crate::card::DynamicPt::InstantsSorceriesInGraveyardAndExile { base_t } => {
                let gy = &self.players[card.controller].graveyard;
                let is_is = |c: &CardInstance| c.definition.is_instant() || c.definition.is_sorcery();
                let n = gy.iter().filter(|c| is_is(c)).count() as i32
                    + self.exile.iter()
                        .filter(|c| c.owner == card.controller && !c.face_down && is_is(c))
                        .count() as i32;
                (n, base_t)
            }
            crate::card::DynamicPt::InstantsSorceriesInControllerGraveyard { base_t } => {
                let n = self.players[card.controller].graveyard.iter()
                    .filter(|c| c.definition.is_instant() || c.definition.is_sorcery())
                    .count() as i32;
                (n, base_t)
            }
            crate::card::DynamicPt::CardsDrawnThisTurnPower { base_t } => {
                (self.players[card.controller].cards_drawn_this_turn as i32, base_t)
            }
            crate::card::DynamicPt::ExiledWithSourceTotalPower
            | crate::card::DynamicPt::ExiledWithSourceTotalPowerFixedToughness { .. } => {
                let pw: i32 = self
                    .exile
                    .iter()
                    .filter(|c| c.exiled_with == Some(card.id))
                    .fold(0i32, |acc, c| acc.saturating_add(self.pt_here(c, true)));
                match formula {
                    crate::card::DynamicPt::ExiledWithSourceTotalPowerFixedToughness { base_t } => (pw, base_t),
                    _ => (pw, pw),
                }
            }
            crate::card::DynamicPt::ExiledWithSourceColorCount => {
                let n = self.colors_exiled_with(card.id).len() as i32;
                (n, n)
            }
            crate::card::DynamicPt::ExiledWithSourceTotals => {
                // Sutured Ghoul — the pile exiled as it entered.
                let (mut pw, mut tf) = (0, 0);
                for c in self.exile.iter().filter(|c| c.exiled_with == Some(card.id)) {
                    pw += self.pt_here(c, true);
                    tf += self.pt_here(c, false);
                }
                (pw, tf)
            }
            crate::card::DynamicPt::InstantSorceryCardsInControllerGraveyard { mult } => {
                let n = self.players[card.controller].graveyard.iter()
                    .filter(|c| c.definition.is_instant() || c.definition.is_sorcery())
                    .count() as i32;
                (mult * n, mult * n)
            }
            crate::card::DynamicPt::NoncreatureNonlandCardsInControllerGraveyard { base_t } => {
                let n = self.players[card.controller].graveyard.iter()
                    .filter(|c| !self.computed_is_creature(c) && !c.definition.is_land())
                    .count() as i32;
                (n, base_t)
            }
            crate::card::DynamicPt::BasePlusNoncreatureNonlandInControllerGraveyard { base_p, base_t } => {
                let n = self.players[card.controller].graveyard.iter()
                    .filter(|c| !self.computed_is_creature(c) && !c.definition.is_land())
                    .count() as i32;
                (base_p + n, base_t + n)
            }
            crate::card::DynamicPt::ColorsAmongAlliesControlledPower { base_p, base_t } => {
                let mut colors: crate::fxhash::HashSet<crate::mana::Color> =
                    crate::fxhash::HashSet::default();
                for c in self.battlefield.iter().filter(|c| {
                    c.controller == card.controller
                        && self.computed_is_creature(c)
                        && self.counts_as_type(c, crate::card::CreatureType::Ally)
                }) {
                    colors.extend(self.colors_here(c));
                }
                (base_p + colors.len() as i32, base_t)
            }
            crate::card::DynamicPt::ExiledWithSourceManaValue => {
                let mv = self
                    .exile
                    .iter()
                    .find(|c| c.exiled_with == Some(card.id))
                    .map_or(0, |c| self.zone_mana_value(c) as i32);
                (mv, mv)
            }
            crate::card::DynamicPt::ExiledWithSourcePt { base_p, base_t } => self
                .last_creature_exiled_with(card.id)
                // CR 604.3 — a */*'s size is defined in every zone.
                .map(|c| self.dynamic_pt_now(c).unwrap_or((c.definition.base_power(), c.definition.base_toughness())))
                .unwrap_or((base_p, base_t)),
            crate::card::DynamicPt::BasePlusPerAttachedAura { base_p, base_t, per } => {
                let n = self.battlefield.iter().filter(|c| {
                    c.attached_to == Some(card.id) && c.is_aura_now()
                }).count() as i32;
                (base_p + n * per, base_t + n * per)
            }
            crate::card::DynamicPt::BasePlusPerAttachedEquipment { base_p, base_t, per } => {
                let n = self.attached_equipment_count(card.id) as i32;
                (base_p + n * per, base_t + n * per)
            }
            crate::card::DynamicPt::BasePlusPerAttached { base_p, base_t, per_p, per_t, auras, equipment } => {
                let mut n = 0i32;
                if equipment {
                    n += self.attached_equipment_count(card.id) as i32;
                }
                if auras {
                    n += self.battlefield.iter().filter(|c| c.attached_to == Some(card.id) && c.is_aura_now()).count()
                        as i32;
                }
                (base_p + n * per_p, base_t + n * per_t)
            }
            crate::card::DynamicPt::BaseMinusHighestLife { base_p, base_t } => {
                let hi = self.players.iter()
                    .filter(|p| !p.eliminated)
                    .map(|p| p.life)
                    .max()
                    .unwrap_or(0);
                (base_p - hi, base_t - hi)
            }
            crate::card::DynamicPt::HalfHighestOpponentLife => {
                let hi = self.players.iter().enumerate()
                    .filter(|(i, p)| !p.eliminated && !self.same_team(*i, card.controller))
                    .map(|(_, p)| p.life)
                    .max()
                    .unwrap_or(0);
                let half = if hi > 0 { (hi + 1) / 2 } else { hi / 2 };
                (half, half)
            }
            // Unwrapped above; a doubly-wrapped formula is meaningless.
            crate::card::DynamicPt::OnlyDuringYourTurn { base_p, base_t, .. } => {
                (base_p, base_t)
            }
            crate::card::DynamicPt::Gets(inner) => self.dynamic_pt_value(card, *inner, tallies),
        }
    }

    /// `dynamic_pt_value` outside the gather, its tallies counted here.
    pub(crate) fn dynamic_pt_now(&self, card: &CardInstance) -> Option<(i32, i32)> {
        // "Gets +1/+1 for each …" works on the battlefield alone.
        let formula = card.definition.dynamic_pt.clone().filter(|f| f.bonus_base().is_none())?;
        let count = |f: &dyn Fn(&CardInstance) -> bool| -> i32 {
            self.players.iter().map(|p| p.graveyard.iter().filter(|c| f(c)).count() as i32).sum()
        };
        let tallies = (
            self.distinct_card_types_in_all_graveyards() as i32,
            count(&|c| c.definition.is_land()),
            count(&|c| self.computed_is_creature(c)),
        );
        Some(self.dynamic_pt_value(card, formula, tallies))
    }
}
