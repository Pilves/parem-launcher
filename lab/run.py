import base64, datetime, re, zoneinfo
import lab, kit, bars
from lab import *
from kit import setprefs, topic, pref, vals

HELPER = 'com.lab.helper'
ZONE = zoneinfo.ZoneInfo('Europe/Tallinn')
_id, RAW = [0], []


# --- helper -----------------------------------------------------------------
def b64(s):
    return base64.b64encode(s.encode()).decode()


def cast(action, **extras):
    r = sh(f'am broadcast -a {action} -p {HELPER} ' + ' '.join(f'--es {k} {v}' for k, v in extras.items()), timeout=30)
    m = re.search(r'data="(.*)"', r, re.S)
    return m.group(1) if m else None


def fast_tree(tries=6):
    for _ in range(tries):
        data = cast('lab.DUMP')
        if data and not data.startswith('error'):
            return [Node(n) for n in json.loads(base64.b64decode(data))]
        time.sleep(0.7)
    return slow_tree()


slow_tree = lab.tree


def helper_up():
    install(str(next(pathlib.Path('apk').rglob('lab-helper.apk'))))
    for _ in range(30):
        if HELPER in sh('ime list -a -s'): break
        time.sleep(1)
    check('keyboard', None, sh(f'ime enable {HELPER}/.Keys; ime set {HELPER}/.Keys'))
    sh(f'settings put secure enabled_accessibility_services {HELPER}/{HELPER}.Reader; settings put secure accessibility_enabled 1')
    for _ in range(20):
        up = cast('lab.PING')
        if up and up.startswith('up true'): break
        time.sleep(1)
    check('helper ready', None if up and 'true' in up else False, up)
    lab.tree = kit.tree = fast_tree; globals()['tree'] = fast_tree


def batch(items, slack=40):
    """items: query strings or dicts with q, act (enter, tip or a row), after."""
    items = [dict(q=i) if isinstance(i, str) else i for i in items]
    _id[0] += 1; name = f'b{_id[0]}'
    r = cast('lab.RUN', id=name, pkg=PKG, q=b64(json.dumps(items)))
    if r != 'ok': check('batch started', False, r)
    out = collect(name, 4 * len(items) + slack)
    if len(out) != len(items): check('batch complete', False, f'{len(out)} of {len(items)}')
    return out


def collect(name, seconds):
    end = time.time() + seconds
    while time.time() < end:
        time.sleep(1.5)
        raw = adb('logcat', '-d', '-v', 'raw', '-s', 'LABOUT:I', timeout=60)
        if f'{name} END' in raw: break
    out, part = [], ''
    for line in raw.split('\n'):
        w = line.split(' ')
        if w[0] != name or len(w) < 4: continue
        part += w[3]
        if w[2] == 'LAST': out.append(json.loads(base64.b64decode(part))); part = ''
    RAW.extend(out); (OUT / 'raw.json').write_text(json.dumps(RAW, indent=1, ensure_ascii=False))
    return out


def brief(r):
    s = ' / '.join(r.get('tip', []) + [f"rows={r['rows'][:6]}" if r.get('rows') else ''])
    for k in ('typed', 'away', 'front', 'clip', 'toast', 'acted', 'error'):
        if k in r and not (k == 'front' and r[k] == PKG): s += f' {k}={r[k]!r}'
    if 'got' in r: s += ' got=' + json.dumps(r['got'], ensure_ascii=False)
    return s


def ms(y, mo, d, h=0, mi=0):
    return int(datetime.datetime(y, mo, d, h, mi, tzinfo=ZONE).timestamp() * 1000)


def cases(title, rows, slack=40):
    """rows: (query, act, expectations). None as expectations only records."""
    out = batch([dict(q=q, act=a or '') for q, a, _ in rows], slack)
    for (q, a, want), r in zip(rows, out):
        bad = []
        got = r.get('got') or {}
        ex = got.get('extras', {})
        for k, v in (want or {}).items():
            if k == 'tip': seen = (r.get('tip') or [''])[0]; ok = re.search(v, seen)
            elif k in ('to', 'q', 'ssp', 'action', 'data', 'fragment'): seen = got.get(k); ok = seen == v
            elif k == 'clip': seen = r.get('clip'); ok = seen == v
            elif k == 'left': seen = got.get('to') or r.get('front'); ok = seen == v
            elif k == 'nothing': seen = got; ok = not got
            else: seen = ex.get(k); ok = seen == v
            if not ok: bad.append(f'{k}: wanted {v!r} saw {seen!r}')
        check(f'{title}: {q!r}', None if want is None else not bad, ('; '.join(bad) + ' <= ' if bad else '') + brief(r))
    return out


H, M, L, MSG = ('android.intent.extra.alarm.' + s for s in ('HOUR', 'MINUTES', 'LENGTH', 'MESSAGE'))


def alarm(h, m, label=None): return {'to': 'Clock', 'action': 'android.intent.action.SET_ALARM', H: h, M: m, MSG: label}
def timer(s, label=None): return {'to': 'Clock', 'action': 'android.intent.action.SET_TIMER', L: s, MSG: label}
def event(start, title, day=False): return {'to': 'Event', 'beginTime': start, 'endTime': start + (86400000 if day else 3600000), 'allDay': day, 'title': title}
def web(q): return {'to': 'Search', 'query': q}


# --- steps ------------------------------------------------------------------
def clock(day=(2027, 1, 6, 10, 0)):
    check('root', None, root())
    sh('settings put global auto_time 0; settings put global auto_time_zone 0; cmd alarm set-timezone Europe/Tallinn; setprop persist.sys.timezone Europe/Tallinn')
    sh(f'date @{ms(*day) // 1000}; am broadcast -a android.intent.action.TIME_SET')
    check('date', None, sh('date'))


def stock(on):
    """Turn the image's own handlers on or off, so the helper is the only one."""
    names = 'com.google.android.deskclock com.android.deskclock com.google.android.calendar com.android.calendar com.android.chrome com.google.android.dialer com.android.dialer org.chromium.webview_shell'
    for n in names.split():
        sh(f'pm {"enable" if on else "disable"} {n}')


def start():
    clock(); finish_setup(); helper_up(); check('packages', None, sh('pm list packages -s | grep -E "clock|calendar|chrome|dialer|browser|search|webview_shell"').replace('\n', ' '))


def start_catch():
    start(); stock(False); key('HOME'); time.sleep(1)


def live_rates():
    """With the real date, before the clock changes."""
    root(); finish_setup(); helper_up(); network(); check('real date', None, sh('date'))
    batch([dict(q='100 eur in usd', wait=500)]); shot('live-first'); r = batch([dict(q='100 eur in usd', wait=9000)])[0]
    check('live rates', bool(re.search('ECB 20', brief(r))), brief(r)); shot('live-later')
    if 'ECB 20' in brief(r):
        r = batch([dict(q='100 eur in usd', act='tip'), '100 usd to eur', '1,500 eur in jpy']); check('live more', None, ' || '.join(map(brief, r)))


def start_after_live():
    clock(); stock(False); key('HOME'); time.sleep(2)


def readme():
    cases('app', [
        ('zn', '', {'left': 'AppZorblax'}), ('zo no', '', {'left': 'AppZorblax'}), ('zor', '', {'nothing': 1}),
        ('zorba', '', {'left': 'AppZorba'}), ('ounap', '', {'left': 'AppOun'}), ('Õuna', '', {'left': 'AppOun'}),
        ('größ', '', {'left': 'AppGross'}), ('grossen', '', None), ('quok', '', {'left': 'AppQuokka'}), ('uokka', '', {'left': 'AppQuokka'}),
        ('2048', '', None), ('2048', 'enter', None), ('3 in a', '', None), ('3 in a row', 'enter', {'to': 'AppRow'}), ('zorblxa', 'enter', web('zorblxa')),
        ('incog', '', None), ('incog', 'enter', {'action': 'lab.INCOG'}), ('new zeb', 'New zebra note', {'action': 'lab.FRESH'}), ('zorblax inc', '', None),
    ])
    cases('sum', [
        ('2+2', 'tip', {'tip': '^= 4$', 'clip': '4'}), ('2+2', 'enter', {'clip': '4'}), ('12.5*4', '', {'tip': '= 50$'}), ('1,5+1,5', '', {'tip': '= 3$'}),
        ('1,200+300', '', {'tip': '= 1500$'}), ('1.200+300', '', None), ('(2+3)*4', '', {'tip': '= 20$'}), ('2^10', '', {'tip': '= 1024$'}), ('10%3', '', {'tip': '= 1$'}),
        ('6×7', '', {'tip': '= 42$'}), ('8÷2=', '', {'tip': '= 4$'}), ('-5+3', '', {'tip': '= -2$'}), ('1/0', '', None), ('0.1+0.2', '', {'tip': r'= 0\.3$'}), ('1/3', '', {'tip': r'= 0\.333333$'}),
        ('9999999*9999999', '', {'tip': '= 99999980000001$'}), ('2+2+', '', None), ('5*', '', None), ('200+10%', '', None), ('1 000+1', '', None), ('3x4', '', None), ('2(3+4)', '', None),
        ('2+2)', '', None), ('2++2', '', None), ('2^1000', '', None), ('1/3000000', '', None), ('19,99*3', '', {'tip': r'= 59\.97$'}), ('1,250.50+1', '', {'tip': r'= 1251\.5$'}),
    ])
    cases('unit', [
        ('5 km to mi', 'tip', {'tip': r'= 3\.106856 mi$', 'clip': '3.106856 mi'}), ('1,5 km in m', '', {'tip': '= 1500 m$'}), ('180 cm in ft', '', {'tip': r'= 5\.905512 ft$'}), ('70kg to lbs', '', {'tip': r'= 154\.32'}),
        ('350 f to c', '', {'tip': r'= 176\.666667 °C'}), ('-40 c to f', '', {'tip': '= -40 °F'}), ('60 mph in kmh', '', {'tip': r'= 96\.56'}), ('100 km/h in mph', '', None), ('5 GB to MB', '', {'tip': '= 5120 MB'}),
        ('20°C to F', '', None), ('20 °C in F', '', None), ('5 cm in', '', {'tip': r'= 1\.96850'}), ('5 km mi', '', {'tip': '= 3.1'}), ('5 km to kg', '', None), ('5 km to mii', '', None), ('5 Kilometers to Miles', '', {'tip': '= 3.1'}),
        ('1 cup in ml', '', {'tip': r'= 236\.588 ml'}), ('5 km', '', None),
    ])


def fetch(url): return base64.b64decode(cast('lab.GET', u=b64(url)) or '').decode()


