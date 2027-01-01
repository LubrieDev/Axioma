// SPDX-License-Identifier: GPL-3.0-only
package org.axioma.calculator

import android.animation.ValueAnimator
import android.annotation.SuppressLint
import android.content.Context
import android.content.res.ColorStateList
import android.text.SpannableString
import android.text.Spanned
import android.text.style.RelativeSizeSpan
import android.text.style.SubscriptSpan
import android.text.style.SuperscriptSpan
import android.util.TypedValue
import android.view.Gravity
import android.view.HapticFeedbackConstants
import android.view.View
import android.view.ViewGroup
import android.widget.ImageButton
import android.widget.ImageView
import android.widget.TextView

/**
 * One keypad with two modes in the same space: 5 rows of basic keys, which compress
 * to let 4 rows of functions in above them. The display never moves between modes.
 *
 * Depth says what a key is: digits are cards, operations rise above them, functions
 * lie flat, and equals is the main action, a high-contrast neutral.
 */
@SuppressLint("ViewConstructor")
class CalculatorKeypad(
    context: Context,
    private val sideBySide: Boolean,
    private val onKey: (String) -> Unit,
) : ViewGroup(context) {

    /** Height left for the display in each mode, when the screen is short. */
    var displayReserve = 0

    var onAngleToggle: (() -> Unit)? = null

    var scientific = false
        private set

    /** Which page of functions is up: main, alternate, algebra, rewriting, matrices, complex numbers, geometry or curves. */
    var page = 0
        private set

    private class Key(val label: String, val code: String, val description: Int? = null, val raised: IntRange? = null, val lowered: Boolean = false)

    private val basic: List<View>
    private val functions: List<View>
    private var openness = 0f
    private var animator: ValueAnimator? = null
    private var degrees = false

    private var keyWidth = 0
    private var basicHeight = 0
    private var functionHeight = 0
    private var gapX = 0
    private var gapY = 0

    init {
        basic = BASIC.mapIndexed { index, key -> basicKey(index, key) }
        functions = List(FUNCTIONS.size) { functionKey(it) }
        (basic + functions).forEach(::addView)
        updateBackgrounds()
        updateFunctions()
        updateVisibility()
    }

    private fun basicKey(index: Int, key: Key): View {
        val ink = context.getColor(
            when (key.code) {
                "=" -> R.color.primary_text
                "AC", "backspace" -> R.color.error_text
                else -> R.color.text
            },
        )
        val view = when (key.code) {
            "AC" -> icon(R.drawable.ic_trash, ink)
            "backspace" -> icon(R.drawable.ic_backspace, ink)
            else -> text(key.label, ink)
        }
        view.contentDescription = key.description?.let(context::getString) ?: key.code
        pressable(view) { onKey(key.code) }
        if (key.code == "backspace") repeatWhileHeld(view, key.code)
        return view.apply { tag = index }
    }

    private fun functionKey(index: Int): View {
        val ink = context.getColor(R.color.text)
        val view = if (index == SWAP) icon(R.drawable.ic_swap, ink) else text("", ink)
        pressable(view) {
            when (index) {
                SWAP -> showPage(page + 1)
                else -> keys()[index].let { if (it === angle) onAngleToggle?.invoke() else onKey(it.code) }
            }
        }
        return view
    }

    private fun keys() = PAGES[page]

    private fun text(label: String, ink: Int) = TextView(context).apply {
        text = label
        typeface = context.textFace
        gravity = Gravity.CENTER
        setTextColor(ink)
        includeFontPadding = false
        fontFeatureSettings = "tnum"
        maxLines = 1
    }

    private fun icon(drawable: Int, ink: Int) = ImageButton(context).apply {
        setImageResource(drawable)
        imageTintList = ColorStateList.valueOf(ink)
        scaleType = ImageView.ScaleType.CENTER_INSIDE
        stateListAnimator = null
    }

    private fun pressable(view: View, action: () -> Unit) {
        view.setPadding(0, 0, 0, 0)
        view.isClickable = true
        view.isFocusable = true
        view.setOnClickListener {
            it.performHapticFeedback(HapticFeedbackConstants.KEYBOARD_TAP)
            action()
        }
    }

    fun setHaptics(on: Boolean) = (basic + functions).forEach { it.isHapticFeedbackEnabled = on }

    private fun repeatWhileHeld(view: View, code: String) {
        val repeat = object : Runnable {
            override fun run() {
                if (!view.isPressed) return
                onKey(code)
                view.postDelayed(this, REPEAT_MS)
            }
        }
        view.setOnLongClickListener {
            repeat.run()
            true
        }
    }

    fun showScientific(show: Boolean, animate: Boolean) {
        if (scientific == show) return
        scientific = show
        animator?.cancel()
        updateBackgrounds()
        updateVisibility()
        val target = if (show) 1f else 0f
        if (!animate || sideBySide) {
            openness = target
            updateVisibility()
            requestLayout()
            return
        }
        // The animator follows the system's reduced-motion setting by itself.
        animator = ValueAnimator.ofFloat(openness, target).apply {
            duration = TRANSITION_MS
            addUpdateListener {
                openness = it.animatedValue as Float
                updateVisibility()
                requestLayout()
            }
            start()
        }
    }

    fun showPage(index: Int) {
        page = index.mod(PAGES.size)
        updateFunctions()
    }

    fun setDegrees(value: Boolean) {
        degrees = value
        updateFunctions()
    }

    private fun updateVisibility() = functions.forEach {
        it.visibility = if (scientific || openness > 0f) View.VISIBLE else View.GONE
        it.alpha = openness
    }

    /** Large keys take the card radius and compact ones the control radius. */
    private fun updateBackgrounds() {
        val line = context.getColor(R.color.border)
        val radius = if (scientific && !sideBySide) 8f else 12f
        basic.forEachIndexed { index, view ->
            val fill = when {
                BASIC[index].code == "=" -> R.color.primary_bg
                index % 4 == 3 -> R.color.key_operator_bg
                else -> R.color.key_digit_bg
            }
            view.background = context.control(context.getColor(fill), radius, if (BASIC[index].code == "=") 0 else line)
        }
    }

    private fun updateFunctions() = functions.forEachIndexed { index, view ->
        val key = keys()[index]
        val active = index == SWAP && page > 0
        view.background = context.control(
            context.getColor(if (active) R.color.accent_tint else R.color.key_function_bg), 8f,
            context.getColor(if (active) R.color.accent else R.color.border),
        )
        when {
            index == SWAP -> {
                (view as ImageButton).imageTintList = ColorStateList.valueOf(context.getColor(if (active) R.color.accent_text else R.color.text))
                view.contentDescription = context.getString(NEXT_PAGE[page])
            }
            key === angle -> {
                view.id = R.id.angle_mode_button
                // A unit is a setting, not mathematics.
                (view as TextView).typeface = context.controlFace
                view.text = context.getString(if (degrees) R.string.degrees_short else R.string.radians_short)
                view.contentDescription = context.getString(if (degrees) R.string.angle_degrees else R.string.angle_radians)
            }
            else -> {
                if (view.id == R.id.angle_mode_button) view.id = View.NO_ID
                (view as TextView).typeface = context.textFace
                view.text = styled(key)
                val name = key.description?.let(context::getString) ?: key.label
                view.contentDescription = context.getString(R.string.insert_function, name)
            }
        }
    }

    private fun styled(key: Key): CharSequence {
        val range = key.raised ?: return key.label
        return SpannableString(key.label).apply {
            val shift = if (key.lowered) SubscriptSpan() else SuperscriptSpan()
            setSpan(shift, range.first, range.last + 1, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
            setSpan(RelativeSizeSpan(0.68f), range.first, range.last + 1, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
        }
    }

    private fun lerp(from: Float, to: Float) = from + (to - from) * openness

    override fun onMeasure(widthSpec: Int, heightSpec: Int) {
        val width = MeasureSpec.getSize(widthSpec)
        val limit = if (MeasureSpec.getMode(heightSpec) == MeasureSpec.UNSPECIFIED) Int.MAX_VALUE else MeasureSpec.getSize(heightSpec)
        val stacked = !sideBySide
        val columns = if (sideBySide && scientific) 8 else 4
        gapX = context.px(if (sideBySide) 6f else 10f)
        gapY = context.px(if (sideBySide) 6f else lerp(10f, 6f))
        keyWidth = ((width - gapX * (columns - 1)) / columns).coerceAtLeast(1)

        val height: Int
        if (stacked) {
            val preferred = context.px(HEIGHT_DP)
            val exact = MeasureSpec.getMode(heightSpec) == MeasureSpec.EXACTLY
            // On short screens the function rows may take a little more, so that
            // nine rows stay large enough to touch.
            val available = if (exact) limit else (limit - displayReserve).coerceAtMost(preferred)
            val compact = if (exact) limit else minOf(preferred, maxOf(available, limit - displayReserve * 2 / 3))
            height = Math.round(lerp(available.toFloat(), compact.toFloat())).coerceAtLeast(ROWS * 2)
            functionHeight = ((compact - context.px(6f) * (ROWS - 1)) / ROWS).coerceAtLeast(1)
            val functionArea = Math.round(openness * 4 * (functionHeight + context.px(6f)))
            basicHeight = ((height - functionArea - gapY * 4) / 5).coerceAtLeast(1)
        } else {
            height = if (MeasureSpec.getMode(heightSpec) == MeasureSpec.EXACTLY) limit else (limit - displayReserve).coerceIn(ROWS * 2, context.px(HEIGHT_DP))
            basicHeight = ((height - gapY * 4) / 5).coerceAtLeast(1)
            functionHeight = ((height - gapY * 3) / 4).coerceAtLeast(1)
        }
        setMeasuredDimension(resolveSize(width, widthSpec), resolveSize(height, heightSpec))
        val digits = minOf(context.sp(32f), basicHeight * if (stacked) lerp(0.42f, 0.5f) else 0.44f)
        measure(basic, basicHeight) { index -> if (BASIC[index].code in OPERATORS) digits * 1.5f else digits }
        measure(functions, functionHeight) { minOf(context.sp(18f), functionHeight * 0.44f, keyWidth * 0.38f) }
    }

    private fun measure(keys: List<View>, height: Int, size: (Int) -> Float) {
        val widthSpec = MeasureSpec.makeMeasureSpec(keyWidth, MeasureSpec.EXACTLY)
        val heightSpec = MeasureSpec.makeMeasureSpec(height, MeasureSpec.EXACTLY)
        keys.forEachIndexed { index, key ->
            if (key is TextView) key.setTextSize(TypedValue.COMPLEX_UNIT_PX, size(index))
            if (key is ImageButton) {
                val inset = (height * 0.24f).toInt()
                key.setPadding(0, inset, 0, inset)
            }
            key.measure(widthSpec, heightSpec)
        }
    }

    override fun onLayout(changed: Boolean, left: Int, top: Int, right: Int, bottom: Int) {
        val basicLeft = if (sideBySide && scientific) 4 * (keyWidth + gapX) else 0
        val basicTop = height - 5 * basicHeight - 4 * gapY
        place(basic, basicLeft, basicTop, basicHeight, gapY)
        // Function rows slide in from just below their place.
        val slide = if (sideBySide) 0 else Math.round((1 - openness) * context.px(16f))
        place(functions, 0, slide, functionHeight, context.px(6f))
    }

    private fun place(keys: List<View>, left: Int, top: Int, height: Int, gap: Int) = keys.forEachIndexed { index, key ->
        val x = left + index % 4 * (keyWidth + gapX)
        val y = top + index / 4 * (height + gap)
        key.layout(x, y, x + keyWidth, y + height)
    }

    override fun onDetachedFromWindow() {
        animator?.end()
        super.onDetachedFromWindow()
    }

    private companion object {
        const val HEIGHT_DP = 384f
        const val ROWS = 9
        const val TRANSITION_MS = 150L
        const val REPEAT_MS = 60L
        const val SWAP = 0
        val OPERATORS = setOf("÷", "×", "−", "+", "=")

        val BASIC = listOf(
            Key("", "AC", R.string.clear_all), Key("", "backspace", R.string.backspace),
            Key("%", "%", R.string.percent), Key("÷", "÷", R.string.divide),
            Key("7", "7"), Key("8", "8"), Key("9", "9"), Key("×", "×", R.string.multiply),
            Key("4", "4"), Key("5", "5"), Key("6", "6"), Key("−", "−", R.string.subtract),
            Key("1", "1"), Key("2", "2"), Key("3", "3"), Key("+", "+", R.string.add),
            Key("( )", "()", R.string.parentheses), Key("0", "0"),
            Key(".", ".", R.string.decimal_point), Key("=", "=", R.string.calculate),
        )

        private val swap = Key("", "")
        private val angle = Key("", "")
        private val negate = Key("+/−", CalculatorInput.NEGATE, R.string.change_sign)

        val FUNCTIONS = listOf(
            swap, angle, Key("√", "sqrt", R.string.square_root), Key("|x|", "abs", R.string.absolute_value),
            Key("sin", "sin"), Key("cos", "cos"), Key("tan", "tan"), Key("π", "π"),
            Key("ln", "ln"), Key("log", "log"), Key("1/x", CalculatorInput.INVERT, R.string.reciprocal), Key("e", "e"),
            Key("ex", "e^", R.string.exponential, 1..1), Key("x2", "^2", R.string.square, 1..1), Key("xy", "^", R.string.power, 1..1), negate,
        )

        // The 3 of ∛ is too small at this size, and would not match the y beside it.
        val ALTERNATE = listOf(
            swap, angle, Key("3√", "cbrt", R.string.cube_root, 0..0), Key("y√", CalculatorInput.ROOT, R.string.indexed_root, 0..0),
            Key("sin−1", "arcsin", R.string.inverse_sine, 3..4), Key("cos−1", "arccos", R.string.inverse_cosine, 3..4),
            Key("tan−1", "arctan", R.string.inverse_tangent, 3..4), Key("n!", "!", R.string.factorial),
            Key("10x", "10^", R.string.power_of_ten, 2..2), Key("°′″", CalculatorInput.ANGLE, R.string.angle_parts),
            Key("log2", "log2", R.string.binary_logarithm, 3..3, lowered = true), Key("x3", "^3", R.string.cube, 1..1),
            Key("sinh", "sinh"), Key("cosh", "cosh"), Key("tanh", "tanh"), negate,
        )

        val ALGEBRA = listOf(
            swap, Key("x", "x"), Key("y", "y"), Key("=", CalculatorInput.EQUALS, R.string.equals_sign),
            Key("d/dx", "diff", R.string.derivative), Key("∫", "int", R.string.integral),
            Key("lim", "lim", R.string.limit), Key("Σ", "sum", R.string.sum),
            Key("factor", "factor"), Key("expand", "expand"), Key("n", "n"), Key("∞", "∞", R.string.infinity),
            Key("<", "<", R.string.less_than), Key(">", ">", R.string.greater_than), Key(";", ";", R.string.semicolon), negate,
        )

        val REWRITING = listOf(
            swap, Key("x", "x"), Key("y", "y"), Key(";", ";", R.string.semicolon),
            Key("apart", "apart", R.string.partial_fractions), Key("together", "together", R.string.single_fraction),
            Key("complete", "complete", R.string.complete_square), Key("logsplit", "logsplit", R.string.split_logarithms),
            Key("logjoin", "logjoin", R.string.join_logarithms), Key("texpand", "texpand", R.string.open_angles),
            Key("tcollect", "tcollect", R.string.waves_as_sum), Key("tfactor", "tfactor", R.string.waves_as_product),
            Key("gcd", "gcd", R.string.common_divisor), Key("lcm", "lcm", R.string.common_multiple),
            Key("nCr", "ncr", R.string.combinations), negate,
        )

        val MATRICES = listOf(
            swap, Key("2×2", "matrix2", R.string.matrix_two), Key("3×3", "matrix3", R.string.matrix_three), Key("x", "x"),
            Key("A−1", "^{-1}", R.string.matrix_inverse, 1..2), Key("AT", "^T", R.string.matrix_transpose, 1..1),
            Key("det", "det", R.string.determinant), Key("rank", "rank", R.string.matrix_rank),
            Key("rref", "rref", R.string.row_reduce), Key("eig", "eig", R.string.eigenvalues),
            Key("taylor", "taylor", R.string.taylor_polynomial), Key("tangent", "tangent", R.string.tangent_line),
            Key("prime", "isprime", R.string.is_prime), Key("divisors", "divisors", R.string.divisors),
            Key("cfrac", "cfrac", R.string.continued_fraction), negate,
        )

        val COMPLEX = listOf(
            swap, Key("i", "i", R.string.imaginary_unit), Key("y′", CalculatorInput.PRIME, R.string.y_prime), Key(";", ";", R.string.semicolon),
            Key("conj", "conj", R.string.conjugate), Key("arg", "arg", R.string.argument),
            Key("polar", "polar", R.string.polar_form), Key("csolve", "csolve", R.string.complex_solutions),
            Key("dsolve", "dsolve", R.string.differential_equation), Key("conic", "conic", R.string.conic),
            Key("mean", "mean", R.string.mean), Key("stdev", "stdev", R.string.standard_deviation),
            Key("linreg", "linreg", R.string.linear_regression), Key("quadreg", "quadreg", R.string.quadratic_regression),
            Key("expreg", "expreg", R.string.exponential_regression), negate,
        )

        val GEOMETRY = listOf(
            swap, Key("°′″", CalculatorInput.ANGLE, R.string.angle_parts), Key(";", ";", R.string.semicolon),
            Key("tri", "triangle", R.string.triangle),
            Key("u·v", "dot", R.string.dot_product), Key("u×v", "cross", R.string.cross_product),
            Key("‖u‖", "norm", R.string.vector_norm), Key("p(λ)", "charpoly", R.string.characteristic_polynomial),
            Key("diag", "diag", R.string.diagonalization), Key("ker", "nullspace", R.string.null_space),
            Key("Bin=", "binompdf", R.string.binomial_chance), Key("Bin≤", "binomcdf", R.string.binomial_cumulative),
            Key("N(a;b)", "normalcdf", R.string.normal_area), Key("N−1", "invnorm", R.string.normal_point, 1..2),
            Key("Q1–3", "quartiles", R.string.quartiles), negate,
        )

        val CURVES = listOf(
            swap, Key("x", "x"), Key("y", "y"), Key(";", ";", R.string.semicolon),
            Key("t", "t"), Key("θ", "θ"), Key("n", "n"), Key("π", "π"),
            Key("r=", "polar-curve", R.string.polar_curve), Key("(x;y)", "curve", R.string.path_curve),
            Key("arc", "arclength", R.string.arc_length), Key("∇", "grad", R.string.gradient),
            Key("∂/∂y", "partial-y", R.string.partial_y), Key("seq", "seq", R.string.sequence),
            Key("dy/dx", "implicit", R.string.implicit_derivative), negate,
        )

        val INFERENCE = listOf(
            swap, Key("x", "x"), Key(";", ";", R.string.semicolon), Key("{ f", "piecewise", R.string.piecewise),
            Key("f(a)", "eval", R.string.value_at), Key("<", "<", R.string.less_than),
            Key("≥", "≥", R.string.greater_or_equal), Key("T(a;b)", "tcdf", R.string.student_area),
            Key("z int", "zinterval", R.string.z_interval), Key("t int", "tinterval", R.string.t_interval),
            Key("p int", "propinterval", R.string.proportion_interval), Key("T−1", "invt", R.string.student_point, 1..2),
            Key("z test", "ztest", R.string.z_test), Key("t test", "ttest", R.string.t_test),
            Key("p test", "proptest", R.string.proportion_test), negate,
        )

        val STORAGE = listOf(
            swap, Key("→a", CalculatorInput.STORE, R.string.store_in_letter), Key("a", "a"), Key("b", "b"),
            Key(";", ";", R.string.semicolon), Key("x", "x"), Key("y", "y"), Key("t", "t"),
            Key("x′ y′", "system", R.string.differential_system), Key("LU", "lu", R.string.lu_decomposition),
            Key("QR", "qr", R.string.qr_decomposition), Key("Jordan", "jordan", R.string.jordan_form),
            Key("Γ", "gamma", R.string.gamma_function), Key("sin reg", "sinreg", R.string.sinusoidal_regression),
            Key("log reg", "logisticreg", R.string.logistic_regression), negate,
        )

        val PAGES = listOf(FUNCTIONS, ALTERNATE, ALGEBRA, REWRITING, MATRICES, COMPLEX, GEOMETRY, CURVES, INFERENCE, STORAGE)
        val NEXT_PAGE = listOf(
            R.string.alternate_functions, R.string.algebra_functions, R.string.rewriting_functions, R.string.matrix_functions, R.string.complex_functions, R.string.geometry_functions,
            R.string.curve_functions, R.string.inference_functions, R.string.storage_functions, R.string.main_functions,
        )
    }
}
