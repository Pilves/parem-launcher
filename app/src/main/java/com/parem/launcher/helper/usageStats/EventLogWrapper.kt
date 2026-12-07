package com.parem.launcher.helper.usageStats

import android.app.usage.UsageEvents
import android.app.usage.UsageStatsManager
import android.content.Context
import android.util.Log
import com.parem.launcher.helper.UsageEventFilter

class EventLogWrapper(context: Context, private val requireEvents: Boolean = false) {
    private val context: Context = context.applicationContext
    private val usageStatsManager by lazy { this.context.getSystemService("usagestats") as UsageStatsManager }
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
        var queryStart = start // Can be mutated by DEVICE_STARTUP event

        // Assumption: events are ordered chronologically
        val events = usageStatsManager.queryEvents(queryStart, end)
        if (events == null) {
            Log.w("EventLogWrapper", "queryEvents returned null for range $queryStart..$end")
            if (requireEvents) throw IllegalStateException("Usage events unavailable")
            return emptyList()
        }

        /* …except that sometimes, the events that are close to each other are swapped in a way that
         * breaks the assumption that all end times which do not have a matching start time have
         * started before start. We handle those as Duplicate close event and Duplicate open event.
         * Therefore, we keep null entries in our moveToForegroundMap instead of removing the entries
         * to prevent apps that had been opened previously in a period from being counted as "opened
         * before start" (as they are not a True unmatched close event).
         */
        // Map components to the last moveToForeground event. Null value means it was closed.
        val moveToForegroundMap = mutableMapOf<AppClass, Long?>()
        val componentForegroundStats = mutableListOf<ComponentForegroundStat>()

        // Iterate over events
        val event = UsageEvents.Event()

        while (events.hasNextEvent()) {
            events.getNextEvent(event)
            if (context.packageName == event.packageName) continue
            if (UsageEventFilter.isDream(event.className)) continue

            val appClass = AppClass(event.packageName, event.className)

            when (event.eventType) {
                /*
                 * "An event type denoting that an android.app.Activity moved to the foreground."
                 * (old definition: "An event type denoting that a component moved to the foreground.")
                 */
                UsageEvents.Event.ACTIVITY_RESUMED,
                    /*
                     * public static final int android.app.usage.UsageEvents.Event.CONTINUE_PREVIOUS_DAY = 4;
                     * (annotated as @hide)
                     * "An event type denoting that a component was in the foreground the previous day.
                     * This is effectively treated as a MOVE_TO_FOREGROUND."
                     */
                4 -> {
                    // Store open timestamp in map, overwriting earlier timestamps in case of Duplicate open event
                    moveToForegroundMap[appClass] = event.timeStamp
                }

                /*
                 * "An event type denoting that an android.app.Activity moved to the background."
                 * (old definition: "An event type denoting that a component moved to the background.")
                 */
                UsageEvents.Event.ACTIVITY_PAUSED,
                    /*
                     * "An activity becomes invisible on the UI, corresponding to Activity.onStop()
                     * of the activity's lifecycle."
                     */
                UsageEvents.Event.ACTIVITY_STOPPED,
                    /*
                     * public static final int android.app.usage.UsageEvents.Event.END_OF_DAY = 3;
                     * (annotated as @hide)
                     * "An event type denoting that a component was in the foreground when the stats
                     * rolled-over. This is effectively treated as a {@link #MOVE_TO_BACKGROUND}."
                     */
                3 -> {
                    val eventBeginTime: Long? = moveToForegroundMap[appClass]?.also {
                        // Open and close events in order. Mark as closed.
                        moveToForegroundMap[appClass] = null
                    } ?: if (
                    // App has not been in this query yet (test for Duplicate close event)
                        moveToForegroundMap.keys.none { it.packageName == event.packageName } &&
                        // Test if this unmatched close event is True by asking the Guardian to scan for it
                        guardian.test(event, queryStart)
                    ) {
                        // Identified as True unmatched close event. Take start as a starting timestamp.
                        queryStart
                    } else {
                        null // Ignore Faulty unmatched close event
                    }

                    if (eventBeginTime != null) {
                        // Check if another of the app's components have moved to the foreground in the meantime
                        val endTime = moveToForegroundMap.entries
                            .filter { (key, value) -> key.packageName == event.packageName && value != null }
                            .mapNotNull { it.value }
                            .minOrNull() ?: event.timeStamp

                        // Clamp to prevent negative duration when endTime precedes beginTime
                        val clampedEndTime = maxOf(eventBeginTime, endTime)

                        componentForegroundStats.add(
                            ComponentForegroundStat(eventBeginTime, clampedEndTime, event.packageName)
                        )
                    }
                }

                /*
                 * "An event type denoting that the Android runtime underwent a shutdown process..."
                 */
                UsageEvents.Event.DEVICE_SHUTDOWN -> {
                    val keysToNull = mutableListOf<AppClass>()
                    moveToForegroundMap.forEach { (key, value) ->
                        if (value != null) {
                            componentForegroundStats.add(
                                ComponentForegroundStat(value, event.timeStamp, key.packageName)
                            )
                            moveToForegroundMap.keys
                                .filter { it.packageName == key.packageName }
                                .forEach { samePackageKey -> keysToNull.add(samePackageKey) }
                        }
                    }
                    keysToNull.forEach { moveToForegroundMap[it] = null }
                }

                /*
                 * "An event type denoting that the Android runtime started up..."
                 */
                UsageEvents.Event.DEVICE_STARTUP -> {
                    // Per docs: remove pending open events
                    moveToForegroundMap.clear()

                    /* No package could be open longer than a reboot. Thus, we set the `start`
                     * timestamp to the boot event's timestamp in case we later assume that a
                     * package has been open "since the start of the period". It is not logical
                     * that this would happen but we can never know with this API.
                     */
                    queryStart = event.timeStamp
                }
            }
        }

        /* Opens still unmatched here are dropped, whether the app is still open or lost its
         * close event. The old check against foreground processes could not tell them apart:
         * runningAppProcesses lists only the caller's own processes since API 22.
         */

        return componentForegroundStats
    }

    /** Sums foreground time per package. */
    fun aggregateForegroundStats(foregroundStats: List<ComponentForegroundStat>): Map<String, Long> =
        foregroundStats
            .groupBy { it.packageName }
            .mapValues { (_, stats) -> stats.sumOf { it.endTime - it.beginTime } }

    /**
     * Stores a class name and its corresponding package.
     */
    private data class AppClass(val packageName: String, val className: String?)
}
