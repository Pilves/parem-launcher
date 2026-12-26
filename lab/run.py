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
    if LEG['api'] < 30: return sh('cmd package resolve-activity --brief -a android.intent.action.MAIN -c android.intent.category.HOME | tail -1')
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


def busy(n):
    """Keep the processor busy, to see what a slow phone would do."""
    subprocess.Popen(['adb', 'shell', f'for i in $(seq {n}); do (timeout 75 sh -c "while :; do :; done" &) ; done; sleep 75'])
    time.sleep(3)


def refused_busy():
    for n in (6, 12):
        busy(n)
        for i in range(4):
            ask_again(f'busy {n} tap {i}', 'Make Parem your home screen')
        sh('pkill -f "while :"'); time.sleep(5)
    ask_again('calm again', 'Make Parem your home screen')


# --- Back while reading the guide -------------------------------------------
def guide_back():
    install(); other_home(); icon(); time.sleep(3); tap('Not now'); time.sleep(.6); tap('Feature guide (optional)'); time.sleep(.8)
    for _ in range(2): swipe(.5, .8, .5, .3, 500)
    see('reading the guide'); key('BACK'); time.sleep(1); see('one back while reading'); key('BACK'); time.sleep(1); see('second back')
    icon(); see('opened again')
    swipe(.5, .8, .5, .3); time.sleep(1); type_text('guide'); time.sleep(1); see('search for guide', dump=True); key('BACK'); key('BACK')
    if where() != 'home': icon()
    swipe(.5, .8, .5, .3); time.sleep(1); type_text('setup'); time.sleep(1); see('search for setup', dump=True); key('BACK'); key('BACK')


def first_back():
    adb('uninstall', PKG); install(); other_home(); icon(); time.sleep(2); see('first page', 'page1')
    key('BACK'); time.sleep(1); see('first back'); key('BACK'); time.sleep(1); see('second back again'); key('BACK'); time.sleep(1); see('third back')


# --- Home given away and taken back --------------------------------------------
def give_away():
    fresh(); time.sleep(2); set_home(); icon(); see('home during setup', 'calm'); other_home(); icon(); see('home lost during setup', 'calm')
    key('HOME'); time.sleep(1); icon(); see('still there', 'calm'); set_home(); key('HOME'); time.sleep(1.5); see('home again', 'calm')
    tap('Done'); time.sleep(1); see('done', 'home')
    home_menu(); tap('Settings'); tap('Backup & Android'); time.sleep(.6); see('backup page as home', dump=True)
    tap('Default home app'); time.sleep(2); see('default home app row', dump=True)
    p = find('Pixel Launcher')
    if p: tap(p); time.sleep(2)
    see('other launcher chosen'); check('holder', None, role().split(chr(10))[0])
    icon(); see('Parem opened again', dump=True)
    if where() != 'home': key('BACK'); key('BACK'); see('Parem home without the role')
    tap('Make Parem your home screen', scroll=False); time.sleep(2); see('prompt after switching back')
    if dialog() or PKG not in top(): choose(); see('taken back', 'home')
    key('HOME'); time.sleep(1); check('Parem in front', PKG in top(), top())


# --- large text and a small screen -----------------------------------------------
def large():
    sh('settings put system font_scale 2.0'); sh('wm size 720x1280; wm density 320'); time.sleep(3)
    fresh(); time.sleep(3); see('large page1', 'page1', True)
    for _ in range(2): swipe(.5, .8, .5, .3, 500)
    see('large page1 end', dump=True); tap('Not now'); time.sleep(.8); see('large calm', dump=True)
    tap('Set up Calm'); time.sleep(.8); see('large steps', dump=True)
    for _ in range(2): swipe(.5, .8, .5, .3, 500)
    see('large steps end', dump=True); tap('Grayscale'); time.sleep(.8); see('large grayscale')
    tap('Check again'); shot('large check again toast'); key('BACK'); time.sleep(.8)
    for _ in range(3): swipe(.5, .8, .5, .3, 300)
    tap('Done'); time.sleep(1); see('large home', dump=True)
    sh('wm size reset; wm density reset; settings put system font_scale 1.0'); time.sleep(3)


