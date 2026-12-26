"""Helpers for driving Parem on a disposable emulator. Standard library only."""
import json, os, pathlib, re, subprocess, time
import xml.etree.ElementTree as ET


PKG = os.environ.get('LAB_PKG', 'com.parem.launcher.debug')
ACTIVITY = 'com.parem.launcher.MainActivity'
def build(name):
    """rust-launcher-play-debug.apk, rust-launcher-full-debug.apk, or the
    release-like full.apk and play.aab (package com.parem.launcher)."""
    return str(next(pathlib.Path('apk').rglob(name)))


APK = build('rust-launcher-play-debug.apk')
OUT = pathlib.Path('lab-out'); OUT.mkdir(exist_ok=True)
LEG = json.loads(os.environ.get('LEG_JSON', '{}'))
_results, _n = [], [0]


def adb(*args, timeout=60, binary=False, data=None):
    r = subprocess.run(['adb', *map(str, args)], capture_output=True, timeout=timeout, input=data)
    return r.stdout if binary else (r.stdout + r.stderr).decode(errors='replace').replace('\r', '').strip()


def sh(command, timeout=60):
    """Run one string in the device shell. Quote for the device yourself."""
    return adb('shell', command, timeout=timeout)


def root():
    adb('root'); adb('wait-for-device'); time.sleep(2)
    return sh('id -u') == '0'


def log(*parts):
    print(*parts, flush=True)


def check(name, ok, detail=''):
    """Record an observation. ok may be True, False or None (only informative)."""
    ok = ok if ok is None else bool(ok)
    _results.append(dict(leg=LEG.get('name'), name=name, ok=ok, detail=str(detail)[:2000]))
    log({True: 'PASS', False: 'FAIL', None: 'NOTE'}[ok], name, '|', str(detail)[:300])
    (OUT / 'results.json').write_text(json.dumps(_results, indent=1))
    return ok


class Node(dict):
    text = property(lambda s: s['text'])
    desc = property(lambda s: s['content-desc'])
    cls = property(lambda s: s['class'].split('.')[-1])
    pkg = property(lambda s: s['package'])
    clickable = property(lambda s: s['clickable'] == 'true')
    checked = property(lambda s: s['checked'] == 'true')
    focused = property(lambda s: s['focused'] == 'true')
    scrollable = property(lambda s: s['scrollable'] == 'true')

    @property
    def box(self):
        return tuple(map(int, re.findall(r'-?\d+', self['bounds'])))

    @property
    def centre(self):
        l, t, r, b = self.box
        return (l + r) // 2, (t + b) // 2

    def __repr__(self):
        return f"<{self.cls} {self.text or self.desc!r} {self['bounds']}>"


def tree(tries=6):
    """All on-screen nodes, of every package. uiautomator suspends other
    accessibility services while it runs, so avoid it when testing TalkBack
    or Parem's own lock service."""
    for _ in range(tries):
        sh('rm -f /data/local/tmp/ui.xml; uiautomator dump /data/local/tmp/ui.xml')
        raw = adb('exec-out', 'cat', '/data/local/tmp/ui.xml', binary=True)
        try:
            return [Node(e.attrib) for e in ET.fromstring(raw).iter('node')]
        except ET.ParseError:
            time.sleep(0.7)
    return []


def _hit(n, text, exact):
    for s in (n.text, n.desc):
        first = s.split('\n')[0]
        if s and (s == text or first == text or (not exact and text.lower() in s.lower())):
            return True
    return False


def find(text, nodes=None, exact=True):
    """The first node showing text. Settings rows carry a hint after a line
    break, so the first line alone also counts. Prefers clickable nodes."""
    hits = [n for n in (tree() if nodes is None else nodes) if _hit(n, text, exact)]
    return next((n for n in hits if n.clickable), hits[0] if hits else None)


def wait(text, seconds=15, exact=True):
    end = time.time() + seconds
    while True:
        n = find(text, exact=exact)
        if n or time.time() > end:
            return n
        time.sleep(0.4)


def gone(text, seconds=8, exact=True):
    end = time.time() + seconds
    while time.time() < end:
        if not find(text, exact=exact):
            return True
        time.sleep(0.4)
    return False


def size():
    s = sh('wm size').split(':')[-1].strip()
    return tuple(map(int, s.split('x')))


def tap(target, seconds=15, exact=True, scroll=True):
    """Tap a node, an (x, y) pair or the first node showing this text.
    Scrolls down up to six times to find a text."""
    if isinstance(target, str):
        n = wait(target, min(seconds, 4), exact)
        for _ in range(6 if scroll and not n else 0):
            swipe(0.5, 0.75, 0.5, 0.35); time.sleep(0.5)
            n = find(target, exact=exact)
            if n: break
        if not n:
            shot('missing-' + target)
            raise AssertionError(f'No {target!r} on screen: ' + ', '.join(texts())[:600])
        target = n
    x, y = target.centre if isinstance(target, Node) else target
    sh(f'input tap {x} {y}'); time.sleep(0.6)


