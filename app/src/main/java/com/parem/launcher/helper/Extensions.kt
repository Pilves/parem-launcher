package com.parem.launcher.helper

import android.icu.text.MeasureFormat
import android.icu.util.Measure
import android.icu.util.MeasureUnit
import android.app.Activity
import android.util.Log
import android.app.AppOpsManager
import android.app.SearchManager
import android.app.role.RoleManager
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.pm.LauncherApps
import android.content.pm.PackageManager
import android.content.res.Resources
import android.os.Build
import android.os.UserHandle
import android.provider.Settings
import android.view.View
import android.view.ViewTreeObserver
import android.view.WindowManager
import android.view.inputmethod.InputMethodManager
import androidx.activity.result.ActivityResultLauncher
import androidx.core.graphics.Insets
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import com.parem.launcher.R
import java.time.Instant
import java.time.ZoneId
import java.time.temporal.ChronoUnit
import java.util.Calendar
import java.util.Locale

fun View.hideKeyboard() {
    this.clearFocus()
    val imm = context.getSystemService(Context.INPUT_METHOD_SERVICE) as InputMethodManager
    imm.hideSoftInputFromWindow(windowToken, 0)
}

fun View.showKeyboard(show: Boolean = true) {
    if (show.not()) return
    if (this.requestFocus()) {
        val target = findFocus() ?: this
        val request = Runnable {
            // hideKeyboard clears focus, so a hide in the meantime cancels this
            if (target.isFocused) {
                val imm = context.getSystemService(Context.INPUT_METHOD_SERVICE) as InputMethodManager
                imm.showSoftInput(target, InputMethodManager.SHOW_IMPLICIT)
            }
        }
        if (!target.isAttachedToWindow || target.hasWindowFocus()) {
            target.postDelayed(request, 100)
            return
        }
        // Android drops a show request made before the window has input focus
        // (just after landing on home), so make it once focus arrives.
        val observer = target.viewTreeObserver
        observer.addOnWindowFocusChangeListener(object : ViewTreeObserver.OnWindowFocusChangeListener {
            override fun onWindowFocusChanged(hasFocus: Boolean) {
                if (!hasFocus) return
                if (observer.isAlive) observer.removeOnWindowFocusChangeListener(this)
                target.postDelayed(request, 100)
            }
        })
    }
}


fun Activity.showLauncherSelector(launcher: ActivityResultLauncher<Intent>) {
    val roleManager = getSystemService(Context.ROLE_SERVICE) as RoleManager
    if (roleManager.isRoleAvailable(RoleManager.ROLE_HOME)) {
        val intent = roleManager.createRequestRoleIntent(RoleManager.ROLE_HOME)
        launcher.launch(intent)
    } else
        resetDefaultLauncher()
}

private fun Context.resetDefaultLauncher() {
    try {
        val componentName = ComponentName(this, FakeHomeActivity::class.java)
        packageManager.setComponentEnabledSetting(
            componentName,
            PackageManager.COMPONENT_ENABLED_STATE_ENABLED,
            PackageManager.DONT_KILL_APP
        )
        val selector = Intent(Intent.ACTION_MAIN)
        selector.addCategory(Intent.CATEGORY_HOME)
        startActivity(selector)
        packageManager.setComponentEnabledSetting(
            componentName,
            PackageManager.COMPONENT_ENABLED_STATE_DISABLED,
            PackageManager.DONT_KILL_APP
        )
    } catch (e: Exception) {
        Log.e("Extensions", "Failed to reset default launcher", e)
    }
}

// The compat controller keeps the edge-to-edge layout flags on API 29, which the
// old raw systemUiVisibility writes used to clear
fun Activity.setStatusBarVisible(visible: Boolean) {
    val controller = WindowInsetsControllerCompat(window, window.decorView)
    if (visible) controller.show(WindowInsetsCompat.Type.statusBars())
    else controller.hide(WindowInsetsCompat.Type.statusBars())
}

fun Context.resetLauncherViaFakeActivity() {
    resetDefaultLauncher()
    if (getDefaultLauncherPackage(this).contains("."))
        startActivity(Intent(Settings.ACTION_MANAGE_DEFAULT_APPS_SETTINGS))
}

/** [packageName] pins the search to the app the launch gate was run for. */
fun Context.openSearch(query: String? = null, packageName: String? = null) {
    try {
        val intent = Intent(Intent.ACTION_WEB_SEARCH)
        intent.putExtra(SearchManager.QUERY, query ?: "")
        if (!packageName.isNullOrEmpty()) intent.setPackage(packageName)
        startActivity(intent)
    } catch (e: Exception) {
        showToast("No search app found")
    }
}

// Per process: the built-in display doesn't change type at runtime
private var isEinkDevice: Boolean? = null

fun Context.isEinkDisplay(): Boolean {
    isEinkDevice?.let { return it }
    // Boox devices report 60 Hz+, so the refresh-rate check alone misses them
    if (isOnyxDevice() || EinkDetector.isEinkBrand(Build.BRAND, Build.MANUFACTURER, Build.MODEL))
        return true.also { isEinkDevice = it }
    // Not cached when the display can't be read (e.g. a non-visual context), so a later
    // call from an Activity still gets a real answer
    return hasEinkRefreshRate()?.also { isEinkDevice = it } ?: false
}

private fun Context.hasEinkRefreshRate(): Boolean? {
    return try {
        val currentDisplay = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            display
        } else {
            @Suppress("DEPRECATION")
            (getSystemService(Context.WINDOW_SERVICE) as WindowManager).defaultDisplay
        } ?: return null
        // Check the max supported refresh rate, not the current one: adaptive refresh
        // rate (LTPO) displays drop to 1-10 Hz when idle without being e-ink (Olauncher #724)
        val maxRefreshRate = currentDisplay.supportedModes.maxOfOrNull { it.refreshRate } ?: currentDisplay.refreshRate
        EinkDetector.isEinkRefreshRate(maxRefreshRate)
    } catch (e: Exception) {
        Log.e("Extensions", "Failed to detect e-ink display", e)
        null
    }
}

