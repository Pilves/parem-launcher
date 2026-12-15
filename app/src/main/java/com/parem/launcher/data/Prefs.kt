package com.parem.launcher.data

import android.content.Context
import android.content.SharedPreferences
import android.view.Gravity
import androidx.appcompat.app.AppCompatDelegate
import androidx.core.content.edit
import com.parem.launcher.helper.CsvPairs
import com.parem.launcher.helper.FontChoice
import com.parem.launcher.helper.SettingsImport
import com.parem.launcher.helper.StoredEntries
import com.parem.launcher.helper.TextScale
import org.json.JSONObject
import kotlin.properties.ReadWriteProperty
import kotlin.reflect.KProperty

/** The single SharedPreferences file every feature manager reads and writes. */
fun Context.paremPrefs(): SharedPreferences = getSharedPreferences(Prefs.PREFS_NAME, 0)

class Prefs(context: Context) {
    companion object {
        const val PREFS_NAME = "com.parem.launcher"
        const val KEY_LAUNCHER_RECREATE_TIMESTAMP = "LAUNCHER_RECREATE_TIMESTAMP"

        // Registered types keep small JSON numbers from changing SharedPreferences types.
        private val LONG_PREF_KEYS = setOf(
            "FIRST_OPEN_TIME", "SCREEN_TIME_LAST_UPDATED", KEY_LAUNCHER_RECREATE_TIMESTAMP,
            "WEATHER_LAST_FETCHED", "WEATHER_LAST_SUCCESS_MS", "CURRENCY_LAST_SUCCESS_MS", "CURRENCY_LAST_ATTEMPT_MS",
            "FOCUS_MODE_END_TIME", "FOCUS_SCHEDULE_SKIP_UNTIL", "OPEN_COUNTS_DAY"
        )
        private val FLOAT_PREF_KEYS = setOf("TEXT_SIZE_SCALE")
    }

