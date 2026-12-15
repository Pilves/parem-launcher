package com.parem.launcher.helper

/**
 * The one reading of an amount typed before a unit or a currency, so
 * "1,500 km" and "1,500 eur" agree. "1,5" is a decimal comma; "1,000" is a
 * thousands separator (a comma followed by exactly three digits). A number
 * carries a single separator, so the two shapes can't be confused with each
 * other. The calculator does not use this: there a comma is always a decimal.
 */
object TypedNumber {
    fun parse(text: String): Double? {
        // Direct calls also accept Java floating-point literals and whitespace.
        // Such inputs cannot be a grouped amount in the omnibox.
        if (text.any { it !in '0'..'9' && it !in "+-.," }) return text.replace(',', '.').toDoubleOrNull()
        return NativeCore.number(text).takeUnless { it.isNaN() }
    }
}
