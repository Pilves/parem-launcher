from lab import *

FILE = 'shared_prefs/com.parem.launcher.xml'
API = LEG.get('api', 0)
OWN = LEG.get('own', '')          # the user's own correction, "enabled/mode", or untouched
BACK = OWN or '0/12'              # what must be there after gray ends
MARK, PLAIN, GLASS = 'lab.mark', 'lab.plain', 'lab.glass'
NAME = {MARK: 'Aardvark', PLAIN: 'Abacus', GLASS: 'Acetate'}
WSS = 'android.permission.WRITE_SECURE_SETTINGS'
AT = {}


# ---- state ----
def st():
    a = sh('settings get secure accessibility_display_daltonizer_enabled; settings get secure accessibility_display_daltonizer').split()
    return '/'.join(a)


def is_gray(s): return s == '1/0'


def until(want, secs=6):
    """want: 'gray', 'color' or an exact value."""
    t0 = time.time()
    while True:
        s = st(); ok = is_gray(s) if want == 'gray' else (not is_gray(s)) if want == 'color' else s == want
        if ok or time.time() - t0 > secs: return ok, time.time() - t0, s
        time.sleep(0.25)


def expect(name, want, secs=6, pic=False):
    ok, t, s = until(want, secs)
    check(name, ok, f'want {want}, is {s} after {t:.1f}s, front {top()}')
    if pic or not ok: shot(name)
    return ok


def stays(name, want, secs=4):
    """The state holds for a while, not only once."""
    t0 = time.time(); seen = []
    while time.time() - t0 < secs:
        s = st()
        if not seen or seen[-1][1] != s: seen.append((round(time.time() - t0, 1), s))
        time.sleep(0.4)
    good = all(is_gray(s) if want == 'gray' else (not is_gray(s)) if want == 'color' else s == want for _, s in seen)
    check(name, good, f'want {want} for {secs}s, saw {seen}, front {top()}')
    if not good: shot(name)
    return good


def pref_all():
    raw = sh(f'run-as {PKG} cat {FILE}')
    try: return {e.get('name'): e.get('value') if e.get('value') is not None else (e.text or '') for e in ET.fromstring(raw)}
    except ET.ParseError: return {}


def g():
    return {k[10:]: v for k, v in pref_all().items() if k.startswith('GRAYSCALE_')}


def pid(): return sh(f'pidof {PKG}')


# ---- moving about ----
def front(pkg, secs=10):
    end = time.time() + secs
    while time.time() < end:
        if top().startswith(pkg + '/'): return True
        time.sleep(0.3)
    return False


def home():
    sh('cmd statusbar collapse'); key('HOME')
    if not front(PKG, 4): key('HOME'); front(PKG, 8)
    time.sleep(0.8)


def start(pkg):
    """As another app or launcher would, not through Parem."""
    sh(f'am start -W -n {pkg}/lab.Main'); front(pkg)


def slot(pkg):
    """Tap the shortcut on Parem's Home."""
    if pkg not in AT:
        n = find(NAME[pkg]); AT[pkg] = n.centre
    x, y = AT[pkg]; sh(f'input tap {x} {y}')


def go(pkg):
    """Open an app through Parem."""
    home(); slot(pkg)
    if not front(pkg, 6): slot(pkg); front(pkg, 6)
    if not top().startswith(pkg): check('walk: could not open ' + pkg, False, top()); shot('could-not-open')


def recents(pkg):
    """Switch with the Recents key pressed twice, or by tapping the card."""
    key('APP_SWITCH'); time.sleep(1.2); key('APP_SWITCH')
    if front(pkg, 4): return True
    if 'lab.' in top(): key('APP_SWITCH'); time.sleep(1.2)
    n = find(NAME[pkg]); shot('recents-' + NAME[pkg])
    if n: tap(n)
    ok = front(pkg, 5); check('walk: recents to ' + pkg, ok or None, top()); return ok


def note(to, by):
    """Tap a notification that opens another app."""
    sh(f'am broadcast -f 0x10000020 -n {by}/lab.Post --es open {to}'); time.sleep(1.5)
    sh('cmd statusbar expand-notifications'); time.sleep(1.2)
    n = wait('Go to ' + to, 8)
    if n: tap(n)
    ok = front(to, 6)
    if not ok: check('walk: notification to ' + to, False, top()); shot('notification-missed')
    return ok


def kill():
    """Parem's process dies as it does when memory is short."""
    p = pid(); sh(f'run-as {PKG} kill -9 {p}'); time.sleep(1); return f'{p} -> {pid() or "gone"}'


def usage(on): sh(f'appops set {PKG} GET_USAGE_STATS {"allow" if on else "ignore"}')


