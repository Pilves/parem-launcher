from lab import *

FILE = 'shared_prefs/com.parem.launcher.xml'
LISTENER = f'{PKG}/com.parem.launcher.helper.notifications.QuietNotificationListener'
API = LEG.get('api', 0)
T = 'lab.target'
U = 'UserHandle{0}'


# ---- preferences: only Home layout and gestures are written directly ----
def seed(values):
    raw = sh(f'run-as {PKG} cat {FILE}'); r = ET.fromstring(raw)
    for k, v in values.items():
        for e in [e for e in r if e.get('name') == k]: r.remove(e)
        if v is None: continue
        if isinstance(v, bool): ET.SubElement(r, 'boolean', name=k, value=str(v).lower())
        elif isinstance(v, int): ET.SubElement(r, 'int', name=k, value=str(v))
        else: ET.SubElement(r, 'string', name=k).text = v
    data = b"<?xml version='1.0' encoding='utf-8' standalone='yes' ?>\n" + ET.tostring(r, encoding='utf-8')
    adb('shell', f"am force-stop {PKG} </dev/null; run-as {PKG} sh -c 'cat > {FILE}'; am force-stop {PKG} </dev/null", data=data)
    time.sleep(1.5)
    now = pref_all()
    lost = [k for k, v in values.items() if v is not None and k not in now]
    if lost: check('seed lost', False, lost)


def pref_all():
    raw = sh(f'run-as {PKG} cat {FILE}')
    try: return {e.get('name'): e.get('value') if e.get('value') is not None else (e.text or '') for e in ET.fromstring(raw)}
    except ET.ParseError: return {}


def calm_prefs():
    p = pref_all()
    return {k: p.get(k) for k in ('FOCUS_MODE_ENABLED', 'FOCUS_MODE_END_TIME', 'FOCUS_MODE_WHITELIST', 'BAD_HABIT_APPS', 'MINDFUL_PAUSE_APPS', 'FOCUS_SCHEDULE_ENABLED', 'FOCUS_SCHEDULE', 'FOCUS_SCHEDULE_SKIP_UNTIL', 'OPEN_COUNTS') if p.get(k)}


def link(name, pkg=T):
    return dict(appName=name, packageName=pkg, activityClassName='lab.Main', userString=U)


def app(prefix, cls, pkg=T):
    return {f'{prefix}_PACKAGE': pkg, f'{prefix}_{cls}': 'lab.Main', f'{prefix}_USER': U}


def slot(n, name, pkg=T, url=''):
    return {f'APP_NAME_{n}': name, f'APP_PACKAGE_{n}': '' if url else pkg, f'APP_ACTIVITY_CLASS_NAME_{n}': '' if url else 'lab.Main',
            f'APP_USER_{n}': '' if url else U, f'APP_URL_{n}': url}


HOME = {'HOME_APPS_NUM': 4, **slot(1, 'Slot target'), **slot(2, ''), **slot(3, 'Site', url='https://example.com/'), **slot(4, 'Slot plain', 'lab.plain'),
        'APP_PACKAGE_2': '', 'APP_ACTIVITY_CLASS_NAME_2': '', 'APP_USER_2': '',
        'FOLDER_DATA': json.dumps({'2': {'name': 'Kit', 'apps': [link('Foldered target'), link('Foldered plain', 'lab.plain')]}}),
        'SWIPE_RIGHT_ACTION': 0, 'APP_NAME_SWIPE_RIGHT': 'Lab Target', 'APP_PACKAGE_SWIPE_RIGHT': T, 'APP_ACTIVITY_CLASS_NAME_SWIPE_RIGHT': 'lab.Main', 'APP_USER_SWIPE_RIGHT': U,
        'DOUBLE_TAP_ACTION': 0, 'DOUBLE_TAP_APP_PACKAGE': T, 'DOUBLE_TAP_APP_ACTIVITY': 'lab.Main', 'DOUBLE_TAP_APP_USER': U,
        'GESTURE_LETTERS_ENABLED': True, 'GESTURE_LETTER_MAPPINGS': f'L:{T}:lab.Main:{U}',
        **app('CLOCK_APP', 'CLASS_NAME'), **app('CALENDAR_APP', 'CLASS_NAME')}


# ---- typing: one key at a time, once the keyboard is up ----
def keyboard(): return 'mInputShown=true' in sh('dumpsys input_method | grep mInputShown')


