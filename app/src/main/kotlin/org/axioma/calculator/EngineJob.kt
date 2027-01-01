// SPDX-License-Identifier: GPL-3.0-only
package org.axioma.calculator

import android.os.Handler
import android.os.Looper
import java.util.concurrent.FutureTask
import java.util.concurrent.LinkedBlockingQueue
import java.util.concurrent.ThreadPoolExecutor
import java.util.concurrent.TimeUnit
import java.util.concurrent.TimeoutException

/** One calculation away from the main thread, where a long one would freeze the screen. */
class EngineJob(
    private val source: String,
    private val degrees: Boolean,
    private val exact: Boolean,
    private val digits: Int,
    private val stored: Map<String, String>,
    private val onDone: (EngineJob) -> Unit,
) {
    private val task = object : FutureTask<Result<CalculationResult>>({
        runCatching { NativeCalculator.calculateMode(source, degrees, exact, digits, stored) }
    }) {
        override fun done() {
            if (!isCancelled) MAIN.post { onDone(this@EngineJob) }
        }
    }

    fun start() = ENGINE.execute(task)

    /** Only a job still waiting for its turn is saved; the engine cannot stop halfway. */
    fun cancel() {
        task.cancel(false)
    }

    fun answers(source: String, degrees: Boolean, exact: Boolean, digits: Int, stored: Map<String, String>) =
        !task.isCancelled && this.source == source && this.degrees == degrees && this.exact == exact && this.digits == digits && this.stored == stored

    /** The outcome if it is ready within this time. */
    fun await(millis: Long): Result<CalculationResult>? = try {
        task.get(millis, TimeUnit.MILLISECONDS)
    } catch (_: TimeoutException) {
        null
    }

    companion object {
        /** As much as the main thread has: the engine recurses, and other threads get far less. */
        private const val STACK_BYTES = 8L * 1024 * 1024
        private val MAIN = Handler(Looper.getMainLooper())

        // Two, so that an abandoned long calculation does not hold back the next one.
        private val ENGINE = ThreadPoolExecutor(2, 2, 10, TimeUnit.SECONDS, LinkedBlockingQueue()) { work ->
            Thread(null, work, "axioma-engine", STACK_BYTES).apply { isDaemon = true }
        }.apply { allowCoreThreadTimeOut(true) }

        /** Any other work for the engine; the answer comes back on the main thread. */
        fun <T> run(work: () -> T, done: (Result<T>) -> Unit) = ENGINE.execute {
            val result = runCatching(work)
            MAIN.post { done(result) }
        }

        /** The answer if it is ready within this time, or null. */
        fun <T> within(millis: Long, work: () -> T): T? {
            val task = FutureTask(work)
            ENGINE.execute(task)
            return try {
                task.get(millis, TimeUnit.MILLISECONDS)
            } catch (_: TimeoutException) {
                null
            }
        }
    }
}
