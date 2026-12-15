import json, sys
g = json.load(open('work/game.json'))
fi = int(sys.argv[1])
f = g['frames'][fi]
objs = {o['handle']: o for o in g['objects']}
for inst in f['instances']:
    o = objs.get(inst.get('object_info'), {})
    anims = o.get('animations') or []
    a0 = anims[0] if anims else {}
    d0 = (a0.get('directions') or [{}])[0]
    print(inst['handle'], inst['object_info'], o.get('name'), 'at', inst.get('x'), inst.get('y'),
          'anim', inst.get('animation', 0), 'dir', inst.get('direction', 0),
          'spd', d0.get('min_speed'), d0.get('max_speed'), 'frames', d0.get('frames'), 'all', len(anims))
