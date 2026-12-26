from lab import *

FILE = 'shared_prefs/com.parem.launcher.xml'
LISTENER = f'{PKG}/com.parem.launcher.helper.notifications.QuietNotificationListener'
API = LEG.get('api', 0)
T = 'lab.target'
U = 'UserHandle{0}'


# ---- preferences: only Home layout and gestures are written directly ----
def seed(values):
    sh('am start -W -a android.settings.SETTINGS'); time.sleep(0.8)  # the Home app in front would restart at once and see an empty file
    sh(f'am force-stop {PKG}'); time.sleep(0.4)
    raw = sh(f'run-as {PKG} cat {FILE}'); r = ET.fromstring(raw)
    for k, v in values.items():
        for e in [e for e in r if e.get('name') == k]: r.remove(e)
        if v is None: continue
        if isinstance(v, bool): ET.SubElement(r, 'boolean', name=k, value=str(v).lower())
        elif isinstance(v, tuple): ET.SubElement(r, 'long', name=k, value=str(v[0]))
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
    helpers(); install(build(LEG.get('apk', 'rust-launcher-play-debug.apk'))); launch(); tap('Not now'); tap('Done')
    seed(HOME if LEG.get('home') is not False else {}); set_home(); go_home(); shot('home', dump=True)


def go_home():
    sh('cmd statusbar collapse'); key('HOME'); time.sleep(0.8)
    if PKG not in top(): key('HOME'); time.sleep(0.8)


def quiet_on():
    sh('cmd notification allow_listener ' + LISTENER)
    calm('Quiet notifications'); tap('Continue'); time.sleep(0.5); tap('Agree'); time.sleep(2); go_home()
    post(1); time.sleep(2); go_home()
    check('one note held', bool(find('Held notifications: 1')), texts(pkg=PKG)[:12]); shot('held')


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
    if not next((n for n in tree() if re.fullmatch(r'Held notifications: \d+', n.text)), None): post(7); time.sleep(2); go_home()
    tap(next(n for n in tree() if re.fullmatch(r'Held notifications: \d+', n.text))); time.sleep(0.5); tap('Lab Target: Note', exact=False, scroll=False)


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
    sh(f'appops set {PKG} GET_USAGE_STATS allow'); calm('Focus mode'); tap('End focus', scroll=False); time.sleep(5.5); tap(wait('End focus', 9)); time.sleep(0.6)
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
    tap('End focus', scroll=False); time.sleep(5.5); tap(wait('End focus', 8)); time.sleep(0.8); check('  window ended early', None, calm_prefs())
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
        go_home(); menu(); tap('Focus mode', scroll=False); time.sleep(0.4); tap('End focus', scroll=False); time.sleep(0.4)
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


# ---- retest: Focus messages on a 360 dp wide phone ----
def narrow(): sh('wm size 1080x2340; wm density 480; settings put system time_12_24 12'); time.sleep(3)
def font(n): sh(f'settings put system font_scale {n}'); time.sleep(3)
def clear_toast():
    for _ in range(16):
        if not toast_up(): return
        time.sleep(0.5)


def now_ms(): return int(sh('date +%s')) * 1000
def minute(): h, m = map(int, sh('date "+%H %M"').split()); return h * 60 + m


NOFOCUS = dict(FOCUS_MODE_ENABLED=False, FOCUS_SCHEDULE_ENABLED=False, FOCUS_SCHEDULE_SKIP_UNTIL=(0,), FOCUS_MODE_WHITELIST='lab.plain')


def focus_kinds():
    m = minute(); a, b = (m - 60) % 1440, (m + 180) % 1440
    return {'timer': dict(FOCUS_MODE_ENABLED=True, FOCUS_MODE_END_TIME=(now_ms() + 24 * 60000,)),
            'window': dict(FOCUS_SCHEDULE_ENABLED=True, FOCUS_SCHEDULE=f'127,{a},{b}'),
            'always': dict(FOCUS_SCHEDULE_ENABLED=True, FOCUS_SCHEDULE='127,0,0')}


def messages():
    for f in (1.0, 1.3, 2.0):
        font(f)
        for kind, values in focus_kinds().items():
            seed({**NOFOCUS, **values}); go_home(); clear_toast(); tap('Slot target', scroll=False); pic = shot(f'toast {f} {kind}'); up = toast_up()
            check(f'font {f}, {kind}: message', up and T not in top(), f'toast {up} {top()} [{pic}]')
        seed({**NOFOCUS, 'FOCUS_MODE_WHITELIST': ''}); go_home(); clear_toast(); menu(); shot(f'menu {f}'); tap('Focus for 25 min', scroll=False); pic = shot(f'toast {f} calls only'); up = toast_up()
        check(f'font {f}, started without allowed apps: message', up, f'toast {up} [{pic}] {calm_prefs()}')
    font(1.0)


