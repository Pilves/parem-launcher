import os, json
if json.loads(os.environ.get('LEG_JSON', '{}')).get('part') == 'update': os.environ['LAB_PKG'] = 'com.parem.launcher'
from lab import *

LISTENER = f'{PKG}/com.parem.launcher.helper.notifications.QuietNotificationListener'
API = LEG.get('api', 0)
NOW = 0
USER_ENDS = {}  # short key: when a snooze of the user ends, for fire()
HOUR = 3600
HELD = r'Held notifications: (\d+)'
APPS = ('chat', 'mail', 'news', 'shop')


# ---------------------------------------------------------------- the helper apps and what Android holds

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
    if 'data="posted"' not in r and not kw.get('snooze'): check(f'helper could not post {app} {id}', None, r)
    return r


def chat(id, title, when, app='chat', group='g', **kw):
    """A chat message the way chat apps post it: with its group summary."""
    post(app, id, title, style='chat', when=when, group=group, sum=True, **kw)


def short(key):
    p = key.split('|')
    return p[1].replace('lab.', '') + ':' + p[2]


def state(save=None):
    """Keys in the shade and keys Android holds."""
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


def due():
    """When Android will bring each held item back, in seconds. Android 11 and later."""
    raw = sh('dumpsys notification --noredact'); i = raw.find('Pending snoozed notifications')
    return {} if i < 0 else {short(k): round(int(t) / 1000) for k, t in re.findall(r'(\d+\|lab\.\w+\|-?\d+\|[^ |]*\|\d+)\s+(?:until:\s*)?(\d{13})', raw[i:i + 6000])}


def lab(keys):
    return sorted(short(k) for k in keys if '|lab.' in k)


def now(): return float(sh('date +%s.%N')[:14])


def watch(what, want, never=(), apart=(), limit=12, settle=4, name=None):
    """Wait until everything wanted is in the shade and out of Android's snoozed list, then see that it stays."""
    t0 = time.time(); came = {}; seen = set()
    while True:
        a, h = map(lab, state()); t = round(time.time() - t0, 1)
        for k in a: came.setdefault(k, t)
        seen |= {k for k in never if k in a}
        if all(k in a and k not in h for k in want) or t > limit: break
        time.sleep(0.2)
    time.sleep(settle); a, h = map(lab, state(name))
    ok = all(k in a and k not in h for k in want) and not any(k in a for k in never) and not any(k in h for k in apart)
    return check(what, ok, dict(came={k: v for k, v in came.items() if k in want}, passing=sorted(seen), shade=a, held=h))


def samples(seconds):
    """What is in the shade, every time that changes."""
    out, t0, last = [], time.time(), None
    while time.time() - t0 < seconds:
        a, h = map(lab, state())
        if (a, h) != last: out.append((round(time.time() - t0, 1), a, h)); last = (a, h)
    return out


def snooze(app, id, minutes):
    """The user snoozes an item in the shade."""
    if API < 30:
        USER_ENDS[f'{app}:{id}'] = int(sh('date +%s')) + minutes * 60; return sh(f'am broadcast -f 0x10000020 -n lab.news/lab.Post --ei id {id} --ei snooze {int(minutes * 60000)} --es app lab.{app}')
    key = next((k for k in state()[0] if short(k) == f'{app}:{id}'), None)
    return sh(f"cmd notification snooze --for {int(minutes * 60000)} '{key}'") if key else 'not in the shade'


def store():
    """What Parem stored about its holds."""
    f = 'shared_prefs/com.parem.launcher.quiet_keys.xml'
    raw = sh(f'cat /data/data/{PKG}/{f}') if PKG == 'com.parem.launcher' else sh(f'run-as {PKG} cat {f}')
    return {m[0].split('|')[0] + ' ' + short(m[0].split(':', 1)[1]): int(m[1]) for m in re.findall(r'name="([^"]+)" value="(\d+)"', raw)}


# ---------------------------------------------------------------- time

def goto(second):
    sh(f'date @{int(second)}'); log('now', sh('date'))
    if API < 30: fire()


def fire():
    """Android 10 counts holds without the clock, so moving it ends none. Send what its alarm would send for each hold that is over."""
    keys = state()[1]; t = int(sh('date +%s')); ends = {k.split(' ', 1)[1]: v / 1000 + 8 * HOUR for k, v in store().items() if k.startswith('snoozed')}; ends.update(USER_ENDS)
    first = min(ends.values(), default=0)
    for k in keys:
        if ends.get(short(k), first) <= t:
            sh(f"am broadcast -a SnoozeHelper.EVALUATE -d 'repost:/{k.replace('|', '%7C')}' --es key '{k}' --ei userId 0"); USER_ENDS.pop(short(k), None)


def jump(seconds): goto(int(sh('date +%s')) + seconds)


def zone(lead):
    """Make local time lead seconds before 18:00: by time zone, or by the clock from Android 14."""
    global NOW
    s = int(sh('date +%s')); sh('settings put global auto_time_zone 0'); sh('settings put global auto_time 0')
    if API >= 34:
        sh('cmd alarm set-timezone Etc/UTC')
        t = s - s % 86400 + 18 * HOUR - lead
        if t < s: t += 86400
        goto(t); time.sleep(2); return
    off = round((18 * HOUR - lead - s % 86400) / 60)
    off = (off + 720) % 1440 - 720
    NOW = off * 60
    tz = 'GMT%s%02d:%02d' % ('+' if off >= 0 else '-', *divmod(abs(off), 60))
    r = sh('cmd alarm set-timezone ' + tz); time.sleep(1)
    check('time zone', None, f"{tz} {r} {sh('getprop persist.sys.timezone')} {sh('date')}")


def local():
    return (int(sh('date +%s')) + NOW) % 86400


def six():
    """The next 18:00 as an epoch second."""
    s = int(sh('date +%s')); return s + (18 * HOUR - (s + NOW) % 86400) % 86400


# ---------------------------------------------------------------- Parem

def shade(name, dump=False):
    sh('cmd statusbar expand-notifications'); time.sleep(1.5)
    s = shot('shade-' + name, dump)
    sh('cmd statusbar collapse'); time.sleep(1)
    return s


