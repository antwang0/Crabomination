# Client backlog (`crabomination_client`)

Bevy GUI work: visualization, UX, and refactors. Split out of
`ENGINE_BACKLOG.md` at the sixty-seventh pass, where it was ~400 lines
interleaved with engine items.

**The client *does* build in the routine container** — the base image just
lacks four system libs:

```sh
apt-get update && apt-get install -y libwayland-dev libasound2-dev \
    libudev-dev libxkbcommon-dev
cargo clippy -p crabomination_client --all-targets
```

(First build ~6 min. `apt-get install` without the preceding `update` 404s on
a stale index. A full debug build of the client is ~2.5 GB of `target/` and
can exhaust the session's disk allowance — `cargo clean -p
crabomination_client` afterwards.) So client code and its unit tests compile
and test here. Since 2026-12-22 it runs here too, software-rendered: slow, but
enough for screenshots and for clicking through a match:

```sh
apt-get install -y mesa-vulkan-drivers libxkbcommon-x11-0 xdotool
Xvfb :21 -screen 0 1600x900x24 &
# config.toml: render_quality = "low" (llvmpipe has no 2x MSAA, and the
# default Medium quits on it)
DISPLAY=:21 VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json \
    target/debug/crabomination_client --window 1600x900 --host-lobby
```

`xdotool` needs `windowfocus` before keys (no window manager), and `import
-window root` takes the picture; `--screenshot` ignores the mouse. Two clients
want an `XDG_CONFIG_HOME` / `XDG_DATA_HOME` each. Without those libs the
crate silently rots: it had been broken since `CounterType::Fungus` landed,
because two exhaustive counter-label matches were never updated. (It
happened again with `CounterType::Task`, fixed 2026-12-13: a new counter
kind needs arms in `counter_coins.rs` and `counter_tooltip.rs`.)

Shipped rows were dropped in the same pass unless they carried an open
residual; bodies are otherwise verbatim.

## Open, seen while fixing batch 25's client items (2026-12-23)

- `auto_advance_p0` sends a pass every frame while the view still gives you priority, so a slow link can send extras.
- winit 0.30.13 panics now and then when the mouse is unplugged on Wayland ("failed to get pointer data", a pointer event
  after the release; once in ~100 unplugs in a nested KWin, 2026-12-24, with and without `deck_drop::wayland`).
- A pod's Medium and Hard are the same bot. In a duel Medium beats Easy 87 % (FRA) and 72 % (SOS) of the time, and Hard beats
  Medium 76 % and 68 % (ML_NOTES x77, 2026-12-25).
- Not seen on screen, only tested or read: spectator view, lobby, LAN host, reconnect, keymap clash row, legend-rule
  buttons, chess clock, animated and transformed cards, pad input.

## Combat and spell feedback (2026-12-17)

- The dark stat badge shows current power and remaining toughness. A gold
  arrow points to estimated remaining toughness after combat. A red skull
  means a projected death. The estimate assumes default damage assignments.
- Hover a keyword medallion for a reminder. The stopwatch flags a temporary
  stat change, saddle or attack restriction. Hold Alt for the card details.
- The leading stack arrow shows its direct effect when known. Ability
  arrows have violet diamond heads, blocks have shields and attack plans
  have a crossguard. The client infers resolution from a shrinking stack
  and suppresses the pulse for spells reported countered.
- A matching removal and addition on different cards in consecutive
  events animates a transfer. For a visual check use the layout fixture
  with `--stack-depth 3 --impacts 0.2` or `--combat declared`.

## UI ideas from a third screenshot read (2026-12-13) — open (six shipped)

12 harness screens at 1920x1080 (duel, pod, stack, scry, triggers, attack
plan, hover, settings, puzzle, menu, deck picker, draft), read against this
file and TODO; each idea was grepped for in both and in
`crabomination_client/src` first, and none was there. Nothing was played by
hand. The shipped ones were checked in after-screenshots of the same
fixtures (`scripts/client_shot.sh`), not in a played game.

- ✅ **Attack planning hides the blockers' stats.** Focus dimming faded the
  opponent's creatures with their overlays, so "3/4", "11/11" were grey on
  grey while you picked attackers. Now `focus::context` marks the other
  side's untapped creatures while you declare attackers: their faces dim to
  50 % (not 38 %) and their overlays don't fade (`FocusContext`). Not done:
  the mirror case (your creatures while you declare blockers are already
  the lit choices).
- ✅ **Stack arrows say which spell is which.** `gizmos::
  stack_arrow_emphasis`: the item that resolves next draws at full
  strength, the rest at 30 % alpha and thinner; hovering a stack card or
  its stack-panel row shows only its arrows.
- ✅ **Untapped mana at a glance.** An "open N {U}{R}{G}" chip per player
  (`player_stats::open_mana_label`): untapped permanents with a {T} mana
  ability, summoning-sick creatures without haste left out, colours from
  the ability text, "+any" for any-colour sources. Counts sources, not
  mana (a Sol Ring is one), and doesn't know a source's other costs.
- ✅ **Split, room and battle cards on their side.** `oracle::
  reads_sideways` (a Battle, a Room pair, or two instant/sorcery faces
  that aren't an adventure or aftermath) turns the hover preview, the Alt
  peek and a draft-pack zoom (`draft::update_draft_sideways_zoom`, beside
  the hovered tile) to landscape (`ui::spawn_card_image`). Aftermath cards
  stay upright: their first half reads that way.
- ✅ **The draft pack's empty bands are geometry, not scaling** (2026-12-25, the
  picks beside the pack). First filed
  as "uses half the screen"; read: `compute_pack_card_width` already sizes
  the tiles to the window, and at 8 columns the width binds, so the
  ~200 px above and below is what's left. The fix is the D list's "picks
  column beside the pack" (fewer columns, taller cards), not a scale.
- ✅ **An empty game log is a blank dark bar.** It now reads "Game log:
  nothing yet" (`LogEmptyHint`) until the first entry.
- ✅ **Two-digit counter quantities** (2026-12-17). The coin carries one
  symbol and the dark tag beside it shows the quantity and type together.
  Checked Walking Ballista’s “11× +1/+1” in the 1920×1080 duel fixture
  with `--stack-depth 5`.
- ✅ **The hand sits on the land row** (2026-12-25: the table is drawn larger and
  the rows sit clear of the fan). Seen: in a duel at 1080p the fan covers
  the lower third of the viewer's land / artifact row. Sink the hand below
  the edge until hovered (rises on hover), which also frees room for the
  camera fit. Not taken in the 12-13 batch: it moves the camera fit, which
  wants a played game to judge.

## UI ideas from a second screenshot read (2026-11-27) — open

38 harness screens captured offscreen at the tip (`scripts/client_shot.sh`,
debug build) and read against this file and TODO; each idea below was
grepped for in both and in `crabomination_client/src` first. "Seen" = in a
screenshot, "read" = in the code; nothing here was played by hand.

**One crash, found on the way**
- ✅ **A directly launched debug client overflows its match thread's stack.**
  Fixed 2026-12-13: every local match thread starts through
  `menu::spawn_match_thread` (named `crab-match`, `ENGINE_STACK_BYTES`);
  `--layout-fixture 4 --viewer-out` captures without `RUST_MIN_STACK`.
  The report as filed:
  `--layout-fixture 4 --viewer-out` aborts 3/3 (`thread '<unknown>' has
  overflowed its stack`, exit 134) and captures fine with
  `RUST_MIN_STACK=33554432`. The client starts every local match with a plain
  `std::thread::spawn` (`menu.rs:1999`, `:2139`, `:2244`, `:2264`,
  `game_over.rs:672` / `:684`): 2 MB, where `server::ENGINE_STACK_BYTES`
  (32 MB) is "the stack every thread that resolves effects is built with".
  `cargo run` hides it (`.cargo/config.toml` sets `RUST_MIN_STACK`); the
  screenshot scripts and a shipped binary don't. Fix: `thread::Builder::
  new().stack_size(ENGINE_STACK_BYTES)` at those sites.

- ✅ **Counterspell is "castable" with nothing to counter** (2026-12-24, see
  "Clarity at the table"). As filed: its green
  ring on an empty stack in the plain duel fixture. Run (a throwaway test,
  not kept): two Islands, Counterspell in hand, empty stack, own main phase →
  `castable_hand_cards` contains it (a Bolt with no red source is correctly
  absent). `affordances.rs` says a targeted spell with no legal target is
  rejected (CR 601.2c); for this one the probe cast is accepted. Not
  root-caused — an engine item. It also feeds `has_instant_play`, so with
  {U}{U} open the client stops at every window (next entry).

**A. Flow of play**
- ✅ **Opponent-turn stops** (2026-12-13; the second key is still open). On
  the opponent's turn an Auto step now stops, play or no play, only for
  `auto_advance::opponent_window_worth_a_stop`: something on the stack,
  their end step, or declare-attackers / blockers / first-strike damage
  with a creature attacking (in a pod, attacking anyone). Always / Skip in
  the phase chart still win. As filed: a window auto-passes only
  when `!has_instant_play`, so one castable instant or payable ability stops
  the game at every priority window of the opponent's turn — up to ten
  Spaces a turn with a Bolt and a Mountain. `N` passes through their spells
  too; `E` is a single pass on their turn. Wanted: default stops with a play
  available = something on the stack, attackers declared at you, their end
  step (the phase chart still overrides); and a "pass until something
  happens" key that keeps stopping for their spells.
- ✅ **Every prompt names the card that asks** (2026-12-13).
  `PendingDecisionView::source_name` (engine: `PendingDecision::
  source_card_name`, the actor's view only, `None` face down) and a header
  row over every decision modal (`decision_ui::add_decision_source_header`):
  thumbnail + name, hover previews the card. Target prompts skip it (their
  title already names the card). As filed: "Scry 3", "Choose a
  color", "Discard 1 card" with no source. Read: `DecisionWire::ChooseColor`
  has a `source` the modal doesn't print; `Scry` / `Discard` /
  `SearchLibrary` carry none. A source on `PendingDecisionView` + its
  thumbnail in the modal header.
- ✅ **Look at the board under a prompt** (2026-12-13; the banner dock is
  still open). Hold J (`Action::PeekBoard`; B is taken by colour prompts'
  WUBRG keys) and every decision modal hides until release
  (`modal_keys::peek_under_decision_modals`). As filed: the scry / search / order
  modals cover both creature rows; nothing hides them (no hold-to-peek key in
  `decision_ui` / `modal_keys`). Hold a key to fade the modal. Same family:
  the discard / put-back banner sits over the viewer's creature row while the
  pick is in the hand below — dock it above the hand.
- ✅ **Library search: filter and group** (2026-12-25). Read: `card_pick` scrolls a flat
  grid. A 99-card search wants a type-to-filter box and choosable cards
  first (unchoosable ones folded away, not dimmed in place).
- ✅ **Scry / surveil / order by drag** (2026-12-25). Seen: per-tile ← → buttons and a
  click-to-toggle "Top" caption. Two rows (top, bottom) and drag between.
- **Remember a trigger order.** No "always this order" for the same set of
  sources (grep: nothing stores one).
- **Ask for attention.** No `request_user_attention` anywhere: a bot search
  or a remote player ends while the window is behind another and nothing
  says it is your move (the YourTurn sound cue is the only signal).

**B. Reading the table**
- ✅ **HUD chips explain themselves on hover** (2026-12-13). A generic
  `HoverTip(String)` (`systems::hover_tip`, 0.3 s dwell, popup under the
  chip) on every stat chip (`player_stats::stat_chip_tip`, exhaustive over
  `StatChipKind`), the life / poison / commander chips, and the pod table's
  zone, life and vitals chips. Harness: `--hover-tip TEXT`. As filed: "⬯7/7 ▤60 ↟4 ⌧2 ☣3/10";
  F1 legends the six colours, not the glyphs. `player_stats.rs` has no
  tooltip. One line each ("Hand 7, maximum 7").
- ✅ **"Why not?" on a hand card with no ring** (2026-12-25). Hover says what the card is,
  not why it can't be cast now (short {U}, sorcery timing, no legal target).
  The engine's rejection of the same cast carries the reason; today it only
  reaches the log, raw, after a click.
- ✅ **Far-side cards upright** (2026-12-24, for everyone, not an option). Seen: every opponent permanent is
  drawn rotated 180°, so its name and text are upside down until hovered.
  A "cards face me" setting, as Arena does; table realism stays the default.
- ✅ **What happened on their turn** (2026-12-25). No recap anywhere (grep): at the start
  of your turn, three lines — played, cast, attacked, life change — from the
  events the log already has. The log itself is half "Step → …" lines in a
  bot pod (seen), which is the event-filter ⏳ below.
- ✅ **Pods: follow the active seat** (2026-12-29, "Twelve more", 6).
- **A place for the player as a target.** Seen (`--combat plan`): attack
  arrows end on a ring floating over the opponent's back-row lands.

**C. Getting into a game**
- **Modern is one matchup.** Read: `build_demo_state()` — BRG combo vs
  Goryo's Vengeance, every game, unless a decklist is imported. A duel deck
  picker like Commander's (stock lists + Your Decks, and the bot's deck).
- **Sealed: open a pool and build it.** Read: Sealed deals two generated
  decks (`CRAB_SEALED_DECK` is the only way to bring one). The draft
  deckbuilder on a six-pack pool, starting from the learned builder's list
  (`sealed_opponent_build`) with a "Suggest" button.
- **Opponent strength.** Read (`menu/bots.rs`): one pilot, env vars only.
  Random, heuristic and the net search all exist; the menu needs the
  dial (TODO's "Multiple Difficulty Levels" predates the bots).
- ✅ **Deck picker rows** (2026-12-25: tiles, without the side pane). Seen: text only, "(GU)" where the client has mana
  pips, long names wrap and clip ("Zndrsplt/Okaun"). Pips, sort by power /
  colour filter, and a side pane: commander art, Oracle text, curve, the 99.
- ✅ **Drop a decklist on the window** (2026-12-24, "Dropped decklists").
- ✅ **Continue** (2026-12-25, "Fourteen at once", 12).
- ✅ **The menu shows no cards.** Three of the format's cards are fanned beside
  the menu, where the window is wide enough (2026-12-22).

**D. Learning and review**
- ✅ **Puzzles keep score**: solved ticks, Next / Try Again, written titles, and
  groups by what they are about (2026-12-25, "Puzzles").
- ✅ **Win chance over the game** is the strip in a replay's panel (see
  "Replays"), with the turning points under it.
- ✅ **Spectate controls** (2026-12-29, "Twelve more", 8).
- ✅ **Log: copy / save / search** (2026-12-24, see "Twelve at once").
- ✅ **Draft** (2026-12-25, without a grade chip). Seen: pick help is a "#12" in small type at the card's foot,
  picks live on another tab, the footer is "0:0 1:0 2:0" text. A grade
  chip, a picks column by mana value beside the pack, bars for the curve.

**E. Polish**
- ✅ **One settings panel** (2026-12-25). Seen: the in-game Esc panel has speed, quality,
  UI size, colors, take-backs; sound volume, reduced motion, the win meter and the
  shortcuts list are main-menu only.
- ✅ **Body text** — see "Text font" below.
- **Small windows.** Seen at 1280x720: the hint panel's last line runs off
  the bottom edge; a duel hand shows its top half only; in a pod the P/T
  chips are as big as the cards (chips don't scale with card size).
- **Mulligan prompt.** "Mulligan N — keep this hand?" could count lands /
  spells and say play or draw.
- **Raw ids in the log.** Seen: "Bot 1 drew #197" (with D's raw-text items).

## Code audit, ten areas (2026-11-23) — fixed (the last of it 2026-12-22)

Ten read-only auditors, one per client area, ~70 findings. The five that
changed game actions were fixed the same day (the trample split, the keyboard
selection eating mouse clicks, choose-N repaint, the stuck pass-until, the
sticky `AuditTarget`); the rest on 2026-12-22. What was wrong, and where the
answer lives now; paths are `crabomination_client/src/` unless they start with
`crabomination/`.

**A. The client made, or blocked, the wrong game action**
- ✅ A picker (alternative cost, times to pay, split half, modes, helpers) or a
  card's menu has the keyboard to itself, closes when the turn moves on
  without it, and goes with the match (`popups::Pickers`). Enter and Space also
  cast the hovered card or passed, and an old picker outlived the game.
- ✅ Attack All sends `cv.legal_attackers` (`input.rs::attack_all`), which is
  empty once the attack is declared. It decided by itself: one "can't attack"
  creature got the whole batch rejected; a stolen hasty creature was never
  included.
- ✅ Pods: only a seat that is attacked is asked for blocks
  (`ClientView::declares_blocks`, `may_declare_blocker`; CR 509.1a).
- ✅ End Turn and Next Turn can be pressed at any time. A press made too early
  waits, the button says "on", and a second press calls it off
  (`FastForward::end_turn` / `next_turn`, `press_turn_buttons`).
- ✅ Rematch starts the same game again, whatever it was: a puzzle, a draft, a
  sealed or imported deck (`menu::MatchStart::again`).

**B. The board or a panel showed the wrong state**
- ✅ Everything one match left for the next goes in one place on the way out
  (`systems::fresh_match`): life history and ticker, match stats, clocks, a
  hint still being thought about, the puzzle's verdict. A new per-match
  resource belongs in its list.
- ✅ Battlefield rows, clicks and the abilities menu go by `controller`; every
  seat has a graveyard pile and a target zone (`card::sync_seat_piles`); a
  crewed Vehicle or animated land stands with the creatures.
- ✅ A card that transforms, turns face up or becomes a copy is repainted
  (`visual_sync::sync_battlefield_faces`), and a back face finds its art
  (`scryfall::card_asset_path`: the prefetch saves it as `<back>_back.jpg`).
- ✅ A card that leaves flies to where it went: graveyard, exile, command zone
  or library (`visual_sync::gone_to`).
- ✅ The combat preview is of the damage still to come (server
  `view::combat_preview`); so is the lethal-commander banner
  (`commander_ui::strikes_left`).
- ✅ Once blocks are declared an attacker is no longer called "unblocked"; the
  hint line says what comes next, for attacks and blocks.
- ✅ "Zzz" shows on a creature only in its controller's turn.
- ✅ The low-life alarm asks what the worst single opponent could do
  (`player_stats::viewer_threatened`), not all of them together.
- ✅ The Alt peek and the zone browsers follow the game while open, the
  browsers at the same scroll. A double-faced card shows its other face.
- ✅ The chess clock starts with the match and stops with it, and a seat is not
  billed for the bots' thinking (`server::bill_clock`). The rope stays up while
  you tap mana by hand; the server sends what is left of it.
- ✅ A spell on the stack that targets a spell names it (`ClientView::name_of`).
- ✅ The turn-order strip turns round with Aeon Engine
  (`ClientView::turn_order_reversed`).
- ✅ Match history keeps a pod game from the moment you are out of it, and a
  lobby's game under its own format. Puzzles, saved boards and cards on test
  are not games.
- ✅ Moving a card in the draft's deckbuilder leaves a splash's lands alone,
  and a split you set yourself; every draft screen has Leave draft (it asks
  once).

**C. Keyboard and pad dead ends**
- ✅ Every prompt, picker and menu is walked with the arrows
  (`modal_keys::ModalRoots`), from its first real button. Cards to pick from
  your hand come before the buttons: arrows to one, Enter picks it.
- ✅ Pad presses are in before anything reads the keys. A shortcut moved to
  W A S D or a digit takes that key over; one on Enter or Tab says what else
  fires. Done works while a key is being asked for.
- ✅ The auto-rematch count is a text field like the others
  (`TextInputGuard`). X opens an empty bug prompt.
- ✅ `~` works in a deck path.

**D. Wrong or raw text**
- ✅ Refusals say why in words and name the card (`GameError`'s messages,
  `net_plugin::name_cards`), and the log speaks of steps, counters and mana by
  their names (`net::fmt_for_log`, `TurnStep::label`, `CounterType::label`,
  `CreatureType::label`).
- ✅ Prompts name the right pile: Brainstorm's cards go on top, a look at the
  top of a library isn't a search, a card from the hand is picked in the hand,
  and ordering the bottom says so (`DecisionWire`'s `bottom`, `library_of`,
  `from_top`; `server/view.rs::decision_wire`).
- ✅ Names where there were seat and card numbers: who may play an exiled card,
  who plays a controlled turn, who draws, whom a curse is on, what a blocker
  blocks. Seat 0 of a draft or sealed match has your name, not "You".
- ✅ Plurals (`ui_kit::count`); the land-drop chip only on its player's turn.
- ✅ Labels with a key in them follow a remap (`keybinds::key_text`).
- ✅ "On the play" and "your priority" aren't danger-red.
- ✅ The Alt tooltip says each ability, equip cost and ward once, with its real
  cost; so do the recast badges.
- ✅ The legend rule's buttons tell the copies apart: size, counters, what is
  attached, tapped or not. The draft's picker shows the colors the opponent
  will play, and a round with a Lore Seeker booster counts its picks.
- ✅ Render quality changed in a match is saved.

**E. Found while checking the above in the running game**
- ✅ An ability paid by tapping lands yourself was used twice: it was sent
  again whenever the pool changed, and paying for it changes the pool. It is
  sent once for each source tapped, and never while an answer is out
  (`net_plugin::PendingCast`).
- ✅ Surrendering a puzzle whose answer is to hold back "solved" it
  (`ActivePuzzle::missed`).
- ✅ An opponent's draw is "drew a card", not "drew #66"; an exile is logged
  once (`net::wire_events`).

## Playing together, and again (2026-12-22) — shipped, with residuals

The server's half is `server/lobby.rs` (protocol 2 and later); an older server's lobby
leaves the new controls out (`ServerLink::has_table_rules`).

- ✅ **Play Again** on the end screen of a server's match goes back to its
  table: same invite, rules, seats, decks and bots. The first one back sets it
  up again; the others' seats are held for 3 minutes, in which nobody else can
  take them, and starting gives them to bots. The server keeps a table for 10
  minutes after its match.
- ✅ **Two, three or four seats** at a Commander table. A Commander duel's
  Standard bot is the heuristic, as in a local one.
- ✅ **Your own deck in Modern**, checked by the format's rules. The others
  only see that you brought one, not its name.
- ✅ **A timer for each move** (off, 30 s to 5 min), which was the server
  owner's to set (`CRAB_ACTION_TIMEOUT_SECS`, still the default for every
  table there). After it runs out twice in a row on someone, they get 3 s at
  a time until they do something.
- ✅ **The host can take someone off the table**, and any bot, not only the
  last one added.
- ✅ **The game calls you back** (`systems::attention`) when it has waited on
  you for a second, or someone sits down at your table, while you are in
  another window: the taskbar entry flashes and the title says why. A browser
  tab changes its title.
- ⏳ A player taken off a table can come back under a new connection. A match
  picked up after a server restart has no Play Again (`TableRecord` doesn't
  keep the lobby's name, code and decks). The
  flashing was checked as an X11 hint only, and the browser's title only
  type-checked.

## The deck builder (2026-12-22) — shipped, with residuals

`deck_builder`: every card on the left, the deck on the right. From the menu's
Build a Deck, a row's Edit under Your Decks, or the report on a list that
wouldn't import. Checked live under Xvfb at 1024x640, 1280x720 and 1600x900:
searching, clicking, commanders and partners, mending a list, saving, leaving,
playing. Not checked: a real GPU, a browser (type-checked only), or real card
art, which this container can't download.

- ✅ **Finding cards.** `cards.rs` reads the catalog once, on threads (2.4 s in
  a debug build): search over names, types and rules text, best match first;
  filters by colour, type and mana value. It leaves out what doesn't go in a
  deck (planes, back faces) and the 3,735 made-up Strixhaven fillers. Typing
  searches from anywhere, Enter takes the first card, and a wheel notch turns
  the page.
- ✅ **The deck** (`deck.rs`): a click adds, a right-click takes out, Undo goes
  back 200 steps. Curve, colours, average mana value, suggested basics, sample
  hands. "Legal only" (on by default) hides banned cards and those outside the
  commander's colours, and stops at the copy limit. What is wrong with a deck
  is told apart from what it hasn't got yet.
- ✅ **Commander** starts with choosing one, and offers a partner to those that
  can have one.
- ✅ **Saved decks can be changed** (`saved_decks::save_as`): saved over,
  renamed, never over another deck. A browser keeps them too, for its lobby's
  deck list; a draft's Save goes to the same place.
- ✅ `oracle.tsv` was a third short of the catalog: 22,144 names, now 34,286.
  The hover text shows for those cards everywhere.
- ✅ **Each format has its own cards** (2026-12-24, `crabomination::printings`):
  Black Lotus isn't offered for Modern.
- ✅ **Sealed pools and the deck net** (2026-12-23, `net.rs`,
  `crabomination::deck_helper`). Open a Sealed Pool (menu or builder) deals six
  packs of Secrets of Strixhaven or Reality Fracture as the deck's sideboard;
  a limited deck with more than 15 cards there is built from that pool alone.
  The net knows those two sets, and is there for SoS and Sealed decks of them:
  "Net's picks" sorts by what it would add next, Finish builds the rest around
  the cards that are in, Improve makes its best single swap. With a pool it
  also rates the deck against its own build of the same pool, in words: its
  percentages are too sure of themselves (ML_NOTES 2026-12-23).
- ✅ **Better cards for Commander and 60-card decks** (2026-12-24): Improve makes
  one swap at a time, by how bots do with such decks
  (`crabomination::deck_upgrade`), in the deck's colors, format and bracket. What
  Undo takes back isn't offered again.
- ⏳ The net has no say in cube decks, nor in a draft's own
  deckbuilding screen beyond its suggestion. It thinks on a thread (about 6 s
  for a pool in a debug build); in a browser it stalls the page instead.
- ✅ **Searches like Scryfall's** (2026-12-24, `query.rs`): `t:goblin pow>2`, with
  Tips beside the field to show how, and what it can't read said under it. Filters
  for set and rarity.
- ✅ **A card's art** (2026-12-24, `art.rs`): **Art** on a card, or a middle-click,
  shows its printings from Scryfall to pick from. It takes the place of the card's
  picture everywhere. Not in a browser, whose pictures are the server's.
- ⏳ No drag and drop. The art is one for a card, not for each copy or deck, and
  others don't see it.

`--deck-builder [PATH]` opens it from the command line, on the list at PATH.

## Best of three (2026-12-23) — shipped, with residuals

The rules of a match are the engine's (`crabomination::series`), for both kinds.
Against a bot it is the client's `series`: the menu's Match row (One Game / Best
of Three, kept between launches) and every deck played from there: stock,
drafted, sealed, your own. Online it is a switch among a table's rules, for the
two-player formats. Checked live under Xvfb at 1024x640 and 1600x900, online
with two clients, by surrendering games. Not checked: a match played out card by
card, or one between browsers.

- ✅ **The same two decks until a side has won two.** A draw counts for
  nobody. The game-over screen has the score; the opening hand's prompt too.
- ✅ **The loser chooses who goes first** (CR 103.1); a bot always goes first.
- ✅ **Sideboarding** is the deck builder with nothing but the deck and its
  sideboard: a limited deck's is the rest of its pool, with basic lands for
  the taking, a drafted deck's what was left out. A rematch starts from the
  deck as it was registered.
- ✅ A decklist's sideboard is outside the game in single games too, for a
  companion and what a wish finds. In Modern it takes the place of the stock
  Lessons.
- ✅ **Fixed: the first seat always went first**, in local games and in a
  lobby's (its host). `GameState::roll_for_first_turn`.
- ✅ Fixed: ten symbols written as `\u{…}` had no glyph and drew as boxes (the
  ◀ of "on the draw", which showed up once a player could be). The font test
  and `scripts/ui_fallback_fonts.py` read escapes now.
- ✅ Fixed: a Secrets of Strixhaven or cube decklist met the stock Modern combo
  deck, and a Reality Fracture one a Strixhaven deck (`menu::opponent_of`).
- ✅ **Online, the table is where a match goes on** (`server/lobby.rs`
  `Between`, protocol 3). After a game both go back to it: the score, who goes
  first (the loser's to say), Sideboard, Ready. The next game starts once both
  are ready. The server deals the decks it was brought and takes only the same
  cards back, divided another way; the other player doesn't see that you did.
- ✅ **A dropped connection doesn't cost the match.** Between games the seat is
  held for 3 minutes, as it is after a game, and the client dials back in by
  itself, every 2 s. A player who leaves, or isn't back in time, ends the match
  and the other is told; the host needn't wait (End Match).
- ✅ An illegal sideboard (more than 15 cards, or a fifth copy) is refused at
  the table, and a Modern game online uses the sideboard you brought.
- ✅ Fixed: a second game with the same seats had a bare table, without the
  players' colours and the outlines of their boards; and the dark cover over
  whoever was out stayed on the table behind the menu.
- ✅ **The bot sideboards** too (2026-12-24, `crabomination::sideboard`), by what it
  has seen of your deck, and History has the match as one.
- ⏳ A client from before protocol 3 can host a match and
  start its next games, but as a guest can't say it's ready. Dropping while in
  the deck builder loses the changes made there. The list of matches to watch
  doesn't say the score.

## Clarity at the table (2026-12-24) — shipped, with residuals

Built beside "Fourteen at once" on the same branch. Where both had made the same
thing there is one of it now, described there (5, 6, 7, 12 and 13).

- ✅ **The order of your triggers** is remembered for the same set of abilities in
  the same game, and "Always use this order" stops asking. "Ask me again" in the Esc
  menu undoes that and every other "always".
- ✅ **A spell that targets a spell needs one** (CR 601.2c): Counterspell was offered
  over an empty stack.
- ✅ **A person's payment is routed with care**: {B}{G}{G} off an Overgrown Tomb, a
  Swamp and a Forest was refused if the Tomb had come down first.
- ✅ **Low windows** (1024x640, 1280x720): the end screen's review scrolls and its
  buttons stay in sight, and the deck builder's search hint is whole.
- Q and O: read again after the change to Inter, "Hint (Q)" is plainly a Q.

## Downloads (2026-12-24) — shipped, with residuals

What a download is and how it is made: `packaging/`, the `download` feature and
profile, `.github/workflows/downloads.yml` (its header says how to release).
`src/install.rs` is where such a build differs: its files go in the player's data
folder, a crash leaves `crash.txt` there and says so in a box (Windows, Mac), and
Windows opens no terminal. `src/updates.rs` asks where GitHub's "latest release"
leads, once per start, without saying who asks; `CRAB_RELEASES` points it at a
stand-in.

- Its headings are in Unbounded. Mirano's file says that it may not be copied or
  distributed, and no other terms of the "Freebie" could be found; a build from
  source still has it, and so does whatever `web/build.sh` makes. With a license
  that allows it, drop the `download` feature of `crabomination_art` and the `cfg`
  on `theme::TITLE_FONT_PATH`.
- 🟡 Nothing is signed, so Windows and macOS warn at the first start. That takes a
  certificate (Windows) and a paid Apple developer account (Mac).
- 🟡 No installer or menu entry; no ARM build for Windows or Linux; no Flatpak.
- 🟡 On Linux a crash is only told in the terminal and in `crash.txt`.

## Repeat a loop, ask a bot why, endless puzzles (2027-01-02) — shipped, with residuals

"Do 1, 10, 12", of twelve ideas. Still protocol 13, which no release speaks yet.

1. **Repeat a loop** ✅ (`server/loops.rs`, client `systems/loops.rs`): the match keeps what was done this turn, and looks
   whenever a player is at rest whether they are back where they were with nothing used up (`Watch::look`). Then
   `LoopNews::Offer` brings up **Repeat That**, which says what a round is and what comes of one. `RepeatLoop { times }`
   plays it: the same actions, each about the same card if it is as it was, and otherwise about the newest like it (Kiki-Jiki
   copies another Pestermite every time). It goes on in slices of 50 ms between the other messages, is shown between two
   rounds only, stops at whatever differs, and is one undo point. Taken back, it is offered again
   (`Watch::taken_back`): that is how a wrong number is put right. Other people allow it first, by the take-back's way (`undo::For::Repeat`). In the record it
   is between two `repeats` lines, and one step of a film.
2. **Ask a bot why** ✅ (`server/why.rs`, client `systems/why.rs`): a bot's search tells what it found of each move
   (`game_record::searched`), and the match keeps that with the position for the last 80 moves. `BotMove { id }` comes before a
   move's events, so the log's line about it gets a **Why?**. A bot that doesn't search has its moves weighed when it is
   asked, as Hint's second press does for ours (`options::weigh`). A card that the asker hasn't seen isn't named
   (`why::Eyes`). Off where hints are, and for an opponent that doesn't play to win the whole game
   (`Bot::plays_to_win`): the lessons' and the puzzles'.
3. **Endless puzzles** ✅ (`server/endless.rs`, client `systems/puzzles/endless.rs`): a board by level and number. Creatures,
   lands and tricks are drawn, the life is set to the most that still loses, and a full search of the turn checks that
   there is a way, against the best blocks, and that the obvious turns (attack with everything, tricks before or after) have none.
   Tries are counted and not timed, so a number is the same board on every computer. The first few hundred of each level are
   in `server/endless/*.txt` (`bot_puzzles --endless hard --list --many 100 --threads 4`). When a card in them, the search
   or how lands are tapped changes, `--endless hard --check` names the boards that are no puzzles any more; new ones go in
   their lines. Any other number is made on a thread, the
   next one while this one is played. `endless::Defender` blocks.

Fixed on the way:
- A board that was set up chose for its player: what a trigger targets, and whether it does ("may"). `Board::deal` didn't
  mark its players as ones who are asked (`its_players_are_asked`).
- A pile of 370 tokens stood like a tower before the other side of the table (`stack_stagger`, now no taller than a library).
- The ability menu of a card opened under the large picture of it, which waits now until the menu is closed.
- Closing the debug console crashed the game (`sync_debug_console_ui`). Something asked of a panel that is gone already
  ends our own builds only now; a published one writes it down and goes on (`went_wrong` in `main.rs`).
- Nobody online saw that another player wanted to take something back: the banner with Allow and Decline was made anew every
  frame, and one isn't shown before it has been measured (`sync_asked_banner`, and `net_plugin` marked `TakebackState` changed
  each frame). It was so since banners make room for each other in a small window.

Open:
- 🟡 A loop is only seen when it brings its player back to rest in the same step. One that needs a pass of the turn, or that
  another player has a part in, isn't.
- 🟡 In a browser a puzzle beyond the list is made a board at a time on the page's own thread, which stalls it for up to two
  seconds each.
- A replay doesn't show why a bot did something, though its record has the search (`{"search": …}`). `Eyes::open` is for that.

## Commander draft online, the champions, combos (2027-01-02) — shipped, with residuals

"2, 4, 6", of twelve ideas. Still protocol 13, which no release speaks yet.

1. **Commander draft at an online table** ✅ (`CommanderKind::Draft` in `LobbyFormat::Commander`, `server/draft_table.rs`,
   `series::Deck::commanders`, `DraftPick::also`, `DraftView::also`): two to six people, and bots in the other places of the
   pod of eight. Two cards are marked and taken together, and can be changed until everybody has picked
   (`DraftSession::mark_for_two`, `AtTable::also`). A deck that somebody didn't finish is built around a legend they have
   (`command_draft::finish`). Who was drafted leads the deck from the builder to the game, and for every game after it.
2. **Beat the champions** ✅ (client `champions.rs`, `famous_decks::champions`, `PartOf::Champion`): one famous deck against the
   winners of 1997 to 2004, a match each, won or lost. A draw is played again. The way through and the best of each deck
   are kept under `champions`.
3. **Combos** ✅ (`crabomination/src/combos.rs`, `combos/list.txt`, client `deck_builder/combos.rs`): what the deck has all of, and
   the cards that would make another with it: none that its format, its commander's colors or its pool rule out. 35,201
   of them, by `scripts/combos.py` (run it after a set, when `scripts/printings.py` has): those of two cards, and of three to
   five that at least ten decks play, without the ones that need a card of some kind. How one works comes from Commander
   Spellbook when a player asks (`deck_builder::combos::asked`), and isn't kept.

Fixed on the way:
- A bot with a name at a table's list crashed the game once the table was shown again (two `Pickable`s on one text).
  `a_table_shows_all_of_its_seats` draws every kind of seat.

Open:
- A browser can't ask Commander Spellbook (no CORS header), so there the steps are a link to its page.
- `bracket/combos.txt` is a list of its own: it has every two-card combo that counts for a bracket, however seldom it is played.

## The Climb, Commander draft, famous decks (2027-01-01) — shipped, with residuals

"Do 1, 2, 4", of twelve ideas. Still protocol 13, which no release speaks yet.

1. **The Climb** ✅ (`crabomination/src/climb.rs`, client `climb.rs`): one of five decks of 24 cards, and nine floors, every
   third a boss's with rules of their own. Each win brings new cards, a rule for the rest of the climb (`Boon`), or cards
   to leave behind; the first loss ends it. Its seed has everything, so a climb is a few numbers and the choices made. It
   and the record are kept under `climb`. `PACKS` and `LIFE` are how steep it is, by how often the Medium bot wins each floor
   (`how_far_bots_get`, ignored).
2. **Commander draft** ✅ (`command_draft.rs`, `CommanderKind::Draft`, `DraftPool::Command`, `PickAction::TakeTwo`): three packs of
   twenty of Commander Masters, Commander Legends or Battle for Baldur's Gate, two cards at a time. Sixty cards, as many
   copies as were drafted, two legends of one color each together, and a legend for whoever has none. Then the seven bots
   at tables of four, a run like the other drafts'. The deck builder can build the rest around who is chosen.
3. **Famous decks** ✅ (`famous_decks.rs`, `stock_decks/famous.txt`, client `famous.rs`): four decks of each World Championship
   from 1997 to 2004, as printed on the list cards of the World Championship Decks (Scryfall has them). Play one, watch
   bots do it, or open it in the deck builder.

Fixed on the way:
- All of the game's threads have stacks as deep as a match's (`main::deep_threads`, and `build.rs` for the first one on
  Windows): reading a whole card in a system ran out of the usual two megabytes in a debug build started without cargo.
  Bevy's pools alone weren't enough: the thread that draws helps with systems while it waits.
- A card's color identity is remembered where decks are drafted and built (`CardBrief::identity`).
- The art on deck tiles leaves the frame of the cards of the nineties out.
- Who is out of a table and leaves it has lost it: the bots stop (`drive_bots` looks at the inbox once nobody in the game
  is a person), the menu doesn't offer that game to go on with, and a draft goes on at its next table.
- A new pack's pictures come sooner: work on a picture that nobody shows any more is dropped (`card/mipmap.rs`), and a
  screen that is built anew keeps the pictures it had (`deck_tile::show_card_art`), where each pick read all of "Your
  picks" from disk again.

Open:
- The famous decks end in 2004, when those decks were printed for the last time.
- What was drafted and isn't in the deck stays out of a Commander match: a wish finds nothing of it.

## Options, a deck around a card, deck versions (2027-01-01) — shipped, with residuals

"Do 5, 8, 9", of twelve ideas. Still protocol 13, which no release speaks yet.

1. **Compare my options** ✅ (`server/options.rs`, `server/say.rs`, client `systems/compare.rs`): a second press of Hint
   asks for it. Each of the best three plays has a win chance from many deals of what can't be seen, and what the others
   did most often after it. `ClientMsg::CompareOptions` is answered by `ServerMsg::Options`, more than once as it goes on
   thinking. A play the numbers can't tell from the first says so (`OptionView::close`).
2. **A deck around a card** ✅ (`crabomination/src/deck_around.rs`, client `deck_builder/around.rs`): out of the 6,375
   Commander lists in `pod::target_decks`, those most like the card's own. For Commander and its kin at a bracket, and for
   sixty cards of any pool. Measured in ML_NOTES, "A deck around a card".
3. **Deck versions** ✅ (client `deck_versions.rs`, `deck_builder/versions.rs`): every save is kept beside the deck. A game in
   the history knows its deck's cards (`MatchRecord::list`), so a version keeps its matches through a new name or a way
   back; the bots' test of a deck is kept with its version too.

Open:
- Matches from before have no list, and count for no version.
- A version of an online deck is told by the deck's name at the table: one sent from elsewhere under the name of a saved
  deck counts for that one.
- The sixty-card decks come from Commander lists, and know nothing of the tournament decks of a format.

## Eleven more, and nothing locked (2027-01-01) — shipped, with residuals

"Do all except for achievements, I don't want anything blocked by unlocks." Still protocol 13, which no release speaks yet.

1. **Horde** ✅ (`horde.rs`): the last seat is an army whose library is its life. Those against it are one team with shared
   turns and life (CR 805), one to four of them, bots among them if there are seats left. `HordeView` tells when it comes
   and with how much. `Size::against` is fitted so that the Hard bot wins about every other game.
2. **Jumpstart** ✅ (`jumpstart.rs`, client `packs.rs`): thirty themes of twenty cards, six to a color.
3. **Momir** ✅ (`momir.rs`): the avatar is a vanguard card. A house that bans Universes Beyond has it out of the random
   creatures too (`RandomCards`).
4. **Rochester and Rotisserie** ✅ (`turn_draft.rs`, with Winston and Grid): for two to four, against bots or online.
5. **Two at one computer** ✅ (client `shared_screen.rs`): two seats of one match in one client. Each has their own recap and
   fast-forward; a cover goes over the table between them, unless they are partners.
6. **A bigger Adventure** ✅ (`adventure.rs`): a second road, rules of their own (`Twist`), a best of three with the last one
   of each place, several adventures. Every place is open from the start, on both roads.
7. **Bots with character** ✅ (`characters.rs`, `server/in_character.rs`): who a bot is comes from its seat's name, so it is the
   same after a reload, at another server, and in the next game. A style changes how it attacks, never how well it plays
   the rest: `bot_ladder` and the actors have no characters.
8. **Keep or Mulligan?** ✅ (`opening.rs`, client `deck_builder/keep.rs`): both answers are played out against decks about as
   good, for two with sixty games each, for four with 24.
9. **Your Numbers** ✅ (client `systems/numbers.rs`): a page of History, from the games kept there. What was in the hand or on
   the table at some time of a game counts as drawn.
10. **Touch** ✅ (client `systems/touch.rs`, `web/touch.js`): a finger is the mouse, so every screen has it. `--touch` makes the
    mouse a finger, to try it on a computer.
11. **Cards in your language** ✅ (`crabomination_art/src/languages.rs`, setting `card_language`): the pictures, and a card's own
    name where one is written beside it. Scryfall has them; where it has no printing in the language, it is the English one.

Fixed on the way:
- The hand drawn to begin with, and after a mulligan, is of the size the cards say (Sovereign's Realm, a planeswalker's or
  a vanguard's), not always seven.
- In a team's shared turn, everyone discards down at cleanup (CR 805, 514.1); only the first did, if a person was asked.
- `1`, `2` and so on press the numbered answers of a prompt, where they moved the camera.

Open:
- Never tried on a real phone or tablet, nor in Safari.
- A tournament has no Horde or other variant.
- Two at one computer are two: a third can't join them there, and the two can't sit at a table online.
- Names in the log, in lists and in the deck builder stay English in any language, and so does rules text beside a card.

## Twelve things to play (2026-12-31) — shipped, with residuals

"Let's add a few more features first." Still protocol 13, which no release speaks yet.

1. **Draft and Sealed with any real set** ✅ (`crabomination/src/boosters.rs`, the list to pick from in `sets.rs`): what a set's
   boosters have, and how rare each card is there, comes with the printings (`scripts/printings.py`). Fifteen cards
   whatever the set's were. Against bots and at a table online.
2. **Look back at your draft** ✅ (`look_back.rs`): every pick with its pack, what was taken, what the bot would have, and what
   came around again. From the draft's page, its deck screen, and the deck builder at a table online.
3. **Drafts for two** ✅ (`turn_draft.rs`, client `systems/draft/turns.rs`): Winston and Grid, against a bot or online.
4. **Daily Draft** ✅ (`daily.rs` in both crates): the date alone makes the set and the packs. A report is a code; whoever reads
   it drafts the same packs again to see the picks. Nothing goes over a server.
5. **Adventure** ✅ (`adventure.rs` in both crates): five places of four, each with a face, a color pair, a taste in cards and a
   skill; packs of the place's set for a win. The collection is the sideboard of one deck, which the deck builder changes
   as it would a pool. Kept as `adventure`; a match that was left counts once it is gone on with.
6. **Your mistakes as puzzles** ✅ (`server/mistakes.rs`, client `mistakes.rs`): the search that plays the Hard bot plays on from
   what was done and from what it would have done; the choices that cost most are kept as positions to try. An answer is
   judged the same way, so a third way that is as good is right too. Duels against a bot only, and not in a browser.
7. **Set up a board** ✅ (`board.rs`, client `boards.rs`): both sides' cards, life, poison and counters, and one of four goals. A
   board is text, to copy and to paste. "Make a Puzzle" in a replay starts from that moment.
8. **House rules** ✅ (`house.rs` in both crates): starting life, a free mulligan, Commander damage, a chess clock, against bots
   and for a table online.
9. **Every player for themselves** ✅ with 60-card and drafted decks, three to six players.
10. **Latecomers** ✅ (`server/late.rs`): whoever joins a game that is being played can have a bot's seat in it, unless the host
    said no.
11. **Kingdoms** ✅ (`kingdoms.rs`): Commander for four to six with a secret role each; the bots play by theirs.
12. **Brawl, Oathbreaker and Pauper Commander** ✅ as kinds of Commander, each with its own decks, pool and life.

Open:
- A board has no tokens, no spells on the stack and one phase to begin in, the first main phase. What a moment of a game
  had of those is named as it is taken over.
- What a game's record is judged by is a sample of games played on, so a small mistake can be missed or a close choice be
  called one: only what cost a good part of the chances is kept.
- A set the catalog has too little of isn't in the list of sets.

## Sessions to come back to (2026-12-30) — shipped, with residuals

"Is there a way to continue draft/sealed/sessions?" Still protocol 13, which no release speaks yet.

1. **A draft or a Sealed pool against bots is kept** ✅ (`runs.rs`): saved after every pick (`SavedPod`, with what the cards
   that matter in a draft noted) and with every change to the deck. The menu offers the latest; three are kept.
2. **All seven opponents** ✅: `AppState::Run` lists who is still to be played and how it went against the others, and the end
   screen leads to the next one. The first match against each counts.
3. **A table online is put aside without a game** ✅: during a draft, while decks are opened and built, between two games of a
   match, between two rounds of a tournament. Everyone there is asked (`server/lobby/rest.rs`, the same `Aside` as in a
   game), it goes on the shelf without a record (`Shelf::put`), and `TakeUp` opens it again: all other seats are held and
   no clock runs (`LobbyInfo::waits`) until everyone is back or the host seats bots. From then until its next game starts
   it goes back on the shelf by itself, a minute after the last one left or when the server closes; the time for the
   decks is written down as minutes left then, not as an hour (`Built::save`). In the client `lobby_ui/aside.rs`: the
   button, the question and whom the table waits for, with the invite to send them, on the table's page and over the
   draft and the deck builder.

Open:
- A table can't be handed to another host, only a game.
- It can't be put aside while a tournament's round is on, nor from the page of a duel in it.
- Someone who is still on the last game's end screen isn't asked; they hear of it when they press Play Again.
- In a browser a draft or pool is kept too, but an unfinished game is not.

## The next twelve (2026-12-29) — shipped, with residuals

Asked for after "Twelve more". Protocol 13.

1. **Continue another day.** ✅ `ClientMsg::PutAside` asks the table; once everybody who still plays agrees, the server
   writes the game down and hangs up (`server::aside`: `aside-<code>.json` beside its journal, 50 games, 90 days). The
   client keeps the code, the address and its seat's token (`asides.rs`), and comes back with `ClientMsg::TakeUp`, or by
   any invite with that code. Someone who isn't back yet is waited for without a clock (`NO_HURRY`). A game nobody comes
   back to after a crash is put aside too, rather than deleted.
   Open: the one-time token is on one computer; a player at another one gets in by their name alone, and with the name
   "Player" not at all.
2. **The host leaves, the game goes on.** ✅ Whoever closes the game (or the window, or hosting) while others play on
   their server is asked what becomes of it (`handover.rs`). The others are asked who can have it; everyone tries that
   player's server first; then it gets the game as if it was put aside, and they come to it by themselves
   (`server::handover`, `HandOver`). Until the new host has all of it, it goes on at the old one.
   Open: a player in a browser can't come along (it needs another port and a web socket to try), so with one at the
   table the game stays.
3. **Five and six seats** at an online Commander table. ✅ A leaning view (`lean_pose`) keeps your own hand on screen.
4. **Tournaments** ✅ for 4, 6 or 8, three rounds (`server::event`: pairings, standings, byes, opponents' match-win
   percentage; `server/lobby/hall.rs`: the table while it is played). Every duel is a match with a table of its own;
   a player has one token throughout, and comes back with it to their duel's next game or else to the standings
   (`lobby_ui/cup.rs`). A `PlayAgain` that comes before the server knows its match is over is held for up to five
   seconds (`Driver::see_to_early`).
   Open: it can't be handed to another host; it does survive a restart of its server.
5. **A harder Commander bot** ✅. Hard thinks ahead with three or more players too (`MctsConfig::for_pod`: 256 rollouts within
   two seconds, on up to four threads), where it was Medium by another name. One seat of the
   same with only 64 rollouts won 386 of 1,200 games against three Medium bots, 1.29x its share, 95 % [1.20x, 1.37x]
   (ML_NOTES "x79c"). In a browser Hard and Medium still play alike there, and the menu says so.
6. **Bots offer deals** ✅ (`Deals::bots_offer`): a truce when they are in trouble, "attack them instead" when someone is
   too far ahead. Never twice in three turns, nor to someone who just declined. **Deals from bots** in the settings
   (`ClientMsg::BotDeals`), and none in a lesson.
7. **A deck by its link** ✅ (`deck_link.rs`), wherever a list can be pasted or a file opened. Archidekt only: its staff
   say reading its API is fine ([thread](https://archidekt.com/forum/thread/40353)), though it is undocumented. The
   other sites have no stated way in, so the game says to copy the list. Not in a browser, which may not ask another site.
   Tried on fourteen real decks (2026-12-30): every card known. The old ones have `null` where newer ones say yes or no.
8. **Test Deck** ✅ in the deck builder (`crabomination::deck_test`, `deck_builder/trial.rs`): 60 bot games at a time in
   the background against the game's own decks nearest in strength, with the win rate's 95 % interval.
9. **Official rulings** ✅ beside a card's text while Alt is held (`crabomination_art::rulings`, `systems/rulings.rs`),
   from Scryfall, looked up once and kept on disk. Not in a browser.
10. **More lessons** ✅: Answering Spells, Fights in Combat, Commander (`lesson/{answers,combat,commander}.rs`). The coach
    works from the position, not from a script, so another play only changes the advice; the tests have a pupil who
    does as told win each of them, and one who wanders still get advice.
11. **Controller** ✅ (`systems/gamepad.rs`, `keybinds.rs`). The left stick is the mouse, the right one its wheel; the
    D-pad is the arrow keys at the table and steps from button to button on every other screen (`Jump`), lists
    scrolling along. What it does goes in as window messages ahead of picking, so every screen that takes a mouse takes
    a controller. While one is in hand, labels and hints name its buttons as printed on an Xbox, PlayStation or Nintendo
    one (`PadMake`), and the help is a page of them; the next key or mouse move brings the keys back. Live with
    `--pad FILE` (`layout_harness`), a stand-in for one.
    Found on the way: ← and → went by the order the cards were drawn in, not as the sorted hand lies
    (`kb_cursor::in_sight_order`).
    Open: no real controller has been tried, and typing needs a keyboard.
12. **Bots in the browser, and a website** ✅ (`local_match/browser.rs`, `web/match.js`): the engine plays the match in a
    worker, a step at a time (`server::steps`: the match loop is `async`, and a thread is one way to run it). Against bots,
    watched, a draft, sealed, the lessons and the puzzles. `web/build.sh --site` makes the website, `pages.yml` puts it on
    GitHub Pages; [web/README.md](../web/README.md) has both. Sixty whole bot games (Commander, cube, sealed, SoS, Modern)
    ran to their end in Chrome, and sixteen (twelve of them Commander) in Firefox. Safari is untried.
    Found on the way, and mended everywhere: a Hint in Modern said to pass with a land in hand (the two tie in the search;
    `mcts_land_first` is on in every duel now); a puzzle's line lay on the welcome card's "Got it"; a match whose engine
    died just stood still, and says so now (`local_match/broken.rs`).
    Open: one worker thinks alone, so a bot sees less in its two seconds than on a desktop; an unfinished game isn't kept;
    and to play online from a page that came over HTTPS the server needs a certificate (`wss://`).

## Twelve more (2026-12-29) — shipped, with residuals

What was asked for after the first release. 2, 5, 7, 8, 10, 11 and 12 are protocol 12
together; an older server or player lacks them and plays on
(`ServerLink::speaks`, `ServerMsg::cut_for`).

- ✅ **1. Four players in a small window**: the rows of the others wrap beside the turn
  line, and the banners at the top stack below the corner panels
  (`systems/top_banners.rs`).
- ✅ **2. Update** in the menu (`updates.rs`, `install.rs`): it downloads the new
  version, unpacks it beside this one, has it say its version and puts it in this
  one's place; what fails leaves everything as it was. `--update` does the same from a
  terminal, which is how `packaging/try.py` tries it on each system. Two versions that
  can't play together are named.
- ✅ **3. Report a Problem** (`systems/report.rs`; X, the Esc menu, the end screen, and
  the menu after a crash) for Export State. It shows what goes along and opens it in
  the browser as a new issue, which the player submits. The game's state stays a file
  of theirs to attach.
- ✅ **4. IPv6** (`server/host.rs`, `server/port_map.rs`): a hosted game listens there
  too, and where the router can't open a port it is asked to let players in to this
  machine's own address (IGD 2, `AddPinhole`). The invite spells that address out.
- ✅ **5. Pointing** (`systems/pointing.rs`): `.` or a middle-click rings a card or a
  player for everyone.
- ✅ **6. Pods follow the turn** (`card/framing.rs`): the camera leans to whose turn it
  is, and a player who is out gives up their board.
- ✅ **7. Two-Headed Giant** (`variant.rs`, `game/shared_turn.rs`), against bots and at a
  table, where the host says who plays with whom.
- ✅ **8. Watching** (`systems/watching.rs`): pause, step and pace. The game on a server
  goes on, and what it sends waits in `Showing`. Those watching are named, and talk.
- ✅ **9. A replay as a file** (`replay/shared.rs`, `film::write`): Share in History
  writes a `.crabreplay` to Downloads; Replay Files lists those there, and one can be
  dropped on the window. It holds what is seen at every step, not the moves, so
  another version of the game shows it the same.
- ✅ **10. Players you know** (`players.rs`): on the Online page, with Look In and Invite.
  At a table, whoever is on the server without a game can be asked in, and is told.
- ✅ **11. Deals** (`systems/deals.rs`, `server/deals.rs`): offers with a few ready-made
  promises. The server tells the table what was agreed and who broke it. Bots agree
  where it does them good, and keep it.
- ✅ **12. A bot for a player who has stopped playing** (`server/stand_in.rs`), voted in
  as for one who dropped, a minute after the game last heard of them.

Found on the way: Chat and React under the turn buttons ignored the mouse in 0.1.0 (the
keys worked): they were a layer below the column they are in. And one head of a
Two-Headed Giant played on after the other was out (CR 810.8a, `apply_team_losses`).

Harness: `--show report|deals|offers|pointing`, `--heads`, `--history PAGE`,
`--watch-bots`.

Left:

- ⏳ IPv6 was checked against a router written for the test: this machine has none.
  Where the router doesn't answer, nobody can tell from inside whether it lets
  players in, and the lobby says so.
- ⏳ Behind a provider's shared IPv4 address and without IPv6 nobody can host: that
  takes a relay.
- ⏳ A replay to play on from, or with a best of three's games together, isn't in a
  file. A browser has no files at all.
- ⏳ A deal is one of six kinds, for one turn.
- ⏳ The list of players you know is on this computer only, and by name.

## Fourteen at once (2026-12-25) — shipped, with residuals

Seen under Xvfb at 1600x900 and 1024x640, in fixtures and in games clicked
through; 14 with two clients at a table online.

At the table:

- ✅ **1. Cards you can read.** A permanent is its art under a large name
  (`card/table_face.rs`, drawn into an asset path that says what is on it and
  served by `scryfall::CardPlaceholderReader`), its power and toughness are always
  on it (`systems/pt_label.rs`). Hovering shows the whole card, and **Cards on the
  table** in the settings has whole cards back.
- ✅ **2. Opponents' cards face you.**
- ✅ **3. Larger cards.** The steps run along the top under the turn line. What you
  act with is one column at the lower right: the stack's text, how the combat
  stands, the prompt, your life and mana, the turn buttons. The camera fits the
  table to what is left (`card/framing.rs`).
- ✅ **4. Nothing written over a card covers something else written there**
  (`card/cover.rs`): stats, counters, combat chips, counts and keywords are fitted
  onto their card, clear of its neighbours and of cards lying over it.
- ✅ **5. Why a hand card can't be played**, over its text (`systems/why_not.rs`):
  "Needs {1}{G} more", "No legal target", "Stopped by Rule of Law", or whose move it
  waits for. The server asks the engine by a dry run and puts its answer in words
  (`game/refusals.rs`, `ClientView::hand_refusals`; an older server sends none). What
  it can't be sure of it leaves unsaid.
- ✅ **6. A recap** of the others' turns as yours begins (`systems/recap.rs`). B shows
  and closes it, and the settings can stop it coming up by itself.
- ✅ **7. Choices**: drag cards to order them or to the other pile, and a library
  search has a field that takes the deck builder's queries, with the cards you may
  take first.
- ✅ **8. Every setting during a game too**: one list for both
  (`systems/settings_menu.rs`). **Card pictures** is new, full art or usual frames.

Around it:

- ✅ **9. Decks as tiles** with their commander's art and colors (`deck_tile.rs`).
- ✅ **10. Draft**: the picks beside the pack by mana value, and larger cards.
- ✅ **11. The lobby** has your deck, and the button for another, in your seat.
- ✅ **12. Continue** (`unfinished.rs`): every local game against bots keeps its
  journal, and the menu offers the last one that wasn't finished, after a crash as
  well. The log, the stats and the replay come back with the board.
- ✅ **13. Puzzles** are grouped by what they are about and remember which you
  solved. The verdict has its own buttons: the next one, the same again, the list.
- ✅ **14. Your Look** (`looks/`): the art of any card as your portrait, playmat or
  card back. Only the cards' names are sent (`crabomination::look`,
  `ClientMsg::SetLook`, protocol 11), so nobody can show anyone a picture of their
  own. **Others' looks** hides their playmats and backs. Backs are drawn like the
  faces (`card/back.rs`): the usual one, with the art in its oval. Harness:
  `--looks` gives every seat one, `--menu --your-look` opens the page.

Left:

- ⏳ A chosen printing of a card (**Art** in the deck builder) shows in your look for
  you only; others see the picture they have of it.
- ⏳ Bots have no looks.
- ⏳ The reason speaks of casting a card the ordinary way. A card whose other half or
  other cost could still be paid for says nothing.
- ⏳ A browser keeps no unfinished games: the journal is a file.
- ⏳ A player's look is read when the match starts: change it during one and only you
  see it until the next.

## Twelve at once (2026-12-24) — shipped, with residuals

- ✅ **Cards** in the menu, the deck builder and a lobby's rules: Standard, Pioneer,
  Modern, Legacy, Vintage, Pauper or any (`format::CardPool`), with decks of the
  game's own for each. `scripts/printings.py` makes the table again after a set.
- ✅ **Variant**: Planechase, Archenemy (the leader is you, a bot or anyone) and
  Emperor, against bots and at a table (`crabomination::variant`). The plane and
  the archenemy's schemes are chips at a seat that show their card, the planar die
  is a button, and the log says what came up. The archenemy's opponents take one
  turn together (CR 805: `ClientView::has_turn` asks whose it is, never
  `active_player == your_seat`), and a person in the team, not a bot, declares its
  attack (`primary_player`).
- ✅ **Your own cube** (`cubes.rs`): paste a list, keep it, draft it.
- ✅ **The game log** has tabs for kinds of events, a search and Copy, and a chat
  scrolls back (`systems/game_ui/log.rs`, `systems/scroll.rs`).
- ✅ **Open to: The Internet** when hosting (`crabomination::server::port_map`): the
  lobby says where it can be reached, or why not. Checked against a router written
  for the test, not a real one.
- ✅ **Brackets and the table's odds in the deck picker**.
- ✅ Fixed on the way: a picture that landed late stayed a placeholder on the
  table's cards (`card/mipmap.rs`: a material keeps the texture it was made with),
  planes and schemes had none, a neighbour's hand lay on your board with five or six
  seats, and a host's rules pushed the lobby's chat out of the window (each column
  scrolls by itself now).
- ✅ Fixed on the way: a pass sent while the bots were still thinking counted for the
  player's next window, so Next Turn pressed at the wrong moment ended their main
  phase before it began (`server/mod.rs`, `bots_moved`: a pass or an answer from
  before the bots moved is dropped). Between games of a match the deck was listed in
  the order it had been shuffled in.
- ⏳ Bots don't go by a plane or a scheme, only by the board.
- ⏳ A token that is there before its picture keeps its drawn face; the next one has
  the picture (`visual_sync.rs` `battlefield_face_path`).

## Brackets, win odds, and matches that survive (2026-12-24) — shipped, with residuals

`crabomination::bracket`, `crabomination::deck_odds`, `series.rs` (`SavedSeries`),
`server/lobby.rs` (`SavedTable`, `brackets`, `odds`), `systems/lobby_ui/screen.rs`,
`deck_builder/screen.rs` (`strength`), protocol 9.
Checked with two clients: a Commander table (both seats' brackets, the limit
refusing a deck, the odds with a bot and an open seat), the deck builder's panel,
and a Modern match whose host closed the game in game one and again before game two.

- ✅ **A Commander deck's bracket**, 2 to 5, by Wizards' rules of December 14, 2026:
  Game Changers and how many of them are fast mana, two-card combos, extra turns,
  mass land denial. At a table everyone sees each seat's with the reasons, and
  only its player which cards they are. In the deck builder it changes with the
  deck, and **Why, and Win Odds** lists the cards.
- ✅ **Highest bracket**, a rule of the host's (2, 3, 4 or any): it refuses decks
  above it, takes back those already chosen, and deals the bots only decks that fit.
- ✅ The lists are `crabomination/src/bracket/*.txt`, by `scripts/brackets.py`: the Game
  Changers, extra turns and land denial from Scryfall, and 3,082 two-card combos from
  Commander Spellbook (what it calls casual is left out).
- ✅ **Show Win Odds** in a lobby, in every format once there are decks: a percentage
  on each seat, only for whoever asked. In the deck builder a Commander deck's chance
  at a table with three stock decks. By a model of bot games (ML_NOTES "Deck odds").
- ✅ **A best-of-three match survives its server** with the score, who goes first, the
  decks and the sideboarding: between two games, and in the middle of one. The menu's
  **Back to the Table** leads there after closing the game too.
- ⏳ The rules change about four times a year: run the script again then (the next
  dates are in it) and compare the table in `bracket.rs`.
- ⏳ A deck can't say that it is meant for bracket 1, nor that it is stronger than its
  list looks. Combos of three cards don't count, nor does a card that only finds
  the other half.
- ⏳ The odds know neither who plays nor who goes first.

## Full art by default (2026-12-24) — shipped, with residuals

`crabomination_art/src/full_art.rs` and `full_art.txt`, `scripts/full_art.py`. Seen
under Xvfb on a new install (69 pictures, none refused) and on an old one, whose
pictures were replaced once.

- ✅ **6,316 cards look like their full art printing**: borderless and full art, a
  set's own frames, Secret Lair's borderless ones, or art to the left and right
  edges, in that order. The other 29,000 have none. Contact sheets of about 100
  settled what is left out, since the first rule took jokes and posters nobody can
  read: Secret Lair's joke set and full art ones, film posters, newspaper and
  "wanted" frames, numbered copies, cards without their text.
- ✅ The list has each printing's id, and Scryfall's image host files pictures by it,
  so these need no lookup. Only cards that aren't in it count toward the bulk file.
- ✅ Older pictures of these cards are fetched again when a match needs them, chosen
  ones as they were chosen. **Usual Art** in the deck builder is the full art.
- ⏳ Tokens look as before: another printing can be another token.
- ⏳ New sets need the script run again. Until then their cards look as usual.
- ✅ **Card pictures** in the settings, at the menu or during a game: full art or
  usual frames. The pictures of the other kind are kept in `cards/usual` and
  `cards/full_art`, so that turning it back downloads nothing. A browser has no
  such switch: it shows the pictures it is sent.

## Without Universes Beyond (2026-12-24) — shipped, with residuals

`crabomination_base::universes_beyond`, `server/lobby.rs`,
`systems/lobby_ui/screen.rs`, `crabomination_art`, protocol 8. The switch was
checked live under Xvfb with two clients at a Modern table, the pictures against
the real Scryfall: 90 cards and tokens, 20 of them asked for one by one and 70
through the bulk file. Not checked live: a Cube or Commander table with the ban
(they have a test), a browser.

- ✅ **What it is**: a card that every printing of is Universes Beyond, by
  Scryfall's marks (`scripts/universes_beyond.py`, 3,741 cards). A reprint with
  Marvel art on it is still the card, and so is one Arena has in Magic's own world
  under the same name. Dungeons & Dragons isn't Universes Beyond.
- ✅ **Ban Universes Beyond**, a switch of the host's at a Modern, Commander or
  Cube table: for the decks players bring (commanders and sideboards too), the
  Commander decks the table deals (about 1,000 of 6,400 are left), a dealt Cube deck and
  a Cube draft. The others are told by a line in the rules and in the list of
  games. Turning it on takes back the decks that have such cards, and says which
  cards those are. Strixhaven and Sealed packs have none, so there is no switch.
- ✅ **A card's picture** is of Magic's own world if it has been printed there: a
  full art one (above), or else the newest printing that looks like most, before
  promos, showcases and Arena's. Older pictures of the cards that have both, and of all tokens, are
  fetched again the first time a match needs them.
- ⏳ New sets need the script run again. Until then their cards aren't banned.

## A deck you can come back to (2026-12-23) — shipped, with residuals

`server/draft_table.rs` (`Built::begun`, `TableDraft::save`, `restore`),
`server/lobby.rs` (`SavedTable`, `SaveDir::keep_tables`), `deck_builder/mod.rs` (`Unfinished`,
`share`), `systems/lobby_ui.rs` (`watch_draft`, `get_back`). Still protocol 7:
`DraftStage::Built::begun` is new, and an older peer does without. Checked live under
Xvfb with two clients at 1024x640 and 1600x900 at a Sealed table, with a limit and
without: either player closed the game in the middle of a deck and came back to it.
After a Cube draft too, with the change kept, then discarded, and into the game.
Not checked live: a browser, a gamepad.

- ✅ **The server keeps every deck in progress**, with a time limit or without, and
  gives it only to its player. The deck builder sends it as it changes.
- ✅ **Coming back opens the deck builder** with it, after closing the game (**Back
  to the Table** in the menu) and after a dropped connection.
- ✅ **The table outlives its server.** While decks are built or cards are picked it
  is written to `table-<code>.json` beside the running matches, within a quarter of a
  second of a change. The host going back to the table hosts it again, with the same invite, and
  the clock goes on; the others get back by themselves for three minutes. The file
  is gone once the game starts or nobody has come back for ten minutes.
- ✅ **Discard** in the deck builder means it: then neither side has it any more.
- ✅ **So does a draft that is still going on**, with every pack and pick, and who has
  said what they take. Checked live too: the host closed the game at pick 6 of a Cube
  draft for two with only their own card chosen, and both were back at it.
- ⏳ A table that only waits for players to join isn't kept.

## A time limit for building decks (2026-12-23) — shipped, with residuals

`server/draft_table.rs` (`Built::keep_time`), `deck_helper::finish_deck`,
`deck_builder/mod.rs` (`share`), `systems/lobby_ui/screen.rs` (`DeckClock`),
protocol 7. Checked live under Xvfb with two clients at 1024x640 and 1600x900 at a
Sealed table: a five-minute limit that ran out with seven cards in one deck and
none in the other, through to the opening hands, and the host changing the limit
while the other player built. After a Cube draft with picks in all colors too: 38
cards were filled up to 40, and a bot played the deck of a player who had dropped.
Not checked live: a browser, a gamepad.

- ✅ **Minutes to build**: 5, 10, 15 or 30, or off as before, at a table that drafts
  or opens packs. The host can still change it while the decks are built; there is
  always a minute left after that, and after coming back to a table where nobody
  was.
- ✅ **The clock** is on the table's page and in the deck builder, orange for the
  last minute.
- ✅ **When it runs out** the server finishes what isn't done and starts the game.
  It has each deck as far as it has come, because the client sends it as it
  changes. The deck net finishes it, or a rule of thumb for a cube it doesn't
  know. A deck with 40 cards and enough lands stays as it is, and one with too
  many spells is cut to the best. Someone who dropped has half a minute more to
  come back, and then a bot plays their deck.
- ✅ Fixed on the way: of a Cube draft with picks in all colors the suggested deck
  and the bots' could have fewer than 40 cards, which the bots then played with.
- ⏳ The limit is for the first deck only, not for sideboarding or for changing it
  between games. A client from before protocol 7 shows no clock: it is told in words
  at the start and the end, and its player gets a bot's deck unless they gave the
  table one.

## Talking over a draft and a deck (2026-12-23) — shipped, with residuals

`systems/lobby_ui/talk.rs`. The table's chat on the two screens it takes its
players to. No new protocol. Checked live under Xvfb with two clients at 1024x640
and 1600x900 in a Cube draft and with opened Sealed packs. Not checked live: a
browser, a gamepad, more than two people.

- ✅ **Chat** at the bottom left (`T` in a draft; in the deck builder typing finds
  cards) opens a panel over the cards, only as high as what was said, with the
  eight reactions and Mute for each player. Esc, or Enter with nothing typed,
  closes it. It is there only with other people at the table.
- ✅ **What comes in while it is closed** shows over the button for 4 to 7 seconds,
  three lines at most, and the button counts it until it is read.
- ✅ **A line being typed goes along** when the table moves on to the draft or the
  deck builder, and so does the keyboard: the rest of the sentence was a search
  for cards.
- ✅ The deck builder says what the server has to say: who left, or that that was
  too much chat at once. None of its shortcuts work while the chat has the
  keyboard.
- ⏳ The chat shows its last eight lines or so and can't be scrolled. What was said
  at the table isn't in the match's log. The card shown large under the pointer
  can cover the panel.

## Sealed with friends (2026-12-23) — shipped, with residuals

`server/draft_table.rs` (`Opening`, `Built`), `systems/lobby_ui.rs`,
`deck_builder/mod.rs` (`Unfinished`), protocol 6. Checked live under Xvfb with two
clients at 1024x640 and 1600x900: hosting, the rules, a Reality Fracture pool for
each, a half-built deck kept over a look at the table, the net finishing both and
the start of a best of three; then one player and three bots at four seats. Not
checked live: a browser, a gamepad, a whole match, the way back after it (that is
in `friends_open_packs_and_play_the_decks`).

- ✅ **A format of its own** in the menu and on a server. The host sets the seats
  (2 to 4), whose packs (Strixhaven or Reality Fracture) and, for two, best of
  three.
- ✅ **Open Packs** gives everyone 84 cards of their own, bots too, and the deck
  builder opens on them, sorted by the net's picks. Nobody is ready before their
  deck is one. To the Table keeps an unfinished deck, and gives the table a finished
  one.
- ✅ **After the game** it is the same decks again, changed ones, or New Packs
  (the host's), and the set can be another one then.
- ✅ A bot makes a deck of every pool while the packs are opened, so whoever
  leaves or doesn't come back is replaced without a wait.
- ✅ Fixed on the way: bots on a server hosted from the client played without the
  nets, unlike the ones on the Play page.
- ⏳ A client from before protocol 6 isn't shown Sealed games, and is told to update
  when it has an invite to one.

## Drafting with friends (2026-12-23) — shipped, with residuals

`server/draft_table.rs`, `systems/lobby_ui.rs`, `systems/draft.rs`, protocol 5.
A switch among the rules of a Cube or Strixhaven table. Checked live under Xvfb
with three clients at 1024x640 and 1600x900: a whole draft for two, the decks,
a game and the way back; then three players, of whom one left and one's game was
killed. Not checked live: a browser, a gamepad, a match of three drafted games,
four players.

- ✅ **A pod of eight** for 2 to 4 players, who sit apart, and bots. The server
  has the packs and shows each player only their own. Everyone picks at the
  same time, and until all have, you can take another card. Pick help and the
  sorting are the ones from a draft against bots; a pack's last card is yours
  without asking.
- ✅ **The table's timer** is for each pick too. When it runs out you get the
  card you had marked, or else the bots' choice.
- ✅ **The deck builder** opens on your picks with the deck a bot would play of
  them. Ready sends it; To the Table keeps it for later. The server takes only
  the cards you drafted, and basic lands.
- ✅ **After the game** it is the same decks again, changed ones, or New Draft
  (the host's). For two it can be best of three.
- ✅ **A player who drops** has a bot pick for them after 30 s, and their seat is
  a bot's after three minutes, theirs whenever they are back. If their game was
  closed, the menu has Back to the Table (also between two games of a match).
  Who leaves is replaced for good.
- ✅ Fixed on the way: in a small window the first row of a pack was behind the
  header and couldn't be scrolled to, and the chips of your own row at the top
  of the table were squeezed rather than wrapped.
- ⏳ Someone with a client from before protocol 5 has to update it before the draft
  can start, which the table says.

## A bot for a player who dropped (2026-12-23) — shipped, with residuals

`server/stand_in.rs`, `systems/stand_in.rs`, protocol 4.

- ✅ **The vote.** At the top of the table: "Bob lost the connection. They concede
  in 48 s." and Let a Bot Play. More than half of the players still in the game
  have to want one (in a duel that is the opponent alone), and it sits down no
  sooner than ten seconds after the drop, as most are back by then. Without the
  votes the seat concedes, as before. Time with nobody at the table counts
  against no one.
- ✅ **Their seat stays theirs.** Whenever they are back, they play on from
  where the bot has got to, and the log says since when it played. Until then
  their row says Bot playing.
- ✅ **Take-backs** stop at the point where the bot sat down, until the player
  is there to be asked.
- ✅ The record has each change of hands (`game_record::Line::Seat`): a person
  taps their own lands and a bot has settings, which changes what an action
  does. So a replay and a restarted server follow the game.
- The bot always runs on the server, also where the server runs no others: on a
  player's machine it would show them the hand.
- ✅ Fixed on the way: hosting a Commander game, or changing its seats, could
  crash the client. The lobby's thread deals the decks itself, and some cards
  overflowed its 2 MB of stack (`lobby::spawn_lobbies`). The standalone server
  had it too.
- ⏳ After a server restart the seat waits for its player again, and a bot needs
  a new vote. A client from before protocol 4 reads of it in the log and has no
  vote, but counts as one of those asked.
- ✅ A player who is there but doesn't move: "Twelve more", 12.

## Reactions and mute (2026-12-23) — shipped, with residuals

`systems/reactions.rs`, `server/talk.rs`. No new protocol: a reaction is a chat
line, so an older client or server takes part. Checked live under Xvfb with
three clients, at 1024x640 and 1600x900, one of them watching. Not checked live:
a browser, a gamepad.

- ✅ **Reactions**: `Y` or React in the bottom right corner, then `1` to `8`, a
  click, or the arrows and Enter (the right stick on a gamepad). The corner is
  there only in a game online with other people in it.
- ✅ **Bubbles**: what a player says, typed or not, shows over their deck for 4
  to 7 seconds, and still goes in the log.
- ✅ **Mute** for each player, in the same menu and beside them in the lobby,
  with a Muted tag on their row. By seat and name, until you are back in the
  menu. The muted player isn't told. A watcher's menu has only this.
- ✅ **Talking after a match**: the connection used to close with the last
  action, so nobody could say "Good game!". The players now have two minutes,
  or until only one is left. They still count toward the server's limit on
  connections.
- ✅ **A limit on how fast**: six lines in ten seconds, in a match and at a
  lobby's table; past it nobody gets the line and the sender is told.
- ⏳ The eight reactions are fixed, and in English. Those watching
  don't hear what is said after the match. In a small window a bubble can
  cover the title of the end screen while it is up.

## Replays (2026-12-23) — shipped, with residuals

`replay/`: a finished game, played again on the table it was played on. History
has Watch beside each game that was kept, the end screen Watch Replay. It is an
`InGame` with no match behind it: `player` puts one moment of the `film` after
another where `net_plugin::poll_net` puts what a server sends, and its views are
`ClientView::read_only`. Checked live under Xvfb at 1024x640 and 1600x900: a
32-turn Cube game, a four-player Commander game, and an online game from both
seats. Not checked live: a browser, a draft's games.

- ✅ **Two sources.** A match against bots on this machine has an action record
  (`server::game_record`, `<config dir>/games/game-*.jsonl`), which
  `server::film::develop` plays again: every hand can be shown, and Play From
  Here starts a match from any moment. Everything else is what this client saw
  (`replay::seen`, `seen-*.jsonl.zst`), where hidden cards stay hidden. The
  newest 100 of each are on disk; a browser keeps four in memory until the
  page closes.
- ✅ **A step is something worth stopping at**: a spell, an ability, a land, an
  attack, a new turn. Passes and mana go with the next one, and what was taken
  back is left out.
- ✅ **Panel** in the left column: turn, win-chance strip (click to jump) with
  turn ticks, first / back / play / forward / last, speed, Show Hands, up to
  three turning points. Keys: Space, arrows, Shift+arrows by turns, Home, End,
  H. F1 lists only the keys that work where you are.
- ✅ Leaving goes back to where it was opened: History, the menu, or the table
  in the lobby, where the other player's seat is as they left it.
- ✅ Fixed on the way, in live games too: the log and the stack called an
  ability whose source had left the battlefield "Triggered ability".
- ⏳ A record from another version of the engine stops where an action no longer
  applies; the panel says the game was played in another version. A server's
  match has a win chance only if the server found the value net, and no Play
  From Here. A best of three is a replay per game. A bots-only match can be watched again from its end screen, but isn't
  in History.

## Watching a match (2026-12-22) — shipped, with residuals

`systems::watching`; a lobby's Watch and the menu's Watch Bots Play. Checked
with live clients under Xvfb: a bots' duel and pod at 1280x720 and 1600x900
(and at 125 % UI size), and a hosted pod and duel watched from a second
client. No card art and no real GPU here.

- ✅ **The table has two sides.** Seat 0 is the near one for a watcher
  (`card::layout::near_seat`), its hand face down beside its deck; a duel had
  both boards on the far edge. The camera fits a watcher's own HUD
  (`card::framing::Seating`), so cards are about the size a player sees, and
  larger in a wide window.
- ✅ **Nothing asks a watcher to act.** The turn buttons, prompt, step stops,
  Hint, chat, Surrender, Take-backs and the first-game welcome are players'
  only; "Watching" and Stop Watching take the buttons' place, not a banner
  over the turn order.
- ✅ **Names on the table are short** (`short_name`), for players too: "Bot 2",
  not its whole deck, with the full name on hover.
- ✅ **Bots alone play at a pace to follow** (`WatchPace`): a beat per play and
  a longer one per spell on the stack, times the Settings speed. They stop
  when the watcher leaves.
- ✅ **The end is the players'**: "Bot 1 wins.", in gold, and no game in your
  History. A server's match offers Back to Menu and no Rematch, which used to
  start a game against bots here. (Its players have Play Again since.)
- ✅ Leaving a match clears its decks, hidden hands and piles off the table;
  they lay behind the menu, and in the next match.
- ⏳ No hands shown.

## The menu and the lobby, redone (2026-12-22) — shipped, with residuals

Checked with two and three live clients under Xvfb (host, join from the
network list, by address and by invite, rules, bots, decks, chat, start,
watch, leave), at 1024x640 to 1920x1080. Not checked: a real GPU, a browser
(type-checked only), or real card art, which this container can't download:
the fan was looked at with stand-in pictures.

- ✅ **The menu has two pages**, Play and Online (`menu::screen`). Play lists
  the formats with what each one is; the buttons beside it are only the ones
  that format has. Online has your name, joining (the network's games, or an
  invite or address) and hosting. An unfinished match is a banner on both.
  One `MenuAction` system does what the buttons say.
- ✅ **Joining skips the steps with one answer.** A game picked from the
  network list, or an invite, goes straight to the table; "Connecting" stays
  up until the server's answer is in instead of flashing its list
  (`lobby_ui::settle`). A bare address shows the server's games.
- ✅ **The lobby is a table** (`lobby_ui::screen`): a row for every seat, with
  who is in it, what they play and, on a bot, the host's buttons; the invite;
  the rules as switches the host flips and others read; saved decks to pick
  from; chat. The bar at the foot says why the game can't start, or what
  starting now does. In a short window the middle scrolls and that bar stays.
- ✅ **Leave goes back where you came from**: the server's list if you were on
  it, else the menu.
- ✅ **`ui_kit`** has the parts both screens share: panels, buttons by look,
  switches, picks, and text fields with a caret, Tab, paste and a limit on
  what they accept. New screens should use it.
- ✅ Bugs found on the way: **copy and paste never left the program** (the
  client built Bevy's clipboard without `system_clipboard`, so Copy Invite put
  nothing on the real one); **watching a match crashed a debug client** (the
  seat arithmetic added to `SPECTATOR_SEAT`, `card::layout::clockwise_from`);
  a deck's error vanished when anyone else at the table did anything; the
  lobby offered a Sealed that dealt Strixhaven decks.
- ✅ The spectator's screen was a player's: next section.

## Seven bugs from a screenshot audit (2026-11-23) — shipped

Found by capturing every harness screen offscreen (`scripts/client_shot.sh`)
and reading them; each checked again on screen after the fix.

- The stack panel's header said "You has priority" (now "You have priority").
- A never-printed non-token card (the puzzles' `body("Ogre", 4, 4)`) was a
  blank grey proxy: no type, no P/T, and `pt_label` shows only changed
  stats, so a 4/4 read as nothing. `battlefield_face_path` now draws it the
  token way when it has no art and no Oracle entry; a printed card whose art
  is still downloading keeps its art path for the hot-swap.
- The trigger-order modal numbered tiles "1." … "3." left to right under
  "rightmost resolves first", so "3." resolved first; tiles now read
  "Resolves 1st / 2nd / 3rd" (`order::resolution_tiles`).
- Library search opened on a green "Find nothing"; the confirm button is
  neutral while it answers with nothing and green once a card is picked
  (`CardPick::confirm_bg`).
- The Attack button and the "Attacking: …" summary sat at a fixed 140 / 186
  px — over the hand's card art at 1920x1080. `place_attack_panels_above_hand`
  lifts both clear of the hand's resting top edge (hovered cards ignored,
  capped at mid-window). ⏳ At 1280x720 the summary still lies over the
  creature row, as before (no room under it there).
- Puzzle seats were named "P0" / "P1"; they get the menu name and "Bot".
- "Bot 1 is thinking…" showed twice (the top chip and the left hint line);
  the hint line is now empty while someone else is to act.

## First-game welcome (2026-11-15) — shipped

`systems::intro`: the first played game opens a panel with six tips (play
a card, read one, pass, attack, get unstuck, find the rest), keys named as
bound now; "Got it" (or Enter / a pad's A — it is keyboard-walkable)
dismisses it for good (`GameplayConfig::seen_intro`). Skipped in harness
screenshots unless `--intro`. Not shown in the guided game below, which
says all of it, and not needed after it.

## Guided first game (2026-12-23) — shipped

Main menu → **Learn to Play** (`crate::lesson`), offered in a banner until a
first game has been played or "Not Now" is pressed
(`GameplayConfig::lesson_declined`). A real local match with a coach.

- `lesson::table`: both decks in a fixed order (the lesson plan is the table
  in its header), one color each so that paying is never a choice, the Bot at
  10 life. `PracticeBot` plays the other side: it pauses before each move,
  blocks only with what lives through it, and makes one attack that is there
  to be blocked.
- `lesson::coach::advise`: a pure function from the `ClientView`, what the
  player has begun (aiming, attackers, blocks) and what was explained before,
  to one instruction. No script: someone who does something else is advised
  from where that leaves them. A topic's long words come once
  (`Advice::key`).
- `lesson::panel`: the panel stands in the game log's place, and a gold frame
  closes in on the card or button meant (`Ask`). It holds still between, for
  `frame_pacing`. "Play on without tips" gives the log and the prompt line
  back.
- While it speaks, steps with nothing to teach pass by themselves whatever
  stops are set (`Lesson::stop_mode`), and the intro stays away.
- The tests play the game by doing exactly what the coach says (won on turn
  9, all seven topics shown) and with a pupil who wanders.

Native only: it is a local match. Not recorded in History. Harness:
`--lesson`. ⏳ Keys are named as on a keyboard, also with a pad in hand. ⏳
Choosing whether to keep an opening hand is only mentioned at the end.

## Color blind friendly colors and high contrast (2026-12-23) — shipped

Two switches, in Settings and in the Esc menu (`GameplayConfig::color_blind`,
`high_contrast`), which take effect at once.

- `crate::colors`: every color that tells two states apart is a `Tone`, a row
  with its standard color and, where it differs, its color blind friendly and
  its high contrast one. The theme's changeable colors are functions over it;
  its constants look the same in every mode. A new color that means something
  goes in that table, not in the code that draws it.
- One friendly set for all three kinds of color blindness: blue is yes, orange
  careful, yellow the one picked, pale cyan the other way. The tests simulate
  each kind (Machado 2009) and measure every group of tones that can be on
  screen together; the standard set's playable green and target gold come out
  3 apart, where the friendly frames are at least 12. "Will die" and "castable
  another way" frames are dashed besides (`card::mesh::frame_mesh`).
- High contrast: words at 7:1 on panels, solid panels, an edge on every button,
  wider frames, a darker table with stronger mats, and cards that aren't
  choices dim less (`systems::focus`).
- Changing a switch repaints what is on screen (`apply_color_mode`).

The standard look is unchanged. Harness: `--color-blind`, `--high-contrast`.

## Text font (2026-12-23) — shipped

Everything that is read is Inter Medium (`UiFonts::tf`), P/T, life, damage and
counts are Inter Bold (`UiFonts::number`), and headings stay in Mirano
(`UiFonts::title`: gold headings of a screen, a panel or a dialog, the phase
banner). Card names and text on drawn faces are Inter too.

- Inter is about a fifth narrower than Mirano at the same size with bigger small
  letters, so nothing in the UI is under 12 px now but a buried stack entry's
  tag (11) and labels sized to a card on the table.
- Digits are all one width, so a changing number doesn't move its neighbours.
  Inter's own feature for that also widens hyphens and colons; the build script
  cuts it down to digits.
- `scripts/ui_fallback_fonts.py --text DIR` builds both files (npm `inter-ui`,
  SIL OFL 1.1, `assets/fonts/Inter-OFL.txt`): Latin with accents, Greek,
  Cyrillic, and the symbols the source uses that Inter has. The rest still come
  from the Noto subsets.
- The F1 list scrolls in a window too short for it.
- ✅ In a window 640 high the prompt under the buttons ran off the bottom (2026-12-25:
  the steps are along the top now).

Found on the way and fixed: **Medium quality, the default, quit at the first
frame on a driver without 2x MSAA** (a software renderer; browsers promise only
1x and 4x). It takes 4x there (`render_quality::MsaaSupport`).

## Draft pick help (2026-11-15) — shipped

The draft's pack view ranks each card as the draft bots would take it
(`draft::pick_ranks`: `draft::bot_pick`, the pick removed, asked again):
"Bot pick" on the first, "#2".."#15" on the rest, at the bottom of the tile
(the corners hold the cost and the P/T). "Pick help: On/Off" in the pack
toolbar. Deckbuilding already starts from `suggest_main_deck`. ⏳ The
client's Sealed plays a hand-built list (`decks/sealed.txt`); a sealed
pool-building screen with the rated builder's 40 is not built. Harness:
`--draft`.

## Puzzles (2026-11-15) — shipped

Main menu → **Puzzles** (`systems::puzzles`) lists the blunder benchmark's
items (`server::blunder::items`) as challenges; picking one starts a local
match from its position with you in seat 0. The list and the verdict's buttons
are under "Fourteen at once". The banner asks the question
(the prompt's "situation" half — the "— answer" half is the benchmark
report's, and shows only once judged); when the item's turn window closes
it says solved, or which checks the right play needed. Judged from the
match's events (casts and their targets, attackers, blockers, activations)
and the final board, so a rejected submission never counts. Harness:
`--puzzle N`.

Since 2026-12-25 each has a title (`systems/puzzles/titles.rs`, by the
benchmark's id; a new item without one fails a test), and the list has them by
what they are about, with a tick on the solved ones (`puzzles_solved` in the
storage, by id). The verdict offers "Next Puzzle" (the next one not solved yet),
"Try Again" and "All Puzzles". The Game Over screen stays away from a puzzle.

## Dropped decklists (2026-12-24) — shipped

`deck_drop`: a decklist dropped on the menu opens in the deck builder, in the
deck builder it takes the place of the deck there, at a table it is the deck to
play; in a match a drop does nothing. winit 0.30 reports no drops on Wayland,
so `deck_drop/wayland.rs` listens for them on winit's own connection. It can go
once winit does.

## Opponent strength (2026-12-23) — shipped

The menu's "Opponent: Easy / Medium / Hard" button (`menu::BotStrength`,
saved as `gameplay.bot_strength`, default Hard) picks the bots of a local
game: Hard is the search pilot, Medium the rule-based bot with the FRA
fixes, Easy the same bot on `EvalWeights::baseline`. No bot searches in a
pod, so Medium and Hard are one bot there (the rule-based one with the
same fixes, since 2026-12-25) and the button says so. Hints,
spectated bot games and a LAN host's bot seats don't read it.

## Post-game turning points (2026-11-15) — shipped

`systems::win_swings` keeps each duel's win-chance readings with the log
line before each; the game-over screen lists the three biggest falls
("Turn 5: 62 % → 35 % after Bot 1 cast Wrath of God"; drops under 8 points
are noise). Needs the meter's estimate (a duel, a net loaded).
2026-12-23: above them, the same readings as a line, one point a turn
(`spawn_win_graph`; hover a turn for its number, the listed turns dotted),
left out under two turns of data. A take-back across a turn keeps the
readings before it. `--game-over` stages the screen for a screenshot.

## Win-chance meter (2026-11-15) — shipped

`ClientView::win_estimate` (`net_eval::viewer_win_prob`: the FRA net in an
FRA game, else the champion) feeds a "Win ~65 %" chip on the viewer's row
in a duel, rounded to 5 %. The encoder reads the viewer's own cards and
only the opponent's counts, so the number reveals nothing hidden. `None`
with no net loaded (a network server) or at 3+ seats. Settings →
Win-chance meter turns it off (`GameplayConfig::win_meter`, default on).
The 2-seat layout fixture loads the champion so a screenshot shows it
(`CRAB_NET=<abs path>` — the relative default doesn't resolve from
`crabomination_client/`).

## Hint: what the bot would do (2026-11-15) — shipped

`Q` or the **Hint** button (`systems::hint_button`) sends
`ClientMsg::RequestHint`; the match answers `ServerMsg::Hint` with the move
the registered hint bot would make for that seat (`server::hint`), phrased
as an instruction ("play Forest", "cast Lightning Bolt") and naming its
card, which the board pings. The client registers its own local pilot
(`menu::hint_bot`), so a hint is the bots' own search; the network server
registers none and answers that hints are off. ⏳ Next: the search's
per-move win rates beside the pick (the menu search has them).

## Match history (2026-11-15) — shipped

Since 2026-12-24 a game keeps the deck it was played with, and **Decks** has a win
rate for each beside what the odds model gave it. A best-of-three match is one row.

`systems::match_history`: each game you finish (not a spectated bot game)
is kept — format, opponents, result, turns, finishing place in a pod — in
client storage (`match_history`, the newest 200). Main menu → **History**
shows your record per format (won / lost / drawn, win %) and the latest 15
games, with Watch on those that were kept ("Replays").

## Sound (2026-11-15) — shipped, not yet heard

`systems::sound`: ten cues — cast, land, damage, death, countered, life
gain, your draw, your turn, win, lose — synthesized at startup (tones with
pitch sweeps and a noise burst, 0.05-1.2 s; no asset files, nothing to
license) and played through a custom `Decodable` source (the client's Bevy
carries only the Vorbis decoder). A batch plays each cue once and at most
three, most important first, so a board wipe is one crash. Settings → Sound
cycles Off / 25 / 50 / 75 / 100 % (`GameplayConfig::sound_volume`, default
60 %). Behind the `audio` feature (`systems::AudioCuesPlugin` is a no-op
without it). ⚠ Verified by unit tests and a clean start only — nobody has
listened to the cues yet; tune `sound::voices` by ear.

## The game log folds; screenshots are a script (2026-11-15) — shipped

- `O` (`keybinds::Action::ToggleLog`) or a click on its stub folds the game
  log to one "▶ Game log" line; a pod's log hangs 420 px down the right of
  the table (`log::toggle_game_log`, harness `--log-collapsed`). The camera
  fit still reserves the log's nominal rect (`framing::hud_rects`), so a
  folded log frees the view but not yet the fit.
- `scripts/client_shot.sh OUT.png [args]` — the offscreen nested-KWin
  capture, committed (it lived in `/tmp` and was lost on every reboot);
  `scripts/ui_snapshots.sh DIR` — six standard screens (duel, stack, tokens,
  help, pod, pod + stack) at 1280x720 / 1920x1080 / 2560x1440, for a
  before/after look at a HUD change. Not golden images: a GPU or driver
  change moves pixels.
- ⏳ Deferred, with the reason: a readable second creature row past ten
  groups (the residual under "A crowded duel row grows") and the 720p stack
  panel over the opponent's land row both trade card size for space, which
  the camera-fit budgets (`framing::tests`) measure; the fix is
  `hud_rects` reporting real panel rects (a folded or empty log, a short chip
  row), so the fit can use that room. That is the Responsive HUD Layout
  entry below.

## "Ana is thinking..." (2026-11-15) — shipped

`systems::thinking`: once the view has sat still for 0.6 s on another
seat's priority or decision, a chip at the top of the table names the seat
the game is waiting on (dots cycling). A bot's search paused the table for a
second or more with nothing moving, which read as a frozen client.

## A granted alternative cost beside a printed one (2026-11-15) — shipped

`KnownCard::alt_cost_choice` carries `[printed, granted]` (each named by its
mechanic, "Dash {2}{R}" / "Blitz {3}{R}") when a permanent grants a hand card
a second alternative cost (CR 118.9a — Henzie's blitz on a dash creature,
Kentaro's {X} on an evoke one). The right-click hint names both and the
alt-cast modal offers one button per cost; the granted button submits
`CastSpellGrantedAlternative`. Test `cmdr_henzie::the_view_names_both_alternative_costs`.

## Bevy 0.20: inline mana pips, `ScrollArea` (2026-10-12) — shipped

Two 0.20 features the client had been working around. Read off
`--mana-gallery` / `--alt` layout-harness screenshots before and after.

- ✅ **Mana pips are images in the text** (`InlineImage`). `ManaText` was
  a flex row of word nodes and pip nodes, so a cost could break only
  between words and a pip was centred on the row rather than set in the
  line. Now a `ManaText` is one `Text`: the words are spans, each pip an
  inline image that wraps with them and sits on their baseline. A pip is
  rasterised once per symbol and *physical* pixel size (`PipImages`) from
  the UI fonts Bevy has already loaded — so it is crisp at any UI size and
  works in the browser, with no font file read — and rebuilt when the UI
  scale changes.
  - ⚠ **`ab_glyph`'s `PxScale` is a font's line height, not its em.** Bevy
    sizes text by the em, so a glyph scaled by `PxScale` alone came out
    small in a face with tall line metrics: Noto Sans Math's Φ was a dot
    at 13 px. `rasterize` converts with each face's
    `height_unscaled / units_per_em`.
  - ⚠ **An inline box's bottom edge sits on the baseline** (parley), and
    `bevy_ui` positions only `InlineImage`s in one — a UI node with an
    `InlineBox` is laid around but never moved — so a pip cannot be a node
    any more, nor dip below the baseline. At 1.0 em it reads as a capital.
  - ✅ The hint chip is mana text too, so a target prompt's cost draws as
    pips (the Mana symbols residual below).
- ✅ **`ScrollArea` replaces the client's wheel handler.** Bevy 0.20 ships
  wheel scrolling (`ui_widgets::ScrollArea`, in `DefaultPlugins`), routed
  through picking: a wheel tick over a row bubbles to the nearest
  `ScrollArea`, which clamps to the content. The twelve `Scrollable`
  panels are `ScrollArea`s and `systems::scroll::handle_scroll` is gone.
  - Bevy's step is one global (`MouseScrollPixelsPerLine`, set to the old
    60 px), so the deck picker, saved decks and deck import lists, which
    stepped 22-28 px, now move two or three rows a detent.
  - ⚠ A scroll panel must stay pickable (its rows may be
    `Pickable::IGNORE`). And a test world that never registered `Window`
    bubbles nothing: picking's traversal reads `Option<&Window>`.

## Take-backs against bots (2026-10-01) — shipped

TODO "Engine — Rollback / Undo system", step 1. Read off layout-harness
screenshots of a live fixture match (`--take-back play|undo`).

- ✅ **Undo (Z), and a button under Auto-pass naming what it takes back.**
  The server keeps an undo point before each of your deliberate actions
  (`server::undo`; auto-pass and auto-answers keep none) and rewinds the
  whole match to it, bots' later actions included. The bots forget their
  per-step bookkeeping. A cast that stopped for you to tap mana is undone
  whole, its taps with it — the half-paid cast Esc used to leave tapped on
  the server.
- ✅ **The client survives a view that goes backwards** (`systems::takeback`).
  The table is laid out afresh, each card straight to its place. These are
  dropped:
  - a target pick;
  - a cast held for mana;
  - blocks it thought were declared;
  - an End Turn still fast-forwarding;
  - open pickers, decision modals.

  Auto-pass holds the restored window until you act, and the log says
  "⟲ You took back: …".
- ✅ **No fishing, and the log follows the branch** (TODO steps 2–3, the
  same day). A redo meets the same bot reply and the same coin; the
  take-back line says what the undone stretch showed ("⟲ You took back:
  cast Opt (you saw 1 draw, a scry)"). The log, the match stats and the
  life graph go back to the point (`ServerMsg::UndoMark`): the undone
  lines leave, chat and notices stay.
- ✅ **With other people, and several at once** (TODO steps 4–5,
  2026-10-02). With another human at the table a take-back is a request:
  a banner over the paused table, Allow / Decline for those asked, Withdraw
  for the asker, a 30-second countdown. Shift+Z (or right-click Undo) lists
  your recent actions to go back to. The Take-backs setting (Settings and
  the Esc menu): Off — which also declines others' requests for you — Last
  action, or Recent actions.
- Residual ⏳: no redo of a taken-back branch.

## One decision picker (2026-10-01) — shipped

`systems/decision_ui/` (was one 4,310-line `decision_ui.rs`; now 3,460 over
`mod.rs` and three pickers), read off layout-harness screenshots of every
picker (`--decision scry|search|discard|bottom|choose|color|triggers`).

- ✅ **One card picker** (`card_pick`). A library search, the put-back after
  a mulligan, a discard and the engine's generic "choose cards" were four
  modals with three selection fields, two select-button kinds and four
  count rules. A `CardPick` — candidates, which may be picked, min and max,
  the Confirm word — now describes any of them; one selection, one tile
  handler, one readout (the count, and a Confirm that names what it does:
  "Discard", "Put on bottom", a search's "Find nothing" until a card is
  picked, greyed until the pick is a full answer) and one confirm path.
- ✅ **Where you pick follows where the cards are.** Cards in your own hand
  are picked in the 3-D hand under a banner, as the mulligan is decided
  over it; cards anywhere else (your library, an opponent's hand, a
  graveyard) in a grid. A discard used to show your hand a second time, in
  a grid, while the mulligan put-back was clicked in the 3-D hand.
- ✅ **One button that answers** (`choice`). A colour, a trigger's mode, a
  ballot option, the legend to keep, a card name, Learn's picks and yes/no
  each had a button component and a handler that rebuilt the answer it
  stood for. A `DecisionChoice` carries its answer and the decision it was
  built for — a button left over from the one before answers nothing — and
  one handler submits it. The colour keys and the "Always" buttons keep
  small handlers of their own.
- ✅ **One ordered modal** (`order`). Scry / surveil / rearrange, trigger
  order and damage order were three copies of one row of tiles with three
  ← / → buttons and handlers; one builder and one `OrderMove` now. A change
  respawns the modal from the decision, which fixes a surveilled card
  relabelled "Bottom" (not "Graveyard") when toggled.
- Residual ⏳: the steppers (combat damage assignment, amount, divided
  damage), the "choose N modes" toggles, the creature-type picks and the
  coin / die buttons are still their own modals; a grid leaves a gap above
  its footer (a text node measured at its narrowest width); ineligible hand
  cards aren't dimmed during a hand pick.

## The card inspector (2026-10-01) — shipped

`systems::inspector`, read off layout-harness screenshots of the 1v1 fixture
(`--hover-card "Walking Ballista"`, `"Luminarch Aspirant"`) at 1920x1080.

- ✅ **The hover preview says what a permanent is now.** Under the printed
  text, past an "on the battlefield" rule: its body against the printed one
  and why ("6/4 (printed 2/2): +1/+1 from counters, +3/+1 from effects"),
  keywords it has that the card doesn't and printed ones it lost, the
  overwritten types and colours (the three "Now:" notes, moved here), its
  counters and loyalty, what is equipping or enchanting it and what it is
  attached to, who controls it when that isn't its owner, combat (attacking
  whom, blocking what), tapped, summoning sick (on its controller's turn
  only), goaded, detained, won't untap — green for better than printed, red
  for worse, grey for state. A permanent as printed, doing nothing, adds
  nothing. That state sat on chips and coins, or in the Alt list in the
  corner, which stays for the long tail (shields, regeneration, sagas).
- ✅ **And what the viewer can do with it.** "▶" lines for each activated
  ability the engine would accept right now, attacking, blocking (naming the
  attackers it can block) and turning it face up. The abilities are engine
  truth: the view now carries `activatable_abilities` — `(permanent,
  ability index)` from the same dry-run probes as `activatable_permanents`,
  which is derived from it — so Walking Ballista with a counter and no mana
  offers its ping and not its `{4}`.
- ✅ **Loyalty and granted abilities too (2026-10-01).** The probe now
  covers the abilities statics grant (Debtor's Pulpit's land, Urza's Saga's
  chapters, at `printed_count + n`) and, in `activatable_loyalty`, each
  loyalty ability (a −X one at X = 0). Both get their "▶" lines, a
  planeswalker with a live loyalty ability gets the activatable outline
  (it never had one), and auto-pass reads the new list with the rest. The
  Alt peek shows the inspector under the printed text (harness: `--alt`).
- ✅ (2026-11-15) "from effects" is split by source: `PermanentView::pt_shares`
  (`game::pt_sources` — each source's share is what the layer pass loses
  without it; one gather per view, only for creatures an effect changes)
  reads "+1/+1 from Glorious Anthem, +2/+0 from Rancor, +3/+3 until end of
  turn", any interaction remainder as "other effects".
- Residual ⏳: hand and stack cards get nothing new; with Alt held, the corner list
  (`counter_tooltip`) repeats some of what the peek now says — trim it to
  the long tail (shields, regeneration, sagas).

## The stack panel clears the board (2026-10-01) — shipped

Measured by `framing::tests::the_stack_lane_hangs_clear_of_the_board`
(duels at 6 / 8 / 10 creature groups a seat, pods at rest) and read off
layout-harness screenshots of the 1v1 fixture (`--stack`, and the new
`--stack-depth N`) at 1920x1080 and 1280x720.

- ✅ **The 2-D stack panel no longer lies over the board.** The 3-D pile's
  spot was searched to cover no card, but the panel was then hung at its
  left, wherever that fell: over the end of the viewer's creature row,
  38,000 px² of a resting duel board at 1920x1080 and 56,000 at eight
  groups. The search now keeps room for the panel too (fixed at 340 px
  wide, `STACK_PANEL_WIDTH`): at the pile's left, or under it in the free
  column right of the board, and takes a spot where both clear the board.
  Every duel window from 1920x1080 up now clears it at every crowding; the
  pile is 150 px wide there rather than 170. Pods keep their spot (their
  table fills the window, so the panel covers what it must).
- ✅ **A deep stack keeps to its room.** The pile was sized for three items
  and ran on down past them. Its steps now tighten (to 0.4 of one, each
  older card still showing its name line) so the item that resolves next
  lands where the third would, and settled stack cards slide as the depth
  changes or the camera refits (`settle_stack_lane`; they used to stay
  where they joined). The panel lists the newest three and
  counts the rest.
- Residual ⏳: a 1280x720 duel has no room for the panel; it lies over the
  top of the opponent's land row (≤ 18,800 px², pinned), and the bottom of
  its room, which only a four-deep stack's count line fills, is off the
  window.

## A crowded duel row grows instead of wrapping (2026-10-01) — shipped

Measured with the framing budget (`card::framing`, `--nocapture`) and read
off layout-harness screenshots of the 1v1 fixture (ten creature groups a
seat) at 1280x720, 1920x1080 and 2560x1080.

- ✅ **A 1v1 creature row grows out before it wraps.** Past six groups a
  duel creature row wrapped into a second row a third of a card in front
  of the first, hiding two thirds of every card behind it — while the
  window had width to spare. A widened table measured no good: a duel is
  short of height, and beside its creature band sit the HUD's side columns,
  so every extra unit of width cost every card its size (+3 units: 129 →
  123 px at 1920x1080, 76 → 67 at 1280x720). So a row keeps the land row's
  width while its groups fit, and a crowded one grows out at a finger's
  gap between cards (`GROW_SPACING`) to ten groups before it wraps. The
  graveyard, command zone and exile beside it move out with it
  (`layout::Spread`), and the camera refits for the table that makes —
  off the main thread, as a fit is ~0.1 s in the unoptimized client — and
  eases back as the row thins. Viewer card px at 6 / 8 / 10 groups a seat:
  76 / 63 / 56 at 1280x720, 128 / 117 / 104 at 1920x1080, 137 / 137 / 132
  at 2560x1080 (`framing::tests::a_crowded_duel_stays_on_screen`). The
  printed mat, the lit area and the active-seat glow widen with the row.
- ✅ **Seven land groups keep one line.** The land row stretches 0.2 so a
  typical board's back row (five land names, a rock, an enchantment) no
  longer wraps; the decks sit that much further out. Card sizes moved
  ±1 px, and the viewer's hand no longer covers a wrapped land row.
- Residual ⏳: past ten groups a row still wraps into the shingle (the
  harness's `--tokens` board, thirteen groups). A duel's creature band is
  2.5 cards deep, so a readable second row needs the land row moved out
  and the camera to pull back further; the land row itself (whose ends are
  the table's HUD-bound corners) still wraps past seven.

## Right-click hints, conspire, your decks (2026-09-30) — shipped

Read off layout-harness screenshots: `--hover-card NAME` now hovers a
hand card too, the fixture hand carries a kicker card and an MDFC, and
`--saved-decks` opens "Your Decks" on the menu.

- ✅ **A hand card says what right-click does with it.** Right-click was
  a priority cascade in `handle_game_input` — pitch, alternative cost,
  squad / replicate / multikicker, Spree, split, gift, Omen, splice,
  convoke, kicker, flip, else the play menu — with nothing on the card to
  say which branch it would take. The cascade is one pure function now
  (`hand_menu::right_click`) that the input handler matches on and a chip
  reads (`hand_chips`, which absorbed the FREE chip): a 🖰 at the card's
  top-left corner, spelled out — "🖰 Pay kicker", "🖰 Flip to Shatterskull,
  the Hammer Pass", "🖰 Alt. cost: …" — while the card is hovered or picked
  by the keyboard cursor. A hovered permanent of yours with an ability
  menu reads "🖰 Abilities". It hides while right-click belongs to
  something else (targeting, attack or block picking, a decision, no
  priority), and a card whose menu would be just "Cast" gets none.
- ✅ **Conspire casts from the client** (CR 702.78). Right-clicking a
  conspirable hand card opens the helper picker over your untapped
  creatures that share a colour with it; Cast waits for exactly two ("Pick
  1 more") and submits `CastSpellConspire`, arming the targeting cursor
  first for a targeted spell. Closes "Conspire cast UI (follow-up)".
- ✅ **Imported decks are kept, and the menu lists them.** Every list that
  imports (Open File, Paste a Decklist) is saved as text under
  `<config>/crabomination/decks/` (`saved_decks`), named for the name an
  Arena export's `About` header gives it, its commanders, the file it came
  from, or its most-played spell — once, however often the same cards come
  back. "Your Decks" lists them: a click plays one in the selected format
  (or opens the import report saying why it can't), Delete asks once. The
  Commander deck picker lists your legal Commander lists above the stock
  decks, for any seat, bots included (`DeckChoice::Saved`); one deleted
  since is dealt as Random. A list dropped into the folder by hand shows up
  the same way. The decklist parser skips Arena's `About` / `Name` header,
  which it had read as two unknown cards.
- ✅ **Engine: a card you'd tap lands for is castable.** Found through the
  chips. A human seat (`manual_mana`) whose cost has more than one set of
  sources to pay it gets `ManualTapRequired` back from the cast — pick what
  taps — and the affordance probe read that as a refusal, so the castable
  border and every alt-cast set dropped off any card with two ways to pay:
  in the harness fixture, Lightning Bolt, Burst Lightning and Shivan Dragon
  over two Mountains and a Stomping Ground. `accept_on` re-probes such a
  bounce with the engine tapping (bot seats never take the branch).
  Regression: `core_rules::game::castable_hand_cards_counts_a_cast_the_player_must_tap_for`.

## Rules text in decision modals, big hands, hover delay (2026-09-30) — shipped

Read off layout-harness screenshots: `--decision scry|search|discard`
opens that modal client-side over the fixture, `--hover-card NAME` then
hovers its card of that name, and `--hand N` deals the viewer N cards.

- ✅ **A card in a decision modal reads like one on the table.** Scry,
  search, discard / card-pick, trigger order and damage order/assignment
  tiles were 180 px art with no rules text, and the Alt peek only fired on
  3-D cards. Every tile now carries `ui_card_hover::UiCardHover` (name and
  id, not just an art path), and the one preview system
  (`ui::hover_card_preview`) serves both kinds: art plus the Oracle panel,
  a UI card winning over the table card under it. Alt over a modal card
  opens the large peek. It sits beside the modal's panel
  (`PreviewAnchor`), not beside the tile, where it covered the next card
  in the row. An ineligible search result previews too (it says why it is
  greyed out). The stack panel's rows, the log's lines and the graveyard /
  exile browser tiles gain the rules text the same way.
- ✅ **The preview waits for the pointer to settle, and fades in.** It
  opens after 300 ms on one card (`HOVER_DWELL`) and fades in over
  120 ms; moving straight to the next card, or back within a quarter
  second, swaps it at once, so reading along a row isn't slowed.
  `focus::fade_subtree` is the fade the card overlays already used, now
  shared and taking images too (an overlay's own images used to stay lit
  while the rest dimmed).
- ✅ **A big hand keeps the seven-card fan.** Spacing already stopped
  growing past seven, but the droop and tilt still grew by slot: a 15-card
  hand's end cards sank 2.1 units and turned 24°, below the window. They
  follow the card's place along the fan now (`layout::fan_arc`), so a big
  hand is the same arc, denser. Opponents' face-down pod fans too.

## Card art cache and client dependencies (2026-09-30) — shipped

- ✅ **Card art is cached as Scryfall's `large` JPEG, not its PNG.** The
  PNGs (745 × 1040, ~1.2 MB each) were 28 GB for the 22,193 images of the
  full catalog; `large` (672 × 936) is ~120 KB, a tenth of the disk and of
  the first-run download. The biggest a card is drawn is the 230 px hover
  preview, and a 2x crop of the rules text reads the same in both. The
  transparent PNG corners never showed on the table (the card mesh is a
  rounded rectangle); Scryfall's JPEGs fill them black.
  `scryfall::convert_png_art` converts an existing PNG cache once, in
  place, on the prefetch thread (scaled to 672 wide at quality 85 — 15 % of
  the PNG over a 40-card sample, full size at 90 was 26 % and read no
  better — with no re-download),
  renames the negative-cache entries, and hot-swaps each converted image
  in; the menu line reads "Converting cached card art". A missing `.jpg`
  still gets a drawn placeholder, served as JPEG because Bevy picks the
  decoder by extension; drawn proxy faces keep their `.png` paths.
- ✅ **The client compiles 68 fewer crates.** `image` and `imageproc` ran
  on default features (every codec, the rav1e AV1 encoder, rayon, FFT) for
  a PNG encode; Bevy carried glTF, scenes and `sysinfo_plugin`, none of
  them used. Cold `cargo build -p crabomination_client`: 597 -> 529 units.

## Two commanders in the command zone (2026-09-30) — shipped

Read off layout-harness screenshots (`--layout-fixture 2|3|4 --partners`,
which seats the pod's two-commander decks); card sizes from
`framing::tests::budget`.

- ✅ **A Partner pair (or a commander and its Background) shows both
  cards.** Every slot of a seat's command zone sat on one spot, a card's
  thickness apart, so the second commander hid the first and their cost
  chips overlapped. The zone is a lane now (`card::layout::command_lane`):
  the second card shows half its length past the first — name bar and art
  — toward the table centre in a pod; a fuller zone (schemes, conspiracies)
  shares the same reach. A whole card beside it ran under the HUD's side
  columns from a pod's side seats and cost 99 → 94 px viewer cards at
  1920x1080; half a card leaves every framing budget unchanged.
- ✅ **1v1 Commander's zone moved to the right-hand pile strip**, level
  with the graveyard across the board, clear of exile. It sat at x −11,
  inside the board, under the row's end card and the graveyard pile.
- ✅ Each cost chip sits past the end of its card that shows — the top of
  one its partner covers — and past a far seat's card rather than on it
  (a far card's bottom faces up the screen). A partner cast from the zone
  moves the other into the first slot.

## Token faces, lighter textures, nested rings (2026-09-29) — shipped

Read off layout-harness screenshots (`--tokens`, duel and pod; `--hover-card`);
memory from `/proc` RSS and `nvidia-smi`, three runs a side on the pod fixture.

- ✅ **Tokens without art get a drawn face** (`card::proxy`): a frame in the
  token's colours, its name on a dark bar, a big initial in the art box (so
  Goblins and Treasures differ at a glance), "Token Creature — Goblin", its
  keywords and a P/T box where the P/T badge sits. The facts are encoded
  into a `cards/proxy_….png` path and drawn by the placeholder reader, so
  the 3-D face, the hover preview and the Alt popup all show it and
  identical tokens share one texture. Any other art-less card's placeholder
  is the same frame with just its name. A token with art on disk keeps it.
- ✅ **Token art is fetched by exact name.** The prefetch searched
  `is:token t:<name>` and took the first hit, which is often a *named*
  token: "Soldier" was Ajani's Pridemate (a 2/2 Cat Soldier) and stood in
  for every 1/1 Soldier. It is `is:token !"<name>"` now, first single-faced
  printing; the old files are purged once (marker
  `cards/.token_art_by_exact_name`) and refetched.
- ✅ **Card textures reach the GPU once, with mips, and leave the CPU**
  (`card::mipmap::generate_card_mipmaps`): a new card image is held from
  the render world while its chain builds off-thread, then handed over as
  `RENDER_WORLD` only. Pod fixture: RSS 1486-1554 → 1316-1372 MiB, GPU
  1126 → 814 MiB over idle. No un-mipped first frames.
- ✅ **Highlight rings nest**: hover and dying rings are wider than the
  state rings they sit under, so a hovered castable (or activatable) card
  shows both colours; one width for all let the top ring hide the rest.
- ✅ The glow sorts after every other transparent mesh (its one mesh's
  centre wandered with the lights, so light over an arrow swapped order
  frame to frame). The felt, seat tints and prints and the eliminated
  shroud are `Pickable::IGNORE`. The hover preview builds its notes once
  per card and view instead of every frame. High and Ultra drop SMAA: over
  4x MSAA it took 10 % of card text's edge energy for no visible edge gain.

## Sharper cards, true colour, fitted shadows, idle frame pacing (2026-09-29) — shipped

Read off layout-harness screenshots at Low and High (duel, pod, `--hover-card`,
`--zoom-card`, `--stack`, `--impacts`, `--combat`), before and after; the
colour numbers are Lab statistics of Walking Ballista at the zoom pose against
its Scryfall image; frame rates from `CRAB_PERF=1`.

- ✅ **Card art shows as authored** (`SCENE_TONEMAPPING` in `main.rs`: no
  tonemapper). The source reads text box L* 82.5, art chroma 5.2; the old
  `TonyMcMapface` + 0.9 post-saturation drew 71.4 / 3.9 — the white text box
  eleven points grey, a quarter of the art's colour gone — and every filmic
  tonemapper Bevy ships drew the text box at 69-74. None draws 86.6 / 4.6.
  The lit felt and chips sit inside `[0, 1]`; glows driven past it clip toward
  their hue, and bloom still reads them where it is on.
- ✅ **Sharper table cards** (`MipBias(-0.5)` on the camera). A creature is
  ~125 px of a 745 px image at 1080p, so it sampled mip ~2.6 (93 texels wide,
  coarser than the pixels it covers); the 16x anisotropic filter barely
  engages at the table's 66°.
- ✅ **Shadows fitted to the table** (`systems::shadows`). Bevy's default
  four cascades out to 39.2 spent two on the air in front of the camera and
  cut off before the opponent's side (the duel's table spans view depths
  ~30-43; a pod's further). Two cascades are refit from the live camera. The
  felt, seat tints, zone prints, highlight rings, counter chips, the
  eliminated seat's shroud, three of four library-pile cards and the stack
  lane's cards no longer cast; with nothing flat in the map the biases drop
  (0.02 / 1.8 → 0.005 / 0.4), and a resting card's shadow meets its edge
  instead of a dark halo. Shadow maps: Low 512 → 1024, Ultra 8192 → 4096;
  VRAM at Ultra 1 GiB → 128 MiB.
- ✅ **The frame loop idles** (`systems::frame_pacing`). It rendered at the
  display's refresh rate forever; now a frame follows at once only when
  something changed (components, a material fade, art arriving, a short
  arrow animation), ambient light (the seat glow's breathing, arrow flow)
  ticks at ~30 fps, and a still table waits 250 ms (1 s unfocused — measured
  1.0 fps). Server messages wake it through a relay in front of `NetInbox`.
  Animations step by `animate::anim_dt` (capped at 1/30 s) so the frame that
  ends a wait doesn't jump one; `Time` stays true for the clocks.
  `CRAB_CONTINUOUS=1` restores continuous rendering; a harness screenshot run
  always renders continuously.
  - However often it draws, it stays within three frames of the graphics
    device (`wait_for_the_device`). On Windows without a graphics card nothing
    else held it back: the screen fell minutes behind, and closing the game
    took as long (found by the downloads' trial, 2026-12-25).
  - What held the loop awake, now written only when it changes (found with
    `CRAB_PERF=changes`): the hover lift (every card and library-pile card's
    `Transform`, every frame), pile positions and visibility, the camera's
    ease (never landed), the phase chart (12 texts re-shaped per frame), the
    P/T, keyword, counter, token, combat, lock, regen, agenda, free-cast and
    commander overlays and seat plates (`theme::place_overlay`), the hover
    preview, the attack-all panel, the HUD panel borders, the hint chip (its
    compare was defeated by a `Mut` → `&mut` coercion) and the hover tilt
    (untilt and retilt every frame).
- ✅ **Mipmaps off the main thread** (`card::mipmap`): built on the async
  compute pool (a stall per image in the `play` build, whose client crate is
  unoptimized), without the two full-image copies, and the sRGB encode is a
  table search instead of a `powf` per channel.
- ✅ **The game log adds rows** (`LogRow`, `LogEntry::seq`): it respawned all
  200 rows on every change — several times a second in a bot's turn.
- ✅ The graveyard pile keeps its material while its top card is the same
  (a new material per view); counter chips are `Pickable::IGNORE` (a chip
  took the pointer and its card un-hovered — not checked with a real mouse).
- ✅ Default quality is Medium (Low showed none of the post-processing);
  the unread `shadow_map_size` / `smaa_preset` settings and the embedded,
  never-loaded `models/woodtable_1.glb` are gone. `CRAB_PERF=1` shows a
  frame-time readout.

## In-game display pass (2026-09-27) — shipped

Read off layout-harness screenshots (1920x1080 and 1280x720, duel and
four-seat pod, on a 1.45x display). Before/after shots were compared by
eye; `framing::tests::budget` gates the table sizes.

- ✅ **A pod's boards say whose they are.** Each seat's deck pile carries a
  plate with its name and life (`table_tint::sync_seat_name_plates`); the
  seat tints told four boards apart but left you matching them to the
  roster in the corner. Pods only — a duel's far board needs no name.
- ✅ **Keyword strips sit on the top edge of the card as you see it**
  (`keyword_label`), whichever way the card faces. They hung from the
  card's own top edge, so an opponent's hung under their cards, a tapped
  card's beside it, and two pod boards facing each other printed theirs
  over each other along the seam ("F Fly g"). Superseded the same day:
  they sit on the P/T line ("Counters and card overlays", below).
- ✅ **Condition chips show only when a card of yours checks them.** Coven,
  threshold, metalcraft, ferocious, hellbent, formidable, descend, void,
  corrupted and crime were lit whenever met — a board of three creatures
  lit three of them in a game with no payoff for any. The test is a card in
  your hand, on your side or in your command zone whose definition names
  the condition (`player_stats::Condition`, from the definition's `Debug`
  text, memoised per name). The per-step strip ("UN UP DR M1 …") under the
  turn line is gone — the phase chart below it says the same — and the turn
  line names the step as the chart does ("Main 1", not `PreCombatMain`).
- ✅ **The prompt line moved under the action buttons**, as MTGO and XMage
  place theirs; it sat bottom-centre over the hand it was asking you to play
  from. `framing::hud_rects` reserves four lines of it: 47 → 46 px for a pod
  at 1280x720, nothing at 1920x1080 or larger.
- ✅ **Your chip row wraps short of the opponent panel**
  (`fit_player_hud_width`), at `framing::player_panel_width` — the width
  the camera fit already assumed — or sooner beside a pod's wider roster.
  At 1280x720 it ran under the opponent panel and covered its counts.
  - ⚠ **Cap the wrapping row, not the absolute panel.** With `max_width` on
    the panel, Taffy wrapped the row but sized the panel for one line, and
    the second hung below the border.
  - ⚠ `PlayerHudPanel` is on every seat's chip row, not only the viewer's
    panel, so `single()` on it fails whenever there is an opponent.
- ✅ **Mouse-wheel scrolling never worked** (found on the way). `bevy_ui`
  0.19 nodes carry `UiGlobalTransform`, not `GlobalTransform`, so
  `scroll::handle_scroll`'s query — and the animation-speed slider's —
  matched nothing: the log, the zone browsers and the library search sat
  clipped, as they had before the 2026-09-12 fix below claimed them.
  `scroll::tests::a_wheel_detent_scrolls_the_panel_under_the_cursor` fails
  on the old query.
  - ⚠ **`ComputedNode::size()` and `UiGlobalTransform` are physical
    pixels; the cursor and `Val::Px` are logical.** The game log's
    placement read the opponent panel's height as logical, parking the log
    45 % of that height too low on a 1.45x display.

## UI size and the menu (2026-09-27) — shipped

- ✅ **UI size** — Settings (and the in-game Esc menu) cycle Auto / 80 % /
  90 % / 100 % / 115 % / 130 % / 150 % / 175 % / 200 %, persisted as
  `graphics.ui_size` (0 = Auto) and applied through Bevy's `UiScale`
  (`theme::ui_scale_for`). Auto is 100 % up to a 1080-px-high window and
  grows with the height to 200 % at 2160, so a 4K window lays out as 1080p
  doubled (`framing::tests::budget`: 259 / 199 px cards, exactly twice
  1080p's). Any size is capped where the HUD would outgrow the window
  (`theme::MIN_UI_VIEWPORT`, 1024x640 UI px): 130 % of 1280x720 ran the
  prompt off the bottom, and is drawn at 112.5 %, which the row says.
  Layout harness: `--ui-size PERCENT`.
  - ⚠ **`UiScale` multiplies every `Val::Px`; a camera projection and the
    cursor are window px.** Every node placed over a card or at the
    cursor divides the scale back out — `theme::project_to_ui` for the
    twelve overlay modules (keyword strips, P/T and the other badges,
    counter labels, name plates, damage numerals, …), and the two hover
    previews, the ability and hand menus and the draft tooltip at their
    use. This is why `UiScale` had been pinned at 1.0: at any other value
    each of them lands that factor further from the window's corner.
  - ⚠ `ComputedNode::inverse_scale_factor` includes `UiScale`, so
    `size() * inverse_scale_factor()` is already UI px.
  - The camera fit reserves the panels at their scaled size
    (`hud_rects(viewport, seats, ui_scale)`), and the left column now
    follows the player panel down when its chips wrap
    (`position_left_column_below_hud`).
  - ⚠ **A wrapping chip row can wrap a chip that fits.** At 80 % the last
    chip dropped to a second line with room to spare — a rounding error
    against a container sized to its content — and hung below a panel sized
    for one. `fit_player_hud_width` turns wrapping on only when the chips'
    measured widths exceed the cap. The "(no mana)" placeholder is gone: an
    empty pool, the usual state, took a line of its own when the row
    wrapped.
- ✅ **The main menu is two sections** (replaced 2026-12-22, see "The menu and
  the lobby, redone") — Play (vs bot, draft, spectate,
  your own decklist) and Online (name, host, join) side by side under the
  format selector, with Settings and the developer tools (Audit Cards, Load
  Latest Debug State) in a small neutral row at the foot. It was one
  560-px column of nine buttons in seven unrelated colours that ran past
  the top of a 783-px window; it is ~645 px high at 100 %, green starts a
  game against the bot, blue opens another mode. The decklist buttons read
  "From File" / "From Clipboard" under "Your own decklist". The panel
  centres with auto margins in a scrollable root, so a window too short
  for it scrolls rather than cutting off the title. Layout harness:
  `--menu`, `--menu-format FORMAT`.

## Counters and card overlays (2026-09-27) — shipped

Read off layout-harness screenshots of a fixture board that now carries
counters (`layout_harness::COUNTERED`: +1/+1 stacks past the coin cap, two
kinds on one card, a −1/−1, a planeswalker, a saga, charge, stun, marked
damage, an opponent's poison), duel and pod, 1920x1080 and 1280x720.

- ✅ **Counters are coin piles down the card's left edge**
  (`counter_coins`): one pile per kind, a coin per counter up to five,
  the count on the top coin and the kind in a small tag beside it, on the
  side facing into the card (an opponent's cards face them; a tapped
  card's tag hangs below). The coins stacked *across* the card face, a
  diameter per counter, so an eleven-counter Walking Ballista drew a
  glowing tower the height of the card over its art and name, with a
  separate "+1/+1 ×11" label on top of the coins. Coins are the deep shade
  of their tag's colour and no longer bloom — a glowing coin washed out to
  pastel under its number.
  - A kind another overlay reads gets no coin (`board_counters`): a
    planeswalker's loyalty is its ◆ badge, a battle's defense its ◇
    badge, a creature's stun its "Stun N" status chip. Stun showed three
    times.
- ✅ **The P/T badge tones each stat and shows damage** (`pt_label`).
  Power and toughness are each green above the printed value and red
  below, so a +2/−1 says which half went which way (the whole badge took
  one tone, a tie broken by power). Marked damage comes off the toughness
  shown, in red, as Arena shows it: a 4/4 with 2 damage reads "4/2".
  Damage showed nowhere. The green/red ring drawn around a modified
  creature (`draw_pt_modified_overlays`) is gone — the badge says the same
  in numbers.
- ✅ **A card's overlays hide while another card lies over them**
  (`card::cover::CardCover`): counter piles (coins and label), P/T badges,
  keyword strips, token-pile, lock and regeneration badges. They are
  screen-space UI drawn over every card, so where cards overlap — a
  wrapped creature row, a tapped card turned under its neighbour — a
  covered card's overlays printed on the card on top: Serra Angel's "Fly
  Vig" read as Hangarback Walker's.
  - ⚠ **Test the card face under a pile, not the pile's top.** Stacked
    cards sit a few hundredths apart, so a pile on the card underneath
    rose through the card above; the covered-pile test passed and the
    coin showed through.
- ✅ **A changed count swells for a moment** (`theme::OverlayPulse`): a
  pile's number, a P/T badge — the change catches the eye instead of
  silently rewriting a digit.
- ✅ **The coin is a casino chip** (`coin_mesh`): turned from a profile
  with a rounded edge, a raised rim around a recessed cream face the count
  is printed on (in the kind's deep colour), a dark groove around the face
  and eight cream spots that wrap over the rim. It was a plain cylinder —
  a flat disc of paint with no edge to catch the light — backed by a
  second, larger cylinder as its outline. The colours are vertex colours,
  so the spots are geometry, not a decal fighting the surface for depth;
  every kind shares one material. A pile's chips are turned against each
  other and set a hair off-centre, and a chip a pile gains drops onto it
  (`CoinDrop`).
  - The count grows with its chip seen up close (Ctrl zoom), and the P/T
    badge sits over the printed P/T box at a size that follows the card:
    both were fixed-size and fixed-offset, so up close the count was a
    speck on a large face and the badge hung off the card's corner.
  - Layout harness: `--zoom-card NAME` holds the camera close over one of
    the viewer's cards.
- ✅ **Keyword strips sit on the card's P/T line** (`keyword_label`),
  ending at the P/T badge and running toward the card's left as seen. The
  bottom of a card is the part a card in front of it leaves showing, and
  on the card no neighbour's overlays land. Hung above the card's top edge
  (the display pass, above), an opponent's front row printed its strips
  over the P/T badges of the back row peeking out behind it — "Stun 1"
  under Tarmogoyf's 3/4. The strip ends where the badge's laid-out width
  says it starts (`ComputedNode`, a frame behind).
- ✅ **Damage numerals read, and say whose they are** (`impact`). A struck
  creature's "−N" punches in on its P/T box (the badge whose toughness
  just turned red) and rises off it; a batch's hits on one creature are
  summed. It was a thin red numeral at the card's centre, which vanished
  into card art, printed two hits over each other, and for a back-row
  creature landed on the card in front of it. Now outlined in near-black,
  brighter and larger. Layout harness: `--demo-damage` feeds the client a
  batch of damage a moment before the screenshot.
- ✅ **The viewer's own spell on the stack always has its 3-D card**
  (`sync_game_visuals`). It only came out of the viewer's hand, so a spell
  already on the stack when a view arrived — a reconnect, a resume, a
  spectator — or cast from elsewhere (a commander, a flashback) had no
  card on the table and no target arrows, which start at it. It drops
  onto the stack from above. Layout harness: `--stack`.

## Hits and deaths in light, the cards react (2026-09-28) — shipped

The table's last wireframe was its most dramatic moments: death bursts,
damage sparks, dig rings and mana motes were one-pixel gizmo rings and
spokes, as were the aura/equipment tethers and the active seat's outline.
Read off layout-harness screenshots (`--impacts AGE`, which fires a death,
a token death, three hits, a dig and — with `--stack` — mana, AGE seconds
before the shot) at 0.08-0.5 s, duel and pod.

- ✅ **Light as geometry** (`systems::glow`): soft shapes — orbs, pools,
  waves, trails, a frame — whose colour runs to nothing at their edges,
  blended additively (overlapping effects brighten rather than cover each
  other) and HDR so they bloom where bloom is on. Immediate-mode like
  `Arrows`: systems push `Light`s, `render_glow` builds one mesh a frame.
- ✅ **Deaths**: a flash on the felt, a shockwave ring out across the
  neighbouring cards, embers rising off the card and cooling
  (`impact::burst_lights`). The card itself burns first — its face flushes
  ember-red, chars to near black and shrinks for 0.45 s (`DeathBeat`)
  before it flies to the graveyard; it had flown there looking exactly like
  a bounced card. A token no longer blinks out: it shrinks away where it
  lay (`Vanishing`), after burning if it died. Both death events are read
  (a creature's may come as either), once per card.
- ✅ **Damage**: a flash, a small ring and streaking sparks that fly up
  and fall; a struck creature shudders side to side, further for a bigger
  hit (`animate::Jolt`).
- ✅ **Digs** (explore, discover): a cyan ripple and rising motes.
- ✅ **Mana**: each mote is a glowing orb with a trail, arcing from its land
  to the spell and bursting on arrival.
- ✅ **Cords and the active seat**: the aura/equipment tether is a cord in
  the arrows' style (`Arrows::cord`, no head, its light drifting into the
  host), brighter when either end is hovered; the active seat's board
  outline glows gold (`Light::Frame`). The client draws no gizmos now.
- Residual: all of it was seen only in stills; the motion (the jolt, the
  embers' drift, the beat's timing) is covered by unit tests, not by eye.

## Drag to act, and focus fades the overlays (2026-09-28) — shipped

- ✅ **Drag to act** (`systems::drag_act`). Drag a spell from the hand
  onto its target, an attacker onto the player (their HUD panel), the
  planeswalker or the battle it attacks, a blocker onto the attacker. A
  drag is the two clicks these always took in one gesture: the press is
  the first click, unchanged; letting go over something else is taken as
  a click there (`DragAct::release_click`, or the player's panel through
  `ButtonState::player_chip`) — by the input handler's own paths, so a
  drop is legal exactly when the click would be. A press and release in
  place is still just a click. Letting go over one of the viewer's own
  creatures while sending an attacker does nothing (a click there would
  add it to the attack), and dragging an attacker already in the plan
  keeps it there (its press took it out). While an attacker or blocker is
  dragged an arrow follows the pointer, snapping to what the release would
  pick (`gizmos::draw_drag_arrow`); the picked-up blocker's candidate
  arrows step aside for it.
  - Checked in a headless app (press, drag, release over a target) and
    end to end in the harness (`--combat drag`, a staged drag, whose
    release the input handler turned into the block). Not checked with a
    real mouse: the harness can't drive one.
- ✅ **Focus fades a dimmed card's overlays** (`focus::fade_card_overlays`):
  its P/T badge, keyword strip, counter labels, pile count and combat chip
  drop to 35 % opacity, and its 3-D counter chips take a darkened twin of
  their material. Left bright, they held the eye on the very cards that
  weren't choices. Overlays carry `CardOverlay(CardId)`; the fade scales
  from the opacities they had before it, so their own systems repainting
  them mid-fade doesn't compound it.

## Focus while choosing, a felt table, hover tilt (2026-09-28) — shipped

Read off layout-harness screenshots (`--combat target|blocks|plan`,
`--hover-card`, plain fixture; duel and pod, 1920x1080).

- ✅ **Focus while choosing** (`systems::focus`). While the viewer aims a
  spell or ability, picks attackers or picks blockers, every card on the
  table that isn't a choice dims to 38 % through its own face material,
  fading in and out. The choices: the target's legal set; the server's
  `legal_attackers` and the planeswalkers and battles an attack may aim
  at; its `legal_blockers` and the attackers. With no legal set to go by
  nothing dims. The hand doesn't dim. (A dimmed card's overlays stayed
  bright at first; they fade with it since — "Drag to act" above.)
- ✅ **A felt table** (`systems::table_cloth`). The ground and the seat tints
  share a generated, tiling felt texture (mottling, fibres, a faint weave,
  with its mip chain), and their vertex colours carry a pool of light
  fitted to the table's boards, falling off past them. Each seat's area
  has zones printed on it in its colour, as a playmat's: an outline round
  its board and a card slot under its deck and graveyard, which shows
  when the pile is empty.
- ✅ **A hovered battlefield card tilts toward the camera** as it lifts
  (`animate::HoverTilt`, 8° at full lift). A card's rotation is written
  outright by the layout, the tap animation and more, so the tilt is taken
  off in `First` and put back in `PostUpdate` before transform
  propagation: every other system sees and writes the card's own rotation,
  and the chips and borders parented to it tilt with it. No pivot entity.
- ✅ **Bug: a hovered card dropped when a view landed.** The layout's
  rebalance re-inserted every battlefield card's `CardHoverLift` with its
  lift zeroed, so an opponent acting under the pointer dropped the hovered
  card back onto the table while it stayed hovered. The rebalance now
  moves only the card's resting place.
- ✅ `CounterType::Ritual` (upstream) named in the client's counter labels;
  a pod's seat plate never wraps.

## Life that counts, compact token piles, a phase rail (2026-09-28) — shipped, with a residual

Read off layout-harness screenshots (`--life-change`, `--tokens`; duel and
pod, 1920x1080 and 1280x720).

- ✅ **Life totals count to their new value** (`game_ui::life_ticker`).
  Every readout — the viewer's badge, each opponent's row, a pod's seat
  plates — jumped to the new total. It now counts there over 0.75 s,
  lit red for a loss or green for a gain and swelling as it starts; a
  change landing mid-count carries on from what shows. The rows are
  rebuilt on each view, so the count starts before they are and they're
  built on its first frame.
- ✅ **A life numeral by the seat**, in the creature damage numerals' style
  (outlined, landing big; `impact::spawn_numeral`). The old one was a thin
  bare "-5" at fixed offsets from the screen corners that the HUD had
  since moved out from under: it printed over the hand and deck chips. In
  a pod it rises off the seat's name plate on the table (below the plate
  where the rise would run into a HUD panel); in a duel, beside the seat's
  HUD panel, level with its life. Beside the panels, a small window's
  top-left panel ran into the top-right one and the numerals overlapped.
- ✅ **Token piles stay compact** (`layout::stack_stagger`). Identical
  tokens already shared a pile with a ×N chip, but fanned like a land
  stack — each card a step out — so ten Goblins ran three and a half
  card-lengths over the neighbouring slots. A token pile fans three steps
  and stacks up from there. The chip is cream with dark print like the
  counter chips, on the top card's upper-right corner as seen, sized to
  the card, and swells when the count changes.
  - ✅ Residual closed: a token with no art on disk draws a face
    (`card::proxy`, 2026-09-29). See Token Labeling below.
- ✅ **The phase chart shows the turn's progress.** A rail down its left
  edge fills through the steps passed, in the colour of the seat whose turn
  it is (the viewer's own on their turn, an opponent's on theirs), with the
  current row lit in it; steps passed recede.
- ✅ **Layout harness:** `--tokens` adds piles to two seats;
  `--life-change` swings every seat's life a moment before the
  screenshot.

## Combat and targeting arrows as geometry (2026-09-28) — shipped

Read off layout-harness screenshots of every combat and targeting state
(`--combat blocks|declared|plan|target`, duel and pod, 1920x1080 and
1280x720).

- ✅ **Arrows are shaded ribbons, not gizmo lines** (`systems::arrows`).
  Attack, block, stack and target-drag arrows were 3-5 px lines that read
  as debug output next to the lit cards and chips. An arrow now arcs over
  the table from source to target, turned to face the camera; it has a
  dark rim (it reads over bright art), a flat body in its cue's colour, a
  thin glowing core with bands of light running toward the target, a
  tail that fades out of its source and a broad head. It grows out of its
  source when it appears and fades when it goes. Immediate-mode like
  gizmos: systems push to `Arrows`, `render_arrows` keeps one mesh per
  `ArrowKey` across frames. The legal-target, decision-source and
  defender rings are the same geometry, lying on the card's face.
  - Tuning notes: past 1.0 the tonemapper and bloom turned a thin yellow
    arrow to cream, so the body stays in range and only a thin core line
    glows.
- ✅ **Combat chips replace the swords and diamonds** (`combat_badge`).
  ⚔ on an attacker, 🛡 on a blocker, coloured with its part in the combat:
  orange attacking, cyan a declared block, green the viewer's planned
  block (and the attacker it blocks), gold the blocker picked up, red an
  attacker still unblocked. A chip sits at the top edge as seen — on an
  opponent's upside-down card, toward the printed left, clear of the P/T
  badge and keyword strip — or, when another card lies over that edge, at
  the top of what shows.
- ✅ **Arrows meet what shows.** A card covered by its neighbour is met in
  the middle of its visible part (`CardCover::visible_centre`); an arrow
  aimed at its centre landed on the card lying over it. Block and attack
  arrows run chip to chip and stop at the chips' rims, the stop measured
  as seen (an arrow coming in toward the camera leaves more of its curve
  bare).
- ✅ **Bug: a spell's legal-target rings never showed.**
  `spawn_decision_ui` cleared `LegalTargets` on every frame without a
  decision for the viewer — every frame of a cast's own targeting
  session — so the rings `enumerate_for_cast` filled in were gone a frame
  later, and a click on anything clickable was taken as the target. The
  set now stays while a cast's session is open
  (`casting_keeps_legal_targets`). A click off the legal set during a cast
  is now ignored, as the click handler always meant.
- ✅ **Layout harness:** `--combat SCENE` stages a combat or a targeting
  pick client-side (patched view, set plans, auto-pass held).

## The stack beside the table, and a board that answers the cursor (2026-09-28) — shipped

- ✅ **The 3-D stack hangs in a lane beside the table**
  (`framing::stack_lane`, `CameraHome::stack_lane`). It lay flat across
  the table's centre, where a spell covered the creatures it was aimed at.
  Each camera fit searches the right half of the window, as the fit
  itself does, for the pile of three cards that covers the least of the
  representative board, clear of the HUD — then the larger card, the spot
  further right. The cards face the camera, well in front of the table so
  nothing on it draws through them; the oldest item is at the top and
  each newer one a step lower and on top, so what resolves next is wholly
  in view. A duel's table leaves the right side empty and the lane covers
  nothing (`framing::tests::the_stack_lane_hangs_clear_of_the_board`); a
  pod's table fills the window and the lane takes its least-used edge.
  Target arrows run from the lane.
  - The 2-D stack panel sits beside the lane, top-aligned on its left
    (`place_stack_panel`), without its card thumbnails — the lane shows the
    cards, and a row's hover still opens one. Bottom-centre it lay over
    the viewer's lands, and at 1280x720 over their creatures.
  - `PlayCardAnimation` lands at a `target_scale` (1 on the table, the
    lane's on the stack); it always ended at 1, so a lane card flew in at
    table size and ran off the window's edge.
- ✅ **A hovered battlefield card lifts and grows** (`BF_HOVER_LIFT`,
  `BF_HOVER_GROW`): it rises off the table — its shadow slides out — and
  scales up 6 %, and what sits on it (chips, badges) follows. Only a hand
  card lifted; a battlefield card sat still while its preview appeared.
  - The tilt toward the camera followed (2026-09-28, "Focus while
    choosing, a felt table, hover tilt" above) without a pivot.
- ✅ **Layout harness:** a `--screenshot` run ignores the mouse (the
  desktop cursor over the window hovered a card and popped its preview
  into the shot); `--hover-card NAME` hovers one on purpose;
  `--mana-gallery` also lays out a real option-ballot modal.

## Mana symbols (2026-09-27) — shipped, with residuals

- ✅ **Costs draw as mana pips** (`mana_text`). The engine writes every
  cost the Oracle way (`ManaCost::summary()`'s `{3}{W}{W}`, an ability's
  `{2}{T}: Draw a card`) and the client printed the braces. `ManaText` on
  a node draws such a string as a row: each `{…}` a round pip in the
  printed symbol's colour with its letter or number — hybrids split corner
  to corner, `{T}` ↻, `{Q}` ⟲, `{E}` ⚡ — and the rest as text, wrapping
  between words where asked. The UI font has no mana glyphs, so a pip is a
  node. On it: the command-zone cost chip, the ability / alternative-cost
  / split-card / spree popups, the hand menu, the Alt tooltip, the hover
  panel's cost lines, the "{1}{U} to go" manual-tap banner, optional
  trigger prompts ("Pay {3} to keep this trigger?") and the devotion chip
  ("◆ {W}6 {U}2"). The mana-pool chips took the same palette, so a pool's
  white is a cost's white. Layout harness: `--mana-gallery`.
  - ✅ Phyrexian pips carry Φ. The fallback subsets hold only the symbols
    the client uses, so Noto Sans Math's was regenerated
    (`scripts/ui_fallback_fonts.py --only NotoSansMath`: `--only` rewrites
    one subset and keeps the rest, so it needs no Noto Emoji source, which
    `noto-fonts` doesn't ship; `--list` had crashed without `--emoji`).
    ⚠ **A glyph in a fallback font is reached only from a run in a script
    the fallbacks are registered under** (`theme::FALLBACK_SCRIPTS`). Φ is
    a Greek letter, not a symbol: with its glyph in the subset it still drew
    as a box until Greek was added. `every_ui_symbol_has_a_glyph` now checks
    each symbol's script too (`icu_properties`, a dev-dependency already in
    the tree through parley).
  - ✅ The decision modals' titles and option buttons draw costs as
    pips too (`ChooseOption` ballots — "Pay {2}" for ward —, the X
    picker's prompt, both mode pickers), through `mana_text::spawn_text`:
    plain text as before, wrapping mana text when there is a symbol.
    ✅ A target prompt's description reaches the hint chip as pips too
    (2026-10-12, Bevy 0.20's inline pips above).

## Paper-cut sweep (2026-09-12) — shipped, with residuals

A read of the client turned up four defects that read as bugs rather than
missing polish. All four are fixed; what each one *taught* is recorded here
because the shape recurs.

- ✅ **Four panels declared `Overflow::scroll_y()` and could not scroll.**
  `bevy_ui` 0.19 ships no wheel-to-scroll system — it contains no
  `MouseWheel` reader at all — so `ScrollPosition` is application-driven.
  Only the draft packs and the audit picker wired a handler, and each
  carried a private copy of it, identical apart from the marker type and
  the line-pixel constant. The game log (200-entry scrollback, clipped at
  420 px), the graveyard and exile browsers (85 vh), and the
  library-search decision grid were all clipped and unreachable. The
  search grid was the gameplay blocker: at 110 px tiles under a
  `max_height: 70vh` / `max_width: 85%` panel, roughly **13 × 4 ≈ 52 cards
  are reachable at 1080p and ~30 at 1440×900**, so a 60-card Demonic Tutor
  hid ~8 cards and a Commander search ~47 — with no way to reach them.
  Now one `systems::scroll::{Scrollable, handle_scroll}`, registered once
  in every app state; the two private handlers are deleted.
  - ⚠ **`ScrollPosition` is a required component of `Node`**, so tagging a
    panel is the whole fix — there is nothing to insert alongside it. The
    four `ScrollPosition::default()` calls the old code carried were inert.
  - ⚠ **A scrollable that is a flex item in a column also needs
    `min_height: Val::Px(0.0)`.** Flexbox's `min-height: auto` resolves to
    content height and outranks `max_height`, so the node grows to fit and
    never overflows. The audit picker documented this trap; the search grid
    had walked into it.
  - ⏳ Residual: the log renders newest-first, so a new entry arriving
    while the player is scrolled back shifts the view by a row. (It no
    longer rebuilds every row on each event — 2026-09-29, `LogRow` — but a
    row inserted at the top still moves what's below it.)
- ✅ **Gameplay keybinds fired while you were typing.**
  `handle_export_prompt_input`'s docstring states the rule — "the caller's
  input handlers should bail out early in that same frame to avoid
  double-binding" — and it was applied by hand at six sites and missed at
  four, while three of the six disagreed about whether the export prompt
  counted. So `k` in a chat line submitted Keep on a mulligan prompt, `b`
  picked Black in ChooseColor, `i` toggled the life graph, `[` halved
  animation speed, and `?` opened the help overlay. Now one
  `systems::input_guard::{TextInputGuard, text_input_active}`.
  - ⚠ **A system holding `ResMut<T>` of any guarded resource cannot take
    `TextInputGuard`** — `ResMut<T>` + `Res<T>` in one system is Bevy
    **B0002, which compiles cleanly and panics at schedule init**, i.e. at
    launch, on a machine with a GPU that neither CI nor this container
    has. `handle_export_keypress` owns `ResMut<ExportPromptState>` and hit
    exactly this. `System::initialize` raises the conflict and needs no
    resources present, so
    `input_guard::tests::every_text_input_guard_holder_has_a_legal_access_set`
    reproduces the launch check headlessly — verified to fail when the
    conflict is reintroduced. **Extend that test when a system gains the
    guard.**
  - Pointer input stays live while typing: clicking Keep with the chat bar
    open still works, only the shortcut is suppressed.
- ✅ **Editing your player name, then touching any in-game setting,
  reverted it.** `config::update()` re-read the file, edited that copy and
  wrote it back, leaving `ConfigStore` — built once at startup, never
  re-synced — stale. Every other path (`persist_stops`,
  `persist_animation_speed`, the settings menu) rewrites the *whole*
  document from the store, so the next one to fire restored the old name /
  join address / deck path. `update()` is deleted; `update_store()` takes
  `&mut ConfigStore` and is the only write path.
- ✅ **A hand-edited config bricked launch.** Native `load()` panicked on
  unparseable TOML, and the only UI that could have fixed the file was the
  one that wouldn't start. Now falls back to defaults and **leaves the
  broken file on disk** so the edit is recoverable; the wasm loader
  already did this and now shares `parse_or_default` with it.
  - ✅ The wasm branch of `config.rs` could not be compile-checked: the
    engine's `size_of::<AffectedIds>() <= size_of::<Vec<CardId>>()` layout
    guard is false on a 32-bit pointer. It is now 64-bit only, and
    `cargo check --target wasm32-unknown-unknown -p crabomination_client`
    is clean (see `web/README.md`).

Not fixed, and worth their own pass — each is systemic rather than a paper
cut, and the first two would make the third and fourth reviewable:

- ✅ **No z-layer table** — shipped as `theme::layer`. Twelve named bands,
  spaced by ten, replacing `-1, 0, 30, 35, 40, 45, 46, 60, 100, 1000`; the
  remap is monotonic, so no surface changed places. The twenty-one existing
  indices moved onto it and the surfaces that had *none* — thirteen
  `DecisionModal` roots, `GameOverModalRoot`, five cast-flow modals, the
  ability menu, both browsers, the help overlay — now sit at
  `layer::MODAL`, with the Alt-peek popup and pile tooltip above them at
  `layer::CARD_PEEK` (which is the prerequisite "Alt-Peek Inside Decision
  Modals" below was missing). `quality.rs`'s `GlobalZIndex(1000)` hack is
  gone: it existed only because "the mulligan / decision modals carry no
  z-index, so they'd otherwise render on top of this since they spawn
  later".
  - ⚠ The order is enforced by **eleven `const _: () = assert!(…)` in the
    `layer` module**, not by a test — a reorder fails the *build*, the
    same idiom `crabomination/src/game/layers.rs` uses for its struct
    sizes. Verified: pushing `MODAL` above `CARD_PEEK` fails with
    `error[E0080] … assertion failed: MODAL < CARD_PEEK`.
- ✅ **No modal focus arbiter** — shipped as `systems::esc`. Twelve
  independent `Escape` readers now consult one precomputed owner:
  `EscSurface` declares twelve surfaces topmost-first, `compute_esc_focus`
  walks them in order and names the first that is open, and each handler
  asks `esc.owns(…)`. The ten-predicate list in `handle_settings_toggle`
  is deleted — the pause menu splits into `close_settings_on_esc`
  (first in precedence) and `open_settings_on_esc` (opens only on an
  *unclaimed* press), so it no longer has to know any other surface
  exists. `EscConsumed` is retired.
  - ⚠ **Precedence is a precomputed resource, not a chained system set.**
    The obvious design does not fit this schedule:
    `cancel_pickers_on_escape` is pinned `.after(handle_game_input)` (so a
    click and an Esc in the same frame resolve as the click) while
    `handle_keyboard_cursor_input` is pinned `.before` it — a
    picker-before-selection chain closes that into a cycle Bevy rejects.
    Running in `PreUpdate` instead makes every consumer
    order-independent and moved nothing in the `Update` graph.
  - ⚠ **`compute_esc_focus` needs `.after(bevy::input::InputSystems)`.**
    `keyboard_input_system` also runs in `PreUpdate`, so without it Bevy
    may schedule the arbiter first and read *last* frame's
    `just_pressed`.
  - Deliberate behaviour change: the attacker-plan Esc site used to fall
    through on purpose, so one press cleared the plan *and* closed an open
    ability menu. The menu is an `EscSurface::Picker` and outranks the
    plan, so that is now two presses.
  - ⏳ Residual: `settings_menu.rs:61` (the *menu*-state settings panel)
    still reads `Escape` directly. It is in a different `AppState` with no
    rival surfaces, so it has nothing to arbitrate against — left alone
    deliberately.
- ✅ **48 hand-tuned chip colours** (2026-11-15) collapsed into six
  `player_stats::ChipFamily` colours (`theme::CHIP_*`): zones & info,
  resource, danger, restriction, protection, designation / turn effect — with
  a legend in the F1 overlay. The devotion chip, which showed whenever
  devotion was nonzero (nearly every game, and read as floating mana), now
  shows only while a card in play or in hand mentions devotion.
- ✅ **The help overlay had drifted** (2026-11-15). `crate::keybinds` is now
  the one table: `BINDINGS` (remappable, `Keybinds` resource holds the live
  key), `FIXED` (cursor, Esc, held modifiers, seat digits, colour letters).
  Every handler asks `Keybinds::just_pressed(Action)`, and the F1 overlay is
  drawn from the table — it had listed `P` as pass (it rolls the planar die)
  and missed chat, equip, the seat digits and the colour keys. Two real
  double-fires found on the way: `G` revealed a hidden agenda *and* opened
  the graveyard (the reveal is `R` now, and skips while a decision is up),
  and `E` on a hovered Equipment started equipping *and* ended the turn.
  `keybinds::tests::default_keys_only_share_where_allowed` keeps defaults
  apart. ✅ Button labels follow the live binding (the remap screen,
  2026-11-15).
- ✅ **`UiScale` was a stub, so text scaling was impossible** — shipped
  2026-09-27 as the UI size setting ("UI size and the menu", above).

## Client / UI follow-ups (M15 run)

- ✅ ~~**Convoke/Improvise cast UI**~~ — shipped. Right-clicking a convokable
  hand card opens the helper picker (`HelperTapState` +
  `spawn_helper_tap_modal`); confirming submits `CastSpellConvoke` (or
  `CastSpellWaterbend`) with the ticked helpers, arming the targeting cursor
  first for targeted spells. Backed by `HandAffordances.convokable` (a
  full-helper dry-run probe) plus `KnownCard.has_convoke` / `has_improvise`
  so the picker knows which permanent types can help. Residual: the picker
  lists candidates but doesn't preview how much each tap saves.
- **Master of Predicaments' hand pick.** The chosen card is auto-picked
  (the mana value furthest from the line) and the guess is asked of the
  resolving decider rather than routed to the guesser's seat.

## Client — Visualization

### Exile Zone Browser
✅ Shipped — `V` toggles a browser listing exiled cards with per-card
source annotations (linked exile, cipher, foretell, …).

### Card Tooltip with Full Oracle Text
✅ Shipped 2026-09-29 — the hover preview and the Alt peek print the card's
Oracle text (`card::oracle`, compiled in from `assets/oracle.tsv`): type
line and stats, every paragraph, both halves of a split / adventure /
prepare card, the shown face of a double-faced one, and a reminder for each
keyword the text doesn't explain. Tokens the catalog can't name read from
the view (type line, keywords, the engine's ability labels). Residual ⏳:
the table covers 22,144 of the catalog's 25,884 names (the rest are
synthesized cards Scryfall doesn't know) and goes stale as the catalog
grows — a newer card falls back to the phrased lines until
`CRAB_BLESS_ORACLE=1 cargo test -p crabomination_client oracle` rebuilds
it from `scripts/.scryfall_cache.json`.

### Graveyard Order and Timestamps
✅ Order shipped 2026-09-29 — the graveyard browser lists newest first (the
engine's last card is the top) and says so in its header. Residual ⏳: no
per-card "went there on turn N" timestamps; the view doesn't carry them.

### Token Labeling
✅ Shipped 2026-09-29 — art-less tokens get a drawn face (`card::proxy`),
and token art is fetched by exact name. ✅ (2026-11-15) Downloaded token art
is the first printing *named* like the token, which can differ from the
game's token in colour or P/T; the printing's colours and P/T are now saved
beside it (`crabomination_art::TokenArtFace`, `cards/<name>.jpg.face`) and a
token they don't fit draws its own face instead (`CardArtDir::has_fitting_token_art`).
Art saved before is purged once and fetched again with its face
(`purge_token_art_without_face`). ⏳ Residual: fetch the *fitting* printing
(`c:` / `pow:` / `tou:` in the search) rather than fall back to the drawn face.

---

## Client — UX

### UI backlog — competitor-parity sweep (2026-06-11)

Prioritized ideas from a parity review against Arena / MTGO / Cockatrice /
XMage, after the decision-coverage + stops + import session shipped.
Cross-references the detailed entries below where one exists.

**In-game, high impact**
- ✅ **Stack as a visual zone** — `update_stack_panel` now renders
  card-art tiles: the top item gets a large gold-framed tile with a
  "resolves next" line, the rest smaller thumbnail rows, each with a
  controller-colored edge strip (green = yours / orange = opponent's);
  the action column now has one contextual Pass / Resolve button.
  Hidden items show the cardback.
  ✅ Hover a tile → large preview (`ui_card_hover`); ✅ click → the log
  scrolls to the newest line about that object and flashes it
  (`systems::log_links`, 2026-11-15).
- ✅ **Undo / mana-tap rollback** — take-backs against bots, a half-paid
  cast included (2026-10-01, see the top).
- 🟡 **Battlefield organization at scale** — ✅ identical tokens cascade
  into piles with a ×N count chip (`creature_card_transform` +
  `token_badge.rs`); same-name lands already stacked. ✅ Pods seat two to
  an edge (`layout::pod_frame`; three players make a triangle), each seat
  laid out like a 1v1 near edge with a pile strip either side: five groups a
  row on every board, up from three and a half on each far board when all
  three opponents shared the far edge, and a wrapped creature row gets a
  whole card of depth instead of a shingle. ✅ Each aura/equipment is
  joined to its host by a cord (`gizmos::draw_attachment_tethers`).
- ✅ **Cost-payment feedback** — the manual-tap banner live-updates
  with the remaining cost ("{1}{U} to go") as sources tap; hovering a
  castable hand card rings the sources the auto-tapper would spend
  (`ClientView::auto_tap_preview`, read off the castability probe's own
  state, so no extra dry-run; `gizmos::draw_auto_tap_preview`, 2026-11-15).

**Quick wins**
- 🟡 **Clickable game log** — ✅ hovering a log line that names a card
  previews it (`ui_card_hover`, also wired onto stack-panel tiles).
  ✅ Click → a gold ring pings the permanent on the board
  (`log_links::draw_board_ping`, 2026-11-15).
- ✅ **Finish the hover oracle panel** — done before 2026-11-15: the panel
  prints the full Oracle text, keyword reminders, and for an unlisted token
  the engine's ability labels (`ui::hover_info_lines`).

**Bigger projects**
- 🟡 **Settings screen** — ✅ main-menu Settings panel
  (`systems/settings_menu.rs`): window mode (windowed / borderless),
  resolution presets, maximize-on-launch, render quality, UI size (also in
  the in-game Esc menu), animation speed, hand sorting — applied live and
  persisted. ✅ Keybind remapping (2026-11-15): Settings → Keyboard
  shortcuts (`systems::keymap_panel`) — click a row, press its key; a
  binding that now fires with another says so; Reset all; saved to
  `config.toml` `[keybinds]` (overrides only). Button labels ("Pass
  (Space)") and the hint line follow the live binding. Harness `--keymap`.
  ✅ Sound volume (Settings → Sound, 2026-11-15).
- 🟡 **Deck library** — Commander's deck picker (2026-09-26,
  `deck_picker.rs`) picks your stock deck and each bot's from the 183 stock
  lists, with search. Paste-from-clipboard import ✅ ("Paste a
  Decklist", in the menu and the lobby). Power tiers ✅ (2026-09-27, `pod::power`):
  each row shows the deck's tier 1-5 from its measured six-seat win share
  under bot play (`scripts/pod_power.sh` regenerates the table), and a bot
  seat left on Random is dealt a deck within one tier of yours — the same
  decks ran 0-67 %, so a random pod could seat a two-in-three winner against
  decks that almost never win. Your default deck is a random middle-tier one
  each launch (it was Sigarda, tier 1, every time). ✅ Imported decks are
  saved and listed ("Your Decks", 2026-09-30). ✅ The hosted lobby's
  Commander bots (2026-11-15): a lobby used to seat the field's first four
  decks in order, the same four every game; it now deals a power-balanced
  random field when it opens (`pod::power::balanced_field`, middle tier
  first, widening a tier at a time — the local pod's rule).
- ✅ **Deck import says what's wrong, all of it** (2026-09-26,
  `deck_import.rs`) — a list that can't play opens a report of every
  problem (each unknown card with the names it probably meant, or each
  format rule it breaks) with Copy list / Close; the status line had named
  four unknown cards and stopped. Names now match past accents and curly
  quotes. Layout harness: `--import-report PATH`.
- ✅ **Symbols drew as boxes** (2026-09-26) — the UI font (Mirano Extended
  Light) has 13 of the ~80 non-ASCII symbols the client prints, and Bevy's
  shaper (parley) falls back only to fonts it is handed, so ☠ 👑 ♥ ✋ ⚔ ▶ ▼
  ─ and 60 more were empty boxes on every screen. Four Noto subsets
  (~36 KB, OFL) are registered as fontique fallbacks
  (`theme::register_symbol_fallbacks`); `scripts/ui_fallback_fonts.py`
  rebuilds them and `theme::tests::every_ui_symbol_has_a_glyph` fails on a
  new symbol without a glyph.
- ✅ **Knocked out of a pod** (2026-09-26) — the game-over screen ranks the
  table (`GameState::placement`: "You finished 3rd of 4", each seat's turn
  and cause); the log says who went out (`GameEvent::PlayerLost`); your
  own HUD row collapses to "☠ OUT · cause" and the turn buttons hide; a
  "You're out" panel (Keep watching / Leave game) shows if the game is
  still going 2.5 s later — a local pod's bots finish in about a second,
  so it is for a network pod. Layout harness: `--viewer-out`,
  `--hold-seat N`, `--deck-picker`.
- ✅ **A player drops from a network game** (2026-09-26) — the log says so
  ("Ana disconnected — 60 s to reconnect before they concede", then
  "reconnected" or "didn't reconnect" + the concession) and the table plays
  on; before, every other seat waited on the empty chair for good. Since
  2026-12-23 the table can have a bot play for them, see above.
- ✅ **Bo3 + sideboarding UI** — see "Best of three" above.
- ✅ **Replay viewer** — see "Replays" above.
- 🟡 **Accessibility pass** — ✅ rings differ in shape, not only colour
  (`arrows::RingStyle`: solid = a legal target / ping / defender, dashed =
  the auto-tap preview, double = the permanent a decision waits on);
  ✅ Settings → "Reduced motion" (`GameplayConfig::reduced_motion`,
  `animate::ReducedMotion`): no impact bursts, hit flash, card jolt or mana
  motes, and rings / arrow light / the active-seat glow hold still — card
  moves and damage numerals stay (2026-11-15). ✅ Color blind friendly colors
  and high contrast (2026-12-23), see their section above. ✅ Keyboard in prompts
  (`systems::modal_keys`): while a decision prompt, the alt-cost picker or
  the game-over screen is up, Tab / arrows move a focus ring across its
  buttons and Enter / Space presses the focused one (its own
  `Interaction::Pressed` for one frame, right after `ui_button`'s pass, so
  every click handler answers it); the 3-D cursor yields meanwhile. ⏳ The
  other overlays (ability menu, browsers, Esc menu) aren't walkable yet;
  see "Theme variants". (Text scaling ✅ — the UI size setting.)

### Conspire cast UI (follow-up)
✅ Shipped 2026-09-30 — right-click opens the two-creature picker and
submits `CastSpellConspire` (see the section at the top).

### UI Roadmap (push claude/modern_decks — session-derived)

Ordering layer over the detailed items below. Cross-references existing
entries instead of duplicating; tiers ordered by start-here leverage.

**Player Crest track** — promote 3-D disc into stat readout + state
indicator + click target. Slims the 2-D chip strip.
- Phase 3 ✅ — damage/heal floaters: counting readouts and a numeral by
  each seat (`game_ui::life_ticker`, 2026-09-28).
- Phase 4 🟡 — the strips are slimmer (six chip colours, the devotion chip
  only where devotion matters, 2026-11-15). ⏳ Moving mana pips to a bottom
  bar: not done — the pip row reads well where it is.
- Phase 5 🟡 — ✅ a "Team A / Team B" chip beside each name in a team
  format (`table_awareness::team_label`; none in free-for-all). The
  commander emblem is dropped: every Commander seat has one, and the command
  zone already shows the commanders.

**Tier 1**
- X-ray card inspector ✅ — the hover preview's "on the battlefield"
  section: the body against the printed one, granted and lost keywords,
  attachments, counters, control, combat state, and the engine-checked
  actions (2026-10-01, see the top).
- Stop settings + auto-pass ✅ — per-step Auto/Stop/Skip overrides on
  the clickable phase chart (`systems/phase_bar.rs::StopConfig`), wired
  into `auto_advance_p0`; right-click = pass-until-step. Persisted in
  `config.rs` (`persist_stops`).
- Stack widget polish 🟡 — ✅ hover for source-card preview, ✅ click to
  scroll the log (2026-11-15). ⏳ promote `update_stack_panel` to a
  permanent floating panel.

**Tier 2**
- Unify decision modals ✅ — one card picker, one answering button, one
  ordered modal (`systems/decision_ui/`, 2026-10-01, see the top).
- Token stacking ✅ — identical tokens pile with a ×N chip; piles fan
  only three steps (2026-09-28).
- Valid-target affordance ✅ — non-choices dim while choosing
  (`systems::focus`, 2026-09-28); legal targets carry pulsing rings.
- Card-name → log preview ⏳ — hover region pops Scryfall image. See
  Hover-Dwell Card Preview.
- Theme variants 🟡 — ✅ high contrast and color blind friendly (`crate::colors`,
  2026-12-23); a light one ⏳.

**Tier 3**
- Replay scrubber ✅ — see "Replays" above.
- Controller ✅ (2026-11-15; since 2026-12-29 a pointer too, see "The next
  twelve") — `systems::gamepad`: each pad button
  presses the key it stands for (D-pad arrows, A Enter, B Esc, X pass,
  Y hint, RB attack, LB end turn, Select ability menu, Start help — the
  bound keys, so a remap moves the pad too), injected into
  `ButtonInput<KeyCode>` after Bevy's input pass: the pad drives the
  cursor, prompts and every shortcut through the keyboard's own path.
  Untested on a real pad. Touch ⏳ — `ui_button` already takes a tap as a
  click; the 3-D table has no touch path.
- Split `game_ui.rs` further ✅ — `visual_sync.rs`, `input.rs` and seven
  more (2026-10-01; see "Split `game_ui.rs`" below).

**Session follow-ups**
- Step-change → clear attack plan ✅ (2026-11-15) —
  `game::clear_attack_plan_on_step_change` drops the plan when the turn,
  active player or step moves on.
- Crest pip cluster — obsolete: the 3-D disc is gone (the HUD panel is the
  player now) and its chips already show poison, commander damage and energy.

### Undo / Take-Back
✅ Against bots, with no fishing and the log following the branch
(2026-10-01); with other people by consent, a list, and a setting
(2026-10-02). See the top. The plan, all five steps now done, is TODO's
"Phases 2–5 — player take-back".

### Responsive Stack Display
✅ The panel sits where the stack lane's fit kept room for it, clear of the
board in every duel from 1920x1080 up (2026-10-01, see the top).

### Per-Phase Auto-Stop Flags
✅ Shipped as click-to-cycle Auto/Stop/Skip on the phase chart, scoped to
your turns vs opponents' (`systems/phase_bar.rs`); right-click a step =
pass-until. Remaining: persist the configuration (see backlog above).

### Deck Browser
A pre-game or in-game panel listing the full deck composition (name + count
for each unique card) would help players understand the randomly-assembled cube
deck they are playing.

### Game Log Scrollback + Event Color-Coding
✅ Shipped: 200-entry scrollback, per-variant colors, color-blind glyphs,
turn dividers, ×N coalescing, player names. Remaining ⏳: clickable log
lines (hover-preview the named card — see backlog above) and event
filtering.

### Selective Attacker Picking
✅ Click-based per-attacker picking is wired (`game_ui/input.rs`, the
"Attacker selection" block): click an own creature to toggle it into the
plan, click an opponent planeswalker / player disc / 2-D HUD chip to
reassign the last-added attacker's defender, Esc / right-click to clear,
and `A` / the Attack button submits the picked plan (falling back to
"attack all eligible at next opp" when the plan is empty). Selected
attackers show their ⚔ chip (`combat_badge.rs`) and an arrow to their
defender.

✅ Drag an attacker onto its defender (player panel, planeswalker, battle)
as an alternative to click-to-assign (`systems::drag_act`, 2026-09-28).

### Hover-Dwell Card Preview
✅ Shipped as `ui::hover_card_preview`: hovering a card shows its art and
Oracle text beside it, clamped to the viewport. Since 2026-09-29 it sits
beside the card's projected rect rather than the cursor, so it never
covers the card it previews (the stack/log previews in `ui_card_hover`
sit beside their row the same way). ✅ Since 2026-09-30 it opens after a
300 ms dwell and fades in (see the section at the top).

### Decision Modal vs 3-D Hand Consistency
✅ The rule (2026-10-01): cards in your own hand are picked in the 3-D hand
under a banner (mulligan, put-back, discard, a "discard a card" cost);
cards anywhere else in a 2-D grid (`decision_ui::card_pick`).

### Right-Click Action Hint
✅ Shipped 2026-09-30 — a 🖰 chip names what right-click does with the
card (`hand_chips`; see the section at the top).

### Hand-Fan Spacing for Large Hands
✅ Shipped: past `HAND_FAN_SOFT_CAP` (7) the spacing shrinks to keep the
seven-card width, and since 2026-09-30 the droop and tilt follow the
card's place along that width (`layout::fan_arc`), so a 15-card hand keeps
the seven-card arc instead of sinking its ends below the window.

### Drag-and-Drop for Hand → Battlefield
✅ Drag-to-target shipped (`systems::drag_act`, 2026-09-28): drag a spell
onto its target. Hand cards still play on the press (a creature or land
casts the moment it's pressed), so there's no drag-to-position; the card
itself doesn't follow the pointer, the aiming arrow does.

### Settings Menu
The animation-speed slider is currently wedged into the quality panel
(`quality.rs::setup_quality_panel`). A proper Settings panel (audio,
key rebinds, accessibility) would cleanly separate these and give a
natural home for future global preferences. (UI size ✅, in both.)

### Auto-Pass Toggle
`auto_advance_p0` (`game_ui/auto_advance.rs`) decides for the player when to pass
priority. A toolbar toggle ("Auto-pass: On/Off") lets new players step
through their own turn priority-by-priority instead of having the engine
fast-forward.

### Alt-Peek Inside Decision Modals
✅ Shipped 2026-09-30: every card tile in a decision modal previews with
its rules text on hover and opens the large peek under Alt (see the
section at the top).

---

## Client — Engineering / Refactor

These don't change the player-visible UI but unblock parallel work and
reduce ongoing churn. Sequence them when scope or merge conflicts on the
Client UI layer become a recurring problem.

### Split the largest files (2026-11-15) — partly done
`menu.rs` 2,890 → 2,651 (the local bots' pilot and net loading →
`menu/bots.rs`), `systems/ui.rs` 2,536 → 1,691 (the zone browsers →
`systems/ui/browsers.rs`), `systems/draft.rs` 2,563 → 2,004 (deckbuilding and
opponent select → `systems/draft/screens.rs`). Each submodule is `use
super::*` with the parent re-exporting it, so no caller changed. ⏳
`counter_tooltip.rs` (1,830 lines of code + tests) and
`decision_ui/mod.rs` (2,200; already has `choice` / `order` / `card_pick`).
`format_event` already lives in the engine (`GameEventWire::fmt_for_log`;
the client's is a three-line wrapper) — the "Move `format_event`" entry
below is done.

### Split `game_ui.rs`
✅ Shipped 2026-10-01 — `systems/game_ui/mod.rs` (5,287 lines) is now a
100-line module root over `hud`, `phase`, `hint`, `log`, `stack_panel`,
`combat_preview`, `visual_sync`, `input` and `auto_advance`, beside the
earlier `buttons`, `popups`, `player_stats` and the rest. A pure move: each
submodule takes the root's imports and its siblings' items through
`use super::*`, the root re-exports them all, so no outside path changed.
`handle_game_input` (1,240 lines in `input.rs`) and `sync_game_visuals`
(1,100 in `visual_sync.rs`) are still one function each.

### Modal Builder Helper
🟡 Mostly done (2026-10-01): the card picks, the one-click choices and the
ordered modals each have one builder (`decision_ui::{card_pick, choice,
order}`), on the shared `spawn_modal_panel`. The steppers (damage
assignment, amount, divided damage) and the modes toggles still lay out
their own roots.

### Stable-Children for Stack Panel + Pile Tooltip
`update_stack_panel` (`game_ui/stack_panel.rs`) and the pile
tooltip (`ui.rs::pile_tooltip`) `despawn_children()` + rebuild on every
change. The pile tooltip has a TODO comment explicitly admitting "we
can't easily update the child text here, so just leave it" — i.e., the
tooltip shows stale data. Give children stable marker components
(`StackPanelRow(idx)`, `PileTooltipText`) and update text in place.
Also fixes visible tearing when unrelated `view` fields change.

### `DecisionView` Trait
`spawn_decision_ui` matches every `DecisionWire` variant and dispatches
to a separate `spawn_*_modal`; `handle_confirm`,
`handle_put_on_library_select`, etc. repeat the same per-variant
dispatch. A `trait DecisionView { fn spawn(...); fn confirm(...);
fn cancel(...); }` implemented per variant would centralize. Roll up
under the Modal Builder above when you tackle it. 🟡 The card picks share
one spawn and one confirm arm (`card_pick` / `pick_answer`), and the
one-click choices carry their answers (`DecisionChoice`).

### Move `format_event` to Engine Crate
`format_event` (`game_ui/log.rs`) is a 75-line match on
`GameEventWire`. Every new event type requires editing this client-side
function. Move to a `Display` / `fmt_for_log` impl on the wire type
itself in `crabomination/src/net.rs` so new event variants stay
self-contained. Pairs with the log-color-coding work above.

### Relocate `stack_card_transform`
✅ Obsolete — the helper went with the stack lane (`730fb14f7`); stack
cards are placed by `card/framing.rs::stack_lane`.

### Responsive HUD Layout
Most HUD panels use hardcoded `Val::Px` margins and widths
(`game_ui/hud.rs`, `decision_ui.rs`'s `max_width: 560`,
`ui.rs`'s `BROWSER_CARD_WIDTH: 220` × 4 cols = ~960 px island). At 720p the
bottom player panel collides with the stack panel + AttackAllPanel;
at 1440p+ everything sits in a small island. Audit `Val::Px` →
`Val::Percent` / `Val::Vw` / `Val::Vh` per panel and add a `UiScale`
resource. Subsumes the existing "Responsive Stack Display" entry above.
(`UiScale` ✅ 2026-09-27: Auto is 200 % at 2160 px high, so a 4K window
lays out as 1080p doubled rather than as a small island.)

🟡 **The table half is done (2026-09-23); the HUD half is not.** The camera
is now fitted to the window (`card/framing.rs`): the closest pose that keeps
a busy board on screen and clear of the corner panels, refit on resize. With
the opponent's 1v1 hand moved beside their deck and the viewer's hand off
their land row, 1v1 cards at 1920x1080 went 121 → 129 px (242 → 279 at 4K);
pods, now seated two to an edge, went 80 → 99 px (160 → 212 at 4K) with
every board wider. `framing::tests::budget` gates the numbers. The panels
themselves are still fixed-px, and **they are what bounds the table**. The
action buttons moved from the near-left corner (the widest part of the
view) up under the phase chart, and Export State / Surrender / the
duplicate Leave went to the Esc menu: pods 86/77 → 99/84 px, 1v1 125/114 →
129/118. Next to bind: the game log for a pod (96/89 px without it), the
phase chart for a 1v1 (136/124). The player panel's chips now wrap at the
width the fit reserves (2026-09-27, above), so it no longer runs under the
opponent panel at 1280x720. The fit only knows the panels by the nominal rects
in `framing::hud_rects` — a slot system that reported real rects would let
it use space an empty log or a short chip row leaves.

---

## Client bot speed + live hint (2026-12-01)
Client pilot, FRA sealed, release-fast, 1 game thread, `CRAB_MCTS_TIMING=1`:
base p50 0.171 s / p90 0.350 s; breakdown simulation 92.5 %, net forward
6.7 % (so forward batching can't pay: dropped). What landed:
- `MctsConfig::menu_threads` (menu rollouts in parallel, seeded so the
  answer is unchanged): mt4 p50 0.069 / p90 0.106, mt8 0.043 / 0.068. The
  client uses cores-2 clamped 1..12 (`CRAB_BOT_MENU_THREADS`).
- `stop_margin` / `stop_min_visits` (stop when the leader can't be caught):
  sm10 p50 0.205, sm20 0.182, i.e. no gain, so it's off (`CRAB_BOT_STOP_MARGIN`).
- Client cap of 2 s per decision (`CRAB_BOT_DEADLINE_MS`).
- Hint: `server::hint` runs on a thread with a `mcts::with_progress` observer
  and streams `ServerMsg::HintProgress` (leader, win %, runner-up,
  done/budget). It is prefetched when the human gets priority
  (`CRAB_HINT_PREFETCH`), and stale jobs are cancelled on a state change.
- Horizon 2 vs 3 turns: p50 0.103 / p90 0.255, but strength is 49.2 / 48.0
  (FRA, 48 decks × 20, s43 / s97). That fails, so it stays at 3 (`CRAB_BOT_HORIZON`).
- Not applicable: subtree reuse. The root search is flat, so there is no
  tree to keep, and an identical re-ask is the hint prefetch.
