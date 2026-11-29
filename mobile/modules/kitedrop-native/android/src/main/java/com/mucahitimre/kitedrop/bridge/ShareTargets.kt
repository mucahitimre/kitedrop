package com.mucahitimre.kitedrop.bridge

import android.content.Context
import androidx.core.content.pm.ShortcutInfoCompat
import androidx.core.content.pm.ShortcutManagerCompat
import androidx.core.graphics.drawable.IconCompat

/**
 * The devices this phone sent to (decisions D44, owner request 2026-11-29): the last one is listed
 * first in the share screen, and every one is published as a Sharing Shortcut so the system share
 * sheet offers it in its top row ("Provide Direct Share targets", developer.android.com). Picking it
 * opens [ShareActivity] with `EXTRA_SHORTCUT_ID`, which sends straight to that device.
 */
object ShareTargets {
  const val CATEGORY = "com.mucahitimre.kitedrop.category.DEVICE"
  private const val PREFS = "kitedrop_share"
  private const val LAST = "lastUsedDevice"
  private const val PREFIX = "device-"

  fun lastUsed(context: Context): String? =
    context.getSharedPreferences(PREFS, Context.MODE_PRIVATE).getString(LAST, null)

  /** The device a share shortcut names, or null. */
  fun deviceOf(shortcutId: String?): String? = shortcutId?.takeIf { it.startsWith(PREFIX) }?.removePrefix(PREFIX)

  /** The user picked a device's shortcut (ranking input for the system). */
  fun used(context: Context, deviceId: String) {
    try {
      ShortcutManagerCompat.reportShortcutUsed(context, PREFIX + deviceId)
    } catch (_: Exception) {
    }
  }

  /** Call after a send was handed to the core. Never throws: suggestions are optional. */
  fun sent(context: Context, ids: List<String>) {
    try {
      val devices = KitedropRuntime.node(context).devices().filter { !it.isSelf }
      val targets = ids.mapNotNull { id -> devices.firstOrNull { it.id == id } }
      val last = targets.lastOrNull() ?: return
      context.getSharedPreferences(PREFS, Context.MODE_PRIVATE).edit().putString(LAST, last.id).apply()
      val launch = context.packageManager.getLaunchIntentForPackage(context.packageName) ?: return
      val px = (108 * context.resources.displayMetrics.density).toInt()
      for (d in targets) {
        val shortcut = ShortcutInfoCompat.Builder(context, PREFIX + d.id)
          .setShortLabel(d.name)
          .setLongLabel(d.name)
          .setIcon(IconCompat.createWithAdaptiveBitmap(PlatformMark.adaptiveBitmap(d.platform, px)))
          // From the launcher's long-press menu it opens the app; the share sheet uses the
          // share-target of res/xml/kitedrop_shortcuts.xml instead.
          .setIntent(launch)
          .setLongLived(true)
          .setCategories(setOf(CATEGORY))
          .build()
        ShortcutManagerCompat.pushDynamicShortcut(context, shortcut)
      }
      // Devices removed from the group drop out of the share sheet.
      val known = devices.map { PREFIX + it.id }.toSet()
      val stale = ShortcutManagerCompat.getDynamicShortcuts(context).map { it.id }
        .filter { it.startsWith(PREFIX) && it !in known }
      if (stale.isNotEmpty()) ShortcutManagerCompat.removeLongLivedShortcuts(context, stale)
    } catch (_: Exception) {
    }
  }
}
