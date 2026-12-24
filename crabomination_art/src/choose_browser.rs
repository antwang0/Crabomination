//! `choose.rs`, where there is nothing to choose: a browser shows the pictures
//! that it is served.

use std::path::Path;

use super::Progress;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Art {
    pub id: String,
    pub set: String,
    pub about: String,
}

#[derive(Debug, Default, Clone)]
pub struct Found {
    pub arts: Vec<Art>,
    pub more: bool,
}

#[derive(Debug, Clone, Copy)]
pub struct Sides {
    pub front: &'static str,
    pub back: Option<&'static str>,
}

const NOT_HERE: &str = "a browser can't change a card's picture";

pub fn arts_of(_name: &str, _page: usize) -> Result<Found, String> {
    Err(NOT_HERE.into())
}

impl Art {
    pub fn picture(&self) -> Result<Vec<u8>, String> {
        Err(NOT_HERE.into())
    }
}

pub fn choose(_assets_dir: &Path, _card: Sides, _art: Option<&Art>, _progress: &Progress) -> Result<(), String> {
    Err(NOT_HERE.into())
}

pub fn chosen(_assets_dir: &Path, _name: &str) -> Option<String> {
    None
}