def network():
    for u in ('https://www.ecb.europa.eu/stats/eurofxref/eurofxref-daily.xml', 'https://api.open-meteo.com/v1/forecast', 'https://pilves.github.io/parem-launcher/', 'https://images.unsplash.com/'):
        check('request ' + u, None, fetch(u))


def seed_rates():
    """Rates as Parem stores them, for images that cannot download any."""
    name, text = next((k, v) for k, v in prefs().items() if 'HOME_APPS_NUM' in v or 'FIRST' in v.upper())
    path = f'/data/data/{PKG}/shared_prefs/{name}'
    extra = f'<string name="CURRENCY_RATES">2027-01-05|AUD=1.75;CHF=0.93;GBP=0.87;JPY=183.5;SEK=10.9;USD=1.17</string><long name="CURRENCY_LAST_SUCCESS_MS" value="{int(sh("date +%s")) * 1000}" />'
    root(); time.sleep(1); text = re.sub(r'\s*<(string|long) name="CURRENCY_[^>]*?(/>|>[^<]*</string>)', '', text)
    pathlib.Path('p.xml').write_text(text.replace('</map>', extra + '</map>')); adb('push', 'p.xml', '/data/local/tmp/p.xml')
    check('seed rates', None, name + ' ' + sh(f'cat /data/local/tmp/p.xml > {path}; grep -c CURRENCY_RATES {path}; kill -9 $(pidof {PKG})')); time.sleep(2); key('HOME'); time.sleep(3)


def currency():
    seed_rates()
    cases('currency', [
        ('100 eur in usd', 'tip', {'tip': r'^≈ \d+\.\d\d USD · ECB \d{4}-\d\d-\d\d$'}), ('100 USD to EUR', '', {'tip': r'≈ \d+\.\d\d EUR'}), ('1,5 eur in usd', '', {'tip': r'≈ 1\.\d\d USD'}),
        ('1,500 eur in jpy', '', {'tip': r'≈ \d{6} JPY'}), ('100 rub in eur', '', None), ('100 euros in dollars', '', None), ('€100 in usd', '', None), ('100€ in usd', '', None), ('100 eur', '', None), ('100 eur in eur', '', {'tip': r'100\.00 EUR'}),
        ('50 gbp eur', 'enter', {'tip': r'≈ 5\d\.\d\d EUR'}),
    ]); shot('currency')


def quick():
    w = (2027, 1, 6)
    cases('alarm', [
        ('alarm 7:30', 'enter', {'tip': r'Alarm 7:30\sAM$', **alarm(7, 30)}), ('alarm 7:30', 'tip', alarm(7, 30)), ('alarm 7.30', 'enter', alarm(7, 30)), ('alarm 7am', 'enter', alarm(7, 0)), ('Alarm 7 PM Gym time', 'enter', alarm(19, 0, 'Gym time')),
        ('alarm 19:45 Gym', 'enter', alarm(19, 45, 'Gym')), ('alarm 12am', 'enter', alarm(0, 0)), ('alarm 12:30am', 'enter', alarm(0, 30)), ('alarm 12pm', 'enter', alarm(12, 0)), ('alarm 0:05', 'enter', alarm(0, 5)),
        ('alarm 24:00', 'enter', None), ('alarm 7', 'enter', None), ('alarm at 7', 'enter', alarm(7, 0)), ('alarm tomorrow 7:30', 'enter', None), ('alarm 730', '', None), ('almar 7:30', '', None), ('alarm 7:30 😀 tea', 'enter', alarm(7, 30, '😀 tea')),
    ])
    cases('timer', [
        ('timer 10m', 'enter', {'tip': 'Timer 10 min$', **timer(600)}), ('timer 10', 'enter', None), ('timer 1h30m pasta', 'enter', timer(5400, 'pasta')), ('timer 1h 30m Pasta', 'enter', timer(5400, 'Pasta')), ('timer 90 s', 'enter', timer(90)),
        ('timer 5 minutes eggs', 'enter', timer(300, 'eggs')), ('timer 24h', 'enter', timer(86400)), ('timer 25h', '', None), ('timer 0m', '', None), ('timer 1.5h', '', None), ('Timer 10M', 'tip', timer(600)), ('10 min timer', '', None),
    ])
    cases('event', [
        ('event friday 3pm dentist', 'enter', {'tip': r'Event Fri, Jan 8,? .*3:00\sPM · dentist', **event(ms(2027, 1, 8, 15), 'dentist')}), ('event friday 3pm Dentist', 'tip', event(ms(2027, 1, 8, 15), 'Dentist')),
        ('event tomorrow 14:00 Lunch with Öie', 'enter', event(ms(2027, 1, 7, 14), 'Lunch with Öie')), ('event 3pm dentist', 'enter', event(ms(*w, 15), 'dentist')), ('event 9am standup', 'enter', event(ms(2027, 1, 7, 9), 'standup')),
        ('event today 9am late', 'enter', event(ms(*w, 9), 'late')), ('event wednesday 3pm weekly', 'enter', event(ms(2027, 1, 13, 15), 'weekly')), ('event friday holiday', 'enter', event(ms(2027, 1, 8), 'holiday', True)),
        ('event friday 3pm', 'enter', None), ('event fri 3pm dentist', 'enter', None), ('event 24 dec party', '', None), ('event dentist friday 3pm', '', None), ('event sunday 11:30pm late show', 'enter', event(ms(2027, 1, 10, 23, 30), 'late show')),
        ('remind me tomorrow 9:00 call mom', 'enter', event(ms(2027, 1, 7, 9), 'call mom')), ('remind me at 5pm water', 'enter', alarm(17, 0, 'water')), ('remind me friday 15:00 pay rent', 'enter', event(ms(2027, 1, 8, 15), 'pay rent')), ('remind me to call mom at 5pm', '', None),
    ])
    shot('after-quick')


def phone_web():
    def tel(n): return {'to': 'Phone', 'action': 'android.intent.action.DIAL', 'ssp': n}
    cases('phone', [
        ('0612 3456', 'enter', {'tip': 'Call: 0612 3456$', **tel('06123456')}), ('555-123-4567', 'enter', tel('5551234567')), ('+372 5551 2345', 'tip', tel('+37255512345')), ('+1 (555) 123-4567', 'enter', tel('+15551234567')),
        ('(0)20 7946 0958', 'enter', tel('02079460958')), ('06.12.34.56.78', 'enter', tel('0612345678')), ('030/1234567', '', None), ('030-1234567', '', None), ('555-1234', '', None), ('112', '', None), ('*100#', '', None), ('2048', 'enter', None),
        ('1234 5678 9012 3456 7890', '', None), ('24.12.2026', '', None), ('2026-12-26', '', None),
    ])
    long = 'why is the sky blue ' * 20
    cases('web', [
        (' weather tallinn', 'enter', {'tip': 'Google: weather tallinn$', 'to': 'Web', 'data': 'https://www.google.com/search?q=weather+tallinn'}), (' 2+2', '', None), (' zorba', 'enter', {'to': 'Web', 'q': 'zorba'}),
        ('!w calm', 'enter', {'to': 'Web', 'data': 'https://duckduckgo.com/?q=%21w+calm'}), ('!yt lo-fi & chill', 'tip', {'to': 'Web', 'q': '!yt lo-fi & chill'}), ('!', '', None), ('!w', '', None), ('!w query', 'enter', {'q': '!w query'}),
        (' c++ 100% #1 õ', 'enter', {'q': 'c++ 100% #1 õ'}), ('what is tea & milk?', 'enter', web('what is tea & milk?')), ('what is tea', 'tip', web('what is tea')), ('😀', 'enter', web('😀')), ('👨‍👩‍👧‍👦 family', 'enter', web('👨‍👩‍👧‍👦 family')),
        ('!w 😀', 'enter', {'q': '!w 😀'}), ('東京 天気', 'enter', web('東京 天気')), ('مرحبا', 'enter', web('مرحبا')), ('example.com', '', None),
    ])
    r = batch([dict(q=long, paste=True), dict(q=long, paste=True, act='enter'), dict(q='1+' * 150 + '1', paste=True), dict(q='line one\nline two', paste=True, act='enter'), dict(q='😀' * 150, paste=True), dict(q='   ', act='enter')])
    for x in r: check('long: ' + x['q'][:20], None, brief(x)[:900])
    cases('setting', [
        (q, a, w) for q, a, w in [('grayscale', 'tip', {'tip': 'Settings › Grayscale'}), ('font', '', None), ('text size', '', None), ('dark', '', None), ('theme', '', None), ('wallpaper', '', None), ('widgets', '', None), ('backup', '', None),
        ('export', '', None), ('hidden apps', '', None), ('contact', '', None), ('history', '', None), ('keyboard', '', None), ('private', '', None), ('calm', '', None), ('focus', '', None), ('limit', '', None), ('mindful', '', None), ('swipe', '', None), ('icons', '', None), ('notification', '', None), ('feedback', '', None), ('settings', '', None), ('parem', '', None)]])


def languages():
    sh('settings put system time_12_24 24'); seed_rates()
    for tag in ('de-DE', 'et-EE', 'ar-EG'):
        speak(tag); key('HOME'); time.sleep(2)
        w = (2027, 1, 6)
        cases(tag, [
            ('1,5+1,5', '', {'tip': '= 3$'}), ('1.5+1.5', '', {'tip': '= 3$'}), ('19,99*3', '', None), ('1/4', '', None), ('1.234,56*2', '', None), ('1 234,56*2', '', None), ('1,234.56*2', '', None), ('2,5 km in m', '', {'tip': '= 2500 m'}), ('1,25 kg to g', '', {'tip': '= 1250 g'}),
            ('100 eur in usd', '', None), ('99,95 usd to eur', '', None), ('alarm 7:30', 'enter', alarm(7, 30)), ('timer 10m', 'enter', timer(600)), ('event friday 3pm dentist', 'enter', event(ms(2027, 1, 8, 15), 'dentist')), ('0612 3456', 'enter', {'ssp': '06123456'}), (' wetter', '', None), ('!w ruhe', '', None), ('zorblxa', '', None),
        ] + ([] if tag != 'et-EE' else [
            ('äratus 6.15 trenn', 'enter', alarm(6, 15, 'trenn')), ('taimer 5 minutit', 'enter', timer(300)), ('!w rahu', '', None), ('kohtumine reedel kell 15 hambaarst', 'enter', event(ms(2027, 1, 8, 15), 'hambaarst')), ('sündmus homme 12:00 lõuna', 'enter', event(ms(2027, 1, 7, 12), 'lõuna')),
            ('tuleta meelde homme kell 9 helista emale', 'enter', event(ms(2027, 1, 7, 9), 'helista emale')), ('tuleta meelde kell 17 vesi', 'enter', alarm(17, 0, 'vesi')), ('Äratus 6.15', 'enter', alarm(6, 15)), ('kohtumine laupäeval matk', 'enter', event(ms(2027, 1, 9), 'matk', True)), ('äratus 7', '', None), ('taimer 10', '', None),
            ('taimer 1 tund 30 min pitsa', 'enter', timer(5400, 'pitsa')), ('kirjatüüp', '', None), ('ilm', '', None), ('teema', '', None), ('kontaktiotsing', '', None), ('hallskaala', '', None)]) + ([] if tag != 'ar-EG' else [('٢+٢', '', None), ('٥ km to mi', '', None), ('alarm ٧:٣٠', 'enter', alarm(7, 30))]) + ([] if tag != 'de-DE' else [
            ('graustufen', '', None), ('stil', '', None), ('schriftart', '', None), ('Wecker 7:30', '', None), ('timer 5 minuten', '', None), ('030/1234567', '', None), ('größ', '', {'left': 'AppGross'})]))
        for name, q in dict(sum='19,99*3', event='event friday 3pm dentist', currency='100 eur in usd', phone='0612 3456', web='zorblxa').items(): batch([dict(q=q, paste=True)]); shot(f'{tag}-{name}')
    speak('en-US')


