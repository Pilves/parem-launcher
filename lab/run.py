from lab import *

FILE = 'shared_prefs/com.parem.launcher.xml'
API = LEG.get('api', 0)
USERS = {}


# ---- device ----
def put(name, user=0, *flags):
    """Install a marker app for one user only."""
    r = adb('install', '-t', '-r', '--user', user, *flags, build(f'lab-{name}.apk'), timeout=120)
    if 'Success' not in r: check(f'install {name} for {user}', False, r)


def also(name, user):
    r = sh(f'pm install-existing --user {user} lab.{name}')
    if 'installed for user' not in r: check(f'{name} for user {user}', False, r)


def prof(*args):
    return sh('su 1000 env CLASSPATH=/data/local/tmp/prof.jar app_process / lab.Prof ' + ' '.join(map(str, args)))


def quiet(kind, on):
    r = prof('quiet', USERS[kind], 'on' if on else 'off'); time.sleep(3)
    check(f'{kind} paused={on}', None, r); return r


def ready():
    """Root for user commands, more users than the image allows, marker apps."""
    if not root(): check('root', False, sh('id'))
    sh('setprop fw.max_users 10; setprop persist.sys.max_profiles 10')
    adb('push', str(next(pathlib.Path('apk').rglob('prof.jar'))), '/data/local/tmp/prof.jar'); sh('chmod 644 /data/local/tmp/prof.jar')
    for _ in range(4):
        if not find("isn't responding", exact=False): break
        tap('Close app'); time.sleep(3)
    check('android', None, sh('getprop ro.build.version.release') + ' ' + sh('getprop ro.build.fingerprint'))
    finish_setup()


def create(kind):
    t = {'work': '--managed', 'clone': '--user-type android.os.usertype.profile.CLONE',
         'private': '--user-type android.os.usertype.profile.PRIVATE'}[kind]
    r = sh(f'pm create-user --profileOf 0 {t} lab{kind}')
    m = re.search(r'id (\d+)', r)
    check(f'create {kind}', bool(m), r)
    if not m: raise AssertionError(r)
    u = USERS[kind] = int(m.group(1))
    check(f'start {kind}', None, sh(f'am start-user -w {u}', timeout=120)); time.sleep(3)
    return u


# ---- preferences ----
def pref_all():
    try: return {e.get('name'): e.get('value') if e.get('value') is not None else (e.text or [c.text for c in e] or '') for e in ET.fromstring(sh(f'run-as {PKG} cat {FILE}'))}
    except ET.ParseError: return {}


def seed(values):
    """Write preferences while Parem is stopped, then show Home again."""
    sh('am start -W -a android.settings.SETTINGS'); time.sleep(1)
    r = ET.fromstring(sh(f'run-as {PKG} cat {FILE}'))
    for k, v in values.items():
        for e in [e for e in r if e.get('name') == k]: r.remove(e)
        if isinstance(v, bool): ET.SubElement(r, 'boolean', name=k, value=str(v).lower())
        elif isinstance(v, int): ET.SubElement(r, 'int', name=k, value=str(v))
        else: ET.SubElement(r, 'string', name=k).text = v
    data = b"<?xml version='1.0' encoding='utf-8' standalone='yes' ?>\n" + ET.tostring(r, encoding='utf-8')
    adb('shell', f"am force-stop {PKG} </dev/null; run-as {PKG} sh -c 'cat > {FILE}'; am force-stop {PKG} </dev/null", data=data)
    time.sleep(1); go_home(); time.sleep(1)
    now = pref_all(); lost = [k for k in values if k not in now]
    if lost: check('seed lost', False, lost)


def link(app, user=0, name=None):
    return dict(appName=name or f'Lab {app.title()}', packageName=f'lab.{app}', activityClassName='lab.Main', userString=f'UserHandle{{{user}}}')


def slot(n, app, user=0, name=None):
    l = link(app, user, name)
    return {f'APP_NAME_{n}': l['appName'], f'APP_PACKAGE_{n}': l['packageName'], f'APP_ACTIVITY_CLASS_NAME_{n}': 'lab.Main', f'APP_USER_{n}': l['userString'], f'APP_URL_{n}': ''}


def swipe_to(side, app, user=0):
    l = link(app, user)
    return {f'SWIPE_{side}_ACTION': 0, f'APP_NAME_SWIPE_{side}': l['appName'], f'APP_PACKAGE_SWIPE_{side}': l['packageName'],
            f'APP_ACTIVITY_CLASS_NAME_SWIPE_{side}': 'lab.Main', f'APP_USER_SWIPE_{side}': l['userString']}


# ---- Parem ----
def go_home():
    key('HOME'); time.sleep(0.8); key('HOME'); time.sleep(0.6)


def rows(nodes=None):
    """The full-width rows of Parem's list, as (what is read out, node)."""
    nodes = tree() if nodes is None else nodes
    box = next((n.box for n in nodes if n.pkg == PKG and n.cls == 'ListView'), None)
    if not box: return []
    return [(n.desc or n.text, n) for n in nodes if n.pkg == PKG and n.cls in ('LinearLayout', 'TextView')
            and n.box[0] == box[0] and n.box[2] == box[2] and n.box[1] >= box[1] and (n.desc or n.text)]


def drawer(q=None):
    go_home(); swipe(0.5, 0.75, 0.5, 0.3); time.sleep(1)
    if q: type_text(q); time.sleep(0.9)


def seen(name, dump=False):
    """Screenshot plus the rows as TalkBack reads them."""
    nodes = tree(); r = [t for t, _ in rows(nodes)]
    stem = shot(name)
    if dump: (OUT / (stem + '.txt')).write_text('\n'.join(f"{n.pkg} {n.cls} {n['bounds']} click={n['clickable']} chk={n['checked']} text={n.text!r} desc={n.desc!r}" for n in nodes))
    check(name, None, r or texts(nodes)[:30]); return r


def pick(*words, no=()):
    """The row whose text holds all words and none of no."""
    for _ in range(5):
        for t, n in rows():
            if all(w in t for w in words) and not any(w in t for w in no): return n
        time.sleep(1)
    shot('no row ' + '-'.join(words)); raise AssertionError(f'no row {words}: {[t for t, _ in rows()]}')


def opened():
    """What is in front: our marker app says which copy it is."""
    time.sleep(0.8); n = tree()
    t = next((x.text for x in n if x.text.startswith('Opened lab.')), None)
    return t or f'{top()} :: ' + ' / '.join(texts(n))[:260]


def toast_after(name, action):
    action(); s = shot(name); check(name, None, opened()); return s


def menu(node, name):
    hold(node); time.sleep(0.6); t = texts(pkg=PKG); shot(name); check(name, None, t); return t


def home_rows():
    skip = re.compile(r'^\d+:\d+$')
    return [t for t in texts(pkg=PKG) if not skip.match(t)]


# ================================================================ work profile
W, NW = 'Work profile', ('Work profile',)


def work_make():
    ready()
    for a in ('note', 'memo', 'extra'): put(a)
    go_home(); u = create('work')
    also('note', u); also('memo', u); also('extra', u); sh('pm uninstall --user 0 lab.extra'); time.sleep(2)
    check('packages in work', None, sh(f'pm list packages --user {u} lab'))
    sh(f'appops set {PKG} GET_USAGE_STATS allow')


def work_list():
    drawer(); seen('drawer with work', True)
    drawer('lab'); r = seen('search lab', True)
    check('work copies marked', sum('Work profile' in t for t in r) == 3, r)
    tap(pick('Lab Note', W)); check('work copy opens', 'as user 0' not in opened() and 'Opened' in opened(), opened()); shot('work note open')
    drawer('lab'); tap(pick('Lab Note', no=NW)); check('personal copy opens', 'as user 0' in opened(), opened())
    drawer('extra'); time.sleep(1); check('work-only app opens as single match', None, opened()); shot('extra single')


