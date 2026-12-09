package com.parem.launcher.ui

import android.app.Dialog
import android.content.Context
import android.graphics.Color
import android.graphics.drawable.ColorDrawable
import android.graphics.drawable.GradientDrawable
import android.graphics.drawable.RippleDrawable
import android.content.res.ColorStateList
import android.util.TypedValue
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.view.accessibility.AccessibilityNodeInfo
import android.widget.LinearLayout
import android.widget.ImageView
import androidx.core.view.AccessibilityDelegateCompat
import androidx.core.view.accessibility.AccessibilityNodeInfoCompat
import androidx.core.widget.TextViewCompat
import android.widget.TextView
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat
import androidx.fragment.app.Fragment
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleEventObserver
import androidx.lifecycle.LifecycleOwner
import com.google.android.material.bottomsheet.BottomSheetDialog
import com.parem.launcher.R
import com.parem.launcher.helper.CustomFont
import com.parem.launcher.helper.dpToPx
import com.parem.launcher.helper.getColorFromAttr
import com.parem.launcher.helper.onOff
import com.parem.launcher.helper.skipAnimations
import com.parem.launcher.helper.isEinkDisplay

/**
 * The sheet frame behind a rounded-corner content view must be transparent,
 * or the frame's own background fills the corners back in as square.
 */
fun BottomSheetDialog.transparentSheetFrame() {
    findViewById<View>(com.google.android.material.R.id.design_bottom_sheet)
        ?.setBackgroundColor(Color.TRANSPARENT)
}

/**
 * Drops the sheet's slide-in on e-ink (ghosting) and when any system animation
 * scale is 0. The system zeroes window animations only at *window* scale 0, so
 * without this a user who set only animator scale 0 would still see sheets slide.
 * Call before show(); sheets built outside [BottomSheetMenu] must call it themselves.
 */
fun BottomSheetDialog.disableAnimationsOnEink() {
    if (context.skipAnimations()) window?.setWindowAnimations(0)
}

/**
 * Dismisses the dialog when [owner] is destroyed. Dialogs live in the
 * activity's window, so a sheet opened from a fragment would otherwise stay
 * up after Home pops the fragment, and its callbacks would then reach a
 * fragment that is no longer attached.
 */
/** True while the fragment's view exists: the guard every sheet callback runs before touching it. */
val Fragment.isAlive: Boolean get() = isAdded && view != null

fun <T : Dialog> T.dismissOnDestroy(owner: LifecycleOwner): T {
    val observer = LifecycleEventObserver { _, event ->
        if (event == Lifecycle.Event.ON_DESTROY) dismiss()
    }
    owner.lifecycle.addObserver(observer)
    // Otherwise the owner keeps every dismissed sheet reachable. Window detach, not
    // setOnDismissListener: a Dialog holds one and callers set their own. Peek, so a call
    // before show() does not create the decor ahead of the dialog's onCreate.
    window?.peekDecorView()?.addOnAttachStateChangeListener(object : View.OnAttachStateChangeListener {
        override fun onViewAttachedToWindow(v: View) = Unit
        override fun onViewDetachedFromWindow(v: View) {
            v.removeOnAttachStateChangeListener(this)
            owner.lifecycle.removeObserver(observer)
        }
    })
    return this
}

/** Resolves the theme's selectableItemBackground for tap ripple on sheet rows. */
internal fun Context.selectableBackgroundRes(): Int {
    val tv = TypedValue()
    theme.resolveAttribute(android.R.attr.selectableItemBackground, tv, true)
    return tv.resourceId
}

/** A child picker cannot outlive the sheet that owns its pending selection. */
internal fun BottomSheetDialog.dismissWithParent(parent: BottomSheetDialog) {
    val parentView = parent.window?.decorView
    val listener = object : View.OnAttachStateChangeListener {
        override fun onViewAttachedToWindow(v: View) = Unit
        override fun onViewDetachedFromWindow(v: View) { dismiss() }
    }
    parentView?.addOnAttachStateChangeListener(listener)
    setOnDismissListener { parentView?.removeOnAttachStateChangeListener(listener) }
}

