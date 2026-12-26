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
    'foldopen': (1840, 2208, 420), 'foldshut': (1080, 2092, 420), 'phonel': (2400, 1080, 420),
}
APPS = {
    'en': ['Phone', 'Messages', 'Authenticator', 'Google Play Store', 'Calendar and reminders for the family', 'Camera', 'Maps', 'Podcasts'],
    'de': ['Telefon', 'Nachrichten', 'Einstellungen', 'Kontoverwaltung', 'Geschwindigkeitsmessung und Karten', 'Kamera', 'Karten', 'Verkehrsbetriebe'],
    'et': ['Telefon', 'Sõnumid', 'Autentimisrakendus', 'Google Play pood', 'Kalender ja meeldetuletused', 'Kaamera', 'Kaardid', 'Rongipiletid'],
    'ar': ['الهاتف', 'الرسائل', 'Authenticator', 'متجر Google Play', 'التقويم والتذكيرات العائلية', 'الكاميرا', 'خرائط', 'Podcasts'],
}
APPS['he'] = ['טלפון', 'הודעות', 'Authenticator', 'Google Play', 'לוח שנה ותזכורות למשפחה', 'מצלמה', 'מפות', 'Podcasts']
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
            if s and (s == text or s.split('\n')[0] == text or s.startswith(text + ',') or s.startswith(text + '.') or s.startswith(text + ' ·'))]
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
    w, h = size(); x = int(w * (0.06 if L[0] in ('ar', 'he') else 0.94))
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


# ---- retest: pickers and fields with the keyboard up ----
def ime_top():
    """Where the keyboard starts, or None. Read from the window manager, since the node list knows only one window."""
    raw = sh('dumpsys window InputMethod'); h = size()[1]
    if 'isVisible=true' not in raw and 'mHasSurface=true' not in raw: return None
    g = re.search(r'mGivenContentInsets=\[\d+,(\d+)\]', raw); f = re.search(r' (?:mFrame|frame)=\[(-?\d+),(-?\d+)\]\[(\d+),(\d+)\]', raw)
    y = (int(g.group(1)) if g else 0) + (int(f.group(2)) if f else 0)
    return y if 0 < y < h else None


def inside(n, top): l, t, r, b = n.box; return b - t > 20 and (t + b) / 2 < top


def edit(): return next((n for n in nodes if n.cls == 'EditText' and n.pkg == PKG), None)


def results(name, wanted=1):
    """Rows of apps or places above the keyboard, without touching anything."""
    top = ime_top(); look(); e = edit(); h = size()[1]; limit = top or h
    below = [n for n in nodes if n.pkg == PKG and e and n.box[1] >= e.box[3] - 4 and n.text and n.cls in ('CheckBox', 'TextView') and n.text.split('\n')[0] not in (T('a11y_all_apps'), T('cancel'), T('save')) and not n.text.startswith('Selected')]
    ok = [n.text.replace('\n', ' ')[:24] for n in below if inside(n, limit)]; stem = cap(name)
    check(f'{TAG[0]} {name}: results above the keyboard', len(ok) >= wanted, f'keyboard {top} of {h}, field {e and e.box}, seen {ok[:5]}, hidden {len(below) - len(ok)} [{stem}]')
    return top


def buttons(name, *labels):
    """Are the sheet's buttons above the keyboard at once, or after scrolling the sheet?"""
    top = ime_top() or size()[1]; look()
    def there(): return [x for x in labels if (n := pick(x)) and inside(n, ime_top() or size()[1])]
    first = there(); after = first
    for _ in range(3):
        if len(after) == len(labels): break
        e = edit(); x = size()[0] // 2; a = min(top - 30, (e.box[3] if e else top) - 10); sh(f'input swipe {x} {a} {x} {max(80, a - 420)} 500'); time.sleep(0.6); look(); after = there()
    stem = cap(name + '-buttons'); check(f'{TAG[0]} {name}: buttons', len(after) == len(labels), f'at once {first}, after scrolling {after}, wanted {list(labels)} [{stem}]')


def line_up(name):
    """Left edge of the text of title, field and buttons, in dp."""
    d = SHAPES[TAG[0].split('-')[0]][2] / 160; rows = [(n.cls, (n.text or n.desc)[:18].replace('\n', ' '), round(n.box[0] / d), round((size()[0] - n.box[2]) / d)) for n in nodes if n.pkg == PKG and (n.text or n.desc)]
    check(f'{TAG[0]} {name}: edges in dp', None, rows[:9])


