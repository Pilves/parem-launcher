from lab import *

LISTENER = f'{PKG}/com.parem.launcher.helper.notifications.QuietNotificationListener'
API = LEG.get('api', 0)
NOW = 0


def ms():
    return int(sh('date +%s')) * 1000


def post(app, id, title, **kw):
    a = f"am broadcast -f 0x10000020 -n lab.{app}/lab.Post --ei id {id} --es title '{title.replace(' ', '_')}'"
    for k, v in kw.items():
        if isinstance(v, bool): a += f' --ez {k} {str(v).lower()}'
        elif k == 'when': a += f' --el when {v}'
        elif isinstance(v, int): a += f' --ei {k} {v}'
        else: a += f" --es {k} '{str(v).replace(' ', '_')}'"
    r = sh(a)
    if 'data="posted"' not in r: check(f'helper could not post {app} {id}', None, r)


def short(key):
    p = key.split('|')
    return p[1].replace('lab.', '') + ':' + p[2]


def state(save=None):
    """Keys in the shade and keys Android holds, as app:id."""
    raw = sh('dumpsys notification --noredact')
    if save: (OUT / f'dumpsys-{save}.txt').write_text(raw)
    lines = raw.split('\n')
    active, on = [], False
    for l in lines:
        if 'Notification List:' in l and 'Enqueued' not in l: on = True; continue
        if on and l.strip() and len(l) - len(l.lstrip()) <= 2: on = False
        m = on and re.search(r'NotificationRecord\(.*?key=(\S+?): Notification\(', l)
        if m: active.append(m.group(1))
    held = []
    i = next((i for i, l in enumerate(lines) if 'Snoozed notifications' in l and 'Pending' not in l), None)
    if i is not None:
        for l in lines[i + 1:]:
            if l.strip() and re.search(r'(Pending|Persisted|Snooze context)', l, re.I) or (l.strip() and not l.startswith(' ')): break
            for k in re.findall(r'\d+\|lab\.\w+\|-?\d+\|[^ |]*\|\d+', l):
                if k not in held: held.append(k)
    return active, held


def lab(keys):
    return sorted(short(k) for k in keys if '|lab.' in k)


def shade(name, dump=False):
    sh('cmd statusbar expand-notifications'); time.sleep(1.5)
    s = shot('shade-' + name, dump)
    sh('cmd statusbar collapse'); time.sleep(1)
    return s


def held_line(nodes=None):
    for n in tree() if nodes is None else nodes:
        m = re.fullmatch(r'(\d+) held', n.text)
        if m: return int(m.group(1))
    return 0


def go_home():
    key('HOME'); time.sleep(1); key('HOME'); time.sleep(0.8)


def quiet_settings():
    go_home(); home_menu(); tap('Settings'); tap('Calm'); tap('Quiet notifications')


def quiet_list(name):
    """The rows of the quiet list, opened from Home when the count is there."""
    go_home()
    n = next((n for n in tree() if re.fullmatch(r'\d+ held', n.text)), None)
    if n: tap(n)
    else: quiet_settings(); tap('Quiet list')
    time.sleep(0.5); shot('list-' + name, dump=True)
    return [t for t in texts(pkg=PKG) if t.startswith(('Lab ', 'lab.')) or 'Nothing waiting' in t]


def helpers():
    for n in ('chat', 'mail', 'news', 'shop'):
        install(build(f'lab-{n}.apk'))
        if API >= 33: sh(f'pm grant lab.{n} android.permission.POST_NOTIFICATIONS')
        sh(f'am start -W -n lab.{n}/lab.Main')
    go_home()


def turn_on(allow='Lab News', grant=True):
    if grant: check('allow_listener', None, sh('cmd notification allow_listener ' + LISTENER))
    quiet_settings(); shot('pick-allowed', dump=True)
    if allow: tap(allow); shot('picked')
    tap('Continue'); time.sleep(0.6); shot('disclosure', dump=True)


