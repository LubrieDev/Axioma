// SPDX-License-Identifier: GPL-3.0-only
package org.axioma.calculator

import android.animation.ValueAnimator
import android.annotation.SuppressLint
import android.content.Context
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.drawable.ClipDrawable
import android.graphics.drawable.LayerDrawable
import android.os.Build
import android.util.TypedValue
import android.view.Gravity
import android.view.View
import android.view.accessibility.AccessibilityNodeInfo
import android.widget.LinearLayout
import android.widget.SeekBar
import android.widget.TextView
import java.math.BigDecimal
import java.math.MathContext
import kotlin.math.abs
import kotlin.math.roundToInt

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

/** The value of a letter: a number to rewrite and a slider with an accent track and a white thumb. */
@SuppressLint("ViewConstructor")
class LetterSlider(
    context: Context, letter: String, value: Double, onEdit: () -> Unit, private val onSlide: (Double, Boolean) -> Unit,
) : LinearLayout(context) {
    /** The slider goes from −[reach] to [reach], a power of ten. */
    private val reach = generateSequence(10.0) { it * 10 }.first { abs(value) <= it || it >= 1e300 }
    private val number = context.label("", 15f).apply {
        gravity = Gravity.CENTER_VERTICAL
        fontFeatureSettings = "tnum"
        maxLines = 1
        setPadding(context.px(14f), 0, context.px(8f), 0)
        background = context.control(0, 8f)
        contentDescription = context.getString(R.string.letter_edit, letter)
        setOnClickListener { onEdit() }
    }
    private val bar = SeekBar(context).apply {
        max = 2 * STEPS
        progress = (value / reach * STEPS).roundToInt() + STEPS
        contentDescription = context.getString(R.string.letter_value, letter)
        progressDrawable = track()
        thumb = context.surface(context.getColor(R.color.on_accent), 10f, context.getColor(R.color.border_strong)).apply { setSize(context.px(20f), context.px(20f)) }
        thumbOffset = 0
        splitTrack = false
        background = null
        setPadding(0, 0, 0, 0)
    }

    init {
        gravity = Gravity.CENTER_VERTICAL
        write(letter, value)
        addView(number, LayoutParams(context.px(104f), context.px(44f)))
        addView(bar, LayoutParams(0, context.px(44f), 1f).apply { marginStart = context.px(4f); marginEnd = context.px(12f) })
        bar.setOnSeekBarChangeListener(object : SeekBar.OnSeekBarChangeListener {
            private var held = false

            override fun onProgressChanged(bar: SeekBar, progress: Int, fromUser: Boolean) {
                if (!fromUser) return
                write(letter, chosen(progress))
                onSlide(chosen(progress), !held)
            }

            override fun onStartTrackingTouch(bar: SeekBar) {
                held = true
            }

            override fun onStopTrackingTouch(bar: SeekBar) {
                held = false
                onSlide(chosen(bar.progress), true)
            }
        })
    }

    private fun chosen(progress: Int) = BigDecimal.valueOf(reach).multiply(BigDecimal(progress - STEPS)).divide(BigDecimal(STEPS)).toDouble()

    private fun write(letter: String, value: Double) {
        number.text = "$letter = ${plain(BigDecimal(value).round(MathContext(6)))}"
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) bar.stateDescription = number.text
    }

    // Lint takes the platform's id of the progress layer for something else.
    @SuppressLint("ResourceType")
    private fun track(): LayerDrawable {
        fun line(color: Int) = context.surface(context.getColor(color), 2f).apply { setSize(0, context.px(4f)) }
        return LayerDrawable(arrayOf(line(R.color.field_hover), ClipDrawable(line(R.color.accent), Gravity.START, ClipDrawable.HORIZONTAL))).apply {
            setId(0, android.R.id.background)
            setId(1, android.R.id.progress)
            for (i in 0..1) {
                setLayerHeight(i, context.px(4f))
                setLayerGravity(i, Gravity.CENTER_VERTICAL or Gravity.FILL_HORIZONTAL)
            }
        }
    }

    private companion object {
        /** On each side of zero. */
        const val STEPS = 100
    }
}
