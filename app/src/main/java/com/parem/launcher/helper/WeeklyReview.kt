package com.parem.launcher.helper

/**
 * Android-free comparison behind the screen-time sheet's weekly review: this
 * week (the 7 days the graph shows) against the 7 days before it.
 *
 * Everything is compared as a daily average. Android prunes its usage event
 * log after roughly ten days, so last week is often only partly on record;
 * averaging over the days that are on record keeps the comparison honest
 * instead of reporting a fake drop. This week's newest day is today, still in
 * progress, so it counts as the fraction of the day that has elapsed
 * ([todayFraction]); otherwise the same usage every day would read as a
 * drop of up to 1/7 just after midnight.
 */
object WeeklyReview {

    const val DAYS = 7

    /** Fewer recorded days than this and last week isn't worth comparing against. */
    const val MIN_HISTORY_DAYS = 3

    data class AppChange(val pkg: String, val deltaMsPerDay: Long)

    data class Result(
        val thisWeekAvgMs: Long,
        val lastWeekAvgMs: Long,
        /** Days of last week actually on record, 1..7. */
        val lastWeekDays: Int,
        /** Rounded percent change of the daily average. */
        val percentChange: Int,
        /** Apps used more per day this week, biggest rise first. */
        val risers: List<AppChange>,
        /** Apps used less per day this week, biggest drop first. */
        val fallers: List<AppChange>,
    )

    /**
     * Compares [thisWeek] against [lastWeek], both lists of per-day
     * package -> foreground-ms maps ordered oldest to newest. [todayFraction]
     * is how much of today (the last day of [thisWeek]) has elapsed, 0..1;
     * this week's averages divide by 6 + that fraction. Returns null when
     * fewer than [MIN_HISTORY_DAYS] days of last week are on record (or they
     * average to zero, which leaves no base for a percentage).
     */
    fun compare(
        thisWeek: List<Map<String, Long>>,
        lastWeek: List<Map<String, Long>>,
        todayFraction: Double = 1.0,
    ): Result? {
        if (lastWeek.size < MIN_HISTORY_DAYS) return null
        // Avoid packing a report when an empty day already rules out a comparison.
        for (i in 1..MIN_HISTORY_DAYS) if (lastWeek[lastWeek.size - i].isEmpty()) return null
        val ids = linkedMapOf<String, Long>()
        val current = pack(thisWeek, ids)
        val previous = pack(lastWeek, ids)
        val result = NativeCore.weeklyDays(current, previous, ids.size, todayFraction) ?: return null
        // Rust orders by delta. Only ties need Kotlin's UTF-16 name comparison.
        val names = ids.keys.toList()
        val risers = mutableListOf<AppChange>()
        val fallers = mutableListOf<AppChange>()
        var i = 4
        while (i < result.size) {
            val delta = result[i + 1]
            val changes = if (delta > 0) risers else fallers
            val start = changes.size
            do {
                changes.add(AppChange(names[result[i].toInt()], delta))
                i += 2
            } while (i < result.size && result[i + 1] == delta)
            if (changes.size - start > 1) changes.subList(start, changes.size).sortBy { it.pkg }
        }
        return Result(result[0], result[1], result[3].toInt(), result[2].toInt(), risers, fallers)
    }

    /** Preserve gaps. Only the unbroken positive-usage run ending at the newest day counts. */
    private fun pack(days: List<Map<String, Long>>, ids: MutableMap<String, Long>): LongArray {
        val records = LongArray(days.size + 2 * days.sumOf { it.size })
        var index = 0
        for (day in days) {
            records[index++] = day.size.toLong()
            for ((pkg, ms) in day) {
                records[index++] = ids.getOrPut(pkg) { ids.size.toLong() }
                records[index++] = ms
            }
        }
        return records
    }
}
