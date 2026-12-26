from base import *

# --- Fingers on the touch device itself. They stay down between calls.

TOUCH, DOWN, IDS = {}, set(), [int(time.time()) % 50000]


def touch_device():
    for block in re.split(r'add device \d+: ', sh('getevent -lp'))[1:]:
        if 'ABS_MT_POSITION_X' not in block: continue
        dev = block.split()[0]; name = re.search(r'name:\s+"(.*?)"', block).group(1)
        if 'dev' not in TOUCH or name.endswith('_1'):
            TOUCH.update(dev=dev, name=name, mx=int(re.search(r'ABS_MT_POSITION_X.*?max (\d+)', block).group(1)), my=int(re.search(r'ABS_MT_POSITION_Y.*?max (\d+)', block).group(1)),
                         btn='BTN_TOUCH' in block, pressure='ABS_MT_PRESSURE' in block, major='ABS_MT_TOUCH_MAJOR' in block)
    check('raw finger', 'dev' in TOUCH, TOUCH)


def ev(t, c, v): return struct.pack('<qqHHi', 0, 0, t, c, v)


def play(steps):
    """steps: (ms, {finger: (x, y), or None to lift})."""
    w, h = size(); data = b''
    if 'player' not in TOUCH: adb('push', build('player'), '/data/local/tmp/player'); sh('chmod 755 /data/local/tmp/player'); TOUCH['player'] = True
    for i, (ms, slots) in enumerate(steps):
        b, had = b'', bool(DOWN)
        for s, p in slots.items():
            b += ev(3, 0x2f, s)
            if p is None:
                b += ev(3, 0x39, -1); DOWN.discard(s); continue
            if s not in DOWN: IDS[0] += 1; b += ev(3, 0x39, IDS[0]); DOWN.add(s)
            b += ev(3, 0x35, round(p[0] * TOUCH['mx'] / w)) + ev(3, 0x36, round(p[1] * TOUCH['my'] / h))
            if TOUCH['pressure']: b += ev(3, 0x3a, 100 + i % 3)
            if TOUCH['major']: b += ev(3, 0x30, 60)
        if TOUCH['btn'] and had != bool(DOWN): b += ev(1, 0x14a, int(bool(DOWN)))
        b += ev(0, 0, 0); data += struct.pack('<ii', int(ms * 1000), len(b)) + b
    f = pathlib.Path('frames.bin'); f.write_bytes(data); adb('push', f, '/data/local/tmp/frames.bin')
    r = sh(f'/data/local/tmp/player /data/local/tmp/frames.bin {TOUCH["dev"]}'); m = re.search(r'took (\d+) late (\d+)', r)
    if not m or 'failed' in r: check('finger output', None, r[:300])
    elif int(m.group(2)) > 25: LATE.append(r)
    return int(m.group(1)) if m else -1


LATE = []


def glide(paths, ms, rest=0, lift=True, hz=120):
    """Move each finger along its points in the same time, after resting."""
    n = max(3, int(ms * hz / 1000)); out = []
    def at(points, f):
        k = f * (len(points) - 1); i = min(int(k), len(points) - 2) if len(points) > 1 else 0
        if len(points) == 1: return points[0]
        (x, y), (u, v) = points[i], points[i + 1]; return x + (u - x) * (k - i), y + (v - y) * (k - i)
    if rest: out.append((0, {s: p[0] for s, p in paths.items()}))
    out += [(rest + ms * i / (n - 1), {s: at(p, i / (n - 1)) for s, p in paths.items()}) for i in range(n)]
    if lift: out.append((rest + ms + 5, {s: None for s in paths}))
    return play(out)


def lift(): return play([(0, {s: None for s in sorted(DOWN)})]) if DOWN else None


# --- 2. Edit mode

