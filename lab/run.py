from kit import *

HS, AP, GE, AL, CA, BA, AB = 'Home screen', 'Appearance', 'Gestures', 'App list & search', 'Calm', 'Backup & Android', 'About Parem Launcher'


# ------------------------------------------------------------ Home screen
def number():
    topic(HS); shot('topic Home screen', dump=True); value('Apps on home screen', '4', 'default apps')
    tap('Apps on home screen'); shot('apps wheel', dump=True); step(-4); shot('apps wheel zero'); tap('Save')
    value('Apps on home screen', '0'); on_home('zero apps', True)
    topic(HS); tap('Apps on home screen'); step(8); shot('apps wheel eight'); tap('Save')
    value('Apps on home screen', '8'); on_home('eight apps', True)
    topic(HS); tap('Apps on home screen'); step(-2); shot('apps wheel six'); key('BACK'); value('Apps on home screen', '8', 'Back leaves the number')


def alignment():
    for side in ('Center', 'Right'):
        topic(HS); tap('App alignment'); shot('alignment ' + side, dump=True); tap('Horizontal position'); shot('horizontal ' + side); tap(side)
        value('App alignment', side); on_home('aligned ' + side)
    topic(HS); tap('App alignment'); tap('Apply to app list'); shot('applied to list'); home()
    swipe(0.5, 0.8, 0.5, 0.3); time.sleep(1); shot('app list right')
    topic(HS); tap('App alignment'); tap('Align at bottom'); value('App alignment', 'Right · bottom'); on_home('right bottom')
    topic(HS); tap('App alignment'); shot('alignment ticked'); tap('Horizontal position'); tap('Left'); value('App alignment', 'Left · bottom'); on_home('left bottom')


def lock_layout():
    topic(HS); tap('Lock home layout'); value('Lock home layout', 'On'); home()
    n = find('Clock'); hold(n if n else (200, 1300)); shot('hold on a locked Home', dump=True); key('BACK')


def clock_date():
    for opt, shown in (('Off', 'Off'), ('Date only', 'Date'), ('On', 'On'), ('Date only', 'Date')):
        topic(HS); tap('Clock and date'); shot('clock options ' + opt); tap(opt); value('Clock and date', shown, f'clock {opt}'); on_home('clock ' + opt)


def status_bar():
    topic(HS); v = value('Status bar').get('Status bar')
    tap('Status bar'); value('Status bar', 'Off' if v == 'On' else 'On'); shot('status bar changed in Settings'); on_home('status bar changed')


def placement():
    topic(HS); tap('Widget placement'); shot('placement options'); tap('Below apps'); value('Widget placement', 'Below apps'); on_home('widgets below')


def weather():
    topic(HS); tap('Weather'); shot('weather sheet', dump=True); tap('Search city', exact=False); type_text('Tartu'); time.sleep(4); shot('weather results', dump=True)
    n = [x for x in tree() if x.pkg == PKG and x.text == 'Tartu' and x.cls == 'TextView']
    check('Tartu found', bool(n), texts(pkg=PKG)); tap(n[0]); value('Weather', name='weather value'); shot('weather chosen')
    home(); time.sleep(5); shot('home weather', dump=True); check('temperature on Home', any('°' in t for t in texts(pkg=PKG)), texts(pkg=PKG))
    topic(HS); tap('Weather'); shot('weather on sheet'); tap('Change city…'); shot('change city'); tap('Search city', exact=False); type_text('zzqqxx'); time.sleep(4); shot('no city')
    key('BACK'); key('BACK')


def weather_off():
    topic(HS); tap('Weather'); tap('Turn off'); value('Weather', 'Off'); on_home('weather off')


def home_survives(): survive(HS, 'home topic')


# ------------------------------------------------------------ Appearance
def themes():
    topic(AP); shot('topic Appearance', dump=True); value('Theme mode', name='theme default')
    tap('Theme mode'); shot('theme sheet dark', dump=True); tap('Light'); time.sleep(1); value('Theme mode', 'Light'); shot('light Appearance')
    key('BACK'); shot('light topics'); tap('Theme mode' if find('Theme mode') else AP); shot('light theme sheet'); key('BACK'); on_home('light theme')
    swipe(0.5, 0.8, 0.5, 0.3); time.sleep(1); shot('light app list')
    topic(AP); tap('Theme mode'); tap('Automatic'); shot('automatic sheet', dump=True); tap('System'); time.sleep(1); value('Theme mode', 'System')
    night()


