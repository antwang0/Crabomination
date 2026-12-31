//! Deals with the other players in a game of three sides or more: "don't
//! attack me until my next turn" (`crabomination::net::Deal`).
//!
//! `,` or Deal in the corner opens the menu: whom to ask, and a few ready-made
//! deals with them. What waits for an answer is a banner at the top, for the one
//! who is asked and the one who asks. What stands is a chip beside the names of
//! the two, and is spelled out in the menu. Bots answer too, so a pod against
//! them has the menu as well.
//!
//! Nothing holds anyone to a deal; the server tells the table when one is
//! broken (`crabomination::server::deals`).

use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use crabomination::net::{ClientMsg, ClientView, Deal, DealStands, DealView, Promise};

use crate::keybinds::{Action, Keybinds};
use crate::net_plugin::{CurrentView, NetOutbox, ServerLink};
use crate::systems::esc::{EscFocus, EscSurface};
use crate::systems::game_ui::InGameRoot;
use crate::systems::game_ui::table_awareness::{seat_color, seat_label};
use crate::systems::input_guard::TextInputGuard;
use crate::systems::reactions::ReactionMenu;
use crate::systems::top_banners::{NARROW, Question, spawn_questions};
use crate::systems::watching::is_watching;
use crate::theme::{self, HoverTint, UiFonts};
use crate::ui_button::{Button, Interaction};

/// Whether the menu is open, and whom it is about.
#[derive(Resource, Default)]
pub struct DealMenu {
    pub open: bool,
    with: Option<usize>,
}

/// The open menu.
#[derive(Component)]
pub struct DealPanel;

/// What a press does.
#[derive(Component, Clone, Copy, PartialEq, Debug)]
pub enum Press {
    OpenOrClose,
    /// Make it about this player.
    With(usize),
    Offer { to: usize, deal: Deal },
    /// Answer this offer, or take our own back.
    Answer { id: u64, accept: bool },
    /// The menu between its buttons: nothing.
    Panel,
}

/// Whom we could make a deal with: the opponents who are still in, if there is
/// someone else to make it about.
pub fn partners(cv: &ClientView, link: &ServerLink) -> Vec<usize> {
    if is_watching(cv) || cv.game_over.is_some() || link.lost || !link.speaks(12) {
        return Vec::new();
    }
    let Some(me) = cv.players.iter().find(|p| p.seat == cv.your_seat && !p.eliminated) else { return Vec::new() };
    let mut sides: Vec<usize> = cv.players.iter().filter(|p| !p.eliminated).map(|p| p.team).collect();
    sides.sort_unstable();
    sides.dedup();
    if sides.len() < 3 {
        return Vec::new();
    }
    cv.players.iter().filter(|p| !p.eliminated && p.team != me.team).map(|p| p.seat).collect()
}

/// The deals to pick from with `with`, as we would put them to them.
fn ready_made(cv: &ClientView, partners: &[usize], with: usize) -> Vec<(String, Deal)> {
    let mut made = vec![
        ("Don't attack me until my next turn".to_string(), Deal { ask: Promise::NoAttack, give: Promise::Nothing }),
        ("Let's not attack each other".into(), Deal { ask: Promise::NoAttack, give: Promise::NoAttack }),
        ("Let's leave each other alone".into(), Deal { ask: Promise::LeaveAlone, give: Promise::LeaveAlone }),
    ];
    let team = |seat: usize| cv.players.iter().find(|p| p.seat == seat).map(|p| p.team);
    for &other in partners.iter().filter(|&&s| s != with && team(s) != team(with)) {
        let name = seat_label(&cv.players, cv.your_seat, other);
        let attack = Promise::Attack(other);
        made.push((format!("Attack {name}, and I won't attack you"), Deal { ask: attack, give: Promise::NoAttack }));
        made.push((format!("Let's both attack {name}"), Deal { ask: attack, give: attack }));
    }
    made
}

/// `deal` spelled out for us.
fn spelled_out(cv: &ClientView, d: &DealView) -> String {
    let words = d.deal.words(d.by, d.to, Some(cv.your_seat), |seat| seat_label(&cv.players, cv.your_seat, seat));
    let mut letters = words.chars();
    letters.next().map(|first| first.to_uppercase().chain(letters).collect()).unwrap_or_default()
}

