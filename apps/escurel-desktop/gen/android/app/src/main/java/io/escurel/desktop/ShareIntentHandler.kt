package io.escurel.desktop

import android.content.ContentResolver
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.provider.OpenableColumns
import android.webkit.WebView
import org.json.JSONObject
import java.io.File
import java.io.FileOutputStream
import java.io.InputStream
import java.util.UUID
import java.util.concurrent.Executors

/**
 * Intercepts Android OS Share Sheet (`SEND`, `SEND_MULTIPLE`, `VIEW` content/file)
 * and `escurel://pair?...` deep links, staging shared streams immediately into
 * private `<filesDir>/share-staging/<uuid>.bin` with a strict 50 MiB cap.
 *
 * Security invariants:
 * - Never logs URIs, pairing tokens, subjects, or shared text payloads.
 * - Sanitizes filenames (strips path separators and control characters).
 * - Always closes content streams via `.use {}` and deletes oversized partial files.
 */
object ShareIntentHandler {
  private const val MAX_SHARE_BYTES: Long = 50L * 1024L * 1024L
  private const val COPY_BUFFER_BYTES: Int = 64 * 1024
  private const val STAGING_DIR_NAME: String = "share-staging"
  private const val MAX_FILENAME_LEN: Int = 128
  private const val MAX_TEXT_CHARS: Int = 256 * 1024
  private const val MAX_RETRY_ATTEMPTS: Int = 40
  private const val RETRY_DELAY_MS: Long = 250L

  private val mainHandler = Handler(Looper.getMainLooper())
  private val copyExecutor = Executors.newSingleThreadExecutor()
  private val pendingDispatches = ArrayDeque<PendingDispatch>()
  private var webViewRef: WebView? = null
  private var bridgeCheckScheduled: Boolean = false

  private sealed class PendingDispatch {
    data class PairUri(val uri: String) : PendingDispatch()
    data class Share(val payload: JSONObject) : PendingDispatch()
    data class StagedFile(
      val stagingName: String,
      val filename: String,
      val mime: String,
      val title: String?,
    ) : PendingDispatch()
    data class ShareError(val message: String) : PendingDispatch()
  }

  fun attachWebView(webView: WebView) {
    mainHandler.post {
      webViewRef = webView
      bridgeCheckScheduled = false
      flushPending(attempt = 0)
    }
  }

  fun handleIntent(context: Context, intent: Intent?) {
    if (intent == null) return
    val action = intent.action ?: return
    val appContext = context.applicationContext

    when (action) {
      Intent.ACTION_VIEW -> {
        val data = intent.data ?: return
        if (data.scheme.equals("escurel", ignoreCase = true) &&
          data.host.equals("pair", ignoreCase = true)
        ) {
          enqueueDispatch(PendingDispatch.PairUri(data.toString()))
          return
        }
        if (data.scheme.equals("content", ignoreCase = true) ||
          data.scheme.equals("file", ignoreCase = true)
        ) {
          stageUriAsync(appContext, data, intent.type, null)
        }
      }

      Intent.ACTION_SEND -> {
        val title = intent.getStringExtra(Intent.EXTRA_SUBJECT)?.trim()?.take(240)
        val text = intent.getStringExtra(Intent.EXTRA_TEXT)?.take(MAX_TEXT_CHARS)
        val streamUri = getParcelableUri(intent, Intent.EXTRA_STREAM)
        if (streamUri != null) {
          stageUriAsync(appContext, streamUri, intent.type, title)
        }
        if (!text.isNullOrBlank()) {
          val payload = JSONObject().apply {
            if (!title.isNullOrBlank()) put("title", title)
            put("text", text)
          }
          enqueueDispatch(PendingDispatch.Share(payload))
        }
      }

      Intent.ACTION_SEND_MULTIPLE -> {
        val title = intent.getStringExtra(Intent.EXTRA_SUBJECT)?.trim()?.take(240)
        val uris = getParcelableUriList(intent, Intent.EXTRA_STREAM)
        for (uri in uris) {
          stageUriAsync(appContext, uri, intent.type, title)
        }
        val text = intent.getStringExtra(Intent.EXTRA_TEXT)?.take(MAX_TEXT_CHARS)
        if (!text.isNullOrBlank()) {
          val payload = JSONObject().apply {
            if (!title.isNullOrBlank()) put("title", title)
            put("text", text)
          }
          enqueueDispatch(PendingDispatch.Share(payload))
        }
      }
    }
  }

