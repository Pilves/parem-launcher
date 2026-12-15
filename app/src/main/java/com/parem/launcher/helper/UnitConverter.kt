package com.parem.launcher.helper

/**
 * Tiny unit-conversion parser behind the app drawer omnibox, mirroring
 * ExpressionEvaluator's shape: a cheap shape check (looksLikeConversion) gates
 * a full parse + unit lookup (convert) that returns null on any failure —
 * unknown units, mismatched categories, bad numbers — so unrecognized input
 * (app names, plain words) degrades to a normal search instead of a false
 * positive or a crash.
 *
 * Supports "5 km in mi", "100 f to c", "5km in mi", "5 km to miles", "100f c".
 * Categories: length, mass, temperature, volume, speed, data size.
 */
object UnitConverter {

    data class Result(val value: Double, val symbol: String) {
        // ExpressionEvaluator.format's %.6f rounds anything below 1e-6 to a flat
        // "0", which would show e.g. "1 b to gb" as exactly 0 — use scientific
        // notation for tiny nonzero results instead.
        fun format(): String {
            val number =
                if (value != 0.0 && kotlin.math.abs(value) < 1e-6) String.format(java.util.Locale.ROOT, "%.3e", value)
                else ExpressionEvaluator.format(value)
            return "$number $symbol"
        }
    }

    // number, source-unit word, optional "to"/"in" connector, target-unit word.
    // Letters-only unit tokens keep this disjoint from the calculator (digits/
    // operators only) and the dial matcher (digits/spaces only) — a string
    // needs a letter unit on both sides to even reach unit lookup below.
    private val CONVERSION_REGEX = Regex(
        "^([+-]?\\d+(?:[.,]\\d+)?)\\s*([a-zA-Z]+)\\s+(?:(?:to|in)\\s+)?([a-zA-Z]+)$",
        RegexOption.IGNORE_CASE
    )

    internal class Amount(val text: String, val from: String, val to: String) {
        // Shape checks need no value. Units and currency share a single parse.
        val value: Double? by lazy(LazyThreadSafetyMode.NONE) { TypedNumber.parse(text) }
    }

    // Currency codes are a subset of this grammar. Match the user's input only
    // once, keeping the runtime's Unicode digit, whitespace and case tables.
    internal fun parse(trimmed: String): Amount? {
        val match = CONVERSION_REGEX.matchEntire(trimmed) ?: return null
        val (text, from, to) = match.destructured
        return Amount(text, from, to)
    }

    fun looksLikeConversion(input: String): Boolean = parse(input.trim()) != null

    fun convert(input: String): Result? = parse(input.trim())?.let { convert(it) }

    internal fun convert(query: Amount): Result? {
        val amount = query.value ?: return null
        val value = DoubleArray(1)
        val symbol = NativeCore.units(amount, query.from, query.to, value) ?: return null
        return Result(value[0], symbol)
    }
}
