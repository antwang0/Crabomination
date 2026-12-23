# AI improvements: the ranked list

What to fix or try next to make the FRA bots stronger, as of 2026-12-23. "Client" is the pilot the app plays (the menu search);
"scored bot" is the fast rule-and-net bot that trains nets, rates decks and plays the fast gates. "Finding NN" is
`corpora/fra-sealed-2026-12-22/findings/NN-*.md` on `modern_decks`: ten independent reads of the client's 600 recorded games,
which this list ranks and does not repeat. Everything else is from ML_NOTES x63 / x64 and the measurements at the end.

**Order is my judgement of gain for the effort.** A number is given only where one was measured. Nothing here is adopted unless it says so.

## Do these first

| # | Change | Why | State | Next step |
|---|---|---|---|---|
| 1 | Turn on `-wl-hm1` for the client's FRA duels | Four FRA gates read 51.1 / 50.6 / 51.8 / 50.5. It stops the client preferring to die next turn (finding 01.2, 09.3) | **On since 2026-12-23**, at the user's word | Nothing |
| 2 | Attack and block margin relative to the position, not a flat 0.10 | Four findings blame it (03.2, 04.1, 04.2, 09.1). When a position is worth 0.05-0.20, no attack or block can beat the rule's by 0.10 | **On since 2026-12-23** (`-ms`): the margin shrinks with the position, `0.10 * 2 * sqrt(q (1 - q))`, and is dropped for a winning pick or a lost rule pick. Lost playouts also tell a late loss from an early one (`-ll`) | Nothing. Passed x66 in one bundle (50.97 +- 1.98, no loss) |
| 3 | Keep two of the eight attack options for "everyone attacks" and "the best attack on a planeswalker" | With five or more attackers most options are nobody or one creature. 4 of 20 re-asked with 64 options changed to a clearly better attack (09.2) | **On since 2026-12-23** (`-ra`) | Nothing. Passed x66 in one bundle (50.97 +- 1.98, no loss) |
| 4 | The bot that plays the search's rollouts must not aim removal at its own creatures | Holding removal with no enemy target, the client kept a castable card on 11 of 32 turns, against 0 of 57 when there was a target (01.1) | **On since 2026-12-23** (`-rg`) | Nothing. Passed x66 in one bundle (50.97 +- 1.98, no loss) |
| 5 | Clean the search's move list (group A) | Junk copies take the eight places searched. 85 of 86 Garruk activations were the +2, and in 7 of 14 re-asked another move read 0.06+ better (07.1) | **On since 2026-12-23** (`-cf`, `-do`; A7 and A8 are in the second round) | Nothing. Passed x66 in one bundle (50.97 +- 1.98, no loss) |
| 6 | Play the one-ply search against the client | The one-ply pilot won 72 % on a five-list field where the evidence-scored bot won 59 % (`FRA_SEARCH.md`). The two searches were never compared | Both built | Registered as x70 (`.ladder/x70/run.sh`): 400 games each against the same field, after x63. They share a net slot, so not head to head |
| 7 | Finish the deck-value gate x63 | Deck values fitted to the client's own games. The current ones come from the scored bot's games | Playing, a third of 600 pools at 2026-12-23 20:00 UTC | Read at 600 pools |
| 8 | Let a better bot play the search's rollouts (`-rh`) | They are played by a bot that picks its spells at random. The scored bot there was never gated with today's search and FRA nets | Built, off; 2.8 times the CPU | Registered as an x69 screen at equal rollouts: 52.0 or it is dropped |

## A. Bugs and wrong rules (small, no debate about whether they are wrong)

**On for the client's FRA duels since 2026-12-23, at the user's word; gate x66 read 50.97 +- 1.98, no loss** (ML_NOTES x65): 1-6 for the search (`-cf`, `-do`), 10-16 for the rules both bots use
(`-cr`). Asked again at 90 of the recorded places, the client changes 66 answers (11 when the
unchanged client is simply asked twice). 9 is built and stays off: it lost a little
alone, and the set failed its first gate with it.