def start():
    """Filter on through the app, with access granted beforehand."""
    finish_setup(); helpers(); turn_on()
    tap('Agree'); time.sleep(2); shot('after-agree', dump=True); go_home()


# ---------------------------------------------------------------- basic

def basic_on():
    finish_setup(); helpers()
    post('mail', 90, 'Before filter')
    turn_on(grant=False)
    tap('Agree and open settings'); time.sleep(2); shot('system-access-page', dump=True)
    check('access page', None, top())
    # Give access the way a person does, else by command.
    n = next((n for n in tree() if n.cls == 'Switch'), None)
    if API < 30: n = find('Parem', exact=False)
    if n:
        tap(n); time.sleep(1); shot('system-access-asked'); tap('Allow', scroll=False); time.sleep(1); shot('system-access-on')
    ok = 'QuietNotificationListener' in sh('settings get secure enabled_notification_listeners')
    check('access given on the system page', ok, sh('settings get secure enabled_notification_listeners'))
    if not ok: sh('cmd notification allow_listener ' + LISTENER)
    key('BACK'); key('BACK'); time.sleep(1); shot('back-in-parem', dump=True)
    go_home(); time.sleep(1)
    check('old item stays in shade', 'mail:90' in lab(state()[0]), lab(state()[0]))


def basic_posts():
    t = ms()
    sh("cmd notification post -t 'Shell title' shelltag 'Shell text'")
    post('chat', 1, 'Ann', style='chat', when=t, text='See you at six')
    shot('just-after-chat')
    post('chat', 2, 'Bob', style='chat', when=t + 1000)
    post('mail', 1, 'Invoice 12', text='A plain message')
    post('mail', 2, 'Three letters', style='inbox')
    post('mail', 3, 'No tap action', notap=True)
    post('mail', 4, 'Silent offer', ch='low')
    post('news', 1, 'Allowed headline')
    post('chat', 50, 'Mum', style='call', cat='call')
    post('chat', 51, 'Missed call from Mum', cat='missed_call')
    post('shop', 1, 'Water the plants', cat='reminder')
    post('shop', 2, 'Timer running', ongoing=True)
    for p in range(0, 101, 20): post('shop', 3, 'Download', progress=p, once=True)
    time.sleep(2)
    a, h = state('basic')
    want_a = sorted(['mail:90', 'mail:4', 'news:1', 'chat:50', 'chat:51', 'shop:2'])
    want_h = sorted(['chat:1', 'chat:2', 'mail:1', 'mail:2', 'mail:3', 'shop:1', 'shop:3'])
    check('only protected items stay in shade', lab(a) == want_a, dict(shade=lab(a), want=want_a))
    check('the rest is held', lab(h) == want_h, dict(held=lab(h), want=want_h))
    check('shell item', None, [k for k in a if 'shell' in k])
    shade('held', dump=True); post('chat', 50, 'x', cancel=True)
    end = time.time() + 75; seen = 0
    while time.time() < end and not seen: seen = held_line(); time.sleep(2)
    check('count appears on an idle Home within about a minute', seen == 7, f'{seen} after {75 - (end - time.time()):.0f}s')
    shot('home-held', dump=True)
    go_home(); check('count after pressing Home', held_line() == 7, held_line())