def toast():
    fresh(); time.sleep(2); tap('Not now'); tap('Set up Calm'); tap('Grayscale'); time.sleep(.8); tap('Check again', scroll=False); shot('check again toast')


# --- the second round ---------------------------------------------------------
import struct


def edge(name):
    """Colours down the left edge of the screen. One run means an even page."""
    b = adb('exec-out', 'screencap', binary=True); w, h = struct.unpack('<II', b[:8]); p = b[len(b) - w * h * 4:]; out = []
    for x in (6, w - 7):
        runs = []
        for y in range(0, h):
            c = tuple(p[(y * w + x) * 4:(y * w + x) * 4 + 3])
            if not runs or max(abs(a - b) for a, b in zip(c, runs[-1][0])) > 2: runs.append([c, y])
        out.append([('%02x%02x%02x' % r[0], r[1]) for r in runs][:8])
    shot(name); check('even background: ' + name, all(len(r) == 1 for r in out), out)


def bright():
    """A white picture shows any strip that lets the wallpaper through."""
    sh('settings put system screen_brightness 200'); r = sh('cmd wallpaper --help 2>&1 | head -3'); return r


def one_refusal(way, target):
    """Refuse once by this way, and see that Android asks again. Then refuse again."""
    fresh(); time.sleep(3)
    if target != 'Set as home screen': tap('Not now'); tap('Done'); time.sleep(1)
    def ask(i):
        tap(target, scroll=False); time.sleep(2.5); n = tree(); shot(f'{way} ask {i}')
        kind = 'prompt' if dialog() else 'settings' if 'ettings' in top() or 'ermission' in top() else 'nothing'
        log(f'{way} ask {i}', kind, top(), [t for t in texts(n)][:8]); return kind, n
    kinds = []
    k, n = ask(1); kinds.append(k)
    if way == 'home key': key('HOME'); time.sleep(1); icon()
    elif way == 'back': key('BACK'); time.sleep(1.5)
    else: tap('Cancel', scroll=False); time.sleep(1.5)
    k, n = ask(2); kinds.append(k); box = next((x for x in n if 'ask again' in x.text), None)
    if way == 'dont ask again' and box:
        tap(box); time.sleep(.5); shot(f'{way} ticked'); ok = find('Set as default') or find('Cancel'); tap(ok, scroll=False); time.sleep(2.5); shot(f'{way} after the refusal'); kinds.append('then ' + where()[:40])
        cancel(); time.sleep(1)
    else: cancel(); time.sleep(1)
    k, n = ask(3); kinds.append(k); see(f'{way} third', dump=True); cancel(); time.sleep(1); k, n = ask(4); kinds.append(k)
    if k == 'settings': choose(); icon(); time.sleep(1); see(f'{way} chosen in settings'); check(f'{way}: Parem is Home', PKG in role(), role()[:120])
    check(f'{way} from {target}', kinds[0] == 'prompt' and kinds[1] == 'prompt' and kinds[-1] == 'settings', (kinds, 'box' if box else 'no box', prefs().get('com.parem.launcher.xml', '')[-0:].count('HOME_REQUEST_REFUSED')))


def refusing_setup(): one_refusal('cancel', 'Set as home screen')
def refusing_box(): one_refusal('dont ask again', 'Set as home screen')
def refusing_home(): one_refusal('back', 'Make Parem your home screen')
def refusing_home_box(): one_refusal('dont ask again', 'Make Parem your home screen')


def refusing_row():
    """The same from Settings, Backup & Android: refuse twice, then the list."""
    fresh(); time.sleep(3); tap('Not now'); tap('Done'); time.sleep(1); home_menu(); tap('Settings'); tap('Backup & Android'); time.sleep(.6); kinds = []
    for i in range(4):
        tap('Set as default home', scroll=False); time.sleep(2.5); n = tree(); shot(f'row ask {i}'); box = next((x for x in n if 'ask again' in x.text), None)
        kinds.append('prompt' if dialog() else 'settings' if 'ermission' in top() or 'ettings' in top() else 'nothing')
        if box: tap(box); time.sleep(.5); shot('row ticked'); tap(find('Set as default') or find('Cancel'), scroll=False); time.sleep(2.5); kinds.append('ticked, then ' + top()[-40:])
        cancel(); time.sleep(1); shot(f'row left {i}')
    check('from the Settings row', kinds[0] == 'prompt' and kinds[-1] == 'settings', kinds)


