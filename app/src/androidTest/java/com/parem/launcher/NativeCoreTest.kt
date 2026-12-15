package com.parem.launcher

import android.app.usage.UsageEvents.Event
import androidx.test.ext.junit.runners.AndroidJUnit4
import com.parem.launcher.helper.AppMenuPolicy
import com.parem.launcher.helper.ContactMatcher
import com.parem.launcher.helper.CurrencyConverter
import com.parem.launcher.helper.DrawerRows
import com.parem.launcher.helper.FocusSchedule
import com.parem.launcher.helper.GestureLetterRecognizer
import com.parem.launcher.helper.GestureLetterRecognizer.Point
import com.parem.launcher.helper.GrayscalePolicy
import com.parem.launcher.helper.LaunchGate
import com.parem.launcher.helper.NativeCore
import com.parem.launcher.helper.OmniboxMode
import com.parem.launcher.helper.OmniboxResolver
import com.parem.launcher.helper.QuickAction
import com.parem.launcher.helper.QuickActionParser
import com.parem.launcher.helper.SettingsImport
import com.parem.launcher.helper.SunriseSunsetCalculator
import com.parem.launcher.helper.SwipeThresholds
import com.parem.launcher.helper.WeeklyReview
import com.parem.launcher.helper.notifications.QuietFilter
import com.parem.launcher.helper.notifications.QuietKeys
import com.parem.launcher.helper.usageStats.ForegroundSessions
import com.parem.launcher.helper.usageStats.GuardianLookback
import com.parem.launcher.helper.wallpaperDecodeSampleSize
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import java.time.LocalDate
import java.time.LocalDateTime

/** Exercise every JNI signature through its Kotlin caller on ART, including array and null returns. */
@RunWith(AndroidJUnit4::class)
class NativeCoreTest {
    @Test fun arrayCallsPreserveExceptionsAndRecover() {
        // A bad event count is caught before copying. A short output array
        // raises an exception in ART itself, which JNI must pass through.
        val count = runCatching { NativeCore.compactHistory(longArrayOf(), 1) }.exceptionOrNull()
        assertTrue(count is RuntimeException && count.message.orEmpty().contains("NativeCore.compactHistory"))
        val output = runCatching { NativeCore.units(1.0, "km", "m", doubleArrayOf()) }.exceptionOrNull()
        assertTrue(output is ArrayIndexOutOfBoundsException)
        assertEquals(0, NativeCore.compactHistory(longArrayOf(), 0))
        // Only the compacted prefix is written back. Spare capacity is never read.
        val events = longArrayOf(1, 10, 2, 20, 99)
        assertEquals(2, NativeCore.compactHistory(events, 4))
        assertTrue(events.contentEquals(longArrayOf(3, 20, 2, 20, 99)))
        assertTrue(NativeCore.usageOrder(longArrayOf(0, 3)).contentEquals(intArrayOf(1, 0)))
    }

    @Test fun omniboxAndSearch() {
        assertEquals(listOf("b", "a", "c"), DrawerRows.byUsage(
            listOf("a", "b", "c"), true, mapOf("b" to 10L), emptyMap(),
        ) { it })
        val contacts = ContactMatcher.prepared(listOf(ContactMatcher.Contact("José 🦀", "1234")))
        val rates = CurrencyConverter.Rates("2026-03-01", mapOf("USD" to 1.5))
        fun resolve(text: String) = OmniboxResolver.resolve(text, contacts, rates)
        assertEquals(OmniboxMode.Contact("José 🦀", "1234"), resolve("jose"))
        assertEquals(OmniboxMode.Calc("10"), resolve("٥+٥"))
        assertEquals(OmniboxMode.Dial("+372 5555"), resolve("+372 5555"))
        assertEquals(OmniboxMode.Conversion("1000 m"), resolve("1 km in m"))
        assertEquals(OmniboxMode.Currency("3.00 USD", rates.date), resolve("2 eur to usd"))
        assertEquals(OmniboxMode.None, resolve("5 kg in m"))
        assertTrue(QuickActionParser.isActionPrefix("tim"))
        val now = LocalDateTime.of(2026, 3, 1, 9, 0)
        assertEquals(QuickAction.Timer(90, "Tee 🫖"), QuickActionParser.parse("timer 90s Tee 🫖", now))
    }

    @Test fun gesturesAndPolicies() {
        val points = listOf(Point(12.0, 10.0), Point(87.0, 184.0), Point(102.0, 187.0), Point(180.0, 12.0))
        assertEquals('V', GestureLetterRecognizer.recognize(points))
        assertEquals(SwipeThresholds.Direction.UP, SwipeThresholds.classify(0f, -300f, 0f, 0f, 8f, 50f, 2f))
        assertEquals(LaunchGate.Decision.BLOCK, LaunchGate.decide(false, true, true, true))
        assertEquals(listOf(AppMenuPolicy.Action.INFO), AppMenuPolicy.actions(false, true, false, false, true, false))
        assertEquals(GrayscalePolicy.Action.RESTORE, GrayscalePolicy.plan(false, true, false, GrayscalePolicy.GREY))
        assertFalse(QuietFilter.shouldSilence("pkg", "alarm", false, true, false, false,
            { error("lookup") }, { error("prefs") }, { error("system") }))
        assertEquals(QuietKeys.Posted.PASS_THROUGH, QuietKeys.postedAction(45L, 40L, null, 0L))
    }

    @Test fun schedulesAndImport() {
        val windows = FocusSchedule.parse("1,1320,60;2,30,90")
        assertEquals(90, FocusSchedule.activeUntil(windows, 1, 15))
        val (rise, set) = SunriseSunsetCalculator.calculate(0.0, 0.0, LocalDate.of(2026, 3, 1))
        assertTrue(rise != set)
        assertEquals(2, wallpaperDecodeSampleSize(20_000, 2_000, 1080, 2400))
        val json = """{"name":"ä[🦀]"}"""
        assertEquals(json, SettingsImport.readBounded(json.byteInputStream()))
    }

    @Test fun usageEventsAndWeeklyReview() {
        val history = GuardianLookback()
        history.add(Event.ACTIVITY_RESUMED, "app", "screen", 10)
        val sessions = ForegroundSessions(20L) { history.wasOpen("app", 50L) }
        sessions.add(Event.ACTIVITY_PAUSED, "app", "screen", 50L)
        assertEquals(1, sessions.stats.size)
        assertEquals(mapOf("app" to 30L), sessions.usageByPackage())
        val previous = List(7) { mapOf("app" to 60_000L) }
        val current = List(7) { mapOf("app" to 120_000L) }
        assertEquals(100, WeeklyReview.compare(current, previous)?.percentChange)
    }
}
