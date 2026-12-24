//! The guided first game: a real match on a table set up for it
//! ([`table`]), with a coach that says what to do next and why ([`coach`]),
//! in a panel that points at the card or button it means ([`panel`]).
//!
//! Main menu → **Learn to Play**, which is offered outright to someone who
//! hasn't played here before. It needs a match on this machine, so the browser
//! build doesn't have it.

mod coach;
pub mod panel;
pub mod table;

use std::collections::HashSet;

use bevy::prelude::*;
use crabomination::game::TurnStep;

use crate::game::{AttackingState, BlockingState, TargetingState};
use crate::keybinds::{Action, Keybinds};
use crate::menu::AppState;
use crate::net_plugin::CurrentView;
use crate::systems::game_ui::FastForward;
use crate::systems::phase_bar::StopMode;
use coach::{Advice, Ask, Hands, Keys, Topic};

pub struct LessonPlugin;

impl Plugin for LessonPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Lesson>().add_systems(
            Update,
            (
                panel::press_panel,
                give_advice,
                finish,
                panel::sync_panel,
                panel::point_at_it,
            )
                .chain()
                .after(crate::systems::game_ui::sync_game_visuals)
                .run_if(in_state(AppState::InGame)),
        );
    }
}

/// The guided game, while it is the match on the table.
#[derive(Resource, Default)]
pub struct Lesson(Option<Run>);

struct Run {
    /// The player still wants telling.
    tips: bool,
    now: Option<Advice>,
    /// [`Advice::key`]s the player has been through.
    done: HashSet<&'static str>,
    learned: HashSet<Topic>,
    /// Since when there has been nothing for the player to do.
    idle_since: Option<f32>,
}

/// How long there is nothing to do before the panel says so. The Bot answers
/// in a moment, and most steps pass by themselves (`auto_advance_p0`): the
/// advice would blink.
const IDLE_SECS: f32 = 0.6;

impl Lesson {
    pub fn begin() -> Self {
        Lesson(Some(Run {
            tips: true,
            now: None,
            done: HashSet::new(),
            learned: HashSet::new(),
            idle_since: None,
        }))
    }

    /// Whether this is the guided game, tips or no tips.
    pub fn is_on(&self) -> bool {
        self.0.is_some()
    }

    /// Whether the coach is speaking.
    pub fn is_coaching(&self) -> bool {
        self.0.as_ref().is_some_and(|run| run.tips)
    }

    fn advice(&self) -> Option<&Advice> {
        self.0.as_ref().filter(|run| run.tips)?.now.as_ref()
    }

    /// Whether the panel is waiting for its Next: it has the keys then, or
    /// Space would pass the turn's first phase.
    pub fn has_keys(&self) -> bool {
        self.advice().is_some_and(|a| a.ask == Ask::Next)
    }

    /// Where the game stops for the player: where the lesson has something to
    /// say, whatever stops they have set for themselves. An instant in hand
    /// would stop it in each step of the turn.
    pub fn stop_mode(&self, step: TurnStep) -> Option<StopMode> {
        self.is_coaching().then_some(match step {
            TurnStep::PreCombatMain
            | TurnStep::DeclareAttackers
            | TurnStep::DeclareBlockers
            | TurnStep::PostCombatMain => StopMode::Auto,
            _ => StopMode::Skip,
        })
    }
}

impl Run {
    /// Say `next`. What was being said before it is done with.
    fn say(&mut self, next: Advice, now: f32) {
        if next.ask == Ask::Wait || next.key == coach::NOTHING_TO_DO {
            let since = *self.idle_since.get_or_insert(now);
            if now - since < IDLE_SECS && self.now.is_some() {
                return;
            }
        } else {
            self.idle_since = None;
        }
        match &self.now {
            Some(said) if said.key == next.key => {
                // The words for it stay as they were first put, unless what
                // to do has changed.
                if said.ask != next.ask || said.title != next.title {
                    self.now = Some(next);
                }
            }
            said => {
                self.done.extend(said.as_ref().map(|said| said.key));
                self.now = Some(next);
            }
        }
    }
}

