package io.escurel.desktop

import java.io.File
import java.security.KeyStore
import java.util.Base64
import android.Manifest
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.content.res.Configuration
import android.graphics.Bitmap
import android.graphics.Color
import android.net.ConnectivityManager
import android.net.Network
import android.net.NetworkCapabilities
import android.net.NetworkRequest
import android.net.ProxyInfo
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.os.Message
import android.view.View
import android.webkit.ConsoleMessage
import android.webkit.GeolocationPermissions
import android.webkit.JavascriptInterface
import android.webkit.JsPromptResult
import android.webkit.JsResult
import android.webkit.PermissionRequest
import android.webkit.ValueCallback
import android.webkit.WebChromeClient
import android.webkit.WebView
import androidx.activity.SystemBarStyle
import androidx.activity.enableEdgeToEdge
import androidx.core.app.ActivityCompat
import androidx.core.content.ContextCompat
import androidx.core.view.ViewCompat
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.webkit.WebViewCompat
import androidx.webkit.WebViewFeature
import org.json.JSONArray
import org.json.JSONObject

class MainActivity : TauriActivity() {
  companion object {
    private const val REQUEST_CODE_RECORD_AUDIO = 4101
  }

  private var proxyWebView: WebView? = null
  private var networkCallback: ConnectivityManager.NetworkCallback? = null
  private var pendingAudioPermissionRequest: PermissionRequest? = null
  private var webThemeOverrideDark: Boolean? = null

  override fun onCreate(savedInstanceState: Bundle?) {
    enableEdgeToEdge(
      statusBarStyle = SystemBarStyle.auto(Color.TRANSPARENT, Color.TRANSPARENT),
      navigationBarStyle = SystemBarStyle.auto(Color.TRANSPARENT, Color.TRANSPARENT),
    )
    super.onCreate(savedInstanceState)
    applyThemeChrome()
    applySystemBarInsets()
    exportDebugUserCaBundle()
    ShareIntentHandler.handleIntent(this, intent)
    registerProxyCallback()
  }

  override fun onDestroy() {
    denyAndClearPendingAudioPermission()
    unregisterProxyCallback()
    try {
      proxyWebView?.removeJavascriptInterface(SystemBarThemePolicy.BRIDGE_NAME)
    } catch (_: Exception) {
    }
    proxyWebView = null
    super.onDestroy()
  }

  override fun onConfigurationChanged(newConfig: Configuration) {
    super.onConfigurationChanged(newConfig)
    applyThemeChrome(newConfig)
  }

  override fun onNewIntent(intent: Intent) {
    super.onNewIntent(intent)
    setIntent(intent)
    ShareIntentHandler.handleIntent(this, intent)
  }

  override fun setContentView(view: View?) {
    super.setContentView(view)
    // Wry installs `RustWebChromeClient` after `onWebViewCreate` and immediately before
    // `setContentView(webview)`. Wrapping here preserves all Tauri WebChromeClient callbacks
    // before any WebView JS invokes `getUserMedia`.
    if (view is WebView) {
      installAudioPermissionWebChromeClient(view)
    }
  }

  override fun onWebViewCreate(webView: WebView) {
    super.onWebViewCreate(webView)
    proxyWebView = webView
    webView.addJavascriptInterface(
      EscurelSystemUiBridge(webView),
      SystemBarThemePolicy.BRIDGE_NAME,
    )
    ShareIntentHandler.attachWebView(webView)
    // Idempotent fallback in case a future Wry version installs `RustWebChromeClient` later.
    webView.post { installAudioPermissionWebChromeClient(webView) }
    webView.postDelayed({ pushAndroidSystemProxy() }, 800L)
  }

