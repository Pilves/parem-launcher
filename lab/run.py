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
    pkg = TB
    if 'versionName' not in sh(f'dumpsys package {TB}'):
        pkg = 'com.android.talkback'; r = adb('install', '-g', 'apk/talkback.apk', timeout=240); check('install the open source TalkBack', 'Success' in r, r[-300:])
        STATE['tb'] = f'{pkg}/{TB}.TalkBackService'
    v = re.search(r'versionName=(\S+)', sh(f'dumpsys package {pkg}'))
    check('TalkBack version', bool(v), f"{pkg} {v and v.group(1)}")
    sh(f'pm grant {pkg} android.permission.POST_NOTIFICATIONS'); install(); sh(f'appops set {PKG} GET_USAGE_STATS allow'); sh(f'appwidget grantbind --package {PKG} --user 0')
    services('Reader', 'TalkBack'); time.sleep(7)
    shot('talkback-first'); check('front after enabling', None, top())
    key('HOME'); time.sleep(1.5); F = Finger()
    launch(); time.sleep(2); ev = events(); check('voice works', bool(spoken(ev)), spoken(ev)[:12] or short(ev)[-8:])
    F.right(); time.sleep(1); ev = events()
    if not check('swipe moves TalkBack', any('VIEW_ACCESSIBILITY_FOCUSED' in e for e in ev), short(ev)[:8]): shot('swipe-failed')


def tb_home_ready():
    tb_on(); act('Not now'); act('Done'); set_home(); go_home(); time.sleep(1)


def landed(ev): return ([re.sub(r'^.*? node=', '', e) for e in ev if ' VIEW_ACCESSIBILITY_FOCUSED ' in e] or [None])[-1]


def heard(name, do, wait=1.6):
    """Run something and write down what TalkBack said and where it landed."""
    events(); do(); time.sleep(wait); ev = events()
    check('heard: ' + name, None, f"said {spoken(ev)} | landed on {landed(ev) or 'nothing new'}")
    with (OUT / 'heard.txt').open('a') as f: f.write(f'=== {name}\n' + '\n'.join(ev) + '\n')
    return ev


def tour(name, n=12, until_=None):
    """Swipe right through a screen, noting each stop and what was said. Stops after one round."""
    events(); rows, first = [], None
    for _ in range(n):
        F.right(); time.sleep(0.75); ev = events(); at = landed(ev)
        rows.append(f"{at or '(did not move)'}  ->  {' | '.join(spoken(ev))}")
        if until_ and at and until_ in at: break
        if at and at == first: break
        first = first or at
    (OUT / f'tour-{name}.txt').write_text('\n'.join(rows)); check('tour ' + name, None, '\n' + '\n'.join(rows)); return rows


def press(text, hold=0, **q):
    """Put TalkBack on something and double tap."""
    act(text, 'a11yfocus', wait=0.9, **q); F.double(hold); time.sleep(0.5)


def hear(name, text, hold=0, wait=1.6, **q):
    act(text, 'a11yfocus', wait=0.9, **q); return heard(name, lambda: F.double(hold), wait)


def swipe_to(text, n=16):
    """Reach something the way a person does, so TalkBack remembers the place."""
    seen = []
    for i in range(n):
        f = focused('a11yfocused')
        if f and 'ListView' not in f['class'] and (text.lower() in f['all'].lower() if text != 'App' else 'App' in (f['desc'], f['text']) and 'Button' in f['class']): return i
        F.right(); time.sleep(0.55); seen.append(say(focused('a11yfocused')))
    raise AssertionError(f'{text!r} not reached by swiping: {seen}')


def go_on(name, text, hold=0, wait=1.8, limit=16):
    n = swipe_to(text, limit); ev = heard(name, lambda: F.double(hold), wait); f = say(focused('a11yfocused'))
    check(f'{name}: TalkBack is on', None, f'{f} (after {n} swipes)'); return ev


def tb_setup():
    tour('setup', 6); go_on('Not now', 'Not now'); snap('tb-setup-2'); tour('setup-2', 6)
    go_on('Set up Calm', 'Set up Calm'); snap('tb-setup-calm'); tour('setup-calm', 6); go_on('Screen time access', 'Screen time'); tour('usage access', 6); heard('Back', lambda: key('BACK')); check('focus after Back', None, say(focused('a11yfocused')))
    go_on('Done', 'Done'); set_home(); go_home()


def tb_home():
    heard('Home', lambda: key('HOME'), 1.5); snap('tb-home'); tour('home', 7)
    go_on('hold on All apps', 'All apps', hold=1.2); snap('tb-home-menu'); tour('home-menu', 5); heard('Back from menu', lambda: key('BACK'))
    check('focus after the menu', None, say(focused('a11yfocused'))); go_on('hold on the clock', ':', hold=1.2); snap('tb-clock-menu'); heard('Back from clock menu', lambda: key('BACK'))


def tb_drawer():
    go_home(); go_on('All apps', 'All apps', wait=2); snap('tb-drawer'); go_on('hold on Calendar', 'Calendar', hold=1.2); snap('tb-app-menu'); tour('app-menu', 6)
    go_on('Calm submenu', 'Calm'); tour('app-calm', 5); heard('Back to app menu', lambda: key('BACK')); check('focus in the app menu', None, say(focused('a11yfocused'))); heard('Back to drawer', lambda: key('BACK')); check('focus in the drawer', None, say(focused('a11yfocused'))); go_home()


