import math, struct
from lab import *

W = H = 0
D = 1.0  # pixels per dp
LAUNCHES = re.compile(r'START u0 \{(.*?)\} (?:with|from)')


# ---- observing ----
def focus():
    m = re.findall(r'mCurrentFocus=(.*)', sh('dumpsys window | grep mCurrentFocus'))
    m = [x for x in m if 'null' not in x] or m
    return re.sub(r'Window\{\w+ u\d+ |\}', '', m[-1]) if m else ''


def page(t=None):
    """What Parem shows: home, drawer, or the first texts of anything else."""
    t = tree() if t is None else t
    if any(n.cls == 'EditText' and n.desc.startswith('Search apps') for n in t):
        return 'drawer'
    clock = [n for n in t if n.pkg == PKG and re.fullmatch(r'\d?\d:\d\d', n.text)]
    if clock and any('Add shortcut' == n.text or re.search(r'\w{3}, \d', n.text) for n in t):
        return 'home'
    return 'other: ' + ' / '.join(texts(t, PKG))[:160]


def seen(wait=1.1):
    time.sleep(wait)
    for _ in range(12):
        f = focus()
        if f and 'null' not in f and 'nexuslauncher' not in f: break
        time.sleep(0.3)
    if PKG in f:
        return page()
    return f


def home(collapse=True):
    if collapse: sh('cmd statusbar collapse')
    key('HOME'); time.sleep(0.7)


def act(name, do, want=None, pic=True, wait=1.1, back=True):
    """Do one gesture, write down where it led, go back to Home."""
    do()
    got = seen(wait)
    s = shot(name) if pic else ''
    ok = None if want is None else bool(re.search(want, got, re.I))
    check(name, ok, f'{got} [{s}] want {want}')
    if back: home()
    return got


def sw(x1, y1, x2, y2, ms=220):
    return lambda: sh('input swipe %d %d %d %d %d' % (x1, y1, x2, y2, ms))


def nav():
    mode = LEG.get('nav')
    if mode:
        other = 'threebutton' if mode == 'gestural' else 'gestural'
        r = sh(f'cmd overlay disable com.android.internal.systemui.navbar.{other}; '
               f'cmd overlay enable com.android.internal.systemui.navbar.{mode}')
        time.sleep(4)
        check('nav mode', None, mode + ' ' + r + ' ' + sh('settings get secure navigation_mode'))


def ready():
    global W, H, D
    check('android', None, sh('getprop ro.build.version.release'))
    nav(); W, H = size()
    D = int(re.findall(r'\d+', sh('wm density'))[-1]) / 160
    rooted()
    if LEG.get('search'): sh('pm enable com.google.android.googlequicksearchbox')
    finish_setup(home=not LEG.get('undecided'))
    warm()
    if LEG.get('undecided'): launch()
    check('screen', None, f'{W}x{H} at {D}')
    shot('ready', dump=True)


def dp(n): return int(n * D)


# ---- settings ----
def gestures_page():
    home_menu(); tap('Settings', scroll=False); tap('Gestures', scroll=False); time.sleep(0.4)


def row(first):
    n = wait(first, 6)
    if not n: raise AssertionError(f'No {first}: {texts()[:20]}')
    tap(n)


def pick(app):
    """In the app picker, tap an app by name."""
    n = None
    for i in range(7):
        t = tree()
        n = next((x for x in t if x.pkg == PKG and re.sub(r'[^\w ]', '', x.text).strip() == app and x.cls != 'EditText'), None)
        if n: break
        swipe(0.5, 0.45, 0.5, 0.2)
    if not n:
        shot('picker-' + app); raise AssertionError(f'{app} not in picker: {texts()[:20]}')
    tap(n); time.sleep(0.5)


GROUP = {'Notifications': 'Navigate', 'Search': 'Navigate', 'Open widget space': 'Navigate',
         'Lock screen': 'Device', 'Camera': 'Device', 'Flashlight': 'Device'}


def assign(which, action, app=None):
    """On the Gestures page: which is the row, action the choice."""
    row(which)
    if action == 'None': row('None')
    elif action == 'Open app':
        row('Open app'); time.sleep(0.6); pick(app)
    elif which == 'Swipe down for': row(action)
    else:
        row('Choose action')
        if action in GROUP: row(GROUP[action])
        row(action)
    time.sleep(0.4)


