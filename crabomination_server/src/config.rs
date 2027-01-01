//! Boot-time configuration: format selection, decklist overrides, and
//! environment-variable parsing.

use std::env;
use std::time::Duration;

use crabomination::cube::build_cube_state;
use crabomination::demo::{build_commander_state, build_demo_state};
use crabomination::game::GameState;
use crabomination::jumpstart;
use crabomination::net::LobbyFormat;

/// Match format, read from the environment once at boot.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Format {
    Demo,
    Cube,
    Sos,
    Commander,
    Sealed,
    Jumpstart,
    Momir,
}

impl Format {
    pub(crate) fn from_env() -> Self {
        Self::parse(env::var("CRAB_FORMAT").ok().as_deref())
    }

    /// Pure parser for `CRAB_FORMAT` (case-insensitive, trimmed); unknown values
    /// warn and fall back to demo.
    pub(crate) fn parse(raw: Option<&str>) -> Self {
        let value = raw.map(|s| s.trim().to_ascii_lowercase());
        match value.as_deref() {
            Some("cube") => Self::Cube,
            Some("sos") | Some("strixhaven") => Self::Sos,
            Some("commander") | Some("edh") => Self::Commander,
            Some("sealed") => Self::Sealed,
            Some("jumpstart") => Self::Jumpstart,
            Some("momir") => Self::Momir,
            Some("demo") | Some("") | None => Self::Demo,
            Some(_) => {
                eprintln!(
                    "warning: CRAB_FORMAT={:?} not recognized — \
                     falling back to demo. Valid: \"demo\" | \"cube\" | \"sos\" | \"commander\" | \"sealed\" | \
                     \"jumpstart\" | \"momir\".",
                    raw.unwrap_or_default()
                );
                Self::Demo
            }
        }
    }
    /// Decklist-override env keys this format ignores: only demo honors
    /// `CRAB_DECK` / `CRAB_BOT_DECK`. Takes the present keys, so it is testable
    /// without the environment.
    pub(crate) fn ignored_override_keys<'a>(&self, set_keys: &[&'a str]) -> Vec<&'a str> {
        if matches!(self, Self::Demo) {
            return Vec::new();
        }
        ["CRAB_DECK", "CRAB_BOT_DECK"]
            .into_iter()
            .filter(|k| set_keys.contains(k))
            .collect()
    }

    pub(crate) fn build(&self) -> GameState {
        // Warn when deck overrides are set for a format that won't use them.
        let present: Vec<&str> = ["CRAB_DECK", "CRAB_BOT_DECK"]
            .into_iter()
            .filter(|k| env::var(k).is_ok())
            .collect();
        for key in self.ignored_override_keys(&present) {
            eprintln!(
                "warning: {key} is set but ignored in {} format \
                 (deck overrides apply only to the demo format).",
                self.label(),
            );
        }
        match self {
            Self::Demo => {
                let overrides = deck_overrides();
                if overrides.seat0.is_some() || overrides.seat1.is_some() {
                    let seat0 = overrides
                        .seat0
                        .clone()
                        .unwrap_or_else(|| crabomination::demo::brg_combo_deck().to_vec());
                    let seat1 = overrides
                        .seat1
                        .clone()
                        .unwrap_or_else(|| crabomination::demo::goryos_vengeance_deck().to_vec());
                    crabomination::draft::build_draft_match_state(
                        seat0,
                        seat1,
                        "Player 1".into(),
                        "Player 2".into(),
                    )
                } else {
                    build_demo_state()
                }
            }
            Self::Cube => build_cube_state(),
            Self::Sos => crabomination::sos_mode::build_sos_state(),
            Self::Commander => build_commander_state(),
            Self::Sealed => crabomination::selfplay::build_sealed_state(),
            Self::Jumpstart => {
                let deck = || jumpstart::deck(jumpstart::any(&mut rand::rng()));
                jumpstart::deal(&[deck(), deck()])
            }
            Self::Momir => crabomination::momir::deal(2, true),
        }
    }
    pub(crate) fn label(&self) -> &'static str {
        match self {
            Self::Demo => "demo",
            Self::Cube => "cube",
            Self::Sos => "sos",
            Self::Commander => "commander",
            Self::Sealed => "sealed",
            Self::Jumpstart => "jumpstart",
            Self::Momir => "momir",
        }
    }
    /// The lobby's format with the same games: which bot plays them.
    pub(crate) fn to_lobby(self) -> LobbyFormat {
        match self {
            Self::Demo => LobbyFormat::Constructed,
            Self::Cube => LobbyFormat::Cube,
            Self::Sos => LobbyFormat::Sos,
            Self::Commander => LobbyFormat::Commander,
            Self::Sealed => LobbyFormat::Sealed,
            Self::Jumpstart => LobbyFormat::Jumpstart,
            Self::Momir => LobbyFormat::Momir,
        }
    }
    /// Map a wire `LobbyFormat` onto the local stats bucket. Modern (the
    /// client label for the demo decklists) folds into `Demo`.
    pub(crate) fn from_lobby(f: LobbyFormat) -> Self {
        match f {
            LobbyFormat::Constructed => Self::Demo,
            LobbyFormat::Cube => Self::Cube,
            LobbyFormat::Sos => Self::Sos,
            LobbyFormat::Commander => Self::Commander,
            LobbyFormat::Sealed => Self::Sealed,
            LobbyFormat::Jumpstart => Self::Jumpstart,
            LobbyFormat::Momir => Self::Momir,
        }
    }
}

