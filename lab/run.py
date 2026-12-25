from kit import *
import kit

SPEEDS = [40, 60, 80, 100, 120, 150, 180, 200, 250, 300, 400, 500, 650, 800, 1000]


def probes():
    home(); a = [ime_px(), page(), sheets(), bar()]
    (OUT / 'probe-home.txt').write_text(sh("dumpsys input_method | head -90") + '\n\n' + sh("dumpsys window | grep -iE 'visible' | head -80"))
    shot('home', dump=True)
    inj(up()); time.sleep(3); b = [ime_px(), page(), sheets(), bar()]
    (OUT / 'probe-drawer.txt').write_text(sh("dumpsys input_method | head -90") + '\n\n' + sh("dumpsys window | grep -iE 'visible' | head -80"))
    shot('drawer', dump=True); home()
    check('probes', None, f'home {a} drawer {b}')


def swipes():
    lost, late, over, took = [], [], [], []
    for i, ms in enumerate(SPEEDS):
        x, y1, y2 = [(0.5, 0.8, 0.35), (0.2, 0.56, 0.2), (0.5, 0.92, 0.5), (0.8, 0.7, 0.55)][i % 4]
        inj(up(ms, x, y1, y2))
        ok, t, s = expect('drawer', True)
        took.append(t)
        if not ok: lost.append((ms, x, y1, s)); shot(f'swipe-{ms}-no-keyboard')
        key('HOME')
        ok, t, s = expect('home', False)
        if not ok: over.append((ms, s)); shot(f'swipe-{ms}-home')
    check('15 swipes: keyboard every time', not lost, f'failed {lost}; seconds {took}')
    check('15 swipes: Home without keyboard after each', not over, over)


def after_app():
    lost = []
    for gap in [30, 80, 150, 250, 400, 600, 900]:
        sh('am start -a android.settings.SETTINGS'); time.sleep(1.6)
        inj(f'k 3 w {gap} ' + up(110))
        ok, t, s = expect('drawer', True)
        if not ok:
            lost.append((gap, s)); shot(f'after-app-{gap}')
        home()
    check('swipe right after returning from an app', not lost, lost)
    lost = []
    for gap in [100, 300, 700]:
        inj(up()); time.sleep(1.5); tap('Settings', scroll=True); time.sleep(1.8)
        if PKG in top(): check('app opened from the list', False, top()); shot('not-opened')
        inj(f'k 3 w {gap} ' + up(110))
        ok, t, s = expect('drawer', True)
        if not ok: lost.append((gap, s)); shot(f'after-own-launch-{gap}')
        home()
    check('swipe after an app opened from the list', not lost, lost)


def quick_home():
    over, lost = [], []
    for gap in [0, 15, 30, 50, 80, 100, 150, 250, 400, 700]:
        inj(up(100) + f'w {gap} k 3')
        seen = []
        for wait_s in (0.2, 0.8, 1.5):
            time.sleep(wait_s); seen.append((page(), ime()))
        if seen[-1] != ('home', False): over.append((gap, seen)); shot(f'home-after-{gap}ms')
        elif seen[-2][1]: check(f'keyboard lingers over Home, gap {gap}', None, seen)
        inj(up(100))
        ok, t, s = expect('drawer', True)
        if not ok: lost.append((gap, s)); shot(f'next-swipe-after-{gap}ms')
        home()
    check('HOME within 0 to 700 ms of the swipe leaves a clean Home', not over, over)
    check('the next swipe still brings the keyboard', not lost, lost)
    lost = []
    for a, b in [(0, 40), (40, 60), (60, 150), (100, 250), (200, 50), (300, 0), (500, 100), (900, 0), (900, 60)]:
        inj(up(90) + f'w {a} k 3 w {b} ' + up(90))
        ok, t, s = expect('drawer', True)
        if not ok: lost.append((a, b, s)); shot(f'swipe-home-swipe-{a}-{b}')
        home()
    check('swipe, HOME, swipe in quick succession', not lost, lost)