fn give_advice(
    time: Res<Time>,
    view: Res<CurrentView>,
    targeting: Res<TargetingState>,
    attacking: Res<AttackingState>,
    blocking: Res<BlockingState>,
    ff: Res<FastForward>,
    binds: Res<Keybinds>,
    mut lesson: ResMut<Lesson>,
) {
    let Some(cv) = view.0.as_ref().filter(|cv| !cv.read_only && cv.players.len() == 2) else { return };
    // Read without writing: the panel is redrawn when the lesson changes.
    let Some(run) = lesson.bypass_change_detection().0.as_mut().filter(|run| run.tips) else { return };
    let hands = Hands {
        aiming: targeting.pending_card_id.filter(|_| targeting.active),
        attackers: attacking.plan.iter().map(|(id, _)| *id).collect(),
        blocker: blocking.selected_blocker,
        blocks: blocking.assignments.clone(),
        blocks_in: blocking.declared,
        passing: ff.armed(),
    };
    let keys = Keys {
        pass: binds.label(Action::Pass),
        attack: binds.label(Action::Attack),
        end_turn: binds.label(Action::EndTurn),
    };
    let next = coach::advise(cv, &hands, &keys, &run.done);
    let before = (run.now.clone(), run.learned.len());
    run.learned.extend(Topic::ALL.into_iter().filter(|topic| topic.shown_by(cv)));
    run.say(next, time.elapsed_secs());
    if before != (run.now.clone(), run.learned.len()) {
        lesson.set_changed();
    }
}

