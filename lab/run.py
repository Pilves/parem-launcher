import json, os
os.environ['LAB_PKG'] = json.loads(os.environ['LEG_JSON']).get('pkg', 'com.parem.launcher.debug')
from lab import *
import random, statistics, threading

REL = PKG == 'com.parem.launcher'
COMP = f'{PKG}/{ACTIVITY}'
HOME = 'am start -W -a android.intent.action.MAIN -c android.intent.category.HOME'
SETTINGS = 'am start -W --activity-clear-top --activity-single-top -a android.settings.SETTINGS'
STUBS = sorted(pathlib.Path('stubs').glob('s[0-9]*.apk'))
PREFS = f'/data/data/{PKG}/shared_prefs/com.parem.launcher.xml'


def pid(): return sh(f'pidof {PKG}').split(' ')[0]
def num(pattern, text): m = re.search(pattern, text); return float(m.group(1)) if m else None
def ticks(): return sum(map(int, sh(f'cat /proc/{pid()}/stat').rsplit(')', 1)[1].split()[11:13]))
def windows(): return len(re.findall(r'\* Hist.*?' + re.escape(PKG) + '/', sh('dumpsys activity activities')))


def measure(name):
    """Memory and object counts after two forced collections."""
    p = pid()
    for _ in range(2): sh(f'kill -10 {p}'); time.sleep(1.5)
    m = sh(f'dumpsys meminfo {PKG}')
    sh(f'kill -3 {p}'); time.sleep(2.5)
    jni = sh("cat /data/anr/$(ls -t /data/anr | head -1) | grep -a 'JNI: CheckJNI'")
    r = dict(pid=p, pss=num(r'TOTAL(?: PSS:)?\s+(\d+)', m), java=num(r'Java Heap:\s+(\d+)', m), native=num(r'Native Heap:\s+(\d+)', m),
             graphics=num(r'Graphics:\s+(\d+)', m), views=num(r'Views:\s+(\d+)', m), roots=num(r'ViewRootImpl:\s+(\d+)', m),
             contexts=num(r'AppContexts:\s+(\d+)', m), activities=num(r'Activities:\s+(\d+)', m), binders=num(r'Local Binders:\s+(\d+)', m),
             proxies=num(r'Proxy Binders:\s+(\d+)', m), globals=num(r'globals=(\d+)', jni), weak=num(r'plus (\d+) weak', jni),
             names=sh(f'cat /proc/{p}/task/*/comm | sort | uniq -c | sort -rn | head -14').replace('\n', ','), threads=num(r'(\d+)', sh(f'ls /proc/{p}/task | wc -l')), fds=num(r'(\d+)', sh(f'ls /proc/{p}/fd | wc -l')), tasks=windows())
    check('measure ' + name, None, json.dumps(r)); return r


def frames(name, before, once, n):
    before()
    sh(f'dumpsys gfxinfo {PKG} reset')
    for i in range(n): once(i)
    g = sh(f'dumpsys gfxinfo {PKG}')
    check('frames ' + name, None, ' '.join(f'{k}={num(p, g)}' for k, p in dict(total=r'frames rendered: (\d+)', janky=r'Janky frames: (\d+)',
          p50=r'50th percentile: (\d+)', p90=r'90th percentile: (\d+)', p95=r'95th percentile: (\d+)', p99=r'99th percentile: (\d+)').items()))


def starts(name, n=8):
    cold, hot, states = [], [], set()
    for _ in range(n):
        sh(SETTINGS); time.sleep(.5); sh(f'am force-stop {PKG}'); time.sleep(1)
        r = sh(f'{HOME} -n {COMP}'); cold.append(num(r'TotalTime: (\d+)', r)); states.add(str(re.findall(r'LaunchState: (\w+)', r))); time.sleep(1.2)
    for _ in range(n):
        sh(SETTINGS); time.sleep(.8); hot.append(num(r'TotalTime: (\d+)', sh(HOME))); time.sleep(.5)
    med = lambda v: statistics.median([x for x in v if x is not None] or [-1])
    check('starts ' + name, None, f'cold median {med(cold)} {cold} {states} | return median {med(hot)} {hot}')


