"""Shared moves: typed preferences, the filled phone, Settings and the document picker."""
from lab import *
import html

API = LEG.get('api', 34)
MAIN = 'com.parem.launcher.xml'
HISTORY, QUIET = 'com.parem.launcher.omnibox_history.xml', 'com.parem.launcher.quiet_keys.xml'
BA, AP, HS = 'Backup & Android', 'Appearance', 'Home screen'
VOLATILE = {'CACHED_USAGE_STATS', 'SCREEN_TIME_LAST_UPDATED', 'SCHEDULED_JOBS_STALE'}
t0 = time.time()


def say(*a): log(f'[{time.time() - t0:5.0f}s]', *a)


def raw(name=MAIN): return sh(f'run-as {PKG} cat shared_prefs/{name} 2>/dev/null')


def load(name=MAIN):
    text = raw(name)
    if '<map' not in text: return {}
    out = {}
    for e in ET.fromstring(text.encode()):
        k = e.attrib['name']
        out[k] = (e.tag, e.text or '') if e.tag == 'string' else \
            (e.tag, sorted(s.text or '' for s in e)) if e.tag == 'set' else (e.tag, e.attrib['value'])
    return out


def pref(key_): return load().get(key_, (None, None))[1]


def away(): sh('am start -W -a android.settings.SETTINGS'); time.sleep(1)


def store(values, name=MAIN):
    """Write a whole file while Parem is stopped behind another app."""
    rows = []
    for k, (t, v) in values.items():
        k = html.escape(k)
        if t == 'string': rows.append(f'<string name="{k}">{html.escape(v)}</string>')
        elif t == 'set': rows.append(f'<set name="{k}">' + ''.join(f'<string>{html.escape(s)}</string>' for s in v) + '</set>')
        else: rows.append(f'<{t} name="{k}" value="{v}" />')
    text = "<?xml version='1.0' encoding='utf-8' standalone='yes' ?>\n<map>\n" + '\n'.join(rows) + '\n</map>\n'
    away(); sh('am force-stop ' + PKG); time.sleep(0.5)
    adb('exec-in', f"run-as {PKG} sh -c 'cat > shared_prefs/{name}'", data=text.encode()); time.sleep(0.4)
    sh(f'run-as {PKG} rm -f shared_prefs/{name}.bak')


def home(wait_for=1.2): key('HOME'); time.sleep(wait_for)


def topic(name=None):
    """Home, Home menu, Settings, topic. A widget or shortcut can be under the finger, so try other points."""
    home(); w, h = size()
    for x, y in ((0.94, 0.87), (0.94, 0.5), (0.94, 0.3), (0.05, 0.9)):
        hold((int(w * x), int(h * y)))
        n = find('Settings')
        if n and n.pkg == PKG and find('Widgets'): break
        key('BACK'); home()
    tap('Settings', scroll=False); time.sleep(0.5)
    if name: tap(name); time.sleep(0.5)


def vals():
    """{label: value} of the topic on screen."""
    nodes = [n for n in tree() if n.pkg == PKG]; out = {}
    for r in nodes:
        if not r.clickable or r.cls not in ('LinearLayout', 'Switch', 'Button'): continue
        l, t, rr, b = r.box
        inside = [n for n in nodes if n is not r and n.cls == 'TextView' and n.text and n.box[0] >= l and n.box[2] <= rr and n.box[1] >= t and n.box[3] <= b]
        if len(inside) >= 2: out[inside[0].text] = inside[1].text
        elif r.text: out[r.text.split('\n')[0]] = None
    return out


def flat(values):
    f = lambda t, v: v if t == 'string' else v == 'true' if t == 'boolean' else sorted(v) if t == 'set' else round(float(v), 4) if t == 'float' else int(v)
    return {k: f(*v) for k, v in values.items()}


def compare(name, a, b, expected=()):
    gone = {k: a[k] for k in a if k not in b}; new = {k: b[k] for k in b if k not in a}
    diff = {k: (a[k], b[k]) for k in a if k in b and a[k] != b[k]}
    bad = [k for k in (*gone, *diff) if k not in expected and k not in VOLATILE]
    return check(name, not bad, json.dumps(dict(unexpected=bad, gone=sorted(gone), changed=diff, new=new), ensure_ascii=False))


def attempt(fn, *a, **k):
    try: r = fn(*a, **k); say(fn.__name__, *a[:1]); return r
    except Exception as e:
        check(f'walk: {fn.__name__} {a[:1]}', False, f'{type(e).__name__}: {e}'); shot(fn.__name__ + '-stopped', dump=True); key('BACK'); home()