def settings_to(*rows):
    open_settings()
    for r in rows: look(); go(r); time.sleep(0.4)
    time.sleep(0.6); look()


def field(name, typed='', wait=1.0):
    e = edit() or (look(), edit())[1]
    for _ in range(4):
        if e and e.box[3] - e.box[1] > 40: break
        s = scroller(); drag(s) if s else None; look(); e = edit()
    sh('input tap %d %d' % e.centre); time.sleep(1.2)
    if typed: type_text(typed); time.sleep(wait)


@part('pickers')
def pick_pages():
    set_home()
    settings_to('settings_calm_section', 'focus_mode'); n = next(n for n in nodes if T('focus_allowed_apps') in (n.text or n.desc)); sh('input tap %d %d' % n.centre); time.sleep(1.2); look(); line_up('focus picker')
    field('focus'); results('focus-empty'); type_text('c'); time.sleep(0.8); results('focus-c')
    n = next((n for n in nodes if n.cls == 'CheckBox' and inside(n, ime_top() or 9999)), None)
    if n: sh('input tap %d %d' % n.centre); time.sleep(0.8); results('focus-ticked'); type_text('a'); time.sleep(0.8); results('focus-ca', 2); type_text('zz'); time.sleep(0.8); results('focus-none')
    buttons('focus', T('cancel'), T('save')); close_sheets()
    settings_to('settings_calm_section', 'app_limits'); go('menu_add_app'); time.sleep(1); look(); field('limit', 'ca'); results('limit-ca'); close_sheets()
    settings_to('settings_calm_section', 'settings_quiet_notifications'); go('quiet_continue') if not edit() and pick(T('quiet_continue')) else None; time.sleep(0.8); look()
    if edit(): field('quiet', 'ca'); results('quiet-ca'); buttons('quiet', T('cancel'), T('quiet_continue'))
    else: cap('quiet-without-field')
    close_sheets()
    settings_to('home_screen', 'weather'); line_up('weather'); field('weather', 'Tart', 5); results('weather-tart', 2); type_text('u'); time.sleep(5); results('weather-tartu'); type_text('zzz'); time.sleep(6); results('weather-nothing'); close_sheets(); home(); look()
    n = pick(APPS[L[0]][0]); hold(n); look(); go('menu_replace'); look(); go('create_folder'); time.sleep(0.8); look(); line_up('folder'); field('folder'); buttons('folder', T('save'))
    back(); look(); go('select_apps'); time.sleep(1); look(); field('folder-apps', 'ca'); results('folder-ca'); buttons('folder-apps', T('cancel'), T('quiet_continue')); close_sheets()


@part('small fields')
def small_fields():
    home(); look(); hold(pick(APPS[L[0]][0])); look(); go('app_menu_rename_home'); time.sleep(1.2); look(); line_up('rename'); field('rename'); buttons('rename', T('save')); close_sheets(); home(); look()
    hold(pick(APPS[L[0]][0])); look(); go('menu_replace'); look(); go('add_website'); time.sleep(1); look(); line_up('website'); field('website'); cap('website'); buttons('website', T('save')); close_sheets(); home()


def inj(line): return sh('CLASSPATH=/data/local/tmp/inj.jar app_process / Inj ' + line, timeout=60)


def boxes(): return [(n.text.split('\n')[0], n.checked, n) for n in nodes if n.cls == 'CheckBox' and n.pkg == PKG]


def stored(key):
    raw = sh(f'run-as {PKG} cat {FILE}'); e = next((e for e in ET.fromstring(raw) if e.get('name') == key), None)
    return None if e is None else (e.get('value') or e.text or [c.text for c in e])


