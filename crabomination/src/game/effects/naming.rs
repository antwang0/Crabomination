//! "Choose a card name" (CR 201.3): the ask, and what its quick picks may show.

use crate::card::CardId;
use crate::decision::{Decision, DecisionAnswer};
use crate::effect::Effect;
use crate::game::GameState;
use crate::game::effects::EffectContext;
use crate::game::types::PendingEffectState;

impl GameState {
    /// The names a "choose a card name" prompt offers `namer`. A headless seat's are `hidden`, read out of hands and
    /// libraries, densest first. A person's are what they could know: cards in public zones, the opponents' first, then
    /// their own deck's by name. Any other name they type.
    pub(super) fn names_to_offer<'a>(&'a self, namer: usize, hidden: impl IntoIterator<Item = &'a str>) -> Vec<String> {
        if !self.poses_to_person(namer) {
            return super::rank_names_by_frequency(hidden);
        }
        let theirs = |seat: usize| !self.same_team(seat, namer);
        let seen = self
            .battlefield
            .iter()
            .chain(self.exile.iter())
            .chain(self.players.iter().flat_map(|p| p.graveyard.iter()))
            .filter(|c| !c.face_down && !c.is_token && !c.definition.is_basic());
        let (opposing, mine): (Vec<_>, Vec<_>) = seen.partition(|c| theirs(c.owner));
        let mut names = super::rank_names_by_frequency(opposing.iter().map(|c| c.definition.name));
        let me = &self.players[namer];
        let mut own: Vec<&str> = mine.iter().map(|c| c.definition.name).collect();
        own.extend(me.hand.iter().chain(me.library.iter()).map(|c| c.definition.name));
        own.sort_unstable();
        own.dedup();
        names.extend(own.into_iter().filter(|n| !names.iter().any(|m| m == n)).map(str::to_string).collect::<Vec<_>>());
        names
    }

    /// `namer`'s card name; a headless seat takes the first of `suggestions`.
    /// `None`: the question is parked, and `effect` runs again once answered.
    pub(super) fn name_a_card(
        &mut self,
        namer: usize,
        suggestions: Vec<String>,
        ctx: &EffectContext,
        effect: &Effect,
    ) -> Option<String> {
        if let Some(name) = self.scratch.names_this_resolution.get(&namer).cloned() {
            self.scratch.names_this_resolution.remove(&namer);
            return Some(name);
        }
        let decision = Decision::NameCard {
            source: ctx.source.unwrap_or(CardId(0)),
            source_name: ctx.source_name.unwrap_or_default().to_string(),
            suggestions,
            restriction: None,
        };
        if self.poses_choices(namer) {
            let pending = PendingEffectState::StashNamePending { player: namer };
            self.suspend_signal = Some(Box::new((decision, pending, effect.clone())));
            return None;
        }
        match self.decider.decide(&decision) {
            DecisionAnswer::NamedCard(name) => Some(name),
            _ => Some(String::new()),
        }
    }

    /// What a pod seat's `namer` would lock, best name first: a spell lock (Meddling Mage) an opponent's commander, an
    /// activation lock (Pithing Needle) a planeswalker or an ability that isn't mana, a damage shield (Gideon's
    /// Intervention) the biggest creature. `None` for a permanent that locks nothing.
    pub(super) fn names_to_lock(&self, namer: CardId, seat: usize) -> Option<Vec<&crate::card::CardInstance>> {
        use crate::effect::StaticEffect as SE;
        if !self.commander_game() {
            return None;
        }
        let source = self.battlefield_find(namer)?;
        let has = |f: fn(&SE) -> bool| self.live_statics(source).iter().any(|sa| f(&sa.effect));
        let spells = has(|e| {
            matches!(
                e,
                SE::NamedSpellCantBeCast
                    | SE::OpponentsCantCastNamed
                    | SE::NamedSpellTax { .. }
                    | SE::OpponentsNamedSpellTax { .. }
                    | SE::EnchantedPlayerNamedSpellTax { .. }
            )
        }) || source.definition.triggered_abilities.iter().any(|t| {
            matches!(t.event.filter, Some(crate::effect::Predicate::TriggerObjectNameMatchesNamedCard))
        });
        let abilities = has(|e| {
            matches!(
                e,
                SE::NamedSourcesAbilitiesCantBeActivated
                    | SE::NamedSourcesAbilitiesCantBeActivatedInclMana
                    | SE::NamedSourcesActivationTax { .. }
            )
        });
        let damage = has(|e| matches!(e, SE::PreventDamageToYouAndYoursFromNamed));
        if !(spells || abilities || damage) {
            return None;
        }
        let foes: Vec<usize> =
            (0..self.players.len()).filter(|&p| !self.same_team(p, seat) && self.players[p].is_alive()).collect();
        let mv = |c: &crate::card::CardInstance| c.definition.cost.cmc();
        let board = || self.battlefield.iter().filter(|c| foes.contains(&c.controller) && !c.face_down);
        let mut out: Vec<&crate::card::CardInstance> = Vec::new();
        if damage {
            let mut hitters: Vec<_> = board().filter(|c| self.computed_is_creature(c)).collect();
            let power = |c: &crate::card::CardInstance| self.computed_permanent(c.id).map_or(0, |cp| cp.power);
            hitters.sort_by_key(|c| std::cmp::Reverse(power(c)));
            out.extend(hitters);
        }
        if abilities {
            let walker = |c: &crate::card::CardInstance| self.computed_has_card_type(c, crate::card::CardType::Planeswalker);
            let works = |c: &&crate::card::CardInstance| {
                walker(c)
                    || c.definition.activated_abilities.iter().any(|a| !crate::game::actions::is_mana_ability(&a.effect))
            };
            let mut working: Vec<_> = board().filter(works).collect();
            working.sort_by_key(|c| std::cmp::Reverse((walker(c), !self.is_land_now(c), mv(c))));
            out.extend(working);
        }
        if spells {
            // Still to be cast: one in play is a lock for later.
            let mut leaders: Vec<_> = foes
                .iter()
                .flat_map(|&p| self.players[p].commanders.iter())
                .filter_map(|&id| self.find_card_anywhere(id))
                .collect();
            leaders.sort_by_key(|c| (self.battlefield_find(c.id).is_some(), std::cmp::Reverse(mv(c))));
            out.extend(leaders);
            // "A noncreature card name" (Council of the Absolute) is no commander's: what they hold, then what they cast.
            let mut held: Vec<_> = foes.iter().flat_map(|&p| self.players[p].hand.iter()).collect();
            held.sort_by_key(|c| std::cmp::Reverse(mv(c)));
            out.extend(held);
            out.extend(foes.iter().flat_map(|&p| self.players[p].graveyard.iter()));
        }
        let mut seen = std::collections::HashSet::new();
        out.retain(|c| seen.insert(c.definition.name));
        (!out.is_empty()).then_some(out)
    }

    /// A person's quick picks name only cards they could know of: the ranking
    /// a bot plays by reads the opponent's hand and library.
    pub(crate) fn without_hidden_names(&self, mut decision: Decision, seat: usize) -> Decision {
        let Decision::NameCard { suggestions, .. } = &mut decision else { return decision };
        if !self.poses_to_person(seat) {
            return decision;
        }
        let bit = crate::card::seat_bit(seat);
        let open = |c: &&crate::card::CardInstance| !c.face_down || c.controller == seat;
        let mut seen: std::collections::HashSet<&str> = std::collections::HashSet::new();
        seen.extend(self.battlefield.iter().chain(self.exile.iter()).filter(open).map(|c| c.definition.name));
        for (p, pl) in self.players.iter().enumerate() {
            seen.extend(pl.graveyard.iter().chain(pl.command.iter()).map(|c| c.definition.name));
            let hidden = pl.hand.iter().chain(pl.library.iter());
            seen.extend(hidden.filter(|c| p == seat || c.known_to & bit != 0).map(|c| c.definition.name));
        }
        suggestions.retain(|n| seen.contains(n.as_str()));
        decision
    }
}
