package com.parem.launcher.ui.settings

import android.content.Context
import android.view.Gravity
import android.view.ViewGroup
import android.widget.LinearLayout
import android.widget.TextView
import androidx.lifecycle.LifecycleOwner
import com.google.android.material.bottomsheet.BottomSheetDialog
import com.parem.launcher.R
import com.parem.launcher.helper.GestureLetterManager
import com.parem.launcher.helper.appLabelOrNull
import com.parem.launcher.helper.dpToPx
import com.parem.launcher.helper.getColorFromAttr
import com.parem.launcher.ui.BottomSheetMenu
import com.parem.launcher.ui.dismissOnDestroy

/**
 * Bottom sheet listing every supported gesture letter with its current app
 * mapping (or "Not set"), a per-row clear button, and a "disable" option.
 * Clearing a mapping dismisses the sheet and rebuilds it.
 *
 * @param lifecycleOwner The fragment's viewLifecycleOwner; the sheet, including
 * the rebuilt copy, is dismissed when it is destroyed.
 * @param onPickAppForLetter Called (with the dialog already dismissed) after the
 * user taps an unmapped/mapped letter row; navigates to the app list with the
 * letter as a navigation argument.
 * @param onDisabled Called after gesture letters are turned off, so the caller can
 * refresh its "Wellbeing" row texts.
 */
class GestureLetterConfigDialog(
    private val context: Context,
    private val lifecycleOwner: LifecycleOwner,
    private val onPickAppForLetter: (Char) -> Unit,
    private val onDisabled: () -> Unit,
) {

    fun show(): BottomSheetDialog {
        val menu = BottomSheetMenu(context)
            .title(context.getString(R.string.gesture_letters))
        lateinit var dialog: BottomSheetDialog

        val allMappings = GestureLetterManager.getAllMappings(context)
        for (letter in GestureLetterManager.getSupportedLetters()) {
            val mapping = allMappings[letter]
            val appLabel = mapping?.let { context.appLabelOrNull(it.first) ?: it.first }

            val row = LinearLayout(context).apply {
                orientation = LinearLayout.HORIZONTAL
                gravity = Gravity.CENTER_VERTICAL
                // Baseline alignment would size the row by the 48dp remove button's baseline
                isBaselineAligned = false
                setPadding(24.dpToPx(), 14.dpToPx(), 24.dpToPx(), 14.dpToPx())
            }

            val letterTv = TextView(context).apply {
                text = if (appLabel != null) "$letter  →  $appLabel"
                    else "$letter  —  ${context.getString(R.string.gesture_letter_not_set)}"
                textSize = 16f
                setTextColor(context.getColorFromAttr(R.attr.textColor))
                layoutParams = LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f)
                setOnClickListener {
                    dialog.dismiss()
                    onPickAppForLetter(letter)
                }
            }
            row.addView(letterTv)

            if (mapping != null) {
                val clearBtn = TextView(context).apply {
                    text = "✕"
                    textSize = 16f
                    setTextColor(context.getColorFromAttr(R.attr.textSecondaryColor))
                    contentDescription = context.getString(R.string.a11y_gesture_letter_clear, letter.toString())
                    gravity = Gravity.CENTER
                    val target = resources.getDimensionPixelSize(R.dimen.touch_target_min)
                    minimumWidth = target
                    minimumHeight = target
                    // Grows into the row's padding so the row keeps its height and the
                    // glyph keeps its place: 14dp is the row's vertical padding, and the
                    // end margin keeps the glyph's centre about 30dp from the row's end
                    layoutParams = LinearLayout.LayoutParams(
                        ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT,
                    ).apply {
                        topMargin = -14.dpToPx()
                        bottomMargin = -14.dpToPx()
                        marginEnd = -18.dpToPx()
                    }
                    setOnClickListener {
                        GestureLetterManager.removeMapping(context, letter)
                        dialog.dismiss()
                        show()
                    }
                }
                row.addView(clearBtn)
            }

            menu.customView(row)
        }

        menu.option(context.getString(R.string.disable), dimmed = true) {
            GestureLetterManager.setEnabled(context, false)
            onDisabled()
        }

        dialog = menu.show().dismissOnDestroy(lifecycleOwner)
        return dialog
    }
}
