"""Rewrite Android's own usage log on a stopped emulator system, so that a week of
use exists without waiting for it. Only times change: every event is copied from a
real one that this emulator logged for the same app."""
from kit import *


def parse(b):
    i, out = 0, []
    def var():
        nonlocal i
        r = s = 0
        while True:
            c = b[i]; i += 1; r |= (c & 127) << s; s += 7
            if c < 128: return r
    while i < len(b):
        k = var(); f, w = k >> 3, k & 7
        if w == 0: v = var()
        elif w == 2: n = var(); v = b[i:i + n]; i += n
        else: n = 4 if w == 5 else 8; v = b[i:i + n]; i += n
        out.append((f, w, v))
    return out


def varint(n):
    n &= (1 << 64) - 1; o = b''
    while n > 127: o += bytes([n & 127 | 128]); n >>= 7
    return o + bytes([n])


def build_msg(fields):
    o = b''
    for f, w, v in fields:
        o += varint(f << 3 | w)
        o += varint(v) if w == 0 else (varint(len(v)) + v if w == 2 else v)
    return o


def midnight(day): return int(datetime(day.year, day.month, day.day, tzinfo=ZoneInfo(STATE['zone'])).timestamp())


def rewrite(sessions):
    """sessions: (app, start, end) with app 'A' or 'B' and epoch seconds. Restarts the system."""
    sh('dumpsys usagestats flush'); time.sleep(1)
    d = '/data/system_ce/0/usagestats' if API >= 30 else '/data/system/usagestats/0'
    names = sh(f'ls {d}/daily').split(); cat = lambda p: adb('exec-out', 'cat', p, binary=True)
    new = API >= 30; P, C, T, K = (1, 2, 3, 5) if new else (2, 4, 5, 7)
    top_, evs = [], []
    for n in names:
        f = parse(cat(f'{d}/daily/{n}'))
        if len(f) > len(top_): top_ = f
        evs += [parse(v) for k, w, v in f if k == 22]
    if new:
        maps = {[v for k, w, v in m if k == 2][0].decode(): next(v for k, w, v in m if k == 1)
                for m in (parse(v) for k, w, v in parse(cat(f'{d}/mappings')) if k == 2) if any(k == 2 for k, w, v in m)}
    else:
        pool = [v.decode() for k, w, v in parse(next(v for k, w, v in top_ if k == 2)) if k == 2]
        maps = {s: i + 1 for i, s in enumerate(pool)}
        evs = [parse(v) for k, w, v in top_ if k == 22]
    tpl = {}
    for tag, pkg in (('A', STATE['app']), ('B', 'com.android.settings')):
        mine = [e for e in evs if (P, 0, maps.get(pkg)) in e]
        kinds = {}
        for e in mine: kinds.setdefault(next((v for k, w, v in e if k == C), None), {})[next(v for k, w, v in e if k == K)] = e
        tpl[tag] = next((v for v in kinds.values() if 1 in v and 2 in v), None)
        if not tpl[tag]: check('found real events for ' + pkg, False, f'{maps.get(pkg)} {kinds.keys()} {[n for n in maps][:40]}'); return False
    log_, days = [], {}
    for app, a, b in sessions: log_ += [(a, tpl[app][1]), (b, tpl[app][2])]
    for t, e in sorted(log_, key=lambda x: x[0]): days.setdefault(midnight(datetime.fromtimestamp(t, ZoneInfo(STATE['zone']))), []).append((t, e))
    head = [x for x in top_ if x[0] < 10 and x[0] != 1]
    sh('appops write-settings; sync; setprop sys.boot_completed 0; stop'); time.sleep(4)
    sh(f'rm -f {d}/daily/*')
    for m, es in days.items():
        body = [(1, 0, (es[-1][0] - m) * 1000)] + head
        for t, e in es: body.append((22, 2, build_msg([(k, w, (t - m) * 1000 if k == T else v) for k, w, v in e if k != T] + [(T, 0, (t - m) * 1000)])))
        pathlib.Path('day.bin').write_bytes(build_msg(body)); adb('push', 'day.bin', f'{d}/daily/{m * 1000}')
    sh(f'chown -R system:system {d}/daily; chmod 600 {d}/daily/*; restorecon -R {d}'); say(sh(f'ls -laZ {d}/daily'))
    sh('start'); up(); return True


def up():
    end = time.time() + 240
    while time.time() < end and sh('getprop sys.boot_completed') != '1': time.sleep(1)
    time.sleep(5)
    sh('input keyevent KEYCODE_WAKEUP; wm dismiss-keyguard; svc power stayon true; settings put global hide_error_dialogs 1')
    sh('pm disable-user --user 0 com.google.android.googlequicksearchbox')
    sh(f'appops set {PKG} GET_USAGE_STATS allow'); set_home(); home(); time.sleep(3); home()


def expected(sessions, day, now):
    z = ZoneInfo(STATE['zone']); a = midnight(day); b = min(midnight(day + timedelta(days=1)), now); r = {}
    for app, s, e in sessions:
        ms = min(e, b) - max(s, a)
        if ms > 0: r[app] = r.get(app, 0) + ms
    return r