def held_line(nodes=None):
    for n in tree() if nodes is None else nodes:
        m = re.search(HELD, n.text)
        if m: return int(m.group(1))
    return 0


def go_home():
    key('HOME'); time.sleep(1); key('HOME'); time.sleep(0.8)


def count(what, want, seconds=6):
    """The number on Home after returning to it."""
    go_home(); t0 = time.time(); n = held_line()
    while n != want and time.time() - t0 < seconds: n = held_line()
    return check(what, n == want, f'{n}, wanted {want}, {time.time() - t0:.1f}s after returning')


def quiet_settings():
    go_home(); home_menu(); tap('Settings'); tap('Calm'); tap('Quiet notifications'); time.sleep(0.4)


def rules(): quiet_settings(); tap('Rules'); time.sleep(0.4)


def quiet_list(name):
    """The rows of the quiet list, opened from Home when the count is there."""
    go_home()
    n = next((n for n in tree() if re.search(HELD, n.text)), None)
    if n: tap(n)
    else: quiet_settings(); tap('Quiet list')
    time.sleep(0.5); shot('list-' + name, dump=True)
    return [t for t in texts(pkg=PKG) if t.startswith(('Lab ', 'lab.')) or 'Nothing waiting' in t]


def listed(what, want, name):
    rows = quiet_list(name); short_rows = sorted(r.split(': ', 1)[-1] for r in rows if 'Nothing' not in r)
    go_home(); return check(what, short_rows == sorted(want), rows)


def helpers():
    for n in APPS:
        install(build(f'lab-{n}.apk'))
        if API >= 33: sh(f'pm grant lab.{n} android.permission.POST_NOTIFICATIONS')
        sh(f'am start -W -n lab.{n}/lab.Main')
    go_home()


def turn_on(allow='Lab News', name='on'):
    quiet_settings(); shot(name + '-pick', dump=True)
    if allow: tap(allow)
    tap('Continue'); time.sleep(0.6); shot(name + '-disclosure', dump=True)
    tap('Agree'); time.sleep(2); go_home()


def let_go():
    """End every hold by moving the clock just past it. Parem would hide an item again that comes back much later."""
    for _ in range(6):
        if not state()[1]: return
        goto(max(due().values(), default=int(sh('date +%s')) + 8 * HOUR) + 5); time.sleep(3)


def fresh(allow='Lab News', apk=None):
    """A new installation with the filter on. Removing the apps also clears what Android holds."""
    let_go()  # Android keeps holds of apps that are gone
    for p in [PKG] + ['lab.' + n for n in APPS]: adb('uninstall', p)
    root(); sh('settings put global auto_time 0'); sh('settings put global auto_time_zone 0')
    install(*([apk] if apk else [])); launch(); tap('Not now')
    if find('Done'): tap('Done')
    set_home(); key('HOME'); time.sleep(1)
    helpers(); sh('cmd notification allow_listener ' + LISTENER); turn_on(allow)
    a, h = map(lab, state()); check('a clean start', not a and not h, dict(shade=a, held=h))


def turn_off(name):
    quiet_settings(); tap('Turn off filter'); time.sleep(0.3); shot(name + '-turned-off'); time.sleep(0.8); shot(name + '-turned-off-later')


def allow(*labels, name='allow'):
    rules(); tap('Allowed apps'); time.sleep(0.6)
    for l in labels: tap(l)
    tap('Save'); time.sleep(0.2); shot(name + '-saved'); time.sleep(0.8); shot(name + '-saved-later')


def bring_back(choice=None, name='bring-back'):
    """Rules, Bring back, then a set time (18:00 is offered first) or eight hours. Ends on whatever is in front."""
    rules(); tap('Bring back'); time.sleep(0.5); shot(name, dump=True)
    if choice: tap(choice); time.sleep(0.8); shot(name + '-chosen', dump=True); return
    tap('At a set time…'); time.sleep(0.8); shot(name + '-picker', dump=True)
    tap('OK', scroll=False); time.sleep(1); shot(name + '-chosen', dump=True)


def kill():
    pid = sh('pidof ' + PKG); sh(f'kill -9 {pid}'); time.sleep(4)
    new = sh('pidof ' + PKG); check('process killed', bool(pid) and pid != new, f'{pid} -> {new}')
    go_home(); time.sleep(3)


class Film:
    """Records the screen with Android's clock on it."""
    def __init__(self, name, seconds):
        w, h = size(); k = 1080 / 2 / w; self.name, self.seconds, self.marks = name, seconds, []
        self.p = subprocess.Popen(['adb', 'shell', f'screenrecord --bugreport --time-limit {seconds} --size {int(w*k)//2*2}x{int(h*k)//2*2} /data/local/tmp/film.mp4'])
        time.sleep(1.5); self.mark('start')

    def mark(self, what): self.marks.append(sh("date '+%H:%M:%S.%3N'") + ' ' + what)

    def end(self):
        self.p.wait(self.seconds + 40); adb('pull', '/data/local/tmp/film.mp4', OUT / f'film-{self.name}.mp4', timeout=120)
        (OUT / f'film-{self.name}.txt').write_text('\n'.join(self.marks)); check('film ' + self.name, None, ' / '.join(self.marks))


# ---------------------------------------------------------------- 1. groups released early

def hold_groups():
    t = ms(); chat(1, 'Ann', t); chat(2, 'Bob', t)
    post('mail', 1, 'Letter', when=t, group='m', sum=True); post('shop', 1, 'Plain item', when=t); time.sleep(2)
    a, h = map(lab, state('held')); ids = ('chat:1', 'chat:2', 'mail:1', 'shop:1')
    check('all four are held', all(k in h and k not in a for k in ids), dict(shade=a, held=h, due=due()))
    count('count right after holding', 4)


def new_message(what, id, text, **kw):
    """A new message must show at once and stay."""
    chat(id, {1: 'Ann', 2: 'Bob', 3: 'Cat'}.get(id, 'Dan'), ms(), text=text, **kw)
    watch(what, [f"{kw.get('app', 'chat')}:{id}"], limit=8, settle=5, name=text)
    check(what + ', with its text', text in (OUT / f'dumpsys-{text}.txt').read_text(), text)


