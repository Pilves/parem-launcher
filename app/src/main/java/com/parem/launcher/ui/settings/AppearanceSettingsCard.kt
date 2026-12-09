package com.parem.launcher.ui.settings

import android.app.TimePickerDialog
import android.net.Uri
import android.view.View
import android.widget.Toast
import androidx.activity.result.ActivityResultLauncher
import androidx.appcompat.app.AppCompatDelegate
import androidx.core.view.doOnAttach
import androidx.lifecycle.lifecycleScope
import com.parem.launcher.MainViewModel
import com.parem.launcher.ui.Motion
import com.parem.launcher.R
import com.parem.launcher.data.Constants
import com.parem.launcher.data.Prefs
import com.parem.launcher.databinding.FragmentSettingsBinding
import com.parem.launcher.helper.CustomFont
import com.parem.launcher.helper.FontChoice
import com.parem.launcher.helper.TextScale
import com.parem.launcher.helper.ThemeScheduleManager
import com.parem.launcher.helper.WeatherManager
import com.parem.launcher.helper.isDarkThemeOn
import com.parem.launcher.helper.isParemDefault
import com.parem.launcher.helper.onOff
import com.parem.launcher.helper.openUrl
import com.parem.launcher.helper.setPlainWallpaper
import com.parem.launcher.helper.setStatusBarVisible
import com.parem.launcher.helper.showToast
import com.parem.launcher.ui.BottomSheetMenu
import com.parem.launcher.ui.SettingsFragment
import com.parem.launcher.ui.dismissOnDestroy
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.util.Locale

/**
 * Card 3 ("Appearance"): theme mode (incl. scheduled/sunrise-sunset), text
 * size, font, daily wallpaper, notification bar, and weather (city picker).
 *
 * Extracted from SettingsFragment; mirrors HomeWidgetController's shape.
 */
