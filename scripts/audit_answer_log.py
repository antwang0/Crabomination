#!/usr/bin/env python3
"""Which asking arms can leave `scratch.resolution_answer_log` behind.

The channel is per-resolution: an arm that asks more than one question suspends,
the seat's answer is appended, the arm re-runs and each ask replays its slot by
`cursor`. Every arm is supposed to `clear_answer_log()` once its last ask is in;
one that returns without doing so leaves its answers for the next arm to replay
(ENGINE_BACKLOG's tenth and eleventh finds).

`resolve_effect_into` now drops the channel at the outermost exit, so a leak
cannot cross into the next *resolution* — but inside one resolution (a `Seq` of
two asking arms, or an arm and the nested resolution it runs) the per-arm clear
is still the only guard. This is the static half of that check; the runtime half
is `CRAB_ANSWER_LOG=warn|strict` on a debug build, which names the card.

Per `let mut cursor = 0` block: the asks it makes, whether it clears, and the
completing paths that can leave the channel dirty —

  NO-CLEAR  the arm never clears at all (Menacing Ogre, Phyrexian Splicer)
  ERR?      a `?` propagates a `GameError` past an ask, which no arm clears on
  RET       some other early return past the ask with no clear before it
  PRE       a MUTATION before the arm's first ask — the re-run repeats it, so a
            suspending seat pays, flips or destroys twice
  MID       a MUTATION inside the LOOP that asks, which is the same defect one
            level in: each suspend repeats every earlier iteration's mutation
            (Fade Away charged the first seat once per later seat's suspend;
            `MayPayRepeatedly` re-pays quadratically; `CoinFlipDestroyLoop`
            re-rolls its coin). The fix is two passes — ask everyone, then
            mutate; ENGINE_BACKLOG has the recipe and the per-arm list

The suspend path (the `None` / `else` arm of an ask, a few lines below it) is
NOT a leak — the log is the resume's replay — and is filtered out, which is why
the runtime half is the authority: this one trades a false negative there for a
readable list. The two `ERR?` rows are listed, not fixed per arm — the net at the
resolution's exit is what makes an unwind harmless, for all 63 arms at once.

Reading at the **nineteenth** pass (2026-09-13): **76 cursor blocks, 71 with
asks, 7 suspicious.** It was 69 / 7 at the seventeenth and 71 / 8 at the
eighteenth (and 63 / 10 before that, with 11 MID before the worked example);
the two arms and the row between the seventeenth and eighteenth readings are
`ExileUntilDuplicateName`, explained below.

⚠ **8 -> 7 is `TradeSecrets` leaving the list, and the quoted 8 had gone stale
before anyone noticed** — which is the failure mode a quoted count exists to
prevent, so re-read it rather than trusting the prose. Its two MIDs were its
draws; the arm no longer puts them between the ask and the clear. Verified on
both sides of the fan-out commit (`origin` tip and this one read 76 / 71 / 7),
so it is not that commit's doing.

Every remaining row is explained, which is the point of quoting the number:

  * four MIDs (`OtherPlayerMayPayToCounter`, `PlayersMayAccept`,
    `AnyPlayerMayExileFromGraveyard`, `AnyPlayerMayAccept`) are TAIL CALLS that
    `return` out of the loop, so nothing they mutate precedes a later ask;
  * `CoinFlipDestroyLoop`'s PRE and MID are terminal `break`s, and its flip and
    repeat cost are carried across the suspend instead (`flip_one_coin_logged`
    plus `answer_already_acted_on`) — the static walk cannot see either;
  * (`TradeSecrets` was here for its two MID draws — what the ask is ABOUT, so
    they could not move after it, the arm skipping the rounds its channel says
    are already performed. It no longer reads suspicious; kept as a line rather
    than deleted because the shape is the one `ExileUntilDuplicateName` below
    still has, and a reader who meets that one should know it had a sibling);
  * `ExileUntilDuplicateName`'s PRE and MID are the same shape one card over
    (Tainted Pact): the exile IS what the ask is about, so it cannot move after
    it. Its "exiled this way" set is read back off the zone (`exiled_with =
    source`) rather than from a local `Vec`, and the round accounting is
    `TradeSecrets`' — one logged answer is one round already performed;
  * the one ERR? is an unwind, which the net at the resolution's exit makes
    harmless for all 69 arms at once.

So a NEW row is the signal, not the count.

**Reading 2026-10-29 (every module under `game/`, not `effects/mod.rs` only):
200 cursor blocks, 196 with asks, 13 suspicious, and no NO-CLEAR.** The widened
walk found `AnyPlayerMayPayLifeToCounterThis` (`punisher_counter.rs`) clearing on
neither path (a strict six-seat pod, seed 2810270). The new rows are explained:
`AnyPlayerMaySacrificeToTopdeckSource` and the punisher counter are terminal tail
calls; `GameOfChaosRound`'s PRE is its flip's life, carried like
`CoinFlipDestroyLoop`'s (`flip_one_coin_logged`); the two `RevealTopLand…` /
`LookTopLand…` MIDs are latent, because every shipped card is `who: You` (one ask).
A seat-looping use would need the two-pass split.

**Injection (eighteenth pass):** deleting `MayDoBy`'s `clear_answer_log()`
takes this suspicious count up by one (8 -> 9 then, 7 -> 8 now).

"""

