import re, sys
R = [tuple(map(int, m.groups())) for l in open('.ladder/x73b/out.txt') if (m := re.search(r'paired: (\d+) pairs . (\d+) A-sweeps, (\d+) B', l))]
p = lambda v: 50 + 50 * sum(a - b for _, a, b in v) / sum(n for n, _, _ in v)
if sys.argv[1] == 'stop': sys.exit(p(R) < 48)
sd = (sum(a + b for _, a, b in R)) ** .5 * 50 / sum(n for n, _, _ in R)
print(f'{len(R)} cells, pooled {p(R):.2f} +- {1.96 * sd:.2f}, cells', ' '.join(f'{p([x]):.1f}' for x in R),
      'PROPOSE' if len(R) == 6 and p(R) >= 49.5 and min(p([x]) for x in R) >= 47 else 'FAIL')
