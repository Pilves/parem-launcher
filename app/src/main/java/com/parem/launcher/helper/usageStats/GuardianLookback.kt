package com.parem.launcher.helper.usageStats

import android.app.usage.UsageEvents
import com.parem.launcher.helper.NativeCore
import com.parem.launcher.helper.UsageEventFilter

/**
 * Batch the guardian's 24 h lookback in log order. Rust folds each batch into
 * one row per package, so repeated queries take a single indexed read.
 */
internal class GuardianLookback {
    private companion object {
        // [kind, package ID, timestamp] in lookback.rs. A compact row is closed
        // (0), always open (1), or open only at the given timestamp (3).
        const val WIDTH = 3
        const val OPEN = 1L
        const val CLOSE = 2L
        const val ONLY_AT = 3L
    }

    private val packages = HashMap<String?, Int>()
    private var records = LongArray(WIDTH * 512)
    private var size = 0
    private var pending = false

    fun add(type: Int, packageName: String?, className: String?, timestamp: Long) {
        if (UsageEventFilter.isDream(className)) return
        val kind = when (type) {
            UsageEvents.Event.DEVICE_STARTUP -> {
                // Only events since the most recent non-dream startup count.
                packages.clear()
                size = 0
                pending = false
                return
            }
            UsageEvents.Event.ACTIVITY_RESUMED, 4 /* CONTINUE_PREVIOUS_DAY */ -> OPEN
            UsageEvents.Event.ACTIVITY_PAUSED, UsageEvents.Event.ACTIVITY_STOPPED, 3 /* END_OF_DAY */ -> CLOSE
            else -> return
        }
        if (size == records.size) compact()
        records[size++] = kind
        records[size++] = packages.getOrPut(packageName) { packages.size }.toLong()
        records[size++] = timestamp
        pending = true
    }

    private fun compact() {
        if (!pending) return
        val states = NativeCore.lookup(records, size)
        check(states.size == packages.size * WIDTH)
        // Reserve at least half the batch for new events, even with many packages.
        if (states.size > records.size / 2) records = LongArray(records.size * 2)
        states.copyInto(records)
        size = states.size
        pending = false
    }

    /** Whether [packageName] was left open, not counting closes stamped [timestamp]. */
    fun wasOpen(packageName: String?, timestamp: Long): Boolean {
        val id = packages[packageName] ?: return false
        compact()
        val offset = id * WIDTH
        return when (records[offset]) {
            OPEN -> true
            ONLY_AT -> records[offset + 2] == timestamp
            else -> false
        }
    }
}
