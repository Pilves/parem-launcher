from lab import *

WALL, LISTENER = 'lab.wall', PKG + '/com.parem.launcher.helper.notifications.QuietNotificationListener'
PICS = ['white', 'black', 'grey', 'palegrey', 'sky', 'paletop', 'darktop', 'busy', 'pink', 'yellow', 'blue']


def write_prefs(**values):
    """Stops Parem and changes its preference file."""
    sh('am force-stop ' + PKG); time.sleep(0.5)
    name = 'com.parem.launcher.xml'
    text = sh(f'run-as {PKG} cat shared_prefs/{name}')
    root_node = ET.fromstring(text)
    for key_, value in values.items():
        for old in [e for e in root_node if e.get('name') == key_]: root_node.remove(old)
        kind = 'boolean' if isinstance(value, bool) else 'int' if isinstance(value, int) else 'string'
        e = ET.SubElement(root_node, kind, name=key_)
        if kind == 'string': e.text = value
        else: e.set('value', str(value).lower())
    adb('shell', f'run-as {PKG} sh -c "cat > shared_prefs/{name}"', data=ET.tostring(root_node))
    # Notification access starts Parem again at once, with the old file read.
    sh('am force-stop ' + PKG)
    now = sh(f'run-as {PKG} cat shared_prefs/{name}')
    kept = {k: re.search(f'name="{k}"[^/]*', now) for k in values}
    check('prefs written', None, {k: m and m[0] for k, m in kept.items()})


def bring():
    return sh(f'am start -W -a android.intent.action.MAIN -c android.intent.category.LAUNCHER -n {PKG}/{ACTIVITY}')


def said(name):
    lines = [l.split('LABWALL')[1].strip(' :') for l in sh('logcat -d -s LABWALL:*').split('\n') if 'LABWALL' in l]
    return next((l for l in reversed(lines) if l.startswith(name + ' ')), '')


def setup():
    check('android', None, sh('getprop ro.build.version.release') + ' / ' + sh('getprop ro.build.fingerprint'))
    check('root', root()); install(build('lab-wall.apk'), '-g'); install()
    launch(); tap('Not now'); tap('Done'); time.sleep(1)
    write_prefs(HOME_APPS_NUM=4, APP_NAME_1='Settings', APP_PACKAGE_1='com.android.settings',
                APP_ACTIVITY_CLASS_NAME_1='com.android.settings.Settings', APP_USER_1='UserHandle{0}',
                WIDGET_IDS='4242', WIDGET_HEIGHTS='4242:120')
    sh('pm enable ' + LISTENER); check('listener', None, sh('cmd notification allow_listener ' + LISTENER))
    bring(); time.sleep(2)
    sh('am start -n lab.wall/.Main --ez post true'); time.sleep(3)
    bring(); time.sleep(1.5); shot('home-stock', dump=True)
    check('held line', bool(find('held', exact=False)), texts(pkg=PKG))


def pin():
    global STOCK
    out = sh('cmd package query-activities --brief -a android.intent.action.MAIN -c android.intent.category.HOME')
    found = [l.strip() for l in out.split('\n') if '/' in l and PKG not in l and 'settings' not in l.lower()]
    STOCK = found[0] if found else ''
    check('stock launcher', bool(STOCK), found)
    key('HOME'); time.sleep(3); check('front after home', None, top())
    sh('am start -W -n lab.wall/.Main --ez pin true'); time.sleep(3)
    n = find('add automatically', exact=False) or find('add to home', exact=False)
    if n: tap(n)
    else: shot('no-pin-dialog', dump=True)
    time.sleep(1); key('HOME'); time.sleep(2); shot('stock-launcher-first', dump=True)


def change(name):
    """Sets a picture while Parem's Home is open and waits for its colours."""
    sh('logcat -c'); sh(f'am broadcast --receiver-foreground -f 32 -n lab.wall/.Set --es n {name}')
    end = time.time() + 15
    while not said(name) and time.time() < end: time.sleep(0.4)
    time.sleep(1.5)


def views(name, stock=True):
    """The same picture under the stock launcher, nothing, and Parem again."""
    if stock:
        sh('am start -W -n ' + STOCK); time.sleep(1.2); shot(name + '-stock')
    sh('am start -W -n lab.wall/.Blank'); time.sleep(1.2); shot(name + '-blank')
    bring(); time.sleep(1.2); shot(name + '-back')


def pictures():
    bring(); time.sleep(1)
    sh('am broadcast --receiver-foreground -f 32 -n lab.wall/.Set --es n look'); time.sleep(2)
    shot('stockwall-live'); views('stockwall'); check('colours stockwall', None, said('look'))
    for name in PICS:
        sh(f'am broadcast --receiver-foreground -f 32 -n lab.wall/.Set --es n {name}')
        end = time.time() + 12
        while not said(name) and time.time() < end: time.sleep(0.4)
        time.sleep(1.5); shot(name + '-live')
        check('colours ' + name, None, said(name) + ' front=' + top())
        views(name)


def pair(name, label=None):
    label = label or name
    change(name); shot(label + '-live'); check('colours ' + label, None, said(name) + ' front=' + top())
    sh('am start -W -n lab.wall/.Blank'); time.sleep(1); shot(label + '-blank'); bring(); time.sleep(0.6)


def photos():
    bring(); time.sleep(1); pair('black')
    for n in range(1, 13): pair(f'photo{n:02d}')


def light_theme():
    write_prefs(APP_THEME=1); bring(); time.sleep(3)
    for name in ('black', 'white', 'paletop', 'pink', 'stock'): pair(name, name + 'light')
    check('theme now', None, re.findall('name="APP_THEME"[^/]*', prefs()['com.parem.launcher.xml']))


def dim():
    write_prefs(APP_THEME=2, DIM_WALLPAPER=True); bring(); time.sleep(3)
    for name in ('black', 'stock', 'white', 'paletop', 'darktop', 'sky', 'yellow', 'palegrey'): pair(name, name + 'dim')
    check('dim now', None, re.findall('name="(?:APP_THEME|DIM_WALLPAPER)"[^/]*', prefs()['com.parem.launcher.xml']))


def widget_page():
    """The same text after opening another page and coming back, and after a restart."""
    write_prefs(APP_THEME=1, DIM_WALLPAPER=False); bring(); time.sleep(2); change('black'); shot('light-theme-black')
    sh('am start -W -n lab.wall/.Blank'); time.sleep(1); bring(); time.sleep(1.5); shot('light-theme-black-resumed', dump=True)


main({'photos': [setup, photos], 'themes': [setup, light_theme, dim, widget_page]})
