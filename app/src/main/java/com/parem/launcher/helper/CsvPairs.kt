package com.parem.launcher.helper

/** The "k<sep>v,k<sep>v" format the widget and usage-cache prefs are stored in. */
object CsvPairs {
    /**
     * Splits [raw] on ',' and each entry on its first [sep]. Entries without a
     * key before the separator are dropped. [trim] strips the spaces around key
     * and value; the usage cache never trimmed, so it passes false.
     */
    fun parse(raw: String, sep: Char, trim: Boolean = true): List<Pair<String, String>> {
        if (raw.isEmpty()) return emptyList()
        // The indices address the original text so even a split surrogate pair survives.
        val bounds = NativeCore.csvPairs(raw.toCharArray(), sep, trim)
        return List(bounds.size / 4) { i ->
            val base = i * 4
            raw.substring(bounds[base], bounds[base + 1]) to
                raw.substring(bounds[base + 2], bounds[base + 3])
        }
    }
}
