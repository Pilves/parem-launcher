package com.parem.launcher.helper

/** Resolve a saved picker choice only when package, activity and profile identify one row. */
object DrawerPickerSelection {
    data class Identity(val packageName: String, val activity: String?, val user: String?)

    fun uniqueIndex(saved: Identity?, candidates: List<Identity>, personalUser: String): Int? {
        if (saved == null || saved.packageName.isBlank()) return null
        // Only equality bits cross JNI. Rust handles legacy blank users and ambiguous matches.
        val matches = IntArray(candidates.size)
        candidates.forEachIndexed { index, candidate ->
            if (candidate.packageName == saved.packageName) {
                var flags = 1
                if (candidate.activity == saved.activity) flags = flags or 2
                if (candidate.user == saved.user) flags = flags or 4
                if (candidate.user == personalUser) flags = flags or 8
                matches[index] = flags
            }
        }
        return NativeCore.pickerIndex(matches, !saved.activity.isNullOrBlank(), !saved.user.isNullOrBlank())
            .takeIf { it >= 0 }
    }
}
