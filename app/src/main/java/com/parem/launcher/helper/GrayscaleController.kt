package com.parem.launcher.helper

import android.Manifest
import android.app.usage.UsageEvents
import android.app.usage.UsageStatsManager
import android.content.BroadcastReceiver
import android.content.ContentResolver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.SharedPreferences
import android.content.pm.PackageManager
import android.os.Handler
import android.os.HandlerThread
import android.os.Looper
import android.os.PowerManager
import android.os.Process
import android.os.SystemClock
import android.provider.Settings
import android.util.Log
import androidx.core.content.ContextCompat
import androidx.core.content.edit
import androidx.work.ExistingWorkPolicy
import androidx.work.OneTimeWorkRequestBuilder
import androidx.work.WorkManager
import androidx.work.Worker
import androidx.work.WorkerParameters
import com.parem.launcher.data.paremPrefs
import com.parem.launcher.helper.GrayscalePolicy.Action
import com.parem.launcher.helper.GrayscalePolicy.State
import java.util.concurrent.TimeUnit
import kotlin.math.abs

/**
 * System grayscale through the Secure-settings daltonizer. Needs
 * WRITE_SECURE_SETTINGS, which only adb can grant (GrayscalePairing does it on
 * the phone itself in full builds; the WebUSB page and the adb command are the fallbacks).
 *
 * [reconcile] is the only writer and is idempotent: it runs at launcher start,
 * on every home resume, after each trigger change and from the focus-end
 * worker, so a crash or a missed callback heals on the next home press.
 */
object GrayscaleController {

    private const val TAG = "Grayscale"

    // Exported: the user's choices
    const val KEY_ON_FOCUS = "GRAYSCALE_ON_FOCUS"
    const val KEY_ON_LIMIT = "GRAYSCALE_ON_LIMIT"
    const val KEY_APPS = "GRAYSCALE_APPS"
    // Device-moment state, excluded from export
    const val KEY_MANUAL = "GRAYSCALE_MANUAL"
    const val KEY_APPLIED = "GRAYSCALE_APPLIED"
    const val KEY_SUPPRESSED = "GRAYSCALE_SUPPRESSED"
    const val KEY_LIMIT_OVERRIDE = "GRAYSCALE_LIMIT_OVERRIDE"
    const val KEY_LEFT_SINCE_OVERRIDE = "GRAYSCALE_LEFT_SINCE_OVERRIDE"
    const val KEY_PREV_ENABLED = "GRAYSCALE_PREV_ENABLED"
    const val KEY_PREV_MODE = "GRAYSCALE_PREV_MODE"
    const val KEY_APP_FG = "GRAYSCALE_APP_FG"

    // @hide constants in Settings.Secure
    private const val SECURE_ENABLED = "accessibility_display_daltonizer_enabled"
    private const val SECURE_MODE = "accessibility_display_daltonizer"
    // AccessibilityManager.DALTONIZER_CORRECT_DEUTERANOMALY, the system default
    // mode; restored when the mode had never been set
    private const val DEFAULT_MODE = 12
    private const val MODE_UNSET = -1

    private const val FOCUS_END_WORK = "grayscale_focus_end"
    private const val FOCUS_END_SLACK_MS = 100L
    private const val KEY_FOCUS_END_TIME = "FOCUS_MODE_END_TIME"

    fun isGranted(context: Context): Boolean =
        context.checkSelfPermission(Manifest.permission.WRITE_SECURE_SETTINGS) == PackageManager.PERMISSION_GRANTED

    fun isManual(context: Context) = context.paremPrefs().getBoolean(KEY_MANUAL, false)
    fun isOnFocus(context: Context) = context.paremPrefs().getBoolean(KEY_ON_FOCUS, false)
    fun isOnLimit(context: Context) = context.paremPrefs().getBoolean(KEY_ON_LIMIT, false)

    /** "Now" is an explicit choice inside Parem, so it also lifts a user override. */
    fun setManual(context: Context, on: Boolean) {
        context.paremPrefs().edit(commit = true) {
            putBoolean(KEY_MANUAL, on)
            putBoolean(KEY_SUPPRESSED, false)
        }
        reconcile(context)
    }