def night():
    for v in ('yes', 'no'):
        r = sh(f'{"su 0 " if API < 30 else ""}cmd uimode night {v}'); time.sleep(2.5); shot('system night ' + v); check('night ' + v, None, r + ' | ' + sh('dumpsys window displays | grep -m1 -o "[a-z]*night"') + ' | ' + sh('settings get secure ui_night_mode')); on_home('night ' + v); topic(AP); shot('Appearance night ' + v)


def system_theme():
    topic(AP); tap('Theme mode'); tap('Automatic'); tap('System'); time.sleep(1); value('Theme mode', 'System'); night()


def icons_after_kill():
    topic(AP); tap('Show icons'); time.sleep(0.8); tap('System icons'); time.sleep(1); on_home('icons before'); kill()
    for i in range(6): shot(f'icons after kill {i}'); time.sleep(1.5)
    away(); home(); time.sleep(1); shot('icons after coming back')
    kill(); drawer(); time.sleep(1.5); shot('app list icons after kill')


def schedule():
    topic(AP); tap('Theme mode'); tap('Automatic'); tap('Scheduled'); time.sleep(0.5); shot('light from', dump=True); tap('OK'); time.sleep(0.5); shot('dark from', dump=True); tap('OK'); time.sleep(1)
    value('Theme mode', 'Scheduled'); shot('scheduled set'); check('scheduled theme', None, f'{sh("date")} APP_THEME={pref("APP_THEME")}')
    tap('Theme mode'); shot('scheduled sheet'); tap('Automatic'); shot('scheduled ticked'); tap('Sunrise/Sunset'); time.sleep(1); value('Theme mode', 'Sunrise/Sunset'); shot('sunrise set')
    tap('Theme mode'); tap('Dark'); time.sleep(1); value('Theme mode', 'Dark')


def text_sizes():
    for n, name in ((2, 'Larger'), (-3, 'Smaller')):
        topic(AP); tap('Text size'); shot('text wheel ' + name); step(n); shot('text wheel set ' + name); tap('Save'); time.sleep(1); shot('text ' + name); value('Text size', name)
        key('BACK'); shot('topics ' + name); on_home('text ' + name); swipe(0.5, 0.8, 0.5, 0.3); time.sleep(1); shot('app list ' + name)
    topic(AP); tap('Text size'); step(1); tap('Save'); time.sleep(1); value('Text size', 'Medium')


def fonts():
    topic(AP); tap('Font'); shot('font sheet', dump=True); key('BACK')
    for f in ('Light', 'Regular', 'Condensed', 'Serif', 'Monospace'):
        if not find('Font'): topic(AP)
        tap('Font'); tap(f); time.sleep(1); value('Font', f); shot('font ' + f)
    on_home('monospace')


def font_file():
    f = sh('ls /system/fonts | grep -i -E "dancing|comingsoon|cutive"').split(); check('system fonts', None, f)
    adb('pull', '/system/fonts/' + f[-1], 'Dancing.ttf'); sh('mkdir -p /sdcard/Download'); adb('push', 'Dancing.ttf', '/sdcard/Download/Dancing.ttf'); sh('echo not a font > /sdcard/Download/Broken.ttf')
    for f in ('Dancing', 'Broken'): sh(f'am broadcast -a android.intent.action.MEDIA_SCANNER_SCAN_FILE -d file:///sdcard/Download/{f}.ttf')
    sh('content call --uri content://media --method scan_volume --arg external_primary'); time.sleep(1); check('font files', None, sh('ls -l /sdcard/Download'))
    topic(AP); old = vals().get('Font'); tap('Font'); tap('Choose a font file…')
    if pick_file('Broken', 'bad font'): shot('bad font chosen'); value('Font', old, 'a bad font file changes nothing')
    topic(AP); tap('Font'); tap('Choose a font file…')
    if pick_file('Dancing', 'font'): time.sleep(1.5); shot('font file chosen'); value('Font', name='font file value'); on_home('font file'); swipe(0.5, 0.8, 0.5, 0.3); time.sleep(1); shot('app list font file')
    topic(AP); tap('Font'); shot('font sheet with a file', dump=True); tap('Serif'); time.sleep(1); value('Font', 'Serif'); tap('Font'); tap('Custom'); time.sleep(1); value('Font', 'Custom', 'custom chosen again'); kill(); shot('home font file after kill'); topic(AP); value('Font', 'Custom', 'custom after a kill'); shot('Appearance font file after kill')


