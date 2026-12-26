import json, os
_leg = json.loads(os.environ.get('LEG_JSON', '{}'))
if _leg.get('release'): os.environ['LAB_PKG'] = 'com.parem.launcher'
from lab import *

RELEASE = bool(LEG.get('release'))   # the release builds cannot be read with run-as, so go in as root


def app(cmd): return f'cd /data/data/{PKG}; {cmd}' if RELEASE else f'run-as {PKG} {cmd}'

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
    raw = sh(app(f'cat {FILE}'))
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
    p = pid(); sh(f'run-as {PKG} kill -9 {p}'); time.sleep(1)
    if pid() == p: root(); sh(f'kill -9 {p}'); time.sleep(1)
    return f'{p} -> {pid() or "gone"}'


def menu():
    """Hold Home until its menu is there."""
    for _ in range(4):
        home_menu()
        if wait('Settings', 3): return
        home()


def usage(on): sh(f'appops set {PKG} GET_USAGE_STATS {"allow" if on else "ignore"}')


def seed(**values):
    """Write preferences while Parem is stopped and another app is in front."""
    start(PLAIN); sh(f'am force-stop {PKG}'); time.sleep(0.5)
    r = ET.fromstring(sh(app(f'cat {FILE}')).encode())
    for k, v in values.items():
        for e in [e for e in r if e.get('name') == k]: r.remove(e)
        if v is None: continue
        if isinstance(v, bool): ET.SubElement(r, 'boolean', name=k, value=str(v).lower())
        elif isinstance(v, tuple): ET.SubElement(r, 'long', name=k, value=str(v[0]))
        elif isinstance(v, int): ET.SubElement(r, 'int', name=k, value=str(v))
        else: ET.SubElement(r, 'string', name=k).text = v
    data = b"<?xml version='1.0' encoding='utf-8' standalone='yes' ?>\n" + ET.tostring(r, encoding='utf-8')
    adb('shell', f"am force-stop {PKG} </dev/null; " + app(f"sh -c 'cat > {FILE}'"), data=data)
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
    install(build(LEG.get('apk', 'rust-launcher-play-debug.apk'))); launch()
    for _ in range(5):
        n = find('Wait') or find('Close app')
        if n: tap(n); time.sleep(2); launch()
        elif find('Not now'): break
        else: time.sleep(2)
    tap('Not now'); tap('Done')
    if OWN:
        e, m = OWN.split('/')
        sh(f'settings put secure accessibility_display_daltonizer {m}; settings put secure accessibility_display_daltonizer_enabled {e}')
    if granted: check('grant', None, sh(f'pm grant {PKG} {WSS}') or 'ok'); usage(True)
    set_home(); seed(HOME_APPS_NUM=3, **slot_prefs(1, MARK), **slot_prefs(2, PLAIN), **slot_prefs(3, GLASS))
    home(); shot('home', dump=True); t = tree()
    for p in NAME: AT[p] = find(NAME[p], t).centre


def drawer():
    home(); w, h = size(); sh(f'input swipe {w//2} {int(h*0.8)} {w//2} {int(h*0.35)} 200'); time.sleep(1.5)


def from_list(pkg):
    drawer(); tap(NAME[pkg], exact=False, scroll=False); front(pkg, 6)


def app_menu(pkg):
    """All apps, hold the app, Calm."""
    drawer(); n = wait(NAME[pkg], 6, exact=False)
    if not n: shot('drawer-without-' + NAME[pkg], dump=True)
    hold(n); time.sleep(0.5); tap('Calm', scroll=False); time.sleep(0.5)


def gray_value(nodes=None):
    n = find('Grayscale', nodes); return (n.text or n.desc).replace('\n', ' = ') if n else 'no row'


def gray_sheet():
    home(); menu(); tap('Settings', scroll=False); time.sleep(0.5); tap('Calm'); time.sleep(0.5); tap('Grayscale'); time.sleep(0.7)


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
    go(MARK); key('SLEEP'); time.sleep(2); sh(f'am start -n {PLAIN}/lab.Main'); time.sleep(1); key('WAKEUP'); sh('wm dismiss-keyguard'); front(PLAIN); expect('app changed while the screen was off', BACK, 8); home()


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
    go(MARK); expect('gray before usage access goes', 'gray'); time.sleep(4); usage(False); expect('usage access revoked in the marked app', BACK, 8)
    home(); go(MARK); stays('without usage access nothing turns gray', 'color', 3)
    app_menu(MARK); check('menu without usage access', None, gray_value()); shot('menu-no-usage'); usage(True)
    home(); go(MARK); expect('usage access back', 'gray', 6); home(); expect('and Home', BACK)


def uninstall():
    go(MARK); expect('gray before uninstall', 'gray'); sh(f'pm uninstall {MARK}'); expect('marked app uninstalled in front', BACK, 8); shot('after-uninstall')
    home(); check('mark after uninstall', None, g()); install(build('lab-mark.apk')); time.sleep(2)
    from_list(MARK); expect('installed again', 'gray', 6); home(); expect('and Home again', BACK)
    from_list(MARK); start(PLAIN); sh(f'pm uninstall {MARK}'); expect('uninstalled from another app', BACK, 6); home(); expect('at the end', BACK)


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
    home(); menu(); tap('Settings', scroll=False); time.sleep(0.5); tap('Calm'); time.sleep(0.6)
    if not find('Grayscale'): swipe(0.5, 0.75, 0.5, 0.35)
    check(name, None, gray_value()); shot(name)