def two(where):
    if where == 'space':
        open_space(); add('size box', 'Size box'); add('tap counter', 'Tap counter'); set_prefs(**SIDES); to_space()
    else:
        set_prefs(**SIDES, HOME_APPS_NUM=('int', 2)); to_space(); add('size box', 'Size box', on_home=True); time.sleep(1); to_space(); add('tap counter', 'Tap counter', on_home=True); time.sleep(1); go_home()
    p = probe(); check(f'{where}: two widgets', len(p['drawn']) == 2 and p['page'] == where, p); shot(f'{where}-normal', dump=True)


def back_to(where):
    p = probe()
    for _ in range(3):
        if p['page'] == where and not p['focus'].count('Popup'): return p
        go_home(); p = to_space() if where == 'space' else probe()
    return p


def enter(where, i=1):
    p = back_to(where)
    if editing(p): return p
    tap(find(f'Widget {i} options')); tap('Resize widgets', scroll=False); time.sleep(0.3); p = probe()
    if not editing(p): check(f'{where}: edit mode did not start', False, p); shot('no-edit-mode', dump=True)
    return p


def look(where, theme):
    t = tree(); b = bars(t); shot(f'{where}-{theme}-normal'); p0 = probe()
    tap(b[0]); shot(f'{where}-{theme}-options', dump=True); x = texts(pkg=PKG); check(f'{where} {theme}: a tap on a bar opens the options', 'Resize widgets' in x and 'Remove widget' in x, x); key('BACK')
    hold(b[1]); x = texts(pkg=PKG); check(f'{where} {theme}: a hold on a bar opens the options', 'Resize widgets' in x and 'Remove widget' in x, x)
    n = find('Resize widgets'); sh('input tap %d %d' % n.centre)
    for i in range(3): time.sleep(0.25); shot(f'{where}-{theme}-edit-{i}')
    p = probe(); check(f'{where} {theme}: Resize widgets starts edit mode', editing(p) and p['page'] == where, (p0['bars'], p['bars'])); time.sleep(4); shot(f'{where}-{theme}-edit-later', dump=True)
    b2 = bars(); check(f'{where} {theme}: bars', None, (b, b2)); key('BACK')


def resize(where):
    for name, side, dy in (('taller, from the middle', 0.5, 230), ('shorter, from the left end', 0.1, -190), ('from the right end', 0.9, 120)):
        p0 = enter(where); b = bars()[0]; x, y = int(size()[0] * side), b.centre[1]; time.sleep(3)
        glide({0: [(x, y), (x, y + dy)]}, 500, lift=False); p1 = probe(); s = shot(f'{where}-mid-drag-{dy}'); lift(); time.sleep(0.8); p2 = probe(); d = p1['drawn'][0] - p0['drawn'][0]
        check(f'{where}: {name}: the widget follows the finger', abs(d - dy) < 30, f"finger {dy}, widget {d} px [{s}]"); check(f'{where}: {name}: saved on release only', p1['heights'] == p0['heights'] and p2['heights'] != p0['heights'], (p0['heights'], p1['heights'], p2['heights']))
        check(f'{where}: {name}: still in edit mode', editing(p2) and p2['page'] == where and p2['windows'] == p0['windows'], p2)
    b = bars()[0]; x, y = b.centre; p = probe(f'input swipe {x} {y} {x - 380} {y + 8} 250; sleep 1'); check(f'{where}: a sideways drag on a bar in edit mode does nothing', p['page'] == where and editing(p) and p['heights'] == p2['heights'] and p['windows'] == p2['windows'], p)
    film(f'{where}-resize-film', lambda: glide({0: [(x, y), (x, y + 160), (x, y - 60)]}, 1400), 6); f = probe(); key('BACK'); go_home(); z = back_to(where); check(f'{where}: the new height is still there after leaving', z['heights'] == f['heights'] and z['drawn'] == f['drawn'], (f, z))