def field(): return next((n.text for n in tree() if n.pkg == PKG and n.cls == 'EditText'), None)


def typing():
    seed({**NOFOCUS, **focus_kinds()['timer']}); clear_toast(); go_home(); drawer(); end = time.time() + 5
    while time.time() < end and not keyboard(): time.sleep(0.3)
    seen = []
    for c in 'target': sh(f'input text {c}'); time.sleep(0.9); seen.append((c, toast_up(), T in top()))
    f = field(); check('typing a blocked app is not interrupted', not any(a or b for _, a, b in seen) and f == 'target', f'{seen} field {f!r} [{shot("typed target", dump=True)}]')
    time.sleep(3); check('nothing opens or closes after a pause', field() == 'target' and T not in top(), f'{field()} {top()}')
    key('ENTER'); time.sleep(0.2); check('Enter says why', toast_up() and T not in top(), f'{top()} {page()} [{shot("enter blocked")}]')
    clear_toast(); go_home(); drawer(); typed('targ'); time.sleep(0.6); n = row('Lab Target'); check('row is there', bool(n), page())
    if n: tap(n); check('a tap says why', toast_up() and T not in top(), f'{top()} {page()} [{shot("tap blocked")}]')
    clear_toast(); go_home(); drawer(); typed('targ'); time.sleep(0.5); [sh('input keyevent KEYCODE_DEL') or time.sleep(0.15) for _ in range(4)]; typed('plain'); time.sleep(1); check('an allowed app still opens by itself', 'lab.plain' in top(), f'{top()} {page()}')
    go_home(); drawer(); typed('zebra'); time.sleep(1); check('shortcut of a blocked app while typing', not toast_up() and T not in top(), f'{toast_up()} {page()} [{shot("typed zebra")}]'); key('ENTER'); time.sleep(0.8); pic = shot('enter on shortcut'); check('Enter on its shortcut says why', T not in top() and toast_up(), f'toast {toast_up()} {top()} {page()} [{pic}]')
    seed(NOFOCUS)


def series(name, secs=6):
    """Pictures and state about every second after an action."""
    t0 = time.time(); out = []
    while time.time() - t0 < secs:
        t = time.time() - t0; pic = shot(f'{name} {t:.1f}s'); up = toast_up(); out.append((round(t, 1), 'toast' if up else '-', pic[:3]))
        time.sleep(0.2)
    return out


def enter_series():
    """Enter and the keyboard's own search key on a blocked app and on its shortcut, several times."""
    seed({**NOFOCUS, **focus_kinds()['timer']}); go_home(); w, h = size()
    for i in range(3):
        for what in ('target', 'zebra'):
            for how in ('key', 'screen'):
                clear_toast(); go_home(); drawer(); typed(what); time.sleep(2); up = keyboard(); before = sh('logcat -d | tail -1')[:18]
                sh('input keyevent KEYCODE_ENTER' if how == 'key' else f'input tap {int(w * 0.93)} {int(h * LEG.get("enter", 0.9))}')
                s_ = series(f'{what} {how} {i + 1}'); p = page(); ok = any(x[1] == 'toast' for x in s_) and p == 'home' and T not in top()
                check(f'{what}, {how}, round {i + 1}', ok, f'keyboard {up} at {before} {s_} then {p[:120]} {top()}')
    seed(NOFOCUS)


# ---- retest: the sheet after the lock service went off ----
LOCK = f'{PKG}/com.parem.launcher.helper.MyAccessibilityService'