    private val HOME_GUIDANCE_INITIALIZED = "HOME_GUIDANCE_INITIALIZED"
    private val HOME_GUIDANCE_NEW_INSTALL = "HOME_GUIDANCE_NEW_INSTALL"
    private val HOME_GUIDANCE_SWIPE = "HOME_GUIDANCE_SWIPE"
    private val HOME_GUIDANCE_LONG_PRESS = "HOME_GUIDANCE_LONG_PRESS"
    private val FIRST_OPEN = "FIRST_OPEN"
    private val FIRST_OPEN_TIME = "FIRST_OPEN_TIME"
    private val LOCK_SERVICE_CONNECTED = "LOCK_SERVICE_CONNECTED"
    private val LOCK_SERVICE_OFF_EXPLAINED = "LOCK_SERVICE_OFF_EXPLAINED"
    private val CRASH_REPORTS_ENABLED = "CRASH_REPORTS_ENABLED"
    private val OMNIBOX_HISTORY_ENABLED = "OMNIBOX_HISTORY_ENABLED"
    private val OMNIBOX_HISTORY = "OMNIBOX_HISTORY"
    private val SEARCH_HINT_OPENS = "SEARCH_HINT_OPENS"
    private val AUTO_LAUNCH_SINGLE_MATCH = "AUTO_LAUNCH_SINGLE_MATCH"
    private val HOME_APPS_NUM = "HOME_APPS_NUM"
    private val AUTO_SHOW_KEYBOARD = "AUTO_SHOW_KEYBOARD"
    private val DAILY_WALLPAPER = "DAILY_WALLPAPER"
    private val DAILY_WALLPAPER_URL = "DAILY_WALLPAPER_URL"
    private val DIM_WALLPAPER = "DIM_WALLPAPER"
    private val HOME_ALIGNMENT = "HOME_ALIGNMENT"
    private val HOME_BOTTOM_ALIGNMENT = "HOME_BOTTOM_ALIGNMENT"
    private val HOME_LAYOUT_LOCKED = "HOME_LAYOUT_LOCKED"
    private val APP_LABEL_ALIGNMENT = "APP_LABEL_ALIGNMENT"
    private val STATUS_BAR = "STATUS_BAR"
    private val DATE_TIME_VISIBILITY = "DATE_TIME_VISIBILITY"
    private val SWIPE_LEFT_ENABLED = "SWIPE_LEFT_ENABLED"
    private val SWIPE_RIGHT_ENABLED = "SWIPE_RIGHT_ENABLED"
    private val HIDDEN_APPS = "HIDDEN_APPS"
    private val HIDDEN_APPS_UPDATED = "HIDDEN_APPS_UPDATED"
    private val APP_THEME = "APP_THEME"
    private val SWIPE_DOWN_ACTION = "SWIPE_DOWN_ACTION"
    private val TEXT_SIZE_SCALE = "TEXT_SIZE_SCALE"
    private val BOLD_FONT = "BOLD_FONT"
    private val FONT_CHOICE = "FONT_CHOICE"
    private val HIDE_SET_DEFAULT_LAUNCHER = "HIDE_SET_DEFAULT_LAUNCHER"
    private val SCREEN_TIME_LAST_UPDATED = "SCREEN_TIME_LAST_UPDATED"
    private val PERIODIC_SELF_RECREATE_ENABLED = "PERIODIC_SELF_RECREATE_ENABLED"
    private val WIDGET_ID = "WIDGET_ID"
    private val WIDGET_IDS = "WIDGET_IDS"
    private val WIDGET_PLACEMENT = "WIDGET_PLACEMENT"
    private val WIDGET_HEIGHTS = "WIDGET_HEIGHTS"
    private val WIDGET_PROVIDERS = "WIDGET_PROVIDERS"
    private val APP_DRAWER_SORT_BY_USAGE = "APP_DRAWER_SORT_BY_USAGE"
    private val CACHED_USAGE_STATS = "CACHED_USAGE_STATS"
    private val SWIPE_LEFT_ACTION = "SWIPE_LEFT_ACTION"
    private val SWIPE_RIGHT_ACTION = "SWIPE_RIGHT_ACTION"
    private val SHOW_ICONS = "SHOW_ICONS"
    private val ICON_PACK_PACKAGE = "ICON_PACK_PACKAGE"
    private val ONBOARDING_VERSION_SEEN = "ONBOARDING_VERSION_SEEN"

    private val APP_NAME_SWIPE_LEFT = "APP_NAME_SWIPE_LEFT"
    private val APP_NAME_SWIPE_RIGHT = "APP_NAME_SWIPE_RIGHT"
    private val APP_PACKAGE_SWIPE_LEFT = "APP_PACKAGE_SWIPE_LEFT"
    private val APP_PACKAGE_SWIPE_RIGHT = "APP_PACKAGE_SWIPE_RIGHT"
    private val APP_ACTIVITY_CLASS_NAME_SWIPE_LEFT = "APP_ACTIVITY_CLASS_NAME_SWIPE_LEFT"
    private val APP_ACTIVITY_CLASS_NAME_SWIPE_RIGHT = "APP_ACTIVITY_CLASS_NAME_SWIPE_RIGHT"
    private val APP_USER_SWIPE_LEFT = "APP_USER_SWIPE_LEFT"
    private val APP_USER_SWIPE_RIGHT = "APP_USER_SWIPE_RIGHT"
    private val CLOCK_APP_PACKAGE = "CLOCK_APP_PACKAGE"
    private val CLOCK_APP_USER = "CLOCK_APP_USER"
    private val CLOCK_APP_CLASS_NAME = "CLOCK_APP_CLASS_NAME"
    private val CALENDAR_APP_PACKAGE = "CALENDAR_APP_PACKAGE"
    private val CALENDAR_APP_USER = "CALENDAR_APP_USER"
    private val CALENDAR_APP_CLASS_NAME = "CALENDAR_APP_CLASS_NAME"
    private val SCHEDULED_JOBS_STALE = "SCHEDULED_JOBS_STALE"

