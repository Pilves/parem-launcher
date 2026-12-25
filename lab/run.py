from lab import *

ICON = f'am start -f 0x10200000 -a android.intent.action.MAIN -c android.intent.category.LAUNCHER -n {PKG}/{ACTIVITY}'


def icon():
    r = sh(ICON); time.sleep(1.5); return r


def where(nodes=None):
    n = tree() if nodes is None else nodes
    t = [x.split('\n')[0] for x in texts(n)]
    pk = {x.pkg for x in n}
    if 'Set as home screen' in t: return 'page1'
    if 'Set up Calm' in t: return 'calm'
    if 'Calm phone (optional)' in t: return 'configure'
    if 'Add shortcut' in t: return 'home'
    if PKG in pk: return 'parem: ' + ' / '.join(t)[:160]
    return top() + ' ' + ' / '.join(t)[:200]


def see(name, want=None, dump=False):
    nodes = tree(); w = where(nodes)
    stem = shot(name)
    if dump:
        (OUT / (stem + '.txt')).write_text('\n'.join(
            f"{n.pkg} {n.cls} {n['bounds']} click={n['clickable']} chk={n['checked']} en={n['enabled']} text={n.text!r} desc={n.desc!r}" for n in nodes))
    check(name, None if want is None else w.startswith(want), w)
    return nodes


def rotate(n):
    sh(f'settings put system accelerometer_rotation 0; settings put system user_rotation {n}'); time.sleep(2.5)


def pid():
    return sh(f'pidof {PKG}')


def kill():
    """End the process the way low memory does. The app must be in the back."""
    old = pid(); sh(f'am kill {PKG}'); time.sleep(1.5)
    if pid() and pid() == old:
        sh(f'run-as {PKG} kill -9 {old}'); time.sleep(1)
    check('process ended', None, f'{old} -> {pid()}')


def away():
    """Leave for another app, also when Parem is Home itself."""
    sh('am start -a android.settings.DEVICE_INFO_SETTINGS'); time.sleep(2)


def other_home():
    """The phone's own launcher is Home, as on a phone that just got Parem."""
    sh('cmd package set-home-activity com.google.android.apps.nexuslauncher/.NexusLauncherActivity'); time.sleep(1)


def fresh():
    adb('uninstall', PKG); install(); other_home(); icon()


def first(nodes=None):
    """The first line on the page, to compare the scroll position."""
    n = [x for x in (tree() if nodes is None else nodes) if x.pkg == PKG and x.text]
    return f"{n[0].text[:60]!r} {n[0]['bounds']}" if n else ''


def dialog():
    return 'RequestRole' in top()


def cancel():
    """Leave whatever Android page is open, with Cancel or Back."""
    for i in range(4):
        if PKG in top() and not dialog(): return i
        c = find('Cancel')
        if c and dialog(): tap(c)
        else: key('BACK')
        time.sleep(1.2)
    return 'stuck'


def choose():
    """Pick Parem in the role dialog or in Android's own list."""
    p = find('Parem Launcher')
    if not p: check('Parem in the list', False, texts()); return
    tap(p); time.sleep(1); see('Parem picked', dump=True)
    ok = (find('Set as default') if dialog() else None) or find('OK')
    if ok: tap(ok)
    time.sleep(2); check('holder', None, role().split(chr(10))[0])


def role():
    return sh('cmd role get-role-holders android.app.role.HOME') or sh('dumpsys role | grep -A3 role.HOME')


# --- refusing -------------------------------------------------------------
def refuse_setup():
    check('android', None, sh('getprop ro.build.version.release'))
    install(); other_home(); icon(); see('first page', 'page1', True)
    tap('Set as home screen'); time.sleep(2); see('ask 1')
    key('BACK'); time.sleep(1.5); w = where(); see('ask 1 back once', 'page1')
    if w != 'page1': key('BACK'); time.sleep(1.5); see('ask 1 back twice'); cancel()
    for i in (2, 3):
        tap('Set as home screen'); time.sleep(2); see(f'ask {i}'); cancel(); see(f'after ask {i}', 'page1')
    tap('Not now'); time.sleep(1); see('after not now', 'calm')
    tap('Done'); time.sleep(1); see('after done', 'home')


def refuse_home():
    for i in range(1, 6):
        tap('Make Parem your home screen', scroll=False); time.sleep(2)
        n = see(f'home prompt {i}', dump=True)
        box = next((x for x in n if 'ask again' in x.text), None)
        if box and i > 1:
            tap(box); see(f'dont ask ticked {i}', dump=True)
            tap('Set as default', scroll=False); time.sleep(2); see(f'dont ask confirmed {i}')
        cancel(); time.sleep(.5); see(f'home after prompt {i}', 'home')


