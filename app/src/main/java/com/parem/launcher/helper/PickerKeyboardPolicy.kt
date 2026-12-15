package com.parem.launcher.helper

/** Search focus and software-keyboard policy for app picker sheets. */
object PickerKeyboardPolicy {
    enum class Mode { LEAVE_FOCUS, FOCUS_ONLY, FOCUS_AND_SHOW }

    fun decide(touchExploration: Boolean, autoShow: Boolean, hardwareKeyboard: Boolean): Mode =
        Mode.entries[NativeCore.pickerKeyboard(touchExploration, autoShow, hardwareKeyboard)]
}
