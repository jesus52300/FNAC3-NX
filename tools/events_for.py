import json, sys

g = json.load(open('work/game.json'))
fi = int(sys.argv[1])
f = g['frames'][fi]
objs = {o['handle']: o for o in g['objects']}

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

def walk(evs, depth=0):
    for ev in evs:
        targets = {a.get('object_info') for a in ev.get('actions', [])}
        show = bool(targets & {730, 731, 734}) or any(c['object_type'] == 33 for c in ev.get('conditions', []))
        if show:
            print('GP', ev.get('group_path'), 'depth', depth)
            print('  C', [cstr(c) for c in ev.get('conditions', [])])
            print('  A', [astr(a) for a in ev.get('actions', [])])
        walk(ev.get('children', []) or [], depth + 1)

walk(f['events'])
