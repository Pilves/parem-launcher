from kit import *

F = None


def about():
    check('android', None, sh('getprop ro.build.version.release') + ' ' + sh('getprop ro.build.flavor') + ' density ' + sh('wm density'))
    check('screen reader on the image', None, sh('pm list packages -f | grep -iE "talkback|marvin|accessib"') or 'none')


def ready(*names, setup=True, usage=False):
    about(); helper(); install()
    if usage: sh(f'appops set {PKG} GET_USAGE_STATS allow')
    sh(f'appwidget grantbind --package {PKG} --user 0')
    services(*names)
    if setup:
        launch(); act('Not now'); act('Done'); set_home(); go_home()


# ======== TalkBack itself ========
def tb_on():
    global F
    about(); helper()
    sh('settings put secure tts_default_synth lab.a11y')
    v = re.search(r'versionName=(\S+)', sh(f'dumpsys package {TB} | grep versionName'))
    if not check('TalkBack is there', bool(v), v and v.group(1)): os._exit(0 if (OUT / 'results.json').exists() else 1)
    sh(f'pm grant {TB} android.permission.POST_NOTIFICATIONS'); install()
    services('Reader', 'TalkBack'); time.sleep(6)
    shot('talkback-first'); check('front after enabling', None, top())
    key('HOME'); time.sleep(1.5); F = Finger(); check('console', None, F.do('event mouse 5 5 0 0'))
    ev = events(); check('voice works', bool(spoken(ev)), spoken(ev)[:12] or short(ev)[-8:])
    F.right(); time.sleep(1); ev = events()
    check('swipe moves TalkBack', any('VIEW_ACCESSIBILITY_FOCUSED' in e for e in ev), short(ev)[:8])


def heard(name, do, wait=1.6):
    """Run something and write down what TalkBack said and where it landed."""
    events(); do(); time.sleep(wait); ev = events()
    at = [re.sub(r'^.*? node=', '', e) for e in ev if ' VIEW_ACCESSIBILITY_FOCUSED ' in e]
    check('heard: ' + name, None, f'said {spoken(ev)} | landed on {at[-1:] or "nothing new"}')
    (OUT / f'heard-{re.sub("[^A-Za-z0-9]+", "-", name)}.txt').write_text('\n'.join(ev))
    return ev


def tour(name, n=12):
    """Swipe right through a screen, noting each stop and what was said."""
    events(); rows, still = [], 0
    for _ in range(n):
        F.right(); time.sleep(0.8); ev = events()
        at = [re.sub(r'^.*? node=', '', e) for e in ev if ' VIEW_ACCESSIBILITY_FOCUSED ' in e]
        rows.append(f"{(at or ['(did not move)'])[-1]}  ->  {' | '.join(spoken(ev))}")
        still = 0 if at else still + 1
        if still == 2: break
    (OUT / f'tour-{name}.txt').write_text('\n'.join(rows)); check('tour ' + name, None, '\n' + '\n'.join(rows))


def press(text, hold=0, **q):
    """Put TalkBack on something and double tap."""
    act(text, 'a11yfocus', wait=0.9, **q); F.double(hold); time.sleep(0.9)


def tb_setup():
    heard('setup opens', launch, 2.5); snap('tb-setup'); tour('setup', 8)
    heard('Not now', lambda: press('Not now'), 1.5); snap('tb-setup-2'); tour('setup-2', 9)
    heard('Done', lambda: press('Done'), 1.5); set_home(); go_home()


def tb_home():
    heard('Home', lambda: key('HOME'), 1.5); snap('tb-home'); tour('home', 9)
    heard('hold on All apps', lambda: press('All apps', hold=1.2), 1.2); snap('tb-home-menu'); tour('home-menu', 5)
    heard('Back from menu', lambda: key('BACK'), 1.5)


def tb_drawer():
    heard('All apps', lambda: press('All apps'), 1.5); snap('tb-drawer'); tour('drawer', 6)
    heard('typing', lambda: type_text('cal'), 2); snap('tb-typed'); tour('results', 5)
    heard('hold on Calendar', lambda: press('Calendar', hold=1.2), 1.2); snap('tb-app-menu'); tour('app-menu', 7)
    heard('Back from app menu', lambda: key('BACK'), 1.5); go_home()


