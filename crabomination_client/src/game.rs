use bevy::prelude::*;
use crabomination::card::CardId;
use std::collections::{HashMap, VecDeque};

use crate::theme;

/// One log entry with text + the color it should render in.
#[derive(Clone)]
pub struct LogEntry {
    pub text: String,
    pub color: Color,
    /// Turn-divider row — `log::draw_log` renders these with extra
    /// spacing so each turn is visually separated in the scrollback.
    pub divider: bool,
    /// Narrates the game (an event line or a turn divider), so a take-back
    /// that undoes it takes it out ([`GameLog::rewind_to`]); chat, notices
    /// and the take-back lines themselves stay.
    pub event: bool,
    /// What it is about, which the log can be cut down to.
    pub about: LogTopic,
    /// The event's primary card, when one was resolvable — lets the log
    /// row preview it on hover (`ui_card_hover`).
    pub card: Option<crate::systems::ui_card_hover::UiCardHover>,
    /// The text *without* any `×N` repeat suffix, plus the current repeat
    /// count, used to coalesce a run of identical event lines (#7). Kept
    /// private — callers read `text`.
    raw: String,
    count: u32,
    /// Push order, unique for the life of the log: the log panel keys its
    /// rows by it (`log::draw_log`) so a new entry adds one row instead of
    /// rebuilding all of them.
    seq: u64,
}

impl LogEntry {
    /// See the field. Only the last entry's `text` ever changes after it is
    /// pushed (a coalesced repeat's `×N`).
    pub fn seq(&self) -> u64 {
        self.seq
    }
}

/// What a log line is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LogTopic {
    /// What the players do: spells, lands, abilities.
    Plays,
    /// Attacks, blocks, damage, life and what died of it.
    Damage,
    Chat,
    /// Everything else, notices to this player too.
    Other,
}

/// Maximum number of log entries kept in memory: a long game's, for the
/// log's search. Older entries are evicted from the front (oldest-first)
/// when this is exceeded. The panel draws far fewer (`game_ui::log`).
pub const GAME_LOG_CAP: usize = 3000;

/// Rolling log of human-readable events shown in the right-side overlay.
#[derive(Resource, Default)]
pub struct GameLog {
    pub entries: VecDeque<LogEntry>,
    next_seq: u64,
}

impl GameLog {
    /// Where the log is now, to come back to on a take-back.
    pub fn cut(&self) -> LogCut {
        LogCut { next_seq: self.next_seq, tail: self.entries.back().map(|e| (e.seq, e.count)) }
    }

    /// Take out the game lines pushed since `cut`, and give its last line
    /// back the repeat count it had then: what a take-back undid is no
    /// longer the game's story. Other lines stay where they are.
    pub fn rewind_to(&mut self, cut: &LogCut) {
        self.entries.retain(|e| e.seq < cut.next_seq || !e.event);
        if let Some((seq, count)) = cut.tail
            && let Some(e) = self.entries.iter_mut().find(|e| e.seq == seq)
            && e.count != count
        {
            e.count = count;
            e.text = if count > 1 { format!("{} ×{count}", e.raw) } else { e.raw.clone() };
        }
    }

    /// Push a plain log entry (default body color). Used by non-event
    /// surfaces — menu, decision modal, export prompt, rematch banner.
    pub fn push(&mut self, msg: impl Into<String>) {
        self.push_colored(msg, theme::text_body());
    }

    /// Push a log entry tinted with the given color. Plain push (no
    /// coalescing) — used by non-event surfaces (menu, decision modal,
    /// export prompt, rematch banner).
    pub fn push_colored(&mut self, msg: impl Into<String>, color: Color) {
        let text = msg.into();
        self.append(text, color, false, false, None, LogTopic::Other);
    }

    /// What someone at the table said.
    pub fn push_chat(&mut self, name: &str, said: &str) {
        self.append(format!("💬 {name}: {said}"), theme::TEXT_INFO, false, false, None, LogTopic::Chat);
    }

    /// Push a per-event log line, coalescing a run of identical
    /// (text + colour) events into a single row with a `×N` multiplier
    /// instead of flooding the scrollback — token swarms, multi-hit
    /// combat, repeated pings (#7). A divider or any differing line
    /// breaks the run.
    /// Coalescing event push without a hover-preview card (tests and
    /// art-less call sites).
    pub fn push_event(&mut self, msg: impl Into<String>, color: Color) {
        self.push_event_with_card(msg, color, None, LogTopic::Other);
    }

