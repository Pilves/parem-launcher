package com.parem.launcher.helper

object SearchHints {
    const val MAX_OPENS = 20
    fun showGuidance(newInstall: Boolean, opens: Int): Boolean =
        NativeCore.searchHint(newInstall, opens, MAX_OPENS) == 1

    // Blank once used up: the examples teach the search field, and then they are noise.
    fun forOpen(opens: Int, hints: Array<String>): String =
        if (NativeCore.searchHint(false, opens, MAX_OPENS) < 0) "" else hints[opens % hints.size]
}
