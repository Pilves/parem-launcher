package com.parem.launcher.helper

/**
 * Value labels for the wellbeing settings rows. "Off" must never hide an armed
 * feature (a focus schedule, automatic grayscale) or a missing permission that
 * silently disables one (app limits without usage access).
 */
object WellbeingRowState {

    // The focus and grayscale decisions in wellbeing.rs return these ordinals.
    enum class Row { OFF, ON, SCHEDULED, AUTOMATIC, SET_UP, CONFIGURE, NEEDS_ACCESS }

    fun focus(active: Boolean, scheduleEnabled: Boolean, hasWindows: Boolean): Row =
        Row.entries[NativeCore.focusRow(active, scheduleEnabled, hasWindows)]

    fun grayscale(granted: Boolean, manual: Boolean, onFocus: Boolean, onLimit: Boolean): Row =
        Row.entries[NativeCore.grayscaleRow(granted, manual, onFocus, onLimit)]

    /** Limits count time through usage access; without it no limit can ever fire. */
    fun appLimits(usageAccess: Boolean): Row =
        if (usageAccess) Row.CONFIGURE else Row.NEEDS_ACCESS
}
