package com.parem.launcher

import android.os.Build
import android.os.SystemClock
import android.util.Log
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.runner.lifecycle.ActivityLifecycleMonitorRegistry
import androidx.test.runner.lifecycle.Stage
import androidx.test.uiautomator.By
import androidx.test.uiautomator.UiDevice
import com.parem.launcher.data.Constants
import com.parem.launcher.data.Prefs
import com.parem.launcher.ui.HomeFragment
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import java.io.File

/** Main thread only. */
internal fun resumedMain(): MainActivity = ActivityLifecycleMonitorRegistry.getInstance()
    .getActivitiesInStage(Stage.RESUMED).filterIsInstance<MainActivity>().single()

internal fun MainActivity.currentHomeFragment(): HomeFragment =
    supportFragmentManager.findFragmentById(R.id.nav_host_fragment)!!.childFragmentManager.primaryNavigationFragment as HomeFragment

/** Skips the role chooser and onboarding; the orchestrator clears prefs before every test. */
internal fun Prefs.skipFirstRun(): Prefs = apply {
    firstOpen = false
    onboardingVersionSeen = Constants.ONBOARDING_VERSION
}

internal fun assumeEmulator() =
    assumeTrue("disposable emulator only", Build.HARDWARE == "ranchu" || Build.PRODUCT.contains("sdk_gphone"))

internal fun waitUntil(message: String, condition: () -> Boolean) {
    val deadline = SystemClock.elapsedRealtime() + 15_000
    while (SystemClock.elapsedRealtime() < deadline) {
        if (condition()) return
        SystemClock.sleep(100)
    }
    assertTrue(message, condition())
}

/** A single real HOME key; verify the destination even if UiAutomator misses its event. */
internal fun pressHomeAndAwaitParem() {
    val instrumentation = InstrumentationRegistry.getInstrumentation()
    val context = instrumentation.targetContext
    val device = UiDevice.getInstance(instrumentation)
    val acknowledged = device.pressHome()
    Log.i("WidgetTestHome", "pressHome returned $acknowledged")
    val deadline = SystemClock.elapsedRealtime() + 15_000
    var resumed = false
    var homeVisible = false
    while (SystemClock.elapsedRealtime() < deadline) {
        instrumentation.runOnMainSync {
            resumed = ActivityLifecycleMonitorRegistry.getInstance().getActivitiesInStage(Stage.RESUMED)
                .any { it is MainActivity }
        }
        homeVisible = device.currentPackageName == context.packageName &&
            device.hasObject(By.pkg(context.packageName).res(context.resources.getResourceName(R.id.homeAppsLayout)))
        if (resumed && homeVisible) return
        SystemClock.sleep(100)
    }
    saveFailureEvidence("widget-home-failure")
    error("HOME did not reach Parem: acknowledged=$acknowledged resumed=$resumed homeVisible=$homeVisible package=${device.currentPackageName}")
}

/**
 * Call it before the failing screen goes away (scenario close, cleanup): a rule would only see the
 * screen after it. The CI scripts pull /data/local/tmp/parem-diag; never throws, so the caller's
 * own failure stays the reported one.
 */
internal fun saveFailureEvidence(name: String) {
    val instrumentation = InstrumentationRegistry.getInstrumentation()
    val device = UiDevice.getInstance(instrumentation)
    val directory = instrumentation.targetContext.getExternalFilesDir(null) ?: return
    runCatching { device.dumpWindowHierarchy(File(directory, "$name.xml")) }
    runCatching { device.takeScreenshot(File(directory, "$name.png")) }
    runCatching {
        device.executeShellCommand("mkdir -p /data/local/tmp/parem-diag")
        device.executeShellCommand("cp ${directory.absolutePath}/$name.* /data/local/tmp/parem-diag/")
    }
}
