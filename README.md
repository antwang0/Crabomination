# Crabomination

**A Magic: The Gathering rules engine, 3D client and self-play AI, written in Rust.**

![A two-player game in the Crabomination client](docs/media/duel.jpg)

Crabomination is a from-scratch implementation of the Comprehensive Rules,
with a hand-written catalog of about 29,000 printed cards, a Bevy client that plays
duels and four-player Commander pods, and bots trained by self-play.

- **Rules engine:** the stack, priority, state-based actions, the layer system,
  replacement effects, combat and multiplayer Commander. It is pure Rust with no
  rendering dependencies. 3,074 conformance tests are named after the 147
  Comprehensive Rules sections they cover ([coverage](docs/CR_COVERAGE.md)).
- **Card catalog:** 32,867 card definitions, each a Rust factory function:
  about 29,100 printed cards, checked against Scryfall's oracle data by audit
  scripts and about 30,000 tests, and about 3,700 invented Strixhaven-style
  ones, which have no oracle text to be checked against.
- **Formats:** Modern, a Modern-style Cube, Draft and Sealed with the packs of any
  set there is enough of, Jumpstart and Momir, against bots or online with friends, and
  Commander for 2 to 6 players, with Brawl, Oathbreaker, Pauper Commander and Kingdoms.
  Or all of you against a Horde.
- **Client:** a 3D table with targeting arrows, combat planning, stack and
  decision modals, a game log, undo/take-back, four guided games (menu →
  Learn to Play), two at one computer, an adventure, puzzles (your own mistakes among
  them), a deck builder, and a portrait, playmat and card backs of your choice. Cards can
  be shown in eleven languages. Settings has color blind
  friendly colors, high contrast, UI size and reduced motion.
  It runs natively or [in the browser](web/README.md) (WebAssembly), against bots too,
  and there it can be played by touch.
- **Multiplayer:** lobbies hosted from the client or by a standalone server,
  joined from the local network or by invite. Bots fill empty seats, and a
  player whose connection drops gets their seat back.
- **AI:** determinized Monte Carlo tree search with a learned value net as its
  leaf evaluator, trained on self-play. Separate nets learn to build sealed
  decks. The [ML design and results paper](docs/paper/ml_design.pdf) explains
  how it all works and what was measured.

## Screenshots

| | |
| --- | --- |
| ![Four-player Commander pod](docs/media/pod4.jpg) | ![Casting Lightning Bolt at a creature, with a targeting arrow](docs/media/target.jpg) |
| A four-player Commander pod, with playmats and card backs the players picked | Targeting: Lightning Bolt aimed at a Serra Angel |
| ![Three spells on the stack](docs/media/stack.jpg) | ![Attackers and blocks in a pod](docs/media/podcombat.jpg) |
| Responding to a three-deep stack | Combat across a pod: three seats attacked at once |
| ![The scry decision modal](docs/media/scry.jpg) | ![Planning blocks](docs/media/blocks.jpg) |
| Decisions open over the board: here a scry, whose cards you drag where you want them | Planning blocks against an incoming attack |

Combat damage, deaths and mana, animated:

![Damage numerals, death bursts and mana effects playing out on the board](docs/media/effects.gif)

<img src="docs/media/menu.jpg" alt="The main menu" width="480" align="right">

## Download

