//! Wire protocol for client↔server communication.
//!
//! The server holds the authoritative [`crate::game::GameState`]; clients
//! interact via [`ClientMsg`] and receive [`ServerMsg`]. Each client sees a
//! per-seat [`ClientView`] projection that hides opponent hand contents,
//! library order, and other hidden information.
//!
//! [`DecisionWire`] and [`GameEventWire`] mirror the engine's `Decision` and
//! `GameEvent` types with owned strings in place of the engine's
//! `&'static str` card names, so the wire format round-trips through serde.
//!
//! Fields added after a type first shipped carry `#[serde(default)]` (or a
//! named default fn) so older peers and snapshots still deserialize; a field
//! doc only mentions its default when it isn't the type's `Default`.

use serde::{Deserialize, Serialize};

use crate::card::{CardId, CardType, CounterType, CreatureType, Keyword};
use crate::decision::Decision;
use crate::format::{CardPool, CommanderKind};
use crate::game::types::PlanarFace;
use crate::game::{GameAction, GameEvent, Target, TurnStep};
use crate::house::HouseRules;
use crate::look::Look;
use crate::mana::{Color, ManaCost, ManaPool};
use crate::series::Standing;
use crate::variant::{Difficulty, Variant};

/// Sentinel `your_seat` for a read-only spectator. Real seats are
/// `0..players.len()`, so it never collides; the client keys "am I
/// spectating?" off it, and [`crate::server::view::project_spectator`] hides
/// every hand since no owner seat can equal it.
pub const SPECTATOR_SEAT: usize = usize::MAX;

// ── Versions ─────────────────────────────────────────────────────────────────

/// The protocol this build speaks, announced by both sides as a connection
/// opens ([`ClientMsg::Hello`] / [`ServerMsg::Welcome`]). `0` is a build from
/// before the handshake, which announces nothing.
///
/// Bump it for a change an older peer must be told about. A new message sent
/// to an older peer is dropped by the transport ([`ServerMsg::since`]), and a
/// new field with a serde default needs no bump.
///
/// 2: [`ClientMsg::RemoveFromLobby`] and [`ClientMsg::PlayAgain`], your own
/// deck in a Modern lobby, and the seats and the timer of [`TableSettings`].
/// Older peers play on without them.
///
/// 3: matches of best of three ([`TableSettings::best_of_three`]), with
/// [`ClientMsg::NextGame`] and [`ClientMsg::Sideboard`]. An older client plays
/// the first game of one, but can't say it is ready for the next unless it
/// hosts the table.
///
/// 4: a bot in the seat of a player who dropped ([`ServerMsg::Absent`],
/// [`ClientMsg::VoteForBot`]). An older client hears of it in the log, and has
/// no say.
///
/// 5: tables that draft their decks ([`TableSettings::draft`]), with
/// [`ServerMsg::Draft`], [`ServerMsg::SeatToken`], [`ClientMsg::DraftPick`]
/// and [`ClientMsg::NewDraft`]. An older client can't sit in on a draft.
///
/// 6: Sealed tables ([`LobbyFormat::Sealed`]). An older client isn't shown
/// them ([`ServerMsg::cut_for`]), and can't join one.
///
/// 7: a time limit for building the decks ([`TableSettings::build_minutes`]),
/// with [`ClientMsg::DeckSoFar`]. An older client is told in words, and when
/// time is up its player gets a bot's deck unless the table has one from them.
/// The first servers of it forgot such a deck once its player was gone.
///
/// 8: tables without Universes Beyond ([`TableSettings::no_universes_beyond`]).
/// An older client isn't told that this is why its player's deck won't do.
///
/// 9: the brackets of Commander decks ([`LobbyInfo::brackets`]), tables for up
/// to one ([`TableSettings::max_bracket`]), and each deck's chance to win
/// ([`ClientMsg::WinOdds`]). An older client shows none of it, and isn't told
/// that this is why its player's deck won't do.
///
/// 10: the cards a table's decks of sixty may have ([`TableSettings::cards`]).
/// An older client takes every such table for a Modern one, and isn't told
/// that this is why its player's deck won't do. Planechase, Archenemy and
/// Emperor ([`TableSettings::variant`]), and cubes of the players' own
/// ([`ClientMsg::SetCube`]): an older client plays with them, but shows neither
/// planes nor schemes.
///
/// 11: the players' portraits, playmats and card backs
/// ([`ClientMsg::SetLook`]). An older client shows the usual ones.
///
/// 12: each side says which version of the game it is ([`ClientMsg::Hello`]).
/// Pointing at a card ([`ClientMsg::Point`]), deals ([`ClientMsg::OfferDeal`]),
/// who is watching, and what they say ([`ServerMsg::Watchers`]), a bot for
/// someone who has stopped playing ([`Absence::Idle`]), inviting someone who is
/// on the server ([`ClientMsg::Invite`]), and Two-Headed Giant
/// ([`TableSettings::since`]). An older client reads what a watcher says as a
/// notice, isn't offered a deal or shown one, and sees no table of the variant.
///
/// 13: five and six seats at a Commander table ([`TableSettings::seats`]). A
/// game can be put aside and taken up another day ([`ClientMsg::PutAside`],
/// [`ServerMsg::PutAside`], [`ClientMsg::TakeUp`]), and so can a table where
/// something goes on: not while someone at the
/// table has an older client, which couldn't agree to it. Likewise for a game
/// that moves to another player's computer when its host leaves ([`HandOver`]).
///
/// 14: the challenge decks ([`Variant::challenge`], [`TableSettings::difficulty`]).
pub const PROTOCOL: u32 = 14;

/// The oldest protocol this build can still play with. Raise it to
/// [`PROTOCOL`] when a change makes older peers misread the game.
pub const OLDEST_PROTOCOL: u32 = 0;

/// One side's version announcement.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Version {
    pub protocol: u32,
    /// The oldest protocol the sender can play with.
    pub oldest: u32,
}

impl Version {
    /// This build's.
    pub const OURS: Version = Version { protocol: PROTOCOL, oldest: OLDEST_PROTOCOL };

    /// Whether `self` and `peer` can play together, or which side has to
    /// update.
    pub fn check(self, peer: Version) -> Result<(), VersionMismatch> {
        if peer.protocol < self.oldest {
            Err(VersionMismatch::PeerTooOld)
        } else if self.protocol < peer.oldest {
            Err(VersionMismatch::WeAreTooOld)
        } else {
            Ok(())
        }
    }
}

/// Why two builds can't play together ([`Version::check`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VersionMismatch {
    PeerTooOld,
    WeAreTooOld,
}

// ── Client → server ──────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ClientMsg {
    /// The first message on a connection: the client's version, and whether
    /// it can read a compressed stream. Answered by the transport itself
    /// with [`ServerMsg::Welcome`] (`server::wire`); it never reaches a lobby
    /// or a match. A build from before the handshake doesn't send it.
    Hello {
        version: Version,
        #[serde(default)]
        compression: bool,
        /// The sender's [`crate::VERSION`]; empty from before protocol 12.
        #[serde(default)]
        build: String,
    },
    /// The answer to [`ServerMsg::Ping`] `id`. Consumed by the transport.
    Pong { id: u64 },
    /// Sent once on connect to announce a display name. On a lobby server the
    /// server replies with a `LobbyList`; on the legacy auto-pairing path it
    /// is the cue to seat the connection.
    JoinMatch { name: String },
    /// Lobby: the sender's portrait, playmat and card backs, from now on. At a
    /// table the others see it at once ([`LobbyInfo::member_looks`]); a match
    /// has what they had as it began ([`PlayerView::look`]).
    SetLook { look: Look },
    /// Lobby: request the current list of open (not-yet-started) lobbies. The
    /// server replies with [`ServerMsg::LobbyList`].
    ListLobbies,
    /// Lobby: create a new lobby with this display name + gamemode and join it
    /// as host. The server replies with [`ServerMsg::LobbyJoined`].
    CreateLobby {
        name: String,
        format: LobbyFormat,
        #[serde(default)]
        settings: TableSettings,
    },
    /// Lobby: change the lobby's [`TableSettings`]. Host-only; everyone in
    /// the lobby gets the updated `LobbyJoined`.
    ConfigureLobby { settings: TableSettings },
    /// Lobby: join the open lobby with this id. Fills a seat; when the lobby
    /// reaches capacity the server starts the match for everyone in it.
    JoinLobby { lobby_id: u64 },
    /// Lobby: join the open lobby whose [`LobbyInfo::code`] this is. The only
    /// way into a private lobby.
    JoinByCode { code: String },
    /// Lobby: add a bot seat ([`BotKind::Standard`]) to the lobby you're in.
    /// The server runs it, or the host's client when the server runs no bots
    /// (`CRAB_SERVER_BOTS=0`). Never starts the match. Host-only.
    AddBotToLobby,
    /// Lobby: remove the most recently added bot seat from the lobby you're
    /// in. Host-only; no-op if there are no bot seats.
    RemoveBotFromLobby,
    /// Lobby: free seat `slot`: take the player, the bot or the hold
    /// ([`LobbyInfo::held_seats`]) in it off the table. Host-only, and not
    /// their own seat. `name` is the player the host means, since seats move
    /// up when someone leaves; `None` for a bot. A removed player is told by
    /// a `LobbyError` and is back among the open lobbies.
    RemoveFromLobby { slot: usize, name: Option<String> },
    /// Lobby: host requests to start now, filling every empty seat with a bot:
    /// the match, or first the draft at a table with one, or the packs in
    /// Sealed. Host-only.
    StartLobby,
    /// Lobby: leave the lobby you're currently in and return to browsing.
    LeaveLobby,
    /// Spectate: request the list of in-progress matches that can be watched.
    /// The server replies with [`ServerMsg::SpectatableList`].
    ListSpectatable,
    /// Spectate: attach to the running match with this id as a read-only
    /// spectator. The server routes this connection into the match (replaying
    /// a spectator-safe view) if the id is valid and the match still alive.
    SpectateMatch { match_id: u64 },
    /// Take the seat of a bot in the running match with this id
    /// ([`SpectatableInfo::open`]), and play on from where it has got to.
    /// Answered like the start of a match. Since protocol 13.
    TakeSeat { match_id: u64, seat: usize },
    /// Reconnect: a fresh connection re-claims a seat in a match it dropped
    /// out of, using the resume token the server issued at match start. The
    /// server routes this connection back into that match (replaying the
    /// current view) if the token is valid and the match still alive.
    Resume { token: String },
    /// Lobby: back to the table of a match that is over, with the resume
    /// token that match gave out ([`ServerMsg::Table`] says whether the
    /// server keeps it). The first player back sets it again as it was —
    /// code, rules, seats, decks, bots — with the other players' seats held
    /// for them ([`LobbyInfo::held_seats`]). Answered like `JoinLobby`.
    PlayAgain { token: String },
    /// A game action (including decision answers wrapped in `GameAction::SubmitDecision`).
    /// A human seat's deliberate action: the server keeps an undo point
    /// before it (`server::undo`).
    SubmitAction(GameAction),
    /// A game action the client made on the player's behalf — an auto-pass,
    /// an auto-answered prompt, a held cast re-submitted as mana arrives.
    /// Applied exactly like [`Self::SubmitAction`] but keeps no undo point:
    /// auto-pass alone would otherwise fill the history in a turn.
    SubmitAuto(GameAction),
    /// Take back: rewind the match to just before one of the sender's undo
    /// points ([`ServerMsg::UndoPoints`]) — `None` for the latest. Every
    /// seat's later actions go with it. Against bots it applies at once;
    /// with other people at the table it is a request
    /// ([`ServerMsg::UndoRequested`]) they must each allow.
    RequestUndo { to: Option<u64> },
    /// Answer the pending take-back request: allow it or decline it. From
    /// the seat that asked, a decline withdraws it.
    RespondUndo { accept: bool },
    /// The sender wants a bot to play for `seat`, whose player dropped or has
    /// stopped playing, or no longer does ([`ServerMsg::Absent`]).
    VoteForBot { seat: usize, yes: bool },
    /// The sender is at their computer: sent now and then while the game waits
    /// for them, if they so much as move the mouse. If a bot has their seat
    /// ([`Absence::Bot`]) it is theirs again.
    Here,
    /// Show everyone at the table this card or player
    /// ([`ServerMsg::Pointed`]).
    Point { at: Mark },
    /// Offer `to` a deal, in a game of three sides or more
    /// ([`ServerMsg::Deals`]). It takes the place of the sender's last offer,
    /// if nobody has answered that.
    OfferDeal { to: usize, deal: Deal },
    /// The answer to the offer `id`. From whoever made it, a no takes it back.
    AnswerDeal { id: u64, accept: bool },
    /// Whether the bots may offer this player deals. They do unless told not to.
    BotDeals { yes: bool },
    /// Mid-match, or at a table with a draft, decks to build, a match between two
    /// games or a tournament between two rounds: this player wants to put it aside
    /// and go on another day, or would rather not. It is put aside
    /// ([`ServerMsg::PutAside`]) once everyone who is there wants to; one who
    /// doesn't ends the matter.
    PutAside { yes: bool },
    /// Before a match: go on with a game that was put aside, in the seat that
    /// had `token` ([`ServerMsg::ResumeToken`]). If nobody has taken it up yet,
    /// it is now, and waits for the others.
    TakeUp { token: String },
    /// Mid-match: the answer to [`ServerMsg::HandOver`].
    HandOver { answer: HandOverAnswer },
    /// Lobby: tell whoever is on the server by this name, and at no table, that
    /// they are invited to the sender's ([`ServerMsg::Invited`],
    /// [`ServerMsg::Around`]).
    Invite { name: String },
    /// "What would the bot do?" — answered with [`ServerMsg::Hint`] while
    /// the sender is the one to act (`server::hint`).
    RequestHint,
    /// In-match chat: relayed to every seat and spectator as
    /// [`ServerMsg::Chat`] stamped with the sender's seat + display name.
    /// The server sanitizes (trims, strips control characters, clamps
    /// length) and drops empty results.
    Chat { text: String },
    /// Debug-console cheat: bypasses turn order / priority and mutates the
    /// authoritative state directly. Applied as the *sender's* seat — the
    /// server routes it to whichever seat owns the originating channel.
    /// Refused unless the table allows cheats: a local game does, a lobby
    /// match only when its host turned [`TableSettings::allow_cheats`] on.
    Debug(DebugAction),
    /// Lobby, Commander and Modern: play this decklist (any export shape
    /// [`crate::decklist::parse_decklist`] reads, in Commander with a
    /// commander section) in your seat instead of a stock deck. The server
    /// checks it against the format's rules and answers with a `LobbyError`
    /// naming the problems, or an updated `LobbyJoined` whose `member_decks`
    /// shows it. An empty list goes back to a stock deck. `name`: what the
    /// player calls it, which a Modern lobby shows them.
    SetLobbyDeck {
        decklist: String,
        #[serde(default)]
        name: String,
    },
    /// Lobby, Cube: play with this cube ([`crate::own_cube::OwnCube::read`]),
    /// or with the game's own again for an empty list. Host-only, and not once
    /// its cards are dealt.
    SetCube { name: String, list: String },
    /// Lobby: show the sender how likely each deck is to win
    /// ([`LobbyInfo::odds`]) from now on, or no longer.
    WinOdds { show: bool },
    /// Lobby, between two games of a match ([`LobbyInfo::series`]) or after a
    /// draft ([`DraftStage::Built`]): the sender is ready for the next one, or
    /// not yet. It starts once every player at the table is. `go_first`: if it
    /// is the sender's to say, whether they go first in it. In Sealed they have
    /// to have built a deck.
    NextGame { ready: bool, go_first: bool },
    /// Lobby, between two games of a match or after a draft: play from now on
    /// with this division of the sender's deck and its sideboard, which are
    /// the same cards as before. What was drafted or opened goes with any
    /// number of basic lands.
    Sideboard { decklist: String },
    /// Lobby, after a draft: how far the sender has come with their deck, the
    /// rest of the pool for a sideboard. The server keeps it for them
    /// ([`DraftStage::Built::begun`]), and makes a deck of it if there is a time
    /// limit and it runs out ([`DraftStage::Built::seconds`]). An empty list
    /// takes that back, for the deck the table has.
    DeckSoFar { decklist: String },
    /// Lobby, in a draft: take the `card`th of the pack in front of the sender
    /// for pick [`DraftView::pick`]. Until the packs move on they can take
    /// another instead.
    DraftPick { pick: u32, card: usize },
    /// Lobby, after a draft: put its decks away, so that the table can draft
    /// again, or open new packs in Sealed. Host-only.
    NewDraft,
    /// Lobby: which bot plays bot seat `slot`, and where it runs:
    /// `run_here` puts it on the sender's machine (the server then asks this
    /// client for the seat's moves, [`ServerMsg::BotTurn`]); otherwise the
    /// server runs it. The host may set any bot seat; another member only one
    /// the server runs or they run themselves.
    ConfigureBot { slot: usize, kind: BotKind, run_here: bool },
    /// In a match: this client's answer to [`ServerMsg::BotTurn`] `request`
    /// for bot seat `seat`. `None`: the bot had no move, and the server
    /// decides for it.
    BotAnswer { seat: usize, request: u64, action: Option<GameAction> },
}

/// What a player points at ([`ClientMsg::Point`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Mark {
    Card(CardId),
    Player(usize),
}

/// What two players promise each other in a game with others
/// ([`ClientMsg::OfferDeal`]). The rules don't hold anyone to it, but the server
/// says so when a promise is broken (`server::deals`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Deal {
    /// What the one who offers it asks for: until their next turn begins.
    pub ask: Promise,
    /// What they promise for it: until their next turn is over.
    pub give: Promise,
}

impl Deal {
    /// The deal `by` offers `to`, in words, to `you` if they are one of them:
    /// "Bob won't attack Ann until Ann's next turn, and Ann won't attack Bob
    /// until that turn is over".
    pub fn words(&self, by: usize, to: usize, you: Option<usize>, name: impl Fn(usize) -> String) -> String {
        let me = |seat: usize| you == Some(seat);
        let who = |seat: usize| if me(seat) { "you".to_string() } else { name(seat) };
        let does = |one: usize, other: usize, promise: Promise, until: &str, within: &str| match promise {
            Promise::Nothing => None,
            Promise::NoAttack => Some(format!("{} won't attack {} {until}", who(one), who(other))),
            Promise::LeaveAlone => Some(format!("{} will leave {} alone {until}", who(one), who(other))),
            Promise::Attack(at) => Some(format!("{} will attack {} {within}", who(one), who(at))),
        };
        let turn = if me(by) { "your next turn".to_string() } else { format!("{}'s next turn", name(by)) };
        let ask = does(to, by, self.ask, &format!("until {turn}"), &format!("before {turn}"));
        let give = does(by, to, self.give, "until that turn is over", "on that turn");
        [ask, give].into_iter().flatten().collect::<Vec<_>>().join(", and ")
    }
}

/// One player's side of a [`Deal`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Promise {
    Nothing,
    /// Not to attack the other one, or a planeswalker of theirs.
    NoAttack,
    /// Nor to aim a spell or ability at them or what is theirs.
    LeaveAlone,
    /// To attack this player.
    Attack(usize),
}

/// A deal as the table sees it ([`ServerMsg::Deals`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct DealView {
    pub id: u64,
    /// Who offered it, and to whom.
    pub by: usize,
    pub to: usize,
    pub deal: Deal,
    pub stands: DealStands,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DealStands {
    /// `to` has yet to answer.
    Offered,
    Agreed,
    /// This player has broken it, which leaves the other free to as well.
    Broken { by: usize },
}

/// Which bot plays a bot seat ([`ClientMsg::ConfigureBot`]). Built by
/// `server::lobby::build_bot` on whichever machine runs the seat.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum BotKind {
    /// The lobby's pilot: the search on the value net (with the policy net's
    /// full move list when that net is loaded) in a duel, the heuristic in a
    /// pod.
    #[default]
    Standard,
    /// The same search without the policy net's move list: cheaper per
    /// move. In a pod, the search on the material count.
    Search,
    /// The rule-based heuristic: near-instant, and the weakest.
    Heuristic,
}

impl BotKind {
    pub const ALL: [BotKind; 3] = [BotKind::Standard, BotKind::Search, BotKind::Heuristic];

    pub fn label(self) -> &'static str {
        match self {
            BotKind::Standard => "Standard",
            BotKind::Search => "Search",
            BotKind::Heuristic => "Heuristic",
        }
    }

    /// The next kind in [`Self::ALL`], wrapping (a cycle button's step).
    pub fn next(self) -> Self {
        let i = Self::ALL.iter().position(|k| *k == self).unwrap_or(0);
        Self::ALL[(i + 1) % Self::ALL.len()]
    }
}

/// One bot seat of a lobby, as advertised ([`LobbyInfo::bot_seats`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LobbyBotInfo {
    /// The seat, as in `LobbyJoined::your_slot`.
    pub slot: usize,
    pub kind: BotKind,
    /// The seat of the player whose client runs it; `None`: the server.
    pub runner: Option<usize>,
    /// That player's display name.
    #[serde(default)]
    pub runner_name: Option<String>,
}

/// Gamemode a lobby is built around. Mirrors the deck-pool choices the client
/// exposes; the server maps each to a `GameState` builder when the lobby fills
/// (`crate::server::lobby`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LobbyFormat {
    /// Decks of sixty cards from [`TableSettings::cards`], the players' own or
    /// stock ones. It has the name it had when Modern's was the only pool, for
    /// the peers and the files of then.
    #[serde(rename = "Modern")]
    Constructed,
    /// Fresh random two-color cube decks (`cube::build_cube_state`).
    Cube,
    /// Random Strixhaven college decks (`sos_mode::build_sos_state`).
    Sos,
    /// Multiplayer Commander (`demo::build_commander_state`).
    Commander,
    /// Each player opens six packs of [`TableSettings::set`] and builds a deck
    /// of them ([`LobbyInfo::draft`]).
    Sealed,
}

impl LobbyFormat {
    /// The protocol it first appeared in: an older peer can't read a message
    /// that has it.
    pub fn since(self) -> u32 {
        match self {
            LobbyFormat::Sealed => 6,
            LobbyFormat::Constructed | LobbyFormat::Cube | LobbyFormat::Sos | LobbyFormat::Commander => 0,
        }
    }

    /// Short human label for lobby listings.
    pub fn label(self) -> &'static str {
        match self {
            LobbyFormat::Constructed => "Constructed",
            LobbyFormat::Cube => "Cube",
            LobbyFormat::Sos => "SoS",
            LobbyFormat::Commander => "Commander",
            LobbyFormat::Sealed => "Sealed",
        }
    }
}

/// What a lobby's host chose for the table. Shown to everyone in the lobby and
/// sent to every seat as the match starts ([`ServerMsg::Table`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct TableSettings {
    /// The debug console ([`ClientMsg::Debug`]) works at this table, for
    /// every player. Off unless the host turns it on.
    #[serde(default)]
    pub allow_cheats: bool,
    /// Left out of the lobby list: joined by code only.
    #[serde(default)]
    pub private: bool,
    /// Seats at the table, 2 to 6 or as many as [`Self::variant`] or
    /// [`Self::style`] is for. `0` leaves it as it is; a new lobby has 4 in
    /// Commander and otherwise 2. An older server reports `0` where it has no
    /// choice, which is 2.
    #[serde(default)]
    pub seats: u8,
    /// How many seconds a player has for each thing they must do; after them
    /// the server passes or answers for them ([`ServerMsg::Rope`]). `0`: as
    /// long as they like, unless the server sets a limit for all its tables.
    #[serde(default)]
    pub move_seconds: u16,
    /// Play a match rather than a game, until someone has won two. For two:
    /// not at a Commander table, nor at one with more seats.
    #[serde(default)]
    pub best_of_three: bool,
    /// Cube, Secrets of Strixhaven and Sealed: draft the decks first, everyone
    /// from the same packs, rather than be dealt them or open packs of their own
    /// ([`LobbyInfo::draft`]).
    #[serde(default)]
    pub draft: bool,
    /// How they draft.
    #[serde(default)]
    pub style: crate::duel_draft::DraftStyle,
    /// Sealed: the set whose packs everyone opens or drafts.
    #[serde(default)]
    pub set: crate::fra_mode::SealedSet,
    /// How many minutes there are to build the decks after a draft or from
    /// Sealed packs. Then the server finishes what isn't done, and the game
    /// starts. `0`: as long as it takes.
    #[serde(default)]
    pub build_minutes: u8,
    /// No Universes Beyond cards ([`crate::is_universes_beyond`]) in the decks
    /// that players bring, the stock ones, or a Cube draft. The packs of the
    /// other formats have none.
    #[serde(default)]
    pub no_universes_beyond: bool,
    /// Commander: the highest bracket ([`crate::bracket`]) a deck may be in,
    /// one that a player brings or a stock one, from 2 to 4. `0`: any.
    #[serde(default)]
    pub max_bracket: u8,
    /// Constructed: the cards a deck may have.
    #[serde(default)]
    pub cards: CardPool,
    /// Planechase, Archenemy or Emperor. The last two are for Commander, and
    /// say how many seats there are.
    #[serde(default)]
    pub variant: Variant,
    /// The seat of the archenemy, or of an emperor ([`Variant::side`]), counted
    /// from 1. `0`: an archenemy who is drawn as the game starts.
    #[serde(default)]
    pub lead: u8,
    /// Three rounds of duels between its four, six or eight seats, with standings
    /// ([`LobbyInfo::event`]). Each of them is played with two seats and this set. Not in
    /// Commander, nor with a [`Self::variant`].
    #[serde(default)]
    pub tournament: bool,
    /// Commander: which one. It says what the decks are made of.
    #[serde(default)]
    pub kind: CommanderKind,
    #[serde(default)]
    pub house: HouseRules,
    /// Nobody can take a bot's seat once a game has begun ([`ClientMsg::TakeSeat`]).
    #[serde(default)]
    pub no_latecomers: bool,
    /// Of a challenge deck ([`Variant::challenge`]).
    #[serde(default)]
    pub difficulty: Difficulty,
}

impl TableSettings {
    /// The protocol a peer has to speak to read them, and to play at the
    /// table.
    pub fn since(&self) -> u32 {
        let new = self.tournament
            || self.kind != CommanderKind::Commander
            || self.style != crate::duel_draft::DraftStyle::Booster
            || !self.house.is_plain()
            || matches!(self.set, crate::fra_mode::SealedSet::Printed(_));
        self.variant.since().max(if new { 13 } else { 0 })
    }

    /// The most notable thing about them that an older version doesn't have.
    pub fn newest(&self) -> String {
        if self.tournament {
            "a tournament".into()
        } else if self.variant != Variant::None {
            self.variant.label().into()
        } else if self.kind != CommanderKind::Commander {
            self.kind.label().into()
        } else if matches!(self.set, crate::fra_mode::SealedSet::Printed(_)) {
            format!("with packs of {}", self.set.title())
        } else {
            "by rules of their own".into()
        }
    }
}

/// A cube of the players' own at a table ([`ClientMsg::SetCube`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CubeInfo {
    pub name: String,
    /// How many cards it has.
    pub cards: usize,
}

/// A lobby as advertised to clients: enough to render a browser row and to
/// show how full it is. The authoritative lobby (with its pre-built game
/// state and member channels) lives server-side.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LobbyInfo {
    pub id: u64,
    pub name: String,
    pub format: LobbyFormat,
    /// Display name of the lobby's host (seat 0). Empty for a lobby with no
    /// human members (shouldn't normally be advertised).
    #[serde(default)]
    pub host_name: String,
    /// Display names of the seated human players, in seat order.
    #[serde(default)]
    pub member_names: Vec<String>,
    /// Theirs, by the same order.
    #[serde(default)]
    pub member_looks: Vec<Look>,
    /// Human players currently seated.
    pub players: usize,
    /// Bot seats currently added. `players + bots` is the number of filled
    /// seats; the match starts when that reaches `capacity`.
    #[serde(default)]
    pub bots: usize,
    /// Seats required to start the match.
    pub capacity: usize,
    /// Per human member (parallel to `member_names`): the deck they submitted
    /// with [`ClientMsg::SetLobbyDeck`], or `None` for a stock deck. By its
    /// commander(s), or at a table for two by its name, which only its player is
    /// told.
    #[serde(default)]
    pub member_decks: Vec<Option<String>>,
    /// Seats kept for players of this table's last match who aren't back yet
    /// ([`ClientMsg::PlayAgain`]), in seat order. Not among `players`; a
    /// start gives them to bots.
    #[serde(default)]
    pub held_seats: Vec<HeldSeat>,
    /// Every bot seat, in seat order: its kind and who runs it.
    #[serde(default)]
    pub bot_seats: Vec<LobbyBotInfo>,
    /// Whether this server runs bot seats itself; when not, every bot seat
    /// runs on a player's client.
    #[serde(default)]
    pub server_bots: bool,
    /// Whether players may run bot seats on their own machines.
    #[serde(default)]
    pub volunteer_bots: bool,
    #[serde(default)]
    pub settings: TableSettings,
    /// The code others join with ([`ClientMsg::JoinByCode`]). Empty from a
    /// server that has none.
    #[serde(default)]
    pub code: String,
    /// The match its players are between two games of. It is over if one of
    /// them leaves.
    #[serde(default)]
    pub series: Option<SeriesInfo>,
    /// How far the draft has come, at a table that has begun one, or has
    /// opened the packs of a Sealed game.
    #[serde(default)]
    pub draft: Option<DraftStage>,
    /// Commander: the bracket of the deck in each seat, `None` in one that is
    /// open or held. Empty in the other formats.
    #[serde(default)]
    pub brackets: Vec<Option<SeatBracket>>,
    /// How likely each deck is to win.
    #[serde(default)]
    pub odds: Odds,
    /// Cube: the one of the host's own that it plays with, if any.
    #[serde(default)]
    pub cube: Option<CubeInfo>,
    /// The tournament that is played at it, or was before it took players for another.
    #[serde(default)]
    pub event: Option<EventInfo>,
    /// It was put aside, and waits for the players of its `held_seats` as long as
    /// they need. Nobody's time runs until they are back or have been given up on.
    #[serde(default)]
    pub waits: bool,
}

