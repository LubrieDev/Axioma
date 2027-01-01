// SPDX-License-Identifier: GPL-3.0-only
package org.axioma.calculator

import android.annotation.SuppressLint
import android.app.Activity
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.content.res.ColorStateList
import android.content.res.Configuration
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.text.Editable
import android.text.InputFilter
import android.text.TextWatcher
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.view.WindowManager
import android.widget.EditText
import android.widget.FrameLayout
import android.widget.ImageButton
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView
import android.widget.Toast
import android.window.OnBackInvokedCallback
import android.window.OnBackInvokedDispatcher
import org.axioma.engine.Notice

class MainActivity : Activity() {
    private val handler = Handler(Looper.getMainLooper())
    private val preview = Runnable { updatePreview() }
    private lateinit var input: EditText
    private lateinit var error: TextView
    private lateinit var note: TextView
    private lateinit var formulaView: FormulaView
    private lateinit var glyphs: MathGlyphs
    private lateinit var displayArea: ScrollView
    private lateinit var angleUnit: TextView
    private lateinit var body: LinearLayout
    private lateinit var keys: FrameLayout
    private lateinit var keypad: CalculatorKeypad
    private lateinit var modeButton: ImageButton
    private lateinit var historyButton: ImageButton
    private var historyPanel: HistoryPanel? = null

