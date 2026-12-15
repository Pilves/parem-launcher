package com.parem.launcher.helper

import com.parem.launcher.data.Constants
import java.net.URI

/** URL handling for website shortcuts on home slots and in folders. Android-free. */
object WebShortcut {

    /** Validate newly entered shortcuts without changing how stored URLs open. */
    fun normalizeInput(input: String): String? = normalize(input, newInput = true)

    /**
     * Returns a launchable http(s) URL for what the user typed, or null.
     * A missing scheme becomes https; any other scheme (javascript:, intent:,
     * file:, …) is rejected so a slot can only ever open a web page.
     */
    fun normalize(input: String): String? = normalize(input, newInput = false)

    private fun normalize(input: String, newInput: Boolean): String? {
        val trimmed = input.trim()
        if (trimmed.isEmpty() || trimmed.any { it.isWhitespace() }) return null
        // A stored port used Char.isDigit for the first character. Newly
        // entered ports also have to satisfy the platform's regex digit class.
        val colon = trimmed.indexOf(':')
        val digitAfterColon = colon >= 0 && trimmed.getOrNull(colon + 1)?.isDigit() == true
        val shape = if (newInput && digitAfterColon) QueryAlphabet.portText(trimmed, colon) else trimmed
        val withScheme = when (NativeCore.webScheme(shape, newInput, digitAfterColon)) {
            1 -> trimmed
            2 -> "https://$trimmed"
            else -> return null
        }
        val uri = try { URI(withScheme) } catch (_: Exception) { return null }
        val uriScheme = uri.scheme?.lowercase() ?: return null
        if (uriScheme != "http" && uriScheme != "https") return null
        if (host(uri).isNullOrEmpty()) return null
        return uriScheme + withScheme.substring(uriScheme.length)
    }

    /** The bounded host without a leading "www.", used when the label is blank. */
    fun defaultLabel(url: String): String {
        val host = try { host(URI(url)) } catch (_: Exception) { null } ?: url
        val label = host.removePrefix("www.")
        val limit = Constants.MAX_HOME_NAME_LENGTH
        val end = if (label.length > limit && label[limit - 1].isHighSurrogate() && label[limit].isLowSurrogate()) limit - 1 else limit
        return label.take(end)
    }

    // URI.host is null for IDN (non-ASCII) hosts; fall back to the raw authority
    private fun host(uri: URI): String? =
        uri.host ?: uri.rawAuthority?.substringAfterLast('@')?.substringBefore(':')
}