def looks():
    """The same pages with large text, in the other languages, and sideways."""
    sh('settings put system font_scale 1.5'); time.sleep(2); gray_sheet(); shot('large'); tap('With a computer'); time.sleep(0.8); shot('large-computer', dump=True)
    swipe(0.5, 0.8, 0.5, 0.4); shot('large-computer-end'); home(); sh('settings put system font_scale 1.0'); time.sleep(2)
    if API >= 33:
        sh(f'cmd locale set-app-locales {PKG} --user 0 --locales et'); time.sleep(2); home(); menu(); tap('Seaded', scroll=False); time.sleep(0.6); tap('Calm', exact=False) if find('Calm', exact=False) else shot('et-settings', dump=True)
        shot('et-calm', dump=True); tap('Seadista', exact=False); time.sleep(0.8); shot('et-sheet', dump=True)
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
    w, h = size(); sh(f'input swipe {w//2} {int(h*0.8)} {w//2} {int(h*0.35)} 200'); time.sleep(1.5); hold(wait(NAME[MARK], 6, exact=False)); tap('Calm', scroll=False); time.sleep(0.5)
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


# ---- the sheet's switches ----
NOW, FOC, LIM = 'Now', 'During focus', 'After a limit (until you come back to Parem)'


def switches(**on):
    """now=, focus=, limit= through the Settings sheet."""
    gray_sheet()
    for k, label in (('now', NOW), ('focus', FOC), ('limit', LIM)):
        if k in on:
            n = wait(label, 5)
            if n.checked != on[k]: tap(n)
    time.sleep(0.6); t = tree(); got = {l.split(' (')[0]: find(l, t).checked for l in (NOW, FOC, LIM)}
    check('switches', None, f'{got} {st()}'); home()


def now_switch():
    switches(now=True); expect('Now on', 'gray', pic=True); go(PLAIN); stays('Now holds in another app', 'gray', 3)
    sh('settings put secure accessibility_display_daltonizer_enabled 0'); home(); stays('color turned back on in Android', '0/0', 3); check('stored', None, g()); own_again()
    switches(now=True); expect('Now on again', 'gray'); switches(now=False); expect('Now off', BACK, pic=True)
    switches(now=True); sh('settings put secure accessibility_display_daltonizer 13'); home(); stays('the user picks another correction while gray', '1/13', 3); check('stored after the pick', None, g()); own_again()


def own_gray():
    """Android's own grayscale is on: Parem must leave it alone."""
    sh('settings put secure accessibility_display_daltonizer 0; settings put secure accessibility_display_daltonizer_enabled 1')
    go(MARK); time.sleep(1); home(); stays('own grayscale survives a marked app', '1/0', 3)
    switches(now=True); switches(now=False); stays('own grayscale survives Now', '1/0', 3); check('stored', None, g()); own_again(); home()


ALLOW = 'lab.mark,lab.plain,lab.glass'
def ms(sec): return int(sh('date +%s%3N')) + int(sec * 1000)


def focus_for(sec, **more):
    """A timed session that ends in sec seconds."""
    end = ms(sec); seed(FOCUS_MODE_ENABLED=True, FOCUS_MODE_END_TIME=(end,), FOCUS_MODE_WHITELIST=ALLOW, GRAYSCALE_ON_FOCUS=True, **more); home(); return end


def left(end): return (end - ms(0)) / 1000


def focus_ui():
    seed(FOCUS_MODE_WHITELIST=ALLOW, GRAYSCALE_APPS=MARK); switches(focus=True); check('no gray before Focus', st() == BACK, st())
    menu(); tap('Focus for 25 min', scroll=False); expect('Focus started from Home', 'gray', 4, pic=True)
    go(PLAIN); stays('Focus holds in an allowed app', 'gray', 3); check('focus job', None, sh(f'dumpsys jobscheduler | grep -A12 "{PKG}/com.parem.launcher.rust.Jobs" | head -30'))
    home(); menu(); tap('Focus mode', scroll=False); time.sleep(0.5); shot('focus running'); tap('End focus', scroll=False); time.sleep(6); tap('End focus', scroll=False)
    expect('Focus ended by hand', BACK, 5, pic=True); check('focus job gone', None, sh(f'dumpsys jobscheduler | grep -c "{PKG}/com.parem.launcher.rust.Jobs"'))


def end_in(name, end, want, slack=75):
    """Wait for the end and report how late the change came."""
    while left(end) > 0.3: time.sleep(min(1, max(0.1, left(end))))
    ok, t, s = until(want, slack); check(name, ok, f'want {want}, is {s}, {-left(end):.1f}s after the end, front {top()} {g()}')
    if not ok: shot(name)
    return ok


def focus_then_app():
    end = focus_for(35, GRAYSCALE_APPS=MARK); expect('Focus session is gray', 'gray'); go(MARK)
    while left(end) > -4: time.sleep(1)
    stays('Focus ended in a marked app: still gray', 'gray', 3); start(PLAIN); expect('then the marked app is left', BACK, 8); home(); expect('Home', BACK)


def app_then_focus():
    end = focus_for(40); go(MARK); expect('marked app in Focus', 'gray'); start(PLAIN); stays('marked app left, Focus still on', 'gray', 4)
    end_in('Focus ends while an unmarked app is open', end, BACK); home(); expect('Home', BACK)


def focus_home():
    end = focus_for(25); expect('gray at Home', 'gray'); end_in('Focus ends while Home is open', end, BACK); shot('focus-over-at-home')


