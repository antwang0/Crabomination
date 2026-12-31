//! The rules of the house (`crabomination::house`): a panel to set them in, for
//! games here from the menu ([`MenuFields::house`]) and for a table one hosts.

use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::prelude::*;
use crabomination::house::HouseRules;

use crate::menu::{AppState, MenuFields};
use crate::theme::{self, UiFonts};
use crate::ui_button::Interaction;
use crate::ui_kit::{self as ui, Look, button, button_with, note, panel, row, set_text, with_node};

/// What there is to start with; 0 is what the format has.
const LIVES: [u16; 7] = [0, 10, 20, 30, 40, 60, 100];
const MINUTES: [u8; 6] = [0, 10, 20, 30, 45, 60];

/// They were changed to these.
#[derive(Message, Clone, Copy, Debug, PartialEq)]
pub(crate) struct HouseSet(pub(crate) HouseRules);

/// Opens the panel for the games of the menu.
#[derive(Component)]
pub(crate) struct HouseButton;
/// A text that says what the menu has.
#[derive(Component)]
pub(crate) struct HouseText;

pub(crate) fn house_button(p: &mut ChildSpawnerCommands, f: &UiFonts) {
    button_with(p, f, "", Look::Plain, HouseButton, HouseText);
}

/// "30 life, free first mulligan", or what `none` says.
pub(crate) fn in_short(rules: HouseRules, none: &str) -> String {
    let mut line = rules.lines().join(", ");
    if let Some(at) = line.find(", ") {
        let (first, rest) = line.split_at(at);
        line = format!("{first}{}", rest.to_lowercase());
    }
    if line.is_empty() { none.into() } else { line }
}

/// The panel, while it is open.
#[derive(Resource, Default)]
pub(crate) struct HousePanel {
    open: bool,
    rules: HouseRules,
    /// Whether commanders have damage of their own in the game they are for.
    commander: bool,
}

impl HousePanel {
    pub(crate) fn open(&mut self, rules: HouseRules, commander: bool) {
        *self = HousePanel { open: true, rules, commander };
    }
}

#[derive(Component)]
struct Root;

#[derive(Component, Clone, Copy)]
enum Act {
    Life(u16),
    Minutes(u8),
    ToggleMulligan,
    ToggleCommanderDamage,
    AsUsual,
    Close,
}

pub(crate) struct HousePlugin;

impl Plugin for HousePlugin {
    fn build(&self, app: &mut App) {
        let here = |s: Res<State<AppState>>| matches!(s.get(), AppState::Menu | AppState::Lobby);
        app.init_resource::<HousePanel>()
            .add_message::<HouseSet>()
            .add_systems(OnExit(AppState::Menu), close)
            .add_systems(OnExit(AppState::Lobby), close)
            .add_systems(Update, (open, act, keep, sync, say).chain().run_if(here));
    }
}

fn open(
    buttons: Query<&Interaction, (Changed<Interaction>, With<HouseButton>)>,
    fields: Res<MenuFields>,
    mut panel: ResMut<HousePanel>,
) {
    if buttons.iter().any(|i| *i == Interaction::Pressed) {
        panel.open(fields.house, fields.has_commander_damage());
    }
}

fn close(mut panel: ResMut<HousePanel>, mut commands: Commands, roots: Query<Entity, With<Root>>) {
    panel.open = false;
    for root in &roots {
        commands.entity(root).despawn();
    }
}

