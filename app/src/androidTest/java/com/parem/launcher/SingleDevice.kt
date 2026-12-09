package com.parem.launcher

/**
 * State-only cases run on the measured fastest CI profile; all other tests run everywhere.
 *
 * Tag a test only when screen size, orientation, fold state and API level cannot
 * change its outcome. Layout, the keyboard, gestures, measured bounds, system UI,
 * widgets and job scheduling stay on every leg. A tagged test that starts to
 * measure, rotate, type or open system UI loses the tag here and in
 * scripts/test-inventory/single-device.txt; the inventory check only compares
 * the two lists, so a wrong tag drops device coverage without a failure.
 */
@Target(AnnotationTarget.FUNCTION)
@Retention(AnnotationRetention.RUNTIME)
annotation class SingleDevice
