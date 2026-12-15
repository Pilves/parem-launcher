package com.parem.launcher.helper

/** The only JNI boundary. Types and exported names match src/main/rust/src/lib.rs. */
internal object NativeCore {
    init { System.loadLibrary("parem_core") }

    // Touch input and gesture recognition
    // Both sizes count populated doubles, two per point. Compaction writes only the returned prefix.
    external fun gesture(coordinates: DoubleArray, size: Int): Int
    external fun compactStroke(coordinates: DoubleArray, size: Int): Int
    external fun strokeMove(
        startX: Float, startY: Float, anchorX: Float, anchorY: Float, x: Float, y: Float,
        threshold: Float, started: Boolean,
    ): Int
    external fun swipe(
        dx: Float, dy: Float, vx: Float, vy: Float, slop: Float,
        minDistance: Float, minVelocity: Float,
    ): Int
    external fun pullThreshold(before: Float, distance: Float, threshold: Float, released: Boolean): Boolean
    external fun pastSlop(dx: Float, dy: Float, slop: Float): Boolean
    external fun remainingHold(seen: Long, timeout: Long): Long

    // Search and result ordering
    external fun ranks(labels: IntArray, query: IntArray): IntArray
    external fun settingMatch(labels: IntArray, query: IntArray): Int
    external fun contactMatches(ranks: IntArray, order: IntArray, limit: Int): IntArray
    external fun shortcutMatches(ranks: IntArray, order: IntArray, multiToken: Boolean, limit: Int): IntArray
    external fun usageOrder(weights: LongArray): IntArray
    external fun searchHint(newInstall: Boolean, opens: Int, limit: Int): Int

    // Omnibox, conversions and web shortcuts
    // Numeric mode and fallback, then four UTF-16 conversion token boundaries.
    external fun queryPlan(text: String, unicodeSpaces: Boolean, web: Boolean): IntArray
    external fun queryAllowed(
        text: String, unicodeSpaces: Boolean, enabled: Boolean, screenReader: Boolean,
    ): Boolean
    // A parse error in a numeric expression/amount returns NaN.
    external fun evaluate(input: String): Double
    external fun number(text: String): Double
    external fun units(amount: Double, from: String, to: String, result: DoubleArray): String?
    external fun currency(amount: Double, from: Double, to: Double): Double
    external fun currencyCodes(): String
    external fun rateFields(
        text: CharArray, xml: Boolean, unicodeDigits: Boolean, unicodeSpaces: Boolean,
    ): IntArray
    // Action kind, minute of day (or timer seconds), days ahead, first title token.
    external fun action(text: String, today: Int, now: Int): IntArray?
    external fun prefix(text: String): Boolean
    external fun durationText(seconds: Int): String
    external fun historyLines(text: CharArray): IntArray
    external fun historyPush(rows: CharArray, ends: IntArray, limit: Int): IntArray
    external fun webScheme(text: String, newInput: Boolean, digitAfterColon: Boolean): Int
    external fun webTarget(handler: String, focus: Boolean): Int

    // Schedules and focus
    // Schedule records are triples (weekday mask, start minute, end minute).
    external fun windows(text: String): IntArray
    external fun focus(windows: IntArray, day: Int, minute: Int): IntArray
    // Directly evaluate the stored schedule. Pause is capped at the current window for a never-ending run.
    external fun focusRun(text: String, day: Int, minute: Int, pause: Boolean): Int
    external fun focusTimer(end: Long, now: Long): Int
    external fun focusDeadline(now: Long, durationMinutes: Int): Long
    external fun focusRow(active: Boolean, scheduled: Boolean, hasWindows: Boolean): Int
    external fun sunlight(lat: Double, lng: Double, dayOfYear: Int, offsetSeconds: Int): IntArray

    // Launch, app menu and grayscale
    external fun launch(allowed: Boolean, gated: Boolean, hasPause: Boolean, overLimit: Boolean): Int
    external fun menu(
        personal: Boolean, privateApp: Boolean, hidden: Boolean, home: Boolean,
        gated: Boolean, uninstallable: Boolean,
    ): Int
    external fun grayscale(desired: Boolean, applied: Boolean, suppressed: Boolean, isGrey: Boolean): Int
    external fun grayscaleWanted(
        manual: Boolean, onFocus: Boolean, focusActive: Boolean, onLimit: Boolean,
        limitOverride: Boolean, app: Boolean,
    ): Boolean
    external fun grayscaleRow(granted: Boolean, manual: Boolean, onFocus: Boolean, onLimit: Boolean): Int
    external fun pauseTick(elapsed: Long, delaySeconds: Int, nextTick: Boolean): Int
    external fun packageRanges(csv: CharArray): IntArray

