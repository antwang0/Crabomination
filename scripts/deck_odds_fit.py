#!/usr/bin/env python3
"""Fit the deck odds model (`crabomination/src/deck_odds.rs`) to bot games.

`deck_odds_games` plays the games. A deck gets one score whoever it meets, and
its chance is `exp(score) / sum(exp(scores))` over the table. The score is what
its cards add, by name and by the words of their text, what its commanders add
on top of that, and its `dense` numbers with a bend or two in each. Fitted by
maximum likelihood with a penalty per kind of weight (L-BFGS); whoever sits
first may do better, so each seat has a weight of its own here, which the game
doesn't get.

One game in ten is held out. What is printed of those:
    loss      mean -log of the chance the winner had; `even` is a coin's
    first     how often the deck with the best chance won
    says/did  the chance decks were given and how often they won, in ten bins

Usage (needs numpy and scipy):
    python scripts/deck_odds_fit.py DIR [--out nets/deck-odds.json]
        [--unseen]   hold out the games with one stock commander in ten instead
        [--sweep 300/1e4/30/3e3/1 ...]  try these PENALTIES, and fit nothing else
"""
import argparse
import json
import zlib
from pathlib import Path

import numpy as np
import scipy.optimize
import scipy.sparse as sp

BUCKETS = 16384
# Where each `dense` number may bend, by its share of the decks.
BENDS = (0.02, 0.1, 0.35, 0.65, 0.9, 0.98)
# The penalties: per card name, word, commander name, commander word, dense.
PENALTIES = {"pod": (300, 3e4, 30, 1e4, 10.0), "duel": (300, 3e4, 30, 1e4, 10.0)}


def read_cards(path: Path):
    # float64 all along: mixed ones are converted at every step.
    names, rows, cols = [], [], []
    for i, line in enumerate(path.read_text(encoding="utf-8").splitlines()):
        name, _, tokens = line.split("\t")
        names.append(name)
        for t in tokens.split(","):
            if t:
                rows.append(i)
                cols.append(int(t))
    return names, sp.csr_matrix((np.ones(len(rows)), (rows, cols)), (len(names), BUCKETS))


class Games:
    """Every seat of every game is a row of `main`, `lead` and `dense`; `at`
    says which are a game's."""

    def __init__(self, paths, n_cards):
        self.kind, winner, at, dense = [], [], [0], []
        rows = {"main": ([], [], []), "lead": ([], [], [])}
        seat, lead_of, whole = 0, [], []
        for path in paths:
            for line in path.open(encoding="utf-8"):
                kind, won, *decks = line.rstrip("\n").split("\t")
                self.kind.append(kind)
                winner.append(seat + int(won))
                for deck in decks:
                    lead, main, numbers = deck.split("|")
                    # A commander is a card of the deck too.
                    for part, cards in (("lead", lead), ("main", f"{lead},{main}" if lead else main)):
                        r, c, v = rows[part]
                        for card in cards.split(","):
                            if card:
                                row, _, n = card.partition("*")
                                r.append(seat)
                                c.append(int(row))
                                v.append(int(n or 1))
                    lead_of.append(lead)
                    whole.append(zlib.crc32(deck.encode()))
                    dense.append(np.array(numbers.split(","), np.float32))
                    seat += 1
                at.append(seat)
        self.kind, self.winner, self.at = np.array(self.kind), np.array(winner), np.array(at)
        self.lead_of = np.array(lead_of)
        # One seat for each deck that was played as it is more than once: the
        # changed ones never are, the stock ones many times.
        _, first, times = np.unique(whole, return_index=True, return_counts=True)
        self.stock = first[times > 1] if (times > 1).any() else first
        self.dense = np.stack(dense)
        shape = (seat, n_cards)
        self.main, self.lead = (
            sp.csr_matrix((np.array(v, np.float64), (r, c)), shape) for r, c, v in (rows["main"], rows["lead"])
        )
        n = np.diff(self.at)
        self.game = np.repeat(np.arange(len(n)), n)
        # Of a table of n, who sits i-th.
        place = np.arange(seat) - self.at[self.game]
        self.place = n[self.game] * 4 + place

    def of(self, games):
        """These games alone: the seats, and the rest as here."""
        some = object.__new__(Games)
        seats = np.isin(self.game, games)
        some.kind = self.kind[games]
        some.at = np.concatenate([[0], np.cumsum(np.diff(self.at)[games])])
        some.winner = some.at[:-1] + (self.winner - self.at[:-1])[games]
        some.game = np.repeat(np.arange(len(games)), np.diff(some.at))
        for name in ("dense", "main", "lead", "place", "lead_of"):
            setattr(some, name, getattr(self, name)[seats])
        return some


