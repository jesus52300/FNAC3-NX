import json, sys

g = json.load(open('work/game.json'))

def txt(p):
    if not p:
        return None
    if p.get('text'):
        return p['text']
    if p.get('expr'):
        return '+'.join((i.get('text') if i.get('text') is not None else '?')
                        for i in p['expr']['items'])
    return None

starts = {}
conds = {}
for fi, f in enumerate(g['frames']):
    def walk(evs):
        for ev in evs:
            for a in ev.get('actions', []):
                if a['object_type'] == -4 and a['num'] == 1:
                    names = [txt(p) for p in a['params']]
                    key = names[1] if len(names) > 1 else None
                    starts.setdefault(key, []).append((fi, f['name'], a['params'][0].get('ints')))
            for c in ev.get('conditions', []):
                if c['object_type'] == -4 and c['num'] == -6:
                    names = [txt(p) for p in c['params']]
                    key = names[0] if names else None
                    conds.setdefault(key, 0)
                    conds[key] += 1
            walk(ev.get('children', []) or [])
    walk(f['events'])

print('started names:', len(starts))
for k in sorted(starts, key=lambda x: str(x)):
    if k and (k.startswith('DS') or k.startswith('D')):
        print('  START', repr(k), starts[k][:2])
print('checked-only names (never started):')
for k in sorted(conds, key=lambda x: str(x)):
    if k not in starts:
        print('  ONLY', repr(k), conds[k])