/// How a tournament stands ([`TableSettings::tournament`]). Its seats are those of the
/// table it began at.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EventInfo {
    /// The current round, from 1, or the last one.
    pub round: u8,
    pub rounds: u8,
    /// Who plays in each seat.
    pub names: Vec<String>,
    /// The duels of the round.
    pub pairings: Vec<EventPairing>,
    /// Everyone, from the first place to the last.
    pub places: Vec<EventPlace>,
    /// Between two rounds: who is, for the next one.
    pub ready: Vec<bool>,
    /// In how many seconds that begins, whoever is ready.
    pub next_in: Option<u32>,
    pub over: bool,
}

/// One of the duels of a tournament's round.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EventPairing {
    pub seats: [usize; 2],
    /// The games each has won.
    pub wins: [u8; 2],
    pub done: bool,
    /// While it is played, what to watch it by ([`ClientMsg::SpectateMatch`]).
    pub match_id: Option<u64>,
}

/// How a seat does in a tournament.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EventPlace {
    pub seat: usize,
    /// From 1. Two with nothing between them share one.
    pub place: u8,
    /// Three for a match won, one for a draw.
    pub points: u8,
    pub won: u8,
    pub lost: u8,
    pub drawn: u8,
    /// How well those they met did, in percent: the first tiebreaker.
    pub opponents: u8,
}

impl LobbyInfo {
    /// The oldest protocol that can read it.
    pub fn since(&self) -> u32 {
        self.format.since().max(self.settings.since())
    }
}

/// How likely each deck at a table is to win ([`crate::deck_odds`]), as far as
/// the recipient knows.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Odds {
    /// Nobody can tell: someone has no deck yet.
    #[default]
    None,
    /// They can ask ([`ClientMsg::WinOdds`]).
    Ask,
    /// By seat, in thousandths. In an open one it is the deck that a bot would
    /// be dealt.
    Shown(Vec<u16>),
}

/// The bracket of a deck ([`crate::bracket::Verdict`]), as the players at the
/// table see it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeatBracket {
    pub bracket: u8,
    /// Why it isn't a lower one: "4 Game Changers". Of their own deck the
    /// recipient is told which.
    pub why: Vec<String>,
}

/// A table's draft or its Sealed pools, from the start until the host starts
/// another ([`LobbyInfo::draft`]). A bot takes the seat of a player who leaves.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum DraftStage {
    /// The players are picking cards ([`ServerMsg::Draft`]).
    Picking,
    /// Sealed: the packs are being opened. It takes a moment.
    Opening,
    /// The players have a deck each, to change ([`ClientMsg::Sideboard`]) and
    /// to play as often as they like: the next game starts once everyone is
    /// ready ([`ClientMsg::NextGame`]).
    Built {
        /// By seat. A bot always is.
        ready: Vec<bool>,
        /// The recipient's deck, and what else they drafted or opened for a
        /// sideboard, as a decklist. In Sealed there is no deck, only a
        /// sideboard, until they have built one.
        #[serde(default)]
        your_deck: String,
        /// How far the recipient has come with another
        /// ([`ClientMsg::DeckSoFar`]): empty if they haven't begun one.
        #[serde(default)]
        begun: String,
        /// How long there still is to build the decks, where there is a limit
        /// ([`TableSettings::build_minutes`]). At 0 the server is finishing
        /// those that aren't done.
        #[serde(default)]
        seconds: Option<u32>,
    },
}

/// A draft from one of its seats ([`ServerMsg::Draft`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DraftView {
    /// Which pick of the draft it is, from 1 and through all its packs.
    pub pick: u32,
    /// The pack in front of this player, by name.
    pub pack: Vec<String>,
    /// Which of its cards they take, so far.
    pub taking: Option<usize>,
    /// What they took before.
    pub picks: Vec<String>,
    /// The seats whose players have yet to say what they take.
    pub waiting: Vec<usize>,
    /// How long there is for this pick, where there is a timer
    /// ([`TableSettings::move_seconds`]). After that the server picks.
    pub seconds: Option<u32>,
    /// A draft for two has no packs, but this. The `card` of a
    /// [`ClientMsg::DraftPick`] is then the number of what they do.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duel: Option<crate::duel_draft::DuelView>,
}

impl DraftView {
    /// The round of packs this pick is in, and which pick of that it is: each
    /// from 1.
    pub fn round_and_pick(&self) -> (u32, u32) {
        let (before, size) = (self.pick.saturating_sub(1), crate::draft::PACK_SIZE as u32);
        (before / size + 1, before % size + 1)
    }
}

/// A best-of-three match between two of its games ([`LobbyInfo::series`]). Its
/// seats are the lobby's.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeriesInfo {
    /// As it goes into the next game.
    pub standing: Standing,
    /// Who goes first in that, unless whoever chooses changes their mind.
    pub first: usize,
    pub ready: [bool; 2],
    /// The recipient's deck and sideboard, as a decklist. Empty if there is no
    /// sideboard to trade with.
    #[serde(default)]
    pub your_deck: String,
}

/// A seat of a lobby kept for a player who may come back
/// ([`LobbyInfo::held_seats`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HeldSeat {
    /// The seat, as in `LobbyJoined::your_slot`.
    pub slot: usize,
    pub name: String,
}

/// A running match as advertised to spectators: enough to render a "watch a
/// match" row. The authoritative match (its game state + the channel that
/// injects spectators) lives server-side in the lobby driver's registry.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpectatableInfo {
    /// Stable id the client passes back in [`ClientMsg::SpectateMatch`].
    pub match_id: u64,
    pub format: LobbyFormat,
    #[serde(default)]
    pub settings: TableSettings,
    /// One label per seat, in seat order: a human's display name or "Bot".
    #[serde(default)]
    pub seat_labels: Vec<String>,
    /// Current turn number, for a "turn N" hint in the listing.
    #[serde(default)]
    pub turn: u32,
    /// The seats of bots that someone can take ([`ClientMsg::TakeSeat`]).
    #[serde(default)]
    pub open: Vec<usize>,
}

/// A seat whose player dropped, or isn't playing ([`ServerMsg::Absent`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AbsentSeat {
    pub seat: usize,
    pub absence: Absence,
}

/// The game's host is leaving, and the game goes on at the computer of one of its
/// players: first one who would have it is found, whom the others can reach, and
/// who then gets everything the host's server had about it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum HandOver {
    /// Can the game go on at your computer? With `online`, someone comes from
    /// outside the host's network.
    Asked { by: String, online: bool },
    /// See if you reach the server that seat `host` has started, at one of these
    /// addresses. To everyone else than them.
    Try { host: usize, at: Vec<String> },
    /// For the new host: the game (`server::aside::Game`) and a piece of its
    /// record. There is another one, unless this is the `last`.
    Keep { game: String, record: String, last: bool },
    /// It goes on at seat `host`'s server, at the address you reached it at: this
    /// connection is done, and yours there begins with [`ClientMsg::TakeUp`].
    Moved { host: usize, at: String, code: String, turn: u32 },
    /// Nothing is asked of you any more.
    Settled,
}

/// See [`HandOver`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum HandOverAnswer {
    /// It can, and I have a server running. These are its addresses for the
    /// others, the best one first.
    Host { at: Vec<String> },
    /// It can't.
    No,
    /// The first of seat `host`'s addresses that I reached a server at.
    Reached { host: usize, nth: Option<usize> },
    /// I have all of it, or couldn't keep it.
    Kept { ok: bool },
}

/// Putting the game aside, as the table decides on it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AsideAsked {
    /// Who asked for it.
    pub by: usize,
    /// Who still has to say so.
    pub waiting: Vec<usize>,
}

/// In [`Absence::Gone`], for someone who has yet to come back to a game that was
/// put aside: they have as long as they need.
pub const NO_HURRY: u32 = u32::MAX;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Absence {
    /// Nobody has the seat. The player concedes in `seconds` unless they are
    /// back, or doesn't ([`NO_HURRY`]).
    Gone {
        seconds: u32,
        /// Who wants a bot to play for them ([`ClientMsg::VoteForBot`]).
        votes: Vec<usize>,
        /// How many have to. `0`: there is nobody to ask.
        needed: usize,
        /// That many do, and it sits down in so many seconds.
        bot_in: Option<u32>,
    },
    /// A bot plays for them until they are back.
    Bot,
    /// They are connected, but the game has waited for them for so long that
    /// the others can have a bot take over ([`ClientMsg::VoteForBot`]). They
    /// only have to do something ([`ClientMsg::Here`]) to be back.
    Idle {
        /// Who wants a bot to play for them, and how many have to.
        votes: Vec<usize>,
        needed: usize,
        /// That many do, and it sits down in so many seconds.
        bot_in: Option<u32>,
    },
}

impl AbsentSeat {
    /// This, whatever the time.
    pub fn without_the_time(&self) -> Self {
        let mut same = self.clone();
        match &mut same.absence {
            Absence::Gone { seconds, bot_in, .. } => {
                *seconds = if *seconds == NO_HURRY { NO_HURRY } else { 0 };
                *bot_in = bot_in.map(|_| 0);
            }
            Absence::Idle { bot_in, .. } => *bot_in = bot_in.map(|_| 0),
            Absence::Bot => {}
        }
        same
    }
}

/// Direct-mutation cheats issued by the debug console. Each variant
/// targets the sending seat. Unlike `GameAction`, these do not flow
/// through `perform_action` — the server applies them as raw edits and
/// re-broadcasts the resulting `View`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum DebugAction {
    /// Add `amount` mana of the given color to the sender's mana pool.
    /// `color == None` adds true colorless mana.
    AddMana { color: Option<Color>, amount: u32 },
    /// Look the named card up in the catalog and place a fresh instance
    /// into the sender's hand. Silently dropped if the name is unknown.
    AddCardToHand { name: String },
    /// Bump the sender's life total by `delta` (may be negative).
    AdjustLife { delta: i32 },
}

// ── Server → client ──────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ServerMsg {
    /// The answer to [`ClientMsg::Hello`]: the server's version, and whether
    /// everything after this message is compressed (`server::wire`). A
    /// server that can't play with the client says so by its `version` and
    /// closes the connection.
    Welcome {
        version: Version,
        #[serde(default)]
        compression: bool,
        /// The server's [`crate::VERSION`]; empty from before protocol 12.
        #[serde(default)]
        build: String,
    },
    /// "Are you there?", every few seconds to a peer that said hello. The
    /// client's transport answers with [`ClientMsg::Pong`]; the round trip is
    /// that player's [`Self::Links`] figure, and silence closes the
    /// connection. The client takes the server's own silence the same way.
    Ping { id: u64 },
    /// Each seat's round trip in milliseconds; `None` for a bot, a seat that
    /// is away, or one whose client doesn't answer pings. Sent every few
    /// seconds while a figure changes.
    Links { rtt_ms: Vec<Option<u32>> },
    /// The rules this match is played under, as a seat or spectator joins it.
    /// `play_again`: the server keeps the table when the match is over, and
    /// this player can go back to it with [`ClientMsg::PlayAgain`].
    /// `series`: the match this is a game of, as it stood before it.
    Table {
        settings: TableSettings,
        #[serde(default)]
        play_again: bool,
        #[serde(default)]
        series: Option<Standing>,
        /// The code the game goes by if this server can keep it for another day
        /// ([`ClientMsg::PutAside`]): in an invite, it brings a player back.
        #[serde(default)]
        code: Option<String>,
        /// What is played, for who didn't come by way of its lobby.
        #[serde(default)]
        format: Option<LobbyFormat>,
    },
    /// The server couldn't read the client's last message, which this
    /// server's build doesn't know.
    NotUnderstood,
    /// First message after a successful join. Identifies which seat this
    /// connection controls (needed so the client can filter for its own
    /// hand, decisions, etc.).
    YourSeat(usize),
    /// All seats are filled and the match is starting. Followed by the
    /// first `View`.
    MatchStarted,
    /// Authoritative snapshot of state, projected for this seat.
    View(Box<ClientView>),
    /// Events produced by the most recent action, in order; the accompanying
    /// `View` is the post-event state. No longer sent by the match actor
    /// (accepted actions ship as one [`Self::Update`]); kept for wire
    /// back-compat with older peers.
    Events(Vec<GameEventWire>),
    /// The events of the most recent accepted action plus the post-action
    /// [`ClientView`] in one frame (one write/flush instead of `Events` +
    /// `View`). Clients animate off `events`, then snap to `view`.
    Update {
        events: Vec<GameEventWire>,
        view: Box<ClientView>,
    },
    /// A submitted action was rejected.
    ActionError(String),
    /// The match has ended. `winner` follows `GameState::game_over` semantics.
    MatchOver { winner: Option<usize> },
    /// Lobby: the current set of open lobbies, in response to `ListLobbies`
    /// (or pushed when the set changes while browsing).
    LobbyList { lobbies: Vec<LobbyInfo> },
    /// Lobby: you have created or joined this lobby and are now waiting for it
    /// to fill. `your_slot` is your seat index within the lobby.
    LobbyJoined { lobby: LobbyInfo, your_slot: usize },
    /// Lobby: the lobby you're waiting in changed (someone joined or left).
    LobbyUpdated { lobby: LobbyInfo },
    /// Lobby: an operation failed (lobby full, gone, or an illegal request).
    LobbyError { message: String },
    /// Lobby: the draft as this player sees it, whenever that changes.
    Draft(Box<DraftView>),
    /// Lobby: what this player gets their seat back with if the connection
    /// drops during a draft ([`ClientMsg::PlayAgain`]).
    SeatToken { token: String },
    /// In a match: bot seat `seat`, which this client runs, must act. Answer
    /// with [`ClientMsg::BotAnswer`] carrying `request`. `state` is a JSON
    /// [`GameState`](crate::game::GameState) as the seat may know it: the
    /// hidden cards of every other seat redealt from their unseen cards, its
    /// own library shuffled (`server::remote_bot`). `rewound`: a take-back
    /// happened since the last request, so the bot forgets the lost branch.
    BotTurn {
        seat: usize,
        request: u64,
        kind: BotKind,
        format: LobbyFormat,
        rewound: bool,
        state: String,
    },
    /// Spectate: the current set of in-progress matches available to watch,
    /// in response to `ListSpectatable` (or pushed when the set changes while
    /// browsing).
    SpectatableList { matches: Vec<SpectatableInfo> },
    /// Reconnect: issued to each human seat as a lobby match starts. The
    /// client stores it and, if its connection drops mid-match, opens a fresh
    /// connection and sends `ClientMsg::Resume { token }` to re-claim the seat.
    ResumeToken { token: String },
    /// The per-action rope ([`TableSettings::move_seconds`]) armed for *your*
    /// seat: act within `seconds` or the server auto-acts for you. Sent
    /// once per arming; every accepted action re-arms (and re-sends).
    Rope { seconds: u32 },
    /// The per-game chess clock (`CRAB_CHESS_CLOCK_SECS`): `seconds` is the
    /// *receiving* seat's remaining match time. Broadcast to every human
    /// seat whenever the clocked actor changes, so clients can render both
    /// players' clocks at all times; a flag fall concedes for the flagged
    /// seat. `seats[i]` is seat i's remaining time (`None` = unclocked bot)
    /// and `running` is the seat currently burning time — both default
    /// empty/None for messages from older servers, where the message meant
    /// "your seat just went on the clock".
    Clock {
        seconds: u32,
        #[serde(default)]
        seats: Vec<Option<u32>>,
        #[serde(default)]
        running: Option<usize>,
    },
    /// In-match chat from `seat` (display name `name`), already sanitized
    /// by the server. Relayed to every human seat and spectator. `seat` is
    /// [`SPECTATOR_SEAT`] for someone who is watching.
    Chat { seat: usize, name: String, text: String },
    /// Seat `by` points at something ([`ClientMsg::Point`]).
    Pointed { by: usize, at: Mark },
    /// The names of everyone watching the match, whenever that changes.
    Watchers { names: Vec<String> },
    /// Every deal that is offered or holds, or was broken before it was over,
    /// whenever that changes ([`ClientMsg::OfferDeal`]).
    Deals { deals: Vec<DealView> },
    /// Someone wants to put the game aside ([`ClientMsg::PutAside`]). `None`: no
    /// longer.
    AsideAsked { asked: Option<AsideAsked> },
    /// The game is put aside, and this connection is done. With the seat's token
    /// it goes on another day ([`ClientMsg::TakeUp`]). Also the answer to
    /// [`ClientMsg::Resume`] or [`ClientMsg::PlayAgain`] by someone who was away
    /// when it was. `turn` is 0 for a table where no game was being played.
    PutAside { code: String, turn: u32 },
    /// The host is leaving: how the game goes on without them.
    HandOver { step: HandOver },
    /// Lobby, to everyone at a table that waits for players: who else is on the
    /// server, and at no table ([`ClientMsg::Invite`]).
    Around { names: Vec<String> },
    /// Lobby: `by` invites you to their table. `code` is [`LobbyInfo::code`],
    /// also of a private one.
    Invited { by: String, code: String, lobby: LobbyInfo },
    /// Table news from the server for the game log: a seat dropped (and
    /// how long it has to come back before it concedes), came back, or
    /// didn't.
    Notice { text: String },
    /// Every seat without its player, whenever that changes: empty once all
    /// are back.
    Absent { seats: Vec<AbsentSeat> },
    /// Seat `by` took back `label`: the match was rewound to just before
    /// that action, undo point `to`. A full `View` follows; the client lays
    /// the table out afresh rather than animating time backwards, drops
    /// whatever it was in the middle of, and cuts its log and stats back to
    /// [`ServerMsg::UndoMark`] `to`. `saw` is what the undone stretch showed
    /// `by` and a rewind can't take back: "1 draw", "a coin flip",
    /// "Bot's hand".
    Rewound {
        by: usize,
        label: String,
        #[serde(default)]
        to: u64,
        #[serde(default)]
        saw: Vec<String>,
    },
    /// Seat `by` asks to take back `label` (having seen `saw` since). The
    /// match is paused — no actions, the rope and the chess clock stopped —
    /// until each seat in `waiting` answers ([`ClientMsg::RespondUndo`]), for
    /// `seconds` at most. Sent again, with fewer seats waiting, as each
    /// allows. Ends in a [`ServerMsg::Rewound`] or an
    /// [`ServerMsg::UndoDeclined`].
    UndoRequested { by: usize, label: String, saw: Vec<String>, seconds: u32, waiting: Vec<usize> },
    /// Seat `by`'s take-back request ended without a rewind, for `reason`
    /// ("Bob declined", "no answer in time", "Bob left the table"). Play
    /// goes on.
    UndoDeclined { by: usize, reason: String },
    /// Undo point `id` was kept: everything sent after this belongs to its
    /// action and after, everything before it to the game it rewinds to.
    /// Sent to every seat and spectator, in the stream, so a client can cut
    /// its log and stats at exactly this place on a [`ServerMsg::Rewound`].
    /// Never dropped by the TCP outbox, which may drop an `Update`.
    UndoMark { id: u64 },
    /// The receiving seat's undo points, oldest first — what
    /// [`ClientMsg::RequestUndo`] can go back to. Sent whenever the list
    /// changes.
    UndoPoints(Vec<UndoPointView>),
    /// The answer to [`ClientMsg::RequestHint`]: the action the hint bot
    /// would take, named ("cast Lightning Bolt"), and the card it is about;
    /// or `label: None` and why not in `note` (not your move, hints off).
    Hint { label: Option<String>, card: Option<CardId>, note: String },
    /// A hint still searching: the move leading so far (named like
    /// [`Self::Hint`]'s label), its estimated win chance, the runner-up,
    /// and rollouts spent of the budget. Several arrive before the `Hint`.
    HintProgress {
        label: String,
        card: Option<CardId>,
        win: f32,
        runner_up: Option<(String, f32)>,
        done: u32,
        budget: u32,
    },
}

impl ServerMsg {
    /// The protocol this message first appeared in. A peer that announced an
    /// older one can't decode it, so the transport leaves it out of that
    /// peer's stream (`server::wire`).
    pub fn since(&self) -> u32 {
        match self {
            ServerMsg::Welcome { .. }
            | ServerMsg::Ping { .. }
            | ServerMsg::Links { .. }
            | ServerMsg::Table { .. }
            | ServerMsg::NotUnderstood => 1,
            ServerMsg::Absent { .. } => 4,
            ServerMsg::Draft(_) | ServerMsg::SeatToken { .. } => 5,
            ServerMsg::Pointed { .. }
            | ServerMsg::Watchers { .. }
            | ServerMsg::Deals { .. }
            | ServerMsg::Around { .. }
            | ServerMsg::Invited { .. } => 12,
            ServerMsg::AsideAsked { .. } | ServerMsg::PutAside { .. } | ServerMsg::HandOver { .. } => 13,
            _ => 0,
        }
    }

    /// This message for a peer at `protocol`, if that isn't the message as it
    /// is: a list without the games such a peer can't read, what a watcher
    /// says as a notice, a table's rules without what it doesn't know.
    pub fn cut_for(&self, protocol: u32) -> Option<ServerMsg> {
        let known = |l: &LobbyInfo| l.since() <= protocol;
        let seen = |m: &SpectatableInfo| m.format.since() <= protocol;
        let idle = |a: &AbsentSeat| matches!(a.absence, Absence::Idle { .. });
        match self {
            ServerMsg::LobbyList { lobbies } if !lobbies.iter().all(known) => {
                Some(ServerMsg::LobbyList { lobbies: lobbies.iter().filter(|l| known(l)).cloned().collect() })
            }
            ServerMsg::SpectatableList { matches } if !matches.iter().all(seen) => {
                Some(ServerMsg::SpectatableList { matches: matches.iter().filter(|m| seen(m)).cloned().collect() })
            }
            ServerMsg::Table { settings, play_again, series, format, .. } if settings.since() > protocol => {
                Some(ServerMsg::Table {
                    settings: TableSettings { variant: Variant::None, set: Default::default(), ..*settings },
                    play_again: *play_again,
                    series: *series,
                    code: None,
                    format: *format,
                })
            }
            ServerMsg::Absent { seats } if protocol < 12 && seats.iter().any(idle) => {
                Some(ServerMsg::Absent { seats: seats.iter().filter(|a| !idle(a)).cloned().collect() })
            }
            ServerMsg::Chat { seat: SPECTATOR_SEAT, name, text } if protocol < 12 => {
                Some(ServerMsg::Notice { text: format!("{name} (watching): {text}") })
            }
            _ => None,
        }
    }
}

/// One place a seat can take back to: just before its action `label`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UndoPointView {
    pub id: u64,
    /// What the action was: "cast Lightning Bolt", "declared blockers".
    pub label: String,
    pub turn: u32,
    pub step: TurnStep,
}

// ── Projected view types ─────────────────────────────────────────────────────

/// CR 901 — the viewer's Planechase state, for the planar-die HUD control.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlanarView {
    /// Cards left face down in the viewer's planar deck.
    pub deck_size: usize,
    /// The generic cost of the viewer's next roll this turn (CR 901.9).
    pub roll_cost: u32,
    /// Whether the viewer may take the roll special action right now.
    pub can_roll: bool,
    /// The face-up planes and phenomena, in command-zone order.
    pub face_up: Vec<FaceUp>,
}

/// A plane, phenomenon or scheme that is face up.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FaceUp {
    /// What the events call it by.
    pub id: CardId,
    pub name: String,
    /// What it counts (Naar Isle's flames, Mount Keralia's pressure).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub counters: Vec<(CounterType, u32)>,
}