def speak(tag):
    if int(LEG['api']) >= 33: check('language ' + tag, None, sh(f'cmd locale set-app-locales {PKG} --user 0 --locales {tag}; cmd locale get-app-locales {PKG} --user 0')); return
    sh(f'setprop persist.sys.locale {tag}; setprop ctl.restart zygote'); time.sleep(15); adb('wait-for-device')
    for _ in range(60):
        if (cast('lab.PING') or '').startswith('up true'): break
        time.sleep(2); sh('input keyevent KEYCODE_WAKEUP; wm dismiss-keyguard; input keyevent KEYCODE_HOME')
    check('language ' + tag, None, sh('getprop persist.sys.locale') + ' ' + str(cast('lab.PING')))


def looks():
    """Pictures of what a person sees, with the catcher's silent keyboard."""
    for name, q in dict(calc='2+2', big='2^1000', event='event tomorrow 14:00 a rather long title for the dentist appointment in the old town', long='why is the sky blue ' * 10, emoji='😀🎉👨‍👩‍👧‍👦', shortcut='zebra', dial2048='2048').items():
        batch([dict(q=q, paste=True)]); shot('look-' + name)
    cast('lab.LAST'); batch([dict(q='grayscale', act='tip', after=1200)]); shot('setting-opened'); key('BACK'); shot('setting-back'); key('HOME')


# --- the image's own apps ---------------------------------------------------
def start_real():
    start()
    for c in ('Clock', 'Event', 'Phone', 'Search', 'Web'): sh(f'pm disable {HELPER}/.{c}')
    q = 'content insert --uri "content://com.android.calendar/calendars?caller_is_syncadapter=true&account_name=lab&account_type=LOCAL"'
    check('calendar', None, sh(q + ' --bind account_name:s:lab --bind account_type:s:LOCAL --bind name:s:lab --bind calendar_displayName:s:Lab --bind calendar_color:i:255 --bind calendar_access_level:i:700 --bind ownerAccount:s:lab --bind visible:i:1 --bind sync_events:i:1'))


def one(q, act='enter', wait=5, name=None):
    r = batch([dict(q=q, act=act, after=700)])[0]
    shot((name or q) + '-just-after'); time.sleep(wait)
    s = shot(name or q)
    check('real: ' + q, None, f'{brief(r)} -> {top()} {s} ' + ' | '.join(texts())[:900])
    return r


def real_clock():
    one('alarm 7:45 gym'); check('next alarm', None, sh('settings get system next_alarm_formatted') + ' / ' + sh('dumpsys alarm | grep -i -A4 "next alarm clock"'))
    key('HOME'); one('timer 10m tea'); key('HOME'); shot('home-after-timer')
    sh('am start -a android.intent.action.SHOW_ALARMS'); time.sleep(3); shot('clock-alarms', dump=True); key('HOME')


def real_event():
    for p in ('READ_CALENDAR', 'WRITE_CALENDAR', 'READ_CONTACTS'): sh(f'pm grant com.google.android.calendar android.permission.{p}')
    for q in ('event friday 3pm dentist', 'event friday 3pm dentist', 'event friday holiday'):
        one(q, wait=7); shot('dump-' + q, dump=True); key('BACK'); key('HOME')


def calendars():
    """All-day events as a calendar app really shows them, east and west of Greenwich."""
    n = sh('pm list packages | grep -E "calendar"').replace('\n', ' '); check('calendar apps', None, n)
    for apk in pathlib.Path('apk').rglob('fossify-calendar.apk'): install(str(apk)); sh('pm disable com.google.android.calendar'); 
    for c in ('com.google.android.calendar', 'com.android.calendar', 'org.fossify.calendar'):
        for p in ('READ_CALENDAR', 'WRITE_CALENDAR', 'READ_CONTACTS', 'POST_NOTIFICATIONS'): sh(f'pm grant {c} android.permission.{p}')
    for zone, tag in (('Europe/Tallinn', 'tallinn'), ('America/New_York', 'newyork')):
        sh(f'cmd alarm set-timezone {zone}; setprop persist.sys.timezone {zone}; am broadcast -a android.intent.action.TIMEZONE_CHANGED --es time-zone {zone}'); time.sleep(2)
        for q in ('event friday holiday', 'event friday 3pm dentist'):
            r = batch([dict(q=q, act='enter', after=1500)])[0]; time.sleep(5)
            for word in ('next page', 'Next', 'Got it', 'GOT IT', 'Allow', 'OK', 'Skip', 'SKIP', 'Not now'):
                b = find(word)
                if b: tap(b); time.sleep(2.5)
            shot(f'{tag}-{q}', dump=True); check(f'{tag}: {q}', None, f'{brief(r)} -> {top()} ' + ' | '.join(texts(slow_tree()))[:900])
            key('BACK'); key('BACK'); key('HOME'); time.sleep(1)


def real_phone_web():
    one('+372 5551 2345'); key('HOME'); one('*100#', act=''); one(' weather tallinn', wait=7); key('HOME'); one('!w calm', wait=6); key('HOME')
    one('what is tea'); key('HOME')
    sh('pm enable com.google.android.googlequicksearchbox'); time.sleep(3); one('what is tea', name='with the Google app', wait=7); key('HOME')
    sh('pm disable-user --user 0 com.google.android.googlequicksearchbox')


def real_keyboard():
    ime = [i for i in sh('ime list -s').split() if 'inputmethod' in i and HELPER not in i]
    check('keyboards', None, ime)
    if ime: sh(f'ime set {ime[0]}')
    time.sleep(1); key('HOME'); swipe(0.5, 0.8, 0.5, 0.3); time.sleep(2); shot('keyboard-open')
    for q in ('5 km to mi', '100 eur in usd', 'timer 10m', '0612 3456'):
        for _ in range(3): sh('input keyevent --longpress KEYCODE_DEL')
        n = find('Clear query'); n and tap(n)
        type_text(q); time.sleep(2.5); shot('keyboard-' + q); check('typed ' + q, None, texts(pkg=PKG)[:8])
    n = find('Clear query'); n and tap(n)
    type_text('6*7'); time.sleep(1); keys = [n for n in tree() if 'inputmethod' in n.pkg and n.desc]
    enter = next((n for n in keys if n.desc.lower() in ('search', 'enter', 'done', 'go')), None)
    check('enter key', None, f'{enter} of {[n.desc for n in keys][:60]}')
    if enter:
        lab.sh('input tap %d %d' % enter.centre)
        for i in range(6): shot(f'keyboard-search-key-{i}'); time.sleep(0.3)
    check('after search key', None, texts()[:20])
    sh(f'ime set {HELPER}/.Keys')


# --- contacts, history, shortcuts, offline ----------------------------------
def person(i, name, number):
    base = 'content insert --uri content://com.android.contacts/'
    sh(base + 'raw_contacts --bind account_type:s:lab --bind account_name:s:lab')
    rid = re.findall(r'_id=(\d+)', sh('content query --uri content://com.android.contacts/raw_contacts --projection _id'))[-1]
    sh(base + f'data --bind raw_contact_id:i:{rid} --bind mimetype:s:vnd.android.cursor.item/name --bind data1:s:"{name}"')
    if number: sh(base + f'data --bind raw_contact_id:i:{rid} --bind mimetype:s:vnd.android.cursor.item/phone_v2 --bind data1:s:"{number}" --bind data2:i:2')


def race():
    """Press Home while an app is still opening, on Parem and on the image's own launcher."""
    stock_home = next((p for p in ('com.google.android.apps.nexuslauncher', 'com.android.launcher3') if p in sh('pm list packages')), None)
    own = sh(f'cmd package resolve-activity --brief -a android.intent.action.MAIN -c android.intent.category.HOME {stock_home}').split()[-1]
    check('own launcher', None, own)
    for home, component in ((PKG, f'{PKG}/{ACTIVITY}'), (stock_home, own), (PKG, f'{PKG}/{ACTIVITY}')):
        for app in ('com.google.android.documentsui', 'com.google.android.contacts'):
            sh('cmd package set-home-activity ' + component); time.sleep(1); key('HOME'); time.sleep(2)
            name = f'r{len(RAW)}'; cast('lab.RACE', id=name, home=home, app=app); out = collect(name, 170)
            lost = [r for r in out if r.get('front') == home and not r.get('shown')]
            check(f'race {home} {app}', None if not lost else False, f'{len(out)} turns, Home not on the display in {len(lost)}: {lost}')
            if any(r.get('stuck') for r in out):
                shot('race-stuck-' + home[-12:]); (OUT / f'window-{name}.txt').write_text(sh('dumpsys window windows') + sh('dumpsys SurfaceFlinger --list'))
                for what, how in (('swipe up', lambda: swipe(0.5, 0.8, 0.5, 0.3)), ('screen off and on', lambda: (key('SLEEP'), time.sleep(2), key('WAKEUP'), sh('wm dismiss-keyguard'))), ('another app and Home', lambda: (sh('am start -a android.settings.SETTINGS'), time.sleep(4), key('HOME')))):
                    how(); time.sleep(3); seen = [t for t in texts(pkg=home)]; check(f'after {what}', None, seen[:6]); shot('race-after-' + what)
                    if seen: break


