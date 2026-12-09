package com.parem.launcher.ui.settings

import android.view.View
import android.widget.TextView
import androidx.core.view.AccessibilityDelegateCompat
import androidx.core.view.ViewCompat
import androidx.core.view.accessibility.AccessibilityNodeInfoCompat
import com.parem.launcher.R
import com.parem.launcher.helper.onOff

// DESIGN.md "Accessibility": a settings row is one spoken node. The XML marks the container
// screenReaderFocusable with its label as contentDescription and silences the
// label and value children, so the row itself must carry the value as state.

/** A row whose tap flips it reads "label, switch, on/off". */
internal fun View.bindSwitchRow(on: Boolean) {
    ViewCompat.setStateDescription(this, context.getString(if (on) R.string.on else R.string.off))
    ViewCompat.setAccessibilityDelegate(this, object : AccessibilityDelegateCompat() {
        override fun onInitializeAccessibilityNodeInfo(host: View, info: AccessibilityNodeInfoCompat) {
            super.onInitializeAccessibilityNodeInfo(host, info)
            info.className = "android.widget.Switch"
            info.isCheckable = true
            info.isChecked = on
        }
    })
}

/** A row that opens a picker or sheet reads "label, current value", with no role. */
internal fun View.bindValueRow(value: CharSequence?) {
    ViewCompat.setStateDescription(this, value)
}

/** Shows on/off in the row's [value] view and states it on the row. */
internal fun View.bindSwitchRow(value: TextView, on: Boolean) {
    value.text = context.onOff(on)
    bindSwitchRow(on)
}

/** Shows [text] in the row's [value] view and states it on the row. */
internal fun View.bindValueRow(value: TextView, text: CharSequence) {
    value.text = text
    bindValueRow(value.text)
}
