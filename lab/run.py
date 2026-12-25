"""Every screen at one or more sizes. Legs choose the sizes and the group."""
from lab import *
import html

STR = json.loads(pathlib.Path('lab/strings.json').read_text())
SDK = int(sh('getprop ro.build.version.sdk'))
FILE = 'shared_prefs/com.parem.launcher.xml'

# name: width px, height px, density
SHAPES = {
    'small': (720, 1280, 320), 'small360': (720, 1280, 360),
    'narrow': (640, 1280, 320), 'big': (1080, 2400, 540), 'phone': (1080, 2400, 420),
    'tab600p': (1200, 1920, 320), 'tab600l': (1920, 1200, 320),
    'tab840p': (1680, 2560, 320), 'tab840l': (2560, 1680, 320),
    'foldopen': (1840, 2208, 420), 'foldshut': (1080, 2092, 420),
}
APPS = {
    'en': ['Phone', 'Messages', 'Authenticator', 'Google Play Store', 'Calendar and reminders for the family', 'Camera', 'Maps', 'Podcasts'],
    'de': ['Telefon', 'Nachrichten', 'Einstellungen', 'Kontoverwaltung', 'Geschwindigkeitsmessung und Karten', 'Kamera', 'Karten', 'Verkehrsbetriebe'],
    'et': ['Telefon', 'Sõnumid', 'Autentimisrakendus', 'Google Play pood', 'Kalender ja meeldetuletused', 'Kaamera', 'Kaardid', 'Rongipiletid'],
    'ar': ['الهاتف', 'الرسائل', 'Authenticator', 'متجر Google Play', 'التقويم والتذكيرات العائلية', 'الكاميرا', 'خرائط', 'Podcasts'],
}
L = ['en']
TAG = ['']
nodes = []


def T(key):
    return STR[L[0]].get(key, key).split('\n')[0]


def look():
    """Dump into nodes and return the raw xml."""
    global nodes
    for _ in range(6):
        raw = adb('exec-out', 'uiautomator dump /data/local/tmp/ui.xml >/dev/null 2>&1; cat /data/local/tmp/ui.xml; rm /data/local/tmp/ui.xml', binary=True)
        try:
            nodes = [Node(e.attrib) for e in ET.fromstring(raw).iter('node')]
            return raw
        except ET.ParseError:
            time.sleep(0.5)
    nodes = []
    return b''


def cap(name):
    raw = look()
    stem = shot(f'{TAG[0]}-{name}')
    (OUT / (stem + '.xml')).write_bytes(raw)
    return stem


def pick(text):
    hits = [n for n in nodes if n.pkg == PKG or n.pkg == 'android' for s in (n.text, n.desc)
            if s and (s == text or s.split('\n')[0] == text or s.startswith(text + ',') or s.startswith(text + '.'))]
    return next((n for n in hits if n.clickable), hits[0] if hits else None)


def scroller():
    hits = [n for n in nodes if n.scrollable and n.pkg == PKG]
    return hits[-1] if hits else None


def drag(node, up=True):
    l, t, r, b = node.box
    x, h = (l + r) // 2, b - t
    a, z = b - h // 6, t + h // 5
    if not up:
        a, z = z, a
    sh(f'input swipe {x} {a} {x} {z} 700'); time.sleep(0.5)


def pages(name, most=3):
    cap(name)
    for i in range(most):
        s = scroller()
        if not s:
            return
        before = [(n.text, n.desc, n['bounds']) for n in nodes]
        drag(s); look()
        if [(n.text, n.desc, n['bounds']) for n in nodes] == before:
            return
        cap(f'{name}-more{i + 1}')


def go(key, raw=False):
    """Tap a row by its string key, scrolling when it is further down."""
    text = key if raw else T(key)
    n = pick(text)
    for _ in range(7):
        w, h = size()
        if n and n.box[3] - n.box[1] > 20:
            break
        s = scroller()
        if not s:
            look(); n = pick(text)
            if n: break
            time.sleep(0.4)
            continue
        drag(s); look(); n = pick(text)
    if not n:
        raise AssertionError(f'no {text!r}: ' + ', '.join(texts(nodes))[:500])
    x, y = n.centre
    sh(f'input tap {x} {y}'); time.sleep(0.8)


