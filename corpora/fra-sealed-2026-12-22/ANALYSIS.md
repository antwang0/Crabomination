# Brief: find play mistakes in these 600 games

You are one of several people or agents reading `corpora/fra-sealed-2026-12-22/` (read its `README.md` first). **Goal: places
where the client's bot plays badly, or the engine gets a rule wrong, each one concrete enough to fix and proven from a game.**
Not strategy essays, and not which deck or card is strongest: six games a deck can't show that.

## Setup

No build is needed to read the games. Python 3.12 or newer, from the repo root:

    python3 scripts/corpus.py census                        # every card: games, win %, casts, activations, turns left unused
    python3 scripts/corpus.py scan unspent -n 40            # also: scan land, scan upset
    python3 scripts/corpus.py acts "Predictive Preparations"
    python3 scripts/corpus.py idle "Tomik, Orzhov Lawmage"
    python3 scripts/corpus.py show g0012 345 -w 30          # read around a place

`from corpus import games` gives the parsed games for your own scripts. A place is written `g0012:345` (the log's line). `show`
prints `@N` beside each action, for stepping into the real position:

    cargo build --bin bot_ladder                            # a debug build; several minutes, once
    R=target/corpus/fra-sealed-2026-12-22/records
    target/debug/bot_ladder --replay $R                     # first: which records still replay on this checkout
    target/debug/bot_ladder --replay $R/g0012.jsonl --at N  # the board before action N; --ask PROFILE as in the README

The log's board lines leave out noncreature permanents and graveyards; `--at N` shows them.

**Who decides what.** The bot *searches* its own main-phase plays, its attacks and its blocks (`crabomination/src/server/mcts.rs`,
the nets' value of the board three turns on). *Fixed rules* (`crabomination/src/server/bot.rs`) decide the rest: mulligans, plays
at instant speed and on the opponent's turn, and every question a card asks (targets, modes, discards, sacrifices, scry). Say
which one made the mistake; the fix is different. The bot guesses the hidden cards, so judge a play by what its seat could see.

## Topics: take one each

| # | Topic | Start with |
|---|---|---|
| 1 | **Unused mana.** Turns ended with a castable card and no reason to hold it | `scan unspent` (1,342 of 12,345 turns); Surgical Precision, Academic Ascent, Tethermage's Advantage |
| 2 | **Lands and mulligans.** Land held but not played, wrong colour played or tapped, bad keeps | `scan land` (216 turns); the `SubmitDecision(Keep)` lines |
| 3 | **Attacks.** Losing attacks, missed lethal, good attacks not made, no defence left behind | `DeclareAttackers` with the next `DeclareBlockers` |
| 4 | **Blocks.** Not blocking at lethal, chump blocks when safe, bad trades and double blocks | `DeclareBlockers` |
| 5 | **Removal and other targets.** Spent on the wrong thing, or on something already dying | casts with a `target` |
| 6 | **Instant speed.** Tricks, counters, flash, plays on the opponent's turn: badly timed or never made | non-active seat's casts; Refute Destiny, Memory Trap |
| 7 | **Planeswalkers and activated abilities.** Never used when useful, used for nothing, wrong ability | `census`, `idle` |
| 8 | **Card questions.** Discards, sacrifices, scry, modes, X, "may" | `SubmitDecision` lines |
| 9 | **Thrown leads.** Games lost from far ahead: what turned them? | `scan upset -n 40` |
| 10 | **Rules.** The engine doing something the card's text doesn't say | card text in the doc comments, `grep -rn '"Card Name"' crabomination_catalog/src/sets/` |

For topics 1 to 8, count first, then read: a scan gives chances, and most of them will turn out to be right plays. For every
topic, read at least 10 games from start to end.

## What counts as a finding

1. **Count chances against misses.** "Missed in 31 of 40 turns where it was possible", not "sometimes".
2. **Read 3 to 5 examples closely** and say why the play was wrong with what that seat knew, and what was better.
3. **Try to knock it down.** Was it held for a reason? Tapped mana? Summoning sick? Illegal target? Already winning? If you can
   build, look at the real position with `--at`. Report what you ruled out.
4. **A result is not proof.** Losing the game doesn't make a play wrong.

Known already, so skip unless you see something clearly worse: Tomik, Orzhov Lawmage rarely activated; Liliana the Repentant's
exhaust ability rarely used; the bot spending a counterspell or removal early instead of saving it for a bigger threat; Archive
Arbiter's life-or-destroy choice at high life; Fblthp's extra X; a cast that leaves an optional second target empty being misjudged by the
search (being fixed now); the deck builder favouring white. `ML_NOTES.md` and `TODO.md` record what was tried; search them for
the card or idea before proposing a fix.

## Report

One file per topic, so nobody's work collides: `corpora/fra-sealed-2026-12-22/findings/NN-topic.md`. Under about 700 words,
strongest finding first. For each:

- **What goes wrong**, in a sentence
- **How often:** chances and misses, or games affected of 600
- **Places:** 3 to 5, as `g0012:345 @N`
- **Better play**, and why the seat could have known
- **Searched or rule?** The likely cause as `file:function` if you found it, and a suggested fix
- **Confidence:** checked in the real position, read from the log only, or a guess

End with what you checked and found clean, and how many games you read in full.

**Change nothing else.** Don't edit the bot, the engine or the corpus, and don't start gates or training: fixes are made and
measured in one place, one at a time, so that each can be told apart.