def groups_allow():
    fresh(); hold_groups(); shade('held')
    allow('Lab Chat'); watch('(a) allowing the app brings both chats back', ['chat:1', 'chat:2'], apart=['chat:100', 'chat:1', 'chat:2'], never=['mail:1', 'shop:1'], name='allowed')
    shade('allowed'); count('(a) count', 2); listed('(a) list', ['Letter', 'Plain item'], 'allowed')
    new_message('(a) a new message in the same chat shows', 1, 'AreYouThere'); shade('allowed-new')


def groups_off():
    fresh(); hold_groups()
    turn_off('off'); watch('(b) turning off brings everything back', ['chat:1', 'chat:2', 'mail:1', 'shop:1'], apart=['chat:100', 'mail:100'], name='off')
    check('(b) nothing stays snoozed', not state()[1], state()[1]); shade('off'); count('(b) no count', 0)
    new_message('(b) a new message in the same chat shows', 2, 'SeeYouAtSix'); shade('off-new')


def groups_time():
    fresh(); zone(170); hold_groups(); at = six()
    bring_back(); check('(c) Rules shows the time', bool(find('Every day at', exact=False)), texts(pkg=PKG)[-8:]); go_home()
    d = due(); check('(c) Android has the new time for all', bool(d) and all(abs(v - at) <= 3 for v in d.values()), {k: v - at for k, v in d.items()})
    left = at - int(sh('date +%s')); check('(c) seconds left when ready', left > 12, left)
    if left > 14: time.sleep(left - 14)
    f = Film('at-six', 40); a, h = map(lab, state()); check('(c) nothing back early', not any(k in a for k in ('chat:1', 'chat:2', 'mail:1', 'shop:1')), dict(shade=a, held=h))
    time.sleep(max(0, at - now()))
    watch('(c) all back at the new time', ['chat:1', 'chat:2', 'mail:1', 'shop:1'], name='at-six'); check('(c) nothing stays snoozed', not state()[1], state()[1])
    f.end(); shade('at-six'); count('(c) no count', 0)


# ---------------------------------------------------------------- 2. a second chat while the first and the summary are held

def second():
    fresh(); T = int(sh('date +%s')); chat(1, 'Ann', T * 1000); time.sleep(3)
    a, h = map(lab, state()); check('first chat and summary held', 'chat:1' in h and 'chat:100' in h, dict(shade=a, held=h)); count('one held', 1)
    chat(2, 'Bob', ms()); time.sleep(2); a, h = map(lab, state('second'))
    check('the second is held too', 'chat:2' in h and 'chat:2' not in a, dict(shade=a, held=h, due={k: v - T for k, v in due().items()}, stored=store()))
    count('two held', 2); shot('home-two'); listed('both listed', ['Ann', 'Bob'], 'two')
    goto(T + 1800); post('chat', 3, 'Cat', style='chat', when=ms(), group='g'); time.sleep(2); a, h = map(lab, state())
    check('a third half an hour later, without a new summary', 'chat:3' in h and 'chat:3' not in a, dict(shade=a, held=h, due={k: v - T for k, v in due().items()}))
    count('three held', 3); listed('three listed', ['Ann', 'Bob', 'Cat'], 'three')
    goto(T + 8 * HOUR - 60); a, h = map(lab, state()); check('nothing back a minute early', not any(k in a for k in ('chat:1', 'chat:2', 'chat:3')), dict(shade=a, held=h))
    goto(T + 8 * HOUR + 12); watch('the first two are back after eight hours', ['chat:1', 'chat:2'], name='second-back')
    a, h = map(lab, state()); check('the third at that time', None, dict(shade=a, held=h, due={k: v - T for k, v in due().items()}))
    count('count then', 0 if 'chat:3' in a else 1)
    goto(T + 1800 + 8 * HOUR + 60); watch('all three back after the last hold', ['chat:1', 'chat:2', 'chat:3'], name='third-back'); shade('third-back')
    check('nothing stays snoozed', not state()[1], state()[1]); count('no count', 0)


def second_again():
    """After the return: unchanged reposts stay, a new message is held and counted, and allowing brings a second chat back."""
    t = ms(); chat(1, 'Ann', t, text='Once more'); time.sleep(3); chat(3, 'Cat', ms(), text='Me too'); time.sleep(2)
    a, h = map(lab, state()); check('new messages after the return are held again', all(k in h and k not in a for k in ('chat:1', 'chat:3')), dict(shade=a, held=h))
    count('two held again', 2); listed('both listed again', ['Ann', 'Cat'], 'again')
    allow('Lab Chat', name='second-allow'); watch('allowing brings a second chat back', ['chat:1', 'chat:3'], apart=['chat:100'], name='second-allowed'); count('no count after allowing', 0)


def late(summary=True):
    """Two chats in the shade get new messages two hours apart. The second comes with or without a new summary."""
    w = 'with' if summary else 'without'; fresh(); t = ms(); chat(1, 'Ann', t); chat(2, 'Bob', t); time.sleep(2); goto(t / 1000 + 8 * HOUR + 12); watch('both back', ['chat:1', 'chat:2'])
    T = int(sh('date +%s')); post('chat', 1, 'Ann', style='chat', when=ms(), group='g', text='First', sum=summary); time.sleep(2); goto(T + 2 * HOUR); post('chat', 2, 'Bob', style='chat', when=ms(), group='g', text='Second', sum=summary); time.sleep(2)
    a, h = map(lab, state('late-held-' + w)); check(w + ' summary: both held, two hours apart', 'chat:1' in h and 'chat:2' in h, dict(shade=a, held=h, due={k: v - T for k, v in due().items()})); count('two held', 2); shade('late-' + w)
    goto(T + 8 * HOUR + 30); watch(w + ' summary: the first is back when its own hold ends', ['chat:1'], name='late-first-' + w); check('due then', None, {k: v - T for k, v in due().items()}); count('one left', 1); listed('only the second is listed', ['Bob'], 'late-' + w)
    goto(T + 10 * HOUR + 30); watch('both back at the end', ['chat:1', 'chat:2'], name='late-second-' + w); check('nothing stays snoozed', not state()[1], state()[1])


def late_without(): late(False)


# ---------------------------------------------------------------- 3. items the user dealt with

