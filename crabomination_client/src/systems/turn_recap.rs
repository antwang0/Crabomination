//! What the others did since your last turn: a small panel over the game log
//! when your turn starts — per opponent the spells, the attacks and their
//! damage, the permanents that came and went, the cards discarded — and what
//! it cost you.
//!
//! It never waits for an answer: clicks go past it, it leaves by itself when
//! you leave your first main phase, and its key shows it again until the next
//! one. The Settings row switches off its coming up unasked.
//!
//! Spells, attacks and discards are the events the log is made of; what came
//! and went, and life, are the table then and now, so a creature that was
//! blinked is no news.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use bevy::prelude::*;
use crabomination::card::CardId;
use crabomination::game::TurnStep;
use crabomination::net::{ClientView, GameEventWire as E};

use crate::game::CardNames;
use crate::keybinds::{Action, Keybinds, key_text};
use crate::net_plugin::{CurrentView, LatestServerEvents};
use crate::systems::game_ui::table_awareness::seat_color;
use crate::systems::game_ui::{InGameRoot, player_name};
use crate::theme::{self, HoverTint, UiFonts};
use crate::ui_button::{Button, Interaction};

/// The table at one moment, as far as the recap compares it.
#[derive(Default, Debug)]
struct Board {
    life: HashMap<usize, i32>,
    permanents: HashMap<CardId, (usize, String)>,
}

impl Board {
    fn of(cv: &ClientView) -> Self {
        Self {
            life: cv.players.iter().map(|p| (p.seat, p.life)).collect(),
            permanents: cv.battlefield.iter().map(|p| (p.id, (p.controller, p.name.clone()))).collect(),
        }
    }

    /// The names of what `seat` has here and not in `other`, in the order it
    /// came to the game.
    fn beyond(&self, other: &Board, seat: usize, but: &[CardId]) -> Vec<String> {
        let has = |board: &Board, id: &CardId| board.permanents.get(id).is_some_and(|(s, _)| *s == seat);
        let mut ids: Vec<&CardId> = self.permanents.keys().filter(|id| has(self, id) && !has(other, id) && !but.contains(id)).collect();
        ids.sort_unstable();
        ids.into_iter().map(|id| self.permanents[id].1.clone()).collect()
    }
}

/// What one player did, from the events.
#[derive(Default, Debug, Clone)]
struct Deeds {
    /// The spells, and whether each was countered.
    cast: Vec<(CardId, String, bool)>,
    attackers: Vec<String>,
    /// Combat damage to the viewer on this player's turns.
    hit_you: u32,
    drew: u32,
    discarded: Vec<String>,
}

/// One player's part of the recap.
#[derive(Debug, Clone, PartialEq)]
struct Part {
    seat: usize,
    name: String,
    lines: Vec<String>,
}

/// What has happened since the viewer's last turn, and the recap of the time
/// before that.
#[derive(Resource, Default, Clone)]
pub struct TurnRecap {
    /// The table as last seen while no one else has had a turn.
    board: Arc<Board>,
    /// The table when the viewer's last turn ended; none during theirs.
    since: Option<Arc<Board>>,
    deeds: BTreeMap<usize, Deeds>,
    /// Whose turn it is, by the events.
    active: usize,
    /// Combat damage is being dealt.
    combat: bool,
    last: Arc<Vec<Part>>,
    open: bool,
}

/// "Forest, Grizzly Bears ×2, and 3 more".
fn listed(names: &[String]) -> String {
    const MOST: usize = 5;
    let mut counts: Vec<(&str, usize)> = Vec::new();
    for name in names {
        match counts.iter_mut().find(|(n, _)| n == name) {
            Some((_, count)) => *count += 1,
            None => counts.push((name, 1)),
        }
    }
    // "and 1 more" takes the room of the one it leaves out.
    let shown = if counts.len() > MOST + 1 { MOST } else { counts.len() };
    let mut words: Vec<String> =
        counts[..shown].iter().map(|(name, n)| if *n > 1 { format!("{name} ×{n}") } else { name.to_string() }).collect();
    let rest: usize = counts[shown..].iter().map(|(_, n)| n).sum();
    if rest > 0 {
        words.push(format!("and {rest} more"));
    }
    words.join(", ")
}

