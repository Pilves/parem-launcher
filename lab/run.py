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


def fresh():
    adb('uninstall', PKG); install(); sh('cmd role clear-role-holders android.app.role.HOME 2>&1 | head -1'); icon()


def role():
    return sh('cmd role get-role-holders android.app.role.HOME') or sh('dumpsys role | grep -A3 role.HOME')


# --- refusing -------------------------------------------------------------
def refuse_setup():
    check('android', None, sh('getprop ro.build.version.release') + ' holder: ' + role())
    install(); icon(); see('first page', 'page1', True)
    tap('Set as home screen'); time.sleep(1.5); see('ask 1', dump=True)
    key('BACK'); time.sleep(1); see('after ask 1 cancelled with back', 'page1')
    tap('Set as home screen'); time.sleep(1.5); see('ask 2', dump=True)
    key('BACK'); time.sleep(1); see('after ask 2 back', 'page1')
    tap('Set as home screen'); time.sleep(1.5); see('ask 3', dump=True)
    key('BACK'); time.sleep(1); see('after ask 3 back', 'page1')
    tap('Not now'); time.sleep(1); see('after not now', 'calm', True)
    tap('Done'); time.sleep(1); see('after done', 'home', True)


def refuse_home():
    for i in range(1, 5):
        tap('Make Parem your home screen', scroll=False); time.sleep(1.5)
        n = see(f'home prompt {i}', dump=True)
        box = find("Don't ask again", n) or find('Don’t ask again', n)
        if box: tap(box); see(f'home prompt {i} dont ask ticked')
        c = find('Cancel', n)
        if c: tap(c)
        else: key('BACK')
        time.sleep(1.2); see(f'home after prompt {i}', 'home')


def refuse_settings():
    home_menu(); tap('Settings'); tap('Backup & Android'); time.sleep(.6); see('backup page', dump=True)
    tap('Set as default home'); time.sleep(1.5); n = see('set as default home', dump=True)
    pick = find('Parem', n) or find('Parem', n, exact=False)
    if not pick:
        key('BACK'); see('no Parem in list'); return
    tap(pick); time.sleep(1.5); n = see('picked Parem', dump=True)
    ok = find('OK', n) or find('Set as default', n)
    if ok: tap(ok)
    check('role holder', None, role())
    key('BACK'); time.sleep(1); see('back in Parem', dump=True)
    for i in range(3):
        if where().startswith('parem'): break
        key('BACK'); time.sleep(1); see(f'further back {i}')
    key('BACK'); see('one more back'); key('HOME'); time.sleep(1.5); see('home key', 'home', True)
    check('Parem in front', PKG in top(), top())
    check('no more prompt', not find('Make Parem your home screen'))


# --- leaving and coming back on every page, without the role ---------------
def poke(page):
    see(f'{page} start', page)
    key('HOME'); time.sleep(1); see(f'{page} home key'); icon(); see(f'{page} after home key', page)
    rotate(1); see(f'{page} landscape', page); rotate(0); see(f'{page} portrait again', page)
    key('HOME'); time.sleep(1); kill(); icon(); see(f'{page} after process end', page)
    away(); rotate(1); kill(); icon(); see(f'{page} landscape after process end', page); rotate(0); see(f'{page} portrait after that', page)


def pages_one():
    install(); icon(); poke('page1')
    tap('Set as home screen'); time.sleep(1.5); see('dialog'); rotate(1); see('dialog landscape'); rotate(0)
    see('dialog portrait'); key('HOME'); time.sleep(1); see('dialog home key'); icon(); see('dialog reopened')
    kill() if PKG not in top() else None
    for _ in range(3):
        if where() == 'page1': break
        key('BACK'); time.sleep(1)
    see('dialog gone', 'page1')
    tap('Set as home screen'); time.sleep(1.5); see('asked again'); key('HOME'); time.sleep(1); kill(); icon(); see('killed while asking')
    for _ in range(3):
        if where() == 'page1': break
        key('BACK'); time.sleep(1)
    tap('Set as home screen'); time.sleep(1.5); see('asked after process end')
    for _ in range(3):
        if where() == 'page1': break
        key('BACK'); time.sleep(1)
    key('BACK'); time.sleep(1); see('back on page 1')


def pages_two():
    if where() != 'calm': tap('Not now')
    poke('calm')
    tap('Feature guide (optional)'); time.sleep(.8); see('guide open', 'calm')
    for _ in range(3): swipe(.5, .8, .5, .25)
    see('guide middle'); rotate(1); see('guide middle landscape'); rotate(0); see('guide middle portrait')
    for _ in range(3): swipe(.5, .8, .5, .25)
    see('guide middle 2'); key('HOME'); time.sleep(1); icon(); see('guide middle after home key')
    key('HOME'); time.sleep(1); kill(); icon(); see('guide middle after process end')


def pages_three():
    for _ in range(12): swipe(.5, .25, .5, .8, 120)
    tap('Set up Calm'); time.sleep(.6); poke('configure')
    key('BACK'); time.sleep(.6); see('configure back', 'calm')
    key('BACK'); time.sleep(.6); see('calm back')
    key('BACK'); time.sleep(.6); see('home back', 'home')
    key('HOME'); time.sleep(1); kill(); icon(); see('finished after process end', 'home')


