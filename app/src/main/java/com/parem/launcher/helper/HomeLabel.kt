package com.parem.launcher.helper

/** Reject known invisible-only labels without changing characters in visible names. */
object HomeLabel {
    fun hasVisibleContent(value: String): Boolean {
        // Keep the device's Unicode categories. Rust checks the remaining known fillers.
        val points = value.codePoints().filter { codePoint ->
            !Character.isWhitespace(codePoint) && !Character.isSpaceChar(codePoint) &&
                !Character.isISOControl(codePoint) && Character.getType(codePoint) != Character.FORMAT.toInt()
        }.toArray()
        return points.isNotEmpty() && NativeCore.visibleLabel(points)
    }
}
