package com.parem.launcher.ui.settings

import android.content.ContentValues
import android.content.Intent
import android.net.Uri
import android.os.Environment
import android.os.Process
import android.provider.MediaStore
import android.view.View
import androidx.activity.result.ActivityResultLauncher
import androidx.core.os.bundleOf
import androidx.lifecycle.lifecycleScope
import com.parem.launcher.BuildConfig
import com.parem.launcher.MainViewModel
import com.parem.launcher.R
import com.parem.launcher.data.Constants
import com.parem.launcher.data.Prefs
import com.parem.launcher.databinding.FragmentSettingsBinding
import com.parem.launcher.helper.AppLimitManager
import com.parem.launcher.helper.CrashReporter
import com.parem.launcher.helper.FocusModeManager
import com.parem.launcher.helper.IconPackManager
import com.parem.launcher.helper.SettingsImport
import com.parem.launcher.helper.notifications.QuietNotificationListener
import com.parem.launcher.helper.notifications.QuietNotificationsManager
import com.parem.launcher.helper.onOff
import com.parem.launcher.helper.openAppInfo
import com.parem.launcher.helper.openUrl
import com.parem.launcher.helper.showToast
import com.parem.launcher.ui.BottomSheetMenu
import com.parem.launcher.ui.SettingsFragment
import com.parem.launcher.ui.dismissOnDestroy
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONObject
import java.io.IOException

/**
 * Card 1 ("Parem Launcher"): app info, default-launcher prompt, about/github/
 * privacy links, and settings export/import.
 *
 * Extracted from SettingsFragment; mirrors HomeWidgetController's shape
 * (fragment/binding/prefs in the constructor). [importSettingsLauncher] must
 * still be registered by the fragment in onCreate (ActivityResultLauncher
 * registration requires that), so it's handed in rather than owned here; the
 * fragment's launcher callback calls back into [importSettings].
 */