def tb_typing():
    """Type through an on-screen keyboard, one letter at a time."""
    check('keyboard', None, sh('ime enable lab.a11y/.Keys; ime set lab.a11y/.Keys')); go_home(); go_on('All apps', 'All apps', wait=2.5)
    for q in ('cal', 'zzqx', '12*4', 'c', '5 km to mi'):
        ok = ask('commit', dict(text=''))['ok']; time.sleep(1.2); events(); out = []
        for ch in q:
            ask('commit', dict(text=ch)); time.sleep(0.75); out.append(f"{ch!r}: {spoken(events())}")
        time.sleep(1.5); out.append(f'after: {spoken(events())}'); check('typed ' + q, None, f"{ok} {'; '.join(out)} | screen: {words()[2:7]} | on {say(focused('a11yfocused'))}"); snap('typed ' + q)
    go_home(); go_on('Add shortcut', 'Add shortcut'); go_on('App', 'App', wait=2.5); act('', 'click', cls='EditText', wait=1); events(); out = []
    for ch in 'clo': ask('commit', dict(text=ch)); time.sleep(0.75); out.append(f"{ch!r}: {spoken(events())}")
    time.sleep(1.5); check('typed in the picker', None, f"{out} after: {spoken(events())}"); go_home()


def tb_shortcuts():
    go_on('Add shortcut', 'Add shortcut'); go_on('App', 'App', wait=2.2); snap('tb-picker'); heard('typed clo in the picker', lambda: act('', 'settext', cls='EditText', value='clo'), 2); go_on('Clock', 'Clock', wait=2.2); snap('tb-one')
    go_on('Add another', 'Add shortcut'); go_on('App again', 'App', wait=2.2); go_on('Calendar', 'Calendar', wait=2.2)


def tb_undo():
    go_home(); go_on('hold on Clock', 'Clock', hold=1.2); tour('slot menu', 6); go_on('Remove from home', 'Remove from home', wait=0.9); t = time.time(); snap('tb-undo'); rows = tour('to Undo', 8, 'Undo'); check('Undo reached', any('Undo' in r for r in rows), f'{len(rows)} swipes, {time.time() - t:.1f} s')
    heard('Undo', lambda: F.double()); check('Clock is back', has('Clock'), words()); check('focus after Undo', None, say(focused('a11yfocused')))
    go_on('hold on Clock again', 'Clock', hold=1.2); swipe_to('Remove from home'); F.double(); time.sleep(1.2); F.right(); time.sleep(0.6); F.right(); time.sleep(0.6); check('focus before the strip goes', None, say(focused('a11yfocused'))); heard('the strip goes away', lambda: None, 7); snap('tb-undo-gone'); check('focus after the strip', None, say(focused('a11yfocused')))


def tb_settings():
    go_home(); heard('Settings action', lambda: act('Add shortcut', 'label', label='Settings'), 1.5); go_on('Home screen', 'Home screen'); go_on('Status bar switch', 'Status bar'); go_on('Status bar switch again', 'Status bar')
    go_on('Clock and date', 'Clock and date'); go_on('Date only', 'Date only'); go_on('Apps on home screen', 'Apps on home screen'); go_on('step up', '5'); go_on('Save', 'Save'); heard('Back to settings', lambda: key('BACK')); check('focus after Back', None, say(focused('a11yfocused')))
    go_on('Gestures', 'Gestures'); go_on('Gesture letters', 'Gesture letters'); go_on('Gesture letters again', 'Gesture letters'); snap('tb-letters'); tour('letters', 5); heard('Back', lambda: key('BACK')); check('focus after the letters', None, say(focused('a11yfocused')))


def calm(): go_home(); act('Add shortcut', 'label', label='Settings', wait=1); go_on('Calm', 'Calm')


def tb_focus():
    calm(); go_on('Focus mode', 'Focus mode'); tour('focus', 5); go_on('Start', 'Start'); tour('start', 5); heard('Back', lambda: key('BACK')); check('focus after Back from Start', None, say(focused('a11yfocused')))
    go_on('Allowed apps', 'Allowed apps', wait=2.2); go_on('tick Calendar', 'Calendar', limit=34); go_on('tick Camera', 'Camera', limit=34); act('Save', 'a11yfocus'); heard('Save', lambda: F.double(), 2); snap('tb-allowed')
    go_on('Schedule', 'Schedule'); snap('tb-schedule'); tour('schedule', 5); go_on('schedule toggle', 'Off'); go_on('Add window', 'Add window'); tour('days', 4); go_on('untick Mon', 'Mon'); go_on('OK days', 'OK', wait=2); snap('tb-time'); tour('time', 8); act('OK', wait=1.5, pkg=''); act('OK', wait=1.5, pkg=''); tour('schedule filled', 7)


def tb_limits():
    calm(); go_on('App limits', 'App limits'); go_on('Add app', 'Add app', wait=2.2); go_on('Calendar', 'Calendar', wait=2); tour('limit', 5); go_on('Pause only', 'Pause only', wait=2); tour('limits', 4); heard('Back', lambda: key('BACK')); check('focus after limits', None, say(focused('a11yfocused')))


def tb_pause():
    go_home(); act('All apps', wait=1.5); go_on('open a paused app', 'Calendar', wait=9); snap('tb-pause'); tour('pause', 5); go_on('Go back', 'Go back')


def tb_graph():
    calm(); go_on('This week', 'This week', wait=3.5); snap('tb-graph'); tour('graph', 18); go_on('pick today', 'today,'); tour('graph day', 6)


def tb_widgets():
    go_home(); heard('widget space', lambda: act('Add shortcut', 'label', label='Open widget space'), 1.6); go_on('Add widget', 'Add widget', wait=3.5); go_on('Calendar schedule', 'Calendar schedule', wait=4); snap('tb-widget'); tour('widget added', 9)
    go_on('Widget options', 'Widget 1 options'); tour('widget options', 6); go_on('Edit widget', 'Edit widget'); snap('tb-edit-widget'); tour('edit widget', 8); go_on('Widget height', 'Widget height'); tour('widget height', 5); heard('Back', lambda: key('BACK')); check('focus after Back', None, say(focused('a11yfocused')))
    heard('Back again', lambda: key('BACK')); go_on('Move to Home', 'Move to Home', wait=2.5); snap('tb-widget-moved'); go_home(); time.sleep(1); tour('home with a widget', 12); go_on('options on Home', 'Widget 1 options'); go_on('Remove widget', 'Remove widget', wait=2.5); check('widget gone', not has('Widget 1 options'), words()[:8])