    private val prefs: SharedPreferences = context.getSharedPreferences(PREFS_NAME, 0)

    // A property stored under one key with one get and one put. The key is always
    // passed in, never taken from the property name: stored key names are fixed
    // and often differ from the property (showStatusBar is STATUS_BAR).
    private fun <T> pref(
        key: String,
        read: SharedPreferences.(String) -> T,
        write: SharedPreferences.Editor.(String, T) -> Unit,
    ) = object : ReadWriteProperty<Any?, T> {
        override fun getValue(thisRef: Any?, property: KProperty<*>): T = read(prefs, key)
        override fun setValue(thisRef: Any?, property: KProperty<*>, value: T) = prefs.edit { write(this, key, value) }
    }

    private fun booleanPref(key: String, default: Boolean) =
        pref<Boolean>(key, { getBoolean(it, default) }, { k, v -> putBoolean(k, v) })

    private fun intPref(key: String, default: Int) =
        pref<Int>(key, { getInt(it, default) }, { k, v -> putInt(k, v) })

    private fun stringPref(key: String, default: String = "") =
        pref<String>(key, { getString(it, default) ?: default }, { k, v -> putString(k, v) })

    private fun nullableStringPref(key: String) =
        pref<String?>(key, { getString(it, null) }, { k, v -> putString(k, v) })

    // Omnibox history lives in its own file: the export only reads the main
    // file, and backup_rules / data_extraction_rules keep this one on the device.
    private val historyPrefs: SharedPreferences =
        context.getSharedPreferences("$PREFS_NAME.omnibox_history", 0)

    private var widgetHeightsCache: Map<Int, Int>? = null
    private var widgetProvidersCache: Map<Int, String>? = null
    private var usageStatsCache: Map<String, Long>? = null

    /**
     * Establish the initial scale before the first Activity configuration is created.
     * A store with no settings means a fresh install (Large); anything else is an
     * upgrade (Default). Device-only keys do not count: the backup agent writes one
     * after a cloud restore, which carries none of these prefs. So nothing may write
     * any other key before MainActivity.attachBaseContext on first launch: not the
     * Application, a receiver or a worker.
     */
    fun initializeTextSize() {
        if (prefs.contains(TEXT_SIZE_SCALE)) return
        val fresh = prefs.all.keys.all { it in deviceOnlyKeys }
        val scale = if (fresh) TextScale.LARGE else TextScale.DEFAULT
        prefs.edit { putFloat(TEXT_SIZE_SCALE, scale) }
    }

    fun initializeHomeGuidance() {
        if (!prefs.contains(HOME_GUIDANCE_INITIALIZED)) prefs.edit {
            putBoolean(HOME_GUIDANCE_INITIALIZED, true)
            putBoolean(HOME_GUIDANCE_NEW_INSTALL, firstOpen)
            putBoolean(HOME_GUIDANCE_SWIPE, firstOpen)
            putBoolean(HOME_GUIDANCE_LONG_PRESS, firstOpen)
        }
    }

    val homeGuidanceNewInstall: Boolean by booleanPref(HOME_GUIDANCE_NEW_INSTALL, false)
    var homeGuidanceSwipe: Boolean by booleanPref(HOME_GUIDANCE_SWIPE, false)
    var homeGuidanceLongPress: Boolean by booleanPref(HOME_GUIDANCE_LONG_PRESS, false)

    var firstOpen: Boolean by booleanPref(FIRST_OPEN, true)

    var firstOpenTime: Long
        get() = prefs.getLong(FIRST_OPEN_TIME, 0L)
        set(value) = prefs.edit { putLong(FIRST_OPEN_TIME, value) }