import re
import sys

PATH = "crabomination/src/game/effects/mod.rs"
ASK = re.compile(
    r"\b(ask_seat_bool|ask_seat_amount|ask_seat_option|ask_seat_cards_logged"
    r"|ask_seat_cards|choose_up_to_cards|choose_exactly_cards|ask_ward_discards|ask_mana_sources"
    r"|ask_seat_target_logged|ask_seat_target_maybe_logged|choose_attach_host)\b"
)
CLEAR = re.compile(r"\bclear_answer_log\(\)")
LOOP = re.compile(r"^\s*(for |while |loop\s*\{|'[a-z_]+: loop)")
# A re-run repeats everything the arm did before the ask it suspended on, so a
# mutation there happens again — `MayPayRepeatedly` pays its mana between asks and
# re-pays once per suspend. These are the engine's own mutators, matched on the
# call and not on the receiver, so a helper that mutates through one of them is
# caught too.
MUTATE = re.compile(
    r"\b(move_card_to|destroy_permanent|adjust_life|adjust_life_applied|pay_mana_cost"
    r"|pay_mana_cost_with_picks|shuffle_library|draw_cards|draw_one|mill_cards"
    r"|add_counters|remove_counters|send_to_graveyard|exile_card|sacrifice_permanent"
    r"|tap_permanent|untap_permanent|run_effect|create_token|ante_top_card)\s*\("
)
DECL = re.compile(r"^(\s*)let mut cursor = 0")
FN = re.compile(r"\s*(?:pub(?:\((?:crate|super)\))?\s+)?(?:async\s+)?fn (\w+)")


ARM = re.compile(r"^\s*(?:\|\s*)?Effect::([A-Za-z0-9_]+)")
# The arms that reach an asking helper instead of asking inline; the helper name
# is not an `Effect` variant, so the walk up from its `cursor` stops at the `fn`.
HELPER_ARMS = {
    "run_destroy_each_unless_pays_life": ["DestroyEachUnlessPaysLife"],
    "run_discard_unless_put_on_top": [
        "DiscardUnlessPutCardOnTop",
        "SacrificeSourceUnlessSacrificeTotalPower",
    ],
    "run_each_unless_pays": ["ReturnEachUnlessPays", "SacrificeEachUnlessPays"],
    "run_look_top_may_bottom_all": ["LookTopMayBottomAllElse"],
    "run_pay_or_sacrifice_source": ["SacrificeSourceUnlessPay"],
    "run_separate_into_piles": ["SeparateIntoPiles"],
}


def log_arm_variants(lines):
    """Every `Effect` variant whose arm uses the answer log.

    `--variants` prints it as the Rust list that
    `core_rules::answer_log_nesting::no_shipped_card_nests_two_answer_log_arms`
    gates on: the log is one channel per resolution and `run_effect` recursion
    does not open a new one, so a card nesting two of these has its inner arm
    replay the outer's answers.
    """
    out = set()
    for i, l in enumerate(lines):
        if not DECL.match(l):
            continue
        for j in range(i - 1, max(0, i - 400), -1):
            m = ARM.match(lines[j])
            if m:
                out.add(m.group(1))
                break
            f = FN.match(lines[j])
            if f:
                out.update(HELPER_ARMS.get(f.group(1), []))
                break
    return sorted(out)


def enclosing_fn(lines):
    """Line -> enclosing fn name; `None` inside a `#[test]` fn (whose asks
    exercise the channel on purpose)."""
    out, cur = {}, None
    for i, l in enumerate(lines):
        m = FN.match(l)
        if m:
            is_test = any("#[test]" in lines[j] for j in range(max(0, i - 3), i))
            cur = None if is_test else m.group(1)
        out[i] = cur
    return out


def block_end(lines, start, indent):
    for j in range(start + 1, len(lines)):
        s = lines[j]
        if not s.strip():
            continue
        ind = len(s) - len(s.lstrip())
        if ind < indent:
            return j
    return len(lines)


