package com.parem.launcher.helper

import java.time.LocalDateTime

/**
 * The omnibox can be in exactly one mode at a time. [None] is ordinary app
 * search; the others each drive the tip line and the submit action.
 */
sealed interface OmniboxMode {
    object None : OmniboxMode
    data class Calc(val result: String) : OmniboxMode
    data class Conversion(val result: String) : OmniboxMode
    data class Currency(val result: String, val date: String) : OmniboxMode
    // A currency query typed before any rates are cached.
    object CurrencyNoRates : OmniboxMode
    data class Dial(val number: String) : OmniboxMode
    object WebSearch : OmniboxMode
    data class QuickAction(val action: com.parem.launcher.helper.QuickAction) : OmniboxMode
    data class Contact(val name: String, val number: String) : OmniboxMode
    data class Setting(val title: String, val anchor: Int) : OmniboxMode
}

/**
 * Decides which omnibox mode a drawer query puts the search field in. Pure, no
 * Android deps. Precedence: calc → conversion → currency → dial → web →
 * quick action → contact → setting → none.
 * The first mode that both recognises *and* resolves the query wins, so a
 * query that looks like an expression but fails to evaluate falls through.
 */
object OmniboxResolver {

    /**
     * Arabic-Indic and Persian digits and the Arabic decimal separator, as ASCII.
     * Every matcher below is ASCII, so without this a Persian keyboard's "٥+٥"
     * is not a sum and "+٣٧٢ ٥٥٥ ١٢٣٤" is not a phone number.
     */
    fun normalizeDigits(query: String): String {
        if (query.none { it in '\u0660'..'\u0669' || it in '\u06F0'..'\u06F9' || it == '\u066B' }) return query
        return buildString(query.length) {
            for (c in query) append(
                when (c) {
                    in '\u0660'..'\u0669' -> '0' + (c - '\u0660')
                    in '\u06F0'..'\u06F9' -> '0' + (c - '\u06F0')
                    '\u066B' -> '.'
                    else -> c
                }
            )
        }
    }

    /**
     * True when a drawer query reads as maths, a conversion, currency or a
     * phone number, so a single matching app must not auto-launch:
     * the user is typing a value, not an app name.
     */
    fun blocksAutoLaunch(query: String): Boolean =
        !autoLaunchAllowed(query, enabled = true, screenReaderOn = false)

    /**
     * The single-match auto-launch decision: the setting must be on,
     * no screen reader may be active (touch exploration or spoken feedback),
     * and the query must not be a value (see [blocksAutoLaunch]).
     */
    fun autoLaunchAllowed(query: String, enabled: Boolean, screenReaderOn: Boolean): Boolean =
        NativeCore.queryAllowed(
            QueryAlphabet.amount(normalizeDigits(query).trim()), QueryAlphabet.unicodeSpaces, enabled, screenReaderOn,
        )

    fun resolve(
        rawQuery: String,
        contacts: List<ContactMatcher.Contact>,
        rates: CurrencyConverter.Rates? = null,
        settings: List<SettingsSearch.Row> = emptyList(),
        now: LocalDateTime = LocalDateTime.now(),
    ): OmniboxMode {
        val query = normalizeDigits(rawQuery)
        val trimmed = query.trim()

        val plan = NumericQuery.Plan(trimmed, web = query.startsWith(" "))
        when (plan.mode) {
            NumericQuery.EXPRESSION -> ExpressionEvaluator.evaluate(trimmed)?.let { value ->
                return OmniboxMode.Calc(ExpressionEvaluator.format(value))
            }
            NumericQuery.DIAL -> return OmniboxMode.Dial(trimmed)
            NumericQuery.PARTIAL, NumericQuery.NONE -> Unit
            NumericQuery.UNIT, NumericQuery.CURRENCY -> plan.amount?.let { amount ->
                // Unit aliases win over a currency code with the same spelling.
                UnitConverter.convert(amount)?.let { return OmniboxMode.Conversion(it.format()) }
                if (CurrencyConverter.isCurrency(amount)) {
                    if (rates == null) return OmniboxMode.CurrencyNoRates
                    CurrencyConverter.convert(amount, rates)?.let {
                        return OmniboxMode.Currency(it.format(), it.date)
                    }
                }
            }
        }
        when (plan.fallback) {
            NumericQuery.Fallback.WEB -> return OmniboxMode.WebSearch
            NumericQuery.Fallback.ACTION -> QuickActionParser.parse(query, now)?.let {
                return OmniboxMode.QuickAction(it)
            }
            NumericQuery.Fallback.SEARCH -> Unit
        }
        // Contacts rank below every other mode and below the app list (which the
        // filter still populates): the matching contact only fills the tip line.
        if (contacts.isNotEmpty() && ContactMatcher.looksLikeContactQuery(trimmed)) {
            ContactMatcher.best(trimmed, contacts)?.let { top ->
                return OmniboxMode.Contact(top.name, top.number)
            }
        }
        // Lowest of all: like a contact it only fills the tip line, so app
        // results and auto-launch are untouched.
        SettingsSearch.match(trimmed, settings)?.let { row ->
            return OmniboxMode.Setting(row.title, row.anchor)
        }
        return OmniboxMode.None
    }
}
