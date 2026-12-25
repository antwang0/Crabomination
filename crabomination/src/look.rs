//! How a player has their side of the table.

use serde::{Deserialize, Serialize};

/// The cards whose art a player has for a portrait, a playmat and card backs:
/// a name each, or empty for the usual ones. No picture of anyone's own goes
/// from one player to another, only which card it is.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Look {
    #[serde(skip_serializing_if = "String::is_empty")]
    pub portrait: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub mat: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub back: String,
}

impl Look {
    /// Whether it is the usual one.
    pub fn is_plain(&self) -> bool {
        *self == Look::default()
    }

    /// Without what is no card here, as a player with another version may send.
    pub fn known(mut self) -> Look {
        for name in [&mut self.portrait, &mut self.mat, &mut self.back] {
            if !name.is_empty() && crate::catalog::factory_by_name(name).is_none() {
                name.clear();
            }
        }
        self
    }
}