def race_cold():
    """The same with an app that has to start first, as when it was not used for a while."""
    plain_apps(); app = 'com.google.android.documentsui'; stock_home = 'com.google.android.apps.nexuslauncher'
    for home, component, typing in ((PKG, f'{PKG}/{ACTIVITY}', '1'), (stock_home, stock_home + '/.NexusLauncherActivity', '0'), (PKG, f'{PKG}/{ACTIVITY}', '0')):
        sh('cmd package set-home-activity ' + component); time.sleep(1); key('HOME'); time.sleep(2); seen = []
        for i in range(30):
            sh(f'am force-stop {app}'); time.sleep(0.4); name = f'c{len(RAW)}x{i}'
            cast('lab.RACE', id=name, home=home, app=app, delay=str(300 + (i % 15) * 45), type=typing); seen += collect(name, 25)
            if seen and seen[-1].get('stuck'):
                shot('cold-stuck-' + home[-12:]); (OUT / f'window-{name}.txt').write_text(sh('dumpsys window windows') + sh('dumpsys SurfaceFlinger --list'))
                for what, how in (('swipe up', lambda: swipe(0.5, 0.8, 0.5, 0.3)), ('screen off and on', lambda: (key('SLEEP'), time.sleep(2), key('WAKEUP'), sh('wm dismiss-keyguard'))), ('another app and Home', lambda: (sh('am start -a android.settings.SETTINGS'), time.sleep(4), key('HOME')))):
                    how(); time.sleep(3); there = texts(pkg=home); check(f'{home} stuck, after {what}', None, there[:6]); shot('cold-after-' + what)
                    if there: break
                break
        lost = [r for r in seen if r.get('front') == home and not r.get('shown')]
        check(f'cold race {home} typing={typing}', None if not lost else False, f'{len(seen)} turns, lost {lost}, fronts {sorted({r.get("front") for r in seen})}')
    sh(f'cmd package set-home-activity {PKG}/{ACTIVITY}'); key('HOME')


def files(): return 'com.google.android.documentsui' if 'com.google.android.documentsui' in sh('pm list packages') else 'com.android.documentsui'


def cold(home, turns, typing='0', delays=None, again='0', tag=None):
    """Start an app from nothing and press Home after the delay, over and over."""
    app = files(); tag = tag or home
    component = f'{PKG}/{ACTIVITY}' if home == PKG else sh(f'cmd package resolve-activity --brief -a android.intent.action.MAIN -c android.intent.category.HOME {home}').split()[-1]
    sh('cmd package set-home-activity ' + component); time.sleep(1); key('HOME'); time.sleep(3); shot('cold-home-' + tag)
    seen, stuck, tried = [], [], False
    for i in range(turns):
        sh(f'am force-stop {app}'); time.sleep(0.3); name = f'c{len(RAW)}x{i}'
        cast('lab.RACE', id=name, home=home, app=app, delay=str(delays[i % len(delays)] if delays else 300 + (i % 15) * 45), type=typing, again=again); r = collect(name, 45); seen += r
        if not (r and r[0].get('stuck')): continue
        stuck.append(r[0]['delay'])
        if not tried:
            tried = True; shot(f'cold-blank-{tag}'); (OUT / f'window-{name}.txt').write_text(sh('dumpsys window windows') + sh('dumpsys activity activities'))
        if not texts(pkg=home): key('SLEEP'); time.sleep(1.5); key('WAKEUP'); sh('wm dismiss-keyguard'); time.sleep(2); check(f'{tag} blank, after screen off and on', None, texts(pkg=home)[:5])
    missing = [r.get('delay') for r in seen if not r.get('shown') and r.get('delay') not in stuck]
    fronts = {f: [r['front'] for r in seen].count(f) for f in {r.get('front') for r in seen}}
    unopened = [r.get('delay') for r in seen if again == '1' and not (r.get('again') and r.get('home after'))]
    errors = [r['error'] for r in seen if r.get('error')] + [r['delay'] for r in seen if typing == '1' and not r.get('open')]
    check(f'cold start and Home: {tag}, typing={typing}', not stuck and not missing and not unopened and not errors and len(seen) == turns,
          f'{len(seen)} of {turns} turns, stuck {len(stuck)} at {stuck}, late {missing}, fronts {fronts}, not opened again {unopened}, errors {errors}')


def cold_setup():
    check('root', None, root()); check('attributes', None, (pathlib.Path('apk') / 'attributes.txt').read_text())
    finish_setup(); helper_up(); plain_apps(); check('build', None, version())


def version(): return sh(f'dumpsys package {PKG} | grep -E "versionName|lastUpdateTime"').replace('\n', ' ')


def parem(which):
    """Swap the build under test. Both use the same package name."""
    apk = APK if which == 'new' else str(next(pathlib.Path('old').rglob('rust-launcher-play-debug.apk')))
    adb('uninstall', PKG); install(apk); launch(); time.sleep(2)
    if find('Not now'): tap('Not now')
    tap('Done'); set_home(); key('HOME'); time.sleep(5)
    check('swapped to ' + which, None, version())


STEPS = list(range(120, 760, 40))


def cold_turns():
    """The fixed build, the build before it and a bare home screen without the attribute, on one emulator."""
    install(str(next(pathlib.Path('apk').rglob('homea.apk'))))
    def bare(): cold('lab.homea', 16, delays=STEPS, tag='bare control')
    def new(): cold(PKG, 32, delays=STEPS, tag='new Parem')
    def old(): parem('old'); cold(PKG, 32, delays=STEPS, tag='old Parem'); parem('new')
    for turn in ((bare, new, old, bare) if int(LEG['n']) % 2 else (old, bare, new, bare)): turn()
    cold(PKG, 16, '1', [d + 100 for d in STEPS], tag='new Parem from its own list')


def cold_again():
    """Forty tries, each time opening the same app again afterwards."""
    d = list(range(80, 880, 40))
    cold(PKG, 20, delays=d, again='1', tag='new Parem'); cold(PKG, 20, '1', d, again='1', tag='new Parem from its own list')


def flash(home=PKG, tag='new', delays=(100, 160, 220, 280, 340, 420, 500, 600, 700, 850)):
    """A film of some tries. The frames are read afterwards."""
    component = f'{PKG}/{ACTIVITY}' if home == PKG else f'{home}/lab.home.Home'
    sh('cmd package set-home-activity ' + component); time.sleep(1); key('HOME'); time.sleep(2); app = files(); seen = []
    film = subprocess.Popen(['adb', 'shell', f'screenrecord --size 540x1200 --bit-rate 6000000 --time-limit {len(delays) * 5 + 20} /sdcard/flash.mp4']); time.sleep(3)
    for i, d in enumerate(delays):
        sh(f'am force-stop {app}'); time.sleep(0.4); name = f'f{len(RAW)}x{i}'
        cast('lab.RACE', id=name, home=home, app=app, delay=str(d), type='0'); seen += collect(name, 25)
    film.wait(150); time.sleep(1); check('film ' + tag, None, adb('pull', '/sdcard/flash.mp4', str(OUT / f'flash-{tag}.mp4'), timeout=120))
    check('filmed tries ' + tag, all(r.get('shown') for r in seen), [(r.get('delay'), r.get('t0'), r.get('shown')) for r in seen])


def black():
    """How often does Home come back over black, by build?"""
    d = (150, 250, 350, 450, 550, 650, 150, 250, 350, 450, 550, 650)
    flash(PKG, 'new1', d); parem('old'); flash(PKG, 'old1', d); flash(PKG, 'old2', d); parem('new'); flash(PKG, 'new2', d)


def flash_compare():
    """Does Home come back over black with the attribute only? Both builds and both bare home screens."""
    d = (300, 450, 600, 900, 1500, 2500)
    for n in ('homea', 'homeb'): install(str(next(pathlib.Path('apk').rglob(n + '.apk')))); flash('lab.' + n, n, d)
    flash(PKG, 'new', d); parem('old'); flash(PKG, 'old', d); parem('new'); flash(PKG, 'new-again', d)


def no_search_app():
    sh(f'pm disable {HELPER}/.Search; pm disable {HELPER}/.Web; pm enable com.android.chrome'); time.sleep(3)
    check('browser there', None, sh('cmd package resolve-activity --brief -a android.intent.action.VIEW -d https://example.com') + ' / ' + sh('cmd package resolve-activity --brief -a android.intent.action.WEB_SEARCH'))
    r = batch([dict(q='what is tea', act='enter')])[0]; shot('no-search-app'); check('web search without a search app', None, brief(r) + ' -> ' + top())


def plain_apps():
    for a in ('AppZorblax', 'AppZorba', 'AppOun', 'AppGross', 'App2048', 'AppRow', 'AppQuokka'): sh(f'pm disable {HELPER}/.{a}')
    key('HOME'); time.sleep(3); ready()


def offline():
    network()
    sh('svc wifi disable; svc data disable'); time.sleep(4); check('network off', None, sh('ping -c1 -W2 8.8.8.8; dumpsys connectivity | grep -m1 "Active default network"'))
    cases('offline', [('100 eur in usd', '', None)]); shot('offline-first'); time.sleep(4)
    cases('offline', [('100 eur in usd', 'tip', None), ('5 km to mi', '', {'tip': r'= 3\.1'})]); shot('offline-later')
    sh('svc wifi enable; svc data enable')
    for _ in range(20):
        if 'null' not in sh('dumpsys connectivity | grep -m1 "Active default network"').split('network:')[-1] : break
        time.sleep(1)
    time.sleep(3)
    r = cases('online again', [('100 eur in usd', '', None)]); time.sleep(5); shot('online-again', dump=False)
    t = time.time()
    while time.time() - t < 60:
        x = batch([dict(q='100 eur in usd', wait=2500)])[0]
        if 'ECB 20' in ' '.join(x.get('tip', [])): break
        time.sleep(3)
    check('rates back after seconds', None, f'{time.time() - t:.0f} {brief(x)}')
    if 'ECB 20' not in brief(x): seed_rates()
    sh('svc wifi disable; svc data disable'); time.sleep(4)
    cases('offline with saved rates', [('100 eur in usd', '', {'tip': r'≈ \d+\.\d\d USD · ECB'}), (' weather', '', None)]); shot('offline-saved')
    sh('svc wifi enable; svc data enable')


def contacts_prepare():
    for i, (n, p) in enumerate([('Zelda Labrador', '+372 5000 0001'), ('Öie Näidis', '5000 0002'), ('Balance Check', '*100#'), ('Conference Room', '+372 5000 0003,,123#'), ('Nonumber Person', None), ('Zorba Friend', '5000 0004'), ('Font Seller', '5000 0005')]): person(i, n, p)
    check('contacts', None, sh('content query --uri content://com.android.contacts/data/phones --projection display_name:data1').replace('\n', ' | '))
    sh('pm grant com.lab.helper android.permission.READ_CONTACTS')


def row_text(): return next((n.text for n in tree() if n.text.startswith('Contact search')), None), [n.text for n in tree() if n.pkg == PKG and n.text][:40]


