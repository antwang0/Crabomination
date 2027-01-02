#![allow(clippy::doc_lazy_continuation)]
#![allow(clippy::large_enum_variant)]

/// The version of the game, as its downloads and the menu name it: the same in
/// the client and the server.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

// The data model (card / mana / effect / static_str_serde / TurnStep / token
// factories) lives in `crabomination_base` and the catalog in
// `crabomination_catalog`, so card edits don't recompile the engine; both are
// re-exported under their original paths (`crabomination::card`, ...).
pub use crabomination_base::TurnStep;
pub use crabomination_base::{card, effect, mana, static_str_serde, sticker};

/// The card catalog, augmented with the name→factory registry. The registry
/// lives in this crate (rather than `crabomination_catalog`) because it
/// aggregates the cube, demo decks and SoS pools defined here.
pub mod catalog {
    pub use crabomination_catalog::*;

    pub use crate::card_registry::{all_known_factories, factory_by_name, lookup_arc_by_name, lookup_by_name};
}

mod card_registry;
pub mod audit;
pub mod adventure;
pub mod board;
pub mod boosters;
pub mod bracket;
pub mod card_ratings;
pub mod color_identity;

/// `CopyVec` — a `SmallVec` whose `Clone` is a memcpy; see the module.
pub use crabomination_base::copyvec;
pub use crabomination_base::oftenempty;
pub use crabomination_base::universes_beyond::is_universes_beyond;
pub mod climb;
pub mod combos;
pub mod command_decks;
pub mod command_draft;
pub mod cow;
pub mod crossplay;
pub mod cube;
pub mod daily;
pub mod decklist;
pub mod deck_around;
pub mod deck_helper;
pub mod deck_value;
pub mod deck_odds;
pub mod deck_upgrade;
pub mod deck_policy;
pub mod deck_race;
pub mod deck_test;
pub mod decision;
pub mod demo;
pub mod draft;
pub mod turn_draft;
pub mod dump_cards;
pub mod recommend;
pub mod famous_decks;
pub mod format;
pub mod fra_mode;
pub mod fxhash;
pub mod game;
pub mod characters;
pub mod horde;
pub mod house;
pub mod invite;
pub mod jumpstart;
pub mod kingdoms;
pub mod look;
pub mod momir;
pub mod net;
pub mod player;
pub mod pod;
pub mod printings;
pub mod replacement;
pub mod selfplay;
pub mod series;
pub mod server;
pub mod sideboard;
pub mod opening;
pub mod own_cube;
pub mod variant;
pub mod snapshot;
pub mod sos_mode;
pub mod stock_decks;
pub mod table_selfplay;
pub mod team;
pub mod zone;

/// `CardInstance` (in `crabomination_base`) round-trips through serde by card
/// *name* and rebuilds the definition via a resolver hook, which this installs.
/// It happens before `main`, so every binary and test binary linking this crate
/// can read a saved game without calling it. Only in a browser nothing happens
/// before `main`: call it first thing there.
pub fn set_up() {
    crabomination_base::set_card_resolver(card_registry::lookup_by_name);
}

#[ctor::ctor(unsafe)]
fn before_main() {
    set_up();
}
