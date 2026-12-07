package com.parem.launcher.helper

import org.junit.Assert.assertEquals
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.ByteArrayInputStream

class WallpaperSampleSizeTest {

    @Test
    fun fallbackWallpapersOnTabletAndPhone() {
        // Dark fallback: the crop needs 0.59x, so any sampling would have to be upscaled back
        assertEquals(1, wallpaperSampleSize(3456, 4320, 1600, 2560))
        assertEquals(1, wallpaperSampleSize(3456, 4320, 1080, 2400))
        // Light fallback: 1688x3000 still covers both screens
        assertEquals(2, wallpaperSampleSize(3376, 6000, 1600, 2560))
        assertEquals(2, wallpaperSampleSize(3376, 6000, 1080, 2400))
        // Daily wallpapers are served 2000 wide
        assertEquals(1, wallpaperSampleSize(2000, 3000, 1600, 2560))
    }

    @Test
    fun exactMultiplesSampleAllTheWayDown() {
        assertEquals(2, wallpaperSampleSize(3200, 5120, 1600, 2560))
        assertEquals(4, wallpaperSampleSize(6400, 10240, 1600, 2560))
    }

    @Test
    fun landscapeScreenUsesItsOwnAxes() {
        assertEquals(1, wallpaperSampleSize(3376, 6000, 2560, 1600))
        assertEquals(2, wallpaperSampleSize(6000, 3376, 2560, 1600))
    }

    @Test
    fun smallOrUnreadableImagesAreNotSampled() {
        assertEquals(1, wallpaperSampleSize(4, 4, 1600, 2560))
        // A failed bounds pass reports -1
        assertEquals(1, wallpaperSampleSize(-1, -1, 1600, 2560))
        assertEquals(1, wallpaperSampleSize(3376, 6000, 0, 0))
    }

    @Test
    fun sampleIsTheLargestThatNeverUpscalesTheCrop() {
        val sources = listOf(1000, 1599, 1600, 2000, 2667, 3199, 3200, 3376, 3456, 4320, 6000, 8000, 12000)
        val screens = listOf(720 to 1600, 1080 to 2400, 1600 to 2560, 2560 to 1600, 1440 to 3120)
        for (w in sources) for (h in sources) for ((sw, sh) in screens) {
            val k = wallpaperSampleSize(w, h, sw, sh)
            val case = "${w}x$h on ${sw}x$sh -> $k"
            assertEquals(case, 0, k and (k - 1))
            // Both axes covering the screen is exactly "the centre-crop scale stays <= 1"
            if (k > 1) assertTrue(case, w / k >= sw && h / k >= sh)
            assertFalse(case, w / (2 * k) >= sw && h / (2 * k) >= sh)
        }
    }

    @Test
    fun imagesUnderTwiceTheScreenKeepTheUnboundedSample() {
        assertEquals(1, wallpaperDecodeSampleSize(3456, 4320, 1080, 2400))
        assertEquals(2, wallpaperDecodeSampleSize(3376, 6000, 1080, 2400))
        assertEquals(1, wallpaperDecodeSampleSize(2000, 3000, 1600, 2560))
        // Over the fixed cap, but under twice this screen on both axes
        assertEquals(1, wallpaperDecodeSampleSize(2879, 6399, 1440, 3200))
        val sources = listOf(1000, 1599, 2000, 2879, 3376, 3456, 4320, 6000, 6399, 8000, 12000)
        val screens = listOf(720 to 1600, 1080 to 2400, 1600 to 2560, 2560 to 1600, 1440 to 3200)
        for (w in sources) for (h in sources) for ((sw, sh) in screens) {
            val k = wallpaperSampleSize(w, h, sw, sh)
            if (w / k >= 2 * sw || h / k >= 2 * sh) continue
            assertEquals("${w}x$h on ${sw}x$sh", k, wallpaperDecodeSampleSize(w, h, sw, sh))
        }
    }

    @Test
    fun extremeAspectRatiosAreSampledUnderTheCap() {
        // The short axis stops wallpaperSampleSize at 1, which would decode 40 million pixels
        assertEquals(1, wallpaperSampleSize(20000, 2000, 1080, 2400))
        assertEquals(2, wallpaperDecodeSampleSize(20000, 2000, 1080, 2400))
        assertEquals(4, wallpaperDecodeSampleSize(2000, 40000, 1080, 2400))
        // A landscape photo on a portrait phone is more than twice the screen across
        assertEquals(2, wallpaperDecodeSampleSize(6000, 4320, 1080, 2400))
        val edges = listOf(1, 999, 2000, 4097, 20000, 65535, 100000, Int.MAX_VALUE)
        for (w in edges) for (h in edges) {
            val k = wallpaperDecodeSampleSize(w, h, 1080, 2400)
            val case = "${w}x$h -> $k"
            assertEquals(case, 0, k and (k - 1))
            val decoded = ((w.toLong() + k - 1) / k) * ((h.toLong() + k - 1) / k)
            assertTrue(case, decoded <= MAX_WALLPAPER_DECODE_PIXELS)
        }
    }

    @Test
    fun unreadableBoundsAreNotSampled() {
        assertEquals(1, wallpaperDecodeSampleSize(-1, -1, 1080, 2400))
    }

    @Test
    fun readAtMostReturnsEverythingUpToTheLimit() {
        val bytes = ByteArray(20000) { it.toByte() }
        assertArrayEquals(bytes, ByteArrayInputStream(bytes).readAtMost(20000))
        assertArrayEquals(ByteArray(0), ByteArrayInputStream(ByteArray(0)).readAtMost(10))
    }

    @Test
    fun readAtMostGivesUpPastTheLimit() {
        assertNull(ByteArrayInputStream(ByteArray(20001)).readAtMost(20000))
        assertNull(ByteArrayInputStream(ByteArray(11)).readAtMost(10))
    }
}
