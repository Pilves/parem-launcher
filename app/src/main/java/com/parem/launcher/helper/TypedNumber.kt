package com.parem.launcher.helper

/**
 * The one reading of a typed number shared by the omnibox calculator, unit
 * conversion and currency conversion, so "1,500" means the same everywhere.
 * "1,5" is a decimal comma; "1,000" is a thousands separator (a comma followed
 * by exactly three digits). A number carries a single separator, so the two
 * shapes can't be confused with each other.
 */
object TypedNumber {

    // A leading zero is never grouped: "0,125" can only be a decimal
    private val THOUSANDS = Regex("[+-]?[1-9]\\d{0,2},\\d{3}")

    /** [text] with its comma resolved, ready for toDouble. */
    fun normalize(text: String): String =
        if (THOUSANDS.matches(text)) text.replace(",", "") else text.replace(',', '.')

    fun parse(text: String): Double? = normalize(text).toDoubleOrNull()
}