def icons():
    topic(AP); tap('Show icons'); time.sleep(0.8); shot('icons sheet', dump=True); tap('System icons'); time.sleep(1); value('Show icons', 'On'); on_home('icons'); swipe(0.5, 0.8, 0.5, 0.3); time.sleep(1.5); shot('app list icons')


def wallpapers():
    topic(AP); tap('Choose wallpaper…'); shot('wallpaper sheet', dump=True); tap('System picker…'); time.sleep(2); shot('system wallpaper picker'); check('picker opened', None, top())
    topic(AP); tap('Dim wallpaper'); value('Dim wallpaper', 'On'); on_home('dimmed')
    topic(AP); tap('Daily new wallpaper'); shot('daily sheet', dump=True); tap('Turn on'); shot('daily toast'); value('Daily new wallpaper', 'On'); home()
    for i in range(6): time.sleep(4); shot(f'home daily {i}')
    topic(AP); tap('Daily new wallpaper'); shot('daily on sheet', dump=True); src = find('Photo source')
    if src: tap(src); time.sleep(2.5); shot('photo source'); check('photo source opened', None, top()); topic(AP); tap('Daily new wallpaper')
    tap('Turn off'); time.sleep(0.5); value('Daily new wallpaper', 'Off'); on_home('daily off')
    topic(AP); tap('Choose wallpaper…'); tap('Use black wallpaper'); time.sleep(3); shot('black toast'); on_home('black')


def look_survives(): survive(AP, 'look topic')


# ------------------------------------------------------------ Gestures, App list, Calm, Backup, About
def swipe_rows():
    topic(GE); shot('topic Gestures', dump=True); value('Swipe left action', name='swipe defaults')
    tap('Swipe left action'); shot('swipe left sheet', dump=True); tap('Open app'); time.sleep(0.8); shot('swipe left picker', dump=True); type_text('cont'); time.sleep(0.8); shot('swipe left typed')
    n = [x for x in tree() if x.pkg == PKG and x.text.startswith('Contacts')]
    if n: tap(n[-1])
    time.sleep(0.8); shot('swipe left picked'); value('Swipe left action', 'Contacts')
    home(); swipe(0.8, 0.6, 0.2, 0.6, 180); time.sleep(1.5); shot('swiped left'); check('swipe left opens Contacts', 'ontacts' in top(), top())
    topic(GE); tap('Swipe right action'); tap('Choose action'); shot('actions', dump=True)
    for g in ('Phone', 'Navigate', 'Device', 'Calm'):
        n = find(g)
        if n: tap(n); shot('actions ' + g, dump=True); key('BACK')
    back_to(GE); tap('Swipe right action'); tap('None'); value('Swipe right action', 'None'); home(); swipe(0.2, 0.6, 0.8, 0.6, 180); time.sleep(1); check('swipe right does nothing', PKG in top(), top())
    topic(GE); tap('Swipe down for'); shot('swipe down sheet'); tap('Search'); value('Swipe down for', 'Search'); home(); swipe(0.5, 0.45, 0.5, 0.8, 180); time.sleep(1.5); shot('swiped down for search'); check('swipe down search', None, top())


