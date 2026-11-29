package com.mucahitimre.kitedrop.bridge

import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.LinearGradient
import android.graphics.Matrix
import android.graphics.Paint
import android.graphics.Path
import android.graphics.RectF
import android.graphics.Shader
import androidx.core.graphics.PathParser

/**
 * Platform marks for device cards and share shortcuts (owner request, 2026-11-29; decisions D44): the
 * platform's own mark on a square in its colors, the same drawing as the apps (mobile/src/lib/platform-mark.ts,
 * desktop/ui/app.js) in a 100×100 space. Apple logo path: Simple Icons (CC0); Windows panes and the Android
 * robot head (Google, CC BY 3.0) are drawn here.
 */
object PlatformMark {
  private const val APPLE = "M12.152 6.896c-.948 0-2.415-1.078-3.96-1.04-2.04.027-3.91 1.183-4.961 3.014-2.117 3.675-.546 9.103 1.519 12.09 1.013 1.454 2.208 3.09 3.792 3.039 1.52-.065 2.09-.987 3.935-.987 1.831 0 2.35.987 3.96.948 1.637-.026 2.676-1.48 3.676-2.948 1.156-1.688 1.636-3.325 1.662-3.415-.039-.013-3.182-1.221-3.22-4.857-.026-3.04 2.48-4.494 2.597-4.559-1.429-2.09-3.623-2.324-4.39-2.376-2-.156-3.675 1.09-4.61 1.09zM15.53 3.83c.843-1.012 1.4-2.427 1.245-3.83-1.207.052-2.662.805-3.532 1.818-.78.896-1.454 2.338-1.273 3.714 1.338.104 2.715-.688 3.559-1.701"
  private val TILE = mapOf(
    "macos" to (0xff5b6472.toInt() to 0xff1f2530.toInt()),
    "ios" to (0xfff8fafc.toInt() to 0xffcbd5e1.toInt()),
    "windows" to (0xff2b9bf4.toInt() to 0xff0063b8.toInt()),
    "android" to (0xff0d4157.toInt() to 0xff062636.toInt()),
  )
  private const val ANDROID_GREEN = 0xff3ddc84.toInt()
  private val applePath: Path by lazy { PathParser.createPathFromPathData(APPLE) }

  /** A rounded tile, for lists. */
  fun bitmap(platform: String, px: Int): Bitmap = render(platform, px, rounded = true, markScale = 1f)

  /**
   * Full-bleed square for an adaptive icon: the mark is scaled into the middle 72 of 108 (Android:
   * "scale the intended square bitmap to 72x72 dp and center that within a 108x108 dp" canvas).
   */
  fun adaptiveBitmap(platform: String, px: Int): Bitmap = render(platform, px, rounded = false, markScale = 72f / 108f)

  private fun render(platform: String, px: Int, rounded: Boolean, markScale: Float): Bitmap {
    val p = if (platform in TILE) platform else "android"
    val (top, bottom) = TILE.getValue(p)
    val bmp = Bitmap.createBitmap(px, px, Bitmap.Config.ARGB_8888)
    val c = Canvas(bmp)
    c.scale(px / 100f, px / 100f)
    val bg = Paint(Paint.ANTI_ALIAS_FLAG).apply {
      shader = LinearGradient(0f, 0f, 0f, 100f, top, bottom, Shader.TileMode.CLAMP)
    }
    if (rounded) c.drawRoundRect(RectF(0f, 0f, 100f, 100f), 26f, 26f, bg) else c.drawRect(0f, 0f, 100f, 100f, bg)
    c.translate(50f, 50f)
    c.scale(markScale, markScale)
    c.translate(-50f, -50f)
    val fill = Paint(Paint.ANTI_ALIAS_FLAG).apply { style = Paint.Style.FILL }
    when (p) {
      "windows" -> {
        fill.color = 0xffffffff.toInt()
        for (x in listOf(27f, 51.5f)) for (y in listOf(27f, 51.5f)) {
          c.drawRoundRect(RectF(x, y, x + 21.5f, y + 21.5f), 2.6f, 2.6f, fill)
        }
      }
      "android" -> {
        val stroke = Paint(Paint.ANTI_ALIAS_FLAG).apply {
          style = Paint.Style.STROKE
          strokeWidth = 3.5f
          strokeCap = Paint.Cap.ROUND
          color = ANDROID_GREEN
        }
        c.drawLine(40f, 46f, 32f, 33f, stroke)
        c.drawLine(60f, 46f, 68f, 33f, stroke)
        fill.color = ANDROID_GREEN
        c.drawPath(Path().apply { arcTo(RectF(24f, 39f, 76f, 91f), 180f, 180f); close() }, fill)
        fill.color = bottom
        c.drawCircle(39f, 55f, 3f, fill)
        c.drawCircle(61f, 55f, 3f, fill)
      }
      else -> {
        fill.color = if (p == "ios") 0xff111827.toInt() else 0xffffffff.toInt()
        val m = Matrix().apply {
          setTranslate(-12f, -12f)
          postScale(1.95f, 1.95f)
          postTranslate(50f, 48.5f)
        }
        c.drawPath(Path(applePath).apply { transform(m) }, fill)
      }
    }
    return bmp
  }
}
