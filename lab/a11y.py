"""Reader commands, TalkBack fingers and a tiny debugger client."""
import base64, socket, struct
from lab import *

HELPER = 'lab.a11y'
TB = 'com.google.android.marvin.talkback'
STATE = {'who': 'Reader', 'n': 0}
BTN = 48


def b64(o): return base64.b64encode(json.dumps(o).encode()).decode()


def ask(cmd, q=None, who=None):
    who = who or STATE['who']
    r = sh(f'am broadcast -a lab.{who} -p {HELPER} --es c {cmd}' + (f" --es q '{b64(q)}'" if q is not None else ''))
    m = re.search(r'data="([^"]*)"', r)
    if not m: raise AssertionError(f'{who} did not answer {cmd}: {r[-200:]}')
    return json.loads(base64.b64decode(m.group(1)))


def services(*names):
    """Turn exactly these accessibility services on."""
    full = {'Reader': f'{HELPER}/.Reader', 'Speaker': f'{HELPER}/.Speaker', 'TalkBack': STATE.get('tb', f'{TB}/{TB}.TalkBackService'),
            'Lock': f'{PKG}/com.parem.launcher.helper.MyAccessibilityService'}
    sh("settings put secure enabled_accessibility_services '" + ':'.join(full[n] for n in names) + "'")
    sh(f'settings put secure accessibility_enabled {1 if names else 0}')
    for n in names:
        if n in ('Reader', 'Speaker'):
            STATE['who'] = n
            for _ in range(60):
                try: ask('ping'); break
                except AssertionError: time.sleep(0.5)
            else: raise AssertionError(n + ' did not start: ' + sh('dumpsys accessibility | head -40'))


def helper():
    r = adb('install', '-t', '-r', '-g', 'apk/lab-a11y.apk', timeout=120)
    if 'Success' not in r: raise AssertionError(r)


def events(keep=None):
    """What happened since the last call. keep is a pattern."""
    return [e for e in ask('log') if keep is None or re.search(keep, e)]


def short(ev):
    """Drop time stamps, package names and noise."""
    return [re.sub(r'^\d+ ', '', e).replace(PKG, 'P') for e in ev]


def snap(name, png=True):
    """Node list as JSON, and a picture beside it. Returns the windows."""
    d = ask('dump')
    if png: stem = shot(name)
    else:
        STATE['n'] += 1; stem = f"d{STATE['n']:03d}-{re.sub(r'[^A-Za-z0-9]+', '-', name)}"
    (OUT / (stem + '.json')).write_text(json.dumps(d))
    return d


def nodes(d=None, pkg=PKG, seen=True):
    return [n for w in (ask('dump') if d is None else d) for n in w['nodes'] if n['pkg'] == pkg and (not seen or 'visible' in n['flags'])]


def words(d=None, pkg=PKG): return [(n['desc'] or n['text']).replace('\n', ' / ') for n in nodes(d, pkg) if n['desc'] or n['text']]


def act(text='', do='click', wait=0.8, tries=3, scroll=True, need=True, **q):
    """One node action by words, scrolling its page by node action when needed."""
    r = {}
    for i in range(tries + (6 if scroll else 0)):
        r = ask('act', dict(text=text, do=do, **{'pkg': PKG, **q}))
        if r.get('ok') or r.get('hits'): break
        if scroll and i >= tries - 1:
            ask('act', dict(text='', cls=q.get('list', 'ScrollView' if not find_list() else 'ListView'), do='fwd', pkg=q.get('pkg', PKG)))
        time.sleep(0.4)
    if need and not r.get('ok'):
        shot('no-' + (text or do)); raise AssertionError(f'{do} on {text!r}: {r}; on screen: {words()[:30]}')
    time.sleep(wait); return r


def find_list(): return ask('act', dict(cls='ListView', do='find', pkg=PKG)).get('ok')


def has(text, how='first', pkg=PKG): return bool(ask('act', dict(text=text, how=how, do='find', pkg=pkg)).get('ok'))


def until(text, seconds=8, how='first', pkg=PKG):
    end = time.time() + seconds
    while time.time() < end:
        if has(text, how, pkg): return True
        time.sleep(0.3)
    return False


def focused(kind='focused', d=None):
    """The node with keyboard focus or accessibility focus."""
    for w in (ask('dump') if d is None else d):
        for i, n in enumerate(w['nodes']):
            if kind in n['flags'].split():
                inner = []
                for k in w['nodes'][i + 1:]:
                    if k['d'] <= n['d']: break
                    if k['text'] or k['desc']: inner.append(k['desc'] or k['text'])
                n['all'] = ' '.join([n['desc'], n['text'], *inner[:6]]); return n
    return None


def say(n):
    if n is None: return 'nothing'
    return f"{n['class'].split('.')[-1]} {(n['desc'] or n['text'] or '[' + n.get('all', '').strip() + ']')[:60].strip()!r} {n['b']}".replace('\n', ' / ')


def step(name, n=1, long=False):
    for _ in range(n): sh('input keyevent ' + ('--longpress ' if long else '') + 'KEYCODE_' + name)
    time.sleep(0.45)