/// CR 904 — the archenemy, for everyone at the table.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArchenemyView {
    pub seat: usize,
    /// The face-up schemes, the latest last.
    pub schemes: Vec<FaceUp>,
    /// How many are in their scheme deck.
    pub deck_size: usize,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ClientView {
    pub your_seat: usize,
    /// The game is only being looked back at: nobody at this client plays in
    /// it, whoever's side it is seen from ([`Self::to_look_back_at`]).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub read_only: bool,
    pub active_player: usize,
    /// CR 103.5 — the seat that took the first turn ("on the play"). Fixed
    /// for the game, so the HUD can say who won the die roll at any point.
    #[serde(default)]
    pub starting_player: usize,
    pub priority: usize,
    pub step: TurnStep,
    pub turn: u32,
    /// CR 500.7 — true when the current step is a *repeated* phase this turn:
    /// an additional combat phase (Aggravated Assault, Genji Glove) or an
    /// additional end step (Y'shtola Rhul). Lets the phase bar flag "you're in
    /// an extra combat/end step" rather than silently looping.
    #[serde(default)]
    pub extra_phase: bool,
    /// CR 802 / 803 — the seats the viewer may legally declare attacks
    /// against right now (empty off your own turn, or when the attack-left /
    /// attack-right option leaves you no legal defender). Lets the client grey
    /// out illegal defenders instead of round-tripping a rejected declaration.
    #[serde(default)]
    pub attackable_players: Vec<usize>,
    /// CR 506.3 — the planeswalkers and battles the viewer may attack right
    /// now, and the creatures of a challenge deck.
    #[serde(default)]
    pub attackable_permanents: Vec<crate::game::AttackTarget>,
    pub players: Vec<PlayerView>,
    pub battlefield: Vec<PermanentView>,
    pub stack: Vec<StackItemView>,
    pub pending_decision: Option<PendingDecisionView>,
    /// Cards in the shared exile zone.
    #[serde(default)]
    pub exile: Vec<ExileCardView>,
    /// `None` while the game is ongoing; `Some(None)` = draw; `Some(Some(i))` = seat `i` won.
    pub game_over: Option<Option<usize>>,
    /// The combat damage from one commander that loses this game (CR 903.10a).
    #[serde(default = "default_commander_damage")]
    pub commander_damage_loses: u32,
    /// CR 615.12 — true while "damage can't be prevented this turn" is in
    /// effect. Surfaced so UIs can warn that prevention shields are off.
    #[serde(default)]
    pub damage_cant_be_prevented_this_turn: bool,
    /// CR 615 — "if any source would deal N or more damage this turn, it deals
    /// M instead" (Equal Treatment), as `(at_least, becomes)`. Surfaced so UIs
    /// can warn that every damage number on the board is a lie this turn.
    #[serde(default)]
    pub damage_rewritten_this_turn: Option<(u32, u32)>,
    /// CR 701.38 — the seat answering every ballot this turn (Illusion of
    /// Choice). Surfaced so a UI can warn a player that their vote is being
    /// cast for them before the ballot appears.
    #[serde(default)]
    pub vote_controller: Option<usize>,
    /// CR 609.4b — true while any permanent lets every player spend mana as
    /// though it were mana of any colour (Mycosynth Lattice). Surfaced so UIs
    /// can stop rendering coloured pips as hard requirements.
    #[serde(default)]
    pub spend_mana_as_any_color: bool,
    /// CR 615.1 — true while a "prevent all combat damage this turn" fog is
    /// active (Fog, Holy Day, Inspire Awe). Surfaced so UIs can warn that
    /// combat won't deal damage this turn.
    #[serde(default)]
    pub combat_damage_prevented_this_turn: bool,
    /// CR 614 — "permanents enter tapped this turn" (Due Respect) is in force.
    /// Surfaced so the board can warn that everything you play lands tapped.
    #[serde(default)]
    pub permanents_enter_tapped_this_turn: bool,
    /// CR 805 — the shared team turns option is on (Archenemy), so the
    /// active player's teammates act and draw on this turn too.
    #[serde(default)]
    pub shared_team_turns: bool,
    /// Turns pass the other way round the table (Aeon Engine), so a
    /// turn-order display runs in descending seats.
    #[serde(default)]
    pub turn_order_reversed: bool,
    /// Master Warcraft — the seat that declares attackers *and* blockers this
    /// turn instead of the active/defending player. `None` in normal combat.
    #[serde(default)]
    pub combat_chooser: Option<usize>,
    /// The seat that submits this combat's *block* declaration, if it isn't
    /// the defending players: `combat_chooser`, else the attacking player
    /// while an `AttackingPlayerChoosesBlocks` static is out (Invasion Plans).
    #[serde(default)]
    pub block_chooser: Option<usize>,
    /// CR 506.2 / 509.1b — the tightest "no more than N creatures can
    /// attack/block each combat" caps in play (Silent Arbiter), or `None` when
    /// uncapped, so the attack/block UI can refuse a declaration the engine
    /// would reject.
    #[serde(default)]
    pub max_attackers_per_combat: Option<u32>,
    #[serde(default)]
    pub max_blockers_per_combat: Option<u32>,
    /// CR 901 — the Planechase variant is on: the number of cards left in the
    /// viewer's planar deck, the {N} the next roll of the planar die would
    /// cost them, and whether that special action is legal right now. `None`
    /// outside a Planechase game.
    #[serde(default)]
    pub planar: Option<PlanarView>,
    /// CR 904 — who the archenemy is and what they are up to. `None` in a game
    /// without one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub archenemy: Option<ArchenemyView>,
    /// CR 508.1 / 509.1d — the turn-scoped symmetric combat tolls (War Tax,
    /// War Cadence): {N} per attacker / per blocker the acting player
    /// declares. `0` when no toll is up. Surfaced so the attack/block UI can
    /// warn before the engine rejects an unpayable declaration.
    #[serde(default)]
    pub attack_tax_this_turn: u32,
    #[serde(default)]
    pub block_tax_this_turn: u32,
    /// Turn-scoped continuous effects a player can't otherwise see on the
    /// board — a land-tap mana replacement (Pale Moon, Harvest Mage) or a
    /// floating "this turn, whenever …" watcher (Mage Hunters' Onslaught) —
    /// as short human-readable lines. Empty on a clean turn.
    #[serde(default)]
    pub turn_effects: Vec<String>,
    /// CR 732 — the game's day/night designation: `None` = neither (the
    /// starting state), `Some(true)` = day, `Some(false)` = night. Surfaced
    /// so UIs can show a day/night indicator.
    #[serde(default)]
    pub day_night: Option<bool>,
    /// Peace Talks' truce is live: no creature may attack and nothing may be
    /// targeted by a spell or activated ability. Surfaced so the UI can say
    /// why an attack or a target is being refused.
    #[serde(default)]
    pub truce_active: bool,
    /// Projected combat outcome for the current attacker/blocker assignment
    /// (Tier-7 #3 "combat math preview"). `None` outside of combat or when no
    /// attackers are declared.
    #[serde(default)]
    pub combat_preview: Option<CombatPreview>,
    /// CardIds in the viewer's own hand they could begin casting (or play,
    /// for lands) right now — computed server-side via the engine's
    /// `would_accept` dry-run so it already accounts for timing,
    /// auto-tappable mana, cost taxes, and target availability. Drives the
    /// client's "castable" hand-card highlight. Empty when the viewer doesn't
    /// hold priority.
    #[serde(default)]
    pub castable_hand: Vec<CardId>,
    /// Hand cards there is no way to cast or play right now, each with the
    /// reason in a few words ("Needs {2} more", "Only in your main phase",
    /// "Stopped by Rule of Law"). A card whose reason isn't certain is left
    /// out, and so is every card off priority and from an older server.
    #[serde(default)]
    pub hand_refusals: Vec<(CardId, String)>,
    /// Each `castable_hand` card with the permanents the auto-tapper would
    /// tap or sacrifice to pay for it, so hovering the card can light them
    /// up before the click commits them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub auto_tap_preview: Vec<(CardId, Vec<CardId>)>,
    /// The viewer's win chance by the value net (`net_eval::viewer_win_prob`),
    /// for the client's meter: a duel, with a net loaded. `None` otherwise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub win_estimate: Option<f32>,
    /// MDFCs whose **back face** is castable right now via `CastSpellBack` —
    /// from hand, plus permitted graveyard backs (those carrying the one-shot
    /// `may_cast_back_from_graveyard`). `castable_hand` only probes front
    /// faces. Feeds the castable highlight and the auto-pass hold logic.
    #[serde(default)]
    pub back_castable_hand: Vec<CardId>,
    /// SOS Prepare — prepared creatures the viewer controls whose prepare
    /// spell is castable right now (`CastPrepareSpell` would be accepted).
    /// Drives the battlefield right-click "Cast <spell>" menu entry. Empty
    /// off-priority.
    #[serde(default)]
    pub prepare_castable: Vec<CardId>,
    /// CR 702.47 — `(host, splicers)`: Arcane spells in the viewer's hand
    /// castable right now, each paired with the Splice cards in hand that
    /// could ride along (quality matches, splice cost affordable on top).
    /// Drives the client's "splice onto this?" picker. Empty off-priority.
    #[serde(default)]
    pub spliceable_hand: Vec<(CardId, Vec<CardId>)>,
    /// CardIds in the viewer's hand with an activatable "from hand" ability
    /// right now (Spirit-Guide pitch: "Exile this from your hand: Add mana").
    /// Lets the client show a pitch affordance separate from the castable
    /// highlight. Empty off-priority.
    #[serde(default)]
    pub pitchable_hand: Vec<CardId>,
    /// CardIds in the viewer's hand they could cast with their Kicker paid
    /// right now (CR 702.32). Lets the client offer a "pay kicker?" toggle
    /// distinct from the plain castable highlight. Empty off-priority.
    #[serde(default)]
    pub kickable_hand: Vec<CardId>,
    /// CR 702.33b — for each "Kicker {A} and/or {B}" hand card, the option
    /// subsets the viewer could pay for right now. One client menu entry each.
    #[serde(default)]
    pub kicker_option_sets: Vec<(CardId, Vec<Vec<u8>>)>,
    /// CardIds in the viewer's hand they could cast paying their Buyback cost
    /// right now (CR 702.27). Lets the client offer a "pay buyback?" toggle
    /// distinct from the plain castable highlight. Empty off-priority.
    #[serde(default)]
    pub buyback_hand: Vec<CardId>,
    /// CardIds in the viewer's hand with Bestow they could cast as an Aura on
    /// a creature right now (CR 702.103).
    #[serde(default)]
    pub bestowable_hand: Vec<CardId>,
    /// CardIds in the viewer's hand with a live Miracle window (CR 702.94),
    /// castable for the miracle cost this turn.
    #[serde(default)]
    pub miracle_hand: Vec<CardId>,
    /// CardIds in the viewer's hand a standing static (Omniscience, Aluren,
    /// Conspiracy Unraveler) lets them cast without paying the mana cost
    /// right now.
    #[serde(default)]
    pub free_castable_hand: Vec<CardId>,
    /// CardIds in exile or a graveyard carrying a live "you may play this"
    /// permission for the viewer that are playable right now, via
    /// `GameAction::CastFromZoneWithoutPaying` (Suspend Aggression's two
    /// exiled cards, Practiced Scrollsmith's exiled graveyard card). The
    /// permission itself is reported per-card by `may_play_recipient`; this
    /// is the subset the engine would accept *now*.
    #[serde(default)]
    pub may_play_castable: Vec<CardId>,
    /// The land half: `may_play_until` cards that are lands and so are
    /// *played* (`GameAction::PlayLand`), not cast. Kept separate from
    /// `may_play_castable` because the client has to send a different action.
    #[serde(default)]
    pub may_play_lands: Vec<CardId>,
    /// CardIds in the viewer's hand with Bargain they could cast right now
    /// (CR 702.176), so the client can offer a "sacrifice for Bargain?"
    /// toggle.
    #[serde(default)]
    pub bargainable_hand: Vec<CardId>,
    /// CardIds in the viewer's hand with Squad they could cast paying the
    /// squad cost at least once (CR 702.157), so the client can offer a "pay
    /// Squad N times?" stepper.
    #[serde(default)]
    pub squadable_hand: Vec<CardId>,
    /// CardIds in the viewer's hand that are Spree spells castable choosing at
    /// least the cheapest mode (CR 702.172), so the client can offer the
    /// per-mode cost picker.
    #[serde(default)]
    pub spreeable_hand: Vec<CardId>,
    /// CardIds in the viewer's hand with Replicate they could cast paying the
    /// replicate cost at least once (CR 702.107).
    #[serde(default)]
    pub replicatable_hand: Vec<CardId>,
    /// CardIds in the viewer's hand with Conspire they could cast right now
    /// while controlling two untapped creatures sharing a color (CR 702.79).
    #[serde(default)]
    pub conspirable_hand: Vec<CardId>,
    /// CardIds in the viewer's hand with Multikicker they could cast paying
    /// the kicker cost at least once (CR 702.33c).
    #[serde(default)]
    pub multikickable_hand: Vec<CardId>,
    /// CardIds in the viewer's hand castable by tapping helpers for Convoke
    /// (printed or granted) or Improvise (CR 702.51 / 702.126). Drives the
    /// client's helper-tap picker.
    #[serde(default)]
    pub convokable_hand: Vec<CardId>,
    /// CardIds in the viewer's hand they could cast via their Dash
    /// alternative cost right now (CR 702.110). Lets the client offer a
    /// "dash?" affordance distinct from the plain castable highlight. Empty
    /// off-priority.
    #[serde(default)]
    pub dashable_hand: Vec<CardId>,
    /// CardIds in the viewer's hand they could cast via their Blitz
    /// alternative cost right now (CR 702.152). Lets the client offer a
    /// "blitz?" affordance distinct from the plain castable highlight. Empty
    /// off-priority.
    #[serde(default)]
    pub blitzable_hand: Vec<CardId>,
    /// CardIds in the viewer's hand they could cast for their Warp cost right
    /// now (EOE). Lets the client offer a "Warp" affordance. Empty off-priority.
    #[serde(default)]
    pub warpable_hand: Vec<CardId>,
    /// CardIds in the viewer's hand they could Suspend right now (CR 702.62):
    /// the card has `Keyword::Suspend` and the suspend cost is affordable at
    /// legal timing. Lets the client offer a "Suspend" affordance. Empty
    /// off-priority.
    #[serde(default)]
    pub suspendable_hand: Vec<CardId>,
    /// CardIds in the viewer's hand they could Foretell right now (CR
    /// 702.143): the card has a `foretell_cost` and paying {2} at sorcery
    /// speed is legal.
    #[serde(default)]
    pub foretellable_hand: Vec<CardId>,
    /// CardIds in the viewer's hand they could Plot right now (CR 702.170):
    /// the card has a `plot_cost` and paying it at sorcery speed is legal.
    #[serde(default)]
    pub plottable_hand: Vec<CardId>,
    /// CR 702.170d — plotted cards in exile the viewer can cast for free right
    /// now (a later turn than the one they were plotted, sorcery speed).
    #[serde(default)]
    pub castable_plotted: Vec<CardId>,
    /// CardIds in the viewer's hand with an Adventure half they could cast
    /// right now (CR 716). Lets the client offer the "cast the Adventure"
    /// affordance distinct from the plain creature cast. Empty off-priority.
    #[serde(default)]
    pub adventurable_hand: Vec<CardId>,
    /// CR 716.3d — cards in the viewer's adventure exile playable right now. A
    /// land half (the FIN Town // Adventure cycle) is played as the turn's land
    /// drop; every other half is cast. Empty off-priority.
    #[serde(default)]
    pub adventure_exile: Vec<CardId>,
    /// CardIds in the viewer's hand with an Omen half they could cast right now
    /// (CR 702.183). Lets the client offer the "cast the Omen" affordance
    /// distinct from the plain creature cast. Empty off-priority.
    #[serde(default)]
    pub omenable_hand: Vec<CardId>,
    /// CardIds in the viewer's hand with a Prototype face they could cast for
    /// the prototype cost right now (CR 702.160). Lets the client offer "cast
    /// for prototype" distinct from the full-cost cast. Empty off-priority.
    #[serde(default)]
    pub prototypable_hand: Vec<CardId>,
    /// CardIds in the viewer's hand that are split cards whose **right** half
    /// they could cast right now (CR 709). Lets the client offer the right
    /// half distinct from the default (left) cast. Empty off-priority.
    #[serde(default)]
    pub splittable_right_hand: Vec<CardId>,
    /// CR 709.5 — Room hand cards with a castable door (`(card, door)`,
    /// door 0 = left / 1 = right). Drives a "cast door" client action.
    #[serde(default)]
    pub room_castable_hand: Vec<(CardId, u8)>,
    /// CR 709.5e — controlled Rooms with a locked, payable door.
    #[serde(default)]
    pub room_unlockable: Vec<(CardId, u8)>,
    /// CardIds of permanents the viewer controls with an activated ability
    /// they could use right now (timing/mana/tap/target all checked). Lets
    /// the client highlight "this permanent can do something." Empty
    /// off-priority.
    #[serde(default)]
    pub activatable_permanents: Vec<CardId>,
    /// `(permanent, its `AbilityView.index`)` for each non-mana activated
    /// ability behind `activatable_permanents`, so the client can say which
    /// of a permanent's abilities are live. Empty off-priority.
    #[serde(default)]
    pub activatable_abilities: Vec<(CardId, usize)>,
    /// `(planeswalker, its `LoyaltyAbilityView.index`)` for each loyalty
    /// ability the viewer could activate right now. Empty off-priority.
    #[serde(default)]
    pub activatable_loyalty: Vec<(CardId, usize)>,
    /// `(graveyard card, its `AbilityView.index`)` for each `from_graveyard`
    /// ability the viewer could activate right now (the same dry run).
    /// Empty off-priority.
    #[serde(default)]
    pub activatable_graveyard: Vec<(CardId, usize)>,
    /// CardIds in the viewer's hand carrying a `from_hand` activated ability
    /// (Talon Gates of Madara's `{4}` put-into-play, Spirit Guides' pitch
    /// mana). Lets the client offer the from-hand activation directly from the
    /// hand. Empty off-priority.
    #[serde(default)]
    pub hand_activatable: Vec<CardId>,
    /// CR 702.36 — CardIds in the viewer's hand with Morph/Megamorph that can
    /// be cast face down right now. Lets the client offer "cast face down".
    /// Empty off-priority.
    #[serde(default)]
    pub morphable_hand: Vec<CardId>,
    /// Generic mana a face-down cast currently costs the viewer — {3} by
    /// default, less any `FaceDownSpellsCostLess` static (Dream Chisel). Lets
    /// the client label the "cast face down" affordance with the real price.
    #[serde(default)]
    pub face_down_cast_cost: u32,
    /// CR 708.5 — face-down permanents the viewer controls that can be turned
    /// face up right now (turn-up cost payable). Lets the client offer "turn
    /// face up". Empty off-priority.
    #[serde(default)]
    pub turn_up_able: Vec<CardId>,
    /// Equipment and Fortifications the viewer could move to something now.
    #[serde(default)]
    pub equip_ready: Vec<CardId>,
    /// Vehicles and Mounts the viewer could crew or saddle now.
    #[serde(default)]
    pub crew_ready: Vec<CardId>,
    /// What each of the viewer's live abilities and Equipment may be aimed at.
    #[serde(default)]
    pub aims: Vec<Aim>,
    /// CR 702.77 — CardIds in the viewer's hand with a Reinforce ability that
    /// can be activated right now (cost payable, a creature target exists).
    /// Empty off-priority.
    #[serde(default)]
    pub reinforceable_hand: Vec<CardId>,
    /// CardIds in the viewer's hand with a `discard_activated` ability that
    /// can be activated right now (cost payable). Empty off-priority.
    #[serde(default)]
    pub discard_activatable_hand: Vec<CardId>,
    /// Creatures the viewer controls that may be declared as attackers right
    /// now (only during the viewer's Declare Attackers step). Drives the
    /// client's legal-attacker highlight. Empty otherwise.
    #[serde(default)]
    pub legal_attackers: Vec<CardId>,
    /// Creatures the viewer controls that could legally block one of the
    /// declared attackers right now (only during Declare Blockers). Drives
    /// the client's legal-blocker highlight. Empty otherwise.
    #[serde(default)]
    pub legal_blockers: Vec<CardId>,
    /// `(blocker, attackers it may legally block)` for each of the viewer's
    /// legal blockers — the per-attacker refinement of `legal_blockers`, so
    /// the client can grey out an illegal drop instead of round-tripping a
    /// rejection. Empty outside the Declare Blockers step.
    #[serde(default)]
    pub legal_block_targets: Vec<(CardId, Vec<CardId>)>,
    /// How many attackers each of the viewer's blockers may block, where that is more than one.
    #[serde(default)]
    pub block_limits: Vec<(CardId, u32)>,
    /// CR 702.69 — permanents put into a graveyard from the battlefield this
    /// turn (any controller). Drives the client's Gravestorm-count badge, the
    /// graveyard-storm analog of the per-player `spells_cast_this_turn` Storm
    /// hint.
    #[serde(default)]
    pub permanents_to_graveyard_this_turn: u32,
    /// CR 702.22 — the attacking bands declared this combat, each a list of
    /// still-attacking members. A blocker assigned to any member blocks the
    /// whole band, so the client groups them and warns before the block.
    /// Empty outside combat and whenever nothing banded.
    #[serde(default)]
    pub attack_bands: Vec<Vec<CardId>>,
    /// CR 903.8 — the viewer's commanders castable from the command zone
    /// right now (tax included). Drives the command-zone card's "castable"
    /// border and keeps auto-pass from skipping a flash commander's window.
    /// Empty outside Commander and off-priority.
    #[serde(default)]
    pub castable_command: Vec<CardId>,
    /// The viewer's graveyard cards castable from the graveyard right now
    /// (Flashback, Mayhem, Harmonize, Disturb, Escape, Retrace — the same
    /// action the client's graveyard tiles submit, dry-run with auto
    /// targets). Drives the "from graveyard" cast strip and the pile's
    /// castable glow. Empty off-priority.
    #[serde(default)]
    pub castable_graveyard: Vec<CardId>,
    /// What a permission lets the viewer play right now from their graveyard or off the top
    /// of their library (Crucible of Worlds, Muldrotha, Oracle of Mul Daya).
    #[serde(default)]
    pub zone_plays: Vec<ZonePlay>,
    /// The other ways to play a card now that are actions of their own: ninjutsu, mutate, delve,
    /// casualty, entwine, a foretold or plotted card, an adventurer in exile, aftermath, a companion.
    #[serde(default)]
    pub play_ways: Vec<PlayWay>,
    /// The viewer's hand cards castable now for an alternative cost (Force of Will, Snuff Out).
    #[serde(default)]
    pub alt_castable_hand: Vec<CardId>,
}

/// One of [`ClientView::play_ways`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlayWay {
    pub card: CardId,
    pub name: String,
    pub zone: WayZone,
    /// What the click says: "Ninjutsu {1}{U}: return Ornithopter".
    pub label: String,
    /// The player aims it: `action` goes out with their target ([`PlayWay::aimed`]).
    pub needs_target: bool,
    pub action: GameAction,
}

/// Where the card of a [`PlayWay`] is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum WayZone {
    Hand,
    Command,
    Graveyard,
    /// Another player's graveyard.
    TheirGraveyard,
    /// Another player's hand.
    TheirHand,
    /// The top of another player's library.
    TheirLibrary,
    Exile,
    Battlefield,
    /// The sideboard.
    Outside,
}

impl PlayWay {
    /// Cycling is there in every window: no reason to stop for one.
    pub fn is_cycling(&self) -> bool {
        matches!(self.action, GameAction::Cycle { .. } | GameAction::Landcycle { .. })
    }

    /// The action, at `target`.
    pub fn aimed(&self, at: Option<Target>) -> GameAction {
        let mut action = self.action.clone();
        if let Some(slot) = action.target_slot() {
            *slot = at;
        }
        action
    }
}

/// One of [`ClientView::aims`]: the legal first targets of `of`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Aim {
    pub of: Aimed,
    pub permanents: Vec<CardId>,
    pub players: Vec<usize>,
    /// What it does to its target; empty when there are no words for it.
    pub text: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Aimed {
    Ability { source: CardId, index: usize, mode: Option<usize> },
    Loyalty { source: CardId, index: usize },
    /// Equip, fortify or reconfigure.
    Equip(CardId),
}

/// One of [`ClientView::zone_plays`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ZonePlay {
    pub card: CardId,
    pub name: String,
    /// The top card of the library; else a card in the graveyard.
    pub from_library: bool,
    pub how: ZonePlayHow,
    pub needs_target: bool,
}

/// The action a [`ZonePlay`] is taken with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ZonePlayHow {
    /// `CastSpell`.
    Cast,
    /// `PlayLandFromGraveyard`, or `PlayLand` off a library.
    Land,
    /// `PlayLandBack`: a modal card as the land on its back.
    LandBack,
}

/// Hands `$do` every list of [`ClientView`] that offers the viewer something to play. A new list goes
/// here: [`ClientView::to_look_back_at`] empties them, and [`ClientView::has_a_play`] is why the
/// client doesn't pass priority over them.
macro_rules! play_lists {
    ($do:ident) => {
        $do!(
            castable_hand, back_castable_hand, prepare_castable, spliceable_hand, kickable_hand,
            kicker_option_sets, buyback_hand, bestowable_hand, miracle_hand, free_castable_hand, may_play_castable,
            may_play_lands, bargainable_hand, squadable_hand, spreeable_hand, replicatable_hand, conspirable_hand,
            multikickable_hand, convokable_hand, dashable_hand, blitzable_hand, warpable_hand, suspendable_hand,
            plottable_hand, castable_plotted, adventurable_hand, adventure_exile, omenable_hand,
            prototypable_hand, splittable_right_hand, room_castable_hand, room_unlockable, activatable_permanents,
            activatable_abilities, activatable_loyalty, activatable_graveyard, hand_activatable, turn_up_able, equip_ready,
            reinforceable_hand, discard_activatable_hand, castable_command, castable_graveyard, zone_plays,
            alt_castable_hand,
        )
    };
}

impl ClientView {
    /// Is there anything to play in this window? What is there in every one of them and can wait for
    /// the main phase doesn't count: cycling, foretelling, a Spirit Guide's mana.
    pub fn has_a_play(&self) -> bool {
        macro_rules! any {
            ($($field:ident),* $(,)?) => { false $(|| !self.$field.is_empty())* };
        }
        // A crew waits for the last moment it helps an attack, or a block.
        play_lists!(any)
            || self.play_ways.iter().any(|w| !w.is_cycling())
            || self.step == TurnStep::BeginCombat && !self.crew_ready.is_empty()
    }

    /// Is `id` in one of the lists the client offers plays from? `castable_hand` only counts for a
    /// `plain` cast: a card listed there may have another way to be played that no list has.
    pub fn offers(&self, id: CardId, plain: bool) -> bool {
        let is = format!("{id:?}");
        macro_rules! any {
            ($($field:ident),* $(,)?) => {
                false $(|| ((plain || stringify!($field) != "castable_hand") && format!("{:?}", self.$field).contains(&is)))*
            };
        }
        play_lists!(any)
            || any!(crew_ready, morphable_hand, foretellable_hand, pitchable_hand, play_ways, legal_attackers, legal_blockers)
    }

    /// The same position with nothing in it for the viewer to do: no prompt,
    /// and nothing to cast, activate, attack or block with.
    pub fn to_look_back_at(mut self) -> Self {
        macro_rules! clear {
            ($($field:ident),* $(,)?) => { $(self.$field = Default::default();)* };
        }
        clear!(
            pending_decision, attackable_players, attackable_permanents, hand_refusals, auto_tap_preview, morphable_hand, foretellable_hand,
            pitchable_hand, legal_attackers, crew_ready, aims,
            legal_blockers, legal_block_targets, block_limits, play_ways,
        );
        play_lists!(clear);
        self.read_only = true;
        self
    }

    /// Whether the player with priority is this viewer's to play: themself, or
    /// one they control (CR 724.5) — and not themself while another controls them.
    pub fn you_act(&self) -> bool {
        let actor = self.players.iter().find(|p| p.seat == self.priority);
        actor.and_then(|p| p.controlled_by).unwrap_or(self.priority) == self.your_seat
    }

    /// The player whose moves `seat` makes: whom this viewer acts for, or `seat`.
    fn plays_for(&self, seat: usize) -> usize {
        if seat == self.your_seat && self.you_act() { self.priority } else { seat }
    }

    /// The name of card `id`, wherever this viewer can see it.
    pub fn name_of(&self, id: CardId) -> Option<String> {
        let known = |cards: &[HandCardView]| {
            cards.iter().find_map(|c| match c {
                HandCardView::Known(k) if k.id == id => Some(k.name.clone()),
                _ => None,
            })
        };
        let on_stack = |item: &StackItemView| match item {
            StackItemView::Known(k) if k.source == id => Some(k.name.clone()),
            _ => None,
        };
        // A permanent first: an ability on the stack goes by its source's id.
        self.battlefield
            .iter()
            .find(|p| p.id == id)
            .map(|p| p.name.clone())
            .or_else(|| self.stack.iter().find_map(on_stack))
            .or_else(|| self.players.iter().find_map(|p| known(&p.hand).or_else(|| known(&p.command))))
            .or_else(|| {
                let mut graves = self.players.iter().flat_map(|p| &p.graveyard);
                graves.find(|c| c.id == id).map(|c| c.name.clone())
            })
            .or_else(|| self.exile.iter().find(|c| c.id == id).map(|c| c.name.clone()))
    }

    /// Whether it is `seat`'s turn. A team that takes its turns together has
    /// more than one active player (CR 805.4), and [`active_player`] names one.
    ///
    /// [`active_player`]: Self::active_player
    pub fn has_turn(&self, seat: usize) -> bool {
        seat == self.active_player || self.shared_team_turns && self.same_team(seat, self.active_player)
    }

    /// Does `seat` submit this turn's attack declaration? An active player,
    /// unless a `combat_chooser` (Master Warcraft) took the job.
    pub fn declares_attacks(&self, seat: usize) -> bool {
        let seat = self.plays_for(seat);
        self.combat_chooser.map_or_else(|| self.has_turn(seat), |chooser| chooser == seat)
    }

    /// Does `seat` submit this turn's block declaration? Any defending player,
    /// unless a `block_chooser` (Master Warcraft, Invasion Plans) took the job.
    ///
    /// The engine's `may_declare_blocks`, off the view: CR 509.1a, blocks are
    /// declared by the players being attacked and their teammates. A pod's
    /// other seats have nothing to declare, and were stopped to say so on
    /// every attack at someone else.
    pub fn declares_blocks(&self, seat: usize) -> bool {
        let seat = self.plays_for(seat);
        if let Some(chooser) = self.block_chooser.or(self.combat_chooser) {
            return chooser == seat;
        }
        let mut attacks = self.battlefield.iter().filter(|c| c.attacking).peekable();
        !self.has_turn(seat)
            && (attacks.peek().is_none()
                // An attacker whose defender isn't on the wire (an older
                // server) could be coming at anyone.
                || attacks.any(|a| a.defending_player.is_none_or(|d| self.same_team(seat, d))))
    }

    /// How many attackers `blocker` may block (CR 509.1b).
    pub fn most_blocks(&self, blocker: CardId) -> usize {
        self.block_limits.iter().find(|(b, _)| *b == blocker).map_or(1, |(_, n)| *n as usize)
    }

    /// May `blocker` legally be assigned to `attacker` right now? Reads the
    /// server's `legal_block_targets` map; an empty map (an older server, or
    /// any step but Declare Blockers) permits the assignment and leaves the
    /// legality call to the server.
    pub fn block_is_legal(&self, blocker: CardId, attacker: CardId) -> bool {
        match self.legal_block_targets.iter().find(|(b, _)| *b == blocker) {
            Some((_, attackers)) => attackers.contains(&attacker),
            None => self.legal_block_targets.is_empty(),
        }
    }

    /// May `seat` put `controller`'s creature into this turn's attack declaration?
    /// Attackers always come from the **active player**, which with a
    /// `combat_chooser` (Master Warcraft) isn't the declarer's own board.
    pub fn may_declare_attacker(&self, seat: usize, controller: usize) -> bool {
        self.declares_attacks(seat) && self.has_turn(controller)
    }

    /// May `seat` put `controller`'s creature into this turn's block declaration?
    /// Its own side's creatures; with a chooser, any defending player's.
    pub fn may_declare_blocker(&self, seat: usize, controller: usize) -> bool {
        self.declares_blocks(seat)
            && !self.has_turn(controller)
            && (self.block_chooser.or(self.combat_chooser).is_some() || self.same_team(seat, controller))
    }

    /// Whether two seats are on one side (a seat is on its own).
    pub fn same_team(&self, a: usize, b: usize) -> bool {
        let team = |s: usize| self.players.iter().find(|p| p.seat == s).map(|p| p.team);
        a == b || team(a).is_some_and(|t| team(b) == Some(t))
    }
}

/// A projected combat-damage summary, computed from the currently
/// declared attackers and blocks *before* damage is actually dealt.
/// Drives the client's "life swing / who dies" combat math display.
///
/// Estimates first-strike and regular damage using default assignments.
/// Player choices, replacement effects and triggers between damage steps
/// can change this forecast. Projection never performs a game action.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct CombatPreview {
    /// `(seat, damage)` — combat damage each player would take (unblocked
    /// attackers + trample overflow).
    pub damage_to_players: Vec<(usize, i32)>,
    /// `(seat, life)` — lifelink life each player would gain from their
    /// creatures' projected combat damage.
    pub lifegain_to_players: Vec<(usize, i32)>,
    /// CardIds of creatures (attackers and blockers) projected to die from
    /// this combat's damage.
    pub dying_creatures: Vec<CardId>,
    /// Estimated incoming combat damage, excluding damage already marked.
    #[serde(default)]
    pub damage_to_creatures: Vec<(CardId, i32)>,
    /// `(planeswalker, damage)` — combat damage each attacked planeswalker
    /// would take (unblocked attackers + trample overflow). Loyalty loss.
    #[serde(default)]
    pub damage_to_planeswalkers: Vec<(CardId, i32)>,
}

/// Per-turn spell-cast locks (CR 611.2 continuous "can't cast more than one
/// [type] spell each turn" effects) affecting a player, plus whether each has
/// already been reached this turn. A `*_reached` flag is set only when the
/// matching lock is in play **and** the player has already cast a spell of that
/// category this turn — i.e. the UI should refuse further casts of it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpellCastLock {
    /// Rule of Law / Arcane Laboratory — any spell after the first is barred.
    pub any_reached: bool,
    /// Deafening Silence — any noncreature spell after the first is barred.
    pub noncreature_reached: bool,
    /// Ethersworn Canonist — any nonartifact spell after the first is barred.
    pub nonartifact_reached: bool,
    /// Single Combat — creature and planeswalker spells are barred until the
    /// end of the lock owner's next turn.
    #[serde(default)]
    pub creature_pw_locked: bool,
    /// This seat can't cast at all right now because it isn't the active
    /// player: Dosan the Falling Leaf (symmetric) or an active-player
    /// Voice of Victory / Grand Abolisher.
    #[serde(default)]
    pub off_turn_locked: bool,
    /// The same window, for *activated abilities*: City of Solitude
    /// (symmetric, mana abilities included) or Grand Abolisher.
    #[serde(default)]
    pub off_turn_abilities_locked: bool,
}

fn default_commander_damage() -> u32 {
    21
}

