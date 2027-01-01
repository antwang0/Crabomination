"""x69b's rule (run.sh) over out.txt: `stop` succeeds when the second six cells are to be played; `final` prints the verdict."""
import re, sys
R = [tuple(map(int, m.groups())) for l in open('.ladder/x69/out.txt') if (m := re.search(r'paired: (\d+) pairs . (\d+) A-sweeps, (\d+) B', l))]
if not R: sys.exit('no finished cell')
p = lambda v: 50 + 50 * sum(a - b for _, a, b in v) / sum(n for n, _, _ in v)
if sys.argv[1] == 'stop': sys.exit(len(R) < 6 or p(R) < 49)
g = [p(R[i:i + 3]) for i in range(0, len(R), 3)]
h = 1.96 * (sum(a + b for _, a, b in R)) ** .5 * 50 / sum(n for n, _, _ in R)
print(f'{len(R)} cells, pooled {p(R):.2f} +- {h:.2f}, groups', ' '.join(f'{x:.1f}' for x in g),
      'INCOMPLETE' if len(R) < 12 and not (len(R) == 6 and p(R) < 49) else 'PROPOSE' if p(R) - h > 50 and min(g) >= 46 else 'FAIL')
