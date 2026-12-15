import json, collections

g = json.load(open('work/game.json'))
keys = collections.Counter()
samples = {}

def scan_params(params):
    for p in params or []:
        e = p.get('expr')
        if not e:
            continue
        if p.get('code') != 45:
            continue
        for i in e['items']:
            k = (i['object_type'], i['num'])
            keys[k] += 1
            samples.setdefault(k, i)

for f in g['frames']:
    def walk(evs):
        for ev in evs:
            for a in ev.get('actions', []):
                scan_params(a.get('params'))
            for c in ev.get('conditions', []):
                scan_params(c.get('params'))
            walk(ev.get('children', []) or [])
    walk(f['events'])

for k, n in keys.most_common(60):
    s = samples[k]
    print(k, n, 'text' if s.get('text') is not None else '', 'handle' in s and s.get('handle'),
          'int', s.get('int'), 'float', s.get('float'))
