package com.parem.launcher.helper

import java.time.LocalDateTime
import java.util.Locale

sealed interface QuickAction {
    data class Alarm(val hour: Int, val minute: Int, val label: String?) : QuickAction
    data class Timer(val seconds: Int, val label: String?) : QuickAction
    data class Event(val start: LocalDateTime, val allDay: Boolean, val title: String) : QuickAction
}

/**
 * Omnibox quick actions: "alarm 7:30", "timer 10m", "event friday
 * 3pm dentist", "remind me 5pm call mum". Keyword first and the whole query
 * must parse, so an app search can never turn into an action; anything that
 * doesn't fit falls through to app search. Pure, no Android deps.
 */
object QuickActionParser {

    private val WHITESPACE = Regex("\\s+")
    private val unicodeDigits = Regex("\\d").matches("１")

    fun parse(query: String, now: LocalDateTime): QuickAction? {
        if (query.startsWith(" ")) return null
        val tokens = query.trim().split(WHITESPACE)
        if (tokens.size < 2) return null
        // Android and the host JVM may give \\d different meanings. Separated
        // timer amounts always used Char.isDigit, even on an ASCII-only JVM.
        val first = tokens.first().lowercase(Locale.ROOT)
        val timer = first == "timer" || first == "taimer"
        val text = tokens.joinToString(" ") { token ->
            val lower = token.lowercase(Locale.ROOT)
            if (unicodeDigits || (timer && token.all(Char::isDigit))) lower.asciiDigits() else lower
        }
        val (kind, time, days, next) = NativeCore.action(text, now.dayOfWeek.value, now.hour * 60 + now.minute)
            ?: return null
        val label = tokens.drop(next).joinToString(" ").ifEmpty { null }
        return when (kind) {
            1 -> QuickAction.Alarm(time / 60, time % 60, label)
            2 -> QuickAction.Timer(time, label)
            3, 4 -> {
                val day = now.toLocalDate().plusDays(days.toLong())
                QuickAction.Event(day.atTime(time / 60, time % 60), kind == 4, label ?: return null)
            }
            else -> null
        }
    }

    /** Hold auto-launch while the query can still become an action. */
    fun isActionPrefix(query: String): Boolean =
        NativeCore.prefix(query.lowercase(Locale.ROOT).replace(WHITESPACE, " "))

    /** "10 min", "1 h 30 min", "45 s": never "10:00", which reads as minutes or hours. */
    fun durationText(seconds: Int): String = listOfNotNull(
        (seconds / 3600).takeIf { it > 0 }?.let { "$it h" },
        (seconds % 3600 / 60).takeIf { it > 0 }?.let { "$it min" },
        (seconds % 60).takeIf { it > 0 }?.let { "$it s" },
    ).joinToString(" ")
}
