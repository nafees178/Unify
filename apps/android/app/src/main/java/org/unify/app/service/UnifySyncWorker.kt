package org.unify.app.service

import android.content.Context
import androidx.work.CoroutineWorker
import androidx.work.WorkerParameters

/**
 * Deferrable WorkManager worker for M07/M09 one-way backup & M20 outbox retries (§2 A05).
 * Respects OS Doze, charging/unmetered constraints, and job quotas without permanent FGS hacks.
 */
class UnifySyncWorker(
    appContext: Context,
    params: WorkerParameters,
) : CoroutineWorker(appContext, params) {
    override suspend fun doWork(): Result {
        // Deferrable sync checkpoint placeholder; only runs when constraints & grants are active.
        return Result.success()
    }
}
