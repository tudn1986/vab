#!/usr/bin/env python3
"""Ghi thông báo bản quyền của thư viện bên thứ ba đi trong tệp chạy VAB.
Dùng: python3 scripts/third-party.py <đích Rust> <tệp ra>
"""
import json, os, pathlib, re, subprocess, sys

root = pathlib.Path(__file__).resolve().parent.parent
target, out = sys.argv[1], pathlib.Path(sys.argv[2])
NAMES = re.compile(r'^(LICEN[CS]E|COPYING|NOTICE|UNLICENSE|COPYRIGHT)', re.I)

def texts(folder):
    found = []
    for f in sorted(pathlib.Path(folder).iterdir()):
        if f.is_file() and NAMES.match(f.name):
            found.append(f.read_text(encoding='utf-8', errors='replace').replace('\r\n', '\n').strip())
    return found

meta = json.loads(subprocess.check_output(
    ['cargo', 'metadata', '--format-version', '1', '--locked', '--filter-platform', target], cwd=root))
packages = {p['id']: p for p in meta['packages']}
nodes = {n['id']: n for n in meta['resolve']['nodes']}
todo = [i for i, p in packages.items() if p['name'] in ('vab-server', 'vab-cli') and p['source'] is None]
seen = set()
while todo:
    i = todo.pop()
    if i in seen:
        continue
    seen.add(i)
    todo += [d['pkg'] for d in nodes[i]['deps'] if any(k['kind'] is None for k in d['dep_kinds'])]

entries = []
for i in seen:
    p = packages[i]
    if p['source'] is not None:
        entries.append((p['name'], p['version'], p.get('license') or '', p.get('repository') or '',
                        texts(os.path.dirname(p['manifest_path']))))

web = root / 'web'
todo = list(json.loads((web / 'package.json').read_text(encoding='utf-8')).get('dependencies', {}))
done = set()
while todo:
    name = todo.pop()
    if name in done:
        continue
    done.add(name)
    folder = web / 'node_modules' / name
    if not folder.is_dir():
        sys.exit(f'thiếu {folder}; chạy: cd web && npm ci')
    p = json.loads((folder / 'package.json').read_text(encoding='utf-8'))
    todo += list(p.get('dependencies', {}))
    entries.append((name, p['version'], p.get('license', ''), '', texts(folder)))

entries.sort()
lines = ['THƯ VIỆN BÊN THỨ BA ĐI TRONG VAB',
         'VAB mang giấy phép GNU AGPL-3.0-or-later (tệp LICENSE). Các thư viện dưới đây giữ giấy phép riêng.',
         'Tệp chạy còn gồm thư viện chuẩn của Rust (MIT hoặc Apache-2.0), SQLite (miền công cộng)',
         'và, với bản Windows dựng bằng GNU, thư viện chạy của mingw-w64 và GCC.', '']
by_text, no_text = {}, []
for name, version, licence, repo, found in entries:
    lines.append(f'- {name} {version}: {licence} {repo}'.rstrip())
    if not found:
        no_text.append(f'{name} {version}')
    for t in found:
        by_text.setdefault(t, []).append(f'{name} {version}')
for t, users in by_text.items():
    lines += ['', '=' * 78, 'Áp dụng cho: ' + ', '.join(users), '=' * 78, t]
extra = os.environ.get('VAB_EXTRA_NOTICES')
if extra:
    for f in extra.split(os.pathsep):
        lines += ['', '=' * 78, pathlib.Path(f).parent.name, '=' * 78,
                  pathlib.Path(f).read_text(encoding='utf-8', errors='replace').strip()]
out.write_text('\n'.join(lines) + '\n', encoding='utf-8')
print(f'{out.name}: {len(entries)} thư viện, {len(by_text)} văn bản; không kèm văn bản: {", ".join(no_text) or "không có"}')
