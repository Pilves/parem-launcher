import json, os
if json.loads(os.environ.get('LEG_JSON', '{}')).get('part') == 'films': os.environ['LAB_PKG'] = 'com.parem.launcher'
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
        inj(up()); time.sleep(1.5); type_text('sett'); time.sleep(2)
        if PKG in top(): check('app opened from the list', False, top()); shot('not-opened')
        inj(f'k 3 w {gap} ' + up(110))
        ok, t, s = expect('drawer', True)
        if not ok: lost.append((gap, s)); shot(f'after-own-launch-{gap}')
        home()
    check('swipe after an app opened from the list', not lost, lost)


def odd_starts():
    bad = []
    for name, before, wait_s in [('cold process', lambda: sh(f'am force-stop {PKG}'), 2.5), ('screen off and on', lambda: (key('SLEEP'), time.sleep(1.5), key('WAKEUP'), sh('wm dismiss-keyguard')), 1),
                                 ('app with its own keyboard', lambda: (sh('am start -a android.settings.SETTINGS'), time.sleep(1.5), sh('am start -a android.settings.APP_SEARCH_SETTINGS'), time.sleep(2)), 1),
                                 ('after the shade', lambda: (sh('cmd statusbar expand-notifications'), time.sleep(1), sh('cmd statusbar collapse')), 0.8),
                                 ('no animations', lambda: sh('settings put global animator_duration_scale 0; settings put global window_animation_scale 0; settings put global transition_animation_scale 0'), 1),
                                 ('slow animations', lambda: sh('settings put global animator_duration_scale 5'), 1)]:
        for turn in range(3):
            before(); key('HOME'); time.sleep(wait_s); inj(up(110))
            ok, t, s = expect('drawer', True)
            if not ok: bad.append((name, turn, s)); shot(f'{name}-{turn}')
            if turn == 2: inj(up(100) + 'w 60 k 3'); time.sleep(2)
            home()
    sh('settings put global animator_duration_scale 1; settings put global window_animation_scale 1; settings put global transition_animation_scale 1')
    check('swipe after a cold start, wake, other keyboard, shade, other animation speeds', not bad, bad)


def returning():
    """How soon after HOME does a swipe count? Parem against the smallest home app."""
    log(adb('install', '-t', 'apk/ctl.apk'))
    gaps = [100, 200, 300, 400, 500, 600, 700, 800, 1000, 1300]
    out = {}
    for who in ('parem', 'control', 'parem', 'control'):
        sh('cmd package set-home-activity ' + ('lab.home/.Home' if who == 'control' else f'{PKG}/{ACTIVITY}')); time.sleep(1); key('HOME'); time.sleep(1.5)
        if who == 'control': shot('control home')
        for gap in gaps:
            sh('am start -a android.settings.SETTINGS'); time.sleep(1.8); adb('logcat', '-b', 'all', '-c')
            t = dict(inj(f'k 3 w {gap} ' + up(110))); time.sleep(1.5)
            if who == 'parem': ok = expect('drawer', True, 3)[0]
            else: ok = 'touch 0' in sh('logcat -d -s LABHOME:I')
            ev = sh("logcat -d -b events -v uptime | grep -E 'wm_new_intent|wm_set_resumed|wm_on_resume|wm_on_top|input_focus|wm_transition|am_new_intent|am_on_resume|am_set_resumed'")
            (OUT / 'returning.txt').open('a').write(f'--- {who} gap {gap} ok={ok} sent {t}\n{ev}\n' + (sh('logcat -d -s LABHOME:I') + '\n' if who == 'control' else ''))
            out.setdefault((who, gap), []).append('yes' if ok else 'no')
            if who == 'parem': home()
            else: key('HOME'); time.sleep(0.5)
    for who in ('parem', 'control'):
        check(f'{who}: swipe counts after HOME by gap', None, {g: out[who, g] for g in gaps})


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
    ladder('app list', lambda: (inj(up()), time.sleep(1.5)))
    ladder('app menu', lambda: (inj(up()), time.sleep(1.5)), lambda: hold(find('Calendar', exact=False)), T('Calm'))
    ladder('app menu manage', lambda: (inj(up()), time.sleep(1.5)), lambda: hold(find('Calendar', exact=False)), T('Manage app'))
    ladder('search text', lambda: (inj(up()), time.sleep(1.5), type_text('ca')))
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
        inj(up()); time.sleep(2); rows.append(look(tag + ' app list')); hold(find('Calendar', exact=False)); rows.append(look(tag + ' app menu'))
        back(); rows.append(look(tag + ' app list after menu')); home()
        sh('cmd statusbar expand-notifications'); time.sleep(1.5); shot(tag + ' shade'); sh('cmd statusbar collapse'); time.sleep(1.5)
        rows.append(look(tag + ' home after shade'))
        inj(f's {W // 2} 3 {W // 2} {H * 0.25:.0f} 200'); time.sleep(1); shot(tag + ' pull from the top edge'); sh('cmd statusbar collapse'); time.sleep(5); rows.append(look(tag + ' home after pull'))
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


