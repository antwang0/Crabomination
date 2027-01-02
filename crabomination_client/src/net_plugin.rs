//! Singleplayer/multiplayer network bridge.
//!
//! [`SinglePlayerPlugin`] registers network resources and a `PreUpdate`
//! polling system. The actual network session is opened by the menu module
//! on `OnEnter(AppState::InGame)`; until the user picks a mode no
//! `NetOutbox`/`NetInbox` is installed.
//!
//! # Resources provided
//!
//! | Resource | Description |
//! |---|---|
//! | [`NetOutbox`] | Send [`GameAction`]s to the server |
//! | [`NetInbox`] | Raw server messages (drained each frame by [`poll_net`]) |
//! | [`CurrentView`] | Latest per-seat [`ClientView`] from the server |
//! | [`OurSeat`] | Which seat index this client controls |
//! | [`LatestServerEvents`] | Events from the most recent server action batch |
//! | [`ServerLink`] | The connection itself: up or down, how fast, the table's rules |

use std::sync::{Mutex, mpsc};
use std::time::Duration;

/// `std::time::Instant` panics on wasm32-unknown-unknown; Bevy's platform
/// shim is identical on native and browser-safe on wasm.
use bevy::platform::time::Instant;

use bevy::prelude::*;

use crabomination::{
    game::GameAction,
    net::{
        ClientMsg, ClientView, DebugAction, GameEventWire, ServerMsg, TableSettings, Version, VersionMismatch,
    },
};

use crate::online::Dial;

/// Send game actions to the match server. Also remembers the most
/// recent *cast* action so the manual-mana-tap flow can re-arm and
/// re-submit it once the player taps enough mana (see `poll_net` /
/// `drive_pending_mana_cast`).
#[derive(Resource)]
pub struct NetOutbox(
    pub mpsc::Sender<ClientMsg>,
    Mutex<Option<GameAction>>,
    /// Deliberate actions sent so far (`submit`, not `submit_auto`): the
    /// auto-pass hold after a take-back lasts until the next one.
    std::sync::atomic::AtomicU64,
    /// Decision answers sent so far (`SubmitDecision`, deliberate or auto):
    /// how the prompt UI tells a fresh prompt from the one it already
    /// answered when the two look alike ([`Self::decisions_sent`]).
    std::sync::atomic::AtomicU64,
    /// Actions the server turned down ([`Self::refusals`]).
    std::sync::atomic::AtomicU64,
    /// What the player did, while somebody wants to know ([`Self::listen`]).
    Mutex<Option<Vec<GameAction>>>,
);

/// Inbound chat lines `(seat, name, text)` relayed by the server
/// (`ServerMsg::Chat`), drained into the game log by
/// `systems::chat::drain_chat_inbox`.
#[derive(Resource, Default)]
pub struct ChatInbox(pub Vec<(usize, String, String)>);

/// Could the engine bounce this action back as `ManualTapRequired`?
///
/// Anything that pays mana on the hand-paying (`manual_mana`) path can, and
/// the client has to hold it so the player's taps can complete it. This
/// used to be an allowlist of cast variants, which silently went stale:
/// every *activated* ability with a mana cost — Fields of Strife's
/// `{2}{R}{W}, {T}: Surveil 1` — bounced and was simply dropped, so the
/// ability could not be used at all. Inverted to a denylist of the actions
/// that provably never pay mana, so a newly added cast or activation is
/// covered by default rather than forgotten.
fn is_cast_action(a: &GameAction) -> bool {
    !matches!(
        a,
        GameAction::PassPriority
            | GameAction::SubmitDecision(_)
            | GameAction::DeclareAttackers(_)
            | GameAction::DeclareAttackersBanded { .. }
            | GameAction::DeclareBlockers(_)
            | GameAction::PlayLand { .. }
            | GameAction::Concede
    )
}

impl NetOutbox {
    pub fn new(tx: mpsc::Sender<ClientMsg>) -> Self {
        Self(tx, Mutex::new(None), Default::default(), Default::default(), Default::default(), Default::default())
    }

    /// The player's own action: the server keeps an undo point before it.
    pub fn submit(&self, action: GameAction) {
        self.2.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        if let Ok(mut heard) = self.5.lock()
            && let Some(heard) = &mut *heard
        {
            heard.push(action.clone());
        }
        self.send(ClientMsg::SubmitAction, action);
    }

    /// Keep what the player does from now on, for [`Self::heard`].
    #[cfg(not(target_arch = "wasm32"))]
    pub fn listen(&self) {
        if let Ok(mut heard) = self.5.lock() {
            *heard = Some(Vec::new());
        }
    }

    /// What the player did since this was asked last.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn heard(&self) -> Vec<GameAction> {
        self.5.lock().ok().and_then(|mut heard| Some(std::mem::take(heard.as_mut()?))).unwrap_or_default()
    }

    /// An action the client takes on the player's behalf — an auto-pass, an
    /// auto-answered prompt, a held cast re-submitted as mana arrives. No
    /// undo point: auto-pass alone would fill the history in a turn.
    pub fn submit_auto(&self, action: GameAction) {
        self.send(ClientMsg::SubmitAuto, action);
    }

    fn send(&self, wrap: fn(GameAction) -> ClientMsg, action: GameAction) {
        if matches!(action, GameAction::SubmitDecision(_)) {
            self.3.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        if is_cast_action(&action)
            && let Ok(mut last) = self.1.lock()
        {
            *last = Some(action.clone());
        }
        let _ = self.0.send(wrap(action));
    }

    /// Decision answers sent so far. Two prompts in a row can carry the same
    /// [`DecisionKey`](crate::systems::decision_ui::DecisionKey) — two copies
    /// of one trigger each asking for a target (two Massacre Girl, Most
    /// Wanted triggers, 2026-12-14) — so the key alone cannot tell the second
    /// from the first, already answered.
    pub fn decisions_sent(&self) -> u64 {
        self.3.load(std::sync::atomic::Ordering::Relaxed)
    }

    /// The server turned an action down.
    pub(crate) fn refused(&self) {
        self.4.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }

    /// Actions the server turned down so far. No view follows one, so a
    /// prompt whose answer was refused has only this to go by.
    pub fn refusals(&self) -> u64 {
        self.4.load(std::sync::atomic::Ordering::Relaxed)
    }

    /// Deliberate actions sent so far.
    pub fn deliberate_count(&self) -> u64 {
        self.2.load(std::sync::atomic::Ordering::Relaxed)
    }

    /// Forget the held cast: a take-back threw away the branch it was in.
    pub fn forget_last_cast(&self) {
        if let Ok(mut last) = self.1.lock() {
            *last = None;
        }
    }

    /// The most recent cast action submitted — used to re-arm a cast the
    /// engine rejected pending manual mana tapping.
    pub fn last_cast(&self) -> Option<GameAction> {
        self.1.lock().ok().and_then(|g| g.clone())
    }

    /// Patch the stashed last-cast with the X chosen via the `ChooseAmount`
    /// modal (the engine's `CastXPick` suspend). Without this, a replayed
    /// cast that bounces as `ManualTapRequired` re-arms from the original
    /// `x_value: None` action, and every mana tap re-poses the X prompt.
    pub fn patch_last_cast_x(&self, card_id: crabomination::card::CardId, x: u32) {
        if let Ok(mut last) = self.1.lock()
            && let Some(action) = last.as_mut()
            && cast_action_card_id(action) == card_id
        {
            patch_cast_x(action, x);
        }
    }

    /// Append an extra cast target to the stashed last-cast (the engine's
    /// `CastExtraTargetPick` suspend — a multi-target spell's slot 1+).
    ///
    /// The engine collects those slots one at a time via `ChooseTarget`
    /// decisions, then replays the cast *server-side* with them filled in.
    /// The client never submits that replay, so without this the stash still
    /// holds the original one-target action: a `ManualTapRequired` bounce
    /// re-arms from it, and every subsequent mana tap re-poses the extra
    /// target prompt instead of completing the cast. Sibling of
    /// [`patch_last_cast_x`](Self::patch_last_cast_x).
    pub fn patch_last_cast_extra_target(
        &self,
        card_id: crabomination::card::CardId,
        target: crabomination::game::Target,
    ) {
        if let Ok(mut last) = self.1.lock()
            && let Some(action) = last.as_mut()
            && cast_action_card_id(action) == card_id
            && let Some(extra) = cast_action_additional_targets(action)
        {
            extra.push(target);
        }
    }

    /// Fill in the slot-0 target of the stashed last-cast/activation (the
    /// engine's `CastSlot0TargetPick` suspend — a target in a graveyard or
    /// exile, which the in-scene cursor can't click).
    ///
    /// Same shape as [`patch_last_cast_extra_target`](Self::patch_last_cast_extra_target):
    /// the engine gathers the pick through a `ChooseCards` modal and replays
    /// the action server-side, so the held copy must learn the target too.
    /// Otherwise a `ManualTapRequired` bounce re-arms the targetless action
    /// and each mana tap re-poses the picker — the flip-flop between
    /// "choose a card" and "tap mana" on Sundering Archaic's `{2}`.
    pub fn patch_last_cast_target(
        &self,
        card_id: crabomination::card::CardId,
        target: crabomination::game::Target,
    ) {
        if let Ok(mut last) = self.1.lock()
            && let Some(action) = last.as_mut()
            && cast_action_card_id(action) == card_id
            && let Some(slot) = cast_action_target_mut(action)
            && slot.is_none()
        {
            *slot = Some(target);
        }
    }

    /// Send a debug-console cheat. The server applies it to whichever
    /// seat owns this channel.
    pub fn submit_debug(&self, action: DebugAction) {
        let _ = self.0.send(ClientMsg::Debug(action));
    }

    /// Send a raw `ClientMsg` — used for lobby commands (list / create / join
    /// / leave), which aren't game actions.
    pub fn submit_msg(&self, msg: ClientMsg) {
        let _ = self.0.send(msg);
    }
}

/// Fill in an unset `x_value` on the cast variants the engine's `CastXPick`
/// suspend replays (see `ResumeContext::CastXPick`).
pub fn patch_cast_x(action: &mut GameAction, x: u32) {
    match action {
        GameAction::CastSpell { x_value: x_value @ None, .. }
        | GameAction::CastPrepareSpell { x_value: x_value @ None, .. }
        | GameAction::CastFlashback { x_value: x_value @ None, .. } => {
            *x_value = Some(x);
        }
        _ => {}
    }
}

/// The `additional_targets` list of a cast action, for the cast variants
/// that carry one. `None` for actions with no extra target slots (playing a
/// land, activating an ability), which the engine never suspends for a
/// `CastExtraTargetPick`.
fn cast_action_additional_targets(
    action: &mut GameAction,
) -> Option<&mut Vec<crabomination::game::Target>> {
    match action {
        GameAction::CastSpell { additional_targets, .. }
        | GameAction::CastSpellBack { additional_targets, .. }
        | GameAction::CastPrepareSpell { additional_targets, .. }
        | GameAction::CastFlashback { additional_targets, .. } => Some(additional_targets),
        _ => None,
    }
}

/// The slot-0 `target` of an action that carries one — the same set the
/// engine's `CastSlot0TargetPick` resume writes back into.
pub(crate) fn cast_action_target_mut(
    action: &mut GameAction,
) -> Option<&mut Option<crabomination::game::Target>> {
    match action {
        GameAction::CastSpell { target, .. }
        | GameAction::CastSpellBack { target, .. }
        | GameAction::CastPrepareSpell { target, .. }
        | GameAction::CastFlashback { target, .. }
        | GameAction::CastMayhem { target, .. }
        | GameAction::CastHarmonize { target, .. }
        | GameAction::CastRetrace { target, .. }
        | GameAction::CastEscape { target, .. }
        | GameAction::ActivateAbility { target, .. }
        | GameAction::ActivateLoyaltyAbility { target, .. } => Some(target),
        _ => None,
    }
}

/// A cast the engine rejected with `ManualTapRequired`: the player has a
/// choice of which mana sources to tap, so we hold the (fully-formed,
/// already-targeted) cast action and re-submit it each time the player
/// taps another source — the engine accepts as soon as the pool covers
/// the cost. Cancelled with Escape.
pub struct PendingCast {
    pub action: GameAction,
    /// The player's mana-pool total when we last (re-)submitted; more than
    /// that means they tapped/added a source, so we try the cast again.
    pub last_pool_total: u32,
    /// It is with the server, and not answered yet. Nothing is sent again
    /// meanwhile, and mana leaving the pool now has paid for it.
    pub asked: bool,
    /// Human-readable hint (the engine's message, carrying the cost) shown
    /// in the on-screen banner.
    pub hint: String,
    /// Turn + step when the cast was armed. Passing the phase (or losing
    /// priority) abandons the cast, so the banner doesn't linger after the
    /// player skips casting.
    pub armed_turn: u32,
    pub armed_step: crabomination::TurnStep,
}

impl PendingCast {
    /// Whether its card is still where it could be played from: in hand, the
    /// command zone, the graveyard for flashback-style recasts, or — for an
    /// activated ability — on the battlefield. If not, it resolved or moved.
    fn still_there(&self, cv: &ClientView) -> bool {
        let id = cast_action_card_id(&self.action);
        cv.battlefield.iter().any(|c| c.id == id)
            || cv.players.iter().find(|p| p.seat == cv.your_seat).is_some_and(|me| {
                me.hand.iter().chain(&me.command).any(|h| h.id() == id) || me.graveyard.iter().any(|g| g.id == id)
            })
    }

