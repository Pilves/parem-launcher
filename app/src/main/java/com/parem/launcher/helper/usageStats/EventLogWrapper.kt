package com.parem.launcher.helper.usageStats

import android.app.usage.UsageEvents
import android.app.usage.UsageStatsManager
import android.content.Context
import android.util.Log
import com.parem.launcher.helper.UsageEventFilter

class EventLogWrapper(context: Context, private val requireEvents: Boolean = false) {
    private val ownPackage = context.packageName
    private val usageStatsManager = context.applicationContext.getSystemService(Context.USAGE_STATS_SERVICE) as UsageStatsManager
    private val guardian = UnmatchedCloseEventGuardian(usageStatsManager, requireEvents)

    /**
     * Collects event information from system to calculate and aggregate precise
     * foreground time statistics for the specified period.
     *
     * Comments refer to the cases from
     * [the documentation.](https://codeberg.org/fynngodau/usageDirect/wiki/Event-log-wrapper-scenarios)
     *
     * @param start First point in time to include in results
     * @param end   Last point in time to include in results
     * @return A list of foreground stats for the specified period
     */
    fun getForegroundStatsByTimestamps(start: Long, end: Long): List<ComponentForegroundStat> {
        // Assumption: events are ordered chronologically
        val events = usageStatsManager.queryEvents(start, end)
        if (events == null) {
            Log.w("EventLogWrapper", "queryEvents returned null for range $start..$end")
            if (requireEvents) throw IllegalStateException("Usage events unavailable")
            return emptyList()
        }

        val event = UsageEvents.Event()
        // The guardian reads the event being added: getNextEvent refills this one object
        val sessions = ForegroundSessions(start) { guardian.test(event, it) }

        while (events.hasNextEvent()) {
            events.getNextEvent(event)
            if (ownPackage == event.packageName) continue
            if (UsageEventFilter.isDream(event.className)) continue
            sessions.add(event.eventType, event.packageName, event.className, event.timeStamp)
        }

        /* Opens still unmatched here are dropped, whether the app is still open or lost its
         * close event. The old check against foreground processes could not tell them apart:
         * runningAppProcesses lists only the caller's own processes since API 22.
         */
        return sessions.stats
    }

    /** Foreground time per package from [start] to [end]. */
    fun usageByPackage(start: Long, end: Long): Map<String, Long> =
        getForegroundStatsByTimestamps(start, end)
            .groupBy { it.packageName }
            .mapValues { (_, stats) -> stats.sumOf { it.endTime - it.beginTime } }
}
