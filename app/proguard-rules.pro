# Preserve line number information for debugging stack traces.
-keepattributes SourceFile,LineNumberTable

# Hide the original source file name.
-renamesourcefileattribute SourceFile

# Keep WorkManager workers (instantiated via reflection)
-keep class com.parem.launcher.helper.ThemeScheduleWorker { *; }
-keep class com.parem.launcher.helper.WallpaperWorker { *; }
