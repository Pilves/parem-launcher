package com.parem.launcher.ui.home

import android.content.Intent
import android.net.Uri
import android.os.Process
import androidx.appcompat.view.ContextThemeWrapper
import androidx.core.text.BidiFormatter
import com.google.android.material.snackbar.Snackbar
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.widget.TextView
import androidx.core.view.isVisible
import androidx.lifecycle.lifecycleScope
import com.parem.launcher.helper.CrashReporter
import com.parem.launcher.MainViewModel
import com.parem.launcher.R
import com.parem.launcher.data.AppModel
import com.parem.launcher.data.FolderApp
import com.parem.launcher.data.FolderGroup
import com.parem.launcher.data.Constants
import com.parem.launcher.data.Prefs
import com.parem.launcher.databinding.FragmentHomeBinding
import com.parem.launcher.helper.AppIconCache
import com.parem.launcher.helper.FolderManager
import com.parem.launcher.helper.Haptics
import com.parem.launcher.helper.HomeCapacity
import com.parem.launcher.helper.HomeSlotRows
import com.parem.launcher.helper.WebShortcut
import com.parem.launcher.helper.IconPackManager
import com.parem.launcher.helper.dpToPx
import com.parem.launcher.helper.getAppsList
import com.parem.launcher.helper.getUserHandleFromString
import com.parem.launcher.helper.isPackageInstalledCached
import com.parem.launcher.helper.showToast
import com.parem.launcher.helper.SlotSnapshot
import com.parem.launcher.helper.getColorFromAttr
import com.parem.launcher.helper.skipAnimations
import com.parem.launcher.ui.AppMenu
import com.parem.launcher.ui.dismissOnDestroy
import com.parem.launcher.helper.openSearch
import com.parem.launcher.ui.BadHabitDialogs
import com.parem.launcher.ui.BottomSheetMenu
import com.parem.launcher.ui.CreateFolderDialog
import com.parem.launcher.ui.HomeFragment
import com.parem.launcher.ui.WebsiteDialog
import kotlinx.coroutines.launch

/**
 * Owns the 8 home app slots: populating them (including the dynamic fitting
 * pass that publishes [MainViewModel.homeAppsCapacity]), launch and
 * limit-check flows, the per-slot long-press menu, folders, and home
 * alignment.
 *
 * Extracted from HomeFragment; mirrors HomeWidgetController's shape. Created
 * in HomeFragment.onViewCreated and released via [cleanup] in onDestroyView;
 * [isActive] guards every posted/async callback against running after release.
 */
