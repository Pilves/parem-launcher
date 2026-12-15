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

    private fun scroll() = UiScrollable(UiSelector().packageName(pkg).className("android.widget.ScrollView"))
    private fun wallpaper() = By.pkg(pkg).desc("Daily new wallpaper")

    @Test
    fun releaseLauncherAndSettingsRoundTrip() {
        val device = UiDevice.getInstance(InstrumentationRegistry.getInstrumentation())
        device.executeShellCommand("cmd package set-home-activity $pkg/com.parem.launcher.MainActivity")
        device.pressHome()
        // The first start on a just-booted emulator has taken over 15 s.
        assertTrue("onboarding missing", device.wait(Until.hasObject(By.pkg(pkg).text("Calm phone (optional)")), 30_000))
        scroll().scrollIntoView(UiSelector().text("Done"))
        val done = device.wait(Until.findObject(By.pkg(pkg).text("Done")), 10_000)
        assertNotNull("onboarding Done missing", done)
        done.click()
        // Rust slots span the whole screen width. Long press the first-run tip
        // instead of the center, where an empty slot can open its own menu.
        val home = if (rust) By.pkg(pkg).textContains("Long press the background for settings")
                   else By.res(pkg, "homeAppsLayout")
        assertTrue("release home not visible", device.wait(Until.hasObject(home), 15_000))
        device.waitForIdle()
        device.swipe(device.displayWidth / 2, device.displayHeight * 3 / 4,
            device.displayWidth / 2, device.displayHeight / 4, 20)
        val search = device.wait(Until.findObject(By.pkg(pkg).desc("Search apps…")), 10_000)
        assertNotNull("drawer search missing", search)
        search.text = "2+2"
        assertTrue("drawer calculation missing", device.wait(Until.hasObject(By.pkg(pkg).text("= 4")), 10_000))
        // Home resets Parem's navigation without racing a still-opening IME.
        device.pressHome()
        val restored = device.wait(Until.findObject(home), 10_000)
        assertNotNull("home not restored", restored)
        val y = if (rust) restored.visibleBounds.centerY() else device.displayHeight / 2
        device.swipe(device.displayWidth / 2, y, device.displayWidth / 2, y, 150)
        val settings = device.wait(Until.findObject(By.pkg(pkg).text("Settings")), 10_000)
        assertNotNull("home Settings action missing", settings)
        settings.click()
        setWallpaper(device, true)
        clickSettingsRow(device, "Export settings")
        val deadline = SystemClock.elapsedRealtime() + 15_000
        while (SystemClock.elapsedRealtime() < deadline &&
            device.executeShellCommand("ls /sdcard/Download/parem_settings.json").trim() != "/sdcard/Download/parem_settings.json") {
            SystemClock.sleep(200)
        }
        assertEquals("settings export missing", "/sdcard/Download/parem_settings.json", device.executeShellCommand("ls /sdcard/Download/parem_settings.json").trim())
        setWallpaper(device, false)
        clickSettingsRow(device, "Import settings")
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
        assertTrue(scroll().scrollIntoView(UiSelector().description("Daily new wallpaper")))
        assertTrue("import did not restore wallpaper preference", device.wait(
            Until.hasObject(wallpaper().checked(true)), 15_000))
    }

    private fun clickSettingsRow(device: UiDevice, label: String) {
        val deadline = SystemClock.elapsedRealtime() + 15_000
        while (SystemClock.elapsedRealtime() < deadline) {
            try {
                if (!scroll().scrollIntoView(UiSelector().text(label))) continue
                val row = device.wait(Until.findObject(By.pkg(pkg).text(label)), 1_000)
                if (row != null) {
                    row.click()
                    return
                }
            } catch (_: StaleObjectException) {
                // A wallpaper-induced theme update can recreate Settings between lookup and click.
            }
        }
        val directory = InstrumentationRegistry.getInstrumentation().targetContext.getExternalFilesDir(null)
        if (directory != null) {
            runCatching { device.dumpWindowHierarchy(File(directory, "settings-row-failure.xml")) }
            runCatching { device.takeScreenshot(File(directory, "settings-row-failure.png")) }

        }
        fail("Settings row $label did not remain available")
    }

    private fun setWallpaper(device: UiDevice, enabled: Boolean) {
        val scroll = scroll()
        assertTrue("daily wallpaper row missing", scroll.scrollIntoView(UiSelector().description("Daily new wallpaper")))
        val row = device.wait(Until.findObject(wallpaper()), 10_000)
        assertNotNull("daily wallpaper switch missing", row)
        val before = if (enabled && !rust) workManagerJobs(device) else emptySet()
        val bounds = row.visibleBounds
        device.click(bounds.right - 20, bounds.centerY())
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
        scroll.scrollToBeginning(20)
    }

    private fun workManagerJobs(device: UiDevice): Set<String> {
        val service = "$pkg/androidx.work.impl.background.systemjob.SystemJobService"
        return device.executeShellCommand("dumpsys jobscheduler").lineSequence().filter { service in it }.toSet()
    }
}
