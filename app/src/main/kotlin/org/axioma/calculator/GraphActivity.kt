// SPDX-License-Identifier: GPL-3.0-only
package org.axioma.calculator

import android.app.Activity
import android.content.Context
import android.content.res.ColorStateList
import android.content.res.Configuration
import android.os.Bundle
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.widget.FrameLayout
import android.widget.ImageButton
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView
import java.math.BigDecimal
import org.axioma.engine.Curve

/** The plane with its list of curves: what the display holds, or what was drawn last. */
class GraphActivity : Activity() {
    /** [letters] are those that take a value; [drawn] is false when theirs leave nothing to draw. */
    private class Entry(val source: String, val letters: List<String>, var curve: Curve, val color: Int) {
        var visible = true
        var drawn = true
    }

    private val entries = ArrayList<Entry>()
    private val worth = HashMap<String, Double>()
    private var rebuilding = false
    private var outdated = false
    private val settings by lazy { CalculatorSettings(this) }
    private var degrees = false
    private var angular = false
    private var table = false
    private var editor: ExpressionEditor? = null

    private lateinit var renderer: FormulaView
    private lateinit var glyphs: MathGlyphs
    private lateinit var area: FrameLayout
    private lateinit var graph: GraphView
    private lateinit var values: ValuesTable
    private lateinit var noValues: TextView
    private lateinit var reading: TextView
    private lateinit var tableButton: ImageButton
    private lateinit var list: LinearLayout
    private lateinit var listScroll: ScrollView
    private var landscape = false

    override fun attachBaseContext(base: Context) {
        super.attachBaseContext(base)
        Appearance.attach(this, base)
    }

    override fun onCreate(state: Bundle?) {
        super.onCreate(state)
        degrees = intent.getBooleanExtra(DEGREES, settings.degrees)
        landscape = resources.configuration.orientation == Configuration.ORIENTATION_LANDSCAPE
        val hidden = state?.getIntegerArrayList(HIDDEN).orEmpty()
        val given = intent.getStringExtra(SOURCE).orEmpty()
        worth += settings.letters
        val sources = state?.getStringArrayList(SOURCES) ?: if (given.isBlank()) settings.curves else parts(given)
        for (source in sources.take(COLORS.size)) add(source)
        entries.forEachIndexed { i, entry -> entry.visible = i !in hidden }
        table = state?.getBoolean(TABLE) ?: false

        renderer = FormulaView(this, getColor(R.color.text), 20f).apply { importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_NO_HIDE_DESCENDANTS }
        glyphs = MathGlyphs(renderer)
        setContentView(content())
        createViews(state?.getDoubleArray(VIEW), state?.getInt(STEP))
        update()
    }

