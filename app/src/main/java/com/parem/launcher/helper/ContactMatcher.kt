package com.parem.launcher.helper

/**
 * Matching and ranking for omnibox contact search. Pure functions, no Android
 * deps (the actual provider query lives in [ContactSearchManager]).
 *
 * Name matching reuses [SearchMatcher] so contacts behave like app labels
 * (diacritics-insensitive, initials, word-prefix tokens). On top of that this
 * adds a query gate (so the omnibox doesn't surface contacts for numbers,
 * operators, or one-character fragments) and a rank that floats whole-name and
 * word-prefix matches above looser initials/substring hits.
 */
object ContactMatcher {

    data class Contact(val name: String, val number: String) {
        // Computed eagerly so the cost lands at load time (Dispatchers.IO in
        // ContactSearchManager) — matching runs per keystroke on the main
        // thread and must not re-normalize or re-lowercase every contact's name there.
        val searchKey: SearchMatcher.LabelKey = SearchMatcher.key(name)
        internal val sortName: String = name.lowercase()
    }

    private val LETTER = Regex("\\p{L}")

    /**
     * A query is worth searching contacts for only when it has 2+ characters and
     * at least one letter. This keeps pure numbers (dial), operators (calc), and
     * single-key fragments from ever surfacing a contact.
     */
    fun looksLikeContactQuery(query: String): Boolean {
        val q = query.trim()
        return q.length >= 2 && LETTER.containsMatchIn(q)
    }

    /** Contacts whose name matches [query], best matches first, capped at [limit]. */
    fun match(query: String, contacts: List<Contact>, limit: Int = 5): List<Contact> =
        matches(query, contacts, limit).map { contacts[it] }

    /** The omnibox needs just the first hit. Keep the earliest equal contact
     * as the stable sort does, without building a list of pairs per keystroke. */
    fun best(query: String, contacts: List<Contact>): Contact? =
        matches(query, contacts, limit = 1).firstOrNull()?.let { contacts[it] }

    /** Build the searchable snapshot alongside the provider query, off the main thread. */
    internal fun prepared(contacts: List<Contact>): List<Contact> =
        SearchMatcher.Indexed(contacts, lazyOf(index(contacts)))

    // Keep provider order for duplicate names. Phone numbers never enter the index.
    private fun index(contacts: List<Contact>) = SearchMatcher.Index(
        contacts.map { it.searchKey },
        contacts.indices.sortedBy { contacts[it].sortName }.toIntArray(),
    )

    private fun matches(query: String, contacts: List<Contact>, limit: Int): IntArray {
        require(limit >= 0)
        if (limit == 0 || contacts.isEmpty() || !looksLikeContactQuery(query)) return IntArray(0)
        val index = (contacts as? SearchMatcher.Indexed)?.index ?: index(contacts)
        return NativeCore.contactMatches(index.ranks(SearchMatcher.Query(query.trim())), index.displayOrder, limit)
    }
}