    // Device-specific (export-excluded): an imported "connected" would turn the
    // first-time consent sheet into a "your service was turned off" sheet.
    var lockServiceConnected: Boolean by booleanPref(LOCK_SERVICE_CONNECTED, false)

    var lockServiceOffExplained: Boolean by booleanPref(LOCK_SERVICE_OFF_EXPLAINED, false)

    var crashReportsEnabled: Boolean by booleanPref(CRASH_REPORTS_ENABLED, false)

    var searchHintOpens: Int by intPref(SEARCH_HINT_OPENS, 0)

    // Turning history off also wipes it: off means nothing is kept.
    var omniboxHistoryEnabled: Boolean
        get() = prefs.getBoolean(OMNIBOX_HISTORY_ENABLED, false)
        set(value) {
            prefs.edit { putBoolean(OMNIBOX_HISTORY_ENABLED, value) }
            if (!value) omniboxHistory = ""
        }

    // Default on (DECISIONS: "auto-launch stays king"); a plain boolean, so it
    // exports and imports without type registration.
    var autoLaunchSingleMatch: Boolean by booleanPref(AUTO_LAUNCH_SINGLE_MATCH, true)

    var omniboxHistory: String
        get() = historyPrefs.getString(OMNIBOX_HISTORY, "").orEmpty()
        set(value) = historyPrefs.edit { if (value.isEmpty()) remove(OMNIBOX_HISTORY) else putString(OMNIBOX_HISTORY, value) }

    // Versioned so updates that add major features re-show onboarding once;
    // also immune to auto-backup restoring the old boolean flag
    var onboardingVersionSeen: Int by intPref(ONBOARDING_VERSION_SEEN, 0)

    var autoShowKeyboard: Boolean by booleanPref(AUTO_SHOW_KEYBOARD, true)

    var dailyWallpaper: Boolean by booleanPref(DAILY_WALLPAPER, false)

    // Unset follows the daily-wallpaper switch, so a photo wallpaper gets the dim by default
    var dimWallpaper: Boolean
        get() = prefs.getBoolean(DIM_WALLPAPER, dailyWallpaper)
        set(value) = prefs.edit { putBoolean(DIM_WALLPAPER, value) }

    var dailyWallpaperUrl: String by stringPref(DAILY_WALLPAPER_URL)

    var homeAppsNum: Int by intPref(HOME_APPS_NUM, 4)

    var homeAlignment: Int by intPref(HOME_ALIGNMENT, Gravity.START)

    var homeBottomAlignment: Boolean by booleanPref(HOME_BOTTOM_ALIGNMENT, false)

    var homeLayoutLocked: Boolean by booleanPref(HOME_LAYOUT_LOCKED, false)

    var appLabelAlignment: Int by intPref(APP_LABEL_ALIGNMENT, Gravity.START)

    var showStatusBar: Boolean by booleanPref(STATUS_BAR, false)

    var dateTimeVisibility: Int by intPref(DATE_TIME_VISIBILITY, Constants.DateTime.ON)

    var swipeLeftEnabled: Boolean by booleanPref(SWIPE_LEFT_ENABLED, true)

    var swipeRightEnabled: Boolean by booleanPref(SWIPE_RIGHT_ENABLED, true)

    var appTheme: Int by intPref(APP_THEME, AppCompatDelegate.MODE_NIGHT_YES)

    /** False until the user (settings, theme schedule or import) has ever set a theme. */
    val hasAppTheme: Boolean
        get() = prefs.contains(APP_THEME)

    var textSizeScale: Float
        get() = prefs.getFloat(TEXT_SIZE_SCALE, 1.0f)
        set(value) = prefs.edit { putFloat(TEXT_SIZE_SCALE, value) }

    /** A [FontChoice]. Before 6.3 there was only the Bold switch, whose "on" is Regular. */
    var fontChoice: Int
        get() = prefs.getInt(FONT_CHOICE, if (prefs.getBoolean(BOLD_FONT, false)) FontChoice.REGULAR else FontChoice.LIGHT)
        set(value) = prefs.edit { putInt(FONT_CHOICE, value) }