fn default_poison_threshold() -> u32 {
    10
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlayerView {
    pub seat: usize,
    pub name: String,
    #[serde(default, skip_serializing_if = "Look::is_plain")]
    pub look: Look,
    pub life: i32,
    /// The life total this player started the game with (CR 103.4). Surfaced
    /// so the HUD can show a player's standing relative to their start and
    /// preview "N more than your starting life total" gates (Speaker of the
    /// Heavens, Righteous Valkyrie). Defaults to 20 for pre-field snapshots.
    #[serde(default = "default_view_starting_life")]
    pub starting_life: i32,
    /// CR 810.5 — in a shared-pool format (2HG) this is the *team's* poison
    /// total, matching `life`. `poison_loss_threshold` says what it loses at.
    pub poison_counters: u32,
    /// CR 704.5c / 810.8d — the poison total that loses the game for this
    /// seat: ten normally, fifteen for a shared-pool team. Surfaced so the HUD
    /// can render "N/15" without knowing the format.
    #[serde(default = "default_poison_threshold")]
    pub poison_loss_threshold: u32,
    /// CR 122 energy counters ({E}) this player has. Surfaced so the
    /// client HUD can show an energy chip alongside life/poison.
    #[serde(default)]
    pub energy: u32,
    /// Experience counters this player has. Surfaced so the client HUD can show
    /// an experience chip (Mizzix/Ezuri decks).
    #[serde(default)]
    pub experience: u32,
    /// CR 107.17 — ticket counters ({TK}), which pay for stickers.
    #[serde(default)]
    pub tickets: u32,
    /// CR 702.179 — this player's speed (0–4). Surfaced so the client HUD can
    /// show a speed chip for "Start your engines!" decks.
    #[serde(default)]
    pub speed: u32,
    /// CR 702.179c — true once `speed == 4` (max speed). Pre-derived so the
    /// client can highlight that "Max speed —" abilities are live without
    /// re-checking the threshold.
    #[serde(default)]
    pub at_max_speed: bool,
    /// Bonus added to noncombat damage this player's sources deal for the rest
    /// of the turn (Taii Wakeen's {X}). Surfaced so the HUD can show that burn
    /// is running hot; `0` outside such a turn.
    #[serde(default)]
    pub noncombat_damage_bonus: u32,
    /// CR 122 rad counters this player has — each mills a card and may add a
    /// poison counter at the start of their turn. Surfaced for a HUD chip.
    #[serde(default)]
    pub rad_counters: u32,
    pub mana_pool: ManaPool,
    /// CR 500.4 exception — how much of `mana_pool` is "kept this turn" mana
    /// that won't empty as steps and phases end (Savage Ventmaw). Surfaced so
    /// the HUD can flag persistent mana.
    #[serde(default)]
    pub kept_mana: u32,
    /// CR 106.6 — floated mana that can only pay for particular things
    /// (Cavern of Souls, Tin Street Gossip), as `(pip, amount, clause)`.
    /// `mana_pool.total()` deliberately excludes it, so without this the HUD
    /// can neither show it nor say why it can't be spent.
    #[serde(default)]
    pub restricted_mana: Vec<(String, u32, String)>,
    pub library: LibraryView,
    pub graveyard: Vec<GraveyardCardView>,
    /// CR 407.2 — cards this player owns in the ante zone. Public knowledge
    /// ("may be examined by any player at any time"), so it's projected in
    /// full for every viewer. Empty outside an ante game.
    #[serde(default)]
    pub ante: Vec<GraveyardCardView>,
    /// CR 609.4b — this seat may spend mana as any colour for the rest of the
    /// turn (North Star). The seat-scoped twin of the board-wide
    /// `ClientView.spend_mana_as_any_color`.
    #[serde(default)]
    pub may_spend_any_color: bool,
    /// CR 702.26 — this player's phased-out permanents (id + name). They're
    /// in no visible zone, so the HUD needs its own listing to show they
    /// still exist (Out of Time, Vodalian Illusionist).
    #[serde(default)]
    pub phased_out: Vec<(CardId, String)>,
    /// One entry per card in hand. Each entry is either `Known` (the viewer is
    /// entitled to see the card — always for your own hand, sometimes for an
    /// opponent's via Peek/Thoughtseize/Telepathy-style reveals) or `Hidden`
    /// (id only). The vec length equals the player's hand size.
    pub hand: Vec<HandCardView>,
    pub lands_played_this_turn: u32,
    /// CR 305.2 — land plays this player has left this turn, after extra-land
    /// statics (Exploration, Azusa) and absolute locks (Aggressive Mining's
    /// "you can't play lands"). Pre-derived so the HUD can show the land drop
    /// without re-deriving the cap.
    #[serde(default)]
    pub land_plays_remaining: u32,
    /// CR 606.3 — loyalty activations banked past the one-per-planeswalker
    /// limit this turn (The Chain Veil).
    #[serde(default)]
    pub extra_loyalty_activations: u32,
    /// Life this player has gained on the current turn (sum of every
    /// `Effect::GainLife`, `Effect::Drain` recipient side, and combat-
    /// lifelink resolution). Reset on the controller's untap. Surfaced
    /// so UIs can show "Infusion ready" hints on cards whose riders fire
    /// once you've gained life this turn (Foolish Fate, Old-Growth
    /// Educator, Tenured Concocter, etc.).
    #[serde(default)]
    pub life_gained_this_turn: u32,
    /// Cards this player has drawn on the current turn. Reset on the
    /// controller's untap. Surfaced so UIs can show "X +1/+1 counters"
    /// previews on Quandrix scaling cards (Fractal Anomaly, etc.).
    #[serde(default)]
    pub cards_drawn_this_turn: u32,
    /// CR 121.2b — the per-turn draw cap currently imposed on this player by
    /// any `StaticEffect::CapDrawsPerTurn` (Spirit of the Labyrinth / Notion
    /// Thief-class locks), or `None` if they may draw freely. UIs show
    /// "draws: X / cap" and grey out draw payoffs once the cap is reached.
    #[serde(default)]
    pub draw_cap: Option<u32>,
    /// Number of times a card has left this player's graveyard on the
    /// current turn. Reset on the controller's untap. Surfaced so UIs
    /// can show "Lorehold ready" hints on cards whose riders fire when
    /// any card has left your graveyard this turn (Living History,
    /// Primary Research, Wilt in the Heat).
    #[serde(default)]
    pub cards_left_graveyard_this_turn: u32,
    /// Number of creatures controlled by this player that died on the
    /// current turn. Reset on the controller's untap. Surfaced so UIs
    /// can show "Witherbloom end-step ready" hints on cards whose riders
    /// fire when a creature died under your control (Essenceknit Scholar).
    #[serde(default)]
    pub creatures_died_this_turn: u32,
    /// CR 603.7e — total +1/+1 counters this player's next creature spell this
    /// turn will enter with, from pending "Summon" saga riders (Fenrir II).
    /// Surfaced so the HUD can hint the bonus before you commit to a creature.
    #[serde(default)]
    pub next_creature_bonus_counters: u32,
    /// CR 603.7e — true if this player's next creature spell this turn enters
    /// with haste (Brynhildr's Gestalt Mode). Surfaced for the same HUD hint.
    #[serde(default)]
    pub next_creature_gains_haste: bool,
    /// Number of cards this player has caused to be exiled on the current
    /// turn. Reset on the controller's untap. Surfaced so UIs can show
    /// "Ennis end-step counter ready" hints on Strixhaven cards whose
    /// riders fire when any card was put into exile this turn.
    #[serde(default)]
    pub cards_exiled_this_turn: u32,
    /// Number of instant or sorcery spells this player has cast on the
    /// current turn. Refines `spells_cast_this_turn` for cards that gate
    /// activations / triggers on the "instant or sorcery" subset
    /// specifically (Potioner's Trove, future Magecraft variants).
    #[serde(default)]
    pub instants_or_sorceries_cast_this_turn: u32,
    /// Number of creature spells this player has cast on the current
    /// turn. Reserved for future "if you've cast a creature spell this
    /// turn, …" payoffs.
    #[serde(default)]
    pub creatures_cast_this_turn: u32,
    /// Total spells cast this turn (all types). Enables storm-count
    /// display and cards with "if you've cast N spells this turn" gates.
    #[serde(default)]
    pub spells_cast_this_turn: u32,
    /// Active per-turn spell-cast locks affecting this player and whether each
    /// has already been reached this turn (Rule of Law, Deafening Silence,
    /// Ethersworn Canonist). UIs grey out further casts of the locked category.
    #[serde(default)]
    pub spell_cast_lock: SpellCastLock,
    /// CR 702.34/605 — the player's next spell of each pending class can't be
    /// countered (Insist, Overmaster). Short labels for the HUD; empty when no
    /// grant is armed.
    #[serde(default)]
    pub uncounterable_next: Vec<String>,
    /// CR 614 — the seat that draws this player's cards for the rest of the
    /// turn (Plagiarize), or `None`. UIs warn that the draw step is stolen.
    #[serde(default)]
    pub draws_stolen_by: Option<usize>,
    /// CR 601.3e — an opponent's Void Winnower is locking this player's
    /// even-mana-value spells (zero is even). UIs grey out even-MV cards in
    /// hand.
    #[serde(default)]
    pub even_mv_cast_locked: bool,
    /// Damping Engine (CR 611) — true while this player controls more
    /// permanents than each other player and hasn't bought their way out for
    /// the turn, so they can't play lands or cast artifact/creature/enchantment
    /// spells.
    #[serde(default)]
    pub development_locked: bool,
    /// CR 506 — number of this player's upcoming combat phases that will be
    /// skipped (Stonehorn Dignitary). Surfaced so the UI can warn "next
    /// combat skipped."
    #[serde(default)]
    pub skip_next_combat: u32,
    /// CR 702.18 / 702.11 — this player can't be targeted at all right now
    /// (Ivory Mask, Gilded Light's turn-scoped shroud, Leyline of Sanctity's
    /// hexproof against opponents). Surfaced so the UI can grey out a
    /// player-targeting spell instead of failing the cast.
    #[serde(default)]
    pub untargetable: bool,
    /// CR 500 — number of this player's upcoming turns that will be skipped
    /// (Lethal Vapors, Chronatog).
    #[serde(default)]
    pub skip_turns: u32,
    /// CR 724.1 — the seat currently making this player's decisions
    /// (Mindslaver), or `None` when they're playing themselves.
    #[serde(default)]
    pub controlled_by: Option<usize>,
    /// CR 402.2 — this player's maximum hand size: `Some(n)` (normally
    /// `Some(7)`) or `None` for "no maximum hand size" effects (Wisdom of
    /// Ages, Reliquary Tower). Surfaced so UIs can show the right limit and
    /// suppress the cleanup-step discard warning when appropriate.
    #[serde(default = "default_max_hand_size_view")]
    pub max_hand_size: Option<usize>,
    /// Cards in this player's command zone (Commander commanders,
    /// Conspiracies, etc.). Always face-up — the command zone is a public
    /// zone, so every entry is `Known` regardless of viewer.
    #[serde(default)]
    pub command: Vec<HandCardView>,
    /// CardIds the engine has flagged as this player's commanders (Phase J's
    /// `Player.commanders`). Surfaced so the UI can distinguish "your
    /// commander, currently on the battlefield" from a regular permanent
    /// (cast-tax preview, frame highlight).
    #[serde(default)]
    pub commanders: Vec<CardId>,
    /// `(commander name, times cast from the command zone)` per commander —
    /// drives the HUD commander-tax chip (CR 903.8: each next cast costs {2}
    /// more per prior command-zone cast).
    #[serde(default)]
    pub commander_casts: Vec<(String, u32)>,
    /// CR 718.2 — how many Attraction cards remain in this seat's Attraction
    /// deck. 0 in every game without Attractions.
    #[serde(default)]
    pub attraction_deck_size: usize,
    /// CR 718.6a — the names in this seat's face-up junkyard pile. Public
    /// information; empty in every game without Attractions.
    #[serde(default)]
    pub attraction_junkyard: Vec<String>,
    /// Cards left in this seat's face-down Contraption deck (Unstable).
    #[serde(default)]
    pub contraption_deck_size: usize,
    /// The names in this seat's face-up scrapyard.
    #[serde(default)]
    pub scrapyard: Vec<String>,
    /// The sprocket (1-3) this seat's CRANK! counter is on; 0 without Contraptions.
    #[serde(default)]
    pub crank_sprocket: u8,
    /// CR 905.2b — this seat's draft notes, one readable line per noting card
    /// ("Lurking Automaton: 4", "Paliano, the High City: B, R, G"). Public to
    /// every viewer: 905.2b says any player may look at noted information at
    /// any time. Empty in every non-drafted game.
    #[serde(default)]
    pub draft_notes: Vec<String>,
    /// CR 116.2j — face-down hidden-agenda conspiracies this player may turn
    /// face up (`GameAction::RevealConspiracy`). Only ever populated for the
    /// viewer's own seat; CR 315.7 keeps them secret from everyone else.
    #[serde(default)]
    pub revealable_conspiracies: Vec<CardId>,
    /// True when this player has lost the game (life ≤ 0, drew from empty
    /// library, Pact fail, etc.). Surfaced so UIs can grey out eliminated
    /// players' portraits and skip them in turn order display.
    #[serde(default)]
    pub eliminated: bool,
    /// Why this player was eliminated, as a short label ("conceded", "life",
    /// "poison", "decked", "commander", "lose effect"), or `None` if they're
    /// still in the game or the cause wasn't recorded. Lets the UI annotate an
    /// eliminated portrait with the actual cause (CR 104.3).
    #[serde(default)]
    pub loss_reason: Option<String>,
    /// Where this player finished, 1-based (`GameState::placement`): set once
    /// they have left the game, and for the winner once it is over. Ties
    /// share a placing.
    #[serde(default)]
    pub placement: Option<usize>,
    /// The turn this player left the game on (CR 800.4a), if they have.
    #[serde(default)]
    pub out_on_turn: Option<u32>,
    /// Names of CR 114 emblems this player owns (command-zone, never leave).
    /// Surfaced so the UI can show active planeswalker-ultimate emblems.
    #[serde(default)]
    pub emblems: Vec<String>,
    /// True when an active prevention shield (CR 615) protects this player
    /// from some/all damage this turn. Surfaced so UIs can flag a shielded
    /// player.
    #[serde(default)]
    pub has_prevention_shield: bool,
    /// The player-side sibling of `PermanentView::prevention_remaining`.
    #[serde(default)]
    pub prevention_remaining: Option<u32>,
    /// The player-side sibling of `PermanentView::prevention_source_colors`.
    #[serde(default)]
    pub prevention_source_colors: Vec<crate::mana::Color>,
    /// The player-side sibling of `PermanentView::prevention_next_instances`.
    #[serde(default)]
    pub prevention_next_instances: u32,
    /// The player-side sibling of `PermanentView::prevention_source_names`.
    #[serde(default)]
    pub prevention_source_names: Vec<String>,
    /// CR 615 — true when a blanket "prevent all damage that would be dealt to
    /// you" static (Glacial Chasm) shields this player from *all* damage this
    /// turn. Distinct from `has_prevention_shield` (a partial / next-N shield).
    /// Surfaced so UIs can show a full-immunity badge.
    #[serde(default)]
    pub damage_fully_prevented: bool,
    /// CR 614.9 — the permanent this player's incoming damage is redirected to
    /// (Palisade Giant, Turn the Tables' combat-only redirect), with its name
    /// for display. `None` when nothing is redirecting.
    #[serde(default)]
    pub damage_redirect_to: Option<(CardId, String)>,
    /// CR 700.5 — this player's devotion to each color, ordered W, U, B, R,
    /// G (the count of mana symbols of that color among the mana costs of
    /// permanents they control). Surfaced so UIs can show a devotion readout
    /// for Theros decks (Nyx gods, Nykthos, Gray Merchant).
    #[serde(default)]
    pub devotion: [u32; 5],
    /// CR 701.19 — true when the viewer may see this player's whole hand,
    /// either because they looked at it (Thought Prison) or because a static
    /// reveals it (Telepathy). Lets a UI badge the hand rather than leaving
    /// the player to guess why the cards are face up.
    #[serde(default)]
    pub hand_revealed_to_viewer: bool,
    /// CR 726 — true when this player is the monarch. Surfaced so UIs can
    /// show a crown on the monarch's portrait.
    #[serde(default)]
    pub is_monarch: bool,
    /// CR 727 — true when this player has the initiative. Surfaced so UIs can
    /// badge whoever is running the Undercity.
    #[serde(default)]
    pub has_initiative: bool,
    /// CR 700.6 — true when this player has the city's blessing (Ascend).
    /// Surfaced so UIs can show a "blessed" badge.
    #[serde(default)]
    pub has_city_blessing: bool,
    /// CR 303.4a — names of the Auras enchanting this PLAYER (the Curse cycle,
    /// Psychic Possession). Player-anchored Auras don't sit on any permanent,
    /// so the HUD needs its own listing.
    #[serde(default)]
    pub enchanted_by: Vec<String>,
    /// CR 119.7 — true when this player can't gain life right now (Sunspine
    /// Lynx, Erebos, Sulfuric Vortex). Surfaced so UIs can warn the player.
    #[serde(default)]
    pub cannot_gain_life: bool,
    /// True when this player can't cast noncreature spells for the rest of the
    /// turn (Aurelia's Fury, Ranger-Captain of Eos). Surfaced so UIs can grey
    /// out noncreature cards in hand.
    #[serde(default)]
    pub cant_cast_noncreature: bool,
    /// Angelic Arbiter's pair, resolved per viewer: this player has already
    /// attacked this turn and so can't cast, or has already cast and so can't
    /// attack. Surfaced so a UI can explain the lock instead of just rejecting
    /// the action.
    #[serde(default)]
    pub arbiter_cant_cast: bool,
    #[serde(default)]
    pub arbiter_cant_attack: bool,
    /// Mana Maze — colours no player may cast this turn (the last cast
    /// spell's colours) while such a lock is on the battlefield. Empty when
    /// nothing locks casting. Surfaced so a UI can grey out the hand instead
    /// of just rejecting the cast.
    #[serde(default)]
    pub locked_cast_colors: Vec<crate::mana::Color>,
    /// Cease-Fire — short labels for the turn-scoped filtered cast locks on
    /// this seat ("creature", "artifact", …), so a UI can explain a rejected
    /// cast instead of just refusing it. Empty when nothing is locked.
    #[serde(default)]
    pub locked_cast_kinds: Vec<String>,
    /// Abeyance — true while this seat can't activate abilities that aren't
    /// mana abilities. Turn-scoped;
    #[serde(default)]
    pub nonmana_abilities_locked: bool,
    /// Winding Canyons — true while this seat may cast creature spells as
    /// though they had flash.
    #[serde(default)]
    pub creature_flash_this_turn: bool,
    /// Bösium Strip — true while this seat may cast the top instant/sorcery of
    /// its graveyard.
    #[serde(default)]
    pub graveyard_top_castable: bool,
    /// True when this player's life total can't change this turn (Flare of
    /// Fortitude) — both gain and loss are dropped. Surfaced so UIs can show
    /// the life total is frozen.
    #[serde(default)]
    pub life_locked: bool,
    /// CR 702.11 — true when this player has hexproof from a static effect
    /// (Aegis of the Gods, Leyline of Sanctity, Solitary Confinement's shroud).
    /// Surfaced so UIs can flag that opponents can't target the player.
    #[serde(default)]
    pub has_hexproof: bool,
    /// CR 801.2 — false when a limited range of influence puts this seat
    /// outside the viewer's reach: the viewer can't target it, attack it, or
    /// affect it, so the client greys it out. Always true in an unlimited game.
    #[serde(default = "default_true")]
    pub in_your_range: bool,
    /// CR 903.10a — combat damage this player has been dealt by each
    /// individual commander, one entry per source commander that has hit
    /// them. 21 from a *single* commander is a loss, so each entry is tracked
    /// (and shown) separately rather than summed. Empty outside Commander
    /// games.
    #[serde(default)]
    pub commander_damage_taken: Vec<CommanderDamageEntry>,
    /// Team id this seat belongs to (`GameState::team_of`). In free-for-all
    /// formats each team is a singleton equal to the seat number; in team
    /// formats (Two-Headed Giant, Star) seats sharing a team share this id.
    /// Lets the client seat teammates together. An old snapshot reads 0
    /// everywhere, and the client then falls back to seat-order seating.
    #[serde(default)]
    pub team: usize,
    /// Their role in a game of Kingdoms, where this viewer knows it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<crate::kingdoms::Role>,
    /// CR 809: the emperor of that team, which is out of the game with them.
    #[serde(default)]
    pub emperor: bool,
    /// CR 309 — the dungeon this player is currently in, as
    /// `(dungeon name, current room name)`. `None` between dungeons.
    /// Surfaced so the client can show a venture chip.
    #[serde(default)]
    pub dungeon: Option<(String, String)>,
    /// CR 701.49d — dungeons this player has completed this game.
    #[serde(default)]
    pub dungeons_completed: u32,
    /// Innistrad "Coven" — true when this player controls three or more
    /// creatures with different powers, so coven-gated abilities are online.
    /// Surfaced so UIs can show a "Coven" badge and light up coven payoffs.
    #[serde(default)]
    pub coven_active: bool,
    /// CR 700.13 — true if this player has committed a crime this turn, so the
    /// client can light up crime-matters payoffs.
    #[serde(default)]
    pub committed_crime_this_turn: bool,
    /// LCI Descend — the number of permanent cards in this player's graveyard.
    /// Surfaced so the client can show a "Descend N" chip and light up the
    /// descend-N / fathomless-descent payoffs.
    #[serde(default)]
    pub descend_count: u32,
    /// CR 700.11 — how many times this player descended *this turn* (permanent
    /// cards entering their graveyard). Distinct from `descend_count` (a
    /// graveyard total); lets the client show a "descended N×" pulse for
    /// per-turn payoffs (The Mycotyrant).
    #[serde(default)]
    pub descended_this_turn_count: u32,
    /// CR 701.54 — how many times the Ring has tempted this player (0–4). `0`
    /// means The Ring is dormant; the client shows a "The Ring ×N" chip
    /// otherwise.
    #[serde(default)]
    pub ring_temptations: u32,
    /// CR 701.54a — this seat's current Ring-bearer (validated; `None` when
    /// the designated creature has left or changed control). Lets the client
    /// flag the bearer.
    #[serde(default)]
    pub ring_bearer: Option<CardId>,
    /// EOE Void — true when this seat's Void condition is met (a nonland
    /// permanent left the battlefield this turn, or this seat warped a spell
    /// this turn). Lets the client light up Void-matters payoffs with a "✦
    /// Void" chip.
    #[serde(default)]
    pub void_active: bool,
    // Ability-word conditions this seat currently meets, so the client can
    // show badges and light up the matching payoffs.
    /// Threshold (7+ cards in graveyard).
    #[serde(default)]
    pub threshold_active: bool,
    /// Metalcraft (control 3+ artifacts).
    #[serde(default)]
    pub metalcraft_active: bool,
    /// Ferocious (control a creature with power 4+).
    #[serde(default)]
    pub ferocious_active: bool,
    /// Hellbent (no cards in hand).
    #[serde(default)]
    pub hellbent_active: bool,
    /// Formidable (creatures you control total power 8+).
    #[serde(default)]
    pub formidable_active: bool,
    /// Maze's End — when this seat controls a Maze's End, the number of Gates
    /// they control with different names (win at 10). `None` when they control
    /// no Maze's End, so the client shows a "Gates N/10" win-progress chip only
    /// for players actually pursuing it.
    #[serde(default)]
    pub mazes_end_gate_progress: Option<u32>,
}

/// One source-commander's combat-damage tally against a player (CR 903.10a).
/// Lethal at 21 from a single commander, so the UI surfaces each source's
/// running total separately.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommanderDamageEntry {
    /// Display name of the commander dealing the damage.
    pub source_name: String,
    /// Seat that owns the source commander (for the HUD's seat-colour cue).
    pub source_seat: usize,
    /// Combat damage this commander has dealt the player so far.
    pub amount: u32,
    /// The source commander's `CardId`, so the client can match a tally to
    /// the commander permanent / command-zone card it hovers (partners share
    /// an owner, so `source_seat` alone can't). `None` only in snapshots from
    /// before the field existed.
    #[serde(default)]
    pub source_id: Option<CardId>,
}

/// A single hand-slot entry. `Hidden` for cards the viewer isn't entitled to
/// see (typical opponent cards); `Known` when a reveal, or ownership of the
/// hand, grants visibility.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum HandCardView {
    Known(KnownCard),
    Hidden { id: CardId },
}

impl HandCardView {
    pub fn id(&self) -> CardId {
        match self {
            HandCardView::Known(k) => k.id,
            HandCardView::Hidden { id } => *id,
        }
    }
}

fn default_true() -> bool {
    true
}

/// What the other ways to cast a card take now, as [`KnownCard::price`] says it of the plain one.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WayPrices {
    pub bestow: Option<ManaCost>,
    pub prototype: Option<ManaCost>,
    pub adventure: Option<ManaCost>,
    /// Exiling it foretold, not casting it afterwards.
    pub foretell: Option<ManaCost>,
    pub plot: Option<ManaCost>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KnownCard {
    pub id: CardId,
    pub name: String,
    pub cost: ManaCost,
    /// What casting it from where it is, for its mana cost, takes now where that isn't `cost`: taxes, discounts and a commander's tax in
    /// it, those that go by its targets left out.
    #[serde(default)]
    pub price: Option<ManaCost>,
    #[serde(default)]
    pub way_prices: WayPrices,
    pub card_types: Vec<CardType>,
    pub needs_target: bool,
    /// True when the slot-0 target pick may be declined ("up to N targets"
    /// / "any number of targets" — `ApplyToTargets { min_targets: 0 }`).
    /// The client may submit the cast with no target.
    #[serde(default)]
    pub target_optional: bool,
    /// True if this card has an `alternative_cost` (Force of Will / Force of
    /// Negation pitch, Solitude evoke). Drives the client's right-click
    /// "Cast for alt cost" menu entry.
    #[serde(default)]
    pub has_alternative_cost: bool,
    /// True when the alternative cost requires exiling a card from hand (a
    /// pitch cost — Force of Will/Negation). When `false`, the alt cost is a
    /// plain alternative (Surge/Awaken/Emerge/Spectacle/Overload) and the
    /// client can offer a single "Cast for alt cost" button submitting
    /// `pitch_card: None`.
    #[serde(default)]
    pub alt_cost_needs_pitch: bool,
    /// Pre-rendered alternative-cost mana label (e.g. "{1}{R}"). Empty string
    /// when `has_alternative_cost == false`. Used by the client's alt-cast
    /// modal header.
    #[serde(default)]
    pub alt_cost_label: String,
    /// CR 118.9a — this hand card has two alternative costs to choose from:
    /// its printed one and one a permanent grants it (Henzie's blitz on a
    /// dash creature, Kentaro's {X} on an evoke one). `[printed, granted]`,
    /// each named by its mechanic where it has one ("Dash {2}{R}"); the
    /// printed one is cast with `CastSpellAlternative`, the granted one with
    /// `CastSpellGrantedAlternative`. `None` when there is at most one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alt_cost_choice: Option<[String; 2]>,
    /// False when the alternative cost is condition-gated and the gate
    /// currently fails (Prowl with no tribal connect, Archive Trap with no
    /// opponent search this turn, not-your-turn pitch costs on your turn).
    /// Lets the client grey out the alt-cast entry instead of offering a
    /// cast the server will reject. Meaningful only when
    /// `has_alternative_cost`; defaults to `true`.
    #[serde(default = "default_true")]
    pub alt_cost_available: bool,
    /// MDFC back-face name, if any (e.g. Blightstep Pathway → "Searstep
    /// Pathway"). Drives the client's right-click flip on hand cards: when
    /// `Some`, right-click toggles the card's hand visual to the back face
    /// and a subsequent left-click submits `PlayLandBack` instead of
    /// `PlayLand`.
    #[serde(default)]
    pub back_face_name: Option<String>,
    /// Whether the back face's effect takes a target. `needs_target`
    /// describes the *front* face only, so a flipped-MDFC cast must consult
    /// this flag to know whether to arm the targeting cursor before
    /// submitting `CastSpellBack`. `false` when there is no back face.
    #[serde(default)]
    pub back_needs_target: bool,
    /// True if this card has `Keyword::Cycling(cost)`. Drives the client's
    /// "Cycle" hand action — when true, the client can submit
    /// `GameAction::Cycle` to discard-and-draw at the cycling cost (rendered
    /// as `cycling_cost_label` for the UI).
    #[serde(default)]
    pub has_cycling: bool,
    /// Pre-rendered cycling cost label (e.g. "{1}{U}"). Empty string when
    /// `has_cycling == false`. Used by the client to render the cycle
    /// activation hint.
    #[serde(default)]
    pub cycling_cost_label: String,
    /// True if this card has `Keyword::Landcycling(cost, type)` or the
    /// general `Keyword::Typecycling(cost, filter)` (CR 702.29e). Drives the
    /// client's "Landcycle" hand action (`GameAction::Landcycle`): discard +
    /// fetch a matching card.
    #[serde(default)]
    pub has_landcycling: bool,
    /// Pre-rendered landcycling cost label (e.g. "{1}"). Empty when
    /// `has_landcycling == false`.
    #[serde(default)]
    pub landcycling_cost_label: String,
    /// One short description per mode for a "Choose one —" modal spell
    /// (Artistic Process, Charms, the Command cycle, etc.). Drawn from
    /// `Effect::ChooseMode(modes).iter().map(effect_short_text)`. Empty
    /// when the card is non-modal. Drives the client's mode-pick modal:
    /// when non-empty, clicking to cast surfaces the mode list and the
    /// chosen index is threaded into `GameAction::CastSpell.mode`.
    #[serde(default)]
    pub modal_descriptions: Vec<String>,
    /// Parallel to `modal_descriptions`: `true` at index `i` when mode
    /// `i` carries a targeted slot. The client uses this to decide
    /// whether to drop into the existing targeting cursor after the
    /// mode pick or to fire the cast immediately.
    #[serde(default)]
    pub modal_needs_target: Vec<bool>,
    /// Parallel to `modal_descriptions`: `true` at index `i` when mode
    /// `i`'s slot-0 pick may be declined ("up to N targets" inside that
    /// mode — Prismari Charm's "each of one or two targets" is `false`
    /// here since it requires the first target).
    #[serde(default)]
    pub modal_target_optional: Vec<bool>,
    /// CR 715 — for a Saga, its final (highest) chapter number, so the client
    /// can render "Chapter N / final" alongside the lore-counter chip. `None`
    /// for non-Saga cards. The current chapter is the card's Lore counter
    /// count (already surfaced via the generic counter display).
    #[serde(default)]
    pub saga_final_chapter: Option<u32>,
    /// CR 709 — pre-rendered cost label of the split card's right half
    /// (e.g. "{2}{G}"). Empty for non-split cards. Drives the client's
    /// half-picker modal (right-click).
    #[serde(default)]
    pub split_right_cost_label: String,
    /// True when the right half's effect carries a targeted slot.
    #[serde(default)]
    pub split_right_needs_target: bool,
    /// CR 702.165 — true if this card has Gift. Drives the client's right-click
    /// "Cast (promise gift)" affordance, which submits `GameAction::CastGift`.
    #[serde(default)]
    pub has_gift: bool,
    /// The gift's printed label ("a Food" / "a card" / "a tapped Fish"), for the
    /// client's promise prompt. Empty when `has_gift == false`.
    #[serde(default)]
    pub gift_label: String,
    /// True when the gifted (promised) effect carries a targeted slot, so the
    /// client knows to arm the targeting cursor before submitting `CastGift`.
    #[serde(default)]
    pub gift_needs_target: bool,
    /// CR 702.51 — true if this spell has Convoke, printed or granted by a
    /// permanent the viewer controls (Chief Engineer). Tells the client's
    /// helper picker that untapped *creatures* can help pay.
    #[serde(default)]
    pub has_convoke: bool,
    /// CR 702.126 — true if this spell has Improvise, so untapped *artifacts*
    /// can help pay.
    #[serde(default)]
    pub has_improvise: bool,
    /// CR 701.67 — true if this card has a "waterbend {N}" additional cast cost.
    /// Drives the client's right-click "Cast (waterbend)" affordance, which
    /// submits `GameAction::CastSpellWaterbend` with the chosen helpers.
    #[serde(default)]
    pub has_waterbend: bool,
    /// The waterbend amount ({N}); `None` for `waterbend {X}` (the amount is the
    /// chosen X). Lets the client clamp the helper count. Empty when no waterbend.
    #[serde(default)]
    pub waterbend_amount: Option<u32>,
    /// CR 702.183 — true if this card has an Omen half. Drives the client's
    /// right-click "Cast the Omen" affordance (`GameAction::CastOmen`).
    #[serde(default)]
    pub has_omen: bool,
    /// The Omen half's printed name, for the client's prompt/log. Empty when
    /// `has_omen == false`.
    #[serde(default)]
    pub omen_label: String,
    /// True when the Omen effect carries a targeted slot, so the client knows
    /// to arm the targeting cursor before submitting `CastOmen`.
    #[serde(default)]
    pub omen_needs_target: bool,
    /// CR 702.172 Spree / FIN Tiered — one "[cost] — [effect]" label per
    /// additional mode; empty for non-Spree cards. Feeds the client's
    /// mode-pick modal on a `CastSpellSpree` cast.
    #[serde(default)]
    pub spree_mode_labels: Vec<String>,
    /// True for Tiered spells: exactly one mode may be chosen (radio, not
    /// checkboxes).
    #[serde(default)]
    pub spree_single_mode: bool,
    /// CR 722 — for a Station card on the battlefield, the next `{N+}` charge
    /// threshold it hasn't yet reached (so the client can show "Station → N"
    /// progress next to its charge counters). `None` for non-station cards or
    /// once every band is active. Pair with the `Charge` entry in `counters`.
    #[serde(default)]
    pub station_next_threshold: Option<u32>,
    /// CR 722 — current charge-counter count on this Station card (mirror of
    /// `PermanentView.station_charges`), for the client's "N/M" progress chip.
    /// `None` for non-station cards.
    #[serde(default)]
    pub station_charges: Option<u32>,
    /// CR 902.5 — abilities this card can be activated for *from the zone it
    /// is in*: a Vanguard avatar's command-zone abilities, and a hand card's
    /// `from_hand` abilities (Spirit Guides, channel, Sureshot Sower). Empty
    /// for every other card; an entry here is submitted as `ActivateAbility`
    /// rather than a cast.
    #[serde(default)]
    pub zone_abilities: Vec<AbilityView>,
    /// CR 702.106 — the name(s) a hidden-agenda conspiracy secretly chose.
    /// Sent only to its controller while it is face down (CR 315.7), and to
    /// everyone once it is face up. Empty for every other card.
    #[serde(default)]
    pub agenda_names: Vec<String>,
}

