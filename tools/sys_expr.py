import json, sys

g = json.load(open('work/game.json'))
want = set(int(x) for x in sys.argv[1:]) or {19, 20, 21, 22}

found = []

def scan_params(params, where):
    for p in params or []:
        e = p.get('expr')
        if not e:
            continue
        items = e['items']
        for n, i in enumerate(items):
            if i['object_type'] == -1 and i['num'] in want:
                ctx = [(x['object_type'], x['num'], x.get('int'), x.get('handle'), x.get('index'),
                        (x.get('text') or '')[:20]) for x in items[max(0, n - 2):n + 6]]
                found.append((where, i['num'], p.get('code'), items[n].get('raw'), ctx))

for fi, f in enumerate(g['frames']):
    def walk(evs):
        for ev in evs:
            for a in ev.get('actions', []):
                scan_params(a.get('params'), ('act', fi, a['object_type'], a['num']))
            for c in ev.get('conditions', []):
                scan_params(c.get('params'), ('cond', fi, c['object_type'], c['num']))
            walk(ev.get('children', []) or [])
    walk(f['events'])

seen = {}
for where, num, code, raw, ctx in found:
    key = (num, where[2], where[3], code)
    if key in seen:
        continue
    seen[key] = True
    print('expr -1/%d in %s code %s raw %s' % (num, where, code, raw))
    print('   ctx', ctx)
