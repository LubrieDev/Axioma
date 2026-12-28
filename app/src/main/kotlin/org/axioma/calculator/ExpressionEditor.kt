// SPDX-License-Identifier: GPL-3.0-only
package org.axioma.calculator

import android.app.Activity
import android.app.Dialog
import android.os.Bundle
import android.text.InputFilter
import android.text.InputType
import android.util.TypedValue
import android.view.Gravity
import android.view.KeyEvent
import android.view.ViewGroup
import android.view.Window
import android.view.WindowManager
import android.widget.EditText
import android.widget.LinearLayout
import kotlin.math.abs

/**
 * Source editor for expressions and LaTeX with Tactus's keyboard. It never opens the
 * system keyboard, but a hardware keyboard types into the field directly.
 */
class ExpressionEditor(
    private val activity: Activity,
    source: String,
    start: Int,
    end: Int,
    /** What is wrong with the source, to keep the editor open and say it. */
    private val problem: (String) -> String? = { null },
    name: String = activity.getString(R.string.expression),
    private val onApply: (String, Int, Int) -> Unit,
) : Dialog(activity) {

    private val editor = EditText(activity)
    private val title = activity.label(name, 15f, R.color.text_dim).apply { maxLines = 4 }
    private val keyboard = KeyboardView(activity).apply { isHapticFeedbackEnabled = CalculatorSettings(activity).haptics }
    private var lastShift = 0L

    init {
        requestWindowFeature(Window.FEATURE_NO_TITLE)
        val content = LinearLayout(activity).apply {
            orientation = LinearLayout.VERTICAL
            background = activity.sheet(activity.getColor(R.color.keyboard_bg))
            clipChildren = false
            clipToPadding = false
        }

        val header = LinearLayout(activity).apply {
            gravity = Gravity.CENTER_VERTICAL
            setPadding(activity.px(16f), 0, activity.px(12f), 0)
        }
        header.addView(
            title,
            LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f),
        )
        header.addView(
            activity.button(R.string.cancel).apply { setOnClickListener { dismiss() } },
            LinearLayout.LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, activity.px(32f)),
        )
        header.addView(
            activity.button(R.string.apply, primary = true).apply {
                id = R.id.source_apply
                setOnClickListener { apply() }
            },
            LinearLayout.LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, activity.px(32f)).apply { marginStart = activity.px(8f) },
        )
        content.addView(header, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, activity.px(52f)))

        editor.apply {
            id = R.id.source_editor
            inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_FLAG_MULTI_LINE or InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS
            showSoftInputOnFocus = false
            typeface = activity.textFace
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 20f)
            setTextColor(activity.getColor(R.color.text))
            setHintTextColor(activity.getColor(R.color.text_faint))
            setHint(R.string.source_hint)
            contentDescription = name
            minLines = 1
            maxLines = 3
            gravity = Gravity.TOP or Gravity.START
            setPadding(activity.px(12f), activity.px(8f), activity.px(12f), activity.px(8f))
            background = activity.surface(activity.getColor(R.color.card_bg), 8f, activity.getColor(R.color.border))
            filters = arrayOf(InputFilter.LengthFilter(2048))
            setText(source)
            val first = start.coerceIn(0, source.length)
            setSelection(first, end.coerceIn(first, source.length))
            // A hardware Enter applies, as the keyboard's own Enter key does.
            setOnKeyListener { _, code, event ->
                if (code == KeyEvent.KEYCODE_ENTER || code == KeyEvent.KEYCODE_NUMPAD_ENTER) {
                    if (event.action == KeyEvent.ACTION_UP) apply()
                    true
                } else {
                    false
                }
            }
        }
        content.addView(
            editor,
            LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply {
                setMargins(activity.px(12f), 0, activity.px(12f), activity.px(6f))
            },
        )

        keyboard.setPadding(activity.px(4f), 0, activity.px(4f), activity.px(4f))
        keyboard.onKey = ::key
        keyboard.onCursorMove = ::moveCursor
        content.addView(keyboard, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT))
        content.setOnApplyWindowInsetsListener { view, insets ->
            val bars = insets.bars()
            view.setPadding(bars.left, 0, bars.right, bars.bottom)
            insets
        }
        setContentView(content)
    }

    override fun show() {
        super.show()
        window?.apply {
            setBackgroundDrawable(transparent())
            setGravity(Gravity.BOTTOM)
            setLayout(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT)
            setDimAmount(0.35f)
            addFlags(WindowManager.LayoutParams.FLAG_DIM_BEHIND)
            setSoftInputMode(WindowManager.LayoutParams.SOFT_INPUT_STATE_ALWAYS_HIDDEN or WindowManager.LayoutParams.SOFT_INPUT_ADJUST_NOTHING)
        }
        editor.requestFocus()
    }

    private fun apply() {
        problem(editor.text.toString())?.let {
            title.text = it
            title.setTextColor(activity.getColor(R.color.error_text))
            title.announceForAccessibility(it)
            return
        }
        onApply(editor.text.toString(), editor.selectionStart, editor.selectionEnd)
        dismiss()
    }

    private fun key(def: KeyDef) {
        when (val code = def.code) {
            is KeyCode.Text -> {
                insert(keyboard.caseFor(code.value))
                if (keyboard.shiftState == ShiftState.ONCE) keyboard.shiftState = ShiftState.OFF
            }
            KeyCode.Space -> insert(" ")
            KeyCode.Backspace -> delete()
            KeyCode.Enter -> apply()
            KeyCode.Shift -> {
                val now = System.currentTimeMillis()
                keyboard.shiftState = when {
                    keyboard.shiftState == ShiftState.LOCKED -> ShiftState.OFF
                    now - lastShift < DOUBLE_TAP_MS -> ShiftState.LOCKED
                    keyboard.shiftState == ShiftState.ONCE -> ShiftState.OFF
                    else -> ShiftState.ONCE
                }
                lastShift = now
            }
            KeyCode.ToSymbols -> keyboard.layout = KeyboardLayouts.symbols
            KeyCode.ToLetters -> keyboard.layout = KeyboardLayouts.letters
        }
    }

    private fun selection(): Pair<Int, Int> {
        val start = editor.selectionStart.coerceAtLeast(0)
        return start to editor.selectionEnd.coerceAtLeast(start)
    }

    private fun insert(value: String) {
        val (start, end) = selection()
        val typed = CalculatorInput.typed(value)
        editor.text.replace(start, end, typed.text)
        editor.setSelection((start + typed.cursor).coerceAtMost(editor.length()))
    }

    private fun delete() {
        var (start, end) = selection()
        if (start == end && start > 0) {
            val command = CalculatorInput.untyped(editor.text.substring(0, start), editor.text.substring(start))
            end += command?.second ?: 0
            start = command?.let { start - it.first } ?: Character.offsetByCodePoints(editor.text, start, -1)
        }
        editor.text.delete(start, end)
        editor.setSelection(start)
    }

    private fun moveCursor(steps: Int) {
        val (start, end) = selection()
        var position = if (steps > 0) end else start
        repeat(abs(steps)) {
            if (steps > 0 && position < editor.length()) position = Character.offsetByCodePoints(editor.text, position, 1)
            if (steps < 0 && position > 0) position = Character.offsetByCodePoints(editor.text, position, -1)
        }
        editor.setSelection(position)
    }

    override fun onSaveInstanceState(): Bundle = super.onSaveInstanceState().apply {
        putString("source", editor.text.toString())
        putInt("start", editor.selectionStart)
        putInt("end", editor.selectionEnd)
        putBoolean("symbols", keyboard.layout === KeyboardLayouts.symbols)
        putString("shift", keyboard.shiftState.name)
    }

    override fun onRestoreInstanceState(state: Bundle) {
        super.onRestoreInstanceState(state)
        editor.setText(state.getString("source", ""))
        val start = state.getInt("start").coerceIn(0, editor.length())
        editor.setSelection(start, state.getInt("end").coerceIn(start, editor.length()))
        keyboard.layout = if (state.getBoolean("symbols")) KeyboardLayouts.symbols else KeyboardLayouts.letters
        keyboard.shiftState = ShiftState.valueOf(state.getString("shift", ShiftState.OFF.name))
    }

    private companion object {
        const val DOUBLE_TAP_MS = 300L
    }
}
