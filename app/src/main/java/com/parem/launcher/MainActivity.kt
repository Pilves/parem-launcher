package com.parem.launcher

import android.annotation.SuppressLint
import android.app.Activity
import android.appwidget.AppWidgetHost
import android.appwidget.AppWidgetHostView
import android.appwidget.AppWidgetManager
import android.appwidget.AppWidgetProviderInfo
import android.content.Context
import android.content.Intent
import android.content.pm.ActivityInfo
import android.content.res.Configuration
import android.os.Bundle
import android.provider.Settings
import android.view.KeyEvent
import android.view.View
import androidx.activity.OnBackPressedCallback
import androidx.activity.result.ActivityResultLauncher
import androidx.activity.result.contract.ActivityResultContracts
import androidx.appcompat.app.AppCompatActivity
import androidx.appcompat.app.AppCompatDelegate
import androidx.core.view.WindowCompat
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.ViewModelProvider
import androidx.lifecycle.lifecycleScope
import androidx.navigation.NavController
import androidx.navigation.findNavController
import com.parem.launcher.helper.CrashReporter
import com.parem.launcher.helper.CustomFont
import com.parem.launcher.data.Constants
import com.parem.launcher.data.Prefs
import com.parem.launcher.databinding.ActivityMainBinding
import com.parem.launcher.helper.FontChoice
import com.parem.launcher.helper.GrayscaleController
import com.parem.launcher.helper.HomeKeyInput
import com.parem.launcher.helper.NightModeChange
import com.parem.launcher.helper.TextScale
import com.parem.launcher.helper.ThemeScheduleManager
import com.parem.launcher.helper.WidgetViewCache
import com.parem.launcher.helper.getColorFromAttr
import com.parem.launcher.helper.isDarkThemeOn
import com.parem.launcher.helper.isParemDefault
import com.parem.launcher.helper.isEinkDisplay
import com.parem.launcher.helper.notifications.QuietNotificationsManager
import com.parem.launcher.helper.resetLauncherViaFakeActivity
import com.parem.launcher.helper.setPlainWallpaper
import com.parem.launcher.helper.showLauncherSelector
import com.parem.launcher.ui.BottomSheetMenu
import com.parem.launcher.ui.HomeFragment
import com.parem.launcher.ui.showCrashReport
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

class MainActivity : AppCompatActivity() {

    private var themeCheckRetries = 0
    private var isRecreating = false
    // Night bits of the last uiMode seen; the manifest handles uiMode, so a
    // system dark-mode flip reaches onConfigurationChanged instead of recreating
    private var nightMode = 0

    private lateinit var prefs: Prefs
    private lateinit var navController: NavController
    private lateinit var viewModel: MainViewModel
    private lateinit var binding: ActivityMainBinding
    private var themeCheckJob: Job? = null
    // Where the per-app grayscale watch starts reading app switches
    private var lastPauseMs = 0L

    lateinit var appWidgetHost: AppWidgetHost
    lateinit var appWidgetManager: AppWidgetManager
    // Navigating to the drawer or Settings destroys Home's view; its widget
    // views wait here instead of being inflated again on every return
    val widgetViews = WidgetViewCache<AppWidgetHostView>()
    // Orphan host IDs are swept on this activity's first widget scan and on
    // forced ones; an ordinary return to Home only checks availability
    var widgetOrphansSwept = false
    // The bind/configure step HomeWidgetController is waiting on (its keys, see
    // HomeWidgetController.PendingOp). Saved state, not a callback: a rotation or
    // process death under the system dialog must still finish or cancel the widget
    var pendingWidgetOp: Bundle? = null
    // A result that arrived while no HomeFragment was up to take it
    var pendingWidgetResult: Boolean? = null

    var onAdminResult: ((Boolean) -> Unit)? = null

    lateinit var bindWidgetLauncher: ActivityResultLauncher<Intent>
    lateinit var configureWidgetLauncher: ActivityResultLauncher<Intent>
    lateinit var enableAdminLauncher: ActivityResultLauncher<Intent>
    lateinit var launcherSelectorLauncher: ActivityResultLauncher<Intent>

