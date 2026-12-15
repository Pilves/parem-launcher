package com.parem.launcher.helper

/** Filled slots retain their indices; at most the first empty slot is an add target. */
object HomeSlotRows {
    enum class Row { FILLED, HINT, HIDDEN }

    fun render(occupied: List<Boolean>, locked: Boolean): List<Row> =
        NativeCore.renderSlots(IntArray(occupied.size) { if (occupied[it]) 1 else 0 }, locked).map { Row.entries[it] }

    /** Keep filled rows ahead of the hint if height is constrained. */
    fun fit(rows: List<Row>, capacity: Int): List<Row> =
        NativeCore.fitSlots(IntArray(rows.size) { rows[it].ordinal }, capacity).map { Row.entries[it] }
}