    /** An OnBackInvokedCallback, a type that only exists since Android 13. */
    private val closeHistory: Any? =
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) OnBackInvokedCallback { showHistory(false) } else null
    private lateinit var history: CalculationHistory
    private lateinit var settings: CalculatorSettings
    private var expressionEditor: ExpressionEditor? = null
    private var settingsSheet: SettingsSheet? = null
    private var stepsSheet: StepsSheet? = null
    private var lettersSheet: LettersSheet? = null
    private var last: CalculationResult? = null
    private var evaluationIssue: EvaluationException? = null
    private var degrees = false
    private var completed = false
    private var exactResults = true
    private var digits = 30

    /** What the letters are worth in the calculation on the screen: `2a→a` must not double again when it is redrawn. */
    private var stored: Map<String, String> = emptyMap()
    private var latex = ""
    private var resultText = ""
    private var finalResult = false
    private var job: EngineJob? = null

    /** What the calculation in progress is for, or null when none is awaited. */
    private var waiting: Purpose? = null

    private enum class Purpose { PREVIEW, ANSWER, RECORD }

    override fun attachBaseContext(base: Context) {
        super.attachBaseContext(base)
        Appearance.attach(this, base)
    }

    /**
     * The cover screen of a folding phone is nearly square: too narrow for display and
     * keys side by side, and too short for nine rows of keys.
     */
    private val small get() = resources.configuration.run { screenHeightDp < 480 && screenWidthDp < 480 }

    override fun onCreate(state: Bundle?) {
        setTheme(R.style.Theme_Axioma)
        super.onCreate(state)
        LaunchScreen.install(this, state)
        val landscape = !small && resources.configuration.orientation == Configuration.ORIENTATION_LANDSCAPE
        history = CalculationHistory(this)
        settings = CalculatorSettings(this)
        degrees = state?.getBoolean("degrees") ?: settings.degrees
        exactResults = settings.exactResults
        digits = settings.digits
        stored = settings.stored
        window.setSoftInputMode(
            WindowManager.LayoutParams.SOFT_INPUT_STATE_ALWAYS_HIDDEN,
        )

        val root = column()
        root.setOnApplyWindowInsetsListener { view, insets ->
            val bars = insets.bars()
            view.setPadding(bars.left, bars.top, bars.right, bars.bottom)
            insets
        }
        setContentView(root)
        root.requestApplyInsets()
        root.addView(header(), LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, px(52f)))

        body = LinearLayout(this).apply {
            orientation = if (landscape) LinearLayout.HORIZONTAL else LinearLayout.VERTICAL
            setPadding(px(16f), 0, px(16f), px(16f))
            clipToPadding = false
        }
        root.addView(body, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 0, 1f))
        body.addView(
            display(),
            if (landscape) LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.MATCH_PARENT, 1f)
            else LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 0, 1f).apply { marginEnd = -px(16f) },
        )
        keypad = CalculatorKeypad(this, landscape || small, ::key).apply {
            if (!landscape) displayReserve = px(if (small) 88f else 200f)
            onAngleToggle = { useDegrees(!degrees) }
            setDegrees(degrees)
            showPage(state?.getInt("function_page") ?: 0)
        }
        val keysHeight = if (landscape) ViewGroup.LayoutParams.MATCH_PARENT else ViewGroup.LayoutParams.WRAP_CONTENT
        // The keypad alone sets the size; the history panel fills the same space.
        keys = object : FrameLayout(this) {
            override fun onMeasure(widthSpec: Int, heightSpec: Int) {
                keypad.measure(widthSpec, heightSpec)
                super.onMeasure(widthSpec, View.MeasureSpec.makeMeasureSpec(keypad.measuredHeight, View.MeasureSpec.EXACTLY))
            }
        }.apply {
            addView(keypad, FrameLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT))
        }
        body.addView(
            keys,
            if (landscape) LinearLayout.LayoutParams(0, keysHeight, 1f)
            else LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, keysHeight),
        )
        showScientific(state?.getBoolean("scientific") ?: false, animate = false)
        applyDeviceSettings()

        input.addTextChangedListener(object : TextWatcher {
            override fun beforeTextChanged(text: CharSequence, start: Int, count: Int, after: Int) = Unit
            override fun onTextChanged(text: CharSequence, start: Int, before: Int, count: Int) {
                completed = false
                waiting = null
                last = null
                stored = settings.stored
                evaluationIssue = null
                latex = ""
                resultText = ""
                hideError()
                handler.removeCallbacks(preview)
                handler.postDelayed(preview, PREVIEW_DELAY_MS)
            }

            override fun afterTextChanged(text: Editable) = Unit
        })
        input.setText(state?.getString("expression", "") ?: "")
        input.setSelection(input.length())
        if (state?.getBoolean("completed") == true) {
            handler.removeCallbacks(preview)
            state.getBundle("stored")?.let { saved -> stored = saved.keySet().associateWith { saved.getString(it).orEmpty() } }
            calculate(record = false)
        }
        state?.getBundle("source_editor_state")?.let {
            editExpression()
            expressionEditor?.onRestoreInstanceState(it)
        }
        if (state?.getBoolean("settings_open") == true) showSettings()
        if (state?.getBoolean("history_open") == true) showHistory(true)
    }

    private fun header(): View = LinearLayout(this).apply {
        gravity = Gravity.CENTER_VERTICAL
        setPadding(px(12f), 0, px(12f), 0)
        val size = LinearLayout.LayoutParams(px(44f), px(44f))
        historyButton = iconButton(R.drawable.ic_history, R.string.history).apply {
            id = R.id.history_button
            setOnClickListener { showHistory(historyPanel == null) }
        }
        addView(historyButton, size)
        addView(View(context), LinearLayout.LayoutParams(0, 1, 1f))
        addView(
            iconButton(R.drawable.ic_keyboard, R.string.open_keyboard).apply {
                id = R.id.open_keyboard
                setOnClickListener { editExpression() }
            },
            LinearLayout.LayoutParams(size),
        )
        modeButton = iconButton(R.drawable.ic_scientific, R.string.show_scientific).apply {
            setOnClickListener {
                showHistory(false)
                showScientific(!keypad.scientific, animate = true)
            }
        }
        addView(modeButton, LinearLayout.LayoutParams(size))
        addView(
            iconButton(R.drawable.ic_more, R.string.more_options).apply { setOnClickListener { showOptions(this) } },
            LinearLayout.LayoutParams(size),
        )
    }

    private fun display(): ScrollView {
        displayArea = ScrollView(this).apply {
            isFillViewport = true
            // The scroll bar runs in the margin, clear of the formula.
            setPadding(0, 0, px(16f), 0)
            scrollBarStyle = View.SCROLLBARS_OUTSIDE_OVERLAY
        }
        val content = column().apply {
            setPadding(px(4f), 0, px(4f), px(if (small) 4f else 16f))
        }
        displayArea.addView(content, ViewGroup.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT))
        // The source holds the text and selection; only its typeset form is shown.
        input = EditText(this).apply {
            isSingleLine = true
            showSoftInputOnFocus = false
            filters = arrayOf(InputFilter.LengthFilter(2048))
        }
        formulaView = FormulaView(this, getColor(R.color.text), if (small) 21f else 38f).apply {
            id = R.id.formula_display
            onRendered = { revealResult() }
            onEdit = ::editExpression
        }
        glyphs = MathGlyphs(formulaView)
        angleUnit = label("", 13f, R.color.text_faint).apply { visibility = View.INVISIBLE }
        content.addView(angleUnit, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT))
        content.addView(formulaView, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, px(56f)))
        error = label("", 14f, R.color.error_text).apply {
            gravity = Gravity.END
            accessibilityLiveRegion = View.ACCESSIBILITY_LIVE_REGION_POLITE
            visibility = View.GONE
        }
        content.addView(error, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT))
        note = label("", 14f, R.color.text_dim).apply {
            gravity = Gravity.END
            visibility = View.GONE
        }
        content.addView(note, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT))
        // The formula fills the display, so that the expression keeps its place at
        // the top and the answer rests above the keypad.
        content.addOnLayoutChangeListener { _, _, _, _, _, _, _, _, _ ->
            val message = listOf(error, note).filter { it.visibility == View.VISIBLE }.sumOf { it.height }
            formulaView.setFrame(displayArea.height - content.paddingTop - content.paddingBottom - angleUnit.height - message)
        }
        return displayArea
    }

    private fun showScientific(show: Boolean, animate: Boolean) {
        keypad.showScientific(show, animate)
        val description = getString(if (show) R.string.hide_scientific else R.string.show_scientific)
        modeButton.setImageResource(if (show) R.drawable.ic_basic else R.drawable.ic_scientific)
        modeButton.contentDescription = description
        modeButton.tooltipText = description
        if (body.orientation == LinearLayout.HORIZONTAL) {
            keys.layoutParams = (keys.layoutParams as LinearLayout.LayoutParams).apply { weight = if (show) 1.8f else 1f }
        }
    }

    private fun key(key: String) {
        if (key == "=") return calculate()
        val source = input.text.toString()
        var start = input.selectionStart
        var end = input.selectionEnd
        if (start < 0) {
            start = source.length
            end = start
        }
        val result = last
        if (completed && result != null && result.continuation.isEmpty() && CalculatorInput.continues(key)) {
            Toast.makeText(this, R.string.continuation_limit, Toast.LENGTH_SHORT).show()
            return
        }
        val edit = CalculatorInput.edit(source, start, end, key, completed, result?.continuation)
        if (edit.text != source) input.setText(edit.text)
        input.setSelection(edit.cursor)
    }

    private fun updatePreview() {
        handler.removeCallbacks(preview)
        val source = input.text.toString()
        if (source.isEmpty()) {
            clearResult()
            return renderCurrent()
        }
        val formula = try {
            NativeCalculator.parse(source)
        } catch (_: IllegalArgumentException) {
            // An unfinished expression is expected while typing; errors show on equals.
            clearResult()
            return renderCurrent()
        }
        latex = formula.latex
        if (completed) return renderCurrent()
        evaluationIssue = null
        if (formula.numberLiteral) {
            last = null
            resultText = ""
            finalResult = false
            return renderCurrent()
        }
        evaluate(source, Purpose.PREVIEW)
    }

    /** Short calculations end here; long ones leave the screen free and finish in [settle]. */
    private fun evaluate(source: String, purpose: Purpose) {
        val current = job?.takeIf { it.answers(source, degrees, exactResults, digits, stored) } ?: run {
            job?.cancel()
            EngineJob(source, degrees, exactResults, digits, stored) { done ->
                if (done === job) done.await(0)?.let(::settle)
            }.also {
                job = it
                it.start()
            }
        }
        waiting = purpose
        val outcome = current.await(if (purpose == Purpose.PREVIEW) PREVIEW_WAIT_MS else ANSWER_WAIT_MS)
        if (outcome != null) return settle(outcome)
        last = null
        evaluationIssue = null
        resultText = ""
        hideError()
        renderCurrent()
    }

    private fun settle(outcome: Result<CalculationResult>) {
        val purpose = waiting ?: return
        waiting = null
        val final = purpose != Purpose.PREVIEW
        outcome.onSuccess { value ->
            last = value
            evaluationIssue = null
            completed = final
            hideError()
            if (purpose == Purpose.RECORD) store(value)
            showResult(value.text, final)
            if (purpose == Purpose.RECORD && settings.keepHistory) history.record(input.text.toString(), value, degrees)
        }.onFailure { failure ->
            completed = final && failure is EvaluationException
            when {
                failure is EvaluationException -> showIssue(failure, final)
                failure is SyntaxException && final -> showSyntax(failure)
                failure is IllegalArgumentException -> showResult("", false)
                else -> throw failure
            }
        }
    }

    private fun store(result: CalculationResult) {
        val letter = result.letter ?: return
        settings.stored += letter to result.value
        // The graph starts from the same value.
        result.precise.toDoubleOrNull()?.takeIf { it.isFinite() }?.let { settings.letters += letter to it }
    }

    private fun clearResult() {
        last = null
        evaluationIssue = null
        latex = ""
        resultText = ""
    }

    private fun calculate(record: Boolean = true) {
        handler.removeCallbacks(preview)
        val source = input.text.toString()
        if (source.isBlank()) return
        try {
            latex = NativeCalculator.parse(source).latex
        } catch (exception: SyntaxException) {
            return showSyntax(exception)
        } catch (issue: EvaluationException) {
            completed = true
            return showIssue(issue, true)
        }
        evaluationIssue = null
        if (record) stored = settings.stored
        evaluate(source, if (record) Purpose.RECORD else Purpose.ANSWER)
    }

    private fun showSyntax(exception: SyntaxException) {
        waiting = null
        completed = false
        last = null
        evaluationIssue = null
        resultText = ""
        error.text = exception.describe(this)
        error.visibility = View.VISIBLE
        renderCurrent()
        revealResult()
    }

    private fun hideError() {
        error.text = ""
        error.visibility = View.GONE
    }

    private fun showIssue(issue: EvaluationException, finalResult: Boolean) {
        last = null
        evaluationIssue = issue
        hideError()
        showResult(getString(issue.status.label), finalResult)
    }

    private fun showResult(value: String, finalResult: Boolean) {
        this.finalResult = finalResult
        resultText = value
        renderCurrent()
        revealResult()
    }

    private fun renderCurrent() {
        val source = input.text.toString()
        angleUnit.text = getString(if (degrees) R.string.degrees_short else R.string.radians_short)
        angleUnit.visibility = if (HistoryPanel.usesAngles(source)) View.VISIBLE else View.INVISIBLE
        val issue = evaluationIssue
        val result = last
        val remark = when {
            waiting == Purpose.ANSWER || waiting == Purpose.RECORD -> getString(R.string.calculating)
            result != null && finalResult && issue == null && resultText.isNotEmpty() -> remarks(result)
            else -> ""
        }
        note.text = remark
        note.visibility = if (remark.isEmpty()) View.GONE else View.VISIBLE
        val answer = when {
            issue != null -> "\\text{" + getString(issue.status.label) + "}"
            result != null && resultText.isNotEmpty() -> result.latex
            else -> ""
        }
        formulaView.setCalculation(
            latex.ifEmpty { NativeCalculator.draft(source) }, source, answer, resultText,
            finalResult, issue != null,
            getString(
                when {
                    issue != null -> R.string.result_spoken
                    result?.exactDisplay == true -> R.string.result_exact_spoken
                    else -> R.string.result_approximate_spoken
                },
                if (result?.notice == Notice.HOLDS || result?.notice == Notice.FAILS) getString(result.note()!!) else resultText,
            ),
        )
    }

    /** What to know about a result: its notice, the values it took from letters and the letter that keeps it. */
    private fun remarks(result: CalculationResult): String = buildList {
        result.note()?.let { add(getString(it)) }
        result.used.forEach { add("$it = ${LettersSheet.brief(stored[it].orEmpty())}") }
        // A calculation chosen from the history is only looked at: its letter may hold something else by now.
        result.letter?.takeIf { settings.stored[it] == result.value }?.let { add(getString(R.string.stored_in, it)) }
    }.joinToString(" · ")

    private fun revealResult() {
        displayArea.post {
            if (displayArea.childCount > 0) displayArea.scrollTo(0, displayArea.getChildAt(0).height)
        }
    }

    private fun useDegrees(value: Boolean) {
        if (degrees == value) return
        degrees = value
        keypad.setDegrees(value)
        settings.degrees = value
        hideError()
        // A finished result stays finished, so that the next digit starts anew.
        recalculate()
    }

    private fun recalculate() = if (completed || waiting == Purpose.ANSWER || waiting == Purpose.RECORD) {
        calculate(record = false)
    } else {
        updatePreview()
    }

    private fun showOptions(anchor: View) {
        val result = last
        OrdoMenu(this).show(
            anchor,
            listOf(
                OrdoMenu.Item(R.drawable.ic_edit, R.string.edit_expression) { editExpression() },
                OrdoMenu.Item(R.drawable.ic_copy, R.string.copy_expression, input.length() > 0) { copy(input.text.toString()) },
                OrdoMenu.Item(R.drawable.ic_latex, R.string.copy_latex, latex.isNotEmpty()) { copy(latex) },
                OrdoMenu.Item(R.drawable.ic_full_precision, R.string.copy_precise, result != null && result.precise.isNotEmpty()) { result?.let { copy(it.precise) } },
                OrdoMenu.Item(R.drawable.ic_equals, R.string.copy_exact, result != null && result.exact.isNotEmpty()) { result?.let { copy(it.exact) } },
                OrdoMenu.Item(R.drawable.ic_steps, R.string.steps, hasSteps()) { showSteps() },
                OrdoMenu.Item(R.drawable.ic_graph, R.string.graph, canGraph()) { showGraph() },
                OrdoMenu.Item(R.drawable.ic_tag, R.string.stored_letters) { showLetters() },
                OrdoMenu.Item(R.drawable.ic_settings, R.string.settings) { showSettings() },
            ),
        )
    }

    /** With nothing written the graph opens where it was left; when in doubt, it says itself what it cannot draw. */
    private fun canGraph(): Boolean {
        val source = input.text.toString()
        val angle = degrees
        if (source.isBlank()) return true
        return EngineJob.within(150) { runCatching { NativeCalculator.curveParts(source, angle) }.isSuccess } ?: true
    }

    private fun hasSteps(): Boolean {
        val source = input.text.toString()
        val (angle, exact, places) = Triple(degrees, exactResults, digits)
        val values = stored
        if (source.isBlank()) return false
        return EngineJob.within(150) { runCatching { NativeCalculator.steps(source, angle, exact, places, values) }.isSuccess } ?: true
    }

    private fun showSteps() {
        if (stepsSheet?.isShowing == true) return
        stepsSheet = StepsSheet(this, glyphs, input.text.toString(), degrees, exactResults, digits, stored, ::copy).also { it.show() }
    }

    private fun showLetters() {
        if (lettersSheet?.isShowing == true) return
        lettersSheet = LettersSheet(this, glyphs, settings) {
            stored = settings.stored
            recalculate()
        }.also { it.show() }
    }

    private fun showGraph() = startActivity(
        Intent(this, GraphActivity::class.java)
            .putExtra(GraphActivity.SOURCE, input.text.toString())
            .putExtra(GraphActivity.DEGREES, degrees),
    )

    private fun showSettings() {
        if (settingsSheet?.isShowing == true) return
        val sheet = SettingsSheet(this, settings, ::applySettings)
        settingsSheet = sheet
        sheet.setOnDismissListener { if (settingsSheet === sheet) settingsSheet = null }
        sheet.show()
    }

    private fun applySettings() {
        applyDeviceSettings()
        val changed = exactResults != settings.exactResults || digits != settings.digits
        exactResults = settings.exactResults
        digits = settings.digits
        useDegrees(settings.degrees)
        if (!changed) return
        handler.removeCallbacks(preview)
        recalculate()
    }

    private fun applyDeviceSettings() {
        keypad.setHaptics(settings.haptics)
        val flag = WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON
        window.setFlags(if (settings.keepScreenOn) flag else 0, flag)
    }

    private fun showHistory(show: Boolean) {
        if (show == (historyPanel != null)) return
        interceptBack(show)
        historyPanel?.let(keys::removeView)
        historyPanel = null
        if (show) {
            val panel = HistoryPanel(this, history.entries(), glyphs, onChoose = { entry ->
                degrees = entry.degrees
                settings.degrees = degrees
                keypad.setDegrees(degrees)
                input.setText(entry.expression)
                input.setSelection(input.length())
                calculate(record = false)
                showHistory(false)
            }, onClear = {
                history.clear()
                showHistory(false)
            })
            keys.addView(panel, FrameLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT))
            historyPanel = panel
        }
        keypad.visibility = if (show) View.INVISIBLE else View.VISIBLE
        val description = getString(if (show) R.string.close_history else R.string.history)
        historyButton.contentDescription = description
        historyButton.tooltipText = description
        // Open, the button is an active state: the accent tint, as Ordo marks what is on.
        historyButton.background = control(if (show) getColor(R.color.accent_tint) else 0, 8f)
        historyButton.imageTintList = ColorStateList.valueOf(getColor(if (show) R.color.accent_text else R.color.text_dim))
    }

    /** Back closes the history first; without it, the system's own back stays in place. */
    private fun interceptBack(enabled: Boolean) {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU) return
        val callback = closeHistory as OnBackInvokedCallback
        if (enabled) onBackInvokedDispatcher.registerOnBackInvokedCallback(OnBackInvokedDispatcher.PRIORITY_DEFAULT, callback)
        else onBackInvokedDispatcher.unregisterOnBackInvokedCallback(callback)
    }

    // Android 15 and earlier still call this instead of the callback.
    @Suppress("OVERRIDE_DEPRECATION", "DEPRECATION")
    @SuppressLint("GestureBackNavigation")
    override fun onBackPressed() = if (historyPanel != null) showHistory(false) else super.onBackPressed()

    private fun editExpression() {
        if (expressionEditor?.isShowing == true) return
        val (latex, from, to) = CalculatorInput.asLatex(input.text.toString(), input.selectionStart, input.selectionEnd)
        val editor = ExpressionEditor(this, latex, from, to) { source, start, end ->
            input.setText(source)
            input.setSelection(start, end)
        }
        expressionEditor = editor
        editor.setOnDismissListener { if (expressionEditor === editor) expressionEditor = null }
        editor.show()
    }

    private fun copy(value: String) {
        getSystemService(ClipboardManager::class.java)?.let {
            it.setPrimaryClip(ClipData.newPlainText("Axioma", value))
            Toast.makeText(this, R.string.copied, Toast.LENGTH_SHORT).show()
        }
    }

    override fun onSaveInstanceState(state: Bundle) {
        super.onSaveInstanceState(state)
        state.putString("expression", input.text.toString())
        state.putBoolean("degrees", degrees)
        state.putBoolean("completed", completed || waiting == Purpose.ANSWER || waiting == Purpose.RECORD)
        state.putBundle("stored", Bundle().apply { stored.forEach(::putString) })
        state.putBoolean("scientific", keypad.scientific)
        state.putInt("function_page", keypad.page)
        state.putBoolean("history_open", historyPanel != null)
        state.putBoolean("settings_open", settingsSheet?.isShowing == true)
        expressionEditor?.takeIf { it.isShowing }?.let { state.putBundle("source_editor_state", it.onSaveInstanceState()) }
    }

    override fun onDestroy() {
        expressionEditor?.dismiss()
        settingsSheet?.dismiss()
        stepsSheet?.dismiss()
        lettersSheet?.dismiss()
        handler.removeCallbacks(preview)
        waiting = null
        job?.cancel()
        formulaView.release()
        super.onDestroy()
    }

    private fun column() = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL }

    private companion object {
        const val PREVIEW_DELAY_MS = 90L

        // Most calculations take less, and then nothing flickers in between.
        const val PREVIEW_WAIT_MS = 30L
        const val ANSWER_WAIT_MS = 100L
    }
}