def typed(s):
    end = time.time() + 4
    while time.time() < end and not keyboard(): time.sleep(0.3)
    time.sleep(0.3)
    for c in s: sh("input text '" + ('%s' if c == ' ' else c) + "'"); time.sleep(0.12)
    time.sleep(0.4)


def row(start, nodes=None):
    """The first list row whose name starts so; the drawer adds marks and counts after it."""
    return next((n for n in (tree() if nodes is None else nodes) if n.pkg == PKG and n.cls != 'EditText' and n.text.startswith(start)), None)


# ---- setup ----
def grant_notes(p): return API >= 33 and sh(f'pm grant {p} android.permission.POST_NOTIFICATIONS')


def helpers():
    for n in ('target', 'plain'):
        install(build(f'lab-{n}.apk')); grant_notes('lab.' + n); sh(f'am start -W -n lab.{n}/lab.Main'); time.sleep(1)
    for _ in range(3):
        if T in sh('cmd role get-role-holders android.app.role.BROWSER') or T in sh('dumpsys role | grep -A3 role.BROWSER'): break
        sh(f'cmd role add-role-holder android.app.role.BROWSER {T}'); time.sleep(1)
    check('browser role', None, sh('cmd package resolve-activity --brief -a android.intent.action.VIEW -c android.intent.category.BROWSABLE -d https://example.com'))


def setup():
    check('android', None, sh('getprop ro.build.version.release'))
    helpers(); install(); launch(); tap('Not now'); tap('Done')
    seed(HOME if LEG.get('home') is not False else {}); set_home(); go_home(); shot('home', dump=True)


def go_home():
    sh('cmd statusbar collapse'); key('HOME'); time.sleep(0.8)
    if PKG not in top(): key('HOME'); time.sleep(0.8)


def quiet_on():
    sh('cmd notification allow_listener ' + LISTENER)
    calm('Quiet notifications'); tap('Continue'); time.sleep(0.5); tap('Agree'); time.sleep(2); go_home()
    post(1); time.sleep(2); go_home()
    check('one note held', bool(find('1 held')), texts(pkg=PKG)[:12]); shot('held')


def post(i): return sh(f'am broadcast -f 0x10000020 -n {T}/lab.Post --ei id {i}')


def widget_on():
    t = tree(); c = next(n for n in t if re.fullmatch(r'\d+:\d\d', n.text))
    hold((int(size()[0] * 0.92), c.centre[1])); tap('Widgets', scroll=False); time.sleep(0.8)
    tap('Add widget'); wait('Search widgets…'); tap('On Home', scroll=False); time.sleep(0.5)
    typed('target box'); time.sleep(1); shot('widget-picker')
    n = next(n for n in tree() if '×' in n.text); tap(n); time.sleep(1.8); t = tree()
    b = next((n for n in t if n.cls == 'Button' and n.text.lower().startswith('create')), None)
    if b: tap(b); time.sleep(1.5)
    go_home(); check('widget on Home', bool(find('Box widget')), texts()[:14]); shot('home-with-widget', dump=True)


def calm(row):
    go_home(); menu(); tap('Settings', scroll=False); tap('Calm'); time.sleep(0.3); tap(row)


def menu():
    """Hold Home's background, right of the shortcuts."""
    w, h = size(); hold((int(w * 0.9), int(h * 0.62)))
    if not find('Widgets'): home_menu()


# ---- looking ----
def toast_up(): return 'Toast' in sh('dumpsys window windows | grep -E "Window #.*Toast"')


def state(want=''):
    """What is in front: an app, a Parem sheet, or a toast over Parem."""
    end = time.time() + 5; toast = ''
    while True:
        t = top()
        if 'lab.' in t.split('/')[0]:
            n = next((x for x in texts() if 'open via' in x), t); return 'opened ' + n
        if not toast and toast_up(): toast = 'toast '; break
        if PKG not in t: return 'other ' + t
        s = texts(pkg=PKG)
        k = next((k for k in ('Why are you opening', 'You’ve used', 'cannot access usage', 'could not check') if any(k in x for x in s)), None)
        if k: return 'sheet ' + ' / '.join(s)[:200]
        if time.time() > end: break
    if toast and 'lab.' in top().split('/')[0]: return 'opened, and a toast'
    return toast + page()


def page(nodes=None):
    s = [x.split('\n')[0] for x in texts(nodes, PKG)]
    if ('Slot target' in s and 'Kit' in s) or 'Add shortcut' in s: return 'home'
    return 'parem: ' + ' / '.join(s)[:200]


