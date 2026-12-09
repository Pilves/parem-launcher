package com.parem.launcher.helper

import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.content.pm.ApplicationInfo
import android.content.res.Configuration
import android.content.res.Configuration.UI_MODE_NIGHT_YES
import android.net.Uri
import android.util.Log
import android.util.TypedValue
import android.widget.Toast
import androidx.annotation.AttrRes
import androidx.annotation.ColorInt
import com.parem.launcher.BuildConfig
import com.parem.launcher.R

fun Context.showToast(message: String?, duration: Int = Toast.LENGTH_SHORT) {
    if (message.isNullOrBlank()) return
    Toast.makeText(this, message, duration).show()
}

/** The app's label from PackageManager, or null when it is not installed. */
fun Context.appLabelOrNull(packageName: String): String? = try {
    packageManager.getApplicationLabel(packageManager.getApplicationInfo(packageName, 0)).toString()
} catch (_: Exception) {
    null
}

fun Context.onOff(on: Boolean): String = getString(if (on) R.string.on else R.string.off)

fun Context.showToast(stringResource: Int, duration: Int = Toast.LENGTH_SHORT) {
    Toast.makeText(this, getString(stringResource), duration).show()
}

fun isParemDefault(context: Context): Boolean = BuildConfig.APPLICATION_ID == getDefaultLauncherPackage(context)

fun getDefaultLauncherPackage(context: Context): String {
    val home = Intent(Intent.ACTION_MAIN).addCategory(Intent.CATEGORY_HOME)
    val activityInfo = context.packageManager.resolveActivity(home, 0)?.activityInfo ?: return "android"
    return activityInfo.packageName
}

fun Context.isDarkThemeOn(): Boolean =
    resources.configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK == UI_MODE_NIGHT_YES

fun Context.copyToClipboard(text: String) =
    (getSystemService(Context.CLIPBOARD_SERVICE) as ClipboardManager).setPrimaryClip(ClipData.newPlainText(getString(R.string.app_name), text))

fun Context.openUrl(url: String) {
    if (url.isEmpty()) return
    val safeUrl = WebShortcut.normalize(url) ?: run {
        showToast(getString(R.string.unable_to_open_link))
        return
    }
    try {
        val intent = Intent(Intent.ACTION_VIEW, Uri.parse(safeUrl))
        startActivity(intent)
    } catch (e: Exception) {
        showToast(getString(R.string.unable_to_open_link))
    }
}

fun Context.isSystemApp(packageName: String): Boolean {
    if (packageName.isBlank()) return true
    return try {
        val applicationInfo = packageManager.getApplicationInfo(packageName, 0)
        ((applicationInfo.flags and ApplicationInfo.FLAG_SYSTEM != 0)
                || (applicationInfo.flags and ApplicationInfo.FLAG_UPDATED_SYSTEM_APP != 0))
    } catch (e: Exception) {
        Log.e("Utils", "Failed to check if app is system app", e)
        false
    }
}

@ColorInt
fun Context.getColorFromAttr(@AttrRes attrColor: Int): Int {
    val typedValue = TypedValue()
    theme.resolveAttribute(attrColor, typedValue, true)
    return typedValue.data
}
