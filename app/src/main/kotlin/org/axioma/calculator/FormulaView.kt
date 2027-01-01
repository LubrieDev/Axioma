// SPDX-License-Identifier: GPL-3.0-only
package org.axioma.calculator

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.util.Base64
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.webkit.ConsoleMessage
import android.webkit.JavascriptInterface
import android.webkit.WebChromeClient
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebSettings
import android.webkit.WebView
import android.webkit.WebViewClient
import android.widget.FrameLayout
import android.widget.LinearLayout
import android.widget.Space
import android.widget.TextView
import java.io.ByteArrayInputStream
import java.io.IOException
import java.util.Locale
import org.json.JSONObject

/**
 * Offline MathJax presentation. Mathematical evaluation stays in the Rust engine.
 *
 * Android System WebView can be missing, disabled, in the middle of an update or too
 * old for MathJax. The display is then plain text, with a line that says why.
 */
@SuppressLint("ViewConstructor")
class FormulaView(
    context: Context, private val ink: Int, private val sizeSp: Float = 38f, typeset: Boolean = canTypeset(),
) : FrameLayout(context) {
    /** Null while the display is plain text. */
    var web: WebView? = null
        private set
    private var plain: PlainDisplay? = null
    var onRendered: ((Boolean) -> Unit)? = null
    var onEdit: (() -> Unit)? = null
    var onPlain: (() -> Unit)? = null
    var glyphListener: ((String, Bitmap, Float) -> Unit)? = null

    private var latex = ""
    private var resultLatex = ""
    private var resultText = ""
    private var finalResult = false
    private var diagnosticResult = false
    private var spokenResult = ""
    private val pendingGlyphs = LinkedHashSet<String>()
    private var revision = 0
    private var frame = 0
    private var ready = false
    private var released = false
    private val diagnosticLog = StringBuffer()

    fun diagnostics(): String = diagnosticLog.toString()

    private fun recordDiagnostic(message: String) {
        if (diagnosticLog.length < 4096) diagnosticLog.append(message).append('\n')
    }

    init {
        val view = if (typeset) try { WebView(context) } catch (_: RuntimeException) { null } else null
        if (view == null) {
            showPlain()
        } else {
            web = view
            addView(view, LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.MATCH_PARENT))
            view.start()
        }
    }

    private fun WebView.start() {
        setBackgroundColor(0)
        overScrollMode = View.OVER_SCROLL_NEVER
        isVerticalScrollBarEnabled = false
        isHorizontalScrollBarEnabled = false
        settings.apply {
            // JavaScript runs only the packaged presentation code, with no engine bridge.
            @SuppressLint("SetJavaScriptEnabled")
            javaScriptEnabled = true
            allowFileAccess = false
            allowContentAccess = false
            domStorageEnabled = false
            mixedContentMode = WebSettings.MIXED_CONTENT_NEVER_ALLOW
            textZoom = 100
        }
        @SuppressLint("AddJavascriptInterface")
        addJavascriptInterface(Bridge(), "AxiomaHost")
        webChromeClient = object : WebChromeClient() {
            override fun onConsoleMessage(message: ConsoleMessage): Boolean {
                recordDiagnostic(message.message())
                return true
            }
        }
        webViewClient = object : WebViewClient() {
            override fun shouldOverrideUrlLoading(view: WebView, request: WebResourceRequest) = true

            // Fonts open as raw resources too; lint only knows R.raw.
            @SuppressLint("ResourceType")
            override fun shouldInterceptRequest(view: WebView, request: WebResourceRequest): WebResourceResponse {
                val uri = request.url
                val path = uri.path
                if (uri.scheme == "https" && uri.host == "axioma.invalid" && path != null &&
                    path.startsWith("/renderer/") && ".." !in path && PATH.matches(path)
                ) {
                    if (path == FONT_PATH) {
                        return WebResourceResponse("font/ttf", null, context.resources.openRawResource(R.font.fluvent_sans))
                    }
                    return try {
                        val mime = when {
                            path.endsWith(".js") -> "application/javascript"
                            path.endsWith(".html") -> "text/html"
                            else -> "application/octet-stream"
                        }
                        WebResourceResponse(mime, "UTF-8", context.assets.open(path.substring(1)))
                    } catch (_: IOException) {
                        blocked()
                    }
                }
                return blocked()
            }

            override fun onPageFinished(view: WebView, url: String) {
                if (released || url != "$ORIGIN/renderer/index.html") return
                view.evaluateJavascript("window.Axioma.start()", null)
                view.postDelayed({ if (!ready && !released) showPlain() }, START_LIMIT)
            }
        }
        loadUrl("$ORIGIN/renderer/index.html")
    }

    private fun showPlain() {
        web?.let {
            removeView(it)
            it.destroy()
        }
        web = null
        ready = true
        val display = PlainDisplay(context, ink, sizeSp)
        plain = display
        addView(display, LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT))
        display.expression.setOnClickListener { onEdit?.invoke() }
        display.minimumHeight = context.px(frame.toFloat())
        render()
        pendingGlyphs.clear()
        onPlain?.invoke()
    }

    fun setCalculation(
        value: String, source: String, answer: String, display: String,
        completed: Boolean, diagnostic: Boolean, spoken: String,
    ) {
        resultLatex = answer
        resultText = display
        finalResult = completed
        diagnosticResult = diagnostic
        spokenResult = spoken
        require(value.length <= 16384) { "Formula exceeds the rendering limit." }
        latex = value
        revision++
        contentDescription = PlainMath.of(source)
        if (ready && !released) render()
    }

    /** The least height the formula takes, in pixels. */
    fun setFrame(pixels: Int) {
        val height = Math.round(pixels / resources.displayMetrics.density)
        if (height <= 0 || height == frame) return
        frame = height
        plain?.minimumHeight = pixels
        if (ready && !released) web?.evaluateJavascript("window.Axioma.frame($frame)", null)
    }

    fun requestGlyph(tex: String) {
        pendingGlyphs += tex
        if (ready && !released) sendGlyphs()
    }

    private fun sendGlyphs() {
        for (tex in pendingGlyphs) web?.evaluateJavascript("window.Axioma.glyph(${JSONObject.quote(tex)})", null)
        pendingGlyphs.clear()
    }

    private fun render() {
        val description = contentDescription?.toString() ?: ""
        plain?.let {
            it.show(description, resultText, finalResult, spokenResult)
            layoutParams?.let { params ->
                if (params.height != LayoutParams.WRAP_CONTENT) {
                    params.height = LayoutParams.WRAP_CONTENT
                    layoutParams = params
                }
            }
            onRendered?.invoke(true)
            return
        }
        web?.evaluateJavascript(
            "window.Axioma.render(${JSONObject.quote(context.worded(latex))},$revision,${JSONObject.quote(context.worded(resultLatex))}," +
                "${JSONObject.quote(resultText)},$finalResult,${JSONObject.quote(description)},$diagnosticResult,${JSONObject.quote(spokenResult)})",
            null,
        )
    }

    private inner class Bridge {
        @JavascriptInterface
        fun ready() = post {
            val web = web
            if (released || web == null) return@post
            ready = true
            val color = String.format(Locale.ROOT, "#%06X", ink and 0xFFFFFF)
            val alpha = (ink ushr 24) / 255f
            val metrics = resources.displayMetrics
            val size = context.sp(sizeSp) / metrics.density
            web.evaluateJavascript("window.Axioma.configure(${JSONObject.quote(color)},$size,$alpha)", null)
            if (frame > 0) web.evaluateJavascript("window.Axioma.frame($frame)", null)
            render()
            sendGlyphs()
        }

        @JavascriptInterface
        fun edit() = post { if (!released) onEdit?.invoke() }

        @JavascriptInterface
        fun glyph(tex: String, png: String, em: Double) {
            if (png.length > 4 * 1024 * 1024 || !em.isFinite() || em <= 0) return
            try {
                val bytes = Base64.decode(png, Base64.DEFAULT)
                val bitmap = BitmapFactory.decodeByteArray(bytes, 0, bytes.size) ?: return
                bitmap.density = Bitmap.DENSITY_NONE
                post { if (!released) glyphListener?.invoke(tex, bitmap, em.toFloat()) }
            } catch (_: IllegalArgumentException) {
                recordDiagnostic("Invalid glyph image.")
            }
        }

        @JavascriptInterface
        fun glyphFailed(tex: String) = recordDiagnostic("Could not render: $tex")

        @JavascriptInterface
        fun rendered(generation: Int, height: Int, success: Boolean) = post {
            if (released || generation != revision) return@post
            val pixels = Math.round(height.coerceIn(1, 1500) * resources.displayMetrics.density).coerceAtLeast(1)
            layoutParams?.let {
                if (it.height != pixels) {
                    it.height = pixels
                    layoutParams = it
                }
            }
            onRendered?.invoke(success)
        }
    }

    fun release() {
        released = true
        onRendered = null
        glyphListener = null
        onEdit = null
        onPlain = null
        pendingGlyphs.clear()
        (parent as? ViewGroup)?.removeView(this)
        web?.run {
            stopLoading()
            removeJavascriptInterface("AxiomaHost")
            this@FormulaView.removeView(this)
            destroy()
        }
        web = null
    }

    companion object {
        /** The first Chromium with everything the renderer page uses (`replaceChildren`). */
        private const val OLDEST_CHROMIUM = 86
        private const val START_LIMIT = 10_000L

        fun canTypeset(): Boolean {
            val version = try { WebView.getCurrentWebViewPackage()?.versionName } catch (_: RuntimeException) { null }
            return (version?.substringBefore('.')?.toIntOrNull() ?: 0) >= OLDEST_CHROMIUM
        }

        private const val ORIGIN = "https://axioma.invalid"
        private const val FONT_PATH = "/renderer/fluvent_sans.ttf"
        private val PATH = Regex("/[A-Za-z0-9_./-]+")

        private fun blocked() = WebResourceResponse("text/plain", "UTF-8", 403, "Blocked", emptyMap(), ByteArrayInputStream(ByteArray(0)))
    }
}

