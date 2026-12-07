"""TEST ONLY: the renderer's reference scenes (docs/progress/renderer-simplification-plan.md R1), played by
fixture_game.py --exercise scenes --scenes NAME and compared by tools/render_compare.py.

A set is a list of sessions; a session is one random-map game (its lobby: map type, start epoch, computers, Reveal
Map) and its steps, run in order:
  dict(halt=PT)                         the simulation runs to physics tick PT and stops there (fixture `halt`)
  dict(shot=NAME, at=(DX, DY), zoom=P)  the camera's focus DX, DY tiles from the session's home (the focus when
                                        the game started; abs=(X, Y) for a point of the map instead), the zoom P
                                        percent (100 the original's farthest); the frame captured as NAME.bmp
  dict(cast=CALAMITY, offset=N)         a calamity cast N tiles east of the camera's focus (fixture `cast`)
Every capture is taken with the simulation halted and the graphics thread's clock frozen (fixture `freeze`), with
the pointer held at PARK: the same build and seed give the same frame from run to run, and two renderers can be
compared pixel for pixel.

The seed (fixture_game.py --seed) and the PT rate (--pt-rate) are the set's (SEED, PT_RATE); the time factor too.
"""

SEED = 7
PT_RATE = 20
TIME_FACTOR = '4'
# the graphics thread's frozen clock (ms): the same in every run, and later than the clock (TMGetTime: ms since
# the machine started, 32 bits) so that the water's animation frame is this time's own (fixture/scene.rs); 46 days
FROZEN_MS = 4_000_000_000
# where the pointer is held during captures (window fractions: over the panel at the bottom left)
PARK = (0.04, 0.965)

# zoom levels: 100 the original's farthest, the camera.maximum_zoom_out default 200
NEAR, MID, FAR, FARTHEST = 40, 70, 100, 200

SETS = {
    # the reference set: seed 7's Small Continental map (home at about 91.5, 56.5 of 116 tiles; water at the top
    # middle and on the left, the map's corners show the sky), one computer
    'core': [
        dict(name='stone', lobby={}, ai_players=1, steps=[
            dict(halt=60),
            dict(shot='stone-home-near', at=(0, 0), zoom=NEAR),
            dict(shot='stone-home-mid', at=(0, 0), zoom=MID),
            dict(shot='stone-home-far', at=(0, 0), zoom=FAR),
            dict(shot='stone-home-farthest', at=(0, 0), zoom=FARTHEST),
            dict(shot='stone-fog-edge', at=(16, 4), zoom=FAR),
            dict(shot='stone-unexplored', abs=(40, 40), zoom=FAR),
            dict(halt=1200),
            dict(shot='stone-later-mid', at=(0, 0), zoom=MID),
            dict(cast='volcano', offset=4),
            dict(halt=1240),
            dict(shot='stone-volcano', at=(4, 0), zoom=MID),
            dict(halt=1320),
            dict(shot='stone-volcano-later', at=(4, 0), zoom=FAR),
        ]),
        dict(name='revealed', lobby={}, lobby_check={215: 1}, ai_players=1, steps=[
            dict(halt=60),
            dict(shot='map-coast', abs=(60, 100), zoom=MID),
            dict(shot='map-water', abs=(10, 60), zoom=FAR),
            dict(shot='map-island', abs=(35, 85), zoom=FARTHEST),
            dict(shot='map-sky-corner', abs=(10, 106), zoom=FAR),
            dict(shot='map-sky-far', abs=(106, 106), zoom=FARTHEST),
            dict(shot='map-forest', abs=(60, 60), zoom=MID),
            dict(halt=3600),
            dict(shot='map-home-later', at=(0, 0), zoom=FAR),
            dict(shot='map-overview', abs=(58, 58), zoom=FARTHEST),
        ]),
        dict(name='middle', lobby={183: 'Middle Ages'}, ai_players=1, steps=[
            dict(halt=60),
            dict(shot='middle-home-near', at=(0, 0), zoom=NEAR),
            dict(shot='middle-home-far', at=(0, 0), zoom=FAR),
        ]),
        dict(name='industrial', lobby={183: 'Industrial Age'}, ai_players=1, steps=[
            dict(halt=60),
            dict(shot='industrial-home-near', at=(0, 0), zoom=NEAR),
            dict(shot='industrial-home-far', at=(0, 0), zoom=FAR),
        ]),
        # the scenario editor's terrain tools on a 40 x 40 blank map (a diamond around 40, 40; tools/sim_editor's
        # script): painted terrains, raised ground and hills, the brush's highlight. No units: placing one faulted
        # the renderer in drawn_complex (a dangling model) in these runs (PORT_LEARNINGS, the renderer's scenes)
        dict(name='editor', editor=True, steps=[
            dict(edit=['tab 0', 'blank 40 40 3', 'tab 2', 'terrain 20 32 45 38 40', 'terrain 22 42 50 47 46',
                       'terrain 31 44 38 50 33', 'terrain 41 30 36 35 31', 'tab 1', 'elevation raise 3 34 52 38 48',
                       'elevation hills 2 48 52 52 48', 'elevation level 0 36 50 37 49']),
            dict(shot='editor-mid', abs=(40, 42), zoom=MID),
            dict(shot='editor-far', abs=(40, 42), zoom=FAR),
            dict(shot='editor-hills', abs=(46, 50), zoom=NEAR),
            dict(edit=['tab 2', 'brushhl 40 40 1']),
            dict(shot='editor-brush', abs=(40, 40), zoom=MID),
        ]),
        dict(name='nano', lobby={183: 'Nano Age'}, ai_players=1, steps=[
            dict(halt=60),
            dict(shot='nano-home-near', at=(0, 0), zoom=NEAR),
            dict(shot='nano-home-far', at=(0, 0), zoom=FAR),
        ]),
    ],
    # a first look: where things are (the home, the zooms) for a new seed or map type
    'survey': [
        dict(name='survey', lobby={}, ai_players=1, steps=[
            dict(halt=60),
            dict(shot='home-near', at=(0, 0), zoom=NEAR),
            dict(shot='home-far', at=(0, 0), zoom=FAR),
            dict(shot='home-farthest', at=(0, 0), zoom=FARTHEST),
            dict(shot='east-far', at=(20, 0), zoom=FAR),
            dict(shot='north-far', at=(0, 20), zoom=FAR),
        ]),
    ],
    # the whole map revealed, seen from a grid of points: where the water, the coasts and the edges are
    'survey-map': [
        dict(name='survey-map', lobby={}, lobby_check={215: 1}, ai_players=1, steps=[dict(halt=60)] + [
            dict(shot=f'grid-{x}-{y}', abs=(x, y), zoom=FARTHEST) for y in (10, 35, 60, 85, 106)
            for x in (10, 35, 60, 85, 106)
        ]),
    ],
}


def steps_named(sessions):
    """The shot names of a set, in order."""
    return [s['shot'] for session in sessions for s in session['steps'] if 'shot' in s]
