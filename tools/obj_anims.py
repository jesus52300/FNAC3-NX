import json, sys
g = json.load(open('work/game.json'))
h = int(sys.argv[1])
o = next(o for o in g['objects'] if o['handle'] == h)
print(o['name'], o.get('values'), o.get('strings'))
for a in o.get('animations', []):
    ds = [(i, d['min_speed'], d['max_speed'], d['repeat'], d['back_to'], d['frames']) for i, d in enumerate(a['directions']) if d['frames']]
    if ds: print(' anim', a['index'], ds)