/// Decklist overrides for demo-format matches, loaded once at boot from
/// `CRAB_DECK` (seat 0) / `CRAB_BOT_DECK` (seat 1).
#[derive(Default)]
pub(crate) struct DeckOverrides {
    seat0: Option<Vec<crabomination::cube::CardFactory>>,
    seat1: Option<Vec<crabomination::cube::CardFactory>>,
}

pub(crate) fn deck_overrides() -> &'static DeckOverrides {
    static OVERRIDES: std::sync::OnceLock<DeckOverrides> = std::sync::OnceLock::new();
    OVERRIDES.get_or_init(|| DeckOverrides {
        seat0: load_deck_env("CRAB_DECK"),
        seat1: load_deck_env("CRAB_BOT_DECK"),
    })
}

/// Construction format `CRAB_DECK` / `CRAB_BOT_DECK` are validated against
/// (`CRAB_DECK_FORMAT`); `CRAB_FORMAT` instead picks the kind of match.
pub(crate) fn deck_format_from_env() -> crabomination::format::Format {
    parse_deck_format(env::var("CRAB_DECK_FORMAT").ok().as_deref())
}

/// Pure parser for `CRAB_DECK_FORMAT` (case-insensitive, trimmed); unknown
/// values warn and fall back to Modern.
pub(crate) fn parse_deck_format(raw: Option<&str>) -> crabomination::format::Format {
    use crabomination::format::Format as F;
    let value = raw.map(|s| s.trim().to_ascii_lowercase());
    match value.as_deref() {
        Some("standard") => F::Standard,
        Some("pioneer") => F::Pioneer,
        Some("legacy") => F::Legacy,
        Some("vintage") => F::Vintage,
        Some("pauper") => F::Pauper,
        Some("commander") | Some("edh") => F::Commander,
        Some("freeform") | Some("none") => F::Freeform,
        Some("modern") | Some("") | None => F::Modern,
        Some(_) => {
            eprintln!(
                "warning: CRAB_DECK_FORMAT={:?} not recognized — falling back to modern. \
                 Valid: standard | pioneer | modern | legacy | vintage | pauper | freeform.",
                raw.unwrap_or_default()
            );
            F::Modern
        }
    }
}

/// Why the demo match, two players at 20 life with no command zone, can't
/// play a deck built for `format`.
fn refused_deck_format(format: crabomination::format::Format) -> Option<&'static str> {
    (format == crabomination::format::Format::Commander).then_some(
        "CRAB_DECK_FORMAT=commander isn't supported: these decks are for the two-player demo match. \
         Bring a Commander list to a Commander table in the lobby instead.",
    )
}