def focus_dark():
    end = focus_for(30); go(PLAIN); key('SLEEP')
    while left(end) > -6: time.sleep(1)
    check('Focus ended with the screen off', None, st()); key('WAKEUP'); sh('wm dismiss-keyguard'); expect('screen on after Focus ended', BACK, 6); home()


def focus_kill():
    end = focus_for(35); go(PLAIN); expect('gray before the kill', 'gray'); check('kill in Focus', None, kill())
    end_in('Focus ends after Parem was killed', end, BACK, 30); home(); expect('Home', BACK)
    end = focus_for(25); go(PLAIN); sh(f'am force-stop {PKG}'); home(); expect('force stopped in Focus, then Home', 'gray', 4); go(PLAIN)
    end_in('Focus ends after a force stop', end, BACK, 30); home(); expect('Home after that', BACK)


def use(pkg, sec=63):
    start(pkg); time.sleep(sec)


def over(pkg):
    """Open an app past its limit."""
    home(); slot(pkg); n = wait('Open anyway', 6)
    if not n: check('walk: no limit warning', False, f'{top()} {texts()[:8]}'); shot('no-warning'); return False
    shot('limit-warning'); tap(n); return front(pkg, 6)


def limits():
    seed(FOCUS_MODE_ENABLED=False, GRAYSCALE_ON_FOCUS=False, GRAYSCALE_APPS=None, BAD_HABIT_APPS='lab.mark=1'); switches(limit=True); use(MARK)
    over(MARK); expect('past a limit is gray', 'gray', pic=True); start(PLAIN); stays('another app after a limit', 'gray', 3); home(); expect('back at Parem after a limit', BACK)
    over(MARK); expect('past the limit again', 'gray'); check('kill', None, kill()); start(PLAIN); check('killed past a limit, unmarked app', None, st()); home(); expect('killed past a limit, then Home', BACK, 8)
    over(MARK); key('SLEEP'); time.sleep(2); key('WAKEUP'); sh('wm dismiss-keyguard'); home(); expect('screen off past a limit, then Home', BACK, 8)


def limit_and_app():
    seed(GRAYSCALE_APPS=MARK); over(MARK); expect('past a limit in a marked app', 'gray'); recents(PLAIN); stays('marked app left, limit still on', 'gray', 4); home(); expect('Home ends both', BACK)


def limit_and_focus():
    end = focus_for(35, GRAYSCALE_APPS=None); over(MARK); expect('limit in Focus', 'gray')
    while left(end) > -4: time.sleep(1)
    stays('Focus ended, limit still on', 'gray', 3); home(); expect('Home ends the limit too', BACK)
    end = focus_for(40); over(MARK); expect('limit in Focus again', 'gray'); time.sleep(4); home(); stays('limit over, Focus still on', 'gray', 3); go(PLAIN); end_in('then Focus ends', end, BACK); home(); expect('Home last', BACK)


# ---- another Home app ----
def other_home():
    names = sh('cmd package query-activities --brief -a android.intent.action.MAIN -c android.intent.category.HOME').split()
    o = next((o for o in names if '/' in o and PKG not in o and 'settings' not in o.lower()), None)
    r = sh(f'cmd package set-home-activity {o}'); time.sleep(0.5); return f'{o} {r}'


def proc():
    p = pid()
    return f'pid {p or "gone"} adj ' + sh(f'cat /proc/{p}/oom_score_adj') + ' ' + ' '.join(sh(f'dumpsys activity processes {PKG} | grep -i -E "isFrozen|isPendingFreeze" | head -3').split()) if p else 'gone'


def watch(name, secs, want='color'):
    """Follow the setting until it is as wanted, for at most secs."""
    t0 = time.time(); log_ = []
    while time.time() - t0 < secs:
        s = st(); ok = is_gray(s) if want == 'gray' else (not is_gray(s)) if want == 'color' else s == want
        if ok: check(name, True, f'{s} after {time.time()-t0:.0f}s; {log_[-1:]}'); return True
        if not log_ or time.time() - log_[-1][0] > 15: log_.append((time.time(), f'{time.time()-t0:.0f}s {s} {proc()}'))
        time.sleep(1)
    check(name, False, f'{st()} after {secs}s; {[l for _, l in log_]}; front {top()}'); shot(name); return False


def home_in_marked():
    seed(GRAYSCALE_APPS=MARK); go(MARK); expect('gray before another Home', 'gray'); time.sleep(4); check('other home', None, other_home())
    watch('Home changed, marked app stays open', 100, BACK); set_home(); home(); expect('Parem again', BACK)
    go(MARK); time.sleep(4); other_home(); start(PLAIN); watch('Home changed, then an unmarked app', 100, BACK); set_home(); home()
    go(MARK); expect('gray before the other Home', 'gray'); time.sleep(4); other_home(); sh('input keyevent KEYCODE_HOME'); time.sleep(1.5); check('front', None, top())
    watch('Home changed, then the other Home', 100, BACK); shot('other-home'); start(PLAIN); expect('unmarked app from the other Home', BACK, 8)


