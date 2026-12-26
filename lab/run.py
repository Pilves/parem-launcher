from lab import *

NEW, OLD, WALL = PKG, 'com.parem.launcher', 'lab.wall'
LISTENER = NEW + '/com.parem.launcher.helper.notifications.QuietNotificationListener'
API = LEG['api']
SLOTS = dict(HOME_APPS_NUM=3, APP_NAME_1='Settings', APP_PACKAGE_1='com.android.settings', APP_ACTIVITY_CLASS_NAME_1='com.android.settings.Settings',
             APP_USER_1='UserHandle{0}', APP_NAME_2='Phone notes', APP_PACKAGE_2=WALL, APP_ACTIVITY_CLASS_NAME_2=WALL + '.Main', APP_USER_2='UserHandle{0}',
             HIDE_SET_DEFAULT_LAUNCHER=True, HOME_GUIDANCE_LONG_PRESS=False, HOME_GUIDANCE_SWIPE=False)


def seed(pkg, **values):
    """Write preferences as root while the app is stopped."""
    f = f'/data/data/{pkg}/shared_prefs/com.parem.launcher.xml'
    sh('am start -W -a android.settings.SETTINGS'); sh('am force-stop ' + pkg); time.sleep(.6)
    top_ = ET.fromstring(sh('cat ' + f).encode())
    for k, v in values.items():
        for e in top_.findall(f"*[@name='{k}']"): top_.remove(e)
        if v is None: continue
        if isinstance(v, str): e = ET.SubElement(top_, 'string', name=k); e.text = v
        else: ET.SubElement(top_, 'boolean' if isinstance(v, bool) else 'int', name=k, value=str(v).lower())
    adb('push', _write(top_), '/data/local/tmp/seed.xml'); sh(f'cat /data/local/tmp/seed.xml > {f}; am force-stop {pkg}'); time.sleep(.3)


def _write(top_):
    f = OUT / 'seed.xml'; f.write_bytes(ET.tostring(top_, encoding='utf-8', xml_declaration=True)); return f


def pref(pkg, name):
    m = re.search(f'name="{name}"(?: value="([^"]*)"|>([^<]*))', sh(f'cat /data/data/{pkg}/shared_prefs/com.parem.launcher.xml'))
    return m and (m[1] or m[2])


def bring(pkg): return sh(f'am start -W -a android.intent.action.MAIN -c android.intent.category.LAUNCHER -n {pkg}/{ACTIVITY}')


def said(name):
    lines = [l.split('LABWALL')[1].strip(' :') for l in sh('logcat -d -s LABWALL:*').split('\n') if 'LABWALL' in l]
    return next((l for l in reversed(lines) if l.startswith(name + ' ')), '')


def picture(name):
    sh('logcat -c'); sh(f'am broadcast --receiver-foreground -f 32 -n lab.wall/.Set --es n {name}')
    end = time.time() + 15
    while not said(name) and time.time() < end: time.sleep(0.4)
    time.sleep(.8); check('colours ' + name, None, said(name))


def boxes(name, pkg):
    """Where each text is, once per layout. The pictures are measured later."""
    nodes = [dict(text=n.text or n.desc, box=n.box, id=n['resource-id']) for n in tree() if n.pkg == pkg and (n.text or n.desc)]
    (OUT / f'boxes-{name}.json').write_text(json.dumps(nodes, indent=1)); return [n['text'] for n in nodes]


def begin():
    check('android', None, sh('getprop ro.build.version.release')); check('root', root())
    install('apk/lab-wall.apk', '-g'); install(); install('apk/v713.apk')
    for pkg in (NEW, OLD): bring(pkg); time.sleep(1.5); tap('Not now'); tap('Done'); time.sleep(.6)
    sh('pm enable ' + LISTENER); check('listener', None, sh('cmd notification allow_listener ' + LISTENER)); time.sleep(1)
    sh('cmd uimode night no')


def both(name):
    """The same picture under nothing, the new build and 7.1.3."""
    sh('am start -W -n lab.wall/.Blank'); time.sleep(.9); shot(name + ' blank')
    bring(NEW); time.sleep(1); shot(name + ' new')
    bring(OLD); time.sleep(1); shot(name + ' old')


def grid():
    dark = LEG['theme'] == 'dark'
    for dim in (False, True):
        for pkg in (NEW, OLD): seed(pkg, APP_THEME=2 if dark else 1, DIM_WALLPAPER=dim, DAILY_WALLPAPER=False, **SLOTS)
        if not dim: picture('black')
        bring(NEW); time.sleep(1); sh('am start -n lab.wall/.Main --ez post true'); time.sleep(4); bring(NEW); time.sleep(2)
        check('new texts', None, boxes(f'new-{dim}', NEW)); bring(OLD); time.sleep(1.5); check('old texts', None, boxes(f'old-{dim}', OLD))
        for name in ['leaves'] * (not dark) + [LEG['theme'][0] + f'{n:02d}' for n in range(1, 11)]:
            picture(name); both(name + (' dim' if dim else ' plain'))


