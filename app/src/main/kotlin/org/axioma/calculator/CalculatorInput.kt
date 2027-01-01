// SPDX-License-Identifier: GPL-3.0-only
package org.axioma.calculator

/** Selection-aware keypad editing, independent of views and evaluation. */
object CalculatorInput {
    class Edit(@JvmField val text: String, @JvmField val cursor: Int)

    private const val LIMIT = 2048

    /** Vectors of three entries in a row, the first of them with the cursor in it. */
    private const val VECTOR = "\\begin{bmatrix}&&\\end{bmatrix}"
    private const val VECTOR_AT = "\\begin{bmatrix}|&&\\end{bmatrix}"

    /**
     * What a key writes in LaTeX, with `|` where typing goes on. `( )` moves from
     * one place to the next, in the order the notation is read.
     */
    private val TEMPLATES = mapOf(
        "sum" to "\\sum_{n=|}^{}",
        "int" to "\\int_{|}^{}\\,dx",
        "lim" to "\\lim_{x\\to |}",
        "diff" to "\\frac{d}{dx}(|)",
        "sqrt" to "\\sqrt{|}",
        "cbrt" to "\\sqrt[3]{|}",
        "abs" to "\\left¦|\\right¦",
        "log2" to "\\log_{2}(|)",
        "arcsin" to "\\arcsin(|)", "arccos" to "\\arccos(|)", "arctan" to "\\arctan(|)",
        "sinh" to "\\sinh(|)", "cosh" to "\\cosh(|)", "tanh" to "\\tanh(|)",
        "sin" to "\\sin(|)", "cos" to "\\cos(|)", "tan" to "\\tan(|)",
        "ln" to "\\ln(|)", "log" to "\\log(|)",
        "factor" to "factor(|)", "expand" to "expand(|)",
        "apart" to "apart(|)", "together" to "together(|)", "complete" to "complete(|)",
        "logsplit" to "logsplit(|)", "logjoin" to "logjoin(|)",
        "texpand" to "texpand(|)", "tcollect" to "tcollect(|)", "tfactor" to "tfactor(|)",
        "gcd" to "gcd(|;)", "lcm" to "lcm(|;)", "ncr" to "ncr(|;)",
        "matrix2" to "\\begin{bmatrix}|&\\\\&\\end{bmatrix}",
        "matrix3" to "\\begin{bmatrix}|&&\\\\&&\\\\&&\\end{bmatrix}",
        "det" to "\\det(|)", "rank" to "rank(|)", "rref" to "rref(|)", "eig" to "eig(|)",
        "taylor" to "taylor(|;;)", "tangent" to "tangent(|;)",
        "isprime" to "isprime(|)", "divisors" to "divisors(|)", "cfrac" to "cfrac(|)",
        "conj" to "conj(|)", "arg" to "arg(|)", "polar" to "polar(|)", "csolve" to "csolve(|)",
        "dsolve" to "dsolve(|)", "conic" to "conic(|)", "mean" to "mean(|)", "stdev" to "stdev(|)",
        "linreg" to "linreg(|)", "quadreg" to "quadreg(|)", "expreg" to "expreg(|)",
        "triangle" to "triangle(|;;)", "quartiles" to "quartiles(|)",
        "binompdf" to "binompdf(|;;)", "binomcdf" to "binomcdf(|;;)",
        "normalcdf" to "normalcdf(|;)", "invnorm" to "invnorm(|)",
        "dot" to "dot($VECTOR_AT;$VECTOR)", "cross" to "cross($VECTOR_AT;$VECTOR)", "norm" to "norm($VECTOR_AT)",
        "charpoly" to "charpoly(|)", "diag" to "diag(|)", "nullspace" to "nullspace(|)",
        "polar-curve" to "r=|", "curve" to "curve(|;)", "arclength" to "arclength(|;;)",
        "grad" to "grad(|)", "implicit" to "implicit(|)", "partial-y" to "diff(|;y)", "seq" to "seq(|;;)",
        "piecewise" to "piecewise(|;;)", "eval" to "eval(|;)",
        "tcdf" to "tcdf(|;;)", "invt" to "invt(|;)",
        "zinterval" to "zinterval(|;;;)", "tinterval" to "tinterval(|;;;)", "propinterval" to "propinterval(|;;)",
        "system" to "x'=|;y'=", "lu" to "lu(|)", "qr" to "qr(|)", "jordan" to "jordan(|)", "gamma" to "\\Gamma(|)",
        "sinreg" to "sinreg(|)", "logisticreg" to "logisticreg(|)",
        "ztest" to "ztest(|;;;)", "ttest" to "ttest(|;;;)", "proptest" to "proptest(|;;)",
    ).mapValues { (_, value) -> Pair(value.substringBefore('|').replace('¦', '|'), value.substringAfter('|').replace('¦', '|')) }

