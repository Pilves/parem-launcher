package com.parem.launcher.helper

import android.content.Context
import android.content.pm.LauncherApps
import android.content.pm.ShortcutInfo
import android.os.UserHandle
import java.util.concurrent.atomic.AtomicLong

/**
 * One process-wide [LauncherApps.Callback] that turns every package change
 * (install, uninstall, update, profile availability, suspension) into a bump
 * of a monotonic stamp (PAREM-117).
 *
 * Caches of package-derived data record the stamp at fill time and are only
 * trusted while it still equals [stamp] — see the raw app-list snapshot in
 * AppListSource.kt. Nothing rebuilds eagerly; a stale cache is simply skipped
 * on the next read.
 *
 * Registered from the activity-scoped MainViewModel (init/onCleared) with the
 * app context, so the stamp only moves while that ViewModel exists. A cache read
 * where the activity may be gone (a listener, worker or service) also needs a
 * time limit, as QuietNotificationListener's has.
 */
object PackageChangeTracker {

    private val stamp = AtomicLong(0L)
    // Shortcut changes alone don't touch icons, so they get their own stamp
    // rather than invalidate() (chat apps update dynamic shortcuts often).
    private val shortcutStamp = AtomicLong(0L)
    private var callback: LauncherApps.Callback? = null
    private var registeredWith: LauncherApps? = null

    fun stamp(): Long = stamp.get()

    fun shortcutStamp(): Long = shortcutStamp.get()

    fun register(context: Context) {
        synchronized(this) {
            if (callback != null) return
            // Changes during an unregistered window (activity gone, process
            // kept warm) were missed — invalidate anything cached before it.
            stamp.incrementAndGet()
            val launcherApps = context.applicationContext
                .getSystemService(Context.LAUNCHER_APPS_SERVICE) as LauncherApps
            val cb = object : LauncherApps.Callback() {
                override fun onPackageRemoved(packageName: String?, user: UserHandle?) = invalidate(packageName?.let { listOf(it) })
                override fun onPackageAdded(packageName: String?, user: UserHandle?) = invalidate(packageName?.let { listOf(it) })
                override fun onPackageChanged(packageName: String?, user: UserHandle?) = invalidate(packageName?.let { listOf(it) })
                override fun onPackagesAvailable(packageNames: Array<out String>?, user: UserHandle?, replacing: Boolean) = invalidate(packageNames?.asList())
                override fun onPackagesUnavailable(packageNames: Array<out String>?, user: UserHandle?, replacing: Boolean) = invalidate(packageNames?.asList())
                override fun onPackagesSuspended(packageNames: Array<out String>?, user: UserHandle?) = invalidate(packageNames?.asList())
                override fun onPackagesUnsuspended(packageNames: Array<out String>?, user: UserHandle?) = invalidate(packageNames?.asList())
                override fun onShortcutsChanged(packageName: String, shortcuts: MutableList<ShortcutInfo>, user: UserHandle) {
                    shortcutStamp.incrementAndGet()
                }
            }
            launcherApps.registerCallback(cb)
            callback = cb
            registeredWith = launcherApps
        }
    }

    fun unregister() {
        synchronized(this) {
            callback?.let { registeredWith?.unregisterCallback(it) }
            callback = null
            registeredWith = null
        }
    }

    /** [changedPackages] null means the caller can't tell, so every icon is dropped. */
    fun invalidate(changedPackages: Collection<String>? = null) {
        stamp.incrementAndGet()
        // An updated app may ship a new icon, so its system icon goes; the
        // icon pack's parse goes only when the pack itself changed, since
        // re-parsing a large appfilter on the main thread after every
        // overnight update is what this scoping avoids.
        IconPackManager.onPackagesChanged(changedPackages)
        if (changedPackages == null) AppIconCache.clear() else AppIconCache.remove(changedPackages)
    }
}
