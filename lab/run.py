from kit import *
from store import *


# ---------------------------------------------------------------- focus

def focus_normal():
    clock(2027, 1, 14, 8, 58, 40)
    setprefs(FOCUS_SCHEDULE='31,540,1020', FOCUS_SCHEDULE_ENABLED=True, FOCUS_SCHEDULE_SKIP_UNTIL=(0,))
    opens('normal 1 before the window', True)
    until(9, 0, 1); opens('normal 2 just after the start', False)
    check('normal status', None, focus_status('normal status'))
    clock(2027, 1, 14, 16, 59, 40); opens('normal 3 last minute', False)
    until(17, 0, 1); opens('normal 4 just after the end', True)
    clock(2027, 1, 16, 12, 0, 0); opens('normal 5 Saturday noon', True)
    check('Saturday status', None, focus_status())


def focus_night():
    setprefs(FOCUS_SCHEDULE='31,1320,420', FOCUS_SCHEDULE_ENABLED=True, FOCUS_SCHEDULE_SKIP_UNTIL=(0,))
    clock(2027, 1, 15, 22, 30); opens('night 1 Friday 22 30', False)
    check('night status', None, focus_status('night status'))
    clock(2027, 1, 16, 6, 59, 45); opens('night 2 Saturday 06 59', False)
    until(7, 0, 1); opens('night 3 Saturday 07 00', True)
    clock(2027, 1, 17, 23, 0); opens('night 4 Sunday 23 00', True)
    clock(2027, 1, 18, 6, 0); opens('night 5 Monday 06 00', True)
    clock(2027, 1, 18, 23, 0); opens('night 6 Monday 23 00', False)
    zone('Etc/GMT+6'); opens('night 7 same moment eight hours west', True)
    check('west status', None, f'{focus_status()} {seen()}')
    zone('Etc/GMT-10'); opens('night 8 same moment eight hours east', True)
    check('east status', None, f'{focus_status()} {seen()}')
    zone(TAL); opens('night 9 back in the first zone', False)


def focus_end_early():
    """End a scheduled run by hand, then see which later runs it still skips."""
    clock(2027, 1, 21, 23, 0)
    end_focus('end early')
    check('skip until', None, datetime.fromtimestamp(int(pref('FOCUS_SCHEDULE_SKIP_UNTIL') or 0) / 1000, ZoneInfo(TAL)))
    opens('early 1 ended by hand', True)
    clock(2027, 1, 20, 23, 0); opens('early 2 clock back one day', False)
    check('status after clock back', None, focus_status('early 2 menu'))
    clock(2027, 1, 22, 23, 0); opens('early 3 the next evening', False)


def end_focus(name):
    home(); home_menu(); tap('Focus', exact=False); time.sleep(0.8); shot(name + ' sheet', dump=True)
    tap('End focus'); time.sleep(6.5); shot(name + ' question', dump=True)
    tap('End focus'); time.sleep(1); home(); shot(name + ' done')


def focus_timer():
    setprefs(FOCUS_SCHEDULE_ENABLED=False, FOCUS_SCHEDULE_SKIP_UNTIL=(0,))
    clock(2027, 1, 23, 12, 0)
    home_menu(); tap('Focus for 25 min'); time.sleep(0.5); shot('timer started')
    opens('timer 1 started', False); check('timer status', None, focus_status('timer 1 menu'))
    zone('Etc/GMT+6'); check('timer status eight hours west', None, focus_status())
    zone(TAL); clock(2027, 1, 22, 12, 1); opens('timer 2 clock back one day', True)
    check('timer status after clock back', None, focus_status('timer 2 menu'))
    clock(2027, 1, 23, 12, 26, 30); opens('timer 3 after its end', True)
    check('timer status after its end', None, focus_status())


def focus_dst():
    """Tallinn skips 03:00-04:00 on 28 March 2027 and repeats 03:00-04:00 on 31 October."""
    setprefs(FOCUS_SCHEDULE='127,1320,420', FOCUS_SCHEDULE_ENABLED=True, FOCUS_SCHEDULE_SKIP_UNTIL=(0,))
    clock(2027, 3, 28, 2, 59, 30); check('spring before', None, f'{seen()} {focus_status()}')
    until(2, 59, 59); time.sleep(4); check('spring after, clock should say 4:00', seen()['time'] in ('4:00', '04:00'), f'{seen()} {focus_status("spring menu")}')
    clock(2027, 3, 28, 6, 59, 40); opens('spring 1 06 59', False); until(7, 0, 1); opens('spring 2 07 00', True)
    clock(2027, 10, 31, 3, 59, 40); check('autumn before', None, f'{seen()} {focus_status()}')
    time.sleep(22); check('autumn after, clock should say 3:00', seen()['time'] in ('3:00', '03:00'), f'{seen()} {focus_status("autumn menu")}')
    clock(2027, 10, 31, 6, 59, 40); opens('autumn 1 06 59', False); until(7, 0, 1); opens('autumn 2 07 00', True)


def focus_gap():
    """Windows that start or end inside the hour that the spring change skips."""
    setprefs(FOCUS_SCHEDULE='64,120,210', FOCUS_SCHEDULE_ENABLED=True, FOCUS_SCHEDULE_SKIP_UNTIL=(0,))
    clock(2027, 3, 28, 2, 30); opens('gap 1 02 30', False); check('gap status', None, focus_status('gap menu'))
    clock(2027, 3, 28, 4, 0, 5); opens('gap 2 04 00', True)
    home_menu(); tap('Settings'); tap('Calm', exact=False); tap('Focus mode', exact=False); tap('Schedule', exact=False); shot('gap window text'); check('gap window text', None, texts(pkg=PKG)); home()
    clock(2027, 10, 31, 3, 15); opens('repeated hour 1, first 03 15', False); check('repeated status', None, focus_status())
    clock(2027, 10, 31, 3, 40); opens('repeated hour 2, first 03 40', True); clock(2027, 10, 31, 3, 15, fold=1); opens('repeated hour 3, second 03 15', False)


