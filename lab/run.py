import html, json, math, os, struct, threading
PART = json.loads(os.environ.get('LEG_JSON', '{}')).get('part', '')
if PART == 'upgrade': os.environ['LAB_PKG'] = 'com.parem.launcher'
from lab import *

ONE, TWO = build('lab-one.apk'), build('lab-two.apk')
API = LEG.get('api', 34)
COMP, DATA = f'{PKG}/{ACTIVITY}', f'/data/data/{PKG}'
FILE = f'{DATA}/shared_prefs/com.parem.launcher.xml'
t0 = time.time()


def say(*a): log(f'[{time.time() - t0:5.0f}s]', *a)


# --- Looking at Parem without uiautomator: saved widgets, views and windows

VIEW = re.compile(r'\{\w+ (\S)\S{8} \S{8} (-?\d+),(-?\d+)-(-?\d+),(-?\d+) #([0-9a-f]+)')


def probe(first=''):
    """Run a shell command, then read the page, the saved heights, the drawn heights, the bar widths and the windows."""
    raw = sh((first + '; ' if first else '') +
             f"grep -o 'name=\"[A-Z_]*WIDGET[A-Z_]*\">[^<]*' {FILE}; echo @@; dumpsys activity {COMP} | grep -E 'mResumed=|#(bfe|7d0|3f3|bc[2-7]|be[a-f])[ }}]'; echo @@; "
             "dumpsys window | grep -E 'Window #|mCurrentFocus'", timeout=90)
    saved, dump, win = (raw.split('@@') + ['', '', ''])[:3]
    saved = dict(re.findall(r'name="(\w+)">([^\n]*)', saved))
    part = next((s for s in re.split(r'(?=mResumed=)', dump) if s.startswith('mResumed=true')), '')
    v = {}
    for vis, l, t, r, b, i in VIEW.findall(part): v.setdefault(i, []).append((int(r) - int(l), int(b) - int(t)))
    focus = [f for f in re.findall(r'mCurrentFocus=(.*)', win) if 'null' not in f]
    focus = re.sub(r'Window\{\w+ u\d+ |\}', '', focus[-1]) if focus else ''
    page = 'space' if 'bfe' in v else 'drawer' if '7d0' in v else 'home' if '3f3' in v else 'other' if part else 'away ' + focus
    if part and focus and PKG not in focus: page = 'over ' + focus
    return dict(page=page, heights=saved.get('WIDGET_HEIGHTS', ''), ids=saved.get('WIDGET_IDS', ''), space=saved.get('WIDGET_SPACE_IDS', ''), pending=saved.get('RUST_WIDGET_PENDING', ''),
                drawn=[v[k][0][1] for k in sorted(v) if k.startswith('bc')], bars=[v[k][0][0] for k in sorted(v) if k.startswith('be')],
                windows=len([w for w in re.findall(r'Window #\d+ (.*)', win) if PKG in w]), focus=focus)


def editing(p): return bool(p['bars']) and max(p['bars']) > 500


def set_prefs(**kv):
    """Write typed values while Parem is stopped behind another app."""
    sh('am start -W -a android.settings.SETTINGS'); time.sleep(1.2); sh('am force-stop ' + PKG); time.sleep(0.5)
    text = adb('exec-out', 'cat', FILE, binary=True).decode()
    for k, (t, v) in kv.items():
        text = re.sub(rf'\s*<(string|int|boolean|float|long) name="{k}"(?:[^>]*/>|[^>]*>[^<]*</\1>)', '', text)
        if v is None: continue
        text = text.replace('</map>', (f'<string name="{k}">{html.escape(v)}</string>' if t == 'string' else f'<{t} name="{k}" value="{v}" />') + '\n</map>')
    p = OUT / 'tmp.xml'; p.write_text(text); adb('push', p, '/data/local/tmp/p.xml'); p.unlink()
    log(sh(f'O=$(stat -c %u {DATA}); rm -f {FILE}.bak; cp /data/local/tmp/p.xml {FILE}; chown $O:$O {FILE}; chmod 660 {FILE}; restorecon {FILE}'))
    key('HOME'); time.sleep(3)


def film(name, action, seconds=9):
    """Record the screen while action runs. Touches show in the picture."""
    w, h = size(); k = 540 / min(w, h)
    sh('settings put system show_touches 1')
    p = subprocess.Popen(['adb', 'shell', f'screenrecord --time-limit {seconds} --size {int(w*k)//2*2}x{int(h*k)//2*2} /data/local/tmp/film.mp4'])
    time.sleep(1.5); action()
    p.wait(seconds + 30); adb('pull', '/data/local/tmp/film.mp4', OUT / (name + '.mp4'))
    sh('settings put system show_touches 0')