# ---- the real daily photo, through Settings ----
def menu(pkg):
    bring(pkg); time.sleep(1); w, h = size()
    for y in (.75, .85, .4):
        hold((int(w * .9), int(h * y)))
        if find('Settings', exact=True) and find('Widgets'): return
        key('BACK')
    raise AssertionError('no Home menu')


def settings(pkg, *path):
    menu(pkg); tap(next(n for n in tree() if n.text == 'Settings' and n.box[1] > size()[1] * .5), scroll=False); time.sleep(.8)
    for p in path: tap(p); time.sleep(.6)


def leave():
    for _ in range(4): key('BACK')


def daily():
    for pkg in (NEW, OLD): seed(pkg, APP_THEME=1, **SLOTS)
    bring(NEW); time.sleep(1); sh('am start -n lab.wall/.Main --ez post true'); time.sleep(3)
    set_home(); settings(NEW, 'Appearance'); shot('appearance', dump=True); tap('Daily new wallpaper'); time.sleep(1); shot('daily sheet', dump=True)
    n = next((find(t) for t in ('Turn on', 'Enable', 'Agree', 'Continue', 'On') if find(t)), None)
    if n: tap(n, scroll=False)
    t = time.time()
    while not pref(NEW, 'DAILY_WALLPAPER_URL') and time.time() - t < 60: time.sleep(2)
    check('photo set', bool(pref(NEW, 'DAILY_WALLPAPER_URL')), f"{time.time() - t:.0f} s {pref(NEW, 'DAILY_WALLPAPER_URL')}"); time.sleep(4); shot('after daily on'); leave()
    picture('look')
    seed(OLD, DIM_WALLPAPER=True); both('daily on'); bring(NEW); time.sleep(1); check('texts new', None, boxes('new-daily', NEW)); bring(OLD); time.sleep(1); check('texts old', None, boxes('old-daily', OLD))
    settings(NEW, 'Appearance'); tap('Dim wallpaper'); time.sleep(1); shot('dim row'); leave(); check('dim now', None, pref(NEW, 'DIM_WALLPAPER'))
    seed(OLD, DIM_WALLPAPER=False); both('daily on dim off')
    settings(NEW, 'Appearance'); tap('Dim wallpaper'); time.sleep(1); leave(); check('dim now', None, pref(NEW, 'DIM_WALLPAPER')); seed(OLD, DIM_WALLPAPER=True); both('daily on dim on')
    settings(NEW, 'Appearance'); tap('Daily new wallpaper'); time.sleep(1); shot('daily off sheet', dump=True)
    n = next((find(t) for t in ('Turn off', 'Disable', 'Off') if find(t)), None)
    if n: tap(n, scroll=False)
    time.sleep(3); shot('after daily off'); leave(); check('daily now', pref(NEW, 'DAILY_WALLPAPER') == 'false', [pref(NEW, k) for k in ('DAILY_WALLPAPER', 'DIM_WALLPAPER', 'DAILY_WALLPAPER_URL')])
    both('daily off again'); seed(NEW, DIM_WALLPAPER=None); seed(OLD, DIM_WALLPAPER=False); both('daily off dim never set')


# ---- changes while Home is open ----
ROOT_ID = '#3f3'


def state():
    """Identity of the Home tree and of the activity: a new one means a rebuild."""
    d = sh(f'dumpsys activity {NEW}/{ACTIVITY}')
    a = re.search(r'ACTIVITY \S+ (\w+) pid', d); v = re.search(r'FrameLayout\{(\w+) [^}]*' + ROOT_ID + r'\b', d)
    return (a and a[1], v and v[1])


def frames(): m = re.search(r'Total frames rendered: (\d+)', sh('dumpsys gfxinfo ' + NEW)); return int(m[1]) if m else -1


def watched(name, act, want=None):
    """Do something and follow Home for eight seconds."""
    before = state(); sh(f'dumpsys gfxinfo {NEW} reset'); adb('logcat', '-b', 'events', '-c'); at = time.time()
    rec = subprocess.Popen(['adb', 'shell', 'screenrecord --time-limit 9 --size 540x1200 --bit-rate 4000000 /data/local/tmp/r.mp4']); time.sleep(1); act()
    seen = []
    while time.time() - at < 9:
        s = state()
        if not seen or seen[-1][1] != s: seen.append((round(time.time() - at, 1), s))
    rec.wait(); n = frames(); adb('pull', '/data/local/tmp/r.mp4', OUT / (shot(name) + '.mp4'))
    ev = sh('logcat -d -b events'); made = [k for k in re.findall(r'(wm_on_create_called|wm_relaunch\w*|am_proc_start|wm_on_destroy_called|configuration_changed)[^\n]*', ev)]
    made = {k: made.count(k) for k in made}
    sh(f'dumpsys gfxinfo {NEW} reset'); time.sleep(5); later = frames()
    trees = len({s for _, s in seen} - {before}); check(name, later <= 3 and trees <= 2, json.dumps(dict(before=before, trees=seen, frames=n, frames_later=later, events=made, colours=said('look') or '')))