def tap_rows():
    topic(GE); value('Double tap action', name='double tap default'); tap('Double tap action'); shot('double tap sheet', dump=True); tap('Choose action'); shot('double tap actions', dump=True)
    n = find('Lock screen')
    if not n and find('Device'): tap('Device'); shot('double tap device'); n = find('Lock screen')
    if n: tap(n); time.sleep(0.8); shot('lock consent'); back_to(GE); value('Double tap action', name='after lock and Back'); shot('gestures after lock')
    topic(GE); shot('gestures with lock row', dump=True); r = find('Lock without accessibility', exact=False)
    if r: tap(r); time.sleep(1.5); shot('device admin page'); check('admin page', None, top())
    topic(GE); tap('Double tap action'); tap('Open app'); time.sleep(0.6); type_text('cloc'); time.sleep(0.8); n = [x for x in tree() if x.pkg == PKG and x.text.startswith('Clock')]
    if n: tap(n[-1])
    time.sleep(0.8); value('Double tap action', 'Clock'); shot('double tap picked')
    topic(GE); tap('Gesture letters'); value('Gesture letters', 'On'); shot('letters on'); tap('Gesture letters'); shot('letters sheet', dump=True)
    n = find('C  —')
    if n: tap(n); time.sleep(0.6); type_text('cale'); time.sleep(0.8); m = [x for x in tree() if x.pkg == PKG and x.text.startswith('Calendar')]; tap(m[-1]) if m else None
    time.sleep(0.8); tap('Gesture letters'); time.sleep(0.5); shot('letters assigned', dump=True); check('letter C stored', bool(pref('GESTURE_LETTER_MAPPINGS')), pref('GESTURE_LETTER_MAPPINGS'))


def gestures_survive(): survive(GE, 'gesture topic')


def list_rows():
    topic(AL); shot('topic App list', dump=True); tap('Hidden apps'); shot('no hidden apps')
    tap('Sort apps by usage'); shot('sort needs access', dump=True); tap('Open usage access settings'); time.sleep(1.5); shot('usage access page'); check('usage page', None, top())
    sh(f'appops set {PKG} GET_USAGE_STATS allow'); topic(AL); value('Sort apps by usage', 'Off', 'sort after access'); tap('Sort apps by usage'); value('Sort apps by usage', 'On')
    tap('Open single match automatically'); value('Open single match automatically', 'Off'); tap('Auto show keyboard'); value('Auto show keyboard', 'Off'); shot('app list rows changed')
    home(); swipe(0.5, 0.8, 0.5, 0.3); time.sleep(1.2); shot('list without keyboard'); f = [x for x in tree() if x.pkg == PKG and x.cls == 'EditText']
    if f: tap(f[0]); time.sleep(0.6)
    type_text('calend'); time.sleep(1.2); shot('single match stays'); check('single match stays', PKG in top(), top())


def contacts():
    sh('content insert --uri content://com.android.contacts/raw_contacts --bind account_type:n: --bind account_name:n:'); rid = re.search(r'_id=(\d+)', sh('content query --uri content://com.android.contacts/raw_contacts --projection _id'))
    if rid:
        for m, v in (('name', 'Zelda Labtest'), ('phone_v2', '5550100')): sh(f"content insert --uri content://com.android.contacts/data --bind raw_contact_id:i:{rid.group(1)} --bind mimetype:s:vnd.android.cursor.item/{m} --bind \"data1:s:{v}\"")
    topic(AL); tap('Contact search'); shot('contact disclosure', dump=True); tap('Agree'); time.sleep(1.2); shot('contact permission')
    n = find('Allow') or find('ALLOW') or find('While using the app'); tap(n) if n else None; time.sleep(1); value('Contact search', 'On'); shot('contact on')
    home(); swipe(0.5, 0.8, 0.5, 0.3); time.sleep(1.2); f = [x for x in tree() if x.pkg == PKG and x.cls == 'EditText']; tap(f[0]) if f else None
    type_text('zelda'); time.sleep(1.5); shot('contact found', dump=True); check('contact found', any('Zelda' in t for t in texts(pkg=PKG)), texts(pkg=PKG)[:6])


