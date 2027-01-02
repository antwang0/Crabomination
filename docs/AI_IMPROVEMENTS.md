# AI improvements: the ranked list

What to fix or try next to make the FRA bots stronger, as of 2026-12-23. "Client" is the pilot the app plays (the menu search);
"scored bot" is the fast rule-and-net bot that trains nets, rates decks and plays the fast gates. "Finding NN" is
`corpora/fra-sealed-2026-12-22/findings/NN-*.md` on `modern_decks`: ten independent reads of the client's 600 recorded games,
which this list ranks and does not repeat. Everything else is from ML_NOTES x63b / x64b and the measurements at the end.

**Order is my judgement of gain for the effort.** A number is given only where one was measured. Nothing here is adopted unless it says so.

## Two sets of fixes for the same mistakes (merged 2026-12-24)

`claude/modern_decks` read the same 600 games and fixed many of the same mistakes. Its set won more, so **the app plays that one**:
`MctsConfig::with_play_fixes` and `with_small_margin` (ladder `-pf-wl-anm5-ar`; FRA 52.05 +- 1.10 for the margin alone, on top of a set
that gated STRONGER; ML_NOTES x63 gate, x64, x67). Since 2026-12-25 with `with_overrule_check` too (`-vf16-vp`, 58.0 +- 1.5; x76); in FRA sealed since
2026-12-27, and in SOS sealed and Cube since 12-28, `with_two_bot_check` has its place (`-vf32-vt4-vh6-vm-vg2-vn16`: x83, x86, x87), and in FRA there
is `with_reply_fixes` on top (`-rw5-rx-cr2-cr3`, x74b). This branch's other versions stay on the ladder, off, and are to be deleted once nothing uses
them. "On since 2026-12-23" below means this branch's version was on until the merge.

| Mistake | In the app (`-pf` name) | This branch's version, off |
|---|---|---|
| A loyalty ability listed once per X (1) | `loyalty` | `-cf` |
| Help for an opposing creature (3, 4) | `gift`, `pump`, `drawback`, `rider` | `-cf` |
| Flash creatures in the own turn (6) | `flash` | `-cf` |
| Wide attack and block lists cut badly (rows 3 and A8) | `slots` | `-ra`, `-cf2` |
| Flat attack and block margin (row 2) | `-anm5-ar` | `-ms`, `-ll` |
| Rollouts aim removal at their own creatures (row 4) | `rollout` | `-rg` |
| A big attacker for a 1/1 with deathtouch (9) | `trade` | off in both `-cr` and `-cr2` |
| Lethal: trample past a planeswalker, toughness damage (10, 11) | `lethal` | `-cr` |
| The cheapest card back from the graveyard (12) | `grave` | `-cr` |
| Surveil bins a land the hand waits for (13) | `surveil` | `-cr` |
| Tokens worth nothing when sacrificed (14), haste (15), a trick's first strike (16) | `tokens`, `haste`, `strike` | `-cr` |
| Auto-tap strands a castable card (17), a spell on an attacker after damage (18) | `autotap`, `late` | `-cr2` (on in FRA, x74b) |
| A pass with a land in hand (25) | `land`; in Modern, where no fix set is on, `mcts_land_first` (since 2026-12-30, not gated) | `-lp` |

Only here, and on in FRA since 2026-12-25 (x74b): four of the six rules of `-cr2` (7, 19, 20 and 30), `-cr3`, `-rw5` and `-rx`. Only here
and off: `-cf3`, `-wp`, `-rk`, `-rt`, `-lh8`. The land picker's "enters tapped unless ..." (x64b) is on in both bots.

**Pods (2026-12-30):** Hard and the Hint search with three or more players too (`MctsConfig::for_pod`), on the material leaf and each cast
played out. At 64 rollouts that is 1.29x its seat's due over the scored bot (x79c, 1,200 pods). None of the search's own fixes above were tried there.

## Do these first

