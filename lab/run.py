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



# ================================================================ automatic dimming
NEWAPK, BEFORE = APK, 'apk/before.apk'
LOOK = {**{k: v for k, v in SLOTS.items() if not k.startswith(('HIDE_', 'HOME_GUIDANCE'))}, 'HIDE_SET_DEFAULT_LAUNCHER': None, 'HOME_GUIDANCE_LONG_PRESS': False, 'HOME_GUIDANCE_SWIPE': None, 'STATUS_BAR': True, 'DIM_WALLPAPER': None, 'DAILY_WALLPAPER': False}
DAY, NIGHT, FOLLOW = 1, 2, -1


def be_home(pkg): sh(f'cmd package set-home-activity {pkg}/{ACTIVITY}'); time.sleep(1)


def one(pkg, apk):
    """A fresh install of one build with setup done."""
    adb('uninstall', pkg); install(apk); bring(pkg); time.sleep(1.5); tap('Not now'); tap('Done'); time.sleep(.6)


def start(held=False):
    check('android', None, sh('getprop ro.build.version.release')); check('root', root()); install('apk/lab-wall.apk', '-g'); one(NEW, NEWAPK)
    if held: sh('pm enable ' + LISTENER); sh('cmd notification allow_listener ' + LISTENER); time.sleep(1)
    sh('cmd uimode night no')


def bars_wanted(pkg):
    """Whether the window asks Android for dark bar icons."""
    out = []
    for block in re.split(r'(?=  Window #\d+ Window)', sh('dumpsys window windows')):
        if f'{pkg}/{ACTIVITY}' in block.split('\n')[0] and re.search(r'mHasSurface=true|isOnScreen=true', block): out.append(sorted(set(re.findall(r'LIGHT_(?:STATUS|NAVIGATION)_BARS?', block))))
    return out


def bare(name): sh('am start -W -n lab.wall/.Blank'); time.sleep(.9); return shot(name + ' blank')
def see(name, pkg=NEW, wait_=1): bring(pkg); time.sleep(wait_); s = shot(name); check('bars ' + name, None, bars_wanted(pkg)); return s


def look():
    """Automatic on the pictures of the calculated sheets, in both themes."""
    start(held=True); picture('look')
    def theme(t):
        seed(NEW, APP_THEME=t, **LOOK); bring(NEW); time.sleep(1); sh('am start -n lab.wall/.Main --ez post true'); time.sleep(3.5); bring(NEW); time.sleep(1.5); check('texts', None, boxes(f'new-{t}', NEW))
    bare('stock')
    for t in (DAY, NIGHT): theme(t); see(f'stock theme{t}')
    for t in (NIGHT, DAY):
        if t == DAY: theme(t)
        for name in ('snow', 'coast', 'city', 'palm', 'leaves', 'black', 'white'):
            picture(name)
            if t == NIGHT: bare(name)
            see(f'{name} theme{t}')
    silent_look()


def put_live():
    adb('push', 'apk/live.jar', '/data/local/tmp/live.jar'); r = []
    for who in ('', ' 1000', ' 2000'):
        r.append(sh('CLASSPATH=/data/local/tmp/live.jar app_process /system/bin LiveSet lab.wall/.Live' + who)); time.sleep(.5)
        if 'lab.wall/lab.wall.Live' in sh('dumpsys wallpaper'): break
    check('live wallpaper is up', 'lab.wall/lab.wall.Live' in sh('dumpsys wallpaper'), r[-1][-300:])


def silent_look():
    """A live wallpaper that reports no colours, right after a hard picture."""
    picture('palm'); see('palm before live'); say('101418', '--ez tells false')(); put_live(); time.sleep(2); say('101418', '--ez tells false')(); time.sleep(1); picture('look')
    for c, word in (('101418', 'dark'), ('f4f2ec', 'pale')):
        say(c, '--ez tells false')(); time.sleep(1.5); bare(f'silent-{word}')
        for t in (DAY, NIGHT): seed(NEW, APP_THEME=t); see(f'silent-{word} theme{t}')


# ---- the choice in Settings ----
def dim_row(pkg=NEW):
    """What the row says. Settings, Appearance must be open."""
    n = tree(); i = next((i for i, x in enumerate(n) if x.text.split('\n')[0] == 'Dim wallpaper'), None)
    if i is None:
        swipe(.5, .7, .5, .4); n = tree(); i = next((i for i, x in enumerate(n) if x.text.split('\n')[0] == 'Dim wallpaper'), None)
    if i is None: return texts(n, pkg)
    row = n[i].box; near = [x for x in n if x.pkg == pkg and x.box[1] < row[3] and x.box[3] > row[1] and x.box[3] - x.box[1] < 500]
    return ' / '.join(dict.fromkeys(x.text or x.desc or (f'{x.cls} checked={x.checked}' if x.cls in ('Switch', 'CheckBox') else '') for x in near)).strip(' /')