def tb_ticks():
    """Tick and untick in a list of apps and hear what happens."""
    go_home(); go_on('Add shortcut', 'Add shortcut'); go_on('Create folder', 'Create folder'); go_on('Select apps', 'Select apps', wait=2.2)
    for name in ('Camera', 'Clock'): go_on('tick ' + name, name, limit=34, wait=2.5); snap('ticked ' + name); check('list', None, words()[:8])
    ev = heard('listen on', lambda: None, 3); heard('next', lambda: F.right())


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


def n_swipes():
    names = lambda: sorted({a.split(':', 1)[1] for n in nodes() for a in n['actions'] if ':' in a})
    open_settings('Gestures'); act('Swipe left action', how='in'); act('Open app'); time.sleep(0.8); act('Calendar', wait=1); go_home(); check('swipe left opens Calendar: action offered', 'Open Calendar' in names(), names())
    open_settings('Gestures'); act('Swipe left action', how='in'); act('Choose action', how='in'); act('Device'); act('Flashlight'); go_home(); check('swipe left is Flashlight: action offered', None, names())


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
    act('All apps', wait=1.5); act('Calendar', 'long'); act('Rename'); snap('app-rename'); key('BACK'); key('BACK'); go_home()
    act('All apps', wait=1.5); act('Calendar', 'long'); act('Manage app'); snap('app-menu-manage'); go_home()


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


def lambda_ready(): ready('Speaker', usage=True)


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
    act('', 'settext', cls='EditText', value='clock', wait=1.5); snap('widget-search'); act('', 'settext', cls='EditText', value='', wait=1.5); act('Calendar schedule', how='in'); time.sleep(3); snap('widget-added')
    act('Widget 1 options'); snap('widget-options'); act('Edit widget'); snap('widget-edit'); act('Widget height', how='in'); snap('widget-height'); go_home(); act('Add shortcut', 'label', label='Open widget space', wait=1)
    act('Widget 1 options', wait=1); act('Move to Home'); time.sleep(1); snap('widget-moved'); go_home(); snap('home-widget'); act('Widget 1 options'); snap('widget-options-home'); key('BACK')


# ======== Keyboard only ========
def trail(name, code='TAB', n=8):
    rows = []
    for _ in range(n): step(code); rows.append(say(focused()))
    check(f'{name}: {code}', None, '\n' + '\n'.join(rows)); return rows


def reach(text, code='TAB', limit=24):
    """Press a key until the focused control shows this text."""
    seen = []
    for i in range(limit + 1):
        f = focused(); seen.append(say(f))
        if f and text.lower() in (f['desc'] + '\n' + f['text']).lower(): return i
        step(code)
    raise AssertionError(f'{text!r} not reached with {code}: {seen}')


def after(name, code, **k):
    step(code, **k); time.sleep(0.6); check(name, None, f'focus on {say(focused())}; screen: {words()[:7]}')


def esc(name, still):
    """Escape should close this. Notes how many presses it takes, then falls back to Back."""
    for i in range(3):
        step('ESCAPE'); time.sleep(0.5)
        if not has(still): check(f'Escape closes {name}', i == 0, f'press {i + 1}; focus on {say(focused())}'); return
    check(f'Escape closes {name}', False, f'still open after 3; focus on {say(focused())}'); key('BACK'); time.sleep(0.4); check(f'Back closes {name}', not has(still), f'focus on {say(focused())}')


def k_setup():
    ready('Reader', setup=False, usage=True); launch(); trail('setup', n=5); reach('Not now'); after('setup: Enter on Not now', 'ENTER')
    reach('Feature guide'); after('Enter on the guide', 'ENTER'); snap('k-guide'); trail('guide', 'DPAD_DOWN', 5); snap('k-guide-down'); reach('Done', 'DPAD_UP', 30); after('Enter on Done', 'ENTER'); set_home(); go_home(); check('focus on a fresh Home', None, say(focused()))


def k_home():
    trail('home', n=5); reach('Add shortcut'); snap('k-home-focus'); after('Enter on Add shortcut', 'ENTER'); trail('slot choices', 'DPAD_DOWN', 4); snap('k-choices'); esc('the slot sheet', 'Create folder'); check('focus after the sheet', None, say(focused()))
    reach('Add shortcut'); step('ENTER'); reach('App', 'DPAD_DOWN'); after('Enter on App', 'ENTER'); time.sleep(1); type_text('clock'); after('Down from the picker search', 'DPAD_DOWN'); snap('k-picker'); after('Enter in the picker', 'ENTER'); time.sleep(0.8)
    check('Clock on Home', has('Clock'), words()); reach('Clock'); after('long Enter on Clock', 'ENTER', long=True); snap('k-slot-menu'); reach('Remove from home', 'DPAD_DOWN', 8); after('Enter on Remove', 'ENTER'); snap('k-undo'); reach('Undo', limit=8); after('Enter on Undo', 'ENTER'); check('undone', has('Clock'), words())


