package com.parem.launcher.helper.usageStats

import android.app.usage.UsageEvents
import org.junit.Assert.assertEquals
import org.junit.Assert.fail
import org.junit.Test
import kotlin.random.Random

private const val RESUMED = UsageEvents.Event.ACTIVITY_RESUMED
private const val PAUSED = UsageEvents.Event.ACTIVITY_PAUSED
private const val STOPPED = UsageEvents.Event.ACTIVITY_STOPPED
private const val END_OF_DAY = 3
private const val CONTINUE_PREVIOUS_DAY = 4
private const val STARTUP = UsageEvents.Event.DEVICE_STARTUP
private const val SHUTDOWN = UsageEvents.Event.DEVICE_SHUTDOWN
private const val CONFIG = UsageEvents.Event.CONFIGURATION_CHANGE

private data class LogEvent(val type: Int, val packageName: String, val className: String?, val timestamp: Long)

/** What the guardian was asked: the close event and the query start at the time. */
private data class GuardianCall(val event: LogEvent, val queryStart: Long)

private fun opened(pkg: String, ts: Long, cls: String? = "$pkg.Main") = LogEvent(RESUMED, pkg, cls, ts)
private fun closed(pkg: String, ts: Long, cls: String? = "$pkg.Main", type: Int = PAUSED) = LogEvent(type, pkg, cls, ts)
private fun boot(ts: Long) = LogEvent(STARTUP, "android", null, ts)
private fun shutdown(ts: Long) = LogEvent(SHUTDOWN, "android", null, ts)

/**
 * The replay loop of EventLogWrapper.getForegroundStatsByTimestamps as of 54fc37b0,
 * copied with a list in place of the queried events and a function for the guardian.
 */
private object LegacyEventLogScan {
    private data class AppClass(val packageName: String, val className: String?)

    fun scan(start: Long, events: List<LogEvent>, guardian: (LogEvent, Long) -> Boolean): List<ComponentForegroundStat> {
        var queryStart = start
        val moveToForegroundMap = mutableMapOf<AppClass, Long?>()
        val componentForegroundStats = mutableListOf<ComponentForegroundStat>()
        for (event in events) {
            val appClass = AppClass(event.packageName, event.className)
            when (event.type) {
                UsageEvents.Event.ACTIVITY_RESUMED, 4 -> {
                    moveToForegroundMap[appClass] = event.timestamp
                }
                UsageEvents.Event.ACTIVITY_PAUSED, UsageEvents.Event.ACTIVITY_STOPPED, 3 -> {
                    val eventBeginTime: Long? = moveToForegroundMap[appClass]?.also {
                        moveToForegroundMap[appClass] = null
                    } ?: if (
                        moveToForegroundMap.keys.none { it.packageName == event.packageName } &&
                        guardian(event, queryStart)
                    ) {
                        queryStart
                    } else {
                        null
                    }
                    if (eventBeginTime != null) {
                        val endTime = moveToForegroundMap.entries
                            .filter { (key, value) -> key.packageName == event.packageName && value != null }
                            .mapNotNull { it.value }
                            .minOrNull() ?: event.timestamp
                        val clampedEndTime = maxOf(eventBeginTime, endTime)
                        componentForegroundStats.add(
                            ComponentForegroundStat(eventBeginTime, clampedEndTime, event.packageName)
                        )
                    }
                }
                UsageEvents.Event.DEVICE_SHUTDOWN -> {
                    val keysToNull = mutableListOf<AppClass>()
                    moveToForegroundMap.forEach { (key, value) ->
                        if (value != null) {
                            componentForegroundStats.add(
                                ComponentForegroundStat(value, event.timestamp, key.packageName)
                            )
                            moveToForegroundMap.keys
                                .filter { it.packageName == key.packageName }
                                .forEach { samePackageKey -> keysToNull.add(samePackageKey) }
                        }
                    }
                    keysToNull.forEach { moveToForegroundMap[it] = null }
                }
                UsageEvents.Event.DEVICE_STARTUP -> {
                    moveToForegroundMap.clear()
                    queryStart = event.timestamp
                }
            }
        }
        return componentForegroundStats
    }
}

/** Replays [events] as EventLogWrapper does: the guardian sees the event being added. */
private fun replay(start: Long, events: List<LogEvent>, guardian: (LogEvent, Long) -> Boolean): List<ComponentForegroundStat> {
    var current: LogEvent? = null
    val sessions = ForegroundSessions(start) { guardian(current!!, it) }
    for (e in events) {
        current = e
        sessions.add(e.type, e.packageName, e.className, e.timestamp)
    }
    val spans = sessions.stats
    val expected = spans.groupBy { it.packageName }.mapValues { (_, rows) -> rows.sumOf { it.endTime - it.beginTime } }
    assertEquals(expected.entries.toList(), sessions.usageByPackage().entries.toList())
    return spans
}

private fun stat(begin: Long, end: Long, pkg: String) = ComponentForegroundStat(begin, end, pkg)

private class SessionGolden(
    val name: String,
    val events: List<LogEvent>,
    val expected: List<ComponentForegroundStat>,
    val guardian: (LogEvent, Long) -> Boolean = { _, _ -> false },
)

private const val START = 1_000L

