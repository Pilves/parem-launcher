package com.parem.launcher.helper

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import java.text.Collator

class AppListRebuilderTest {

    @Test
    fun quietWorkProfileRemainsQueryableWhileQuietPrivateProfileIsSkipped() {
        val profiles = AppListProfileQuery()
        assertTrue(profiles.shouldQuery(isPrivate = false, isQuiet = true))
        assertTrue("paused work must not make the query incomplete", profiles.complete)
        assertFalse(profiles.shouldQuery(isPrivate = true, isQuiet = true))
        assertTrue(profiles.complete)
        assertTrue(profiles.shouldQuery(isPrivate = true, isQuiet = false))
        assertFalse(profiles.shouldQuery(isPrivate = null, isQuiet = false))
        assertFalse("an unreadable profile type must fail closed", profiles.complete)
    }

    private val collator = Collator.getInstance()

    private fun raw(
        label: String,
        pkg: String,
        user: String = MAIN_USER,
        firstInstall: Long = 0L,
        isPrivate: Boolean = false,
    ) = AppListRebuilder.RawApp(
        label = label,
        key = collator.getCollationKey(label),
        packageName = pkg,
        activityClassName = "$pkg.MainActivity",
        firstInstallTime = firstInstall,
        user = user,
        userString = user,
        isPrivate = isPrivate,
    )

    private fun rebuild(
        rawApps: List<AppListRebuilder.RawApp<String>>,
        hiddenApps: Set<String> = emptySet(),
        includeRegularApps: Boolean = true,
        includeHiddenApps: Boolean = false,
        includePrivate: Boolean = false,
        privateLocked: Boolean = false,
        renameLabel: (String) -> String = { "" },
        now: Long = NOW,
    ) = AppListRebuilder.rebuild(
        rawApps, OWN_PACKAGE, MAIN_USER, hiddenApps,
        includeRegularApps, includeHiddenApps, includePrivate, privateLocked, renameLabel, now, HOUR
    )

    @Test
    fun ownPackage_neverListed() {
        val result = rebuild(
            listOf(raw("Parem Launcher", OWN_PACKAGE), raw("Signal", "org.signal")),
            includeRegularApps = true, includeHiddenApps = true
        )
        assertEquals(listOf("org.signal"), result.map { it.app.packageName })
    }

    @Test
    fun profileAndHiddenFlagsAlwaysGateRenamesBeforeCollation() {
        val apps = listOf(
            raw("Zulu", "personal"),
            raw("Zulu", "personal", user = WORK_USER),
            raw("Hidden", "hidden"),
            raw("Alpha", "private", isPrivate = true),
            raw("Launcher", OWN_PACKAGE),
        )
        val hidden = setOf("hidden|$MAIN_USER", "private|$MAIN_USER")
        for (mask in 0..15) {
            val regular = mask and 1 != 0
            val includeHidden = mask and 2 != 0
            val includePrivate = mask and 4 != 0
            val locked = mask and 8 != 0
            val renamed = mutableListOf<String>()
            val result = rebuild(apps, hidden, regular, includeHidden, includePrivate, locked, renameLabel = {
                renamed.add(it)
                "alias"
            })
            assertEquals(listOfNotNull("personal".takeIf { regular }, "hidden".takeIf { includeHidden }), renamed)
            val expected = buildList {
                if (includeHidden) add("alias")
                if (regular) addAll(listOf("alias", "Zulu"))
                if (regular && includePrivate && !locked) add("Alpha")
            }
            assertEquals("flags $mask", expected, result.map { it.shownLabel })
        }
    }

    @Test
    fun hiddenApp_excludedFromRegularList() {
        val result = rebuild(
            listOf(raw("Signal", "org.signal"), raw("TikTok", "com.tiktok")),
            hiddenApps = setOf("com.tiktok|$MAIN_USER")
        )
        assertEquals(listOf("org.signal"), result.map { it.app.packageName })
    }

    @Test
    fun hiddenList_containsOnlyHiddenApps() {
        val result = rebuild(
            listOf(raw("Signal", "org.signal"), raw("TikTok", "com.tiktok")),
            hiddenApps = setOf("com.tiktok|$MAIN_USER"),
            includeRegularApps = false, includeHiddenApps = true
        )
        assertEquals(listOf("com.tiktok"), result.map { it.app.packageName })
    }

    @Test
    fun bothFlags_returnRegularAndHidden() {
        val result = rebuild(
            listOf(raw("Signal", "org.signal"), raw("TikTok", "com.tiktok")),
            hiddenApps = setOf("com.tiktok|$MAIN_USER"),
            includeRegularApps = true, includeHiddenApps = true
        )
        assertEquals(2, result.size)
    }

    @Test
    fun hiddenKey_isPerProfile() {
        // Same package hidden only in the work profile stays visible in the main one
        val result = rebuild(
            listOf(raw("Chrome", "com.chrome"), raw("Chrome", "com.chrome", user = WORK_USER)),
            hiddenApps = setOf("com.chrome|$WORK_USER")
        )
        assertEquals(listOf(MAIN_USER), result.map { it.app.userString })
    }

