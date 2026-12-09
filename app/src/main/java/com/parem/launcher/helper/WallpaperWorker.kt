package com.parem.launcher.helper

import android.content.Context
import android.util.Log
import androidx.appcompat.app.AppCompatDelegate
import androidx.work.CoroutineWorker
import androidx.work.WorkerParameters
import com.parem.launcher.data.Constants
import com.parem.launcher.data.Prefs

class WallpaperWorker(appContext: Context, workerParams: WorkerParameters) : CoroutineWorker(appContext, workerParams) {

    override suspend fun doWork(): Result {
        if (runAttemptCount > 3) {
            Log.e("WallpaperWorker", "Max retries exceeded, giving up until next period")
            return Result.failure()
        }

        val prefs = Prefs(applicationContext)
        if (!isParemDefault(applicationContext) || !prefs.dailyWallpaper) return Result.success()
        val wallpaperUrl = getTodaysWallpaper(checkWallpaperType(prefs), prefs.firstOpenTime)
        if (prefs.dailyWallpaperUrl == wallpaperUrl) return Result.success()
        if (setWallpaper(applicationContext, wallpaperUrl)) {
            prefs.dailyWallpaperUrl = wallpaperUrl
            return Result.success()
        }
        Log.w("WallpaperWorker", "Wallpaper update failed, retrying")
        return Result.retry()
    }

    private fun checkWallpaperType(prefs: Prefs): String {
        val dark = when (prefs.appTheme) {
            AppCompatDelegate.MODE_NIGHT_YES -> true
            AppCompatDelegate.MODE_NIGHT_NO -> false
            else -> applicationContext.isDarkThemeOn()
        }
        return if (dark) Constants.WALL_TYPE_DARK else Constants.WALL_TYPE_LIGHT
    }
}
