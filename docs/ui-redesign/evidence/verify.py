"""Check snapshot consistency from the repository root before UI changes."""
import csv
import hashlib
import re
from pathlib import Path

docs = Path('docs/ui-redesign')
for label in ['source', 'skills']:
    rows = list(csv.reader((docs / (label + '.csv')).open()))[1:]
    for path, _, digest, *_ in rows:
        assert hashlib.sha256(Path(path).read_bytes()).hexdigest() == digest, path
    print(label, len(rows))
for md in docs.glob('*.md'):
    body = md.read_text()
    for link in re.findall(r'\]\(([^)]+)\)', body):
        if not link.startswith('https://'):
            assert (docs / link).exists(), link
    for block in re.findall(r'(?:^\|.*\|\n)+', body, re.M):
        assert len(set(x.count('|') for x in block.splitlines())) == 1, md
inventory = next(docs.glob('03-*')).read_text().split('## Vùng')[0]
assert sorted(re.findall(r'R\d{3}', inventory)) == [f'R{i:03d}' for i in range(1, 139)]
print('groups', inventory.count('\n|R'))
for row in list(csv.reader((docs / 'render.csv').open()))[1:]:
    key, source, line, symbol = row[:4]
    assert 'fn ' + symbol in Path(source).read_text().splitlines()[int(line)-1], key
print('all render symbols match')
assert len(list(docs.glob('*.md'))) == 22
assert len(list((docs / 'screenshots/before').glob('*.png'))) == 40
assert next(docs.glob('16-*')).read_text().count('\n|U') == 21
assert next(docs.glob('05-*')).read_text().count('\n|F') == 20
