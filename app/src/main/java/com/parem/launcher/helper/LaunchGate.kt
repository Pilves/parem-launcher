package com.parem.launcher.helper

/** Shared decision for app and resolved-intent launches. */
object LaunchGate {
    enum class Decision { BLOCK, OPEN, LIMIT_WARNING, PAUSE }

    /** Explicit intents identify their receiver without package-visibility queries. */
    fun knownTarget(componentPackage: String?, intentPackage: String?): String? =
        componentPackage?.takeIf { it.isNotBlank() } ?: intentPackage?.takeIf { it.isNotBlank() }

    /**
     * The limit a launch is measured against. Usage is readable only for Parem's own
     * profile, so a copy in a work profile or Private Space keeps its pause but
     * gets no limit check, rather than one measured against the wrong copy's usage.
     */
    fun measuredLimit(limitMinutes: Int?, ownProfile: Boolean): Int? = limitMinutes?.takeIf { ownProfile }

    /** [allowed] is the authoritative current Focus check; never combine separate snapshots. */
    fun decide(allowed: Boolean, gated: Boolean, hasPause: Boolean, overLimit: Boolean): Decision = when {
        !allowed -> Decision.BLOCK
        !gated -> Decision.OPEN
        hasPause -> Decision.PAUSE
        overLimit -> Decision.LIMIT_WARNING
        else -> Decision.OPEN
    }
}
