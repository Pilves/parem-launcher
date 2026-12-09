package com.parem.launcher.data

object Constants {
    // Add the length filter after setText(existing name): names saved before the
    // limit can be longer, and filtering first would cut them on the next save.
    const val MAX_HOME_NAME_LENGTH = 40

    object Key {
        const val FLAG = "flag"
        const val RENAME = "rename"
        const val QUERY = "query"
        // Letter a FLAG_SET_GESTURE_LETTER_APP pick maps; travels with the flag so it survives process death
        const val LETTER = "letter"
        // View id of the settings row the omnibox opens Settings at
        const val SETTING = "setting"
    }

    object Dialog {
        const val GRAYSCALE_USAGE_ACCESS = "GRAYSCALE_USAGE_ACCESS"
        const val GRAYSCALE_DEFAULT_HOME = "GRAYSCALE_DEFAULT_HOME"
    }

    object WidgetPlacement {
        const val ABOVE = 0
        const val BELOW = 1
    }

    object DateTime {
        const val OFF = 0
        const val ON = 1
        const val DATE_ONLY = 2

        fun isTimeVisible(dateTimeVisibility: Int): Boolean {
            return dateTimeVisibility == ON
        }

        fun isDateVisible(dateTimeVisibility: Int): Boolean {
            return dateTimeVisibility == ON || dateTimeVisibility == DATE_ONLY
        }
    }

    object SwipeDownAction {
        const val SEARCH = 1
        const val NOTIFICATIONS = 2
    }

    // Stored and exported as plain ints: append only, never renumber. A new
    // value must also widen the ranges in SettingsImport.validate, or an export
    // that uses it is rejected whole. executeGestureAction must handle every
    // value an import can put on any gesture, QUIET_LIST on double tap included.
    object GestureAction {
        const val OPEN_APP = 0
        const val OPEN_NOTIFICATIONS = 1
        const val OPEN_SEARCH = 2
        const val LOCK_SCREEN = 3
        const val OPEN_CAMERA = 4
        const val TOGGLE_FLASHLIGHT = 5
        const val NONE = 6
        // Swipe left/right only; the double-tap picker never offers it
        const val QUIET_LIST = 7
        const val FOCUS_25_MIN = 8
        const val TOGGLE_GRAYSCALE = 9
    }

    val CLOCK_APP_PACKAGES = arrayOf(
        "com.google.android.deskclock", //Google Clock
        "com.sec.android.app.clockpackage", //Samsung Clock
        "com.oneplus.deskclock", //OnePlus Clock
        "com.miui.clock", //Xiaomi Clock
    )

    const val WALL_TYPE_LIGHT = "light"
    const val WALL_TYPE_DARK = "dark"

    const val FLAG_LAUNCH_APP = 100
    const val FLAG_HIDDEN_APPS = 101

    const val FLAG_SET_HOME_APP_1 = 1
    const val FLAG_SET_HOME_APP_8 = 8

    const val FLAG_SET_SWIPE_LEFT_APP = 11
    const val FLAG_SET_SWIPE_RIGHT_APP = 12
    const val FLAG_SET_CLOCK_APP = 13
    const val FLAG_SET_CALENDAR_APP = 14

    const val FLAG_SET_DOUBLE_TAP_APP = 30
    const val FLAG_SET_GESTURE_LETTER_APP = 40
    // Opens the picked app's notification settings ("Make silent")
    const val FLAG_PICK_SILENT_APP = 50

    const val APPWIDGET_HOST_ID = 1024

    // Bump to re-show onboarding after major feature additions
    const val ONBOARDING_VERSION = 3

    const val ONE_DAY_IN_MILLIS = 86400000L
    const val ONE_HOUR_IN_MILLIS = 3600000L
    const val ONE_MINUTE_IN_MILLIS = 60000L

    const val MIN_ANIM_REFRESH_RATE = 10f

    const val URL_ABOUT_PAREM = "https://github.com/Pilves/parem-launcher"
    const val URL_PAREM_PRIVACY = "https://pilves.github.io/parem-launcher/privacy.html"
    const val URL_PAREM_GITHUB = "https://github.com/Pilves/parem-launcher"
    const val URL_WALLPAPERS = "https://pilves.github.io/parem-launcher/wallpapers.json"
    // Same size as the daily entries in wallpapers.json; the full originals decode to 60-81 MB
    const val URL_DEFAULT_DARK_WALLPAPER = "https://images.unsplash.com/photo-1512551980832-13df02babc9e?w=2000&q=99"
    const val URL_DEFAULT_LIGHT_WALLPAPER = "https://images.unsplash.com/photo-1515549832467-8783363e19b6?w=2000&q=99"
    const val URL_DUCK_SEARCH = "https://duckduckgo.com/?q="
    const val URL_GOOGLE_SEARCH = "https://www.google.com/search?q="

    const val DIGITAL_WELLBEING_PACKAGE_NAME = "com.google.android.apps.wellbeing"
    const val DIGITAL_WELLBEING_ACTIVITY = "com.google.android.apps.wellbeing.settings.TopLevelSettingsActivity"
    const val WALLPAPER_WORKER_NAME = "WALLPAPER_WORKER_NAME"


    object ThemeScheduleMode {
        const val MANUAL = 0
        const val SCHEDULED = 1
        const val SUNRISE_SUNSET = 2
    }
}