def quick_back():
    over, notes = [], []
    for gap in [0, 40, 100, 200, 400]:
        inj(up(100) + f'w {gap} k 4')
        time.sleep(2); a = (page(), ime())
        if a[0] == 'drawer':
            key('BACK'); time.sleep(1); b = (page(), ime())
            if a[1] and b[0] == 'drawer': key('BACK'); time.sleep(1); b = (page(), ime())
        else: b = a
        notes.append((gap, a, b))
        if b != ('home', False): over.append((gap, a, b)); shot(f'back-after-{gap}ms')
        home()
    check('BACK right after the swipe', not over, over or notes)


# --- Back ---

CLOCK = re.compile(r'^\d{1,2}:\d\d')


def sig():
    n = mine(tree())
    words = [t.split('\n')[0] for t in texts(n) if not CLOCK.match(t)]
    return page(), sheets(), tuple(words[:4])


def ladder(name, *opens):
    """Open each layer, then go Back. Every Back must show the layer before.
    With the keyboard up, the first Back only hides it."""
    seen = [sig()]
    for o in opens:
        o(); time.sleep(0.7); seen.append(sig())
    shot(name + '-open')
    flat = [i for i in range(1, len(seen)) if seen[i] == seen[i - 1]]
    if flat: check(name + ': a layer did not open', None, (flat, seen))
    trail, bad = [], []
    for want in reversed(seen[:-1]):
        if ime():
            back()
            if ime(): bad.append('keyboard stayed'); shot(name + '-keyboard-stayed')
            trail.append('keyboard')
        back(); got = sig(); trail.append(got[2][:2])
        if got != want:
            bad.append((want, got)); shot(name + '-wrong-level', dump=True)
            if got[0] == 'home': break
    check('Back: ' + name, not bad, bad or trail)
    home()


def T(text): return lambda: tap(text)


def back_lists():
    ladder('app list', lambda: inj(up()) or time.sleep(1.5))
    ladder('app menu', lambda: inj(up()) or time.sleep(1.5), lambda: hold('Calendar'), T('Calm'))
    ladder('app menu manage', lambda: inj(up()) or time.sleep(1.5), lambda: hold('Calendar'), T('Manage app'))
    ladder('search text', lambda: inj(up()) or time.sleep(1.5) or type_text('ca'))
    inj(up()); time.sleep(1.5); type_text('dim wall'); time.sleep(1); shot('search-setting', dump=True)
    key('ENTER'); time.sleep(1.5); a = sig(); shot('search-setting-opened')
    back(); b = sig(); k = ime(); shot('search-setting-back')
    check('Back from a setting found by search', b[0] == 'drawer' and 'dim wall' in ' '.join(b[2]), (a, b, 'keyboard', k))
    home()


def open_settings(): home_menu(); tap('Settings')


def back_settings():
    ladder('settings', open_settings)
    for topic, *rest in [('Home screen', 'App alignment', 'Horizontal position'), ('Appearance', 'Theme mode', 'Automatic'),
                         ('Gestures', 'Swipe left action', 'Choose action'), ('App list & search',),
                         ('Calm', 'Focus mode', 'Schedule', 'Add window'), ('Calm', 'Focus mode', 'Allowed apps (max 5)'),
                         ('Backup & Android', 'Import settings'), ('About Parem Launcher', 'Licences')]:
        try:
            ladder(' - '.join([topic] + rest), open_settings, *[T(t) for t in [topic] + rest])
        except AssertionError as e:
            check(f'{topic} {rest} not walked', None, e); home()


