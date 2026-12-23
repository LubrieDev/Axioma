// SPDX-License-Identifier: GPL-3.0-only
package org.axioma.calculator

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.Canvas
import android.graphics.DashPathEffect
import android.graphics.Paint
import android.graphics.Path
import android.view.GestureDetector
import android.view.MotionEvent
import android.view.ScaleGestureDetector
import android.view.View
import java.math.BigDecimal
import java.math.MathContext
import kotlin.math.abs
import kotlin.math.ceil
import kotlin.math.floor
import kotlin.math.hypot
import kotlin.math.log10
import kotlin.math.max
import kotlin.math.pow
import org.axioma.engine.Curve
import org.axioma.engine.Mark
import org.axioma.engine.MarkKind
import org.axioma.engine.Trace
import org.axioma.engine.Viewport

/** Draws a curve the engine traces for the visible window. Drag to move, pinch to zoom, touch to read. */
@SuppressLint("ViewConstructor")
class GraphView(context: Context, private val curve: Curve, private val angular: Boolean) : View(context) {
    /** The values under the finger as text, or null when nothing is read. */
    var onRead: ((String?) -> Unit)? = null

    private var centerX = 0.0
    private var centerY = 0.0

    /** Units per pixel. */
    private var scaleX = 0.0
    private var scaleY = 0.0
    private var restored: DoubleArray? = null
    private var trace: Trace? = null
    private var readX = Double.NaN
    private var readMark: Mark? = null
    private var released = false

