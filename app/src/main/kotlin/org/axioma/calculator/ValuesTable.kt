// SPDX-License-Identifier: GPL-3.0-only
package org.axioma.calculator

import android.annotation.SuppressLint
import android.content.Context
import android.view.Gravity
import android.view.ViewGroup
import android.widget.HorizontalScrollView
import android.widget.LinearLayout
import android.widget.ScrollView
import java.math.BigDecimal
import java.math.MathContext
import kotlin.math.max

/** The values of each function at evenly spaced x around zero. */
@SuppressLint("ViewConstructor")
class ValuesTable(context: Context, private val angular: Boolean) : HorizontalScrollView(context) {
    private val steps = if (angular) ANGLES else STEPS
    private var level = steps.indexOf(if (angular) 15.0 else 1.0)
    private var plots: List<Plot> = emptyList()
    private val rows = LinearLayout(context).apply { orientation = LinearLayout.VERTICAL }
    private val body = ScrollView(context).apply { addView(rows) }
    private val head = LinearLayout(context)

    /** Tells the step whenever it changes. */
    var onStep: ((String) -> Unit)? = null

    val step: String get() = plain(BigDecimal.valueOf(steps[level]))

    init {
        isFillViewport = true
        addView(
            LinearLayout(context).apply {
                orientation = LinearLayout.VERTICAL
                addView(head, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, context.px(40f)))
                addView(context.hairline(), LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, context.px(1f)))
                addView(body, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 0, 1f))
            },
            LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.MATCH_PARENT),
        )
    }

    fun show(functions: List<Plot>) {
        plots = functions
        fill()
    }

    /** One step finer or coarser. */
    fun change(by: Int) {
        level = (level + by).coerceIn(steps.indices)
        fill()
    }

    fun reset() {
        level = steps.indexOf(if (angular) 15.0 else 1.0)
        fill()
    }

    fun save() = level

    fun restore(saved: Int) {
        level = saved.coerceIn(steps.indices)
    }

    override fun onSizeChanged(width: Int, height: Int, oldWidth: Int, oldHeight: Int) {
        super.onSizeChanged(width, height, oldWidth, oldHeight)
        if (width != oldWidth) post(::fill)
    }

    private fun fill() {
        onStep?.invoke(step)
        head.removeAllViews()
        rows.removeAllViews()
        if (width == 0 || plots.isEmpty()) return
        val column = max(context.px(104f), width / (plots.size + 1))
        fun cell(text: String, color: Int) = context.label(text, 15f, color).apply {
            gravity = Gravity.CENTER_VERTICAL or Gravity.END
            fontFeatureSettings = "tnum"
            maxLines = 1
            setPadding(context.px(8f), 0, context.px(16f), 0)
        }
        fun size() = LinearLayout.LayoutParams(column, ViewGroup.LayoutParams.MATCH_PARENT)
        head.addView(cell("x", R.color.text_dim), size())
        for (plot in plots) head.addView(cell("y", plot.color).apply { typeface = context.controlFace }, size())
        val step = BigDecimal.valueOf(steps[level])
        for (i in -SPAN..SPAN) {
            val x = step.multiply(BigDecimal(i))
            val row = LinearLayout(context)
            row.addView(cell(plain(x), R.color.text_dim), size())
            for (plot in plots) row.addView(cell(value(plot.curve.at(x.toDouble()), i), R.color.text), size())
            rows.addView(row, LinearLayout.LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, context.px(36f)))
        }
        body.post { body.scrollTo(0, max(0, (SPAN * 2 + 1) * context.px(36f) / 2 - body.height / 2)) }
    }

    private fun value(y: Double, row: Int): String = when {
        !y.isFinite() -> "—"
        // sin(180°) and the like come out as rounding, not as a value.
        kotlin.math.abs(y) < 1e-14 && row != 0 -> "0"
        else -> plain(BigDecimal(y).round(MathContext(7)))
    }

    private companion object {
        const val SPAN = 50
        val STEPS = listOf(0.001, 0.002, 0.005, 0.01, 0.02, 0.05, 0.1, 0.2, 0.5, 1.0, 2.0, 5.0, 10.0, 20.0, 50.0, 100.0)
        val ANGLES = listOf(1.0, 5.0, 10.0, 15.0, 30.0, 45.0, 60.0, 90.0, 180.0)
    }
}
