package com.parem.launcher.helper

import java.time.LocalDate
import java.time.LocalTime
import java.time.ZoneId

object SunriseSunsetCalculator {
    /** Use the offset at local noon on this date, including daylight saving time. */
    fun calculate(lat: Double, lng: Double, date: LocalDate): Pair<LocalTime, LocalTime> {
        val offset = date.atTime(12, 0).atZone(ZoneId.systemDefault()).offset.totalSeconds
        val (rise, set) = NativeCore.sunlight(lat, lng, date.dayOfYear, offset)
        return LocalTime.of(rise / 60, rise % 60) to LocalTime.of(set / 60, set % 60)
    }
}