  override fun onRequestPermissionsResult(
    requestCode: Int,
    permissions: Array<out String>,
    grantResults: IntArray,
  ) {
    super.onRequestPermissionsResult(requestCode, permissions, grantResults)
    if (requestCode != REQUEST_CODE_RECORD_AUDIO) return
    val granted = WebViewAudioPermissionPolicy.isPermissionGranted(
      permissions = permissions,
      grantResults = grantResults,
      targetPermission = Manifest.permission.RECORD_AUDIO,
      grantedValue = PackageManager.PERMISSION_GRANTED,
    )
    runOnUiThread {
      val pending = pendingAudioPermissionRequest ?: return@runOnUiThread
      pendingAudioPermissionRequest = null
      if (granted) {
        safeGrant(pending, arrayOf(PermissionRequest.RESOURCE_AUDIO_CAPTURE))
      } else {
        safeDeny(pending)
      }
    }
  }

  private fun installAudioPermissionWebChromeClient(webView: WebView) {
    val existing = getCurrentWebChromeClient(webView)
    if (existing is AudioPermissionWebChromeClient) return
    webView.webChromeClient = AudioPermissionWebChromeClient(
      delegate = existing,
      onPermissionRequested = { request -> handleWebViewPermissionRequest(request) },
      onPermissionCanceled = { request -> handleWebViewPermissionCanceled(request) },
    )
  }

