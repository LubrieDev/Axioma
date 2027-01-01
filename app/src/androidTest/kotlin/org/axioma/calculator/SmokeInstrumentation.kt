// SPDX-License-Identifier: GPL-3.0-only
package org.axioma.calculator

import android.app.Activity
import android.app.Instrumentation
import android.content.Intent
import android.content.res.Configuration
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import android.view.InputDevice
import android.view.KeyEvent
import android.view.MotionEvent
import android.view.View
import android.view.ViewGroup
import android.view.accessibility.AccessibilityNodeInfo
import android.widget.EditText
import android.widget.TextView
import org.json.JSONObject
import org.json.JSONTokener
import java.util.Locale
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import kotlin.math.abs

/**
 * On-device smoke checks: the Rust engine through UniFFI, offline MathJax, the Tactus
 * keyboard and the stored state. The engine's mathematics is tested in Rust.
 */
class SmokeInstrumentation : Instrumentation() {
    private var passed = 0
    private val failures = ArrayList<String>()

    override fun onCreate(arguments: Bundle?) {
        super.onCreate(arguments)
        start()
    }

    private fun check(name: String, test: () -> Unit) {
        try {
            test()
            passed++
        } catch (error: Throwable) {
            val failure = "$name: $error"
            failures += failure
            sendStatus(-2, Bundle().apply { putString("stream", failure + "\n") })
        }
    }

    override fun onStart() {
        val settings = CalculatorSettings(targetContext)
        val previousFormat = settings.exactResults
        val previousDegrees = settings.degrees
        settings.exactResults = true
        settings.degrees = false
        try {
            checkEngine()
            checkInput()
            checkHistory()
            checkCalculator()
            checkKeyboard()
            checkLanguage()
        } finally {
            settings.exactResults = previousFormat
            settings.degrees = previousDegrees
        }
        val result = Bundle().apply {
            putInt("passed", passed)
            putInt("failed", failures.size)
            putInt("api", android.os.Build.VERSION.SDK_INT)
            putString("androidRelease", android.os.Build.VERSION.RELEASE)
            putString("processArch", System.getProperty("os.arch"))
            putBoolean("process64Bit", android.os.Process.is64Bit())
            putString("supportedAbis", android.os.Build.SUPPORTED_ABIS.joinToString(","))
            putLong("pageSize", android.system.Os.sysconf(android.system.OsConstants._SC_PAGESIZE))
            putString("stream", "\nAxioma: $passed passed, ${failures.size} failed.\n" + failures.joinToString("\n"))
        }
        finish(if (failures.isEmpty()) Activity.RESULT_OK else Activity.RESULT_CANCELED, result)
    }