    /** The equals sign of an equation, as opposed to the key that calculates. */
    const val EQUALS = "=="

    /**
     * The indexed-root key. As on scientific calculators the index comes first:
     * `3`, then this key, then the radicand gives `\sqrt[3]{27}`.
     */
    const val ROOT = "root"

    /** `1/x`: writes `1÷`, or inverts a finished result. */
    const val INVERT = "1/x"

    /** `+/−`: changes the sign of the number or factor before the cursor. */
    const val NEGATE = "+/−"

    /** `° ′ ″`: the sign that comes next in an angle such as 17°34′23″. */
    const val ANGLE = "°′″"

    private val AFTER_DEGREES = Regex("°[0-9]+$")
    private val AFTER_MINUTES = Regex("°(?:[0-9]+′)[0-9]+(?:[.,][0-9]+)?$")

    /** `y′`, and one prime more after another. */
    const val PRIME = "y'"

    /** `→`, before the letter that keeps the value. */
    const val STORE = "→"

    private val UNIT = Regex("\\\\(?:begin|end)\\{[a-z]*\\}|\\\\(?:left|right)\\s*[|()\\[\\].]|\\\\,\\s*d[a-z]|\\\\[a-zA-Z]+\\s?|\\\\.|[\\uD800-\\uDBFF][\\uDC00-\\uDFFF]|[\\s\\S]")

    /** The commands, letters and signs of [text], each of which is typed or deleted whole. */
    private fun units(text: String): List<String> = UNIT.findAll(text).map { it.value }.toList()

    private fun starts(unit: String) = unit in listOf("(", "[", "{") || unit.startsWith("\\left") || unit.startsWith("\\begin{")
    private fun ends(unit: String) = unit in listOf(")", "]", "}") || unit.startsWith("\\end{") ||
        unit.startsWith("\\right") && unit.last() in "|)]."

    /** Between two entries of a matrix. */
    private fun separates(unit: String) = unit == "&" || unit == "\\\\"

    private fun operator(c: Char) = c in "+-−*/×÷^"

    /** Units after which a new operand starts. */
    private fun opens(unit: String) = starts(unit) || separates(unit) || unit.trim() in listOf("\\to", "\\cdot", "\\times", "\\div") ||
        unit.length == 1 && (operator(unit[0]) || unit[0] in ";=≠<>≤≥_→")

    /** Where the group that ends at index [end] starts. */
    private fun groupStart(units: List<String>, end: Int): Int {
        var depth = 0
        for (i in end downTo 0) {
            if (ends(units[i])) depth++
            if (starts(units[i]) && --depth == 0) return i
        }
        return -1
    }

    /** Whether the last units are `\sum_{…}^{…}`, `\int…` or `\lim…`, still without what they act on. */
    private fun awaitsBody(units: List<String>): Boolean {
        var i = units.lastIndex
        while (i > 0 && units[i] == "}") {
            i = groupStart(units, i) - 1
            if (i < 0 || units[i] != "_" && units[i] != "^") return false
            i--
        }
        return units.getOrNull(i)?.trim() in listOf("\\sum", "\\prod", "\\int", "\\lim")
    }

    private fun endsOperand(prefix: String): Boolean {
        val units = units(prefix)
        return units.isNotEmpty() && !opens(units.last()) && !awaitsBody(units)
    }

    private val POWERS = listOf("^2", "^3", "^{-1}", "^T")

    /** Keys that act on a finished result instead of starting a new expression. */
    @JvmStatic
    fun continues(key: String) = key == "%" || key == "!" || key in POWERS ||
        key == INVERT || key == NEGATE || key == ANGLE || key == STORE || (key.length == 1 && operator(key[0]))

