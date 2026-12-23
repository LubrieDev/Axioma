// SPDX-License-Identifier: GPL-3.0-only
package org.axioma.calculator

import android.app.Activity
import android.content.Context
import android.os.Bundle
import android.view.Gravity
import android.view.ViewGroup
import android.widget.FrameLayout
import android.widget.LinearLayout

/** The graph of the expression on the display. Unfinished: see `BuildConfig.GRAPHING`. */
class GraphActivity : Activity() {
    private var formula: FormulaView? = null
    private var graph: GraphView? = null

    override fun attachBaseContext(base: Context) {
        super.attachBaseContext(base)
        Appearance.attach(this, base)
    }

    override fun onCreate(state: Bundle?) {
        super.onCreate(state)
        val source = intent.getStringExtra(SOURCE).orEmpty()
        val degrees = intent.getBooleanExtra(DEGREES, false)
        val curve = if (BuildConfig.GRAPHING) NativeCalculator.curve(source, degrees) else null
        if (curve == null) {
            finish()
            return
        }
        val root = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setOnApplyWindowInsetsListener { view, insets ->
                val bars = insets.bars()
                view.setPadding(bars.left, bars.top, bars.right, bars.bottom)
                insets
            }
        }
        val header = LinearLayout(this).apply {
            gravity = Gravity.CENTER_VERTICAL
            setPadding(px(12f), 0, px(12f), 0)
            addView(
                iconButton(R.drawable.ic_back, R.string.back).apply { setOnClickListener { finish() } },
                LinearLayout.LayoutParams(px(44f), px(44f)),
            )
            addView(
                label(getString(R.string.graph), 17f).apply { typeface = controlFace },
                LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f).apply { marginStart = px(4f) },
            )
            // Up here they cover no part of the curve.
            for ((icon, name, action) in listOf<Triple<Int, Int, (GraphView) -> Unit>>(
                Triple(R.drawable.ic_zoom_out, R.string.zoom_out) { it.zoom(2.0) },
                Triple(R.drawable.ic_zoom_in, R.string.zoom_in) { it.zoom(0.5) },
                Triple(R.drawable.ic_graph_reset, R.string.graph_reset) { it.reset() },
            )) {
                addView(
                    iconButton(icon, name).apply { setOnClickListener { graph?.let(action) } },
                    LinearLayout.LayoutParams(px(44f), px(44f)),
                )
            }
        }
        root.addView(header, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, px(52f)))

        val latex = NativeCalculator.parse(source).latex
        formula = FormulaView(this, getColor(R.color.text), 22f).apply {
            setCalculation(if ('=' in source) latex else "y=$latex", source, "", "", completed = false, diagnostic = false, spoken = "")
        }
        root.addView(
            formula,
            LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, if (formula?.web == null) ViewGroup.LayoutParams.WRAP_CONTENT else px(48f)).apply { setMargins(px(20f), 0, px(20f), px(8f)) },
        )

        val view = GraphView(this, curve, degrees && HistoryPanel.usesAngles(source)).apply {
            contentDescription = getString(R.string.graph_spoken, CalculatorInput.spoken(source))
            state?.getDoubleArray(VIEW)?.let(::restore)
        }
        graph = view
        val area = FrameLayout(this).apply {
            background = surface(getColor(R.color.card_bg), 12f, getColor(R.color.border))
            clipToOutline = true
            addView(view)
        }
        root.addView(area, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 0, 1f).apply { setMargins(px(16f), 0, px(16f), 0) })
        val reading = label(getString(R.string.graph_hint), 15f, R.color.text_dim).apply {
            gravity = Gravity.CENTER
            fontFeatureSettings = "tnum"
        }
        view.onRead = { reading.text = it ?: getString(R.string.graph_hint) }
        root.addView(reading, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, px(52f)))
        setContentView(root)
        root.requestApplyInsets()
    }

    override fun onSaveInstanceState(state: Bundle) {
        super.onSaveInstanceState(state)
        graph?.let { state.putDoubleArray(VIEW, it.save()) }
    }

    override fun onDestroy() {
        formula?.release()
        graph?.release()
        super.onDestroy()
    }

    companion object {
        const val SOURCE = "source"
        const val DEGREES = "degrees"
        private const val VIEW = "view"
    }
}