def history():
    topic(AL); tap('Search history'); value('Search history', 'On'); home(); swipe(0.5, 0.8, 0.5, 0.3); time.sleep(1.2)
    f = [x for x in tree() if x.pkg == PKG and x.cls == 'EditText']; tap(f[0]) if f else None
    type_text('quiet meadow songs'); time.sleep(0.8); shot('web search hint'); key('ENTER'); time.sleep(2.5); check('web search opened', None, top()); shot('web search')
    home(); swipe(0.5, 0.8, 0.5, 0.3); time.sleep(1.2); shot('history in the list'); check('recent search listed', find('quiet meadow songs', exact=False) is not None, texts(pkg=PKG)[:8])
    topic(AL); tap('Search history'); shot('history sheet', dump=True)
    if find('Clear history'): tap('Clear history'); shot('history cleared'); tap('Search history'); shot('history sheet after clear', dump=True)
    tap('Turn off & clear'); value('Search history', 'Off')


def hidden():
    home(); swipe(0.5, 0.8, 0.5, 0.3); time.sleep(1.2); n = next((x for x in tree() if x.pkg == PKG and x.text.startswith('Calendar')), None); hold(n) if n else None; shot('app menu', dump=True)
    for t in ('Manage app', 'Hide from app list'):
        n = find(t)
        if n: tap(n)
    shot('app hidden'); topic(AL); value('Hidden apps', '1'); tap('Hidden apps'); time.sleep(0.8); shot('hidden page', dump=True); key('BACK'); time.sleep(0.5); value('Hidden apps', '1', 'Back from hidden apps')


def list_survives(): survive(AL, 'app list topic')


def calm():
    topic(CA); shot('topic Calm', dump=True); check('calm values', None, vals())
    for r in ('Focus mode', 'This week', 'App limits', 'Screen time access', 'Quiet notifications', 'Grayscale'):
        n = find(r)
        if not n: check(r + ' row', False, vals()); continue
        tap(n); time.sleep(1.2); shot('calm ' + r, dump=True); ok = back_to(CA); check(f'Back from {r}', ok, texts(pkg=PKG)[:4])
        if not ok: topic(CA)
    sh(f'appops set {PKG} GET_USAGE_STATS allow'); topic(CA); check('calm values with access', None, vals()); tap('This week'); time.sleep(2); shot('week'); back_to(CA); tap('Screen time access'); shot('access granted sheet'); back_to(CA)
    tap('App limits'); shot('limits empty'); tap('Add app…'); time.sleep(0.8); shot('limit picker'); n = [x for x in tree() if x.pkg == PKG and x.text.startswith('Contacts')]
    if n: tap(n[-1]); shot('limit for contacts', dump=True); s = find('Save'); tap(s) if s else None; tap('Pause only'); time.sleep(0.5); shot('limits list', dump=True); back_to(CA); value('App limits', '1 configured')
    tap('Focus mode'); tap('Start…'); shot('focus wheel'); tap('Enable'); time.sleep(0.8); shot('focus on'); check('focus row', None, vals()); tap('Focus mode'); shot('focus active sheet')


def calm_survives(): survive(CA, 'calm topic')


def backup():
    topic(BA); shot('topic Backup', dump=True); check('backup rows', None, vals())
    tap('Export settings'); time.sleep(0.6); shot('exported'); check('export file', 'parem_settings' in sh('ls /sdcard/Download'), sh('ls -l /sdcard/Download'))
    topic(HS); tap('Status bar'); s = vals().get('Status bar'); topic(BA); tap('Import settings'); shot('import sheet', dump=True); tap('Confirm')
    if pick_file('parem_settings', 'import'): time.sleep(1); shot('imported'); topic(HS); v = vals().get('Status bar'); check('import brings the old value back', v != s, f'{s} then {v}')
    topic(BA); tap('Default home app'); time.sleep(1.5); shot('default home app'); check('default home page', None, top())
    topic(BA); tap('App info'); time.sleep(1.5); shot('app info'); check('app info page', None, top())


def about():
    topic(AB); shot('topic About', dump=True); check('about rows', None, vals())
    tap('Crash reports'); value('Crash reports', 'On'); tap('Licences'); time.sleep(0.8); shot('licences', dump=True)
    for _ in range(3): swipe(0.5, 0.8, 0.5, 0.2)
    shot('licences scrolled'); back_to(AB)
    for r in ('Send feedback', 'Privacy', 'GitHub'):
        tap(r); time.sleep(3.5); shot('link ' + r); check('link ' + r, PKG not in top(), top() + ' ' + ' / '.join(texts()[:14])); topic(AB)