def dealt_with(**kw):
    t = ms(); chat(1, 'Ann', t, **kw); chat(2, 'Bob', t); chat(3, 'Cat', t); post('mail', 1, 'Letter', when=t); post('shop', 1, 'Plain item', when=t); time.sleep(2)
    count('five held', 5); quiet_list('before-open'); tap('Lab Chat: Ann'); time.sleep(1.5); shot('opened'); count('four after opening one', 4)
    quiet_list('before-dismiss'); tap('Dismiss all'); time.sleep(1); count('none after Dismiss all', 0)
    post('mail', 2, 'Still waiting', when=ms()); chat(4, 'Dan', ms()); time.sleep(2); count('two new ones wait', 2); return t


GONE = ['chat:1', 'chat:2', 'chat:3', 'mail:1', 'shop:1']


def after_release(what, want):
    s = samples(9); a, h = map(lab, state()); passing = {k: [t for t, x, _ in s if k in x] for k in GONE}
    check(what + ': dealt-with items do not stay', not any(k in a for k in GONE), dict(shade=a, held=h, seen_at={k: v for k, v in passing.items() if v}))
    check(what + ': waiting items are back', all(k in a for k in want), a); return h


def dismiss_off():
    fresh(); dealt_with(); turn_off('dismissed'); h = after_release('turning off', ['mail:2', 'chat:4'])
    check('turning off: nothing stays snoozed', not h, h); shade('dismissed-off')
    new_message('a new message in a dismissed chat shows', 2, 'HelloAgain'); new_message('a new message in the opened chat shows', 1, 'AndMeToo')
    post('mail', 1, 'New letter', when=ms()); post('shop', 1, 'New item', when=ms()); watch('new posts under dismissed keys show', ['mail:1', 'shop:1'])


def agree():
    """The last button. Android 16 takes the access away when the filter goes off, and then it opens Android's page."""
    n = find('Agree') or find('Agree and open settings'); return n


def finish_on():
    """Complete whatever is left of turning the filter on."""
    n = find('Continue')
    if n: tap(n); time.sleep(0.8)
    n = agree()
    if n: tap(n); time.sleep(1.5)
    if 'settings' in top().lower():
        shot('access-again'); sh('cmd notification allow_listener ' + LISTENER); key('BACK'); time.sleep(1); return 'access had to be given again'
    return 'by hand' if n else ''


def quick():
    """Off and on again within the two seconds the listener may stay, and just after. Smaller text and no animations, so that every button is there at once."""
    fresh(); sh('wm density 340'); sh('settings put system font_scale 0.85')
    for a in ('window_animation_scale', 'transition_animation_scale', 'animator_duration_scale'): sh(f'settings put global {a} 0')
    time.sleep(3); go_home(); quiet_settings(); off = find('Turn off filter').centre; tap('Turn off filter'); time.sleep(3)
    row = find('Quiet notifications').centre; tap('Quiet notifications'); time.sleep(0.8); go = find('Continue').centre; tap('Continue'); time.sleep(0.8)
    n = agree(); yes = n.centre; check('the last button after turning off', None, n.text); shot('quick-disclosure'); r = finish_on(); time.sleep(2); check('on again the normal way', None, (r, off, row, go, yes))
    for plan in ((0.3, 1.1, 1.6), (0.3, 1.2, 1.75), (0.3, 1.35, 1.9), (0.3, 1.5, 2.3), (2.4, 3.6, 4.6)):
        t = ms(); n = f'{plan[-1]}'
        post('shop', 7, 'Dismissed ' + n, when=t); time.sleep(1.5); quiet_list('quick-' + n); tap('Dismiss all'); time.sleep(0.6); post('mail', 7, 'Waiting ' + n, when=t); time.sleep(1.5); a, h = map(lab, state()); check(f'{n}s: both held first', 'shop:7' in h and 'mail:7' in h, dict(shade=a, held=h))
        quiet_settings()
        sh(f'input tap {off[0]} {off[1]} & ' + ' '.join(f'(sleep {w}; input tap {x} {y}) &' for w, (x, y) in zip(plan, (row, go, yes))) + ' wait')
        time.sleep(0.4); shot('quick-after-' + n); left = [x for x in ('Continue', 'Agree', 'Agree and open settings') if find(x)]; page = top()
        check(f'off and on again after {n}s: the taps went through', (not left and PKG in page) or None, (left, page)); r = finish_on(); time.sleep(4); shot('quick-settled-' + n, dump=True)
        a, h = map(lab, state()); check(f'{n}s: dismissed item gone, waiting one back {r}', 'shop:7' not in a and 'mail:7' in a, dict(shade=a, held=h))
        t = ms(); post('chat', 9, 'After ' + n, style='chat', when=t); time.sleep(2); a, h = map(lab, state('quick-' + n))
        check(f'{n}s: a new item is held {r}', 'chat:9' in h and 'chat:9' not in a, dict(shade=a, held=h)); count(f'{n}s: it is counted', 1); listed(f'{n}s: it is listed', ['After ' + n], 'quick-after-' + n)
        for app, i in (('chat', 9), ('mail', 7)): post(app, i, 'x', cancel=True)
        go_home()
        if held_line(): quiet_list('quick-clear-' + n); tap('Dismiss all', scroll=False); time.sleep(0.5)
    sh('wm density reset'); sh('settings put system font_scale 1.0')


def dismiss_allow():
    fresh(); t = dealt_with(read=True); allow('Lab Chat', 'Lab Mail', name='dismissed'); h = after_release('allowing', ['mail:2', 'chat:4']); shade('dismissed-allow')
    check('allowing: nothing of these apps stays snoozed', not any(k.startswith(('chat', 'mail')) for k in h), h)
    new_message('allowed: a new message in a dismissed chat shows', 2, 'HelloAgain')
    shade('dismissed-allow-mid'); time.sleep(6); chat(1, 'Ann', t, text='SameTime'); watch('allowed: the app cleared the opened chat and posts a new message with the same time', ['chat:1'], settle=5)
    chat(3, 'Cat', t, text='SameTimeToo'); watch('allowed: a new message with the same time in a dismissed chat', ['chat:3'], settle=5); shade('dismissed-allow-new')