def order(where='space'):
    p0 = enter(where); a, b = bars()[:2]
    sh(f'input draganddrop {a.centre[0]} {a.centre[1]} {b.centre[0]} {b.centre[1] - 90} 1500'); time.sleep(1.5); p1 = probe(); shot('reordered', dump=True)
    check('hold and drag reorders in edit mode', p1['ids'] != p0['ids'], (p0['ids'], p1['ids'])); check('still in edit mode after a reorder', editing(p1), p1)
    b = bars()[0]; x, y = b.centre; glide({0: [(x, y), (x, y + 150)]}, 400); time.sleep(0.8); p2 = probe(); check('resize straight after a reorder', p2['heights'] != p1['heights'], (p1['heights'], p2['heights']))
    b = bars()[0]; hold(b); p3 = probe(); shot('hold-in-edit'); check('a hold without a move in edit mode opens nothing', p3['windows'] == p2['windows'] and editing(p3) and p3['ids'] == p2['ids'], p3)
    key('BACK'); p4 = back_to(where); a, b = bars()[:2]; sh(f'input draganddrop {a.centre[0]} {a.centre[1]} {b.centre[0]} {b.centre[1] - 90} 1500'); time.sleep(1); p5 = probe(); s = shot('drag-in-normal')
    check('hold and drag in normal mode does not reorder or resize', p5['ids'] == p4['ids'] and p5['heights'] == p4['heights'], f"{p5} [{s}] {texts(pkg=PKG)[:6]}"); key('BACK')
    sh('settings put global animator_duration_scale 0'); go_home(); enter(where); shot('no-animations-edit'); a = bars()[0]; q = probe(); hold(a); r = probe(); check('animations off: a hold in edit mode does nothing', r['windows'] == q['windows'] and editing(r) and r['ids'] == q['ids'], r)
    x, y = a.centre; glide({0: [(x, y), (x, y - 120)]}, 400); time.sleep(0.8); r = probe(); check('animations off: dragging still resizes', r['heights'] != q['heights'], (q['heights'], r['heights'])); sh('settings put global animator_duration_scale 1'); key('BACK')


def after_end(where, name, want=None):
    p = probe(); shot(f'{where}-end-{name}')
    if want: check(f'{where}: {name}: page', p['page'] == want, f"{p['page']}, wanted {want}")
    else: check(f'{where}: {name}: page', None, p['page'])
    p = back_to(where); check(f'{where}: {name} ends edit mode', not editing(p) and len(p['bars']) == 2, p['bars']); ok = []
    for dy in (260, -260):
        x, y = bars()[0].centre; q = probe(f'input swipe {x} {y} {x} {y + dy} 250; sleep 0.9'); ok.append(q['heights'] == p['heights'] and q['ids'] == p['ids'])
        if q['page'] != where: back_to(where)
    check(f'{where}: after {name} a swipe on a bar does not resize', all(ok), (p['heights'], q['heights']))


def taps_shown(): return next((n for n in tree() if n.text.startswith('Taps ')), None)


