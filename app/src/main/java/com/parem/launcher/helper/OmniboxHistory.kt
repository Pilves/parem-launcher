package com.parem.launcher.helper

/**
 * Opt-in omnibox history: the most recent drawer launches and
 * submitted queries, newest first, shown while the search field is empty.
 * Android-free; storage lives in Prefs (a device-only file, outside both the
 * settings export and cloud backup).
 */
object OmniboxHistory {

    const val MAX_ENTRIES = 5

    sealed interface Entry {
        /** [key] is "package|user", the same shape as hidden-app entries. */
        data class App(val key: String) : Entry
        /** Kept as typed (a leading space means web search), minus trailing blanks. */
        data class Query(val text: String) : Entry
    }

    fun decode(raw: String): List<Entry> {
        if (raw.isEmpty()) return emptyList()
        val spans = NativeCore.historyLines(raw.toCharArray())
        return List(spans.size / 2) { row ->
            val start = spans[row * 2]
            val text = raw.substring(start + 2, spans[row * 2 + 1])
            if (raw[start] == 'a') Entry.App(text) else Entry.Query(text)
        }
    }

    fun encode(entries: List<Entry>): String = entries.joinToString("\n") {
        when (it) {
            is Entry.App -> "a:${it.key}"
            is Entry.Query -> "q:${it.text}"
        }
    }

    /** Moves [entry] to the front (dropping its older copy) and caps the list. */
    fun push(entries: List<Entry>, entry: Entry, max: Int = MAX_ENTRIES): List<Entry> {
        // A type tag and end offset per candidate keep every UTF-16 code unit
        // intact, even before the new query's pasted newlines are flattened.
        val ends = IntArray(entries.size + 1)
        val rows = buildString {
            fun row(value: Entry, index: Int) {
                when (value) {
                    is Entry.App -> append('a').append(value.key)
                    is Entry.Query -> append('q').append(value.text)
                }
                ends[index] = length
            }
            row(entry, 0)
            entries.forEachIndexed { i, previous -> row(previous, i + 1) }
        }
        val order = NativeCore.historyPush(rows.toCharArray(), ends, max)
        if (order.isEmpty()) return entries
        require(max >= 0)
        if (max == 0) return emptyList()
        val clean = when (entry) {
            is Entry.App -> entry
            is Entry.Query -> Entry.Query(entry.text.take(order[0]).replace('\n', ' '))
        }
        return List(order.size) { i -> if (i == 0) clean else entries[order[i]] }
    }
}
