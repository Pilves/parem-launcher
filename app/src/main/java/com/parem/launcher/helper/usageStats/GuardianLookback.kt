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
        // [package ID << 2 | kind, timestamp] in lookback.rs. A compact row is closed
        // (0), always open (1), or open only at the given timestamp (3).
        const val WIDTH = 2
        const val KIND_MASK = 0b11L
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
        val id = packages.getOrPut(packageName) { packages.size }
        records[size++] = (id.toLong() shl 2) or kind
        records[size++] = timestamp
        pending = true
    }

    private fun compact() {
        if (!pending) return
        size = NativeCore.compactHistory(records, size)
        check(size == packages.size * WIDTH)
        // Reserve at least half the batch for new events, even with many packages.
        if (size > records.size / 2) records = records.copyOf(records.size * 2)
        pending = false
    }

    /** Whether [packageName] was left open, not counting closes stamped [timestamp]. */
    fun wasOpen(packageName: String?, timestamp: Long): Boolean {
        val id = packages[packageName] ?: return false
        compact()
        val offset = id * WIDTH
        return when (records[offset] and KIND_MASK) {
            OPEN -> true
            ONLY_AT -> records[offset + 1] == timestamp
            else -> false
        }
    }
}