def up(): swipe(.5, .8, .5, .3, 150)


def bench(name):
    starts(name)
    key('HOME'); time.sleep(1)
    def openclose(i): up(); time.sleep(.7); key('HOME')
    frames('open list ' + name, lambda: None, openclose, 8)
    up(); time.sleep(1.2); shot('list ' + name)
    frames('scroll ' + name, lambda: None, lambda i: swipe(.5, .45, .5, .15, 100), 10)
    shot('scrolled ' + name); key('HOME'); up(); time.sleep(1)
    def letter(i): sh('input text ' + 'meadow'[i % 6]) if i < 6 else sh('input keyevent KEYCODE_DEL'); time.sleep(.25)
    frames('typing ' + name, lambda: None, letter, 12)
    time.sleep(1); shot('typed ' + name)
    key('HOME'); time.sleep(1); measure(name)


def setup():
    check('root', root()); check('android', None, sh('getprop ro.build.version.release') + ' ' + sh('cat /proc/meminfo | head -1'))
    boot_ready(); install(build('full.apk') if REL else APK); launch(); shot('setup')
    for _ in range(3):
        if find('Wait'): tap('Wait', scroll=False); time.sleep(3); launch()
    tap('Not now'); tap('Done'); set_home(); key('HOME'); time.sleep(1); shot('home')
    sh(f'appwidget grantbind --package {PKG} --user 0'); adb('install', '-t', 'stubs/widget.apk', timeout=120)


def seed(**values):
    """Write preferences while Parem is stopped, as root."""
    sh(SETTINGS); sh(f'am force-stop {PKG}'); time.sleep(.5)
    root_ = ET.fromstring(sh(f'cat {PREFS}'))
    for k, v in values.items():
        for e in root_.findall(f"*[@name='{k}']"): root_.remove(e)
        if isinstance(v, str): e = ET.SubElement(root_, 'string', name=k); e.text = v
        else: ET.SubElement(root_, 'boolean' if isinstance(v, bool) else 'int', name=k, value=str(v).lower())
    f = OUT / 'seed.xml'; f.write_bytes(ET.tostring(root_, encoding='utf-8', xml_declaration=True)); adb('push', f, '/data/local/tmp/seed.xml')
    sh(f'cat /data/local/tmp/seed.xml > {PREFS}'); key('HOME'); time.sleep(2)


def add_apps():
    key('HOME'); time.sleep(1); p, t0, c0 = pid(), time.time(), ticks()
    for i in range(0, 200, 50):
        r = adb('install-multi-package', *STUBS[i:i + 50], timeout=300)
        if 'Success' not in r: check('batch install', False, r[:500])
    check('200 apps in 4 batches', p == pid(), f'{time.time() - t0:.0f} s, Parem used {(ticks() - c0) / 100} s of processor time')
    t0, c0 = time.time(), ticks()
    for f in STUBS[200:]: adb('install', f, timeout=120)
    check('50 apps one by one', p == pid(), f'{time.time() - t0:.0f} s, Parem used {(ticks() - c0) / 100} s')
    check('installed', None, sh('pm list packages lab.stub | wc -l'))


def shortcuts():
    link = lambda n, name: dict(appName=name, packageName=f'lab.stub.s{n:03d}', activityClassName='android.app.Activity', userString='UserHandle{0}')
    v = dict(HOME_APPS_NUM=5, FOLDER_DATA=json.dumps({'3': dict(name='Folder', apps=[link(80, 'One'), link(81, 'Two'), link(0, 'Банк')])}))
    for slot, n, name in [(1, 60, 'Amber Notes'), (2, 53, 'The Complete Official Companion Guide for Everything'), (4, 10, 'العربية'), (5, 41, '👩‍👩‍👧‍👦 Family')]:
        v |= {f'APP_NAME_{slot}': name, f'APP_PACKAGE_{slot}': f'lab.stub.s{n:03d}', f'APP_ACTIVITY_CLASS_NAME_{slot}': 'android.app.Activity', f'APP_USER_{slot}': 'UserHandle{0}'}
    seed(**v); shot('home with shortcuts', dump=True)