    /// Whether `events` say that the server took it, as last sent. An ability
    /// may leave as much mana in the pool as it cost (a Signet), so the pool
    /// can't always tell.
    fn went_through(&self, events: &[GameEventWire]) -> bool {
        let id = cast_action_card_id(&self.action);
        self.asked
            && events.iter().any(|e| match e {
                GameEventWire::AbilityActivated { source, .. } => *source == id,
                GameEventWire::TappedForMana { card_id, .. } => *card_id == id,
                _ => false,
            })
    }
}

#[derive(Resource, Default)]
pub struct PendingManaCast(pub Option<PendingCast>);

/// Marker substring of `GameError::ManualTapRequired`'s message. Kept in
/// sync with `crabomination::game::GameError::ManualTapRequired`.
const MANUAL_TAP_MARKER: &str = "Tap mana to pay";

/// Receive raw server messages. [`Mutex`]-wrapped because [`mpsc::Receiver`]
/// is `!Sync` and Bevy [`Resource`]s must be `Sync`.
#[derive(Resource)]
pub struct NetInbox(pub Mutex<mpsc::Receiver<ServerMsg>>);

impl NetInbox {
    /// Drain all pending messages, reporting whether the channel has
    /// disconnected (the reader thread exited because the socket closed). The
    /// flag drives mid-match reconnection.
    pub fn drain(&self) -> (Vec<ServerMsg>, bool) {
        // A reader-thread panic while holding the lock must not take the
        // whole app down on the next frame — recover the poisoned guard.
        let rx = self.0.lock().unwrap_or_else(|p| p.into_inner());
        let mut msgs = Vec::new();
        let disconnected = loop {
            match rx.try_recv() {
                Ok(m) => msgs.push(m),
                Err(mpsc::TryRecvError::Empty) => break false,
                Err(mpsc::TryRecvError::Disconnected) => break true,
            }
        };
        (msgs, disconnected)
    }
}

/// The latest authoritative view projected for this seat by the server.
#[derive(Resource, Default)]
pub struct CurrentView(pub Option<ClientView>);

/// Client-side mirror of the server's lobby protocol, kept current by
/// [`poll_net`]. The lobby-browser UI renders from this; cleared between
/// sessions by [`teardown_net_session`].
#[derive(Resource, Default)]
pub struct LobbyState {
    /// Latest advertised open lobbies (from `ServerMsg::LobbyList`).
    pub lobbies: Vec<crabomination::net::LobbyInfo>,
    /// Whether the server has sent that list yet.
    pub listed: bool,
    /// Latest advertised in-progress matches available to spectate (from
    /// `ServerMsg::SpectatableList`).
    pub spectatable: Vec<crabomination::net::SpectatableInfo>,
    /// The lobby we've created/joined and are waiting in, with our slot.
    pub joined: Option<(crabomination::net::LobbyInfo, usize)>,
    /// The draft there, and when we heard of it.
    pub draft: Option<(crabomination::net::DraftView, Instant)>,
    /// When time is up for building the decks there, if there is a limit.
    pub decks_due: Option<Instant>,
    /// When the next round of its tournament begins, whoever is ready.
    pub round_due: Option<Instant>,
    /// What gets our seat in it back (`ServerMsg::SeatToken`).
    pub seat_token: Option<String>,
    /// Most recent lobby error, for display until the player's next move.
    pub last_error: Option<String>,
    /// Set once `MatchStarted` arrives so the browser can hand off to InGame.
    pub match_started: bool,
    /// Who else is on the server and at no table, while we are at one that waits
    /// for players (`ServerMsg::Around`).
    pub around: Vec<String>,
    /// The tables we have been invited to.
    pub invited: Vec<Invitation>,
}

/// `by` would like us at their table.
#[derive(Clone, Debug)]
pub struct Invitation {
    pub by: String,
    pub code: String,
    pub lobby: crabomination::net::LobbyInfo,
}

impl LobbyState {
    /// We are at this table, as it is now.
    pub(crate) fn sit(&mut self, info: crabomination::net::LobbyInfo, slot: usize) {
        self.decks_due = match &info.draft {
            Some(crabomination::net::DraftStage::Built { seconds: Some(left), .. }) => Some(Instant::now() + Duration::from_secs((*left).into())),
            _ => None,
        };
        let next_in = info.event.as_ref().and_then(|event| event.next_in);
        self.round_due = next_in.map(|left| Instant::now() + Duration::from_secs(left.into()));
        self.joined = Some((info, slot));
    }

    /// Seconds left at `now` to build the decks at our table, if there is a
    /// limit.
    pub(crate) fn deck_seconds(&self, now: Instant) -> Option<u32> {
        // While the table waits for someone, the time doesn't run.
        if let Some((crabomination::net::LobbyInfo { waits: true, draft, .. }, _)) = &self.joined {
            return match draft {
                Some(crabomination::net::DraftStage::Built { seconds, .. }) => *seconds,
                _ => None,
            };
        }
        let due = self.decks_due.filter(|_| self.joined.is_some());
        due.map(|due| due.saturating_duration_since(now).as_secs_f32().ceil() as u32)
    }
}

/// Seat index assigned by the server during handshake.
#[derive(Resource, Default)]
pub struct OurSeat(pub usize);

/// The connection to the server, below the lobby and the match. The default
/// is a match played in this process: no server, and no rules but its own.
#[derive(Resource, Default)]
pub struct ServerLink {
    /// Whether there is a server at all.
    pub remote: bool,
    /// The protocol it announced. `None` until it does.
    pub version: Option<Version>,
    /// Its version of the game ([`crabomination::VERSION`]), if it says.
    pub build: String,
    /// The connection is closed, by whoever.
    pub lost: bool,
    /// The rules of the lobby match being played (`ServerMsg::Table`).
    pub table: Option<TableSettings>,
    /// The best-of-three match this is a game of, as it stood before it.
    pub series: Option<crabomination::series::Standing>,
    /// The server lets us go back to the table when the match is over.
    play_again: bool,
    /// Each seat's round trip (`ServerMsg::Links`).
    pub rtt_ms: Vec<Option<u32>>,
    /// Whose player lost the connection, or has stopped playing.
    pub away: crate::systems::stand_in::Away,
    /// Who is watching.
    pub watchers: Vec<String>,
    /// What the players have promised one another.
    pub deals: Vec<crabomination::net::DealView>,
    /// The game's code, if it can be put aside for another day.
    pub code: Option<String>,
    /// What is played, as the server says.
    pub(crate) format: Option<crate::menu::MatchFormat>,
    /// The table decides whether to.
    pub aside: Option<crabomination::net::AsideAsked>,
    /// The game log says cheats are on.
    cheats_told: bool,
}

impl ServerLink {
    /// A connection was just made, the first or a reconnect: what is known of
    /// the table stays.
    pub(crate) fn open(&mut self) {
        self.remote = true;
        self.lost = false;
        self.version = None;
        self.build.clear();
    }

    /// Whether the other end of a match knows what came with `protocol`: a
    /// server of that or later, or this very program.
    pub(crate) fn speaks(&self, protocol: u32) -> bool {
        !self.remote || self.version.is_some_and(|v| v.protocol >= protocol)
    }

    /// Whether the server can take a player off a table, and has a timer and
    /// a number of seats to set for one, and your own deck in Modern
    /// (protocol 2).
    pub(crate) fn has_table_rules(&self) -> bool {
        self.version.is_some_and(|v| v.protocol >= 2)
    }

    /// Whether the server's tables have matches of best of three (protocol 3).
    pub(crate) fn has_matches(&self) -> bool {
        self.version.is_some_and(|v| v.protocol >= 3)
    }

    /// Whether the server's tables can draft their decks (protocol 5).
    pub(crate) fn has_drafts(&self) -> bool {
        self.version.is_some_and(|v| v.protocol >= 5)
    }

    /// Whether the server's tables can limit the time for the decks, and hear
    /// how far they are (protocol 7).
    pub(crate) fn has_deck_limit(&self) -> bool {
        self.version.is_some_and(|v| v.protocol >= 7)
    }

    /// Whether the server knows brackets, and each deck's chance to win
    /// (protocol 9).
    pub(crate) fn has_brackets(&self) -> bool {
        self.version.is_some_and(|v| v.protocol >= 9)
    }

    /// Whether the server has card pools, variants and cubes of the players' own
    /// (protocol 10).
    pub(crate) fn has_variants(&self) -> bool {
        self.version.is_some_and(|v| v.protocol >= 10)
    }

    /// Whether a table where no game is being played can be put aside for another
    /// day (protocol 13).
    pub(crate) fn puts_tables_aside(&self) -> bool {
        self.version.is_some_and(|v| v.protocol >= 13)
    }

    /// Whether the server passes on how the players have their side of the
    /// table (protocol 11).
    pub(crate) fn has_looks(&self) -> bool {
        self.version.is_some_and(|v| v.protocol >= 11)
    }

    /// Whether the server's tables can ban Universes Beyond (protocol 8).
    pub(crate) fn has_beyond_ban(&self) -> bool {
        self.version.is_some_and(|v| v.protocol >= 8)
    }

    /// Whether someone plays `seat`, not only a bot: also someone who lost the
    /// connection.
    pub(crate) fn has_player(&self, seat: usize) -> bool {
        self.rtt_ms.get(seat).is_some_and(Option::is_some) || self.away.is_away(seat).is_some()
    }

    /// Whether the debug console works here: always in a local match, in a
    /// lobby match if its host allowed it.
    pub fn cheats_allowed(&self) -> bool {
        self.table.map_or(!self.remote, |t| t.allow_cheats)
    }

    /// Whether the server is of a version that only a newer one than ours can
    /// play on.
    pub(crate) fn wants_an_update(&self) -> bool {
        self.version.is_some_and(|v| Version::OURS.check(v) == Err(VersionMismatch::WeAreTooOld))
    }

    /// Why this build can't play on the server at all, if it can't.
    fn mismatch(&self) -> Option<String> {
        let ours = crabomination::VERSION;
        // One from before 0.2 doesn't say which it is.
        let theirs = if self.build.is_empty() { String::new() } else { format!(" ({})", self.build) };
        match Version::OURS.check(self.version?) {
            Ok(()) => None,
            Err(VersionMismatch::PeerTooOld) => Some(format!(
                "That server runs an older version of the game{theirs}, which yours ({ours}) can't join. Its host has to update it."
            )),
            Err(VersionMismatch::WeAreTooOld) => {
                Some(format!("That server runs a newer version of the game{theirs}. Update yours ({ours}) to join it."))
            }
        }
    }

    /// What to tell a player whose connection to `addr` closed.
    pub(crate) fn why_lost(&self, addr: &str) -> String {
        if let Some(why) = self.mismatch() {
            why
        } else if self.version.is_some() {
            format!("Lost the connection to {addr}.")
        } else if cfg!(target_arch = "wasm32") {
            // A browser doesn't say whether it ever got through.
            format!("Couldn't connect to {addr}. The server may be down, full, or running an older version of the game.")
        } else {
            // A server says who it is before anything else, unless it is full
            // or from before there was anything to say.
            format!("{addr} closed the connection. The server may be full, or running an older version of the game.")
        }
    }
}

/// Storage key holding the last reconnectable match as
/// `addr\ntoken\nformat` — written when the server issues a `ResumeToken`,
/// cleared on match end / intentional leave. A fourth line, `table`, is for a
/// seat at a table with a draft or between two games (`lobby_ui`). Survives a crash, a force-quit
/// or a reconnect that got nowhere, so the menu can offer "Rejoin Last Match".
pub const RESUME_STORAGE_KEY: &str = "resume_last";

/// The seat to come back to if the connection drops. The server issues a
/// `ResumeToken` at match start; [`maybe_reconnect`] opens a fresh connection
/// to `server_addr` and re-claims the seat with `Resume { token }`. `None`
/// token ⇒ not a reconnectable match (in-process / spectate).
#[derive(Resource, Default)]
pub struct ResumeInfo {
    pub token: Option<String>,
    /// The token of the match that just ended, if its table is still there
    /// (`ClientMsg::PlayAgain`).
    pub again: Option<String>,
    /// Watching a match of the tournament we are in: what gets us back to its table.
    pub hall: Option<String>,
    pub server_addr: Option<String>,
    /// Set while the seat is not ours: from the connection dropping (or
    /// "Rejoin Last Match") until the server sends the game again.
    pub down: Option<Reconnect>,
}

/// A reconnect under way.
pub struct Reconnect {
    since: Instant,
    /// When the last attempt started.
    tried: Option<Instant>,
    dial: Option<Dial>,
    /// Connected, and asked for the seat.
    asked: bool,
    /// The server's answer, if it is no.
    refused: Option<String>,
    /// The game went on at another server (`crate::handover`): whose, "Bob's".
    moved: Option<String>,
}

impl ResumeInfo {
    /// What gets us back to the table of the match that is over, or that we watch.
    pub(crate) fn way_back(&self) -> Option<&String> {
        self.again.as_ref().or(self.hall.as_ref())
    }

    /// The game goes on at `addr`, on `whose` computer.
    pub(crate) fn move_to(&mut self, addr: String, whose: String) {
        self.server_addr = Some(addr);
        self.down = Some(Reconnect { moved: Some(whose), ..default() });
    }
}