# --- Moving around

def begin(grant=True):
    check('root', root()); install(ONE); install(TWO); finish_setup()
    check('android', None, sh('getprop ro.build.version.release') + ' ' + str(size()) + ' ' + sh('wm density').replace('\n', ' ') + ' ' + re.sub(r'\s+', ' ', sh(f'dumpsys package {PKG} | grep -m2 -E "versionName|versionCode"')))
    if grant: log(sh(f'appwidget grantbind --package {PKG} --user 0'))


def hold_home():
    """Hold right of the clock, where Home has only background."""
    t = tree(); c = next((n for n in t if re.fullmatch(r'\d+:\d\d', n.text)), None)
    if not c: raise AssertionError('no Home clock: ' + ', '.join(texts(t))[:400])
    hold((int(size()[0] * 0.92), c.centre[1]))


def open_space():
    key('HOME'); time.sleep(0.7); hold_home(); tap('Widgets', scroll=False); time.sleep(0.8)


def scroll(up=False, by=0.45):
    """Scroll the page at its left edge, outside the widgets."""
    a, b = (0.3, 0.3 + by) if up else (0.8, 0.8 - by)
    swipe(0.015, a, 0.015, b, 500)


def open_picker():
    for _ in range(4):
        n = find('Add widget')
        if n: break
        scroll()
    if not n: raise AssertionError('no Add widget: ' + ', '.join(texts())[:400])
    tap(n)
    time.sleep(3)
    if not wait('Search widgets…', 60): raise AssertionError('picker did not open: ' + ', '.join(texts())[:300])


def tap_create(always=False):
    t = tree()
    if always: tap(next(n for n in t if n.cls == 'CheckBox'))
    tap(next(n for n in t if n.cls == 'Button' and n.text.lower().startswith('create')))


def choose(query, label=None, dialog=True):
    time.sleep(1)
    for _ in range(3):
        type_text(query[0]); time.sleep(0.7); type_text(query[1:]); time.sleep(0.8)
        t = tree(); field = next((n.text for n in t if n.cls == 'EditText'), '')
        if field.strip().lower() == query: break
        log('typed', query, 'got', field); tap(find('Clear', t))
    r = [n for n in t if '×' in n.text]; n = next((x for x in r if label is None or x.text.startswith(label)), None)
    if not n:
        shot('no-row-' + query); key('BACK'); key('BACK')
        raise AssertionError(f'no widget for {query}: {[x.text for x in r]}')
    tap(n); time.sleep(1.8)
    if dialog:
        t = tree()
        if any(x.cls == 'CheckBox' and x.text.startswith('Always allow') for x in t):
            shot('allow-dialog'); tap_create(always=True); time.sleep(1.8)
    return n.text


def add(query, label=None, on_home=False, dialog=True):
    open_picker()
    if on_home: tap('Add to Home instead', scroll=False)
    return choose(query, label, dialog)


def bars(t=None): return sorted((n for n in (tree() if t is None else t) if re.fullmatch(r'Widget \d+ options', n.desc)), key=lambda n: n.box[1])


def to_space():
    """From Home with the sideways swipe set to Widget space."""
    w, h = size()
    for _ in range(3):
        p = probe(f'input swipe {int(w*.85)} {int(h*.16)} {int(w*.25)} {int(h*.16)} 200; sleep 1')
        if p['page'] == 'space': return p
        if p['page'].startswith('over'): sh('cmd statusbar collapse')
        key('HOME'); time.sleep(0.8)
    open_space(); return probe()


def go_home():
    sh('cmd statusbar collapse'); key('HOME'); time.sleep(0.6)
    p = probe()
    if p['page'] != 'home': key('HOME'); time.sleep(1); p = probe()
    return p


SIDES = dict(SWIPE_LEFT_ACTION=('int', 10), SWIPE_RIGHT_ACTION=('int', 10))


# --- 1. Swipes that start on the bars

ROWS = []


def vector(way, angle, length):
    """Pixels to move. A positive angle leans down."""
    a = math.radians(angle); c, s = length * math.cos(a), length * math.sin(a)
    return {'left': (-c, s), 'right': (c, s), 'up': (s, -c), 'down': (s, c)}[way]