| # | Change | Why | State | Next step |
|---|---|---|---|---|
| 1 | `-wl-hm1` for the client's FRA duels | Four FRA gates read 51.1 / 50.6 / 51.8 / 50.5. It stops the client preferring to die next turn (finding 01.2, 09.3) | **`-wl` on.** `-hm1` was on from 2026-12-23 to the merge | Nothing |
| 2 | Attack and block margin relative to the position, not a flat 0.10 | Four findings blame it (03.2, 04.1, 04.2, 09.1). When a position is worth 0.05-0.20, no attack or block can beat the rule's by 0.10 | **On since 2026-12-23** (`-ms`): the margin shrinks with the position, `0.10 * 2 * sqrt(q (1 - q))`, and is dropped for a winning pick or a lost rule pick. Lost playouts also tell a late loss from an early one (`-ll`) | Nothing. Passed x66b in one bundle (50.97 +- 1.98, no loss) |
| 3 | Keep two of the eight attack options for "everyone attacks" and "the best attack on a planeswalker" | With five or more attackers most options are nobody or one creature. 4 of 20 re-asked with 64 options changed to a clearly better attack (09.2) | **On since 2026-12-23** (`-ra`) | Nothing. Passed x66b in one bundle (50.97 +- 1.98, no loss) |
| 4 | The bot that plays the search's rollouts must not aim removal at its own creatures | Holding removal with no enemy target, the client kept a castable card on 11 of 32 turns, against 0 of 57 when there was a target (01.1) | **On since 2026-12-23** (`-rg`) | Nothing. Passed x66b in one bundle (50.97 +- 1.98, no loss) |
| 5 | Clean the search's move list (group A) | Junk copies take the eight places searched. 85 of 86 Garruk activations were the +2, and in 7 of 14 re-asked another move read 0.06+ better (07.1) | **On since 2026-12-23** (`-cf`, `-do`; A7 and A8 are in the second round) | Nothing. Passed x66b in one bundle (50.97 +- 1.98, no loss) |
| 6 | ~~Play the one-ply search against the client~~ | The one-ply pilot won 72 % on a five-list field where the evidence-scored bot won 59 % (`FRA_SEARCH.md`). The two searches had never been compared | **Failed 2026-12-31** (x70b): 74.5 % and, with `--reserve-main`, 74.75 % against the client's 81.25 % on the same field, -6.75 +- 4.23 and -6.5 +- 4.4, for a 29th of its CPU | None: dropped by its rule |
| 7 | ~~Finish the deck-value gate x63b~~ | Deck values fitted to the client's own games. The current ones come from the scored bot's games | **Failed 2026-12-24**: 47.25 % (44.9 to 49.6) over 600 pools, against a forecast of +2.9 points. The current values stay | None |
| 8 | Let a better bot play the search's rollouts (`-rh`) | They are played by a bot that picks its spells at random. The scored bot there was never gated with today's search and FRA nets | Built, off; 2.8 times the CPU | Registered as an x69b screen at equal rollouts: 52.0 or it is dropped |

## A. Bugs and wrong rules (small, no debate about whether they are wrong)

**On for the client's FRA duels from 2026-12-23 to the merge, at the user's word; gate x66b read 50.97 +- 1.98, no loss** (ML_NOTES x65b): 1-6 for the search (`-cf`, `-do`), 10-16 for the rules both bots use
(`-cr`). Asked again at 90 of the recorded places, the client changes 66 answers (11 when the
unchanged client is simply asked twice). 9 is built and stays off: it lost a little
alone, and the set failed its first gate with it.