/// What `seat`'s row says of the deals they are in: with whom, and whether they
/// are the one who broke it.
pub fn chips(cv: &ClientView, link: &ServerLink, seat: usize) -> Vec<(String, bool)> {
    let name = |s: usize| if s == cv.your_seat { "you".to_string() } else { seat_label(&cv.players, cv.your_seat, s) };
    link.deals
        .iter()
        .filter(|d| [d.by, d.to].contains(&seat))
        .filter_map(|d| {
            let other = if d.by == seat { d.to } else { d.by };
            match d.stands {
                DealStands::Offered => None,
                DealStands::Agreed => Some((format!("Deal with {}", name(other)), false)),
                DealStands::Broken { by } => (by == seat).then(|| (format!("Broke a deal with {}", name(other)), true)),
            }
        })
        .collect()
}

/// Tell each match whether the bots may offer us deals, and again when that is
/// changed. They do unless told otherwise, and not in a lesson, which has enough to
/// say.
pub fn tell_bots(
    gameplay: Res<crate::config::GameplayConfig>,
    lesson: Res<crate::lesson::Lesson>,
    link: Res<ServerLink>,
    view: Res<CurrentView>,
    outbox: Option<Res<NetOutbox>>,
    mut told: Local<Option<bool>>,
) {
    let Some(cv) = &view.0 else {
        *told = None;
        return;
    };
    let yes = gameplay.bot_deals && !lesson.is_coaching();
    // Whoever gets back into a game is still known for what they said.
    if told.unwrap_or(true) == yes || is_watching(cv) || !link.speaks(13) {
        return;
    }
    if let Some(outbox) = &outbox {
        outbox.submit_msg(ClientMsg::BotDeals { yes });
        *told = Some(yes);
    }
}

/// Open and close the menu, and send what is picked in it or in the banner.
#[allow(clippy::too_many_arguments)]
pub fn use_deal_menu(
    keyboard: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    touches: Res<Touches>,
    binds: Res<Keybinds>,
    text_input: TextInputGuard,
    esc: Res<EscFocus>,
    view: Res<CurrentView>,
    link: Res<ServerLink>,
    outbox: Option<Res<NetOutbox>>,
    presses: Query<(Ref<Interaction>, &Press)>,
    mut reactions: ResMut<ReactionMenu>,
    mut menu: ResMut<DealMenu>,
) {
    let press = presses.iter().find(|(i, _)| i.is_changed() && **i == Interaction::Pressed).map(|(_, press)| *press);
    let send = |msg: ClientMsg| {
        if let Some(outbox) = &outbox {
            outbox.submit_msg(msg);
        }
    };
    if let Some(Press::Answer { id, accept }) = press {
        send(ClientMsg::AnswerDeal { id, accept });
        return;
    }
    let partners = view.0.as_ref().map(|cv| partners(cv, &link)).unwrap_or_default();
    let (mut open, mut with) = (menu.open, menu.with.filter(|seat| partners.contains(seat)));
    if partners.is_empty() || text_input.typing() {
        open = false;
    } else {
        let clicked = mouse.just_pressed(MouseButton::Left) || touches.any_just_pressed();
        if press == Some(Press::OpenOrClose) || binds.just_pressed(&keyboard, Action::Deal) {
            open = !open;
        } else if esc.owns(EscSurface::Deals) || (clicked && press.is_none()) {
            open = false;
        }
        match press {
            Some(Press::With(seat)) => with = Some(seat),
            Some(Press::Offer { to, deal }) => {
                send(ClientMsg::OfferDeal { to, deal });
                open = false;
            }
            _ => {}
        }
        with = with.or(partners.first().copied());
    }
    if open && reactions.open {
        // The two have one place.
        if menu.open {
            open = false;
        } else {
            reactions.open = false;
        }
    }
    if menu.open != open || menu.with != with {
        (menu.open, menu.with) = (open, with);
    }
}