def back(times=1):
    for _ in range(times):
        sh('input keyevent KEYCODE_BACK'); time.sleep(0.6)


def part(name):
    """Record a failure of one group and go on with the next."""
    def wrap(f):
        def run(*a):
            try:
                f(*a)
            except Exception as e:
                check(f'{TAG[0]} {name} stopped', False, f'{type(e).__name__}: {e}')
                cap(name + '-stopped')
        return run
    return wrap


def shape(name, font=1.0):
    w, h, d = SHAPES[name]
    sh(f'wm size {w}x{h}; wm density {d}; settings put system font_scale {font}')
    time.sleep(2.5)


def stop():
    sh(f'am force-stop {PKG}')


def seed(values):
    """Write preferences while the app is stopped."""
    stop()
    raw = sh(f'run-as {PKG} cat {FILE}')
    root_ = ET.fromstring(raw) if raw.startswith('<?xml') else ET.Element('map')
    for key, value in values.items():
        for e in [e for e in root_ if e.get('name') == key]:
            root_.remove(e)
        if isinstance(value, bool):
            ET.SubElement(root_, 'boolean', name=key, value=str(value).lower())
        elif isinstance(value, list):
            e = ET.SubElement(root_, 'set', name=key)
            for v in value: ET.SubElement(e, 'string').text = v
        elif isinstance(value, int):
            ET.SubElement(root_, 'int', name=key, value=str(value))
        elif isinstance(value, float):
            ET.SubElement(root_, 'float', name=key, value=str(value))
        else:
            ET.SubElement(root_, 'string', name=key).text = value
    data = b"<?xml version='1.0' encoding='utf-8' standalone='yes' ?>\n" + ET.tostring(root_, encoding='utf-8')
    adb('shell', f"run-as {PKG} sh -c 'mkdir -p shared_prefs; cat > {FILE}'", data=data)
    stop()


def home():
    sh(f'am start -W -a android.intent.action.MAIN -c android.intent.category.HOME -n {PKG}/{ACTIVITY}')
    time.sleep(1)


def fresh():
    sh(f'pm clear {PKG}')
    if SDK >= 33:
        sh(f'cmd locale set-app-locales {PKG} --user 0 --locales {L[0]}'); time.sleep(0.5)


@part('setup')
def setup_pages():
    launch()
    pages('setup')
    go('not_now'); pages('setup-calm')
    go('menu_setup_calm'); pages('setup-rows')
    back(); look(); go('onboarding_feature_guide'); pages('setup-guide', 2)
    back()
    cap('home-first')


def sheet_open():
    return any(n.pkg == PKG and ((n.cls == 'FrameLayout' and n.clickable) or n['resource-id'] == 'android:id/button1') for n in nodes)


def close_sheets():
    for _ in range(7):
        look()
        if not sheet_open():
            return
        back()


def drawer():
    home(); swipe(0.5, 0.75, 0.5, 0.3); time.sleep(1.5); look()


def listed():
    """App rows of the list on screen."""
    i = next((i for i, n in enumerate(nodes) if n.cls == 'ListView' and n.pkg == PKG), len(nodes))
    return [n for n in nodes[i + 1:] if n.text and n.pkg == PKG]


@part('drawer')
def drawer_pages():
    drawer(); cap('drawer-first')
    back(); cap('drawer-list')
    drawer(); type_text('c'); time.sleep(0.8); cap('drawer-query'); back(3)
    drawer(); type_text('12*3'); time.sleep(0.8); cap('drawer-sum'); back(3)
    drawer(); back(); look(); hold(listed()[1]); cap('app-menu')
    go('settings_calm_section'); cap('app-menu-calm')
    go('app_menu_time_limit'); cap('limit')
    go('menu_duration'); cap('limit-wheel')
    close_sheets(); hold(listed()[1]); look()
    go('menu_manage_app'); cap('app-menu-manage')
    close_sheets(); hold(listed()[1]); look()
    go('rename'); time.sleep(0.8); cap('rename')
    close_sheets(); home()


