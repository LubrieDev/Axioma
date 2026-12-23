// SPDX-License-Identifier: GPL-3.0-only
package org.axioma.calculator

import android.animation.ValueAnimator
import android.annotation.SuppressLint
import android.content.Context
import android.graphics.Canvas
import android.graphics.Paint
import android.util.TypedValue
import android.view.Gravity
import android.view.View
import android.view.accessibility.AccessibilityNodeInfo
import android.widget.LinearLayout
import android.widget.TextView

/**
 * Ordo segmented control (from Tactus): field track with radius 11 and padding 3; the
 * chosen option has the raised surface and a 1 px line, the rest stays at 50 %.
 */
@SuppressLint("ViewConstructor")
class OrdoSegmented(context: Context, labels: List<String>, optionHeightDp: Float = 34f) : LinearLayout(context) {

    var onSelect: ((Int) -> Unit)? = null

    var selected = 0
        private set

    val options: List<TextView>

    init {
        orientation = HORIZONTAL
        val pad = context.px(3f)
        setPadding(pad, pad, pad, pad)
        background = context.surface(context.getColor(R.color.field_bg), 11f, context.getColor(R.color.border))
        options = labels.mapIndexed { index, label ->
            TextView(context).apply {
                text = label
                typeface = context.controlFace
                setTextSize(TypedValue.COMPLEX_UNIT_SP, 15f)
                setTextColor(context.getColor(R.color.text))
                gravity = Gravity.CENTER
                maxLines = 1
                setOnClickListener {
                    if (index != selected) {
                        select(index)
                        onSelect?.invoke(index)
                    }
                }
                accessibilityDelegate = object : AccessibilityDelegate() {
                    override fun onInitializeAccessibilityNodeInfo(host: View, info: AccessibilityNodeInfo) {
                        super.onInitializeAccessibilityNodeInfo(host, info)
                        info.className = android.widget.RadioButton::class.java.name
                        info.isCheckable = true
                        @Suppress("DEPRECATION")
                        info.isChecked = index == selected
                    }
                }
            }
        }
        options.forEachIndexed { index, view ->
            addView(view, LayoutParams(0, context.px(optionHeightDp), 1f).apply { if (index > 0) marginStart = pad })
        }
        select(0)
    }

    /** Equal options while every label fits; otherwise each takes what its label needs. */
    override fun onMeasure(widthSpec: Int, heightSpec: Int) {
        val room = MeasureSpec.getSize(widthSpec) - paddingLeft - paddingRight - paddingLeft * (options.size - 1f)
        if (MeasureSpec.getMode(widthSpec) != MeasureSpec.UNSPECIFIED && room > 0) {
            val size = context.sp(15f)
            val texts = options.map { it.paint.run { textSize = size; measureText(it.text.toString()) } }
            val margin = 2 * context.dp(6f)
            val equal = texts.max() + margin <= room / options.size
            val fit = ((room - margin * options.size) / texts.sum()).coerceAtMost(1f)
            options.forEachIndexed { i, view ->
                view.setTextSize(TypedValue.COMPLEX_UNIT_PX, if (equal) size else size * fit)
                (view.layoutParams as LayoutParams).weight = if (equal) 1f else texts[i] * fit + margin
            }
        }
        super.onMeasure(widthSpec, heightSpec)
    }

    fun select(index: Int) {
        selected = index
        options.forEachIndexed { i, view ->
            val on = i == index
            view.background = if (on) context.surface(context.getColor(R.color.popup_bg), 8f, context.getColor(R.color.border)) else null
            view.alpha = if (on) 1f else 0.5f
            view.isSelected = on
        }
    }
}

/** Ordo switch: a 40 × 22 track, solid accent when on, with a white 16 thumb. The row around it takes the touch. */
@SuppressLint("ViewConstructor")
class OrdoSwitch(context: Context, checked: Boolean) : View(context) {
    var isChecked = checked
        private set
    private var position = if (checked) 1f else 0f
    private var animator: ValueAnimator? = null
    private val paint = Paint(Paint.ANTI_ALIAS_FLAG)

    fun toggle() {
        isChecked = !isChecked
        animator?.cancel()
        // With animations off in the system the animator jumps to its end.
        animator = ValueAnimator.ofFloat(position, if (isChecked) 1f else 0f).apply {
            duration = 150
            addUpdateListener {
                position = it.animatedValue as Float
                invalidate()
            }
            start()
        }
    }

    override fun onMeasure(widthSpec: Int, heightSpec: Int) = setMeasuredDimension(context.px(40f), context.px(22f))

    override fun onDraw(canvas: Canvas) {
        val radius = height / 2f
        val hairline = context.dp(1f)
        paint.style = Paint.Style.FILL
        paint.color = context.getColor(if (isChecked) R.color.accent else R.color.field_hover)
        canvas.drawRoundRect(0f, 0f, width.toFloat(), height.toFloat(), radius, radius, paint)
        if (!isChecked) {
            paint.style = Paint.Style.STROKE
            paint.strokeWidth = hairline
            paint.color = context.getColor(R.color.border_strong)
            canvas.drawRoundRect(hairline / 2, hairline / 2, width - hairline / 2, height - hairline / 2, radius, radius, paint)
        }
        val thumb = context.dp(8f)
        val margin = context.dp(3f)
        paint.style = Paint.Style.FILL
        paint.setShadowLayer(context.dp(2f), 0f, hairline, 0x40000000)
        paint.color = context.getColor(R.color.on_accent)
        canvas.drawCircle(margin + thumb + position * (width - 2 * (margin + thumb)), radius, thumb, paint)
        paint.clearShadowLayer()
    }
}