def work_menus():
    drawer('lab'); menu(pick('Lab Note', W), 'work menu'); key('BACK')
    drawer('lab'); menu(pick('Lab Note', no=NW), 'personal menu')
    tap('Rename'); shot('rename'); f = next((n for n in tree() if n.cls == 'EditText' and n.pkg == PKG and n.text.startswith('Lab')), None)
    check('rename field', None, f); key('MOVE_END'); [key('DEL') for _ in range(9)]; type_text('Diary'); tap('Save'); time.sleep(0.6)
    drawer('lab'); seen('after rename lab'); drawer('diar'); time.sleep(1); check('renamed single match', None, opened())
    drawer('note'); time.sleep(1); check('note after rename', None, opened()); shot('note after rename')


def work_rules():
    drawer('lab'); hold(pick('Lab Memo', no=NW)); tap('Calm'); time.sleep(0.5); shot('calm menu'); tap('Mindful pause'); time.sleep(0.6)
    drawer('lab'); tap(pick('Lab Memo', W)); time.sleep(1); shot('work memo pause'); check('pause on work copy', None, opened())
    time.sleep(5.5); n = find('Open Lab Memo')
    if n: tap(n)
    check('after pause', None, opened())
    drawer('lab'); hold(pick('Lab Memo', no=NW)); tap('Calm'); tap('Time limit'); time.sleep(0.6); shot('limit sheet'); check('limit sheet', None, texts(pkg=PKG))
    go_home(); check('rules', None, {k: v for k, v in pref_all().items() if k in ('BAD_HABIT_APPS', 'MINDFUL_PAUSE_APPS', 'OPEN_COUNTS') or k.startswith('RENAME')})


def work_hide():
    drawer('lab'); hold(pick('Lab Note', W)); tap('Hide from app list'); shot('work hidden toast'); time.sleep(1)
    drawer('lab'); r = seen('work note hidden')
    check('only the work copy is hidden', not any('Note' in t and W in t for t in r), r)
    go_home(); home_menu(); tap('Settings'); time.sleep(0.6); tap('App list & search'); time.sleep(0.6); shot('list settings'); check('list settings', None, texts(pkg=PKG))
    tap('Hidden apps'); time.sleep(0.8); seen('hidden apps', True)
    try:
        hold(pick('Lab Note')); time.sleep(0.5); shot('hidden menu'); check('hidden menu', None, texts(pkg=PKG)); tap('Show in app list'); time.sleep(0.8); seen('hidden apps after show')
    except AssertionError as e: check('hidden list', False, e)


# ---------------------------------------------------------------- paused work, shortcuts, removal
def add_shortcut(q, *words, no=()):
    go_home(); tap('Add shortcut', scroll=False); time.sleep(0.5); tap('App'); time.sleep(1)
    type_text(q); time.sleep(0.9); shot('picker ' + q); check('picker ' + q, None, [t for t, _ in rows()])
    tap(pick(*words, no=no)); time.sleep(1)


def paused_make():
    work_make()
    add_shortcut('lab', 'Lab Note', W); add_shortcut('lab', 'Lab Note', no=NW); add_shortcut('lab', 'Lab Extra')
    go_home(); check('home', None, home_rows()); shot('home with work shortcut', True)
    tap('Lab Note', scroll=False); check('first shortcut', None, opened())
    go_home(); seed({**swipe_to('LEFT', 'note', USERS['work']), **swipe_to('RIGHT', 'memo', USERS['work']), 'SHOW_ICONS': True})
    time.sleep(1); shot('home icons'); drawer('lab'); time.sleep(1); seen('drawer icons')
    go_home(); swipe(0.8, 0.45, 0.2, 0.45); check('swipe left to work', None, opened())


def paused_use():
    quiet('work', True); go_home(); time.sleep(1); shot('home while paused', True); check('home while paused', None, home_rows())
    tap('Lab Extra', scroll=False); time.sleep(1.5); shot('paused shortcut', True); check('paused shortcut', None, opened())
    key('BACK'); time.sleep(0.8); go_home(); swipe(0.8, 0.45, 0.2, 0.45); time.sleep(1.5); shot('paused swipe'); check('paused swipe', None, opened())
    key('BACK'); drawer('lab'); time.sleep(0.6); seen('drawer while paused', True)
    menu(pick('Lab Memo', W), 'menu while paused'); tap('App info'); time.sleep(1.5); shot('app info paused'); check('app info paused', None, opened())
    drawer('lab'); tap(pick('Lab Memo', W)); time.sleep(1.5); shot('paused from drawer'); check('paused from drawer', None, opened())
    n = next((n for n in tree() if n.clickable and n.text.lower() in ('unpause', 'turn on', 'turn on work apps')), None)
    if n: tap(n); time.sleep(5); shot('after unpause'); check('after unpause', None, opened() + ' | ' + prof('state', USERS['work']))
    go_home(); time.sleep(1); check('home after unpause', None, home_rows()); shot('home after unpause'); check('counts', None, pref_all().get('OPEN_COUNTS'))


def paused_remove():
    if 'true' in prof('state', USERS['work']): quiet('work', False)
    seed({**slot(3, 'memo', 0)}); check('home before uninstall', None, home_rows())
    drawer('lab'); hold(pick('Lab Memo', no=NW)); tap('Manage app'); shot('manage'); tap('Uninstall'); time.sleep(2); shot('uninstall dialog'); check('uninstall dialog', None, texts())
    tap('OK'); time.sleep(3); check('memo in user 0', None, sh('pm list packages --user 0 lab.memo') or 'gone')
    go_home(); time.sleep(1.5); r = home_rows(); shot('home after uninstall with work profile'); check('uninstalled app leaves Home with a work profile', 'Lab Memo' not in r, r)
    if 'Lab Memo' in r: tap('Lab Memo', scroll=False); shot('dead shortcut tapped'); check('dead shortcut', None, opened())
    go_home(); check('remove work', None, sh(f"pm remove-user {USERS['work']}")); time.sleep(4)
    check('home after removing work', None, home_rows()); shot('home after removing work')
    drawer('lab'); r = seen('drawer after removing work'); check('work rows gone', not any(W in t for t in r), r)
    if any(W in t for t in r):
        tap(pick('Lab Extra', W)); shot('stale row tapped'); check('stale row tapped', None, opened()); time.sleep(12); drawer('lab'); seen('drawer 15 s later')
        sh('am start -W -a android.settings.SETTINGS'); time.sleep(3); drawer('lab'); r = seen('drawer after Settings and Home'); check('work rows gone later', not any(W in t for t in r), r)
        hold(pick('Lab Extra', W)); time.sleep(0.6); shot('stale menu'); tap('App info'); shot('stale app info'); check('stale app info', None, opened())
        sh('am start -W -a android.settings.SETTINGS'); sh(f'am force-stop {PKG}'); time.sleep(1); drawer('lab'); seen('drawer after a restart')
    go_home()
    if find('Lab Extra'): tap('Lab Extra', scroll=False); shot('removed work shortcut'); check('removed work shortcut', None, opened())
    go_home(); swipe(0.8, 0.45, 0.2, 0.45); shot('removed work swipe'); check('removed work swipe', None, opened()); check('counts', None, pref_all().get('OPEN_COUNTS'))


