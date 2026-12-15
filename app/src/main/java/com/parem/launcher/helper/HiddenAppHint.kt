package com.parem.launcher.helper

/**
 * Whether the launch drawer's empty result should offer the hidden-apps list.
 * Android-free so the gating is testable on the JVM.
 */
object HiddenAppHint {

    /** A hidden app's label, keyed once per load instead of on every keystroke. */
    class Label(val text: String) {
        internal val key: SearchMatcher.LabelKey = SearchMatcher.key(text)
    }

    /** Fail closed until hidden labels are loaded; never rely on an asynchronous tip for privacy. */
    fun canSearchWeb(query: String, hiddenLabels: List<Label>?): Boolean =
        hiddenLabels != null && !show(query, privateSpaceLocked = false, hiddenLabels = hiddenLabels)

    /**
     * For a [query] that found no visible row: true when it would match a
     * hidden app's label. The hint never says which app, and while Private Space is locked
     * it is skipped entirely so an empty result stays indistinguishable from a
     * locked one.
     */
    fun show(query: String, privateSpaceLocked: Boolean, hiddenLabels: List<Label>): Boolean {
        if (query.isBlank() || privateSpaceLocked) return false
        val index = (hiddenLabels as? SearchMatcher.Indexed)?.index ?: SearchMatcher.Index(hiddenLabels.map { it.key })
        return index.ranks(SearchMatcher.Query(query)).any { it >= 0 }
    }
}

/** Keeps an older asynchronous hidden-app query from authorizing a web search. */
class HiddenLabelLoad {
    private var generation = 0L
    private var keys: Set<String> = emptySet()
    private var stamp = 0L
    var labels: List<HiddenAppHint.Label>? = null
        private set

    fun begin(hiddenKeys: Set<String>, packageStamp: Long = 0L): Long {
        keys = hiddenKeys.toSet()
        stamp = packageStamp
        labels = if (keys.isEmpty()) emptyList() else null
        return ++generation
    }

    fun isCurrent(token: Long): Boolean = token == generation

    fun isStale(currentKeys: Set<String>, packageStamp: Long): Boolean =
        currentKeys != keys || packageStamp != stamp

    fun labelsFor(currentKeys: Set<String>, packageStamp: Long): List<HiddenAppHint.Label>? =
        if (currentKeys.isEmpty()) emptyList() else if (isStale(currentKeys, packageStamp)) null else labels

    fun complete(token: Long, currentKeys: Set<String>, result: List<String>?, packageStamp: Long = 0L) {
        if (!isCurrent(token) || isStale(currentKeys, packageStamp)) return
        labels = result?.map { HiddenAppHint.Label(it) }?.let { rows ->
            SearchMatcher.Indexed(rows, rows.map { it.key })
        }
    }
}
