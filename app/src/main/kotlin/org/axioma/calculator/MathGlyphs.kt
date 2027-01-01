// SPDX-License-Identifier: GPL-3.0-only
package org.axioma.calculator

import android.annotation.SuppressLint
import android.content.Context
import android.content.res.ColorStateList
import android.graphics.Bitmap
import android.graphics.Matrix
import android.view.Gravity
import android.view.View
import android.view.accessibility.AccessibilityNodeInfo
import android.widget.FrameLayout
import android.widget.ImageView
import kotlin.math.ceil

/** One MathJax instance supplies cached, device-resolution formula images to native views. */
class MathGlyphs(private val renderer: FormulaView) {
    class Glyph(val bitmap: Bitmap, val em: Float)

    private val cache = HashMap<String, Glyph>()
    private val waiting = HashMap<String, MutableList<(Glyph?) -> Unit>>()

    init {
        renderer.glyphListener = { tex, bitmap, em ->
            val glyph = Glyph(bitmap, em)
            cache[tex] = glyph
            waiting.remove(tex)?.forEach { it(glyph) }
        }
        renderer.onPlain = {
            val unanswered = waiting.values.flatten()
            waiting.clear()
            unanswered.forEach { it(null) }
        }
    }

    /** Answers with null when formulas cannot be typeset. */
    fun request(tex: String, callback: (Glyph?) -> Unit) {
        cache[tex]?.let { return callback(it) }
        if (renderer.web == null) return callback(null)
        val first = tex !in waiting
        waiting.getOrPut(tex) { ArrayList() } += callback
        if (first) renderer.requestGlyph(tex)
    }
}

/** The one word that the engine writes in a formula, in the language of the app. */
fun Context.worded(latex: String) = latex.replace("\\text{otherwise}", "\\text{${getString(R.string.otherwise)}}")

/** A formula drawn from a cached glyph, aligned to the end like calculator results unless [atStart]. */
@SuppressLint("ViewConstructor")
class MathView(
    context: Context, private val glyphs: MathGlyphs, tex: String, description: String, ink: Int, private val atStart: Boolean = false,
    private val plain: String = description,
) : FrameLayout(context) {
    private val image = ImageView(context)
    private var glyph: MathGlyphs.Glyph? = null
    private var words: View? = null
    private var latex = ""
    private var size = 20f

    /** How far a tall formula may stretch the view past its minimum height; 0 leaves the height to the parent. */
    var tallest = 0

    /** Width in which the formula should fit; one that would get too small to read goes past it. */
    var room = 0

    init {
        contentDescription = description
        image.scaleType = ImageView.ScaleType.MATRIX
        image.imageTintList = ColorStateList.valueOf(ink)
        image.importantForAccessibility = IMPORTANT_FOR_ACCESSIBILITY_NO
        addView(image, LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.MATCH_PARENT))
        setLatex(tex)
    }

    fun setLatex(source: String) {
        val tex = context.worded(source)
        latex = tex
        glyphs.request(tex) { value ->
            if (latex != tex) return@request
            if (value == null) return@request showPlain()
            words?.let(::removeView)
            words = null
            glyph = value
            image.setImageBitmap(value.bitmap)
            if (tallest > 0 || room > 0) requestLayout()
            updateMatrix()
        }
    }

    private fun showPlain() {
        if (words != null) return
        words = context.label(plain, size).apply {
            gravity = Gravity.CENTER_VERTICAL or if (atStart) Gravity.START else Gravity.END
            importantForAccessibility = IMPORTANT_FOR_ACCESSIBILITY_NO
        }.also { addView(it, LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.MATCH_PARENT)) }
    }

    /** Shows the plain text if the first page of formulas is slow to load. */
    fun coverWait() {
        postDelayed({ if (glyph == null) showPlain() }, 300)
    }

    fun setMathSize(sp: Float) {
        size = sp
        updateMatrix()
    }

    override fun onMeasure(widthSpec: Int, heightSpec: Int) {
        val glyph = glyph
        if (room > 0 && glyph != null) {
            val nominal = context.sp(size) / glyph.em
            val scale = nominal * (room / (glyph.bitmap.width * nominal)).coerceIn(LEAST_SCALE, 1f)
            fun exactly(length: Int) = MeasureSpec.makeMeasureSpec(ceil(length * scale).toInt(), MeasureSpec.EXACTLY)
            return super.onMeasure(exactly(glyph.bitmap.width), exactly(glyph.bitmap.height))
        }
        if (tallest == 0) return super.onMeasure(widthSpec, heightSpec)
        val wanted = glyph?.let {
            it.bitmap.height * minOf(context.sp(size) / it.em, MeasureSpec.getSize(widthSpec) / it.bitmap.width.toFloat())
        } ?: 0f
        val height = wanted.toInt().coerceIn(minimumHeight, tallest)
        super.onMeasure(widthSpec, MeasureSpec.makeMeasureSpec(height, MeasureSpec.EXACTLY))
    }

    override fun onLayout(changed: Boolean, left: Int, top: Int, right: Int, bottom: Int) {
        super.onLayout(changed, left, top, right, bottom)
        updateMatrix()
    }

    private fun updateMatrix() {
        val glyph = glyph ?: return
        if (image.width == 0 || image.height == 0) return
        val w = glyph.bitmap.width.toFloat()
        val h = glyph.bitmap.height.toFloat()
        val nominal = context.sp(size) / glyph.em
        val scale = minOf(nominal, image.width / w, image.height / h).coerceAtLeast(0f)
        image.imageMatrix = Matrix().apply {
            setScale(scale, scale)
            postTranslate(if (atStart) 0f else image.width - w * scale, (image.height - h * scale) / 2)
        }
    }

    override fun onInitializeAccessibilityNodeInfo(info: AccessibilityNodeInfo) {
        super.onInitializeAccessibilityNodeInfo(info)
        if (isClickable) info.className = android.widget.Button::class.java.name
    }

    private companion object {
        const val LEAST_SCALE = 0.75f
    }
}