def lock_off():
    seed({**NOFOCUS, 'DOUBLE_TAP_ACTION': 3}); go_home(); sh('dumpsys deviceidle tempwhitelist ' + PKG)
    sh(f'settings put secure enabled_accessibility_services {LOCK}; settings put secure accessibility_enabled 1'); time.sleep(4)
    p = pref_all(); check('lock service ran once', p.get('LOCK_SERVICE_CONNECTED') == 'true', {k: v for k, v in p.items() if 'LOCK' in k})
    sh('settings put secure enabled_accessibility_services null; settings delete secure enabled_accessibility_services; settings put secure accessibility_enabled 0'); time.sleep(2)
    w, h = size() if LEG.get('wide') else (1080, 2340)
    for f in (1.0, 1.3, 2.0):
        font(f); seed({'LOCK_SERVICE_OFF_EXPLAINED': False, 'LOCK_SERVICE_CONNECTED': True, 'DOUBLE_TAP_ACTION': 3}); go_home(); w, h = 1080, 2340
        double(); time.sleep(1.2); t = tree(); s = shot(f'lock off {f}', dump=True); body = next((n for n in t if 'accessibility service' in n.text and len(n.text) > 200), None)
        text = body.text if body else ''
        parts = [x for x in ('Parem’s', "Android tells Parem's service when you tap inside Parem", 'invisible lock area', 'asks Android to lock the screen', 'gets no events from other apps and cannot read your screen', 'Nothing it sees is stored or sent anywhere', 'turn it off any time') if x not in text]
        rows_ = {x: (n.box if n else None) for x in ('Agree and open settings', 'Use device admin instead (PIN after every lock)', 'Not now') for n in [find(x, t)]}
        ok = lambda n: n and n[3] <= h and n[3] - n[1] > 60
        check(f'font {f}: disclosure text', text and set(parts) <= {'Parem’s'}, f'missing {parts} | {text}')
        check(f'font {f}: buttons on screen', all(ok(b) for b in rows_.values()) if f < 2 else None, f'{rows_} body {body.box if body else None} [{s}]')
        if not all(ok(b) for b in rows_.values()):
            n = 0
            while n < 6 and not ok((find('Not now') or Node(bounds='[0,0][0,0]')).box): swipe(0.5, 0.8, 0.5, 0.3); n += 1
            check(f'font {f}: buttons after {n} swipes', n < 6, f'{[(x, find(x)) for x in rows_]} [{shot(f"lock off {f} scrolled")}]')
        key('BACK'); time.sleep(0.6); check(f'font {f}: Back closes it', page() == 'home', page())
    font(1.0); seed({'DOUBLE_TAP_ACTION': 0})


# ---- retest: places in the list of allowed apps ----
def prof(*args): return sh('su 1000 env CLASSPATH=/data/local/tmp/prof.jar app_process / lab.Prof ' + ' '.join(map(str, args)))
def label(n): return 'Lab ' + n.title()


def private_space(lock):
    r = prof('quiet', USER['id'], 'on' if lock else 'off'); time.sleep(4); r = prof('state', USER['id'])
    check(f'walk: private space {"locked" if lock else "open"}', ('true' in r) == lock, r)


USER = {}


def allowed_setup():
    check('root', root(), sh('id -u')); sh('setprop fw.max_users 10; setprop persist.sys.max_profiles 10')
    setup(); [install(build(f'lab-{n}.apk')) for n in ('late', 'one', 'two', 'three', 'four')]
    if LEG.get('private'):
        adb('push', build('prof.jar'), '/data/local/tmp/prof.jar'); sh('chmod 644 /data/local/tmp/prof.jar')
        r = sh('pm create-user --profileOf 0 --user-type android.os.usertype.profile.PRIVATE labprivate'); u = USER['id'] = int(re.search(r'id (\d+)', r).group(1))
        check('private space', None, r + ' ' + sh(f'am start-user -w {u}', timeout=120)); time.sleep(3)
        adb('install', '-t', '-r', '--user', u, build('lab-secret.apk')); time.sleep(3); time.sleep(LEG.get('settle', 90)); check('secret app', None, sh(f'pm list packages --user {u} lab.') + ' | user 0: ' + sh('pm list packages --user 0 lab.'))
    go_home(); time.sleep(2)


def whitelist(): return [x for x in calm_prefs().get('FOCUS_MODE_WHITELIST', '').split(',') if x]


def allowed_open(name, home=True):
    """Focus › Allowed apps. Without the Home role Parem is opened from its icon."""
    clear_toast()
    if home: go_home()
    else: sh('am start -a android.settings.SETTINGS'); time.sleep(1); launch()
    menu(); tap('Settings', scroll=False); tap('Calm'); time.sleep(0.4); tap('Focus mode'); time.sleep(0.6); n = find('Allowed apps', exact=False); count = (n.text or n.desc) if n else None; shot(name + ' sheet'); tap(n); time.sleep(0.8); shot(name + ' list', dump=True)
    leak(name); return count


def leak(name):
    if not LEG.get('private') or USER.get('open'): return
    bad = [n.text or n.desc for n in tree() if n.cls != 'EditText' and 'ecret' in n.text + n.desc and n.pkg == PKG]; check(f'{name}: no private name', not bad, bad)


class Closed(Exception): pass


def whole(fn):
    """Repeat a visit to the picker when an app change in the open Private Space closed it."""
    for i in range(4):
        try: return fn()
        except Closed: check('picker closed by itself', None, f'visit {i + 1}, {page()}'); go_home(); time.sleep(15)
    raise AssertionError('picker closed four times')


