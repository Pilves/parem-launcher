from lab import *

ONE, TWO = build('lab-one.apk'), build('lab-two.apk')


def film(name, action, seconds=9):
    """Record the screen while action runs. Touches show in the picture."""
    w, h = size(); k = 540 / min(w, h)
    sh('settings put system show_touches 1')
    p = subprocess.Popen(['adb', 'shell', f'screenrecord --time-limit {seconds} --size {int(w*k)//2*2}x{int(h*k)//2*2} /data/local/tmp/film.mp4'])
    time.sleep(1.5); action()
    p.wait(seconds + 30); adb('pull', '/data/local/tmp/film.mp4', OUT / (name + '.mp4'))
    sh('settings put system show_touches 0')


def state(note):
    """Parem's saved widgets and the ids Android holds for it."""
    p = '\n'.join(prefs().values())
    mine = re.findall(r'<string name="((?:RUST_)?WIDGET_[A-Z_]+)">([^<]*)</string>', p)
    d = sh('dumpsys appwidget'); part = d.split('\nWidgets:')[-1].split('\nHosts:')[0]
    held = re.findall(r'id=(\d+)\s*\n\s*host=[^\n]*' + re.escape(PKG), part) or re.findall(r'id=(\d+)', part)
    check('state ' + note, None, f'saved {dict(mine)} | android {held}')
    return dict(mine), held


def ready(home=True):
    install(ONE); install(TWO); finish_setup(home)
    check('android', None, sh('getprop ro.build.version.release') + ' ' + str(size()) + ' ' + sh('wm density').replace('\n', ' '))


def hold_home():
    """Hold right of the clock, where Home has only background."""
    t = tree(); c = next((n for n in t if re.fullmatch(r'\d+:\d\d', n.text)), None)
    if not c: raise AssertionError('no Home clock: ' + ', '.join(texts(t))[:400])
    hold((int(size()[0] * 0.92), c.centre[1]))


def open_space():
    if PKG in top() and 'Add shortcut' not in texts():
        key('BACK')
    if PKG in sh('cmd package resolve-activity --brief -a android.intent.action.MAIN -c android.intent.category.HOME'): key('HOME')
    else: launch()
    time.sleep(0.7); hold_home(); tap('Widgets', scroll=False); time.sleep(0.8)


def scroll(up=False, by=0.45):
    """Scroll the page at its left edge, outside the widgets."""
    a, b = (0.3, 0.3 + by) if up else (0.8, 0.8 - by)
    swipe(0.015, a, 0.015, b, 500)


def bottom():
    for _ in range(5): scroll()


def top_():
    for _ in range(5): scroll(up=True)


def rows():
    return [n for n in tree() if '×' in n.text]


def open_picker():
    n = find('Add widget')
    if not n:
        bottom(); n = find('Add widget')
    if not n: raise AssertionError('no Add widget: ' + ', '.join(texts())[:400])
    tap(n)
    if not wait('Search widgets…', 15): raise AssertionError('picker did not open: ' + ', '.join(texts())[:300])


def tap_create(always=False):
    t = tree()
    if always: tap(next(n for n in t if n.cls == 'CheckBox'))
    tap(next(n for n in t if n.cls == 'Button' and n.text.lower().startswith('create')))


def choose(query, label=None, dialog=True):
    time.sleep(1)
    for _ in range(3):
        type_text(query[0]); time.sleep(0.7); type_text(query[1:]); time.sleep(0.8)
        t = tree(); field = next((n.text for n in t if n.cls == 'EditText'), '')
        if field.strip().lower() == query: break
        log('typed', query, 'got', field)
        tap(find('Clear', t))
    r = [n for n in t if '×' in n.text]; n = next((x for x in r if label is None or x.text.startswith(label)), None)
    if not n:
        shot('no-row-' + query); key('BACK'); key('BACK')
        raise AssertionError(f'no widget for {query}: {[x.text for x in r]}')
    tap(n); time.sleep(1.8); t = tree()
    if dialog and any(x.cls == 'CheckBox' and x.text.startswith('Always allow') for x in t):
        shot('allow-dialog'); tap_create(always=True); time.sleep(1.8)
    return n.text


def add(query, label=None, on_home=False, dialog=True):
    open_picker()
    if on_home: tap('On Home', scroll=False)
    return choose(query, label, dialog)


