"""Linux window smoke test for a test-profile game. Runs in a private Xvfb and a harness slot.

    python3 -I tools/harness/window_smoke.py --exe build/game-test/ee-aoc --data build/data-root

Uses X11 requests and XTest input. The fixture places the game's virtual cursor and provides frame readback.
Requires xvfb-run, libX11 and libXtst. No window manager or external desktop utilities needed.
"""
import argparse
import ctypes as ct
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import time

sys.path.insert(0, str(Path(__file__).resolve().parent))
import fixture_game as fg
import slot

# ee_base::plat_ui::event. Each check consumes only events logged after its own request.
RESIZE, FOCUS_IN, FOCUS_OUT = 3, 4, 5
KEY_DOWN, KEY_UP, TEXT = 9, 10, 11
MOVE, DOWN, UP, WHEEL = 13, 14, 15, 16
EVENT = re.compile(r"EE-WINDOW-EVENT (\d+) \(key (\d+)/(\d+), text '(.*?)'\) ui (\d) window (\d+)x(\d+)")


class Display:
    """The only application in this X server is the staged game."""

    def __init__(self):
        x = self.x = ct.CDLL('libX11.so.6')
        t = self.test = ct.CDLL('libXtst.so.6')
        ptr, win, integer, uint = ct.c_void_p, ct.c_ulong, ct.c_int, ct.c_uint
        x.XOpenDisplay.restype = ptr
        x.XDefaultRootWindow.argtypes = [ptr]
        x.XDefaultRootWindow.restype = win
        x.XQueryTree.argtypes = [ptr, win, ptr, ptr, ptr, ptr]
        x.XGetGeometry.argtypes = [ptr, win, ptr, ptr, ptr, ptr, ptr, ptr, ptr]
        x.XMoveWindow.argtypes = [ptr, win, integer, integer]
        x.XResizeWindow.argtypes = [ptr, win, uint, uint]
        x.XGrabPointer.argtypes = [ptr, win, integer, uint, integer, integer, win, win, win]
        x.XUngrabPointer.argtypes = [ptr, win]
        x.XSetInputFocus.argtypes = [ptr, win, integer, win]
        x.XGetInputFocus.argtypes = [ptr, ptr, ptr]
        x.XKeysymToKeycode.argtypes = [ptr, win]
        x.XKeysymToKeycode.restype = ct.c_ubyte
        x.XSync.argtypes = [ptr, integer]
        x.XCloseDisplay.argtypes = [ptr]
        x.XFree.argtypes = [ptr]
        t.XTestFakeRelativeMotionEvent.argtypes = [ptr, integer, integer, win]
        t.XTestFakeButtonEvent.argtypes = t.XTestFakeKeyEvent.argtypes = [ptr, uint, integer, win]
        self.d = x.XOpenDisplay(None)
        if not self.d:
            raise RuntimeError('XOpenDisplay failed')
        self.root = x.XDefaultRootWindow(self.d)

    def close(self):
        self.x.XCloseDisplay(self.d)

    def grabbed(self):
        # A second client can only grab an unowned pointer. Release it immediately on success.
        status = self.x.XGrabPointer(self.d, self.root, 0, 0, 1, 1, 0, 0, 0)
        if status == 0:
            self.x.XUngrabPointer(self.d, 0)
            self.sync()
        elif status != 1:  # AlreadyGrabbed
            raise RuntimeError(f'XGrabPointer failed with status {status}')
        return status == 1

    def find(self, size):
        children = ct.POINTER(ct.c_ulong)()
        count = ct.c_uint()
        if not self.x.XQueryTree(self.d, self.root, ct.byref(ct.c_ulong()), ct.byref(ct.c_ulong()),
                                 ct.byref(children), ct.byref(count)):
            raise RuntimeError('XQueryTree failed')
        try:
            windows = {wid: self.geometry(wid) for wid in children[:count.value]}
        finally:
            self.x.XFree(children)
        matches = [wid for wid, rect in windows.items() if rect[2:] == tuple(size)]
        if len(matches) != 1:
            raise RuntimeError(f'expected one {size} game window, found {windows}')
        self.window = matches[0]
        # A window manager would normally keep the enlarged startup window on screen.
        self.x.XMoveWindow(self.d, self.window, 0, 0)
        self.sync()

    def geometry(self, wid):
        x, y = ct.c_int(), ct.c_int()
        w, h = ct.c_uint(), ct.c_uint()
        args = (ct.c_ulong(), x, y, w, h, ct.c_uint(), ct.c_uint())
        if not self.x.XGetGeometry(self.d, wid, *(ct.byref(v) for v in args)):
            raise RuntimeError(f'XGetGeometry failed for window {wid}')
        return x.value, y.value, w.value, h.value

    def sync(self):
        self.x.XSync(self.d, 0)

    def focus(self, wid):
        self.x.XSetInputFocus(self.d, wid, 2, 0)  # RevertToParent, CurrentTime
        actual = ct.c_ulong()
        self.x.XGetInputFocus(self.d, ct.byref(actual), ct.byref(ct.c_int()))
        if actual.value != wid:
            raise RuntimeError(f'X focus is {actual.value}, expected {wid}')

    def resize(self, size):
        self.x.XResizeWindow(self.d, self.window, *size)
        if self.geometry(self.window)[2:] != size:
            raise RuntimeError(f'X resize to {size} failed')

    def move(self, dx, dy):
        if not self.test.XTestFakeRelativeMotionEvent(self.d, dx, dy, 0):
            raise RuntimeError('XTest motion failed')
        self.sync()

    def press(self, code, key=False):
        send = self.test.XTestFakeKeyEvent if key else self.test.XTestFakeButtonEvent
        if key:
            code = self.x.XKeysymToKeycode(self.d, code)
        if not code or not send(self.d, code, 1, 0):
            raise RuntimeError('XTest press failed')
        self.sync()
        try:
            time.sleep(0.08)
        finally:
            send(self.d, code, 0, 0)
            self.sync()


