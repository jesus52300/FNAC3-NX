import json, sys

g = json.load(open('work/game.json'))
fi = int(sys.argv[1]) if len(sys.argv) > 1 else 59
want_group = int(sys.argv[2]) if len(sys.argv) > 2 else 1
f = g['frames'][fi]

def items(p):
    out = []
    if p.get('ints'):
        out.append(p['ints'])
    if p.get('expr'):
        out.append([(i['object_type'], i['num'], i.get('int'), i.get('handle'), i.get('index'), i.get('text'))
                    for i in p['expr']['items']])
    return out

def cstr(c):
    return '%d/%d(info %d)%s' % (c['object_type'], c['num'], c['object_info'],
                               json.dumps([items(p) for p in c['params']])[:80])

def walk(evs, depth=0, parents=None):
    parents = parents or []
    for ev in evs:
        gp = ev.get('group_path') or []
        conds = [cstr(c) for c in ev.get('conditions', [])]
        acts = ['%d/%d(%d)' % (a['object_type'], a['num'], a['object_info']) for a in ev.get('actions', [])]
        if want_group in gp:
            print('  ' * depth + 'EV', gp, 'C:', conds, 'A:', acts[:6] + (['...'] if len(acts) > 6 else []))
        walk(ev.get('children', []) or [], depth + 1, parents + conds)

walk(f['events'])
