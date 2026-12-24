//! CR 608.2d — a choice an effect calls for as it resolves is the named
//! player's. Arms that read the engine's default first (`self.decider`) ask
//! here, so a seat at a UI — a person or a pod's bot — makes its own.

use crate::card::CardId;
use crate::decision::{Decision, DecisionAnswer, OptionalKind, PickValue};
use crate::effect::shortcut::{choose_some_then, chosen_one};
use crate::effect::{Effect, PlayerRef, Selector, Value, ZoneDest};
use crate::game::GameState;
use crate::game::effects::EffectContext;
use crate::game::types::{GameError, GameEvent, PendingEffectState};
use crate::mana::Color;

/// "Put a card milled this way into your hand": `max` of `ids`, or up to it.
pub(super) fn pick_to_hand(ids: Vec<CardId>, max: i32, up_to: bool) -> Effect {
    choose_some_then(
        Selector::ExactObjects(ids),
        PlayerRef::You,
        Value::Const(max),
        up_to,
        Effect::Move { what: chosen_one(), to: ZoneDest::Hand(PlayerRef::You) },
    )
}

impl GameState {
    /// Whether a mid-resolution choice is put to `seat`. A duel's bots prompt
    /// too, but were trained on the engine's default, so there only a player
    /// tapping their own mana is asked.
    pub(crate) fn poses_choices(&self, seat: usize) -> bool {
        self.seat_prompts(seat) && (self.commander_game() || self.players[seat].manual_mana)
    }

    /// [`Self::poses_choices`] for a choice where the engine's default plays
    /// better than a bot's generic answer: only a person is asked.
    pub(crate) fn poses_to_person(&self, seat: usize) -> bool {
        self.seat_prompts(seat) && self.players[seat].manual_mana
    }

    /// Ask each person with a Battletide Alchemist whether it prevents some of
    /// the `amount` about to be dealt to `seat` (CR 615); [`Self::team_shield_covers`]
    /// reads the answers until [`Self::clear_team_shields`].
    pub(crate) fn pose_team_shields(&mut self, seat: usize, amount: u32) {
        use crate::effect::StaticEffect;
        if amount == 0 || !self.players.iter().any(|p| p.manual_mana) {
            return;
        }
        let shields: Vec<(CardId, usize)> = self
            .battlefield
            .iter()
            .filter(|c| self.poses_to_person(c.controller))
            .filter(|c| {
                let shields = |s: &crate::effect::StaticAbility| {
                    matches!(s.effect, StaticEffect::ReduceDamageToYourTeamByCount { .. })
                };
                self.live_statics(c).iter().any(shields)
            })
            .map(|c| (c.id, c.controller))
            .collect();
        for (id, controller) in shields {
            let prompt = format!("Prevent some of the {amount} damage to {}?", self.players[seat].name);
            if let Some(yes) = self.person_says(controller, Some(id), prompt, OptionalKind::Neutral) {
                self.scratch.team_shields_asked.push((id, yes));
            }
        }
    }

    pub(crate) fn clear_team_shields(&mut self) {
        if !self.scratch.team_shields_asked.is_empty() {
            self.scratch.team_shields_asked.clear();
        }
    }

    /// Does `shield`'s "you may prevent" cover the damage being dealt to
    /// `seat`? Nobody asked: its own team's.
    pub(crate) fn team_shield_covers(&self, shield: &crate::card::CardInstance, seat: usize) -> bool {
        let asked = self.scratch.team_shields_asked.iter().find(|(id, _)| *id == shield.id);
        asked.map_or_else(|| self.same_team(shield.controller, seat), |&(_, yes)| yes)
    }

    /// [`Self::scale_damage_to`], a person's Battletide Alchemist asked.
    pub(crate) fn scale_damage_asking(
        &mut self,
        source: Option<CardId>,
        ent: crate::game::effects::EntityRef,
        amount: u32,
    ) -> u32 {
        if let crate::game::effects::EntityRef::Player(p) = ent {
            self.pose_team_shields(p, amount);
        }
        let scaled = self.scale_damage_to(source, ent, amount);
        self.clear_team_shields();
        scaled
    }

    /// An arm's one yes/no, before anything it changes. `None` is a suspend.
    pub(super) fn pose_bool(
        &mut self,
        seat: usize,
        prompt: String,
        source: CardId,
        kind: OptionalKind,
        effect: &Effect,
    ) -> Option<bool> {
        let yes = self.ask_seat_bool(&mut 0, seat, prompt, source, effect, kind)?;
        self.clear_answer_log();
        Some(yes)
    }

    /// "Each opponent exiles a … they own": every asked opponent of `you` picks
    /// one of its `options`, in turn order, before any moves (CR 101.4). The
    /// seats nobody asks are absent. `None` is a suspend.
    pub(super) fn each_opponent_picks_one(
        &mut self,
        you: usize,
        source: CardId,
        prompt: &str,
        options: impl Fn(&Self, usize) -> Vec<CardId>,
        effect: &Effect,
    ) -> Option<Vec<(usize, CardId)>> {
        let mut cursor = 0;
        let mut picks = Vec::new();
        for q in self.opponents_of(you) {
            if !self.poses_choices(q) {
                continue;
            }
            let candidates: Vec<(CardId, String)> = options(self, q)
                .into_iter()
                .filter_map(|id| self.find_card_anywhere(id).map(|c| (id, c.definition.name.to_string())))
                .collect();
            let Some(&(first, _)) = candidates.first() else { continue };
            let picked = self.ask_seat_cards_logged(
                &mut cursor,
                q,
                prompt.to_string(),
                source,
                candidates,
                1,
                1,
                PickValue::Cost,
                effect,
                vec![first],
            )?;
            picks.push((q, picked.first().copied().unwrap_or(first)));
        }
        if cursor > 0 {
            self.clear_answer_log();
        }
        Some(picks)
    }

