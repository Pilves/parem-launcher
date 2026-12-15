package com.parem.launcher.helper

/**
 * Android-free rule for a web open (website shortcut, omnibox search, search
 * gesture): focus, the limit and the pause are checked against the app that
 * receives the intent when that app is known.
 */
object WebLaunchTarget {

    /** The resolver's answer when no default handler is set: the system chooser. */
    const val CHOOSER = "android"

    /**
     * The package to gate and pin the intent on, "" when there is no single app
     * to gate, or null when focus blocks the open. A default handler is used as
     * is. Without one the system chooser shows and nothing is gated — the
     * receiver is unknown, an accepted gap — unless focus is active ([allowed]
     * non-null): then the first allowed [candidates] entry stands in for the
     * chooser so a blocked browser is never offered. If no candidate is known,
     * block rather than open an unpinned intent under focus.
     */
    fun target(handler: String?, candidates: List<String>, allowed: ((String) -> Boolean)?): String? {
        return when (NativeCore.webTarget(handler.orEmpty(), allowed != null)) {
            0 -> ""
            1 -> handler?.takeIf { allowed?.invoke(it) != false }
            2 -> candidates.firstOrNull(allowed ?: return null)
            else -> null
        }
    }
}
