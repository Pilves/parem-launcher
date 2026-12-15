package com.parem.launcher.helper

import java.text.Collator

/** Keeps selected entries visible while filtering the other choices. */
object AppPickerSections {
    class Entry(val id: String, val label: String) {
        internal val searchKey by lazy { SearchMatcher.key(label) }
    }

    data class Visible(val selected: List<Entry>, val remaining: List<Entry>)

    fun ordered(entries: List<Entry>): List<Entry> = Collator.getInstance().let { collator ->
        val ordered = entries.distinctBy { it.id }.sortedWith { a, b ->
            collator.compare(a.label, b.label).takeIf { it != 0 } ?: a.id.compareTo(b.id)
        }
        SearchMatcher.Indexed(ordered, lazy { SearchMatcher.Index(ordered.map { it.searchKey }) })
    }

    fun visible(entries: List<Entry>, selected: Set<String>, query: String): Visible {
        val ranks = if (query.isBlank()) null else {
            val index = (entries as? SearchMatcher.Indexed)?.index ?: SearchMatcher.Index(entries.map { it.searchKey })
            index.ranks(SearchMatcher.Query(query))
        }
        val picked = mutableListOf<Entry>()
        val remaining = mutableListOf<Entry>()
        entries.forEachIndexed { i, entry ->
            if (entry.id in selected) picked.add(entry)
            else if (ranks == null || ranks[i] >= 0) remaining.add(entry)
        }
        return Visible(picked, remaining)
    }
}