/// One activated ability as projected for the client.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AbilityView {
    pub index: usize,
    pub cost_label: String,
    pub effect_label: String,
    pub needs_target: bool,
    /// "Up to one target": it may be activated aimed at nothing.
    #[serde(default)]
    pub target_optional: bool,
    pub is_mana: bool,
    /// True if this ability is flagged "Activate only once each turn" and has
    /// already been used on the current turn — the client can grey out the
    /// button.
    #[serde(default)]
    pub once_per_turn_used: bool,
    /// CR 702.177a — this is an exhaust ability and it has already been
    /// activated on this object, so it can never be activated again. Also set
    /// once a `max_activations_per_turn` ability has hit its cap this turn.
    #[serde(default)]
    pub spent: bool,
    /// True if this ability carries an `ActivatedAbility.condition` gate
    /// (printed "Activate only if …" rider). Clients can show a hint icon
    /// next to the activator. The string is a short human-readable
    /// description of the gate ("≥7 in hand", "after IS-cast this turn",
    /// etc.); empty when no gate is set.
    #[serde(default)]
    pub gate_label: String,
    /// True if the ability has a printed gate AND the gate currently
    /// rejects activation, or a source-level lock (Interdict, Hand to Hand,
    /// Pithing Needle) is suppressing every non-mana activation. `false` means either no gate (always
    /// activatable on cost grounds) or gate currently passes. The
    /// client can grey out the button when this is `true`. Note: this
    /// is a snapshot at view-projection time; the gate can flip between
    /// snapshots (Resonating Lute flips when hand-size crosses 7).
    #[serde(default)]
    pub gate_blocked: bool,
    /// True if this ability is flagged `opponents_only` (CR 602.5 — "Only
    /// your opponents may activate this ability"). The controller's own
    /// client greys it out; an opponent's client surfaces it as activatable.
    /// Detention Vortex.
    #[serde(default)]
    pub opponents_only: bool,
    /// True if this ability is flagged `any_player` (CR 113.3d — "Any player
    /// may activate this ability"). Every seat's client surfaces it, whoever
    /// controls the permanent. Damping Engine.
    #[serde(default)]
    pub any_player: bool,
    /// CR 601.2b — the short text of each mode when the ability's body is
    /// modal (`Effect::ChooseMode`), in mode order. Empty for the
    /// non-modal majority; a client with two or more entries prompts for
    /// the mode and submits it as `GameAction::ActivateAbility.mode`.
    #[serde(default)]
    pub modes: Vec<String>,
}

/// A planeswalker's loyalty ability as visible to the client. Mirrors
/// `LoyaltyAbility` but with pre-rendered labels — the client doesn't
/// need access to the engine's `Effect` enum.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LoyaltyAbilityView {
    pub index: usize,
    /// Raw loyalty cost: positive (+1, +2) or negative (-1, -3, …).
    pub loyalty_cost: i32,
    /// Variable `-X` ability: the player picks X (0..=current loyalty).
    #[serde(default)]
    pub x_cost: bool,
    /// Pre-rendered effect label ("Draw cards", "Destroy permanent", …).
    pub effect_label: String,
    pub needs_target: bool,
    /// "Up to one target": it may be activated aimed at nothing.
    #[serde(default)]
    pub target_optional: bool,
}

/// A library as visible to a specific seat. `size` is always the full count;
/// `known_top` holds any cards the viewer is entitled to see at the top,
/// ordered top-first (populated e.g. after Scry peeks or "look at the top N"
/// effects). Empty means "no visibility beyond the size".
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct LibraryView {
    pub size: usize,
    pub known_top: Vec<KnownCard>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GraveyardCardView {
    pub id: CardId,
    pub name: String,
    #[serde(default)]
    pub card_types: Vec<CardType>,
    #[serde(default)]
    pub mana_cost: crate::mana::ManaCost,
    #[serde(default)]
    pub power: i32,
    #[serde(default)]
    pub toughness: i32,
    /// Flashback cost (CR 702.34) if this card can be cast from the
    /// graveyard via `GameAction::CastFlashback`. `None` otherwise.
    #[serde(default)]
    pub flashback_cost: Option<crate::mana::ManaCost>,
    /// The card's spell needs a target picked at cast time (the hand's
    /// `KnownCard::needs_target`), so a graveyard cast arms the targeting
    /// cursor instead of firing with auto-chosen targets.
    #[serde(default)]
    pub needs_target: bool,
    /// True if this card has Retrace (CR 702.81) and can be recast from
    /// the graveyard via `GameAction::CastRetrace` (cost + discard a land).
    #[serde(default)]
    pub retrace: bool,
    /// Escape (CR 702.138) cost + count of other graveyard cards to exile,
    /// if this card can be cast from the graveyard via
    /// `GameAction::CastEscape`. `None` otherwise.
    #[serde(default)]
    pub escape: Option<(crate::mana::ManaCost, u32)>,
    /// Bestow cost (CR 702.103) if this card can be cast as an Aura via
    /// `GameAction::CastBestow`. `None` otherwise.
    #[serde(default)]
    pub bestow_cost: Option<crate::mana::ManaCost>,
    /// Buyback cost (CR 702.27) if this card can be cast paying buyback via
    /// `GameAction::CastSpellBuyback`. `None` otherwise.
    #[serde(default)]
    pub buyback_cost: Option<crate::mana::ManaCost>,
    /// Disturb cost (CR 702.146) if this card can be cast transformed from
    /// the graveyard via `GameAction::CastDisturb`. `None` otherwise.
    #[serde(default)]
    pub disturb_cost: Option<crate::mana::ManaCost>,
    /// Mayhem cost (CR 702.187) if this card is *currently* castable from the
    /// graveyard via `GameAction::CastMayhem` — i.e. it has a mayhem cost and
    /// its owner discarded it this turn. `None` otherwise.
    #[serde(default)]
    pub mayhem_cost: Option<crate::mana::ManaCost>,
    /// Harmonize cost (CR 702.180) if this card can be cast from the graveyard
    /// via `GameAction::CastHarmonize` (cost reducible by a tapped creature's
    /// power). `None` otherwise.
    #[serde(default)]
    pub harmonize_cost: Option<crate::mana::ManaCost>,
    /// Scavenge cost (CR 702.97) if this creature card can be exiled from the
    /// graveyard for +1/+1 counters — printed (Dreg Mangler) or granted (Varolz).
    /// `None` otherwise. The activation is a sorcery-speed `ActivateAbility`.
    #[serde(default)]
    pub scavenge_cost: Option<crate::mana::ManaCost>,
    /// Its `from_graveyard` activated abilities (unearth, embalm, scavenge,
    /// Grim Repriser's return), printed then granted, each at the
    /// `AbilityView.index` `GameAction::ActivateAbility` takes.
    #[serde(default)]
    pub abilities: Vec<AbilityView>,
}

/// A single card sitting in the shared exile zone. Owners are surfaced so
/// the client can render "exiled by X" / "exiled from Y's library"
/// distinctions; the engine keeps `CardInstance.owner` in sync across
/// zone moves.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExileCardView {
    pub id: CardId,
    pub name: String,
    /// The card's owner (the player to whom the card returns if it
    /// later moves to its owner's hand/library/graveyard).
    pub owner: usize,
    /// If `Some`, the seat that has a `may_play_until` permission on
    /// this exiled card. Lets the client surface a "may play X" badge
    /// on Conspiracy Theorist / Suspend Aggression / Elemental Mascot /
    /// The Dawning Archaic-style exiled-with-permission cards.
    /// `None` for plain exile (no may-play grant).
    #[serde(default)]
    pub may_play_recipient: Option<usize>,
    /// If the may-play grant carries an alternative cast cost (mana value) —
    /// airbend's flat {2} (CR 700.13a), miracle-from-exile, Hostage Taker's
    /// pay-its-cost — the client renders "play for {N}" instead of implying
    /// the card's own cost. `None` when the grant is a free cast.
    #[serde(default)]
    pub may_play_alt_cost: Option<u32>,
    /// Life this card's owner-side controller pays to play it out of exile
    /// under a `PlayExiledWithSourceForLife` grant (Valgavoth, Terror Eater).
    /// `None` when no such grant covers it.
    #[serde(default)]
    pub play_for_life: Option<u32>,
    /// Card's mana value (CMC). Surfaced so the client can render the
    /// cost badge on exile-browser entries without needing the
    /// full CardDefinition. 0 for cards with no cost (lands).
    #[serde(default)]
    pub mana_value: u32,
    /// Whether this card is a token (which would normally be cleaned
    /// up by SBA but may exist transiently). Lets the client style
    /// token entries distinctly.
    #[serde(default)]
    pub is_token: bool,
    /// CR 603.6e — if this card is exiled "until ~ leaves the
    /// battlefield" (Banisher Priest / Oblivion Ring / Brain Maggot),
    /// the `CardId` of the permanent it's linked to. Lets the client draw
    /// a "returns when X leaves" tether. `None` for plain exile.
    #[serde(default)]
    pub exiled_by: Option<CardId>,
    /// CR 702.99 — Cipher: if this exiled card is encoded on a creature, that
    /// creature's `CardId`. Lets the client badge it "encoded on X" and tether
    /// it to the carrier. `None` for plain exile.
    #[serde(default)]
    pub encoded_on: Option<CardId>,
    /// CR 708 — exiled face down (hideaway's hidden card, foretold cards).
    /// The projection masks `name`/`mana_value` for every viewer except the
    /// card's controller.
    #[serde(default)]
    pub face_down: bool,
    /// CR 702.170 — this exiled card is plotted, so its owner may cast it for
    /// free as a sorcery on a later turn. Pair with
    /// `ClientView.castable_plotted` for "castable right now".
    #[serde(default)]
    pub plotted: bool,
    /// CR 716 — this card is in exile after its Adventure half resolved, so its
    /// other half can be cast (or, for a land half, played) from here. Pair
    /// with `ClientView.adventure_exile` for "playable right now".
    #[serde(default)]
    pub on_adventure: bool,
}

/// One battlefield permanent as the viewer sees it, built by
/// `server::view::project_permanent`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PermanentView {
    pub id: CardId,
    pub name: String,
    pub controller: usize,
    pub owner: usize,
    pub card_types: Vec<CardType>,
    pub tapped: bool,
    /// CR 706.8a — die results stored on this permanent (Centaur of
    /// Attention), so the client can render the noted faces.
    #[serde(default)]
    pub stored_die_results: Vec<u8>,
    pub damage: u32,
    /// True if this permanent was dealt damage this turn (distinct from
    /// currently-*marked* `damage`, which clears on heal/regen). Lets the
    /// client precisely highlight "target that was dealt damage this turn"
    /// filters (Needle Drop) instead of every creature.
    #[serde(default)]
    pub dealt_damage_this_turn: bool,
    pub summoning_sick: bool,
    /// Computed power after layer effects (0 for non-creatures).
    pub power: i32,
    /// Computed toughness after layer effects (0 for non-creatures).
    pub toughness: i32,
    /// Base (printed) power from the card definition. Lets clients
    /// flag a card whose computed P/T differs from the card text.
    pub base_power: i32,
    /// Base (printed) toughness from the card definition.
    pub base_toughness: i32,
    /// What moves its P/T off the printed numbers besides counters, by
    /// source ("Glorious Anthem +1/+1", "until end of turn +3/+3") — the
    /// card inspector's breakdown. Empty when only counters (or nothing) do.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pt_shares: Vec<crate::game::PtShare>,
    /// CR 123 — what the stickers on it (and the ability stickers it borrows)
    /// say, in the order they went on.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub stickers: Vec<String>,
    /// The name under its name stickers, when `name` has one: what to look its
    /// art up by.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unstickered_name: Option<String>,
    /// Effective keywords (after layer effects).
    pub keywords: Vec<Keyword>,
    pub counters: Vec<(CounterType, u32)>,
    pub attached_to: Option<CardId>,
    pub is_token: bool,
    /// CR 722 — the next `{N+}` charge threshold this Station card hasn't
    /// reached, for the client's "Station → N" progress hint. `None` for
    /// non-station permanents or once every band is active.
    #[serde(default)]
    pub station_next_threshold: Option<u32>,
    /// CR 722 — current charge-counter count on this Station card, so the
    /// client can render a "N/M" Station progress chip alongside
    /// `station_next_threshold`. `None` for non-station permanents.
    #[serde(default)]
    pub station_charges: Option<u32>,
    /// CR 702.158b — the permanent's sector designation while a space-sculptor
    /// permanent is out ("alpha" / "beta" / "gamma"); `None` otherwise.
    #[serde(default)]
    pub sector: Option<String>,
    /// The sprocket (1-3) this Contraption is on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sprocket: Option<u8>,
    /// Whether this permanent is currently declared as an attacker.
    pub attacking: bool,
    /// CR 509.1b — the attackers this permanent is blocking, in declaration
    /// order. Empty when it isn't a blocker; more than one only for a
    /// `CanBlockAdditional` / `CanBlockAnyNumber` blocker. Exposed so the
    /// client can animate the blocker toward each attacker it blocks.
    #[serde(default)]
    pub blocking_attackers: Vec<CardId>,
    /// Activated abilities visible to the client.
    pub abilities: Vec<AbilityView>,
    /// Loyalty abilities (only populated for planeswalkers).
    #[serde(default)]
    pub loyalty_abilities: Vec<LoyaltyAbilityView>,
    /// CR 606.3 — loyalty activations this planeswalker has left this turn
    /// (accounts for Urza's / Kaito's twice-per-turn riders). `None` for
    /// non-planeswalkers.
    #[serde(default)]
    pub loyalty_uses_remaining: Option<u8>,
    /// Compact one-line summary per triggered ability ("ETB: Draw a
    /// card", "Magecraft: Drain 1", "Dies: Mill 2"), via
    /// `triggered_ability_label`, so the client tooltip shows the printed
    /// trigger text without the full `Effect` tree.
    #[serde(default)]
    pub triggered_ability_labels: Vec<String>,
    /// Compact descriptions of the printed static abilities ("Other Inkling
    /// creatures you control get +2/+2.", "Each opponent can't gain life.",
    /// "Spells you cast that target a creature cost {2} less to cast.").
    /// Pulled straight from `StaticAbility.description` so the client tooltip
    /// can render the printed Oracle wording without the engine threading
    /// `Effect`/`StaticEffect` trees over the wire.
    #[serde(default)]
    pub static_ability_labels: Vec<String>,
    /// Compact "cost: effect" summaries of the permanent's activated
    /// abilities ("{2}{T}: Draw a card", "Sacrifice: Deal 1 damage"). Pulled
    /// from `ActivatedAbility` so the client tooltip can show what a creature
    /// or artifact can *do* without opening the detail panel — the activated
    /// analogue of `triggered_ability_labels`.
    #[serde(default)]
    pub activated_ability_labels: Vec<String>,
    /// True when the permanent has one or more stun counters — a UI hint so
    /// the client can badge stunned permanents without scanning the full
    /// `counters` vec.
    #[serde(default)]
    pub has_stun_counters: bool,
    /// True when a continuous prevention is stopping this permanent from
    /// untapping on its controller's next untap step (CR 502.3 — a
    /// `PreventUntap` static like Plumes of Peace / Winter Orb, or a pending
    /// stun counter). Clients can badge a "won't untap" lock icon. Populated
    /// from `GameState::untap_prevented_by_static`.
    #[serde(default)]
    pub wont_untap: bool,
    /// CR 508.1a — this creature can't attack on its controller's current
    /// turn because it attacked during their last one (Giant Turtle) or is
    /// serving a Wall of Dust ban. Clients badge it so the rejected
    /// declaration is explained before it's made.
    #[serde(default)]
    pub cant_attack_this_turn: bool,
    /// CR 508.1g — generic mana this creature's controller must pay to declare
    /// it as an attacker (Oppressive Rays, Brainwash, Myr Prototype's counter
    /// tax). 0 for the common free attacker; clients show the price before the
    /// declaration rather than after the rejection.
    #[serde(default)]
    pub attack_toll: u32,
    /// True when the permanent has one or more finality counters (CR 122.1h).
    /// Clients can badge with a "→ exile on death" icon so the player knows
    /// the permanent will exile instead of going to the graveyard.
    #[serde(default)]
    pub has_finality_counters: bool,
    /// True when this permanent carries a printed "if it would die, exile it
    /// instead" self-replacement (CR 603-style — Gloomshrieker). Like
    /// `has_finality_counters`, lets clients badge a "→ exile on death" hint,
    /// but for the always-on printed clause rather than a counter. Populated
    /// from `CardDefinition.dies_to_exile`.
    #[serde(default)]
    pub dies_to_exile: bool,
    /// True when the permanent has one or more shield counters (CR 122.1c).
    /// Clients can badge with a "🛡" icon — the shield counter creates a
    /// damage-prevention + destroy-replacement that pops a counter on each
    /// trigger.
    #[serde(default)]
    pub has_shield_counters: bool,
    /// True when an active *protective* prevention shield (CR 615, distinct
    /// from a shield *counter*) shields this permanent from some/all damage
    /// this turn. Excludes the Kill-Suit Cultist "destroy on next damage"
    /// shield — see `doomed_next_damage`.
    #[serde(default)]
    pub has_prevention_shield: bool,
    /// How much damage the protective shields still soak (CR 615.7): the sum
    /// of their remaining points, or `None` when any of them is a blanket
    /// "prevent all damage this turn". Only meaningful while
    /// `has_prevention_shield`. Lets a UI print "prevents 3" instead of a
    /// bare shield badge.
    #[serde(default)]
    pub prevention_remaining: Option<u32>,
    /// Source colors the shields are restricted to (CR 615.7 — Avacyn's
    /// chosen color). Empty when the shields soak any source.
    #[serde(default)]
    pub prevention_source_colors: Vec<crate::mana::Color>,
    /// CR 615.8 — how many "the next time [a source] would deal damage"
    /// shields are up. These soak one whole instance each and are counted
    /// separately from `prevention_remaining`'s point budget.
    #[serde(default)]
    pub prevention_next_instances: u32,
    /// Names of the specific sources the shields are restricted to (CR 615.9
    /// — a Circle of Protection's chosen source). Empty when unrestricted.
    #[serde(default)]
    pub prevention_source_names: Vec<String>,
    /// CR 615.7 — true while all damage this permanent would *deal* is
    /// prevented for the turn (Hallow, Burrenton Forge-Tender's chosen source).
    #[serde(default)]
    pub damage_prevented_as_source: bool,
    /// True when a Kill-Suit Cultist-style shield will *destroy* this
    /// permanent the next time damage would be dealt to it (the damage is
    /// prevented but the creature dies). A danger badge, not protection.
    #[serde(default)]
    pub doomed_next_damage: bool,
    /// True when this creature is goaded (CR 701.38) — a UI hint so the
    /// client can badge it as "must attack."
    #[serde(default)]
    pub goaded: bool,
    /// CR 510.1a — this creature assigns no combat damage for the rest of the
    /// turn (Kukemssa Pirates' price for the stolen artifact, Master of
    /// Cruelties). Without the badge an attack that deals nothing looks like
    /// a bug.
    #[serde(default)]
    pub assigns_no_combat_damage: bool,
    /// CR 702.26 — this permanent has phasing but is pinned in phase
    /// (Spatial Binding), so it won't duck out at its controller's untap step.
    #[serde(default)]
    pub pinned_in_phase: bool,
    /// True when an Oracle en-Vec-style attack mandate names this creature:
    /// on its controller's next turn it must attack if able, and creatures
    /// they control that aren't named can't attack at all. A UI hint so the
    /// client can badge both halves.
    #[serde(default)]
    pub attack_mandated: bool,
    /// True when a mandate covers this creature's controller but does NOT
    /// name it — it simply can't attack on that turn.
    #[serde(default)]
    pub attack_benched: bool,
    /// CR 509.1c — this creature has been conscripted to block a specific
    /// attacker this turn (Crashing Boars, Matsu-Tribe Decoy). A UI hint so
    /// the declare-blockers step shows *why* a block is being forced.
    #[serde(default)]
    pub must_block: bool,
    /// True when this permanent is monstrous (CR 701.37).
    #[serde(default)]
    pub monstrous: bool,
    /// True when this creature is suspected (CR 701.60) — a UI hint so the
    /// client can badge it as "menace + can't block."
    #[serde(default)]
    pub suspected: bool,
    /// True when this creature is renowned (CR 702.112) — a UI hint so the client
    /// can badge it (its Renown trigger has already fired).
    #[serde(default)]
    pub renowned: bool,
    /// MKM — true when this permanent is a Case that has been solved. `None` for
    /// non-Cases; `Some(false)` for an unsolved Case. A UI hint so the client can
    /// badge Cases with their solve state.
    #[serde(default)]
    pub case_solved: Option<bool>,
    /// CR 717.2 — a Class enchantment's current level. `None` for non-Classes.
    /// A UI hint so the client can badge a Class with its level.
    #[serde(default)]
    pub class_level: Option<u8>,
    /// CR 709.5c — a Room's doors as `(name, unlocked)`, left then right.
    /// Empty for non-Rooms. Lets the client badge which doors are open (and
    /// name the locked one it can still pay for) without decoding the
    /// definition.
    #[serde(default)]
    pub room_doors: Vec<(String, bool)>,
    /// True when this permanent is detained (CR 701.35) — a UI hint so the
    /// client can badge it as "can't attack/block/activate."
    #[serde(default)]
    pub detained: bool,
    /// True when this permanent is locked from untapping by another permanent
    /// (Entrancing Lyre) — a UI hint so the client can badge "won't untap."
    #[serde(default)]
    pub untap_locked: bool,
    /// `Some(n)` when this is an Impending permanent (CR 702.183) that still
    /// has `n` time counters — i.e. it isn't a creature yet and becomes one in
    /// `n` of its controller's end steps. Lets the client badge the countdown
    /// instead of just showing a generic non-creature. `None` once it's a
    /// creature (or never had impending).
    #[serde(default)]
    pub impending_counters: Option<u32>,
    /// `Some(n)` when this permanent was cast paying its Squad cost `n` times
    /// (CR 702.157) — the original that minted `n` token copies on ETB. Lets
    /// the client badge "Squad ×n". `None`/0 for plain casts and the copies.
    #[serde(default)]
    pub squad_count: Option<u32>,
    /// True when the permanent's computed power or toughness differs
    /// from its base (printed) values — a UI hint for rendering
    /// modified P/T in a distinct color. Always false for non-creatures.
    #[serde(default)]
    pub pt_modified: bool,
    /// Human-readable mana cost string (e.g. "{2}{W}{B}"). Empty for
    /// tokens and lands. Lets the client render the CMC badge in
    /// tooltips and draft-pick overlays.
    #[serde(default)]
    pub mana_cost_display: String,
    /// Creature subtypes (e.g. ["Human", "Wizard"]). Empty for
    /// non-creatures. Enables client tooltip type-line rendering and
    /// tribal-filter UIs without decoding the full card definition.
    #[serde(default)]
    pub creature_types: Vec<String>,
    /// Ward cost (generic mana) on this permanent, if any. 0 means no Ward.
    #[serde(default)]
    pub ward_cost: u32,
    /// Human-readable Ward description for non-mana Ward costs (Blight,
    /// Collect evidence, Discard, Sacrifice, pay-life-equal-to-power, …), so the
    /// client can show a Ward chip even when `ward_cost` (mana only) is 0.
    /// Empty when the permanent has no Ward or a plain generic-mana Ward.
    #[serde(default)]
    pub ward_label: String,
    /// Mana value (converted mana cost) of the card. Useful for UI display
    /// and for client-side filtering/sorting.
    #[serde(default)]
    pub mana_value: u32,
    /// Whether this permanent is legendary. Surfaced for UI display
    /// (crown icon, gold name border).
    #[serde(default)]
    pub is_legendary: bool,
    /// True when the permanent has one or more +1/+1 counters. Surfaced so
    /// clients can badge boosted creatures with a "+1/+1" overlay without
    /// scanning the full `counters` vec.
    #[serde(default)]
    pub has_plus_one_counters: bool,
    /// True when the permanent has one or more -1/-1 counters. Surfaced so
    /// clients can badge damaged creatures with a "-1/-1" overlay without
    /// scanning the full `counters` vec.
    #[serde(default)]
    pub has_minus_one_counters: bool,
    /// Total number of counters on this permanent (sum across all counter
    /// types). Surfaced for client UIs that want a single counter-count badge
    /// (e.g. on planeswalkers and Sagas).
    #[serde(default)]
    pub total_counter_count: u32,
    /// Per-keyword counter map for CR 122.1b keyword counters (flying, first
    /// strike, deathtouch, trample, lifelink, haste, vigilance, reach, …).
    /// Surfaced so a client tooltip can render "+1 flying counter", "+2 first
    /// strike counters" etc. alongside the existing +1/+1 / shield / finality
    /// / stun highlights.
    #[serde(default)]
    pub keyword_counters: Vec<(Keyword, u32)>,
    /// Number of shield counters on this permanent. Each shield counter
    /// absorbs one damage event or one destroy event (CR 122.1c) and is then
    /// consumed. Surfaced so the client tooltip can render "🛡 ×N (absorbs N
    /// events)" instead of the binary "shielded". 0 when no shields.
    #[serde(default)]
    pub shield_counter_count: u32,
    /// Number of stun counters on this permanent. Each stun counter causes
    /// the next untap to be skipped (CR 122.1d) and is then consumed.
    /// Surfaced so the client tooltip can render "stunned ×N" (skips N untap
    /// steps). 0 when not stunned.
    #[serde(default)]
    pub stun_counter_count: u32,
    /// Number of finality counters on this permanent. One or more finality
    /// counters redirect graveyard moves to exile (CR 122.1h); the redirect
    /// is single-event-per-counter so multiple finality counters chain.
    /// Surfaced for symmetry with shield/stun counts.
    #[serde(default)]
    pub finality_counter_count: u32,
    /// Number of regeneration shields on this permanent (CR 701.15). Each
    /// shield replaces the next destruction this turn with a tap + heal +
    /// remove-from-combat. Transient (cleared at cleanup); surfaced so the
    /// client can badge a "regen-shielded" creature.
    #[serde(default)]
    pub regeneration_shields: u32,
    /// CR 701.19 — this permanent can't be regenerated for the rest of the
    /// turn, so any shields it carries are inert (Rage of Purphoros). Surfaced
    /// so the client doesn't promise a save the shield can no longer make.
    #[serde(default)]
    pub cant_regenerate: bool,
    /// This permanent's activated abilities can't be activated for the rest of
    /// the turn (Interdict), or at all right now because a combat-wide lock is
    /// up (Hand to Hand). Surfaced so the client can grey the ability menu out
    /// instead of letting a click bounce off the server.
    #[serde(default)]
    pub abilities_locked: bool,
    /// CR 601.2c — this permanent is a Flagbearer, so an opponent choosing
    /// targets must choose it if able (Standard Bearer, Coalition Flag).
    /// Surfaced so the client can explain a rejected target.
    #[serde(default)]
    pub is_flagbearer: bool,
    /// True when this permanent is an Equipment that carries an equip ability
    /// (`Keyword::Equip`). Lets the client offer the "equip" action (CR
    /// 702.6) on the permanent without decoding its keyword list.
    #[serde(default)]
    pub equippable: bool,
    /// "Equip {2}", for its row in the ability menu. Empty when it has none.
    #[serde(default)]
    pub equip_label: String,
    /// Cheaper alternate equip cost usable when the target is a creature
    /// token ("Equip creature token {1}" — Team Pennant). `None` for
    /// ordinary Equipment. Lets the client show the split cost and offer
    /// the equip action when only the token cost is affordable.
    #[serde(default)]
    pub equip_token_cost: Option<crate::mana::ManaCost>,
    /// Crew cost (required total power, CR 702.122) when this permanent is a
    /// Vehicle with `Keyword::Crew(N)`. 0 means not crewable. Lets the client
    /// offer the "crew" action.
    #[serde(default)]
    pub crew_value: u32,
    /// CR 702.171 — total power needed to saddle this Mount; 0 when it
    /// isn't a Mount. The client's crew/saddle picker needs the threshold
    /// to tell the player when their ticked creatures are enough.
    #[serde(default)]
    pub saddle_value: u32,
    /// CR 702.152 — this Equipment can be reconfigured (attach/unattach at
    /// sorcery speed) by its controller.
    #[serde(default)]
    pub reconfigurable: bool,
    /// CR 702.122b/702.171c — extra power this creature contributes when
    /// crewing a Vehicle or saddling a Mount, beyond its real power
    /// (Cloudspire Captain, Deathless Pilot). 0 for the common case; lets the
    /// client badge "crews as +N".
    #[serde(default)]
    pub crew_power_bonus: i32,
    /// True while this Mount is saddled (CR 702.171 — "saddled until end of
    /// turn"). Lets the client badge the Mount so the player can see that its
    /// "attacks while saddled" riders are armed this combat.
    #[serde(default)]
    pub saddled: bool,
    /// Number of creatures that have crewed this Vehicle this turn (CR 702.9).
    /// Lets the client badge crew-count payoffs (Luxurious Locomotive's "a
    /// Treasure for each creature that crewed it this turn").
    #[serde(default)]
    pub crewed_count: u32,
    /// True when this creature's marked damage is already lethal (≥ its
    /// current toughness) and it isn't indestructible — i.e. it will die at
    /// the next state-based-action check. Lets the client grey out / flag
    /// doomed creatures during combat-damage preview without recomputing
    /// toughness.
    #[serde(default)]
    pub marked_lethal: bool,
    /// The card name this permanent has chosen (CR 201.3 — Pithing Needle,
    /// Phyrexian Revoker). Lets the client badge "naming: <X>" and grey out
    /// the suppressed source's activated abilities. `None` for the common
    /// case.
    #[serde(default)]
    pub named_card: Option<String>,
    /// The color chosen as this permanent entered (Coldsteel Heart-style mana
    /// rocks). Lets the client badge "{T}: Add <color>". `None` for the common
    /// case.
    #[serde(default)]
    pub chosen_color: Option<crate::mana::Color>,
    /// The creature type chosen as this permanent entered (Cavern of Souls,
    /// Metallic Mimic, Adaptive Automaton, Patchwork Banner). Lets the client
    /// badge "naming: <Type>" so the chosen-type anthem / uncounterable /
    /// enters-with-counter rider is legible. `None` for the common case.
    #[serde(default)]
    pub chosen_creature_type: Option<String>,
    /// CR 614 — the persistent mode chosen as this permanent entered (the
    /// Tarkir Siege cycle's Abzan/Mardu/… pick). Lets the client badge "mode:
    /// <label>" so which arm of a two-mode enchantment is active is legible.
    /// `None` for cards without a mode choice.
    #[serde(default)]
    pub chosen_mode_label: Option<String>,
    /// Names of the Auras / Equipment / Fortifications attached to this
    /// permanent (CR 303 / 301). Lets the client list "Enchanted/Equipped by:
    /// …" in the tooltip without scanning the whole battlefield.
    #[serde(default)]
    pub attachments: Vec<String>,
    /// CR 301.5 / 303 — for an Aura/Equipment permanent, the name of the
    /// creature it's attached to (its host), so the client can show
    /// "Equipping: …" / "Enchanting: …" without a battlefield scan. `None`
    /// for unattached permanents and non-attachments.
    #[serde(default)]
    pub attached_to_name: Option<String>,
    /// CR 303.4a — the seat this Aura enchants, when it enchants a player
    /// rather than a permanent.
    #[serde(default)]
    pub attached_to_player: Option<usize>,
    /// For a token, the name of the permanent whose ability created it
    /// (`CardInstance.created_by`), so the tooltip can say what a
    /// counter-scaled token is keyed to (Saproling Burst). `None` once the
    /// creator has left the battlefield, and for non-tokens.
    #[serde(default)]
    pub created_by_name: Option<String>,
    /// CR 702.95 — the `CardId` of this creature's Soulbond partner, if it's
    /// paired. Lets the client draw a pairing link / badge "Soulbonded with …"
    /// in the tooltip without scanning the battlefield. `None` for the common
    /// (unpaired) case.
    #[serde(default)]
    pub soulbond_partner: Option<CardId>,
    /// CR 715 — for a Saga, its final (highest) chapter number. With the Lore
    /// counter count (in `counters`) the client renders "Chapter N / final".
    /// `None` for non-Sagas.
    #[serde(default)]
    pub saga_final_chapter: Option<u32>,
    /// True when this permanent is a double-faced card (it has an other
    /// face). Lets the client badge it with a flip icon.
    #[serde(default)]
    pub has_other_face: bool,
    /// CR 712 — true when this DFC permanent is currently showing its back
    /// face (transformed). With `has_other_face`, the client can render a "⭯
    /// transformed" indicator.
    #[serde(default)]
    pub transformed: bool,
    /// CR 708 — true when this permanent is on the battlefield face down
    /// (morph / manifest). The client renders a generic 2/2 card back.
    #[serde(default)]
    pub face_down: bool,
    /// CR 708.2 — for a face-down permanent the viewer is allowed to look at
    /// (their own), the real card's name; `None` for opponents' face-down
    /// permanents and all face-up permanents. Lets the controller's client
    /// label its own morph/manifest while keeping it hidden from opponents.
    #[serde(default)]
    pub face_down_name: Option<String>,
    /// SOS Prepare — the inset prepare spell's name, when this permanent
    /// is a preparation card. With a Prepared counter in `counters` and
    /// the id in `ClientView::prepare_castable`, the client offers
    /// "Cast <name>" on right-click. `None` for non-preparation cards.
    #[serde(default)]
    pub prepare_spell_name: Option<String>,
    /// Pre-rendered prepare-spell mana cost (e.g. "{1}{G}"). Empty when
    /// `prepare_spell_name` is `None`.
    #[serde(default)]
    pub prepare_cost_label: String,
    /// Whether the prepare spell's effect takes a target, so the client
    /// knows to arm the targeting cursor before submitting
    /// `CastPrepareSpell`. `false` when there is no prepare spell.
    #[serde(default)]
    pub prepare_needs_target: bool,
    /// SOS Prepare — the inset spell's "Choose one —" modes, pre-rendered
    /// like `KnownCard.modal_descriptions`. Empty for a non-modal spell.
    #[serde(default)]
    pub prepare_modes: Vec<String>,
    /// Per-mode "does this mode take a target" flags, parallel to
    /// [`prepare_modes`](Self::prepare_modes).
    #[serde(default)]
    pub prepare_mode_needs_target: Vec<bool>,
    /// CR 708.7 — pre-rendered turn-up cost for a face-down permanent the
    /// viewer controls (its Morph / Megamorph / Disguise cost, or a
    /// manifested creature card's own cost, with every surcharge and
    /// discount already folded in). `None` when the permanent isn't the
    /// viewer's face-down permanent, or can't be turned face up at all.
    #[serde(default)]
    pub turn_up_cost_label: Option<String>,
    /// Computed creature subtypes after layer effects (so a creature turned
    /// into a 0/1 Fish by Ichthyomorphosis shows as a Fish, and a granted
    /// Changeling shows every type). Empty for noncreatures.
    #[serde(default)]
    pub creature_subtypes: Vec<CreatureType>,
    /// True when a continuous effect has stripped all of this permanent's
    /// abilities (CR 613.1f — Ichthyomorphosis, Heliod's Punishment, Turn to
    /// Frog). A UI hint so clients can badge "abilities removed".
    #[serde(default)]
    pub lost_all_abilities: bool,
    /// Computed colors after layer-5 effects (so a creature turned blue by
    /// Turn to Frog / Snakeform shows as blue). Empty = colorless. Lets the
    /// client surface a "now [color]" line when it differs from the printed
    /// card.
    #[serde(default)]
    pub colors: Vec<crate::mana::Color>,
    /// CR 700.9 — "modified": this permanent has one or more counters, is
    /// equipped, or is enchanted by an Aura its controller controls. Distinct
    /// from `pt_modified` (which only tracks a P/T change). Surfaced so the
    /// client can badge modified creatures — the "modified-matters" payoffs
    /// (Guardian of the Forgotten, Envoy of the Ancestors, Obstinate Gargoyle,
    /// Expanding Ooze) read this.
    #[serde(default)]
    pub modified: bool,
    /// CR 508.1a — true when this creature may attack even though it has
    /// Defender, because its controller has a permission-granting effect
    /// (High Alert / Assault Formation's team static, or a per-card grant).
    /// Surfaced so the client's attacker-eligibility checks and Attack-All
    /// panel offer Walls that can legally swing.
    #[serde(default)]
    pub can_attack_despite_defender: bool,
    /// CR 701.15 — the seats that goaded this creature, in goad order. A
    /// goaded creature must attack each combat if able, and must attack a
    /// player *other than* each goader if able (CR 701.38b), so in a pod the
    /// client needs *who*, not just the `goaded` flag, to say which seats it
    /// is steered away from. Empty when not goaded.
    #[serde(default)]
    pub goaded_by: Vec<usize>,
    /// CR 508.1b — what this creature is attacking (a player, planeswalker or
    /// battle) while it is a declared attacker; `None` otherwise. With three
    /// opponents `attacking` alone can't say which of them is under fire.
    #[serde(default)]
    pub attack_target: Option<crate::game::AttackTarget>,
    /// CR 506.2 — the defending player this attacker's `attack_target`
    /// belongs to (the player itself, a planeswalker's controller, a battle's
    /// protector). `None` when not attacking.
    #[serde(default)]
    pub defending_player: Option<usize>,
    /// CR 310.9 — a battle's protector: the player who defends it, so the
    /// seat an attack on it is aimed at (CR 508.4). `None` for a non-battle.
    #[serde(default)]
    pub protected_by: Option<usize>,
}