def to_setting(name):
    r = batch([dict(q=name, act='tip', after=1500, paste=True)])[0]; return r


def row(name):
    n = next((x for x in tree() if x.pkg == PKG and any(t == name or t.startswith((name + ',', name + '\n')) for t in (x.text, x.desc))), None)
    tap(n or name)


def answer(pattern):
    """The permission dialog hides from other readers, so use uiautomator."""
    seen = slow_tree(); b = next((x for x in seen if x.clickable and re.match(pattern, x.text)), None)
    check('permission dialog: ' + pattern, None if b else False, [x.text for x in seen if x.text][:14])
    if b: tap(b)
    for _ in range(20):
        if (cast('lab.PING') or '').startswith('up'): break
        time.sleep(0.5)
    time.sleep(1.5)


def typed_settings():
    """Setting names at a person's typing speed, with the image's usual apps."""
    out = batch([dict(q=q, gap=160) for q in ('contact search', 'search history', 'grayscale', 'font', 'text size', 'weather', 'theme mode', 'hidden apps', 'focus mode', 'clock and date', 'daily new wallpaper', 'app limits', 'gestures', 'appearance', 'backup', 'home screen', 'widgets', 'dark theme', 'what is tea', 'recipe for soup')])
    for r in out: check('typed: ' + r['q'], None, brief(r))


def contacts_refuse():
    cases('contacts off', [('zelda', '', {'tip': 'Search the web: zelda'})])
    check('to contact search', None, brief(to_setting('contact search'))); shot('contact-row', dump=True)
    for n in (1, 2, 3):
        row('Contact search'); shot(f'contact-disclosure-{n}'); check(f'sheet {n}', None, texts()[:14])
        if not find('Agree'): break
        tap('Agree'); time.sleep(1.5); shot(f'contact-prompt-{n}'); answer(r'(Don.t allow|Deny)')
        shot(f'contact-refused-{n}'); check(f'refused {n}', None, texts(pkg=PKG)[:14])
        if find('Not now'): tap('Not now')
    check('pref', None, [l for l in str(prefs()).split('\\n') if 'CONTACT_SEARCH' in l]); shot('contact-after-refusal')
    cases('contacts refused', [('zelda', '', {'tip': 'Search the web: zelda'})])


def contacts_allow():
    sh(f'pm clear-permission-flags {PKG} android.permission.READ_CONTACTS user-set; pm clear-permission-flags {PKG} android.permission.READ_CONTACTS user-fixed')
    to_setting('contact search'); row('Contact search'); tap('Agree'); time.sleep(1.5); shot('contact-prompt-allow')
    answer('Allow$')
    time.sleep(1.5); shot('contact-allowed')
    def tel(n): return {'to': 'Phone', 'action': 'android.intent.action.DIAL', 'ssp': n}
    cases('contacts on', [
        ('zelda', 'enter', {'tip': r'Call Zelda Labrador · \+372 5000 0001$', **tel('+37250000001')}), ('labr', 'tip', tel('+37250000001')), ('oie', 'enter', tel('50000002')), ('Öie nä', 'enter', tel('50000002')),
        ('balance', 'enter', {'data': 'tel:*100%23', 'ssp': '*100#'}), ('conference', 'enter', {'ssp': '+37250000003,,123#'}), ('nonumber', '', None), ('zorba', '', None), ('zorba fri', 'enter', None), ('font', '', None), ('font', 'enter', None), ('50000001', '', None), ('zelda 2', '', None), ('z', '', None),
    ])
    sh('pm enable com.google.android.dialer; pm enable com.android.dialer; pm disable com.lab.helper/.Phone'); time.sleep(2)
    batch([dict(q='balance', act='enter', after=5000)]); shot('real-dialer-balance'); check('real dialer', None, top() + ' ' + ' | '.join(texts())[:500]); key('HOME')
    sh('pm enable com.lab.helper/.Phone; pm disable com.google.android.dialer; pm disable com.android.dialer')
    batch(['zelda']); shot('contact-found'); batch(['zor']); shot('contact-and-apps'); batch([dict(q='zor', act='tip')]); check('tap on contact line with apps listed', None, base64.b64decode(cast('lab.LAST')).decode()); key('HOME')


def contacts_revoke():
    sh(f'pm revoke {PKG} android.permission.READ_CONTACTS'); time.sleep(3); key('HOME'); time.sleep(2)
    cases('contacts revoked', [('zelda', '', {'tip': 'Search the web: zelda'})]); to_setting('contact search'); shot('contact-row-after-revoke'); check('row', None, texts(pkg=PKG)[:30]); key('HOME')


def history():
    check('to history', None, brief(to_setting('search history'))); row('Search history'); shot('history-on')
    cases('history', [('2+2', 'enter', None), (' weather tallinn', 'enter', None), ('!w calm', 'enter', None), ('what is tea', 'enter', None), ('zorba m', '', None), ('5 km to mi', 'tip', None), ('10 m in cm', 'enter', None), ('alarm 7:30', 'enter', None), ('0612 3456', 'enter', None)])
    key('HOME'); swipe(0.5, 0.8, 0.5, 0.3); time.sleep(1.5); shot('history-recent', dump=True); check('recent', None, texts(pkg=PKG)[:12])
    n = find('“what is tea”') or find('“ weather tallinn”')
    if n: tap(n); time.sleep(1); shot('history-tapped'); check('tapped', None, texts(pkg=PKG)[:6]); tap('Clear query'); time.sleep(0.7); shot('history-cleared-field'); check('after clear', None, texts(pkg=PKG)[:10])
    key('HOME'); to_setting('search history'); row('Search history'); shot('history-sheet'); check('sheet', None, texts(pkg=PKG)[:8])
    tap('Clear history'); shot('history-cleared'); key('HOME'); swipe(0.5, 0.8, 0.5, 0.3); time.sleep(1.5); shot('history-empty'); check('recent after clear', not find('Recent'), texts(pkg=PKG)[:8])
    check('stored history', None, [l for v in prefs().values() for l in v.split('\n') if 'OMNIBOX_HISTORY' in l])
    batch([dict(q=' secret words', act='enter')]); key('HOME'); to_setting('search history'); row('Search history'); tap('Turn off'  , exact=False); shot('history-off')
    check('history gone', not any('secret words' in v for v in prefs().values()), ''); key('HOME')


# --- the fixed 7.2.0 build ----------------------------------------------------
API, GOOGLE = int(LEG['api']), 'com.google.android.googlequicksearchbox'


def ready():
    """Android ends the helper when one of its screens is switched on or off."""
    time.sleep(2)
    for _ in range(40):
        if (cast('lab.PING') or '').startswith('up'): time.sleep(1); return
        time.sleep(0.7)
    check('helper is back', False, cast('lab.PING'))


def begin():
    """Real date, fresh Parem, helper up, only the image's own handlers."""
    check('root', None, root()); check('attributes', None, (pathlib.Path('apk') / 'attributes.txt').read_text()); finish_setup(); helper_up(); check('build', None, f'{version()} Android {sh("getprop ro.build.version.release")}')
    for c in ('Clock', 'Event', 'Phone', 'Search', 'Web'): sh(f'pm disable {HELPER}/.{c}')
    key('HOME'); ready(); check('handlers', None, {a: sh(f'cmd package query-activities --brief -a android.intent.action.{a}').replace('\n', ' ')[-400:] for a in ('WEB_SEARCH', 'DIAL -d tel:1', 'VIEW -d https://example.com')})


def catcher(name, on=True): sh(f'pm {"enable" if on else "disable"} {HELPER}/.{name}'); ready()
def google(on): sh(f'pm enable {GOOGLE}' if on else f'pm disable-user --user 0 {GOOGLE}'); time.sleep(3)
def last(): return base64.b64decode(cast('lab.LAST') or '').decode()


def focus(on, allowed=None):
    if not on: setprefs(FOCUS_MODE_ENABLED=False); return
    if allowed is not None: setprefs(FOCUS_MODE_WHITELIST=allowed)
    key('HOME'); time.sleep(1); kit.home_menu(); tap('Focus for 25 min', scroll=False); time.sleep(4)
    check('Focus is on', pref('FOCUS_MODE_ENABLED') == 'true', {k: pref(k) for k in ('FOCUS_MODE_ENABLED', 'FOCUS_MODE_WHITELIST')}); key('HOME')


def do(*steps):
    _id[0] += 1; name = f'd{_id[0]}'
    r = cast('lab.DO', id=name, q=b64(json.dumps(steps)))
    if r != 'ok': check('steps started', False, r)
    return collect(name, sum(int(s.split()[1]) for s in steps if s.startswith('nap')) / 1000 + 25)


# 112 and 911
def no_call(name):
    state = sh('dumpsys telephony.registry | grep -E "mCallState|mForegroundCallState" | sort | uniq'); check(name + ': no call', not re.search(r'State=[1-9]', state), state.replace('\n', ' ')[:200])


def digits(n, name, want):
    """want: dialer, app or other."""
    r = batch([dict(q=n, wait=600)])[0]; still = r.get('front') == PKG; s = shot(f'{name}-{n}-typed')
    if want != 'app': check(f'{name}: {n} offers the call', still and any(re.search(f'Call: {n}$', t) for t in r.get('tip', [])), f'{brief(r)} [{s}]')
    if still: r = batch([dict(q=n, act='enter', after=3500, wait=600)])[0]
    t = top(); s = shot(f'{name}-{n}-enter', dump=True); seen = ' | '.join(texts())[:300]
    ok = 'dial' in t.lower() if want == 'dialer' else 'lab.suomi' in t
    if want == 'dialer': ok = ok and n in re.sub(r'\D', '', ' '.join(x.text for x in tree() if x.cls == 'EditText' or 'digits' in x.get('resource-id', '')) or seen)
    check(f'{name}: {n} Enter leads to the {want}', ok, f'{t} [{s}] {seen}'); no_call(f'{name}: {n}'); key('HOME')


def dial():
    for n in ('112', '911'): digits(n, 'free', 'dialer')
    r = cases('digits', [('11', '', None), ('112', '', None), ('100', '', None), ('100+5', '', {'tip': '= 105$'}), ('100 km in mi', '', {'tip': r'= 62\.1'}), ('1123', '', None), ('112 ', '', None), ('١١٢', '', None)])
    focus(True)
    for n in ('112', '911'): digits(n, 'focus', 'dialer')
    install(build('suomi.apk')); time.sleep(3); key('HOME'); time.sleep(1)
    digits('112', 'focus with 112 Suomi', 'dialer'); digits('911', 'focus with 112 Suomi', 'dialer')
    focus(False); digits('112', 'free with 112 Suomi', 'app'); digits('911', 'free with 112 Suomi', 'dialer')
    focus(True, 'lab.suomi'); digits('112', 'focus that allows 112 Suomi', 'app'); focus(False)


