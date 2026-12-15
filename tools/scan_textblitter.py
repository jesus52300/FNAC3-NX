import json
g = json.load(open('work/game.json'))
seen = {}
def pstr(p):
    e = p.get('expr')
    if e:
        return 'E' + str([(i.get('object_type'), i.get('num'), i.get('int'), i.get('handle'), i.get('index'), (i.get('text') or '')[:16]) for i in e['items']][:8])
    if p.get('text') is not None: return repr(p.get('text'))
    return str(p.get('ints'))
for fi, f in enumerate(g['frames']):
    def walk(evs):
        for ev in evs:
            for kind, arr in (('A', ev.get('actions', [])), ('C', ev.get('conditions', []))):
                for a in arr:
                    if a['object_type'] == 33:
                        k = (kind, a['num'])
                        if k not in seen:
                            seen[k] = (fi, a.get('object_info'), [pstr(p) for p in a.get('params', [])])
            walk(ev.get('children', []) or [])
    walk(f['events'])
for k in sorted(seen):
    print(k, seen[k])