def seed(**values):
    """Write preferences while Parem is stopped and another app is in front."""
    start(PLAIN); sh(f'am force-stop {PKG}'); time.sleep(0.5)
    r = ET.fromstring(sh(f'run-as {PKG} cat {FILE}'))
    for k, v in values.items():
        for e in [e for e in r if e.get('name') == k]: r.remove(e)
        if v is None: continue
        if isinstance(v, bool): ET.SubElement(r, 'boolean', name=k, value=str(v).lower())
        elif isinstance(v, tuple): ET.SubElement(r, 'long', name=k, value=str(v[0]))
        elif isinstance(v, int): ET.SubElement(r, 'int', name=k, value=str(v))
        else: ET.SubElement(r, 'string', name=k).text = v
    data = b"<?xml version='1.0' encoding='utf-8' standalone='yes' ?>\n" + ET.tostring(r, encoding='utf-8')
    adb('shell', f"am force-stop {PKG} </dev/null; run-as {PKG} sh -c 'cat > {FILE}'", data=data)
    lost = [k for k, v in values.items() if v is not None and k not in pref_all()]
    if lost: check('walk: seed lost', False, lost)


def slot_prefs(n, pkg):
    return {f'APP_NAME_{n}': NAME[pkg], f'APP_PACKAGE_{n}': pkg, f'APP_ACTIVITY_CLASS_NAME_{n}': 'lab.Main',
            f'APP_USER_{n}': 'UserHandle{0}', f'APP_URL_{n}': ''}


# ---- setup ----
def base(granted=True):
    check('android', None, sh('getprop ro.build.version.release') + ' own ' + (OWN or 'untouched') + ' ' + st())
    sh('cmd overlay enable-exclusive --category com.android.internal.systemui.navbar.threebutton')
    for p in (MARK, PLAIN, GLASS):
        install(build(f'lab-{p[4:]}.apk')); API >= 33 and sh(f'pm grant {p} android.permission.POST_NOTIFICATIONS')
    install(build(LEG.get('apk', 'rust-launcher-play-debug.apk'))); launch(); tap('Not now'); tap('Done')
    if OWN:
        e, m = OWN.split('/')
        sh(f'settings put secure accessibility_display_daltonizer {m}; settings put secure accessibility_display_daltonizer_enabled {e}')
    if granted: check('grant', None, sh(f'pm grant {PKG} {WSS}') or 'ok'); usage(True)
    set_home(); seed(HOME_APPS_NUM=3, **slot_prefs(1, MARK), **slot_prefs(2, PLAIN), **slot_prefs(3, GLASS))
    home(); shot('home', dump=True); t = tree()
    for p in NAME: AT[p] = find(NAME[p], t).centre


def drawer():
    home(); w, h = size(); sh(f'input swipe {w//2} {int(h*0.8)} {w//2} {int(h*0.35)} 200'); time.sleep(1.5)


def app_menu(pkg):
    """All apps, hold the app, Calm."""
    drawer(); n = wait(NAME[pkg], 6)
    if not n: shot('drawer-without-' + NAME[pkg], dump=True)
    hold(n); time.sleep(0.5); tap('Calm', scroll=False); time.sleep(0.5)


def gray_value(nodes=None):
    n = find('Grayscale', nodes); return (n.text or n.desc).replace('\n', ' = ') if n else 'no row'


def gray_sheet():
    home(); home_menu()
    if not find('Settings'): home_menu()
    tap('Settings', scroll=False); time.sleep(0.5); tap('Calm'); time.sleep(0.5); tap('Grayscale'); time.sleep(0.7)


def mark_ui():
    app_menu(MARK); a = shot('app-menu', dump=True); before = gray_value(); tap('Grayscale', scroll=False); time.sleep(0.8); shot('after-mark')
    app_menu(MARK); after = gray_value(); shot('app-menu-marked')
    check('mark through the app menu', MARK in g().get('APPS', ''), f'{before} -> {after}; {g()}')
    home()


# ---- per app ----
def per_app():
    go(MARK); expect('marked app opened from Parem is gray', 'gray', pic=True)
    check('color matrix', None, sh("dumpsys SurfaceFlinger | grep -i -A5 -m2 'color.*matrix\\|colorTransform' | head -20"))
    home(); expect('Home brings the own setting back', BACK, pic=True); check('stored', None, g())
    go(PLAIN); stays('unmarked app keeps color', 'color', 3)


def by_recents():
    go(PLAIN); go(MARK); expect('gray again', 'gray')
    if recents(PLAIN): expect('recents to an unmarked app', BACK, 8)
    if recents(MARK): expect('recents to the marked app', 'gray', 8)
    key('APP_SWITCH'); time.sleep(3); check('while Recents is open', None, st() + ' ' + top()); shot('recents-open'); home(); expect('Home from Recents', BACK)


