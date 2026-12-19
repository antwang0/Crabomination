"""Paired, opponent-clustered summaries for the FRA search experiments."""
import ast
import csv
import html
import json
import re
from pathlib import Path
from collections import defaultdict

import numpy as np
from fra_card_eval import spearman

ROOT = Path('tournament_data')
D = ROOT / 'diagnostics/search'
ROLES = {
    'counter': 'Countersculpt|Precise Redaction|Icy Reception',
    'combat': "Academic Ascent|Perfected Theory|Multiply by Zero|Blazing Crescendo|Tethermage's Advantage",
    'removal': 'Last Gasp|Extended Absence|Wrath of the Bloodmane|Your Fate Ends Here|Prophesied End|Break Under Pressure|Terminal Criticism|Essence Burn|Violent Echoes|Flourishing Grapple|Vindictive Triumph',
    'bounce': 'Unsummon|Clash of Elements',
    'modal': 'Compel Brutality|Charge the Sanctum|Fulminous Forte|Fatehold Charm|Konstrari Charm|Stingerquill Charm|Theorix Charm|Vigorbloom Charm|Rise of the Deathbringer',
    'graveyard': 'Something Worth Saving|Restore with Empathy',
    'draw or utility': "Sphinx's Approach|Twinned Vision|Germinate Recruits|Loyal Tutor|Jace's Machinations",
}


def write(name, header, rows):
    with (D / (name + '.tsv')).open('w') as f:
        w = csv.writer(f, delimiter='\t', lineterminator='\n')
        w.writerow(header.split())
        w.writerows(rows)


def read(path):
    with path.open() as f:
        return list(csv.DictReader(f, delimiter='\t'))


def field(name):
    rows = read(D / (name + '.tsv'))
    results = {}
    for col in rows[0]:
        if col.endswith(' wins'):
            games = np.array([[float(r[col]), float(r[col[:-5] + ' losses'])] for r in rows])
            if not (games.sum(1) == 2).all():
                raise ValueError(f'Incomplete games in {name}, {col}')
            results[Path(col[:-5]).stem] = games[:, 0] * 50
    return [r['opponent'] for r in rows], results


def ci(x):
    return round(float(np.mean(x)), 3), (round(float(np.std(x, ddof=1) * 1.96 / np.sqrt(len(x))), 3)
                                        if len(x) > 1 else '')


def scaling():
    labels, base = field('base')
    reference = field('n3')[1]
    summary, breakdown, actions = [], [], []
    duels = [n for n in ('duel', 'duel2') if (D / (n + '.tsv')).exists() and
             (D / (n.replace('duel', 'reverse') + '.tsv')).exists()]
    if len(duels) != 2:
        raise ValueError('Expected two completed two-way fields')
    duel_rows = []
    for name in ('base', 'n1', 'n3', 'n5', 'n9', 'n16', 'adaptive', 'belief', 'tactical', 'student', 'costly', *duels):
        opp, scores = field(name)
        duel = name in duels
        if (not duel and labels != opp) or list(scores) != list(base):
            raise ValueError('Mismatched opponents or lists')
        if duel:
            rev = name.replace('duel', 'reverse')
            other, reverse = field(rev)
            if other != opp or list(reverse) != list(scores):
                raise ValueError('Unpaired head-to-head')
            scores = {key: (v + 100 - reverse[key]) / 2 for key, v in scores.items()}
        elapsed = D / (name + '.seconds')
        seconds = round(float(elapsed.read_text()), 2) if elapsed.exists() else ''
        if duel:
            seconds = round(seconds + float((D / (rev + '.seconds')).read_text()), 2)
        for key in ['all', *base]:
            def vals(data):
                return np.mean(list(data.values()), 0) if key == 'all' else data[key]
            x = vals(scores)
            row = [name, *ci(x), *(['']*4 if duel else [*ci(x-vals(base)), *ci(x-vals(reference))])]
            if key == 'all':
                if duel:
                    duel_rows.extend(x)
                summary.append(row + [seconds])
            else:
                breakdown.append([key] + row)
        log = D / (name + '.log')
        if log.exists():
            for kind, text in re.findall(r'^search (\w+) (\[.*\])', log.read_text(), re.M):
                v = ast.literal_eval(text)
                if v[0]:
                    actions.append([name, kind, *v])
    if len(duels) > 1:
        # Two 20-opponent fields, 39 degrees of freedom.
        assert len(duel_rows) == 40
        half = 2.022691 * np.std(duel_rows, ddof=1) / np.sqrt(40)
        summary.append(['duels combined', np.mean(duel_rows), round(half, 3), '', '', '', '', ''])
    header = 'pilot win_pct half95 vs_base half95_base vs_three half95_three'
    write('scaling', header + ' elapsed_s', summary)
    write('decks', 'deck ' + header, breakdown)
    write('actions', 'pilot window roots worlds branches cache_hits changed_from_one changed_from_three deep_roots replies changed_from_base', actions)


