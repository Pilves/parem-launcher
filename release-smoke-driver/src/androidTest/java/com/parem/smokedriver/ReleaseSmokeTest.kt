package com.parem.smokedriver

import android.os.SystemClock
import java.io.File
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.uiautomator.By
import androidx.test.uiautomator.StaleObjectException
import androidx.test.uiautomator.UiDevice
import androidx.test.uiautomator.UiScrollable
import androidx.test.uiautomator.UiSelector
import androidx.test.uiautomator.UiObject2
import androidx.test.uiautomator.Until
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Assert.fail
import org.junit.Test
import org.junit.runner.RunWith

/** Both release launchers expose these accessibility labels on the English emulator. */
@RunWith(AndroidJUnit4::class)
class ReleaseSmokeTest {
    private val pkg = "com.parem.launcher"
    private val rust = InstrumentationRegistry.getArguments().getString("launcher") == "rust"
    private val wallpaperPage = arrayOf("Appearance")
    private val backupPage = arrayOf("Backup & Android")

    private fun scroll() = UiScrollable(UiSelector().packageName(pkg).className("android.widget.ScrollView"))
    private fun wallpaper() = By.pkg(pkg).desc("Daily new wallpaper")
    // DIM_WALLPAPER is exported and imported, unlike the device-only daily switch.
    private fun dim(choice: String) = By.pkg(pkg).desc("Dim wallpaper").hasDescendant(By.text(choice))

    @Test
    fun releaseLauncherAndSettingsRoundTrip() {
        val device = UiDevice.getInstance(InstrumentationRegistry.getInstrumentation())
        try {
            roundTrip(device)
        } catch (error: Throwable) {
            dump(device)
            throw error
        }
    }

    private fun roundTrip(device: UiDevice) {
        device.executeShellCommand("cmd package set-home-activity $pkg/com.parem.launcher.MainActivity")
        device.pressHome()
        // The first start on a just-booted emulator has taken over 15 s.
        // As the default Home, onboarding opens on Done and the optional Calm setup.
        assertTrue("onboarding missing", device.wait(Until.hasObject(By.pkg(pkg).text("Set up Calm")), 30_000))
        val done = device.wait(Until.findObject(By.pkg(pkg).text("Done")), 10_000)
        assertNotNull("onboarding Done missing", done)
        done.click()
        // Rust slots span the whole screen width. Wait for the first-run tips
        // and later long press the second one instead of the center, where an
        // empty slot can open its own menu.
        val swipeTip = if (rust) By.pkg(pkg).textContains("Swipe up from the middle for apps")
                       else By.res(pkg, "homeAppsLayout")
        assertTrue("release home not visible", device.wait(Until.hasObject(swipeTip), 15_000))
        device.waitForIdle()
        device.swipe(device.displayWidth / 2, device.displayHeight * 3 / 4,
            device.displayWidth / 2, device.displayHeight / 4, 20)
        val search = device.wait(Until.findObject(By.pkg(pkg).desc("Search apps…")), 10_000)
        assertNotNull("drawer search missing", search)
        search.text = "2+2"
        assertTrue("drawer calculation missing", device.wait(Until.hasObject(By.pkg(pkg).text("= 4")), 10_000))
        // Home resets Parem's navigation without racing a still-opening IME.
        // Opening the drawer replaced the swipe tip with the long press tip.
        device.pressHome()
        val home = if (rust) By.pkg(pkg).textContains("Long press the background for settings")
                   else By.res(pkg, "homeAppsLayout")
        val restored = device.wait(Until.findObject(home), 10_000)
        assertNotNull("home not restored", restored)
        val y = if (rust) restored.visibleBounds.centerY() else device.displayHeight / 2
        // Hold for about 2 s and retry once: on a slow emulator the whole
        // gesture can reach the main thread in one burst, ending before
        // Parem's hold timer fires.
        val hold = {
            device.swipe(device.displayWidth / 2, y, device.displayWidth / 2, y, 400)
            device.wait(Until.findObject(By.pkg(pkg).text("Settings")), 5_000)
        }
        val settings: UiObject2? = hold() ?: hold()
        assertNotNull("home Settings action missing", settings)
        settings!!.click()

        openSettings(device, *wallpaperPage)
        setDim(device, "On")
        setWallpaper(device, true)
        openSettings(device, *backupPage, "Export settings")
        val deadline = SystemClock.elapsedRealtime() + 15_000
        while (SystemClock.elapsedRealtime() < deadline &&
            device.executeShellCommand("ls /sdcard/Download/parem_settings.json").trim() != "/sdcard/Download/parem_settings.json") {
            SystemClock.sleep(200)
        }
        assertEquals("settings export missing", "/sdcard/Download/parem_settings.json", device.executeShellCommand("ls /sdcard/Download/parem_settings.json").trim())
        openSettings(device, *wallpaperPage)
        setWallpaper(device, false)
        setDim(device, "Automatic")
        openSettings(device, *backupPage, "Import settings")
        assertTrue("import warning missing", device.wait(
            Until.hasObject(By.pkg(pkg).text("Overwrite your current settings?")), 10_000))
        val confirm = device.wait(Until.findObject(By.pkg(pkg).text("Confirm")), 10_000)
        assertNotNull("import confirmation missing", confirm)
        confirm.click()
        var file = device.wait(Until.findObject(By.text("parem_settings.json")), 5_000)
        if (file == null) {
            val downloads = device.wait(Until.findObject(By.text("Downloads")), 5_000)
            assertNotNull("Downloads missing from document picker", downloads)
            downloads.click()
            file = device.wait(Until.findObject(By.text("parem_settings.json")), 10_000)
        }
        assertNotNull("export absent from document picker", file)
        file.click()
        assertTrue("settings did not return after import", device.wait(
            Until.hasObject(By.pkg(pkg).clazz("android.widget.ScrollView")), 15_000))
        openSettings(device, *wallpaperPage)
        assertTrue(scroll().scrollIntoView(UiSelector().description("Dim wallpaper")))
        assertTrue("import did not restore Dim wallpaper", device.wait(
            Until.hasObject(dim("On")), 15_000))
        // The daily wallpaper is a choice made on this phone: import keeps it off.
        assertTrue("import changed the device-only daily wallpaper", device.wait(
            Until.hasObject(wallpaper().checked(false)), 5_000))
    }

