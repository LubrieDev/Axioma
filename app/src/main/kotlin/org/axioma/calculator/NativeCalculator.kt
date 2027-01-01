// SPDX-License-Identifier: GPL-3.0-only
package org.axioma.calculator

import android.os.Build
import org.axioma.engine.AngleUnit
import org.axioma.engine.Curve
import org.axioma.engine.EngineException
import org.axioma.engine.InternalException
import org.axioma.engine.ResultFormat
import org.axioma.engine.Step
import org.axioma.engine.curveParts
import org.axioma.engine.engineVersion
import org.axioma.engine.calculate as engineCalculate
import org.axioma.engine.draft as engineDraft
import org.axioma.engine.lettersWithValues as engineLetters
import org.axioma.engine.parse as engineParse
import org.axioma.engine.steps as engineSteps
import java.lang.ref.Reference

/**
 * Java-facing adapter over the Rust engine. Syntax errors surface as
 * [SyntaxException]; mathematical
 * diagnostics as [EvaluationException], which the UI labels.
 */
object NativeCalculator {
    @JvmStatic
    val version: String by lazy { engineVersion() }

    @JvmStatic
    fun parse(source: String): Formula = engine { engineParse(source).let { Formula(it.numberLiteral, it.latex) } }

    /** LaTeX for input still being typed: missing operands show as boxes. */
    fun draft(source: String): String =
        if (source.isBlank()) "0" else engine { engineDraft(source) } ?: MathText.unfinished(source)

    /** [stored] says what is kept in each letter. The result format changes the presentation; the continuation stays exact in both. */
    @JvmStatic
    fun calculateMode(source: String, degrees: Boolean, exact: Boolean, digits: Int = 30, stored: Map<String, String> = emptyMap()): CalculationResult = engine {
        val c = engineCalculate(source, angle(degrees), format(exact), digits.toUInt(), stored)
        CalculationResult(c.exact, c.precise, c.display, c.continuation, c.text, c.latex, c.exactDisplay, c.notice, c.letter, c.value, c.used)
    }

    /** How the result is reached. */
    fun steps(source: String, degrees: Boolean, exact: Boolean, digits: Int, stored: Map<String, String> = emptyMap()): List<Step> = engine {
        engineSteps(source, angle(degrees), format(exact), digits.toUInt(), stored)
    }

    /** What to draw for a function, an equation or an inequality in x and y; [values] says what other letters are worth. */
    fun curve(source: String, degrees: Boolean, values: Map<String, Double> = emptyMap()): Curve = engine { Curve(source, angle(degrees), values) }

    fun lettersWithValues(source: String): List<String> = engine { engineLetters(source) }

    /** The curves an input stands for: a system has several. */
    fun curveParts(source: String, degrees: Boolean): List<String> = engine { curveParts(source, angle(degrees)) }

    private fun format(exact: Boolean) = if (exact) ResultFormat.EXACT else ResultFormat.NUMERICAL

    private fun angle(degrees: Boolean) = if (degrees) AngleUnit.DEGREES else AngleUnit.RADIANS

    @JvmStatic
    fun calculate(source: String, degrees: Boolean): CalculationResult = calculateMode(source, degrees, true)

    @JvmStatic
    fun evaluate(source: String, degrees: Boolean): Approximation =
        calculateMode(source, degrees, false).let { Approximation(it.precise, it.display) }

    /** The reduced integer or fraction, or null when the exact value is not rational. */
    @JvmStatic
    fun evaluateExact(source: String): String? =
        calculateMode(source, false, true).exact.takeIf { RATIONAL.matches(it) }

    private val RATIONAL = Regex("-?\\d+(/\\d+)?")

    private inline fun <T> engine(block: () -> T): T = try {
        block()
    } catch (error: EngineException) {
        throw when (error) {
            is EngineException.Syntax -> SyntaxException(error.issue, error.token, error.position.toInt(), error.detail)
            is EngineException.Undefined -> EvaluationException("UNDEFINED", "")
            is EngineException.Indeterminate -> EvaluationException("INDETERMINATE", "")
            is EngineException.NotReal -> EvaluationException("NOT_REAL", "")
            is EngineException.OutOfRange -> EvaluationException("OUT_OF_RANGE", "")
            is EngineException.Divergent -> EvaluationException("DIVERGENT", "")
            is EngineException.NotSupported -> EvaluationException("UNSUPPORTED", "")
            is EngineException.ResourceLimit -> EvaluationException("TOO_COMPLEX", "")
        }
    } catch (error: InternalException) {
        // A defect in the engine must not close the app.
        throw EvaluationException("UNSUPPORTED", error.message.orEmpty())
    }
}

/** Stands in for `Reference.reachabilityFence` in the generated bindings; holding the lock has the same effect. */
fun keepReachable(value: Any) {
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) Reference.reachabilityFence(value) else synchronized(value) {}
}
