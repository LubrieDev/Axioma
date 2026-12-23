// SPDX-License-Identifier: GPL-3.0-only
package org.axioma.calculator

import android.annotation.SuppressLint
import android.content.Context
import android.content.res.Configuration
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.Rect
import android.graphics.RectF
import android.graphics.drawable.Drawable
import android.os.Bundle
import android.view.HapticFeedbackConstants
import android.view.MotionEvent
import android.view.View
import android.view.accessibility.AccessibilityEvent
import android.view.accessibility.AccessibilityManager
import android.view.accessibility.AccessibilityNodeInfo
import android.view.accessibility.AccessibilityNodeProvider
import kotlin.math.abs
import kotlin.math.hypot

enum class ShiftState { OFF, ONCE, LOCKED }

/**
 * The expression keyboard, drawn in one view. It comes from Tactus's keyboard: the same
 * proportions, long-press options, repeating backspace and cursor drag on the space bar.
 * Keys are virtual accessibility nodes so TalkBack can read and press each one.
 */
@SuppressLint("ViewConstructor")
class KeyboardView(context: Context) : View(context) {

    var onKey: ((KeyDef) -> Unit)? = null

    /** Dragging over the space bar moves the cursor: steps of one character, signed. */
    var onCursorMove: ((Int) -> Unit)? = null

    var layout: KeyboardLayout = KeyboardLayouts.letters
        set(value) {
            if (field === value) return
            field = value
            placeKeys()
            requestLayout()
            invalidate()
        }

    var shiftState: ShiftState = ShiftState.OFF
        set(value) {
            if (field == value) return
            field = value
            invalidate()
        }

    private class PlacedKey(val index: Int, val def: KeyDef, val rect: RectF, val hitRect: RectF)

    private class Popup(val options: List<String>, val rects: List<RectF>, val frame: RectF) {
        var selected = 0
        var travelled = false
    }

    private var keys: List<PlacedKey> = emptyList()
    private var pressed: PlacedKey? = null
    private var activePointerId = MotionEvent.INVALID_POINTER_ID
    private var pressedX = 0f
    private var pressedY = 0f
    private var popup: Popup? = null
    private var cursorDrag = false
    private var dragAnchorX = 0f

    // Tactus's proportions, measured on Google's keyboard: 46 dp rows with more vertical
    // than horizontal gap. Short landscape windows get lower rows.
    private val rowHeight = context.dp(if (resources.configuration.screenHeightDp < 480) 38f else 46f)
    private val gap = context.dp(5f)
    private val verticalGap = context.dp(8f)
    private val dragStep = context.dp(6f)
    // How far the finger must move to change key while resting (the AOSP keyboard's
    // value): avoids jumps from finger tremor right on the border.
    private val hysteresis = context.dp(8f)
    private val corner = context.dp(8f)
    private val popupCorner = context.dp(12f)
    private val hairline = context.dp(1f)
    private val iconHeight = context.dp(22f)
    private val letterTextSize = context.sp(22f)
    private val labelTextSize = context.sp(16f)
    private val hintTextSize = context.sp(10f)

    private val keyColor = context.getColor(R.color.key_bg)
    private val functionKeyColor = context.getColor(R.color.key_mod_bg)
    private val borderColor = context.getColor(R.color.border)
    private val pressedOverlay = context.getColor(R.color.pressed_overlay)
    private val primaryColor = context.getColor(R.color.primary_bg)
    private val primaryTextColor = context.getColor(R.color.primary_text)
    private val accentColor = context.getColor(R.color.accent)
    private val accentTint = context.getColor(R.color.accent_tint)
    private val accentTextColor = context.getColor(R.color.accent_text)
    private val onAccentColor = context.getColor(R.color.on_accent)
    private val textColor = context.getColor(R.color.text)
    private val dimTextColor = context.getColor(R.color.text_dim)
    private val hintColor = context.getColor(R.color.text_faint)
    private val popupColor = context.getColor(R.color.popup_bg)
    private val popupBorderColor = context.getColor(R.color.border_strong)