    override fun attachBaseContext(context: Context) {
        // Only fontScale is set: a full Configuration copy carried the system uiMode
        // into the activity's override, which bypassed AppCompat DayNight and made
        // checkTheme() recreate() the activity in a loop whenever Parem's fixed theme
        // disagreed with the system dark mode (home showed only the wallpaper).
        val prefs = Prefs(context)
        prefs.initializeTextSize()
        val delta = Configuration()
        // Parem's step rides on top of the system font size; it never replaces it (DESIGN.md "Text scale")
        delta.fontScale = TextScale.effective(
            context.resources.configuration.fontScale,
            TextScale.nearestStep(prefs.textSizeScale)
        )
        super.attachBaseContext(context.createConfigurationContext(delta))
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        prefs = Prefs(this)
        prefs.initializeHomeGuidance()
        // First-run default only: forcing it every launch would undo a dark-theme choice
        // on e-ink (and on any misdetected phone)
        if (isEinkDisplay() && !prefs.hasAppTheme) prefs.appTheme = AppCompatDelegate.MODE_NIGHT_NO
        AppCompatDelegate.setDefaultNightMode(prefs.appTheme)
        // HomeFragment restores widgets during content inflation, so its orphan sweep
        // and deferred-result delivery must already see the saved operation.
        pendingWidgetOp = savedInstanceState?.getBundle("pendingWidgetOp")
        // recreate() makes a new instance, so the cap only holds if it survives in state
        themeCheckRetries = savedInstanceState?.getInt("themeCheckRetries") ?: 0
        pendingWidgetResult = savedInstanceState?.takeIf { it.containsKey("pendingWidgetResult") }
            ?.getBoolean("pendingWidgetResult")
        super.onCreate(savedInstanceState)
        nightMode = resources.configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK
        FontChoice.overlay(prefs.fontChoice)?.let { theme.applyStyle(it, true) }
        if (isEinkDisplay()) theme.applyStyle(R.style.ThemeOverlay_Parem_Eink, true)

        appWidgetManager = AppWidgetManager.getInstance(this)
        appWidgetHost = object : AppWidgetHost(this, Constants.APPWIDGET_HOST_ID) {
            override fun onProvidersChanged() {
                super.onProvidersChanged()
                runOnUiThread {
                    // Also when Home is away: its next view must not reuse these
                    widgetViews.clear()
                    homeFragment()?.widgetController?.requestReconcile(force = true)
                }
            }

            // Every path that deletes an ID (remove, swap, sweep, release) drops its view
            override fun deleteAppWidgetId(appWidgetId: Int) {
                widgetViews.evict(appWidgetId)
                super.deleteAppWidgetId(appWidgetId)
            }

            override fun onCreateView(context: Context, appWidgetId: Int, appWidget: AppWidgetProviderInfo?): AppWidgetHostView =
                WidgetHostView(context)
        }

        bindWidgetLauncher = registerForActivityResult(
            ActivityResultContracts.StartActivityForResult()
        ) { result ->
            deliverWidgetResult(result.resultCode == Activity.RESULT_OK)
        }

        configureWidgetLauncher = registerForActivityResult(
            ActivityResultContracts.StartActivityForResult()
        ) { result ->
            deliverWidgetResult(result.resultCode == Activity.RESULT_OK)
        }

        enableAdminLauncher = registerForActivityResult(
            ActivityResultContracts.StartActivityForResult()
        ) { result ->
            onAdminResult?.invoke(result.resultCode == Activity.RESULT_OK)
            onAdminResult = null
        }

        launcherSelectorLauncher = registerForActivityResult(
            ActivityResultContracts.StartActivityForResult()
        ) { result ->
            // Only when the grant didn't take: once Parem holds the role, the fake-activity
            // reset would fire a HOME chooser and then open Default apps settings
            if (result.resultCode == Activity.RESULT_OK && !isParemDefault(this))
                resetLauncherViaFakeActivity()
        }

        // Register the result launchers before restored fragments can use them.
        binding = ActivityMainBinding.inflate(layoutInflater)
        setContentView(binding.root)
        CustomFont.follow(window.decorView)
        CrashReporter.pending(this)?.let { showCrashReport(this, it) }

        navController = this.findNavController(R.id.nav_host_fragment)
        viewModel = ViewModelProvider(this)[MainViewModel::class.java]

        // Home swallows Back; other destinations delegate to Navigation.
        val onBackPressedCallback = object : OnBackPressedCallback(false) {
            override fun handleOnBackPressed() {}
        }
        onBackPressedDispatcher.addCallback(this, onBackPressedCallback)
        navController.addOnDestinationChangedListener { _, destination, _ ->
            onBackPressedCallback.isEnabled = destination.id == R.id.mainFragment
        }

        if (prefs.firstOpen) {
            prefs.firstOpen = false
            prefs.firstOpenTime = System.currentTimeMillis()
            viewModel.setDefaultClockApp()
            // No role prompt here: onboarding asks for home with context, on the user's tap
        }

        if (prefs.scheduledJobsStale) {
            prefs.scheduledJobsStale = false
            if (prefs.dailyWallpaper) viewModel.setWallpaperWorker() else viewModel.cancelWallpaperWorker()
            if (ThemeScheduleManager.getMode(this) == Constants.ThemeScheduleMode.MANUAL) ThemeScheduleManager.cancelWorker(this)
            else ThemeScheduleManager.startWorker(this)
        }

        initObservers(viewModel)
        // Heals grey left behind by a crash or a missed trigger
        GrayscaleController.reconcile(this)
        viewModel.getAppList()
        setupOrientation()

        // Edge-to-edge on API 29-34 (35+ enforces it); fragments pad by WindowInsets
        WindowCompat.setDecorFitsSystemWindows(window, false)
    }

