import json, collections

g = json.load(open('work/game.json'))
names = {i: f['name'] for i, f in enumerate(g['frames'])}
print('total frames', len(names))
for i in (6, 8, 20, 24, 26, 43, 49, 59, 66, 67, 68, 69, 70):
    print(i, names.get(i))

print()
print('actions that name frame 59:')
for fi, f in enumerate(g['frames']):
    def walk(evs, depth=0):
        for ev in evs:
            for a in ev.get('actions', []):
                if a['object_type'] == -3 and a['num'] == 2:
                    ints = [p.get('ints') for p in a['params'] if p.get('ints')]
                    if any(59 in x for x in ints):
                        print('  frame', fi, f['name'], 'line', ev.get('line'),
                              'groups', ev.get('group_path'), 'params',
                              [(p.get('ints'), p.get('text'),
                                [(i['object_type'], i['num'], i.get('int'), i.get('text'))
                                 for i in (p.get('expr') or {}).get('items', [])])
                               for p in a['params']])
            walk(ev.get('children', []) or [], depth + 1)
    walk(f['events'])