def home_then_marked():
    """Leave Parem for another Home app and open the marked app from there."""
    set_home(); home(); expect('own setting at Parem', BACK); sh('am start -a android.settings.SETTINGS'); time.sleep(3); check('other home', None, other_home())
    sh(f'input keyevent KEYCODE_HOME; sleep 0.7; am start -n {MARK}/lab.Main'); time.sleep(2); check('marked app from the other Home', None, st() + ' ' + proc()); shot('marked-from-other-home')
    for p in ('com.android.settings/.Settings', 'com.google.android.deskclock/com.android.deskclock.DeskClock'): sh('am start -n ' + p); time.sleep(1.5); start(MARK)
    time.sleep(22); check('22 s in the marked app', None, st() + ' ' + proc())
    start(PLAIN); watch('unmarked app after the other Home', 100, BACK); check('stored', None, g())
    sh('input keyevent KEYCODE_HOME'); time.sleep(2); check('at the other Home', None, f'{st()} {top()} {proc()}'); shot('at-other-home')
    launch(); expect('Parem opened from its icon', BACK, 6); set_home(); home()


def home_after_limit():
    seed(GRAYSCALE_APPS=None, BAD_HABIT_APPS='lab.mark=1', GRAYSCALE_ON_LIMIT=True); use(MARK); home()
    over(MARK); expect('limit before another Home', 'gray'); time.sleep(4); check('other home', None, other_home()); sh('input keyevent KEYCODE_HOME'); time.sleep(2); check('limit after another Home', None, f'{st()} {top()} {g()}'); shot('limit-other-home')
    start(PLAIN); time.sleep(20); check('limit 20 s later', None, st()); launch(); expect('Parem opened again', BACK, 6); set_home(); home()


def android_page():
    """Follow Parem's own advice: turn color correction off in Android."""
    seed(GRAYSCALE_ON_LIMIT=False, BAD_HABIT_APPS=None); switches(now=True); expect('Now on', 'gray')
    sh('am start -a com.android.settings.ACCESSIBILITY_COLOR_SPACE_SETTINGS'); time.sleep(3); shot('android-page', dump=True)
    n = find('Use color correction'); 
    if n: tap(n); time.sleep(1); shot('android-page-off')
    check('turned off in Android', None, st()); home(); time.sleep(1); check('back at Parem', None, f'{st()} {g()}')
    sh('am start -a com.android.settings.ACCESSIBILITY_COLOR_SPACE_SETTINGS'); time.sleep(3); n = find('Use color correction')
    if n: tap(n); time.sleep(1); shot('android-page-on-again')
    check('own correction after turning it on again', st() == '1/' + BACK.split('/')[1] if OWN else None, f'{st()} own {BACK}'); own_again()


# ---- coming back quickly after a limit ----
def at_home(name, secs=8):
    """Is the phone still gray after a while on Home?"""
    front(PKG, 6); t0 = time.time(); ok, t, s = until(BACK, secs)
    check(name, ok, f'is {s} after {time.time()-t0:.1f}s on Home, front {top()} {g()}'); 
    if not ok:
        shot(name); drawer(); check('in the app list', None, st()); home(); check('Home pressed again', None, st())
        key('SLEEP'); time.sleep(2); key('WAKEUP'); sh('wm dismiss-keyguard'); time.sleep(2); check('screen off and on at Home', None, f'{st()} {top()}')
    return ok


def peek():
    seed(GRAYSCALE_APPS=None, BAD_HABIT_APPS='lab.mark=1,lab.glass=1', GRAYSCALE_ON_LIMIT=True); use(MARK); use(GLASS)
    for d in (-0.5, -0.3, -0.1, 0.1, 0.3, 0.5, 0.8):
        home(); slot(MARK); n = wait('Open anyway', 6); x, y = n.centre
        sh(f'input tap {x} {y}; sleep {d + 0.8:.1f}; input keyevent KEYCODE_HOME')
        if not at_home(f'Open anyway, Home about {d + 0.8:.1f}s later'): go(PLAIN); time.sleep(4); home(); expect('healed by a longer visit to another app', BACK, 5)


def glass():
    over(GLASS); expect('translucent app past a limit', 'gray'); time.sleep(4); shot('translucent'); key('BACK'); time.sleep(1.5)
    if not front(PKG, 1): key('HOME')
    if not at_home('back from a translucent app'): go(PLAIN); time.sleep(4); home(); expect('healed after another app', BACK, 5)


def late():
    """How long after a 25 minute Focus does color come back in another app?"""
    seed(FOCUS_MODE_WHITELIST=ALLOW, GRAYSCALE_ON_FOCUS=True); home(); menu(); tap('Focus for 25 min', scroll=False); expect('Focus started', 'gray', 4); go(PLAIN); expect('gray in the other app', 'gray')
    end = int(pref_all()['FOCUS_MODE_END_TIME']); check('minutes to go', None, left(end) / 60); a = sh('dumpsys alarm').split('\n')
    check('job alarm', None, '\n'.join(l.strip() for i, l in enumerate(a) if any('job.delay' in x for x in a[max(0, i - 1):i + 1]) or 'job.delay' in l)[:1500])
    b = sh('dumpsys jobscheduler').split('\n'); check('job', None, '\n'.join(l.strip() for i, l in enumerate(b) if any('com.parem.launcher.rust.Jobs' in x and 'JOB #' in x for x in b[max(0, i - 24):i + 1]))[:1900])
    while left(end) > 45: time.sleep(min(20, left(end) - 40))
    a = sh('dumpsys alarm').split('\n'); check('job alarm near the end', None, '\n'.join(a[i].strip()[:160] + ' ' + a[i + 1].strip()[:200] for i in range(len(a) - 1) if 'job.delay' in a[i])[:1500])
    while left(end) > 1: time.sleep(min(20, left(end)))
    end_in('color after a 25 minute Focus, in another app', end, BACK, 480); shot('after-focus'); home(); expect('Home', BACK)