# --- the optional steps -----------------------------------------------------
def steps_visit():
    install(); icon(); tap('Not now'); tap('Set up Calm'); time.sleep(.6); see('steps', 'configure', True)
    for row in ('Screen time', 'Quiet notifications', 'Grayscale'):
        tap(row); time.sleep(.8); see(f'{row} open', dump=True)
        rotate(1); see(f'{row} landscape'); rotate(0); see(f'{row} portrait')
        if where() == 'configure': tap(row); time.sleep(.6)
        key('BACK'); time.sleep(.7); see(f'{row} back', 'configure')
        tap(row); time.sleep(.6); key('HOME'); time.sleep(1); icon(); see(f'{row} after home key')
        if where() != 'configure': key('BACK'); time.sleep(.6)
        tap(row); time.sleep(.6); key('HOME'); time.sleep(1); kill(); icon(); see(f'{row} after process end', 'configure')


def steps_grant():
    tap('Screen time'); time.sleep(.6); tap('Open usage access settings'); time.sleep(2); n = see('usage access page', dump=True)
    p = find('Parem', n) or find('Parem', n, exact=False)
    if p: tap(p); time.sleep(1); n = see('usage access Parem', dump=True)
    sw = next((x for x in n if x.cls == 'Switch'), None)
    if sw: tap(sw); time.sleep(1); see('usage access given')
    else: sh(f'appops set {PKG} GET_USAGE_STATS allow')
    for i in range(4):
        w = where()
        if w == 'configure' or w.startswith('parem'): break
        key('BACK'); time.sleep(1)
    see('after usage access', dump=True)
    if where() != 'configure': key('BACK'); time.sleep(.6); see('after closing the sheet', 'configure')
    tap('Quiet notifications'); time.sleep(.8); see('quiet 1', dump=True)
    tap('Continue'); time.sleep(.8); see('quiet 2', dump=True)
    n = tree(); c = find('Continue', n) or find('Open settings', n)
    if c: tap(c); time.sleep(2); see('quiet 3', dump=True)
    for i in range(4):
        w = where()
        if w == 'configure' or w.startswith('parem'): break
        key('BACK'); time.sleep(1)
    see('after refusing notification access', dump=True)
    if where() != 'configure': key('BACK'); time.sleep(.6); see('quiet sheet closed', 'configure')
    tap('Quiet notifications'); time.sleep(.8); see('quiet again', dump=True); key('BACK'); time.sleep(.6)
    see('steps after', 'configure', True)
    tap('Done'); time.sleep(1); see('steps done', 'home')


# --- accepting ---------------------------------------------------------------
def accept():
    install(); icon(); tap('Set as home screen'); time.sleep(1.5); n = see('ask', dump=True)
    p = find('Parem', n) or find('Parem', n, exact=False)
    if p: tap(p); time.sleep(.5); see('ask chosen')
    b = find('Set as default', n)
    if b: tap(b)
    time.sleep(2); see('accepted', 'calm', True); check('holder', None, role())
    tap('Feature guide (optional)'); time.sleep(.6); see('guide open')
    key('HOME'); time.sleep(1.5); see('home key during setup', dump=True)
    check('activities', None, sh(f'dumpsys activity activities | grep -E "Hist|ActivityRecord" | grep {PKG} | sort -u | head -8'))
    if where() == 'calm': tap('Set up Calm'); time.sleep(.6); see('configure on home')
    key('HOME'); time.sleep(1); see('configure home key')
    away(); kill(); key('HOME'); time.sleep(2); see('configure after process end')
    rotate(1); see('configure landscape'); rotate(0)
    if find('Done'): tap('Done'); time.sleep(1)
    see('finished', 'home', True)
    icon(); see('app icon after finishing', 'home', True)
    if where() != 'home': key('BACK'); time.sleep(1); see('icon back')
    key('HOME'); time.sleep(1); see('home at the end', 'home')
    away(); key('HOME'); time.sleep(1); see('home from another app', 'home')


def pick_outside():
    """Setup open, then Parem chosen in Android's settings instead."""
    fresh(); see('fresh', None); check('holder', None, role())
    if where() != 'page1': return
    sh('am start -a android.settings.HOME_SETTINGS'); time.sleep(2); n = see('android home settings', dump=True)
    p = find('Parem', n) or find('Parem', n, exact=False)
    if p: tap(p); time.sleep(1.5); n = see('chosen in android', dump=True)
    ok = find('OK', n)
    if ok: tap(ok)
    check('holder now', None, role())
    icon(); see('icon after choosing outside', 'calm')
    key('HOME'); time.sleep(1.5); see('home after choosing outside')
    away(); kill(); key('HOME'); time.sleep(2); see('home after process end')
    if find('Done'): tap('Done'); time.sleep(1)
    see('home', 'home'); icon(); see('icon at the end', 'home')


# --- the guide ----------------------------------------------------------------
def guide():
    install(); icon(); tap('Not now'); time.sleep(.6); tap('Feature guide (optional)'); time.sleep(.8)
    last = None
    for i in range(16):
        n = see(f'guide {i}', dump=True); t = texts(n)
        if t == last: break
        last = t; swipe(.5, .8, .5, .3, 500); time.sleep(.5)
    check('guide end', None, ' / '.join(last or [])[-500:])
    for i in range(16):
        swipe(.5, .3, .5, .85, 200)
        if find('Set up Calm') and find('Calm phone (optional)'): break
    see('guide top again', 'calm'); tap('Feature guide (optional)'); time.sleep(.6); see('guide closed', 'calm')
    tap('Feature guide (optional)'); time.sleep(.6); see('guide reopened', 'calm')
    for _ in range(3): swipe(.5, .8, .5, .3, 500)
    key('BACK'); time.sleep(.8); see('back from inside the guide')
    tap('Make Parem your home screen', scroll=False); time.sleep(1.5); see('prompt after setup')


main({'refuse': [refuse_setup, refuse_home, refuse_settings], 'pages': [pages_one, pages_two, pages_three],
      'steps': [steps_visit, steps_grant], 'accept': [accept, pick_outside], 'guide': [guide]})