    /// Coalescing event push, plus the event's primary card so the log
    /// row can preview it on hover (`None` = plain row).
    pub fn push_event_with_card(
        &mut self,
        msg: impl Into<String>,
        color: Color,
        card: Option<crate::systems::ui_card_hover::UiCardHover>,
        about: LogTopic,
    ) {
        let text = msg.into();
        if let Some(last) = self.entries.back_mut()
            && !last.divider
            && last.color == color
            && last.raw == text
        {
            last.count += 1;
            last.text = format!("{} ×{}", last.raw, last.count);
            return;
        }
        self.append(text, color, false, true, card, about);
    }

    /// Push what something that happened says: a turn's divider (#5), or a
    /// line that coalesces with its like (#7).
    pub fn push_line(&mut self, line: crate::systems::game_ui::LogLine) {
        use crate::systems::game_ui::LogLine;
        match line {
            LogLine::Turn(label) => self.push_divider(label),
            LogLine::Event { text, color, card, about } => self.push_event_with_card(text, color, card, about),
        }
    }

    /// Insert a turn-divider row (#5). Always a fresh entry — it breaks
    /// any in-progress coalescing run, so events from different turns
    /// never merge across the boundary.
    pub fn push_divider(&mut self, label: impl Into<String>) {
        let text = label.into();
        self.append(text, theme::text_secondary(), true, true, None, LogTopic::Other);
    }

    /// A fresh entry at the back, the oldest evicted past [`GAME_LOG_CAP`].
    fn append(
        &mut self,
        text: String,
        color: Color,
        divider: bool,
        event: bool,
        card: Option<crate::systems::ui_card_hover::UiCardHover>,
        about: LogTopic,
    ) {
        let seq = self.next_seq;
        self.next_seq += 1;
        self.entries.push_back(LogEntry {
            raw: text.clone(),
            text,
            color,
            divider,
            event,
            about,
            card,
            count: 1,
            seq,
        });
        while self.entries.len() > GAME_LOG_CAP {
            self.entries.pop_front();
        }
    }
}

/// A place in the [`GameLog`] ([`GameLog::cut`]): the next line's push
/// order, and the last line's with its repeat count then.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LogCut {
    next_seq: u64,
    tail: Option<(u64, u32)>,
}