def about_survives(): survive(AB, 'about topic')


# ------------------------------------------------------------ Search
# title typed, topic it lives in, text that shows it opened (None: the row itself is enough)
SEARCH = [
    ('Hidden apps', AL, None), ('Default home app', BA, None), ('Set as default home', BA, None), ('Change default launcher', BA, None),
    ('About Parem', AB, None), ('Export settings', BA, None), ('Import settings', BA, None), ('Send feedback', AB, None), ('Crash reports', AB, None),
    ('Apps on home', HS, 'Save'), ('Clock and date', HS, 'Date only'), ('Show date time', HS, 'Date only'), ('App alignment', HS, 'Horizontal position'),
    ('Lock home layout', HS, None), ('Show icons', AP, None), ('Sort apps by', AL, None), ('Contact search', AL, None), ('Search history', AL, None),
    ('Open single match', AL, None), ('Widget placement', HS, 'Below apps'), ('Theme mode', AP, 'Automatic'), ('Text size', AP, 'Save'), ('Font', AP, 'Monospace'),
    ('Daily new', AP, None), ('Dim wall', AP, None), ('Status bar', HS, None), ('Notification bar', HS, None), ('Weather', HS, None),
    ('Swipe left', GE, 'Open app'), ('Swipe right', GE, 'Open app'), ('Swipe down', GE, 'Notifications'), ('Double tap', GE, 'Open app'), ('Auto show', AL, None),
    ('Gesture letters', GE, None), ('Calm', CA, None), ('Digital wellbeing', CA, None), ('Screen time', CA, 'Not now'), ('Usage access', CA, 'Not now'),
    ('App limits', CA, 'Not now'), ('Mindful', CA, 'Not now'), ('Focus mode', CA, 'Start…'), ('Grayscale', CA, None), ('Quiet notif', CA, None),
    ('Allowed apps', CA, None), ('Make silent', CA, None), ('GitHub', AB, None), ('Privacy', AB, None), ('Licences', AB, None)]
# what people may type instead of the exact name
OTHER = ['dark mode', 'wallpaper', 'icons', 'clock', 'alignment', 'letters', 'backup', 'feedback', 'launcher', 'temperature', 'city', 'keyboard', 'limits',
         'export', 'gestures', 'widgets', 'swipe up', 'black', 'photo', 'uninstall', 'settings', 'appearance', 'license', 'greyscale', 'notifications', 'lock', 'home screen', 'app list', 'this week', 'app info', 'battery', 'folder']


def field():
    home(); swipe(0.5, 0.8, 0.5, 0.3); time.sleep(0.9)


def jumps(items):
    for q, where, inside in items:
        field(); type_text(q); time.sleep(0.4); n = next((x for x in tree() if x.pkg == PKG and 'Settings ›' in x.text), None); shot('typed ' + q)
        if not n: check(f'{q}: offered', False, texts(pkg=PKG)[:6] or top()); continue
        hint = n.text; tap(n); time.sleep(0.5); nodes = mine(); shot('went ' + q); t = texts(nodes)
        ok = (any(inside == x.split('\n')[0] for x in t) if inside else where in t)
        key('BACK'); a = mine(); steps_ = 1
        while not any(x.cls == 'EditText' for x in a) and steps_ < 4: key('BACK'); steps_ += 1; a = mine()
        kept = next((x.text for x in a if x.cls == 'EditText'), None)
        check(f'{q}: jumps', ok and kept is not None, f'{hint} | {t[:7]} | Back x{steps_} to {kept!r}')


def slow():
    """Type like a person and stop when another app opens."""
    for q in ('Clock and date', 'Contact search', 'Search history', 'Set as default home', 'Change default launcher'):
        field()
        for i, c in enumerate(q):
            sh("input text '" + c.replace(' ', '%s') + "'"); time.sleep(0.25)
            if PKG not in top(): break
        shot('slow ' + q); n = find('Settings ›', exact=False); check(f'slow {q}', bool(n), f'after {q[:i + 1]!r}: {n.text if n else top()}')


