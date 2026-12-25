import os
os.environ['LAB_PKG'] = 'com.parem.launcher'
import lab
from lab import *

FULL = build('full.apk')
started = time.time()


def step(name):
    log(f'-- {time.time() - started:5.0f}s {name}')


def in_front(name):
    t = top(); return check(name, t.startswith(PKG + '/'), t)


def at_home(name):
    ns = tree(); s = shot(name)
    ok = any(n.pkg == PKG for n in ns) and bool(find('Add shortcut', ns) or find('Swipe up for apps', ns)) \
        and not find('Search apps…', ns)
    return check(name + ': on Home', ok, f'{s} {top()} {texts(ns)[:12]}')


def choose_home():
    """Through Android's own question, as a person would."""
    tap('Set as home screen'); time.sleep(1.5)
    ns = tree(); shot('role-dialog', dump=True)
    row = next((n for n in ns if n.pkg != PKG and 'Parem' in n.text and 'default' not in n.text.lower()), None)
    if row:
        tap(row)
        ok = next((n for n in tree() if n.pkg != PKG and n.text.lower() in ('set as default', 'ok', 'always')), None)
        shot('role-chosen')
        if ok: tap(ok)
    time.sleep(1.5)
    check('role asked by Android', bool(row), texts(ns)[:10])
    s = sh('cmd role get-role-holders android.app.role.HOME' if int(sh('getprop ro.build.version.sdk')) > 30 else
           'cmd package resolve-activity --brief -a android.intent.action.MAIN -c android.intent.category.HOME')
    check('Parem is the default home app', PKG in s, s[-200:])


def setup():
    check('android', None, sh('getprop ro.build.version.release') + ' / ' + sh('getprop ro.product.cpu.abilist')
          + ' / ' + sh('wm size') + ' / ' + sh('wm density') + ' / nav ' + sh('settings get secure navigation_mode'))
    install(FULL); r = launch()
    check('cold start', None, r.replace('\n', ' ')[-160:]); shot('setup', dump=True)
    choose_home(); shot('after-role', dump=True)
    if find('Set as home screen'):
        check('setup moved on after the choice', False); set_home(); launch()
    tap('Done'); at_home('home-first'); shot('home-first', dump=True)
    abi = sh(f'dumpsys package {PKG} | grep -iE "primaryCpuAbi|nativeLibrary|versionName|versionCode"')
    pid = sh(f'pidof {PKG}')
    exe = ''
    if root():
        exe = sh(f'readlink /proc/{pid}/exe') + ' ' + sh(f'grep -m3 -E "base.apk|libparem|\\.so" /proc/{pid}/maps | grep {PKG}')
    check('library', None, f'{abi} | pid {pid} {exe}')


def keyboard_shown():
    return 'mInputShown=true' in sh('dumpsys input_method | grep mInputShown')


def keyboard_opens(name):
    begin = time.time()
    while time.time() - begin < 12:
        if keyboard_shown(): return check(name + ': keyboard opens', True, f'{time.time() - begin:.1f}s')
        time.sleep(0.4)
    shot(name + '-no-keyboard')
    return check(name + ': keyboard opens', False, 'not in 12 s')


def lists():
    step('list'); key('HOME')
    swipe(0.5, 0.8, 0.5, 0.3); keyboard_opens('first-list'); time.sleep(1); shot('list', dump=True)
    ns = tree(); check('list shows apps', len([n for n in ns if n.pkg == PKG and n.cls == 'TextView']) > 4, texts(ns, PKG)[:14])
    type_text('12*3+4'); time.sleep(0.5); shot('sum', dump=True)
    check('sum', bool(find('= 40')), texts(pkg=PKG)[:8])
    key('BACK'); shot('sum-back-once'); key('BACK'); time.sleep(0.5); at_home('back-from-list')
    swipe(0.5, 0.8, 0.5, 0.3); time.sleep(1); key('BACK'); time.sleep(0.5); shot('list-no-keyboard')
    swipe(0.5, 0.8, 0.5, 0.3); shot('list-scrolled')


def apps():
    step('apps'); key('HOME'); swipe(0.5, 0.8, 0.5, 0.3); time.sleep(1)
    ns = tree(); n = next((n for n in ns if n.pkg == PKG and n.text.split(' ')[0] == 'Clock'), None)
    if not n: raise AssertionError('no Clock: ' + ', '.join(texts(ns)))
    tap(n); time.sleep(3); t = top(); shot('app-opened')
    check('app opened by tap', t and not t.startswith(PKG + '/'), t)
    key('HOME'); time.sleep(1); at_home('home-after-app')
    swipe(0.5, 0.8, 0.5, 0.3); time.sleep(1); type_text('settin'); time.sleep(3); t = top(); shot('app-by-typing')
    check('app opened by typing', 'settings' in t.lower(), t)
    key('BACK'); time.sleep(1); shot('back-from-app'); in_front('Parem after Back from an app')
    key('HOME'); time.sleep(0.5); at_home('home-after-back')
    if sh('settings get secure navigation_mode') == '2':
        sh('am start -W -a android.settings.SETTINGS'); time.sleep(1.5)
        w, h = size(); sh(f'input swipe {w // 2} {h - 4} {w // 2} {h // 2} 120'); time.sleep(0.5); shot('home-gesture-early')
        time.sleep(2); at_home('home-by-gesture')
    key('APP_SWITCH'); time.sleep(2); shot('recents'); key('HOME'); time.sleep(1); at_home('home-after-recents')