    /**
     * Back climbs one Settings level. Only the root lists both topics, each
     * with its hint after a line break; a topic page's title is the bare label.
     */
    private fun openSettings(device: UiDevice, vararg path: String) {
        val root = { device.hasObject(By.pkg(pkg).textStartsWith("Home screen\n")) &&
            device.hasObject(By.pkg(pkg).textStartsWith("About Parem Launcher\n")) }
        for (i in 0 until 6) {
            device.wait(Until.hasObject(By.pkg(pkg).textStartsWith("About Parem Launcher\n")), 2_000)
            if (root()) break
            device.pressBack()
        }
        assertTrue("Settings root missing", root())
        for (label in path) clickSettingsRow(device, label)
    }

    private fun clickSettingsRow(device: UiDevice, label: String) {
        val deadline = SystemClock.elapsedRealtime() + 15_000
        while (SystemClock.elapsedRealtime() < deadline) {
            try {
                // A topic's text continues with its hint.
                if (!scroll().scrollIntoView(UiSelector().textStartsWith(label))) continue
                val row = device.wait(Until.findObject(By.pkg(pkg).textStartsWith(label)), 1_000)
                if (row != null) {
                    row.click()
                    return
                }
            } catch (_: StaleObjectException) {
                // A wallpaper-induced theme update can recreate Settings between lookup and click.
            }
        }
        fail("Settings row $label did not remain available")
    }

    private fun dump(device: UiDevice) {
        val directory = InstrumentationRegistry.getInstrumentation().targetContext.getExternalFilesDir(null)
        if (directory != null) {
            runCatching { device.dumpWindowHierarchy(File(directory, "settings-row-failure.xml")) }
            runCatching { device.takeScreenshot(File(directory, "settings-row-failure.png")) }
        }
    }

    private fun setDim(device: UiDevice, choice: String) {
        // The last row on Appearance can start below the screen.
        assertTrue(scroll().scrollIntoView(UiSelector().description("Dim wallpaper")))
        val row = device.wait(Until.findObject(By.pkg(pkg).desc("Dim wallpaper")), 10_000)
        assertNotNull("Dim wallpaper row missing", row)
        row.click()
        // Automatic continues with its explanation. The page behind the sheet shows On and Off too.
        val option = device.wait(Until.findObject(By.pkg(pkg).checkable(true).textStartsWith(choice)), 10_000)
        assertNotNull("Dim wallpaper choice $choice missing", option)
        option.click()
        assertTrue("Dim wallpaper did not change", device.wait(Until.hasObject(dim(choice)), 10_000))
    }

    private fun setWallpaper(device: UiDevice, enabled: Boolean) {
        assertTrue("daily wallpaper row missing", scroll().scrollIntoView(UiSelector().description("Daily new wallpaper")))
        val row = device.wait(Until.findObject(wallpaper()), 10_000)
        assertNotNull("daily wallpaper switch missing", row)
        val before = if (enabled && !rust) workManagerJobs(device) else emptySet()
        row.click()
        // On asks first because it contacts outside hosts. Off is in a sheet with Photo source.
        val choice = device.wait(Until.findObject(By.pkg(pkg).text(if (enabled) "Turn on" else "Turn off")), 10_000)
        assertNotNull("daily wallpaper sheet missing", choice)
        choice.click()
        assertTrue("wallpaper switch did not change", device.wait(
            Until.hasObject(wallpaper().checked(enabled)), 10_000))
        if (enabled) {
            val deadline = SystemClock.elapsedRealtime() + 15_000
            var jobSeen = false
            while (!jobSeen && SystemClock.elapsedRealtime() < deadline) {
                jobSeen = if (rust) {
                    // Job::Wallpaper is ID 1. Theme and Focus use the same service.
                    device.executeShellCommand("cmd jobscheduler get-job-state $pkg 1")
                        .trim().split(" ").any { it in setOf("waiting", "pending", "active", "ready") }
                } else {
                    (workManagerJobs(device) - before).isNotEmpty()
                }
                if (!jobSeen) SystemClock.sleep(200)
            }
            assertTrue("Wallpaper job not enqueued", jobSeen)
        }
    }

    private fun workManagerJobs(device: UiDevice): Set<String> {
        val service = "$pkg/androidx.work.impl.background.systemjob.SystemJobService"
        return device.executeShellCommand("dumpsys jobscheduler").lineSequence().filter { service in it }.toSet()
    }
}
