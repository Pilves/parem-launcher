package com.parem.launcher.ui

import android.content.Intent
import android.os.Bundle
import android.view.LayoutInflater
import android.view.View
import android.view.ViewGroup
import androidx.activity.result.ActivityResultLauncher
import androidx.activity.result.contract.ActivityResultContracts
import androidx.lifecycle.ViewModelProvider
import androidx.lifecycle.lifecycleScope
import androidx.navigation.fragment.findNavController
import com.parem.launcher.MainViewModel
import com.parem.launcher.R
import com.parem.launcher.data.Constants
import com.parem.launcher.data.Prefs
import com.parem.launcher.databinding.FragmentSettingsBinding
import com.parem.launcher.helper.FocusModeManager
import com.parem.launcher.helper.GestureLetterManager
import com.parem.launcher.helper.padForSystemBars
import com.parem.launcher.helper.isParemDefault
import com.parem.launcher.helper.WeatherManager
import com.parem.launcher.helper.WellbeingRowState
import com.parem.launcher.helper.appUsagePermissionGranted
import com.parem.launcher.helper.skipAnimations
import com.parem.launcher.ui.settings.AppInfoSettingsCard
import com.parem.launcher.ui.settings.AppearanceSettingsCard
import com.parem.launcher.ui.settings.GesturesSettingsCard
import com.parem.launcher.ui.settings.HomeScreenSettingsCard
import com.parem.launcher.ui.settings.WellbeingSettingsCard
import com.parem.launcher.ui.settings.bindSwitchRow
import com.parem.launcher.ui.settings.bindValueRow
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/**
 * Settings screen. Split into per-card helper classes under ui/settings/
 * (see ARCHITECTURE.md), each mirroring HomeWidgetController's shape: a class
 * taking (fragment, binding, prefs [, viewModel]) that owns one visual card's
 * click listeners, populate functions, and observers.
 *
 * This fragment keeps only: binding lifecycle, constructing/wiring the cards,
 * and logic that's genuinely cross-section:
 *  - [populateWellbeingSection], since it sets three different cards' toggle
 *    texts (weather, gesture letters, focus mode) from one place.
 *  - [importSettingsLauncher], since ActivityResultLauncher must be registered
 *    in onCreate, before the cards (which own the export/import logic) exist.
 */
class SettingsFragment : BaseFragment() {

    private lateinit var prefs: Prefs
    private lateinit var viewModel: MainViewModel

    private var _binding: FragmentSettingsBinding? = null
    private val binding get() = _binding!!
    private var defaultHomeSearchPending = false
    private var defaultHomeRefresh: Job? = null

    /** Exposes binding liveness to card classes for async-callback guards. */
    internal fun isBindingAlive() = _binding != null

