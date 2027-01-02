package io.escurel.desktop

import android.content.ContentResolver
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.provider.OpenableColumns
import android.util.Log
import android.webkit.WebView
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.io.FileOutputStream
import java.io.InputStream
import java.util.Collections
import java.util.Locale
import java.util.UUID
import java.util.concurrent.Executors
import java.util.concurrent.atomic.AtomicInteger

/**
 * Intercepts Android OS Share Sheet (`SEND`, `SEND_MULTIPLE`, `VIEW` `content://` only)
 * and `escurel://pair?...` deep links, staging shared streams immediately into
 * private `<filesDir>/share-staging/<uuid>.bin` with a strict 11 MiB cap.
 *
 * Security invariants:
 * - Never accepts `file://` URIs, Escurel's own package/FileProvider authorities, or app-private paths.
 * - Never logs URIs, pairing tokens, subjects, or shared text payloads.
 * - Sanitizes filenames (strips path separators and control characters).
 * - Always closes content streams via `.use {}` and deletes oversized partial files.
 *
 * Android 14+ / Gmail / Google Drive compatibility:
 * - Falls back to `intent.clipData` when `EXTRA_STREAM` is absent (deduplicating URIs).
 * - Batches attachments + `EXTRA_SUBJECT` + `EXTRA_TEXT` from a single intent into ONE
 *   Share Receipt modal so users never get duplicate/split receipts.
 */
object ShareIntentHandler {
  internal const val MAX_SHARE_BYTES: Long = 11L * 1024L * 1024L
  private const val COPY_BUFFER_BYTES: Int = 64 * 1024
  private const val STAGING_DIR_NAME: String = "share-staging"
  private const val MAX_FILENAME_LEN: Int = 128
  private const val MAX_TEXT_CHARS: Int = 256 * 1024
  private const val MAX_RETRY_ATTEMPTS: Int = 80
  private const val RETRY_DELAY_MS: Long = 250L

  private val mainHandler: Handler by lazy { Handler(Looper.getMainLooper()) }
  private val copyExecutor = Executors.newSingleThreadExecutor()
  private val pendingDispatches = ArrayDeque<PendingDispatch>()
  private var webViewRef: WebView? = null
  private var bridgeCheckScheduled: Boolean = false

  private data class StagedFileMeta(
    val stagingName: String,
    val filename: String,
    val mime: String,
    val sizeBytes: Long,
    val title: String?,
  )

  private sealed class PendingDispatch {
    data class PairUri(val uri: String) : PendingDispatch()
    data class Share(val payload: JSONObject) : PendingDispatch()
    data class ShareError(val message: String) : PendingDispatch()
  }

  private data class OpenStreamEntry(
    val stream: InputStream,
    val filename: String,
    val mime: String,
    val knownSizeBytes: Long?,
  )

  internal fun formatSizeShort(bytes: Long): String {
    val mib = 1024.0 * 1024.0
    val kib = 1024.0
    return when {
      bytes >= 1024L * 1024L -> String.format(Locale.US, "%.1f MB", bytes.toDouble() / mib)
      bytes >= 1024L -> String.format(Locale.US, "%.1f KB", bytes.toDouble() / kib)
      else -> "$bytes B"
    }
  }

  internal fun formatMaxLimitShort(maxBytes: Long): String {
    val mib = 1024L * 1024L
    return if (maxBytes >= mib && maxBytes % mib == 0L) {
      "${maxBytes / mib} MB"
    } else {
      formatSizeShort(maxBytes)
    }
  }

  internal fun formatFileTooLargeError(
    actualBytes: Long?,
    maxBytes: Long = MAX_SHARE_BYTES,
  ): String {
    val maxLabel = formatMaxLimitShort(maxBytes)
    return if (actualBytes != null && actualBytes > maxBytes) {
      "File is too large (${formatSizeShort(actualBytes)}). Maximum size is $maxLabel."
    } else {
      "File is too large. Maximum size is $maxLabel."
    }
  }

