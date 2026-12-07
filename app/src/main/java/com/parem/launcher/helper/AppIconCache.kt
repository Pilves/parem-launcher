package com.parem.launcher.helper

import android.content.Context
import android.graphics.Bitmap
import android.graphics.drawable.BitmapDrawable
import android.graphics.drawable.Drawable
import android.util.LruCache
import androidx.core.graphics.drawable.toBitmap

/**
 * Bounded cache for default app icons: `PackageManager.getApplicationIcon`
 * decodes a fresh Drawable on every call, which is too slow to repeat on
 * every drawer-row bind and every home-screen resume.
 *
 * Icons are kept pre-rendered at the 20 dp they are drawn at, and the cache
 * is bounded by bytes: a full adaptive or legacy icon costs far more than
 * that, and an entry-count bound evicted the top of a long drawer before
 * its end was reached.
 *
 * Stores the Bitmap, never a Drawable — bounds and callbacks are
 * per-instance, so handing one instance to multiple views would corrupt
 * rendering; each caller gets its own BitmapDrawable over the shared bitmap,
 * which nothing mutates.
 *
 * Uses the main-profile icon for all profiles, same as the call sites it
 * replaced. An app updating its icon mid-process would go stale here, so
 * PackageChangeTracker drops changed packages, or everything when it can't
 * tell which changed (PAREM-117).
 */
object AppIconCache {

    private val cache = object : LruCache<String, Bitmap>(
        IconCachePolicy.budgetBytes(Runtime.getRuntime().maxMemory())
    ) {
        override fun sizeOf(key: String, value: Bitmap): Int = value.allocationByteCount
    }

    fun get(context: Context, packageName: String): Drawable? {
        val sizePx = IconCachePolicy.ICON_SIZE_DP.dpToPx()
        // A display-size change alters the pixel size: render again rather
        // than scale a bitmap made for the old one.
        cache.get(packageName)?.takeIf { it.width == sizePx }
            ?.let { return BitmapDrawable(context.resources, it) }
        return try {
            val bitmap = context.packageManager.getApplicationIcon(packageName).toBitmap(sizePx, sizePx)
            cache.put(packageName, bitmap)
            BitmapDrawable(context.resources, bitmap)
        } catch (_: Exception) {
            null
        }
    }

    fun remove(packageNames: Collection<String>) {
        packageNames.forEach { cache.remove(it) }
    }

    fun clear() {
        cache.evictAll()
    }
}
