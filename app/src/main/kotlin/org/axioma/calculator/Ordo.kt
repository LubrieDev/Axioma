// SPDX-License-Identifier: GPL-3.0-only
package org.axioma.calculator

import android.content.Context
import android.content.res.ColorStateList
import android.graphics.Rect
import android.graphics.Typeface
import android.graphics.drawable.ColorDrawable
import android.graphics.drawable.GradientDrawable
import android.graphics.drawable.RippleDrawable
import android.graphics.fonts.Font
import android.graphics.fonts.FontFamily
import android.os.Build
import android.util.TypedValue
import android.view.Gravity
import android.view.View
import android.view.WindowInsets
import android.widget.ImageButton
import android.widget.ImageView
import android.widget.TextView

// Ordo design system, as Tactus and ADB Scan use it: neutral surfaces, 1 px lines
// instead of shadows, radius 8 on controls and 12/14 on cards and modals, and the
// terracotta accent only for what is active.

internal fun Context.dp(value: Float): Float = value * resources.displayMetrics.density

internal fun Context.px(value: Float): Int = Math.round(dp(value))

internal fun Context.sp(value: Float): Float =
    TypedValue.applyDimension(TypedValue.COMPLEX_UNIT_SP, value, resources.displayMetrics)

private val faces = HashMap<Int, Typeface>()

/** Fluvent has no Greek yet, so π comes from the system font named by [fallback]. */
private fun Context.face(font: Int, fallback: String): Typeface = faces.getOrPut(font) {
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
        val family = FontFamily.Builder(Font.Builder(resources, font).build()).build()
        Typeface.CustomFallbackBuilder(family).setSystemFallback(fallback).build()
    } else {
        resources.getFont(font)
    }
}

/** Keys, the source editor, menus and messages: a sans, to match the icons. */
internal val Context.textFace: Typeface get() = face(R.font.fluvent_sans, "sans-serif")

/** Controls and titles, at Ordo's weight 500. */
internal val Context.controlFace: Typeface get() = face(R.font.fluvent_sans_medium, "sans-serif")

internal fun Context.surface(fill: Int, radiusDp: Float, line: Int = 0): GradientDrawable =
    GradientDrawable().apply {
        setColor(fill)
        cornerRadius = dp(radiusDp)
        if (line != 0) setStroke(px(1f).coerceAtLeast(1), line)
    }

/** A pressable surface: the pressed state is a layer over the fill, as in Ordo. */
internal fun Context.control(fill: Int, radiusDp: Float, line: Int = 0): RippleDrawable {
    val mask = GradientDrawable().apply {
        setColor(0xFFFFFFFF.toInt())
        cornerRadius = dp(radiusDp)
    }
    return RippleDrawable(ColorStateList.valueOf(getColor(R.color.pressed_overlay)), surface(fill, radiusDp, line), mask)
}

internal fun Context.label(text: CharSequence, sizeSp: Float, color: Int = R.color.text): TextView =
    TextView(this).apply {
        this.text = text
        typeface = textFace
        setTextSize(TypedValue.COMPLEX_UNIT_SP, sizeSp)
        setTextColor(getColor(color))
    }

/** A still icon beside a text, 20 tall as in Ordo's rows. */
internal fun Context.glyph(icon: Int, color: Int = R.color.text_dim): ImageView =
    ImageView(this).apply {
        setImageResource(icon)
        imageTintList = ColorStateList.valueOf(getColor(color))
        importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_NO
    }

/** Regular (field fill and line) or primary (high-contrast neutral) button, 32 tall. */
internal fun Context.button(text: Int, primary: Boolean = false): TextView =
    label(getString(text), 15f, if (primary) R.color.primary_text else R.color.text).apply {
        gravity = Gravity.CENTER
        typeface = controlFace
        setPadding(px(14f), 0, px(14f), 0)
        minWidth = px(64f)
        background = if (primary) control(getColor(R.color.primary_bg), 8f)
        else control(getColor(R.color.field_bg), 8f, getColor(R.color.border))
        isClickable = true
        isFocusable = true
        contentDescription = getString(text)
    }

/** A borderless icon button; hover and pressed states are layers. */
internal fun Context.iconButton(icon: Int, description: Int, tint: Int = R.color.text_dim): ImageButton =
    ImageButton(this).apply {
        setImageResource(icon)
        imageTintList = ColorStateList.valueOf(getColor(tint))
        scaleType = ImageView.ScaleType.CENTER_INSIDE
        setPadding(px(8f), px(8f), px(8f), px(8f))
        background = control(0, 8f)
        contentDescription = getString(description)
        tooltipText = getString(description)
        stateListAnimator = null
    }

internal fun Context.hairline(): View = View(this).apply { setBackgroundColor(getColor(R.color.border)) }

internal fun transparent() = ColorDrawable(0)

/** System bar insets, which every window here pads by itself since targetSdk 35. */
@Suppress("DEPRECATION")
internal fun WindowInsets.bars(): Rect =
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
        getInsets(WindowInsets.Type.systemBars() or WindowInsets.Type.displayCutout()).let { Rect(it.left, it.top, it.right, it.bottom) }
    } else {
        Rect(systemWindowInsetLeft, systemWindowInsetTop, systemWindowInsetRight, systemWindowInsetBottom)
    }

/** A bottom sheet: modal radius 14 on the top corners only, with its line. */
internal fun Context.sheet(fill: Int): GradientDrawable = GradientDrawable().apply {
    setColor(fill)
    val r = dp(14f)
    cornerRadii = floatArrayOf(r, r, r, r, 0f, 0f, 0f, 0f)
    setStroke(px(1f).coerceAtLeast(1), getColor(R.color.border_strong))
}
