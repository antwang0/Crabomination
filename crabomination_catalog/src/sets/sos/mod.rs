//! Secrets of Strixhaven (SOS) — the Strixhaven setting's revisit.
//!
//! Cards listed in `docs/CARD_BACKLOG.md` (Strixhaven section). Each module groups cards by primary
//! type to mirror the rest of the catalog. The set introduces the five
//! two-color "schools" (Lorehold, Prismari, Quandrix, Silverquill,
//! Witherbloom); cards from a single school are kept together within their
//! type-bucket to make the school-level implementation status easy to
//! eyeball.

pub use super::no_abilities;

mod artifacts;
mod creatures;
mod enchantments;
mod instants;
mod lands;
mod mdfcs;
mod soa;
mod sorceries;
mod spg;

pub use artifacts::*;
pub use creatures::*;
pub use enchantments::*;
pub use instants::*;
pub use lands::*;
pub use mdfcs::*;
pub use soa::*;
pub use sorceries::*;
pub use spg::*;