    @Test
    fun rename_appliedPerCall_blankFallsBackToOriginal() {
        val apps = listOf(raw("Signal", "org.signal"), raw("Firefox", "org.firefox"))
        val renamed = rebuild(apps, renameLabel = { if (it == "org.signal") "Chat" else "" })
        assertEquals(setOf("Chat", "Firefox"), renamed.map { it.shownLabel }.toSet())
    }

    @Test
    fun sort_usesOriginalLabelKey_evenWhenRenamed() {
        // "Signal" renamed to "Aaa Chat" must NOT jump ahead of "Firefox":
        // the live path always sorted by the original label's collation key
        val result = rebuild(
            listOf(raw("Signal", "org.signal"), raw("Firefox", "org.firefox")),
            renameLabel = { if (it == "org.signal") "Aaa Chat" else "" }
        )
        assertEquals(listOf("Firefox", "Aaa Chat"), result.map { it.shownLabel })
    }

    @Test
    fun isNew_trueOnlyWithinWindowOfInstall() {
        val result = rebuild(
            listOf(
                raw("Fresh", "com.fresh", firstInstall = NOW - HOUR / 2),
                raw("Old", "com.old", firstInstall = NOW - HOUR * 2),
            )
        )
        assertTrue(result.first { it.app.packageName == "com.fresh" }.isNew)
        assertFalse(result.first { it.app.packageName == "com.old" }.isNew)
    }

    private val withPrivate = listOf(
        raw("Signal", "org.signal"),
        raw("Bank", "com.bank", user = PRIVATE_USER, isPrivate = true),
        raw("Zoom", "us.zoom"),
    )

    @Test
    fun private_listedLastWhenIncludedAndUnlocked() {
        val result = rebuild(withPrivate, includePrivate = true)
        assertEquals(listOf("org.signal", "us.zoom", "com.bank"), result.map { it.app.packageName })
    }

    @Test
    fun private_droppedWhenLocked() {
        val result = rebuild(withPrivate, includePrivate = true, privateLocked = true)
        assertEquals(listOf("org.signal", "us.zoom"), result.map { it.app.packageName })
    }

    @Test
    fun private_droppedUnlessCallerOptsIn() {
        val result = rebuild(withPrivate, includeHiddenApps = true)
        assertEquals(listOf("org.signal", "us.zoom"), result.map { it.app.packageName })
    }

    @Test
    fun private_ignoresHiddenSet() {
        val result = rebuild(
            withPrivate, includePrivate = true,
            hiddenApps = setOf("com.bank|$PRIVATE_USER")
        )
        assertTrue(result.any { it.app.packageName == "com.bank" })
    }

    @Test
    fun private_neverInHiddenList() {
        val result = rebuild(
            withPrivate, includePrivate = true,
            hiddenApps = setOf("com.bank|$PRIVATE_USER", "org.signal|$MAIN_USER"),
            includeRegularApps = false, includeHiddenApps = true
        )
        assertEquals(listOf("org.signal"), result.map { it.app.packageName })
    }

    @Test
    fun personalAlias_doesNotRenameOtherProfilesWithSamePackage() {
        val result = rebuild(listOf(
            raw("Signal", "org.signal"),
            raw("Signal", "org.signal", user = WORK_USER),
            raw("Signal", "org.signal", user = PRIVATE_USER, isPrivate = true),
        ), includePrivate = true, renameLabel = { "Chat" })
        assertEquals(mapOf(MAIN_USER to "Chat", WORK_USER to "Signal", PRIVATE_USER to "Signal"),
            result.associate { it.app.user to it.shownLabel })
    }

    companion object {
        private const val PRIVATE_USER = "UserHandle{11}"
        private const val OWN_PACKAGE = "com.parem.launcher"
        private const val MAIN_USER = "UserHandle{0}"
        private const val WORK_USER = "UserHandle{10}"
        private const val HOUR = 3_600_000L
        private const val NOW = HOUR * 100
    }

    @Test
    fun upgradeHiddenApps_keysBarePackagesWithTheSeparator() {
        // A27: a legacy bare package must become exactly the key rebuild() matches on
        val upgraded = AppListRebuilder.upgradeHiddenApps(setOf("com.foo", "com.bar|UserHandle{10}"), MAIN_USER)
        assertEquals(setOf("com.foo|$MAIN_USER", "com.bar|UserHandle{10}"), upgraded)
        assertEquals("com.foo|$MAIN_USER", AppListRebuilder.hiddenKey("com.foo", MAIN_USER))
        val visible = rebuild(listOf(raw("Foo", "com.foo"), raw("Baz", "com.baz")), hiddenApps = upgraded)
        assertEquals(listOf("com.baz"), visible.map { it.app.packageName })
    }
}
