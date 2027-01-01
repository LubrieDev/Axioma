// SPDX-License-Identifier: GPL-3.0-only
package org.axioma.calculator

import android.app.Activity
import android.view.Gravity
import android.view.View
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.widget.HorizontalScrollView
import android.widget.LinearLayout
import org.axioma.engine.Rule
import org.axioma.engine.Step

/** How a result is reached: the rule used and what it leaves, line by line. */
class StepsSheet(
    private val activity: Activity,
    private val glyphs: MathGlyphs,
    source: String, degrees: Boolean, exact: Boolean, digits: Int, stored: Map<String, String>,
    copy: (String) -> Unit,
) : OrdoModal(activity, R.drawable.ic_copy, R.string.steps_copy) {
    init {
        title.setText(R.string.steps)
        message(R.string.calculating)
        EngineJob.run({ NativeCalculator.steps(source, degrees, exact, digits, stored) }) { result ->
            if (activity.isDestroyed) return@run
            val steps = result.getOrNull() ?: return@run message(R.string.steps_none)
            list(steps)
            start.setOnClickListener {
                copy(steps.joinToString("\n\n") { "${activity.getString(name(it.rule))}\n$$${it.latex}$$" })
            }
            start.visibility = View.VISIBLE
        }
    }

    private fun message(text: Int) = show(
        activity.label(activity.getString(text), 15f, R.color.text_dim).apply {
            gravity = Gravity.CENTER
            setPadding(activity.px(24f), activity.px(24f), activity.px(24f), activity.px(40f))
        },
    )

    private fun list(steps: List<Step>) = show(
        LinearLayout(activity).apply {
            orientation = LinearLayout.VERTICAL
            val edge = activity.px(16f)
            setPadding(edge, activity.px(8f), edge, edge)
            addView(
                LinearLayout(activity).apply {
                    orientation = LinearLayout.VERTICAL
                    background = activity.surface(activity.getColor(R.color.card_bg), 12f, activity.getColor(R.color.border))
                    clipToOutline = true
                    steps.forEachIndexed { i, step ->
                        if (i > 0) addView(activity.hairline(), LinearLayout.LayoutParams(MATCH_PARENT, 1))
                        addView(row(step), LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT))
                    }
                },
                LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT),
            )
        },
    )

    private fun row(step: Step) = LinearLayout(activity).apply {
        orientation = LinearLayout.VERTICAL
        val edge = activity.px(14f)
        val final = step.rule == Rule.RESULT || step.rule == Rule.GENERAL_SOLUTION || step.rule == Rule.INITIAL_CONDITIONS
        setPadding(0, activity.px(10f), 0, activity.px(12f))
        addView(
            activity.label(activity.getString(name(step.rule)), 13f, if (final) R.color.accent_text else R.color.text_dim).apply {
                if (final) typeface = activity.controlFace
                setPadding(edge, 0, edge, activity.px(6f))
            },
        )
        val spoken = PlainMath.of(activity.worded(step.latex))
        val formula = MathView(activity, glyphs, step.latex, spoken, activity.getColor(R.color.text), atStart = true).apply {
            setMathSize(18f)
            room = contentWidth - 2 * activity.px(16f) - 2 * edge
            coverWait()
        }
        addView(
            HorizontalScrollView(activity).apply {
                isHorizontalScrollBarEnabled = false
                isHorizontalFadingEdgeEnabled = true
                clipToPadding = false
                setPadding(edge, 0, edge, 0)
                addView(formula)
            },
            LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT),
        )
    }

    companion object {
        fun name(rule: Rule): Int = when (rule) {
            Rule.GIVEN -> R.string.rule_given
            Rule.RESULT -> R.string.rule_result
            Rule.NEXT_DERIVATIVE -> R.string.rule_next_derivative
            Rule.LINEARITY -> R.string.rule_linearity
            Rule.POWER_RULE -> R.string.rule_power_rule
            Rule.KNOWN_DERIVATIVE -> R.string.rule_known_derivative
            Rule.PRODUCT_RULE -> R.string.rule_product_rule
            Rule.QUOTIENT_RULE -> R.string.rule_quotient_rule
            Rule.CHAIN_RULE -> R.string.rule_chain_rule
            Rule.LOGARITHMIC_DERIVATIVE -> R.string.rule_logarithmic_derivative
            Rule.KNOWN_INTEGRAL -> R.string.rule_known_integral
            Rule.CHANGE_OF_VARIABLE -> R.string.rule_change_of_variable
            Rule.BY_PARTS -> R.string.rule_by_parts
            Rule.PARTIAL_FRACTIONS -> R.string.rule_partial_fractions
            Rule.ANTIDERIVATIVE -> R.string.rule_antiderivative
            Rule.BARROW -> R.string.rule_barrow
            Rule.SIMPLIFY -> R.string.rule_simplify
            Rule.DIRECT_SUBSTITUTION -> R.string.rule_direct_substitution
            Rule.INDETERMINATE -> R.string.rule_indeterminate
            Rule.L_HOPITAL -> R.string.rule_l_hopital
            Rule.VALUES_AT_POINT -> R.string.rule_values_at_point
            Rule.TERMS -> R.string.rule_terms
            Rule.STANDARD_FORM -> R.string.rule_standard_form
            Rule.ISOLATE -> R.string.rule_isolate
            Rule.INVERSE_FUNCTION -> R.string.rule_inverse_function
            Rule.COEFFICIENTS -> R.string.rule_coefficients
            Rule.DISCRIMINANT -> R.string.rule_discriminant
            Rule.QUADRATIC_FORMULA -> R.string.rule_quadratic_formula
            Rule.ZERO_PRODUCT -> R.string.rule_zero_product
            Rule.CRITICAL_POINTS -> R.string.rule_critical_points
            Rule.NOT_ALLOWED -> R.string.rule_not_allowed
            Rule.COMPLETE_SQUARE -> R.string.rule_complete_square
            Rule.AUGMENTED_MATRIX -> R.string.rule_augmented_matrix
            Rule.ROW_OPERATIONS -> R.string.rule_row_operations
            Rule.COFACTORS -> R.string.rule_cofactors
            Rule.CHARACTERISTIC_POLYNOMIAL -> R.string.rule_characteristic_polynomial
            Rule.DIVISION -> R.string.rule_division
            Rule.PRIME -> R.string.rule_prime
            Rule.RATIONAL_ROOT -> R.string.rule_rational_root
            Rule.MEAN -> R.string.rule_mean
            Rule.DEVIATIONS -> R.string.rule_deviations
            Rule.SUMS -> R.string.rule_sums
            Rule.NORMAL_EQUATIONS -> R.string.rule_normal_equations
            Rule.LINEARISE -> R.string.rule_linearise
            Rule.CENTRE -> R.string.rule_centre
            Rule.DIRECT_INTEGRATION -> R.string.rule_direct_integration
            Rule.LINEAR_EQUATION -> R.string.rule_linear_equation
            Rule.INTEGRATING_FACTOR -> R.string.rule_integrating_factor
            Rule.SEPARATE -> R.string.rule_separate
            Rule.CONSTANT_SOLUTIONS -> R.string.rule_constant_solutions
            Rule.BERNOULLI -> R.string.rule_bernoulli
            Rule.EXACT_EQUATION -> R.string.rule_exact_equation
            Rule.HOMOGENEOUS -> R.string.rule_homogeneous
            Rule.SUBSTITUTION -> R.string.rule_substitution
            Rule.CHARACTERISTIC_EQUATION -> R.string.rule_characteristic_equation
            Rule.HOMOGENEOUS_SOLUTION -> R.string.rule_homogeneous_solution
            Rule.PARTICULAR_SOLUTION -> R.string.rule_particular_solution
            Rule.GENERAL_SOLUTION -> R.string.rule_general_solution
            Rule.INITIAL_CONDITIONS -> R.string.rule_initial_conditions
            Rule.ANGLE_SUM -> R.string.rule_angle_sum
            Rule.COSINE_RULE -> R.string.rule_cosine_rule
            Rule.SINE_RULE -> R.string.rule_sine_rule
            Rule.AREA -> R.string.rule_area
            Rule.NO_TRIANGLE -> R.string.rule_no_triangle
            Rule.FORMULA -> R.string.rule_formula
            Rule.STANDARDISE -> R.string.rule_standardise
            Rule.NORMAL_CURVE -> R.string.rule_normal_curve
            Rule.CRITICAL_VALUE -> R.string.rule_critical_value
            Rule.FREEDOM -> R.string.rule_freedom
            Rule.STANDARD_ERROR -> R.string.rule_standard_error
            Rule.MARGIN -> R.string.rule_margin
            Rule.HYPOTHESIS -> R.string.rule_hypothesis
            Rule.STATISTIC -> R.string.rule_statistic
            Rule.P_VALUE -> R.string.rule_p_value
            Rule.IN_ORDER -> R.string.rule_in_order
            Rule.MEDIAN -> R.string.rule_median
            Rule.LOWER_HALF -> R.string.rule_lower_half
            Rule.UPPER_HALF -> R.string.rule_upper_half
            Rule.PARTIAL_DERIVATIVE -> R.string.rule_partial_derivative
            Rule.EIGENVECTORS -> R.string.rule_eigenvectors
            Rule.BOTH_SIDES -> R.string.rule_both_sides
            Rule.EACH_PIECE -> R.string.rule_each_piece
            Rule.CONTINUITY -> R.string.rule_continuity
            Rule.SLOPES_FROM_EACH_SIDE -> R.string.rule_slopes_from_each_side
            Rule.FROM_EACH_SIDE -> R.string.rule_from_each_side
            Rule.SPLIT_INTEGRAL -> R.string.rule_split_integral
            Rule.GRAM_SCHMIDT -> R.string.rule_gram_schmidt
            Rule.JORDAN_CHAINS -> R.string.rule_jordan_chains
            Rule.ELIMINATION -> R.string.rule_elimination
            Rule.LEAST_SQUARES -> R.string.rule_least_squares
        }
    }
}
