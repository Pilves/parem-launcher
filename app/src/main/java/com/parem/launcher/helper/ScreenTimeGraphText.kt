package com.parem.launcher.helper

/** Android-free text and hit-test logic for the 7-day screen time graph. */
object ScreenTimeGraphText {

    /** Compact label drawn above a bar: "2.3h" or "35m". */
    fun barLabel(millis: Long): String {
        val hours = millis / 3_600_000.0
        return if (hours >= 1.0) {
            String.format("%.1fh", hours)
        } else {
            "${millis / 60_000}m"
        }
    }

    /**
     * Duration as whole hours and minutes for screen readers, which read
     * "2.3h" as a letter. Sub-minute usage rounds to zero minutes so a day
     * with no data still gets a spoken value.
     */
    fun spokenDuration(millis: Long): Pair<Long, Long> {
        val (hours, minutes) = NativeCore.spokenTime(millis, home = false)
        return hours to minutes
    }

    /**
     * Index of the day column under [x], or null outside the columns. Columns
     * split the width inside [sidePadding] evenly so bars can be thin while
     * the whole column stays tappable.
     */
    fun columnIndex(x: Float, width: Int, sidePadding: Float, count: Int): Int? =
        NativeCore.graphColumn(x, width, sidePadding, count).takeIf { it >= 0 }
}
