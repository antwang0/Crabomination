//! CR 205.3 / 702.73a — a battlefield permanent's creature and land types are
//! its current ones: the layer-4 view when a type-changing effect is in
//! scope, and a changeling is every creature type. Ad-hoc battlefield walks
//! read the printed line, so a changeling missed "Elves you control" and
//! swampwalk ignored Urborg, Tomb of Yawgmoth.

use super::GameState;
use crate::card::{CardId, CardInstance, CreatureType, Keyword, KeywordSlice, LandType};

/// What [`GameState::off_battlefield_type_grants`] adds to a card's types.
#[derive(Default)]
pub(crate) struct OffBattlefieldTypes {
    /// Every creature type (Maskwood Nexus).
    pub every: bool,
    /// Chosen types added (Ashes of the Fallen, Leyline of Transformation).
    pub chosen: smallvec::SmallVec<[CreatureType; 2]>,
    /// Those alone, whatever is printed (Conspiracy).
    pub replaced: bool,
}

impl GameState {
    /// Can anything here give a permanent other creature types than its printed ones? CR 205.1a — a permanent that stops
    /// being a creature (The Warring Triad) loses them, so a card-type change counts.
    pub(crate) fn creature_types_may_change(&self) -> bool {
        self.creature_type_change_in_scope() || self.card_type_change_in_scope()
    }

    /// The same of land types: a land that became something else (Darksteel Mutation on a Dryad Arbor) has none.
    pub(crate) fn land_types_may_change(&self) -> bool {
        self.land_type_change_in_scope() || self.card_type_change_in_scope()
    }

    /// Whether the permanent `cid` currently has creature type `ct`. Not for
    /// use inside the layer gather (it may compute the layer view).
    pub(crate) fn permanent_has_creature_type(&self, cid: CardId, ct: CreatureType) -> bool {
        let Some(c) = self.battlefield_find(cid) else { return false };
        if !self.creature_types_may_change() {
            return self.permanent_is_changeling(c) || c.definition.subtypes.creature_types.contains(&ct);
        }
        // CR 613.1d — a later layer-4 "set" (Curse of Conformity) overrides
        // changeling's every-type CDA.
        match self.computed_permanent_on(c) {
            Some(cp) if cp.creature_types_set() => cp.subtypes().creature_types.contains(&ct),
            Some(cp) => self.permanent_is_changeling(c) || cp.subtypes().creature_types.contains(&ct),
            None => self.permanent_is_changeling(c) || c.definition.subtypes.creature_types.contains(&ct),
        }
    }

    /// CR 205.3 / 613.1d — permanent `c`'s current creature types as
    /// `(every type, listed types)`, or `None` when no type change or
    /// changeling grant is in scope or inside the layer gather (the printed
    /// line and keywords answer).
    pub(crate) fn changed_creature_types(
        &self,
        c: &CardInstance,
    ) -> Option<(bool, smallvec::SmallVec<[CreatureType; 4]>)> {
        if self.layer_reads_are_printed() || (!self.creature_types_may_change() && !self.changeling_grant_in_scope()) {
            return None;
        }
        let cp = self.computed_permanent_on(c)?;
        // A later layer-4 "set" (Curse of Conformity) overrides changeling's CDA.
        let every = !cp.creature_types_set() && self.permanent_is_changeling(c);
        Some((every, cp.subtypes().creature_types.iter().copied().collect()))
    }

    /// `c`'s creature types as `(every type, listed types)`: computed on the
    /// battlefield ([`Self::changed_creature_types`]); off it, printed plus
    /// changeling and [`Self::off_battlefield_type_grants`].
    pub(crate) fn creature_types_now(&self, c: &CardInstance) -> (bool, smallvec::SmallVec<[CreatureType; 4]>) {
        let mut types: smallvec::SmallVec<[CreatureType; 4]> = c.definition.subtypes.creature_types.iter().copied().collect();
        if self.battlefield.find_by_id(c.id).is_some() {
            return self.changed_creature_types(c).unwrap_or((self.permanent_is_changeling(c), types));
        }
        let mut every = c.has_keyword(&Keyword::Changeling);
        if let Some(g) = self.off_battlefield_type_grants(c) {
            if g.replaced {
                return (g.every, g.chosen.into_iter().collect());
            }
            every |= g.every;
            types.extend(g.chosen.into_iter().filter(|t| !c.definition.subtypes.creature_types.contains(t)));
        }
        (every, types)
    }