impl Default for Reconnect {
    fn default() -> Self {
        Self { since: Instant::now(), tried: None, dial: None, asked: false, refused: None, moved: None }
    }
}

/// Events produced by the most recent server action, cleared each frame before
/// new messages arrive. Systems that drive animations should read this once
/// per action batch (the same frame events arrive) before it is overwritten.
#[derive(Resource, Default)]
pub struct LatestServerEvents(pub Vec<GameEventWire>);

/// Whether the match server has signalled game-over.
#[derive(Resource, Default)]
pub struct MatchEnded(pub Option<Option<usize>>);

/// Live TCP socket handle for a networked match, kept so leaving a game
/// can `shutdown` it immediately rather than waiting for the ~2-minute
/// keepalive timeout to reap a half-open connection. `None` for
/// in-process matches (vs-bot, host, spectate), where dropping
/// [`NetOutbox`] already tears the channel down.
#[derive(Resource, Default)]
pub struct NetConnection(
    #[cfg(not(target_arch = "wasm32"))] pub Option<std::net::TcpStream>,
    // wasm: the socket handle lives in the NonSend `ws_client::WsSocket`
    // resource instead (web_sys::WebSocket is !Send); this stays a unit
    // placeholder so shared code can keep passing NetConnection around.
    #[cfg(target_arch = "wasm32")] pub Option<()>,
);

/// Registers network resources and the polling + startup systems.
pub struct SinglePlayerPlugin;

impl Plugin for SinglePlayerPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<CurrentView>()
            .init_resource::<OurSeat>()
            .init_resource::<LatestServerEvents>()
            .init_resource::<MatchEnded>()
            .init_resource::<NetConnection>()
            .init_resource::<PendingManaCast>()
            .init_resource::<LobbyState>()
            .init_resource::<ResumeInfo>()
            .init_resource::<ServerLink>()
            .init_resource::<RopeClock>()
            .init_resource::<ChessClock>()
            .init_resource::<ChatInbox>()
            .init_resource::<crate::systems::pointing::Pointed>()
            .init_resource::<crate::systems::watching::Showing>()
            .init_resource::<crate::systems::why::BotMoves>()
            .init_resource::<crate::systems::why::Why>()
            .init_resource::<crate::systems::loops::Loops>()
            .add_systems(PreUpdate, poll_net)
            // Reconnect runs only when a reconnectable match's link has dropped.
            .add_systems(Update, maybe_reconnect.run_if(|r: Res<ResumeInfo>| r.down.is_some()))
            .add_systems(
                Update,
                (
                    leave_a_lost_match,
                    announce_cheats,
                    crate::local_match::broken::say_it_broke,
                    crate::local_match::broken::after_it_broke,
                )
                    .run_if(in_state(crate::menu::AppState::InGame)),
            );
        // Browser transport: flush outbound ClientMsgs into the WebSocket
        // before poll_net drains the inbound side each tick.
        #[cfg(target_arch = "wasm32")]
        app.add_systems(
            PreUpdate,
            (crate::ws_client::pump_ws, crate::local_match::browser::pump_match).before(poll_net),
        );
        app
            .add_systems(
                Update,
                (
                    drive_pending_mana_cast,
                    update_pending_cast_banner,
                    update_reconnect_banner,
                    update_rope_banner,
                    update_chess_clock_chip,
                ),
            );
        // Network installation happens via `crate::menu::start_net_session_from_menu`
        // on entry to `AppState::InGame` — see `main.rs` wiring.
    }
}

/// Drain the inbox each pre-update tick. Applies `YourSeat`, `View`, and
/// `Events` messages to their respective resources; logs `ActionError`s.
#[allow(clippy::too_many_arguments)]
pub fn poll_net(
    inbox: Option<Res<NetInbox>>,
    outbox: Option<Res<NetOutbox>>,
    mut view: ResMut<CurrentView>,
    mut seat: ResMut<OurSeat>,
    mut events: ResMut<LatestServerEvents>,
    mut ended: ResMut<MatchEnded>,
    mut pending_cast: ResMut<PendingManaCast>,
    mut lobby: ResMut<LobbyState>,
    mut resume: ResMut<ResumeInfo>,
    mut rope: ResMut<RopeClock>,
    mut chess: ResMut<ChessClock>,
    // Paired: a system takes at most sixteen parameters.
    (mut chat, mut pointed, mut showing, mut takeback, mut hint, mut moves, mut link, mut seen, snapshot): (
        ResMut<ChatInbox>,
        ResMut<crate::systems::pointing::Pointed>,
        ResMut<crate::systems::watching::Showing>,
        ResMut<crate::systems::takeback::Takeback>,
        ResMut<crate::systems::hint_button::SuggestedMove>,
        ResMut<crate::systems::compare::Moves>,
        ResMut<ServerLink>,
        ResMut<crate::replay::seen::Seen>,
        Option<Res<crate::menu::LatestSnapshot>>,
    ),
    (active_format, speed, mut commands, mut bot_moves, mut why, mut loops): (
        Option<Res<crate::systems::game_over::ActiveMatchFormat>>,
        Option<Res<crate::systems::animate::AnimationSpeed>>,
        Commands,
        ResMut<crate::systems::why::BotMoves>,
        ResMut<crate::systems::why::Why>,
        ResMut<crate::systems::loops::Loops>,
    ),
    time: Res<Time>,
    mut blocking: ResMut<crate::game::BlockingState>,
    mut log: ResMut<crate::game::GameLog>,
) {
    let Some(inbox) = inbox else { return };
    bot_moves.next_frame(events.0.len());
    events.0.clear();
    let (drained, disconnected) = inbox.drain();
    // Left alone when it is empty: a take marks it changed, every frame.
    let mut queue = if takeback.held.is_empty() { default() } else { std::mem::take(&mut takeback.held) };
    // Someone watching is shown the game at a pace they can follow.
    let watching = view.0.as_ref().is_some_and(|cv| cv.your_seat == crabomination::net::SPECTATOR_SEAT);
    let speed = speed.map_or(1.0, |s| s.0);
    queue.extend(showing.pass(drained, watching, time.elapsed_secs_f64(), speed));
    // The end of the connection comes after what they have yet to see.
    let disconnected = disconnected && !showing.is_behind();
    let mut put_aside = false;
    // Set when a game-state message arrives: the seat is ours (again).
    let mut got_game_msg = false;
    // A replay is made of what is seen here, unless the match has a record.
    let film = !queue.is_empty() && crate::replay::seen::record(snapshot.as_deref()).is_none();
    while let Some(msg) = queue.pop_front() {
        // A take-back's mark or rewind is applied before this frame's events
        // are folded into the log and stats (`takeback::apply_rewinds`): one
        // behind events waits for the next frame, with everything after it,
        // or it would land on the wrong side of them.
        if matches!(msg, ServerMsg::UndoMark { .. } | ServerMsg::Rewound { .. }) && !events.0.is_empty() {
            queue.push_front(msg);
            takeback.held = std::mem::take(&mut queue);
            break;
        }
        match msg {
            ServerMsg::YourSeat(s) => {
                seat.0 = s;
                got_game_msg = true;
                // A fresh seating, a reconnect included: a take-back request
                // open when the link dropped was declined while we were away
                // (the server sends one still open again right behind this),
                // and a hint asked for was answered to the old link. Kept,
                // the first stopped auto-pass and the second the Hint button
                // for the rest of the game.
                takeback.asked = None;
                *hint = Default::default();
            }
            // The match is starting — the lobby browser uses this to leave the
            // browser and enter the game.
            ServerMsg::MatchStarted => {
                lobby.match_started = true;
                got_game_msg = true;
                // Heard again on a reconnect: a take-back the table still has
                // to answer comes after it, and so does who is away.
                takeback.asked = None;
                link.away = Default::default();
                link.deals.clear();
                lobby.invited.clear();
            }
            ServerMsg::View(v) => {
                rope.seen_view(&v);
                if film {
                    seen.see(&v);
                }
                view.0 = Some(*v);
                got_game_msg = true;
            }
            // Appended, not assigned: the server sends one `Update` per
            // action and bots act back-to-back, so a frame can drain several
            // (a pod's three bots, routinely). Assigning kept only the last
            // batch, and the log, match stats and impact effects lost the rest.
            ServerMsg::Events(evs) => {
                pending_cast.0.take_if(|pc| pc.went_through(&evs));
                if film {
                    seen.hear(&evs);
                }
                events.0.extend(evs);
            }
            // Combined per-action frame: apply the events (for animation)
            // and the post-action view together.
            ServerMsg::Update { events: evs, view: v } => {
                pending_cast.0.take_if(|pc| pc.went_through(&evs));
                if film {
                    seen.hear(&evs);
                    seen.see(&v);
                }
                events.0.extend(evs);
                rope.seen_view(&v);
                view.0 = Some(*v);
                got_game_msg = true;
            }
            // The per-action rope armed for this seat — start the local
            // countdown (rendered by `update_rope_banner`).
            ServerMsg::Rope { seconds } => {
                rope.deadline = Some(time.elapsed_secs_f64() + seconds as f64);
            }
            // Chess-clock update: arm our own countdown deadline, and mirror
            // the per-seat remaining times (when the server sends them) so
            // both players' clocks can render at all times.
            ServerMsg::Clock { seconds, seats: clock_seats, running } => {
                chess.deadline = Some(time.elapsed_secs_f64() + seconds as f64);
                chess.seats = clock_seats.iter().map(|s| s.map(|v| v as f64)).collect();
                chess.running = running;
                chess.armed_at = time.elapsed_secs_f64();
            }
            // Table news: a seat dropped, came back, or didn't.
            ServerMsg::Notice { text } => log.push_colored(text, crate::theme::TEXT_INFO),
            // A take-back: `systems::takeback` resets the client once the
            // restored view (which follows) is in.
            ServerMsg::Rewound { by, label, to, saw } => {
                takeback.asked = None;
                seen.take_back(to);
                takeback.heard.push(crate::systems::takeback::Heard::Rewound { by, label, to, saw })
            }
            // Another player's consent: the match pauses — the rope with it —
            // until the table answers.
            ServerMsg::UndoRequested { by, label, saw, seconds, waiting } => {
                rope.deadline = None;
                let deadline = time.elapsed_secs_f64() + seconds as f64;
                let asked = crate::systems::takeback::Asked { by, label, saw, waiting, deadline, answered: false, repeat: None };
                takeback.ask(asked, &view, &mut log);
            }
            ServerMsg::UndoDeclined { by, reason } => takeback.declined(by, &reason, &view, &mut log),
            ServerMsg::UndoMark { id } => {
                if film {
                    seen.mark(id);
                }
                takeback.heard.push(crate::systems::takeback::Heard::Mark(id))
            }
            ServerMsg::UndoPoints(points) => takeback.points = points,
            ServerMsg::Hint { label, card, note } => hint.receive(label, card, note, time.elapsed_secs()),
            ServerMsg::Options { options, done, note } => moves.receive(options, done, note),
            ServerMsg::BotMove { id, .. } => bot_moves.hear(events.0.len(), id),
            ServerMsg::Why(answer) => why.hear(answer),
            ServerMsg::Loop(news) => loops.hear(news, &mut takeback, &view, &mut log, time.elapsed_secs_f64()),
            ServerMsg::HintProgress { label, card, win, runner_up, done, budget } => {
                hint.progress(&label, card, win, runner_up, done, budget);
            }
            ServerMsg::Chat { seat, name, text } => {
                chat.0.push((seat, name, text));
                // Drained on a visit to a server and in a match; don't let the
                // inbox grow unbounded in other states.
                if chat.0.len() > 200 {
                    let excess = chat.0.len() - 200;
                    chat.0.drain(..excess);
                }
            }
            ServerMsg::Pointed { by, at } => pointed.0.push((by, at)),
            ServerMsg::ActionError(e) => {
                if let Some(outbox) = &outbox {
                    outbox.refused();
                }
                // A rejected block declaration (CR 509.1 — a creature that
                // must block, an illegal pairing) has to put the player back
                // into blocking mode; otherwise the client thinks the blocks
                // are in and the window is gone for good.
                if view.0.as_ref().is_some_and(|cv| cv.step == crabomination::TurnStep::DeclareBlockers) {
                    blocking.declared = false;
                }
                // `ManualTapRequired`: the player has a choice of which mana
                // to tap. Arm a pending cast that re-fires once they tap
                // enough — rather than just dropping the action on the floor.
                if e.contains(MANUAL_TAP_MARKER) {
                    let last = outbox.as_ref().and_then(|ob| ob.last_cast());
                    // Answers come in the order asked, so while the held one is
                    // with the server this is about it, whatever was sent since:
                    // it is replaced by the land tapped meanwhile otherwise.
                    let held = pending_cast
                        .0
                        .as_mut()
                        .filter(|pc| pc.asked && view.0.as_ref().is_some_and(|cv| pc.still_there(cv)));
                    if let Some(pc) = held {
                        // Not enough yet. Mana tapped since it was sent is
                        // still to be tried, so the total stays as it was.
                        pc.asked = false;
                        if let Some(action) = last
                            && cast_action_card_id(&pc.action) == cast_action_card_id(&action)
                        {
                            pc.action = action;
                        }
                        pc.hint = e;
                    } else if let Some(action) = last
                        && let Some(cv) = view.0.as_ref()
                    {
                        let total = cv
                            .players
                            .iter()
                            .find(|p| p.seat == cv.your_seat)
                            .map(|p| p.mana_pool.total())
                            .unwrap_or(0);
                        pending_cast.0 = Some(PendingCast {
                            action,
                            last_pool_total: total,
                            asked: false,
                            hint: e,
                            armed_turn: cv.turn,
                            armed_step: cv.step,
                        });
                    }
                } else if e.contains("action timeout") {
                    // The rope fired and the server acted for us — show a
                    // transient notice instead of a silent log line.
                    rope.fired_until = Some(time.elapsed_secs_f64() + 4.0);
                } else {
                    // Every other rejection used to go to stderr only, which
                    // no player sees: clicking an uncastable spell did
                    // nothing, gave no reason, and read as the client being
                    // stuck (reported for Traumatic Critique `{X}{U}{R}` with
                    // no red source). Put the engine's reason in the game log.
                    if let Some(pc) = pending_cast.0.as_mut() {
                        pc.asked = false;
                    }
                    eprintln!("net: server rejected action: {e}");
                    let e = view.0.as_ref().map_or_else(|| e.clone(), |cv| name_cards(&e, cv));
                    log.push_colored(e, crate::theme::text_danger());
                }
            }
            ServerMsg::MatchOver { winner } => {
                ended.0 = Some(winner);
                rope.deadline = None;
                chess.stop(time.elapsed_secs_f64());
                // Game's over — don't try to reconnect when the socket closes.
                // Its token still gets us back to the table.
                resume.again = resume.token.take().filter(|_| link.play_again);
                let more = link.series.is_some_and(|s| s.after(winner).winner().is_none())
                    || link.table.is_some_and(|table| table.tournament);
                match crate::storage::load(RESUME_STORAGE_KEY).filter(|_| more && resume.again.is_some()) {
                    // Closed now, the game has the way back to the match.
                    Some(seat) => {
                        let mut lines: Vec<_> = seat.lines().collect();
                        lines.resize(3, "");
                        lines.push("table");
                        crate::storage::save(RESUME_STORAGE_KEY, &lines.join("\n"));
                    }
                    None => crate::storage::remove(RESUME_STORAGE_KEY),
                }
            }
            // Reconnect: stash the token so a mid-match drop can re-claim the
            // seat — and persist it so a crashed client can rejoin from the
            // menu after a relaunch.
            ServerMsg::ResumeToken { token } => {
                // A lobby's format, or on a rejoin the one this line was saved
                // with, until the match says what it is.
                let format = match &lobby.joined {
                    Some((info, _)) => crate::menu::MatchFormat::from(info),
                    None => active_format.as_ref().map(|f| f.0).unwrap_or_default(),
                };
                resume.token = Some(token);
                save_seat(&resume, format);
            }
            // ── Lobby protocol → client-side mirror (rendered by the lobby
            //    browser UI) ────────────────────────────────────────────────
            ServerMsg::LobbyList { lobbies } => {
                // The server sends this only to those not in a lobby.
                (lobby.joined, lobby.draft, lobby.seat_token) = (None, None, None);
                lobby.lobbies = lobbies;
                // Until it has welcomed us it doesn't know our version, and a
                // list from then leaves out the games an old one can't read.
                // It sends another when we give our name (`JoinMatch`).
                lobby.listed |= link.version.is_some();
            }
            ServerMsg::LobbyJoined { lobby: info, your_slot } => {
                // This comes whenever anyone sits down or leaves, so it says
                // nothing about `last_error`.
                lobby.sit(info, your_slot);
            }
            ServerMsg::LobbyUpdated { lobby: info } => {
                let slot = lobby.joined.as_ref().map(|(_, s)| *s).unwrap_or(0);
                lobby.sit(info, slot);
            }
            ServerMsg::LobbyError { message } => {
                eprintln!("lobby: {message}");
                // While reconnecting, the only thing asked was the seat.
                if let Some(down) = resume.down.as_mut().filter(|d| d.asked) {
                    down.refused = Some(message.clone());
                }
                lobby.last_error = Some(message);
            }
            ServerMsg::Draft(view) => lobby.draft = Some((*view, Instant::now())),
            ServerMsg::SeatToken { token } => lobby.seat_token = Some(token),
            ServerMsg::SpectatableList { matches } => {
                lobby.spectatable = matches;
            }
            // ── The connection itself ───────────────────────────────────────
            ServerMsg::Welcome { version, build, .. } => {
                link.version = Some(version);
                link.build = build;
            }
            ServerMsg::Table { settings, play_again, series, code, format } => {
                if let Some(format) = format {
                    let format = crate::menu::MatchFormat::at_table(format, settings);
                    save_seat(&resume, format);
                    link.format = Some(format);
                    commands.insert_resource(crate::systems::game_over::ActiveMatchFormat(format));
                }
                link.code = code;
                link.table = Some(settings);
                link.play_again = play_again;
                link.series = series;
            }
            ServerMsg::Links { rtt_ms } => link.rtt_ms = rtt_ms,
            ServerMsg::Absent { seats } => {
                link.away = crate::systems::stand_in::Away::heard(seats, time.elapsed_secs_f64());
            }
            ServerMsg::Watchers { names } => link.watchers = names,
            ServerMsg::Deals { deals } => link.deals = deals,
            ServerMsg::AsideAsked { asked } => link.aside = asked,
            ServerMsg::PutAside { code, turn } => {
                // Nothing to reconnect to, once the server hangs up.
                resume.down = None;
                put_aside = true;
                // To the server we are at no table by now: the list of games
                // that may follow would clear what is noted of ours below.
                queue.clear();
                commands.queue(move |world: &mut World| crate::asides::put_aside(world, code, turn));
            }
            ServerMsg::HandOver { step } => {
                commands.queue(move |world: &mut World| crate::handover::step(world, step));
            }
            ServerMsg::Around { names } => lobby.around = names,
            ServerMsg::Invited { by, code, lobby: info } => {
                lobby.invited.retain(|i| i.code != code);
                lobby.invited.push(Invitation { by, code, lobby: info });
            }
            // The transport answers these.
            ServerMsg::Ping { .. } => {}
            ServerMsg::NotUnderstood => {
                let text = "This server and your game are different versions, and something didn't work.";
                eprintln!("net: {text}");
                log.push_colored(text, crate::theme::text_danger());
                lobby.last_error = Some(text.into());
            }
            // A bot seat this client volunteered to run must act
            // (`bot_runner`). With no live link the server times it out and
            // plays the move itself.
            ServerMsg::BotTurn { seat, request, kind, format, rewound, state } => {
                if let Some(o) = &outbox {
                    crate::bot_runner::submit(crate::bot_runner::BotTurn {
                        seat,
                        request,
                        kind,
                        format,
                        rewound,
                        state,
                        reply: o.0.clone(),
                    });
                }
            }
        }
    }
    if got_game_msg && resume.down.is_some() {
        resume.down = None;
    }
    // The reader thread exited (socket closed). If this is a reconnectable
    // match (we hold a resume token), get `maybe_reconnect` going, or tell it
    // that its new connection dropped too.
    if disconnected {
        if !link.lost {
            link.lost = true;
        }
        if resume.token.is_some() && !put_aside && ended.0.is_none() && resume.down.as_ref().is_none_or(|d| d.asked) {
            let down = resume.down.get_or_insert_default();
            down.asked = false;
        }
    }
}