    /** Restore the manual choice if access disappears while a quick action runs. */
    fun toggleManualIfGranted(context: Context): Boolean {
        if (!isGranted(context)) return false
        val p = context.paremPrefs()
        val previousManual = p.getBoolean(KEY_MANUAL, false)
        val previousSuppressed = p.getBoolean(KEY_SUPPRESSED, false)
        setManual(context, !previousManual)
        if (isGranted(context)) return true
        p.edit(commit = true) {
            putBoolean(KEY_MANUAL, previousManual)
            putBoolean(KEY_SUPPRESSED, previousSuppressed)
        }
        return false
    }

    fun setOnFocus(context: Context, on: Boolean) {
        context.paremPrefs().edit(commit = true) { putBoolean(KEY_ON_FOCUS, on) }
        reconcile(context)
    }

    fun setOnLimit(context: Context, on: Boolean) {
        context.paremPrefs().edit(commit = true) { putBoolean(KEY_ON_LIMIT, on) }
        reconcile(context)
    }

    /** Existing choices or ownership mean grant setup is a repair, not a fresh manual enable. */
    fun hasExistingGrayscaleState(context: Context): Boolean {
        val p = context.paremPrefs()
        return listOf(KEY_MANUAL, KEY_ON_FOCUS, KEY_ON_LIMIT, KEY_APPLIED, KEY_SUPPRESSED,
            KEY_LIMIT_OVERRIDE, KEY_APP_FG).any { p.getBoolean(it, false) } || hasMarkedApps(context)
    }

    /**
     * The grant has just arrived, through the sheet or the pairing receiver. A
     * fresh setup from a Grayscale row turns "Now" on, since that was the intent;
     * a repair, or a grant for an app mark ([turnOnIfFresh] false), only
     * reconciles. Returns whether it turned "Now" on.
     */
    fun finishGrant(context: Context, turnOnIfFresh: Boolean): Boolean {
        val fresh = turnOnIfFresh && !hasExistingGrayscaleState(context) && !restorationPending(context)
        if (fresh) setManual(context, true) else reconcile(context)
        return fresh
    }

    /** Only the policy can establish that restoration is currently pending. */
    fun restorationPendingWithoutAccess(context: Context): Boolean =
        !isGranted(context) && restorationPending(context)

    fun restorationPending(context: Context): Boolean {
        val p = context.paremPrefs()
        val desired = GrayscalePolicy.desired(
            manual = p.getBoolean(KEY_MANUAL, false),
            onFocus = p.getBoolean(KEY_ON_FOCUS, false),
            focusActive = FocusModeManager.isActive(context),
            onLimit = p.getBoolean(KEY_ON_LIMIT, false),
            limitOverride = p.getBoolean(KEY_LIMIT_OVERRIDE, false),
            appForeground = p.getBoolean(KEY_APP_FG, false),
        )
        return GrayscalePolicy.plan(desired, p.getBoolean(KEY_APPLIED, false),
            p.getBoolean(KEY_SUPPRESSED, false), read(context.contentResolver)) == Action.RESTORE
    }

    // reconcile runs on the main thread, the focus-end worker and the pairing
    // receiver's thread. Unserialised, two of them can plan from the same reads:
    // both RESTORE (the second writes the default over the saved state) or one
    // reads the other's restored colour as a user override.
    private val reconcileLock = Any()

    fun reconcile(context: Context) {
        // Outside the lock, so a WorkManager call never holds up the next plan
        if (synchronized(reconcileLock) { reconcileLocked(context) }) scheduleFocusEnd(context)
    }