def daily():
    topic(AP); tap('Daily new wallpaper'); n = find('Turn on'); x, y = n.centre; sh(f'input tap {x} {y}')
    for i in range(5): shot(f'daily on {i}')
    value('Daily new wallpaper', 'On'); on_home('daily'); topic(AP); tap('Daily new wallpaper'); tap('Turn off'); value('Daily new wallpaper', 'Off')


def search_a(): jumps(SEARCH[:24])
def search_b(): jumps(SEARCH[24:])


def other_words():
    for q in OTHER:
        field(); type_text(q); time.sleep(0.6); t = texts(pkg=PKG); check(f'word {q}', None, t[:6] if t else top())


# ------------------------------------------------------------ Links and network
def bare():
    """No browser and no store."""
    for p in ('com.android.chrome', 'com.android.vending', 'org.chromium.webview_shell', 'com.android.browser'): sh(f'pm disable-user --user 0 {p}')
    check('web handlers left', None, sh('cmd package query-activities --brief -a android.intent.action.VIEW -c android.intent.category.BROWSABLE -d https://github.com/x'))


def links():
    topic(AB)
    for r in ('Send feedback', 'Privacy', 'GitHub'):
        tap(r); shot('link ' + r); time.sleep(3); shot('link later ' + r); check('link ' + r, None, top() + ' | ' + ' / '.join(texts()[:14]))
        if PKG not in top() or not find('Licences'): topic(AB)


def store():
    check('store there', 'vending' in sh('pm list packages com.android.vending'), sh('pm list packages com.android.vending')); links()


def rates():
    field(); type_text('100 eur in usd'); shot('rates first'); time.sleep(4); shot('rates later'); check('rates', any('ECB' in t for t in texts(pkg=PKG)), texts(pkg=PKG)[:4])


def web():
    """Typed web search and the Search gesture, with and without the Google app."""
    google = 'com.google.android.googlequicksearchbox'
    setprefs(SWIPE_DOWN_ACTION=1)
    for state in ('enable', 'disable-user --user 0'):
        check('google app', None, sh(f'pm {state} {google}')); time.sleep(3); name = state.split('-')[0]
        check(name + ' handlers', None, sh('cmd package query-activities --brief -a android.intent.action.WEB_SEARCH'))
        drawer(); type_text('quiet meadow songs'); key('ENTER'); shot(name + ' search sent'); time.sleep(3); shot(name + ' search later'); check(name + ' typed search', PKG not in top(), top())
        home(); swipe(0.5, 0.45, 0.5, 0.8, 180); shot(name + ' swipe down'); time.sleep(3); shot(name + ' swipe down later'); check(name + ' swipe down', PKG not in top(), top())
        drawer(); type_text(' quiet meadow'); key('ENTER'); shot(name + ' space search sent'); time.sleep(3); shot(name + ' space search later'); check(name + ' space search', PKG not in top(), top())


def certificates():
    """Can this Android version reach the hosts Parem uses?"""
    adb('push', build('net.jar'), '/data/local/tmp/net.jar')
    r = sh('CLASSPATH=/data/local/tmp/net.jar app_process / Net https://www.ecb.europa.eu/stats/eurofxref/eurofxref-daily.xml https://geocoding-api.open-meteo.com/v1/search?name=Tartu https://pilves.github.io/parem-launcher/ https://images.unsplash.com/ https://images.pexels.com/', timeout=90)
    for l in r.split('\n'): check('https', None, l)
    check('Sectigo root E46 on this phone', None, sh('grep -l "Sectigo Public Server Authentication Root E46" /system/etc/security/cacerts/* /apex/com.android.conscrypt/cacerts/* 2>/dev/null') or 'absent')
    check('patch level', None, sh('getprop ro.build.version.security_patch'))


def rates_twice():
    for i in (1, 2):
        field(); type_text('100 eur in usd'); time.sleep(6); shot(f'rates {i}'); t = texts(pkg=PKG)
        check(f'rates {i}', any('USD ·' in x for x in t), t[:4])
        if i == 1: time.sleep(32)
    topic(HS); tap('Weather'); tap('Search city', exact=False); type_text('Tartu'); a = time.time(); time.sleep(4); t = texts(pkg=PKG); check('weather search works here', any('Estonia' in x for x in t), t[-4:]); shot('weather first look')
    while time.time() - a < 45 and 'Searching…' in t: time.sleep(0.5); t = texts(pkg=PKG)
    check('weather search in the end', 'Searching…' not in t, f'{time.time() - a:.0f}s {t[-4:]}'); shot('weather end')
    if 'Searching…' in t: type_text('u'); time.sleep(1); key('DEL'); time.sleep(5); t = texts(pkg=PKG); check('typing again helps', 'Searching…' not in t, t[-4:]); shot('weather typed again')


