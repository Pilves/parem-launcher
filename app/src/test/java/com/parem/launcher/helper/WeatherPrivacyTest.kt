package com.parem.launcher.helper

import org.junit.Assert.assertEquals
import org.junit.Test
import java.util.Locale

class WeatherPrivacyTest {

    @Test
    fun roundForRequest_snapsToTheNearestStep() {
        assertEquals("59.45", WeatherPrivacy.roundForRequest(59.43696))
        assertEquals("24.75", WeatherPrivacy.roundForRequest(24.75353))
        assertEquals("58.40", WeatherPrivacy.roundForRequest(58.38062))
    }

    @Test
    fun roundForRequest_movesTwoPlacesInOneCellToTheSameValue() {
        assertEquals(WeatherPrivacy.roundForRequest(59.431), WeatherPrivacy.roundForRequest(59.469))
    }

    @Test
    fun roundForRequest_handlesNegativesAndWholeNumbers() {
        assertEquals("-33.85", WeatherPrivacy.roundForRequest(-33.86785))
        assertEquals("10.00", WeatherPrivacy.roundForRequest(10.0))
    }

    @Test
    fun roundForRequest_halfStepsRoundAwayFromZeroIncludingCarries() {
        assertEquals("12.00", WeatherPrivacy.roundForRequest(Math.nextDown(12.025)))
        assertEquals("12.05", WeatherPrivacy.roundForRequest(12.025))
        assertEquals("-12.05", WeatherPrivacy.roundForRequest(-12.025))
        assertEquals("100.00", WeatherPrivacy.roundForRequest(99.975))
        assertEquals("-180.00", WeatherPrivacy.roundForRequest(-179.975))
        assertEquals("0.00", WeatherPrivacy.roundForRequest(-0.0))
    }

    @Test
    fun roundForRequest_tinyValuesStayPlainDecimals() {
        assertEquals("0.00", WeatherPrivacy.roundForRequest(0.00001))
        assertEquals("0.00", WeatherPrivacy.roundForRequest(-0.00001))
    }

    @Test
    fun latitudeForRequest_clampsBeforeRoundingWithoutClampingLongitude() {
        assertEquals("84.00", WeatherPrivacy.latitudeForRequest(90.0))
        assertEquals("-84.00", WeatherPrivacy.latitudeForRequest(-90.0))
        assertEquals("83.95", WeatherPrivacy.latitudeForRequest(83.96))
        assertEquals("179.95", WeatherPrivacy.roundForRequest(179.96))
    }

    @Test
    fun roundForRequest_ignoresCommaDecimalLocales() {
        val original = Locale.getDefault()
        try {
            Locale.setDefault(Locale.GERMANY)
            assertEquals("59.45", WeatherPrivacy.roundForRequest(59.43696))
        } finally {
            Locale.setDefault(original)
        }
    }
}
