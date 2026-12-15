import json, sys

g = json.load(open('work/game.json'))
fi = int(sys.argv[1])
names = set(sys.argv[2:])
f = g['frames'][fi]

def pstr(p):
    e = p.get('expr')
    if e:
        its = [(i.get('object_type'), i.get('num'), i.get('int'), i.get('handle'), i.get('index'), (i.get('text') or '')[:40]) for i in e['items']]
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
        hit = False
        for c in ev.get('conditions', []):
            for p in c.get('params', []):
                e = p.get('expr')
                if e and any((i.get('text') or '') in names for i in e['items']):
                    hit = True
        if hit:
            print('GP', ev.get('group_path'))
            for c in ev.get('conditions', []):
                print('  C', cstr(c))
            for a in ev.get('actions', []):
                print('  A', astr(a))
        walk(ev.get('children', []) or [])

walk(f['events'])