def schedule_end():
    """A weekly window that ends in the next minutes, seen from another app."""
    h, m, sec = map(int, sh('date +%H:%M:%S').split(':')); stop = h * 60 + m + 2; end = ms((stop - h * 60 - m) * 60 - sec)
    seed(FOCUS_MODE_ENABLED=False, FOCUS_SCHEDULE_ENABLED=True, FOCUS_SCHEDULE=f'127,0,{stop}', FOCUS_SCHEDULE_SKIP_UNTIL=(0,), FOCUS_MODE_WHITELIST=ALLOW, GRAYSCALE_ON_FOCUS=True, GRAYSCALE_APPS=None)
    home(); expect('gray in a scheduled window', 'gray'); go(PLAIN); end_in('scheduled window ends in another app', end, BACK); home(); expect('Home', BACK); seed(FOCUS_SCHEDULE_ENABLED=False); home()


def double():
    w, h = size(); x, y = int(w * 0.85), int(h * 0.66); sh(f'input tap {x} {y}; input tap {x} {y}'); time.sleep(0.6)


def by_gesture():
    seed(SWIPE_LEFT_ACTION=9, SWIPE_LEFT_ENABLED=True, GRAYSCALE_APPS=None); home(); swipe(0.9, 0.7, 0.2, 0.7, 200); expect('swipe turns gray on', 'gray', pic=True); go(PLAIN); home(); swipe(0.9, 0.7, 0.2, 0.7, 200); expect('swipe turns gray off', BACK, pic=True)
    seed(DOUBLE_TAP_ACTION=9); home(); double(); expect('double tap turns gray on', 'gray', pic=True); double(); expect('double tap turns gray off', BACK, pic=True); seed(DOUBLE_TAP_ACTION=None)


def now_and_others():
    end = focus_for(55, GRAYSCALE_APPS=MARK); switches(now=True); switches(now=False); check('Now off in Focus', is_gray(st()), f'{st()} {left(end):.0f}s left'); go(PLAIN); end_in('Now off first, then Focus ends', end, BACK); home()
    end = focus_for(30); switches(now=True)
    while left(end) > -3: time.sleep(1)
    home(); stays('Focus over, Now still on', 'gray', 3); go(MARK); home(); stays('marked app left, Now still on', 'gray', 3); switches(now=False); expect('Now off last', BACK)


def pick_home():
    """Choose the phone's own launcher the way a person does, from Parem's Settings."""
    home(); menu(); tap('Settings', scroll=False); time.sleep(0.5); tap('Backup & Android'); time.sleep(0.5); tap('Default home app'); time.sleep(2.5)
    n = next((find(x) for x in ('Pixel Launcher', 'Quickstep', 'Launcher3') if find(x)), None); shot('home-picker', dump=True)
    if n: tap(n); time.sleep(1)
    held = sh('cmd role get-role-holders android.app.role.HOME')
    if PKG in held: check('walk: picker', None, texts()[:15]); other_home()
    sh('input keyevent KEYCODE_HOME'); time.sleep(2.5); check('chosen Home', None, sh('cmd role get-role-holders android.app.role.HOME') + ' front ' + top())


def leave():
    seed(GRAYSCALE_APPS=MARK)
    for i in (1, 2, 3):
        set_home(); home(); expect(f'round {i}: own setting at Parem', BACK); pick_home(); start(MARK); time.sleep(3)
        check(f'round {i}: marked app from the other Home', None, st() + ' ' + proc()); time.sleep(15); check(f'round {i}: 15 s later', None, st() + ' ' + proc())
        start(PLAIN); ok = watch(f'round {i}: then an unmarked app', 90, BACK)
        sh('input keyevent KEYCODE_HOME'); time.sleep(1.5); check(f'round {i}: at the other Home', None, f'{st()} {top()} {proc()} {g()}'); shot(f'round-{i}-other-home')
        if not ok: key('SLEEP'); time.sleep(5); key('WAKEUP'); sh('wm dismiss-keyguard'); time.sleep(8); check(f'round {i}: after screen off and on', None, st())


def leave_in_focus():
    set_home(); end = focus_for(75, GRAYSCALE_APPS=None); expect('gray in Focus', 'gray'); pick_home(); start(PLAIN); check('still in Focus at the other Home', None, f'{st()} {left(end):.0f}s left')
    end_in('Focus ends with another Home app', end, BACK, 120)


def leave_after_limit():
    set_home(); seed(FOCUS_MODE_ENABLED=False, GRAYSCALE_ON_FOCUS=False, GRAYSCALE_APPS=None, BAD_HABIT_APPS='lab.mark=1', GRAYSCALE_ON_LIMIT=True); home(); use(MARK); over(MARK); expect('gray past a limit', 'gray'); time.sleep(3)
    sh('am start -a android.settings.HOME_SETTINGS'); time.sleep(2.5); n = next((find(x) for x in ('Pixel Launcher', 'Quickstep', 'Launcher3') if find(x)), None)
    if n: tap(n); time.sleep(1)
    if PKG in sh('cmd role get-role-holders android.app.role.HOME'): other_home()
    sh('input keyevent KEYCODE_HOME'); time.sleep(3); start(PLAIN); watch('limit, then another Home app', 90, BACK); set_home(); home()