    /** Where the factor that ends at the end of [text] starts: after the last operator or open bracket. */
    private fun factorStart(text: String): Int {
        val units = units(text)
        var depth = 0
        var i = units.size
        while (i > 0) {
            val unit = units[i - 1]
            if (ends(unit)) depth++
            val exponentSign = unit in listOf("+", "-", "−") && i > 1 && units[i - 2] == "E"
            if (depth == 0 && !exponentSign && opens(unit) && unit != "_") break
            if (starts(unit)) depth--
            i--
        }
        return units.take(i).sumOf { it.length }
    }

    /** Whether every round bracket opened in the innermost open place is closed again. */
    private fun placeIsComplete(prefix: String): Boolean {
        var depth = 0
        for (unit in units(prefix).asReversed()) {
            if (ends(unit)) depth++
            if (starts(unit) && depth-- == 0) return unit != "("
        }
        return true
    }

    /** What separates two arguments, or an equation from the start of the next one in a system template. */
    private val NEXT_ARGUMENT = Regex("^;(?:y'=)?")

    private val NEXT_PLACE = Regex("^(?:&|;y'=|\\\\\\\\|\\\\end\\{[a-z]*\\}(?:;\\\\begin\\{[a-z]*\\})?|\\}\\^\\{|\\]\\{|\\}\\{|\\}|\\\\right\\||\\\\,\\s*d[a-z])")

    /** How far the next place of a template is, or 0 when the cursor is not at the end of one. */
    private fun toNextPlace(prefix: String, suffix: String): Int {
        val end = NEXT_PLACE.find(suffix)?.value ?: return 0
        val open = units(prefix).lastOrNull()?.let(::opens) ?: true
        // The bounds of an integral may stay empty; other places have to be filled.
        val bound = prefix.endsWith("\\int_{") || Regex("\\\\int_\\{[^{}]*\\}\\^\\{$").containsMatchIn(prefix)
        return if ((!open || bound) && !awaitsBody(units(prefix)) && placeIsComplete(prefix)) end.length else 0
    }

    private fun negated(prefix: String): String {
        val start = factorStart(prefix)
        val before = prefix.substring(0, start)
        val factor = prefix.substring(start)
        // A result such as (−5) loses its sign together with its brackets.
        val signed = Regex("\\(([-−])([0-9.]+)\\)").matchEntire(factor)
        if (signed != null) return before + signed.groupValues[2]
        val sign = before.lastOrNull()
        val unary = before.length < 2 || opens(units(before.dropLast(1)).last())
        return when {
            sign != null && sign in "-−" && unary -> before.dropLast(1) + factor
            // a + b becomes a − b, which reads better than a + −b.
            sign != null && sign in "-−" -> before.dropLast(1) + "+" + factor
            sign == '+' -> before.dropLast(1) + "−" + factor
            else -> "$before−$factor"
        }
    }

    private fun backspace(text: String, cursor: Int): Edit {
        val prefix = text.substring(0, cursor)
        val suffix = text.substring(cursor)
        val template = (TEMPLATES.values + Pair("\\sqrt[", "]{}"))
            .filter { (head, tail) -> prefix.endsWith(head) && suffix.startsWith(tail) }
            .maxByOrNull { (head, _) -> head.length }
        if (template != null) {
            val begin = cursor - template.first.length
            return Edit(text.substring(0, begin) + suffix.substring(template.second.length), begin)
        }
        val units = units(prefix)
        val last = units.lastOrNull() ?: return Edit(text, cursor)
        val before = cursor - last.length
        return when {
            // Behind a group: what it holds goes first, so that braces stay in pairs.
            last == "}" || last.startsWith("\\right") || last.startsWith("\\,") -> backspace(text, before)
            last == "{" || last == "[" && prefix.endsWith("\\sqrt[") -> leaveGroup(text, units, cursor)
            last.startsWith("\\end{") -> backspace(text, before)
            // An empty entry gives way to the one before it, and an empty matrix goes whole.
            separates(last) && insideMatrix(units) -> backspace(text, before)
            last.startsWith("\\begin{") -> {
                val end = groupEnd(text, cursor)
                val entries = units(text.substring(cursor, end)).dropLast(1)
                if (entries.all { separates(it) || it.isBlank() }) Edit(text.removeRange(before, end), before) else Edit(text, cursor)
            }
            last.startsWith("\\left") -> unwrap(text, before, cursor)
            else -> Edit(text.substring(0, before) + suffix, before)
        }
    }