# ---- the filled phone ----
def launchables():
    out = sh('cmd package query-activities --brief -a android.intent.action.MAIN -c android.intent.category.LAUNCHER').split()
    return {c.split('/')[0]: (c.split('/')[1] if not c.split('/')[1].startswith('.') else c.replace('/', '')) for c in out if '/' in c}


def filled(**more):
    a = launchables(); pick = lambda *names: next((n for n in names if n in a), 'com.android.settings')
    clock, cal = pick('com.google.android.deskclock', 'com.android.deskclock'), pick('com.google.android.calendar', 'com.android.calendar')
    web, people = pick('com.android.chrome'), pick('com.google.android.contacts', 'com.android.contacts')
    u = 'UserHandle{0}'; fold = lambda n, p: dict(appName=n, packageName=p, activityClassName=a[p], userString=u, url='')
    s = lambda v: ('string', v); i = lambda v: ('int', str(v)); b = lambda v: ('boolean', str(v).lower())
    out = {
        'HOME_APPS_NUM': i(6), 'HOME_ALIGNMENT': i(17), 'TEXT_SIZE_SCALE': ('float', '1.0'), 'FONT_CHOICE': i(3), 'DATE_TIME_VISIBILITY': i(1),
        'APP_NAME_1': s('Tick'), 'APP_PACKAGE_1': s(clock), 'APP_ACTIVITY_CLASS_NAME_1': s(a[clock]), 'APP_USER_1': s(u),
        'APP_NAME_2': s('Old Bank'), 'APP_PACKAGE_2': s('lab.bank'), 'APP_ACTIVITY_CLASS_NAME_2': s('lab.bank.Main'), 'APP_USER_2': s(u),
        'APP_NAME_3': s('Example'), 'APP_PACKAGE_3': s(''), 'APP_USER_3': s(u), 'APP_URL_3': s('https://example.com/a?b=c&d=%C3%B5'),
        'APP_NAME_4': s('Tools'), 'APP_PACKAGE_4': s(''), 'APP_USER_4': s(''),
        'APP_NAME_5': s('People'), 'APP_PACKAGE_5': s(people), 'APP_ACTIVITY_CLASS_NAME_5': s(a[people]), 'APP_USER_5': s(u),
        'FOLDER_DATA': s(json.dumps({'4': dict(name='Tööd & "asjad"', apps=[fold('Settings', 'com.android.settings'),
                         dict(appName='Old Bank', packageName='lab.bank', activityClassName='lab.bank.Main', userString=u, url=''),
                         dict(appName='Site', packageName='', activityClassName='', userString=u, url='https://example.org')])}, ensure_ascii=False)),
        f'RENAME_{cal}': s('Agenda ✦'), 'HIDDEN_APPS': ('set', [f'{web}|{u}']), 'HIDDEN_APPS_UPDATED': b(True),
        'APP_THEME': i(1), 'THEME_LIGHT_TIME': s('06:30'), 'THEME_DARK_TIME': s('21:15'),
        'GESTURE_LETTERS_ENABLED': b(True), 'GESTURE_LETTER_MAPPINGS': s(f'L:lab.bank:lab.bank.Main:{u},C:{clock}:{a[clock]}:{u}'),
        'BAD_HABIT_APPS': s(f'{clock}=15,{cal}=60'), 'MINDFUL_PAUSE_APPS': s(cal),
        'FOCUS_MODE_WHITELIST': s('com.android.settings,lab.bank'), 'FOCUS_SCHEDULE': s('96,1320,420'), 'FOCUS_SCHEDULE_ENABLED': b(False),
        'OMNIBOX_HISTORY_ENABLED': b(True), 'QUIET_NOTIF_ALLOWED': s('com.android.settings'), 'STATUS_BAR': b(True),
        'SWIPE_LEFT_ACTION': i(0), 'APP_NAME_SWIPE_LEFT': s('Old Bank'), 'APP_PACKAGE_SWIPE_LEFT': s('lab.bank'),
        'APP_ACTIVITY_CLASS_NAME_SWIPE_LEFT': s('lab.bank.Main'), 'APP_USER_SWIPE_LEFT': s(u), 'DOUBLE_TAP_ACTION': i(5), 'SWIPE_DOWN_ACTION': i(1),
        'CLOCK_APP_PACKAGE': s('lab.bank'), 'CLOCK_APP_USER': s(u), 'CLOCK_APP_CLASS_NAME': s('lab.bank.Main'),
        'AUTO_LAUNCH_SINGLE_MATCH': b(False), 'CRASH_REPORTS_ENABLED': b(True), 'SHOW_ICONS': b(True),
    }
    return out | more