def k_drawer():
    go_home(); after('letter C on Home', 'C'); snap('k-letter'); after('Down into the list', 'DPAD_DOWN'); snap('k-list'); trail('list', 'DPAD_DOWN', 4); snap('k-list-3'); after('Up to the field', 'DPAD_UP', n=6)
    after('Down twice', 'DPAD_DOWN', n=2); after('long Enter on an app', 'ENTER', long=True); snap('k-app-menu'); trail('app menu', 'DPAD_DOWN', 6); reach('Calm', 'DPAD_UP', 6); after('Enter on Calm', 'ENTER'); esc('the Calm submenu', 'Mindful pause'); esc('the app menu', 'Manage app'); check('focus back in the drawer', None, say(focused()))
    esc('the drawer', 'Search apps…'); go_home(); after('Menu key', 'MENU'); go_home(); step('C'); type_text('hrome'); time.sleep(0.8); check('one match', None, top()); go_home()


def k_search_settings():
    go_home(); step('T'); type_text('heme mode'); time.sleep(0.6); snap('k-search-theme'); check('hint', None, words()[:6]); after('Enter on Settings › Theme mode', 'ENTER'); time.sleep(0.8); snap('k-theme'); trail('where', 'DPAD_DOWN', 3)
    esc('the theme sheet', 'Automatic'); step('ESCAPE'); time.sleep(0.6); check('after Escape from the settings page', None, words()[:6]); go_home()


def k_settings():
    go_home(); home_menu(); trail('home menu', 'DPAD_DOWN', 4); snap('k-home-menu'); reach('Settings', 'DPAD_DOWN', 5); after('Enter on Settings', 'ENTER'); trail('settings', 'DPAD_DOWN', 8); snap('k-settings'); reach('Home screen', 'DPAD_UP', 9); after('Enter on Home screen', 'ENTER')
    trail('home screen page', 'DPAD_DOWN', 9); snap('k-settings-home'); reach('Status bar', 'DPAD_UP', 12); after('Enter on Status bar', 'ENTER'); reach('Clock and date', 'DPAD_UP', 12); after('Enter on Clock and date', 'ENTER'); snap('k-choice'); trail('choice', 'DPAD_DOWN', 4); esc('the choice sheet', 'Date only'); check('focus after the choice sheet', None, say(focused())); esc('the Home screen page', 'Widget placement'); check('focus after the page', None, say(focused())); go_home()


def to_settings(group):
    go_home(); home_menu(); reach('Settings', 'DPAD_DOWN', 6); step('ENTER'); time.sleep(0.6); reach(group, 'DPAD_DOWN', 9); step('ENTER'); time.sleep(0.6)


def k_steps():
    to_settings('Appearance'); reach('Text size', 'DPAD_DOWN', 12); after('Enter on Text size', 'ENTER'); snap('k-steps'); trail('steps', 'TAB', 4); before = words()
    step('DPAD_UP'); a = words(); step('DPAD_UP'); snap('k-steps-up'); check('arrows change the value', words() != before, f'{before} -> {a} -> {words()}'); trail('steps', 'DPAD_DOWN', 3); go_home()


def k_calm():
    to_settings('Calm'); reach('This week', 'DPAD_DOWN', 12); step('ENTER'); time.sleep(2.5); trail('graph', 'TAB', 9); snap('k-graph'); after('Enter on a day', 'ENTER'); snap('k-graph-day'); esc('the graph', 'This week vs last week'); reach('Focus mode', 'DPAD_UP', 12); step('ENTER'); trail('focus sheet', 'DPAD_DOWN', 4)
    reach('Allowed apps', 'DPAD_UP', 5); step('ENTER'); time.sleep(1); trail('checklist', 'TAB', 6); snap('k-checklist'); trail('checklist', 'DPAD_DOWN', 4); snap('k-checklist-2'); before = [w for w in words() if 'elected' in w]; after('Enter ticks', 'ENTER'); snap('k-checklist-3'); check('ticked', None, f"{before} -> {[w for w in words() if 'elected' in w]}"); check('TAB presses from the list to Save', None, reach('Save', 'TAB', 40)); go_home()


def k_other():
    """How Android's own Settings treats the same keys."""
    sh('am start -W -a android.settings.SETTINGS'); time.sleep(2); trail_top = top(); step('DPAD_DOWN', 3); step('ENTER'); time.sleep(1.5); a = top(); step('ESCAPE'); time.sleep(0.8); b = top(); step('ESCAPE'); time.sleep(0.8)
    check('Escape in Android Settings', None, f'{trail_top} > {a} > Escape {b} > Escape {top()}')


# ======== Parem's lock service ========
def awake(): return 'Awake' in sh('dumpsys power | grep mWakefulness=')
def wake(): sh('input keyevent KEYCODE_WAKEUP'); time.sleep(0.8); sh('wm dismiss-keyguard'); time.sleep(1.2)
def twice(): w, h = size(); p = f'{int(w * 0.8)} {int(h * 0.5)}'; inj(f't {p} w 90 t {p}'); time.sleep(2)


def lock_try(name, want=True):
    go_home(); time.sleep(0.8); twice(); locked = not awake(); shot('lock ' + name); check('locks: ' + name, locked == want, sh('dumpsys power | grep mWakefulness=') + ' | ' + str([] if locked else texts(pkg=PKG)[:6]))
    if locked: wake()


def l_consent():
    about(); finish_setup(); time.sleep(1); twice(); shot('consent', dump=True); t = texts(pkg=PKG); check('double tap asks first', 'Agree and open settings' in t, t)
    tap('Not now', scroll=False); check('after Not now', None, re.findall(r'name="DOUBLE_TAP_ACTION"[^/]*', prefs().get('com.parem.launcher.xml', ''))); go_home(); twice(); shot('after-decline'); check('second double tap does nothing', None, texts(pkg=PKG)[:6])


