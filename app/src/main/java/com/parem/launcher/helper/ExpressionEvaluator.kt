package com.parem.launcher.helper

import kotlin.math.abs
import kotlin.math.pow

/**
 * Tiny arithmetic evaluator behind the app drawer omnibox calculator.
 * Supports + - * / % ^, parentheses and unary minus. Each number reads its
 * comma by [TypedNumber]'s rule ("1,5" decimal, "1,000" thousands), like unit
 * and currency conversion. Recursive descent; returns null on any parse error
 * instead of throwing.
 */
object ExpressionEvaluator {

    private val allowedChars = Regex("^[0-9+\\-*/%^().,\\s]+$")

    private val numberRun = Regex("[0-9.,]+")

    // An operator that isn't just a leading sign: "-5" is not an expression, and
    // "+37255551234" is a phone number to dial, not a sum
    private val operatorBeyondStart = Regex("[*/%^]|(?<=.)[+-]")

    fun looksLikeExpression(input: String): Boolean {
        val s = input.trim()
        if (s.length < 3) return false
        if (!allowedChars.matches(s)) return false
        if (!s.any { it.isDigit() }) return false
        return operatorBeyondStart.containsMatchIn(s)
    }

    fun evaluate(input: String): Double? = try {
        val parser = Parser(numberRun.replace(input.trim()) { TypedNumber.normalize(it.value) })
        val v = parser.parseExpression()
        if (parser.atEnd() && v.isFinite()) v else null
    } catch (_: Exception) {
        null
    }

    fun format(value: Double): String {
        if (value == value.toLong().toDouble() && abs(value) < 1e15)
            return value.toLong().toString()
        // Locale.ROOT: device locales with comma decimals would break the trimming
        val text = String.format(java.util.Locale.ROOT, "%.6f", value).trimEnd('0').trimEnd('.')
        // A tiny negative rounds to "-0.000000", which trims to "-0"
        return if (text == "-0") "0" else text
    }

    private class Parser(private val s: String) {
        private var pos = 0

        private fun skipWs() {
            while (pos < s.length && s[pos].isWhitespace()) pos++
        }

        private fun peek(): Char? {
            skipWs()
            return if (pos < s.length) s[pos] else null
        }

        fun atEnd(): Boolean {
            skipWs()
            return pos >= s.length
        }

        // expression := term (('+' | '-') term)*
        fun parseExpression(): Double {
            var v = parseTerm()
            while (true) {
                when (peek()) {
                    '+' -> { pos++; v += parseTerm() }
                    '-' -> { pos++; v -= parseTerm() }
                    else -> return v
                }
            }
        }

        // term := unary (('*' | '/' | '%') unary)*
        private fun parseTerm(): Double {
            var v = parseUnary()
            while (true) {
                when (peek()) {
                    '*' -> { pos++; v *= parseUnary() }
                    '/' -> { pos++; v /= parseUnary() }
                    '%' -> { pos++; v %= parseUnary() }
                    else -> return v
                }
            }
        }

        // unary := ('-' | '+') unary | power  — the sign sits above '^', so
        // "-2^2" is -(2^2) as in standard notation
        private fun parseUnary(): Double = when (peek()) {
            '-' -> { pos++; -parseUnary() }
            '+' -> { pos++; parseUnary() }
            else -> parsePower()
        }

        // power := atom ('^' unary)?  — right-associative; the exponent may be
        // signed ("2^-2")
        private fun parsePower(): Double {
            val base = parseAtom()
            if (peek() == '^') {
                pos++
                return base.pow(parseUnary())
            }
            return base
        }

        private fun parseAtom(): Double {
            if (peek() == '(') {
                pos++
                val v = parseExpression()
                require(peek() == ')')
                pos++
                return v
            }
            skipWs()
            val start = pos
            while (pos < s.length && (s[pos].isDigit() || s[pos] == '.')) pos++
            require(pos > start)
            return s.substring(start, pos).toDouble()
        }
    }
}
