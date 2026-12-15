import json, sys

g = json.load(open('work/game.json'))
fi = int(sys.argv[1]) if len(sys.argv) > 1 else 59
f = g['frames'][fi]

objs = {o['handle']: o for o in g['objects']}

def pstr(p):
    e = p.get('expr')
    if e:
        return 'EXPR' + str([(i.get('object_type'), i.get('num'), i.get('int'), i.get('handle'), i.get('index'), (i.get('text') or '')[:24]) for i in e['items']])
    if p.get('text') is not None:
        return repr(p.get('text'))
    return str(p.get('ints'))

def walk(evs):
    for ev in evs:
        for a in ev.get('actions', []):
            if a['object_type'] == 33:
                tgt = a.get('object_info')
                print('ACT 33/%d tgt %s %s params %s' % (a['num'], tgt, objs.get(tgt, {}).get('name'), [pstr(p) for p in a.get('params', [])]))
        for c in ev.get('conditions', []):
            if c['object_type'] == 33:
                tgt = c.get('object_info')
                print('COND 33/%d tgt %s %s params %s' % (c['num'], tgt, objs.get(tgt, {}).get('name'), [pstr(p) for p in c.get('params', [])]))
        walk(ev.get('children', []) or [])

walk(f['events'])