/// Targeting-mode UI state (when a spell/ability is waiting for the player to pick a target).
#[derive(Resource, Default)]
pub struct TargetingState {
    pub active: bool,
    /// The spell card the player is trying to cast (None when targeting for an ability).
    pub pending_card_id: Option<CardId>,
    /// When targeting for an activated ability rather than a spell.
    pub pending_ability_source: Option<CardId>,
    pub pending_ability_index: Option<usize>,
    /// CR 601.2b — the mode picked for a modal activated ability before its
    /// targeting session opened, submitted with the eventual
    /// `GameAction::ActivateAbility`. `None` for non-modal abilities.
    pub pending_ability_mode: Option<usize>,
    /// CR 606 — this ability-targeting session belongs to a planeswalker's
    /// *loyalty* ability, so the pick submits
    /// `GameAction::ActivateLoyaltyAbility` instead of `ActivateAbility`.
    /// The source and index ride the `pending_ability_*` slots either way —
    /// loyalty abilities live in their own list on the permanent, so the
    /// index space is separate and the two actions must not be confused.
    pub pending_ability_is_loyalty: bool,
    /// When `true`, the pending target picks resolve through
    /// `GameAction::CastSpellBack` instead of `CastSpell` — used for
    /// non-land MDFCs being played via their back face. The flag is
    /// cleared once the cast is submitted (or cancelled).
    pub back_face_pending: bool,
    /// When `true`, this targeting session is satisfying a server-
    /// raised `Decision::ChooseTarget` (typically a triggered
    /// ability picking its target on the way to the stack). The
    /// picked target is submitted via
    /// `GameAction::SubmitDecision(DecisionAnswer::Target(t))` rather
    /// than `CastSpell` / `ActivateAbility`.
    pub pending_decision_target: bool,
    /// Pre-chosen mode index for a modal spell (`Effect::ChooseMode`).
    /// Set by the mode-pick modal before targeting opens so the eventual
    /// `CastSpell` carries the right mode index. `None` for non-modal
    /// casts.
    pub pending_mode: Option<usize>,
    /// When `Some`, this targeting session is moving an Equipment (CR 702.6)
    /// onto a creature. The picked creature is submitted via
    /// `GameAction::Equip { equipment, target }`. Set by the `E` keybind on a
    /// controlled Equipment; cleared once the equip is submitted (or
    /// cancelled). Takes precedence over the spell/ability target paths.
    pub pending_equip_source: Option<CardId>,
    /// When `Some`, this targeting session is reconfiguring an Equipment
    /// (CR 702.152) onto the picked creature. Like `pending_equip_source`
    /// but submits `GameAction::Reconfigure`.
    pub pending_reconfigure_source: Option<CardId>,
    /// When `Some`, this targeting session is casting a prepared
    /// creature's prepare spell (SOS Prepare). The picked target is
    /// submitted via `GameAction::CastPrepareSpell { creature_id, .. }`.
    /// Set by the ability-menu "Cast <spell>" entry when the spell takes
    /// a target; cleared once the cast is submitted (or cancelled).
    pub pending_prepare_source: Option<CardId>,
    /// When `Some((times, mechanic))`, the pending cast pays its Squad /
    /// Replicate / Multikicker cost `times` times — the eventual submit
    /// routes through the matching `CastSpell*` action. Set by the
    /// pay-times stepper.
    pub pending_pay_times: Option<(u32, PayTimesMechanic)>,
    /// When `Some`, the pending cast is a Spree/Tiered spell with these
    /// chosen mode indices — the eventual submit routes through
    /// `GameAction::CastSpellSpree`. Set by the spree mode-picker modal.
    pub pending_spree_modes: Option<Vec<u8>>,
    /// When `Some`, the pending cast is a split-card half (CR 709) — the
    /// eventual submit routes through `CastSplitRight` / `CastSplitFused`.
    /// Set by the half-picker modal.
    pub pending_split: Option<SplitCastChoice>,
    /// When `true`, the pending cast promises its Gift to an opponent (CR
    /// 702.165) — the eventual submit routes through `GameAction::CastGift`.
    /// Set by the right-click "Cast (promise gift)" affordance.
    pub pending_gift: bool,
    /// When `true`, the pending cast is an Omen half (CR 702.183) — the
    /// eventual submit routes through `GameAction::CastOmen`. Set by the
    /// right-click "Cast the Omen" affordance.
    pub pending_omen: bool,
    /// When `true`, the pending cast pays the card's optional Kicker (CR
    /// 702.32) or Offspring (CR 702.175) cost — the eventual submit routes
    /// through `GameAction::CastSpellKicked`. Set by the right-click
    /// "Cast with kicker/Offspring" affordance.
    pub pending_kicked: bool,
    /// CR 702.33b — the "and/or" kicker option indices this pending cast pays
    /// for. Empty for every other cast; set from `ClientView.kicker_option_sets`.
    pub pending_kicker_options: Vec<u8>,
    /// When `Some`, the pending cast is one of the alternative cast shapes
    /// that share the standard `{card_id, target, …}` action — Bestow, an
    /// Adventure half, Buyback, Bargain, Prototype, a plotted card. Set by
    /// the hand play-option menu; the eventual submit routes through the
    /// matching `GameAction`.
    pub pending_cast_variant: Option<HandCastVariant>,
    /// The `ClientView::play_ways` row this session aims.
    pub pending_way: Option<crabomination::net::PlayWay>,
    /// When `true`, the picked creature receives CR 702.77 Reinforce from
    /// the pending hand card (`GameAction::Reinforce`), which discards it
    /// rather than casting it.
    pub pending_reinforce: bool,
    /// When `Some`, the pending cast taps these helpers for Convoke /
    /// Improvise / waterbend — the eventual submit routes through
    /// `CastSpellConvoke` / `CastSpellWaterbend`. Set by the helper picker.
    pub pending_helpers: Option<(Vec<CardId>, HelperMechanic)>,
}

/// An alternative cast shape whose `GameAction` takes the same
/// `{card_id, target, additional_targets, mode, x_value}` fields as a plain
/// `CastSpell`, so one targeting flow serves them all. Each of these had no
/// client submit path at all before the hand play-option menu.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum HandCastVariant {
    /// CR 702.103 — cast a creature as an Aura.
    Bestow,
    /// CR 716 — the Adventure (instant/sorcery) half, and the creature half
    /// cast later from exile.
    Adventure,
    AdventureCreature,
    /// CR 702.49 — recast from hand paying the Buyback cost.
    Buyback,
    /// CR 702.166 — pay the Bargain cost.
    Bargain,
    /// CR 702.161 — cast for the Prototype (smaller) cost.
    Prototype,
    /// CR 702.170d — cast a card plotted on an earlier turn, from exile.
    Plotted,
    /// CR 903.8 — a targeted commander cast from the command zone (commander
    /// tax included). Armed by the command-zone click, not the hand menu.
    CommandZone,
    /// CR 702.34 — a targeted flashback cast from the graveyard. Armed by the
    /// graveyard browser's tile click, not the hand menu.
    Flashback,
    /// CR 702.187 / Harmonize / CR 702.81 — the other targeted graveyard
    /// casts the browser and the cast strip arm, like `Flashback`.
    Mayhem,
    Harmonize,
    Retrace,
}

