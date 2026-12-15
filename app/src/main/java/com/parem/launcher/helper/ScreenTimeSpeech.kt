package com.parem.launcher.helper

/**
 * What TalkBack should say for the home screen-time text. "1m" is read as
 * "one metre", so the view gets a spoken form built from these parts.
 */
object ScreenTimeSpeech {

    sealed interface Spoken
    data object UnderAMinute : Spoken
    /** Zero-valued parts are left out, except "0 minutes" when nothing was used. */
    data class Duration(val hours: Long?, val minutes: Long?) : Spoken

    fun of(timeSpentMs: Long): Spoken {
        val (hours, minutes) = NativeCore.spokenTime(timeSpentMs, home = true)
        // Negative parts are omitted. With both omitted, speak the special sub-minute phrase.
        if (hours < 0 && minutes < 0) return UnderAMinute
        return Duration(hours.takeIf { it >= 0 }, minutes.takeIf { it >= 0 })
    }
}