    private fun checkEngine() {
        check("engine version") { require(NativeCalculator.version.isNotEmpty()) }
        val exact = mapOf(
            "1/2+1/3" to "5/6", "2+3*4" to "14", "6/2(1+2)" to "9", "-2^2" to "-4", "2^-3" to "1/8",
            "\\frac{1}{2}+\\sqrt{9}" to "7/2", "200+10%" to "2001/10", "50%" to "1/2", "1E-3+2E2" to "200001/1000",
        )
        for ((source, value) in exact) {
            check("exact $source") {
                val actual = NativeCalculator.evaluateExact(source)
                require(actual == value) { "$source: expected $value, got $actual" }
            }
        }
        check("symbolic root") {
            val result = NativeCalculator.calculate("sqrt(8)", false)
            require(result.exactDisplay && "\\sqrt" in result.latex) { result.latex }
        }
        check("degrees") { require(NativeCalculator.calculate("sin(30)", true).text == "1/2") }
        check("decimal approximation") {
            val result = NativeCalculator.evaluate("1/3", false)
            require(result.precise.startsWith("0.3333333333")) { result.precise }
        }
        for ((source, status) in listOf("1/0" to "UNDEFINED", "0/0" to "INDETERMINATE", "sqrt(-1)" to "NOT_REAL")) {
            check("diagnostic $source") {
                try {
                    NativeCalculator.evaluate(source, false)
                    error("$source was accepted")
                } catch (issue: EvaluationException) {
                    require(issue.status.name == status) { "$source: ${issue.status}" }
                    require(targetContext.getString(issue.status.label).isNotEmpty())
                }
            }
        }
        check("syntax error position") {
            try {
                NativeCalculator.parse("2+*3")
                error("Accepted invalid input")
            } catch (issue: IllegalArgumentException) {
                require(issue !is EvaluationException && "position" in issue.message.orEmpty()) { issue.message.orEmpty() }
            }
        }
        check("syntax errors speak Spanish") {
            val spanish = targetContext.createConfigurationContext(
                Configuration(targetContext.resources.configuration).apply { setLocale(Locale("es")) },
            )
            fun message(source: String) = try {
                NativeCalculator.parse(source)
                error("Accepted $source")
            } catch (issue: SyntaxException) {
                issue.describe(spanish)
            }
            require(message("(1+2") == "Falta ) (posición 5).") { message("(1+2") }
            require(message("2+foo").startsWith("Nombre no admitido")) { message("2+foo") }
        }
        check("displayed digits") {
            require(NativeCalculator.calculateMode("2/3", false, false, 6).display == "0.666667")
        }
        val symbolic = mapOf(
            "x^2-5x+6=0" to "x=2; x=3", "diff(x^3)" to "3x^2", "int(x^2;0;1)" to "1/3", "lim(sin(x)/x;0)" to "1",
            "factor(x^2-5x+6)" to "(x-2)(x-3)", "sum(n;n;1;10)" to "55", "x+y=3;x-y=1" to "x=2, y=1", "1/√(4π)" to "1/(2√π)",
            "\\sum_{n=1}^{\\infty} \\frac{1}{n^2} = \\frac{\\pi^2}{6}" to "✓", "\\sin^2 x + \\cos^2 x" to "1",
            "\\sum_{n=0}^{\\infty} \\frac{(-1)^n x^{2n}}{(2n)!}" to "cos(x)", "\\sum_{n=1}^{\\infty} \\frac{1}{n^3}" to "1.202056903",
            "\\theta^2=4" to "θ=-2; θ=2", "{1 \\over 3}+θ-θ" to "1/3",
            "1<x<3" to "x∈(1; 3)", "x≠3" to "x∈(-∞; 3)∪(3; ∞)", "0<x<2π;sin(x)=1/2" to "x=π/6; x=5π/6",
            "sin(x)>0" to "x∈(2πn; π+2πn); n∈ℤ", "d/dx(x^3)" to "3x^2", "17 mod 5" to "2", "cos(π/5)" to "(1+√5)/4",
            "|x|=x" to "x∈[0; ∞)", "|x|>x" to "x∈(-∞; 0)", "ln(x)=ln(x)" to "x∈(0; ∞)", "sin(x)=x" to "x=0", "e^x=1+x" to "x=0",
            // These once failed inside the engine and closed the app.
            "(x^2-1)/(x-1)=x+1" to "x∈(-∞; 1)∪(1; ∞)", "x/(x-1)=1+1/(x-1)" to "x∈(-∞; 1)∪(1; ∞)",
        )
        for ((source, value) in symbolic) {
            check("symbolic $source") {
                val actual = NativeCalculator.calculate(source, false).text
                require(actual == value) { "$source: expected $value, got $actual" }
            }
        }
        check("negative half powers are reciprocals") {
            val value = NativeCalculator.evaluate("1/√π", false).precise
            require(value.startsWith("0.56418958")) { value }
        }
        check("notices") {
            fun note(source: String) = NativeCalculator.calculate(source, false).note()
            require(note("x^2=-1") == R.string.notice_no_solution && note("2<3") == R.string.notice_holds)
            require(note("cos(x)=x") == R.string.notice_searched && note("1+1") == null)
        }
        check("divergence is a diagnostic") {
            try {
                NativeCalculator.calculate("int(1/x;1;∞)", false).let { require(it.text == "∞") { it.text } }
            } catch (issue: EvaluationException) {
                require(issue.status == EvaluationException.Status.DIVERGENT)
            }
        }
        check("curves") {
            NativeCalculator.curve("x^2-4", false).use { curve ->
                require(curve.at(3.0) == 5.0)
                val trace = curve.trace(org.axioma.engine.Viewport(-5.0, 5.0, -5.0, 5.0, 500.0, 500.0))
                require(trace.marks.count { it.kind == org.axioma.engine.MarkKind.ZERO } == 2) { trace.marks.toString() }
            }
            require(NativeCalculator.curveParts("x^2=4", false).size == 2)
            NativeCalculator.curve("x^2+y^2=25", false).use { circle ->
                NativeCalculator.curve("y=x+1", false).use { line ->
                    val view = org.axioma.engine.Viewport(-10.0, 10.0, -10.0, 10.0, 500.0, 500.0)
                    require(circle.crossings(line, view).map { Math.round(it.x) to Math.round(it.y) }.toSet() == setOf(-4L to -3L, 3L to 4L))
                }
            }
            NativeCalculator.curve("y<x", false).use { region ->
                val shade = region.trace(org.axioma.engine.Viewport(-1.0, 1.0, -1.0, 1.0, 100.0, 100.0)).region!!
                require(shade.cells.size == (shade.columns * shade.rows).toInt())
            }
        }
        check("letters take a value") {
            require(NativeCalculator.lettersWithValues("y=a x+b") == listOf("a", "b"))
            NativeCalculator.curve("y=a x+b", false, mapOf("a" to 2.0)).use { require(it.at(3.0) == 7.0) { it.at(3.0).toString() } }
            NativeCalculator.curve("x^2+y^2=0", false).use {
                val marks = it.trace(org.axioma.engine.Viewport(-5.0, 5.0, -5.0, 5.0, 500.0, 500.0)).marks
                require(marks.any { mark -> mark.kind == org.axioma.engine.MarkKind.ISOLATED }) { marks.toString() }
            }
        }
        check("steps") {
            val steps = NativeCalculator.steps("diff(x^2*sin(x))", false, true, 10)
            require(steps.first().rule == org.axioma.engine.Rule.GIVEN && steps.any { it.rule == org.axioma.engine.Rule.PRODUCT_RULE }) { steps.toString() }
            require(NativeCalculator.steps("dsolve(y'=y)", false, true, 10).last().latex == "y=Ce^{x}")
            for (source in listOf("triangle(7;10;30°)", "ttest(52;50;8;40)", "diff(piecewise(x^2;x<0;x^3))", "implicit(x^2+y^2=25)")) {
                require(NativeCalculator.steps(source, false, true, 10).size > 3) { source }
            }
            for (source in listOf("2+2", "x+")) {
                require(runCatching { NativeCalculator.steps(source, false, true, 10) }.isFailure) { source }
            }
        }
        check("letters, systems, regressions and products of matrices") {
            val kept = NativeCalculator.calculateMode("3/2→k", false, true)
            require(kept.letter == "k" && kept.value == "3/2") { "${kept.letter} ${kept.value}" }
            NativeCalculator.calculateMode("k^2", false, true, 30, mapOf("k" to kept.value)).let { require(it.text == "9/4" && it.used == listOf("k")) { it.text } }
            require(runCatching { NativeCalculator.calculate("5→x", false) }.exceptionOrNull() is SyntaxException)
            for ((source, expected) in listOf(
                "x'=x+2y;y'=3x+2y" to "x=2C₁e^(4t)+C₂e^(-t)", "gamma(1/2)" to "√π", "sinreg(0;0;1;1;2;0;3;-1;4;0;5;1)" to "y≈sin(1.5707963x)",
                "jordan(\\begin{bmatrix}3&1\\\\-1&1\\end{bmatrix})" to "P=", "lu(\\begin{bmatrix}2&1\\\\4&5\\end{bmatrix})" to "L=[1, 0; 2, 1]",
            )) {
                NativeCalculator.calculate(source, false).text.let { require(it.startsWith(expected)) { "$source: $it" } }
                require(NativeCalculator.steps(source, false, true, 10).size > 2) { source }
            }
        }
        check("identities and expressions written another way") {
            for ((source, expected) in listOf(
                "sin(2x)=2sin(x)cos(x)" to "x∈ℝ", "apart(1/(x^2-1))" to "1/(2(x-1))-1/(2(x+1))", "complete(x^2+6x+5)" to "(x+3)^2-4",
                "logjoin(2ln(x)-ln(x+1))" to "ln(x^2/(x+1))", "tfactor(sin(5x)+sin(3x))" to "2sin(4x)cos(x)",
            )) {
                NativeCalculator.calculate(source, false).text.let { require(it == expected) { "$source: $it" } }
            }
            require(NativeCalculator.steps("complete(x^2+6x+5)", false, true, 10).any { it.rule == org.axioma.engine.Rule.COMPLETE_SQUARE })
        }
        check("complex numbers, conics and data") {
            for ((source, expected) in listOf("(1+i)^2" to "2i", "conic(x^2+y^2=25)" to "x^2+y^2=25", "mean(1;2;3;4)" to "5/2", "y'=y" to "y=Ce^x")) {
                NativeCalculator.calculate(source, false).text.let { require(it.startsWith(expected)) { "$source: $it" } }
            }
            require(NativeCalculator.calculate("conic(x^2+y^2=25)", false).note() == R.string.notice_circle)
        }
        check("two fingers zoom the graph around them") {
            var before = DoubleArray(0)
            var after = DoubleArray(0)
            var lifted = DoubleArray(0)
            runOnMainSync {
                val view = GraphView(targetContext, false).apply { plots = listOf(Plot(NativeCalculator.curve("x^2-4", false), R.color.accent)) }
                view.layout(0, 0, 1000, 1000)
                before = view.save()
                val start = SystemClock.uptimeMillis()
                fun touch(step: Int, action: Int, vararg xs: Float) {
                    val fingers = Array(xs.size) { MotionEvent.PointerProperties().apply { id = it; toolType = MotionEvent.TOOL_TYPE_FINGER } }
                    val places = Array(xs.size) { MotionEvent.PointerCoords().apply { x = xs[it]; y = 500f; pressure = 1f; size = 1f } }
                    val event = MotionEvent.obtain(start, start + step * 16L, action, xs.size, fingers, places, 0, 0, 1f, 1f, 0, 0, InputDevice.SOURCE_TOUCHSCREEN, 0)
                    view.onTouchEvent(event)
                    event.recycle()
                }
                val second = 1 shl MotionEvent.ACTION_POINTER_INDEX_SHIFT
                touch(0, MotionEvent.ACTION_DOWN, 400f)
                touch(1, MotionEvent.ACTION_POINTER_DOWN or second, 400f, 600f)
                for (step in 1..20) touch(1 + step, MotionEvent.ACTION_MOVE, 400f - 15f * step, 600f + 15f * step)
                after = view.save()
                touch(22, MotionEvent.ACTION_POINTER_UP or second, 100f, 900f)
                touch(23, MotionEvent.ACTION_MOVE, 100f)
                touch(24, MotionEvent.ACTION_UP, 100f)
                lifted = view.save()
                view.release()
            }
            // Android starts to scale when the fingers are 27 mm apart, so 200 to 800 px gives less than 4.
            require(after[2] < before[2] / 1.4 && after[2] > before[2] / 5) { "${before[2]} to ${after[2]}" }
            require(abs(after[0] - before[0]) < before[2] / 100) { "moved to ${after[0]}" }
            require(lifted.contentEquals(after)) { "jumped when a finger left" }
        }
        check("a turned screen keeps the scale of the graph") {
            runOnMainSync {
                fun graph() = GraphView(targetContext, false).apply { plots = listOf(Plot(NativeCalculator.curve("x^2+y^2=25", false), R.color.accent)) }
                val before = graph().apply { layout(0, 0, 1000, 2000) }.save()
                val after = graph().apply { restore(before); layout(0, 0, 2000, 1000) }.save()
                require(before.contentEquals(after) && before[2] == before[3]) { after.joinToString() }
            }
        }
        checkLargeText()
        check("tanh saturates") {
            require(NativeCalculator.calculate("tanh(1E9)", false).display == "1")
        }
    }

