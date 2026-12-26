import os
os.environ['LAB_PKG'] = 'com.parem.launcher'
from lab import *
import html

DATA = f'/data/data/{PKG}'
MAIN, HIST, QUIET = PKG + '.xml', PKG + '.omnibox_history.xml', PKG + '.quiet_keys.xml'
LISTENER = PKG + '/com.parem.launcher.helper.notifications.QuietNotificationListener'
OLD = 'apk/%s.apk' % LEG.get('old', 'v631')
KOTLIN = 'v631' in OLD
NEW = 'apk/new.apk'
API = LEG.get('api')
start = time.time()


def tick(what): log(f'[{time.time() - start:.0f}s] {what}')


# ---- preference files, read and written as root ----
def raw(name): return sh(f'cat {DATA}/shared_prefs/{name} 2>/dev/null')


def load(name=MAIN):
    text = raw(name)
    if '<map' not in text: return {}
    out = {}
    for e in ET.fromstring(text.encode()):
        k = e.attrib['name']
        out[k] = (e.tag, e.text or '') if e.tag == 'string' else \
            (e.tag, sorted(s.text or '' for s in e)) if e.tag == 'set' else (e.tag, e.attrib['value'])
    return out


def store(values, name=MAIN):
    rows = []
    for k, (t, v) in values.items():
        k = html.escape(k)
        if t == 'string': rows.append(f'<string name="{k}">{html.escape(v)}</string>')
        elif t == 'set': rows.append(f'<set name="{k}">' + ''.join(f'<string>{html.escape(s)}</string>' for s in v) + '</set>')
        else: rows.append(f'<{t} name="{k}" value="{v}" />')
    p = OUT / 'tmp.xml'; p.write_text("<?xml version='1.0' encoding='utf-8' standalone='yes' ?>\n<map>\n" + '\n'.join(rows) + '\n</map>\n')
    adb('push', p, '/data/local/tmp/p.xml'); p.unlink()
    f = f'{DATA}/shared_prefs/{name}'
    sh('am start -W -a android.settings.SETTINGS'); time.sleep(1.5)  # Parem must not be in front, or Android restarts it at once
    log(sh(f'am force-stop {PKG}; mkdir -p {DATA}/shared_prefs; O=$(stat -c %u {DATA}); rm -f {f}.bak; '
           f'cp /data/local/tmp/p.xml {f}; chown $O:$O {DATA}/shared_prefs {f}; chmod 660 {f}; restorecon -R {DATA}/shared_prefs; am force-stop {PKG}'))
    time.sleep(1)


def save_state(tag):
    for n in (MAIN, HIST, QUIET): (OUT / f'prefs-{tag}-{n}').write_text(raw(n))
    (OUT / f'files-{tag}.txt').write_text(sh(f'cd {DATA} && find . | grep -v "^./code_cache\\|^./cache/" | sort | xargs ls -lad'))
    return load()


def compare(name, a, b, expected=()):
    gone = {k: a[k] for k in a if k not in b}; new = {k: b[k] for k in b if k not in a}
    diff = {k: (a[k][1], b[k][1]) for k in a if k in b and a[k] != b[k]}
    bad = [k for k in (*gone, *diff) if k not in expected]
    check(name, not bad, json.dumps(dict(unexpected=bad, gone=gone, changed=diff, new=new)))


# ---- the phone ----
def apps(pkg=''):
    out = sh('cmd package query-activities --brief -a android.intent.action.MAIN -c android.intent.category.LAUNCHER').split()
    return {c.split('/')[0]: c.split('/')[1] if not c.split('/')[1].startswith('.') else c.replace('/', '')
            for c in out if '/' in c}


def jobs(tag, expect=None):
    text = sh('dumpsys jobscheduler', timeout=90)
    rows = [l.strip() for l in text.split('\n') if re.match(r'\s*JOB ', l) and PKG + '/' in l]
    (OUT / f'jobs-{tag}.txt').write_text('\n'.join(l for l in text.split('\n') if PKG in l))
    ids = sorted({(re.search(r'/(\d+):', r) or re.search(r'(\d+)', r)).group(1) for r in rows if 'rust.Jobs' in r})
    work = sh(f'ls {DATA}/no_backup 2>/dev/null').split()
    old = [r for r in rows if 'rust.Jobs' not in r]
    check(f'jobs {tag}', None if expect is None else ids == expect and not old and 'androidx.work.workdb' not in work,
          json.dumps(dict(rust=ids, other=old, files=work, rows=rows)))
    return rows


def theme():
    return load().get('APP_THEME')


def notes(tag):
    text = sh('dumpsys notification --noredact', timeout=60)
    i = text.find('Snoozed'); live = re.findall(r'NotificationRecord\(\S+ pkg=lab.notes.*', text)
    check(f'notifications {tag}', None, json.dumps(dict(records=[l[:120] for l in live[:6]], snoozed=text[i:i + 900] if i > 0 else '')))
    return live


def post(title, id=1):
    log(sh(f"am broadcast --include-stopped-packages -n lab.notes/.Post --es title '{title}' --ei id {id}")); time.sleep(2)