# Network
def rules():
    adb('push', build('nsc.jar'), '/data/local/tmp/nsc.jar')
    r = sh(f'CLASSPATH=/data/local/tmp/nsc.jar app_process / Nsc {PKG} https://www.ecb.europa.eu/stats/eurofxref/eurofxref-daily.xml https://ecb.europa.eu/ "https://api.open-meteo.com/v1/forecast?latitude=58.40&longitude=26.70&current_weather=true" "https://geocoding-api.open-meteo.com/v1/search?name=Tartu" https://pilves.github.io/parem-launcher/wallpapers.json https://images.unsplash.com/ https://images.pexels.com/ https://example.com/', timeout=120)
    lines = r.split('\n')
    for l in lines: check('rules', None, l)
    check('no cleartext anywhere', 'cleartext true' not in r and 'cleartext in general false' in r, r[:300])
    check('only the ECB host has the extra root', all((' E46' in l) == l.startswith('www.ecb') for l in lines if ' roots ' in l) if API < 35 else None, [l for l in lines if ' E46' in l])


def currency_live():
    check('date', None, sh('date'))
    batch([dict(q='100 eur in usd', wait=500)]); shot('live-first'); r = batch([dict(q='100 eur in usd', wait=9000)])[0]; s = shot('live-later')
    check('100 eur in usd', bool(re.search(r'≈ \d+\.\d\d USD · ECB 20', brief(r))), f'{brief(r)} [{s}]')
    cases('live', [('100 eur in usd', 'tip', {'tip': r'USD · ECB 20'}), ('1,234.56 usd in eur', '', {'tip': r'≈ [\d,.\s]+ EUR · ECB'}), ('1,500 eur in jpy', '', {'tip': 'JPY'})]); shot('live-grouped')


def slowly(step):
    """Android 10 hands the helper an old screen now and then, so read it with uiautomator."""
    def run():
        if API > 29: return step()
        lab.tree = kit.tree = globals()['tree'] = slow_tree
        try: step()
        finally: lab.tree = kit.tree = globals()['tree'] = fast_tree; ready()
    run.__name__ = step.__name__; return run


def city():
    good, note = weather_try('Tartu'); s = shot('home weather'); check('temperature on Home', good, f'{note} {texts(pkg=PKG)} [{s}]')


def weather_try(name):
    """Search a city, choose it and wait for the temperature. Says how long each step took."""
    topic('Home screen'); tap('Weather'); time.sleep(0.8)
    if find('Change city…'): tap('Change city…'); time.sleep(0.8)
    tap('Search city', exact=False); type_text(name); began = time.time(); n = []
    while time.time() - began < 25 and not n:
        time.sleep(0.7); n = [x for x in tree() if x.pkg == PKG and x.text.split('\n')[0] == name and x.cls != 'EditText']
    found = time.time() - began; shot('weather results ' + name)
    if not n: key('HOME'); return False, f'{name}: no result after {found:.0f}s: {texts(pkg=PKG)[-3:]}'
    tap(n[0]); time.sleep(0.6); key('HOME'); began = time.time(); stored = {}
    while time.time() - began < 32:
        stored = {k: v for k, v in (pref() or {}).items() if k.startswith('WEATHER_') and k not in ('WEATHER_LAT', 'WEATHER_LNG', 'WEATHER_ENABLED')}
        if 'WEATHER_LAST_FETCHED' in stored: break
        time.sleep(0.5)
    took = time.time() - began; time.sleep(1.5); shown = any('°' in t for t in texts(pkg=PKG))
    return shown, f'{name}: city after {found:.1f}s, reply stored after {took:.1f}s, {stored}'


def weather_off(): topic('Home screen'); tap('Weather'); time.sleep(0.6); tap('Turn off'); time.sleep(0.6); key('HOME')


def weather_builds():
    """The same tries with both builds, with the packets on the wire beside them."""
    adb('push', build('nsc.jar'), '/data/local/tmp/nsc.jar'); check('addresses', None, sh('ping -c1 -W2 api.open-meteo.com | head -1; ping6 -c1 -W2 api.open-meteo.com 2>&1 | head -2; ip -6 route | head -4'))
    trace = subprocess.Popen(['adb', 'shell', "tcpdump -n -tttt -l -i any 'port 53 or port 443'"], stdout=(OUT / 'packets.txt').open('w'), stderr=subprocess.STDOUT)
    for tag in ('new', 'old', 'new'):
        if tag == 'old' or USED: parem(tag)
        USED.append(tag); out = []
        for name in ('Tartu', 'Riga', 'Oslo', 'Turku'):
            t = sh('date +%T'); good, note = weather_try(name); out.append((good, t, note)); r = sh(f'CLASSPATH=/data/local/tmp/nsc.jar app_process / Nsc {PKG} "https://api.open-meteo.com/v1/forecast?latitude=58.40&longitude=26.75&current_weather=true"', timeout=60)
            check(f'{tag}: {name}', good, f'{t} {note} | own request {r.split("=> ")[-1]}'); weather_off()
    trace.terminate()


USED = []


def daily_photo():
    before = shot('before the photo'); topic('Appearance'); tap('Daily new wallpaper'); time.sleep(0.6); shot('daily sheet'); tap('Turn on'); time.sleep(0.5); key('HOME')
    for i in range(12):
        time.sleep(3); p = {k: v for k, v in (pref() or {}).items() if 'WALLPAPER' in k}
        if any('images.' in str(v) for v in p.values()): break
    time.sleep(3); after = shot('home with the photo'); check('daily photo set', any('images.' in str(v) for v in p.values()), f'{p} [{before} {after}]')
    topic('Appearance'); tap('Daily new wallpaper'); time.sleep(0.6); shot('daily sheet on'); check('source offered', None, texts(pkg=PKG)[:12]); key('HOME')


def http_site():
    """A shortcut to an address without encryption still goes to the browser as typed."""
    stock(False); catcher('Web'); key('HOME'); time.sleep(1); tap('Add shortcut'); time.sleep(0.8); tap('Add website…'); time.sleep(0.8); shot('website form', dump=True)
    f = next((x for x in tree() if x.pkg == PKG and x.cls == 'EditText'), None); tap(f); type_text('http://example.com/a?b=1'); time.sleep(0.5); shot('website typed', dump=True)
    b = next((x for x in tree() if x.pkg == PKG and x.text.split('\n')[0] in ('Save', 'Add', 'Add shortcut')), None); tap(b) if b else key('ENTER'); time.sleep(1); key('HOME'); time.sleep(1); shot('website on Home', dump=True)
    last(); n = next((x for x in tree() if x.pkg == PKG and 'example' in x.text), None)
    if n: tap(n); time.sleep(2)
    got = last(); shot('website opened'); check('http address reaches the browser unchanged', '"http:\\/\\/example.com\\/a?b=1"' in got or 'http://example.com/a?b=1' in got, got[:300]); stock(True); catcher('Web', False); key('HOME')


# Without a search app
def quiet_chrome():
    """Skip Chrome's first questions."""
    sh('echo "chrome --disable-fre --no-default-browser-check --no-first-run" > /data/local/tmp/chrome-command-line; chmod 644 /data/local/tmp/chrome-command-line; am set-debug-app --persistent com.android.chrome')


def swipe_down(name, wait=2.5):
    key('HOME'); time.sleep(1); swipe(0.5, 0.45, 0.5, 0.8, 180); time.sleep(wait); s = shot(name + '-search-gesture'); return top(), s, texts()[:8]


def own_list(name):
    t, s, seen = swipe_down(name); up = cast('lab.PING'); check(f'{name}: the gesture opens Parem\'s own search', PKG in t and any(x.cls == 'EditText' for x in tree()), f'{t} {up} {seen} [{s}]'); key('HOME')


def typed_out(q, name, wait=6):
    # At once, or the first letter alone could open an app of the image.
    r = batch([dict(q=q, act='enter', after=900, paste=True)])[0]; s1 = shot(name + '-just-after'); time.sleep(wait); s = shot(name, dump=True)
    return r, top(), f'{brief(r)} -> {top()} [{s1} {s}] ' + ' | '.join(texts())[:500]


def browser_words():
    """Exactly what the browser is given, with a stand-in for it."""
    setprefs(SWIPE_DOWN_ACTION=1); google(False); sh('pm disable com.android.chrome'); catcher('Web'); key('HOME'); time.sleep(2)
    cases('browser', [
        ('what is tea', '', {'tip': 'Search the web: what is tea$'}), ('what is tea', 'enter', {'to': 'Web', 'data': 'https://www.google.com/search?q=what+is+tea'}), ('what is tea', 'tip', {'to': 'Web', 'q': 'what is tea'}), ('tea & milk? 100% #1 õ', 'enter', {'to': 'Web', 'q': 'tea & milk? 100% #1 õ'}),
        ('東京 天気', 'enter', {'to': 'Web', 'q': '東京 天気'}), (' weather tallinn', 'enter', {'to': 'Web', 'q': 'weather tallinn'}), ('!w calm', 'enter', {'to': 'Web', 'data': 'https://duckduckgo.com/?q=%21w+calm'})])
    own_list('catcher'); browser_focus('stand-in')


def hidden_name():
    n = None
    for t in range(3):
        key('HOME'); swipe(0.5, 0.8, 0.5, 0.3); time.sleep(1.2); Keys('zo'); n = next((x for x in tree() if x.pkg == PKG and x.text.startswith('Zorba Maps') and x.cls != 'EditText'), None)
        if n: break
    hold(n); time.sleep(0.6); tap('Manage app', scroll=False); time.sleep(0.6); shot('manage app'); tap('Hide from app list', scroll=False); time.sleep(1); key('HOME')
    r = cases('hidden name', [('zorba maps', '', None), ('zorba maps', 'enter', None), ('zorba m', 'enter', None), ('maps', 'enter', None), ('!zorba maps', 'enter', None)])
    for x in r:
        if 'zorba' in x['q']: check(f'hidden: {x["q"]!r} stays on the phone', not x.get('got') and x.get('front') == PKG, brief(x))
    batch([dict(q='zorba maps')]); shot('hidden-name')
    key('HOME'); cases('hidden name, asked for with a space', [(' zorba maps', 'enter', None)]); key('HOME'); cases('hidden name, the line tapped', [('zorba map', 'tip', None)]); shot('hidden-page'); key('HOME')


def Keys(s): cast('lab.TEXT', t=b64(s)); time.sleep(0.5 + 0.1 * len(s))


