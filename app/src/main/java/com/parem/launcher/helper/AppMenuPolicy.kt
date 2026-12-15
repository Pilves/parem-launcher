package com.parem.launcher.helper

/** Package-only settings must never operate on a different profile's copy. */
object AppMenuPolicy {
    // The order is also the bit position in the mask returned by policy.rs.
    enum class Action { INFO, RENAME, LIMIT, PAUSE, GRAYSCALE, HIDE, SHOW, UNINSTALL }

    fun actions(
        personal: Boolean,
        privateApp: Boolean,
        hidden: Boolean,
        home: Boolean,
        gated: Boolean,
        uninstallable: Boolean,
    ): List<Action> {
        val mask = NativeCore.menu(personal, privateApp, hidden, home, gated, uninstallable)
        return Action.entries.filter { mask and (1 shl it.ordinal) != 0 }
    }
}