def ratings():
    cards = json.JSONDecoder().raw_decode((ROOT / 'fra_pool_report.html').read_text().split('const DATA = ')[1])[0]['cards']
    gih = {c['name']: c['gih'] for c in cards if c['types'] == 'Instant'}
    role = {c: k for k, names in ROLES.items() for c in names.split('|')}
    if role.keys() != gih.keys():
        raise ValueError(role.keys() ^ gih.keys())
    def swaps(arm):
        return {(r['name'], r['deck'], r['pair'], r['cut'], r['gap']): float(r['gain'])
                for r in read(D / arm / 'matched.tsv')}
    a, b = swaps('control'), swaps('search')
    extra, test = swaps('control-repeat'), swaps('search-repeat')
    if extra.keys() != test.keys():
        raise ValueError('Unmatched replication')
    if {key[0] for key in extra} != {c for c, v in gih.items() if v is not None}:
        raise ValueError('Incomplete GIH replication')
    if a.keys() != b.keys():
        raise ValueError('Mismatched swaps')
    groups = defaultdict(lambda: defaultdict(list))
    for key, before in a.items():
        card, deck, pair, cut, gap = key
        for group in [('card', card), ('role', role[card]), ('colours', pair), ('cost_gap', gap)]:
            groups[group][deck].append([before, b[key]])
    def correlation(label, x, y):
        clusters = defaultdict(lambda: defaultdict(list))
        for key in x:
            card, deck, *_ = key
            if gih[card] is not None:
                clusters[card][deck].append([x[key], y[key]])
        sample = []
        for card, decks in clusters.items():
            if len(decks) >= 2:
                sample.append([*np.mean([np.mean(v, 0) for v in decks.values()], 0), gih[card]])
        for i, pilot in enumerate(('base', 'search')):
            rho, n, bounds = spearman([r[i] for r in sample], [r[2] for r in sample])
            corrs.append([label, pilot, n, *[round(v, 3) for v in (rho, *bounds)]])
    corrs = []
    correlation('first', a, b)
    correlation('repeat', extra, test)
    a.update({(*k, 2): v for k, v in extra.items()})
    b.update({(*k, 2): v for k, v in test.items()})
    correlation('combined', a, b)
    write('correlations', 'sample pilot cards rho low95 high95', corrs)
    # Repeated decks remain one cluster for the card estimates.
    for key, before in extra.items():
        card, deck, *_ = key
        groups['card', card][deck].append([before, test[key]])
    table, detail = [], []
    for (kind, label), clusters in sorted(groups.items()):
        x, y = np.array([np.mean(v, axis=0) for v in clusters.values()]).T
        row = [len(x), *ci(x), *ci(y), *ci(y-x)]
        if kind == 'card':
            table.append([label, role[label], round(gih[label], 2) if gih[label] is not None else '', *row])
        else:
            detail.append([kind, label, *row])
    columns = 'decks base_pp half95_base search_pp half95_search delta_pp half95_delta'
    write('ratings', 'name role GIH ' + columns, table)
    write('groups', 'by group ' + columns, detail)