def menu(): w, h = size(); hold((int(w * .92), int(h * .14)))


def add_widget(name, home):
    key('HOME'); time.sleep(.6); menu(); tap('Widgets'); time.sleep(.8); tap('Add widget'); t0 = time.time(); ok = wait('On Home', 40)
    check(f'widget picker opens for {name}', bool(ok), f'{time.time() - t0:.1f} s, including about 1 s of looking')
    if home: tap('On Home', scroll=False)
    type_text(name); time.sleep(1); shot('picker ' + name); tap(name + ' ', exact=False, scroll=False); time.sleep(2); shot('added ' + name)


def widgets():
    add_widget('Labtext', True); add_widget('Labimage', False); add_widget('Labtext', False)
    key('HOME'); time.sleep(1); shot('home with widget', dump=True); menu(); tap('Widgets'); time.sleep(1); shot('widget space', dump=True); key('HOME')


def bench_before(): bench('before')
def bench_after(): bench('after')
def bench_icons(): seed(SHOW_ICONS=True); shot('home with icons'); bench('with icons')


def first_list():
    """What a person sees who swipes up right after a cold start with many apps."""
    for i in range(3):
        sh(SETTINGS); sh(f'am force-stop {PKG}'); time.sleep(1)
        sh(f'{HOME} -n {COMP}; input swipe 540 1900 540 700 120')
        for j in range(3): shot(f'cold swipe {i} {j}')
    key('HOME')


def browse():
    """Look at odd labels."""
    key('HOME'); up(); time.sleep(1)
    for i in range(30): shot(f'browse {i}'); swipe(.5, .6, .5, .15, 700)
    shot('end of list'); key('HOME')


def idle():
    key('HOME'); time.sleep(3); c = ticks(); time.sleep(30); used = ticks() - c
    check('idle on Home for 30 s', used < 60, f'{used / 100} s of processor time')


def errors():
    lines = [l[31:] for l in adb('logcat', '-d', '-s', 'ParemRust', timeout=120).split('\n') if 'ParemRust' in l]
    check('errors Parem logged itself', None, '\n'.join(f'{lines.count(l)}x {l}' for l in sorted(set(re.sub(r'^[\d ]+', '', x) for x in lines)))[:1900] or 'none')
    lines = adb('logcat', '-d', '-s', 'Choreographer', timeout=120).split('\n'); p = pid()
    skipped = [int(m.group(1)) for l in lines if f' {p} ' in l and (m := re.search(r'Skipped (\d+)', l))]
    check('skipped frames', None, f'{len(skipped)} times, largest {sorted(skipped)[-8:]}')


def healthy(name):
    """Home, the app list and the shortcuts still work without a restart."""
    key('WAKEUP'); sh('wm dismiss-keyguard'); key('HOME'); time.sleep(1); key('HOME'); time.sleep(1.5); shot(name + ' home', dump=True)
    check(name + ': Parem in front', PKG in top(), top()); check(name + ': one activity', windows() == 1, windows())
    opened = []
    for i in range(3): up(); time.sleep(1.2); shot(f'{name} list {i}'); opened.append(any(n.cls == 'EditText' for n in tree())); key('HOME'); time.sleep(1)
    check(name + ': list opens', all(opened), opened)


def upright():
    sh('settings put system accelerometer_rotation 0; settings put system user_rotation 0; settings put system font_scale 1.0; cmd uimode night no; wm size reset; wm density reset')
    time.sleep(1.5)


