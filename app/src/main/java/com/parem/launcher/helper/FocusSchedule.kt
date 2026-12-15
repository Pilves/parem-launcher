package com.parem.launcher.helper

import java.util.Calendar

/**
 * Weekly focus windows ("Mon–Fri 09:00–17:00", "every day 22:00–07:00"),
 * evaluated from the wall clock at check time. Nothing is scheduled: whether
 * focus is on comes from the clock at the moment of the check, so screen-off,
 * Doze and reboot cannot make it late.
 *
 * Days are 0 = Monday … 6 = Sunday; minutes are minutes of the local day.
 * A window whose end is <= its start crosses midnight and belongs to the day it
 * starts on; start == end is a full 24 h window.
 */
object FocusSchedule {

    data class Window(val days: Int, val startMin: Int, val endMin: Int) {
        /** Length in minutes: always 1..1440. */
        val length: Int get() = if (endMin > startMin) endMin - startMin else endMin - startMin + DAY
    }

    /** [activeUntil] result when the merged run reaches the 7-day horizon. */
    const val NO_END = -1

    const val ALL_DAYS = 0b1111111
    private const val DAY = 1440

    /** Format: "days,start,end;days,start,end". Malformed or out-of-range entries are dropped. */
    fun parse(s: String?): List<Window> {
        if (s.isNullOrEmpty()) return emptyList()
        val values = NativeCore.windows(s.asciiDigits())
        return List(values.size / 3) { i -> Window(values[i * 3], values[i * 3 + 1], values[i * 3 + 2]) }
    }

    fun serialize(windows: List<Window>): String =
        windows.joinToString(";") { "${it.days},${it.startMin},${it.endMin}" }

    fun isActive(windows: List<Window>, dayOfWeek: Int, minuteOfDay: Int): Boolean =
        activeUntil(windows, dayOfWeek, minuteOfDay) != null

    /** Evaluate stored windows directly, without rebuilding a list and sending it back across JNI. */
    internal fun storedEnd(text: String?, day: Int, minute: Int, pause: Boolean): Int? {
        if (text.isNullOrEmpty()) return null
        return NativeCore.focusRun(text.asciiDigits(), day, minute, pause).takeUnless { it == Int.MIN_VALUE }
    }

    /** End of the merged run in wall-clock minutes since midnight, or [NO_END] at the 7-day horizon. */
    fun activeUntil(windows: List<Window>, dayOfWeek: Int, minuteOfDay: Int): Int? =
        ends(windows, dayOfWeek, minuteOfDay)?.get(0)

    /** Latest end among the individual windows that contain now. */
    fun currentWindowEnd(windows: List<Window>, dayOfWeek: Int, minuteOfDay: Int): Int? =
        ends(windows, dayOfWeek, minuteOfDay)?.get(1)

    private fun ends(windows: List<Window>, day: Int, minute: Int): IntArray? {
        if (windows.isEmpty()) return null
        val records = IntArray(windows.size * 3)
        windows.forEachIndexed { index, window ->
            records[index * 3] = window.days
            records[index * 3 + 1] = window.startMin
            records[index * 3 + 2] = window.endMin
        }
        return NativeCore.focus(records, day, minute).takeUnless { it[0] == Int.MIN_VALUE }
    }

    /** Calendar → (0 = Monday … 6 = Sunday, wall-clock minute of day). */
    fun dayAndMinute(cal: Calendar): Pair<Int, Int> =
        (cal.get(Calendar.DAY_OF_WEEK) + 5) % 7 to
            cal.get(Calendar.HOUR_OF_DAY) * 60 + cal.get(Calendar.MINUTE)

    /**
     * Epoch ms of the wall-clock time [minutesFromToday] after the start of
     * [now]'s day, set by fields so the result is a wall-clock time across DST.
     */
    fun toEpochMs(now: Calendar, minutesFromToday: Int): Long {
        val c = now.clone() as Calendar
        c.set(Calendar.HOUR_OF_DAY, 0)
        c.set(Calendar.MINUTE, 0)
        c.set(Calendar.SECOND, 0)
        c.set(Calendar.MILLISECOND, 0)
        c.add(Calendar.DAY_OF_MONTH, Math.floorDiv(minutesFromToday, DAY))
        val m = Math.floorMod(minutesFromToday, DAY)
        c.set(Calendar.HOUR_OF_DAY, m / 60)
        c.set(Calendar.MINUTE, m % 60)
        return c.timeInMillis
    }
}
