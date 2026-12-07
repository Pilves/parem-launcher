package com.parem.launcher

import android.content.ComponentName
import android.content.res.Configuration
import android.graphics.Rect
import android.os.SystemClock
import android.util.Log
import android.view.InputDevice
import android.view.MotionEvent
import android.view.View
import android.view.ViewConfiguration
import android.view.ViewGroup
import android.widget.EditText
import android.widget.ScrollView
import androidx.core.os.bundleOf
import androidx.appcompat.widget.SearchView
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.isVisible
import androidx.navigation.findNavController
import androidx.lifecycle.ViewModelProvider
import androidx.work.OneTimeWorkRequestBuilder
import androidx.work.WorkInfo
import androidx.work.WorkManager
import androidx.test.runner.lifecycle.ActivityLifecycleMonitorRegistry
import androidx.test.runner.lifecycle.Stage
import androidx.recyclerview.widget.RecyclerView
import com.parem.launcher.ui.AppDrawerAdapter
import com.parem.launcher.ui.BottomSheetMenu
import com.parem.launcher.ui.RecentHistoryAdapter
import com.parem.launcher.ui.CreateFolderDialog
import com.parem.launcher.ui.FocusModeDialog
import com.parem.launcher.ui.dismissOnDestroy
import com.google.android.material.bottomsheet.BottomSheetDialog
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.uiautomator.By
import androidx.test.uiautomator.StaleObjectException
import androidx.test.uiautomator.UiDevice
import androidx.test.uiautomator.Until
import com.parem.launcher.data.AppModel
import com.parem.launcher.data.Constants
import com.parem.launcher.data.FolderApp
import com.parem.launcher.data.FolderGroup
import com.parem.launcher.data.Prefs
import com.parem.launcher.helper.isAccessServiceEnabled
import com.parem.launcher.helper.formattedTimeSpent
import com.parem.launcher.helper.AppOpenCounter
import com.parem.launcher.helper.FocusModeManager
import com.parem.launcher.helper.GrayscaleController
import com.parem.launcher.helper.WallpaperWorker
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Assert.fail
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TestName
import java.io.ByteArrayOutputStream
import java.util.Locale
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicInteger
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class SmokeTest {

    @get:Rule
    val testName = TestName()

    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val device = UiDevice.getInstance(instrumentation)
    private val context = instrumentation.targetContext
    private val pkg = context.packageName

    // Resolved from the installed APK's own resource table: whether the debug
    // applicationId suffix shows up in accessibility resource ids is not guessed
    private val homeId = context.resources.getResourceName(R.id.homeAppsLayout)
    private val searchId = context.resources.getResourceName(R.id.search)

    @Before
    fun setUp() {
        // clearPackageData wiped prefs: skip the role chooser and onboarding
        Prefs(context).apply {
            firstOpen = false
            onboardingVersionSeen = Constants.ONBOARDING_VERSION
        }
        val out = device.executeShellCommand(
            "cmd package set-home-activity $pkg/${MainActivity::class.java.name}"
        )
        Log.i(TAG, "set-home-activity: ${out.trim()}; ids: $homeId, $searchId")
        device.pressHome()
        // checkTheme() may recreate the activity right after start, so wait on views
        assertTrue(
            "home layout not shown",
            device.wait(Until.hasObject(By.res(homeId)), TIMEOUT)
        )
    }

    @Test
    fun firstRunTipsSkipUnchangedLayoutAndFollowPromptChanges() {
        val prefs = Prefs(context)
        val originalSwipe = prefs.homeGuidanceSwipe
        val originalLongPress = prefs.homeGuidanceLongPress
        fun activity() = ActivityLifecycleMonitorRegistry.getInstance()
            .getActivitiesInStage(Stage.RESUMED).filterIsInstance<MainActivity>().single()
        fun setRole(value: Boolean) {
            ViewModelProvider(activity())[MainViewModel::class.java].isParemDefault.value = value
        }
        fun tips() = activity().findViewById<android.widget.TextView>(R.id.firstRunTips)
        try {
            instrumentation.runOnMainSync {
                prefs.homeGuidanceSwipe = true
                prefs.homeGuidanceLongPress = true
                setRole(true)
            }
            device.waitForIdle()
            instrumentation.runOnMainSync {
                assertTrue("tips should be visible", tips().isVisible)
                assertFalse("tips must finish their first layout", tips().isLayoutRequested)
                setRole(true)
                assertFalse("unchanged tips requested layout", tips().isLayoutRequested)
                prefs.homeGuidanceLongPress = false
                setRole(true)
                assertTrue("changed visible tips must request layout", tips().isLayoutRequested)
            }
            device.waitForIdle()
            instrumentation.runOnMainSync {
                prefs.homeGuidanceSwipe = false
                setRole(true)
            }
            device.waitForIdle()
            instrumentation.runOnMainSync {
                assertFalse("cleared tips remain visible", tips().isVisible)
                val apps = activity().findViewById<View>(R.id.homeAppsLayout)
                assertFalse("home must finish layout", apps.isLayoutRequested)
                setRole(true)
                assertFalse("unchanged cleared tips requested layout", apps.isLayoutRequested)
                setRole(false)
            }
            device.waitForIdle()
            var bannerPadding = 0
            instrumentation.runOnMainSync {
                assertTrue("default prompt missing", activity().findViewById<View>(R.id.setDefaultLauncher).isVisible)
                bannerPadding = activity().findViewById<View>(R.id.homeAppsLayout).paddingBottom
                setRole(true)
            }
            device.waitForIdle()
            instrumentation.runOnMainSync {
                assertFalse("default prompt remains", activity().findViewById<View>(R.id.setDefaultLauncher).isVisible)
                assertTrue("hidden prompt still reserves space", activity().findViewById<View>(R.id.homeAppsLayout).paddingBottom < bannerPadding)
                prefs.homeGuidanceSwipe = true
                prefs.homeGuidanceLongPress = true
                setRole(true)
            }
            device.waitForIdle()
            device.setOrientationLandscape()
            assertTrue("home missing after rotation", device.wait(Until.hasObject(By.res(homeId)), TIMEOUT))
            device.waitForIdle()
            instrumentation.runOnMainSync {
                setRole(true)
                assertTrue("tips missing after rotation", tips().isVisible)
                assertEquals(context.getString(R.string.home_guidance_swipe) + "\n" + context.getString(R.string.home_guidance_long_press), tips().text.toString())
            }
            device.waitForIdle()
            instrumentation.runOnMainSync {
                val margin = (tips().layoutParams as ViewGroup.MarginLayoutParams).bottomMargin
                val required = tips().height + margin + (8 * context.resources.displayMetrics.density).toInt()
                assertTrue("rotated tips lack reserved space", activity().findViewById<View>(R.id.homeAppsLayout).paddingBottom >= required)
            }
        } finally {
            device.setOrientationNatural()
            instrumentation.runOnMainSync {
                prefs.homeGuidanceSwipe = originalSwipe
                prefs.homeGuidanceLongPress = originalLongPress
            }
        }
    }

    @Test
    fun drawerGuidanceCountsLaunchOpensNotRecreation() {
        val prefs = Prefs(context)
        context.getSharedPreferences(Prefs.PREFS_NAME, android.content.Context.MODE_PRIVATE).edit()
            .putBoolean("HOME_GUIDANCE_NEW_INSTALL", true)
            .putInt("SEARCH_HINT_OPENS", 4).commit()
        prefs.autoShowKeyboard = false
        openDrawer()
        fun tip() = By.res(context.resources.getResourceName(R.id.appDrawerTip)).text(context.getString(R.string.drawer_guidance))
        assertTrue("fifth-open tip missing", device.wait(Until.hasObject(tip()), TIMEOUT))
        assertEquals(5, prefs.searchHintOpens)
        instrumentation.runOnMainSync {
            ActivityLifecycleMonitorRegistry.getInstance().getActivitiesInStage(Stage.RESUMED)
                .filterIsInstance<MainActivity>().single().recreate()
        }
        assertTrue("drawer missing after recreation", device.wait(Until.hasObject(By.res(searchId)), TIMEOUT))
        assertEquals("recreation counted as another open", 5, prefs.searchHintOpens)
        assertTrue("fifth-open tip lost on recreation", device.wait(Until.hasObject(tip()), TIMEOUT))
        device.pressBack()
        assertTrue(device.wait(Until.hasObject(By.res(homeId)), TIMEOUT))
        openDrawer()
        assertEquals(6, prefs.searchHintOpens)
        assertFalse("tip survived into examples", device.hasObject(tip()))
    }

    @Test
    fun drawerOpenWithoutSwipeDismissesSwipeGuidance() {
        val prefs = Prefs(context)
        prefs.autoShowKeyboard = false
        prefs.homeGuidanceSwipe = true
        instrumentation.runOnMainSync {
            val activity = ActivityLifecycleMonitorRegistry.getInstance().getActivitiesInStage(Stage.RESUMED)
                .filterIsInstance<MainActivity>().single()
            val host = activity.supportFragmentManager.findFragmentById(R.id.nav_host_fragment)!!
            val fragment = host.childFragmentManager.primaryNavigationFragment as com.parem.launcher.ui.HomeFragment
            fragment.showAppList(Constants.FLAG_LAUNCH_APP)
        }
        assertTrue(device.wait(Until.hasObject(By.res(searchId)), TIMEOUT))
        assertFalse("non-swipe drawer open did not dismiss swipe guidance", prefs.homeGuidanceSwipe)
        device.pressBack()
        assertTrue(device.wait(Until.hasObject(By.res(homeId)), TIMEOUT))
        prefs.homeGuidanceSwipe = true
        openDrawer()
        assertFalse("successful swipe did not dismiss swipe guidance", prefs.homeGuidanceSwipe)
    }

    @Test
    fun appPickerDoesNotDismissDrawerGuidance() {
        val prefs = Prefs(context)
        prefs.autoShowKeyboard = false
        prefs.homeGuidanceSwipe = true
        instrumentation.runOnMainSync {
            val activity = ActivityLifecycleMonitorRegistry.getInstance().getActivitiesInStage(Stage.RESUMED)
                .filterIsInstance<MainActivity>().single()
            val host = activity.supportFragmentManager.findFragmentById(R.id.nav_host_fragment)!!
            val fragment = host.childFragmentManager.primaryNavigationFragment as com.parem.launcher.ui.HomeFragment
            fragment.showAppList(Constants.FLAG_SET_CLOCK_APP)
        }
        assertTrue(device.wait(Until.hasObject(By.res(searchId)), TIMEOUT))
        assertTrue("app picker dismissed drawer guidance", prefs.homeGuidanceSwipe)
    }

    @Test
    fun settingsFromHomeAndDrawerDismissesLongPressGuidance() {
        val prefs = Prefs(context)
        prefs.autoShowKeyboard = false
        val settings = By.res(context.resources.getResourceName(R.id.scrollView))
        fun navigate(action: Int) = instrumentation.runOnMainSync {
            val activity = ActivityLifecycleMonitorRegistry.getInstance().getActivitiesInStage(Stage.RESUMED)
                .filterIsInstance<MainActivity>().single()
            activity.findNavController(R.id.nav_host_fragment).navigate(action)
        }
        prefs.homeGuidanceLongPress = true
        navigate(R.id.action_mainFragment_to_settingsFragment)
        assertTrue("settings did not open from home", device.wait(Until.hasObject(settings), TIMEOUT))
        assertFalse("settings from home did not dismiss guidance", prefs.homeGuidanceLongPress)
        device.pressBack()
        assertTrue(device.wait(Until.hasObject(By.res(homeId)), TIMEOUT))
        openDrawer()
        prefs.homeGuidanceLongPress = true
        navigate(R.id.action_appListFragment_to_settingsFragment2)
        assertTrue("settings did not open from drawer", device.wait(Until.hasObject(settings), TIMEOUT))
        assertFalse("settings from drawer did not dismiss guidance", prefs.homeGuidanceLongPress)
    }

    @Test
    fun emptyHomeShowsOneHintAndKeepsFilledSlots() {
        val prefs = Prefs(context)
        device.executeShellCommand("mkdir -p $DIAG_DIR")
        fun home(block: (MainActivity, com.parem.launcher.ui.home.HomeSlotsController) -> Unit) {
            instrumentation.runOnMainSync {
                val activity = ActivityLifecycleMonitorRegistry.getInstance()
                    .getActivitiesInStage(Stage.RESUMED).filterIsInstance<MainActivity>().single()
                val host = activity.supportFragmentManager.findFragmentById(R.id.nav_host_fragment)!!
                val fragment = host.childFragmentManager.primaryNavigationFragment as com.parem.launcher.ui.HomeFragment
                block(activity, fragment.slotsController!!)
            }
        }
        home { _, slots ->
            prefs.homeAppsNum = 4
            slots.populateHomeScreen(false)
            assertEquals(View.VISIBLE, slots.homeAppViews[0].visibility)
            assertEquals(context.getString(R.string.long_press_to_select_app), slots.homeAppViews[0].hint.toString())
            assertEquals(context.getString(R.string.long_press_to_select_app), slots.homeAppViews[0].contentDescription.toString())
            assertTrue(slots.homeAppViews.drop(1).all { it.visibility == View.GONE })
        }
        device.waitForIdle()
        device.executeShellCommand("screencap -p $DIAG_DIR/empty-home-first.png")
        assertTrue(device.executeShellCommand("ls $DIAG_DIR/empty-home-first.png").contains("empty-home-first.png"))
        home { _, slots ->
            prefs.setHomeAppName(1, "Settings")
            prefs.setHomeAppPackage(1, "com.android.settings")
            prefs.setHomeAppUser(1, android.os.Process.myUserHandle().toString())
            slots.populateHomeScreen(false)
            assertEquals("Settings", slots.homeAppViews[0].text.toString())
            assertEquals(View.VISIBLE, slots.homeAppViews[1].visibility)
            assertTrue(slots.homeAppViews.drop(2).all { it.visibility == View.GONE })
        }
        device.waitForIdle()
        device.executeShellCommand("screencap -p $DIAG_DIR/empty-home-one-slot.png")
        assertTrue(device.executeShellCommand("ls $DIAG_DIR/empty-home-one-slot.png").contains("empty-home-one-slot.png"))
        home { _, slots ->
            prefs.setHomeAppName(3, "Example")
            prefs.setHomeAppUrl(3, "https://example.com")
            slots.populateHomeScreen(false)
            assertEquals(View.VISIBLE, slots.homeAppViews[1].visibility)
            assertEquals(View.VISIBLE, slots.homeAppViews[2].visibility)
            assertEquals("Example", slots.homeAppViews[2].text.toString())
            com.parem.launcher.helper.FolderManager(context).createFolder(4, "Folder", emptyList())
            slots.populateHomeScreen(false)
            assertEquals(View.VISIBLE, slots.homeAppViews[3].visibility)
            assertEquals("Folder", slots.homeAppViews[3].text.toString())
            prefs.homeLayoutLocked = true
            slots.populateHomeScreen(false)
            assertEquals(View.GONE, slots.homeAppViews[1].visibility)
            assertEquals(View.VISIBLE, slots.homeAppViews[2].visibility)
        }
    }

    @Test
    fun removingAndUndoingLastSlotRestoresTheHintAndApp() {
        val prefs = Prefs(context)
        prefs.setHomeAppName(1, "Settings")
        prefs.setHomeAppPackage(1, "com.android.settings")
        prefs.setHomeAppUser(1, android.os.Process.myUserHandle().toString())
        instrumentation.runOnMainSync {
            val activity = ActivityLifecycleMonitorRegistry.getInstance()
                .getActivitiesInStage(Stage.RESUMED).filterIsInstance<MainActivity>().single()
            val host = activity.supportFragmentManager.findFragmentById(R.id.nav_host_fragment)!!
            val fragment = host.childFragmentManager.primaryNavigationFragment as com.parem.launcher.ui.HomeFragment
            fragment.slotsController!!.apply { populateHomeScreen(false); showHomeSlotMenu(1) }
        }
        val remove = device.wait(Until.findObject(By.text(context.getString(R.string.app_menu_remove_home))), TIMEOUT)
        assertNotNull("Remove from home missing", remove)
        remove.click()
        val undoId = context.resources.getResourceName(com.google.android.material.R.id.snackbar_action)
        val undo = device.wait(Until.findObject(By.res(undoId)), TIMEOUT)
        if (undo == null) fail("Undo missing\n${screenDiagnostics()}")
        assertTrue("empty hint missing after removal", device.wait(Until.hasObject(
            By.desc(context.getString(R.string.long_press_to_select_app))), TIMEOUT))
        undo.click()
        assertTrue("app not restored", device.wait(Until.hasObject(By.text("Settings")), TIMEOUT))
        assertEquals("com.android.settings", prefs.getHomeAppPackage(1))
    }

    @Test
    fun drawerSearchHasEqualGuttersAndRoomForRename() {
        openDrawer()
        device.waitForIdle()
        device.executeShellCommand("mkdir -p $DIAG_DIR")
        device.executeShellCommand("screencap -p $DIAG_DIR/drawer-search.png")
        assertTrue(device.executeShellCommand("ls $DIAG_DIR/drawer-search.png").contains("drawer-search.png"))
        instrumentation.runOnMainSync {
            val activity = ActivityLifecycleMonitorRegistry.getInstance()
                .getActivitiesInStage(Stage.RESUMED).filterIsInstance<MainActivity>().single()
            val search = activity.findViewById<SearchView>(R.id.search)
            val params = search.layoutParams as android.view.ViewGroup.MarginLayoutParams
            if (context.resources.configuration.orientation == Configuration.ORIENTATION_PORTRAIT) {
                val gutter = (20 * context.resources.displayMetrics.density + .5f).toInt()
                assertEquals(gutter, params.marginStart)
                assertEquals(gutter, params.marginEnd)
            } else {
                assertEquals(0, params.marginStart)
                assertEquals(0, params.marginEnd)
            }
            activity.findNavController(R.id.nav_host_fragment).popBackStack()
        }
        assertTrue("home did not return", device.wait(Until.hasObject(By.res(homeId)), TIMEOUT))
        instrumentation.runOnMainSync {
            val activity = ActivityLifecycleMonitorRegistry.getInstance()
                .getActivitiesInStage(Stage.RESUMED).filterIsInstance<MainActivity>().single()
            activity.findNavController(R.id.nav_host_fragment).navigate(R.id.appListFragment,
                bundleOf(Constants.Key.FLAG to Constants.FLAG_SET_HOME_APP_1,
                    Constants.Key.RENAME to true, Constants.Key.QUERY to "New name"))
        }
        val renameId = context.resources.getResourceName(R.id.appRename)
        assertTrue("rename action did not appear", device.wait(Until.hasObject(By.res(renameId)), TIMEOUT))
        val deadline = SystemClock.elapsedRealtime() + TIMEOUT
        var separated = false
        while (!separated && SystemClock.elapsedRealtime() < deadline) {
            instrumentation.runOnMainSync {
                val activity = ActivityLifecycleMonitorRegistry.getInstance()
                    .getActivitiesInStage(Stage.RESUMED).filterIsInstance<MainActivity>().single()
                val search = activity.findViewById<View>(R.id.search)
                val rename = activity.findViewById<View>(R.id.appRename)
                separated = search.width > 0 && rename.width > 0 &&
                    (search.right <= rename.left || rename.right <= search.left)
            }
            if (!separated) SystemClock.sleep(100)
        }
        if (!separated) fail("search overlaps rename\n${screenDiagnostics()}")
    }

    @Test
    fun wallpaperWorkRunsAndPeriodicJobIsScheduledWithoutForegroundService() {
        val prefs = Prefs(context)
        prefs.dailyWallpaper = false // Exercise the real worker without an HTTP dependency.
        val manager = WorkManager.getInstance(context)
        val request = OneTimeWorkRequestBuilder<WallpaperWorker>().build()
        try {
            manager.enqueue(request).result.get()
            val deadline = SystemClock.elapsedRealtime() + 30_000
            var state: WorkInfo.State? = null
            while (SystemClock.elapsedRealtime() < deadline) {
                state = manager.getWorkInfoById(request.id).get()?.state
                if (state?.isFinished == true) break
                SystemClock.sleep(100)
            }
            assertEquals("WallpaperWorker did not complete", WorkInfo.State.SUCCEEDED, state)

            instrumentation.runOnMainSync {
                val activity = ActivityLifecycleMonitorRegistry.getInstance()
                    .getActivitiesInStage(Stage.RESUMED).filterIsInstance<MainActivity>().single()
                ViewModelProvider(activity)[MainViewModel::class.java].setWallpaperWorker()
            }
            val scheduleDeadline = SystemClock.elapsedRealtime() + 10_000
            var scheduled = false
            while (!scheduled && SystemClock.elapsedRealtime() < scheduleDeadline) {
                scheduled = manager.getWorkInfosForUniqueWork(Constants.WALLPAPER_WORKER_NAME).get()
                    .any { !it.state.isFinished }
                if (!scheduled) SystemClock.sleep(100)
            }
            assertTrue("periodic wallpaper job not scheduled", scheduled)
        } finally {
            manager.cancelWorkById(request.id).result.get()
            manager.cancelUniqueWork(Constants.WALLPAPER_WORKER_NAME).result.get()
        }
    }

    @Test
    fun hiddenDrawerKeepsQueryWhenItsAppListReloads() {
        val alpha = AppModel("Alpha Fixture", null, "fixture.alpha", null, false, android.os.Process.myUserHandle())
        val beta = AppModel("Beta Fixture", null, "fixture.beta", null, false, android.os.Process.myUserHandle())
        lateinit var model: MainViewModel
        instrumentation.runOnMainSync {
            val activity = ActivityLifecycleMonitorRegistry.getInstance()
                .getActivitiesInStage(Stage.RESUMED).filterIsInstance<MainActivity>().single()
            model = ViewModelProvider(activity)[MainViewModel::class.java]
            model.hiddenApps.value = listOf(alpha, beta)
            activity.findNavController(R.id.nav_host_fragment).navigate(
                R.id.appListFragment, bundleOf(Constants.Key.FLAG to Constants.FLAG_HIDDEN_APPS))
        }
        val field = device.wait(Until.findObject(By.res(
            context.resources.getResourceName(androidx.appcompat.R.id.search_src_text))), TIMEOUT)
        assertNotNull("hidden drawer search missing", field)
        field.text = "Alpha Fixture"
        assertTrue("filtered hidden app missing", device.wait(Until.hasObject(By.text("Alpha Fixture")), TIMEOUT))
        instrumentation.runOnMainSync { model.hiddenApps.value = listOf(beta) }
        assertTrue("reloaded hidden drawer did not reapply query", device.wait(
            Until.hasObject(By.text(context.getString(R.string.no_apps_found))), TIMEOUT))
        assertFalse("unrelated app shown after reload", device.hasObject(By.text("Beta Fixture")))
    }

    @Test
    fun pickerEnterWaitsForTheMatchingResults() {
        val fixture = AppModel("Alpha Fixture", null, "com.android.settings", null, false, android.os.Process.myUserHandle())
        lateinit var model: MainViewModel
        instrumentation.runOnMainSync {
            val activity = ActivityLifecycleMonitorRegistry.getInstance()
                .getActivitiesInStage(Stage.RESUMED).filterIsInstance<MainActivity>().single()
            model = ViewModelProvider(activity)[MainViewModel::class.java]
            activity.findNavController(R.id.nav_host_fragment).navigate(
                R.id.appListFragment, bundleOf(Constants.Key.FLAG to Constants.FLAG_SET_HOME_APP_1))
            model.appList.value = listOf(fixture)
        }
        assertTrue("picker fixture missing", device.wait(Until.hasObject(By.text("Alpha Fixture")), TIMEOUT))
        instrumentation.runOnMainSync {
            val activity = ActivityLifecycleMonitorRegistry.getInstance()
                .getActivitiesInStage(Stage.RESUMED).filterIsInstance<MainActivity>().single()
            activity.findViewById<SearchView>(R.id.search).setQuery("Alpha Fixture", true)
        }
        val deadline = SystemClock.elapsedRealtime() + TIMEOUT
        while (Prefs(context).getHomeAppPackage(1) != "com.android.settings" && SystemClock.elapsedRealtime() < deadline)
            SystemClock.sleep(100)
        assertEquals("immediate Enter was lost", "com.android.settings", Prefs(context).getHomeAppPackage(1))
    }

    @SingleDevice
    @Test
    fun enterCancelsAutoLaunchAlreadyPostedForTheSameResult() {
        val clicks = AtomicInteger()
        val done = CountDownLatch(1)
        val alpha = AppModel("Alpha Fixture", null, "fixture.alpha", null, false, android.os.Process.myUserHandle())
        val beta = AppModel("Beta Fixture", null, "fixture.beta", null, false, android.os.Process.myUserHandle())
        lateinit var adapter: AppDrawerAdapter
        instrumentation.runOnMainSync {
            adapter = AppDrawerAdapter(Constants.FLAG_LAUNCH_APP, android.view.Gravity.START,
                appClickListener = { _, _ -> clicks.incrementAndGet() }, appLongPressListener = {})
            adapter.onFilterCommitted = { query ->
                if (query == "Alpha Fixture") {
                    // Queue Enter first. The adapter posts its auto-launch after this callback.
                    android.os.Handler(android.os.Looper.getMainLooper()).post {
                        adapter.suppressAutoLaunchForQuery(query)
                        adapter.launchFirstInList()
                        // This runs after the already-posted auto-launch.
                        android.os.Handler(android.os.Looper.getMainLooper()).post { done.countDown() }
                    }
                }
            }
            adapter.setAppList(mutableListOf(alpha, beta), emptySet())
            adapter.filter.filter("Alpha Fixture")
        }
        assertTrue("controlled launch sequence did not finish", done.await(10, TimeUnit.SECONDS))
        assertEquals("posted auto-launch was not cancelled", 1, clicks.get())
    }

    @Test
    fun quickActionAndSettingPrefixesDoNotAutoLaunchSingleApp() {
        Prefs(context).autoLaunchSingleMatch = true
        val handle = android.os.Process.myUserHandle()
        openDrawer()
        fun showFixture(label: String) {
            instrumentation.runOnMainSync {
                val activity = ActivityLifecycleMonitorRegistry.getInstance()
                    .getActivitiesInStage(Stage.RESUMED).filterIsInstance<MainActivity>().single()
                ViewModelProvider(activity)[MainViewModel::class.java].appList.value = listOf(
                    AppModel(label, null, "com.android.settings", null, false, handle))
            }
        }
        val search = device.wait(Until.findObject(By.res(
            context.resources.getResourceName(androidx.appcompat.R.id.search_src_text))), TIMEOUT)
        assertNotNull("drawer search missing", search)
        for ((query, label) in listOf("e" to "Eventual Fixture", "ev" to "Eventual Fixture", "s" to "Resource Fixture", "so" to "Resource Fixture")) {
            showFixture(label)
            search.text = query
            assertTrue("single matching fixture missing for $query", device.wait(Until.hasObject(By.text(label)), TIMEOUT))
            SystemClock.sleep(1_000) // Allow the posted auto-launch to run if its guard is broken.
            assertEquals("$query unexpectedly launched the app", pkg, device.currentPackageName)
        }
        showFixture("Zzz Fixture")
        search.text = "zzz"
        assertTrue("unrelated single match did not auto-launch", device.wait(
            Until.hasObject(By.pkg("com.android.settings").depth(0)), TIMEOUT))
    }

    @Test
    fun matchingAppPrefixesStillAutoLaunchForSettingsNames() {
        Prefs(context).autoLaunchSingleMatch = true
        val handle = android.os.Process.myUserHandle()
        for ((query, label) in listOf("clo" to "Clock", "wea" to "Weather", "set" to "Settings")) {
            device.pressHome()
            assertTrue(device.wait(Until.hasObject(By.res(homeId)), TIMEOUT))
            openDrawer()
            instrumentation.runOnMainSync {
                val activity = ActivityLifecycleMonitorRegistry.getInstance()
                    .getActivitiesInStage(Stage.RESUMED).filterIsInstance<MainActivity>().single()
                ViewModelProvider(activity)[MainViewModel::class.java].appList.value = listOf(
                    AppModel(label, null, "com.android.settings", null, false, handle))
            }
            val search = checkNotNull(device.wait(Until.findObject(By.res(
                context.resources.getResourceName(androidx.appcompat.R.id.search_src_text))), TIMEOUT))
            search.text = query
            assertTrue("$label did not auto-launch for $query", device.wait(
                Until.hasObject(By.pkg("com.android.settings").depth(0)), TIMEOUT))
        }
    }

    @SingleDevice
    @Test
    fun changedQueryCancelsPostedAutoLaunch() {
        val clicks = AtomicInteger()
        val done = CountDownLatch(1)
        var currentQuery = "zzz"
        val fixture = AppModel("Zzz Fixture", null, "fixture.zzz", null, false, android.os.Process.myUserHandle())
        lateinit var adapter: AppDrawerAdapter
        instrumentation.runOnMainSync {
            adapter = AppDrawerAdapter(Constants.FLAG_LAUNCH_APP, android.view.Gravity.START,
                appClickListener = { _, _ -> clicks.incrementAndGet() }, appLongPressListener = {})
            adapter.autoLaunchGuard = { query, _ -> query == currentQuery }
            adapter.onFilterCommitted = { query ->
                if (query == "zzz") {
                    android.os.Handler(android.os.Looper.getMainLooper()).post {
                        currentQuery = "ev"
                        android.os.Handler(android.os.Looper.getMainLooper()).post { done.countDown() }
                    }
                }
            }
            adapter.setAppList(mutableListOf(fixture), emptySet())
            adapter.filter.filter("zzz")
        }
        assertTrue("controlled launch sequence did not finish", done.await(10, TimeUnit.SECONDS))
        assertEquals("stale posted result launched after the query changed", 0, clicks.get())
    }

    @Test
    fun immediateEnterLaunchesSingleResultOnlyOnceWithAutoLaunchEnabled() {
        Prefs(context).autoLaunchSingleMatch = true
        val before = AppOpenCounter.getCounts(context)["com.android.settings"] ?: 0
        openDrawer()
        var settingsLoaded = false
        val loadDeadline = SystemClock.elapsedRealtime() + TIMEOUT
        while (!settingsLoaded && SystemClock.elapsedRealtime() < loadDeadline) {
            instrumentation.runOnMainSync {
                val activity = ActivityLifecycleMonitorRegistry.getInstance()
                    .getActivitiesInStage(Stage.RESUMED).filterIsInstance<MainActivity>().single()
                settingsLoaded = ViewModelProvider(activity)[MainViewModel::class.java].appList.value
                    ?.any { it.appPackage == "com.android.settings" && it.appLabel == "Settings" } == true
            }
            if (!settingsLoaded) SystemClock.sleep(100)
        }
        if (!settingsLoaded) fail("Settings missing from loaded app list\n${screenDiagnostics()}")
        instrumentation.runOnMainSync {
            val activity = ActivityLifecycleMonitorRegistry.getInstance()
                .getActivitiesInStage(Stage.RESUMED).filterIsInstance<MainActivity>().single()
            activity.findViewById<SearchView>(R.id.search).setQuery("Settings", true)
        }
        val deadline = SystemClock.elapsedRealtime() + TIMEOUT
        while ((AppOpenCounter.getCounts(context)["com.android.settings"] ?: 0) == before &&
            SystemClock.elapsedRealtime() < deadline) SystemClock.sleep(100)
        // Let a wrongly posted second auto-launch run before checking the count.
        SystemClock.sleep(1_000)
        assertEquals("immediate Enter launched Settings more than once", before + 1,
            AppOpenCounter.getCounts(context)["com.android.settings"] ?: 0)
    }

    @Test
    fun launcherIsHome() {
        assertTrue(device.wait(Until.hasObject(By.res(homeId)), TIMEOUT))
        assertEquals(pkg, device.currentPackageName)
    }

    @Test
    fun swipeUpOpensDrawer() {
        openDrawer()
    }

    @SingleDevice
    @Test
    fun recentAppTapPassesItsLabelAsLaunchSource() {
        instrumentation.runOnMainSync {
            val activity = ActivityLifecycleMonitorRegistry.getInstance()
                .getActivitiesInStage(Stage.RESUMED).filterIsInstance<MainActivity>().single()
            val app = AppModel("Recent Fixture", null, "fixture.recent", null, false, android.os.Process.myUserHandle())
            var clickedApp: AppModel? = null
            var clickedView: View? = null
            val adapter = RecentHistoryAdapter(android.view.Gravity.START,
                onApp = { model, view -> clickedApp = model; clickedView = view }, onQuery = {})
            adapter.submit(listOf(RecentHistoryAdapter.Row.App(app)))
            val parent = RecyclerView(activity).apply { layoutManager = androidx.recyclerview.widget.LinearLayoutManager(activity) }
            val holder = adapter.onCreateViewHolder(parent, 1)
            adapter.onBindViewHolder(holder, 1)
            holder.itemView.performClick()
            assertEquals(app, clickedApp)
            assertTrue("recent app label was not passed as launch source", clickedView === holder.itemView)
        }
    }

    @Test
    fun sheetOptionCapturesLabelBoundsBeforeDismissal() {
        val done = CountDownLatch(1)
        var bounds: Rect? = null
        instrumentation.runOnMainSync {
            val activity = ActivityLifecycleMonitorRegistry.getInstance()
                .getActivitiesInStage(Stage.RESUMED).filterIsInstance<MainActivity>().single()
            BottomSheetMenu(activity).optionWithSource("Fixture source") {
                bounds = it
                done.countDown()
            }.show()
        }
        val row = device.wait(Until.findObject(By.desc("Fixture source")), TIMEOUT)
        assertNotNull("sheet row was not shown", row)
        row!!.click()
        assertTrue("sheet action was not invoked", done.await(5, TimeUnit.SECONDS))
        assertTrue("label bounds were not captured before dismissal", bounds?.isEmpty == false)
    }

    @Test
    fun drawerClosesAfterPullPastThresholdWithReleaseVelocity() {
        Prefs(context).autoShowKeyboard = false
        openDrawer()
        val bounds = Rect()
        instrumentation.runOnMainSync {
            val activity = ActivityLifecycleMonitorRegistry.getInstance()
                .getActivitiesInStage(Stage.RESUMED).filterIsInstance<MainActivity>().single()
            val list = activity.findViewById<RecyclerView>(R.id.recyclerView)
            list.scrollToPosition(0)
            assertTrue("drawer list has no visible bounds", list.getGlobalVisibleRect(bounds))
        }
        device.waitForIdle()
        val density = context.resources.displayMetrics.density
        val startY = bounds.top + (12 * density).toInt()
        val endY = minOf(bounds.bottom - 1, startY + (190 * density).toInt())
        assertTrue("drawer list too short for pull test", endY - startY > 100 * density)
        // 100 steps is approximately 500 ms; ACTION_UP retains fling velocity.
        device.swipe(bounds.centerX(), startY, bounds.centerX(), endY, 100)
        assertTrue("drawer stayed open after a threshold pull", device.wait(Until.hasObject(By.res(homeId)), TIMEOUT))
        assertFalse("drawer search remained visible", device.hasObject(By.res(searchId)))
    }

    @Test
    fun omniboxLaunchesApp() {
        openDrawer()
        // R.id.search is the SearchView container; setText only works on its inner field
        val field = device.wait(
            Until.findObject(By.res("${searchId.substringBefore(':')}:id/search_src_text")),
            TIMEOUT
        )
        assertNotNull("search field not found", field)
        field.click()
        field.text = "Settings"
        // Filtering and list submission are asynchronous. Do not submit an old row.
        // Newly installed apps carry the existing decorative star in their row label.
        val settingsRow = By.res(context.resources.getResourceName(R.id.appTitle))
            .text(java.util.regex.Pattern.compile("^Settings(?: ✦)?$"))
        val ready = device.wait(Until.hasObject(By.pkg(SETTINGS_PKG).depth(0)), 500L)
            || device.wait(Until.hasObject(settingsRow), TIMEOUT)
        if (ready && device.currentPackageName != SETTINGS_PKG) device.pressEnter()
        val launched = device.wait(Until.hasObject(By.pkg(SETTINGS_PKG).depth(0)), TIMEOUT)
        if (!launched) {
            val hierarchy = ByteArrayOutputStream()
            device.dumpWindowHierarchy(hierarchy)
            assertTrue("Settings not launched; package=${device.currentPackageName}; " +
                hierarchy.toString("UTF-8"), false)
        }
    }

    @Test
    fun drawerHintStaysBelowSearchAtNormalAndLargeFont() {
        val originalScale = device.executeShellCommand("settings get system font_scale").trim()
        try {
            for (scale in listOf("1.0", "2.0")) {
                device.executeShellCommand("settings put system font_scale $scale")
                device.pressHome()
                assertTrue(device.wait(Until.hasObject(By.res(homeId)), TIMEOUT))
                openDrawer()
                val field = device.wait(Until.findObject(By.res(
                    context.resources.getResourceName(androidx.appcompat.R.id.search_src_text)
                )), TIMEOUT)
                assertNotNull("search field missing at scale $scale", field)
                field.text = "focus"
                val tip = device.wait(Until.findObject(By.res(
                    context.resources.getResourceName(R.id.appDrawerTip)
                ).textContains("Focus")), TIMEOUT)
                assertNotNull("settings hint missing at scale $scale", tip)
                assertTrue("hint overlaps search at scale $scale",
                    tip.visibleBounds.top >= field.visibleBounds.bottom)
            }
        } finally {
            if (originalScale == "null") device.executeShellCommand("settings delete system font_scale")
            else device.executeShellCommand("settings put system font_scale $originalScale")
        }
    }

    @Test
    fun focusSearchKeepsResultsAboveKeyboard() {
        var sheet: BottomSheetDialog? = null
        try {
            device.waitForIdle(TIMEOUT)
            instrumentation.runOnMainSync {
                val activity = ActivityLifecycleMonitorRegistry.getInstance()
                    .getActivitiesInStage(Stage.RESUMED).filterIsInstance<MainActivity>().single()
                sheet = FocusModeDialog(activity, (1..12).map {
                    "example.$it" to "Example $it"
                }).show().dismissOnDestroy(activity)
            }
            val duration = device.wait(Until.findObject(By.clazz("android.widget.RadioButton")
                .desc(context.getString(R.string.focus_25_min))), TIMEOUT)
            assertNotNull("Focus duration must expose a radio button", duration)
            assertTrue("Default duration must be checked", duration.isChecked)
            val allowed = device.wait(Until.findObject(By.text(context.getString(R.string.picker_selected_count, context.getString(R.string.focus_allowed_apps), 0))), TIMEOUT)
            assertNotNull("Focus allowed-app picker missing", allowed)
            allowed.click()
            val search = device.wait(Until.findObject(By.clazz(EditText::class.java)
                .text(context.getString(R.string.search_apps))), TIMEOUT)
            assertNotNull("Focus app search missing", search)
            search.click()
            search.text = "Example"
            val deadline = System.currentTimeMillis() + TIMEOUT
            var visible = false
            var bounds = ""
            while (!visible && System.currentTimeMillis() < deadline) {
                var keyboardTop = 0
                instrumentation.runOnMainSync {
                    val decor = sheet!!.window!!.decorView
                    val insets = ViewCompat.getRootWindowInsets(decor)
                    if (insets?.isVisible(WindowInsetsCompat.Type.ime()) == true) {
                        keyboardTop = device.displayHeight -
                            insets.getInsets(WindowInsetsCompat.Type.ime()).bottom
                    }
                }
                // Filtering can replace a row between lookup and reading its bounds.
                val result = try {
                    device.findObject(By.text("Example 1"))?.visibleBounds
                } catch (_: StaleObjectException) { null }
                bounds = "keyboardTop=$keyboardTop result=$result"
                visible = keyboardTop > 0 && result != null && result.height() > 0 &&
                    result.bottom <= keyboardTop
                if (!visible) android.os.SystemClock.sleep(100)
            }
            assertTrue("Focus results hidden below keyboard: $bounds", visible)
        } finally {
            instrumentation.runOnMainSync { sheet?.dismiss() }
        }
    }

    @SingleDevice
    @Test
    fun folderSelectionCountTracksEditingAndRetainedHiddenApps() {
        var sheet: BottomSheetDialog? = null
        val user = android.os.Process.myUserHandle()
        val visible = AppModel("Visible app", null, "example.visible", "Main", user = user)
        val initial = FolderGroup("Test folder", listOf(
            FolderApp("Visible app", "example.visible", "Main", user.toString()),
            FolderApp("Hidden app", "example.hidden", "Main", user.toString()),
        ))
        fun count(n: Int) = context.getString(R.string.picker_selected_count, context.getString(R.string.select_apps), n)
        try {
            instrumentation.runOnMainSync {
                val activity = ActivityLifecycleMonitorRegistry.getInstance()
                    .getActivitiesInStage(Stage.RESUMED).filterIsInstance<MainActivity>().single()
                sheet = CreateFolderDialog(activity, listOf(visible), initial) { _, _ -> }.show().dismissOnDestroy(activity)
            }
            assertTrue("initial count must include retained hidden app", device.wait(Until.hasObject(By.text(count(2))), TIMEOUT))
            device.findObject(By.text(count(2))).click()
            assertTrue("visible app missing", device.wait(Until.hasObject(By.desc("Visible app")), TIMEOUT))
            device.findObject(By.desc("Visible app")).click()
            device.findObject(By.desc(context.getString(R.string.quiet_continue))).click()
            assertTrue("parent did not reflect removed app", device.wait(Until.hasObject(By.text(count(1))), TIMEOUT))
            device.findObject(By.text(count(1))).click()
            assertTrue(device.wait(Until.hasObject(By.desc("Visible app")), TIMEOUT))
            device.findObject(By.desc("Visible app")).click()
            device.findObject(By.desc(context.getString(R.string.quiet_continue))).click()
            assertTrue("parent did not reflect restored app", device.wait(Until.hasObject(By.text(count(2))), TIMEOUT))
        } finally {
            instrumentation.runOnMainSync { sheet?.dismiss() }
        }
    }

    @SingleDevice
    @Test
    fun focusSelectionCountTracksChangesAndRetainedUnavailableApps() {
        var sheet: BottomSheetDialog? = null
        val previous = FocusModeManager.getWhitelist(context)
        fun count(n: Int) = context.getString(R.string.picker_selected_count, context.getString(R.string.focus_allowed_apps), n)
        try {
            FocusModeManager.setWhitelist(context, setOf("example.visible", "example.hidden"))
            instrumentation.runOnMainSync {
                val activity = ActivityLifecycleMonitorRegistry.getInstance()
                    .getActivitiesInStage(Stage.RESUMED).filterIsInstance<MainActivity>().single()
                sheet = FocusModeDialog(activity, listOf("example.visible" to "Visible app")).show().dismissOnDestroy(activity)
            }
            assertTrue("initial count must include unavailable app", device.wait(Until.hasObject(By.text(count(2))), TIMEOUT))
            device.findObject(By.text(count(2))).click()
            assertTrue(device.wait(Until.hasObject(By.desc("Visible app")), TIMEOUT))
            device.findObject(By.desc("Visible app")).click()
            device.findObject(By.desc(context.getString(R.string.quiet_continue))).click()
            assertTrue("parent did not reflect selection", device.wait(Until.hasObject(By.text(count(1))), TIMEOUT))
            val save = device.wait(Until.findObject(By.clazz("android.widget.Button")
                .desc(context.getString(R.string.save))), TIMEOUT)
                ?: throw AssertionError("Focus Save action missing\n${screenDiagnostics()}")
            save.click()
            val expected = setOf("example.hidden")
            val deadline = SystemClock.elapsedRealtime() + TIMEOUT
            var dismissed = false
            while (SystemClock.elapsedRealtime() < deadline) {
                instrumentation.runOnMainSync { dismissed = sheet?.isShowing == false }
                if (dismissed && FocusModeManager.getWhitelist(context) == expected) break
                SystemClock.sleep(50)
            }
            val actual = FocusModeManager.getWhitelist(context)
            if (!dismissed || actual != expected) {
                fail("Focus Save did not complete: dismissed=$dismissed whitelist=$actual\n${screenDiagnostics()}")
            }
            assertEquals(expected, actual)
        } finally {
            instrumentation.runOnMainSync { sheet?.dismiss() }
            FocusModeManager.setWhitelist(context, previous)
        }
    }

    @Test
    fun folderPickerDragDownScrollsListInsteadOfClosingSheet() {
        var sheet: BottomSheetDialog? = null
        try {
            device.waitForIdle(TIMEOUT)
            // Outside touch mode the sheet would focus its name field and could raise
            // the keyboard mid-test, resizing the list under the swipes
            instrumentation.setInTouchMode(true)
            instrumentation.runOnMainSync {
                val activity = ActivityLifecycleMonitorRegistry.getInstance()
                    .getActivitiesInStage(Stage.RESUMED).filterIsInstance<MainActivity>().single()
                val apps = (1..40).map {
                    AppModel("Example $it", null, "example.$it", "Main", user = android.os.Process.myUserHandle())
                }
                sheet = CreateFolderDialog(activity, apps) { _, _ -> }.show().dismissOnDestroy(activity)
            }
            val chooseApps = device.wait(Until.findObject(By.text(context.getString(R.string.picker_selected_count, context.getString(R.string.select_apps), 0))), TIMEOUT)
            assertNotNull("Select apps row missing", chooseApps)
            chooseApps.click()
            assertNotNull("Folder picker missing", device.wait(Until.findObject(By.text("Example 1")), TIMEOUT))
            val list = device.wait(Until.findObject(By.clazz(RecyclerView::class.java)), TIMEOUT)
            assertNotNull("Folder app list missing", list)
            val bounds = list.visibleBounds
            val x = bounds.centerX()
            val upper = bounds.top + bounds.height() / 5
            val lower = bounds.bottom - bounds.height() / 5
            device.swipe(x, lower, x, upper, 100)
            device.waitForIdle(TIMEOUT)
            assertNull("List did not scroll down", device.findObject(By.text("Example 1")))

            device.swipe(x, upper, x, lower, 100)
            device.waitForIdle(TIMEOUT)
            assertNotNull("Dragging down closed the picker or did not return to the top",
                device.wait(Until.findObject(By.text("Example 1")), TIMEOUT))
            var parentShowing = false
            instrumentation.runOnMainSync { parentShowing = sheet!!.isShowing }
            assertTrue("Parent sheet closed", parentShowing)
        } finally {
            instrumentation.runOnMainSync { sheet?.dismiss() }
        }
    }

    @Test
    fun rotatesOnLargeScreenOnly() {
        try {
            device.setOrientationLandscape()
            if (context.resources.configuration.smallestScreenWidthDp >= 600) {
                assertTrue(
                    "home layout not shown in landscape",
                    device.wait(Until.hasObject(By.res(homeId)), TIMEOUT)
                )
                // Save real emulator frames on each tablet for WP28 review.
                // The fixture here has no widget; this is not a complete WP28 pass.
                device.executeShellCommand("mkdir -p $DIAG_DIR")
                device.executeShellCommand("screencap -p $DIAG_DIR/${BuildConfig.FLAVOR}-landscape-before.png")
                openDrawer()
                device.pressBack()
                if (!device.wait(Until.hasObject(By.res(homeId)), 1500)) device.pressBack()
                assertTrue("home missing after drawer", device.wait(Until.hasObject(By.res(homeId)), TIMEOUT))
                device.waitForIdle()
                device.executeShellCommand("screencap -p $DIAG_DIR/${BuildConfig.FLAVOR}-landscape-after.png")
            } else {
                // The portrait lock wins below sw600
                device.waitForIdle()
                assertEquals(0, device.displayRotation)
            }
        } finally {
            device.setOrientationNatural()
        }
    }

    @Test
    fun homePaddingClearsClockInBothOrientations() {
        fun assertClearance() {
            device.waitForIdle()
            instrumentation.runOnMainSync {
                val activity = ActivityLifecycleMonitorRegistry.getInstance()
                    .getActivitiesInStage(Stage.RESUMED).filterIsInstance<MainActivity>().single()
                val clock = activity.findViewById<View>(R.id.dateTimeLayout)
                val apps = activity.findViewById<View>(R.id.homeAppsLayout)
                val widgetColumn = activity.findViewById<View>(R.id.widgetScrollViewAbove).parent as View
                val clockAt = IntArray(2)
                clock.getLocationInWindow(clockAt)
                for (column in listOf(apps, widgetColumn).distinct()) {
                    val at = IntArray(2)
                    column.getLocationInWindow(at)
                    val gap = (8 * context.resources.displayMetrics.density).toInt()
                    assertEquals("clock clearance must use the column's window origin",
                        (clockAt[1] + clock.height - at[1] + gap).coerceAtLeast(0), column.paddingTop)
                }
            }
        }
        assertClearance()
        if (context.resources.configuration.smallestScreenWidthDp >= 600) {
            try {
                device.setOrientationLandscape()
                assertTrue(device.wait(Until.hasObject(By.res(homeId)), TIMEOUT))
                assertClearance()
            } finally {
                device.setOrientationNatural()
            }
        }
    }

    @Test
    fun landscapeFirstRunAndScreenTime() {
        if (context.resources.configuration.smallestScreenWidthDp < 600) return
        try {
            device.setOrientationLandscape()
            device.waitForIdle()
            device.executeShellCommand("appops set $pkg GET_USAGE_STATS allow")
            instrumentation.runOnMainSync {
                val activity = ActivityLifecycleMonitorRegistry.getInstance()
                    .getActivitiesInStage(Stage.RESUMED).filterIsInstance<MainActivity>().single()
                activity.recreate()
            }
            assertTrue("home missing", device.wait(Until.hasObject(By.res(homeId)), TIMEOUT))
            device.waitForIdle()
            instrumentation.runOnMainSync {
                val activity = ActivityLifecycleMonitorRegistry.getInstance()
                    .getActivitiesInStage(Stage.RESUMED).filterIsInstance<MainActivity>().single()
                Prefs(context).apply { homeGuidanceSwipe = true; homeGuidanceLongPress = true }
                ViewModelProvider(activity)[MainViewModel::class.java].isParemDefault.value = false
            }
            val banner = By.res(context.resources.getResourceName(R.id.setDefaultLauncher))
            val tips = By.res(context.resources.getResourceName(R.id.firstRunTips))
            assertTrue("default banner missing", device.wait(Until.hasObject(banner), TIMEOUT))
            assertFalse("first-run tips overlap the default banner", device.hasObject(tips))
            device.executeShellCommand("mkdir -p $DIAG_DIR")
            device.executeShellCommand("screencap -p $DIAG_DIR/${BuildConfig.FLAVOR}-landscape-banner.png")
            instrumentation.runOnMainSync {
                val activity = ActivityLifecycleMonitorRegistry.getInstance()
                    .getActivitiesInStage(Stage.RESUMED).filterIsInstance<MainActivity>().single()
                ViewModelProvider(activity)[MainViewModel::class.java].isParemDefault.value = true
            }
            assertTrue("first-run tips missing after default selection", device.wait(Until.hasObject(tips), TIMEOUT))
            assertFalse("default banner remains", device.hasObject(banner))
            assertTrue("screen-time value missing", device.wait(Until.hasObject(By.res(context.resources.getResourceName(R.id.tvScreenTime))), TIMEOUT))
            device.executeShellCommand("screencap -p $DIAG_DIR/${BuildConfig.FLAVOR}-landscape-first-run.png")
        } finally {
            // The orchestrator's package clear keeps app-op modes, so the grant would reach every later test
            device.executeShellCommand("appops set $pkg GET_USAGE_STATS default")
            device.setOrientationNatural()
        }
    }

    @Test
    fun landscapeWidgetSurvivesDrawerRoundTrip() {
        if (context.resources.configuration.smallestScreenWidthDp < 600) return
        try {
            device.setOrientationLandscape()
            device.waitForIdle()
            device.executeShellCommand("appwidget grantbind --package $pkg --user 0")
            instrumentation.runOnMainSync {
                val activity = ActivityLifecycleMonitorRegistry.getInstance()
                    .getActivitiesInStage(Stage.RESUMED).filterIsInstance<MainActivity>().single()
                val provider = ComponentName(instrumentation.context.packageName, LandscapeFixtureWidget::class.java.name)
                val id = activity.appWidgetHost.allocateAppWidgetId()
                assertTrue("fixture widget bind refused", activity.appWidgetManager.bindAppWidgetIdIfAllowed(id, provider))
                Prefs(context).apply {
                    setWidgetIdList(listOf(id))
                    setWidgetProvider(id, provider.flattenToString())
                    setWidgetHeight(id, 500)
                    homeAppsNum = 4
                    setHomeAppName(1, "Settings")
                    setHomeAppPackage(1, "com.android.settings")
                    setHomeAppUser(1, android.os.Process.myUserHandle().toString())
                }
                activity.recreate()
            }
            assertTrue("fixture widget missing", device.wait(Until.hasObject(By.text("WP28 fixture widget")), TIMEOUT))
            device.waitForIdle()
            instrumentation.runOnMainSync {
                val activity = ActivityLifecycleMonitorRegistry.getInstance()
                    .getActivitiesInStage(Stage.RESUMED).filterIsInstance<MainActivity>().single()
                val scroll = listOfNotNull(
                    activity.findViewById<ScrollView>(R.id.widgetScrollViewAbove),
                    activity.findViewById<ScrollView>(R.id.widgetScrollViewBelow),
                ).first { it.isShown }
                val container = scroll.getChildAt(0) as android.view.ViewGroup
                val wrapper = container.getChildAt(0) as android.view.ViewGroup
                val handle = wrapper.getChildAt(wrapper.childCount - 1)
                val before = wrapper.layoutParams.height
                val now = android.os.SystemClock.uptimeMillis()
                fun send(action: Int, y: Float) {
                    val event = android.view.MotionEvent.obtain(now, now, action, 10f, y, 0)
                    handle.dispatchTouchEvent(event)
                    event.recycle()
                }
                send(android.view.MotionEvent.ACTION_DOWN, 10f)
                send(android.view.MotionEvent.ACTION_MOVE, 293f)
                send(android.view.MotionEvent.ACTION_UP, 293f)
                assertTrue("widget resize did not increase its height", wrapper.layoutParams.height > before)
            }
            device.waitForIdle()
            assertTrue("filled slot disappeared after widget resize", device.wait(Until.hasObject(By.text("Settings")), TIMEOUT))
            assertTrue("empty slot hint disappeared after widget resize", device.wait(Until.hasObject(
                By.desc(context.getString(R.string.long_press_to_select_app))), TIMEOUT))
            device.executeShellCommand("mkdir -p $DIAG_DIR")
            device.executeShellCommand("screencap -p $DIAG_DIR/${BuildConfig.FLAVOR}-widget-landscape-before.png")
            openDrawer()
            device.pressBack()
            if (!device.wait(Until.hasObject(By.res(homeId)), 1500)) device.pressBack()
            assertTrue("fixture widget missing after drawer", device.wait(Until.hasObject(By.text("WP28 fixture widget")), TIMEOUT))
            device.waitForIdle()
            device.executeShellCommand("screencap -p $DIAG_DIR/${BuildConfig.FLAVOR}-widget-landscape-after.png")
            instrumentation.runOnMainSync {
                val activity = ActivityLifecycleMonitorRegistry.getInstance()
                    .getActivitiesInStage(Stage.RESUMED).filterIsInstance<MainActivity>().single()
                Prefs(context).apply { homeGuidanceSwipe = true; homeGuidanceLongPress = true }
                ViewModelProvider(activity)[MainViewModel::class.java].isParemDefault.value = true
            }
            val tips = device.wait(Until.findObject(By.res(context.resources.getResourceName(R.id.firstRunTips))), TIMEOUT)
            assertNotNull("first-run tips missing with widget", tips)
            device.waitForIdle()
            val widget = device.wait(Until.findObject(By.text("WP28 fixture widget")), TIMEOUT)
            assertNotNull("widget missing with first-run tips", widget)
            device.executeShellCommand("screencap -p $DIAG_DIR/${BuildConfig.FLAVOR}-widget-and-tips.png")
            assertFalse("first-run tips overlap the widget: tips=${tips.visibleBounds}, widget=${widget.visibleBounds}",
                Rect.intersects(tips.visibleBounds, widget.visibleBounds))
            instrumentation.runOnMainSync {
                val activity = ActivityLifecycleMonitorRegistry.getInstance()
                    .getActivitiesInStage(Stage.RESUMED).filterIsInstance<MainActivity>().single()
                val scroll = listOfNotNull(
                    activity.findViewById<ScrollView>(R.id.widgetScrollViewAbove),
                    activity.findViewById<ScrollView>(R.id.widgetScrollViewBelow),
                ).first { it.isShown }
                scroll.scrollTo(0, scroll.getChildAt(0).height)
                assertTrue("tall widget cannot scroll within its reserved viewport", scroll.scrollY > 0)
            }
            instrumentation.runOnMainSync {
                val activity = ActivityLifecycleMonitorRegistry.getInstance()
                    .getActivitiesInStage(Stage.RESUMED).filterIsInstance<MainActivity>().single()
                ViewModelProvider(activity)[MainViewModel::class.java].isParemDefault.value = false
            }
            val banner = device.wait(Until.findObject(By.res(context.resources.getResourceName(R.id.setDefaultLauncher))), TIMEOUT)
            assertNotNull("default-home banner missing with widget", banner)
            device.waitForIdle()
            val widgetWithBanner = device.wait(Until.findObject(By.text("WP28 fixture widget")), TIMEOUT)
            assertNotNull("widget missing with default-home banner", widgetWithBanner)
            device.executeShellCommand("screencap -p $DIAG_DIR/${BuildConfig.FLAVOR}-widget-and-banner.png")
            assertFalse("default-home banner overlaps the widget: banner=${banner.visibleBounds}, widget=${widgetWithBanner.visibleBounds}",
                Rect.intersects(banner.visibleBounds, widgetWithBanner.visibleBounds))
        } finally {
            device.setOrientationNatural()
        }
    }

    @Test
    fun homeQuickFocusStartsWithoutShorteningAnActiveSession() {
        val sp = context.getSharedPreferences(Prefs.PREFS_NAME, android.content.Context.MODE_PRIVATE)
        try {
            FocusModeManager.setScheduleEnabled(context, false)
            FocusModeManager.disable(context)
            val action = By.desc(context.getString(R.string.quick_focus_25))
            fun openMenu() {
                val x = device.displayWidth - 20
                val y = device.displayHeight / 2
                assertTrue("long press injection failed", device.swipe(x, y, x, y, 150))
                assertTrue("home quick action missing", device.wait(Until.hasObject(action), TIMEOUT))
                if (!GrayscaleController.isGranted(context)) {
                    assertFalse("grayscale offered without grant", device.hasObject(By.desc(context.getString(R.string.quick_grayscale))))
                }
            }
            val before = System.currentTimeMillis()
            openMenu()
            device.findObject(action).click()
            assertTrue(device.wait(Until.gone(action), TIMEOUT))
            // The menu dismisses before its callback runs; wait for its state change.
            val endAtDismissal = sp.getLong("FOCUS_MODE_END_TIME", -1L)
            val deadline = SystemClock.uptimeMillis() + TIMEOUT
            while (SystemClock.uptimeMillis() < deadline &&
                (!sp.getBoolean("FOCUS_MODE_ENABLED", false) || sp.getLong("FOCUS_MODE_END_TIME", -1L) <= 0L)) {
                SystemClock.sleep(50)
            }
            val end = sp.getLong("FOCUS_MODE_END_TIME", -1L)
            val enabled = sp.getBoolean("FOCUS_MODE_ENABLED", false)
            Log.i(TAG, "quick focus endAtDismissal=$endAtDismissal end=$end enabled=$enabled before=$before")
            assertTrue("quick focus did not start for 25 minutes: before=$before endAtDismissal=$endAtDismissal end=$end enabled=$enabled",
                enabled && end in (before + 24 * 60_000L)..(System.currentTimeMillis() + 26 * 60_000L))
            FocusModeManager.enable(context, 120)
            val longerEnd = sp.getLong("FOCUS_MODE_END_TIME", -1L)
            openMenu()
            device.findObject(action).click()
            assertTrue(device.wait(Until.gone(action), TIMEOUT))
            instrumentation.waitForIdleSync()
            assertEquals("quick focus shortened an active session", longerEnd, sp.getLong("FOCUS_MODE_END_TIME", -1L))
        } catch (e: AssertionError) {
            throw AssertionError("${e.message}\n${screenDiagnostics()}", e)
        }
    }

    @Test
    fun durationsFollowThePhoneLanguage() {
        fun inLocale(tag: String) = context.createConfigurationContext(
            Configuration(context.resources.configuration).apply { setLocale(Locale.forLanguageTag(tag)) }
        ).formattedTimeSpent(12 * 60_000L)
        assertEquals("12m", inLocale("en"))
        assertEquals("12 Min.", inLocale("de"))
        assertEquals("12 мин", inLocale("ru"))
    }

    /**
     * A main-thread stall delivers the down event after GestureDetector's
     * long-press deadline, which it counts from the hardware down time. The
     * swipe's moves are batched to the next frame, so the overdue timer runs
     * first unless the app judges the hold by what it has actually seen.
     */
    @Test
    fun swipeDeliveredAfterAStallStillOpensDrawer() {
        device.waitForIdle(TIMEOUT)
        val x = device.displayWidth / 2f
        val startY = device.displayHeight * 3 / 4f
        val endY = device.displayHeight / 4f
        val downTime = SystemClock.uptimeMillis() - ViewConfiguration.getLongPressTimeout() - 200
        fun inject(action: Int, y: Float, time: Long) {
            val event = MotionEvent.obtain(downTime, time, action, x, y, 0)
            event.source = InputDevice.SOURCE_TOUCHSCREEN
            assertTrue("injection failed", instrumentation.uiAutomation.injectInputEvent(event, true))
            event.recycle()
        }
        inject(MotionEvent.ACTION_DOWN, startY, downTime)
        for (step in 1..20) {
            inject(MotionEvent.ACTION_MOVE, startY + (endY - startY) * step / 20, SystemClock.uptimeMillis())
            SystemClock.sleep(5)
        }
        inject(MotionEvent.ACTION_UP, endY, SystemClock.uptimeMillis())
        assertDrawerOpened()
    }

    @Test
    fun defaultHomeSearchResolvesFreshRoleBeforeScrolling() {
        instrumentation.runOnMainSync {
            val activity = ActivityLifecycleMonitorRegistry.getInstance()
                .getActivitiesInStage(Stage.RESUMED).filterIsInstance<MainActivity>().single()
            // setUp made Parem the default; simulate a stale observation from before that change.
            ViewModelProvider(activity)[MainViewModel::class.java].isParemDefault.value = false
            activity.findNavController(R.id.nav_host_fragment).navigate(
                R.id.action_mainFragment_to_settingsFragment,
                bundleOf(Constants.Key.SETTING to R.id.setLauncher)
            )
        }
        val target = By.res(context.resources.getResourceName(R.id.setLauncher))
        val prompt = By.res(context.resources.getResourceName(R.id.setLauncherTop))
        assertTrue("search did not reach the current default-home row", device.wait(Until.hasObject(target), TIMEOUT))
        assertTrue("non-default prompt remained visible", device.wait(Until.gone(prompt), TIMEOUT))
        assertTrue("default-home target disappeared", device.hasObject(target))
        instrumentation.runOnMainSync {
            val activity = ActivityLifecycleMonitorRegistry.getInstance()
                .getActivitiesInStage(Stage.RESUMED).filterIsInstance<MainActivity>().single()
            ViewModelProvider(activity)[MainViewModel::class.java].isParemDefault.value = false
        }
        device.waitForIdle(TIMEOUT)
        assertTrue("stale shared role hid the resolved target", device.hasObject(target))
        assertFalse("stale shared role showed the non-default prompt", device.hasObject(prompt))
    }

    @Test
    fun swipeDownSearchRevealsItsSetting() {
        val prefs = Prefs(context)
        prefs.swipeDownAction = Constants.SwipeDownAction.SEARCH
        instrumentation.runOnMainSync {
            val activity = ActivityLifecycleMonitorRegistry.getInstance()
                .getActivitiesInStage(Stage.RESUMED).filterIsInstance<MainActivity>().single()
            activity.findNavController(R.id.nav_host_fragment).navigate(
                R.id.action_mainFragment_to_settingsFragment,
                bundleOf(Constants.Key.SETTING to R.id.swipeDownAction)
            )
        }
        val row = By.res(context.resources.getResourceName(R.id.flSwipeDown))
        assertTrue("swipe-down search did not reveal its setting", device.wait(Until.hasObject(row), TIMEOUT))
        device.findObject(row).click()
        val option = By.desc(context.getString(R.string.notifications))
        assertTrue("swipe-down sheet did not open", device.wait(Until.hasObject(option), TIMEOUT))
        device.findObject(option).click()
        assertTrue("swipe-down row vanished after picking", device.wait(Until.hasObject(row), TIMEOUT))
        assertEquals(Constants.SwipeDownAction.NOTIFICATIONS, prefs.swipeDownAction)
        instrumentation.runOnMainSync {
            val activity = ActivityLifecycleMonitorRegistry.getInstance()
                .getActivitiesInStage(Stage.RESUMED).filterIsInstance<MainActivity>().single()
            val value = ViewCompat.getStateDescription(activity.findViewById(R.id.flSwipeDown))
            assertEquals(context.getString(R.string.notifications), value?.toString())
        }
    }

    @SingleDevice
    @Test
    fun swipeLockRowsShowMissingAccess() {
        val admin = context.getSystemService(android.content.Context.DEVICE_POLICY_SERVICE) as android.app.admin.DevicePolicyManager
        org.junit.Assume.assumeFalse("accessibility lock is enabled", isAccessServiceEnabled(context))
        org.junit.Assume.assumeFalse("device admin is enabled", admin.isAdminActive(ComponentName(context, com.parem.launcher.listener.DeviceAdmin::class.java)))
        val prefs = Prefs(context)
        prefs.swipeLeftEnabled = true
        prefs.swipeRightEnabled = true
        prefs.swipeLeftAction = Constants.GestureAction.LOCK_SCREEN
        prefs.swipeRightAction = Constants.GestureAction.LOCK_SCREEN
        instrumentation.runOnMainSync {
            val activity = ActivityLifecycleMonitorRegistry.getInstance()
                .getActivitiesInStage(Stage.RESUMED).filterIsInstance<MainActivity>().single()
            activity.findNavController(R.id.nav_host_fragment).navigate(R.id.action_mainFragment_to_settingsFragment)
        }
        device.waitForIdle(TIMEOUT)
        instrumentation.runOnMainSync {
            val activity = ActivityLifecycleMonitorRegistry.getInstance()
                .getActivitiesInStage(Stage.RESUMED).filterIsInstance<MainActivity>().single()
            val expected = context.getString(R.string.lock_needs_access)
            assertEquals(expected, activity.findViewById<android.widget.TextView>(R.id.swipeLeftApp).text.toString())
            assertEquals(expected, activity.findViewById<android.widget.TextView>(R.id.swipeRightApp).text.toString())
        }
    }

    @SingleDevice
    @Test
    fun settingsChoiceSheetChecksCurrentValueAndKeyboardTogglesOnce() {
        val prefs = Prefs(context)
        prefs.autoShowKeyboard = true
        instrumentation.runOnMainSync {
            val activity = ActivityLifecycleMonitorRegistry.getInstance()
                .getActivitiesInStage(Stage.RESUMED).filterIsInstance<MainActivity>().single()
            activity.findNavController(R.id.nav_host_fragment).navigate(R.id.action_mainFragment_to_settingsFragment)
        }
        device.waitForIdle(TIMEOUT)
        instrumentation.runOnMainSync {
            val activity = ActivityLifecycleMonitorRegistry.getInstance()
                .getActivitiesInStage(Stage.RESUMED).filterIsInstance<MainActivity>().single()
            activity.findViewById<View>(R.id.autoShowKeyboardRow).performClick()
        }
        assertFalse("one tap should turn keyboard off", prefs.autoShowKeyboard)
        instrumentation.runOnMainSync {
            val activity = ActivityLifecycleMonitorRegistry.getInstance()
                .getActivitiesInStage(Stage.RESUMED).filterIsInstance<MainActivity>().single()
            activity.findViewById<View>(R.id.dateTimeRow).performClick()
        }
        val current = when (prefs.dateTimeVisibility) {
            Constants.DateTime.ON -> R.string.on
            Constants.DateTime.DATE_ONLY -> R.string.date_only
            else -> R.string.off
        }
        val selected = device.wait(Until.findObject(By.desc(context.getString(current)).clazz("android.widget.RadioButton")), TIMEOUT)
        assertNotNull("current date/time value was not offered as a radio choice", selected)
        assertTrue("current date/time value was not checked", selected!!.isChecked)
    }

    private fun openDrawer() {
        // A visible home node can precede the last startup/rotation layout pass.
        device.waitForIdle(TIMEOUT)
        val w = device.displayWidth
        val h = device.displayHeight
        device.swipe(w / 2, h * 3 / 4, w / 2, h / 4, 20)
        assertDrawerOpened()
    }

    private fun assertDrawerOpened() {
        if (!device.wait(Until.hasObject(By.res(searchId)), TIMEOUT)) {
            val diagnostics = screenDiagnostics()
            Log.e(TAG, diagnostics)
            fail("drawer not opened\n$diagnostics")
        }
    }

    /** Taken at the moment of failure: instrumentation exit kills the process and the evidence with it. */
    private fun screenDiagnostics(): String {
        fun shell(command: String) = device.executeShellCommand(command)
        val name = "${System.currentTimeMillis()}-${testName.methodName}"
        shell("mkdir -p $DIAG_DIR")
        shell("screencap -p $DIAG_DIR/$name.png")
        // executeShellCommand has no shell, so sh -c needs one word: IFS stands in for the spaces
        fun save(command: String, file: String) =
            shell("sh -c ${command.replace(" ", "\${IFS}")}>$DIAG_DIR/$name-$file.txt")
        save("dumpsys window", "window")
        save("dumpsys activity activities", "activities")
        save("dumpsys SurfaceFlinger", "surfaceflinger")
        save("logcat -d -v threadtime", "logcat")
        val hierarchy = ByteArrayOutputStream().also { device.dumpWindowHierarchy(it) }.toString("UTF-8")
        val resumed = shell("dumpsys activity activities").lines()
            .filter { "ResumedActivity" in it || "mFocusedApp" in it || "topResumedActivity" in it }
        val focus = shell("dumpsys window windows").lines().filter { "mCurrentFocus" in it || "mFocusedApp" in it }
        val logs = shell("logcat -d -v threadtime -t 2500").lines().filter { line ->
            LOG_MARKERS.any { it in line }
        }.takeLast(120)
        val nav = shell("settings get secure navigation_mode").trim()
        return listOf(
            "screenshot: $DIAG_DIR/$name.png  package=${device.currentPackageName} nav_mode=$nav",
            "display: ${device.displayWidth}x${device.displayHeight} rotation=${device.displayRotation}",
            "resumed: $resumed", "focus: $focus",
            "logs:", logs.joinToString("\n"),
            "hierarchy:", hierarchy,
        ).joinToString("\n")
    }


    private companion object {
        const val DIAG_DIR = "/data/local/tmp/parem-diag"
        val LOG_MARKERS = listOf("ParemGesture", "ActivityTaskManager", "InputDispatcher", "Choreographer", "AndroidRuntime", "Davey")
        const val TAG = "SmokeTest"
        const val TIMEOUT = 10_000L
        const val SETTINGS_PKG = "com.android.settings"
    }
}