def light_setup():
    sh('cmd uimode night no'); adb('uninstall', PKG); install(); other_home(); icon(); time.sleep(3); tap('Not now'); tap('Done'); time.sleep(1); home_menu(); tap('Settings'); tap('Appearance'); tap('Theme mode'); time.sleep(.6); tap('Light', scroll=False); time.sleep(1)
    f = f'/data/data/{PKG}/shared_prefs/com.parem.launcher.xml'; sh('am start -W -a android.settings.SETTINGS'); sh('am force-stop ' + PKG); time.sleep(.5)
    sh(f"run-as {PKG} sed -i '/ONBOARDING_VERSION_SEEN/d' {f}"); icon(); time.sleep(2); edge('light page one'); tap('Not now'); time.sleep(.8); edge('light calm'); tap('Feature guide (optional)'); time.sleep(.8); edge('light guide')
    tap('Set up Calm', scroll=False) if find('Set up Calm') else None; time.sleep(.8); edge('light steps')


def refusing_key(): one_refusal('home key', 'Set as home screen')


def android(): check('android', None, sh('getprop ro.build.version.release'))


def guide_then_leave():
    install(); other_home(); icon(); wait('Not now', 20); time.sleep(2); edge('page one'); tap('Not now'); time.sleep(.8); edge('calm page')
    tap('Feature guide (optional)'); time.sleep(.8)
    for _ in range(3): swipe(.5, .8, .5, .3, 500)
    edge('guide scrolled'); key('BACK'); time.sleep(1); n = see('one Back with the guide open', 'calm', True); check('the guide is closed', bool(find('Collapsed', n, exact=False)) and not find('Home, folders and widgets', n), texts(n)[:8])
    tap('Feature guide (optional)'); time.sleep(.8); check('it opens again', bool(find('Home, folders and widgets')), ''); key('BACK'); time.sleep(.8)
    tap('Set up Calm'); time.sleep(.8); edge('calm steps'); key('BACK'); time.sleep(.8); see('Back from the steps', 'calm'); key('BACK'); time.sleep(1.2); see('Back with the guide closed', 'home')
    sh('cmd uimode night no'); seed_theme(1); edge('light page one'); tap('Not now'); time.sleep(.6); edge('light calm'); tap('Feature guide (optional)'); time.sleep(.6); edge('light guide')


def seed_theme(n):
    """A fresh setup in the light theme."""
    adb('uninstall', PKG); install(); other_home(); icon(); time.sleep(1); sh('am force-stop ' + PKG)
    f = f'/data/data/{PKG}/shared_prefs/com.parem.launcher.xml'
    sh(f"run-as {PKG} sed -i -e '/APP_THEME/d' -e 's#</map>#<int name=\"APP_THEME\" value=\"{n}\" /></map>#' {f}"); icon(); time.sleep(1.5); check('theme', None, sh(f'run-as {PKG} grep APP_THEME {f}'))


def big_text():
    """200% text on a 360 dp wide phone, both a short and a tall one."""
    for name, wh in (('short', '720x1280'), ('tall', '720x1600')):
        sh(f'settings put system font_scale 2.0; wm size {wh}; wm density 320'); time.sleep(4); fresh(); time.sleep(3); see(name + ' page one', 'page1', True)
        for _ in range(2): swipe(.5, .8, .5, .3, 500)
        see(name + ' page one end', dump=True); tap('Not now'); time.sleep(1); see(name + ' calm', 'calm', True); tap('Set up Calm'); time.sleep(1); see(name + ' steps', dump=True)
        for _ in range(2): swipe(.5, .8, .5, .3, 500)
        see(name + ' steps end', dump=True); tap('Done'); time.sleep(2); see(name + ' home with the tip', 'home', True)
        n = find('Swipe up from the middle', exact=False); check(name + ' tip', bool(n), n)
        w, h = size(); hold((int(w * .9), int(h * .8))); time.sleep(.5); shot(name + ' home menu'); key('BACK'); see(name + ' after the menu', 'home')
        swipe(.5, .75, .5, .3, 200); time.sleep(2); shot(name + ' app list'); key('BACK'); key('BACK'); icon(); see(name + ' after the first swipe', 'home', True)
    sh('wm size reset; wm density reset; settings put system font_scale 1.0'); time.sleep(3)