def plan(bars_, parts=True, uprights=(-1, 1)):
    """(bar, part, way, angle, ms). Parts are -1 left, 0 middle, 1 right."""
    out, g = [], 0
    for bar in bars_:
        for ms in (100, 250, 800):
            for way in ('left', 'right'):
                g += 1
                out += [(bar, p, way, 0, ms) for p in ((-1, 0, 1) if parts else ((g % 3) - 1,))]
                out += [(bar, (i + g) % 3 - 1, way, a if (i + g) % 2 else -a, ms) for i, a in enumerate((15, 25, 30, 45))]
            for way in ('up', 'down'):
                g += 1; out += [(bar, p, way, 0, ms) for p in uprights] + [(bar, 0, way, 30 if g % 2 else -30, ms)]
    return out


def one(where, box, row, base, settle=0.9):
    bar, part, way, angle, ms = row; l, t, r, b = box
    x, y = (l + r) // 2 + part * int((r - l) * 0.44), (t + b) // 2
    dx, dy = vector(way, angle, 380)
    p = probe(f'input swipe {x} {y} {int(x + dx)} {int(y + dy)} {ms}; sleep {settle}')
    same = p['heights'] == base['heights'] and p['ids'] == base['ids'] and p['space'] == base['space']
    if p['page'] == base['page']: same = same and p['drawn'] == base['drawn']
    menu = p['windows'] > base['windows'] and p['page'] in ('space', 'home')
    ROWS.append(dict(where=where, bar=bar, part=part, way=way, angle=angle, ms=ms, start=(x, y), page=p['page'], same=same, menu=menu, windows=p['windows'], heights=p['heights'], drawn=p['drawn']))
    (OUT / 'swipes.json').write_text(json.dumps(ROWS))
    if not same or menu:
        s = shot(f'{where}-odd-{len(ROWS)}', dump=True); log('ODD', ROWS[-1], s)
        if menu: key('BACK')
    return p


def table(where, left):
    """Sideways swipes that worked, by angle and speed; anything that resized or opened a menu."""
    r = [x for x in ROWS if x['where'] == where]; side = [x for x in r if x['way'] in ('left', 'right')]
    out = {f"{a}° {ms} ms": f"{sum(left(x) for x in g)}/{len(g)}" for a in (0, 15, 25, 30, 45) for ms in (100, 250, 800)
           if (g := [x for x in side if abs(x['angle']) == a and x['ms'] == ms])}
    check(f'{where}: no swipe changed a height', all(x['same'] for x in r), f"{len(r)} swipes, changed {[x for x in r if not x['same']][:4]}")
    check(f'{where}: no swipe opened a menu', not any(x['menu'] for x in r), f"{len(r)} swipes, {[x for x in r if x['menu']][:4]}")
    check(f'{where}: straight sideways swipes work', all(left(x) for x in side if x['angle'] == 0), [x for x in side if x['angle'] == 0 and not left(x)][:4])
    check(f'{where}: sideways by angle and speed', None, json.dumps(out, ensure_ascii=False))
    up = [x for x in r if x['way'] in ('up', 'down')]
    check(f'{where}: up and down', None, json.dumps({f"{w} {ms} ms {a}°": sorted({x['page'] for x in up if x['way'] == w and x['ms'] == ms and abs(x['angle']) == a}) for w in ('up', 'down') for ms in (100, 250, 800) for a in (0, 30)}, ensure_ascii=False))


def swipes_space():
    open_space(); add('size box', 'Size box'); add('tap counter', 'Tap counter'); set_prefs(**SIDES); base = to_space()
    check('two widgets in Widget space', len(base['drawn']) == 2 and base['page'] == 'space', base); shot('space', dump=True)
    boxes = [n.box for n in bars()]; check('bars', None, boxes); before = base['heights']
    for row in plan((0, 1)):
        p = one('space', boxes[row[0]], row, base)
        if p['page'] != 'space':
            if p['page'] != 'home': go_home()
            q = to_space()
            if q['page'] != 'space': raise AssertionError(f'cannot get back: {q}')
    check('heights before and after', probe()['heights'] == before, (before, probe())); shot('space-after')
    table('space', lambda x: x['page'] == 'home'); say('bars done')
    # The same swipes from the empty page, to compare.
    h = size()[1]; low = (boxes[0][0], int(h * .8), boxes[0][2], int(h * .8) + 60)
    for row in [r for r in plan((0,), parts=False, uprights=())if r[2] in ('left', 'right')]:
        if one('background', low, row, base)['page'] != 'space': to_space()
    table('background', lambda x: x['page'] == 'home')