# ---------------------------------------------------------------- 4. the hold ends: eight hours, a set time, a killed process, a reboot

def reposts(what, when):
    for _ in range(2):
        chat(1, 'Ann', when); chat(2, 'Bob', when); post('mail', 1, 'Letter', when=when); time.sleep(1.5)
    watch(what, ['chat:1', 'chat:2', 'mail:1'], limit=1, settle=2)


def held_again(what, id=2):
    chat(id, 'Bob', ms(), text='Really new'); time.sleep(2); a, h = map(lab, state())
    check(what, f'chat:{id}' in h and f'chat:{id}' not in a, dict(shade=a, held=h)); count('and counted', 1)


def eight_hours():
    fresh(); T = ms(); chat(1, 'Ann', T); chat(2, 'Bob', T); post('mail', 1, 'Letter', when=T); post('mail', 2, 'To be opened', when=T); time.sleep(2)
    quiet_list('eight'); tap('Lab Mail: To be opened'); time.sleep(1); count('three held', 3)
    goto(T / 1000 + 8 * HOUR - 120); time.sleep(4); a, h = map(lab, state()); check('still held two minutes before', not any(k in a for k in ('chat:1', 'chat:2', 'mail:1')), dict(shade=a, held=h))
    count('count two minutes before', 3); goto(T / 1000 + 8 * HOUR + 12)
    watch('back after eight hours', ['chat:1', 'chat:2', 'mail:1'], never=['mail:2'], name='eight'); check('nothing stays snoozed', not state()[1], state()[1])
    shade('eight'); count('count gone', 0); reposts('unchanged reposts stay', T); held_again('a really new message is held again')
    kill(); count('count after a restart', 1); chat(1, 'Ann', T); post('mail', 1, 'Letter', when=T)
    watch('unchanged reposts stay after a restart', ['chat:1', 'mail:1'], limit=1); post('mail', 1, 'A new letter', when=ms()); time.sleep(2)
    a, h = map(lab, state()); check('a new letter after a restart is held', 'mail:1' in h and 'mail:1' not in a, dict(shade=a, held=h)); count('two held', 2)
    jump(8 * HOUR + 12); watch('back when the process restarted during the hold', ['chat:2', 'mail:1']); check('nothing stays snoozed', not state()[1], state()[1]); count('count gone', 0)


def dead():
    """The process is gone at the moment the hold ends."""
    t = ms(); post('shop', 5, 'Back while Parem was down', when=t); chat(5, 'Eve', t); time.sleep(2); count('two held', 2)
    s = int(sh('date +%s')); sh(f'kill -9 $(pidof {PKG}); date @{s + 8 * HOUR + 12}'); (fire() if API < 30 else None); time.sleep(4); go_home()
    watch('back although Parem was down', ['shop:5', 'chat:5'], name='dead'); count('count', 0)
    jump(1200); post('shop', 5, 'Back while Parem was down', when=t); chat(5, 'Eve', t); watch('they stay when reposted 20 minutes later', ['shop:5', 'chat:5'], limit=1)


def reboot():
    """Restart the phone ten minutes before the holds end. The emulator's clock starts from the host again."""
    t = ms(); post('mail', 12, 'Before the restart', when=t); chat(13, 'Fay', t); time.sleep(2); count('two held before the restart', 2); end = max(due().values(), default=t / 1000 + 8 * HOUR)
    goto(end - 600); clock, host = int(sh('date +%s')), time.time(); time.sleep(3)
    adb('reboot'); time.sleep(5); adb('wait-for-device', timeout=180)
    for _ in range(90):
        if sh('getprop sys.boot_completed') == '1': break
        time.sleep(2)
    time.sleep(12); root(); goto(clock + time.time() - host); time.sleep(3)
    sh('input keyevent KEYCODE_WAKEUP'); sh('wm dismiss-keyguard'); sh('svc power stayon true'); go_home(); time.sleep(3); shot('home-after-reboot')
    check('Parem is Home after the restart', PKG in top(), top()); check('count before the apps post again', None, held_line())
    post('mail', 12, 'Before the restart', when=t); chat(13, 'Fay', t); time.sleep(2); a, h = map(lab, state('after-reboot'))
    check('reposts wait for the rest of the hold', all(k in h and k not in a for k in ('mail:12', 'chat:13')), dict(shade=a, held=h, due={k: v - end for k, v in due().items()}))
    check('stored end of the hold after the restart, seconds after the first end', None, {k: round(v / 1000 + 8 * HOUR - end) for k, v in store().items()})
    count('counted after the restart', 2); listed('listed after the restart', ['Before the restart', 'Fay'], 'after-reboot')
    goto(end + 12); watch('back when the hold ends', ['mail:12', 'chat:13'], name='reboot-back'); check('nothing stays snoozed', not state()[1], state()[1])
    post('mail', 12, 'Before the restart', when=t); chat(13, 'Fay', t); watch('and stay when reposted', ['mail:12', 'chat:13'], limit=1); shade('reboot')
    post('mail', 12, 'A new one', when=ms()); time.sleep(2); a, h = map(lab, state()); check('a really new one is held', 'mail:12' in h and 'mail:12' not in a, dict(shade=a, held=h)); count('one held', 1)


def set_time():
    fresh(); zone(3 * HOUR); bring_back(); go_home(); T = ms(); at = six(); chat(1, 'Ann', T); chat(2, 'Bob', T); post('mail', 1, 'Letter', when=T); time.sleep(2)
    d = due(); check('due at 18:00', all(abs(v - at) <= 3 for v in d.values()), {k: v - at for k, v in d.items()}); count('three held', 3)
    goto(at - 120); time.sleep(4); a, h = map(lab, state()); check('still held at 17:58', not any(k in a for k in ('chat:1', 'chat:2', 'mail:1')), dict(shade=a, held=h))
    goto(at + 5); watch('back at 18:00', ['chat:1', 'chat:2', 'mail:1'], name='set-time'); check('nothing stays snoozed', not state()[1], state()[1]); count('count gone', 0)
    reposts('unchanged reposts stay', T); held_again('a really new message is held again'); d = due(); check('until tomorrow at 18:00', all(abs(v - at - 86400) <= 3 for v in d.values()), {k: v - at for k, v in d.items()})
    kill(); count('count after a restart', 1); chat(1, 'Ann', T); watch('unchanged repost stays after a restart', ['chat:1'], limit=1)
    goto(at + 86400 + 5); watch('back the next day', ['chat:2']); count('count gone', 0)