# ======== The same screens by node actions only, with a stand-in screen reader ========
def n_setup():
    ready('Speaker', setup=False); launch(); snap('setup-1'); act('Not now'); snap('setup-2')
    act('Feature guide (optional)', how='in'); snap('setup-guide'); act('Feature guide (optional)', how='in')
    act('Set up Calm'); snap('setup-calm'); act('Screen time', how='in'); snap('usage-disclosure'); key('BACK')
    act('Quiet notifications', how='in'); snap('quiet-disclosure'); key('BACK')
    act('Done'); set_home(); go_home(); snap('home-fresh')


def n_menu():
    act('All apps', 'long'); snap('home-menu'); check('menu from All apps', has('Settings')); key('BACK')
    acts = {(n['desc'] or n['text'] or n['class'])[:30]: [a for a in n['actions'] if ':' in a] for n in nodes() if any(':' in a for a in n['actions'])}
    check('named actions on Home', None, acts)
    for label, want in (('Settings', 'Appearance'), ('Open widget space', 'Add widget'), ('Add widget', 'Search widgets…'), ('All apps', 'Search apps…')):
        act('Add shortcut', 'label', label=label, wait=1.5); check('action ' + label, until(want, 6, how='in'), words()[:8]); go_home()
    act('Add shortcut', 'label', label='Notifications', wait=1.5); snap('shade'); check('action Notifications', None, sh('dumpsys window | grep mCurrentFocus')); go_home()


def n_shortcuts():
    act('Add shortcut'); snap('slot-choices'); act('App'); time.sleep(1); snap('pick-app'); act('Clock'); time.sleep(1); snap('home-one')
    act('Add shortcut'); act('App'); act('Calendar'); time.sleep(1)
    act('Clock', 'long'); snap('slot-menu'); act('Rename on home'); snap('slot-rename'); key('BACK'); key('BACK'); go_home()
    act('Clock', 'long'); act('Replace…'); snap('slot-replace'); key('BACK'); snap('slot-menu-again'); key('BACK')
    events(); act('Clock', 'long'); act('Remove from home'); check('events after remove', None, short(events())[-10:]); snap('undo')
    act('Undo', how='in'); check('undo restores', until('Clock', 4), words())
    act('Clock', 'long'); act('Remove from home'); time.sleep(6.5); snap('undo-gone')


def n_folder():
    act('Add shortcut'); act('Create folder'); snap('folder'); act('Select apps', how='in'); time.sleep(0.8); snap('folder-apps')
    events(); act('Chrome'); check('events after a tick', None, short(events())[-8:]); act('Contacts'); snap('folder-ticked'); act('Continue')
    act('', 'settext', cls='EditText', value='Work'); act('Save'); time.sleep(1); snap('home-folder'); act('Work'); snap('folder-open'); key('BACK')
    act('Add shortcut'); act('Add website…'); snap('website'); key('BACK'); key('BACK')


def n_drawer():
    act('All apps', wait=1.5); snap('drawer'); events(); act('', 'settext', cls='EditText', value='cal', wait=1.5)
    check('events after typing', None, short(events())); snap('drawer-typed')
    act('', 'settext', cls='EditText', value='12*4', wait=1); check('events after a sum', None, short(events())); snap('drawer-sum')
    act('Clear', how='in'); snap('drawer-cleared'); act('', 'fwd', cls='ListView'); snap('drawer-scrolled')
    go_home(); act('All apps', wait=1.5); act('Calendar', 'long'); snap('app-menu'); act('Calm'); snap('app-menu-calm')
    act('Time limit', how='in'); snap('limit-needs-access'); key('BACK'); go_home()
    act('All apps', wait=1.5); act('Calendar', 'long'); act('Manage app'); snap('app-menu-manage'); act('Rename'); snap('app-rename'); key('BACK'); key('BACK'); go_home()


def open_settings(group=None):
    go_home(); act('Add shortcut', 'label', label='Settings', wait=1)
    if group: act(group, how='in', wait=0.8)


def n_settings():
    ready('Speaker', usage=True)
    open_settings(); snap('settings')
    for g in ('Home screen', 'Appearance', 'Gestures', 'App list', 'Calm', 'Backup', 'About'):
        act(g, how='in'); snap('settings-' + g)
        r = ask('act', dict(cls='ScrollView', do='fwd', pkg=PKG))
        if r.get('ok'): time.sleep(0.6); snap('settings-' + g + '-end')
        key('BACK')