def puzzles():
    data = {}
    duels = [n for n in ('duel', 'duel2') if (D / (n + '.tsv')).exists() and
             (D / (n.replace('duel', 'reverse') + '.tsv')).exists()]
    if len(duels) != 2:
        raise ValueError('Expected two completed two-way fields')
    for name in ('base', 'three', 'adaptive', 'belief', 'tactical', 'student', 'costly'):
        with (D / f'puzzle-{name}.tsv').open() as f:
            data[name] = {key: (ok, prompt) for key, ok, prompt in csv.reader(f, delimiter='\t')}
    rows = [[k, *[d[k][0] for d in data.values()], prompt] for k, (_, prompt) in data['base'].items()]
    write('puzzles', 'case ' + ' '.join(data) + ' goal', rows)
    write('solved', 'pilot passed total', [[k, sum(ok == 'true' for ok, _ in v.values()), len(v)] for k,v in data.items()])


def pools():
    first, second = [field(name)[1] for name in ('pool1', 'pool2')]
    if first.keys() != second.keys():
        raise ValueError('Mismatched tournament lists')
    p = {key: np.r_[first[key], second[key]] for key in first}
    cases = [
        ('Your green splash', 'me_G_add1', 'me'),
        ('Ivan black splash', 'ivan_B_add1', 'ivan'),
        ('Ivan green in U/B', 'ivan_ub_G_add6', 'ivan_ub'),
        ('Ivan W/G vs U/B', 'ivan', 'ivan_ub'),
        ('Ivan W/G vs U/B/G', 'ivan', 'ivan_ub_G_add6'),
        ('Your full upgrades', 'me_31', 'me'),
        ('Your Lurker vs Pegasus', 'me_31', 'me_62'),
        ('Your Angel vs Necromancer', 'me_31', 'me_15'),
        ('Ivan full upgrades', 'ivan_127', 'ivan'),
        ('Ivan Revival vs Ghalta', 'ivan_127', 'ivan_63'),
        ('Ivan Angel vs Ghoul', 'ivan_127', 'ivan_125'),
    ]
    write('pool-results', 'comparison list reference win_pct half95 gain_pp half95_gain field1_gain field2_gain',
          [[desc, arm, ref, *ci(p[arm]), *ci(p[arm] - p[ref]), (first[arm]-first[ref]).mean(), (second[arm]-second[ref]).mean()] for desc, arm, ref in cases])
    scores = field('bundles')[1]
    if len(scores) != 176:
        raise ValueError('Incomplete bundle table')
    names = {r['deck']: r['won'] for r in read(D / 'combinations.tsv') if int(r['mask']).bit_count() == 1}
    rows = []
    for player, n in [('me', 6), ('ivan', 7)]:
        def get(i):
            if player == 'me' and i & 1:
                i &= ~32
            return scores[f'{player}_{i}']
        for i in range(n):
            a = 1 << i
            alone = get(a) - get(0)
            whole = (1 << n) - 1
            last = get(whole) - get(whole ^ a)
            avg = np.mean([get(m | a) - get(m) for m in range(1 << n) if not m & a], axis=0)
            rows.append([player, names[f'{player}_{a}'], *ci(alone), *ci(last), *ci(avg)])
    write('marginals', 'player card alone_pp half95_alone last_pp half95_last mean_pp half95_mean', rows)


def beliefs():
    rows = []
    metrics = json.loads((D / 'metrics.json').read_text())
    metrics.update(json.loads((D / 'costly-metrics.json').read_text()))
    for k, v in metrics.items():
        rows.append([k, v['roots'], *[round(v[key], 4) for key in
                     ['value_rmse', 'action_rmse', 'student_agreement', 'base_agreement',
                      'student_regret_pp', 'base_regret_pp', 'learned_mean', 'learned_ece']]])
    write('student-results', 'input roots value_RMSE action_RMSE agreement base_agreement regret_pp base_regret_pp Brier ECE', rows)
    names = ['Land', 'Instant speed', 'Counter', 'Damage or destroy', 'Trick',
             'At least 10% instant speed', 'At least a third creatures']
    h = metrics['history']
    write('calibration', 'event sampled board history reweighted',
          [[n, round(a, 4), round(b, 4), round(c, 4), round(d, 4)] for n, a, b, c, d in zip(
              names, h['sampled_brier'], metrics['board']['learned_brier'], h['learned_brier'], h['reweighted_brier'])])


