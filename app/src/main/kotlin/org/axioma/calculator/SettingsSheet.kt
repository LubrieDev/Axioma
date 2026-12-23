// SPDX-License-Identifier: GPL-3.0-only
package org.axioma.calculator

import android.annotation.SuppressLint
import android.app.Activity
import android.app.Dialog
import android.content.res.ColorStateList
import android.os.Build
import android.view.Gravity
import android.view.View
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.view.Window
import android.view.accessibility.AccessibilityNodeInfo
import android.widget.FrameLayout
import android.widget.ImageButton
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.Switch
import android.widget.TextView

/**
 * Preferences and credits, two pages of one Ordo modal laid out like the dialogs of
 * ADB Scan: a centred title between back and close, and titled groups of cards.
 */
class SettingsSheet(
    private val activity: Activity,
    private val settings: CalculatorSettings,
    private val onChange: () -> Unit,
) : Dialog(activity) {
    private val back: ImageButton
    private val title: TextView
    private val scroll: ScrollView

    init {
        requestWindowFeature(Window.FEATURE_NO_TITLE)
        val edge = activity.px(8f)
        val button = activity.px(40f)
        back = activity.iconButton(R.drawable.ic_back, R.string.back).apply { setOnClickListener { showSettings() } }
        title = activity.label("", 17f).apply {
            typeface = activity.controlFace
            gravity = Gravity.CENTER
            heading()
        }
        val header = FrameLayout(activity).apply {
            setPadding(edge, edge, edge, 0)
            addView(title, FrameLayout.LayoutParams(MATCH_PARENT, button))
            addView(back, FrameLayout.LayoutParams(button, button, Gravity.START))
            addView(
                activity.iconButton(R.drawable.ic_close, R.string.close).apply { setOnClickListener { dismiss() } },
                FrameLayout.LayoutParams(button, button, Gravity.END),
            )
        }
        scroll = ScrollView(activity).apply { isVerticalFadingEdgeEnabled = true }
        setContentView(
            column().apply {
                background = activity.surface(activity.getColor(R.color.window_bg), 14f, activity.getColor(R.color.border_strong))
                clipToOutline = true
                addView(header)
                addView(scroll)
            },
        )
        showSettings()
    }

    override fun show() {
        super.show()
        val width = minOf(activity.px(420f), activity.resources.displayMetrics.widthPixels - activity.px(32f))
        floating(Gravity.CENTER, width)
    }

    /** A dialog, unlike an activity, still routes the back gesture here by itself. */
    @SuppressLint("GestureBackNavigation")
    @Deprecated("Deprecated in Java")
    override fun onBackPressed() {
        if (back.visibility == View.VISIBLE) showSettings() else dismiss()
    }

    private fun page(name: Int, inner: Boolean, content: LinearLayout) {
        title.setText(name)
        back.visibility = if (inner) View.VISIBLE else View.GONE
        content.setPadding(activity.px(16f), 0, activity.px(16f), activity.px(16f))
        scroll.removeAllViews()
        scroll.addView(content)
        scroll.scrollTo(0, 0)
    }

    private fun showSettings() = page(
        R.string.settings,
        false,
        column().apply {
            group(R.string.settings_calculation) {
                val format = choice(
                    R.drawable.ic_fraction,
                    R.string.result_format,
                    listOf(activity.getString(R.string.result_exact), activity.getString(R.string.result_numerical)),
                    if (settings.exactResults) 0 else 1,
                    R.string.result_format_help,
                ) { settings.exactResults = it == 0 }
                format.options[0].id = R.id.result_exact
                format.options[1].id = R.id.result_numerical
                val digits = CalculatorSettings.DIGITS
                choice(R.drawable.ic_sliders, R.string.digits, digits.map(Int::toString), digits.indexOf(settings.digits), R.string.digits_help) {
                    settings.digits = digits[it]
                }
                choice(
                    R.drawable.ic_angle,
                    R.string.angle_unit,
                    listOf(activity.getString(R.string.radians), activity.getString(R.string.degrees)),
                    if (settings.degrees) 1 else 0,
                ) { settings.degrees = it == 1 }
                toggle(R.drawable.ic_history, R.string.keep_history, R.string.keep_history_help, settings.keepHistory) { settings.keepHistory = it }
            }
            group(R.string.settings_app) {
                val theme = OrdoSegmented(activity, listOf(R.string.theme_system, R.string.theme_light, R.string.theme_dark).map(activity::getString))
                theme.select(settings.theme.ordinal)
                theme.onSelect = { Appearance.useTheme(activity, CalculatorSettings.Theme.entries[it]) }
                titled(R.drawable.ic_palette, R.string.theme, theme)
                val names = listOf(R.string.theme_system, R.string.language_english, R.string.language_spanish)
                val language = OrdoSegmented(activity, names.map(activity::getString)).apply { id = R.id.language }
                language.select(Appearance.LANGUAGES.indexOf(Appearance.language(activity)).coerceAtLeast(0))
                language.onSelect = { Appearance.useLanguage(activity, Appearance.LANGUAGES[it]) }
                titled(R.drawable.ic_globe, R.string.language, language)
                toggle(R.drawable.ic_vibrate, R.string.haptics, null, settings.haptics) { settings.haptics = it }
                toggle(R.drawable.ic_sun, R.string.keep_screen_on, null, settings.keepScreenOn) { settings.keepScreenOn = it }
            }
            group(R.string.settings_about) {
                val row = row(activity.getString(R.string.credits), icon = R.drawable.ic_book).apply {
                    addView(
                        ImageView(activity).apply {
                            setImageResource(R.drawable.ic_chevron)
                            imageTintList = ColorStateList.valueOf(activity.getColor(R.color.text_dim))
                        },
                        LinearLayout.LayoutParams(activity.px(24f), activity.px(24f)),
                    )
                    background = activity.control(0, 12f)
                    isClickable = true
                    isFocusable = true
                    setOnClickListener { showCredits() }
                }
                item(row)
                val versions = activity.getString(R.string.about_versions, BuildConfig.VERSION_NAME, NativeCalculator.version)
                item(row(activity.getString(R.string.version), versions, R.drawable.ic_tag))
            }
        },
    )

    private fun showCredits() = page(
        R.string.credits,
        true,
        column().apply {
            for ((heading, entries) in listOf(
                R.string.credits_inspiration to R.array.credits_inspiration,
                R.string.credits_own to R.array.credits_own,
                R.string.credits_components to R.array.credits_components,
                R.string.credits_license to R.array.credits_license,
            )) {
                group(heading) { activity.resources.getStringArray(entries).forEach { item(row(it)) } }
            }
        },
    )

    private fun View.heading() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) isAccessibilityHeading = true
    }

    private fun column() = LinearLayout(activity).apply { orientation = LinearLayout.VERTICAL }

    private fun LinearLayout.group(name: Int, fill: LinearLayout.() -> Unit) {
        addView(
            activity.label(activity.getString(name), 15f).apply {
                typeface = activity.controlFace
                heading()
            },
            LinearLayout.LayoutParams(WRAP_CONTENT, WRAP_CONTENT).apply {
                topMargin = activity.px(16f)
                bottomMargin = activity.px(8f)
            },
        )
        addView(
            column().apply {
                background = activity.surface(activity.getColor(R.color.card_bg), 12f, activity.getColor(R.color.border))
                clipToOutline = true
                fill()
            },
            LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT),
        )
    }

    private fun LinearLayout.item(view: View) {
        if (childCount > 0) addView(activity.hairline(), LinearLayout.LayoutParams(MATCH_PARENT, 1))
        addView(view, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT))
    }

    private fun row(text: String, detail: String? = null, icon: Int? = null) = LinearLayout(activity).apply {
        gravity = Gravity.CENTER_VERTICAL
        minimumHeight = activity.px(48f)
        setPadding(activity.px(14f), activity.px(8f), activity.px(14f), activity.px(8f))
        icon?.let { addView(activity.glyph(it), iconSize()) }
        val words = column()
        words.addView(activity.label(text, 15f))
        detail?.let { words.addView(help(it)) }
        addView(words, LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f).apply { marginEnd = activity.px(12f) })
    }

    private fun iconSize() = LinearLayout.LayoutParams(activity.px(24f), activity.px(20f)).apply { marginEnd = activity.px(12f) }

    private fun help(text: String) = activity.label(text, 13f, R.color.text_dim).apply { setLineSpacing(0f, 1.1f) }

    private fun LinearLayout.titled(icon: Int, name: Int, control: View, detail: Int? = null) = item(
        column().apply {
            setPadding(activity.px(14f), activity.px(12f), activity.px(14f), activity.px(14f))
            addView(
                LinearLayout(activity).apply {
                    gravity = Gravity.CENTER_VERTICAL
                    addView(activity.glyph(icon), iconSize())
                    addView(activity.label(activity.getString(name), 15f))
                },
            )
            addView(control, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT).apply { topMargin = activity.px(8f) })
            detail?.let {
                addView(help(activity.getString(it)), LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT).apply { topMargin = activity.px(8f) })
            }
        },
    )

    private fun LinearLayout.choice(icon: Int, name: Int, options: List<String>, selected: Int, detail: Int? = null, save: (Int) -> Unit): OrdoSegmented {
        val control = OrdoSegmented(activity, options)
        control.select(selected)
        control.onSelect = {
            save(it)
            onChange()
        }
        titled(icon, name, control, detail)
        return control
    }

    private fun LinearLayout.toggle(icon: Int, name: Int, detail: Int?, checked: Boolean, save: (Boolean) -> Unit) {
        val switch = OrdoSwitch(activity, checked)
        item(
            row(activity.getString(name), detail?.let(activity::getString), icon).apply {
                addView(switch)
                background = activity.control(0, 12f)
                isClickable = true
                isFocusable = true
                setOnClickListener {
                    switch.toggle()
                    save(switch.isChecked)
                    onChange()
                }
                accessibilityDelegate = object : View.AccessibilityDelegate() {
                    override fun onInitializeAccessibilityNodeInfo(host: View, info: AccessibilityNodeInfo) {
                        super.onInitializeAccessibilityNodeInfo(host, info)
                        info.className = Switch::class.java.name
                        info.isCheckable = true
                        @Suppress("DEPRECATION")
                        info.isChecked = switch.isChecked
                    }
                }
            },
        )
    }
}