private fun isOnyxDevice(): Boolean {
    return try {
        // Onyx firmware ships its e-ink SDK classes in the boot classpath
        Class.forName("android.onyx.ViewUpdateHelper")
        true
    } catch (ignored: Throwable) {
        false
    }
}

/** One gate for every animation site: e-ink, or the user turned any system animation scale to 0. */
fun Context.skipAnimations(): Boolean = isEinkDisplay() || isSystemAnimationsDisabled()

private fun Context.isSystemAnimationsDisabled(): Boolean {
    return try {
        Settings.Global.getFloat(contentResolver, Settings.Global.WINDOW_ANIMATION_SCALE, 1f) == 0f
                || Settings.Global.getFloat(contentResolver, Settings.Global.TRANSITION_ANIMATION_SCALE, 1f) == 0f
                || Settings.Global.getFloat(contentResolver, Settings.Global.ANIMATOR_DURATION_SCALE, 1f) == 0f
    } catch (e: Exception) {
        Log.e("Extensions", "Failed to read system animation scales", e)
        false
    }
}

fun Context.isPackageInstalled(packageName: String, userHandle: UserHandle = android.os.Process.myUserHandle()): Boolean {
    val launcher = getSystemService(Context.LAUNCHER_APPS_SERVICE) as LauncherApps
    val activityInfo = launcher.getActivityList(packageName, userHandle)
    return activityInfo.isNotEmpty()
}

fun Context.appUsagePermissionGranted(): Boolean {
    val appOpsManager = getSystemService(Context.APP_OPS_SERVICE) as AppOpsManager
    return appOpsManager.unsafeCheckOpNoThrow(
        "android:get_usage_stats",
        android.os.Process.myUid(),
        packageName
    ) == AppOpsManager.MODE_ALLOWED
}

// Drawer rows format on every bind; getInstance loads locale data each call
@Volatile
private var narrowDuration: Pair<Locale, MeasureFormat>? = null

private fun narrowDurationFormat(locale: Locale): MeasureFormat =
    narrowDuration?.takeIf { it.first == locale }?.second
        ?: MeasureFormat.getInstance(locale, MeasureFormat.FormatWidth.NARROW).also { narrowDuration = locale to it }

/** A duration in the phone's language: "1h 5m", "12 Min.", "12 мин". */
fun Context.formattedTimeSpent(timeSpent: Long): String {
    val totalMinutes = timeSpent / 60_000
    val hours = totalMinutes / 60
    val minutes = totalMinutes % 60
    val format = narrowDurationFormat(resources.configuration.locales[0])
    return when {
        timeSpent in 1 until 60_000 -> getString(R.string.time_spent_under, format.format(Measure(1, MeasureUnit.MINUTE)))
        hours > 0 && minutes > 0 -> format.formatMeasures(Measure(hours, MeasureUnit.HOUR), Measure(minutes, MeasureUnit.MINUTE))
        hours > 0 -> format.format(Measure(hours, MeasureUnit.HOUR))
        else -> format.format(Measure(totalMinutes, MeasureUnit.MINUTE))
    }
}

/** "Settings › <section>", from the section's own title so a renamed section stays right. */
fun Context.settingsPath(section: Int): String = getString(R.string.setting_hint, getString(section))

fun Long.convertEpochToMidnight(): Long {
    val calendar = Calendar.getInstance()
    calendar.timeInMillis = this
    calendar.set(Calendar.HOUR_OF_DAY, 0)
    calendar.set(Calendar.MINUTE, 0)
    calendar.set(Calendar.SECOND, 0)
    calendar.set(Calendar.MILLISECOND, 0)
    return calendar.timeInMillis
}

fun Long.isDaySince(): Int = calendarDaysBetween(this, System.currentTimeMillis(), ZoneId.systemDefault())

/**
 * Calendar days from [fromMs] to [toMs] in [zone]; negative when [toMs] is earlier.
 * Counted on dates, not 24-hour steps: a spring-forward night makes that day 23 hours
 * long, and dividing by 24 hours came out a day short.
 */
internal fun calendarDaysBetween(fromMs: Long, toMs: Long, zone: ZoneId): Int =
    ChronoUnit.DAYS.between(
        Instant.ofEpochMilli(fromMs).atZone(zone).toLocalDate(),
        Instant.ofEpochMilli(toMs).atZone(zone).toLocalDate()
    ).toInt()

fun Int.dpToPx(): Int {
    return (this * Resources.getSystem().displayMetrics.density).toInt()
}

/**
 * Pads [this] by the system bars and display cutout (and the keyboard when [ime]) on top
 * of its layout padding: the window is edge-to-edge, so content would otherwise sit under
 * them. Call once after inflation; the layout padding is the design spacing.
 */
fun View.padForSystemBars(ime: Boolean = false) {
    val base = Insets.of(paddingLeft, paddingTop, paddingRight, paddingBottom)
    var types = WindowInsetsCompat.Type.systemBars() or WindowInsetsCompat.Type.displayCutout()
    if (ime) types = types or WindowInsetsCompat.Type.ime()
    ViewCompat.setOnApplyWindowInsetsListener(this) { v, insets ->
        val i = insets.getInsets(types)
        v.setPadding(base.left + i.left, base.top + i.top, base.right + i.right, base.bottom + i.bottom)
        insets
    }
}
