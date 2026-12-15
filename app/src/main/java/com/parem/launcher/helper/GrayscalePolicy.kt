package com.parem.launcher.helper

/**
 * Pure rules for system grayscale (the Secure-settings daltonizer). Parem only
 * ever undoes what it did itself: it saves the user's colour-correction state
 * before writing, restores it exactly, and backs off for good when the user
 * changes colour correction behind its back.
 */
object GrayscalePolicy {

    /** The daltonizer as the system reports it. Monochromacy is mode 0. */
    data class State(val enabled: Boolean, val mode: Int) {
        val isGrey get() = enabled && mode == MODE_MONOCHROMACY
    }

    const val MODE_MONOCHROMACY = 0
    val GREY = State(enabled = true, mode = MODE_MONOCHROMACY)

    // policy.rs returns these ordinals from grayscale().
    enum class Action {
        /** Save the current state, write grey, mark applied. */
        APPLY_AND_SAVE,
        /** Write the saved state back exactly, clear applied and saved. */
        RESTORE,
        /** The user changed colour correction: forget applied/saved/manual, suppress, write nothing. */
        USER_OVERRIDE,
        /** The trigger that was suppressed has ended; the next one may apply again. */
        CLEAR_SUPPRESSION,
        NONE,
    }

    fun desired(manual: Boolean, onFocus: Boolean, focusActive: Boolean, onLimit: Boolean, limitOverride: Boolean, appForeground: Boolean): Boolean {
        // Reconciliation also runs at startup with no grayscale features enabled.
        if (!manual && !onFocus && !onLimit && !appForeground) return false
        return NativeCore.grayscaleWanted(manual, onFocus, focusActive, onLimit, limitOverride, appForeground)
    }

    /** Per-app marks, stored as a CSV of package names like the mindful-pause list. */
    fun isMarked(csv: String?, pkg: String): Boolean = !csv.isNullOrEmpty() && pkg in MindfulPause.parse(csv)

    /** While the screen is off, only the next screen broadcast resumes the watch. */
    fun watchTickMs(interactive: Boolean): Long? = if (interactive) 1_000L else null

    fun toggle(csv: String?, pkg: String): String {
        val marked = MindfulPause.parse(csv)
        return MindfulPause.serialize(if (pkg in marked) marked - pkg else marked + pkg)
    }

    fun plan(desired: Boolean, applied: Boolean, suppressed: Boolean, current: State): Action {
        // Avoid loading the library on the startup path when the feature is idle.
        if (!desired && !applied && !suppressed) return Action.NONE
        return Action.entries[NativeCore.grayscale(desired, applied, suppressed, current.isGrey)]
    }
}
