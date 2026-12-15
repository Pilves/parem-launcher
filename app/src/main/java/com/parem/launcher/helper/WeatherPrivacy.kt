package com.parem.launcher.helper

import java.math.BigDecimal

object WeatherPrivacy {

    /** Clamp latitude before rounding; longitude must retain its full range. */
    fun latitudeForRequest(latitude: Double): String = roundForRequest(latitude.coerceIn(-84.0, 84.0))

    /**
     * Nearest 0.05° (about 16 km² at 59°N and above 3 km² through 84°).
     * Use the runtime's decimal representation to keep HALF_UP ties exact.
     */
    fun roundForRequest(coordinate: Double): String =
        NativeCore.weatherCoordinate(BigDecimal.valueOf(coordinate).toPlainString())
}