def hold(target, ms=900):
    if isinstance(target, str):
        target = wait(target) or target
    x, y = target.centre if isinstance(target, Node) else target
    sh(f'input swipe {x} {y} {x} {y} {ms}'); time.sleep(0.7)


def swipe(x1, y1, x2, y2, ms=300):
    """Fractions of the screen (0 to 1) or pixels."""
    w, h = size()
    p = [int(v * m) if v <= 1 else int(v) for v, m in zip((x1, y1, x2, y2), (w, h, w, h))]
    sh('input swipe %d %d %d %d %d' % (*p, ms)); time.sleep(0.6)


def type_text(s):
    sh("input text '" + s.replace(' ', '%s').replace("'", "'\\''") + "'"); time.sleep(0.5)


def home_menu():
    """Hold an empty part of Home. Move the point if a shortcut is there."""
    w, h = size(); hold((int(w * 0.85), int(h * 0.4)))


def key(name):
    sh('input keyevent KEYCODE_' + name); time.sleep(0.6)


def texts(nodes=None, pkg=None):
    return [n.text or n.desc for n in (tree() if nodes is None else nodes)
            if (n.text or n.desc) and (pkg is None or n.pkg == pkg)]


def shot(name, dump=False):
    """Save lab-out/NN-name.png, and the node list beside it if dump."""
    _n[0] += 1
    stem = f"{_n[0]:03d}-{re.sub(r'[^A-Za-z0-9]+', '-', name).strip('-')[:60]}"
    (OUT / (stem + '.png')).write_bytes(adb('exec-out', 'screencap', '-p', binary=True))
    if dump:
        (OUT / (stem + '.txt')).write_text('\n'.join(
            f"{n.pkg} {n.cls} {n['bounds']} click={n['clickable']} text={n.text!r} desc={n.desc!r}" for n in tree()))
    return stem


def top():
    """The activity in front, as package/class."""
    m = re.search(r'(?:mResumedActivity|topResumedActivity|ResumedActivity).*?([\w.]+/[\w.$]+)', sh('dumpsys activity activities'))
    return m.group(1) if m else ''


def prefs():
    """Every preference file as {file: xml text}. The debug build is readable with run-as."""
    names = sh(f'run-as {PKG} ls shared_prefs').split()
    return {n: sh(f'run-as {PKG} cat shared_prefs/{n}') for n in names if n.endswith('.xml')}


def install(apk=APK, *flags):
    r = adb('install', '-t', *flags, apk, timeout=180)
    if 'Success' not in r: raise AssertionError('install: ' + r)


def set_home():
    r = sh(f'cmd package set-home-activity {PKG}/{ACTIVITY}')
    time.sleep(1); return r


def launch():
    r = sh(f'am start -W -a android.intent.action.MAIN -c android.intent.category.LAUNCHER -n {PKG}/{ACTIVITY}')
    time.sleep(1); return r


def boot_ready():
    """Quiet the image down and clear the log. Call this first. Error dialogs
    are hidden because the image's own launcher often stops responding.
    incidents() still reports Parem's crashes and ANRs from the log."""
    sh('pm disable-user --user 0 com.google.android.googlequicksearchbox')
    sh('settings put global hide_error_dialogs 1'); sh('settings put system screen_off_timeout 1800000')
    sh('svc power stayon true'); sh('input keyevent KEYCODE_WAKEUP'); sh('wm dismiss-keyguard')
    adb('logcat', '-G', '16M'); adb('logcat', '-c')


def finish_setup(home=True):
    """Fresh install to a finished Home, as the default home app if home."""
    install(); launch()
    tap('Not now'); tap('Done')
    if home:
        set_home(); key('HOME'); time.sleep(1)


def incidents():
    """Crashes and ANRs of Parem since boot_ready."""
    text = adb('logcat', '-d', '-b', 'main,system,crash', timeout=120)
    (OUT / 'logcat.txt').write_text(text)
    lines = text.split('\n')
    bad = [i for i, l in enumerate(lines) if ('ANR in ' + PKG) in l or ('Process: ' + PKG) in l
           or (('>>> ' + PKG) in l)]
    return ['\n'.join(lines[max(0, i - 2):i + 25]) for i in bad[:5]]


def main(steps):
    """steps is a list of functions, or a dict of lists chosen by "part" in
    the leg, so independent groups run at the same time on their own emulator.
    Run named steps one after another. A failing step is recorded with a
    screenshot and the next one still runs."""
    boot_ready()
    for step in steps[LEG['part']] if isinstance(steps, dict) else steps:
        log('=====', step.__name__)
        try:
            step()
        except Exception as e:
            check(step.__name__ + ' did not finish', False, f'{type(e).__name__}: {e}')
            shot(step.__name__ + '-stopped', dump=True)
    found = incidents()
    check('no crash or ANR in Parem', not found, '\n---\n'.join(found))