    private val keyPaint = Paint(Paint.ANTI_ALIAS_FLAG)
    private val borderPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.STROKE
        strokeWidth = hairline
    }
    private val textPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        typeface = context.textFace
        textAlign = Paint.Align.CENTER
    }
    // The only thing that floats: a menu shadow besides its line.
    private val popupPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        val dark = (resources.configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK) == Configuration.UI_MODE_NIGHT_YES
        setShadowLayer(context.dp(8f), 0f, context.dp(2f), if (dark) 0x40000000 else 0x14000000)
    }
    private val icons = HashMap<Int, Drawable>()
    private val scratch = RectF()

    private val repeatBackspace = object : Runnable {
        override fun run() {
            val key = pressed ?: return
            onKey?.invoke(key.def)
            postDelayed(this, REPEAT_INTERVAL_MS)
        }
    }

    private val startCursorDrag = Runnable {
        if (pressed?.def?.code == KeyCode.Space) {
            cursorDrag = true
            dragAnchorX = pressedX
            haptic(HapticFeedbackConstants.LONG_PRESS)
            invalidate()
        }
    }

    private val openPopup = Runnable {
        val key = pressed ?: return@Runnable
        popup = buildPopup(key)
        haptic(HapticFeedbackConstants.LONG_PRESS)
        invalidate()
    }

    private fun haptic(type: Int) {
        performHapticFeedback(type)
    }

    override fun onMeasure(widthMeasureSpec: Int, heightMeasureSpec: Int) {
        val width = MeasureSpec.getSize(widthMeasureSpec)
        val height = rowHeight * layout.size + verticalGap + paddingTop + paddingBottom
        setMeasuredDimension(width, height.toInt())
    }

    override fun onSizeChanged(w: Int, h: Int, oldw: Int, oldh: Int) = placeKeys()

    private fun placeKeys() {
        if (width == 0) return
        val maxRowWeight = layout.maxOf { row -> row.sumOf { it.weight.toDouble() } }.toFloat()
        val unit = (width - paddingLeft - paddingRight) / maxRowWeight
        var index = 0
        keys = layout.flatMapIndexed { rowIndex, row ->
            val rowWidth = row.sumOf { it.weight.toDouble() }.toFloat() * unit
            val top = paddingTop + verticalGap / 2 + rowIndex * rowHeight
            var x = paddingLeft + (width - paddingLeft - paddingRight - rowWidth) / 2
            row.map { def ->
                val w = def.weight * unit
                // The touch area also covers the gap between keys.
                val hit = RectF(x, top, x + w, top + rowHeight)
                val rect = RectF(hit.left + gap / 2, hit.top + verticalGap / 2, hit.right - gap / 2, hit.bottom - verticalGap / 2)
                x += w
                PlacedKey(index++, def, rect, hit)
            }
        }
    }

    override fun onDraw(canvas: Canvas) {
        for (key in keys) drawKey(canvas, key)
        popup?.let { drawPopup(canvas, it) }
    }

    private fun drawKey(canvas: Canvas, key: PlacedKey) {
        val code = key.def.code
        val isEnter = code == KeyCode.Enter
        val shiftLocked = code == KeyCode.Shift && shiftState == ShiftState.LOCKED

        // Enter applies the expression: the main action, a high-contrast neutral.
        keyPaint.color = when {
            isEnter -> primaryColor
            key.def.isFunction -> functionKeyColor
            else -> keyColor
        }
        canvas.drawRoundRect(key.rect, corner, corner, keyPaint)
        if (shiftLocked) {
            keyPaint.color = accentTint
            canvas.drawRoundRect(key.rect, corner, corner, keyPaint)
        }
        if (!isEnter) {
            borderPaint.color = borderColor
            scratch.set(key.rect)
            scratch.inset(hairline / 2, hairline / 2)
            canvas.drawRoundRect(scratch, corner, corner, borderPaint)
        }
        if (key === pressed || key.index == accessibilityFocus) {
            keyPaint.color = if (isEnter) (primaryTextColor and 0x00FFFFFF) or 0x30000000 else pressedOverlay
            canvas.drawRoundRect(key.rect, corner, corner, keyPaint)
        }

        if (code == KeyCode.Space) {
            textPaint.textSize = labelTextSize
            textPaint.color = dimTextColor
            drawCentered(canvas, context.getString(R.string.keyboard_space), key.rect)
            return
        }

        val icon = iconFor(code)
        if (icon != null) {
            val tint = when {
                isEnter -> primaryTextColor
                code == KeyCode.Shift && shiftState != ShiftState.OFF -> accentTextColor
                else -> textColor
            }
            drawIcon(canvas, icon, key.rect, tint)
            return
        }

        val label = if (code is KeyCode.Text) caseFor(key.def.label) else key.def.label
        textPaint.textSize = if (code is KeyCode.Text) letterTextSize else labelTextSize
        textPaint.color = textColor
        drawCentered(canvas, label, key.rect)

        key.def.more.firstOrNull()?.let { hint ->
            textPaint.textSize = hintTextSize
            textPaint.color = hintColor
            val inset = context.dp(3f)
            canvas.drawText(hint, key.rect.right - inset - textPaint.measureText(hint) / 2, key.rect.top + inset + hintTextSize * 0.75f, textPaint)
        }
    }

    private fun iconFor(code: KeyCode): Int? = when (code) {
        KeyCode.Backspace -> R.drawable.ic_backspace
        KeyCode.Shift -> when (shiftState) {
            ShiftState.OFF -> R.drawable.ic_shift
            ShiftState.ONCE -> R.drawable.ic_shift_on
            ShiftState.LOCKED -> R.drawable.ic_caps_lock
        }
        KeyCode.Enter -> R.drawable.ic_done
        else -> null
    }

    private fun drawIcon(canvas: Canvas, id: Int, rect: RectF, tint: Int) {
        val icon = icons.getOrPut(id) { context.getDrawable(id)!!.mutate() }
        val h = iconHeight
        val w = h * icon.intrinsicWidth / icon.intrinsicHeight
        val left = (rect.centerX() - w / 2).toInt()
        val top = (rect.centerY() - h / 2).toInt()
        icon.setBounds(left, top, left + w.toInt(), top + h.toInt())
        icon.setTint(tint)
        icon.draw(canvas)
    }

    private fun drawCentered(canvas: Canvas, text: String, rect: RectF) {
        val baseline = rect.centerY() - (textPaint.descent() + textPaint.ascent()) / 2
        canvas.drawText(text, rect.centerX(), baseline, textPaint)
    }

    private fun drawPopup(canvas: Canvas, popup: Popup) {
        popupPaint.color = popupColor
        canvas.drawRoundRect(popup.frame, popupCorner, popupCorner, popupPaint)
        borderPaint.color = popupBorderColor
        scratch.set(popup.frame)
        scratch.inset(hairline / 2, hairline / 2)
        canvas.drawRoundRect(scratch, popupCorner, popupCorner, borderPaint)
        textPaint.textSize = letterTextSize
        popup.options.forEachIndexed { i, option ->
            val rect = popup.rects[i]
            if (i == popup.selected) {
                keyPaint.color = accentColor
                canvas.drawRoundRect(rect, corner, corner, keyPaint)
            }
            textPaint.color = if (i == popup.selected) onAccentColor else textColor
            drawCentered(canvas, caseFor(option), rect)
        }
    }

    /**
     * A row of options right above the key: the key itself first, then its variants,
     * towards the side with more room. Over the top row it covers the field above
     * (the container does not clip its children).
     */
    private fun buildPopup(key: PlacedKey): Popup {
        val options = listOf(key.def.label) + key.def.more
        val w = key.hitRect.width()
        val h = key.rect.height()
        val towardsLeft = key.hitRect.centerX() > width / 2f
        val bottom = key.rect.top - verticalGap
        val rects = options.indices.map { i ->
            val left = key.hitRect.left + (if (towardsLeft) -i else i) * w
            RectF(left, bottom - h, left + w, bottom)
        }
        val frame = RectF(rects.minOf { it.left }, bottom - h, rects.maxOf { it.right }, bottom)
        val shift = when {
            frame.left < 0f -> -frame.left
            frame.right > width -> width - frame.right
            else -> 0f
        }
        rects.forEach { it.offset(shift, 0f) }
        frame.offset(shift, 0f)
        val pad = popupCorner - corner
        rects.forEach { it.inset(pad, pad) }
        return Popup(options, rects, frame).apply { selected = if (key.def.more.isEmpty()) 0 else 1 }
    }

    /** Shift only changes Latin letters: π, ∑ and the like keep their case. */
    fun caseFor(text: String) =
        if (shiftState == ShiftState.OFF || text.length != 1 || text[0] !in 'a'..'z') text else text.uppercase()

    // A key is typed when the finger lifts (or when another finger lands, for fast
    // two-thumb typing). Backspace acts when the finger goes down and repeats.

    @SuppressLint("ClickableViewAccessibility")
    override fun onTouchEvent(event: MotionEvent): Boolean {
        when (event.actionMasked) {
            MotionEvent.ACTION_DOWN -> press(event, 0)
            MotionEvent.ACTION_POINTER_DOWN -> {
                release(commit = true)
                press(event, event.actionIndex)
            }
            MotionEvent.ACTION_MOVE -> {
                val index = event.findPointerIndex(activePointerId)
                if (index >= 0 && cursorDrag) {
                    val steps = ((event.getX(index) - dragAnchorX) / dragStep).toInt()
                    if (steps != 0) {
                        dragAnchorX += steps * dragStep
                        onCursorMove?.invoke(steps)
                        haptic(HapticFeedbackConstants.CLOCK_TICK)
                    }
                    return true
                }
                val open = popup
                if (open != null && index >= 0) {
                    val x = event.getX(index)
                    // A resting finger jitters over the key itself; keep the preselected
                    // variant until the finger really travels.
                    if (!open.travelled && abs(x - pressedX) <= hysteresis) return true
                    open.travelled = true
                    val nearest = open.rects.indices.minBy { abs(open.rects[it].centerX() - x) }
                    if (nearest != open.selected) {
                        open.selected = nearest
                        invalidate()
                    }
                    return true
                }
                val moved = index >= 0 &&
                    hypot((event.getX(index) - pressedX).toDouble(), (event.getY(index) - pressedY).toDouble()) > hysteresis
                if (moved) {
                    val key = keyAt(event.getX(index), event.getY(index))
                    if (key !== pressed) {
                        removeCallbacks(repeatBackspace)
                        removeCallbacks(openPopup)
                        removeCallbacks(startCursorDrag)
                        if (key != null && key.def.more.isNotEmpty()) postDelayed(openPopup, LONG_PRESS_MS)
                        pressed = key
                        pressedX = event.getX(index)
                        pressedY = event.getY(index)
                        invalidate()
                    }
                }
            }
            MotionEvent.ACTION_POINTER_UP ->
                if (event.getPointerId(event.actionIndex) == activePointerId) release(commit = true)
            MotionEvent.ACTION_UP -> release(commit = true)
            MotionEvent.ACTION_CANCEL -> release(commit = false)
        }
        return true
    }

    private fun press(event: MotionEvent, pointerIndex: Int) {
        activePointerId = event.getPointerId(pointerIndex)
        val x = event.getX(pointerIndex)
        val y = event.getY(pointerIndex)
        val key = keyAt(x, y)
        pressedX = x
        pressedY = y
        if (key == null) return
        pressed = key
        haptic(HapticFeedbackConstants.KEYBOARD_TAP)
        if (key.def.more.isNotEmpty()) postDelayed(openPopup, LONG_PRESS_MS)
        if (key.def.code == KeyCode.Space) postDelayed(startCursorDrag, LONG_PRESS_MS)
        if (key.def.code == KeyCode.Backspace) {
            onKey?.invoke(key.def)
            postDelayed(repeatBackspace, REPEAT_DELAY_MS)
        }
        invalidate()
    }

    private fun release(commit: Boolean) {
        removeCallbacks(repeatBackspace)
        removeCallbacks(openPopup)
        removeCallbacks(startCursorDrag)
        val key = pressed
        val open = popup
        val dragged = cursorDrag
        popup = null
        cursorDrag = false
        pressed = null
        activePointerId = MotionEvent.INVALID_POINTER_ID
        when {
            dragged -> Unit // The space bar moved the cursor; nothing is typed.
            open != null -> if (commit) {
                val option = open.options[open.selected]
                onKey?.invoke(KeyDef(KeyCode.Text(option), option))
            }
            commit && key != null && key.def.code != KeyCode.Backspace -> onKey?.invoke(key.def)
        }
        invalidate()
    }

    private fun keyAt(x: Float, y: Float): PlacedKey? = keys.firstOrNull { it.hitRect.contains(x, y) }

    override fun onDetachedFromWindow() {
        removeCallbacks(repeatBackspace)
        removeCallbacks(openPopup)
        removeCallbacks(startCursorDrag)
        super.onDetachedFromWindow()
    }

    // Accessibility: each key is a virtual button, read by explore-by-touch and
    // pressed with a double tap.

    private var accessibilityFocus = -1
    private var hovered = -1

    fun describe(def: KeyDef): String = when (val code = def.code) {
        is KeyCode.Text -> context.getString(R.string.insert_literal, caseFor(code.value))
        KeyCode.Shift -> context.getString(
            if (shiftState == ShiftState.OFF) R.string.keyboard_uppercase else R.string.keyboard_lowercase,
        )
        KeyCode.Backspace -> context.getString(R.string.backspace)
        KeyCode.Space -> context.getString(R.string.insert_space)
        KeyCode.Enter -> context.getString(R.string.apply)
        KeyCode.ToSymbols -> context.getString(R.string.keyboard_symbols)
        KeyCode.ToLetters -> context.getString(R.string.keyboard_letters)
    }

    private val provider = object : AccessibilityNodeProvider() {
        override fun createAccessibilityNodeInfo(virtualViewId: Int): AccessibilityNodeInfo? {
            if (virtualViewId == HOST_VIEW_ID) {
                @Suppress("DEPRECATION")
                val info = AccessibilityNodeInfo.obtain(this@KeyboardView)
                onInitializeAccessibilityNodeInfo(info)
                keys.forEach { info.addChild(this@KeyboardView, it.index) }
                return info
            }
            val key = keys.getOrNull(virtualViewId) ?: return null
            @Suppress("DEPRECATION")
            val info = AccessibilityNodeInfo.obtain(this@KeyboardView, virtualViewId)
            info.setParent(this@KeyboardView)
            info.packageName = context.packageName
            info.className = android.widget.Button::class.java.name
            info.contentDescription = describe(key.def)
            val bounds = Rect()
            key.rect.roundOut(bounds)
            @Suppress("DEPRECATION")
            info.setBoundsInParent(bounds)
            val location = IntArray(2)
            getLocationOnScreen(location)
            bounds.offset(location[0], location[1])
            info.setBoundsInScreen(bounds)
            info.isEnabled = true
            info.isClickable = true
            info.isVisibleToUser = true
            info.isAccessibilityFocused = accessibilityFocus == virtualViewId
            info.addAction(AccessibilityNodeInfo.AccessibilityAction.ACTION_CLICK)
            info.addAction(
                if (accessibilityFocus == virtualViewId) AccessibilityNodeInfo.AccessibilityAction.ACTION_CLEAR_ACCESSIBILITY_FOCUS
                else AccessibilityNodeInfo.AccessibilityAction.ACTION_ACCESSIBILITY_FOCUS,
            )
            return info
        }

        override fun performAction(virtualViewId: Int, action: Int, arguments: Bundle?): Boolean {
            if (virtualViewId == HOST_VIEW_ID) return performAccessibilityAction(action, arguments)
            val key = keys.getOrNull(virtualViewId) ?: return false
            return when (action) {
                AccessibilityNodeInfo.ACTION_CLICK -> {
                    onKey?.invoke(key.def)
                    send(virtualViewId, AccessibilityEvent.TYPE_VIEW_CLICKED)
                    true
                }
                AccessibilityNodeInfo.ACTION_ACCESSIBILITY_FOCUS -> {
                    if (accessibilityFocus != virtualViewId) {
                        val previous = accessibilityFocus
                        accessibilityFocus = virtualViewId
                        send(previous, AccessibilityEvent.TYPE_VIEW_ACCESSIBILITY_FOCUS_CLEARED)
                        send(virtualViewId, AccessibilityEvent.TYPE_VIEW_ACCESSIBILITY_FOCUSED)
                        invalidate()
                    }
                    true
                }
                AccessibilityNodeInfo.ACTION_CLEAR_ACCESSIBILITY_FOCUS -> {
                    if (accessibilityFocus == virtualViewId) {
                        accessibilityFocus = -1
                        send(virtualViewId, AccessibilityEvent.TYPE_VIEW_ACCESSIBILITY_FOCUS_CLEARED)
                        invalidate()
                    }
                    true
                }
                else -> false
            }
        }
    }

    override fun getAccessibilityNodeProvider(): AccessibilityNodeProvider = provider

    override fun dispatchHoverEvent(event: MotionEvent): Boolean {
        val manager = context.getSystemService(AccessibilityManager::class.java)
        if (manager?.isTouchExplorationEnabled != true) return super.dispatchHoverEvent(event)
        val key = if (event.actionMasked == MotionEvent.ACTION_HOVER_EXIT) -1 else keyAt(event.x, event.y)?.index ?: -1
        if (key != hovered) {
            send(hovered, AccessibilityEvent.TYPE_VIEW_HOVER_EXIT)
            hovered = key
            send(key, AccessibilityEvent.TYPE_VIEW_HOVER_ENTER)
        }
        return true
    }

    private fun send(virtualViewId: Int, type: Int) {
        val key = keys.getOrNull(virtualViewId) ?: return
        if (context.getSystemService(AccessibilityManager::class.java)?.isEnabled != true) return
        @Suppress("DEPRECATION")
        val event = AccessibilityEvent.obtain(type)
        event.packageName = context.packageName
        event.className = android.widget.Button::class.java.name
        event.contentDescription = describe(key.def)
        event.setSource(this, virtualViewId)
        parent?.requestSendAccessibilityEvent(this, event)
    }

    private companion object {
        const val LONG_PRESS_MS = 300L
        const val REPEAT_DELAY_MS = 400L
        const val REPEAT_INTERVAL_MS = 50L
        const val HOST_VIEW_ID = AccessibilityNodeProvider.HOST_VIEW_ID
    }
}
