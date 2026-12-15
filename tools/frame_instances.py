import json, sys

g = json.load(open('work/game.json'))
fi = int(sys.argv[1])
f = g['frames'][fi]

objs = {o['handle']: o for o in g['objects']}
for inst in f['instances']:
    info = inst.get('object_info')
    o = objs.get(info, {})
    if o.get('text_blitter'):
        print('INST', inst.get('handle'), 'info', info, 'name', o.get('name'), 'pos', inst.get('x'), inst.get('y'))
        print('  text_blitter', o['text_blitter'])
        print('  inst fields', {k: v for k, v in inst.items() if k not in ('x', 'y')})
        print('  values', o.get('values'), 'strings', o.get('strings'))