def basic_list():
    rows = quiet_list('seven')
    check('each item once in the list', len(rows) == 7 and len(set(rows)) == 7, rows)
    key('BACK'); go_home()
    # Updating a held item must not add a row or drop one.
    post('chat', 1, 'Ann', style='chat', when=ms(), text='Second message'); time.sleep(1.5)
    a, h = state(); check('an update of a held item stays held', 'chat:1' in lab(h) and 'chat:1' not in lab(a), lab(a))
    rows = quiet_list('after-update'); check('still one row for the updated chat', len(rows) == 7, rows)
    tap('Lab Mail: Invoice 12'); time.sleep(1.5); shot('opened', dump=True)
    check('tap opens the notification', bool(find('Opened: Invoice 12')), texts()[:6])
    go_home(); check('count drops after opening', held_line() == 6, held_line()); shot('home-six')
    rows = quiet_list('after-open'); check('opened item left the list', not any('Invoice 12' in r for r in rows), rows)
    tap('Lab Mail: No tap action'); time.sleep(1.5); shot('opened-notap')
    check('item without action opens its app', 'lab.mail' in top(), top())
    go_home(); check('count after two', held_line() == 5, held_line())
    post('mail', 1, 'Invoice 12 reminder', when=ms()); time.sleep(1.5)
    go_home(); check('a newer version of an opened item counts again', held_line() == 6, held_line())
    rows = quiet_list('new-version'); check('new version listed', any('Invoice 12 reminder' in r for r in rows), rows)
    tap('Dismiss all'); time.sleep(1); shot('dismissed'); go_home()
    check('count gone after Dismiss all', held_line() == 0, held_line()); shot('home-none')
    a, h = state(); check('nothing dropped into the shade', 'chat:1' not in lab(a), lab(a))


def basic_rules():
    quiet_settings(); shot('quiet-sheet', dump=True); tap('Rules'); shot('rules', dump=True)
    tap('Make silent'); time.sleep(0.8); shot('make-silent-pick')
    tap('Lab Chat', exact=False); time.sleep(2); shot('make-silent-system', dump=True)
    check('Make silent opens Android settings for the app', 'settings' in top().lower() and bool(find('Lab Chat', exact=False)), top())
    key('BACK'); time.sleep(1); shot('make-silent-back')
    go_home()
    post('chat', 5, 'Held for release', when=ms()); post('mail', 6, 'Kept held', when=ms()); time.sleep(1.5)
    a, h = state(); check('two new ones held', 'chat:5' in lab(h) and 'mail:6' in lab(h), lab(h))
    quiet_settings(); tap('Rules'); tap('Allowed apps'); time.sleep(0.6); shot('allowed-apps', dump=True)
    tap('Lab Chat'); shot('allowed-chat'); tap('Save'); time.sleep(3)
    a, h = state(); shot('after-allow')
    check('allowing an app releases its item', 'chat:5' in lab(a), lab(a))
    check('the other stays held', 'mail:6' not in lab(a), lab(a))
    check('dismissed chats of the allowed app', None, [k for k in lab(a) if k.startswith('chat')])
    shade('after-allow'); go_home(); check('count after release', held_line() == 1, held_line())


def basic_burst():
    post('shop', 20, 'Burst', many=6); time.sleep(3)
    a, h = state('burst')
    check('a burst of six leaves nothing in the shade', not [k for k in lab(a) if k.startswith('shop') and k not in ('shop:2', 'shop:0', 'shop:2147483647')], lab(a))
    go_home(); check('count after burst', held_line() == 7, held_line())
    shade('burst')
    # Two chats with a summary (known: the summary stays) and one with a single child.
    t = ms()
    post('news', 1, 'x', cancel=True)
    post('mail', 31, 'Thread one', group='g', when=t); post('mail', 32, 'Thread two', group='g', when=t)
    post('mail', 30, 'Two threads', group='g', summary=True, when=t)
    post('shop', 41, 'Only child', group='h', when=t); post('shop', 40, 'One child', group='h', summary=True, when=t)
    time.sleep(2); a, h = state('groups')
    check('groups', None, dict(shade=lab(a), held=lab(h))); shade('groups')
    go_home(); check('count after groups', held_line() == 10, held_line())
    # The summary arrives when its two children have already left the shade.
    post('mail', 61, 'Late one', group='z', when=t); post('mail', 62, 'Late two', group='z', when=t); time.sleep(3)
    post('mail', 60, 'Late summary', group='z', summary=True, when=t); time.sleep(2); a, h = state('late-summary')
    check('summary posted after its children left', None, 'shade' if 'mail:60' in lab(a) else 'held'); shade('late-summary')


