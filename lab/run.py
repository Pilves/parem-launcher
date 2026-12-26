from touch import *

# --- Slanted swipes. Angles are measured from the horizontal.

SEEN = []


def slide(x, y, way, angle, length, ms, settle=0.9):
    dx, dy = vector(way, angle, length); w, h = size()
    x2, y2 = min(w - 2, max(2, int(x + dx))), min(h - 2, max(2, int(y + dy)))
    return probe(f'input swipe {x} {y} {x2} {y2} {ms}; sleep {settle}')


def places(t, extra=()):
    """One point on a bar, a widget, the empty page and Add widget, all on screen now."""
    w, h = size(); out = {}
    b = [n for n in bars(t) if 200 < n.box[1] < h - 300]
    if b: out['bar'] = b[len(b) // 2].centre
    n = next((n for n in t if n.text == 'TOP' or n.text.startswith('Taps ')), None)
    if n: out['widget'] = (w // 2, n.centre[1])
    r = [n for n in t if re.fullmatch(r'Row \d+', n.text) and 250 < n.box[1] < h - 400]
    if r: out['list'] = (w // 2, r[len(r) // 2].centre[1])
    a = find('Add widget', t)
    if a: out['Add widget'] = (w // 2, a.centre[1])
    if a and a.box[3] < h - 500: out['background'] = (w // 2, a.box[3] + 220)
    return out


def ensure(show=None):
    p = probe()
    if p['page'] != 'space':
        if p['page'] != 'home': go_home()
        p = to_space()
        if p['page'] != 'space': raise AssertionError(f'cannot get back: {p}')
    if show: show()
    return p


def slants(where, base, spots, show=None, speeds=(120, 400), steep=(50, 60, 70)):
    """Up to 40 degrees leaves, from 50 on it stays."""
    n = 0
    for spot, (x, y) in spots.items():
        for angle in (30, 35, 40) + steep:
            for way in ('left', 'right'):
                for ms in speeds if angle <= 40 else speeds[n % 2:][:1]:
                    n += 1; a = angle if n % 2 else -angle
                    # Enough room below or above, or the end would be cut off and flatten the way.
                    room = size()[1] - y if a > 0 else y
                    if room < 420 * math.sin(math.radians(angle)) + 90: a = -a
                    p = slide(x, y, way, a, 420, ms); left = p['page'] == 'home'
                    same = p['heights'] == base['heights'] and p['ids'] == base['ids']; menu = p['page'] == 'space' and p['windows'] > base['windows']
                    good = same and not menu and (left if angle <= 40 else p['page'] == 'space')
                    SEEN.append(dict(where=where, spot=spot, angle=a, way=way, ms=ms, page=p['page'], same=same, menu=menu, good=good)); (OUT / 'slants.json').write_text(json.dumps(SEEN))
                    if not good: log('ODD', SEEN[-1], shot(f'{where}-odd-{spot}-{angle}-{way}-{ms}'))
                    if menu or p['page'].startswith('over'): key('BACK')
                    if p['page'] != 'space' or menu: ensure(show)
                    elif show and angle > 40: show()
    r = [x for x in SEEN if x['where'] == where]
    for spot in spots:
        t = {a: f"{sum(x['page'] == 'home' for x in g)}/{len(g)}" for a in (30, 35, 40, 50, 60, 70) if (g := [x for x in r if x['spot'] == spot and abs(x['angle']) == a])}
        check(f'{where}: left the page from the {spot}, by angle', all(x['good'] for x in r if x['spot'] == spot), json.dumps(t))
    check(f'{where}: nothing resized, reordered or opened', all(x['same'] and not x['menu'] for x in r), f"{len(r)} swipes, {[x for x in r if not x['same'] or x['menu']][:4]}")


def fits():
    touch_device(); open_space(); add('size box', 'Size box'); set_prefs(**SIDES); base = to_space(); t = tree(); shot('fits', dump=True); s = places(t); check('fits: start points', len(s) == 4, s)
    slants('fits', base, s); say('slants'); film('leave-40', lambda: slide(*s['widget'], 'left', 40, 420, 500), 5); ensure()
    film('stay-50', lambda: slide(*s['widget'], 'left', 50, 420, 500), 5); ensure(); check('fits: heights at the end', probe()['heights'] == base['heights'])
    home_same()


def home_same():
    """On Home only swipes up to 25 degrees go sideways, as before. Straight and slightly slanted swipes up open the apps."""
    set_prefs(**SIDES, HOME_APPS_NUM=('int', 2)); base = go_home(); w, h = size(); shot('home', dump=True); out = {}
    for angle in (0, 15, 25, 30, 35, 40, 50):
        for i, way in enumerate(('left', 'right', 'left', 'right')):
            a = angle if i < 2 else -angle; p = slide(w // 2, int(h * .55), way, a, 420, (120, 400)[i % 2]); out.setdefault(f'{angle} sideways', []).append(p['page'])
            if p['page'] != 'home': go_home()
    for angle in (0, 10, 20, 30, 40):
        for i in range(2): p = slide(w // 2, int(h * .75), 'up', angle if i else -angle, 700, (150, 400)[i]); out.setdefault(f'{angle} from upright', []).append(p['page']); p['page'] != 'home' and go_home()
    check('Home: sideways up to 25 degrees only', all(set(out[f'{a} sideways']) == {'space'} for a in (0, 15, 25)) and all('space' not in out[f'{a} sideways'] for a in (30, 35, 40, 50)), json.dumps(out)); say('home')


def tall():
    touch_device(); open_space(); add('size box', 'Size box'); add('tap counter', 'Tap counter'); add('long list', 'Long list'); ids = probe()['ids'].split(',')
    set_prefs(**SIDES, WIDGET_HEIGHTS=('string', ','.join(f'{i}:330' for i in ids))); return to_space()


def scrolls():
    base = tall(); shot('scrolls-top', dump=True); w, h = size()
    top_ = lambda: [swipe(.015, .3, .015, .85, 160) for _ in range(2)]
    end = lambda: [swipe(.015, .85, .015, .2, 160) for _ in range(3)]
    top_(); s = {k: v for k, v in places(tree()).items() if k in ('bar', 'widget')}; check('scrolls: start points at the top', len(s) == 2, s); slants('scrolls top', base, s, top_, steep=(50, 60)); say('top')
    end(); time.sleep(.5); shot('scrolls-end', dump=True); t = tree(); s = {k: v for k, v in places(t).items() if k in ('list', 'Add widget')}; check('scrolls: start points at the end', len(s) == 2, s); slants('scrolls end', base, s, end, steep=(50, 60)); say('end')


def place_of(t):
    """Where the page stands: the top edge of a known widget or button."""
    b = {n.desc: n.box[1] for n in bars(t)}; a = find('Add widget', t)
    if a: b['add'] = a.box[1]
    return b


def moved(a, b):
    d = [b[k] - a[k] for k in a if k in b]
    return max(d, key=abs) if d else 'far'


def upright():
    """Scrolling with a slight slant: slow and as flings, up and down. It must never leave the page."""
    base = tall(); w, h = size(); rows = []; g = 0; before = place_of(tree())
    for angle in (60, 70, 80):
        for ms, length in ((900, 700), (450, 700), (110, 520), (70, 420)):
            for lean in (-1, 1):
                for up in (True, False, True, False):
                    g += 1; x = (.3, .5, .7, .9)[g % 4]; y = .72 if up else .3
                    p = slide(int(w * x), int(h * y), 'up' if up else 'down', lean * (90 - angle), length, ms, settle=1.1); t = tree(); now = place_of(t); d = moved(before, now)
                    rows.append(dict(angle=angle, ms=ms, lean=lean, up=up, x=x, page=p['page'], moved=d, menu=p['windows'] > base['windows'], same=p['heights'] == base['heights'] and p['ids'] == base['ids'])); (OUT / 'upright.json').write_text(json.dumps(rows))
                    if p['page'] != 'space' or rows[-1]['menu'] or not rows[-1]['same']:
                        log('ODD', rows[-1], shot(f'upright-odd-{g}'))
                        if rows[-1]['menu']: key('BACK')
                        ensure(); now = place_of(tree())
                    before = now
    left = [r for r in rows if r['page'] != 'space']
    check('scrolling with a slant never left the page', not left, f'{len(rows)} scrolls, {len(left)} left the page: {left[:4]}')
    check('and it never opened a menu or resized', not [r for r in rows if r['menu'] or not r['same']], [r for r in rows if r['menu'] or not r['same']][:4])
    still = [r for r in rows if r['moved'] != 'far' and abs(r['moved']) < 20]; check('how often the page did scroll', None, f"{len(rows) - len(still)} of {len(rows)}; still: {[(r['angle'], r['ms'], 'up' if r['up'] else 'down', r['x']) for r in still][:12]}")
    say('straight'); thumb_scrolls(base)


def bend(x, y, dy, dx, wob=0):
    """A thumb's way: mostly up or down, drifting sideways towards the end."""
    return [(x + dx * f * f + wob * math.sin(math.pi * f), y + dy * f) for f in (i / 16 for i in range(17))]


def thumb_scrolls(base):
    """Curved scrolls with exact touch times: the drift is 0.4 to 0.85 of the height. Then scrolls that come back in one touch."""
    w, h = size(); rows = []
    for drift in (.4, .6, .75, .85):
        for ms in (110, 260, 700):
            for way in (-1, 1):
                for up in (True, False):
                    y = int(h * (.72 if up else .3)); dy = -560 if up else 560; x = w // 2 - way * 200
                    glide({0: bend(x, y, dy, way * 560 * drift, 40 * way)}, ms); time.sleep(1); p = probe(); rows.append((drift, ms, way, 'up' if up else 'down', p['page'])); 
                    if p['page'] != 'space': shot(f'thumb-odd-{len(rows)}'); ensure()
    left = [r for r in rows if r[4] != 'space']; check('curved thumb scrolls never left the page', not left, f'{len(rows)} scrolls, {len(left)} left: {left[:6]}')
    out = []
    for back in (.5, .8, 1):
        for dx in (60, 110, 200):
            for ms in (500, 1100):
                y = int(h * .7); glide({0: [(w // 2, y), (w // 2 - dx * .4, y - 500), (w // 2 - dx, y - 500 + 500 * back)]}, ms); time.sleep(1); p = probe(); out.append((f'back {back}', f'{dx} px aside', ms, p['page']))
                if p['page'] != 'space': shot(f'return-odd-{len(out)}'); ensure()
    check('scrolling and coming back in one touch', None, f"{sum(o[3] != 'space' for o in out)} of {len(out)} left: {[o for o in out if o[3] != 'space']}")


def two_bars():
    """Edit mode: a finger rests on or drags one bar while the other finger drags the other bar. Nothing may get lost."""
    touch_device(); two('space')
    for turn in range(2): log('turn', turn); still_and_drag('space')
    for name, rest in (('both at once', 0), ('second after 200 ms', 200), ('second after 700 ms', 700), ('second after 1200 ms', 1200)):
        q = enter('space'); time.sleep(2.5); a, b = (n.centre for n in bars()[:2])
        play([(0, {0: (300, a[1])}), (rest + 5, {1: (750, b[1])})] + [(rest + 30 + 14 * i, {0: (300, a[1] + 2 * i), 1: (750, b[1] + 4 * i)}) for i in range(1, 31)] + [(rest + 900, {1: (750, b[1] + 121)})]); m = probe(); s = shot(f'two-{rest}-held'); lift(); time.sleep(1.2); z = probe(); e = shot(f'two-{rest}-after')
        check(f'two fingers on two bars, {name}: drawn is saved', heights_match(z) and z['drawn'] != q['drawn'], f"{q['drawn']} held {m['drawn']} [{s}] after {z['drawn']} [{e}] saved {q['heights']} then {z['heights']} order {q['ids']} {z['ids']} editing {editing(z)}")
        x, y = bars()[0].centre; glide({0: [(300, y), (300, y + 30)]}, 250); time.sleep(.8); n = probe(); check(f'two fingers on two bars, {name}: the next drag starts from there', heights_match(n), f"{z['drawn']} then {n['drawn']} saved {n['heights']}"); key('BACK'); go_home(); ensure()
    # One finger can still reorder.
    p0 = enter('space'); a, b = bars()[:2]; sh(f'input draganddrop {a.centre[0]} {a.centre[1]} {b.centre[0]} {b.centre[1] - 90} 1500'); time.sleep(1.5); p1 = probe(); shot('reordered'); check('one finger still reorders', p1['ids'] != p0['ids'] and editing(p1), (p0['ids'], p1['ids'])); key('BACK')


main({'fits': [begin, fits], 'scrolls': [begin, scrolls], 'upright': [begin, upright], 'two': [begin, two_bars]}[PART])
