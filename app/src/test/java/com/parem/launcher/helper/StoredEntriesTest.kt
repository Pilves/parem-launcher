package com.parem.launcher.helper

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import kotlin.random.Random

class StoredEntriesTest {
    @Test
    fun widgetIdsRemainMutableAndRetainDuplicatesAndNonpositiveValues() {
        val ids = StoredEntries.widgetIds("\u00a0٤, bad, -2 ,0,,2147483648,+4,")
        assertEquals(listOf(4, -2, 0, 4), ids)
        ids.add(7)
        assertEquals(7, ids.last())
        assertTrue(StoredEntries.widgetIds("").isEmpty())
    }

    @Test
    fun countsUseTheLastEqualsWithoutTrimmingAndLimitsTrimTheFirstPair() {
        val raw = "a=b=3, a=4 , x=+7,=5,  =8"
        assertEquals(listOf("a=b" to 3, " x" to 7, "  " to 8), StoredEntries.counts(raw).toList())
        assertEquals(listOf("a" to 4, "x" to 7), StoredEntries.limits(raw).toList())
    }

    @Test
    fun integerMapsAcceptSignedUnicodeDigitsAndPreserveOriginalKeys() {
        val raw = "pkg٤=١٢,🦀=+０２,low=-2147483648,high=2147483647,neg=-2147483649,too=2147483648"
        val expected = listOf("pkg٤" to 12, "🦀" to 2, "low" to Int.MIN_VALUE, "high" to Int.MAX_VALUE)
        assertEquals(expected, StoredEntries.counts(raw).toList())
        assertEquals(expected, StoredEntries.limits(raw).toList())
    }

    @Test
    fun lastValidValueWinsInFirstSeenOrderAndCountsStayMutable() {
        val raw = "b=1,a=3,b=5,b=oops,a=,a=+"
        val counts = StoredEntries.counts(raw)
        assertEquals(listOf("b" to 5, "a" to 3), counts.toList())
        assertEquals(counts.toList(), StoredEntries.limits(raw).toList())
        counts["new"] = 1
        assertEquals(1, counts["new"])
        assertTrue(StoredEntries.counts("").isEmpty())
        assertTrue(StoredEntries.limits(" ,,, ").isEmpty())
    }

    @Test
    fun lettersKeepEmptyFieldsAndOnlyTrimWholeRecords() {
        val raw = " :broken::,x:first:a:u, y::: ,xx: p🦀 : A : u ,z:too:many:fields:here"
        val expected = listOf('X' to Triple(" p🦀 ", " A ", " u"), 'Y' to Triple("", "", ""))
        assertEquals(expected, StoredEntries.letters(raw).toList())
        assertTrue(StoredEntries.letters("").isEmpty())
    }

    @Test
    fun lettersKeepTheFirstCodeUnitAndUseRuntimeUppercase() {
        val raw = "ſ:x:y:z,🦀:p:\ud800:\udc00"
        assertEquals(listOf(
            'ſ'.uppercaseChar() to Triple("x", "y", "z"),
            "🦀"[0] to Triple("p", "\ud800", "\udc00"),
        ), StoredEntries.letters(raw).toList())
    }

    @Test
    fun malformedImportsMatchTheOriginalSplitRules() {
        val random = Random(1584)
        val fields = listOf("", "=", "a", "x:y", "\u001e", "\u0085", "\u00a0", " ", "🦀", "\ud800", "٤", "+5", "-6", "0")
        repeat(1_000) {
            val raw = List(random.nextInt(16)) {
                List(random.nextInt(1, 6)) { fields.random(random) }.joinToString(if (random.nextBoolean()) ":" else "=")
            }.joinToString(",")
            val entries = raw.split(",")
            val counts = entries.mapNotNull { entry ->
                val sep = entry.lastIndexOf('=')
                if (sep <= 0) return@mapNotNull null
                val count = entry.substring(sep + 1).toIntOrNull() ?: return@mapNotNull null
                entry.substring(0, sep) to count
            }.toMap()
            val limits = entries.mapNotNull { entry ->
                val sep = entry.indexOf('=')
                if (sep <= 0) return@mapNotNull null
                val key = entry.substring(0, sep).trim().takeIf { it.isNotEmpty() } ?: return@mapNotNull null
                val limit = entry.substring(sep + 1).trim().toIntOrNull() ?: return@mapNotNull null
                key to limit
            }.toMap()
            val letters = entries.mapNotNull { entry ->
                val parts = entry.trim().split(":")
                val letter = parts[0].firstOrNull()
                if (parts.size == 4 && letter != null) letter.uppercaseChar() to Triple(parts[1], parts[2], parts[3]) else null
            }.toMap()
            assertEquals(counts.toList(), StoredEntries.counts(raw).toList())
            assertEquals(limits.toList(), StoredEntries.limits(raw).toList())
            assertEquals(letters.toList(), StoredEntries.letters(raw).toList())
            assertEquals(entries.mapNotNull { it.trim().toIntOrNull() }, StoredEntries.widgetIds(raw))
        }
    }
}