**The second round, built 2026-12-23, off** (ML_NOTES x67): 7 and 17-20 as rules both bots use, with 30 (`-cr2`), and 8 for the
search (`-cf2`). From group B: 24 (`-pm3`), 25 (`-lp`) and 26 (`-wp`). The six rules together **passed** their gate on the scored bot
(x67: FRA 50.30 +- 0.24, cube 50.88, SOS 50.55). The client has yet to play them (x68, after x63, with 27's replies in the bundle).

**The third round, built 2026-12-23, off** (ML_NOTES x69): from group B, 27 (`-rw5`) and 28 (`-rk-rt`: playouts that hold cards for the
other player's turn, so holding is priced by what it is for); from group C, 32 (`-rk`) and 34 (`-lh8`); and two small ones the findings
named that this list had missed, 7a (`-cf3`) and 20a (`-cr3`).

Search move list:

1. One copy of a loyalty ability, not one per X (`decision_menu.rs:base_moves` ignores `x_cost`; 67 % of 3,204 activations). 07.1
2. While a spell is on the stack at declare blockers, offer only blocks. The client's own spell was unresolved at blocks 58 of 58
   times it cast one there, so a pump or shrink doesn't count in the block. 06.2, and mine
3. Beneficial Auras never go on an opposing creature (Ferocity of the Hunt, 13 of 60). 05.1
4. After combat, no counters, flying or until-end-of-turn pumps for the opponent's creature, or for nothing (147 of 427 pump
   activations bought nothing). 05.2, 07.3
5. No pump in the own first main phase unless it is lethal or gives evasion. 47 of 62 bought 2 damage or nothing. 06.1. Played out it
   costs little that can be seen: +2.3 +-3.1 points a cast for the scored bot's choice, over 103 casts of four tricks, and the
   client casts one about once in five games
6. Flash creatures wait for the opponent's turn (28 of 33 were cast in the own main phase). 06.3
7. No second answer for a creature Infinite Coursework already holds. 05.3
   - 7a. No copy of a move that leaves its target or mode to the engine beside the ones that name it: it takes one of the eight places. 08.1
8. The list of blocks is cut at 256 newest-creatures-first; start it from the rule's block (106 of 4,293 decisions cut). 04.3. The
   list of attacks was cut the same way, which dropped "everyone attacks" from seven attackers up with a planeswalker to attack

Rules the bot falls back on:

9. A big attacker may not trade itself for a 1/1 deathtouch blocker (`block_outcomes`; 47 of 59 such attackers died). 03.1
10. Lethal past a planeswalker counts trample. 03.4
11. The lethal-block rule counts toughness damage (Ghalta) and tries more than one assignment. 04.1
12. Return the best card from the graveyard, not the cheapest (38 of 39). 08.1
13. Surveil and scry keep a land the hand is waiting for (87 of 88 binned). 08.2
14. Tokens have a value when something must be sacrificed; a sacrifice is compared with its payoff. 08.3
15. Hungering Puppetbeast can pick haste (0 of 21). 08.4
16. Charge the Sanctum's first strike counts in a fight (10 of 20 missed). 06.4
17. Auto-tap saves the colour of a card that is still castable (29 payments stranded one). 02.3
18. Academic Ascent isn't spent on an attacker after damage. 06.5
19. Tether Technician doesn't discard a real card for a 1/1. 08.5
20. The land picker compares this turn and next turn together. Today it takes any land that casts something now; x64 played out its
    disagreements with the client and the client's land was as good or better.
    - 20a. Short of lands with a hand it can't cast, scry and surveil put away a spell and dig for the land (kept 47 of 55 times). 08.2
21. The engine's own rules bugs (finding 10) are claimed by the Commander run in `ENGINE_BACKLOG.md`. Re-record the corpus after they land.

## B. How the client decides (each needs its own gate)

22. An attack or block that wins every rollout is played, whatever the margin; a rule's block that loses every rollout is not. 03.2, 04.1
23. Casting creatures before combat is a style, not a leak. The client casts 76 % of its permanents before combat and the scored bot
    33 %, on the same decks, but playing out 148 of the disagreements gives +0.1 +- 1.5 points for waiting: no cost to see. It does
    show a human opponent the creature before they block, so a "cast after combat on a tie" rule may be worth having against people.
24. After combat, "pass" and "hold" are one option, and passing over a playable card needs a lead of about 0.03. 01.3. Worth about 0.4
    points in all by my playouts, so low. Built for creatures and other permanents only: an instant, a flash card or an Aura may wait.
25. When the search passes its second main phase with a land in hand, play the land (226 of 8,746 turns). 02.1
26. Same for an unused planeswalker (Jace unused 40 of 84 turns with Way of the Paradox out). 07.2. Played out at 41 such passes it is
    worth -0.7 +- 1.2 points a time: it looks bad and costs nothing.
27. Search replies to the opponent's spells. The client made about five replies on the opponent's turn in 600 games and never
    considers one by search. The last try (`-mic..-ia`) read 50.43 against a bar of 50.5, on older nets; FRA cells 51.5 / 49.7.
    **Built, off** (`-rw5`): at the 252 of 4,031 recorded reply windows where it changes the answer it gains 3.8 +- 1.9 points, about 0.8
    a game (ML_NOTES x69). It plays its games with the second round (x68).
28. Search what to hold up: compare "cast now" with "keep the mana" through the opponent's turn. One-ply's `--reserve-main` does this
    for one instant at a time. **Built, off** another way (`-rk-rt`): the playouts hold such cards themselves. Waits for its games (x69).
29. Merge creatures into one option only if the pending spell doesn't touch them (seen in `fra_a_body_and_the_trick`). Moot with `-do`:
    no spell of the client's own is pending when it declares.
30. Mulligans: never bottom a spell with five lands (6 of 16). The wider rule failed at 49.2. 02.4

## C. A stronger search

31. Rollouts by the scored bot instead of the random one (`-rh`). Never gated with today's menu search and FRA nets. It costs more per
    rollout, so compare at equal time and at equal rollouts.
32. A middle way: the random rollout bot with the attack, block and aim guards only. **Built, off** (`-rk`): it casts its best-ranked card
    instead of a random one. With `-rt` a move costs a third more, so an even result is a loss. Waits for its games (x69).
33. More rollouts, simply because there is time: moves take 0.07 s at the median. Expect little. 256 beat 64 by about 2.4 points, but
    512 beat 256 by only 0.6 (within noise).
34. Longer rollouts late in the game: 14 turns fixed a hold that 3 turns got wrong (01.3), and late games are cheap to finish. **Built,
    off** (`-lh8`, from turn 14): three times the cost over a game. Waits for its games (x69).
35. Correct the net's optimism inside the search. At the client's decisions it reads about 7 points high, and 64 full playouts
    predicted the result better (Brier 0.161 against 0.188). Low: averaging both seats' reads (`-ts`) cancels a uniform optimism
    exactly, and it gated flat (49.3 / 50.8). Only a bias that differs by position could still matter (C34, D39).
35a. The playouts never cast a trick that does more than +X/+X (Tethermage's Advantage, Academic Ascent, Charge the Sanctum; in 134 of
    the 200 recorded decks), so the search values attacks and blocks as if nobody had one. Found by a puzzle. **Built, off** (`-rx`):
    +5.2 +- 3.3 points a changed answer at 926 recorded spots, some 0.4 a game, so it is in x68's bundle (ML_NOTES x72).
36. A cheaper attack picker that gives the same answer: attacks are 40-53 % of the rollouts' work. Low: cheaper picks deep in a rollout
    were gated and lost (x53, 48.2 and 49.1), and twice the rollouts is worth only about 0.6 points (33).

## D. Nets and training (each run needs the user's go-ahead)

37. One shared stream of 250,000 games for four nets. The 125,000-game version missed the bar against the client's nets (49.35).
38. Add positions from the client's own games to the *value* nets' training rows: it meets boards the scored bot never makes. (The
    same idea for the move-ranking net was flat twice.)
39. More sparse boards and late turns in training, where the net reads worst.
40. Find what the encoder misreads around Way of the Paradox: the ranking net scores Jace's ability 2.9 to 8.4 below passing only when
    it is in play. The guess in 07.2 is the extra land drop.
41. Keep losing nets, and test "late-game AUC" before each gate: right on 8 of 8 past pairs and 3 of 3 new ones, all near even.

## E. Decks

42. If x63 passes, refit card values on a second, larger set of client games (each side of each matchup once).
43. Colours: the client's edge over the scored bot is not even. Black decks won 42.8 % with the client and 52.2 % with the scored bot;
    blue 55.6 % and 48.4 %. Each field played itself, so this is a lead, not proof. Test: client against scored bot, by colour.
44. Search a few final deck choices by playing them, at the client's level, rather than by the deck score alone. **Built, off**
    (`deck_race`, ML_NOTES x71): the builder's best eight builds play about 770 quick games and the winner is used. **Failed its gate**
    with the scored bot, 49.92 (48.87-50.98): a short tournament ranks near-equal builds no better than the builder's forecast.
45. Rate cards by the client's results: tricks and instants are the cards the two bots use most differently.

## F. Measuring

46. **Bundle the small fixes.** A 1,440-game client gate takes about 30 CPU-hours (7.5 hours on four cores) and reads to +-2 points. Most
    items in group A are worth a fraction of a point. Check each on its recorded positions, then gate the bundle for "no loss".
47. `corpus_regret --versus-scripted` plays out the recorded decisions where the two bots disagree: a first price for a rule in minutes.
    The scored bot plays both sides of the playouts, so it favours lines that bot can carry out. `--a BOT --b BOT` asks two search bots
    instead, one seed each: where a change does nothing they agree exactly, so a narrow change is priced without a match.
48. A puzzle per item in group A that has none, from the positions the findings name. **Done** for seven of them, with
    three more of a menace block, a counterspell and a lone lethal attack (`bot_puzzles --blunders`, version 10, each with a line proven
    to pass). Of the eleven, the client before the 2026-12-23 fixes solved 6.0, the app's now 9.6, with x68's bundle 9.8 (ML_NOTES x72).
49. Record the next corpus with the search's estimates saved, both seats of each matchup, on the fixed engine. **The estimates are saved
    now**: a record holds a `search` line before every searched move, and `scripts/search_estimates.py DIR` prints how far to trust them.
50. Read the user's own games against the client. The app keeps the newest 100 under `<config dir>/crabomination/games`; they show what
    a person exploits, which no bot game does.
51. Optimized gate binaries (`scripts/pgo_gate_build.sh`): about 1.5 times the games for the same time.

## Already tried: don't repeat without a new reason

No margin at all on the older nets (49.65); 12 options at the same budget (-1.0); making the land drop before the search (49.5); the blunt
"hold all instants" rule; averaging both seats' values (`-ts`, flat); answering prompts in rollouts (`-rp`, loses a counterspell puzzle);
the picker's land in place of the search's (x64); more rollouts only on close decisions (49.7 and 51.2 for more time); eight nets
instead of four (49.85); nets trained harder on the rows the ensemble disputes (49.8); training on the search's own values (not
adopted); training on games by the corrected scored bot (`--actor-fra-fixes`, rounds 83 and 87, no gain); retraining the
move-ranking net on FRA games, twice (49.6 and 49.95). Sources are in ML_NOTES.

## Measured for this list (2026-12-23)

`corpus_regret --versus-scripted`: at recorded client decisions where the scored bot would do something else, both moves are played out 64
times with the opponent's hidden cards redealt, the scored bot in both seats. Plus means the scored bot's move wins more, in points of
win chance per decision.

| decision | disagreements played | scored bot's move |
|---|---|---|
| creature before combat | 148 | +0.1 +- 1.5 |
| one of four combat tricks before combat | 103 | +2.3 +- 3.1 |
| which land, a dual against a basic | 95 | -1.3 +- 1.5 |
| which land, basic against basic | 74 | -0.2 +- 0.6 |

Over 566 random decisions the client's move beat its best screened alternative by 2.0 +- 0.9 points, so the client's choices are sound on
average: the gains above are in particular spots, not everywhere. Holding a castable creature costs about 0.4 points a game in all.