@part('quick ticks')
def quick_ticks():
    """Different rows, tapped one soon after the other. gap is from one lift to the next touch, a tap lasts 30 ms."""
    adb('push', next(pathlib.Path('apk').rglob('inj.jar')), '/data/local/tmp/inj.jar'); set_home()
    def open_(): settings_to('settings_calm_section', 'focus_mode'); n = next(n for n in nodes if T('focus_allowed_apps') in (n.text or n.desc)); sh('input tap %d %d' % n.centre); time.sleep(1.2); back() if ime_top() else None; look()
    def tapped(rows, gap): return inj(f' w {gap} '.join('t %d %d' % r[2].centre for r in rows)).replace('\n', ' ')
    def on(): look(); return [a for a, c, _ in boxes() if c]
    install(next(str(x) for x in pathlib.Path('apk').rglob('lab-ticks.apk')))
    def frames(pkg): return ' '.join(re.findall(r'(\d+)th percentile: (\d+ms)', sh(f'dumpsys gfxinfo {pkg}'))[i][j] for i in range(2) for j in (0, 1)) if 'percentile' in sh(f'dumpsys gfxinfo {pkg}') else ''
    seed({'FOCUS_MODE_WHITELIST': ''}); open_(); sh(f'dumpsys gfxinfo {PKG} reset')
    for gap in (360, 320, 270, 220, 160):
        lost, all_ = 0, 0
        for turn_ in range(4):
            before = on(); rows = boxes()[:4]; tapped(rows, gap); time.sleep(1.2); got = on(); all_ += 4; lost += sum((r[0] in before) == (r[0] in got) for r in rows)
        check(f'{TAG[0]} Parem list, {gap} ms between taps', lost == 0, f'{lost} of {all_} taps lost, frames {frames(PKG)}')
    cap('quick-parem'); close_sheets()
    for how in ('again', 'row'):
        sh(f'am start -W -S -n lab.ticks/.Ticks --es how {how}'); time.sleep(1.5); sh('dumpsys gfxinfo lab.ticks reset')
        def marks(): look(); return [(n.text, n.checked, n) for n in nodes if n.pkg == 'lab.ticks' and n.text.startswith('Row')]
        for gap in (360, 320, 270, 220, 160):
            lost, all_ = 0, 0
            for turn_ in range(4):
                old = marks()[:4]; tapped(old, gap); time.sleep(1.0); new = marks()[:4]; all_ += 4; lost += sum(x[1] == y[1] for x, y in zip(old, new))
            check(f'plain list, tells {"the whole list" if how == "again" else "only its row"}, {gap} ms', None, f'{lost} of {all_} taps lost, frames {frames("lab.ticks")}')
        shot('plain list ' + how)
    home()
    seed({'FOCUS_MODE_WHITELIST': ''}); open_(); rows = boxes()[:4]; tapped(rows, 450); time.sleep(1); want = {x[0] for x in rows}; check(f'{TAG[0]} ticks before the search', set(on()) == want, on())
    r = tapped([rows[1], rows[1]], 90); time.sleep(1); want -= {rows[1][0]}; got = on(); check(f'{TAG[0]} a double tap on one row counts once', set(got) == want, f'{got} wanted {want} {r}')
    field('search', 'm'); look(); others = [x for x in boxes() if not x[1] and inside(x[2], ime_top() or 9999)][:2]; r = tapped(others, 450); time.sleep(1); want |= {x[0] for x in others}; cap('quick-search-ticked')
    type_text('a'); time.sleep(0.8); [key('DEL') for _ in range(2)]; time.sleep(0.6); back(); look(); got = on(); cap('quick-after-search'); check(f'{TAG[0]} ticks after the search', set(got) == want, f'{got} wanted {want}, ticked while searching {[x[0] for x in others]}')
    two = [x for x in boxes() if x[1]][:2]; tapped(two, 450); time.sleep(0.8); want -= {x[0] for x in two}; got = on(); check(f'{TAG[0]} two unticks', set(got) == want, f'{got} wanted {want}'); cap('quick-unticked')
    spare = [x for x in boxes() if not x[1]][:6]; tapped(spare, 450); time.sleep(0.3); shot(f'{TAG[0]}-quick-limit'); time.sleep(1); got = on(); check(f'{TAG[0]} stops at five', len(got) == 5 or len(spare) + len(want) < 5, got); want = set(got)
    go('save'); time.sleep(1); raw = stored('FOCUS_MODE_WHITELIST'); check(f'{TAG[0]} saved', isinstance(raw, str) and len([x for x in raw.split(',') if x]) == len(want), f'{raw} for {sorted(want)}'); open_(); check(f'{TAG[0]} exactly those are ticked again', set(on()) == want, f'{on()} wanted {sorted(want)}'); cap('quick-reopened'); close_sheets()