**The second round, built 2026-12-23, off** (ML_NOTES x67b): 7 and 17-20 as rules both bots use, with 30 (`-cr2`), and 8 for the
search (`-cf2`). From group B: 24 (`-pm3`), 25 (`-lp`) and 26 (`-wp`). The six rules together **passed** their gate on the scored bot
(x67b: FRA 50.30 +- 0.24, cube 50.88, SOS 50.55). The client has yet to play them: x68b was registered on the bot before the merge
and never played. **x74b** took its place, on the app's bot of 12-24: `-rw5`, `-rx`, `-cr2` and `-cr3`.
Priced on that bot, `-rx` and `-rw5` are worth about +0.7 a game each, `-cr3` +0.1, and `-cr2` changes 1 answer in 8,000.
**x74b passed (FRA 51.11 +- 1.80 over 1,440 games, no loss), and the four are on for FRA duels in the client and the lobby since
2026-12-25, at the user's word** (`MctsConfig::with_reply_fixes`). They take about 1.25x the bot's time.

**The third round, built 2026-12-23, off** (ML_NOTES x69b): from group B, 27 (`-rw5`) and 28 (`-rk-rt`: playouts that hold cards for the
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
20. The land picker compares this turn and next turn together. Today it takes any land that casts something now; x64b played out its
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
    a game (ML_NOTES x69b). **On in FRA since 2026-12-25** (x74b).
28. Search what to hold up: compare "cast now" with "keep the mana" through the opponent's turn. One-ply's `--reserve-main` does this
    for one instant at a time; it won one game more in 400 (x70b), which
    says nothing either way. **Built, off** another way (`-rk-rt`): the playouts hold such cards themselves.
    **Failed 2027-01-02, stays off:** 49.23 +- 1.94 over 1,440 games against the app's pilot (x69b).
29. Merge creatures into one option only if the pending spell doesn't touch them (seen in `fra_a_body_and_the_trick`). Moot with `-do`:
    no spell of the client's own is pending when it declares.
30. Mulligans: never bottom a spell with five lands (6 of 16). The wider rule failed at 49.2. 02.4

## C. A stronger search

31. Rollouts by the scored bot instead of the random one (`-rh`). Never gated with today's menu search and FRA nets. It costs more per
    rollout, so compare at equal time and at equal rollouts.
32. A middle way: the random rollout bot with the attack, block and aim guards only. **Built, off** (`-rk`): it casts its best-ranked card
    instead of a random one. With `-rt` a move costs a third more, so an even result is a loss. **Failed with 28,
    2027-01-02** (49.23 +- 1.94, x69b). `-rk` was not played alone.
33. More rollouts, simply because there is time: moves take 0.07 s at the median. Expect little. 256 beat 64 by about 2.4 points, but
    512 beat 256 by only 0.6 (within noise).
34. Longer rollouts late in the game: 14 turns fixed a hold that 3 turns got wrong (01.3), and late games are cheap to finish. **Built,
    off** (`-lh8`, from turn 14): three times the cost over a game. Waits for its games (x69b).
35. Correct the net's optimism inside the search. At the client's decisions it reads about 7 points high, and 64 full playouts
    predicted the result better (Brier 0.161 against 0.188). Low: averaging both seats' reads (`-ts`) cancels a uniform optimism
    exactly, and it gated flat (49.3 / 50.8). Only a bias that differs by position could still matter (C34, D39).
35a. The playouts never cast a trick that does more than +X/+X (Tethermage's Advantage, Academic Ascent, Charge the Sanctum; in 134 of
    the 200 recorded decks), so the search values attacks and blocks as if nobody had one. Found by a puzzle. **Built, off** (`-rx`):
    +5.2 +- 3.3 points a changed answer at 926 recorded spots, some 0.4 a game (ML_NOTES x72b). **On in FRA
    since 2026-12-25** (x74b).
36. A cheaper attack picker that gives the same answer: attacks are 40-53 % of the rollouts' work. Low: cheaper picks deep in a rollout
    were gated and lost (x53, 48.2 and 49.1), and twice the rollouts is worth only about 0.6 points (33).
36a. A cheaper double-check (`-vf16-vp`): on the moves where it runs it is most of the time, and most of that is its simulated
    attacks and blocks read by all four nets. The free half is done (2026-12-30, PERF `(-395)`: 36 % less CPU, same moves). **The other
    half failed 2026-12-31** (ML_NOTES x88b): reading those simulations by material and stopping its worlds early (`-vq-v0`) won only
    46.5 +- 2.7 % for 8 % less CPU a move. Off. Sealed and Cube have a wider check by now (x86, x87), which costs more: a cheaper one of
    *that* is the open question, and its net players' half must stay (x87).

## D. Nets and training (each run needs the user's go-ahead)

37. One shared stream of 250,000 games for four nets. The 125,000-game version missed the bar against the client's nets (49.35).
38. Add positions from the client's own games to the *value* nets' training rows: it meets boards the scored bot never makes. (The
    same idea for the move-ranking net was flat twice.)
39. More sparse boards and late turns in training, where the net reads worst.
40. Find what the encoder misreads around Way of the Paradox: the ranking net scores Jace's ability 2.9 to 8.4 below passing only when
    it is in play. The guess in 07.2 is the extra land drop.
41. Keep losing nets, and test "late-game AUC" before each gate: right on 8 of 8 past pairs and 3 of 3 new ones, all near even.

## E. Decks

42. ~~If x63b passes, refit card values on a second, larger set of client games (each side of each matchup once).~~ It failed (row 7).
    Values fitted to games on 200 decks don't say what to change in a deck.
43. Colours: the client's edge over the scored bot is not even. Black decks won 42.8 % with the client and 52.2 % with the scored bot;
    blue 55.6 % and 48.4 %. Each field played itself, so this is a lead, not proof. Test: client against scored bot, by colour.
44. Search a few final deck choices by playing them, at the client's level, rather than by the deck score alone. **Built, off**
    (`deck_race`, ML_NOTES x71b): the builder's best eight builds play about 770 quick games and the winner is used. **Failed its gate**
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
    to pass). Of the eleven, the client before the 2026-12-23 fixes solved 6.0, the app's now 9.6, with x68b's bundle 9.8 (ML_NOTES x72b).
