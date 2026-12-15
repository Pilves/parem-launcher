package com.parem.launcher.helper

/**
 * Pure classification of how old a cached weather reading is, so a fetch
 * failure doesn't silently keep showing an arbitrarily stale temperature.
 *
 * Thresholds:
 * - younger than 3h: FRESH (shown normally)
 * - 3h-24h: STALE (shown dimmed)
 * - older than 24h: EXPIRED (hidden entirely)
 */
object WeatherStaleness {

    // Ordinals match wellbeing.rs weather_level.
    enum class Level { FRESH, STALE, EXPIRED }

    /**
     * @param ageMs age of the cached reading in milliseconds, or null if the
     * age is unknown (e.g. a cache written before this timestamp existed).
     * Unknown age is treated conservatively as STALE, not FRESH.
     */
    fun classify(ageMs: Long?): Level =
        if (ageMs == null) Level.STALE else Level.entries[NativeCore.weatherLevel(ageMs)]
}
