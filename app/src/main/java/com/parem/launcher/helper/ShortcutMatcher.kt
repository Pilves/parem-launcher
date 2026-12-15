package com.parem.launcher.helper

/**
 * Matches app shortcuts (LauncherApps manifest/dynamic/pinned) against the
 * drawer query. Android-free so it is testable on the JVM.
 *
 * A shortcut is matched on its own label; the app label only joins in for a
 * multi-word query ("maps home"), so a single word never matches across the
 * boundary ("sho" is not "Maps Home"). A query that matches the app label
 * alone stays an app search and lists none of that app's shortcuts.
 */
object ShortcutMatcher {

    /** What the system returns, and the only thing that is cached. */
    data class Raw(val packageName: String, val userKey: String, val id: String, val shortLabel: String, val rank: Int) {
        val appKey: String get() = appKey(packageName, userKey)
    }

    data class Entry(
        val raw: Raw,
        val appLabel: String,
        val appKey: SearchMatcher.LabelKey,
        val shortKey: SearchMatcher.LabelKey,
        val combinedKey: SearchMatcher.LabelKey,
    )

    private const val MIN_QUERY = 3

    fun appKey(packageName: String, userKey: String) = AppListRebuilder.hiddenKey(packageName, userKey)

    /**
     * Joins [raw] with the drawer's displayed (renamed) labels, keyed by
     * [appKey]. A shortcut whose app isn't listed (hidden, locked private,
     * other user) is dropped.
     */
    fun entries(raw: List<Raw>, appLabels: Map<String, String>): List<Entry> {
        val entries = raw.mapNotNull { r ->
            val appLabel = appLabels[r.appKey] ?: return@mapNotNull null
            Entry(r, appLabel, SearchMatcher.key(appLabel), SearchMatcher.key(r.shortLabel), SearchMatcher.key("$appLabel ${r.shortLabel}"))
        }
        // Defer packing the three keys per shortcut until a filter can use them.
        return SearchMatcher.Indexed(entries, lazy { SearchMatcher.Index(keys(entries)) })
    }

    private fun keys(entries: List<Entry>) = entries.flatMap { listOf(it.shortKey, it.combinedKey, it.appKey) }

    fun filter(entries: List<Entry>, query: String, limit: Int = 5): List<Entry> {
        val prepared = SearchMatcher.Query(query)
        if (prepared.key.normalized.length < MIN_QUERY || entries.isEmpty()) return emptyList()
        val multiToken = prepared.key.words.size >= 2
        val index = (entries as? SearchMatcher.Indexed)?.index ?: SearchMatcher.Index(keys(entries))
        val ranks = index.ranks(prepared)
        return entries.asSequence()
            .filterIndexed { i, _ ->
                // Per shortcut: its own text, the combined label, and the parent veto.
                val base = i * 3
                (ranks[base] >= 0 || (multiToken && ranks[base + 1] >= 0)) && ranks[base + 2] < 0
            }
            .sortedWith(compareBy<Entry, String>(String.CASE_INSENSITIVE_ORDER) { it.appLabel }.thenBy { it.raw.rank })
            .take(limit)
            .toList()
    }
}