    /// Do `a` and `b` (each `(every type, listed)`) share a creature type? An
    /// every-type side shares with any side that has one (CR 702.73a).
    pub(crate) fn types_share(a: &(bool, smallvec::SmallVec<[CreatureType; 4]>), b: &(bool, smallvec::SmallVec<[CreatureType; 4]>)) -> bool {
        (a.0 && (b.0 || !b.1.is_empty())) || (b.0 && !a.1.is_empty()) || a.1.iter().any(|t| b.1.contains(t))
    }

    /// CR 205.3 / 613.1d — does permanent `c` have artifact subtype `a` now (a
    /// creature under Ygra is a Food)? Gated like `lki_clone`: every effect
    /// that adds an artifact subtype to a non-artifact also adds a card type.
    pub(crate) fn permanent_has_artifact_subtype(&self, c: &CardInstance, a: crate::card::ArtifactSubtype) -> bool {
        if !self.layer_reads_are_printed()
            && self.card_type_change_in_scope()
            && let Some(cp) = self.computed_permanent_on(c)
        {
            return cp.subtypes().artifact_subtypes.contains(&a);
        }
        c.definition.subtypes.artifact_subtypes.contains(&a)
    }

    /// CR 702.73a — changeling, printed or granted by a layer-6 effect (an
    /// animated Mutavault). The instance's own keywords miss a layer grant,
    /// so the computed view is asked when a changeling grant is in scope.
    pub(crate) fn permanent_is_changeling(&self, c: &CardInstance) -> bool {
        c.has_keyword(&Keyword::Changeling)
            || (self.changeling_grant_in_scope()
                && self.battlefield.find_by_id(c.id).is_some()
                && self.computed_permanent_on(c).is_some_and(|cp| cp.keywords().has_kw(&Keyword::Changeling)))
    }

    /// The largest group of `ids` sharing one creature type — the first type
    /// (in `ids` order, so deterministic) that reaches `need` — for a tap
    /// cost "that share a creature type" (Weight of Conscience). Changelings
    /// join every group; with no typed member, the changelings alone are one.
    pub(crate) fn creatures_sharing_a_type(&self, ids: &[CardId], need: usize) -> Vec<CardId> {
        let mut types: Vec<CreatureType> = Vec::new();
        for cp in ids.iter().filter_map(|&id| self.computed_permanent(id)) {
            for t in &cp.subtypes().creature_types {
                if !types.contains(t) {
                    types.push(*t);
                }
            }
        }
        let mut best: Vec<CardId> = Vec::new();
        for t in types {
            let group: Vec<CardId> = ids.iter().copied().filter(|&id| self.permanent_has_creature_type(id, t)).collect();
            if group.len() >= need {
                return group;
            }
            if group.len() > best.len() {
                best = group;
            }
        }
        let changelings: Vec<CardId> = ids
            .iter()
            .copied()
            .filter(|&id| self.battlefield_find(id).is_some_and(|c| self.permanent_is_changeling(c)))
            .collect();
        if changelings.len() > best.len() { changelings } else { best }
    }

    /// "Creature of type `ct`" — a creature now, with that type now.
    pub(crate) fn permanent_is_creature_of_type(&self, cid: CardId, ct: CreatureType) -> bool {
        self.permanent_is_creature(cid) && self.permanent_has_creature_type(cid, ct)
    }

    /// Whether the permanent `c` currently has land type `lt` (Urborg makes
    /// every land a Swamp; Blood Moon makes nonbasics Mountains). Inside the
    /// layer pass, or for a card off the battlefield, the printed line.
    pub(crate) fn permanent_has_land_type(&self, c: &CardInstance, lt: LandType) -> bool {
        if self.layer_reads_are_printed()
            || !self.land_types_may_change()
            || self.battlefield.find_by_id(c.id).is_none()
        {
            return c.definition.has_land_type(lt);
        }
        self.computed_permanent_on(c)
            .map_or_else(|| c.definition.has_land_type(lt), |cp| cp.subtypes().land_types.contains(&lt))
    }