/// Read, parse and validate the decklist at `$key` against
/// `CRAB_DECK_FORMAT`. Exits on a bad list rather than silently serve the
/// wrong deck.
pub(crate) fn load_deck_env(key: &str) -> Option<Vec<crabomination::cube::CardFactory>> {
    let path = env::var(key).ok()?;
    let format = deck_format_from_env();
    if let Some(why) = refused_deck_format(format) {
        eprintln!("{key}: {why}");
        std::process::exit(1);
    }
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| {
        eprintln!("{key}: can't read {path}: {e}");
        std::process::exit(1);
    });
    let parsed = crabomination::decklist::parse_decklist(&text);
    if !parsed.unknown.is_empty() {
        eprintln!("{key}: {} card(s) not in the catalog:", parsed.unknown.len());
        for u in &parsed.unknown {
            eprintln!("  {u}");
        }
        std::process::exit(1);
    }
    // CR 100.2a / 100.4a: main-deck legality, sideboard size,
    // combined four-of count and card lists in one pass, so every
    // reason is reported at once.
    let deck = crabomination::format::Deck {
        main: parsed.main.iter().map(|f| f()).collect(),
        commanders: Vec::new(),
        sideboard: parsed.sideboard.iter().map(|f| f()).collect(),
    };
    if let Err(errs) = crabomination::format::validate_full_deck(&deck, format) {
        eprintln!("{key}: deck is not {format:?}-legal:");
        for e in &errs {
            eprintln!("  - {e}");
        }
        std::process::exit(1);
    }
    eprintln!(
        "{key}: loaded {} cards (+{} sideboard) from {path}",
        parsed.main.len(),
        parsed.sideboard.len()
    );
    Some(parsed.main)
}

/// Default wait for a pair's second client (`CRAB_PAIRING_TIMEOUT_SECS`).
pub(crate) const DEFAULT_PAIRING_TIMEOUT: Duration = Duration::from_secs(300);

/// Cap on `CRAB_PAIRING_TIMEOUT_SECS` (24 h); larger values clamp, since an
/// unbounded wait would pin a slot for a seat 0 that never pairs.
pub(crate) const MAX_PAIRING_TIMEOUT: Duration = Duration::from_secs(24 * 60 * 60);

/// Default total concurrent connection slots. A pair match consumes 2.
pub(crate) const DEFAULT_MAX_CONNS: usize = 100;

/// Default concurrent connection slots from any one remote IP.
pub(crate) const DEFAULT_MAX_CONNS_PER_IP: usize = 5;

/// Cap on `CRAB_MAX_CONNS` / `CRAB_MAX_CONNS_PER_IP`; larger values clamp,
/// so a typo can't reserve an absurd slot / file-descriptor budget.
pub(crate) const MAX_CONNS_CAP: usize = 100_000;

/// Trim and parse `raw` as a `usize`, falling back to `default` when it is
/// missing, empty or non-numeric. `0` is kept (callers read it as unlimited).
pub(crate) fn parse_usize_or(raw: Option<&str>, key: &str, default: usize) -> usize {
    match raw.map(str::trim) {
        None | Some("") => default,
        Some(s) => match s.parse::<usize>() {
            Ok(n) => n,
            Err(_) => {
                eprintln!(
                    "warning: {key}={s:?} not a non-negative integer — using default {default}",
                );
                default
            }
        },
    }
}

/// Read `key` as a `usize` with a floor: values below `min` (notably 0) are
/// a misconfig and fall back to `default`. Test-only; production uses
/// `usize_from_env_clamped`.
#[cfg(test)]
pub(crate) fn usize_from_env_min(key: &str, default: usize, min: usize) -> usize {
    parse_usize_min(env::var(key).ok().as_deref(), key, default, min)
}

/// Pure core of [`usize_from_env_min`]; testable without the process env.
pub(crate) fn parse_usize_min(raw: Option<&str>, key: &str, default: usize, min: usize) -> usize {
    let v = parse_usize_or(raw, key, default);
    if v < min {
        eprintln!("warning: {key}={v} below the minimum {min} — using default {default}");
        default
    } else {
        v
    }
}

/// `parse_usize_min` plus a ceiling: values above `max` are clamped (with
/// a warning) rather than reset, since a too-large cap is still usable.
pub(crate) fn parse_usize_clamped(
    raw: Option<&str>,
    key: &str,
    default: usize,
    min: usize,
    max: usize,
) -> usize {
    let v = parse_usize_min(raw, key, default, min);
    if v > max {
        eprintln!("warning: {key}={v} exceeds the maximum {max} — clamping to {max}");
        max
    } else {
        v
    }
}