def home(): key('HOME'); time.sleep(1.2)


def menu():
    """The Home menu, whichever empty point works."""
    for x, y in ((0.93, 0.86), (0.93, 0.45), (0.05, 0.9), (0.93, 0.6)):
        w, h = size(); hold((int(w * x), int(h * y)))
        if find('Settings', exact=True) and find('Focus for 25 min') or find('Focus mode'): return
        key('BACK'); home()
    raise AssertionError('no Home menu')


def settings(*path):
    home(); menu(); tap('Settings', scroll=False); time.sleep(0.8)
    for p in path: tap(p); time.sleep(0.6)


def attempt(fn, *a):
    try: fn(*a); tick(fn.__name__)
    except Exception as e:
        check(f'walk: {fn.__name__}', False, f'{type(e).__name__}: {e}'); shot(fn.__name__ + '-stopped', dump=True)
        key('BACK'); home()


def reboot():
    adb('reboot'); time.sleep(8); adb('wait-for-device', timeout=180)
    for _ in range(90):
        if sh('getprop sys.boot_completed') == '1': break
        time.sleep(2)
    root(); sh('input keyevent KEYCODE_WAKEUP'); sh('wm dismiss-keyguard'); time.sleep(6)
    for _ in range(20):
        if PKG in top(): break
        time.sleep(2)
    tick('rebooted')


# ---- filling the old version ----
def begin(apk=None):
    check('android', None, sh('getprop ro.build.version.release') + ' root=' + str(root()))
    boot_ready(); install('apk/notes.apk'); sh('pm grant lab.notes android.permission.POST_NOTIFICATIONS')
    install(apk or OLD); check('old version', None, version())
    sh(f'appops set {PKG} GET_USAGE_STATS allow')


def version(): return re.sub(r'\s+', ' ', ' '.join(re.findall(r'version(?:Code|Name)=\S+', sh(f'dumpsys package {PKG}'))[:2]))


def setup():
    launch(); shot('old-setup')
    tap('Not now', scroll=False)
    if find('Done'): tap('Done')
    set_home(); home(); shot('old-home-empty', dump=True)


