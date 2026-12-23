// SPDX-License-Identifier: GPL-3.0-only
package org.axioma.calculator

import android.app.Activity
import android.os.Build
import android.os.Bundle
import android.os.SystemClock
import android.view.ViewTreeObserver

/** A brief branded launch using the platform starting window, with no extra activity. */
object LaunchScreen {
    private const val DISPLAY_MILLIS = 500L

    fun install(activity: Activity, state: Bundle?) {
        if (state != null) return
        val deadline = SystemClock.uptimeMillis() + DISPLAY_MILLIS
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            activity.splashScreen.setOnExitAnimationListener { splash ->
                splash.postDelayed(splash::remove, (deadline - SystemClock.uptimeMillis()).coerceAtLeast(0))
            }
        } else {
            val decor = activity.window.decorView
            decor.viewTreeObserver.addOnPreDrawListener(object : ViewTreeObserver.OnPreDrawListener {
                override fun onPreDraw(): Boolean {
                    if (SystemClock.uptimeMillis() < deadline) {
                        decor.postInvalidateOnAnimation()
                        return false
                    }
                    decor.viewTreeObserver.removeOnPreDrawListener(this)
                    return true
                }
            })
        }
    }
}
