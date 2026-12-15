package com.parem.launcher.helper

/**
 * Row layout of the app drawer around Private Space. Android-free:
 * [T] stands in for AppModel so this is testable on the JVM.
 */
object DrawerRows {

    /** Only the launch drawer may expose the entry; hidden locked spaces stay undiscoverable. */
    fun showPrivateEntry(query: String, label: String, locked: Boolean, hiddenWhenLocked: Boolean): Boolean {
        val term = query.trim()
        // Require the first complete word: ordinary single-letter app searches
        // must not gain a container row or lose their automatic app launch.
        return NativeCore.privateEntry(
            locked, hiddenWhenLocked, query.isEmpty(), query.startsWith(" ") || query.startsWith("!"),
            term.length, label.substringBefore(' ').length, label.startsWith(term, ignoreCase = true),
        )
    }

    /**
     * Private apps reach the launch drawer only. Every picker shares the same
     * retained app list, and LiveData replays it to a new observer, so this
     * consumer-side gate is what keeps a private app off home slots, swipe,
     * gestures and folders (trap #3).
     */
    fun <T> gate(apps: List<T>, isLaunchDrawer: Boolean, isPrivate: (T) -> Boolean): List<T> =
        if (isLaunchDrawer) apps else AppListRebuilder.visibleRows(apps, false, isPrivate)

    /**
     * Hidden apps reach only the Hidden apps list and the silent-app picker:
     * never the launch drawer nor a placement picker, so a hidden app is never
     * offered for a slot, folder or gesture.
     * Filtering here as well as at load covers a list replayed before the
     * reload that follows a hide lands. Private apps ignore the hidden set, as
     * in AppListRebuilder.
     */
    fun <T> withoutHidden(apps: List<T>, hiddenApps: Set<String>, isPrivate: (T) -> Boolean, hiddenKey: (T) -> String): List<T> =
        if (hiddenApps.isEmpty()) apps else AppListRebuilder.visibleRows(apps, true, isPrivate) { hiddenKey(it) in hiddenApps }

    /**
     * Order matched app rows before appending shortcuts. Use open counts only
     * when the entire usage snapshot is empty. Only weights cross JNI.
     */
    internal inline fun <T> byUsage(
        apps: List<T>,
        enabled: Boolean,
        usageStats: Map<String, Long>,
        openCounts: Map<String, Int>,
        packageName: (T) -> String,
    ): MutableList<T> {
        if (!enabled || apps.size < 2) return apps.toMutableList()
        val source: Map<String, Number> = if (usageStats.isNotEmpty()) usageStats else openCounts
        if (source.isEmpty()) return apps.toMutableList()

        val weights = LongArray(apps.size)
        var sorted = true
        apps.forEachIndexed { i, app ->
            weights[i] = source[packageName(app)]?.toLong() ?: 0L
            if (i > 0 && weights[i - 1] < weights[i]) sorted = false
        }
        if (sorted) return apps.toMutableList()

        val order = NativeCore.usageOrder(weights)
        return MutableList(apps.size) { apps[order[it]] }
    }

    /**
     * Regular rows, then [header] (if any), then private rows, then shortcut
     * rows (private parents included), then [padding] (if any). The
     * splits are stable partitions, so a usage sort applied before them is
     * kept within each section, and shortcuts stay under every app row.
     */
    fun <T> decorate(
        apps: List<T>,
        isPrivate: (T) -> Boolean,
        header: T?,
        padding: T?,
        headerFirst: Boolean = false,
        isShortcut: (T) -> Boolean = { false },
    ): List<T> {
        // Classify shortcuts first. Private classification only runs for app rows.
        val kinds = IntArray(apps.size)
        apps.forEachIndexed { i, app -> if (isShortcut(app)) kinds[i] = 2 }
        apps.forEachIndexed { i, app -> if (kinds[i] == 0 && isPrivate(app)) kinds[i] = 1 }
        if (header == null && padding == null && kinds.all { it == 0 }) return apps.toList()
        val order = NativeCore.drawerOrder(kinds, header != null, padding != null, headerFirst)
        return buildList(order.size) {
            for (i in order) {
                when (i) {
                    -1 -> add(requireNotNull(header))
                    -2 -> add(requireNotNull(padding))
                    else -> add(apps[i])
                }
            }
        }
    }
}

/** A result list is usable only after the adapter commits it for this query. */
class DrawerFilterState {
    private var generation = 0L
    private var committedQuery: String? = null
    @Synchronized fun generation(): Long = generation
    @Synchronized fun invalidate(): Long { committedQuery = null; return ++generation }
    @Synchronized fun isCurrent(token: Long): Boolean = generation == token
    @Synchronized fun commit(query: String, token: Long): Boolean {
        if (token != generation) return false
        committedQuery = query
        return true
    }
    @Synchronized fun isReady(query: String): Boolean = committedQuery == query
}