def basic_revoked():
    n = held_line(); sh('cmd notification disallow_listener ' + LISTENER); time.sleep(2); go_home()
    check('access taken away: count', None, f'{n} -> {held_line()}'); quiet_settings(); time.sleep(0.5); shot('no-access', dump=True)
    sh('cmd notification allow_listener ' + LISTENER); time.sleep(2); go_home(); time.sleep(2); go_home()
    check('access given back: count is right again', held_line() == n, f'{n} -> {held_line()}')


def basic_off():
    a0, h0 = state()
    quiet_settings(); tap('Turn off filter'); time.sleep(0.4); shot('turned-off'); time.sleep(4)
    a, h = state('off'); check('turning off releases waiting items', all(k in lab(a) for k in ('mail:6', 'shop:20', 'shop:25', 'mail:31')), lab(a))
    check('items dismissed or opened earlier', None, [k for k in lab(a) if k in ('mail:1', 'mail:2', 'mail:3', 'shop:1', 'shop:3')])
    check('still held by Android', None, lab(h)); shade('off'); go_home(); shot('home-off'); check('no count when off', held_line() == 0, held_line())
    post('mail', 70, 'After off'); time.sleep(1.5); check('new item stays in the shade when off', 'mail:70' in lab(state()[0]), '')


# ---------------------------------------------------------------- return at a set time

def zone(lead):
    """Make local time lead seconds before 18:00: by time zone, or by the clock from Android 14."""
    global NOW
    s = int(sh('date +%s'))
    if API >= 34:
        root(); sh('settings put global auto_time 0'); sh('cmd alarm set-timezone Etc/UTC')
        t = s - s % 86400 + 18 * 3600 - lead
        if t < s: t += 86400
        sh(f'date @{t}'); time.sleep(2); return check('clock', None, sh('date'))
    off = round((18 * 3600 - lead - s % 86400) / 60)
    off = (off + 720) % 1440 - 720
    NOW = off * 60
    tz = 'GMT%s%02d:%02d' % ('+' if off >= 0 else '-', *divmod(abs(off), 60))
    sh('settings put global auto_time_zone 0'); sh('settings put global auto_time 0')
    r = sh('cmd alarm set-timezone ' + tz); time.sleep(1)
    check('time zone', None, f"{tz} {r} {sh('getprop persist.sys.timezone')}")


def local():
    return (int(sh('date +%s')) + NOW) % 86400


def until(h, m, s=0):
    left = h * 3600 + m * 60 + s - local()
    log('waiting', left, 's')
    if 0 < left < 900: time.sleep(left)
    return left


def bring_back_at_six():
    quiet_settings(); tap('Rules'); tap('Bring back'); time.sleep(0.5); shot('bring-back', dump=True)
    tap('At a set time…'); time.sleep(0.8); shot('time-picker', dump=True)
    tap('OK', scroll=False); time.sleep(1); shot('time-chosen', dump=True)
    quiet_settings(); tap('Rules'); time.sleep(0.4); shot('rules-with-time')
    check('Rules shows the time', bool(find('Every day at 18:00', exact=False)), texts(pkg=PKG)[-8:]); go_home()


def ret_start():
    start(); zone(230)
    t = ms(); globals()['T'] = t
    post('chat', 1, 'Ann', style='chat', when=t); post('chat', 2, 'Bob', style='chat', when=t)
    post('mail', 1, 'To be opened', when=t); post('mail', 2, 'Letter', when=t); post('mail', 3, 'No when')
    post('shop', 41, 'Only child', group='h', when=t); post('shop', 40, 'One child', group='h', summary=True, when=t)
    time.sleep(1.5); a, h = state('held'); check('held', None, dict(shade=lab(a), held=lab(h)))
    go_home(); shot('home'); check('count', None, held_line())
    bring_back_at_six()
    post('mail', 4, 'Posted after choosing', when=t); post('shop', 43, 'Grouped after choosing', group='k', when=t, sum=True); time.sleep(1)
    quiet_list('before'); tap('Lab Mail: To be opened'); time.sleep(1); go_home()
    check('rescheduled', None, sh("dumpsys alarm | grep -i -A4 'snooze' | head -60"))
    state('rescheduled'); check('before return, count', None, held_line())