# ---- strokes ----
def path(points, n):
    """n points spread evenly along a polyline."""
    seg = [math.dist(a, b) for a, b in zip(points, points[1:])]
    total, out = sum(seg), []
    for i in range(n):
        want, k = total * i / (n - 1), 0
        while k < len(seg) - 1 and want > seg[k]:
            want -= seg[k]; k += 1
        t = min(1, want / seg[k]) if seg[k] else 0
        (x, y), (u, v) = points[k], points[k + 1]
        out.append((x + (u - x) * t, y + (v - y) * t))
    return out


def ring(a, b, n=32):
    return [(0.5 + 0.5 * math.cos(math.radians(a + (b - a) * i / n)), 0.5 + 0.5 * math.sin(math.radians(a + (b - a) * i / n))) for i in range(n + 1)]


LETTERS = {
    'C': ring(-40, -320),
    'L': [(0, 0), (0.02, 0.5), (0.01, 0.93), (0.06, 1), (0.5, 0.99), (1, 0.98)],
    'O': ring(-85, -435),
    'N': [(0, 1), (0.03, 0.4), (0.05, 0), (0.12, 0.08), (0.9, 0.97), (0.96, 0.9), (1, 0)],
    'Z': [(0, 0), (1, 0.02), (0.02, 0.97), (1, 1)],
}
COST = [12.0]


def stroke(points, ms):
    """Real motion events in about ms. Returns the measured time."""
    n = max(8, min(60, int(ms / COST[0])))
    pts = path(points, n)
    cmd = ['a=$(date +%s%N)', 'input motionevent DOWN %d %d' % pts[0]]
    cmd += ['input motionevent MOVE %d %d' % p for p in pts[1:]]
    cmd += ['input motionevent UP %d %d' % pts[-1], 'b=$(date +%s%N)', 'echo took $(( (b-a)/1000000 ))']
    r = sh('; '.join(cmd))
    m = re.search(r'took (\d+)', r)
    took = int(m.group(1)) if m else -1
    if took > 0: COST[0] = took / (n + 1)
    if 'took' not in r or 'rror' in r: check('stroke output', None, r[:300])
    return took, n


def letter(ch, w, h, cx=0.5, cy=0.45, slant=0.0):
    pts = LETTERS[ch]
    return [(cx * W + (x - 0.5) * w + (0.5 - y) * h * slant, cy * H + (y - 0.5) * h) for x, y in pts]


# A finger on the touch device itself, so Android batches the moves itself.
TOUCH = {}


def touch_device():
    root()
    text = sh('getevent -lp')
    for block in re.split(r'add device \d+: ', text)[1:]:
        if 'ABS_MT_POSITION_X' not in block: continue
        dev = block.split()[0]
        name = re.search(r'name:\s+"(.*?)"', block).group(1)
        TOUCH.setdefault('all', []).append((dev, name))
        if 'dev' not in TOUCH or name.endswith('touch_1') or name.endswith('_1'):
            TOUCH.update(dev=dev, mx=int(re.search(r'ABS_MT_POSITION_X.*?max (\d+)', block).group(1)),
                         my=int(re.search(r'ABS_MT_POSITION_Y.*?max (\d+)', block).group(1)),
                         btn='BTN_TOUCH' in block, pressure='ABS_MT_PRESSURE' in block, major='ABS_MT_TOUCH_MAJOR' in block)
    check('touch device', None, TOUCH)
    return 'dev' in TOUCH


