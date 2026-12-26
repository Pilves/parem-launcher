from kit import *

EXCLUDED = {'WIDGET_IDS', 'WIDGET_SPACE_IDS', 'WIDGET_HEIGHTS', 'WIDGET_PROVIDERS', 'WIDGET_BACKGROUNDS', 'WIDGET_PLACEMENT', 'OPEN_COUNTS', 'OPEN_COUNTS_DAY',
            'WEATHER_CACHED_TEMP', 'WEATHER_LAST_FETCHED', 'WEATHER_LAST_SUCCESS_MS', 'ONBOARDING_VERSION_SEEN', 'ONBOARDING_COMPLETE', 'SEARCH_HINT_OPENS',
            'WEATHER_ENABLED', 'DAILY_WALLPAPER', 'DAILY_WALLPAPER_URL', 'HOME_GUIDANCE_INITIALIZED', 'HOME_GUIDANCE_NEW_INSTALL', 'HOME_GUIDANCE_SWIPE',
            'HOME_GUIDANCE_LONG_PRESS', 'LOCK_SERVICE_CONNECTED', 'LOCK_SERVICE_OFF_EXPLAINED', 'FOCUS_MODE_ENABLED', 'FOCUS_MODE_END_TIME', 'RUST_WALLPAPER_RETRIES'}


def jobs(tag):
    rows = [l.strip() for l in sh('dumpsys jobscheduler', timeout=90).split('\n') if re.match(r'\s*JOB ', l) and PKG + '/' in l]
    check('jobs ' + tag, None, rows); return rows


# ------------------------------------------------------------ settings files
def export():
    fill(); shot('filled-home', dump=True)
    clear_downloads(); topic(BA); shot('backup-page', dump=True); tap('Export settings')
    for i in range(3): time.sleep(0.4); shot(f'export-{i}')
    names = sh('ls /sdcard/Download'); text = sh('cat /sdcard/Download/parem_settings.json'); (OUT / 'good.json').write_text(text)
    check('export written', text.startswith('{'), names); got = json.loads(text); now = flat(load())
    miss = {k: v for k, v in now.items() if k not in got and k not in EXCLUDED | VOLATILE}
    bad = {k: (v, now.get(k)) for k, v in got.items() if k != '__parem_export_version' and (sorted(v) if isinstance(v, list) else round(v, 4) if isinstance(v, float) else v) != now.get(k)}
    check('export matches the settings', not miss and not bad, dict(missing=miss, different=bad, left_out=sorted(set(now) - set(got))))


