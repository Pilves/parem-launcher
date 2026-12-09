package com.parem.launcher.helper

import com.parem.launcher.R

/** The Font setting. The numbers are what is stored and exported, so never renumber them. */
object FontChoice {
    const val LIGHT = 0
    const val REGULAR = 1
    const val CONDENSED = 2
    const val SERIF = 3
    const val MONOSPACE = 4

    /** The user's own font file, see [CustomFont]. It has no overlay: it is applied to the views. */
    const val CUSTOM = 5

    /** The built-in fonts, in the order the picker lists them. */
    val labels = listOf(
        LIGHT to R.string.font_light, REGULAR to R.string.font_regular, CONDENSED to R.string.font_condensed,
        SERIF to R.string.font_serif, MONOSPACE to R.string.font_monospace,
    )

    /** The theme overlay for a choice; null for Light, which is the theme's own font. */
    fun overlay(choice: Int): Int? = when (choice) {
        REGULAR -> R.style.FontOverlay_Regular
        CONDENSED -> R.style.FontOverlay_Condensed
        SERIF -> R.style.FontOverlay_Serif
        MONOSPACE -> R.style.FontOverlay_Monospace
        else -> null
    }
}