impl TurnRecap {
    /// Follow the game: `events` led to `cv`. Whether the viewer's turn began
    /// with something to tell.
    fn follow(&mut self, events: &[E], cv: &ClientView, names: &CardNames) -> bool {
        let me = cv.your_seat;
        let mut news = false;
        for ev in events {
            let deeds = |all: &mut BTreeMap<usize, Deeds>, seat: usize, change: &dyn Fn(&mut Deeds)| change(all.entry(seat).or_default());
            match ev {
                E::TurnStarted { player, .. } => {
                    self.active = *player;
                    self.combat = false;
                    if *player == me || cv.shared_team_turns && cv.same_team(*player, me) {
                        if let Some(since) = self.since.take() {
                            self.last = Arc::new(parts(&since, &self.deeds, cv));
                            news = !self.last.is_empty();
                        }
                        self.deeds.clear();
                    } else {
                        self.open = false;
                        if self.since.is_none() {
                            self.since = Some(self.board.clone());
                            self.deeds.clear();
                        }
                    }
                }
                E::StepChanged(step) => {
                    self.combat = matches!(step, TurnStep::FirstStrikeDamage | TurnStep::CombatDamage);
                    if !matches!(step, TurnStep::Untap | TurnStep::Upkeep | TurnStep::Draw | TurnStep::PreCombatMain) {
                        self.open = false;
                    }
                }
                E::CombatResolved | E::FirstStrikeDamageResolved => self.combat = false,
                // The rest is what others do while the viewer has no turn.
                _ if self.since.is_none() => {}
                E::SpellCast { player, card_id, .. } => {
                    let name = names.get(*card_id);
                    deeds(&mut self.deeds, *player, &|d| d.cast.push((*card_id, name.clone(), false)));
                }
                E::SpellCountered { card_id, .. } => {
                    let spells = self.deeds.values_mut().flat_map(|d| &mut d.cast);
                    if let Some(spell) = spells.filter(|(id, ..)| id == card_id).last() {
                        spell.2 = true;
                    }
                }
                E::AttackerDeclared(id) => {
                    let name = names.get(*id);
                    deeds(&mut self.deeds, self.active, &|d| d.attackers.push(name.clone()));
                }
                E::DamageDealt { amount, to_player: Some(p), .. } if *p == me && self.combat => {
                    deeds(&mut self.deeds, self.active, &|d| d.hit_you += amount);
                }
                E::CardDrawn { player, .. } => deeds(&mut self.deeds, *player, &|d| d.drew += 1),
                E::CardDiscarded { player, card_id } => {
                    let name = names.get(*card_id);
                    deeds(&mut self.deeds, *player, &|d| d.discarded.push(name.clone()));
                }
                _ => {}
            }
        }
        if self.since.is_none() {
            self.board = Arc::new(Board::of(cv));
        }
        news
    }
}

/// What each opponent did and lost since the table was `since`, then what it
/// cost the viewer; those with nothing to tell are left out.
fn parts(since: &Board, deeds: &BTreeMap<usize, Deeds>, cv: &ClientView) -> Vec<Part> {
    let me = cv.your_seat;
    let now = Board::of(cv);
    let nothing = Deeds::default();
    let part = |seat: usize| {
        let did = deeds.get(&seat).unwrap_or(&nothing);
        let mine = seat == me;
        let line = |what: &str, names: &[String]| (!names.is_empty()).then(|| format!("{what} {}", listed(names)));
        let spells: Vec<String> =
            did.cast.iter().map(|(_, name, countered)| if *countered { format!("{name} (countered)") } else { name.clone() }).collect();
        let attack = line("Attacked with", &did.attackers).map(|attack| match did.hit_you {
            0 => attack,
            hit => format!("{attack}: {hit} damage to you"),
        });
        // What a spell became is told already.
        let cast: Vec<CardId> = did.cast.iter().map(|(id, ..)| *id).collect();
        let (got, lost) = (now.beyond(since, seat, &cast), since.beyond(&now, seat, &[]));
        let mut lines: Vec<String> =
            [line("Cast", &spells), attack, line("Got", &got), line("Lost", &lost)].into_iter().flatten().collect();
        // The viewer's own new turn may have drawn already.
        if !mine && did.drew > 1 {
            lines.push(format!("Drew {} cards", did.drew));
        }
        lines.extend(line("Discarded", &did.discarded));
        if let (Some(was), Some(is)) = (since.life.get(&seat), now.life.get(&seat))
            && was != is
        {
            lines.push(format!("Life {was} → {is}"));
        }
        let name = if mine { "You".to_string() } else { player_name(cv, seat) };
        (!lines.is_empty()).then_some(Part { seat, name, lines })
    };
    // In the order their turns came.
    let after_me = |seat: usize| (seat + cv.players.len() - me) % cv.players.len();
    let mut others: Vec<usize> = cv.players.iter().map(|p| p.seat).filter(|s| !cv.same_team(*s, me)).collect();
    others.sort_unstable_by_key(|s| after_me(*s));
    others.into_iter().chain([me]).filter_map(part).collect()
}