def tick(name, want=None):
    if not find('Save'): raise Closed
    typed(name); time.sleep(0.7); up = False
    for i in range(3):  # five ticked apps stay above the match and can push it under the keyboard
        n = next((n for n in tree() if n.pkg == PKG and n.cls != 'EditText' and label(name) in (n.text or n.desc) and n.box[3] - n.box[1] > 60), None)
        if n or i == 2: break
        swipe(0.5, 0.5, 0.5, 0.33, 400)
    if i and n: check(f'tick {name}: match only after scrolling', None, f'{i} [{shot("scrolled to " + name)}]')
    if n: tap(n); time.sleep(0.1); up = toast_up()
    s = shot('tick ' + name); leak('tick ' + name)
    if want is not None: check(f'tick {name}: ' + ('message' if want else 'no message'), bool(n) and up == want, f'toast {up} [{s}]')
    for _ in name: sh('input keyevent KEYCODE_DEL')
    time.sleep(0.4); clear_toast() if up else None; return bool(n)


def save(name, want):
    if not find('Save'): raise Closed
    tap('Save', scroll=False); time.sleep(0.8); n = find('Allowed apps', exact=False); got = whitelist()
    check(name, sorted(got) == sorted('lab.' + w for w in want), f'{got} want {want}; row {(n.text or n.desc) if n else None} [{shot(name)}]')


def allowed_private():
    USER['open'] = True; private_space(False); whole(lambda: (allowed_open('five apps'), [tick(n, False) for n in ('one', 'two', 'three', 'four', 'secret')], save('five apps saved', ['one', 'two', 'three', 'four', 'secret'])))
    USER['open'] = False; go_home(); private_space(True); c = allowed_open('locked, sixth app'); check('row while locked', None, c); tick('plain', True); check('typing its name finds nothing', not tick('secret'), texts(pkg=PKG)[:8]); save('nothing dropped', ['one', 'two', 'three', 'four', 'secret'])
    allowed_open('locked, swap'); tick('four', False); tick('plain', False); tick('late', True); save('one swapped, private app kept', ['one', 'two', 'three', 'plain', 'secret'])
    sh(f'am force-stop {PKG}'); go_home(); time.sleep(3); c = allowed_open('locked, new process'); check('row after a restart', None, c); tick('late', True); save('kept after a restart', ['one', 'two', 'three', 'plain', 'secret'])
    # In Focus the private app opens once the space is open, and nothing else changed
    go_home(); menu(); tap('Focus for 25 min', scroll=False); time.sleep(3); go('allowed app in Focus', 'opened', lambda: (drawer(), typed('plain'))); go('app no longer allowed', None, lambda: (drawer(), typed('four'), key('ENTER'))); check('  stayed out', 'lab.four' not in top(), top())
    go_home(); USER['open'] = True; private_space(False); go_home(); drawer(); typed('secret'); time.sleep(1.5); check('private app opens in Focus', 'lab.secret' in top(), f'{top()} {page()} [{shot("secret in focus")}]')
    seed({'FOCUS_MODE_ENABLED': False}); go_home()


def remove(n): r = adb('uninstall', 'lab.' + n); time.sleep(3); return r


def freed_private():
    USER['open'] = True; check('uninstall one', None, remove('one')); whole(lambda: (check('row counts four', None, allowed_open('one uninstalled, space open')), tick('late', False), save('place of an uninstalled app is free', ['two', 'three', 'plain', 'secret', 'late'])))
    USER['open'] = False; go_home(); private_space(True); go_home(); check('uninstall two', None, remove('two')); c = allowed_open('two uninstalled, space locked'); check('row while locked', None, c); tick('four'); time.sleep(0.5); tap('Save', scroll=False); time.sleep(0.8); check('after an uninstall while locked', 'lab.secret' in whitelist(), whitelist())
    seed({'FOCUS_MODE_WHITELIST': 'lab.two,lab.three,lab.plain,lab.secret,lab.late'}); go_home(); check('other Home app', None, elsewhere_home()); c = allowed_open('two uninstalled, Parem not Home', home=False); check('row without the Home role', None, c); tick('four', False); tap('Save', scroll=False); time.sleep(0.8); got = whitelist()
    check('its place is free when Parem is not the Home app', 'lab.four' in got and 'lab.two' not in got, got); shot('not home saved'); set_home(); go_home()


def elsewhere_home():
    names = sh('cmd package query-activities --brief -a android.intent.action.MAIN -c android.intent.category.HOME').split()
    o = next((o for o in names if '/' in o and PKG not in o and 'settings' not in o.lower()), None); r = sh(f'cmd package set-home-activity {o}'); time.sleep(1); return f'{o} {r}'


