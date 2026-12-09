package com.parem.launcher.helper

import android.content.Context
import androidx.core.content.edit
import com.parem.launcher.data.paremPrefs

/**
 * Which letter launches which app: letter -> (packageName, activityClassName, userString),
 * stored in the main prefs as "A:com.pkg:activity:user,B:com.pkg2:activity2:user2,...".
 */
object GestureLetterManager {

    private const val KEY_ENABLED = "GESTURE_LETTERS_ENABLED"
    private const val KEY_MAPPINGS = "GESTURE_LETTER_MAPPINGS"

    private val lock = Any()

    /** The letters the gesture recognizer can detect. */
    val supportedLetters = listOf('A', 'C', 'L', 'M', 'N', 'O', 'S', 'V', 'W', 'Z')

    fun isEnabled(context: Context): Boolean = context.paremPrefs().getBoolean(KEY_ENABLED, false)

    fun setEnabled(context: Context, enabled: Boolean) = context.paremPrefs().edit { putBoolean(KEY_ENABLED, enabled) }

    fun setMapping(context: Context, letter: Char, packageName: String, activityClassName: String, userString: String) =
        update(context) { it[letter.uppercaseChar()] = Triple(packageName, activityClassName, userString) }

    fun removeMapping(context: Context, letter: Char) = update(context) { it.remove(letter.uppercaseChar()) }

    fun getMapping(context: Context, letter: Char): Triple<String, String, String>? =
        getAllMappings(context)[letter.uppercaseChar()]

    fun getAllMappings(context: Context): Map<Char, Triple<String, String, String>> = synchronized(lock) {
        context.paremPrefs().getString(KEY_MAPPINGS, "").orEmpty().split(",").mapNotNull { entry ->
            val parts = entry.trim().split(":")
            val letter = parts[0].firstOrNull()
            if (parts.size == 4 && letter != null) letter.uppercaseChar() to Triple(parts[1], parts[2], parts[3]) else null
        }.toMap()
    }

    // Read-modify-write; the map keeps the stored entry order
    private fun update(context: Context, change: (MutableMap<Char, Triple<String, String, String>>) -> Unit) = synchronized(lock) {
        val mappings = getAllMappings(context).toMutableMap().also(change)
        context.paremPrefs().edit {
            putString(KEY_MAPPINGS, mappings.entries.joinToString(",") { (letter, app) -> "$letter:${app.first}:${app.second}:${app.third}" })
        }
    }
}