# ---- retest: settings pages, turning, directions ----
@part('settings look')
def look_pages():
    set_home(); open_settings(); cap('topics')
    for g in ('home_screen', 'appearance', 'gestures', 'settings_app_list_search', 'settings_calm_section', 'settings_backup_android'):
        look(); go(g); pages('topic-' + g, 2); back(); look()
    settings_to('appearance', 'theme_mode'); cap('sheet-theme'); go('menu_automatic'); look(); go('scheduled'); time.sleep(0.8); cap('time'); close_sheets()
    settings_to('home_screen', 'settings_clock_date'); cap('sheet-choice'); close_sheets(); settings_to('home_screen', 'home_layout_alignment'); cap('sheet-alignment'); close_sheets()
    settings_to('settings_calm_section', 'focus_mode'); cap('sheet-focus'); go('focus_schedule'); pages('sheet-schedule', 1); close_sheets()
    settings_to('settings_calm_section', 'settings_quiet_notifications'); pages('sheet-quiet', 1); close_sheets(); settings_to('settings_calm_section', 'grayscale'); pages('sheet-grayscale', 1); close_sheets(); settings_to('gestures', 'double_tap_action'); cap('sheet-double'); close_sheets()
    home(); look(); hold(pick(APPS[L[0]][0])); cap('sheet-shortcut'); close_sheets(); hold_home(); cap('sheet-home'); close_sheets()


def turn(name): w, h, d = SHAPES[name]; sh(f'wm size {w}x{h}; wm density {d}'); time.sleep(2.5)


@part('turning')
def turn_pages():
    """Open a sheet, turn, look at the page behind, turn back, close."""
    a, b = LEG['turns']; set_home(); turn(a)
    def width(): look(); r = [n.box for n in nodes if n.pkg == PKG and n.cls in ('LinearLayout', 'Switch', 'Button', 'ListView') and n.clickable]; return max((x[2] - x[0] for x in r), default=0)
    for name, rows, back_ in (('settings', ('appearance', 'theme_mode'), 0), ('time', ('appearance', 'theme_mode', 'menu_automatic', 'scheduled'), 0), ('steps', ('appearance', 'text_size'), 0), ('focus', ('settings_calm_section', 'focus_mode', 'menu_start'), 0), ('weather', ('home_screen', 'weather'), 0)):
        turn(a); settings_to(*rows); cap(f'{name}-{a}'); turn(b); cap(f'{name}-{b}'); turn(a); cap(f'{name}-back'); turn(b); close_sheets(); cap(f'{name}-closed'); home()
    turn(a); drawer(); back(); look(); hold(listed()[1]); cap(f'list-{a}'); turn(b); cap(f'list-{b}'); close_sheets(); cap('list-closed'); home(); turn(a); hold_home(); cap(f'home-{a}'); turn(b); cap(f'home-{b}'); close_sheets(); cap('home-closed'); home(); turn(a)


@part('new alignment')
def bar_time():
    """The time picker upright and on its side."""
    for name in LEG.get('times', ['phone', 'small']):
        turn(name); settings_to('appearance', 'theme_mode', 'menu_automatic', 'scheduled'); time.sleep(0.5); cap('time-' + name); look(); ok = pick('OK'); check(f'{TAG[0]} time picker {name}: OK is on the screen', bool(ok) and ok.box[3] <= size()[1] and ok.box[3] - ok.box[1] > 40, ok); go('OK', raw=True); time.sleep(0.8); cap('time-second-' + name); close_sheets(); home()


@part('rotation')
def rotate_pages():
    """Turn the phone itself, with a sheet and with the time picker open."""
    def spin(n): sh(f'settings put system accelerometer_rotation 0; settings put system user_rotation {n}'); time.sleep(2.5)
    def way(): return re.findall(r'(?:mCurrentRotation|mRotation)=\\w+', sh('dumpsys window displays'))[:1]
    for name, rows in (('theme', ('appearance', 'theme_mode')), ('time', ('appearance', 'theme_mode', 'menu_automatic', 'scheduled')), ('weather', ('home_screen', 'weather'))):
        spin(0); settings_to(*rows); spin(1); cap(f'{name}-turned'); check(f'{name}: turned', None, way()); spin(0); cap(f'{name}-upright'); close_sheets(); cap(f'{name}-closed'); home()
    sh('am start -W -a android.settings.SETTINGS'); spin(1); shot('another app on its side'); home(); cap('home-from-landscape'); hold_home(); cap('home-menu-from-landscape'); spin(0); cap('home-menu-upright'); close_sheets(); home()