def main():
    if "--variants" in sys.argv:
        names = log_arm_variants(open(PATH).read().split("\n"))
        print(f"    // {len(names)} arms, from scripts/audit_answer_log.py --variants")
        for n in names:
            print(f'        "{n}",')
        return
    # Every module under `game/`: arms that moved out of `effects/mod.rs`
    # (`punisher_counter.rs` leaked under a strict pod, seed 2810270) ask too.
    import glob
    rows = []
    for path in sorted(glob.glob("crabomination/src/game/**/*.rs", recursive=True)):
        scan(path, open(path).read().split("\n"), rows)
    asking = [r for r in rows if r[3] != "NO-ASK"]
    bad = [r for r in rows if r[3] == "NO-CLEAR" or r[6]]
    print(f"{len(rows)} cursor blocks, {len(asking)} with asks, {len(bad)} suspicious\n")
    for path, line, fn, status, nasks, nclears, risky in bad:
        print(f"{path}:{line}  fn {fn}  [{status}] asks={nasks} clears={nclears}")
        for rl, txt in risky[:6]:
            print(f"    ~{rl}: {txt}")
    inline_asks_without_clear()


def scan(path, lines, rows):
    fn_at = enclosing_fn(lines)
    for i, l in enumerate(lines):
        m = DECL.match(l)
        if not m or (fn_at[i] is None and "#[test]" in "\n".join(lines[max(0, i - 40) : i])):
            continue
        indent = len(m.group(1))
        end = block_end(lines, i, indent)
        body = lines[i:end]
        # A cursor declared inside an `else` branch clears on the first line
        # after it (Populate, Hideaway): count a clear just past the block.
        after = [s for s in lines[end : end + 6] if s.strip()][:3]
        cleared_after = any(CLEAR.search(s) for s in after)
        asks = [k for k, s in enumerate(body) if ASK.search(s)]
        clears = [k for k, s in enumerate(body) if CLEAR.search(s)]
        if not asks:
            rows.append((path, i + 1, fn_at[i], "NO-ASK", 0, 0, []))
            continue
        # Mutations BEFORE the first ask: the re-run repeats them.
        pre = [
            (i + 1 + k, body[k].strip()[:88])
            for k in range(asks[0])
            if MUTATE.search(body[k]) and not body[k].lstrip().startswith("//")
        ]
        risky = [(ln, "PRE   " + t) for ln, t in pre]
        # MID: the innermost loop enclosing the first ask, and any mutation in it
        # after that ask — every suspend re-runs the arm, so each earlier
        # iteration's mutation happens again.
        loop_at = None
        aind = len(body[asks[0]]) - len(body[asks[0]].lstrip())
        for j in range(asks[0] - 1, -1, -1):
            if LOOP.match(body[j]) and (len(body[j]) - len(body[j].lstrip())) < aind:
                loop_at = (j, len(body[j]) - len(body[j].lstrip()))
                break
        if loop_at is not None:
            j, li = loop_at
            stop = len(body)
            for k in range(j + 1, len(body)):
                t = body[k]
                if t.strip() and (len(t) - len(t.lstrip())) <= li:
                    stop = k
                    break
            risky += [
                (i + 1 + k, "MID   " + body[k].strip()[:88])
                for k in range(asks[0] + 1, stop)
                if MUTATE.search(body[k]) and not body[k].lstrip().startswith("//")
            ]
        for k in range(asks[0], len(body)):
            s = body[k]
            if k in asks:
                continue
            is_ret = re.search(r"\breturn\b", s) is not None
            is_try = re.search(r"\?;?\s*$", s.rstrip()) is not None
            if not (is_ret or is_try) or any(c <= k for c in clears):
                continue
            # An ask spans up to ~20 lines of arguments, so the window has to
            # reach back past them to see the `else {` / `None =>` that makes
            # this return the suspend path.
            near = [a for a in asks if 0 <= k - a <= 25]
            window = "\n".join(body[near[-1] : k + 1]) if near else ""
            if is_ret and near and re.search(r"None =>|else \{|let Some\(|suspend", window):
                continue  # the suspend path: the log IS the resume's replay
            risky.append((i + 1 + k, ("ERR? " if is_try else "RET  ") + s.strip()[:88]))
        rows.append((
            path, i + 1, fn_at[i], "ok" if clears or cleared_after else "NO-CLEAR", len(asks), len(clears), risky,
        ))


def inline_asks_without_clear():
    """An ask with an inline `&mut 0` cursor has no `let mut cursor` block for
    the walk above to see: `AddCountersUpTo` leaked that way (fuzzed strict pod
    193001). Every effects module; a clear within the next 45 lines passes."""
    import glob
    for f in sorted(glob.glob("crabomination/src/game/**/*.rs", recursive=True)):
        lines = open(f).read().split("\n")
        for i, l in enumerate(lines):
            if not ASK.search(l) or "&mut 0" not in "\n".join(lines[i : i + 3]):
                continue
            if not CLEAR.search("\n".join(lines[i : i + 45])):
                print(f"{f}:{i + 1}  [INLINE NO-CLEAR] {l.strip()[:80]}")


if __name__ == "__main__":
    main()
