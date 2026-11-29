package com.mucahitimre.kitedrop.bridge

import android.app.Activity
import android.app.AlertDialog
import android.content.Intent
import android.graphics.Typeface
import android.graphics.drawable.GradientDrawable
import android.net.Uri
import android.os.Bundle
import android.provider.OpenableColumns
import android.text.TextUtils
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.widget.BaseAdapter
import android.widget.FrameLayout
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.TextView
import android.widget.Toast
import androidx.core.content.pm.ShortcutManagerCompat
import java.io.File
import kotlinx.coroutines.runBlocking
import uniffi.kitedrop_ffi.DeviceItem

/**
 * Android share target (design §8): "Share → kitedrop" from any app. A small native dialog picks
 * the device; no React Native is involved, so it opens fast. Device cards show the platform mark;
 * the last used device comes first; opened from a share sheet suggestion it sends straight to that
 * device (decisions D44).
 */
class ShareActivity : Activity() {
  override fun onCreate(savedInstanceState: Bundle?) {
    super.onCreate(savedInstanceState)
    ListenerService.start(this)
    val node = try {
      KitedropRuntime.node(this)
    } catch (e: Exception) {
      toast("kitedrop could not start: ${e.message}")
      finish()
      return
    }
    val last = ShareTargets.lastUsed(this)
    val targets = node.devices().filter { !it.isSelf }.sortedBy { if (it.id == last) 0 else 1 }
    if (targets.isEmpty()) {
      toast("No other devices yet. Open kitedrop to add one.")
      finish()
      return
    }
    // Picked from the system share sheet's suggestions: no dialog.
    val suggested = ShareTargets.deviceOf(intent.getStringExtra(ShortcutManagerCompat.EXTRA_SHORTCUT_ID))
    if (suggested != null && targets.any { it.id == suggested }) {
      ShareTargets.used(this, suggested)
      send(listOf(suggested))
      return
    }
    val rows: List<DeviceItem?> = targets + if (targets.size > 1) listOf(null) else emptyList()
    AlertDialog.Builder(this)
      .setTitle("Send with kitedrop")
      .setAdapter(DeviceAdapter(rows)) { _, which ->
        val ids = rows[which]?.let { listOf(it.id) } ?: targets.map { it.id }
        send(ids)
      }
      .setOnCancelListener { finish() }
      .show()
  }

  /** One card per device: platform mark with online dot, name, status. `null` = "All devices". */
  private inner class DeviceAdapter(private val rows: List<DeviceItem?>) : BaseAdapter() {
    override fun getCount() = rows.size
    override fun getItem(position: Int) = rows[position]
    override fun getItemId(position: Int) = position.toLong()

    override fun getView(position: Int, convertView: View?, parent: ViewGroup): View {
      val d = rows[position]
      val dp = resources.displayMetrics.density
      fun px(v: Int) = (v * dp).toInt()
      val row = LinearLayout(this@ShareActivity).apply {
        orientation = LinearLayout.HORIZONTAL
        gravity = Gravity.CENTER_VERTICAL
        setPadding(px(24), px(10), px(24), px(10))
      }
      val avatar = FrameLayout(this@ShareActivity)
      if (d != null) {
        avatar.addView(ImageView(this@ShareActivity).apply {
          setImageBitmap(PlatformMark.bitmap(d.platform, px(40)))
        }, FrameLayout.LayoutParams(px(40), px(40)))
        if (d.platform != "ios") {
          avatar.addView(View(this@ShareActivity).apply {
            background = GradientDrawable().apply {
              shape = GradientDrawable.OVAL
              setColor(if (d.online) 0xff22c55e.toInt() else 0xff94a3b8.toInt())
              setStroke(px(2), 0xffffffff.toInt())
            }
          }, FrameLayout.LayoutParams(px(13), px(13), Gravity.END or Gravity.BOTTOM))
        }
      }
      row.addView(avatar, LinearLayout.LayoutParams(px(43), px(43)))
      val texts = LinearLayout(this@ShareActivity).apply {
        orientation = LinearLayout.VERTICAL
        setPadding(px(14), 0, 0, 0)
      }
      texts.addView(TextView(this@ShareActivity).apply {
        text = d?.name ?: "All devices"
        textSize = 16f
        setTypeface(typeface, Typeface.BOLD)
        maxLines = 1
        ellipsize = TextUtils.TruncateAt.END
      })
      if (d != null) {
        texts.addView(TextView(this@ShareActivity).apply {
          text = "${platformName(d.platform)} · ${status(d)}"
          textSize = 13f
          alpha = 0.7f
          maxLines = 1
          ellipsize = TextUtils.TruncateAt.END
        })
      }
      row.addView(texts, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f))
      return row
    }
  }

  private fun platformName(p: String) =
    mapOf("macos" to "Mac", "windows" to "Windows", "android" to "Android", "ios" to "iPhone")[p] ?: p

  private fun status(d: DeviceItem) = when {
    d.platform == "ios" -> "gets it when the app opens"
    d.online -> "online"
    else -> "offline — sent when it is back"
  }

  private fun send(ids: List<String>) {
    val intent = intent
    Thread {
      val result = try {
        runBlocking { dispatch(intent, ids) }.also { ShareTargets.sent(this, ids) }
      } catch (e: Exception) {
        "Could not send: ${e.message}"
      }
      runOnUiThread {
        toast(result)
        finish()
      }
    }.start()
  }

  private suspend fun dispatch(intent: Intent, ids: List<String>): String {
    val node = KitedropRuntime.node(this)
    val uris = streams(intent)
    if (uris.isNotEmpty()) {
      for (uri in uris) {
        val (name, file) = copyToOutgoing(uri)
        node.sendFile(ids, file.path, name, contentResolver.getType(uri))
      }
      return if (uris.size == 1) "Sending…" else "Sending ${uris.size} files…"
    }
    val text = intent.getStringExtra(Intent.EXTRA_TEXT)?.takeIf { it.isNotEmpty() }
      ?: return "Nothing to send"
    val trimmed = text.trim()
    if (!trimmed.contains(Regex("\\s")) && (trimmed.startsWith("https://") || trimmed.startsWith("http://"))) {
      node.sendLink(ids, trimmed)
    } else {
      node.sendText(ids, text)
    }
    return "Sending…"
  }

  @Suppress("DEPRECATION")
  private fun streams(intent: Intent): List<Uri> = when (intent.action) {
    Intent.ACTION_SEND -> listOfNotNull(intent.getParcelableExtra(Intent.EXTRA_STREAM))
    Intent.ACTION_SEND_MULTIPLE -> intent.getParcelableArrayListExtra<Uri>(Intent.EXTRA_STREAM) ?: emptyList()
    else -> emptyList()
  }

  /** The core reads files by path, so content URIs are copied into the app cache first. */
  private fun copyToOutgoing(uri: Uri): Pair<String, File> {
    val name = contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { c ->
      if (c.moveToFirst()) c.getString(0) else null
    } ?: uri.lastPathSegment ?: "file"
    val dir = File(ListenerService.outgoingDir(this), System.nanoTime().toString()).apply { mkdirs() }
    val file = File(dir, name.replace('/', '_'))
    contentResolver.openInputStream(uri)!!.use { input -> file.outputStream().use { input.copyTo(it) } }
    return name to file
  }

  private fun toast(text: String) = Toast.makeText(this, text, Toast.LENGTH_SHORT).show()
}
