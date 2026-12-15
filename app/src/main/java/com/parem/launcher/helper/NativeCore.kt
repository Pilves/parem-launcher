package com.parem.launcher.helper

/** The only JNI boundary. Types and exported names match src/main/rust/src/lib.rs. */
internal object NativeCore {
    init { System.loadLibrary("parem_core") }

    external fun gesture(coordinates: DoubleArray): Int
    external fun ranks(labels: IntArray, query: IntArray, settings: Boolean): IntArray
    external fun usageOrder(weights: LongArray): IntArray

    external fun numeric(input: String, unicodeSpaces: Boolean): Int
    // A parse error in a numeric expression/amount returns NaN.
    external fun evaluate(input: String): Double
    external fun number(text: String): Double
    external fun units(amount: Double, from: String, to: String, result: DoubleArray): String?
    external fun currency(amount: Double, from: Double, to: Double): Double

    // Action kind, minute of day (or timer seconds), days ahead, first title token.
    external fun action(text: String, today: Int, now: Int): IntArray?
    external fun prefix(text: String): Boolean

    // Schedule records are triples (weekday mask, start minute, end minute).
    external fun windows(text: String): IntArray
    external fun focus(windows: IntArray, day: Int, minute: Int): IntArray
    external fun sunlight(lat: Double, lng: Double, dayOfYear: Int, offsetSeconds: Int): IntArray

    external fun sessions(start: Long, events: LongArray, size: Int): LongArray
    external fun totals(start: Long, events: LongArray, size: Int): LongArray
    // Replaces the event buffer prefix with one state per package. Returns the new prefix length.
    external fun compactHistory(events: LongArray, size: Int): Int
    external fun weekly(current: LongArray, previous: LongArray, lastDays: Int, today: Double): LongArray?
    external fun scan(bytes: ByteArray): Int
    external fun sample(srcWidth: Int, srcHeight: Int, width: Int, height: Int, pixelBudget: Long): Int

    external fun swipe(dx: Float, dy: Float, vx: Float, vy: Float, slop: Float, minDistance: Float, minVelocity: Float): Int
    external fun grayscale(desired: Boolean, applied: Boolean, suppressed: Boolean, isGrey: Boolean): Int
    external fun menu(personal: Boolean, privateApp: Boolean, hidden: Boolean, home: Boolean, gated: Boolean, uninstallable: Boolean): Int
    external fun launch(allowed: Boolean, gated: Boolean, hasPause: Boolean, overLimit: Boolean): Int
    external fun quiet(exemptCategory: Boolean, ongoing: Boolean, clearable: Boolean, groupSummary: Boolean, media: Boolean): Boolean
    external fun posted(hasPass: Boolean, passUntil: Long, now: Long, hasMark: Boolean, dismissedWhen: Long, postedWhen: Long): Int
}

/** Preserve the runtime's Unicode digit table where Kotlin used Char.isDigit / toIntOrNull. */
internal fun String.asciiDigits(): String {
    if (none { it > '9' && it.isDigit() }) return this
    return buildString(length) {
        for (c in this@asciiDigits) append(c.digitToIntOrNull()?.digitToChar() ?: c)
    }
}