def swipes_home():
    set_prefs(**SIDES, HOME_APPS_NUM=('int', 2)); to_space(); add('size box', 'Size box', on_home=True); time.sleep(1); to_space(); add('tap counter', 'Tap counter', on_home=True); time.sleep(1)
    base = go_home(); check('two widgets on Home', len(base['drawn']) == 2 and base['page'] == 'home', base); shot('home', dump=True)
    boxes = [n.box for n in bars()]; check('bars', None, boxes); before = base['heights']
    for row in plan((0, 1)):
        p = one('home', boxes[row[0]], row, base)
        if p['page'] != 'home': go_home()
    check('heights before and after', probe()['heights'] == before, (before, probe())); shot('home-after')
    table('home', lambda x: x['page'] == 'space')
    ups = [x for x in ROWS if x['where'] == 'home' and x['way'] == 'up' and x['angle'] == 0]
    check('home: straight swipes up open the apps', all(x['page'] == 'drawer' for x in ups), [(x['bar'], x['part'], x['ms'], x['page']) for x in ups]); say('home done')
    list_home()


def list_rows(t=None): return [n.text for n in (tree() if t is None else t) if re.fullmatch(r'Row \d+', n.text)]


def list_home():
    """A list widget on Home: a swipe up from its bar scrolls the list first."""
    to_space(); set_prefs(HOME_APPS_NUM=('int', 0)); to_space(); add('long list', 'Long list', on_home=True); time.sleep(2); base = go_home(); shot('home-list', dump=True)
    t = tree(); b = bars(t); r = list_rows(t); check('list on Home', bool(r), (r, b, base))
    if not r: return
    x, y = b[-1].centre
    for ms in (250, 800, 100):
        p = probe(f'input swipe {x} {y} {x} {y - 420} {ms}; sleep 1.2'); now = list_rows() if p['page'] == 'home' else []
        check(f'swipe up from the bar of a list, {ms} ms', p['heights'] == base['heights'] and (p['page'] == 'drawer' or now != r), f"{p['page']} {r[:1]} then {now[:1]}"); r = now or r
        if p['page'] != 'home': go_home()
    for i in range(14):
        p = probe(f'input swipe {x} {y} {x} {y - 420} 60; sleep 1')
        if p['page'] != 'home': break
    shot('home-list-end'); check('at its end the apps open', p['page'] == 'drawer', f"after {i + 1} more flings: {p['page']}, rows {list_rows()[-2:] if p['page'] == 'home' else ''}"); go_home()
    p = probe(f'input swipe {x} {y} {x - 380} {y} 250; sleep 1'); check('sideways from the bar of a list', p['page'] == 'space', p['page'])


def swipes_tall():
    open_space(); add('size box', 'Size box'); add('tap counter', 'Tap counter'); add('long list', 'Long list'); ids = probe()['ids'].split(',')
    set_prefs(**SIDES, WIDGET_HEIGHTS=('string', ','.join(f'{i}:330' for i in ids))); base = to_space()
    check('three tall widgets', len(base['drawn']) == 3 and base['page'] == 'space', base); shot('tall-top', dump=True)
    moved = {}
    def place(bar):
        """Bring this bar on screen: the first two from the top of the page, the last from its end."""
        for _ in range(4):
            n = find(f'Widget {bar + 1} options')
            if n and n.box[3] - n.box[1] > 60 and (bar == 2 or n.box[1] > 200): return n.box
            scroll(up=bar < 2, by=0.5)
        raise AssertionError(f'bar {bar + 1} not on screen: {bars()}')
    for row in plan((0, 1, 2), parts=False, uprights=(0,)):
        box = place(row[0]); p = one('tall', box, row, base)
        if p['page'] != 'space':
            go_home(); to_space()
        else:
            n = find(f'Widget {row[0] + 1} options'); d = n.box[1] - box[1] if n else 'gone'; ROWS[-1]['scrolled'] = d
            moved.setdefault(f'{row[2]} {abs(row[3])}° {row[4]} ms', []).append(d)
    check('heights before and after', probe()['heights'] == base['heights'], (base['heights'], probe())); shot('tall-after')
    table('tall', lambda x: x['page'] == 'home'); check('tall: how far the page scrolled in pixels', None, json.dumps(moved, ensure_ascii=False))
    ups = [x for x in ROWS if x['where'] == 'tall' and x['way'] == 'up' and x['angle'] == 0 and x['bar'] < 2]
    check('tall: a swipe up from a bar scrolls the page', all(x.get('scrolled') == 'gone' or (x.get('scrolled') or 0) < -60 for x in ups), [(x['bar'], x['ms'], x.get('scrolled')) for x in ups])


main({'space': [begin, swipes_space], 'home': [begin, swipes_home], 'tall': [begin, swipes_tall]}[PART])