def holds():
    """Does holding the background always open the menu?"""
    miss = []
    for i in range(10):
        home(); inj(f's {W * 0.85:.0f} {H * 0.4:.0f} {W * 0.85:.0f} {H * 0.4:.0f} 750'); time.sleep(1)
        if sheets() < 1: miss.append(i); shot(f'hold {i} without menu')
        key('BACK')
    check('holding the background opens the menu 10 times', not miss, miss)


def raised_menu():
    """Hold an app while the keyboard is up. Where does its menu sit, and for how long?"""
    rests = []
    for i in range(4):
        home(); inj(up()); expect('drawer', True); time.sleep(1)
        n = find('Calendar', exact=False); x, y = n.centre
        ups, sent = burst(f'menu{i}', f's {x} {y} {x} {y} 700')
        shot(f'menu {i} after the burst'); time.sleep(3); shot(f'menu {i} at rest', dump=True)
        box = next((v.box for v in mine(tree()) if v.cls == 'ScrollView'), None)
        rests.append(box); log(i, 'frames', ups, 'gesture', sent, 'sheet', box)
    check('app menu rests at the bottom of the screen', all(b and b[3] > H * 0.9 for b in rests), rests)
    home()


def light():
    """Bar icons and page ends in the light theme."""
    settings('Appearance'); shot('light before'); tap('Theme mode'); tap('Light'); time.sleep(1.5); shot('light appearance')
    tap('Text size'); time.sleep(1); shot('light sheet'); key('BACK'); home(); shot('light home'); home_menu(); time.sleep(0.5); shot('light home menu'); key('BACK')
    inj(up()); time.sleep(2); shot('light app list'); hold(find('Calendar', exact=False)); shot('light app menu'); home()
    settings('Calm'); tap('Focus mode'); tap('Allowed apps', exact=False); time.sleep(1.5); shot('light full sheet'); home()
    home_menu(); tap('Widgets'); time.sleep(1); shot('light widget space'); tap('Add widget'); time.sleep(2.5); shot('light widget picker'); home()


# --- Long pages ---

def end(name, times=30):
    """Fling to the end and compare the last thing on the page with the bars."""
    if ime(): key('BACK'); time.sleep(0.8)
    last = still()
    for i in range(times):
        inj(f's {W // 2} {H * 0.72:.0f} {W // 2} {H * 0.22:.0f} 90'); now = still()
        if now == last: break
        last = now
    density = int(sh('wm density').split(':')[-1]) / 160
    limit = H - round((24 if 'gestural' in kit.NAV else 48) * density)
    if ime(): limit = ime_top()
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
    home(); inj(up()); time.sleep(2); end('app list'); home()
    settings('About Parem Launcher'); tap('Licences'); time.sleep(1); end('Licences', 60); home()
    settings('Gestures'); tap('Gesture letters'); time.sleep(0.5); tap('Gesture letters'); time.sleep(1); end('letters'); home()
    settings('Calm'); tap('Focus mode'); tap('Allowed apps', exact=False); time.sleep(1.5); shot('allowed apps', dump=True); end('allowed apps')
    home(); home_menu(); tap('Widgets'); tap('Add widget'); time.sleep(3); shot('widget picker', dump=True); end('widget picker'); home()