def allowed_plain():
    allowed_open('five apps'); [tick(n, False) for n in ('one', 'two', 'three', 'four', 'plain')]; tick('late', True); save('five apps saved', ['one', 'two', 'three', 'four', 'plain'])
    go_home(); remove('one'); c = allowed_open('one uninstalled'); check('row counts four', None, c); tick('late', False); tick('target', True); save('place of an uninstalled app is free', ['two', 'three', 'four', 'plain', 'late'])
    go_home(); check('other Home app', None, elsewhere_home()); launch(); remove('two'); c = allowed_open('two uninstalled, Parem not Home', home=False); check('row without the Home role', None, c); tick('target', False); save('free when Parem is not the Home app', ['three', 'four', 'plain', 'late', 'target'])
    sh('input keyevent KEYCODE_HOME'); time.sleep(1); remove('three'); c = allowed_open('three uninstalled from another Home app', home=False); check('row after an uninstall while away', None, c); install(build('lab-one.apk')); time.sleep(2); set_home(); go_home(); allowed_open('Home again'); tick('one', False); save('free again at Home', ['four', 'plain', 'late', 'target', 'one'])


# ---- retest: Calm menu, limit, grayscale for one app, screen time ----
def limit_back():
    check('access', None, sh(f'appops set {PKG} GET_USAGE_STATS allow')); sh(f'am start -W -n {T}/lab.Main'); time.sleep(64); go_home()
    seed({'BAD_HABIT_APPS': f'{T}=1', 'MINDFUL_PAUSE_APPS': None}); go_home(); time.sleep(2)
    outside = lambda: (sh('input tap 500 260'), time.sleep(0.8))
    for r in ('home shortcut', 'folder', 'single match', 'app list', 'app shortcut'):
        for how, act in (('Go back', lambda: tap('Go back', scroll=False)), ('Back', lambda: key('BACK')), ('a tap outside', outside)):
            go(f'{r}, limit, {how}', 'sheet', ROUTES[r], lambda: (act(), time.sleep(0.6), check(f'  {how} ends at Home', page() == 'home', f'{top()} {page()} [{shot("limit left")}]')))
    go('limit, Open anyway', 'sheet', ROUTES['single match'], lambda: (tap('Open anyway', scroll=False), time.sleep(1.2), check('  opens', T in top(), top())))
    go('limit asks again', 'sheet', ROUTES['home shortcut']); seed({'BAD_HABIT_APPS': None})


def pause_without_access():
    sh(f'appops set {PKG} GET_USAGE_STATS default'); check('usage access', None, sh(f'appops get {PKG} GET_USAGE_STATS')); pause_on()
    for r, how in (('home shortcut', None), ('single match', None), ('app list', 'Go back'), ('folder', 'BACK')): go(f'pause, {r}', 'sheet', ROUTES[r], through if not how else (lambda h=how: leave(h)))
    go_home(); drawer(); typed('lab'); time.sleep(0.8); hold(row('Lab Target')); tap('Calm', scroll=False); time.sleep(0.5); shot('calm menu with pause on', dump=True); tap('Mindful pause', scroll=False); time.sleep(0.6); check('pause off again', T not in calm_prefs().get('MINDFUL_PAUSE_APPS', ''), calm_prefs())


GRAY = 'settings get secure accessibility_display_daltonizer_enabled; settings get secure accessibility_display_daltonizer'


def gray_for_app():
    """From an app's Calm menu with nothing granted and another Home app, to a gray app."""
    sh(f'pm revoke {PKG} android.permission.WRITE_SECURE_SETTINGS; appops set {PKG} GET_USAGE_STATS default'); time.sleep(1); check('other Home app', None, elsewhere_home()); launch()
    drawer(); typed('lab'); time.sleep(0.8); hold(row('Lab Target')); tap('Calm', scroll=False); time.sleep(0.4); shot('gray 1 calm menu', dump=True); tap('Grayscale', scroll=False); time.sleep(0.8); shot('gray 2 permission', dump=True); check('1 asks for the permission', bool(find('Check again') or find('With a computer')), texts(pkg=PKG)[:12])
    n = find('With a computer')
    if n: tap(n); time.sleep(0.8); shot('gray 3 computer', dump=True)
    sh(f'pm grant {PKG} android.permission.WRITE_SECURE_SETTINGS'); time.sleep(4); t = tree(); shot('gray 4 after the grant', dump=True); check('2 goes on to usage access', bool(find('usage access', t, exact=False)) and bool(find('Agree', t)), f'{texts(t, PKG)[:12]} | {sh(GRAY).split()}')
    tap('Agree', scroll=False); time.sleep(2); shot('gray 5 usage access page'); check('  Android page', None, f'{top()} {texts()[:12]}'); sh(f'appops set {PKG} GET_USAGE_STATS allow'); key('BACK'); time.sleep(1.8)
    if PKG not in top(): key('BACK'); time.sleep(1.5)
    t = tree(); shot('gray 6 back from usage access', dump=True); check('3 goes on to the Home app', bool(find('default home', t, exact=False)), f'{top()} {texts(t, PKG)[:12]}')
    tap('Set as default', exact=False, scroll=False); time.sleep(2.2); shot('gray 7 Android asks', dump=True); check('  Android page', None, f'{top()} {texts()[:14]}')
    n = next((n for n in tree() if n.text == 'Parem Launcher' or n.text.startswith('Parem Launcher')), None); n and tap(n); time.sleep(0.8); shot('gray 7 chosen'); b = find('Set as default') or find('SET AS DEFAULT'); b and tap(b); time.sleep(0.8); shot('gray 8 done')
    if PKG not in top(): key('BACK'); time.sleep(1); shot('gray 8 done after Back')
    time.sleep(1); p = pref_all(); check('4 the app is marked', T in p.get('GRAYSCALE_APPS', ''), f'{top()} {page()} ' + str({k: v for k, v in p.items() if 'GRAY' in k})); check('  the whole phone stays in color', sh(GRAY).split() != ['1', '0'], sh(GRAY).split())
    go_home(); check('Parem is Home', PKG in top(), top()); go('marked app', 'opened', ROUTES['home shortcut'], lambda: check('  gray', sh(GRAY).split() == ['1', '0'], f'{sh(GRAY).split()} [{shot("gray 9 app")}]')); go_home(); time.sleep(1); check('Home in color', sh(GRAY).split() != ['1', '0'], sh(GRAY).split())
    go_home(); drawer(); typed('lab'); time.sleep(0.8); hold(row('Lab Target')); tap('Calm', scroll=False); time.sleep(0.4); n = find('Grayscale'); check('menu says On', 'On' in (n.text + n.desc), (n.text or n.desc)); shot('gray 10 menu'); go_home()


