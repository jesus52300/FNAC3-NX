import json, sys
from collections import Counter
g = json.load(open('work/game.json'))
fi = int(sys.argv[1])
infos = {int(x) for x in sys.argv[2:]}
f = g['frames'][fi]
C = Counter()
def walk(evs, path=()):
    for ev in evs:
        gp = ev.get('group_path') or path
        for a in ev.get('actions', []):
            if a.get('object_info') in infos:
                C[('A', a['object_info'], a['object_type'], a['num'])] += 1
        for c in ev.get('conditions', []):
            if c.get('object_info') in infos:
                C[('C', c['object_info'], c['object_type'], c['num'])] += 1
        walk(ev.get('children', []) or [], gp)
walk(f['events'])
for k, v in sorted(C.items()):
    print(k, v)