    private lateinit var importSettingsLauncher: ActivityResultLauncher<Intent>
    private lateinit var requestContactsPermissionLauncher: ActivityResultLauncher<String>
    private lateinit var requestNotificationPermissionLauncher: ActivityResultLauncher<String>
    private lateinit var fontFileLauncher: ActivityResultLauncher<Array<String>>
    // Cards hold the binding, so they live only as long as the view; results arrive
    // once the fragment is started again, when a new view has new cards
    private var appInfoCard: AppInfoSettingsCard? = null
    private var appearanceCard: AppearanceSettingsCard? = null
    private var homeScreenCard: HomeScreenSettingsCard? = null
    private var wellbeingCard: WellbeingSettingsCard? = null

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        importSettingsLauncher = registerForActivityResult(
            ActivityResultContracts.StartActivityForResult()
        ) { result ->
            if (result.resultCode == android.app.Activity.RESULT_OK) {
                result.data?.data?.let { uri -> appInfoCard?.importSettings(uri) }
            }
        }
        // Registered here (ActivityResult contracts must register before RESUMED);
        // only ever launched by the contact-search toggle in HomeScreenSettingsCard.
        requestContactsPermissionLauncher = registerForActivityResult(
            ActivityResultContracts.RequestPermission()
        ) { granted ->
            homeScreenCard?.onContactsPermissionResult(granted)
        }
        // Only launched by the grayscale pairing flow (the code is typed into a notification)
        requestNotificationPermissionLauncher = registerForActivityResult(
            ActivityResultContracts.RequestPermission()
        ) { granted ->
            wellbeingCard?.onNotificationPermissionResult(granted)
        }
        fontFileLauncher = registerForActivityResult(
            ActivityResultContracts.OpenDocument()
        ) { uri ->
            uri?.let { appearanceCard?.installFont(it) }
        }
    }

    override fun onCreateView(inflater: LayoutInflater, container: ViewGroup?, savedInstanceState: Bundle?): View {
        _binding = FragmentSettingsBinding.inflate(inflater, container, false)
        return binding.root
    }

    override fun onViewCreated(view: View, savedInstanceState: Bundle?) {
        super.onViewCreated(view, savedInstanceState)
        prefs = Prefs(requireContext())
        prefs.homeGuidanceLongPress = false
        viewModel = activity?.run {
            ViewModelProvider(this)[MainViewModel::class.java]
        } ?: throw Exception("Invalid Activity")
        viewModel.isParemDefault()
        binding.scrollView.padForSystemBars()

        appInfoCard = AppInfoSettingsCard(this, binding, prefs, viewModel, importSettingsLauncher).also { it.bind() }
        homeScreenCard = HomeScreenSettingsCard(this, binding, prefs, viewModel, requestContactsPermissionLauncher).also { it.bind() }
        appearanceCard = AppearanceSettingsCard(
            this, binding, prefs, viewModel, onWellbeingChanged = ::populateWellbeingSection,
            fontFileLauncher = fontFileLauncher,
        ).also { it.bind() }
        GesturesSettingsCard(this, binding, prefs, viewModel, onWellbeingChanged = ::populateWellbeingSection).bind()
        wellbeingCard = WellbeingSettingsCard(
            this, binding, prefs, viewModel, onWellbeingChanged = ::populateWellbeingSection,
            requestNotificationPermission = requestNotificationPermissionLauncher,
        ).also { it.bind() }

        populateWellbeingSection()
        Motion.pressChildren(binding.scrollLayout)

        // Consumed once: returning from a picker this screen opened rebuilds
        // the view, and that must not jump back to the searched row.
        arguments?.getInt(Constants.Key.SETTING)?.takeIf { it != 0 }?.let { anchor ->
            arguments?.remove(Constants.Key.SETTING)
            if (anchor == R.id.setLauncher) {
                defaultHomeSearchPending = true
            } else binding.scrollView.post { if (_binding != null) scrollToSetting(anchor) }
        }

        // Focus mode / screen-time dialogs rank apps by today's usage; without this
        // the list is empty unless the app drawer happened to load first
        if (requireContext().appUsagePermissionGranted())
            viewModel.getPerAppScreenTime()
    }

    /**
     * Navigates only while Settings is still the current destination: a fast
     * double-tap on a row would otherwise fire the settings action a second
     * time from the app list, which has no such action, and crash.
     */
    internal fun navigateFromSettings(actionId: Int, args: Bundle? = null) {
        if (!isAdded) return
        val nav = findNavController()
        if (nav.currentDestination?.id != R.id.settingsFragment) return
        nav.navigate(actionId, args)
    }

    /**
     * Puts the row an omnibox search named a third of the way down and fades
     * it in once so the eye lands on it. The row is the anchor's ancestor
     * directly inside its card, so a quiet sub-row hidden while the feature is
     * off lands on the quiet group. A row this layout lacks (layout-land has
     * fewer rows) leaves the screen at the top.
     */
    private fun scrollToSetting(anchorId: Int) {
        val b = _binding ?: return
        if (anchorId == R.id.quietNotifAllowed || anchorId == R.id.quietNotifSilent) {
            wellbeingCard?.openQuietControl(anchorId)
            return
        }
        val actualAnchor = if (anchorId == R.id.setLauncher && b.setLauncherTop.visibility == View.VISIBLE)
            R.id.setLauncherTop else anchorId
        val anchor = b.root.findViewById<View>(actualAnchor) ?: return
        // anchor … row, card — everything below scrollLayout
        val chain = generateSequence(anchor) { it.parent as? View }.takeWhile { it !== b.scrollLayout }.toList()
        val row = chain.getOrNull(chain.size - 2) ?: anchor
        if (chain.dropWhile { it !== row }.any { it.visibility != View.VISIBLE }) return
        val rect = android.graphics.Rect()
        row.getDrawingRect(rect)
        b.scrollView.offsetDescendantRectToMyCoords(row, rect)
        b.scrollView.scrollTo(0, (rect.top - b.scrollView.height / 3).coerceAtLeast(0))
        if (!requireContext().skipAnimations()) {
            row.alpha = 0.2f
            row.animate().alpha(1f).setDuration(resources.getInteger(R.integer.motion_medium).toLong()).start()
        }
    }

    internal fun populateWellbeingSection() {
        // Also reached from sheet dismiss listeners, which can run after onDestroyView
        if (_binding == null) return
        val ctx = requireContext()
        binding.focusModeToggle?.text = getString(
            when (WellbeingRowState.focus(
                active = FocusModeManager.isActive(ctx),
                scheduleEnabled = FocusModeManager.isScheduleEnabled(ctx),
                hasWindows = FocusModeManager.getSchedule(ctx).isNotEmpty(),
            )) {
                WellbeingRowState.Row.ON -> R.string.on
                WellbeingRowState.Row.SCHEDULED -> R.string.focus_scheduled
                else -> R.string.off
            }
        )
        binding.focusModeRow?.bindValueRow(binding.focusModeToggle?.text)

        binding.gestureLettersToggle?.text = if (GestureLetterManager.isEnabled(requireContext())) getString(R.string.on) else getString(R.string.off)
        binding.weatherToggle?.text = if (WeatherManager.isEnabled(requireContext())) {
            val city = WeatherManager.getCityName(requireContext())
            city.ifEmpty { getString(R.string.on) }
        } else getString(R.string.off)
        // Not a switch: tapping while on opens the letter config, not off
        binding.gestureLettersRow?.bindValueRow(binding.gestureLettersToggle?.text)
        binding.weatherRow?.bindValueRow(binding.weatherToggle?.text)
    }

    override fun onResume() {
        super.onResume()
        if (::viewModel.isInitialized) {
            viewModel.isParemDefault()
            // The shared LiveData can contain the previous home role. Resolve the
            // current role before showing either row or scrolling a search result.
            defaultHomeRefresh?.cancel()
            val appContext = requireContext().applicationContext
            defaultHomeRefresh = viewLifecycleOwner.lifecycleScope.launch {
                val isDefault = withContext(Dispatchers.IO) { isParemDefault(appContext) }
                val b = _binding ?: return@launch
                b.setLauncherTop.visibility = if (isDefault) View.GONE else View.VISIBLE
                b.setLauncher.visibility = if (isDefault) View.VISIBLE else View.GONE
                if (defaultHomeSearchPending) {
                    defaultHomeSearchPending = false
                    b.scrollView.post { if (_binding === b) scrollToSetting(R.id.setLauncher) }
                }
            }
        }
    }

    override fun onDestroyView() {
        super.onDestroyView()
        defaultHomeSearchPending = false
        defaultHomeRefresh?.cancel()
        defaultHomeRefresh = null
        appInfoCard = null
        appearanceCard = null
        homeScreenCard = null
        wellbeingCard = null
        _binding = null
    }

}
