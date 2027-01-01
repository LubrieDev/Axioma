// SPDX-License-Identifier: GPL-3.0-only
package org.axioma.calculator

import android.content.Context
import org.axioma.engine.Notice
import org.json.JSONArray
import org.json.JSONException
import org.json.JSONObject

/** Persistent on-device preferences, independent of activity state. */
class CalculatorSettings(private val context: Context) {
    private val preferences = context.getSharedPreferences("calculator_settings", Context.MODE_PRIVATE)
    var exactResults: Boolean
        get() = preferences.getBoolean("exact_results", true)
        set(value) = preferences.edit().putBoolean("exact_results", value).apply()
    var degrees: Boolean
        // Before 0.2 the angle unit lived in the activity's own preferences.
        get() = if (preferences.contains("degrees")) preferences.getBoolean("degrees", false)
        else context.getSharedPreferences("MainActivity", Context.MODE_PRIVATE).getBoolean("degrees", false)
        set(value) = preferences.edit().putBoolean("degrees", value).apply()

    /** Significant digits of a decimal on the display. */
    var digits: Int
        get() = preferences.getInt("digits", 30).takeIf { it in DIGITS } ?: 30
        set(value) = preferences.edit().putInt("digits", value).apply()
    var theme: Theme
        get() = Theme.entries.getOrElse(preferences.getInt("theme", 0)) { Theme.SYSTEM }
        set(value) = preferences.edit().putInt("theme", value.ordinal).apply()

    /** Used only before Android 13; see [Appearance]. */
    var language: String
        get() = preferences.getString("language", "") ?: ""
        set(value) = preferences.edit().putString("language", value).apply()
    var keepHistory: Boolean
        get() = preferences.getBoolean("keep_history", true)
        set(value) = preferences.edit().putBoolean("keep_history", value).apply()
    var haptics: Boolean
        get() = preferences.getBoolean("haptics", true)
        set(value) = preferences.edit().putBoolean("haptics", value).apply()
    var keepScreenOn: Boolean
        get() = preferences.getBoolean("keep_screen_on", false)
        set(value) = preferences.edit().putBoolean("keep_screen_on", value).apply()

    /** What was last drawn, as written. */
    var curves: List<String>
        get() = try {
            JSONArray(preferences.getString("curves", "[]")).let { array -> List(array.length()) { array.getString(it) } }
        } catch (_: JSONException) {
            emptyList()
        }
        set(value) = preferences.edit().putString("curves", JSONArray(value).toString()).apply()

    /** What the letters of the graph other than x and y were last worth. */
    var letters: Map<String, Double>
        get() = try {
            JSONObject(preferences.getString("letters", "{}")!!).let { saved -> saved.keys().asSequence().associateWith { saved.getDouble(it) } }
        } catch (_: JSONException) {
            emptyMap()
        }
        set(value) = preferences.edit().putString("letters", JSONObject(value).toString()).apply()

    /** Values kept with `5→a`, in calculator syntax. */
    var stored: Map<String, String>
        get() = try {
            JSONObject(preferences.getString("stored", "{}")!!).let { saved -> saved.keys().asSequence().associateWith { saved.getString(it) } }
        } catch (_: JSONException) {
            emptyMap()
        }
        set(value) = preferences.edit().putString("stored", JSONObject(value).toString()).apply()

    enum class Theme { SYSTEM, LIGHT, DARK }

    companion object {
        val DIGITS = listOf(6, 10, 15, 30)
    }
}

/** Bounded on-device history. No network services or database libraries. */
class CalculationHistory(context: Context) {
    class Entry(@JvmField val expression: String, @JvmField val result: CalculationResult, @JvmField val degrees: Boolean)

    private val preferences = context.getSharedPreferences("calculation_history", Context.MODE_PRIVATE)

    fun entries(): List<Entry> {
        val entries = ArrayList<Entry>()
        try {
            val array = JSONArray(preferences.getString("entries", "[]"))
            for (i in 0 until minOf(array.length(), LIMIT)) {
                val entry = array.getJSONObject(i)
                val precise = entry.optString("precise", "")
                val display = entry.optString("display", "")
                // Older records hold only decimals. They stay readable; opening any
                // entry reevaluates its source with the current engine.
                val result = CalculationResult(
                    entry.optString("exact", ""), precise, display, entry.optString("continuation", precise),
                    entry.optString("text", display), entry.optString("latex", MathText.number(display)), entry.optBoolean("exactDisplay", false),
                    Notice.entries.firstOrNull { it.name == entry.optString("notice") } ?: Notice.NONE,
                )
                entries += Entry(entry.getString("expression"), result, entry.getBoolean("degrees"))
            }
        } catch (_: JSONException) {
            // A malformed saved history must not keep the calculator from opening.
        }
        return entries
    }

    fun record(expression: String, value: CalculationResult, degrees: Boolean) {
        val previous = entries().toMutableList()
        previous.firstOrNull()?.let {
            if (it.expression == expression && it.result.exact == value.exact &&
                it.result.precise == value.precise && it.degrees == degrees
            ) return
        }
        previous.add(0, Entry(expression, value, degrees))
        val array = JSONArray()
        for (entry in previous.take(LIMIT)) {
            val r = entry.result
            array.put(
                JSONObject()
                    .put("expression", entry.expression).put("degrees", entry.degrees)
                    .put("exact", r.exact).put("precise", r.precise).put("display", r.display)
                    .put("continuation", r.continuation).put("text", r.text).put("latex", r.latex)
                    .put("exactDisplay", r.exactDisplay).put("notice", r.notice.name),
            )
        }
        preferences.edit().putString("entries", array.toString()).apply()
    }

    fun clear() = preferences.edit().remove("entries").apply()

    private companion object {
        const val LIMIT = 50
    }
}