/// Fold this frame's events in, and open the recap when a turn of the
/// viewer's begins.
pub fn track_turn_recap(
    events: Res<LatestServerEvents>,
    view: Res<CurrentView>,
    names: Res<CardNames>,
    gameplay: Res<crate::config::GameplayConfig>,
    lesson: Res<crate::lesson::Lesson>,
    mut recap: ResMut<TurnRecap>,
) {
    let Some(cv) = &view.0 else { return };
    // A replay is watched, not played, and so is a table one has no seat at.
    if cv.read_only || cv.your_seat >= cv.players.len() || (events.0.is_empty() && !view.is_changed()) {
        return;
    }
    let was_open = recap.open;
    let now = recap.bypass_change_detection();
    let news = now.follow(&events.0, cv, &names);
    now.open &= cv.game_over.is_none();
    // The guided game's tips have its place.
    now.open |= news && gameplay.turn_recap && !lesson.is_coaching() && cv.game_over.is_none();
    if news || now.open != was_open {
        recap.set_changed();
    }
}

/// The panel.
#[derive(Component)]
pub struct RecapPanel;

#[derive(Component)]
pub struct RecapHide;

/// Its key shows and hides it, and so does its button.
pub fn toggle_turn_recap(
    keyboard: Res<ButtonInput<KeyCode>>,
    binds: Res<Keybinds>,
    text_input: crate::systems::input_guard::TextInputGuard,
    view: Res<CurrentView>,
    hide: Query<&Interaction, (Changed<Interaction>, With<RecapHide>)>,
    mut recap: ResMut<TurnRecap>,
) {
    // A prompt has the letters (a colour's are W U B R G).
    let asked = view.0.as_ref().is_none_or(|cv| cv.pending_decision.as_ref().is_some_and(|pd| pd.acting_player == cv.your_seat));
    let key = !asked && !text_input.typing() && binds.just_pressed(&keyboard, Action::Recap);
    if key {
        recap.open = !recap.open;
    } else if hide.iter().any(|i| *i == Interaction::Pressed) {
        recap.open = false;
    }
}