/// Write down the seat we could come back to, for "Rejoin Last Match".
fn save_seat(resume: &ResumeInfo, format: crate::menu::MatchFormat) {
    if let (Some(addr), Some(token)) = (&resume.server_addr, &resume.token) {
        crate::storage::save(RESUME_STORAGE_KEY, &format!("{addr}\n{token}\n{}", format.key()));
    }
}

/// `OnExit(AppState::InGame)` — tear down the live network session so
/// leaving a match (via the settings menu, the game-over screen, or a
/// rematch into a different mode) actually disconnects: shut the TCP
/// socket down if one is open, drop the channel + snapshot resources,
/// and clear the cached view so the next match starts from a clean
/// slate. In-process matches have no socket — dropping [`NetOutbox`]
/// disconnects the seat channel, which lets the server-side match
/// thread observe the drop and exit.
pub fn teardown_net_session(
    mut commands: Commands,
    mut conn: ResMut<NetConnection>,
    mut view: ResMut<CurrentView>,
    mut ended: ResMut<MatchEnded>,
    mut pending_cast: ResMut<PendingManaCast>,
    mut lobby: ResMut<LobbyState>,
    mut resume: ResMut<ResumeInfo>,
    mut takeback: ResMut<crate::systems::takeback::Takeback>,
    mut link: ResMut<ServerLink>,
    mut showing: ResMut<crate::systems::watching::Showing>,
) {
    *takeback = Default::default();
    // A tournament goes on after its match, and is there to come back to.
    let in_a_cup = resume.again.is_some() && link.table.is_some_and(|table| table.tournament);
    *link = ServerLink::default();
    *showing = Default::default();
    #[cfg(not(target_arch = "wasm32"))]
    if let Some(stream) = conn.0.take() {
        let _ = stream.shutdown(std::net::Shutdown::Both);
    }
    // wasm: dropping the NonSend WsSocket closes the browser socket.
    #[cfg(target_arch = "wasm32")]
    {
        conn.0.take();
        commands.queue(|world: &mut World| {
            world.remove_non_send::<crate::ws_client::WsSocket>();
            // And with this one the match's worker stops.
            world.remove_non_send::<crate::local_match::browser::MatchWorker>();
        });
    }
    commands.remove_resource::<NetOutbox>();
    commands.remove_resource::<NetInbox>();
    commands.remove_resource::<crate::menu::LatestSnapshot>();
    commands.remove_resource::<crate::systems::watching::WatchPace>();
    view.0 = None;
    ended.0 = None;
    pending_cast.0 = None;
    *lobby = LobbyState::default();
    // Leaving on purpose (or after game over) — the persisted rejoin entry is
    // for coming back to a match, so clear it on a clean exit. Leaving because
    // the server can't be reached is not one: the match may still be there.
    if resume.down.is_none() && resume.hall.is_none() && !in_a_cup {
        crate::storage::remove(RESUME_STORAGE_KEY);
    }
    *resume = ResumeInfo::default();
}

/// How long to wait between reconnect attempts.
const RECONNECT_RETRY_DELAY: Duration = Duration::from_secs(2);

/// How long to keep trying to get a dropped seat back. Past both the server's
/// graces, a dropped seat's (`server::RECONNECT_GRACE`, 60 s) and a restarted
/// server's (`server::RESTART_GRACE`): a server that can be reached says at
/// once whether the match is still there, so giving up is only ever for one
/// that can't.
pub(crate) const RECONNECT_FOR: Duration = Duration::from_secs(300);
const _: () = assert!(
    RECONNECT_FOR.as_secs() > crabomination::server::RECONNECT_GRACE.as_secs()
        && RECONNECT_FOR.as_secs() >= crabomination::server::RESTART_GRACE.as_secs()
);

/// Mid-match reconnect ([`ResumeInfo::down`]): open a fresh connection to the
/// server and re-claim the seat with the resume token, every
/// [`RECONNECT_RETRY_DELAY`] for [`RECONNECT_FOR`]. Back to the menu, with
/// the reason, when the server says no or that runs out.
pub fn maybe_reconnect(world: &mut World) {
    let now = Instant::now();
    world.resource_scope(|world, mut resume: Mut<ResumeInfo>| {
        let resume = resume.bypass_change_detection();
        let Some(down) = resume.down.as_mut() else { return };
        let (Some(addr), Some(token)) = (&resume.server_addr, &resume.token) else {
            resume.down = None;
            return;
        };
        // A no is final, so the saved entry goes with it.
        let refused = down.refused.take().map(|why| format!("Can't rejoin: {why}."));
        let mismatch = || world.get_resource::<ServerLink>()?.mismatch();
        if let Some(why) = refused.or_else(mismatch) {
            crate::storage::remove(RESUME_STORAGE_KEY);
            return leave_match(world, why);
        }
        if now.duration_since(down.since) > RECONNECT_FOR {
            return leave_match(
                world,
                format!("Couldn't get back to {addr}. \"Rejoin Last Match\" tries again."),
            );
        }
        if down.asked {
            return; // the answer is on its way, or the connection will drop
        }
        if let Some(dial) = &down.dial {
            let Some(connected) = dial.poll(world) else { return };
            down.dial = None;
            match connected {
                Ok(()) => {
                    // In a browser this waits in the outbox until the socket
                    // is open.
                    let token = token.clone();
                    let ask = if down.moved.is_some() { ClientMsg::TakeUp { token } } else { ClientMsg::Resume { token } };
                    world.resource::<NetOutbox>().submit_msg(ask);
                    down.asked = true;
                }
                Err(e) => eprintln!("reconnect: {addr}: {e}"),
            }
        } else if down.tried.is_none_or(|t| now.duration_since(t) >= RECONNECT_RETRY_DELAY) {
            down.tried = Some(now);
            down.dial = Some(Dial::start(addr));
        }
    });
}

/// Back to the menu, which says `why`.
pub(crate) fn leave_match(world: &mut World, why: String) {
    eprintln!("net: {why}");
    if world.get_resource::<ServerLink>().is_some_and(ServerLink::wants_an_update)
        && let Some(new) = world.get_resource::<crate::updates::NewVersion>()
    {
        new.need();
    }
    if let Some(mut status) = world.get_resource_mut::<crate::menu::MenuStatus>() {
        status.0 = why;
    }
    if let Some(mut next) = world.get_resource_mut::<NextState<crate::menu::AppState>>() {
        next.set(crate::menu::AppState::Menu);
    }
}

