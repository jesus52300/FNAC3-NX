import json, sys

g = json.load(open('work/game.json'))
which = [int(x) for x in sys.argv[1:]] or [4, 6, 59]

for fi in which:
    f = g['frames'][fi]
    print('=== frame', fi, f['name'], 'events', len(f['events']))
    def walk(evs, depth=0):
        for ev in evs:
            for a in ev.get('actions', []):
                if a['object_type'] == -3 or (a['object_type'] == -1 and a['num'] in (2, 3, 4, 5)):
                    ints = [p.get('ints') for p in a['params'] if p.get('ints')]
                    print('  ' * depth, 'ACT', a['object_type'], a['num'], ints,
                          'line', ev.get('line'), 'groups', ev.get('group_path'))
            walk(ev.get('children', []) or [], depth + 1)
    walk(f['events'])
