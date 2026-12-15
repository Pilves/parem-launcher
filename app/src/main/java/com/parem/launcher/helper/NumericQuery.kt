package com.parem.launcher.helper

/** Matches math.rs. A partial phone number or sum still holds auto-launch. */
internal enum class NumericQuery {
    NONE, PARTIAL, EXPRESSION, DIAL;

    companion object {
        // Android's and the host JVM's regexes can differ on Unicode whitespace.
        private val unicodeSpaces = Regex("\\s").matches("\u00a0")

        fun classify(trimmed: String): NumericQuery {
            val first = trimmed.firstOrNull() ?: return NONE
            if (first.isLetter()) return NONE
            return entries[NativeCore.numeric(trimmed, unicodeSpaces)]
        }
    }
}
