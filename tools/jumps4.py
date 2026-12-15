import json

g = json.load(open('work/game.json'))
by_handle = {f['handle']: i for i, f in enumerate(g['frames'])}
names = [f['name'] for f in g['frames']]

print('--- jumps out of each frame (value -> frame by handle | frame by index)')
for fi in (0, 2, 4, 5, 6, 8, 59):
    f = g['frames'][fi]
    print('== frame', fi, f['name'], 'handle', f['handle'])
    seen = set()
    def walk(evs):
        for ev in evs:
            for a in ev.get('actions', []):
                if a['object_type'] == -3 and a['num'] == 2:
                    ints = [p.get('ints') for p in a['params'] if p.get('ints')]
                    v = ints[0][0] if ints and ints[0] else None
                    if v in seen:
                        continue
                    seen.add(v)
                    conds = [(c['object_type'], c['num']) for c in ev.get('conditions', [])]
                    print('  jump value', v, '-> handle:', names[by_handle[v]] if v in by_handle else '?',
                          '| index:', names[v] if 0 <= v < len(names) else '?', 'conds', conds[:4])
            walk(ev.get('children', []) or [])
    walk(f['events'])
