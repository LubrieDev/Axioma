// SPDX-License-Identifier: GPL-3.0-only
package org.axioma.calculator

import android.app.Activity
import android.app.LocaleManager
import android.app.UiModeManager
import android.content.Context
import android.content.res.Configuration
import android.os.Build
import android.os.LocaleList
import java.util.Locale

/**
 * The theme and the language chosen for Axioma alone. The system keeps the theme since
 * Android 12 and the language since Android 13; before, each activity applies them.
 */
object Appearance {
    /** Language tags in the order of the setting; the empty one follows the phone. */
    val LANGUAGES = listOf("", "en", "es")

    /** Call from `attachBaseContext`, before the activity reads any resource. */
    fun attach(activity: Activity, base: Context) {
        val settings = CalculatorSettings(base)
        val change = Configuration()
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.S) {
            when (settings.theme) {
                CalculatorSettings.Theme.SYSTEM -> Unit
                CalculatorSettings.Theme.LIGHT -> change.uiMode = Configuration.UI_MODE_NIGHT_NO
                CalculatorSettings.Theme.DARK -> change.uiMode = Configuration.UI_MODE_NIGHT_YES
            }
        }
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU && settings.language.isNotEmpty()) {
            change.setLocale(Locale.forLanguageTag(settings.language))
        }
        if (change == Configuration()) return
        // Zero means "not overridden"; the constructor sets 1.
        change.fontScale = 0f
        activity.applyOverrideConfiguration(change)
    }

    fun useTheme(activity: Activity, theme: CalculatorSettings.Theme) {
        CalculatorSettings(activity).theme = theme
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.S) return activity.recreate()
        activity.getSystemService(UiModeManager::class.java).setApplicationNightMode(
            when (theme) {
                CalculatorSettings.Theme.SYSTEM -> UiModeManager.MODE_NIGHT_AUTO
                CalculatorSettings.Theme.LIGHT -> UiModeManager.MODE_NIGHT_NO
                CalculatorSettings.Theme.DARK -> UiModeManager.MODE_NIGHT_YES
            },
        )
    }

    /** The phone's own settings can change it too, so the system is asked where it keeps it. */
    fun language(context: Context): String {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU) return CalculatorSettings(context).language
        val chosen = context.getSystemService(LocaleManager::class.java).applicationLocales
        return if (chosen.isEmpty) "" else chosen[0].language
    }

    fun useLanguage(activity: Activity, tag: String) {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU) {
            CalculatorSettings(activity).language = tag
            return activity.recreate()
        }
        activity.getSystemService(LocaleManager::class.java).applicationLocales = LocaleList.forLanguageTags(tag)
    }
}
