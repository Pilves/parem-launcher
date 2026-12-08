package com.parem.launcher

import android.content.Context
import android.graphics.Typeface
import android.view.ViewGroup
import android.widget.TextView
import androidx.appcompat.widget.AppCompatTextView
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import com.parem.launcher.data.Prefs
import com.parem.launcher.helper.FontChoice
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class FontChoiceTest {

    private val context = InstrumentationRegistry.getInstrumentation().targetContext
    private val sp = context.getSharedPreferences(Prefs.PREFS_NAME, Context.MODE_PRIVATE)
    private val keys = listOf("FONT_CHOICE", "BOLD_FONT")
    private lateinit var saved: Map<String, Any?>

    @Before
    fun preserveFontPreferences() {
        saved = keys.associateWith { sp.all[it] }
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
}