def by_notification():
    go(MARK); expect('gray before the notification', 'gray')
    if note(PLAIN, PLAIN): expect('notification to an unmarked app', BACK, 8)
    if note(MARK, PLAIN): expect('notification to the marked app', 'gray', 8)
    home(); expect('Home after notifications', BACK)
    if note(MARK, PLAIN): expect('notification from Home to the marked app', 'gray', 8)
    if note(PLAIN, PLAIN): expect('and on to an unmarked app', BACK, 8)
    home()


def screen():
    go(MARK); expect('gray before screen off', 'gray')
    key('SLEEP'); time.sleep(3); off = st(); key('WAKEUP'); time.sleep(1); locked = st(); shot('woken'); sh('wm dismiss-keyguard'); time.sleep(1.5)
    check('screen off and on', None, f'off {off}, on the lock screen {locked}, after {st()} {top()}')
    if front(MARK, 2): stays('still gray after screen off and on', 'gray', 3)
    start(PLAIN); expect('unmarked app after screen off and on', BACK, 8); home()
    go(MARK); key('SLEEP'); time.sleep(2); start(PLAIN); key('WAKEUP'); sh('wm dismiss-keyguard'); expect('app changed while the screen was off', BACK, 8); home()


def killed():
    go(MARK); expect('gray before the kill', 'gray'); check('kill', None, kill())
    stays('still gray, marked app in front', 'gray', 2)
    start(PLAIN); ok, t, s = until(BACK, 6); check('killed, then an unmarked app', None, f'{s} after {t:.1f}s, process {pid() or "gone"}'); shot('killed-then-unmarked')
    home(); expect('killed, then Home', BACK, 8)
    go(MARK); expect('gray before force stop', 'gray'); sh(f'am force-stop {PKG}'); time.sleep(1)
    home(); expect('force stopped, then Home', BACK, 10); check('stored after force stop', None, g())
    go(MARK); expect('works again after force stop', 'gray'); home(); expect('and back', BACK)


def override():
    go(MARK); expect('gray before the user turns it off', 'gray')
    sh('settings put secure accessibility_display_daltonizer_enabled 0'); stays('the user turned color back on', '0/0', 4)
    home(); time.sleep(1); check('own setting after the user turned gray off', st() == BACK if OWN else None, f'{st()} own {BACK} {g()}')
    go(MARK); expect('marked app after that', 'gray'); home(); time.sleep(1.5)
    check('own setting one round later', st() == BACK if OWN else None, f'{st()} own {BACK}')
    own_again()


def own_again():
    e, m = BACK.split('/'); sh(f'settings put secure accessibility_display_daltonizer {m}; settings put secure accessibility_display_daltonizer_enabled {e}')


def revoke_usage():
    go(MARK); expect('gray before usage access goes', 'gray'); usage(False); expect('usage access revoked in the marked app', BACK, 8)
    home(); go(MARK); stays('without usage access nothing turns gray', 'color', 3)
    app_menu(MARK); check('menu without usage access', None, gray_value()); shot('menu-no-usage'); usage(True)
    home(); go(MARK); expect('usage access back', 'gray', 6); home(); expect('and Home', BACK)


def uninstall():
    go(MARK); expect('gray before uninstall', 'gray'); sh(f'pm uninstall {MARK}'); expect('marked app uninstalled in front', BACK, 8); shot('after-uninstall')
    home(); check('mark after uninstall', None, g()); install(build('lab-mark.apk')); time.sleep(2)
    home(); go(MARK); expect('installed again', 'gray', 6); home(); expect('and Home again', BACK)
    go(MARK); start(PLAIN); sh(f'pm uninstall {MARK}'); expect('uninstalled from another app', BACK, 6); home(); expect('at the end', BACK)


# ---- pages for someone without the grant ----
def pages():
    gray_row('settings-calm'); tap('Grayscale'); time.sleep(0.8); shot('no-grant', dump=True)
    tap('With a computer', scroll=False); time.sleep(0.8); shot('computer', dump=True)
    tap('Copy adb command', scroll=False); time.sleep(0.4); shot('copied'); time.sleep(2)
    tap('Share link', scroll=False); time.sleep(1.5); shot('share'); key('BACK'); time.sleep(0.8); shot('after-share')
    key('BACK'); time.sleep(0.6); tap('Check again', scroll=False); time.sleep(0.4); shot('check-again')
    if LEG.get('apk'):
        n = find('On this phone')
        if n: tap(n); time.sleep(0.8); shot('on-this-phone', dump=True); tap('Start pairing', scroll=False); time.sleep(1.5); shot('start-pairing', dump=True); check('pairing', None, texts()[:20])
    home()


