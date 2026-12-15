package com.parem.launcher.helper

/**
 * Finds the settings row a drawer query names. Pure, no Android
 * deps: [Row.anchor] is an opaque view id the settings screen scrolls to.
 */
object SettingsSearch {

    data class Row(val title: String, val anchor: Int, val aliases: List<String> = emptyList()) {
        // Keyed once per row instead of on every keystroke; outside the
        // constructor, so equality and copy() are unchanged
        internal val keys: List<SearchMatcher.LabelKey> by lazy { (listOf(title) + aliases).map(SearchMatcher::key) }
    }

    // Shorter queries are mostly the start of an app name; a settings tip on
    // every two-letter prefix would be noise.
    const val MIN_QUERY_LENGTH = 3

    /**
     * The best row for [query], or null. A title that starts with the query
     * beats one where the query's words prefix-match the title's words in
     * order ("keyboard" → "Auto-show keyboard"); ties keep [rows] order.
     */
    fun match(query: String, rows: List<Row>): Row? {
        val prepared = SearchMatcher.Query(query)
        if (prepared.key.normalized.length < MIN_QUERY_LENGTH || rows.isEmpty()) return null
        val index = (rows as? SearchMatcher.Indexed)?.index ?: SearchMatcher.Index(keys(rows))
        var position = index.settingMatch(prepared)
        if (position < 0) return null
        for (row in rows) {
            if (position < row.keys.size) return row
            position -= row.keys.size
        }
        return null
    }

    private fun keys(rows: List<Row>) = rows.flatMap { it.keys }

    // Leave title and alias normalization deferred until a query reaches the minimum length.
    internal fun prepared(rows: List<Row>): List<Row> =
        SearchMatcher.Indexed(rows, lazy { SearchMatcher.Index(keys(rows)) })

    /** Precompute the same title/alias keys used by match for the auto-launch guard. */
    fun prefixKeys(rows: List<Row>): List<SearchMatcher.LabelKey> =
        keys(rows).let { SearchMatcher.Indexed(it, it) }

    /** Protect even short queries without changing the minimum length of visible suggestions. */
    fun isPrefix(query: String, keys: List<SearchMatcher.LabelKey>): Boolean =
        !query.startsWith(" ") && isPrefix(SearchMatcher.Query(query), keys)

    private fun isPrefix(prepared: SearchMatcher.Query, keys: List<SearchMatcher.LabelKey>): Boolean {
        if (prepared.key.normalized.isEmpty() || keys.isEmpty()) return false
        val index = (keys as? SearchMatcher.Indexed)?.index ?: SearchMatcher.Index(keys)
        return index.settingMatch(prepared) >= 0
    }

    /** Settings prefixes yield to a matching app's own label or word prefix. */
    fun holdsAutoLaunch(query: String, appLabel: String, keys: List<SearchMatcher.LabelKey>): Boolean {
        if (query.startsWith(" ")) return false
        val prepared = SearchMatcher.Query(query)
        if (!isPrefix(prepared, keys)) return false
        // Only a label prefix (0) or whole-query word prefix (1) beats a setting.
        val app = SearchMatcher.Index(listOf(SearchMatcher.key(appLabel)))
        return app.ranks(prepared).single() !in 0..1
    }
}