def pick_dim(word):
    """Choose in the sheet, which must show the current choice ticked."""
    tap('Dim wallpaper'); time.sleep(.7); n = tree(); s = shot('sheet before ' + word, dump=True)
    ticked = [x.text or x.desc or x.cls for x in n if x.checked and x.pkg == NEW]; check('the sheet offers three choices', all(find(t, n) for t in ('Automatic', 'On', 'Off')), (ticked, texts(n, NEW)))
    tap(find(word, n), scroll=False); time.sleep(.6)


def kill_now(pkg=NEW): old = sh('pidof ' + pkg); sh(f'kill -9 {old}'); time.sleep(.8); return old


def choice():
    start(); be_home(NEW); seed(NEW, APP_THEME=NIGHT, **LOOK); picture('palm'); bare('palm'); key('HOME'); time.sleep(1.5); shot('choice at first')
    settings(NEW, 'Appearance'); check('row at first', 'Automatic' in dim_row(), dim_row()); shot('row at first', dump=True)
    want = {'On': 'true', 'Off': 'false', 'Automatic': None}
    for i, word in enumerate(('On', 'Off', 'Automatic', 'Off', 'On', 'Automatic')):
        pick_dim(word); r = dim_row(); shot(f'{i} {word} row'); check(f'{i} row says {word}', word in r.split(' / ') or r.endswith(word), r)
        sh('input keyevent KEYCODE_HOME'); time.sleep(.35); shot(f'{i} {word} at once'); time.sleep(1.2); shot(f'{i} {word} later'); old = kill_now(); check(f'{i} saved {word}', pref(NEW, 'DIM_WALLPAPER') == want[word], pref(NEW, 'DIM_WALLPAPER'))
        key('HOME'); time.sleep(2.5); shot(f'{i} {word} after a killed process'); check(f'{i} new process', sh('pidof ' + NEW) not in ('', old), (old, sh('pidof ' + NEW)))
        settings(NEW, 'Appearance'); r = dim_row(); check(f'{i} row still says {word}', r.endswith(word) or word in r.split(' / '), r)
    # Back leaves the sheet without a change, and the sheet works on pale pictures and in the light theme.
    tap('Dim wallpaper'); time.sleep(.6); key('BACK'); check('Back changes nothing', pref(NEW, 'DIM_WALLPAPER') is None and 'Automatic' in dim_row(), dim_row())
    pick_dim('On'); picture('snow'); key('HOME'); time.sleep(1.5); shot('snow On'); bare('snow'); picture('city'); key('HOME'); time.sleep(1.5); shot('city On'); bare('city')
    seed(NEW, APP_THEME=DAY); settings(NEW, 'Appearance'); shot('light row'); tap('Dim wallpaper'); time.sleep(.6); shot('light sheet'); key('BACK'); key('HOME'); time.sleep(1); shot('city On light theme')
    swipe(.5, .75, .5, .3); time.sleep(1); type_text('dim wall'); time.sleep(1.2); shot('search dim'); check('search finds the row', bool(find('Dim wallpaper', exact=False)), texts(pkg=NEW)[:12]); n = find('Dim wallpaper', exact=False)
    if n: tap(n); time.sleep(1); shot('search dim opened', dump=True); check('search opens the choice', bool(find('Automatic')) and bool(find('Off')), texts(pkg=NEW)[:12])


# ---- an update from 7.1.3 ----
def from_old(name, taps):
    """7.1.3 with this saved choice, made in its own Settings, then the new build over it."""
    one(OLD, 'apk/v713.apk'); seed(OLD, APP_THEME=NIGHT, **{k: v for k, v in LOOK.items() if k != 'DAILY_WALLPAPER'}); be_home(OLD); key('HOME'); time.sleep(1.5)
    if taps:
        settings(OLD, 'Appearance')
        for _ in range(taps): tap('Dim wallpaper'); time.sleep(.7)
        shot(f'{name} old row'); check(f'{name}: 7.1.3 row', None, dim_row(OLD))
    was = pref(OLD, 'DIM_WALLPAPER'); key('HOME'); time.sleep(1.5); shot(f'{name} 7.1.3'); r = adb('install', '-r', 'apk/new.apk', timeout=180); check(f'{name}: update', 'Success' in r, r + ' ' + sh(f'dumpsys package {OLD} | grep -m2 version').replace('\n', ' ')); time.sleep(2.5)
    key('HOME'); time.sleep(3); shot(f'{name} updated'); now = pref(OLD, 'DIM_WALLPAPER'); check(f'{name}: the saved choice is kept', was == now, (was, now)); settings(OLD, 'Appearance'); r = dim_row(OLD); shot(f'{name} new row')
    word = {'true': 'On', 'false': 'Off', None: 'Automatic'}[was]; check(f'{name}: the row says {word}', r.endswith(word) or word in r.split(' / '), r); return was