def monkey(seed_, events, extra=''):
    p = pid(); key('HOME'); stop = threading.Event(); did = []
    stirs = [lambda: key('HOME'), lambda: key('BACK'), lambda: sh('cmd uimode night yes'), lambda: key('BACK'),
             lambda: sh('settings put system font_scale 1.3'), lambda: adb('uninstall', 'lab.stub.s060'), lambda: key('HOME'), lambda: sh('cmd uimode night no'),
             lambda: adb('install', STUBS[60], timeout=120), lambda: key('BACK'), lambda: sh('settings put system font_scale 1.0'), lambda: adb('install', '-r', STUBS[53], timeout=120),
             lambda: sh(f'am send-trim-memory {PKG} RUNNING_CRITICAL'), lambda: sh('am broadcast -a lab.TICK -p lab.widget')]
    def stir():
        i = seed_
        while not stop.is_set():
            try: stirs[i % len(stirs)](); did.append(i)
            except Exception as e: log('stir', e)
            i += 1; stop.wait(1.2)
    t = threading.Thread(target=stir); t.start(); t0 = time.time()
    out = sh(f'monkey -p {PKG} -c android.intent.category.LAUNCHER -c android.intent.category.HOME -s {seed_} --throttle 35 --pct-touch 38 --pct-motion 28 '
             f'--pct-trackball 0 --pct-nav 8 --pct-majornav 6 --pct-syskeys 0 --pct-appswitch 8 --pct-rotation 10 --pct-pinchzoom 0 --pct-flip 0 --pct-anyevent 2 '
             f'--ignore-crashes --ignore-timeouts --ignore-security-exceptions --monitor-native-crashes {extra} -v {events}', timeout=900)
    stop.set(); t.join(); (OUT / f'monkey-{seed_}.txt').write_text(out)
    n = num(r'Events injected: (\d+)', out); shot(f'monkey {seed_} right after')
    check(f'monkey seed {seed_}: same process', p == pid(), f'{n} events, {len(did)} changes, {time.time() - t0:.0f} s, pid {p} -> {pid()}; ' + ' / '.join(l for l in out.split('\n') if 'CRASH' in l or 'NOT RESPONDING' in l)[:600])
    upright(); set_home(); adb('install', STUBS[60], timeout=120); healthy(f'monkey {seed_}'); measure(f'after monkey {seed_}')
    if not REL: (OUT / f'prefs-{seed_}.xml').write_text(sh(f'cat {PREFS}'))


def monkeys():
    measure('start')
    for s in LEG['seeds']: monkey(s, LEG.get('events', 5000))
    seed(); measure('same settings, new process')


def loop(name, n, body, prepare=None):
    if prepare: prepare()
    p = pid(); t0 = time.time(); sh(f'for i in $(seq {n}); do {body}; done', timeout=900); took = time.time() - t0
    upright(); key('HOME'); time.sleep(1); shot('after ' + name)
    check(f'{name} x{n}: same process', p == pid(), f'{took:.0f} s'); measure(f'{name} x{n}')


def cycles():
    w, h = size(); x = w // 2; go = f'input swipe {x} {int(h * .8)} {x} {int(h * .3)} 150'; back = 'input keyevent KEYCODE_HOME'
    hold_ = f'input swipe {int(w * .92)} {int(h * .14)} {int(w * .92)} {int(h * .14)} 700'
    key('HOME'); measure('start')
    loop('open list', 40, f'{go}; sleep 0.5; {back}; sleep 0.3'); loop('open list again', 40, f'{go}; sleep 0.5; {back}; sleep 0.3')
    loop('search', 30, f'{go}; sleep 0.4; input text har; sleep 0.4; input text b; sleep 0.3; {back}; sleep 0.3')
    loop('app and back', 60, f'am start -n lab.stub.s$(printf %03d $((i + 60)))/android.app.Activity; sleep 0.5; {back}; sleep 0.4')
    loop('rotate', 40, 'settings put system user_rotation $((i % 2)); sleep 1', lambda: sh('settings put system accelerometer_rotation 0'))
    loop('night', 30, 'cmd uimode night yes; sleep 0.7; cmd uimode night no; sleep 0.7')
    loop('font', 20, 'settings put system font_scale 1.3; sleep 0.8; settings put system font_scale 1.0; sleep 0.8')
    menu(); at = {t: find(t).centre for t in ('Widgets', 'Settings')}; key('HOME')
    loop('settings', 30, f'{hold_}; sleep 0.5; input tap %d %d; sleep 0.6; input tap {x} {int(h * .4)}; sleep 0.5; {back}; sleep 0.4' % at['Settings'])
    loop('widget space', 30, f'{hold_}; sleep 0.5; input tap %d %d; sleep 0.8; {back}; sleep 0.4' % at['Widgets'])
    loop('widget updates', 200, 'am broadcast -a lab.TICK -p lab.widget; sleep 0.1')
    turn = ('settings put secure font_weight_adjustment 300', 'settings put secure font_weight_adjustment 0') if int(sh('getprop ro.build.version.sdk')) > 30 else \
           ('cmd overlay enable com.android.theme.color.ocean', 'cmd overlay disable com.android.theme.color.ocean')
    c0 = sh(f'logcat -d -b events | grep -c "relaunch.*{PKG}/"'); loop('activity rebuilt', 12, f'{turn[0]}; sleep 1.2; {turn[1]}; sleep 1.2')
    check('relaunches seen', None, f'{c0} -> ' + sh(f'logcat -d -b events | grep -c "relaunch.*{PKG}/"'))
    loop('icon and Home', 20, f'am start -n {COMP} -a android.intent.action.MAIN -c android.intent.category.LAUNCHER; sleep 0.6; {back}; sleep 0.5')
    check('activities after icon starts', windows() == 1, sh('dumpsys activity activities | grep "Hist.*parem"'))
    p = pid()
    for f in STUBS[100:120]: adb('install', '-r', f, timeout=120)
    check('20 updates: same process', p == pid()); measure('20 app updates')


