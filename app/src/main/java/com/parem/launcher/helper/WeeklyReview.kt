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
     * The days of [lastWeek] (ordered oldest to newest) that are on record: the
     * unbroken run of non-empty days ending at the newest. A day with no usage
     * at all reads as "not on record" — the event log can't tell a phone left
     * off all day from a pruned day, and treating both the same never inflates
     * the comparison with an invented zero.
     */
    fun recordedDays(lastWeek: List<Map<String, Long>>): List<Map<String, Long>> =
        lastWeek.takeLastWhile { day -> day.values.any { it > 0L } }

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
        val recorded = recordedDays(lastWeek)
        if (recorded.size < MIN_HISTORY_DAYS) return null

        val thisTotals = perAppTotals(thisWeek)
        val lastTotals = perAppTotals(recorded)
        // A shared package order gives equal deltas the same UTF-16 tie-break as String.compareTo.
        val names = (thisTotals.keys + lastTotals.keys).sorted()
        val result = NativeCore.weekly(
            LongArray(names.size) { thisTotals[names[it]] ?: 0L },
            LongArray(names.size) { lastTotals[names[it]] ?: 0L },
            recorded.size, todayFraction,
        ) ?: return null
        val risers = mutableListOf<AppChange>()
        val fallers = mutableListOf<AppChange>()
        for (i in 3 until result.size step 2) {
            val change = AppChange(names[result[i].toInt()], result[i + 1])
            (if (change.deltaMsPerDay > 0) risers else fallers).add(change)
        }
        return Result(result[0], result[1], recorded.size, result[2].toInt(), risers, fallers)
    }

    private fun perAppTotals(days: List<Map<String, Long>>): Map<String, Long> {
        val totals = mutableMapOf<String, Long>()
        for (day in days) {
            for ((pkg, ms) in day) totals[pkg] = (totals[pkg] ?: 0L) + ms
        }
        return totals
    }
}
