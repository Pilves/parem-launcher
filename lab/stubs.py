"""Writes one manifest and icon per stub app. Only package, label and colour differ."""
import colorsys, pathlib, struct, sys, zlib
from xml.sax.saxutils import quoteattr
ODD = ['Банк', 'Карты и маршруты', 'Здоровье', 'Їжак', 'Ελληνικά', '微信', '支付宝', '音楽プレーヤー', '日本語辞書', '한국어 사전',
       'العربية', 'خرائط', 'עברית', 'מפות', 'हिन्दी', 'ไทย', 'தமிழ்', 'ქართული', 'Հայերեն', 'አማርኛ',
       'Äripäev', 'Õhtuleht', 'Üks', 'Žurnaal', 'Šokolaad', 'İstanbul', 'ışık', 'Ångström', 'Ñandú', 'Çilek',
       '🎵 Music', '👩‍👩‍👧‍👦 Family', '🇪🇪 Eesti', '𝕱𝖆𝖓𝖈𝖞', 'e\u0301cole', 'ﬁlters', '2048', '7 Minute Workout', '1.1.1.1', '#hashtag',
       '-minus-', '(brackets)', 'A', 'z', '  spaced  ', 'Two\\nlines', 'שלום Hello עולם', 'Hello مرحبا World', '\u202eReversed', '\u200b',
       'Zalgo Z̷̧̢̛̗a̶l̸̨g̵o̷', 'Donaudampfschifffahrtsgesellschaftskapitän',
       'Pneumonoultramicroscopicsilicovolcanoconiosis' * 3,
       'The Complete Official Companion Guide for Everything You Could Possibly Want to Do Today and Tomorrow and Also Next Week',
       'これは非常に長いアプリ名でありどこで折り返すべきか誰にもわからないものです', 'Same name', 'Same name', 'Same name', 'same name', 'SAME NAME']
A = 'Amber Birch Cedar Delta Ember Fable Grove Harbor Island Juniper Kettle Lantern Meadow Nimbus Orchid Pebble Quartz River Saffron Timber'.split()
B = 'Notes Player Bank Mail Maps Shop Timer Camera Weather Reader'.split()
labels = (ODD + [f'{a} {b}' for b in B for a in A])[:250]


def png(n, rgb):
    row = lambda y: b'\0' + b''.join(bytes((*[min(255, c * (x + y) // n) for c in rgb], 255)) for x in range(n))
    chunk = lambda k, d: struct.pack('>I', len(d)) + k + d + struct.pack('>I', zlib.crc32(k + d))
    return (b'\x89PNG\r\n\x1a\n' + chunk(b'IHDR', struct.pack('>IIBBBBB', n, n, 8, 6, 0, 0, 0))
            + chunk(b'IDAT', zlib.compress(b''.join(map(row, range(n))), 1)) + chunk(b'IEND', b''))


for i, label in enumerate(labels):
    d = pathlib.Path(sys.argv[1]) / f's{i:03d}'; (d / 'res/drawable-nodpi').mkdir(parents=True)
    rgb = [int(255 * c) for c in colorsys.hsv_to_rgb(i / 250, .7, 1)]
    (d / 'res/drawable-nodpi/i.png').write_bytes(png(512 if i % 25 == 0 else 144, rgb))
    (d / 'AndroidManifest.xml').write_text(f'''<manifest xmlns:android="http://schemas.android.com/apk/res/android" package="lab.stub.s{i:03d}" android:versionCode="1" android:versionName="1">
<uses-sdk android:minSdkVersion="29" android:targetSdkVersion="34"/>
<application android:hasCode="false" android:label={quoteattr(label)} android:icon="@drawable/i">
<activity android:name="android.app.Activity" android:exported="true"><intent-filter>
<action android:name="android.intent.action.MAIN"/><category android:name="android.intent.category.LAUNCHER"/></intent-filter></activity>
</application></manifest>''')
