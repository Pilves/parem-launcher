package com.parem.launcher.helper

import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.content.res.Resources
import android.graphics.Bitmap
import android.graphics.drawable.BitmapDrawable
import android.graphics.drawable.Drawable
import android.util.LruCache
import androidx.core.graphics.drawable.toBitmap
import org.xmlpull.v1.XmlPullParser

/**
 * Discovers installed icon packs and loads individual icons from them.
 *
 * Icon packs are discovered via the `org.adw.launcher.THEMES` intent action.
 * Each pack ships an `appfilter.xml` resource that maps component names to
 * drawable names.
 *
 * Icons are intended to be shown as 20 dp compound drawables on TextViews
 * (set via [TextView.setCompoundDrawablesRelativeWithIntrinsicBounds]).
 */
object IconPackManager {

    /** Intent action used by ADW-compatible icon packs. */
    private const val ADW_THEMES_ACTION = "org.adw.launcher.THEMES"

    /**
     * Cache: icon-pack package name  ->  (componentName -> drawableName).
     * These pack caches hold the selected pack only: settings clears them on
     * a pack switch or icons off, and a package change only when it is the
     * pack's own.
     */
    private val cache = java.util.concurrent.ConcurrentHashMap<String, Map<String, String>>()

    /** Secondary index: icon-pack package name -> (app package name -> drawableName) for O(1) fallback lookups. */
    private val packageIndex = java.util.concurrent.ConcurrentHashMap<String, Map<String, String>>()

    /**
     * Resolved resource-id cache: "pack|appPackage|activity" -> resId (0 = known miss).
     * getIdentifier() walks the pack's resource table; without this every drawer
     * row bind pays that cost again on each scroll.
     */
    private val resIdCache = java.util.concurrent.ConcurrentHashMap<String, Int>()

    /**
     * Icon-pack Resources cache: getResourcesForApplication() does a
     * PackageManager round-trip, previously paid on every getIconForApp call.
     */
    private val packResourcesCache = java.util.concurrent.ConcurrentHashMap<String, Resources>()

    /**
     * Decoded-icon cache, keyed like resIdCache, pre-rendered at the 20 dp the
     * icons are drawn at and bounded by bytes. Stores the Bitmap, never a
     * Drawable: bounds/callbacks are per-instance, so sharing one instance
     * across views would corrupt rendering — each hit gets its own
     * BitmapDrawable over the shared, never-mutated bitmap.
     */
    private val iconBitmapCache = object : LruCache<String, Bitmap>(
        IconCachePolicy.budgetBytes(Runtime.getRuntime().maxMemory())
    ) {
        override fun sizeOf(key: String, value: Bitmap): Int = value.allocationByteCount
    }

    /**
     * Returns a list of installed icon packs as (packageName, appLabel) pairs.
     */
    fun getAvailableIconPacks(context: Context): List<Pair<String, String>> {
        val pm = context.packageManager
        val intent = Intent(ADW_THEMES_ACTION)
        val resolveInfos = pm.queryIntentActivities(intent, PackageManager.GET_META_DATA)
        return resolveInfos.mapNotNull { ri ->
            val pkg = ri.activityInfo?.packageName ?: return@mapNotNull null
            val label = ri.loadLabel(pm)?.toString() ?: pkg
            pkg to label
        }.distinctBy { it.first }
    }

    /**
     * Attempts to load the icon for a specific app from the given icon pack.
     *
     * @param context            Application or activity context.
     * @param iconPackPackage    Package name of the icon pack.
     * @param appPackage         Package name of the target app.
     * @param activityClassName  Fully-qualified activity class name (optional).
     * @return The icon [Drawable], or null if the pack does not contain one.
     */
    fun getIconForApp(
        context: Context,
        iconPackPackage: String,
        appPackage: String,
        activityClassName: String?
    ): Drawable? {
        return try {
            val packResources = packResourcesCache.getOrPut(iconPackPackage) {
                context.packageManager.getResourcesForApplication(iconPackPackage)
            }

            val cacheKey = "$iconPackPackage|$appPackage|${activityClassName.orEmpty()}"
            val sizePx = IconCachePolicy.ICON_SIZE_DP.dpToPx()
            // A display-size change alters the pixel size: render again.
            iconBitmapCache.get(cacheKey)?.takeIf { it.width == sizePx }
                ?.let { return BitmapDrawable(context.resources, it) }

            val resId = resIdCache.getOrPut(cacheKey) {
                val map = loadIconPack(context, iconPackPackage)

                // Try exact component match first: "ComponentInfo{pkg/activity}"
                val componentKey = if (activityClassName != null) {
                    "ComponentInfo{$appPackage/$activityClassName}"
                } else null

                val drawableName = (componentKey?.let { map[it] }
                    // Some packs use a shorter form without ComponentInfo wrapper
                    ?: componentKey?.let { map["$appPackage/$activityClassName"] }
                    // Fallback: O(1) lookup by package name via secondary index
                    ?: packageIndex[iconPackPackage]?.get(appPackage))

                if (drawableName == null) 0
                else packResources.getIdentifier(drawableName, "drawable", iconPackPackage)
            }
            if (resId == 0) return null

            @Suppress("DEPRECATION")
            val bitmap = packResources.getDrawable(resId, null)?.toBitmap(sizePx, sizePx) ?: return null
            iconBitmapCache.put(cacheKey, bitmap)
            BitmapDrawable(context.resources, bitmap)
        } catch (e: Exception) {
            CrashReporter.reportNonFatal("IconPackManager", e)
            null
        }
    }

