// SPDX-License-Identifier: GPL-3.0-only
package org.axioma.calculator

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.DashPathEffect
import android.graphics.Paint
import android.graphics.Path
import android.graphics.RectF
import android.view.GestureDetector
import android.view.MotionEvent
import android.view.ScaleGestureDetector
import android.view.View
import java.math.BigDecimal
import java.math.MathContext
import java.nio.ByteBuffer
import kotlin.math.abs
import kotlin.math.ceil
import kotlin.math.floor
import kotlin.math.hypot
import kotlin.math.log10
import kotlin.math.max
import kotlin.math.min
import kotlin.math.pow
import org.axioma.engine.Curve
import org.axioma.engine.MarkKind
import org.axioma.engine.Point
import org.axioma.engine.Region
import org.axioma.engine.Trace
import org.axioma.engine.Viewport

/** A curve on the graph with its colour, which no other has. */
class Plot(val curve: Curve, val color: Int) {
    /** Kept here because what is on screen may outlive the curve. */
    val isFunction = curve.isFunction()
}

/**
 * Draws the curves the engine traces for the visible window. Drag to move, pinch to
 * zoom, touch to read. Tracing happens elsewhere: until it answers, the last trace is
 * drawn where the new window puts it.
 */
@SuppressLint("ViewConstructor")
class GraphView(context: Context, private val angular: Boolean) : View(context) {
    /** The values under the finger as text, or null when nothing is read. */
    var onRead: ((String?) -> Unit)? = null

    var plots: List<Plot> = emptyList()
        set(value) {
            field = value
            clearReading()
            // The last trace of each colour stays, so that nothing blinks while the next arrives.
            scene = scene?.let { old -> Scene(old.pieces.filter { piece -> value.any { it.color == piece.plot.color } }, emptyList()) }
            changed()
        }

    /** While a value slides, curves are drawn without their crossings, which take longer. */
    var sliding = false
        set(value) {
            field = value
            if (!value) changed()
        }

    private class Piece(val plot: Plot, val trace: Trace, val window: Viewport, val region: Bitmap?)
    private class Scene(val pieces: List<Piece>, val crossings: List<Point>)
    private class Spot(val x: Double, val y: Double, val label: Int?, val color: Int)

    private var scene: Scene? = null
    private var tracing = false
    private var stale = false
    private var touching = false
    private var reading: Spot? = null

    private var centerX = 0.0
    private var centerY = 0.0

    /** Units per pixel. */
    private var scaleX = 0.0
    private var scaleY = 0.0
    private var restored: DoubleArray? = null
    private var released = false

    private val path = Path()
    private val dashes = DashPathEffect(floatArrayOf(context.dp(4f), context.dp(4f)), 0f)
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

    /** The centre and the units per pixel, so that a turned screen keeps circles round. */
    fun save() = doubleArrayOf(centerX, centerY, scaleX, scaleY)

    fun restore(view: DoubleArray) {
        restored = view
    }

    fun release() {
        released = true
    }

    fun reset() {
        if (width == 0 || height == 0) return
        clearReading()
        centerX = 0.0
        centerY = 0.0
        val curves = plots.map { it.curve }
        val functions = curves.filter { it.isFunction() }
        val meeting = if (angular) null else meeting(curves)
        val across = meeting?.first ?: when {
            angular -> 720.0
            curves.isEmpty() || functions.isNotEmpty() -> WINDOWS.first()
            else -> WINDOWS.firstOrNull { side -> curves.any { shows(it, side) } } ?: WINDOWS.first()
        }
        scaleX = across / width
        scaleY = scaleX
        val reach = scaleY * height / 2
        if (meeting != null) {
            if (meeting.second > reach * 0.9) scaleY = meeting.second * 2.6 / height
        } else {
            fitHeight(functions, across, reach)
        }
        changed()
    }

    /** Equal scales unless they leave most of the curves out of sight or flat. */
    private fun fitHeight(functions: List<Curve>, across: Double, reach: Double) {
        val values = functions.flatMap { curve -> (0..SAMPLES).map { curve.at((it.toDouble() / SAMPLES - 0.5) * across) } }
            .filter { it.isFinite() }.sorted()
        if (values.isEmpty() || !angular && values.count { abs(it) <= reach } >= values.size / 5) return
        val low = values[values.size / 10]
        val high = values[values.size - 1 - values.size / 10]
        centerY = (low + high) / 2
        val span = (high - low) * 1.6
        scaleY = (if (span > 1e-9 * max(1.0, abs(centerY))) span else max(1.0, abs(centerY))) / height
    }

