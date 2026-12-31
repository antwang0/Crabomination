//! The official rulings on a card, beside its text in the large view of it (Alt,
//! `ui::peek_popup`): asked for when a card is first looked at like that, on a thread
//! ([`crabomination_art::rulings`]).

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use bevy::input::mouse::{AccumulatedMouseScroll, MouseScrollUnit};
use bevy::prelude::*;
use crabomination_art::rulings::Ruling;

use crate::scryfall::CardArtDir;
use crate::theme::{self, UiFonts};

type Answer = Result<Vec<Ruling>, String>;

/// What has been said about the cards that were looked at.
#[derive(Resource, Default)]
pub(crate) struct Rulings {
    /// `None` until there is an answer.
    of: HashMap<String, Option<Answer>>,
    desk: Arc<Mutex<Desk>>,
}

/// What is to be looked up: the last card asked about comes first, as that is the one
/// being read.
#[derive(Default)]
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
struct Desk {
    to_do: Vec<String>,
    /// Whether someone is at it.
    busy: bool,
    done: Vec<(String, Answer)>,
}

/// How it stands with those on one card.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) enum Shown {
    /// Nothing to say, or it isn't a card that has any.
    Nothing,
    Asking,
    These(Vec<Ruling>),
    /// Why there is no answer.
    Failed(String),
}

impl Rulings {
    /// The ones on the card `name`, which are looked up if they haven't been.
    pub(crate) fn on(&mut self, name: &str, dir: &CardArtDir) -> Shown {
        // A browser doesn't look them up.
        if cfg!(target_arch = "wasm32") {
            return Shown::Nothing;
        }
        // Tokens and the like have none, and what basic lands do is no riddle.
        let known = crabomination::catalog::lookup_by_name(name).is_some_and(|def| !(def.is_basic() && def.is_land()));
        if !known {
            return Shown::Nothing;
        }
        match self.of.get(name) {
            Some(Some(Ok(said))) if said.is_empty() => Shown::Nothing,
            Some(Some(Ok(said))) => Shown::These(said.clone()),
            Some(Some(Err(why))) => Shown::Failed(why.clone()),
            Some(None) => Shown::Asking,
            None => {
                self.ask(name, dir);
                Shown::Asking
            }
        }
    }

    #[cfg(target_arch = "wasm32")]
    fn ask(&mut self, _: &str, _: &CardArtDir) {}

    #[cfg(not(target_arch = "wasm32"))]
    fn ask(&mut self, name: &str, dir: &CardArtDir) {
        self.of.insert(name.into(), None);
        let Ok(mut desk) = self.desk.lock() else { return };
        desk.to_do.push(name.into());
        if std::mem::replace(&mut desk.busy, true) {
            return;
        }
        let (at, dir) = (self.desk.clone(), dir.0.join("rulings"));
        let work = move || loop {
            let next = at.lock().ok().and_then(|mut desk| {
                let next = desk.to_do.pop();
                desk.busy = next.is_some();
                next
            });
            let Some(name) = next else { break };
            let said = crabomination_art::rulings::of(&name, &dir);
            if let Ok(mut desk) = at.lock() {
                desk.done.push((name, said));
            }
        };
        if std::thread::Builder::new().name("rulings".into()).spawn(work).is_err() {
            desk.busy = false;
        }
    }
}

pub(crate) struct RulingsPlugin;

impl Plugin for RulingsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Rulings>().add_systems(Update, (take_in, scroll));
    }
}

/// Take in what has been looked up. A failure is forgotten once the card isn't looked at
/// any more, for another try.
fn take_in(mut rulings: ResMut<Rulings>, read: Query<(), With<RulingList>>) {
    let done = rulings.desk.lock().map(|mut desk| std::mem::take(&mut desk.done)).unwrap_or_default();
    for (name, said) in done {
        rulings.of.insert(name, Some(said));
    }
    if read.is_empty() && rulings.of.values().any(|said| matches!(said, Some(Err(_)))) {
        rulings.of.retain(|_, said| !matches!(said, Some(Err(_))));
    }
}

/// The part of the large view that has them. The wheel moves it wherever the pointer is:
/// that is on the card.
#[derive(Component)]
pub(crate) struct RulingList;

