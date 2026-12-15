//! CR 602.5 — the activation locks for non-mana abilities activated outside
//! `activate_ability`: equip, crew, saddle, reconfigure and loyalty abilities
//! (battlefield sources), cycling, landcycling, ninjutsu and discard abilities
//! (hand sources). `activate_ability_inner` keeps its own copy of each gate.

use super::{GameError, GameState};
use crate::card::{CardId, CardType, Keyword, KeywordSlice};
use crate::effect::StaticEffect;

impl GameState {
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
            None => match self.players.get(p).and_then(|pl| pl.hand.iter().find(|c| c.id == source)) {
                Some(c) => c.definition.name,
                None => return Ok(()),
            },
        };
        let active = self.active_player_idx;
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
                    !self.same_team(c.controller, p)
                        && perm.is_some_and(|s| self.computed_has_card_type(s, CardType::Artifact))
                }
                StaticEffect::OpponentsCreatureAbilitiesLocked => perm.is_some_and(|s| {
                    !self.same_team(c.controller, s.controller) && self.computed_is_creature(s)
                }),
                StaticEffect::OpponentsCantActDuringYourTurn => {
                    c.controller == active
                        && p != active
                        && !self.same_team(p, active)
                        && perm.is_some_and(|s| ace(s))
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
}