def field(name, *opens):
    """Open a form, bring up its keyboard and see whether every button clears it."""
    try:
        home()
        for o in opens: o(); time.sleep(0.8)
        if not ime():
            f = next((x for x in mine(tree()) if x.cls == 'EditText'), None)
            if not f: check(name + ': no field', None, texts()[:8]); shot(name + ' no field'); return
            tap(f); time.sleep(1.5)
        shot(name + ' keyboard', dump=True); edge = ime_top(); low = lowest()
        check(name + ': nothing under the keyboard', edge is not None and low.box[3] <= edge + 4, f'keyboard from {edge}, lowest {low!r}')
        inj(f's {W // 2} {(edge or H * 0.6) - 60:.0f} {W // 2} {H * 0.15:.0f} 200'); time.sleep(1); shot(name + ' scrolled', dump=True)
        edge = ime_top(); low = lowest(); limit = edge or bar_top()
        check(name + ': end clears keyboard or bar', low.box[3] <= limit + 4, f'limit {limit} keyboard {bool(edge)}, lowest {low!r}')
        back(); back()
    except AssertionError as e:
        check(name + ' not walked', None, e)


def weather():
    for city in ('Tallinn', 'San'):
        home(); menu('Settings')(); tap('Home screen'); tap('Weather'); time.sleep(1.2)
        shot('weather sheet', dump=True)
        tap(next(x for x in mine(tree()) if x.cls == 'EditText')); time.sleep(1.5); shot('weather field')
        type_text(city)
        for _ in range(8):
            time.sleep(1); n = mine(tree())
            if not find('Searching', n, exact=False): break
        shot(f'weather {city} with keyboard', dump=True)
        names = [x for x in n if x.cls == 'TextView' and x.box[1] > next(e for e in n if e.cls == 'EditText').box[3] - 2]
        check(f'weather: results for {city} visible with the keyboard up', bool(names), f'keyboard from {ime_top()}; under the field {names}')
        for i in range(3): inj(f's {W // 2} {H * 0.55:.0f} {W // 2} {H * 0.2:.0f} 250'); time.sleep(0.6)
        shot(f'weather {city} after scrolling', dump=True); key('BACK'); time.sleep(1); shot(f'weather {city} keyboard closed', dump=True)
        for i in range(4): inj(f's {W // 2} {H * 0.85:.0f} {W // 2} {H * 0.4:.0f} 250'); time.sleep(0.5)
        shot(f'weather {city} end of list', dump=True); log(texts(mine(tree())))
    home()


def sheet_ends():
    sh(f'appops set {PKG} GET_USAGE_STATS allow')
    for topic, row in [('Home screen', 'Apps on home screen'), ('Appearance', 'Font'), ('Appearance', 'Daily new wallpaper'), ('Gestures', 'Double tap action'),
                       ('App list & search', 'Contact search'), ('Calm', 'Usage access'), ('Calm', 'App limits'), ('Calm', 'Quiet notifications'), ('Calm', 'Grayscale'), ('Calm', 'Screen time this week')]:
        try:
            settings(topic); tap(row); time.sleep(1.5); shot(f'{row} sheet'); end(f'{row} sheet', 8)
            if row == 'App limits' and find('Add another app…'):
                tap('Add another app…'); time.sleep(1.2); shot('add another app'); end('add another app', 12)
        except AssertionError as e:
            check(row + ' not walked', None, e)
    home()


def menu(text): return lambda: (home_menu(), tap(text))


def forms():
    field('website', T('Add shortcut'), T('Add website…'))
    field('folder', T('Add shortcut'), T('Create folder'))
    field('app for home', T('Add shortcut'), T('App'))
    field('rename', lambda: (inj(up()), time.sleep(1.5)), lambda: hold(find('Calendar', exact=False)), T('Rename'))
    field('widget search', menu('Widgets'), T('Add widget'), lambda: time.sleep(2))
    field('allowed apps', menu('Settings'), T('Calm'), T('Focus mode'), lambda: tap('Allowed apps', exact=False))
    field('weather', menu('Settings'), T('Home screen'), T('Weather'), lambda: find('Agree') and tap('Agree'))
    field('silent search', lambda: (inj(up()), time.sleep(1.5)))