def update():
    start(); picture('palm'); bare('palm'); got = [from_old('on', 1), from_old('off', 2), from_old('never set', 0)]; check('7.1.3 saved', got == ['true', 'false', None], got)


# ---- the daily photo ----
def turn_daily(pkg):
    settings(pkg, 'Appearance'); tap('Daily new wallpaper'); time.sleep(1); n = next((find(t) for t in ('Turn on', 'Enable', 'Agree', 'Continue') if find(t)), None)
    if n: tap(n, scroll=False)
    t = time.time()
    while not pref(pkg, 'DAILY_WALLPAPER_URL') and time.time() - t < 80: time.sleep(2)
    check('photo set', bool(pref(pkg, 'DAILY_WALLPAPER_URL')), f"{time.time() - t:.0f} s {pref(pkg, 'DAILY_WALLPAPER_URL')}"); time.sleep(4)


def daily_new():
    """The daily photo with 7.1.3, then the same photo after the update, and each choice."""
    start(); one(OLD, 'apk/v713.apk'); t = LEG.get('theme', NIGHT); seed(OLD, APP_THEME=t, **{k: v for k, v in LOOK.items() if k != 'DAILY_WALLPAPER'}); be_home(OLD); key('HOME'); time.sleep(1); turn_daily(OLD); picture('look'); key('HOME'); time.sleep(1.5); shot('daily 7.1.3'); bare('daily')
    r = adb('install', '-r', 'apk/new.apk', timeout=180); check('update', 'Success' in r, r); time.sleep(3); key('HOME'); time.sleep(4); shot('daily updated'); check('still daily, dim never saved', pref(OLD, 'DAILY_WALLPAPER') == 'true' and pref(OLD, 'DIM_WALLPAPER') is None, [pref(OLD, k) for k in ('DAILY_WALLPAPER', 'DIM_WALLPAPER', 'DAILY_WALLPAPER_URL')])
    bare('daily again'); settings(OLD, 'Appearance'); check('row', 'Automatic' in dim_row(OLD), dim_row(OLD)); shot('daily row')
    for word in ('Off', 'On', 'Automatic'):
        tap('Dim wallpaper'); time.sleep(.7); tap(word, scroll=False); time.sleep(.6); check(f'daily row {word}', word in dim_row(OLD), dim_row(OLD)); key('HOME'); time.sleep(1.5); shot(f'daily {word}'); settings(OLD, 'Appearance')
    tap('Daily new wallpaper'); time.sleep(1); n = next((find(t) for t in ('Turn off', 'Disable', 'Off') if find(t)), None); shot('daily off sheet')
    if n: tap(n, scroll=False)
    time.sleep(2); key('HOME'); time.sleep(1.5); shot('daily turned off'); check('daily is off, dim never saved', pref(OLD, 'DAILY_WALLPAPER') == 'false' and pref(OLD, 'DIM_WALLPAPER') is None, (pref(OLD, 'DAILY_WALLPAPER'), pref(OLD, 'DIM_WALLPAPER'))); picture('look'); bare('daily off')


# ---- settings files, both ways ----
def export(pkg):
    sh('rm -f /sdcard/Download/parem*; content delete --uri content://media/external/downloads --where "_display_name LIKE \'parem%\'"'); settings(pkg, 'Backup & Android'); tap('Export settings'); time.sleep(2); f = sh('ls /sdcard/Download'); leave(); t = sh('cat /sdcard/Download/parem*')
    m = re.search(r'"DIM_WALLPAPER": *(\w+)', t); return (m[1] if m else None), f


def pick_file():
    time.sleep(2.5); n = next((x for x in tree() if x.text.startswith('parem_settings')), None)
    if not n:
        for t in ('Show roots', 'Show Roots'):
            r = find(t)
            if r: tap(r); time.sleep(.8); break
        d = [x for x in tree() if x.text in ('Downloads', 'Download')]
        if d: tap(d[-1]); time.sleep(2.5)
        n = next((x for x in tree() if x.text.startswith('parem_settings')), None)
    if not n: shot('no file', dump=True); raise AssertionError(texts()[:20])
    tap(n); time.sleep(2.5)


def bring_in(pkg):
    settings(pkg, 'Backup & Android'); tap('Import settings'); time.sleep(.6); tap('Confirm'); pick_file(); s = shot('imported'); leave(); return s