class AppearanceSettingsCard(
    private val fragment: SettingsFragment,
    private val binding: FragmentSettingsBinding,
    private val prefs: Prefs,
    private val viewModel: MainViewModel,
    private val onWellbeingChanged: () -> Unit,
    private val fontFileLauncher: ActivityResultLauncher<Array<String>>,
) : View.OnClickListener, View.OnLongClickListener {

    private val context get() = binding.root.context

    fun bind() {
        populateWallpaperText()
        populateAppThemeText()
        populateTextSize()
        populateFont()
        populateStatusBar()

        initClickListeners()
    }

    private fun initClickListeners() {
        binding.appThemeRow.setOnClickListener(this)
        binding.textSizeRow.setOnClickListener(this)
        binding.fontRow.setOnClickListener(this)
        binding.dailyWallpaperUrl.setOnClickListener(this)
        binding.dailyWallpaperRow.setOnClickListener(this)
        binding.dimWallpaperRow.setOnClickListener(this)
        binding.statusBarRow.setOnClickListener(this)
        binding.weatherRow?.setOnClickListener(this)


        binding.dailyWallpaperRow.setOnLongClickListener(this)
        binding.appThemeRow.setOnLongClickListener(this)
    }

    override fun onClick(view: View) {
        when (view.id) {
            R.id.dailyWallpaperUrl -> context.openUrl(prefs.dailyWallpaperUrl)
            R.id.dailyWallpaperRow -> toggleDailyWallpaperUpdate()
            R.id.dimWallpaperRow -> {
                prefs.dimWallpaper = !prefs.dimWallpaper
                populateWallpaperText()
            }
            R.id.statusBarRow -> toggleStatusBar()
            R.id.appThemeRow -> showThemePicker()
            R.id.textSizeRow -> showTextSizePicker()
            R.id.fontRow -> showFontPicker()

            R.id.weatherRow -> {
                if (WeatherManager.isEnabled(context)) {
                    WeatherManager.setEnabled(context, false)
                    WeatherManager.clearUnusedData(context)
                } else {
                    WeatherSettingsDialog(context, fragment.viewLifecycleOwner, onCityChosen = {
                        viewModel.resetWeatherThrottle()
                        onWellbeingChanged()
                    }).apply { show() }.dismissOnDestroy(fragment.viewLifecycleOwner)
                }
                onWellbeingChanged()
            }
        }
    }

    override fun onLongClick(view: View): Boolean {
        when (view.id) {
            R.id.dailyWallpaperRow -> removeWallpaper()
            R.id.appThemeRow -> showThemePicker()
        }
        return true
    }

    private fun toggleStatusBar() {
        prefs.showStatusBar = !prefs.showStatusBar
        populateStatusBar()
    }

    private fun populateStatusBar() {
        binding.statusBar.text = context.onOff(prefs.showStatusBar)
        binding.statusBarRow.bindSwitchRow(prefs.showStatusBar)
        // On a rotation restore this runs while MainActivity is still inflating its
        // layout, before setContentView installs the decor, and window.insetsController
        // throws. Once the view is attached the decor exists.
        binding.root.doOnAttach {
            if (!fragment.isAdded) return@doOnAttach
            fragment.requireActivity().setStatusBarVisible(prefs.showStatusBar)
        }
    }

    private fun removeWallpaper() {
        setPlainWallpaper(context, android.R.color.black)
        if (!prefs.dailyWallpaper) return
        prefs.dailyWallpaper = false
        populateWallpaperText()
        viewModel.cancelWallpaperWorker()
    }

    private fun toggleDailyWallpaperUpdate() {
        if (prefs.dailyWallpaper.not() && viewModel.isParemDefault.value == false) {
            context.showToast(R.string.set_as_default_launcher_first)
            return
        }
        prefs.dailyWallpaper = !prefs.dailyWallpaper
        populateWallpaperText()
        if (prefs.dailyWallpaper) {
            viewModel.setWallpaperWorker()
            showWallpaperToasts()
        } else viewModel.cancelWallpaperWorker()
    }

    private fun showWallpaperToasts() {
        if (isParemDefault(context))
            context.showToast(context.getString(R.string.your_wallpaper_will_update_shortly))
        else
            context.showToast(context.getString(R.string.parem_is_not_default_launcher), Toast.LENGTH_LONG)
    }

    private fun populateWallpaperText() {
        if (prefs.dailyWallpaper) binding.dailyWallpaper.text = context.getString(R.string.on)
        else binding.dailyWallpaper.text = context.getString(R.string.off)
        binding.dailyWallpaperRow.bindSwitchRow(prefs.dailyWallpaper)
        binding.dimWallpaper.text = context.onOff(prefs.dimWallpaper)
        binding.dimWallpaperRow.bindSwitchRow(prefs.dimWallpaper)
    }

    private fun showTextSizePicker() {
        val menu = BottomSheetMenu(context).title(context.getString(R.string.text_size))
        listOf(R.string.text_size_smaller to TextScale.SMALLER, R.string.text_size_medium to TextScale.DEFAULT,
            R.string.text_size_large to TextScale.LARGE, R.string.text_size_larger to TextScale.LARGER).forEach { (label, step) ->
            menu.option(context.getString(label), checked = TextScale.nearestStep(prefs.textSizeScale) == step, singleChoice = true) {
                updateTextSizeScale(step)
            }
        }
        menu.show().dismissOnDestroy(fragment.viewLifecycleOwner)
    }

    private fun updateTextSizeScale(step: Float) {
        if (TextScale.nearestStep(prefs.textSizeScale) == step) return
        prefs.textSizeScale = step
        fragment.activity?.recreate()
    }

    private fun populateTextSize() {
        // Pre-6.0 installs stored 0.6..1.3; show the step the activity actually applies
        binding.textSizeValue.text = context.getString(
            when (TextScale.nearestStep(prefs.textSizeScale)) {
                TextScale.SMALLER -> R.string.text_size_smaller
                TextScale.LARGE -> R.string.text_size_large
                TextScale.LARGER -> R.string.text_size_larger
                else -> R.string.text_size_medium
            }
        )
        binding.textSizeRow.bindValueRow(binding.textSizeValue.text)
    }

    private fun showFontPicker() {
        val current = fontInEffect()
        val menu = BottomSheetMenu(context).title(context.getString(R.string.font))
        FontChoice.labels.forEach { (choice, label) ->
            menu.option(context.getString(label), checked = current == choice, singleChoice = true) {
                if (prefs.fontChoice == choice) return@option
                prefs.fontChoice = choice
                // The font lives in a theme overlay applied in MainActivity.onCreate
                fragment.activity?.recreate()
            }
        }
        if (CustomFont.file(context).exists()) {
            menu.option(context.getString(R.string.font_custom), checked = current == FontChoice.CUSTOM, singleChoice = true) {
                if (prefs.fontChoice == FontChoice.CUSTOM) return@option
                prefs.fontChoice = FontChoice.CUSTOM
                fragment.activity?.recreate()
            }
        }
        menu.gap().option(context.getString(R.string.font_choose_file)) {
            // The launcher is unregistered once the fragment is destroyed
            if (fragment.isAdded) fontFileLauncher.launch(FONT_TYPES)
        }
        menu.show().dismissOnDestroy(fragment.viewLifecycleOwner)
    }

    /** Called from the fragment's registerForActivityResult callback. */
    fun installFont(uri: Uri) {
        val appContext = context.applicationContext
        fragment.viewLifecycleOwner.lifecycleScope.launch {
            // The copy cannot be interrupted, so the choice is stored with it: leaving
            // Settings mid-copy must not swap the file and leave the setting behind
            val installed = withContext(Dispatchers.IO) {
                CustomFont.install(appContext, uri).also { if (it) prefs.fontChoice = FontChoice.CUSTOM }
            }
            if (!fragment.isAdded || !fragment.isBindingAlive()) return@launch
            // Also when Custom was already chosen: the file behind it changed
            if (installed) fragment.activity?.recreate()
            else context.showToast(R.string.font_file_unusable)
        }
    }

    /**
     * Custom can be stored without a usable file (an import or device transfer carries the
     * number, not the file); the activity then draws Light, so settings must say Light.
     */
    private fun fontInEffect(): Int {
        val choice = prefs.fontChoice
        return if (choice == FontChoice.CUSTOM && CustomFont.active(context) == null) FontChoice.LIGHT else choice
    }

    private fun populateFont() {
        val current = fontInEffect()
        binding.fontValue.text = context.getString(
            if (current == FontChoice.CUSTOM) R.string.font_custom
            else FontChoice.labels.firstOrNull { it.first == current }?.second ?: R.string.font_light
        )
        binding.fontRow.bindValueRow(binding.fontValue.text)
    }

    // No early return when the mode already matches: leaving a schedule for the mode it
    // had applied changes nothing on screen, but the row must stop naming the schedule
    private fun updateTheme(appTheme: Int) {
        prefs.appTheme = appTheme
        populateAppThemeText(appTheme)
        setAppTheme(appTheme)
    }

    private fun setAppTheme(theme: Int) {
        if (AppCompatDelegate.getDefaultNightMode() == theme) return
        if (prefs.dailyWallpaper) {
            setPlainWallpaper(theme)
            viewModel.setWallpaperWorker()
        }
        fragment.activity?.recreate()
    }

    private fun setPlainWallpaper(appTheme: Int) {
        when (appTheme) {
            AppCompatDelegate.MODE_NIGHT_YES -> setPlainWallpaper(context, android.R.color.black)
            AppCompatDelegate.MODE_NIGHT_NO -> setPlainWallpaper(context, android.R.color.white)
            else -> {
                if (context.isDarkThemeOn())
                    setPlainWallpaper(context, android.R.color.black)
                else setPlainWallpaper(context, android.R.color.white)
            }
        }
    }

    private fun populateAppThemeText(appTheme: Int = prefs.appTheme) {
        val scheduleMode = ThemeScheduleManager.getMode(context)
        binding.appThemeText.text = when {
            scheduleMode == Constants.ThemeScheduleMode.SCHEDULED -> context.getString(R.string.scheduled)
            scheduleMode == Constants.ThemeScheduleMode.SUNRISE_SUNSET -> context.getString(R.string.sunrise_sunset)
            appTheme == AppCompatDelegate.MODE_NIGHT_YES -> context.getString(R.string.dark)
            appTheme == AppCompatDelegate.MODE_NIGHT_NO -> context.getString(R.string.light)
            else -> context.getString(R.string.system_default)
        }
        binding.appThemeRow.bindValueRow(binding.appThemeText.text)
    }

    private fun showThemePicker() {
        val schedule = ThemeScheduleManager.getMode(context)
        val manual = schedule == Constants.ThemeScheduleMode.MANUAL
        BottomSheetMenu(context)
            .title(context.getString(R.string.theme_mode))
            .option(context.getString(R.string.light), checked = manual && prefs.appTheme == AppCompatDelegate.MODE_NIGHT_NO, singleChoice = true) { setManualTheme(AppCompatDelegate.MODE_NIGHT_NO) }
            .option(context.getString(R.string.dark), checked = manual && prefs.appTheme == AppCompatDelegate.MODE_NIGHT_YES, singleChoice = true) { setManualTheme(AppCompatDelegate.MODE_NIGHT_YES) }
            .option(context.getString(R.string.system_default), checked = manual && prefs.appTheme != AppCompatDelegate.MODE_NIGHT_NO && prefs.appTheme != AppCompatDelegate.MODE_NIGHT_YES, singleChoice = true) { setManualTheme(AppCompatDelegate.MODE_NIGHT_FOLLOW_SYSTEM) }
            .option(context.getString(R.string.scheduled), checked = schedule == Constants.ThemeScheduleMode.SCHEDULED, singleChoice = true) { setScheduledTheme(Constants.ThemeScheduleMode.SCHEDULED) }
            .option(context.getString(R.string.sunrise_sunset), checked = schedule == Constants.ThemeScheduleMode.SUNRISE_SUNSET, singleChoice = true) { setScheduledTheme(Constants.ThemeScheduleMode.SUNRISE_SUNSET) }
            .show()
            .dismissOnDestroy(fragment.viewLifecycleOwner)
    }

    private fun setManualTheme(mode: Int) {
        ThemeScheduleManager.setMode(context, Constants.ThemeScheduleMode.MANUAL)
        ThemeScheduleManager.cancelWorker(context)
        updateTheme(mode)
    }

    private fun setScheduledTheme(scheduleMode: Int) {
        if (scheduleMode == Constants.ThemeScheduleMode.SCHEDULED) {
            // The schedule needs actual times; there was previously no UI for them
            promptScheduleTimes { applyScheduledTheme(scheduleMode) }
        } else {
            applyScheduledTheme(scheduleMode)
        }
    }

    private fun applyScheduledTheme(scheduleMode: Int) {
        val ctx = context
        ThemeScheduleManager.setMode(ctx, scheduleMode)
        ThemeScheduleManager.startWorker(ctx)
        // Apply immediately instead of waiting for the periodic worker's next run
        val newTheme = if (ThemeScheduleManager.shouldBeDark(ctx))
            AppCompatDelegate.MODE_NIGHT_YES else AppCompatDelegate.MODE_NIGHT_NO
        if (AppCompatDelegate.getDefaultNightMode() != newTheme) {
            prefs.appTheme = newTheme
            fragment.activity?.recreate()
        } else {
            populateAppThemeText()
        }
    }

    private fun promptScheduleTimes(onDone: () -> Unit) {
        val ctx = context
        fun parse(time: String, defH: Int): Pair<Int, Int> {
            val parts = time.split(":")
            return (parts.getOrNull(0)?.toIntOrNull() ?: defH) to (parts.getOrNull(1)?.toIntOrNull() ?: 0)
        }

        // Taken up front: the dark picker opens later, from the light one's callback
        val owner = fragment.viewLifecycleOwner
        val (lightH, lightM) = parse(ThemeScheduleManager.getLightTime(ctx), 7)
        // dismissOnDestroy after showing: it can only release a dismissed dialog once its window exists
        TimePickerDialog(ctx, { _, h, m ->
            ThemeScheduleManager.setLightTime(ctx, String.format(Locale.ROOT, "%02d:%02d", h, m))
            val (darkH, darkM) = parse(ThemeScheduleManager.getDarkTime(ctx), 19)
            TimePickerDialog(ctx, { _, h2, m2 ->
                ThemeScheduleManager.setDarkTime(ctx, String.format(Locale.ROOT, "%02d:%02d", h2, m2))
                onDone()
            }, darkH, darkM, true).apply { setTitle(ctx.getString(R.string.dark_theme_from)) }
                .also(Motion::showPopup).dismissOnDestroy(owner)
        }, lightH, lightM, true).apply { setTitle(ctx.getString(R.string.light_theme_from)) }
            .also(Motion::showPopup).dismissOnDestroy(owner)
    }

    private companion object {
        // Many file providers report fonts as octet-stream
        val FONT_TYPES = arrayOf(
            "font/*", "application/x-font-ttf", "application/x-font-otf",
            "application/vnd.ms-opentype", "application/octet-stream",
        )
    }
}