def weather_times():
    """How long a city search takes, over and over."""
    for city in ('Tartu', 'Riga', 'Oslo', 'Lima', 'Tartu', 'Bergen', 'Turku', 'Porto'):
        topic(HS); tap('Weather'); tap('Search city', exact=False); type_text(city); a = time.time(); t = []
        while time.time() - a < 30:
            t = texts(pkg=PKG)
            if 'Searching…' not in t: break
        left = 'Searching…' in t; stem = shot(f'city {city}')
        check(f'{city} answered', not left, f'{time.time() - a:.1f}s [{stem}] {t[-4:]}')
        key('BACK'); key('BACK')


def look_city(name, city):
    """Watch one city search with pictures only, then with node lists."""
    topic(HS); tap('Weather'); tap('Search city', exact=False); type_text(city); a = time.time(); stems = []
    for i in range(5): stems.append(f'{time.time() - a:.0f}s {shot(f"{name} {i}")}'); time.sleep(1)
    first = 'Searching…' in texts(pkg=PKG); f = time.time() - a
    while time.time() - a < 32 and 'Searching…' in texts(pkg=PKG): time.sleep(0.5)
    t = texts(pkg=PKG); check(f'{name}: answered by {f:.0f}s', not first, f'{first=} end {time.time() - a:.0f}s {t[-4:]} {stems[-1]}'); shot(name + ' end')
    key('BACK'); key('BACK')


def stuck():
    look_city('1 fresh', 'Tartu'); look_city('2 again', 'Riga')
    field(); type_text('100 eur in usd'); time.sleep(6); look_city('3 after rates', 'Oslo')
    field(); type_text('100 eur in usd'); time.sleep(38); look_city('4 after a pause in the list', 'Tartu')
    home(); time.sleep(40); look_city('5 after a pause on Home', 'Bergen')
    home(); time.sleep(75); look_city('6 after a longer pause', 'Turku'); look_city('7 right after', 'Porto')


def offline():
    if API >= 30: sh('cmd connectivity airplane-mode enable')
    sh('svc wifi disable; svc data disable'); time.sleep(3); sh(f'pm clear {PKG}'); launch(); tap('Not now') if find('Not now') else None; tap('Done'); set_home(); home()
    field(); type_text('100 eur in usd'); time.sleep(1); shot('rates offline'); check('rates offline', None, texts(pkg=PKG)[:4])
    topic(HS); tap('Weather'); tap('Search city', exact=False); type_text('Tartu'); time.sleep(3); shot('weather offline'); check('weather offline', None, texts(pkg=PKG))


main({
    'home': [ready, number, alignment, lock_layout, clock_date, status_bar, placement, weather, home_survives, weather_off],
    'look': [ready, themes, schedule, text_sizes, fonts, font_file, icons, wallpapers, look_survives],
    'rest': [ready, swipe_rows, tap_rows, gestures_survive, list_rows, contacts, history, hidden, list_survives],
    'find-a': [ready, search_a], 'find-b': [ready, search_b, other_words],
    'bare': [ready, rates, web, bare, links, offline], 'look2': [ready, system_theme, icons_after_kill, font_file, daily],
    'find': [ready, slow, search_a, search_b, other_words], 'more2': [ready, hidden, calm, calm_survives, backup], 'store': [ready, certificates, rates_twice, store], 'stuck': [ready, stuck], 'seq-a': [ready, certificates, rates_twice], 'seq-b': [ready, rates_twice],
    'net': [ready, certificates, rates_twice, web],
    'wx': [ready, rates, weather_times, slow], 'wx0': [ready, weather_times],
    'more': [ready, calm, calm_survives, backup, about, about_survives],
})
