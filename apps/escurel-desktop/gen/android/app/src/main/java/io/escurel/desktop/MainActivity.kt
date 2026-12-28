package io.escurel.desktop

import java.io.File
import java.security.KeyStore
import java.util.Base64
import android.content.Intent
import android.content.res.Configuration
import android.graphics.Color
import android.os.Bundle
import android.view.View
import android.webkit.WebView
import androidx.activity.SystemBarStyle
import androidx.activity.enableEdgeToEdge
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat

class MainActivity : TauriActivity() {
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
    ShareIntentHandler.attachWebView(webView)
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