    override fun onSaveInstanceState(outState: Bundle) {
        super.onSaveInstanceState(outState)
        outState.putBundle("pendingWidgetOp", pendingWidgetOp)
        outState.putInt("themeCheckRetries", themeCheckRetries)
        pendingWidgetResult?.let { outState.putBoolean("pendingWidgetResult", it) }
    }

    private fun homeFragment(): HomeFragment? =
        supportFragmentManager.findFragmentById(R.id.nav_host_fragment)
            ?.childFragmentManager?.primaryNavigationFragment as? HomeFragment

    private fun deliverWidgetResult(success: Boolean) {
        val controller = homeFragment()?.widgetController
        if (controller != null) controller.onPendingWidgetResult(success)
        else pendingWidgetResult = success
    }

    // AppWidgetHost.startAppWidgetConfigureActivityForResult (the only way to configure a
    // work-profile widget) reports here, not through an ActivityResultLauncher
    @Deprecated("Needed for AppWidgetHost's configure flow")
    @Suppress("DEPRECATION")
    override fun onActivityResult(requestCode: Int, resultCode: Int, data: Intent?) {
        super.onActivityResult(requestCode, resultCode, data)
        if (requestCode == REQUEST_CONFIGURE_PROFILE_WIDGET)
            deliverWidgetResult(resultCode == Activity.RESULT_OK)
    }

    override fun onDestroy() {
        onAdminResult = null
        super.onDestroy()
    }

    override fun onStart() {
        super.onStart()
        try { appWidgetHost.startListening() } catch (e: Exception) { CrashReporter.reportNonFatal("MainActivity: Widget host error", e) }
        GrayscaleController.onLauncherStarted(this)
        checkTheme()
    }

    override fun onResume() {
        super.onResume()
        // Not onStart: a translucent or finish-at-once app only pauses Parem,
        // and coming back from it must still bring colour back
        GrayscaleController.stopAppWatch()
        GrayscaleController.setAppForeground(this, false)
        // Notification access is granted in system settings; a bind that waits for it happens on the way back
        QuietNotificationsManager.rebindIfNeeded(this)
    }

    override fun onPause() {
        lastPauseMs = System.currentTimeMillis()
        super.onPause()
    }

    override fun onStop() {
        try { appWidgetHost.stopListening() } catch (e: Exception) { CrashReporter.reportNonFatal("MainActivity: Widget host error", e) }
        GrayscaleController.onLauncherStopped(this)
        if (GrayscaleController.hasMarkedApps(this) && GrayscaleController.appModeReady(this))
            GrayscaleController.startAppWatch(this, lastPauseMs)
        super.onStop()
    }

    // Deliberately NOT popping to home in onUserLeaveHint: that hint also fires
    // when a settings row launches an activity for a result (settings import's
    // document picker, the contact-permission prompt), and popping destroys the
    // fragment whose ActivityResult callback the result must come back to — the
    // result then vanishes silently. Pressing home always lands in onNewIntent
    // (singleTask HOME activity), which covers the "reset to home screen" intent.
    override fun onNewIntent(intent: Intent?) {
        backToHomeScreen()
        super.onNewIntent(intent)
    }

    // Reached only when no focused view consumed the key, so a focused home slot
    // still gets d-pad/enter and the drawer's search field gets its own typing
    override fun onKeyDown(keyCode: Int, event: KeyEvent): Boolean {
        if (event.repeatCount == 0 && navController.currentDestination?.id == R.id.mainFragment) {
            val query = HomeKeyInput.drawerQuery(
                isMenuKey = keyCode == KeyEvent.KEYCODE_MENU,
                unicodeChar = event.unicodeChar,
                hasShortcutModifier = event.isCtrlPressed || event.isAltPressed || event.isMetaPressed
            )
            val home = homeFragment()
            if (query != null && home != null && home.isAdded) {
                home.showAppList(Constants.FLAG_LAUNCH_APP, query = query)
                return true
            }
        }
        return super.onKeyDown(keyCode, event)
    }