def base_prefs(wallpaper=False):
    a = apps(); (OUT / 'apps.json').write_text(json.dumps(a, indent=1))
    pick = lambda *names: next((n for n in names if n in a), 'com.android.settings')
    clock, cal, web = pick('com.google.android.deskclock', 'com.android.deskclock'), pick('com.google.android.calendar', 'com.android.calendar'), \
        pick('com.android.chrome', 'org.chromium.webview_shell')
    contacts = pick('com.google.android.contacts', 'com.android.contacts')
    now = int(sh('date +%H')) * 60 + int(sh('date +%M')); hm = lambda m: '%02d:%02d' % (m % 1440 // 60, m % 60)
    u = 'UserHandle{0}'; fold = lambda n, p: dict(appName=n, packageName=p, activityClassName=a[p], userString=u, url='')
    s = lambda v: ('string', v); i = lambda v: ('int', str(v)); b = lambda v: ('boolean', str(v).lower())
    out = {
        'HOME_APPS_NUM': i(5), 'HOME_ALIGNMENT': i(17), 'TEXT_SIZE_SCALE': ('float', '1.0'), 'FONT_CHOICE': i(3), 'DATE_TIME_VISIBILITY': i(1),
        'APP_NAME_1': s('Tick'), 'APP_PACKAGE_1': s(clock), 'APP_ACTIVITY_CLASS_NAME_1': s(a[clock]), 'APP_USER_1': s(u),
        'APP_NAME_2': s('Example'), 'APP_PACKAGE_2': s(''), 'APP_USER_2': s(u), 'APP_URL_2': s('https://example.com/a?b=c&d=%C3%B5'),
        'APP_NAME_3': s('Tools'), 'APP_PACKAGE_3': s(''), 'APP_USER_3': s(''),
        'FOLDER_DATA': s(json.dumps({'3': dict(name='Tööd & "asjad"', apps=[fold('Settings', 'com.android.settings'), fold('People', contacts),
                         dict(appName='Site', packageName='', activityClassName='', userString=u, url='https://example.org')])}, ensure_ascii=False)),
        f'RENAME_{cal}': s('Agenda'), 'HIDDEN_APPS': ('set', [f'{web}|{u}']), 'HIDDEN_APPS_UPDATED': b(True),
        'THEME_SCHEDULE_MODE': i(1), 'THEME_LIGHT_TIME': s(hm(now - 125)), 'THEME_DARK_TIME': s(hm(now + 405)),
        'GESTURE_LETTERS_ENABLED': b(True), 'GESTURE_LETTER_MAPPINGS': s(f'L:lab.notes:lab.notes.Main:{u},C:{clock}:{a[clock]}:{u}'),
        'BAD_HABIT_APPS': s(f'{clock}=15,{cal}=60'), 'MINDFUL_PAUSE_APPS': s(cal),
        'FOCUS_MODE_WHITELIST': s('com.android.settings,lab.notes'), 'FOCUS_SCHEDULE': s('31,540,1020;96,1320,420'), 'FOCUS_SCHEDULE_ENABLED': b(False),
        'OMNIBOX_HISTORY_ENABLED': b(True), 'QUIET_NOTIF_ALLOWED': s('com.android.settings'),
        'SWIPE_RIGHT_ACTION': i(7), 'SWIPE_LEFT_ACTION': i(0), 'APP_NAME_SWIPE_LEFT': s('Agenda'), 'APP_PACKAGE_SWIPE_LEFT': s(cal),
        'APP_ACTIVITY_CLASS_NAME_SWIPE_LEFT': s(a.get(cal, '')), 'APP_USER_SWIPE_LEFT': s(u), 'DOUBLE_TAP_ACTION': i(5),
        'CLOCK_APP_PACKAGE': s(contacts), 'CLOCK_APP_USER': s(u), 'CLOCK_APP_CLASS_NAME': s(a[contacts]),
        'AUTO_LAUNCH_SINGLE_MATCH': b(False), 'CRASH_REPORTS_ENABLED': b(True), 'APP_DRAWER_SORT_BY_USAGE': b(False),
        'WEATHER_ENABLED': b(True), 'WEATHER_LAT': s('59.44'), 'WEATHER_LNG': s('24.75'), 'WEATHER_CITY_NAME': s('Tallinn'),
        'SCHEDULED_JOBS_STALE': b(True),
    }
    if wallpaper: out['DAILY_WALLPAPER'] = b(True)
    return out


def fill(wallpaper=False):
    have = load(); have.update(base_prefs(wallpaper)); store(have)
    store({'OMNIBOX_HISTORY': ('string', 'a:lab.notes|UserHandle{0}\nq:dentist tallinn')}, HIST)
    home(); time.sleep(3); got = load()
    lost = [k for k, v in have.items() if got.get(k) != v]
    check('old version kept the written settings', set(lost) <= {'SCHEDULED_JOBS_STALE', 'APP_THEME', 'DAILY_WALLPAPER_URL'}, {k: got.get(k) for k in lost})
    shot('old-filled', dump=True)


def add_shortcut():
    home(); hold('Long press to select app' if KOTLIN else find('Long press', exact=False) or 'Add shortcut')
    shot('old-slot-menu', dump=True); tap('Select app' if KOTLIN else 'App', scroll=False); time.sleep(1.5)
    type_text('lab'); time.sleep(1); shot('old-picker')
    tap(next(n for n in tree() if n.text.startswith('Lab Notes'))); time.sleep(1); home()
    check('shortcut added on screen', any(v[1] == 'lab.notes' for k, v in load().items() if k.startswith('APP_PACKAGE_')), '')


def hide_app():
    home(); swipe(0.5, 0.8, 0.5, 0.3); time.sleep(1); type_text('mess'); time.sleep(1); shot('old-drawer-mess', dump=True)
    n = next(n for n in tree() if n.text.startswith('Messag') and n.pkg == PKG and n.cls != 'EditText')
    hold(n)
    if not KOTLIN: tap('Manage app', scroll=False)
    tap('Hide from app list', scroll=False); time.sleep(1); key('BACK'); key('BACK'); home()
    check('hidden app stored', len(load()['HIDDEN_APPS'][1]) == 2, load()['HIDDEN_APPS'])


def add_widget():
    home(); menu()
    if KOTLIN: tap('Add widget', scroll=False)
    else: tap('Widgets', scroll=False); time.sleep(1); shot('old-widgets'); tap('Add widget', scroll=False)
    time.sleep(1.5)
    if KOTLIN: tap('Search widgets', exact=False, scroll=False)
    type_text('lab'); time.sleep(1.5); shot('old-widget-picker', dump=True)
    tap(next(n for n in tree() if n.text.startswith('Lab board'))); time.sleep(1.5)
    n = find('Create') or find('CREATE')
    if n: tap(n)
    time.sleep(2); shot('old-widget-added'); home(); shot('old-widget-home', dump=True)
    check('widget stored', bool(load().get('WIDGET_IDS', ('', ''))[1]), {k: v for k, v in load().items() if 'WIDGET' in k})


def quiet_on():
    settings(*([] if KOTLIN else ['Calm'])); tap('Quiet notifications'); time.sleep(1); tap('Continue', scroll=False); time.sleep(1); shot('old-quiet-consent')
    tap('Agree and open settings'); time.sleep(1.5); shot('old-quiet-access')
    check('allow listener', None, sh(f'cmd notification allow_listener {LISTENER}')); time.sleep(1); home(); time.sleep(3)
    post('Dentist at nine', 1); post('Call the bank', 2); time.sleep(2)
    check('old version holds the notifications', 'snoozed:' in raw(QUIET), raw(QUIET)[-500:]); notes('old')
    home(); swipe(0.15, 0.75, 0.9, 0.75, 250); time.sleep(1.5); shot('old-quiet-list'); key('BACK'); home()


def focus_on():
    settings(*([] if KOTLIN else ['Calm'])); tap('Focus mode'); time.sleep(1); shot('old-focus-sheet', dump=True)
    if not KOTLIN: tap('Start…', scroll=False); time.sleep(0.6)
    tap('1 hour', scroll=False); shot('old-focus-hour')
    if KOTLIN: tap('Enable')
    elif find('Enable'): tap('Enable'); time.sleep(1); home(); time.sleep(1); shot('old-final-home', dump=True)
    p = load(); check('focus stored', p.get('FOCUS_MODE_ENABLED') == ('boolean', 'true'), {k: v for k, v in p.items() if 'FOCUS' in k})


# ---- looking at the new version ----
def look(tag, full=True):
    home(); time.sleep(1.5); shot(f'{tag}-home', dump=True)
    bar = sh('dumpsys window | grep -iE "StatusBar.*(visible|shown)|mTopFullscreen|statusBars" | head -12')
    check(f'{tag} status bar', None, bar[:900])
    if not full: return
    for fn in (bar_probe, folder, widgets, blocked, drawer, quiet_list, calm, letters, appearance): attempt(fn, tag)


def folder(tag):
    home(); tap(find('Tööd', exact=False) or 'Tööd', scroll=False); time.sleep(0.8); shot(f'{tag}-folder', dump=True); home()


def bar_probe(tag):
    """The hidden status bar must hide again after a sheet and after the shade."""
    home(); tap(find('Tööd', exact=False), scroll=False); time.sleep(0.8); key('BACK'); time.sleep(2.5); shot(f'{tag}-bar-after-sheet')
    home(); sh('cmd statusbar expand-notifications'); time.sleep(1.5); shot(f'{tag}-shade'); sh('cmd statusbar collapse'); time.sleep(3); shot(f'{tag}-bar-after-shade')
    home(); time.sleep(2); shot(f'{tag}-bar-after-home')


def widgets(tag):
    home(); menu(); shot(f'{tag}-home-menu', dump=True); tap('Widgets', scroll=False); time.sleep(1.5); shot(f'{tag}-widgets', dump=True); home()


def blocked(tag):
    """Focus allows Settings and Lab Notes. The clock app is not on its list."""
    home(); tap('Tick', scroll=False); time.sleep(0.6); shot(f'{tag}-blocked'); check(f'{tag} Focus blocks the clock app', PKG in top(), top())
    home(); n = find('Lab Notes'); tap(n or 'Lab Notes', scroll=False); time.sleep(1.5); check(f'{tag} Focus allows Lab Notes', 'lab.notes' in top(), top()); home()


def drawer(tag):
    home(); swipe(0.5, 0.85, 0.5, 0.3); time.sleep(1.2); shot(f'{tag}-drawer', dump=True)
    type_text('agen'); time.sleep(0.8); shot(f'{tag}-drawer-renamed'); check(f'{tag} renamed app found', bool(find('Agenda')), texts(pkg=PKG)[:12])
    for _ in range(4): key('DEL')
    type_text('chrom'); time.sleep(0.8); check(f'{tag} hidden app stays hidden', not find('Chrome'), texts(pkg=PKG)[:12]); shot(f'{tag}-drawer-hidden')
    key('BACK'); key('BACK'); home()


def quiet_list(tag):
    home(); swipe(0.15, 0.75, 0.9, 0.75, 250); time.sleep(1.5); shot(f'{tag}-quiet', dump=True)
    check(f'{tag} held item listed', bool(find('Dentist', exact=False)), texts(pkg=PKG)[:14]); key('BACK'); home()


def calm(tag):
    settings('Calm'); shot(f'{tag}-calm', dump=True)
    tap(find('Focus', exact=False), scroll=False); time.sleep(0.8); shot(f'{tag}-focus', dump=True); left = [t for t in texts(pkg=PKG) if 'emaining' in t]
    check(f'{tag} focus time', None, dict(shown=left, end=load().get('FOCUS_MODE_END_TIME'), now=sh('date +%s%3N')))
    key('BACK'); tap('App limits'); time.sleep(1.2); shot(f'{tag}-limits', dump=True); home()


def letters(tag):
    settings('Gestures'); shot(f'{tag}-gestures', dump=True); tap('Gesture letters'); time.sleep(0.8); shot(f'{tag}-letters', dump=True); key('BACK'); home()


def appearance(tag):
    settings('Appearance'); shot(f'{tag}-appearance', dump=True); key('BACK'); tap('Home screen'); shot(f'{tag}-homescreen', dump=True); home()


def later():
    """Seven hours on: the theme must have turned dark and Focus must be over."""
    sh('settings put global auto_time 0'); log(sh('date @$(($(date +%s)+25200))')); time.sleep(1); home(); time.sleep(3); shot('later-home', dump=True)
    p = load(); check('dark theme and no Focus seven hours later', p.get('APP_THEME') == ('int', '2') and p.get('FOCUS_MODE_ENABLED') == ('boolean', 'false'),
                      {k: p.get(k) for k in ('APP_THEME', 'FOCUS_MODE_ENABLED', 'FOCUS_MODE_END_TIME', 'THEME_DARK_TIME')} | dict(now=sh('date')))
    settings(); shot('later-settings'); home(); jobs('later')


def repost():
    """An app posts its held item again after the reboot. Android holds it without telling Parem."""
    held = lambda: [t for t in texts(pkg=PKG) if 'held' in t]
    home(); a = held(); post('Dentist moved to ten', 1); time.sleep(2); live = notes('after the repost')
    home(); time.sleep(3); b = held(); shot('repost-home')
    sh('am start -W -n lab.notes/.Main'); time.sleep(1); home(); time.sleep(2); c = held(); shot('repost-home-return')
    swipe(0.15, 0.75, 0.9, 0.75, 250); time.sleep(1.5); shot('repost-list'); rows = texts(pkg=PKG); key('BACK'); time.sleep(1); d = held(); home()
    check('Home counts the reposted item', bool(b) and any('Dentist moved' in r for r in rows) and b[0].startswith('2'),
          json.dumps(dict(before=a, after=b, back_from_app=c, after_list=d, list=rows[:8], in_shade=len(live))))


def one_bar(tag):
    """Is the status bar really hidden? Android 10 reports it as mTopIsFullscreen."""
    text = sh('dumpsys window'); m = re.search(r'mTopIsFullscreen=(\w+)', text)
    seen = m.group(1) == 'true' if API < 30 and m else 'type=statusBars frame=[0,0]' in text and 'visible=false' in text.split('type=statusBars', 1)[1][:90]
    shot(tag); check(f'{tag}: status bar hidden', seen, m and m.group(0)); return seen


def bar_steps(v):
    check(f'{v} version', None, version())
    home(); time.sleep(2); one_bar(f'{v} start')
    tap(find('Tööd', exact=False), scroll=False); time.sleep(1); key('BACK'); time.sleep(2); one_bar(f'{v} after folder and Back')
    home(); time.sleep(1.5); one_bar(f'{v} after Home again')
    menu(); key('BACK'); time.sleep(2); one_bar(f'{v} after Home menu and Back')
    settings(); time.sleep(1.5); one_bar(f'{v} in Settings'); home(); time.sleep(1.5); one_bar(f'{v} Home from Settings')
    swipe(0.5, 0.8, 0.5, 0.3); time.sleep(1.5); one_bar(f'{v} in the app list'); home(); time.sleep(1.5); one_bar(f'{v} Home from the app list')
    sh('am start -W -n lab.notes/.Main'); time.sleep(1); home(); time.sleep(2); one_bar(f'{v} Home from another app')
    sh('cmd statusbar expand-notifications'); time.sleep(1.5); sh('cmd statusbar collapse'); time.sleep(2.5); one_bar(f'{v} after the shade')


def bars():
    attempt(setup); attempt(fill); attempt(bar_steps, '6.3.1')
    adb('install', '-r', '-d', 'apk/v713.apk', timeout=180); time.sleep(2); attempt(bar_steps, '7.1.3')
    adb('install', '-r', '-d', NEW, timeout=180); time.sleep(2); attempt(bar_steps, 'new')


# ---- parts ----
def upgrade():
    attempt(setup); attempt(fill, LEG.get('wallpaper', False)); attempt(bar_probe, 'old')
    for fn in (add_shortcut, hide_app, add_widget, quiet_on, focus_on): attempt(fn)
    # Leave what an upgrade meets: history and a quiet list in use.
    jobs('old'); before = save_state('old'); hist, keys = raw(HIST), raw(QUIET)
    check('old theme', None, theme()); tick('filled')
    r = adb('install', '-r', '-d', NEW, timeout=180); check('installed over', 'Success' in r, r + ' ' + version())
    time.sleep(2); check('in front after the update', None, top()); shot('new-at-once'); home(); time.sleep(4); shot('new-first-home', dump=True)
    after = save_state('new')
    compare('settings after the update', before, after, {'SCHEDULED_JOBS_STALE', 'CACHED_USAGE_STATS', 'WEATHER_CACHED_TEMP', 'WEATHER_LAST_FETCHED', 'WEATHER_LAST_SUCCESS_MS', 'SCREEN_TIME_LAST_UPDATED'})
    check('history kept', raw(HIST) == hist, raw(HIST)); check('held keys kept', load(QUIET) == {} or raw(QUIET) == keys, raw(QUIET)[-500:])
    want = (['1'] if LEG.get('wallpaper') else []) + ['2']
    time.sleep(3); jobs('new', want); notes('new'); look('new'); tick('looked')
    was = save_state('before-reboot'); reboot(); time.sleep(4); shot('reboot-first', dump=True)
    compare('settings after the reboot', was, save_state('reboot'), {'CACHED_USAGE_STATS', 'WEATHER_CACHED_TEMP', 'WEATHER_LAST_FETCHED', 'WEATHER_LAST_SUCCESS_MS', 'SCREEN_TIME_LAST_UPDATED', 'OPEN_COUNTS'})
    jobs('reboot', want); check('listener after reboot', PKG in sh('dumpsys notification | grep -A14 "Live notification listeners"'), ''); notes('reboot'); look('reboot')
    post('Third note', 3); time.sleep(2); notes('after a new post'); attempt(quiet_list, 'late'); home(); shot('end-home'); attempt(repost)
    if LEG.get('clock'): attempt(later)


# ---- settings files ----
def clear_exports():
    sh("content delete --uri content://media/external/downloads --where \"_display_name like 'parem%'\"; rm -f /sdcard/Download/parem*")


def export(tag, *path):
    clear_exports(); settings(*path); tap('Export settings'); time.sleep(1.2); shot(f'{tag}-export'); home()
    text = sh('cat /sdcard/Download/parem_settings.json'); (OUT / f'{tag}.json').write_text(text)
    check(f'{tag} written', text.startswith('{'), text[:80]); return json.loads(text)


def import_(tag, *path):
    settings(*path); tap('Import settings'); time.sleep(0.8); shot(f'{tag}-import-question', dump=True); tap('Confirm', scroll=False); time.sleep(3)
    n = wait('parem_settings.json', 8, exact=False); shot(f'{tag}-picker', dump=True)
    if not n:
        tap(find('Show roots') or 'Show roots', scroll=False); time.sleep(1); tap('Downloads', scroll=False); time.sleep(2)
    tap(next(n for n in tree() if n.text == 'parem_settings.json'))
    for i in range(3): time.sleep(0.7); shot(f'{tag}-imported-{i}')
    time.sleep(2)


def flat(values):
    f = lambda t, v: v if t == 'string' else v == 'true' if t == 'boolean' else sorted(v) if t == 'set' else round(float(v), 4) if t == 'float' else int(v)
    return {k: f(*v) for k, v in values.items()}


def against(name, file, got, unused=()):
    """Every value in the file must be in the preferences afterwards."""
    norm = lambda v: sorted(v) if isinstance(v, list) else round(v, 4) if isinstance(v, float) else v
    got = flat(got); bad = {k: (v, got.get(k)) for k, v in file.items() if k != '__parem_export_version' and norm(v) != got.get(k)}
    extra = {k: v for k, v in got.items() if k not in file}
    check(name, set(bad) <= set(unused), json.dumps(dict(different=bad, only_on_phone=extra), ensure_ascii=False))


def fresh(apk, tag):
    log(adb('uninstall', PKG)); time.sleep(3); install(apk); sh(f'appops set {PKG} GET_USAGE_STATS allow'); launch(); shot(f'{tag}-setup')
    if find('Not now'): tap('Not now')
    if find('Done'): tap('Done')
    set_home(); home(); shot(f'{tag}-fresh', dump=True)


def group():
    """The Settings topic that holds Export: its name comes from the screen."""
    settings(); n = find('Backup', exact=False); name = (n.text or n.desc).split('\n')[0]; home(); return [name]


def files():
    attempt(setup); attempt(fill, LEG.get('wallpaper', False)); attempt(add_shortcut)
    before = save_state('old'); f = export('from-old', *([] if KOTLIN else group()))
    fresh(NEW, 'new'); check('fresh new settings', None, json.dumps(flat(load()))); g = group()
    import_('new', *g); home(); time.sleep(2); shot('new-after-import', dump=True)
    against('old file in the new version', f, save_state('new'), {'WEATHER_ENABLED', 'DAILY_WALLPAPER', 'DAILY_WALLPAPER_URL', 'SCHEDULED_JOBS_STALE', 'APP_THEME'})
    jobs('new', ['2'])
    for fn in (folder, drawer, letters, appearance): attempt(fn, 'new')
    settings('Home screen'); tap('Status bar'); time.sleep(1); shot('new-bar-on')
    if LEG.get('space'):
        v = load(); v['SWIPE_LEFT_ACTION'] = ('int', '10'); store(v); home(); time.sleep(2); settings('Gestures'); shot('new-swipe-widgets'); home()
    f = export('from-new', *g); fresh(NEW, 'again'); import_('again', *g); home(); time.sleep(2); shot('again-after-import', dump=True)
    against('new file in the new version', f, save_state('again'), {'SCHEDULED_JOBS_STALE'}); jobs('again', ['2'])
    fresh(OLD, 'back'); old_group = [] if KOTLIN else group()
    import_('back', *old_group); home(); time.sleep(2); shot('back-after-import', dump=True)
    against('new file in the old version', f, save_state('back'), {'SCHEDULED_JOBS_STALE'}); jobs('back')


# ---- a full Home, before and after the update ----
NAMES = ['Alpha', 'Bravo', 'Charlie', 'Delta', 'Echo', 'Foxtrot', 'Golf', 'Hotel']
FULL = {}


def eight():
    out = {'HOME_APPS_NUM': ('int', '8'), 'HOME_ALIGNMENT': ('int', '8388611'), 'DATE_TIME_VISIBILITY': ('int', '1'), 'TEXT_SIZE_SCALE': ('float', '1.0'),
           'HIDE_SET_DEFAULT_LAUNCHER': ('boolean', 'true'), 'HOME_GUIDANCE_SWIPE': ('boolean', 'false'), 'HOME_GUIDANCE_LONG_PRESS': ('boolean', 'false')}
    for i, n in enumerate(NAMES, 1):
        out |= {f'APP_NAME_{i}': ('string', n), f'APP_PACKAGE_{i}': ('string', 'lab.notes'), f'APP_ACTIVITY_CLASS_NAME_{i}': ('string', 'lab.notes.Main'), f'APP_USER_{i}': ('string', 'UserHandle{0}')}
    return out


def slots(nodes): return {n.text: n.box for n in nodes if n.pkg.startswith('com.parem.launcher') and n.text in NAMES}


def look_at(tag, count=None):
    home(); time.sleep(1.2); n = tree(); shot(tag); s = slots(n)
    held = next((x for x in n if 'Held notif' in x.text), None); date = next((x for x in n if re.search(r'\d+%$|^\w{3}, \w+ \w+', x.text)), None)
    where_ = None if not held else 'beside the date' if date and abs(held.centre[1] - date.centre[1]) < 30 else 'own line'
    note = next((x.text for x in n if 'apps fit' in x.text), None)
    log(tag, list(s), held, where_, note); return dict(slots=s, held=held, where=where_, note=note, date=date and (date.text, date.box))


def scenario(name, extra, width=None, font=1.0):
    r = adb('install', '-r', '-d', OLD, timeout=180); time.sleep(1.5)
    if 'Success' not in r: check(name + ' old version', False, r); return
    v = dict(FULL); v.update(extra)
    if 'WIDGET' in name.upper(): v['WIDGET_SPACE_IDS'] = ('string', '')
    else:
        for k in [k for k in v if 'WIDGET' in k]: v.pop(k)
    sh(f'wm size {width}' if width else 'wm size reset'); sh(f'settings put system font_scale {font}'); time.sleep(2)
    store(v); home(); time.sleep(3); a = look_at(name + ' old')
    r = adb('install', '-r', '-d', NEW, timeout=180); time.sleep(2); home(); time.sleep(3.5); b = look_at(name + ' new')
    post('Extra', 7); time.sleep(2); c = look_at(name + ' new held')
    if c['held'] and c['held'].text.strip()[-1:].isdigit():
        tap(c['held'], scroll=False); time.sleep(1.2); shot(name + ' quiet list'); listed = bool(find('Quiet list')); check(f'{name}: the count opens the list', listed, texts(pkg=PKG)[:6])
        if find('Dismiss all'): tap('Dismiss all', scroll=False); time.sleep(1)
        y = find('Confirm') or find('Dismiss')
        if y: tap(y, scroll=False)
        key('BACK')
    else: check(f'{name}: count shown', False, texts(pkg=PKG)[:12])
    d = look_at(name + ' new nothing held'); post('Extra again', 8); time.sleep(2); e = look_at(name + ' new one held')
    lost = [k for k in a['slots'] if k not in b['slots']]
    check(f'{name}: no shortcut disappears', not lost and bool(a['slots']), dict(old=len(a['slots']), new=len(b['slots']), lost=lost, note=b['note']))
    moved = [t for t, x in (('held', c), ('dismissed', d), ('one held', e)) if x['slots'] != b['slots']]
    check(f'{name}: nothing moves', not moved, dict(moved=moved, new=b['slots'], held=c['slots'], none=d['slots']) if moved else '')
    check(f'{name}: count', None, dict(first=str(b['held']), held=str(c['held']), where=c['where'], none=str(d['held']), one=str(e['held']), date=c['date'], older=a['date']))


def full():
    global FULL
    setup(); attempt(add_widget); attempt(quiet_on); FULL = load(); FULL.update(eight())
    check('widget there', None, {k: v for k, v in FULL.items() if 'WIDGET' in k}); wide = LEG.get('profile')
    i = lambda v: ('int', str(v)); off, centre = {'DATE_TIME_VISIBILITY': i(0)}, {'HOME_ALIGNMENT': i(17)}
    todo = [('widget', {}, None, 1.0), ('widget centred', centre, None, 1.0), ('widget clock off', off, None, 1.0), ('widget large', {}, None, 1.3),
            ('eight', {}, None, 1.0), ('eight clock off large', off, None, 1.5), ('eight large', {}, None, 1.5)]
    todo += [('eight landscape date only', {'DATE_TIME_VISIBILITY': i(2)}, None, 1.0)] if wide else [('eight short', {}, '1080x1780', 1.0), ('eight short centred', centre, '1080x1700', 1.0), ('eight short clock off', off, '1080x1500', 1.0)]
    todo = [t for t in todo if t[0].startswith(LEG.get('only', ''))]
    for t in todo: attempt(lambda *a: scenario(*a), *t)
    sh('wm size reset; settings put system font_scale 1.0')


# ---- every window height, the new build beside 7.1.3 ----
def sweep():
    """The debug build has its own package, so both see the same screen."""
    global PKG
    seen = {}; new, old = 'com.parem.launcher.debug', 'com.parem.launcher'
    adb('uninstall', old); install(APK); install('apk/v713.apk')
    def on(p):
        global PKG
        PKG = p; globals()['DATA'] = f'/data/data/{p}'; globals()['MAIN'] = 'com.parem.launcher.xml'
    def bring(p): sh(f'am start -W -a android.intent.action.MAIN -c android.intent.category.LAUNCHER -n {p}/{ACTIVITY}'); time.sleep(1.6)
    for p in (new, old):
        on(p); bring(p); tap('Not now', scroll=False); tap('Done', scroll=False); v = load(); v.update(eight()); v['HOME_ALIGNMENT'] = ('int', str(LEG.get('align', 8388611))); v['DATE_TIME_VISIBILITY'] = ('int', str(LEG.get('date', 1))); store(v)
    sh(f'pm enable {new}/com.parem.launcher.helper.notifications.QuietNotificationListener; cmd notification allow_listener {new}/com.parem.launcher.helper.notifications.QuietNotificationListener')
    sh(f"settings put system font_scale {LEG.get('font', 1.0)}")
    heights = list(range(1300, 2401, 50))
    def pass_(tag, p):
        for h in heights:
            sh(f'wm size 1080x{h}'); time.sleep(1.2); bring(p); n = tree(); shot(f'{tag} {h}'); held = next((x for x in n if 'Held notif' in x.text), None)
            seen[tag, h] = (slots(n), held and (held.text, held.box))
    pass_('old', old); pass_('new', new); post('Sweep', 1); pass_('held', new)
    rows = []
    for h in heights:
        a, b, c = (seen[t, h][0] for t in ('old', 'new', 'held')); rows.append((h, len(a), len(b), len(c), seen['held', h][1]))
        if len(b) < len(a) or b != c: check(f'height {h}', False, dict(old=list(a), new=list(b), held=list(c), moved=[k for k in b if b[k] != c.get(k)]))
    check('sweep', None, rows); sh('wm size reset; settings put system font_scale 1.0')


# ---- coming back to Home: time, draws and rebuilt views ----
def views():
    """Object identity of every view on Home. New numbers mean Home was built again."""
    d = sh(f'dumpsys activity {PKG}/{ACTIVITY}').split('View Hierarchy:')[-1].split('Looper')[0]
    return re.findall(r'([\w.$]+\{\w+) ', d)


def drawn():
    g = sh(f'dumpsys gfxinfo {PKG}'); f = lambda r: (re.search(r, g) or [0, '-1'])[1]
    return int(f(r'Total frames rendered: (\d+)')), int(f(r'50th percentile: (\d+)')), int(f(r'90th percentile: (\d+)'))


def returns(tag, n=14):
    sh('am start -W -a android.settings.SETTINGS'); time.sleep(1); home(); time.sleep(4); a = views(); times, frames = [], []
    for _ in range(n):
        sh('am start -W -a android.settings.SETTINGS'); time.sleep(.9); sh(f'dumpsys gfxinfo {PKG} reset')
        r = sh('am start -W -a android.intent.action.MAIN -c android.intent.category.HOME'); m = re.search(r'TotalTime: (\d+)', r); times.append(int(m[1]) if m else -1)
        time.sleep(1.3); frames.append(drawn()[0])
    b = views(); sh(f'dumpsys gfxinfo {PKG} reset'); time.sleep(6); idle = drawn()[0]
    med = lambda v: sorted(v)[len(v) // 2]
    log(tag, times, frames); return dict(tag=tag, time=med(times), frames=med(frames), times=times, all_frames=frames, idle=idle, views=len(a), kept=len(set(a) & set(b)))


def film(tag):
    rec = subprocess.Popen(['adb', 'shell', 'screenrecord --time-limit 14 --bit-rate 8000000 /data/local/tmp/r.mp4']); time.sleep(1)
    for _ in range(4): sh('am start -a android.settings.SETTINGS'); time.sleep(1.3); key('HOME'); time.sleep(.9)
    rec.wait(); adb('pull', '/data/local/tmp/r.mp4', OUT / (shot(tag) + '.mp4'))


def coming_back():
    setup(); v = load(); v.update(eight()); v['APP_THEME'] = ('int', '1'); store(v); attempt(quiet_on); home()
    out = []
    for turn in range(2):
        for name, apk in (('7.1.3', 'apk/v713.apk'), ('new', NEW)):
            adb('install', '-r', '-d', apk, timeout=180); sh(f'cmd package compile -m speed -f {PKG}', timeout=180); home(); time.sleep(8)
            if turn == 0: shot(name + ' home', dump=True); film(name + ' film')
            r = returns(f'{name} {turn}'); out.append(r); check(f'returns {name} {turn}', r['kept'] == r['views'], json.dumps(r))
            if name == 'new': post(f'Again {turn}', 20 + turn); out.append(returns(f'{name} {turn} more held')); check(f'returns {name} {turn} after another held', None, json.dumps(out[-1]))


main({'return': [begin, coming_back], 'full': [begin, full], 'sweep': [begin, sweep],
      'upgrade': [begin, upgrade], 'files': [begin, files], 'bars': [begin, bars]})