def inj(line):
    if not STATE.get('inj'): adb('push', 'apk/inj.jar', '/data/local/tmp/inj.jar'); STATE['inj'] = True
    return sh('CLASSPATH=/data/local/tmp/inj.jar app_process / Inj ' + line)


def go_home():
    key('HOME'); sh('cmd statusbar collapse'); time.sleep(0.6)


# ---- TalkBack ----
class Finger:
    """A finger on the emulator's touch panel, sent through the emulator console, so touch exploration sees it."""
    def __init__(s):
        s.c = socket.create_connection(('127.0.0.1', 5554), 5); time.sleep(0.3); s.c.recv(4096)
        s.do('auth ' + pathlib.Path(os.path.expanduser('~/.emulator_console_auth_token')).read_text().strip())
        s.w, s.h = size()

    def do(s, line):
        s.c.sendall((line + '\n').encode()); time.sleep(0.003); return s.c.recv(4096).decode(errors='replace').strip()

    def at(s, x, y, down): return s.do(f'event mouse {int(x * s.w)} {int(y * s.h)} 0 {down}')

    def path(s, points, step=0.012):
        for x, y in points: r = s.at(x, y, 1); time.sleep(step)
        s.at(*points[-1], 0); return r

    def flick(s, dx=0, dy=0, x=0.5, y=0.5):
        k = 9; return s.path([(x + dx * (i / k - 0.5), y + dy * (i / k - 0.5)) for i in range(k + 1)])

    def right(s): return s.flick(dx=0.6)
    def left(s): return s.flick(dx=-0.6)

    def double(s, hold=0):
        s.at(0.5, 0.5, 1); time.sleep(0.03); s.at(0.5, 0.5, 0); time.sleep(0.07)
        s.at(0.5, 0.5, 1); time.sleep(hold or 0.03); s.at(0.5, 0.5, 0)


def spoken(ev): return [re.sub(r'^\d+ SAY ', '', e) for e in ev if ' SAY ' in e]


# ---- a debugger, only to set a static field in the debug build ----
def set_static(cls, field, value):
    pid = sh(f'pidof {PKG}').split()[0]
    port = 8700
    adb('forward', f'tcp:{port}', f'jdwp:{pid}')
    c = socket.create_connection(('127.0.0.1', port), 5); c.settimeout(8)
    def take(n):
        b = b''
        while len(b) < n:
            k = c.recv(n - len(b))
            if not k: raise AssertionError('debugger closed')
            b += k
        return b
    c.sendall(b'JDWP-Handshake'); take(14)
    ids = [0]
    def cmd(group, code, data=b''):
        ids[0] += 1
        c.sendall(struct.pack('>IIBBB', 11 + len(data), ids[0], 0, group, code) + data)
        while True:
            n, i, flags, err = struct.unpack('>IIBH', take(11)); body = take(n - 11)
            if flags & 0x80 and i == ids[0]:
                if err: raise AssertionError(f'debugger error {err} for {group}.{code}')
                return body
    s = lambda t: struct.pack('>I', len(t.encode())) + t.encode()
    fsize, _, osize, rsize, _ = struct.unpack('>5I', cmd(1, 7))
    body = cmd(1, 2, s(cls)); ref = body[5:5 + rsize]
    body = cmd(2, 4, ref); at, fid = 4, None
    for _ in range(struct.unpack('>I', body[:4])[0]):
        f = body[at:at + fsize]; at += fsize
        for k in range(2):
            n = struct.unpack('>I', body[at:at + 4])[0]; t = body[at + 4:at + 4 + n].decode(); at += 4 + n
            if k == 0: name = t
        at += 4
        if name == field: fid = f
    string = cmd(1, 11, s(value))[:osize]
    cmd(3, 2, ref + struct.pack('>I', 1) + fid + string)
    cmd(1, 6); c.close(); adb('forward', '--remove', f'tcp:{port}')


def put_pref(**values):
    """Write preferences while the app is stopped, then start Home again. True, 3 or 'text'."""
    sh(f'am force-stop {PKG}'); time.sleep(0.5)
    name = 'com.parem.launcher.xml'
    old = sh(f'run-as {PKG} cat shared_prefs/{name}')
    if '<map' not in old: old = "<?xml version='1.0' encoding='utf-8' standalone='yes' ?>\n<map>\n</map>"
    old = old.replace('<map />', '<map>\n</map>')
    for k, v in values.items():
        old = re.sub(rf'\s*<(\w+) name="{k}"[^>]*?(/>|>.*?</\1>)', '', old, flags=re.S)
        new = f'<boolean name="{k}" value="{str(v).lower()}" />' if isinstance(v, bool) else \
              f'<int name="{k}" value="{v}" />' if isinstance(v, int) else f'<string name="{k}">{v}</string>'
        old = old.replace('</map>', f'    {new}\n</map>')
    adb('shell', f"run-as {PKG} sh -c 'cat > shared_prefs/{name}'", data=old.encode())
    set_home(); key('HOME'); time.sleep(1.5)
