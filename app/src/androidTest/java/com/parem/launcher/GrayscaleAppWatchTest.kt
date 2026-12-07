package com.parem.launcher

import android.app.AppOpsManager
import android.app.role.RoleManager
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.os.Build
import android.os.Handler
import android.os.PowerManager
import android.os.Process
import android.os.SystemClock
import android.util.Log
import androidx.core.content.ContextCompat
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.uiautomator.UiDevice
import com.parem.launcher.data.paremPrefs
import com.parem.launcher.helper.GrayscaleController
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Test
import org.junit.runner.RunWith
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit

@RunWith(AndroidJUnit4::class)
class GrayscaleAppWatchTest {
    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val context = instrumentation.targetContext
    private val device = UiDevice.getInstance(instrumentation)

    // Sample between dispatches on the watch's own looper. The positive interactive check
    // also proves that the platform's queue dump identifies this production callback.
    private fun queuedWatchTicks(): Int {
        var count = 0
        val callback = "callback=" + GrayscaleController::class.java.name + "$"
        val looper = GrayscaleController.watchLooper
        val sampled = CountDownLatch(1)
        Handler(looper).post {
            looper.dump({ line -> if (line.contains(callback)) count++ }, "")
            sampled.countDown()
        }
        assertTrue("watch thread did not answer", sampled.await(5, TimeUnit.SECONDS))
        return count
    }

    private fun <T> awaitValue(label: String, expected: T, read: () -> T) {
        val deadline = SystemClock.elapsedRealtime() + 8_000
        var actual = read()
        while (actual != expected && SystemClock.elapsedRealtime() < deadline) {
            SystemClock.sleep(100)
            actual = read()
        }
        Log.i("GrayscaleWatchTest", "$label = $actual")
        assertEquals(label, expected, actual)
    }