/// Env wrapper for [`parse_usize_clamped`].
pub(crate) fn usize_from_env_clamped(key: &str, default: usize, min: usize, max: usize) -> usize {
    parse_usize_clamped(env::var(key).ok().as_deref(), key, default, min, max)
}

/// `CRAB_SAVE_DIR`: where running matches are kept, and tables with a draft
/// or decks being built (`LobbyOptions::save_dir`), `saved_matches` unless set. `0`, `off` or empty: nowhere.
pub(crate) fn save_dir_from_env() -> Option<std::path::PathBuf> {
    match env::var("CRAB_SAVE_DIR").as_deref().map(str::trim) {
        Err(_) => Some("saved_matches".into()),
        Ok("" | "0" | "off") => None,
        Ok(dir) => Some(dir.into()),
    }
}

/// Read `CRAB_PAIRING_TIMEOUT_SECS`; missing, empty, non-numeric or zero
/// (which would drop seat 0 instantly) fall back to the default.
pub(crate) fn pairing_timeout_from_env() -> Duration {
    parse_pairing_timeout(env::var("CRAB_PAIRING_TIMEOUT_SECS").ok().as_deref())
}

/// Pure core of [`pairing_timeout_from_env`]: trim, parse, zero-guard, and
/// clamp to [`MAX_PAIRING_TIMEOUT`].
pub(crate) fn parse_pairing_timeout(raw: Option<&str>) -> Duration {
    match raw.map(str::trim) {
        None | Some("") => DEFAULT_PAIRING_TIMEOUT,
        Some(s) => match s.parse::<u64>() {
            Ok(0) => {
                eprintln!(
                    "warning: CRAB_PAIRING_TIMEOUT_SECS=0 ignored — using default {}s",
                    DEFAULT_PAIRING_TIMEOUT.as_secs(),
                );
                DEFAULT_PAIRING_TIMEOUT
            }
            Ok(n) if n > MAX_PAIRING_TIMEOUT.as_secs() => {
                eprintln!(
                    "warning: CRAB_PAIRING_TIMEOUT_SECS={n} exceeds the maximum {}s — \
                     clamping to {}s",
                    MAX_PAIRING_TIMEOUT.as_secs(),
                    MAX_PAIRING_TIMEOUT.as_secs(),
                );
                MAX_PAIRING_TIMEOUT
            }
            Ok(n) => Duration::from_secs(n),
            Err(_) => {
                eprintln!(
                    "warning: CRAB_PAIRING_TIMEOUT_SECS={s:?} not a non-negative integer — \
                     using default {}s",
                    DEFAULT_PAIRING_TIMEOUT.as_secs(),
                );
                DEFAULT_PAIRING_TIMEOUT
            }
        },
    }
}


#[cfg(test)]
mod tests {
    use super::{
        parse_deck_format, parse_pairing_timeout, parse_usize_clamped, parse_usize_min,
        parse_usize_or, refused_deck_format, Format, DEFAULT_PAIRING_TIMEOUT, MAX_PAIRING_TIMEOUT,
    };

    #[test]
    fn deck_format_parses_every_construction_format_and_falls_back() {
        use crabomination::format::Format as F;
        assert!(matches!(parse_deck_format(Some(" Legacy ")), F::Legacy));
        assert!(matches!(parse_deck_format(Some("EDH")), F::Commander));
        // Known, so that it is refused and not read as Modern.
        assert!(refused_deck_format(F::Commander).is_some());
        assert!(refused_deck_format(F::Legacy).is_none());
        assert!(matches!(parse_deck_format(Some("freeform")), F::Freeform));
        // Unset, empty and garbage all land on the historical Modern default.
        assert!(matches!(parse_deck_format(None), F::Modern));
        assert!(matches!(parse_deck_format(Some("")), F::Modern));
        assert!(matches!(parse_deck_format(Some("blockbuster")), F::Modern));
    }