class HomeSlotsController(
    private val fragment: HomeFragment,
    private val binding: FragmentHomeBinding,
    private val prefs: Prefs,
    private val viewModel: MainViewModel,
) {

    private val context get() = binding.root.context
    private val folderManager = FolderManager(context)

    // The 8 slot views, gathered once per view lifecycle so slot logic loops
    // instead of repeating per-view lines eight times
    var homeAppViews: List<TextView> = listOf(
        binding.homeApp1, binding.homeApp2, binding.homeApp3, binding.homeApp4,
        binding.homeApp5, binding.homeApp6, binding.homeApp7, binding.homeApp8
    )
        private set

    private var released = false
    private var undoBar: Snackbar? = null
    private var noticeBar: Snackbar? = null
    private var pendingRemoval: Pair<Int, SlotSnapshot>? = null
    private var announcedHidden: List<String> = emptyList()

    /**
     * Pixels left in the app column after the configured rows, measured by the
     * last fitting pass; null until one has run. HomeWidgetController checks a
     * new widget against it so adding one never hides an app.
     */
    var widgetRoomPx: Int? = null
        private set

    /**
     * Whether the active widget scroll view shares the app column (portrait);
     * the landscape layout gives widgets their own column, so they never cost rows.
     */
    val widgetsShareColumn: Boolean
        get() = activeWidgetScroll()?.parent === binding.homeAppsLayout

    private fun activeWidgetScroll() =
        if (prefs.widgetPlacement == Constants.WidgetPlacement.ABOVE) binding.widgetScrollViewAbove
        else binding.widgetScrollViewBelow

    init {
        homeAppViews.forEach {
            it.maxLines = 2
            it.ellipsize = android.text.TextUtils.TruncateAt.END
        }
        // The root is padded by the system-bar insets (padForSystemBars), which
        // can arrive or change after a fitting pass (status-bar toggle, nav mode);
        // re-fit when the column's height changes so no row ends under a bar.
        binding.homeAppsLayout.addOnLayoutChangeListener { _, _, top, _, bottom, _, oldTop, _, oldBottom ->
            val oldHeight = oldBottom - oldTop
            if (oldHeight > 0 && bottom - top != oldHeight) binding.homeAppsLayout.post {
                if (isActive()) populateHomeScreen(false)
            }
        }
    }

    private fun isActive(): Boolean = fragment.isAdded && !released

    fun cleanup() {
        invalidateUndo()
        noticeBar?.dismiss()
        noticeBar = null
        released = true
        homeAppViews = emptyList()
    }

    fun setHomeAlignment(horizontalGravity: Int = prefs.homeAlignment) {
        val verticalGravity = if (prefs.homeBottomAlignment) Gravity.BOTTOM else Gravity.CENTER_VERTICAL
        binding.homeAppsLayout.gravity = horizontalGravity or verticalGravity
        binding.dateTimeLayout.gravity = horizontalGravity
        homeAppViews.forEach { it.gravity = horizontalGravity }
    }

    fun populateHomeScreen(appCountUpdated: Boolean) {
        if (appCountUpdated) hideHomeApps()
        fragment.clockController?.populateDateTime()

        fragment.clockController?.populateScreenTime()

        widgetRoomPx = null
        val homeAppsNum = prefs.homeAppsNum.coerceAtMost(homeAppViews.size)

        val occupied = mutableListOf<Boolean>()
        for (i in 0 until homeAppsNum) {
            val slot = i + 1
            val view = homeAppViews[i]
            view.visibility = View.VISIBLE

            if (folderManager.isFolderSlot(slot)) {
                val folder = folderManager.getFolderGroup(slot)
                view.text = folder?.name ?: ""
                view.contentDescription = folder?.name ?: emptySlotHint()
            } else if (prefs.getHomeAppUrl(slot).isNotEmpty()) {
                // A website has no package: skip the installed check, and clear
                // the icon setHomeAppText would otherwise have reset
                view.text = prefs.getHomeAppName(slot)
                view.setCompoundDrawablesRelative(null, null, null, null)
                view.contentDescription = view.text
            } else {
                val appName = prefs.getHomeAppName(slot)
                if (!setHomeAppText(view, appName, prefs.getHomeAppPackage(slot), prefs.getHomeAppUser(slot))) {
                    prefs.setHomeAppName(slot, "")
                    prefs.setHomeAppPackage(slot, "")
                }
                view.contentDescription = appName.ifEmpty { emptySlotHint() }
            }
            occupied += folderManager.isFolderSlot(slot) || prefs.getHomeAppUrl(slot).isNotEmpty() ||
                prefs.getHomeAppName(slot).isNotEmpty() || prefs.getHomeAppPackage(slot).isNotEmpty()
        }
        val rows = HomeSlotRows.render(occupied, prefs.homeLayoutLocked)
        homeAppViews.forEachIndexed { index, view ->
            val row = rows.getOrNull(index) ?: HomeSlotRows.Row.HIDDEN
            view.hint = if (row == HomeSlotRows.Row.HINT) emptySlotHint() else null
            view.visibility = if (row == HomeSlotRows.Row.HIDDEN) View.GONE else View.VISIBLE
        }

        // Dynamic fitting: adjust padding to clear date/time, then hide overflow apps
        if (homeAppsNum > 0) {
            binding.homeAppsLayout.post {
                if (!isActive()) return@post
                val layout = binding.homeAppsLayout

                // Adjust top padding to clear the dateTimeLayout
                val dtLayout = binding.dateTimeLayout
                val clockLocation = IntArray(2)
                if (dtLayout.isVisible) dtLayout.getLocationInWindow(clockLocation)
                fun paddingFor(column: View): Int {
                    if (!dtLayout.isVisible) return (56 * context.resources.displayMetrics.density).toInt()
                    val columnLocation = IntArray(2)
                    column.getLocationInWindow(columnLocation)
                    return HomeCapacity.topPadding(
                        clockLocation[1] + dtLayout.height, columnLocation[1],
                        (8 * context.resources.displayMetrics.density).toInt()
                    )
                }
                val minTopPadding = paddingFor(layout)
                if (layout.paddingTop != minTopPadding) {
                    layout.setPadding(layout.paddingLeft, minTopPadding, layout.paddingRight, layout.paddingBottom)
                }

                // Landscape widget and app columns may have different window origins.
                (binding.widgetScrollViewAbove?.parent as? ViewGroup)
                    ?.takeIf { it !== layout }
                    ?.let { column ->
                        val columnPadding = paddingFor(column)
                        if (column.paddingTop != columnPadding)
                            column.setPadding(column.paddingLeft, columnPadding, column.paddingRight, column.paddingBottom)
                    }

                // Run fitting after the padding change has been laid out
                layout.post fitApps@{
                    if (!isActive()) return@fitApps

                    val availableHeight = layout.height - layout.paddingTop - layout.paddingBottom
                    if (layout.height <= 0) return@fitApps

                    // Subtract widget container height — but only when the widgets
                    // actually share this vertical column (portrait). The landscape
                    // layout puts them in their own column beside the apps, where
                    // their height must not shrink the app rows.
                    val widgetHeight = activeWidgetScroll()
                        ?.takeIf { it.isVisible && it.parent === layout }
                        ?.let { scroll ->
                            val margins = scroll.layoutParams as? ViewGroup.MarginLayoutParams
                            scroll.height + (margins?.topMargin ?: 0) + (margins?.bottomMargin ?: 0)
                        } ?: 0

                    // The touch-exploration "All apps" row shares the column too
                    val allAppsHeight = binding.homeAllApps.takeIf { it.isVisible }?.height ?: 0

                    val usableHeight = availableHeight - widgetHeight - allAppsHeight

                    // Measure height of a single app view
                    val firstVisible = homeAppViews.firstOrNull { it.isVisible }
                    val sample = firstVisible ?: homeAppViews.firstOrNull() ?: return@fitApps
                    if (firstVisible == null) {
                        val unspecified = View.MeasureSpec.makeMeasureSpec(0, View.MeasureSpec.UNSPECIFIED)
                        sample.measure(unspecified, unspecified)
                    }
                    val singleAppHeight = if (firstVisible == null) sample.measuredHeight else sample.height
                    if (singleAppHeight <= 0) return@fitApps

                    val maxFitting = HomeCapacity.fitting(usableHeight, singleAppHeight)
                    viewModel.homeAppsCapacity = maxFitting.coerceIn(1, 8)
                    widgetRoomPx = HomeCapacity.room(usableHeight, singleAppHeight, rows.count { it != HomeSlotRows.Row.HIDDEN })
                    val fitted = HomeSlotRows.fit(rows, maxFitting)
                    rows.forEachIndexed { index, row ->
                        if (fitted[index] == HomeSlotRows.Row.HIDDEN) homeAppViews[index].visibility = View.GONE
                    }
                    announceHidden(maxFitting, rows.indices.filter {
                        rows[it] == HomeSlotRows.Row.FILLED && fitted[it] == HomeSlotRows.Row.HIDDEN
                    }.map { homeAppViews[it].text.toString() }.filter { it.isNotBlank() })
                }
            }
        }
    }

    private fun setHomeAppText(textView: TextView, appName: String, packageName: String, userString: String): Boolean {
        // Cached check: up to 8 per-slot getActivityList IPCs per resume before PAREM-117
        val installed = try {
            isPackageInstalledCached(context, packageName, userString)
        } catch (e: Exception) {
            CrashReporter.reportNonFatal("HomeSlotsController.installed", e)
            // A failed lookup is not evidence of uninstall: preserve the slot.
            textView.text = appName
            return true
        }
        if (installed) {
            textView.text = appName
            if (prefs.showIcons && packageName.isNotEmpty()) {
                val iconSize = 20.dpToPx()
                val icon = if (prefs.iconPackPackage.isNotEmpty()) {
                    IconPackManager.getIconForApp(context, prefs.iconPackPackage, packageName, null)
                } else null
                val drawable = icon ?: AppIconCache.get(context, packageName)
                drawable?.setBounds(0, 0, iconSize, iconSize)
                textView.setCompoundDrawablesRelative(drawable, null, null, null)
                textView.compoundDrawablePadding = 8.dpToPx()
            } else {
                textView.setCompoundDrawablesRelative(null, null, null, null)
            }
            return true
        }
        textView.text = ""
        textView.setCompoundDrawablesRelative(null, null, null, null)
        return false
    }

    private fun hideHomeApps() {
        homeAppViews.forEach { it.visibility = View.GONE }
    }

    fun homeAppClicked(location: Int, sourceView: View? = null) {
        if (folderManager.isFolderSlot(location)) {
            toggleFolderExpansion(location)
            return
        }
        if (prefs.getHomeAppName(location).isEmpty()) {
            if (prefs.homeLayoutLocked) showLockedLayout() else showLongPressToast()
        }
        else launchApp(
            prefs.getHomeAppName(location),
            prefs.getHomeAppPackage(location),
            prefs.getHomeAppActivityClassName(location),
            prefs.getHomeAppUser(location),
            prefs.getHomeAppUrl(location).ifEmpty { null },
            sourceView
        )
    }

    /**
     * Every home launch route (slots, folders, gesture letters, swipe apps,
     * double-tap, clock/calendar) comes through here so focus, app limits and
     * the mindful pause apply to all of them. A website slot is gated on the
     * app that handles its URL, not on its empty package.
     */
    fun launchApp(appName: String, packageName: String, activityClassName: String?, userString: String, url: String? = null, sourceView: View? = null, sourceBounds: android.graphics.Rect? = null) {
        val launchBounds = sourceBounds ?: sourceView?.let { view -> android.graphics.Rect().takeIf { view.getGlobalVisibleRect(it) } }
        val ctx = fragment.context ?: return
        if (url != null) {
            val safeUrl = WebShortcut.normalize(url) ?: run {
                ctx.showToast(ctx.getString(R.string.unable_to_open_link))
                return
            }
            // The gated browser rides along as the package so selectedApp pins the intent to it
            BadHabitDialogs.gateWebOpen(
                ctx, fragment.viewLifecycleOwner.lifecycleScope, { fragment.isAdded },
                Intent(Intent.ACTION_VIEW, Uri.parse(safeUrl)),
                open = { browser -> openApp(appName, browser, activityClassName, userString, safeUrl) },
            )
            return
        }
        BadHabitDialogs.gateLaunch(
            ctx, fragment.viewLifecycleOwner.lifecycleScope, { fragment.isAdded },
            appName, packageName,
            open = { openApp(appName, packageName, activityClassName, userString, url, launchBounds) },
            ownProfile = getUserHandleFromString(ctx, userString) == Process.myUserHandle(),
        )
    }

    /** The search gestures (swipe-down, OPEN_SEARCH): gated on the app that handles web search. */
    fun launchSearch() {
        val ctx = fragment.context ?: return
        BadHabitDialogs.gateWebOpen(
            ctx, fragment.viewLifecycleOwner.lifecycleScope, { fragment.isAdded },
            Intent(Intent.ACTION_WEB_SEARCH), open = { browser -> ctx.openSearch(null, browser) },
        )
    }

    private fun openApp(appName: String, packageName: String, activityClassName: String?, userString: String, url: String?, sourceBounds: android.graphics.Rect? = null) {
        viewModel.selectedApp(
            AppModel(
                appName,
                null,
                packageName,
                activityClassName,
                false,
                getUserHandleFromString(context, userString),
                url
            ),
            Constants.FLAG_LAUNCH_APP, sourceBounds = sourceBounds
        )
    }

    private fun toggleFolderExpansion(slot: Int) {
        val folder = folderManager.getFolderGroup(slot) ?: return
        if (folder.apps.isEmpty()) return

        val menu = BottomSheetMenu(context).title(folder.name)
        for (app in folder.apps) {
            menu.optionWithSource(app.appName) { bounds ->
                launchApp(app.appName, app.packageName, app.activityClassName, app.userString, app.url.ifEmpty { null }, sourceBounds = bounds)
            }
        }
        menu.show().dismissOnDestroy(fragment.viewLifecycleOwner)
    }

    fun showHomeSlotMenu(slot: Int) {
        if (!isActive()) return
        if (prefs.homeLayoutLocked) { showLockedLayout(); return }
        val snapshot = captureSlot(slot)
        val user = getUserHandleFromString(context, snapshot.user)
        // Never turn a missing/private stored profile into actions on its personal copy.
        if (snapshot.folder == null && snapshot.packageName.isNotEmpty() && snapshot.url.isEmpty() && user.toString() == snapshot.user) {
            val app = AppModel(snapshot.name, null, snapshot.packageName, snapshot.activity,
                user = user)
            AppMenu.show(fragment, app, prefs, viewModel, homeSlot = slot,
                homeActions = { addSlotActions(it.sectionLabel(context.getString(R.string.app_menu_home_slot)), slot, snapshot) },
                onChanged = {
                    if (isActive()) { invalidateUndo(); populateHomeScreen(false) }
                })
        } else {
            val title = snapshot.folder?.name ?: snapshot.name.ifEmpty { context.getString(R.string.app_menu_add_home) }
            val menu = BottomSheetMenu(context).title(BidiFormatter.getInstance().unicodeWrap(title))
            if (snapshot.url.isNotEmpty() || snapshot.packageName.isNotEmpty()) menu.option(context.getString(R.string.rename)) {
                if (isActive()) AppMenu.rename(fragment, snapshot.name, onHome = true) { name ->
                    invalidateUndo()
                    prefs.setHomeAppName(slot, name)
                    populateHomeScreen(false)
                }
            }
            addSlotActions(menu, slot, snapshot)
            menu.show().dismissOnDestroy(fragment.viewLifecycleOwner)
        }
    }

    private fun addSlotActions(menu: BottomSheetMenu, slot: Int, snapshot: SlotSnapshot) {
        val occupied = snapshot.folder != null || snapshot.name.isNotEmpty() || snapshot.url.isNotEmpty() || snapshot.packageName.isNotEmpty()
        menu.option(context.getString(if (occupied) R.string.change_app else R.string.select_app)) {
            // A folder shows its own name, so a slot name written over it would never be seen
            val renamable = snapshot.folder == null && (snapshot.url.isNotEmpty() || snapshot.packageName.isNotEmpty())
            if (isActive() && !prefs.homeLayoutLocked) fragment.showAppList(slot, renamable, true)
        }
        menu.option(context.getString(R.string.add_website)) {
            if (isActive() && !prefs.homeLayoutLocked) WebsiteDialog(context) { url, label ->
                if (!isActive() || prefs.homeLayoutLocked) return@WebsiteDialog
                invalidateUndo()
                viewModel.selectedApp(AppModel(label, null, "", null, user = Process.myUserHandle(), url = url), slot)
            }.show().dismissOnDestroy(fragment.viewLifecycleOwner)
        }
        menu.option(context.getString(if (snapshot.folder != null) R.string.edit_folder else R.string.create_folder)) {
            if (isActive() && !prefs.homeLayoutLocked) showCreateFolderDialog(slot, snapshot.folder ?: folderSeed(snapshot))
        }
        if (occupied) menu.gap().option(context.getString(
            if (snapshot.folder != null) R.string.app_menu_remove_folder else R.string.app_menu_remove_home), destructive = true) {
            if (isActive() && !prefs.homeLayoutLocked) removeSlot(slot)
        }
    }

    private fun captureSlot(slot: Int) = SlotSnapshot(
        prefs.getHomeAppName(slot), prefs.getHomeAppPackage(slot), prefs.getHomeAppActivityClassName(slot),
        prefs.getHomeAppUser(slot), prefs.getHomeAppUrl(slot),
        folderManager.getFolderGroup(slot)?.let { it.copy(apps = it.apps.toList()) },
    )

    private fun writeSlot(slot: Int, value: SlotSnapshot) {
        prefs.setHomeAppName(slot, value.name)
        prefs.setHomeAppPackage(slot, value.packageName)
        prefs.setHomeAppActivityClassName(slot, value.activity)
        prefs.setHomeAppUser(slot, value.user)
        prefs.setHomeAppUrl(slot, value.url)
        if (value.folder == null) folderManager.removeFolder(slot)
        else folderManager.createFolder(slot, value.folder.name, value.folder.apps)
    }

    private fun invalidateUndo() {
        pendingRemoval = null
        undoBar?.dismiss()
        undoBar = null
    }

    private fun feedback(message: String): Snackbar {
        // The installed Material Snackbar reads these two durations from its context.
        val themed = if (context.skipAnimations()) ContextThemeWrapper(context, R.style.ParemInstantFeedback) else context
        return Snackbar.make(themed, binding.root, message, Snackbar.LENGTH_LONG)
            .setBackgroundTint(context.getColorFromAttr(R.attr.primaryInverseColor))
            .setTextColor(context.getColorFromAttr(R.attr.primaryColor))
            .setActionTextColor(context.getColorFromAttr(R.attr.primaryColor))
            .setTextMaxLines(4)
    }

    private fun removeSlot(slot: Int) {
        invalidateUndo()
        val before = captureSlot(slot)
        val removal = slot to before
        writeSlot(slot, SlotSnapshot())
        populateHomeScreen(false)
        pendingRemoval = removal
        val message = if (before.folder != null) context.getString(R.string.app_menu_folder_removed)
            else context.getString(R.string.app_menu_removed, BidiFormatter.getInstance().unicodeWrap(before.name))
        val bar = feedback(message).setAction(R.string.app_menu_undo) {
            if (isActive() && pendingRemoval === removal && !prefs.homeLayoutLocked) {
                before.restoreAfterRemoval(captureSlot(slot))?.let { writeSlot(slot, it) }
                invalidateUndo()
                populateHomeScreen(false)
            }
        }
        bar.addCallback(object : Snackbar.Callback() {
            override fun onDismissed(transientBottomBar: Snackbar?, event: Int) {
                if (undoBar === transientBottomBar) { undoBar = null; pendingRemoval = null }
            }
        })
        undoBar = bar
        bar.show()
    }

    /**
     * Names the apps the fitting pass just hid, once per change of that set,
     * so a widget, a resize or a font-size change never removes an app silently.
     */
    private fun announceHidden(capacity: Int, hidden: List<String>) {
        if (hidden == announcedHidden) return
        announcedHidden = hidden
        if (hidden.isEmpty()) return
        val names = BidiFormatter.getInstance().unicodeWrap(hidden.joinToString(", "))
        noticeBar?.dismiss()
        noticeBar = feedback(context.getString(R.string.home_apps_hidden, capacity, names))
            .also { it.show() }
    }

    private fun showLockedLayout() {
        homeAppViews.firstOrNull()?.let(Haptics::reject)
        noticeBar?.dismiss()
        noticeBar = feedback(context.getString(R.string.app_menu_layout_locked)).setAction(R.string.app_menu_unlock) {
            if (isActive()) { prefs.homeLayoutLocked = false; populateHomeScreen(false) }
        }.also { it.show() }
    }

    /** A folder made from an occupied slot starts with what the slot holds. */
    private fun folderSeed(slot: SlotSnapshot): FolderGroup? =
        if (slot.packageName.isEmpty() && slot.url.isEmpty()) null
        else FolderGroup("", listOf(FolderApp(slot.name, slot.packageName, slot.activity, slot.user, slot.url)))

    private fun showCreateFolderDialog(slot: Int, initial: FolderGroup?) {
        fragment.viewLifecycleOwner.lifecycleScope.launch {
            // Same source as the app drawer: all user profiles, non-hidden apps, no cap.
            val apps = getAppsList(context, prefs, includeRegularApps = true, includeHiddenApps = false)

            if (!isActive()) return@launch

            CreateFolderDialog(context, apps, initial) { folderName, selectedApps ->
                if (!isActive() || prefs.homeLayoutLocked) return@CreateFolderDialog
                invalidateUndo()
                prefs.setHomeAppName(slot, "")
                prefs.setHomeAppPackage(slot, "")
                prefs.setHomeAppUrl(slot, "")
                folderManager.createFolder(slot, folderName, selectedApps)
                populateHomeScreen(false)
            }.show().dismissOnDestroy(fragment.viewLifecycleOwner)
        }
    }

    private fun emptySlotHint(): String = context.getString(
        if (prefs.homeLayoutLocked) R.string.home_layout_locked else R.string.long_press_to_select_app
    )

    private fun showLongPressToast() = context.showToast(emptySlotHint())
}