# ================================================================ clone
def clone_make():
    ready(); [put(a) for a in ('note', 'memo')]; go_home(); u = create('clone'); time.sleep(2)
    drawer('cal'); seen('new profile without installs'); also('note', u); also('memo', u); time.sleep(2)
    check('users', None, sh('pm list users'))
    drawer('lab'); r = seen('drawer with clone', True)
    check('clone listed', len([t for t in r if 'Lab' in t]) == 4, r)
    check('clone is not called a work app', not any(W in t for t in r), r)
    add_shortcut('lab', 'Lab Note', W); go_home(); check('home', None, home_rows())
    tap('Lab Note', scroll=False); check('clone shortcut opens', f'user {u}' in opened(), opened())
    go_home(); hold('Lab Note'); tap('Replace…'); time.sleep(0.5); tap('App'); time.sleep(1); shot('current clone'); t = texts(pkg=PKG)[:3]
    check('current line does not say work', not any(W in x for x in t), t)
    drawer('lab'); hold(pick('Lab Memo', W)); tap('Hide from app list'); time.sleep(1); drawer('lab'); seen('clone memo hidden')
    seed({**slot(2, 'memo')}); go_home(); sh('pm uninstall --user 0 lab.memo'); time.sleep(4); go_home(); time.sleep(1)
    r = home_rows(); shot('home after uninstall with clone'); check('uninstalled app leaves Home with a clone', 'Lab Memo' not in r, r)


def clone_widgets():
    go_home(); home_menu(); time.sleep(0.5); t = texts(pkg=PKG); check('home menu', None, t)
    tap(next(x for x in t if 'idget' in x)); time.sleep(1.5); shot('widgets'); check('widgets', None, texts(pkg=PKG)[:14])
    n = next((n for n in tree() if n.pkg == PKG and 'dd' in n.text and 'idget' in n.text), None)
    if n: tap(n); time.sleep(2); shot('widget picker'); check('widget picker', None, [t for t in texts(pkg=PKG) if '·' in t or 'idget' in t][:20])


def clone_and_work():
    u = create('work'); also('note', u); time.sleep(2)
    check('users', None, sh('pm list users'))
    seed({'SHOW_ICONS': True}); drawer('note'); time.sleep(1); r = seen('clone and work', True)
    check('clone and work are told apart', len(set(r)) == len(r), r)
    go_home(); check('remove clone', None, sh(f"pm remove-user {USERS['clone']}")); time.sleep(4); drawer('note'); r = seen('after clone removed'); check('clone row gone', len(r) == 2, r)


# ================================================================ restart with paused work apps
def windows(name):
    (OUT / f'windows-{name}.txt').write_text(sh('dumpsys window windows; dumpsys window displays; dumpsys activity activities; dumpsys SurfaceFlinger --list'))
    r = [l.strip()[:150] for l in sh('dumpsys window').split('\n') if 'mCurrentFocus' in l or 'mFocusedApp' in l]
    check('focus ' + name, None, r)