    var hideSetDefaultLauncher: Boolean by booleanPref(HIDE_SET_DEFAULT_LAUNCHER, false)

    var screenTimeLastUpdated: Long
        get() = prefs.getLong(SCREEN_TIME_LAST_UPDATED, 0L)
        set(value) = prefs.edit { putLong(SCREEN_TIME_LAST_UPDATED, value) }

    // The 4-hour self-recreate was removed. Installs from before then may still
    // hold its two keys (KEY_LAUNCHER_RECREATE_TIMESTAMP,
    // PERIODIC_SELF_RECREATE_ENABLED): both are in exportExcludeKeys so they stay
    // out of new exports, and the timestamp stays in LONG_PREF_KEYS so an older
    // export that carries it still passes import validation.

    var widgetId: Int by intPref(WIDGET_ID, -1)

    var widgetIds: String by stringPref(WIDGET_IDS)

    var widgetPlacement: Int by intPref(WIDGET_PLACEMENT, Constants.WidgetPlacement.ABOVE)

    var showIcons: Boolean by booleanPref(SHOW_ICONS, false)

    var iconPackPackage: String by stringPref(ICON_PACK_PACKAGE)

    var appDrawerSortByUsage: Boolean by booleanPref(APP_DRAWER_SORT_BY_USAGE, false)

    fun getCachedUsageStats(): Map<String, Long> {
        usageStatsCache?.let { return it }
        val parsed = CsvPairs.parse(prefs.getString(CACHED_USAGE_STATS, "").toString(), '=', trim = false)
            .mapNotNull { (pkg, time) -> time.toLongOrNull()?.let { pkg to it } }.toMap()
        usageStatsCache = parsed
        return parsed
    }

    fun setCachedUsageStats(stats: Map<String, Long>) {
        // Each drawer open delivers the stats twice, mostly unchanged; skip rewriting the prefs file
        if (stats == getCachedUsageStats()) return
        usageStatsCache = stats
        prefs.edit {
            putString(CACHED_USAGE_STATS, stats.entries.joinToString(",") { "${it.key}=${it.value}" })
        }
    }

    // -1 means "not set" → fall back to OPEN_APP (backward compatible with existing swipe app prefs)
    var swipeLeftAction: Int by intPref(SWIPE_LEFT_ACTION, -1)

    var swipeRightAction: Int by intPref(SWIPE_RIGHT_ACTION, -1)

    fun getEffectiveSwipeLeftAction(): Int =
        if (swipeLeftAction == -1) Constants.GestureAction.OPEN_APP else swipeLeftAction

    fun getEffectiveSwipeRightAction(): Int =
        if (swipeRightAction == -1) Constants.GestureAction.OPEN_APP else swipeRightAction

    fun getWidgetIdList(): MutableList<Int> =
        StoredEntries.widgetIds(widgetIds)

    fun setWidgetIdList(ids: List<Int>) {
        widgetIds = ids.joinToString(",")
    }

    private var widgetHeights: String
        get() = prefs.getString(WIDGET_HEIGHTS, "").toString()
        set(value) {
            widgetHeightsCache = null
            prefs.edit { putString(WIDGET_HEIGHTS, value) }
        }

    fun getWidgetHeight(widgetId: Int): Int = parseWidgetHeights()[widgetId] ?: 200 // default 200dp

    fun setWidgetHeight(widgetId: Int, heightDp: Int) = storeWidgetHeights(parseWidgetHeights() + (widgetId to heightDp))

    private fun storeWidgetHeights(map: Map<Int, Int>) {
        widgetHeights = map.entries.joinToString(",") { "${it.key}:${it.value}" }
    }