  private fun getCurrentWebChromeClient(webView: WebView): WebChromeClient? {
    return if (WebViewFeature.isFeatureSupported(WebViewFeature.GET_WEB_CHROME_CLIENT)) {
      WebViewCompat.getWebChromeClient(webView)
    } else if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
      webView.webChromeClient
    } else {
      null
    }
  }

  private fun handleWebViewPermissionRequest(request: PermissionRequest) {
    runOnUiThread {
      val decision = WebViewAudioPermissionPolicy.evaluate(
        rawOrigin = request.origin?.toString(),
        requestedResources = request.resources,
      )
      if (!decision.allowed) {
        safeDeny(request)
        return@runOnUiThread
      }

      val hasAudioPermission = ContextCompat.checkSelfPermission(
        this,
        Manifest.permission.RECORD_AUDIO,
      ) == PackageManager.PERMISSION_GRANTED
      if (hasAudioPermission) {
        safeGrant(request, decision.grantedResources.toTypedArray())
        return@runOnUiThread
      }

      val previous = pendingAudioPermissionRequest
      if (previous != null && previous !== request) {
        safeDeny(previous)
      }
      pendingAudioPermissionRequest = request
      ActivityCompat.requestPermissions(
        this,
        arrayOf(Manifest.permission.RECORD_AUDIO),
        REQUEST_CODE_RECORD_AUDIO,
      )
    }
  }

  private fun handleWebViewPermissionCanceled(request: PermissionRequest) {
    runOnUiThread {
      if (pendingAudioPermissionRequest === request) {
        pendingAudioPermissionRequest = null
      }
    }
  }

  private fun denyAndClearPendingAudioPermission() {
    val pending = pendingAudioPermissionRequest ?: return
    pendingAudioPermissionRequest = null
    safeDeny(pending)
  }

  private fun safeGrant(request: PermissionRequest, resources: Array<String>) {
    try {
      request.grant(resources)
    } catch (_: IllegalStateException) {
    }
  }

  private fun safeDeny(request: PermissionRequest) {
    try {
      request.deny()
    } catch (_: IllegalStateException) {
    }
  }

  /**
   * Delegating wrapper around Tauri's `RustWebChromeClient` that enforces strict local-origin
   * audio-only permission grants while forwarding every other WebChromeClient callback intact.
   */
  private class AudioPermissionWebChromeClient(
    private val delegate: WebChromeClient?,
    private val onPermissionRequested: (PermissionRequest) -> Unit,
    private val onPermissionCanceled: (PermissionRequest) -> Unit,
  ) : WebChromeClient() {
    override fun onPermissionRequest(request: PermissionRequest?) {
      if (request == null) return
      onPermissionRequested(request)
    }

    override fun onPermissionRequestCanceled(request: PermissionRequest?) {
      if (request == null) return
      onPermissionCanceled(request)
    }

    override fun onProgressChanged(view: WebView?, newProgress: Int) {
      if (delegate != null) delegate.onProgressChanged(view, newProgress)
      else super.onProgressChanged(view, newProgress)
    }

    override fun onReceivedTitle(view: WebView?, title: String?) {
      if (delegate != null && view != null && title != null) delegate.onReceivedTitle(view, title)
      else super.onReceivedTitle(view, title)
    }

    override fun onReceivedIcon(view: WebView?, icon: Bitmap?) {
      if (delegate != null) delegate.onReceivedIcon(view, icon)
      else super.onReceivedIcon(view, icon)
    }

    override fun onReceivedTouchIconUrl(view: WebView?, url: String?, precomposed: Boolean) {
      if (delegate != null) delegate.onReceivedTouchIconUrl(view, url, precomposed)
      else super.onReceivedTouchIconUrl(view, url, precomposed)
    }

    override fun onShowCustomView(view: View?, callback: CustomViewCallback?) {
      if (delegate != null && view != null && callback != null) {
        delegate.onShowCustomView(view, callback)
      } else {
        super.onShowCustomView(view, callback)
      }
    }

    override fun onHideCustomView() {
      if (delegate != null) delegate.onHideCustomView() else super.onHideCustomView()
    }

    override fun onCreateWindow(
      view: WebView?,
      isDialog: Boolean,
      isUserGesture: Boolean,
      resultMsg: Message?,
    ): Boolean {
      return delegate?.onCreateWindow(view, isDialog, isUserGesture, resultMsg)
        ?: super.onCreateWindow(view, isDialog, isUserGesture, resultMsg)
    }

    override fun onRequestFocus(view: WebView?) {
      if (delegate != null) delegate.onRequestFocus(view) else super.onRequestFocus(view)
    }

    override fun onCloseWindow(window: WebView?) {
      if (delegate != null) delegate.onCloseWindow(window) else super.onCloseWindow(window)
    }

    override fun onJsAlert(
      view: WebView?,
      url: String?,
      message: String?,
      result: JsResult?,
    ): Boolean {
      return if (delegate != null && view != null && url != null && message != null && result != null) {
        delegate.onJsAlert(view, url, message, result)
      } else {
        super.onJsAlert(view, url, message, result)
      }
    }

    override fun onJsConfirm(
      view: WebView?,
      url: String?,
      message: String?,
      result: JsResult?,
    ): Boolean {
      return if (delegate != null && view != null && url != null && message != null && result != null) {
        delegate.onJsConfirm(view, url, message, result)
      } else {
        super.onJsConfirm(view, url, message, result)
      }
    }

    override fun onJsPrompt(
      view: WebView?,
      url: String?,
      message: String?,
      defaultValue: String?,
      result: JsPromptResult?,
    ): Boolean {
      return if (
        delegate != null &&
        view != null &&
        url != null &&
        message != null &&
        defaultValue != null &&
        result != null
      ) {
        delegate.onJsPrompt(view, url, message, defaultValue, result)
      } else {
        super.onJsPrompt(view, url, message, defaultValue, result)
      }
    }

    override fun onJsBeforeUnload(
      view: WebView?,
      url: String?,
      message: String?,
      result: JsResult?,
    ): Boolean {
      return delegate?.onJsBeforeUnload(view, url, message, result)
        ?: super.onJsBeforeUnload(view, url, message, result)
    }

    override fun onGeolocationPermissionsShowPrompt(
      origin: String?,
      callback: GeolocationPermissions.Callback?,
    ) {
      if (delegate != null && origin != null && callback != null) {
        delegate.onGeolocationPermissionsShowPrompt(origin, callback)
      } else {
        super.onGeolocationPermissionsShowPrompt(origin, callback)
      }
    }

    override fun onGeolocationPermissionsHidePrompt() {
      if (delegate != null) delegate.onGeolocationPermissionsHidePrompt()
      else super.onGeolocationPermissionsHidePrompt()
    }

    override fun onConsoleMessage(consoleMessage: ConsoleMessage?): Boolean {
      return if (delegate != null && consoleMessage != null) {
        delegate.onConsoleMessage(consoleMessage)
      } else {
        super.onConsoleMessage(consoleMessage)
      }
    }

    override fun getDefaultVideoPoster(): Bitmap? {
      return delegate?.defaultVideoPoster ?: super.getDefaultVideoPoster()
    }

    override fun getVideoLoadingProgressView(): View? {
      return delegate?.videoLoadingProgressView ?: super.getVideoLoadingProgressView()
    }

    override fun getVisitedHistory(callback: ValueCallback<Array<String>>?) {
      if (delegate != null) delegate.getVisitedHistory(callback)
      else super.getVisitedHistory(callback)
    }

    override fun onShowFileChooser(
      webView: WebView?,
      filePathCallback: ValueCallback<Array<Uri>>?,
      fileChooserParams: FileChooserParams?,
    ): Boolean {
      return if (
        delegate != null &&
        webView != null &&
        filePathCallback != null &&
        fileChooserParams != null
      ) {
        delegate.onShowFileChooser(webView, filePathCallback, fileChooserParams)
      } else {
        super.onShowFileChooser(webView, filePathCallback, fileChooserParams)
      }
    }
  }

  private fun registerProxyCallback() {
    try {
      val cm = getSystemService(Context.CONNECTIVITY_SERVICE) as? ConnectivityManager ?: return
      val cb = object : ConnectivityManager.NetworkCallback() {
        override fun onAvailable(network: Network) {
          pushAndroidSystemProxy()
        }

        override fun onLinkPropertiesChanged(network: Network, linkProperties: android.net.LinkProperties) {
          pushAndroidSystemProxy()
        }

        override fun onLost(network: Network) {
          pushAndroidSystemProxy()
        }
      }
      val req = NetworkRequest.Builder()
        .addCapability(NetworkCapabilities.NET_CAPABILITY_INTERNET)
        .build()
      cm.registerNetworkCallback(req, cb)
      networkCallback = cb
    } catch (_: Exception) {
      // Non-fatal: Rust falls back to Direct if ConnectivityManager callback is unavailable.
    }
  }

  private fun unregisterProxyCallback() {
    try {
      val cb = networkCallback ?: return
      val cm = getSystemService(Context.CONNECTIVITY_SERVICE) as? ConnectivityManager ?: return
      cm.unregisterNetworkCallback(cb)
      networkCallback = null
    } catch (_: Exception) {
    }
  }

  /**
   * Reads `ConnectivityManager.getDefaultProxy()` and pushes it into Rust's `OsProxyBridge`
   * via Tauri IPC (`set_android_system_proxy_cmd`). Never logs proxy hosts or credentials.
   * PAC/auto-detected proxies are flagged `isPac = true` so Rust refuses to send credentials.
   */
  private fun pushAndroidSystemProxy() {
    val wv = proxyWebView ?: return
    val payload: JSONObject = try {
      val cm = getSystemService(Context.CONNECTIVITY_SERVICE) as? ConnectivityManager
      val info: ProxyInfo? = cm?.defaultProxy
      val host = info?.host?.trim().orEmpty()
      val port = info?.port ?: 0
      val hasPac = info?.pacFileUrl != null && info.pacFileUrl != Uri.EMPTY
      if (host.isEmpty() || port <= 0) {
        JSONObject().apply {
          put("host", JSONObject.NULL)
          put("port", 0)
          put("exclusions", JSONArray())
          put("isPac", false)
        }
      } else {
        val excl = JSONArray()
        info?.exclusionList?.forEach { e ->
          val cleaned = e?.trim().orEmpty()
          if (cleaned.isNotEmpty()) excl.put(cleaned)
        }
        JSONObject().apply {
          put("host", host)
          put("port", port)
          put("exclusions", excl)
          put("isPac", hasPac)
        }
      }
    } catch (_: Exception) {
      return
    }
    val js = "(function(){try{var c=window.__TAURI__&&window.__TAURI__.core;if(c&&c.invoke){c.invoke('set_android_system_proxy_cmd',$payload).catch(function(){});}}catch(_){}})();"
    wv.post { wv.evaluateJavascript(js, null) }
  }

  private inner class EscurelSystemUiBridge(
    private val webView: WebView,
  ) {
    @JavascriptInterface
    fun setTheme(isDark: Boolean) {
      runOnUiThread {
        if (isFinishing || isDestroyed) return@runOnUiThread
        if (!SystemBarThemePolicy.isTrustedWebViewUrl(webView.url)) return@runOnUiThread
        webThemeOverrideDark = isDark
        applySystemBarAppearance(isDark)
      }
    }
  }

  private fun applyThemeChrome(config: Configuration = resources.configuration) {
    val systemNightMode =
      (config.uiMode and Configuration.UI_MODE_NIGHT_MASK) ==
        Configuration.UI_MODE_NIGHT_YES
    val isDark = SystemBarThemePolicy.resolveEffectiveDark(webThemeOverrideDark, systemNightMode)
    applySystemBarAppearance(isDark)
  }

  private fun applySystemBarAppearance(isDark: Boolean) {
    val appearance = SystemBarThemePolicy.computeAppearance(isDark)
    val barStyle =
      if (appearance.isDark) {
        SystemBarStyle.dark(Color.TRANSPARENT)
      } else {
        SystemBarStyle.light(Color.TRANSPARENT, Color.TRANSPARENT)
      }
    enableEdgeToEdge(statusBarStyle = barStyle, navigationBarStyle = barStyle)
    WindowCompat.getInsetsController(window, window.decorView).apply {
      isAppearanceLightStatusBars = appearance.isAppearanceLightStatusBars
      isAppearanceLightNavigationBars = appearance.isAppearanceLightNavigationBars
    }
    val contentRoot: View = findViewById(android.R.id.content) ?: return
    contentRoot.setBackgroundColor(Color.parseColor(appearance.rootBackgroundHex))
  }

  /**
   * Pads the root content container by real system-bar, display-cutout, and IME insets
   * and returns [WindowInsetsCompat.CONSUMED] so Chromium WebView never overlaps system
   * bars or double-applies `env(safe-area-inset-*)` on Android 35 edge-to-edge displays.
   */
  private fun applySystemBarInsets() {
    val contentRoot: View = findViewById(android.R.id.content) ?: return
    ViewCompat.setOnApplyWindowInsetsListener(contentRoot) { view, windowInsets ->
      val bars = windowInsets.getInsets(
        WindowInsetsCompat.Type.systemBars()
          or WindowInsetsCompat.Type.displayCutout()
          or WindowInsetsCompat.Type.ime(),
      )
      view.setPadding(bars.left, bars.top, bars.right, bars.bottom)
      WindowInsetsCompat.CONSUMED
    }
    ViewCompat.requestApplyInsets(contentRoot)
  }

  /**
   * In DEBUG builds only, exports user-installed CA certificates from AndroidCAStore
   * into app-private `user-cas.pem` so Rust/rustls verifies the exact same TLS anchors
   * as Android WebView (release builds stay strictly WebPKI-pinned; verification is never disabled).
   */
  private fun exportDebugUserCaBundle() {
    if (!BuildConfig.DEBUG) return
    try {
      val ks = KeyStore.getInstance("AndroidCAStore")
      ks.load(null, null)
      val sb = StringBuilder()
      val aliases = ks.aliases()
      while (aliases.hasMoreElements()) {
        val alias = aliases.nextElement()
        if (!alias.startsWith("user:")) continue
        val cert = ks.getCertificate(alias) ?: continue
        val b64 = Base64.getMimeEncoder(64, "\n".toByteArray()).encodeToString(cert.encoded)
        sb.append("-----BEGIN CERTIFICATE-----\n")
        sb.append(b64)
        sb.append("\n-----END CERTIFICATE-----\n")
      }
      val outFile = File(filesDir, "user-cas.pem")
      if (sb.isNotEmpty()) {
        outFile.writeText(sb.toString())
        outFile.setReadable(false, false)
        outFile.setReadable(true, true)
        outFile.setWritable(false, false)
        outFile.setWritable(true, true)
      } else if (outFile.exists()) {
        outFile.delete()
      }
    } catch (_: Exception) {
      // Leave bundle absent on error (fail closed to WebPKI roots).
    }
  }
}
