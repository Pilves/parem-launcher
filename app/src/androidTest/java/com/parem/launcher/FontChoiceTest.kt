package com.parem.launcher

import android.appwidget.AppWidgetHostView
import android.content.Context
import android.graphics.Typeface
import android.net.Uri
import android.view.View
import android.view.ViewGroup
import android.widget.TextView
import androidx.appcompat.widget.AppCompatTextView
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import com.google.android.material.bottomsheet.BottomSheetDialog
import com.parem.launcher.data.Prefs
import com.parem.launcher.helper.CustomFont
import com.parem.launcher.helper.FontChoice
import com.parem.launcher.ui.BottomSheetMenu
import java.io.File
import java.security.MessageDigest
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class FontChoiceTest {

    private val context = InstrumentationRegistry.getInstrumentation().targetContext
    private val sp = context.getSharedPreferences(Prefs.PREFS_NAME, Context.MODE_PRIVATE)
    private val keys = listOf("FONT_CHOICE", "BOLD_FONT")
    private lateinit var saved: Map<String, Any?>
    private val fontFile = CustomFont.file(context)
    private val savedFontFile = File(context.filesDir, "custom_font.saved-by-test")

    @Before
    fun preserveFontPreferences() {
        saved = keys.associateWith { sp.all[it] }
        if (fontFile.exists()) check(fontFile.renameTo(savedFontFile))
    }

    @After
    fun restoreFontPreferences() {
        val editor = sp.edit()
        for ((key, value) in saved) when (value) {
            is Int -> editor.putInt(key, value)
            is Boolean -> editor.putBoolean(key, value)
            else -> editor.remove(key)
        }
        check(editor.commit())
        fontFile.delete()
        if (savedFontFile.exists()) check(savedFontFile.renameTo(fontFile))
    }

    /** The clock-and-titles family and the family of ordinary text, as a started activity resolves them. */
    private fun families(): Pair<Typeface?, Typeface?> {
        var result: Pair<Typeface?, Typeface?>? = null
        ActivityScenario.launch(MainActivity::class.java).use { scenario ->
            scenario.onActivity { activity ->
                val display = AppCompatTextView(activity).apply {
                    setTextAppearance(R.style.TextAppearance_Parem_Display)
                }
                val settings = activity.layoutInflater.inflate(R.layout.fragment_settings, null)
                val rowTitle = settings.findViewById<ViewGroup>(R.id.fontRow).getChildAt(0) as TextView
                result = display.typeface to rowTitle.typeface
            }
        }
        return result!!
    }

    private fun family(name: String) = Typeface.create(name, Typeface.NORMAL)

    @SingleDevice
    @Test
    fun aChosenFamilyReachesTitlesAndOrdinaryText() {
        for ((choice, name) in listOf(
            FontChoice.CONDENSED to "sans-serif-condensed", FontChoice.SERIF to "serif", FontChoice.MONOSPACE to "monospace",
        )) {
            check(sp.edit().putInt("FONT_CHOICE", choice).commit())
            val (display, body) = families()
            assertEquals("titles, $name", family(name), display)
            assertEquals("ordinary text, $name", family(name), body)
        }
    }

    @SingleDevice
    @Test
    fun lightAndRegularOnlyChangeTheTitleWeight() {
        check(sp.edit().putInt("FONT_CHOICE", FontChoice.LIGHT).commit())
        val (lightDisplay, lightBody) = families()
        assertEquals(family("sans-serif-light"), lightDisplay)

        check(sp.edit().putInt("FONT_CHOICE", FontChoice.REGULAR).commit())
        val (regularDisplay, regularBody) = families()
        assertEquals(family("sans-serif"), regularDisplay)
        assertEquals("ordinary text keeps the system family", lightBody, regularBody)
    }

    @SingleDevice
    @Test
    fun theBoldSwitchOfOlderVersionsBecomesRegular() {
        check(sp.edit().remove("FONT_CHOICE").putBoolean("BOLD_FONT", true).commit())
        assertEquals(FontChoice.REGULAR, Prefs(context).fontChoice)
        assertEquals(family("sans-serif"), families().first)

        check(sp.edit().putBoolean("BOLD_FONT", false).commit())
        assertEquals(FontChoice.LIGHT, Prefs(context).fontChoice)

        // A choice made in 6.3 wins over the old switch
        check(sp.edit().putBoolean("BOLD_FONT", true).putInt("FONT_CHOICE", FontChoice.SERIF).commit())
        assertEquals(FontChoice.SERIF, Prefs(context).fontChoice)
    }

    /** A real font without committing one: any readable TrueType file the device ships. */
    private fun installSystemFont() {
        val fonts = File("/system/fonts")
        val font = listOf("Roboto-Regular.ttf", "NotoSerif-Regular.ttf", "DroidSansMono.ttf").map { File(fonts, it) }
            .firstOrNull { it.canRead() }
            ?: fonts.listFiles { f -> f.name.endsWith(".ttf") && f.canRead() && f.length() < 4_000_000 }!!.first()
        check(CustomFont.install(context, Uri.fromFile(font))) { "${font.name} did not install" }
    }

    private fun launchWithCustomFont(): ActivityScenario<MainActivity> {
        installSystemFont()
        check(sp.edit().putInt("FONT_CHOICE", FontChoice.CUSTOM).commit())
        return ActivityScenario.launch(MainActivity::class.java).also {
            InstrumentationRegistry.getInstrumentation().waitForIdleSync()
        }
    }

    /** The text views the custom font must reach: hosted widgets and views marked with [CustomFont.leave] are not. */
    private fun followedTextViews(root: View): List<TextView> = when {
        root is AppWidgetHostView || root.getTag(R.id.keepsOwnFont) != null -> emptyList()
        root is TextView -> listOf(root)
        root is ViewGroup -> (0 until root.childCount).flatMap { followedTextViews(root.getChildAt(it)) }
        else -> emptyList()
    }

    private fun assertAllCustom(root: View) {
        val views = followedTextViews(root)
        assertTrue("no text views under $root", views.isNotEmpty())
        for (view in views) assertTrue(describe(view) + " is not in the custom font", CustomFont.isCustom(view.typeface))
    }

    private fun describe(view: TextView): String {
        val id = if (view.id == View.NO_ID) null else runCatching { view.resources.getResourceEntryName(view.id) }.getOrNull()
        return "${view.javaClass.simpleName}${id?.let { " #$it" } ?: ""} \"${view.text}\""
    }

    private fun fingerprint(file: File) =
        file.length() to MessageDigest.getInstance("SHA-256").digest(file.readBytes()).joinToString("") { "%02x".format(it) }

    @SingleDevice
    @Test
    fun customFontReachesEveryTextViewOfTheStartedActivity() {
        launchWithCustomFont().use { scenario ->
            scenario.onActivity { activity -> assertAllCustom(activity.window.decorView) }
        }
    }

    @SingleDevice
    @Test
    fun customFontReachesTextAddedLaterAndKeepsItsWeight() {
        launchWithCustomFont().use { scenario ->
            scenario.onActivity { activity ->
                val content = activity.findViewById<ViewGroup>(android.R.id.content)
                val plain = TextView(activity).apply { text = "plain" }
                val bold = TextView(activity).apply { text = "bold"; setTypeface(null, Typeface.BOLD) }
                content.addView(plain)
                content.addView(bold)
                assertTrue("added text view", CustomFont.isCustom(plain.typeface))
                assertTrue("added bold text view", CustomFont.isCustom(bold.typeface))
                assertEquals(700, bold.typeface.weight)
                content.removeView(plain)
                content.removeView(bold)
            }
        }
    }

    @SingleDevice
    @Test
    fun customFontReachesABottomSheet() {
        launchWithCustomFont().use { scenario ->
            lateinit var sheet: BottomSheetDialog
            scenario.onActivity { activity ->
                sheet = BottomSheetMenu(activity).title("Font test").option("Row") {}.show()
            }
            InstrumentationRegistry.getInstrumentation().waitForIdleSync()
            scenario.onActivity {
                try {
                    assertAllCustom(sheet.window!!.decorView)
                } finally {
                    sheet.dismiss()
                }
            }
        }
    }

    @SingleDevice
    @Test
    fun aViewMarkedToKeepItsFontKeepsIt() {
        launchWithCustomFont().use { scenario ->
            scenario.onActivity { activity ->
                val content = activity.findViewById<ViewGroup>(android.R.id.content)
                val kept = TextView(activity).apply { typeface = Typeface.MONOSPACE }
                CustomFont.leave(kept)
                content.addView(kept)
                assertSame(Typeface.MONOSPACE, kept.typeface)
                content.removeView(kept)
            }
        }
    }

    @SingleDevice
    @Test
    fun aFileThatIsNotAFontIsRefusedAndChangesNothing() {
        val junk = File(context.cacheDir, "not-a-font.ttf")
        try {
            junk.writeBytes(ByteArray(8 * 1024) { (it % 251).toByte() })

            installSystemFont()
            val before = fingerprint(fontFile)
            assertFalse(CustomFont.install(context, Uri.fromFile(junk)))
            assertEquals("installed font after a refused file", before, fingerprint(fontFile))

            // First install: nothing installed, and a refused file leaves nothing behind
            check(fontFile.delete())
            assertFalse(CustomFont.install(context, Uri.fromFile(junk)))
            assertEquals(emptyList<String>(), context.filesDir.list()!!.filter { it.startsWith(fontFile.name) && it != savedFontFile.name })
        } finally {
            junk.delete()
        }
    }

    @SingleDevice
    @Test
    fun customWithoutItsFileShowsLight() {
        check(sp.edit().putInt("FONT_CHOICE", FontChoice.CUSTOM).commit())
        assertFalse(fontFile.exists())
        assertNull(CustomFont.active(context))
        assertEquals(family("sans-serif-light"), families().first)
    }
}