impl PermanentView {
    pub fn is_land(&self) -> bool {
        self.card_types.contains(&CardType::Land)
    }

    pub fn is_creature(&self) -> bool {
        self.card_types.contains(&CardType::Creature)
    }

    pub fn is_planeswalker(&self) -> bool {
        self.card_types.contains(&CardType::Planeswalker)
    }
}

/// One item on the stack, as visible to a specific seat. `Hidden` covers
/// face-down spells (e.g. Morph) that reveal only to their caster; `Known`
/// otherwise.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum StackItemView {
    Known(KnownStackItem),
    Hidden { source: CardId, controller: usize },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum StackItemKind {
    /// A spell cast by `controller`. The viewer typically wants to
    /// hold priority on these so they can respond with a counter.
    Spell,
    /// A triggered or activated ability waiting to resolve. Triggers
    /// from your own permanents are mostly bookkeeping (Tireless
    /// Tracker investigate, Goldspan Dragon attack draw, etc.) — UIs
    /// can auto-pass priority on them to keep the flow snappy.
    Trigger,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KnownStackItem {
    /// Printed effect on target zero, before prevention or replacement.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_label: Option<String>,
    pub source: CardId,
    pub controller: usize,
    pub name: String,
    /// Slot 0's target. A trigger reports only real targets (CR 115.1), not a
    /// referent bound in its slot (Ward's "that spell"): see
    /// `server::view::trigger_view_targets`.
    pub target: Option<Target>,
    /// Additional targets (slots 1+) for multi-target spells/abilities —
    /// divided-damage burn (Forked Bolt, Crackle with Power), Snow Day,
    /// "choose one or both" modes. Lets the client draw a targeting arrow to
    /// *every* target, not just slot 0. Empty for single-target items;
    #[serde(default)]
    pub additional_targets: Vec<Target>,
    /// Whether this stack item is a `Spell` (caster cast a card) or a
    /// `Trigger` (an ability fired). Defaults to `Trigger` for older views.
    #[serde(default = "default_stack_item_kind")]
    pub kind: StackItemKind,
}

fn default_stack_item_kind() -> StackItemKind {
    StackItemKind::Trigger
}

fn default_divide_noun() -> String {
    "damage".into()
}

/// Serde default for `PlayerView.max_hand_size` — the normal seven-card cap,
/// matching the engine-side default for pre-`max_hand_size` snapshots.
fn default_max_hand_size_view() -> Option<usize> {
    Some(crate::player::DEFAULT_MAX_HAND_SIZE)
}

fn default_view_starting_life() -> i32 {
    20
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PendingDecisionView {
    /// The seat that answers: the player asked, or who controls them (CR
    /// 724.5).
    pub acting_player: usize,
    /// `Some` when the viewer is entitled to see the decision specifics
    /// (typically: the viewer is the acting player). `None` when the viewer
    /// is a spectator who should only know that some other seat is deciding.
    pub decision: Option<DecisionWire>,
    /// True when the decision is gathering input for a *replay* of a cast or
    /// activation that hasn't paid anything yet, so the acting player may
    /// back out with `DecisionAnswer::CancelAction`.
    #[serde(default)]
    pub cancellable: bool,
    /// The card whose spell or ability is asking (a resolving spell, a
    /// trigger, an activated ability), for the acting player only: a prompt
    /// read "Scry 3" or "Choose a color" without saying which card asked.
    /// `None` for the turn's own asks (mulligan, cleanup discard, legend
    /// rule) and for a face-down spell. [`PendingDecision::source_card_name`].
    ///
    /// [`PendingDecision::source_card_name`]: crate::game::PendingDecision::source_card_name
    #[serde(default)]
    pub source_name: Option<String>,
}

// ── Wire-side mirrors of engine types with static-string fields ─────────────

/// Mirror of [`Decision`] using owned strings. Engine `&'static str` card
/// names are copied to `String` at projection time.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum DecisionWire {
    ChooseTarget {
        source: CardId,
        legal: Vec<Target>,
        /// Printed name of the source card (e.g. "Ascendant Dustspeaker"),
        /// from `Decision::ChooseTarget.source_name`, so the client's trigger
        /// prompt shows "<name> — <desc>". Empty when the source can't be
        /// resolved.
        #[serde(default)]
        source_name: String,
        /// Short human-readable rendering of the trigger's effect
        /// (e.g. "exile target card from a graveyard"). May be empty
        /// when the effect's shape isn't covered by `effect_short_text`.
        #[serde(default)]
        description: String,
        /// True when the pick may be declined ("up to N targets") — the
        /// client should offer a Skip/Done control and answer
        /// `DecisionAnswer::DeclineTarget`.
        #[serde(default)]
        optional: bool,
        /// True for the cast-time extra-slot suspend of a multi-target spell
        /// (`ResumeContext::CastExtraTargetPick`). The client folds the answer
        /// into the cast action it is holding for manual mana payment; without
        /// that, a `ManualTapRequired` bounce re-poses this prompt on every
        /// mana tap. Structural rather than a match on `description`, which
        /// broke the moment the prompt learned to name its slot.
        #[serde(default)]
        extra_cast_slot: bool,
    },
    ChooseMode {
        source: CardId,
        num_modes: usize,
        /// Short rendering of each mode so the client can label its buttons;
        /// empty for legacy senders (client falls back to "Mode N").
        #[serde(default)]
        mode_texts: Vec<String>,
    },
    ChooseColor {
        source: CardId,
        legal: Vec<Color>,
    },
    Scry {
        player: usize,
        cards: Vec<(CardId, String)>,
        #[serde(default)]
        mode: crate::decision::ScryMode,
    },
    Discard {
        player: usize,
        count: u32,
        hand: Vec<(CardId, String)>,
    },
    SearchLibrary {
        player: usize,
        candidates: Vec<(CardId, String)>,
        /// Picks the engine will accept; `None` = every candidate. UIs grey
        /// out candidates not in this set (Impulse reveals, "different
        /// names" searches).
        #[serde(default)]
        eligible: Option<Vec<CardId>>,
        /// Whose library the cards are in, when they are in one; a card put
        /// from a hand or a graveyard is asked for the same way.
        #[serde(default)]
        library_of: Option<usize>,
        /// They are the cards on top of it, looked at, not found in a search.
        #[serde(default)]
        from_top: bool,
    },
    OptionalTrigger {
        source: CardId,
        description: String,
    },
    PutOnLibrary {
        player: usize,
        count: usize,
        hand: Vec<(CardId, String)>,
        /// On the bottom of it: the cards a mulligan owes. Everything else
        /// (Brainstorm) puts them on top.
        #[serde(default)]
        bottom: bool,
    },
    Mulligan {
        player: usize,
        hand: Vec<(CardId, String)>,
        mulligans_taken: usize,
        /// IDs of in-hand Serum-Powder-style mulligan helpers. The client
        /// renders one button per ID alongside the standard Keep/Mulligan
        /// pair; clicking sends `DecisionAnswer::SerumPowder(id)`.
        serum_powders: Vec<CardId>,
        /// Cards a keep puts on the bottom, now and after one more mulligan
        /// (CR 103.5; the first is free in a multiplayer game, 103.5c).
        #[serde(default)]
        owed: [usize; 2],
        /// Whether the starting player skips the first draw (CR 103.8a, not
        /// in a multiplayer game).
        #[serde(default)]
        first_draw_skipped: bool,
    },
    /// "As [card] enters, choose a creature type." Cavern of Souls.
    ChooseCreatureType {
        source: CardId,
        /// Engine-ranked candidate types (types present in the game first,
        /// then tribal staples) rendered as pick buttons.
        #[serde(default)]
        suggestions: Vec<crate::card::CreatureType>,
        /// CR 205.3m — types the printed effect forbids ("other than Wall").
        /// The client must not offer these.
        #[serde(default)]
        excluded: Vec<crate::card::CreatureType>,
    },
    /// CR 612.1 — "replace all instances of one creature type with another"
    /// (Artificial Evolution). The client picks two types and answers
    /// `DecisionAnswer::CreatureTypePair(from, to)`; `excluded` applies to
    /// the replacement type only.
    ChooseCreatureTypePair {
        source: CardId,
        #[serde(default)]
        suggestions: Vec<crate::card::CreatureType>,
        #[serde(default)]
        excluded: Vec<crate::card::CreatureType>,
    },
    /// CR 201.3 — "As [card] enters, choose a card name." Pithing Needle.
    NameCard {
        source: CardId,
        source_name: String,
        /// Engine-ranked candidates (most common name in the relevant zone
        /// first) for the client to offer as quick picks.
        #[serde(default)]
        suggestions: Vec<String>,
        /// CR 201.4a — the restricted namespace's noun ("land"), if any.
        #[serde(default)]
        restriction: Option<String>,
    },
    /// CR 903.9b commander redirect — owner may send the commander to
    /// the command zone instead of `would_be`.
    CommanderRedirect {
        commander: CardId,
        would_be: crate::card::Zone,
    },
    /// CR 705 — flip a coin. Decider answers `Bool(true)` for heads,
    /// `Bool(false)` for tails.
    CoinFlip {
        player: usize,
    },
    /// CR 706 — roll an N-sided die. Decider answers `DieRoll(n)`
    /// where `1 <= n <= sides`.
    DieRoll {
        player: usize,
        sides: u8,
    },
    /// CR 510.1c — order the blockers of one attacker for combat-damage
    /// assignment. Decider answers `DamageOrder(ordered_ids)`.
    CombatDamageOrder {
        attacker: CardId,
        blockers: Vec<(CardId, String)>,
    },
    /// CR 700.2d — choose `count` distinct modes for a "choose N" spell.
    ChooseModes {
        source: CardId,
        num_modes: usize,
        count: usize,
        default: Vec<u8>,
        /// Short rendering of each mode so the client can label its toggles;
        /// empty for legacy senders (client falls back to "Mode N").
        #[serde(default)]
        mode_texts: Vec<String>,
    },
    /// CR 701.48 — Learn: reveal a Lesson from `lessons` into hand, or
    /// discard a card from `hand` to draw.
    Learn {
        player: usize,
        lessons: Vec<(CardId, String)>,
        hand: Vec<(CardId, String)>,
    },
    /// CR 603.3b — order your own simultaneous triggers. `triggers` lists
    /// the simultaneous same-controller triggers in the engine's default
    /// order; the client answers with the desired stack-push order.
    OrderTriggers {
        player: usize,
        triggers: Vec<(CardId, String)>,
        /// Which ability each of `triggers` is, as a number that is the same
        /// for the same ability all game: a client that remembers an order
        /// knows the set again by it. Empty from an older server.
        #[serde(default)]
        kinds: Vec<u64>,
    },
    /// CR 601.2d — divide `total` damage among `targets`. Decider answers
    /// `DamageDivision(amounts)` parallel to `targets`.
    DivideDamage {
        source: CardId,
        total: u32,
        targets: Vec<Target>,
        /// What's being divided, for client labelling ("damage" / "+1/+1
        /// counter"). Defaults to "damage" for back-compat snapshots.
        #[serde(default = "default_divide_noun")]
        noun: String,
    },
    /// CR 510.1c-d — divide an attacker's combat damage among its blockers.
    /// Decider answers `CombatDamageAssignment((id, amount) pairs)`.
    AssignCombatDamage {
        attacker: CardId,
        attacker_power: u32,
        blockers: Vec<(CardId, String, u32)>,
    },
    /// CR 704.5j — choose which of several same-named legends to keep.
    /// Decider answers `KeptLegend(id)`.
    ChooseLegendToKeep {
        player: usize,
        name: String,
        duplicates: Vec<(CardId, String)>,
    },
    /// Choose a number (sacrifice any number / pay any amount of life).
    /// Decider answers `Amount(n)`.
    ChooseAmount {
        source: CardId,
        prompt: String,
        max: u32,
    },
    /// CR 701.38 ballot — pick one named option. Decider answers `Amount(i)`.
    ChooseOption {
        source: CardId,
        prompt: String,
        options: Vec<String>,
    },
    /// Choose any number of cards (exile any number from graveyards).
    /// Decider answers `Cards(ids)`.
    ChooseCards {
        source: CardId,
        prompt: String,
        candidates: Vec<(CardId, String)>,
        #[serde(default)]
        min: u32,
        max: u32,
        /// Legal subset of `candidates`; `None` = all legal. See
        /// [`crate::decision::Decision::ChooseCards::eligible`].
        #[serde(default)]
        eligible: Option<Vec<CardId>>,
    },
}

impl From<&Decision> for DecisionWire {
    fn from(d: &Decision) -> Self {
        match d {
            Decision::ChooseTarget {
                source,
                legal,
                source_name,
                description,
                optional,
                extra_cast_slot,
            } => DecisionWire::ChooseTarget {
                source: *source,
                legal: legal.clone(),
                source_name: source_name.clone(),
                description: description.clone(),
                optional: *optional,
                extra_cast_slot: *extra_cast_slot,
            },
            Decision::ChooseMode { source, num_modes, mode_texts } => DecisionWire::ChooseMode {
                source: *source,
                num_modes: *num_modes,
                mode_texts: mode_texts.clone(),
            },
            Decision::ChooseColor { source, legal } => DecisionWire::ChooseColor {
                source: *source,
                legal: legal.clone(),
            },
            Decision::Scry { player, cards, mode } => DecisionWire::Scry {
                player: *player,
                cards: cards.iter().map(|(id, n)| (*id, (*n).to_string())).collect(),
                mode: *mode,
            },
            Decision::Discard { player, count, hand } => DecisionWire::Discard {
                player: *player,
                count: *count,
                hand: hand.iter().map(|(id, n)| (*id, (*n).to_string())).collect(),
            },
            Decision::SearchLibrary { player, candidates, eligible } => {
                DecisionWire::SearchLibrary {
                    player: *player,
                    candidates: candidates
                        .iter()
                        .map(|(id, n)| (*id, (*n).to_string()))
                        .collect(),
                    eligible: eligible.clone(),
                    library_of: Some(*player),
                    from_top: false,
                }
            }
            Decision::OptionalTrigger { source, description, .. } => DecisionWire::OptionalTrigger {
                source: *source,
                description: (*description).to_string(),
            },
            Decision::PutOnLibrary { player, count, hand } => DecisionWire::PutOnLibrary {
                player: *player,
                count: *count,
                hand: hand.iter().map(|(id, n)| (*id, (*n).to_string())).collect(),
                bottom: false,
            },
            Decision::Mulligan { player, hand, mulligans_taken, serum_powders } => {
                DecisionWire::Mulligan {
                    player: *player,
                    hand: hand.iter().map(|(id, n)| (*id, (*n).to_string())).collect(),
                    mulligans_taken: *mulligans_taken,
                    serum_powders: serum_powders.clone(),
                    owed: [0; 2],
                    first_draw_skipped: false,
                }
            }
            Decision::ChooseCreatureType { source, suggestions, excluded } => {
                DecisionWire::ChooseCreatureType {
                    source: *source,
                    suggestions: suggestions.clone(),
                    excluded: excluded.clone(),
                }
            }
            Decision::ChooseCreatureTypePair { source, suggestions, excluded } => {
                DecisionWire::ChooseCreatureTypePair {
                    source: *source,
                    suggestions: suggestions.clone(),
                    excluded: excluded.clone(),
                }
            }
            Decision::NameCard { source, source_name, suggestions, restriction } => {
                DecisionWire::NameCard {
                    source: *source,
                    source_name: source_name.clone(),
                    suggestions: suggestions.clone(),
                    restriction: restriction.clone(),
                }
            }
            Decision::CommanderRedirect { commander, would_be } => {
                DecisionWire::CommanderRedirect {
                    commander: *commander,
                    would_be: *would_be,
                }
            }
            Decision::CoinFlip { player, .. } => DecisionWire::CoinFlip { player: *player },
            Decision::DieRoll { player, sides, .. } => DecisionWire::DieRoll {
                player: *player,
                sides: *sides,
            },
            Decision::CombatDamageOrder { attacker, blockers } => {
                DecisionWire::CombatDamageOrder {
                    attacker: *attacker,
                    blockers: blockers.clone(),
                }
            }
            Decision::ChooseModes { source, num_modes, count, default, mode_texts } => {
                DecisionWire::ChooseModes {
                    source: *source,
                    num_modes: *num_modes,
                    count: *count,
                    default: default.clone(),
                    mode_texts: mode_texts.clone(),
                }
            }
            Decision::Learn { player, lessons, hand } => DecisionWire::Learn {
                player: *player,
                lessons: lessons.clone(),
                hand: hand.clone(),
            },
            Decision::OrderTriggers { player, triggers } => DecisionWire::OrderTriggers {
                player: *player,
                triggers: triggers.clone(),
                // `server::view::decision_wire` has the abilities.
                kinds: Vec::new(),
            },
            Decision::DivideDamage { source, total, targets, noun } => DecisionWire::DivideDamage {
                source: *source,
                total: *total,
                targets: targets.clone(),
                noun: noun.clone(),
            },
            Decision::AssignCombatDamage { attacker, attacker_power, blockers } => {
                DecisionWire::AssignCombatDamage {
                    attacker: *attacker,
                    attacker_power: *attacker_power,
                    blockers: blockers.clone(),
                }
            }
            Decision::ChooseLegendToKeep { player, name, duplicates } => {
                DecisionWire::ChooseLegendToKeep {
                    player: *player,
                    name: name.clone(),
                    duplicates: duplicates.clone(),
                }
            }
            Decision::ChooseAmount { source, prompt, max, kind: _ } => DecisionWire::ChooseAmount {
                source: *source,
                prompt: prompt.clone(),
                max: *max,
            },
            Decision::ChooseOption { source, prompt, options } => DecisionWire::ChooseOption {
                source: *source,
                prompt: prompt.clone(),
                options: options.clone(),
            },
            Decision::ChooseCards { source, prompt, candidates, min, max, eligible, value: _ } => {
                DecisionWire::ChooseCards {
                    source: *source,
                    prompt: prompt.clone(),
                    candidates: candidates.clone(),
                    min: *min,
                    max: *max,
                    eligible: eligible.clone(),
                }
            }
        }
    }
}

/// Mirror of [`GameEvent`] using owned strings in the one variant that carries
/// a card name (`TopCardRevealed`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum GameEventWire {
    StepChanged(TurnStep),
    TurnStarted { player: usize, turn: u32 },
    CardDrawn { player: usize, card_id: CardId },
    /// Internal "turn's first draw" trigger signal — the concrete `CardDrawn`
    /// row already narrates it, so this renders blank.
    FirstCardDrawnThisTurn { player: usize },
    /// Internal "turn's `n`th draw" trigger signal; renders blank like
    /// `FirstCardDrawnThisTurn`.
    NthCardDrawnThisTurn { player: usize, n: u32 },
    CardDiscarded { player: usize, card_id: CardId },
    /// Wire mirror of `GameEvent::OpponentCausedYouToDiscard`.
    OpponentCausedYouToDiscard { player: usize, card_id: CardId },
    LandPlayed {
        player: usize,
        card_id: CardId,
        /// False when the land entered without being played (fetch / reanimate).
        #[serde(default = "crate::net::default_true")]
        played: bool,
    },
    /// `face` lets replays / spectator UIs distinguish a back-face MDFC
    /// cast (Back) from a normal hand cast (Front) and a flashback
    /// graveyard replay (Flashback). Defaults to `Front` on snapshots
    /// predating the field.
    SpellCast {
        player: usize,
        card_id: CardId,
        #[serde(default)]
        face: crate::game::CastFace,
    },
    /// CR 115.7 — a spell's single target was redirected (Swerve, Misdirection).
    SpellTargetChanged { card_id: CardId },
    AbilityActivated { source: CardId, #[serde(default)] exhaust: bool, #[serde(default)] adapt: bool, #[serde(default)] tap_cost: bool },
    ManaAdded { player: usize, color: Color, #[serde(default)] source: Option<CardId> },
    ColorlessManaAdded { player: usize, #[serde(default)] source: Option<CardId> },
    PermanentEntered { card_id: CardId },
    PermanentExiled { card_id: CardId },
    DamageDealt {
        amount: u32,
        to_player: Option<usize>,
        to_card: Option<CardId>,
        /// What dealt it, where one thing did.
        #[serde(default)]
        from: Option<CardId>,
    },
    /// Wire mirror of `GameEvent::DamagePrevented` (CR 615.13).
    DamagePrevented { amount: u32, to_player: Option<usize>, to_card: Option<CardId> },
    LifeLost { player: usize, amount: u32 },
    LifeGained { player: usize, amount: u32 },
    /// Wire mirror of `GameEvent::CardsExiledFromHandOrBy`.
    CardsExiledFromHandOrBy { player: usize, count: u32 },
    /// Wire mirror of `GameEvent::SpellCausedLifeGain`.
    SpellCausedLifeGain { player: usize, spell: CardId, amount: u32 },
    /// Wire mirror of `GameEvent::EchoPaid`.
    EchoPaid { card_id: CardId, controller: usize },
    /// Wire mirror of `GameEvent::CumulativeUpkeepPaid`.
    CumulativeUpkeepPaid { card_id: CardId, controller: usize },
    /// Wire mirror of `GameEvent::StickerPlaced`.
    StickerPlaced { card_id: CardId, player: usize },
    /// Wire mirror of `GameEvent::CardsPutIntoLibrary`.
    CardsPutIntoLibrary { player: usize, count: u32 },
    /// Wire mirror of `GameEvent::TappedForTeamwork`.
    TappedForTeamwork { card_id: CardId, controller: usize },
    /// Wire mirror of `GameEvent::CreatureFought`.
    CreatureFought { card_id: CardId, controller: usize },
    PaidLife { player: usize, amount: u32 },
    /// Wire mirror of `GameEvent::ScriedOrSurveiled`.
    ScriedOrSurveiled { player: usize, surveil: bool },
    /// Wire mirror of `GameEvent::Proliferated` (CR 701.34).
    Proliferated { player: usize },
    /// Wire mirror of `GameEvent::SagaFinalChapterResolved` (CR 715.2e).
    SagaFinalChapterResolved { player: usize, saga: CardId },
    /// Wire mirror of `GameEvent::Foraged` (CR 701.61).
    Foraged { player: usize },
    Bent { player: usize, kind: crate::effect::BendKind },
    /// Wire mirror of `GameEvent::Investigated` (CR 701.16a).
    Investigated { player: usize },
    /// Wire mirror of `GameEvent::Exploited` (CR 702.110b).
    Exploited { card_id: CardId, controller: usize },
    /// Wire mirror of `GameEvent::Enlisted` (CR 702.154c).
    Enlisted { card_id: CardId, controller: usize },
    /// Wire mirror of `GameEvent::BecameRenowned` (CR 702.112b).
    BecameRenowned { card_id: CardId, controller: usize },
    /// Wire mirror of `GameEvent::Specialized`.
    Specialized { card_id: CardId, controller: usize, from_graveyard: bool },
    /// Wire mirror of `GameEvent::DieResult` (CR 706.2).
    DieResult { player: usize, result: u8 },
    /// Wire mirror of `GameEvent::EvidenceCollected` (CR 701.59).
    EvidenceCollected { player: usize },
    /// Wire mirror of `GameEvent::GiftGiven` (CR 702.165).
    GiftGiven { player: usize },
    /// Wire mirror of `GameEvent::EnergyGained`.
    EnergyGained { player: usize, amount: u32 },
    /// Wire mirror of `GameEvent::DiscardedBatch` (CR 701.9 discard batch).
    DiscardedBatch { player: usize, count: u32 },
    /// Wire mirror of `GameEvent::CommittedCrime` (CR 700.13).
    CommittedCrime { player: usize },
    /// Wire mirror of `GameEvent::PlayerSearchedLibrary` (CR 701.19).
    PlayerSearchedLibrary { player: usize },
    /// Wire mirror of `GameEvent::LibraryShuffled` (CR 103.2c).
    LibraryShuffled { player: usize },
    /// Wire mirror of `GameEvent::TappedForMana` (CR 605).
    TappedForMana { card_id: CardId, player: usize },
    /// Wire mirror of `GameEvent::CoinFlipWon` (CR 705.1).
    Voted { player: usize, choice: String },
    /// Wire mirror of `GameEvent::VotingFinished` — closes a ballot in the log.
    VotingFinished,
    CoinFlipWon { player: usize },
    /// Wire mirror of `GameEvent::ClashWon` (CR 701.30d).
    ClashWon { player: usize },
    /// Wire mirror of `GameEvent::DungeonRoomEntered` (CR 701.49).
    DungeonRoomEntered { player: usize, dungeon: String, room: String },
    /// Wire mirror of `GameEvent::DungeonCompleted` (CR 701.49d).
    DungeonCompleted { player: usize },
    /// Wire mirror of `GameEvent::CoinFlipLost` (CR 705.1).
    CoinFlipLost { player: usize },
    /// Wire mirror of `GameEvent::DiceRolled` (CR 706.6). `high` is the
    /// greatest result rolled, surfaced so the log can show what was rolled.
    DiceRolled { player: usize, count: u32, #[serde(default)] high: u8 },
    /// CR 901.9: what the planar die came up with.
    PlanarDieRolled { player: usize, face: PlanarFace },
    /// CR 901.11.
    Planeswalked { player: usize, card_id: CardId },
    /// CR 904.9.
    SchemeSetInMotion { player: usize, card_id: CardId },
    RolledNaturalMax { player: usize },
    CreatureDied { card_id: CardId },
    /// Wire mirror of `GameEvent::PermanentDied` (CR 700.4). An internal
    /// trigger event (the concrete death/sacrifice lines log it), so its
    /// description renders blank. `is_creature` lets the client burst
    /// non-creature deaths without double-bursting creatures, which already
    /// fire `CreatureDied`.
    PermanentDied { card_id: CardId, #[serde(default)] is_creature: bool },
    /// Wire mirror of `GameEvent::CreatureSacrificed`. Surfaced so client
    /// UIs can highlight a sacrifice (CR 701.16) distinctly from a
    /// natural death — useful for replay rewinds and aristocrats payoffs.
    CreatureSacrificed { card_id: CardId, who: usize },
    /// Wire mirror of `GameEvent::PermanentSacrificed`: the broader sibling
    /// of `CreatureSacrificed`, firing for non-creature sacrifices too
    /// (Treasure / Clue / Food / land / planeswalker).
    PermanentSacrificed { card_id: CardId, who: usize },
    /// Wire mirror of `GameEvent::CreatureLeftWithoutDying` (CR 603.6).
    CreatureLeftWithoutDying { card_id: CardId, controller: usize },
    /// Wire mirror of `GameEvent::PermanentLeftBattlefield` (CR 603.10).
    PermanentLeftBattlefield { card_id: CardId, controller: usize },
    PumpApplied { card_id: CardId, power: i32, toughness: i32 },
    CounterAdded { card_id: CardId, counter_type: CounterType, count: u32 },
    #[serde(rename = "kw_counter_added")]
    KeywordCounterAdded { card_id: CardId, keyword: String, count: u32 },
    CounterRemoved { card_id: CardId, counter_type: CounterType, count: u32 },
    PermanentTapped { card_id: CardId },
    PermanentUntapped { card_id: CardId },
    /// Wire mirror of `GameEvent::Regenerated` (CR 701.15).
    Regenerated { card_id: CardId },
    PermanentPhasedOut { card_id: CardId },
    /// Wire mirror of `GameEvent::CumulativeUpkeepUnpaid` (CR 702.24).
    CumulativeUpkeepUnpaid { card_id: CardId, player: usize },
    PermanentPhasedIn { card_id: CardId },
    ControlChanged { card_id: CardId, from: usize, to: usize },
    Explored { card_id: CardId, controller: usize },
    Connived { card_id: CardId, controller: usize },
    ExcessNoncombatDamage { card_id: CardId, controller: usize, amount: u32 },
    Discovered { player: usize, value: u32 },
    BecameMonstrous { card_id: CardId },
    Transformed { card_id: CardId },
    Mutated { card_id: CardId },
    Flipped { card_id: CardId },
    TurnedFaceUp { card_id: CardId },
    TokenCreated { card_id: CardId },
    PermanentReturnedToHand { card_id: CardId, player: usize },
    SpellCountered { card_id: CardId, player: usize },
    CardMilled { player: usize, card_id: CardId },
    ManifestedDread { player: usize, milled: CardId },
    ScryPerformed { player: usize, looked_at: usize, bottomed: usize },
    AttackerDeclared(CardId),
    BlockerDeclared { blocker: CardId, attacker: CardId },
    AttackerWentUnblocked { attacker: CardId },
    BecameBlocked { attacker: CardId },
    CombatResolved,
    FirstStrikeDamageResolved,
    TopCardRevealed { player: usize, card_name: String, is_land: bool },
    AttachmentMoved { attachment: CardId, attached_to: Option<CardId> },
    VehicleCrewed { vehicle: CardId },
    MountSaddled { mount: CardId },
    RoomFullyUnlocked { room: CardId },
    CommanderPutIntoCommandZone { card_id: CardId },
    CaseSolved { case: CardId },
    PoisonAdded { player: usize, amount: u32 },
    /// Wire mirror of `GameEvent::PlayerCountersAdded` (CR 122.1).
    PlayerCountersAdded { player: usize, kind: crate::game::types::PlayerCounter, amount: u32 },
    MonarchChanged { player: usize },
    /// Wire mirror of `GameEvent::InitiativeTaken` (CR 727).
    InitiativeTaken { player: usize },
    CityBlessingGained { player: usize },
    RingTempted { player: usize, level: u32, bearer: Option<CardId> },
    DayNightChanged { is_day: bool },
    LoyaltyAbilityActivated { planeswalker: CardId, loyalty_change: i32 },
    LoyaltyChanged { card_id: CardId, new_loyalty: i32 },
    PlaneswalkerDied { card_id: CardId },
    SpellsCopied { original: CardId, count: u32 },
    SurveilPerformed { player: usize, looked_at: usize, graveyarded: usize },
    /// Wire mirror of `GameEvent::CardLeftGraveyard`. Surfaced so client UIs
    /// can animate "card returned from graveyard" or highlight Lorehold
    /// "cards left graveyard this turn" payoffs.
    CardLeftGraveyard { player: usize, card_id: CardId },
    /// Wire mirror of `GameEvent::CardPutIntoGraveyard`. Surfaced so client
    /// UIs can log "card put into graveyard" / animate graveyard arrivals.
    CardPutIntoGraveyard { player: usize, card_id: CardId },
    /// Wire mirror of `GameEvent::CardSurveiledIntoGraveyard`. The paired
    /// `CardPutIntoGraveyard` and the `SurveilPerformed` line carry the log.
    CardSurveiledIntoGraveyard { player: usize, card_id: CardId },
    /// Wire mirror of `GameEvent::CardRevealedIntoGraveyard`.
    CardRevealedIntoGraveyard { player: usize, card_id: CardId },
    /// Wire mirror of `GameEvent::CardPutIntoGraveyardFromHand`; the paired
    /// `CardPutIntoGraveyard` carries the log.
    CardPutIntoGraveyardFromHand { player: usize, card_id: CardId },
    /// Wire mirror of `GameEvent::BecameTarget`. Surfaced so client UIs
    /// can highlight a permanent that just got targeted by a spell or
    /// ability (Tenured Concocter's "you may draw" trigger, future
    /// targeting-payoff cards).
    BecameTarget { target: CardId, caster: usize },
    /// Wire mirror of `GameEvent::PlayerBecameTarget`.
    PlayerBecameTarget { player: usize, caster: usize },
    /// Wire mirror of `GameEvent::ChoseTargets` — one per targeting decision
    /// (CR 601.2c), the grouping sibling of the per-object `BecameTarget`.
    ChoseTargets { chooser: usize, object: CardId },
    /// Wire mirror of `GameEvent::CardCycled`. Surfaced so client UIs
    /// can animate cycle activations distinctly from regular
    /// hand-discards. Per CR 702.29.
    CardCycled { player: usize, card_id: CardId },
    /// Wire mirror of `GameEvent::Expended` (CR 700.14). `total` is the
    /// player's running mana-spent-on-spells total this turn.
    Expended { player: usize, total: u32 },
    /// Wire mirror of `GameEvent::PlayerConceded` (CR 104.3a). Lets client
    /// UIs log "Player N conceded" distinctly from a life-loss game end.
    PlayerConceded { player: usize },
    /// Wire mirror of `GameEvent::PlayerLost` (CR 104.3 / 800.4a): `player`
    /// went out, and how (`LossCause::phrase`).
    PlayerLost { player: usize, cause: String },
    /// Wire mirror of `GameEvent::ClassLevelReached` (CR 717.2). Lets client
    /// UIs log a Class levelling up.
    ClassLevelReached { player: usize, card_id: CardId, level: u8 },
    GameOver { winner: Option<usize> },
    /// Wire mirror of `GameEvent::GameRestarted` (CR 728.1) — Karn Liberated.
    GameRestarted { starter: usize },
    /// Wire mirror of `GameEvent::RolledToVisitAttractions` (CR 701.52a).
    RolledToVisitAttractions { player: usize, result: u8 },
    /// Wire mirror of `GameEvent::AttractionVisited` (CR 718.5).
    AttractionVisited { card_id: CardId },
    /// Wire mirror of `GameEvent::AttractionOpened` (CR 701.51c).
    AttractionOpened { card_id: CardId, player: usize },
    /// Wire mirror of `GameEvent::Conjured`.
    Conjured { player: usize, count: u32, card_id: CardId },
    /// Wire mirror of `GameEvent::Acted` (engine-internal, filtered out: it
    /// names a card that went to a hidden hand).
    Acted { act: crate::effect::KeywordAct, player: usize, card_id: CardId },
    /// Wire mirror of `GameEvent::Sought`.
    Sought { player: usize, count: u32 },
    /// Wire mirror of `GameEvent::PrizeClaimed` (CR 702.159b).
    PrizeClaimed { card_id: CardId, player: usize },
    /// Wire mirror of `GameEvent::DeathStepEnded` (CR 608.2c).
    DeathStepEnded,
    /// Wire mirror of `GameEvent::LifeLostToOwnEffect` (engine-internal: it
    /// repeats a `LifeLost`, so `wire_events` drops it).
    LifeLostToOwnEffect { player: usize, amount: u32 },
    /// Wire mirror of `GameEvent::DidAtRandom` (engine-internal, filtered out
    /// like `LifeLostToOwnEffect`).
    DidAtRandom { player: usize },
    /// Wire mirror of `GameEvent::Clashed` (engine-internal, filtered out).
    Clashed { player: usize, won: bool },
    /// Wire mirror of `GameEvent::FacedDilemma` (engine-internal, filtered out).
    FacedDilemma { player: usize },
    /// Wire mirror of `GameEvent::ExcessCombatDamage` (CR 120.10).
    ExcessCombatDamage { card_id: CardId, controller: usize, amount: u32 },
}

/// A bot's name without the deck it ends in: "Bot 2: Kamahl, Heart of Krosa and
/// Toggo, Goblin Weaponsmith (RG)" is "Bot 2". Anyone else's as it is.
pub fn without_deck(name: &str) -> &str {
    match name.split_once(": ") {
        Some((bot, _)) if bot.strip_prefix("Bot ").is_some_and(|n| n.parse::<usize>().is_ok()) => bot,
        _ => name,
    }
}

/// The wire form of an action's events, minus the engine-internal markers.
pub fn wire_events(events: &[GameEvent]) -> Vec<GameEventWire> {
    let mut wire: Vec<GameEventWire> = events
        .iter()
        .filter(|e| {
            !matches!(e, GameEvent::DeathStepEnded | GameEvent::Acted { .. } | GameEvent::LifeLostToOwnEffect { .. } | GameEvent::DidAtRandom { .. } | GameEvent::Clashed { .. } | GameEvent::FacedDilemma { .. })
                // The crew / saddle payment: the client hears the resolution.
                && !matches!(e, GameEvent::VehicleCrewed { resolved: false, .. } | GameEvent::MountSaddled { resolved: false, .. })
        })
        .map(Into::into)
        .collect();
    // One exile is up to three engine events (that it was, where from, whose
    // doing), and one here: the log said "was exiled ×2". A card that came
    // back in between is exiled again.
    let mut exiled: Vec<CardId> = Vec::new();
    wire.retain(|e| match e {
        GameEventWire::PermanentExiled { card_id } => {
            let first = !exiled.contains(card_id);
            if first {
                exiled.push(*card_id);
            }
            first
        }
        GameEventWire::PermanentEntered { card_id } => {
            exiled.retain(|id| id != card_id);
            true
        }
        _ => true,
    });
    wire
}

impl From<&GameEvent> for GameEventWire {
    fn from(e: &GameEvent) -> Self {
        match e {
            GameEvent::StepChanged(s) => GameEventWire::StepChanged(*s),
            GameEvent::RolledToVisitAttractions { player, result } => {
                GameEventWire::RolledToVisitAttractions { player: *player, result: *result }
            }
            GameEvent::AttractionVisited { card_id } => {
                GameEventWire::AttractionVisited { card_id: *card_id }
            }
            GameEvent::AttractionOpened { card_id, player } => {
                GameEventWire::AttractionOpened { card_id: *card_id, player: *player }
            }
            GameEvent::Conjured { player, count, card_id } => {
                GameEventWire::Conjured { player: *player, count: *count, card_id: *card_id }
            }
            GameEvent::Acted { act, player, card_id } => {
                GameEventWire::Acted { act: *act, player: *player, card_id: *card_id }
            }
            GameEvent::Sought { player, count } => GameEventWire::Sought { player: *player, count: *count },
            GameEvent::PrizeClaimed { card_id, player } => {
                GameEventWire::PrizeClaimed { card_id: *card_id, player: *player }
            }
            GameEvent::TurnStarted { player, turn } => GameEventWire::TurnStarted {
                player: *player,
                turn: *turn,
            },
            GameEvent::CardDrawn { player, card_id } => GameEventWire::CardDrawn {
                player: *player,
                card_id: *card_id,
            },
            GameEvent::CardDiscarded { player, card_id } => GameEventWire::CardDiscarded {
                player: *player,
                card_id: *card_id,
            },
            GameEvent::OpponentCausedYouToDiscard { player, card_id, .. } => {
                GameEventWire::OpponentCausedYouToDiscard {
                    player: *player,
                    card_id: *card_id,
                }
            }
            GameEvent::LandPlayed { player, card_id, played, .. } => GameEventWire::LandPlayed {
                player: *player,
                card_id: *card_id,
                played: *played,
            },
            GameEvent::SpellCast { player, card_id, face } => GameEventWire::SpellCast {
                player: *player,
                card_id: *card_id,
                face: *face,
            },
            GameEvent::SpellTargetChanged { card_id, .. } => {
                GameEventWire::SpellTargetChanged { card_id: *card_id }
            }
            GameEvent::AbilityActivated { source, exhaust, adapt, tap_cost, .. } => {
                GameEventWire::AbilityActivated {
                    source: *source,
                    exhaust: *exhaust,
                    adapt: *adapt,
                    tap_cost: *tap_cost,
                }
            }
            GameEvent::ManaAdded { player, color, source } => GameEventWire::ManaAdded {
                player: *player,
                color: *color,
                source: *source,
            },
            GameEvent::ColorlessManaAdded { player, source } => {
                GameEventWire::ColorlessManaAdded { player: *player, source: *source }
            }
            GameEvent::PermanentEntered { card_id } => {
                GameEventWire::PermanentEntered { card_id: *card_id }
            }
            // The origin-scoped twin is the same event to the client, which
            // only needs "this card was exiled"; `wire_events` sends one.
            GameEvent::PermanentExiled { card_id }
            | GameEvent::CardExiledFrom { card_id, .. } => {
                GameEventWire::PermanentExiled { card_id: *card_id }
            }
            GameEvent::DamageDealt { amount, to_player, to_card, from_card, .. } => GameEventWire::DamageDealt {
                from: *from_card,
                amount: *amount,
                to_player: *to_player,
                to_card: *to_card,
            },
            GameEvent::DamagePrevented { amount, to_player, to_card } => {
                GameEventWire::DamagePrevented {
                    amount: *amount,
                    to_player: *to_player,
                    to_card: *to_card,
                }
            }
            GameEvent::LifeLost { player, amount } => GameEventWire::LifeLost {
                player: *player,
                amount: *amount,
            },
            GameEvent::CardsExiledFromHandOrBy { player, count } => {
                GameEventWire::CardsExiledFromHandOrBy { player: *player, count: *count }
            }
            GameEvent::SpellCausedLifeGain { player, spell, amount } => {
                GameEventWire::SpellCausedLifeGain { player: *player, spell: *spell, amount: *amount }
            }
            GameEvent::TappedForTeamwork { card_id, controller } => {
                GameEventWire::TappedForTeamwork { card_id: *card_id, controller: *controller }
            }
            GameEvent::EchoPaid { card_id, controller } => {
                GameEventWire::EchoPaid { card_id: *card_id, controller: *controller }
            }
            GameEvent::CumulativeUpkeepPaid { card_id, controller, .. } => {
                GameEventWire::CumulativeUpkeepPaid { card_id: *card_id, controller: *controller }
            }
            GameEvent::StickerPlaced { card_id, player, .. } => {
                GameEventWire::StickerPlaced { card_id: *card_id, player: *player }
            }
            GameEvent::CardsPutIntoLibrary { player, count } => {
                GameEventWire::CardsPutIntoLibrary { player: *player, count: *count }
            }
            GameEvent::CreatureFought { card_id, controller } => {
                GameEventWire::CreatureFought { card_id: *card_id, controller: *controller }
            }
            GameEvent::LifeGained { player, amount } => GameEventWire::LifeGained {
                player: *player,
                amount: *amount,
            },
            GameEvent::PaidLife { player, amount } => GameEventWire::PaidLife {
                player: *player,
                amount: *amount,
            },
            GameEvent::ScriedOrSurveiled { player, surveil, .. } => {
                GameEventWire::ScriedOrSurveiled { player: *player, surveil: *surveil }
            }
            GameEvent::Proliferated { player } => {
                GameEventWire::Proliferated { player: *player }
            }
            GameEvent::SagaFinalChapterResolved { player, saga, .. } => {
                GameEventWire::SagaFinalChapterResolved { player: *player, saga: *saga }
            }
            GameEvent::Foraged { player } => GameEventWire::Foraged { player: *player },
            GameEvent::Bent { player, kind } => GameEventWire::Bent { player: *player, kind: *kind },
            GameEvent::Investigated { player, .. } => GameEventWire::Investigated { player: *player },
            GameEvent::Exploited { card_id, controller, .. } => {
                GameEventWire::Exploited { card_id: *card_id, controller: *controller }
            }
            GameEvent::Enlisted { card_id, controller } => {
                GameEventWire::Enlisted { card_id: *card_id, controller: *controller }
            }
            GameEvent::Specialized { card_id, controller, from_graveyard } => GameEventWire::Specialized {
                card_id: *card_id,
                controller: *controller,
                from_graveyard: *from_graveyard,
            },
            GameEvent::BecameRenowned { card_id, controller } => {
                GameEventWire::BecameRenowned { card_id: *card_id, controller: *controller }
            }
            GameEvent::DieResult { player, result } => {
                GameEventWire::DieResult { player: *player, result: *result }
            }
            GameEvent::EvidenceCollected { player } => {
                GameEventWire::EvidenceCollected { player: *player }
            }
            GameEvent::GiftGiven { player } => GameEventWire::GiftGiven { player: *player },
            GameEvent::EnergyGained { player, amount } => GameEventWire::EnergyGained {
                player: *player,
                amount: *amount,
            },
            GameEvent::DiscardedBatch { player, count } => GameEventWire::DiscardedBatch {
                player: *player,
                count: *count,
            },
            GameEvent::PlayerSearchedLibrary { player } => {
                GameEventWire::PlayerSearchedLibrary { player: *player }
            }
            GameEvent::LibraryShuffled { player, .. } => {
                GameEventWire::LibraryShuffled { player: *player }
            }
            GameEvent::TappedForMana { card_id, player } => {
                GameEventWire::TappedForMana { card_id: *card_id, player: *player }
            }
            GameEvent::CommittedCrime { player } => {
                GameEventWire::CommittedCrime { player: *player }
            }
            GameEvent::Voted { player, choice } => {
                GameEventWire::Voted { player: *player, choice: choice.clone() }
            }
            GameEvent::VotingFinished => GameEventWire::VotingFinished,
            GameEvent::CoinFlipWon { player } => GameEventWire::CoinFlipWon { player: *player },
            GameEvent::ClashWon { player } => GameEventWire::ClashWon { player: *player },
            GameEvent::DungeonRoomEntered { player, dungeon, room } => {
                GameEventWire::DungeonRoomEntered {
                    player: *player,
                    dungeon: dungeon.clone(),
                    room: room.clone(),
                }
            }
            GameEvent::DungeonCompleted { player } => {
                GameEventWire::DungeonCompleted { player: *player }
            }
            GameEvent::CoinFlipLost { player } => GameEventWire::CoinFlipLost { player: *player },
            GameEvent::DiceRolled { player, count, high } => {
                GameEventWire::DiceRolled { player: *player, count: *count, high: *high }
            }
            GameEvent::PlanarDieRolled { player, face } => {
                GameEventWire::PlanarDieRolled { player: *player, face: *face }
            }
            GameEvent::Planeswalked { player, card_id } => {
                GameEventWire::Planeswalked { player: *player, card_id: *card_id }
            }
            GameEvent::SchemeSetInMotion { player, card_id } => {
                GameEventWire::SchemeSetInMotion { player: *player, card_id: *card_id }
            }
            GameEvent::RolledNaturalMax { player } => GameEventWire::RolledNaturalMax { player: *player },
            GameEvent::CreatureDied { card_id } => {
                GameEventWire::CreatureDied { card_id: *card_id }
            }
            GameEvent::PermanentDied { card_id, is_creature, .. } => {
                GameEventWire::PermanentDied { card_id: *card_id, is_creature: *is_creature }
            }
            GameEvent::CreatureSacrificed { card_id, who } => {
                GameEventWire::CreatureSacrificed { card_id: *card_id, who: *who }
            }
            GameEvent::CreatureLeftWithoutDying { card_id, controller } => {
                GameEventWire::CreatureLeftWithoutDying { card_id: *card_id, controller: *controller }
            }
            GameEvent::PermanentLeftBattlefield { card_id, controller, .. } => {
                GameEventWire::PermanentLeftBattlefield { card_id: *card_id, controller: *controller }
            }
            GameEvent::PermanentSacrificed { card_id, who } => {
                GameEventWire::PermanentSacrificed { card_id: *card_id, who: *who }
            }
            GameEvent::PumpApplied { card_id, power, toughness } => GameEventWire::PumpApplied {
                card_id: *card_id,
                power: *power,
                toughness: *toughness,
            },
            GameEvent::CounterAdded { card_id, counter_type, count, .. } => {
                GameEventWire::CounterAdded {
                    card_id: *card_id,
                    counter_type: *counter_type,
                    count: *count,
                }
            }
            GameEvent::KeywordCounterAdded { card_id, keyword, count, .. } => {
                GameEventWire::KeywordCounterAdded {
                    card_id: *card_id,
                    keyword: format!("{keyword:?}"),
                    count: *count,
                }
            }
            GameEvent::CounterRemoved { card_id, counter_type, count } => {
                GameEventWire::CounterRemoved {
                    card_id: *card_id,
                    counter_type: *counter_type,
                    count: *count,
                }
            }
            GameEvent::PermanentTapped { card_id, .. } => {
                GameEventWire::PermanentTapped { card_id: *card_id }
            }
            GameEvent::PermanentUntapped { card_id } => {
                GameEventWire::PermanentUntapped { card_id: *card_id }
            }
            GameEvent::Regenerated { card_id } => GameEventWire::Regenerated { card_id: *card_id },
            GameEvent::PermanentPhasedOut { card_id } => {
                GameEventWire::PermanentPhasedOut { card_id: *card_id }
            }
            GameEvent::CumulativeUpkeepUnpaid { card_id, player } => {
                GameEventWire::CumulativeUpkeepUnpaid { card_id: *card_id, player: *player }
            }
            GameEvent::PermanentPhasedIn { card_id } => {
                GameEventWire::PermanentPhasedIn { card_id: *card_id }
            }
            GameEvent::ControlChanged { card_id, from, to } => {
                GameEventWire::ControlChanged { card_id: *card_id, from: *from, to: *to }
            }
            GameEvent::Explored { card_id, controller, .. } => {
                GameEventWire::Explored { card_id: *card_id, controller: *controller }
            }
            GameEvent::ExcessNoncombatDamage { card_id, controller, amount } => GameEventWire::ExcessNoncombatDamage {
                card_id: *card_id,
                controller: *controller,
                amount: *amount,
            },
            GameEvent::ExcessCombatDamage { card_id, controller, amount } => GameEventWire::ExcessCombatDamage {
                card_id: *card_id,
                controller: *controller,
                amount: *amount,
            },
            GameEvent::Connived { card_id, controller } => {
                GameEventWire::Connived { card_id: *card_id, controller: *controller }
            }
            GameEvent::Discovered { player, value } => {
                GameEventWire::Discovered { player: *player, value: *value }
            }
            GameEvent::BecameMonstrous { card_id, .. } => {
                GameEventWire::BecameMonstrous { card_id: *card_id }
            }
            GameEvent::Transformed { card_id } => {
                GameEventWire::Transformed { card_id: *card_id }
            }
            GameEvent::Mutated { card_id } => {
                GameEventWire::Mutated { card_id: *card_id }
            }
            GameEvent::Flipped { card_id } => {
                GameEventWire::Flipped { card_id: *card_id }
            }
            GameEvent::TurnedFaceUp { card_id } => {
                GameEventWire::TurnedFaceUp { card_id: *card_id }
            }
            GameEvent::TokenCreated { card_id } => {
                GameEventWire::TokenCreated { card_id: *card_id }
            }
            GameEvent::SpellCountered { card_id, player } => {
                GameEventWire::SpellCountered { card_id: *card_id, player: *player }
            }
            GameEvent::PermanentReturnedToHand { card_id, player } => {
                GameEventWire::PermanentReturnedToHand { card_id: *card_id, player: *player }
            }
            GameEvent::CardMilled { player, card_id } | GameEvent::CardMilledAway { player, card_id } => GameEventWire::CardMilled {
                player: *player,
                card_id: *card_id,
            },
            // Internal trigger plumbing (Karmic Justice) — the client already
            // sees the resulting death, so mirror it as the ordinary one.
            GameEvent::PermanentDestroyedByEffect { card_id, is_creature, .. } => {
                GameEventWire::PermanentDied { card_id: *card_id, is_creature: *is_creature }
            }
            GameEvent::ManifestedDread { player, milled } => GameEventWire::ManifestedDread {
                player: *player,
                milled: *milled,
            },
            GameEvent::ScryPerformed { player, looked_at, bottomed } => {
                GameEventWire::ScryPerformed {
                    player: *player,
                    looked_at: *looked_at,
                    bottomed: *bottomed,
                }
            }
            GameEvent::AttackerDeclared(id) => GameEventWire::AttackerDeclared(*id),
            GameEvent::BlockerDeclared { blocker, attacker } => GameEventWire::BlockerDeclared {
                blocker: *blocker,
                attacker: *attacker,
            },
            GameEvent::BecameBlocked { attacker } => GameEventWire::BecameBlocked { attacker: *attacker },
            GameEvent::AttackerWentUnblocked { attacker } => {
                GameEventWire::AttackerWentUnblocked { attacker: *attacker }
            }
            GameEvent::CombatResolved => GameEventWire::CombatResolved,
            GameEvent::FirstStrikeDamageResolved => GameEventWire::FirstStrikeDamageResolved,
            GameEvent::TopCardRevealed { player, card_name, is_land } => {
                GameEventWire::TopCardRevealed {
                    player: *player,
                    card_name: (*card_name).to_string(),
                    is_land: *is_land,
                }
            }
            GameEvent::AttachmentMoved { attachment, attached_to } => {
                GameEventWire::AttachmentMoved {
                    attachment: *attachment,
                    attached_to: *attached_to,
                }
            }
            // CR 303.4 — surfaced to the client as an attachment move (the
            // Aura→host link); the engine-side trigger is what matters.
            GameEvent::AuraAttached { aura, attached_to } => {
                GameEventWire::AttachmentMoved {
                    attachment: *aura,
                    attached_to: Some(*attached_to),
                }
            }
            GameEvent::VehicleCrewed { vehicle, .. } => {
                GameEventWire::VehicleCrewed { vehicle: *vehicle }
            }
            GameEvent::RoomFullyUnlocked { room, .. } => {
                GameEventWire::RoomFullyUnlocked { room: *room }
            }
            GameEvent::CommanderPutIntoCommandZone { card_id, .. } => {
                GameEventWire::CommanderPutIntoCommandZone { card_id: *card_id }
            }
            GameEvent::CaseSolved { case, .. } => GameEventWire::CaseSolved { case: *case },
            GameEvent::MountSaddled { mount, .. } => {
                GameEventWire::MountSaddled { mount: *mount }
            }
            GameEvent::PlayerCountersAdded { player, kind, amount, .. } => {
                GameEventWire::PlayerCountersAdded { player: *player, kind: *kind, amount: *amount }
            }
            GameEvent::PoisonAdded { player, amount, .. } => GameEventWire::PoisonAdded {
                player: *player,
                amount: *amount,
            },
            GameEvent::MonarchChanged { player } => GameEventWire::MonarchChanged { player: *player },
            GameEvent::InitiativeTaken { player } => GameEventWire::InitiativeTaken { player: *player },
            GameEvent::CityBlessingGained { player } => GameEventWire::CityBlessingGained { player: *player },
            GameEvent::RingTempted { player, level, bearer } => GameEventWire::RingTempted {
                player: *player,
                level: *level,
                bearer: *bearer,
            },
            GameEvent::DayNightChanged { day_night, .. } => GameEventWire::DayNightChanged {
                is_day: matches!(day_night, crate::game::types::DayNight::Day),
            },
            GameEvent::LoyaltyAbilityActivated { planeswalker, loyalty_change } => {
                GameEventWire::LoyaltyAbilityActivated {
                    planeswalker: *planeswalker,
                    loyalty_change: *loyalty_change,
                }
            }
            GameEvent::LoyaltyChanged { card_id, new_loyalty } => {
                GameEventWire::LoyaltyChanged {
                    card_id: *card_id,
                    new_loyalty: *new_loyalty,
                }
            }
            GameEvent::PlaneswalkerDied { card_id } => {
                GameEventWire::PlaneswalkerDied { card_id: *card_id }
            }
            // The wire keeps its field name; the copy carries the spell's name.
            GameEvent::SpellsCopied { copy, count, .. } => GameEventWire::SpellsCopied {
                original: *copy,
                count: *count,
            },
            GameEvent::SurveilPerformed { player, looked_at, graveyarded } => {
                GameEventWire::SurveilPerformed {
                    player: *player,
                    looked_at: *looked_at,
                    graveyarded: *graveyarded,
                }
            }
            GameEvent::CardLeftGraveyard { player, card_id } => {
                GameEventWire::CardLeftGraveyard {
                    player: *player,
                    card_id: *card_id,
                }
            }
            // The card genuinely left the graveyard (to hand); reuse the
            // CardLeftGraveyard wire so no new protocol surface is needed.
            GameEvent::CardPutIntoHandFromGraveyard { player, card_id } => {
                GameEventWire::CardLeftGraveyard {
                    player: *player,
                    card_id: *card_id,
                }
            }
            GameEvent::CardSurveiledIntoGraveyard { player, card_id } => {
                GameEventWire::CardSurveiledIntoGraveyard { player: *player, card_id: *card_id }
            }
            GameEvent::CardRevealedIntoGraveyard { player, card_id } => {
                GameEventWire::CardRevealedIntoGraveyard { player: *player, card_id: *card_id }
            }
            GameEvent::CardPutIntoGraveyardFromHand { player, card_id } => {
                GameEventWire::CardPutIntoGraveyardFromHand { player: *player, card_id: *card_id }
            }
            GameEvent::CardPutIntoGraveyard { player, card_id, .. } => {
                GameEventWire::CardPutIntoGraveyard {
                    player: *player,
                    card_id: *card_id,
                }
            }
            GameEvent::BecameTarget { target, caster, .. } => GameEventWire::BecameTarget {
                target: *target,
                caster: *caster,
            },
            GameEvent::PlayerBecameTarget { player, caster, .. } => {
                GameEventWire::PlayerBecameTarget { player: *player, caster: *caster }
            }
            GameEvent::ChoseTargets { chooser, object } => GameEventWire::ChoseTargets {
                chooser: *chooser,
                object: *object,
            },
            GameEvent::CardCycled { player, card_id, .. } => GameEventWire::CardCycled {
                player: *player,
                card_id: *card_id,
            },
            GameEvent::Expended { player, total } => GameEventWire::Expended {
                player: *player,
                total: *total,
            },
            GameEvent::PlayerConceded { player } => {
                GameEventWire::PlayerConceded { player: *player }
            }
            GameEvent::PlayerLost { player, cause } => {
                GameEventWire::PlayerLost { player: *player, cause: cause.phrase().to_string() }
            }
            GameEvent::ClassLevelReached { source, player, level } => {
                GameEventWire::ClassLevelReached {
                    player: *player,
                    card_id: *source,
                    level: *level,
                }
            }
            GameEvent::GameOver { winner } => GameEventWire::GameOver { winner: *winner },
            GameEvent::DeathStepEnded => GameEventWire::DeathStepEnded,
            GameEvent::Clashed { player, won } => GameEventWire::Clashed { player: *player, won: *won },
            GameEvent::DidAtRandom { player } => GameEventWire::DidAtRandom { player: *player },
            GameEvent::FacedDilemma { player } => GameEventWire::FacedDilemma { player: *player },
            GameEvent::LifeLostToOwnEffect { player, amount } => {
                GameEventWire::LifeLostToOwnEffect { player: *player, amount: *amount }
            }
            GameEvent::GameRestarted { starter } => {
                GameEventWire::GameRestarted { starter: *starter }
            }
            GameEvent::FirstCardDrawnThisTurn { player, .. } => {
                GameEventWire::FirstCardDrawnThisTurn { player: *player }
            }
            GameEvent::NthCardDrawnThisTurn { player, n, .. } => {
                GameEventWire::NthCardDrawnThisTurn { player: *player, n: *n }
            }
        }
    }
}

impl GameEventWire {
    /// Render this event as a one-line human-readable log entry. `name`
    /// resolves card ids to display names (typically the client's
    /// `CardNames` table); unknown ids should fall back to a stable
    /// placeholder like `#N`.
    pub fn fmt_for_log(
        &self,
        name: &dyn Fn(CardId) -> String,
        pn: &dyn Fn(usize) -> String,
    ) -> String {
        use GameEventWire as E;
        let cards = |n: u32| if n == 1 { "1 card".to_string() } else { format!("{n} cards") };
        match self {
            E::StepChanged(s) => format!("Step → {}", s.label()),
            E::RolledToVisitAttractions { player, result } => {
                format!("{} rolled a {result} to visit their Attractions", pn(*player))
            }
            E::AttractionVisited { card_id } => format!("{} was visited", name(*card_id)),
            E::AttractionOpened { card_id, player } => format!("{} opened {}", pn(*player), name(*card_id)),
            E::Conjured { player, count, .. } => {
                format!("{} conjured {count} card{}", pn(*player), if *count == 1 { "" } else { "s" })
            }
            E::Sought { player, count } => {
                format!("{} sought {count} card{}", pn(*player), if *count == 1 { "" } else { "s" })
            }
            E::PrizeClaimed { card_id, player } => format!("{} claimed the prize of {}", pn(*player), name(*card_id)),
            // Engine-internal; the server never sends it.
            E::DeathStepEnded | E::Acted { .. } | E::LifeLostToOwnEffect { .. } | E::DidAtRandom { .. } | E::Clashed { .. } | E::FacedDilemma { .. } => String::new(),
            E::TurnStarted { player, turn } => format!("Turn {turn} — {}", pn(*player)),
            E::CardDrawn { player, card_id } => format!("{} drew {}", pn(*player), name(*card_id)),
            E::CardDiscarded { player, card_id } => {
                format!("{} discarded {}", pn(*player), name(*card_id))
            }
            E::LandPlayed { player, card_id, played, .. } => {
                let verb = if *played { "played" } else { "put" };
                format!("{} {verb} {}", pn(*player), name(*card_id))
            }
            E::SpellCast { player, card_id, .. } => format!("{} cast {}", pn(*player), name(*card_id)),
            E::SpellTargetChanged { card_id } => format!("{} was redirected", name(*card_id)),
            E::AbilityActivated { source, exhaust, adapt, .. } => format!(
                "{} {} activated",
                name(*source),
                if *exhaust { "exhaust ability" } else if *adapt { "adapt ability" } else { "ability" }
            ),
            E::ManaAdded { player, color, .. } => format!("{} added {} mana", pn(*player), color.word()),
            E::ColorlessManaAdded { player, .. } => format!("{} added colorless mana", pn(*player)),
            E::PermanentEntered { card_id } => {
                format!("{} entered the battlefield", name(*card_id))
            }
            E::PermanentExiled { card_id } => format!("{} was exiled", name(*card_id)),
            E::DamageDealt { amount, to_player, to_card, from } => {
                let by = from.map(|c| format!("{}: ", name(c))).unwrap_or_default();
                match (to_player, to_card) {
                    (Some(p), _) => format!("{by}{amount} damage → {}", pn(*p)),
                    (_, Some(cid)) => format!("{by}{amount} damage → {}", name(*cid)),
                    _ => format!("{by}{amount} damage"),
                }
            }
            E::DamagePrevented {
                amount,
                to_player,
                to_card,
            } => match (to_player, to_card) {
                (Some(p), _) => format!("prevented {amount} damage → {}", pn(*p)),
                (_, Some(cid)) => format!("prevented {amount} damage → {}", name(*cid)),
                _ => format!("prevented {amount} damage"),
            },
            E::LifeLost { player, amount } => format!("{} lost {amount} life", pn(*player)),
            E::LifeGained { player, amount } => format!("{} gained {amount} life", pn(*player)),
            E::CardsExiledFromHandOrBy { player, count } => {
                format!("{} exiled from {}'s hand or by them", cards(*count), pn(*player))
            }
            E::EchoPaid { controller, card_id } => format!("{} paid {}'s echo", pn(*controller), name(*card_id)),
            E::CumulativeUpkeepPaid { controller, card_id } => {
                format!("{} paid {}'s cumulative upkeep", pn(*controller), name(*card_id))
            },
            E::StickerPlaced { player, card_id } => format!("{} placed a sticker on {}", pn(*player), name(*card_id)),
            E::CardsPutIntoLibrary { count, .. } => format!("{} put into a library", cards(*count)),
            E::TappedForTeamwork { controller, card_id } => format!("{} tapped {} for teamwork", pn(*controller), name(*card_id)),
            E::SpellCausedLifeGain { player, amount, .. } => {
                format!("a spell gained {} {amount} life", pn(*player))
            }
            E::CreatureFought { card_id, .. } => format!("{} fought", name(*card_id)),
            E::Exploited { card_id, .. } => format!("{} exploited", name(*card_id)),
            E::Enlisted { card_id, .. } => format!("{} enlisted", name(*card_id)),
            E::Specialized { card_id, .. } => format!("{} specialized", name(*card_id)),
            E::BecameRenowned { card_id, .. } => format!("{} became renowned", name(*card_id)),
            E::DieResult { player, result } => format!("{} rolled a {result}", pn(*player)),
            E::PaidLife { player, amount } => format!("{} paid {amount} life", pn(*player)),
            // Internal "you scried/surveiled" trigger event — the concrete
            // ScryPerformed/SurveilPerformed line already covers the log, so
            // this one renders blank (and the client skips blank rows).
            E::ScriedOrSurveiled { .. } => String::new(),
            // The paired `CardDiscarded` row already narrates it.
            E::OpponentCausedYouToDiscard { .. } => String::new(),
            E::FirstCardDrawnThisTurn { .. } => String::new(),
            E::CardSurveiledIntoGraveyard { .. }
            | E::CardRevealedIntoGraveyard { .. }
            | E::CardPutIntoGraveyardFromHand { .. } => String::new(),
            E::NthCardDrawnThisTurn { .. } => String::new(),
            E::Proliferated { player } => format!("{} proliferated", pn(*player)),
            // The chapter's own resolution row already narrates it.
            E::SagaFinalChapterResolved { .. } => String::new(),
            E::Foraged { player } => format!("{} foraged", pn(*player)),
            E::Bent { player, kind } => format!("{} {}", pn(*player), match kind {
                crate::effect::BendKind::Air => "airbent",
                crate::effect::BendKind::Earth => "earthbent",
                crate::effect::BendKind::Fire => "firebent",
                crate::effect::BendKind::Water => "waterbent",
            }),
            E::Investigated { player } => format!("{} investigated", pn(*player)),
            E::EvidenceCollected { player } => format!("{} collected evidence", pn(*player)),
            E::GiftGiven { player } => format!("{} gave a gift", pn(*player)),
            E::EnergyGained { player, amount } => format!("{} got {amount} energy", pn(*player)),
            // Per-card `CardDiscarded` rows already narrate the discards.
            E::DiscardedBatch { .. } => String::new(),
            E::CommittedCrime { player } => format!("{} committed a crime", pn(*player)),
            E::PlayerSearchedLibrary { player } => format!("{} searched their library", pn(*player)),
            E::LibraryShuffled { player, .. } => format!("{} shuffled their library", pn(*player)),
            E::TappedForMana { player, .. } => format!("{} tapped a source for mana", pn(*player)),
            E::Voted { player, choice } => format!("{} voted for {choice}", pn(*player)),
            E::VotingFinished => "voting ends".to_string(),
            E::CoinFlipWon { player } => format!("{} won a coin flip", pn(*player)),
            E::ClashWon { player } => format!("{} won a clash", pn(*player)),
            E::DungeonRoomEntered { player, dungeon, room } => {
                format!("{} ventured into {room} ({dungeon})", pn(*player))
            }
            E::DungeonCompleted { player } => format!("{} completed a dungeon", pn(*player)),
            E::CoinFlipLost { player } => format!("{} lost a coin flip", pn(*player)),
            E::RolledNaturalMax { player } => format!("{} rolled a die's highest natural result", pn(*player)),
            E::PlanarDieRolled { player, face } => {
                let came_up = match face {
                    PlanarFace::Blank => "nothing",
                    PlanarFace::Chaos => "chaos",
                    PlanarFace::Planeswalker => "the planeswalker symbol",
                };
                format!("{} rolled the planar die: {came_up}", pn(*player))
            }
            E::Planeswalked { player, card_id } => format!("{} planeswalked to {}", pn(*player), name(*card_id)),
            E::SchemeSetInMotion { player, card_id } => format!("{} set {} in motion", pn(*player), name(*card_id)),
            // The planar die, which says so itself.
            E::DiceRolled { count: 1, high: 0, .. } => String::new(),
            E::DiceRolled { player, count, high } => {
                if *count == 1 {
                    format!("{} rolled a {high}", pn(*player))
                } else {
                    format!("{} rolled {count} dice (highest {high})", pn(*player))
                }
            }
            E::CreatureDied { card_id } => format!("{} died", name(*card_id)),
            // Internal "creature or artifact died" trigger event — the concrete
            // death/sacrifice line already logs it, so this renders blank.
            E::PermanentDied { .. } => String::new(),
            E::CreatureSacrificed { card_id, who } => {
                format!("{} sacrificed {}", pn(*who), name(*card_id))
            }
            E::PermanentSacrificed { card_id, who } => {
                format!("{} sacrificed {}", pn(*who), name(*card_id))
            }
            E::CreatureLeftWithoutDying { card_id, .. } => {
                format!("{} left the battlefield without dying", name(*card_id))
            }
            E::PermanentLeftBattlefield { card_id, .. } => {
                format!("{} left the battlefield", name(*card_id))
            }
            E::PumpApplied {
                card_id,
                power,
                toughness,
            } => format!("{} gets {power:+}/{toughness:+}", name(*card_id)),
            E::CounterAdded {
                card_id,
                counter_type,
                count,
            } if counter_type.is_designation() => {
                format!("{} became {}", name(*card_id), counter_type.label().to_lowercase())
            }
            E::CounterAdded { card_id, counter_type, count } => {
                format!("{} got {}", name(*card_id), counter_type.counted(*count))
            }
            E::KeywordCounterAdded {
                card_id,
                keyword,
                count, ..
            } => match count {
                1 => format!("{} got a {keyword} counter", name(*card_id)),
                n => format!("{} got {n} {keyword} counters", name(*card_id)),
            },
            E::CounterRemoved {
                card_id,
                counter_type,
                count,
            } if counter_type.is_designation() => {
                format!("{} is no longer {}", name(*card_id), counter_type.label().to_lowercase())
            }
            E::CounterRemoved { card_id, counter_type, count } => {
                format!("{} lost {}", name(*card_id), counter_type.counted(*count))
            }
            E::PermanentTapped { card_id, .. } => format!("{} tapped", name(*card_id)),
            E::PermanentUntapped { card_id } => format!("{} untapped", name(*card_id)),
            E::Regenerated { card_id } => format!("{} regenerated", name(*card_id)),
            E::PermanentPhasedOut { card_id } => format!("{} phased out", name(*card_id)),
            E::CumulativeUpkeepUnpaid { card_id, player } => {
                format!("{} didn't pay {}'s cumulative upkeep", pn(*player), name(*card_id))
            }
            E::PermanentPhasedIn { card_id } => format!("{} phased in", name(*card_id)),
            E::ControlChanged { card_id, to, .. } => {
                format!("{} changed control to {}", name(*card_id), pn(*to))
            }
            E::Explored { card_id, .. } => format!("{} explored", name(*card_id)),
            E::Connived { card_id, .. } => format!("{} connived", name(*card_id)),
            E::ExcessNoncombatDamage { card_id, amount, .. } | E::ExcessCombatDamage { card_id, amount, .. } => {
                format!("{} was dealt {amount} excess damage", name(*card_id))
            }
            E::Discovered { player, value } => format!("{} discovered {value}", pn(*player)),
            E::BecameMonstrous { card_id } => format!("{} became monstrous", name(*card_id)),
            E::Transformed { card_id } => format!("{} transformed", name(*card_id)),
            E::Mutated { card_id } => format!("{} mutated", name(*card_id)),
            E::Flipped { card_id } => format!("{} flipped", name(*card_id)),
            E::TurnedFaceUp { card_id } => format!("{} was turned face up", name(*card_id)),
            E::TokenCreated { card_id } => format!("{} token created", name(*card_id)),
            E::PermanentReturnedToHand { card_id, player } => {
                format!("{} returned to {}'s hand", name(*card_id), pn(*player))
            }
            E::SpellCountered { card_id, player } => {
                format!("{} countered {}", pn(*player), name(*card_id))
            }
            E::CardMilled { player, card_id } => {
                format!("{} milled {}", pn(*player), name(*card_id))
            }
            E::ManifestedDread { player, milled } => {
                format!("{} manifested dread (milled {})", pn(*player), name(*milled))
            }
            E::ScryPerformed {
                player,
                looked_at,
                bottomed,
            } => format!("{} scried {looked_at} ({bottomed} to the bottom)", pn(*player)),
            E::AttackerDeclared(cid) => format!("{} attacks", name(*cid)),
            E::BlockerDeclared { blocker, attacker } => {
                format!("{} blocks {}", name(*blocker), name(*attacker))
            }
            E::BecameBlocked { attacker } => format!("{} becomes blocked", name(*attacker)),
            E::AttackerWentUnblocked { attacker } => {
                format!("{} attacks and is unblocked", name(*attacker))
            }
            E::CombatResolved => "Combat resolved".into(),
            E::FirstStrikeDamageResolved => "First-strike damage resolved".into(),
            E::TopCardRevealed {
                player, card_name, ..
            } => format!("{} revealed {card_name}", pn(*player)),
            E::AttachmentMoved {
                attachment,
                attached_to,
            } => match attached_to {
                Some(target) => format!("{} attached to {}", name(*attachment), name(*target)),
                None => format!("{} unattached", name(*attachment)),
            },
            E::VehicleCrewed { vehicle, .. } => format!("{} crewed", name(*vehicle)),
            E::MountSaddled { mount } => format!("{} saddled", name(*mount)),
            E::RoomFullyUnlocked { room } => format!("{} fully unlocked", name(*room)),
            E::CommanderPutIntoCommandZone { card_id } => format!("{} returned to the command zone", name(*card_id)),
            E::CaseSolved { case } => format!("{} solved", name(*case)),
            E::PoisonAdded { player, amount, .. } => format!("{} +{amount} poison", pn(*player)),
            E::PlayerCountersAdded { player, kind, amount } => {
                format!("{} +{amount} {}", pn(*player), format!("{kind:?}").to_lowercase())
            }
            E::MonarchChanged { player } => format!("{} became the monarch", pn(*player)),
            E::InitiativeTaken { player } => format!("{} took the initiative", pn(*player)),
            E::CityBlessingGained { player } => format!("{} got the city's blessing", pn(*player)),
            E::RingTempted { player, level, .. } => {
                format!("the Ring tempted {} (×{level})", pn(*player))
            }
            E::DayNightChanged { is_day } => {
                format!("it becomes {}", if *is_day { "day" } else { "night" })
            }
            E::LoyaltyAbilityActivated {
                planeswalker,
                loyalty_change,
            } => format!("{} used its {loyalty_change:+} ability", name(*planeswalker)),
            E::LoyaltyChanged {
                card_id,
                new_loyalty,
            } => format!("{} is at {new_loyalty} loyalty", name(*card_id)),
            E::PlaneswalkerDied { card_id } => {
                format!("{} died", name(*card_id))
            }
            E::SpellsCopied { original, count } => {
                format!("{} copied ×{count}", name(*original))
            }
            E::SurveilPerformed {
                player,
                looked_at,
                graveyarded,
            } => format!("{} surveilled {looked_at} ({graveyarded} to the graveyard)", pn(*player)),
            E::CardLeftGraveyard { player, card_id } => {
                format!("{} left {}'s graveyard", name(*card_id), pn(*player))
            }
            E::CardPutIntoGraveyard { player, card_id } => {
                format!("{} went to {}'s graveyard", name(*card_id), pn(*player))
            }
            E::BecameTarget { target, caster } => {
                format!("{} targeted by {}", name(*target), pn(*caster))
            }
            E::PlayerBecameTarget { player, caster } => {
                format!("{} targeted by {}", pn(*player), pn(*caster))
            }
            E::ChoseTargets { chooser, object } => {
                format!("{} chose targets for {}", pn(*chooser), name(*object))
            }
            E::CardCycled { player, card_id } => {
                format!("{} cycled {}", pn(*player), name(*card_id))
            }
            E::Expended { player, total } => format!("{} expended (spell-mana {total})", pn(*player)),
            E::PlayerConceded { player } => format!("{} conceded", pn(*player)),
            E::PlayerLost { player, cause } => format!("{} is out — {cause}", pn(*player)),
            E::ClassLevelReached { player, card_id, level } => {
                format!("{}'s {} became level {level}", pn(*player), name(*card_id))
            }
            E::GameOver { winner } => match winner {
                Some(p) => format!("Game over — {} wins", pn(*p)),
                None => "Game over — draw".into(),
            },
            E::GameRestarted { starter } => {
                format!("Game restarted — {} takes the first turn", pn(*starter))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An exile is told once, whatever the engine needs to say about it.
    #[test]
    fn one_exile_is_one_event_on_the_wire() {
        let [card, other] = [CardId(1), CardId(2)];
        let from = |card_id| GameEvent::CardExiledFrom { card_id, player: 0, from: crate::effect::exile_from::BATTLEFIELD };
        let batch = [
            GameEvent::PermanentExiled { card_id: card },
            from(card),
            from(other),
            GameEvent::PermanentEntered { card_id: card },
            from(card),
        ];
        let exiled: Vec<CardId> = wire_events(&batch)
            .into_iter()
            .filter_map(|e| match e {
                GameEventWire::PermanentExiled { card_id } => Some(card_id),
                _ => None,
            })
            .collect();
        assert_eq!(exiled, [card, other, card], "a flickered card is exiled again");
    }

    #[test]
    fn client_msg_roundtrips() {
        let msg = ClientMsg::SubmitAction(GameAction::PlayLand(CardId(7)));
        let json = serde_json::to_string(&msg).unwrap();
        let back: ClientMsg = serde_json::from_str(&json).unwrap();
        assert!(matches!(
            back,
            ClientMsg::SubmitAction(GameAction::PlayLand(CardId(7)))
        ));
    }

    #[test]
    fn decision_wire_converts() {
        let d = Decision::Scry {
            player: 0,
            cards: vec![(CardId(1), "Island".into()), (CardId(2), "Forest".into())],
            mode: crate::decision::ScryMode::Surveil,
        };
        let w: DecisionWire = (&d).into();
        let json = serde_json::to_string(&w).unwrap();
        let back: DecisionWire = serde_json::from_str(&json).unwrap();
        match back {
            DecisionWire::Scry { player, cards, mode } => {
                assert_eq!(player, 0);
                assert_eq!(cards[0].1, "Island");
                assert_eq!(mode, crate::decision::ScryMode::Surveil);
            }
            _ => panic!("wrong variant"),
        }
    }
}
