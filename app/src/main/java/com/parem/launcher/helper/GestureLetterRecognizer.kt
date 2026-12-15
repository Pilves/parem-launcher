package com.parem.launcher.helper

/** Send a complete stroke once, after touch capture has finished. Zero means no confident match. */
object GestureLetterRecognizer {
    data class Point(val x: Double, val y: Double)

    fun recognize(points: List<Point>): Char? {
        if (points.size < 3) return null
        val coordinates = DoubleArray(points.size * 2)
        points.forEachIndexed { index, point ->
            coordinates[index * 2] = point.x
            coordinates[index * 2 + 1] = point.y
        }
        return NativeCore.gesture(coordinates).takeIf { it != 0 }?.toChar()
    }
}
