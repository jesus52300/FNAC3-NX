import json, sys

g = json.load(open('work/game.json'))
fi = int(sys.argv[1]) if len(sys.argv) > 1 else 59
f = g['frames'][fi]

def pstr(p):
    e = p.get('expr')
    if e:
        its = [(i.get('object_type'), i.get('num'), i.get('int'), i.get('handle'), i.get('index'), (i.get('text') or '')[:32]) for i in e['items']]
        return 'E' + str(its)
    if p.get('text') is not None:
        return repr(p.get('text'))
    return str(p.get('ints'))

def cstr(c):
    return '%d/%d(info %d)%s' % (c['object_type'], c['num'], c.get('object_info', 0), [pstr(p) for p in c.get('params', [])])

def astr(a):
    return '%d/%d(info %d)%s' % (a['object_type'], a['num'], a.get('object_info', 0), [pstr(p) for p in a.get('params', [])])

def walk(evs):
    for ev in evs:
        acts = ev.get('actions', [])
        if any(a['object_type'] == -4 for a in acts):
            print('GP', ev.get('group_path'))
            print('  C', [cstr(c) for c in ev.get('conditions', [])])
            print('  A', [astr(a) for a in acts if a['object_type'] == -4])
        walk(ev.get('children', []) or [])

walk(f['events'])