    private fun checkInput() {
        fun edit(source: String, key: String, completed: Boolean = false, result: String? = null) =
            CalculatorInput.edit(source, source.length, source.length, key, completed, result).text
        check("operator replaces operator") { require(edit("2+", "×") == "2×") }
        check("minus after times starts a factor") { require(edit("2×", "−") == "2×−") }
        check("one decimal point per number") { require(edit("1.5", ".") == "1.5") }
        check("parentheses close when open") { require(edit("(2", "()") == "(2)") }
        check("continuation keeps full precision") { require(edit("1÷3", "+", true, "0.333333") == "0.333333+") }
        check("factorial and square continue a result") {
            require(edit("5", "!", true, "120") == "120!" && edit("5", "^2", true, "120") == "120^2")
        }
        fun type(vararg keys: String): CalculatorInput.Edit = keys.fold(CalculatorInput.Edit("", 0)) { step, key ->
            CalculatorInput.edit(step.text, step.cursor, step.cursor, key, false, null)
        }
        fun typed(expected: String, vararg keys: String) = type(*keys).let { step ->
            val shown = step.text.substring(0, step.cursor) + "¦" + step.text.substring(step.cursor)
            require(shown == expected) { "$shown, expected $expected" }
        }
        check("keys write LaTeX in the order it is read") {
            typed("\\sum_{n=1}^{∞}1÷n^2¦", "sum", "1", "()", "∞", "()", "1", "÷", "n", "^2")
            typed("\\int_{0}^{1}x^2\\,dx+1¦", "int", "0", "()", "1", "()", "x", "^2", "()", "+", "1")
            typed("\\int_{}^{}x¦\\,dx", "int", "()", "()", "x")
            typed("\\lim_{x\\to 0}\\sin(x)¦", "lim", "0", "()", "sin", "x", "()")
            typed("\\frac{d}{dx}(x^3)¦", "diff", "x", "^3", "()")
            typed("x'=x+y;y'=x¦", "system", "x", "+", "y", ";", "x")
            typed("x'=x+y;y'=x¦", "system", "x", "+", "y", "()", "x")
            typed("5→a¦", "→", "5", "→", "→", "a")
            typed("triangle(3;90°;4¦)", "triangle", "3", ";", "9", "0", CalculatorInput.ANGLE, ";", "4")
            typed("dot(\\begin{bmatrix}1&2&3\\end{bmatrix};\\begin{bmatrix}4¦&&\\end{bmatrix})", "dot", "1", "()", "2", "()", "3", "()", "4")
            typed("2+\\sqrt[3]{27}+1¦", "2", "+", "3", CalculatorInput.ROOT, "2", "7", "()", "+", "1")
            typed("\\sqrt[4]{¦}", CalculatorInput.ROOT, "4", "()")
            typed("\\left|x−1\\right|=¦", "abs", "x", "−", "1", "()", CalculatorInput.EQUALS)
            typed("\\sqrt{(2+1)×3¦}", "sqrt", "()", "2", "+", "1", "()", "×", "3")
            typed("\\sum_{n=1}^{3}10^¦", "sum", "1", "()", "3", "()", "10^")
            typed("\\sqrt{−2¦}", "sqrt", "2", CalculatorInput.NEGATE)
            for (keys in listOf(listOf("sum", "1", "()", "∞", "()", "2", "^", "−", "n"), listOf("int", "()", "()", "x"))) {
                NativeCalculator.calculate(type(*keys.toTypedArray()).text, false)
            }
        }
        check("every step of a template can be drawn") {
            val keys = listOf("sum", "1", "()", "∞", "()", "int", "0", "()", "1", "()", "abs", "x", "()", "()", "+", "lim", "0", "()", "diff", "x", "()", CalculatorInput.ROOT, "3", "()", "x", "()", "log2", "8")
            for (length in 1..keys.size) {
                val text = type(*keys.take(length).toTypedArray()).text
                require(NativeCalculator.draft(text).isNotEmpty()) { text }
            }
        }
        check("backspace keeps braces in pairs") {
            typed("2+¦", "2", "+", "lim", "backspace")
            typed("\\sum_{n=1}^{¦}", "sum", "1", "()", "3", "()", "backspace")
            typed("¦", "sum", "1", "()", "3", "()", "backspace", "backspace", "backspace")
            typed("\\int_{¦}^{}\\,dx", "int", "0", "()", "backspace")
            typed("\\sqrt{¦}", "sqrt", "4", "()", "backspace")
            typed("2¦", "2", "arcsin", "backspace")
            typed("\\sqrt[3]{x¦}", "3", CalculatorInput.ROOT, "x", "2", "backspace")
            val everything = arrayOf("sum", "1", "()", "∞", "()", "abs", "sqrt", "x", "()", "()", "int", "0", "()", "1", "()", "x", "()")
            typed("¦", *everything, *Array(40) { "backspace" })
        }
        check("a matrix is written entry by entry") {
            val matrix = arrayOf("matrix2", "1", "()", "2", "()", "3", "()", "4", "()")
            typed("\\begin{bmatrix}1&2\\\\3&4\\end{bmatrix}^{-1}¦", *matrix, "^{-1}")
            typed("\\begin{bmatrix}1&2\\\\3&¦\\end{bmatrix}", *matrix, "backspace")
            typed("\\begin{bmatrix}1&¦\\\\&\\end{bmatrix}", *matrix, "backspace", "backspace", "backspace")
            typed("¦", *matrix, *Array(6) { "backspace" })
            typed("2¦", "2", "matrix3", "backspace")
            typed("\\begin{bmatrix}(1+2)¦&\\\\&\\end{bmatrix}", "matrix2", "()", "1", "+", "2", "()")
            typed("\\det(\\begin{bmatrix}1&2\\\\3&4\\end{bmatrix})¦", "det", *matrix, "()")
            require(NativeCalculator.calculate(type("det", *matrix, "()").text, false).text == "-2")
            require(PlainMath.of(type(*matrix).text) == "[1, 2; 3, 4]") { PlainMath.of(type(*matrix).text) }
            for (length in 1..matrix.size) {
                val text = type(*matrix.take(length).toTypedArray()).text
                require(NativeCalculator.draft(text).isNotEmpty()) { text }
            }
        }
        check("arguments are filled one after another") {
            typed("taylor(\\sin(x);0;5)¦", "taylor", "sin", "x", "()", "()", "0", "()", "5", "()")
            typed("tangent((x+1)¦;)", "tangent", "()", "x", "+", "1", "()")
            typed("factor((x+1)^2)¦", "factor", "()", "x", "+", "1", "()", "^2", "()")
            require(NativeCalculator.calculate("taylor(\\sin(x);0;3)", false).text == "x-x^3/6")
        }
        check("the editor types commands") {
            val sum = CalculatorInput.typed("Σ")
            require(sum.text == "\\sum_{n=}^{}" && sum.cursor == 8 && CalculatorInput.typed("|").text == "|") { sum.text }
            require(PlainMath.of("\\left|\\sin(30)\\right|") == "|sin(30)|") { PlainMath.of("\\left|\\sin(30)\\right|") }
        }
        check("formulas read as plain text") {
            for ((latex, text) in listOf(
                "y'=-\\frac{2x}{2y}" to "y'=-2x/(2y)",
                "S=\\frac{1}{2}ab\\sin C=\\frac{25\\sqrt{3}}{4}" to "S=1/2·ab sin C=25√3/4",
                "\\cos A=\\frac{b^{2}+c^{2}-a^{2}}{2bc}" to "cos A=(b²+c²-a²)/(2bc)",
                "\\int_{-1}^{0}2x^{2}\\,dx=\\left[\\frac{2x^{3}}{3}\\right]_{-1}^{0}" to "∫₋₁⁰ 2x² dx=[2x³/3]₋₁⁰",
                "\\lim_{x\\to 1^{-}}\\left(x+1\\right)" to "lim x→1⁻ (x+1)",
                "\\begin{array}{@{}l@{}}x=-4\\\\[4pt]x=2\\end{array}" to "x=-4; x=2",
                "\\begin{cases}2x&x<0\\\\1&x\\ge 0\\end{cases}" to "[2x, x<0; 1, x≥0]",
                "P_{\\ne}\\approx 0.121\\,924" to "P(≠) ≈ 0.121924",
                "\\frac{d}{dx}\\!\\left(e^{2x}\\right)" to "d/dx (e^(2x))",
                "\\sqrt[3]{x}+\\sqrt{x+1}+\\sqrt[4]{2}+\\sqrt[5]{2}" to "∛x+√(x+1)+∜2+⁵√2",
                "x^(1/4)+x^{(2)}" to "x^(1/4)+x⁽²⁾",
            )) require(PlainMath.of(latex) == text) { "$latex: ${PlainMath.of(latex)}" }
        }
        check("the editor opens in LaTeX") {
            val (text, cursor) = CalculatorInput.asLatex("\\sum_{n=1}^{∞}1÷n^2−πx", 13, 13)
            require(text == "\\sum_{n=1}^{\\infty}1\\div n^2-\\pi x" && text.startsWith("}", cursor - 1).not()) { "$text $cursor" }
            require(edit("2\\div ", "×") == "2×") { edit("2\\div ", "×") }
        }
        check("equations keep their sign key") {
            require(edit("x", CalculatorInput.EQUALS) == "x=" && edit("x=5", CalculatorInput.NEGATE) == "x=−5")
        }
        check("primes add up") {
            typed("y''+y'¦", CalculatorInput.PRIME, CalculatorInput.PRIME, "+", CalculatorInput.PRIME)
            typed("dsolve(y'¦)", "dsolve", CalculatorInput.PRIME)
        }
        check("sign key") {
            val negate = CalculatorInput.NEGATE
            require(edit("5", negate) == "−5" && edit("−5", negate) == "5" && edit("2×5", negate) == "2×−5")
            require(edit("2+5", negate) == "2−5" && edit("2−5", negate) == "2+5" && edit("2×−5", negate) == "2×5")
            require(edit("1E-5", negate) == "−1E-5" && edit("5", negate, true, "(-5)") == "5")
        }
        check("reciprocal and powers of a base never merge digits") {
            require(edit("5", "10^") == "5×10^" && edit("5", CalculatorInput.INVERT) == "5×1÷")
            require(edit("2+", "2^") == "2+2^" && edit("1", CalculatorInput.INVERT, true, "(1/3)") == "1÷(1/3)")
        }
        check("inverse functions") {
            require(NativeCalculator.calculate("arcsin(1/2)", true).text == "30")
            require(NativeCalculator.calculate("sin(20)", true).continuation == "sin(20)")
        }
        check("phase 3 functions") {
            require(NativeCalculator.evaluateExact("|1/2-1|") == "1/2")
            require(NativeCalculator.evaluateExact("5!!") == "15")
            require(NativeCalculator.evaluateExact("root(-8;3)") == "-2")
        }
        check("backspace keeps surrogate pairs") {
            val text = "a\uD83D\uDE00"
            require(CalculatorInput.edit(text, text.length, text.length, "backspace", false, null).text == "a")
        }
    }

