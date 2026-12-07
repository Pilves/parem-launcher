package com.parem.launcher.ui

import android.app.admin.DevicePolicyManager
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.provider.Settings
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleEventObserver
import androidx.lifecycle.LifecycleOwner
import com.google.android.material.bottomsheet.BottomSheetDialog
import com.parem.launcher.MainActivity
import com.parem.launcher.R
import com.parem.launcher.helper.ChannelFeatures
import com.parem.launcher.helper.openSettingsScreen
import com.parem.launcher.helper.settingsPath
import com.parem.launcher.listener.DeviceAdmin

/** A lock disclosure must not survive its screen moving to the background. */
fun BottomSheetDialog.dismissLockSheetOnStop(owner: LifecycleOwner): BottomSheetDialog {
    val observer = object : LifecycleEventObserver {
        override fun onStateChanged(source: LifecycleOwner, event: Lifecycle.Event) {
            if (event == Lifecycle.Event.ON_STOP || event == Lifecycle.Event.ON_DESTROY) {
                source.lifecycle.removeObserver(this)
                dismiss()
            }
        }
    }
    owner.lifecycle.addObserver(observer)
    return this
}

/**
 * Play's prominent disclosure for the lock accessibility service. Every route
 * that would open accessibility settings shows this first; accepting is the
 * affirmative consent, so nothing is stored.
 *
 * Exactly one of [onAccept] / [onDecline] runs per sheet. The dismiss listener
 * fires after every option tap (BottomSheetMenu dismisses first, Dialog posts
 * the listener), so [decided] keeps a swipe-away from also declining after accept.
 * [onUseAdmin], when given, adds the device-admin fallback (M4-WP18); picking it
 * runs neither of the other two.
 */
fun Context.withRestrictedNote(body: String): String =
    ChannelFeatures.restrictedSettingsNote(this)?.let { body + "\n\n" + it } ?: body

fun showLockConsent(context: Context, onAccept: () -> Unit, onDecline: () -> Unit, onUseAdmin: (() -> Unit)? = null): BottomSheetDialog {
    var decided = false
    val body = context.withRestrictedNote(context.getString(R.string.lock_consent_body))
    val menu = BottomSheetMenu(context)
        .title(context.getString(R.string.double_tap_lock))
        .message(body)
        .option(context.getString(R.string.lock_consent_accept)) {
            decided = true
            onAccept()
        }
    if (onUseAdmin != null)
        menu.option(context.getString(R.string.lock_admin_option)) {
            decided = true
            onUseAdmin()
        }
    return menu.option(context.getString(R.string.lock_consent_decline), dimmed = true) {
            decided = true
            onDecline()
        }
        .onDismiss { if (!decided) onDecline() }
        .show()
}

/**
 * Shown once when the lock service worked here before and Android has since
 * turned it off. Unlike [showLockConsent], dismissing leaves the gesture set:
 * the user already chose double-tap lock, Android undid it. It still carries
 * the full disclosure and an explicit accept, because it routes into
 * accessibility settings (M2-WP5: consent before every such route).
 */
fun showLockServiceOff(context: Context, onAccept: () -> Unit, onUseAdmin: (() -> Unit)? = null): BottomSheetDialog {
    val body = context.withRestrictedNote(
        context.getString(R.string.lock_service_off_body) + "\n\n" + context.getString(R.string.lock_consent_body)
    )
    val menu = BottomSheetMenu(context)
        .title(context.getString(R.string.lock_service_off_title))
        .message(body)
        .option(context.getString(R.string.lock_consent_accept), onClick = onAccept)
    if (onUseAdmin != null)
        menu.option(context.getString(R.string.lock_admin_option), onClick = onUseAdmin)
    return menu.option(context.getString(R.string.lock_consent_decline), dimmed = true) {}
        .show()
}

/**
 * Where an accepted lock disclosure leads. A build without the Accessibility
 * settings screen leaves the service off, so the toast points at Settings ›
 * Gestures, where the device-admin fallback lives.
 */
fun openLockAccessibilitySettings(context: Context) = openSettingsScreen(
    context, Settings.ACTION_ACCESSIBILITY_SETTINGS,
    context.getString(R.string.lock_service_off_toast, context.settingsPath(R.string.gestures)),
)

/**
 * Opens the system device-admin activation screen for the lock fallback. The
 * PIN tradeoff is in [R.string.admin_permission_message], which the system shows
 * next to its own "Activate" button. [onResult] gets whether it was activated.
 */
fun requestLockAdmin(activity: MainActivity, onResult: (Boolean) -> Unit) {
    val intent = Intent(DevicePolicyManager.ACTION_ADD_DEVICE_ADMIN)
        .putExtra(DevicePolicyManager.EXTRA_DEVICE_ADMIN, ComponentName(activity, DeviceAdmin::class.java))
        .putExtra(DevicePolicyManager.EXTRA_ADD_EXPLANATION, activity.getString(R.string.admin_permission_message))
    activity.onAdminResult = onResult
    activity.enableAdminLauncher.launch(intent)
}