impl HandCastVariant {
    pub fn label(self) -> &'static str {
        match self {
            Self::Bestow => "Cast with Bestow (as an Aura)",
            Self::Adventure => "Cast the Adventure half",
            Self::AdventureCreature => "Cast the creature (from exile)",
            Self::Buyback => "Cast with Buyback",
            Self::Bargain => "Cast with Bargain",
            Self::Prototype => "Cast as Prototype",
            Self::Plotted => "Cast (plotted)",
            Self::CommandZone => "Cast from the command zone",
            Self::Flashback => "Cast with Flashback",
            Self::Mayhem => "Cast with Mayhem",
            Self::Harmonize => "Cast with Harmonize",
            Self::Retrace => "Cast with Retrace",
        }
    }

    /// The `GameAction` this variant submits for `target`.
    pub fn action(
        self,
        card_id: CardId,
        target: Option<crabomination::game::Target>,
    ) -> crabomination::game::GameAction {
        use crabomination::game::GameAction as A;
        let (additional_targets, mode, x_value) = (Vec::new(), None, None);
        match self {
            Self::Bestow => A::CastBestow { card_id, target, additional_targets, mode, x_value },
            Self::Adventure => {
                A::CastAdventure { card_id, target, additional_targets, mode, x_value }
            }
            Self::AdventureCreature => {
                A::CastAdventureCreature { card_id, target, additional_targets, mode, x_value }
            }
            Self::Buyback => {
                A::CastSpellBuyback { card_id, target, additional_targets, mode, x_value }
            }
            Self::Bargain => A::CastSpellBargain {
                card_id,
                sacrifice: None,
                target,
                additional_targets,
                mode,
                x_value,
            },
            Self::Prototype => {
                A::CastPrototype { card_id, target, additional_targets, mode, x_value }
            }
            Self::Plotted => A::CastPlotted { card_id, target, additional_targets, mode, x_value },
            Self::CommandZone => A::CastFromCommandZone {
                card_id,
                target,
                additional_targets,
                mode,
                x_value,
                alternative: false,
                pitch_card: None,
            },
            Self::Flashback => A::CastFlashback { card_id, target, additional_targets, mode, x_value },
            Self::Mayhem => A::CastMayhem { card_id, target, additional_targets, mode, x_value },
            Self::Harmonize => A::CastHarmonize {
                card_id,
                tap_creature: None,
                target,
                additional_targets,
                mode,
                x_value,
            },
            Self::Retrace => A::CastRetrace { card_id, target, additional_targets, mode, x_value },
        }
    }
}

/// Which split-card cast shape the half-picker selected.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SplitCastChoice {
    Right,
    Fused,
}

/// Which pay-N-times cast mechanic the stepper is configuring.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PayTimesMechanic {
    Squad,
    Replicate,
    Multikicker,
}

impl PayTimesMechanic {
    pub fn label(self) -> &'static str {
        match self {
            Self::Squad => "Squad",
            Self::Replicate => "Replicate",
            Self::Multikicker => "Multikicker",
        }
    }
}

/// Legal targets surfaced by the engine's `Decision::ChooseTarget`.
/// Populated when the targeting cursor is satisfying a server prompt;
/// drives the legal-target highlight rings and the player-chip outline so
/// only legal seats / permanents pulse during the pick. Empty otherwise
/// (spell / ability target picks fall through to the older
/// "highlight everything clickable" path since the client doesn't know
/// the filter for those yet).
#[derive(Resource, Default)]
pub struct LegalTargets {
    pub permanents: std::collections::HashSet<CardId>,
    pub players: std::collections::HashSet<usize>,
    /// True once a legal set has actually been computed for the current
    /// pick (server `Decision::ChooseTarget` or cast-time enumeration). This
    /// distinguishes an *enumerated-but-empty* set (e.g. Beaming Defiance
    /// with no creatures you control → highlight nothing) from "not
    /// enumerated" (unknown filter → fall back to highlight-everything). Set
    /// when populated; reset when the targeting flow clears.
    pub enumerated: bool,
    /// Printed source-card name (e.g. "Ascendant Dustspeaker") shown in
    /// the hint banner.
    pub source_name: String,
    /// Short effect description (e.g. "exile target card from a
    /// graveyard") shown after the source name.
    pub description: String,
    /// CR 601.2c — the engine says this pick may be declined ("up to N
    /// targets"). Escape then answers `DecisionAnswer::DeclineTarget`
    /// instead of reporting that the choice can't be cancelled.
    pub declinable: bool,
}