def bends_of(dense):
    """(number, where it bends); one at its smallest is the number itself."""
    out = []
    for i in range(dense.shape[1]):
        x = dense[:, i]
        if x.max() - x.min() < 1e-6:
            continue
        for at in sorted({float(x.min()), *(round(float(q), 4) for q in np.quantile(x, BENDS))}):
            if (x > at).mean() > 0.01:
                out.append((i, at))
    return out


def bent(dense, bends):
    return np.stack([np.maximum(dense[:, i] - at, 0) for i, at in bends], 1)


class Fit:
    """The weights, one after the other: names, words, commanders' names and
    words, dense, places."""

    def __init__(self, tokens, bends, scale, penalties):
        self.tokens, self.bends, self.scale = tokens, bends, scale
        n = tokens.shape[0]
        self.sizes = [n, BUCKETS, n, BUCKETS, len(bends), 20]
        self.cuts = np.cumsum(self.sizes)[:-1]
        self.penalty = np.concatenate([np.full(size, p) for size, p in zip(self.sizes, (*penalties, 1.0))])

    def bent(self, games):
        return (bent(games.dense, self.bends) / self.scale).astype(np.float64)

    def scores(self, w, games, with_places=True, x=None):
        name, word, lead, lead_word, dense, place = np.split(w, self.cuts)
        s = games.main @ (name + self.tokens @ word) + games.lead @ (lead + self.tokens @ lead_word)
        s = s + (self.bent(games) if x is None else x) @ dense
        return s + place[games.place] if with_places else s

    def chances(self, w, games, with_places=True, x=None):
        s = self.scores(w, games, with_places, x)
        s = s - np.maximum.reduceat(s, games.at[:-1])[games.game]
        e = np.exp(s)
        return e / np.add.reduceat(e, games.at[:-1])[games.game]

    def fit(self, games, w=None, steps=300):
        x = self.bent(games)
        won = np.zeros(len(games.game))
        won[games.winner] = 1
        main_t, lead_t, tokens_t = games.main.T.tocsr(), games.lead.T.tocsr(), self.tokens.T.tocsr()

        def loss(w):
            p = self.chances(w, games, x=x)
            off = p - won
            by_card, by_lead = main_t @ off, lead_t @ off
            slope = np.concatenate([
                by_card, tokens_t @ by_card, by_lead, tokens_t @ by_lead, x.T @ off,
                np.bincount(games.place, off, 20),
            ])
            value = -np.log(np.maximum(p[games.winner], 1e-12)).sum() + 0.5 * (self.penalty * w * w).sum()
            return value, slope + self.penalty * w

        w = np.zeros(sum(self.sizes)) if w is None else w
        done = scipy.optimize.minimize(loss, w, jac=True, method="L-BFGS-B",
                                       options={"maxiter": steps, "maxcor": 20, "ftol": 1e-7})
        return done.x


def report(name, p, games):
    n = np.diff(games.at)
    won = np.zeros(len(p))
    won[games.winner] = 1
    # A coin's are all the best.
    top = p == np.maximum.reduceat(p, games.at[:-1])[games.game]
    top = top / np.add.reduceat(top, games.at[:-1])[games.game]
    loss = -np.log(np.maximum(p[games.winner], 1e-12))
    line = f"{name:22} loss {loss.mean():.4f}  even {np.log(n).mean():.4f}"
    print(f"{line}  first {(top * won).sum() / len(n):.3f}  even {(1 / n).mean():.3f}  ({len(n)} games)")
    return loss


def calibration(p, games):
    won = np.zeros(len(p))
    won[games.winner] = 1
    order = np.argsort(p)
    for part in np.array_split(order, 10):
        print(f"    says {p[part].mean():.3f}  did {won[part].mean():.3f}  ({len(part)})")


