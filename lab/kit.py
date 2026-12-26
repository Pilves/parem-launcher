"""Shared moves for walking Settings."""
from lab import *

API = LEG.get('api', 34)
FILE = f'/data/data/{PKG}/shared_prefs/com.parem.launcher.xml'
t0 = time.time()


def say(*a): log(f'[{time.time() - t0:5.0f}s]', *a)


def pref(name=None):
    """One stored value as text, or all of them."""
    try: root = ET.fromstring(sh(f'run-as {PKG} cat {FILE}').encode())
    except ET.ParseError: return None if name else {}
    d = {e.get('name'): e.get('value') if e.get('value') is not None else (e.text or '') for e in root}
    return d.get(name) if name else d


def away():
    sh('am start -W -a android.settings.SETTINGS'); time.sleep(0.8)


def setprefs(**kv):
    """Edit the settings file with the app stopped behind another app."""
    away(); sh(f'am force-stop {PKG}'); time.sleep(0.6)
    root = ET.fromstring(sh(f'run-as {PKG} cat {FILE}').encode())
    for k, v in kv.items():
        for e in [e for e in root if e.get('name') == k]: root.remove(e)
        if v is None: continue
        if isinstance(v, bool): ET.SubElement(root, 'boolean', name=k, value=str(v).lower())
        elif isinstance(v, int): ET.SubElement(root, 'int', name=k, value=str(v))
        else: ET.SubElement(root, 'string', name=k).text = v
    data = b"<?xml version='1.0' encoding='utf-8' standalone='yes' ?>\n" + ET.tostring(root)
    adb('exec-in', f"run-as {PKG} sh -c 'cat > {FILE}'", data=data); time.sleep(0.5)
    home()


def home():
    key('HOME'); time.sleep(0.8)


SPOTS = [(0.85, 0.4), (0.12, 0.4), (0.5, 0.36), (0.85, 0.8), (0.12, 0.8)]


def home_menu():
    """Hold an empty part of Home, whatever the alignment."""
    w, h = size()
    for i, (x, y) in enumerate(list(SPOTS)):
        hold((int(w * x), int(h * y)))
        if find('Settings') or i == len(SPOTS) - 1:
            SPOTS.insert(0, SPOTS.pop(i)); return
        key('BACK'); home()


def kill():
    """End the process as low memory does, then come back to Home."""
    away(); time.sleep(0.5); old = sh(f'pidof {PKG}')
    sh(f'su 0 kill -9 {old}'); time.sleep(1)
    home(); time.sleep(0.8); new = sh(f'pidof {PKG}')
    if old == new or not new: check('process was replaced', False, f'{old} {new}')


def mine(nodes=None): return [n for n in (tree() if nodes is None else nodes) if n.pkg == PKG]


def vals(nodes=None):
    """{label: value} of the topic on screen."""
    nodes = mine(nodes); out = {}
    for r in nodes:
        if not r.clickable or r.cls not in ('LinearLayout', 'Switch', 'Button'): continue
        l, t, rr, b = r.box
        inside = [n for n in nodes if n is not r and n.cls == 'TextView' and n.text and n.box[0] >= l and n.box[2] <= rr and n.box[1] >= t and n.box[3] <= b]
        if len(inside) >= 2: out[inside[0].text] = inside[1].text
        elif r.text: out[r.text.split('\n')[0]] = None
    return out


def topic(name=None):
    """Home, home menu, Settings, topic."""
    home(); home_menu(); tap('Settings', scroll=False)
    if name: tap(name); time.sleep(0.3)


def value(row, want=None, name=None):
    v = vals()
    ok = None if want is None else v.get(row) == want
    check(name or f'{row} shows {want}', ok, f'{row}: {v.get(row)!r}')
    return v


def on_home(name, dump=False):
    home(); time.sleep(0.6); shot('home ' + name, dump=dump)


def back_to(topic_name):
    """Back closes what is open until the topic page shows again."""
    for _ in range(5):
        n = tree()
        if any(x.pkg == PKG and x.text == topic_name for x in n) and any(x.pkg == PKG and x.scrollable for x in n) is not None and vals(n): return True
        key('BACK')
    return False


def step(n):
    """Turn the number wheel n places."""
    w = next(x for x in tree() if x.cls == 'NumberPicker')
    l, t, r, b = w.box; x = (l + r) // 2; y = b - (b - t) // 8 if n > 0 else t + (b - t) // 8
    for _ in range(abs(n)): sh(f'input tap {x} {y}'); time.sleep(0.45)
    time.sleep(0.5)


def launchables():
    r = sh('cmd package query-activities --brief -a android.intent.action.MAIN -c android.intent.category.LAUNCHER')
    return [l.strip() for l in r.split('\n') if '/' in l]


def shortcuts(*wanted):
    """Put apps on Home by writing the settings file."""
    acts = launchables(); kv = {}; i = 0
    for w, label in wanted:
        a = next((a for a in acts if w in a), None)
        if not a: continue
        p, c = a.split('/'); i += 1
        kv |= {f'APP_NAME_{i}': label, f'APP_PACKAGE_{i}': p, f'APP_ACTIVITY_CLASS_NAME_{i}': p + c if c.startswith('.') else c, f'APP_USER_{i}': 'UserHandle{0}'}
    setprefs(**kv); check('shortcuts written', i > 2, f'{i} of {acts}')


FOUR = [('deskclock', 'Clock'), ('contacts', 'Contacts'), ('documentsui', 'Files'), ('calendar', 'Calendar')]


def ready(*parts):
    check('android', None, sh('getprop ro.build.version.release'))
    n = find('Wait')
    if n: tap(n)
    finish_setup(); shortcuts(*FOUR); time.sleep(1); shot('ready', dump=True)


def listed(name): return next((x for x in tree() if x.text.startswith(name)), None)


def drawer():
    home(); swipe(0.5, 0.8, 0.5, 0.3); time.sleep(1.2)


def pick_file(name, label):
    """Choose a file in Android's document picker."""
    time.sleep(2.5); n = listed(name); shot(label + ' picker', dump=True)
    if not n:
        for t in ('Show roots', 'Show Roots'):
            r = find(t)
            if r: tap(r); time.sleep(0.8); break
        shot(label + ' roots', dump=True)
        d = [x for x in tree() if x.text in ('Downloads', 'Download')]
        if d: tap(d[-1]); time.sleep(1.5)
        time.sleep(1.5); n = listed(name); shot(label + ' downloads', dump=True)
    if not n: check(label + ' file listed', False, texts()[:30]); return False
    tap(n); time.sleep(1.5); return True


def survive(topic_name, name):
    """Kill the process and compare every value of the topic."""
    topic(topic_name); before = vals(); shot(name + ' before kill'); kill(); shot('home after kill ' + name)
    topic(topic_name); after = vals(); shot(name + ' after kill')
    check(f'{name} survives a killed process', before == after and bool(before), {k: (v, after.get(k)) for k, v in before.items()})