fn act(
    pressed: Query<(&Interaction, &Act), Changed<Interaction>>,
    mut keys: MessageReader<KeyboardInput>,
    mut panel: ResMut<HousePanel>,
    mut set: MessageWriter<HouseSet>,
) {
    let esc = keys.read().any(|k| k.state.is_pressed() && k.logical_key == Key::Escape);
    if !panel.open {
        return;
    }
    let pressed = pressed.iter().find(|(i, _)| **i == Interaction::Pressed).map(|(_, act)| *act);
    let was = panel.rules;
    let rules = match pressed.or(esc.then_some(Act::Close)) {
        None => return,
        Some(Act::Close) => {
            panel.open = false;
            return;
        }
        Some(Act::Life(life)) => HouseRules { life, ..was },
        Some(Act::Minutes(clock_minutes)) => HouseRules { clock_minutes, ..was },
        Some(Act::ToggleMulligan) => HouseRules { free_mulligan: !was.free_mulligan, ..was },
        Some(Act::ToggleCommanderDamage) => HouseRules { no_commander_damage: !was.no_commander_damage, ..was },
        Some(Act::AsUsual) => HouseRules::default(),
    };
    if rules != was {
        panel.rules = rules;
        set.write(HouseSet(rules));
    }
}

/// Keep what is set for the games of the menu, where it is that one's.
fn keep(mut set: MessageReader<HouseSet>, state: Res<State<AppState>>, mut fields: ResMut<MenuFields>) {
    for HouseSet(rules) in set.read() {
        if *state.get() == AppState::Menu {
            fields.house = *rules;
        }
    }
}

fn say(fields: Res<MenuFields>, mut texts: Query<&mut Text, With<HouseText>>) {
    for mut text in &mut texts {
        set_text(&mut text, in_short(fields.house_rules(), "As usual"));
    }
}

fn sync(mut commands: Commands, now: Res<HousePanel>, fonts: Res<UiFonts>, roots: Query<Entity, With<Root>>) {
    if !now.is_changed() {
        return;
    }
    for root in &roots {
        commands.entity(root).despawn();
    }
    if !now.open {
        return;
    }
    let f = &*fonts;
    let rules = now.rules;
    let whole = Node {
        position_type: PositionType::Absolute,
        width: Val::Percent(100.0),
        height: Val::Percent(100.0),
        justify_content: JustifyContent::Center,
        align_items: AlignItems::Center,
        ..default()
    };
    let above = GlobalZIndex(theme::layer::MODAL);
    commands.spawn((whole, BackgroundColor(theme::OVERLAY_BG_HEAVY), above, Root)).with_children(|root| {
        let window = panel(root, f, "House rules", |p| {
            let own = Some(rules.life).filter(|life| !LIVES.contains(life));
            let label = |life: u16| if life == 0 { "Usual".into() } else { life.to_string() };
            let lives = LIVES.into_iter().chain(own);
            ui::choice(p, f, "Starting life", lives.map(|life| (label(life), life == rules.life, Act::Life(life))));
            let own = Some(rules.clock_minutes).filter(|n| !MINUTES.contains(n));
            let label = |n: u8| if n == 0 { "Off".into() } else { n.to_string() };
            let minutes = MINUTES.into_iter().chain(own);
            ui::choice(p, f, "Minutes each", minutes.map(|n| (label(n), n == rules.clock_minutes, Act::Minutes(n))));
            p.spawn(note(f, "A clock for each player, for the whole game. It runs while the game waits for them, and \
                             whoever has none left is out."));
            let about = "The first mulligan costs no card, as it is with three players or more.";
            ui::switch(p, f, "Free mulligan", about, rules.free_mulligan, Act::ToggleMulligan);
            if now.commander {
                let about = "Enough combat damage from one commander loses the game, whatever the life.";
                ui::switch(p, f, "Commander damage", about, !rules.no_commander_damage, Act::ToggleCommanderDamage);
            }
            p.spawn(Node { justify_content: JustifyContent::SpaceBetween, ..row(8.0) }).with_children(|r| {
                button(r, f, "As Usual", Look::Quiet, Act::AsUsual);
                button(r, f, "Done", Look::Primary, Act::Close);
            });
        });
        with_node(window, |mut n| n.width = Val::Px(520.0));
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_button_says_what_is_not_as_usual() {
        assert_eq!(in_short(HouseRules::default(), "As usual"), "As usual");
        let rules = HouseRules { life: 30, free_mulligan: true, ..Default::default() };
        assert_eq!(in_short(rules, ""), "30 life, free first mulligan");
    }
}
