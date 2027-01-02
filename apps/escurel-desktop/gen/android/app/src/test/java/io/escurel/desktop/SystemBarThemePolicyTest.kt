package io.escurel.desktop

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File

class SystemBarThemePolicyTest {
  private fun readMainActivity(): String {
    val candidates = listOf(
      File("src/main/java/io/escurel/desktop/MainActivity.kt"),
      File("app/src/main/java/io/escurel/desktop/MainActivity.kt"),
    )
    val file = candidates.firstOrNull { it.isFile }
      ?: error("Could not locate MainActivity.kt from ${File(".").absolutePath}")
    return file.readText()
  }

  @Test
  fun computesLightAndDarkSystemBarAppearancePolarity() {
    val dark = SystemBarThemePolicy.computeAppearance(isDark = true)
    assertTrue(dark.isDark)
    assertFalse("Dark theme uses light icons (isAppearanceLightStatusBars=false)", dark.isAppearanceLightStatusBars)
    assertFalse("Dark theme uses light nav icons (isAppearanceLightNavigationBars=false)", dark.isAppearanceLightNavigationBars)
    assertEquals("#0F172A", dark.rootBackgroundHex)

    val light = SystemBarThemePolicy.computeAppearance(isDark = false)
    assertFalse(light.isDark)
    assertTrue("Light theme uses dark icons (isAppearanceLightStatusBars=true)", light.isAppearanceLightStatusBars)
    assertTrue("Light theme uses dark nav icons (isAppearanceLightNavigationBars=true)", light.isAppearanceLightNavigationBars)
    assertEquals("#FFFFFF", light.rootBackgroundHex)
  }

  @Test
  fun allowsOnlyTrustedLocalTauriWebViewUrls() {
    val trusted = listOf(
      "http://tauri.localhost",
      "http://tauri.localhost/",
      "http://tauri.localhost/index.html",
      "https://tauri.localhost/index.html?view=settings#appearance",
      "tauri://localhost/",
      "tauri://localhost/index.html",
      "HTTPS://TAURI.LOCALHOST/",
    )
    for (url in trusted) {
      assertTrue("Expected trusted local WebView URL to be allowed: $url", SystemBarThemePolicy.isTrustedWebViewUrl(url))
    }

    val untrusted = listOf(
      null,
      "",
      "   ",
      "https://evil.example/",
      "https://gateway.escurel.io/pair",
      "http://tauri.localhost.evil.com/",
      "https://sub.tauri.localhost/",
      "http://tauri.localhost:8080/",
      "http://user@tauri.localhost/",
      "file:///android_asset/index.html",
      "about:blank",
      "javascript:alert(1)",
      "http://tauri.localhost/\n",
    )
    for (url in untrusted) {
      assertFalse("Untrusted URL must be rejected: $url", SystemBarThemePolicy.isTrustedWebViewUrl(url))
    }
  }

  @Test
  fun resolvesExplicitOverrideOverSystemNightMode() {
    assertTrue(SystemBarThemePolicy.resolveEffectiveDark(overrideDark = true, systemNightMode = false))
    assertFalse(SystemBarThemePolicy.resolveEffectiveDark(overrideDark = false, systemNightMode = true))
    assertTrue(SystemBarThemePolicy.resolveEffectiveDark(overrideDark = null, systemNightMode = true))
    assertFalse(SystemBarThemePolicy.resolveEffectiveDark(overrideDark = null, systemNightMode = false))
  }

  @Test
  fun mainActivityWiresEscurelSystemUiBridgeAndPreservesAudioPermissionClient() {
    val src = readMainActivity()
    assertTrue("MainActivity must expose EscurelSystemUi JS interface", src.contains("EscurelSystemUi"))
    assertTrue("MainActivity must use WindowInsetsControllerCompat / WindowCompat", src.contains("WindowCompat.getInsetsController"))
    assertTrue("MainActivity must update isAppearanceLightStatusBars", src.contains("isAppearanceLightStatusBars"))
    assertTrue("MainActivity must update isAppearanceLightNavigationBars", src.contains("isAppearanceLightNavigationBars"))
    assertTrue("MainActivity must preserve PR 1C AudioPermissionWebChromeClient", src.contains("AudioPermissionWebChromeClient"))
  }
}