def gray_row(name):
    home(); home_menu(); tap('Settings', scroll=False); time.sleep(0.5); tap('Calm'); time.sleep(0.6)
    if not find('Grayscale'): swipe(0.5, 0.75, 0.5, 0.35)
    check(name, None, gray_value()); shot(name)


def looks():
    """The same pages with large text, in the other languages, and sideways."""
    sh('settings put system font_scale 1.5'); time.sleep(2); gray_sheet(); shot('large'); tap('With a computer'); time.sleep(0.8); shot('large-computer', dump=True)
    swipe(0.5, 0.8, 0.5, 0.4); shot('large-computer-end'); home(); sh('settings put system font_scale 1.0'); time.sleep(2)
    if API >= 33:
        for l, comp in (('de', 'computer'), ('et', 'arvuti')):
            gray_sheet_first = None
            sh(f'cmd locale set-app-locales {PKG} --user 0 --locales en'); home(); gray_sheet()
            sh(f'cmd locale set-app-locales {PKG} --user 0 --locales {l}'); time.sleep(2); shot('lang-' + l, dump=True)
            n = find(comp, exact=False)
            if n and n.clickable: tap(n); time.sleep(0.8); shot('lang-computer-' + l)
        sh(f'cmd locale set-app-locales {PKG} --user 0 --locales en'); time.sleep(1)
    home()


def grant_from_app():
    """The app menu's row, with everything missing, step by step."""
    app_menu(MARK); check('menu without the grant', None, gray_value()); shot('app-menu-no-grant'); tap('Grayscale', scroll=False); time.sleep(0.8); shot('app-no-grant')
    tap('With a computer', scroll=False); time.sleep(0.6); sh(f'pm grant {PKG} {WSS}'); time.sleep(3.5)
    shot('granted-from-app', dump=True); check('after the grant', None, f'{st()} {texts(pkg=PKG)[:8]} {g()}')
    n = find('Agree')
    if n:
        tap(n); time.sleep(2); shot('usage-settings'); usage(True); key('BACK'); time.sleep(1.5)
        if not front(PKG, 2): key('BACK'); time.sleep(1)
        shot('back-from-usage', dump=True); check('back from usage access', None, f'{texts(pkg=PKG)[:8]} {g()}')
    app_menu(MARK); check('menu when ready', None, gray_value()); shot('app-menu-ready')
    other = sh("cmd package query-activities --brief -a android.intent.action.MAIN -c android.intent.category.HOME").split()
    other = next((o for o in other if '/' in o and PKG not in o and 'settings' not in o.lower()), None); check('other home', None, other)
    sh(f'cmd package set-home-activity {other}'); time.sleep(1); launch(); time.sleep(1)
    w, h = size(); sh(f'input swipe {w//2} {int(h*0.8)} {w//2} {int(h*0.35)} 200'); time.sleep(1.5); hold(NAME[MARK]); tap('Calm', scroll=False); time.sleep(0.5)
    check('menu when Parem is not home', None, gray_value()); tap('Grayscale', scroll=False); time.sleep(0.8); shot('needs-home', dump=True); key('BACK'); set_home(); home()


def fresh_grant():
    """A new user: the grant arrives while the computer page is open."""
    sh(f'pm revoke {PKG} {WSS}'); time.sleep(1.5); home(); gray_sheet(); shot('fresh'); tap('With a computer', scroll=False); time.sleep(0.6)
    sh(f'pm grant {PKG} {WSS}'); time.sleep(3.5); shot('fresh-granted', dump=True); expect('the first grant turns gray on', 'gray'); check('stored after the grant', None, g())
    key('BACK'); time.sleep(0.8); check('Settings row', None, gray_value()); shot('row-after-grant')
    home(); expect('Now stays on', 'gray')


def revoke_gray():
    """The grant disappears while the phone is gray."""
    sh(f'pm revoke {PKG} {WSS}'); time.sleep(1.5); home(); check('revoked while gray', None, f'{st()} {g()}')
    gray_row('row-revoked'); tap('Grayscale'); time.sleep(0.8); shot('revoked-sheet', dump=True); check('sheet', None, texts(pkg=PKG)[:12])
    home(); sh(f'pm grant {PKG} {WSS}'); home(); gray_sheet(); shot('toggles', dump=True); n = find('Now'); check('Now', None, repr(n) + n['checked']); tap(n); expect('Now off', BACK, 6); shot('now-off'); home()


main({
    'app': [base, mark_ui, per_app, by_recents, by_notification, screen, killed, override, revoke_usage, uninstall],
    'pages': [lambda: base(False), pages, looks, grant_from_app, fresh_grant, revoke_gray],
}) if LEG.get('part') in ('app', 'pages') else None