def drawer():
    w, h = size(); sh(f'input swipe {w//2} {int(h*0.9)} {w//2} {int(h*0.45)} 180'); time.sleep(1.2)


def double():
    w, h = size(); x, y = int(w * 0.85), int(h * 0.66); sh(f'(input tap {x} {y} &); sleep 0.13; input tap {x} {y}' if API == 30 else f'input tap {x} {y}; sleep 0.07; input tap {x} {y}'); time.sleep(0.3)


def letter_l():
    w, h = size(); x, y = int(w * 0.62), int(h * 0.6); d = int(w * 0.018)
    p = [(x, y + i * d * 2) for i in range(1, 11)]; p += [(x + i * d, p[-1][1]) for i in range(1, 13)]
    sh(f'input motionevent DOWN {x} {y}; ' + '; '.join(f'input motionevent MOVE {a} {b}' for a, b in p) + f'; input motionevent UP {p[-1][0]} {p[-1][1]}')


def r_search(): drawer(); typed('targ')
def r_list():
    drawer(); shot('list'); time.sleep(1)
    if keyboard(): key('BACK')
    for _ in range(6):
        n = row('Lab Target')
        if n and n.centre[1] < size()[1] * 0.93: break
        swipe(0.5, 0.7, 0.5, 0.4, 500)
    tap(row('Lab Target'))
def r_shortcut(): drawer(); typed('zebra'); time.sleep(0.8); shot('shortcut-row'); tap('Zebra compose', exact=False, scroll=False)
def r_folder(): tap('Kit', scroll=False); time.sleep(0.4); tap('Foldered target', scroll=False)
def r_date():
    n = next(n for n in tree() if n.pkg == PKG and re.match(r'\w{3}, \d', n.text)); tap(n)
def r_clock(): tap(next(n for n in tree() if n.pkg == PKG and re.fullmatch(r'\d+:\d\d', n.text)))
def r_quiet():
    if not next((n for n in tree() if re.fullmatch(r'\d+ held', n.text)), None): post(7); time.sleep(2); go_home()
    tap(next(n for n in tree() if re.fullmatch(r'\d+ held', n.text))); time.sleep(0.5); tap('Lab Target: Note', exact=False, scroll=False)


ROUTES = {
    'home shortcut': lambda: tap('Slot target', scroll=False), 'folder': r_folder, 'app list': r_list, 'single match': r_search,
    'app shortcut': r_shortcut, 'swipe right': lambda: swipe(0.3, 0.62, 0.85, 0.63, 180), 'double tap': double, 'letter L': letter_l,
    'website': lambda: tap('Site', scroll=False), 'clock': r_clock, 'date': r_date, 'quiet list': r_quiet, 'widget': lambda: tap('Box widget', scroll=False)}


def go(name, want, do=None, then=None):
    go_home()
    for _ in range(12):
        if not toast_up(): break
        time.sleep(0.5)
    try:
        (do or ROUTES[name])(); got = state(want); s = shot(f'{LEG.get("part")}-{name}')
        check(f'{name}', got.startswith(want) if want else None, f'{got} [{s}] want {want}')
        if then: then()
        return got
    except (AssertionError, StopIteration) as e:
        s = shot(f'{name}-stuck', dump=True); check(name + ' not walked', False, f'{type(e).__name__} {e} [{s}]')


def every(want, skip=()):
    for r in ROUTES:
        if r not in skip: go(r, want if r != 'widget' else '')


# ---- Focus ----
def baseline():
    for r in ('home shortcut', 'website', 'letter L', 'double tap'): go('before: ' + r, 'opened', ROUTES[r])


def focus_start():
    calm('Focus mode'); shot('focus-sheet', dump=True)
    tap('Allowed apps', exact=False, scroll=False); time.sleep(0.6); typed('plain'); time.sleep(0.6); tap('Lab Plain', scroll=False); shot('focus-allowed'); tap('Save', scroll=False); time.sleep(0.6)
    shot('focus-after-allowed', dump=True); tap('Start…', scroll=False); time.sleep(0.5); shot('focus-duration'); tap('Enable', scroll=False); time.sleep(0.8)
    shot('focus-started', dump=True); check('focus saved', calm_prefs().get('FOCUS_MODE_ENABLED') == 'true', calm_prefs())


def focus_routes(): every('toast', skip=())


