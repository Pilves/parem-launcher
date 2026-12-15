package com.parem.launcher.helper

/** Rebuild the preference maps from UTF-16 offsets into the original text. */
internal object StoredEntries {
    fun widgetIds(raw: String): MutableList<Int> =
        if (raw.isEmpty()) mutableListOf() else NativeCore.widgetIds(raw.asciiDigits().toCharArray()).toMutableList()

    fun counts(raw: String): MutableMap<String, Int> = numbers(raw, limits = false)

    fun limits(raw: String): Map<String, Int> = numbers(raw, limits = true)

    private fun numbers(raw: String, limits: Boolean): MutableMap<String, Int> {
        if (raw.isEmpty()) return mutableMapOf()
        // Digit normalization preserves code-unit positions. A digit inside
        // a package name is kept verbatim by slicing the original string.
        val records = NativeCore.storedNumbers(raw.asciiDigits().toCharArray(), limits)
        val result = linkedMapOf<String, Int>()
        for (i in records.indices step 3) {
            result[raw.substring(records[i], records[i + 1])] = records[i + 2]
        }
        return result
    }

    fun letters(raw: String): Map<Char, Triple<String, String, String>> {
        if (raw.isEmpty()) return emptyMap()
        val records = NativeCore.storedLetters(raw.toCharArray())
        return buildMap {
            for (i in records.indices step 5) {
                val letter = raw[records[i]].uppercaseChar()
                put(letter, Triple(
                    raw.substring(records[i + 1] + 1, records[i + 2]),
                    raw.substring(records[i + 2] + 1, records[i + 3]),
                    raw.substring(records[i + 3] + 1, records[i + 4]),
                ))
            }
        }
    }
}