/// A server's match we have no seat in to come back to (watching one) ends
/// with the connection. Without this the board stood still for good.
fn leave_a_lost_match(
    link: Res<ServerLink>,
    resume: Res<ResumeInfo>,
    ended: Res<MatchEnded>,
    mut commands: Commands,
) {
    if link.remote && link.lost && resume.token.is_none() && ended.0.is_none() {
        let why = link.why_lost(resume.server_addr.as_deref().unwrap_or("the server"));
        commands.queue(move |world: &mut World| leave_match(world, why));
    }
}

/// Say so in the game log when the table plays with cheats.
fn announce_cheats(mut link: ResMut<ServerLink>, mut log: ResMut<crate::game::GameLog>) {
    if !link.cheats_told && link.table.is_some_and(|t| t.allow_cheats) {
        link.cheats_told = true;
        log.push_colored("Cheats are on at this table: anyone can use the debug console.", crate::theme::ACCENT_ORANGE);
    }
}

/// Drive a `PendingCast`: re-submit the held cast each time the player's
/// mana pool grows (they tapped/added a source), so the engine accepts
/// it as soon as the pool covers the cost. Clears when it has gone through,
/// when the card leaves the castable zone, or the player presses Escape.
pub fn drive_pending_mana_cast(
    mut pending: ResMut<PendingManaCast>,
    outbox: Option<Res<NetOutbox>>,
    view: Res<CurrentView>,
    keys: Res<bevy::input::ButtonInput<bevy::input::keyboard::KeyCode>>,
) {
    if pending.0.is_none() {
        return;
    }
    if keys.just_pressed(bevy::input::keyboard::KeyCode::Escape) {
        pending.0 = None;
        return;
    }
    let Some(outbox) = outbox else {
        pending.0 = None;
        return;
    };
    // No live view (between matches) → drop any stale pending cast.
    let Some(cv) = &view.0 else {
        pending.0 = None;
        return;
    };
    let Some(pc) = pending.0.as_mut() else { return };

    // Passing the phase (or priority) abandons the cast — clear the banner
    // instead of letting it linger into the next step.
    if cv.turn != pc.armed_turn
        || cv.step != pc.armed_step
        || !cv.you_act()
    {
        pending.0 = None;
        return;
    }
    let Some(pc) = pending.0.as_mut() else { return };

    let Some(me) = cv.players.iter().find(|p| p.seat == cv.your_seat) else { return };
    if !pc.still_there(cv) {
        pending.0 = None;
        return;
    }
    // Re-attempt only when the pool grew (the player tapped a source): a
    // smaller one has paid for it, or a tap was taken back. Sent on any
    // change, an ability went off a second time as soon as its payment left
    // the pool: its source is still there, unlike a card cast from the hand.
    let total = me.mana_pool.total();
    if total < pc.last_pool_total && pc.asked {
        pending.0 = None;
    } else if total > pc.last_pool_total && !pc.asked {
        pc.last_pool_total = total;
        pc.asked = true;
        outbox.submit_auto(pc.action.clone());
    } else if !pc.asked {
        pc.last_pool_total = total;
    }
}

/// Marker for the on-screen "tap mana to pay …" banner.
#[derive(Component)]
struct PendingCastBanner;

/// The cost the engine is actually waiting on, lifted out of the
/// `ManualTapRequired` message (`"Tap mana to pay {2} — …"`).
///
/// The banner used to re-derive the cost from the card's *printed* mana cost,
/// which is the wrong number twice over: an activated ability pays the
/// ability's cost, not the card's (Sundering Archaic's `{2}` ability read as
/// its `{6}` body, so the readout still demanded `{4}` after the two lands
/// that paid for it), and a cost-reduced / -increased cast pays neither.
/// `GameError::ManualTapRequired` already carries `cost.summary()`, so take
/// the authoritative string from there.
fn hint_cost_str(hint: &str) -> Option<&str> {
    let rest = hint.split_once("pay ")?.1;
    // The message continues " — you have more than one way …"; the cost is
    // everything up to that em dash (or the whole tail if the wording drifts).
    Some(rest.split(" —").next().unwrap_or(rest).trim())
}

/// Show a top-of-screen banner while a cast is waiting on manual mana
/// tapping, so the player knows to tap their sources (or press Escape).
/// "{1}{U} to go" — the part of `cost` the viewer's current pool doesn't
/// cover yet, for the manual-tap banner. `cost` is a `ManaCost::summary()`
/// string (`"{1}{U}"`). Display-only approximation (hybrid/Phyrexian/snow
/// pips count as their colored side; X as 0): the engine remains
/// authoritative about acceptance — this just tells the player roughly
/// what's still missing as they tap.
fn remaining_cost_label(cost: &str, pool: &crabomination::mana::ManaPool) -> Option<String> {
    use crabomination::mana::Color as MC;
    const COLORS: [(MC, char); 5] = [
        (MC::White, 'W'),
        (MC::Blue, 'U'),
        (MC::Black, 'B'),
        (MC::Red, 'R'),
        (MC::Green, 'G'),
    ];
    let mut pool_left: Vec<(MC, u32)> = COLORS.iter().map(|(c, _)| (*c, pool.amount(*c))).collect();
    let colored_total: u32 = pool_left.iter().map(|(_, n)| n).sum();
    let other_pool = pool.total().saturating_sub(colored_total); // colorless & friends
    let mut need: Vec<(char, u32)> = Vec::new(); // colored pips still missing
    let mut generic = 0u32;
    // `{1}{W/U}{G/P}` → the pips between the braces, in order.
    for sym in cost.split('}').filter_map(|t| t.split_once('{').map(|(_, sym)| sym)) {
        // Hybrid / Phyrexian pips (`W/U`, `G/P`, `W/U/P`) count as their first
        // colored half; `{2/W}` mono-hybrid as its colored half.
        let head = sym.split('/').next().unwrap_or(sym);
        let colored = match head {
            "W" => Some(MC::White),
            "U" => Some(MC::Blue),
            "B" => Some(MC::Black),
            "R" => Some(MC::Red),
            "G" => Some(MC::Green),
            // `{C}` colorless and `{S}` snow are one generic-ish pip each;
            // `{X}` is announced separately and counts as 0 here.
            "C" | "S" => {
                generic += 1;
                None
            }
            "X" => None,
            // `{2/W}`: a numeric head with a colored tail is payable either
            // way — bill it as its colored half, like the other hybrids.
            n => match n.parse::<u32>() {
                Ok(v) => {
                    if let Some(tail) = sym.split('/').nth(1) {
                        match tail {
                            "W" => Some(MC::White),
                            "U" => Some(MC::Blue),
                            "B" => Some(MC::Black),
                            "R" => Some(MC::Red),
                            "G" => Some(MC::Green),
                            _ => {
                                generic += v;
                                None
                            }
                        }
                    } else {
                        generic += v;
                        None
                    }
                }
                Err(_) => None,
            },
        };
        if let Some(c) = colored {
            let slot = pool_left.iter_mut().find(|(pc, _)| *pc == c).expect("five colors");
            if slot.1 > 0 {
                slot.1 -= 1;
            } else {
                let letter = COLORS.iter().find(|(pc, _)| *pc == c).expect("five colors").1;
                match need.iter_mut().find(|(l, _)| *l == letter) {
                    Some(e) => e.1 += 1,
                    None => need.push((letter, 1)),
                }
            }
        }
    }
    // Whatever pool remains (colored leftovers + colorless) covers generic.
    let leftover: u32 = pool_left.iter().map(|(_, n)| n).sum::<u32>() + other_pool;
    let generic_missing = generic.saturating_sub(leftover);
    if need.is_empty() && generic_missing == 0 {
        return None;
    }
    let mut out = String::new();
    if generic_missing > 0 {
        out.push_str(&format!("{{{generic_missing}}}"));
    }
    for (letter, n) in need {
        for _ in 0..n {
            out.push_str(&format!("{{{letter}}}"));
        }
    }
    Some(out)
}

/// Marker for the banner's text node so the remaining-cost readout can be
/// updated in place as the player taps sources.
#[derive(Component)]
struct PendingCastBannerText;

fn pending_cast_banner_label(pc: &PendingCast, view: &CurrentView, esc: &str) -> String {
    let remaining = view.0.as_ref().and_then(|cv| {
        let me = cv.players.iter().find(|p| p.seat == cv.your_seat)?;
        remaining_cost_label(hint_cost_str(&pc.hint)?, &me.mana_pool)
    });
    match remaining {
        Some(missing) => {
            format!("{} — {missing} to go · tap mana sources, or {esc} to cancel", pc.hint)
        }
        None => format!("{} — tap mana sources, or {esc} to cancel", pc.hint),
    }
}

fn update_pending_cast_banner(
    mut commands: Commands,
    binds: Res<crate::keybinds::Keybinds>,
    pending: Res<PendingManaCast>,
    view: Res<CurrentView>,
    existing: Query<Entity, With<PendingCastBanner>>,
    mut text_q: Query<&mut crate::mana_text::ManaText, With<PendingCastBannerText>>,
) {
    match (&pending.0, existing.iter().next()) {
        (Some(pc), Some(_)) => {
            // Live update: the remaining-cost readout shrinks as sources tap.
            let label = pending_cast_banner_label(pc, &view, binds.esc());
            for mut text in &mut text_q {
                text.set(&label);
            }
        }
        (Some(pc), None) => {
            let label = pending_cast_banner_label(pc, &view, binds.esc());
            commands
                .spawn((
                    Node {
                        position_type: PositionType::Absolute,
                        top: Val::Px(64.0),
                        left: Val::Px(0.0),
                        width: Val::Percent(100.0),
                        justify_content: JustifyContent::Center,
                        ..default()
                    },
                    PendingCastBanner,
                    crate::systems::top_banners::TopBanner { rank: crate::systems::top_banners::Rank::Prompt, rest: 64.0 },
                    crate::systems::game_ui::InGameRoot,
                    Pickable::IGNORE,
                    GlobalZIndex(crate::theme::layer::BANNER),
                ))
                .with_children(|row| {
                    // "{1}{U} to go" in mana pips (`mana_text`).
                    row.spawn((
                        crate::mana_text::ManaText::new(label, 16.0, crate::theme::ACCENT_GOLD),
                        PendingCastBannerText,
                        BackgroundColor(Color::srgba(0.04, 0.06, 0.12, 0.92)),
                        Node {
                            padding: UiRect::axes(Val::Px(14.0), Val::Px(6.0)),
                            border_radius: BorderRadius::all(Val::Px(6.0)),
                            ..default()
                        },
                        Pickable::IGNORE,
                    ));
                });
        }
        (None, Some(e)) => {
            commands.entity(e).despawn();
        }
        _ => {}
    }
}

/// Marker for the "connection lost — reconnecting" banner shown while
/// `maybe_reconnect` is retrying a dropped match link.
#[derive(Component)]
struct ReconnectBanner;

/// Marker for the banner's text node so the attempt counter can be updated
/// in place between retries.
#[derive(Component)]
struct ReconnectBannerText;

/// Surface the mid-match reconnect loop (`maybe_reconnect`) to the player.
/// Without this the board simply freezes while the background retries run.
fn update_reconnect_banner(
    mut commands: Commands,
    resume: Res<ResumeInfo>,
    fonts: Option<Res<crate::theme::UiFonts>>,
    existing: Query<Entity, With<ReconnectBanner>>,
    mut text_q: Query<&mut Text, With<ReconnectBannerText>>,
) {
    let reconnecting = resume.down.is_some();
    let secs = resume.down.as_ref().map_or(0, |d| d.since.elapsed().as_secs());
    let what = match resume.down.as_ref().and_then(|d| d.moved.as_ref()) {
        Some(whose) => format!("The game goes on at {whose} computer. Connecting…"),
        None => "Connection lost. Reconnecting…".into(),
    };
    let label = format!("⟳ {what} {}:{:02}", secs / 60, secs % 60);
    match (reconnecting, existing.iter().next()) {
        (true, None) => {
            let Some(fonts) = fonts else { return };
            commands
                .spawn((
                    Node {
                        position_type: PositionType::Absolute,
                        // Below the player bars.
                        top: Val::Px(120.0),
                        left: Val::Px(0.0),
                        width: Val::Percent(100.0),
                        justify_content: JustifyContent::Center,
                        ..default()
                    },
                    ReconnectBanner,
                    crate::systems::top_banners::TopBanner { rank: crate::systems::top_banners::Rank::Connection, rest: 120.0 },
                    crate::systems::game_ui::InGameRoot,
                    Pickable::IGNORE,
                    GlobalZIndex(crate::theme::layer::BANNER_URGENT),
                ))
                .with_children(|row| {
                    row.spawn((
                        Text::new(label),
                        ReconnectBannerText,
                        fonts.tf(16.0),
                        TextColor(crate::theme::ACCENT_ORANGE),
                        BackgroundColor(crate::theme::HUD_BG_DANGER),
                        Node {
                            padding: UiRect::axes(Val::Px(14.0), Val::Px(6.0)),
                            border_radius: BorderRadius::all(Val::Px(6.0)),
                            ..default()
                        },
                        Pickable::IGNORE,
                    ));
                });
        }
        (true, Some(_)) => {
            for mut text in &mut text_q {
                if text.0 != label {
                    text.0 = label.clone();
                }
            }
        }
        (false, Some(e)) => {
            commands.entity(e).despawn();
        }
        _ => {}
    }
}

