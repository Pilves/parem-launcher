package com.parem.launcher.helper

/**
 * The custom accessibility actions home exposes on mainLayout and on each slot.
 * TalkBack, Switch Access and Voice Access consume the raw swipes and the
 * long-press, so every place a gesture leads to needs one of these too.
 */
object HomeAccessibilityActions {

    enum class Kind { ALL_APPS, SETTINGS, NOTIFICATIONS, ADD_WIDGET, SWIPE_LEFT_APP, SWIPE_RIGHT_APP }

    data class Action(val kind: Kind, val appName: String = "")

    /** Pass null for a swipe app that isn't configured; see [configuredApp]. */
    fun forView(swipeLeftApp: String?, swipeRightApp: String?): List<Action> =
        NativeCore.accessibilityActions(swipeLeftApp != null, swipeRightApp != null).map {
            when (val kind = Kind.entries[it]) {
                Kind.SWIPE_LEFT_APP -> Action(kind, requireNotNull(swipeLeftApp))
                Kind.SWIPE_RIGHT_APP -> Action(kind, requireNotNull(swipeRightApp))
                else -> Action(kind)
            }
        }

    /**
     * The name to announce for a swipe that opens a chosen app, or null when the
     * swipe is off, does something other than open an app, or has no app picked
     * (it then falls back to camera/dialer, which has no name to announce).
     */
    fun configuredApp(enabled: Boolean, opensApp: Boolean, packageName: String, appName: String): String? =
        if (NativeCore.accessibleSwipe(enabled, opensApp, packageName.isNotEmpty())) appName.ifEmpty { packageName } else null
}
