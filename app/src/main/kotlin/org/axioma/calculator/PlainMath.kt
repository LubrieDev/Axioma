// SPDX-License-Identifier: GPL-3.0-only
package org.axioma.calculator

/** LaTeX as one line of text, for screen readers and for devices whose WebView is too old to typeset it. */
class PlainMath private constructor(private val source: String) {
    private var at = 0

    private fun line(end: Char? = null): String {
        val out = StringBuilder()
        while (at < source.length) {
            val c = source[at++]
            when {
                c == end -> return out.toString()
                c == '\\' -> command(out)
                c == '{' -> out.append(line('}'))
                // Typed as x^(1/4), not LaTeX.
                c == '^' && source.getOrNull(at) == '(' -> out.append(c)
                c == '^' -> out.append(raised(argument()))
                c == '_' -> out.append(lowered(argument()))
                c == '&' -> out.append(", ")
                c == '$' || c == '}' -> Unit
                c == '~' -> out.append(' ')
                else -> {
                    if (c.isLetterOrDigit() || c == '(') afterFraction(out)
                    out.append(c)
                }
            }
        }
        return out.toString()
    }

    /** The next argument of a command: a group, a command or a single character. */
    private fun argument(): String {
        while (at < source.length && source[at] == ' ') at++
        if (at >= source.length) return ""
        return when (val c = source[at++]) {
            '{' -> line('}').trim()
            '\\' -> StringBuilder().also(::command).toString().trim()
            else -> c.toString()
        }
    }

    /** What stands in square brackets here, such as the degree of a root or the space after a row. */
    private fun option(): String? {
        if (source.getOrNull(at) != '[') return null
        at++
        return line(']')
    }

    private fun command(out: StringBuilder) {
        if (at >= source.length) return
        if (!source[at].isLetter()) {
            when (val c = source[at++]) {
                '\\' -> {
                    option()
                    out.append("; ")
                }
                ',' -> if (!(out.lastOrNull().isDigit() && source.getOrNull(at).isDigit())) out.append(' ')
                ';', ':', ' ' -> out.append(' ')
                '!' -> Unit
                else -> out.append(c)
            }
            return
        }
        val begin = at
        while (at < source.length && source[at].isLetter()) at++
        val name = source.substring(begin, at)
        while (source.getOrNull(at) == ' ') at++
        when (name) {
            "frac", "dfrac", "tfrac" -> {
                afterFraction(out)
                val above = argument()
                val below = argument()
                val slope = above.startsWith("d") || above.startsWith("∂")
                out.append(if (SUM.containsMatchIn(above)) "($above)" else above).append('/')
                out.append(if (slope || ALONE.matches(below)) below else "($below)").append(if (!slope) FRACTION.toString() else if (source.getOrNull(at) == '=') "" else " ")
            }
            "sqrt" -> {
                afterFraction(out)
                val degree = option()
                val inside = argument()
                out.append(ROOTS[degree] ?: (raised(degree.orEmpty()) + '√')).append(if (ALONE.matches(inside)) inside else "($inside)")
            }
            "binom" -> out.append("C(").append(argument()).append("; ").append(argument()).append(')')
            "hat" -> out.append(argument()).append('\u0302')
            "bar" -> out.append(argument()).append('\u0304')
            "mathbb" -> argument().let { out.append(SETS[it] ?: it) }
            "text", "operatorname" -> word(out, argument())
            "begin" -> {
                val kind = argument()
                option()
                if (kind == "array") argument()
                out.append(OPENING[kind] ?: "[")
            }
            "end" -> {
                val kind = argument()
                out.append(CLOSING[kind] ?: "]")
            }
            "left", "right" -> if (source.getOrNull(at) == '.') at++
            "lim" -> {
                word(out, "lim")
                if (source.getOrNull(at) == '_') {
                    at++
                    out.append(' ').append(argument()).append(' ')
                }
            }
            "int", "sum", "prod" -> {
                afterFraction(out)
                out.append(SYMBOLS[name])
                while (source.getOrNull(at) in listOf('_', '^')) {
                    out.append(if (source[at++] == '_') lowered(argument()) else raised(argument()))
                    if (source.getOrNull(at) !in listOf('_', '^')) out.append(' ')
                }
            }
            "mathbf", "mathrm", "scriptsize", "displaystyle", "mathopen", "mathclose", "limits" -> Unit
            else -> SYMBOLS[name]?.let {
                if (it[0].isLetter()) afterFraction(out)
                out.append(it)
            } ?: word(out, name)
        }
    }