/// Local mirror of the server's per-action rope (`ServerMsg::Rope`):
/// `deadline` is in `Time::elapsed_secs_f64` terms; `fired_until` shows the
/// "server acted for you" notice briefly after the rope expires.
#[derive(Resource, Default)]
pub struct RopeClock {
    pub deadline: Option<f64>,
    pub fired_until: Option<f64>,
}

impl RopeClock {
    /// The rope runs only while the match waits on this seat. When it still
    /// does the deadline stands: an accepted action starts the server's rope
    /// over and a fresh `Rope` follows this view, while a cast suspended to
    /// tap mana by hand moves neither (clearing it hid the countdown for the
    /// rest of a rope that was still running).
    fn seen_view(&mut self, cv: &ClientView) {
        let ours = match &cv.pending_decision {
            Some(d) => d.acting_player == cv.your_seat,
            None => cv.you_act(),
        };
        if !ours || cv.game_over.is_some() {
            self.deadline = None;
        }
    }
}

/// Marker for the rope-countdown banner.
#[derive(Component)]
struct RopeBanner;

/// Marker for the banner's text node (updated in place each tick).
#[derive(Component)]
struct RopeBannerText;

/// Countdown toast for the per-action rope: appears when ≤ 15s remain
/// ("act or the server acts for you"), and shows a short "time's up"
/// notice after the rope fires.
fn update_rope_banner(
    mut commands: Commands,
    rope: Res<RopeClock>,
    time: Res<Time>,
    fonts: Option<Res<crate::theme::UiFonts>>,
    existing: Query<Entity, With<RopeBanner>>,
    mut text_q: Query<&mut Text, With<RopeBannerText>>,
) {
    let now = time.elapsed_secs_f64();
    let label = if rope.fired_until.is_some_and(|u| now < u) {
        Some("⏱ Time's up — the server acted for you".to_string())
    } else {
        rope.deadline
            .map(|d| d - now)
            .filter(|&rem| rem > 0.0 && rem <= 15.0)
            .map(|rem| format!("⏱ Auto-act in {}s", rem.ceil() as u32))
    };
    match (label, existing.iter().next()) {
        (Some(label), None) => {
            let Some(fonts) = fonts else { return };
            commands
                .spawn((
                    Node {
                        position_type: PositionType::Absolute,
                        top: Val::Px(86.0),
                        left: Val::Px(0.0),
                        width: Val::Percent(100.0),
                        justify_content: JustifyContent::Center,
                        ..default()
                    },
                    RopeBanner,
                    crate::systems::top_banners::TopBanner { rank: crate::systems::top_banners::Rank::Clock, rest: 86.0 },
                    crate::systems::game_ui::InGameRoot,
                    Pickable::IGNORE,
                    GlobalZIndex(crate::theme::layer::BANNER_URGENT),
                ))
                .with_children(|row| {
                    row.spawn((
                        Text::new(label),
                        RopeBannerText,
                        fonts.tf(16.0),
                        TextColor(crate::theme::ACCENT_ORANGE),
                        BackgroundColor(crate::theme::HUD_BG_DANGER),
                        Node {
                            padding: UiRect::axes(Val::Px(14.0), Val::Px(6.0)),
                            border_radius: BorderRadius::all(Val::Px(6.0)),
                            ..default()
                        },
                        Pickable::IGNORE,
                    ));
                });
        }
        (Some(label), Some(_)) => {
            for mut text in &mut text_q {
                if text.0 != label {
                    text.0 = label.clone();
                }
            }
        }
        (None, Some(e)) => {
            commands.entity(e).despawn();
        }
        _ => {}
    }
}

/// Local mirror of the per-game chess clock (`ServerMsg::Clock`): the
/// absolute `Time::elapsed_secs_f64` instant our remaining match budget
/// runs out, plus (from newer servers) every seat's remaining time so both
/// players' clocks render at all times — including the opponent's while
/// they stall, and our own while we wait.
#[derive(Resource, Default)]
pub struct ChessClock {
    pub deadline: Option<f64>,
    /// Remaining seconds per seat as of `armed_at` (`None` = unclocked bot).
    /// Empty when the server predates per-seat clock broadcasts.
    pub seats: Vec<Option<f64>>,
    /// Seat currently burning time (its displayed value ticks down locally).
    pub running: Option<usize>,
    /// `Time::elapsed_secs_f64` when `seats` was captured.
    pub armed_at: f64,
}

impl ChessClock {
    /// The game is over: hold every clock where it is. They ran on over the
    /// result screen.
    fn stop(&mut self, now: f64) {
        if let Some(left) = self.running.take().and_then(|seat| self.seats.get_mut(seat)?.as_mut()) {
            *left = (*left - (now - self.armed_at)).max(0.0);
        }
        self.deadline = None;
    }
}

/// `text` with each card the server gives by number (`CardId(42)`) named, as
/// far as `cv` shows it.
pub(crate) fn name_cards(text: &str, cv: &crabomination::net::ClientView) -> String {
    const MARK: &str = "CardId(";
    let mut out = String::new();
    let mut rest = text;
    while let Some((before, after)) = rest.split_once(MARK) {
        out.push_str(before);
        let Some((number, tail)) = after.split_once(')') else { break };
        let name = number.parse().ok().and_then(|n| cv.name_of(crabomination::card::CardId(n)));
        match name {
            Some(name) => out.push_str(&name),
            None if out.is_empty() => out.push_str("That card"),
            None => out.push_str("that card"),
        }
        rest = tail;
    }
    out.push_str(rest);
    out
}

/// Marker for the chess-clock chip container.
#[derive(Component)]
struct ChessClockChip;

/// Marker for a chip text node (updated in place each tick). The payload is
/// the seat the line shows; `usize::MAX` for the legacy own-seat-only chip.
#[derive(Component)]
struct ChessClockChipText(usize);

/// Persistent match-clock chip: shows "♟ m:ss" while our seat is on the
/// per-game chess clock, switching to the danger palette under 30s. The
/// deadline is only meaningful while we hold priority — the server re-arms
/// it whenever we go back on the clock — so the chip hides otherwise.
fn update_chess_clock_chip(
    mut commands: Commands,
    chess: Res<ChessClock>,
    view: Res<CurrentView>,
    time: Res<Time>,
    fonts: Option<Res<crate::theme::UiFonts>>,
    existing: Query<Entity, With<ChessClockChip>>,
    mut text_q: Query<(&mut Text, &mut TextColor, &ChessClockChipText)>,
) {
    let now = time.elapsed_secs_f64();
    // Desired chip lines: (stable marker, label, danger-palette flag).
    let mut lines: Vec<(usize, String, bool)> = Vec::new();
    let fmt = |rem: f64| {
        let secs = rem.ceil() as u64;
        format!("{}:{:02}", secs / 60, secs % 60)
    };
    if !chess.seats.is_empty() {
        // Per-seat broadcast (newer servers): every clocked seat renders at
        // all times, the running seat's value ticking down locally.
        if let Some(cv) = view.0.as_ref() {
            for (seat, left) in chess.seats.iter().enumerate() {
                let Some(left) = left else { continue };
                let elapsed = if chess.running == Some(seat) {
                    now - chess.armed_at
                } else {
                    0.0
                };
                let rem = (left - elapsed).max(0.0);
                let name = crate::systems::game_ui::table_awareness::seat_label(&cv.players, cv.your_seat, seat);
                let running = if chess.running == Some(seat) { "♟ " } else { "" };
                lines.push((seat, format!("{running}{name} {}", fmt(rem)), rem <= 30.0));
            }
        }
    } else {
        // Legacy server (own-seat message only): countdown while we act.
        let our_turn = view
            .0
            .as_ref()
            .is_some_and(|v| v.you_act() || v.pending_decision.is_some());
        if let Some(rem) = chess.deadline.filter(|_| our_turn).map(|d| (d - now).max(0.0)) {
            lines.push((usize::MAX, format!("♟ {}", fmt(rem)), rem <= 30.0));
        }
    }

    if lines.is_empty() {
        for e in &existing {
            commands.entity(e).despawn();
        }
        return;
    }
    // The marker set only changes on server generation / seat-count changes,
    // so a mismatch (or first spawn) rebuilds and everything else updates
    // text in place.
    let markers_match = text_q.iter().count() == lines.len()
        && lines
            .iter()
            .all(|(m, _, _)| text_q.iter().any(|(_, _, t)| t.0 == *m));
    if markers_match && !existing.is_empty() {
        for (mut text, mut color, marker) in &mut text_q {
            if let Some((_, label, low)) = lines.iter().find(|(m, _, _)| *m == marker.0) {
                if text.0 != *label {
                    text.0 = label.clone();
                }
                color.0 = if *low {
                    crate::theme::ACCENT_ORANGE
                } else {
                    crate::theme::TEXT_PRIMARY
                };
            }
        }
        return;
    }
    for e in &existing {
        commands.entity(e).despawn();
    }
    let Some(fonts) = fonts else { return };
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                justify_content: JustifyContent::Center,
                column_gap: Val::Px(6.0),
                ..default()
            },
            ChessClockChip,
            crate::systems::top_banners::TopBanner { rank: crate::systems::top_banners::Rank::Clock, rest: 52.0 },
            crate::systems::game_ui::InGameRoot,
            Pickable::IGNORE,
            GlobalZIndex(crate::theme::layer::BANNER_URGENT),
        ))
        .with_children(|col| {
            for (marker, label, low) in lines {
                col.spawn((
                    Text::new(label),
                    ChessClockChipText(marker),
                    fonts.tf(15.0),
                    TextColor(if low {
                        crate::theme::ACCENT_ORANGE
                    } else {
                        crate::theme::TEXT_PRIMARY
                    }),
                    BackgroundColor(crate::theme::hud_bg()),
                    Node {
                        padding: UiRect::axes(Val::Px(10.0), Val::Px(4.0)),
                        border_radius: BorderRadius::all(Val::Px(6.0)),
                        ..default()
                    },
                    Pickable::IGNORE,
                ));
            }
        });
}

/// The card id a cast action targets, for tracking whether a pending cast
/// is still castable.
pub fn cast_action_card_id(action: &GameAction) -> crabomination::card::CardId {
    match action {
        GameAction::CastSpell { card_id, .. }
        | GameAction::CastSpellBack { card_id, .. }
        | GameAction::CastSpellDelve { card_id, .. }
        | GameAction::CastSpellAlternative { card_id, .. }
        | GameAction::CastSpellGrantedAlternative { card_id, .. }
        | GameAction::CastFromCommandZone { card_id, .. }
        | GameAction::CastFlashback { card_id, .. }
        | GameAction::CastMayhem { card_id, .. }
        | GameAction::CastHarmonize { card_id, .. }
        | GameAction::CastDisturb { card_id, .. }
        | GameAction::CastRetrace { card_id, .. }
        | GameAction::CastEscape { card_id, .. } => *card_id,
        // The pending-cast tracker keys off the prepared creature — it's
        // the persistent object the re-armed cast references.
        GameAction::CastPrepareSpell { creature_id, .. } => *creature_id,
        // The alternative cast shapes reached from the hand play-option
        // menu pay mana through the same forced-only path.
        GameAction::CastBestow { card_id, .. }
        | GameAction::CastAdventure { card_id, .. }
        | GameAction::CastAdventureCreature { card_id, .. }
        | GameAction::CastSpellBuyback { card_id, .. }
        | GameAction::CastSpellBargain { card_id, .. }
        | GameAction::CastPrototype { card_id, .. }
        | GameAction::CastPlotted { card_id, .. }
        | GameAction::CastSpellKicked { card_id, .. }
        | GameAction::CastSpellKickers { card_id, .. }
        | GameAction::CastGift { card_id, .. }
        | GameAction::CastOmen { card_id, .. }
        | GameAction::CastSplitRight { card_id, .. }
        | GameAction::CastSplitFused { card_id, .. }
        | GameAction::CastSpellSpree { card_id, .. }
        | GameAction::CastSpellConvoke { card_id, .. }
        | GameAction::CastSpellWaterbend { card_id, .. }
        | GameAction::CastSpellSpliced { card_id, .. }
        | GameAction::CastRoomDoor { card_id, .. } => *card_id,
        // Activations pay mana too, and their source is the permanent on
        // the battlefield rather than a card in hand.
        GameAction::ActivateAbility { card_id, .. }
        | GameAction::ActivateLoyaltyAbility { card_id, .. }
        | GameAction::ActivateAbilityWaterbend { card_id, .. }
        | GameAction::UnlockRoomDoor { card_id, .. }
        | GameAction::TurnFaceUp { card_id }
        | GameAction::TurnFaceUpForX { card_id, .. } => *card_id,
        GameAction::Equip { equipment, .. } => *equipment,
        GameAction::Reconfigure { equipment, .. } => *equipment,
        // Anything else never arms a pending cast; return a sentinel that
        // won't match any real card so the pending cast clears.
        _ => crabomination::card::CardId(u32::MAX),
    }
}

