import json, sys

g = json.load(open('work/game.json'))
fi = int(sys.argv[1]) if len(sys.argv) > 1 else 4
f = g['frames'][fi]

def conds(ev):
    out = []
    for c in ev.get('conditions', []):
        out.append((c['object_type'], c['num'], c.get('object_info'),
                    [p.get('ints') for p in c['params'] if p.get('ints')],
                    [(p.get('text'), [ (i['object_type'], i['num'], i.get('int'), i.get('text'))
                      for i in (p.get('expr') or {}).get('items', []) ]) for p in c['params']]))
    return out

def walk(evs, depth=0):
    for ev in evs:
        for a in ev.get('actions', []):
            if a['object_type'] == -3 and a['num'] == 2:
                print('frame', fi, f['name'], 'ACTION', json.dumps(a['params'])[:600])
                print('   conds:', json.dumps(conds(ev))[:900])
        walk(ev.get('children', []) or [], depth + 1)

walk(f['events'])