  private fun stageUriAsync(
    context: Context,
    uri: Uri,
    intentMime: String?,
    title: String?,
  ) {
    val resolver = context.contentResolver
    // Open stream immediately on arrival before temporary URI read grants expire.
    val openedStream: InputStream = try {
      resolver.openInputStream(uri) ?: run {
        emitShareError("Could not open shared file.")
        return
      }
    } catch (_: Exception) {
      emitShareError("Could not open shared file.")
      return
    }
    val (safeFilename, mime) = try {
      val rawName = queryDisplayName(resolver, uri) ?: uri.lastPathSegment
      val resolvedMime = (try {
        resolver.getType(uri)
      } catch (_: Exception) {
        null
      } ?: intentMime ?: "application/octet-stream")
        .trim()
        .ifEmpty { "application/octet-stream" }
      Pair(sanitizeFilename(rawName), resolvedMime)
    } catch (_: Exception) {
      openedStream.closeQuietly()
      emitShareError("Could not read shared file metadata.")
      return
    }

    try {
      copyExecutor.execute {
        val result = stageStreamBounded(context.filesDir, openedStream)
        val stagingName = result.first
        val errMessage = result.second
        if (stagingName != null) {
          enqueueDispatch(
            PendingDispatch.StagedFile(
              stagingName = stagingName,
              filename = safeFilename,
              mime = mime,
              title = title,
            ),
          )
        } else {
          emitShareError(errMessage ?: "Could not save shared file.")
        }
      }
    } catch (_: Exception) {
      openedStream.closeQuietly()
      emitShareError("Could not process shared file.")
    }
  }

  private fun stageStreamBounded(filesDir: File, stream: InputStream): Pair<String?, String?> {
    val stagingDir = File(filesDir, STAGING_DIR_NAME)
    if (!stagingDir.exists() && !stagingDir.mkdirs()) {
      stream.closeQuietly()
      return Pair(null, "Could not prepare storage for shared file.")
    }
    val stagingName = "${UUID.randomUUID()}.bin"
    val targetFile = File(stagingDir, stagingName)
    var totalBytes = 0L
    val buffer = ByteArray(COPY_BUFFER_BYTES)

    return try {
      stream.use { input ->
        FileOutputStream(targetFile).use { output ->
          while (true) {
            val read = input.read(buffer)
            if (read <= 0) break
            totalBytes += read.toLong()
            if (totalBytes > MAX_SHARE_BYTES) {
              throw SizeLimitExceededException()
            }
            output.write(buffer, 0, read)
          }
          output.fd.sync()
        }
      }
      Pair(stagingName, null)
    } catch (_: SizeLimitExceededException) {
      targetFile.delete()
      Pair(null, "Shared file exceeds the 50 MiB limit.")
    } catch (_: Exception) {
      targetFile.delete()
      Pair(null, "Could not read shared file.")
    }
  }

  private class SizeLimitExceededException : Exception()

  private fun emitShareError(safeMessage: String) {
    enqueueDispatch(PendingDispatch.ShareError(safeMessage))
  }

  private fun queryDisplayName(resolver: ContentResolver, uri: Uri): String? {
    if (!uri.scheme.equals("content", ignoreCase = true)) return null
    return try {
      resolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { cursor ->
        if (cursor.moveToFirst()) {
          val idx = cursor.getColumnIndex(OpenableColumns.DISPLAY_NAME)
          if (idx >= 0) cursor.getString(idx) else null
        } else {
          null
        }
      }
    } catch (_: Exception) {
      null
    }
  }

  private fun sanitizeFilename(raw: String?): String {
    if (raw.isNullOrBlank()) return "shared-file.bin"
    val base = raw.replace('\\', '/').substringAfterLast('/')
    val cleaned = buildString(base.length) {
      for (ch in base) {
        if (ch.code < 0x20 || ch.code == 0x7f || ch == ':' || ch == '*' || ch == '?' ||
          ch == '"' || ch == '<' || ch == '>' || ch == '|'
        ) {
          append('_')
        } else {
          append(ch)
        }
      }
    }.trim(' ', '.').take(MAX_FILENAME_LEN)
    return cleaned.ifEmpty { "shared-file.bin" }
  }

  private fun enqueueDispatch(item: PendingDispatch) {
    mainHandler.post {
      pendingDispatches.addLast(item)
      flushPending(attempt = 0)
    }
  }