def browser_focus(who):
    focus(True, '')
    for q in ('what is tea', ' weather tallinn'):
        r = batch([dict(q=q, act='enter', after=300)])[0]; s = shot(f'focus-{who}-{q}'); time.sleep(2)
        check(f'Focus blocks {q!r}, {who}', not r.get('got') and PKG in top(), f'{brief(r)} -> {top()} {last()[:80]} [{s}]'); key('HOME')
    if who in ('Google app', 'finder'): t, s, seen = swipe_down('focus-' + who, 1); check(f'Focus blocks the gesture, {who}', PKG in t and not any(x.cls == 'EditText' for x in tree()), f'{t} {seen} [{s}]')
    else: own_list('focus-' + who)
    focus(False)


def chrome():
    catcher('Web', False); sh('pm enable com.android.chrome'); quiet_chrome(); time.sleep(3); key('HOME')
    check('search handlers with Chrome', None, sh('cmd package query-activities --brief -a android.intent.action.WEB_SEARCH').replace('\n', ' '))
    r, t, d = typed_out('what is tea', 'chrome', 9); check('typed search opens Chrome', 'chrome' in t, d); key('HOME'); own_list('chrome'); browser_focus('Chrome')


def finder():
    install(build('finder.apk')); time.sleep(3); key('HOME'); check('launcher icon', None, sh('cmd package query-activities --brief -a android.intent.action.MAIN -c android.intent.category.LAUNCHER lab.finder'))
    r, t, d = typed_out('what is tea', 'finder', 2); check('a search app without an icon is found', 'lab.finder' in t and 'Finder got [what is tea]' in d, d); key('HOME')
    t, s, seen = swipe_down('finder'); check('the gesture opens that app', 'lab.finder' in t, f'{t} {seen} [{s}]'); key('HOME')
    browser_focus('finder') if API != 29 else None; adb('uninstall', 'lab.finder'); time.sleep(2)


def with_google():
    google(True); key('HOME'); time.sleep(2); check('search handlers with the Google app', None, sh('cmd package query-activities --brief -a android.intent.action.WEB_SEARCH').replace('\n', ' '))
    r, t, d = typed_out('what is tea', 'google', 8); check('typed search opens the Google app', GOOGLE in t, d); key('HOME')
    t, s, seen = swipe_down('google', 5); check('the gesture opens the Google app', GOOGLE in t, f'{t} {seen} [{s}]'); key('HOME'); browser_focus('Google app'); google(False)


# Right to left
def rtl():
    stock(False); catcher('Phone'); catcher('Web'); seeds()
    for tag in ('ar-EG', 'he-IL'):
        speak(tag); key('HOME'); time.sleep(3); shot(f'{tag}-home')
        word = 'مرحبا يا صديقي' if tag[0] == 'a' else 'שלום חבר'
        name = 'خرائط' if tag[0] == 'a' else 'מפות'
        key('HOME'); swipe(0.5, 0.8, 0.5, 0.3); time.sleep(1.5); shot(f'{tag}-00-empty', dump=True)
        for q in ('100 - 30', '١٠٠ - ٣٠', '-5+3', '2^10', '12*3+4', '+372 5551 2345', '0612 3456', word, name[:2], 'zo', '100 eur in usd', '112', 'zorba x', word + ' 2027', '5 km to mi'):
            r = batch([dict(q=q, paste=True, wait=700)])[0]; s = shot(f'{tag}-{q}'); check(f'{tag}: {q!r}', None, f'{brief(r)} field {r.get("field")!r} [{s}]')
        for side, value in (('centre', 17), ('end', 0x800005)):
            setprefs(APP_LABEL_ALIGNMENT=value); key('HOME'); batch([dict(q='zo', paste=True)]); shot(f'{tag}-align-{side}-zo'); key('HOME'); swipe(0.5, 0.8, 0.5, 0.3); time.sleep(1.3); shot(f'{tag}-align-{side}-empty')
        setprefs(APP_LABEL_ALIGNMENT=0x800003)
    speak('en-US'); key('HOME'); time.sleep(2)
    for side, value in (('left', 0x800003), ('right', 0x800005)):
        setprefs(APP_LABEL_ALIGNMENT=value); key('HOME'); time.sleep(1)
        for q in ('', '100 - 30'):
            if q: batch([dict(q=q, paste=True)])
            else: key('HOME'); swipe(0.5, 0.8, 0.5, 0.3); time.sleep(1.3)
            shot(f'en-{side}-{q or "empty"}')
    setprefs(APP_LABEL_ALIGNMENT=0x800003)


def seeds():
    if 'CURRENCY_RATES' not in (pref() or {}): seed_rates()


# Typing
def words():
    plain_apps(); names = ('dar', 'dark', 'dark theme', 'contact search', 'clock and date', 'gestures', 'appearance', 'wallpaper', 'app info', 'screen time', 'mindful pause')
    for r in batch([dict(q=q, gap=160, wait=700) for q in names]): check('typed: ' + r['q'], not r.get('typed') and r.get('front') == PKG, brief(r))
    batch([dict(q='dar', gap=160)]); shot('typed-dar')
    for q in names[2:]:
        r = batch([dict(q=q, gap=60, act='tip', after=1800)])[0]; s = shot('went-' + q); check('leads to: ' + q, None, f'{brief(r)} -> {texts(pkg=PKG)[:9]} [{s}]'); key('HOME')


def numbers():
    for n in ('com.google.android.dialer', 'com.android.dialer'): sh('pm disable ' + n)
    catcher('Phone'); catcher('Web'); seeds()
    def tel(n): return {'to': 'Phone', 'action': 'android.intent.action.DIAL', 'ssp': n}
    cases('amounts', [('1,234.56 usd in eur', 'tip', {'tip': r'≈ 1[,.\s]?\d{3}\.\d\d EUR|≈ 9\d\d\.\d\d EUR|≈ 1\d{3}\.\d\d EUR'}), ('100 km/h in mph', 'tip', {'tip': r'= 62\.13\d* mph$'}), ('20 °C in F', '', {'tip': '= 68 °F$'}), ('1,000,000 m in km', '', {'tip': '= 1000 km$'}),
        ('030/1234567', 'enter', {'tip': 'Call: 030/1234567$', **tel('0301234567')}), ('555-1234', 'enter', {'tip': 'Call: 555-1234$', **tel('5551234')}), ('555-1234', 'tip', tel('5551234')), ('555 - 1234', '', {'tip': '= -679$'}), ('24/12/2026', '', None), ('10/4', '', {'tip': r'= 2\.5$'}), ('1,200/3', '', {'tip': '= 400$'})])
    for q in ('1,234.56 usd in eur', '100 km/h in mph', '030/1234567', '555-1234'): batch([dict(q=q)]); shot('number-' + q)
    key('HOME')


# The app menu
def menu_start():
    check('root', None, root()); finish_setup(); adb('push', build('inj.jar'), '/data/local/tmp/inj.jar'); bars.W, bars.H = size(); check('build', None, f"{version()} {sh('settings get secure default_input_method')} {size()}")


def keyboard_up(seconds=8):
    end = time.time() + seconds
    while time.time() < end:
        if 'mInputShown=true' in sh('dumpsys input_method | grep mInputShown'): time.sleep(1.2); return True
        time.sleep(0.3)
    return False


def menu_low():
    w, h = size(); rests = []
    for i, typed in enumerate(('', 'c', '')):
        key('HOME'); time.sleep(1); swipe(0.5, 0.8, 0.5, 0.3); up = keyboard_up()
        if typed: type_text(typed); time.sleep(1)
        n = next((x for x in tree() if x.pkg == PKG and x.cls == 'TextView' and x.text.startswith(('Calendar', 'Camera', 'Contacts', 'Chrome')) and x.box[3] < h * 0.6), None)
        shot(f'menu-{i}-before'); x, y = n.centre; bars.burst(f'menu{i}', f's {x} {y} {x} {y} 700', 12)
        time.sleep(2); s = shot(f'menu-{i}-rest', dump=True); sheet = [v for v in tree() if v.pkg == PKG and v.text]
        low = max((v.box[3] for v in sheet), default=0); rests.append((up, n.text, low)); check(f'app menu {i} rests at the bottom', low > h * 0.86, f'keyboard before {up}, lowest text ends at {low} of {h}: {sheet[-1:]} [{s}]')
    r = next((x for x in tree() if x.pkg == PKG and x.text.startswith('Rename')), None)
    tap(r); up = keyboard_up(); f = [x for x in tree() if x.pkg == PKG]; s = shot('rename', dump=True); check('rename shows its field and Save above the keyboard', up and any(x.cls == 'EditText' for x in f), f'{up} {[(x.text, x.box) for x in f if x.text]} [{s}]'); key('BACK'); key('BACK'); key('HOME')
    topic('Home screen'); tap('Weather'); time.sleep(0.8); tap('Search city', exact=False); up = keyboard_up(); type_text('Riga'); time.sleep(5); s = shot('weather above the keyboard', dump=True); check('weather sheet with the keyboard', None, f'{up} {[(x.text, x.box) for x in tree() if x.pkg == PKG and x.text][:8]} [{s}]'); key('HOME')
    kit.home_menu(); tap('Widgets', scroll=False); time.sleep(1); tap('Add widget'); time.sleep(3); f = next((x for x in tree() if x.pkg == PKG and x.cls == 'EditText'), None); f and tap(f); up = keyboard_up(5); s = shot('add widget above the keyboard', dump=True); check('Add widget with the keyboard', None, f'{up} [{s}]'); key('HOME')


# Films, small windows and Recents
def film_start():
    begin(); plain_apps(); sh('am start -a android.settings.SETTINGS'); sh('screenrecord --size 360x800 --bit-rate 1000000 --time-limit 8 /data/local/tmp/clip.mp4; chmod 644 /data/local/tmp/clip.mp4', timeout=40); check('clip', None, sh('ls -l /data/local/tmp/clip.mp4')); install(build('video.apk')); key('HOME')


def vid(since=''): return sh('logcat -d -v raw -s LABVID:I').split('\n')