def screen_time_names():
    for on in (False, True):
        sh(f'appops set {PKG} GET_USAGE_STATS {"allow" if on else "ignore"}'); go_home(); time.sleep(1.5); drawer(); typed('screen time'); time.sleep(0.8); shot(f'search screen time, access {on}', dump=True); a = texts(pkg=PKG)[:8]
        key('ENTER'); time.sleep(2.5); s = shot(f'after Enter, access {on}', dump=True); t = texts(pkg=PKG); check(f'search "screen time", access {on}', any('last 7 days' in x for x in t) if on else None, f'{a} -> {t[:10]} [{s}]')
        go_home(); menu(); tap('Settings', scroll=False); tap('Calm'); time.sleep(0.6); t = texts(pkg=PKG); shot(f'Settings Calm, access {on}', dump=True)
        check(f'Settings rows, access {on}', any(x.startswith('Usage access') for x in t) and any(x.startswith('Screen time this week') for x in t), t[:20])
        if on: tap('Screen time this week', scroll=False); time.sleep(2.5); t = texts(pkg=PKG); check('row opens the graph', any('last 7 days' in x for x in t), t[:8]); shot('graph from Settings')
    go_home()


# ---- retest 2: a running session and a changed clock ----
MORE = {25: (), 60: ('1 hour',), 120: ('1 hour', '2 hours')}
def epoch(): return int(sh('date +%s').split()[-1])


def set_epoch(t):
    import datetime
    sh(f'date -u {datetime.datetime.fromtimestamp(int(t), datetime.timezone.utc):%m%d%H%M%Y.%S}'); time.sleep(1.2)
    if abs(epoch() - t) > 8: check('walk: clock was set', False, f'{epoch()} wanted {t}')


def blocked(name, want=True):
    """Tap a shortcut on Home. During Focus a message comes instead of the app."""
    go_home(); clear_toast(); tap('Slot target', scroll=False); time.sleep(0.5); got = T not in top(); stem = shot(name); p = calm_prefs()
    check(name, None if want is None else got == want, f'{"blocked" if got else "opened"} at {sh("date +%H:%M:%S")}, on {p.get("FOCUS_MODE_ENABLED")}, {round((int(p.get("FOCUS_MODE_END_TIME") or 0) / 1000 - epoch()) / 60)} min left [{stem}]'); return got


def begin(mins, name=None):
    calm('Focus mode'); tap('Start…', scroll=False); time.sleep(0.6)
    for x in MORE[mins]: tap(x, scroll=False); time.sleep(0.5)
    if name: shot(name)
    t = epoch(); tap('Enable', scroll=False); time.sleep(1); end = int(calm_prefs().get('FOCUS_MODE_END_TIME') or 0) // 1000
    check(f'{mins} min started', abs(end - t - mins * 60) < 6, f'{end - t} s'); return end


def line_of_menu(name):
    go_home(); menu(); t = [x for x in texts(pkg=PKG) if 'ocus' in x or 'emaining' in x]; shot(name); key('BACK'); return t