def shortcuts(count=8):
    v = {'HOME_APPS_NUM': count, 'BAD_HABIT_APPS': 'com.android.settings=30', 'MINDFUL_PAUSE_APPS': 'com.android.settings',
         'GESTURE_LETTERS_ENABLED': True, 'HOME_GUIDANCE_SWIPE': True, 'HOME_GUIDANCE_LONG_PRESS': True,
         'FOCUS_SCHEDULE': '62,540,1020;65,1320,420', 'FOCUS_SCHEDULE_ENABLED': False,
         'AUTO_LAUNCH_SINGLE_MATCH': False, 'HIDDEN_APPS': ['com.android.chrome'], 'STATUS_BAR': True}
    for i, name in enumerate(APPS[L[0]][:count], 1):
        v[f'APP_NAME_{i}'] = name
        v[f'APP_PACKAGE_{i}'] = 'com.android.settings'
        v[f'APP_ACTIVITY_CLASS_NAME_{i}'] = 'com.android.settings.Settings'
        v[f'APP_USER_{i}'] = 'UserHandle{0}'
    return v


@part('home')
def home_pages():
    seed(shortcuts() | EXTRA)
    home(); time.sleep(1); cap('home-eight')
    first = pick(APPS[L[0]][0])
    if first:
        sh('input tap %d %d' % first.centre); time.sleep(1); cap('pause')
        time.sleep(6); cap('pause-ready'); back()
    look(); n = pick(APPS[L[0]][0])
    if n:
        hold(n); cap('shortcut-menu')
        go('menu_replace'); cap('shortcut-replace'); go('create_folder'); time.sleep(0.8); cap('folder')
        back(4)
    home()