def ret_return():
    left = until(17, 59, 40); check('seconds before 18:00 when ready', None, left + 20)
    a, h = state('before-return'); check('nothing back before 18:00', not [k for k in lab(a) if k != 'shop:40'], lab(a))
    until(18, 0, 6); a, h = state('returned'); shot('home-at-six', dump=True)
    want = ['chat:1', 'chat:2', 'mail:2', 'mail:3', 'mail:4', 'shop:41', 'shop:43']
    check('everything unopened is back at 18:00', all(k in lab(a) for k in want), dict(shade=lab(a), held=lab(h)))
    check('once each', len(a) == len(set(a)), lab(a)); check('the opened one is not', 'mail:1' not in lab(a), lab(a))
    shade('returned', dump=True); go_home(); check('count gone', held_line() == 0, held_line())
    check('list empty', None, quiet_list('returned')); go_home()


def ret_repost():
    for _ in range(2):
        for app, i, title in (('chat', 1, 'Ann'), ('mail', 2, 'Letter'), ('shop', 41, 'Only child')):
            post(app, i, title, when=T, **({'style': 'chat'} if app == 'chat' else {'group': 'h'} if app == 'shop' else {}))
        time.sleep(1.5)
    a, h = state(); check('unchanged reposts stay in the shade', all(k in lab(a) for k in ('chat:1', 'mail:2', 'shop:41')), dict(shade=lab(a), held=lab(h)))
    post('mail', 3, 'No when'); time.sleep(1); a, h = state()
    check('repost built without a time', None, 'shade' if 'mail:3' in lab(a) else 'held again')
    post('chat', 2, 'Bob', style='chat', when=ms(), text='A new message'); time.sleep(1.5); a, h = state()
    check('a new message is held', 'chat:2' not in lab(a) and 'chat:2' in lab(h), dict(shade=lab(a), held=lab(h)))


def kill():
    root(); pid = sh('pidof ' + PKG); sh(f'kill -9 {pid}'); time.sleep(4)
    new = sh('pidof ' + PKG); check('process killed', bool(pid) and pid != new, f'{pid} -> {new}')
    go_home(); time.sleep(4)


def ret_kill():
    before = held_line() if go_home() is None else 0
    kill(); check('count is the same after a restart', held_line() == before, f'{before} -> {held_line()}'); shot('home-after-kill')
    post('chat', 1, 'Ann', style='chat', when=T); post('mail', 2, 'Letter', when=T); time.sleep(1.5); a, h = state('after-kill')
    check('returned items reposted unchanged after a restart stay in the shade', all(k in lab(a) for k in ('chat:1', 'mail:2')), dict(shade=lab(a), held=lab(h)))
    go_home(); check('count after that', None, held_line()); shot('home-after-kill-repost')


def ret_off():
    quiet_settings(); tap('Turn off filter'); time.sleep(4); a, h = state('off')
    check('turning off brings the rest back', 'chat:2' in lab(a), dict(shade=lab(a), held=lab(h))); shade('off')


# ---------------------------------------------------------------- the eight hours, a killed process and a reboot

def jump(seconds):
    sh(f"date @{int(sh('date +%s')) + seconds}"); time.sleep(5); log('now', sh('date'))


def back(what, ids, name=None):
    a, h = state(name)
    return check(what, all(k in lab(a) for k in ids) and len(a) == len(set(a)), dict(shade=lab(a), held=lab(h)))