def play(samples):
    """samples: (ms, x, y), or (ms, None, None) to lift. Written to the kernel
    touch device at those times. Returns how long it really took."""
    ev = lambda t, c, v: struct.pack('<qqHHi', 0, 0, t, c, v)
    d = pathlib.Path('frames'); d.mkdir(exist_ok=True)
    for f in d.iterdir(): f.unlink()
    down, n = TOUCH.get('held', False), 0
    for i, (_, x, y) in enumerate(samples):
        b = ev(3, 0x2f, 0)
        if x is None:
            b += ev(3, 0x39, -1) + (ev(1, 0x14a, 0) if TOUCH['btn'] else b''); down = False
        else:
            if not down:
                n += 1
                b += ev(3, 0x39, int(time.time() * 10) % 50000 + n) + (ev(1, 0x14a, 1) if TOUCH['btn'] else b''); down = True
            b += ev(3, 0x35, round(x * TOUCH['mx'] / W)) + ev(3, 0x36, round(y * TOUCH['my'] / H))
            if TOUCH['pressure']: b += ev(3, 0x3a, 100 + i % 3)
            if TOUCH['major']: b += ev(3, 0x30, 60)
        (d / f'{i:03d}').write_bytes(b + ev(0, 0, 0))
    TOUCH['held'] = down
    sh('rm -rf /data/local/tmp/frames'); adb('push', 'frames', '/data/local/tmp/frames')
    steps = []
    for i, (ms, _, _) in enumerate(samples):
        if ms: steps.append(f'w {int(ms * 1000)}')
        steps.append(f'cat {i:03d} >&3')
    script = ('cd /data/local/tmp/frames; n() { now=$(( ($(date +%s%N)-a)/1000 )); }; '
              'w() { n; [ $1 -gt $now ] && usleep $(($1-now)); }; ' + f'exec 3>{TOUCH["dev"]}; a=$(date +%s%N); '
              + '; '.join(steps) + '; n; echo took $((now/1000))')
    r = sh(script); m = re.search(r'took (\d+)', r)
    if not m: check('finger output', None, r[:300])
    return int(m.group(1)) if m else -1


def finger(points, ms, hz=120, lift=True, start=0):
    n = max(3, int(ms * hz / 1000))
    out = [(start + ms * i / (n - 1), *p) for i, p in enumerate(path(points, n))]
    if lift: out.append((start + ms + 4, None, None))
    return play(out), n


def taps(*spots, gap=120, press=60):
    """Quick taps; gap is from one lift to the next touch."""
    t, out = 0, []
    for x, y in spots:
        out += [(t, x, y), (t + press, None, None)]; t += press + gap
    return play(out)


def fsw(x1, y1, x2, y2, ms=180):
    return lambda: finger([(x1, y1), (x2, y2)], ms)


def rooted():
    ok = touch_device()
    check('raw finger ready', ok, TOUCH)
    global sw, dbl, LEFT, RIGHT, DOWN, UP
    sw = fsw
    dbl = lambda: taps((W * 0.8, H * 0.4), (W * 0.8 + 6, H * 0.4 + 5))
    LEFT = lambda: finger([(W * 0.8, H * 0.4), (W * 0.25, H * 0.42)], 160)
    RIGHT = lambda: finger([(W * 0.25, H * 0.4), (W * 0.8, H * 0.41)], 160)
    DOWN = lambda: finger([(W * 0.7, H * 0.3), (W * 0.68, H * 0.65)], 180)
    UP = lambda: finger([(W * 0.7, H * 0.75), (W * 0.72, H * 0.4)], 180)


def warm():
    """Open the apps once, so later starts are quick and past their first screens."""
    for i in ('-a android.intent.action.DIAL', '-a android.media.action.STILL_IMAGE_CAMERA',
              '-n com.google.android.contacts/com.android.contacts.activities.PeopleActivity',
              '-n com.google.android.deskclock/com.android.deskclock.DeskClock',
              '-n com.google.android.calendar/com.android.calendar.AllInOneActivity'):
        sh('am start -W ' + i, timeout=90); time.sleep(1.2)
    home(); time.sleep(1)


# ---- parts ----
def edges_side():
    y = int(H * 0.36)
    far = int(W * 0.55)
    for d in (0, 10, 24, 60):
        act(f'right from left edge {d}dp', sw(dp(d), y, dp(d) + far, y), 'dial|contacts' if d == 60 else None)
        act(f'left from right edge {d}dp', sw(W - 1 - dp(d), y, W - 1 - dp(d) - far, y), 'camera|permission' if d == 60 else None)