def table(name):
    with (D / (name + '.tsv')).open() as f:
        rows = list(csv.reader(f, delimiter='\t'))
    def row(r, tag):
        return '<tr>' + ''.join(f'<{tag}>{html.escape(c)}</{tag}>' for c in r) + '</tr>'
    return (f'<div><table><thead>{row(rows[0], "th")}</thead><tbody>' +
            ''.join(row(r, 'td') for r in rows[1:]) + f'</tbody></table></div><a href="{name}.tsv">Download TSV</a>')


def page(summary):
    text = """<!DOCTYPE html><html lang="en"><meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>FRA search trials</title><style>
body{font:16px/1.5 system-ui,sans-serif;margin:auto;max-width:1100px;padding:2em 4%;color:#192b40;background:#fafaf7}
h2{margin-top:2em;border-top:2px solid #186756;padding-top:.7em}
p{max-width:76ch}div{overflow:auto;margin:1em 0}table{font:14px/1.5 system-ui;white-space:nowrap;background:white;border-collapse:collapse}
th,td{padding:.4em .7em;text-align:right;font-variant-numeric:tabular-nums}td:first-child,th:first-child{text-align:left}
th{background:#16354a;color:white}tr:nth-child(even){background:#e9f3f0}a{color:#126052}</style>
<h1>FRA search trials</h1>""" + summary
    for title, copy, tables in [
        ('Tournament pools', 'Three worlds per choice against 40 common opponents in both seats. Each gain compares the two lists in the same row. All half-widths are approximate 95% intervals in percentage points.', ['pool-results']),
        ('Bids and bundles', 'The fast student screened 176 lists. Marginal gains compare one purchase alone, as the last addition and averaged equally across other purchase masks. A redundant Pegasus is worth zero when Lurker fills the slot. Forecasts use 1,000 simulated markets with the 44 / 2 sheet. Backup utility is omitted.', ['bids', 'marginals']),
        ('Search strength', 'Each row covers 200 games on five lists. Comparisons pair by opponent and average the five lists before calculating uncertainty. Each duel tests adaptive five against fixed three in 400 games, exchanging pilots across lists as well as seats. The combined duel interval uses a t critical value for 40 opponent clusters. Elapsed seconds include concurrent jobs.', ['scaling', 'decks']),
        ('Action changes', 'Counts cover successful multiple-choice decisions. Branches count first-ply simulations. Cache hits include deeper replies. A changed winner is measured on the same menu and worlds, before execution guards.', ['actions']),
        ('Hidden information and distillation', 'Lower Brier scores and calibration errors are better. Sampled estimates use three deals. The last two events describe the remaining hand and library. Regret is the loss against the best teacher action in estimated win percentage points.', ['calibration', 'student-results']),
        ('Instant rankings', 'Both pilots face the same evidence bot. Each swap cuts the closest available mana value with ties resolved by the deck evaluator. Groups use the first field with equal weight per sampled deck. The card table includes a second field for GIH cards, averaging repeat appearances within each deck. GIH is the archived 17Lands Premier Draft games-in-hand win rate. The simulations use Sealed decks.', ['correlations', 'groups', 'ratings']),
        ('Tactical checks', 'Each case runs from the same puzzle position with pinned random streams.', ['solved', 'puzzles']),
    ]:
        text += f'<h2>{title}</h2><p>{copy}</p>' + ''.join(table(name) for name in tables)
    text += '<p><a href="combinations.tsv">192 purchase outcomes</a> · <a href="sheets.txt">Nine bid sheets</a> · <a href="metrics.json">Model metrics</a></p></html>'
    (D / 'index.html').write_text(text)


if __name__ == '__main__':
    scaling()
    ratings()
    puzzles()
    pools()
    beliefs()
    summary = D / 'summary.html'
    page(summary.read_text() if summary.exists() else '')