def eight_start():
    global T
    start(); check('root', None, root()); sh('settings put global auto_time 0')
    T = ms()
    post('chat', 1, 'Ann', style='chat', when=T, group='g', sum=True); post('mail', 1, 'Letter', when=T); post('mail', 2, 'To be opened', when=T)
    post('mail', 3, 'Early letter', when=T)
    time.sleep(1.5); quiet_list('eight'); tap('Lab Mail: To be opened'); time.sleep(1); go_home()
    check('three held', held_line() == 3, held_line())
    jump(8 * 3600 - 240); a, h = state(); check('still held four minutes before', not lab(a), dict(shade=lab(a), held=lab(h)))
    go_home(); check('count four minutes before', held_line() == 3, held_line())
    jump(242); back('back after eight hours', ['chat:1', 'mail:1', 'mail:3'], 'eight'); a, h = state()
    check('the opened one stays away', 'mail:2' not in lab(a), lab(a)); shade('eight')
    go_home(); check('count gone', held_line() == 0, held_line())
    for _ in range(2):
        post('chat', 1, 'Ann', style='chat', when=T, group='g', sum=True); post('mail', 1, 'Letter', when=T); time.sleep(1.5)
    back('unchanged reposts stay', ['chat:1', 'mail:1'])


def eight_kill():
    kill(); post('chat', 1, 'Ann', style='chat', when=T, group='g', sum=True); post('mail', 1, 'Letter', when=T); time.sleep(1.5)
    back('unchanged reposts stay after a restart', ['chat:1', 'mail:1'], 'eight-after-kill'); go_home(); shot('home-after-kill')
    t = ms(); post('mail', 10, 'Held through a restart', when=t); time.sleep(1.5); go_home(); n = held_line()
    kill(); check('count survives a restart', held_line() == n and n > 0, f'{n} -> {held_line()}')
    jump(8 * 3600 + 2); back('back when the process restarted during the hold', ['mail:10'])
    post('mail', 10, 'Held through a restart', when=t); time.sleep(1.5); back('and stays when reposted', ['mail:10'])


def eight_dead():
    """The process is gone at the moment the hold ends."""
    t = ms(); post('mail', 11, 'Returned while Parem was down', when=t); time.sleep(1.5)
    now = int(sh('date +%s')); sh(f"kill -9 $(pidof {PKG}); date @{now + 8 * 3600 + 2}"); time.sleep(6)
    go_home(); back('back although Parem was down', ['mail:11'], 'dead'); check('count', None, held_line())
    jump(1200); post('mail', 11, 'Returned while Parem was down', when=t); time.sleep(1.5)
    back('stays when reposted 20 minutes later', ['mail:11'])


def eight_reboot():
    t = ms(); post('mail', 12, 'Before the restart', when=t); post('chat', 3, 'Cat', style='chat', when=t, group='g', sum=True)
    time.sleep(2); go_home(); check('count before reboot', None, held_line()); state('before-reboot')
    jump(8 * 3600 - 600); clock, host = int(sh('date +%s')), time.time()
    adb('reboot'); time.sleep(5); adb('wait-for-device', timeout=180)
    for _ in range(90):
        if sh('getprop sys.boot_completed') == '1': break
        time.sleep(2)
    time.sleep(12); root(); check('clock after reboot', None, sh('date'))
    sh(f'date @{int(clock + time.time() - host)}'); time.sleep(3)
    sh('input keyevent KEYCODE_WAKEUP'); sh('wm dismiss-keyguard'); sh('svc power stayon true'); go_home(); time.sleep(3); shot('home-after-reboot')
    check('Parem is Home after reboot', PKG in top(), top()); check('count after reboot, nothing posted yet', None, held_line())
    post('mail', 12, 'Before the restart', when=t); time.sleep(2); a, h = state('after-reboot')
    check('its repost waits for the rest of the hold', 'mail:12' in lab(h) and 'mail:12' not in lab(a), dict(shade=lab(a), held=lab(h)))
    go_home(); check('it is counted', None, held_line()); check('listed', None, quiet_list('after-reboot')); go_home()
    left = clock + 600 - int(sh('date +%s')); jump(left + 5)
    back('back after the hold', ['mail:12'], 'reboot-returned'); shade('reboot')
    post('mail', 12, 'Before the restart', when=t); time.sleep(1.5); back('and stays when reposted', ['mail:12'])
    post('chat', 3, 'Cat', style='chat', when=t, group='g', sum=True); time.sleep(1.5); a, h = state()
    check('chat first reposted after its hold', None, 'shade' if 'chat:3' in lab(a) else 'held again')
    go_home(); shot('home-end')