def clock_hours():
    """An hour back and forward again keeps every session, and it still ends on time."""
    sh('settings put global auto_time 0; settings put global auto_time_zone 0; settings put system time_12_24 24'); seed({'FOCUS_MODE_WHITELIST': ''}); base = epoch() + 40 * 86400
    for mins in (120, 60, 25):
        set_epoch(base); end = begin(mins, f'choose {mins}'); blocked(f'{mins} min, at the start')
        for turn in (1, 2):
            t = epoch(); set_epoch(t - 3600); blocked(f'{mins} min, clock back an hour, {turn}'); check(f'{mins} min: menu', None, line_of_menu(f'{mins} menu back {turn}')); sh('am start -W -a android.settings.SETTINGS'); time.sleep(3); blocked(f'{mins} min, back an hour, after another app, {turn}')
            set_epoch(t + 20); blocked(f'{mins} min, forward again, {turn}')
        if mins == 120:
            t = epoch(); set_epoch(t - 3600); kill(); blocked('120 min, back an hour, Parem started again'); set_epoch(t + 5); blocked('120 min, right again after that')
        set_epoch(end - 25); blocked(f'{mins} min, shortly before the end'); set_epoch(end + 2); blocked(f'{mins} min, after the end', False); seed({'FOCUS_MODE_ENABLED': False})


def clock_days():
    """A day back ends every session at once instead of holding it for a day."""
    base = epoch() + 5 * 86400
    for mins in (25, 60, 120):
        set_epoch(base); begin(mins); t = epoch(); set_epoch(t - 86400); blocked(f'{mins} min, clock back a day', False); check(f'{mins} min: menu', None, line_of_menu(f'{mins} menu day back'))
        set_epoch(t + 30); blocked(f'{mins} min, right again after a day back', None); seed({'FOCUS_MODE_ENABLED': False})
        # Another app is in front while the clock changes, and Home comes only later
        set_epoch(base); begin(mins); t = epoch(); sh('am start -W -a android.settings.SETTINGS'); set_epoch(t - 86400); time.sleep(5); blocked(f'{mins} min, a day back behind another app', False); seed({'FOCUS_MODE_ENABLED': False})
    for mins, back in ((25, 150), (25, 170), (60, 120), (60, 130), (120, 60), (120, 64), (120, 70)): set_epoch(base); begin(mins); set_epoch(epoch() - back * 60); blocked(f'{mins} min, back {back} min', None); seed({'FOCUS_MODE_ENABLED': False})


# ---- retest 2: lock gesture off, and the first question about it ----
def strings(full):
    """English texts of the build, from the source of this branch's words, kept here to compare."""
    return dict(off="Parem's accessibility service is off, so your lock gesture cannot lock the screen. Android can turn it off after an app update or a crash. Turn it back on, or pick another action in Settings › Gestures.",
                body="Double tap to lock uses Android's accessibility service. Android tells Parem's service when you tap inside Parem. The service ignores every tap except the one on its own invisible lock area, and when that tap comes it asks Android to lock the screen. It gets no events from other apps and cannot read your screen. Nothing it sees is stored or sent anywhere. You can turn it off any time in Accessibility settings.",
                steps='After you agree, find Parem Launcher in the list and turn it on. Android then warns about full control of your phone. It shows that warning for every accessibility service, and it names abilities Parem does not request, such as reading your screen.' + ('\n\nIf the switch is greyed out: App info › menu › Allow restricted settings.' if full and API >= 33 else ''))


def sheet_now(name):
    """Text, buttons and places of the sheet as it opens."""
    t = tree(); s = shot(name, dump=True); body = max((n for n in t if n.pkg == PKG), key=lambda n: len(n.text), default=None)
    return body.text if body else '', {n.text: n.box for n in t if n.pkg == PKG and n.text and n is not body and len(n.text) > 3}, body.box if body else None, s


def screen(w, h, d): sh(f'wm size {w}x{h}; wm density {d}'); time.sleep(3)


