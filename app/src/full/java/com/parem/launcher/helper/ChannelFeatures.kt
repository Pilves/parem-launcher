package com.parem.launcher.helper

import android.Manifest
import android.app.Activity
import android.content.Context
import android.content.Intent
import android.os.Build
import android.provider.Settings
import androidx.core.app.ActivityCompat
import com.parem.launcher.R

/**
 * What the `full` build (GitHub, F-Droid, IzzyOnDroid) adds to the shared code.
 * The `play` source set has an object of the same name with all of it off, so
 * the pairing code, POST_NOTIFICATIONS and sideload help are absent from that
 * build rather than dead (docs/design/DECISIONS.md).
 */
object ChannelFeatures {

    /** Steps text and button label for the on-phone grant, or null where it can't run. */
    fun pairingPrompt(context: Context): Pair<String, String>? =
        if (GrayscalePairing.isSupported())
            context.getString(R.string.grayscale_grant_wifi) to context.getString(R.string.grayscale_pair_start)
        else null

    /** [turnOnNow] is false when the grant is for an app mark: see [GrayscaleController.finishGrant]. */
    fun startPairing(context: Context, turnOnNow: Boolean = true, askPermission: (String) -> Unit) {
        if (!GrayscalePairing.isSupported()) return
        if (GrayscalePairing.canNotify(context)) GrayscalePairing.start(context, turnOnNow)
        else askPermission(Manifest.permission.POST_NOTIFICATIONS)
    }

    fun onNotificationPermission(activity: Activity, granted: Boolean) {
        // Only the Grayscale rows' launchers report here; an app mark's prompt just means "tap again"
        if (granted && GrayscalePairing.isSupported()) {
            GrayscalePairing.start(activity, turnOnNow = true)
            return
        }
        activity.showToast(R.string.grayscale_pair_needs_notif)
        // Android has stopped asking, so another tap would do nothing
        if (!ActivityCompat.shouldShowRequestPermissionRationale(activity, Manifest.permission.POST_NOTIFICATIONS))
            activity.startActivity(
                Intent(Settings.ACTION_APP_NOTIFICATION_SETTINGS).putExtra(Settings.EXTRA_APP_PACKAGE, activity.packageName)
            )
    }

    /** Sideloaded installs get a greyed-out switch on Android 13+; Play installs never do. */
    fun restrictedSettingsNote(context: Context): String? =
        if (Build.VERSION.SDK_INT >= 33) context.getString(R.string.lock_consent_restricted) else null
}