def films(tag):
    for kind in ('Plain', 'Pip', 'Auto'):
        comp = f'lab.video/.{kind}'; small = kind != 'Plain' and (kind == 'Pip' or API >= 31); adb('logcat', '-c')
        a = do('start ' + comp, 'nap 3000', 'see playing', 'home', 'nap 300', 'see soon', 'nap 2500', 'see later'); s = shot(f'{tag}-{kind}-home'); log1 = vid()
        end = a[-1]; own = [w for w in end['windows'] if w.startswith(PKG)]; pip = [w for w in end['windows'] if 'lab.video small' in w]
        check(f'{tag} {kind}: Home drawn after Home', bool(own), f'{a} [{s}]')
        if small: check(f'{tag} {kind}: small window over Home', bool(pip), end['windows'])
        else: check(f'{tag} {kind}: the film stopped', any(' stop ' in l for l in log1), '')
        (OUT / f'video-{tag}-{kind}.txt').write_text('\n'.join(log1)); check(f'{tag} {kind}: events', None, ' / '.join(l for l in log1 if ' tick ' not in l)[:900])
        if small:
            r = batch([dict(q='zz', paste=True)])[0]; s = shot(f'{tag}-{kind}-typing'); check(f'{tag} {kind}: Parem takes typing beside the small window', r.get('front') == PKG and r.get('field') == 'zz', f'{brief(r)} [{s}]')
            t = [int(l.split()[-1]) for l in vid() if ' tick ' in l][-3:]; check(f'{tag} {kind}: the film runs on', len(set(t)) > 1, t)
        b = do('home', 'nap 800', 'start ' + comp, 'nap 2500', 'see again', 'home', 'nap 2500', 'see end'); s = shot(f'{tag}-{kind}-second')
        check(f'{tag} {kind}: opens again and Home returns', any('lab.video ' in w and 'small' not in w for w in b[0]['windows']) and any(w.startswith(PKG) for w in b[-1]['windows']), f'{b} [{s}]')
        sh('am force-stop lab.video'); time.sleep(1)


def films_cold(tag):
    """The timed Home press with an app that may become a small window."""
    for kind in ('Pip',):
        stuck, missing = [], []
        for d in range(120, 600, 20):
            sh('am force-stop lab.video'); time.sleep(0.4)
            a = do('home', 'nap 900', f'start lab.video/.{kind}', f'nap {d}', 'home', 'nap 2300', 'see a', 'home', 'nap 2000', 'see b')
            there = [any(w.startswith(PKG) for w in x['windows']) for x in a]
            if not all(there): (stuck if not there[-1] else missing).append(d)
            if len(stuck) == 1 and not there[-1]: s = shot(f'{tag}-{kind}-cold-stuck')
            if not there[-1]: key('SLEEP'); time.sleep(1.5); key('WAKEUP'); sh('wm dismiss-keyguard'); time.sleep(1.5)
        check(f'{tag} {kind}: cold start and Home', not stuck and not missing, f'24 tries, stuck {stuck}, late {missing}')
    sh('am force-stop lab.video')


def recents(tag):
    app = files(); own = sh(f'cmd package resolve-activity --brief -c android.intent.category.LAUNCHER {app}').split()[-1]; bad = []
    for d in (60, 150, 300, 500, 900):
        a = do('start ' + own, 'nap 1800', 'recents', f'nap {d}', 'home', 'nap 2500', 'see home'); ok = any(w.startswith(PKG) for w in a[-1]['windows']) and a[-1]['front'] == PKG
        if not ok: bad.append((d, a[-1])); shot(f'{tag}-recents-{d}')
    check(f'{tag}: app, Recents, Home', not bad, bad); bad = []
    for d in (60, 200, 500, 1200):
        a = do('start ' + own, 'nap 1500', 'home', f'nap {d}', 'recents', 'nap 1800', 'see recents'); s = shot(f'{tag}-home-recents-{d}'); n = size(); lab.sh(f'input tap {int(n[0] * 0.05)} {int(n[1] * 0.4)}'); time.sleep(2.5)
        b = do('see card'); s2 = shot(f'{tag}-card-{d}'); c = do('home', 'nap 2000', 'see home')
        if not (app in str(b[-1]['windows']) and any(w.startswith(PKG) for w in c[-1]['windows'])): bad.append((d, a[-1], b[-1], c[-1], s, s2))
    check(f'{tag}: Home, Recents, the card and Home', not bad, bad)
    a = do('start ' + own, 'nap 1500', 'start com.android.settings/.Settings', 'nap 2500', 'recents', 'nap 250', 'recents', 'nap 2500', 'see twice', 'home', 'nap 2000', 'see home'); shot(f'{tag}-recents-twice'); check(f'{tag}: Recents twice, then Home', any(w.startswith(PKG) for w in a[-1]['windows']), a)


def where(home):
    """What the display really shows: home, recents, the app, a loose card or nothing."""
    a = do('see now')[-1]; w = a['windows']; full = size()[1] * 0.9
    def tall(x): b = list(map(int, re.findall(r'-?\d+', x.split(' ', 1)[1]))); return b[3] - b[1] > full
    if any(x.startswith(home + ' ') and tall(x) for x in w): return 'home'
    if any('launcher' in x and not x.startswith(home) for x in w): return 'recents'
    if any(tall(x) for x in w): return 'app'
    return 'loose card' if w else 'blank'


def leave(tag, home):
    """Three ways to Home that go through Recents, with what one more Home press does when it went wrong."""
    component = f'{PKG}/{ACTIVITY}' if home == PKG else f'{home}/lab.home.Home'
    sh('cmd package set-home-activity ' + component); time.sleep(1); key('HOME'); time.sleep(3)
    app = files(); own = sh(f'cmd package resolve-activity --brief -c android.intent.category.LAUNCHER {app}').split()[-1]; w, h = size()
    up = f'input swipe {w // 2} {h - 4} {w // 2} {h // 2} 120'; pictured = set()
    def tries(name, plan):
        seen = []
        for d, go in plan:
            go(); time.sleep(2.2); got = where(home); after = ''
            if got != 'home':
                if (name, got) not in pictured: pictured.add((name, got)); shot(f'{tag}-{name}-{got}')
                key('HOME'); time.sleep(1.8); after = where(home)
                if after != 'home': key('SLEEP'); time.sleep(1.5); key('WAKEUP'); sh('wm dismiss-keyguard'); time.sleep(1.5); key('HOME'); time.sleep(1.5)
            seen.append((d, got, after))
        odd = [x for x in seen if x[1] != 'home']
        check(f'{tag}: {name}', not odd, f'{len(seen)} tries, {len(odd)} not Home; delay, seen, after one more Home: {odd}')
    n = 8 if home != PKG else 12
    tries('swipe up from an app', [(0, lambda: (do('start ' + own, 'nap 1300'), sh(up)))] * n)
    tries('swipe up while an app starts', [(d, lambda d=d: sh(f'am force-stop {app}; sleep 0.4; am start -n {own} > /dev/null; sleep {d / 1000}; {up}')) for d in range(0, 50 * n, 50)])
    tries('Recents and then Home', [(d, lambda d=d: do('start ' + own, 'nap 1500', 'recents', f'nap {d}', 'home')) for d in [60, 100, 150, 200, 250, 300, 400, 500] * (1 if home != PKG else 3)])


def leaving():
    check('navigation', None, 'mode ' + sh('settings get secure navigation_mode'))
    leave('new', PKG)
    for n in ('homea', 'homeb'): install(str(next(pathlib.Path('apk').rglob(n + '.apk')))); leave({'homea': 'bare', 'homeb': 'bare with the attribute'}[n], 'lab.' + n)
    parem('old'); leave('old', PKG)


def swiping():
    """Home by the swipe gesture, with both builds in turn. Counts only swipes Android took as Home."""
    adb('push', build('inj.jar'), '/data/local/tmp/inj.jar'); w, h = size(); app = files(); sums = {}
    own = sh(f'cmd package resolve-activity --brief -c android.intent.category.LAUNCHER {app}').split()[-1]
    inject = f'CLASSPATH=/data/local/tmp/inj.jar app_process /system/bin Inj w 1 s {w // 2} {h - 5} {w // 2} {int(h * 0.4)} 170'
    order = ('new', 'old', 'new', 'old') if int(LEG['n']) % 2 else ('old', 'new', 'old', 'new'); check('navigation', None, 'mode ' + sh('settings get secure navigation_mode'))
    for block, tag in enumerate(order):
        if block or tag == 'old': parem(tag)
        for kind, delays in (('warm', [1500] * 12), ('cold', list(range(0, 720, 60)))):
            for d in delays:
                since = sh('date +"%m-%d %H:%M:%S.000"'); time.sleep(1.1)
                go = f'am start -n {own} > /dev/null; sleep {d / 1000}; {inject}'
                sh((f'am force-stop {app}; sleep 0.4; ' if kind == 'cold' else '') + go); time.sleep(2.3); got = where(PKG)
                asked = sh(f'logcat -d -T "{since}" -s ActivityTaskManager:I | grep START | grep -c "category.HOME"').strip()[-2:].strip(); later = ''
                if got != 'home':
                    stem = shot(f'{tag}-{kind}-{d}-{got}') if asked != '0' else ''; time.sleep(3); later = where(PKG); stem2 = shot(f'{tag}-{kind}-{d}-later-{later}') if asked != '0' else ''
                    if later != 'home': key('HOME'); time.sleep(1.5)
                    later += f' [{stem} {stem2}]' if stem else ''
                sums.setdefault((tag, kind), []).append((block, d, asked, got, later))
    for (tag, kind), all_ in sorted(sums.items()):
        took = [x for x in all_ if x[2] != '0']; bad = [x for x in took if x[3] != 'home']
        check(f'{tag} {kind}: swipe up', not bad, f'{len(all_)} swipes, {len(took)} taken as Home, {len(bad)} of these without Home; block, delay, asked, seen, later: {bad}; not taken: {[(x[0], x[1], x[3]) for x in all_ if x[2] == "0"]}')


def films_new(): films('new'); recents('new'); films_cold('new')
def films_old(): parem('old'); films('old'); recents('old'); films_cold('old')


PARTS = {'catch': [live_rates, start_after_live, readme, currency, quick, phone_web, looks],
      'real': [start_real, real_clock, real_event, real_phone_web, real_keyboard],
      'calendar': [start_real, calendars],
      'language': [start_catch, languages],
      'net': [live_rates, plain_apps, typed_settings],
      'dial': [begin, dial], 'net': [begin, network, rules, currency_live, slowly(city), slowly(daily_photo), http_site], 'weather': [begin, weather_builds], 'black': [cold_setup, black],
      'browser': [begin, browser_words, hidden_name, chrome, finder, with_google], 'rtl': [begin, rtl],
      'typing': [begin, words, numbers], 'menu': [menu_start, menu_low], 'leaving': [cold_setup, leaving], 'swiping': [cold_setup, swiping], 'films': [film_start, films_new, films_old],
      'cold-turns': [cold_setup, cold_turns], 'cold-again': [cold_setup, cold_again, flash], 'flash': [cold_setup, flash_compare],
      'race': [start, race_cold, no_search_app, calendars],
      'people': [start_catch, contacts_prepare, contacts_refuse, contacts_allow, contacts_revoke, history, offline, no_search_app]}

# "a,b" runs two parts on one emulator, setting it up once.
both = [step for part in LEG['part'].split(',') for step in PARTS[part]]
main([step for n, step in enumerate(both) if step not in both[:n]])