def refuse_settings():
    home_menu(); tap('Settings'); tap('Backup & Android'); time.sleep(.6); see('backup page', dump=True)
    tap('Set as default home'); time.sleep(2); see('set as default home', dump=True); cancel(); see('backup after cancel')
    tap('Set as default home'); time.sleep(2); see('set as default home 2'); choose(); see('after picking')
    for i in range(4):
        if PKG in top() and not dialog(): break
        key('BACK'); time.sleep(1.2)
    see('back in Parem', dump=True)
    n = next((x for x in tree() if x.clickable and 'efault home' in x.text), None)
    if n: tap(n); time.sleep(2); see('default home row once set', dump=True); cancel()
    key('HOME'); time.sleep(1.5); see('home key', 'home')
    check('Parem in front', PKG in top(), top())
    check('no more prompt', not find('Make Parem your home screen'))


# --- leaving and coming back on every page, without the role ---------------
def end_process():
    away(); kill(); icon()


def poke(page):
    see(f'{page} start', page)
    key('HOME'); time.sleep(1); see(f'{page} home key'); icon(); see(f'{page} after home key', page)
    end_process(); see(f'{page} after process end', page)
    end_process(); see(f'{page} after second process end', page)


def pages_one():
    install(); other_home(); icon(); poke('page1')
    tap('Set as home screen'); time.sleep(2); see('dialog'); key('HOME'); time.sleep(1); see('dialog home key'); icon(); see('dialog reopened')
    end_process(); see('dialog after process end'); cancel(); see('dialog gone', 'page1')
    tap('Set as home screen'); time.sleep(2); see('asked after process end'); cancel(); see('asked and left', 'page1')
    key('BACK'); time.sleep(1); see('back on page 1')


def pages_two():
    if where() != 'calm': tap('Not now')
    poke('calm')
    tap('Feature guide (optional)'); time.sleep(.8); see('guide open', 'calm')
    for _ in range(3): swipe(.5, .8, .5, .25)
    n = see('guide middle'); check('position', None, first(n))
    key('HOME'); time.sleep(1); icon(); n = see('guide after home key'); check('position after home key', None, first(n))
    end_process(); n = see('guide after process end'); check('position after process end', None, first(n))


def pages_three():
    for _ in range(12):
        if find('Set up Calm'): break
        swipe(.5, .25, .5, .8, 120)
    tap('Set up Calm'); time.sleep(.6); poke('configure')
    key('BACK'); time.sleep(.8); see('configure back', 'calm')
    key('BACK'); time.sleep(.8); see('calm back')
    key('BACK'); time.sleep(.8); see('home back', 'home')
    end_process(); see('finished after process end', 'home')


def just_once():
    """Android asks which Home to use when no app holds the role."""
    fresh(); sh('cmd role remove-role-holder android.app.role.HOME com.google.android.apps.nexuslauncher'); time.sleep(1)
    key('HOME'); time.sleep(2); see('home chooser', dump=True)
    p = find('Parem Launcher')
    if not p: return
    tap(p); time.sleep(1); see('chooser Parem tapped')
    if find('Just once'): tap('Just once'); time.sleep(1.5)
    see('used just once', dump=True); check('holder', None, role().split(chr(10))[0])


# --- rotation, only possible on tablets -----------------------------------
def turn(name, want=None):
    for r in (1, 0):
        rotate(r); n = see(f'{name} rotated {r}', want); check(f'{name} position {r}', None, first(n))


def rotation():
    install(); other_home(); check('density', None, sh('wm size; wm density')); icon(); see('page1', 'page1'); turn('page1', 'page1')
    tap('Set as home screen'); time.sleep(2); see('dialog'); turn('dialog'); cancel(); see('dialog left', 'page1')
    tap('Not now'); time.sleep(.6); see('calm', 'calm'); turn('calm', 'calm')
    tap('Feature guide (optional)'); time.sleep(.6); see('guide'); turn('guide', 'calm')
    for _ in range(2): swipe(.5, .8, .5, .3, 500)
    n = see('guide scrolled'); check('scrolled position', None, first(n)); turn('guide scrolled')
    for _ in range(12):
        if find('Set up Calm'): break
        swipe(.5, .25, .5, .8, 120)
    tap('Set up Calm'); time.sleep(.6); see('configure', 'configure'); turn('configure', 'configure')
    for row in ('Screen time', 'Quiet notifications', 'Grayscale'):
        tap(row); time.sleep(1); see(f'{row} open'); turn(row)
        if where() != 'configure': key('BACK'); time.sleep(.8)
        see(f'{row} closed', 'configure')
    away(); rotate(1); kill(); icon(); see('configure process end rotated', 'configure'); rotate(0)
    tap('Done'); time.sleep(1); see('home', 'home'); turn('home', 'home')