def fit(kind, folder, tokens, args):
    games = Games(sorted(folder.glob(f"{kind}-*.tsv")), tokens.shape[0])
    n = len(games.winner)
    print(f"{kind}: {n} games, {len(games.game)} decks")
    if args.unseen:
        out = np.array([zlib.crc32(lead.encode()) % 10 == 0 for lead in games.lead_of])
        test = np.bitwise_or.reduceat(out, games.at[:-1])
    else:
        test = np.random.default_rng(1).random(n) < 0.1
    train, held = games.of(np.flatnonzero(~test)), games.of(np.flatnonzero(test))
    bends = bends_of(games.dense)
    scale = bent(games.dense, bends).std(0) + 1e-6
    report("coin", np.repeat(1 / np.diff(held.at), np.diff(held.at)), held)
    if args.sweep:
        for penalties in args.sweep:
            f = Fit(tokens, bends, scale, [float(p) for p in penalties.split("/")])
            report(penalties, f.chances(f.fit(train), held), held)
        return None
    never = 1e9
    for name, penalties in [("dense", (never,) * 4 + (1.0,)), ("names", (100, never, 10, never, 1.0))]:
        f = Fit(tokens, bends, scale, penalties)
        report(name, f.chances(f.fit(train), held), held)
    f = Fit(tokens, bends, scale, PENALTIES[kind])
    w = f.fit(train)
    p = f.chances(w, held)
    report("model", p, held)
    calibration(p, held)
    for kind_of in sorted(set(held.kind)):
        if (held.kind == kind_of).sum() < len(held.kind):
            some = held.of(np.flatnonzero(held.kind == kind_of))
            report(kind_of, f.chances(w, some), some)
    # What ships has seen every game.
    w = f.fit(games, w)
    return f, w, games


def shipped(f, w, games, names):
    name, word, lead, lead_word, dense, _ = np.split(w, f.cuts)
    used = [np.asarray((m != 0).sum(0)).ravel() for m in (games.main, games.lead)]
    whole = f.scores(w, games, with_places=False)
    middle = whole.mean()
    short = lambda x: float(f"{x:.3g}")
    by_name = lambda values, times: {names[i]: short(values[i]) for i in np.flatnonzero(times) if abs(values[i]) >= 5e-5}
    # One deck for the game's tests to get the same score for.
    seat = games.stock[0]
    leads, others = games.lead[seat], games.main[seat] - games.lead[seat]
    cards = lambda row: [[names[i], int(n)] for i, n in zip(row.indices, row.data) if n]
    return {
        "example": {"commanders": cards(leads), "main": cards(others), "score": round(float(whole[seat] - middle), 3)},
        "bends": [[i, at, short(v / s)] for (i, at), v, s in zip(f.bends, dense, f.scale)],
        "tokens": [short(v) if abs(v) >= 5e-6 else 0 for v in word],
        "cards": by_name(name, used[0]),
        "commander_tokens": [short(v) if abs(v) >= 5e-6 else 0 for v in lead_word],
        "commanders": by_name(lead, used[1]),
        "middle": short(middle),
        "field": [round(float(q - middle), 3) for q in np.quantile(whole[games.stock], (np.arange(20) + 0.5) / 20)],
    }


def main():
    args = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    args.add_argument("games", type=Path)
    args.add_argument("--out", type=Path)
    args.add_argument("--unseen", action="store_true")
    args.add_argument("--sweep", nargs="+")
    args.add_argument("--kind", choices=["pod", "duel"])
    args = args.parse_args()
    names, tokens = read_cards(args.games / "cards.tsv")
    # With one kind to fit, the other stays as it is.
    model = json.loads(args.out.read_text(encoding="utf-8")) if args.kind and args.out and args.out.exists() else {}
    for kind in [args.kind] if args.kind else ["pod", "duel"]:
        fitted = fit(kind, args.games, tokens, args)
        if fitted:
            model[kind] = shipped(*fitted, names)
    if args.out:
        args.out.write_text(json.dumps(model, ensure_ascii=False, separators=(",", ":")), encoding="utf-8")


if __name__ == "__main__":
    main()
