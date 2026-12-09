package com.parem.launcher.helper

import java.text.Normalizer

/**
 * Matching logic for the app drawer omnibox. Pure functions, no Android deps.
 *
 * An app label matches a query when any of these hold:
 *  - the raw label contains the query (case-insensitive)
 *  - the normalized label (diacritics and separators stripped) contains the
 *    normalized query, so "clock work" matches "clockwork" and "café" matches "cafe"
 *  - the query (2+ chars) is a prefix of the label's word initials, so
 *    "gm" matches "Google Maps"
 *  - each space-separated query token prefix-matches the label's words in
 */
object SearchMatcher {

    /** Precomputed per-label matching key. Build once per app list. */
    data class LabelKey(val normalized: String, val initials: String, val words: List<String>)

    /** A query normalised once per keystroke instead of once per label it is matched against. */
    class Query(val text: String) {
        internal val key: LabelKey = SearchMatcher.key(text)
    }

    private val DIACRITICS = Regex("\\p{InCombiningDiacriticalMarks}+")
    private val SEPARATORS = Regex("[-_+,.·:&()\\s]+")

    private fun stripDiacritics(s: String): String =
        Normalizer.normalize(s, Normalizer.Form.NFD).replace(DIACRITICS, "")

    fun key(label: String): LabelKey {
        val flat = stripDiacritics(label).lowercase()
        val words = flat.split(SEPARATORS).filter { it.isNotEmpty() }
        return LabelKey(
            normalized = words.joinToString(""),
            initials = words.joinToString("") { it.first().toString() },
            words = words
        )
    }

    // A plain contains hit needs no normalising, as before Query existed
    fun matches(label: String, key: LabelKey, query: String): Boolean =
        label.contains(query, ignoreCase = true) || matches(label, key, Query(query))

    fun matches(label: String, key: LabelKey, query: Query): Boolean {
        if (label.contains(query.text, ignoreCase = true)) return true
        // A query's key is exactly what this used to derive per call: the
        // separator-free form and the words between separators
        val q = query.key.normalized
        if (q.isEmpty()) return true
        if (key.normalized.contains(q)) return true
        if (q.length >= 2 && key.initials.startsWith(q)) return true

        // each query token prefix-matches a label word, in order
        val tokens = query.key.words
        return tokens.size >= 2 && wordsInOrder(tokens, key.words)
    }

    internal fun wordsInOrder(tokens: List<String>, words: List<String>): Boolean {
        var i = 0
        for (token in tokens) {
            while (i < words.size && !words[i].startsWith(token)) i++
            if (i == words.size) return false
            i++
        }
        return true
    }
}