/// State for the activated-ability context menu (right-click on P0 battlefield card).
#[derive(Resource, Default)]
pub struct AbilityMenuState {
    pub card_id: Option<CardId>,
    pub spawn_pos: Vec2,
}

/// Hand card the viewer just clicked to cast that needs a "Choose one —"
/// mode pick before the cast can be submitted (Artistic Process, Charms,
/// the Command cycle). Cleared once a mode is picked or the user cancels.
/// When `Some`, [`spawn_mode_pick_ui`] draws the picker modal; clicking a
/// mode either casts immediately (`needs_target=false`) or arms the
/// targeting cursor with `pending_mode` set (`needs_target=true`).
#[derive(Resource, Default)]
pub struct PendingModalCast {
    pub card_id: Option<CardId>,
    pub card_name: String,
    pub modes: Vec<(String, bool)>,
    /// SOS Prepare — when `Some`, the pick is for a prepared creature's
    /// inset spell, so it submits `CastPrepareSpell { creature_id }`
    /// rather than `CastSpell { card_id }`. `card_id` holds the same
    /// creature so the modal's plumbing is otherwise unchanged.
    pub prepare_source: Option<CardId>,
}

/// Whether the shared exile browser is open. Toggled by the `V` key and by
/// clicking the exile pile.
#[derive(Resource, Default)]
pub struct ExileBrowserState {
    pub open: bool,
    /// Show only the cards this seat owns — set by clicking an opponent
    /// panel's exile count; `None` (the `V` key, the shared pile) shows all.
    pub owner: Option<usize>,
}

/// State for the graveyard card browser popup.
#[derive(Resource, Default)]
pub struct GraveyardBrowserState {
    pub open: bool,
    pub owner: usize,
}

/// Active alt-cast (pitch) flow. Set when the user right-clicks a hand card
/// with an `alternative_cost`; the modal then prompts for a pitch card.
#[derive(Resource, Default)]
pub struct AltCastState {
    /// The spell being cast via alt cost (the player's hand card, or their
    /// commander when `from_command_zone`).
    pub pending: Option<CardId>,
    /// CR 601.2f / 903.8 — the pending spell is a commander in the command
    /// zone (dash, offering, Fist of Suns): the modal submits
    /// `CastFromCommandZone { alternative: true }`, tax included.
    pub from_command_zone: bool,
}

/// Split-card half picker (CR 709 / 702.102). Set when the user
/// right-clicks a split hand card; the modal offers right-half / fused
/// casts (the plain left-half cast stays on left-click).
#[derive(Resource, Default)]
pub struct SplitCastState {
    /// The split hand card whose half-picker modal is open.
    pub pending: Option<CardId>,
}

/// Spree / Tiered mode picker (CR 702.172). Set when the user right-clicks
/// a spreeable hand card; the modal toggles modes (radio for Tiered) and
/// submits `CastSpellSpree` with the chosen indices.
#[derive(Resource, Default)]
pub struct SpreeCastState {
    /// The Spree hand card whose mode picker is open.
    pub pending: Option<CardId>,
    /// One "[cost] — [effect]" label per mode (from the server view).
    pub labels: Vec<String>,
    /// Which modes are currently ticked.
    pub selected: Vec<bool>,
    /// Tiered: exactly one mode may be chosen.
    pub single_mode: bool,
}

/// Convoke / Improvise / waterbend helper picker (CR 702.51 / 702.126 /
/// 701.67). Set when the user right-clicks a hand card with one of those,
/// listing the untapped permanents that could help pay; confirming submits
/// `CastSpellConvoke` (or `CastSpellWaterbend`) with the ticked helpers.
#[derive(Resource, Default)]
pub struct HelperTapState {
    /// The spell whose helper picker is open, and which cast action it uses.
    pub pending: Option<(CardId, HelperMechanic)>,
    /// Candidate helpers as `(id, "Name (2/2)")`, in battlefield order.
    pub candidates: Vec<(CardId, String)>,
    /// Which candidates are currently ticked; parallel to `candidates`.
    pub selected: Vec<bool>,
    /// Waterbend {N} clamp on the number of helpers; `None` when unbounded.
    /// Conspire's two is exact (`HelperMechanic::exact`).
    pub cap: Option<u32>,
}