    #[test]
    fn parse_pairing_timeout_covers_the_ladder() {
        assert_eq!(parse_pairing_timeout(None), DEFAULT_PAIRING_TIMEOUT, "unset → default");
        assert_eq!(parse_pairing_timeout(Some("")), DEFAULT_PAIRING_TIMEOUT, "empty → default");
        assert_eq!(parse_pairing_timeout(Some("  90 ")).as_secs(), 90, "trimmed & parsed");
        assert_eq!(parse_pairing_timeout(Some("0")), DEFAULT_PAIRING_TIMEOUT, "zero → default");
        assert_eq!(parse_pairing_timeout(Some("nope")), DEFAULT_PAIRING_TIMEOUT, "garbage → default");
        assert_eq!(parse_pairing_timeout(Some("999999999")), MAX_PAIRING_TIMEOUT, "clamped to cap");
        // A value exactly at (and just under) the cap passes through unclamped.
        assert_eq!(parse_pairing_timeout(Some(&MAX_PAIRING_TIMEOUT.as_secs().to_string())), MAX_PAIRING_TIMEOUT, "at cap → cap");
        let under = MAX_PAIRING_TIMEOUT.as_secs() - 1;
        assert_eq!(parse_pairing_timeout(Some(&under.to_string())).as_secs(), under, "just under cap unclamped");
    }

    #[test]
    fn parse_usize_min_rejects_below_floor() {
        // Connection caps: a 0 (or below-floor) value is a misconfig → default.
        assert_eq!(parse_usize_min(Some("0"), "K", 9, 1), 9, "0 → default");
        assert_eq!(parse_usize_min(Some("1"), "K", 9, 1), 1, "at the floor is kept");
        assert_eq!(parse_usize_min(Some("50"), "K", 9, 1), 50, "above floor kept");
        assert_eq!(parse_usize_min(None, "K", 9, 1), 9, "unset → default");
        assert_eq!(parse_usize_min(Some("bad"), "K", 9, 1), 9, "garbage → default");
    }

    #[test]
    fn parse_usize_trims_and_falls_back() {
        assert_eq!(parse_usize_or(Some("50"), "K", 9), 50);
        assert_eq!(parse_usize_or(Some("  50 "), "K", 9), 50, "surrounding spaces trimmed");
        assert_eq!(parse_usize_or(Some("0"), "K", 9), 0, "0 preserved (unlimited)");
        assert_eq!(parse_usize_or(None, "K", 9), 9);
        assert_eq!(parse_usize_or(Some(""), "K", 9), 9);
        assert_eq!(parse_usize_or(Some("   "), "K", 9), 9, "blank → default");
        assert_eq!(parse_usize_or(Some("-3"), "K", 9), 9, "negative → default");
        assert_eq!(parse_usize_or(Some("ten"), "K", 9), 9, "non-numeric → default");
    }

    #[test]
    fn parse_usize_clamped_bounds_both_ends() {
        // Below floor → default; above ceiling → clamped to max; in-range passes.
        assert_eq!(parse_usize_clamped(Some("0"), "K", 100, 1, 100_000), 100, "below floor → default");
        assert_eq!(parse_usize_clamped(Some("50"), "K", 100, 1, 100_000), 50, "in range preserved");
        assert_eq!(
            parse_usize_clamped(Some("999999999"), "K", 100, 1, 100_000),
            100_000,
            "above ceiling clamped to max, not reset to default",
        );
        assert_eq!(parse_usize_clamped(None, "K", 100, 1, 100_000), 100, "unset → default");
    }

    #[test]
    fn format_parse_is_case_and_whitespace_insensitive() {
        assert!(matches!(Format::parse(Some("Cube")), Format::Cube));
        assert!(matches!(Format::parse(Some("  commander ")), Format::Commander));
        assert!(matches!(Format::parse(Some("EDH")), Format::Commander));
        assert!(matches!(Format::parse(Some("strixhaven")), Format::Sos));
        assert!(matches!(Format::parse(Some("sealed")), Format::Sealed));
    }

    #[test]
    fn format_parse_defaults_and_unknown_fall_back_to_demo() {
        assert!(matches!(Format::parse(None), Format::Demo));
        assert!(matches!(Format::parse(Some("")), Format::Demo));
        assert!(matches!(Format::parse(Some("   ")), Format::Demo));
        assert!(matches!(Format::parse(Some("pauper")), Format::Demo));
    }
}
