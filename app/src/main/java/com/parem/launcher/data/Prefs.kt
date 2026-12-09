package com.parem.launcher.data

import android.content.Context
import android.content.SharedPreferences
import android.view.Gravity
import androidx.appcompat.app.AppCompatDelegate
import androidx.core.content.edit
import com.parem.launcher.helper.CsvPairs
import com.parem.launcher.helper.FontChoice
import com.parem.launcher.helper.SettingsImport
import com.parem.launcher.helper.TextScale
import org.json.JSONObject

/** The single SharedPreferences file every feature manager reads and writes. */
fun Context.paremPrefs(): SharedPreferences = getSharedPreferences(Prefs.PREFS_NAME, 0)

class Prefs(context: Context) {
    companion object {
        const val PREFS_NAME = "com.parem.launcher"
        const val KEY_APP_THEME = "APP_THEME"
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
    private val APP_THEME = KEY_APP_THEME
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

    val homeGuidanceNewInstall get() = prefs.getBoolean(HOME_GUIDANCE_NEW_INSTALL, false)
    var homeGuidanceSwipe: Boolean
        get() = prefs.getBoolean(HOME_GUIDANCE_SWIPE, false)
        set(value) = prefs.edit { putBoolean(HOME_GUIDANCE_SWIPE, value) }
    var homeGuidanceLongPress: Boolean
        get() = prefs.getBoolean(HOME_GUIDANCE_LONG_PRESS, false)
        set(value) = prefs.edit { putBoolean(HOME_GUIDANCE_LONG_PRESS, value) }

    var firstOpen: Boolean
        get() = prefs.getBoolean(FIRST_OPEN, true)
        set(value) = prefs.edit { putBoolean(FIRST_OPEN, value) }

    var firstOpenTime: Long
        get() = prefs.getLong(FIRST_OPEN_TIME, 0L)
        set(value) = prefs.edit { putLong(FIRST_OPEN_TIME, value) }

    // Device-specific (export-excluded): an imported "connected" would turn the
    // first-time consent sheet into a "your service was turned off" sheet.
    var lockServiceConnected: Boolean
        get() = prefs.getBoolean(LOCK_SERVICE_CONNECTED, false)
        set(value) = prefs.edit { putBoolean(LOCK_SERVICE_CONNECTED, value) }

    var lockServiceOffExplained: Boolean
        get() = prefs.getBoolean(LOCK_SERVICE_OFF_EXPLAINED, false)
        set(value) = prefs.edit { putBoolean(LOCK_SERVICE_OFF_EXPLAINED, value) }

    var crashReportsEnabled: Boolean
        get() = prefs.getBoolean(CRASH_REPORTS_ENABLED, false)
        set(value) = prefs.edit { putBoolean(CRASH_REPORTS_ENABLED, value) }

    var searchHintOpens: Int
        get() = prefs.getInt(SEARCH_HINT_OPENS, 0)
        set(value) = prefs.edit { putInt(SEARCH_HINT_OPENS, value) }

    // Turning history off also wipes it: off means nothing is kept.
    var omniboxHistoryEnabled: Boolean
        get() = prefs.getBoolean(OMNIBOX_HISTORY_ENABLED, false)
        set(value) {
            prefs.edit { putBoolean(OMNIBOX_HISTORY_ENABLED, value) }
            if (!value) omniboxHistory = ""
        }

    // Default on (DECISIONS: "auto-launch stays king"); a plain boolean, so it
    // exports and imports without type registration.
    var autoLaunchSingleMatch: Boolean
        get() = prefs.getBoolean(AUTO_LAUNCH_SINGLE_MATCH, true)
        set(value) = prefs.edit { putBoolean(AUTO_LAUNCH_SINGLE_MATCH, value) }

    var omniboxHistory: String
        get() = historyPrefs.getString(OMNIBOX_HISTORY, "").orEmpty()
        set(value) = historyPrefs.edit { if (value.isEmpty()) remove(OMNIBOX_HISTORY) else putString(OMNIBOX_HISTORY, value) }

    // Versioned so updates that add major features re-show onboarding once;
    // also immune to auto-backup restoring the old boolean flag
    var onboardingVersionSeen: Int
        get() = prefs.getInt(ONBOARDING_VERSION_SEEN, 0)
        set(value) = prefs.edit { putInt(ONBOARDING_VERSION_SEEN, value) }

    var autoShowKeyboard: Boolean
        get() = prefs.getBoolean(AUTO_SHOW_KEYBOARD, true)
        set(value) = prefs.edit { putBoolean(AUTO_SHOW_KEYBOARD, value) }

    var dailyWallpaper: Boolean
        get() = prefs.getBoolean(DAILY_WALLPAPER, false)
        set(value) = prefs.edit { putBoolean(DAILY_WALLPAPER, value) }

    // Unset follows the daily-wallpaper switch, so a photo wallpaper gets the dim by default
    var dimWallpaper: Boolean
        get() = prefs.getBoolean(DIM_WALLPAPER, dailyWallpaper)
        set(value) = prefs.edit { putBoolean(DIM_WALLPAPER, value) }

    var dailyWallpaperUrl: String
        get() = prefs.getString(DAILY_WALLPAPER_URL, "").toString()
        set(value) = prefs.edit { putString(DAILY_WALLPAPER_URL, value) }

    var homeAppsNum: Int
        get() = prefs.getInt(HOME_APPS_NUM, 4)
        set(value) = prefs.edit { putInt(HOME_APPS_NUM, value) }

    var homeAlignment: Int
        get() = prefs.getInt(HOME_ALIGNMENT, Gravity.START)
        set(value) = prefs.edit { putInt(HOME_ALIGNMENT, value) }

    var homeBottomAlignment: Boolean
        get() = prefs.getBoolean(HOME_BOTTOM_ALIGNMENT, false)
        set(value) = prefs.edit { putBoolean(HOME_BOTTOM_ALIGNMENT, value) }

    var homeLayoutLocked: Boolean
        get() = prefs.getBoolean(HOME_LAYOUT_LOCKED, false)
        set(value) = prefs.edit { putBoolean(HOME_LAYOUT_LOCKED, value) }

    var appLabelAlignment: Int
        get() = prefs.getInt(APP_LABEL_ALIGNMENT, Gravity.START)
        set(value) = prefs.edit { putInt(APP_LABEL_ALIGNMENT, value) }

    var showStatusBar: Boolean
        get() = prefs.getBoolean(STATUS_BAR, false)
        set(value) = prefs.edit { putBoolean(STATUS_BAR, value) }

    var dateTimeVisibility: Int
        get() = prefs.getInt(DATE_TIME_VISIBILITY, Constants.DateTime.ON)
        set(value) = prefs.edit { putInt(DATE_TIME_VISIBILITY, value) }

    var swipeLeftEnabled: Boolean
        get() = prefs.getBoolean(SWIPE_LEFT_ENABLED, true)
        set(value) = prefs.edit { putBoolean(SWIPE_LEFT_ENABLED, value) }

    var swipeRightEnabled: Boolean
        get() = prefs.getBoolean(SWIPE_RIGHT_ENABLED, true)
        set(value) = prefs.edit { putBoolean(SWIPE_RIGHT_ENABLED, value) }

    var appTheme: Int
        get() = prefs.getInt(APP_THEME, AppCompatDelegate.MODE_NIGHT_YES)
        set(value) = prefs.edit { putInt(APP_THEME, value) }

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

    var hideSetDefaultLauncher: Boolean
        get() = prefs.getBoolean(HIDE_SET_DEFAULT_LAUNCHER, false)
        set(value) = prefs.edit { putBoolean(HIDE_SET_DEFAULT_LAUNCHER, value) }

    var screenTimeLastUpdated: Long
        get() = prefs.getLong(SCREEN_TIME_LAST_UPDATED, 0L)
        set(value) = prefs.edit { putLong(SCREEN_TIME_LAST_UPDATED, value) }

    // PAREM-108 phase 3 removed the 4-hour self-recreate; its two pref keys
    // (KEY_LAUNCHER_RECREATE_TIMESTAMP, PERIODIC_SELF_RECREATE_ENABLED) stay
    // registered in LONG_PREF_KEYS / exportExcludeKeys so exports from older
    // versions still import with the right types and existing installs don't
    // leak the dead keys into new exports.

    var widgetId: Int
        get() = prefs.getInt(WIDGET_ID, -1)
        set(value) = prefs.edit { putInt(WIDGET_ID, value) }

    var widgetIds: String
        get() = prefs.getString(WIDGET_IDS, "").toString()
        set(value) = prefs.edit { putString(WIDGET_IDS, value) }

    var widgetPlacement: Int
        get() = prefs.getInt(WIDGET_PLACEMENT, Constants.WidgetPlacement.ABOVE)
        set(value) = prefs.edit { putInt(WIDGET_PLACEMENT, value) }

    var showIcons: Boolean
        get() = prefs.getBoolean(SHOW_ICONS, false)
        set(value) = prefs.edit { putBoolean(SHOW_ICONS, value) }

    var iconPackPackage: String
        get() = prefs.getString(ICON_PACK_PACKAGE, "") ?: ""
        set(value) = prefs.edit { putString(ICON_PACK_PACKAGE, value) }

    var appDrawerSortByUsage: Boolean
        get() = prefs.getBoolean(APP_DRAWER_SORT_BY_USAGE, false)
        set(value) = prefs.edit { putBoolean(APP_DRAWER_SORT_BY_USAGE, value) }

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
    var swipeLeftAction: Int
        get() = prefs.getInt(SWIPE_LEFT_ACTION, -1)
        set(value) = prefs.edit { putInt(SWIPE_LEFT_ACTION, value) }

    var swipeRightAction: Int
        get() = prefs.getInt(SWIPE_RIGHT_ACTION, -1)
        set(value) = prefs.edit { putInt(SWIPE_RIGHT_ACTION, value) }

    fun getEffectiveSwipeLeftAction(): Int =
        if (swipeLeftAction == -1) Constants.GestureAction.OPEN_APP else swipeLeftAction

    fun getEffectiveSwipeRightAction(): Int =
        if (swipeRightAction == -1) Constants.GestureAction.OPEN_APP else swipeRightAction

    fun getWidgetIdList(): MutableList<Int> {
        val raw = widgetIds
        if (raw.isBlank()) return mutableListOf()
        return raw.split(",").mapNotNull { it.trim().toIntOrNull() }.toMutableList()
    }

    fun setWidgetIdList(ids: List<Int>) {
        widgetIds = ids.joinToString(",")
    }

    private var widgetHeights: String
        get() = prefs.getString(WIDGET_HEIGHTS, "").toString()
        set(value) {
            widgetHeightsCache = null
            prefs.edit { putString(WIDGET_HEIGHTS, value) }
        }

    fun getWidgetHeight(widgetId: Int): Int {
        val map = parseWidgetHeights()
        return map[widgetId] ?: 200 // default 200dp
    }

    fun setWidgetHeight(widgetId: Int, heightDp: Int) {
        val map = parseWidgetHeights().toMutableMap()
        map[widgetId] = heightDp
        storeWidgetHeights(map)
    }

    /** Drops heights of widgets that no longer exist, including ones removed by older versions. */
    fun pruneWidgetHeights(keep: Set<Int>) {
        val map = parseWidgetHeights()
        val kept = map.filterKeys { it in keep }
        if (kept.size != map.size) storeWidgetHeights(kept)
    }

    private fun storeWidgetHeights(map: Map<Int, Int>) {
        widgetHeights = map.entries.joinToString(",") { "${it.key}:${it.value}" }
    }

    fun removeWidgetHeight(widgetId: Int) {
        val map = parseWidgetHeights().toMutableMap()
        map.remove(widgetId)
        storeWidgetHeights(map)
    }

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

    fun setWidgetProvider(widgetId: Int, provider: String) {
        val map = parseWidgetProviders().toMutableMap()
        map[widgetId] = provider
        widgetProviders = map.entries.joinToString(",") { "${it.key}:${it.value}" }
    }

    fun removeWidgetProvider(widgetId: Int) {
        val map = parseWidgetProviders().toMutableMap()
        map.remove(widgetId)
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

    fun migrateWidgetIfNeeded(appWidgetManager: android.appwidget.AppWidgetManager? = null) =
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

    var hiddenAppsUpdated: Boolean
        get() = prefs.getBoolean(HIDDEN_APPS_UPDATED, false)
        set(value) = prefs.edit { putBoolean(HIDDEN_APPS_UPDATED, value) }

    var swipeDownAction: Int
        get() = prefs.getInt(SWIPE_DOWN_ACTION, Constants.SwipeDownAction.NOTIFICATIONS)
        set(value) = prefs.edit { putInt(SWIPE_DOWN_ACTION, value) }

    var appNameSwipeLeft: String
        get() = prefs.getString(APP_NAME_SWIPE_LEFT, "Camera").toString()
        set(value) = prefs.edit { putString(APP_NAME_SWIPE_LEFT, value) }

    var appNameSwipeRight: String
        get() = prefs.getString(APP_NAME_SWIPE_RIGHT, "Phone").toString()
        set(value) = prefs.edit { putString(APP_NAME_SWIPE_RIGHT, value) }

    var appPackageSwipeLeft: String
        get() = prefs.getString(APP_PACKAGE_SWIPE_LEFT, "").toString()
        set(value) = prefs.edit { putString(APP_PACKAGE_SWIPE_LEFT, value) }

    var appActivityClassNameSwipeLeft: String?
        get() = prefs.getString(APP_ACTIVITY_CLASS_NAME_SWIPE_LEFT, null)
        set(value) = prefs.edit { putString(APP_ACTIVITY_CLASS_NAME_SWIPE_LEFT, value) }

    var appPackageSwipeRight: String
        get() = prefs.getString(APP_PACKAGE_SWIPE_RIGHT, "").toString()
        set(value) = prefs.edit { putString(APP_PACKAGE_SWIPE_RIGHT, value) }

    var appActivityClassNameSwipeRight: String?
        get() = prefs.getString(APP_ACTIVITY_CLASS_NAME_SWIPE_RIGHT, null)
        set(value) = prefs.edit { putString(APP_ACTIVITY_CLASS_NAME_SWIPE_RIGHT, value) }

    var appUserSwipeLeft: String
        get() = prefs.getString(APP_USER_SWIPE_LEFT, "").toString()
        set(value) = prefs.edit { putString(APP_USER_SWIPE_LEFT, value) }

    var appUserSwipeRight: String
        get() = prefs.getString(APP_USER_SWIPE_RIGHT, "").toString()
        set(value) = prefs.edit { putString(APP_USER_SWIPE_RIGHT, value) }

    var clockAppPackage: String
        get() = prefs.getString(CLOCK_APP_PACKAGE, "").toString()
        set(value) = prefs.edit { putString(CLOCK_APP_PACKAGE, value) }

    var clockAppUser: String
        get() = prefs.getString(CLOCK_APP_USER, "").toString()
        set(value) = prefs.edit { putString(CLOCK_APP_USER, value) }

    var clockAppClassName: String?
        get() = prefs.getString(CLOCK_APP_CLASS_NAME, null)
        set(value) = prefs.edit { putString(CLOCK_APP_CLASS_NAME, value) }

    var calendarAppPackage: String
        get() = prefs.getString(CALENDAR_APP_PACKAGE, "").toString()
        set(value) = prefs.edit { putString(CALENDAR_APP_PACKAGE, value) }

    var calendarAppUser: String
        get() = prefs.getString(CALENDAR_APP_USER, "").toString()
        set(value) = prefs.edit { putString(CALENDAR_APP_USER, value) }

    var calendarAppClassName: String?
        get() = prefs.getString(CALENDAR_APP_CLASS_NAME, null)
        set(value) = prefs.edit { putString(CALENDAR_APP_CLASS_NAME, value) }

    // Indexed accessors for home app slots (1-8) — same SharedPreferences keys as individual properties
    private fun nameKeyForSlot(slot: Int) = "APP_NAME_$slot"
    private fun packageKeyForSlot(slot: Int) = "APP_PACKAGE_$slot"
    private fun activityKeyForSlot(slot: Int) = "APP_ACTIVITY_CLASS_NAME_$slot"
    private fun userKeyForSlot(slot: Int) = "APP_USER_$slot"
    private fun urlKeyForSlot(slot: Int) = "APP_URL_$slot"

    fun getHomeAppName(slot: Int): String {
        require(slot in 1..8)
        return prefs.getString(nameKeyForSlot(slot), "") ?: ""
    }
    fun setHomeAppName(slot: Int, value: String) {
        require(slot in 1..8)
        prefs.edit { putString(nameKeyForSlot(slot), value) }
    }

    fun getHomeAppPackage(slot: Int): String {
        require(slot in 1..8)
        return prefs.getString(packageKeyForSlot(slot), "") ?: ""
    }
    fun setHomeAppPackage(slot: Int, value: String) {
        require(slot in 1..8)
        prefs.edit { putString(packageKeyForSlot(slot), value) }
    }

    fun getHomeAppActivityClassName(slot: Int): String {
        require(slot in 1..8)
        return prefs.getString(activityKeyForSlot(slot), "") ?: ""
    }
    fun setHomeAppActivityClassName(slot: Int, value: String?) {
        require(slot in 1..8)
        prefs.edit { putString(activityKeyForSlot(slot), value) }
    }

    fun getHomeAppUser(slot: Int): String {
        require(slot in 1..8)
        return prefs.getString(userKeyForSlot(slot), "") ?: ""
    }
    fun setHomeAppUser(slot: Int, value: String) {
        require(slot in 1..8)
        prefs.edit { putString(userKeyForSlot(slot), value) }
    }

    /** Website shortcut URL for a home slot; "" when the slot holds an app. */
    fun getHomeAppUrl(slot: Int): String {
        require(slot in 1..8)
        return prefs.getString(urlKeyForSlot(slot), "") ?: ""
    }
    fun setHomeAppUrl(slot: Int, value: String) {
        require(slot in 1..8)
        prefs.edit { putString(urlKeyForSlot(slot), value) }
    }

    fun getAppRenameLabel(appPackage: String): String = prefs.getString("RENAME_$appPackage", "").toString()

    fun setAppRenameLabel(appPackage: String, renameLabel: String) = prefs.edit { putString("RENAME_$appPackage", renameLabel) }

    // Import and restore write the theme-schedule and daily-wallpaper settings
    // without their WorkManager jobs; MainActivity reschedules on its next create.
    // A flag rather than a check on every start keeps WorkManager off cold start.
    var scheduledJobsStale: Boolean
        get() = prefs.getBoolean(SCHEDULED_JOBS_STALE, false)
        set(value) = prefs.edit { putBoolean(SCHEDULED_JOBS_STALE, value) }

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
        PERIODIC_SELF_RECREATE_ENABLED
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
                is Boolean -> json.put(key, value)
                is Int -> json.put(key, value)
                is Long -> json.put(key, value)
                is Float -> json.put(key, value.toDouble())
                is String -> json.put(key, value)
                is Set<*> -> {
                    val arr = org.json.JSONArray()
                    for (item in value) arr.put(item)
                    json.put(key, arr)
                }
            }
        }
        return json
    }

    fun importFromJson(json: JSONObject, keepFocusSettings: Boolean = false) {
        if (!json.has("__parem_export_version")) {
            throw IllegalArgumentException("Not a valid Parem Launcher settings file")
        }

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
        val excludedValues = mutableMapOf<String, Any?>()
        for (key in keptKeys) {
            if (prefs.contains(key)) {
                excludedValues[key] = prefs.all[key]
            }
        }
        prefs.edit {
            clear()
            if (retainedTextSize != null) putFloat(TEXT_SIZE_SCALE, retainedTextSize)
            for ((key, value) in excludedValues) {
                when (value) {
                    is Int -> putInt(key, value)
                    is Long -> putLong(key, value)
                    is String -> putString(key, value)
                    is Boolean -> putBoolean(key, value)
                    is Float -> putFloat(key, value)
                    is Set<*> -> @Suppress("UNCHECKED_CAST") putStringSet(key, value as Set<String>)
                }
            }
            for ((key, value) in validated) {
                if (key in keptKeys) continue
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