    @Test fun screenOffParksWatchAndWakeResumesUntilStopped() {
        assumeTrue("disposable emulator only", Build.HARDWARE == "ranchu" || Build.PRODUCT.contains("sdk_gphone"))
        val power = context.getSystemService(PowerManager::class.java)
        val prefs = context.paremPrefs()
        assumeTrue("requires a fresh grayscale configuration", !GrayscaleController.hasExistingGrayscaleState(context))
        val pkg = context.packageName
        val home = Intent(Intent.ACTION_MAIN).addCategory(Intent.CATEGORY_HOME)
        // The framework resolver is returned when no specific launcher holds Home.
        val previousHome = home.resolveActivity(context.packageManager)?.packageName?.takeUnless { it == "android" }
        val homeRole = RoleManager.ROLE_HOME
        val roles = context.getSystemService(RoleManager::class.java)
        val appOps = context.getSystemService(AppOpsManager::class.java)
        val originalMode = when (appOps.unsafeCheckOpRawNoThrow(AppOpsManager.OPSTR_GET_USAGE_STATS, Process.myUid(), pkg)) {
            AppOpsManager.MODE_ALLOWED -> "allow"
            AppOpsManager.MODE_IGNORED -> "ignore"
            AppOpsManager.MODE_ERRORED -> "deny"
            AppOpsManager.MODE_FOREGROUND -> "foreground"
            else -> "default"
        }
        try {
            device.wakeUp()
            device.executeShellCommand("wm dismiss-keyguard")
            // A newly booted emulator can time out a role request while granting defaults.
            repeat(3) {
                if (!roles.isRoleHeld(homeRole)) device.executeShellCommand("cmd role add-role-holder $homeRole $pkg 1")
            }
            awaitValue("Parem holds Home", true) { roles.isRoleHeld(homeRole) }
            val activity = "$pkg/${MainActivity::class.java.name}"
            val launch = device.executeShellCommand("am start -W -a android.intent.action.MAIN -c android.intent.category.HOME -n $activity")
            assertTrue("Could not start Parem Home: $launch", launch.contains("Status: ok"))
            device.executeShellCommand("appops set $pkg GET_USAGE_STATS allow")
            // Keep another app in front so waking the screen doesn't resume the launcher
            // and stop the session through MainActivity.onResume.
            device.executeShellCommand("am start -W -a android.settings.SETTINGS")
            instrumentation.runOnMainSync { GrayscaleController.startAppWatch(context, System.currentTimeMillis()) }
            awaitValue("interactive queued watch ticks", 1, ::queuedWatchTicks)

            device.sleep()
            awaitValue("screen interactive after sleep", false) { power.isInteractive }
            awaitValue("screen off queued watch ticks", 0, ::queuedWatchTicks)

            // Suppression avoids changing the emulator's actual colour-correction settings.
            prefs.edit().putString(GrayscaleController.KEY_APPS, "com.android.settings")
                .putBoolean(GrayscaleController.KEY_SUPPRESSED, true).commit()
            device.wakeUp()
            device.executeShellCommand("wm dismiss-keyguard")
            device.executeShellCommand("am start -W -a android.settings.DISPLAY_SETTINGS")
            awaitValue("marked Settings in front after wake", true) {
                prefs.getBoolean(GrayscaleController.KEY_APP_FG, false)
            }
            awaitValue("screen on queued watch ticks", 1, ::queuedWatchTicks)

            device.sleep()
            awaitValue("screen interactive after second sleep", false) { power.isInteractive }
            awaitValue("second screen off queued watch ticks", 0, ::queuedWatchTicks)
            // Wake as soon as the watch parks to exercise rapid consecutive transitions.
            device.wakeUp()
            device.executeShellCommand("wm dismiss-keyguard")
            awaitValue("rapid wake queued watch ticks", 1, ::queuedWatchTicks)

            val screenOff = CountDownLatch(1)
            val screenOn = CountDownLatch(1)
            val receiver = object : BroadcastReceiver() {
                override fun onReceive(context: Context, intent: Intent) {
                    if (intent.action == Intent.ACTION_SCREEN_OFF) screenOff.countDown()
                    if (intent.action == Intent.ACTION_SCREEN_ON) screenOn.countDown()
                }
            }
            val filter = IntentFilter(Intent.ACTION_SCREEN_OFF).apply { addAction(Intent.ACTION_SCREEN_ON) }
            ContextCompat.registerReceiver(context, receiver, filter, ContextCompat.RECEIVER_NOT_EXPORTED)
            try {
                device.sleep()
                // Android may coalesce rapid power-button transitions. Wait for the
                // actual OFF delivery before initiating the next ON transition.
                assertTrue("screen-off broadcast missing", screenOff.await(20, TimeUnit.SECONDS))
                awaitValue("queued watch ticks before stop", 0, ::queuedWatchTicks)
                instrumentation.runOnMainSync { GrayscaleController.stopAppWatch() }
                device.wakeUp()
                device.executeShellCommand("wm dismiss-keyguard")
                assertTrue("screen-on broadcast missing", screenOn.await(20, TimeUnit.SECONDS))
            } finally {
                context.unregisterReceiver(receiver)
            }
            assertEquals("stopped session scheduled work after wake", 0, queuedWatchTicks())
        } finally {
            instrumentation.runOnMainSync { GrayscaleController.stopAppWatch() }
            prefs.edit().remove(GrayscaleController.KEY_APPS).remove(GrayscaleController.KEY_APP_FG)
                .remove(GrayscaleController.KEY_SUPPRESSED).commit()
            device.executeShellCommand("appops set $pkg GET_USAGE_STATS $originalMode")
            device.wakeUp()
            device.executeShellCommand("wm dismiss-keyguard")
            // RoleManager's DONT_KILL_APP flag keeps the instrumented process alive during cleanup.
            if (previousHome == null) device.executeShellCommand("cmd role remove-role-holder $homeRole $pkg 1")
            else if (previousHome != pkg) device.executeShellCommand("cmd role add-role-holder $homeRole $previousHome 1")
            device.pressHome()
        }
    }
}