# --- the optional steps -----------------------------------------------------
def return_to_parem():
    for i in range(6):
        if PKG in top(): return i
        key('BACK'); time.sleep(1)
    return 'stuck'


def steps_quiet():
    install(); other_home(); icon(); tap('Not now'); tap('Set up Calm'); time.sleep(.6)
    tap('Quiet notifications'); time.sleep(.8); tap('Continue'); time.sleep(.8); see('disclosure', dump=True)
    for i in range(3): swipe(.5, .8, .5, .3, 500)
    see('disclosure end', dump=True)
    tap('Not now', scroll=False); time.sleep(.8); see('disclosure refused', 'configure')
    tap('Quiet notifications'); time.sleep(.8); tap('Continue'); time.sleep(.8)
    for i in range(3): swipe(.5, .8, .5, .3, 500)
    b = find('Agree and open settings') or find('Continue') or find('Open settings')
    if not b: check('button at the end', False, texts()); return
    tap(b); time.sleep(2); see('android notification access', dump=True)
    away(); kill(); icon(); see('process ended while asking', dump=True)
    if where() != 'configure': key('BACK'); time.sleep(.8)
    see('steps', 'configure', True)


def steps_access():
    tap('Quiet notifications'); time.sleep(1); see('quiet row again', dump=True)
    b = find('Open settings') or find('Continue')
    if b: tap(b); time.sleep(2); see('after button', dump=True)
    if PKG in top():
        for i in range(3): swipe(.5, .8, .5, .3, 500)
        b = find('Agree and open settings') or find('Continue') or find('Open settings')
        if b: tap(b); time.sleep(2); see('after second button', dump=True)
    if PKG not in top():
        p = find('Parem Launcher')
        if p and not any(x.cls == 'Switch' for x in tree()): tap(p); time.sleep(1.5)
        n = see('access page', dump=True)
        sw = next((x for x in n if x.cls == 'Switch' and not x.checked), None)
        if sw: tap(sw); time.sleep(1.5); see('access confirm', dump=True)
        a = find('Allow')
        if a: tap(a); time.sleep(1.5); see('access given')
    check('listeners', None, sh('settings get secure enabled_notification_listeners'))
    check('backs', None, return_to_parem()); time.sleep(.5); see('back after access', dump=True)
    if where() != 'configure': key('BACK'); time.sleep(.8)
    see('steps with quiet', 'configure', True)
    tap('Quiet notifications'); time.sleep(1); see('quiet once on', dump=True); key('BACK'); time.sleep(.8)
    if where() != 'configure': key('BACK'); time.sleep(.8)
    see('steps later', 'configure')


def steps_gray():
    tap('Grayscale'); time.sleep(.8); tap('Check again', scroll=False); time.sleep(.8); see('check again', dump=True)
    if where() == 'configure': tap('Grayscale'); time.sleep(.8)
    tap('With a computer', scroll=False); time.sleep(1); see('with a computer', dump=True)
    for _ in range(3):
        if where() == 'configure': break
        key('BACK'); time.sleep(.8)
    see('steps after gray', 'configure')
    sh(f'pm grant {PKG} android.permission.WRITE_SECURE_SETTINGS')
    tap('Grayscale'); time.sleep(1); see('gray granted', dump=True)
    for _ in range(3):
        if where() == 'configure': break
        key('BACK'); time.sleep(.8)
    see('steps gray granted', 'configure', True)
    tap('Done'); time.sleep(1); see('steps done', 'home')