def hebrew():
    check('root', root()); install(); sh('setprop persist.sys.locale he-IL; stop; start'); time.sleep(20)
    for _ in range(60):
        if sh('getprop sys.boot_completed') == '1' and 'Launcher' in top(): break
        time.sleep(2)
    boot_ready(); check('language', None, sh('getprop persist.sys.locale') + ' ' + sh('settings get system system_locales')); other_home(); icon(); time.sleep(3)
    he = lambda n: [t for t in texts(n, PKG) if re.search('[\u0590-\u05ff]', t)]
    n = tree(); shot('hebrew page one', True); check('Hebrew on page one', None, dict(hebrew=he(n), all=texts(n, PKG)))
    b = [x for x in n if x.pkg == PKG and x.clickable]; tap(b[-1], scroll=False); time.sleep(1); n = tree(); shot('hebrew calm', True); check('Hebrew on the calm page', None, dict(hebrew=he(n), all=texts(n, PKG)))
    b = [x for x in tree() if x.pkg == PKG and x.clickable]; tap(b[0], scroll=False); time.sleep(1.5); n = tree(); shot('hebrew home', True); check('Hebrew on Home', None, dict(hebrew=he(n), all=texts(n, PKG)))
    home_menu(); n = tree(); shot('hebrew menu', True); check('Hebrew in the menu', None, dict(hebrew=he(n), all=texts(n, PKG))); rows = [x for x in n if x.pkg == PKG and x.clickable]
    tap(rows[-1], scroll=False); time.sleep(1); n = tree(); shot('hebrew settings', True); check('Hebrew in Settings', None, dict(hebrew=he(n), all=texts(n, PKG)))
    for i in range(3): swipe(.5, .8, .5, .3, 400); n = tree(); shot(f'hebrew settings {i}'); check(f'Hebrew in Settings {i}', None, dict(hebrew=he(n), all=texts(n, PKG)))



# --- the corrected prompt and the side texts start on --------------------------
def ask(target, way='Cancel'):
    """Tap, see what Android shows, and leave it this way."""
    tap(target, scroll=False); time.sleep(2.5); n = tree(); kind = 'prompt' if dialog() else 'settings' if 'ettings' in top() or 'ermission' in top() else 'nothing'; box = next((x for x in n if 'ask again' in x.text), None)
    return kind, box, n