/** Expected values are worked out by hand from the event order, then pinned against the legacy scan. */
private val SESSION_GOLDENS = listOf(
    SessionGolden("open then close", listOf(opened("a", 1_100), closed("a", 1_300)), listOf(stat(1_100, 1_300, "a"))),
    SessionGolden("an open left at the end is dropped", listOf(opened("a", 1_100)), emptyList()),
    SessionGolden("true unmatched close counts from the query start",
        listOf(closed("a", 1_050)), listOf(stat(START, 1_050, "a")), guardian = { _, _ -> true }),
    SessionGolden("faulty unmatched close is dropped", listOf(closed("a", 1_050)), emptyList()),
    SessionGolden("a close after the package was seen never asks the guardian",
        listOf(opened("a", 1_100, "a.Other"), closed("a", 1_200)), emptyList(), guardian = { _, _ -> true }),
    SessionGolden("duplicate close: paused then stopped",
        listOf(opened("a", 1_100), closed("a", 1_200), closed("a", 1_210, type = STOPPED)),
        listOf(stat(1_100, 1_200, "a"))),
    SessionGolden("duplicate open keeps the later timestamp",
        listOf(opened("a", 1_100), opened("a", 1_150), closed("a", 1_300)), listOf(stat(1_150, 1_300, "a"))),
    SessionGolden("another component of the app took over",
        listOf(opened("a", 1_100), opened("a", 1_150, "a.Other"), closed("a", 1_200), closed("a", 1_300, "a.Other")),
        listOf(stat(1_100, 1_150, "a"), stat(1_150, 1_300, "a"))),
    SessionGolden("the earliest still-open component ends the span",
        listOf(opened("a", 1_100), opened("a", 1_160, "a.X"), opened("a", 1_140, "a.Y"), closed("a", 1_200)),
        listOf(stat(1_100, 1_140, "a"))),
    SessionGolden("a component opened earlier in the log is clamped to no time",
        listOf(opened("a", 1_100), opened("a", 1_050, "a.Other"), closed("a", 1_200)), listOf(stat(1_100, 1_100, "a"))),
    SessionGolden("another app's open component does not end the span",
        listOf(opened("a", 1_100), opened("b", 1_150), closed("a", 1_200)), listOf(stat(1_100, 1_200, "a"))),
    SessionGolden("end of day closes, continue previous day opens",
        listOf(LogEvent(CONTINUE_PREVIOUS_DAY, "a", "a.Main", 1_000), LogEvent(END_OF_DAY, "a", "a.Main", 1_400)),
        listOf(stat(1_000, 1_400, "a"))),
    SessionGolden("a shutdown closes every open component, and later closes are duplicates",
        listOf(opened("a", 1_100), opened("b", 1_120, "b.X"), opened("b", 1_130, "b.Y"), shutdown(1_500), closed("b", 1_600, "b.X")),
        listOf(stat(1_100, 1_500, "a"), stat(1_120, 1_500, "b"), stat(1_130, 1_500, "b"))),
    SessionGolden("a startup forgets opens and moves the query start",
        listOf(opened("a", 1_100), boot(1_400), closed("a", 1_450)), listOf(stat(1_400, 1_450, "a")),
        guardian = { _, queryStart -> queryStart == 1_400L }),
    SessionGolden("other event types are ignored",
        listOf(opened("a", 1_100), LogEvent(CONFIG, "android", null, 1_150), closed("a", 1_200)),
        listOf(stat(1_100, 1_200, "a"))),
)

class ForegroundSessionsTest {

    @Test
    fun goldens_pinTodaysSpans() {
        for (g in SESSION_GOLDENS) {
            assertEquals(g.name, g.expected, LegacyEventLogScan.scan(START, g.events, g.guardian))
            assertEquals(g.name, g.expected, replay(START, g.events, g.guardian))
        }
    }

    @Test
    fun packedRecords_keepSharedClassNamesSeparateAcrossGrowthAndReboots() {
        val events = buildList {
            repeat(150) { i ->
                add(opened("pkg$i", 1_100L + i, "shared.Main"))
                add(closed("pkg$i", 1_150L + i, "shared.Main"))
            }
            repeat(16) { i -> add(opened("pkg7", 1_300L + i, "shared.View$i")) }
            add(opened("pkg149", 1_320, "shared.View1"))
            add(closed("pkg7", 1_350, "shared.View1"))
            add(shutdown(1_400))
            add(boot(1_500))
            add(closed("pkg7", 1_520, "shared.View1"))
            add(opened("pkg149", 1_550, null))
            add(opened("pkg7", 1_580, null))
            add(shutdown(1_600))
        }
        val expected = LegacyEventLogScan.scan(START, events) { _, since -> since == 1_500L }
        assertEquals(expected, replay(START, events) { _, since -> since == 1_500L })
    }

    @Test
    fun replay_matchesTheLegacyScanOnRandomLogs() {
        val random = Random(20261207)
        val packages = listOf("a", "b", "c", "android")
        val classes = listOf("x.Main", "x.Other", "x.Third", null)
        val types = listOf(RESUMED, PAUSED, STOPPED, END_OF_DAY, CONTINUE_PREVIOUS_DAY, STARTUP, SHUTDOWN, CONFIG)
        repeat(10_000) { run ->
            // Few timestamps and classes: duplicates, ties and out-of-order logs are common
            val events = List(random.nextInt(40)) {
                LogEvent(types.random(random), packages.random(random), classes.random(random), random.nextLong(12))
            }
            // A fixed answer per close and query start, as the real guardian gives for one lookback
            val seed = random.nextInt()
            val legacyCalls = mutableListOf<GuardianCall>()
            val calls = mutableListOf<GuardianCall>()
            fun guardian(log: MutableList<GuardianCall>) = { e: LogEvent, queryStart: Long ->
                log.add(GuardianCall(e, queryStart))
                (GuardianCall(e, queryStart).hashCode() xor seed) and 1 == 0
            }
            val expected = LegacyEventLogScan.scan(0, events, guardian(legacyCalls))
            val actual = replay(0, events, guardian(calls))
            if (expected != actual || legacyCalls != calls) {
                fail("run $run: expected $expected after $legacyCalls, got $actual after $calls, on $events")
            }
        }
    }
}