# --- accepting ---------------------------------------------------------------
def accept():
    install(); other_home(); time.sleep(8); icon(); see('start', 'page1'); time.sleep(3); tap('Set as home screen'); time.sleep(3); see('ask', dump=True)
    choose(); see('accepted', 'calm', True)
    tap('Feature guide (optional)'); time.sleep(.6); see('guide open')
    for _ in range(2): swipe(.5, .8, .5, .3, 500)
    n = see('guide scrolled'); check('position', None, first(n))
    key('HOME'); time.sleep(1.5); n = see('home key during setup', dump=True); check('position after home', None, first(n))
    check('activities', None, sh(f'dumpsys activity activities | grep -E "Hist|ActivityRecord" | grep {PKG} | sort -u | head -8'))
    for _ in range(6):
        if find('Set up Calm'): break
        swipe(.5, .25, .5, .8, 120)
    if where() == 'calm': tap('Set up Calm'); time.sleep(.6); see('configure on home')
    key('HOME'); time.sleep(1); see('configure home key', 'configure')
    away(); key('HOME'); time.sleep(1.5); see('configure from another app', 'configure')
    away(); kill(); key('HOME'); time.sleep(2); see('configure after process end', 'configure')
    icon(); see('app icon during setup')
    key('HOME'); time.sleep(1.5); see('home key again')
    if find('Done'): tap('Done'); time.sleep(1)
    see('finished', 'home', True)
    icon(); see('app icon after finishing', 'home', True)
    check('activities', None, sh(f'dumpsys activity activities | grep -E "Hist|ActivityRecord" | grep {PKG} | sort -u | head -8'))
    if where() != 'home': key('BACK'); time.sleep(1); see('icon back')
    key('HOME'); time.sleep(1); see('home at the end', 'home')


def two_copies():
    """The app icon and Home each hold a copy of setup. No process end."""
    adb('uninstall', PKG); install(); other_home(); icon(); tap('Set as home screen'); time.sleep(2); choose(); see('icon copy', 'calm')
    key('HOME'); time.sleep(1.5); see('home copy'); tap('Done'); time.sleep(1); see('home finished', 'home')
    icon(); see('icon copy after finishing', 'home'); key('HOME'); time.sleep(1.5); see('home after icon', 'home')


def pick_outside():
    """Setup open, then Parem chosen in Android's settings instead."""
    fresh(); see('fresh', 'page1')
    sh('am start -a android.settings.HOME_SETTINGS'); time.sleep(2); see('android home settings', dump=True); choose()
    icon(); see('icon after choosing outside', 'calm')
    key('HOME'); time.sleep(1.5); see('home after choosing outside', 'calm')
    key('BACK'); time.sleep(1.5); see('back after choosing outside', dump=True)
    icon(); see('icon after that back')


# --- a refused request, warm and cold ----------------------------------------
PC = 'com.google.android.permissioncontroller'


def refused():
    check('android', None, sh('getprop ro.build.version.release'))
    install(); other_home(); icon(); time.sleep(2); tap('Not now'); tap('Done'); time.sleep(1)
    for i in range(4):
        tap('Make Parem your home screen', scroll=False); time.sleep(3)
        box = next((x for x in tree() if 'ask again' in x.text), None)
        if not box: cancel(); continue
        tap(box); tap('Set as default', scroll=False); time.sleep(2); see('refused for good', 'home'); break


def ask_again(name, target):
    adb('logcat', '-b', 'events', '-c')
    before = sh('date +%s.%N'); tap(target, scroll=False); time.sleep(3)
    w = where(); shot(name)
    check(name, not w.startswith(('home', 'parem')), w[:120]); cancel()
    lines = sh(f"logcat -d -b main,system -T {before[:14]} | grep -E 'START u0.*(REQUEST_ROLE|HOME_SETTINGS)|denied always'")
    check(name + ' log', None, ' ## '.join(l[6:18] + ' ' + ('request' if 'REQUEST_ROLE' in l else 'refused' if 'denied' in l else 'settings') for l in lines.split(chr(10)) if l))


def refused_again():
    for i in range(3):
        ask_again(f'soon after {i}', 'Make Parem your home screen')
    for i in range(3):
        time.sleep(25); ask_again(f'after a pause {i}', 'Make Parem your home screen')
    for i in range(3):
        sh('am kill ' + PC); sh('am force-stop ' + PC); time.sleep(4); ask_again(f'permission app not running {i}', 'Make Parem your home screen')
    home_menu(); tap('Settings'); tap('Backup & Android'); time.sleep(.6)
    for i in range(2):
        sh('am force-stop ' + PC); time.sleep(4); ask_again(f'settings row, not running {i}', 'Set as default home')
        ask_again(f'settings row, second tap {i}', 'Set as default home')


main({'steps': [steps_quiet, steps_access, steps_gray], 'accept': [accept, two_copies, pick_outside],
      'rotate': [rotation], 'refused': [refused, refused_again]})