def ends(where):
    w, h = size(); other = 'home' if where == 'space' else 'space'
    enter(where); key('BACK'); after_end(where, 'Back', where)
    enter(where); key('HOME'); time.sleep(0.5); after_end(where, 'Home', 'home')
    enter(where); n = taps_shown(); tap((w // 4, n.centre[1])); time.sleep(0.6); m = taps_shown(); check(f'{where}: the tap that ends edit mode does not reach the widget', m and m.text == n.text, (n.text, m and m.text)); after_end(where, 'tap on a widget', where)
    n = taps_shown(); tap((w // 4, n.centre[1])); time.sleep(1); m = taps_shown(); check(f'{where}: the next tap reaches the widget', m and m.text != n.text, (n.text, m and m.text))
    enter(where); n = find('TOP') or bars()[0]; tap((w // 4, n.centre[1] + 40)); after_end(where, 'tap on the other widget', where)
    # On Home beside the clock, in Widget space below everything.
    if where == 'space': spot = (w // 2, int(h * .86))
    else: c = next(n for n in tree() if re.fullmatch(r'\d+:\d\d', n.text)); spot = (int(w * .92), c.centre[1])
    p0 = enter(where); tap(spot); p = probe(); check(f'{where}: a tap on the background opens nothing', p['windows'] == p0['windows'], p); after_end(where, 'tap on the background', where)
    p0 = enter(where); hold(spot); p = probe(); x = texts(pkg=PKG); check(f'{where}: a hold on the background opens the menu', p['windows'] > p0['windows'], x[:8]); check(f'{where}: the menu ends edit mode at once', not editing(p), p['bars']); shot(f'{where}-menu'); key('BACK'); after_end(where, 'opening the menu', where)
    p0 = enter(where); n = taps_shown(); hold((w // 4, n.centre[1])); p = probe(); check(f'{where}: a hold on a widget opens its options and ends edit mode', p['windows'] > p0['windows'] and not editing(p), (p, texts(pkg=PKG)[:6])); key('BACK'); after_end(where, 'hold on a widget', where)
    p0 = enter(where); tap(bars()[0]); p = probe(); check(f'{where}: a tap on a bar in edit mode', None, (p, texts(pkg=PKG)[:6])); shot(f'{where}-tap-bar-in-edit')
    if p['windows'] > p0['windows']: key('BACK')
    after_end(where, 'tap on a bar', where)
    enter(where); sh('input keyevent 223; sleep 2; input keyevent 224; sleep 1; wm dismiss-keyguard; sleep 1.5'); after_end(where, 'screen off')
    enter(where); key('APP_SWITCH'); time.sleep(1.5); shot(f'{where}-recents'); check('recents', None, probe()['page']); key('BACK'); time.sleep(1.2); after_end(where, 'Recents')
    enter(where); sh('am start -W -a android.settings.SETTINGS'); time.sleep(1); key('BACK'); time.sleep(1.2); after_end(where, 'another app')
    enter(where); sh('cmd statusbar expand-notifications'); time.sleep(1.2); sh('cmd statusbar collapse'); time.sleep(1); check(f'{where}: edit mode after the notification shade', None, editing(probe())); back_to(where); key('BACK')
    enter(where); sh(f'input swipe {int(w * .85)} {spot[1]} {int(w * .25)} {spot[1]} 200'); time.sleep(1); after_end(where, 'sideways swipe on the background', other)
    if where == 'home': enter(where); sh(f'input swipe {int(w * .92)} {int(h * .8)} {int(w * .92)} {int(h * .35)} 200'); time.sleep(1); after_end(where, 'swipe up on the background', 'drawer')


def page_menu():
    """Resize widgets is also in the page's own menu."""
    p = back_to('space'); w, h = size(); hold((w // 2, int(h * .86))); x = texts(pkg=PKG); check('page menu', 'Resize widgets' in x, x); tap('Resize widgets', scroll=False); p = probe(); check('edit mode from the page menu', editing(p), p); key('BACK')


def light(where):
    set_prefs(APP_THEME=('int', 1), DAILY_WALLPAPER=('boolean', 'false')); back_to(where); look(where, 'light')


def edit_space():
    touch_device(); two('space'); look('space', 'dark'); say('looked'); resize('space'); say('resized'); order(); say('ordered'); page_menu(); light('space')


def ends_space(): touch_device(); two('space'); ends('space')
def edit_home(): touch_device(); two('home'); look('home', 'dark'); resize('home'); light('home')
def ends_home(): touch_device(); two('home'); ends('home')


# --- 3. Two fingers, and Back in the middle of a drag

def same(name, p0, p, page=None, more=''):
    ok = p['heights'] == p0['heights'] and p['ids'] == p0['ids'] and p['windows'] <= p0['windows'] and (page is None or p['page'] == page)
    if p['page'] == p0['page']: ok = ok and p['drawn'] == p0['drawn']
    s = shot(name); return check(name, ok, f"{p0['heights']} {p0['drawn']} then {p['heights']} {p['drawn']} {p['page']} windows {p0['windows']} {p['windows']} [{s}] {more}")


def fingers(where):
    p0 = back_to(where); a, b = (n.centre for n in bars()[:2])
    def normal(name, paths, ms=350, **k):
        q = back_to(where); glide(paths, ms, **k); time.sleep(1); same(f'{where} normal: {name}', q, probe())
    normal('two fingers on one bar, down', {0: [(a[0] - 50, a[1]), (a[0] - 50, a[1] + 250)], 1: [(a[0] + 50, a[1]), (a[0] + 50, a[1] + 250)]})
    normal('two fingers on one bar, up', {0: [(a[0] - 50, a[1]), (a[0] - 50, a[1] - 250)], 1: [(a[0] + 50, a[1]), (a[0] + 50, a[1] - 250)]})
    normal('two fingers on one bar, sideways', {0: [(a[0] - 50, a[1]), (a[0] - 390, a[1])], 1: [(a[0] + 50, a[1]), (a[0] - 290, a[1])]})
    normal('one finger on each bar, apart', {0: [a, (a[0], a[1] - 200)], 1: [b, (b[0], b[1] + 200)]})
    normal('one finger on each bar, sideways', {0: [a, (a[0] - 380, a[1])], 1: [b, (b[0] - 380, b[1])]})
    normal('pinch over a bar', {0: [(a[0] - 250, a[1] - 150), (a[0] - 60, a[1])], 1: [(a[0] + 250, a[1] + 150), (a[0] + 60, a[1])]})
    # One finger rests, a second one joins, the first leaves.
    q = back_to(where); play([(0, {0: a}), (120, {1: (b[0] + 40, b[1])}), (200, {1: (b[0] - 60, b[1] + 60)}), (260, {1: (b[0] - 300, b[1] + 80)}), (300, {0: None}), (400, {1: None})]); time.sleep(1); same(f'{where} normal: a second finger joins and the first leaves', q, probe())
    q = back_to(where); hold(bars()[0]); p = probe(); check(f'{where}: a hold works after two fingers', p['windows'] > q['windows'], texts(pkg=PKG)[:4]); key('BACK')
    if where == 'space': p = probe(f'input swipe {a[0]} {a[1]} {a[0] - 380} {a[1]} 200; sleep 1'); check('space: a swipe works after two fingers', p['page'] == 'home', p['page'])
    # Edit mode.
    q = enter(where); time.sleep(2.5); a, b = (n.centre for n in bars()[:2])
    glide({0: [(300, a[1]), (300, a[1] + 60)], 1: [(700, b[1]), (700, b[1] + 160)]}, 500, lift=False); m = probe(); shot(f'{where}-two-bars-held'); lift(); time.sleep(1); p = probe(); shot(f'{where}-two-bars-after')
    check(f'{where} edit: a finger on each bar', None, f"{q['drawn']} held {m['drawn']} then {p['drawn']} saved {p['heights']}"); check(f'{where} edit: what is drawn is what is saved', heights_match(p), p)
    q = enter(where); a, b = (n.centre for n in bars()[:2]); glide({0: [(300, a[1]), (300, a[1] + 60)], 1: [(700, b[1]), (700, b[1] + 160)]}, 500, lift=False); m = probe(); key('BACK'); p = probe(); lift(); time.sleep(1); z = probe()
    check(f'{where} edit: Back with a finger on each bar undoes both', z['heights'] == q['heights'] and z['drawn'] == q['drawn'] and not editing(z) and z['page'] == where, f"{q['drawn']} held {m['drawn']} after Back {p['drawn']} lifted {z['drawn']} {z['page']} saved {q['heights']} {z['heights']}")
    q = enter(where); a = bars()[0].centre; play([(0, {0: (300, a[1])}), (60, {0: (300, a[1] + 40)}), (120, {0: (300, a[1] + 60)}), (180, {1: (800, a[1] + 60)}), (260, {0: (300, a[1] + 100), 1: (800, a[1] + 100)}), (330, {0: None}), (400, {1: (800, a[1] + 110)}), (460, {1: (800, a[1] + 120)}), (520, {1: None})]); time.sleep(1); p = probe(); s = shot(f'{where}-two-on-one')
    check(f'{where} edit: two fingers on one bar, the first leaves', None, f"finger +100 to 120: {q['drawn']} then {p['drawn']} saved {p['heights']} [{s}]"); check(f'{where} edit: drawn is saved after two on one bar', heights_match(p), p); key('BACK')


def heights_match(p):
    """Drawn pixels against saved dp, with the 48 dp strip in Widget space."""
    d = int(re.findall(r'\d+', sh('wm density'))[-1]) / 160; saved = dict(x.split(':') for x in p['heights'].split(',') if ':' in x)
    shown = [i for i in p['ids'].split(',') if (i in p['space'].split(',')) == (p['page'] == 'space')]
    want = [(int(saved.get(i, 200)) + (48 if p['page'] == 'space' else 0)) * d for i in shown]
    return len(want) == len(p['drawn']) and all(abs(x - y) < 4 for x, y in zip(want, p['drawn']))


def broken_off(where):
    """Something ends edit mode while a finger drags a bar."""
    def go(name, do, page=None):
        q = enter(where); x, y = 300, bars()[0].centre[1]; time.sleep(0.3)
        glide({0: [(x, y), (x, y + 200)]}, 400, lift=False); m = probe(); do(); time.sleep(0.8); p = probe(); shot(f'{where}-{name}-held')
        glide({0: [(x, y + 200), (x, y + 330)]}, 250, lift=False); r = probe(); lift(); time.sleep(1); z = probe()
        check(f'{where}: {name} during a drag', m['drawn'] != q['drawn'] and z['heights'] == q['heights'] and z['windows'] <= q['windows'] and (page is None or z['page'] == page), f"{q['drawn']} held {m['drawn']} after {p['drawn']} {p['page']} moved on {r['drawn']} lifted {z['drawn']} {z['page']} saved {q['heights']} then {z['heights']}")
        z = back_to(where); check(f'{where}: {name} during a drag: height back and normal mode', z['drawn'] == q['drawn'] and not editing(z), z)
        x, y = bars()[0].centre; s = probe(f'input swipe {x} {y} {x} {y + 250} 250; sleep 1'); check(f'{where}: {name} during a drag: the next swipe does not resize', s['heights'] == q['heights'], s['heights']); back_to(where)
    go('Back', lambda: key('BACK'), where); go('Home', lambda: key('HOME'), 'home')
    go('screen off', lambda: sh('input keyevent 223; sleep 1.5; input keyevent 224; sleep 1; wm dismiss-keyguard; sleep 1'))
    if where == 'space':
        q = enter(where); a, b = (n.centre for n in bars()[:2]); play([(0, {0: a}), (900, {0: a}), (1000, {0: (a[0], a[1] + 80)}), (1200, {0: (b[0], b[1] - 120)})]); time.sleep(0.5); s = shot('reorder-held'); key('BACK'); p = probe(); shot('reorder-held-after-back'); lift(); time.sleep(1.2); z = probe()
        check('Back during a reorder', None, f"[{s}] after Back editing {editing(p)} {p['page']}; lifted: order {q['ids']} then {z['ids']}, editing {editing(z)}, {z['page']}, windows {z['windows']}"); shot('reorder-after')


def arc(x, y, way, slope, length=400):
    """A thumb's curved way. slope is how far it ends below the start, per pixel sideways."""
    return [(x + way * length * f, y + slope * length * f * f * 1.4 - slope * length * .4 * f - 40 * math.sin(math.pi * f)) for f in (i / 14 for i in range(15))]


def thumbs(where):
    """Curved swipes from the touch device with exact times, some after resting. The same from the background to compare."""
    p0 = back_to(where); boxes = [n.box for n in bars()]; w, h = size(); bad, out, late = [], {}, len(LATE)
    spots = [('bar', (l + r) // 2, (t + b) // 2) for l, t, r, b in boxes] + [('background', w // 2, int(h * .84))]
    log('long press timeout', sh('settings get secure long_press_timeout'))
    runs = [(ms, 0, s) for ms in (90, 160, 300, 600) for s in (0, .2, .4, .6)] + [(160, rest, .2) for rest in (100, 200, 300, 350, 450, 700)]
    for kind, x, y in spots:
        for ms, rest, slope in runs:
            for way in (-1, 1):
                glide({0: arc(x, y, way, slope)}, ms, rest=rest); time.sleep(0.9); p = probe(); good = p['page'] == ('home' if where == 'space' else 'space'); menu = p['windows'] > p0['windows'] and p['page'] == where
                out.setdefault(kind, {}).setdefault(f'slope {slope}' if not rest else f'rest {rest} ms', []).append('menu' if menu else 'left' if good else p['page'])
                if p['heights'] != p0['heights'] or p['ids'] != p0['ids'] or (p['page'] == where and p['drawn'] != p0['drawn']) or menu and rest < 350: bad.append((kind, x, way, ms, rest, slope, p)); shot(f'{where}-thumb-odd')
                if menu: key('BACK')
                if p['page'] != where: back_to(where)
    check(f'{where}: curved thumb swipes never resize, nor open a menu before 350 ms', not bad, bad[:3])
    for k, v in out.items(): check(f'{where}: curved swipes from the {k}', None, json.dumps({a: {x: b.count(x) for x in sorted(set(b))} for a, b in v.items()}))
    check('late frames', None, LATE[late:][:6])


def still_and_drag(where):
    """One finger rests on a bar in edit mode, the other resizes the other bar."""
    for first in (0, 1):
        q = enter(where); time.sleep(2.5); b = [n.centre for n in bars()[:2]]; s, m = b[first], b[1 - first]
        play([(0, {0: (300, s[1])}), (30, {1: (750, m[1])})] + [(60 + 12 * i, {1: (750, m[1] + 4 * i)}) for i in range(1, 31)] + [(1300, {1: (750, m[1] + 122)}), (1320, {1: (750, m[1] + 126)})]); p = probe(); a = shot(f'{where}-still-held-{first}'); lift(); time.sleep(1.2); z = probe(); c = shot(f'{where}-still-after-{first}')
        check(f'{where} edit: one finger rests on bar {first + 1}, the other drags', heights_match(z), f"{q['drawn']} held {p['drawn']} [{a}] lifted {z['drawn']} [{c}] saved {q['heights']} then {z['heights']} order {q['ids']} {z['ids']} editing {editing(z)}")
        b = bars()[0].centre; glide({0: [(300, b[1]), (300, b[1] + 40)]}, 200); time.sleep(0.8); y = probe(); check(f'{where} edit: the next drag of 40 px', heights_match(y), f"{z['drawn']} then {y['drawn']} saved {y['heights']}"); key('BACK'); go_home(); back_to(where)


def run_fingers(where): touch_device(); two(where); thumbs(where); say('thumbs'); fingers(where); say('fingers'); still_and_drag(where); say('still'); broken_off(where)
def fingers_space(): run_fingers('space')
def fingers_home(): run_fingers('home')


main({'edit': [begin, edit_space], 'edithome': [begin, edit_home], 'ends': [begin, ends_space], 'endshome': [begin, ends_home], 'fingers': [begin, fingers_space], 'fingershome': [begin, fingers_home]}[PART])