def cursor_deltas(origin, horizontal, vertical):
    """Track the drawn cursor in the static upper-left corner, away from changing menu highlights.

    The three cursor locations do not overlap. Each changed pixel belongs to the frame
    that differs from the other two. Measure the two moves separately to catch swapped axes.
    """
    width, height, a = fg.bmp_pixels(origin)
    _, _, b = fg.bmp_pixels(horizontal)
    _, _, c = fg.bmp_pixels(vertical)
    points = [[], [], []]
    for y in range(height // 3):
        for x in range(width // 3):
            first, second, third = a(x, y), b(x, y), c(x, y)
            if first != second == third:
                points[0].append((x, y))
            elif second != first == third:
                points[1].append((x, y))
            elif third != first == second:
                points[2].append((x, y))
    if not all(points):
        raise RuntimeError('did not find three distinct cursor positions')
    bounds = [(min(xs), min(ys)) for xs, ys in (zip(*group) for group in points)]
    return [(x1 - x0, y1 - y0) for (x0, y0), (x1, y1) in zip(bounds, bounds[1:])]


def exercise(g, x, evidence):
    problems = []

    def check(label, request, expected):
        start = len(g.game_output())
        request()
        deadline = time.monotonic() + 15
        settled = None
        while True:
            g.check_alive()
            events = EVENT.findall(g.game_output()[start:])
            kinds = [int(row[0]) for row in events]
            evidence['events'][label] = events
            if all(kind in kinds for kind in expected):
                # Check the whole burst, including packets delivered on a later event-loop pass.
                if settled is None:
                    settled = time.monotonic() + 0.2
                if time.monotonic() < settled:
                    time.sleep(0.05)
                    continue
                observed = [kind for kind in kinds if kind in expected]
                if observed != expected:
                    problems.append(f'{label} expected ordered events {expected}, received {kinds}')
                g.note(f'{label} received {kinds}')
                return events
            if time.monotonic() >= deadline:
                raise RuntimeError(f'{label} expected events {expected}, received {kinds}')
            time.sleep(0.05)

    def grab(label, expected):
        # Focus and the input-system suspend/resume run on different threads.
        deadline = time.monotonic() + 3
        while True:
            g.check_alive()
            evidence[label] = x.grabbed()
            if evidence[label] == expected or time.monotonic() >= deadline:
                return
            time.sleep(0.1)

    def frame(name):
        fg.wait_iced_synced(g, name)
        image = g.capture(name)
        evidence['frames'][name] = fg.bmp_pixels(image)[:2]
        return image

    def click(form, name, destination):
        index, widgets = fg.widget(g, form, name, name)
        rect = tuple(map(round, widgets[index]['rect']))
        left, top, w, h = rect
        # This game integrates relative motion into a separate cursor using its sensitivity setting.
        # Place that cursor at the measured button center, then issue a native XTest press and release.
        fg.fixture_driver.pointer(g, form, (left + w / 2) / size[0], (top + h / 2) / size[1])
        check(name, lambda: x.press(1), [DOWN, UP])
        g.wait(lambda st: st['form'] == st.get('iced_top_form') == destination, name, 30)
        return rect

    g.wait(lambda s: s['form'] == s.get('iced_top_form') == fg.MAIN, 'main menu', 180)
    size = fg.fixture_driver.window_state(g)['window']
    x.find(size)
    x.focus(x.window)
    frame('menu')
    # Normalize the smallest movement observed by the game's input scaler on both axes.
    check('prime', lambda: x.move(1, 1), [MOVE])
    fg.fixture_driver.pointer(g, fg.MAIN, 0.10, 0.08)
    origin = frame('origin')
    check('horizontal', lambda: x.move(52, 0), [MOVE])
    horizontal = frame('horizontal')
    check('vertical', lambda: x.move(0, 39), [MOVE])
    deltas = cursor_deltas(origin, horizontal, frame('vertical'))
    g.note(f'cursor displacement {deltas}')
    evidence['cursor_deltas'] = deltas
    # Measured in the SDL baseline with default sensitivity at the pinned Xvfb resolution.
    if deltas != [(65, 0), (0, 48)]:
        problems.append(f'unexpected in-game cursor movement {deltas}')
    check('wheel', lambda: x.press(4), [WHEEL])
    grab('grab-before', True)
    check('focus-out', lambda: x.focus(x.root), [FOCUS_OUT])
    grab('grab-away', False)
    check('focus-in', lambda: x.focus(x.window), [FOCUS_IN])
    grab('grab-after', True)
    for label, target in [('resized', (size[0] + 80, size[1] + 60)), ('restored', size)]:
        events = check(label, lambda: x.resize(target), [RESIZE])
        # log_line prints the first two event data words as key fields for every event type.
        actual = next((int(row[1]), int(row[2])) for row in events if int(row[0]) == RESIZE)
        if actual != target:
            raise RuntimeError(f'{label} expected {target} pixels, got {actual}')
        frame(label)
    click(fg.MAIN, 'game_tools', fg.EDITORS)
    click(fg.EDITORS, 'campaign_editor', fg.CAMPAIGN_EDITOR)
    left, top, w, h = click(fg.CAMPAIGN_EDITOR, 'ce_input_name', fg.CAMPAIGN_EDITOR)
    fg.fixture_driver.pointer(g, fg.CAMPAIGN_EDITOR, 0.4, 0.4)
    before = frame('before-text')
    for char, scan in [('a', 30), ('b', 48), ('c', 46)]:
        events = check(char, lambda: x.press(ord(char), key=True), [KEY_DOWN, TEXT, KEY_UP])
        for kind, code, vk, text, *_ in events:
            if int(kind) == TEXT and text != char:
                raise RuntimeError(f'expected committed {char!r}, got {text!r}')
            if int(kind) in (KEY_DOWN, KEY_UP) and (int(code), int(vk)) != (scan, ord(char.upper())):
                raise RuntimeError(f'unexpected key codes for {char}: {code}/{vk}')
    after = frame('typed')
    changed, _ = fg.changed(before, after, (left, top, left + w, top + h), step=1)
    evidence['changed_pixels'] = changed
    if not changed:
        raise RuntimeError('typing did not change the campaign name')
    grabs = [evidence[key] for key in ('grab-before', 'grab-away', 'grab-after')]
    if grabs != [True, False, True]:
        problems.append(f'expected pointer grab, release and recapture across focus change, got {grabs}')
    if problems:
        raise RuntimeError(', '.join(problems))
    if errors := fg.gx_errors(g):
        raise RuntimeError(f'graphics errors: {errors}')
    g.check_alive()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--exe', type=Path, default=fg.default_exe())
    parser.add_argument('--data', type=Path)
    parser.add_argument('--out', type=Path)
    parser.add_argument('--under-xvfb', action='store_true', help=argparse.SUPPRESS)
    args = parser.parse_args()
    if not args.under_xvfb:
        # Match the 4:3 logical UI at the game's default 80% desktop size.
        command = ['xvfb-run', '-a', '-s', '-screen 0 1280x960x24', sys.executable, '-I', *sys.argv, '--under-xvfb']
        return slot.run(command, owner='window-smoke') if slot.current() is None else subprocess.call(command)

    os.environ.pop('WAYLAND_DISPLAY', None)
    os.environ.pop('WAYLAND_SOCKET', None)
    args.slot = None
    args.out_kind = 'window_smoke'
    fg.use_slot(args)
    args.pt_rate = args.seed = args.time_factor = None
    args.no_render = False
    args.timeout = 300
    args.config = []
    args.extra_env = dict(EE_WINDOW_EVENT_LOG='1', LP_NUM_THREADS='3')
    out = Path(args.out).resolve()
    out.mkdir(parents=True, exist_ok=True)
    fg.stage(args, fg.data_tree(args))
    result = dict(exe=str(args.exe.resolve()), result='FAIL', frames={}, events={})
    x = Display()
    g = fg.Game(args, out)
    try:
        exercise(g, x, result)
        result['result'] = 'PASS'
    except Exception as error:
        result['error'] = str(error)
        raise
    finally:
        x.close()
        g.stop()
        (out / 'summary.json').write_text(json.dumps(result, indent=2) + '\n')
        print(f"RESULT {result['result']} {out}")
    return 0


if __name__ == '__main__':
    sys.exit(main())