class AppInfoSettingsCard(
    private val fragment: SettingsFragment,
    private val binding: FragmentSettingsBinding,
    private val prefs: Prefs,
    private val viewModel: MainViewModel,
    private val importSettingsLauncher: ActivityResultLauncher<Intent>,
) : View.OnClickListener {

    private val context get() = binding.root.context

    fun bind() {
        populateCrashReports()
        populateHiddenApps(prefs.hiddenApps.size)
        initClickListeners()
        initObservers()
    }

    private fun initClickListeners() {
        binding.hiddenAppsRow.setOnClickListener(this)
        binding.appInfo.setOnClickListener(this)
        binding.setLauncher.setOnClickListener(this)
        binding.setLauncherTop.setOnClickListener(this)
        binding.exportSettings?.setOnClickListener(this)
        binding.importSettings?.setOnClickListener(this)
        binding.aboutParem.setOnClickListener(this)
        binding.github.setOnClickListener(this)
        binding.privacy.setOnClickListener(this)
        binding.crashReportsRow.setOnClickListener(this)
    }

    private fun initObservers() {
        // Installed hidden apps, so the count agrees with the list it opens
        viewModel.hiddenApps.observe(fragment.viewLifecycleOwner) { it?.let { populateHiddenApps(it.size) } }
        viewModel.getHiddenApps()
    }

    override fun onClick(view: View) {
        when (view.id) {
            R.id.hiddenAppsRow -> showHiddenApps()
            R.id.appInfo -> openAppInfo(context, Process.myUserHandle(), BuildConfig.APPLICATION_ID)
            R.id.setLauncher, R.id.setLauncherTop -> viewModel.resetLauncherLiveData.call()
            R.id.exportSettings -> exportSettings()
            R.id.importSettings -> confirmImportSettings()
            R.id.aboutParem -> context.openUrl(Constants.URL_ABOUT_PAREM)
            R.id.github -> context.openUrl(Constants.URL_PAREM_GITHUB)
            R.id.privacy -> context.openUrl(Constants.URL_PAREM_PRIVACY)
            R.id.crashReportsRow -> toggleCrashReports()
        }
    }

    private fun toggleCrashReports() {
        prefs.crashReportsEnabled = !prefs.crashReportsEnabled
        // Turning it off also drops a report that is still waiting
        if (!prefs.crashReportsEnabled) CrashReporter.clear(context)
        populateCrashReports()
    }

    private fun populateCrashReports() {
        binding.crashReportsToggle.text =
            context.onOff(prefs.crashReportsEnabled)
        binding.crashReportsRow.bindSwitchRow(prefs.crashReportsEnabled)
    }

    private fun populateHiddenApps(count: Int) {
        binding.hiddenAppsCount.text = count.toString()
        binding.hiddenAppsRow.bindValueRow(count.toString())
    }

    private fun showHiddenApps() {
        if (prefs.hiddenApps.isEmpty()) {
            context.showToast(context.getString(R.string.no_hidden_apps))
            return
        }
        viewModel.getHiddenApps()
        fragment.navigateFromSettings(
            R.id.action_settingsFragment_to_appListFragment,
            bundleOf(Constants.Key.FLAG to Constants.FLAG_HIDDEN_APPS)
        )
    }

    private fun exportSettings() {
        val ctx = context
        val resolver = ctx.contentResolver
        fragment.viewLifecycleOwner.lifecycleScope.launch {
            try {
                val jsonString = withContext(Dispatchers.IO) {
                    val json = prefs.exportToJson()
                    json.toString(2)
                }

                withContext(Dispatchers.IO) {
                    val contentValues = ContentValues().apply {
                        put(MediaStore.Downloads.DISPLAY_NAME, "parem_settings.json")
                        put(MediaStore.Downloads.MIME_TYPE, "application/json")
                        put(MediaStore.Downloads.RELATIVE_PATH, Environment.DIRECTORY_DOWNLOADS)
                    }

                    val uri = resolver.insert(MediaStore.Downloads.EXTERNAL_CONTENT_URI, contentValues)
                        ?: throw IOException("Failed to create export file")
                    resolver.openOutputStream(uri)?.use { it.write(jsonString.toByteArray()) }
                }
                ctx.showToast(ctx.getString(R.string.settings_exported))
            } catch (e: Exception) {
                ctx.showToast(ctx.getString(R.string.settings_export_failed_plain))
            }
        }
    }

    private fun confirmImportSettings() {
        BottomSheetMenu(context)
            .message(context.getString(R.string.import_settings_confirm))
            .option(context.getString(R.string.confirm)) {
                val intent = Intent(Intent.ACTION_OPEN_DOCUMENT).apply {
                    addCategory(Intent.CATEGORY_OPENABLE)
                    type = "application/json"
                }
                // The launcher is unregistered once the fragment is destroyed
                if (fragment.isAdded) importSettingsLauncher.launch(intent)
            }
            .option(context.getString(R.string.cancel), dimmed = true) {}
            .show()
            .dismissOnDestroy(fragment.viewLifecycleOwner)
    }

    /** Called from the fragment's registerForActivityResult callback. */
    fun importSettings(uri: Uri) {
        val ctx = context
        val activity = fragment.requireActivity()
        fragment.viewLifecycleOwner.lifecycleScope.launch {
            try {
                val newlyAllowed = withContext(Dispatchers.IO) {
                    val stream = ctx.contentResolver.openInputStream(uri) ?: throw IOException("Cannot open settings")
                    val jsonString = stream.use { SettingsImport.readBounded(it) }
                    val allowedBefore = QuietNotificationsManager.getAllowed(ctx)
                    // Mid-session the file must not loosen Focus: ending it early goes through the countdown
                    prefs.importFromJson(JSONObject(jsonString), keepFocusSettings = FocusModeManager.isActive(ctx))
                    QuietNotificationsManager.getAllowed(ctx) - allowedBefore
                }
                // As in QuietNotificationsManager.setAllowed: a snoozed key would
                // swallow a newly allowed app's posts until its snooze ends
                if (newlyAllowed.isNotEmpty()) QuietNotificationListener.instance?.release(newlyAllowed)
                // recreate() keeps the process, so static caches over
                // imported keys must be dropped by hand
                AppLimitManager.clearCache()
                IconPackManager.clearCache()
                if (!fragment.isAdded) return@launch
                ctx.showToast(ctx.getString(R.string.settings_imported))
                activity.recreate()
            } catch (e: Exception) {
                if (fragment.isAdded) ctx.showToast(ctx.getString(R.string.settings_import_failed_plain))
            }
        }
    }
}