SECTIONS = ['Home screen', 'Appearance', 'Gestures', 'App list & search', 'Calm', 'Backup & Android', 'About Parem Launcher']


def settings():
    step('settings'); key('HOME'); home_menu(); shot('home-menu', dump=True)
    tap('Settings'); time.sleep(0.5); shot('settings', dump=True)
    for s in SECTIONS:
        tap(s); time.sleep(0.5); shot('settings-' + s, dump=True)
        key('BACK'); time.sleep(0.4)
        if not find('About Parem Launcher'):
            check('Back from ' + s, False, texts(pkg=PKG)[:8]); key('HOME'); home_menu(); tap('Settings')
    key('HOME'); time.sleep(0.5); at_home('home-after-settings')


def rotate():
    step('rotate'); sh('settings put system accelerometer_rotation 0')
    sh('settings put system user_rotation 1'); time.sleep(2); shot('home-rotated', dump=True)
    check('screen after rotating', None, sh('dumpsys input | grep -m1 -i orientation'))
    swipe(0.5, 0.8, 0.5, 0.2); time.sleep(1); shot('list-rotated'); key('HOME')
    sh('am start -W -a android.settings.SETTINGS'); time.sleep(2); shot('app-landscape')
    key('HOME'); time.sleep(0.4); shot('home-from-landscape-early'); time.sleep(1.5); at_home('home-from-landscape')
    sh('settings put system user_rotation 0'); time.sleep(2); at_home('home-upright')


def reboot():
    step('reboot'); found = incidents(); os.replace(OUT / 'logcat.txt', OUT / 'logcat-before-reboot.txt')
    check('no crash or ANR before the reboot', not found, '\n---\n'.join(found))
    restart(); s = top(); shot('after-reboot-untouched')
    time.sleep(15); shot('after-reboot-untouched-later', dump=True)
    check('in front after the reboot, before Home', None, s)
    key('HOME'); time.sleep(1.5); in_front('Parem after the reboot'); at_home('home-after-reboot')
    swipe(0.5, 0.8, 0.5, 0.3); keyboard_opens('list-after-reboot'); time.sleep(1); shot('list-after-reboot')
    check('list after the reboot', bool(find('Search apps…')), texts(pkg=PKG)[:10])


def restart():
    adb('reboot', timeout=60); time.sleep(8); begin = time.time()
    while time.time() - begin < 240:
        try:
            subprocess.run(['adb', 'wait-for-device'], timeout=60)
            if sh('getprop sys.boot_completed', timeout=20) == '1' and 'Service' not in sh('service check window | grep "not found"', timeout=20): break
        except subprocess.TimeoutExpired: pass
        time.sleep(2)
    time.sleep(8); sh('input keyevent KEYCODE_WAKEUP'); sh('wm dismiss-keyguard'); time.sleep(2)
    adb('logcat', '-G', '16M'); step('booted')


def timing(): check('seconds', None, int(time.time() - started))


AR = dict(not_now='ليس الآن', appearance='المظهر', theme='النمط', light='مضيء', dark='مظلم', system='نظام', home='الشاشة الرئيسية')


def language():
    check('root', root()); sh('setprop persist.sys.locale ar-EG'); restart()
    check('language', None, sh('getprop persist.sys.locale') + ' ' + sh('settings get system system_locales'))
    boot_ready()


def setup_arabic():
    install(FULL); launch(); shot('ar-setup', dump=True)
    tap(AR['not_now'], scroll=False); shot('ar-calm', dump=True); tap('Set up Calm'); shot('ar-calm-steps'); key('BACK')
    tap('Feature guide (optional)'); shot('ar-guide'); tap('Done'); time.sleep(1); shot('ar-home-first', dump=True)
    set_home(); key('HOME'); time.sleep(1.5); shot('ar-home', dump=True)


def pages(name):
    key('HOME'); time.sleep(0.8); shot(name + '-home')
    swipe(0.5, 0.8, 0.5, 0.3); keyboard_opens(name + '-list'); time.sleep(1); shot(name + '-list', dump=True)
    type_text('12*3+4'); shot(name + '-sum'); check(name + ' sum', None, texts(pkg=PKG)[:6]); key('HOME')
    home_menu(); shot(name + '-menu'); tap('Settings'); time.sleep(0.5); shot(name + '-settings', dump=True)


def arabic():
    step('arabic pages'); pages('ar-dark')
    for s in (AR['home'], AR['appearance'], 'App list & search', 'Calm'):
        tap(s); time.sleep(0.5); shot('ar-section-' + {AR['home']: 'home', AR['appearance']: 'appearance'}.get(s, s), dump=True)
        key('BACK'); time.sleep(0.4)
    key('HOME'); hold('Add shortcut') if find('Add shortcut') else None
    shot('ar-add-shortcut'); key('HOME')