impl HelperTapState {
    /// Open the picker for `spell` over `candidates`, none ticked. With no
    /// candidates there is nothing to pick, and it stays shut.
    pub fn open(&mut self, spell: CardId, mechanic: HelperMechanic, candidates: Vec<(CardId, String)>, cap: Option<u32>) {
        if candidates.is_empty() {
            return;
        }
        self.cap = cap;
        self.selected = vec![false; candidates.len()];
        self.candidates = candidates;
        self.pending = Some((spell, mechanic));
    }

    /// How many helpers are ticked.
    pub fn ticked(&self) -> usize {
        self.selected.iter().filter(|s| **s).count()
    }

    /// Can Cast go ahead with what's ticked? Everything but conspire takes
    /// any number (the engine checks the rest).
    pub fn ready(&self) -> bool {
        self.pending.is_none_or(|(_, m)| m.exact().is_none_or(|n| self.ticked() == n))
    }
}

/// Which helper-tap cast shape the picker is configuring.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum HelperMechanic {
    /// Convoke and/or Improvise — `GameAction::CastSpellConvoke`.
    Convoke,
    /// A "waterbend {N}" additional cost — `GameAction::CastSpellWaterbend`.
    Waterbend,
    /// CR 702.47 Splice onto Arcane — `GameAction::CastSpellSpliced`. The
    /// "helpers" are Splice cards in hand rather than battlefield permanents.
    Splice,
    /// CR 702.122 Crew — the "spell" is the Vehicle and the helpers are the
    /// creatures being tapped to crew it (`GameAction::Crew`).
    Crew,
    /// CR 702.171 Saddle — the Mount and the creatures tapped to saddle it.
    Saddle,
    /// CR 702.78 Conspire — tap two untapped creatures that each share a
    /// colour with the spell to copy it (`GameAction::CastSpellConspire`).
    Conspire,
}

impl HelperMechanic {
    pub fn label(self) -> &'static str {
        match self {
            Self::Convoke => "Convoke",
            Self::Waterbend => "Waterbend",
            Self::Splice => "Splice",
            Self::Crew => "Crew",
            Self::Saddle => "Saddle",
            Self::Conspire => "Conspire",
        }
    }

    /// The number of helpers the cost takes exactly, when it fixes one.
    pub fn exact(self) -> Option<usize> {
        match self {
            Self::Conspire => Some(2),
            _ => None,
        }
    }
}

/// Squad / Replicate / Multikicker "pay N times" stepper (CR 702.157 /
/// 702.107 / 702.33c). Set when the user right-clicks a hand card with one
/// of those mechanics; the modal steps the count and submits the matching
/// `CastSpell*` action.
#[derive(Resource, Default)]
pub struct PayTimesState {
    /// The spell being configured + which mechanic pays N times.
    pub pending: Option<(CardId, PayTimesMechanic)>,
    /// How many extra times to pay the cost (≥ 1).
    pub times: u32,
}

/// Hand cards the viewer has flipped to their MDFC back face. Right-click on
/// an MDFC hand card toggles membership; left-clicks on flipped cards send
/// `PlayLandBack` instead of `PlayLand`. Cleared when a card leaves the
/// viewer's hand (handled in `sync_flipped_hand_cards`).
#[derive(Resource, Default)]
pub struct FlippedHandCards {
    pub flipped: std::collections::HashSet<CardId>,
}

/// Running card-id → name map used by the log formatter so events
/// surface human-readable names instead of opaque `CardId(N)` debug
/// strings. Populated each frame from the current `ClientView`.
#[derive(Resource, Default)]
pub struct CardNames {
    pub by_id: HashMap<CardId, String>,
}

impl CardNames {
    /// Take in every card `cv` names: hands, battlefield, graveyards, spells
    /// on the stack, planes and schemes. An opponent's face-down hand stays anonymous.
    pub fn learn(&mut self, cv: &crabomination::net::ClientView) {
        use crabomination::net::{HandCardView, StackItemKind, StackItemView};
        for player in &cv.players {
            for h in &player.hand {
                if let HandCardView::Known(k) = h {
                    self.by_id.insert(k.id, k.name.clone());
                }
            }
            for g in &player.graveyard {
                self.by_id.insert(g.id, g.name.clone());
            }
        }
        for c in &cv.battlefield {
            self.by_id.insert(c.id, c.name.clone());
        }
        let planes = cv.planar.iter().flat_map(|planar| &planar.face_up);
        for c in planes.chain(cv.archenemy.iter().flat_map(|them| &them.schemes)) {
            self.by_id.insert(c.id, c.name.clone());
        }
        for item in &cv.stack {
            // An ability's source is somewhere else, under its own name.
            if let StackItemView::Known(k) = item
                && k.kind == StackItemKind::Spell
            {
                self.by_id.insert(k.source, k.name.clone());
            }
        }
    }