def focus_ui():
    """Make a window by hand, in both hour formats."""
    setprefs(FOCUS_SCHEDULE='', FOCUS_SCHEDULE_ENABLED=False)
    clock(2027, 1, 14, 12, 0)
    for fmt in (12, 24):
        sh(f'settings put system time_12_24 {fmt}'); time.sleep(1); home(); shot(f'h{fmt} home'); check(f'h{fmt} home', None, seen())
        home_menu(); tap('Settings'); tap('Calm', exact=False); tap('Focus mode', exact=False); shot(f'h{fmt} focus sheet')
        tap('Schedule', exact=False); shot(f'h{fmt} schedule', dump=True)
        if fmt == 12:
            tap('Add window'); shot('days', dump=True)
            for d in ('Sat', 'Sun'): tap(d)
            shot('days weekdays'); tap('OK'); shot('start picker', dump=True); tap('OK'); shot('end picker'); tap('OK')
            shot('window listed', dump=True); check('window text', None, texts(pkg=PKG))
            tap('Save'); time.sleep(0.8); shot('saved'); check('stored window', pref('FOCUS_SCHEDULE') == '31,540,1020', pref('FOCUS_SCHEDULE'))
            home(); opens('h12 blocked toast', False); check('h12 status', None, focus_status('h12 menu'))
            setprefs(FOCUS_SCHEDULE_SKIP_UNTIL=(2000000000000,))
        else: check('window text 24', None, texts(pkg=PKG))
        home()


# ---------------------------------------------------------------- reboot

def reboot_inside():
    """The emulator goes back to UTC and the real time at boot, so use both from the start."""
    zone('Etc/UTC'); set_epoch(time.time()); sh(f'pm grant {PKG} android.permission.WRITE_SECURE_SETTINGS')
    now = local(); b = now + timedelta(minutes=6 if LEG.get('timed') else 7); kind = 'timer' if LEG.get('timed') else 'window'
    if LEG.get('timed'): setprefs(FOCUS_MODE_ENABLED=True, FOCUS_MODE_END_TIME=(int(b.timestamp() * 1000),), GRAYSCALE_ON_FOCUS=True)
    else:
        b = b.replace(second=0); a = now + timedelta(minutes=25); y = now - timedelta(days=1)  # began yesterday, later than the time now
        setprefs(FOCUS_SCHEDULE=f'{1 << y.weekday()},{a.hour * 60 + a.minute},{b.hour * 60 + b.minute}', FOCUS_SCHEDULE_ENABLED=True,
                 FOCUS_SCHEDULE_SKIP_UNTIL=(0,), GRAYSCALE_ON_FOCUS=True)
    check(kind, None, f'{pref("FOCUS_SCHEDULE")} now {now:%a %H:%M:%S} ends {b:%H:%M:%S}')
    opens(f'reboot 1 {kind} before', False); check('before', None, focus_status('reboot before'))
    check('gray before', gray().endswith('1'), gray()); check('jobs before', None, jobs())
    adb('reboot'); time.sleep(8); adb('wait-for-device', timeout=240)
    end = time.time() + 240
    while time.time() < end and sh('getprop sys.boot_completed') != '1': time.sleep(1)
    time.sleep(6); root(); say('booted', local())
    sh('input keyevent KEYCODE_WAKEUP; wm dismiss-keyguard; svc power stayon true; settings put global hide_error_dialogs 1')
    time.sleep(6); shot('after boot'); check('Parem is Home after the boot', PKG in front(), front())
    check('zone and clock kept', sh('getprop persist.sys.timezone') == 'Etc/UTC' and abs(epoch() - time.time()) < 60, f'{sh("getprop persist.sys.timezone")} {epoch() - time.time()}')
    wait('Clock', 30); opens(f'reboot 2 {kind} after', False); check('after', None, focus_status('reboot after'))
    check('gray after', gray().endswith('1'), gray()); check('jobs after', None, jobs())
    sh('am start -W -a android.settings.SETTINGS'); left = (b - local()).total_seconds(); say('seconds left', left)
    time.sleep(max(0, left)); end = time.time() + 900; late = None
    while time.time() < end and late is None:
        if gray().endswith('0'): late = (local() - b).total_seconds()
        else: time.sleep(10)
    check('colour came back while away', late is not None and late < 90, f'{late} s late, {gray()} {local():%H:%M:%S} {jobs()}')
    shot('after the end, away'); home(); opens(f'reboot 3 {kind} over', True); check('gray at the end', gray().endswith('0'), gray())


def reuse():
    """Screen time across a reboot, with an app open when the phone goes down."""
    zone('Etc/UTC'); set_epoch(time.time()); home()
    opens('use 1', True, back=False); time.sleep(128); home(); time.sleep(3); a = seen(); check('two minutes used', (minutes(a['usage']) or 0) >= 2, a)
    opens('use 2', True, back=False); time.sleep(70); sh('sync'); reboot(); say('booted', local())
    home(); time.sleep(4); b = seen(); shot('after the reboot'); events('reboot'); check('three minutes after the reboot', (minutes(b['usage']) or 0) >= 3, f'{a} {b}'); graph('graph after the reboot')
    check('stored total', None, f'{pref("CACHED_USAGE_STATS")} {pref("SCREEN_TIME_LAST_UPDATED")}')