49. Record the next corpus with the search's estimates saved, both seats of each matchup, on the fixed engine. **The estimates are saved
    now**: a record holds a `search` line before every searched move, and `scripts/search_estimates.py DIR` prints how far to trust them.
50. Read the user's own games against the client. The app keeps the newest 100 under `<config dir>/crabomination/games`; they show what
    a person exploits, which no bot game does.
51. Optimized gate binaries (`scripts/pgo_gate_build.sh`): about 1.5 times the games for the same time.

## Already tried: don't repeat without a new reason

No margin at all on the older nets (49.65); 12 options at the same budget (-1.0); making the land drop before the search (49.5); the blunt
"hold all instants" rule; averaging both seats' values (`-ts`, flat); answering prompts in rollouts (`-rp`, loses a counterspell puzzle);
the picker's land in place of the search's (x64b); more rollouts only on close decisions (49.7 and 51.2 for more time); eight nets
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

## From reading 20 games by hand (2026-12-24)

Twenty of the client's games read turn by turn: 6 of the 2026-12-22 corpus and 14 new ones by the bot now on `modern_decks`
(`-pf-wl-anm5-ar`), recorded with the search's estimates. Every play that looked wrong was then looked for in all 600 recorded games and
the new ones, and **played out**: 150-400 games from the position for the play and for the alternative, `modern_decks`' scored bot in both
seats (the 32 landcycles with `corpus_regret`). Plus means the alternative wins more, in points of win chance each time.

**Most plays that look wrong are not.** One habit clearly costs games, and it is rare.

