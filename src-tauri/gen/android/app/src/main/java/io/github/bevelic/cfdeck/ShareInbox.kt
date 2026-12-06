package io.github.bevelic.cfdeck

import android.app.Activity
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.provider.OpenableColumns
import android.view.HapticFeedbackConstants
import app.tauri.annotation.Command
import app.tauri.annotation.Permission
import app.tauri.annotation.PermissionCallback
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import java.io.File
import java.util.UUID
import java.util.concurrent.Executors
import java.util.concurrent.atomic.AtomicInteger
import org.json.JSONArray

internal object ShareInbox {
    const val directory = "cfdeck-shared-v1"
    private const val limit = 4
    private const val bytesPerFile = 16L * 1024 * 1024
    private const val lifetimeMs = 15L * 60 * 1000
    private val executor = Executors.newSingleThreadExecutor()
    private val pending = AtomicInteger()
    private val inbox = linkedMapOf<String, Entry>()
    private var rejected = 0

    private data class Entry(val id: String, val name: String, val mime: String, val file: File, val at: Long)

    fun accept(context: Context, intent: Intent?) {
        if (intent == null || (intent.action != Intent.ACTION_SEND && intent.action != Intent.ACTION_SEND_MULTIPLE)) return
        val uris = try { streamUris(intent) } catch (_: RuntimeException) { emptyList() }
        if (uris.isEmpty()) { noteRejected(1); return }
        // 多次分享不会在执行器中排出无界任务。
        if (pending.incrementAndGet() > limit) {
            pending.decrementAndGet()
            noteRejected(1)
            return
        }
        val app = context.applicationContext
        executor.execute {
            try {
                val folder = File(app.cacheDir, directory)
                if (folder.exists() && !folder.isDirectory || !folder.exists() && !folder.mkdirs()) {
                    noteRejected(uris.size)
                    return@execute
                }
                expire()
                val active = synchronized(this) { inbox.keys.toSet() }
                folder.listFiles()?.filter { it.name !in active }?.forEach { it.delete() }
                for (uri in uris.take(limit)) {
                    if (synchronized(this) { inbox.size >= limit } || uri.scheme != "content" ||
                        uri.authority == app.packageName + ".fileprovider") {
                        noteRejected(1)
                        continue
                    }
                    val resolver = app.contentResolver
                    val id = UUID.randomUUID().toString()
                    val file = File(folder, id)
                    try {
                        val name = resolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { cursor ->
                            if (cursor.moveToFirst()) cursor.getString(0) else null
                        }
                        val safeName = name?.replace(Regex("[\\\\/\\p{Cc}\\p{Cf}]"), "_")
                            ?.trim()?.take(140)?.takeUnless { it.isBlank() || it == "." || it == ".." } ?: "shared-${id.take(8)}"
                        val mime = resolver.getType(uri)?.takeIf { it.matches(Regex("[a-zA-Z0-9.+-]+/[a-zA-Z0-9.+-]+")) }
                            ?: "application/octet-stream"
                        val source = resolver.openInputStream(uri) ?: throw IllegalStateException()
                        val copied = source.use { input ->
                            file.outputStream().use { output ->
                                val block = ByteArray(64 * 1024)
                                var total = 0L
                                while (true) {
                                    val count = input.read(block)
                                    if (count <= 0) break
                                    total += count
                                    if (total > bytesPerFile) throw IllegalStateException()
                                    output.write(block, 0, count)
                                }
                                total
                            }
                        }
                        if (copied == 0L) throw IllegalStateException()
                        synchronized(this) { inbox[id] = Entry(id, safeName, mime, file, System.currentTimeMillis()) }
                    } catch (_: Exception) {
                        file.delete()
                        noteRejected(1)
                    }
                }
                if (uris.size > limit) noteRejected(uris.size - limit)
            } finally {
                pending.decrementAndGet()
            }
        }
    }