def shown(name):
    """Is anything of the home app really on the screen? Counts bright pixels in its text area."""
    stem = shot(name); raw = adb('exec-out', 'screencap', binary=True); w, h = size()
    data = raw[len(raw) - w * h * 4:]; n = sum(1 for y in range(int(h * .15) if TINY else int(h * .45), int(h * .3) if TINY else int(h * .7), 3) for x in range(0, w // 2, 3)
                                              if min(data[(y * w + x) * 4:(y * w + x) * 4 + 3]) > 150)
    check(name + ' is visible', n > 60, f'{n} bright points, {stem}'); return n > 60


TINY = LEG['name'].startswith('tiny')


def restart(how):
    """Restart while the system bars crash or the processor is busy, as on a slow start."""
    sh('setprop persist.logd.size 16M'); adb('logcat', '-c'); adb('reboot'); time.sleep(10); adb('wait-for-device', timeout=180)
    if how == 'busy': sh("su 0 sh -c 'for i in 1 2 3 4 5 6; do (timeout 45 sh -c \"while :; do :; done\") >/dev/null 2>&1 & done'")
    else: log('kill', sh(f"su 0 sh -c 'until pidof com.android.systemui; do sleep 0.2; done; sleep {how}; kill -9 $(pidof com.android.systemui)'", timeout=120))
    end = time.time() + 180
    while time.time() < end and sh('getprop sys.boot_completed') != '1': time.sleep(2)
    adb('logcat', '-G', '16M'); time.sleep(50); key('WAKEUP'); sh('wm dismiss-keyguard'); time.sleep(2)
    ok = shown(f'home after restart {how}')
    bad = sh('logcat -d -b all | grep -E "am_anr|am_crash|am_proc_died" | grep -i -E "systemui|parem|lab.home|launcher"')
    slow = sh('logcat -d | grep -E "Finish Transition" | grep -c -E "sent=(5[0-9]{3}|49[0-9]{2})"')
    check(f'failures {how}', None, f'slow transitions {slow} | {bad[:900]}')
    if not ok: windows(f'blank-{how}'); (OUT / f'surfaces-{how}.txt').write_text(sh('dumpsys SurfaceFlinger')); (OUT / f'logcat-{how}.txt').write_text(adb('logcat', '-d', timeout=120))
    go_home(); time.sleep(3); shown(f'home pressed {how}'); sh('am start -W -a android.settings.SETTINGS'); time.sleep(3); go_home(); time.sleep(3); shown(f'home after another app {how}'); check(f'in front {how}', None, opened())


def boot_walk():
    ready(); put('note'); go_home(); u = create('work'); also('note', u); time.sleep(2)
    if TINY: put('home'); check('tiny home', None, sh('cmd package set-home-activity lab.home/lab.Main'))
    else: seed({**slot(1, 'note', u), **slot(2, 'note'), 'SHOW_ICONS': True})
    quiet('work', True); go_home(); shown('before restart')
    for how in ('busy', 4, 10, 'busy'): restart(how)


# ================================================================ a profile is removed while another app is in front
def away_walk():
    ready(); put('note'); go_home(); u = create('work'); also('note', u); time.sleep(2)
    seed({**slot(1, 'note', u), **slot(2, 'note'), 'SHOW_ICONS': True}); drawer('note'); seen('before')
    sh('am start -W -a android.settings.SETTINGS'); time.sleep(2); check('remove work', None, sh(f'pm remove-user {u}')); time.sleep(8)
    go_home(); time.sleep(3); shot('home back'); drawer('note'); r = [t for t, _ in rows()]; check('work row gone after coming back', not any(W in t for t in r), r); shot('list back')
    time.sleep(60); drawer('note'); time.sleep(1); r = [t for t, _ in rows()]; check('work row gone after a minute', not any(W in t for t in r), r or opened()); shot('list a minute later')
    go_home(); tap('Lab Note', scroll=False); s = shot('removed copy tapped'); check('removed copy tapped', None, opened() + ' ' + s); check('counts', None, pref_all().get('OPEN_COUNTS'))
    put('memo'); time.sleep(4); go_home(); drawer('note'); time.sleep(1); check('list after the next install', None, [t for t, _ in rows()] or opened())


# ================================================================ private space
P = 'Private space'


def private_make():
    ready(); [put(a) for a in ('note', 'memo', 'extra')]
    check('pin', None, sh('locksettings set-pin 1234')); go_home()
    u = create('private'); also('note', u); also('extra', u); sh('pm uninstall --user 0 lab.extra'); time.sleep(2)
    check('users', None, sh('pm list users')); check('private state', None, prof('state', u))
    drawer('lab'); seen('private unlocked search lab', True); drawer('private'); time.sleep(0.6); seen('search private unlocked', True)


def pin(cancel=False):
    """Answer or leave Android's own PIN question."""
    time.sleep(2.5); shot('pin question'); check('pin question', None, opened())
    if PKG in top(): return check('PIN asked', False, top())
    if cancel: key('BACK'); key('BACK') if PKG not in top() else None; time.sleep(1.5); return
    type_text('1234'); key('ENTER'); time.sleep(4)


def space(action=''):
    for _ in range(5):
        n = next((n for t, n in rows() if t.startswith(f'{P} · {action}')), None)
        if n: return n
        time.sleep(1)
    raise AssertionError(f'no {P} {action}: {[t for t, _ in rows()]}')


def scroll_end():
    for _ in range(9): swipe(0.5, 0.55, 0.5, 0.15, 150)
    time.sleep(0.8)


def private_use():
    u = USERS['private']; go_home(); drawer(); key('BACK'); drawer(); scroll_end(); seen('end of list unlocked', True)
    drawer('lab'); tap(pick('Lab Note', P)); check('private copy opens', None, opened())
    drawer('lab'); hold(pick('Lab Note', P)); time.sleep(1.5); shot('hold private'); check('hold private', None, opened())
    go_home(); check('counts', None, pref_all().get('OPEN_COUNTS'))
    tap('Add shortcut', scroll=False); time.sleep(0.5); tap('App'); time.sleep(1); type_text('lab'); time.sleep(0.9); r = seen('picker with private'); check('private not offered on Home', not any(P in t or 'Extra' in t for t in r), r)
    drawer('private'); tap(space()); time.sleep(1); shot('space opened from search'); tap(space('Lock')); time.sleep(3); shot('after lock'); check('locked by header', 'true' in prof('state', u), prof('state', u)); seen('list after lock', True)
    drawer('lab'); r = seen('locked search lab'); check('no private apps while locked', not any(P in t or 'Extra' in t for t in r), r)
    drawer('extra'); r = seen('locked search extra'); check('private-only app stays unknown', not any('Extra' in t for t in r), r)


def private_unlock():
    u = USERS['private']; drawer('private'); r = seen('locked search private', True)
    tap(space('Unlock')); pin(True); shot('PIN refused'); check('PIN refused', None, opened())
    drawer('private'); tap(space('Unlock')); pin(); check('unlocked by PIN', 'false' in prof('state', u), prof('state', u)); shot('after unlock'); seen('list after unlock', True)
    drawer('lab'); seen('unlocked again')


def private_uninstall():
    """An app leaves the phone while a private space exists."""
    seed({**slot(1, 'memo')}); check('home with memo', None, home_rows()); go_home(); sh('pm uninstall lab.memo'); time.sleep(4); go_home(); time.sleep(1)
    r = home_rows(); shot('home after uninstall with private space'); check('uninstalled app leaves Home with a private space', 'Lab Memo' not in r, r)


def private_remove():
    u = USERS['private']; go_home(); check('remove private', None, sh(f'pm remove-user {u}')); time.sleep(5)
    drawer('private'); r = seen('private after removal'); check('entry gone with the private space', not any(t.startswith(P) for t in r), r)
    drawer('lab'); seen('lab after removal')


def private_hidden():
    u = USERS['private']; drawer('lab'); hold(pick('Lab Note', P)); time.sleep(1.5); go_home()
    drawer('lab'); quiet('private', True); shot('locked from outside'); r = seen('locked from outside rows'); check('outside lock clears private rows', not any(P in t or 'Extra' in t for t in r), r)
    sh('settings put --user 0 secure hide_privatespace_entry_point 1'); time.sleep(1)
    for q in (None, 'p', 'private', 'private space', 'extra'):
        drawer(q); 
        if not q: scroll_end()
        r = seen(f'hidden entry {q}', q == 'private'); check(f'no trace of the hidden space: {q}', not any(t.startswith(P) or 'Extra' in t for t in r), r)
    sh('settings put --user 0 secure hide_privatespace_entry_point 0'); drawer('private'); seen('entry shown again')


# ================================================================ archived apps
def archive_make():
    ready(); put('store'); put('memo', 0, '-i', 'lab.store'); put('note', 0, '-i', 'lab.store'); time.sleep(2)
    seed({**slot(1, 'memo'), **slot(2, 'note'), 'SHOW_ICONS': True}); shot('home before'); drawer('lab'); time.sleep(1); seen('drawer before')
    go_home(); check('archive memo', None, sh('pm archive lab.memo')); time.sleep(3)
    check('archived state', None, sh('dumpsys package lab.memo | grep -i -E "archive|installed=" | head -8'))
    check('home after archive', None, home_rows()); shot('home after archive', True)
    drawer('lab'); time.sleep(1); r = seen('drawer after archive', True); check('archived app is listed', any('Memo' in t for t in r), r)


def archive_use():
    drawer('lab'); t = menu(pick('Lab Memo'), 'archived menu')
    if 'Manage app' in t: tap('Manage app'); time.sleep(0.6); m = texts(pkg=PKG); shot('archived manage'); check('archived app can be uninstalled', 'Uninstall' in m, m)
    if find('App info'): tap('App info'); time.sleep(1.5); shot('archived info'); check('archived info', None, opened())
    go_home(); drawer('lab'); hold(pick('Lab Note')); tap('Manage app'); time.sleep(0.6); check('normal app can be uninstalled', 'Uninstall' in texts(pkg=PKG), texts(pkg=PKG)); shot('normal manage')
    drawer('lab'); tap(pick('Lab Memo')); time.sleep(1.5); shot('open archived', True); check('open archived', None, opened())
    key('BACK'); time.sleep(1); shot('back from restore question'); check('back from restore question', None, opened()); go_home()
    if find('Lab Memo'): tap('Lab Memo', scroll=False); time.sleep(1.5); shot('archived shortcut'); check('archived shortcut', None, opened())
    n = find('Restore')
    if n: tap(n); time.sleep(2); shot('restoring'); check('restoring', None, opened()); go_home(); drawer('lab'); time.sleep(1); seen('drawer while restoring')
    check('counts', None, pref_all().get('OPEN_COUNTS'))


def archive_end():
    go_home(); put('memo', 0, '-i', 'lab.store'); time.sleep(3); check('home after restore', None, home_rows()); shot('home after restore')
    if find('Lab Memo'): tap('Lab Memo', scroll=False); check('restored opens', None, opened())
    go_home(); check('archive again', None, sh('pm archive lab.memo')); time.sleep(2); check('remove archived', None, sh('pm uninstall lab.memo')); time.sleep(3)
    check('home after removing archived', None, home_rows()); shot('home after removing archived'); drawer('lab'); time.sleep(0.8); seen('drawer after removing archived')


# ================================================================ disable, enable, update, uninstall, reinstall
def life_make():
    ready(); [put(a) for a in ('note', 'memo', 'extra')]; time.sleep(1)
    seed({**slot(1, 'memo'), **slot(2, 'note'), 'APP_NAME_2': '', 'APP_PACKAGE_2': '', **swipe_to('LEFT', 'extra'), 'DOUBLE_TAP_ACTION': 0,
          'DOUBLE_TAP_APP_PACKAGE': 'lab.note', 'DOUBLE_TAP_APP_ACTIVITY': 'lab.Main', 'DOUBLE_TAP_APP_USER': 'UserHandle{0}',
          'FOLDER_DATA': json.dumps({'2': {'name': 'Kit', 'apps': [link('memo'), link('note'), link('extra')]}})})
    life('fresh')


def life(name):
    go_home(); time.sleep(0.8); shot(name + ' home'); r = home_rows(); check(name + ' home', None, r)
    if 'Lab Memo' in r: tap('Lab Memo', scroll=False); shot(name + ' slot'); check(name + ' slot', None, opened()); go_home()
    if 'Kit' in r:
        tap('Kit', scroll=False); time.sleep(0.4); shot(name + ' folder'); f = texts(pkg=PKG); check(name + ' folder', None, f)
        if 'Lab Extra' in f: tap('Lab Extra', scroll=False); shot(name + ' member'); check(name + ' member', None, opened())
        go_home()
    swipe(0.8, 0.45, 0.2, 0.45); shot(name + ' swipe'); check(name + ' swipe', None, opened()); go_home()
    drawer('lab'); seen(name + ' drawer')


def life_change():
    go_home(); check('disable', None, [sh(f'pm disable-user --user 0 lab.{a}') for a in ('memo', 'extra')]); time.sleep(2); life('disabled')
    go_home(); [sh(f'pm enable lab.{a}') for a in ('memo', 'extra')]; time.sleep(2); life('enabled')
    go_home(); [put(a) for a in ('memo', 'extra')]; time.sleep(2); life('updated')
    go_home(); check('uninstall', None, [sh(f'pm uninstall lab.{a}') for a in ('memo', 'extra')]); time.sleep(3); life('uninstalled')
    go_home(); hold('Kit'); tap('Edit folder'); time.sleep(0.6); shot('edit folder'); check('edit folder', None, texts(pkg=PKG)); n = find('Select apps', exact=False)
    if n: tap(n); time.sleep(0.8); shot('folder members'); check('folder members', None, texts(pkg=PKG)[:20]); key('BACK')
    go_home(); [put(a) for a in ('memo', 'extra')]; time.sleep(3); life('reinstalled')


# ================================================================ phones without the usual apps
def tap_toast(name, target):
    tap(target, scroll=False); shot(name); check(name, None, opened())


def bare_make():
    ready(); check('launchable', None, sh('cmd package query-activities --brief -a android.intent.action.MAIN -c android.intent.category.LAUNCHER | grep / | tr "\\n" " "'))
    p = pref_all(); check('clock saved by itself', None, {k: v for k, v in p.items() if 'CLOCK' in k or 'CALENDAR' in k}); check('prefs', None, sorted(p))
    put('clock'); go_home(); clock = next(n for n in tree() if re.match(r'^\d+:\d+', n.text or n.desc)); tap(clock); time.sleep(1); check('clock with Clock', None, opened())
    go_home(); check('disable clock', None, sh('pm disable-user --user 0 com.google.android.deskclock')); time.sleep(2); go_home()
    tap(next(n for n in tree() if re.match(r'^\d+:\d+', n.text or n.desc))); shot('time, own clock gone, other clock there'); check('time finds the other clock app', 'lab.clock' in opened(), opened()); check('clock pref after', None, {k: v for k, v in pref_all().items() if 'CLOCK' in k})


def bare_all():
    for p in ('com.android.chrome', 'com.google.android.calendar', 'com.google.android.dialer', 'com.google.android.contacts', 'org.chromium.webview_shell', 'com.google.android.apps.maps',
              'com.android.camera2', 'com.google.android.GoogleCamera', 'com.google.android.apps.photos', 'com.google.android.googlequicksearchbox', 'com.google.android.apps.docs', 'lab.clock'):
        r = sh(f'pm disable-user --user 0 {p}'); log(p, r[:90])
    time.sleep(2); go_home(); shot('bare home', True)
    tap_toast('bare time', next(n for n in tree() if re.match(r'^\d+:\d+', n.text or n.desc)))
    go_home(); tap_toast('bare date', next(n for n in tree() if re.search(r'\d+ [A-Z][a-z]{2}$|, [A-Z][a-z]{2} \d+$', n.text or n.desc)))
    go_home(); swipe(0.8, 0.45, 0.2, 0.45); shot('bare camera swipe'); check('bare camera swipe', None, opened())
    go_home(); swipe(0.2, 0.45, 0.8, 0.45); shot('bare dialer swipe'); check('bare dialer swipe', None, opened())
    drawer('zzqq'); seen('bare no match'); key('ENTER'); shot('bare web search'); check('bare web search', None, opened())
    drawer('example.com'); seen('bare address'); key('ENTER'); shot('bare open address'); check('bare open address', None, opened())
    drawer('5551234'); seen('bare number'); key('ENTER'); shot('bare dial'); check('bare dial', None, opened())
    drawer('alarm 7:30'); seen('bare alarm'); key('ENTER'); shot('bare set alarm'); check('bare set alarm', None, opened())
    drawer(); seen('bare drawer', True)


# ================================================================ Home shortcuts that must stay or go
NOTPLAIN = ('Work profile', 'Clone', 'Private space')
WANT, KEEP = set(), []
TMP = '/data/local/tmp'


def bg(command):
    return subprocess.Popen(['adb', 'shell', command], stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)


def saved():
    p = pref_all(); f = json.loads(p.get('FOLDER_DATA') or '{}').get('7') or {}
    return {p[f'APP_NAME_{n}'] for n in range(1, 9) if p.get(f'APP_NAME_{n}') and p.get(f'APP_PACKAGE_{n}')}, [a['appName'] for a in f.get('apps', [])]


def fill(**extra):
    """Eight places: personal, work and clone copies and one folder."""
    W_, C = USERS['work'], USERS.get('clone')
    v = {'HOME_APPS_NUM': 8, 'STATUS_BAR': True, 'APP_NAME_7': '', 'APP_PACKAGE_7': '', **slot(1, 'memo', 0, 'P Memo'), **slot(2, 'memo', W_, 'W Memo'), **slot(4, 'extra', 0, 'P Extra'), **slot(5, 'note', 0, 'P Note'), **slot(6, 'note', W_, 'W Note')}
    v |= {**slot(3, 'memo', C, 'C Memo'), **slot(8, 'note', C, 'C Note')} if C else {**slot(3, 'extra', W_, 'W Extra')}
    v['FOLDER_DATA'] = json.dumps({'7': {'name': 'Kit', 'apps': [link('memo', 0, 'F Memo'), link('note', W_, 'F Work'), link('extra', C or W_, 'F Other')]}})
    seed({**v, **extra}); WANT.clear(); WANT.update({'P Memo', 'W Memo', 'P Extra', 'P Note', 'W Note'} | ({'C Memo', 'C Note'} if C else {'W Extra'})); KEEP[:] = ['F Memo', 'F Work', 'F Other']


def people(private=True):
    """Everyone who can have apps on this Android version."""
    ready(); [put(a) for a in ('store', 'home')]; [put(a, 0, '-i', 'lab.store') for a in ('note', 'memo', 'extra')]
    for kind, since in (('work', 29), ('clone', 34), ('private', 35)):
        if API < since or kind == 'private' and not private: continue
        go_home(); u = create(kind); [also(a, u) for a in ('note', 'memo', 'extra')]
    check('users', None, sh('pm list users')); time.sleep(2)
    for a in ('memo', 'memobig', 'memobad', 'extra'): adb('push', build(f'lab-{a}.apk'), f'{TMP}/{a}.apk', timeout=180)
    set_home(); fill(); drawer('lab'); seen('everyone in the list', True)


def on_screen():
    """Names on Home, without the dot of another profile."""
    return [x.split('\n')[0].split(',')[0].lstrip('•·● ').strip() for x in texts(pkg=PKG)]


def asked(app, user):
    """Android's answer for this app and profile, with and without the flags Parem uses."""
    check(f'Android about {app} for {user}', None, prof('info', f'lab.{app}', user, '0xA200', '0x8200', '0') + ' | listed: ' + sh(f'pm list packages --user {user} lab.{app}'))


def stay(name, look=True):
    """Home and the app list were both read again, and nothing left."""
    drawer(); time.sleep(1.2); go_home(); time.sleep(1.2); s, f = saved(); t = on_screen(); shot(name)
    lost = [w for w in WANT if w not in s] + [w for w in [*WANT, 'Kit'] if look and not any(x.split('\n')[0].split(',')[0] == w for x in t)] + [w for w in KEEP if w not in f]
    check('stays: ' + name, not lost, f'lost {lost}' if lost else f'{len(s)} saved'); return not lost


def link_of(label):
    p = pref_all(); n = next((n for n in range(1, 9) if p.get(f'APP_NAME_{n}') == label), None)
    return n and (p[f'APP_PACKAGE_{n}'].split('.')[-1], re.sub(r'\D', '', p[f'APP_USER_{n}']))


def goes(name, *labels):
    """These names leave the settings file and Home, and only these."""
    a = time.time()
    while time.time() - a < 12 and set(labels) & saved()[0]: time.sleep(0.25)
    took = time.time() - a; time.sleep(0.8); s, f = saved(); t = [x.split('\n')[0].split(',')[0] for x in on_screen()]; shot(name)
    left = [w for w in labels if w in s or w in t]; WANT.difference_update(labels)
    lost = [w for w in WANT if w not in s or w not in t] + [w for w in KEEP if w not in f]
    if 'P Memo' in labels: asked('memo', 0)
    if left:
        x = link_of(left[0]); asked(*x) if x else None
        drawer(); time.sleep(1.2); go_home(); time.sleep(1.2); s = saved()[0]; shot(name + ' after the list')
        name += f' (after opening the list: {[w for w in labels if w in s] or "gone"})'
    check('goes: ' + name, not left and not lost, f'{took:.1f}s, still there {left}, wrongly gone {lost}')


def while_running(p, name):
    """Home and list over and over while something runs. Nothing may leave for a moment either."""
    lost, n = set(), 0; end = time.time() + 90
    while p.poll() is None and time.time() < end:
        sh('input keyevent KEYCODE_HOME'); time.sleep(0.25); lost |= WANT - saved()[0]; swipe(0.5, 0.75, 0.5, 0.3, 120); lost |= WANT - saved()[0]; n += 1
    r = p.stdout.read(); check('during: ' + name, not lost, f'{n} rounds, lost {sorted(lost)} | {r[-160:]}'); stay('after ' + name)


def everyone(): return [(k, u) for k, u in {'personal': 0, **USERS}.items() if k != 'private']


def keep_updates():
    people(); stay('start')
    sh(f'pm install -r -t --user 0 {TMP}/memo.apk; input keyevent KEYCODE_HOME'); stay('one update')
    check('update by another signer first', None, sh(f'pm install -r -t --user 0 {TMP}/memobad.apk; input keyevent KEYCODE_HOME')); stay('an update signed by someone else')
    while_running(bg(f'for i in 1 2 3 4 5 6 7 8 9 10; do pm install -r -t --user 0 {TMP}/memo.apk; done'), 'ten updates')
    while_running(bg(f"for i in 1 2 3 4 5; do pm install -r -t --user {USERS['work']} {TMP}/memo.apk; done"), 'five updates for work')
    while_running(bg(f'pm install -r -t --user 0 {TMP}/memobig.apk'), 'a large update')
    sid = re.search(r'\[(\d+)\]', sh('pm install-create -r -t --user 0')).group(1); n = sh(f'stat -c %s {TMP}/memobig.apk')
    while_running(bg(f'sleep 3; pm install-write -S {n} {sid} base {TMP}/memobig.apk; sleep 6; pm install-commit {sid}'), 'an update that waits')
    check('update by another signer', None, sh(f'pm install -r -t --user 0 {TMP}/memobad.apk; input keyevent KEYCODE_HOME')); stay('a refused update')
    check('older version', None, sh(f'pm install -r -t --user 0 {TMP}/memo.apk; input keyevent KEYCODE_HOME')); stay('a refused older version')
    sh(f'head -c 9000 {TMP}/memo.apk > {TMP}/half.apk'); check('half a file', None, sh(f'pm install -r -t --user 0 {TMP}/half.apk; input keyevent KEYCODE_HOME')); stay('a broken update')
    sid = re.search(r'\[(\d+)\]', sh('pm install-create -r -t --user 0')).group(1); sh(f'pm install-write -S {n} {sid} base {TMP}/memobig.apk; pm install-abandon {sid}'); stay('an abandoned update')


def keep_states():
    for k, u in everyone():
        check('disable ' + k, None, sh(f'pm disable-user --user {u} lab.memo; input keyevent KEYCODE_HOME')); asked('memo', u); stay('disabled ' + k); sh(f'pm enable --user {u} lab.memo'); time.sleep(1)
        check('suspend ' + k, None, sh(f'pm suspend --user {u} lab.memo; input keyevent KEYCODE_HOME')); stay('suspended ' + k); sh(f'pm unsuspend --user {u} lab.memo'); time.sleep(1)
        check('hide ' + k, None, sh(f'pm hide --user {u} lab.memo; input keyevent KEYCODE_HOME')); asked('memo', u); stay('hidden by the system ' + k); sh(f'pm unhide --user {u} lab.memo'); time.sleep(1); stay('shown again ' + k)
    if API >= 35:
        also('store', USERS['work']); sh('input keyevent KEYCODE_HOME')
        for k, u, a in (('personal', 0, 'extra'), ('work', USERS['work'], 'note')):
            check('archive ' + k, None, sh(f'pm archive --user {u} lab.{a}; input keyevent KEYCODE_HOME')); asked(a, u); time.sleep(2); stay('archived ' + k)
            sh(f'am force-stop {PKG}'); go_home(); stay('archived, Parem started again, ' + k)
        check('restore', None, sh(f'pm install -r -t --user 0 -i lab.store {TMP}/extra.apk')); stay('restored')
    go_home(); tap('W Memo', scroll=False, exact=False); check('work copy still opens', f"user {USERS['work']}" in opened(), opened()); go_home(); tap('P Memo', scroll=False); check('personal copy still opens', 'as user 0' in opened(), opened())


def file_pick(name):
    time.sleep(2.5)
    if find('Just once'):  # with a work profile Android asks whose files to open
        shot('whose files'); f = next((n for n in tree() if n.text == 'Files'), None); tap(f) if f else None
        if find('Just once'): tap('Just once')
        time.sleep(2.5)
    n = next((x for x in tree() if x.text.startswith(name)), None)
    if not n:
        for t in ('Show roots', 'Show Roots'):
            r = find(t)
            if r: tap(r); time.sleep(0.8); break
        d = [x for x in tree() if x.text in ('Downloads', 'Download')]
        if d: tap(d[-1]); time.sleep(2.5)
        n = next((x for x in tree() if x.text.startswith(name)), None)
    for _ in range(4):
        if n: break
        time.sleep(3); n = next((x for x in tree() if x.text.startswith(name)), None)
        if not n and find('Large files'): sh('input keyevent KEYCODE_BACK'); time.sleep(1); settings_page('Backup & Android'); tap('Import settings'); tap('Confirm'); time.sleep(3); f = next((x for x in tree() if x.text == 'Files'), None) if find('Just once') else None; (tap(f), find('Just once') and tap('Just once')) if f else None; time.sleep(4); n = next((x for x in tree() if x.text.startswith(name)), None)
    if not n: shot('file not listed', dump=True); raise AssertionError(texts()[:20])
    tap(n); time.sleep(2.5)


def settings_page(topic):
    go_home(); w, h = size()
    for x, y in ((0.85, 0.35), (0.85, 0.5), (0.85, 0.7), (0.85, 0.85)):
        hold((int(w * x), int(h * y)))
        if find('Settings'): break
        key('BACK'); go_home()
    tap('Settings', scroll=False); tap(topic); time.sleep(0.4)


def keep_paused():
    people(); keep_paused_()


def keep_paused_():
    quiet('work', True); sh('input keyevent KEYCODE_HOME'); stay('work paused'); sh(f'pm install -r -t --user 0 {TMP}/memo.apk'); stay('update while paused')
    quiet('work', False); stay('work running again')
    if 'private' in USERS: quiet('private', True); stay('private space locked'); quiet('private', False); stay('private space open')


def keep_role():
    r = sh('cmd package set-home-activity lab.home/lab.Main'); go_home(); check('other home app', None, r + ' ' + opened())
    def fine(name): s, f = saved(); check('stays: ' + name, WANT <= s and f == KEEP, f'lost {WANT - s}')
    fine('role lost'); launch(); time.sleep(1.5); shot('opened without the role'); swipe(0.5, 0.75, 0.5, 0.3); time.sleep(2); shot('list without the role'); fine('opened without the role')
    sh(f'pm install -r -t --user 0 {TMP}/memo.apk'); time.sleep(2); fine('update without the role'); key('HOME'); time.sleep(1); set_home(); stay('role back')
    sh('cmd package set-home-activity lab.home/lab.Main'); key('HOME'); sh('pm uninstall --user 0 lab.extra'); time.sleep(3); fine('uninstalled without the role'); set_home(); go_home(); goes('role back after an uninstall', 'P Extra')


def keep_import():
    settings_page('Backup & Android'); tap('Export settings'); time.sleep(1.5); shot('exported'); f = sh('ls /sdcard/Download'); check('export', 'parem' in f, f)
    fill(); [put('extra', 0, '-i', 'lab.store')]; go_home(); drawer(); go_home(); hold('P Note'); tap('Remove from home'); time.sleep(7); WANT.discard('P Note'); stay('one removed')
    settings_page('Backup & Android'); tap('Import settings'); time.sleep(0.6); shot('import sheet'); tap('Confirm'); file_pick('parem_settings'); shot('imported'); s, _ = saved(); check('import brings the file back', None, sorted(s)); WANT.clear(); WANT.update(s); stay('after an import')
    check('names after the import', None, sorted(s)); fill(); go_home(); settings_page('Backup & Android'); sh('rm /sdcard/Download/parem*'); tap('Export settings'); time.sleep(1.5); go_home(); sh('pm uninstall --user 0 lab.extra; input keyevent KEYCODE_HOME'); goes('uninstalled before an import', 'P Extra')
    settings_page('Backup & Android'); tap('Import settings'); tap('Confirm'); file_pick('parem_settings'); WANT.add('P Extra'); stay('import with an app this phone lacks'); put('extra', 0, '-i', 'lab.store'); stay('that app arrives'); go_home(); tap('P Extra', scroll=False); check('and opens', 'lab.extra' in opened(), opened())


def reboot(name, pin=None, work=None):
    """pin: the phone stays locked for a while first. work: the work profile stays locked by its own PIN."""
    go_home(); adb('reboot'); time.sleep(12); adb('wait-for-device', timeout=180); end = time.time() + 200
    while time.time() < end and sh('getprop sys.boot_completed') != '1': time.sleep(1)
    root()
    if pin:
        for i in range(8): sh('input keyevent KEYCODE_WAKEUP; input keyevent KEYCODE_HOME'); time.sleep(4)
        check('still locked', sh('getprop sys.user.0.ce_available') != 'true', sh('getprop sys.user.0.ce_available')); shot(name + ' locked')
        for _ in range(8):
            key('WAKEUP'); swipe(0.5, 0.8, 0.5, 0.2); time.sleep(2.5); type_text(pin); time.sleep(0.5); key('ENTER'); time.sleep(3)
            if sh('getprop sys.user.0.ce_available') == 'true': break
        check('unlocked with the PIN', sh('getprop sys.user.0.ce_available') == 'true'); key('HOME')
    else: key('WAKEUP'); sh('wm dismiss-keyguard')
    a = time.time(); lost = set(); n = read = 0
    while time.time() - a < 45:
        s = saved()[0]; n += 1
        if s: lost |= WANT - s; read += 1
        sh('input keyevent KEYCODE_HOME'); time.sleep(0.4)
        if n % 4 == 0: swipe(0.5, 0.75, 0.5, 0.3, 120)
        if n in (3, 12): shot(f'{name} {n}')
    check('during: ' + name, not lost and read > 5, f'{read} of {n} looks could read, lost {sorted(lost)}'); sh('settings put global hide_error_dialogs 1; svc power stayon true')
    if work: check('work profile is still locked', 'LOCKED' in (r := sh(f"am get-started-user-state {USERS['work']}")) and 'UNLOCKED' not in r, r)
    stay('after ' + name)


def keep_reboot():
    put('extra', 0, '-i', 'lab.store'); fill(); stay('before a restart'); reboot('a restart'); quiet('work', True); stay('paused before a restart'); reboot('a restart with work paused'); quiet('work', False); stay('work back after the restart')


def keep_pins():
    fill(); w = USERS['work']; check('pin', None, sh('locksettings set-pin 1234')); reboot('a restart with a PIN', '1234')
    check('pin away', None, sh('locksettings clear --old 1234')); check('PIN for work only', None, sh(f'locksettings set-pin --user {w} 5678')); go_home(); stay('work has its own PIN'); reboot('a restart, work PIN not entered', work=True)
    sh(f'pm install -r -t --user 0 {TMP}/memo.apk; input keyevent KEYCODE_HOME'); stay('update while work is locked'); check('work PIN', None, sh(f'locksettings verify --user {w} --old 5678') + ' ' + sh(f'am get-started-user-state {w}')); time.sleep(3); stay('work unlocked')
    go_home(); tap('W Memo', scroll=False, exact=False); check('work copy opens', f'user {w}' in opened(), opened())


# ---- what must go ----
def has(app, user): return f'package:lab.{app}' in sh(f'pm list packages --user {user} lab.{app}').split()


def truly():
    """Names on Home whose app Android no longer has in their profile. A clone goes together with the personal app."""
    p = pref_all(); out = []
    for n in range(1, 9):
        name, app, user = p.get(f'APP_NAME_{n}'), (p.get(f'APP_PACKAGE_{n}') or '').split('.')[-1], re.sub(r'\D', '', p.get(f'APP_USER_{n}') or '')
        if name in WANT and app and not has(app, user): out.append(name)
    return out


def back_again(name):
    for a in ('memo', 'extra', 'note'):
        put(a, 0, '-i', 'lab.store'); [also(a, u) for u in USERS.values()]
    fill(); drawer(); stay(name)


def links():
    """Every name on Home that is still expected, with its app and profile."""
    return {w: (l[0], int(l[1])) for w in WANT if (l := link_of(w))}


def by_menu(app, user, name, sure, *words, no=()):
    """Uninstall through Parem's menu and press Home at once."""
    was = links(); drawer(app); hold(pick(*words, no=no)); tap('Manage app'); tap('Uninstall'); n = wait('OK', 8); shot('question ' + name); check('question ' + name, None, texts()); x, y = n.centre
    sh(f'input tap {x} {y}; input keyevent KEYCODE_HOME'); end = time.time() + 8; copies = [u for _, u in everyone()]; had = {u for a, u in was.values() if a == app}
    while time.time() < end and all(has(app, u) for u in had): time.sleep(0.3)
    time.sleep(1)
    if all(has(app, u) for u in had): check('Home at once stopped Android from uninstalling', None, sh(f'pm uninstall --user {user} lab.{app}; input keyevent KEYCODE_HOME'))
    gone = [w for w, l in was.items() if not has(*l)]; check(name + ': what Android removed', any(g.startswith(sure) for g in gone), f'{gone}, copies left {[u for u in copies if has(app, u)]}'); goes(name, *gone)


def by_pm(app, user, name, first=''):
    """Uninstall one copy in the background and press Home."""
    was = links(); r = sh(f'{first}pm uninstall --user {user} lab.{app}; input keyevent KEYCODE_HOME'); gone = [w for w, l in was.items() if not has(*l)]
    check(name + ': what Android removed', any(was[g][1] == user for g in gone), f'{r[-60:]} -> {gone}, copies left {[u for _, u in everyone() if has(app, u)]}'); goes(name, *gone)


AWAY = 'am start -W -a android.settings.SETTINGS; '


def gone_apps():
    """The personal app goes and the others stay."""
    people(); W_, C = USERS['work'], USERS.get('clone'); stay('start')
    by_menu('memo', 0, 'personal, from the menu', 'P', 'Lab Memo', no=NOTPLAIN)
    drawer(); by_pm('extra', 0, 'personal, list open')
    go_home(); by_pm('note', 0, 'personal, Home in front')
    go_home(); tap('Kit', scroll=False); time.sleep(0.6); shot('folder with gone apps'); check('folder', None, texts(pkg=PKG)); key('BACK')
    if has('memo', W_): go_home(); tap('W Memo', scroll=False, exact=False); check('the work copy still opens', f'user {W_}' in opened(), opened())


def gone_others():
    """The work copy or the clone goes and the personal app stays."""
    W_, C = USERS['work'], USERS.get('clone'); back_again('all back')
    by_pm('memo', W_, 'work copy, Home in front')
    if C: by_pm('memo', C, 'clone, behind another app', AWAY)
    by_menu('note', W_, 'a copy with the work mark, from the menu', ('W', 'C') if API == 34 else 'W', 'Lab Note', W)
    go_home(); tap('P Memo', scroll=False); check('the personal copy still opens', 'as user 0' in opened(), opened())


def gone_corners():
    W_, C = USERS['work'], USERS.get('clone'); back_again('all back again')
    go_home(); hold('P Note'); time.sleep(0.4); sh('pm uninstall --user 0 lab.note'); time.sleep(2); shot('menu of an app that goes'); check('menu of an app that goes', None, on_screen()); g = truly() or ['P Note']; g += [] if 'P Note' in g else ['P Note']; key('BACK'); go_home(); goes('uninstalled with its menu open', *g)
    sid = re.search(r'\[(\d+)\]', sh('pm install-create -t --user 0 -i lab.store')).group(1); sh('pm uninstall --user 0 lab.extra; input keyevent KEYCODE_HOME'); time.sleep(3); s = saved()[0]; check('with another install waiting', None, 'P Extra ' + ('stays' if 'P Extra' in s else 'goes'))
    check('drop that install', None, sh(f'pm install-abandon {sid}')); time.sleep(2); go_home(); goes('after that install ended', *{'P Extra', *truly()})
    quiet('work', True); sh(f'pm uninstall --user {W_} lab.note; input keyevent KEYCODE_HOME'); time.sleep(2); s = saved()[0]; check('uninstalled while work is paused', None, 'W Note ' + ('stays' if 'W Note' in s else 'goes')); quiet('work', False); go_home(); goes('work resumed after an uninstall', 'W Note')
    put('note', 0, '-i', 'lab.store'); drawer(); stay('installed again'); check('installed again does not come back', 'P Note' not in saved()[0], sorted(saved()[0]))


def gone_profiles():
    W_, C = USERS['work'], USERS.get('clone')
    for a in ('memo', 'extra', 'note'):
        put(a, 0, '-i', 'lab.store'); [also(a, u) for k, u in USERS.items()]
    fill(); drawer(); stay('all back again'); w, c = [x for x in WANT if x[0] == 'W'], [x for x in WANT if x[0] == 'C']
    front = API in (30, 35)
    if C:
        sh('am start -W -a android.settings.SETTINGS') if front else go_home()
        check('remove clone', None, sh(f'pm remove-user {C}')); time.sleep(1); key('HOME'); goes('clone removed ' + ('behind another app' if front else 'with Home in front'), *c); drawer('lab'); r = seen('list without the clone', True); check('clone rows gone', not any('Clone' in t for t in r) and (API >= 35 or sum(W in t for t in r) == 3), r)
    go_home() if front else sh('am start -W -a android.settings.SETTINGS')
    check('remove work', None, sh(f'pm remove-user {W_}')); time.sleep(1); key('HOME'); goes('work removed ' + ('with Home in front' if front else 'behind another app'), *w); drawer('lab'); r = seen('list without work', True); check('work rows gone', not any(W in t for t in r), r)
    if 'private' in USERS: go_home(); check('remove private', None, sh(f"pm remove-user {USERS['private']}")); time.sleep(3); stay('private space removed'); drawer('lab'); r = seen('list without private'); check('private rows gone', not any(P in t for t in r), r)
    go_home(); tap('Kit', scroll=False); time.sleep(0.6); shot('folder in the end'); f = texts(pkg=PKG); check('folder keeps its entries', all(any(x.startswith(k) for x in f) for k in KEEP), f)


def alone(kind=None):
    """The same uninstalls without a work profile."""
    ready(); put('store'); [put(a, 0, '-i', 'lab.store') for a in ('note', 'memo', 'extra')]; v = {'HOME_APPS_NUM': 8, 'STATUS_BAR': True}; WANT.clear(); KEEP.clear()
    if kind: u = create(kind); [also(a, u) for a in ('note', 'memo', 'extra')]; v |= {**slot(4, 'memo', u, 'C Memo'), **slot(5, 'extra', u, 'C Extra')}; WANT.update({'C Memo', 'C Extra'})
    v |= {**slot(1, 'memo', 0, 'P Memo'), **slot(2, 'extra', 0, 'P Extra'), **slot(3, 'note', 0, 'P Note'), 'APP_NAME_7': '', 'APP_PACKAGE_7': '', 'FOLDER_DATA': json.dumps({'7': {'name': 'Kit', 'apps': [link('memo', 0, 'F Memo')]}})}
    seed(v); WANT.update({'P Memo', 'P Extra', 'P Note'}); KEEP[:] = ['F Memo']; stay('start alone')
    drawer('lab'); hold(pick('Lab Memo', no=NOTPLAIN)); tap('Manage app'); tap('Uninstall'); n = wait('OK', 8); x, y = n.centre
    sh(f'input tap {x} {y}; input keyevent KEYCODE_HOME'); time.sleep(3); goes('menu, Home at once', 'P Memo', *(['C Memo'] if kind and not sh(f'pm list packages --user {USERS[kind]} lab.memo') else []))
    sh('pm uninstall --user 0 lab.extra; input keyevent KEYCODE_HOME'); time.sleep(2); goes('pm uninstall, Home at once', 'P Extra', *(['C Extra'] if kind and not sh(f'pm list packages --user {USERS[kind]} lab.extra') else []))


def alone_clone(): alone('clone')
def pins(): fill(); check('pin', None, sh('locksettings set-pin 1234')); reboot('a restart with a PIN', '1234')


def own_clock():
    """A clock app chosen by hand that is gone."""
    sh('pm enable com.google.android.deskclock'); time.sleep(2); go_home(); time_ = lambda: next(n for n in tree() if re.match(r'^\d+:\d+', n.text or n.desc)); tap(time_()); time.sleep(1); check('own clock back', 'deskclock' in opened(), opened())
    put('extra'); go_home(); hold(time_()); time.sleep(0.5); shot('clock menu'); check('clock menu', None, texts(pkg=PKG)); n = find('Open app') or find('Choose app', exact=False) or find('Change', exact=False)
    if n: tap(n)
    time.sleep(1); type_text('lab ex'); time.sleep(1); shot('clock picker'); tap(pick('Lab Extra')); time.sleep(1); go_home(); tap(time_()); check('chosen app opens', 'lab.extra' in opened(), opened())
    go_home(); sh('pm uninstall lab.extra'); time.sleep(2); go_home(); tap(time_()); shot('chosen clock gone'); check('chosen clock gone: look at the message', PKG in top(), opened()); check('clock pref', None, {k: v for k, v in pref_all().items() if 'CLOCK' in k})


main({'updates': [keep_updates, keep_states], 'paused2': [keep_paused, keep_role, keep_import], 'restart': [keep_paused, keep_reboot], 'both': [keep_paused, keep_role, keep_import, keep_reboot], 'signer': [keep_updates], 'alone': [alone], 'cloneonly': [alone_clone], 'imports': [people, keep_import, pins], 'leavepin': [people, gone_profiles], 'gone': [gone_apps, gone_others, gone_corners], 'rest': [people, keep_paused_, keep_role, keep_import], 'restarts': [people, keep_reboot, keep_pins], 'profiles': [people, gone_profiles], 'clock2': [bare_make, own_clock],
      'work': [work_make, work_list, work_menus, work_rules, work_hide],
      'paused': [paused_make, paused_use, paused_remove],
      'clone': [clone_make, clone_widgets, clone_and_work], 'boot': [boot_walk], 'away': [away_walk], 'clock': [bare_make],
      'private': [private_make, private_use, private_unlock, private_hidden, private_uninstall, private_remove],
      'archive': [archive_make, archive_use, archive_end],
      'life': [life_make, life_change],
      'bare': [bare_make, bare_all]})
