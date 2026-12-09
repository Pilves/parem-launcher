package com.parem.launcher.helper

import android.appwidget.AppWidgetHostView
import android.content.Context
import android.graphics.Typeface
import android.graphics.fonts.Font
import android.graphics.fonts.FontFamily
import android.net.Uri
import android.view.View
import android.view.ViewGroup
import android.widget.TextView
import androidx.core.view.children
import com.parem.launcher.R
import com.parem.launcher.data.Prefs
import java.io.File

/**
 * The user's own font file, [FontChoice.CUSTOM].
 *
 * The built-in choices are theme overlays, but a theme cannot name a file picked at
 * runtime. So this one is handed to the views instead: [follow] is called once per
 * window and gives the font to every text view in it, including views added later.
 * Nothing here does anything unless Custom is the chosen font and its file loads.
 */
object CustomFont {
    private const val FILE = "custom_font"
    private const val MAX_BYTES = 32L * 1024 * 1024

    private class Loaded(val stamp: Long, val base: Typeface?) {
        /** One typeface per weight and slant asked for, so a bold row stays bold. */
        val variants = HashMap<Int, Typeface>()
    }

    @Volatile private var loaded: Loaded? = null

    /** Where [install] keeps the font. It is not exported or backed up, so it may be missing. */
    fun file(context: Context) = File(context.filesDir, FILE)

    /** The picked font, or null when the Font setting is not Custom or the file does not load. */
    fun active(context: Context): Typeface? {
        if (Prefs(context).fontChoice != FontChoice.CUSTOM) return null
        return current(context).base
    }

    /** True for the typefaces [follow] hands out. */
    fun isCustom(typeface: Typeface?): Boolean = typeface != null && loaded?.variants?.containsValue(typeface) == true

    /**
     * Gives every text view under [root] the picked font, now and as views are added.
     * Call it once for each window: the activity's and every dialog's. Hosted widgets
     * and anything marked with [leave] keep their own fonts.
     */
    fun follow(root: View) {
        if (active(root.context) == null) return
        Follower(current(root.context)).adopt(root)
    }

    /** Keeps [view] and everything inside it out of [follow], e.g. text that must stay monospace. */
    fun leave(view: View) = view.setTag(R.id.keepsOwnFont, true)

    /**
     * Copies the picked document in as the font file. False, with the previous file
     * untouched, when it is too large or not a font Android can load. Reads the whole
     * file, so call it off the main thread; choosing [FontChoice.CUSTOM] is the caller's job.
     */
    fun install(context: Context, uri: Uri): Boolean {
        val incoming = File(context.filesDir, "$FILE.tmp")
        try {
            val input = context.contentResolver.openInputStream(uri) ?: return false
            input.use { source ->
                incoming.outputStream().use { target ->
                    val buffer = ByteArray(64 * 1024)
                    var total = 0L
                    while (true) {
                        val read = source.read(buffer)
                        if (read < 0) break
                        total += read
                        if (total > MAX_BYTES) return false
                        target.write(buffer, 0, read)
                    }
                }
            }
            if (load(incoming) == null || !incoming.renameTo(file(context))) return false
            loaded = null
            return true
        } catch (e: Exception) {
            // A document that vanished, a provider that refuses, a full disk: all "not installed"
            return false
        } finally {
            incoming.delete()
        }
    }

    private fun current(context: Context): Loaded {
        val file = file(context)
        val stamp = file.lastModified()
        loaded?.takeIf { it.stamp == stamp }?.let { return it }
        return Loaded(stamp, if (stamp == 0L) null else load(file)).also { loaded = it }
    }

    /** Null for anything that is not a font; glyphs the font lacks come from the system font. */
    private fun load(file: File): Typeface? = try {
        Typeface.CustomFallbackBuilder(FontFamily.Builder(Font.Builder(file).build()).build())
            .setSystemFallback("sans-serif")
            .build()
    } catch (e: Exception) {
        null
    }

    private class Follower(private val font: Loaded) : ViewGroup.OnHierarchyChangeListener {
        private val base = font.base!!

        fun adopt(view: View) {
            if (view is AppWidgetHostView || view.getTag(R.id.keepsOwnFont) != null) return
            if (view is TextView) {
                val wanted = variant(view.typeface)
                if (view.typeface !== wanted) view.typeface = wanted
            } else if (view is ViewGroup) {
                view.children.forEach(::adopt)
                view.setOnHierarchyChangeListener(this)
            }
        }

        /** The picked font at the weight and slant the view's own style asked for. */
        private fun variant(asked: Typeface?): Typeface {
            val weight = asked?.weight ?: 400
            val italic = asked?.isItalic ?: false
            return font.variants.getOrPut(if (italic) -weight else weight) { Typeface.create(base, weight, italic) }
        }

        override fun onChildViewAdded(parent: View?, child: View?) {
            child?.let(::adopt)
        }

        override fun onChildViewRemoved(parent: View?, child: View?) = Unit
    }
}
