from base import *


def toasts(): return ' '.join(re.findall(r'(?:TextToastRecord|ToastRecord)\{[^\n]*|Window #\d+ Window\{\w+ u0 Toast\}', sh("dumpsys notification | grep -i ToastRecord; dumpsys window | grep -E 'Window #.* Toast'")))[:400]


def kept(p, q): return all(p[k] == q[k] for k in ('ids', 'space', 'heights'))


# --- 4. Lock home layout

def locked(name, p0):
    x = texts(pkg=PKG); p = probe(); s = shot('lock-' + name, dump=True)
    check(f'locked: {name}: the unlock sheet, nothing changes', 'Home layout is locked' in x and 'Unlock' in x and 'Remove widget' not in x and kept(p0, p), f'{x[:8]} [{s}] {p}')
    key('BACK')


def lock():
    set_prefs(**SIDES, HOME_APPS_NUM=('int', 2)); to_space(); add('size box', 'Size box', on_home=True); time.sleep(1); to_space(); add('tap counter', 'Tap counter', on_home=True); time.sleep(1); go_home()
    hold_home(); tap('Settings', scroll=False); tap('Home screen', scroll=False); tap('Lock home layout'); time.sleep(0.5); shot('lock-setting', dump=True); p0 = go_home()
    check('lock is on', 'name="HOME_LAYOUT_LOCKED" value="true"' in sh('cat ' + FILE)); shot('lock-home'); b = bars()
    tap(b[0]); locked('tap on the first bar', p0); tap(bars()[1]); locked('tap on the second bar', p0); hold(bars()[0]); locked('hold on a bar', p0)
    n = find('Taps', exact=False); hold((size()[0] // 4, n.centre[1])); locked('hold on a widget', p0)
    tap((size()[0] // 4, n.centre[1])); time.sleep(1); m = find('Taps', exact=False); check('locked: a tap still reaches the widget', m and m.text != n.text, (n.text, m and m.text))
    x, y = bars()[0].centre
    for dy, ms in ((-380, 250), (300, 800), (-380, 800), (250, 100)):
        p = probe(f'input swipe {x} {y} {x} {y + dy} {ms}; sleep 0.9'); check(f'locked: swipe {dy} px in {ms} ms from a bar', kept(p0, p), p['page']); go_home()
    p = to_space(); check('Widget space is empty', not p['drawn'], p); shot('lock-space-empty', dump=True)
    tap('Move from Home…', scroll=False); time.sleep(0.6); x = texts(pkg=PKG); check('Move from Home lists', None, x); tap(next(n for n in tree() if 'Size box' in n.text)); time.sleep(0.6); locked('Move from Home, button', p0); time.sleep(0.4)
    back_to_space(); open_picker(); tap('Add to Home instead', scroll=False); time.sleep(0.6); x = texts(pkg=PKG); shot('lock-add-to-home', dump=True); check('locked: Add to Home instead: the unlock sheet', 'Home layout is locked' in x, x[:8]); key('BACK'); time.sleep(0.6)
    p = probe(); s = shot('lock-add-after-back', dump=True); check('locked: Back from the unlock sheet', None, f"windows {p['windows']}, {texts(pkg=PKG)[:6]} [{s}]"); check('locked: Add to Home instead changed nothing', kept(p0, p) and not p['pending'], p)
    if p['windows'] == 1: open_picker()
    n = next(n for n in tree() if n.text.startswith('Add to Home instead')); check('locked: the option is not ticked afterwards', not n.checked, n)
    choose('long list', 'Long list'); time.sleep(1.5); p = probe(); check('locked: a widget still goes to Widget space', p['page'] == 'space' and len(p['drawn']) == 1, p); p0 = probe(); shot('lock-space-list')
    w, h = size(); hold((w // 2, int(h * .86))); check('page menu while locked', None, texts(pkg=PKG)); tap('Move from Home…', scroll=False); time.sleep(0.6); tap(next(n for n in tree() if 'Tap counter' in n.text)); time.sleep(0.6); locked('Move from Home, menu', p0); back_to_space()
    tap(bars()[0]); check('options in Widget space while locked', None, texts(pkg=PKG)); tap('Move to Home', scroll=False); time.sleep(0.6); locked('Move to Home from Widget space', p0); back_to_space()
    tap(bars()[0]); tap('Resize widgets', scroll=False); time.sleep(0.4); p = probe(); check('locked: Widget space can still be resized', editing(p), p['bars']); x, y = bars()[0].centre; p = probe(f'input swipe {x} {y} {x} {y - 150} 500; sleep 1'); check('locked: its new height is saved', p['heights'] != p0['heights'], (p0['heights'], p['heights'])); key('BACK')
    go_home(); tap(bars()[0]); tap('Unlock', scroll=False); time.sleep(1); p = probe(); check('Unlock leaves Home as it was', p['page'] == 'home' and p['drawn'] == [525, 525], p); tap(bars()[0]); x = texts(pkg=PKG); check('after Unlock the options open', 'Resize widgets' in x, x); shot('lock-off'); key('BACK')


def back_to_space():
    p = probe()
    for _ in range(3):
        if p['page'] == 'space' and p['windows'] == 1: return p
        key('BACK') if p['page'] == 'space' else to_space(); time.sleep(0.4); p = probe()
    go_home(); return to_space()


# --- 5. Setup screens after Always allow

def opened(note):
    for _ in range(8):
        a = top()
        if 'Setup' in a or 'deskclock' in a: s = shot('setup-' + note, dump=True); return check(f'{note}: the setup screen opens', True, f'{a} [{s}]')
        time.sleep(0.7)
    s = shot('setup-' + note, dump=True); return check(f'{note}: the setup screen opens', False, f'{texts()[:10]} {toasts()} [{s}]')


def quiet_cancel(name, act, p0):
    act(); seen = []
    for i in range(4): seen.append(toasts()); shot(f'{name}-{i}') if i < 2 else None; time.sleep(0.4)
    time.sleep(0.8); p = probe(); check(f'{name}: nothing is added and nothing is said', kept(p0, p) and not p['pending'] and not any(seen), f'{p} toasts {seen}')


def setup():
    open_space(); add('size box', 'Size box'); p = probe(); check('Always allow was ticked and the first widget added', len(p['drawn']) == 1, p); set_prefs(**SIDES); to_space()
    for i in (1, 2):
        add('needs setup', 'Needs setup')
        if opened(f'helper {i}'): tap('Finish setup', scroll=False); time.sleep(2)
        q = probe(); s = shot(f'helper-added-{i}', dump=True); check(f'helper {i}: the widget is added', len(q['drawn']) == len(p['drawn']) + 1 and len([1 for x in texts() if x == 'Setup finished']) >= 1, f'{q} [{s}]'); p = q
    add('clock', 'Analog')
    if opened('Clock Analog'):
        time.sleep(1); f = next((n for n in tree() if 'deskclock' in n.pkg and n.clickable and n.cls not in ('ImageButton',)), None); log(texts()[:20], f)
        if f: tap(f); time.sleep(2.5)
        q = probe()
        if q['page'] != 'space':
            for t in ('Save', 'Done', 'Add', 'OK'):
                if find(t): tap(t, scroll=False); break
            time.sleep(2); q = probe()
        s = shot('clock-added', dump=True); check('Clock Analog: the widget is added', len(q['drawn']) == len(p['drawn']) + 1, f'{q} [{s}]')
    if probe()['page'] != 'space': key('BACK'); time.sleep(1)
    p = back_to_space(); add('needs setup', 'Needs setup'); opened('cancel button'); time.sleep(1); n = find('Cancel setup'); quiet_cancel('cancel button', lambda: sh('input tap %d %d' % n.centre), p)
    p = back_to_space(); add('needs setup', 'Needs setup'); opened('Back'); time.sleep(1); quiet_cancel('Back', lambda: sh('input keyevent 4'), p)
    if API == LEG.get('api'):
        x, y = bars()[0].centre if bars() else (540, 700); scroll(up=True); scroll(up=True); tap(bars()[0]); tap('Edit widget', scroll=False); tap('Swap widget', scroll=False); wait('Search widgets…', 15); shot('swap-picker', dump=True); choose('needs setup', 'Needs setup')
        if opened('swap'): tap('Finish setup', scroll=False); time.sleep(2)
        q = probe(); check('swap: the widget is replaced', len(q['drawn']) == len(p['drawn']) and q['ids'] != p['ids'], (p['ids'], q['ids'])); shot('swapped')
    p = to_space() if probe()['page'] != 'space' else probe(); add('needs setup', 'Needs setup', on_home=True)
    if opened('on Home'): tap('Finish setup', scroll=False); time.sleep(2)
    q = probe(); s = shot('setup-on-home', dump=True); check('on Home: the widget is added', q['page'] == 'home' and len(q['drawn']) == 1, f'{q} [{s}]')
    tap(bars()[0]); n = find('Resize widgets'); sh('input tap %d %d' % n.centre); seen = [(time.sleep(0.4), toasts())[1] for _ in range(3)]; check('the walk can see a message', any(seen), seen); key('BACK')
    check('blocked launches in the log', None, sh("logcat -d | grep -iE 'Background activity (launch|start) blocked|BAL_BLOCK' | grep -i parem | cut -c1-300 | tail -4"))


# --- 6. Update in place, then a move to another phone

def fresh_old():
    check('root', root()); boot_ready(); install(ONE); install(TWO); install('apk/v713.apk'); check('old version', None, sh(f'dumpsys package {PKG} | grep -m2 version').replace('\n', ' '))
    launch(); tap('Not now', scroll=False)
    if find('Done'): tap('Done')
    set_home(); key('HOME'); time.sleep(1); log(sh(f'appwidget grantbind --package {PKG} --user 0')); check('android', None, sh('getprop ro.build.version.release'))


def old_add(query, label, on_home=False):
    if probe()['page'] != 'space': open_space()
    if not find('Add widget'): hold((size()[0] // 2, int(size()[1] * .9)))
    tap('Add widget', scroll=False); wait('Search widgets…', 15)
    if on_home: tap('On Home', scroll=False)
    choose(query, label); time.sleep(1)


def pull(i, dy):
    """In 7.1.3 a drag on the bar resizes at once."""
    x, y = bars()[i].centre; sh(f'input swipe {x} {y} {x} {y + dy} 700'); time.sleep(1)


def both(tag):
    a = to_space(); time.sleep(1); shot(tag + '-space', dump=True); s = [n for n in texts() if re.search(r'^#\d+ |Row 1$|Taps|LIST TITLE|unavailable', n)]
    b = go_home(); time.sleep(1); shot(tag + '-home', dump=True); h = [n for n in texts() if re.search(r'^#\d+ |Row 1$|Taps|LIST TITLE|unavailable', n)]
    check(f'{tag}: widgets', None, json.dumps(dict(ids=a['ids'], space=a['space'], heights=a['heights'], drawn_space=a['drawn'], drawn_home=b['drawn'], in_space=s, on_home=h, android=android())))
    return a, b, s, h


def android(): return re.findall(r'\[\d+\] id=(\d+)', sh('dumpsys appwidget'))


def upgrade():
    set_prefs(**SIDES, HOME_APPS_NUM=('int', 2)); old_add('size box', 'Size box'); old_add('long list', 'Long list'); old_add('removable box', 'Removable box'); old_add('tap counter', 'Tap counter', on_home=True); old_add('removable taps', 'Removable taps', on_home=True)
    go_home(); n = find('Taps', exact=False); tap((size()[0] // 4, n.centre[1])); time.sleep(1); pull(0, -120); to_space(); pull(0, 90); pull(1, -160); p = probe()
    set_prefs(WIDGET_BACKGROUNDS=('string', p['ids'].split(',')[0] + ':dark')); a, b, s, h = both('v713'); check('five widgets in 7.1.3, some with their own height', len(a['drawn']) == 3 and len(b['drawn']) == 2 and a['heights'].count(':') >= 3, (a, b))
    raw = sh('cat ' + FILE); (OUT / 'before.xml').write_text(raw)
    r = adb('install', '-r', 'apk/new.apk', timeout=180); check('installed over 7.1.3', 'Success' in r, r + ' ' + sh(f'dumpsys package {PKG} | grep -m2 version').replace('\n', ' ')); time.sleep(3); shot('new-at-once'); key('HOME'); time.sleep(3)
    c, d, s2, h2 = both('new'); (OUT / 'after.xml').write_text(sh('cat ' + FILE)); check('update: ids, order, page and heights are the same', kept(a, c), (a, c)); check('update: drawn the same on Home', b['drawn'] == d['drawn'], (b['drawn'], d['drawn'])); check('update: drawn the same in Widget space', a['drawn'] == c['drawn'], (a['drawn'], c['drawn']))
    check('update: the widgets show the same', s == s2 and h == h2, (s, s2, h, h2)); check('update: backgrounds', 'WIDGET_BACKGROUNDS' in sh('cat ' + FILE), re.findall(r'WIDGET_BACKGROUNDS">([^<]*)', sh('cat ' + FILE)))
    for where in ('home', 'space'):
        p = go_home() if where == 'home' else to_space()
        for dy in (250, -250):
            x, y = bars()[0].centre; q = probe(f'input swipe {x} {y} {x} {y + dy} 250; sleep 1'); check(f'update: a swipe on a bar on {where} does not resize any more', q['heights'] == p['heights'], q['heights']); go_home() if where == 'home' else (q['page'] != 'space' and to_space())
    to_space(); scroll(up=True); tap(bars()[0]); tap('Resize widgets', scroll=False); time.sleep(0.4); shot('new-edit'); x, y = bars()[0].centre; p = probe(); q = probe(f'input swipe {x} {y} {x} {y - 120} 500; sleep 1'); check('update: edit mode resizes', q['heights'] != p['heights'], (p['heights'], q['heights'])); key('BACK')
    sh(f'am force-stop {PKG}'); key('HOME'); time.sleep(3); e, f, _, _ = both('new-cold'); check('after a cold start', kept(q, e), e)
    if API >= 31: move()


LOCAL = 'com.android.localtransport/.LocalTransport'


def move():
    log(sh(f'bmgr enable true; bmgr transport {LOCAL}')); sh("settings put secure backup_local_transport_parameters 'is_device_transfer=true'"); time.sleep(1); log(sh(f'bmgr init {LOCAL}', timeout=90)); time.sleep(4)
    go_home(); sh('am start -W -a android.settings.SETTINGS'); time.sleep(1); old = probe(); out = sh(f'bmgr backupnow {PKG}', timeout=180); check('move: backup', f'{PKG} with result: Success' in out, out)
    # A new phone numbers its widgets from the start: forget the numbers and restart Android.
    log(adb('uninstall', PKG)); time.sleep(1); sh('setprop sys.boot_completed 0; stop; rm -f /data/system/users/0/appwidgets.xml; start', timeout=90); end = time.time() + 150
    while time.time() < end and sh('getprop sys.boot_completed') != '1': time.sleep(2)
    time.sleep(12); sh('input keyevent KEYCODE_WAKEUP; wm dismiss-keyguard'); install('apk/new.apk'); out = sh(f'bmgr restore 1 {PKG}', timeout=180); time.sleep(3); check('move: restore', 'restoreFinished: 0' in out, out)
    raw = sh('cat ' + FILE); (OUT / 'restored.xml').write_text(raw); check('move: the settings arrived, the widgets did not', 'SWIPE_LEFT_ACTION' in raw and 'WIDGET_IDS' not in raw and 'WIDGET_HEIGHTS' not in raw and 'WIDGET_PROVIDERS' not in raw, (old['ids'], re.findall(r'name="([A-Z_]*WIDGET[A-Z_]*)"[^\n]*', raw))); check('move: numbers Android restored', None, android())
    launch(); time.sleep(3); shot('moved-first', dump=True)
    if find('Not now'): tap('Not now', scroll=False)
    if find('Done'): tap('Done', scroll=False)
    set_home(); key('HOME'); time.sleep(3); log(sh(f'appwidget grantbind --package {PKG} --user 0')); a, b, s, h = both('moved'); check('move: Parem starts without widgets', not a['drawn'] and not b['drawn'] and not a['ids'], (a, b)); check('move: Android keeps no leftover numbers for Parem', not android(), android())
    check('move: nothing says unavailable', not find('unavailable', exact=False), texts(pkg=PKG)[:12]); to_space(); add('size box', 'Size box'); time.sleep(1); p = probe(); check('move: a widget can be added to Widget space', p['page'] == 'space' and len(p['drawn']) == 1, p); shot('moved-added-space')
    to_space(); add('tap counter', 'Tap counter', on_home=True); time.sleep(1); q = probe(); check('move: a widget can be added to Home', q['page'] == 'home' and len(q['drawn']) == 1, q); shot('moved-added-home'); e = both('moved-end')


# --- 7. The picker

def picker():
    open_space(); n = find('Add widget')
    film('picker-first', lambda: sh('input tap %d %d' % n.centre), 9); shot('picker', dump=True); t = tree(); x = texts(t, PKG); check('picker: title and option', 'Add widget' in x and any(i.startswith('Add to Home instead') for i in x), x[:8])
    edge = {}; heads = []
    for i in range(12):
        t = [n for n in tree() if n.pkg == PKG and n.cls == 'TextView' and n.text]; y0 = next((n.box[3] for n in tree() if n.cls == 'EditText'), 0)
        for n in t:
            if n.box[1] < y0: continue
            edge.setdefault(n.box[0], []).append(n.text)
            if '×' not in n.text and n.text not in heads: heads.append(n.text)
        shot(f'picker-list-{i}'); last = [n.text for n in t][-2:]; swipe(0.5, 0.8, 0.5, 0.42, 700); key_ = [n.text for n in tree() if n.cls == 'TextView' and n.text][-2:]
        if key_ == last: break
    check('picker: app names', not [h for h in heads if re.fullmatch(r'[a-z]\w*(\.\w+)+', h)], heads); check('picker: rows start at one edge', len(edge) == 1, {k: len(v) for k, v in edge.items()}); check('picker: other left edges on screen', None, sorted({(n.box[0], n.cls, n.text[:20]) for n in tree() if n.pkg == PKG and n.text}))
    key('BACK'); time.sleep(0.6); p = probe()
    if find('Search widgets…'): key('BACK'); time.sleep(0.6); p = probe()
    check('picker: one Back after the keyboard closes everything', p['page'] == 'space' and p['windows'] == 1, p); shot('picker-closed')
    n = find('Add widget'); film('picker-second', lambda: sh('input tap %d %d' % n.centre), 7); w, h = size(); sh(f'input tap {w // 2} {int(h * .04)}'); time.sleep(1); p = probe(); shot('picker-tapped-outside'); check('picker: a tap outside', None, p)
    for _ in range(3):
        if probe()['windows'] > 1: key('BACK')
    # Back while the list still loads must not leave the spinner behind or bring the list back.
    for wait_ in (0.0, 0.4, 0.8, 1.3):
        p = back_to_space(); n = find('Add widget'); film(f'picker-back-{wait_}', lambda: sh(f'input tap {n.centre[0]} {n.centre[1]}; sleep {wait_}; input keyevent 4'), 7); p = probe(); s = shot(f'picker-back-{wait_}'); check(f'picker: Back {wait_} s after the tap', p['page'] in ('space', 'home') and p['windows'] == 1, f'{p} [{s}]')
    back_to_space()
    open_picker(); type_text('p'); time.sleep(0.6); type_text('hone'); time.sleep(1); shot('picker-search-app', dump=True); check('picker: search by an app name', None, texts(pkg=PKG)); key('BACK'); key('BACK')


main({'lock': [begin, lock], 'setup': [lambda: begin(grant=False), setup], 'upgrade': [fresh_old, upgrade], 'picker': [begin, picker]}[PART])
