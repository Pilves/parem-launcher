package com.parem.launcher.helper

import android.content.Context
import androidx.core.content.edit
import com.parem.launcher.data.paremPrefs
import java.time.LocalDate

/**
 * Counts how many times each app was launched today (via this launcher).
 * The count resets on the first launch of a new day. Shown next to usage
 * time in the app drawer — "how often" is often more telling than "how long".
 */
object AppOpenCounter {

    private const val KEY_DAY = "OPEN_COUNTS_DAY"
    private const val KEY_COUNTS = "OPEN_COUNTS"

    fun increment(context: Context, packageName: String) {
        if (packageName.isBlank()) return
        val p = context.paremPrefs()
        val today = LocalDate.now().toEpochDay()
        val counts = if (p.getLong(KEY_DAY, -1L) == today)
            StoredEntries.counts(p.getString(KEY_COUNTS, "").orEmpty())
        else
            mutableMapOf()
        counts[packageName] = (counts[packageName] ?: 0) + 1
        p.edit {
            putLong(KEY_DAY, today)
            putString(KEY_COUNTS, counts.entries.joinToString(",") { "${it.key}=${it.value}" })
        }
    }

    fun getCounts(context: Context): Map<String, Int> {
        val p = context.paremPrefs()
        if (p.getLong(KEY_DAY, -1L) != LocalDate.now().toEpochDay()) return emptyMap()
        return StoredEntries.counts(p.getString(KEY_COUNTS, "").orEmpty())
    }
}
