import re, sys
R = [tuple(map(int, m.groups())) for l in open('.ladder/x74b/out.txt') if (m := re.search(r'paired: (\d+) pairs . (\d+) A-sweeps, (\d+) B', l))]
if not R: sys.exit('no finished cell')
p = lambda v: 50 + 50 * sum(a - b for _, a, b in v) / sum(n for n, _, _ in v)
if sys.argv[1] == 'stop': sys.exit(len(R) < 6 or p(R) < 47)
g = [p(R[i:i + 3]) for i in range(0, len(R), 3)]
sd = (sum(a + b for _, a, b in R)) ** .5 * 50 / sum(n for n, _, _ in R)
print(f'{len(R)} cells, pooled {p(R):.2f} +- {1.96 * sd:.2f}, groups', ' '.join(f'{x:.1f}' for x in g),
      'PROPOSE' if len(R) == 12 and p(R) >= 49.5 and min(g) >= 46 else 'FAIL')