def edges_side_low():
    """The same edge on the shortcut row, and near the bottom."""
    y = int(H * 0.59)
    act('right from left edge 0dp on shortcut', sw(1, y, W * 0.6, y))
    act('right from left edge 60dp on shortcut', sw(dp(60), y, dp(60) + W * 0.5, y), 'dial|contacts')
    y = int(H * 0.8)
    act('right from left edge 24dp low', sw(dp(24), y, W * 0.6, y))
    act('left to left edge, starts 60dp from it', sw(dp(62), y, 2, y, 120), 'camera|permission')


def edges_bottom():
    for d in (0, 10, 24, 40, 60, 100):
        act(f'up from bottom edge {d}dp', sw(W * 0.5, H - 1 - dp(d), W * 0.5, H - 1 - dp(d) - H * 0.35), 'drawer' if d >= 60 else None)
        if d == 0:
            act('slow up from bottom edge 0dp', sw(W * 0.5, H - 1, W * 0.5, H * 0.5, 700), None)
    act('up from bottom edge 32dp', sw(W * 0.5, H - 1 - dp(32), W * 0.5, H * 0.6), None)
    act('up from bottom left corner 40dp', sw(dp(20), H - dp(60), dp(20), H * 0.5), 'drawer')
    act('down from the very top', sw(W * 0.5, 2, W * 0.5, H * 0.4), None)
    act('down from 60dp below the top', sw(W * 0.8, dp(90), W * 0.8, H * 0.45), 'NotificationShade|StatusBar')


def tip_node():
    return wait('Swipe up for apps', 5)


def labels_tip():
    n = tip_node()
    if not check('tip shown', bool(n), n): return
    x, y = n.centre
    l, t, r, b = n.box
    act('hold tip', lambda: hold(n), 'Widgets.*Settings')
    act('left from tip', sw(W * 0.8, y, W * 0.2, y), 'camera|permission')
    act('short up from tip, 60dp in 90ms', sw(x, y, x, y - dp(60), 90), 'drawer')
    check('tip gone after the drawer opened', None, texts(tree(), PKG))


def labels_clock():
    t = tree()
    clock = next(n for n in t if re.fullmatch(r'\d?\d:\d\d', n.text) and n.pkg == PKG)
    date = next(n for n in t if re.search(r'^\w{3}, \d', n.text) and n.pkg == PKG)
    for name, n, app, title in (('clock', clock, 'clock', 'Clock app'), ('date', date, 'calendar', 'Calendar app')):
        x, y = n.centre
        act(f'tap {name}', lambda: tap(n), app)
        act(f'hold {name}', lambda: hold(n), title)
        act(f'up from {name}', sw(x, y, x, y - dp(70), 120), 'drawer')
        act(f'down from {name}', sw(x, y, x, y + H * 0.35), 'NotificationShade|StatusBar')
        act(f'left from {name}', sw(x + dp(20), y, 5, y), 'camera|permission')
        act(f'right from {name}', sw(x, y, x + W * 0.5, y), 'dial|contacts')
        act(f'hold then drag on {name}', lambda: stroke_hold(x, y, x + W * 0.5, y), title)
        act(f'slow short drag on {name}, 30dp', sw(x, y, x, y + dp(30), 400), 'home')


def stroke_hold(x1, y1, x2, y2, wait=0.8):
    sh(f'input motionevent DOWN {int(x1)} {int(y1)}; sleep {wait}; ' + '; '.join(
        f'input motionevent MOVE {int(x1 + (x2 - x1) * i / 8)} {int(y1 + (y2 - y1) * i / 8)}' for i in range(1, 9))
       + f'; input motionevent UP {int(x2)} {int(y2)}')


def add_shortcut(app):
    tap('Add shortcut', scroll=False); row('App'); time.sleep(0.8); pick(app); time.sleep(0.5)


def labels_shortcut():
    add_shortcut('Contacts')
    home(); shot('with-shortcut', dump=True)
    n = wait('Contacts', 5)
    x, y = n.centre
    act('tap shortcut', lambda: tap(n), 'contacts')
    act('hold shortcut', lambda: hold(n), 'Remove from home')
    act('up from shortcut', sw(x, y, x, y - H * 0.3), 'drawer')
    act('down from shortcut', sw(x, y, x, y + H * 0.25), 'NotificationShade|StatusBar')
    act('left from shortcut', sw(x + dp(30), y, 4, y), 'camera|permission')
    act('right from shortcut', sw(x, y, x + W * 0.5, y), 'dial|contacts')
    act('hold then drag on shortcut', lambda: stroke_hold(x, y, x, y - H * 0.3), 'Remove from home')
    act('diagonal from shortcut', sw(x, y, x + 400, y - 400), 'home')


