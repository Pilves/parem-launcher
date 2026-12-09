package com.parem.launcher.helper

import org.junit.Assert.assertEquals
import org.junit.Test
import java.time.LocalDateTime
import java.time.ZoneId
import java.util.Calendar
import java.util.TimeZone

class CalendarDaysBetweenTest {
    // Clocks go forward on 2026-03-29 and back on 2026-10-25 here
    private val zone = ZoneId.of("Europe/Tallinn")

    private fun ms(year: Int, month: Int, day: Int, hour: Int, minute: Int = 0) =
        LocalDateTime.of(year, month, day, hour, minute).atZone(zone).toInstant().toEpochMilli()

    // The count isDaySince used before: local midnights divided by a fixed 24 hours
    private fun oldCount(fromMs: Long, toMs: Long): Int {
        fun midnight(at: Long) = Calendar.getInstance(TimeZone.getTimeZone(zone)).apply {
            timeInMillis = at
            set(Calendar.HOUR_OF_DAY, 0)
            set(Calendar.MINUTE, 0)
            set(Calendar.SECOND, 0)
            set(Calendar.MILLISECOND, 0)
        }.timeInMillis
        return ((midnight(toMs) - midnight(fromMs)) / 86_400_000L).toInt()
    }

    @Test fun spanOverSpringForwardCountsEveryDay() {
        val from = ms(2026, 3, 25, 12)
        val to = ms(2026, 4, 4, 12)
        assertEquals("the old count was a day short", 9, oldCount(from, to))
        assertEquals(10, calendarDaysBetween(from, to, zone))
    }

    @Test fun matchesTheOldCountWithoutASpringForward() {
        val spans = listOf(
            ms(2026, 1, 1, 9) to ms(2026, 1, 31, 18),
            ms(2026, 10, 20, 12) to ms(2026, 10, 30, 12), // clocks go back in between
            ms(2026, 6, 10, 23, 59) to ms(2026, 6, 11, 0, 1),
        )
        for ((from, to) in spans) assertEquals(oldCount(from, to), calendarDaysBetween(from, to, zone))
    }

    @Test fun sameDayIsZeroAndAnEarlierDayIsNegative() {
        assertEquals(0, calendarDaysBetween(ms(2026, 5, 5, 0, 30), ms(2026, 5, 5, 23, 30), zone))
        val now = ms(2026, 5, 5, 12)
        assertEquals(0, calendarDaysBetween(now, now, zone))
        assertEquals(-1, calendarDaysBetween(ms(2026, 5, 6, 8), ms(2026, 5, 5, 20), zone))
        assertEquals(1, calendarDaysBetween(ms(2026, 5, 4, 20), ms(2026, 5, 5, 8), zone))
    }
}