def handles(nodes=None):
    return [n for n in (nodes or tree()) if re.fullmatch(r'Widget \d+ options', n.desc)]


def options(i):
    for _ in range(3):
        if handles() or find('Add widget'): break
        key('BACK')
    n = find(f'Widget {i} options')
    if not n:
        top_()
        for _ in range(5):
            n = find(f'Widget {i} options')
            if n: break
            scroll(by=0.3)
    tap(n); return n


# --- Widget space

def picker():
    open_space(); shot('space-empty', dump=True)
    n = find('Add widget')
    film('picker-first', lambda: tap(n), 10)
    shot('picker', dump=True)
    check('picker keyboard', None, sh('dumpsys input_method | grep -m1 mInputShown'))
    key('BACK'); shot('picker-after-back')
    for i in range(4):
        if not find('Search widgets…'): break
        shot(f'picker-list-{i}', dump=True); swipe(0.5, 0.8, 0.5, 0.4)
    for _ in range(3):
        if find('Search widgets…'): key('BACK')
    check('back on the empty page', bool(find('Add widget')), texts()[:6])


def two_widgets():
    add('size box', 'Size box'); shot('one-widget', dump=True)
    t = tree(); a, h = find('Add widget', t), handles(t)
    check('Add widget is below the widget', bool(a and h and a.box[1] >= h[0].box[3]), f'{a} {h}')
    add('long list', 'Long list'); time.sleep(2); shot('two-widgets', dump=True)
    state('two')


def list_scroll():
    top_(); t = tree()
    r = [n for n in t if re.fullmatch(r'Row \d+', n.text)]
    check('list rows drawn', len(r) > 1, r[:3])
    if not r: return
    x, y = r[1].centre; low = r[-1].centre[1]; before = handles(t)
    sh(f'input swipe {x} {low} {x} {r[0].centre[1]} 500'); time.sleep(1)
    t = tree(); s = [n.text for n in t if re.fullmatch(r'Row \d+', n.text)]
    check('list scrolls inside the widget', bool(s) and s[0] != r[0].text, f'{r[0].text}..{r[-1].text} -> {s}')
    check('page after a list scroll', None, f'{before} -> {handles(t)}'); shot('list-scrolled')
    n = find('Row', t, exact=False); adb('logcat', '-c', '-b', 'events'); tap(n)
    check('row tap reaches the app', 'LabWidget: tap -' in adb('logcat', '-d', '-s', 'LabWidget'), n.text)
    sh(f'input swipe 900 {y} 200 {y} 250'); time.sleep(1.2)
    check('sideways swipe on the list leaves the page', bool(find('Add shortcut')), texts()[:6])
    shot('after-sideways'); open_space()


def setup_widget():
    add('needs setup', 'Needs setup'); shot('setup-screen'); tap('Cancel setup', scroll=False); time.sleep(1.5)
    shot('setup-cancelled', dump=True); state('setup cancelled')
    check('cancelled setup adds nothing', not find('Setup missing') and not find('Setup finished'), texts()[:12])
    add('needs setup', 'Needs setup'); key('HOME'); time.sleep(1.5); shot('home-pressed-in-setup')
    open_space(); shot('space-after-home-in-setup', dump=True); state('home in setup')
    if find('interrupted', exact=False): tap(find('interrupted', exact=False)); shot('interrupted'); tap('Cancel')
    add('needs setup', 'Needs setup'); tap('Finish setup', scroll=False); time.sleep(2)
    shot('setup-finished', dump=True); check('finished setup adds it', bool(find('Setup finished')), texts()[:14]); state('setup finished')