def show(name): return lambda: sh(f'am broadcast --receiver-foreground -f 32 -n lab.wall/.Set --es n {name}')
def say(c, extra=''): return lambda: sh(f'am broadcast --receiver-foreground -f 32 -n "lab.wall/.Live\\$Say" --es c {c} {extra}')


def only_live(): live(pictures=False)


def stock():
    """The picture the phone came with, and dark photos, in the light theme."""
    for theme, word in ((1, 'light'), (2, 'dark')):
        for pkg in (NEW, OLD): seed(pkg, APP_THEME=theme, DIM_WALLPAPER=False, DAILY_WALLPAPER=False, **SLOTS)
        bring(NEW); time.sleep(1); sh('am start -n lab.wall/.Main --ez post true'); time.sleep(4); bring(NEW); time.sleep(2); boxes('new-False', NEW); bring(OLD); time.sleep(1.5); boxes('old-False', OLD)
        if word == 'light': picture('look'); 
        both('stock ' + word + ' plain')
    for pkg in (NEW, OLD): seed(pkg, APP_THEME=1)
    for name in ['d%02d' % n for n in range(1, 11)] + ['grey', 'palegrey', 'yellow', 'pink', 'paletop', 'darktop']: picture(name); both(name + ' light theme plain')


def live(pictures=True):
    set_home(); key('HOME'); time.sleep(1)
    for date in (1, 0) if pictures else ():
        seed(NEW, APP_THEME=1, DATE_TIME_VISIBILITY=date, **SLOTS); key('HOME'); time.sleep(2); tag = 'date on' if date else 'date off'
        watched(f'{tag} black', show('black')); watched(f'{tag} white', show('white')); watched(f'{tag} sky', show('sky')); watched(f'{tag} dark photo', show('d01')); watched(f'{tag} leaves', show('leaves'))
        check('home still in front', NEW in top(), top())
    check('live wallpapers in the image', None, sh('cmd package query-services --brief -a android.service.wallpaper.WallpaperService'))
    adb('push', 'apk/live.jar', '/data/local/tmp/live.jar'); r = []
    tool = 'CLASSPATH=/data/local/tmp/live.jar app_process /system/bin LiveSet lab.wall/.Live'
    def put():
        for who in ('', ' 1000', ' 2000'):
            r.append(sh(tool + who)); time.sleep(.5)
            if 'lab.wall/lab.wall.Live' in sh('dumpsys wallpaper'): return
    watched('live wallpaper set', put); check('live wallpaper is up', 'lab.wall/lab.wall.Live' in sh('dumpsys wallpaper'))
    check('live wallpaper', None, r + [sh('dumpsys wallpaper | grep -iE "mWallpaperComponent|name=|Component" | head -5'), said('live')])
    watched('live white', say('ffffff')); watched('live black', say('101418')); watched('live white 30 times', say('f8f8f8', '--ei times 30')); watched('live no colours', say('101418', '--ez tells false'))
    say('101418')(); time.sleep(3); key('HOME'); time.sleep(1); shot('live dark again')
    for date in (1,): seed(NEW, DATE_TIME_VISIBILITY=1); key('HOME'); time.sleep(2); watched('live white date on', say('ffffff')); watched('live black date on', say('101418'))
    # The change arrives while a sheet or another app is in front.
    w, h = size(); hold((int(w * .9), int(h * .75))); say('ffffff')(); time.sleep(3); shot('changed under a sheet'); key('BACK'); time.sleep(1.5); shot('sheet closed'); check('tree after the sheet', None, state())
    sh('am start -W -a android.settings.SETTINGS'); say('101418')(); time.sleep(3); key('HOME'); time.sleep(2); shot('changed behind another app')


def silent():
    """A live wallpaper that never tells its colours, chosen in another app. Does Home drop the old answer?"""
    set_home(); seed(NEW, APP_THEME=2, DATE_TIME_VISIBILITY=1, **SLOTS); adb('push', 'apk/live.jar', '/data/local/tmp/live.jar'); key('HOME'); time.sleep(1)
    tool = 'CLASSPATH=/data/local/tmp/live.jar app_process /system/bin LiveSet lab.wall/.Live'
    say('101418', '--ez tells false')()
    for i, gap in enumerate((0, 0, .3, .8, 1.5, 3)):
        picture('white'); key('HOME'); time.sleep(2); shot(f'{i} white photo'); say('101418', '--ez tells false')()
        sh('am start -W -a android.settings.SETTINGS'); time.sleep(.5)
        r = sh(tool + (' 1000' if API >= 33 else '')); time.sleep(gap); key('HOME'); time.sleep(6); shot(f'{i} silent live after {gap}')
        up_ = 'lab.wall/lab.wall.Live' in sh('dumpsys wallpaper'); sh('logcat -c'); picture('look'); check(f'silent live, Home after {gap} s', up_, [r[-200:], said('look')])
        sh('am start -W -a android.settings.SETTINGS'); time.sleep(1); key('HOME'); time.sleep(2); shot(f'{i} next return')


main({'grid': [begin, grid], 'daily': [begin, daily], 'live': [begin, live], 'silent': [begin, silent], 'only_live': [begin, only_live], 'stock': [begin, stock]})
