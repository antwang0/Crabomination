//! How each player has their side of the table: a portrait, a playmat and card
//! backs, each with the art of a card they like ([`Look`]). Yours is picked on
//! the menu's page for it ([`page`]) and kept in the config. Players online
//! are told which cards it is ([`ClientMsg::SetLook`]), so they see it too, and
//! each looks those cards' pictures up for themselves.

pub mod page;

use bevy::math::Affine2;
use bevy::prelude::*;
use crate::card::Table;
use crabomination::look::Look;
use crabomination::net::{ClientMsg, ClientView};

use crate::card::{CARD_BACK_PATH, CardMeshAssets, Spread, create_rounded_rect_mesh};
use crate::colors::ColorMode;
use crate::config::ConfigStore;
use crate::deck_tile::{Picture, Pictures, Shown, middle_of};
use crate::menu::AppState;
use crate::net_plugin::{CurrentView, NetOutbox, ServerLink};
use crate::systems::game_ui::InGameRoot;
use crate::systems::table_tint::{MAT_Y, ZONE_CORNER};
use crate::systems::watching::is_watching;

pub struct LooksPlugin;

impl Plugin for LooksPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Looks>()
            .init_resource::<Portraits>()
            .add_plugins(page::LookPagePlugin)
            .add_systems(Update, tell_server)
            .add_systems(
                Update,
                (read_looks, dress_backs, show_portraits, lay_mats)
                    .chain()
                    .before(crate::card::sync_seat_piles)
                    .before(crate::systems::game_ui::sync_battlefield_faces)
                    .before(crate::systems::game_ui::update_player_stats_chips)
                    .before(crate::systems::game_ui::update_opponent_stats_rows)
                    .run_if(in_state(AppState::InGame)),
            );
    }
}

/// Every seat's look, as this player has them shown.
#[derive(Resource, Default, PartialEq, Debug)]
pub struct Looks(Vec<Look>);

impl Looks {
    pub fn of(&self, seat: usize) -> &Look {
        static PLAIN: Look = Look { portrait: String::new(), mat: String::new(), back: String::new() };
        self.0.get(seat).unwrap_or(&PLAIN)
    }

    /// The asset path of the back of `owner`'s cards.
    pub fn back_path(&self, owner: usize) -> String {
        match self.of(owner).back.as_str() {
            "" => CARD_BACK_PATH.to_string(),
            name => crate::card::back::path(name),
        }
    }

    fn at(cv: &ClientView, store: &ConfigStore) -> Looks {
        let chosen = &store.0.look;
        let seats = cv.players.iter().map(|p| p.seat + 1).max().unwrap_or(0);
        let mut looks = vec![Look::default(); seats];
        for p in &cv.players {
            looks[p.seat] = if p.seat == cv.your_seat && !is_watching(cv) {
                // Just as it was picked, whatever the match began with.
                chosen.mine.clone()
            } else if chosen.others {
                p.look.clone()
            } else {
                Look { portrait: p.look.portrait.clone(), ..Look::default() }
            };
        }
        Looks(looks)
    }
}

fn read_looks(view: Res<CurrentView>, store: Res<ConfigStore>, mut looks: ResMut<Looks>) {
    if let Some(cv) = &view.0
        && (view.is_changed() || store.is_changed())
    {
        looks.set_if_neq(Looks::at(cv, &store));
    }
}

/// Give the player at seat 0 of a game on this computer their look, for the
/// record of it.
pub fn dress(world: &World, state: &mut crabomination::game::GameState) {
    let (Some(store), Some(player)) = (world.get_resource::<ConfigStore>(), state.players.first_mut()) else { return };
    if player.look != store.0.look.mine {
        player.look = store.0.look.mine.clone();
    }
}

/// Tell the server we are at what our look is, and when it changes.
fn tell_server(
    link: Res<ServerLink>,
    store: Res<ConfigStore>,
    outbox: Option<Res<NetOutbox>>,
    // What the server has, which begins with the usual one.
    mut told: Local<Look>,
) {
    if !link.is_changed() && !store.is_changed() {
        return;
    }
    let Some(outbox) = outbox.filter(|_| link.has_looks()) else {
        *told = Look::default();
        return;
    };
    if *told != store.0.look.mine {
        told.clone_from(&store.0.look.mine);
        outbox.submit_msg(ClientMsg::SetLook { look: told.clone() });
    }
}