def l_choose():
    home_menu(); tap('Settings'); tap('Gestures'); tap('Double tap action'); tap('Choose action'); tap('Device'); tap('Lock screen'); time.sleep(0.5); shot('consent-setting', dump=True); check('consent from Settings', None, texts(pkg=PKG)[-6:])
    tap('Agree and open settings'); time.sleep(2.5); shot('android-list', dump=True); check('Android settings', None, top() + ' ' + str(texts()[:25]))


def l_android():
    """Turn the service on the way a person does."""
    n = next((x for x in tree() if 'Parem' in x.text), None)
    if not n: swipe(0.5, 0.8, 0.5, 0.3); n = next((x for x in tree() if 'Parem' in x.text), None)
    tap(n); time.sleep(1.5); shot('android-service', dump=True); check('service page', None, texts()[:20])
    n = next((x for x in tree() if x.cls == 'Switch'), None); tap(n); time.sleep(1.5); shot('android-allow', dump=True); check('Android asks', None, texts()[:20])
    n = find('Allow', exact=True) or find('ALLOW'); tap(n); time.sleep(1.5); shot('android-on', dump=True)
    check('service on', 'MyAccessibilityService' in sh('settings get secure enabled_accessibility_services'), sh('settings get secure enabled_accessibility_services'))
    for _ in range(4):
        key('BACK'); time.sleep(0.5)
        if PKG in top(): break
    shot('back-in-parem'); check('Back leads to Parem', PKG in top(), top() + ' ' + str(texts(pkg=PKG)[:12]))


def l_works():
    lock_try('after enabling'); lock_try('a second time')
    r = adb('install', '-r', '-t', APK, timeout=180); time.sleep(3); check('update', 'Success' in r, r[-80:]); lock_try('after an app update')
    sh(f'am force-stop {PKG}'); time.sleep(1); check('services after force stop', None, sh('settings get secure enabled_accessibility_services')); lock_try('after a force stop', None)


def l_off():
    sh("settings put secure enabled_accessibility_services ''; settings put secure accessibility_enabled 0"); time.sleep(1); go_home(); twice(); shot('service-off', dump=True); check('service off: first', None, texts(pkg=PKG)); key('BACK'); go_home(); twice(); shot('service-off-2'); check('service off: second', None, texts(pkg=PKG)[:6])
    home_menu(); tap('Settings'); shot('settings-off'); tap('Gestures'); shot('gestures-off', dump=True); check('Gestures page', None, [t.replace('\n', ' / ') for t in texts(pkg=PKG)])


def l_admin():
    tap('Lock without accessibility (PIN after every lock)'); time.sleep(1.5); shot('admin', dump=True); check('device admin page', None, texts()[:14])
    n = next((x for x in tree() if 'ctivate this' in x.text), None); tap(n); time.sleep(1.2); shot('admin-on'); check('admin row', None, [t for t in texts(pkg=PKG) if 'admin' in t or 'PIN' in t]); lock_try('with device admin')
    home_menu(); tap('Settings'); tap('Gestures'); tap('Lock uses device admin (PIN after each lock): turn off'); time.sleep(1); shot('admin-off'); check('admin removed', PKG not in sh('dumpsys device_policy | grep -A3 "Enabled Device Admins"'), sh('dumpsys device_policy | grep -A3 "Enabled Device Admins"'))


# ======== Colours of sheets in every look, and no animations ========
def seen(name, wait=0.5): time.sleep(wait); snap(f"{STATE.get('look', '')}-{name}")


def show_all():
    """Open every kind of sheet and keep a picture and the nodes."""
    go_home(); seen('home'); home_menu(); seen('home-menu'); act('Settings'); seen('settings'); act('Home screen', how='in'); seen('settings-home'); act('Clock and date'); seen('choice'); key('BACK'); act('Apps on home screen'); seen('steps'); key('BACK'); key('BACK')
    act('Appearance', how='in'); act('Font'); seen('font'); key('BACK'); key('BACK'); act('Gestures', how='in'); act('Double tap action'); act('Choose action', how='in'); act('Device'); act('Lock screen'); seen('consent'); key('BACK'); go_home()
    home_menu(); act('Settings'); act('Calm', how='in'); seen('settings-calm'); act('This week'); seen('graph', 2.5); key('BACK'); act('Focus mode'); act('Allowed apps', how='in'); seen('checklist', 1); act('Clock'); act('Calendar'); seen('checklist-ticked'); key('BACK'); act('Schedule', how='in'); act('Add window'); seen('days'); act('OK'); seen('time', 1); go_home()
    act('Clock', 'long'); seen('slot-menu'); act('Rename on home'); seen('rename', 1); key('BACK'); key('BACK'); go_home(); swipe(0.5, 0.8, 0.5, 0.3); seen('drawer', 1); act('', 'settext', cls='EditText', value='c'); seen('typed'); act('Calendar', 'long'); act('Calm'); seen('app-menu-calm'); go_home()
    act('Clock', 'long'); act('Remove from home'); seen('undo'); act('Undo', how='in'); go_home()


def v_start():
    ready('Reader', usage=True); act('Add shortcut'); act('App'); act('Clock', wait=1); STATE['look'] = 'dark'; show_all()


def theme(name): go_home(); home_menu(); act('Settings'); act('Appearance', how='in'); act('Theme mode'); act(name, wait=1); go_home(); time.sleep(0.8)


def v_light(): theme('Light'); STATE['look'] = 'light'; show_all()


def v_ink():
    ready('Reader', usage=True); act('Add shortcut'); act('App'); act('Clock', wait=1); theme('Light'); set_static('Landroid/os/Build;', 'BRAND', 'onyx')
    sh('cmd uimode night yes'); time.sleep(1.5); STATE['look'] = 'ink'; show_all()


def v_ink_dark(): theme('Dark'); STATE['look'] = 'inkdark'; show_all()