def theme(path):
    key('HOME'); home_menu(); tap('Settings'); tap(AR['appearance']); tap(AR['theme']); time.sleep(0.4); shot('theme-sheet')
    for p in path: tap(p, scroll=False); time.sleep(0.6)
    shot('after-theme-' + str(len(path)))


def light():
    step('light'); theme([AR['light']]); pages('light')
    tap('Calm'); time.sleep(0.5); shot('light-calm'); key('HOME')


def follow_system():
    step('system'); theme(['Automatic', AR['system']]); shot('system-day')
    sh('cmd uimode night yes'); time.sleep(2); shot('system-night-live'); pages('night')
    sh('cmd uimode night no'); time.sleep(2); shot('system-day-live'); key('HOME'); time.sleep(1); shot('system-day-home')
    sh('cmd uimode night yes'); time.sleep(2); shot('system-night-home')
    swipe(0.5, 0.8, 0.5, 0.3); time.sleep(2); shot('system-night-list'); sh('cmd uimode night no')
    time.sleep(2); shot('system-day-list')


def calm_launcher():
    """The image's own launcher can hang while the emulator starts."""
    for _ in range(4):
        n = find("Close app") or find('Wait')
        if not n: return
        tap(n); time.sleep(2)


def night_state():
    return ' | '.join([sh('cmd uimode night'), sh("am get-config | grep -o -m1 -E '(not)?night'"), sh("dumpsys uimode | grep -m2 -i -E 'nightmode'")])


def set_language(tag):
    check('root', root()); sh('setprop persist.sys.locale ' + tag); restart(); boot_ready()


def start_plain():
    calm_launcher(); install(FULL); launch(); shot('start'); tap(LEG.get('skip', 'Not now'), scroll=False); tap('Done')
    set_home(); key('HOME'); time.sleep(1); shot('home', dump=True)


def look(name):
    key('HOME'); time.sleep(1); shot(name + '-home'); home_menu(); shot(name + '-menu', dump=True); key('BACK')
    swipe(0.5, 0.8, 0.5, 0.3); time.sleep(2.5); shot(name + '-list'); key('HOME')
    sh('am start -W -a android.settings.SETTINGS'); time.sleep(2); shot(name + '-android-settings'); key('HOME'); time.sleep(1)


def dark_switch():
    """Android's own switch, as a person would use it."""
    sh('am start -W -a android.settings.DISPLAY_SETTINGS'); time.sleep(2)
    n = find('Dark theme') or find('Dark theme', exact=False); shot('display-settings', dump=True)
    tap(n or 'Dark theme'); time.sleep(3); shot('display-settings-after'); key('HOME'); time.sleep(2)


def system_theme():
    key('HOME'); home_menu(); tap('Settings'); tap('Appearance'); tap('Theme mode'); tap('Automatic'); tap('System'); time.sleep(1); shot('theme-system')
    check('before', None, night_state()); look('day')
    dark_switch(); check('after the switch', None, night_state()); look('night')
    home_menu(); tap('Settings'); time.sleep(1); shot('night-settings'); key('HOME')
    dark_switch(); check('after switching back', None, night_state()); look('day-again')
    check('command', None, sh('cmd uimode night yes')); time.sleep(3); check('after the command', None, night_state()); look('command')


def light_theme():
    key('HOME'); home_menu(); tap('Settings'); tap('Appearance'); tap('Theme mode'); tap('Light', scroll=False); time.sleep(1); look('light')
    key('HOME'); home_menu(); tap('Settings'); tap('Appearance'); shot('light-appearance'); tap('Font'); time.sleep(0.5); shot('light-sheet', dump=True); key('HOME')


def hebrew(): set_language('iw-IL')
def arabic_phone(): set_language('ar-EG')


def sums():
    for i, text in enumerate(['12*3+4', '2^10', '100 - 30', '100-30', '(2+3)*4', '10/4']):
        key('HOME'); swipe(0.5, 0.8, 0.5, 0.3); time.sleep(1.5); type_text(text); time.sleep(0.6); s = shot('sum-' + str(i), dump=True)
        check('sum ' + text, None, f'{s} {texts(pkg=PKG)[:5]}')
    key('HOME')


def arabic_keys():
    """Gboard on a 1080x2400 screen with gesture navigation."""
    if LEG['part'] != 'arabic': return
    key('HOME'); swipe(0.5, 0.8, 0.5, 0.3); keyboard_opens('keys'); time.sleep(1)
    tap((85, 2180)); shot('keys-symbols')
    for x in (54, 162): tap((x, 1715))
    tap((702, 1870)); tap((270, 1715)); shot('keys-sum', dump=True); check('sum with Arabic digits', None, texts(pkg=PKG)[:6])


def basic_setup():
    calm_launcher(); setup()


main({'basic': [basic_setup, lists, apps, settings, rotate, reboot, timing],
      'theme': [start_plain, system_theme, light_theme, timing],
      'hebrew': [hebrew, start_plain, sums, timing],
      'arabic': [arabic_phone, start_plain, arabic_keys, sums, timing]})