# ---------------------------------------------------------------- 5. an item the user snoozed in Android

def user_snooze():
    fresh(allow=None)
    if API < 30: sh('cmd notification allow_listener lab.news/lab.Freer')
    t = ms()
    for app in APPS: chat(1, 'Xena', t, app=app); chat(2, 'Yuri', t, app=app)
    chat(21, 'Only', t, app='mail', group='k', sumid=200); time.sleep(2); count('nine held', 9)
    goto(t / 1000 + 8 * HOUR + 12); mine = [a + ':1' for a in APPS]; other = [a + ':2' for a in APPS]
    watch('all back after eight hours', mine + other + ['mail:21']); zone(4 * HOUR); time.sleep(2)
    # A missed call passes the filter, so Parem never held it.
    post('news', 1, 'Xena called', cat='missed_call', when=ms(), group='g', sum=True); time.sleep(1.5); a, h = map(lab, state()); check('missed call in the shade', 'news:1' in a, a)
    r = {x: snooze(x.split(':')[0], int(x.split(':')[1]), 90 if x == 'shop:1' else 40) for x in mine + ['mail:21']}; time.sleep(1); u = int(sh('date +%s'))
    a, h = map(lab, state('user-snoozed')); mydue = {k: v - u for k, v in due().items()}; check('the user snoozed five', all(k in h and k not in a for k in mine), dict(shade=a, held=h, due=mydue, answers=list(r.values())[:2]))
    count('none of them counted', 0)
    for app in APPS: chat(2, 'Yuri', ms(), app=app, text='New from Yuri')
    time.sleep(2); a, h = map(lab, state('user-and-parem')); d = {k: v - u for k, v in due().items()}
    check('Parem holds the new messages beside them', all(k in h and k not in a for k in other), dict(shade=a, held=h, due=d)); count('four counted', 4)
    listed('only those four listed', ['Yuri'] * 4, 'user-snoozed')
    same = lambda what: (lambda e: check(what, API < 30 or all(abs(e.get(k, 0) - mydue[k]) <= 3 for k in mine), {k: (mydue.get(k), e.get(k)) for k in e}))({k: v - u for k, v in due().items()})
    same('the times the user chose are unchanged')
    # The only child of a group takes the summary along. What happens to the next message there?
    chat(22, 'Next', ms(), app='mail', group='k', sumid=200); time.sleep(2); a, h = map(lab, state('only-child')); n = held_line() if go_home() is None else 0
    check('a message in a group whose summary the user snoozed', None, dict(shade=a, held=h, due={k: v - u for k, v in due().items()}, counted=n, list=quiet_list('only-child')))
    allow('Lab Chat', name='user'); watch('allowing brings only the held one back', ['chat:2'] if API >= 30 else [], never=['chat:1'], name='user-allowed'); same('unchanged after allowing')
    if API >= 30: bring_back(name='user-time'); go_home(); same('unchanged after choosing a time'); check('due now', None, {k: v - u for k, v in due().items()})
    a, h = map(lab, state()); check('user items still away', not any(k in a for k in mine), dict(shade=a, held=h))
    goto(u + 40 * 60 + 8); watch('the user items are back when their snooze ends', ['chat:1', 'mail:1', 'news:1', 'mail:21'], settle=15, limit=15, name='user-back'); shade('user-back')
    check('due then', None, {k: v - u for k, v in due().items()}); check('count then', None, held_line() if go_home() is None else 0); check('list then', None, quiet_list('user-back')); go_home()
    goto(u + 90 * 60 + 8); watch('the last user item is back', ['shop:1'], settle=8, name='user-last')
    if API >= 30:
        goto(six() + 5); watch('the held ones are back at the chosen time', ['mail:2', 'news:2', 'shop:2'], name='user-six'); check('due then', None, {k: v - u for k, v in due().items()}); shade('user-six')
        count('no count then', 0); check('list then', None, quiet_list('user-six')); go_home()
    turn_off('user'); watch('turning off brings the rest back', other if API >= 30 else [], name='user-off'); check('nothing stays snoozed after turning off', API < 30 or not state()[1], state()[1])


def user_restart():
    """Parem restarts while items the user snoozed are away."""
    fresh()
    if API < 30: sh('cmd notification allow_listener lab.news/lab.Freer')
    t = ms(); post('shop', 31, 'Read this later', when=t); chat(1, 'Xena', t); chat(2, 'Yuri', t); time.sleep(2); goto(t / 1000 + 8 * HOUR + 12); watch('all back', ['shop:31', 'chat:1', 'chat:2'])
    snooze('shop', 31, 40); snooze('chat', 1, 40); time.sleep(1); u = int(sh('date +%s')); chat(2, 'Yuri', ms(), text='New from Yuri'); time.sleep(2); a, h = map(lab, state()); check('two snoozed by the user, one held by Parem', all(k in h for k in ('shop:31', 'chat:1', 'chat:2')), dict(shade=a, held=h, due={k: v - u for k, v in due().items()}))
    count('one counted', 1); kill(); count('one counted after the restart', 1); listed('only the held one is listed after the restart', ['Yuri'], 'user-restart')
    allow('Lab Chat', name='user-restart'); watch('allowing does not end the user snooze early', ['chat:2'] if API >= 30 else [], never=['chat:1', 'shop:31'], name='user-restart-allowed')
    goto(u + 40 * 60 + 8); watch('the item the user snoozed is back and stays', ['shop:31', 'chat:1'], settle=8, name='user-restart-back'); check('list then', None, quiet_list('user-restart-back')); go_home()


# ---------------------------------------------------------------- 6. Android 10