  internal fun checkPreStageFileSize(
    knownSizeBytes: Long?,
    maxBytes: Long = MAX_SHARE_BYTES,
  ): String? {
    if (knownSizeBytes != null && knownSizeBytes > maxBytes) {
      return formatFileTooLargeError(knownSizeBytes, maxBytes)
    }
    return null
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
        if (isPairingUri(data)) {
          enqueueDispatch(PendingDispatch.PairUri(data.toString()))
          return
        }
        val scheme = data.scheme?.lowercase(Locale.ROOT)
        if (scheme == "content") {
          stageBatchAsync(appContext, listOf(data), intent.type, null, null)
        } else if (scheme == "file") {
          // Defense in depth: explicit intents targeting MainActivity bypass manifest intent-filters.
          logRejectedUri("unsupported_scheme")
          emitShareError("Only content:// files can be shared with Escurel.")
        }
      }

      Intent.ACTION_SEND -> {
        val rawSubject = intent.getStringExtra(Intent.EXTRA_SUBJECT)?.take(MAX_TEXT_CHARS)
        val title = rawSubject?.trim()?.take(240)
        var text = intent.getStringExtra(Intent.EXTRA_TEXT)?.take(MAX_TEXT_CHARS)
        val uris = collectSharedUris(intent, multiple = false)
        if (uris.isEmpty() && text.isNullOrBlank()) {
          text = extractClipDataText(appContext, intent)?.take(MAX_TEXT_CHARS)
        }
        val pairingUri = extractPairingLinkFromText(text) ?: extractPairingLinkFromText(rawSubject)
        if (pairingUri != null) {
          // Intercept pairing links before note ingestion so `c` is NEVER queued or synced as a note.
          enqueueDispatch(PendingDispatch.PairUri(pairingUri))
          return
        }
        if (uris.isNotEmpty()) {
          stageBatchAsync(appContext, uris, intent.type, title, text)
        } else if (!text.isNullOrBlank()) {
          enqueueTextShare(title, text)
        }
      }