def begin_long():
    begin_only(); install(); launch(); shot('setup 1'); tap('Not now'); shot('setup 2'); tap('Done'); set_home(); key('HOME'); time.sleep(1); sh(f'am force-stop {PKG}'); key('HOME'); time.sleep(2)
    if LEG.get('big'): key('HOME')


# --- Other window modes ---

def tasks():
    return sh(f"dumpsys activity activities | grep -E 'Task\\{{|TaskRecord|Hist #|mWindowingMode|bounds=' | head -40")


def windows_mode():
    """Parem opened from its icon while another app is Home, in a window and in a split."""
    sh('settings put global enable_freeform_support 1; settings put global force_resizable_activities 1; settings put global development_settings_enabled 1')
    api = int(sh('getprop ro.build.version.sdk'))
    adb('install', '-t', 'apk/ctl.apk'); log(sh('cmd package set-home-activity lab.home/.Home')); key('HOME'); time.sleep(1); sh(f'am force-stop {PKG}')
    app = f'-a android.intent.action.MAIN -c android.intent.category.LAUNCHER -n {PKG}/{ACTIVITY}'
    log(sh(f'am start --windowingMode 5 {app}')); time.sleep(3); shot('window', dump=True)
    t = sh('dumpsys activity activities'); (OUT / 'activities-window.txt').write_text(t)
    n = mine(tree())
    if n:
        l, tp, r, b = n[0].box; x = (l + r) // 2; log('window box', n[0].box)
        inj(f's {x} {tp + (b - tp) * 0.8:.0f} {x} {tp + (b - tp) * 0.35:.0f} 120'); time.sleep(3); shot('window swipe up', dump=True); key('BACK'); key('BACK'); time.sleep(1); shot('window back')
        hold((l + int((r - l) * 0.85), tp + int((b - tp) * 0.45))); time.sleep(1); shot('window menu', dump=True); tap('Settings', scroll=False); time.sleep(1); shot('window settings', dump=True)
        tap('Appearance'); time.sleep(0.7); tap('Text size'); time.sleep(1); shot('window sheet', dump=True); key('BACK'); key('BACK'); key('BACK')
    sh(f'am force-stop {PKG}'); key('HOME'); time.sleep(1)
    if api <= 30:
        log(sh('am start --windowingMode 3 -a android.settings.SETTINGS')); time.sleep(2); log(sh(f'am start --windowingMode 4 {app}')); time.sleep(3)
    else:
        sh(f'am start {app}'); time.sleep(2)
        t = sh('dumpsys activity activities'); (OUT / 'activities-split.txt').write_text(t)
        ids = [(m.group(1), m.group(2)) for m in re.finditer(r'\* Task\{\S+ #(\d+) (.*?)\}', t)]; log(ids)
        mine_id = next((i for i, d in ids if PKG in d), None)
        log(sh(f'dumpsys activity service SystemUIService WMShell splitscreen moveToSideStage {mine_id} 1')); time.sleep(2); shot('split start'); log(sh('am start -a android.settings.SETTINGS'))
    time.sleep(3); shot('split', dump=True)
    n = mine(tree())
    if n:
        l, tp, r, b = n[0].box; x = (l + r) // 2; log('split box', n[0].box)
        inj(f's {x} {tp + (b - tp) * 0.8:.0f} {x} {tp + (b - tp) * 0.35:.0f} 120'); time.sleep(3); shot('split swipe up', dump=True); key('BACK'); key('BACK'); time.sleep(1); shot('split back')
        hold((l + int((r - l) * 0.85), tp + int((b - tp) * 0.45))); time.sleep(1); shot('split menu', dump=True)
    key('HOME'); check('Parem seen in a window or split', None, bool(n))


# --- Status bar off: hidden everywhere, and nothing moves ---

def layout():
    """Where every view of Parem's own page is, without the sheet above it."""
    d = sh(f'dumpsys activity {PKG}/{ACTIVITY}').split('View Hierarchy:')[-1].split('Looper')[0]
    return [(m[1].split('.')[-1], m[2], m[3] or '') for m in re.finditer(r'([\w.$]+)\{\w+ \S+ \S+ (-?\d+,-?\d+--?\d+,-?\d+)(?: (#\w+))?', d)]