| # | Habit | The alternative, played out | How often | Verdict |
|---|---|---|---|---|
| 52 | Landcycles a card it could cast now or next turn (half of them Vinelasher Adept with five lands or more) | **+10 +- 6** (32) | 32 in 600 games; 3 in 15 new ones | **On since 2026-12-24** (`play_fixes::KEEP_CYCLER`, in `-pf`): no landcycle on the search's list when the lands pay for the card, now or with the land in hand, unless a colour is missing. **Passed x73b as no loss** (50.4 +- 1.6 % over 719 games). Worth about 0.3 points a game to the old client, +0.2 +- 0.4 to today's (965 spots asked again). The three in the new games cost nothing (0, 0, -7.7) |
| 53 | Surveillance Phantasm's "it can attack" ability used after combat, or not at all | +2.2 +- 1.9 (14) | 15 turns in 600 games | Cheap to add (offer it only before attackers), too rare to notice |
| - | Ends the turn with Seed Suture (+1/+1 counter, 1 life, one mana, on a prepared creature) uncast and the mana unused | +0.2 +- 1.9 (38) | 124 turns in 600 games | No fix. ⚠ Read +2.9 +- 1.9 while the best of its targets was picked by the same playouts that priced it; the target was then fixed first |
| - | Leaves the other prepared spells uncast (Peer Review, Vicious Verse, Omit Variables, Enroot, Soul Tether) | +1.1 +- 1.9 (41) | 149 turns in 600 games | No fix |
| - | Attacks with more creatures where a smaller attack read better (the margin keeps the rule's attack) | -0.7 +- 9.0 (9) | 38 of 153 new attacks | No fix: single cases run from -21 to +23 |
| - | Stays home on a winning board | -7.0 +- 6.2 (9) | 6 of 63 such turns | Staying home was right |
| - | Attacks alone into a free block (mostly Blessed Ghoul) | -4.5 +- 3.9 (17) | 64 in 600 games | The attack was right |
| - | Casts something else with Infinite Coursework in hand and a 4-power creature opposite | -1.0 +- 4.0 (18) | 20 of 58 turns | No fix |
| - | Decks with 16 or fewer lands and landcyclers together | a land for the worst spell: -0.9 +- 2.1 (11 decks, 400 games a list) | 30 of 200 decks; they won 38 % | More lands don't mend them |

**Seen, not priced:** the opponent the search imagines blocks just enough to live at 1 life and never puts two chump blockers before a
trampler, so an attack can read far too well (one read 1.00, then 0.54 after the real blocks). On average the estimates hold (+0.1 +- 0.9
from the main phase to the attack, 85 attacks), so this is rare. No bot pumps a creature to win a fight outside its own attack (about 8
chances in 600 games).

**Checked and fine:** Surveil's keeps and bins (2,775), enters-the-battlefield targets (66 played out, -0.01), Memory Trap's targets, free
blocks declined (91 of 11,946), Jace left unused, landcycling a card that is out of reach (122 played out, the alternatives -2.0 +- 1.9).

## From reading 24 more games by hand (2026-12-25)

All 24 were played by the app's pilot of 2026-12-24 on both seats, with the search's estimates, and read turn by turn (three long ones
without their last turns). Each habit that looked wrong was counted in the 600 games of 2026-12-22 as well and **played out** from the
position (100-120 games a move, the scored bot with `-pf` in both seats). Plus means the alternative wins more, in points. A tenth to a
third of the old positions no longer replay under today's rules and are left out.

**No large leak.** Only one habit costs anything, and today's bot has half given it up.

| # | Habit | The alternative, played out | How often | Verdict |
|---|---|---|---|---|
| 54 | Ends its turn with a castable creature in hand (not Blessed Ghoul, no flash) | casting it: **+4.0 +- 2.5** where the game is open (88), +0.1 +- 0.4 where it is decided (154) | 457 of 12,742 turns; a third of them in open games; 7 open ones in the 24 new games | **Small.** Asked again at the 88, today's bot plays something at 43; at the 45 where it still passes, casting reads +2.2 +- 3.4. The passes seen were near ties (0.51 to 0.50, 0.97 to 0.96), so the cheap try is: within 0.02, the second main phase casts the creature. Worth about half a point a game |
| - | Spends good removal (Extended Absence, Infinite Coursework, Your Fate Ends Here ...) on a creature of 3/3 or less with nothing better there | passing: **-3.5 +- 2.1** (144); another spell first: -3.7 +- 6.0 (23) | 161 casts in 600 games | The cast was right. It was the strongest impression from reading, and it is wrong |
| - | The same spells on a real threat, for scale | passing: -4.4 +- 4.3 (76) | | |
| - | Removal on a Jace token | passing: +1.0 +- 4.4 (21) | 0.04 a game | Even. The one that looked worst (-10) was one case |
| - | One creature attacks alone into a blocker that kills it for nothing (not Blessed Ghoul) | staying home: -1.5 +- 3.2 (48); with no trick possible +1.6 +- 4.8 (14) | 114 in 624 games | Even |
| - | No Admittance at the opponent's face | passing: +4.4 +- 6.1 (14) | 14 in 624 games | Unclear and rare: two cases make up the sum |
| - | Tam's Resistance without its free +1/+1 counter, an own creature there | not priced | 7 of 217 casts | Too rare |
| - | No play for the colours of its lands | - | 8 of 1,242 seats had three such turns, and lost | Too rare; a land split can't save much |

**Seen again:** the two seats' own estimates add up to 1.14 on neighbouring turns (258 pairs), so each reads some 7 points high, the
number in row 35. Holds in positions that are lost either way (a removal spell kept while facing lethal damage: 0 of 100 for every move)
look careless and cost nothing.

**What it says about where to look.** Two readings (44 games, 14 habits priced) found one rare habit worth fixing (row 52) and one small
one (54), and x80 found no kind of decision that leaks. More hand-written rules won't add much. A better check of the search's own pick
does: `-vf16-vp` (x76) won 58.0 +- 1.5 of its games against the client's pilot over FRA, SOS and Cube, and a wider one (x83) 52.5 +- 1.5
against that in FRA. Averaging it with a second look by the net's players (x86) won 54.7 +- 1.4 against x83's. x83's check gained too little to
prove in SOS (51.0 +- 1.2) and Cube (51.2 +- 1.2). x86's check won 56.2 +- 1.4 and 53.0 +- 1.2 there (x87).
Modern and the college decks keep `-vf16-vp`, not measured.

## Found while x69b was playing (2027-01-02)

| # | Habit | How often | State |
|---|---|---|---|
| 55 | **The search equips a creature with what it already wears.** `decision_menu.rs` offers every artifact to every own creature, the wearer included; the scored bot's own picker (`pick_equip`) skips it. CR 701.3b: nothing happens, the mana is gone. When the equip is free the search can pick it forever: Warrior's Blades ({3}, {1} less per +1/+1 counter) on a creature with three counters took one turn to 38,000 moves and counting (x69b, seed 7402 deck 5, pair 1). The looping seat was the app's own pilot, winning 25 life to 3 | 9 of 44 equips in the 600 games of 2026-12-22 were such a repeat with nothing in between (4 games); one endless game in x69b's 1,440 | **Fixed 2027-01-02, on for every searched duel in the client and the lobby** (FRA first, the other formats the same day; the user's calls; a bug fix, no match played): `play_fixes::REPEATS`, ladder `-nr`, `MctsConfig::with_repeat_guard`. No equip onto the wearer or while one waits on the stack, at most six a turn (no turn of 1,200 recorded FRA games had more than four), and the Commander seats' limits of 40 casts and 40 activations. Deck 5 of seed 7402 replayed with the guard on one side only (10 games): that side equipped 12 times and never the same wearer twice; the side without it repeated 678 of its 686 equips and hung game 9 until the cut at 2,500 moves. Outside FRA a card can want the repeat (valiant, Nadu, Cephalid Illusionist): while a printed trigger of ours would hear it, it stays on the list, within the six. The cube has a free equip of its own, Lightning Greaves. Where no policy net lists the moves (the client's Modern, pods) the search picks among the rule bot's, which never had the wearer; there it only caps, and pods have their own caps |