    /// Look up a card's name. One the viewer hasn't seen (the card an
    /// opponent drew) is "a card".
    pub fn get(&self, id: CardId) -> String {
        self.by_id.get(&id).cloned().unwrap_or_else(|| "a card".into())
    }
}

/// Tracks player 0's blocker assignments during the DeclareBlockers step.
#[derive(Resource, Default)]
pub struct BlockingState {
    /// The creature the player clicked to block with.
    pub selected_blocker: Option<CardId>,
    /// Confirmed (blocker_id, attacker_id) assignments to submit on Pass.
    pub assignments: Vec<(CardId, CardId)>,
    /// True once this seat has submitted its blocks for the current combat.
    /// CR 509.4 — after blockers are declared the active player gets
    /// priority and then everyone else does, still inside the declare-
    /// blockers step. That second window is an ordinary instant-speed
    /// window (combat tricks), so the click handler must leave blocking
    /// mode once the declaration is in. Cleared whenever the step is no
    /// longer DeclareBlockers, so an extra combat phase blocks normally.
    pub declared: bool,
}

impl BlockingState {
    fn blocks(&self, blocker: CardId) -> usize {
        self.assignments.iter().filter(|(b, _)| *b == blocker).count()
    }

    /// A click on a creature that may block `most` attackers: it blocks next, anew if it can block no more.
    pub fn pick(&mut self, blocker: CardId, most: usize) {
        if self.blocks(blocker) >= most {
            self.assignments.retain(|(b, _)| *b != blocker);
        }
        self.selected_blocker = Some(blocker);
    }

    /// The picked creature blocks `attacker`, or no longer does.
    pub fn aim(&mut self, attacker: CardId, most: usize) {
        let Some(blocker) = self.selected_blocker else { return };
        match self.assignments.iter().position(|pair| *pair == (blocker, attacker)) {
            Some(i) => drop(self.assignments.remove(i)),
            None => self.assignments.push((blocker, attacker)),
        }
        if self.blocks(blocker) >= most {
            self.selected_blocker = None;
        }
    }

    /// Let go of the picked creature; with none picked, of every block planned.
    pub fn step_back(&mut self) {
        if self.selected_blocker.take().is_none() {
            self.assignments.clear();
        }
    }
}

/// Tracks the viewer's in-progress attack plan during the DeclareAttackers
/// step. Each entry is a chosen attacker + the defender (player or
/// planeswalker) it's been pointed at. Cleared on submit, on Esc/right-
/// click, and whenever the step, turn or active player changes
/// (`clear_attack_plan_on_step_change`).
///
/// The plan is *optional*: an empty plan + `A`/button falls back to
/// "attack all eligible at the next opponent" so the existing one-key
/// flow still works for single-opponent games.
#[derive(Resource, Default)]
pub struct AttackingState {
    pub plan: Vec<(CardId, crabomination::game::AttackTarget)>,
    /// The most-recently toggled-in attacker. Defender-zone clicks
    /// reassign this attacker's target. `None` after every confirm or
    /// reassign so two consecutive defender clicks don't both bind to
    /// the same attacker by accident.
    pub last_added: Option<CardId>,
}

impl AttackingState {
    pub fn contains(&self, id: CardId) -> bool {
        self.plan.iter().any(|(a, _)| *a == id)
    }

    pub fn remove(&mut self, id: CardId) {
        self.plan.retain(|(a, _)| *a != id);
        if self.last_added == Some(id) {
            self.last_added = None;
        }
    }

    pub fn clear(&mut self) {
        self.plan.clear();
        self.last_added = None;
    }

    /// Reassign the *most-recently toggled-in* attacker to a new target.
    /// Returns true if an attacker was reassigned. Clears `last_added`
    /// so the next defender click doesn't piggyback on the same
    /// attacker.
    pub fn set_target_for_last_added(
        &mut self,
        target: crabomination::game::AttackTarget,
    ) -> bool {
        let Some(id) = self.last_added.take() else {
            return false;
        };
        if let Some(entry) = self.plan.iter_mut().find(|(a, _)| *a == id) {
            entry.1 = target;
            return true;
        }
        false
    }
}

