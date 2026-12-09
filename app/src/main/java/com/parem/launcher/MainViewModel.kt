package com.parem.launcher

import android.app.Application
import android.util.Log
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.BroadcastReceiver
import android.content.pm.PackageManager
import android.net.Uri
import android.content.pm.LauncherApps
import android.os.Build
import android.os.UserHandle
import android.os.UserManager
import androidx.core.content.ContextCompat
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.MutableLiveData
import androidx.lifecycle.viewModelScope
import androidx.work.BackoffPolicy
import androidx.work.Constraints
import androidx.work.ExistingPeriodicWorkPolicy
import androidx.work.NetworkType
import androidx.work.PeriodicWorkRequestBuilder
import androidx.work.WorkManager
import com.parem.launcher.helper.CrashReporter
import com.parem.launcher.data.AppModel
import com.parem.launcher.data.Constants
import com.parem.launcher.data.Prefs
import com.parem.launcher.helper.AppOpenCounter
import com.parem.launcher.helper.FocusModeManager
import com.parem.launcher.helper.GestureLetterManager
import com.parem.launcher.helper.GrayscaleController
import com.parem.launcher.helper.SingleLiveEvent
import com.parem.launcher.helper.UsageStatsHelper
import com.parem.launcher.helper.WallpaperWorker
import com.parem.launcher.helper.WeatherManager
import com.parem.launcher.helper.WebShortcut
import com.parem.launcher.helper.getAppsList
import com.parem.launcher.helper.ScreenTimeFreshness
import com.parem.launcher.helper.isParemDefault
import com.parem.launcher.helper.isPackageInstalled
import com.parem.launcher.helper.PackageChangeTracker
import com.parem.launcher.helper.privateProfile
import com.parem.launcher.helper.showToast
import com.parem.launcher.helper.notifications.QuietNotificationsManager
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.util.concurrent.TimeUnit


class MainViewModel(application: Application) : AndroidViewModel(application) {
    private val appContext by lazy { application.applicationContext }
    private val prefs = Prefs(appContext)
    private val launcherApps by lazy {
        appContext.getSystemService(Context.LAUNCHER_APPS_SERVICE) as LauncherApps
    }

    val refreshHome = MutableLiveData<Boolean>()
    val toggleDateTime = MutableLiveData<Unit>()
    val updateSwipeApps = MutableLiveData<Unit>()
    val appList = MutableLiveData<List<AppModel>?>()
    val hiddenApps = MutableLiveData<List<AppModel>?>()
    val isParemDefault = MutableLiveData<Boolean>()
    val homeAppAlignment = MutableLiveData<Int>()
    val screenTimeValue = MutableLiveData<Long>()
    val perAppScreenTime = MutableLiveData<Map<String, Long>>()
    val weatherValue = MutableLiveData<String>()

    private var lastWeatherFetch: Long = 0L

    val showDialog = SingleLiveEvent<String>()
    val resetLauncherLiveData = SingleLiveEvent<Unit?>()

    // Private Space lock/unlock is not a package change, so it needs its own
    // invalidation (trap #5) or an unlock would keep serving the locked query.
    private var profileReceiver: BroadcastReceiver? = null

    init {
        // The raw app-list and icon caches are trusted only while this
        // tracker's stamp is unchanged; the activity-scoped ViewModel is the
        // longest-lived owner available, so it holds the registration.
        PackageChangeTracker.register(appContext)
        registerProfileReceiver()
    }