def is_hidden():
    """Android 10 and 11 say so per window, later versions as a source."""
    t = sh('dumpsys window'); (OUT / 'window-last.txt').write_text(t)
    a = re.search(r'mTopIsFullscreen=(\w+)', t); b = re.findall(r'InsetsSource[^\n]*?(?:statusBars|ITYPE_STATUS_BAR)[^\n]*?visible=(\w+)', t)
    return (a[1] == 'true' if W and int(LEG['api']) < 30 and a else set(b) == {'false'}), (a and a[1], sorted(set(b)))


def hide(name, wait_s=1.5):
    time.sleep(wait_s); ok, raw_ = is_hidden(); shot(name); check('hidden: ' + name, ok, raw_); return ok


def still_page(name, before):
    now = layout(); moved = [(a, b) for a, b in zip(before, now) if a != b]
    check('page stays: ' + name, bool(now) and not moved and len(before) == len(now), f'{len(before)} views, {len(now)} now, moved {moved[:4]}')


def sheet(name, open_, times=1):
    before = layout(); open_(); hide(name + ' open'); still_page(name, before)
    for _ in range(times): key('BACK'); time.sleep(.5)
    hide(name + ' closed'); still_page(name + ' closed', before)


def hidden_bar():
    settings('Home screen'); tap('Status bar'); time.sleep(1); hide('switched off'); home(); hide('home')
    sheet('home menu', home_menu); sheet('add shortcut', T('Add shortcut'))
    sheet('website form with keyboard', lambda: (tap('Add shortcut'), tap('Add website…'), time.sleep(1.5)), 3)
    home(); inj(up()); time.sleep(2); hide('app list'); sheet('app menu', lambda: hold(find('Calendar', exact=False))); home(); hide('home after the list')
    settings('Appearance'); hide('settings'); sheet('text size', T('Text size')); sheet('theme mode', T('Theme mode'))


def hidden_time():
    settings('Appearance'); before = layout(); tap('Theme mode'); time.sleep(.6)
    if not find('Scheduled') and find('Automatic'): tap('Automatic'); time.sleep(.6)
    shot('before the time picker', dump=True); tap('Scheduled', scroll=False); time.sleep(1.5); hide('time picker'); still_page('time picker', before)
    f = find('Cancel') or find('CANCEL')
    if f: tap(f)
    else: key('BACK')
    hide('after the time picker'); home(); hide('home after the time picker')
    settings('Appearance'); tap('Theme mode'); time.sleep(.6)
    if not find('Scheduled') and find('Automatic'): tap('Automatic'); time.sleep(.6)
    tap('Scheduled', scroll=False); time.sleep(1.5); inj(f's {W // 2} 3 {W // 2} {H * .3:.0f} 200'); time.sleep(1); shot('pull over the time picker'); sh('cmd statusbar collapse'); hide('time picker after a pull', 4)
    for _ in range(3):
        o = find('OK')
        if not o: break
        tap(o); time.sleep(1); shot('time chosen')
    home(); hide('home with a schedule')


def hidden_other():
    for i in range(2):
        home(); sh('cmd statusbar expand-notifications'); time.sleep(1.5); sh('cmd statusbar collapse'); hide(f'after the shade {i}', 3)
        inj(f's {W // 2} 3 {W // 2} {H * .3:.0f} 200'); time.sleep(1.2); sh('cmd statusbar collapse'); hide(f'after a pull {i}', 5)
        inj(f's {W // 2} {H * .4:.0f} {W // 2} {H * .8:.0f} 120'); time.sleep(1.5); shot('own swipe down'); key('BACK'); hide(f'after its own swipe down {i}', 3)
        sh('am start -W -a android.settings.SETTINGS'); time.sleep(1.5); key('HOME'); hide(f'home from an app {i}', 2)
        sh('am start -W -a android.settings.SETTINGS'); time.sleep(1); inj('k 3 w 600 ' + f's {W * .85:.0f} {H * .4:.0f} {W * .85:.0f} {H * .4:.0f} 700'); hide(f'menu right after an app {i}', 1.5); home()
    before = layout(); home_menu(); sh('cmd statusbar expand-notifications'); time.sleep(1.5); sh('cmd statusbar collapse'); hide('sheet after the shade', 3); still_page('sheet after the shade', before); home()
    key('SLEEP'); time.sleep(1.5); key('WAKEUP'); sh('wm dismiss-keyguard'); hide('after screen off', 3)
    settings('Home screen'); tap('Status bar'); time.sleep(1); shot('switched on'); home(); time.sleep(1); shot('home with the bar'); check('bar back when switched on', not is_hidden()[0], is_hidden()[1])
    before = layout(); home_menu(); time.sleep(1); shot('menu with the bar'); still_page('home menu with the bar', before); check('bar stays over a sheet when on', not is_hidden()[0], is_hidden()[1]); home()