/// The combat an attack plan belongs to: the turn, its active player, and
/// the step. A plan outlives none of them.
type PlanKey = (u32, usize, crabomination::game::TurnStep);

/// Whether a plan made under `prev` is stale under `now` (it was made in an
/// earlier step, turn, or someone else's turn). `None` = no view seen yet.
fn plan_is_stale(prev: Option<PlanKey>, now: PlanKey) -> bool {
    prev.is_some_and(|p| p != now)
}

/// Clear the viewer's attack plan when the step, turn, or active player moves
/// on: a plan half-made in declare attackers and abandoned (a pass, an
/// opponent's response that skips the step) would otherwise come back
/// highlighted in the next combat.
pub fn clear_attack_plan_on_step_change(
    view: Res<crate::net_plugin::CurrentView>,
    mut attacking: ResMut<AttackingState>,
    mut last: Local<Option<PlanKey>>,
) {
    if !view.is_changed() {
        return;
    }
    let Some(cv) = &view.0 else { return };
    let now = (cv.turn, cv.active_player, cv.step);
    if plan_is_stale(*last, now) && (!attacking.plan.is_empty() || attacking.last_added.is_some()) {
        attacking.clear();
    }
    *last = Some(now);
}

#[cfg(test)]
mod attack_plan_tests {
    use super::plan_is_stale;
    use crabomination::game::TurnStep;

    #[test]
    fn a_plan_lives_only_in_its_own_step() {
        let declare = (3, 0, TurnStep::DeclareAttackers);
        assert!(!plan_is_stale(None, declare), "the first view clears nothing");
        assert!(!plan_is_stale(Some(declare), declare), "same step: keep it");
        assert!(plan_is_stale(Some(declare), (3, 0, TurnStep::DeclareBlockers)));
        assert!(plan_is_stale(Some(declare), (4, 1, TurnStep::DeclareAttackers)), "next turn's combat");
    }
}

#[cfg(test)]
mod log_tests {
    use super::*;

    #[test]
    fn push_event_coalesces_identical_consecutive_lines() {
        let mut log = GameLog::default();
        log.push_event("Bear deals 1", Color::WHITE);
        log.push_event("Bear deals 1", Color::WHITE);
        log.push_event("Bear deals 1", Color::WHITE);
        assert_eq!(log.entries.len(), 1, "three identical events collapse to one row");
        assert_eq!(log.entries.back().unwrap().text, "Bear deals 1 ×3");
    }

    #[test]
    fn push_event_does_not_coalesce_when_text_or_colour_differs() {
        let mut log = GameLog::default();
        log.push_event("Bear deals 1", Color::WHITE);
        log.push_event("Wolf deals 1", Color::WHITE); // different text
        log.push_event("Bear deals 1", Color::BLACK); // different colour
        assert_eq!(log.entries.len(), 3);
        assert!(log.entries.iter().all(|e| !e.text.contains('×')));
    }

    #[test]
    fn divider_breaks_a_coalescing_run() {
        let mut log = GameLog::default();
        log.push_event("Bear deals 1", Color::WHITE);
        log.push_divider("── Turn 2 ──");
        log.push_event("Bear deals 1", Color::WHITE);
        // The divider sits between two separate single-count rows; the
        // post-divider event must not merge into the pre-divider one.
        assert_eq!(log.entries.len(), 3);
        assert!(log.entries[1].divider);
        assert_eq!(log.entries.back().unwrap().text, "Bear deals 1");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// CR 509.1b — one block a creature, or as many as it may make; each can be taken back.
    #[test]
    fn blocks_are_planned_and_taken_back() {
        let [guard, bear, a, b] = [1, 2, 3, 4].map(CardId);
        let mut plan = BlockingState::default();
        plan.pick(bear, 1);
        plan.aim(a, 1);
        assert_eq!((plan.assignments.clone(), plan.selected_blocker), (vec![(bear, a)], None));
        plan.pick(bear, 1);
        plan.aim(b, 1);
        assert_eq!(plan.assignments, [(bear, b)], "moved, not doubled");
        plan.pick(guard, 2);
        plan.aim(a, 2);
        assert_eq!(plan.selected_blocker, Some(guard), "it may block another");
        plan.aim(b, 2);
        assert_eq!((plan.assignments.len(), plan.selected_blocker), (3, None));
        plan.step_back();
        assert!(plan.assignments.is_empty());
    }
}
