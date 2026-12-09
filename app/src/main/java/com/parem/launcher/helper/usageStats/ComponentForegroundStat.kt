package com.parem.launcher.helper.usageStats

/** One foreground span, epoch ms. */
data class ComponentForegroundStat(
    val beginTime: Long,
    val endTime: Long,
    val packageName: String
)
