package com.parem.launcher.helper.usageStats

import android.app.usage.UsageEvents
import com.parem.launcher.helper.NativeCore

/**
 * Batch one query in log order. The guardian has to see the current Android
 * event before getNextEvent reuses it. Only a close for an as-yet unseen
 * package can need a lookback, even after shutdown or a duplicate close.
 */
internal class ForegroundSessions(
    private val start: Long,
    private val isTrueUnmatchedClose: (queryStart: Long) -> Boolean,
) {
    private class App(val id: Int) {
        // A class keeps its ID across closes, until the next startup. An empty
        // map means this package has not been opened since the last startup.
        val classes = HashMap<String?, Int>(4)
    }

    private var queryStart = start
    private val packages = HashMap<String, App>()
    private val names = ArrayList<String>()
    private var records = LongArray(512)
    private var size = 0

    private fun register(packageName: String): App {
        val app = App(names.size)
        packages[packageName] = app
        names.add(packageName)
        return app
    }

    // Only query-local IDs and timestamps cross JNI. Keep the event codes
    // and record layout in sync with usage.rs.
    fun add(type: Int, packageName: String, className: String?, timestamp: Long) {
        when (type) {
            UsageEvents.Event.ACTIVITY_RESUMED, 4 /* CONTINUE_PREVIOUS_DAY */ -> {
                val app = packages[packageName] ?: register(packageName)
                val id = app.classes.getOrPut(className) { app.classes.size }
                record(1L, app.id, id, timestamp)
            }
            UsageEvents.Event.ACTIVITY_PAUSED, UsageEvents.Event.ACTIVITY_STOPPED, 3 /* END_OF_DAY */ -> {
                val app = packages[packageName]
                if (app != null && app.classes.isNotEmpty()) {
                    record(2L, app.id, app.classes[className] ?: return, timestamp)
                } else if (isTrueUnmatchedClose(queryStart)) {
                    val id = (app ?: register(packageName)).id
                    record(3L, id, 0, timestamp)
                }
            }
            UsageEvents.Event.DEVICE_SHUTDOWN -> record(4L, 0, 0, timestamp)
            UsageEvents.Event.DEVICE_STARTUP -> {
                for (app in packages.values) app.classes.clear()
                queryStart = timestamp
                record(5L, 0, 0, timestamp)
            }
        }
    }

    private fun record(kind: Long, pkg: Int, component: Int, timestamp: Long) {
        if (size == records.size) records = records.copyOf(size * 2)
        // A LongArray holds fewer than 2^30 pairs, so each query-local ID
        // fits in 30 bits. The top four bits encode the event kind.
        records[size++] = (kind shl 60) or (pkg.toLong() shl 30) or component.toLong()
        records[size++] = timestamp
    }

    /** Graphs and launch gates need only totals. Avoid constructing an object for every span. */
    fun usageByPackage(): Map<String, Long> {
        val totals = NativeCore.totals(start, records, size)
        return buildMap(totals.size / 2) {
            for (i in totals.indices step 2) put(names[totals[i].toInt()], totals[i + 1])
        }
    }

    val stats: List<ComponentForegroundStat>
        get() {
            val spans = NativeCore.sessions(start, records, size)
            return List(spans.size / 3) { i ->
                ComponentForegroundStat(spans[i * 3], spans[i * 3 + 1], names[spans[i * 3 + 2].toInt()])
            }
        }
}