def swipe_after_return():
    """How soon after pressing Home a swipe up is taken, for Parem and for the stock launcher."""
    w, h = size(); go = f'input swipe {w // 2} {int(h * .8)} {w // 2} {int(h * .3)} 120'
    stock = sh("cmd package query-activities --brief -a android.intent.action.MAIN -c android.intent.category.HOME | grep -m1 nexuslauncher").strip()
    for who in (COMP, stock):
        sh(f'cmd package set-home-activity {who}'); time.sleep(1); key('HOME'); time.sleep(3); got = {}
        for delay in (0, .2, .4, .7, 1.2):
            for i in range(4):
                sh(SETTINGS); time.sleep(1.5); sh(f'input keyevent KEYCODE_HOME; sleep {delay}; {go}'); time.sleep(1.5)
                got.setdefault(delay, []).append(any(n.cls == 'EditText' or n['resource-id'].endswith(('search_container_all_apps', 'apps_list_view')) for n in tree())); key('HOME'); time.sleep(.5)
        shot('stock' if who == stock else 'parem'); check('swipe after Home, ' + who, None, got)
    set_home(); key('HOME')


def cold_swipe():
    """The same after a cold start."""
    w, h = size(); go = f'input swipe {w // 2} {int(h * .8)} {w // 2} {int(h * .3)} 120'; got = {}
    for delay in (0, .3, .6, 1, 1.5):
        for i in range(4):
            sh(SETTINGS); sh(f'am force-stop {PKG}'); time.sleep(1); sh(f'{HOME} -n {COMP}; sleep {delay}; {go}'); time.sleep(1.2)
            if not i: shot(f'cold swipe {delay}')
            got.setdefault(delay, []).append(any(n.cls == 'EditText' for n in tree())); key('HOME')
    check('swipe after a cold start', None, got)


AVOID = ('Set as default home', 'Set as home screen', 'Import settings', 'Uninstall', 'Default home app', 'Make Parem your home screen')


