#!/usr/bin/env bash
# Build a tiny home app to compare with: one line of text over the wallpaper.
set -e
B=$(ls -d "$ANDROID_HOME"/build-tools/*/ | sort -V | tail -1); J=$(ls -d "$ANDROID_HOME"/platforms/android-3[56]/ | tail -1)android.jar
mkdir -p tiny/src/t/home tiny/out; cd tiny
cat > AndroidManifest.xml <<'X'
<manifest xmlns:android="http://schemas.android.com/apk/res/android" package="t.home" android:versionCode="1">
 <uses-sdk android:minSdkVersion="29" android:targetSdkVersion="36"/>
 <application android:label="Tiny Home" android:theme="@android:style/Theme.Material.Wallpaper.NoTitleBar">
  <activity android:name=".Main" android:exported="true" android:launchMode="singleTask" android:screenOrientation="portrait"
   android:configChanges="orientation|screenSize|smallestScreenSize|screenLayout|density|fontScale|locale|layoutDirection|uiMode|keyboard|keyboardHidden|navigation">
   <intent-filter><action android:name="android.intent.action.MAIN"/><category android:name="android.intent.category.HOME"/>
    <category android:name="android.intent.category.DEFAULT"/><category android:name="android.intent.category.LAUNCHER"/></intent-filter>
  </activity>
 </application>
</manifest>
X
cat > src/t/home/Main.java <<'X'
package t.home;
public class Main extends android.app.Activity {
  protected void onCreate(android.os.Bundle b) { super.onCreate(b);
    android.widget.TextView v = new android.widget.TextView(this); v.setText("Tiny home"); v.setTextSize(34); v.setTextColor(0xffffffff);
    v.setGravity(android.view.Gravity.CENTER_VERTICAL); v.setPadding(60, 0, 0, 0); setContentView(v); }
}
X
"$B"aapt2 link -o out/t.apk -I "$J" --manifest AndroidManifest.xml
javac -source 11 -target 11 -cp "$J" -d out/c src/t/home/Main.java
"$B"d8 --min-api 29 --lib "$J" --output out out/c/t/home/Main.class
(cd out && zip -q t.apk classes.dex); "$B"zipalign -f 4 out/t.apk out/a.apk
keytool -genkeypair -keystore k.jks -storepass lablab -keypass lablab -alias k -keyalg RSA -dname CN=lab -validity 100 >/dev/null 2>&1
"$B"apksigner sign --ks k.jks --ks-pass pass:lablab --out ../apk/tiny.apk out/a.apk
ls -l ../apk/tiny.apk