    fun removeWidgetHeight(widgetId: Int) = storeWidgetHeights(parseWidgetHeights() - widgetId)

    private fun parseWidgetHeights(): Map<Int, Int> {
        widgetHeightsCache?.let { return it }
        val parsed = CsvPairs.parse(widgetHeights, ':')
            .mapNotNull { (id, h) -> id.toIntOrNull()?.let { i -> h.toIntOrNull()?.let { i to it } } }.toMap()
        widgetHeightsCache = parsed
        return parsed
    }

    private var widgetProviders: String
        get() = prefs.getString(WIDGET_PROVIDERS, "").toString()
        set(value) {
            widgetProvidersCache = null
            prefs.edit { putString(WIDGET_PROVIDERS, value) }
        }

    fun setWidgetProvider(widgetId: Int, provider: String) = storeWidgetProviders(parseWidgetProviders() + (widgetId to provider))

    fun removeWidgetProvider(widgetId: Int) = storeWidgetProviders(parseWidgetProviders() - widgetId)

    private fun storeWidgetProviders(map: Map<Int, String>) {
        widgetProviders = map.entries.joinToString(",") { "${it.key}:${it.value}" }
    }

    fun getAllWidgetProviders(): Map<Int, String> = parseWidgetProviders()

    private fun parseWidgetProviders(): Map<Int, String> {
        widgetProvidersCache?.let { return it }
        // Format: "id:component/class" — split only on first ':'
        val parsed = CsvPairs.parse(widgetProviders, ':')
            .mapNotNull { (id, comp) -> id.toIntOrNull()?.takeIf { comp.isNotBlank() }?.let { it to comp } }.toMap()
        widgetProvidersCache = parsed
        return parsed
    }

    fun migrateWidgetIfNeeded(appWidgetManager: android.appwidget.AppWidgetManager?) =
        migrateWidgetWithProviderLookup { id -> appWidgetManager?.getAppWidgetInfo(id)?.provider?.flattenToString() }

    internal fun migrateWidgetWithProviderLookup(provider: (Int) -> String?) {
        val legacyId = widgetId
        if (legacyId != -1 && widgetIds.isBlank()) {
            setWidgetIdList(listOf(legacyId))
            // The ID is already safely saved: provider lookup can fail, but it
            // must not leave a legacy marker that later resurrects a removal.
            widgetId = -1
            provider(legacyId)?.let { setWidgetProvider(legacyId, it) }
        }
    }

    var hiddenApps: MutableSet<String>
        get() = HashSet(prefs.getStringSet(HIDDEN_APPS, mutableSetOf()) ?: mutableSetOf())
        set(value) = prefs.edit { putStringSet(HIDDEN_APPS, value) }

    var hiddenAppsUpdated: Boolean by booleanPref(HIDDEN_APPS_UPDATED, false)

    var swipeDownAction: Int by intPref(SWIPE_DOWN_ACTION, Constants.SwipeDownAction.NOTIFICATIONS)

    var appNameSwipeLeft: String by stringPref(APP_NAME_SWIPE_LEFT, "Camera")

    var appNameSwipeRight: String by stringPref(APP_NAME_SWIPE_RIGHT, "Phone")

    var appPackageSwipeLeft: String by stringPref(APP_PACKAGE_SWIPE_LEFT)

    var appActivityClassNameSwipeLeft: String? by nullableStringPref(APP_ACTIVITY_CLASS_NAME_SWIPE_LEFT)

    var appPackageSwipeRight: String by stringPref(APP_PACKAGE_SWIPE_RIGHT)

    var appActivityClassNameSwipeRight: String? by nullableStringPref(APP_ACTIVITY_CLASS_NAME_SWIPE_RIGHT)

    var appUserSwipeLeft: String by stringPref(APP_USER_SWIPE_LEFT)

    var appUserSwipeRight: String by stringPref(APP_USER_SWIPE_RIGHT)