    @Suppress("DEPRECATION")
    private fun streamUris(intent: Intent): List<Uri> {
        val streams = if (intent.action == Intent.ACTION_SEND_MULTIPLE) {
            if (Build.VERSION.SDK_INT >= 33) intent.getParcelableArrayListExtra(Intent.EXTRA_STREAM, Uri::class.java)
            else intent.getParcelableArrayListExtra<Uri>(Intent.EXTRA_STREAM)
        } else {
            val uri = if (Build.VERSION.SDK_INT >= 33) intent.getParcelableExtra(Intent.EXTRA_STREAM, Uri::class.java)
            else intent.getParcelableExtra<Uri>(Intent.EXTRA_STREAM)
            listOfNotNull(uri)
        }
        if (!streams.isNullOrEmpty()) return streams
        val clips = intent.clipData ?: return emptyList()
        return (0 until minOf(clips.itemCount, limit + 1)).mapNotNull { clips.getItemAt(it).uri }
    }

    @Synchronized private fun noteRejected(count: Int) {
        rejected = minOf(Int.MAX_VALUE.toLong(), rejected.toLong() + count).toInt()
    }

    @Synchronized private fun expire() {
        val threshold = System.currentTimeMillis() - lifetimeMs
        val entries = inbox.values.iterator()
        while (entries.hasNext()) {
            val entry = entries.next()
            if (entry.at <= threshold || !entry.file.isFile) {
                entries.remove()
                entry.file.delete()
            }
        }
    }

    @Synchronized fun snapshot(): JSObject {
        expire()
        val rows = JSONArray()
        for (entry in inbox.values) rows.put(JSObject().apply {
            put("id", entry.id)
            put("name", entry.name)
            put("mime", entry.mime)
            put("size", entry.file.length())
        })
        return JSObject().apply { put("files", rows); put("rejected", rejected) }
    }

    @Synchronized fun discard(id: String) {
        inbox.remove(id)?.file?.delete()
    }
}

private const val localNetworkPermission = "android.permission.ACCESS_LOCAL_NETWORK"

@TauriPlugin(permissions = [Permission(strings = [localNetworkPermission], alias = "localNetwork")])
class ShareInboxPlugin(private val activity: Activity) : Plugin(activity) {
    @Command fun vaultKey(invoke: Invoke) {
        try {
            val args = invoke.getArgs()
            val proposed = if (args.isNull("proposed")) null else args.getString("proposed")
            val key = DeviceVaultKey.loadOrCreate(activity.applicationContext, proposed)
            invoke.resolve(JSObject().apply { put("key", key) })
        } catch (_: Exception) {
            invoke.reject("The system credential store is unavailable.")
        }
    }

    @Command fun snapshot(invoke: Invoke) = invoke.resolve(ShareInbox.snapshot())

    @Command fun discard(invoke: Invoke) {
        ShareInbox.discard(invoke.getArgs().optString("id"))
        invoke.resolve()
    }

    @Command fun tap(invoke: Invoke) {
        activity.runOnUiThread {
            activity.window.decorView.performHapticFeedback(HapticFeedbackConstants.CLOCK_TICK)
            invoke.resolve()
        }
    }

    @Command fun localNetworkStatus(invoke: Invoke) {
        val state = when {
            Build.VERSION.SDK_INT < 37 -> "notRequired"
            activity.checkSelfPermission(localNetworkPermission) == PackageManager.PERMISSION_GRANTED -> "granted"
            else -> "denied"
        }
        invoke.resolve(JSObject().apply { put("state", state) })
    }

    @Command fun localNetworkRequest(invoke: Invoke) {
        // 只有设置页面发起授权请求；普通探测、分享和冷启动不会弹窗。
        if (Build.VERSION.SDK_INT < 37 ||
            activity.checkSelfPermission(localNetworkPermission) == PackageManager.PERMISSION_GRANTED) {
            localNetworkStatus(invoke)
            return
        }
        activity.runOnUiThread { requestPermissionForAlias("localNetwork", invoke, "localNetworkResult") }
    }

    @PermissionCallback fun localNetworkResult(invoke: Invoke) = localNetworkStatus(invoke)
}
