package com.parem.launcher.helper

import android.content.Context
import androidx.appcompat.app.AppCompatDelegate
import androidx.work.CoroutineWorker
import androidx.work.WorkerParameters
import com.parem.launcher.data.Constants
import com.parem.launcher.data.Prefs

class ThemeScheduleWorker(appContext: Context, workerParams: WorkerParameters) :
    CoroutineWorker(appContext, workerParams) {

    override suspend fun doWork(): Result {
        val mode = ThemeScheduleManager.getMode(applicationContext)

        if (mode == Constants.ThemeScheduleMode.MANUAL) {
            return Result.success()
        }

        val shouldBeDark = try {
            ThemeScheduleManager.shouldBeDark(applicationContext)
        } catch (e: Exception) {
            CrashReporter.reportNonFatal("ThemeScheduleWorker: Failed to determine theme schedule", e)
            return Result.success()
        }

        // Only a fixed light or dark choice flips; follow-system is left alone
        val prefs = Prefs(applicationContext)
        when {
            prefs.appTheme == AppCompatDelegate.MODE_NIGHT_YES && !shouldBeDark -> prefs.appTheme = AppCompatDelegate.MODE_NIGHT_NO
            prefs.appTheme == AppCompatDelegate.MODE_NIGHT_NO && shouldBeDark -> prefs.appTheme = AppCompatDelegate.MODE_NIGHT_YES
        }

        return Result.success()
    }
}