/** A reusable checkable sheet row for selections that remain open. */
class SheetCheckRow(context: Context) : LinearLayout(context) {
    private val label = TextView(context).apply {
        TextViewCompat.setTextAppearance(this, R.style.TextAppearance_Parem_SheetBody)
        setTextColor(context.getColorFromAttr(R.attr.textColor))
        importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_NO
    }
    private val check = ImageView(context).apply {
        setImageResource(R.drawable.ic_check)
        imageTintList = ColorStateList.valueOf(context.getColorFromAttr(R.attr.accentColor))
        importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_NO
    }
    var singleChoice: Boolean = false
    private var checkedState = false
    var checked: Boolean
        get() = checkedState
        set(value) = updateChecked(value, announce = true)

    /** RecyclerView binding is not a user selection change. */
    internal fun bindChecked(value: Boolean) = updateChecked(value, announce = false)

    private fun updateChecked(value: Boolean, announce: Boolean) {
        val changed = checkedState != value
        checkedState = value
        check.visibility = if (value) View.VISIBLE else View.INVISIBLE
        if (announce && changed && isAttachedToWindow) {
            sendAccessibilityEvent(android.view.accessibility.AccessibilityEvent.TYPE_WINDOW_CONTENT_CHANGED)
        }
    }
    var text: CharSequence
        get() = label.text
        set(value) { label.text = value; contentDescription = value }

    override fun onInitializeAccessibilityNodeInfo(info: AccessibilityNodeInfo) {
        super.onInitializeAccessibilityNodeInfo(info)
        // RecyclerView may replace or bypass an item delegate during a filter/rebind.
        info.className = if (singleChoice) "android.widget.RadioButton" else "android.widget.CheckBox"
        info.isCheckable = true
        info.isChecked = checked
        if (!singleChoice) AccessibilityNodeInfoCompat.wrap(info).stateDescription = context.onOff(checked)
    }

    init {
        orientation = HORIZONTAL
        gravity = Gravity.CENTER_VERTICAL
        minimumHeight = resources.getDimensionPixelSize(R.dimen.touch_target_min)
        val padding = resources.getDimensionPixelSize(R.dimen.sheet_padding_horizontal)
        setPadding(padding, 14.dpToPx(), padding, 14.dpToPx())
        setBackgroundResource(if (context.isEinkDisplay()) R.drawable.bg_eink_control else context.selectableBackgroundRes())
        isFocusable = true
        ViewCompat.setScreenReaderFocusable(this, true)
        addView(label, LayoutParams(0, LayoutParams.WRAP_CONTENT, 1f))
        addView(check, LayoutParams(24.dpToPx(), 24.dpToPx()).apply { marginStart = 8.dpToPx() })
        checked = false
    }
}

/**
 * Builder for the app's standard bottom-sheet menus: drag handle, optional
 * title/message, and tappable text rows. Every bottom sheet in the app should go
 * through this instead of hand-assembling the same LinearLayout pattern.
 */
class BottomSheetMenu(private val context: Context) {

    private val dialog = BottomSheetDialog(context)
    private val motionRows = mutableListOf<View>()
    private val horizontalPadding = context.resources.getDimensionPixelSize(R.dimen.sheet_padding_horizontal)
    private val container = LinearLayout(context).apply {
        orientation = LinearLayout.VERTICAL
        setBackgroundResource(R.drawable.bg_bottom_sheet)
        setPadding(0, 12.dpToPx(), 0, 24.dpToPx())
        addView(View(context).apply {
            layoutParams = LinearLayout.LayoutParams(32.dpToPx(), 4.dpToPx()).apply {
                gravity = Gravity.CENTER_HORIZONTAL
                bottomMargin = 16.dpToPx()
            }
            importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_NO
            background = GradientDrawable().apply {
                setColor(context.getColorFromAttr(R.attr.outlineColor))
                cornerRadius = 2.dpToPx().toFloat()
            }
        })
    }

    fun title(text: String): BottomSheetMenu {
        container.addView(TextView(context).apply {
            this.text = text
            TextViewCompat.setTextAppearance(this, R.style.TextAppearance_Parem_Title)
            ViewCompat.setAccessibilityHeading(this, true)
            setPadding(horizontalPadding, 8.dpToPx(), horizontalPadding, 8.dpToPx())
        })
        return this
    }

