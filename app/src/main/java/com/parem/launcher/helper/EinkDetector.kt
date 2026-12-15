package com.parem.launcher.helper

import com.parem.launcher.data.Constants

/**
 * Pure e-ink classification from device identity and display capability.
 * Brand list and Hisense model pattern from upstream Olauncher a9da9d4.
 */
object EinkDetector {

    // Hisense also sells LCD phones, so match only their e-ink line
    private val hisenseEinkModel by lazy { Regex("\\bA[579]\\b|TOUCH|HI READER") }

    fun isEinkBrand(brand: String, manufacturer: String, model: String): Boolean =
        when (NativeCore.einkBrand(brand.lowercase(), manufacturer.lowercase())) {
            1 -> true
            2 -> hisenseEinkModel.containsMatchIn(model.uppercase())
            else -> false
        }

    /**
     * [maxSupportedHz] must be the display's highest supported rate, not the current
     * one: adaptive refresh rate (LTPO) panels drop to 1-10 Hz when idle (Olauncher #724).
     */
    fun isEinkRefreshRate(maxSupportedHz: Float): Boolean =
        maxSupportedHz <= Constants.MIN_ANIM_REFRESH_RATE
}