    private fun registerProfileReceiver() {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.VANILLA_ICE_CREAM) return
        val receiver = object : BroadcastReceiver() {
            override fun onReceive(context: Context?, intent: Intent?) {
                PackageChangeTracker.invalidate()
                getAppList()
                getHiddenApps()
            }
        }
        val filter = IntentFilter().apply {
            addAction(Intent.ACTION_PROFILE_AVAILABLE)
            addAction(Intent.ACTION_PROFILE_UNAVAILABLE)
        }
        ContextCompat.registerReceiver(appContext, receiver, filter, ContextCompat.RECEIVER_NOT_EXPORTED)
        profileReceiver = receiver
    }

    /**
     * How many home-app slots actually fit the current home layout, measured
     * by HomeFragment's fitting pass (widgets and the clock eat vertical
     * space). Stays 8 until first measured. The settings picker caps the
     * number-of-apps selection with it so a chosen count is never silently
     * hidden behind a widget.
     */
    @Volatile var homeAppsCapacity: Int = 8

    override fun onCleared() {
        profileReceiver?.let { appContext.unregisterReceiver(it) }
        profileReceiver = null
        PackageChangeTracker.unregister()
        super.onCleared()
    }

    fun selectedApp(appModel: AppModel, flag: Int, gestureLetter: Char? = null, sourceBounds: android.graphics.Rect? = null) {
        when (flag) {
            Constants.FLAG_LAUNCH_APP, Constants.FLAG_HIDDEN_APPS -> {
                // Before the package check: a website's package is the browser the
                // launch gate picked (or "" from an ungated caller) and must not be
                // judged as an app launch
                if (appModel.url != null) {
                    launchUrl(appModel.url, appModel.appPackage)
                    return
                }
                if (com.parem.launcher.helper.LaunchGate.decide(
                    FocusModeManager.isAppAllowed(appContext, appModel.appPackage), false, false, false,
                ) == com.parem.launcher.helper.LaunchGate.Decision.BLOCK) {
                    showFocusBlocked()
                    return
                }
                if (appModel.shortcutId != null) {
                    launchShortcut(appModel, appModel.shortcutId, sourceBounds)
                    return
                }
                launchApp(appModel.appPackage, appModel.activityClassName, appModel.user, appModel.isPrivate, sourceBounds)
            }

            in Constants.FLAG_SET_HOME_APP_1..Constants.FLAG_SET_HOME_APP_8 -> {
                // Replace only after a successful selection; cancellation keeps the folder.
                com.parem.launcher.helper.FolderManager(getApplication()).removeFolder(flag)
                prefs.setHomeAppName(flag, appModel.appLabel)
                prefs.setHomeAppPackage(flag, appModel.appPackage)
                prefs.setHomeAppUser(flag, appModel.user.toString())
                prefs.setHomeAppActivityClassName(flag, appModel.activityClassName)
                // Picking a normal app clears a website left on the slot
                prefs.setHomeAppUrl(flag, appModel.url ?: "")
                refreshHome.postValue(false)
            }

            Constants.FLAG_SET_SWIPE_LEFT_APP -> {
                prefs.appNameSwipeLeft = appModel.appLabel
                prefs.appPackageSwipeLeft = appModel.appPackage
                prefs.appUserSwipeLeft = appModel.user.toString()
                prefs.appActivityClassNameSwipeLeft = appModel.activityClassName
                // The settings card leaves the action alone until an app is picked
                prefs.swipeLeftAction = Constants.GestureAction.OPEN_APP
                prefs.swipeLeftEnabled = true
                updateSwipeApps.postValue(Unit)
            }

            Constants.FLAG_SET_SWIPE_RIGHT_APP -> {
                prefs.appNameSwipeRight = appModel.appLabel
                prefs.appPackageSwipeRight = appModel.appPackage
                prefs.appUserSwipeRight = appModel.user.toString()
                prefs.appActivityClassNameSwipeRight = appModel.activityClassName
                // The settings card leaves the action alone until an app is picked
                prefs.swipeRightAction = Constants.GestureAction.OPEN_APP
                prefs.swipeRightEnabled = true
                updateSwipeApps.postValue(Unit)
            }

            Constants.FLAG_SET_CLOCK_APP -> {
                prefs.clockAppPackage = appModel.appPackage
                prefs.clockAppUser = appModel.user.toString()
                prefs.clockAppClassName = appModel.activityClassName
            }

            Constants.FLAG_SET_CALENDAR_APP -> {
                prefs.calendarAppPackage = appModel.appPackage
                prefs.calendarAppUser = appModel.user.toString()
                prefs.calendarAppClassName = appModel.activityClassName
            }

            Constants.FLAG_SET_DOUBLE_TAP_APP -> {
                com.parem.launcher.helper.DoubleTapActionManager.setApp(
                    appContext,
                    appModel.appPackage,
                    appModel.activityClassName ?: "",
                    appModel.user.toString()
                )
                com.parem.launcher.helper.DoubleTapActionManager.setAction(appContext, Constants.GestureAction.OPEN_APP)
            }

            Constants.FLAG_SET_GESTURE_LETTER_APP -> {
                gestureLetter?.let { letter ->
                    GestureLetterManager.setMapping(
                        appContext, letter,
                        appModel.appPackage,
                        appModel.activityClassName ?: "",
                        appModel.user.toString()
                    )
                }
            }

            Constants.FLAG_PICK_SILENT_APP ->
                QuietNotificationsManager.openAppNotificationSettings(appContext, appModel.appPackage)
        }
    }

    private fun showFocusBlocked() = FocusModeManager.showBlocked(appContext)

    /**
     * [packageName] is the app BadHabitDialogs.gateWebOpen gated and the intent
     * is pinned to it, so the limit and pause that ran apply to the receiver; the
     * focus resolution below is only the backstop for an ungated caller.
     */
    private fun launchUrl(url: String, packageName: String) {
        val safeUrl = WebShortcut.normalize(url) ?: run {
            appContext.showToast(appContext.getString(R.string.unable_to_open_link))
            return
        }
        val intent = Intent(Intent.ACTION_VIEW, Uri.parse(safeUrl)).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        if (packageName.isNotEmpty()) {
            if (!FocusModeManager.isAppAllowed(appContext, packageName)) {
                showFocusBlocked()
                return
            }
            intent.setPackage(packageName)
        } else if (FocusModeManager.isActive(appContext)) {
            val pm = appContext.packageManager
            val handler = pm.resolveActivity(intent, PackageManager.MATCH_DEFAULT_ONLY)?.activityInfo?.packageName
            if (handler != null && handler != "android") {
                if (!FocusModeManager.isAppAllowed(appContext, handler)) {
                    showFocusBlocked()
                    return
                }
            } else {
                // No default browser: the system chooser would also offer
                // browsers focus blocks, so pin the first whitelisted one
                val allowed = pm.queryIntentActivities(intent, PackageManager.MATCH_DEFAULT_ONLY)
                    .map { it.activityInfo.packageName }
                    .firstOrNull { FocusModeManager.isAppAllowed(appContext, it) }
                if (allowed == null) {
                    showFocusBlocked()
                    return
                }
                intent.setPackage(allowed)
            }
        }
        try {
            appContext.startActivity(intent)
        } catch (_: Exception) {
            appContext.showToast(appContext.getString(R.string.unable_to_open_link))
        }
    }

    private fun launchApp(packageName: String, activityClassName: String?, userHandle: UserHandle, isPrivate: Boolean = false, sourceBounds: android.graphics.Rect? = null) {
        // Fast path: the activity is known for every home slot and drawer row —
        // launch synchronously instead of paying two dispatcher hops per tap
        if (!activityClassName.isNullOrBlank()) {
            if (startApp(ComponentName(packageName, activityClassName), userHandle, packageName, isPrivate, sourceBounds, reportFailure = false)) return
            // Stale component (app updated and renamed its activity) — fall through to resolve
        }
        viewModelScope.launch {
            val component = withContext(Dispatchers.IO) {
                try {
                    val activityInfo = launcherApps.getActivityList(packageName, userHandle)
                    activityInfo.lastOrNull()?.componentName
                } catch (e: Exception) {
                    Log.e("MainViewModel", "Failed to resolve activity for $packageName", e)
                    null
                }
            }
            if (component == null) {
                appContext.showToast(appContext.getString(R.string.app_not_found))
                return@launch
            }
            if (!startApp(component, userHandle, packageName, isPrivate, sourceBounds)) {
                appContext.showToast(appContext.getString(R.string.unable_to_open_app))
            }
        }
    }

    /**
     * Any failure toasts, including SecurityException when Parem stopped being
     * the default home after the drawer listed the shortcut.
     */
    private fun launchShortcut(appModel: AppModel, shortcutId: String, sourceBounds: android.graphics.Rect?) {
        try {
            launcherApps.startShortcut(appModel.appPackage, shortcutId, sourceBounds, null, appModel.user)
            if (!appModel.isPrivate) AppOpenCounter.increment(appContext, appModel.appPackage)
        } catch (e: Exception) {
            // Shortcut IDs can be built from contact identifiers and exception text may repeat
            // them, so log only the app and the exception type
            Log.e("MainViewModel", "Failed to start a shortcut of ${appModel.appPackage}: ${e.javaClass.simpleName}")
            appContext.showToast(appContext.getString(R.string.unable_to_open_app))
        }
    }

    /** Returns true if the app was started. */
    private fun startApp(
        component: ComponentName,
        userHandle: UserHandle,
        packageName: String,
        isPrivate: Boolean,
        sourceBounds: android.graphics.Rect?,
        reportFailure: Boolean = true
    ): Boolean {
        val started = try {
            launcherApps.startMainActivity(component, userHandle, sourceBounds, null)
            // Open counts sit in the main prefs file, which a device transfer copies; a private package name must never land there
            if (!isPrivate) AppOpenCounter.increment(appContext, packageName)
            true
        } catch (e: Exception) {
            // A saved component may stop being a launcher entry after an update.
            // Let launchApp resolve a fresh entry in the SAME profile; retrying
            // under the current user can open the wrong copy of a work/private app.
            if (reportFailure) CrashReporter.reportNonFatal("MainViewModel", e)
            else Log.w("MainViewModel", "Saved launcher activity failed; resolving again", e)
            false
        }
        // Grey before the app draws, so there is no colour flash; only after a
        // launch that worked, and only when home can bring colour back
        if (started && GrayscaleController.isAppMarked(appContext, packageName) && GrayscaleController.appModeReady(appContext))
            GrayscaleController.setAppForeground(appContext, true)
        return started
    }

    // What the last getAppList asked appList to hold; a picker repeats it when it reloads
    var appListIncludesHidden = false
        private set

    fun getAppList(includeHiddenApps: Boolean = false) {
        appListIncludesHidden = includeHiddenApps
        viewModelScope.launch(Dispatchers.IO) {
            // Always includes private apps: appList is shared by every non-hidden
            // drawer flag, so AppDrawerAdapter.setAppList gates them per flag.
            appList.postValue(getAppsList(appContext, prefs, includeRegularApps = true, includeHiddenApps, includePrivate = true))
        }
    }

    fun getHiddenApps() {
        viewModelScope.launch(Dispatchers.IO) {
            hiddenApps.postValue(getAppsList(appContext, prefs, includeRegularApps = false, includeHiddenApps = true))
        }
    }

    /** Locks or unlocks the Private Space; the system shows the credential prompt on unlock. */
    fun setPrivateLocked(locked: Boolean) {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.VANILLA_ICE_CREAM) return
        val profile = privateProfile(appContext) ?: return
        try {
            (appContext.getSystemService(Context.USER_SERVICE) as UserManager)
                .requestQuietModeEnabled(locked, profile)
        } catch (e: Exception) {
            Log.e("MainViewModel", "Failed to change the private space lock", e)
        }
    }

    fun isParemDefault() {
        viewModelScope.launch(Dispatchers.IO) {
            // resolveActivity is a binder IPC; it ran on the main thread on
            // every home resume before PAREM-117
            isParemDefault.postValue(isParemDefault(appContext))
        }
    }

    fun setWallpaperWorker() {
        val constraints = Constraints.Builder()
            .setRequiredNetworkType(NetworkType.CONNECTED)
            .setRequiresBatteryNotLow(true)
            .build()
        val uploadWorkRequest = PeriodicWorkRequestBuilder<WallpaperWorker>(8, TimeUnit.HOURS)
            .setBackoffCriteria(BackoffPolicy.LINEAR, 1, TimeUnit.HOURS)
            .setConstraints(constraints)
            .build()
        WorkManager
            .getInstance(appContext)
            .enqueueUniquePeriodicWork(
                Constants.WALLPAPER_WORKER_NAME,
                ExistingPeriodicWorkPolicy.KEEP,
                uploadWorkRequest
            )
    }

    fun cancelWallpaperWorker() {
        WorkManager.getInstance(appContext).cancelUniqueWork(Constants.WALLPAPER_WORKER_NAME)
        prefs.dailyWallpaperUrl = ""
        prefs.dailyWallpaper = false
    }

    /** Turning weather off cleared the cache, so a newly picked place must not wait out the throttle. */
    fun resetWeatherThrottle() {
        lastWeatherFetch = 0L
    }

    fun getWeather() {
        if (!WeatherManager.isEnabled(appContext)) {
            WeatherManager.clearUnusedData(appContext)
            return
        }
        val now = System.currentTimeMillis()
        // 30 min throttle; a fetch stamped in the future, from a clock set back since, does not hold it
        if (now - lastWeatherFetch in 0 until 30 * 60 * 1000L) return
        lastWeatherFetch = now
        viewModelScope.launch(Dispatchers.IO) {
            val temp = WeatherManager.fetchWeather(appContext)
            if (temp != null) {
                weatherValue.postValue(temp)
            } else {
                val cached = WeatherManager.getCachedTemp(appContext)
                if (cached.isNotEmpty()) weatherValue.postValue(cached)
            }
        }
    }

    fun updateHomeAlignment(gravity: Int) {
        prefs.homeAlignment = gravity
        homeAppAlignment.value = gravity
    }

    fun getTodaysScreenTime() {
        // The throttle is persisted but the value is not: a new process inside
        // the minute must still post once, or home shows an empty tile
        if (screenTimeValue.value != null &&
            !ScreenTimeFreshness.homeRefreshDue(System.currentTimeMillis(), prefs.screenTimeLastUpdated)) return

        viewModelScope.launch(Dispatchers.IO) {
            val endTime = System.currentTimeMillis()
            // Total = sum of the shared per-app map, so the home screen, drawer
            // and limit checks all reuse one cached event-log scan (PAREM-115).
            val timeSpent = UsageStatsHelper.getPerAppUsageToday(appContext).values.sum()
            screenTimeValue.postValue(timeSpent)
            prefs.screenTimeLastUpdated = endTime
        }
    }

    fun getPerAppScreenTime() {
        viewModelScope.launch(Dispatchers.IO) {
            // The helper's 60s TTL throttles this path (it used to re-scan on
            // every drawer open).
            perAppScreenTime.postValue(UsageStatsHelper.getPerAppUsageToday(appContext))
        }
    }

    fun setDefaultClockApp() {
        viewModelScope.launch(Dispatchers.IO) {
            try {
                Constants.CLOCK_APP_PACKAGES.firstOrNull { appContext.isPackageInstalled(it) }?.let { packageName ->
                    appContext.packageManager.getLaunchIntentForPackage(packageName)?.component?.className?.let {
                        prefs.clockAppPackage = packageName
                        prefs.clockAppClassName = it
                        prefs.clockAppUser = android.os.Process.myUserHandle().toString()
                    }
                }
            } catch (e: Exception) {
                Log.e("MainViewModel", "Failed to set default clock app", e)
            }
        }
    }
}