def reboot():
    """Android's own restart, which saves its usage log. adb reboot does not."""
    try: adb('shell', 'svc power reboot', timeout=25)
    except subprocess.TimeoutExpired: pass
    for _ in range(40):
        if 'device' not in adb('get-state'): break
        time.sleep(1)
    time.sleep(6); adb('wait-for-device', timeout=240); end = time.time() + 240
    while time.time() < end and sh('getprop sys.boot_completed') != '1': time.sleep(1)
    time.sleep(6); root(); sh('input keyevent KEYCODE_WAKEUP; wm dismiss-keyguard; svc power stayon true; settings put global hide_error_dialogs 1'); time.sleep(8)


def theme_ui():
    """Choose the schedule by hand with the 12-hour clock."""
    setprefs(THEME_SCHEDULE_MODE=0, APP_THEME=2, THEME_LIGHT_TIME=None, THEME_DARK_TIME=None); sh('settings put system time_12_24 12'); clock(2027, 1, 15, 12, 0); home()
    home_menu(); tap('Settings'); tap('Appearance', exact=False); tap('Theme mode', exact=False); shot('theme sheet'); tap('Automatic', exact=False); shot('automatic'); tap('Scheduled')
    time.sleep(0.6); shot('light from', dump=True); tap('OK'); time.sleep(0.6); shot('dark from'); tap('OK'); time.sleep(1.2); shot('scheduled by hand')
    check('schedule stored', pref('THEME_SCHEDULE_MODE') == '1' and pref('APP_THEME') == '1', f'{pref("THEME_SCHEDULE_MODE")} {pref("THEME_LIGHT_TIME")} {pref("THEME_DARK_TIME")} {pref("APP_THEME")} {texts(pkg=PKG)[:12]}')
    clock(2027, 1, 15, 19, 1); time.sleep(2); shot('Settings open at 19 01'); home(); look('by hand 1 19 01', True); sh('settings put system time_12_24 24')


def gray_end():
    """How long the screen stays gray after a scheduled Focus ends while another app is open."""
    sh(f'pm grant {PKG} android.permission.WRITE_SECURE_SETTINGS'); sh('dumpsys battery unplug')
    now = local(); b = (now + timedelta(seconds=150)).replace(second=0); a = b - timedelta(hours=1)
    setprefs(FOCUS_SCHEDULE=f'127,{a.hour * 60 + a.minute},{b.hour * 60 + b.minute}', FOCUS_SCHEDULE_ENABLED=True, FOCUS_SCHEDULE_SKIP_UNTIL=(0,), GRAYSCALE_ON_FOCUS=True)
    check('gray during Focus', gray().endswith('1'), f'{gray()} {local():%H:%M:%S} ends {b:%H:%M}'); shot('gray during Focus')
    sh('am start -W -a android.settings.SETTINGS'); time.sleep(max(0, (b - local()).total_seconds()))
    end = time.time() + LEG.get('wait', 5) * 60; late = None; noted = False
    while time.time() < end:
        if gray().endswith('0'): late = (local() - b).total_seconds(); break
        if not noted and local() > b + timedelta(seconds=60):
            noted = True; shot('one minute after the end'); raw = sh('dumpsys jobscheduler'); (OUT / 'jobscheduler.txt').write_text(raw)
            i = raw.find('JOB #', raw.find(f'/3: ') - 40) if '/3: ' in raw else -1; check('job one minute after the end', None, re.sub(r'\s+', ' ', raw[i:i + 3500]) if i > 0 else 'no job')
        time.sleep(10)
    check('colour is back within a minute of the end', late is not None and late < 60, f'{"%.0f s late" % late if late is not None else "still gray after %s min" % LEG.get("wait", 5)}')
    if late is None: home(); time.sleep(2); check('colour after going Home', gray().endswith('0'), gray())
    sh('dumpsys battery reset')


def gray(): return 'mode ' + sh('settings get secure accessibility_display_daltonizer') + ' on ' + sh('settings get secure accessibility_display_daltonizer_enabled').replace('null', '0')


def jobs():
    r = sh(f'dumpsys jobscheduler | grep -A40 "JOB #.*{PKG}" | grep -E "JOB #|Minimum latency|PERIODIC|Run time|Ready"'); return r[:900]


# ---------------------------------------------------------------- theme

def look(name, dark=None):
    """The page colour of a sheet follows the theme."""
    home(); s = seen(); home_menu(); shot(name + ' menu')
    adb('shell', 'screencap -p /data/local/tmp/s.png'); raw = adb('exec-out', 'screencap', binary=True)
    w, h = int.from_bytes(raw[:4], 'little'), int.from_bytes(raw[4:8], 'little'); o = len(raw) - w * h * 4
    p = raw[o + (int(h * .93) * w + 12) * 4:][:3]; lum = sum(p) / 3; key('BACK'); home(); shot(name)
    got = lum < 128
    return check(name, None if dark is None else got == dark, f'{"dark" if got else "light"} {tuple(p)} {local():%a %d %b %H:%M:%S} pref {pref("APP_THEME")} {s}')


