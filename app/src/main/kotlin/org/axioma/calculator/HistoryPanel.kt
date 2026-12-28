// SPDX-License-Identifier: GPL-3.0-only
package org.axioma.calculator

import android.annotation.SuppressLint
import android.content.Context
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.widget.FrameLayout
import android.widget.LinearLayout
import android.widget.ScrollView

/**
 * Past calculations in the place of the keypad, so that the display stays in view.
 * Choosing one evaluates it again.
 */
@SuppressLint("ViewConstructor")
class HistoryPanel(
    context: Context,
    entries: List<CalculationHistory.Entry>,
    glyphs: MathGlyphs,
    onChoose: (CalculationHistory.Entry) -> Unit,
    onClear: () -> Unit,
) : LinearLayout(context) {
    init {
        orientation = VERTICAL
        background = context.surface(context.getColor(R.color.card_bg), 12f, context.getColor(R.color.border))
        clipToOutline = true
        isClickable = true
        if (entries.isEmpty()) {
            gravity = Gravity.CENTER
            addView(
                context.glyph(R.drawable.ic_history).apply { alpha = 0.5f },
                LayoutParams(context.px(64f), context.px(56f)).apply { bottomMargin = context.px(12f) },
            )
            addView(context.label(context.getString(R.string.history_empty), 15f, R.color.text_dim).apply { gravity = Gravity.CENTER })
        } else {
            val list = LinearLayout(context).apply {
                orientation = VERTICAL
                setPadding(context.px(8f), context.px(8f), context.px(8f), context.px(8f))
            }
            entries.forEachIndexed { index, entry ->
                if (index > 0) {
                    list.addView(context.hairline(), LayoutParams(LayoutParams.MATCH_PARENT, 1).apply {
                        setMargins(context.px(12f), 0, context.px(12f), 0)
                    })
                }
                list.addView(row(entry, glyphs, onChoose))
            }
            addView(ScrollView(context).apply { addView(list) }, LayoutParams(LayoutParams.MATCH_PARENT, 0, 1f))
            addView(context.hairline(), LayoutParams(LayoutParams.MATCH_PARENT, 1))
            addView(
                context.button(R.string.clear_history).apply {
                    val side = context.px(18f)
                    val icon = context.getDrawable(R.drawable.ic_trash)?.mutate()?.apply {
                        setTint(context.getColor(R.color.text_dim))
                        setBounds(0, 0, side * 28 / 24, side)
                    }
                    setCompoundDrawablesRelative(icon, null, null, null)
                    compoundDrawablePadding = context.px(6f)
                    setOnClickListener { onClear() }
                },
                LayoutParams(LayoutParams.WRAP_CONTENT, context.px(36f)).apply {
                    gravity = Gravity.CENTER_HORIZONTAL
                    topMargin = context.px(8f)
                    bottomMargin = context.px(8f)
                },
            )
        }
    }

    private fun row(entry: CalculationHistory.Entry, glyphs: MathGlyphs, onChoose: (CalculationHistory.Entry) -> Unit): View {
        val expression = try {
            NativeCalculator.parse(entry.expression).latex
        } catch (_: IllegalArgumentException) {
            MathText.unfinished(entry.expression)
        }
        val relation = when {
            entry.result.isStatement -> ""
            entry.result.exactDisplay -> "="
            else -> "\\approx "
        }
        // A large exact value may already carry an approximation marker.
        val answer = entry.result.latex.replaceFirst(Regex("^\\\\approx\\s+"), "")
        // The first column of aligned is right-aligned and stays in display style, as the main display is.
        val tex = "\\begin{aligned}$expression&\\\\$relation$answer&\\end{aligned}"
        val description = entry.expression + (if (entry.result.isStatement) " → " else if (entry.result.exactDisplay) " = " else " ≈ ") + entry.result.text
        val row = FrameLayout(context).apply {
            setPadding(context.px(12f), context.px(8f), context.px(12f), context.px(8f))
            background = context.control(0, 8f)
            isClickable = true
            isFocusable = true
            contentDescription = description
            setOnClickListener { onChoose(entry) }
        }
        row.addView(
            MathView(context, glyphs, tex, description, context.getColor(R.color.text)).apply {
                setMathSize(20f)
                minimumHeight = context.px(80f)
                tallest = context.px(200f)
                importantForAccessibility = IMPORTANT_FOR_ACCESSIBILITY_NO
            },
            FrameLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT),
        )
        // Trigonometry depends on the angle unit; say which one the entry used.
        if (usesAngles(entry.expression)) {
            row.addView(context.label(context.getString(if (entry.degrees) R.string.degrees_short else R.string.radians_short), 12f, R.color.text_faint))
        }
        return row
    }

    companion object {
        private val ANGLES = Regex("(?:sin|cos|tan|cot|sec|csc)(?!h)|\\b(?:arg|polar)\\b")

        /** Whether the angle unit changes what an expression is worth. */
        fun usesAngles(expression: String) = ANGLES.containsMatchIn(expression)
    }
}