    var clockAppPackage: String by stringPref(CLOCK_APP_PACKAGE)

    var clockAppUser: String by stringPref(CLOCK_APP_USER)

    var clockAppClassName: String? by nullableStringPref(CLOCK_APP_CLASS_NAME)

    var calendarAppPackage: String by stringPref(CALENDAR_APP_PACKAGE)

    var calendarAppUser: String by stringPref(CALENDAR_APP_USER)

    var calendarAppClassName: String? by nullableStringPref(CALENDAR_APP_CLASS_NAME)

    // Home app slots 1-8: keys "APP_<field>_<slot>", e.g. APP_NAME_1
    private fun slotKey(field: String, slot: Int): String {
        require(slot in 1..8)
        return "APP_${field}_$slot"
    }
    private fun getSlot(field: String, slot: Int): String = prefs.getString(slotKey(field, slot), "") ?: ""
    private fun setSlot(field: String, slot: Int, value: String?) {
        val key = slotKey(field, slot)
        prefs.edit { putString(key, value) }
    }

    fun getHomeAppName(slot: Int): String = getSlot("NAME", slot)
    fun setHomeAppName(slot: Int, value: String) = setSlot("NAME", slot, value)

    fun getHomeAppPackage(slot: Int): String = getSlot("PACKAGE", slot)
    fun setHomeAppPackage(slot: Int, value: String) = setSlot("PACKAGE", slot, value)

    fun getHomeAppActivityClassName(slot: Int): String = getSlot("ACTIVITY_CLASS_NAME", slot)
    fun setHomeAppActivityClassName(slot: Int, value: String?) = setSlot("ACTIVITY_CLASS_NAME", slot, value)

    fun getHomeAppUser(slot: Int): String = getSlot("USER", slot)
    fun setHomeAppUser(slot: Int, value: String) = setSlot("USER", slot, value)

    /** Website shortcut URL for a home slot; "" when the slot holds an app. */
    fun getHomeAppUrl(slot: Int): String = getSlot("URL", slot)
    fun setHomeAppUrl(slot: Int, value: String) = setSlot("URL", slot, value)

    fun getAppRenameLabel(appPackage: String): String = prefs.getString("RENAME_$appPackage", "").toString()

    fun setAppRenameLabel(appPackage: String, renameLabel: String) = prefs.edit { putString("RENAME_$appPackage", renameLabel) }

    // Import and restore write the theme-schedule and daily-wallpaper settings
    // without their WorkManager jobs; MainActivity reschedules on its next create.
    // A flag rather than a check on every start keeps WorkManager off cold start.
    var scheduledJobsStale: Boolean by booleanPref(SCHEDULED_JOBS_STALE, false)

    // State that describes this device at this moment (which service is bound,
    // whether grayscale is applied right now, a paused schedule). Android
    // backup and device transfer carry the whole prefs file, so a restored
    // phone would otherwise claim its lock service "was turned off" and skip
    // the first-time consent; ParemBackupAgent clears these after a restore.
    val deviceOnlyKeys = setOf(
        LOCK_SERVICE_CONNECTED, LOCK_SERVICE_OFF_EXPLAINED,
        HOME_GUIDANCE_INITIALIZED, HOME_GUIDANCE_NEW_INSTALL, HOME_GUIDANCE_SWIPE, HOME_GUIDANCE_LONG_PRESS, SEARCH_HINT_OPENS,
        "FOCUS_MODE_ENABLED", "FOCUS_MODE_END_TIME", "FOCUS_SCHEDULE_SKIP_UNTIL",
        "GRAYSCALE_MANUAL", "GRAYSCALE_APPLIED", "GRAYSCALE_SUPPRESSED", "GRAYSCALE_LIMIT_OVERRIDE",
        "GRAYSCALE_LEFT_SINCE_OVERRIDE", "GRAYSCALE_PREV_ENABLED", "GRAYSCALE_PREV_MODE", "GRAYSCALE_APP_FG",
        SCHEDULED_JOBS_STALE
    )

