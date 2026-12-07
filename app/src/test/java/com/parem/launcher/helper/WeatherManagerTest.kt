package com.parem.launcher.helper

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class WeatherManagerTest {

    private val hour = 60 * 60 * 1000L
    private val now = 1_800_000_000_000L

    @Test
    fun fetchIsDueOnlyAfterAnHour() {
        assertFalse(WeatherManager.isFetchDue(now, now))
        assertFalse(WeatherManager.isFetchDue(now, now - hour + 1))
        assertTrue(WeatherManager.isFetchDue(now, now - hour))
        assertTrue(WeatherManager.isFetchDue(now, 0L))
    }

    @Test
    fun fetchStampedInTheFutureIsDue() {
        // Fetched while the clock ran ahead, then the clock was corrected
        assertTrue(WeatherManager.isFetchDue(now, now + 1))
        assertTrue(WeatherManager.isFetchDue(now, now + 30 * 24 * hour))
    }

    @Test
    fun temperatureRoundsToTheNearestDegree() {
        assertEquals("3°", WeatherManager.formatTemperature(2.9))
        assertEquals("2°", WeatherManager.formatTemperature(2.4))
        assertEquals("-2°", WeatherManager.formatTemperature(-1.9))
        assertEquals("-1°", WeatherManager.formatTemperature(-1.2))
        assertEquals("0°", WeatherManager.formatTemperature(-0.4))
        assertEquals("0°", WeatherManager.formatTemperature(0.0))
    }
}
