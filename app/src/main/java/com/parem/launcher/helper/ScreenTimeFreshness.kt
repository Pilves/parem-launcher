package com.parem.launcher.helper

/** Wall-clock cache checks: a timestamp in the future is stale after a clock rollback. */
object ScreenTimeFreshness {
    fun homeRefreshDue(nowMs: Long, lastUpdatedMs: Long): Boolean =
        NativeCore.staleReading(nowMs, lastUpdatedMs, usage = false, sameDay = true)

    fun usageCacheStale(nowMs: Long, cachedAtMs: Long, today: Long, cachedDay: Long): Boolean =
        NativeCore.staleReading(nowMs, cachedAtMs, usage = true, sameDay = today == cachedDay)

    /** The day, zone, packages and clocks a kept screen-time guardian was made under, and its last scan. */
    data class GuardianStamp(
        val dayStart: Long,
        val zoneId: String,
        val packageStamp: Long,
        val createdWallMs: Long,
        val createdElapsedMs: Long,
        val lastWallMs: Long,
    )

    /**
     * Whether a guardian kept from an earlier scan may serve this one. Its lookback
     * holds only on the same day and zone, with no clock step since it was made, after
     * a successful read. Android drops an uninstalled app's older
     * events, so a package change resets too. Otherwise the scan starts cold, as all did.
     */
    fun guardianReusable(
        kept: GuardianStamp,
        lastReadAvailable: Boolean,
        dayStart: Long,
        zoneId: String,
        packageStamp: Long,
        nowMs: Long,
        elapsedMs: Long,
    ): Boolean =
        lastReadAvailable &&
            dayStart == kept.dayStart && zoneId == kept.zoneId && packageStamp == kept.packageStamp &&
            NativeCore.guardianClocks(
                kept.dayStart, kept.createdWallMs, kept.createdElapsedMs, kept.lastWallMs, nowMs, elapsedMs,
            )
}