def bad_files():
    good = (OUT / 'good.json').read_bytes(); j = json.loads(good)
    cases = dict(damaged=good[:len(good) * 6 // 10], empty=b'', other=json.dumps(dict(app='notes', version=3, notes=[dict(id=1, text='milk')])).encode(),
                 huge=json.dumps(j | {'RENAME_' + 'x' * 8: 'y' * 30_000_000}).encode(), newer=json.dumps(j | {'__parem_export_version': 2, 'HOME_APPS_NUM': 2}).encode(),
                 oneodd=json.dumps(j | {'HOME_APPS_NUM': 2, 'SWIPE_LEFT_ACTION': 42}).encode())
    topic(BA)
    for name, data in cases.items():
        put_download(f'{name}.json', data); before = load()
        if attempt(import_file, f'{name}.json', name):
            compare(f'{name} file changes nothing', before, load()); check(f'after {name}: still on the page', bool(find('Import settings')), top())
    home(); shot('after-bad-files', dump=True)


def good_file():
    good = (OUT / 'good.json').read_bytes(); fresh_install('good'); through_setup('good'); shot('fresh-home', dump=True); check('fresh settings', None, json.dumps(flat(load())))
    put_download('good.json', good); topic(BA); import_file('good.json', 'good'); time.sleep(1)
    home(2); shot('good-home', dump=True); now = flat(load()); j = json.loads(good); j.pop('__parem_export_version')
    norm = lambda v: sorted(v) if isinstance(v, list) else round(v, 4) if isinstance(v, float) else v
    bad = {k: (v, now.get(k)) for k, v in j.items() if norm(v) != now.get(k) and k not in VOLATILE}
    check('import equals the file', not bad, json.dumps(dict(different=bad, only_on_phone={k: v for k, v in now.items() if k not in j}), ensure_ascii=False)); jobs('after import')


def missing(tag):
    """Shortcuts, folder, swipe, clock and letter that point at an app that is not here."""
    home(2); shot(tag + '-home', dump=True); tap('Old Bank', scroll=False); time.sleep(0.3); shot(tag + '-tap-missing', dump=True); key('BACK'); home()
    n = find('Tools') or find('Tööd', exact=False); tap(n); time.sleep(0.6); shot(tag + '-folder', dump=True)
    n = find('Old Bank'); m = [x for x in tree() if x.text == 'Old Bank']
    if m: tap(m[-1]); time.sleep(0.4); shot(tag + '-folder-tap-missing')
    key('BACK'); home(); swipe(0.8, 0.6, 0.2, 0.6, 180); time.sleep(0.4); shot(tag + '-swipe-missing'); check(tag + ' swipe to a missing app', None, top()); home()
    c = [x for x in tree() if x.pkg == PKG and re.search(r'\d:\d\d', x.text or x.desc)]
    if c: tap(c[0]); time.sleep(0.4); shot(tag + '-clock-missing'); check(tag + ' clock with a missing app', None, top())
    home(); swipe(0.5, 0.8, 0.5, 0.3); time.sleep(1.2); shot(tag + '-drawer', dump=True); home()


def missing_good(): missing('good')


def pages(tag):
    for t in (HS, AP, 'Gestures', 'App list & search', 'Calm', 'About Parem Launcher'):
        topic(t); shot(f'{tag}-page-{t}'); check(f'{tag} {t}', None, vals())
    home()


def big_valid():
    j = json.loads((OUT / 'good.json').read_bytes()); n = 9000
    j |= {f'RENAME_com.example.company.app{i:05d}|UserHandle{{0}}': f'A renamed app with a long name {i:05d} ' + 'x' * 100 for i in range(n)}
    data = json.dumps(j).encode(); check('large valid file', None, len(data)); put_download('large.json', data); topic(BA); import_file('large.json', 'large')
    end = time.time() + 40
    while time.time() < end and len(load()) < n: time.sleep(1)
    check('large file imported', len(load()) > n, len(load())); home(2); shot('large-home', dump=True)
    sh('am force-stop ' + PKG); check('cold start with a large file', None, launch()); shot('large-cold')
    before = load(); swipe(0.5, 0.8, 0.5, 0.3); time.sleep(2); shot('large-drawer'); home()


# ------------------------------------------------------------ Android backup
LOCAL = 'com.android.localtransport/.LocalTransport'


def old_phone():
    b = lambda v: ('boolean', str(v).lower()); s = lambda v: ('string', v)
    fill(WEATHER_ENABLED=b(True), WEATHER_LAT=s('59.44'), WEATHER_LNG=s('24.75'), WEATHER_CITY_NAME=s('Tallinn, Harju, Estonia'), DAILY_WALLPAPER=b(True), FONT_CHOICE=('int', '5'))
    time.sleep(3); home(); shot('old-home-before-widgets', dump=True)
    attempt(add_widget, 'old')
    home(); w, h = size(); hold((int(w * 0.94), int(h * 0.87))); tap('Widgets', scroll=False); time.sleep(1.5); shot('old-widgets', dump=True); home(3); shot('old-home', dump=True)
    # Something in every private file, so a leak would show.
    values = load(); log(sh('dumpsys appwidget | head -60')); check('next widget number', None, next_widget())
    # The old phone had two more widgets, one on Home. Their numbers are the next ones this phone will hand out.
    real = int(values['WIDGET_IDS'][1].split(',')[-1]) if values.get('WIDGET_IDS', ('', ''))[1] else 1; a, c = real + 1, real + 2
    clock = 'com.google.android.deskclock/com.android.alarmclock.DigitalAppWidgetProvider'
    values |= dict(WIDGET_IDS=s(f'{real},{a},{c}'), WIDGET_SPACE_IDS=s(f'{real},{a}'), WIDGET_PROVIDERS=s(f'{real}:lab.bank/lab.bank.Widget,{a}:{clock},{c}:{clock}'), WIDGET_HEIGHTS=s(f'{c}:120'))
    store(values | {'GRAYSCALE_MANUAL': b(False), 'FOCUS_MODE_ENABLED': b(True), 'FOCUS_MODE_END_TIME': ('long', str(int(time.time() * 1000) + 3600_000))})
    store({'OMNIBOX_HISTORY': ('string', 'a:com.android.settings|UserHandle{0}\nq:quiet meadow songs')}, HISTORY)
    store({'snoozed:0|lab.bank|1|null|10145': ('long', '1798238536541')}, QUIET)
    rouse(); check('files on the old phone', None, sh(f'run-as {PKG} find . -type f | grep -v code_cache'))


def rouse():
    """Android does not back up a force-stopped app, so open it once and leave."""
    home(2.5); away()


def carry(mode):
    """Back up in one mode, reinstall, restore, and return the settings before and after."""
    check(mode + ' transports', None, sh('bmgr enable true; bmgr list transports'))
    log(sh(f'bmgr transport {LOCAL}'))
    sh("settings put secure backup_local_transport_parameters '%s'" % ('is_device_transfer=true' if mode == 'move' else 'is_encrypted=false')); time.sleep(1)
    log(sh(f'bmgr init {LOCAL}', timeout=90)); time.sleep(4)
    before = load(); hist = raw(HISTORY); quiet = raw(QUIET)
    out = sh(f'bmgr backupnow {PKG}', timeout=180); check(mode + ' backup', f'{PKG} with result: Success' in out, out); check(mode + ' private files before', None, hist[-160:] + quiet[-160:])
    kept = sh('find /data/data/com.android.localtransport /cache/backup /data/cache -type f 2>/dev/null | grep -i parem')
    listing = '\n'.join(sh(f'tar tvf "{f}" 2>&1') for f in kept.split('\n')[:3] if f); check(mode + ' backup contents', None, kept + '\n' + listing)
    (OUT / f'{mode}-before.xml').write_text(raw()); fresh_install(mode); at_install = raw()
    out = sh(f'bmgr restore 1 {PKG}', timeout=180); time.sleep(3); check(mode + ' restore', 'restoreFinished: 0' in out, out)
    (OUT / f'{mode}-after.xml').write_text(raw()); after = load()
    check(mode + ' files after the restore', None, json.dumps(dict(at_install=at_install[:300], files=sh(f'run-as {PKG} find . -type f'))))
    check(mode + ' keeps history and held items on the old phone', hist and 'quiet meadow' not in raw(HISTORY) and 'lab.bank' not in raw(QUIET), raw(HISTORY)[:200] + raw(QUIET)[:200])
    return before, after


def move():
    before, after = carry('move')
    if API < 31: check('Android 10 leaves the main file behind', set(after) <= {'SCHEDULED_JOBS_STALE'}, list(after)); 
    else:
        compare('move carries the settings', before, after, EXCLUDED - {'ONBOARDING_VERSION_SEEN'})
        check('move leaves device state behind', not set(after) & {'WEATHER_ENABLED', 'DAILY_WALLPAPER', 'FOCUS_MODE_ENABLED', 'DAILY_WALLPAPER_URL', 'HOME_GUIDANCE_INITIALIZED'}, sorted(set(after)))
    launch(); time.sleep(1.5); shot('new-first-screen', dump=True); time.sleep(3); shot('new-first-screen-later')
    if find('Not now'): through_setup('new')
    set_home(); home(2); shot('new-home', dump=True); check('new phone settings', None, json.dumps(flat(load()), ensure_ascii=False)); jobs('new phone')


def new_phone():
    if API >= 31: attempt(missing, 'new')
    home(); w, h = size(); hold((int(w * 0.94), int(h * 0.87))); shot('new-home-menu', dump=True); tap('Widgets', scroll=False); time.sleep(1.5); shot('new-widgets', dump=True); home()
    attempt(pages, 'new')
    install('apk/bank.apk'); before = load(); attempt(add_widget, 'old'); after = load()
    check('settings after adding a widget on the new phone', None, {k: (before.get(k), after.get(k)) for k in ('WIDGET_IDS', 'WIDGET_SPACE_IDS', 'WIDGET_PROVIDERS')})
    home(); w, h = size(); hold((int(w * 0.94), int(h * 0.87))); tap('Widgets', scroll=False); time.sleep(2); shot('new-widgets-after-adding', dump=True); home(); shot('new-home-after-adding')


def cloud():
    old_phone_again = load() | {'HOME_APPS_NUM': ('int', '6')}; store(old_phone_again)
    store({'OMNIBOX_HISTORY': ('string', 'q:quiet meadow songs')}, HISTORY); store({'snoozed:0|lab.bank|1|null|10145': ('long', '1798238536541')}, QUIET); rouse()
    before, after = carry('cloud')
    check('cloud brings no settings back', set(after) <= {'SCHEDULED_JOBS_STALE'}, sorted(after))
    through_setup('cloud'); shot('cloud-home', dump=True); check('settings after a cloud restore', None, json.dumps(flat(load())))


# ------------------------------------------------------------ daily wallpaper and weather
def net(on):
    if API >= 30: sh('cmd connectivity airplane-mode ' + ('disable' if on else 'enable'))
    for x in ('wifi', 'data'): sh(f'svc {x} ' + ('enable' if on else 'disable'))
    end = time.time() + 40
    while time.time() < end:
        m = re.search(r'Active default network: (\w+)', sh('dumpsys connectivity')); state = m.group(1) if m else '?'
        if (state != 'none') == on: break
        time.sleep(1.5)
    time.sleep(2); say('network', state); return state


def walls(tag):
    check(tag + ' wallpaper files', None, sh('cd /data/system/users/0; md5sum wallpaper wallpaper_lock wallpaper_orig wallpaper_lock_orig 2>/dev/null; ls -la wallpaper*'))


def look(tag):
    """Home and the lock screen, as they are now."""
    home(1.5); shot(tag + '-home'); sh('input keyevent KEYCODE_SLEEP'); time.sleep(2); sh('input keyevent KEYCODE_WAKEUP'); time.sleep(2)
    shot(tag + '-lock'); sh('wm dismiss-keyguard'); time.sleep(1); walls(tag)
    p = load(); check(tag + ' state', None, {k: p.get(k, (0, None))[1] for k in ('APP_THEME', 'DAILY_WALLPAPER', 'DAILY_WALLPAPER_URL', 'RUST_WALLPAPER_RETRIES')})


def photo(tag, old, seconds=60, force=False):
    """Wait for another photo than old; force the job if asked or if it does not come by itself."""
    start = time.time(); forced = force
    if force: check(tag + ' forced', None, sh(f'cmd jobscheduler run -f {PKG} 1'))
    while time.time() - start < seconds:
        u = pref('DAILY_WALLPAPER_URL')
        if u and u != old: check(tag + ' photo', True, f'{time.time() - start:.0f}s forced={forced} {u}'); time.sleep(2); return u
        time.sleep(1.5)
    check(tag + ' photo', False, f'none after {seconds}s, forced={forced}, url={pref("DAILY_WALLPAPER_URL")!r}')
    if not force: return photo(tag + ' forced', old, 45, True)
    return pref('DAILY_WALLPAPER_URL')


def set_theme(name):
    topic(AP); tap('Theme mode'); tap(name, scroll=False); time.sleep(1.5)


def daily():
    v = load(); a = launchables(); s = lambda x: ('string', x)
    for i, (n, p) in enumerate((('Settings', 'com.android.settings'), ('Clock', 'com.google.android.deskclock'), ('Calendar', 'com.google.android.calendar')), 1):
        if p in a: v |= {f'APP_NAME_{i}': s(n), f'APP_PACKAGE_{i}': s(p), f'APP_ACTIVITY_CLASS_NAME_{i}': s(a[p]), f'APP_USER_{i}': s('UserHandle{0}')}
    store(v); home(); look('stock')
    topic(AP); tap('Daily new wallpaper'); shot('daily-consent', dump=True); tap('Turn on', scroll=False); time.sleep(0.4); shot('daily-on'); home()
    global dark, light
    dark = photo('first dark', ''); look('dark'); jobs('daily')
    topic(AP); check('row on', vals().get('Daily new wallpaper') == 'On', vals()); tap('Daily new wallpaper'); time.sleep(0.6); shot('daily-sheet-on', dump=True); home()
    check('forced again', None, sh(f'cmd jobscheduler run -f {PKG} 1')); time.sleep(8); check('same day keeps the photo', pref('DAILY_WALLPAPER_URL') == dark, pref('DAILY_WALLPAPER_URL'))
    set_theme('Light'); shot('light-at-once'); home(1); shot('light-placeholder'); light = photo('light', dark); look('light')


def offline():
    check('offline', None, net(False)); check('forced offline', None, sh(f'cmd jobscheduler run -f {PKG} 1')); time.sleep(8)
    look('offline-same'); check('offline keeps the photo', pref('DAILY_WALLPAPER_URL') == light, pref('DAILY_WALLPAPER_URL'))
    set_theme('Dark'); home(1); look('offline-dark'); check('forced offline dark', None, sh(f'cmd jobscheduler run -f {PKG} 1')); time.sleep(8); look('offline-dark-forced'); jobs('offline')
    topic(HS); tap('Weather'); time.sleep(0.6); tap('Search city', exact=False); type_text('Tartu'); time.sleep(3); shot('weather-offline-search', dump=True); key('BACK'); key('BACK'); home()
    check('online', None, net(True)); photo('back online', light, 90); look('online-dark')


def start_daily():
    global dark, light
    topic(AP); tap('Daily new wallpaper'); tap('Turn on', scroll=False); home(); dark = photo('first dark', ''); light = ''


def natural():
    """Offline while the theme changes, then online again. Nothing is forced."""
    global light
    net(False); set_theme('Light'); home(1); shot('offline-light-home'); time.sleep(5); walls('offline light'); net(True); light = photo('light after coming back online', dark, 100); look('back-light')


def turn_off():
    topic(AP); tap('Daily new wallpaper'); time.sleep(0.5); tap('Turn off', scroll=False); time.sleep(1); shot('off-page'); check('rows after turning off', None, vals()); look('off-light'); jobs('off')


def sunrise():
    """The theme job turns the theme light in the morning while Home stays open."""
    start = time.time(); topic(AP); tap('Daily new wallpaper'); tap('Turn on', scroll=False); home(); time.sleep(6)
    topic(AP); tap('Theme mode'); tap('Automatic', scroll=False); time.sleep(0.6); shot('automatic', dump=True); tap('Sunrise/Sunset', scroll=False); time.sleep(1.5); home(); time.sleep(8); look('sunrise-night'); old = pref('DAILY_WALLPAPER_URL')
    sh('settings put global auto_time 0'); sh('date @$(( ($(date +%s) / 86400 + 1) * 86400 + 36000 )) >/dev/null'); time.sleep(3); check('morning', None, sh('date')); shot('morning-before-job'); jobs('morning')
    check('theme job', None, sh(f'cmd jobscheduler run -f {PKG} 2')); photo('morning', old, 60); time.sleep(4); shot('morning-live-home'); look('morning')


def follow_system():
    """Android's own dark mode switches while Home stays open."""
    topic(AP); tap('Theme mode'); tap('Automatic', scroll=False); tap('System', scroll=False); time.sleep(1); home(3)
    for mode, word in (('yes', 'dark'), ('no', 'light')):
        old = pref('DAILY_WALLPAPER_URL'); sh('cmd uimode night ' + mode); time.sleep(1.2); shot('system-' + word + '-at-once'); photo('system ' + word, old, 45); time.sleep(4); shot('system-' + word + '-live')


def widgets_old():
    """Three real widgets, the first removed again, the last on Home."""
    for w in ('old', 'old', 'shopping'): attempt(add_widget, w)
    v = load(); s = lambda x: ('string', x); ids = v['WIDGET_IDS'][1].split(','); prov = dict(p.split(':', 1) for p in v['WIDGET_PROVIDERS'][1].split(',')); keep = ids[1:]
    v |= dict(WIDGET_IDS=s(','.join(keep)), WIDGET_SPACE_IDS=s(','.join(keep[:-1])), WIDGET_PROVIDERS=s(','.join(f'{i}:{prov[i]}' for i in keep)), WIDGET_HEIGHTS=s(f'{keep[-1]}:120'), HOME_APPS_NUM=('int', '3'))
    store(v); home(3); shot('old-home', dump=True); page('old-widgets'); show('old phone')


def page(tag):
    home(); w, h = size(); hold((int(w * 0.94), int(h * 0.87))); tap('Widgets', scroll=False); time.sleep(1.8); shot(tag, dump=True); home()


def show(tag):
    p = load(); check(tag + ' widgets', None, json.dumps(dict(stored={k: p.get(k, (0, None))[1] for k in ('WIDGET_IDS', 'WIDGET_SPACE_IDS', 'WIDGET_PROVIDERS')},
          android=re.findall(r'id=(\d+)\s+hostId=HostId\{user:0, app:\d+, hostId:1024[^\n]*\n\s*provider=ProviderId\{[^\n]*?(Widget2?)\}', sh('dumpsys appwidget')), raw=[l.strip()[:150] for l in sh('dumpsys appwidget').split('\n') if 'id=' in l][:14])))


def new_counter():
    """A new phone numbers its widgets from the start: forget the numbers and restart Android."""
    log(adb('uninstall', PKG)); time.sleep(1); sh('setprop sys.boot_completed 0; stop; rm -f /data/system/users/0/appwidgets.xml; start', timeout=90)
    end = time.time() + 150
    while time.time() < end and sh('getprop sys.boot_completed') != '1': time.sleep(2)
    time.sleep(12); sh('input keyevent KEYCODE_WAKEUP; wm dismiss-keyguard'); say('restarted')


def widgets_new():
    log(sh(f'bmgr enable true; bmgr transport {LOCAL}')); sh("settings put secure backup_local_transport_parameters 'is_device_transfer=true'"); time.sleep(1)
    log(sh(f'bmgr init {LOCAL}', timeout=90)); time.sleep(4); rouse(); out = sh(f'bmgr backupnow {PKG}', timeout=180); check('backup', f'{PKG} with result: Success' in out, out)
    new_counter(); install(); out = sh(f'bmgr restore 1 {PKG}', timeout=180); time.sleep(3); check('restore', 'restoreFinished: 0' in out, out); show('before the first start')
    launch(); time.sleep(3); set_home(); home(3); shot('new-home', dump=True); page('new-widgets'); show('new phone')
    for i in (1, 2, 3):
        before = pref('WIDGET_IDS'); add_widget('old'); shot(f'added-{i}-home', dump=True); page(f'added-{i}-widgets'); show(f'after adding {i}')
        check(f'widget {i} was added to the list', pref('WIDGET_IDS') != before, f"{before} then {pref('WIDGET_IDS')}")


def list_blocked():
    """The list of photos cannot be reached, the photos can."""
    old = pref('DAILY_WALLPAPER_URL'); log(sh('iptables -I OUTPUT -d 185.199.108.0/22 -j REJECT; ip6tables -I OUTPUT -d 2606:50c0::/32 -j REJECT; iptables -L OUTPUT -n | head'))
    check('forced without the list', None, sh(f'cmd jobscheduler run -f {PKG} 1')); time.sleep(45); new = pref('DAILY_WALLPAPER_URL')
    check('no list keeps the photo of the day', new == old, f'{old} then {new}'); look('no-list'); sh('iptables -F OUTPUT; ip6tables -F OUTPUT')
    check('forced with the list', None, sh(f'cmd jobscheduler run -f {PKG} 1')); time.sleep(12); check('list back', None, pref('DAILY_WALLPAPER_URL'))


def weather():
    topic(HS); tap('Weather'); shot('weather-sheet', dump=True); tap('Search city', exact=False); type_text('Tartu'); time.sleep(4); shot('weather-results', dump=True)
    tap([x for x in tree() if x.pkg == PKG and x.text == 'Tartu' and x.cls == 'TextView'][0]); time.sleep(1); shot('weather-chosen'); home(5); shot('weather-home', dump=True)
    temp = lambda: [t for t in texts(pkg=PKG) if '°' in t]; stamp = lambda: {k: pref(k) for k in ('WEATHER_CACHED_TEMP', 'WEATHER_LAST_FETCHED', 'WEATHER_LAST_SUCCESS_MS')}
    check('temperature on Home', bool(temp()), temp()); sh('settings put global auto_time 0'); net(False)
    def later(minutes): sh(f'date @$(($(date +%s)+{minutes * 60})) >/dev/null'); time.sleep(1); away(); home(3)
    later(120); shot('weather-2h'); check('offline 2 h later', bool(temp()), dict(shown=temp(), stamp=stamp()))
    later(150); shot('weather-4h'); check('offline 4 h later', bool(temp()), dict(shown=temp(), stamp=stamp()))
    later(20 * 60); shot('weather-25h'); check('offline a day later', not temp(), dict(shown=temp(), stamp=stamp()))
    net(True); home(5); check('online at once', None, dict(shown=temp(), stamp=stamp())); shot('weather-online'); later(11); time.sleep(4); check('online 11 min later', bool(temp()), dict(shown=temp(), stamp=stamp())); shot('weather-online-later')


main({'files': [begin, export, bad_files, good_file, missing_good, big_valid], 'move': [begin, old_phone, move, new_phone, cloud], 'daily': [begin, daily, offline, weather], 'night': [begin, start_daily, natural, turn_off, sunrise, follow_system, list_blocked], 'swap': [begin, widgets_old, widgets_new]})