def files():
    start(); one(OLD, 'apk/v713.apk'); picture('palm'); bare('palm')
    V = {'true': True, 'false': False, None: None}; base = {k: v for k, v in LOOK.items() if k != 'DIM_WALLPAPER'}
    for src, dst, name in ((OLD, NEW, '7.1.3 to new'), (NEW, OLD, 'new to 7.1.3')):
        for value, before in (('true', None), ('false', 'true'), (None, 'true')):
            seed(src, APP_THEME=NIGHT, **base, DIM_WALLPAPER=V[value]); seed(dst, APP_THEME=NIGHT, **base, DIM_WALLPAPER=V[before]); bring(src); time.sleep(1); wrote, f = export(src)
            check(f'{name}: the file says {value}', wrote == value, (wrote, f)); bring_in(dst); got = pref(dst, 'DIM_WALLPAPER'); check(f'{name}: {before} becomes {value}', got == value, got)
            bring(dst); time.sleep(1.5); shot(f'{name} {value}'); settings(dst, 'Appearance'); r = dim_row(dst); shot(f'{name} {value} row'); check(f'{name}: row for {value}', None, r); leave()


# ---- changes while Home is open, before and after this fix ----
def swap():
    check('android', None, sh('getprop ro.build.version.release')); check('root', root()); install('apk/lab-wall.apk', '-g')
    for which, apk in (('before', BEFORE), ('new', NEWAPK)):
        one(NEW, apk); seed(NEW, APP_THEME=NIGHT, **SLOTS, STATUS_BAR=True); picture('city'); be_home(NEW); key('HOME'); time.sleep(3)
        for i, name in enumerate(('palm', 'city', 'snow', 'coast', 'city')): watched(f'{which} {i} {name}', show(name))
    for i, name in enumerate(('palm', 'city', 'snow', 'palm')):
        w, h = size(); key('HOME'); time.sleep(.5); hold((int(w * .9), int(h * .75))); check('menu open', bool(find('Widgets')), texts(pkg=NEW)[:6]); show(name)(); time.sleep(4); shot(f'sheet {i} {name} open'); film(f'sheet {i} {name} closes', lambda: key('BACK'), 4); time.sleep(.5); shot(f'sheet {i} {name} closed')
    for i, name in enumerate(('city', 'palm', 'snow', 'coast')):
        sh('am start -W -a android.settings.SETTINGS'); show(name)(); time.sleep(4); sh(f'dumpsys gfxinfo {NEW} reset'); film(f'away {i} {name} returns', lambda: key('HOME'), 5); check(f'draws on return {name}', None, frames()); shot(f'away {i} {name} back')
    sh('am start -W -a android.settings.SETTINGS'); picture('look'); bare_all()


def bare_all():
    for name in ('palm', 'city', 'snow', 'coast'): picture(name); bare(name)


def film(name, act, seconds):
    rec = subprocess.Popen(['adb', 'shell', f'screenrecord --time-limit {seconds} --size 540x1200 --bit-rate 6000000 /data/local/tmp/f.mp4']); time.sleep(1.2); act(); rec.wait(); adb('pull', '/data/local/tmp/f.mp4', OUT / (re.sub(r'[^A-Za-z0-9]+', '-', name) + '.mp4'))


# ---- night mode with theme System ----
def night():
    start(); name = 'palm' if API < 33 else 'darktop'; seed(NEW, APP_THEME=FOLLOW, THEME_SCHEDULE_MODE=None, **LOOK); picture(name); bare(name); be_home(NEW); key('HOME'); time.sleep(3); shot('system day')
    turn = lambda on: (lambda: sh('cmd uimode night ' + ('yes' if on else 'no')))
    for i, on in enumerate((True, False, True, False)): watched(f'{i} night {on}', turn(on)); check(f'bars {i}', None, bars_wanted(NEW))
    w, h = size(); hold((int(w * .9), int(h * .75))); turn(True)(); time.sleep(3); shot('sheet night True'); key('BACK'); time.sleep(1); shot('sheet closed night True')
    for i, on in enumerate((False, True, False)):
        sh('am start -W -a android.settings.SETTINGS'); turn(on)(); time.sleep(3); film(f'away {i} night {on}', lambda: key('HOME'), 5); shot(f'away {i} night {on} back'); check(f'theme saved {i}', pref(NEW, 'APP_THEME') == '-1', pref(NEW, 'APP_THEME'))
    turn(True)(); time.sleep(2); settings(NEW, 'Appearance'); tap('Dim wallpaper'); time.sleep(.6); shot('night sheet'); turn(False)(); time.sleep(2.5); shot('day sheet'); leave(); key('HOME'); time.sleep(1); shot('day after the sheet')


main({'look': [look], 'choice': [choice], 'update': [update], 'daily2': [daily_new], 'files': [files], 'swap': [swap], 'night': [night]})