    /** Returns whether the focus-end job is needed. */
    private fun reconcileLocked(context: Context): Boolean {
        val p = context.paremPrefs()
        val cr = context.contentResolver
        val current = read(cr)
        val focusActive = FocusModeManager.isActive(context)
        val onFocus = p.getBoolean(KEY_ON_FOCUS, false)
        val desired = GrayscalePolicy.desired(
            manual = p.getBoolean(KEY_MANUAL, false),
            onFocus = onFocus,
            focusActive = focusActive,
            onLimit = p.getBoolean(KEY_ON_LIMIT, false),
            limitOverride = p.getBoolean(KEY_LIMIT_OVERRIDE, false),
            appForeground = p.getBoolean(KEY_APP_FG, false),
        )
        val applied = p.getBoolean(KEY_APPLIED, false)
        val action = GrayscalePolicy.plan(desired, applied, p.getBoolean(KEY_SUPPRESSED, false), current)
        try {
            when (action) {
                Action.APPLY_AND_SAVE -> {
                    if (!isGranted(context)) return false
                    // APPLIED before the write: a crash in between then reads as a
                    // user override (colour stays), never as grey nobody owns
                    p.edit(commit = true) {
                        putBoolean(KEY_PREV_ENABLED, current.enabled)
                        putInt(KEY_PREV_MODE, current.mode)
                        putBoolean(KEY_APPLIED, true)
                    }
                    write(cr, GrayscalePolicy.GREY)
                }
                Action.RESTORE -> {
                    val prevMode = p.getInt(KEY_PREV_MODE, MODE_UNSET)
                    write(cr, State(p.getBoolean(KEY_PREV_ENABLED, false), if (prevMode == MODE_UNSET) DEFAULT_MODE else prevMode))
                    p.edit(commit = true) { clearApplied() }
                }
                Action.USER_OVERRIDE -> p.edit(commit = true) {
                    clearApplied()
                    putBoolean(KEY_MANUAL, false)
                    putBoolean(KEY_SUPPRESSED, true)
                }
                Action.CLEAR_SUPPRESSION -> p.edit(commit = true) { putBoolean(KEY_SUPPRESSED, false) }
                Action.NONE -> Unit
            }
        } catch (e: SecurityException) {
            // Keep the saved state if restoration failed: it can be retried after
            // access returns. A failed application must not claim screen ownership.
            Log.w(TAG, "WRITE_SECURE_SETTINGS missing", e)
            if (action != Action.RESTORE) p.edit(commit = true) { clearApplied() }
            return false
        }
        return p.getBoolean(KEY_APPLIED, false) && onFocus && focusActive
    }

    private fun SharedPreferences.Editor.clearApplied() {
        putBoolean(KEY_APPLIED, false)
        remove(KEY_PREV_ENABLED)
        remove(KEY_PREV_MODE)
    }

    private fun read(cr: ContentResolver) = State(
        enabled = Settings.Secure.getInt(cr, SECURE_ENABLED, 0) == 1,
        mode = Settings.Secure.getInt(cr, SECURE_MODE, MODE_UNSET),
    )

    private fun write(cr: ContentResolver, state: State) {
        if (state.enabled) {
            // Mode first, so turning on never flashes the old correction
            Settings.Secure.putInt(cr, SECURE_MODE, state.mode)
            Settings.Secure.putInt(cr, SECURE_ENABLED, 1)
        } else {
            Settings.Secure.putInt(cr, SECURE_ENABLED, 0)
            Settings.Secure.putInt(cr, SECURE_MODE, state.mode)
        }
    }

    // ---- After a limit: from "Open anyway" until Parem is left and returned to ----

    fun onLimitOverride(context: Context) {
        if (!isOnLimit(context)) return
        context.paremPrefs().edit(commit = true) {
            putBoolean(KEY_LIMIT_OVERRIDE, true)
            putBoolean(KEY_LEFT_SINCE_OVERRIDE, false)
        }
        reconcile(context)
    }

    /** MainActivity.onStop. In prefs, not a field, so it survives process death. */
    fun onLauncherStopped(context: Context) {
        val p = context.paremPrefs()
        if (p.getBoolean(KEY_LIMIT_OVERRIDE, false)) p.edit { putBoolean(KEY_LEFT_SINCE_OVERRIDE, true) }
    }

    /** MainActivity.onStart. Not HomeFragment.onResume: the drawer's pop back home resumes it mid-launch. */
    fun onLauncherStarted(context: Context) {
        val p = context.paremPrefs()
        if (!p.getBoolean(KEY_LIMIT_OVERRIDE, false) || !p.getBoolean(KEY_LEFT_SINCE_OVERRIDE, false)) return
        p.edit(commit = true) {
            putBoolean(KEY_LIMIT_OVERRIDE, false)
            putBoolean(KEY_LEFT_SINCE_OVERRIDE, false)
        }
        reconcile(context)
    }

