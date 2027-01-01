// SPDX-License-Identifier: GPL-3.0-only
package org.axioma.calculator

/** Presentation of unfinished input and already-formatted numbers; no evaluation. */
object MathText {
    private val BASE = Regex("_([0-9]+)")

    fun number(value: String): String {
        val exponent = value.indexOfFirst { it == 'e' || it == 'E' }
        return if (exponent < 0) value else value.substring(0, exponent) + "\\times10^{" + value.substring(exponent + 1) + "}"
    }

    fun unfinished(source: String): String {
        if (source.isEmpty()) return "0"
        val tex = StringBuilder()
        var i = 0
        while (i < source.length) {
            if (tex.length >= 12000) {
                tex.append("\\ldots")
                break
            }
            val c = source[i++]
            if (c.isLetter() && c.code < 128) {
                val begin = i - 1
                while (i < source.length && source[i].isLetter() && source[i].code < 128) i++
                when (val name = source.substring(begin, i)) {
                    "log" -> {
                        tex.append("\\log")
                        // log_2( is a base while typing, not a literal underscore.
                        val base = BASE.matchAt(source, i)
                        if (base != null) {
                            tex.append("_{").append(base.groupValues[1]).append('}')
                            i = base.range.last + 1
                        }
                        tex.append(' ')
                    }
                    "sin", "cos", "tan", "ln", "exp", "arcsin", "arccos", "arctan", "sinh", "cosh", "tanh", "coth" ->
                        tex.append('\\').append(name).append(' ')
                    "pi" -> tex.append("\\pi ")
                    "sqrt", "abs", "root" -> tex.append("\\operatorname{").append(name).append('}')
                    else -> tex.append(name)
                }
                continue
            }
            when (c) {
                'π' -> tex.append("\\pi ")
                '√' -> tex.append("\\sqrt{\\phantom{x}}")
                '∛' -> tex.append("\\sqrt[3]{\\phantom{x}}")
                '∜' -> tex.append("\\sqrt[4]{\\phantom{x}}")
                '|' -> tex.append("\\vert ")
                '*', '×', '·' -> tex.append("\\times ")
                '/', '÷' -> tex.append("\\div ")
                '−' -> tex.append('-')
                '^' -> tex.append("^{\\square}")
                '%', '$', '#', '&', '_' -> tex.append('\\').append(c)
                '\\' -> tex.append("\\backslash ")
                '{' -> tex.append("\\lbrace ")
                '}' -> tex.append("\\rbrace ")
                '~' -> tex.append("\\sim ")
                '(' -> tex.append("\\mathopen{(}")
                ')' -> tex.append("\\mathclose{)}")
                ' ', '\n', '\r', '\t' -> tex.append("\\,")
                else -> tex.append(c)
            }
        }
        return tex.toString()
    }
}