# ---- retest 2: matches first, quick ticks again, sides of texts ----
def heading():
    """The numbers in "Selected (N)" on screen."""
    return [int(m.group(1)) for n in nodes if n.pkg == PKG and (m := re.fullmatch(r'Selected \((\d+)\)', n.text))]


def allowed_open(keep=False):
    """Settings, Calm, Focus mode, Allowed apps. Hides the keyboard unless keep."""
    settings_to('settings_calm_section', 'focus_mode'); n = next(n for n in nodes if T('focus_allowed_apps') in (n.text or n.desc)); sh('input tap %d %d' % n.centre); time.sleep(1.2)
    back() if ime_top() and not keep else None; look()


def launchers():
    r = sh('cmd package query-activities --brief -a android.intent.action.MAIN -c android.intent.category.LAUNCHER'); return [x.strip().split('/')[0] for x in r.split('\n') if '/' in x]


FIVE = ['com.android.settings', 'com.google.android.apps.messaging', 'com.google.android.dialer', 'com.android.dialer', 'com.google.android.apps.photos', 'com.google.android.apps.maps', 'com.google.android.youtube', 'com.google.android.gm', 'com.google.android.documentsui', 'com.google.android.apps.docs']


def five(n=5):
    have = launchers(); got = [p for p in FIVE if p in have][:n]
    if len(got) < n: check('walk: enough apps', False, have)
    return got


def quick_run(kind, rows_of):
    """Sixteen taps at each pause, four rows four times. The number in the heading has to follow."""
    def tapped(rows, gap): return inj(f' w {gap} '.join('t %d %d' % r[2].centre for r in rows)).replace('\n', ' ')
    for gap in (360, 270, 220, 160):
        lost, all_, wrong, heads = 0, 0, [], 0
        for turn_ in range(4):
            look(); before = {a for a, c, _ in boxes() if c}; rows = rows_of(); tapped(rows, gap); time.sleep(1.2); look(); got = {a for a, c, _ in boxes() if c}; all_ += len(rows); lost += sum((r[0] in before) == (r[0] in got) for r in rows); h = heading(); heads += len(h)
            if h and h[0] != len(got): wrong.append((h[0], sorted(got)))
        check(f'{TAG[0]} {kind}, {gap} ms: taps', None if lost else True, f'{lost} of {all_} lost'); check(f'{TAG[0]} {kind}, {gap} ms: the number in the heading', (not wrong) if heads else None, f'{heads} looks, wrong {wrong}')
    rows = rows_of(); tapped(rows[:3], 160); time.sleep(0.12); shot(f'{TAG[0]}-{kind}-right-after'); time.sleep(1.1); look(); got = {a for a, c, _ in boxes() if c}; cap(f'{kind} at the end'); check(f'{TAG[0]} {kind}: heading at the end', heading()[0] == len(got) if heading() else None, f'{heading()} {sorted(got)}'); return got


@part('quick again')
def quick_again():
    adb('push', next(pathlib.Path('apk').rglob('inj.jar')), '/data/local/tmp/inj.jar'); set_home(); one = five(1)[0]
    def ticks_kept(kind, got):
        """Scrolling away and back shows the same, and saving keeps exactly that."""
        s = scroller(); drag(s); drag(s, up=False); drag(s, up=False); look(); now = {a for a, c, _ in boxes() if c}; check(f'{TAG[0]} {kind}: same after scrolling', now == got, f'{sorted(now)} was {sorted(got)}')
        back() if ime_top() else None; look(); go('save'); time.sleep(1); raw = [x for x in (stored('FOCUS_MODE_WHITELIST') or '').split(',') if x]; allowed_open(); again = {a for a, c, _ in boxes() if c}; cap(f'{kind} reopened')
        check(f'{TAG[0]} {kind}: saved what was ticked', len(raw) == len(got) and again == got, f'{raw}; reopened {sorted(again)}, ticked {sorted(got)}'); check(f'{TAG[0]} {kind}: reopened heading', heading() == ([len(got)] if got else []), heading()); close_sheets()
    seed({'FOCUS_MODE_WHITELIST': ''}); allowed_open(); got = quick_run('list', lambda: boxes()[:4]); ticks_kept('list', got)
    seed({'FOCUS_MODE_WHITELIST': one}); allowed_open(); check('one is ticked', heading() == [1], heading()); first = boxes()[0][0]; got = quick_run('list with a heading', lambda: [x for x in boxes() if x[0] != first][:4]); ticks_kept('list with a heading', got)
    seed({'FOCUS_MODE_WHITELIST': one}); allowed_open(True); field('quick', 'c'); look(); cap('searched c'); top = ime_top() or 9999; got = quick_run('after a search', lambda: [x for x in boxes() if x[0] != first and inside(x[2], top)][:4]); ticks_kept('after a search', got)