def walker(seed_, steps):
    """Tap what is on screen at random, so menus and settings get as much use as the app list."""
    rnd = random.Random(seed_); p = pid(); key('HOME'); seen, trail, logged, away, blank = {}, [], 0, 0, 0; w, h = size()
    for i in range(steps):
        nodes = tree(); mine = [n for n in nodes if n.pkg == PKG]
        if not mine:
            away += 1; trail.append('away: ' + top()); key('BACK'); key('HOME'); continue
        words = [n.text or n.desc for n in mine if n.text or n.desc]
        if not words: blank += 1; shot(f'blank {seed_} {i}', dump=True); trail.append('blank')
        for t in words: seen[t.split('\n')[0][:60]] = seen.get(t.split('\n')[0][:60], 0) + 1
        errors_ = [l for l in adb('logcat', '-d', '-s', 'ParemRust', timeout=120).split('\n') if 'ParemRust' in l]
        if len(errors_) > logged: check(f'walker {seed_}: Parem logged an error', None, f'{errors_[logged:][:3]} after {trail[-5:]}'); shot(f'error {seed_} {i}'); logged = len(errors_)
        if pid() != p: check(f'walker {seed_}: process replaced', False, f'after {trail[-6:]}'); shot(f'replaced {seed_} {i}'); p = pid()
        r = rnd.random(); can = [n for n in mine if n.clickable and not any(a in (n.text + n.desc) for a in AVOID)]
        rows = [n for n in mine if n.cls in ('TextView', 'Button', 'EditText') and n.clickable]
        if r < .66 and can: n = rnd.choice(can); trail.append('tap ' + (n.text or n.desc)[:40]); tap(n)
        elif r < .74 and rows: n = rnd.choice(rows); trail.append('hold ' + (n.text or n.desc)[:40]); hold(n)
        elif r < .79: trail.append('hold background'); menu()
        elif r < .89: d = rnd.choice([(.5, .8, .5, .3), (.9, .5, .1, .5), (.1, .5, .9, .5), (.5, .6, .5, .2)]); trail.append(f'swipe {d}'); swipe(*d, 200)
        elif r < .96: trail.append('back'); key('BACK')
        elif r < .98: trail.append('home'); key('HOME')
        else: trail.append('turn'); sh(f'settings put system accelerometer_rotation 0; settings put system user_rotation {rnd.randint(0, 1)}'); time.sleep(1)
        if i % 12 == 0: shot(f'walker {seed_} {i}')
    (OUT / f'walker-{seed_}.txt').write_text('\n'.join(trail) + '\n\n' + '\n'.join(f'{v} {k}' for k, v in sorted(seen.items(), key=lambda x: -x[1])))
    check(f'walker {seed_}: no blank page', not blank, f'{steps} steps, {away} outside Parem, {len(seen)} different texts, {blank} blank')
    upright(); healthy(f'walker {seed_}'); measure(f'after walker {seed_}')
    (OUT / f'prefs-walker-{seed_}.xml').write_text(sh(f'cat {PREFS}'))


def walkers():
    measure('start')
    for s in LEG['seeds']: walker(s, LEG.get('steps', 150))


def trim():
    levels = 'RUNNING_MODERATE RUNNING_LOW RUNNING_CRITICAL HIDDEN BACKGROUND MODERATE COMPLETE'.split()
    p = pid(); front = {l: sh(f'am send-trim-memory {PKG} {l}') for l in levels}; sh(SETTINGS); time.sleep(2)
    back = {l: sh(f'am send-trim-memory {PKG} {l}') for l in levels}; time.sleep(1); check('trim levels: same process', p == pid(), f'front {front} back {back}')
    healthy('after trim'); measure('after trim')


def settle(limit=150):
    """Wait until the emulator has finished the work that installs cause."""
    t0 = time.time()
    while time.time() - t0 < limit and num(r'(\d+\.\d+)', sh('cat /proc/loadavg')) > 1.5: time.sleep(4)
    check('settled', None, f'{time.time() - t0:.0f} s, load ' + sh('cat /proc/loadavg'))


def picker_time(name, n, cold):
    """From the tap on Add widget to the filled list. One look takes about a second."""
    took = []
    for i in range(n):
        if cold: sh(SETTINGS); sh(f'am force-stop {PKG}'); time.sleep(.5)
        key('HOME'); time.sleep(2); menu(); tap('Widgets'); time.sleep(1); at = find('Add widget').centre
        sh('input tap %d %d' % at); t0 = time.time(); ok = wait('On Home', 60); took.append(round(time.time() - t0, 1) if ok else 'never')
        if not i: shot('picker ' + name)
        if i < n - 1: key('HOME')
    check('picker opens, ' + name, None, took)


