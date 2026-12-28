// SPDX-License-Identifier: GPL-3.0-only
package org.axioma.calculator

import android.app.Activity
import android.app.Dialog
import android.os.Build
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.view.Window
import android.view.WindowManager
import android.widget.FrameLayout
import android.widget.ImageButton
import android.widget.LinearLayout
import android.widget.PopupWindow
import android.widget.ScrollView
import android.widget.TextView

/** An Ordo menu: a popover with radius 12, its line and the only shadow on screen. */
class OrdoMenu(private val activity: Activity) {
    class Item(val icon: Int, val text: Int, val enabled: Boolean = true, val action: () -> Unit)

    fun show(anchor: View, items: List<Item>) {
        val list = LinearLayout(activity).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(activity.px(4f), activity.px(4f), activity.px(4f), activity.px(4f))
            background = activity.surface(activity.getColor(R.color.popup_bg), 12f, activity.getColor(R.color.border_strong))
        }
        val popup = PopupWindow(list, ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT, true)
        for (item in items) {
            val row = LinearLayout(activity).apply {
                gravity = Gravity.CENTER_VERTICAL
                addView(activity.glyph(item.icon), LinearLayout.LayoutParams(activity.px(24f), activity.px(20f)).apply { marginEnd = activity.px(12f) })
                addView(activity.label(activity.getString(item.text), 15f), LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f))
                contentDescription = activity.getString(item.text)
                minimumWidth = activity.px(208f)
                setPadding(activity.px(12f), 0, activity.px(16f), 0)
                background = activity.control(0, 8f)
                isEnabled = item.enabled
                alpha = if (item.enabled) 1f else 0.4f
                setOnClickListener {
                    popup.dismiss()
                    item.action()
                }
            }
            list.addView(row, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, activity.px(40f)))
        }
        popup.elevation = activity.dp(8f)
        popup.setBackgroundDrawable(transparent())
        // End-aligned with the display card rather than the icon, so the menu keeps
        // the page margin instead of meeting the screen edge.
        val location = IntArray(2)
        anchor.getLocationInWindow(location)
        popup.showAtLocation(anchor, Gravity.TOP or Gravity.END, activity.px(16f), location[1] + anchor.height - activity.px(4f))
    }
}

/** A centred Ordo modal: its title between a button at the start and close, over a page that scrolls. */
abstract class OrdoModal(private val activity: Activity, startIcon: Int, startName: Int) : Dialog(activity) {
    /** Hidden until there is something for it to do. */
    protected val start: ImageButton = activity.iconButton(startIcon, startName).apply { visibility = View.GONE }
    protected val title: TextView = activity.label("", 17f).apply {
        typeface = activity.controlFace
        gravity = Gravity.CENTER
        heading()
    }
    private val scroll = ScrollView(activity).apply { isVerticalFadingEdgeEnabled = true }
    protected val contentWidth = minOf(activity.px(420f), activity.resources.displayMetrics.widthPixels - activity.px(32f))

    init {
        requestWindowFeature(Window.FEATURE_NO_TITLE)
        val edge = activity.px(8f)
        val button = activity.px(40f)
        val header = FrameLayout(activity).apply {
            setPadding(edge, edge, edge, 0)
            addView(title, FrameLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, button))
            addView(start, FrameLayout.LayoutParams(button, button, Gravity.START))
            addView(
                activity.iconButton(R.drawable.ic_close, R.string.close).apply { setOnClickListener { dismiss() } },
                FrameLayout.LayoutParams(button, button, Gravity.END),
            )
        }
        setContentView(
            LinearLayout(activity).apply {
                orientation = LinearLayout.VERTICAL
                background = activity.surface(activity.getColor(R.color.window_bg), 14f, activity.getColor(R.color.border_strong))
                clipToOutline = true
                addView(header)
                addView(scroll)
            },
        )
    }

    override fun show() {
        super.show()
        floating(Gravity.CENTER, contentWidth)
    }

    protected fun show(content: View) {
        scroll.removeAllViews()
        scroll.addView(content)
        scroll.scrollTo(0, 0)
    }
}

internal fun View.heading() {
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) isAccessibilityHeading = true
}

internal fun Dialog.floating(gravity: Int, width: Int) {
    window?.apply {
        setBackgroundDrawable(transparent())
        setGravity(gravity)
        setLayout(width, ViewGroup.LayoutParams.WRAP_CONTENT)
        addFlags(WindowManager.LayoutParams.FLAG_DIM_BEHIND)
        setDimAmount(0.35f)
    }
}