    fun clearDeviceOnlyState() = prefs.edit { for (key in deviceOnlyKeys) remove(key) }

    // Keys to exclude from export (device-specific, not transferable)
    private val exportExcludeKeys = setOf(
        WIDGET_ID, WIDGET_IDS, WIDGET_HEIGHTS, WIDGET_PLACEMENT, WIDGET_PROVIDERS,
        CACHED_USAGE_STATS,
        "OPEN_COUNTS", "OPEN_COUNTS_DAY",
        "WEATHER_CACHED_TEMP", "WEATHER_LAST_FETCHED", "WEATHER_LAST_SUCCESS_MS",
        "CURRENCY_RATES", "CURRENCY_LAST_SUCCESS_MS", "CURRENCY_LAST_ATTEMPT_MS",
        "ONBOARDING_COMPLETE", ONBOARDING_VERSION_SEEN,
        PERIODIC_SELF_RECREATE_ENABLED, KEY_LAUNCHER_RECREATE_TIMESTAMP
    ) + deviceOnlyKeys

    // What the Focus sheet locks while a session runs: importing them mid-session
    // would skip the end-early countdown.
    private val focusSessionKeys = setOf("FOCUS_MODE_WHITELIST", "FOCUS_SCHEDULE", "FOCUS_SCHEDULE_ENABLED")

    fun exportToJson(): JSONObject {
        val json = JSONObject()
        json.put("__parem_export_version", 1)
        for ((key, value) in prefs.all) {
            if (key in exportExcludeKeys) continue
            when (value) {
                is Boolean, is Int, is Long, is String -> json.put(key, value)
                is Float -> json.put(key, value.toDouble())
                is Set<*> -> json.put(key, org.json.JSONArray(value))
            }
        }
        return json
    }

    fun importFromJson(json: JSONObject, keepFocusSettings: Boolean = false) {
        require(json.has("__parem_export_version")) { "Not a valid Parem Launcher settings file" }

        require(json.get("__parem_export_version") == 1) { "Unsupported settings version" }
        val values = mutableMapOf<String, Any>()
        for (key in json.keys()) {
            if (key == "__parem_export_version") continue
            val value = json.get(key)
            values[key] = if (value is org.json.JSONArray) {
                (0 until value.length()).map { value.get(it) }
            } else value
        }
        val validated = SettingsImport.validate(values, LONG_PREF_KEYS, FLOAT_PREF_KEYS)

        // Invalidate all in-memory caches before import
        widgetHeightsCache = null
        widgetProvidersCache = null
        usageStatsCache = null

        // Import is a replacement, but older exports have no text-size key.
        val retainedTextSize = if (TEXT_SIZE_SCALE !in validated)
            prefs.getFloat(TEXT_SIZE_SCALE, TextScale.DEFAULT) else null
        val keptKeys = if (keepFocusSettings) exportExcludeKeys + focusSessionKeys else exportExcludeKeys
        val keptValues = prefs.all.filterKeys { it in keptKeys }
        prefs.edit {
            clear()
            if (retainedTextSize != null) putFloat(TEXT_SIZE_SCALE, retainedTextSize)
            // The local values of kept keys, then the file's values for every other key
            for ((key, value) in keptValues + validated.filterKeys { it !in keptKeys }) {
                when (value) {
                    is Boolean -> putBoolean(key, value)
                    is String -> putString(key, value)
                    is Int -> putInt(key, value)
                    is Long -> putLong(key, value)
                    is Float -> putFloat(key, value)
                    is Set<*> -> @Suppress("UNCHECKED_CAST") putStringSet(key, value as Set<String>)
                }
            }
            putBoolean(SCHEDULED_JOBS_STALE, true)
        }
        if (!omniboxHistoryEnabled) omniboxHistory = ""
    }
}