def theme_times():
    clock(2027, 1, 14, 18, 58, 0)
    setprefs(THEME_SCHEDULE_MODE=1, THEME_LIGHT_TIME='07:00', THEME_DARK_TIME='19:00', APP_THEME=1)
    look('theme 1 18 58', False)
    sh('am start -W -a android.settings.SETTINGS'); clock(2027, 1, 14, 19, 0, 2); look('theme 2 19 00 back from an app', True)
    clock(2027, 1, 15, 6, 59, 0); look('theme 3 06 59', True)
    clock(2027, 1, 15, 6, 59, 40); until(7, 0, 4); shot('theme 4 on Home at 07 00')
    check('theme while Home stays open', None, f'pref {pref("APP_THEME")} {seen()}'); look('theme 5 07 00 after Home', False)
    clock(2027, 1, 15, 12, 0); zone('Etc/GMT-10'); look('theme 6 eight hours east 20 00', True)
    zone('Etc/GMT+6'); look('theme 7 eight hours west 04 00', True); zone(TAL); look('theme 8 back at noon', False)
    clock(2027, 1, 14, 21, 0); look('theme 9 clock back to the evening before', True)


def theme_job():
    clock(2027, 1, 15, 12, 0); look('job 1 noon', False)
    sh('am start -W -a android.settings.SETTINGS'); time.sleep(1); check('jobs', None, jobs()); clock(2027, 1, 15, 20, 0)
    r = sh(f'cmd jobscheduler run -f {PKG} 2'); time.sleep(3); check('theme job switched in the back', pref('APP_THEME') == '2', f'{r} pref {pref("APP_THEME")}')
    look('job 2 after', True)


def theme_sun():
    """Sun times at Tallinn's coordinates over both clock changes."""
    setprefs(THEME_SCHEDULE_MODE=2, WEATHER_LAT='59.45', WEATHER_LNG='24.75', APP_THEME=1)
    # Sunrise/sunset: 27 Mar about 05:57/18:47 (UTC+2), 28 Mar about 06:54/19:50 (UTC+3), 30 Oct 08:12/17:27 (+3), 31 Oct 07:15/16:25 (+2)
    for i, (d, dark) in enumerate([((2027, 3, 27, 6, 20), False), ((2027, 3, 28, 6, 20), True), ((2027, 3, 28, 19, 20), False), ((2027, 3, 28, 20, 20), True),
                                   ((2027, 10, 30, 17, 5), False), ((2027, 10, 31, 17, 5), True), ((2027, 10, 31, 8, 10), False)]):
        clock(*d); look(f'sun {i + 1} {d[1]}-{d[2]} {d[3]}h{d[4]}', dark)


def theme_newyork():
    zone(NY); setprefs(THEME_SCHEDULE_MODE=1, THEME_LIGHT_TIME='02:30', THEME_DARK_TIME='01:30', APP_THEME=2)
    clock(2027, 3, 14, 1, 59, 40); check('NY spring before', None, seen()); time.sleep(24)
    check('NY spring, clock should say 3:00', seen()['time'] in ('3:00', '03:00'), seen()); look('NY spring after', False)
    clock(2027, 11, 7, 1, 59, 40); check('NY autumn before', None, seen()); time.sleep(24)
    check('NY autumn, clock should say 1:00', seen()['time'] in ('1:00', '01:00'), seen()); look('NY autumn after')
    zone(TAL)


def hours():
    clock(2027, 1, 15, 0, 5)
    for f in (12, 24):
        for h in (0, 12, 21):
            clock(2027, 1, 15, h, 5)
            if h == 12: home()
            sh(f'settings put system time_12_24 {f}'); time.sleep(1.2); check(f'{f} h at {h}:05', None, seen())
            if h == 21: shot(f'hours {f}')


# ---------------------------------------------------------------- screen time

def events(tag):
    """Android's own log for the clock app, to compare with."""
    raw = sh(f'dumpsys usagestats {STATE["app"]}'); (OUT / f'usage-{tag}.txt').write_text(raw)
    e = [l.strip() for l in raw.split('\n') if 'type=ACTIVITY_' in l or 'type=DEVICE' in l or 'MOVE_TO' in l]
    say(tag, '\n'.join(e[-12:]))


def graph(name, close=True, real=False):
    """Open the 7-day sheet from Home and read every day."""
    home(); n = next((x for x in tree() if x.desc.startswith('Screen time today')), None)
    if not n: check(name + ': no screen time on Home', None, seen()); return []
    tap(n); time.sleep(2.5); nodes = tree(); shot(name)
    days = [x.desc for x in nodes if x.pkg == PKG and re.search(r', .*(minute|hour)', x.desc)]
    rest = [x.text for x in nodes if x.pkg == PKG and x.text]
    check(name + (' text' if real else ''), None, f'{days} | {rest}')
    if close: key('BACK'); home()
    return days


def store(tag):
    sh('dumpsys usagestats flush'); sh('rm -rf /data/local/tmp/us; cp -r /data/system/usagestats/0 /data/local/tmp/us; chmod -R 777 /data/local/tmp/us')
    d = OUT / ('store-' + tag); adb('pull', '/data/local/tmp/us', str(d)); say(sh('ls -laR /data/system/usagestats | head -60'))


def usage_midnight():
    clock(2027, 1, 14, 23, 56, 0); home(); time.sleep(2); shot('first day'); check('first day', None, seen()); graph('first graph')
    clock(2027, 1, 14, 23, 57, 50); opens('open before midnight', True, back=False)
    until(0, 1, 10); home(); time.sleep(3); shot('after midnight', dump=True); s = seen()
    check('Home counts only the part after midnight', minutes(s['usage']) == 1, s); events('midnight'); graph('graph after midnight')
    swipe(0.5, 0.8, 0.5, 0.3); time.sleep(1.5); shot('drawer after midnight', dump=True); check('app rows', None, texts(pkg=PKG)[:14]); home()


