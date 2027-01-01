// SPDX-License-Identifier: GPL-3.0-only
package org.axioma.calculator

import android.app.Activity
import android.view.Gravity
import android.view.View
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.widget.HorizontalScrollView
import android.widget.LinearLayout

/** The values kept with `5→a`, to look them up and to free their letters. */
class LettersSheet(
    private val activity: Activity,
    private val glyphs: MathGlyphs,
    private val settings: CalculatorSettings,
    private val onChange: () -> Unit,
) : OrdoModal(activity, R.drawable.ic_trash, R.string.clear_letters) {
    init {
        title.setText(R.string.stored_letters)
        start.setOnClickListener { keep(emptyMap()) }
        list()
    }

    private fun keep(values: Map<String, String>) {
        settings.stored = values
        onChange()
        list()
    }

    private fun list() {
        val values = settings.stored
        start.visibility = if (values.isEmpty()) View.GONE else View.VISIBLE
        show(
            LinearLayout(activity).apply {
                orientation = LinearLayout.VERTICAL
                val edge = activity.px(16f)
                setPadding(edge, activity.px(8f), edge, edge)
                if (values.isNotEmpty()) addView(card(values), LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT))
                addView(
                    activity.label(activity.getString(R.string.stored_letters_help), 13f, R.color.text_dim).apply {
                        gravity = Gravity.CENTER
                        setLineSpacing(0f, 1.1f)
                        setPadding(edge, if (values.isEmpty()) activity.px(16f) else activity.px(12f), edge, activity.px(8f))
                    },
                )
            },
        )
    }

    private fun card(values: Map<String, String>) = LinearLayout(activity).apply {
        orientation = LinearLayout.VERTICAL
        background = activity.surface(activity.getColor(R.color.card_bg), 12f, activity.getColor(R.color.border))
        clipToOutline = true
        values.toSortedMap().forEach { (letter, value) ->
            if (childCount > 0) addView(activity.hairline(), LinearLayout.LayoutParams(MATCH_PARENT, 1))
            addView(row(letter, value), LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT))
        }
    }

    private fun row(letter: String, value: String) = LinearLayout(activity).apply {
        gravity = Gravity.CENTER_VERTICAL
        minimumHeight = activity.px(56f)
        val edge = activity.px(14f)
        setPadding(0, activity.px(6f), activity.px(8f), activity.px(6f))
        val tex = "${latex(letter)}=${latex(value)}"
        val formula = MathView(activity, glyphs, tex, "$letter = ${PlainMath.of(latex(value))}", activity.getColor(R.color.text), atStart = true).apply {
            setMathSize(20f)
            room = contentWidth - 2 * activity.px(16f) - 2 * edge - activity.px(48f)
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
            LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f),
        )
        addView(
            activity.iconButton(R.drawable.ic_trash, R.string.clear_letters).apply {
                contentDescription = activity.getString(R.string.clear_letter, letter)
                tooltipText = contentDescription
                setOnClickListener { keep(settings.stored - letter) }
            },
            LinearLayout.LayoutParams(activity.px(44f), activity.px(44f)),
        )
    }

    companion object {
        private const val BRIEF = 24

        private fun latex(source: String) = try {
            NativeCalculator.parse(source).latex
        } catch (_: IllegalArgumentException) {
            source
        }

        /** A value in one short line of plain text. */
        fun brief(value: String): String = PlainMath.of(latex(value)).let { if (it.length > BRIEF) it.take(BRIEF - 1) + "…" else it }
    }
}
