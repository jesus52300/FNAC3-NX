import json, sys

g = json.load(open('work/game.json'))
fi = int(sys.argv[1]) if len(sys.argv) > 1 else 59
target = int(sys.argv[2]) if len(sys.argv) > 2 else 616
f = g['frames'][fi]

def items(p):
    out = []
    if p.get('ints'):
        out.append(('ints', p['ints']))
    if p.get('expr'):
        out.append([(i['object_type'], i['num'], i.get('int'), i.get('handle'), i.get('index'))
                    for i in p['expr']['items']])
    return out

def walk(evs):
    for ev in evs:
        for a in ev.get('actions', []):
            if a.get('object_info') == target:
                conds = [(c['object_type'], c['num'], c['object_info'],
                          [items(p) for p in c['params']]) for c in ev.get('conditions', [])]
                print('ACT', a['object_type'], a['num'], [items(p) for p in a['params']],
                      '| groups', ev.get('group_path'))
                print('    conds', json.dumps(conds)[:500])
        walk(ev.get('children', []) or [])

walk(f['events'])
