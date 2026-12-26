"""Shared pieces of the keyboard, Back and system bar walks."""
import hashlib, struct
from lab import *

ID = {'drawer': '#7d0', 'home': '#3ef', 'settings': '#1068', 'widgets': '#bfe'}
W = H = 0
NAV = 'as delivered'
BACK = 'key'


def begin():
    """Install, finish setup, become Home with one activity, load the injector."""
    global W, H
    adb('push', 'apk/inj.jar', '/data/local/tmp/inj.jar')
    W, H = size()
    nav(LEG.get('nav'))
    finish_setup()
    sh(f'am force-stop {PKG}'); key('HOME'); time.sleep(2)
    check('android', None, f"{sh('getprop ro.build.version.release')} nav={NAV} size={W}x{H} density={sh('wm density')} "
          f"ime={sh('settings get secure default_input_method')} top={top()}")


def nav(mode):
    global NAV
    r = ''
    if mode:
        other = {'gestural': 'threebutton', 'threebutton': 'gestural'}[mode]
        base = 'com.android.internal.systemui.navbar.'
        r = sh(f'cmd overlay enable {base}{mode}; cmd overlay disable {base}{other}')
        time.sleep(4)
    now = sh('settings get secure navigation_mode')
    NAV = {'0': 'threebutton', '2': 'gestural'}.get(now, now) + ' ' + r


def inj(command, timeout=60):
    r = sh('CLASSPATH=/data/local/tmp/inj.jar app_process /system/bin Inj ' + command, timeout=timeout)
    if 'done' not in r: raise AssertionError('inject: ' + r[:600])
    return [(a, int(b)) for a, b in re.findall(r'^(\w+) (\d+)$', r, re.M)]


def up(ms=120, x=0.5, y1=0.8, y2=0.35):
    return f's {W * x:.0f} {H * y1:.0f} {W * x:.0f} {H * y2:.0f} {ms} '


def raw():
    b = adb('exec-out', 'screencap', binary=True)
    w, h = struct.unpack('<II', b[:8])
    return w, h, b[len(b) - w * h * 4:]


def ime_px():
    """The light keyboard covers the lower part of the dark screen."""
    w, h, p = raw()
    hits = n = 0
    for yy in range(12):
        for xx in range(20):
            o = (int(h * (0.70 + 0.018 * yy)) * w + int(w * (0.03 + 0.049 * xx))) * 4
            hits += min(p[o:o + 3]) > 165; n += 1
    return hits / n


def ime():
    return ime_px() > 0.5


def page():
    """The page of the resumed Parem activity, from its view ids."""
    for part in sh(f'dumpsys activity {PKG}/{ACTIVITY}').split('ACTIVITY ')[1:]:
        if 'mResumed=true' in part:
            return next((k for k, v in ID.items() if v + '}' in part or v + ' ' in part), 'other')
    return 'away'


def sheets():
    """How many windows Parem has besides its page."""
    return len(re.findall(r'Window #\d+ Window\{\S+ u0 ' + re.escape(PKG), sh('dumpsys window windows'))) - 1


def expect(want, keys, seconds=6):
    t = time.time()
    while True:
        p, k = page(), ime()
        d = round(time.time() - t, 1)
        if (p, k) == (want, keys): return True, d, (p, k)
        if d > seconds: return False, d, (p, k)


def back():
    if BACK == 'edge': inj(f's 2 {H * 0.55:.0f} {W * 0.45:.0f} {H * 0.55:.0f} 130')
    else: key('BACK')
    time.sleep(1)


def home():
    key('HOME'); time.sleep(0.8)
    ok, _, s = expect('home', False, 5)
    if not ok: check('HOME did not give a clean Home', False, s); shot('home-not-clean')


def still():
    """Wait until two looks at the screen are the same."""
    last = None
    for _ in range(12):
        w, h, p = raw()
        now = hashlib.md5(p[w * 4 * int(h * 0.08):]).hexdigest()
        if now == last: return now
        last = now; time.sleep(0.25)
    return last


def settings(topic=None):
    home(); home_menu(); tap('Settings'); time.sleep(0.8)
    if topic: tap(topic); time.sleep(0.6)


def mine(nodes):
    return [n for n in nodes if n.pkg == PKG]


def bar():
    """What the window manager says about the status bar."""
    t = sh("dumpsys window | grep -iE 'type=(ITYPE_)?status_?bars?' | grep -iE 'visible=' | sort | uniq | head -12")
    return sorted(set(re.findall(r'[vV]isible=(\w+)', t))), t


def ime_top():
    """Top edge of the light keyboard, or None."""
    w, h, p = raw()
    def light(y): return sum(min(p[(y * w + int(w * (0.02 + 0.024 * i))) * 4:][:3]) > 165 for i in range(40)) > 20
    y = int(h * 0.93); miss = 0
    while y > 0:
        miss = 0 if light(y) else miss + 1
        if miss >= 5: break
        y -= 8
    top = y + 40
    return top if top < h * 0.85 else None


def lowest():
    n = [x for x in mine(tree()) if x.text or x.desc]
    return max(n, key=lambda x: x.box[3])


def bar_top():
    return H - round((24 if 'gestural' in NAV else 48) * int(sh('wm density').split(':')[-1]) / 160)


def png(path, w, h, p, step=3):
    """Write every third pixel of a raw screen as a small PNG."""
    import zlib
    rows = []
    for y in range(0, h - step + 1, step):
        line = p[y * w * 4:(y + 1) * w * 4]
        row = bytearray(3 * len(range(0, w, step)))
        for c in range(3): row[c::3] = line[c::4 * step]
        rows.append(b'\0' + bytes(row))
    def chunk(k, d): return struct.pack('>I', len(d)) + k + d + struct.pack('>I', zlib.crc32(k + d))
    path.write_bytes(b'\x89PNG\r\n\x1a\n' + chunk(b'IHDR', struct.pack('>IIBBBBB', len(range(0, w, step)), len(rows), 8, 2, 0, 0, 0))
                     + chunk(b'IDAT', zlib.compress(b''.join(rows), 6)) + chunk(b'IEND', b''))


def burst(name, command, n=14):
    """Screens taken one after another on the device while the gesture runs."""
    out = sh('cd /data/local/tmp; rm -f b*.raw; (CLASSPATH=/data/local/tmp/inj.jar app_process /system/bin Inj ' + command + ') & '
             f'for i in $(seq 10 {n + 9}); do screencap b$i.raw; echo at $i $(cut -d" " -f1 /proc/uptime); done; wait', timeout=120)
    ups = {int(i): float(t) for i, t in re.findall(r'at (\d+) ([\d.]+)', out)}
    sent = [int(t) / 1000 for t in re.findall(r'^[a-z] (\d+)$', out, re.M)]
    for i, t in ups.items():
        b = adb('exec-out', 'cat', f'/data/local/tmp/b{i}.raw', binary=True); w, h = struct.unpack('<II', b[:8])
        png(OUT / f'{name}-{i}-{(t - sent[-1]) * 1000:.0f}ms.png', w, h, b[len(b) - w * h * 4:])
    return ups, sent