def fill(**more):
    have = load(); have.update(filled(**more)); store(have)
    store({'OMNIBOX_HISTORY': ('string', 'a:com.android.settings|UserHandle{0}\nq:quiet meadow songs')}, HISTORY)
    home(3); got = load(); lost = {k: (v, got.get(k)) for k, v in have.items() if got.get(k) != v}
    check('Parem kept the written settings', set(lost) <= VOLATILE, lost)


def begin():
    check('android', None, sh('getprop ro.build.version.release') + ' root=' + str(root())); boot_ready()
    install('apk/bank.apk'); sh('locksettings set-disabled false')
    finish_setup(); sh(f'appops set {PKG} GET_USAGE_STATS allow'); say('ready')


def fresh_install(tag, helper=False):
    log(adb('uninstall', PKG))
    if not helper: log(adb('uninstall', 'lab.bank'))
    time.sleep(2); install(); sh(f'appops set {PKG} GET_USAGE_STATS allow')


def through_setup(tag):
    launch(); time.sleep(1); shot(tag + '-first-screen', dump=True)
    if find('Not now'): tap('Not now')
    if find('Done'): tap('Done')
    set_home(); home(2)


def next_widget():
    raw_ = sh('abx2xml /data/system/users/0/appwidgets.xml - 2>/dev/null || cat /data/system/users/0/appwidgets.xml')
    ids = [int(x, 16) for x in re.findall(r'<g [^>]*?\bid="([0-9a-f]+)"', raw_)]; log(raw_[:600])
    m = re.search(r'nextId="?(\d+)', sh('dumpsys appwidget')); return m and int(m.group(1)), ids


def add_widget(word):
    sh(f'appwidget grantbind --package {PKG} --user 0'); home(); w, h = size()
    hold((int(w * 0.94), int(h * 0.87))); tap('Widgets', scroll=False); time.sleep(1.2)
    tap('Add widget', scroll=False); time.sleep(1.5); type_text(word); time.sleep(2); shot('widget-picker-' + word, dump=True)
    n = [x for x in tree() if x.pkg == PKG and x.text.lower().startswith(word) and x.cls == 'TextView']
    tap(n[-1]); time.sleep(1.5)
    for t in ('Create', 'CREATE', 'Allow'):
        if find(t): tap(t, scroll=False); time.sleep(1); break
    time.sleep(1.5); shot('widget-added-' + word, dump=True); home()


# ---- the settings file ----
def clear_downloads():
    sh("content delete --uri content://media/external/downloads; rm -rf /sdcard/Download/*")


def put_download(name, data):
    clear_downloads(); p = OUT / 'tmp.bin'; p.write_bytes(data); adb('push', p, f'/sdcard/Download/{name}', timeout=120); p.unlink()
    if API < 30: sh(f'am broadcast -a android.intent.action.MEDIA_SCANNER_SCAN_FILE -d file:///sdcard/Download/{name}')
    else: sh('content call --uri content://media --method scan_volume --arg external_primary')
    time.sleep(1.5)
    log(sh('content query --uri content://media/external/downloads --projection _display_name:mime_type:_size'))


def choose(name, tag, seconds=6):
    """Pick a file in Android's document picker, by its Downloads root if Recent does not show it."""
    time.sleep(1.5); stem = name.split('.')[0]; n = wait(stem, 3, exact=False)
    if not n:
        r = find('Show roots') or find('Show Roots')
        if r: tap(r); time.sleep(1)
        d = [x for x in tree() if x.text in ('Downloads', 'Download')]
        if d: tap(d[-1]); time.sleep(1.5)
        n = wait(stem, 6, exact=False)
    shot(tag + '-picker', dump=True)
    # The name itself: on newer versions the row also has a preview button with the name in its label.
    n = next((x for x in tree() if x.text == name), None)
    if not n: check(tag + ' file listed', False, texts()[:30]); return False
    tap(n); return True


def import_file(name, tag):
    """From the Backup page. Leaves the page open."""
    if not find('Import settings'): topic(BA)
    tap('Import settings'); time.sleep(0.6)
    if tag in ('good', 'damaged'): shot(tag + '-question', dump=True)
    tap('Confirm', scroll=False)
    if not choose(name, tag): return False
    for i in range(3): time.sleep(0.5); shot(f'{tag}-after-{i}')
    return True