def focus_reach():
    for r in ('home shortcut', 'folder'): go('again: ' + r, 'toast', ROUTES[r])
    go('allowed app from Home', 'opened', lambda: tap('Slot plain', scroll=False))
    go('allowed app from folder', 'opened', lambda: (tap('Kit', scroll=False), tap('Foldered plain', scroll=False)))
    go('allowed app by search', 'opened', lambda: (drawer(), typed('plain')))
    go('phone app from the list', 'other', lambda: (drawer(), typed('phone')))
    go('typed 112', None, lambda: (drawer(), typed('112'), time.sleep(0.6), shot('typed-112', dump=True), key('ENTER')))
    go('Android Settings by search', None, lambda: (drawer(), typed('setting'), time.sleep(0.6), shot('typed-settings', dump=True), row('Settings') and 'Slot' not in page() and tap(row('Settings'))))
    go('command: timer', None, lambda: (drawer(), typed('timer 1m'), key('ENTER')))
    go('web search', None, lambda: (drawer(), typed(' hello'), time.sleep(0.4), key('ENTER')))
    go('typed 1123', 'other', lambda: (drawer(), typed('1123'), time.sleep(0.6), shot('typed-1123'), key('ENTER')))
    go('Focus menu', None, lambda: (menu(), shot('menu-in-focus', dump=True)))
    sh('am start -a android.settings.SETTINGS'); time.sleep(1.5); check('Android Settings from outside', 'settings' in top(), top())


def focus_hidden():
    """Hide the blocked app, then open it from the page of hidden apps."""
    go_home(); drawer(); typed('lab'); time.sleep(1); hold(row('Lab Target')); tap('Manage app', scroll=False); time.sleep(0.4); tap('Hide', exact=False, scroll=False); time.sleep(0.6); shot('hidden-done')
    def open_hidden():
        drawer(); typed('hidden apps'); time.sleep(0.5); shot('search-hidden', dump=True); key('ENTER'); time.sleep(1); tap('Hidden apps'); time.sleep(0.8); shot('hidden-page', dump=True)
        n = row('Lab Target'); tap(n); time.sleep(0.4); shot('hidden-menu', dump=True)
        if find('Open app'): tap('Open app', scroll=False)
    go('hidden app', 'toast', open_hidden)


def focus_installs():
    go_home(); install(build('lab-late.apk')); time.sleep(2)
    go('app installed during Focus', 'toast', lambda: (drawer(), typed('late'), time.sleep(0.5), key('ENTER')))
    check('uninstall allowed app', None, adb('uninstall', 'lab.plain')); time.sleep(2); go_home(); shot('home-without-plain', dump=True)
    go('removed allowed app from folder', None, lambda: (tap('Kit', scroll=False), tap('Foldered plain', scroll=False)))
    menu(); tap('Focus mode', scroll=False); time.sleep(0.5); shot('focus-sheet-active', dump=True)
    install(build('lab-plain.apk')); time.sleep(2)
    go('allowed app back again', 'opened', lambda: (drawer(), typed('plain'), time.sleep(0.5), key('ENTER')))
    check('uninstall blocked app', None, adb('uninstall', T)); time.sleep(2); go_home(); shot('home-without-target', dump=True)
    go('removed blocked app from folder', None, lambda: (tap('Kit', scroll=False), tap('Foldered target', scroll=False)))
    install(build('lab-target.apk')); time.sleep(2); go_home(); shot('home-target-back')
    go('blocked app back again', 'toast', lambda: r_folder())
    check('focus still on', calm_prefs().get('FOCUS_MODE_ENABLED') == 'true', calm_prefs())


# ---- Mindful pause ----
def pause_on():
    go_home(); drawer(); typed('lab'); time.sleep(0.8); hold(row('Lab Target')); shot('hold-menu', dump=True)
    tap('Calm', scroll=False); time.sleep(0.4); shot('hold-menu-calm', dump=True); tap('Mindful pause', scroll=False); time.sleep(0.6)
    check('pause saved', T in calm_prefs().get('MINDFUL_PAUSE_APPS', ''), calm_prefs()); shot('after-pause-on')


def pause_routes():
    for i, r in enumerate(ROUTES):
        if r == 'widget': go(r, ''); continue
        go(r, 'sheet', then=(through if i % 2 else (lambda: leave('Go back'))) if r != 'quiet list' else through)


def through():
    n = wait('Open Lab Target', 9) or wait('Open', 1, exact=False)
    s = shot('pause-ready', dump=True)
    if not n: check('  ready row', False, f'{texts(pkg=PKG)} {s}'); return
    tap(n); time.sleep(1); check('  goes through', T in top(), f'{top()} {texts()[:3]} [{shot("through")}]')