/** The calculation as text, in the places where the typeset one goes. */
@SuppressLint("ViewConstructor")
class PlainDisplay(context: Context, ink: Int, private val sizeSp: Float) : LinearLayout(context) {
    val expression: TextView = line(ink)
    val answer: TextView = line(ink)

    init {
        orientation = VERTICAL
        addView(expression, LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT).apply { topMargin = context.px(8f) })
        addView(context.label(context.getString(R.string.plain_formulas), 13f, R.color.text_dim).apply { gravity = Gravity.END })
        addView(Space(context), LayoutParams(0, 0, 1f))
        addView(answer, LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT))
    }

    private fun line(ink: Int) = context.label("", sizeSp).apply {
        gravity = Gravity.END
        setTextColor(ink)
    }

    fun show(source: String, result: String, completed: Boolean, spoken: String) {
        expression.text = source
        expression.textSize = fitted(source, if (completed && result.isNotEmpty()) sizeSp / 2 else sizeSp)
        answer.text = result
        answer.textSize = fitted(result, if (completed) sizeSp else sizeSp / 2)
        answer.alpha = if (completed) 1f else 0.62f
        answer.contentDescription = spoken
        answer.visibility = if (result.isEmpty()) GONE else VISIBLE
    }

    private fun fitted(text: String, size: Float) = if (text.length > 16) minOf(size, sizeSp * 0.6f) else size
}