    private fun content(): View {
        val root = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setOnApplyWindowInsetsListener { view, insets ->
                val bars = insets.bars()
                view.setPadding(bars.left, bars.top, bars.right, bars.bottom)
                insets
            }
        }
        root.addView(header(), LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, px(52f)))
        area = FrameLayout(this).apply {
            background = surface(getColor(R.color.card_bg), 12f, getColor(R.color.border))
            clipToOutline = true
        }
        noValues = label(getString(R.string.table_empty), 15f, R.color.text_dim).apply { gravity = Gravity.CENTER }
        reading = label("", 15f, R.color.text_dim).apply {
            gravity = Gravity.CENTER
            fontFeatureSettings = "tnum"
        }
        list = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL }
        listScroll = ScrollView(this).apply { addView(list) }
        val match = ViewGroup.LayoutParams.MATCH_PARENT
        val plane = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            addView(area, LinearLayout.LayoutParams(match, 0, 1f))
            addView(reading, LinearLayout.LayoutParams(match, px(44f)))
        }
        val body = LinearLayout(this).apply { orientation = if (landscape) LinearLayout.HORIZONTAL else LinearLayout.VERTICAL }
        body.addView(
            plane,
            if (landscape) LinearLayout.LayoutParams(0, match, 1f).apply { marginStart = px(16f) }
            else LinearLayout.LayoutParams(match, 0, 1f).apply { setMargins(px(16f), 0, px(16f), 0) },
        )
        body.addView(listScroll, LinearLayout.LayoutParams(if (landscape) px(288f) else match, if (landscape) match else 0))
        // The page that typesets the formulas has to be on screen to work.
        root.addView(
            FrameLayout(this).apply {
                addView(body, FrameLayout.LayoutParams(match, match))
                addView(renderer, 0, FrameLayout.LayoutParams(match, px(1f)))
                renderer.alpha = 0f
            },
            LinearLayout.LayoutParams(match, 0, 1f),
        )
        return root
    }

    private fun header() = LinearLayout(this).apply {
        gravity = Gravity.CENTER_VERTICAL
        setPadding(px(12f), 0, px(12f), 0)
        fun button(icon: Int, name: Int, action: () -> Unit) = iconButton(icon, name).also {
            it.setOnClickListener { action() }
            addView(it, LinearLayout.LayoutParams(px(44f), px(44f)))
        }
        button(R.drawable.ic_back, R.string.back) { finish() }
        addView(
            label(getString(R.string.graph_title), 17f).apply { typeface = controlFace },
            LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f).apply { marginStart = px(4f) },
        )
        tableButton = button(R.drawable.ic_table, R.string.table_show) {
            table = !table
            update()
        }
        // Up here they cover no part of the curve.
        button(R.drawable.ic_zoom_out, R.string.zoom_out) { if (table) values.change(1) else graph.zoom(2.0) }
        button(R.drawable.ic_zoom_in, R.string.zoom_in) { if (table) values.change(-1) else graph.zoom(0.5) }
        button(R.drawable.ic_graph_reset, R.string.graph_reset) { if (table) values.reset() else graph.reset() }
    }

    private fun createViews(view: DoubleArray?, step: Int?) {
        angular = degrees && entries.any { HistoryPanel.usesAngles(it.source) }
        area.removeAllViews()
        graph = GraphView(this, angular).apply {
            plots = shown()
            view?.takeIf { it.size == 4 && it[2] > 0 && it[3] > 0 }?.let(::restore)
            onRead = { if (!table) reading.text = it ?: hint() }
        }
        values = ValuesTable(this, angular).apply {
            step?.let(::restore)
            onStep = { if (table) reading.text = getString(R.string.table_step, it) }
        }
        area.addView(graph)
        area.addView(values)
        area.addView(noValues)
    }

    private fun shown() = entries.filter { it.visible && it.drawn }.map { Plot(it.curve, it.color) }

    private fun hint() = getString(if (entries.isEmpty()) R.string.graph_empty else R.string.graph_hint)

    private fun update() {
        val functions = shown().filter { it.isFunction }
        graph.visibility = if (table) View.INVISIBLE else View.VISIBLE
        values.visibility = if (table && functions.isNotEmpty()) View.VISIBLE else View.INVISIBLE
        noValues.visibility = if (table && functions.isEmpty()) View.VISIBLE else View.INVISIBLE
        graph.contentDescription = getString(R.string.graph_spoken, entries.filter { it.visible }.joinToString { CalculatorInput.spoken(it.source) })
        if (table) values.show(functions)
        reading.text = if (table) getString(R.string.table_step, values.step) else hint()
        tableButton.isSelected = table
        tableButton.background = control(if (table) getColor(R.color.accent_tint) else 0, 8f)
        tableButton.imageTintList = ColorStateList.valueOf(getColor(if (table) R.color.accent_text else R.color.text_dim))
        fillList()
    }

    private fun fillList() {
        list.removeAllViews()
        list.setPadding(px(8f), 0, px(8f), px(8f))
        for (entry in entries) list.addView(row(entry), LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, px(ROW)))
        if (entries.size < COLORS.size) {
            list.addView(
                LinearLayout(this).apply {
                    gravity = Gravity.CENTER_VERTICAL
                    background = control(0, 8f)
                    contentDescription = getString(R.string.curve_add)
                    addView(glyph(R.drawable.ic_curve_add), LinearLayout.LayoutParams(px(44f), px(20f)))
                    addView(label(getString(R.string.curve_add), 15f, R.color.text_dim))
                    setOnClickListener { edit(null) }
                },
                LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, px(ROW)),
            )
        }
        for (letter in letters()) {
            val slider = LetterSlider(this, letter, worth[letter] ?: 1.0, { edit(letter) }) { value, done -> slide(letter, value, done) }
            list.addView(slider, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, px(ROW)))
        }
        if (landscape) return
        // The plane keeps most of the screen; a longer list scrolls.
        val rows = (list.childCount * ROW + 8).coerceAtMost(maxOf(ROW * 2, resources.configuration.screenHeightDp * 0.32f))
        listScroll.layoutParams = listScroll.layoutParams.apply { height = px(rows) }
    }

    private fun row(entry: Entry) = LinearLayout(this).apply {
        gravity = Gravity.CENTER_VERTICAL
        val spoken = CalculatorInput.spoken(entry.source)
        val color = getColor(entry.color)
        addView(
            ImageView(context).apply {
                setImageDrawable(surface(if (entry.visible) color else 0, 8f, color).apply { setSize(px(14f), px(14f)) })
                scaleType = ImageView.ScaleType.CENTER
                background = control(0, 8f)
                contentDescription = getString(if (entry.visible) R.string.curve_hide else R.string.curve_show, spoken)
                setOnClickListener {
                    entry.visible = !entry.visible
                    graph.plots = shown()
                    update()
                }
            },
            LinearLayout.LayoutParams(px(44f), px(44f)),
        )
        addView(
            MathView(context, glyphs, entry.curve.latex(), getString(R.string.curve_edit, spoken), getColor(if (entry.visible) R.color.text else R.color.text_faint), atStart = true, plain = entry.source).apply {
                setMathSize(18f)
                coverWait()
                setPadding(0, px(4f), 0, px(4f))
                background = control(0, 8f)
                setOnClickListener { edit(entry) }
            },
            LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.MATCH_PARENT, 1f),
        )
        addView(
            iconButton(R.drawable.ic_close, R.string.curve_remove).apply {
                contentDescription = getString(R.string.curve_remove, spoken)
                tooltipText = contentDescription
                setOnClickListener { replace(entry, emptyList()) }
            },
            LinearLayout.LayoutParams(px(44f), px(44f)),
        )
    }

    private fun letters() = entries.flatMap { it.letters }.distinct().sorted()

    private fun slide(letter: String, value: Double, done: Boolean) {
        worth[letter] = value
        graph.sliding = !done
        if (done) settings.letters = worth
        rebuild()
    }

    /** Traces again what depends on a letter. Values that arrive meanwhile wait, and only the last one counts. */
    private fun rebuild() {
        outdated = rebuilding
        if (rebuilding) return
        rebuilding = true
        val changing = entries.filter { it.letters.isNotEmpty() }
        val given = HashMap(worth)
        EngineJob.run({ changing.map { runCatching { NativeCalculator.curve(it.source, degrees, given) }.getOrNull() } }) { result ->
            rebuilding = false
            if (isDestroyed) return@run
            // The old curves may still be in use for the screen; they are freed when nothing holds them.
            changing.zip(result.getOrDefault(emptyList())) { entry, curve ->
                entry.drawn = curve != null
                if (curve != null) entry.curve = curve
            }
            graph.plots = shown()
            if (table) values.show(shown().filter { it.isFunction })
            if (outdated) rebuild()
        }
    }

    private fun edit(letter: String) {
        if (editor?.isShowing == true) return
        val text = plain(BigDecimal.valueOf(worth[letter] ?: 1.0)).replace('−', '-')
        val problem = { source: String -> if (number(source) == null) getString(R.string.letter_number) else null }
        editor = ExpressionEditor(this, text, 0, text.length, problem, getString(R.string.letter_value, letter)) { written, _, _ ->
            number(written)?.let {
                slide(letter, it, true)
                fillList()
            }
        }.also { it.show() }
    }

    private fun number(source: String): Double? = try {
        NativeCalculator.evaluate(source, degrees).precise.toDoubleOrNull()?.takeIf { it.isFinite() }
    } catch (_: IllegalArgumentException) {
        null
    }

    private fun edit(entry: Entry?) {
        if (editor?.isShowing == true) return
        val source = entry?.source.orEmpty()
        val (latex, start, end) = CalculatorInput.asLatex(source, source.length, source.length)
        editor = ExpressionEditor(this, latex, start, end, problem = { problem(it, entry) }) { text, _, _ ->
            replace(entry, if (text.isBlank()) emptyList() else parts(text))
        }.also { it.show() }
    }

    private fun problem(source: String, entry: Entry?): String? {
        if (source.isBlank()) return null
        val room = COLORS.size - entries.size + if (entry == null) 0 else 1
        return try {
            if (NativeCalculator.curveParts(source, degrees).size > room) getString(R.string.curve_limit, COLORS.size) else null
        } catch (issue: SyntaxException) {
            issue.describe(this)
        } catch (_: EvaluationException) {
            getString(R.string.curve_unsupported)
        }
    }

    private fun parts(source: String): List<String> = try {
        NativeCalculator.curveParts(source, degrees)
    } catch (_: IllegalArgumentException) {
        emptyList()
    }

    private fun add(source: String, at: Int = entries.size) {
        val color = COLORS.first { color -> entries.none { it.color == color } }
        try {
            val letters = NativeCalculator.lettersWithValues(source)
            val curve = try { NativeCalculator.curve(source, degrees, worth) } catch (_: EvaluationException) { null }
            entries.add(at, Entry(source, letters, curve ?: NativeCalculator.curve(source, degrees), color).apply { drawn = curve != null })
        } catch (_: IllegalArgumentException) {
            // Saved by a version that could draw it.
        }
    }

    /** Puts these curves where [entry] was, or at the end. */
    private fun replace(entry: Entry?, sources: List<String>) {
        val wasEmpty = entries.isEmpty()
        val at = if (entry == null) entries.size else entries.indexOf(entry)
        if (at < 0) return
        if (entry != null) entries.removeAt(at)
        sources.forEachIndexed { i, source -> add(source, at + i) }
        settings.curves = entries.map { it.source }
        if (angular != (degrees && entries.any { HistoryPanel.usesAngles(it.source) })) {
            graph.release()
            createViews(null, null)
        } else {
            graph.plots = shown()
            if (wasEmpty) graph.reset()
        }
        entry?.curve?.close()
        update()
    }

    override fun onSaveInstanceState(state: Bundle) {
        super.onSaveInstanceState(state)
        state.putDoubleArray(VIEW, graph.save())
        state.putStringArrayList(SOURCES, ArrayList(entries.map { it.source }))
        state.putIntegerArrayList(HIDDEN, ArrayList(entries.indices.filter { !entries[it].visible }))
        state.putBoolean(TABLE, table)
        state.putInt(STEP, values.save())
    }

    override fun onDestroy() {
        editor?.dismiss()
        graph.release()
        renderer.release()
        entries.forEach { it.curve.close() }
        super.onDestroy()
    }

    companion object {
        const val SOURCE = "source"
        const val DEGREES = "degrees"
        private const val VIEW = "view"
        private const val SOURCES = "sources"
        private const val HIDDEN = "hidden"
        private const val TABLE = "table"
        private const val STEP = "step"
        private const val ROW = 48f
        private val COLORS = listOf(R.color.accent, R.color.curve_2, R.color.curve_3, R.color.curve_4, R.color.curve_5, R.color.curve_6)
    }
}
