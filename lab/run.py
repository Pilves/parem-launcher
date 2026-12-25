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


def lists():
    step('list'); key('HOME')
    swipe(0.5, 0.8, 0.5, 0.3); time.sleep(1); shot('list', dump=True)
    ns = tree(); check('list shows apps', len([n for n in ns if n.pkg == PKG and n.cls == 'TextView']) > 4, texts(ns, PKG)[:14])
    type_text('12*3+4'); time.sleep(0.5); shot('sum', dump=True)
    check('sum', bool(find('= 40')), texts(pkg=PKG)[:8])
    key('BACK'); shot('sum-back-once'); key('BACK'); time.sleep(0.5); at_home('back-from-list')
    swipe(0.5, 0.8, 0.5, 0.3); time.sleep(1); key('BACK'); time.sleep(0.5); shot('list-no-keyboard')
    swipe(0.5, 0.8, 0.5, 0.3); shot('list-scrolled')


def apps():
    step('apps'); key('HOME'); swipe(0.5, 0.8, 0.5, 0.3); time.sleep(1)
    n = next((n for n in (find(t) for t in ('Clock', 'Calendar', 'Camera')) if n), None)
    tap(n or 'Clock'); time.sleep(3); t = top(); shot('app-opened')
    check('app opened by tap', t and not t.startswith(PKG + '/'), t)
    key('HOME'); time.sleep(1); at_home('home-after-app')
    swipe(0.5, 0.8, 0.5, 0.3); time.sleep(1); type_text('settin'); time.sleep(3); t = top(); shot('app-by-typing')
    check('app opened by typing', 'settings' in t.lower(), t)
    key('BACK'); time.sleep(1); shot('back-from-app'); in_front('Parem after Back from an app')
    key('HOME'); time.sleep(0.5); at_home('home-after-back')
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
    restart(); s = top(); time.sleep(1); shot('after-reboot-untouched', dump=True)
    check('in front after the reboot, before Home', None, s)
    key('HOME'); time.sleep(1.5); in_front('Parem after the reboot'); at_home('home-after-reboot')
    swipe(0.5, 0.8, 0.5, 0.3); time.sleep(1); shot('list-after-reboot')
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


main({'basic': [setup, lists, apps, settings, rotate, reboot, timing]})