| | |
| --- | --- |
| **Windows** 10 and 11 | [crabomination-windows.zip](https://github.com/antwang0/crabomination/releases/latest/download/crabomination-windows.zip) |
| **Mac**, Apple silicon and Intel, from macOS 11 | [crabomination-mac.zip](https://github.com/antwang0/crabomination/releases/latest/download/crabomination-mac.zip) |
| **Linux**, x86-64, from 2022 or later | [crabomination-linux.tar.gz](https://github.com/antwang0/crabomination/releases/latest/download/crabomination-linux.tar.gz) |

Unpack it and start the game; there is nothing to install. It needs a graphics
card with current drivers. The program isn't signed, so the first time:

- **Windows** says "Windows protected your PC": **More info**, then **Run anyway**.
- **macOS** says it can't check the app: **Done**, then **Open Anyway** in System
  Settings, under Privacy & Security.

Decks, settings and card pictures are kept in your own folders, which `README.txt`
in the download names, so a new version finds them. The game says in the menu when
one is out (it asks GitHub at each start; **Settings** turns that off), and
**Update** there puts it in place of the one you have.

For a server of your own there is
[crabomination-server-linux.tar.gz](https://github.com/antwang0/crabomination/releases/latest/download/crabomination-server-linux.tar.gz).

## From source

```sh
cargo play                  # the client, with the engine optimized (alias in .cargo/config.toml)
cargo run -p crabomination_server            # a LAN lobby server on :7777
scripts/suite.sh   # the test suite (needs cargo-nextest)
```

`cargo play` is `cargo run --profile play -p crabomination_client`. A plain
`cargo run` leaves the engine at opt-level 0, where the bot thinks about 47 times
slower. The client needs a GPU; building it on Linux needs the system packages
listed in [`docs/CLIENT_BACKLOG.md`](docs/CLIENT_BACKLOG.md).

On the menu's **Play** page, pick a format and press **Play vs Bots**,
**Draft a Deck First** or **Watch Bots Play**. **Online** is for hosting and
joining games.

- **Cards** says what a 60-card deck may have: Standard, Pioneer, Modern, Legacy,
  Vintage, Pauper, or any card there is.
- **Variant** adds planes with rules of their own (**Planechase**), one player
  against all the others (**Archenemy**), two teams of two that take their turns
  together (**Two-Headed Giant**), two teams of three (**Emperor**), secret roles
  (**Kingdoms**, below), or an army that plays by itself (**Horde**, below).
- **Jumpstart**: pick two of thirty small packs, each with a theme and its own lands,
  and play with both of them shuffled together.
- **Momir**: nobody brings a deck. You have basic lands, and once in each of your turns
  you can discard a card and pay any amount of mana for a random creature of that cost.
- **You and a Friend**: two of you take turns at one computer, against each other or
  together. Between turns the table is covered until the one whose turn it is says so.
  Partners may see each other's hands, so nothing is covered then.
- **Bots** have names, faces and things to say, and play in one of three ways: the
  reckless attack whenever they can, the careful keep enough at home to block with, and
  the vengeful go for whoever hurt them last. **Mute** works on them too.
- **Players**: 60-card decks and drafted ones are for 2 to 6 too, each against all
  the others.
- **Commander** comes in four kinds: the usual one, **Brawl** (60 cards; 25 life for
  two players, 30 for more), **Oathbreaker** (a planeswalker and its spell lead 58
  others) and **Pauper Commander** (all commons, led by an uncommon creature).
- A **Commander Draft** is the fifth: packs of twenty cards of Commander Masters, Battle for
  Baldur's Gate or Commander Legends, two cards at a time with seven bots. Build sixty cards
  around a legend you picked, then play the others at tables of four. Online, two to six of
  you draft it with bots in the other places, and then play each other.
- **House** sets rules of your own: how much life to begin with, a free mulligan, no
  Commander damage, and a chess clock for each player.
- **Learn to Play** has four short games that say what to do next and why: a first
  game, answering spells on the other player's turn, fights in combat, and
  Commander with four at the table.
- **Hint** (**Q**) shows what a strong bot would do in your place. Press it again to see your
  best three plays, each with its chance to win and what the others would probably do next.
- **Why?**, on a bot's line in the game log, shows what else the bot could have done there
  and how it rated each. **Earlier** and **Later** go from move to move.
- **Repeat That** comes up when you have been through a loop once: say how many times to do
  it again, up to 999, and it is played out. Other players are asked first, it stops if
  something gets in the way, and **Undo** takes all of it back.
- Hold **Alt** over a card for a large view of it, with the official rulings on it.
- A **controller** does everything but type: the left stick moves a pointer, the
  D-pad goes from card to card or button to button, and **Start** lists the rest. The
  hints name its buttons while you hold one.
- **Cube** drafts the game's own cube or one of yours: paste its card list.
- **Draft** and **Sealed** open the packs of any set that the game has enough cards
  of, with as many of each rarity as the real ones. A draft can also be one for two:
  in **Winston** you look through three piles that grow until someone takes them, in
  **Grid** you take a row or a column of nine cards in turn. And for two to four, in
  **Rochester** the packs are opened one at a time for all to see, and you take cards
  from each in turn; in **Rotisserie** all the cards lie open from the start.
- **Look Back**, after a draft, goes through it pick by pick: what was in the pack,
  what you took, what a bot would have, and which cards came around again.
- **Daily Draft** has the same set and packs for everyone on the same day. Once your
  deck is built you get a code, which has your record in it too as you play the
  seven bots. Send it to friends, paste theirs, and see your decks and records next
  to each other. No server is involved.

### Kingdoms

A game of Commander for four to six in which everyone has a secret role. Only the
**King** is known, who goes first and has ten more life. The King and the **Knight**
win once the others are out, the **Bandits** win when the King falls, and the
**Renegade** wants to be the last one left with the King, and then to beat them.
Whoever is out shows their role. Bots play their own role, and go by who has
been after the King.

### Horde

One to four of you, together, against an army: Zombies, Goblins, Vampires, Beasts or
Eldrazi. You take your turns at the same time and share your life. The army waits for
three turns (four, if you're alone), then turns up cards from its library every turn
until one is no token, and everything it has attacks. Later more come at once. It has
no life: what you deal it comes off its library. Empty that and clear its side of the
table to win. It can be played with any decks: constructed, Commander, drafted, or two
Jumpstart packs; and with bots at your side, a friend at the same computer, or online.

### Adventure

**Adventure** begins with a small deck and two roads, each with five places that have a
set of their own and four people to beat. They have names, faces, decks they like to
play, and better cards the further you get. A win brings packs of the place's set for
your collection, and the deck is yours to change between matches.

- Nothing is locked: play anyone at any time.
- The last one of each place plays a best-of-three match.
- On the **Far Road** everyone has a rule of their own, such as a card they begin with
  on the table, and it is much harder.
- You can have several adventures, each with its own collection. They are kept as you go.

### The Climb

**The Climb** is nine matches at most: the first one you lose ends it. Begin with a deck of 24 cards,
and beat nine opponents in a row, each a little stronger than the one before, with a boss on
every third floor. After every win, take one of three things along:

- up to two new cards out of five,
- a rule of your own for every match from then on, such as a card that begins on the table,
- or a smaller deck: leave cards behind to draw the others more often.

Nothing carries over to the next climb, and nothing is locked.

### Famous Decks

**Famous Decks** has four decks of each World Championship from 1997 to 2004, card for card
with their sideboards, from Jakub Šlemr's black deck to Julien Nuijten's. Pick any
two: play one against the other, for one game or a best of three, or watch bots do it.

**Beat the Champions**, on the same page, takes one of them against the winners of all
eight years, in order. Each is one match, won or lost, and then comes the next. How many
a deck of yours has beaten at best stays on it.

### Puzzles

**Puzzles** has boards where the bots once went wrong, to find the right play on.

**Win This Turn** has boards that the computer sets up, as many as you like: you have a few
creatures, lands and cards in hand, and they can only block. Each was checked: there is a way
to win at once, and attacking with everything isn't it. There are three levels, and every
board has a number, which is the same board for everyone. **Show a Way** tells how it's done.

Two more kinds are your own:

- **Your Mistakes**: after a game against a bot, **Find Your Mistakes** goes through
  what you did. At each choice it plays on many times from what you did and from what
  the computer would have done, with other cards in the hands and libraries you
  couldn't see, so bad luck is no mistake. The choices that cost you most are there to
  be tried again. For a long game that can take a few minutes, in which you can do
  something else.
- **Set Up a Board**: put any cards on both sides, say whose turn it is and what there
  is to do (win this turn, win by your next, survive theirs, or just play), and play it.
  **Copy** makes a text of it that anyone can paste there. **Make a Puzzle**, in a
  replay, begins with the board you're looking at.

<br clear="right">

## Your decks

- **Build Around a Card** makes a whole deck for a commander, or for any other card: 100
  cards at the bracket you choose, or sixty for Standard, Modern, Pauper and the rest.
  It goes by what people play together. Change what you like, or have it build another.
- **Versions** has every save of a deck: what changed, how often you won with each, and
  **Go Back** to bring one back.
- **Keep or Mulligan?**, in the deck builder under a sample hand: say what you would do
  with it, and the computer plays that hand and a new one many times each and shows how
  often either wins.
- **Your Numbers**, in **History**: how often each of your decks wins, going first and
  going second, against which colors and decks, and which cards you drew in the games
  you won.
- **Language of the cards**, in the settings, shows your cards in German, French,
  Spanish, Italian, Portuguese, Japanese, Korean, Russian or Chinese, where they were
  printed in it. The game itself stays English.

## Playing with others

- **Host Game** runs a lobby server inside your client and opens a lobby in
  the format you picked. Others on the same network see your game on their
  Online page; anyone else needs the invite the lobby shows (**Copy Invite**),
  pasted or typed under **Have an invite?**. Browsers can join too.
- The Online page lists whom you have **played with lately**. **Look In** goes to
  the server you met them on; **Invite** opens a table and copies the invite to send
  them. At a table, whoever else is on the server and not playing can
  be asked in with a press.
- A server's address works there too, and shows the games on it: join one,
  watch one, or start your own.
- The host sets the table's rules in the lobby. **Cheats** (the debug console)
  are off unless the host turns them on, and everyone at the table sees when
  they are. **Invite only** keeps a lobby off the list. **Ban Universes Beyond**
  (Modern, Commander and Cube) keeps out the cards that are only from other
  worlds, such as Marvel or Final Fantasy.
- At a **Commander** table each seat shows its deck's bracket (Wizards' five
  Commander Brackets) and why it isn't in a lower one. **Highest bracket** keeps
  out the decks above it, the bots' too.
- **Show Win Odds** in a lobby gives each deck's chance to win, by a model
  trained on bot games: how the decks compare if the same bot plays them all.
  Everyone sees it only for themselves, and once there are decks to compare.
- **Best of three** makes it a match for two. Between games you're both back at
  the table: the loser says who goes first, either of you can sideboard, and
  the next game starts when you're both ready.
- **Tournament** has 4, 6 or 8 of you play three rounds of matches for two, each
  against someone else with about as many points, with one deck throughout. The
  standings show how everyone does, and whoever is done with their match can watch
  another. Bots fill the open seats. After a draft or with sealed decks it works the
  same.
- **Draft** (your cube, the game's, or any set) has 2 to 6 of you draft first, from
  the same packs, with bots in the other places of a pod of eight, or two of you
  Winston or Grid style, or up to four Rochester or Rotisserie style. Everyone picks
  at the same time, then builds a deck in the deck builder, and the game starts
  when you're all ready. Afterwards you can play the same decks again, change
  them, or have a new draft.
- **Sealed** goes the same way without the picking: each of the 2 to 6 of you
  opens six packs of your own, of the set the host chose, and builds a deck from
  them. Bots open their own too.
- **Minutes to build** limits the time for those decks. When it runs out, the
  server finishes the decks that aren't done, around the cards you had put in,
  and the game starts.
- Close the game while you draft or build one of those decks, or between two games
  of a match, and you can go on where you were: **Back to the Table** in the menu.
  If you're the host, that opens the table again for everyone.
- **House rules** are the same as against bots: starting life, a free mulligan,
  Commander damage, and a chess clock.
- A game that has begun without you is on the list under **Online**: **Play for the
  Bot** takes a bot's seat in it, with the cards it has, to the end of the match.
  The host can turn **Latecomers** off.
- A dropped connection is retried for five minutes. The server holds the seat
  for one minute, or for five after a restart of the server itself. If the
  hosting client goes down, **Rejoin Last Match** hosts the match again.
- **Put Aside**, in the menu during a game (`Esc`), stops it to go on another day,
  once everyone at the table agrees. It waits in your list under **Online**, where
  **Continue** picks it up at the same turn. If you hosted it, that hosts it again;
  otherwise the host has to be there first, and can send you a new invite.
- The same button is there during a draft, while you build your decks, between two
  games of a match and between two rounds of a tournament. When you come back, no
  clock runs until everyone is there, or the host has given the seats of the missing
  to bots. **Copy Invite** beside the name of who is missing has what to send them. The
  table is kept by itself from then on, should you all leave again.
- If you host and have to go, closing the game asks what becomes of the others'
  game: **Hand It Over** asks them who can have it, and moves it to the first
  one that everybody can reach. They notice a second or two, and you can come
  back to it there, under **Online**.
- While a player is away, the others can pick **Let a Bot Play**. Once more
  than half of them have, and the player has been gone for ten seconds, a bot
  takes the seat instead of it conceding when the minute is up. The player gets
  it back whenever they return. The same goes for someone who is connected but
  has stopped playing: once the game has waited a minute for them, the others can
  vote.
- **React** (`Y`) says something without typing: `1` to `8` for "Nice!", "Good
  game!" and so on. It shows at your seat, as what you type does (`T`). You can
  talk for two minutes after the game too. While you draft or build a deck,
  **Chat** at the bottom left has all of that. **Mute**, in the same menus and
  beside each player in the lobby, hides what a player says.
- **Point** at a card or a player (`.`, or a middle-click) and it is ringed for the
  whole table.
- **Deals** (`,`) in a game of three sides or more: ask someone not to attack you
  until your next turn, or to attack someone else, and say what you give for it.
  The table sees what was agreed, and who breaks it. Bots answer too, and keep their
  word. They also offer some themselves, when they are in trouble or someone gets too
  far ahead; **Deals from bots** in the settings turns that off. Nothing in the rules
  holds anyone to a deal.
- **Watching** a game, the buttons at the lower right pause it, step through it and
  set the speed, on a server too: the game goes on without you, and **Catch Up** gets
  you back to it. You can
  talk with the table.
- **Over the internet**: under **Host a Game**, set **Open to** to **The
  Internet**. The game asks your router to let players in (UPnP), and the invite
  carries your public address once it has. If the router refuses, or is behind
  another one, as with some providers, the game tries IPv6, where your computer has
  an address of its own and the router only has to let players in to it. That invite
  is longer and starts with `[`, and works for friends whose connection has IPv6 too.
  The lobby says so if nothing helped. You can then
  forward TCP port 7777 (and 7778 for browsers) to your machine yourself, and
  start the client with your public address in `CRAB_PUBLIC_ADDR`, such as
  `CRAB_PUBLIC_ADDR=203.0.113.7`. Behind a provider's router, without IPv6, only a
  server somewhere else helps. Nothing is encrypted unless a proxy adds it (`wss://`).

A server that outlives your client is `cargo run -p crabomination_server`, or the
one to download above. It
keeps running matches, and tables with a draft, decks being built or a
best-of-three match, in `saved_matches/` (`CRAB_SAVE_DIR`), so players can rejoin
them after a restart. The
files hold every player's hand and library: anyone who can read them can cheat. The
other options are at the top of
[`crabomination_server/src/main.rs`](crabomination_server/src/main.rs).

## Your look

**Your Look** in the menu picks the cards whose art is your portrait, your playmat
and the backs of your cards. The players you meet online see them too. They are
told only which cards it is, so nobody can send you a picture of their own, and
**Others' looks** hides their playmats and card backs.

## Coming back to a game

A game against bots is kept when you leave it, or if the program closes: the menu
offers **Continue**, with the log and the replay from its first turn.

So is a draft against bots, and a Sealed pool once you have put a card of it in your
deck. When the deck is built, all seven others at the table are there to play, one
after another, with your record so far. The last three such drafts and pools are kept.

A game or a table online is kept with **Put Aside**, as above.

## Watching a game again

**History** in the menu lists the games you finished, with **Watch** on those
that were kept (the newest 100 against bots, and as many online), and the end of a game offers **Watch Replay**.
Play it through or step from one play to the next, by turns or to any point of
the win-chance strip, which marks where the game swung. The keys are Space, the
arrows, Shift with an arrow for a whole turn, Home and End.

A game against bots on your own machine can also show every hand, and **Play
From Here** takes it up again from the moment you're looking at. A game on a
server shows what you could see at the time. In a browser, replays last until
the page is closed.

**Share** beside a game writes its replay to one file in your Downloads folder, to
send to anyone. It shows all that you can see in it, so of a game against bots on
your own machine every hand. **Replay Files** in History lists those in Downloads;
from anywhere else, drop one on the window.

## When something goes wrong

**Report a Problem** (`X`, the Esc menu, or the end of a game) asks what happened and
opens a filled-in report on this page's issues in your browser, where you read it
over and submit it yourself. It has the game's version, your system, the last lines
of the log and how the table stood. Nothing is sent before that. After a crash the
menu offers the same.

## Playing your own deck

**Build a Deck** in the menu has every card in the game to search, with the
deck's mana curve, whether it is legal, and sample hands. It saves to **Your
Decks**, where any deck can be played or changed again.

Wherever a decklist can be pasted, so can the link to a public deck on
[Archidekt](https://archidekt.com). The other deck sites have no way in for programs;
copy the list itself from those (most have an Export button).

**Test Deck** has bots play the deck many times against others about as good, in the
background while you go on with it. It says how often it won and against what it did
worst, how often it was short of lands or drew too many, and which cards got stuck in
hand. Bots play some decks worse than a person does, combos above all, so the number
is best for comparing two versions of a deck.

**Open a Sealed Pool** (under Sealed) deals you six packs of Secrets of
Strixhaven or Reality Fracture to build from. For those two sets a trained deck
net can sort the pool by what it would add next, finish a deck you started,
swap in a better card and compare your deck with its own.

For a Commander deck it says which **bracket** it is in, and **Why, and Win Odds**
lists the cards behind that, with the deck's estimated chance to win against three
of the game's own decks.

**Combos** shows those the deck has all the cards for and those it is one card away from,
what each of them does, and how it works step by step. One click adds the missing card.
They are the ones that players have collected at
[Commander Spellbook](https://commanderspellbook.com); in a browser, the steps are on
its own pages.

For Commander and 60-card decks **Improve** swaps in a better card, one at a time,
by how bots do with it; **Undo** takes it back, and it tries another.

The search takes plain words, or terms like Scryfall's: `t:goblin pow>2`,
`o:"draw a card" c:u`, `s:mh2 r:m`. **Tips** beside it has them all.

**Art** on a card (or a middle-click) shows its printings, to pick the one it looks
like. The pictures come from [Scryfall](https://scryfall.com).

**Best of Three** plays a match with the same decks, with a stop at your
sideboard between games; a bot changes its deck too, by what it has seen of yours.
It's in the menu for a match against a bot, and in the
lobby's rules for one online.

Decklists are Arena/MTGO text: `4 Lightning Bolt`, `4x Name`, a bare name
for one copy, `Deck` / `Sideboard` / `SB:` sections and `#` comments. Unknown
card names are reported, not silently dropped. Load one with **Paste a
Decklist**, **Open File** or **Your Decks** in the menu (a Commander lobby has
them too), drop the file on the window, or skip the menu:

```sh
CRAB_SEALED_DECK=/path/to/mydeck.txt cargo play -- --play sealed
CRAB_SEALED_SET=fra CRAB_SEALED_DECK=mydeck.txt cargo play -- --play sealed   # Reality Fracture
```

Lists are validated against the format: 40-card limited decks for
Sealed/Cube/SoS, 100-card singleton for Commander. A missing or invalid list
falls back to a generated build and prints the reason on stderr. Under Sealed
the opponent gets a fresh sealed build each match.

**The opponent** searches 256 determinized Monte Carlo iterations over a 3-turn
horizon and scores positions with the champion value net
(`nets/champion.safetensors`, or `CRAB_NET`). Expect about half a second per
decision, and a few seconds on a busy board. Without the net file it falls back
to a material-count evaluation and says so.

## Workspace

| Crate | What it is |
| --- | --- |
| [`crabomination`](crabomination) | The rules engine, bots, Monte Carlo search, the match server core, and the tools `bot_ladder` (paired bot-vs-bot evaluation), `bot_puzzles` (the blunder benchmark) and `fra_card_eval`. |
| [`crabomination_base`](crabomination_base) | The slow-changing data model shared by the engine and the catalog. |
| [`crabomination_catalog`](crabomination_catalog) | Every card, as a factory function, grouped by set. |
| [`crabomination_client`](crabomination_client) | The Bevy 3D client (native and WebAssembly). |
| [`crabomination_server`](crabomination_server) | The standalone TCP/WebSocket lobby server. |
| [`crabomination_nn`](crabomination_nn) | Dependency-light inference and training-row plumbing for the nets. |
| [`crabomination_ml`](crabomination_ml) | Candle-based training: value, policy and deck-building nets. |
| [`crabomination_art`](crabomination_art) | Card art lookup and caching. |
| [`crabomination_tests`](crabomination_tests) | The integration test suite, grouped into eight binaries. |

## Tests and releases

GitHub runs the tests, lints and the browser build on every push that touches
code ([`tests.yml`](.github/workflows/tests.yml)).

To release a version, set it in the `Cargo.toml` of `crabomination`,
`crabomination_client` and `crabomination_server` (and let cargo update
`Cargo.lock`). Then publish a
release on the [Releases page](https://github.com/antwang0/crabomination/releases/new),
with a new tag: `v` and that version. GitHub builds the downloads, starts each on a
machine that didn't build it, and puts them on the release
([`downloads.yml`](.github/workflows/downloads.yml)). Until then, a few hours, it is
marked as a pre-release; after that the links above lead to it and players are told.
Pushing the tag with git works too, and leaves a draft to publish.

## Documentation

- [**ML design and results**](docs/paper/ml_design.pdf) ([LaTeX source](docs/paper/ml_design.tex)):
  the self-play pipeline, encoder, nets, search and evaluation method, and what
  each round of experiments found.
- [`docs/ML_PIPELINE.md`](docs/ML_PIPELINE.md): how self-play data, the
  encoder, the nets and the training loop fit together.
- [FRA search and evaluation](docs/FRA_SEARCH.md) covers the recommended pilot, instant rankings, and reproduction steps.
- [`ML_NOTES.md`](ML_NOTES.md): the full experiment log, including dead ends.
- [`FEATURE_ROADMAP.md`](FEATURE_ROADMAP.md) and [`docs/SHIPPED.md`](docs/SHIPPED.md):
  planned and finished capabilities.
- [`TODO.md`](TODO.md), [`ENGINE_BACKLOG.md`](ENGINE_BACKLOG.md),
  [`docs/CARD_BACKLOG.md`](docs/CARD_BACKLOG.md),
  [`INCOMPLETE_CARDS.md`](INCOMPLETE_CARDS.md): open engine and card work.
- [`docs/DECK_FEATURES.md`](docs/DECK_FEATURES.md),
  [`docs/COMMANDER_BACKLOG.md`](docs/COMMANDER_BACKLOG.md): deck, cube and
  Commander coverage.
- [`PERF.md`](PERF.md): the simulator performance record (baseline,
  before/after log, profiles).
- [`CLAUDE.md`](CLAUDE.md): build, test and measurement conventions for
  contributors.

## Legal

Crabomination is unofficial Fan Content permitted under the
[Wizards of the Coast Fan Content Policy](https://company.wizards.com/en/legal/fancontentpolicy).
It is not approved or endorsed by Wizards. Portions of the materials used are
property of Wizards of the Coast. ©Wizards of the Coast LLC. Card images are
fetched from Scryfall at runtime. A card is shown in full art if it has been printed
that way, and not as its Universes Beyond printing if it has been printed in Magic's
own world.
