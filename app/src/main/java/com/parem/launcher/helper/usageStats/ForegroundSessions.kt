package com.parem.launcher.helper.usageStats

import android.app.usage.UsageEvents

/**
 * Replays one query's events, in log order, into foreground spans for
 * [EventLogWrapper]. Plain values in, so the JVM tests can replay recorded logs.
 *
 * @param isTrueUnmatchedClose asks the guardian about the close being added,
 *   given the current query start
 */
internal class ForegroundSessions(
    private var queryStart: Long, // Can be mutated by DEVICE_STARTUP event
    private val isTrueUnmatchedClose: (queryStart: Long) -> Boolean,
) {
    /* Sometimes, the events that are close to each other are swapped in a way that
     * breaks the assumption that all end times which do not have a matching start time have
     * started before start. We handle those as Duplicate close event and Duplicate open event.
     * Therefore, we keep null entries in our moveToForegroundMap instead of removing the entries
     * to prevent apps that had been opened previously in a period from being counted as "opened
     * before start" (as they are not a True unmatched close event).
     */
    // Map components to the last moveToForeground event. Null value means it was closed.
    private val moveToForegroundMap = mutableMapOf<AppClass, Long?>()

    // Indexes over moveToForegroundMap, so a close reads only its own package: the
    // packages with a key there, and each package's components whose value is not null
    private val seenPackages = HashSet<String>()
    private val openByPackage = HashMap<String, HashMap<String?, Long>>()

    val stats = mutableListOf<ComponentForegroundStat>()

    fun add(type: Int, packageName: String, className: String?, timestamp: Long) {
        when (type) {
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
                moveToForegroundMap[AppClass(packageName, className)] = timestamp
                seenPackages.add(packageName)
                openByPackage.getOrPut(packageName) { HashMap() }[className] = timestamp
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
                val appClass = AppClass(packageName, className)
                val eventBeginTime: Long? = moveToForegroundMap[appClass]?.also {
                    // Open and close events in order. Mark as closed.
                    moveToForegroundMap[appClass] = null
                    openByPackage[packageName]?.remove(className)
                } ?: if (
                // App has not been in this query yet (test for Duplicate close event)
                    packageName !in seenPackages &&
                    // Test if this unmatched close event is True by asking the Guardian to scan for it
                    isTrueUnmatchedClose(queryStart)
                ) {
                    // Identified as True unmatched close event. Take start as a starting timestamp.
                    queryStart
                } else {
                    null // Ignore Faulty unmatched close event
                }

                if (eventBeginTime != null) {
                    // Check if another of the app's components have moved to the foreground in the meantime
                    val endTime = openByPackage[packageName]?.values?.minOrNull() ?: timestamp

                    // Clamp to prevent negative duration when endTime precedes beginTime
                    val clampedEndTime = maxOf(eventBeginTime, endTime)

                    stats.add(ComponentForegroundStat(eventBeginTime, clampedEndTime, packageName))
                }
            }

            /*
             * "An event type denoting that the Android runtime underwent a shutdown process..."
             */
            UsageEvents.Event.DEVICE_SHUTDOWN -> {
                val keysToNull = mutableListOf<AppClass>()
                moveToForegroundMap.forEach { (key, value) ->
                    if (value != null) {
                        stats.add(ComponentForegroundStat(value, timestamp, key.packageName))
                        moveToForegroundMap.keys
                            .filter { it.packageName == key.packageName }
                            .forEach { samePackageKey -> keysToNull.add(samePackageKey) }
                    }
                }
                keysToNull.forEach { moveToForegroundMap[it] = null }
                // Every package that had an open component now has all of them closed
                openByPackage.clear()
            }

            /*
             * "An event type denoting that the Android runtime started up..."
             */
            UsageEvents.Event.DEVICE_STARTUP -> {
                // Per docs: remove pending open events
                moveToForegroundMap.clear()
                seenPackages.clear()
                openByPackage.clear()

                /* No package could be open longer than a reboot. Thus, we set the `start`
                 * timestamp to the boot event's timestamp in case we later assume that a
                 * package has been open "since the start of the period". It is not logical
                 * that this would happen but we can never know with this API.
                 */
                queryStart = timestamp
            }
        }
    }

    /**
     * Stores a class name and its corresponding package.
     */
    private data class AppClass(val packageName: String, val className: String?)
}