    private fun insideMatrix(units: List<String>): Boolean {
        var depth = 0
        for (unit in units.asReversed()) {
            if (ends(unit)) depth++
            if (starts(unit) && depth-- == 0) return unit.startsWith("\\begin{")
        }
        return false
    }

    /** Where the group open at [from] ends, its closing mark included. */
    private fun groupEnd(text: String, from: Int): Int {
        var depth = 1
        var position = from
        for (unit in units(text.substring(from))) {
            position += unit.length
            if (starts(unit)) depth++
            if (ends(unit) && --depth == 0) break
        }
        return position
    }

    /** From the start of a `{…}`: back into the group before it, or out of the command it belongs to. */
    private fun leaveGroup(text: String, units: List<String>, cursor: Int): Edit {
        var i = units.lastIndex - 1
        if (i >= 0 && (units[i] == "^" || units[i] == "_")) i--
        val position = units.take(i + 1).sumOf { it.length }
        val filled = i >= 0 && ends(units[i])
        if (filled && (units[i] == "}" || units[i] == "]") && text.startsWith("}", cursor)) return backspace(text, position - 1)
        return unwrap(text, if (i >= 0 && units[i].startsWith("\\")) position - units[i].length else cursor - 1, cursor)
    }

    /** Removes an opening mark from [from] to [to] and the one that closes it, and keeps what was between. */
    private fun unwrap(text: String, from: Int, to: Int): Edit {
        var depth = 1
        var position = to
        for (unit in units(text.substring(to))) {
            if (starts(unit)) depth++
            if (ends(unit) && --depth == 0) return Edit(text.substring(0, from) + text.substring(to, position) + text.substring(position + unit.length), from)
            position += unit.length
        }
        return Edit(text.removeRange(from, to), from)
    }

    @JvmStatic
    fun edit(source: String, start: Int, end: Int, key: String, completed: Boolean, resultSource: String?): Edit {
        var text = source
        var from = start.coerceIn(0, text.length)
        var to = end.coerceIn(from, text.length)
        if (key == "AC") return Edit("", 0)
        if (completed && key != "backspace") {
            text = if (continues(key) && resultSource != null) resultSource else ""
            from = text.length
            to = from
        }
        if (key == "backspace") return if (from == to) backspace(text, from) else Edit(text.removeRange(from, to), from)
        var prefix = text.substring(0, from)
        val suffix = text.substring(to)
        var insert = key
        // 5 followed by 10^ or 1÷ is a product, not the number 510.
        val operand = endsOperand(prefix)
        val template = TEMPLATES[key]
        when {
            key == NEGATE -> {
                val result = negated(prefix)
                return if (result.length + suffix.length > LIMIT) Edit(text, from) else Edit(result + suffix, result.length)
            }
            template != null -> {
                val result = prefix + template.first + template.second + suffix
                return if (result.length > LIMIT) Edit(text, from) else Edit(result, prefix.length + template.first.length)
            }
            (key == "%" || key == "!" || key in POWERS) && !operand -> return Edit(text, from)
            key == INVERT && completed -> {
                val result = "1÷$text"
                return if (result.length > LIMIT) Edit(text, from) else Edit(result, result.length)
            }
            key == INVERT -> insert = if (operand) "×1÷" else "1÷"
            key == STORE && (!operand || STORE in text) -> return Edit(text, from)
            key == EQUALS -> insert = "="
            key == ANGLE -> insert = when {
                AFTER_DEGREES.containsMatchIn(prefix) -> "′"
                AFTER_MINUTES.containsMatchIn(prefix) -> "″"
                operand && prefix.last() !in "°′″" -> "°"
                else -> return Edit(text, from)
            }
            key == PRIME && Regex("y'+$").containsMatchIn(prefix) -> insert = "'"
            key.length > 1 && key[0].isDigit() -> insert = if (operand) "×$key" else key
            key == ROOT -> {
                var number = prefix.length
                while (number > 0 && (prefix[number - 1] in '0'..'9' || prefix[number - 1] in ".,")) number--
                val index = prefix.substring(number)
                prefix = prefix.substring(0, number)
                val result = "$prefix\\sqrt[$index]{}$suffix"
                if (result.length > LIMIT) return Edit(text, from)
                return Edit(result, prefix.length + "\\sqrt[".length + if (index.isEmpty()) 0 else index.length + "]{".length)
            }
            key == "()" -> {
                val step = toNextPlace(prefix, suffix)
                if (step > 0) return Edit(text, from + step)
                val open = !placeIsComplete(prefix)
                // Past the end of a function's argument, unless a bracket inside it is still open.
                val closed = units(text).let { units -> units.count { it == "(" } <= units.count { it == ")" } }
                if (open && operand && closed && (suffix.startsWith(")") || suffix.startsWith(";"))) return Edit(text, from + 1)
                insert = if (open && operand) ")" else "("
            }
            // A template already has its separators, so the key steps over the next one.
            key == ";" && suffix.startsWith(";") && operand -> return Edit(text, from + NEXT_ARGUMENT.find(suffix)!!.value.length)
            key == "." -> {
                var number = prefix.length
                while (number > 0 && (prefix[number - 1] in '0'..'9' || prefix[number - 1] in ".,")) number--
                val tail = prefix.substring(number)
                if ('.' in tail || ',' in tail) return Edit(text, from)
                var exponent = number
                if (exponent > 0 && prefix[exponent - 1] in "+-−") exponent--
                if (exponent > 0 && prefix[exponent - 1] in "eE") return Edit(text, from)
                if (tail.isEmpty()) insert = "0."
            }
            key.length == 1 && operator(key[0]) -> {
                val op = key[0]
                val minus = op == '-' || op == '−'
                if (prefix.isEmpty() && !minus) prefix = "0"
                if (!minus) prefix = prefix.replace(Regex("\\\\(?:times|div|cdot)\\s*$"), "")
                if (prefix.isNotEmpty() && operator(prefix.last())) {
                    // A minus after ×, ÷ or ^ starts a negative factor instead of replacing them.
                    if (!(minus && prefix.last() in "*/×÷^")) {
                        prefix = prefix.trimEnd(::operator)
                        if (prefix.isEmpty() && !minus) prefix = "0"
                    }
                }
            }
        }
        val result = prefix + insert + suffix
        if (result.length > LIMIT) return Edit(text, from)
        return Edit(result, prefix.length + insert.length)
    }