# ---- reboot ----
def reboot():
    adb('reboot', timeout=60); time.sleep(8); adb('wait-for-device', timeout=240); t0 = time.time()
    while time.time() - t0 < 240 and sh('getprop sys.boot_completed') != '1': time.sleep(2)
    time.sleep(4); early = st(); key('WAKEUP'); sh('wm dismiss-keyguard'); ok = front(PKG, 60)
    if not ok: key('HOME'); front(PKG, 20)
    check('rebooted', None, f'{time.time()-t0:.0f}s, first read {early}, front {top()}'); time.sleep(3)


def boot_app():
    seed(GRAYSCALE_APPS=MARK, BAD_HABIT_APPS='lab.mark=1', GRAYSCALE_ON_LIMIT=False); go(MARK)
    n = find('Open anyway')
    if n: tap(n); front(MARK)
    expect('gray before the reboot', 'gray'); reboot(); expect('reboot in a marked app', BACK, 8, pic=True); check('stored', None, g()); go(PLAIN); stays('color afterwards', BACK, 3)


def boot_limit():
    seed(GRAYSCALE_APPS=MARK, BAD_HABIT_APPS='lab.mark=1', GRAYSCALE_ON_LIMIT=True); use(MARK); over(MARK); expect('gray past the limit before the reboot', 'gray'); reboot(); expect('reboot past a limit', BACK, 8, pic=True); check('stored', None, g())


def boot_focus():
    end = focus_for(170, GRAYSCALE_ON_LIMIT=False, BAD_HABIT_APPS=None); go(PLAIN); expect('gray in Focus before the reboot', 'gray'); reboot()
    if left(end) > 12: expect('Focus goes on after the reboot', 'gray', 6); go(PLAIN); end_in('Focus ends after the reboot in another app', end, BACK, 40)
    else: check('walk: boot took too long', None, left(end))
    home(); expect('Home at the end', BACK, 6)
    end = focus_for(14); expect('gray in a short Focus', 'gray'); reboot(); check('Focus over during the reboot', None, left(end)); expect('own setting after the reboot', BACK, 8)


def boot_now():
    switches(now=True); reboot(); expect('Now survives a reboot', 'gray', 6); switches(now=False); expect('Now off after the reboot', BACK, 6)


# ---- retest: leaving Parem, timed ----
def holder(): return sh('cmd package resolve-activity --brief -a android.intent.action.MAIN -c android.intent.category.HOME').split()[-1]


def own(s): return s == BACK or (not OWN and s in ('null/null', '0/null'))


def track(secs):
    """Every change of the setting, with the seconds since the start."""
    t0 = time.time(); seen = []
    while time.time() - t0 < secs:
        s = st()
        if not seen or seen[-1][1] != s: seen.append((round(time.time() - t0, 1), s))
        time.sleep(0.15)
    return seen


def chooser():
    """Android's own page for the default Home app."""
    sh('am start -a android.settings.HOME_SETTINGS'); time.sleep(2.2)
    if 'pick' not in AT:
        n = next((find(x) for x in ('Pixel Launcher', 'Quickstep', 'Launcher3') if find(x)), None); shot('home-picker', dump=True)
        if n: AT['pick'] = n.centre
    if 'pick' in AT: sh('input tap %d %d' % AT['pick']); time.sleep(0.7)
    if PKG in holder(): shot('picker-missed'); check('walk: picker missed', None, other_home())


WAITS = (1, 4, 8, 20)


def leave_marked():
    seed(GRAYSCALE_APPS=MARK, GRAYSCALE_ON_LIMIT=False, BAD_HABIT_APPS=None)
    for i in range(1, LEG.get('rounds', 3) + 1):
        for w in WAITS:
            tag = f'marked, round {i}, {w} s'
            set_home(); home(); a = track(1.5)
            if w == 1: pick_home()
            else: chooser()
            sh(f'input keyevent KEYCODE_HOME; sleep {w}; am start -n {MARK}/lab.Main', timeout=90); b = track(15); f = top()
            if i == 1: shot(tag)
            start(PLAIN); c = track(3); sh('input keyevent KEYCODE_HOME'); time.sleep(1.2); d, t = st(), top()
            launch(); e = track(1.5)
            check(tag, own(a[-1][1]) and own(b[-1][1]) and all(own(s) for _, s in c) and own(d) and own(e[-1][1]) and not t.startswith(PKG) and f.startswith(MARK),
                  f'own {BACK} | at Parem {a} | marked app {b} | other app {c} | other Home {d} {t} | Parem again {e} {g()}')
    set_home(); home()


def leave_over():
    seed(GRAYSCALE_APPS=None, GRAYSCALE_ON_LIMIT=True, BAD_HABIT_APPS='lab.mark=1'); use(MARK)
    for i in range(1, LEG.get('rounds', 3) + 1):
        for w in WAITS:
            tag = f'limit, round {i}, {w} s'
            set_home(); home(); a = st()
            if not over(MARK): continue
            ok, _, s0 = until('gray', 5); chooser()
            sh(f'input keyevent KEYCODE_HOME; sleep {w}; am start -n {MARK}/lab.Main', timeout=90); b = track(15); f = top()
            if i == 1: shot(tag)
            start(PLAIN); c = track(3); sh('input keyevent KEYCODE_HOME'); time.sleep(1.2); d, t = st(), top()
            launch(); e = track(1.5)
            check(tag, ok and own(a) and own(b[-1][1]) and all(own(s) for _, s in c) and own(d) and own(e[-1][1]) and not t.startswith(PKG) and f.startswith(MARK),
                  f'own {BACK} | at Parem {a} | after Open anyway {s0} | app again {b} | other app {c} | other Home {d} {t} | Parem again {e} {g()}')
    set_home(); home()


