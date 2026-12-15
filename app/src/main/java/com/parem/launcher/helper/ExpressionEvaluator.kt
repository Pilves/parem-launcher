package com.parem.launcher.helper

import kotlin.math.abs

/**
 * Tiny arithmetic evaluator behind the app drawer omnibox calculator.
 * Supports + - * / % ^, parentheses, unary minus, and both '.' and ',' as
 * decimal separators: in a sum "2,375" is a decimal, unlike an amount with a
 * unit ([TypedNumber]). Returns null on any parse error
 * instead of throwing.
 */
object ExpressionEvaluator {

    fun looksLikeExpression(input: String): Boolean =
        NumericQuery.classify(input.trim()) == NumericQuery.EXPRESSION

    fun evaluate(input: String): Double? = NativeCore.evaluate(input).takeIf { it.isFinite() }

    fun format(value: Double): String {
        if (value == value.toLong().toDouble() && abs(value) < 1e15)
            return value.toLong().toString()
        // Locale.ROOT: device locales with comma decimals would break the trimming
        val text = String.format(java.util.Locale.ROOT, "%.6f", value).trimEnd('0').trimEnd('.')
        // A tiny negative rounds to "-0.000000", which trims to "-0"
        return if (text == "-0") "0" else text
    }
}
