# Crabomination — TODO

Improvement opportunities for the engine, client, and tooling, grouped by area
and roughly ordered by impact within each group.

This file is the working handoff; the archives are reference. Each carries an
index table at the top (triaged at the sixty-seventh pass — don't re-take that).

- `ENGINE_BACKLOG.md` — engine backlog and audits, ordered bugs / mechanics &
  primitives / rules coverage / tooling. Its last block, "The 2026-09-12/13
  handoff detail, moved verbatim from TODO's NEXT", holds the printed-body skip
  taxonomy, the `cap` bucket's four shapes, the sweep-table discipline, the
  closed-with-a-reason leads, the `EventKind` fan-out census, the modal census,
  the collision log and the seed discipline. Findings go there, not into NEXT.
- `docs/CARD_BACKLOG.md` — per-set card residuals, titled by subject, open first.
- `docs/CLIENT_BACKLOG.md` — the Bevy GUI backlog. The client builds here after four
  apt packages; that file's header has the command and the disk caveat.
- `PERF.md` — how to measure, the standing rules, baseline, log, profile of
  record, candidates. The old `PERF_ARCHIVE.md` (removed 2026-12-16; `git log
  --diff-filter=D -1 -- PERF_ARCHIVE.md`, read it at that commit's parent) held, verbatim, the Log from `(-249)`
  down, the Baseline's closing states from `(-185)` down, and the candidates
  from `(-192)` down (incl. the `(-90)`/`(-92)` maps and `(-174)`'s open half).

## NEXT — the handoff. Rewritten each run; <= 15 lines. Every number lives in PERF.

1. **FIRST:** `git fetch origin claude/modern_decks && git checkout -B claude/modern_decks origin/claude/modern_decks`. Rebase, never force; code before tracker prose; fetch before you start and before every push (concurrent ML / Commander sessions land engine commits mid-run). Gotchas in CLAUDE.md, measurement in PERF's "How to measure" + "Standing rules", the 2026-09-12/13 detail in ENGINE_BACKLOG's "moved verbatim" block.
2. **Gates at the closing tip `cf9a3ad1`:** suite 20,327 / 0 / 6 (`CRAB_ANSWER_LOG=strict`); clippy 0; `--bench` 195,806 / 27.49 / 611.9 / 0 stalls, byte-identical, `determinism ok`, `thread_determinism ok (3 vs 1)`; `audit_panics` 0 bare; every mirror ratchet at its floor (`seat_walks` 0, `retarget` 0, `each_player` 1-allowlisted, `target_opponent` 1 known, invented-* 0, `loop_splice` 13/13/0/0); both 614 gates clean; CR_COVERAGE 146/146. Pod smoke seeds 9103-9108 × 2..8 seats × 2,000 games: all decided, 0 panics; mean turns/game is linear in seats at ~12.2 turns a seat above two — a run that bends that curve is changing the format, not a card. **FRONTIER 9109.** ⚠ `--bench` plays `--decks fixed` only, so a byte-identical `--bench` says nothing about cards in other pools — when a change touches cards, run the pools that hold them (cube / sos / sealed). ⚠ The suite count moves ~200 with the box (the client's tests build only when its apt deps are present). Later session `011z4qQX` gates (suite 22,875 / 0 / 7, `--bench` 200,190 byte-identical, pods decided): ENGINE_BACKLOG under that id.
3. 🔎 **The method: rank a clone by whether its owner needs to own it**, not by the line the allocation census names — walk up from the census row to the field type that asked for the copy (`(-364)`). PERF candidate (R) is this census; start there.
4. 📐 **The three shapes, in the order they paid:** ① a clone in a loop whose trip count is "1 + something nobody has" → `std::iter::repeat_n` (`(-361)`); ② a table materialized before anyone asked → ask first, and an empty table is the cleared table (`(-362)`); ③ a `Box<T>` in a cloned type with immutable T → `Arc<T>` (`(-364)`; `cargo check --workspace --all-targets` catches the misses).
5. ✅ **PERF candidate (S) is TAKEN as `(-377)`** (-0.468 / -0.316 / -0.411 %): a census put the free list's hit rate at ~100 % and found the `DerefMut` unshare is the same two allocations at 2.3x `push`'s count. `CowBox<T: CowRelease>` parks a handle only when its `Drop` finds it unique; `cow_pool!(T, cap)` gives `CardInstance` / `StackItem` / `ContinuousEffect` a per-type thread-local list. ⚠ A new `CowBox` payload needs `impl CowRelease for X {}` (or `cow_pool!` for a `Vec` element).
6. 💡 **Shape ③'s stock:** `Box<SelectionRequirement>` / `Box<Selector>` / `Box<Value>` TAKEN as `(-378)` (one write site; the rest was a `cargo check --message-format=json` rewrite). Left: `Box<Effect>` (3,354 `Box::clone`s on `cube` at `(-364)`). ⚠ It is not `(-364)`'s safety case — nested effects are rewritten (X substitution, modes), so it needs `Arc::make_mut` and the write sites found before the read win is priced.
7. ⚠ **`(-363)`: an exact allocation prediction is not a prediction of the row.** `players` as `SmallVec<[Player; 2]>` removed exactly the promised allocations and lost, because a `SmallVec` read is a branch where a `Vec` read is a load. `Box`→`Arc` is one pointer hop and fine; inlining a table the engine indexes is not.
8. 📐 **The pool trilogy (`(-367)` won, `(-368)` / `(-369)` lost):** what matters is allocations recovered per call and frames the guard crosses — a `Drop` guard costs drop-flag bookkeeping at every frame it is returned through. An allocation's price is a range (PERF has it); size a lead by the bytes it copies, not only the count. A fresh container is a fresh box: re-take the base and read what it says.
9. ⚠ **An `Arc` swap needs the atomic check, and it passed** (`bench_ab.py`, noise): `simulate_match_pairs_piloted` takes `&[CardFactory]`, so each thread builds its own `CardDefinition`s and no `Arc<TokenDefinition>` is shared across threads. Check the sharing before worrying about the refcount.
10. **Perf queue:** taken `(-362)`, `(-364)`..`(-367)`, `(-370)`, `(-377)`..`(-379)`; refuted `(-363)`, `(-369)`, `(-380)` (`affected_from_requirement`'s `types` inline: exact allocation count, `fixed` +0.055 % on the read branch). Declined, no build spent: the auto-tap `events` buffer (15 of 21 consumers move it into their own accumulator) and `PrintedList::push` as (T). Taken 2026-12-23: `(-392)` (`affected_from_requirement` in one walk, `cube` -0.49 %) and `(-393)` (`cp_pool::alloc_parked` in place). Open: `Box<Effect>`; also (H) (price the clone side first), (N), (P).
11. ⚠ **`fixed` is the control for a three-pool split** (`(-361)`): a row whose pools split (trigger-heavy pools move, `fixed` doesn't) is a workload row; one that moves all three together is a codegen row.
12. **The Ir profile is flat — do not re-derive it** (largest line 0.97 %). ⚠ The allocation and clone tables are not flat. ⚠ `Battlefield`'s lane word is full (the strip lane took shift 62, `(-375)`); a new lane needs a second word — `const` assertion in `zone.rs`.
13. ⚠ **Traps, all live.** `cargo build --profile profiling-fast -p crabomination --bin bot_ladder --no-default-features` — both flags load-bearing; `nm <bin> | grep -cE " (T|t) (_)?mi_"` = 0 before filing a number. Don't edit the tree while a measurement binary builds. Never overlap two sweep blocks on four cores. Disk fills mid-run and fails a build as a compile error — clear `target/debug/incremental` before the release build. Rebuild an A/B's base after every rebase. Box timings: PERF.
14. **Build times are closed as a lever** (PERF's three build-time sections). While iterating: `cargo check -p crabomination --no-default-features`, the affected test binary only, full suite at the end.
15. **Cards & rules, leftover only:** `audit_dropped_may` 199; `audit_keyword_drift`'s last rows (bestow / flashback / kicker) each need a primitive; card skips `nocolors` 950 / `noback` 60 / `nosubtypes` 43 / `nokeywords` 29; `audit_incomplete` 858 documented approximations; `audit_panics` 0 bare. ⚠ 605 `definition.is_*()` reads remain and that is not a grep to run to the end.

## NEXT — Commander. The other 3-hour handoff; <= 15 lines. Rewritten each Commander run.

1. ⚠ **Several sessions share this branch:** fetch before you start and before every push; merge/rebase, never force; `cargo check -p crabomination_catalog` after each. Seat numbers race: after a conflicted rebase, checkout `--ours` of `pod/decks.rs` + `pod/mod.rs`, re-run `scripts/seat_decks.py`, run `cr_903_5a_target_decks_are_legal_commander_decks`. `scripts/gen_factory_lists.py` rewrites all of `all_factories.rs` — append by hand; never `cargo fmt -p crabomination_catalog`. **Claim a band / residual / seed range in ENGINE_BACKLOG (and push the claim) before writing it.**
2. ⚠ **One build at a time; `CARGO_INCREMENTAL=0`; never edit `.rs` while a build compiles** (editing while nextest *runs* is fine). `CRAB_ANSWER_LOG=strict` on every test command. Full suite, in two builds (⚠ `--workspace` in one compiles the engine and its unit-test harness side by side: out of memory, 2026-12-24): `-p crabomination_tests`, then `CARGO_BUILD_JOBS=1 … --workspace --exclude crabomination_client --exclude crabomination_tests`, with `--no-fail-fast -E 'not test(/cr_903_5a_.*precon_seats_play_pod_games/)'` (the test is now `cr_903_5a_a_sample_of_the_official_precon_seats_play_pod_games`; ~25 min run + ~8 min build, 30,495 tests). Card changes: `--bench --decks fixed|cube|sos|sealed --games 200 --seed 30710`. Fresh container: nextest + mold (CLAUDE.md); cold `crabomination_tests --all-targets` clippy 80 min, release `bot_ladder` 14 min. 💡 `scripts/fast.sh clippy --workspace --lib --bins`, then `--tests` (its own `CARGO_TARGET_DIR`) is ~5 min each cold: nightly lints a little more, so read it for your own files. ⚠ **Prove a new test fails on the old encoding** — three of the sixtieth's "fixes" were already right (Trap Runner, Undercity Scavenger, Fresh Meat's first test passed both ways).
3κ. **Two-hundred-thirty-fifth (`01WRuXc3q8`): locks nobody gets round, taxes on free casts, grants under a later strip, 34 un-set cards** — ENGINE_BACKLOG has the list; tests `core_rules::table_locks`, `recent_b::playtest_{h,i}`. **⚠ A card lifted off a library enters through `place_from_library`; a new "can't enter" goes in `battlefield_entry_from_zone_blocked`. ⚠ An effect that makes a player sacrifice or discard asks `can_be_sacrificed` / `shielded_from_discard`, and a "down to N" loop breaks when the discard is refused. ⚠ A free cast goes through `cast_card_aimed`, which bills its taxes; a caller that has billed them says so (`cast_card_aimed_billed`). ⚠ What an attachment gives its host is `host_bonus`, not `live_bonus`; a new grant carries its source's timestamp (`grant_stripped`). ⚠ A permanent that enters attached is `enter_attached`, so "becomes attached" is heard.** After a new effect arm: `meta_sweep` `caged nosac noland nosearch taxed` (half a minute each on a binary built at `CARGO_PROFILE_DEV_OPT_LEVEL=1`).
3ι. **Two-hundred-thirty-fourth (`01WRuXc6Hz`): the Unknown Event cards, readers of the printed type line, the command zone's statics** — ENGINE_BACKLOG has the list; tests `core_rules::current_types`, `recent_b::unknown_event`. **⚠ A supertype is `has_supertype_now` / `is_legendary_here`. ⚠ A static that works "from the command zone" sets `statics_in_command_zone`, and a walk of `command` for statics asks `command_zone_statics_active()`. ⚠ "Target card from a graveyard" is `R::Any.from_any_graveyard()`; a bare `R::Any` takes a permanent. ⚠ `OverTriggerBatch` under combat damage is the outermost effect. ⚠ Read ENGINE_BACKLOG's claims for the *set*, not only the file: two runs wrote 41 of the same cards.** Next: what is left of `unk` reads a team, the room or a sleeve, or needs a rule of its own (commander enchantments: six cards; {Z}: four).
3θ. **Two-hundred-thirty-third (`01WRuXc3fY`): whose side a headless seat aims at, a characteristic given by a static, INCOMPLETE_CARDS' last rows, 79 un-set cards** — ENGINE_BACKLOG has the list; tests `core_rules::last_rows`, `recent_b::playtest_{f,g}`. **⚠ `meta_sweep aimed` (25 seconds) after any new targeted effect: a body that hurts "target player" is on `player_slot_is_hostile`, a gift on `prefers_friendly_target`. ⚠ `R::HasCardType(t)` reads the layers like the named leaf; a new characteristic a set can be filtered by needs its leaf bit, its `Gates` field and its line in the re-run's `settled`. ⚠ An "as long as" over a pump or a keyword is asked in phase two (`Gated`). ⚠ "This combat" is `combat_blocks`, "this turn" the turn's log.** 💡 Compile in a mirror of the tree (copy the changed files, build there): sources can be edited while it builds. Next: the rows left in INCOMPLETE_CARDS, the un-set cards not in yet (CARD_BACKLOG's playtest section).
3η. **Two-hundred-thirty-first (`01WRuXc3u8`): INCOMPLETE_CARDS' last ten lists, and the class behind each row** — ENGINE_BACKLOG has the list; tests `core_rules::listed_corners`. **⚠ One door each: "search graveyard, hand and library for that name" is `Effect::ExileNamesakes`; an edict on several seats goes through `seats_sacrifice`; "your next untap step" sets `untap_skip_seat`; a creature tapped for its power is `Effect::WithTappedPower`; "when you do" is `Effect::ReflexiveTrigger`. ⚠ A frozen card's comment may say a clause is missing: look in `commander_texts.rs` first.** What is left of those lists is one ruling a card, most needing a primitive of its own. Next: `meta_sweep`'s `swamped` / `arted` / `sworn` to the end.
3ζ. **Two-hundred-thirty-second (`01WRuXc4Jq`): "you may search", INCOMPLETE_CARDS' open rows, 62 software and playtest cards** — ENGINE_BACKLOG has the list; tests `recent_b::{cmdr_dec25_g,playtest_d,playtest_e}`. **⚠ A printed "you may search your library" is `shortcut::may_search(..)`: under Leonin Arbiter / Stranglehold a bare `Search` shuffles, a "may" doesn't (`audit_may_search.py --gate`). ⚠ "Attach target Aura to another creature" targets the Aura alone: `choose_one_then(hosts, You, Attach { to: chosen_one() })`, which offers legal hosts only. ⚠ "Creatures … this turn" as a rule, not a set, is `GrantKeywordToMatchingThisTurn`. ⚠ A per-player loop whose body may ask is a `Seq` of `BindScratch { Controller(p) }`, never a `for` over `run_effect`. ⚠ A helper of "At the beginning of …, if X" ends in `intervening_if`.** Next: the rows left in INCOMPLETE_CARDS' last lists are a ruling's corner each; `docs/CARD_BACKLOG.md` names the playtest cards that need one rule apiece; `python3 scripts/audit_intervening_if.py DUMP` still prints ~30 rows, all of them conditions that can't change between trigger and resolution.
3ε. **Two-hundred-thirtieth (`01WRuXc4Xb`): printed where the current one counts, and fifty listed corners** — ENGINE_BACKLOG has the list; tests `core_rules::residual_clauses`, `core_rules::cr_subrules_zb`. **⚠ One door each: colours `colors_here` / `color_set_here`, mana value `zone_mana_value`, creature types `creature_types_now`, land `is_land_now`, creature `computed_is_creature`, off the battlefield too; `definition.printed_colors()` is for a copiable value. ⚠ A static with a live filter goes on the gather's `late` list (CR 613.8); a size that counts the board goes in `counts_the_board`. ⚠ "A creature dealt damage this way would die" is `shortcut::damage_exiles_if_it_kills`, not `ExileIfWouldDieThisTurn` ("that creature would die"). ⚠ A `tinted` / `keyed` row is often the harness's: a creature that was in hand when it was printed on, or the granting permanent sacrificed.** Next: `meta_sweep` `arted`, `sworn`, `swamped` to the end; a colour-changer lane (PERF `(-394)`). INCOMPLETE_CARDS' last lists are the two-hundred-thirty-first's.
3δ. **Two-hundred-twenty-ninth (`01WRuXc6ho`): triggers that skipped the door, picks nobody was asked for, five previewed cards** — ENGINE_BACKLOG has the list; tests `core_rules::cr_subrules_{u..za}`, `recent_b::previews`. **⚠ A trigger pushed by hand (not from the dispatcher) asks `etb_trigger_multiplier` and `lost_all_abilities` first. ⚠ A search is `Effect::Search*`, never `library.iter().find(..)` in an arm: the arm skips the pick, Ashiok and Opposition Agent. ⚠ "That much plus N" is `plus` in `scale_damage_to_inner`, not `amount`. ⚠ Only `settle_day_and_night` transforms a daybound permanent: a test turns one with `set_day_night`. ⚠ `ScriptedDecider` answers `your_choice_of` with `Amount(i)`, not `Mode(i)`.** Next: new previews (`scripts/preview_gaps.py ORACLE.jsonl.gz` lists what Scryfall has and the catalog doesn't; Temple of Khonshu waits on a rule for Dimensions); other keyword arms in the engine that read `definition.keywords` and not `lost_all_abilities`; INCOMPLETE_CARDS' last list is mostly rulings' corners now.
3γ. **Two-hundred-twenty-eighth (`01WRuXc3NA`): the last 3,884 seated cards against their own rulings, and targets an opponent chooses** — ~125 of them wrong, ~200 cards put right (ENGINE_BACKLOG has the rules; tests `recent_b::cmdr_dec25_{e,f}`). **⚠ "Target … of an opponent's choice" is `OpponentChoosesPermanentThen { untargeted: false }`: announced by `announced_pick.rs`, last among the item's targets. ⚠ "+X/+X, where X is its power" takes `Value::NonNeg`; "double its power" doesn't. ⚠ "Remove a counter from this. If you do" asks `shortcut::this_can_lose` first: a creature that died still has its counters as last known information. ⚠ Combat damage's `TriggerSource` on an Equipment's own trigger is the damaged player: "it" is a `YourControl` trigger with a dealer filter of `IsHostOfSource`. ⚠ A targeted exploit payoff is a trigger of its own: a test drains the stack after it.** **⚠ "Your choice of flying or haste" is `shortcut::your_choice_of`, never a mode.** Next: INCOMPLETE_CARDS' last list, then a second read of the seated cards whose rulings are the mechanic's (`--shared` hides them).
3β. **Two-hundred-twenty-sixth (`01WRuXc4gp`): the Comprehensive Rules subrules no test named** — 420 tests, `core_rules::cr_subrules_{a..t}`, about one in seven red on a real bug; some sixty engine fixes (ENGINE_BACKLOG has the list by rule). **⚠ A size that counts permanents reads them after the type changes: a new counting static goes in `counts_the_board`, or it counts the printed board. ⚠ A set filtered by a new characteristic needs its leaf bit (`requirement_leaf_bits`) and its `Gates` field. ⚠ A token off the battlefield neither moves nor enters a library. ⚠ In a Commander game no state-based action runs mid-resolution (704.4); a duel's still does. ⚠ An Aura put on by hand in a test needs `bestowed` if it is a creature card, or it falls off (303.4d).** Next: the same method where one effect changes what another reads (colors, names, abilities granted to spells); `docs/CR_COVERAGE.md` lists what is cited.
3α‴. **Two-hundred-twenty-seventh (`01WRuXc4ZJ`): the 6,000 most-seated cards against their own rulings, and dividing on cast** — ~200 cards and some thirty engine rules (ENGINE_BACKLOG has the list and the method; tests `recent_b::cmdr_dec25_{c,d}`, `core_rules::audit_findings`). **⚠ "Gets +1/+1 for each …" is `DynamicPt::Gets(..)` or a variant in `DynamicPt::bonus_base`: a bare formula is a `*/*`. ⚠ `ManaPayload::Colors` adds every colour listed: "or" is one ability a colour. ⚠ `EventKind::CardLeftGraveyard` fires a card at a time: "one or more" takes `.once_per_batch()`. ⚠ An attachment's "it" is `TriggerSource`, not `AttachedTo(This)`. ⚠ `ExileIfWouldDieThisTurn` goes before the damage: a death is swept mid-resolution. ⚠ A divided amount is announced (`announced_division.rs`): a body behind a new wrapper isn't, unless `divided` looks through it.** Next: the last 3,884 seated cards with rulings (`oracle_beside_def.py --seated --slim --rulings DIR`, from number 6,001: the yield was still rising), then INCOMPLETE_CARDS' last list, where a target an opponent chooses would close six cards.
3α″. **Two-hundred-twenty-fifth (`01WRuXc4fC`): the unseated catalog read again, then against each card's own rulings** — ~230 cards and twenty-odd engine rules put right (ENGINE_BACKLOG has the list, the yields and the method; tests `recent_b::cmdr_dec25_{a,b}`). **`scripts/oracle_beside_def.py --rulings DIR` found one wrong card in 25, against one in 100 for any read of the text alone.** **⚠ An event trigger's "if" is asked again only through `shortcut::recheck_if`; "sacrifice this" fails once its controller lost it; an "up to" untap over anyone's lands must keep bots off the opponents'.**
3αα. **Two-hundred-twenty-fourth (`01WRuXc3kW`): the 2026-12-22 audit worked through, five bug classes beside it** — ENGINE_BACKLOG "WORKED 2026-12-25" has the classes, the one door for each and what stays open; tests `core_rules::audit_findings`. 💡 A stuck pod now prints what it asks (`CRAB_CAP_DIAG=1`). Gates (before the last merge of the other session): `crabomination_tests` 31,619 / 1 strict (the one a wrong new test, since rewritten; precon long pole excluded; goldens and pod tables re-blessed for the greedy blocker fix, bisected), the other crates 2,119 / 0, client 599 / 0; release-fast typecheck clean; `--bench` 194,510, 0 stalls, `determinism ok`, four pools 0 stalls; pods 34016 (1,200 games, 2 / 3 / 4 / 6 seats; the six it stopped replay to an end) and 34017 (400): **0 panics, 0 stalls**. **Not run:** clippy, a ladder for the blocker fix. Next: a person who controls another player's turn (Mindslaver) can answer its prompts but the client still reads priority as its own seat's (`priority == your_seat`); INCOMPLETE_CARDS' last three lists. Next seed: claim past 34018.
3ω′. **Two-hundred-twenty-third (`01WRuXc2Vx`): what a phrase usually comes with** — `scripts/phrase_census.py` learns which definition tokens go with each printed phrase and lists the cards that lack them; ten readers over its first ~2,150 names found ~70 wrong (4.8 % of the top 837, 2 % of the next 1,313, against ~1 % read blind). 131 cards rewritten and ~65 more put right by four engine fixes (ENGINE_BACKLOG has the list; tests `recent_b::cmdr_dec24_h`). **⚠ "Whenever equipped / enchanted creature …" outside quotes is the attachment's: `triggers_on_equipment` (gate `audit_attachment_trigger.py`), its effects read `AttachedTo(This)` or `TriggerSource`. ⚠ "When this leaves, return the exiled card" printed as its own trigger takes `StaticEffect::ExileReturnIsLeaveTrigger`: gone first, it exiles for good. ⚠ `AttackedWithCountAtLeast` is this combat's; the turn's is `PlayerAttackedThisTurn`. ⚠ "Any target" is `target_any()`, never a bare `Target(0)`. ⚠ "That creature deals damage" is `DealDamageFrom`.** **Best next moves:** the census's remaining names (run it on a fresh dump), INCOMPLETE_CARDS' last list.
3ψ′. **Two-hundred-twenty-second (`01WRuXc2Qp`): every seated card read once, the 6,500 most seated twice, the frozen ones at last** — ~200 cards and 28 `commander_texts.rs` rows (ENGINE_BACKLOG has the list, the yields and the rules; tests `recent_b::cmdr_dec24_g`, `core_rules::commander_texts`). A second read of the same cards still found 1.0 %. **⚠ `Value::Sacrificed*` is the computed body now. ⚠ A cast condition binds every zone (`cast_condition_met`). ⚠ `PutIntoGraveyard` hears cards, not tokens: `EventSpec::tokens_too` for "another artifact". ⚠ "Two target X" as two effects takes `.unlike_slots(0..slot)`. ⚠ A count "before it" on a cast trigger is `WithX { x: Value::AsTriggered(..) }`. ⚠ `Keyword::Cascade` alone does nothing: `shortcut::cascade(mv)`. ⚠ "Until your next turn, creatures … attack" is `StaticsUntilYourNextTurn`. ⚠ A cast trigger's filter runs before its event is tallied (`first_each_turn.rs`).** **Best next moves:** a second read of the 9,700 unseated cards; INCOMPLETE_CARDS' last list, the attachment-trigger row first (seven cards, one flag each, if `DefendingPlayer` reads from the Equipment); a "was cast, not copied" predicate (four cards).
3χ′. **Two-hundred-twenty-first (`01WRuXc57a`): the 6,500 most-seated cards read against their text** — ten readers over `oracle_beside_def.py`'s output cut to what a reader needs; ~150 cards by reading, ~150 more as the classes they named (ENGINE_BACKLOG has the list; tests `recent_b::cmdr_dec24_f`). The most popular cards were no cleaner than the rest: 1.0-1.5 % wrong. **⚠ "Tapped and attacking" with no player named is the controller's pick (CR 508.4): `CreateTokenAttacking { defender: None }` and `JoinCombatAttackingChosen`; `JoinCombatAttacking` is only for "attacking that player". ⚠ `once_per_turn` is never "the first … each turn": add the turn's own count. ⚠ `EventScope::YouAttackedPlayer` goes with `EventKind::Attacks`. ⚠ An additional combat without "followed by an additional main phase" is `AdditionalCombatPhaseOnly`. ⚠ A Class- or condition-gated static is read through `active_static`, not `match sa.effect`.** **Best next moves:** the ~3,800 seated cards of 170+ characters still unread (seat count 3 and under) and the ~9,600 shorter ones; INCOMPLETE_CARDS' last list, each row with its missing piece.
4. **The smoke test is `--pod-random`** (`bot_ladder --commander --pod-random --seats N --games G --seed S`); driver: a scratch `sweep.sh` looping seats 2..8 (`--threads 2`, `ulimit -v 8000000`; `/usr/bin/time` is absent — use `$SECONDS`). `CRAB_POD_CONCEDE=20` fuzzes CR 800.4 leaves; `CRAB_POD_SALT=45` deals in the unseated catalog. A failure prints `--pod-decks .. --first I --games 1` — ⚠ add `--seed S --seats N` to replay it (the line omits both; without them it plays seed 0); `CRAB_CAP_DIAG=1` on that replay prints every seat's board. Every-deck debug-assertions sweep: `scripts/pod_sweep.py target-audit/overflow/bot_ladder SEED 4,6 1 --jobs 3 --classify`.
5θ. **Gates (two-hundred-thirty-fourth, `01WRuXc6Hz`), on `97cf0871`:** `crabomination_tests` 32,885 / 0 strict (precon long pole excluded; goldens, pod digests and audit gates in it); the other crates (client excluded) 2,121 / 1, `GameState`'s size, fixed and the 222 cow / format / view / pod tests re-run; release-fast typecheck clean. Debug pods 34560-34564 and 34570-34573 with the run's cards dealt in, 2-6 seats: **0 panics, 0 stalls**; without Platinum Persecutor 48 of 48 decided (with it nobody can lose, so 1 game in 5 or so draws or runs to the action cap). Not run: clippy, the client, `--bench`.
5η. **Gates (two-hundred-thirty-third, `01WRuXc3fY`):** `crabomination_tests` 32,762 / 2 strict (precon long pole excluded), the two a new test and the three-seat pod digest, moved by the headless aims (re-blessed); both fixed and the 867 rules, golden and audit tests re-run / 0. The other crates (client excluded) 2,121 / 0: the first run found `GameState` eight bytes over its cap (`combat_blocks_from`, in the cold group now). release-fast typecheck clean. Merged with the two-hundred-thirty-fourth: the whole suite on the merge before its last commit 32,882 / 7, all seven that session's audit rows and new tests, fixed by it; on the final tree core_rules and the un-set tests 4,719 / 0, release-fast typecheck clean. Not run: pods, `--bench`, clippy, the client. `meta_sweep aimed` / `sworn` / `arted` run again after the fixes: a regression ("you and that player" on a damage trigger, Xyris) and three printed readers (a live base size, Slag Fiend, Curse of Conformity), fixed. **Next seed: claim past 34619** (34500-34559 unused).
5ζ. **Gates (two-hundred-thirty-first, `01WRuXc3u8`):** `crabomination_tests` 32,675 / 2 strict (precon long pole excluded; goldens and pod digests unchanged), the two a test's wrong answer kind and a merge pick, both fixed and re-run; release-fast typecheck clean; the other crates (client excluded) 2,120 / 1 (the bot's read of Mister Negative's draw), fixed and the 673 bot and view tests re-run. Debug pods 34402-34406 with 90 of the run's cards dealt in, 2-6 seats, 150 games: **0 panics, 0 stalls, 0 undecided**; fixed / cube 10 games a deck, 0 stalls, `determinism ok`. Not run: clippy, the client, a full `--bench`. **Next seed: claim past 34459.**
5ε. **Gates (two-hundred-thirtieth, `01WRuXc4Xb`), merged with the two-hundred-twenty-ninth's last:** `crabomination_tests` 32,581 / 0 strict (precon long pole excluded; goldens and pod digests unchanged), the other crates (client excluded) 2,121 / 1, the one a trigger label (Vraska hears any damage to a planeswalker now), fixed and the 128 `server::view` tests re-run; release-fast typecheck clean; clippy (nightly, lib and bins) a handful of style warnings. Callgrind `(-394)`: fixed +0.17 / cube +0.38 / sealed -0.10 %, the same games. Not run: `--bench`, pods, the client. `meta_sweep` `typed` ran to the end; `tinted` stopped on time, `keyed` / `abled` stopped part-way, `arted` / `sworn` / `swamped` hold no finished run.
5δ. **Gates (two-hundred-twenty-ninth, `01WRuXc6ho`):** `crabomination_tests` 32,515 / 0 strict, the other crates (client excluded) 2,121 / 0 (precon long pole excluded from both); client and release-fast typecheck clean; `--bench` 0 stalls, determinism ok, 194,510 decisions before and after the last fix. Release-fast pods 34341-34379 (2-8 seats, 7,500 salted games: this run's cards, then 20 unseated cards a deck; some with persons, fuzz and concessions): **0 panics, 0 stalls**, 4 draws: three Descent into Avernus (CR 104.4a), one Soulfire Eruption aimed at its own caster (fixed, the game replays decided). ⚠ Salting needed `CRAB_POD_SALT=n` as well as the names until this run. Not run: clippy, the client's GUI, the pool digests. **Next seed: claim past 34379.**
5γ. **Gates (two-hundred-twenty-eighth, `01WRuXc3NA`, merged with the two-hundred-twenty-sixth's last):** `crabomination_tests` 32,325 / 0 strict (precon long pole excluded; duel goldens and pod digests unchanged), the other crates (client excluded) 2,120 / 1, the one a bot that lost its haste pick when a mode became an option (`haste_worth` serves both now), fixed and re-run (server tests 1,330 / 0, goldens and pod digests 522 / 0); release-fast typecheck clean. Debug pods 34300-34305 with the 194 changed cards dealt in, 2-6 seats, 800 games, 160 of them persons with random answers (`CRAB_POD_PERSON=6 CRAB_POD_FUZZ=100`): **0 panics, 0 stalls, 0 undecided**. Not run: clippy, the client, `--bench`, the pool digests. **Next seed: claim past 34339.**
5β. **Gates (two-hundred-twenty-sixth, `01WRuXc4gp`):** `crabomination_tests` 32,215 / 0 strict (precon long pole excluded; duel goldens and pod digests unchanged; pod outcome 0xC0FFEE re-blessed, a disturbed face's mana value), the other crates (client excluded) 2,121 / 0 (precon seats excluded); release-fast typecheck clean, clippy read for `crabomination`'s library only. `--bench` 0 stalls, `determinism ok`; pools fixed / cube / sos / sealed 495,236 / 753,916 / 468,956 / 1,072,750 decisions, 0 stalls: every pool moved (rules a duel shares, not bisected). Release-fast pods 34200-34222, 46,830 games, 2-8 seats, plain / unseated cards dealt in / concedes: **0 panics, 0 stalls, 0 action caps**, two board caps (~980 Treasures off Old Gnawbone), 15 draws (12 with everybody dead at once; Uba Mask with every library empty; two mandatory loops). Not run: the client, a throughput A/B of the gather's three new gates. Next seed: claim past 34339.
6. 💡 **The audit gates run in the suite** (`structural_audit::every_audit_gate_holds`): a red gate is a red test — fix the card or the reviewed row. New: `audit_search_hijack.py` (seventy-eighth: every own-library search asks Opposition Agent's hijack); `audit_any_number_slots.py` (seventy-second: "any number" / X slots < 20); `audit_singular_opponent.py` (sixty-ninth: `OpponentOf` in a one-player slot, `HostileOpponent` as a chooser / picker / as-enters pick); `audit_x_nonzero.py`, `audit_combat_damage_pair.py` (sixty-eighth); `audit_search_picker.py`, `audit_attack_that_many.py`, `structural_audit::a_trigger_batch_binder_is_the_root_of_its_trigger` (sixty-seventh).
7. 💡 **The census method keeps paying (fifty-ninth: ~17 real bugs, most from the INCOMPLETE OPEN rows + one census each):** grep one encoding shape, join each site's oracle from `scripts/.scryfall_cache.json` (or a `dump_cards --grep ""` TSV), read only the mismatches. Families that paid: *who-vs-picker* (an effect whose `who` is both the zone owner and the chooser), *batch-vs-first*, *trigger-time-vs-resolution* counts, *choose-vs-target*. Closed clean (fifty-eighth): hand / graveyard / permanent picks by "target opponent / each player / its controller", sacrifices, "an opponent chooses", "one or more … one of them", left/right direction. Sixtieth families: *post-batch counts* (a `CardDrawn` filter on `CardsDrawnThisTurn == N` reads the count after the whole draw — use the per-card `NthCardDrawnThisTurn` / `FirstCardDrawnThisTurn` events), *owner-vs-controller tallies* ("put into YOUR graveyard"), *no-"target"-in-oracle but targeted* (125-row census; drawbacks that fizzle). Closed clean: "your choice of" grants, "Activate only during/before/if", drains (`DrainLifeLost`), "first time each turn", spell-ordinal triggers. Fifty-ninth families: *counted-before-the-wipe* ("for each … destroyed this way" read off the board), *may-to-must* (`RevealTopAndDrawIf`), `HasKeyword(<payload keyword>)` (exact cost compare), `FactOrFiction` roles. 💡 The INCOMPLETE_CARDS OPEN rows still hold ~1 cheap fix per 3 rows — read them before inventing a census. Sixty-first censuses ran near-dry: modal "choose" vs target (1 hit / 517+ rows), "target" with no declared target (0 real / 158 — ⚠ `dump_cards --effects` skips `gift`, `state_trigger`, station tiers, granted abilities), combat vs any damage (1 + 1 token), "nontoken" trigger heads (0).
8. 💡 **Copy census closed (eighty-sixth):** every `mint_token*` caller that copies a permanent reads `copiable_definition()`; left by design: graveyard-card mints (encore / embalm read the card). Player-counter census closed (eighty-seventh: effect arms that skip players under a player-admitting filter, `.life =` writes — dry). Open small: `plain_tap_can_matter`'s instance Haste (bot-side; moves `--bench`). The eighty-fifth closed the `definition.subtypes.*` and `has_keyword` censuses. **Older lead: the INCOMPLETE OPEN rows (seated, non-frozen) left with a named gap** (eighty-third took the ≥4-seat rows, eighty-fourth the 3-seat rows; left by seat count, non-frozen: Treachery / Reverse the Sands / Whiskervale Forerunner (4, UI-only choices), Nightmares and Daydreams (3); Cruelclaw's "discard instead" lived only in a code comment; a census of every `*_COMMANDERS` definition's `approximat|omitted|dropped|simplif|engine picks` comments then ran dry (5 hits: tracked, or SOS-frozen Ennis) and over non-frozen cards on ≥ 3 seats (7 hits: historical "was omitted" notes, Honest Work's rename, Mogg Assassin's opponent pick at resolution) — this lead is spent) — the sixty-eighth's list is closed (sixty-ninth) bar Jailbreak (seventieth). Left, each needing a primitive or a UI-only ask: Historian's Boon (the Angel on the chapter's *trigger* — `EventKind` is full; read and released at the seventy-sixth: ordering only), Chaos Wand (random bottom order, unobservable), Reason // Believe and Hoofprints (a UI-only "may": ⚠ a plain `MayDo` makes AutoDecider decline and the bot probe a zero-value counter — don't wrap an always-upside body in one); Kodama and Mark for Death closed (seventy-ninth). Scratch method: strip `~~…~~`, join each bold name against `pod/decks.rs` seat counts and the four frozen-pool files (`cube.rs`, `sos_mode.rs`, `fra_mode.rs`, `draft.rs`). The seventy-first's "engine picks a printed choice" census (`max_by_key` / `min_by_key` / `TakeGreatest*` for "X chooses") ran near-dry; left: Juxtapose and Loxodon Peacekeeper ties (unseated); Galactus closed (seventy-fourth, picked at beginning of combat). 💡 Families that paid: **a guard in one funnel, bypassed by sibling paths** (seventy-sixth: CR 800.4d; seventy-seventh: seven more — cast locks read only at the priority gate, zone locks absent from the command-zone path, search / sacrifice / discard / can't-lose / graveyard-routing shields in a fraction of their resolvers. Closed clean: draws, counterspells, wins, Torpor Orb, commander tax, commander damage, activation locks. **Method:** grep the guard's callers, list the sibling resolvers (`Effect::<family>*` arms + `fn <family>_*` helpers), read the ones that don't call it; prefer moving the guard into the lowest funnel and add an `audit_*.py` gate. Opposition Agent's hijack and opponent-library searches: closed by the seventy-eighth), **CR 611.2c rules-vs-characteristic** (closed at the seventy-ninth: a regex census of seated oracle for group rules effects ran dry bar three cards; Joraga Invocation's "must be blocked" rider left as ambiguous), **parallel walkers** (`legal_attackers` / `legal_blockers` — seventy-fifth, seventy-ninth: **a printed read where the gate reads computed** — `CardInstance::can_block()` / `has_keyword` / `definition.is_creature()` in a legality path; the bot's heuristics still score printed Defender, scoring only), and (seventy-fourth) **a sibling sharing a stronger arm** — `LookAtTop` rode the scry arm and inherited its decision and event; census other shared arms (`Effect::A | Effect::B =>`) for a weaker variant that takes the stronger one's choice, chooser or event. Eightieth families that paid: **a dedupe guard that drops the later effect** (`!list.iter().any(|t| t.card == id)` before a push — the control stack; census other `temporary_*` / timed lists for the same guard) and **a seat-index pick for a player's choice** (`(0..players.len()).find(..)` standing in for "an opponent of your choice"; `audit_seat_walks.py` doesn't see a `find`). Eighty-first: both closed — the dedupe census paid once more (damage shields per source; the other `retain`-then-push lists are keyed by their own source), the `.controller =` census found only Aura Graft, and the seat-pick family's `min_by_key`/`max_by_key` over `players[..].life` spelling held four unasked picks. **New family: a funnel with no departed-seat guard** — `adjust_life` / `add_poison` / `deal_damage_to_from_inner` took a stored departed payee (fixed); mill / discard / draw are no-ops (`objects_leave_with_player` empties the seat's zones), energy / experience / rad reach only alive seats. The eighty-second closed the rest clean (token mints, battlefield entries, control changes, `chosen_player` readers, Plagiarize's departed thief, CR 800.4m durations). **Eighty-second family: a printed type line read where computed characteristics decide** — exits, entries, landfall, land counts, colours, spell creature types: closed (ENGINE_BACKLOG eighty-second); left by design `dynamic_pt` inside the layer gather; left small: the Void / land-died flags (Meld's exit event fixed). 💡 Same shape still uncensused: `definition.subtypes.*` reads on permanents in rules paths (creature types outside `dynamic_pt`; Food is printed in `tally_permanent_entry`). Stale approximation docs are common (Clique, Garth, Precognition, two exert rows) — read the arm before trusting a doc. ⚠ A forced pick of every candidate still prompts in `choose_some_among` — skipping it broke seven sacred one-candidate scripted tests (reverted). ⚠ `MoveChosen`'s headless default is the first N in zone order — a pick test needs a `ScriptedDecider`. ⚠ **`EventKind` is at 128 variants — the `u128` kind mask is full.**
9. 💡 **The frozen-pool pile is live in Commander** (`decks/commander_texts.rs`, two-hundred-seventh): ~90 rows, each to move into its definition at the next net retrain, in one commit. Not in the table yet, each needing more than a swap: Elite Spellbinder's, Blood Seeker's and Revealing Eye's "may", Karn Liberated, Doomsday Excruciator (`Effect::ExileFaceDown`), Fork, Conflagrate and Fireball (20 slots), the SOS "up to" slots. **Engine branches behind `commander_game()` to drop at the same retrain:** rebound (`schedule_rebound`), the legend keep's card-over-token tie (`legend_keep_default`), the off-board trigger target's `PickValue::Cost`, persist / undying through `move_card_to` (`persist_undying_return_now`), learn's draw as "discard, then draw", explore-to-graveyard, `best_graveyard_card`, a NameCard dig, `release_blockers_of`, `GrantScan::locked`'s type locks (hundred-sixty-second .. two-hundred-seventh; the list as it was: ENGINE_BACKLOG's last block).
10. 📐 **Shapes to reuse:** a batch binder (`WithTriggerBatch` / `OverTriggerBatch`) must be the trigger effect's ROOT — wrap a `may_once_each_turn` result's `.effect` after building it; "one of them" = `choose_one_then(MatchingAmong { BoundTriggerBatch, filter }, You, body-reading-chosen_one())`; attack "that many" = `YouAttack` + `AttackedWithCreatureMatching` filter + `TriggerEventAmount`; "search target player's library for up to N" = `shortcut::search_their_library_up_to`; "you may [X]. If you do" with a condition = `MayDo { body: If { cond, else: Noop } }`; "choose up to one —" = a trailing `Effect::Noop` mode. "your Nth card each turn" = `EventKind::NthCardDrawnThisTurn(n)` (n ∈ 2, 3, 5) / `FirstCardDrawnThisTurn`; "return a … you control" (untargeted) = `choose_one_then(EachPermanent(..), You, Move chosen_one())`; "creatures put into YOUR graveyard this turn" = `CreatureDeathsThisTurnMatching { OwnedByYou }`.

## Standing index (every number lives in PERF, ENGINE_BACKLOG or INCOMPLETE_CARDS; a line here that restates one is a line to delete)

0. **The build is the lever, not the source.** PGO is a ~24 % win and
   `-C target-cpu=native` is flat; `panic = "abort"` is landed on every
   optimized profile (`(-250)`; CLAUDE.md carries the consequence). The
   profile this file measures on is slower than `release`; LTO and PGO stack
   (matrix in PERF's Baseline). A profile must be raised under the profile it
   is consumed under, or it is partially applied with no warning — the binary
   size is the check. `scripts/pgo_build.sh` is opt-in and stays opt-in.
   Before quoting any `selfplay_train` throughput, print `t_step_ms` against
   `elapsed_s` (the same binaries read very differently by learner/actor
   balance; PERF says why). BOLT is blocked here (no `llvm-bolt`, no `perf`).
1. **Perf queue** — PERF "Perf candidates" and its Baseline carry every number;
   this is the state and the rules only.
   **Read the maps first:** `(-90)` (the whole-profile re-read, with leads and
   four things refuted by inspection — the gather count is at its floor; its
   event-kind mask was taken as `(-195)`) and `(-92)` (the profile is flat;
   six functions read by line say "no hot line" — stop looking for one;
   `cg_calls.py` and `cg_contexts.py` are what a flat profile still answers).
   **Open, in order:** `(-89)` (the combat-damage prevention cascade — eight
   rows left; both taken mechanisms lost on a neighbouring row, read the
   refutations first), `(-83)`, `(-9)`'s open half, `(-80)` rows 3/4,
   `(-51)(a)`, `(-69)`, `(-61)`, `(-59)`.
   **Taken/closed:** `(-87)` (the `zone::Battlefield` lane; then generalised to
   `(-89)`'s shield walks), `(-91)` (put the cache inside the handle it is
   keyed on), `(-88)` (half taken, half refuted by `CRAB_SBA_CENSUS`), `(-82)`
   (refuted off the dumps), `(-84)`(a)(b), `(-70)`, `(-79)`, `(-77)`, `(-60)`,
   `(-39)`, the `Box` class, `(-80)` rows 1-2, the `call_mut` census, the
   `#[inline]` family past the card-type predicates (every combination loses —
   don't rebuild it; `same_team` then won by removing the repeated question).
   **Refuted, do not rebuild:** `(-85)`, `(-86)`, `(-84)`(c), the Cauldron bit,
   `(-80)` row 1.
   **Rules this queue runs on:**
   * Run `cg_edges.py --callees` on a 3 % row before theorising about it, and
     `cg_edges.py --callers` to ask "is this already shared?" — `asks / builds`
     is a ratio in the dump.
   * A census that prices a memo's hit rate before anyone builds it is cheap
     and turns "nobody has priced it" into a shipped win (`(-87)`).
   * A ceiling is a percentage of the base it was read at (`(-91)`).
   * Price a witness against the work; a witness over the same collection as
     the work is never cheaper than the hit rate (`(-88)`).
   * Rank a `call_mut` census by the closure's captures, not its call count —
     and check the consumer: the rule is about `collect()` into a `Vec`;
     `sum`/`fold`/`count`/`for_each`/`any` already iterate internally.
   * Halve a no-LTO `#[inline]` reading and halve it again
     (`[profile.profiling-lto]` checks it); pick the candidate by what its body
     expands to at the call site, not by its self Ir. Read a hot small
     function's body for a repeated question before reaching for the attribute.
   * Divide a loop's item count by its call count before hoisting a per-item
     board walk; when the loop is short, ask whether the scope is long.
   * A per-definition presence bit pays only when the walk it replaces is over
     a list that is usually non-empty.
   * `SmallVec` cannot replace a `Vec` of borrowed data that outlives its last
     use (no `#[may_dangle]`); `DispatchScan`'s two lists are that shape and
     need a borrow refactor.
   * Price a `Vec -> SmallVec` swap as `alloc + free` minus `n x (spill check +
     external next)`; fill a `SmallVec` with a loop, never a `collect()`.
   * A `same_team`-shaped call inside a collection walk is a per-seat question
     asked per element: hoist it, put a cheaper term in front, or build a
     per-seat mask (pays only on long, otherwise ungated loops).
   * A scope only gathers if a read inside it asks for a computed view;
     `(-81)`'s named first-reads are the cheapest leads.
   * Fold a `'N` row into its parent before ranking a self table; Ir/call on a
     function a gate is about to split averages two populations.
   * A dormant gate's cost is its call count (`(-85)`'s "add gates freely" was
     calibrated at ~20 k calls). Never `#[inline]` a reader whose slow path
     allocates.
   * A rebase shrinks a patch without shrinking its measurement; cite an anchor
     by a hash already on `origin`.
   * Split a patch whose rows you want to attribute, or attribute nothing.
   **Open question, not re-landed unilaterally:** the Cauldron revert is a 20x
   asymmetric pool split (bench pool vs `sealed`, which training plays).
   Decide it deliberately or leave it.
2. **Perf method** — PERF's "How to measure", "Standing rules for a perf
   pass", "Which pool a change moves". Read all three pools; a pool split is
   a revert.
3. **Instruments** — `--feature-census` is deterministic and is the encoder's
   regression check: `selfplay_train --feature-census 8 --seed 5` twice and
   diff; byte-identical means the encoding did not move. Use it on anything
   touching `encode.rs`. PERF's "Profile of record" carries the actor's
   profile (rows no `bot_ladder` profile has). Also `CRAB_SIM_REJECTS`,
   `CRAB_PAY_FAILS`, `CRAB_SBA_CENSUS` (the SBA re-sweep rate),
   `server::bot_rejection_count`, `--bench`'s stall split and `undecided_by`,
   and `selfplay_train`'s `actors:` line (plus `actor_s` / `actor_games_per_s`
   in `stats.jsonl`). Quote `actors:`, never `done:`, for anything about the
   simulator — `done:` divides by a clock the learner owns.
4. **Encoding caution** — pool / `Vocab` / `TrainRow` / observation and deck
   encodings invalidate the trained nets. Nothing since `dc478735` touches
   `encode.rs`, `crabomination_ml` or `crabomination_nn`. ⚠ A card fix is not
   an encoding change but is a seeded-game change (a pool card that plays
   differently changes the same seed's game) — say which a card commit is.
5. **Robustness gate** — `scripts/robustness_grid.sh` + the actor leg (the
   `-C debug-assertions=yes` + `overflow` build of `-p crabomination_ml --bin
   selfplay_train`, 4 seeds × `--actors 3 --games 3000 --steps 20` — the only
   leg that reaches the encoder-side memos), the seeded 4,000-pairing cube
   sweep (arm it in `bot_vs_bot_random_cube_decks_terminate`; recipe in its
   doc comment), the two census env vars. Last green: grid at `599825ba`,
   actor leg at `6e44ce7c`, cube sweep at `527f872f`; earlier runs are in git
   — don't add a line per run. Run the grid after any pass that lands a
   `debug_assert!` or a presence gate (the suite is not their audit: an
   assertion needs a board to fire on); re-arm the cube sweep after a pass
   that changes what the bot proposes or the engine accepts. The script's
   header check (`strings | grep -c "memo is stale"` > 0, else `RUSTFLAGS`
   didn't reach the crate) counts lines, not messages — don't read it as a
   census.
6. **Bugs** — ENGINE_BACKLOG's live-match section: no open entry. Card audits
   clean — see INCOMPLETE_CARDS.
7. **ML** — ML_NOTES. `selfplay` seeds `jitter_below` per game
   (`play_recorded_game_mcts`, 2026-09-11), so a recorded game replays from its
   seed; runs before and after it draw different games (no retrain). A whole
   net-in-the-loop run is still not reproducible (`n` comes off a shared
   atomic).
7b. **Test suite** — `find_data_tests.sh` (fixed five ways; its output is a
   DELETE list, so every bug put live engine tests on it). A pure-data test is
   one with no logic under it, not one with no `GameState`. False positives
   cluster (shared helper or API) — read three tests at the top of the by-file
   count. The sacred list must be byte-identical across a fold. Doesn't fold: a
   test pinning a card-specific effect shape (modal `min`/`max`, a `Search`
   filter, a `CantBeBlockedBy(_)` / `Madness(_)` / `Suspend(4, _)` /
   `Typecycling(_)` variant), and a per-cycle table that already names its card
   in the failure message (`ths.rs` / `rtr.rs`'s `*_stat_lines`,
   `cube_rounds`'s `*_cycle_definitions`). Seven slices taken; the remainder
   (124 foldable echoes over 77 files at one to five each) buys no build time —
   take a file when already editing it, one commit per file, binary green
   either side; don't open a pass for it.
8. **Tip state / build time / filters** — PERF's newest Baseline blocks.
   Anchor measured at `79019a42` (on `origin`): `fixed` 935,959,897 / `cube`
   2,777,133,820 / `sealed` 2,773,877,997; earlier anchors are in git and
   PERF. Anchor rules: cite a hash already on `origin`; re-read the anchor,
   don't sum the rows; two sessions reading the same tip agree to ~100 Ir.
   ⚠ `--bench` is not a throughput instrument — it is the invariant
   (decisions / turns / stalls / determinism). Quote Ir, or `ab_wall.py`'s five
   ABBA blocks of `--games 2000 --decks fixed` (they resolve ±2.40 %, so a
   sub-1 % Ir change reads flat). `games_per_s` is not portable across
   containers: `--bench` runs `available_parallelism - 1` threads — quote
   `games_per_s_th` or pin `--threads`; check `host_calib_ms` and `bin_bytes`
   (a PGO binary prints `release-fast build` like a plain one) before
   believing it. PERF's "Build time" has the critical-path answer
   (`crabomination_catalog`'s harness is now `test = false`; quote a build
   number with the file it touched) and the ABBA rule. ENGINE_BACKLOG has the
   seven filters. Run the base callgrinds while the candidate builds and
   nothing else; take `release` once at the tip as the closing gate, not per
   candidate. Install nextest per CLAUDE.md; don't fall back to `cargo test`.

## Standing rules for a perf pass — in `PERF.md`

Under "How to measure". Read it before proposing anything on the perf queue.

## Environment note

The client needs system libs the base image lacks: `apt-get update && apt-get
install -y libwayland-dev libasound2-dev libudev-dev libxkbcommon-dev`, then
`cargo build/test -p crabomination_client` compiles (first build ~6 min).
`target/` disk hygiene is in CLAUDE.md ("Container notes"). Beyond that:

- `apt-get install` without a preceding `apt-get update` 404s on a stale index;
  `.claude/hooks/install-client-deps.sh` does the update but silences its
  failures — check `pkg-config --exists wayland-client` before blaming the
  crate. The GUI can't be run headless (see the `verifier-client` skill), but
  its code and unit tests compile and test here.
- A full disk arrives as `rustc` exit 101 with no diagnostic — check `df`
  before debugging the crate. Cargo never garbage-collects `release-fast`
  rebuilds under different `RUSTFLAGS`; `rm -rf target/debug/incremental
  target/debug/examples target/release-fast` frees space without a workspace
  rebuild. `scripts/robustness_grid.sh` fills `target-audit/` (~3 GB with the
  actor leg) — `rm -rf target-audit` once the grid is green; delete copied
  A/B binaries (215 MB each) once their callgrind dumps are taken.
- Two concurrent cold builds fit in 15 GB but each takes ~twice its solo wall
  time: run builds in series for throughput.
- Killing `cargo` does not kill its `rustc` children — after cancelling a
  build check `pgrep rustc` (read `/proc/<pid>/cwd` and `--crate-name` to tell
  whose it is).
- A build started before a `git rebase` compiles the pre-rebase source.
  Rebase first, then build; if a rebase lands mid-build and touched the graph,
  restart it.

## Engine — Robustness / defects

**No open entries.** The determinism class, the panic/unwrap census and the
twenty-three robustness filters are closed; the whole record — what each
filter hunted, what it found, the rule it yielded (nine found nothing, which is
the result worth keeping) — is in `ENGINE_BACKLOG.md`. Read it before
proposing a robustness sweep.

Standing goals: no panic/unwrap reachable from bot self-play; cross-process
determinism at a fixed seed (golden traces, and `CRAB_THREAD_CHECK=1 --bench`
across thread counts); stall rate tracked on `--bench` (`stalls_by cap / stuck
/ draw` — re-open only if `cap` or `stuck` goes non-zero).

## ML — defects (index)

Both closed (git is the record): the flaky belief-head test (reseeded, `a167d99c3`) and the pre-freeze deck nets
(`nets/deck-champion.safetensors`; write-up in `ML_NOTES.md`).

## Engine — Missing Mechanics

In `ENGINE_BACKLOG.md` (moved at the sixty-second pass; nothing closed by the
move).

## Engine — Approximation Cleanups

Earlier approximations are resolved (`git log -p -- TODO.md` has the per-card
primitives + tests). Spectral Procession's row was stale (real
`ManaSymbol::MonoHybrid(2, White)` pips; removed at the hundred-twenty-first).

### Prepare Mechanic (SOS)

The June 2026 rework replaced the incorrect MDFC model with the printed
mechanic (`prepare_spell` + `CastPrepareSpell`; see `.claude/prepared.md`).
All 36 preparation cards audited against Scryfall oracle. Residual
approximations (each documented at the card site):

| Card / Feature | Current Approximation | Correct Behaviour |
|---|---|---|
| Copy-in-exile object | The spell copy materializes at cast time | A copy sits in exile while the creature is prepared, so "cast from exile" zone-watch triggers should see it |
| Bot play | Bot casts prepare spells: main-phase candidates scored by the inset spell, instant insets fired in response to removal on the prepared body (`pick_prepare_response`), off-card re-prepare abilities used as a mana sink (`pick_reprepare`), the counter priced into `permanent_value`, and X-cost inset spells sized like hand casts (`max_affordable_x_for_def`) | — |
| Emeritus of Truce ETB | Inkling token minted for *you* | "Target player creates…" (needs a trigger-scoped target slot for `CreateToken`) |
| Harmonized Trio | Activation taps one other untapped creature | "Tap two untapped creatures you control" |
| Scrollboost | Single target +2/+2 | "One or two target creatures" |
| Secret Rendezvous | Each player draws 3 (equivalent in 1v1) | "You and target opponent" |
| Striking Palette | Armed window consumed by the next spell of any type (copy still gated to instant/sorcery) | "When you next cast an instant or sorcery spell this turn, copy it" |
| Bind to Life | Mill 7, then return a creature from the graveyard | "…from among the milled cards" (needs a scratch selector) |
| Oracle's Gift | Counters land on the freshly-minted batch only | "…on each Fractal you control" (pre-existing Fractals miss out) |
| Swords to Plowshares rider | Lifegain approximated off the target's controller-as-resolved | Printed: target's controller gains the life — verify the `PlayerRef::ControllerOf` shape is exact |


---

## Engine — Rollback / Undo system (plan)

One mechanism, two deliverables: (a) transactional action application — every
rejected `GameAction` restores the exact pre-action state, structurally killing
the audit-P0 partial-mutation family (Squad/Casualty under-pay,
`declare_attackers` mid-loop corruption, back-face land corruption, madness
mana loss); (b) player-facing undo/take-back — instant vs the bot,
consent-gated in multiplayer. (The replay viewer plays the game's record
instead: `server::film`.)

**Approach: whole-state snapshots, not inverse commands.** `GameState` has a
hand-written `Clone` (`game/mod.rs:859`) and full serde, and bot dry-runs
already clone per candidate; inverse ops for the effect resolver would be
unmaintainable and inherit every funnel-bypass bug.

### Phases 0 and 1 — ✅ shipped
Seeded `GameState.rng`; a checkpoint at the top of `perform_action`, restored on `Err`. Semantics and
the perf note: ENGINE_BACKLOG's "Rollback / Undo — Phases 0 and 1 (moved verbatim from TODO)".

### Phases 2–5 — player take-back (plan, 2026-10-01)

The plan (snapshot ring, `SubmitAuto`, consent, view rewind) is in
`ENGINE_BACKLOG.md`'s last section, "Rollback / Undo — Phases 2–5".

---

## Bot / AI

**What to do next is ranked in `docs/AI_IMPROVEMENTS.md` (2026-12-23)**: bugs, decisions, search, nets, decks, measuring, and what not to
try again. Each session takes from the top and strikes what it lands.

### DONE 2026-12-23 (ML session): the 25-item batch, approved by the user
From `corpora/fra-sealed-2026-12-22/findings`. No training run in it. Order: 13-15, 1-11 + one gate (x63), 12 + its own gate (x64), 16, 17;
client and upkeep items while the gates run. Tick a line here when it lands.
- Bot, duels (1-10 are `EvalWeights::play_fixes`, ladder suffix `-pf`; ON for the client and the lobby, ML_NOTES "x63 gate": FRA 54.4 / 52.6, SOS 54.4): [x] 1 loyalty X copies · [x] 2 targeting rules for the rollout bot · [x] 3 pumps held until blocks, none that can't matter · [x] 4 best
  graveyard card · [x] 5 own buffs on opposing creatures · [x] 6 big attackers into small deathtouch · [x] 7 trample in the lethal-over-walkers
  read · [x] 8 all-out / walker attacks and every blocker offered · [x] 9 first strike, haste, token sacrifices, surveilled lands · [x] 10 flash
  timing, unplayed lands, auto-tap · [x] 11 `-wl`, FRA only · [x] 12 anchor margin 0.05 with exceptions (ON, ML_NOTES x64: FRA 52.5 / 51.6, SOS 52.4)
- Rules: [x] 13 declarations first in duels, and one attack a step (CR 508.1 / 509.1; duel records from before it stop at the first action it refuses)
- Measuring: [x] 14 the corpus's 92 worst positions (`bot_puzzles --positions corpora/fra-sealed-2026-12-22/positions PROFILE`) · [x] 15 a mistake counter over any corpus (`scripts/corpus.py mistakes`) · [x] 16 same 200 decks, fixed bot (ML_NOTES x65: 8 of 13 counted mistakes gone or nearly; leads below) · [x] 17
  re-rate the FRA cards (proposal only: mixed reading, not switched on, the user's call; ML_NOTES x66)
- Client: [x] 18 wrong / blocked actions · [x] 19 wrong state shown · [x] 20 keyboard and text · [x] 21 opponent strength (Easy / Medium / Hard;
  the gaps are not measured) · [x] 22 win chance on the game-over screen
- Upkeep: [x] 23 four learners in one batched step (built: the same nets, not faster, taken out; ML_NOTES "x63: four members stacked") · [x] 24 two open PERF candidates (PERF `(-392)`, `(-393)`: cube -0.56 %) · [x] 25 suite on a full /tmp or a busy box

Leads from item 16 (ML_NOTES x65), closed by x67: [x] a boost with a drawback waits for blocks · [x] a trick isn't spent after combat for its
rider (both ON; FRA 50.75, SOS 50.0, no loss) · [x] mana and a castable creature unused at the end of a turn is not a mistake (188 played out: +0.6 +- 1.5).

Leads from x67's play-outs, not started:
- **The search's worst moves:** 35 of 2,110 recorded decisions read about 21 points worse than the rule bot's choice, a quarter of them spells
  before combat; more iterations repeat them.
- **Seats without the play fixes:** the client's Medium (+1.9 +- 0.9 SOS, +0.5 +- 0.8 FRA with them), every Commander pod (one seat 28.5 % where 25 is even, four
  decks only: needs a wider check), and the seats on plain `HeuristicBot::new()`: restored games, Watch, the server's `run_bot_match`.
- **Going first** is worth 45-48 % to the search and 51 % to the rule bot on the same pairings. Not explained.
- **An untargeted team pump** isn't cast after blocks, and shouldn't be yet: written (`+pf:team`), it lost 50 deciding pairs
  and won 27 (x76). It needs a price on the card.

### The hidden-information model: the ladder gate is owed (2026-12-09)

The suffixes `+known`, `+post` and `+evid` are built and census-measured
(ML_NOTES "The hidden-information distribution model"), and all default off.
Done 2026-12-10: the census against the honest redeal (posterior about
2x), the `+pop` suffix, PERF `(-373)` (+0.06–0.08 %), search latency
(+20 µs a rollout), the builder-mismatch census (the default bank is now
heuristic + rated), and a scored pre-read where cube's posterior LOSES
about 1 point (unexplained; ML_NOTES). Owed: (1) run
`.ladder/run_hidden_gate.sh` (pre-registered; too big for the container);
(2) on a PROPOSE verdict, a client toggle.

### The search misjudged a cast that leaves an optional target slot open: fixed, ON (2026-12-23, `-xs`)

A rollout answered the leftover slot with `AutoDecider`'s first legal target, so "one or two target creatures" naming one of
ours was priced with the second counter on whatever came first in play: with one creature of our own, always theirs. `-xs`
(`MctsConfig::rollout_extra_slots`) answers as the bot does at the table. Gate x62 (ML_NOTES): 49.5 / 49.8, no loss; the
client and the lobby play it (`with_extra_slots`). Owed: re-read those positions once flashback refuses a doubled target
(`corpora/fra-sealed-2026-12-22/findings/10-rules.md`).
⚠ The first note here (2026-12-22) was wrong: training actors and rollout casts do **not** lose targets. The scored bot names
every slot it wants; over 96 client-built FRA decks (11,520 games) the dry run declined 1,172 slots, all with only opposing
creatures left. The scored bot *without* `target_eval` does aim such a slot at them when it is asked (a server seat): unread
who still plays that.

### Playing stack — next steps after the combat fix (2026-11-11)
**Status (ML_NOTES "Five search flags, gated").** Items 2a, 2b, 4 (`-wd2`, a
missing sooner-win preference) and 5 (`-hr`) are adopted as a bundle,
`MctsConfig::with_search_fixes`; item 1 (`-ts`) was flat, so item 3 does not
run. The lobby's Modern / SOS duels play the client's pilot. The blunder set
has 65 items; the client fails the three "save the answer for the bigger
threat" items. The leaf reads real boards correctly (the shells were the
problem — ML_NOTES "What the leaf misreads, and why", "The counter item on
real positions"): on real boards (`bot_puzzles --real-counter`) the client
still spends the counter where holding wins, because the menu search's hold
arm is a priority pass whose rollouts spend the mana later in the turn. The
Murder item is the heuristic's opponent-turn removal timing plus a policy
prior that decides a tie. The hold arm (`-ho`) was re-gated on real-board
items and **adopted 2026-11-21** (`MctsConfig::with_hold_arm`, b7b90e4b7: NO
LOSS on SOS / FRA / cube / Modern, real-board counter items 10 / 10). The
2026-11-23 audit found its rollouts refused only plain `CastSpell` (fixed
behind `-hc`, round 88) and that the real-board truths deal the real hand
(`--honest-truth`, round 88; C5: the hold survives an honest truth). Round 88: `-rp` costs a real-board counter item, so the other four were adopted without it (`with_audit_fixes`). Its remaining gap is rollout fidelity inside a
3-turn horizon.

The 2026-11-11 item list, by outcome (reasoning in ML_NOTES "Why the
champion reads 0.442 on a 0.500 base rate", "The combat window of the menu
search", "The blunder set"):
1. **Two-seat leaf** (`-ts`, averaging `win_prob(seat)` with
   `1 − win_prob(opp)`) — flat, not adopted; so 3 does not run.
2. **Two search fixes** — (a) no Gumbel noise at play time; (b)
   `decision_menu::key` stops merging same-named permanents in different
   states. Adopted in the bundle.
3. **Value training, decided by 1** (an antisymmetric output or a p + p' = 1
   penalty, value only, separate policy trunk) — not run.
4. **An ability arm in the menu search's main window** — adopted as `-wd2`
   (the miss was a sooner-win preference, not a missing arm).
5. **Held removal** — adopted as `-hr`.
6. **Harder blunder items** — the set is at 124 (version 9: 26 FRA items from the recorded games, ML_NOTES x63b); the client
   fails four of the new ones every time. One, the untapped land, was also a bug in the scored bot, fixed there (x64b). The crack-back item (an attack
   that loses to the crack-back two turns out) is not built — no position
   isolates it.
7. **The FRA and lobby pilots on the set** — read (ML_NOTES).
No training run without the user's go-ahead.

### FRA ratings the bots distort (2026-11-26 scan, the user's Tinybones doubt)
**Status 2026-11-26: seven fixes built behind `EvalWeights::rating_fixes`
(off), all pass the head-to-head gate; `fixes+rf:all` is +2.8 on FRA, +1.5 SOS,
+1.6 cube over `fra-fixes`, nearly all from the discard ranker. See ML_NOTES
"Six experiments ... seven bot fixes". Blunder tripwire passes (scored 65.0 vs 64.0 of 75,
client pilot 69.0 vs 69.0). Set-played re-rate (400 decks a card, both arms):
Tinybones +1.4 -> -0.2, Rank Rat +0.7 -> 0.0, Rise of the Deathbringer
-2.8 -> -0.4, Arni Humble Scribe -2.9 -> -1.1, Prophesied End -2.1 -> -0.8;
only Rise clears its own +-1.6 interval, and the self-discard cards
(Witness, Cryomancer) and Liliana did not move. Adoption into `fra-fixes` is
the user's call. Still open from the
lists below: engine-chosen discard costs (Murmuring Volume, Cryomancer's
pitch), Jace's Machinations at instant speed, general instant removal on the
opponent's turn, −X / destroy loyalty aims, Paradox Shaper / Fblthp, and the
report's small-n ranking (Clash of Elements n = 14).**

**Discard ranker (lead).** `hand_worst_first` (`server/bot.rs`) keeps lands
until five are in play and otherwise pitches the *most expensive* spell, which
in Limited is usually the bomb. A forced discard therefore costs a bot its best
card: in 3,200 traces (`.ladder/flip/tr`) Tinybones' discard took Way of the
Wildspeaker 12 times and Saheeli, Consul 10 times out of 67. The same rule runs
the bot's own loots. Fix: rank by card value (`FRA_SIM_VALUE` or the deck
builder's rating), behind an off-by-default flag in `fra-fixes`; gate it
(paired gauntlet, FRA + SOS + cube), then re-rate FRA (`fra_card_eval`
set-played). It should move both groups below.
- **Forced discard (bots overrate):** Tinybones, Pocket Nuisance (played
  +2.1, 17lands GIH 51.5 % = #131/139) and Rank Rat (+0.7, #132/139) are the
  set's only two, and both are top-third in the sim and bottom-6 % by humans.
- **Self-discard (confirmed, traces in `.ladder/gaps/a/`):** across hero
  self-discards the pitched spell was the hand's highest-MV one 75–95 % of
  the time (Undulating Witness, the pool's best blue card, pitched 24 times;
  `635ab599f6f542c1_0_1_94` T5: a loot on 3 lands pitches Witness, keeps a
  Mountain). Seasoned Cryomancer pitches bombs early and two lands late (24
  of 77: no stun); Pia, Aether Ascetic takes the may 133 / 139 and pitches the
  priciest spell 110 times (once a castable Way of the Wildspeaker for Way of
  the Healer) — `MayDiscard` never compares the pitch with the best fetch.
  The ranker also scores a mana rock as a 3-MV spell (Murmuring Volume pitched
  33 times). All seven cards' code matches Oracle.
- **Murmuring Volume −6.3 is NOT the loot** (it loots only at hand ≤ 2, mostly
  pitching surplus lands). Next: how `fra_card_eval`'s rated-deck insertion
  treats a mana rock (what does it cut?).

**More gaps from the discard audit:**
- **Liliana the Faultless never shields (0 activations in 1,880 games):**
  `pick_keyword_shield` (`server/bot/keyword_shield.rs:124`) returns early
  when the seat has no commander, so the shield sink is Commander-only;
  `duel_sinks` doesn't open it and `generic_sink` skips until-EOT grants.
- **Optional "up to" slots filled with our own creature:** Cryomancer stunned
  its own Cryomancer 7 of 59 times, 5 with no enemy creature
  (`4e4ea524aabd65e5_0_1_61` T5). ChooseTarget path, bot.rs ~4440–4500
  (`decide_choose_target` ~7113 or `engine_trigger_answer`, not isolated).
- **Flash creatures always at sorcery speed:** Divining Duelist 0 / 117 at
  instant speed; Twinned Vision 197 / 199 in its own main phase.
- **Arni taps to loot precombat** (114 / 197), losing its attack, 11 times into
  an empty board (`pick_card_draw_ability`, bot.rs ~12690).

**Owner's-choice blind spot (confirmed).** Clash of Elements ("its owner may
put it on top and take 2, else bottom") is resolved by `option_eval`
(`decide_option_by_outcome`), which settles both options on
`eval_material`; the material eval has no library term, so a card on top is
worth the same as one on the bottom and "top + 2 damage" always loses. In
13/13 traced casts the owner chose bottom: the bot turns a tempo spell into
3-mana instant removal of anything. Fix: value a known top-of-library card
(roughly a card in hand, minus a draw) in the settle, or give this shape its
own rule (top unless the permanent is a token or worth less than a draw).
Card code matches Scryfall. Its played rating (+9.8 ±9.0) comes from 14 decks
and is noise; the report should rank by a shrunk estimate or flag n < 50.

**Removal / tempo audit (2026-11-26, traces in `.ladder/gaps/b/`).** All
eight cards' code matches Oracle; every gap is bot play.
- **Unsummon bounces our own creature for nothing:** 26 of 214 casts hit our
  own creature with no opposing creature in play (`tr_ub/324d970804e31a8a_0_1_42`
  T5: own vanilla Surveillance Phantasm, empty enemy board). Bounce-to-hand is
  missing from `hostile_leaf` in `target_polarity_misaimed` (bot.rs ~6420),
  and an own target earns a flat +2 units (~23927). 0 of 214 in combat.
- **Prophesied End always gives a card:** 149 / 149 casts on a non-attacker.
  `pick_combat_only_instant` (~5815) covers only spells that *require* an
  attacking target, not a rider conditioned on attacking.
- **Rise of the Deathbringer's sweep is judged blind:** until-end-of-turn
  PumpPT scores at the no-change baseline (`action_outcome_is_temporary` /
  `contains_temporary_leaf`, ~22655 / ~22838), so lethal −3/−3 on either
  board is invisible; 5 of 29 sweeps killed no enemy, 5 killed more of ours
  (`tr_ub/2398c7ef51e1a4cb_0_0_116` T14). The same blindness likely touches
  every lethal −X/−X (Last Gasp is aimed right only via the target path).
- **Stacking a second answer on our own pending target:** 22 times in 240
  games (Multiply by Zero, then Unsummon on the same creature; the first
  fizzles). No check that our unresolved spell already answers the target.
- **Instant removal at sorcery speed:** Last Gasp / Multiply by Zero aimed
  right (225 / 225) but > 90 % cast in our main phase, 2 / 225 in combat.
- Terminal Criticism: half its casts hit a Jace token; narrow in this field
  (probably a fair rating). Icy Reception: fine.

**Other disagreements to read** (played rating vs 17lands GIH, colour-adjusted;
from the `fra_pool_report.html` data, cards with ≥ 500 GIH games):
- **Tempo / bounce, bots underrate:** Unsummon −4.1 (GIH 57.6), Fatehold Charm
  −4.2 (open issue), Icy Reception −1.5, Teyo −0.8. Bounce is probably cast
  for no gain (own-side or a token-less target at the wrong time).
- **Counters, bots underrate:** Countersculpt −1.4, Theorix Charm −2.3 —
  the known hold/counter gap.
- **Cheap instant removal, bots underrate:** Last Gasp −0.5, Multiply by Zero
  −0.8, Prophesied End −1.8 (cast outside combat, giving a card?). Card code
  for all three checked and correct.
- **Paradox Shaper −3.4, Fblthp ×2 ≈0 (GIH 60.2)** — read why.

**Planeswalker / overrated audit (2026-11-26, traces in `.ladder/gaps/c/`).**
All ten cards' code matches Oracle.
- **Loyalty targeting is single-shot (Chandra, Torch of Defiance +0.9):**
  first activation −3 in 62 / 71 casts; 21 of 74 −3s (28 %) went into a
  creature with toughness ≥ 5 and killed nothing (`tr_RW/122aae0350556b91_0_0_55`
  T10: 4 damage into a 4/5 beside a killable 2/3 and 3/3; Chandra died T11).
  `auto_target_for_ability` (`game/effects/targeting.rs:39`) offers the
  biggest creature with no lethality check, and `pick_loyalty_ability`
  (bot.rs ~13818, cash-out at ~13905) then forces the minus. +1 mana never
  used; 39 / 71 Chandras activated once and died. Hits every damage / removal
  minus in the catalog.
- **Jace's Machinations at sorcery speed:** 131 / 136 casts in its owner's
  main phase, zero instant-speed loyalty activations — the card's point is
  lost. The other Jace-token cards are played sanely (the token draws 1–2 and
  dies); their gap to humans looks like valuation, not a misplay.
- **Refuted (no defect):** Thopter / Saheeli fliers (only 3 of 1,248 Thopter
  attacks unblocked while a profitable block sat idle — the value is
  evasion); Thalia (the tax bites: 10.7 % vs 3.7 % of turns holding a
  taxed-out spell); Warrior's Blades (ETB kills 61 / 85, equips sensibly);
  Way of the Wildspeaker / Warlord (granted −4 used first, sane). Their high
  sim ratings are the sim's general taste for removal and evasion.

**Auction-pool audit (2026-11-28, traces in `.ladder/e2e/won/audit/`; 1,800
games + 400 with `CRAB_SNAP_GY=1` graveyards).** All ten won cards' code
matches Oracle. Removal aims and Twisted Fates' player slot are right
(454 / 454 on our side). **Fixed the same day behind `rating_fixes` bits
(off by default, adoption owed): the won deck +0.89 ±0.36 paired over
16,000 games (`.ladder/e2e/won/fix/`; hero `net67-fixes+rf:all` vs the
seven older bits, field on the older bits).**
- **`RF_GRAVEYARD` (`graveyard`) — Gallia, Tragic Host's exile cost** is
  engine-picked (`auto_pick_lowest_cmc_gy`); lowest mana value took Guiding
  Hydra (an X card is MV 1 in the yard) 25 of the 28 times it was there. The
  seat flag `Player::gy_value_picks` ranks by `card_ratings`, keeping X
  cards and cards with a graveyard ability: Hydra exiled 0 of 30+ after.
- **`RF_GRAVEYARD` — Theoretical Necromancer never took an X creature**
  (Hydra passed over 28 / 29; the auto-pick tracks mana value).
  `best_own_graveyard_return` takes the best-rated legal card: Hydra 41 / 41.
- **`RF_AIM` — Terminal Criticism on our own Theorix Metamage** for 1 life
  (`tr_main/5e6d83b9659e658f_1_1_559` action 524, 1 of 370 casts).
  `pick_defensive_removal_scored` aims every instant at our own creatures
  too (for tricks) and the combat sim liked it; removal at our own is now
  dropped (`cast_misaimed_at_own`). Why the sim scored it up is unread.
- **`RF_MODE_HOLD` (`modehold`) — Surgical Precision cycled early** (draw
  mode 373 / 673, half by our third turn). The no-target mode of a modal
  removal spell is held with two other spells in hand and a land in hand or
  five in play: draws by turn 5 went 30 -> 4 in 400 games, destroys 62 -> 84.
- **Not a gap — Gallia in our own main phase** (332 / 378): she enters
  tapped either way and attacks the same turn; a hold for the opponent's end
  step halved her activations (109 -> 51) and was removed.
- **Second pass the same day (the other 17 deck cards; all match Oracle).
  Two more bits, off by default: +0.55 ±0.15 paired over 16,000 games on top
  of the nine (`.ladder/e2e/won/fix2/`).**
  - **`RF_WHIFF` (`whiff`) — Break Under Pressure at an empty board** for
    2 life (12 / 153 casts, all in our second main); `sacrifice_whiffs`
    drops a targeted edict whose player has nothing to sacrifice: 0 after
    (the 2 left sacrificed a planeswalker).
  - **`RF_WHIFF` — Guiding Hydra reanimated as a 1/0** (Rewrite Regrets 4,
    Liliana the Repentant's one exhaust 3). `reanimation_whiffs` re-aims at
    the best card that survives or skips: 0 after.
  - **`RF_BLOCK_COVER` (`cover`) — the block menu never reassigns greedy's
    blockers**, so the lone flier blocked a ground attacker and a lethal
    flier came through with idle ground bodies (`fx_main/6ec71ab8..._0_0_34`
    T19); about 8 of 400 games ended that way, either seat. The chump
    generator also offers ground-blocks-flier pairs (illegal, dropped by the
    sim). `lethal_cover_candidates` adds a from-nothing cover when greedy
    dies. It ignores trample when judging survival (the sim prices it).
  - **Liliana the Faultless let modal removal through** (asked by the
    user): she answered 10 of 20 removal spells she could have, always the
    right target; 6 of the 9 misses were Surgical Precision, because
    `keyword_shield::threat` read the whole `ChooseMode` and not the mode
    cast. Fixed under `RF_DUEL_SHIELD` (pod path unchanged), test extended;
    not re-measured. Without `shield` the duel bot never activates her.
    It also never kept a card for the discard: with her out the last card
    in hand went down as a seventh-plus land 104 times and 17 removal spells
    passed for want of a discard. `holds_last_card_for_shield` (same bit)
    keeps a surplus land that is the last card, at six lands with something
    to protect. Also read now (duel path): "up to N targets" wrappers
    (Awaken the Inferno) and an opponent's Aura (Infinite Coursework).
    600 traced games, both seats `rf:all` (`.ladder/e2e/won/lil/`):
    answered when able 8 / 13 -> 16 / 17 (the miss saved a token, by
    design); unanswered only for an empty hand 12 -> 6; last card played as
    a surplus land 94 -> 20. Win-rate effect not measured.
  - Leads, not built: Tomik, Orzhov Lawmage's "{T}: creature with a +1/+1
    counter gains flying" is never activated (0 in 400 games); the Jace
    token takes -1 surveil 870 times to -3 draw 121.
  - Clean: land drops (0 missed of 2,629), mana use, landcycling, Hydra's X
    and combat trigger, Graft Surgeon's counters, Mabel / Aspirant targets,
    removal aims, no missed lethal attack.
- Known gaps seen again: instant removal in our main phase (Your Fate Ends
  Here 442 / 494, Terminal Criticism 283 / 370). Loot, the Nexus attacks as a
  2/1 on 21 % of its turns and taps for mana on 28 %.
- Fine: Generous Revival (skips a 2/1 Hydra when anything else is there, 56
  of 56), Twisted Fates, Massacre Girl, Return to the Light Realms.

**Full-set FRA bot audit (2026-11-29, `.ladder/e2e/won/setaudit/`: 3,000
random-pool sealed games, both seats `net67-fixes+rf:all`, snapshots now
carry `oth [...]` noncreature permanents and `c:` counters under
`CRAB_SNAP_GY=1`; `tq.py` queries, five agents x 56 cards). Fixed the same
day behind four new `rating_fixes` bits (off by default, adoption owed):
`trigmode` (bot seats pick their modal trigger's mode; engine fallback avoids
a hostile mode on our own), `polarity` (final-action guard on hostile effects
at our own / pump or untap at theirs, trigger-target trim, vestigial modal
target, team pump with no team), `abilities` (after-block / pre-block combat
ability sim scored with end-of-turn effects expired, Sower hand destroy, Lyra
out of the post-combat sink, end-step untap, Emrakul hand ramp), `picks`
(rummage fodder, tutor spell over basic, creature type by outcome, Chandra -X
cap, targetless "up to one", Gallia duplicate return, Pia empty search, ETB
discard land hold, copy-next with nothing to copy, X under ETB suppression,
no-ETB self-bounce). `value_is_non_negative` sign fix is unflagged (golden
traces unchanged). Re-traced 3,000 games (`tr6`, `verify.py`): Arbiter
own-target 73 -> 3, Yuriko 24 -> 0, Insurgent 10 -> 4, Cryotheory 21 -> 1, Icy
Reception 12 -> 0, Coursework 12 -> 4, Tethermage at theirs 58 -> 0, Volume
rummage over our own spell 237 -> 1, Demon basic 106 -> 0, Gallia duplicate 5
-> 0, Pia empty 2 -> 0, Lyra post-combat 36 -> 0 (36 before damage), Chandra
X>=3 10 -> 0, Tam targetless 0 -> 184; Gecko 117, Pegasus 474, Sower 129,
Hapatra 59, Emrakul 35 activations (were 0). Gate (`.ladder/rf3/`, h2h vs the
eleven bits, 125 x 48 decks): bundle FRA 53.2 / 53.0 / 52.8 / 52.4, SOS 49.9 /
50.4, cube 50.9 / 50.6; every bit alone >= 49.9. Won W/B deck gauntlet +0.36
±0.30 (its cards barely touch the new code). Below, the audit as found:**
Two systemic causes:
- *Bot modal ETB triggers with a targeted mode take mode 0*:
  `trigger_mode_to_ask` needs `manual_mana`, so `pick_trigger_mode` asks the
  AutoDecider. Archive Arbiter destroys its own Lotus / Jace / Way (70 / 418,
  68 with gain-4 the right mode); Yuriko, Hope from the Shadows never surveils
  (0 / 39) and shrinks its own creatures (26 / 39). `decline_self_hostile_mode`
  only falls back to a `Noop` mode.
- *`value_is_non_negative` reads `Times(Const(-1), X)` as non-negative*
  (`query.rs`), so -X pumps prefer friendly targets (Yuriko; ~38 catalog uses).
Per-card (misses / chances; scripts in `scratch_1..5/`):
- Never used in duels: Wrecking Gecko pump (`lethal_pump::self_pump` misses
  `Seq[pump, trample]`; 18 lethal unblocked spots), Shatterwing Pegasus team
  pump (`team_combat` Commander-only), Sureshot Sower hand ability
  (`channel::pick_hand_ability`), Eardrum Rattler / Afterthought Sentry /
  Bloombrute evasion (Commander-only, ablated before), Emrakul hand ramp,
  Hapatra untap.
- Hostile effect at own permanent: Budding Insurgent (7 / 126; no polarity
  guard on `ActivateAbility`), Divining Duelist taps itself (97 / 548),
  Rampart Hunter pump on theirs (52 / 679, 6 pre-combat), Infinite Coursework
  11, Icy Reception 12, Cryotheory Adept gy stun 19.
- Pump instants on the opponent's attacker at their EndCombat (Tethermage's
  Advantage 52 / 58, Charge the Sanctum 40, Academic Ascent 13 before damage);
  source not located.
- Murmuring Volume rummages the last payable spell (153 / 316), often while
  our own spell is on the stack (`pick_card_draw_ability` ignores
  `discard_cost`).
- Curse-Marred Demon tutors a basic 106 / 106 (`rank_library_search`).
- Lyra, Tolarian Archangel draw ability only after combat (36 / 36 wasted;
  `generic_sink::ability_is_temporary` misses `GrantTriggeredAbility` EOT).
- Chandra, Chill of Compliance -X spends all loyalty (13 / 53 kill her).
- Kindred Judgment names our type, not the best net trade (11 / 76).
- Tam's Resistance never cast targetless (`if t.is_none() { continue; }`
  drops `OptionalTargets{min:0}` slot-0 spells).
- Gallia gy return with a Gallia in play (7 / 187; legend penalty cast-only).
- Small: Pia's empty search discard, Tether Technician surplus land drop
  (20 / 543), Way of the Cryomancer -3 with nothing to copy, ETBs under own
  Karn Argent Defender, Rescue Girl bounces no-ETB creatures.
- Tooling: the census `prep` column read `card_id` only (fixed in `tq.py`).

**Round-2 audit (2026-11-29, same 3,000 games, `setaudit/BRIEF2.md`, four
lens agents: wasted actions, choices, timing, regressions; `verify2.py`
tr6 -> tr7).** Fixed, all uncommitted:
- Engine, unflagged: CR 509.1 — duels hand the declare blockers step's first
  priority to the defender, whose pass is a no-block declaration
  (`GameState::defender_declares_first`); the attacker had priority before
  blocks (Undulating Witness +1/-1 pre-block 337 -> 0, Battlecarver 52 -> 1).
  Golden traces re-blessed: one action fewer per blocked combat, winners
  and turns unchanged. An optional off-board trigger target asks `min: 0`
  and accepts `Cards([])` (Afterthought Sentry exiled its own graveyard card
  86 -> 0). Five "any target" damage cards wore `R::Any` (Ajani's Anguish hit
  lands): `any_target()`.
- Round-1 over-reach, fixed in place: `pick_exiled_bomb_cast` (Emrakul exiled
  for ramp, never cast: 0 -> 6 casts of 35, the rest never reached 10
  mana); Sureshot Sower not in our own upkeep/draw and leaves the cheapest
  castable spell's mana (own upkeep/draw 112 -> 0); `rummage_has_fodder`
  judges the card the engine would discard under the cost's filter
  (Solitary Cell); `bounces_own_for_nothing` exempts prepared /
  enters-with-counters bodies and shed counters/Auras; polarity flags a
  lasting counter on theirs (Yoshimaru 6 -> 1).
- New bits: `gang` (trick reads all blockers together: tricks on gang-blocked
  attackers 126 -> 277; no repeat keyword buys / won-fight pumps, Sentry
  140 -> 105 activations; team pump not after damage, Charge the Sanctum
  20 -> 0), `payoffs` (Tether Technician pitches only for a kill / lethal /
  surplus land: discards 445 -> 316; Winter into an empty board 7 -> 0;
  opponent graveyard picks ranked; X=0 re-sizes barred, Ajani's Anguish X=0
  7 -> 0; forced discard keeps a needed land; bot mode picks skip fruitless
  modes), `tempo` (leftover sorcery-speed cast after a flash hold; counter
  threat prices planeswalkers, reanimation and duel sweepers).
- Gate (`.ladder/rf4/summary.txt`, 125 x 48, each bit on the fifteen vs
  fifteen): gang 50.0-50.1 everywhere; payoffs FRA 50.2-50.3, SOS 50.2,
  cube 49.9; tempo exactly 50.0 in every cell (every pair split: it never
  changed a ladder game — unread why, the hold branch or the counter path
  may not be reached by the `fixes` pilot); bundle FRA 50.4/50.2/50.4/50.2,
  SOS 50.2/50.2, cube 50.0/49.9. 15 vs 11 on the new binary: FRA
  53.2/53.2/52.8/52.5, SOS 50.2/50.6, cube 50.7/50.6. Won W/B deck, 18 bits
  vs 11: +0.07 +-0.34.
- ADOPTED 2026-11-29 (user's call): `with_fra_fixes` carries `RF_ADOPTED`
  = every bit but `tempo` (17), so every `fra-fixes` / `net67-fixes` pilot
  (client Sealed/Cube, lobby) plays them. bot_ladder FRA: `fra-fixes` vs
  `fixes+rf:none` 56.0 / 56.3 (s43 / s97); vs the explicit 17-bit mask 50.0
  (identical games). `+rf:<names>` still sets an exact mask; `+rf:none` and
  `EvalWeights::fra_fixes_pre_rf()` are the pre-adoption profile (the bit
  tests' baseline). `tempo` stays off until someone finds why it never fires.
  Owed: the FRA champion net was trained under the pre-adoption pilot.
- Not done: Ferocity of the Hunt (flash Aura) at instant speed — no
  instant-speed Aura picker, so holding it would strand it; Archive Arbiter
  gaining life over destroying a noncreature permanent at 12+ life (21 of
  140) is a watch item; Fblthp X above the deck's basic names.

### x20 results to act on (2026-12-02, ML_NOTES "x20")

- **Ensemble value leaf is a CANDIDATE** (51.5 / 50.7 vs fra-champion, FRA
  search). Owed: the move latency at 4x leaf cost, then the user's call on the
  client pilot. A cheaper route is distilling the 4 nets into one.
- Fine-tune / lr 3e-4 retrains: closed, not adopted (scored +0.13 / -0.47,
  search 49.5).
- `--bucket 8` is ~20 % faster on fixed data at equal AUC. It is unproven in a
  self-play round.

### Owed gates from the 2026-12-20 idea sweep (PERF "Outcomes, 2026-12-20")
- **V8 — CLOSED 2026-12-21 (`.ladder/x53`):** `-ca1` pooled 48.15, `-ca2` 49.1 (FRA 48.5), both fail the pre-registered no-loss rule; the blunder set did not see it. Flag `-ca<N>` stays off. PERF (V8).
- **V9 — one ensemble member per rollout.** Census (`CRAB_ENSEMBLE_CENSUS`, FRA 48 games): the alt pick differs on 2.97 % of decisions (134 / 4,510). Leaf is 5.8 % of search CPU (PERF), so the prize is ≤ ~4.2 %: gate V8 first.
- Gate tooling now in `bot_ladder`: `--pin-search` (per-game SEARCH seed — V12 showed the remaining nondeterminism was the search RNG), `--stop-chunk N`, curtailment stop, `--ledger FILE` (per-pair JSON lines + binary/env header) and `scripts/ledger_replay.py` to replay a stopping rule offline.

### Training-speed ideas that need a training run (2026-12-21) — each waits for the user's go-ahead
**Since x57 a FRA leaf run is learner-bound** (PGO actors idle 73 % of the time at four drivers, GPU at 100 %; ML_NOTES
x57), so the learner items lead and the actor items are parked. Recipe H's actors play `EvalWeights::default()`, so the game
stream does not depend on the student (teachers only weight rows, `--teacher-alpha 0`). The no-training half of this
list (actor census, an exact cheaper attack picker, hot/cold ordering, PGO gate binaries, an offline gate proxy) is
being worked in PERF / ML_NOTES.
- **One actor stream for all four members: BUILT, FAILED x58** (`--member-seeds`; four nets in 490 s, was ~965 s; pooled
  48.75 +- 1.30 vs `.ladder/x57/nets_Q_s*`, bar 49.5). Not adopted; the flag stays opt-in.
- **Shared stream on 125k games at half the steps a game: ADOPTED 2026-12-22** for sets of FRA nets (x59b, pooled 50.45
  +- 1.26 vs `.ladder/x57/nets_Q_s*`; ~600 s for four on a free GPU, projected, was ~965 s): `scripts/train_fra_leaf.sh
  OUT 43,97,151,199`. **For experiments, not for client nets:** x60 put them at 49.35 +- 1.37 vs EV9, the client leaf
  (bar 49.5, one cell 48.2; ML_NOTES x60).
- **A budget for nets that ship.** x60 leaves this open. The cheapest candidate is the same shared stream at 250k games
  (EV9's games a member; ~20 min for four at x59b's rate), gated vs EV9 at the no-loss bar.
- **Stack the four members into one batched forward / backward: BUILT, NOT FASTER, reverted** (ML_NOTES x63; code in
  65deed652). Same nets up to rounding, 20.5 ms a step of four against 19.3 as threads. The step's cost is rows through
  kernels, not launches, so batching members has nothing to save. TF32 matmuls are closed (x20 prelude: no gain).
- **The card embedding's one-hot matmul, ~13 % of the learner's GPU time by a trace (x63), untried.** Its forward can be a
  lookup, and candle computes a gradient for the one-hot itself that nothing reads (`Op::Matmul` in
  `vendor/candle-core/src/backprop.rs` never checks whether an operand is tracked). Should be bit-identical: check with
  a fixed-shard run, time with `--bench-learner`. No training run needed.
- DONE x57: gates on `scripts/pgo_gate_build.sh` binaries (~1.5x on a real gate); the PGO + order cuda trainer
  (`.ladder/x57/build.sh`: `PGO_CARGO_ARGS` / `LAYOUT_CARGO_ARGS="--features cuda"`), shards byte-identical.
- **Actor thread layout: parked** (actors are idle 73 % of the time). Fewer actors per driver may free cores at no cost.
- **Snapshot / branch-off ensembles.** The four members from one run: snapshots across cosine restarts, or one trunk
  to ~50 % then four seeds. 2-4x on the ensemble. Risk: member diversity is the ensemble's gain. Gate vs EV9 at x41's bar.
- **Warm start as a cost cut.** x20's fine-tune from the champion scored +0.13 against a +1.0 *improvement* bar; as a
  speed change it only has to not lose: FT at 1/4 and 1/2 budget vs a fresh full-budget net, no-loss bar.
- **The budget curve: 62.5k PASSED x57, barely** (pooled 49.55 +- 1.34, bar 49.5). Settled by x59b: 125k shared games at half the steps, faster and no weaker.
- **A full-size saved row corpus per encoder version**, so recipe screens run learner-only (x20: small fixed shards
  overfit and mislead, so full size only; a 1M-row shard was ~19 GB in memory; size the on-disk format first).
- **Factorial gate cells (V13)** for screening several recipe changes in one cell (gate infrastructure; check on the
  rf4 bits against their archived one-flag cells first).

### Gate early stopping: `bot_ladder --stop-bar P` (2026-12-01)
Haybittle-Peto stopping for pass/fail gates. Chunks run round-robin across
archetypes; at each complete round the paired estimate over the longest
finished prefix is tested, and new chunks stop once it is `--stop-z` (3.0)
SEs from P, after `--stop-min-frac` (0.25) of the queue. The report covers
the prefix. Plain runs are untouched (old job order). Validated in
`.ladder/sprt`: the combat FRA s43 cell stopped at 97/336 chunks on 52.8 %
(full run 52.3, same verdict). The combat cube s43 cell (50.0, near the bar)
never stopped and matched a plain run exactly. Scored pilots finish cells in
seconds anyway; the saving is on search/net pilots (1-4 h a cell). Name P in
the gate script before the run. ⚠ Since the 2026-11-30 split, `mana` is the
hybrid mulligan only: it never fires on cube (exactly 50.0, all splits), and
the `rf6` binary's 49.2 was the pre-split bundle.

### The net chooses every move (2026-11-25, the user's direction)
No heuristic picks a move, rollouts included, batched to pay for it. Plan
and Phase 0 are in ML_NOTES "The net chooses every move". Phase 0 found
that a net-played move is 51 % move-list building (~100 trial applications
a decision in `decision_menu::accepts`) and 43 % forward. Batching alone is
<= 1.75x, so Phase 1 is a cheap legal-move list plus one-forward scoring
(the action head, which `nets/policy-champion` lacks). Policy-played
rollouts are 19x uniform ones today. Phase 1 part 1 (0d70bdd45): the list
is −27 %, and there is a root-only action head (one forward a decision). The
2026-11-25 root-only gate is NOT adopted: SOS 49.6 is level, FRA ~47.0, and
blunders 66/75 vs 69/75 (it loses aim items). Next: FRA actors, a
target-owner role, or a hybrid with successor re-scoring of the top few.
See ML_NOTES "Phase 1 gate".

Round 88 follow-ups:
- `-ia` re-gate on the fixed binary (8f5ceceda): DONE 2026-12-03 (x21), NOT a
  candidate (pooled 50.43 < 50.5; save-the-answer items still fail);
- `-hc-sv-rs-kx` ADOPTED 2026-11-25 (`with_audit_fixes`); `-rp` alone loses
  `real_counter_112`, so it is unexplained and off;
- an SOS-only value slot for `nets_r88_R2_s97` (fails plain-card blunder
  items as the all-format champion);
- the engine accepts a repeated empty `DeclareAttackers` in one step (the
  `-ia` loop's enabler).

### One net for every mode, Commander included (2026-09-28)
The plan, its gates and per-step code locations are ML_NOTES "One net for every
mode". Step 1 (the table net, `server::encode_table`, `server::card_tokens`,
parity in both crates) is built and untrained; next is step 2, the any-seat
recorder and mode mixer. No training run without the user's go-ahead.

### Instant-Speed Responses
`pick_stack_response` counters an opponent's spell that targets the bot or its
permanents, or costs 3+ — cheapest affordable counter first, `would_accept`
dry-run as the final gate (so Spell Snare's MV filter etc. are honored).
Future: respond with removal/protection instants, not just counters;
race-aware "is this worth a card" valuation. `buff_2for1` (kill the creature
under the opponent's own pump, round 43) is built and zero-incidence in bot
mirrors — human-facing, default off.

### Sacrifice Prioritisation
Forced sacrifices sort candidates tokens first, then lowest CMC, then lowest
power, inside `Effect::Sacrifice` (edicts and activated-ability costs alike).
Future: respect "you may sacrifice" optionality (skip when the cheapest
candidate is worth more than the payoff).

### Planeswalker Targeting
The bot redirects attackers at an opponent's planeswalker when total
attacking power can finish it in one swing, smallest power first (`b34a23a`).
`walker_chip` (round 43: one declaration at the lowest-loyalty unfinishable
walker, sims judge it) is zero-incidence in the walker-free sealed pools and
stays default off on the strength of the recorded ten-turn-ultimate loss.
Still open: the inverse case (a low-loyalty walker not worth committing
trample beaters to).

### Smarter Mana Rock Usage
The bot taps mana rocks eagerly before knowing what it wants to cast. A "plan
this turn's spending first" pass before mana-ability activation would avoid
tapping a Sol Ring with nothing to cast.

### Encoder / net follow-ups — moved to `ML_NOTES.md`
In `ML_NOTES.md` → "Encoder and net follow-ups (moved from TODO, 2026-08-23)":
the belief-head recall diagnostic, the encoder-v7 gap list, the feature-occupancy
precondition and the next-round candidates. The static-anthem P/T hole named there
is closed: the encoder reads computed power and toughness (`computed_permanent_on`).

### Multiple Difficulty Levels
- Easy: current random bot
- Medium: rule-based heuristics (responsive countering, threat assessment)
- Hard: Monte-Carlo tree search or minimax over the simplified game state

---

## Infrastructure / Dev

### Engine test coverage — the old gap list is stale, and the real finding is a ratio

The old priority gaps (combat, the layer system, stack ordering) are closed:
`core_rules` carries combat tests in `combat_keywords.rs`, CR 613 / layer /
timestamp tests, and `golden_trace.rs` compares whole games action for action
(the only thing that catches a reordered iteration).

Open is the pure-data sweep (`scripts/find_data_tests.sh`; see Standing index
7b): fold card-shape echo tests into one table-driven audit per set. Don't
justify it on build time — the suite's rebuild is dominated by relinking the
integration binaries (PERF "Build time"); it is maintenance shape only.

### Card Correctness CI
`scripts/verify_cards.py` (with its Scryfall cache) verifies CMC, P/T, types,
and keywords. Wire it as a CI step against `scripts/.scryfall_cache.json` (no
network) to catch regressions when catalog entries change.

### Bot vs. Bot Simulation
Automate a "run 1 000 cube games bot vs. bot, report win rates by colour pair"
script — catches degenerate card interactions and unbalanced pools without
manual play.

### Replay / Game Log Export
**A corpus to analyse: `corpora/fra-sealed-2026-12-22/`** (`ANALYSIS.md` is the brief, `scripts/corpus.py` the reader): 200 FRA sealed pools and decks, 600 games
between them by the client's bot, as text logs and replayable records. Records are tied to the engine that wrote them, so
check them first on a new checkout: `bot_ladder --replay DIR`. `bot_ladder --corpus DIR` makes another.

A replay file format (sequence of `(action, resulting_state_hash)`) would
enable post-game review and deterministic bug reproduction. Partly there:
`CRAB_REPLAY_DIR` (`server/replay.rs`) logs the event stream per match (v2
files carry first-appearance card names, since wire events hold only ids), and
`scripts/replay_scan.py DIR` reports over a directory of them.
`CRAB_DECISION_LOG` (`server/decision_log.rs`) logs every human action beside
what the heuristic bot would have done — one JSONL line per decision with an
`agree` flag and a disagreement tally; sort by `agree:false` to debug the bot.
The client's replay viewer (2026-12-23, `docs/CLIENT_BACKLOG.md` "Replays")
plays `server::game_record`'s action records, or the views it saw of a server's
match. Still open: state-hash checkpoints for deterministic reproduction. A
record from another version of the engine is played as far as its actions still
apply, and the viewer says so.

### Scryfall Art Pre-fetch CLI
`all_cube_cards()` drives the in-game prefetch, but there is no standalone CLI
to warm the asset cache. A `cargo run --bin prefetch_art` that downloads
missing Scryfall images to the local cache would speed up first-session loads.

### WASM / Web Build
`Cargo.toml` already has a `wasm-release` profile. Completing the web build
(removing native-only dependencies, adding a WASM server bridge) would make the
game playable in a browser without installation.

---

## Formats

### Commander + Two-Headed Giant — what the phased rollout left open

Phases A–N shipped (FEATURE_ROADMAP's "Commander status" is the map). Open:
- **CR 805 residue** (the option itself shipped, `game/shared_turn.rs`): an effect controlling a player controls their
  team (805.8); the client reads `active_player == your_seat` (focus, input, auto-advance, phase), so a human teammate
  would see the shared turn as an opponent's. No lobby offers 2HG; `CRAB_POD_VARIANT=2hg|archenemy` plays it.

### Draft / Sealed / Brawl
- Draft: 8-player pods, against bots and online with 2 to 4 players
  (`draft.rs`, `server/draft_table.rs`).
- Sealed: six packs per player and a deck built from them, the same two ways
  (`--decks sealed` in the tools). Best of three since 2026-12-23.
- Brawl is gated beside Commander by `apply_format`.

---

## Card Implementations (high-priority unblocked cards)

Every row of the old table (cube / demo-deck cards needing only existing
primitives) has shipped; git history has the per-card detail.

## Simulation throughput

`PERF.md` is the record. Two structural facts the rest of this file leans on:

- The heavy zones (battlefield / stack / exile / per-player library, hand,
  graveyard, command, sideboard / continuous_effects) are `CowBox`-wrapped
  (`crate::cow`), so a `GameState::clone` — probe, probe template,
  `evaluate_action_outcome`, the `perform_action` checkpoint — is reference
  bumps plus the zones the action mutates. **Any `&mut` access unshares,
  including an `iter_mut` used read-only or a write that changes nothing.**
- An actor's per-game work is not all simulation: `selfplay_train`'s
  `actor_loop` builds sealed pools and decks per game (32 candidate builds a
  side under `--deck-judge`); `cube::card_def` memoizes `CardFactory ->
  CardDefinition`. Measure deck work with `bot_ladder --decks sealed --games
  1`, which plays no games.

Remaining scaling levers that are not engine instructions: the racing schedule
(`racing_rounds` + small `games_per_pairing`); the deck builder's residual
((-39) in PERF); and, if ever needed, early adjudication of stalled games via
`eval_material`.
