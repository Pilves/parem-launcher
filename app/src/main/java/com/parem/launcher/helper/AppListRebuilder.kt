package com.parem.launcher.helper

import java.text.CollationKey

/**
 * Rebuilds the visible app list from cached raw system-query data.
 *
 * Prefs-driven state — rename labels and the hidden-apps set — is re-applied
 * on every call, so hide/unhide and rename stay correct without any cache
 * invalidation; only the raw LauncherApps query result is cached (in
 * AppListSource.kt), keyed by PackageChangeTracker's stamp.
 *
 * Android-free on purpose: [U] stands in for UserHandle so this is testable
 * on the JVM.
 */
object AppListRebuilder {
    // Inputs and output bits of home.rs app_rows. Profile and package identities stay here.
    private const val PRIVATE = 1
    private const val HIDDEN = 2
    private const val OWN = 4
    private const val PERSONAL = 8
    private const val RENAME = 2
    private const val NEW = 4
    private val noInstallTimes = longArrayOf()

    /** The hidden-apps set entry for one app in one profile: `package|userString`. */
    fun hiddenKey(packageName: String, userString: String): String = "$packageName|$userString"

    /**
     * Upgrades a hidden-apps set written before profiles were keyed: a bare
     * package name becomes [hiddenKey] for the personal profile, an entry
     * that already carries a profile is kept as is.
     */
    fun upgradeHiddenApps(hiddenApps: Set<String>, personalUserString: String): Set<String> =
        hiddenApps.mapTo(mutableSetOf()) { if (it.contains("|")) it else hiddenKey(it, personalUserString) }

    /** One launcher activity exactly as the system reported it at query time. */
    data class RawApp<U>(
        val label: String,
        val key: CollationKey?,
        val packageName: String,
        val activityClassName: String?,
        val firstInstallTime: Long,
        val user: U,
        val userString: String,
        val isPrivate: Boolean = false,
    )

    /** A raw app that passed filtering, plus its per-call computed fields. */
    data class Entry<U>(
        val shownLabel: String,
        val isNew: Boolean,
        val app: RawApp<U>,
    )

    /** Recheck a retained list at the consumer, without reapplying names or install ages. */
    internal fun <T> visibleRows(
        apps: List<T>,
        includePrivate: Boolean,
        isPrivate: (T) -> Boolean,
        isHidden: (T) -> Boolean = { false },
    ): List<T> {
        if (apps.isEmpty()) return apps
        val flags = IntArray(apps.size)
        apps.forEachIndexed { i, app ->
            flags[i] = when {
                isPrivate(app) -> PRIVATE
                isHidden(app) -> HIDDEN
                else -> 0
            }
        }
        if (flags.all { it == 0 }) return apps.toList()
        val rows = NativeCore.appRows(flags, noInstallTimes, true, false, includePrivate, false, 0, 0)
        return apps.filterIndexed { index, _ -> rows[index] != 0 }
    }

    fun <U> rebuild(
        rawApps: List<RawApp<U>>,
        ownPackageName: String,
        personalUser: U,
        hiddenApps: Set<String>,
        includeRegularApps: Boolean,
        includeHiddenApps: Boolean,
        includePrivate: Boolean,
        privateLocked: Boolean,
        renameLabel: (String) -> String,
        now: Long,
        newAppWindowMillis: Long,
    ): List<Entry<U>> {
        if (rawApps.isEmpty()) return emptyList()
        val flags = IntArray(rawApps.size)
        val installed = LongArray(rawApps.size)
        rawApps.forEachIndexed { i, app ->
            installed[i] = app.firstInstallTime
            flags[i] = when {
                app.packageName == ownPackageName -> OWN
                app.isPrivate -> PRIVATE
                else -> {
                    val hidden = hiddenApps.isNotEmpty() && hiddenKey(app.packageName, app.userString) in hiddenApps
                    (if (hidden) HIDDEN else 0) or (if (app.user == personalUser) PERSONAL else 0)
                }
            }
        }
        val rows = NativeCore.appRows(
            flags, installed, includeRegularApps, includeHiddenApps, includePrivate, privateLocked, now, newAppWindowMillis,
        )
        val result = mutableListOf<Entry<U>>()
        rawApps.forEachIndexed { i, app ->
            val row = rows[i]
            if (row == 0) return@forEachIndexed
            result.add(
                Entry(
                    shownLabel = if (row and RENAME != 0) renameLabel(app.packageName).ifBlank { app.label } else app.label,
                    isNew = row and NEW != 0,
                    app = app,
                )
            )
        }
        // Sorted by the original label's collation key, same as the live path
        // always did — a renamed app keeps its original position. Private
        // apps form their own section after every regular one.
        result.sortWith(compareBy({ it.app.isPrivate }, { it.app.key }))
        return result
    }
}

/** Tracks whether profile enumeration is safe to cache and use for hidden-app search. */
class AppListProfileQuery {
    var complete = true
        private set

    fun shouldQuery(isPrivate: Boolean?, isQuiet: Boolean): Boolean {
        val decision = NativeCore.profileQuery(isPrivate != null, isPrivate == true, isQuiet)
        if (decision < 0) complete = false
        return decision > 0
    }
}
