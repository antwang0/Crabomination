# FRA sealed corpus, 2026-12-22

200 random Reality Fracture (FRA) sealed pools with the deck built from each, and 600 bot-against-bot games between
those decks. For analysis on any machine: decks and text logs need nothing but this folder; replays need a build.

| File | What it holds |
|---|---|
| `decks.jsonl` | One line a deck: `deck` (its number), `main` (40 card names), `pool` (every card it was built from) |
| `games.tsv` | One line a game: `game`, `deck0`, `deck1`, `winner_seat`, `winner_deck`, `turns`, `actions`, `stop`, `seed` |
| `traces.tar.xz` | `traces/gNNNN.txt`, a readable log of every game (81 MB unpacked) |
| `records.tar.xz` | `records/gNNNN.jsonl`, a replayable record of every game (194 MB unpacked) |
| `positions/` | the positions the findings name, with what the move there must or must not be; `bot_puzzles --positions` asks any bot |

**The bot has moved on:** the client pilot of 2026-12-23 fixes most of what these games show (ML_NOTES x63 gate, x64, x65).

**Looking for play mistakes? `ANALYSIS.md` is the brief.** `scripts/corpus.py` unpacks and reads the games (`--help`).

To unpack by hand, outside the tracked tree (`python3 -m tarfile -e FILE DIR` works where `xz` is missing):

    D=target/corpus/fra-sealed-2026-12-22; mkdir -p $D
    for f in traces records; do tar -xJf corpora/fra-sealed-2026-12-22/$f.tar.xz -C $D; done

## Replays: check them first

**A record is tied to the engine that wrote it (commit `3d80084e4`).** A later card or rules fix can change what a recorded
action does, and that record then stops at the first action that no longer fits. So on a new checkout, first run:

    cargo run --bin bot_ladder -- --replay target/corpus/fra-sealed-2026-12-22/records

It names every record that no longer replays and exits 1 if there are any. The rest are good. To have all of them, check out
the commit above. The text logs, decks and results never go stale. (Since 2026-12-23 a duel's declarations come before anyone
acts, CR 508.1 / 509.1, so the 60 or so games with a spell cast before blocks no longer replay to the end.)

    R=target/corpus/fra-sealed-2026-12-22/records/g0000.jsonl
    cargo run --bin bot_ladder -- --replay $R                       # list every action
    cargo run --bin bot_ladder -- --replay $R --at 58               # the position before line 58
    cargo run --bin bot_ladder -- --replay $R --at 58 --dump s.json # ... as a full game state

Add `--ask PROFILE` to `--at` to see what a bot would play there. For the bot that played these games:

    export CRAB_SEALED_SET=fra CRAB_POLICY_NET=nets/policy-champion.safetensors
    export CRAB_NET=nets/fra-v9-s43.safetensors,nets/fra-v9-s97.safetensors,nets/fra-v9-s151.safetensors,nets/fra-v9-s199.safetensors
    ... --ask mcts-net67-menu-mc-df-anm10-wd2-nn-ks-hr-ho-hc-sv-rs-kx-fp-ea+evid

It searches at random, so in a close spot it may not pick the recorded play.

## Reading a text log

- `# start p0 library: 1=Name, 2=Name, ...` gives every card's id. Names contain commas: split on `, (?=\d+=)`.
- `   13. p0 PlayLand(CardId(28)) [28=Plains]  ~~  T1 PreCombatMain | life 20/20 hand 6/7 ...`: the action, then the state
  after it, seat 0 / seat 1.
- `# snap T10 Draw active p1 || p0 life 19 lands 5/1 hand [...] crt [...] || p1 ...`: the board at the start of each step.
  Lands are total / untapped. Hand cards are `name:mana value`, `*` if payable right now. Creatures are `id=name P/T`, then
  `T` tapped, `S` summoning sick, `A` attacking, `B` blocking, then `k:` keywords (F flying, R reach, D deathtouch, 1 first
  strike, 2 double strike, M menace, P trample, V vigilance, X defender, I indestructible, L lifelink, U unblockable).
- `# end ...`: the final hands, libraries and graveyards.

Both hands are visible in the logs and records. The bots did not use that: their search guesses the opponent's hidden cards.

## How it was made

- **Decks:** 200 pools dealt from seed 6100, each built by the recipe the client's sealed opponent uses.
- **Colours are lopsided, because the builder prefers white:** 162 of the 200 decks play it. By basic lands: GW 52, UW 35,
  BW 34, RW 24, BG 18, GU 9, GR 3, BR 3, BU 2, RU 1, three colours 19. Split by colours before comparing cards.
- **Bot:** the client's (menu search on the four averaged FRA nets), 256 iterations a move, the same in both seats. It has no
  move clock here; the client's has one.
- **Games:** 6 a deck, and no two decks meet twice. Seat 0 plays first.
- **Do not read a deck's record as its strength**: six games a deck say little. The seats and pairings are not mirrored either,
  so use `bot_ladder`'s paired gates to compare bots or nets.

All 600 games ended with a winner. The seat that played first won 289 (48.2 %). A game took a median of 20 turns (both
players' counted; 11 to 57) and 528 actions. Every record replayed to its recorded result on the build that made it.

To make another (about 75 CPU-seconds a game on an optimized build), with the exports above:

    bot_ladder --corpus OUT --pools 200 --rounds 6 --seed 6100 --a mcts-net67-menu-mc-df-anm10-wd2-nn-ks-hr-ho-hc-sv-rs-kx-fp-ea+evid

It writes `decks.jsonl`, `games.tsv`, `records/` and `traces/`, and replays every game as it ends.
