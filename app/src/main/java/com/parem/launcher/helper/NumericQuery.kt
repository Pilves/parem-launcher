package com.parem.launcher.helper

/** The discriminants match math.rs. Loose conversion shapes also block auto-launch. */
internal enum class NumericQuery {
    NONE, PARTIAL, EXPRESSION, DIAL, UNIT, CURRENCY;

    enum class Fallback { SEARCH, WEB, ACTION }

    class Plan(trimmed: String, web: Boolean = false) {
        private val fields: IntArray = NativeCore.queryPlan(QueryAlphabet.amount(trimmed), QueryAlphabet.unicodeSpaces, web)
        val mode: NumericQuery = NumericQuery.entries[fields[0]]
        val fallback: Fallback = Fallback.entries[fields[1]]
        val amount: UnitConverter.Amount? = if (mode == UNIT || mode == CURRENCY) UnitConverter.Amount(
            trimmed.substring(0, fields[2]),
            trimmed.substring(fields[3], fields[4]),
            trimmed.substring(fields[5]),
            mode == CURRENCY,
        ) else null
    }

    companion object {
        fun classify(trimmed: String): NumericQuery = Plan(trimmed).mode
    }
}

/**
 * Android and the host JVM use different regex character tables. Keep the
 * platform's character classes while the grammar operates on a same-length
 * view. All returned spans are applied to the original UTF-16 string.
 */
internal object QueryAlphabet {
    private val digit = Regex("\\d")
    private val space = Regex("\\s")
    private val anyLetter = Regex("\\p{L}")
    private val letter = Regex("[a-zA-Z]", RegexOption.IGNORE_CASE)
    private val connector = Regex("(?<=\\s)in(?=\\s)", RegexOption.IGNORE_CASE)
    private val nonAscii = Regex("[^\\x00-\\x7f]")
    private val nonAsciiDigit = Regex("(?![0-9])\\d")
    val unicodeSpaces = space.matches("\u00a0")
    val unicodeDigits = digit.matches("１")

    fun amount(text: String): String {
        val first = text.firstOrNull() ?: return text
        // Numerics containing no letters must keep the original distinction
        // between a literal space (dial) and other whitespace (expression).
        if (first.isLetter() || text.none { it.code >= 128 } || !anyLetter.containsMatchIn(text)) return text
        val words = nonAscii.replace(text) { match ->
            val c = match.value
            when {
                digit.matches(c) -> "0".repeat(c.length)
                space.matches(c) -> " "
                letter.matches(c) -> c
                else -> "?".repeat(c.length)
            }
        }
        return connector.replace(words, "in")
    }

    fun rateText(text: String): CharArray {
        if (!unicodeDigits || text.none { it.code >= 128 }) return text.toCharArray()
        // Leave [0-9.] in XML rates ASCII-only. Dates use the runtime's \\d.
        return nonAsciiDigit.replace(text) { if (it.value.length == 1) "\u0660" else "\uD835\uDFCE" }.toCharArray()
    }

    fun portText(text: String, colon: Int): String {
        if (!unicodeDigits || text.none { it.code >= 128 }) return text
        // The scheme itself accepts ASCII only, even on a Unicode regex runtime.
        return text.substring(0, colon + 1) + nonAsciiDigit.replace(text.substring(colon + 1), "0")
    }
}