def v_still():
    for k in ('window_animation_scale', 'transition_animation_scale', 'animator_duration_scale'): sh(f'settings put global {k} 0')
    theme('Dark'); STATE['look'] = 'still'; show_all()
    go_home(); home_menu(); w, h = size(); swipe(0.5, 0.8, 0.5, 0.97, 250); seen('dragged'); check('a drag closes the sheet', not has('Focus for 25 min'), words()[:6]); act('Add shortcut', 'label', label='Open widget space', wait=1); seen('widgets'); swipe(0.8, 0.4, 0.2, 0.4, 200); seen('swiped back'); check('a swipe leaves Widget space', has('Clock'), words()[:6])


# ======== Retest: ticks, shortcuts, setup and swipe actions ========
def at(): return focused('a11yfocused')


def where(name, want, seconds=0):
    """TalkBack should rest on this."""
    time.sleep(seconds); f = at(); ok = bool(f) and want.lower() in (f['desc'] + ' ' + f['text'] + ' ' + f.get('all', '')).lower() and 'ListView' not in f['class']
    check(name, ok, f'TalkBack is on {say(f)}, wanted {want}'); shot(name); return ok


def tick(name, on, count, limit=40, left=False):
    seen_ = []
    for i in range(limit):
        f = at()
        if f and 'ListView' not in f['class'] and (f['desc'] or f['text']) == name: break
        (F.left if left else F.right)(); time.sleep(0.55); seen_.append(say(at()))
    else: raise AssertionError(f'{name!r} not reached: {seen_[-12:]}')
    rows_ = lambda: [n['desc'] or n['text'] for n in nodes() if 'CheckBox' in n['class']]
    before = rows_(); ev = heard(f'tick {name}', lambda: F.double(), 2.2); s = ' | '.join(spoken(ev))
    check(f'{name}: name, state and count are said', name in s and ('On' if on else 'Off') in s and str(count) in s, s); where(f'{name}: focus stays', name)
    check(f'{name}: rows stay in place', before == rows_(), f'{before[:9]} then {rows_()[:9]}')


def tb_ticks2():
    go_home(); go_on('Add shortcut', 'Add shortcut'); go_on('Create folder', 'Create folder'); go_on('Select apps', 'Select apps', wait=2.2); words_ = words(); check('list', None, words_)
    tick('Camera', True, 1); tick('Clock', True, 2); tick('Contacts', True, 3); tick('Clock', False, 2, left=True); tick('Files', True, 3)
    act('Continue', 'a11yfocus'); heard('Continue', lambda: F.double(), 2); check('folder sheet', None, words()); shot('folder after ticks')
    go_home(); calm(); go_on('Focus mode', 'Focus mode'); go_on('Allowed apps', 'Allowed apps', wait=2.2); tick('Settings', True, 1); act('Save', 'a11yfocus'); heard('Save', lambda: F.double(), 2); check('focus sheet after saving', None, words()[:8]); where('focus after Save', 'Allowed apps')


def tb_shortcuts2():
    for name in ('Calendar', 'Clock'):
        go_home(); time.sleep(1.5); go_on('Add shortcut', 'Add shortcut', wait=3); go_on('App', 'App', wait=3.5); heard(f'added {name}', lambda: (swipe_to(name, 40), F.double()), 2.4); where(f'{name} added: focus on it', name)
    go_home(); go_on('hold on Calendar', 'Calendar', hold=1.2); go_on('Rename on home', 'Rename on home', wait=2); act('', 'settext', cls='EditText', value='Agenda', wait=1); act('Save', 'a11yfocus'); heard('renamed', lambda: F.double(), 2.2); where('renamed: focus on it', 'Agenda')
    go_home(); go_on('hold on Agenda', 'Agenda', hold=1.2); go_on('Replace', 'Replace'); go_on('App', 'App', wait=2.4); heard('replaced', lambda: (swipe_to('Camera', 40), F.double()), 2.4); where('replaced: focus on it', 'Camera')
    go_home(); go_on('hold on Camera', 'Camera', hold=1.2); swipe_to('Remove from home'); heard('removed', lambda: F.double(), 1.8); where('removed: focus on Undo', 'Undo'); where('Undo waits while TalkBack rests on it', 'Undo', 9)
    heard('undone', lambda: F.double(), 2); check('Camera is back', has('Camera'), words()); where('undone: focus on it', 'Camera')
    go_home(); go_on('hold on Clock', 'Clock', hold=1.2); swipe_to('Remove from home'); heard('removed again', lambda: F.double(), 1.8); F.left(); time.sleep(0.8); check('one swipe away from Undo', None, say(at())); time.sleep(8); check('the strip goes away', not has('Undo', 'in'), words()); check('focus then', None, say(at())); shot('strip gone')


def tb_setup2():
    tb_on(); events()
    rows_ = tour('setup page 1', 6); check('buttons on page 1', all(any(w in r and 'Button' in r for r in rows_) for w in ('Set as home screen', 'Not now')), rows_)
    go_on('Not now', 'Not now'); rows_ = tour('setup page 2', 7); check('buttons on page 2', all(any(w in r and 'Button' in r for r in rows_) for w in ('Done', 'Set up Calm')), rows_)
    go_on('Set up Calm', 'Set up Calm'); rows_ = tour('setup Calm', 9); shot('setup calm'); check('buttons on Set up Calm', None, rows_); go_on('Done', 'Done'); check('after Done', None, words()); 
    if has('Done'): go_on('Done again', 'Done')
    set_home(); go_home()


def offered(): return sorted({a.split(':', 1)[1] for n in nodes() for a in n['actions'] if ':' in a})


