package com.parem.launcher.helper

/**
 * The one reading of an amount typed before a unit or a currency, so
 * "1,500 km" and "1,500 eur" agree. "1,5" is a decimal comma; "1,000" is a
 * thousands separator (a comma followed by exactly three digits). A number
 * carries a single separator, so the two shapes can't be confused with each
 * other. The calculator does not use this: there a comma is always a decimal.
 */
object TypedNumber {

    // A leading zero is never grouped: "0,125" can only be a decimal
    private val THOUSANDS = Regex("[+-]?[1-9]\\d{0,2},\\d{3}")

    fun parse(text: String): Double? =
        (if (THOUSANDS.matches(text)) text.replace(",", "") else text.replace(',', '.')).toDoubleOrNull()
}
