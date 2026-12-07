package com.parem.launcher.helper

import java.util.TreeMap

/** Per-app usage for the completed days in the screen-time report. */
internal class CompletedDayStatsCache {
    companion object {
        const val COMPLETED_DAYS = WeeklyReview.DAYS * 2 - 1
    }

    private val days = TreeMap<Long, Map<String, Long>>()

    fun get(dayStart: Long, todayStart: Long, scan: () -> Map<String, Long>): Map<String, Long> {
        synchronized(days) { days[dayStart] }?.let { return it }

        // A slow usage query for one day must not block other report reads.
        val scanned = scan()
        return synchronized(days) {
            val result = days.getOrPut(dayStart) { scanned }
            if (days.size > COMPLETED_DAYS) {
                // After a clock rollback the newest day may now be today or later.
                // Evict that day first so the rest of the report can reuse its maps.
                if (days.lastKey() >= todayStart) days.pollLastEntry() else days.pollFirstEntry()
            }
            result
        }
    }
}
