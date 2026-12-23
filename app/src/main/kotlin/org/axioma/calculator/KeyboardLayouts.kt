// SPDX-License-Identifier: GPL-3.0-only
package org.axioma.calculator

/** What a key does. Adapted from Tactus, without its languages and touch model. */
sealed interface KeyCode {
    data class Text(val value: String) : KeyCode
    data object Shift : KeyCode
    data object Backspace : KeyCode
    data object Space : KeyCode
    data object Enter : KeyCode
    data object ToSymbols : KeyCode
    data object ToLetters : KeyCode
}

class KeyDef(val code: KeyCode, val label: String, val weight: Float = 1f, val more: List<String> = emptyList()) {
    val isFunction: Boolean get() = code !is KeyCode.Text && code != KeyCode.Space
}

typealias KeyboardLayout = List<List<KeyDef>>

/** Layers for typing expressions and LaTeX: letters, and the symbols mathematics needs. */
object KeyboardLayouts {
    private fun text(value: String, vararg more: String) = KeyDef(KeyCode.Text(value), value, more = more.toList())
    private fun row(values: String) = values.map { text(it.toString()) }
    private val digits = row("1234567890")

    val letters: KeyboardLayout = listOf(
        digits,
        "qwertyuiop".map { if (it == 'p') text("p", "π") else text(it.toString()) },
        row("asdfghjkl"),
        listOf(KeyDef(KeyCode.Shift, "", 1.5f)) + row("zxcvbnm") + KeyDef(KeyCode.Backspace, "", 1.5f),
        listOf(
            KeyDef(KeyCode.ToSymbols, "√π", 1.5f),
            text("(", "[", "{"),
            KeyDef(KeyCode.Space, "", 4f),
            text(")", "]", "}"),
            text(".", ",", ";"),
            KeyDef(KeyCode.Enter, "", 1.5f),
        ),
    )

    val symbols: KeyboardLayout = listOf(
        digits,
        listOf(
            text("+"), text("−", "-"), text("×", "·", "*"), text("÷", "/"), text("=", "≠", "≤", "≥", "→"),
            text("^"), text("√", "∛", "∜"), text("π"), text("!", "°"), text("%"),
        ),
        listOf(text("("), text(")"), text("["), text("]"), text("{"), text("}"), text("|"), text("\\"), text("_", "~")),
        listOf(text(";"), text("<", "≤"), text(">", "≥"), text("∞"), text("∫"), text("Σ"), text(","), text("&", "$", "#")) +
            KeyDef(KeyCode.Backspace, "", 2f),
        listOf(
            KeyDef(KeyCode.ToLetters, "abc", 1.5f),
            text(":", "'", "\""),
            KeyDef(KeyCode.Space, "", 5f),
            text("."),
            KeyDef(KeyCode.Enter, "", 1.5f),
        ),
    )
}