    // Screen time
    external fun sessions(start: Long, events: LongArray, size: Int): LongArray
    external fun totals(start: Long, events: LongArray, size: Int): LongArray
    // Replaces the event buffer prefix with one state per package. Returns the new prefix length.
    external fun compactHistory(events: LongArray, size: Int): Int
    // Each day starts with an entry count followed by (package index, milliseconds) pairs.
    external fun weeklyDays(current: LongArray, previous: LongArray, packages: Int, today: Double): LongArray?
    external fun staleReading(now: Long, updated: Long, usage: Boolean, sameDay: Boolean): Boolean
    external fun guardianClocks(
        dayStart: Long, createdWall: Long, createdElapsed: Long, lastWall: Long,
        now: Long, elapsed: Long,
    ): Boolean
    external fun spokenTime(millis: Long, home: Boolean): LongArray
    external fun graphColumn(x: Float, width: Int, padding: Float, count: Int): Int

    // Import and stored entries
    external fun scan(bytes: ByteArray): Int
    external fun preferences(names: ByteArray, metadata: LongArray): IntArray
    external fun csvPairs(raw: CharArray, separator: Char, trim: Boolean): IntArray
    // Integer maps return [key start, key end, value]. Counts use the last '=', limits the first.
    external fun storedNumbers(text: CharArray, limits: Boolean): IntArray
    // Letter mappings return [letter index, colon 1, colon 2, colon 3, end] in UTF-16 units.
    external fun storedLetters(text: CharArray): IntArray
    external fun widgetIds(text: CharArray): IntArray

    // Quiet notifications
    external fun quiet(
        category: String, ongoing: Boolean, clearable: Boolean,
        groupSummary: Boolean, media: Boolean,
    ): Boolean
    external fun posted(
        hasPass: Boolean, passUntil: Long, now: Long, hasMark: Boolean,
        dismissedWhen: Long, postedWhen: Long,
    ): Int
    external fun snoozeLive(at: Long, now: Long, lifetime: Long): Boolean
    external fun keptSnoozes(records: LongArray, now: Long, lifetime: Long): IntArray
    external fun waiting(records: LongArray): IntArray

    // App lists, profiles and picker
    external fun appRows(
        flags: IntArray, installed: LongArray, regular: Boolean, hidden: Boolean,
        privateApps: Boolean, locked: Boolean, now: Long, window: Long,
    ): IntArray
    external fun profileQuery(known: Boolean, privateProfile: Boolean, quiet: Boolean): Int
    external fun privateEntry(
        locked: Boolean, hiddenWhenLocked: Boolean, empty: Boolean, explicitSearch: Boolean,
        termLength: Int, wordLength: Int, prefix: Boolean,
    ): Boolean
    external fun drawerOrder(
        kinds: IntArray, header: Boolean, padding: Boolean, headerFirst: Boolean,
    ): IntArray
    external fun pickerIndex(matches: IntArray, activity: Boolean, user: Boolean): Int
    external fun pickerKeyboard(exploration: Boolean, autoShow: Boolean, hardware: Boolean): Int

    // Home and widget setup
    external fun renderSlots(occupied: IntArray, locked: Boolean): IntArray
    external fun fitSlots(rows: IntArray, capacity: Int): IntArray
    external fun topPadding(bottom: Int, top: Int, gap: Int): Int
    external fun fittingSlots(height: Int, row: Int): Int
    external fun widgetRoom(height: Int, row: Int, rows: Int): Int
    external fun widgetFits(saved: Int, measured: Boolean, room: Int, height: Int): Boolean
    external fun widgetStart(pendingOp: Boolean, pendingResult: Boolean): Boolean
    external fun widgetResult(stage: Int, success: Boolean, checked: Boolean, present: Boolean): Int
    external fun widgetTarget(saved: Boolean, id: Int, legacyIndex: Int): Int
    external fun replaceWidget(ids: IntArray, oldId: Int, newId: Int): IntArray?
    external fun orphanIds(host: IntArray, saved: IntArray, protectPending: Boolean, pending: Int): IntArray

    // Accessibility and hardware input
    external fun accessibilityActions(left: Boolean, right: Boolean): IntArray
    external fun accessibleSwipe(enabled: Boolean, opensApp: Boolean, configured: Boolean): Boolean
    external fun homeKey(menu: Boolean, alphanumeric: Boolean, modifier: Boolean): Int
    external fun lockService(
        enabled: Boolean, bound: Boolean, connected: Boolean, explained: Boolean, admin: Boolean,
    ): Int

    // Display, weather and wallpaper
    external fun einkBrand(brand: String, manufacturer: String): Int
    external fun nightChange(oldNight: Int, newNight: Int, followsSystem: Boolean): Boolean
    external fun visibleLabel(points: IntArray): Boolean
    external fun nearestStep(stored: Float, steps: FloatArray): Int
    external fun effectiveScale(system: Float, step: Float, minimum: Float): Float
    external fun weatherLevel(age: Long): Int
    external fun weatherCoordinate(decimal: String): String
    external fun sample(srcWidth: Int, srcHeight: Int, width: Int, height: Int, pixelBudget: Long): Int
}

/** Preserve the runtime's Unicode digit table where Kotlin used Char.isDigit / toIntOrNull. */
internal fun String.asciiDigits(): String {
    if (none { it > '9' && it.isDigit() }) return this
    return buildString(length) {
        for (c in this@asciiDigits) append(c.digitToIntOrNull()?.digitToChar() ?: c)
    }
}
