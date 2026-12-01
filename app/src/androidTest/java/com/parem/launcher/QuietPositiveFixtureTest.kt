package com.parem.launcher

import android.content.ComponentName
import android.content.Context
import android.content.pm.LauncherApps
import android.os.Build
import android.os.Process
import android.os.SystemClock
import android.service.notification.NotificationListenerService
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.uiautomator.UiDevice
import com.parem.launcher.helper.notifications.QuietNotificationListener
import com.parem.launcher.helper.notifications.QuietNotificationsManager
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Test
import org.junit.runner.RunWith

/** Runs only on a fresh CI emulator with the separately installed synthetic launcher app. */
@RunWith(AndroidJUnit4::class)
class QuietPositiveFixtureTest {
    private val context = InstrumentationRegistry.getInstrumentation().targetContext
    private val device = UiDevice.getInstance(InstrumentationRegistry.getInstrumentation())
    private val fixture = "com.parem.quietfixture"
    private val componentName = ComponentName(context, QuietNotificationListener::class.java)
    private val component = componentName.flattenToString()
    private fun listener() = QuietNotificationListener.instance

    private fun waitUntil(message: String, condition: () -> Boolean) {
        val deadline = SystemClock.elapsedRealtime() + 15_000
        while (SystemClock.elapsedRealtime() < deadline) {
            if (condition()) return
            SystemClock.sleep(100)
        }
        assertTrue(message, condition())
    }

    private fun post(mode: String) {
        val output = device.executeShellCommand("am start -W -n $fixture/.FixtureActivity --es mode $mode")
        assertFalse("fixture activity failed: $output", output.contains("Error") || output.contains("Exception"))
    }

    @Test
    fun filtersSyntheticLaunchableAppAndReleasesOnAllowAndDisable() {
        assumeTrue(InstrumentationRegistry.getArguments().getString("quiet_positive_fixture") == "true")
        assertTrue("fixture must run on an emulator", Build.HARDWARE == "ranchu" || Build.PRODUCT.contains("sdk_gphone"))
        assertTrue("fixture requires an initially disabled listener without access", !QuietNotificationsManager.isEnabled(context) && !QuietNotificationsManager.hasAccess(context))
        val launcherApps = context.getSystemService(Context.LAUNCHER_APPS_SERVICE) as LauncherApps
        assertTrue("fixture APK must be installed and launchable", launcherApps.getActivityList(fixture, Process.myUserHandle()).isNotEmpty())
        try {
            QuietNotificationsManager.setEnabled(context, true)
            device.executeShellCommand("cmd notification allow_listener $component")
            waitUntil("listener access was not granted") { QuietNotificationsManager.hasAccess(context) }
            // The system skips a component whose listener called requestUnbind() (turnOff does)
            // until requestRebind() or a reboot, even across reinstalls. Both flavours install as
            // the same debug package, so the earlier fixture or flavour leaves this component skipped.
            // Only this first bind is the test's own; turning Quiet on again below is production code.
            NotificationListenerService.requestRebind(componentName)
            waitUntil("listener did not bind") { listener() != null }

            post("alert1")
            waitUntil("eligible fixture was not snoozed and tracked") {
                listener()?.waiting()?.any { it.packageName == fixture && it.tag == "parem-quiet-alert1" } == true
            }
            val first = listener()!!.waiting().first { it.packageName == fixture && it.tag == "parem-quiet-alert1" }.key
            assertTrue("first fixture was not tracked", first in QuietNotificationsManager.tracked(context).snoozedAt)

            post("call")
            waitUntil("call-category fixture did not remain active") {
                listener()?.activeNotifications?.any { it.packageName == fixture && it.tag == "parem-quiet-call" } == true
            }
            SystemClock.sleep(1_000)
            assertTrue("call-category fixture did not stay active", listener()?.activeNotifications?.any { it.packageName == fixture && it.tag == "parem-quiet-call" } == true)
            assertFalse("call-category fixture was tracked", listener()?.waiting()?.any { it.packageName == fixture && it.tag == "parem-quiet-call" } == true)

            QuietNotificationsManager.setAllowed(context, setOf(fixture))
            waitUntil("allowlist did not release first fixture") { listener()?.activeNotifications?.any { it.key == first } == true }
            assertFalse("allowlisted fixture remained tracked", first in QuietNotificationsManager.tracked(context).snoozedAt)
            QuietNotificationsManager.setAllowed(context, emptySet())

            post("alert2")
            waitUntil("second eligible fixture was not snoozed") {
                listener()?.waiting()?.any { it.packageName == fixture && it.tag == "parem-quiet-alert2" } == true
            }
            val second = listener()!!.waiting().first { it.packageName == fixture && it.tag == "parem-quiet-alert2" }.key
            // The listener decides posts in order, so with alert2 hidden the call's decision is final, not just slow
            assertTrue("call-category fixture was hidden late", listener()?.activeNotifications?.any { it.packageName == fixture && it.tag == "parem-quiet-call" } == true)
            assertFalse("call-category fixture was tracked late", listener()?.waiting()?.any { it.packageName == fixture && it.tag == "parem-quiet-call" } == true)
            QuietNotificationsManager.turnOff(context)
            waitUntil("old listener did not disconnect") { listener() == null }
            assertFalse("turnOff left listener enabled", QuietNotificationsManager.isEnabled(context))
            assertFalse("turnOff left released fixture tracked", second in QuietNotificationsManager.tracked(context).snoozedAt)
            // On this disposable emulator only, inspect system active keys after listener unbind.
            waitUntil("turnOff did not return second fixture") { device.executeShellCommand("cmd notification list").lineSequence().any { it.trim() == second } }

            // From here Quiet comes back through production code only; the test never requests a rebind
            QuietNotificationsManager.turnOn(context)
            waitUntil("turning Quiet on again did not bind the listener") { listener() != null }
            post("alert3")
            waitUntil("eligible fixture was not snoozed after turning Quiet on again") {
                listener()?.waiting()?.any { it.packageName == fixture && it.tag == "parem-quiet-alert3" } == true
            }

            // Turned on again without access: the bind waits for the grant and the user's return to Parem
            QuietNotificationsManager.turnOff(context)
            waitUntil("listener did not disconnect after the second turnOff") { listener() == null }
            device.executeShellCommand("cmd notification disallow_listener $component")
            waitUntil("listener access was not revoked") { !QuietNotificationsManager.hasAccess(context) }
            QuietNotificationsManager.turnOn(context)
            device.executeShellCommand("cmd notification allow_listener $component")
            waitUntil("listener access was not granted again") { QuietNotificationsManager.hasAccess(context) }
            ActivityScenario.launch(MainActivity::class.java).use {
                waitUntil("returning to Parem after the grant did not bind the listener") { listener() != null }
            }
        } finally {
            try {
                // Disable first so cancel/repost cannot be filtered again during cleanup.
                try {
                    QuietNotificationsManager.turnOff(context)
                    waitUntil("listener did not disconnect during cleanup") { listener() == null }
                } finally {
                    device.executeShellCommand("am start -W -n $fixture/.FixtureActivity --es mode cancel")
                }
            } finally {
                try {
                    QuietNotificationsManager.setAllowed(context, emptySet())
                } finally {
                    device.executeShellCommand("cmd notification disallow_listener $component")
                }
            }
        }
    }
}