fn wide_button(parent: &mut ChildSpawnerCommands, fonts: &UiFonts, press: Press, label: &str, bg: Color, ink: Color) {
    let node = Node {
        padding: UiRect::axes(Val::Px(10.0), Val::Px(6.0)),
        border_radius: BorderRadius::all(theme::RADIUS_BUTTON),
        ..default()
    };
    parent.spawn((Button, press, node, BackgroundColor(bg), HoverTint::new(bg))).with_child((
        Text::new(label),
        fonts.tf(14.0),
        TextColor(ink),
        TextLayout::no_wrap(),
        Pickable::IGNORE,
    ));
}

/// What the menu shows.
#[derive(PartialEq)]
pub struct Shown {
    partners: Vec<(usize, String)>,
    with: usize,
    offers: Vec<(String, Deal)>,
    standing: Vec<(String, bool)>,
}

/// The menu over the corner.
pub fn sync_deal_panel(
    mut commands: Commands,
    menu: Res<DealMenu>,
    view: Res<CurrentView>,
    link: Res<ServerLink>,
    fonts: Res<UiFonts>,
    existing: Query<Entity, With<DealPanel>>,
    mut shown: Local<Option<Shown>>,
) {
    let want = view.0.as_ref().filter(|_| menu.open).zip(menu.with).map(|(cv, with)| {
        let all = partners(cv, &link);
        let standing = link.deals.iter().filter(|d| d.stands != DealStands::Offered).map(|d| match d.stands {
            DealStands::Broken { by } => {
                (format!("Broken by {}: {}", seat_label(&cv.players, cv.your_seat, by), spelled_out(cv, d)), true)
            }
            _ => (spelled_out(cv, d), false),
        });
        Shown {
            offers: ready_made(cv, &all, with),
            partners: all.iter().map(|&s| (s, seat_label(&cv.players, cv.your_seat, s))).collect(),
            with,
            standing: standing.collect(),
        }
    });
    if want == *shown && existing.is_empty() == want.is_none() {
        return;
    }
    existing.iter().for_each(|e| commands.entity(e).despawn());
    if let Some(want) = &want {
        const WIDTH: Val = Val::Px(330.0);
        let panel = Node {
            position_type: PositionType::Absolute,
            // Beside the control column.
            bottom: Val::Px(10.0),
            right: Val::Px(crate::systems::game_ui::COLUMN_WIDTH + 18.0),
            flex_direction: FlexDirection::Column,
            row_gap: Val::Px(5.0),
            padding: UiRect::all(Val::Px(10.0)),
            border: UiRect::all(Val::Px(1.0)),
            border_radius: BorderRadius::all(Val::Px(8.0)),
            ..default()
        };
        let root = (DealPanel, Button, Press::Panel, InGameRoot, GlobalZIndex(theme::layer::CHAT));
        let look = (BackgroundColor(theme::panel_bg()), BorderColor::all(theme::BUTTON_NEUTRAL_BG));
        let text = |label: &str, size: f32, ink: Color| {
            (Text::new(label), fonts.tf(size), TextColor(ink), Node { max_width: WIDTH, ..default() }, Pickable::IGNORE)
        };
        commands.spawn((panel, root, look)).with_children(|p| {
            p.spawn(text("Offer a deal to", 13.0, theme::ACCENT_GOLD));
            p.spawn(Node { column_gap: Val::Px(5.0), row_gap: Val::Px(5.0), flex_wrap: FlexWrap::Wrap, max_width: WIDTH, ..default() })
                .with_children(|r| {
                    for (seat, name) in &want.partners {
                        let on = *seat == want.with;
                        let bg = if on { theme::BUTTON_INFO_BG } else { theme::BUTTON_NEUTRAL_BG };
                        wide_button(r, &fonts, Press::With(*seat), name, bg, seat_color(*seat));
                    }
                });
            for (label, deal) in &want.offers {
                let offer = Press::Offer { to: want.with, deal: *deal };
                wide_button(p, &fonts, offer, label, theme::BUTTON_NEUTRAL_BG, theme::TEXT_PRIMARY);
            }
            for (line, broken) in &want.standing {
                let ink = if *broken { theme::text_danger() } else { theme::TEXT_INFO };
                p.spawn(text(line, 12.5, ink));
            }
            let note = "What you ask for holds until your next turn, what you promise until that turn is over. \
                        No rule holds anyone to it, but everyone hears of a broken deal.";
            p.spawn(text(note, 12.0, theme::text_secondary()));
        });
    }
    *shown = want;
}