    // ---- Per-app grayscale: grey while a marked app is in front ----

    // The watch asks the system for usage events every second, so it has its own thread
    private val handler by lazy {
        Handler(HandlerThread("grayscale-watch", Process.THREAD_PRIORITY_BACKGROUND).apply { start() }.looper)
    }
    /** For the instrumented test, which reads the watch's queue. */
    internal val watchLooper: Looper get() = handler.looper

    // Guards [watch] and everything a tick does on its behalf: once Home has stopped the
    // watch, a tick still running on the watch thread must not turn grey back on.
    // Lock order: watchLock, then reconcileLock (a tick calls setAppForeground,
    // which reconciles, while holding watchLock). Nothing reached from
    // reconcileLocked may take watchLock, or Home and the watch thread deadlock.
    private val watchLock = Any()
    @Volatile private var watch: AppWatch? = null

    fun isAppMarked(context: Context, pkg: String) = GrayscalePolicy.isMarked(context.paremPrefs().getString(KEY_APPS, ""), pkg)

    fun hasMarkedApps(context: Context) = !context.paremPrefs().getString(KEY_APPS, "").isNullOrBlank()

    fun toggleAppMark(context: Context, pkg: String) {
        val p = context.paremPrefs()
        p.edit { putString(KEY_APPS, GrayscalePolicy.toggle(p.getString(KEY_APPS, ""), pkg)) }
    }

    /**
     * Everything per-app grayscale needs to bring colour back: the grant, usage
     * access to see app switches, and Parem as home so pressing Home resets it.
     * Nothing sets [KEY_APP_FG] while this is false, so there is nothing to undo.
     */
    fun appModeReady(context: Context) =
        isGranted(context) && context.appUsagePermissionGranted() && isParemDefault(context)

    fun setAppForeground(context: Context, on: Boolean) {
        val p = context.paremPrefs()
        // apply, not commit: this runs on the launch tap. reconcile reads the
        // in-memory value, a value lost in a crash is reset by the next home
        // resume, and APPLIED, which guards the screen write, is still committed first
        if (p.getBoolean(KEY_APP_FG, false) != on) p.edit { putBoolean(KEY_APP_FG, on) }
        reconcile(context)
    }

    /**
     * Follows app switches that skip Parem (recents, notifications) from
     * [sinceMs], the launcher's last pause: the next app resumes before Parem
     * stops, so starting later would miss it. Runs in the home process, which
     * Android keeps out of the cached (freezable) range while Parem is home.
     */
    fun startAppWatch(context: Context, sinceMs: Long) = synchronized(watchLock) {
        watch?.stop()
        val next = AppWatch(context.applicationContext, sinceMs)
        // Before start: the first tick runs on the watch thread and checks it is current
        watch = next
        next.start()
    }

    fun stopAppWatch() = synchronized(watchLock) {
        watch?.stop()
        watch = null
    }

    private class AppWatch(private val app: Context, private var since: Long) : BroadcastReceiver(), Runnable {
        private val usage = app.getSystemService(UsageStatsManager::class.java)
        private val power = app.getSystemService(PowerManager::class.java)
        private val launchable = HashMap<String, Boolean>()
        private val event = UsageEvents.Event()

        fun start() {
            val filter = IntentFilter(Intent.ACTION_SCREEN_ON).apply { addAction(Intent.ACTION_SCREEN_OFF) }
            // Delivered on the watch thread, like the ticks
            ContextCompat.registerReceiver(app, this, filter, null, handler, ContextCompat.RECEIVER_NOT_EXPORTED)
            handler.post(this)
        }

        fun stop() {
            handler.removeCallbacks(this)
            app.unregisterReceiver(this)
        }

        override fun onReceive(context: Context, intent: Intent) {
            handler.removeCallbacks(this)
            // Read the current state in run(): screen broadcasts may be delivered late.
            run()
        }