    /**
     * Parses `appfilter.xml` from the icon pack identified by [packageName]
     * and returns a map of component name -> drawable name.
     *
     * Results are cached in-memory so repeated calls are cheap.
     */
    fun loadIconPack(context: Context, packageName: String): Map<String, String> {
        cache[packageName]?.let { return it }

        val result = mutableMapOf<String, String>()
        try {
            val pm = context.packageManager
            val packResources = pm.getResourcesForApplication(packageName)

            val resId = packResources.getIdentifier(
                "appfilter", "xml", packageName
            )
            if (resId == 0) {
                // Some icon packs store appfilter.xml as a raw asset instead.
                // Attempt to read from assets as a fallback.
                return store(packageName, parseAppFilterFromAssets(packResources, packageName) ?: result)
            }

            val parser = packResources.getXml(resId)
            parseAppFilterXml(parser, result)
        } catch (e: Exception) {
            CrashReporter.reportNonFatal("IconPackManager", e)
            // Not installed, malformed XML or other issue — return whatever we parsed so far.
        }

        return store(packageName, result)
    }

    private fun store(packageName: String, map: Map<String, String>): Map<String, String> {
        cache[packageName] = map
        buildPackageIndex(packageName, map)
        return map
    }

    /**
     * Builds a package-name -> drawableName index from the component map
     * for O(1) fallback lookups by package name.
     */
    private fun buildPackageIndex(iconPackPackage: String, map: Map<String, String>) {
        val pkgMap = mutableMapOf<String, String>()
        for ((component, icon) in map) {
            val pkg = component.substringBefore("/")
                .removePrefix("ComponentInfo{")
            if (pkg !in pkgMap) {
                pkgMap[pkg] = icon
            }
        }
        packageIndex[iconPackPackage] = pkgMap
    }

    // ── Internal parsing helpers ────────────────────────────────────────

    /**
     * Walks an [XmlPullParser] over `appfilter.xml` content and fills [out].
     *
     * Expected element:
     * ```xml
     * <item component="ComponentInfo{com.pkg/com.pkg.Activity}" drawable="icon_name"/>
     * ```
     */
    private fun parseAppFilterXml(parser: XmlPullParser, out: MutableMap<String, String>) {
        var eventType = parser.eventType
        while (eventType != XmlPullParser.END_DOCUMENT) {
            if (eventType == XmlPullParser.START_TAG && parser.name == "item") {
                val component = parser.getAttributeValue(null, "component")
                val drawable = parser.getAttributeValue(null, "drawable")
                if (!component.isNullOrBlank() && !drawable.isNullOrBlank()) {
                    out[component] = drawable
                }
            }
            eventType = parser.next()
        }
    }

    /**
     * Fallback: some icon packs ship `appfilter.xml` only inside their assets
     * folder rather than as a compiled XML resource.
     */
    private fun parseAppFilterFromAssets(
        packResources: Resources,
        packageName: String
    ): Map<String, String>? {
        return try {
            packResources.assets.open("appfilter.xml").use { stream ->
                val result = mutableMapOf<String, String>()
                val factory = org.xmlpull.v1.XmlPullParserFactory.newInstance()
                val parser = factory.newPullParser()
                parser.setInput(stream, "UTF-8")
                parseAppFilterXml(parser, result)
                result
            }
        } catch (e: Exception) {
            CrashReporter.reportNonFatal("IconPackManager", e)
            null
        }
    }

    /**
     * Pack icons come from the pack alone, so an app update can't change
     * them: keep the parsed appfilter and Resources unless the pack itself
     * changed, which spares a main-thread re-parse after routine updates.
     * A null [changedPackages] means unknown and clears everything.
     */
    fun onPackagesChanged(changedPackages: Collection<String>?) {
        if (IconCachePolicy.affectsPacks(packResourcesCache.keys + cache.keys, changedPackages)) clearCache()
    }

    fun clearCache() {
        cache.clear()
        packageIndex.clear()
        resIdCache.clear()
        packResourcesCache.clear()
        iconBitmapCache.evictAll()
    }
}