    /// A source's chosen creature type once the source is gone: the resolving
    /// spell's (it is in no zone), or a permanent's last known one — a
    /// Dawn-Blessed Pennant sacrificed to pay for its own ability (CR 608.2h).
    pub(crate) fn departed_source_chosen_type(&self, src: Option<CardId>) -> Option<CreatureType> {
        let src = src?;
        if let Some(rs) = &self.scratch.resolving_spell_snapshot
            && rs.card_id == src
        {
            return rs.cast_choices.chosen_creature_type();
        }
        let ct = self.leaves_bf_lki.get(&src)?.chosen_creature_type?;
        self.battlefield_find(src).is_none().then_some(ct)
    }

    /// CR 205.3 — does `card`, off the battlefield, have creature type `ct`?
    /// Printed line or changeling, plus the grants layers can't reach
    /// ([`Self::off_battlefield_type_grants`]).
    pub(crate) fn card_off_battlefield_has_creature_type(&self, card: &CardInstance, ct: CreatureType) -> bool {
        let printed = card.definition.subtypes.creature_types.contains(&ct) || card.has_keyword(&Keyword::Changeling);
        match self.off_battlefield_type_grants(card) {
            Some(g) => g.every || g.chosen.contains(&ct) || printed && !g.replaced,
            None => printed,
        }
    }

    /// CR 205.3 — does the land card `card`, off the battlefield, gain land
    /// type `lt` from a static its owner controls (Dune Chanter)?
    pub(crate) fn card_off_battlefield_gains_land_type(&self, card: &CardInstance, lt: crate::card::LandType) -> bool {
        use crate::effect::StaticEffect as SE;
        card.definition.is_land()
            && self.battlefield.find_by_id(card.id).is_none()
            && self.battlefield.iter().filter(|c| c.controller == card.owner).any(|c| {
                c.definition
                    .static_abilities
                    .iter()
                    .any(|sa| matches!(sa.effect, SE::OwnedLandCardsOffBattlefieldHaveLandType(t) if t == lt))
            })
    }

    /// CR 205.1a / 611.3a — does `card`, off the battlefield, gain card type
    /// `t` from a static its controller (a spell's caster) or owner controls
    /// (Biotransference: "creature spells you control and creature cards you
    /// own that aren't on the battlefield" are artifacts)? The type it must
    /// already have is read off the printed line, so the question never
    /// recurses. `false` behind the card-type lane on every other board.
    pub(crate) fn card_off_battlefield_gains_card_type(&self, card: &CardInstance, t: crate::card::CardType) -> bool {
        self.off_battlefield_card_type_adds(card).contains(&t)
    }

    /// The card types [`Self::card_off_battlefield_gains_card_type`] adds to
    /// `card`; empty (no walk) behind the card-type lane.
    pub(crate) fn off_battlefield_card_type_adds(
        &self,
        card: &CardInstance,
    ) -> smallvec::SmallVec<[crate::card::CardType; 1]> {
        use crate::effect::StaticEffect as SE;
        let mut out = smallvec::SmallVec::new();
        if !self.battlefield.has_card_type_changer(super::card_can_change_card_types_def)
            || self.battlefield.find_by_id(card.id).is_some()
        {
            return out;
        }
        let caster = self.stack_caster_for_card(card.id);
        let who = caster.unwrap_or(card.owner);
        let has = |having: &crate::card::CardType| {
            card.definition.card_types.contains(having)
                || (*having == crate::card::CardType::Creature && card.definition.creature_off_battlefield)
        };
        for c in self.battlefield.iter().filter(|c| c.controller == who) {
            for sa in &c.definition.static_abilities {
                if let SE::OwnedCardsOffBattlefieldHaveCardType { having, add, nonland, spells_only } = &sa.effect
                    && (caster.is_some() || !*spells_only)
                    && has(having)
                    && !(*nonland && card.definition.card_types.contains(&crate::card::CardType::Land))
                    && !card.definition.card_types.contains(add)
                    && !out.contains(add)
                {
                    out.push(add.clone());
                }
            }
        }
        out
    }