def fresh_log():
    """Android 16 moves its usage log twice after a jump of more than a day, so start a new log at the new date."""
    clock(2027, 1, 14, 23, 55, 20); sh('appops write-settings; setprop sys.boot_completed 0; stop'); time.sleep(3)
    sh('rm -rf /data/system_ce/0/usagestats/*'); sh('start'); up()


def usage_day_change_on_home():
    clock(2027, 1, 15, 23, *((56, 0) if API >= 35 else (59, 35))); home(); time.sleep(2); check('before the day changes', None, seen()); shot('before the day changes')
    until(0, 0, 6); s = seen(); shot('day changed on Home'); check('Home starts at zero', minutes(s['usage']) == 0 and 'Sat' in s['date'], s)
    graph('graph on the new day'); store('after')


def usage_steps():
    base = epoch(); before = graph('steps 1 start')
    set_epoch(epoch() - 86400); home(); time.sleep(2); check('steps back one day', None, seen()); back = graph('steps 2 back one day')
    set_epoch(epoch() + 2 * 86400); home(); time.sleep(2); check('steps forward two days', None, seen()); graph('steps 3 one day ahead')
    set_epoch(epoch() - 86400); home(); time.sleep(2); again = graph('steps 4 back at the start')
    setprefs(X_LAB=1); time.sleep(2); fresh = graph('steps 5 same day, new process')
    check('same days after a restart of Parem', again == fresh, f'{again}\n{fresh}')


def usage_zones():
    opens('some use', True, back=False); time.sleep(65); home(); time.sleep(2); a = graph('zone 1 Tallinn')
    for i, z in enumerate(['Etc/GMT-10', 'Etc/GMT+6', TAL]):
        zone(z); time.sleep(2); s = seen(); shot(f'zone {i + 2}'); check(f'zone {z}', None, f'{local()} {s}'); graph(f'zone {i + 2} graph')


def week():
    """A finished week with sessions over midnight and over a clock change."""
    z = LEG.get('zone', TAL); zone(z); y, m, d = LEG['today']; clock(y, m, d, 12, 5)
    opens('real use of Clock', True); sh('am start -W -a android.settings.SETTINGS'); time.sleep(2); home()
    today = datetime(y, m, d); at = lambda back, h, mi=0: int((today - timedelta(days=back) + timedelta(hours=h, minutes=mi)).replace(tzinfo=ZoneInfo(z)).timestamp())
    S = [('A', at(k, 10), at(k, 12)) for k in range(7, 14)]
    S += [('A', at(6, 9), at(6, 12)), ('B', at(5, 9), at(5, 10)), ('A', at(4, 22, 30), at(3, 5)), ('B', at(2, 18), at(2, 18, 0) + 30),
          ('A', at(1, 23), at(0, 1, 30)), ('B', at(0, 9), at(0, 9, 45))]
    if not rewrite(S): return
    STATE['S'] = S; shot('week home'); check('week home', None, seen()); compare('week in its own zone')
    n = next((x for x in graph_open('week sheet') if x.desc.startswith('Sun')), None)
    if n: tap(n); time.sleep(0.8); shot('week Sunday'); check('Sunday list', None, texts(pkg=PKG)[-6:])
    key('BACK'); home()


def graph_open(name):
    home(); n = next((x for x in tree() if x.desc.startswith('Screen time today')), None)
    if not n: check(name + ': no screen time on Home', False, seen()); return []
    tap(n); time.sleep(3); nodes = [x for x in tree() if x.pkg == PKG]; shot(name); check(name, None, [x.text for x in nodes if x.text]); return nodes