def ten_early():
    fresh(); hold_groups(); T = int(sh('date +%s')); rules(); shot('ten-rules', dump=True); check('Rules has no Bring back', not find('Bring back') and bool(find('Allowed apps')), texts(pkg=PKG)[-8:])
    allow('Lab Chat', name='ten'); time.sleep(1); shot('ten-saved-last'); count('still counted after allowing', 4); listed('still listed after allowing', ['Ann', 'Bob', 'Letter', 'Plain item'], 'ten-allowed')
    chat(1, 'Ann', ms(), text='AreYouThere'); post('chat', 6, 'Zoe', style='chat', when=ms()); time.sleep(2); a, h = map(lab, state()); check('new message in a held chat, and another chat of the allowed app', None, dict(shade=a, held=h, list=quiet_list('ten-new')))
    turn_off('ten'); time.sleep(1.5); shot('ten-off-last'); a, h = map(lab, state()); check('after turning off', None, dict(shade=a, held=h)); count('no count when off', 0)
    goto(T + 8 * HOUR + 60); watch('all back when the hold ends, filter off', ['chat:1', 'chat:2', 'mail:1', 'shop:1'], name='ten-back'); check('nothing stays snoozed', not state()[1], state()[1]); shade('ten-back')


def ten_saved_time():
    f = f'shared_prefs/com.parem.launcher.xml'
    turn_on(allow=None, name='ten-again'); T = int(sh('date +%s')); soon = ((T + NOW) % 86400 // 60 + 10) % 1440
    sh('am start -W -a android.settings.SETTINGS'); time.sleep(1.5); sh(f'am force-stop {PKG}'); sh(f"run-as {PKG} sed -i 's#</map>#<int name=\"QUIET_RETURN_MINUTE\" value=\"{soon}\" /></map>#' {f}")
    check('a time ten minutes from now is stored', None, re.findall('QUIET_RETURN[^/]*', sh(f'run-as {PKG} cat {f}')) + [sh('date')]); go_home(); time.sleep(4); go_home()
    post('mail', 5, 'Held on ten', when=ms()); post('shop', 5, 'Plain on ten', when=ms()); time.sleep(2); a, h = map(lab, state()); check('held', 'mail:5' in h, dict(shade=a, held=h))
    s = store(); check('the stored hold is eight hours', bool(s) and any(abs(v / 1000 - int(sh('date +%s'))) < 60 for k, v in s.items() if 'mail:5' in k), dict(stored=s, now=sh('date +%s')))
    rules(); check('Rules still has no Bring back', not find('Bring back'), texts(pkg=PKG)[-8:]); go_home()
    goto(T + 15 * 60); time.sleep(6); a, h = map(lab, state()); check('the saved time is ignored', 'mail:5' in h and 'mail:5' not in a, dict(shade=a, held=h)); count('counted', 2)
    goto(T + 8 * HOUR + 120); watch('back after eight hours', ['mail:5', 'shop:5']); count('no count', 0)


# ---------------------------------------------------------------- 7. the number on Home

def count_idle():
    fresh(); go_home(); s = int(sh('date +%s')) % 60
    if s > 25: time.sleep(62 - s)
    f = Film('idle', 80); f.mark('post two'); t = ms(); chat(1, 'Ann', t); post('mail', 1, 'Letter', when=t); time.sleep(66); f.mark('end'); f.end(); shot('idle-end'); check('count on an idle Home', held_line() == 2, held_line())


def count_moves():
    f = Film('moves', 60)
    for i in range(2):
        f.mark('leave'); sh('am start -W -a android.settings.SETTINGS'); time.sleep(1.5)
        if i: f.mark('post a third'); post('shop', 1, 'Plain item', when=ms()); time.sleep(1)
        f.mark('home'); key('HOME'); time.sleep(2.5)
    f.mark('drawer'); swipe(0.5, 0.6, 0.5, 0.2); time.sleep(1.5); f.mark('back'); key('BACK'); time.sleep(2)
    f.mark('home again'); key('HOME'); time.sleep(1.5); f.mark('list'); n = next((n for n in tree() if re.search(HELD, n.text)), None)
    if n: tap(n); time.sleep(1.5)
    f.mark('back'); key('BACK'); time.sleep(2); f.mark('end'); f.end(); check('three held', held_line() == 3, held_line())


def count_kill():
    go_home(); s = int(sh('date +%s')) % 60
    if s > 15: time.sleep(62 - s)
    before = held_line(); f = Film('kill', 85); f.mark('kill'); pid = sh('pidof ' + PKG); sh(f'kill -9 {pid}'); t0 = time.time(); found = None
    while time.time() - t0 < 72 and found is None:
        if held_line() == before: found = time.time() - t0
    f.mark('count seen'); f.end(); check('count on an idle Home after the process restarted', found is not None and found < 10, f'{before} again after {found and round(found, 1)}s, top {top()}'); shot('after-kill')
    go_home(); check('count after pressing Home', held_line() == before, held_line())


def count_return():
    """The clock moves on by hours while Home has already planned its next count, as when the phone sleeps. Then the holds end with Home in front, idle."""
    let_go(); go_home(); check('nothing held', held_line() == 0, held_line()); time.sleep((68 - int(sh('date +%s')) % 60) % 60)
    t = ms(); chat(1, 'Ann', t); post('mail', 1, 'Letter', when=t); time.sleep(2); count('two held', 2); time.sleep(2); end = t / 1000 + 8 * HOUR
    goto(end - 40); go_home(); check('still counted before', held_line() == 2, held_line()); f = Film('return', 100); t0 = time.time(); gone_at = None
    while time.time() - t0 < 95 and gone_at is None:
        if held_line() == 0: gone_at = now() - end
    f.mark('no count seen'); f.end(); check('count leaves an idle Home within seconds', gone_at is not None and gone_at < 8, f'{gone_at and round(gone_at, 1)}s after the hold ended'); shot('after-return'); check('all back', None, list(map(lab, state())))


def count_off():
    chat(1, 'Ann', ms(), text='Again'); post('mail', 1, 'Again', when=ms()); time.sleep(2); count('two held', 2); turn_off('count'); key('HOME'); time.sleep(0.5); n = held_line(); check('no count right after turning off', n == 0, n); shot('home-off')


# ---------------------------------------------------------------- 7. update from 7.1.3 with items held

def update():
    fresh(apk='apk/v713.apk'); check('old version', None, re.findall(r'version\w+=\S+', sh(f'dumpsys package {PKG}'))[:3]); T = ms(); chat(1, 'Ann', T); chat(2, 'Bob', T)
    post('mail', 1, 'Letter', when=T, group='m', sum=True); post('mail', 2, 'Opened in the old one', when=T); post('shop', 1, 'Plain item', when=T); time.sleep(2)
    go_home(); quiet_settings(); tap('Quiet list'); time.sleep(0.5); shot('old-list', dump=True); tap('Lab Mail: Opened in the old one'); time.sleep(1); go_home(); a, h = map(lab, state('old')); before = store(); check('old version holds', None, dict(shade=a, held=h, stored=before))
    jump(1800); f = Film('update', 60); f.mark('install'); install('apk/new.apk', '-r'); f.mark('installed'); t0 = time.time(); found = None
    while time.time() - t0 < 40 and not found: found = held_line()
    f.mark(f'count {found}'); f.end(); shot('new-home', dump=True); check('new version', None, re.findall(r'version\w+=\S+', sh(f'dumpsys package {PKG}'))[:3]); check('count on Home after the update', None, f'{found} after {time.time() - t0:.0f}s')
    count('count', 4); listed('list', ['Ann', 'Bob', 'Letter', 'Plain item'], 'updated'); check('stored', None, dict(before=before, after=store()))
    chat(1, 'Ann', T); post('shop', 1, 'Plain item', when=T); time.sleep(2); count('unchanged reposts change nothing', 4)
    allow('Lab Chat', name='update'); watch('allowing brings both old chats back', ['chat:1', 'chat:2'], never=['mail:1', 'mail:2', 'shop:1'], apart=['chat:100'], name='update-allowed'); count('two left', 2)
    post('mail', 3, 'Held by the new one', when=ms()); time.sleep(1.5); goto(T / 1000 + 8 * HOUR + 12); watch('old holds end after their eight hours', ['mail:1', 'shop:1'], never=['mail:2', 'mail:3'], name='update-back'); count('the new one still waits', 1)
    post('shop', 1, 'Plain item', when=T); post('mail', 1, 'Letter', when=T, group='m', sum=True); watch('reposts stay', ['mail:1', 'shop:1'], limit=1); shade('update')
    turn_off('update'); watch('turning off brings the last one back', ['mail:1', 'mail:3', 'shop:1'], never=['mail:2'], name='update-off'); check('nothing stays snoozed', not state()[1], state()[1])


# ---------------------------------------------------------------- 8. Rules

def rules_sheet():
    fresh(); sh('settings put system time_12_24 12'); T = int(sh('date +%s')); post('mail', 1, 'Letter', when=T * 1000); chat(1, 'Ann', T * 1000); time.sleep(1); zone(4 * HOUR); go_home()
    T = int(sh('date +%s')); post('mail', 1, 'Letter two', when=T * 1000); chat(1, 'Ann', T * 1000 + 1); time.sleep(1.5); T = int(sh('date +%s'))
    rules(); shot('rules', dump=True); t = texts(pkg=PKG); check('Rules has a title', 'Rules' in t, t[:4])
    tap('Bring back'); time.sleep(0.5); shot('bring-back', dump=True); tap('At a set time…'); time.sleep(0.8); shot('picker-12', dump=True); t = [x.lower() for x in texts()]; check('the clock asks for AM or PM', 'am' in t and 'pm' in t, t[-30:])
    tap(next(n for n in tree() if n.text.lower() == 'cancel')); time.sleep(0.8); shot('picker-cancelled', dump=True); check('after Cancel', None, texts(pkg=PKG)[:3])
    if not find('Bring back') or find('At a set time…'): key('BACK'); time.sleep(0.5)
    check('one Back later', None, texts(pkg=PKG)[:3]); front = lambda: [x for x in texts(pkg=PKG) if x.startswith(('Rules', 'Bring back', 'Every day', 'After 8', 'Allowed'))]
    if find('Allowed apps') is None: rules()
    tap('Bring back'); tap('At a set time…'); time.sleep(0.8); tap('OK', scroll=False); time.sleep(1); shot('rules-12', dump=True); t = front(); check('back on Rules with the 12-hour time', 'Rules' in t and any('6:00' in x and 'pm' in x.lower().replace('.', '').replace('\u202f', ' ') for x in t), t)
    at = six(); d = due(); check('holds moved to 18:00', bool(d) and all(abs(v - at) <= 3 for v in d.values()), {k: v - at for k, v in d.items()})
    tap('Bring back'); time.sleep(0.5); shot('bring-back-set', dump=True); tap('At a set time…'); time.sleep(0.8); n = find('AM')
    if n: tap(n); time.sleep(0.4); shot('picker-am')
    tap('OK', scroll=False); time.sleep(1); t = front(); shot('rules-am', dump=True); check('a morning time', any('6:00' in x and 'am' in x.lower().replace('.', '') for x in t), t); d = due(); check('holds moved to 6:00 tomorrow', all(abs(v - at - 12 * HOUR) <= 3 for v in d.values()), {k: v - at for k, v in d.items()})
    tap('Bring back'); tap('After 8 hours'); time.sleep(1); shot('rules-8h', dump=True); t = front(); check('eight hours again, still on Rules', 'Rules' in t and any('After 8 hours' in x for x in t), t); d = due(); check('eight hours from the post', all(abs(v - T - 8 * HOUR) <= 8 for v in d.values()), {k: v - T - 8 * HOUR for k, v in d.items()})
    go_home(); sh('settings put system time_12_24 24'); bring_back(name='24'); t = front(); check('24-hour label', any('18:00' in x for x in t), t); go_home()


PARTS = {'groups': [groups_allow, groups_off, groups_time], 'second': [second, second_again], 'late': [late, late_without], 'dismiss': [dismiss_off, dismiss_allow], 'quick': [quick],
         'eight': [eight_hours, dead, reboot], 'time': [set_time, reboot], 'reboot': [fresh, reboot], 'user': [user_snooze, user_restart], 'ten': [ten_early, ten_saved_time],
         'count': [count_idle, count_moves, count_kill, count_return, count_off], 'update': [update], 'rules': [rules_sheet]}
main([step for part in LEG['part'].split('+') for step in PARTS[part]])