    override fun onConfigurationChanged(newConfig: Configuration) {
        super.onConfigurationChanged(newConfig)
        AppCompatDelegate.setDefaultNightMode(prefs.appTheme)
        val previousNightMode = nightMode
        nightMode = newConfig.uiMode and Configuration.UI_MODE_NIGHT_MASK
        if (isRecreating || !NightModeChange.needsRestyle(previousNightMode, nightMode, prefs.appTheme)) return
        isRecreating = true
        if (prefs.dailyWallpaper) {
            setPlainWallpaper()
            viewModel.setWallpaperWorker()
        }
        recreate()
    }

    private fun initObservers(viewModel: MainViewModel) {
        viewModel.resetLauncherLiveData.observe(this) {
            if (isParemDefault(this))
                resetLauncherViaFakeActivity()
            else
                showLauncherSelector(launcherSelectorLauncher)
        }
        viewModel.showDialog.observe(this) {
            if (isFinishing || isDestroyed) return@observe
            when (it) {
                Constants.Dialog.GRAYSCALE_USAGE_ACCESS -> {
                    BottomSheetMenu(this)
                        .title(getString(R.string.grayscale))
                        .message(getString(R.string.grayscale_app_needs_usage))
                        .option(getString(R.string.agree)) { com.parem.launcher.ui.BadHabitDialogs.openUsageAccessSettings(this) }
                        .option(getString(R.string.not_now), dimmed = true) {}
                        .show()
                }

                Constants.Dialog.GRAYSCALE_DEFAULT_HOME -> {
                    BottomSheetMenu(this)
                        .title(getString(R.string.grayscale))
                        .message(getString(R.string.grayscale_app_needs_default))
                        .option(getString(R.string.set_as_default_launcher)) { viewModel.resetLauncherLiveData.call() }
                        .option(getString(R.string.not_now), dimmed = true) {}
                        .show()
                }
            }
        }
    }

    @SuppressLint("SourceLockedOrientationActivity")
    private fun setupOrientation() {
        // Set both ways: a fold/unfold recreate must not keep a stale portrait lock
        requestedOrientation = if (resources.getBoolean(R.bool.lock_portrait))
            ActivityInfo.SCREEN_ORIENTATION_PORTRAIT
        else ActivityInfo.SCREEN_ORIENTATION_UNSPECIFIED
    }

    private fun backToHomeScreen() {
        if (!lifecycle.currentState.isAtLeast(Lifecycle.State.STARTED)) return
        // Becoming home (chooser "Always", or Home pressed in system settings) arrives
        // as a HOME intent; popping here would skip onboarding's Calm screen
        if (navController.currentDestination?.id == R.id.onboardingFragment) return
        if (navController.currentDestination?.id != R.id.mainFragment)
            navController.popBackStack(R.id.mainFragment, false)
    }

    private fun setPlainWallpaper() {
        if (this.isDarkThemeOn())
            setPlainWallpaper(this, android.R.color.black)
        else setPlainWallpaper(this, android.R.color.white)
    }

    // Not the inherited Olauncher 4-hour self-recreate + cacheDir wipe, which
    // was removed: this force-recreate on wrong resolved theme colors is a
    // separate mechanism.
    private fun checkTheme() {
        themeCheckJob?.cancel()
        themeCheckJob = lifecycleScope.launch {
            delay(200)
            if ((prefs.appTheme == AppCompatDelegate.MODE_NIGHT_YES && getColorFromAttr(R.attr.primaryColor) != getColor(R.color.white))
                || (prefs.appTheme == AppCompatDelegate.MODE_NIGHT_NO && getColorFromAttr(R.attr.primaryColor) != getColor(R.color.black))
            ) {
                if (themeCheckRetries++ < 2)
                    recreate()
            } else {
                themeCheckRetries = 0
            }
        }
    }

    /**
     * Remembers falling back to the framework's error view, so Home makes a fresh
     * view instead of reusing this one (never reset: a needless fresh view is harmless).
     */
    class WidgetHostView(context: Context) : AppWidgetHostView(context) {
        var showedError = false
            private set

        override fun getErrorView(): View = super.getErrorView().also { showedError = true }
    }

    companion object {
        const val REQUEST_CONFIGURE_PROFILE_WIDGET = 0x5701
    }
}