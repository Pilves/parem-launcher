package com.parem.launcher.helper

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class IconCachePolicyTest {

    private val mib = 1024L * 1024

    @Test
    fun budgetIsCappedOnLargeHeaps() {
        assertEquals((8 * mib).toInt(), IconCachePolicy.budgetBytes(512 * mib))
        assertEquals((8 * mib).toInt(), IconCachePolicy.budgetBytes(128 * mib))
    }

    @Test
    fun budgetTakesAHeapShareOnSmallHeaps() {
        assertEquals((6 * mib).toInt(), IconCachePolicy.budgetBytes(96 * mib))
        assertEquals((4 * mib).toInt(), IconCachePolicy.budgetBytes(64 * mib))
    }

    @Test
    fun budgetIsNeverZero() {
        assertEquals(1, IconCachePolicy.budgetBytes(0))
    }

    @Test
    fun appUpdatesLeaveThePackAlone() {
        assertFalse(IconCachePolicy.affectsPacks(setOf("pack.one"), listOf("com.chat", "com.maps")))
        assertFalse(IconCachePolicy.affectsPacks(emptySet(), listOf("pack.one")))
    }

    @Test
    fun packUpdateOrRemovalClearsIt() {
        assertTrue(IconCachePolicy.affectsPacks(setOf("pack.one"), listOf("com.chat", "pack.one")))
    }

    @Test
    fun unknownChangeClearsEverything() {
        assertTrue(IconCachePolicy.affectsPacks(setOf("pack.one"), null))
        assertTrue(IconCachePolicy.affectsPacks(emptySet(), null))
    }
}