    private val path = Path()
    private val paint = Paint(Paint.ANTI_ALIAS_FLAG)
    private val text = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        typeface = context.textFace
        textSize = context.sp(12f)
        strokeJoin = Paint.Join.ROUND
        fontFeatureSettings = "tnum"
    }

    private val gestures = GestureDetector(context, object : GestureDetector.SimpleOnGestureListener() {
        override fun onDown(event: MotionEvent) = true

        override fun onScroll(first: MotionEvent?, event: MotionEvent, dx: Float, dy: Float): Boolean {
            centerX += dx * scaleX
            centerY -= dy * scaleY
            changed()
            return true
        }

        override fun onSingleTapUp(event: MotionEvent): Boolean {
            performClick()
            read(event.x, event.y)
            return true
        }

        override fun onDoubleTap(event: MotionEvent): Boolean {
            zoom(0.5, event.x, event.y)
            return true
        }
    })

    private val pinch = ScaleGestureDetector(context, object : ScaleGestureDetector.SimpleOnScaleGestureListener() {
        override fun onScale(detector: ScaleGestureDetector): Boolean {
            zoom(1.0 / detector.scaleFactor, detector.focusX, detector.focusY)
            return true
        }
    })

    fun save() = doubleArrayOf(centerX, centerY, scaleX * width, scaleY * height)

    fun restore(view: DoubleArray) {
        restored = view
    }

    fun release() {
        released = true
        curve.close()
    }

    fun reset() {
        if (width == 0 || height == 0) return
        clearReading()
        centerX = 0.0
        centerY = 0.0
        val across = if (angular) 720.0 else 12.0
        scaleX = across / width
        scaleY = scaleX
        val values = (0..SAMPLES).map { curve.at((it.toDouble() / SAMPLES - 0.5) * across) }.filter { it.isFinite() }.sorted()
        val reach = scaleY * height / 2
        // Equal scales unless they leave most of the curve out of sight or flat.
        if (values.isNotEmpty() && (angular || values.count { abs(it) <= reach } < values.size / 5)) {
            val low = values[values.size / 10]
            val high = values[values.size - 1 - values.size / 10]
            centerY = (low + high) / 2
            val span = (high - low) * 1.6
            scaleY = (if (span > 1e-9 * max(1.0, abs(centerY))) span else max(1.0, abs(centerY))) / height
        }
        changed()
    }

    fun zoom(factor: Double) = zoom(factor, width / 2f, height / 2f)

    private fun zoom(factor: Double, focusX: Float, focusY: Float) {
        val x = xAt(focusX)
        val y = yAt(focusY)
        val (nextX, nextY) = scaleX * factor to scaleY * factor
        // Beyond this, doubles no longer tell neighbouring pixels apart.
        val finest = 1e-12 * max(1.0, max(abs(centerX), abs(centerY)))
        if (nextX < finest || nextY < finest || nextX > 1e9 || nextY > 1e12) return
        scaleX = nextX
        scaleY = nextY
        centerX = x - (focusX - width / 2f) * scaleX
        centerY = y + (focusY - height / 2f) * scaleY
        changed()
    }

    private fun changed() {
        trace = null
        invalidate()
    }

    private fun xAt(column: Float) = centerX + (column - width / 2f) * scaleX
    private fun yAt(row: Float) = centerY - (row - height / 2f) * scaleY
    private fun column(x: Double) = (width / 2f + (x - centerX) / scaleX).toFloat()
    private fun row(y: Double) = (height / 2f - (y - centerY) / scaleY).coerceIn(-1e5, 1e5).toFloat()

    private fun read(column: Float, row: Float) {
        val near = trace?.marks?.minByOrNull { hypot(column(it.x) - column, row(it.y) - row) }
            ?.takeIf { hypot(column(it.x) - column, row(it.y) - row) < context.dp(24f) }
        readMark = near
        readX = near?.x ?: xAt(column)
        report()
        invalidate()
    }

    private fun clearReading() {
        readX = Double.NaN
        readMark = null
        report()
    }

    private fun report() {
        if (readX.isNaN()) {
            onRead?.invoke(null)
            return
        }
        val y = readMark?.y ?: curve.at(readX)
        val kind = readMark?.let {
            context.getString(
                when (it.kind) {
                    MarkKind.ZERO -> R.string.mark_zero
                    MarkKind.MINIMUM -> R.string.mark_minimum
                    MarkKind.MAXIMUM -> R.string.mark_maximum
                    MarkKind.INTERCEPT -> R.string.mark_intercept
                },
            ) + ":  "
        }.orEmpty()
        val value = if (y.isFinite()) "y = ${number(y, scaleY)}" else context.getString(R.string.graph_undefined)
        val message = "${kind}x = ${number(readX, scaleX)}   $value"
        onRead?.invoke(message)
        announce(message)
    }

    private fun announce(message: String) {
        if (android.os.Build.VERSION.SDK_INT >= android.os.Build.VERSION_CODES.R) stateDescription = message
    }

    /** As many digits as a pixel can tell apart. */
    private fun number(value: Double, resolution: Double): String {
        if (abs(value) < resolution * 1e-3) return "0"
        val digits = (floor(log10(abs(value))) - floor(log10(resolution)) + 2).toInt().coerceIn(3, 10)
        return plain(BigDecimal(value).round(MathContext(digits)))
    }

    private fun plain(value: BigDecimal): String {
        val stripped = value.stripTrailingZeros()
        val order = stripped.precision() - stripped.scale() - 1
        val text = if (order in -5..8) stripped.toPlainString() else stripped.toString().replace("E+", "E")
        return text.replace('-', '−')
    }

    @SuppressLint("ClickableViewAccessibility")
    override fun onTouchEvent(event: MotionEvent): Boolean {
        pinch.onTouchEvent(event)
        if (!pinch.isInProgress) gestures.onTouchEvent(event)
        return true
    }

    override fun onSizeChanged(width: Int, height: Int, oldWidth: Int, oldHeight: Int) {
        if (width == 0 || height == 0) return
        val saved = restored
        restored = null
        when {
            saved != null -> {
                centerX = saved[0]
                centerY = saved[1]
                scaleX = saved[2] / width
                scaleY = saved[3] / height
                changed()
            }
            scaleX == 0.0 -> reset()
            else -> changed()
        }
    }

    override fun onDraw(canvas: Canvas) {
        if (released || scaleX == 0.0) return
        val view = trace ?: curve.trace(
            Viewport(xAt(0f), xAt(width.toFloat()), yAt(height.toFloat()), yAt(0f), width.toDouble(), height.toDouble()),
        ).also { trace = it }
        drawGrid(canvas)
        val hairline = context.dp(1f)

        paint.style = Paint.Style.STROKE
        paint.strokeWidth = hairline
        paint.color = context.getColor(R.color.text_faint)
        paint.pathEffect = DashPathEffect(floatArrayOf(context.dp(4f), context.dp(4f)), 0f)
        for (x in view.asymptotes) canvas.drawLine(column(x), 0f, column(x), height.toFloat(), paint)
        paint.pathEffect = null

        paint.color = context.getColor(R.color.accent)
        paint.strokeWidth = context.dp(2f)
        paint.strokeJoin = Paint.Join.ROUND
        paint.strokeCap = Paint.Cap.ROUND
        path.rewind()
        for (branch in view.branches) {
            for (i in 0 until branch.size - 3 step 2) {
                addSegment(column(branch[i]), row(branch[i + 1]), column(branch[i + 2]), row(branch[i + 3]), i == 0)
            }
        }
        canvas.drawPath(path, paint)
        drawLabels(canvas)
        for (mark in view.marks) drawPoint(canvas, column(mark.x), row(mark.y), mark == readMark)
        drawReading(canvas)
    }

    /** Android 8 draws nothing of a path taller than a texture, so the curve ends just outside the view. */
    private fun addSegment(x0: Float, y0: Float, x1: Float, y1: Float, first: Boolean) {
        val top = -context.dp(8f)
        val bottom = height - top
        if (maxOf(y0, y1) < top || minOf(y0, y1) > bottom) return
        fun across(y: Float) = x0 + (x1 - x0) * ((y - y0) / (y1 - y0))
        val from = y0.coerceIn(top, bottom)
        val to = y1.coerceIn(top, bottom)
        if (first || from != y0) path.moveTo(if (from == y0) x0 else across(from), from)
        path.lineTo(if (to == y1) x1 else across(to), to)
    }

    private fun drawPoint(canvas: Canvas, x: Float, y: Float, filled: Boolean) {
        paint.style = Paint.Style.FILL
        paint.color = context.getColor(if (filled) R.color.accent else R.color.card_bg)
        canvas.drawCircle(x, y, context.dp(4f), paint)
        paint.style = Paint.Style.STROKE
        paint.strokeWidth = context.dp(1.5f)
        paint.color = context.getColor(R.color.accent)
        canvas.drawCircle(x, y, context.dp(4f), paint)
    }

    private fun drawReading(canvas: Canvas) {
        if (readX.isNaN()) return
        val x = column(readX)
        val y = readMark?.y ?: curve.at(readX)
        paint.style = Paint.Style.STROKE
        paint.strokeWidth = context.dp(1f)
        paint.color = context.getColor(R.color.text_dim)
        canvas.drawLine(x, 0f, x, height.toFloat(), paint)
        if (!y.isFinite()) return
        canvas.drawLine(0f, row(y), width.toFloat(), row(y), paint)
        drawPoint(canvas, x, row(y), true)
    }

    private fun step(scale: Double, spacing: Float): Double {
        val rough = scale * spacing
        val power = 10.0.pow(floor(log10(rough)))
        return power * when {
            rough / power <= 1 -> 1.0
            rough / power <= 2 -> 2.0
            rough / power <= 5 -> 5.0
            else -> 10.0
        }
    }

    private fun drawGrid(canvas: Canvas) {
        val axisX = column(0.0)
        val axisY = row(0.0)
        paint.style = Paint.Style.STROKE
        paint.strokeWidth = context.dp(1f)
        val (stepX, stepY) = steps()
        paint.color = context.getColor(R.color.border)
        lines(xAt(0f), xAt(width.toFloat()), stepX) { x -> canvas.drawLine(column(x), 0f, column(x), height.toFloat(), paint) }
        lines(yAt(height.toFloat()), yAt(0f), stepY) { y -> canvas.drawLine(0f, row(y), width.toFloat(), row(y), paint) }
        paint.color = context.getColor(R.color.text_faint)
        canvas.drawLine(axisX, 0f, axisX, height.toFloat(), paint)
        canvas.drawLine(0f, axisY, width.toFloat(), axisY, paint)
    }

    private fun steps() = Pair(
        if (angular) angularStep(scaleX * context.dp(64f)) else step(scaleX, context.dp(64f)),
        step(scaleY, context.dp(48f)),
    )

    private fun drawLabels(canvas: Canvas) {
        val gap = context.dp(4f)
        val axisX = column(0.0)
        // Labels follow their axis and stop at the edge when it leaves the screen.
        val labelRow = (row(0.0) + gap + text.textSize).coerceIn(gap + text.textSize, height - gap)
        val (stepX, stepY) = steps()
        lines(xAt(0f), xAt(width.toFloat()), stepX) { x ->
            val label = tick(x, stepX)
            val left = column(x) - text.measureText(label) / 2
            if (x != 0.0 && left > gap && left + text.measureText(label) < width - gap) drawLabel(canvas, label, left, labelRow)
        }
        lines(yAt(height.toFloat()), yAt(0f), stepY) { y ->
            val label = tick(y, stepY)
            val size = text.measureText(label)
            val left = (axisX - gap - size).coerceIn(gap, (width - gap - size).coerceAtLeast(gap))
            val base = row(y) + text.textSize * 0.36f
            if (y != 0.0 && base > text.textSize + gap && base < height - gap) drawLabel(canvas, label, left, base)
        }
    }

    /** An outline in the colour of the paper keeps the number readable over the curve. */
    private fun drawLabel(canvas: Canvas, label: String, left: Float, base: Float) {
        text.style = Paint.Style.STROKE
        text.strokeWidth = context.dp(4f)
        text.color = context.getColor(R.color.card_bg)
        canvas.drawText(label, left, base, text)
        text.style = Paint.Style.FILL
        text.color = context.getColor(R.color.text_dim)
        canvas.drawText(label, left, base, text)
    }

    private fun angularStep(rough: Double) = listOf(15.0, 30.0, 45.0, 90.0, 180.0, 360.0).firstOrNull { it >= rough && rough > 5 }
        ?: step(rough, 1f)

    private fun tick(value: Double, step: Double) =
        plain(BigDecimal(value).setScale(max(0, -floor(log10(step)).toInt()), java.math.RoundingMode.HALF_EVEN))

    private inline fun lines(from: Double, to: Double, step: Double, draw: (Double) -> Unit) {
        val first = ceil(from / step)
        val count = floor(to / step) - first
        if (!(count in 0.0..200.0)) return
        for (i in 0..count.toInt()) draw((first + i) * step)
    }

    private companion object {
        const val SAMPLES = 240
    }
}