/// Draw the panel as the recap is. `game_ui::log` keeps it under the
/// opponents' panel, and the log under it.
pub fn sync_turn_recap(
    mut commands: Commands,
    recap: Res<TurnRecap>,
    ui_fonts: Res<UiFonts>,
    panel: Query<Entity, With<RecapPanel>>,
) {
    if !recap.is_changed() {
        return;
    }
    for e in &panel {
        commands.entity(e).despawn();
    }
    if !recap.open {
        return;
    }
    let tf = |size: f32| ui_fonts.tf(size);
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                top: Val::Px(120.0),
                right: Val::Px(10.0),
                width: Val::Px(280.0),
                padding: UiRect::all(Val::Px(8.0)),
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(4.0),
                ..default()
            },
            BackgroundColor(theme::hud_bg()),
            Pickable::IGNORE,
            RecapPanel,
            InGameRoot,
        ))
        .with_children(|p| {
            p.spawn((
                Node { justify_content: JustifyContent::SpaceBetween, align_items: AlignItems::Center, ..default() },
                Pickable::IGNORE,
            ))
            .with_children(|row| {
                row.spawn((Text::new("Since your last turn"), tf(13.0), TextColor(theme::ACCENT_GOLD), Pickable::IGNORE));
                row.spawn((
                    Button,
                    Node {
                        padding: UiRect::axes(Val::Px(6.0), Val::Px(2.0)),
                        border_radius: BorderRadius::all(theme::RADIUS_BUTTON),
                        ..default()
                    },
                    BackgroundColor(theme::BUTTON_NEUTRAL_BG),
                    HoverTint::new(theme::BUTTON_NEUTRAL_BG),
                    RecapHide,
                ))
                .with_children(|b| {
                    b.spawn((key_text(Action::Recap, "Hide ({})"), tf(12.0), TextColor(theme::TEXT_PRIMARY), Pickable::IGNORE));
                });
            });
            if recap.last.is_empty() {
                p.spawn((Text::new("Nothing yet"), tf(12.0), TextColor(theme::text_muted()), Pickable::IGNORE));
            }
            for part in recap.last.iter() {
                p.spawn((Text::new(part.name.clone()), tf(13.0), TextColor(seat_color(part.seat)), Pickable::IGNORE));
                for line in &part.lines {
                    p.spawn((
                        Text::new(line.clone()),
                        tf(12.0),
                        TextColor(theme::text_body()),
                        Node { margin: UiRect::left(Val::Px(8.0)), ..default() },
                        Pickable::IGNORE,
                    ));
                }
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crabomination::catalog;
    use crabomination::game::GameState;

    fn seen(g: &GameState) -> (ClientView, CardNames) {
        let cv = crabomination::server::view::project(g, 0);
        let mut names = CardNames::default();
        names.learn(&cv);
        (cv, names)
    }

    fn turn(player: usize) -> E {
        E::TurnStarted { player, turn: 5 }
    }

    fn told(recap: &TurnRecap) -> Vec<(&str, Vec<&str>)> {
        recap.last.iter().map(|p| (p.name.as_str(), p.lines.iter().map(String::as_str).collect())).collect()
    }

    /// An opponent's turn is told when the viewer's begins: the spells, the
    /// attack and its damage, what came and went, and what it cost.
    #[test]
    fn a_turn_is_told_when_the_next_one_begins() {
        let mut g = crabomination::game::two_player_game();
        let mine = g.add_card_to_battlefield(0, catalog::llanowar_elves());
        let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
        let mut recap = TurnRecap::default();
        let (cv, names) = seen(&g);
        assert!(!recap.follow(&[turn(0)], &cv, &names), "no turn of anyone else's before it");

        // On their turn they kill the elf, attack, play a land and get two
        // Treasures; a spell of theirs is countered.
        let bolt = g.add_card_to_graveyard(1, catalog::lightning_bolt());
        let guide = g.add_card_to_battlefield(1, catalog::goblin_guide());
        let opt = g.add_card_to_graveyard(1, catalog::opt());
        g.battlefield.retain(|c| c.id != mine);
        g.add_card_to_battlefield(1, catalog::forest());
        g.players[0].life = 15;
        let (cv, names) = seen(&g);
        let cast = |card_id| E::SpellCast { player: 1, card_id, face: Default::default() };
        let hit = |amount| E::DamageDealt { amount, to_player: Some(0), to_card: None };
        let theirs = [
            turn(1),
            E::CardDrawn { player: 1, card_id: bolt },
            cast(bolt),
            cast(guide),
            cast(opt),
            E::SpellCountered { card_id: opt, player: 0 },
            hit(1),
            E::StepChanged(TurnStep::DeclareAttackers),
            E::AttackerDeclared(bear),
            E::AttackerDeclared(guide),
            E::StepChanged(TurnStep::CombatDamage),
            hit(2),
            hit(2),
            E::CombatResolved,
            hit(1),
        ];
        assert!(!recap.follow(&theirs, &cv, &names));
        assert!(recap.follow(&[turn(0), E::StepChanged(TurnStep::Upkeep)], &cv, &names));
        let them = cv.players[1].name.as_str();
        assert_eq!(
            told(&recap),
            [
                (them, vec![
                    "Cast Lightning Bolt, Goblin Guide, Opt (countered)",
                    "Attacked with Grizzly Bears, Goblin Guide: 4 damage to you",
                    "Got Forest",
                ]),
                ("You", vec!["Lost Llanowar Elves", "Life 20 → 15"]),
            ]
        );
        // The viewer's own turn is no news, nor is a quiet one of theirs.
        assert!(!recap.follow(&[cast(bolt), hit(3), turn(1), turn(0)], &cv, &names));
        assert_eq!(told(&recap), []);
    }

    /// Several updates can come in one frame, with only the last table to
    /// see, and a pod tells each opponent apart, in turn order.
    #[test]
    fn a_whole_round_in_one_frame_is_told_apart() {
        let mut g = crabomination::game::multi_player_game(4);
        let (cv, names) = seen(&g);
        let mut recap = TurnRecap::default();
        recap.follow(&[turn(0)], &cv, &names);
        let bear = g.add_card_to_battlefield(2, catalog::grizzly_bears());
        g.add_card_to_battlefield(1, catalog::forest());
        g.players[3].life -= 2;
        let (cv, names) = seen(&g);
        let round = [
            turn(1),
            turn(2),
            E::SpellCast { player: 2, card_id: bear, face: Default::default() },
            E::CardDrawn { player: 2, card_id: CardId(900) },
            E::CardDrawn { player: 2, card_id: CardId(901) },
            turn(3),
            turn(0),
        ];
        assert!(recap.follow(&round, &cv, &names));
        let name = |seat: usize| cv.players[seat].name.as_str();
        let life = format!("Life {} → {}", cv.players[3].life + 2, cv.players[3].life);
        assert_eq!(
            told(&recap),
            [(name(1), vec!["Got Forest"]), (name(2), vec!["Cast Grizzly Bears", "Drew 2 cards"]), (name(3), vec![life.as_str()])]
        );
    }

    /// A long list is counted and cut short.
    #[test]
    fn a_long_list_is_cut_short() {
        let names = |s: &str| s.split(' ').map(String::from).collect::<Vec<_>>();
        assert_eq!(listed(&names("A B A")), "A ×2, B");
        assert_eq!(listed(&names("A B C D E F")), "A, B, C, D, E, F");
        assert_eq!(listed(&names("A B C D E F G G")), "A, B, C, D, E, and 3 more");
    }

    /// It opens by itself unless it is switched off, leaves with the first
    /// main phase, and its key brings it back.
    #[test]
    fn it_comes_and_goes_by_itself() {
        let mut g = crabomination::game::two_player_game();
        let (cv, names) = seen(&g);
        let mut app = App::new();
        app.insert_resource(CurrentView(Some(cv)))
            .insert_resource(names)
            .init_resource::<LatestServerEvents>()
            .init_resource::<crate::config::GameplayConfig>()
            .init_resource::<crate::lesson::Lesson>()
            .init_resource::<TurnRecap>()
            .add_systems(Update, track_turn_recap);
        g.players[0].life = 12;
        let (hurt, _) = seen(&g);
        let hear = |app: &mut App, events: &[E]| {
            app.world_mut().resource_mut::<LatestServerEvents>().0 = events.to_vec();
            app.world_mut().resource_mut::<CurrentView>().0 = Some(hurt.clone());
            app.update();
            app.world().resource::<TurnRecap>().open
        };
        app.update();
        assert!(!hear(&mut app, &[turn(1)]));
        assert!(hear(&mut app, &[turn(0)]));
        assert!(hear(&mut app, &[E::StepChanged(TurnStep::PreCombatMain)]));
        assert!(!hear(&mut app, &[E::StepChanged(TurnStep::BeginCombat)]));
        assert_eq!(told(app.world().resource::<TurnRecap>()), [("You", vec!["Life 20 → 12"])], "still there to ask for");
        app.world_mut().resource_mut::<crate::config::GameplayConfig>().turn_recap = false;
        assert!(!hear(&mut app, &[turn(1), E::StepChanged(TurnStep::Untap), turn(0)]), "switched off");
    }
}