  private fun flushPending(attempt: Int) {
    val webView = webViewRef ?: return
    val readyCheckJs = "(function(){return !!(window.__TAURI__&&window.__TAURI__.core&&window.__TAURI__.event&&typeof window.__ESCUREL_HANDLE_SHARE__==='function');})()"
    webView.evaluateJavascript(readyCheckJs) { result ->
      if (result == "true") {
        bridgeCheckScheduled = false
        installQrScannerBridge(webView)
        while (pendingDispatches.isNotEmpty()) {
          val item = pendingDispatches.removeFirst()
          dispatchNow(webView, item)
        }
      } else if (attempt < MAX_RETRY_ATTEMPTS) {
        if (!bridgeCheckScheduled || attempt > 0) {
          bridgeCheckScheduled = true
          mainHandler.postDelayed({ flushPending(attempt + 1) }, RETRY_DELAY_MS)
        }
      } else {
        bridgeCheckScheduled = false
      }
    }
  }

  private fun dispatchNow(webView: WebView, item: PendingDispatch) {
    val js = when (item) {
      is PendingDispatch.PairUri -> {
        val encoded = JSONObject.quote(item.uri)
        "(function(){try{if(window.__TAURI__&&window.__TAURI__.event){window.__TAURI__.event.emit('escurel://pair-uri',$encoded);}}catch(_){}})();"
      }

      is PendingDispatch.Share -> {
        val encoded = item.payload.toString()
        "(function(){try{if(typeof window.__ESCUREL_HANDLE_SHARE__==='function'){window.__ESCUREL_HANDLE_SHARE__($encoded);}}catch(_){}})();"
      }

      is PendingDispatch.StagedFile -> {
        val args = JSONObject().apply {
          put("stagingName", item.stagingName)
          put("filename", item.filename)
          put("mime", item.mime)
          if (!item.title.isNullOrBlank()) put("title", item.title)
        }.toString()
        val fallbackMsg = JSONObject.quote("Could not save shared file to outbox.")
        "(function(){try{var reportErr=function(m){try{if(typeof window.__ESCUREL_SHARE_ERROR__==='function'){window.__ESCUREL_SHARE_ERROR__(m);}window.dispatchEvent(new CustomEvent('escurel://share-error',{detail:{message:m}}));}catch(_){}};var c=window.__TAURI__&&window.__TAURI__.core;if(!c){reportErr($fallbackMsg);return;}c.invoke('outbox_enqueue_staged_file_cmd',$args).then(function(){return c.invoke('outbox_flush_cmd');}).catch(function(e){var msg=(e&&typeof e==='object'&&e.message)?String(e.message):$fallbackMsg;reportErr(msg);});}catch(_){}})();"
      }

      is PendingDispatch.ShareError -> {
        val encoded = JSONObject.quote(item.message)
        "(function(){try{if(typeof window.__ESCUREL_SHARE_ERROR__==='function'){window.__ESCUREL_SHARE_ERROR__($encoded);}window.dispatchEvent(new CustomEvent('escurel://share-error',{detail:{message:$encoded}}));}catch(_){}})();"
      }
    }
    webView.evaluateJavascript(js, null)
  }

  private fun installQrScannerBridge(webView: WebView) {
    val js = """
      (function(){
        if (typeof window.__ESCUREL_SCAN_QR__ === 'function') return;
        window.__ESCUREL_SCAN_QR__ = async function() {
          var core = window.__TAURI__ && window.__TAURI__.core;
          if (!core || typeof core.invoke !== 'function') {
            throw new Error('QR scanner bridge unavailable');
          }
          var perms = await core.invoke('plugin:barcode-scanner|check_permissions');
          if (!perms || perms.camera !== 'granted') {
            var requested = await core.invoke('plugin:barcode-scanner|request_permissions');
            if (!requested || requested.camera !== 'granted') {
              throw new Error('Camera permission denied. Paste the pairing link below.');
            }
          }
          var res = await core.invoke('plugin:barcode-scanner|scan', {
            windowed: false,
            formats: ['QR_CODE']
          });
          return (res && (res.content || res.value)) || '';
        };
      })();
    """.trimIndent()
    webView.evaluateJavascript(js, null)
  }

  private fun getParcelableUri(intent: Intent, key: String): Uri? {
    return if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
      intent.getParcelableExtra(key, Uri::class.java)
    } else {
      @Suppress("DEPRECATION")
      intent.getParcelableExtra(key)
    }
  }

  private fun getParcelableUriList(intent: Intent, key: String): List<Uri> {
    return if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
      intent.getParcelableArrayListExtra(key, Uri::class.java) ?: emptyList()
    } else {
      @Suppress("DEPRECATION")
      intent.getParcelableArrayListExtra<Uri>(key) ?: emptyList()
    }
  }

  private fun InputStream.closeQuietly() {
    try {
      close()
    } catch (_: Exception) {
    }
  }
}