def n_choices():
    open_settings('Home screen'); act('Clock and date', how='in'); snap('choice'); events(); act('Date only'); check('events after a choice', None, short(events())[-6:])
    events(); act('Status bar', how='in'); check('events after a switch', None, short(events())[-6:]); snap('switched')
    act('Apps on home screen', how='in'); snap('home-apps'); key('BACK')
    open_settings('Appearance'); act('Text size', how='in'); snap('text-size'); key('BACK'); act('Theme mode', how='in'); snap('theme'); key('BACK'); act('Font', how='in'); snap('font'); key('BACK')


def n_gestures():
    open_settings('Gestures'); act('Double tap action', how='in'); snap('double-tap'); act('Choose action', how='in'); snap('actions'); act('Navigate'); snap('navigate'); key('BACK'); key('BACK'); key('BACK')
    open_settings('Gestures'); act('Gesture letters', how='in'); act('Gesture letters', how='in'); snap('letters')


def n_focus():
    open_settings('Calm'); act('Focus mode', how='in'); snap('focus'); act('Start…'); snap('focus-start')
    check('picker actions', None, [(n['class'], n['text'], n['desc'], n['flags'], n['actions']) for n in nodes() if 'Picker' in n['class'] or 'Text' in n['class']][:8]); key('BACK')
    act('Schedule', how='in'); snap('focus-schedule'); act('Add window'); snap('focus-days'); act('OK', pkg=''); time.sleep(0.8); snap('focus-time')
    act('OK', pkg='', wait=1.2); snap('focus-time-2'); act('OK', pkg='', wait=1.2); snap('focus-schedule-2'); act('Every day', how='in'); snap('focus-window'); go_home()


def n_limits():
    open_settings('Calm'); act('App limits', how='in'); snap('limits'); act('Add app…'); time.sleep(0.6); snap('limits-add'); act('Calendar'); time.sleep(0.6); snap('limit-app')
    act('Pause only'); time.sleep(0.6); snap('limits-set'); act('Calendar', how='in'); snap('limit-rule'); go_home()


def n_pause():
    act('All apps', wait=1.5); events(); act('Calendar', wait=0.6); snap('pause'); time.sleep(5.5); snap('pause-ready'); check('events in the pause', None, short(events())[-14:])
    act('Go back'); go_home()


def n_graph():
    open_settings('Calm'); act('This week'); time.sleep(2.5); snap('graph'); events()
    act('today,', how='in'); check('events after a day', None, short(events())); snap('graph-day'); go_home()


def n_widgets():
    act('Add shortcut', 'label', label='Open widget space', wait=1); snap('widgets-empty'); act('Add widget'); time.sleep(3); snap('widget-picker')
    act('', 'settext', cls='EditText', value='clock', wait=1.5); snap('widget-search'); act('Digital clock', how='in'); time.sleep(2.5); snap('widget-added')
    act('Widget 1 options'); snap('widget-options'); act('Widget height', how='in'); snap('widget-height'); key('BACK'); key('BACK')
    act('Widget 1 options', wait=1); act('Move to Home'); time.sleep(1); snap('widget-moved'); go_home(); snap('home-widget'); act('Widget 1 options'); snap('widget-options-home'); key('BACK')


# ======== Keyboard only ========
def press_key(name, n=1, long=False):
    for _ in range(n): sh('input keyevent ' + ('--longpress ' if long else '') + 'KEYCODE_' + name)
    time.sleep(0.45)


def trail(name, code='TAB', n=8):
    rows = []
    for _ in range(n): press_key(code); rows.append(say(focused()))
    check(f'{name}: {code}', None, '\n' + '\n'.join(rows)); return rows


def reach(text, code='TAB', limit=24):
    """Press a key until the focused control shows this text."""
    seen = []
    for i in range(limit + 1):
        f = focused(); seen.append(say(f))
        if f and text.lower() in (f['desc'] + '\n' + f['text']).lower(): return i
        press_key(code)
    raise AssertionError(f'{text!r} not reached with {code}: {seen}')


def after(name, code, **k):
    press_key(code, **k); time.sleep(0.6); check(name, None, f'focus on {say(focused())}; screen: {words()[:7]}')