    /// The colour a protective pick should name for `seat`: a removal spell
    /// aimed at one of `ids` names its own, else the opponents' densest.
    pub(super) fn hostile_color(&self, seat: usize, ids: &[CardId]) -> Color {
        self.stack_threat_color(seat, ids)
            .unwrap_or_else(|| self.densest_color_among_opponents_of(seat, &Color::ALL))
    }

    /// "The color of your choice", an arm's one ask, before anything it changes:
    /// a person's; `want` for a seat nobody plays. `None` is a suspend.
    pub(super) fn pose_color(&mut self, ctx: &EffectContext, legal: &[Color], want: Color, effect: &Effect) -> Option<Color> {
        let (seat, source) = (ctx.controller, ctx.source.unwrap_or(CardId(0)));
        if !self.poses_to_person(seat) || !self.seat_suspends(seat) {
            return Some(self.chosen_color_or(seat, ctx.source, legal, want));
        }
        self.drop_stale_answer_log(0, |a| matches!(a, DecisionAnswer::Color(_)));
        if let Some(DecisionAnswer::Color(c)) = self.scratch.resolution_answer_log.first().cloned() {
            self.clear_answer_log();
            return Some(if legal.contains(&c) { c } else { want });
        }
        self.park_color_ask(seat, source, legal.to_vec(), effect);
        None
    }

    fn park_color_ask(&mut self, seat: usize, source: CardId, legal: Vec<Color>, effect: &Effect) {
        self.suspend_signal = Some(Box::new((
            Decision::ChooseColor { source, legal },
            PendingEffectState::SeatColorAnswerPending { player: seat },
            effect.with_asked_seat(seat),
        )));
    }

    /// Whether an `AddMana` for `who` puts its colours to the person adding it. An
    /// auto-tap answers through its own decider, so it never does.
    pub(super) fn asks_mana_colors(&self, who: &PlayerRef, ctx: &EffectContext) -> bool {
        self.scratch.mana_color_ask.is_none()
            && !matches!(who, PlayerRef::PlayerOfYourChoice)
            && self.poses_to_person(ctx.controller)
            && self.seat_suspends(ctx.controller)
            && self.resolve_player(who, ctx) == Some(ctx.controller)
    }

    /// `Effect::AddMana` for a person: run it on the answers so far; if a pip's
    /// colour has none, undo the run and ask for it. Adding mana changes nothing
    /// but the pool, so the re-run finds the same questions.
    pub(super) fn add_mana_asking(
        &mut self,
        effect: &Effect,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
    ) -> Result<(), GameError> {
        let p = ctx.controller;
        self.drop_stale_answer_log(0, |a| matches!(a, DecisionAnswer::Color(_)));
        let (pool, kept) = (self.players[p].mana_pool.clone(), self.players[p].kept_mana_this_turn.clone());
        let mark = events.len();
        self.scratch.mana_color_ask = Some((0, None));
        let out = self.run_effect(effect, ctx, events);
        let (read, open) = self.scratch.mana_color_ask.take().unwrap_or_default();
        if self.suspend_signal.is_some() {
            return out;
        }
        if let Some(legal) = open {
            self.players[p].mana_pool = pool;
            self.players[p].kept_mana_this_turn = kept;
            events.truncate(mark);
            self.park_color_ask(p, ctx.source.unwrap_or(CardId(0)), legal, effect);
            return Ok(());
        }
        if read > 0 {
            self.clear_answer_log();
        }
        out
    }

    /// The next colour the person adding mana named, inside [`Self::add_mana_asking`];
    /// a palette with no answer yet is noted there, and the engine's pick stands in.
    pub(crate) fn posed_mana_color(&mut self, legal: &[Color]) -> Option<Color> {
        // Read first: a store unshares the scratch group (CLAUDE.md, CoW groups).
        self.scratch.mana_color_ask.as_ref()?;
        let next = self.scratch.mana_color_ask.as_ref().map_or(0, |(read, _)| *read);
        let logged = self.scratch.resolution_answer_log.get(next).cloned();
        let (read, open) = self.scratch.mana_color_ask.as_mut()?;
        if let [only] = legal {
            return Some(*only);
        }
        if open.is_some() {
            return None;
        }
        match logged {
            Some(DecisionAnswer::Color(c)) => {
                *read += 1;
                legal.contains(&c).then_some(c)
            }
            _ => {
                *open = Some(legal.to_vec());
                None
            }
        }
    }

    /// A choice made as a permanent enters, which has nowhere to park: a pod
    /// seat's policy answers it (`ask_entering`).
    pub(crate) fn as_enters_answer(&mut self, seat: usize, decision: &Decision) -> DecisionAnswer {
        if self.commander_game() { self.ask_entering(seat, decision) } else { self.decider.decide(decision) }
    }
}