def remove_shortcut():
    n = wait('Contacts', 5); hold(n)
    r = wait('Remove from home', 5)
    x, y = r.centre
    sh(f'input tap {x} {y}'); time.sleep(0.7)


def labels_undo():
    foot = (W // 2, int(H * 0.945) if LEG.get('nav') != 'threebutton' else int(H * 0.92))
    remove_shortcut(); shot('undo-shown', dump=True)
    n = find('Contacts removed from home', exact=False)
    if n: foot = n.centre
    check('undo strip shown', bool(n), n)
    home(); time.sleep(5)
    check('undo strip gone after 6 s', not find('removed from home', exact=False), texts(tree(), PKG))
    add_shortcut('Contacts'); home()
    for name, do, want in (
            ('up from undo', sw(*foot, foot[0], foot[1] - H * 0.3), 'drawer'),
            ('left from undo', sw(W * 0.8, foot[1], W * 0.2, foot[1]), 'camera|permission'),
            ('tap undo', lambda: tap(foot), 'home')):
        remove_shortcut(); act(name, do, want, back=name != 'tap undo')
        if name == 'tap undo': break
        time.sleep(4); home()
        add_shortcut('Contacts'); home()
    check('undo brought the shortcut back', bool(wait('Contacts', 4)), texts(tree(), PKG))


def background_taps():
    x, y = int(W * 0.8), int(H * 0.45)
    act('tap background', lambda: taps((x, y)), 'home')
    act('hold background', lambda: hold((x, y)), 'Widgets.*Settings')
    act('hold then drag on background', lambda: stroke_hold(x, y, x, y + 500), 'Widgets.*Settings')
    lock = 'Not now|Double tap'
    for gap in (60, 120, 200, 260):
        act(f'double tap background, {gap} ms apart', lambda: check('took', None, taps((x, y), (x + 8, y - 6), gap=gap)), lock, pic=gap == 120)
    act('two slow taps, 450 ms apart', lambda: taps((x, y), (x, y), gap=450), 'home', pic=False)
    act('double tap 25 dp apart', lambda: taps((x, y), (x - dp(25), y)), None, pic=False)
    act('two taps far apart', lambda: taps((x, y), (x - 300, y)), 'home', pic=False)
    act('double tap beside shortcut', lambda: taps((x, H * 0.59), (x, H * 0.59)), lock)
    act('double tap beside date', lambda: taps((x, H * 0.2), (x, H * 0.2)), lock)
    act('double tap beside clock', lambda: taps((x, H * 0.135), (x, H * 0.135)), lock)
    act('double tap clock', lambda: taps((230, H * 0.135), (230, H * 0.135)), 'clock')
    act('double tap low', lambda: taps((x, H * 0.85), (x, H * 0.85)), lock)
    act('tap then swipe up at once', lambda: play([(0, x, y), (60, None, None)] + [(180 + i * 9, x, y - i * 40) for i in range(16)] + [(330, None, None)]), 'drawer')


def quick_repeats():
    """A person who does not wait for the animations."""
    x = W * 0.7
    for i in range(3):
        UP(); time.sleep(0.8); sh('input keyevent KEYCODE_HOME'); time.sleep(0.15)
    got = act('swipe up 0.15 s after pressing Home from the drawer', UP, 'drawer')
    sh('am start -n com.google.android.deskclock/com.android.deskclock.DeskClock'); time.sleep(1.5)
    sh('input keyevent KEYCODE_HOME'); time.sleep(0.3)
    act('swipe up 0.3 s after pressing Home from an app', UP, 'drawer')
    sh('am start -n com.google.android.deskclock/com.android.deskclock.DeskClock'); time.sleep(1.5)
    sh('input keyevent KEYCODE_HOME'); time.sleep(0.8)
    act('swipe up 0.8 s after pressing Home from an app', UP, 'drawer')
    act('flick up 30 dp in 60 ms', fsw(x, H * 0.6, x, H * 0.6 - dp(30), 60), 'drawer')
    act('slow swipe up 150 dp in 900 ms', fsw(x, H * 0.6, x, H * 0.6 - dp(150), 900), 'drawer')
    act('tiny move 12 dp in 80 ms', fsw(x, H * 0.6, x, H * 0.6 - dp(12), 80), None)


def back_gestures():
    """System back from both edges on every kind of page."""
    y = H * 0.35
    back = {'left': lambda: finger([(2, y), (W * 0.5, y + 10)], 180), 'right': lambda: finger([(W - 3, y), (W * 0.5, y + 10)], 180)}
    for side in back:
        UP(); time.sleep(1.2); back[side](); time.sleep(1); shot(f'drawer-back-{side}-1'); a = page()
        if a == 'drawer': back[side](); time.sleep(1); a += ', then ' + page()
        check(f'drawer, back from the {side} edge', 'home' in a, a); home()
    home_menu(); act('menu, back from the left edge', back['left'], 'home')
    gestures_page()
    act('Gestures page, back from the left edge', back['left'], 'Appearance|Calm', back=False)
    act('Settings, back from the right edge', back['right'], 'home')
    UP(); time.sleep(1.2); key('BACK'); time.sleep(0.6)
    play([(i * 12, 2 + i * 22, y) for i in range(20)] + [(300 + i * 12, 2 + (20 - i) * 22, y) for i in range(20)] + [(560, None, None)])
    time.sleep(0.8); shot('half-back-and-return'); check('half a back swipe, then returned', None, page()); home()


def swipe_during_page_follow():
    """Widget space on swipe left follows the finger. Stop, turn back, or let Android take it."""
    gestures_page(); assign('Swipe left action', 'Open widget space'); home()
    y = H * 0.4
    finger([(W * 0.85, y), (W * 0.4, y)], 200, lift=False); shot('following'); 
    play([(0, W * 0.6, y), (30, W * 0.85, y), (60, None, None)]); time.sleep(0.8)
    act('turned back while following', lambda: None, 'home')
    finger([(W * 0.85, y), (W * 0.45, y + 30)], 200, lift=False); time.sleep(1.2)
    play([(0, W * 0.44, y + 30), (20, None, None)])
    act('widgets after a pause in the swipe', lambda: None, 'other', back=False)
    act('swipe back from widgets', RIGHT, 'home')
    act('left from the right edge 0dp with widgets', fsw(W - 1, y, W * 0.4, y), None); shot('after-edge-left')
    act('left from the right edge 30dp with widgets', fsw(W - dp(30), y, W * 0.4, y), None)
    act('left from the right edge 45dp with widgets', fsw(W - dp(45), y, W * 0.4, y), 'other')


def labels_more():
    """Labels that are not always there: the home offer and screen time."""
    n = find('Make Parem your home screen')
    if n:
        x, y = n.centre
        act('up from the home offer', fsw(x - 200, y, x - 200, y - dp(80), 120), 'drawer', back=False)
        key('BACK'); key('BACK'); launch()
        act('left from the home offer', fsw(x + 300, y, 60, y), 'camera|permission', back=False); launch()
        act('tap the home offer', lambda: tap((200, y)), None, back=False); key('BACK'); launch()
        set_home(); home()
    sh(f'appops set {PKG} GET_USAGE_STATS allow'); home(); time.sleep(1)
    sh('am start -n com.google.android.deskclock/com.android.deskclock.DeskClock'); time.sleep(3); home(); time.sleep(2)
    t = tree(); shot('with-screen-time', dump=True)
    n = next((n for n in t if n.pkg == PKG and re.fullmatch(r'(\d+h ?)?\d+m', n.text)), None)
    if not check('screen time shown', bool(n), texts(t, PKG)): return
    x, y = n.centre
    act('up from screen time', fsw(x, y, x, y - dp(60), 100), 'drawer')
    act('right from screen time', fsw(x, y, W * 0.95, y, 120), 'dial|contacts')
    act('hold screen time', lambda: hold(n), None)
    act('tap screen time', lambda: taps((x, y)), 'other')


# ---- all actions ----
def dbl():
    x, y = int(W * 0.8), int(H * 0.4)
    sh(f'input tap {x} {y}; input tap {x} {y}')


LEFT = lambda: sh('input swipe %d %d %d %d 200' % (W * 0.8, H * 0.4, W * 0.25, H * 0.4))
RIGHT = lambda: sh('input swipe %d %d %d %d 200' % (W * 0.25, H * 0.4, W * 0.8, H * 0.4))
DOWN = lambda: sh('input swipe %d %d %d %d 200' % (W * 0.7, H * 0.3, W * 0.7, H * 0.7))
UP = lambda: sh('input swipe %d %d %d %d 200' % (W * 0.7, H * 0.7, W * 0.7, H * 0.3))
WANT = {'Notifications': 'NotificationShade|StatusBar', 'Search': 'chrome|search|ResolverActivity', 'Open widget space': 'other: .*widget',
        'Camera': 'camera|permission', 'Flashlight': 'home', 'None': 'home', 'Contacts': 'contacts', 'Calendar': 'calendar', 'Clock': 'clock',
        'Focus for 25 min': 'home', 'Lock screen': 'Not now|accessib'}


def round_of(left=None, right=None, down=None, double=None):
    gestures_page()
    plan = [('Swipe left action', left, LEFT), ('Swipe right action', right, RIGHT), ('Swipe down for', down, DOWN), ('Double tap action', double, dbl)]
    for which, what, _ in plan:
        if what:
            app = what if what in ('Contacts', 'Calendar', 'Clock') else None
            assign(which, 'Open app' if app else what, app)
    shot('gestures-page', dump=True)
    check('gestures page', None, [t.replace('\n', ' ') for t in texts(tree(), PKG)])
    home()
    for which, what, do in plan:
        if what:
            act(f'{which}: {what}', do, WANT[what], wait=1.5 if what in ('Search', 'Camera') else 0.8)
    home()


def actions_one():
    round_of('Notifications', 'Search', 'Search', 'Camera')


def actions_two():
    round_of('Open widget space', 'Contacts', 'Notifications', 'Flashlight')
    torch = sh('dumpsys media.camera | grep -i torch | tail -5')
    check('torch log', None, torch)


def actions_widget_right():
    round_of('Flashlight', 'Open widget space', None, 'None')


def actions_apps():
    round_of('Calendar', 'None', None, 'Clock')


def actions_search():
    round_of('Search', 'Camera', None, 'Search')
    round_of('Camera', 'Notifications', None, 'Notifications')


def lock_decline():
    gestures_page()
    row('Swipe left action'); row('Choose action'); row('Device'); row('Lock screen'); time.sleep(0.6)
    shot('lock-consent', dump=True); check('lock consent', bool(find('Not now')), texts(tree(), PKG))
    tap('Not now'); time.sleep(0.5); shot('after-decline', dump=True)
    check('after decline', None, [t.replace('\n', ' ') for t in texts(tree(), PKG)])
    home(); act('left after declined lock', LEFT, None)


def lock_service():
    svc = f'{PKG}/com.parem.launcher.helper.MyAccessibilityService'
    gestures_page()
    for which in ('Swipe left action', 'Swipe right action', 'Double tap action'):
        assign(which, 'Lock screen')
        if find('Agree and open settings'): tap('Agree and open settings'); time.sleep(1); shot('agreed'); sh(
            f'settings put secure enabled_accessibility_services {svc}; settings put secure accessibility_enabled 1'); time.sleep(2); home(); gestures_page()
        if find('Gestures') is None: home(); gestures_page()
    shot('all-lock', dump=True); check('all lock', None, [t.replace('\n', ' ') for t in texts(tree(), PKG)])
    home(); time.sleep(3)
    for name, do in (('left', LEFT), ('right', RIGHT), ('double tap', dbl)):
        do(); time.sleep(2)
        w = sh('dumpsys power | grep mWakefulness=')
        s = shot(f'lock-{name}')
        check(f'{name} locks', 'Awake' not in w, w + s)
        sh('input keyevent KEYCODE_WAKEUP'); time.sleep(0.6); sh('wm dismiss-keyguard'); time.sleep(1.5)
        shot(f'after-lock-{name}'); home()


def focus_actions():
    round_of('Focus for 25 min', 'Contacts', None, 'Focus for 25 min')
    shot('focus-on', dump=True)


# ---- letters ----
MAP = {'C': 'Contacts', 'L': 'Clock', 'O': 'Calendar', 'N': 'Camera'}


def letters_setup():
    gestures_page()
    row('Gesture letters'); shot('letters-on', dump=True)
    for ch, app in MAP.items():
        row('Gesture letters'); row(f'{ch}  —'); time.sleep(0.6); pick(app)
    row('Gesture letters'); shot('letters-list', dump=True)
    check('letters list', None, texts(tree(), PKG)); home(); home()
    check('mappings', None, re.findall(r'GESTURE_LETTER[^/]*', ''.join(prefs().values())))


def letters_replay():
    draw = finger
    for ms in (400, 150):
        for w, h, size_name in ((520, 640, 'big'), (280, 520, 'narrow'), (230, 290, 'small')):
            for ch, app in MAP.items():
                info = []
                act(f'{ch} {size_name} {ms}ms', lambda: info.append(draw(letter(ch, w, h), ms)),
                    WANT.get(app, app), wait=0.9, pic=size_name != 'narrow')
                log('   took', info)


def letters_places():
    draw = finger
    act('O starting on the shortcut row', lambda: draw(letter('O', 420, 500, 0.3, 0.69), 350), 'calendar')
    act('L starting on the clock', lambda: draw(letter('L', 420, 700, 0.42, 0.27), 350), 'clock')
    act('N starting on the date', lambda: draw(letter('N', 420, 330, 0.36, 0.13), 350), 'camera|permission')
    act('C slanted', lambda: draw(letter('C', 420, 560, slant=0.2), 300), 'contacts')
    draw(letter('Z', 480, 560), 300); time.sleep(0.4); shot('unmapped-Z')
    check('unmapped Z', None, page()); time.sleep(1.5)
    zig = [(200, 900), (800, 1000), (250, 1150), (820, 1250), (300, 1400), (800, 1500)]
    draw(zig[:4], 300, lift=False); shot('scribble-ink'); draw(zig[4:], 100); shot('scribble-just-after'); time.sleep(1); shot('scribble-later'); check('after scribble', None, page()); home()


def letters_others():
    """Everything else with letters on."""
    act('left with letters on', LEFT, 'camera|permission'); act('right with letters on', RIGHT, 'dial|contacts')
    act('up with letters on', UP, 'drawer'); act('down with letters on', DOWN, 'NotificationShade|StatusBar')
    arc = [(W * 0.75, H * 0.8), (W * 0.72, H * 0.65), (W * 0.62, H * 0.5), (W * 0.5, H * 0.42)]
    act('curved thumb swipe up', lambda: finger(arc, 250), None)
    act('up from the tip place', sw(W * 0.5, H * 0.94, W * 0.5, H * 0.6), 'drawer')
    act('double tap with letters on', dbl, 'Not now|Double tap')
    act('hold with letters on', lambda: hold((int(W * 0.8), int(H * 0.4))), 'Widgets.*Settings')
    act('right from left edge 0dp with letters on', sw(1, H * 0.4, W * 0.6, H * 0.4), None)
    shot('clean-after-edge')
    t = tree()
    clock = next(n for n in t if re.fullmatch(r'\d?\d:\d\d', n.text) and n.pkg == PKG)
    act('tap clock with letters on', lambda: tap(clock), 'clock'); act('hold clock with letters on', lambda: hold(clock), 'Clock app')
    act('tap shortcut row with letters on', lambda: tap('Add shortcut', scroll=False), 'App.*website')


main({
    'edges': [ready, edges_side, edges_side_low, edges_bottom, swipe_during_page_follow],
    'back': [ready, back_gestures, quick_repeats, background_taps],
    'labels': [ready, labels_more, labels_clock, labels_shortcut, labels_undo],
    'shortcut': [ready, labels_tip, labels_shortcut, labels_undo],
    'actions2': [ready, actions_one, actions_search, lock_decline, lock_service, focus_actions],
    'letters': [ready, letters_setup, letters_replay, letters_places, letters_others],
})
