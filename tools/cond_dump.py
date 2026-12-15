import json, sys

g = json.load(open('work/game.json'))
fi = int(sys.argv[1])
want_ot = int(sys.argv[2])
want_num = int(sys.argv[3])

def items(p):
    e = p.get('expr')
    if not e:
        return None
    return [(i.get('object_type'), i.get('num'), i.get('int'), i.get('handle'), i.get('index'), (i.get('text') or '')[:40]) for i in e['items']]

def pstr(p):
    return {'code': p.get('code'), 'ints': p.get('ints'), 'text': p.get('text'), 'expr': items(p)}

f = g['frames'][fi]

def walk(evs):
    for ev in evs:
        for c in ev.get('conditions', []):
            if c['object_type'] == want_ot and c['num'] == want_num:
                print('COND', c['object_type'], c['num'], 'info', c.get('object_info'), 'flags', c.get('flags'), c.get('other_flags'))
                for p in c.get('params', []):
                    print('  P', pstr(p))
        walk(ev.get('children', []) or [])

walk(f['events'])