def leave(how):
    if how == 'Go back': tap('Go back', scroll=False)
    else: key(how)
    time.sleep(0.8); check(f'  {how} leaves', T not in top(), f'{page()} [{shot("left")}]')
    time.sleep(5.5); check(f'  nothing opens later after {how}', T not in top() and PKG in top(), top())


# ---- limit ----
def limit_on():
    calm('App limits'); time.sleep(0.6); shot('limits-no-access', dump=True)
    check('access', None, sh(f'appops set {PKG} GET_USAGE_STATS allow'))
    calm('App limits'); time.sleep(0.8); shot('limits-empty', dump=True)
    tap('Add another app…' if find('Add another app…') else 'Add app', exact=False); time.sleep(0.8); shot('limits-pick', dump=True)
    tap('Lab Target'); time.sleep(0.6); shot('limits-rule', dump=True)
    tap('Duration', exact=False, scroll=False); time.sleep(0.6); shot('limits-wheel', dump=True); tap('Save', scroll=False); time.sleep(0.8); shot('limits-after', dump=True)
    check('limit saved', f'{T}=15' in calm_prefs().get('BAD_HABIT_APPS', ''), calm_prefs())


def limit_routes():
    go('under the limit', 'opened', ROUTES['home shortcut'])
    time.sleep(66); go_home(); seed({'BAD_HABIT_APPS': f'{T}=1'}); go_home(); time.sleep(2); shot('home-after-minute')
    for r in ROUTES: go(r, 'sheet' if r != 'widget' else '')


def limit_answers():
    go('limit, go back', 'sheet', ROUTES['home shortcut'], lambda: (tap('Go back', scroll=False), check('  back', T not in top(), page())))
    go('limit, open anyway', 'sheet', ROUTES['home shortcut'], lambda: (tap('Open anyway', scroll=False), time.sleep(1), check('  opens', T in top(), top())))
    go('limit asks again', 'sheet', ROUTES['home shortcut'])
    go('limit in the drawer, back', 'sheet', ROUTES['single match'], lambda: (key('BACK'), shot('drawer-after-back'), check('  page', None, page())))
    go('limit in the drawer, go back', 'sheet', ROUTES['single match'], lambda: (tap('Go back', scroll=False), shot('drawer-after-go-back'), check('  page', None, page())))
    calm('App limits'); time.sleep(0.6); tap('Lab Target', exact=False); time.sleep(0.4); shot('rule', dump=True); tap('Mindful pause', scroll=False); time.sleep(0.5)
    check('both saved', T in calm_prefs().get('MINDFUL_PAUSE_APPS', ''), calm_prefs()); shot('limits-both', dump=True)
    go('limit and pause', 'sheet', ROUTES['home shortcut'], through)
    go('limit and pause in search', 'sheet', ROUTES['single match'], lambda: leave('Go back'))
    sh(f'appops set {PKG} GET_USAGE_STATS ignore'); go_home(); time.sleep(1); shot('home-access-gone')
    go('no access, open anyway', 'sheet', ROUTES['home shortcut'], lambda: (tap('Open anyway', scroll=False), time.sleep(0.6), check('  then pause', 'Why' in state(), state()), through()))
    go('no access, settings', 'sheet', ROUTES['home shortcut'], lambda: (tap('Open usage access settings', scroll=False), time.sleep(1.5), check('  system page', None, top()), shot('usage-access-page')))
    # Focus on top of both
    go_home(); menu(); tap('Focus for 25 min', scroll=False); time.sleep(0.4); shot('quick-focus'); time.sleep(3)
    for r in ('home shortcut', 'single match', 'app list', 'app shortcut'): go('focus over both: ' + r, 'toast', ROUTES[r], lambda: check('  page after', None, page()))