def picker():
    adb('install', '-t', 'stubs/spack.apk', timeout=180); time.sleep(5); settle(90)
    picker_time('new process, 120 widgets', 3, True); measure('picker open')
    sh(f'dumpsys gfxinfo {PKG} reset')
    for i in range(16): swipe(.5, .8, .5, .3, 150); (shot(f'picker scroll {i}') if i % 4 == 3 else None)
    g = sh(f'dumpsys gfxinfo {PKG}'); check('frames picker scroll', None, ' '.join(re.findall(r'(?:Total frames rendered|Janky frames|\d+th percentile): [^\n]*', g)[:7]))
    measure('picker after scrolling')
    for _ in range(3):
        for i in range(12): swipe(.5, .8, .5, .3, 90)
        for i in range(8): swipe(.5, .5, .5, .8, 90)
    shot('picker after long scrolling'); check('picker still open', bool(find('On Home'))); measure('picker after long scrolling'); key('HOME'); time.sleep(2); measure('picker closed')
    picker_time('same process', 3, False); key('HOME')


def picker_with_apps(): add_apps(); picker_time('right after 250 installs', 2, True); settle(); picker_time('250 apps, settled', 4, True); key('HOME')


def rebuilt():
    """Configuration changes that Parem does not handle itself replace the activity."""
    turn = ('settings put secure font_weight_adjustment 300', 'settings put secure font_weight_adjustment 0') if int(sh('getprop ro.build.version.sdk')) > 30 else \
           ('cmd overlay enable com.android.theme.color.ocean', 'cmd overlay disable com.android.theme.color.ocean')
    count = lambda: sh(f'logcat -d -b events | grep -c "wm_on_destroy_called.*parem"')
    key('HOME'); measure('start')
    loop('rebuilt on Home', 15, f'{turn[0]}; sleep 1.2; {turn[1]}; sleep 1.2'); check('destroyed activities', None, count())
    up(); time.sleep(1); type_text('har'); shot('list before rebuild'); sh(turn[0]); time.sleep(2); shot('list after rebuild'); sh(turn[1]); time.sleep(2)
    check('search text survives', any(n.text == 'har' for n in tree()), texts(pkg=PKG)[:6]); key('HOME')
    menu(); tap('Settings'); tap('Calm'); shot('settings before rebuild'); before = texts(pkg=PKG); sh(turn[0]); time.sleep(2); shot('settings after rebuild'); after = texts(pkg=PKG)
    check('settings page survives', before == after, f'{before[:5]} -> {after[:5]}'); sh(turn[1]); time.sleep(1); key('HOME'); measure('after pages'); check('destroyed activities, all', None, count())


def long_list():
    w, h = size(); x = w // 2; go = f'input swipe {x} {int(h * .8)} {x} {int(h * .3)} 150'
    for i in range(3): loop(f'open list {i}', 100, f'{go}; sleep 0.4; input keyevent KEYCODE_HOME; sleep 0.2')
    sh('am force-stop com.google.android.inputmethod.latin'); time.sleep(3); measure('keyboard app restarted')


def odd_labels():
    for q in ('the comp', 'pneu', 'lines', 'zalgo', 'same', 'minus', 'spaced', 'hello', 'donau'):
        key('HOME'); up(); time.sleep(.8); type_text(q); time.sleep(.6); shot('label ' + q)
    key('HOME'); up(); time.sleep(1)
    for i in range(9): swipe(.5, .8 if i else .5, .5, .1, 60); time.sleep(.3)
    for i in range(6): shot(f'end of list {i}'); swipe(.5, .3, .5, .8, 700)
    key('HOME')


def stacks(p):
    """What the threads of a process are doing now."""
    sh(f'kill -3 {p}'); time.sleep(1); return sh('cat /data/anr/$(ls -t /data/anr | head -1)')


CALLS = re.compile(r'(getWidgetPreview|getInstalledProvidersForProfile|loadLabel|loadPreviewImage|loadIcon)\(')


