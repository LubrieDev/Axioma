// SPDX-License-Identifier: GPL-3.0-only
package org.axioma.calculator

import android.content.Context
import org.axioma.engine.Notice
import org.axioma.engine.SyntaxIssue

/** Engine results. Exact values and decimal approximations stay distinct strings. */
class CalculationResult(
    @JvmField val exact: String,
    @JvmField val precise: String,
    @JvmField val display: String,
    @JvmField val continuation: String,
    @JvmField val text: String,
    @JvmField val latex: String,
    @JvmField val exactDisplay: Boolean,
    @JvmField val notice: Notice = Notice.NONE,
    /** The letter of `5→a`, and the value to keep in it. */
    @JvmField val letter: String? = null,
    @JvmField val value: String = "",
    /** The letters read with a value kept before. */
    @JvmField val used: List<String> = emptyList(),
) {
    /** Solutions and truth values answer a question; they do not equal it. */
    val isStatement: Boolean get() = notice in STATEMENTS || STATEMENT.containsMatchIn(text)

    /** What to say next to the result, or null. */
    fun note(): Int? = when (notice) {
        Notice.NONE -> null
        Notice.QUADRATURE -> R.string.notice_quadrature
        Notice.SEARCHED -> R.string.notice_searched
        Notice.NO_SOLUTION -> R.string.notice_no_solution
        Notice.ALL_REALS -> R.string.notice_all_reals
        Notice.HOLDS -> R.string.notice_holds
        Notice.FAILS -> R.string.notice_fails
        Notice.CIRCLE -> R.string.notice_circle
        Notice.ELLIPSE -> R.string.notice_ellipse
        Notice.PARABOLA -> R.string.notice_parabola
        Notice.HYPERBOLA -> R.string.notice_hyperbola
        Notice.POINT -> R.string.notice_point
        Notice.LINES -> R.string.notice_lines
    }

    private companion object {
        val STATEMENTS = setOf(Notice.SEARCHED, Notice.NO_SOLUTION, Notice.ALL_REALS, Notice.HOLDS, Notice.FAILS)
        val STATEMENT = Regex("[=≠∈<>≤≥]")
    }
}

/** Decimal results stay text so they are never narrowed to a double. */
class Approximation(@JvmField val precise: String, @JvmField val display: String)

/** A bare number, possibly signed or bracketed, has nothing to calculate. */
class Formula(@JvmField val numberLiteral: Boolean, @JvmField val latex: String)

/** Source the engine cannot read. The message is the engine's English text; [describe] is for the screen. */
class SyntaxException(
    @JvmField val issue: SyntaxIssue,
    private val token: String,
    private val position: Int,
    message: String,
) : IllegalArgumentException(message) {
    fun describe(context: Context): String =
        context.getString(R.string.syntax_position, context.getString(label(), token), position + 1)

    private fun label() = when (issue) {
        SyntaxIssue.EMPTY -> R.string.syntax_empty
        SyntaxIssue.UNFINISHED -> R.string.syntax_unfinished
        SyntaxIssue.TOO_LONG -> R.string.syntax_too_long
        SyntaxIssue.TOO_MANY_NODES -> R.string.syntax_too_many_nodes
        SyntaxIssue.TOO_DEEP -> R.string.syntax_too_deep
        SyntaxIssue.REPEATED_DECIMAL_MARK -> R.string.syntax_repeated_decimal_mark
        SyntaxIssue.MISSING_EXPONENT -> R.string.syntax_missing_exponent
        SyntaxIssue.NUMBER_RANGE -> R.string.syntax_number_range
        SyntaxIssue.INCOMPLETE_COMMAND -> R.string.syntax_incomplete_command
        SyntaxIssue.APPROXIMATION_SIGN -> R.string.syntax_approximation_sign
        SyntaxIssue.UNSUPPORTED_COMMAND -> R.string.syntax_unsupported_command
        SyntaxIssue.UNSUPPORTED_NAME -> R.string.syntax_unsupported_name
        SyntaxIssue.UNSUPPORTED_SYMBOL -> R.string.syntax_unsupported_symbol
        SyntaxIssue.UPPERCASE_E -> R.string.syntax_uppercase_e
        SyntaxIssue.EXPECTED -> R.string.syntax_expected
        SyntaxIssue.UNEXPECTED -> R.string.syntax_unexpected
        SyntaxIssue.UNEXPECTED_ELEMENT -> R.string.syntax_unexpected_element
        SyntaxIssue.UNEXPECTED_SEMICOLON -> R.string.syntax_unexpected_semicolon
        SyntaxIssue.AXIS_LETTER -> R.string.syntax_axis_letter
        SyntaxIssue.MISSING_OPERATOR -> R.string.syntax_missing_operator
        SyntaxIssue.MISSING_OPERAND -> R.string.syntax_missing_operand
        SyntaxIssue.MISSING_BRACES -> R.string.syntax_missing_braces
        SyntaxIssue.MISSING_ARGUMENT -> R.string.syntax_missing_argument
        SyntaxIssue.ROOT_FORM -> R.string.syntax_root_form
        SyntaxIssue.ROOT_INDEX -> R.string.syntax_root_index
        SyntaxIssue.LOG_BASE -> R.string.syntax_log_base
        SyntaxIssue.REPEATED_LOG_BASE -> R.string.syntax_repeated_log_base
        SyntaxIssue.ARGUMENT_COUNT -> R.string.syntax_argument_count
        SyntaxIssue.MISSING_DIFFERENTIAL -> R.string.syntax_missing_differential
        SyntaxIssue.MATRIX_ROWS -> R.string.syntax_matrix_rows
    }
}

/** A mathematical diagnostic from the engine; syntax errors remain separate. */
class EvaluationException(code: String, detail: String) : IllegalArgumentException(detail) {
    enum class Status(val label: Int) {
        UNDEFINED(R.string.status_undefined),
        INDETERMINATE(R.string.status_indeterminate),
        NOT_REAL(R.string.status_not_real),
        OUT_OF_RANGE(R.string.status_out_of_range),
        DIVERGENT(R.string.status_divergent),
        UNSUPPORTED(R.string.status_unsupported),
        TOO_COMPLEX(R.string.status_too_complex),
    }

    @JvmField val status: Status = Status.valueOf(code)
}