/// The banner with the offers that wait for an answer.
#[derive(Component)]
pub struct OfferPanel;

/// A line of it.
#[derive(Component)]
pub struct OfferLine;

/// The offers that wait for us, or for someone we have asked.
fn waiting(cv: &ClientView, link: &ServerLink) -> Vec<(u64, String, bool)> {
    let offered = link.deals.iter().filter(|d| d.stands == DealStands::Offered);
    offered
        .filter_map(|d| {
            let name = |seat| seat_label(&cv.players, cv.your_seat, seat);
            if d.to == cv.your_seat {
                Some((d.id, format!("{} offers a deal: {}.", name(d.by), spelled_out(cv, d)), true))
            } else if d.by == cv.your_seat {
                Some((d.id, format!("{} has yet to answer your offer: {}.", name(d.to), spelled_out(cv, d)), false))
            } else {
                None
            }
        })
        .collect()
}

pub fn sync_offers(
    mut commands: Commands,
    view: Res<CurrentView>,
    link: Res<ServerLink>,
    fonts: Res<UiFonts>,
    windows: Query<&Window, With<PrimaryWindow>>,
    scale: Option<Res<UiScale>>,
    existing: Query<Entity, With<OfferPanel>>,
    mut shown: Local<(Vec<(u64, String, bool)>, bool)>,
) {
    let offers = view.0.as_ref().filter(|cv| cv.game_over.is_none() && !link.lost).map(|cv| waiting(cv, &link));
    let width = windows.single().map_or(f32::MAX, |w| w.width() / scale.map_or(1.0, |s| s.0));
    let want = (offers.unwrap_or_default(), width < NARROW);
    if *shown == want && existing.is_empty() == want.0.is_empty() {
        return;
    }
    existing.iter().for_each(|e| commands.entity(e).despawn());
    let question = |(id, text, asked): &(u64, String, bool)| {
        let answer = |accept| Press::Answer { id: *id, accept };
        let buttons = if *asked {
            vec![("Accept", theme::BUTTON_PRIMARY_BG, answer(true)), ("Decline", theme::BUTTON_DANGER_BG, answer(false))]
        } else {
            vec![("Withdraw", theme::BUTTON_NEUTRAL_BG, answer(false))]
        };
        Question { text: text.clone(), line: OfferLine, buttons }
    };
    spawn_questions(&mut commands, &fonts, OfferPanel, want.1, want.0.iter().map(question).collect());
    *shown = want;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crabomination::player::Player;

    fn table(you: usize, players: usize) -> ClientView {
        let names = ["Ann", "Bob", "Cid", "Dee"].into_iter().take(players).enumerate();
        let state = crabomination::game::GameState::new(names.map(|(i, name)| Player::new(i, name)).collect());
        crabomination::server::project(&state, you)
    }

    const TRUCE: Deal = Deal { ask: Promise::NoAttack, give: Promise::NoAttack };

    /// A duel has nobody to make a deal about, nor has a pod once it is one, and
    /// a player who is out makes none.
    #[test]
    fn deals_are_for_games_with_someone_else_in_them() {
        let link = ServerLink::default();
        assert!(partners(&table(0, 2), &link).is_empty());
        let mut pod = table(1, 4);
        assert_eq!(partners(&pod, &link), [0, 2, 3]);
        pod.players[2].eliminated = true;
        assert_eq!(partners(&pod, &link), [0, 3]);
        pod.players[1].eliminated = true;
        assert!(partners(&pod, &link).is_empty());
        let mut teams = table(0, 4);
        teams.players.iter_mut().for_each(|p| p.team = p.seat / 2);
        assert!(partners(&teams, &link).is_empty(), "two sides of two");
        let mut old = ServerLink::default();
        old.open();
        old.version = Some(crabomination::net::Version { protocol: 11, oldest: 0 });
        assert!(partners(&table(0, 3), &old).is_empty());
    }

    /// What is offered in three clicks makes sense, and says what it means.
    #[test]
    fn a_few_deals_are_ready_made() {
        let cv = table(0, 4);
        let made = ready_made(&cv, &[1, 2, 3], 2);
        let labels: Vec<&str> = made.iter().map(|(label, _)| label.as_str()).collect();
        assert_eq!(labels.len(), 7);
        assert!(labels.contains(&"Attack Bob, and I won't attack you") && labels.contains(&"Let's both attack Dee"));
        assert!(!labels.iter().any(|l| l.contains("Cid")), "not themselves");
        let truce = DealView { id: 1, by: 0, to: 2, deal: TRUCE, stands: DealStands::Offered };
        assert_eq!(
            spelled_out(&cv, &truce),
            "Cid won't attack you until your next turn, and you won't attack Cid until that turn is over"
        );
        let asked = DealView { by: 2, to: 0, ..truce };
        assert!(spelled_out(&cv, &asked).starts_with("You won't attack Cid until Cid's next turn, and Cid won't"));
    }

    /// An offer is a question for one player, news for the one who made it, and
    /// nothing to the rest; once agreed, it is on both their rows.
    #[test]
    fn an_offer_waits_for_an_answer() {
        let mut link = ServerLink::default();
        link.deals = vec![DealView { id: 5, by: 1, to: 2, deal: TRUCE, stands: DealStands::Offered }];
        let asks = |you| waiting(&table(you, 3), &link).into_iter().map(|(id, _, asked)| (id, asked)).collect::<Vec<_>>();
        assert_eq!([asks(0), asks(1), asks(2)], [vec![], vec![(5, false)], vec![(5, true)]]);
        assert!(chips(&table(0, 3), &link, 1).is_empty());
        link.deals[0].stands = DealStands::Agreed;
        assert!(waiting(&table(2, 3), &link).is_empty());
        assert_eq!(chips(&table(0, 3), &link, 1), [("Deal with Cid".to_string(), false)]);
        assert_eq!(chips(&table(2, 3), &link, 1), [("Deal with you".to_string(), false)]);
        link.deals[0].stands = DealStands::Broken { by: 2 };
        assert!(chips(&table(0, 3), &link, 1).is_empty());
        assert_eq!(chips(&table(0, 3), &link, 2), [("Broke a deal with Bob".to_string(), true)]);
    }

    /// The menu sends the offer picked in it, and the banner the answer.
    #[test]
    fn the_buttons_make_and_answer_deals() {
        use bevy::ecs::system::RunSystemOnce;
        let mut world = World::new();
        world.init_resource::<ButtonInput<KeyCode>>();
        world.init_resource::<ButtonInput<MouseButton>>();
        world.init_resource::<Touches>();
        world.init_resource::<Keybinds>();
        world.init_resource::<EscFocus>();
        world.init_resource::<ReactionMenu>();
        world.init_resource::<DealMenu>();
        world.init_resource::<ServerLink>();
        world.init_resource::<crate::systems::chat::ChatInputState>();
        world.init_resource::<crate::systems::debug_console::DebugConsoleState>();
        world.init_resource::<crate::systems::report::ReportState>();
        world.init_resource::<crate::systems::game_over::AutoRematchState>();
        world.insert_resource(CurrentView(Some(table(0, 3))));
        let (tx, rx) = std::sync::mpsc::channel();
        world.insert_resource(NetOutbox::new(tx));
        world.resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::Comma);
        world.run_system_once(use_deal_menu).unwrap();
        world.resource_mut::<ButtonInput<KeyCode>>().clear();
        let menu = world.resource::<DealMenu>();
        assert!(menu.open && menu.with == Some(1), "someone is picked from the start");
        let mut press = |press: Press| {
            let e = world.spawn((press, Interaction::Pressed)).id();
            world.run_system_once(use_deal_menu).unwrap();
            world.despawn(e);
            (world.resource::<DealMenu>().open, rx.try_iter().next())
        };
        assert!(matches!(press(Press::With(2)), (true, None)));
        let sent = press(Press::Offer { to: 2, deal: TRUCE });
        assert!(matches!(sent, (false, Some(ClientMsg::OfferDeal { to: 2, deal })) if deal == TRUCE));
        let sent = press(Press::Answer { id: 9, accept: true });
        assert!(matches!(sent, (_, Some(ClientMsg::AnswerDeal { id: 9, accept: true }))));
    }
}