def nav_pixels(name):
    """How far the navigation buttons stand out from what is behind them."""
    w, h, p = raw(); shot(name); out = {}
    def lum(x, y):
        o = (y * w + x) * 4; c = [(v / 255 / 12.92 if v <= 10 else ((v / 255 + .055) / 1.055) ** 2.4) for v in p[o:o + 3]]; return .2126 * c[0] + .7152 * c[1] + .0722 * c[2]
    for k, x in dict(back=.22, home=.5, recents=.78).items():
        v = [lum(int(w * x) + dx, h - 63 + dy) for dx in range(-45, 46, 2) for dy in range(-40, 41, 2)]
        v.sort(); lo, hi, mid = v[0], v[-1], v[len(v) // 2]; out[k] = round(max((hi + .05) / (mid + .05), (mid + .05) / (lo + .05)), 1)
    check('buttons stand out: ' + name, min(out.values()) >= 3, out)


def nav_light():
    for theme in ('Light', 'Dark'):
        settings('Appearance'); tap('Theme mode'); time.sleep(.6); tap(theme, scroll=False); time.sleep(1.2); nav_pixels(f'{theme} appearance')
        tap('Text size'); time.sleep(1); nav_pixels(f'{theme} text size'); home(); nav_pixels(f'{theme} home')
        home_menu(); time.sleep(.6); nav_pixels(f'{theme} home menu'); home()
        tap('Add shortcut'); time.sleep(.8); nav_pixels(f'{theme} add shortcut'); tap('Add website…'); time.sleep(1.8); nav_pixels(f'{theme} website with keyboard'); key('BACK'); time.sleep(1); nav_pixels(f'{theme} website keyboard closed'); home()
        inj(up()); time.sleep(2); nav_pixels(f'{theme} list with keyboard'); hold(find('Calendar', exact=False)); time.sleep(1); nav_pixels(f'{theme} app menu'); tap('Rename'); time.sleep(1.8); nav_pixels(f'{theme} rename with keyboard'); key('BACK'); time.sleep(1); nav_pixels(f'{theme} rename keyboard closed'); home()
        settings('Calm'); tap('Focus mode'); tap('Allowed apps', exact=False); time.sleep(1.5); nav_pixels(f'{theme} allowed apps'); f = next((x for x in mine(tree()) if x.cls == 'EditText'), None)
        if f: tap(f); time.sleep(1.8); nav_pixels(f'{theme} allowed apps with keyboard')
        home(); home_menu(); tap('Widgets'); time.sleep(1); nav_pixels(f'{theme} widget space'); tap('Add widget'); time.sleep(3); nav_pixels(f'{theme} widget picker'); home()


# --- The date in other languages ---

def dates():
    """The day on Home in eight languages on three days, with and without the battery."""
    check('root', root()); adb('push', 'apk/loc.jar', '/data/local/tmp/loc.jar'); sh('settings put global auto_time 0; settings put global auto_time_zone 0')
    seen = {}
    for tag in ('en-US', 'de-DE', 'et-EE', 'hu-HU', 'ja-JP', 'ar-SA', 'fa-IR', 'he-IL', 'ar-EG', 'en-GB'):
        r = sh(f'CLASSPATH=/data/local/tmp/loc.jar app_process /system/bin Loc {tag}'); time.sleep(3); sh('input keyevent KEYCODE_HOME'); time.sleep(2)
        for day in ('122609052026', '030914302027', '050121072027'):
            sh('date ' + day + '.00; am broadcast -a android.intent.action.TIME_SET'); time.sleep(1.5); sh('input keyevent KEYCODE_HOME'); time.sleep(1.2)
            seen[f'{tag} {day}'] = [t for t in texts(mine(tree()))][:3]; shot(f'{tag} {day}')
        check('dates ' + tag, None, dict(now=sh('date +%F'), loc=r[-60:], locales=sh('getprop persist.sys.locale'), shown={k: v for k, v in seen.items() if k.startswith(tag)}))
    (OUT / 'dates.json').write_text(json.dumps(seen, ensure_ascii=False, indent=1))


def no_bar():
    """The battery joins the date when the status bar is off."""
    settings('Home screen'); tap('Status bar'); time.sleep(1); home()


def flashes():
    """Android 10: how often does a sheet bring the hidden bar back, and for how long?"""
    settings('Home screen'); tap('Status bar'); time.sleep(1); home()
    x, y = W * .85, H * .4
    def ways():
        yield 'home menu held', lambda: inj(f's {x:.0f} {y:.0f} {x:.0f} {y:.0f} 750')
        yield 'add shortcut tapped', lambda: tap('Add shortcut', scroll=False)
        yield 'app menu held', lambda: (inj(up()), time.sleep(1.6), hold(find('Camera', exact=False), 750))
        yield 'home menu right after an app', lambda: (sh('am start -W -a android.settings.SETTINGS'), time.sleep(1), inj(f'k 3 w 900 s {x:.0f} {y:.0f} {x:.0f} {y:.0f} 750'))
    for name, open_ in ways():
        rows = []
        for i in range(8):
            home(); time.sleep(.5); open_(); at = time.time(); seen = []
            for t in (.4, 1.5, 3, 6):
                time.sleep(max(0, at + t - time.time())); seen.append(is_hidden()[0])
            rows.append(''.join('.' if ok else 'B' for ok in seen))
            if not all(seen): shot(f'{name} {i} after 6 s')
        check('bar over the sheet: ' + name, not any('B' in r for r in rows), rows)
    home()


def films():
    """Many returns to Home on film, the finished build and 7.1.3 in turn."""
    check('root', root()); install('apk/v713.apk'); launch(); tap('Not now'); tap('Done'); set_home(); key('HOME'); time.sleep(1)
    f = f'/data/data/{PKG}/shared_prefs/com.parem.launcher.xml'; sh('am start -W -a android.settings.SETTINGS'); sh('am force-stop ' + PKG); time.sleep(.5)
    sh(f"sed -i -e '/APP_THEME/d' -e 's#</map>#<int name=\"APP_THEME\" value=\"1\" /></map>#' {f}"); key('HOME'); time.sleep(3); shot('home light theme')
    for turn in range(3):
        for name, apk in (('v713', 'apk/v713.apk'), ('new', 'apk/new.apk')):
            adb('install', '-r', '-d', apk, timeout=180); sh(f'cmd package compile -m speed -f {PKG}', timeout=180); key('HOME'); time.sleep(6)
            for part in range(2):
                rec = subprocess.Popen(['adb', 'shell', 'screenrecord --time-limit 24 --size 540x1200 --bit-rate 8000000 /data/local/tmp/r.mp4']); time.sleep(1)
                for _ in range(8): sh('am start -a android.settings.SETTINGS'); time.sleep(1.2); key('HOME'); time.sleep(.6)
                rec.wait(); adb('pull', '/data/local/tmp/r.mp4', OUT / f'{name}-{turn}-{part}.mp4')
    check('films', True)


def edges():
    kit.BACK = 'edge' if LEG.get('edge') else 'key'


def start():
    begin(); globals().update(W=kit.W, H=kit.H)


main({'films': [films], 'flashes': [start, flashes], 'dates': [start, dates], 'dates2': [start, no_bar, dates],
      'hidden': [start, hidden_bar, hidden_time, hidden_other],
      'nav': [start, nav_light],
      'keyboard': [start, swipes, after_app, odd_starts, quick_home, quick_back],
      'return': [start, returning],
      'barsback': [start, edges, bars, back_lists, back_settings],
      'forms': [begin_long, weather, forms, sheet_ends, long_settings],
      'weather': [begin_long, holds, weather],
      'modes': [start, windows_mode],
      'back': [start, edges, back_widgets, back_lists, back_settings],
      'light': [start, holds, light],
      'menu': [start, raised_menu],
      'bars': [start, bars, light],
      'long': [long_setup, long_settings, long_lists]})
