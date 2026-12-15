package com.parem.launcher

import android.app.usage.UsageEvents.Event
import androidx.test.ext.junit.runners.AndroidJUnit4
import com.parem.launcher.helper.AppMenuPolicy
import com.parem.launcher.helper.ContactMatcher
import com.parem.launcher.helper.CsvPairs
import com.parem.launcher.helper.CurrencyConverter
import com.parem.launcher.helper.DrawerRows
import com.parem.launcher.helper.EinkDetector
import com.parem.launcher.helper.FocusSchedule
import com.parem.launcher.helper.GestureLetterRecognizer
import com.parem.launcher.helper.GestureLetterRecognizer.Point
import com.parem.launcher.helper.GrayscalePolicy
import com.parem.launcher.helper.LaunchGate
import com.parem.launcher.helper.MindfulPause
import com.parem.launcher.helper.NativeCore
import com.parem.launcher.helper.OmniboxHistory
import com.parem.launcher.helper.OmniboxMode
import com.parem.launcher.helper.OmniboxResolver
import com.parem.launcher.helper.QuickAction
import com.parem.launcher.helper.QuickActionParser
import com.parem.launcher.helper.ScreenTimeFreshness
import com.parem.launcher.helper.ScreenTimeGraphText
import com.parem.launcher.helper.ScreenTimeSpeech
import com.parem.launcher.helper.SettingsImport
import com.parem.launcher.helper.SettingsSearch
import com.parem.launcher.helper.ShortcutMatcher
import com.parem.launcher.helper.StoredEntries
import com.parem.launcher.helper.SunriseSunsetCalculator
import com.parem.launcher.helper.SwipeThresholds
import com.parem.launcher.helper.WeatherPrivacy
import com.parem.launcher.helper.WeatherStaleness
import com.parem.launcher.helper.WebLaunchTarget
import com.parem.launcher.helper.WebShortcut
import com.parem.launcher.helper.WeeklyReview
import com.parem.launcher.helper.WellbeingRowState
import com.parem.launcher.helper.WidgetIdBookkeeping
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
        val samples = doubleArrayOf(0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 99.0)
        assertEquals(4, NativeCore.compactStroke(samples, 6))
        assertTrue(samples.contentEquals(doubleArrayOf(0.0, 1.0, 4.0, 5.0, 4.0, 5.0, 99.0)))
        assertTrue(runCatching { NativeCore.gesture(samples, 8) }.exceptionOrNull() is RuntimeException)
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
        assertEquals(0L, QuietKeys.liveMark(0L, 20L, 30L))
        val keys = QuietKeys.Tracked(mapOf("hidden" to 1L, "active" to 2L), mapOf("hidden" to 0L))
        val kept = QuietKeys.prune(keys, emptySet(), 30L)
        assertEquals(listOf("active"), QuietKeys.waiting(
            listOf("hidden", "active", "user"), kept, { it }, { 0L }, { 1L },
        ))
    }

    @Test fun settingsAndShortcutMatches() {
        val rows = SettingsSearch.prepared(listOf(
            SettingsSearch.Row("Choose theme", 1), SettingsSearch.Row("Colors", 2, listOf("Theme")),
        ))
        assertEquals(2, SettingsSearch.match("the", rows)?.anchor)
        assertFalse(SettingsSearch.holdsAutoLaunch("the", "My Theater", SettingsSearch.prefixKeys(rows)))
        val shortcut = ShortcutMatcher.Raw("pkg", "user", "id", "Home", 0)
        val entries = ShortcutMatcher.entries(listOf(shortcut), mapOf(shortcut.appKey to "Maps"))
        assertEquals(shortcut, ShortcutMatcher.filter(entries, "maps home").single().raw)
        assertTrue(ShortcutMatcher.filter(entries, "maps").isEmpty())
    }

    @Test fun schedulesAndImport() {
        val windows = FocusSchedule.parse("1,1320,60;2,30,90")
        assertEquals(90, FocusSchedule.activeUntil(windows, 1, 15))
        val (rise, set) = SunriseSunsetCalculator.calculate(0.0, 0.0, LocalDate.of(2026, 3, 1))
        assertTrue(rise != set)
        assertEquals(2, wallpaperDecodeSampleSize(20_000, 2_000, 1080, 2400))
        val json = """{"name":"ä[🦀]"}"""
        assertEquals(json, SettingsImport.readBounded(json.byteInputStream()))
        assertEquals(2, SettingsImport.validate(mapOf("APP_THEME" to 2L), emptySet(), emptySet())["APP_THEME"])
        assertEquals(listOf("ä" to "🦀:x"), CsvPairs.parse(" ä : 🦀:x ", ':'))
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

    @Test fun textGrammarsAndWebTargets() {
        assertFalse(OmniboxResolver.autoLaunchAllowed("1 km in m", true, false))
        assertEquals(OmniboxMode.Conversion("1000 m"), OmniboxResolver.resolve("1 km in m", emptyList()))
        assertTrue("JPY" in CurrencyConverter.KNOWN_CODES)
        val xml = "🦀 time='2026-03-01' currency='USD' rate='1.5'"
        val rates = CurrencyConverter.parseEcbXml(xml)!!
        assertEquals(rates, CurrencyConverter.Rates.deserialize(rates.serialize()))
        assertEquals("1 h 2 min 3 s", QuickActionParser.durationText(3723))
        val history = OmniboxHistory.decode("a:maps|0\r\nq:ä🦀")
        assertEquals("q:ä🦀\na:maps|0", OmniboxHistory.encode(
            OmniboxHistory.push(history, OmniboxHistory.Entry.Query("ä🦀 ")),
        ))
        assertEquals("https://jõgi.ee:8443/x", WebShortcut.normalizeInput("jõgi.ee:8443/x"))
        assertEquals(null, WebShortcut.normalizeInput("sms:1234"))
        assertEquals("browser", WebLaunchTarget.target(null, listOf("other", "browser")) { it == "browser" })
    }

    @Test fun focusAndWellbeing() {
        assertEquals(-1, FocusSchedule.storedEnd("127,0,0", 1, 200, pause = false))
        assertEquals(1440, FocusSchedule.storedEnd("127,0,0", 1, 200, pause = true))
        val end = NativeCore.focusDeadline(1_000L, 3)
        assertEquals(181_000L, end)
        assertEquals(1, NativeCore.focusTimer(end, 1_000L))
        assertEquals(0, NativeCore.focusTimer(end, end))
        assertEquals(WellbeingRowState.Row.SCHEDULED, WellbeingRowState.focus(false, true, true))
        assertEquals(WellbeingRowState.Row.SET_UP, WellbeingRowState.grayscale(false, true, true, false))
        assertTrue(GrayscalePolicy.desired(false, false, false, true, true, false))
        assertEquals(4, MindfulPause.secondsRemaining(1_234L))
        assertEquals(766L, MindfulPause.msUntilNextTick(1_234L))
        assertEquals(listOf("a", "🦀"), MindfulPause.parse(" a, 🦀, a ").toList())
    }

    @Test fun weatherAndScreenTime() {
        assertEquals(WeatherStaleness.Level.EXPIRED, WeatherStaleness.classify(86_400_000L))
        assertEquals("-12.05", WeatherPrivacy.roundForRequest(-12.025))
        assertTrue(ScreenTimeFreshness.homeRefreshDue(60_000L, 0L))
        assertFalse(ScreenTimeFreshness.usageCacheStale(60_000L, 0L, 1L, 1L))
        val stamp = ScreenTimeFreshness.GuardianStamp(0, "UTC", 1, 300_000, 100, 300_000)
        assertTrue(ScreenTimeFreshness.guardianReusable(stamp, true, 0, "UTC", 1, 302_000, 2_100))
        assertEquals(ScreenTimeSpeech.UnderAMinute, ScreenTimeSpeech.of(59_999L))
        assertEquals(2L to 1L, ScreenTimeGraphText.spokenDuration(7_260_000L))
        assertEquals(3, ScreenTimeGraphText.columnIndex(50f, 100, 1f, 7))
        val day = mapOf("a" to 90_000L)
        val week = listOf(day, emptyMap(), day, day, day)
        assertEquals(3, WeeklyReview.compare(List(7) { day }, week)?.lastWeekDays)
    }

    @Test fun appAndDrawerDecisions() {
        val rows = NativeCore.appRows(intArrayOf(8, 1, 2), longArrayOf(95, 98, 97), true, false, true, true, 100, 10)
        assertTrue(rows.contentEquals(intArrayOf(7, 0, 0)))
        assertEquals(-1, NativeCore.profileQuery(false, false, false))
        assertFalse(NativeCore.privateEntry(true, true, true, false, 0, 7, true))
        assertTrue(NativeCore.drawerOrder(intArrayOf(1, 2, 0), true, true, false)
            .contentEquals(intArrayOf(2, -1, 0, 1, -2)))
        assertEquals(1, NativeCore.pickerIndex(intArrayOf(3, 7), true, true))
        assertTrue(NativeCore.pullThreshold(10f, 20f, 20f, false))
        assertEquals(1, NativeCore.searchHint(true, 3, 20))
        assertEquals(2, NativeCore.pickerKeyboard(false, true, false))
    }

    @Test fun homeRowsAndWidgetReconciliation() {
        assertEquals(WidgetIdBookkeeping.PendingAction.FINISH to "provider",
            WidgetIdBookkeeping.pendingResult(WidgetIdBookkeeping.CONFIGURE, true) { "provider" })
        assertEquals(WidgetIdBookkeeping.PendingAction.RELEASE,
            WidgetIdBookkeeping.pendingResult<String>(WidgetIdBookkeeping.CONFIGURE, false) { error("lookup") }.first)
        val rows = NativeCore.renderSlots(intArrayOf(0, 1, 0), false)
        assertTrue(rows.contentEquals(intArrayOf(1, 0, 2)))
        assertTrue(NativeCore.fitSlots(rows, 1).contentEquals(intArrayOf(2, 0, 2)))
        assertEquals(16, NativeCore.topPadding(30, 20, 6))
        assertEquals(3, NativeCore.fittingSlots(100, 30))
        assertEquals(-20, NativeCore.widgetRoom(100, 30, 4))
        assertFalse(NativeCore.widgetFits(2, true, -20, 10))
        assertFalse(NativeCore.widgetStart(false, true))
        assertEquals(-2, NativeCore.widgetTarget(false, 0, 4))
        val ids = intArrayOf(5, 6)
        assertTrue(NativeCore.replaceWidget(ids, 6, 8)!!.contentEquals(intArrayOf(5, 8)))
        assertTrue(NativeCore.replaceWidget(ids, 9, 8) == null)
        assertTrue(NativeCore.orphanIds(intArrayOf(4, 5, 6, 7), ids, true, 4).contentEquals(intArrayOf(7)))
    }

    @Test fun homeInputAndAppearance() {
        assertTrue(EinkDetector.isEinkBrand("generic", "Hisense", "A9 Pro"))
        assertTrue(NativeCore.accessibilityActions(false, true).contentEquals(intArrayOf(0, 1, 2, 3, 5)))
        assertTrue(NativeCore.accessibleSwipe(true, true, true))
        assertEquals(0, NativeCore.homeKey(true, false, true))
        assertEquals(1, NativeCore.lockService(true, false, true, false, true))
        assertFalse(NativeCore.pastSlop(3f, 4f, 5f))
        assertEquals(30L, NativeCore.remainingHold(20L, 50L))
        assertTrue(NativeCore.nightChange(16, 32, true))
        assertFalse(NativeCore.visibleLabel(intArrayOf(0x2800, 0xe0100)))
        assertEquals(1, NativeCore.nearestStep(1.02f, floatArrayOf(0.85f, 1f, 1.15f)))
        assertEquals(2f, NativeCore.effectiveScale(1.9f, 1.3f, 0.85f), 0f)
    }

    @Test fun persistedCountsLimitsAndLetters() {
        val text = "a=b=3, a=٤ ,x=+7,y=-2147483648,too=2147483648"
        assertEquals(mapOf("a=b" to 3, "x" to 7, "y" to Int.MIN_VALUE), StoredEntries.counts(text))
        assertEquals(mapOf("a" to 4, "x" to 7, "y" to Int.MIN_VALUE), StoredEntries.limits(text))
        assertEquals(mapOf('A' to Triple("p🦀", "Activity", "u")),
            StoredEntries.letters(" :broken::, a:p🦀:Activity:u ,B:extra:fields:a:b"))
    }

    @Test fun straightSwipeAndLetterCapture() {
        val stroke = GestureLetterRecognizer.Stroke()
        repeat(513) {
            val x = it * 200f / 513
            stroke.add(x, 200f - 2f * kotlin.math.abs(x - 100f))
        }
        assertEquals('V', stroke.finish(200f, 0f))
        assertEquals(GestureLetterRecognizer.Move.START,
            GestureLetterRecognizer.classifyMove(5f, 10f, 0f, 0f, 35f, 10f, 30f, false))
        assertEquals(GestureLetterRecognizer.Move.ADVANCE_ANCHOR,
            GestureLetterRecognizer.classifyMove(5f, 10f, 35f, 10f, 56f, 31f, 30f, true))
        assertEquals(GestureLetterRecognizer.Move.CAPTURE,
            GestureLetterRecognizer.classifyMove(5f, 10f, 35f, 10f, 35f, 31f, 30f, true))
    }

    @Test fun widgetListPreservesOrderAndDuplicates() {
        assertEquals(listOf(4, -2, 4), StoredEntries.widgetIds(" ٤, bad, -2,,2147483648, +4 "))
    }
}