def below_field():
    """Texts of the picker under its search field, from top to bottom, and the ones above the keyboard."""
    e = edit(); top = ime_top() or size()[1]; r = [n for n in nodes if n.pkg == PKG and e and n.box[1] >= e.box[3] - 6 and n.text and n.cls in ('CheckBox', 'TextView')]
    return [(n.text + (' +' if n.checked else '')) for n in r], [n.text for n in r if inside(n, top)]


@part('five ticked')
def five_ticked():
    """Five ticked apps, a small screen and the keyboard."""
    set_home(); seed({'FOCUS_MODE_WHITELIST': ','.join(five())}); allowed_open(True); cap('five opened'); all_, seen_ = below_field(); names = [x[:-2] for x in all_ if x.endswith(' +')]
    check(f'{TAG[0]} opened: ticked ones first', all_[:1] == ['Selected (5)'] and all_[1:2] and all_[1].endswith('+'), all_[:8])
    if not ime_top(): field('five'); 
    def typed(text, name):
        type_text(text); time.sleep(0.8); look(); a, b = below_field(); s = cap(name); return a, b, s
    a, b, s = typed('c', 'five c'); m = [x for x in a if x.lower().startswith('c')]; check(f'{TAG[0]} typed c: matches first and above the keyboard', a[:1] == ['All apps'] and len(a) > 1 and not a[1].endswith('+') and any(x.lower().startswith('c') for x in b), f'{a[:8]} seen {b} keyboard {ime_top()} [{s}]')
    for _ in range(3): d = scroller(); drag(d) if d else None; look()
    a, b = below_field(); s = cap('five c scrolled'); check(f'{TAG[0]} ticked ones below the matches', heading() == [5] or any(x.endswith('+') for x in a), f'{a} [{s}]')
    a, b, s = typed('a', 'five ca'); check(f'{TAG[0]} a new search starts at the top', a[:1] == ['All apps'] and b[1:2] and b[1].lower().startswith('ca'), f'{a[:6]} seen {b} [{s}]')
    # Untick one below the matches, then tick a match: the number below follows
    for _ in range(4):
        look(); t = [x for x in boxes() if x[1] and inside(x[2], ime_top() or 9999)]
        if t: break
        drag(scroller())
    off = t[-1][0]; sh('input tap %d %d' % t[-1][2].centre); time.sleep(1); look(); s = cap('five one less'); h = heading()
    if not h: drag(scroller(), up=False); look(); h = heading(); s = cap('five one less heading')
    check(f'{TAG[0]} one less below the matches', h == [4], f'{h}, unticked {off}, {below_field()[0]} [{s}]')
    for _ in range(4): drag(scroller(), up=False)
    look(); t = [x for x in boxes() if not x[1] and x[0].lower().startswith('ca') and inside(x[2], ime_top() or 9999)]; on = t[0][0]; sh('input tap %d %d' % t[0][2].centre); time.sleep(1); look(); s = cap('five a match ticked'); a, b = below_field(); check(f'{TAG[0]} the ticked match stays where it was', a[1:2] == [on + ' +'], f'{a[:6]} [{s}]')
    for _ in range(3): drag(scroller()); look()
    if not heading(): drag(scroller(), up=False); look()
    s = cap('five again'); check(f'{TAG[0]} five again below the matches', heading() == [5], f'{heading()} {below_field()[0]} [{s}]')
    sh('input keyevent KEYCODE_DEL; input keyevent KEYCODE_DEL'); time.sleep(0.8); look(); a, b = below_field(); s = cap('five cleared'); check(f'{TAG[0]} clearing brings the ticked ones back to the top', a[:1] == ['Selected (5)'] and a[1:2] and a[1].endswith('+'), f'{a[:8]} seen {b} [{s}]')
    a, b, s = typed('zzz', 'five nothing'); check(f'{TAG[0]} nothing found: said first', any('No other apps match' in x for x in b), f'{a[:5]} seen {b} [{s}]')
    n = pick('Clear')
    if n: sh('input tap %d %d' % n.centre); time.sleep(0.8); look(); a, b = below_field(); s = cap('five Clear'); check(f'{TAG[0]} Clear brings the ticked ones back to the top', a[:1] == ['Selected (5)'], f'{a[:6]} [{s}]')
    back() if ime_top() else None; look(); go('save'); time.sleep(1); raw = [x for x in stored('FOCUS_MODE_WHITELIST').split(',') if x]; allowed_open(); a, _ = below_field(); s = cap('five reopened'); now = {x[:-2] for x in a if x.endswith(' +')}; check(f'{TAG[0]} saved what was ticked', len(raw) == 5 and now == (set(names) - {off}) | {on} if len(names) == 5 else len(raw) == 5, f'{raw} now {sorted(now)}, opened with {names}, off {off}, on {on} [{s}]'); close_sheets(); home()


