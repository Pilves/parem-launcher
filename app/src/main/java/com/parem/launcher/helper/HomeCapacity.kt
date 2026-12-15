package com.parem.launcher.helper

/**
 * The home-slot fitting arithmetic shared by HomeSlotsController (which hides
 * rows that do not fit) and HomeWidgetController (which refuses a widget that
 * would hide one). Pure: heights are pixels already measured by the caller.
 */
object HomeCapacity {

    /** Padding in a target column that clears a clock measured in window coordinates. */
    fun topPadding(clockBottom: Int, columnTop: Int, gap: Int): Int =
        NativeCore.topPadding(clockBottom, columnTop, gap)

    /** Rows of [rowHeightPx] that fit in [usableHeightPx]; 0 when nothing is measured yet. */
    fun fitting(usableHeightPx: Int, rowHeightPx: Int): Int =
        NativeCore.fittingSlots(usableHeightPx, rowHeightPx)

    /** Labels of the occupied slots among the first [shown] that fall beyond [capacity]. */
    fun hiddenLabels(slotLabels: List<String>, shown: Int, capacity: Int): List<String> {
        if (capacity >= shown) return emptyList()
        return slotLabels.take(shown).drop(capacity.coerceAtLeast(0)).filter { it.isNotBlank() }
    }

    fun canAddWidget(roomPx: Int?, widgetHeightPx: Int): Boolean =
        NativeCore.widgetFits(saved = 0, measured = roomPx != null, room = roomPx ?: 0, height = widgetHeightPx)

    /** Pixels left under [rows] rows of [rowHeightPx]; negative when they already overflow. */
    fun room(usableHeightPx: Int, rowHeightPx: Int, rows: Int): Int =
        NativeCore.widgetRoom(usableHeightPx, rowHeightPx, rows)
}