def limit_leaving():
    sh(f'appops set {PKG} GET_USAGE_STATS allow'); calm('Focus mode'); tap('Disable', scroll=False); tap(wait('End focus', 9)); time.sleep(0.6)
    calm('App limits'); time.sleep(0.6); tap('Lab Target', exact=False); time.sleep(0.4); tap('Mindful pause', scroll=False); time.sleep(0.5); check('limit only', None, calm_prefs())
    asleep = lambda: (sh('input keyevent KEYCODE_SLEEP'), time.sleep(3), sh('input keyevent KEYCODE_WAKEUP'), sh('wm dismiss-keyguard'), time.sleep(1.5))
    for r in ('home shortcut', 'single match'):
        go(f'{r}, limit, Home key', 'sheet', ROUTES[r], lambda: (key('HOME'), time.sleep(0.6), check('  home', page() == 'home', f'{top()} {page()}')))
        go(f'{r}, limit, screen off', 'sheet', ROUTES[r], lambda: (asleep(), check('  after waking', 'You’ve used' in str(texts()), f'{page()} [{shot("limit-woken")}]')))
        if find('Open anyway'): tap('Open anyway', scroll=False); time.sleep(1); check('  opens after waking', T in top(), top())
        go(f'{r}, limit, process ended', 'sheet', ROUTES[r], lambda: (kill(), check('  not opened', T not in top(), f'{top()} {page()} [{shot("limit-killed")}]')))
    go_home(); x, y = find('Slot target').centre
    sh(f'input tap {x} {y}; input tap {x} {y}; input tap {x} {y}'); time.sleep(2.5); check('three quick taps', None, f'{top()} {page()} [{shot("limit-quick-taps")}]')
    key('BACK'); time.sleep(0.8); check('  one Back closes it', page() == 'home', f'{top()} {page()}')


# ---- a new install: clock, date and swipes as they come ----
def plain():
    if LEG.get('search'): sh('pm enable com.google.android.googlequicksearchbox'); time.sleep(3)
    sh('am start -W -n com.google.android.deskclock/com.android.deskclock.DeskClock'); time.sleep(2)
    check('android', None, sh('getprop ro.build.version.release')); helpers(); install(); launch(); tap('Not now'); tap('Done'); set_home(); go_home(); time.sleep(2); shot('home', dump=True)
    check('clock and calendar apps', None, {k: v for k, v in pref_all().items() if k.startswith(('CLOCK_APP', 'CALENDAR_APP'))})


def number(n): return lambda: (drawer(), typed(n), time.sleep(0.5), key('ENTER'), time.sleep(2))
def swipe_left(): swipe(0.8, 0.62, 0.25, 0.63, 180)


def plain_routes(when):
    go(f'{when}: clock', None, r_clock); go(f'{when}: date', None, r_date)
    go(f'{when}: swipe right', None, ROUTES['swipe right']); go(f'{when}: swipe left', None, swipe_left)
    for n in ('112', '911', '1123'): go(f'{when}: type {n}, Enter', None, number(n))
    go(f'{when}: phone', None, lambda: (drawer(), typed('phone')))
    go(f'{when}: website typed', None, lambda: (drawer(), typed('example.com'), time.sleep(0.4), shot('typed-website'), key('ENTER'), time.sleep(1.5)))


def plain_free(): plain_routes('no focus')


def plain_focus():
    go_home(); menu(); tap('Focus for 25 min', scroll=False); time.sleep(0.5); shot('quick-focus'); time.sleep(4); plain_routes('focus')
    calm('App limits'); time.sleep(0.5); shot('limits-in-focus'); go_home()


def expiry():
    """The 25 minutes run out while Home is in front, then while another app is."""
    root(); sh('settings put global auto_time 0'); go('blocked before the end', 'toast', lambda: (drawer(), typed('targ')))
    go_home(); sh(f'date @{int(sh("date +%s")) + 1560}'); time.sleep(2); shot('focus-over-home')
    go('opens after the end', 'opened', lambda: (drawer(), typed('targ')))
    go_home(); menu(); shot('menu-after-end', dump=True); check('menu offers Focus again', bool(find('Focus for 25 min')), texts(pkg=PKG)); key('BACK')
    check('saved state', None, calm_prefs())


def plain_pause():
    for name in ('clock', 'calendar'):
        go_home(); drawer(); typed(name); time.sleep(1)
        if 'clock' in top() or 'calendar' in top(): key('HOME')
    # Pause both without opening them: hold the row in the full list.
    for name in ('Calendar', 'Clock'):
        go_home(); drawer(); time.sleep(1); hold(row(name)); tap('Calm', scroll=False); time.sleep(0.4); tap('Mindful pause', scroll=False); time.sleep(0.6)
    check('paused', None, calm_prefs())
    go('pause: clock', 'sheet', r_clock, lambda: shot('pause-clock')); go('pause: date', 'sheet', r_date)