def leave_without_end():
    """Focus until I end it, and Now: nothing in them ends when another Home app is chosen."""
    for name, on in (('Focus until I end it', dict(FOCUS_MODE_ENABLED=True, FOCUS_MODE_END_TIME=(-1,), GRAYSCALE_ON_FOCUS=True, FOCUS_MODE_WHITELIST=ALLOW)), ('Now', dict(GRAYSCALE_MANUAL=True))):
        set_home(); seed(GRAYSCALE_APPS=None, BAD_HABIT_APPS=None, **on); home(); expect(name + ' is gray', 'gray'); chooser(); sh('input keyevent KEYCODE_HOME'); time.sleep(2); b = track(25); start(PLAIN); c = track(25)
        check(name + ', then another Home app', None, f'other Home {b} {holder()} | another app {c} | {proc()}'); shot(name + ' other home')
        seed(FOCUS_MODE_ENABLED=False, GRAYSCALE_MANUAL=False, GRAYSCALE_ON_FOCUS=False); launch(); time.sleep(1); expect(name + ' ended in Parem', BACK)
    set_home(); home()


# ---- retest: work while nothing is gray ----
def cost():
    """CPU time in ms and voluntary switches of every thread, by thread name."""
    p = pid(); raw = sh(f'for t in /proc/{p}/task/*; do echo "$(cat $t/comm)|$(cat $t/schedstat || echo 0)|$(grep ^voluntary $t/status)|$(sed "s/.*) //" $t/stat)"; done'); r = {}
    for l in raw.split('\n'):
        x = l.split('|')
        if len(x) == 4 and x[3]:
            k = x[0]; a = r.get(k, (0, 0)); y = x[3].split(); ns = int(x[1].split()[0]); r[k] = (a[0] + (ns / 1e6 if ns else (int(y[11]) + int(y[12])) * 10), a[1] + int(x[2].split()[-1]))
    return p, r


def quiet(name, secs=60, settle=12):
    time.sleep(settle); p, a = cost(); time.sleep(secs); q, b = cost()
    d = {k: (round(b[k][0] - a.get(k, (0, 0))[0], 1), b[k][1] - a.get(k, (0, 0))[1]) for k in b}
    busy = {k: v for k, v in sorted(d.items(), key=lambda x: -x[1][0]) if v[0] > 0.3 or v[1] > 3}
    ms_ = round(sum(v[0] for v in d.values()), 1); wake = sum(v[1] for v in d.values()); watch_ = any('grayscale' in k for k in b)
    COST.setdefault(name, {})[STATE_['v']] = (ms_, wake, watch_)
    check(f"{STATE_['v']}: {name}", None, f'{ms_} ms CPU, {wake} wakeups in {secs} s, watch thread {watch_}, {"same" if p == q else "OTHER"} process, {st()} {busy}')


COST, STATE_ = {}, {}


def idle_round(v):
    STATE_['v'] = v
    seed(GRAYSCALE_APPS=None, GRAYSCALE_ON_LIMIT=False, GRAYSCALE_ON_FOCUS=False, BAD_HABIT_APPS=None, FOCUS_MODE_ENABLED=False)
    home(); quiet('nothing set, Home open'); go(PLAIN); quiet('nothing set, another app open')
    seed(GRAYSCALE_ON_LIMIT=True, GRAYSCALE_ON_FOCUS=True, BAD_HABIT_APPS='lab.mark=600'); go(PLAIN); quiet('gray after a limit and in Focus on, neither happened')
    seed(GRAYSCALE_APPS=MARK, GRAYSCALE_ON_LIMIT=False, GRAYSCALE_ON_FOCUS=False, BAD_HABIT_APPS=None); home(); quiet('an app marked, Home open')
    go(PLAIN); quiet('an app marked, another app open'); key('SLEEP'); quiet('an app marked, screen off', settle=20); key('WAKEUP'); sh('wm dismiss-keyguard'); home()
    end = focus_for(200, GRAYSCALE_APPS=None); go(PLAIN); quiet('gray in Focus, another app open'); seed(FOCUS_MODE_ENABLED=False, GRAYSCALE_ON_FOCUS=False); home()
    seed(BAD_HABIT_APPS='lab.mark=1', GRAYSCALE_ON_LIMIT=True); use(MARK); over(MARK); quiet('gray after a limit'); sh('settings put secure accessibility_display_daltonizer_enabled 0'); quiet('gray after a limit, color back from Android'); home()
    time.sleep(1); check(f'{v}: back at Home', None, f'{st()} {g()}'); own_again()


def idle():
    check('root', root()); idle_round('7.1.3'); start(PLAIN)
    check('update', None, adb('install', '-r', '-d', 'apk/new.apk', timeout=180)); time.sleep(3); home(); idle_round('new')
    for k, v in COST.items():
        a, b = v.get('7.1.3'), v.get('new')
        if a and b and 'gray' not in k: check('no more work than 7.1.3: ' + k, b[0] <= a[0] * 1.5 + 15 and b[1] <= a[1] * 1.5 + 40, f'7.1.3 {a} new {b}')


# ---- retest: color brought back in Android, then the next trigger ----
def color_back():
    """Android's own switch, on the page Parem names, or the same change by command."""
    if PAGE_[0]:
        sh('am start -a com.android.settings.ACCESSIBILITY_COLOR_SPACE_SETTINGS'); time.sleep(2.5); n = find('Use color correction'); shot('android page')
        if n: tap(n); time.sleep(0.6)
        if not is_gray(st()): return 'page'
    sh('settings put secure accessibility_display_daltonizer_enabled 0'); return 'command'