        override fun run() {
            if (watch !== this) return
            val delay = GrayscalePolicy.watchTickMs(power.isInteractive) ?: return
            if (!app.appUsagePermissionGranted()) {
                // Lost access: fall back to colour, never stay grey blind
                synchronized(watchLock) {
                    if (watch !== this) return
                    stopAppWatch()
                    setAppForeground(app, false)
                }
                return
            }
            val events = usage.queryEvents(since, System.currentTimeMillis())
            var front: String? = null
            while (events != null && events.hasNextEvent()) {
                events.getNextEvent(event)
                since = event.timeStamp
                val pkg = event.packageName
                // Parem's own resume would read as an unmarked app, and apps
                // without a launcher entry (permission dialogs, recents,
                // SystemUI) would flash colour mid-app
                if (event.eventType == UsageEvents.Event.ACTIVITY_RESUMED && pkg != app.packageName &&
                    launchable.getOrPut(pkg) { app.packageManager.getLaunchIntentForPackage(pkg) != null }
                ) front = pkg
            }
            val marked = front?.let { isAppMarked(app, it) }
            synchronized(watchLock) {
                if (watch !== this) return
                if (marked != null && marked != app.paremPrefs().getBoolean(KEY_APP_FG, false)) setAppForeground(app, marked)
                handler.postDelayed(this, delay)
            }
        }
    }

    // ---- Focus end while the user is in another app ----

    private fun focusEndMs(context: Context): Long? = when (val label = FocusModeManager.getActiveLabel(context)) {
        is FocusModeManager.ActiveLabel.Timed -> context.paremPrefs().getLong(KEY_FOCUS_END_TIME, -1L).takeIf { it > 0 }
        is FocusModeManager.ActiveLabel.ScheduledUntil -> label.epochMs
        else -> null
    }

    // Target of the last enqueued job, so the 2-3 reconciles of a resume do not replace an
    // identical job. Cleared when that job is cancelled or starts, so a skip always means it
    // is still pending. In memory only: after process death the next reconcile enqueues again.
    private var scheduledFocusEnd: Long? = null

    /**
     * When the job fires, on the elapsed clock rather than as the end itself: the job holds a
     * relative delay, so a changed wall clock must move the target just as a changed end does.
     */
    internal fun focusEndTarget(endMs: Long, nowMs: Long, elapsedMs: Long) =
        elapsedMs + (endMs - nowMs).coerceAtLeast(0) + 1_000

    /** The slack only absorbs the gap between reading the two clocks. */
    internal fun sameFocusEndTarget(scheduled: Long?, target: Long) =
        scheduled != null && abs(scheduled - target) < FOCUS_END_SLACK_MS

    /** Replaces any pending job, so re-enabling focus never leaves two. */
    @Synchronized
    private fun scheduleFocusEnd(context: Context) {
        val end = focusEndMs(context) ?: return
        val elapsed = SystemClock.elapsedRealtime()
        val target = focusEndTarget(end, System.currentTimeMillis(), elapsed)
        if (sameFocusEndTarget(scheduledFocusEnd, target)) return
        WorkManager.getInstance(context).enqueueUniqueWork(
            FOCUS_END_WORK,
            ExistingWorkPolicy.REPLACE,
            OneTimeWorkRequestBuilder<FocusEndWorker>().setInitialDelay(target - elapsed, TimeUnit.MILLISECONDS).build()
        )
        scheduledFocusEnd = target
    }

    @Synchronized
    fun cancelFocusEnd(context: Context) {
        scheduledFocusEnd = null
        WorkManager.getInstance(context).cancelUniqueWork(FOCUS_END_WORK)
    }

    @Synchronized
    private fun focusEndStarted() {
        scheduledFocusEnd = null
    }

    /** Only reconciles; FocusModeManager.isActive is already false past the end time. */
    class FocusEndWorker(context: Context, params: WorkerParameters) : Worker(context, params) {
        override fun doWork(): Result {
            // Before reconcile, which enqueues the next job if focus still runs
            focusEndStarted()
            reconcile(applicationContext)
            return Result.success()
        }
    }
}