def back_widgets():
    def widgets(): home_menu(); tap('Widgets')
    ladder('widget space', widgets)
    ladder('widget space menu', widgets, lambda: hold((W // 2, int(H * 0.3))))
    ladder('widget picker', widgets, T('Add widget'))
    ladder('add shortcut', T('Add shortcut'))
    ladder('home menu', home_menu)
    back(); check('Back on Home stays on Home', page() == 'home', sig())


# --- Bars ---

def look(name):
    n = mine(tree()); first = next((x.box for x in n if x.text or x.desc), None)
    v, t = bar(); log(name, v, first)
    shot(name); return dict(at=name, visible=v, first=first)


def bars():
    rows = []
    def tour(tag):
        home(); rows.append(look(tag + ' home'))
        home_menu(); rows.append(look(tag + ' home menu')); back(); rows.append(look(tag + ' home after menu'))
        inj(up()); time.sleep(2); rows.append(look(tag + ' app list')); hold('Calendar'); rows.append(look(tag + ' app menu'))
        back(); rows.append(look(tag + ' app list after menu')); home()
        sh('cmd statusbar expand-notifications'); time.sleep(1.5); shot(tag + ' shade'); sh('cmd statusbar collapse'); time.sleep(1.5)
        rows.append(look(tag + ' home after shade'))
        inj(f's {W // 2} {H * 0.4:.0f} {W // 2} {H * 0.8:.0f} 120'); time.sleep(1.5); shot(tag + ' swipe down'); key('BACK'); time.sleep(1.2)
        rows.append(look(tag + ' home after own swipe down'))
        sh('am start -a android.settings.SETTINGS'); time.sleep(2); key('HOME'); time.sleep(1.5); rows.append(look(tag + ' home after app'))
        settings('Appearance'); rows.append(look(tag + ' appearance')); tap('Text size'); rows.append(look(tag + ' text size sheet'))
        back(); rows.append(look(tag + ' appearance after sheet'))
    tour('on')
    settings('Home screen'); tap('Status bar'); time.sleep(1); rows.append(look('switched off'))
    tour('off')
    settings('Home screen'); tap('Status bar'); time.sleep(1); rows.append(look('switched on'))
    home(); rows.append(look('on again home'))
    (OUT / 'bars.txt').write_text('\n'.join(map(str, rows)))
    check('bars', None, [(r['at'], r['visible'], r['first'][1] if r['first'] else None) for r in rows])


# --- Long pages ---

def end(name, times=30):
    """Fling to the end and compare the last thing on the page with the bars."""
    last = still()
    for i in range(times):
        inj(f's {W // 2} {H * 0.72:.0f} {W // 2} {H * 0.22:.0f} 90'); now = still()
        if now == last: break
        last = now
    density = int(sh('wm density').split(':')[-1]) / 160
    limit = H - round((24 if 'gestural' in kit.NAV else 48) * density)
    if ime(): limit = int(H * 0.63)
    n = [x for x in mine(tree()) if (x.text or x.desc)]
    low = max(n, key=lambda x: x.box[3])
    check('end of ' + name, low.box[3] <= limit, f'{i} flings, lowest {low!r}, bar starts at {limit}, height {low.box[3] - low.box[1]}')
    shot('end ' + name, dump=True)


def long_setup():
    begin_only(); install(); launch(); time.sleep(1); shot('setup 1'); tap('Not now'); shot('setup 2'); end('setup page', 3)
    tap('Feature guide (optional)', exact=False); time.sleep(1); shot('guide'); end('feature guide')
    key('BACK'); time.sleep(1); set_home(); key('HOME'); sh(f'am force-stop {PKG}'); key('HOME'); time.sleep(2)
    check('Home after the guide', page() == 'home', page())


def begin_only():
    adb('push', 'apk/inj.jar', '/data/local/tmp/inj.jar'); kit.W, kit.H = globals()['W'], globals()['H'] = size(); nav(LEG.get('nav'))
    if LEG.get('big'): sh('settings put system font_scale 1.3; wm density 480'); time.sleep(3)


def long_settings():
    settings(); end('Settings')
    for t in ['Home screen', 'Appearance', 'Gestures', 'App list & search', 'Calm', 'Backup & Android', 'About Parem Launcher']:
        settings(t); end(t, 6)


def long_lists():
    inj(up()); time.sleep(2); end('app list'); home()
    settings('About Parem Launcher'); tap('Licences'); time.sleep(1); end('Licences', 60); home()
    settings('Gestures'); tap('Gesture letters'); time.sleep(0.5); tap('Gesture letters'); time.sleep(1); end('letters'); home()
    settings('Calm'); tap('Focus mode'); tap('Allowed apps', exact=False); time.sleep(1.5); shot('allowed apps', dump=True); end('allowed apps')
    home(); home_menu(); tap('Widgets'); tap('Add widget'); time.sleep(3); shot('widget picker', dump=True); end('widget picker'); home()


def start():
    begin(); globals().update(W=kit.W, H=kit.H)


main({'keyboard': [start, probes, swipes, after_app, quick_home, quick_back],
      'back': [start, back_lists, back_settings, back_widgets],
      'bars': [start, bars],
      'long': [long_setup, long_settings, long_lists]})
