package com.parem.launcher.helper

import java.text.Normalizer

/** Keep Android's Unicode normalization and case folding. Rust ranks a whole snapshot at a time. */
object SearchMatcher {
    data class LabelKey(val text: String, val normalized: String, val words: List<String>) {
        internal val ascii = text.all { it.code < 128 }
        val initials get() = words.joinToString("") { it.first().toString() }
    }

    class Query(val text: String) {
        internal val key = SearchMatcher.key(text)
        internal val packed = pack(listOf(key))
    }

    private val DIACRITICS = Regex("\\p{InCombiningDiacriticalMarks}+")
    private val SEPARATORS = Regex("[-_+,.·:&()\\s]+")

    fun key(label: String): LabelKey {
        val flat = Normalizer.normalize(label, Normalizer.Form.NFD).replace(DIACRITICS, "").lowercase()
        val words = flat.split(SEPARATORS).filter { it.isNotEmpty() }
        return LabelKey(label, words.joinToString(""), words)
    }

    // Lengths preserve embedded NUL, lone surrogates, and Kotlin's UTF-16 word initials.
    private fun pack(keys: List<LabelKey>): IntArray {
        val data = IntArray(keys.sumOf { 2 + it.words.size + it.normalized.length })
        var i = 0
        for (key in keys) {
            data[i++] = key.normalized.length
            data[i++] = key.words.size
            for (word in key.words) data[i++] = word.length
            for (c in key.normalized) data[i++] = c.code
        }
        return data
    }

    private val NO_ORDER = IntArray(0)

    /** One rank per key. Contacts and shortcuts also freeze Android's tie order once per snapshot. */
    internal class Index(private val keys: List<LabelKey>, val displayOrder: IntArray = NO_ORDER) {
        private val data = pack(keys)

        fun settingMatch(query: Query) = NativeCore.settingMatch(data, query.packed)

        fun ranks(query: Query): IntArray {
            if (keys.isEmpty()) return IntArray(0)
            val hits = NativeCore.ranks(data, query.packed)
            check(hits.size == keys.size)
            // A raw ASCII hit implies a normalized hit. Unicode ignoreCase can
            // still match when lowercase() differs, e.g. final sigma or dotless i.
            val rawMayMatchAscii = !query.key.ascii &&
                query.text.all { it.code < 128 || it.uppercaseChar().lowercaseChar().code < 128 }
            for (i in hits.indices) {
                val key = keys[i]
                if (hits[i] < 0 && (!key.ascii || rawMayMatchAscii) &&
                    key.text.contains(query.text, ignoreCase = true)) hits[i] = 2
            }
            return hits
        }
    }

    /** An index lives exactly as long as the immutable list it describes. */
    internal class Indexed<T>(private val rows: List<T>, index: Lazy<Index>) : AbstractList<T>(), RandomAccess {
        constructor(rows: List<T>, keys: List<LabelKey>) : this(rows, lazyOf(Index(keys)))
        val index by index
        override val size get() = rows.size
        override fun get(index: Int) = rows[index]
    }

    fun matches(label: String, key: LabelKey, query: String): Boolean =
        label.contains(query, ignoreCase = true) || matches(label, key, Query(query))

    fun matches(label: String, key: LabelKey, query: Query): Boolean =
        label.contains(query.text, ignoreCase = true) || Index(listOf(key)).ranks(query)[0] >= 0
}