    /** Symbols of the editor's keyboard that LaTeX writes as commands. */
    private val COMMANDS = mapOf(
        "π" to "\\pi ", "∞" to "\\infty ", "×" to "\\times ", "÷" to "\\div ", "·" to "\\cdot ", "→" to "\\to ",
        "≠" to "\\ne ", "≤" to "\\le ", "≥" to "\\ge ", "°" to "^{\\circ}",
        "√" to "\\sqrt{|}", "∛" to "\\sqrt[3]{|}", "∜" to "\\sqrt[4]{|}",
        "Σ" to "\\sum_{n=|}^{}", "∫" to "\\int_{|}^{}\\,dx",
    )

    /** The source with the signs of the calculator's keys as commands, for the editor. */
    fun asLatex(source: String, start: Int, end: Int): Triple<String, Int, Int> {
        val text = StringBuilder()
        val places = IntArray(source.length + 1)
        source.forEachIndexed { i, c ->
            places[i] = text.length
            val command = COMMANDS[c.toString()]?.takeIf { it.endsWith(' ') } ?: if (c == '−') "-" else c.toString()
            text.append(if (source.getOrNull(i + 1)?.isLetter() == true) command else command.trimEnd().ifEmpty { command })
        }
        places[source.length] = text.length
        return Triple(text.toString(), places[start.coerceIn(0, source.length)], places[end.coerceIn(0, source.length)])
    }

    /** How much of a command just typed by a key surrounds the cursor: it goes in one press. */
    fun untyped(before: String, after: String): Pair<Int, Int>? = COMMANDS.keys.map(::typed)
        .map { Pair(it.text.substring(0, it.cursor), it.text.substring(it.cursor)) }
        .filter { (head, tail) -> before.endsWith(head) && after.startsWith(tail) }
        .maxByOrNull { (head, _) -> head.length }
        ?.let { (head, tail) -> Pair(head.length, tail.length) }

    /** What a key of the editor types, and where in it the cursor stays. */
    fun typed(symbol: String): Edit {
        val command = COMMANDS[symbol] ?: symbol
        val place = if (symbol in COMMANDS) command.indexOf('|') else -1
        return if (place < 0) Edit(command, command.length) else Edit(command.removeRange(place, place + 1), place)
    }
}