def lock_gone():
    full = 'full' in LEG['apk']; want = strings(full); want = want['off'] + '\n\n' + want['body']
    seed({**NOFOCUS, 'DOUBLE_TAP_ACTION': 3}); go_home(); sh('dumpsys deviceidle tempwhitelist ' + PKG)
    sh(f'settings put secure enabled_accessibility_services {LOCK}; settings put secure accessibility_enabled 1'); time.sleep(4); check('lock service ran once', pref_all().get('LOCK_SERVICE_CONNECTED') == 'true')
    sh('settings put secure enabled_accessibility_services null; settings delete secure enabled_accessibility_services; settings put secure accessibility_enabled 0'); time.sleep(2)
    for w_, h_ in ((1080, 2340), (1080, 1920)):
        screen(w_, h_, 480)
        for f in (1.0, 1.3, 2.0):
            font(f); seed({'LOCK_SERVICE_OFF_EXPLAINED': False, 'LOCK_SERVICE_CONNECTED': True, 'DOUBLE_TAP_ACTION': 3}); go_home(); double(); time.sleep(1.4); text, rows_, box, s = sheet_now(f'lock off {w_ // 3}x{h_ // 3} {f}')
            b = rows_.get('Agree and open settings'); seen = bool(b) and b[3] <= h_ - 60 and b[3] - b[1] > 100; name = f'{w_ // 3}x{h_ // 3}, font {f}'
            check(f'{name}: full text', text == want, text if text != want else 'same as in the source'); check(f'{name}: Agree is visible at once', seen if f == 1.0 and h_ == 2340 else None, f'visible {seen}, {b}, text {box}, others {rows_} [{s}]')
            n = 0
            while n < 6 and not ((x := find('Not now')) and x.box[3] - x.box[1] > 100 and x.box[3] <= h_): swipe(0.5, 0.75, 0.5, 0.4); n += 1
            _, rows_, _, s = sheet_now(f'lock off {w_ // 3}x{h_ // 3} {f} end'); check(f'{name}: all choices after {n} swipes', n < 6 and len([x for x in ('Agree and open settings', 'Use device admin instead (PIN after every lock)', 'Not now') if x in rows_]) == 3 or None, f'{rows_} [{s}]')
            key('BACK'); time.sleep(0.6)
    screen(1080, 2340, 480); font(1.0); seed({'LOCK_SERVICE_OFF_EXPLAINED': False, 'LOCK_SERVICE_CONNECTED': True, 'DOUBLE_TAP_ACTION': 3}); go_home(); double(); time.sleep(1.4); tap('Agree and open settings', scroll=False); time.sleep(2); check('Agree opens the page', 'ccessib' in top() or 'settings' in top(), f'{top()} [{shot("agreed")}]'); go_home(); seed({'DOUBLE_TAP_ACTION': 0})


def first_question(tag):
    """The first question, from Settings and from the gesture, at two sizes of text."""
    out = {}
    for f in (1.0, 1.3):
        font(f); seed({**NOFOCUS, 'LOCK_SERVICE_CONNECTED': None, 'LOCK_SERVICE_OFF_EXPLAINED': None, 'DOUBLE_TAP_ACTION': 6}); go_home(); menu(); tap('Settings', scroll=False); tap('Gestures'); tap('Double tap action'); time.sleep(0.5)
        if find('Choose action'): tap('Choose action'); time.sleep(0.5)
        tap('Lock screen'); time.sleep(1); out[f'settings {f}'] = sheet_now(f'{tag} first from settings {f}')[:3]; go_home()
        seed({'LOCK_SERVICE_CONNECTED': None, 'LOCK_SERVICE_OFF_EXPLAINED': None, 'DOUBLE_TAP_ACTION': 3}); go_home(); double(); time.sleep(1.4); out[f'gesture {f}'] = sheet_now(f'{tag} first from gesture {f}')[:3]; go_home()
    font(1.0); return out


def first_same():
    """The same questions in the build before and in this one."""
    full = 'full' in LEG['apk']; want = strings(full); want = want['body'] + '\n\n' + want['steps']; narrow(); new = first_question('new')
    check('uninstall', None, adb('uninstall', PKG)); install(str(next(pathlib.Path('before').rglob(LEG['apk'])))); launch(); tap('Not now'); tap('Done'); set_home(); go_home(); seed(HOME); go_home(); old = first_question('old')
    for k in new:
        check(f'first question, {k}: text of the source', new[k][0] == want, new[k][0] if new[k][0] != want else 'same'); check(f'first question, {k}: same as before', new[k] == old[k], f'new {new[k][1:]} old {old[k][1:]}' + ('' if new[k][0] == old[k][0] else ' TEXT DIFFERS ' + old[k][0]))


main({'focus': [setup, quiet_on, widget_on, baseline, focus_start, focus_routes, focus_reach, focus_hidden, focus_installs],
      'pause': [setup, quiet_on, widget_on, pause_on, pause_routes],
      'limit': [setup, quiet_on, widget_on, limit_on, limit_routes, limit_answers, limit_leaving],
      'default': [plain, plain_free, plain_focus, expiry, plain_pause],
      'tablet': [turn_all, pause_on, tablet_pause, focus_end],
      'leave': [as_root, setup, pause_on, leaving, screen_off, rotation, kills, elsewhere, focus_end, package_changes, schedule_starts],
      'message': [setup, narrow, messages, typing, lock_off], 'typing': [setup, narrow, typing, lock_off], 'enter': [setup, enter_series], 'clock': [as_root, setup, clock_hours, clock_days], 'lock': [setup, narrow, lock_gone, first_same],
      'allowed': [allowed_setup, allowed_private, freed_private] if LEG.get('private') else [allowed_setup, allowed_plain],
      'calm': [setup, pause_without_access, limit_back, screen_time_names, gray_for_app]})