# ---------------------------------------------------------------- groups released before their hold ends

def early_allow():
    start(); t = ms()
    post('chat', 1, 'Chat', style='chat', many=2, when=t, group='g', sum=True)
    post('mail', 1, 'Letter', when=t, group='m', sum=True); post('shop', 1, 'Plain item', when=t)
    time.sleep(2); a, h = state('early-held'); check('held', None, dict(shade=lab(a), held=lab(h))); shade('early-held')
    quiet_list('early'); go_home(); shot('home-early'); check('count', held_line() == 4, held_line())
    quiet_settings(); tap('Rules'); tap('Allowed apps'); time.sleep(0.6); tap('Lab Chat'); tap('Save'); time.sleep(5)
    back('allowing an app brings its grouped chats back', ['chat:1', 'chat:2'], 'early-allowed'); shade('early-allowed')
    go_home(); check('count after allowing', held_line() == 2, held_line())
    check('list after allowing', None, quiet_list('after-allowing')); go_home()
    post('chat', 1, 'Chat 1', style='chat', when=ms(), text='Are you there', group='g', sum=True); time.sleep(2)
    back('a new message in that chat, app now allowed', ['chat:1']); shade('early-new-message')


def early_dismissed():
    post('news', 1, 'x', cancel=True); post('shop', 2, 'Will be dismissed', when=ms()); time.sleep(1.5)
    quiet_list('to-dismiss'); tap('Dismiss all'); time.sleep(1); go_home(); check('count after Dismiss all', held_line() == 0, held_line())
    post('mail', 1, 'Second letter', when=ms(), group='m', sum=True); time.sleep(2); go_home(); check('one new held', held_line() == 1, held_line())


def early_off():
    quiet_settings(); tap('Turn off filter'); time.sleep(0.3); shot('early-turned-off'); time.sleep(1); shot('early-turned-off-later'); time.sleep(4)
    back('turning off brings the grouped letter back', ['mail:1'], 'early-off'); a, h = state()
    check('dismissed items come back when turned off', None, [k for k in lab(a) if k.startswith('shop')]); shade('early-off')
    post('mail', 1, 'Third letter', when=ms(), group='m', sum=True); time.sleep(2)
    back('a new letter with the filter off', ['mail:1'], 'early-off-new'); shade('early-off-new')


def free(name):
    """Release what Android still holds the other way round: each group summary first, then its children."""
    sh('cmd notification allow_listener lab.news/lab.Freer'); time.sleep(2)
    r = sh('am broadcast -f 0x10000020 -n lab.news/lab.Post --ez free true'); time.sleep(4)
    a, h = state(name); check('released summary first', not h, dict(answer=r.split('data=')[-1], shade=lab(a), held=lab(h))); shade(name)
    sh('cmd notification disallow_listener lab.news/lab.Freer')


def early_free():
    free('early-freed')


main({'eight': [eight_start, eight_kill, eight_dead, eight_reboot], 'early': [early_allow, early_dismissed, early_off, early_free],
      'basic': [basic_on, basic_posts, basic_list, basic_rules, basic_burst, basic_revoked, basic_off, early_free],
      'ret': [ret_start, ret_return, ret_repost, ret_kill, ret_off]})
