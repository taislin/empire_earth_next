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
# editor sessions: hold pointer on the bottom frame border away from the left toolbar tabs and off the 3D terrain
EDITOR_PARK = (0.50, 0.992)
# frames taken past the first two of a shot when they differ (a frame begun before the camera moved, on a busy
# machine): the shot is the first of two in a row that agree; still differing after these, it is flagged unsteady
SETTLE_FRAMES = 4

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
    # extended R3 coverage: in-world 2D (R3.7: bars, selection rings, dragged box, building placement ghost & dotted
    # lines, floating labels), minimap region check (R3.8), pointer over 3D view (R3.9), editor grid mode, space map
    # star boxes, trilinear filtering, and orthographic camera view
    'extended': [
        dict(name='ui-world2d', lobby={}, lobby_check={215: 1}, ai_players=1, steps=[
            dict(halt=60),
            dict(box_select=(0.15, 0.15, 0.85, 0.85), halt=1000),
            dict(shot='world2d-bars', at=(0, 0), zoom=MID, minimap_check=True),
            dict(shot='pointer-3d', at=(0, 0), zoom=MID, pointer=(0.50, 0.45), minimap_check=True),
            dict(lclick=(0.32, 0.878), what='build house', sleep=0.8),
            dict(shot='world2d-placement', at=(2, 0), zoom=MID, pointer=(0.55, 0.45)),
            dict(screenevent=0x0b01, sleep=0.5),
            dict(shot='world2d-dragbox', at=(0, 0), zoom=MID, drag=(0.20, 0.25, 0.72, 0.62)),
            dict(camera='home', sleep=0.3),
            dict(lclick=(0.42, 0.46), what='select capitol', sleep=0.8),
            dict(shot='world2d-damaged-bldg', at=(0, 0), zoom=MID, minimap_check=True),
        ]),
        # floating unit label & non-own hover (R3.7): allied AI on Team 1 shares line-of-sight from PT 0 (a 2nd AI on
        # Team 2 keeps the match live), so hovering over the allied AI's capitol populates debug_unit & debug_text in
        # fill.rs (both classic and wgpu skip DrawLabels text when command_type != 0 per classic 0x516692)
        dict(name='labels', lobby={62: '1', 63: '1', 64: '2'}, lobby_check={215: 1}, ai_players=2, steps=[
            dict(halt=60),
            dict(shot='world2d-labels', abs=(92.5, 57.0), zoom=MID, pointer=(0.55, 0.51)),
        ]),
        dict(name='ortho', lobby={}, ai_players=1, steps=[
            dict(halt=60),
            dict(screenevent=0x0b1f, sleep=0.1),
            dict(screenevent=0x0b1f, sleep=5.0),
            dict(shot='ortho-home-mid', at=(0, 0), zoom=MID),
            dict(shot='ortho-home-far', at=(0, 0), zoom=FAR),
        ]),
        dict(name='editor-grid', editor=True, steps=[
            dict(edit=['tab 0', 'blank 40 40 3', 'tab 2', 'terrain 20 32 45 38 40', 'terrain 22 42 50 47 46',
                       'terrain 31 44 38 50 33', 'terrain 41 30 36 35 31', 'tab 1', 'elevation raise 3 34 52 38 48',
                       'elevation hills 2 48 52 52 48', 'elevation level 0 36 50 37 49']),
            dict(key=0x14, ms=120, sleep=0.8),
            dict(shot='editor-grid-mid', abs=(40, 42), zoom=MID),
            dict(shot='editor-grid-far', abs=(40, 42), zoom=FAR),
        ]),
        dict(name='space', lobby={179: 'Planets Small', 183: 'Space Age'}, lobby_check={215: 1}, ai_players=1, steps=[
            dict(halt=60),
            dict(shot='space-home-mid', at=(0, 0), zoom=MID),
            dict(shot='space-home-far', at=(0, 0), zoom=FAR),
            dict(shot='space-stars-farthest', abs=(58, 58), zoom=FARTHEST),
        ]),
        dict(name='trilinear', lobby={}, ai_players=1, config=['graphics.trilinear_filter=true'], steps=[
            dict(halt=60),
            dict(shot='trilinear-home-near', at=(0, 0), zoom=NEAR),
            dict(shot='trilinear-home-far', at=(0, 0), zoom=FAR),
        ]),
    ],
    # the procedural models (R4.5b step 3, built in Rust since): the earthquake's mesh, the hurricane's rain, the
    # computer's base later, and placed farms (their ground and crops); the selection rings are the extended set's
    'procmodels': [
        dict(name='procmodels', lobby={}, lobby_check={215: 1}, ai_players=1, steps=[
            dict(halt=60),
            dict(cast='earthquake', offset=4),
            dict(halt=140),
            dict(shot='pm-quake', at=(4, 0), zoom=MID),
            dict(cast='hurricane', offset=4),
            dict(halt=220),
            dict(shot='pm-hurricane', at=(4, 0), zoom=MID),
            dict(halt=3600),
            dict(shot='pm-overview', abs=(58, 58), zoom=FARTHEST),
            dict(shot='pm-overview-far', abs=(30, 60), zoom=FAR),
        ]),
        # farms up close (their ground and crops: R4.5b step 3 rest, built in Rust): the computer builds none in the
        # games above, so two are placed in the scenario editor on a blank map
        dict(name='farms', editor=True, steps=[
            dict(edit=['tab 0', 'blank 40 40 3', 'place 1 42 40 40 0', 'place 1 42 44 37 0']),
            dict(shot='pm-farm-near', abs=(41, 39), zoom=NEAR),
            dict(shot='pm-farm-mid', abs=(41, 39), zoom=MID),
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
    # two games in one session: verifies persistent static models survive map_destroy() (`clear_dynamic_meshes`)
    # and the second game retains Game 1's static draw share (`total_static / (total_static + total_dynamic)`).
    'two-games': [
        dict(name='two-games', lobby={}, ai_players=1, render_stats=1, steps=[
            dict(halt=60),
            dict(shot='two-games-g1-near', at=(0, 0), zoom=NEAR),
            dict(restart_game=60),
            dict(shot='two-games-g2-near', at=(0, 0), zoom=NEAR),
            dict(shot='two-games-g2-mid', at=(0, 0), zoom=MID),
            dict(assert_static_draws=True),
        ]),
    ],
}


def steps_named(sessions):
    """The shot names of a set, in order."""
    return [s['shot'] for session in sessions for s in session['steps'] if 'shot' in s]
