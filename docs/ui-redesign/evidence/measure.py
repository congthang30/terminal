"""Recompute external sampling intervals from timestamps only."""
from pathlib import Path
from statistics import median, quantiles

root = Path(__file__).parent
changes = list(map(float, (root / 'window-changes.txt').read_text().split()))
start = min(map(float, (root / 'output-start.txt').read_text().split()))
wheel, drag = [float(line.split()[1]) for line in
               (root / 'drag-wheel.txt').read_text().splitlines()
               if line.startswith(('wheel', 'drag'))]
for name, first, last in [('output', start, wheel), ('scroll', wheel, drag)]:
    samples = [x for x in changes if first < x < last]
    intervals = [(b-a)*1000 for a, b in zip(samples, samples[1:])]
    p95 = quantiles(intervals, n=100, method='inclusive')[94]
    print(name, len(samples), 'first, p50, p95 ms',
          round((samples[0]-first)*1000, 2), round(median(intervals), 2), round(p95, 2))
print('sync median ms', median(int(row.split()[2]) for row in
                               (root / 'import-ms.txt').read_text().splitlines()))
