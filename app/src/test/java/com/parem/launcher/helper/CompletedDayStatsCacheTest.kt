package com.parem.launcher.helper

import org.junit.Assert.assertEquals
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Test
import java.time.LocalDate
import java.time.ZoneId
import java.util.concurrent.CountDownLatch
import java.util.concurrent.Executors
import java.util.concurrent.TimeUnit

class CompletedDayStatsCacheTest {
    private val cache = CompletedDayStatsCache()
    private val scanned = mutableListOf<Long>()
    private val zone = ZoneId.of("Europe/Tallinn")

    private fun midnight(day: LocalDate) = day.atStartOfDay(zone).toInstant().toEpochMilli()

    private fun read(dayStart: Long, todayStart: Long) = cache.get(dayStart, todayStart) {
        scanned.add(dayStart)
        mapOf("maps" to dayStart, "mail" to 0L)
    }

    private fun report(today: LocalDate): List<Map<String, Long>> {
        val todayStart = midnight(today)
        return (13L downTo 1L).map { offset -> read(midnight(today.minusDays(offset)), todayStart) }
    }

    @Test fun rollingReportsScanOnlyTheNewlyRequestedDayInEitherDirection() {
        // The report spans Tallinn's spring clock change, including a 23-hour day.
        val today = LocalDate.of(2026, 4, 1)
        val first = report(today)
        val firstDay = midnight(today.minusDays(13))
        assertEquals((13L downTo 1L).map { midnight(today.minusDays(it)) }, scanned)
        assertEquals(listOf("maps" to firstDay, "mail" to 0L), first.first().toList())
        scanned.clear()
        assertEquals(first, report(today))
        assertTrue(scanned.isEmpty())

        val next = report(today.plusDays(1))
        assertEquals(listOf(midnight(today)), scanned)
        assertSame(first[1], next[0])

        scanned.clear()
        val previous = report(today)
        assertEquals(listOf(firstDay), scanned)
        assertEquals(first, previous)
        assertSame(next[0], previous[1])
        report(today)
        assertEquals(listOf(firstDay), scanned)
    }

    @Test fun afterAYearOnlyTheLastThirteenCompletedDaysAreStillCached() {
        val first = LocalDate.of(2026, 1, 1)
        repeat(365) { report(first.plusDays(it.toLong())) }
        assertEquals(13 + 364, scanned.size)

        val today = first.plusDays(364)
        val todayStart = midnight(today)
        scanned.clear()
        // Probe recent days first, before older misses can change the cache.
        for (age in 1L..377L) read(midnight(today.minusDays(age)), todayStart)
        assertEquals((14L..377L).map { midnight(today.minusDays(it)) }, scanned)
    }

    @Test fun overlappingReadsCanFinishWhileAnotherScanIsBlocked() {
        val started = CountDownLatch(1)
        val release = CountDownLatch(1)
        val executor = Executors.newSingleThreadExecutor()
        try {
            val slow = executor.submit<Map<String, Long>> {
                cache.get(10L, 20L) {
                    started.countDown()
                    check(release.await(5, TimeUnit.SECONDS))
                    mapOf("late" to 1L)
                }
            }
            assertTrue(started.await(5, TimeUnit.SECONDS))
            val first = cache.get(10L, 20L) { emptyMap() }
            release.countDown()
            assertSame(first, slow.get(5, TimeUnit.SECONDS))
            assertSame(first, cache.get(10L, 20L) { error("empty days are cached too") })
        } finally {
            release.countDown()
            executor.shutdownNow()
        }
    }
}
