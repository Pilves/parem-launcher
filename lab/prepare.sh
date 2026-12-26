#!/usr/bin/env bash
# Builds small marker apps apk/lab-{note,memo,extra,clock,store,home}.apk and apk/prof.jar.
set -euo pipefail
cd "$(dirname "$0")/helper"
bt=$(ls -d "$ANDROID_HOME"/build-tools/*/ | sort -V | tail -1); jar="$ANDROID_HOME/platforms/android-34/android.jar"
[ -f "$jar" ] || jar=$(ls "$ANDROID_HOME"/platforms/android-3*/android.jar | sort -V | tail -1)
work=$(mktemp -d); key=$work/key.jks; out=$(cd ../.. && pwd)/apk
keytool -genkeypair -keystore "$key" -storepass android -keypass android -alias k -keyalg RSA -dname CN=lab -validity 1000 2>/dev/null
mkdir "$work/classes"; javac -nowarn --release 11 -cp "$jar" -d "$work/classes" src/lab/*.java
"${bt}d8" --min-api 29 --lib "$jar" --output "$work" "$work"/classes/lab/*.class
(cd "$work" && zip -q "$out/prof.jar" classes.dex)
declare -A colour=([note]=ff8800 [memo]=22aa55 [extra]=3366ff [clock]=cc2244 [store]=888888 [home]=ffffff)
for n in note memo extra clock store home; do
  mkdir -p "$work/$n/drawable"
  echo "<shape xmlns:android=\"http://schemas.android.com/apk/res/android\" android:shape=\"oval\"><solid android:color=\"#${colour[$n]}\"/><size android:width=\"48dp\" android:height=\"48dp\"/></shape>" > "$work/$n/drawable/icon.xml"
  "${bt}aapt2" compile --dir "$work/$n" -o "$work/$n.zip"
  m=$work/AndroidManifest.xml; sed "s/lab.PKG/lab.$n/; s/LABEL/Lab ${n^}/" AndroidManifest.xml > "$m"
  if [ $n = clock ]; then sed -i 's|<!-- EXTRA -->|<intent-filter><action android:name="android.intent.action.SHOW_ALARMS"/><category android:name="android.intent.category.DEFAULT"/></intent-filter>|' "$m"; fi
  if [ $n = home ]; then sed -i 's|<!-- EXTRA -->|<intent-filter><action android:name="android.intent.action.MAIN"/><category android:name="android.intent.category.HOME"/><category android:name="android.intent.category.DEFAULT"/></intent-filter>|; s|android:exported="true">|android:exported="true" android:launchMode="singleTask" android:theme="@android:style/Theme.Material.Wallpaper.NoTitleBar">|' "$m"; fi
  if [ $n = store ]; then sed -i 's|<!-- RECEIVER -->|<receiver android:name="lab.Restore" android:exported="true"><intent-filter><action android:name="android.intent.action.UNARCHIVE_PACKAGE"/></intent-filter></receiver>|' "$m"; fi
  "${bt}aapt2" link -I "$jar" --manifest "$m" -o "$work/base.apk" "$work/$n.zip"
  (cd "$work" && zip -q base.apk classes.dex)
  "${bt}zipalign" -f 4 "$work/base.apk" "$work/aligned.apk"
  "${bt}apksigner" sign --ks "$key" --ks-pass pass:android --out "$out/lab-$n.apk" "$work/aligned.apk"
done
# The same app signed by someone else, and a large update that takes a while to install.
keytool -genkeypair -keystore "$work/other.jks" -storepass android -keypass android -alias k -keyalg RSA -dname CN=other -validity 1000 2>/dev/null
"${bt}apksigner" sign --ks "$work/other.jks" --ks-pass pass:android --out "$out/lab-memobad.apk" "$out/lab-memo.apk"
mkdir -p "$work/big/assets"; head -c 150000000 /dev/urandom > "$work/big/assets/fill"
sed "s/lab.PKG/lab.memo/; s/LABEL/Lab Memo/; s/versionCode=\"1\"/versionCode=\"2\"/" AndroidManifest.xml > "$work/AndroidManifest.xml"
"${bt}aapt2" link -I "$jar" --manifest "$work/AndroidManifest.xml" -o "$work/base.apk" "$work/memo.zip"
(cd "$work" && zip -q base.apk classes.dex); (cd "$work/big" && zip -q -0 "$work/base.apk" assets/fill)
"${bt}zipalign" -f 4 "$work/base.apk" "$work/aligned.apk"
"${bt}apksigner" sign --ks "$key" --ks-pass pass:android --out "$out/lab-memobig.apk" "$work/aligned.apk"
ls -la "$out"/lab-*.apk "$out"/prof.jar