    /// [`super::layers::requirement_matches_card`] for a card off the
    /// battlefield, with the card types a static grants it there
    /// (Biotransference's creature cards are artifacts for Szarekh's mill).
    pub(crate) fn off_battlefield_card_matches(
        &self,
        req: &crate::card::SelectionRequirement,
        card: &CardInstance,
        controller: usize,
    ) -> bool {
        let adds = self.off_battlefield_card_type_adds(card);
        if adds.is_empty() {
            return super::layers::requirement_matches_card(req, card, controller);
        }
        let mut types = card.definition.card_types.to_vec();
        types.extend(adds);
        super::layers::requirement_matches_card_typed(req, card, controller, &super::layers::LeafReads::printed(&types))
    }

    /// CR 702.73a / 205.3 — is `card`, off the battlefield, every creature
    /// type (changeling, or Maskwood Nexus's "cards you own")?
    pub(crate) fn card_off_battlefield_is_every_creature_type(&self, card: &CardInstance) -> bool {
        match self.off_battlefield_type_grants(card) {
            Some(g) => g.every || card.has_keyword(&Keyword::Changeling) && !g.replaced,
            None => card.has_keyword(&Keyword::Changeling),
        }
    }

    /// The creature types an off-battlefield `card` gains from its owner's
    /// statics (its caster's, on the stack): Ashes of the Fallen in the
    /// graveyard, Leyline of Transformation's chosen type and Maskwood
    /// Nexus's every type elsewhere. `None` (no walk) unless the lane says a
    /// creature-type changer is on the battlefield, or for a permanent.
    pub(crate) fn off_battlefield_type_grants(&self, card: &CardInstance) -> Option<OffBattlefieldTypes> {
        use crate::effect::StaticEffect as SE;
        let from_command = self.command_zone_changes_creature_types();
        if (!from_command && !self.battlefield.has_creature_type_changer(super::card_can_change_creature_types))
            || self.battlefield.find_by_id(card.id).is_some()
        {
            return None;
        }
        let who = self.stack_caster_for_card(card.id).unwrap_or(card.owner);
        let in_graveyard = self.players.get(card.owner).is_some_and(|p| p.graveyard.iter().any(|c| c.id == card.id));
        let mut out = OffBattlefieldTypes::default();
        let command = self.players.get(who).filter(|_| from_command).into_iter().flat_map(|p| p.command.iter());
        let sources = self
            .battlefield
            .iter()
            .filter(|c| c.controller == who)
            .chain(command.filter(|c| c.definition.statics_in_command_zone));
        for c in sources {
            for sa in &c.definition.static_abilities {
                match &sa.effect {
                    SE::YourGraveyardCreaturesHaveChosenType if in_graveyard => {
                        out.chosen.extend(c.chosen_creature_type);
                    }
                    SE::OwnedCardsOffBattlefieldAreChosenTypeToo { filter }
                        if self.evaluate_requirement_on_card(filter, card, who) =>
                    {
                        out.chosen.extend(c.chosen_creature_type);
                    }
                    SE::OwnedCardsOffBattlefieldAreChosenType { filter }
                        if c.chosen_creature_type.is_some() && self.evaluate_requirement_on_card(filter, card, who) =>
                    {
                        out.chosen.clear();
                        out.every = false;
                        out.replaced = true;
                        out.chosen.extend(c.chosen_creature_type);
                    }
                    SE::OwnedCardsOffBattlefieldAreTypeToo { filter, creature_type }
                        if self.evaluate_requirement_on_card(filter, card, who) =>
                    {
                        out.chosen.push(*creature_type);
                    }
                    SE::OwnedCardsOffBattlefieldAreEveryCreatureType { filter }
                        if self.evaluate_requirement_on_card(filter, card, who) =>
                    {
                        out.every = true;
                    }
                    _ => {}
                }
            }
        }
        (out.every || !out.chosen.is_empty()).then_some(out)
    }

    /// Could a layer-6 effect be granting changeling (Maskwood Nexus, an
    /// animated Mutavault)? `false` is authoritative: the printed keyword
    /// list is the whole answer.
    pub(crate) fn changeling_grant_in_scope(&self) -> bool {
        !self.layer_reads_are_printed() && self.keyword_grant_in_scope(|k| *k == Keyword::Changeling)
    }

    /// CR 613.1d — does battlefield permanent `card` currently have card type
    /// `t` (Liquimetal Coating's artifact, an animation's creature)? Gated the
    /// way [`Self::computed_is_creature`] is; off the battlefield, printed.
    #[inline]
    pub(crate) fn computed_has_card_type(&self, card: &CardInstance, t: crate::card::CardType) -> bool {
        if self.layer_reads_are_printed() || (!card.bestowed && !self.card_type_change_in_scope()) {
            return card.definition.card_types.contains(&t);
        }
        self.computed_has_card_type_slow(card, t)
    }