def k_setup():
    ready('Reader', setup=False); launch(); trail('setup', n=5); snap('k-setup'); reach('Not now'); after('setup: Enter on Not now', 'ENTER')
    trail('setup 2', n=5); reach('Done'); snap('k-setup-2'); after('Enter on Done', 'ENTER'); set_home(); go_home(); check('focus on a fresh Home', None, say(focused()))


def k_home():
    trail('home', n=8); reach('Add shortcut'); snap('k-home-focus'); after('Enter on Add shortcut', 'ENTER'); trail('slot choices', 'DOWN', 4); snap('k-choices'); after('Escape', 'ESCAPE')
    reach('Add shortcut'); press_key('ENTER'); reach('App', 'DOWN'); after('Enter on App', 'ENTER'); time.sleep(1); type_text('clock'); after('Down from the picker search', 'DOWN'); snap('k-picker'); after('Enter in the picker', 'ENTER'); time.sleep(0.8)
    check('Clock on Home', has('Clock'), words()); reach('Clock'); after('long Enter on Clock', 'ENTER', long=True); snap('k-slot-menu'); reach('Remove from home', 'DOWN', 8); after('Enter on Remove', 'ENTER'); snap('k-undo'); reach('Undo', limit=8); after('Enter on Undo', 'ENTER')
    check('undone', has('Clock'), words())


def k_drawer():
    go_home(); after('letter C on Home', 'C'); snap('k-letter'); after('Down into the list', 'DOWN'); snap('k-list'); trail('list', 'DOWN', 3); after('Up to the field', 'DPAD_UP', n=5)
    after('Down', 'DOWN'); after('long Enter on an app', 'ENTER', long=True); snap('k-app-menu'); trail('app menu', 'DOWN', 6); after('Escape from app menu', 'ESCAPE'); after('Escape from drawer', 'ESCAPE'); after('Menu key', 'MENU')


def k_settings():
    go_home(); home_menu(); trail('home menu', 'DOWN', 4); snap('k-home-menu'); reach('Settings', 'DPAD_UP', 5); after('Enter on Settings', 'ENTER'); trail('settings', 'DOWN', 8); snap('k-settings'); reach('Home screen', 'DPAD_UP', 9); after('Enter on Home screen', 'ENTER')
    trail('home screen page', 'DOWN', 11); snap('k-settings-home'); reach('Status bar', 'DPAD_UP', 12); after('Enter on Status bar', 'ENTER'); reach('Clock and date', 'DPAD_UP', 12); after('Enter on Clock and date', 'ENTER'); snap('k-choice'); trail('choice', 'DOWN', 3); after('Escape from choice', 'ESCAPE'); after('Escape from page', 'ESCAPE'); after('Escape from settings', 'ESCAPE')


def k_forms():
    go_home(); home_menu(); reach('Settings', 'DOWN', 6); press_key('ENTER'); reach('Appearance', 'DOWN', 9); press_key('ENTER'); reach('Text size', 'DOWN', 12); after('Enter on Text size', 'ENTER'); snap('k-steps')
    trail('steps', 'TAB', 4); before = words(); press_key('DPAD_UP'); snap('k-steps-up'); check('Up changes the value', None, f'{before} -> {words()}'); reach('Save', limit=6); after('Enter on Save', 'ENTER')
    after('Escape', 'ESCAPE'); reach('Calm', 'DOWN', 9); press_key('ENTER'); reach('This week', 'DOWN', 12); press_key('ENTER'); time.sleep(2.5); trail('graph', 'TAB', 8); snap('k-graph'); after('Enter on a day', 'ENTER'); snap('k-graph-day'); press_key('ESCAPE')
    reach('Focus mode', 'DPAD_UP', 12); press_key('ENTER'); trail('focus sheet', 'DOWN', 4); reach('Allowed apps', 'DPAD_UP', 5); press_key('ENTER'); time.sleep(0.8); trail('checklist', 'TAB', 6); snap('k-checklist'); trail('checklist', 'DOWN', 5); snap('k-checklist-2'); after('Space', 'SPACE'); after('Enter', 'ENTER'); snap('k-checklist-3'); press_key('ESCAPE')


main({
    'tb1': [tb_on, tb_setup, tb_home, tb_drawer],
    'nodesA': [n_setup, n_menu, n_shortcuts, n_folder, n_drawer],
    'nodesB': [n_settings, n_choices, n_gestures, n_focus, n_limits, n_pause, n_graph, n_widgets],
    'keys': [k_setup, k_home, k_drawer, k_settings, k_forms],
})
