import json, os
os.environ['LAB_PKG'] = json.loads(os.environ['LEG_JSON']).get('pkg', 'com.parem.launcher.debug')
from lab import *
import statistics, threading

REL = PKG == 'com.parem.launcher'
COMP = f'{PKG}/{ACTIVITY}'
HOME = 'am start -W -a android.intent.action.MAIN -c android.intent.category.HOME'
SETTINGS = 'am start -W --activity-clear-top --activity-single-top -a android.settings.SETTINGS'
STUBS = sorted(pathlib.Path('stubs').glob('s*.apk'))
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
             threads=num(r'(\d+)', sh(f'ls /proc/{p}/task | wc -l')), fds=num(r'(\d+)', sh(f'ls /proc/{p}/fd | wc -l')), tasks=windows())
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
    frames('scroll ' + name, lambda: None, lambda i: swipe(.5, .45 if i < 8 else .25, .5, .15 if i < 8 else .5, 100), 14)
    shot('scrolled ' + name); key('HOME'); up(); time.sleep(1)
    def letter(i): sh('input text ' + 'meadow'[i % 6]) if i < 6 else sh('input keyevent KEYCODE_DEL'); time.sleep(.25)
    frames('typing ' + name, lambda: None, letter, 12)
    time.sleep(1); shot('typed ' + name)
    key('HOME'); time.sleep(1); measure(name)


def setup():
    check('root', root()); check('android', None, sh('getprop ro.build.version.release') + ' ' + sh('cat /proc/meminfo | head -1'))
    boot_ready(); install(build('full.apk') if REL else APK); launch(); shot('setup')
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
    key('HOME'); time.sleep(.6); menu(); tap('Widgets'); time.sleep(.8); tap('Add widget'); time.sleep(1.5)
    if home: tap('On Home')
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
    for i in range(22): shot(f'browse {i}'); swipe(.5, .8, .5, .2, 700)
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
    up(); time.sleep(1.2); shot(name + ' list'); check(name + ': list opens', any(n.cls == 'EditText' for n in tree()), texts(pkg=PKG)[:12]); key('HOME'); time.sleep(.5)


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
    loop('icon and Home', 20, f'am start -n {COMP} -a android.intent.action.MAIN -c android.intent.category.LAUNCHER; sleep 0.6; {back}; sleep 0.5')
    check('activities after icon starts', windows() == 1, sh('dumpsys activity activities | grep "Hist.*parem"'))
    p = pid()
    for f in STUBS[100:120]: adb('install', '-r', f, timeout=120)
    check('20 updates: same process', p == pid()); measure('20 app updates')


def trim():
    levels = 'RUNNING_MODERATE RUNNING_LOW RUNNING_CRITICAL HIDDEN BACKGROUND MODERATE COMPLETE'.split()
    p = pid(); front = {l: sh(f'am send-trim-memory {PKG} {l}') for l in levels}; sh(SETTINGS); time.sleep(2)
    back = {l: sh(f'am send-trim-memory {PKG} {l}') for l in levels}; time.sleep(1); check('trim levels: same process', p == pid(), f'front {front} back {back}')
    healthy('after trim'); measure('after trim')


STEPS = {'perf': [setup, bench_before, add_apps, shortcuts, bench_after, widgets, bench_icons, first_list, browse, idle, errors],
         'monkey': [setup, add_apps, shortcuts, widgets, monkeys, trim, idle, errors],
         'cycles': [setup, add_apps, shortcuts, widgets, cycles, trim, idle, errors]}
main(STEPS)