      Intent.ACTION_SEND_MULTIPLE -> {
        val rawSubject = intent.getStringExtra(Intent.EXTRA_SUBJECT)?.take(MAX_TEXT_CHARS)
        val title = rawSubject?.trim()?.take(240)
        var text = intent.getStringExtra(Intent.EXTRA_TEXT)?.take(MAX_TEXT_CHARS)
        val uris = collectSharedUris(intent, multiple = true)
        if (uris.isEmpty() && text.isNullOrBlank()) {
          text = extractClipDataText(appContext, intent)?.take(MAX_TEXT_CHARS)
        }
        val pairingUri = extractPairingLinkFromText(text) ?: extractPairingLinkFromText(rawSubject)
        if (pairingUri != null) {
          // Intercept pairing links before note ingestion so `c` is NEVER queued or synced as a note.
          enqueueDispatch(PendingDispatch.PairUri(pairingUri))
          return
        }
        if (uris.isNotEmpty()) {
          stageBatchAsync(appContext, uris, intent.type, title, text)
        } else if (!text.isNullOrBlank()) {
          enqueueTextShare(title, text)
        }
      }
    }
  }

  /**
   * Collect distinct shared URIs from `EXTRA_STREAM`, falling back to `intent.clipData`
   * when `EXTRA_STREAM` is omitted (common on Android 14+ / Gmail / Google Drive).
   */
  internal fun collectSharedUris(intent: Intent, multiple: Boolean): List<Uri> {
    val ordered = LinkedHashMap<String, Uri>()
    if (multiple) {
      for (uri in getParcelableUriList(intent, Intent.EXTRA_STREAM)) {
        ordered.putIfAbsent(uri.toString(), uri)
      }
    } else {
      getParcelableUri(intent, Intent.EXTRA_STREAM)?.let { uri ->
        ordered.putIfAbsent(uri.toString(), uri)
      }
    }
    if (ordered.isEmpty()) {
      val clip = intent.clipData
      if (clip != null) {
        for (i in 0 until clip.itemCount) {
          val uri = clip.getItemAt(i)?.uri ?: continue
          ordered.putIfAbsent(uri.toString(), uri)
        }
      }
    }
    return ordered.values.toList()
  }

  private fun extractClipDataText(context: Context, intent: Intent): String? {
    val clip = intent.clipData ?: return null
    val parts = mutableListOf<String>()
    for (i in 0 until clip.itemCount) {
      val item = clip.getItemAt(i) ?: continue
      val raw = item.text?.toString()
        ?: if (item.uri == null) {
          try {
            item.coerceToText(context)?.toString()
          } catch (_: Exception) {
            null
          }
        } else {
          null
        }
      if (!raw.isNullOrBlank()) parts.add(raw)
    }
    return parts.joinToString("\n").ifBlank { null }
  }

  internal fun isPairingUri(uri: Uri): Boolean {
    val scheme = uri.scheme?.lowercase() ?: return false
    if (scheme == "escurel" && uri.host.equals("pair", ignoreCase = true)) {
      return true
    }
    if (scheme == "escurel-pair" || scheme == "epl-pair") {
      return true
    }
    if ((scheme == "https" || scheme == "http") &&
      !uri.host.isNullOrBlank() &&
      uri.path == "/pair" &&
      !uri.encodedFragment.isNullOrBlank()
    ) {
      return true
    }
    return false
  }

  private fun unwrapMatchedPair(s: String): String? {
    if (s.length < 2) return null
    val pairs = listOf(
      Pair('"', '"'),
      Pair('\'', '\''),
      Pair('`', '`'),
      Pair('<', '>'),
      Pair('(', ')'),
      Pair('[', ']'),
      Pair('«', '»'),
      Pair('\u201C', '\u201D'),
      Pair('\u2018', '\u2019'),
    )
    for ((open, close) in pairs) {
      if (s.first() == open && s.last() == close) {
        return s.substring(1, s.length - 1)
      }
    }
    return null
  }

  private fun trimWrappingPunctuation(raw: String): String {
    var s = raw.trim(' ')
    val closers = setOf('"', '\'', '`', '>', ')', ']', '»', '\u201D', '\u2019')
    while (s.length >= 2) {
      val inner = unwrapMatchedPair(s)
      if (inner != null) {
        s = inner.trim(' ')
        continue
      }
      val last = s.last()
      if (last == '.' || last == ',' || last == ';' || last == '!') {
        val prefix = s.substring(0, s.length - 1)
        if (last == '.' && prefix.endsWith(".")) break
        if (prefix.isNotEmpty() && closers.contains(prefix.last()) && unwrapMatchedPair(prefix) != null) {
          s = prefix.trim(' ')
          continue
        }
        val sep = prefix.indexOf('#').let { if (it >= 0) it else prefix.indexOf('?') }
        if (sep >= 0) {
          val tail = prefix.substring(sep + 1)
          val lastSeg = tail.substringAfterLast('&')
          val key = lastSeg.substringBefore('=', "")
          if (key.isNotEmpty() && key !in setOf("c", "k", "ok", "code", "secret", "root", "token")) {
            s = prefix
          }
        }
      }
      break
    }
    return s
  }

  internal fun looksLikePairingLink(raw: String): Boolean {
    val trimmed = trimWrappingPunctuation(raw)
    if (trimmed.isEmpty() || trimmed.any { it.isWhitespace() || it.isISOControl() }) {
      return false
    }
    val lower = trimmed.lowercase()
    if (lower.startsWith("escurel://pair?") ||
      lower.startsWith("escurel://pair/?") ||
      lower.startsWith("escurel-pair://") ||
      lower.startsWith("epl-pair://")
    ) {
      return true
    }
    val rest = when {
      lower.startsWith("https://") -> lower.removePrefix("https://")
      lower.startsWith("http://") -> lower.removePrefix("http://")
      else -> return false
    }
    val hashIdx = rest.indexOf('#')
    if (hashIdx <= 0 || hashIdx >= rest.length - 1) return false
    val beforeHash = rest.substring(0, hashIdx)
    val beforeQuery = beforeHash.substringBefore('?')
    val slashIdx = beforeQuery.indexOf('/')
    if (slashIdx <= 0) return false
    val path = beforeQuery.substring(slashIdx + 1)
    return path == "pair" || path == "pair/"
  }

  private fun asciiLower(s: String): String {
    return buildString(s.length) {
      for (ch in s) {
        append(if (ch in 'A'..'Z') (ch.code + 32).toChar() else ch)
      }
    }
  }

  internal fun extractPairingLinkFromText(text: String?): String? {
    if (text.isNullOrBlank()) return null
    if (looksLikePairingLink(text)) {
      return trimWrappingPunctuation(text)
    }
    val prefixes = listOf(
      "https://",
      "http://",
      "escurel://pair?",
      "escurel://pair/?",
      "escurel-pair://",
      "epl-pair://",
    )
    val stopChars = setOf('"', '\'', '`', '<', '>', '\u201C', '\u201D', '\u2018', '\u2019', '«', '»')
    val lower = asciiLower(text)
    val starts = mutableListOf<Int>()
    for (prefix in prefixes) {
      var from = 0
      while (true) {
        val pos = lower.indexOf(prefix, from)
        if (pos < 0) break
        starts.add(pos)
        from = pos + prefix.length
      }
    }
    starts.sort()
    var lastStart = -1
    for (start in starts) {
      if (start == lastStart) continue
      lastStart = start
      var end = text.length
      var bracketDepth = 0
      var parenDepth = 0
      for (i in start until text.length) {
        val ch = text[i]
        if (ch.isWhitespace() || ch.isISOControl() || stopChars.contains(ch)) {
          end = i
          break
        }
        when (ch) {
          '[' -> bracketDepth++
          ']' -> {
            if (bracketDepth == 0) {
              end = i
              break
            }
            bracketDepth--
          }
          '(' -> parenDepth++
          ')' -> {
            if (parenDepth == 0) {
              end = i
              break
            }
            parenDepth--
          }
        }
      }
      val cleaned = trimWrappingPunctuation(text.substring(start, end))
      if (looksLikePairingLink(cleaned)) {
        return cleaned
      }
    }
    return null
  }

  private fun enqueueTextShare(title: String?, text: String) {
    val payload = JSONObject().apply {
      if (!title.isNullOrBlank()) put("title", title)
      put("text", text)
    }
    enqueueDispatch(PendingDispatch.Share(payload))
  }

  internal fun validateShareUri(context: Context, uri: Uri): ShareUriValidationResult {
    val privateDirs = collectAppPrivateDirs(context)
    return ShareUriValidator.validate(uri, context.packageName, privateDirs)
  }

  private fun collectAppPrivateDirs(context: Context): List<String> {
    val dirs = LinkedHashSet<String>()
    fun addDir(dir: File?) {
      if (dir == null) return
      dirs.add(dir.absolutePath)
      try {
        dirs.add(dir.canonicalPath)
      } catch (_: Exception) {
      }
    }
    addDir(context.filesDir)
    addDir(context.cacheDir)
    addDir(context.noBackupFilesDir)
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.N) {
      addDir(context.dataDir)
    } else {
      addDir(context.filesDir?.parentFile)
    }
    return dirs.toList()
  }

  private fun logRejectedUri(reasonCode: String?) {
    try {
      // Never log the URI itself; only log the fixed safe reason category.
      Log.w("ShareIntentHandler", "Rejected shared URI: ${reasonCode ?: "invalid_uri"}")
    } catch (_: Throwable) {
    }
  }

  private fun stageBatchAsync(
    context: Context,
    uris: List<Uri>,
    intentMime: String?,
    title: String?,
    text: String?,
  ) {
    val resolver = context.contentResolver
    val entries = mutableListOf<OpenStreamEntry>()
    val openErrors = mutableListOf<String>()

    // Validate every URI strictly before opening any stream or creating staging files.
    // Open valid streams immediately on arrival before temporary URI read grants expire.
    for (uri in uris) {
      val validation = validateShareUri(context, uri)
      if (!validation.allowed) {
        logRejectedUri(validation.reasonCode)
        openErrors.add(validation.userMessage ?: "Unsupported shared file URI.")
        continue
      }
      val knownSize = queryOpenableSize(resolver, uri)
      val sizeError = checkPreStageFileSize(knownSize)
      if (sizeError != null) {
        openErrors.add(sizeError)
        continue
      }
      val openedStream: InputStream = try {
        resolver.openInputStream(uri) ?: run {
          openErrors.add("Could not open shared file.")
          continue
        }
      } catch (_: Exception) {
        openErrors.add("Could not open shared file.")
        continue
      }
      val meta = try {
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
        openErrors.add("Could not read shared file metadata.")
        continue
      }
      entries.add(OpenStreamEntry(openedStream, meta.first, meta.second, knownSize))
    }

    if (entries.isEmpty()) {
      for (msg in openErrors.distinct()) {
        emitShareError(msg)
      }
      if (!text.isNullOrBlank()) {
        enqueueTextShare(title, text)
      }
      return
    }

    val remaining = AtomicInteger(entries.size)
    val stagedFiles = Collections.synchronizedList(mutableListOf<StagedFileMeta>())
    val stageErrors = Collections.synchronizedList(openErrors.toMutableList())

    fun finishOne() {
      if (remaining.decrementAndGet() != 0) return
      val filesSnapshot = synchronized(stagedFiles) { stagedFiles.toList() }
      val errorsSnapshot = synchronized(stageErrors) { stageErrors.distinct() }
      for (err in errorsSnapshot) {
        emitShareError(err)
      }
      if (filesSnapshot.isNotEmpty() || !text.isNullOrBlank()) {
        val payload = JSONObject().apply {
          if (!title.isNullOrBlank()) put("title", title)
          if (!text.isNullOrBlank()) put("text", text)
          if (filesSnapshot.isNotEmpty()) {
            val arr = JSONArray()
            for (f in filesSnapshot) {
              arr.put(
                JSONObject().apply {
                  put("stagingName", f.stagingName)
                  put("filename", f.filename)
                  put("mime", f.mime)
                  put("sizeBytes", f.sizeBytes)
                  if (!f.title.isNullOrBlank()) put("title", f.title)
                },
              )
            }
            put("stagedFiles", arr)
          }
        }
        enqueueDispatch(PendingDispatch.Share(payload))
      }
    }

    for (entry in entries) {
      try {
        copyExecutor.execute {
          val result = stageStreamBounded(
            filesDir = context.filesDir,
            stream = entry.stream,
            knownSizeBytes = entry.knownSizeBytes,
          )
          if (result.stagingName != null) {
            stagedFiles.add(
              StagedFileMeta(
                stagingName = result.stagingName,
                filename = entry.filename,
                mime = entry.mime,
                sizeBytes = result.bytesWritten,
                title = title,
              ),
            )
          } else {
            stageErrors.add(result.errorMessage ?: "Could not save shared file.")
          }
          finishOne()
        }
      } catch (_: Exception) {
        entry.stream.closeQuietly()
        stageErrors.add("Could not process shared file.")
        finishOne()
      }
    }
  }

  internal data class StageResult(
    val stagingName: String?,
    val bytesWritten: Long,
    val errorMessage: String?,
  )

  internal fun stageStreamBounded(
    filesDir: File,
    stream: InputStream,
    maxBytes: Long = MAX_SHARE_BYTES,
    knownSizeBytes: Long? = null,
  ): StageResult {
    val preError = checkPreStageFileSize(knownSizeBytes, maxBytes)
    if (preError != null) {
      stream.closeQuietly()
      return StageResult(null, 0L, preError)
    }
    val stagingDir = File(filesDir, STAGING_DIR_NAME)
    if (!stagingDir.exists() && !stagingDir.mkdirs()) {
      stream.closeQuietly()
      return StageResult(null, 0L, "Could not prepare storage for shared file.")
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
            if (totalBytes > maxBytes) {
              throw SizeLimitExceededException()
            }
            output.write(buffer, 0, read)
          }
          output.fd.sync()
        }
      }
      StageResult(stagingName, totalBytes, null)
    } catch (_: SizeLimitExceededException) {
      targetFile.delete()
      StageResult(null, 0L, formatFileTooLargeError(knownSizeBytes, maxBytes))
    } catch (_: Exception) {
      targetFile.delete()
      StageResult(null, 0L, "Could not read shared file.")
    }
  }

  private class SizeLimitExceededException : Exception()

  private fun emitShareError(safeMessage: String) {
    enqueueDispatch(PendingDispatch.ShareError(safeMessage))
  }

  private fun queryOpenableSize(resolver: ContentResolver, uri: Uri): Long? {
    if (!uri.scheme.equals("content", ignoreCase = true)) return null
    return try {
      resolver.query(uri, arrayOf(OpenableColumns.SIZE), null, null, null)?.use { cursor ->
        if (cursor.moveToFirst()) {
          val idx = cursor.getColumnIndex(OpenableColumns.SIZE)
          if (idx >= 0 && !cursor.isNull(idx)) {
            val value = cursor.getLong(idx)
            if (value >= 0L) value else null
          } else {
            null
          }
        } else {
          null
        }
      }
    } catch (_: Exception) {
      null
    }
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
    val readyCheckJs = "(function(){return !!(document.readyState!=='loading'&&window.__TAURI__&&window.__TAURI__.core&&window.__TAURI__.event&&typeof window.__ESCUREL_HANDLE_SHARE__==='function');})()"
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