    private fun checkHistory() {
        val history = CalculationHistory(targetContext)
        check("history round trip") {
            history.clear()
            history.record("1/3", NativeCalculator.calculate("1/3", false), false)
            history.record("1/3", NativeCalculator.calculate("1/3", false), false)
            history.record("sin(30)", NativeCalculator.calculate("sin(30)", true), true)
            val entries = history.entries()
            require(entries.size == 2 && entries[0].expression == "sin(30)" && entries[0].degrees && entries[1].result.exact == "1/3") {
                entries.joinToString { "${it.expression}=${it.result.text}:${it.degrees}" }
            }
            history.clear()
            history.record("x^2=-1", NativeCalculator.calculate("x^2=-1", false), false)
            require(history.entries().single().result.isStatement)
            history.clear()
        }
    }

    private fun checkCalculator() {
        check("formulas are text without WebView") {
            runOnMainSync {
                val view = FormulaView(targetContext, 0, typeset = false)
                val waiting = MathGlyphs(view)
                view.setCalculation("\\frac{1}{3}", "1÷3", "\\frac{1}{3}", "1/3", completed = true, diagnostic = false, spoken = "1/3")
                view.setFrame(900)
                view.measure(View.MeasureSpec.makeMeasureSpec(1000, View.MeasureSpec.EXACTLY), View.MeasureSpec.UNSPECIFIED)
                val texts = find(view) { it is TextView && it.visibility == View.VISIBLE }.map { (it as TextView).text.toString() }
                require(view.web == null && "1÷3" in texts && "1/3" in texts) { texts.toString() }
                require(view.measuredHeight >= 890) { "${view.measuredHeight}" }
                var answered = false
                waiting.request("x") { answered = it == null }
                require(answered) { "History rows would wait forever" }
                view.release()
            }
        }
        if (!FormulaView.canTypeset()) return
        val activity = startActivitySync(Intent(targetContext, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
        try {
            lateinit var formula: FormulaView
            onUi {
                val root = activity.window.decorView
                require(find(root) { it is EditText && it.isShown }.isEmpty()) { "Raw input is displayed" }
                formula = activity.findViewById(R.id.formula_display)
            }
            check("typeset calculation") {
                press(activity.window.decorView, "Clear all", "1", "Divide", "3", "Calculate")
                val state = waitForState(formula, "1÷3", "1/3")
                require(state.optInt("answerFractions") == 1) { state.toString() }
                require(!state.optBoolean("injected"))
            }
            check("preview is dimmed and result is not") {
                press(activity.window.decorView, "Clear all", "2", "Multiply", "4")
                val preview = waitForState(formula, "2×4", "8")
                require(preview.optDouble("answerOpacity") < 0.9) { preview.toString() }
                press(activity.window.decorView, "Calculate")
                require(waitForState(formula, "2×4", "8").optDouble("answerOpacity") == 1.0)
            }
            check("results stay inside the display") {
                press(activity.window.decorView, "Scientific keypad", "Clear all", "Insert e", "Calculate")
                val state = waitForState(formula, "e", null)
                require(state.optDouble("answerRight") <= state.optDouble("viewport") + 1) { state.toString() }
                require(state.optDouble("answerLeft") >= -1) { state.toString() }
            }
            check("angle unit") {
                press(activity.window.decorView, "Clear all", "Insert sin", "3", "0", "Radians; switch to degrees")
                waitForState(formula, "sin(30)", "1/2")
                press(activity.window.decorView, "Calculate", "Add", "1")
                waitForState(formula, "(1/2)+1", "3/2")
                press(activity.window.decorView, "Calculate", "Degrees; switch to radians", "4")
                waitForState(formula, "4", "")
                press(activity.window.decorView, "Clear all")
                waitForState(formula, "", "")
            }
            check("unfinished input is typeset") {
                press(activity.window.decorView, "Clear all", "3", "Alternate functions", "Insert root with index")
                waitForState(formula, "∛", "")
                require("sqrt" in script(formula, "document.getElementById('formula').dataset.latex"))
                press(activity.window.decorView, "2", "7", "Calculate")
                waitForState(formula, "∛27", "3")
                press(activity.window.decorView, "Algebra and calculus", "Rewriting expressions", "Matrices, series and integers", "Complex numbers, equations and data", "Geometry, vectors and probability", "Curves, sequences and partial derivatives", "Pieces, intervals and tests", "Letters, systems and more matrices", "Main functions")
            }
            check("an equation shows its roots") {
                press(activity.window.decorView, "Clear all", "Alternate functions", "Algebra and calculus")
                press(activity.window.decorView, "Insert x", "Insert equals sign", "4", "Calculate")
                waitForState(formula, "x=4", "x=4")
                press(activity.window.decorView, "Rewriting expressions", "Matrices, series and integers", "Complex numbers, equations and data", "Geometry, vectors and probability", "Curves, sequences and partial derivatives", "Pieces, intervals and tests", "Letters, systems and more matrices", "Main functions")
            }
            check("a matrix is typeset with its result") {
                press(activity.window.decorView, "Clear all", "Alternate functions", "Algebra and calculus", "Rewriting expressions", "Matrices, series and integers")
                press(activity.window.decorView, "Insert 2 by 2 matrix", "1", "Parentheses", "2", "Parentheses", "3", "Parentheses", "4", "Parentheses")
                press(activity.window.decorView, "Insert inverse", "Calculate")
                val state = waitForState(formula, "[1, 2; 3, 4]⁻¹", "[-2, 1; 3/2, -1/2]")
                require(state.optDouble("answerRight") <= state.optDouble("viewport") + 1) { state.toString() }
                press(activity.window.decorView, "Clear all", "Complex numbers, equations and data", "Geometry, vectors and probability", "Curves, sequences and partial derivatives", "Pieces, intervals and tests", "Letters, systems and more matrices", "Main functions")
            }
            check("a value stays in its letter") {
                CalculatorSettings(activity).stored = emptyMap()
                press(activity.window.decorView, "Clear all", "Alternate functions", "Algebra and calculus", "Rewriting expressions", "Matrices, series and integers")
                press(activity.window.decorView, "Complex numbers, equations and data", "Geometry, vectors and probability", "Curves, sequences and partial derivatives")
                press(activity.window.decorView, "Pieces, intervals and tests", "Letters, systems and more matrices")
                press(activity.window.decorView, "5", "Insert arrow to store in a letter", "Insert a", "Calculate")
                waitForState(formula, "5→a", "5")
                onUi {
                    val found = ArrayList<View>()
                    activity.window.decorView.findViewsWithText(found, activity.getString(R.string.stored_in, "a"), View.FIND_VIEWS_WITH_TEXT)
                    require(found.any { it.isShown }) { "The letter is not named" }
                }
                press(activity.window.decorView, "Clear all", "Insert a", "Add", "1", "Calculate")
                waitForState(formula, "a+1", "6")
                press(activity.window.decorView, "Clear all", "2", "Insert a", "Insert arrow to store in a letter", "Insert a", "Calculate")
                waitForState(formula, "2a→a", "10")
                // Drawing the result again does not double the letter again.
                press(activity.window.decorView, "Main functions", "Radians; switch to degrees", "Degrees; switch to radians")
                waitForState(formula, "2a→a", "10")
                require(CalculatorSettings(activity).stored == mapOf("a" to "10")) { CalculatorSettings(activity).stored.toString() }
                CalculatorSettings(activity).stored = emptyMap()
                press(activity.window.decorView, "Clear all")
            }
            check("a long calculation leaves the screen free") {
                press(activity.window.decorView, "Clear all")
                for ((i, argument) in listOf("2", "3", "5").withIndex()) {
                    if (i > 0) press(activity.window.decorView, "Add")
                    press(activity.window.decorView, "Insert ln", argument, "Parentheses")
                }
                press(activity.window.decorView, "Subtract", "Insert ln", "3", "0", "Parentheses")
                val source = "ln(2)+ln(3)+ln(5)-ln(30)"
                val start = SystemClock.uptimeMillis()
                press(activity.window.decorView, "Calculate")
                val blocked = SystemClock.uptimeMillis() - start
                require(blocked < 500) { "The screen stopped for $blocked ms" }
                waitForState(formula, source.replace("-", "−"), "0")
                press(activity.window.decorView, "Clear all")
            }
            check("history takes the place of the keypad") {
                press(activity.window.decorView, "History")
                pause(300)
                onUi {
                    val panel = find(activity.window.decorView) { it is HistoryPanel }.single()
                    val keypad = find(activity.window.decorView) { it is CalculatorKeypad }.single()
                    require(panel.height == keypad.height && !keypad.isShown) { "${panel.height} ${keypad.height}" }
                }
                press(activity.window.decorView, "Close history", "Clear all")
                waitForState(formula, "", "")
            }
            check("result format") {
                onUi { activity.findViewById<View>(R.id.result_exact) == null || error("Settings open too early") }
                press(activity.window.decorView, "1", "Divide", "3", "Calculate")
                waitForState(formula, "1÷3", "1/3")
                onUi {
                    val settings = SettingsSheet(activity, CalculatorSettings(activity)) {}
                    settings.show()
                    settings.findViewById<View>(R.id.result_numerical).performClick()
                    settings.dismiss()
                }
                onUi { require(!CalculatorSettings(activity).exactResults) }
                CalculatorSettings(activity).exactResults = true
            }
        } finally {
            onUi { activity.finish() }
        }
    }

    private fun checkLanguage() = check("language chosen in settings") {
        val monitor = addMonitor(MainActivity::class.java.name, null, false)
        var activity: Activity = startActivitySync(Intent(targetContext, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
        monitor.waitForActivityWithTimeout(5000)
        val previous = Appearance.LANGUAGES.indexOf(Appearance.language(activity)).coerceAtLeast(0)
        fun choose(index: Int, expected: String?) {
            onUi {
                val sheet = SettingsSheet(activity, CalculatorSettings(activity)) {}
                sheet.show()
                sheet.findViewById<OrdoSegmented>(R.id.language).options[index].performClick()
                sheet.dismiss()
            }
            val old = activity
            // Older versions can report the screen being replaced once more before the new one.
            for (attempt in 1..50) {
                activity = monitor.lastActivity ?: old
                if (activity !== old && (expected == null || activity.getString(R.string.settings) == expected)) break
                pause(200)
            }
            waitForIdleSync()
            onUi {
                require(activity !== old) { "The screen was not rebuilt" }
                require(expected == null || activity.getString(R.string.settings) == expected) { activity.getString(R.string.settings) }
                require(Appearance.language(activity) == Appearance.LANGUAGES[index]) { Appearance.language(activity) }
            }
        }
        try {
            if (previous != 2) choose(2, "Ajustes")
            choose(1, "Settings")
            if (previous == 2) choose(2, "Ajustes")
            if (previous == 0) choose(0, null)
        } finally {
            removeMonitor(monitor)
            onUi { activity.finish() }
        }
    }

    private fun checkLargeText() = check("large text fits its options") {
        onUi {
            val large = targetContext.createConfigurationContext(
                Configuration(targetContext.resources.configuration).apply { fontScale = 1.5f },
            ).apply { setTheme(R.style.Theme_Axioma) }
            val control = OrdoSegmented(large, listOf("System", "Light", "Dark"))
            control.measure(
                View.MeasureSpec.makeMeasureSpec(large.px(190f), View.MeasureSpec.EXACTLY),
                View.MeasureSpec.makeMeasureSpec(0, View.MeasureSpec.UNSPECIFIED),
            )
            for (option in control.options) {
                require(option.paint.measureText(option.text.toString()) <= option.measuredWidth) { "${option.text} is cut" }
            }
        }
    }

    private fun checkKeyboard() {
        val activity = startActivitySync(Intent(targetContext, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
        var applied: String? = null
        var calls = 0
        lateinit var dialog: ExpressionEditor
        lateinit var editor: EditText
        lateinit var keyboard: KeyboardView
        try {
            onUi {
                dialog = ExpressionEditor(activity, "", 0, 0) { text, _, _ ->
                    applied = text
                    calls++
                }
                dialog.show()
                editor = dialog.findViewById(R.id.source_editor)
                keyboard = find(dialog.window!!.decorView) { it is KeyboardView }.single() as KeyboardView
                require(!editor.showSoftInputOnFocus) { "The system keyboard would open" }
            }
            check("every key is an accessible button") {
                onUi {
                    val letters = (('a'..'z') + ('0'..'9')).map { targetContext.getString(R.string.insert_literal, it.toString()) }
                    val keys = keyDescriptions(keyboard)
                    for (letter in letters) require(letter in keys) { "Missing key: $letter" }
                }
            }
            check("typing with shift and symbols") {
                type(keyboard, "Use uppercase letters", "Type A", "Type x", "Symbols", "Type √", "Type π", "Letters", "Type p")
                onUi { require(editor.text.toString() == "Ax\\sqrt{\\pi p}") { editor.text.toString() } }
            }
            check("Shift leaves π alone") {
                onUi { editor.setText("") }
                type(keyboard, "Use uppercase letters", "Symbols", "Type π")
                onUi { require(editor.text.toString() == "\\pi ") { editor.text.toString() } }
                type(keyboard, "Letters")
            }
            check("backspace and selection") {
                onUi {
                    editor.setText("12345")
                    editor.setSelection(1, 4)
                }
                type(keyboard, "Symbols", "Type ÷", "Letters", "Backspace")
                onUi { require(editor.text.toString() == "15" && editor.selectionStart == 1) { editor.text.toString() } }
            }
            check("a typed command is deleted whole") {
                onUi { editor.setText("2") ; editor.setSelection(1) }
                type(keyboard, "Symbols", "Type Σ", "Backspace", "Letters")
                onUi { require(editor.text.toString() == "2") { editor.text.toString() } }
            }
            check("hardware keyboard types and applies") {
                onUi {
                    editor.setText("")
                    for (code in listOf(KeyEvent.KEYCODE_L, KeyEvent.KEYCODE_N, KeyEvent.KEYCODE_LEFT_BRACKET)) {
                        editor.dispatchKeyEvent(KeyEvent(KeyEvent.ACTION_DOWN, code))
                        editor.dispatchKeyEvent(KeyEvent(KeyEvent.ACTION_UP, code))
                    }
                    require(editor.text.toString() == "ln[") { editor.text.toString() }
                    require(dialog.isShowing) { "A typed key closed the editor" }
                    editor.setText("\\log_{2}(8)")
                    editor.dispatchKeyEvent(KeyEvent(KeyEvent.ACTION_DOWN, KeyEvent.KEYCODE_ENTER))
                    editor.dispatchKeyEvent(KeyEvent(KeyEvent.ACTION_UP, KeyEvent.KEYCODE_ENTER))
                }
                require(calls == 1 && applied == "\\log_{2}(8)") { "Enter did not apply: $applied" }
                require(NativeCalculator.calculate(applied!!, false).text == "3")
            }
            check("draft survives recreation") {
                onUi {
                    dialog = ExpressionEditor(activity, "2^", 2, 2) { _, _, _ -> calls++ }
                    dialog.show()
                    editor = dialog.findViewById(R.id.source_editor)
                    val state = dialog.onSaveInstanceState()
                    editor.setText("discard")
                    dialog.onRestoreInstanceState(state)
                    require(editor.text.toString() == "2^" && editor.selectionStart == 2)
                }
            }
            check("cancel keeps the expression") {
                press(dialog.window!!.decorView, "Cancel")
                require(calls == 1) { "Cancel applied the draft" }
            }
        } finally {
            onUi {
                dialog.dismiss()
                activity.finish()
            }
        }
    }

    private fun keyDescriptions(keyboard: KeyboardView): List<String> {
        val provider = keyboard.accessibilityNodeProvider
        return generateSequence(0) { it + 1 }
            .map { provider.createAccessibilityNodeInfo(it) }
            .takeWhile { it != null }
            .map { it!!.contentDescription.toString() }
            .toList()
    }

    private fun type(keyboard: KeyboardView, vararg descriptions: String) = onUi {
        for (description in descriptions) {
            val index = keyDescriptions(keyboard).indexOf(description)
            require(index >= 0) { "Missing key: $description" }
            keyboard.accessibilityNodeProvider.performAction(index, AccessibilityNodeInfo.ACTION_CLICK, null)
        }
    }

    private fun find(root: View, predicate: (View) -> Boolean): List<View> {
        val result = ArrayList<View>()
        if (predicate(root)) result += root
        if (root is ViewGroup) for (i in 0 until root.childCount) result += find(root.getChildAt(i), predicate)
        return result
    }

    private fun press(root: View, vararg descriptions: String) = onUi {
        for (description in descriptions) {
            val match = find(root) { it.contentDescription?.toString() == description && it.isShown }.firstOrNull()
            require(match != null && match.performClick()) { "Missing control: $description" }
        }
    }

    /** A null answer accepts any result, as long as there is one. */
    private fun waitForState(view: FormulaView, source: String, answer: String?): JSONObject {
        val deadline = SystemClock.uptimeMillis() + 15000
        while (SystemClock.uptimeMillis() < deadline) {
            val state = inspect(view)
            val result = state.optString("result")
            if (state.optString("source") == source && (if (answer == null) result.isNotEmpty() else result == answer)) {
                require(state.optInt("expressions") <= 1 && state.optInt("answers") == (if (result.isEmpty()) 0 else 1)) {
                    "Duplicate display: $state"
                }
                return state
            }
            pause(100)
        }
        error("Expected $source = $answer: ${inspect(view)}")
    }

    private fun inspect(view: FormulaView): JSONObject {
        val deadline = SystemClock.uptimeMillis() + 15000
        var ready = false
        while (!ready && SystemClock.uptimeMillis() < deadline) {
            ready = script(view, "typeof MathJax!=='undefined' && !!document.getElementById('formula')") == "true"
            if (!ready) pause(100)
        }
        require(ready) { "MathJax did not start" }
        val value = script(
            view,
            "JSON.stringify({source:document.getElementById('formula').dataset.source||''," +
                "result:document.getElementById('formula').dataset.result||''," +
                "answerFractions:document.querySelectorAll('#answer [data-mml-node=mfrac]').length," +
                "answerOpacity:document.getElementById('answer')?parseFloat(getComputedStyle(document.getElementById('answer')).opacity):0," +
                "answerLeft:document.getElementById('answer')?.getBoundingClientRect().left||0," +
                "answerRight:document.getElementById('answer')?.getBoundingClientRect().right||0," +
                "viewport:document.documentElement.clientWidth," +
                "expressions:document.querySelectorAll('#expression').length,answers:document.querySelectorAll('#answer').length," +
                "injected:window.pwned===1})",
        )
        return JSONObject(JSONTokener(value).nextValue() as String)
    }

    private fun script(view: FormulaView, code: String): String {
        val done = CountDownLatch(1)
        var result = ""
        onUi {
            view.web!!.evaluateJavascript(code) {
                result = it
                done.countDown()
            }
        }
        await(done)
        return result
    }

    private fun pause(millis: Long) {
        val tick = CountDownLatch(1)
        Handler(Looper.getMainLooper()).postDelayed(tick::countDown, millis)
        await(tick)
    }

    private fun await(latch: CountDownLatch) = require(latch.await(15, TimeUnit.SECONDS)) { "UI timed out" }

    private fun onUi(action: () -> Unit) {
        var failure: Throwable? = null
        runOnMainSync {
            try {
                action()
            } catch (error: Throwable) {
                failure = error
            }
        }
        failure?.let { throw AssertionError("UI step failed: $it", it) }
    }
}
