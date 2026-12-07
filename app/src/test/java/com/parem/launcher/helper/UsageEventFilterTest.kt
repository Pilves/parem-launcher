package com.parem.launcher.helper

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class UsageEventFilterTest {
    @Test
    fun dreamClassIsExcludedForOpenAndCloseWithoutExcludingNormalClock() {
        val dream = "android.service.dreams.DreamActivity"
        // The same class decision is applied to resumed, paused, stopped and
        // prior-day events before either the aggregator or guardian sees them.
        assertTrue(UsageEventFilter.isDream(dream))
        assertFalse(UsageEventFilter.isDream("com.android.deskclock.DeskClock"))
        assertFalse(UsageEventFilter.isDream(null))
        assertFalse(UsageEventFilter.isDream("other.package.DreamActivity"))
    }
}
