package com.parem.launcher.helper

import java.io.ByteArrayOutputStream
import java.io.InputStream
import java.nio.ByteBuffer
import java.nio.charset.CodingErrorAction

/** Validate and convert export values before changing any preferences. */
object SettingsImport {
    // 2 MiB exceeds a ~1.18 MB stress export with 2,000 renamed/hidden apps and large folders.
    const val MAX_IMPORT_BYTES = 2 * 1024 * 1024

    // Folder JSON is already a string. Only ASCII syntax and an initial BOM
    // affect the scan, so an unpaired surrogate's replacement is equivalent.
    fun requireSafeJsonDepth(text: String) = requireSafeJsonDepth(text.toByteArray(Charsets.UTF_8))

    private fun requireSafeJsonDepth(bytes: ByteArray) {
        val message = when (NativeCore.scan(bytes)) {
            0 -> return
            1 -> "Unexpected quote"
            2 -> "Settings are nested too deeply"
            3 -> "Invalid nesting"
            4 -> "Invalid JSON character"
            5 -> "Incomplete settings"
            else -> error("Unknown settings scan result")
        }
        throw IllegalArgumentException(message)
    }

    fun readBounded(input: InputStream): String {
        val bytes = input.readAtMost(MAX_IMPORT_BYTES) ?: throw IllegalArgumentException("Settings file too large")
        val text = Charsets.UTF_8.newDecoder()
            .onMalformedInput(CodingErrorAction.REPORT)
            .onUnmappableCharacter(CodingErrorAction.REPORT)
            .decode(ByteBuffer.wrap(bytes)).toString()
        // Report malformed UTF-8 before syntax errors. Reuse the bounded bytes
        // to avoid another UTF-8 conversion of the entire settings file.
        requireSafeJsonDepth(bytes)
        return text
    }

    // Match preferences.rs. Only the key and numeric metadata cross JNI.
    private enum class Input { INVALID, BOOLEAN, INT, LONG, DOUBLE, NUMBER, TEXT, STRINGS }
    private const val REGISTERED_LONG = 8L
    private const val REGISTERED_FLOAT = 16L
    private enum class Conversion { INVALID_TYPE, INVALID_VALUE, KEEP, INT, LONG, FLOAT, STRING_SET, FOLDER }

    private fun kind(value: Any): Input = when (value) {
        is Boolean -> Input.BOOLEAN
        is Int -> Input.INT
        is Long -> Input.LONG
        is Double -> Input.DOUBLE
        is Number -> Input.NUMBER
        is String -> Input.TEXT
        is List<*> -> if (value.all { it is String }) Input.STRINGS else Input.INVALID
        else -> Input.INVALID
    }

    /** Validate all types and domains before Prefs applies any of the values. */
    fun validate(values: Map<String, Any>, longKeys: Set<String>, floatKeys: Set<String>): Map<String, Any> {
        if (values.isEmpty()) return emptyMap()
        val entries = values.entries.toList()
        val names = ByteArrayOutputStream()
        val metadata = LongArray(entries.size * 3)
        entries.forEachIndexed { i, (key, value) ->
            val bytes = key.toByteArray(Charsets.UTF_8)
            names.write(bytes)
            var tag = kind(value).ordinal.toLong()
            if (key in longKeys) tag = tag or REGISTERED_LONG
            if (key in floatKeys) tag = tag or REGISTERED_FLOAT
            metadata[i * 3] = bytes.size.toLong()
            metadata[i * 3 + 1] = tag
            metadata[i * 3 + 2] = when (value) {
                is Long -> value
                is Int -> value.toLong()
                is Number -> value.toFloat().toRawBits().toLong()
                else -> 0L
            }
        }
        val plans = NativeCore.preferences(names.toByteArray(), metadata)
        check(plans.size == entries.size)
        val result = LinkedHashMap<String, Any>(entries.size)
        entries.forEachIndexed { i, (key, value) ->
            result[key] = when (Conversion.entries[plans[i]]) {
                Conversion.INVALID_TYPE -> throw IllegalArgumentException("Invalid type for $key")
                Conversion.INVALID_VALUE -> throw IllegalArgumentException("Invalid value for $key")
                Conversion.KEEP -> value
                Conversion.INT -> (value as Number).toInt()
                Conversion.LONG -> (value as Number).toLong()
                Conversion.FLOAT -> (value as Number).toFloat()
                Conversion.STRING_SET -> (value as List<*>).toSet()
                Conversion.FOLDER -> (value as String).also {
                    // Escaped JSON is parsed again when Home loads the folders.
                    if (it.any { ch -> ch == '{' || ch == '[' }) requireSafeJsonDepth(it)
                }
            }
        }
        return result
    }
}