    /** The narrowest window where two curves meet and how high they do it: that is what a system is drawn for. */
    private fun meeting(curves: List<Curve>): Pair<Double, Double>? {
        for (across in WINDOWS) {
            for (i in curves.indices) {
                for (j in i + 1 until curves.size) {
                    val tall = if (curves[i].isFunction() || curves[j].isFunction()) TALL else across * height / width
                    val points = curves[i].crossings(curves[j], probe(across, tall))
                    if (points.isNotEmpty()) return across to points.maxOf { abs(it.y) }
                }
            }
        }
        return null
    }

    private fun shows(curve: Curve, across: Double): Boolean {
        val trace = curve.trace(probe(across, across * height / width))
        return trace.branches.isNotEmpty() || trace.dashed.isNotEmpty()
    }

    private fun probe(across: Double, tall: Double) =
        Viewport(-across / 2, across / 2, -tall / 2, tall / 2, 160.0, (160.0 * height / width).coerceIn(80.0, 400.0))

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
        invalidate()
        if (tracing) stale = true else trace()
    }

    private fun trace() {
        if (released || scaleX == 0.0) return
        val window = visible()
        val drawn = plots
        // Crossings cost the most and stay where they are, so a moving finger keeps the last ones.
        val known = if (sliding) emptyList() else if (touching) scene?.crossings else null
        tracing = true
        stale = known != null
        EngineJob.run({
            val pieces = drawn.map { plot -> plot.curve.trace(window).let { Piece(plot, it, window, it.region?.let(::bitmap)) } }
            Scene(pieces, known ?: drawn.indices.flatMap { i -> (i + 1 until drawn.size).flatMap { j -> drawn[i].curve.crossings(drawn[j].curve, window) } })
        }) { result ->
            tracing = false
            if (released) return@run
            // A curve closed halfway fails; what replaced it is already waiting.
            result.getOrNull()?.takeIf { drawn === plots || sliding }?.let { scene = it }
            invalidate()
            if (stale && !((touching || sliding) && window == visible() && drawn === plots)) trace()
        }
    }

    private fun visible() =
        Viewport(xAt(0f), xAt(width.toFloat()), yAt(height.toFloat()), yAt(0f), width.toDouble(), height.toDouble())

    private fun bitmap(region: Region): Bitmap {
        val (columns, rows) = region.columns.toInt() to region.rows.toInt()
        val bitmap = Bitmap.createBitmap(columns, rows, Bitmap.Config.ALPHA_8)
        val stride = bitmap.rowBytes
        val bytes = if (stride == columns) region.cells else ByteArray(stride * rows).also {
            for (row in 0 until rows) region.cells.copyInto(it, row * stride, row * columns, (row + 1) * columns)
        }
        bitmap.copyPixelsFromBuffer(ByteBuffer.wrap(bytes))
        return bitmap
    }

    private fun xAt(column: Float) = centerX + (column - width / 2f) * scaleX
    private fun yAt(row: Float) = centerY - (row - height / 2f) * scaleY
    private fun column(x: Double) = (width / 2f + (x - centerX) / scaleX).toFloat()
    private fun row(y: Double) = (height / 2f - (y - centerY) / scaleY).coerceIn(-1e5, 1e5).toFloat()

    private fun read(column: Float, row: Float) {
        fun distance(x: Double, y: Double) = hypot(column(x) - column, row(y) - row)
        val near = context.dp(24f)
        val pieces = scene?.pieces.orEmpty()
        val marks = scene?.crossings.orEmpty().map { Spot(it.x, it.y, R.string.mark_crossing, R.color.text) } +
            pieces.flatMap { piece -> piece.trace.marks.map { Spot(it.x, it.y, label(it.kind), piece.plot.color) } }
        val x = xAt(column)
        val functions = plots.filter { it.isFunction }.map { Spot(x, it.curve.at(x), null, it.color) }
        reading = marks.minByOrNull { distance(it.x, it.y) }?.takeIf { distance(it.x, it.y) < near }
            ?: (functions.filter { it.y.isFinite() } + pieces.filter { !it.plot.isFunction }.mapNotNull { nearest(it, column, row, near * 2) })
                .minByOrNull { distance(it.x, it.y) }
            ?: functions.firstOrNull()
        report()
        invalidate()
    }

    private fun nearest(piece: Piece, column: Float, row: Float, limit: Float): Spot? {
        var best = limit
        var spot: Spot? = null
        for (branch in piece.trace.branches + piece.trace.dashed) {
            for (i in 0 until branch.size - 1 step 2) {
                val away = hypot(column(branch[i]) - column, row(branch[i + 1]) - row)
                if (away >= best) continue
                best = away
                spot = Spot(branch[i], branch[i + 1], null, piece.plot.color)
            }
        }
        return spot
    }

    private fun label(kind: MarkKind) = when (kind) {
        MarkKind.ZERO -> R.string.mark_zero
        MarkKind.MINIMUM -> R.string.mark_minimum
        MarkKind.MAXIMUM -> R.string.mark_maximum
        MarkKind.INTERCEPT -> R.string.mark_intercept
        MarkKind.ISOLATED -> R.string.mark_isolated
        MarkKind.INCLUDED -> R.string.mark_included
        MarkKind.EXCLUDED -> R.string.mark_excluded
    }

    private fun clearReading() {
        reading = null
        report()
    }

    private fun report() {
        val spot = reading ?: run {
            onRead?.invoke(null)
            return
        }
        val kind = spot.label?.let { context.getString(it) + ":  " }.orEmpty()
        val value = if (spot.y.isFinite()) "y = ${number(spot.y, scaleY)}" else context.getString(R.string.graph_undefined)
        val message = "${kind}x = ${number(spot.x, scaleX)}   $value"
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

    @SuppressLint("ClickableViewAccessibility")
    override fun onTouchEvent(event: MotionEvent): Boolean {
        when (event.actionMasked) {
            MotionEvent.ACTION_DOWN -> touching = true
            MotionEvent.ACTION_UP, MotionEvent.ACTION_CANCEL -> touching = false
        }
        pinch.onTouchEvent(event)
        if (!pinch.isInProgress) gestures.onTouchEvent(event)
        if (!touching && stale && !tracing) trace()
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
                scaleX = saved[2]
                scaleY = saved[3]
                changed()
            }
            scaleX == 0.0 -> reset()
            else -> changed()
        }
    }

    override fun onDraw(canvas: Canvas) {
        if (released || scaleX == 0.0) return
        drawGrid(canvas)
        val pieces = scene?.pieces.orEmpty()
        for (piece in pieces) drawRegion(canvas, piece)
        for (piece in pieces) drawCurve(canvas, piece)
        drawLabels(canvas)
        for (piece in pieces) {
            for (mark in piece.trace.marks) drawPoint(canvas, column(mark.x), row(mark.y), piece.plot.color, mark.kind == MarkKind.INCLUDED)
        }
        for (point in scene?.crossings.orEmpty()) drawPoint(canvas, column(point.x), row(point.y), R.color.text, false)
        drawReading(canvas)
    }

    private fun drawRegion(canvas: Canvas, piece: Piece) {
        val region = piece.region ?: return
        val window = piece.window
        paint.style = Paint.Style.FILL
        paint.color = context.getColor(piece.plot.color)
        paint.alpha = 46
        canvas.drawBitmap(region, null, RectF(column(window.left), row(window.top), column(window.right), row(window.bottom)), paint)
        paint.alpha = 255
    }

    private fun drawCurve(canvas: Canvas, piece: Piece) {
        paint.style = Paint.Style.STROKE
        paint.strokeWidth = context.dp(1f)
        paint.color = context.getColor(R.color.text_faint)
        paint.pathEffect = dashes
        // Android 8 dashes paths but not lines.
        path.rewind()
        for (x in piece.trace.asymptotes) {
            path.moveTo(column(x), 0f)
            path.lineTo(column(x), height.toFloat())
        }
        canvas.drawPath(path, paint)
        paint.color = context.getColor(piece.plot.color)
        paint.strokeWidth = context.dp(2f)
        paint.strokeJoin = Paint.Join.ROUND
        paint.strokeCap = Paint.Cap.ROUND
        drawBranches(canvas, piece.trace.dashed)
        paint.pathEffect = null
        drawBranches(canvas, piece.trace.branches)
    }

    private fun drawBranches(canvas: Canvas, branches: List<List<Double>>) {
        path.rewind()
        for (branch in branches) {
            var joined = false
            for (i in 0 until branch.size - 3 step 2) joined = addSegment(branch[i], branch[i + 1], branch[i + 2], branch[i + 3], joined)
        }
        canvas.drawPath(path, paint)
    }

    /**
     * Android 8 draws nothing of a path larger than a texture, so curves end just
     * outside the view. Answers whether the next segment goes on from this one.
     */
    private fun addSegment(fromX: Double, fromY: Double, toX: Double, toY: Double, joined: Boolean): Boolean {
        val x = width / 2.0 + (fromX - centerX) / scaleX
        val y = height / 2.0 - (fromY - centerY) / scaleY
        val dx = (toX - fromX) / scaleX
        val dy = -(toY - fromY) / scaleY
        val margin = context.dp(8f).toDouble()
        var start = 0.0
        var end = 1.0
        for (side in 0..3) {
            val speed = if (side < 2) dx else dy
            val place = if (side < 2) x else y
            val size = if (side < 2) width else height
            val inward = if (side % 2 == 0) speed else -speed
            val room = if (side % 2 == 0) place + margin else size + margin - place
            if (inward == 0.0) {
                if (room < 0) return false
            } else if (inward > 0) {
                start = max(start, -room / inward)
            } else {
                end = min(end, -room / inward)
            }
        }
        if (start > end) return false
        if (!joined || start > 0) path.moveTo((x + start * dx).toFloat(), (y + start * dy).toFloat())
        path.lineTo((x + end * dx).toFloat(), (y + end * dy).toFloat())
        return end == 1.0
    }

    private fun drawPoint(canvas: Canvas, x: Float, y: Float, color: Int, filled: Boolean) {
        paint.style = Paint.Style.FILL
        paint.color = context.getColor(if (filled) color else R.color.card_bg)
        canvas.drawCircle(x, y, context.dp(4f), paint)
        paint.style = Paint.Style.STROKE
        paint.strokeWidth = context.dp(1.5f)
        paint.color = context.getColor(color)
        canvas.drawCircle(x, y, context.dp(4f), paint)
    }

    private fun drawReading(canvas: Canvas) {
        val spot = reading ?: return
        val x = column(spot.x)
        paint.style = Paint.Style.STROKE
        paint.strokeWidth = context.dp(1f)
        paint.color = context.getColor(R.color.text_dim)
        canvas.drawLine(x, 0f, x, height.toFloat(), paint)
        if (!spot.y.isFinite()) return
        canvas.drawLine(0f, row(spot.y), width.toFloat(), row(spot.y), paint)
        drawPoint(canvas, x, row(spot.y), spot.color, true)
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
        if (angular) angularStep(scaleX * context.dp(60f)) else step(scaleX, context.dp(60f)),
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

    private fun tick(value: Double, step: Double): String {
        // Only the digits that tell one line from the next: 5E305, not its 306 figures.
        val digits = floor(log10(maxOf(abs(value), step))).toInt() - floor(log10(step)).toInt() + 2
        val near = BigDecimal(value).round(MathContext(digits.coerceIn(1, 17)))
        return plain(near.setScale(max(0, -floor(log10(step)).toInt()), java.math.RoundingMode.HALF_EVEN))
    }

    private inline fun lines(from: Double, to: Double, step: Double, draw: (Double) -> Unit) {
        val first = ceil(from / step)
        val count = floor(to / step) - first
        if (!(count in 0.0..200.0)) return
        for (i in 0..count.toInt()) draw((first + i) * step)
    }

    private companion object {
        const val SAMPLES = 240

        /** Widths to try, in units, until something shows. */
        val WINDOWS = listOf(12.0, 60.0, 300.0, 1500.0)
        const val TALL = 2e6
    }
}

/** A decimal without needless zeros, with a real minus sign. */
internal fun plain(value: BigDecimal): String {
    val stripped = value.stripTrailingZeros()
    val order = stripped.precision() - stripped.scale() - 1
    val text = if (order in -5..8) stripped.toPlainString() else stripped.toString().replace("E+", "E")
    return text.replace('-', '−')
}