    fun message(text: String): BottomSheetMenu {
        container.addView(TextView(context).apply {
            this.text = text
            TextViewCompat.setTextAppearance(this, R.style.TextAppearance_Parem_SheetBody)
            setTextColor(context.getColorFromAttr(R.attr.textColor))
            setPadding(horizontalPadding, 8.dpToPx(), horizontalPadding, 16.dpToPx())
        })
        return this
    }

    /** A whole tappable row; input validation may opt out of automatic dismissal.
     * When [onSourceBounds] is supplied, it replaces [onClick]; use [optionWithSource]
     * for a source-aware action rather than passing both callbacks.
     */
    fun option(
        text: String,
        dimmed: Boolean = false,
        summary: String? = null,
        checked: Boolean? = null,
        dismissOnClick: Boolean = true,
        destructive: Boolean = false,
        primaryAction: Boolean = false,
        onSourceBounds: ((android.graphics.Rect?) -> Unit)? = null,
        singleChoice: Boolean = false,
        onClick: () -> Unit,
    ): BottomSheetMenu {
        lateinit var sourceLabel: TextView
        val row = LinearLayout(context).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            minimumHeight = context.resources.getDimensionPixelSize(R.dimen.touch_target_min)
            setPadding(horizontalPadding, 14.dpToPx(), horizontalPadding, 14.dpToPx())
            isFocusable = true
            if (context.isEinkDisplay()) {
                setBackgroundResource(R.drawable.bg_eink_control)
            } else if (primaryAction) {
                background = RippleDrawable(
                    ColorStateList.valueOf(context.getColorFromAttr(R.attr.onAccentColor) and 0x00ffffff or 0x33000000),
                    GradientDrawable().apply {
                        setColor(context.getColorFromAttr(R.attr.accentColor))
                        cornerRadius = context.resources.getDimension(R.dimen.corner_control)
                    }, null,
                )
            } else setBackgroundResource(context.selectableBackgroundRes())
            if (primaryAction) layoutParams = LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT,
            ).apply {
                setMargins(horizontalPadding, 16.dpToPx(), horizontalPadding, 0)
            }
            contentDescription = listOfNotNull(text, summary).joinToString(", ")
            ViewCompat.setScreenReaderFocusable(this, true)
            isSelected = checked == true
            if (checked != null && !singleChoice) ViewCompat.setStateDescription(this, context.onOff(checked))
            ViewCompat.setAccessibilityDelegate(this, object : AccessibilityDelegateCompat() {
                override fun onInitializeAccessibilityNodeInfo(host: View, info: AccessibilityNodeInfoCompat) {
                    super.onInitializeAccessibilityNodeInfo(host, info)
                    info.className = when {
                        checked == null -> "android.widget.Button"
                        singleChoice -> "android.widget.RadioButton"
                        else -> "android.widget.CheckBox"
                    }
                    if (checked != null) info.isSelected = false
                    info.isCheckable = checked != null
                    info.isChecked = checked == true
                }
            })
            setOnClickListener {
                val bounds = if (onSourceBounds != null) android.graphics.Rect().takeIf { sourceLabel.getGlobalVisibleRect(it) } else null
                if (dismissOnClick) dialog.dismiss()
                if (onSourceBounds != null) onSourceBounds(bounds) else onClick()
            }
        }
        val labels = LinearLayout(context).apply {
            orientation = LinearLayout.VERTICAL
            importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_NO_HIDE_DESCENDANTS
        }
        sourceLabel = TextView(context).apply {
            TextViewCompat.setTextAppearance(this, if (primaryAction) R.style.TextAppearance_Parem_SheetLabel else R.style.TextAppearance_Parem_SheetBody)
            this.text = text
            setShadowLayer(0f, 0f, 0f, Color.TRANSPARENT)
            setTextColor(context.getColorFromAttr(when {
                primaryAction && !context.isEinkDisplay() -> R.attr.onAccentColor
                destructive -> R.attr.destructiveColor
                dimmed -> R.attr.textSecondaryColor
                else -> R.attr.textColor
            }))
        }
        labels.addView(sourceLabel)
        if (summary != null) labels.addView(TextView(context).apply {
            TextViewCompat.setTextAppearance(this, R.style.TextAppearance_Parem_SheetCaption)
            this.text = summary
            setTextColor(context.getColorFromAttr(R.attr.textSecondaryColor))
            setPadding(0, 4.dpToPx(), 0, 0)
        })
        row.addView(labels, LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f))
        if (checked != null) row.addView(ImageView(context).apply {
            setImageResource(R.drawable.ic_check)
            imageTintList = android.content.res.ColorStateList.valueOf(context.getColorFromAttr(R.attr.accentColor))
            visibility = if (checked) View.VISIBLE else View.INVISIBLE
            importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_NO
        }, LinearLayout.LayoutParams(24.dpToPx(), 24.dpToPx()).apply { marginStart = 8.dpToPx() })
        Motion.press(row)
        motionRows += row
        container.addView(row)
        return this
    }

    /** Captures the label bounds before the sheet is dismissed. */
    fun optionWithSource(text: String, onClick: (android.graphics.Rect?) -> Unit): BottomSheetMenu =
        option(text, onSourceBounds = onClick) {}

    fun gap(): BottomSheetMenu = customView(View(context).apply {
        layoutParams = LinearLayout.LayoutParams(1, context.resources.getDimensionPixelSize(R.dimen.section_gap))
        importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_NO
    })

    fun sectionLabel(text: String): BottomSheetMenu {
        gap()
        return customView(TextView(context).apply {
            TextViewCompat.setTextAppearance(this, R.style.TextAppearance_Parem_SheetCaption)
            this.text = text
            setTextColor(context.getColorFromAttr(R.attr.textSecondaryColor))
            setPadding(horizontalPadding, 0, horizontalPadding, 8.dpToPx())
            ViewCompat.setAccessibilityHeading(this, true)
        })
    }

    fun customView(view: View): BottomSheetMenu {
        container.addView(view)
        return this
    }

    /** Multi-choice pickers keep both actions visible above the keyboard. */
    fun pickerActions(onContinue: () -> Unit): BottomSheetMenu {
        val actions = LinearLayout(context).apply {
            orientation = LinearLayout.HORIZONTAL
            setPadding(horizontalPadding, 0, horizontalPadding, 0)
        }
        fun action(label: String, primary: Boolean, click: () -> Unit) = TextView(context).apply {
            text = label
            contentDescription = label
            TextViewCompat.setTextAppearance(this, R.style.TextAppearance_Parem_SheetBody)
            setTextColor(context.getColorFromAttr(if (primary) R.attr.accentColor else R.attr.textColor))
            gravity = Gravity.CENTER
            minimumHeight = resources.getDimensionPixelSize(R.dimen.touch_target_min)
            setBackgroundResource(if (context.isEinkDisplay()) R.drawable.bg_eink_control else context.selectableBackgroundRes())
            isFocusable = true
            ViewCompat.setScreenReaderFocusable(this, true)
            ViewCompat.setAccessibilityDelegate(this, object : AccessibilityDelegateCompat() {
                override fun onInitializeAccessibilityNodeInfo(host: View, info: AccessibilityNodeInfoCompat) {
                    super.onInitializeAccessibilityNodeInfo(host, info)
                    info.className = android.widget.Button::class.java.name
                }
            })
            setOnClickListener { click() }
            Motion.press(this)
            motionRows += this
        }
        actions.addView(action(context.getString(android.R.string.cancel), false) { dialog.dismiss() },
            LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f))
        actions.addView(action(context.getString(R.string.quiet_continue), true) { dialog.dismiss(); onContinue() },
            LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f))
        container.addView(actions)
        return this
    }

    fun onDismiss(action: () -> Unit): BottomSheetMenu {
        dialog.setOnDismissListener { action() }
        return this
    }

    fun show(resizeForKeyboard: Boolean = false, scrollContent: Boolean = true, fitPicker: Boolean = false): BottomSheetDialog {
        if (fitPicker) container.makePickerScroller()
        // Nested-scroll wrapper + expanded state: on landscape heights the
        // taller sheets (screen-time graph + top apps) exceed the screen, and
        // the default landscape peek opens sheets half-hidden. Short menus are
        // unaffected — they still open at content height.
        val content = if (scrollContent || fitPicker) androidx.core.widget.NestedScrollView(context).apply {
            // Fill the sheet normally; if fixed picker rows exceed its height, the
            // bounded list and controls can scroll together instead of clipping.
            isFillViewport = fitPicker
            addView(container)
        } else container
        // Edge-to-edge dialog window: keep the last row above the navigation bar
        val basePaddingBottom = container.paddingBottom
        ViewCompat.setOnApplyWindowInsetsListener(container) { v, insets ->
            val bottom = insets.getInsets(WindowInsetsCompat.Type.navigationBars()).bottom
            v.setPadding(v.paddingLeft, v.paddingTop, v.paddingRight, basePaddingBottom + bottom)
            insets
        }
        dialog.setContentView(content)
        dialog.window?.let { CustomFont.follow(it.decorView) }
        dialog.transparentSheetFrame()
        dialog.disableAnimationsOnEink()
        Motion.configureWindow(dialog, R.style.ParemSheetWindowAnimation)
        dialog.behavior.state = com.google.android.material.bottomsheet.BottomSheetBehavior.STATE_EXPANDED
        dialog.behavior.skipCollapsed = true
        dialog.window?.setDimAmount(0.5f)
        dialog.behavior.maxWidth = context.resources.getDimensionPixelSize(R.dimen.sheet_max_width)
        if (resizeForKeyboard) dialog.window?.setSoftInputMode(
            android.view.WindowManager.LayoutParams.SOFT_INPUT_ADJUST_RESIZE,
        )
        if (fitPicker) {
            // The picker owns one list with fixed title/search and action rows.
            dialog.window?.setSoftInputMode(
                android.view.WindowManager.LayoutParams.SOFT_INPUT_ADJUST_RESIZE or
                    android.view.WindowManager.LayoutParams.SOFT_INPUT_STATE_ALWAYS_HIDDEN,
            )
        }
        val pickerMode = if (fitPicker) {
            val accessibility = context.getSystemService(Context.ACCESSIBILITY_SERVICE) as android.view.accessibility.AccessibilityManager
            com.parem.launcher.helper.PickerKeyboardPolicy.decide(
                touchExploration = accessibility.isTouchExplorationEnabled,
                autoShow = com.parem.launcher.data.Prefs(context).autoShowKeyboard,
                hardwareKeyboard = context.resources.configuration.let { config ->
                    config.keyboard != android.content.res.Configuration.KEYBOARD_NOKEYS &&
                        config.hardKeyboardHidden != android.content.res.Configuration.HARDKEYBOARDHIDDEN_YES
                },
            ).also { mode ->
                if (mode == com.parem.launcher.helper.PickerKeyboardPolicy.Mode.LEAVE_FOCUS) {
                    container.isFocusableInTouchMode = true
                    container.importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_NO
                    container.requestFocus()
                }
            }
        } else null
        dialog.show()
        if (fitPicker) {
            dialog.findViewById<View>(com.google.android.material.R.id.design_bottom_sheet)?.let { sheet ->
                sheet.layoutParams = sheet.layoutParams.apply { height = ViewGroup.LayoutParams.MATCH_PARENT }
            }
            val search = container.findViewWithTag<android.widget.EditText>("parem_picker_search")
            if (search != null && pickerMode != com.parem.launcher.helper.PickerKeyboardPolicy.Mode.LEAVE_FOCUS) {
                search.requestFocus()
                if (pickerMode == com.parem.launcher.helper.PickerKeyboardPolicy.Mode.FOCUS_AND_SHOW) {
                    search.postDelayed({
                        if (dialog.isShowing && search.isAttachedToWindow && search.hasFocus()) {
                            val imm = context.getSystemService(Context.INPUT_METHOD_SERVICE) as android.view.inputmethod.InputMethodManager
                            imm.showSoftInput(search, android.view.inputmethod.InputMethodManager.SHOW_IMPLICIT)
                        }
                    }, 100)
                }
            }
        }
        Motion.watchWindow(dialog, R.style.ParemSheetWindowAnimation)
        Motion.stagger(motionRows)
        return dialog
    }
}