def refuse_twice():
    """The owner's case: Set as home screen, cancel, tap again, cancel, tap again."""
    for way in ('Cancel', 'Back', 'outside'):
        fresh(); time.sleep(3); see(f'{way} page one', 'page1'); got = []
        for i in range(4):
            k, box, n = ask('Set as home screen'); got.append(k + (' with a box' if box else '')); shot(f'{way} ask {i + 1}', dump=True)
            if k == 'settings': break
            if way == 'Cancel': tap('Cancel', scroll=False)
            elif way == 'Back': key('BACK')
            else: tap((size()[0] // 2, int(size()[1] * .08)))
            time.sleep(1.5)
            if dialog(): cancel()
            see(f'{way} after {i + 1}', 'page1')
        check(f'{way}: prompt, prompt, then settings', [g.split(' ')[0] for g in got] == ['prompt', 'prompt', 'settings'], got)
        if way == 'Cancel': choose(); icon(); time.sleep(1); see('chosen in the list', 'calm'); check('Parem is Home', PKG in role(), role()[:120])
        else: cancel(); see(f'{way} back from settings', 'page1')


def quick_taps():
    """Two quick taps, and an answer after the process ended."""
    fresh(); time.sleep(3); n = find('Set as home screen'); x, y = n.centre; sh(f'input tap {x} {y}; input tap {x} {y}'); time.sleep(3); shot('two quick taps'); check('two quick taps open one prompt', dialog(), top()); tap('Cancel', scroll=False); time.sleep(1.5); see('after two quick taps', 'page1')
    k, _, _ = ask('Set as home screen'); check('the prompt comes again after that', k == 'prompt', k); away(); kill(); icon(); see('after the process ended'); cancel(); k, _, _ = ask('Set as home screen'); shot('after the process ended ask'); check('after the process ended', None, k); cancel()
    tap('Not now'); tap('Done'); time.sleep(1); k, _, _ = ask('Make Parem your home screen'); check('and from Home afterwards', None, k); cancel()


def sides(name, rtl=None):
    """Every text of Parem on this page, with its place and its side of the page."""
    n = [x for x in tree() if x.pkg == PKG and (x.text or x.desc)]; w = size()[0]; stem = shot(name)
    (OUT / (stem + '.json')).write_text(json.dumps([dict(text=x.text or x.desc, box=x.box, cls=x.cls) for x in n], ensure_ascii=False)); check(name, None, [(x.text or x.desc)[:30] for x in n][:14]); return n


def pages(tag):
    """All setup pages from the first one to Home, by place and not by name, so any language works."""
    act = lambda: [x for x in tree() if x.pkg == PKG and x.clickable]
    sides(f'{tag} one'); tap(act()[-1], scroll=False); time.sleep(1); sides(f'{tag} calm'); c = act(); check(f'{tag} calm buttons', None, [x.text[:30] for x in c])
    guide = next((x for x in c if x.text.split('\n')[0] in GUIDE), c[1] if len(c) > 2 else c[0]); tap(guide, scroll=False); time.sleep(1); sides(f'{tag} guide 0')
    for i in range(1, 5): swipe(.5, .8, .5, .3, 500); sides(f'{tag} guide {i}')
    key('BACK'); time.sleep(1); sides(f'{tag} calm again'); c = act(); step = next((x for x in c if x.text.split('\n')[0] in STEPS), None)
    if step: tap(step, scroll=False); time.sleep(1); sides(f'{tag} steps'); key('BACK'); time.sleep(1)
    else: check(f'{tag} steps button', False, [x.text for x in c])
    c = act(); done = next((x for x in c if x.text in DONE), c[0]); tap(done, scroll=False); time.sleep(1.5); sides(f'{tag} home')


GUIDE, STEPS, DONE = {'Feature guide (optional)'}, {'Set up Calm'}, {'Done'}


def language(tag):
    check('root', root()); install(); sh(f'setprop persist.sys.locale {tag}; stop; start'); time.sleep(20)
    for _ in range(60):
        if sh('getprop sys.boot_completed') == '1' and 'Launcher' in top(): break
        time.sleep(2)
    boot_ready(); root(); check('language', None, sh('getprop persist.sys.locale')); GUIDE.update(LEG.get('guide', [])); STEPS.update(LEG.get('steps', [])); DONE.update(LEG.get('done', []))
    other_home(); fresh(); time.sleep(3); pages(tag[:2]); home_places(tag[:2])


def home_places(tag):
    """The prompt on Home with Home app alignment in the middle and at the end."""
    f = f'shared_prefs/com.parem.launcher.xml'
    for word, v in (('centre', 0x1), ('end', 0x800005), ('start', 0x800003)):
        sh('am start -W -a android.settings.SETTINGS'); sh('am force-stop ' + PKG); time.sleep(.5)
        sh(f"run-as {PKG} sed -i -e '/HOME_ALIGNMENT/d' -e 's#</map>#<int name=\"HOME_ALIGNMENT\" value=\"{v}\" /></map>#' {f}"); icon(); time.sleep(1.5); sides(f'{tag} home {word}')


def spoken(): language(LEG['tag'])


def english():
    """The same English pages with the build before and the new one, for a picture comparison."""
    for which, apk in (('before', 'apk/before.apk'), ('new', APK)):
        adb('uninstall', PKG); install(apk); other_home(); icon(); time.sleep(3); pages(which); home_places(which)


main({'twice': [android, refuse_twice, quick_taps], 'spoken': [android, spoken], 'english': [android, english],
      'box': [android, refusing_home_box, refusing_row, light_setup], 'refuse': [android, refusing_setup, refusing_box], 'refuse2': [android, refusing_home, refusing_key], 'guide': [android, guide_then_leave, big_text],
      'tablet': [android, rotation], 'accept': [android, accept, two_copies], 'hebrew': [hebrew]})