pub(crate) fn spawn(p: &mut ChildSpawnerCommands, f: &UiFonts, shown: &Shown) {
    let (title, said) = match shown {
        Shown::Nothing => return,
        Shown::Asking => ("Looking up its rulings...".to_string(), &[][..]),
        Shown::Failed(why) => (format!("No rulings: {why}."), &[][..]),
        Shown::These(said) if said.len() == 1 => ("1 official ruling".into(), &said[..]),
        Shown::These(said) => (format!("{} official rulings", said.len()), &said[..]),
    };
    let node = Node {
        flex_direction: FlexDirection::Column,
        flex_shrink: 1.0,
        min_height: Val::ZERO,
        row_gap: Val::Px(6.0),
        padding: UiRect::all(Val::Px(12.0)),
        border_radius: BorderRadius::all(theme::RADIUS_PANEL),
        ..default()
    };
    p.spawn((node, BackgroundColor(theme::panel_bg()), Pickable::IGNORE)).with_children(|p| {
        let color = if said.is_empty() { theme::text_muted() } else { theme::ACCENT_GOLD };
        p.spawn((Text::new(title), f.tf(14.0), TextColor(color), Pickable::IGNORE));
        let list = Node {
            flex_direction: FlexDirection::Column,
            row_gap: Val::Px(8.0),
            min_height: Val::ZERO,
            overflow: Overflow::scroll_y(),
            ..default()
        };
        p.spawn((list, RulingList, Pickable::IGNORE)).with_children(|p| {
            for Ruling { date, text } in said {
                p.spawn((Node { flex_direction: FlexDirection::Column, flex_shrink: 0.0, ..default() }, Pickable::IGNORE)).with_children(|p| {
                    p.spawn((Text::new(date), f.tf(11.0), TextColor(theme::text_muted()), Pickable::IGNORE));
                    if crate::mana_text::has_pips(text) {
                        p.spawn((
                            Node { width: Val::Percent(100.0), ..default() },
                            crate::mana_text::ManaText::new(text.clone(), 13.0, theme::text_body()).wrapping(),
                            Pickable::IGNORE,
                        ));
                    } else {
                        p.spawn((Text::new(text), f.tf(13.0), TextColor(theme::text_body()), Pickable::IGNORE));
                    }
                });
            }
        });
    });
}

fn scroll(
    wheel: Option<Res<AccumulatedMouseScroll>>,
    mut lists: Query<(&mut ScrollPosition, &ComputedNode), With<RulingList>>,
) {
    let Some(by) = wheel.map(|w| match w.unit {
        MouseScrollUnit::Line => w.delta.y * crate::systems::scroll::SCROLL_LINE_PX,
        MouseScrollUnit::Pixel => w.delta.y,
    }) else {
        return;
    };
    for (mut at, node) in lists.iter_mut().filter(|_| by != 0.0) {
        let end = ((node.content_size.y - node.size.y) * node.inverse_scale_factor).max(0.0);
        at.y = (at.y - by).clamp(0.0, end);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A card is asked about once, and one without rulings is as good as a token.
    #[test]
    fn a_card_is_asked_about_once() {
        let dir = std::env::temp_dir().join(format!("crab-rulings-client-{}", std::process::id()));
        let art = CardArtDir(dir.clone());
        let mut app = App::new();
        app.init_resource::<Rulings>().add_systems(Update, take_in);
        let on = |app: &mut App, name: &str| app.world_mut().resource_mut::<Rulings>().on(name, &art);
        for name in ["Forest", "A card that isn't"] {
            assert_eq!(on(&mut app, name), Shown::Nothing, "{name}");
        }
        // As if they had been looked up.
        let ruling = Ruling { date: "2021-06-18".into(), text: "It is a bear.".into() };
        let desk = {
            let mut rulings = app.world_mut().resource_mut::<Rulings>();
            rulings.of.extend([("Grizzly Bears".into(), None), ("Shock".into(), None), ("Opt".into(), None)]);
            rulings.desk.clone()
        };
        assert_eq!(on(&mut app, "Shock"), Shown::Asking);
        desk.lock().unwrap().done = vec![
            ("Grizzly Bears".into(), Ok(vec![ruling.clone()])),
            ("Shock".into(), Ok(vec![])),
            ("Opt".into(), Err("offline".into())),
        ];
        let reading = app.world_mut().spawn(RulingList).id();
        app.update();
        assert_eq!(on(&mut app, "Grizzly Bears"), Shown::These(vec![ruling]));
        assert_eq!(on(&mut app, "Shock"), Shown::Nothing);
        assert_eq!(on(&mut app, "Opt"), Shown::Failed("offline".into()));
        app.world_mut().despawn(reading);
        app.update();
        assert!(!app.world().resource::<Rulings>().of.contains_key("Opt"), "the next look asks again");
        assert!(desk.lock().unwrap().to_do.is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }
}