# ---- a tablet turns ----
def turn_all():
    check('android', None, sh('getprop ro.build.version.release') + str(size())); helpers(); install(); launch(); tap('Not now'); tap('Done'); seed(HOME); set_home(); go_home(); shot('home', dump=True)


def tablet_pause():
    for r in ('home shortcut', 'folder', 'single match'):
        for ready in (False, True):
            go(f'{r}, turn {"when ready" if ready else "during the wait"}', 'sheet', ROUTES[r])
            if ready: wait('Open Lab Target', 8)
            rotate(1); time.sleep(1); check('  turned', 'Why' in str(texts(pkg=PKG)), f'{page()} [{shot("turned", dump=True)}]')
            n = wait('Open Lab Target', 8)
            if n: tap(n); time.sleep(1.2)
            check('  opens after turning', T in top(), f'{top()} {page()}'); go_home(); shot('home-turned'); rotate(0)
    go_home(); drawer(); typed('lab'); time.sleep(1); hold(row('Lab Target')); time.sleep(0.5); rotate(1); time.sleep(1); shot('menu-turned', dump=True)
    key('BACK'); time.sleep(1); shot('list-after-menu', dump=True); rotate(0); time.sleep(1); shot('list-turned-back', dump=True); go_home()
    go('turn, then Back', 'sheet', ROUTES['single match']); rotate(1); key('BACK'); time.sleep(0.8); check('  page', None, f'{page()} [{shot("turned-then-back")}]'); rotate(0)


# ---- leaving ----
def as_root(): check('root', root(), sh('id -u')); time.sleep(1)


def package_changes():
    """Apps come and go while the pause is on screen."""
    go('install during the pause', 'sheet', ROUTES['home shortcut']); install(build('lab-late.apk')); time.sleep(3)
    check('  pause still there', 'Why' in str(texts(pkg=PKG)), f'{page()} [{shot("installed-in-pause")}]')
    n = find('Open Lab Target')
    if n: tap(n); time.sleep(1.2); check('  opens', T in top(), top())
    go('app removed during the pause', 'sheet', ROUTES['home shortcut']); adb('uninstall', T); time.sleep(3)
    check('  after removal', None, f'{page()} [{shot("removed-in-pause", dump=True)}]')
    n = find('Open', exact=False)
    if n: tap(wait('Open Lab Target', 6) or wait('Open', 1, exact=False)); time.sleep(0.8); check('  tap on a removed app', None, f'{state()} [{shot("removed-tap")}]')
    install(build('lab-target.apk')); time.sleep(2); go_home(); shot('back-again')
    go('pause kept for a reinstalled app', 'sheet', lambda: (drawer(), typed('targ')))


def schedule_starts():
    """A Focus window begins while the pause counts down."""
    sh('settings put global auto_time 0')
    now = int(sh('date +%s')); h, m = map(int, sh('date "+%H %M"').split()); at = (h * 60 + m + 10) % 1440
    seed({'FOCUS_SCHEDULE_ENABLED': True, 'FOCUS_SCHEDULE': f'127,{at},{(at + 60) % 1440}'}); go_home(); time.sleep(1)
    go('pause before the window', 'sheet', lambda: (drawer(), typed('targ')))
    r = sh(f'date @{now + 660}'); check('  clock moved', None, r + ' ' + sh('date'))
    n = wait('Open Lab Target', 8)
    if n: tap(n); time.sleep(0.5); got = state('toast'); check('  Focus wins over an open pause', got.startswith('toast'), f'{got} [{shot("window-started")}]')
    go_home(); shot('home-in-window'); menu(); tap('Focus mode', scroll=False); time.sleep(0.5); shot('window-sheet', dump=True)
    tap('Disable', scroll=False); tap(wait('End focus', 8)); time.sleep(0.8); check('  window ended early', None, calm_prefs())
    go('pause again after ending the window', 'sheet', lambda: (drawer(), typed('targ')))


def leaving():
    for how in ('BACK', 'HOME', 'Go back'):
        for r in ('home shortcut', 'single match'): go(f'{r}, {how}', 'sheet', ROUTES[r], lambda: leave(how))


def screen_off():
    for r in ('home shortcut', 'single match'):
        go(f'{r}, screen off', 'sheet', ROUTES[r]); sh('input keyevent KEYCODE_SLEEP'); time.sleep(7)
        sh('input keyevent KEYCODE_WAKEUP'); sh('wm dismiss-keyguard'); time.sleep(1.5)
        check('  after waking', None, f'{top()} {page()} [{shot("woken", dump=True)}]')
        n = find('Open Lab Target')
        if n: tap(n); time.sleep(1); check('  opens after waking', T in top(), top())


