package com.parem.launcher.helper

/** Decide when a swipe turns into a letter, then recognize the complete stroke on release. */
object GestureLetterRecognizer {
    data class Point(val x: Double, val y: Double)

    internal enum class Move { WAIT, START, ADVANCE_ANCHOR, CAPTURE }

    /** One decision for the latest sample of each move until capture. */
    internal fun classifyMove(
        startX: Float, startY: Float,
        anchorX: Float, anchorY: Float,
        x: Float, y: Float,
        threshold: Float, started: Boolean,
    ): Move = Move.entries[NativeCore.strokeMove(startX, startY, anchorX, anchorY, x, y, threshold, started)]

    /** One interleaved buffer per active overlay. Keep room for ACTION_UP
     * even if a batch of historical samples just filled all 512 positions. */
    internal class Stroke {
        private val coordinates = DoubleArray((512 + 1) * 2)
        private var size = 0

        fun clear() { size = 0 }

        fun add(x: Float, y: Float) {
            if (size == coordinates.size - 2) size = NativeCore.compactStroke(coordinates, size)
            coordinates[size++] = x.toDouble()
            coordinates[size++] = y.toDouble()
        }

        fun finish(x: Float, y: Float): Char? {
            if (size < 4) return null
            coordinates[size] = x.toDouble()
            coordinates[size + 1] = y.toDouble()
            return recognize(coordinates, size + 2)
        }
    }

    fun recognize(points: List<Point>): Char? {
        if (points.size < 3) return null
        val coordinates = DoubleArray(points.size * 2)
        points.forEachIndexed { index, point ->
            coordinates[index * 2] = point.x
            coordinates[index * 2 + 1] = point.y
        }
        return recognize(coordinates, coordinates.size)
    }

    private fun recognize(coordinates: DoubleArray, size: Int): Char? =
        NativeCore.gesture(coordinates, size).takeIf { it != 0 }?.toChar()
}