def tb_swipes():
    go_home(); check('actions on a new Home', None, offered()); rows_ = tour('home', 8)
    for side in ('left', 'right'):
        for group, name in (('Device', 'Flashlight'), ('Device', 'Camera'), ('Navigate', 'Search'), (None, 'Focus for 25 min'), ('Navigate', 'Notifications')):
            open_settings('Gestures'); act(f'Swipe {side} action', how='in'); act('Choose action', how='in'); act(group) if group else None; act(name); time.sleep(0.5); go_home()
            o = offered(); check(f'swipe {side} set to {name}', any(name.lower() in x.lower() for x in o), o)
        open_settings('Gestures'); act(f'Swipe {side} action', how='in'); act('None'); go_home(); check(f'swipe {side} set to None', not any('Focus' in x or 'Open Camera' in x and side == 'left' for x in offered()), offered())
    open_settings('Gestures'); act('Swipe left action', how='in'); act('Choose action', how='in'); act('Navigate'); act('Search'); go_home()
    r = ask('act', dict(text='Add shortcut', do='label', label='Search', pkg=PKG)); time.sleep(1.5); check('running a swipe action', None, f'{r} {words()[:4]} {top()}'); go_home()
    F.right(); time.sleep(0.6); events(); F.flick(dy=-0.4); time.sleep(1); check('a swipe up in TalkBack', None, spoken(events()))


def lines_(): return [('v ' if 'checked' in n['flags'].split() else '') + (n['desc'] or n['text']) for n in nodes() if n['class'].endswith(('CheckBox', 'TextView')) and (n['desc'] or n['text'])]


def tb_search():
    """Tick while searching, among the matches and among the ticked apps below them."""
    go_home(); calm(); go_on('Focus mode', 'Focus mode'); go_on('Allowed apps', 'Allowed apps', wait=2.2); check('opened with one ticked', None, lines_()[:8])
    ev = heard('typed c', lambda: act('', 'settext', cls='EditText', value='c', wait=0.5), 2.5); a = lines_(); check('matches come first', 'Selected (1)' in a and 'All apps' in a and a.index('All apps') < a.index('Selected (1)'), a); shot('tb typed c')
    tick('Camera', True, 2, left=False); a = lines_(); check('the number below the matches', 'Selected (2)' in a, a); tick('Clock', True, 3); tick('Camera', False, 2, left=True)
    tick('Settings', False, 1); a = lines_(); check('the number after an untick below', 'Selected (1)' in a and 'v Clock' in a, a); shot('tb unticked below'); tick('Settings', True, 2)
    ev = heard('typed cl', lambda: act('', 'settext', cls='EditText', value='cl', wait=0.5), 2.5); a = lines_(); check('a new search starts at the top', a.index('All apps') < a.index('Selected (2)') if 'Selected (2)' in a and 'All apps' in a else False, a); where('focus after typing on', '') if False else check('focus after typing on', None, say(at()))
    act('Clear', 'a11yfocus'); heard('Clear', lambda: F.double(), 2.5); a = lines_(); check('cleared: ticked ones first', [x for x in a if x in ('Selected (2)', 'All apps')] == ['Selected (2)', 'All apps'] and a.index('v Clock') < a.index('All apps'), a); check('focus after Clear', None, say(at())); shot('tb cleared')
    act('Save', 'a11yfocus'); heard('Save', lambda: F.double(), 2); check('saved two', any('2 selected' in w for w in [n['text'] for n in nodes()]), [n['text'] for n in nodes() if 'selected' in n['text']]); where('focus after saving', 'Allowed apps')


# ---- keyboard only ----
def k_folder_touch():
    """The folder sheet opened by hand and by keys: is it above the on-screen keyboard?"""
    ready('Reader', usage=True)
    act('Add shortcut'); act('Create folder', wait=1.5); snap('folder by hand'); act('', 'click', cls='EditText', wait=1.5); snap('folder field by hand'); go_home()
    tap('Add shortcut', scroll=False); tap('Create folder', scroll=False); time.sleep(1.5); shot('folder by finger'); tap(next(n for n in tree() if n.cls == 'EditText')); time.sleep(1.5); shot('folder field by finger'); go_home()
    reach('Add shortcut'); step('ENTER'); reach('Create folder', 'DPAD_DOWN'); step('ENTER')
    for i in range(6): shot(f'folder by keys {i}'); time.sleep(0.7)
    check('focus and keyboard', None, say(focused()) + ' ' + sh('dumpsys input_method | grep -E "mInputShown|mImeWindowVis"')); go_home()


def k_sink():
    """With the on-screen keyboard up, the focus moves from the field to a button by key, as with a D-pad or an attached keyboard."""
    about(); finish_setup()
    for name, path in (('folder', ('Add shortcut', 'Create folder')), ('website', ('Add shortcut', 'Add website…'))):
        go_home()
        for x in path: tap(x, scroll=False)
        time.sleep(1); tap(next(n for n in tree() if n.cls == 'EditText')); time.sleep(1.5); a = next(n for n in tree() if n.cls == 'EditText').box; shot(f'{name} field touched')
        for i in range(1 if name == 'folder' else 2): sh('input keyevent KEYCODE_TAB'); time.sleep(1.2)
        shot(f'{name} after TAB'); sh('input keyevent KEYCODE_TAB'); time.sleep(1.5); n = tree(); b = next((x for x in n if x.cls == 'EditText'), None); f = next((x for x in n if x.focused), None); shot(f'{name} after another TAB')
        check(f'{name}: the sheet stays above the keyboard', b is not None and abs(b.box[1] - a[1]) < 60, f'field {a} then {b and b.box}, focus on {f}, keyboard shown {sh("dumpsys input_method | grep -o mInputShown=[a-z]*")}'); key('BACK'); time.sleep(0.6); shot(f'{name} after Back')


def picked_row():
    return next((n for n in nodes() if 'selected' in n['flags'].split() and ('CheckBox' in n['class'] or 'TextView' in n['class'])), None)