/// Put each seat's back on its cards.
fn dress_backs(
    looks: Res<Looks>,
    assets: Option<Res<CardMeshAssets>>,
    server: Res<AssetServer>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut on: Local<Vec<String>>,
) {
    let Some(assets) = assets.filter(|_| looks.is_changed()) else { return };
    on.resize(assets.seat_backs.len(), CARD_BACK_PATH.into());
    for (seat, (material, on)) in assets.seat_backs.iter().zip(on.iter_mut()).enumerate() {
        let want = looks.back_path(seat);
        if *on != want
            && let Some(mut material) = materials.get_mut(material)
        {
            material.base_color_texture = Some(server.load(&want));
            *on = want;
        }
    }
}

/// Every seat's portrait, once its picture is there: the badges in the HUD are
/// made anew with every move, and would blink if they looked for it each time.
#[derive(Resource, Default)]
pub struct Portraits(Vec<Option<ImageNode>>);

impl Portraits {
    pub fn of(&self, seat: usize) -> Option<&ImageNode> {
        self.0.get(seat)?.as_ref()
    }
}

fn show_portraits(
    looks: Res<Looks>,
    pictures: Pictures,
    mut portraits: ResMut<Portraits>,
    mut asked: Local<Vec<Picture>>,
) {
    if looks.is_changed() {
        asked.resize_with(looks.0.len(), Picture::default);
        let mut have = vec![None; looks.0.len()];
        for (seat, (picture, look)) in asked.iter_mut().zip(&looks.0).enumerate() {
            if *picture.of() == look.portrait {
                have[seat] = portraits.0.get(seat).cloned().flatten();
            } else {
                *picture = Picture::new(&look.portrait);
            }
        }
        portraits.0 = have;
    }
    for (seat, picture) in asked.iter_mut().enumerate() {
        if !picture.of().is_empty()
            && portraits.of(seat).is_none()
            && let Some(Shown { image, art, .. }) = pictures.get(picture)
        {
            portraits.0[seat] = Some(ImageNode { image, rect: Some(middle_of(art, Vec2::ONE)), ..default() });
        }
    }
}

/// A playmat, under a seat's board.
#[derive(Component)]
struct Mat;

/// Of a picture's light, how much is left on a playmat: the cards on it are to
/// stay the brightest thing on the table.
const MAT_LIGHT: f32 = 0.42;
const CONTRAST_MAT_LIGHT: f32 = 0.18;

/// What the mats on the table were laid for: who sits at it, how far the rows
/// reach, the colors, and the pictures there were.
type Laid = (Table, Spread, ColorMode, Vec<Option<AssetId<Image>>>);