def pixels():
    raw = adb('exec-out', 'screencap', binary=True); w, h = size(); return raw[len(raw) - w * h * 4:], w, h


def ink(box):
    """Free space in dp left and right of what is drawn in this box, and whether a long line runs through it."""
    data, w, h = pixels(); l, t, r, b = box; l, r = max(l, 0), min(r, w); d = SHAPES[TAG[0].split('-')[0]][2] / 160; count = {}
    row_ = lambda y: [data[(y * w + x) * 4:(y * w + x) * 4 + 3] for x in range(l, r)]
    rows_ = [row_(y) for y in range(max(t, 0), min(b, h))]
    for x in rows_[len(rows_) // 2]: count[x] = count.get(x, 0) + 1
    back_ = max(count, key=count.get); differs = lambda p: sum(abs(i - j) for i, j in zip(p, back_)) > 60
    lines = [max(t, 0) + i for i, x in enumerate(rows_) if sum(map(differs, x)) > 0.6 * len(x)]; cols = [i for x in rows_ if sum(map(differs, x)) <= 0.6 * len(x) for i, p in enumerate(x) if differs(p)]
    return dict(left=round(min(cols) / d) if cols else None, right=round((r - l - 1 - max(cols)) / d) if cols else None, line=bool(lines))


NOTED = {}


def note(name, rtl):
    """Picture, places of all texts, and on which side the field's text stands."""
    look(); s = cap(name); e = edit(); i = ink(e.box) if e else {}; NOTED[name] = ([(n.cls, n.text, n.box) for n in nodes if n.pkg == PKG and (n.text or n.cls in ('EditText', 'Button'))], i)
    if e:
        near = i.get('right') if rtl else i.get('left'); far = i.get('left') if rtl else i.get('right')
        check(f'{TAG[0]} {name}: text starts on the {"right" if rtl else "left"}', near is not None and near < 40 and near <= far + 2, f'{e.text!r} {i} {e.box} [{s}]')
    return s


def words_side(name, rtl, *texts_):
    """Where these texts are drawn, not only where their views are."""
    for t in texts_:
        n = next((n for n in nodes if n.pkg == PKG and (n.text or n.desc).startswith(t)), None)
        if not n: check(f'{TAG[0]} {name}: {t}', None, 'not on screen'); continue
        i = ink(n.box); l, _, r, _ = n.box; d = SHAPES[TAG[0].split('-')[0]][2] / 160; a, z = round(l / d) + (i['left'] or 0), round((size()[0] - r) / d) + (i['right'] or 0)
        check(f'{TAG[0]} {name}: {t!r} starts on the {"right" if rtl else "left"}', (z < 60 and z <= a) if rtl else (a < 60 and a <= z), f'{a} dp from the left, {z} dp from the right, view {n.box}')


ALIGN = {'start': 8388611, 'center': 17, 'end': 8388613}


@part('sides')
def sides():
    rtl = L[0] in ('ar', 'he'); set_home()
    for extra, name in (({}, 'schedule'), ({'FOCUS_SCHEDULE': '', 'FOCUS_SCHEDULE_ENABLED': False}, 'schedule empty')):
        seed(shortcuts() | {'ONBOARDING_VERSION_SEEN': 3, 'HOME_GUIDANCE_SWIPE': False, 'HOME_GUIDANCE_LONG_PRESS': False} | extra); settings_to('settings_calm_section', 'focus_mode', 'focus_schedule'); note(name, rtl); words_side(name, rtl, 'Schedule', 'Add window'); close_sheets()
    seed({'FOCUS_MODE_WHITELIST': ''}); allowed_open(True); field('x') if not ime_top() else None; note('picker hint', rtl); type_text('c'); time.sleep(0.8); note('picker typed', rtl); close_sheets()
    settings_to('settings_calm_section', 'app_limits'); go('menu_add_app'); time.sleep(1); look(); note('limit hint', rtl); close_sheets()
    settings_to('settings_calm_section', 'settings_quiet_notifications'); go('quiet_continue') if not edit() and pick(T('quiet_continue')) else None; time.sleep(0.8); look(); note('quiet hint', rtl) if edit() else None; close_sheets()
    settings_to('home_screen', 'weather'); field('weather'); note('weather hint', rtl); type_text('Tartu'); time.sleep(5); note('weather typed', rtl); close_sheets(); home(); look()
    hold(pick(APPS[L[0]][0])); look(); go('menu_replace'); look(); go('create_folder'); time.sleep(0.8); note('folder', rtl); close_sheets(); home(); look()
    hold(pick(APPS[L[0]][0])); look(); go('menu_replace'); look(); go('add_website'); time.sleep(1); note('website', rtl); close_sheets(); home(); look()
    hold(pick(APPS[L[0]][0])); look(); go('app_menu_rename_home'); time.sleep(1.2); look(); cap('rename'); NOTED['rename'] = ([(n.cls, n.text, n.box) for n in nodes if n.pkg == PKG and n.text], {}); close_sheets(); home()
    hold_home(); look(); go('menu_widgets'); look(); go('add_widget'); time.sleep(2.8); s = note('widgets hint', rtl); check(f'{TAG[0]} no line under the widget search', not NOTED['widgets hint'][1].get('line') or None, f'{NOTED["widgets hint"][1]} [{s}]'); type_text('clock'); time.sleep(1.2); s = note('widgets typed', rtl); check(f'{TAG[0]} no line under the typed widget search', not NOTED['widgets typed'][1].get('line') or None, f'{NOTED["widgets typed"][1]} [{s}]'); close_sheets(); home()
    for side, value in ALIGN.items():
        seed({'APP_LABEL_ALIGNMENT': value, 'AUTO_LAUNCH_SINGLE_MATCH': False}); drawer(); look(); s = cap(f'list {side} empty'); e = edit(); a = ink(e.box); type_text('ca'); time.sleep(0.9); look(); s2 = cap(f'list {side} typed'); e = edit(); b = ink(e.box); NOTED[f'list {side}'] = ([(n.cls, n.text, n.box) for n in nodes if n.pkg == PKG and n.cls == 'EditText'], (a, b))
        at = lambda i: 'none' if i['left'] is None else 'center' if abs(i['left'] - i['right']) < 24 else 'left' if i['left'] < i['right'] else 'right'
        want = {'center': 'center', 'start': 'right' if rtl else 'left', 'end': 'left' if rtl else 'right'}[side]; check(f'{TAG[0]} app list field, {side}', at(a) == at(b) == want, f'hint {at(a)} {a}, typed {at(b)} {b}, wanted {want} [{s} {s2}]'); back(3)
    home()


@part('same places')
def same_places():
    """Everything of the sides walk in this build and in the one before."""
    sides(); new = dict(NOTED); NOTED.clear(); check('uninstall', None, adb('uninstall', PKG)); install(str(next(pathlib.Path('before').rglob('rust-launcher-play-debug.apk')))); TAG[0] += '-before'; fresh(); sh(f'appops set {PKG} GET_USAGE_STATS allow'); sides()
    for k in new:
        o = NOTED.get(k); a, b = new[k], o or ([], {})
        if k.startswith(('widgets', 'weather typed')): a, b = (a[0][:0] + [x for x in a[0] if x[0] == 'EditText'], {x: a[1].get(x) for x in ('left', 'right')}), ([x for x in b[0] if x[0] == 'EditText'], {x: b[1].get(x) for x in ('left', 'right')})
        check(f'same as before: {k}', a == b, 'same' if a == b else f'new {[x for x in a[0] if x not in b[0]][:6]} {a[1]} | before {[x for x in b[0] if x not in a[0]][:6]} {b[1]}')


EXTRA = {}
EXTRA_PARTS = ('quick_again', 'five_ticked', 'sides', 'same_places', 'rotate_pages', 'pick_pages', 'small_fields', 'quick_ticks', 'look_pages', 'turn_pages', 'bar_time', 'toasts', 'default_home', 'sums', 'widget_pages', 'fold_pages', 'field_pages', 'bar_shift')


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