def k_ticks():
    ready('Reader', usage=True); reach('Add shortcut'); step('ENTER'); reach('Create folder', 'DPAD_DOWN'); step('ENTER'); time.sleep(0.8); shot('k-folder-fresh'); check('keyboard over the folder sheet', None, [x.strip() for x in sh('dumpsys window InputMethod | grep -E "isVisible|mGivenContentInsets|mFrame|frame="').split(chr(10))][:6]); reach('Select apps'); snap('k-folder-reached')
    for how in ('ENTER', 'DPAD_CENTER', 'NUMPAD_ENTER'):
        step(how); time.sleep(1.5); there = has('Continue'); check(f'{how} opens the picker', there if how == 'ENTER' else None, f'{say(focused())} {words()[:6]}')
        if there: break
    snap('k-pick')
    if not has('Continue'): key('BACK'); time.sleep(0.8); shot('k-after-back'); reach('Select apps'); step('ENTER'); time.sleep(1.5); check('ENTER without the on-screen keyboard', has('Continue'), words()[:6])
    boxes = lambda: [(n['desc'] or n['text'], 'checked' in n['flags'].split()) for n in nodes() if 'CheckBox' in n['class']]
    step('DPAD_DOWN', 3); a = picked_row(); check('row reached', a is not None, say(a)); snap('k-row'); before = boxes()
    step('ENTER'); time.sleep(0.6); b = picked_row(); check('Enter ticks and stays on the app', a and b and a['desc'] == b['desc'] and dict(boxes()).get(a['desc']), f'{say(a)} then {say(b)}; {boxes()[:6]}'); check('rows stay in place', [x for x, _ in before] == [x for x, _ in boxes()], boxes()); snap('k-ticked')
    step('DPAD_DOWN'); c = picked_row(); step('ENTER'); time.sleep(0.6); d = picked_row(); check('the next one too', c and d and c['desc'] == d['desc'] and dict(boxes()).get(c['desc']), f'{say(c)} then {say(d)}; {boxes()[:6]}'); step('ENTER'); time.sleep(0.6); check('Enter again unticks', c and not dict(boxes()).get(c['desc']), boxes()[:6])
    check('TAB presses from the list to Continue', None, reach('Continue', 'TAB', 30)); step('ENTER'); time.sleep(0.8); check('folder sheet', None, words()); snap('k-folder'); act('', 'settext', cls='EditText', value='Kit'); reach('Save', 'TAB', 12); step('ENTER'); time.sleep(1); check('folder on Home', has('Kit'), words()); check('focus on the new folder', 'Kit' in say(focused()), say(focused())); snap('k-folder-home')


def k_shortcuts():
    for name, typed in (('Calendar', 'calend'), ('Clock', 'cloc')):
        go_home(); reach('Add shortcut'); step('ENTER'); reach('App', 'DPAD_DOWN'); step('ENTER'); time.sleep(1.2); type_text(typed); time.sleep(0.6); step('DPAD_DOWN'); step('ENTER'); time.sleep(1.2); f = focused(); check(f'{name} added by keys: focus on it', name in say(f), say(f)); snap('k-added-' + name)
    step('ENTER', long=True); time.sleep(0.6); reach('Rename on home', 'DPAD_DOWN', 8); step('ENTER'); time.sleep(0.8); act('', 'settext', cls='EditText', value='Alarm'); reach('Save', 'TAB', 8); step('ENTER'); time.sleep(1); check('renamed by keys: focus on it', 'Alarm' in say(focused()), say(focused())); snap('k-renamed')
    step('ENTER', long=True); time.sleep(0.6); reach('Remove from home', 'DPAD_DOWN', 8); step('ENTER'); time.sleep(1); check('removed by keys: focus on Undo', 'Undo' in say(focused()), say(focused())); snap('k-removed'); time.sleep(3)
    check('Undo still there', has('Undo', 'in'), words()); step('ENTER'); time.sleep(1); check('undone by keys: focus on it', has('Alarm') and 'Alarm' in say(focused()), say(focused())); snap('k-undone')
    step('ENTER', long=True); time.sleep(0.6); reach('Remove from home', 'DPAD_DOWN', 8); step('ENTER'); time.sleep(4); check('Undo after 4 s', None, words()); time.sleep(4); check('Undo after 8 s with the keyboard focus on it', None, f'{words()} {say(focused())}'); snap('k-undo-later')


main({
    'tb-ticks': [tb_home_ready, tb_ticks2, tb_search], 'tb-short': [tb_home_ready, tb_shortcuts2], 'tb-setup': [tb_setup2, tb_swipes], 'k-all': [k_ticks, k_shortcuts], 'k-folder': [k_folder_touch, k_ticks], 'k-sink': [k_sink], 'tb-swipes': [tb_home_ready, tb_swipes],
    'tb1': [tb_on, tb_setup, tb_home, tb_drawer, tb_typing],
    'tb2': [tb_home_ready, tb_shortcuts, tb_undo, tb_settings],
    'tb3': [tb_home_ready, tb_focus, tb_limits, tb_pause, tb_graph, tb_widgets],
    'tbw': [tb_home_ready, tb_ticks, tb_widgets],
    'nodesW': [lambda_ready, n_widgets],
    'nodesA': [n_setup, n_menu, n_swipes, n_shortcuts, n_folder, n_drawer],
    'nodesB': [n_settings, n_choices, n_gestures, n_focus, n_limits, n_pause, n_graph, n_widgets],
    'keys': [k_setup, k_home, k_drawer, k_search_settings, k_settings, k_steps, k_calm, k_other],
    'lock': [l_consent, l_choose, l_android, l_works, l_off, l_admin],
    'look': [v_start, v_light, v_still],
    'ink': [v_ink, v_ink_dark],
})
