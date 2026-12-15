package com.parem.launcher.helper

import java.util.Locale

/**
 * Currency conversion behind the drawer omnibox ("10 eur in usd"), shaped like
 * UnitConverter: a cheap shape check (looksLikeCurrency) and a convert that
 * returns null on any failure. Rates are ECB euro reference rates; the
 * Android-side fetch and cache live in CurrencyRates.
 */
object CurrencyConverter {

    /** ECB reference rates: units of each currency per 1 EUR, as of [date] (yyyy-MM-dd). */
    data class Rates(val date: String, val perEur: Map<String, Double>) {
        fun serialize(): String =
            date + "|" + perEur.entries.joinToString(";") { "${it.key}=${it.value}" }

        companion object {
            fun deserialize(s: String?): Rates? =
                if (s.isNullOrEmpty()) null else readRates(s, xml = false)
        }
    }

    data class Result(val value: Double, val code: String, val date: String) {
        // Two decimals; currencies whose minor unit is unused in practice get none.
        fun format(): String {
            val decimals = if (code in NO_DECIMALS) 0 else 2
            return String.format(Locale.ROOT, "%.${decimals}f", value) + " " + code
        }
    }

    // The codes the ECB publishes, plus EUR. Static so a query is recognised
    // before any rates are cached (that is what triggers the first download).
    val KNOWN_CODES: Set<String> by lazy { NativeCore.currencyCodes().split(' ').toSet() }

    private val NO_DECIMALS = setOf("JPY", "HUF", "KRW", "ISK", "IDR")

    internal fun isCurrency(query: UnitConverter.Amount): Boolean = query.currency

    fun looksLikeCurrency(input: String): Boolean =
        UnitConverter.parse(input.trim())?.let(::isCurrency) == true

    fun convert(input: String, rates: Rates): Result? =
        UnitConverter.parse(input.trim())?.takeIf(::isCurrency)?.let { convert(it, rates) }

    internal fun convert(query: UnitConverter.Amount, rates: Rates): Result? {
        val from = query.from.uppercase()
        val to = query.to.uppercase()
        val fromRate = rateOf(from, rates) ?: return null
        val toRate = rateOf(to, rates) ?: return null
        val value = NativeCore.currency(query.value ?: return null, fromRate, toRate)
        return Result(value, to, rates.date)
    }

    private fun rateOf(code: String, rates: Rates): Double? =
        if (code == "EUR") 1.0 else rates.perEur[code]

    /** A feed or cache is usable only with both a date and a positive rate. */
    fun parseEcbXml(xml: String): Rates? = readRates(xml, xml = true)

    private fun readRates(text: String, xml: Boolean): Rates? {
        val fields = NativeCore.rateFields(
            QueryAlphabet.rateText(text), xml, QueryAlphabet.unicodeDigits, QueryAlphabet.unicodeSpaces,
        )
        if (fields.size < 6) return null
        val perEur = linkedMapOf<String, Double>()
        for (i in 2 until fields.size step 4) {
            // Keep the platform's Double grammar, including old cache literals.
            val rate = text.substring(fields[i + 2], fields[i + 3]).toDoubleOrNull()
            if (rate != null && rate > 0) perEur[text.substring(fields[i], fields[i + 1])] = rate
        }
        return if (perEur.isEmpty()) null else Rates(text.substring(fields[0], fields[1]), perEur)
    }
}
