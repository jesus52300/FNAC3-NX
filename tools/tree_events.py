import json, sys
g = json.load(open('work/game.json'))
fi = int(sys.argv[1])
f = g['frames'][fi]
def pstr(p):
    e = p.get('expr')
    if e:
        its = []
        for i in e['items']:
            its.append((i.get('object_type'), i.get('num'), i.get('int'), i.get('float'), i.get('handle'), i.get('index'), (i.get('text') or '')[:24]))
        return 'E' + str(its)
    if p.get('text') is not None: return repr(p.get('text'))
    return str(p.get('ints'))
def walk(evs, depth=0):
    for ev in evs:
        pre = '  '*depth
        cs = ['%d/%d(o%d)%s' % (c['object_type'], c['num'], c.get('object_info', 0), [pstr(p) for p in c.get('params', [])]) for c in ev.get('conditions', [])]
        ac = ['%d/%d(o%d)%s' % (a['object_type'], a['num'], a.get('object_info', 0), [pstr(p) for p in a.get('params', [])]) for a in ev.get('actions', [])]
        print(pre + 'IF ' + ' & '.join(cs) + ' => ' + ' ; '.join(ac))
        walk(ev.get('children', []) or [], depth+1)
walk(f['events'])
