package com.parem.launcher.helper

/**
 * Android-free sizing and invalidation rules for [AppIconCache] and the
 * decoded-icon cache in [IconPackManager].
 */
object IconCachePolicy {

    /** Every call site draws app icons as 20 dp compound drawables. */
    const val ICON_SIZE_DP = 20

    // About 400 icons at 20 dp on a 3.5x screen, more on lower densities.
    // The heap share keeps a low-RAM device from spending much of it on icons.
    private const val MAX_BYTES = 8L * 1024 * 1024

    fun budgetBytes(maxHeapBytes: Long): Int =
        minOf(MAX_BYTES, maxHeapBytes / 16).coerceAtLeast(1L).toInt()

    /**
     * Whether a package change can reach a cached icon pack. A null list means
     * the caller can't tell what changed, so every cached pack is suspect.
     */
    fun affectsPacks(cachedPacks: Collection<String>, changedPackages: Collection<String>?): Boolean =
        changedPackages == null || changedPackages.any { it in cachedPacks }
}
