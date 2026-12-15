import json, sys

g = json.load(open('work/game.json'))
want = int(sys.argv[1]) if len(sys.argv) > 1 else -1
need = set(int(x) for x in sys.argv[2:]) if len(sys.argv) > 2 else set()

def show_item(i):
    return {
        'ot': i.get('object_type'),
        'num': i.get('num'),
        'int': i.get('int'),
        'float': i.get('float'),
        'handle': i.get('handle'),
        'index': i.get('index'),
        'text': i.get('text'),
        'raw': list(i.get('raw') or []),
    }

def scan_params(params, where):
    for p in params or []:
        e = p.get('expr')
        if not e:
            continue
        items = e['items']
        if any(i.get('object_type') == -1 and i.get('num') in need for i in items):
            print('WHERE', where, 'code', p.get('code'))
            for n, i in enumerate(items):
                print(' ', n, show_item(i))

for fi, f in enumerate(g['frames']):
    if want >= 0 and fi != want:
        continue
    def walk(evs):
        for ev in evs:
            for a in ev.get('actions', []):
                scan_params(a.get('params'), ('act', fi, a['object_type'], a['num']))
            for c in ev.get('conditions', []):
                scan_params(c.get('params'), ('cond', fi, c['object_type'], c['num']))
            walk(ev.get('children', []) or [])
    walk(f['events'])