def hold_home():
    """Hold a point of Home without a label on it."""
    home(); look()
    w, h = size(); x = int(w * (0.06 if L[0] == 'ar' else 0.94))
    taken = [n.box for n in nodes if n.pkg == PKG and (n.text or n.desc)]
    y = next((int(h * f / 100) for f in range(30, 85, 3)
              if not any(l <= x <= r and t - 12 <= h * f / 100 <= b + 12 for l, t, r, b in taken)), h // 2)
    hold((x, y))


@part('home menu')
def menu_pages():
    hold_home(); cap('home-menu')
    go('menu_widgets'); time.sleep(0.8); cap('widget-space')
    go('add_widget'); time.sleep(2.5); cap('widget-picker')
    type_text('clock'); time.sleep(1); cap('widget-picker-query')
    back(3); home()


def open_settings():
    hold_home(); look(); go('settings'); time.sleep(0.5)


ROWS = {
    'home_screen': ['apps_on_home_screen', 'home_layout_alignment', 'settings_clock_date', 'weather', 'widget_placement'],
    'appearance': ['theme_mode', 'text_size', 'font', 'show_icons', 'menu_choose_wall', 'daily_wallpaper_update'],
    'gestures': ['swipe_left_action', 'swipe_down_for', 'double_tap_action', 'gesture_letters'],
    'settings_app_list_search': ['contact_search', 'hidden_apps'],
    'settings_calm_section': ['settings_quiet_notifications', 'grayscale', 'app_limits', 'menu_week'],
    'settings_backup_android': [],
    'about_parem': ['licences'],
}


def topic(group):
    @part('topic ' + group)
    def run():
        look()
        if not pick(T(group)):
            open_settings(); look()
        if group == 'home_screen':
            pages('settings'); open_settings(); look()
        go(group); pages('topic-' + group)
        for key in ROWS[group]:
            look()
            if not pick(T(group)) and not pick(T(key)):
                open_settings(); look(); go(group); look()
            go(key); time.sleep(0.6 if key != 'menu_week' else 2.5)
            pages('sheet-' + key, 2)
            try:
                deeper(key)
            except AssertionError as e:
                check(f'{TAG[0]} below {key}', False, e)
            close_sheets()
    run()
    open_settings()


def deeper(key):
    if key == 'theme_mode':
        go('menu_automatic'); cap('theme-automatic')
        go('scheduled'); time.sleep(0.6); cap('theme-time')
    elif key == 'app_limits':
        n = [n for n in nodes if n.cls == 'Button' and '30' in n.text]
        sh('input tap %d %d' % n[0].centre); time.sleep(0.6); cap('limit-rule')
    elif key == 'grayscale':
        go('menu_computer'); pages('grayscale-computer')
    elif key == 'settings_quiet_notifications':
        go('quiet_continue'); pages('quiet-disclosure')
    elif key == 'swipe_left_action':
        go('menu_action'); pages('swipe-actions'); back(); look()
        go('open_app'); time.sleep(0.8); cap('app-picker'); back()
        look()
        if any(n.cls == 'EditText' for n in nodes): back()
    elif key == 'hidden_apps':
        back(2 if any(n.cls == 'EditText' and n.focused for n in nodes) else 1)


@part('focus')
def focus_pages():
    look()
    if not pick(T('settings_calm_section')):
        open_settings(); look()
    go('settings_calm_section'); look(); go('focus_mode'); cap('focus')
    go('menu_start'); cap('focus-wheel'); back()
    look(); s = T('focus_allowed_apps')
    n = next((n for n in nodes if s in (n.text or n.desc)), None)
    if n:
        sh('input tap %d %d' % n.centre); time.sleep(1); cap('focus-allowed'); back(2)
    look()
    if not pick(T('focus_schedule')):
        open_settings(); look(); go('settings_calm_section'); look(); go('focus_mode'); look()
    go('focus_schedule'); pages('focus-schedule', 2)
    go('focus_schedule_add'); pages('focus-days', 2)
    go({'ar': 'حسنًا'}.get(L[0], 'OK') if SDK >= 33 else 'OK', raw=True); time.sleep(0.8); cap('focus-time')
    close_sheets(); home()


@part('focus active')
def focus_active():
    seed({'FOCUS_MODE_ENABLED': True, 'FOCUS_MODE_WHITELIST': ''} | EXTRA)
    hold_home(); cap('home-menu-focus')
    go('focus_mode'); cap('focus-active'); go('disable_focus'); time.sleep(0.5); cap('focus-end')
    back(3); home(); look()
    n = pick(APPS[L[0]][0])
    if n:
        sh('input tap %d %d' % n.centre); time.sleep(0.3); cap('focus-blocked')
    seed({'FOCUS_MODE_ENABLED': False}); home()


@part('toasts')
def toasts():
    """Messages that Android cuts after two lines."""
    seed(shortcuts(4) | {'MINDFUL_PAUSE_APPS': '', 'BAD_HABIT_APPS': ''} | EXTRA)
    hold_home(); look(); go('quick_focus_25'); shot(TAG[0] + '-toast-quick-focus'); time.sleep(4)
    n = (look(), pick(APPS[L[0]][0]))[1]
    sh('input tap %d %d' % n.centre); time.sleep(0.5); shot(TAG[0] + '-toast-blocked'); time.sleep(4)
    seed({'FOCUS_MODE_ENABLED': False, 'FOCUS_SCHEDULE': '127,0,1439', 'FOCUS_SCHEDULE_ENABLED': True})
    home(); look(); n = pick(APPS[L[0]][0])
    sh('input tap %d %d' % n.centre); time.sleep(0.5); shot(TAG[0] + '-toast-scheduled'); time.sleep(4)
    seed({'FOCUS_SCHEDULE_ENABLED': False})


@part('default home')
def default_home():
    """Home as it stays after setup, without hints, for four and eight shortcuts."""
    set_home()
    for count in (4, 8):
        seed(shortcuts(count) | {'HOME_GUIDANCE_SWIPE': False, 'HOME_GUIDANCE_LONG_PRESS': False} | EXTRA)
        key('HOME'); home(); time.sleep(6); cap(f'home-plain-{count}')


@part('sums')
def sums():
    for i, text in enumerate(['100 - 30', '12*3', '10 / 4', '+1 555 0100']):
        drawer(); type_text(text); time.sleep(0.8); cap(f'search-{i}'); back(3)
    home()


@part('widget')
def widget_pages():
    set_home(); seed(shortcuts(4) | EXTRA); hold_home(); look()
    go('menu_widgets'); time.sleep(0.8); look(); go('add_widget'); time.sleep(2.5); look()
    go('menu_on_home'); type_text('analog'); time.sleep(1.5); cap('widget-found')
    n = next(n for n in nodes if n.pkg == PKG and n.text.startswith('Analog'))
    sh('input tap %d %d' % n.centre); time.sleep(2); cap('widget-allow')
    for text in ('Create', 'Allow', 'CREATE', 'ALLOW'):
        n = find(text, nodes)
        if n:
            sh('input tap %d %d' % n.centre); time.sleep(2.5); break
    look(); n = find('Scallop', nodes)
    if n:
        l, t, r, b = n.box; sh(f'input tap {(l + r) // 2} {t - 120}'); time.sleep(2.5)
    cap('widget-home')
    for name in LEG.get('turns', []):
        w, h, d = SHAPES[name]; sh(f'wm size {w}x{h}; wm density {d}'); time.sleep(3); cap('widget-home-' + name)


@part('fold')
def fold_pages():
    """Change the screen while something is open, there and back."""
    shut, wide = LEG['turns']
    def turn(name, label):
        w, h, d = SHAPES[name]; sh(f'wm size {w}x{h}; wm density {d}'); time.sleep(2.5); cap(f'{label}-{name}')
    def both(label):
        cap(f'{label}-before'); turn(wide, label); turn(shut, label)
    set_home(); seed(shortcuts() | {'HOME_GUIDANCE_SWIPE': False, 'HOME_GUIDANCE_LONG_PRESS': False} | EXTRA)
    home(); time.sleep(6); both('turn-home')
    drawer(); type_text('c'); time.sleep(0.8); both('turn-search'); back(3)
    open_settings(); look(); go('appearance'); look(); both('turn-topic')
    go('theme_mode'); look(); both('turn-sheet')
    look()
    if sheet_open(): go('menu_automatic'); look(); go('scheduled'); time.sleep(0.8); both('turn-time')
    close_sheets(); open_settings(); look(); go('settings_calm_section'); look(); go('focus_mode'); look(); go('menu_start')
    look(); w, h = size(); n = next((n for n in nodes if n.cls == 'NumberPicker'), None)
    if n:
        l, t, r, b = n.box; sh(f'input swipe {(l + r) // 2} {b - 20} {(l + r) // 2} {(t + b) // 2 - 40} 500'); time.sleep(1)
    both('turn-wheel'); close_sheets()
    open_settings(); look(); go('settings_calm_section'); look(); go('menu_week'); time.sleep(2.5); both('turn-week'); close_sheets()
    hold_home(); look(); go('menu_widgets'); look(); go('add_widget'); time.sleep(2.5); both('turn-widgets'); close_sheets(); home()


@part('fields')
def field_pages():
    """Sheets with a text field, with the keyboard up."""
    def ime(label):
        n = next((n for n in nodes if n.cls == 'EditText'), None)
        if n:
            sh('input tap %d %d' % n.centre); time.sleep(1.5)
        cap(label)
    hold_home(); look(); go('settings'); look(); go('settings_calm_section'); look(); go('settings_quiet_notifications'); time.sleep(0.8); look()
    ime('field-quiet'); type_text('ca'); time.sleep(0.8); cap('field-quiet-typed'); close_sheets()
    open_settings(); look(); go('settings_calm_section'); look(); go('focus_mode'); look()
    n = next(n for n in nodes if T('focus_allowed_apps') in (n.text or n.desc))
    sh('input tap %d %d' % n.centre); time.sleep(1); look(); ime('field-focus'); type_text('ca'); time.sleep(0.8); cap('field-focus-typed'); close_sheets()
    open_settings(); look(); go('settings_calm_section'); look(); go('app_limits'); look(); go('menu_add_app'); time.sleep(0.8); look()
    ime('field-limit'); type_text('ca'); time.sleep(0.8); cap('field-limit-typed'); close_sheets()
    open_settings(); look(); go('home_screen'); look(); go('weather'); time.sleep(0.5); look()
    ime('field-weather'); close_sheets(); home(); look()
    n = pick(APPS[L[0]][0]); hold(n); look(); go('app_menu_rename_home'); time.sleep(1.2); look(); ime('field-rename-home'); close_sheets(); home(); look()
    hold(pick(APPS[L[0]][0])); look(); go('menu_replace'); look(); go('create_folder'); time.sleep(0.8); look(); ime('field-folder'); close_sheets(); home(); look()
    hold(pick(APPS[L[0]][0])); look(); go('menu_replace'); look(); go('add_website'); time.sleep(0.8); look(); ime('field-website'); close_sheets()
    drawer(); back(); look(); hold(listed()[1]); look(); go('rename'); time.sleep(1.2); look(); ime('field-rename'); close_sheets()
    hold_home(); look(); go('menu_widgets'); look(); go('add_widget'); time.sleep(2.5); type_text('systemui'); time.sleep(1); cap('field-widget-system'); close_sheets(); home()


@part('bar')
def bar_shift():
    """Does a sheet move the page behind it when the status bar is off?"""
    seed(shortcuts(4) | EXTRA | {'STATUS_BAR': False}); open_settings(); look(); go('appearance'); cap('bar-page')
    go('theme_mode'); cap('bar-sheet'); close_sheets(); home(); cap('bar-home'); hold_home(); cap('bar-home-menu'); close_sheets()


EXTRA = {}
EXTRA_PARTS = ('toasts', 'default_home', 'sums', 'widget_pages', 'fold_pages', 'field_pages', 'bar_shift')


def walk():
    sh('settings put secure show_ime_with_hard_keyboard 1')
    check('android', None, sh('getprop ro.build.version.release'))
    install()
    group = LEG['part']
    for run in LEG['runs']:
        EXTRA.clear(); EXTRA.update(run.get('prefs', {}))
        L[0] = run.get('lang', 'en')
        TAG[0] = f"{run['shape']}-{run.get('font', 1)}-{L[0]}" + ('-light' if EXTRA.get('APP_THEME') == 1 else '') + run.get('tag', '')
        log('##', TAG[0])
        began = time.time()
        shape(run['shape'], run.get('font', 1.0))
        fresh()
        sh(f'appops set {PKG} GET_USAGE_STATS allow')
        if 'main' in group:
            setup_pages(); seed({'AUTO_LAUNCH_SINGLE_MATCH': False} | EXTRA); drawer_pages(); home_pages(); menu_pages(); focus_pages(); focus_active()
        for name in group.split('+'):
            if name in EXTRA_PARTS:
                if name != 'default_home' and name != 'fold_pages' and name != 'widget_pages':
                    seed(shortcuts() | {'ONBOARDING_VERSION_SEEN': 3} | EXTRA)
                else:
                    seed({'ONBOARDING_VERSION_SEEN': 3})
                globals()[name]()
        if 'settings' in group:
            shape(run['shape'], run.get('font', 1.0))
            seed(shortcuts() | {'ONBOARDING_VERSION_SEEN': 3} | EXTRA); home(); open_settings()
            for g in run.get('topics', ROWS):
                topic(g)
        log('seconds', TAG[0], round(time.time() - began))
        home()


main([walk])