/// Lay the playmats out, each once its picture is there.
fn lay_mats(
    mut commands: Commands,
    view: Res<CurrentView>,
    looks: Res<Looks>,
    pictures: Pictures,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mats: Query<Entity, With<Mat>>,
    mut asked: Local<Vec<Picture>>,
    mut laid: Local<Option<Laid>>,
) {
    let Some(cv) = &view.0 else { return };
    let table = Table::of(cv);
    asked.resize_with(cv.players.len(), Picture::default);
    let seen: Vec<_> = asked
        .iter_mut()
        .enumerate()
        .map(|(seat, picture)| {
            let name = &looks.of(seat).mat;
            if picture.of() != name {
                *picture = Picture::new(name);
            }
            (!name.is_empty() && table.has(seat)).then(|| pictures.get(picture)).flatten()
        })
        .collect();
    let ids = seen.iter().map(|p| p.as_ref().map(|p| p.image.id())).collect();
    let now = (table, Spread::of(&cv.battlefield, table), ColorMode::now(), ids);
    // Leaving a match cleared them.
    let missing = mats.is_empty() && seen.iter().any(Option::is_some);
    if laid.as_ref() == Some(&now) && !missing {
        return;
    }
    for mat in &mats {
        commands.entity(mat).despawn();
    }
    for (seat, picture) in seen.into_iter().enumerate() {
        let Some(picture) = picture else { continue };
        let (min, max) = crate::card::layout::seat_board_outline(seat, table, &now.1);
        let board = Rect::new(min.x, min.z, max.x, max.z);
        let part = middle_of(picture.art, board.size());
        let light = if now.2.contrast { CONTRAST_MAT_LIGHT } else { MAT_LIGHT };
        let material = StandardMaterial {
            base_color: Color::srgb(light, light, light),
            base_color_texture: Some(picture.image),
            uv_transform: Affine2::from_scale_angle_translation(part.size() / picture.size, 0.0, part.min / picture.size),
            unlit: true,
            ..default()
        };
        commands.spawn((
            Mesh3d(meshes.add(create_rounded_rect_mesh(board.width(), board.height(), ZONE_CORNER, 8))),
            MeshMaterial3d(materials.add(material)),
            // Upright to whoever looks, as the cards on it are.
            Transform::from_xyz(board.center().x, MAT_Y, board.center().y)
                .with_rotation(Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2)),
            Mat,
            Pickable::IGNORE,
            InGameRoot,
        ));
    }
    *laid = Some(now);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn look(portrait: &str, mat: &str, back: &str) -> Look {
        Look { portrait: portrait.into(), mat: mat.into(), back: back.into() }
    }

    /// Yours is what you have picked last; another's is what the match has
    /// for them, with no mat or back if you would rather not see them. In a
    /// replay or a game you watch nobody is you.
    #[test]
    fn everyone_has_their_own_look() {
        let mut state = crabomination::demo::build_demo_state();
        state.players[0].look = look("Island", "Island", "Island");
        state.players[1].look = look("Ruin Crab", "Forest", "Sol Ring");
        let mut store = ConfigStore(Default::default());
        store.0.look.mine = look("Goblin Guide", "", "");
        let mut cv = crabomination::server::view::project(&state, 0);
        let seen = Looks::at(&cv, &store);
        assert_eq!(seen.0, [look("Goblin Guide", "", ""), look("Ruin Crab", "Forest", "Sol Ring")]);
        assert_eq!(*seen.of(7), Look::default());

        store.0.look.others = false;
        assert_eq!(Looks::at(&cv, &store).0, [look("Goblin Guide", "", ""), look("Ruin Crab", "", "")]);

        store.0.look.others = true;
        cv.read_only = true;
        assert_eq!(*Looks::at(&cv, &store).of(0), look("Island", "Island", "Island"));
    }

    /// A server is told once, again when it changes, and anew after the
    /// connection was lost; an older one isn't, nor is anyone told that a
    /// player has the usual look.
    #[test]
    fn a_server_is_told_of_your_look() {
        use crabomination::net::{PROTOCOL, Version};
        let (tx, rx) = std::sync::mpsc::channel();
        let mut app = App::new();
        app.init_resource::<ServerLink>()
            .insert_resource(ConfigStore(Default::default()))
            .insert_resource(NetOutbox::new(tx))
            .add_systems(Update, tell_server);
        let welcome = |app: &mut App, protocol| {
            let mut link = app.world_mut().resource_mut::<ServerLink>();
            link.open();
            app.update();
            let mut link = app.world_mut().resource_mut::<ServerLink>();
            link.version = Some(Version { protocol, oldest: 0 });
            app.update();
        };
        let told = || match rx.try_iter().collect::<Vec<_>>()[..] {
            [] => None,
            [ClientMsg::SetLook { ref look }] => Some(look.mat.clone()),
            ref more => panic!("{more:?}"),
        };
        let pick = |app: &mut App, mat: &str| {
            app.world_mut().resource_mut::<ConfigStore>().0.look.mine.mat = mat.into();
            app.update();
        };
        welcome(&mut app, PROTOCOL);
        assert_eq!(told(), None);
        pick(&mut app, "Forest");
        assert_eq!(told(), Some("Forest".into()));
        app.update();
        assert_eq!(told(), None);
        welcome(&mut app, PROTOCOL);
        assert_eq!(told(), Some("Forest".into()), "to a new connection");
        pick(&mut app, "");
        assert_eq!(told(), Some(String::new()));
        welcome(&mut app, 10);
        pick(&mut app, "Island");
        assert_eq!(told(), None, "to an older server");
    }
}