def fill():
    for q, l in (('tap counter', 'Tap counter'), ('clock', None), ('calendar', None)):
        try:
            check('added', None, add(q, l)); time.sleep(1.5); shot('added-' + q, dump=True)
        except AssertionError as e:
            check('no ' + q, None, e); add('broken', 'Broken layout'); shot('added-broken', dump=True)
    saved, held = state('full'); n = len(saved.get('WIDGET_IDS', '').split(','))
    check('six widgets', n == 6, n); bottom(); time.sleep(0.5); shot('full-bottom', dump=True)
    check('no Add widget on a full page', not find('Add widget'), texts()[-6:])
    w, h = size(); hold((w // 2, find('Widget 6 options').box[3] + 60)); shot('full-page-menu', dump=True); key('BACK')
    top_(); shot('full-top')
    for i in range(4): scroll(by=0.4); shot(f'full-scroll-{i}')


def edit():
    top_(); options(1); shot('options', dump=True); tap('Edit widget'); shot('edit', dump=True)
    tap('Widget height'); shot('height', dump=True); key('BACK')
    options(1); tap('Edit widget'); tap('Widget background'); shot('background', dump=True); tap('Dark'); time.sleep(1); shot('dark')
    h = options(1); tap('Move'); shot('move', dump=True); tap('Move down'); time.sleep(1.2); shot('moved-down', dump=True)
    h = wait('Widget 1 options'); x, y = h.centre; before = h.box
    sh(f'input swipe {x} {y} {x} {y + 300} 800'); time.sleep(1.2); shot('resized', dump=True)
    n = find('Widget 1 options'); check('drag made it taller', bool(n) and n.box[1] > before[1] + 150, f'{before} -> {n}'); state('resized')
    top_(); a, b = find('Widget 1 options'), find('Widget 2 options')
    if a and b:
        saved = state('before reorder')[0]
        sh(f'input draganddrop {a.centre[0]} {a.centre[1]} {b.centre[0]} {b.centre[1] - 60} 1800'); time.sleep(1.5)
        after = state('after reorder')[0]; shot('reordered')
        check('hold and drag reorders', saved.get('WIDGET_IDS') != after.get('WIDGET_IDS'), (saved.get('WIDGET_IDS'), after.get('WIDGET_IDS')))
    options(1); tap('Edit widget'); tap('Swap widget'); wait('Search widgets…'); shot('swap', dump=True); choose('tap counter', 'Tap counter'); shot('swapped', dump=True); state('swapped')
    options(1); tap('Remove widget'); shot('remove', dump=True)
    tap([n for n in tree() if n.text == 'Remove widget'][-1]); time.sleep(1); shot('removed', dump=True); state('removed')
    bottom(); check('Add widget is back after a removal', bool(find('Add widget')), texts()[-5:]); shot('removed-bottom')


# --- Home

def home_add():
    open_space(); open_picker(); shot('picker-on-home', dump=True); tap('On Home', scroll=False); shot('on-home-ticked')
    choose('size box', 'Size box'); shot('home-one', dump=True)
    check('widget on Home', bool(find('Widget 1 options')) and not find('Add widget'), texts()[:10]); state('home one')


def home_resize():
    for dy in (260, 700, -900):
        n = find('Widget 1 options'); x, y = n.centre
        sh(f'input swipe {x} {y} {x} {max(40, min(y + dy, size()[1] - 40))} 700'); time.sleep(0.4); shot(f'home-resize-{dy}'); time.sleep(1); shot(f'home-resize-{dy}-later', dump=True)
    state('home resized')


def home_more():
    open_space(); add('removable box', 'Removable box', on_home=True); shot('home-two', dump=True); state('home two')
    open_space(); add('long list', 'Long list', on_home=True); shot('home-third-toast'); time.sleep(1); shot('home-third', dump=True); state('home three')
    for i in (1, 2):
        n = find(f'Widget {i} options')
        if n: x, y = n.centre; sh(f'input swipe {x} {y} {x} {y - 330} 700'); time.sleep(1.2)
    shot('home-two-small', dump=True)
    if not find('LIST TITLE'): open_space(); add('long list', 'Long list', on_home=True); time.sleep(1.5); shot('home-list', dump=True)
    open_space(); add('tap counter', 'Tap counter', on_home=True); shot('home-fourth-toast'); time.sleep(1); shot('home-fourth', dump=True); state('home four')


def home_touch():
    key('HOME'); t = tree(); r = [n for n in t if re.fullmatch(r'Row \d+', n.text)]
    if r:
        x = r[0].centre[0]; sh(f'input swipe {x} {r[-1].centre[1]} {x} {r[0].centre[1]} 500'); time.sleep(1)
        s = [n.text for n in tree() if re.fullmatch(r'Row \d+', n.text)]
        check('list scrolls on Home', bool(s) and s[0] != r[0].text, f'{r[0].text}..{r[-1].text} -> {s}'); shot('home-list-scrolled')
    n = find('Taps', exact=False)
    if n: tap(n); time.sleep(1); check('tap reaches a widget on Home', bool(find('Taps 1')), texts()[:12])
    n = find('BOTTOM')
    if n:
        x, y = n.centre; x = size()[0] // 2; sh(f'input swipe {x} {y} {x} {y - 500} 250'); time.sleep(1.5); shot('swipe-up-on-widget'); check('swipe up on a widget opens apps', not find('BOTTOM'), texts()[:8]); key('HOME')
        hold((x // 2, y)); shot('hold-widget-home'); check('hold on a widget shows its options', bool(find('Remove widget')), texts()[:8]); key('BACK')


def gone_app():
    open_space(); add('removable rows', 'Removable rows'); time.sleep(2); shot('space-removable'); key('HOME'); shot('home-before-uninstall')
    log(adb('install', '-r', '-t', ONE)); time.sleep(3); shot('home-after-widget-app-update', dump=True)
    adb('uninstall', 'lab.second'); time.sleep(3); shot('home-app-gone', dump=True); state('app gone')
    n = find('Widget unavailable', exact=False); check('placeholder on Home', bool(n), texts()[:12])
    open_space(); time.sleep(1); shot('space-app-gone', dump=True); tap('Widget unavailable', exact=False); shot('gone-options', dump=True); key('BACK')
    install(TWO); time.sleep(3); shot('space-app-back'); key('HOME'); time.sleep(1); shot('home-app-back')
    tap('Widget unavailable', exact=False); tap('Remove widget'); shot('gone-remove', dump=True); tap([n for n in tree() if n.text == 'Remove widget'][-1]); time.sleep(1); shot('gone-removed', dump=True); state('gone removed')


def home_move():
    options(1); shot('home-options', dump=True)
    if find('Move'): tap('Move')
    shot('home-move', dump=True); tap('Move to widget space'); time.sleep(1.2); shot('home-moved-away', dump=True)
    open_space(); shot('space-with-moved', dump=True); options(1)
    if find('Move'): tap('Move')
    tap('Move to Home'); time.sleep(0.4); shot('moved-home-toast'); time.sleep(1); shot('moved-home', dump=True); state('moved')


def home_below():
    key('HOME'); hold_home(); tap('Settings'); tap('Home screen'); tap('Widget placement'); shot('placement', dump=True); tap('Below apps'); key('HOME'); time.sleep(1); shot('home-below')


def reboot():
    adb('reboot'); time.sleep(8); adb('wait-for-device', timeout=180)
    for _ in range(90):
        if sh('getprop sys.boot_completed') == '1': break
        time.sleep(2)
    time.sleep(6); sh('input keyevent KEYCODE_WAKEUP'); sh('wm dismiss-keyguard'); time.sleep(4); shot('booted', dump=True); time.sleep(10); shot('booted-later', dump=True)
    check('Parem in front after a restart', PKG in top(), top()); state('after restart')
    open_space(); time.sleep(1); shot('space-after-restart', dump=True); bottom(); shot('space-after-restart-bottom')


# --- Permission

def not_home():
    ready(home=False); check('Parem is not Home', None, sh('cmd role holders android.app.role.HOME'))
    open_space(); n = find('Add widget'); film('picker-first', lambda: tap(n), 10); shot('picker'); choose('size box', 'Size box', dialog=False)
    shot('bind-dialog', dump=True); tap('Cancel', scroll=False); time.sleep(0.3); shot('bind-refused'); time.sleep(1); shot('bind-refused-later', dump=True); state('bind refused')
    add('size box', 'Size box', dialog=False); key('BACK'); time.sleep(0.3); shot('bind-back'); state('bind back')


def interrupted():
    add('size box', 'Size box', dialog=False); key('HOME'); time.sleep(1); launch(); time.sleep(1); shot('back-after-home-in-bind', dump=True); state('home in bind')
    for _ in range(2):
        if find('Create', exact=False): key('BACK'); time.sleep(1)
    open_space(); shot('space-after-interrupted', dump=True)
    n = find('interrupted', exact=False)
    if n: tap(n); shot('interrupted-sheet', dump=True); tap('Cancel'); time.sleep(1); shot('interrupted-cancelled')


def allowed():
    add('needs setup', 'Needs setup', dialog=False); shot('bind-dialog-2', dump=True)
    n = find('Create', exact=False); check('dialog texts', None, texts())
    tap_create(); time.sleep(1.5); shot('setup-after-bind')
    sh(f'run-as {PKG} kill $(pidof {PKG})'); time.sleep(1); state('killed in setup'); tap('Finish setup', scroll=False); time.sleep(2.5); shot('after-kill-in-setup', dump=True); state('after kill in setup')


def become_home():
    set_home(); key('HOME'); time.sleep(1); open_space(); add('size box', 'Size box', dialog=False); shot('dialog-as-home'); tap_create(always=True); time.sleep(1.5); shot('added-as-home', dump=True); state('added as home')
    add('tap counter', 'Tap counter', dialog=False); shot('added-without-dialog', dump=True); check('no dialog after Always allow', not find('Create', exact=False), texts()[:10])


# --- Tablet

def tablet_space():
    open_space(); shot('t-empty'); open_picker(); shot('t-picker', dump=True); choose('size box', 'Size box'); shot('t-one', dump=True)
    for q, l in (('long list', 'Long list'), ('tap counter', 'Tap counter'), ('clock', None), ('broken', 'Broken layout')):
        add(q, l)
    time.sleep(1); shot('t-five', dump=True); bottom(); shot('t-five-bottom', dump=True); check('Add widget at five', bool(find('Add widget')), '')
    top_(); options(1); shot('t-options'); tap('Move'); shot('t-move', dump=True); key('BACK')
    if find('Move to Home'): key('BACK')
    sh('settings put system accelerometer_rotation 0'); r = sh('settings get system user_rotation'); sh('settings put system user_rotation ' + ('1' if r.strip() != '1' else '0')); time.sleep(3)
    check('turned', None, sh('dumpsys window displays | grep -m1 cur=')); top_(); shot('t-turned', dump=True); bottom(); shot('t-turned-bottom', dump=True)
    options(1); shot('t-turned-options'); tap('Move'); tap('Move to Home'); time.sleep(1.5); key('HOME'); time.sleep(1); shot('t-turned-home', dump=True)
    sh('settings put system user_rotation ' + (r.strip() if r.strip() in '0123' else '0')); time.sleep(3); shot('t-home', dump=True)
    n = find('Widget 1 options'); x, y = n.centre; sh(f'input swipe {x} {y} {x} {y + 200} 700'); time.sleep(1); shot('t-home-resized', dump=True); state('tablet')


# --- Setup screens with and without Android's permission dialog

def picker_lists():
    open_space(); open_picker()
    for i in range(6): shot(f'picker-list-{i}'); swipe(0.5, 0.8, 0.5, 0.4, 600)
    for _ in range(3):
        if find('Search widgets…'): key('BACK')


def setup_opens(note):
    for _ in range(4):
        if 'Setup' in top() or 'deskclock' in top():
            shot('setup-' + note); return check('setup screen opens ' + note, True, top())
        time.sleep(1)
    shot('setup-' + note, dump=True); state(note)
    return check('setup screen opens ' + note, False, texts()[:12])


def setup_dialog_each_time():
    add('needs setup', 'Needs setup', dialog=False); shot('dialog'); tap_create(); time.sleep(1)
    if setup_opens('after the dialog'): tap('Finish setup', scroll=False); time.sleep(1.5)
    shot('after-dialog-and-setup', dump=True)


def setup_always():
    add('size box', 'Size box'); state('always allowed')
    for n in (1, 2):
        open_picker(); type_text('n'); time.sleep(0.7); type_text('eeds'); time.sleep(1)
        r = next(x for x in tree() if x.text.startswith('Needs setup'))
        film(f'setup-{n}', lambda: tap(r), 6)
        if setup_opens(f'always allowed {n}'): tap('Finish setup', scroll=False); time.sleep(1.5)
    add('clock', 'Analog')
    if setup_opens('clock app'):
        f = find('Clock face', exact=False)
        if f: tap(f); time.sleep(2); shot('clock-added', dump=True)
        else: key('BACK')
    options(1); tap('Edit widget'); tap('Swap widget'); wait('Search widgets…'); choose('needs setup', 'Needs setup')
    if setup_opens('swap'): tap('Cancel setup', scroll=False); time.sleep(1.5); shot('swap-cancelled', dump=True); state('swap cancelled')


# --- Home again, away from the resize handle

def two_on_home():
    open_space(); add('size box', 'Size box', on_home=True); time.sleep(1)
    open_space(); add('tap counter', 'Tap counter', on_home=True); time.sleep(1); shot('two', dump=True)


def no_room():
    open_space(); open_picker(); tap('On Home', scroll=False); type_text('l'); time.sleep(0.7); type_text('ong'); time.sleep(1)
    n = next(x for x in tree() if x.text.startswith('Long list')); x, y = n.centre
    sh(f'input tap {x} {y}')
    for i in range(3): shot(f'no-room-{i}')
    check('third widget of 200 dp', None, state('no room')[0].get('WIDGET_IDS'))


def touch_home():
    n = find('Taps 0'); w = size()[0]
    if n: tap((w // 4, n.centre[1])); time.sleep(1.5); check('tap reaches the widget', bool(find('Taps 1')), texts()[:12])
    n = find('Taps', exact=False); y = n.centre[1]
    sh(f'input swipe {w // 4} {y} {w // 4} {y - 600} 250'); time.sleep(1.5); shot('swipe-up-from-widget'); check('swipe up from a widget opens apps', not find('Widget 1 options'), texts()[:8]); key('HOME')
    options(1); tap('Remove widget'); tap([n for n in tree() if n.text == 'Remove widget'][-1]); time.sleep(1)
    open_space(); add('long list', 'Long list', on_home=True); time.sleep(2)
    r = [n for n in tree() if re.fullmatch(r'Row \d+', n.text)]; x = w // 4
    sh(f'input swipe {x} {r[2].centre[1]} {x} {r[0].centre[1]} 500'); time.sleep(1)
    a = [n.text for n in tree() if re.fullmatch(r'Row \d+', n.text)]; shot('home-list')
    check('list scrolls on Home', bool(a) and a[0] != 'Row 1', a)


def lock():
    hold_home(); tap('Settings'); tap('Home screen'); tap('Lock home layout'); time.sleep(0.5); shot('lock-on', dump=True); key('HOME'); time.sleep(1); shot('locked-home')
    before = state('locked')[0]; n = find('Widget 2 options'); x, y = n.centre
    sh(f'input swipe {x} {y} {x} {y - 260} 500'); time.sleep(1.5); after = state('locked, after a swipe')[0]; shot('locked-after-swipe')
    check('lock keeps the widget height', before.get('WIDGET_HEIGHTS') == after.get('WIDGET_HEIGHTS'), (before.get('WIDGET_HEIGHTS'), after.get('WIDGET_HEIGHTS')))
    options(1); shot('locked-options', dump=True); check('locked menu', None, texts()); key('BACK')
    hold_home(); tap('Settings'); tap('Home screen'); tap('Lock home layout'); key('HOME')


def crowded():
    """Six shortcuts, written straight into the settings to save time."""
    apps = [('Clock', 'com.google.android.deskclock'), ('Calendar', 'com.google.android.calendar'), ('Chrome', 'com.android.chrome'), ('Photos', 'com.google.android.apps.photos'), ('Maps', 'com.google.android.apps.maps'), ('Messages', 'com.google.android.apps.messaging')]
    f = 'shared_prefs/com.parem.launcher.xml'; x = sh(f'run-as {PKG} cat {f}')
    new = ''.join(f'<string name="APP_NAME_{i}">{a}</string><string name="APP_PACKAGE_{i}">{p}</string><string name="APP_USER_{i}">UserHandle{{0}}</string>' for i, (a, p) in enumerate(apps, 1)) + '<int name="HOME_APPS_NUM" value="6" />'
    adb('shell', f"run-as {PKG} sh -c 'cat > {f}'", data=x.replace('</map>', new + '</map>').encode())
    sh(f'run-as {PKG} sh -c "kill -9 $(pidof {PKG})"'); time.sleep(3); key('HOME'); time.sleep(2); shot('six-apps', dump=True); check('six apps and two widgets', None, texts()); state('crowded')
    time.sleep(5); shot('six-apps-later')
    n = handles()
    if n:
        x, y = n[-1].centre; sh(f'input swipe {x} {y} {x} {min(y + 400, size()[1] - 60)} 600'); time.sleep(0.5); shot('crowded-taller'); time.sleep(1); shot('crowded-taller-later', dump=True)


def big_text():
    for scale in ('1.3', '2.0'):
        sh('settings put system font_scale ' + scale); time.sleep(3); key('HOME'); time.sleep(1.5); shot('home-font-' + scale, dump=True)
        open_space(); shot('space-font-' + scale); open_picker(); shot('picker-font-' + scale); key('BACK')
        if find('Search widgets…'): key('BACK')
        key('HOME')
    sh('settings put system font_scale 1.0'); time.sleep(3)


# --- A page taller than the screen

def six():
    open_space(); add('size box', 'Size box'); add('long list', 'Long list'); add('calendar', 'Calendar schedule'); time.sleep(2); shot('schedule', dump=True)
    add('clock', 'Analog'); f = find('Clock face', exact=False)
    if f: tap(f); time.sleep(2)
    shot('clock', dump=True)
    if find('Select a Clock Face'): shot('clock-stuck', dump=True); key('BACK')
    add('tap counter', 'Tap counter'); add('broken', 'Broken layout'); time.sleep(1)
    ids = state('six')[0].get('WIDGET_IDS', '')
    if ids.count(',') < 5: add('removable box', 'Removable box')
    top_(); shot('six-0', dump=True)
    for i in range(1, 4): scroll(by=0.4); shot(f'six-{i}', dump=True)
    check('Add widget hidden at six', not find('Add widget'), state('six')[0].get('WIDGET_IDS'))


def list_rows():
    return [n for n in tree() if re.fullmatch(r'Row \d+', n.text)]


def tall_list():
    top_(); r = list_rows(); h = find('Widget 2 options').box; x = r[0].centre[0]
    sh(f'input swipe {x} {r[2].centre[1]} {x} {r[0].centre[1]} 500'); time.sleep(1.2); a = list_rows(); b = find('Widget 2 options').box
    check('list in a tall page scrolls first', a[0].text != 'Row 1' and abs(b[1] - h[1]) < 12, f'{r[0].text}->{a[0].text}, handle {h}->{b}'); shot('tall-list')
    for _ in range(9): sh(f'input swipe {x} {r[2].centre[1]} {x} {r[0].centre[1]} 60'); time.sleep(0.5)
    time.sleep(1); a = list_rows(); b = find('Widget 2 options'); shot('tall-list-end', dump=True); check('at the end of the list', None, f'{[n.text for n in a]} handle {b}')
    if a: sh(f'input swipe {x} {a[-1].centre[1]} {x} {a[-1].centre[1] - 400} 500'); time.sleep(1); shot('tall-list-past-end'); check('page follows past the end', None, handles())
    top_(); n = find('TOP'); y = n.centre[1] + 60; w = size()[0]
    sh(f'input swipe {w // 3} {y + 200} {w // 3} {y - 300} 400'); time.sleep(1); b = find('Widget 1 options'); check('page scrolls from a widget without a list', None, b); shot('page-scrolled-from-widget')
    top_(); hold((w // 3, y)); check('hold on a widget', bool(find('Remove widget')), texts()[:8]); key('BACK')
    sh(f'input swipe {w - 150} {y} 150 {y} 250'); time.sleep(1.2); check('sideways swipe goes Home', bool(find('Add shortcut')), texts()[:6])


def restart_app():
    sh(f'am force-stop {PKG}'); time.sleep(1); key('HOME'); time.sleep(2); open_space(); time.sleep(1.5); shot('after-force-stop', dump=True); state('after force stop')
    check('six handles after a cold start', None, handles())


def light():
    open_space(); key('HOME'); hold_home(); tap('Settings'); tap('Appearance'); shot('appearance', dump=True)
    tap('Theme', exact=False); shot('theme'); tap('Light', scroll=False); time.sleep(1); open_space(); shot('light-0'); scroll(by=0.4); shot('light-1'); scroll(by=0.4); shot('light-2')


# --- Large screen

def turn(n):
    sh('settings put system accelerometer_rotation 0'); sh(f'settings put system user_rotation {n}'); time.sleep(3.5)


def large():
    open_space(); add('size box', 'Size box')
    for q, l in (('long list', 'Long list'), ('calendar', 'Calendar month view'), ('tap counter', 'Tap counter'), ('removable box', 'Removable box'), ('removable rows', 'Removable rows')): add(q, l)
    time.sleep(1); shot('six-as-is', dump=True)
    n = find('Widget 1 options') or (top_(), find('Widget 1 options'))[1]; x, y = n.centre; sh(f'input swipe {x} {y} {x} {y + 260} 700'); time.sleep(1.5); shot('one-taller', dump=True)
    for r in (1, 0):
        turn(r); top_(); shot(f'six-turn-{r}', dump=True); bottom(); shot(f'six-turn-{r}-bottom', dump=True); check(f'no Add widget, turn {r}', not find('Add widget'), size())
    top_(); a, b = find('Widget 1 options'), find('Widget 4 options')
    if a and b:
        before = state('before')[0].get('WIDGET_IDS'); sh(f'input draganddrop {a.centre[0]} {a.centre[1]} {b.centre[0]} {b.centre[1] - 60} 1800'); time.sleep(1.5); check('drag across columns', before != state('after')[0].get('WIDGET_IDS'), before); shot('dragged')
    for i in range(3):
        top_(); options(1)
        if find('Move'): tap('Move')
        tap('Move to Home'); time.sleep(0.5); shot(f'to-home-{i}'); time.sleep(1)
    state('three to Home'); key('HOME'); time.sleep(1); shot('large-home', dump=True); swipe(0.75, 0.75, 0.75, 0.4, 500); time.sleep(1); shot('large-home-scrolled'); key('HOME')
    turn(1); key('HOME'); time.sleep(1); shot('large-home-turned', dump=True); turn(0); shot('large-home-back', dump=True)
    open_space(); open_picker(); shot('large-picker', dump=True); key('BACK')


# --- Limit across both pages, the end of a list, and later picker opens

def six_plain():
    open_space()
    for q, l in (('size box', 'Size box'), ('long list', 'Long list'), ('tap counter', 'Tap counter'), ('broken', 'Broken layout'), ('removable box', 'Removable box'), ('removable rows', 'Removable rows')): add(q, l)
    state('six')


def list_handoff():
    top_(); r = list_rows(); h = find('Widget 2 options').box[1]; x = r[0].centre[0]; lo, hi = r[2].centre[1], r[0].centre[1]; seen = []
    for i in range(16):
        sh(f'input swipe {x} {lo} {x} {hi} 90'); time.sleep(1.3); t = tree()
        rows_now = [n.text for n in t if re.fullmatch(r'Row \d+', n.text)]; w = find('Widget 2 options', t); seen.append((rows_now[:1] + rows_now[-1:], w.box[1] if w else None))
        if not w or abs(w.box[1] - h) > 12: break
    shot('handoff', dump=True); check('flings run through the list before the page moves', bool(seen) and len(seen) > 2 and 'Row 40' in str(seen[-2:]), f'handle was {h}: {seen}')


def limit():
    for _ in range(2):
        top_(); options(1); tap('Move'); tap('Move to Home'); time.sleep(1.5)
    bottom(); time.sleep(0.5); shot('four-here-two-on-home', dump=True); state('four and two'); check('Add widget with four on this page', bool(find('Add widget')), texts()[-5:])
    h = handles()[-1]; hold((size()[0] // 2, min(h.box[3] + 60, size()[1] - 180))); shot('menu-with-four', dump=True); check('page menu', None, texts()); key('BACK')
    options(4); tap('Remove widget'); tap([n for n in tree() if n.text == 'Remove widget'][-1]); time.sleep(1); bottom(); shot('three-here', dump=True)


def picker_again():
    open_space()
    for i in (2, 3):
        bottom(); n = find('Add widget'); film(f'picker-{i}', lambda: tap(n), 8); key('BACK')
        if find('Search widgets…'): key('BACK')


main({'space': [ready, picker, two_widgets, list_scroll, setup_widget, fill, edit],
      'home': [ready, home_add, home_resize, home_more, home_touch, home_move, gone_app, home_below, reboot],
      'bind': [not_home, interrupted, allowed, become_home],
      'tablet': [ready, tablet_space],
      'setup': [ready, picker_lists, setup_dialog_each_time, setup_always],
      'home2': [ready, two_on_home, no_room, touch_home, lock, crowded, big_text],
      'tall': [ready, six, tall_list, restart_app, light],
      'large': [ready, large],
      'last': [ready, picker, six_plain, list_handoff, limit, no_room, picker_again]})
