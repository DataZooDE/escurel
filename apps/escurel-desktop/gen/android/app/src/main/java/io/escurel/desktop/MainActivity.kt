package io.escurel.desktop

import java.io.File
import java.security.KeyStore
import java.util.Base64
import android.content.Context
import android.content.Intent
import android.content.res.Configuration
import android.graphics.Color
import android.net.ConnectivityManager
import android.net.Network
import android.net.NetworkCapabilities
import android.net.NetworkRequest
import android.net.ProxyInfo
import android.net.Uri
import android.os.Bundle
import android.view.View
import android.webkit.WebView
import androidx.activity.SystemBarStyle
import androidx.activity.enableEdgeToEdge
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat
import org.json.JSONArray
import org.json.JSONObject

class MainActivity : TauriActivity() {
  private var proxyWebView: WebView? = null
  private var networkCallback: ConnectivityManager.NetworkCallback? = null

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
    unregisterProxyCallback()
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

  override fun onWebViewCreate(webView: WebView) {
    super.onWebViewCreate(webView)
    proxyWebView = webView
    ShareIntentHandler.attachWebView(webView)
    webView.postDelayed({ pushAndroidSystemProxy() }, 800L)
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

  private fun applyThemeChrome(config: Configuration = resources.configuration) {
    val nightMode =
      (config.uiMode and Configuration.UI_MODE_NIGHT_MASK) ==
        Configuration.UI_MODE_NIGHT_YES
    val barStyle =
      if (nightMode) {
        SystemBarStyle.dark(Color.TRANSPARENT)
      } else {
        SystemBarStyle.light(Color.TRANSPARENT, Color.TRANSPARENT)
      }
    enableEdgeToEdge(statusBarStyle = barStyle, navigationBarStyle = barStyle)
    val contentRoot: View = findViewById(android.R.id.content) ?: return
    contentRoot.setBackgroundColor(if (nightMode) Color.parseColor("#0F172A") else Color.WHITE)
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