/// Played to its end, the lesson has said what the first game's welcome
/// would, and isn't offered again.
fn finish(view: Res<CurrentView>, lesson: Res<Lesson>, mut store: ResMut<crate::config::ConfigStore>) {
    let over = view.0.as_ref().is_some_and(|cv| cv.game_over.is_some());
    if over && lesson.is_on() && !store.0.gameplay.seen_intro {
        crate::config::update_store(&mut store, |config| config.gameplay.seen_intro = true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crabomination::card::CardId;
    use crabomination::game::{Attack, AttackTarget, GameAction, GameState, Target};
    use crabomination::net::{ClientView, HandCardView};
    use crabomination::server::bot::Bot;
    use crabomination::server::view::project;

    fn keys() -> Keys {
        Keys { pass: "Space".into(), attack: "A".into(), end_turn: "E".into() }
    }

    fn name_of(cv: &ClientView, id: CardId) -> String {
        let hand = cv.players[0].hand.iter().find_map(|h| match h {
            HandCardView::Known(k) if k.id == id => Some(k.name.clone()),
            _ => None,
        });
        hand.or_else(|| cv.battlefield.iter().find(|c| c.id == id).map(|c| c.name.clone())).expect("a card in sight")
    }

    /// Someone who does as they are told, by the clicks the client has for it
    /// (`game_ui::input`).
    struct Pupil {
        state: GameState,
        bot: table::PracticeBot,
        hands: Hands,
        lesson: Run,
        /// What was said, and to do what.
        heard: Vec<(&'static str, String)>,
        clock: f32,
    }

    impl Pupil {
        fn new() -> Self {
            let mut state = table::deal("Ann");
            // As the match seats a person at a client.
            state.players[0].manual_mana = true;
            Pupil {
                state,
                bot: table::PracticeBot::new(std::time::Duration::ZERO),
                hands: Hands::default(),
                lesson: Lesson::begin().0.expect("a run"),
                heard: Vec::new(),
                clock: 0.0,
            }
        }

        fn view(&self) -> ClientView {
            project(&self.state, 0)
        }

        fn listen(&mut self) -> Advice {
            let cv = self.view();
            self.clock += 1.0;
            let next = coach::advise(&cv, &self.hands, &keys(), &self.lesson.done);
            self.lesson.say(next, self.clock);
            let said = self.lesson.now.clone().expect("something to say");
            if self.heard.last().is_none_or(|(key, text)| *key != said.key || *text != said.text) {
                self.heard.push((said.key, said.text.clone()));
            }
            said
        }

        fn act(&mut self, action: GameAction) {
            let what = format!("{action:?}");
            if let Err(e) = self.state.perform_action(action) {
                panic!("{what} on turn {}, {:?}: {e:?}", self.state.turn_number, self.state.step);
            }
        }

        /// The Bot plays until it is the pupil's move.
        fn bot_moves(&mut self) {
            while !self.state.is_game_over()
                && let Some(action) = self.bot.next_action(&self.state, 1)
            {
                self.act(action);
            }
        }

        fn click(&mut self, id: CardId) {
            let cv = self.view();
            if let Some(card_id) = self.hands.aiming.take() {
                return self.cast(card_id, coach::target_of(Ask::Card(id), 1));
            }
            let card = cv.players[0].hand.iter().find_map(|h| match h {
                HandCardView::Known(k) if k.id == id => Some(k),
                _ => None,
            });
            match card {
                Some(k) if k.card_types.contains(&crabomination::card::CardType::Land) => {
                    self.act(GameAction::PlayLand(id));
                }
                Some(k) if k.needs_target => self.hands.aiming = Some(id),
                Some(_) => self.cast(id, None),
                None if cv.step == TurnStep::DeclareAttackers => self.hands.attackers.push(id),
                None => match self.hands.blocker.take() {
                    Some(blocker) => self.hands.blocks.push((blocker, id)),
                    None => self.hands.blocker = Some(id),
                },
            }
        }

        fn cast(&mut self, card_id: CardId, target: Option<Target>) {
            self.act(GameAction::CastSpell { card_id, target, additional_targets: vec![], mode: None, x_value: None });
        }

        /// Do the thing asked, or `instead` of it.
        fn follow(&mut self, ask: Ask) {
            let cv = self.view();
            let blocks_due = cv.step == TurnStep::DeclareBlockers && cv.declares_blocks(0) && !self.hands.blocks_in;
            match ask {
                Ask::Next => {
                    let said = self.lesson.now.take().expect("something was said");
                    self.lesson.done.insert(said.key);
                }
                Ask::Card(id) => self.click(id),
                Ask::TheBot => {
                    let card_id = self.hands.aiming.take().expect("a spell being aimed");
                    self.cast(card_id, coach::target_of(ask, 1));
                }
                Ask::Pass if blocks_due => {
                    self.hands.blocks_in = true;
                    let blocks = std::mem::take(&mut self.hands.blocks);
                    self.act(GameAction::DeclareBlockers(blocks));
                }
                Ask::Pass => self.act(GameAction::PassPriority),
                Ask::Attack => {
                    let picked = std::mem::take(&mut self.hands.attackers);
                    let all = cv.legal_attackers.clone();
                    let attack = |attacker| Attack { attacker, target: AttackTarget::Player(1) };
                    let who = if picked.is_empty() { all } else { picked };
                    self.act(GameAction::DeclareAttackers(who.into_iter().map(attack).collect()));
                }
                Ask::EndTurn => {
                    let turn = self.state.turn_number;
                    while self.state.turn_number == turn {
                        self.act(GameAction::PassPriority);
                        self.bot_moves();
                    }
                }
                Ask::Answer | Ask::Wait | Ask::Over => panic!("nothing to do on turn {}: {:?}", cv.turn, self.heard.last()),
            }
        }

        /// One thing said and done, unless the client passes this window by
        /// itself ([`Lesson::stop_mode`], and `auto_advance_p0`).
        fn step(&mut self) {
            self.bot_moves();
            if self.state.is_game_over() {
                return;
            }
            if self.state.step != TurnStep::DeclareBlockers {
                self.hands.blocks_in = false;
            }
            let cv = self.view();
            self.lesson.learned.extend(Topic::ALL.into_iter().filter(|t| t.shown_by(&cv)));
            let theirs = match cv.step {
                TurnStep::DeclareAttackers => !cv.battlefield.iter().any(|c| c.attacking),
                TurnStep::DeclareBlockers => !cv.declares_blocks(0) || self.hands.blocks_in,
                _ => true,
            };
            let quiet = (theirs && cv.active_player == 1)
                || Lesson::begin().stop_mode(cv.step) == Some(StopMode::Skip);
            if quiet && self.state.stack.is_empty() && self.state.pending_decision.is_none() {
                return self.act(GameAction::PassPriority);
            }
            let said = self.listen();
            self.follow(said.ask);
        }
    }

    /// Doing what the coach says, and nothing else, wins on the fifth turn of
    /// one's own, and brings up everything there is to learn.
    #[test]
    fn doing_as_told_wins_the_game() {
        let mut pupil = Pupil::new();
        for _ in 0..200 {
            if pupil.state.is_game_over() {
                break;
            }
            pupil.step();
        }
        let heard = &pupil.heard;
        for (key, text) in heard {
            println!("[{key}] {}", text.replace("\n\n", " / "));
        }
        assert_eq!(pupil.view().game_over, Some(Some(0)), "won: {heard:#?}");
        assert_eq!(pupil.state.turn_number, 9);
        let missed: Vec<_> = Topic::ALL.into_iter().filter(|t| !pupil.lesson.learned.contains(t)).collect();
        assert!(missed.is_empty(), "never came up: {missed:?}");
        let keys: Vec<_> = heard.iter().map(|(key, _)| *key).collect();
        for key in [
            "welcome", "hand", "land", "end-first", "bots-spell", "new-turn", "cast", "my-spell", "end-arrived",
            "attacked", "block", "block-whom", "block-confirm", "after-block", "burn", "aim", "to-combat",
            "attack-pick", "attack-confirm", "cast-after", "trick", "to-win",
        ] {
            assert_eq!(keys.iter().filter(|k| **k == key).count().min(1), 1, "never said: {key} in {keys:?}");
        }
        assert!(!keys.contains(&"pass"), "nowhere to stop with nothing to do: {keys:?}");
        assert!(pupil.state.players[0].life >= 19, "{}", pupil.state.players[0].life);
    }

    /// A pupil with ideas of their own. Whatever they do, the coach has
    /// something to say, and it can be done.
    #[test]
    fn the_coach_keeps_up_with_someone_who_wanders() {
        use rand::{RngExt, SeedableRng};
        for seed in 0..12 {
            let mut rng = rand::rngs::StdRng::seed_from_u64(seed);
            let mut pupil = Pupil::new();
            let mut wanders = crabomination::server::bot::HeuristicBot::new();
            for _ in 0..1500 {
                if pupil.state.is_game_over() {
                    break;
                }
                pupil.bot_moves();
                if pupil.state.is_game_over() {
                    break;
                }
                let own_idea = rng.random_range(0..3) == 0
                    && pupil.hands.aiming.is_none()
                    && pupil.hands.attackers.is_empty()
                    && pupil.hands.blocker.is_none()
                    && pupil.hands.blocks.is_empty();
                if pupil.state.pending_decision.is_some() {
                    assert_eq!(pupil.listen().ask, Ask::Answer);
                    let answer = wanders.next_action(&pupil.state, 0).expect("an answer");
                    pupil.act(answer);
                } else if own_idea {
                    // Pass, out of turn or in it; or what a bot would do.
                    let blocks_due = pupil.state.step == TurnStep::DeclareBlockers && pupil.view().declares_blocks(0);
                    if blocks_due && !pupil.hands.blocks_in {
                        pupil.hands.blocks_in = true;
                        pupil.act(GameAction::DeclareBlockers(vec![]));
                    } else if rng.random_range(0..2) == 0 {
                        pupil.act(GameAction::PassPriority);
                    } else if pupil.state.step == TurnStep::PreCombatMain
                        && let Some(action) = wanders.next_action(&pupil.state, 0)
                    {
                        pupil.act(action);
                    }
                } else {
                    pupil.step();
                }
            }
            assert!(pupil.state.is_game_over(), "seed {seed}: still going on turn {}", pupil.state.turn_number);
        }
    }

    /// Left alone, the Bot doesn't get stuck, and does win in the end.
    #[test]
    fn the_practice_bot_beats_someone_who_does_nothing() {
        let mut pupil = Pupil::new();
        while !pupil.state.is_game_over() {
            pupil.bot_moves();
            if pupil.state.is_game_over() {
                break;
            }
            if pupil.state.pending_decision.is_some() {
                let mut bot = crabomination::server::bot::HeuristicBot::new();
                let answer = bot.next_action(&pupil.state, 0).expect("an answer");
                pupil.act(answer);
            } else {
                pupil.act(GameAction::PassPriority);
            }
            assert!(pupil.state.turn_number < 100);
        }
        assert_eq!(pupil.view().game_over, Some(Some(1)));
    }

    /// A step that passes by itself doesn't put its advice up for a blink;
    /// one that stays does.
    #[test]
    fn nothing_to_do_is_said_only_when_it_lasts() {
        let advice = |key, ask| Advice { key, title: key.into(), text: String::new(), ask };
        let mut run = Lesson::begin().0.expect("a run");
        let said = |run: &Run| run.now.as_ref().map(|said| said.key);
        run.say(advice("end", Ask::EndTurn), 1.0);
        for idle in [advice(coach::NOTHING_TO_DO, Ask::Pass), advice("bots-turn", Ask::Wait)] {
            run.say(idle, 1.1);
            assert_eq!(said(&run), Some("end"));
        }
        run.say(advice("bots-turn", Ask::Wait), 1.0 + 2.0 * IDLE_SECS);
        assert_eq!(said(&run), Some("bots-turn"));
        run.say(advice("next-land", Ask::Pass), 3.0);
        run.say(advice("bots-turn", Ask::Wait), 3.1);
        assert_eq!(said(&run), Some("next-land"));
    }

    /// The advice names a card as the player sees it, and what it asks for by
    /// the key that does it.
    #[test]
    fn the_first_thing_to_do_is_a_land() {
        let mut pupil = Pupil::new();
        for _ in 0..2 {
            let said = pupil.listen();
            assert_eq!(said.ask, Ask::Next);
            pupil.follow(said.ask);
        }
        let said = pupil.listen();
        let Ask::Card(id) = said.ask else { panic!("{said:?}") };
        assert_eq!(name_of(&pupil.view(), id), "Mountain");
        pupil.follow(said.ask);
        let said = pupil.listen();
        assert_eq!(said.ask, Ask::EndTurn);
        assert!(said.text.contains("End Turn (E)"), "{}", said.text);
    }
}