def rotate(n): sh(f'settings put system accelerometer_rotation 0; settings put system user_rotation {n}'); time.sleep(2)


def rotation():
    for r in ('home shortcut', 'single match'):
        go(f'{r}, rotate', 'sheet', ROUTES[r]); rotate(1); check('  turned', None, f'{page()} [{shot("turned", dump=True)}]')
        rotate(0); check('  turned back', None, f'{page()} [{shot("turned-back", dump=True)}]')
        n = wait('Open Lab Target', 8)
        if n: tap(n); time.sleep(1)
        check('  opens after rotation', T in top(), f'{top()} {page()}')


def kill():
    old = sh(f'pidof {PKG}'); sh(f'su 0 kill -9 {old} || kill -9 {old}'); time.sleep(3)
    check('  process ended', None, f'{old} -> {sh("pidof " + PKG)}')


def kills():
    for r in ('home shortcut', 'single match'):
        go(f'{r}, process ended', 'sheet', ROUTES[r]); kill(); check('  after', T not in top(), f'{top()} {page()} [{shot("killed", dump=True)}]')
        time.sleep(5); check('  nothing opens later', T not in top(), top())
    go('pause still set', 'sheet', ROUTES['home shortcut'])


def elsewhere():
    """Another app comes to the front during the countdown, then Back or Home."""
    go('away during the pause', 'sheet', ROUTES['home shortcut']); sh('am start -a android.settings.SETTINGS'); time.sleep(6)
    key('BACK'); time.sleep(1); check('  returned with Back', None, f'{top()} {page()} [{shot("returned", dump=True)}]')
    go('early taps', 'sheet', ROUTES['home shortcut'])
    n = find('Open Lab Target') or find('Open Lab Target in', exact=False)
    if n:
        x, y = n.centre; go_home(); a, b = find('Slot target').centre
        sh(f'input tap {a} {b}; sleep 0.8; ' + f'input tap {x} {y}; sleep 0.3; ' * 5)
        check('  early taps do nothing', T not in top(), f'{top()} [{shot("early-taps")}]')
        time.sleep(4); check('  pause still there', 'Why' in str(texts(pkg=PKG)), page()); tap('Open Lab Target', scroll=False); time.sleep(1); check('  opens once ready', T in top(), top())


def focus_end():
    go_home(); menu(); tap('Focus for 25 min', scroll=False); time.sleep(4)
    def sheet():
        go_home(); menu(); tap('Focus mode', scroll=False); time.sleep(0.4); tap('Disable', scroll=False); time.sleep(0.4)
    on = lambda: calm_prefs().get('FOCUS_MODE_ENABLED') == 'true'
    sheet(); shot('end-early', dump=True); tap('Go back', scroll=False); time.sleep(0.5); check('Go back keeps Focus', on(), f'{page()} [{shot("end-go-back", dump=True)}]')
    sheet(); key('BACK'); time.sleep(0.4); check('Back keeps Focus', on(), f'{page()} [{shot("end-back")}]')
    sheet(); key('HOME'); time.sleep(6); check('Home keeps Focus', on(), f'{page()} [{shot("end-home")}]')
    sheet(); kill(); check('ending the process keeps Focus', on(), f'{page()} [{shot("end-killed")}]')
    go('blocked after that', 'toast', ROUTES['home shortcut'])
    sheet(); rotate(1); shot('end-turned', dump=True); rotate(0); shot('end-turned-back', dump=True)
    n = wait('End focus', 8)
    if n: tap(n); time.sleep(1)
    check('Focus ended', not on(), f'{page()} {calm_prefs()} [{shot("end-done", dump=True)}]')
    go('pause rule again', 'sheet', ROUTES['home shortcut'])


main({'focus': [setup, quiet_on, widget_on, baseline, focus_start, focus_routes, focus_reach, focus_hidden, focus_installs],
      'pause': [setup, quiet_on, widget_on, pause_on, pause_routes],
      'limit': [setup, quiet_on, widget_on, limit_on, limit_routes, limit_answers, limit_leaving],
      'default': [plain, plain_free, plain_focus, expiry, plain_pause],
      'tablet': [turn_all, pause_on, tablet_pause, focus_end],
      'leave': [as_root, setup, pause_on, leaving, screen_off, rotation, kills, elsewhere, focus_end, package_changes, schedule_starts]})