def spinner(name, limit=60):
    """Open the picker once in a new process and sample what its loader waits for until the list is there."""
    sh(SETTINGS); sh(f'am force-stop {PKG}'); time.sleep(.5); key('HOME'); time.sleep(4)
    menu(); node = find('Widgets')
    if not node: key('HOME'); time.sleep(4); menu(); node = wait('Widgets', 10)
    tap(node); time.sleep(.6); at = wait('Add widget').centre; p = pid(); sh('input tap %d %d' % at); t0 = time.time(); seen, shown = [], None
    while time.time() - t0 < limit and not shown:
        t = stacks(p); at_ = time.time() - t0
        busy = [x for x in re.split(r'\n(?=")', t) if CALLS.search(x)]
        seen.append(f'{at_:.0f}s ' + (CALLS.search(busy[0]).group(1) if busy else '-'))
        if busy and len(seen) == 2:
            (OUT / f'stacks-{name}-parem.txt').write_text(t); shot('spinner ' + name); (OUT / f'stacks-{name}-system.txt').write_text(stacks(sh('pidof system_server')))
        if not busy and find('On Home'): shown = time.time() - t0
    check(f'{name}: list shown', bool(shown), f'after {shown and round(shown, 1)} s, load {sh("cat /proc/loadavg")}: ' + ', '.join(seen)); shot('list ' + name); key('HOME')


def soft_boot():
    sh('setprop sys.boot_completed 0; stop; start'); time.sleep(15); t0 = time.time()
    while sh('getprop sys.boot_completed') != '1' and time.time() - t0 < 150: time.sleep(2)
    time.sleep(4); sh('input keyevent KEYCODE_WAKEUP; wm dismiss-keyguard'); time.sleep(2)


def pin():
    spinner('nothing installed'); add_apps(); shortcuts()
    for i in range(3): spinner(f'after installs {i}')
    settle(150); spinner('settled')
    for f in STUBS[:25]: adb('install', '-r', f, timeout=120)
    spinner('after 25 updates'); soft_boot(); spinner('after start'); spinner('after start again')


def heap():
    """Class names behind the JNI global references that opening the app list adds on Android 11."""
    from hprof import globals_by_class
    def take(name):
        for _ in range(2): sh(f'kill -10 {pid()}'); time.sleep(1.5)
        sh(f'am dumpheap {PKG} /data/local/tmp/h.hprof', timeout=120); time.sleep(6); f = OUT / f'{name}.hprof'; adb('pull', '/data/local/tmp/h.hprof', f, timeout=120); return globals_by_class(f)
    w, h = size(); x = w // 2; key('HOME'); before = take('before')
    loop('open list', 150, f'input swipe {x} {int(h * .8)} {x} {int(h * .3)} 150; sleep 0.4; input keyevent KEYCODE_HOME; sleep 0.2')
    sh('am dumpheap ' + PKG + ' /data/local/tmp/h.hprof', timeout=120); time.sleep(6); adb('pull', '/data/local/tmp/h.hprof', OUT / 'after.hprof', timeout=120)
    after = take('later'); after.subtract(before); check('references added by 150 openings', None, ', '.join(f'{v} {k}' for k, v in after.most_common(20) if v))


def refs():
    """Are the references that opening the list adds held by other processes, which free them when they collect?"""
    w, h = size(); x = w // 2; go = f'input swipe {x} {int(h * .8)} {x} {int(h * .3)} 150'; measure('start')
    loop('open list', 150, f'{go}; sleep 0.4; input keyevent KEYCODE_HOME; sleep 0.2')
    for _ in range(3): sh('kill -10 $(pidof system_server) $(pidof com.google.android.inputmethod.latin) $(pidof com.android.systemui)'); time.sleep(6)
    measure('others collected')


STEPS = {'pin': [setup, pin, errors], 'heap': [setup, heap, errors], 'picker': [setup, picker, errors], 'refs': [setup, refs, errors], 'rebuild': [setup, add_apps, shortcuts, widgets, rebuilt, long_list, odd_labels, errors],
         'perf': [setup, bench_before, add_apps, shortcuts, bench_after, widgets, bench_icons, first_list, browse, idle, errors],
         'timing': [setup, add_apps, shortcuts, widgets, swipe_after_return, cold_swipe, browse, errors],
         'walker': [setup, add_apps, shortcuts, widgets, walkers, trim, idle, errors],
         'monkey': [setup, add_apps, shortcuts, widgets, monkeys, trim, idle, errors],
         'cycles': [setup, add_apps, shortcuts, widgets, cycles, trim, idle, errors]}
main(STEPS)