PAGE_ = [False]


def kept(name):
    """Color stays, and what is left behind is the user's own type of correction, switched off."""
    ok = stays(name, 'color', 4); s = st(); check(name + ': own type is back', s.split('/')[1] == BACK.split('/')[1], f'{s} own {BACK} {g()}'); return ok


def end_focus():
    home(); menu(); tap('Focus mode', scroll=False); time.sleep(0.5); tap('End focus', scroll=False); time.sleep(6); tap('End focus', scroll=False); time.sleep(0.8)


def back_on():
    for page in (False, True):
        PAGE_[0] = page; k = 'page' if page else 'command'
        seed(GRAYSCALE_APPS=MARK, GRAYSCALE_ON_LIMIT=False, GRAYSCALE_ON_FOCUS=False, BAD_HABIT_APPS=None, FOCUS_MODE_WHITELIST=ALLOW); own_again()
        go(MARK); expect(f'{k}: marked app', 'gray'); how = color_back(); home(); kept(f'{k}: color back in a marked app ({how})'); go(MARK); expect(f'{k}: marked app again', 'gray')
        color_back(); start(PLAIN); time.sleep(3); start(MARK); expect(f'{k}: marked app again without Home between', 'gray', 8); home(); time.sleep(1); check(f'{k}: Home', not is_gray(st()), st()); own_again()
        seed(GRAYSCALE_APPS=None, GRAYSCALE_ON_FOCUS=True); home(); menu(); tap('Focus for 25 min', scroll=False); expect(f'{k}: Focus', 'gray'); color_back(); home(); kept(f'{k}: color back in Focus'); go(PLAIN); home(); stays(f'{k}: color stays for the rest of Focus', 'color', 3)
        end_focus(); stays(f'{k}: color after that Focus', 'color', 2); menu(); tap('Focus for 25 min', scroll=False); expect(f'{k}: the next Focus', 'gray'); end_focus(); time.sleep(1); check(f'{k}: after the next Focus', not is_gray(st()), st()); own_again()
        switches(now=True); expect(f'{k}: Now', 'gray'); color_back(); home(); kept(f'{k}: color back after Now'); switches(now=True); expect(f'{k}: Now again', 'gray'); switches(now=False); time.sleep(0.5); check(f'{k}: Now off', not is_gray(st()), st()); own_again()
        seed(GRAYSCALE_ON_FOCUS=False, GRAYSCALE_ON_LIMIT=True, BAD_HABIT_APPS='lab.mark=1')
        if not page: use(MARK)
        over(MARK); expect(f'{k}: past a limit', 'gray'); color_back(); start(MARK); stays(f'{k}: color back past a limit', 'color', 8); home(); kept(f'{k}: Home after that'); over(MARK); expect(f'{k}: the next limit', 'gray'); home(); time.sleep(1.5); check(f'{k}: Home at the end', not is_gray(st()), f'{st()} {g()}'); own_again()


# ---- retest: Enter in the app list, last release against the new build, without Focus ----
def enter_rounds(v):
    seed(GRAYSCALE_APPS=None, BAD_HABIT_APPS=None, FOCUS_MODE_ENABLED=False, AUTO_LAUNCH_SINGLE_MATCH=False); w, h = size()
    for how in LEG.get('how', ['key', 'screen']):
        got = []
        for i in range(LEG.get('times', 10)):
            drawer()
            for c in 'aardvark': sh('input text ' + c); time.sleep(0.12)
            time.sleep(2); sh('input keyevent KEYCODE_ENTER' if how == 'key' else f'input tap {int(w * 0.93)} {int(h * 0.88)}'); ok = front(MARK, 4)
            if not ok: got.append(texts(pkg=PKG)[:3]); shot(f'{v} {how} {i} lost')
            else: got.append('opened')
        check(f'{v}: Enter by {how}', None, f"{got.count('opened')} of {len(got)} opened, {''.join('.' if g == 'opened' else 'X' for g in got)}, {[g for g in got if g != 'opened']}")


def enter():
    check('root', root())
    if LEG.get('one'): return enter_rounds(LEG['one'])
    enter_rounds('7.1.3'); start(PLAIN); check('update', None, adb('install', '-r', '-d', 'apk/new.apk', timeout=180)[-60:]); time.sleep(3); home(); enter_rounds('new')


PARTS = {
    'app': [base, mark_ui, per_app, by_recents, by_notification, screen, killed, override, revoke_usage, uninstall],
    'pages': [lambda: base(False), pages, looks, grant_from_app, fresh_grant, revoke_gray],
    'now': [base, now_switch, own_gray, focus_ui, focus_home, focus_dark, focus_kill],
    'mix': [base, focus_then_app, app_then_focus, limits, limit_and_app, limit_and_focus],
    'other': [base, home_in_marked, home_then_marked, home_after_limit, android_page],
    'peek': [base, peek, glass],
    'late': [base, late],
    'leave': [base, leave_marked, leave_over],
    'stay': [base, home_in_marked, home_then_marked, home_after_limit, leave_in_focus, leave_without_end],
    'back': [base, back_on],
    'enter': [lambda: root() and None, base, enter],
    'idle': [lambda: root() and None, base, idle],
    'more': [base, mark_ui, killed, by_gesture, now_and_others, focus_ui, focus_kill, schedule_end],
    'boot': [base, boot_app, boot_limit, boot_focus, boot_now],
}
main(PARTS)
