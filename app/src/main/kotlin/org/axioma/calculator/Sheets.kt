// SPDX-License-Identifier: GPL-3.0-only
package org.axioma.calculator

import android.app.Activity
import android.app.Dialog
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.view.WindowManager
import android.widget.LinearLayout
import android.widget.PopupWindow

/** An Ordo menu: a popover with radius 12, its line and the only shadow on screen. */
class OrdoMenu(private val activity: Activity) {
    class Item(val icon: Int, val text: Int, val enabled: Boolean = true, val note: Int? = null, val action: () -> Unit)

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
                item.note?.let {
                    addView(
                        activity.label(activity.getString(it), 13f, R.color.text_dim),
                        LinearLayout.LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply { marginStart = activity.px(16f) },
                    )
                }
                contentDescription = listOfNotNull(item.text, item.note).joinToString(", ", transform = activity::getString)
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

internal fun Dialog.floating(gravity: Int, width: Int) {
    window?.apply {
        setBackgroundDrawable(transparent())
        setGravity(gravity)
        setLayout(width, ViewGroup.LayoutParams.WRAP_CONTENT)
        addFlags(WindowManager.LayoutParams.FLAG_DIM_BEHIND)
        setDimAmount(0.35f)
    }
}
