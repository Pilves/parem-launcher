package com.parem.launcher.helper

/**
 * Android-free logic for the mindful pause: a short, cancellable wait before an
 * app opens, with or without a time limit. Storage lives in [AppLimitManager];
 * the sheet in ui/BadHabitDialogs.
 */
object MindfulPause {

    const val DEFAULT_DELAY_SECONDS = 5

    /** The over-limit test, and the reason a pause-only app has no limit to compare against. */
    fun isOverLimit(limitMinutes: Int?, usageMinutes: Long): Boolean =
        limitMinutes != null && usageMinutes >= limitMinutes

    /** Whole seconds left on the countdown, rounded up so "1" shows until the wait is over. */
    fun secondsRemaining(elapsedMs: Long, delaySeconds: Int = DEFAULT_DELAY_SECONDS): Int =
        NativeCore.pauseTick(elapsedMs, delaySeconds, nextTick = false)

    /** Delay until [secondsRemaining] next changes, so the countdown redraws once a second (e-ink). */
    fun msUntilNextTick(elapsedMs: Long, delaySeconds: Int = DEFAULT_DELAY_SECONDS): Long =
        NativeCore.pauseTick(elapsedMs, delaySeconds, nextTick = true).toLong()

    fun parse(csv: String?): Set<String> {
        if (csv.isNullOrEmpty()) return emptySet()
        val ranges = NativeCore.packageRanges(csv.toCharArray())
        return buildSet {
            for (i in ranges.indices step 2) add(csv.substring(ranges[i], ranges[i + 1]))
        }
    }

    fun serialize(packages: Set<String>): String = packages.sorted().joinToString(",")
}