    /// CR 613.1d — a land by its computed types (a creature under Ashaya, a Saproling under Life
    /// and Limb); printed off the battlefield.
    #[inline]
    pub(crate) fn is_land_now(&self, card: &CardInstance) -> bool {
        self.computed_has_card_type(card, crate::card::CardType::Land)
    }

    /// The lands `seat` controls, by computed types.
    pub(crate) fn lands_controlled_by(&self, seat: usize) -> usize {
        self.battlefield.iter().filter(|c| c.controller == seat && self.is_land_now(c)).count()
    }

    #[inline(never)]
    fn computed_has_card_type_slow(&self, card: &CardInstance, t: crate::card::CardType) -> bool {
        if self.battlefield.find_by_id(card.id).is_none() {
            return card.definition.card_types.contains(&t) || self.card_off_battlefield_gains_card_type(card, t);
        }
        self.computed_permanent_on(card)
            .map_or_else(|| card.definition.card_types.contains(&t), |cp| cp.card_types().contains(&t))
    }

    /// The creature type `p` can behold the most of (`count` at least) among
    /// creatures they control and creature cards in hand (`except` aside);
    /// ties go to the first type met. A changeling counts toward every type.
    pub(crate) fn beheld_creature_type(&self, p: usize, except: Option<CardId>, count: u32) -> Option<CreatureType> {
        let mine: Vec<CardId> =
            self.battlefield.iter().filter(|c| c.controller == p && self.permanent_is_creature(c.id)).map(|c| c.id).collect();
        let hand: Vec<&CardInstance> = self
            .players
            .get(p)?
            .hand
            .iter()
            .filter(|c| Some(c.id) != except && self.computed_is_creature(c))
            .collect();
        let mut seen: Vec<CreatureType> = Vec::new();
        for ct in mine
            .iter()
            .filter_map(|id| self.battlefield_find(*id))
            .chain(hand.iter().copied())
            .flat_map(|c| c.definition.subtypes.creature_types.iter().copied())
        {
            if !seen.contains(&ct) {
                seen.push(ct);
            }
        }
        let tally = |ct: CreatureType| {
            mine.iter().filter(|id| self.permanent_has_creature_type(**id, ct)).count()
                + hand.iter().filter(|c| self.card_off_battlefield_has_creature_type(c, ct)).count()
        };
        let mut best: Option<(CreatureType, usize)> = None;
        for ct in seen {
            let n = tally(ct);
            if n >= count as usize && best.is_none_or(|(_, b)| n > b) {
                best = Some((ct, n));
            }
        }
        best.map(|(ct, _)| ct)
    }
}

#[cfg(test)]
mod tests {
    use crate::card::{CreatureType, SelectionRequirement as R};
    use crate::catalog;

    /// The graveyard-card requirement read and the walker agree on a type an
    /// owner's static grants off the battlefield (Maskwood Nexus) and on the
    /// last-known controller of a card whose ability is on the stack — the
    /// two disagreements strict debug pods asserted on (seeds 63029, 65019).
    #[test]
    fn graveyard_requirement_reads_agree_with_the_walker() {
        let mut g = crate::game::multi_player_game(3);
        g.add_card_to_battlefield(1, catalog::maskwood_nexus());
        let bear = g.add_card_to_graveyard(1, catalog::grizzly_bears());
        let not_zombie = R::Creature.and(R::Not(std::sync::Arc::new(R::HasCreatureType(CreatureType::Zombie))));
        let card = g.players[1].graveyard.iter().find(|c| c.id == bear).unwrap().clone();
        // The debug assertion inside is the agreement check.
        assert!(!g.requirement_on_graveyard_card(&not_zombie, &card, 0, None), "every type: a Zombie");
        let mine = R::Creature.and(R::ControlledByYou);
        g.push_stack(
            crate::game::TriggerPush::new(bear, 1, crate::effect::Effect::Noop).build(),
        );
        assert!(g.requirement_on_graveyard_card(&mine, &card, 1, None));
        assert!(!g.requirement_on_graveyard_card(&mine, &card, 0, None));
    }

}