/// What [`poll_net`] writes to.
#[cfg(test)]
pub(crate) fn init_poll_resources(world: &mut World) {
    world.init_resource::<CurrentView>();
    world.init_resource::<OurSeat>();
    world.init_resource::<LatestServerEvents>();
    world.init_resource::<MatchEnded>();
    world.init_resource::<PendingManaCast>();
    world.init_resource::<LobbyState>();
    world.init_resource::<ResumeInfo>();
    world.init_resource::<ServerLink>();
    world.init_resource::<RopeClock>();
    world.init_resource::<ChessClock>();
    world.init_resource::<ChatInbox>();
    world.init_resource::<crate::systems::pointing::Pointed>();
    world.init_resource::<crate::systems::watching::Showing>();
    world.init_resource::<crate::systems::takeback::Takeback>();
    world.init_resource::<crate::systems::hint_button::SuggestedMove>();
    world.init_resource::<crate::systems::compare::Moves>();
    world.init_resource::<crate::systems::why::BotMoves>();
    world.init_resource::<crate::systems::why::Why>();
    world.init_resource::<crate::systems::loops::Loops>();
    world.init_resource::<crate::replay::seen::Seen>();
    world.init_resource::<Time>();
    world.init_resource::<crate::game::BlockingState>();
    world.init_resource::<crate::game::GameLog>();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crabomination::card::CardId;

    /// A world `poll_net` can run in, reading `rx`.
    fn poll_world(rx: mpsc::Receiver<ServerMsg>) -> World {
        let mut world = World::new();
        world.insert_resource(NetInbox(Mutex::new(rx)));
        init_poll_resources(&mut world);
        world
    }

    /// The server's first list can go out before it knows our version, and
    /// then has no Sealed tables in it. A client told to join the only game
    /// took it for the answer, and stayed at an empty list.
    #[test]
    fn a_list_from_before_the_welcome_is_not_the_answer() {
        use bevy::ecs::system::RunSystemOnce;
        let list = || ServerMsg::LobbyList { lobbies: vec![] };
        let (tx, rx) = mpsc::channel();
        let mut world = poll_world(rx);
        for (msg, listed) in [(list(), false), (ServerMsg::Welcome { version: Version::OURS, compression: false, build: String::new() }, false), (list(), true)] {
            tx.send(msg).unwrap();
            world.run_system_once(poll_net).unwrap();
            assert_eq!(world.resource::<LobbyState>().listed, listed);
        }
    }

    /// The server names a card by number, which means nothing to a player.
    #[test]
    fn a_refusal_names_the_card() {
        let mut g = crabomination::game::two_player_game();
        let bear = g.add_card_to_battlefield(1, crabomination::catalog::grizzly_bears());
        let cv = crabomination::server::view::project(&g, 0);
        assert_eq!(name_cards(&format!("{bear:?} is tapped"), &cv), "Grizzly Bears is tapped");
        assert_eq!(name_cards("CardId(9999) can't block CardId(9998)", &cv), "That card can't block that card");
        assert_eq!(name_cards("You don't have priority", &cv), "You don't have priority");
    }

    /// The client against a real server on real sockets: dropped connections,
    /// and what becomes of the seat.
    #[cfg(not(target_arch = "wasm32"))]
    mod reconnect {
        use super::*;
        use crate::menu::{AppState, MenuStatus};
        use bevy::ecs::system::RunSystemOnce;
        use crabomination::net::LobbyFormat;
        use crabomination::server::host::{HostOptions, LobbyHost};

        fn host_in(save_dir: Option<std::path::PathBuf>) -> LobbyHost {
            LobbyHost::start(HostOptions { port: 0, name: "test".into(), save_dir, announce: false }).unwrap()
        }

        fn host() -> LobbyHost {
            host_in(None)
        }

        /// Run the frames of `world` until `done` says so.
        fn until<T>(world: &mut World, mut done: impl FnMut(&mut World) -> Option<T>) -> T {
            let deadline = Instant::now() + Duration::from_secs(20);
            loop {
                assert!(Instant::now() < deadline, "in time");
                world.run_system_once(poll_net).unwrap();
                if world.resource::<ResumeInfo>().down.is_some() {
                    maybe_reconnect(world);
                }
                world.run_system_once(leave_a_lost_match).unwrap();
                if let Some(t) = done(world) {
                    return t;
                }
                std::thread::sleep(Duration::from_millis(5));
            }
        }

        fn connect(addr: &str) -> World {
            let mut world = poll_world(mpsc::channel().1);
            world.init_resource::<MenuStatus>();
            world.init_resource::<NextState<AppState>>();
            let dial = Dial::start(addr);
            loop {
                if let Some(connected) = dial.poll(&mut world) {
                    connected.unwrap();
                    break;
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            world.resource_mut::<ResumeInfo>().server_addr = Some(addr.into());
            world
        }

        /// Two players in a Modern match on `host`.
        fn duel(host: &LobbyHost) -> [World; 2] {
            let addr = host.local_addr().to_string();
            let (mut a, mut b) = (connect(&addr), connect(&addr));
            let send = |w: &World, msg| w.resource::<NetOutbox>().submit_msg(msg);
            send(&a, ClientMsg::CreateLobby {
                name: "duel".into(),
                format: LobbyFormat::Constructed,
                settings: TableSettings { private: true, ..Default::default() },
            });
            let joined = |w: &World| w.resource::<LobbyState>().joined.clone();
            let code = until(&mut a, |w| joined(w).map(|(l, _)| l.code));
            send(&b, ClientMsg::JoinByCode { code });
            until(&mut b, |w| joined(w).map(drop));
            until(&mut a, |w| joined(w).filter(|(l, _)| l.players == 2).map(drop));
            send(&a, ClientMsg::StartLobby);
            for w in [&mut a, &mut b] {
                until(w, |w| {
                    let ready = w.resource::<CurrentView>().0.is_some() && w.resource::<ResumeInfo>().token.is_some();
                    ready.then_some(())
                });
                assert_eq!(w.resource::<ServerLink>().version, Some(Version::OURS));
                assert!(!w.resource::<ServerLink>().cheats_allowed());
                assert!(crate::storage::load(RESUME_STORAGE_KEY).is_some(), "a crash can rejoin");
            }
            [a, b]
        }

        fn pull_the_cable(world: &World) {
            world.resource::<NetConnection>().0.as_ref().unwrap().shutdown(std::net::Shutdown::Both).unwrap();
        }

        /// Where the player was sent, and what the menu says.
        fn sent_to_menu(world: &mut World) -> Option<String> {
            matches!(world.resource::<NextState<AppState>>(), NextState::Pending(AppState::Menu))
                .then(|| world.resource::<MenuStatus>().0.clone())
        }

        /// A connection that drops comes back to its seat by itself; a seat
        /// the server no longer knows sends the player to the menu, which
        /// says why (it used to say "reconnecting" for good).
        #[test]
        fn a_dropped_seat_is_reclaimed_and_a_refused_one_ends_the_wait() {
            let host = host();
            let [mut a, mut b] = duel(&host);
            pull_the_cable(&a);
            until(&mut a, |w| w.resource::<ResumeInfo>().down.is_some().then_some(()));
            a.resource_mut::<CurrentView>().0 = None;
            // A take-back request the server declined over the drop.
            a.resource_mut::<crate::systems::takeback::Takeback>().asked = Some(crate::systems::takeback::Asked {
                by: 0,
                label: "Forest".into(),
                saw: vec![],
                waiting: vec![1],
                deadline: 0.0,
                answered: false,
                repeat: None,
            });
            until(&mut a, |w| w.resource::<ResumeInfo>().down.is_none().then_some(()));
            assert!(a.resource::<crate::systems::takeback::Takeback>().asked.is_none());
            until(&mut a, |w| w.resource::<CurrentView>().0.is_some().then_some(()));
            assert!(sent_to_menu(&mut a).is_none());
            assert!(!a.resource::<ServerLink>().lost);

            b.resource_mut::<ResumeInfo>().token = Some("0".repeat(32));
            pull_the_cable(&b);
            let why = until(&mut b, sent_to_menu);
            assert_eq!(why, "Can't rejoin: that match is over.");
            assert!(crate::storage::load(RESUME_STORAGE_KEY).is_none(), "nothing left to rejoin");
        }

        /// A server that stays away ends the wait too, but the menu can still
        /// try again; leaving a match that is up forgets it.
        #[test]
        fn giving_up_on_a_server_keeps_the_way_back() {
            let host = host();
            let [mut a, mut b] = duel(&host);
            drop(host);
            // Nobody there: the attempts fail.
            a.resource_mut::<ResumeInfo>().server_addr = Some("127.0.0.1:1".into());
            pull_the_cable(&a);
            until(&mut a, |w| w.resource::<ResumeInfo>().down.is_some().then_some(()));
            assert!(sent_to_menu(&mut a).is_none(), "not at the first failure");
            let long_ago = Instant::now().checked_sub(RECONNECT_FOR + Duration::from_secs(1)).unwrap();
            a.resource_mut::<ResumeInfo>().down.as_mut().unwrap().since = long_ago;
            let why = until(&mut a, sent_to_menu);
            assert!(why.contains("Rejoin Last Match"), "{why}");
            a.run_system_once(teardown_net_session).unwrap();
            assert!(crate::storage::load(RESUME_STORAGE_KEY).is_some());

            until(&mut b, |_| Some(()));
            b.run_system_once(teardown_net_session).unwrap();
            assert!(crate::storage::load(RESUME_STORAGE_KEY).is_none());
        }

        /// "Rejoin Last Match" hosts again only for a match this client's own
        /// server left behind.
        #[test]
        fn a_hosted_match_is_there_to_pick_up() {
            let dir = std::env::temp_dir().join(format!("crab-hosted-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            assert!(!crabomination::server::lobby::left_a_game(&dir));
            let host = host_in(Some(dir.clone()));
            let [mut a, _b] = duel(&host);
            // Written once the seats are set up, just after the first views.
            until(&mut a, |_| crabomination::server::lobby::left_a_game(&dir).then_some(()));
            let _ = std::fs::remove_dir_all(&dir);
        }

        /// Without a seat to come back to, a match on a server ends with the
        /// connection. The board used to stand still.
        #[test]
        fn a_spectator_whose_server_goes_is_told() {
            let host = host();
            let mut world = connect(&host.local_addr().to_string());
            until(&mut world, |w| w.resource::<ServerLink>().version);
            pull_the_cable(&world);
            let why = until(&mut world, sent_to_menu);
            assert!(why.starts_with("Lost the connection to 127.0.0.1"), "{why}");
        }

        /// A server from before the handshake, or a full one, hangs up without
        /// saying who it is.
        #[test]
        fn a_server_that_hangs_up_unannounced_may_be_old_or_full() {
            let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            let mut world = connect(&server.local_addr().unwrap().to_string());
            drop(server.accept().unwrap());
            let why = until(&mut world, sent_to_menu);
            assert!(why.contains("full, or running an older version"), "{why}");
        }
    }

    /// A take-back request and a hint still open when the link dropped are
    /// gone once the server seats this client again; a request the table is
    /// still deciding comes right behind, and stands.
    #[test]
    fn a_reconnect_drops_the_request_and_hint_it_missed_the_answer_to() {
        use bevy::ecs::system::RunSystemOnce;
        use crate::systems::hint_button::SuggestedMove;
        use crate::systems::takeback::{Asked, Takeback};
        let open = Asked { by: 1, label: "cast Opt".into(), saw: vec![], waiting: vec![0], deadline: 60.0, answered: false, repeat: None };
        let asked_again = ServerMsg::UndoRequested {
            by: 1,
            label: "cast Opt".into(),
            saw: vec![],
            seconds: 20,
            waiting: vec![0],
        };
        for (resent, want) in [(None, false), (Some(asked_again), true)] {
            let (tx, rx) = mpsc::channel();
            tx.send(ServerMsg::YourSeat(0)).unwrap();
            if let Some(msg) = resent {
                tx.send(msg).unwrap();
            }
            let mut world = poll_world(rx);
            world.resource_mut::<Takeback>().asked = Some(open.clone());
            world.resource_mut::<SuggestedMove>().waiting = true;
            world.run_system_once(poll_net).unwrap();
            assert_eq!(world.resource::<Takeback>().asked.is_some(), want);
            assert!(!world.resource::<SuggestedMove>().waiting);
        }
    }

    /// A cast suspended to tap mana by hand sends a view and no new rope
    /// (the server's still runs): the countdown stands while the match waits
    /// on this seat, and goes when it moves on.
    #[test]
    fn a_view_that_still_waits_on_us_keeps_the_rope() {
        use bevy::ecs::system::RunSystemOnce;
        let state = crabomination::demo::build_demo_state_seeded(7);
        let mut cv = crabomination::server::view::project(&state, 0);
        for (priority, kept) in [(0, true), (1, false)] {
            cv.priority = priority;
            let (tx, rx) = mpsc::channel();
            tx.send(ServerMsg::Rope { seconds: 30 }).unwrap();
            tx.send(ServerMsg::View(Box::new(cv.clone()))).unwrap();
            let mut world = poll_world(rx);
            world.run_system_once(poll_net).unwrap();
            assert_eq!(world.resource::<RopeClock>().deadline.is_some(), kept, "priority {priority}");
        }
    }

    /// Every clock stands once the game is over.
    #[test]
    fn the_chess_clock_stops_with_the_game() {
        let mut chess = ChessClock { deadline: Some(70.0), seats: vec![Some(60.0), Some(45.0)], running: Some(0), armed_at: 10.0 };
        chess.stop(15.0);
        assert_eq!((chess.seats, chess.running, chess.deadline), (vec![Some(55.0), Some(45.0)], None, None));
    }

    /// The turns of the `TurnStarted` events this frame polled.
    fn polled_turns(world: &World) -> Vec<u32> {
        world
            .resource::<LatestServerEvents>()
            .0
            .iter()
            .filter_map(|e| match e {
                crabomination::net::GameEventWire::TurnStarted { turn, .. } => Some(*turn),
                _ => None,
            })
            .collect()
    }

    /// An undo point's mark behind events waits for the next frame, and
    /// what follows it with it: it is applied before the events after it are
    /// folded into the log and stats, never after the ones before it.
    #[test]
    fn a_mark_behind_events_waits_for_the_next_frame() {
        use bevy::ecs::system::RunSystemOnce;
        use crabomination::net::GameEventWire;
        use crate::systems::takeback::{Heard, Takeback};
        let state = crabomination::demo::build_demo_state_seeded(7);
        let update = |turn| ServerMsg::Update {
            events: vec![GameEventWire::TurnStarted { player: 0, turn }],
            view: Box::new(crabomination::server::view::project(&state, 0)),
        };
        let (tx, rx) = mpsc::channel();
        for msg in [update(3), ServerMsg::UndoMark { id: 7 }, update(4)] {
            tx.send(msg).unwrap();
        }
        let mut world = poll_world(rx);
        world.run_system_once(poll_net).unwrap();
        assert_eq!(polled_turns(&world), [3]);
        assert!(world.resource::<Takeback>().heard.is_empty(), "the mark waits");
        world.run_system_once(poll_net).unwrap();
        assert_eq!(world.resource::<Takeback>().heard, [Heard::Mark(7)]);
        assert_eq!(polled_turns(&world), [4], "and the update behind it with it");
    }

    /// Every `Update` drained in one frame reaches the event buffer. Bots
    /// act back-to-back and the server sends one `Update` per action, so a
    /// pod frame routinely drains several; the buffer was assigned per
    /// message, and the game log showed only the frame's last action.
    #[test]
    fn a_frame_keeps_the_events_of_every_update_it_drains() {
        use bevy::ecs::system::RunSystemOnce;
        use crabomination::net::GameEventWire;
        let state = crabomination::demo::build_demo_state_seeded(7);
        let (tx, rx) = mpsc::channel();
        for turn in [3, 4] {
            tx.send(ServerMsg::Update {
                events: vec![GameEventWire::TurnStarted { player: 0, turn }],
                view: Box::new(crabomination::server::view::project(&state, 0)),
            })
            .unwrap();
        }
        let mut world = poll_world(rx);
        world.run_system_once(poll_net).unwrap();
        assert_eq!(polled_turns(&world), [3, 4], "both updates' events, in order");
        // The next frame starts from an empty buffer.
        world.run_system_once(poll_net).unwrap();
        assert!(world.resource::<LatestServerEvents>().0.is_empty());
    }

    /// One payment, one use. The source of an ability is still there after it
    /// is used, and it was sent again when its cost left the pool.
    #[test]
    fn a_held_ability_is_sent_once_for_each_source_tapped() {
        use bevy::ecs::system::RunSystemOnce;
        let mut g = crabomination::game::two_player_game();
        let id = g.add_card_to_battlefield(0, crabomination::catalog::grizzly_bears());
        let (tx, rx) = mpsc::channel();
        let mut world = World::new();
        world.init_resource::<bevy::input::ButtonInput<bevy::input::keyboard::KeyCode>>();
        world.insert_resource(NetOutbox::new(tx));
        world.insert_resource(PendingManaCast(Some(PendingCast {
            action: GameAction::ActivateAbility {
                card_id: id,
                ability_index: 0,
                target: None,
                additional_targets: vec![],
                x_value: None,
                mode: None,
            },
            last_pool_total: 0,
            asked: false,
            hint: "Tap mana to pay {2}".into(),
            armed_turn: g.turn_number,
            armed_step: g.step,
        })));
        // How many times it is sent once the pool holds `mana`.
        let mut sent = |world: &mut World, mana: u32| {
            g.players[0].mana_pool = Default::default();
            g.players[0].mana_pool.add_colorless(mana);
            world.insert_resource(CurrentView(Some(crabomination::server::view::project(&g, 0))));
            world.run_system_once(drive_pending_mana_cast).unwrap();
            world.run_system_once(drive_pending_mana_cast).unwrap();
            rx.try_iter().count()
        };
        let refuse = |world: &mut World| world.resource_mut::<PendingManaCast>().0.as_mut().unwrap().asked = false;
        assert_eq!(sent(&mut world, 1), 1);
        refuse(&mut world);
        assert_eq!(sent(&mut world, 0), 0, "the tap was taken back");
        assert_eq!(sent(&mut world, 1), 1);
        assert_eq!(sent(&mut world, 2), 0, "one answer at a time");
        refuse(&mut world);
        assert_eq!(sent(&mut world, 2), 1, "the mana that came meanwhile counts");
        assert_eq!(sent(&mut world, 0), 0, "paid");
        assert!(world.resource::<PendingManaCast>().0.is_none());

        // An ability that makes as much mana as it cost says so itself.
        let mut held = PendingCast {
            action: GameAction::ActivateAbility {
                card_id: id,
                ability_index: 0,
                target: None,
                additional_targets: vec![],
                x_value: None,
                mode: None,
            },
            last_pool_total: 1,
            asked: true,
            hint: String::new(),
            armed_turn: 1,
            armed_step: g.step,
        };
        let used = [GameEventWire::AbilityActivated { source: id, exhaust: false, adapt: false, tap_cost: true }];
        assert!(held.went_through(&used));
        held.asked = false;
        assert!(!held.went_through(&used), "an earlier use, not this one");
    }

    /// A land tapped while the held spell is with the server is the last thing
    /// sent, and the spell's bounce was taken for the land's: the spell was
    /// dropped for a second tap of it.
    #[test]
    fn a_bounce_is_about_the_held_spell_not_a_tap_since() {
        use bevy::ecs::system::RunSystemOnce;
        let mut g = crabomination::game::two_player_game();
        let spell = g.add_card_to_hand(0, crabomination::catalog::grizzly_bears());
        let land = g.add_card_to_battlefield(0, crabomination::catalog::forest());
        let (tx, rx) = mpsc::channel();
        tx.send(ServerMsg::ActionError(format!("{MANUAL_TAP_MARKER} {{1}}{{G}}"))).unwrap();
        let mut world = poll_world(rx);
        world.insert_resource(CurrentView(Some(crabomination::server::view::project(&g, 0))));
        let (tx, _sent) = mpsc::channel();
        let outbox = NetOutbox::new(tx);
        let cast =
            GameAction::CastSpell { card_id: spell, target: None, additional_targets: vec![], mode: None, x_value: None };
        outbox.submit_auto(cast.clone());
        outbox.submit(GameAction::ActivateAbility {
            card_id: land,
            ability_index: 0,
            target: None,
            additional_targets: vec![],
            x_value: None,
            mode: None,
        });
        world.insert_resource(outbox);
        world.insert_resource(PendingManaCast(Some(PendingCast {
            action: cast,
            last_pool_total: 1,
            asked: true,
            hint: String::new(),
            armed_turn: g.turn_number,
            armed_step: g.step,
        })));
        world.run_system_once(poll_net).unwrap();
        let held = world.resource::<PendingManaCast>().0.as_ref().expect("still held");
        assert_eq!((cast_action_card_id(&held.action), held.asked), (spell, false));
        assert!(held.hint.contains("{1}{G}"));
    }

    #[test]
    fn actions_that_pay_mana_are_held_for_manual_tapping() {
        // Regression: this was an allowlist of cast variants, so an
        // activated ability with a mana cost (Fields of Strife's
        // "{2}{R}{W}, {T}: Surveil 1") bounced with `ManualTapRequired`
        // and was dropped — the ability could not be used at all.
        let id = CardId(4);
        let activate = GameAction::ActivateAbility {
            card_id: id,
            ability_index: 2,
            target: None,
            additional_targets: vec![],
            x_value: None,
            mode: None,
        };
        assert!(is_cast_action(&activate), "an activation can need manual mana");
        assert_eq!(
            cast_action_card_id(&activate),
            id,
            "the held action must name its source so the driver can find it",
        );
        assert!(is_cast_action(&GameAction::CastSpell {
            card_id: id,
            target: None,
            additional_targets: vec![],
            mode: None,
            x_value: None,
        }));
        // Actions that provably never pay mana stay out of the way.
        assert!(!is_cast_action(&GameAction::PassPriority));
        assert!(!is_cast_action(&GameAction::DeclareBlockers(vec![])));
        assert_eq!(
            cast_action_card_id(&GameAction::PassPriority),
            CardId(u32::MAX),
            "a non-paying action must not match a real card",
        );
    }

    /// Regression: a multi-target spell (Knockout Maneuver) collects slot 1
    /// through a `ChooseTarget` decision the engine answers by replaying the
    /// cast *server-side*. The client's held action never saw that replay, so
    /// a `ManualTapRequired` bounce re-armed the original one-target cast and
    /// every land tap re-posed the "choose an additional target" prompt.
    #[test]
    fn extra_cast_target_is_folded_into_the_held_cast() {
        use crabomination::game::Target;
        let (tx, _rx) = mpsc::channel();
        let outbox = NetOutbox::new(tx);
        let card = CardId(7);
        outbox.submit(GameAction::CastSpell {
            card_id: card,
            target: Some(Target::Permanent(CardId(1))),
            additional_targets: vec![],
            mode: None,
            x_value: None,
        });
        outbox.patch_last_cast_extra_target(card, Target::Permanent(CardId(2)));
        // A pick for some *other* card must not land on this cast.
        outbox.patch_last_cast_extra_target(CardId(99), Target::Player(1));

        let Some(GameAction::CastSpell { target, additional_targets, .. }) = outbox.last_cast()
        else {
            panic!("the cast should still be held")
        };
        assert_eq!(target, Some(Target::Permanent(CardId(1))));
        assert_eq!(
            additional_targets,
            vec![Target::Permanent(CardId(2))],
            "the re-submitted cast carries slot 1, so the prompt isn't re-posed",
        );
    }

    /// Regression: Sundering Archaic's `{2}: put target card in a graveyard
    /// on the bottom of its owner's library`. The cursor can't click a
    /// graveyard, so the client activates with no target and the engine
    /// gathers the pick through a modal, then replays the activation itself.
    /// The held copy stayed targetless, so each mana tap re-posed the picker
    /// — the UI flip-flopped between choosing a card and tapping mana.
    #[test]
    fn an_offboard_slot0_pick_is_folded_into_the_held_activation() {
        use crabomination::game::Target;
        let (tx, _rx) = mpsc::channel();
        let outbox = NetOutbox::new(tx);
        let src = CardId(3);
        outbox.submit(GameAction::ActivateAbility {
            card_id: src,
            ability_index: 0,
            target: None,
            additional_targets: vec![],
            x_value: None,
            mode: None,
        });
        // A pick for some other source must not land on this activation.
        outbox.patch_last_cast_target(CardId(99), Target::Permanent(CardId(50)));
        outbox.patch_last_cast_target(src, Target::Permanent(CardId(8)));
        // An already-targeted action is left alone (no clobbering on retry).
        outbox.patch_last_cast_target(src, Target::Permanent(CardId(9)));

        let Some(GameAction::ActivateAbility { target, .. }) = outbox.last_cast() else {
            panic!("the activation should still be held")
        };
        assert_eq!(
            target,
            Some(Target::Permanent(CardId(8))),
            "the re-submitted activation carries the graveyard pick",
        );
    }

    /// Regression: the manual-tap banner counted down against the *card's*
    /// printed cost, so an activated ability read as its body's cost —
    /// Sundering Archaic's `{2}` ability still demanded `{4}` after the two
    /// lands that paid for it, and the ability fired anyway. The engine's
    /// `ManualTapRequired` message carries the cost it is actually waiting
    /// on; read the readout off that.
    #[test]
    fn the_manual_tap_banner_counts_down_the_cost_the_engine_asked_for() {
        use crabomination::mana::{Color, ManaPool};
        let hint = "Tap mana to pay {2} — you have more than one way to pay, \
                    so choose your sources";
        assert_eq!(hint_cost_str(hint), Some("{2}"));

        let mut pool = ManaPool::default();
        assert_eq!(remaining_cost_label("{2}", &pool).as_deref(), Some("{2}"));
        pool.add_colorless(1);
        assert_eq!(remaining_cost_label("{2}", &pool).as_deref(), Some("{1}"));
        pool.add_colorless(1);
        assert_eq!(
            remaining_cost_label("{2}", &pool),
            None,
            "two floating mana covers {{2}} — the banner stops asking",
        );

        // Colored pips are tracked per colour, and the generic remainder eats
        // whatever colour is left over.
        let mut pool = ManaPool::default();
        pool.add(Color::Blue, 1);
        assert_eq!(remaining_cost_label("{1}{U}{U}", &pool).as_deref(), Some("{1}{U}"));
        pool.add(Color::Blue, 2);
        assert_eq!(remaining_cost_label("{1}{U}{U}", &pool), None);
    }
}