def compare(name):
    s = seen(); nodes = graph_open(name); key('BACK'); home(); now = epoch(); today = local(now)
    got = [x.desc for x in nodes if re.search(r', .*(minute|hour)', x.desc)]; want = []
    for back in range(6, -1, -1):
        d = (today - timedelta(days=back)).replace(tzinfo=None, hour=0, minute=0, second=0); want.append(sum(expected(STATE['S'], d, now).values()) // 60)
    num = lambda t: int((re.search(r'(\d+) hour', t) or [0, 0])[1]) * 60 + int((re.search(r'(?<!under )(\d+) minute', t) or [0, 0])[1])
    have = [num(t) for t in got]; ok = len(have) == 7 and all(abs(a - b) <= 2 for a, b in zip(have, want))
    check(name + ' is right', ok, f'{got} want {want}'); check(name + ' Home total', abs((minutes(s['usage']) or 0) - want[-1]) <= 2, f'{s} want {want[-1]}')


def week_zones():
    first = STATE['zone']
    for z in ('Etc/GMT-10', 'Etc/GMT+6', first): zone(z); time.sleep(2); compare('week in ' + z)


def total_is(name):
    now = epoch(); d = local(now).replace(tzinfo=None, hour=0, minute=0, second=0); want = sum(expected(STATE['S'], d, now).values()) // 60; s = seen()
    check(name, abs((minutes(s['usage']) or 0) - want) <= 2, f'{s} want {want} min in {STATE["zone"]}')


def week_zone_change():
    """The same journey west with Home open, long after and just after Parem last counted."""
    first = STATE['zone']; west = LEG['west']
    home(); time.sleep(70); zone(west); time.sleep(6); total_is('late 1 Home, last count over a minute old'); compare('late 2 graph')
    away(); time.sleep(65); home(); time.sleep(4); total_is('soon 0 fresh count')
    zone(first); time.sleep(6); total_is('soon 1 Home, last count seconds old'); shot('soon 1 Home'); compare('soon 2 graph')
    time.sleep(100); total_is('soon 3 two minutes later, Home never left'); shot('soon 3 Home'); away(); home(); time.sleep(4); total_is('soon 4 after leaving and coming back')


def week_limit():
    setprefs(BAD_HABIT_APPS=f'{STATE["app"]}=60', APP_DRAWER_SORT_BY_USAGE=True); time.sleep(3)
    swipe(0.5, 0.8, 0.5, 0.3); time.sleep(1.5); shot('sorted drawer'); check('sorted drawer', None, texts(pkg=PKG)[:14])
    away(); revoke(); key('BACK'); time.sleep(1.5); shot('drawer after revoking'); check('drawer after revoking', None, f'{front()} {texts(pkg=PKG)[:14]}'); allow(); home()
    time.sleep(2); opens('over the limit', False); time.sleep(0.8); shot('limit warning', dump=True); check('limit warning', None, texts(pkg=PKG)[:8]); revoke()
    tap('Open anyway'); time.sleep(1); shot('open anyway after revoking'); check('open anyway after revoking', None, front()); home()
    opens('limited app without access', False); time.sleep(1); shot('no access'); check('no access sheet', None, texts(pkg=PKG)[:8]); key('BACK'); home()
    home_menu(); tap('Settings'); tap('Calm', exact=False); tap('App limits', exact=False); time.sleep(1); shot('limits without access'); check('limits without access', None, texts(pkg=PKG)[-6:]); allow(); home()


def revoke(): sh(f'appops set {PKG} GET_USAGE_STATS ignore'); time.sleep(0.5)
def allow(): sh(f'appops set {PKG} GET_USAGE_STATS allow'); time.sleep(0.5)
def away(): sh('am start -W -a android.settings.SETTINGS'); time.sleep(1)


def usage_revoke():
    home(); check('granted', None, seen()); away(); revoke(); home(); time.sleep(1.5); shot('revoked Home'); check('Home hides the total', seen()['usage'] is None, seen())
    away(); allow(); home(); time.sleep(3); check('total is back', seen()['usage'] is not None, seen())
    graph('revoke sheet open', close=False); away(); revoke(); sh('am start -W -a android.settings.SETTINGS')
    sh(f'am start -n {PKG}/{ACTIVITY} -a android.intent.action.MAIN -c android.intent.category.LAUNCHER'); time.sleep(2)
    shot('back to a revoked sheet', dump=True); check('sheet is closed', not find('Top apps this week'), texts(pkg=PKG)[:12])
    home(); allow(); home(); graph('revoke sheet in front', close=False); revoke()
    w, h = size(); tap((w // 2, int(h * 0.55))); time.sleep(1); shot('tap a day after revoking'); check('after a tap', None, texts(pkg=PKG)[:12])
    allow(); home()
    setprefs(BAD_HABIT_APPS=f'{STATE["app"]}=15', APP_DRAWER_SORT_BY_USAGE=True); time.sleep(3)
    swipe(0.5, 0.8, 0.5, 0.3); time.sleep(1.5); shot('sorted drawer'); check('sorted drawer', None, texts(pkg=PKG)[:14]); revoke(); away()
    sh(f'am start -n {PKG}/{ACTIVITY} -a android.intent.action.MAIN -c android.intent.category.LAUNCHER'); time.sleep(2)
    shot('drawer after revoking'); check('drawer after revoking', None, texts(pkg=PKG)[:14]); home()
    opens('limited app without access', False); check('limit sheet', None, texts(pkg=PKG)[:12]); key('BACK')
    home(); home_menu(); tap('Settings'); tap('Calm', exact=False); time.sleep(0.8); shot('Calm without access'); check('Calm rows', None, texts(pkg=PKG)[:20])
    tap('App limits', exact=False); time.sleep(1); shot('limits without access'); check('limits', None, texts(pkg=PKG)[:14]); allow(); home()


# ---------------------------------------------------------------- retest: Focus lengths
STEPS = {25: (), 60: ('1 hour',), 120: ('1 hour', '2 hours')}
END = 'FOCUS_MODE_END_TIME'


def menu():
    for _ in range(4):
        home(); home_menu()
        if wait('Settings', 2): return
        key('BACK')


def focus_sheet():
    menu(); tap('Settings'); tap('Calm', exact=False); time.sleep(0.4); tap('Focus mode', exact=False); time.sleep(0.6)


def start_focus(mins, name=''):
    """Through Settings › Calm › Focus mode › Start…, as a person does."""
    focus_sheet(); tap('Start…', scroll=False); time.sleep(0.8)
    for s in STEPS[mins]: tap(s, scroll=False); time.sleep(0.6)
    if name: shot(name)
    t = epoch(); tap('Enable', scroll=False); time.sleep(1); end = int(pref(END) or 0) // 1000
    check(f'{mins} minutes started', abs(end - t - mins * 60) < 6 and pref('FOCUS_MODE_ENABLED') == 'true', f'{end - t} s, wanted {mins * 60}'); home(); return end


def durations():
    clock(2027, 1, 20, 8, 0)
    for mins in (25, 60, 120):
        end = start_focus(mins, f'choose {mins}'); opens(f'{mins} min: blocked at the start', False); check(f'{mins} min: status', None, focus_status(f'{mins} min menu'))
        set_epoch(end - mins * 30); opens(f'{mins} min: blocked half way', False)
        set_epoch(end - 22); opens(f'{mins} min: blocked near the end', False); check(f'{mins} min: status near the end', None, focus_status())
        time.sleep(max(0, end + 1 - epoch())); opens(f'{mins} min: open after the end', True); check(f'{mins} min: stored state', None, f'{pref("FOCUS_MODE_ENABLED")} {pref(END)}')


def steps_back():
    r"""What a changed clock does to a running session. A step of an hour can end only a session of two hours."""
    want = {(25, 3600): True, (60, 3600): True, (120, 120): True, (25, 86400): False, (60, 86400): False, (120, 86400): False}
    for mins, step in ((25, 3600), (60, 3600), (120, 3600), (120, 120), (25, 86400), (60, 86400), (120, 86400)):
        clock(2027, 1, 21, 12, 0); start_focus(mins); t = epoch(); set_epoch(t - step); name = f'{mins} min, clock back {step // 60} min'
        on = not opens(name, not want.get((mins, step), True)); check(name + ': status', None, f'on {on}, {focus_status(name)}, enabled {pref("FOCUS_MODE_ENABLED")}')
        set_epoch(t + 60); on = not opens(name + ', then right again', not want.get((mins, step), True)); check(name + ': status when right again', None, f'on {on}, {focus_status()}')
        setprefs(FOCUS_MODE_ENABLED=False)


def zone_moves():
    clock(2027, 1, 21, 12, 0); end = start_focus(60)
    for z in ('Etc/GMT+6', 'Etc/GMT-10', NY, TAL): zone(z); time.sleep(1); opens(f'60 min in {z}', False); check(f'60 min status in {z}', None, f'{(end - epoch()) // 60} min left, {focus_status()} {seen()}')
    set_epoch(end + 1); opens('60 min over after the journeys', True)


def schedule_steps():
    """A window from 9 to 17 on every day, with the clock moved while it runs."""
    clock(2027, 1, 21, 12, 0); setprefs(FOCUS_MODE_ENABLED=False, FOCUS_SCHEDULE='127,540,1020', FOCUS_SCHEDULE_ENABLED=True, FOCUS_SCHEDULE_SKIP_UNTIL=(0,)); opens('window at 12 00', False)
    t = epoch(); set_epoch(t - 3600); opens('window, clock back 1 h', False); check('window status', None, focus_status()); set_epoch(t - 86400); opens('window, clock back 1 day', False); set_epoch(t); opens('window, right again', False)
    zone(NY); opens('window, now 05 00 in New York', True); zone(TAL); opens('window, back in Tallinn', False)
    clock(2027, 1, 21, 16, 59, 35); opens('window, last minute', False); until(17, 0, 1); opens('window over', True); setprefs(FOCUS_SCHEDULE_ENABLED=False)


# ---------------------------------------------------------------- retest: midnight
DUO = 'lab.duo'


def duo_ready():
    install(build('lab-duo.apk')); setprefs(BAD_HABIT_APPS=f'{DUO}=60', APP_DRAWER_SORT_BY_USAGE=True); home(); graph('first day graph', real=True)


def floor(s): return int(max(0, s) // 60)


def over_midnight(name, second=None, finish=False, first=False):
    """Lab Duo from 23:57:30 to 00:02:30; its second screen opens after this many seconds."""
    if not first or API < 35: d = local(); clock(d.year, d.month, d.day, 23, 56, 50) if first or d.hour < 23 else None
    if not first: adb('uninstall', DUO); install(build('lab-duo.apk')); time.sleep(3)  # its earlier time leaves Android's log
    home(); until(23, 57, 30); a = epoch()
    sh(f'am start -S -W -n {DUO}/lab.Main' + (f' --ei second {second}' if second is not None else '') + (' --ez finish true' if finish else '')); time.sleep(3); shot(name + ' open')
    until(0, 2, 30); f = front(); b = epoch(); home(); time.sleep(3); s = seen(); shot(name + ' Home', dump=True); mid = midnight(local(b).replace(tzinfo=None)); y, t = mid - a, b - mid
    check(name + ': the app stayed open', DUO in f, f); events(re.sub(r'\W+', '-', name)); raw = sh(f'dumpsys usagestats {DUO}'); (OUT / (re.sub(r'\W+', '-', name) + '.txt')).write_text(raw)
    check(name + ': Home', minutes(s['usage']) in (floor(t), floor(t + 8)), f'{s} real {t} s')
    swipe(0.5, 0.8, 0.5, 0.3); time.sleep(1.5); r = next((x for x in texts(pkg=PKG) if x.startswith('Lab Duo') and ' · ' in x), None); shot(name + ' app list'); check(name + ': row in the app list', bool(r) and minutes(r.split(' · ')[-1]) == floor(t), f'{r} real {t} s'); home()
    home_menu(); tap('Settings'); tap('Calm', exact=False); tap('App limits', exact=False); time.sleep(1); l = [x for x in texts(pkg=PKG) if 'Duo' in x]; check(name + ': App limits row', None, l); shot(name + ' limits'); home()
    days = graph(name + ': graph', real=True); num = lambda x: int((re.search(r'(\d+) hour', x) or [0, 0])[1]) * 60 + int((re.search(r'(?<!under )(\d+) minute', x) or [0, 0])[1])
    got = [num(x) for x in days[-2:]]; check(name + ': graph', len(got) == 2 and got[0] in (floor(y), floor(y + 40)) and got[1] in (floor(t), floor(t + 8)), f'{days[-2:]} real {y} s and {t} s')


def spans():
    if API >= 35: fresh_log(); setprefs(X_LAB=1); home()
    else: clock(2027, 1, 14, 23, 56, 20)
    kinds = {'second screen at 23 58 30': dict(second=60), 'second screen at 23 59 59': dict(second=149), 'first screen closes at 23 59 30': dict(second=120, finish=True), 'one screen': {}}
    for i, k in enumerate(LEG['spans']): over_midnight(k, first=i == 0, **kinds[k])


# ---------------------------------------------------------------- retest: the graph with large text, and an update
def dp360(): sh('wm size 1080x2340; wm density 480'); time.sleep(3)


def graph_fonts():
    dp360()
    for f in (1.0, 1.3, 1.5, 2.0):
        sh(f'settings put system font_scale {f}'); time.sleep(3); home(); time.sleep(1); n = next((x for x in tree() if x.desc.startswith('Screen time today')), None)
        shot(f'Home font {f}'); tap(n); time.sleep(3); shot(f'graph font {f}', dump=True); swipe(0.5, 0.7, 0.5, 0.3); shot(f'graph font {f} scrolled'); key('BACK'); home()
    sh('settings put system font_scale 1.0; wm size reset; wm density reset'); time.sleep(2)


def day_list(name):
    s = seen(); nodes = graph_open(name); key('BACK'); home(); return s['usage'], [x.desc for x in nodes if re.search(r', .*(minute|hour)', x.desc)], [x.text for x in nodes if x.text][:14]


def update():
    """7.1.3 with a week of use and Focus running, then the new build over it."""
    week(); old = day_list('7.1.3 graph'); check('7.1.3 numbers', None, old); sh(f'pm grant {PKG} android.permission.WRITE_SECURE_SETTINGS'); setprefs(GRAYSCALE_ON_FOCUS=True)
    end = start_focus(60, '7.1.3 choose'); opens('7.1.3 blocked', False); check('7.1.3 gray', gray().endswith('1'), gray()); keep = {k: pref(k) for k in (END, 'FOCUS_MODE_ENABLED', 'CACHED_USAGE_STATS', 'SCREEN_TIME_LAST_UPDATED')}
    away(); r = adb('install', '-r', '-d', build('new.apk'), timeout=180); check('updated', 'Success' in r, r); time.sleep(3); check('gray right after the update', gray().endswith('1'), f'{gray()} {front()}'); home(); time.sleep(4); shot('new Home'); s = seen()
    check('Focus kept its end', pref(END) == keep[END] and pref('FOCUS_MODE_ENABLED') == 'true', f'{pref(END)} was {keep[END]}'); opens('new blocked', False); check('new status', None, focus_status('new menu')); check('gray in the new build', gray().endswith('1'), gray())
    new = day_list('new graph'); check('Home total after the update', None, f'{old[0]} -> {new[0]} {s}'); compare('week after the update'); check('earlier days kept', len(new[1]) == 7, f'{old[1]}\n{new[1]}\n{new[2]}')
    away(); set_epoch(end - 20); check('still gray near the end', gray().endswith('1'), gray()); opens('new blocked near the end', False); time.sleep(max(0, end + 2 - epoch())); time.sleep(3); opens('open after the end', True); check('color after the end', gray().endswith('0'), gray())


def hold():
    """The whole session in real time, with another app in front most of the time."""
    mins = LEG['mins']; sh(f'pm grant {PKG} android.permission.WRITE_SECURE_SETTINGS'); setprefs(GRAYSCALE_ON_FOCUS=True); zone('Etc/UTC'); end = start_focus(mins); t0 = time.time(); bad = []; n = 0
    away()
    while time.time() - t0 < mins * 60 - 50:
        time.sleep(30); g = gray(); n += 1
        if not g.endswith('1'): bad.append((round(time.time() - t0), g))
        if n % 16 == 0: opens(f'blocked after {(time.time() - t0) / 60:.0f} min', False); away()
    check(f'{mins} minutes: gray all the time', not bad, f'{n} looks, {bad[:5]}'); opens('blocked in the last minute', False); away(); late = None
    while time.time() - t0 < mins * 60 + 600 and late is None:
        if gray().endswith('0'): late = time.time() - t0 - mins * 60
        else: time.sleep(2)
    check('color after the end, in another app', late is not None and -3 < late < 90, f'{late} s after the end, {gray()}'); opens('open after the end', True)


main({'focus': [ready, focus_normal, focus_night, focus_end_early, focus_timer, focus_dst, focus_gap, focus_ui],
      'reboot': [ready, reboot_inside], 'theme': [ready, theme_ui, theme_times, theme_job, theme_sun, theme_newyork, hours, focus_gap],
      'usage': [ready, usage_midnight, usage_day_change_on_home, usage_steps, usage_zones, usage_revoke],
      'usage36': [ready, fresh_log, usage_midnight, usage_day_change_on_home, usage_zones, usage_revoke],
      'week': [ready, week, week_zones, week_limit], 'zones': [ready, week, week_zone_change], 'gray': [ready, gray_end], 'reuse': [ready, reuse],
      'length': [ready, durations, zone_moves, schedule_steps], 'steps': [ready, steps_back, focus_normal, focus_night, focus_end_early],
      'spans': [ready, duo_ready, spans], 'large': [ready, week, graph_fonts], 'update': [ready, update], 'hold': [ready, hold]})