    /** A name such as sin, kept apart from the letters around it. */
    private fun word(out: StringBuilder, name: String) {
        if (out.lastOrNull()?.isLetterOrDigit() == true || out.lastOrNull() in listOf('°', FRACTION)) out.append(' ')
        out.append(name)
        val next = source.getOrNull(at) ?: return
        if (name.isNotEmpty() && (next.isLetterOrDigit() || next == '\\' && source.getOrNull(at + 1)?.isLetter() == true && !source.startsWith("\\left", at))) {
            out.append(' ')
        }
    }

    /** 1/2ab could be read as 1/(2ab). */
    private fun afterFraction(out: StringBuilder) {
        if (out.lastOrNull() == FRACTION) out.append('·')
    }

    private fun Char?.isDigit() = this != null && this in '0'..'9'

    companion object {
        /** Marks the end of a fraction until the line is finished. */
        private const val FRACTION = '\u0001'
        private const val RAISED = "0123456789+-()nT"
        private const val RAISED_AS = "⁰¹²³⁴⁵⁶⁷⁸⁹⁺⁻⁽⁾ⁿᵀ"
        private const val LOWERED = "0123456789+-()"
        private const val LOWERED_AS = "₀₁₂₃₄₅₆₇₈₉₊₋₍₎"
        private val SUM = Regex("[-+=±−, ]")
        private val ALONE = Regex("|\\d+(\\.\\d+)?|\\p{L}|∞")
        private val ROOTS = mapOf("3" to "∛", "4" to "∜")
        private val SETS = mapOf("Z" to "ℤ", "R" to "ℝ", "N" to "ℕ", "Q" to "ℚ", "C" to "ℂ")
        private val OPENING = mapOf("array" to "", "aligned" to "", "vmatrix" to "|", "pmatrix" to "(")
        private val CLOSING = mapOf("array" to "", "aligned" to "", "vmatrix" to "|", "pmatrix" to ")")
        private val SYMBOLS = mapOf(
            "cdot" to "·", "times" to "×", "div" to "÷", "pm" to "±", "mp" to "∓", "approx" to " ≈ ", "ne" to "≠", "neq" to "≠",
            "le" to "≤", "leq" to "≤", "ge" to "≥", "geq" to "≥", "in" to " ∈ ", "notin" to " ∉ ", "cup" to " ∪ ", "cap" to " ∩ ",
            "to" to "→", "Rightarrow" to " ⇒ ", "Leftrightarrow" to " ⇔ ", "infty" to "∞", "varnothing" to "∅", "emptyset" to "∅",
            "nexists" to "∄", "partial" to "∂", "nabla" to "∇", "int" to "∫", "sum" to "∑", "prod" to "∏", "circ" to "°", "prime" to "′",
            "pi" to "π", "theta" to "θ", "lambda" to "λ", "mu" to "μ", "nu" to "ν", "sigma" to "σ", "alpha" to "α", "beta" to "β",
            "Phi" to "Φ", "Delta" to "Δ", "lvert" to "|", "rvert" to "|", "vert" to "|", "mid" to "|", "quad" to " ", "qquad" to " ",
            "ldots" to "…", "cdots" to "…", "dots" to "…", "square" to "□", "lbrace" to "{", "rbrace" to "}",
        )

        private fun raised(text: String) = when {
            text.isEmpty() || text == "°" || text == "′" || text == "″" -> text
            text.all { it in RAISED } -> text.map { RAISED_AS[RAISED.indexOf(it)] }.joinToString("")
            ALONE.matches(text) -> "^$text"
            else -> "^($text)"
        }

        private fun lowered(text: String) = when {
            text.all { it in LOWERED } -> text.map { LOWERED_AS[LOWERED.indexOf(it)] }.joinToString("")
            text in listOf("<", ">", "≠") -> "($text)"
            ALONE.matches(text) -> "_$text"
            else -> "_($text)"
        }

        @JvmStatic
        fun of(latex: String) = PlainMath(latex).line().replace(FRACTION.toString(), "").replace(Regex("\\s+"), " ")
            .replace(Regex(" (?=[,;)\\]])"), "").replace(Regex("(?<=[(\\[]) "), "").trim()
    }
}
