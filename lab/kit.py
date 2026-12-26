import json, os
if json.loads(os.environ.get('LEG_JSON', '{}')).get('release'): os.environ['LAB_PKG'] = 'com.parem.launcher'
from lab import *
from datetime import datetime, timedelta, timezone
from zoneinfo import ZoneInfo

API = LEG.get('api', 34)
PREFS = f'/data/data/{PKG}/shared_prefs/com.parem.launcher.xml'
TAL, NY = 'Europe/Tallinn', 'America/New_York'
STATE = dict(zone=TAL)
t0 = time.time()


def say(*a): log(f'[{time.time() - t0:5.0f}s]', *a)


def epoch(): return int(sh('date +%s').split()[-1])


def local(t=None): return datetime.fromtimestamp(epoch() if t is None else t, ZoneInfo(STATE['zone']))


def zone(name):
    sh(f'cmd alarm set-timezone {name}')
    if sh('getprop persist.sys.timezone') != name: sh(f'service call alarm 3 s16 {name}')
    STATE['zone'] = name; time.sleep(1)
    got = sh('getprop persist.sys.timezone')
    if got != name: check('time zone was set', False, got)


def clock(y, mo, d, h=0, m=0, s=0, fold=0):
    """Move the device clock to this wall time in the present zone."""
    t = datetime(y, mo, d, h, m, s, tzinfo=ZoneInfo(STATE['zone']), fold=fold)
    set_epoch(t.timestamp())


def set_epoch(t):
    u = datetime.fromtimestamp(int(t), timezone.utc)
    sh(f'date -u {u:%m%d%H%M%Y.%S}'); time.sleep(1.2)
    if abs(epoch() - t) > 8: check('clock was set', False, f'{epoch()} wanted {t}')
    say('clock', local().strftime('%a %d %b %Y %H:%M:%S %Z'))


def until(h, m, s=1):
    """Wait for this wall time, at most a few minutes ahead."""
    now = local(); goal = now.replace(hour=h, minute=m, second=s)
    if goal < now - timedelta(hours=1): goal += timedelta(days=1)
    left = (goal - now).total_seconds()
    if left > 0: time.sleep(left)


def setprefs(**kv):
    """Edit the settings file with the app stopped behind another app."""
    sh('am start -W -a android.settings.SETTINGS'); time.sleep(0.8)
    sh(f'am force-stop {PKG}'); time.sleep(0.6)
    root = ET.fromstring(sh(f'cat {PREFS}').encode())
    for k, v in kv.items():
        for e in [e for e in root if e.get('name') == k]: root.remove(e)
        if v is None: continue
        if isinstance(v, bool): ET.SubElement(root, 'boolean', name=k, value=str(v).lower())
        elif isinstance(v, tuple): ET.SubElement(root, 'long', name=k, value=str(v[0]))
        elif isinstance(v, int): ET.SubElement(root, 'int', name=k, value=str(v))
        else: ET.SubElement(root, 'string', name=k).text = v
    pathlib.Path('p.xml').write_bytes(b"<?xml version='1.0' encoding='utf-8' standalone='yes' ?>\n" + ET.tostring(root))
    adb('push', 'p.xml', '/data/local/tmp/p.xml'); sh(f'cat /data/local/tmp/p.xml > {PREFS}')
    home(); time.sleep(1.5)


def pref(name):
    try: root = ET.fromstring(sh(f'cat {PREFS}').encode())
    except ET.ParseError: return None
    for e in root:
        if e.get('name') == name: return e.get('value') if e.get('value') is not None else (e.text or '')


def home():
    key('HOME'); time.sleep(0.8)
    for _ in range(3):
        if PKG in top(): return
        key('HOME'); time.sleep(1.5)


def seen(nodes=None):
    """What Home says: time, date line, screen time."""
    n = [x for x in (tree() if nodes is None else nodes) if x.pkg == PKG]
    r = dict(time='', date='', usage=None)
    for x in n:
        if x.desc.startswith('Screen time today'): r['usage'] = f'{x.text} ({x.desc[19:]})'
        elif not r['time'] and re.fullmatch(r'\d?\d:\d\d', x.text): r['time'] = x.text
        elif not r['date'] and re.match(r'\w{3}, \d', x.text): r['date'] = x.text
    return r


def minutes(text):
    """Minutes in '1h 5m', '12m', '<1m' and similar."""
    if not text: return None
    h = re.search(r'(\d+)\s*h', text); m = re.search(r'(\d+)\s*m', text)
    if '<' in text or 'under' in text.lower(): return 0
    return (int(h.group(1)) if h else 0) * 60 + (int(m.group(1)) if m else 0)


APPS = [('com.google.android.deskclock', 'com.android.deskclock.DeskClock'), ('com.android.deskclock', 'com.android.deskclock.DeskClock')]


def first(apk):
    install(build(apk)); launch(); tap('Not now'); tap('Done'); set_home(); key('HOME'); time.sleep(1)


def ready():
    """Finished Home, root, manual time, one shortcut to Clock."""
    check('root', root()); boot_ready()
    sh('settings put global auto_time 0; settings put global auto_time_zone 0; settings put system time_12_24 24')
    zone(TAL); finish_setup() if not LEG.get('apk') else first(LEG['apk'])
    pkgs = sh('pm list packages'); p = next((a for a in APPS if a[0] + '\n' in pkgs + '\n'), None)
    act = sh(f'cmd package resolve-activity --brief -a android.intent.action.MAIN -c android.intent.category.LAUNCHER {p[0]}').split('\n')[-1]
    STATE.update(app=p[0], act=act.split('/')[1])
    cls = STATE['act'] if not STATE['act'].startswith('.') else p[0] + STATE['act']
    sh(f'appops set {PKG} GET_USAGE_STATS allow')
    setprefs(APP_NAME_1='Clock', APP_PACKAGE_1=p[0], APP_ACTIVITY_CLASS_NAME_1=cls, APP_USER_1='UserHandle{0}', STATUS_BAR=True)
    n = wait('Clock'); shot('ready', dump=True)
    check('ready', bool(n), f'{act} {top()} {seen()}')
    STATE['xy'] = n.centre if n else None


def front(): return sh('dumpsys activity activities | grep -m1 -E "mResumedActivity|topResumedActivity|ResumedActivity"')


def opens(name, want, back=True):
    """Tap Clock on Home. want: whether it should open."""
    if PKG not in front(): home()
    n = find('Clock')
    if n: STATE['xy'] = n.centre
    sh('input tap %d %d' % STATE['xy']); time.sleep(1.1)
    stem = shot(name); f = front(); got = STATE['app'] in f
    check(name, got == want, f'{"opened" if got else "stayed"} at {local():%a %H:%M:%S %Z} [{stem}]')
    if back and got: home()
    time.sleep(0.4)
    return got


def focus_status(name=None):
    """The Focus line in Home's menu, or '' when Focus is off."""
    if PKG not in front(): home()
    home_menu(); nodes = tree()
    if name: shot(name)
    key('BACK'); time.sleep(0.4)
    n = next((x for x in nodes if x.pkg == PKG and 'Focus' in (x.text + x.desc)), None)
    t = [x.text for x in nodes if x.pkg == PKG and x.text and ('emaining' in x.text or 'cheduled' in x.text or 'disabled' in x.text)]
    return ' / '.join(t) or (n.text or n.desc if n else 'menu not open')


def log_time(tag):
    r = sh('logcat -d -s UsageStatsService:* UserUsageStatsService:* | tail -5'); say(tag, r[-600:])
